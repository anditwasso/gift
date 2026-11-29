// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Protocol Buffers v3 wire-format encoder and decoder supporting varint
//! (LEB128), ZigZag signed integers (`sint32`/`sint64`), `fixed32`/`fixed64`,
//! length-delimited bytes, and deterministic ascending field-tag ordering.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::protocol_constants::BUF_CAP_64K;

/// Protobuf wire type 0: Varint (`int32`, `int64`, `uint32`, `uint64`, `sint32`, `sint64`, `bool`, `enum`).
pub const WIRE_TYPE_VARINT: u8 = 0;
/// Protobuf wire type 1: 64-bit (`fixed64`, `sfixed64`, `double`).
pub const WIRE_TYPE_FIXED64: u8 = 1;
/// Protobuf wire type 2: Length-delimited (`string`, `bytes`, embedded messages, packed repeated).
pub const WIRE_TYPE_LEN: u8 = 2;
/// Protobuf wire type 5: 32-bit (`fixed32`, `sfixed32`, `float`).
pub const WIRE_TYPE_FIXED32: u8 = 5;

/// Maximum valid 29-bit Protobuf field number (`2^29 - 1`).
pub const MAX_PROTO_FIELD_NUMBER: u32 = 536_870_911;

const ERR_PROTO_TRUNCATED: &str = "E-CODEC-PROTO-TRUNCATED";
const ERR_PROTO_VARINT_OVERFLOW: &str = "E-CODEC-PROTO-VARINT-OVERFLOW";
const ERR_PROTO_NON_CANONICAL_VARINT: &str = "E-CODEC-PROTO-NON-CANONICAL-VARINT";
const ERR_PROTO_INVALID_WIRE_TYPE: &str = "E-CODEC-PROTO-INVALID-WIRE-TYPE";
const ERR_PROTO_INVALID_FIELD_NUM: &str = "E-CODEC-PROTO-INVALID-FIELD-NUM";
const ERR_PROTO_NON_CANONICAL_ORDER: &str = "E-CODEC-PROTO-NON-CANONICAL-ORDER";
const ERR_PROTO_LENGTH_EXCEEDED: &str = "E-CODEC-PROTO-LENGTH-EXCEEDED";
const ERR_PROTO_DEPTH_EXCEEDED: &str = "E-CODEC-PROTO-DEPTH-EXCEEDED";

/// Structured error returned by Protobuf v3 wire encoding and decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtoError {
    pub code: &'static str,
    pub message: String,
}

impl ProtoError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for ProtoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for ProtoError {}

/// ZigZag-encodes a signed 32-bit integer (`sint32`) into an unsigned 32-bit varint payload.
#[must_use]
pub const fn zigzag_encode_i32(value: i32) -> u32 {
    ((value << 1) ^ (value >> 31)) as u32
}

/// ZigZag-decodes an unsigned 32-bit varint payload into a signed 32-bit integer (`sint32`).
#[must_use]
pub const fn zigzag_decode_i32(raw: u32) -> i32 {
    ((raw >> 1) as i32) ^ -((raw & 1) as i32)
}

/// ZigZag-encodes a signed 64-bit integer (`sint64`) into an unsigned 64-bit varint payload.
#[must_use]
pub const fn zigzag_encode_i64(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

/// ZigZag-decodes an unsigned 64-bit varint payload into a signed 64-bit integer (`sint64`).
#[must_use]
pub const fn zigzag_decode_i64(raw: u64) -> i64 {
    ((raw >> 1) as i64) ^ -((raw & 1) as i64)
}

/// Encodes an unsigned 64-bit integer as canonical LEB128 varint bytes.
pub fn encode_varint(mut value: u64, out: &mut Vec<u8>) {
    loop {
        let low = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(low);
            break;
        }
        out.push(low | 0x80);
    }
}

