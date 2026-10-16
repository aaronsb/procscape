//! The machine's logical CPUs (ADR-305 §8): their topology, read once, and each one's busy
//! share, read from `/proc/stat` every tick.
//!
//! Topology comes from `/sys/devices/system/cpu`: the online list, and for each CPU its
//! package and the CPUs sharing its core (its SMT siblings). A CPU whose topology cannot be
//! read stands alone, in package 0. Every file is world-readable, so this reads nothing the
//! collector's user could not, under `--conceal` or not.
//!
//! A busy share is the part of a CPU's time since the last read spent other than idle or
//! waiting for I/O, in whole percent; the first read covers the time since boot. `/proc/stat`
//! is generated whole on each read, its `intr` line summing every interrupt over every CPU,
//! so its cost grows with interrupts × CPUs; [`Cpus::sample`] reports what it took.

use std::{fs::File, time::Instant};

use procscape_protocol::{Cpu, MAX_CPUS};

use crate::procfs::read_file;

/// Largest `/proc/stat` read: its `cpu` lines come first, about 80 bytes each, so this holds
/// them for [`MAX_CPUS`]; what follows (interrupt counts) is not needed.
const MAX_STAT_BYTES: usize = 1 << 20;
/// Largest topology file read.
const MAX_SYS_BYTES: usize = 4096;

/// A CPU's cumulative time from one `/proc/stat` line, in clock ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Times {
    /// Time spent running anything: user, nice, system, irq, softirq and steal.
    pub busy: u64,
    /// Time spent idle or waiting for I/O.
    pub idle: u64,
}

impl Times {
    /// The busy share between `before` and `self`, in whole percent; 0 when no time passed.
    #[must_use]
    pub fn busy_since(self, before: Self) -> u8 {
        let busy = self.busy.saturating_sub(before.busy);
        let idle = self.idle.saturating_sub(before.idle);
        let total = busy.saturating_add(idle);
        if total == 0 {
            return 0;
        }
        // At most 100, so it fits.
        u8::try_from(busy.saturating_mul(100).saturating_add(total / 2) / total).unwrap_or(100)
    }
}

/// Parses a CPU list as the kernel writes one (`0-3,8,10-11`), sorted and without repeats;
/// `None` when malformed or longer than [`MAX_CPUS`].
#[must_use]
pub fn parse_list(text: &str) -> Option<Vec<u32>> {
    let mut cpus = Vec::new();
    for part in text.trim().split(',').filter(|p| !p.is_empty()) {
        let (lo, hi) = part.split_once('-').unwrap_or((part, part));
        let (lo, hi) = (lo.parse::<u32>().ok()?, hi.parse::<u32>().ok()?);
        if hi < lo || cpus.len() + (hi - lo) as usize >= MAX_CPUS {
            return None;
        }
        cpus.extend(lo..=hi);
    }
    // Everything that looks a CPU up searches by number.
    cpus.sort_unstable();
    cpus.dedup();
    Some(cpus)
}

/// Each `cpuN` line of `/proc/stat`, by CPU number. The summary `cpu` line and a line cut
/// short are skipped.
#[must_use]
pub fn parse_stat(text: &[u8]) -> Vec<(u32, Times)> {
    text.split(|&b| b == b'\n')
        .map_while(|line| line.strip_prefix(b"cpu"))
        // The summary line, `cpu ` with no number, is not a CPU's.
        .filter(|rest| rest.first().is_some_and(u8::is_ascii_digit))
        .filter_map(|rest| {
            let rest = std::str::from_utf8(rest).ok()?;
            let mut fields = rest.split_ascii_whitespace();
            let number = fields.next()?.parse::<u32>().ok()?;
            let t: Vec<u64> = fields.take(8).map_while(|f| f.parse().ok()).collect();
            // user nice system idle iowait irq softirq steal
            let [user, nice, system, idle, iowait, irq, softirq, steal] = t[..] else {
                return None;
            };
            Some((
                number,
                Times {
                    busy: [user, nice, system, irq, softirq, steal]
                        .into_iter()
                        .fold(0, u64::saturating_add),
                    idle: idle.saturating_add(iowait),
                },
            ))
        })
        .collect()
}

