//! Parses `/proc/PID/maps` text into regions, interning paths in a [`PathTable`].

use std::collections::HashMap;

use procscape_protocol::{PathId, Perms, Region, encode_dev};

/// Interned paths. Entry `i` is [`PathId`] `i + 1`; the table only grows.
#[derive(Default)]
pub struct PathTable {
    ids: HashMap<String, PathId>,
    paths: Vec<String>,
    sent: usize,
}

impl PathTable {
    /// The id for `path`, adding it if new.
    pub fn intern(&mut self, path: &str) -> PathId {
        if path.is_empty() {
            return PathId::NONE;
        }
        if let Some(&id) = self.ids.get(path) {
            return id;
        }
        let id = PathId(u32::try_from(self.paths.len() + 1).expect("fewer than 2^32 paths"));
        self.paths.push(path.to_owned());
        self.ids.insert(path.to_owned(), id);
        id
    }

    /// The path for `id`; empty for [`PathId::NONE`].
    pub fn get(&self, id: PathId) -> &str {
        id.0.checked_sub(1)
            .and_then(|i| self.paths.get(i as usize))
            .map_or("", String::as_str)
    }

    /// Every path, for a snapshot.
    pub fn all(&self) -> &[String] {
        &self.paths
    }

    /// Paths added since the last call, for a delta.
    pub fn take_new(&mut self) -> Vec<String> {
        let new = self.paths[self.sent..].to_vec();
        self.sent = self.paths.len();
        new
    }

    /// Number of distinct paths.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// A table holding only the paths `regions` still use, with those regions renumbered.
    /// Every path in the new table counts as already sent: a snapshot must follow.
    pub fn compacted<'a>(&self, regions: impl Iterator<Item = &'a mut Region>) -> Self {
        let mut table = Self::default();
        for region in regions {
            region.path = table.intern(self.get(region.path));
        }
        table.sent = table.paths.len();
        table
    }
}

/// Decodes the kernel's `\ooo` octal escapes (`seq_path` writes a newline as `\012`).
fn unescape(raw: &[u8]) -> String {
    if !raw.contains(&b'\\') {
        return String::from_utf8_lossy(raw).into_owned();
    }
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        let octal = raw.get(i + 1..i + 4).filter(|d| {
            raw[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)) && d[0] <= b'3'
        });
        if let Some(d) = octal {
            out.push((d[0] - b'0') << 6 | (d[1] - b'0') << 3 | (d[2] - b'0'));
            i += 4;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex(field: &[u8]) -> Option<u64> {
    u64::from_str_radix(std::str::from_utf8(field).ok()?, 16).ok()
}

/// Parses one `maps` line: `start-end perms offset major:minor inode   path`.
fn parse_line(line: &[u8], paths: &mut PathTable) -> Option<Region> {
    let mut rest = line;
    let mut next_field = || {
        let start = rest.iter().position(|b| *b != b' ')?;
        let len = rest[start..]
            .iter()
            .position(|b| *b == b' ')
            .unwrap_or(rest.len() - start);
        let field = &rest[start..start + len];
        rest = &rest[start + len..];
        Some(field)
    };
    let range = next_field()?;
    let perms = next_field()?;
    let offset = next_field()?;
    let dev = next_field()?;
    let inode = next_field()?;
    let path_start = rest.iter().position(|b| *b != b' ').unwrap_or(rest.len());
    let path = unescape(&rest[path_start..]);

    let dash = range.iter().position(|b| *b == b'-')?;
    let colon = dev.iter().position(|b| *b == b':')?;
    let flag = |i: usize, c: u8, bit: u8| if perms.get(i) == Some(&c) { bit } else { 0 };
    let major = u32::try_from(hex(&dev[..colon])?).ok()?;
    let minor = u32::try_from(hex(&dev[colon + 1..])?).ok()?;

    Some(Region {
        start: hex(&range[..dash])?,
        end: hex(&range[dash + 1..])?,
        perms: Perms(
            flag(0, b'r', Perms::READ)
                | flag(1, b'w', Perms::WRITE)
                | flag(2, b'x', Perms::EXEC)
                | flag(3, b's', Perms::SHARED),
        ),
        offset: hex(offset)?,
        dev: encode_dev(major, minor),
        inode: std::str::from_utf8(inode).ok()?.parse().ok()?,
        path: paths.intern(&path),
    })
}

/// The gap a concealed map shows between any two regions that are not consecutive pieces
/// of one file mapping. Nonzero, so those pieces stay distinguishable as one object; one
/// page, the smallest gap a real map can have.
pub const CONCEALED_GAP: u64 = 0x1000;

/// Whether `next` continues the file mapping `previous` ends: touching, the same file, and
/// the file offset carrying on. The pieces of one mapped file sit at distances its own
/// layout fixes, so their adjacency gives nothing away. Anonymous regions (inode 0) never
/// continue one another. An offset that would overflow does not continue either, which
/// errs toward a gap.
fn continues(previous: &Region, next: &Region) -> bool {
    previous.end == next.start
        && next.inode != 0
        && (previous.dev, previous.inode) == (next.dev, next.inode)
        && previous.offset.checked_add(previous.len()) == Some(next.offset)
}

/// Hides a map's addresses (ADR-400). The first region starts at zero, consecutive pieces
/// of one file mapping still touch, and every other boundary becomes [`CONCEALED_GAP`], so
/// only sizes, order and each file's own layout remain. Any other adjacency would chain an
/// aligned region (a 2 MiB-aligned library, a 64 MiB-aligned malloc arena) to its
/// neighbours and give back low bits of their randomized bases. Concealing a concealed map
/// changes nothing.
pub fn conceal(regions: &mut [Region]) {
    let mut next = 0;
    let mut previous: Option<Region> = None;
    for region in regions {
        let original = *region;
        if previous.is_some_and(|p| !continues(&p, &original)) {
            next += CONCEALED_GAP;
        }
        previous = Some(original);
        region.start = next;
        region.end = next + original.len();
        next = region.end;
    }
}

/// Why a `maps` file could not be parsed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MapsError {
    /// Regions out of order or overlapping: the kernel writes `maps` in chunks, so a map
    /// that changes mid-read can come back torn. It says nothing about the map; reading
    /// again will do.
    Torn(String),
    /// A line the parser does not understand.
    Malformed(String),
}