/// Decodes a LEB128 varint from `bytes` starting at `offset`, returning `(value, bytes_consumed)`.
///
/// Enforces the 10-byte `u64` ceiling and rejects overlong non-canonical encodings when
/// `reject_overlong` is `true`.
pub fn decode_varint(
    bytes: &[u8],
    offset: usize,
    reject_overlong: bool,
) -> Result<(u64, usize), ProtoError> {
    let mut acc = 0u64;
    let mut shift = 0u32;
    let mut consumed = 0usize;

    loop {
        if consumed >= 10 {
            return Err(ProtoError::new(
                ERR_PROTO_VARINT_OVERFLOW,
                "varint exceeds 10-byte 64-bit maximum",
            ));
        }
        let idx = offset
            .checked_add(consumed)
            .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "varint offset overflow"))?;
        let byte = bytes
            .get(idx)
            .copied()
            .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "unexpected EOF in varint"))?;
        consumed += 1;

        if consumed == 10 && (byte & 0x7E) != 0 {
            return Err(ProtoError::new(
                ERR_PROTO_VARINT_OVERFLOW,
                "10th varint byte overflows 64-bit integer",
            ));
        }

        let payload = u64::from(byte & 0x7F);
        acc |= payload << shift;
        if (byte & 0x80) == 0 {
            if reject_overlong && consumed > 1 && byte == 0 {
                return Err(ProtoError::new(
                    ERR_PROTO_NON_CANONICAL_VARINT,
                    "overlong varint encoding with trailing zero byte",
                ));
            }
            return Ok((acc, consumed));
        }
        shift += 7;
    }
}

/// Typed Protobuf v3 wire field value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProtoValue {
    Varint(u64),
    Fixed64(u64),
    Bytes(Vec<u8>),
    Fixed32(u32),
}

impl ProtoValue {
    /// Returns the Protobuf wire type number (`0`, `1`, `2`, or `5`) for this value.
    #[must_use]
    pub const fn wire_type(&self) -> u8 {
        match self {
            Self::Varint(_) => WIRE_TYPE_VARINT,
            Self::Fixed64(_) => WIRE_TYPE_FIXED64,
            Self::Bytes(_) => WIRE_TYPE_LEN,
            Self::Fixed32(_) => WIRE_TYPE_FIXED32,
        }
    }

    /// Convenience constructor for `sint32` ZigZag varint.
    #[must_use]
    pub const fn sint32(v: i32) -> Self {
        Self::Varint(zigzag_encode_i32(v) as u64)
    }

    /// Convenience constructor for `sint64` ZigZag varint.
    #[must_use]
    pub const fn sint64(v: i64) -> Self {
        Self::Varint(zigzag_encode_i64(v))
    }

    /// Convenience constructor for UTF-8 string (`wire_type = 2`).
    #[must_use]
    pub fn string(s: impl Into<String>) -> Self {
        Self::Bytes(s.into().into_bytes())
    }
}

/// Deterministic Protobuf v3 wire message keyed in strictly ascending `field_number` order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProtoMessage {
    pub fields: BTreeMap<u32, Vec<ProtoValue>>,
}

impl ProtoMessage {
    /// Creates an empty [`ProtoMessage`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts a validated field value into the message, preserving repeated occurrence order.
    pub fn push_field(&mut self, field_number: u32, value: ProtoValue) -> Result<(), ProtoError> {
        validate_field_number(field_number)?;
        self.fields.entry(field_number).or_default().push(value);
        Ok(())
    }

    /// Returns the first value associated with `field_number`, if present.
    #[must_use]
    pub fn first_field(&self, field_number: u32) -> Option<&ProtoValue> {
        self.fields.get(&field_number).and_then(|v| v.first())
    }
}

/// Safety limits for Protobuf wire encoding and decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProtoLimits {
    pub max_bytes: usize,
    pub max_depth: usize,
    pub require_canonical_tag_order: bool,
    pub reject_overlong_varint: bool,
}

impl Default for ProtoLimits {
    fn default() -> Self {
        Self {
            max_bytes: BUF_CAP_64K * 16,
            max_depth: 64,
            require_canonical_tag_order: true,
            reject_overlong_varint: true,
        }
    }
}

fn validate_field_number(field_number: u32) -> Result<(), ProtoError> {
    if field_number == 0 || field_number > MAX_PROTO_FIELD_NUMBER {
        return Err(ProtoError::new(
            ERR_PROTO_INVALID_FIELD_NUM,
            format!("Protobuf field number {field_number} outside 1..={MAX_PROTO_FIELD_NUMBER}"),
        ));
    }
    Ok(())
}

fn make_tag(field_number: u32, wire_type: u8) -> Result<u64, ProtoError> {
    validate_field_number(field_number)?;
    Ok((u64::from(field_number) << 3) | u64::from(wire_type & 0x07))
}

