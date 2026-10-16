//! `procscape-collector`: reads `/proc` and streams snapshots and deltas to the viewer over a
//! user-private Unix socket (SPEC §2–3). It holds whatever capabilities it was started with
//! and never listens on the network.
//!
//! A run sees what its privilege sees (ADR-402). Unprivileged, it serves any process of its
//! user over the socket. Privileged, it serves only its restricted peer: the viewer it starts
//! with `--viewer`, or one viewer admitted by a code the operator asks for.

mod bridges;
mod cpus;
mod endpoint_table;
mod fds;
mod firmware;
mod gate;
mod launch;
mod maps;
mod nettables;
mod privilege;
mod procfs;
mod relation_table;
mod relations;
mod scan;
mod server;
mod sockdiag;
mod state;
mod storage;
mod terminal;

use std::{
    ffi::OsString,
    io,
    path::PathBuf,
    process::ExitCode,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use clap::Parser;
use procscape_protocol::{
    MapState, ServerFrame,
    classify::{Role, classify},
    framing, local_socket,
};

use crate::{
    gate::{Gate, Limits},
    server::Peers,
    state::State,
};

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
    /// relations between this user's own processes, and no terminals, remote endpoints or
    /// bridged counts of other users' processes. By default every map keeps its absolute
    /// addresses and every relation and endpoint is sent (SPEC §2, ADR-400, ADR-200,
    /// ADR-202).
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

    /// Start the viewer at this absolute path and serve it alone, over a socket pair with no
    /// socket file, as the invoking user (the real user, or `SUDO_UID` under `sudo`); exit
    /// when it exits. The viewer must be installed: a root-owned file that neither it nor any
    /// directory above it can be written by that user. A privileged run started without it
    /// serves one viewer admitted by a code typed here (ADR-402).
    #[arg(long, value_name = "PATH", conflicts_with = "dump")]
    viewer: Option<PathBuf>,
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

/// Prints each bridge with its index, state and subnets (ADR-202 decision 3). Names are
/// filtered to printable ASCII when read, so they print raw.
fn print_bridges(bridges: &[procscape_protocol::Bridge]) {
    for b in bridges {
        let subnets: Vec<String> = b
            .subnets
            .iter()
            .map(|s| format!("{}/{}", s.addr, s.prefix))
            .collect();
        println!(
            "  bridge {} (index {}, {}): {}",
            b.name,
            b.index,
            if b.up { "up" } else { "down" },
            subnets.join(" ")
        );
    }
}

fn dump(cli: &Cli, interval: Duration, scan_every: u32) -> io::Result<()> {
    let (firmware, cost) = firmware::read();
    let mut state = State::new(cli.threads, cli.conceal)
        .scan_every(scan_every)
        .firmware(firmware);
    let started = Instant::now();
    state.tick();
    let first_ms = started.elapsed().as_secs_f64() * 1e3;
    let snapshot = state.snapshot();
    let without = procscape_protocol::Snapshot {
        firmware: procscape_protocol::Firmware::default(),
        ..snapshot.clone()
    };
    let firmware_bytes = encoded_len(&ServerFrame::Snapshot(snapshot.clone()))?
        - encoded_len(&ServerFrame::Snapshot(without))?;
    print_firmware(&snapshot.firmware, cost, firmware_bytes);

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
    print_cpus(&snapshot.cpus, state.report.cpus_us);
    if let Some(scan) = &state.report.scan {
        println!("{scan}");
        print_bridges(&snapshot.bridges);
        print_wire_cost(&snapshot)?;
    }
    print_storage(&state, &snapshot)?;

    std::thread::sleep(interval);
    let delta = state.tick();
    let r = &state.report;
    println!(
        "delta after {:.1} s: {} added, {} exited, {} info, {} stats, {} maps changed, {} new paths, {} relations, {} ended, {} ends, {} endpoints entered, {} ended · encoded {} B{}",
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
        delta.endpoints.len(),
        delta.endpoints_ended.len(),
        encoded_len(&ServerFrame::Delta(delta.clone()))?,
        if r.scan.is_some() {
            " (a scan tick)"
        } else {
            ""
        }
    );
    println!(
        "  read {:.0} ms · apply {:.1} ms · {} maps parsed · /proc/stat {:.0} µs, {} CPUs' busy share moved",
        r.read_ms,
        r.apply_ms,
        r.maps_parsed,
        r.cpus_us,
        delta.cpu_busy.len()
    );
    print_storage_delta(&delta, &state);

    if let Some(pid) = cli.pid {
        dump_process(&state, pid);
    }
    Ok(())
}

/// Prints what storage a delta carries, and what the tick's storage reads cost.
fn print_storage_delta(delta: &procscape_protocol::Delta, state: &State) {
    println!(
        "  storage in the delta: {} devices, {} removed · {} filesystems, {} removed, {} usage · swap {} · {} disks' I/O · {} processes' file links\n{}",
        delta.storage.devices.len(),
        delta.storage.devices_removed.len(),
        delta.storage.filesystems.len(),
        delta.storage.filesystems_removed.len(),
        delta.storage.usage.len(),
        if delta.storage.swaps.is_some() {
            "changed"
        } else {
            "unchanged"
        },
        delta.storage.io.len(),
        delta.files.len(),
        state.storage_report()
    );
}

/// Prints the CPUs' topology and what reading their busy shares cost (ADR-305 §8).
fn print_cpus(cpus: &[procscape_protocol::Cpu], micros: f64) {
    let cores: std::collections::BTreeSet<(u32, u32)> =
        cpus.iter().map(|c| (c.package, c.core)).collect();
    let packages: std::collections::BTreeSet<u32> = cpus.iter().map(|c| c.package).collect();
    println!(
        "  cpus: {} online on {} cores in {} packages · /proc/stat read and parsed in {micros:.0} µs",
        cpus.len(),
        cores.len(),
        packages.len()
    );
}

/// Prints the firmware read at start (ADR-305 §11) and what reading it cost; `bytes` is what
/// it adds to every snapshot.
fn print_firmware(fw: &procscape_protocol::Firmware, cost: firmware::ReadCost, bytes: usize) {
    println!(
        "firmware: read once in {:.0} µs, {} reads · {bytes} B in every snapshot",
        cost.elapsed.as_secs_f64() * 1e6,
        cost.reads
    );
    // Firmware strings come from the firmware: print them escaped.
    match &fw.system {
        Some(s) => println!(
            "  system: {:?} {:?} {:?}, board {:?}",
            s.vendor, s.version, s.date, s.board
        ),
        None => println!("  system: no DMI table"),
    }
    let efi = match fw.efi {
        procscape_protocol::Efi::Absent => "not booted through EFI".to_owned(),
        procscape_protocol::Efi::Unlisted => "efivarfs not listed".to_owned(),
        procscape_protocol::Efi::Variables(n) => format!("{n} variables"),
    };
    let tpm = fw
        .tpm
        .map_or_else(|| "none".to_owned(), |v| format!("version {v}"));
    println!("  EFI: {efi} · TPM: {tpm} · microcode: {:?}", fw.microcode);
    for (kind, devices) in [("GPU", &fw.gpus), ("NVMe", &fw.disks)] {
        for d in devices {
            println!("  {kind} {}: {:?}", d.name, d.version);
        }
    }
}

/// Prints how many bytes the relations and ends, and the endpoint table and bridges, add
/// to a snapshot.
fn print_wire_cost(snapshot: &procscape_protocol::Snapshot) -> io::Result<()> {
    let empty = procscape_protocol::Delta::empty(0, 0);
    let cost = |delta: procscape_protocol::Delta| -> io::Result<usize> {
        Ok(encoded_len(&ServerFrame::Delta(delta))?
            - encoded_len(&ServerFrame::Delta(empty.clone()))?)
    };
    let relations = cost(procscape_protocol::Delta {
        relations: snapshot.relations.clone(),
        ends: snapshot.ends.clone(),
        ..empty.clone()
    })?;
    let sky = cost(procscape_protocol::Delta {
        endpoints: snapshot.endpoints.clone(),
        bridges: snapshot.bridges.clone(),
        ..empty.clone()
    })?;
    println!(
        "  on the wire: {} relations and {} ends in {relations} B of the snapshot; {} endpoints and {} bridges in {sky} B",
        snapshot.relations.len(),
        snapshot.ends.len(),
        snapshot.endpoints.len(),
        snapshot.bridges.len()
    );
    Ok(())
}

/// A device number as `major:minor`, with the kernel name of the device or partition it
/// is, or the first mount point of the filesystem it keys.
fn device_name(storage: &procscape_protocol::Storage, dev: u32) -> String {
    let (major, minor) = procscape_protocol::decode_dev(dev);
    let name = storage
        .devices
        .iter()
        .find_map(|d| {
            // A device-mapper name may come from a removable disk's header (udisks2's
            // `luks-<UUID>`), and a kernel name from a driver: print both escaped.
            if d.dev == dev {
                return Some(d.display_name().escape_debug().to_string());
            }
            d.partitions
                .iter()
                .find(|p| p.dev == dev)
                .map(|p| p.name.escape_debug().to_string())
        })
        .or_else(|| {
            storage
                .filesystems
                .iter()
                .find(|f| f.dev == dev)
                .map(|f| format!("{:?}", f.label()))
        });
    name.map_or_else(
        || format!("{major}:{minor}"),
        |n| format!("{major}:{minor} {n}"),
    )
}

/// Prints each filesystem with its kind, type, mount points, what it stands on and its
/// usage.
fn print_filesystems(storage: &procscape_protocol::Storage, name: &impl Fn(u32) -> String) {
    #[allow(clippy::cast_precision_loss)] // display only
    let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    for f in &storage.filesystems {
        let usage = f.usage.map_or_else(
            || "no usage".to_owned(),
            |u| {
                format!(
                    "{:.1} of {:.1} GiB used, {:.1} available",
                    gib(u.used),
                    gib(u.size),
                    gib(u.available)
                )
            },
        );
        println!(
            "  filesystem {} {} {} at {:?}{} on {} · {usage}{}{}{}{}",
            name(f.dev),
            f.kind.label(),
            f.fstype.escape_debug(),
            f.mounts,
            if f.more_mounts > 0 {
                format!(" +{}", f.more_mounts)
            } else {
                String::new()
            },
            f.on.map_or_else(|| "nothing known".to_owned(), name),
            if f.read_only { " · read-only" } else { "" },
            f.source
                .as_ref()
                .map_or(String::new(), |s| format!(" · source {s:?}")),
            f.fuse.as_ref().map_or(String::new(), |u| format!(
                " · FUSE {:?} for uid {:?}",
                u.subtype, u.owner
            )),
            if f.cut { " · cut" } else { "" },
        );
    }
}

/// Prints each process's open files per filesystem, and what storage adds to a snapshot.
fn print_file_links(
    snapshot: &procscape_protocol::Snapshot,
    name: &impl Fn(u32) -> String,
) -> io::Result<()> {
    let storage = &snapshot.storage;
    let names: std::collections::HashMap<procscape_protocol::ProcessId, &str> = snapshot
        .processes
        .iter()
        .map(|p| (p.info.id, p.info.name.as_str()))
        .collect();
    let (mut links, mut files, mut elsewhere) = (0, 0u64, 0u64);
    println!("file links: {} processes", snapshot.files.len());
    for (id, l) in &snapshot.files {
        let per: Vec<String> = l
            .files
            .iter()
            .map(|&(dev, n)| format!("{} ×{n}", name(dev)))
            .collect();
        links += l.files.len();
        files += l.files.iter().map(|f| u64::from(f.1)).sum::<u64>();
        elsewhere += u64::from(l.elsewhere);
        println!(
            "  {} {:?}: {} · elsewhere {}",
            id.pid,
            names.get(id).copied().unwrap_or("?"),
            per.join(", "),
            l.elsewhere
        );
    }
    let empty = procscape_protocol::Delta::empty(0, 0);
    let with = procscape_protocol::Delta {
        storage: procscape_protocol::StorageChange::between(
            &procscape_protocol::Storage::default(),
            storage,
        ),
        files: snapshot.files.clone(),
        ..empty.clone()
    };
    let bytes = encoded_len(&ServerFrame::Delta(with))? - encoded_len(&ServerFrame::Delta(empty))?;
    println!(
        "  {links} links, {files} files placed, {elsewhere} elsewhere · storage and file links {bytes} B of the snapshot"
    );
    Ok(())
}

/// Prints what ADR-203 sends: each block device with its partitions and what it stands
/// on, each filesystem with its kind, type, mount points, backing device and usage, each
/// swap area, each process's open files per filesystem, and what each read cost. Mount
/// points are printed escaped, since any user chooses them; no file path, inode or label
/// is printed, since none is held.
fn print_storage(state: &State, snapshot: &procscape_protocol::Snapshot) -> io::Result<()> {
    let storage = &snapshot.storage;
    let name = |dev| device_name(storage, dev);
    #[allow(clippy::cast_precision_loss)] // display only
    let gib = |bytes: u64| bytes as f64 / f64::from(1 << 30);
    println!(
        "storage: {} block devices, {} filesystems, {} swap areas",
        storage.devices.len(),
        storage.filesystems.len(),
        storage.swaps.len()
    );
    for d in &storage.devices {
        let on: Vec<String> = d.slaves.iter().map(|&s| name(s)).collect();
        println!(
            "  disk {} {} {:.1} GiB{}{}{}",
            name(d.dev),
            d.kind.label(),
            gib(d.bytes()),
            if d.removable { " removable" } else { "" },
            if d.rotational { " rotational" } else { "" },
            if on.is_empty() {
                String::new()
            } else {
                format!(" on {}", on.join(", "))
            }
        );
        for p in &d.partitions {
            println!(
                "    partition {} at sector {} {:.1} GiB",
                name(p.dev),
                p.start,
                gib(p.sectors.saturating_mul(512))
            );
        }
    }
    print_filesystems(storage, &name);
    for s in &storage.swaps {
        println!(
            "  swap {:?} {:.1} GiB, {:.2} GiB used, priority {} on {}",
            s.kind,
            gib(s.size),
            gib(s.used),
            s.priority,
            s.on.map_or_else(|| "nothing known".to_owned(), name)
        );
    }
    let report = state.storage_report();
    for (dev, why) in &report.refused {
        println!("  usage of {} not measured: {why}", name(*dev));
    }
    let table = state.mount_table();
    println!(
        "  mount table: {} mounts kept, {} KiB read · {} long lines, {} malformed, FUSE past their budget: {} own, {} others'{}",
        table.mounts.len(),
        table.bytes >> 10,
        table.long_lines,
        table.malformed,
        table.fuse_dropped[0],
        table.fuse_dropped[1],
        if table.cut() {
            " (cut: files on the mounts left out count as elsewhere)"
        } else {
            ""
        }
    );
    println!("{report}");
    print_file_links(snapshot, &name)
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
    let ends = state.ends_of(id);
    println!("ends: {ends:?}");
    for e in &ends.endpoints {
        match snapshot.endpoints.iter().find(|x| x.id == e.id) {
            Some(x) => println!("endpoint {} ×{}", x.key.label(), e.count),
            None => println!("endpoint #{} ×{} (not in the table)", e.id, e.count),
        }
    }
    if ends.endpoints_left > 0 {
        println!("endpoints left out: {}", ends.endpoints_left);
    }
    for b in &ends.bridged {
        let name = snapshot
            .bridges
            .iter()
            .find(|x| x.index == b.bridge)
            .map_or("?", |x| x.name.as_str());
        println!("bridged {name} ×{}", b.count);
    }
    if let Some((_, links)) = snapshot.files.iter().find(|(f, _)| *f == id) {
        println!("file links: {links:?}");
    }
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

/// Who a serving run serves, chosen by its privilege (ADR-402). With `--viewer` the viewer
/// is started here, before any thread or `/proc` descriptor exists; privilege detection's
/// one read of `/proc/self/status` comes first and is closed again.
fn peers(cli: &Cli, privileged: bool) -> Result<(Peers, Option<std::process::Child>), String> {
    if let Some(viewer) = &cli.viewer {
        let launched = launch::spawn(viewer, privileged)?;
        // Threads may start now that the viewer has.
        let output = launched.output;
        std::thread::Builder::new()
            .name("viewer-output".into())
            .spawn(move || launch::forward(output))
            .map_err(|e| e.to_string())?;
        eprintln!(
            "procscape-collector: serving the viewer it started ({}){}",
            viewer.display(),
            if privileged { ", privileged" } else { "" }
        );
        return Ok((Peers::Launched(launched.stream), Some(launched.child)));
    }
    if !privileged {
        let bound = local_socket::default_path("PROCSCAPE_SOCKET", "collector.sock")
            .and_then(|path| local_socket::bind(&path))
            .map_err(|e| e.to_string())?;
        eprintln!(
            "procscape-collector listening on {}",
            bound.path().display()
        );
        return Ok((Peers::Open(bound), None));
    }
    if let Some(why) = gate::refusal() {
        return Err(format!("privileged without --viewer: {why}"));
    }
    launch::check_self()?;
    let user = launch::invoking_user()?;
    let path = launch::runtime_dir(user.uid)
        .map_err(|e| e.to_string())?
        .join("procscape")
        .join("collector.sock");
    let bound = local_socket::bind_for(&path, user.uid, user.gid).map_err(|e| e.to_string())?;
    let gate = Arc::new(Mutex::new(Gate::new(Limits::RECORD)));
    let terminal = Arc::clone(&gate);
    std::thread::Builder::new()
        .name("terminal".into())
        .spawn(move || gate::serve_terminal(&terminal))
        .map_err(|e| e.to_string())?;
    eprintln!(
        "procscape-collector: privileged; listening on {} for one viewer of uid {}. \
         Nothing is served until it presents a code: type `code` here for one.",
        bound.path().display(),
        user.uid
    );
    Ok((
        Peers::Code {
            bound,
            uid: user.uid,
            gate,
        },
        None,
    ))
}

fn main() -> ExitCode {
    // Capabilities make a core dump or a same-user ptrace a way into other processes' data.
    if let Err(e) =
        rustix::process::set_dumpable_behavior(rustix::process::DumpableBehavior::NotDumpable)
    {
        eprintln!("procscape-collector: cannot mark the process non-dumpable: {e}");
        return ExitCode::FAILURE;
    }
    let args: Vec<OsString> = std::env::args_os().collect();
    if args.get(1).is_some_and(|a| a == launch::CHILD_FLAG) {
        return launch::child::main(&args[2..]);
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

    if cli.dump {
        return match dump(&cli, interval, scan_every) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("procscape-collector: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // Decision 1 of ADR-402, before anything else: an unreadable status counts as privileged.
    let privileged = privilege::detect();
    let (peers, viewer) = match peers(&cli, privileged) {
        Ok(chosen) => chosen,
        Err(why) => {
            eprintln!("procscape-collector: {why}");
            return ExitCode::FAILURE;
        }
    };
    // Once, after the viewer is started: the firmware cannot change while the host runs.
    let (firmware, _) = firmware::read();
    let served = server::run(
        peers,
        interval,
        State::new(cli.threads, cli.conceal)
            .scan_every(scan_every)
            .firmware(firmware),
        (cli.conceal, privileged),
        cli.verbose,
    );
    if let Err(e) = served {
        eprintln!("procscape-collector: {e}");
        return ExitCode::FAILURE;
    }
    // A launched viewer's exit ends the run; a refused launch is a failure.
    match viewer.map(|mut child| child.wait()) {
        None => ExitCode::SUCCESS,
        Some(Ok(status)) if status.success() => ExitCode::SUCCESS,
        Some(Ok(status)) => {
            eprintln!("procscape-collector: the viewer exited with {status}");
            ExitCode::FAILURE
        }
        Some(Err(e)) => {
            eprintln!("procscape-collector: {e}");
            ExitCode::FAILURE
        }
    }
}