impl std::fmt::Display for MapsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Torn(e) | Self::Malformed(e) => f.write_str(e),
        }
    }
}

/// Parses a whole `maps` file. Fails on the first malformed line, naming it, and on a torn
/// read (see [`MapsError::Torn`]).
///
/// # Errors
/// [`MapsError`] says which.
pub fn parse_maps(text: &[u8], paths: &mut PathTable) -> Result<Vec<Region>, MapsError> {
    let mut regions = Vec::new();
    let mut previous_end = 0;
    for (number, line) in (1..).zip(text.split(|b| *b == b'\n').filter(|line| !line.is_empty())) {
        // The line itself is not echoed: it carries absolute addresses, which another
        // user's map must not reveal (SPEC §2).
        let region = parse_line(line, paths)
            .ok_or_else(|| MapsError::Malformed(format!("unparsable maps line {number}")))?;
        if region.start < previous_end || region.end < region.start {
            return Err(MapsError::Torn(format!(
                "torn maps read at line {number}: a region overlaps the previous one"
            )));
        }
        previous_end = region.end;
        regions.push(region);
    }
    Ok(regions)
}

#[cfg(test)]
mod tests {
    use super::*;
    use procscape_protocol::decode_dev;

    const MAPS: &[u8] = b"\
55d0c0a00000-55d0c0a28000 r--p 00000000 103:02 1311089                   /usr/bin/zsh
55d0c0a28000-55d0c0b00000 r-xp 00028000 103:02 1311089                   /usr/bin/zsh
55d0c2000000-55d0c2200000 rw-p 00000000 00:00 0                          [heap]
7f1e00000000-7f1e04000000 ---p 00000000 00:00 0
7f1e10000000-7f1e10001000 rw-s 00000000 00:01 5150                       /memfd:pipewire-memfd:flags=0x0000000f (deleted)
7f1e20000000-7f1e20001000 r--p 00000000 103:02 77                         /home/u/odd\\012name
7ffd5a000000-7ffd5a021000 rw-p 00000000 00:00 0                          [stack]
";

    #[test]
    fn should_parse_every_field() {
        let mut paths = PathTable::default();
        let regions = parse_maps(MAPS, &mut paths).unwrap();
        assert_eq!(regions.len(), 7);
        let code = regions[1];
        assert_eq!((code.start, code.end), (0x55d0_c0a2_8000, 0x55d0_c0b0_0000));
        assert_eq!(code.perms.to_string(), "r-xp");
        assert_eq!(code.offset, 0x28000);
        assert_eq!(decode_dev(code.dev), (0x103, 0x02));
        assert_eq!(code.inode, 1_311_089);
        assert_eq!(paths.get(code.path), "/usr/bin/zsh");
        assert_eq!(
            regions[0].path, code.path,
            "same path interns to the same id"
        );
    }

