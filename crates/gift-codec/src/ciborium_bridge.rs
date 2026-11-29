// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Deterministic RFC 8949 CBOR wheel bridge powered by `ciborium` (enabled under
//! the `sota-wheels` Cargo feature).
//!
//! Provides zero-panic, bounds-checked round-trip conversion and serialization
//! between Gift's canonical [`crate::WireVal`] domain and [`ciborium::Value`]
//! using `ciborium::into_writer` and `ciborium::from_reader`.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::io::Cursor;

use ciborium::value::{Integer, Value};

use crate::{CodecLimits, HARD_MAX_ITEMS, WireVal};

/// Errors returned by the `ciborium` deterministic CBOR bridge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CiboriumBridgeError {
    /// Nesting depth exceeded `CodecLimits::effective_max_depth()`.
    MaxDepthExceeded { depth: usize, max_depth: usize },
    /// Total node count exceeded [`HARD_MAX_ITEMS`].
    MaxItemsExceeded { actual: usize, max_items: usize },
    /// Encoded or input byte length exceeded `CodecLimits::max_bytes`.
    MaxBytesExceeded { actual: usize, max_bytes: usize },
    /// Integer value falls outside RFC 8949 major-type 0/1 range (`-(2^64)..=(2^64 - 1)`).
    IntegerOutOfCborRange { value: i128 },
    /// CBOR map key is not an unsigned 32-bit integer wire tag.
    InvalidMapKey,
    /// Duplicate wire tag key encountered in a CBOR map.
    DuplicateMapKey { tag: u32 },
    /// Unsupported CBOR value variant (e.g., floating-point, null, text, or semantic tag).
    UnsupportedValueKind { kind: &'static str },
    /// Unconsumed trailing bytes remained after decoding a CBOR value.
    TrailingBytes { remaining: usize },
    /// Arithmetic overflow when accounting lengths or item counts.
    LengthOverflow,
    /// `ciborium::into_writer` serialization failure.
    SerializeError(String),
    /// `ciborium::from_reader` deserialization failure.
    DeserializeError(String),
}

impl fmt::Display for CiboriumBridgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MaxDepthExceeded { depth, max_depth } => {
                write!(
                    f,
                    "ciborium bridge max depth exceeded: depth {depth} > max_depth {max_depth}"
                )
            }
            Self::MaxItemsExceeded { actual, max_items } => {
                write!(
                    f,
                    "ciborium bridge max item count exceeded: {actual} > {max_items}"
                )
            }
            Self::MaxBytesExceeded { actual, max_bytes } => {
                write!(
                    f,
                    "ciborium bridge max byte length exceeded: {actual} > {max_bytes}"
                )
            }
            Self::IntegerOutOfCborRange { value } => {
                write!(
                    f,
                    "integer {value} exceeds RFC 8949 64-bit CBOR integer range"
                )
            }
            Self::InvalidMapKey => {
                write!(f, "CBOR map key must be an unsigned u32 wire tag")
            }
            Self::DuplicateMapKey { tag } => {
                write!(f, "duplicate CBOR map wire tag key: {tag}")
            }
            Self::UnsupportedValueKind { kind } => {
                write!(f, "unsupported CBOR value kind for WireVal: {kind}")
            }
            Self::TrailingBytes { remaining } => {
                write!(f, "trailing bytes after CBOR value: {remaining} byte(s)")
            }
            Self::LengthOverflow => write!(f, "ciborium bridge length overflow"),
            Self::SerializeError(msg) => write!(f, "ciborium serialize error: {msg}"),
            Self::DeserializeError(msg) => write!(f, "ciborium deserialize error: {msg}"),
        }
    }
}

impl Error for CiboriumBridgeError {}

#[inline]
fn bump_items(item_count: &mut usize) -> Result<(), CiboriumBridgeError> {
    let next = item_count
        .checked_add(1)
        .ok_or(CiboriumBridgeError::LengthOverflow)?;
    if next > HARD_MAX_ITEMS {
        return Err(CiboriumBridgeError::MaxItemsExceeded {
            actual: next,
            max_items: HARD_MAX_ITEMS,
        });
    }
    *item_count = next;
    Ok(())
}

