//! Wire types and length-prefixed framing shared by `procscape-collector` and the `procscape` viewer.
//!
//! The encoding is versioned binary (`postcard`); see `docs/SPEC.md` §2–3.

/// Protocol version carried in the handshake; bumped on any incompatible change.
pub const PROTOCOL_VERSION: u32 = 0;
