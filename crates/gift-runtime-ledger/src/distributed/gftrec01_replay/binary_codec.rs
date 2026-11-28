//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Canonical `GFTREC01` binary wire format encoder and decoder.

const BUF_CAP_4K: usize = 4_096;
use super::crypto::{blake3_bytes, bytes_to_hex};
use super::types::{
    GftRec01Trace, PortDirection, PortFaultKind, PortOutcome, RecordedPortFrame, RedactionPolicy,
    ReplayError,
};
use super::{GFTREC01_BINARY_MAGIC, GFTREC01_MAGIC};
use crate::zone_c_host_adapters::HostPortKind;
use std::collections::{BTreeMap, BTreeSet};

impl GftRec01Trace {
    /// Encodes the full `GftRec01Trace` into canonical `GFTREC01` binary wire format
    /// containing per-frame `prio`/`node` metadata, chained BLAKE3 frame digests,
    /// and a trailing BLAKE3 trace integrity digest.
    pub fn to_binary_bytes(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(&GFTREC01_BINARY_MAGIC);
        out.extend_from_slice(&self.version.to_be_bytes());
        out.extend_from_slice(&self.seed.to_be_bytes());
        encode_bin_str(&mut out, &self.redaction_policy.replacement);
        out.push(u8::from(self.redaction_policy.redact_inline_credentials));
        out.extend_from_slice(&(self.redaction_policy.sensitive_keys.len() as u32).to_be_bytes());
        for key in &self.redaction_policy.sensitive_keys {
            encode_bin_str(&mut out, key);
        }
        out.extend_from_slice(&(self.frames.len() as u32).to_be_bytes());

        let mut prev_blake3 = blake3_bytes("gift.gftrec01.genesis.v1", &out);
        for frame in &self.frames {
            let encoded = encode_binary_frame(frame, &prev_blake3);
            prev_blake3 = encoded.frame_blake3;
            out.extend_from_slice(&encoded.wire_bytes);
        }

        encode_bin_str(&mut out, &self.chain_sha256);
        out.extend_from_slice(&self.chain_fnv1a.to_be_bytes());
        let trace_blake3 = blake3_bytes("gift.gftrec01.trace.v1", &out);
        out.extend_from_slice(&trace_blake3);
        out
    }

