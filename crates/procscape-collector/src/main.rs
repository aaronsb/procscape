//! `procscape-collector`: reads `/proc` and streams snapshots and deltas to the viewer over a
//! user-private Unix socket (SPEC §2–3). It holds whatever capabilities it was started with
//! and never listens on the network.

mod fds;
mod maps;
mod nettables;
mod procfs;
mod relation_table;
mod relations;
mod scan;
mod server;
mod sockdiag;
mod state;

use std::{
    io,
    process::ExitCode,
    time::{Duration, Instant},
};

use clap::Parser;
use procscape_protocol::{
    MapState, ServerFrame,
    classify::{Role, classify},
    framing, local_socket,
};

use crate::state::State;

/// Command-line interface.
#[derive(Parser, Debug)]
#[command(version, about)]
struct Cli {
    /// Seconds between reads of `/proc`.
    #[arg(long, default_value_t = 1.0)]
    interval: f64,

    /// Seconds between scans of relations (sockets, pipes and shared memory between
    /// processes), rounded up to whole ticks of `--interval` (ADR-200).
    #[arg(long, default_value_t = 3.0)]
    relations_interval: f64,

    /// Reader threads.
    #[arg(long, default_value_t = 4)]
    threads: usize,

    /// Conceal other users' memory maps: keep sizes, order and each file's own layout, and
    /// put one page at every other boundary, so their address-space randomization stays
    /// hidden from every process of this user, not only the viewer. Also send only the
    /// relations between this user's own processes, and no terminals of other users'
    /// processes. By default every map keeps its absolute addresses and every relation is
    /// sent (SPEC §2, ADR-400, ADR-200).
    #[arg(long)]
    conceal: bool,

    /// Log each tick to stderr.
    #[arg(long, short)]
    verbose: bool,

    /// Read `/proc` twice, print a summary and exit instead of serving.
    #[arg(long)]
    dump: bool,

    /// With `--dump`, also print this process's map with each region's role.
    #[arg(long, requires = "dump")]
    pid: Option<u32>,
}

fn encoded_len(frame: &ServerFrame) -> io::Result<usize> {
    let mut out = Vec::new();
    framing::write_frame(&mut out, frame, &mut Vec::new())?;
    Ok(out.len())
}

#[allow(clippy::cast_precision_loss)] // display only
fn mib(bytes: usize) -> f64 {
    bytes as f64 / f64::from(1 << 20)
}

fn dump(cli: &Cli, interval: Duration, scan_every: u32) -> io::Result<()> {
    let mut state = State::new(cli.threads, cli.conceal).scan_every(scan_every);
    let started = Instant::now();
    state.tick();
    let first_ms = started.elapsed().as_secs_f64() * 1e3;
    let snapshot = state.snapshot();

    let mut regions = 0;
    let (mut kernel, mut unreadable) = (0, 0);
    let mut roles = [0usize; Role::ALL.len()];
    for p in &snapshot.processes {
        match &p.maps {
            MapState::Empty => kernel += 1,
            MapState::Unreadable(_) => unreadable += 1,
            MapState::Regions(r) => {
                regions += r.0.len();
                for region in &r.0 {
                    let class = classify(region.perms, state.path(region.path), region.len());
                    roles[Role::ALL.iter().position(|x| *x == class.role).unwrap_or(0)] += 1;
                }
            }
        }
    }
    let snapshot_bytes = encoded_len(&ServerFrame::Snapshot(snapshot.clone()))?;
    println!(
        "snapshot: {} processes ({kernel} without a map, {unreadable} unreadable), {regions} regions, {} paths",
        snapshot.processes.len(),
        state.path_count()
    );
    println!(
        "  first read {first_ms:.0} ms (parse included) · encoded {:.2} MiB",
        mib(snapshot_bytes)
    );
    let role_counts: Vec<String> = Role::ALL
        .iter()
        .zip(roles)
        .map(|(r, n)| format!("{} {n}", r.label()))
        .collect();
    println!("  roles: {}", role_counts.join(" · "));
    if let Some(scan) = &state.report.scan {
        println!("{scan}");
        print_wire_cost(&snapshot)?;
    }

    std::thread::sleep(interval);
    let delta = state.tick();
    let r = &state.report;
    println!(
        "delta after {:.1} s: {} added, {} exited, {} info, {} stats, {} maps changed, {} new paths, {} relations, {} ended, {} ends · encoded {} B{}",
        interval.as_secs_f64(),
        delta.added.len(),
        delta.exited.len(),
        delta.info.len(),
        delta.stats.len(),
        delta.maps.len(),
        delta.new_paths.len(),
        delta.relations.len(),
        delta.relations_ended.len(),
        delta.ends.len(),
        encoded_len(&ServerFrame::Delta(delta.clone()))?,
        if r.scan.is_some() {
            " (a scan tick)"
        } else {
            ""
        }
    );
    println!(
        "  read {:.0} ms · apply {:.1} ms · {} maps parsed",
        r.read_ms, r.apply_ms, r.maps_parsed
    );

    if let Some(pid) = cli.pid {
        dump_process(&state, pid);
    }
    Ok(())
}