fn split_tag(tag: u64) -> Result<(u32, u8), ProtoError> {
    let wire_type = (tag & 0x07) as u8;
    let field_u64 = tag >> 3;
    let field_number = u32::try_from(field_u64).map_err(|_| {
        ProtoError::new(
            ERR_PROTO_INVALID_FIELD_NUM,
            "Protobuf wire tag field number exceeds u32",
        )
    })?;
    validate_field_number(field_number)?;
    if !matches!(
        wire_type,
        WIRE_TYPE_VARINT | WIRE_TYPE_FIXED64 | WIRE_TYPE_LEN | WIRE_TYPE_FIXED32
    ) {
        return Err(ProtoError::new(
            ERR_PROTO_INVALID_WIRE_TYPE,
            format!("unsupported Protobuf wire type {wire_type}"),
        ));
    }
    Ok((field_number, wire_type))
}

/// Encodes a [`ProtoMessage`] deterministically with strictly ascending field numbers.
pub fn encode_proto_deterministic(
    msg: &ProtoMessage,
    limits: &ProtoLimits,
) -> Result<Vec<u8>, ProtoError> {
    let mut out = Vec::new();
    for (&field_number, values) in &msg.fields {
        for value in values {
            let tag = make_tag(field_number, value.wire_type())?;
            encode_varint(tag, &mut out);
            match value {
                ProtoValue::Varint(v) => encode_varint(*v, &mut out),
                ProtoValue::Fixed64(v) => out.extend_from_slice(&v.to_le_bytes()),
                ProtoValue::Fixed32(v) => out.extend_from_slice(&v.to_le_bytes()),
                ProtoValue::Bytes(bytes) => {
                    encode_varint(bytes.len() as u64, &mut out);
                    out.extend_from_slice(bytes);
                }
            }
            if out.len() > limits.max_bytes {
                return Err(ProtoError::new(
                    ERR_PROTO_LENGTH_EXCEEDED,
                    format!(
                        "encoded Protobuf size {} exceeds max_bytes {}",
                        out.len(),
                        limits.max_bytes
                    ),
                ));
            }
        }
    }
    Ok(out)
}

/// Decodes raw Protobuf v3 wire bytes into a [`ProtoMessage`].
pub fn decode_proto(bytes: &[u8], limits: &ProtoLimits) -> Result<ProtoMessage, ProtoError> {
    if bytes.len() > limits.max_bytes {
        return Err(ProtoError::new(
            ERR_PROTO_LENGTH_EXCEEDED,
            format!(
                "Protobuf payload size {} exceeds max_bytes {}",
                bytes.len(),
                limits.max_bytes
            ),
        ));
    }

    let mut msg = ProtoMessage::new();
    let mut pos = 0usize;
    let mut prev_field: Option<u32> = None;

    while pos < bytes.len() {
        let (tag, tag_len) = decode_varint(bytes, pos, limits.reject_overlong_varint)?;
        pos += tag_len;
        let (field_number, wire_type) = split_tag(tag)?;

        if limits.require_canonical_tag_order
            && let Some(prev) = prev_field
            && field_number < prev
        {
            return Err(ProtoError::new(
                ERR_PROTO_NON_CANONICAL_ORDER,
                format!("non-canonical Protobuf field order: {field_number} after {prev}"),
            ));
        }
        prev_field = Some(field_number);

        let val = match wire_type {
            WIRE_TYPE_VARINT => {
                let (v, len) = decode_varint(bytes, pos, limits.reject_overlong_varint)?;
                pos += len;
                ProtoValue::Varint(v)
            }
            WIRE_TYPE_FIXED64 => {
                let end = pos
                    .checked_add(8)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "offset overflow"))?;
                let slice = bytes
                    .get(pos..end)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "truncated fixed64"))?;
                let arr: [u8; 8] = slice
                    .try_into()
                    .map_err(|_| ProtoError::new(ERR_PROTO_TRUNCATED, "truncated fixed64"))?;
                pos = end;
                ProtoValue::Fixed64(u64::from_le_bytes(arr))
            }
            WIRE_TYPE_FIXED32 => {
                let end = pos
                    .checked_add(4)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "offset overflow"))?;
                let slice = bytes
                    .get(pos..end)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "truncated fixed32"))?;
                let arr: [u8; 4] = slice
                    .try_into()
                    .map_err(|_| ProtoError::new(ERR_PROTO_TRUNCATED, "truncated fixed32"))?;
                pos = end;
                ProtoValue::Fixed32(u32::from_le_bytes(arr))
            }
            WIRE_TYPE_LEN => {
                let (len_u64, len_var_len) =
                    decode_varint(bytes, pos, limits.reject_overlong_varint)?;
                pos += len_var_len;
                let len = usize::try_from(len_u64).map_err(|_| {
                    ProtoError::new(ERR_PROTO_LENGTH_EXCEEDED, "length prefix exceeds usize")
                })?;
                let end = pos
                    .checked_add(len)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "length overflow"))?;
                let slice = bytes
                    .get(pos..end)
                    .ok_or_else(|| ProtoError::new(ERR_PROTO_TRUNCATED, "truncated bytes field"))?;
                pos = end;
                ProtoValue::Bytes(slice.to_vec())
            }
            other => {
                return Err(ProtoError::new(
                    ERR_PROTO_INVALID_WIRE_TYPE,
                    format!("invalid wire type {other}"),
                ));
            }
        };

        msg.push_field(field_number, val)?;
    }

    Ok(msg)
}