    /// Decodes a `GftRec01Trace` from canonical `GFTREC01` binary wire bytes,
    /// verifying all frame-level and trace-level BLAKE3 digests.
    pub fn from_binary_bytes(bytes: &[u8]) -> Result<Self, ReplayError> {
        if bytes.len() < 32 {
            return Err(ReplayError::BinaryDecodeError {
                offset: 0,
                message: "truncated GFTREC01 binary trace (missing trailer)".to_string(),
            });
        }
        let body_len = bytes.len() - 32;
        let body = bytes
            .get(..body_len)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: 0,
                message: "invalid GFTREC01 binary body slice".to_string(),
            })?;
        let trailer_slice =
            bytes
                .get(body_len..)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: body_len,
                    message: "missing GFTREC01 BLAKE3 trailer".to_string(),
                })?;
        let expected_trace_b3 = blake3_bytes("gift.gftrec01.trace.v1", body);
        if trailer_slice != expected_trace_b3.as_slice() {
            return Err(ReplayError::Blake3DigestMismatch {
                expected: bytes_to_hex(&expected_trace_b3),
                found: bytes_to_hex(trailer_slice),
            });
        }

        let mut reader = BinaryReader::new(body);
        let magic_bytes = reader.read_exact_array::<8>()?;
        if magic_bytes != GFTREC01_BINARY_MAGIC {
            return Err(ReplayError::InvalidMagic {
                expected: GFTREC01_MAGIC.to_string(),
                found: String::from_utf8_lossy(&magic_bytes).into_owned(),
            });
        }
        let version = reader.read_u32()?;
        let seed = reader.read_u64()?;
        let replacement = reader.read_str()?;
        let redact_inline_credentials = reader.read_u8()? != 0;
        let key_count = reader.read_u32()? as usize;
        let mut sensitive_keys = BTreeSet::new();
        for _ in 0..key_count {
            sensitive_keys.insert(reader.read_str()?);
        }
        let frame_count = reader.read_u32()? as usize;

        let header_slice =
            body.get(..reader.pos)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: reader.pos,
                    message: "invalid GFTREC01 header slice".to_string(),
                })?;
        let mut prev_blake3 = blake3_bytes("gift.gftrec01.genesis.v1", header_slice);

        let mut frames = Vec::with_capacity(frame_count.min(BUF_CAP_4K));
        for _ in 0..frame_count {
            let decoded = decode_binary_frame_from_reader(&mut reader, &prev_blake3)?;
            prev_blake3 = decoded.frame_blake3;
            frames.push(decoded.frame);
        }

        let chain_sha256 = reader.read_str()?;
        let chain_fnv1a = reader.read_u64()?;
        if !reader.is_eof() {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos,
                message: "unexpected trailing bytes in GFTREC01 binary trace".to_string(),
            });
        }

        Ok(Self {
            magic: GFTREC01_MAGIC.to_string(),
            version,
            seed,
            redaction_policy: RedactionPolicy {
                sensitive_keys,
                replacement,
                redact_inline_credentials,
            },
            frames,
            chain_sha256,
            chain_fnv1a,
        })
    }

    /// Decodes a `GftRec01Trace` from canonical `GFTREC01` binary wire bytes
    /// and verifies both BLAKE3 binary integrity and full SHA-256/FNV-1a chain integrity.
    pub fn from_binary_bytes_verified(bytes: &[u8]) -> Result<Self, ReplayError> {
        let trace = Self::from_binary_bytes(bytes)?;
        trace.verify_chain_integrity()?;
        Ok(trace)
    }
}

/// Encoded canonical `GFTREC01` binary frame with its chained 32-byte BLAKE3 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedBinaryFrame {
    pub wire_bytes: Vec<u8>,
    pub frame_blake3: [u8; 32],
}

/// Decoded `GFTREC01` binary frame paired with its verified 32-byte BLAKE3 digest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedBinaryFrame {
    pub frame: RecordedPortFrame,
    pub frame_blake3: [u8; 32],
}

fn encode_bin_str(buf: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    buf.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    buf.extend_from_slice(bytes);
}

fn port_kind_to_u8(port: HostPortKind) -> u8 {
    match port {
        HostPortKind::Http => 0,
        HostPortKind::Db => 1,
        HostPortKind::EventBus => 2,
        HostPortKind::MonotonicClock => 3,
        HostPortKind::Decimal => 4,
        HostPortKind::Crypto => 5,
        HostPortKind::Auth => 6,
    }
}

fn port_kind_from_u8(tag: u8) -> Option<HostPortKind> {
    match tag {
        0 => Some(HostPortKind::Http),
        1 => Some(HostPortKind::Db),
        2 => Some(HostPortKind::EventBus),
        3 => Some(HostPortKind::MonotonicClock),
        4 => Some(HostPortKind::Decimal),
        5 => Some(HostPortKind::Crypto),
        6 => Some(HostPortKind::Auth),
        _ => None,
    }
}

