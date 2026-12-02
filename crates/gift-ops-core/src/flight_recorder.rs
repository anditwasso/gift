// SPDX-License-Identifier: MPL-2.0
//! `GFTREC01` deterministic flight-recorder frame encoder/decoder with
//! tamper-evident SHA-256 checksum and causal hash-chain verification.
//!
//! Wire layout (all integers little-endian):
//! - `[0..8]`   : magic `b"GFTREC01"`
//! - `[8..10]`  : format version (`u16` = 1)
//! - `[10..12]` : frame kind (`u16`)
//! - `[12..20]` : monotonic sequence number (`u64`)
//! - `[20..28]` : deterministic logical tick (`u64`)
//! - `[28..36]` : fuel remaining (`u64`)
//! - `[36..68]` : previous frame checksum (`[u8; 32]`, all zeroes for genesis frame)
//! - `[68..72]` : payload length (`u32`, capped at `MAX_FRAME_PAYLOAD_BYTES`)
//! - `[72..72+N]`       : payload bytes
//! - `[72+N..72+N+32]`  : SHA-256(`b"GFTREC01-FRAME-V1\0" || header[0..72] || payload`)

use std::fmt;

use gift_ir::hash::sha256;

/// Canonical 8-byte magic prefix for `GFTREC01` flight-recorder frames.
pub const GFTREC01_MAGIC: [u8; 8] = *b"GFTREC01";
/// Wire format version for `GFTREC01`.
pub const GFTREC01_VERSION: u16 = 1;
/// Fixed header size in bytes.
pub const GFTREC01_HEADER_LEN: usize = 72;
/// Fixed trailing SHA-256 checksum size in bytes.
pub const GFTREC01_CHECKSUM_LEN: usize = 32;
/// Minimum valid frame size in bytes (empty payload).
pub const GFTREC01_MIN_FRAME_LEN: usize = GFTREC01_HEADER_LEN + GFTREC01_CHECKSUM_LEN;
/// Fail-closed upper bound on a single frame's payload length (1 MiB).
pub const MAX_FRAME_PAYLOAD_BYTES: usize = 1024 * 1024;

const CHECKSUM_DOMAIN: &[u8] = b"GFTREC01-FRAME-V1\0";

/// Discriminant for deterministic flight-recorder event frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum FrameKind {
    Step = 1,
    Effect = 2,
    Checkpoint = 3,
    AmbiguousHalt = 4,
    ShredTombstone = 5,
}

impl FrameKind {
    /// Returns the canonical `u16` wire discriminant for `self`.
    #[must_use]
    pub const fn to_u16(self) -> u16 {
        self as u16
    }

    /// Decodes a `FrameKind` from its raw `u16` wire discriminant.
    #[must_use]
    pub const fn from_u16(raw: u16) -> Option<Self> {
        match raw {
            1 => Some(Self::Step),
            2 => Some(Self::Effect),
            3 => Some(Self::Checkpoint),
            4 => Some(Self::AmbiguousHalt),
            5 => Some(Self::ShredTombstone),
            _ => None,
        }
    }
}

/// A single deterministic `GFTREC01` flight-recorder frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlightRecordFrame {
    pub seq: u64,
    pub logical_tick: u64,
    pub fuel_remaining: u64,
    pub kind: FrameKind,
    pub prev_frame_hash: [u8; 32],
    pub payload: Vec<u8>,
}

/// A verified decoded `GFTREC01` frame together with its tamper-evident SHA-256 checksum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedFlightFrame {
    pub frame: FlightRecordFrame,
    pub checksum: [u8; 32],
}

/// Fail-closed decode/verification errors for `GFTREC01` frames and streams.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlightRecordError {
    TruncatedHeader {
        expected: usize,
        actual: usize,
    },
    InvalidMagic([u8; 8]),
    UnsupportedVersion(u16),
    UnknownFrameKind(u16),
    PayloadTooLarge {
        len: usize,
        max: usize,
    },
    TruncatedFrame {
        expected_total: usize,
        actual: usize,
    },
    TrailingBytes {
        expected_total: usize,
        actual: usize,
    },
    ChecksumMismatch {
        expected: [u8; 32],
        actual: [u8; 32],
    },
    ChainBroken {
        seq: u64,
        expected_prev: [u8; 32],
        actual_prev: [u8; 32],
    },
    NonMonotonicSeq {
        expected: u64,
        actual: u64,
    },
}

