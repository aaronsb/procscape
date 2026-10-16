//! The collector's mount table, parsed from `/proc/self/mountinfo` as it streams (ADR-203
//! decisions 2 and 10).
//!
//! Each line is held alone, to [`MAX_LINE`]; a longer one is read through, counted and not
//! kept, and the table is marked cut. Every line that is not FUSE is kept, however many come
//! before it: in the collector's mount namespace only root makes such mounts. FUSE lines are
//! kept until their text passes [`FUSE_BUDGET`] for the user's own mounts and as much again
//! for other users', then read through and counted, so another user's FUSE mounts can crowd
//! out neither a disk mounted after them nor the user's own.
//!
//! Any local user chooses some of this text: a directory they mount on, a FUSE source or
//! subtype. The kernel octal-escapes only space, tab, newline and backslash, in mount points,
//! sources and super options alike, and the parser decodes `\ooo` and nothing else, as
//! SPEC §3.1 decodes map paths. A decoded string can still hold control bytes and invalid
//! UTF-8; it is kept as bytes here and sent with invalid UTF-8 replaced.

use std::{
    collections::HashMap,
    io::{self, BufRead},
};

use procscape_protocol::{FsKind, encode_dev};

/// Most bytes of one mountinfo line kept; a longer line is counted, not kept.
pub const MAX_LINE: usize = 64 << 10;
/// Bytes of FUSE lines kept for the user's own mounts, and again for other users'.
pub const FUSE_BUDGET: usize = 1 << 20;

/// What a mount's filesystem type says holds its data (ADR-203 decision 2); `None` for a
/// pseudo filesystem or any type not listed, which is not sent.
#[must_use]
pub fn kind_of(fstype: &[u8]) -> Option<FsKind> {
    Some(match fstype {
        b"ext2" | b"ext3" | b"ext4" | b"btrfs" | b"xfs" | b"f2fs" | b"vfat" | b"exfat"
        | b"ntfs3" | b"zfs" | b"bcachefs" | b"erofs" | b"squashfs" | b"iso9660" | b"udf" => {
            FsKind::Local
        }
        b"tmpfs" | b"ramfs" => FsKind::Memory,
        b"overlay" => FsKind::Overlay,
        b"nfs" | b"nfs4" | b"cifs" | b"smb3" | b"9p" | b"ceph" | b"afs" => FsKind::Network,
        b"fuse" | b"fuseblk" => FsKind::Fuse,
        t if t.starts_with(b"fuse.") || t.starts_with(b"fuseblk.") => FsKind::Fuse,
        _ => return None,
    })
}

/// Decodes mountinfo's octal escapes: `\ooo` becomes the byte it names; any other
/// backslash stands as it is.
#[must_use]
pub fn unescape(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let octal = text.get(i + 1..i + 4).filter(|d| {
            text[i] == b'\\' && d.iter().all(|b| (b'0'..=b'7').contains(b)) && d[0] <= b'3'
        });
        if let Some(d) = octal {
            out.push((d[0] - b'0') << 6 | (d[1] - b'0') << 3 | (d[2] - b'0'));
            i += 4;
        } else {
            out.push(text[i]);
            i += 1;
        }
    }
    out
}

/// One mount the collector keeps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    /// Mount id: field 1, and what `statx`'s `STATX_MNT_ID` and `fdinfo`'s `mnt_id` give.
    pub id: u64,
    /// The mount it is mounted on.
    pub parent: u64,
    /// Its superblock's device, packed as a region's.
    pub dev: u32,
    /// The device's major number; 0 for a filesystem with no block device of its own.
    pub major: u32,
    /// Where it is mounted, decoded.
    pub point: Vec<u8>,
    /// Its type, decoded (`fuse.sshfs`).
    pub fstype: Vec<u8>,
    /// What holds its data; `None` for a pseudo filesystem.
    pub kind: Option<FsKind>,
    /// Its source, decoded.
    pub source: Vec<u8>,
    /// The superblock is read-only.
    pub read_only: bool,
    /// An overlay's `upperdir=`, decoded.
    pub upperdir: Option<Vec<u8>>,
    /// A FUSE mount's `user_id=`.
    pub user_id: Option<u32>,
}

/// The kept mounts and what reading them left out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MountTable {
    /// Kept mounts, in the table's order.
    pub mounts: Vec<Mount>,
    by_id: HashMap<u64, usize>,
    /// Lines past [`MAX_LINE`], read through and not kept; their mounts are unknown.
    pub long_lines: usize,
    /// Lines that did not parse.
    pub malformed: usize,
    /// FUSE lines read through past their budget: the user's own, then other users'.
    pub fuse_dropped: [usize; 2],
    /// Bytes read.
    pub bytes: usize,
}