fn wire_val_to_ciborium_inner(
    val: &WireVal,
    depth: usize,
    item_count: &mut usize,
    limits: &CodecLimits,
) -> Result<Value, CiboriumBridgeError> {
    let max_depth = limits.effective_max_depth();
    if depth > max_depth {
        return Err(CiboriumBridgeError::MaxDepthExceeded { depth, max_depth });
    }
    bump_items(item_count)?;

    match val {
        WireVal::Bool(b) => Ok(Value::Bool(*b)),
        WireVal::Int(n) => {
            let cbor_int = Integer::try_from(*n)
                .map_err(|_| CiboriumBridgeError::IntegerOutOfCborRange { value: *n })?;
            Ok(Value::Integer(cbor_int))
        }
        WireVal::Bytes(bytes) => Ok(Value::Bytes(bytes.clone())),
        WireVal::Seq(items) => {
            let next_depth = depth
                .checked_add(1)
                .ok_or(CiboriumBridgeError::LengthOverflow)?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(wire_val_to_ciborium_inner(
                    item, next_depth, item_count, limits,
                )?);
            }
            Ok(Value::Array(out))
        }
        WireVal::Map(entries) => {
            let next_depth = depth
                .checked_add(1)
                .ok_or(CiboriumBridgeError::LengthOverflow)?;
            let mut out = Vec::with_capacity(entries.len());
            // `BTreeMap` iteration is strictly ascending by `u32` tag for deterministic CBOR output.
            for (&tag, entry_val) in entries {
                let key = Value::Integer(Integer::from(tag));
                let mapped = wire_val_to_ciborium_inner(entry_val, next_depth, item_count, limits)?;
                out.push((key, mapped));
            }
            Ok(Value::Map(out))
        }
    }
}

fn ciborium_to_wire_val_inner(
    val: &Value,
    depth: usize,
    item_count: &mut usize,
    limits: &CodecLimits,
) -> Result<WireVal, CiboriumBridgeError> {
    let max_depth = limits.effective_max_depth();
    if depth > max_depth {
        return Err(CiboriumBridgeError::MaxDepthExceeded { depth, max_depth });
    }
    bump_items(item_count)?;

    match val {
        Value::Bool(b) => Ok(WireVal::Bool(*b)),
        Value::Integer(n) => Ok(WireVal::Int(i128::from(*n))),
        Value::Bytes(bytes) => Ok(WireVal::Bytes(bytes.clone())),
        Value::Array(items) => {
            let next_depth = depth
                .checked_add(1)
                .ok_or(CiboriumBridgeError::LengthOverflow)?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(ciborium_to_wire_val_inner(
                    item, next_depth, item_count, limits,
                )?);
            }
            Ok(WireVal::Seq(out))
        }
        Value::Map(entries) => {
            let next_depth = depth
                .checked_add(1)
                .ok_or(CiboriumBridgeError::LengthOverflow)?;
            let mut out = BTreeMap::new();
            for (raw_key, raw_val) in entries {
                let Value::Integer(int_key) = raw_key else {
                    return Err(CiboriumBridgeError::InvalidMapKey);
                };
                let tag =
                    u32::try_from(*int_key).map_err(|_| CiboriumBridgeError::InvalidMapKey)?;
                if out.contains_key(&tag) {
                    return Err(CiboriumBridgeError::DuplicateMapKey { tag });
                }
                let mapped = ciborium_to_wire_val_inner(raw_val, next_depth, item_count, limits)?;
                out.insert(tag, mapped);
            }
            Ok(WireVal::Map(out))
        }
        Value::Float(_) => Err(CiboriumBridgeError::UnsupportedValueKind { kind: "float" }),
        Value::Text(_) => Err(CiboriumBridgeError::UnsupportedValueKind { kind: "text" }),
        Value::Null => Err(CiboriumBridgeError::UnsupportedValueKind { kind: "null" }),
        Value::Tag(_, _) => Err(CiboriumBridgeError::UnsupportedValueKind { kind: "tag" }),
        _ => Err(CiboriumBridgeError::UnsupportedValueKind { kind: "unknown" }),
    }
}

/// Converts a canonical [`WireVal`] into a deterministic [`ciborium::Value`].
pub fn wire_val_to_ciborium(
    val: &WireVal,
    limits: &CodecLimits,
) -> Result<Value, CiboriumBridgeError> {
    let mut item_count = 0usize;
    wire_val_to_ciborium_inner(val, 0, &mut item_count, limits)
}

/// Converts a [`ciborium::Value`] into a canonical [`WireVal`], rejecting floats,
/// non-`u32` map keys, duplicate keys, and inputs exceeding `limits`.
pub fn ciborium_to_wire_val(
    val: &Value,
    limits: &CodecLimits,
) -> Result<WireVal, CiboriumBridgeError> {
    let mut item_count = 0usize;
    ciborium_to_wire_val_inner(val, 0, &mut item_count, limits)
}

