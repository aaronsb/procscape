//! Length-prefixed frames: a little-endian `u32` byte count, then a `postcard` payload.
//!
//! Both directions reuse a caller-owned buffer so steady-state traffic does not allocate.

use std::io::{self, Read, Write};

use serde::{Serialize, de::DeserializeOwned};

/// Largest frame either side accepts. A full snapshot at the reference scale is ~5 MB.
pub const MAX_FRAME: usize = 256 << 20;

fn invalid(e: impl std::fmt::Display) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

/// Encodes `value` as one length-prefixed frame, replacing the contents of `buf`.
///
/// # Errors
/// Fails if encoding fails or the frame exceeds [`MAX_FRAME`].
pub fn encode_frame<T: Serialize>(value: &T, buf: &mut Vec<u8>) -> io::Result<()> {
    buf.clear();
    buf.extend_from_slice(&[0; 4]);
    let mut encoded = postcard::to_extend(value, std::mem::take(buf)).map_err(invalid)?;
    let len = encoded.len() - 4;
    let prefix = u32::try_from(len)
        .ok()
        .filter(|_| len <= MAX_FRAME)
        .map(u32::to_le_bytes);
    if let Some(prefix) = prefix {
        encoded[..4].copy_from_slice(&prefix);
    }
    *buf = encoded;
    if prefix.is_none() {
        buf.clear();
        return Err(invalid(format!("frame of {len} bytes exceeds the limit")));
    }
    Ok(())
}

/// Encodes `value` into `buf` and writes it as one frame.
///
/// # Errors
/// Fails if encoding fails, the frame exceeds [`MAX_FRAME`], or the writer fails.
pub fn write_frame<W: Write, T: Serialize>(
    writer: &mut W,
    value: &T,
    buf: &mut Vec<u8>,
) -> io::Result<()> {
    encode_frame(value, buf)?;
    writer.write_all(buf)
}

/// Largest frame a collector accepts from a viewer; client frames are a few bytes.
pub const MAX_CLIENT_FRAME: usize = 1024;

/// Reads one frame of at most `limit` bytes into `buf` and decodes it.
///
/// # Errors
/// Fails on end of stream, a frame over `limit`, or a payload that does not decode.
pub fn read_frame<R: Read, T: DeserializeOwned>(
    reader: &mut R,
    buf: &mut Vec<u8>,
    limit: usize,
) -> io::Result<T> {
    let mut prefix = [0; 4];
    reader.read_exact(&mut prefix)?;
    let len = u32::from_le_bytes(prefix) as usize;
    if len > limit {
        return Err(invalid(format!("frame of {len} bytes exceeds the limit")));
    }
    buf.resize(len, 0);
    reader.read_exact(buf)?;
    postcard::from_bytes(buf).map_err(invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ClientFrame, PROTOCOL_VERSION, PeerRule, ProcessId, ServerFrame};

    #[test]
    fn should_round_trip_frames_in_sequence() {
        let mut wire = Vec::new();
        let mut buf = Vec::new();
        let hello = ServerFrame::Hello {
            version: PROTOCOL_VERSION,
            collector_pid: 42,
            raw_addresses: false,
            peer: PeerRule::CodeRequired,
            privileged: true,
        };
        let focus = ClientFrame::Focus(Some(ProcessId {
            pid: 7,
            start_ticks: 99,
        }));
        write_frame(&mut wire, &hello, &mut buf).unwrap();
        write_frame(&mut wire, &focus, &mut buf).unwrap();

        let mut reader = wire.as_slice();
        let a: ServerFrame = read_frame(&mut reader, &mut buf, MAX_FRAME).unwrap();
        let b: ClientFrame = read_frame(&mut reader, &mut buf, MAX_FRAME).unwrap();
        assert_eq!((a, b), (hello, focus));
        assert!(reader.is_empty());
    }

    #[test]
    fn should_refuse_oversized_length_prefix() {
        let bogus = u32::MAX.to_le_bytes();
        let mut reader = bogus.as_slice();
        let err = read_frame::<_, ClientFrame>(&mut reader, &mut Vec::new(), MAX_CLIENT_FRAME)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn should_report_truncated_frame_as_eof() {
        let mut wire = Vec::new();
        write_frame(&mut wire, &ClientFrame::Resync, &mut Vec::new()).unwrap();
        wire.truncate(wire.len() - 1);
        let err = read_frame::<_, ClientFrame>(&mut wire.as_slice(), &mut Vec::new(), MAX_FRAME)
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn should_keep_hello_as_the_first_variant() {
        let mut wire = Vec::new();
        let hello = ServerFrame::Hello {
            version: 4,
            collector_pid: 1,
            raw_addresses: true,
            peer: PeerRule::Launched,
            privileged: false,
        };
        write_frame(&mut wire, &hello, &mut Vec::new()).unwrap();
        // Discriminant 0, then version and pid as one-byte varints, the flag, the rule, and
        // whether the run is privileged.
        assert_eq!(&wire[4..], &[0, 4, 1, 1, 1, 0]);
    }
}