impl MountTable {
    /// A table of these mounts, as if read in this order with nothing left out.
    #[cfg(test)]
    #[must_use]
    pub fn of(mounts: Vec<Mount>) -> Self {
        let by_id = mounts.iter().enumerate().map(|(i, m)| (m.id, i)).collect();
        Self {
            mounts,
            by_id,
            ..Self::default()
        }
    }

    /// The mount with this id.
    #[must_use]
    pub fn get(&self, id: u64) -> Option<&Mount> {
        self.by_id.get(&id).map(|&i| &self.mounts[i])
    }

    /// Whether some line was left out, so a mount id may be missing.
    #[must_use]
    pub fn cut(&self) -> bool {
        self.long_lines > 0 || self.fuse_dropped.iter().any(|&n| n > 0)
    }

    /// The topmost mount at `point`: the one no other mount there is mounted on, which is
    /// where a lookup of `point` lands. `None` when the table has no mount there, or
    /// several that claim to be topmost.
    #[must_use]
    pub fn topmost(&self, point: &[u8]) -> Option<&Mount> {
        let here: Vec<&Mount> = self.mounts.iter().filter(|m| m.point == point).collect();
        let mut top = here
            .iter()
            .filter(|m| !here.iter().any(|other| other.parent == m.id));
        let first = top.next()?;
        top.next().is_none().then_some(*first)
    }

    /// Whether the table has any mount at `point`.
    #[must_use]
    pub fn has_point(&self, point: &[u8]) -> bool {
        self.mounts.iter().any(|m| m.point == point)
    }

    /// Reads a mountinfo stream to its end, `own_uid`'s FUSE mounts kept within their
    /// own budget.
    ///
    /// # Errors
    /// A read error; a table cut by one is not returned.
    pub fn read(mut input: impl BufRead, own_uid: u32) -> io::Result<Self> {
        let mut table = Self::default();
        let mut line = Vec::new();
        let mut fuse_left = [FUSE_BUDGET; 2];
        loop {
            let (complete, more) = next_line(&mut input, &mut line, &mut table.bytes)?;
            if !complete {
                table.long_lines += 1;
            } else if !line.is_empty() {
                table.keep(&line, own_uid, &mut fuse_left);
            }
            if !more {
                return Ok(table);
            }
        }
    }

    /// Parses one whole line and keeps it, within the FUSE budgets.
    fn keep(&mut self, line: &[u8], own_uid: u32, fuse_left: &mut [usize; 2]) {
        let Some(mount) = parse_line(line) else {
            self.malformed += 1;
            return;
        };
        if mount.kind == Some(FsKind::Fuse) {
            let group = usize::from(mount.user_id != Some(own_uid));
            if fuse_left[group] < line.len() {
                fuse_left[group] = 0;
                self.fuse_dropped[group] += 1;
                return;
            }
            fuse_left[group] -= line.len();
        }
        self.by_id.insert(mount.id, self.mounts.len());
        self.mounts.push(mount);
    }
}

/// Reads one line into `line`, without its newline, holding at most [`MAX_LINE`] bytes.
/// Returns whether the line was whole (a longer one is read through and left empty) and
/// whether more input may follow.
fn next_line(
    input: &mut impl BufRead,
    line: &mut Vec<u8>,
    bytes: &mut usize,
) -> io::Result<(bool, bool)> {
    line.clear();
    let mut whole = true;
    loop {
        let buf = input.fill_buf()?;
        if buf.is_empty() {
            return Ok((whole, false));
        }
        let (chunk, done) = match buf.iter().position(|&b| b == b'\n') {
            Some(i) => (&buf[..i], Some(i + 1)),
            None => (buf, None),
        };
        if whole && line.len() + chunk.len() <= MAX_LINE {
            line.extend_from_slice(chunk);
        } else {
            whole = false;
            line.clear();
        }
        let used = done.unwrap_or(buf.len());
        *bytes += used;
        input.consume(used);
        if done.is_some() {
            return Ok((whole, true));
        }
    }
}

/// `major:minor` as two numbers.
fn device(field: &[u8]) -> Option<(u32, u32)> {
    let text = std::str::from_utf8(field).ok()?;
    let (major, minor) = text.split_once(':')?;
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// The value of `key=` among comma-separated super options, decoded. The kernel escapes a
/// comma inside a value, so splitting on commas is safe.
fn option<'a>(options: &'a [u8], key: &[u8]) -> Option<&'a [u8]> {
    options
        .split(|&b| b == b',')
        .find_map(|o| o.strip_prefix(key)?.strip_prefix(b"="))
}