/// `text` up to its last whole line when the read was cut short (`longer`), so a line cut
/// mid-number is never parsed.
fn whole_lines(text: &[u8], longer: bool) -> &[u8] {
    if !longer {
        return text;
    }
    text.iter()
        .rposition(|&b| b == b'\n')
        .map_or(&[][..], |end| &text[..=end])
}

/// Reads a small sysfs file as text.
fn read_sys(path: &str, buf: &mut Vec<u8>) -> Option<String> {
    let longer = read_file(File::open(path).ok()?, buf, MAX_SYS_BYTES).ok()?;
    (!longer).then(|| String::from_utf8_lossy(buf).into_owned())
}

/// The online CPUs with their packages and cores, read from sysfs.
fn topology() -> Vec<Cpu> {
    let mut buf = Vec::new();
    let online = read_sys("/sys/devices/system/cpu/online", &mut buf)
        .and_then(|t| parse_list(&t))
        .unwrap_or_default();
    online
        .into_iter()
        .map(|number| {
            let dir = format!("/sys/devices/system/cpu/cpu{number}/topology");
            let package = read_sys(&format!("{dir}/physical_package_id"), &mut buf)
                .and_then(|t| t.trim().parse::<u32>().ok())
                .unwrap_or(0);
            let core = ["core_cpus_list", "thread_siblings_list"]
                .iter()
                .find_map(|f| {
                    let list = parse_list(&read_sys(&format!("{dir}/{f}"), &mut buf)?)?;
                    list.into_iter().min()
                })
                .unwrap_or(number);
            Cpu {
                number,
                core,
                package,
                busy: 0,
            }
        })
        .collect()
}

/// The CPUs as last read, and the times their busy shares are measured from.
#[derive(Debug, Default)]
pub struct Cpus {
    online: Vec<Cpu>,
    times: Vec<Times>,
    buf: Vec<u8>,
}

impl Cpus {
    /// Reads the topology; every busy share is 0 until the first [`Cpus::sample`].
    #[must_use]
    pub fn read() -> Self {
        let cpus = topology();
        Self {
            times: vec![Times::default(); cpus.len()],
            online: cpus,
            buf: Vec::new(),
        }
    }

    /// CPUs with these numbers and no topology, for tests.
    #[cfg(test)]
    pub fn of(cpus: Vec<Cpu>) -> Self {
        Self {
            times: vec![Times::default(); cpus.len()],
            online: cpus,
            buf: Vec::new(),
        }
    }

    /// Every CPU as last read, by number.
    #[must_use]
    pub fn all(&self) -> &[Cpu] {
        &self.online
    }

    /// Takes one reading of `/proc/stat` and returns the CPUs whose busy share moved, with
    /// how long the read and parse took in microseconds.
    pub fn sample(&mut self) -> (Vec<(u32, u8)>, f64) {
        let started = Instant::now();
        let lines = match File::open("/proc/stat")
            .and_then(|f| read_file(f, &mut self.buf, MAX_STAT_BYTES))
        {
            Ok(longer) => parse_stat(whole_lines(&self.buf, longer)),
            Err(_) => Vec::new(),
        };
        let moved = self.take(&lines);
        (moved, started.elapsed().as_secs_f64() * 1e6)
    }

