//! Swap areas from `/proc/swaps` each scan, and each disk's running I/O totals from
//! `/proc/diskstats` each tick (ADR-203 decisions 4 and 5). Every number is checked and a
//! malformed row is skipped; a read cut at its bound loses its last, partial row
//! ([`whole_rows`]), which would otherwise parse as a truncated number.

use procscape_protocol::{DiskIo, SwapArea, SwapKind, encode_dev};

use super::mountinfo::unescape;

/// Most swap areas read.
pub const MAX_SWAPS: usize = 64;
/// Most bytes of `/proc/swaps` read.
pub const MAX_SWAPS_FILE: usize = 64 << 10;
/// Most bytes of `/proc/diskstats` read.
pub const MAX_DISKSTATS_FILE: usize = 1 << 20;

/// `text` read with at most `cap` bytes, without a last row the cap cut: when the read
/// filled its cap and does not end in a newline, everything after the last newline.
#[must_use]
pub fn whole_rows(text: &[u8], cap: usize) -> &[u8] {
    if text.len() < cap || text.ends_with(b"\n") {
        return text;
    }
    text.iter()
        .rposition(|&b| b == b'\n')
        .map_or(&[][..], |end| &text[..=end])
}

/// One `/proc/swaps` row, before what it lies on is placed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwapRow {
    /// Its path, decoded; never sent.
    pub path: Vec<u8>,
    /// Partition or file.
    pub kind: SwapKind,
    /// Size in bytes.
    pub size: u64,
    /// Used, in bytes.
    pub used: u64,
    /// Priority.
    pub priority: i32,
}

/// The rows of `/proc/swaps`, at most [`MAX_SWAPS`]; the header and malformed rows are
/// skipped. Sizes are in KiB there.
#[must_use]
pub fn parse_swaps(text: &[u8]) -> Vec<SwapRow> {
    text.split(|&b| b == b'\n')
        .skip(1)
        .filter_map(|line| {
            let mut fields = line
                .split(u8::is_ascii_whitespace)
                .filter(|f| !f.is_empty());
            let path = unescape(fields.next()?);
            let kind = match fields.next()? {
                b"partition" => SwapKind::Partition,
                b"file" => SwapKind::File,
                _ => return None,
            };
            let mut num =
                || -> Option<i64> { std::str::from_utf8(fields.next()?).ok()?.parse().ok() };
            let size = u64::try_from(num()?).ok()?.checked_mul(1024)?;
            let used = u64::try_from(num()?).ok()?.checked_mul(1024)?;
            let priority = i32::try_from(num()?).ok()?;
            Some(SwapRow {
                path,
                kind,
                size,
                used,
                priority,
            })
        })
        .take(MAX_SWAPS)
        .collect()
}

impl SwapRow {
    /// The area as sent, lying on `on`.
    #[must_use]
    pub fn area(&self, on: Option<u32>) -> SwapArea {
        SwapArea {
            kind: self.kind,
            size: self.size,
            used: self.used,
            priority: self.priority,
            on,
        }
    }
}

/// Each row of `/proc/diskstats` whose device `keep` accepts: after major, minor and name,
/// fields 3, 7 and 10 are sectors read, sectors written and milliseconds doing I/O.
#[must_use]
pub fn parse_diskstats(text: &[u8], keep: impl Fn(u32) -> bool) -> Vec<DiskIo> {
    text.split(|&b| b == b'\n')
        .filter_map(|line| {
            let fields: Vec<&[u8]> = line
                .split(u8::is_ascii_whitespace)
                .filter(|f| !f.is_empty())
                .collect();
            let num = |i: usize| -> Option<u64> {
                std::str::from_utf8(fields.get(i)?).ok()?.parse().ok()
            };
            let dev = encode_dev(u32::try_from(num(0)?).ok()?, u32::try_from(num(1)?).ok()?);
            if !keep(dev) {
                return None;
            }
            Some(DiskIo {
                dev,
                sectors_read: num(2 + 3)?,
                sectors_written: num(2 + 7)?,
                io_ms: num(2 + 10)?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_parse_swap_areas_and_skip_malformed_rows() {
        let text = b"Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n\
/dev/zram0                              partition\t8388604\t\t1024\t\t100\n\
/swap\\040file                          file\t\t1024\t\t0\t\t-2\n\
/dev/sda2 partition x 0 -3\n\
/dev/sda3 disk 1 0 -3\n";
        let rows = parse_swaps(text);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].path, b"/dev/zram0");
        assert_eq!(
            (rows[0].kind, rows[0].size, rows[0].used),
            (SwapKind::Partition, 8_388_604 * 1024, 1024 * 1024)
        );
        assert_eq!(rows[1].path, b"/swap file");
        assert_eq!((rows[1].kind, rows[1].priority), (SwapKind::File, -2));
        assert!(parse_swaps(b"").is_empty());
    }

    #[test]
    fn should_read_sectors_and_busy_time_of_whole_devices_only() {
        let text = b" 259       0 nvme0n1 100 2 3000 40 500 6 7000 80 0 900 120 0 0 0 0 0 0\n\
 259       1 nvme0n1p1 1 2 3 4 5 6 7 8 0 10 11 0 0 0 0 0 0\n\
   8       0 sda 1 2 x 4 5 6 7 8 0 10 11\n\
 7 0 loop0 1 2\n";
        let whole = encode_dev(259, 0);
        let io = parse_diskstats(text, |dev| {
            dev == whole || dev == encode_dev(8, 0) || dev == encode_dev(7, 0)
        });
        assert_eq!(
            io,
            [DiskIo {
                dev: whole,
                sectors_read: 3000,
                sectors_written: 7000,
                io_ms: 900
            }],
            "the partition is not a disk; the malformed and short rows are skipped"
        );
    }

    #[test]
    fn should_drop_a_last_row_the_cap_cut() {
        // sdb's row ends mid-number: its busy time was 900 before the cap cut it to 9.
        let text = b" 8 0 sda 1 2 3 4 5 6 7 8 0 10 11\n 8 16 sdb 1 2 3000 4 5 6 7000 8 0 9";
        assert_eq!(whole_rows(text, text.len()), &text[..33], "cut at the cap");
        assert_eq!(whole_rows(text, text.len() + 1), &text[..], "read whole");
        assert_eq!(whole_rows(&text[..33], 33), &text[..33], "cut on a newline");
        assert!(whole_rows(b"no newline", 10).is_empty());
        let io = parse_diskstats(whole_rows(text, text.len()), |_| true);
        assert_eq!(io.len(), 1, "sdb's cut row is dropped: {io:?}");
        assert_eq!(
            parse_diskstats(text, |_| true).len(),
            2,
            "which alone would parse"
        );
    }

    #[test]
    fn should_read_this_hosts_tables() {
        let swaps = std::fs::read("/proc/swaps").unwrap();
        assert!(parse_swaps(&swaps).len() <= MAX_SWAPS);
        let stats = std::fs::read("/proc/diskstats").unwrap();
        let all = parse_diskstats(&stats, |_| true);
        assert_eq!(
            all.len(),
            stats
                .split(|&b| b == b'\n')
                .filter(|l| !l.is_empty())
                .count()
        );
    }
}