/// Serializes a [`ciborium::Value`] into RFC 8949 CBOR bytes via `ciborium::into_writer`,
/// enforcing `limits.max_bytes`.
pub fn encode_cbor_value(
    val: &Value,
    limits: &CodecLimits,
) -> Result<Vec<u8>, CiboriumBridgeError> {
    let mut out = Vec::new();
    ciborium::into_writer(val, &mut out)
        .map_err(|err| CiboriumBridgeError::SerializeError(err.to_string()))?;
    if out.len() > limits.max_bytes {
        return Err(CiboriumBridgeError::MaxBytesExceeded {
            actual: out.len(),
            max_bytes: limits.max_bytes,
        });
    }
    Ok(out)
}

/// Deserializes a [`ciborium::Value`] from RFC 8949 CBOR bytes via `ciborium::from_reader`,
/// enforcing `limits.max_bytes` and zero trailing bytes.
pub fn decode_cbor_value(bytes: &[u8], limits: &CodecLimits) -> Result<Value, CiboriumBridgeError> {
    if bytes.len() > limits.max_bytes {
        return Err(CiboriumBridgeError::MaxBytesExceeded {
            actual: bytes.len(),
            max_bytes: limits.max_bytes,
        });
    }
    let mut cursor = Cursor::new(bytes);
    let value: Value = ciborium::from_reader(&mut cursor)
        .map_err(|err| CiboriumBridgeError::DeserializeError(err.to_string()))?;
    let consumed =
        usize::try_from(cursor.position()).map_err(|_| CiboriumBridgeError::LengthOverflow)?;
    if consumed < bytes.len() {
        return Err(CiboriumBridgeError::TrailingBytes {
            remaining: bytes.len().saturating_sub(consumed),
        });
    }
    Ok(value)
}

/// Encodes a [`WireVal`] to deterministic RFC 8949 CBOR bytes via `ciborium`.
pub fn encode_wire_val_cbor(
    val: &WireVal,
    limits: &CodecLimits,
) -> Result<Vec<u8>, CiboriumBridgeError> {
    let cbor_val = wire_val_to_ciborium(val, limits)?;
    encode_cbor_value(&cbor_val, limits)
}

/// Decodes RFC 8949 CBOR bytes into a canonical [`WireVal`] via `ciborium`.
pub fn decode_wire_val_cbor(
    bytes: &[u8],
    limits: &CodecLimits,
) -> Result<WireVal, CiboriumBridgeError> {
    let cbor_val = decode_cbor_value(bytes, limits)?;
    ciborium_to_wire_val(&cbor_val, limits)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deterministic_ciborium_value_round_trip() {
        let limits = CodecLimits::default();
        let mut inner_map = BTreeMap::new();
        inner_map.insert(1, WireVal::Bool(true));
        inner_map.insert(2, WireVal::Int(-42));
        inner_map.insert(3, WireVal::Bytes(b"gift-cbor".to_vec()));
        inner_map.insert(
            4,
            WireVal::Seq(vec![WireVal::Int(0), WireVal::Int(1_000_000)]),
        );

        let wire = WireVal::Map(inner_map);
        let bytes_a = encode_wire_val_cbor(&wire, &limits);
        let bytes_b = encode_wire_val_cbor(&wire, &limits);
        assert!(bytes_a.is_ok());
        assert_eq!(bytes_a, bytes_b);

        if let Ok(encoded) = bytes_a {
            let decoded = decode_wire_val_cbor(&encoded, &limits);
            assert_eq!(decoded, Ok(wire));
        }
    }

    #[test]
    fn rejects_float_and_trailing_bytes() {
        let limits = CodecLimits::default();
        let float_val = Value::Float(1.5);
        assert_eq!(
            ciborium_to_wire_val(&float_val, &limits),
            Err(CiboriumBridgeError::UnsupportedValueKind { kind: "float" })
        );

        let encoded = encode_wire_val_cbor(&WireVal::Bool(false), &limits);
        assert!(encoded.is_ok());
        if let Ok(mut raw) = encoded {
            raw.push(0xFF);
            assert_eq!(
                decode_wire_val_cbor(&raw, &limits),
                Err(CiboriumBridgeError::TrailingBytes { remaining: 1 })
            );
        }
    }
}