    /// Folds one reading's lines in; returns the CPUs whose busy share moved.
    pub fn take(&mut self, lines: &[(u32, Times)]) -> Vec<(u32, u8)> {
        let mut moved = Vec::new();
        for &(number, times) in lines {
            let Ok(i) = self.online.binary_search_by_key(&number, |c| c.number) else {
                continue;
            };
            let busy = times.busy_since(self.times[i]);
            self.times[i] = times;
            if self.online[i].busy != busy {
                self.online[i].busy = busy;
                moved.push((number, busy));
            }
        }
        moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_parse_cpu_lists_with_ranges_and_singles() {
        assert_eq!(
            parse_list("0-3,8,10-11\n"),
            Some(vec![0, 1, 2, 3, 8, 10, 11])
        );
        assert_eq!(parse_list("5"), Some(vec![5]));
        assert_eq!(
            parse_list("8,2-4,3"),
            Some(vec![2, 3, 4, 8]),
            "sorted, without repeats"
        );
        assert!(parse_list("0-8191").is_some());
        assert_eq!(parse_list("0-8192"), None, "past MAX_CPUS");
        assert_eq!(parse_list(""), Some(vec![]));
        for bad in ["3-1", "a", "0-", "1,,x", "0-99999"] {
            assert_eq!(parse_list(bad), None, "{bad:?}");
        }
    }

    const STAT: &[u8] = b"cpu  100 0 50 1000 10 5 5 0 0 0\n\
        cpu0 60 0 20 400 5 2 3 0 0 0\n\
        cpu1 40 0 30 600 5 3 2 0\n\
        cpu2 1 2\n\
        intr 12345 1 2 3\n\
        cpu9 1 1 1 1 1 1 1 1 1 1\n";

    #[test]
    fn should_read_each_cpu_line_and_skip_the_summary_and_short_ones() {
        assert_eq!(
            parse_stat(STAT),
            [
                (
                    0,
                    Times {
                        busy: 85,
                        idle: 405
                    }
                ),
                (
                    1,
                    Times {
                        busy: 75,
                        idle: 605
                    }
                ),
            ],
            "cpu2 is cut short, and nothing after the cpu lines is read"
        );
    }

    #[test]
    fn should_drop_a_line_cut_short_by_the_read_limit() {
        let cut = b"cpu0 1 2 3 4 5 6 7 8\ncpu1 1 2 3 4 5 6 7 8";
        assert_eq!(whole_lines(cut, true), b"cpu0 1 2 3 4 5 6 7 8\n");
        assert_eq!(
            whole_lines(cut, false),
            cut,
            "a whole read is kept as it is"
        );
        assert_eq!(whole_lines(b"cpu0 1 2", true), b"");
        let huge = format!("cpu0 {} {} 0 0 0 0 0 0\n", u64::MAX, u64::MAX);
        let lines = parse_stat(huge.as_bytes());
        assert_eq!(
            lines[0].1.busy,
            u64::MAX,
            "sums saturate rather than overflow"
        );
    }

    #[test]
    fn should_measure_busy_share_between_two_readings_in_whole_percent() {
        let before = Times {
            busy: 100,
            idle: 900,
        };
        assert_eq!(
            Times {
                busy: 125,
                idle: 975
            }
            .busy_since(before),
            25
        );
        assert_eq!(
            Times {
                busy: 200,
                idle: 900
            }
            .busy_since(before),
            100
        );
        assert_eq!(before.busy_since(before), 0, "no time passed");
        // A counter that went backwards (a CPU taken offline and back) reads as no time.
        assert_eq!(
            Times {
                busy: 50,
                idle: 950
            }
            .busy_since(before),
            0
        );
    }

    fn cpu(number: u32) -> Cpu {
        Cpu {
            number,
            core: number,
            package: 0,
            busy: 0,
        }
    }

    #[test]
    fn should_report_only_the_cpus_whose_share_moved() {
        let mut cpus = Cpus::of(vec![cpu(0), cpu(1)]);
        let at = |busy, idle| Times { busy, idle };
        // Since boot first.
        assert_eq!(cpus.take(&[(0, at(50, 50)), (1, at(0, 100))]), [(0, 50)]);
        assert_eq!(
            cpus.take(&[(0, at(60, 60)), (1, at(10, 190)), (7, at(1, 1))]),
            [(1, 10)],
            "cpu0 stays at 50; an unknown cpu is ignored"
        );
        assert_eq!(cpus.all()[1].busy, 10);
    }

    #[test]
    fn should_read_this_machines_cpus() {
        let mut cpus = Cpus::read();
        assert!(!cpus.all().is_empty(), "at least one CPU is online");
        assert!(cpus.all().windows(2).all(|w| w[0].number < w[1].number));
        for c in cpus.all() {
            assert!(c.core <= c.number, "a core is named by its lowest CPU");
        }
        let (_, micros) = cpus.sample();
        assert!(micros > 0.0);
    }
}