    #[test]
    fn should_handle_pathless_shared_deleted_and_escaped_regions() {
        let mut paths = PathTable::default();
        let regions = parse_maps(MAPS, &mut paths).unwrap();
        assert_eq!(regions[3].path, PathId::NONE);
        assert_eq!(regions[3].perms.to_string(), "---p");
        assert!(regions[4].perms.shared());
        assert_eq!(
            paths.get(regions[4].path),
            "/memfd:pipewire-memfd:flags=0x0000000f (deleted)"
        );
        assert_eq!(paths.get(regions[5].path), "/home/u/odd\nname");
        assert_eq!(paths.get(regions[6].path), "[stack]");
    }

    #[test]
    fn should_report_new_paths_once() {
        let mut paths = PathTable::default();
        parse_maps(MAPS, &mut paths).unwrap();
        let first = paths.take_new();
        assert_eq!(first.len(), paths.len());
        parse_maps(MAPS, &mut paths).unwrap();
        assert!(paths.take_new().is_empty());
    }

    #[test]
    fn should_conceal_keeping_sizes_order_and_each_files_own_layout() {
        let mut paths = PathTable::default();
        let original = parse_maps(MAPS, &mut paths).unwrap();
        let mut concealed = original.clone();
        conceal(&mut concealed);
        assert_eq!(concealed[0].start, 0);
        for (a, b) in original.iter().zip(&concealed) {
            assert_eq!(
                (a.len(), a.perms, a.offset, a.dev, a.inode, a.path),
                (b.len(), b.perms, b.offset, b.dev, b.inode, b.path)
            );
        }
        let gaps: Vec<u64> = concealed
            .windows(2)
            .map(|w| w[1].start - w[0].end)
            .collect();
        assert_eq!(
            gaps,
            [0, 0x1000, 0x1000, 0x1000, 0x1000, 0x1000],
            "only the two pieces of zsh still touch"
        );
        let once = concealed.clone();
        conceal(&mut concealed);
        assert_eq!(concealed, once, "idempotent");
        conceal(&mut []);
    }

    #[test]
    fn should_conceal_every_boundary_that_fails_a_clause_of_continues() {
        // After the first pair, each boundary fails exactly one clause: not touching, another
        // device, a broken offset run, anonymous, and an offset that would overflow.
        let maps = b"\
0000000000010000-0000000000011000 r--p 00000000 103:02 20 /lib/a.so
0000000000011000-0000000000012000 r-xp 00001000 103:02 20 /lib/a.so
0000000000013000-0000000000014000 r--p 00002000 103:02 20 /lib/a.so
0000000000014000-0000000000015000 r--p 00003000 103:03 20 /lib/a.so
0000000000015000-0000000000016000 r--p 00009000 103:03 20 /lib/a.so
0000000000020000-0000000000021000 rw-p 00000000 00:00 0
0000000000021000-0000000000022000 rw-p 00001000 00:00 0
0000000000030000-0000000000031000 r--p fffffffffffff000 103:02 21 /dev/odd
0000000000031000-0000000000032000 r--p 00000000 103:02 21 /dev/odd
";
        let mut regions = parse_maps(maps, &mut PathTable::default()).unwrap();
        conceal(&mut regions);
        let spans: Vec<(u64, u64)> = regions.iter().map(|r| (r.start, r.end)).collect();
        let expected = [
            (0, 0x1000),
            (0x1000, 0x2000),
            (0x3000, 0x4000),
            (0x5000, 0x6000),
            (0x7000, 0x8000),
            (0x9000, 0xa000),
            (0xb000, 0xc000),
            (0xd000, 0xe000),
            (0xf000, 0x1_0000),
        ];
        assert_eq!(spans, expected);
        conceal(&mut regions);
        let again: Vec<(u64, u64)> = regions.iter().map(|r| (r.start, r.end)).collect();
        assert_eq!(again, expected, "idempotent");
    }