impl fmt::Display for FlightRecordError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TruncatedHeader { expected, actual } => {
                write!(
                    f,
                    "GFTREC01 truncated header: expected at least {expected} bytes, got {actual}"
                )
            }
            Self::InvalidMagic(m) => write!(f, "GFTREC01 invalid magic header: {m:?}"),
            Self::UnsupportedVersion(v) => write!(f, "GFTREC01 unsupported format version: {v}"),
            Self::UnknownFrameKind(k) => write!(f, "GFTREC01 unknown frame kind: {k}"),
            Self::PayloadTooLarge { len, max } => {
                write!(
                    f,
                    "GFTREC01 payload length {len} exceeds maximum {max} bytes"
                )
            }
            Self::TruncatedFrame {
                expected_total,
                actual,
            } => {
                write!(
                    f,
                    "GFTREC01 truncated frame: expected {expected_total} bytes, got {actual}"
                )
            }
            Self::TrailingBytes {
                expected_total,
                actual,
            } => {
                write!(
                    f,
                    "GFTREC01 trailing bytes: expected {expected_total} bytes, got {actual}"
                )
            }
            Self::ChecksumMismatch { .. } => write!(f, "GFTREC01 tamper-evident checksum mismatch"),
            Self::ChainBroken { seq, .. } => {
                write!(
                    f,
                    "GFTREC01 broken causal prev_frame_hash chain at seq {seq}"
                )
            }
            Self::NonMonotonicSeq { expected, actual } => {
                write!(
                    f,
                    "GFTREC01 non-monotonic sequence number: expected {expected}, got {actual}"
                )
            }
        }
    }
}

impl std::error::Error for FlightRecordError {}

fn compute_frame_checksum(header_and_payload: &[u8]) -> [u8; 32] {
    let mut preimage = Vec::with_capacity(CHECKSUM_DOMAIN.len() + header_and_payload.len());
    preimage.extend_from_slice(CHECKSUM_DOMAIN);
    preimage.extend_from_slice(header_and_payload);
    sha256(&preimage)
}

