//! Memory regions and their compact encoding (SPEC §3.3): each start is sent as the gap after
//! the previous region's end, and each size as a length, so postcard's varints stay short.

use std::fmt;

use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    de::{self, SeqAccess, Visitor},
    ser::SerializeSeq,
};

use crate::PathId;

/// Region permissions as bit flags.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Perms(pub u8);

impl Perms {
    /// Readable.
    pub const READ: u8 = 1;
    /// Writable.
    pub const WRITE: u8 = 2;
    /// Executable.
    pub const EXEC: u8 = 4;
    /// Shared mapping (`s` rather than `p` in `maps`).
    pub const SHARED: u8 = 8;

    /// Whether the region is readable.
    #[must_use]
    pub fn read(self) -> bool {
        self.0 & Self::READ != 0
    }
    /// Whether the region is writable.
    #[must_use]
    pub fn write(self) -> bool {
        self.0 & Self::WRITE != 0
    }
    /// Whether the region is executable.
    #[must_use]
    pub fn exec(self) -> bool {
        self.0 & Self::EXEC != 0
    }
    /// Whether the mapping is shared.
    #[must_use]
    pub fn shared(self) -> bool {
        self.0 & Self::SHARED != 0
    }
}

impl fmt::Display for Perms {
    /// Formats as `maps` does, e.g. `r-xp`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let flag = |on, c| if on { c } else { '-' };
        write!(
            f,
            "{}{}{}{}",
            flag(self.read(), 'r'),
            flag(self.write(), 'w'),
            flag(self.exec(), 'x'),
            if self.shared() { 's' } else { 'p' }
        )
    }
}

/// Packs a device number as the kernel's `new_encode_dev` does, so common devices fit in a
/// three-byte varint: minor's low byte, then major, then minor's remaining bits.
#[must_use]
pub fn encode_dev(major: u32, minor: u32) -> u32 {
    (minor & 0xff) | (major << 8) | ((minor & !0xff) << 12)
}

/// Unpacks [`encode_dev`] into `(major, minor)`.
#[must_use]
pub fn decode_dev(dev: u32) -> (u32, u32) {
    ((dev >> 8) & 0xfff, (dev & 0xff) | ((dev >> 12) & !0xff))
}

/// One line of `/proc/PID/maps`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Region {
    /// First address.
    pub start: u64,
    /// One past the last address.
    pub end: u64,
    /// Permissions.
    pub perms: Perms,
    /// Offset into the mapped file.
    pub offset: u64,
    /// Device in the kernel's compact `new_encode_dev` form; see [`encode_dev`].
    pub dev: u32,
    /// Inode of the mapped file, zero if none.
    pub inode: u64,
    /// Path or pseudo-path.
    pub path: PathId,
}

impl Region {
    /// Size in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.end - self.start
    }

    /// Whether the region covers no bytes.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.end == self.start
    }
}

/// Regions sorted by start address, serialized gap-and-length encoded.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Regions(pub Vec<Region>);

/// The on-wire form of one region.
type WireRegion = (u64, u64, Perms, u64, u32, u64, PathId);

impl Serialize for Regions {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut seq = serializer.serialize_seq(Some(self.0.len()))?;
        let mut previous_end = 0;
        for r in &self.0 {
            let gap = r.start.checked_sub(previous_end).ok_or_else(|| {
                serde::ser::Error::custom("regions must be sorted and non-overlapping")
            })?;
            let wire: WireRegion = (gap, r.len(), r.perms, r.offset, r.dev, r.inode, r.path);
            seq.serialize_element(&wire)?;
            previous_end = r.end;
        }
        seq.end()
    }
}

impl<'de> Deserialize<'de> for Regions {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct RegionsVisitor;

        impl<'de> Visitor<'de> for RegionsVisitor {
            type Value = Regions;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a sequence of gap-encoded regions")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Regions, A::Error> {
                let mut regions = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(1 << 16));
                let mut previous_end: u64 = 0;
                while let Some((gap, len, perms, offset, dev, inode, path)) =
                    seq.next_element::<WireRegion>()?
                {
                    let start = previous_end
                        .checked_add(gap)
                        .ok_or_else(|| de::Error::custom("region start overflows"))?;
                    let end = start
                        .checked_add(len)
                        .ok_or_else(|| de::Error::custom("region end overflows"))?;
                    regions.push(Region {
                        start,
                        end,
                        perms,
                        offset,
                        dev,
                        inode,
                        path,
                    });
                    previous_end = end;
                }
                Ok(Regions(regions))
            }
        }

        deserializer.deserialize_seq(RegionsVisitor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(start: u64, end: u64, path: u32) -> Region {
        Region {
            start,
            end,
            perms: Perms(Perms::READ | Perms::EXEC),
            offset: 0x1000,
            dev: encode_dev(259, 2),
            inode: 1_234_567,
            path: PathId(path),
        }
    }

    #[test]
    fn should_round_trip_regions_through_postcard() {
        let regions = Regions(vec![
            region(0x5555_0000_0000, 0x5555_0000_2000, 1),
            region(0x5555_0000_2000, 0x5555_0001_0000, 1),
            region(0x7fff_f000_0000, 0x7fff_f002_1000, 0),
        ]);
        let bytes = postcard::to_stdvec(&regions).unwrap();
        assert_eq!(postcard::from_bytes::<Regions>(&bytes).unwrap(), regions);
    }

    #[test]
    fn should_encode_adjacent_regions_compactly() {
        let regions = Regions(vec![
            region(0x5555_0000_0000, 0x5555_0000_2000, 1),
            region(0x5555_0000_2000, 0x5555_0000_3000, 1),
        ]);
        let one = postcard::to_stdvec(&Regions(regions.0[..1].to_vec())).unwrap();
        let two = postcard::to_stdvec(&regions).unwrap();
        // gap 0 (1) + length 0x1000 (2) + perms (1) + offset 0x1000 (2) + dev 259:2 (3)
        // + inode (3) + path (1). An absolute start alone would cost 7 bytes.
        assert_eq!(two.len() - one.len(), 13);
    }

    #[test]
    fn should_round_trip_device_numbers() {
        for (major, minor) in [(0, 0), (8, 1), (259, 2), (0, 37), (4095, 0xf_ffff)] {
            assert_eq!(decode_dev(encode_dev(major, minor)), (major, minor));
        }
        assert_eq!(encode_dev(259, 2), 0x1_0302);
    }

    #[test]
    fn should_refuse_unsorted_regions() {
        let regions = Regions(vec![region(0x2000, 0x3000, 0), region(0x1000, 0x1800, 0)]);
        assert!(postcard::to_stdvec(&regions).is_err());
    }

    #[test]
    fn should_format_perms_like_maps() {
        assert_eq!(Perms(Perms::READ | Perms::EXEC).to_string(), "r-xp");
        assert_eq!(
            Perms(Perms::READ | Perms::WRITE | Perms::SHARED).to_string(),
            "rw-s"
        );
        assert_eq!(Perms(0).to_string(), "---p");
    }
}