/// Encodes a single `RecordedPortFrame` (including `prio`, `node`, and chained BLAKE3 digest)
/// into canonical `GFTREC01` binary wire bytes.
pub fn encode_binary_frame(
    frame: &RecordedPortFrame,
    prev_blake3: &[u8; 32],
) -> EncodedBinaryFrame {
    let mut body = Vec::new();
    body.extend_from_slice(&frame.seq.to_be_bytes());
    body.extend_from_slice(&frame.logical_clock.to_be_bytes());
    body.push(frame.prio);
    body.extend_from_slice(&frame.node.to_be_bytes());
    body.push(port_kind_to_u8(frame.port));
    body.push(match frame.direction {
        PortDirection::Inbound => 0,
        PortDirection::Outbound => 1,
    });
    encode_bin_str(&mut body, &frame.operation);
    encode_bin_str(&mut body, &frame.correlation_id);
    body.extend_from_slice(&(frame.payload.len() as u32).to_be_bytes());
    for (k, v) in &frame.payload {
        encode_bin_str(&mut body, k);
        encode_bin_str(&mut body, v);
    }
    match &frame.outcome {
        PortOutcome::Ok => body.push(0),
        PortOutcome::Err { code, message } => {
            body.push(1);
            encode_bin_str(&mut body, code);
            encode_bin_str(&mut body, message);
        }
        PortOutcome::Fault(fault) => {
            body.push(2);
            match fault {
                PortFaultKind::Timeout => body.push(0),
                PortFaultKind::Disconnect => body.push(1),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    body.push(2);
                    body.extend_from_slice(&expected_seq.to_be_bytes());
                    body.extend_from_slice(&observed_seq.to_be_bytes());
                }
                PortFaultKind::HostPanic => body.push(3),
                PortFaultKind::CorruptPayload => body.push(4),
            }
        }
    }
    body.extend_from_slice(&frame.redacted_field_count.to_be_bytes());
    encode_bin_str(&mut body, &frame.prev_chain_sha256);
    encode_bin_str(&mut body, &frame.frame_sha256);
    body.extend_from_slice(&frame.frame_fnv1a.to_be_bytes());

    let mut hasher = blake3::Hasher::new_derive_key("gift.gftrec01.frame.v1");
    hasher.update(prev_blake3);
    hasher.update(&body);
    let frame_blake3 = *hasher.finalize().as_bytes();

    body.extend_from_slice(&frame_blake3);
    EncodedBinaryFrame {
        wire_bytes: body,
        frame_blake3,
    }
}

/// Decodes a single standalone `GFTREC01` binary frame and verifies its chained BLAKE3 digest.
pub fn decode_binary_frame(
    bytes: &[u8],
    prev_blake3: &[u8; 32],
) -> Result<DecodedBinaryFrame, ReplayError> {
    let mut reader = BinaryReader::new(bytes);
    let decoded = decode_binary_frame_from_reader(&mut reader, prev_blake3)?;
    if !reader.is_eof() {
        return Err(ReplayError::BinaryDecodeError {
            offset: reader.pos,
            message: "unexpected trailing bytes after binary frame".to_string(),
        });
    }
    Ok(decoded)
}

struct BinaryReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> BinaryReader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], ReplayError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: self.pos,
                message: "binary reader offset overflow".to_string(),
            })?;
        let slice =
            self.bytes
                .get(self.pos..end)
                .ok_or_else(|| ReplayError::BinaryDecodeError {
                    offset: self.pos,
                    message: format!("unexpected EOF reading {len} bytes"),
                })?;
        self.pos = end;
        Ok(slice)
    }

    fn read_exact_array<const N: usize>(&mut self) -> Result<[u8; N], ReplayError> {
        let slice = self.read_slice(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }

    fn read_u8(&mut self) -> Result<u8, ReplayError> {
        let [byte] = self.read_exact_array::<1>()?;
        Ok(byte)
    }

    fn read_u16(&mut self) -> Result<u16, ReplayError> {
        Ok(u16::from_be_bytes(self.read_exact_array::<2>()?))
    }

    fn read_u32(&mut self) -> Result<u32, ReplayError> {
        Ok(u32::from_be_bytes(self.read_exact_array::<4>()?))
    }

    fn read_u64(&mut self) -> Result<u64, ReplayError> {
        Ok(u64::from_be_bytes(self.read_exact_array::<8>()?))
    }

    fn read_str(&mut self) -> Result<String, ReplayError> {
        let len = self.read_u32()? as usize;
        let start = self.pos;
        let raw = self.read_slice(len)?;
        std::str::from_utf8(raw)
            .map(str::to_owned)
            .map_err(|_| ReplayError::BinaryDecodeError {
                offset: start,
                message: "invalid UTF-8 string in binary frame".to_string(),
            })
    }
}