/// Prints how many bytes the relations and ends add to a snapshot.
fn print_wire_cost(snapshot: &procscape_protocol::Snapshot) -> io::Result<()> {
    let empty = procscape_protocol::Delta::empty(0, 0);
    let with = procscape_protocol::Delta {
        relations: snapshot.relations.clone(),
        ends: snapshot.ends.clone(),
        ..empty.clone()
    };
    let bytes = encoded_len(&ServerFrame::Delta(with))? - encoded_len(&ServerFrame::Delta(empty))?;
    println!(
        "  on the wire: {} relations and {} ends in {bytes} B of the snapshot",
        snapshot.relations.len(),
        snapshot.ends.len()
    );
    Ok(())
}

/// Prints one process's ends, relations and map with each region's role.
fn dump_process(state: &State, pid: u32) {
    let snapshot = state.snapshot();
    let Some(p) = snapshot.processes.iter().find(|p| p.info.id.pid == pid) else {
        println!("pid {pid}: not found");
        return;
    };
    // Names and paths come from other users' processes: print them escaped.
    println!("\npid {pid} {:?} {:?}", p.info.name, p.info.cmdline);
    let id = p.info.id;
    println!("ends: {:?}", state.ends_of(id));
    for r in state.relations().iter().filter(|r| r.a == id || r.b == id) {
        println!(
            "relation {} {} -> {} ×{}{}",
            r.kind.label(),
            r.a.pid,
            r.b.pid,
            r.count,
            if r.candidate { " (candidate)" } else { "" }
        );
    }
    match &p.maps {
        MapState::Regions(r) => {
            for region in &r.0 {
                let path = state.path(region.path);
                let class = classify(region.perms, path, region.len());
                println!(
                    "{:012x}-{:012x} {} {:>10} {:<9} {:<15} {path:?}",
                    region.start,
                    region.end,
                    region.perms,
                    region.len(),
                    class.role.label(),
                    format!("{:?}", class.object),
                );
            }
        }
        other => println!("{other:?}"),
    }
}

fn main() -> ExitCode {
    // Capabilities make a core dump or a same-user ptrace a way into other processes' data.
    if let Err(e) =
        rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
    {
        eprintln!("procscape-collector: cannot mark the process non-dumpable: {e}");
        return ExitCode::FAILURE;
    }
    let cli = Cli::parse();
    if !(cli.interval.is_finite() && cli.interval >= 0.1) {
        eprintln!("procscape-collector: --interval must be at least 0.1 seconds");
        return ExitCode::from(2);
    }
    if !(cli.relations_interval.is_finite() && cli.relations_interval >= 0.0) {
        eprintln!("procscape-collector: --relations-interval must be zero or more seconds");
        return ExitCode::from(2);
    }
    let interval = Duration::from_secs_f64(cli.interval);
    let scan_every = scan::scan_every(cli.relations_interval, cli.interval);

    let result = if cli.dump {
        dump(&cli, interval, scan_every)
    } else {
        local_socket::default_path("PROCSCAPE_SOCKET", "collector.sock")
            .and_then(|path| local_socket::bind(&path))
            .and_then(|bound| {
                eprintln!(
                    "procscape-collector listening on {}",
                    bound.path().display()
                );
                server::run(
                    bound,
                    interval,
                    State::new(cli.threads, cli.conceal).scan_every(scan_every),
                    cli.conceal,
                    cli.verbose,
                )
            })
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("procscape-collector: {e}");
            ExitCode::FAILURE
        }
    }
}