    /// One layout as kernel 7.2 places it, its randomized bases chosen by the arguments: a
    /// non-PIE executable at its conventional address, the brk heap, libc with an anonymous
    /// region touching its end, the vDSO touching the dynamic loader in the mmap area, the
    /// stack, and `[vsyscall]` at its fixed address.
    fn layout(heap: u64, mmap: u64, stack: u64) -> Vec<u8> {
        format!(
            "\
0000000000400000-0000000000401000 r--p 00000000 103:02 10 /usr/bin/static
0000000000401000-0000000000480000 r-xp 00001000 103:02 10 /usr/bin/static
{:016x}-{:016x} rw-p 00000000 00:00 0 [heap]
{:016x}-{:016x} r--p 00000000 103:02 11 /usr/lib/libc.so.6
{:016x}-{:016x} r-xp 00001000 103:02 11 /usr/lib/libc.so.6
{:016x}-{:016x} rw-p 00000000 00:00 0
{:016x}-{:016x} r--p 00000000 00:00 0 [vvar]
{:016x}-{:016x} r-xp 00000000 00:00 0 [vdso]
{:016x}-{:016x} r--p 00000000 103:02 12 /usr/lib/ld-linux-x86-64.so.2
{:016x}-{:016x} rw-p 00000000 00:00 0 [stack]
ffffffffff600000-ffffffffff601000 --xp 00000000 00:00 0 [vsyscall]
",
            heap,
            heap + 0x21000,
            mmap,
            mmap + 0x1000,
            mmap + 0x1000,
            mmap + 0x3000,
            mmap + 0x3000,
            mmap + 0x4000,
            mmap + 0x10000,
            mmap + 0x14000,
            mmap + 0x14000,
            mmap + 0x16000,
            mmap + 0x16000,
            mmap + 0x17000,
            stack,
            stack + 0x21000,
        )
        .into_bytes()
    }

    #[test]
    fn should_conceal_every_randomized_base() {
        let mut paths = PathTable::default();
        let mut a = parse_maps(
            &layout(0x0049_3000, 0x7f12_3420_0000, 0x7ffc_8000_0000),
            &mut paths,
        )
        .unwrap();
        let mut b = parse_maps(
            &layout(0x01a0_0000, 0x7fa0_0000_0000, 0x7ffe_1234_5000),
            &mut paths,
        )
        .unwrap();
        assert_ne!(a, b);
        conceal(&mut a);
        conceal(&mut b);
        assert_eq!(
            a, b,
            "a concealed map says nothing about where anything was"
        );
        let spans: Vec<(u64, u64)> = a.iter().map(|r| (r.start, r.end)).collect();
        assert_eq!(
            spans,
            [
                (0, 0x1000),
                (0x1000, 0x8_0000),
                (0x8_1000, 0xa_2000),
                (0xa_3000, 0xa_4000),
                (0xa_4000, 0xa_6000),
                (0xa_7000, 0xa_8000),
                (0xa_9000, 0xa_d000),
                (0xa_e000, 0xb_0000),
                (0xb_1000, 0xb_2000),
                (0xb_3000, 0xd_4000),
                (0xd_5000, 0xd_6000),
            ],
            "only each file's own pieces touch: not libc and the region after it, nor the \
             vDSO and the loader"
        );
    }

    #[test]
    fn should_refuse_a_torn_read() {
        let torn = b"\
7f0000002000-7f0000004000 rw-p 00000000 00:00 0
7f0000001000-7f0000003000 rw-p 00000000 00:00 0
";
        let err = parse_maps(torn, &mut PathTable::default()).unwrap_err();
        assert!(matches!(err, MapsError::Torn(_)), "{err}");
    }

    #[test]
    fn should_compact_to_the_paths_still_in_use() {
        let mut paths = PathTable::default();
        let mut regions = parse_maps(MAPS, &mut paths).unwrap();
        paths.intern("/gone/one");
        paths.intern("/gone/two");
        paths.take_new();
        let before: Vec<String> = regions
            .iter()
            .map(|r| paths.get(r.path).to_owned())
            .collect();

        let compacted = paths.compacted(regions.iter_mut());
        let after: Vec<&str> = regions.iter().map(|r| compacted.get(r.path)).collect();
        assert_eq!(after, before);
        assert!(!compacted.all().iter().any(|p| p.starts_with("/gone")));
        assert_eq!(compacted.len(), paths.len() - 2);
    }

    #[test]
    fn should_name_a_malformed_line() {
        let err = parse_maps(
            b"7f0000001000-7f0000002000 r--p 00000000 00:00 0\nnot a maps line\n",
            &mut PathTable::default(),
        )
        .unwrap_err();
        assert_eq!(err, MapsError::Malformed("unparsable maps line 2".into()));
    }

    #[test]
    fn should_parse_this_process_maps() {
        // Other test threads map memory while this one reads, which can tear a read; the
        // parser rejects a torn read, and like the collector the test reads again.
        let mut paths = PathTable::default();
        let regions = (0..20)
            .find_map(|_| {
                let raw = std::fs::read("/proc/self/maps").unwrap();
                match parse_maps(&raw, &mut paths) {
                    Ok(regions) => Some(regions),
                    Err(MapsError::Torn(_)) => None,
                    Err(e) => panic!("{e}"),
                }
            })
            .expect("an untorn read within 20 tries");
        assert!(
            regions.windows(2).all(|w| w[0].end <= w[1].start),
            "sorted, disjoint"
        );
        assert!(paths.all().iter().any(|p| p == "[stack]"));
    }
}