fn decode_binary_frame_from_reader(
    reader: &mut BinaryReader<'_>,
    prev_blake3: &[u8; 32],
) -> Result<DecodedBinaryFrame, ReplayError> {
    let body_start = reader.pos;
    let seq = reader.read_u64()?;
    let logical_clock = reader.read_u64()?;
    let prio = reader.read_u8()?;
    let node = reader.read_u16()?;
    let port_tag = reader.read_u8()?;
    let port = port_kind_from_u8(port_tag).ok_or_else(|| ReplayError::BinaryDecodeError {
        offset: reader.pos.saturating_sub(1),
        message: format!("unknown HostPortKind tag {port_tag}"),
    })?;
    let dir_tag = reader.read_u8()?;
    let direction = match dir_tag {
        0 => PortDirection::Inbound,
        1 => PortDirection::Outbound,
        other => {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos.saturating_sub(1),
                message: format!("unknown PortDirection tag {other}"),
            });
        }
    };
    let operation = reader.read_str()?;
    let correlation_id = reader.read_str()?;
    let payload_len = reader.read_u32()? as usize;
    let mut payload = BTreeMap::new();
    for _ in 0..payload_len {
        let k = reader.read_str()?;
        let v = reader.read_str()?;
        payload.insert(k, v);
    }
    let outcome_tag = reader.read_u8()?;
    let outcome = match outcome_tag {
        0 => PortOutcome::Ok,
        1 => {
            let code = reader.read_str()?;
            let message = reader.read_str()?;
            PortOutcome::Err { code, message }
        }
        2 => {
            let fault_tag = reader.read_u8()?;
            let fault = match fault_tag {
                0 => PortFaultKind::Timeout,
                1 => PortFaultKind::Disconnect,
                2 => {
                    let expected_seq = reader.read_u64()?;
                    let observed_seq = reader.read_u64()?;
                    PortFaultKind::OutOfOrder {
                        expected_seq,
                        observed_seq,
                    }
                }
                3 => PortFaultKind::HostPanic,
                4 => PortFaultKind::CorruptPayload,
                other => {
                    return Err(ReplayError::BinaryDecodeError {
                        offset: reader.pos.saturating_sub(1),
                        message: format!("unknown PortFaultKind tag {other}"),
                    });
                }
            };
            PortOutcome::Fault(fault)
        }
        other => {
            return Err(ReplayError::BinaryDecodeError {
                offset: reader.pos.saturating_sub(1),
                message: format!("unknown PortOutcome tag {other}"),
            });
        }
    };
    let redacted_field_count = reader.read_u64()?;
    let prev_chain_sha256 = reader.read_str()?;
    let frame_sha256 = reader.read_str()?;
    let frame_fnv1a = reader.read_u64()?;
    let body_end = reader.pos;

    let frame_body =
        reader
            .bytes
            .get(body_start..body_end)
            .ok_or_else(|| ReplayError::BinaryDecodeError {
                offset: body_start,
                message: "invalid frame body slice".to_string(),
            })?;
    let frame_blake3 = reader.read_exact_array::<32>()?;

    let mut hasher = blake3::Hasher::new_derive_key("gift.gftrec01.frame.v1");
    hasher.update(prev_blake3);
    hasher.update(frame_body);
    let expected_blake3 = *hasher.finalize().as_bytes();
    if frame_blake3 != expected_blake3 {
        return Err(ReplayError::Blake3DigestMismatch {
            expected: bytes_to_hex(&expected_blake3),
            found: bytes_to_hex(&frame_blake3),
        });
    }

    Ok(DecodedBinaryFrame {
        frame: RecordedPortFrame {
            seq,
            logical_clock,
            prio,
            node,
            port,
            operation,
            direction,
            correlation_id,
            payload,
            outcome,
            redacted_field_count,
            prev_chain_sha256,
            frame_sha256,
            frame_fnv1a,
        },
        frame_blake3,
    })
}