/// One mountinfo line: `id parent major:minor root point options [optional...] - type
/// source super-options`.
#[must_use]
pub fn parse_line(line: &[u8]) -> Option<Mount> {
    let mut fields = line.split(|&b| b == b' ');
    let id = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
    let parent = std::str::from_utf8(fields.next()?).ok()?.parse().ok()?;
    let (major, minor) = device(fields.next()?)?;
    let _root = fields.next()?;
    let point = unescape(fields.next()?);
    let _options = fields.next()?;
    // Optional fields, up to the separator.
    fields.by_ref().find(|f| *f == b"-")?;
    let fstype = unescape(fields.next()?);
    let source = unescape(fields.next()?);
    let supers = fields.next()?;
    if fields.next().is_some() || !point.starts_with(b"/") {
        return None;
    }
    let kind = kind_of(&fstype);
    let decoded = |key: &[u8]| option(supers, key).map(unescape);
    Some(Mount {
        id,
        parent,
        dev: encode_dev(major, minor),
        major,
        point,
        kind,
        source,
        read_only: supers.split(|&b| b == b',').next() == Some(b"ro"),
        upperdir: (kind == Some(FsKind::Overlay))
            .then(|| decoded(b"upperdir"))
            .flatten(),
        user_id: (kind == Some(FsKind::Fuse))
            .then(|| decoded(b"user_id"))
            .flatten()
            .and_then(|v| std::str::from_utf8(&v).ok()?.parse().ok()),
        fstype,
    })
}