fn read_u16_le(bytes: &[u8], start: usize) -> Result<u16, FlightRecordError> {
    let slice = bytes
        .get(start..start + 2)
        .ok_or(FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    let arr: [u8; 2] = slice
        .try_into()
        .map_err(|_| FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    Ok(u16::from_le_bytes(arr))
}

fn read_u32_le(bytes: &[u8], start: usize) -> Result<u32, FlightRecordError> {
    let slice = bytes
        .get(start..start + 4)
        .ok_or(FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    let arr: [u8; 4] = slice
        .try_into()
        .map_err(|_| FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    Ok(u32::from_le_bytes(arr))
}

fn read_u64_le(bytes: &[u8], start: usize) -> Result<u64, FlightRecordError> {
    let slice = bytes
        .get(start..start + 8)
        .ok_or(FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    let arr: [u8; 8] = slice
        .try_into()
        .map_err(|_| FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    Ok(u64::from_le_bytes(arr))
}

/// Encodes a single `FlightRecordFrame` into its canonical `GFTREC01` binary representation,
/// returning `(encoded_bytes, checksum)`.
///
/// # Errors
///
/// Returns [`FlightRecordError::PayloadTooLarge`] if `frame.payload.len()` exceeds
/// [`MAX_FRAME_PAYLOAD_BYTES`] or `u32::MAX`.
pub fn encode_frame(frame: &FlightRecordFrame) -> Result<(Vec<u8>, [u8; 32]), FlightRecordError> {
    if frame.payload.len() > MAX_FRAME_PAYLOAD_BYTES {
        return Err(FlightRecordError::PayloadTooLarge {
            len: frame.payload.len(),
            max: MAX_FRAME_PAYLOAD_BYTES,
        });
    }
    let payload_len =
        u32::try_from(frame.payload.len()).map_err(|_| FlightRecordError::PayloadTooLarge {
            len: frame.payload.len(),
            max: MAX_FRAME_PAYLOAD_BYTES,
        })?;

    let mut out = Vec::with_capacity(GFTREC01_MIN_FRAME_LEN + frame.payload.len());
    out.extend_from_slice(&GFTREC01_MAGIC);
    out.extend_from_slice(&GFTREC01_VERSION.to_le_bytes());
    out.extend_from_slice(&frame.kind.to_u16().to_le_bytes());
    out.extend_from_slice(&frame.seq.to_le_bytes());
    out.extend_from_slice(&frame.logical_tick.to_le_bytes());
    out.extend_from_slice(&frame.fuel_remaining.to_le_bytes());
    out.extend_from_slice(&frame.prev_frame_hash);
    out.extend_from_slice(&payload_len.to_le_bytes());
    out.extend_from_slice(&frame.payload);

    let checksum = compute_frame_checksum(&out);
    out.extend_from_slice(&checksum);
    Ok((out, checksum))
}

fn decode_prefix_frame(bytes: &[u8]) -> Result<(DecodedFlightFrame, usize), FlightRecordError> {
    if bytes.len() < GFTREC01_HEADER_LEN {
        return Err(FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        });
    }

    let mut magic = [0u8; 8];
    let magic_slice = bytes.get(0..8).ok_or(FlightRecordError::TruncatedHeader {
        expected: GFTREC01_HEADER_LEN,
        actual: bytes.len(),
    })?;
    magic.copy_from_slice(magic_slice);
    if magic != GFTREC01_MAGIC {
        return Err(FlightRecordError::InvalidMagic(magic));
    }

    let version = read_u16_le(bytes, 8)?;
    if version != GFTREC01_VERSION {
        return Err(FlightRecordError::UnsupportedVersion(version));
    }

    let raw_kind = read_u16_le(bytes, 10)?;
    let kind =
        FrameKind::from_u16(raw_kind).ok_or(FlightRecordError::UnknownFrameKind(raw_kind))?;

    let seq = read_u64_le(bytes, 12)?;
    let logical_tick = read_u64_le(bytes, 20)?;
    let fuel_remaining = read_u64_le(bytes, 28)?;
    let mut prev_frame_hash = [0u8; 32];
    let prev_slice = bytes
        .get(36..68)
        .ok_or(FlightRecordError::TruncatedHeader {
            expected: GFTREC01_HEADER_LEN,
            actual: bytes.len(),
        })?;
    prev_frame_hash.copy_from_slice(prev_slice);

    let payload_len_u32 = read_u32_le(bytes, 68)?;
    let payload_len =
        usize::try_from(payload_len_u32).map_err(|_| FlightRecordError::PayloadTooLarge {
            len: usize::MAX,
            max: MAX_FRAME_PAYLOAD_BYTES,
        })?;
    if payload_len > MAX_FRAME_PAYLOAD_BYTES {
        return Err(FlightRecordError::PayloadTooLarge {
            len: payload_len,
            max: MAX_FRAME_PAYLOAD_BYTES,
        });
    }

    let payload_end =
        GFTREC01_HEADER_LEN
            .checked_add(payload_len)
            .ok_or(FlightRecordError::PayloadTooLarge {
                len: payload_len,
                max: MAX_FRAME_PAYLOAD_BYTES,
            })?;
    let total_len = payload_end.checked_add(GFTREC01_CHECKSUM_LEN).ok_or(
        FlightRecordError::PayloadTooLarge {
            len: payload_len,
            max: MAX_FRAME_PAYLOAD_BYTES,
        },
    )?;

    let body_and_header = bytes
        .get(..payload_end)
        .ok_or(FlightRecordError::TruncatedFrame {
            expected_total: total_len,
            actual: bytes.len(),
        })?;
    let checksum_slice =
        bytes
            .get(payload_end..total_len)
            .ok_or(FlightRecordError::TruncatedFrame {
                expected_total: total_len,
                actual: bytes.len(),
            })?;
    let mut stored_checksum = [0u8; 32];
    stored_checksum.copy_from_slice(checksum_slice);
    let computed_checksum = compute_frame_checksum(body_and_header);
    if stored_checksum != computed_checksum {
        return Err(FlightRecordError::ChecksumMismatch {
            expected: computed_checksum,
            actual: stored_checksum,
        });
    }

    let payload = bytes
        .get(GFTREC01_HEADER_LEN..payload_end)
        .ok_or(FlightRecordError::TruncatedFrame {
            expected_total: total_len,
            actual: bytes.len(),
        })?
        .to_vec();

    let frame = FlightRecordFrame {
        seq,
        logical_tick,
        fuel_remaining,
        kind,
        prev_frame_hash,
        payload,
    };
    Ok((
        DecodedFlightFrame {
            frame,
            checksum: stored_checksum,
        },
        total_len,
    ))
}

/// Decodes and verifies a single `GFTREC01` frame, rejecting truncated, corrupted,
/// or trailing bytes fail-closed.
///
/// # Errors
///
/// Returns [`FlightRecordError`] if the header is truncated, magic/version/kind is
/// invalid, payload exceeds [`MAX_FRAME_PAYLOAD_BYTES`], checksum verification fails,
/// or unparsed trailing bytes remain after the frame.
pub fn decode_frame(bytes: &[u8]) -> Result<DecodedFlightFrame, FlightRecordError> {
    let (decoded, consumed) = decode_prefix_frame(bytes)?;
    if consumed != bytes.len() {
        return Err(FlightRecordError::TrailingBytes {
            expected_total: consumed,
            actual: bytes.len(),
        });
    }
    Ok(decoded)
}

/// Encodes a causally chained stream of `GFTREC01` frames, returning `(stream_bytes, tip_checksum)`.
///
/// Enforces monotonic sequence numbers (`0, 1, 2, ...`) and exact `prev_frame_hash` linkage.
///
/// # Errors
///
/// Returns [`FlightRecordError::NonMonotonicSeq`] if a frame sequence number is out of order,
/// [`FlightRecordError::ChainBroken`] if `prev_frame_hash` does not match the prior frame's
/// checksum, or [`FlightRecordError::PayloadTooLarge`] if any frame exceeds [`MAX_FRAME_PAYLOAD_BYTES`].
pub fn encode_stream(
    frames: &[FlightRecordFrame],
) -> Result<(Vec<u8>, [u8; 32]), FlightRecordError> {
    let mut out = Vec::new();
    let mut prev_hash = [0u8; 32];
    for (idx, frame) in frames.iter().enumerate() {
        let expected_seq = idx as u64;
        if frame.seq != expected_seq {
            return Err(FlightRecordError::NonMonotonicSeq {
                expected: expected_seq,
                actual: frame.seq,
            });
        }
        if frame.prev_frame_hash != prev_hash {
            return Err(FlightRecordError::ChainBroken {
                seq: frame.seq,
                expected_prev: prev_hash,
                actual_prev: frame.prev_frame_hash,
            });
        }
        let (encoded, checksum) = encode_frame(frame)?;
        out.extend_from_slice(&encoded);
        prev_hash = checksum;
    }
    Ok((out, prev_hash))
}

/// Decodes and verifies an entire `GFTREC01` stream, checking every frame's checksum,
/// monotonic sequence numbers, and causal `prev_frame_hash` chain fail-closed.
///
/// # Errors
///
/// Returns [`FlightRecordError`] if any frame fails header/checksum decoding, sequence
/// numbers are non-monotonic, or `prev_frame_hash` fails to match the preceding frame.
pub fn decode_stream(bytes: &[u8]) -> Result<Vec<DecodedFlightFrame>, FlightRecordError> {
    let mut frames = Vec::new();
    let mut offset = 0usize;
    let mut expected_prev = [0u8; 32];
    let mut expected_seq = 0u64;

    while let Some(rest) = bytes.get(offset..) {
        if rest.is_empty() {
            break;
        }
        let (decoded, consumed) = decode_prefix_frame(rest)?;
        if decoded.frame.seq != expected_seq {
            return Err(FlightRecordError::NonMonotonicSeq {
                expected: expected_seq,
                actual: decoded.frame.seq,
            });
        }
        if decoded.frame.prev_frame_hash != expected_prev {
            return Err(FlightRecordError::ChainBroken {
                seq: decoded.frame.seq,
                expected_prev,
                actual_prev: decoded.frame.prev_frame_hash,
            });
        }
        expected_prev = decoded.checksum;
        expected_seq = expected_seq.saturating_add(1);
        offset = offset.checked_add(consumed).unwrap_or(bytes.len());
        frames.push(decoded);
    }

    Ok(frames)
}

/// Stateful builder for creating a causally chained `GFTREC01` stream.
#[derive(Debug, Clone, Default)]
pub struct FlightRecorderBuilder {
    frames: Vec<FlightRecordFrame>,
    tip_hash: [u8; 32],
}

impl FlightRecorderBuilder {
    /// Creates an empty [`FlightRecorderBuilder`] initialized at the genesis hash.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a new frame linked to the previous frame's SHA-256 checksum.
    ///
    /// # Errors
    ///
    /// Returns [`FlightRecordError::PayloadTooLarge`] if `payload.len()` exceeds
    /// [`MAX_FRAME_PAYLOAD_BYTES`].
    pub fn push(
        &mut self,
        kind: FrameKind,
        logical_tick: u64,
        fuel_remaining: u64,
        payload: Vec<u8>,
    ) -> Result<[u8; 32], FlightRecordError> {
        let frame = FlightRecordFrame {
            seq: self.frames.len() as u64,
            logical_tick,
            fuel_remaining,
            kind,
            prev_frame_hash: self.tip_hash,
            payload,
        };
        let (_bytes, checksum) = encode_frame(&frame)?;
        self.frames.push(frame);
        self.tip_hash = checksum;
        Ok(checksum)
    }

    /// Returns the SHA-256 checksum of the most recently appended frame (zeroes if empty).
    #[must_use]
    pub fn tip_hash(&self) -> [u8; 32] {
        self.tip_hash
    }

    /// Finalizes the recorded frames into canonical `GFTREC01` stream bytes and tip hash.
    ///
    /// # Errors
    ///
    /// Returns [`FlightRecordError`] if stream serialization or chain validation fails.
    pub fn finish(&self) -> Result<(Vec<u8>, [u8; 32]), FlightRecordError> {
        encode_stream(&self.frames)
    }
}

#[cfg(test)]
#[path = "flight_recorder_tests.rs"]
mod tests;