/// Decodes a length-delimited embedded [`ProtoMessage`] while enforcing `limits.max_depth`.
pub fn decode_embedded_proto(
    bytes: &[u8],
    depth: usize,
    limits: &ProtoLimits,
) -> Result<ProtoMessage, ProtoError> {
    if depth > limits.max_depth {
        return Err(ProtoError::new(
            ERR_PROTO_DEPTH_EXCEEDED,
            format!(
                "Protobuf nesting depth {depth} exceeds max_depth {}",
                limits.max_depth
            ),
        ));
    }
    decode_proto(bytes, limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zigzag_roundtrip_edge_values() {
        for v in [0i32, -1, 1, -2, 2, i32::MIN, i32::MAX] {
            let enc = zigzag_encode_i32(v);
            assert_eq!(zigzag_decode_i32(enc), v);
        }
        for v in [0i64, -1, 1, -2, 2, i64::MIN, i64::MAX] {
            let enc = zigzag_encode_i64(v);
            assert_eq!(zigzag_decode_i64(enc), v);
        }
        assert_eq!(zigzag_encode_i32(-1), 1);
        assert_eq!(zigzag_encode_i32(1), 2);
    }

    #[test]
    fn deterministic_encode_decode_roundtrip_and_canonical_order_guard() {
        let limits = ProtoLimits::default();
        let mut msg = ProtoMessage::new();
        msg.push_field(10, ProtoValue::Fixed64(0x1122_3344_5566_7788))
            .expect("field 10");
        msg.push_field(1, ProtoValue::sint32(-42)).expect("field 1");
        msg.push_field(3, ProtoValue::string("gift"))
            .expect("field 3");
        msg.push_field(3, ProtoValue::string("v3"))
            .expect("field 3 repeated");
        msg.push_field(7, ProtoValue::Fixed32(0xDEAD_BEEF))
            .expect("field 7");

        let wire = encode_proto_deterministic(&msg, &limits).expect("encode");
        let decoded = decode_proto(&wire, &limits).expect("decode");
        assert_eq!(decoded, msg);

        // Out-of-order wire input: field 5 followed by field 2
        let mut unsorted = Vec::new();
        encode_varint((5u64 << 3) | 0, &mut unsorted);
        encode_varint(1, &mut unsorted);
        encode_varint((2u64 << 3) | 0, &mut unsorted);
        encode_varint(2, &mut unsorted);
        assert_eq!(
            decode_proto(&unsorted, &limits).unwrap_err().code,
            ERR_PROTO_NON_CANONICAL_ORDER
        );
    }

    #[test]
    fn rejects_overlong_varint_and_invalid_wire_type() {
        let overlong = [0x81u8, 0x00];
        assert_eq!(
            decode_varint(&overlong, 0, true).unwrap_err().code,
            ERR_PROTO_NON_CANONICAL_VARINT
        );
        // Wire type 3 (deprecated start-group) rejected
        let group_tag = [(1u8 << 3) | 3];
        assert_eq!(
            decode_proto(&group_tag, &ProtoLimits::default())
                .unwrap_err()
                .code,
            ERR_PROTO_INVALID_WIRE_TYPE
        );
    }
}