/// Whether `prefix` is `path` or one of its ancestors, component by component.
#[must_use]
pub fn is_under(path: &[u8], prefix: &[u8]) -> bool {
    prefix == b"/"
        || path == prefix
        || path
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.first() == Some(&b'/'))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOT: &[u8] =
        b"31 1 0:28 /root / rw,relatime shared:1 - btrfs /dev/mapper/root rw,ssd,subvol=/root";

    #[test]
    fn should_parse_a_line_with_optional_fields() {
        let m = parse_line(ROOT).unwrap();
        assert_eq!((m.id, m.parent, m.major), (31, 1, 0));
        assert_eq!(m.dev, encode_dev(0, 28));
        assert_eq!(m.point, b"/");
        assert_eq!(m.fstype, b"btrfs");
        assert_eq!(m.kind, Some(FsKind::Local));
        assert_eq!(m.source, b"/dev/mapper/root");
        assert!(!m.read_only);
        let none = b"40 31 259:3 / /boot ro,relatime - vfat /dev/nvme0n1p1 ro,fmask=0022";
        let m = parse_line(none).unwrap();
        assert!(m.read_only);
        assert_eq!((m.major, m.point.as_slice()), (259, &b"/boot"[..]));
    }

    #[test]
    fn should_decode_octal_escapes_and_nothing_else() {
        assert_eq!(unescape(br"/mnt/my\040disk"), b"/mnt/my disk");
        assert_eq!(unescape(br"a\011b\012c\134d"), b"a\tb\nc\\d");
        assert_eq!(unescape(br"\777"), br"\777", "past a byte: kept");
        assert_eq!(unescape(br"\12"), br"\12", "too short: kept");
        assert_eq!(unescape(br"end\"), br"end\");
        assert_eq!(
            unescape(br"\000"),
            b"\0",
            "a control byte decodes; it is sent replaced"
        );
        let line =
            br"50 31 0:60 / /home/u/sh\040fs rw - fuse.ssh\040fs u@h:/x\040y rw,user_id=1000";
        let m = parse_line(line).unwrap();
        assert_eq!(m.point, b"/home/u/sh fs");
        assert_eq!(m.fstype, b"fuse.ssh fs");
        assert_eq!(m.kind, Some(FsKind::Fuse));
        assert_eq!(m.user_id, Some(1000));
    }

    #[test]
    fn should_read_an_overlays_upper_layer_with_an_escaped_comma() {
        let line = br"60 31 0:70 / /var/lib/x/merged rw - overlay overlay rw,lowerdir=/a,upperdir=/var/lib/x\054y/diff,workdir=/w";
        let m = parse_line(line).unwrap();
        assert_eq!(m.kind, Some(FsKind::Overlay));
        assert_eq!(m.upperdir.as_deref(), Some(&b"/var/lib/x,y/diff"[..]));
    }

    #[test]
    fn should_sort_types_into_kinds_by_an_allowlist() {
        for (t, k) in [
            (&b"ext4"[..], Some(FsKind::Local)),
            (b"tmpfs", Some(FsKind::Memory)),
            (b"overlay", Some(FsKind::Overlay)),
            (b"nfs4", Some(FsKind::Network)),
            (b"fuse.sshfs", Some(FsKind::Fuse)),
            (b"fuseblk", Some(FsKind::Fuse)),
            (b"fusectl", None),
            (b"proc", None),
            (b"autofs", None),
            (b"devtmpfs", None),
            (b"ext5", None),
            (b"fuse", Some(FsKind::Fuse)),
        ] {
            assert_eq!(kind_of(t), k, "{}", String::from_utf8_lossy(t));
        }
    }

    #[test]
    fn should_refuse_malformed_lines() {
        for bad in [
            &b""[..],
            b"31 1 0:28 / / rw",
            b"x 1 0:28 / / rw - ext4 /dev/a rw",
            b"31 1 028 / / rw - ext4 /dev/a rw",
            b"31 1 0:28 / relative rw - ext4 /dev/a rw",
            b"31 1 0:28 / / rw - ext4 /dev/a rw extra",
            b"31 1 0:28 / / rw ext4 /dev/a rw",
        ] {
            assert_eq!(parse_line(bad), None, "{}", String::from_utf8_lossy(bad));
        }
    }

    fn fuse_line(id: u64, uid: u32, pad: usize) -> Vec<u8> {
        let mut line = format!("{id} 31 0:{id} / /f/{id}").into_bytes();
        line.extend(std::iter::repeat_n(b'x', pad));
        line.extend(format!(" rw - fuse.x src rw,user_id={uid}\n").bytes());
        line
    }

    #[test]
    fn should_keep_every_line_that_is_not_fuse_whatever_fuse_comes_first() {
        let mut text = Vec::new();
        text.extend_from_slice(ROOT);
        text.push(b'\n');
        // Another user's FUSE mounts past their budget, then the user's own, then a disk.
        for id in 100..200 {
            text.extend(fuse_line(id, 2000, 30 << 10));
        }
        for id in 300..302 {
            text.extend(fuse_line(id, 1000, 100));
        }
        text.extend_from_slice(b"400 31 8:17 / /run/media/u/usb rw - ext4 /dev/sdb1 rw\n");
        let table = MountTable::read(text.as_slice(), 1000).unwrap();
        assert!(table.get(31).is_some());
        assert!(table.get(400).is_some(), "the disk mounted last is kept");
        assert!(
            table.get(300).is_some() && table.get(301).is_some(),
            "the user's own FUSE"
        );
        let others = table
            .mounts
            .iter()
            .filter(|m| m.user_id == Some(2000))
            .count();
        assert!((30..40).contains(&others), "{others} kept within 1 MiB");
        assert_eq!(table.fuse_dropped, [0, 100 - others]);
        assert!(table.cut());
        assert_eq!(table.bytes, text.len());
    }

    #[test]
    fn should_read_a_line_past_its_bound_through_and_count_it() {
        let mut text = fuse_line(7, 0, MAX_LINE);
        text.extend_from_slice(ROOT);
        let table = MountTable::read(text.as_slice(), 0).unwrap();
        assert_eq!(table.long_lines, 1);
        assert_eq!(
            table.mounts.len(),
            1,
            "the root after it, with no newline at the end"
        );
        assert_eq!(table.mounts[0].id, 31);
        // Read a few bytes at a time, as the kernel's seq_file may hand them over.
        let slow = std::io::BufReader::with_capacity(7, text.as_slice());
        assert_eq!(MountTable::read(slow, 0).unwrap(), table);
    }

    #[test]
    fn should_find_the_topmost_of_stacked_mounts() {
        let at = |id, parent, point: &[u8], fstype: &[u8]| Mount {
            id,
            parent,
            dev: 0,
            major: 0,
            point: point.to_vec(),
            kind: kind_of(fstype),
            fstype: fstype.to_vec(),
            source: Vec::new(),
            read_only: false,
            upperdir: None,
            user_id: None,
        };
        let table = MountTable::of(vec![
            at(1, 0, b"/", b"btrfs"),
            at(2, 1, b"/efi", b"autofs"),
            at(3, 2, b"/efi", b"vfat"),
        ]);
        assert_eq!(table.topmost(b"/efi").map(|m| m.id), Some(3));
        assert_eq!(table.topmost(b"/").map(|m| m.id), Some(1));
        assert_eq!(table.topmost(b"/srv"), None);
        assert!(is_under(b"/var/lib/docker/x", b"/var/lib"));
        assert!(is_under(b"/var", b"/"));
        assert!(!is_under(b"/variable", b"/var"));
    }
}
