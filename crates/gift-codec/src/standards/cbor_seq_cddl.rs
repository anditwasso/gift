// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! Pure safe-Rust RFC 8949 deterministic CBOR codec, RFC 8742 CBOR Sequence
//! encoder/decoder, and RFC 8610 CDDL subset schema parser and validator.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;

use crate::protocol_constants::BUF_CAP_64K;

const ERR_CBOR_TRUNCATED: &str = "E-CODEC-CBOR-TRUNCATED";
const ERR_CBOR_NON_CANONICAL: &str = "E-CODEC-CBOR-NON-CANONICAL";
const ERR_CBOR_INDEFINITE_FORBIDDEN: &str = "E-CODEC-CBOR-INDEFINITE-FORBIDDEN";
const ERR_CBOR_DUPLICATE_KEY: &str = "E-CODEC-CBOR-DUPLICATE-KEY";
const ERR_CBOR_INVALID_UTF8: &str = "E-CODEC-CBOR-INVALID-UTF8";
const ERR_CBOR_LIMIT_EXCEEDED: &str = "E-CODEC-CBOR-LIMIT-EXCEEDED";
const ERR_CBOR_UNSUPPORTED_SIMPLE: &str = "E-CODEC-CBOR-UNSUPPORTED-SIMPLE";
const ERR_CBOR_TRAILING_BYTES: &str = "E-CODEC-CBOR-TRAILING-BYTES";
const ERR_CDDL_SYNTAX: &str = "E-CODEC-CDDL-SYNTAX";
const ERR_CDDL_VALIDATION_FAILED: &str = "E-CODEC-CDDL-VALIDATION-FAILED";

/// Structured error returned by CBOR, CBOR Sequence, and CDDL operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CborError {
    pub code: &'static str,
    pub message: String,
}

impl CborError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for CborError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for CborError {}

/// Hard safety limits for CBOR encoding and decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CborLimits {
    pub max_depth: usize,
    pub max_bytes: usize,
    pub max_items: usize,
    pub require_canonical: bool,
}

impl Default for CborLimits {
    fn default() -> Self {
        Self {
            max_depth: 64,
            max_bytes: BUF_CAP_64K * 16,
            max_items: BUF_CAP_64K,
            require_canonical: true,
        }
    }
}

/// Deterministic CBOR data item (RFC 8949, zero floats).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CborValue {
    Unsigned(u64),
    /// Negative integer in `-1 - u64::MAX ..= -1` (Major type 1).
    Negative(i128),
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborValue>),
    Map(Vec<(CborValue, CborValue)>),
    Tag(u64, Box<CborValue>),
    Bool(bool),
    Null,
    Undefined,
}

impl CborValue {
    /// Converts a signed `i128` into [`CborValue::Unsigned`] or [`CborValue::Negative`]
    /// when within CBOR Major 0/1 bounds (`-(2^64) ..= 2^64 - 1`).
    pub fn from_i128(n: i128) -> Result<Self, CborError> {
        if n >= 0 {
            let u = u64::try_from(n).map_err(|_| {
                CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "unsigned CBOR integer exceeds u64")
            })?;
            Ok(Self::Unsigned(u))
        } else {
            let min_neg = -1i128 - i128::from(u64::MAX);
            if n < min_neg {
                return Err(CborError::new(
                    ERR_CBOR_LIMIT_EXCEEDED,
                    "negative CBOR integer below -2^64",
                ));
            }
            Ok(Self::Negative(n))
        }
    }

    /// Returns this value as an `i128` if it is an integer (Major 0 or Major 1).
    #[must_use]
    pub fn as_i128(&self) -> Option<i128> {
        match self {
            Self::Unsigned(u) => Some(i128::from(*u)),
            Self::Negative(n) => Some(*n),
            _ => None,
        }
    }
}

fn encode_major_arg(major: u8, arg: u64, out: &mut Vec<u8>) {
    let prefix = (major & 0x07) << 5;
    if arg < 24 {
        out.push(prefix | (arg as u8));
    } else if arg <= u64::from(u8::MAX) {
        out.push(prefix | 24);
        out.push(arg as u8);
    } else if arg <= u64::from(u16::MAX) {
        out.push(prefix | 25);
        out.extend_from_slice(&(arg as u16).to_be_bytes());
    } else if arg <= u64::from(u32::MAX) {
        out.push(prefix | 26);
        out.extend_from_slice(&(arg as u32).to_be_bytes());
    } else {
        out.push(prefix | 27);
        out.extend_from_slice(&arg.to_be_bytes());
    }
}

/// Encodes a single [`CborValue`] using RFC 8949 Section 4.2 deterministic encoding.
pub fn encode_cbor(value: &CborValue, limits: &CborLimits) -> Result<Vec<u8>, CborError> {
    let mut out = Vec::new();
    let mut items = 0usize;
    encode_cbor_into(value, 0, &mut items, limits, &mut out)?;
    Ok(out)
}

fn check_encode_budget(
    depth: usize,
    items: &mut usize,
    limits: &CborLimits,
    out_len: usize,
) -> Result<(), CborError> {
    if depth > limits.max_depth {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR depth {depth} exceeds max_depth {}", limits.max_depth),
        ));
    }
    *items += 1;
    if *items > limits.max_items {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR item count exceeds max_items {}", limits.max_items),
        ));
    }
    if out_len > limits.max_bytes {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR output exceeds max_bytes {}", limits.max_bytes),
        ));
    }
    Ok(())
}

fn encode_cbor_into(
    value: &CborValue,
    depth: usize,
    items: &mut usize,
    limits: &CborLimits,
    out: &mut Vec<u8>,
) -> Result<(), CborError> {
    check_encode_budget(depth, items, limits, out.len())?;

    match value {
        CborValue::Unsigned(u) => encode_major_arg(0, *u, out),
        CborValue::Negative(n) => {
            if *n >= 0 {
                return Err(CborError::new(
                    ERR_CBOR_NON_CANONICAL,
                    "CborValue::Negative must hold a negative integer",
                ));
            }
            let mag = (-1i128 - *n) as u64;
            encode_major_arg(1, mag, out);
        }
        CborValue::Bytes(bytes) => {
            encode_major_arg(2, bytes.len() as u64, out);
            out.extend_from_slice(bytes);
        }
        CborValue::Text(text) => {
            encode_major_arg(3, text.len() as u64, out);
            out.extend_from_slice(text.as_bytes());
        }
        CborValue::Array(arr) => {
            encode_major_arg(4, arr.len() as u64, out);
            for item in arr {
                encode_cbor_into(item, depth + 1, items, limits, out)?;
            }
        }
        CborValue::Map(entries) => {
            let mut encoded_pairs: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let mut k_buf = Vec::new();
                encode_cbor_into(k, depth + 1, items, limits, &mut k_buf)?;
                let mut v_buf = Vec::new();
                encode_cbor_into(v, depth + 1, items, limits, &mut v_buf)?;
                encoded_pairs.push((k_buf, v_buf));
            }
            // RFC 8949 Section 4.2.1 deterministic map key sort: length-first, then bytewise.
            encoded_pairs
                .sort_by(|(ka, _), (kb, _)| ka.len().cmp(&kb.len()).then_with(|| ka.cmp(kb)));
            for pair in encoded_pairs.windows(2) {
                if let [a, b] = pair
                    && a.0 == b.0
                {
                    return Err(CborError::new(
                        ERR_CBOR_DUPLICATE_KEY,
                        "duplicate CBOR map key",
                    ));
                }
            }
            encode_major_arg(5, encoded_pairs.len() as u64, out);
            for (k_buf, v_buf) in encoded_pairs {
                out.extend_from_slice(&k_buf);
                out.extend_from_slice(&v_buf);
            }
        }
        CborValue::Tag(tag, inner) => {
            encode_major_arg(6, *tag, out);
            encode_cbor_into(inner, depth + 1, items, limits, out)?;
        }
        CborValue::Bool(false) => out.push((7 << 5) | 20),
        CborValue::Bool(true) => out.push((7 << 5) | 21),
        CborValue::Null => out.push((7 << 5) | 22),
        CborValue::Undefined => out.push((7 << 5) | 23),
    }

    if out.len() > limits.max_bytes {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR output exceeds max_bytes {}", limits.max_bytes),
        ));
    }
    Ok(())
}

struct CborCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> CborCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.bytes.len().saturating_sub(self.pos)
    }

    fn read_u8(&mut self) -> Result<u8, CborError> {
        let b =
            self.bytes.get(self.pos).copied().ok_or_else(|| {
                CborError::new(ERR_CBOR_TRUNCATED, "unexpected EOF in CBOR stream")
            })?;
        self.pos += 1;
        Ok(b)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], CborError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "CBOR slice overflow"))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| CborError::new(ERR_CBOR_TRUNCATED, "truncated CBOR payload"))?;
        self.pos = end;
        Ok(slice)
    }

    fn read_head(&mut self, require_canonical: bool) -> Result<(u8, u64), CborError> {
        let ib = self.read_u8()?;
        let major = ib >> 5;
        let ai = ib & 0x1F;
        let val = match ai {
            0..=23 => u64::from(ai),
            24 => {
                let v = u64::from(self.read_u8()?);
                if require_canonical && v < 24 {
                    return Err(CborError::new(
                        ERR_CBOR_NON_CANONICAL,
                        "non-canonical 1-byte CBOR argument",
                    ));
                }
                v
            }
            25 => {
                let arr: [u8; 2] = self
                    .read_exact(2)?
                    .try_into()
                    .map_err(|_| CborError::new(ERR_CBOR_TRUNCATED, "truncated 2-byte arg"))?;
                let v = u64::from(u16::from_be_bytes(arr));
                if require_canonical && v <= u64::from(u8::MAX) {
                    return Err(CborError::new(
                        ERR_CBOR_NON_CANONICAL,
                        "non-canonical 2-byte CBOR argument",
                    ));
                }
                v
            }
            26 => {
                let arr: [u8; 4] = self
                    .read_exact(4)?
                    .try_into()
                    .map_err(|_| CborError::new(ERR_CBOR_TRUNCATED, "truncated 4-byte arg"))?;
                let v = u64::from(u32::from_be_bytes(arr));
                if require_canonical && v <= u64::from(u16::MAX) {
                    return Err(CborError::new(
                        ERR_CBOR_NON_CANONICAL,
                        "non-canonical 4-byte CBOR argument",
                    ));
                }
                v
            }
            27 => {
                let arr: [u8; 8] = self
                    .read_exact(8)?
                    .try_into()
                    .map_err(|_| CborError::new(ERR_CBOR_TRUNCATED, "truncated 8-byte arg"))?;
                let v = u64::from_be_bytes(arr);
                if require_canonical && v <= u64::from(u32::MAX) {
                    return Err(CborError::new(
                        ERR_CBOR_NON_CANONICAL,
                        "non-canonical 8-byte CBOR argument",
                    ));
                }
                v
            }
            31 => {
                return Err(CborError::new(
                    ERR_CBOR_INDEFINITE_FORBIDDEN,
                    "indefinite-length CBOR items are rejected",
                ));
            }
            _ => {
                return Err(CborError::new(
                    ERR_CBOR_NON_CANONICAL,
                    "reserved CBOR additional information value",
                ));
            }
        };
        Ok((major, val))
    }
}

/// Decodes a single CBOR data item, rejecting trailing bytes.
pub fn decode_cbor(bytes: &[u8], limits: &CborLimits) -> Result<CborValue, CborError> {
    if bytes.len() > limits.max_bytes {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!(
                "CBOR input {} exceeds max_bytes {}",
                bytes.len(),
                limits.max_bytes
            ),
        ));
    }
    let mut cursor = CborCursor::new(bytes);
    let mut items = 0usize;
    let val = decode_cbor_item(&mut cursor, 0, &mut items, limits)?;
    if cursor.remaining() != 0 {
        return Err(CborError::new(
            ERR_CBOR_TRAILING_BYTES,
            format!("{} trailing byte(s) after CBOR item", cursor.remaining()),
        ));
    }
    Ok(val)
}

fn decode_cbor_item(
    cursor: &mut CborCursor<'_>,
    depth: usize,
    items: &mut usize,
    limits: &CborLimits,
) -> Result<CborValue, CborError> {
    if depth > limits.max_depth {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR depth {depth} exceeds max_depth {}", limits.max_depth),
        ));
    }
    *items += 1;
    if *items > limits.max_items {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CBOR item count exceeds max_items {}", limits.max_items),
        ));
    }

    let (major, arg) = cursor.read_head(limits.require_canonical)?;
    match major {
        0 => Ok(CborValue::Unsigned(arg)),
        1 => Ok(CborValue::Negative(-1i128 - i128::from(arg))),
        2 => {
            let len = usize::try_from(arg)
                .map_err(|_| CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "bstr len overflow"))?;
            let slice = cursor.read_exact(len)?;
            Ok(CborValue::Bytes(slice.to_vec()))
        }
        3 => {
            let len = usize::try_from(arg)
                .map_err(|_| CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "tstr len overflow"))?;
            let slice = cursor.read_exact(len)?;
            let s = std::str::from_utf8(slice).map_err(|_| {
                CborError::new(ERR_CBOR_INVALID_UTF8, "CBOR text string is not valid UTF-8")
            })?;
            Ok(CborValue::Text(s.to_string()))
        }
        4 => {
            let count = usize::try_from(arg)
                .map_err(|_| CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "array len overflow"))?;
            if count > cursor.remaining() {
                return Err(CborError::new(
                    ERR_CBOR_TRUNCATED,
                    "CBOR array length exceeds remaining bytes",
                ));
            }
            let mut out = Vec::with_capacity(count);
            for _ in 0..count {
                out.push(decode_cbor_item(cursor, depth + 1, items, limits)?);
            }
            Ok(CborValue::Array(out))
        }
        5 => {
            let count = usize::try_from(arg)
                .map_err(|_| CborError::new(ERR_CBOR_LIMIT_EXCEEDED, "map len overflow"))?;
            if count.saturating_mul(2) > cursor.remaining() {
                return Err(CborError::new(
                    ERR_CBOR_TRUNCATED,
                    "CBOR map length exceeds remaining bytes",
                ));
            }
            let mut entries = Vec::with_capacity(count);
            let mut prev_key_bytes: Option<&[u8]> = None;
            for _ in 0..count {
                let key_start = cursor.pos;
                let key = decode_cbor_item(cursor, depth + 1, items, limits)?;
                let key_end = cursor.pos;
                let key_slice = cursor
                    .bytes
                    .get(key_start..key_end)
                    .ok_or_else(|| CborError::new(ERR_CBOR_TRUNCATED, "invalid map key slice"))?;
                if let Some(prev) = prev_key_bytes {
                    if key_slice == prev {
                        return Err(CborError::new(
                            ERR_CBOR_DUPLICATE_KEY,
                            "duplicate CBOR map key",
                        ));
                    }
                    if limits.require_canonical {
                        let cmp = prev
                            .len()
                            .cmp(&key_slice.len())
                            .then_with(|| prev.cmp(key_slice));
                        if cmp != std::cmp::Ordering::Less {
                            return Err(CborError::new(
                                ERR_CBOR_NON_CANONICAL,
                                "CBOR map keys not in RFC 8949 deterministic order",
                            ));
                        }
                    }
                }
                prev_key_bytes = Some(key_slice);
                let val = decode_cbor_item(cursor, depth + 1, items, limits)?;
                entries.push((key, val));
            }
            Ok(CborValue::Map(entries))
        }
        6 => {
            let inner = decode_cbor_item(cursor, depth + 1, items, limits)?;
            Ok(CborValue::Tag(arg, Box::new(inner)))
        }
        7 => match arg {
            20 => Ok(CborValue::Bool(false)),
            21 => Ok(CborValue::Bool(true)),
            22 => Ok(CborValue::Null),
            23 => Ok(CborValue::Undefined),
            other => Err(CborError::new(
                ERR_CBOR_UNSUPPORTED_SIMPLE,
                format!("unsupported CBOR simple/float value {other}"),
            )),
        },
        _ => Err(CborError::new(
            ERR_CBOR_NON_CANONICAL,
            "unreachable CBOR major type",
        )),
    }
}

/// Encodes a sequence of CBOR data items per RFC 8742 (concatenated self-delimiting items).
pub fn encode_cbor_sequence(
    items: &[CborValue],
    limits: &CborLimits,
) -> Result<Vec<u8>, CborError> {
    let mut out = Vec::new();
    let mut total_nodes = 0usize;
    for item in items {
        encode_cbor_into(item, 0, &mut total_nodes, limits, &mut out)?;
    }
    Ok(out)
}

/// Decodes an RFC 8742 CBOR Sequence into its ordered list of CBOR data items.
pub fn decode_cbor_sequence(
    bytes: &[u8],
    limits: &CborLimits,
) -> Result<Vec<CborValue>, CborError> {
    if bytes.len() > limits.max_bytes {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!(
                "CBOR sequence {} exceeds max_bytes {}",
                bytes.len(),
                limits.max_bytes
            ),
        ));
    }
    let mut cursor = CborCursor::new(bytes);
    let mut total_nodes = 0usize;
    let mut out = Vec::new();
    while cursor.remaining() > 0 {
        out.push(decode_cbor_item(&mut cursor, 0, &mut total_nodes, limits)?);
    }
    Ok(out)
}

// ============================================================================
// RFC 8610 CDDL Subset Schema AST, Parser & Validator
// ============================================================================

/// Map key literal supported in the RFC 8610 CDDL subset.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum CddlMapKey {
    Int(i128),
    Text(String),
}

impl CddlMapKey {
    fn matches(&self, val: &CborValue) -> bool {
        match (self, val) {
            (Self::Int(n), _) => val.as_i128() == Some(*n),
            (Self::Text(s), CborValue::Text(t)) => s == t,
            _ => false,
        }
    }
}

/// Field specification within a CDDL map definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CddlMapField {
    pub key: CddlMapKey,
    pub value: CddlType,
    pub optional: bool,
}

/// Supported RFC 8610 CDDL type expressions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CddlType {
    Any,
    Bool,
    Null,
    Uint,
    Nint,
    Int,
    Bytes(Option<(usize, usize)>),
    Text(Option<(usize, usize)>),
    LiteralInt(i128),
    LiteralText(String),
    LiteralBool(bool),
    Array {
        elem: Box<CddlType>,
        min: usize,
        max: Option<usize>,
    },
    Tuple(Vec<CddlType>),
    Map(Vec<CddlMapField>),
    Tagged(u64, Box<CddlType>),
    Choice(Vec<CddlType>),
    RuleRef(String),
}

/// Collection of named RFC 8610 CDDL rules.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CddlSchema {
    pub rules: BTreeMap<String, CddlType>,
}

/// Validates a [`CborValue`] against `entry_rule` in `schema` with bounded depth.
pub fn validate_cddl(
    schema: &CddlSchema,
    entry_rule: &str,
    value: &CborValue,
    max_depth: usize,
) -> Result<(), CborError> {
    let root = schema.rules.get(entry_rule).ok_or_else(|| {
        CborError::new(
            ERR_CDDL_VALIDATION_FAILED,
            format!("missing CDDL entry rule '{entry_rule}'"),
        )
    })?;
    validate_cddl_type(schema, root, value, 0, max_depth)
}

fn validate_cddl_type(
    schema: &CddlSchema,
    ty: &CddlType,
    val: &CborValue,
    depth: usize,
    max_depth: usize,
) -> Result<(), CborError> {
    if depth > max_depth {
        return Err(CborError::new(
            ERR_CBOR_LIMIT_EXCEEDED,
            format!("CDDL validation depth {depth} exceeds max_depth {max_depth}"),
        ));
    }

    match ty {
        CddlType::Any => Ok(()),
        CddlType::Bool => match val {
            CborValue::Bool(_) => Ok(()),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected bool")),
        },
        CddlType::Null => match val {
            CborValue::Null => Ok(()),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected null")),
        },
        CddlType::Uint => match val {
            CborValue::Unsigned(_) => Ok(()),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected uint")),
        },
        CddlType::Nint => match val {
            CborValue::Negative(_) => Ok(()),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected nint")),
        },
        CddlType::Int => {
            if val.as_i128().is_some() {
                Ok(())
            } else {
                Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected int"))
            }
        }
        CddlType::Bytes(bounds) => match val {
            CborValue::Bytes(b) => check_size_bounds(b.len(), *bounds, "bstr"),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected bstr")),
        },
        CddlType::Text(bounds) => match val {
            CborValue::Text(s) => check_size_bounds(s.len(), *bounds, "tstr"),
            _ => Err(CborError::new(ERR_CDDL_VALIDATION_FAILED, "expected tstr")),
        },
        CddlType::LiteralInt(expected) => {
            if val.as_i128() == Some(*expected) {
                Ok(())
            } else {
                Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!("expected integer literal {expected}"),
                ))
            }
        }
        CddlType::LiteralText(expected) => match val {
            CborValue::Text(s) if s == expected => Ok(()),
            _ => Err(CborError::new(
                ERR_CDDL_VALIDATION_FAILED,
                format!("expected text literal \"{expected}\""),
            )),
        },
        CddlType::LiteralBool(expected) => match val {
            CborValue::Bool(b) if b == expected => Ok(()),
            _ => Err(CborError::new(
                ERR_CDDL_VALIDATION_FAILED,
                format!("expected bool literal {expected}"),
            )),
        },
        CddlType::Array { elem, min, max } => {
            let CborValue::Array(items) = val else {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    "expected CBOR array",
                ));
            };
            if items.len() < *min {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!("array length {} < min {min}", items.len()),
                ));
            }
            if let Some(m) = max
                && items.len() > *m
            {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!("array length {} > max {m}", items.len()),
                ));
            }
            for item in items {
                validate_cddl_type(schema, elem, item, depth + 1, max_depth)?;
            }
            Ok(())
        }
        CddlType::Tuple(elems) => {
            let CborValue::Array(items) = val else {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    "expected CBOR tuple array",
                ));
            };
            if items.len() != elems.len() {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!(
                        "tuple length mismatch: got {}, expected {}",
                        items.len(),
                        elems.len()
                    ),
                ));
            }
            for (expected, actual) in elems.iter().zip(items.iter()) {
                validate_cddl_type(schema, expected, actual, depth + 1, max_depth)?;
            }
            Ok(())
        }
        CddlType::Map(fields) => validate_cddl_map(schema, fields, val, depth, max_depth),
        CddlType::Tagged(expected_tag, inner_ty) => match val {
            CborValue::Tag(actual_tag, inner_val) if actual_tag == expected_tag => {
                validate_cddl_type(schema, inner_ty, inner_val, depth + 1, max_depth)
            }
            _ => Err(CborError::new(
                ERR_CDDL_VALIDATION_FAILED,
                format!("expected CBOR tag #{expected_tag}"),
            )),
        },
        CddlType::Choice(options) => {
            for opt in options {
                if validate_cddl_type(schema, opt, val, depth + 1, max_depth).is_ok() {
                    return Ok(());
                }
            }
            Err(CborError::new(
                ERR_CDDL_VALIDATION_FAILED,
                "value matched none of the CDDL choice alternatives",
            ))
        }
        CddlType::RuleRef(name) => {
            let target = schema.rules.get(name).ok_or_else(|| {
                CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!("unresolved CDDL rule reference '{name}'"),
                )
            })?;
            validate_cddl_type(schema, target, val, depth + 1, max_depth)
        }
    }
}

fn check_size_bounds(
    len: usize,
    bounds: Option<(usize, usize)>,
    kind: &str,
) -> Result<(), CborError> {
    if let Some((min, max)) = bounds
        && (len < min || len > max)
    {
        return Err(CborError::new(
            ERR_CDDL_VALIDATION_FAILED,
            format!("{kind} byte length {len} outside [{min}, {max}]"),
        ));
    }
    Ok(())
}

fn validate_cddl_map(
    schema: &CddlSchema,
    fields: &[CddlMapField],
    val: &CborValue,
    depth: usize,
    max_depth: usize,
) -> Result<(), CborError> {
    let CborValue::Map(entries) = val else {
        return Err(CborError::new(
            ERR_CDDL_VALIDATION_FAILED,
            "expected CBOR map",
        ));
    };

    for field in fields {
        let matched = entries.iter().find(|(k, _)| field.key.matches(k));
        match matched {
            Some((_, v)) => {
                validate_cddl_type(schema, &field.value, v, depth + 1, max_depth)?;
            }
            None if !field.optional => {
                return Err(CborError::new(
                    ERR_CDDL_VALIDATION_FAILED,
                    format!("missing required CDDL map key {:?}", field.key),
                ));
            }
            None => {}
        }
    }
    for (k, _) in entries {
        if !fields.iter().any(|f| f.key.matches(k)) {
            return Err(CborError::new(
                ERR_CDDL_VALIDATION_FAILED,
                "unexpected extra key in CBOR map",
            ));
        }
    }
    Ok(())
}

/// Parses an RFC 8610 CDDL subset schema string into a [`CddlSchema`].
pub fn parse_cddl_subset(src: &str) -> Result<CddlSchema, CborError> {
    let tokens = tokenize_cddl(src)?;
    let mut parser = CddlParser {
        tokens: &tokens,
        pos: 0,
    };
    let mut rules = BTreeMap::new();
    while parser.peek().is_some() {
        let name = parser.expect_ident()?;
        parser.expect_sym("=")?;
        let ty = parser.parse_type(0)?;
        if rules.insert(name.clone(), ty).is_some() {
            return Err(CborError::new(
                ERR_CDDL_SYNTAX,
                format!("duplicate CDDL rule '{name}'"),
            ));
        }
    }
    if rules.is_empty() {
        return Err(CborError::new(
            ERR_CDDL_SYNTAX,
            "CDDL schema contains no rules",
        ));
    }
    Ok(CddlSchema { rules })
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CddlToken {
    Ident(String),
    Text(String),
    Int(i128),
    Sym(String),
}

fn tokenize_cddl(src: &str) -> Result<Vec<CddlToken>, CborError> {
    let bytes = src.as_bytes();
    let mut i = 0usize;
    let mut tokens = Vec::new();
    while let Some(&b) = bytes.get(i) {
        if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
            i += 1;
            continue;
        }
        if b == b';' {
            while let Some(&c) = bytes.get(i) {
                i += 1;
                if c == b'\n' {
                    break;
                }
            }
            continue;
        }
        if b == b'"' {
            i += 1;
            let start = i;
            while let Some(&c) = bytes.get(i) {
                if c == b'"' {
                    break;
                }
                i += 1;
            }
            if bytes.get(i) != Some(&b'"') {
                return Err(CborError::new(
                    ERR_CDDL_SYNTAX,
                    "unterminated string literal in CDDL",
                ));
            }
            let s = std::str::from_utf8(bytes.get(start..i).unwrap_or(&[]))
                .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "invalid UTF-8 in CDDL string"))?;
            tokens.push(CddlToken::Text(s.to_string()));
            i += 1;
            continue;
        }
        if b == b'=' && bytes.get(i + 1) == Some(&b'>') {
            tokens.push(CddlToken::Sym("=>".to_string()));
            i += 2;
            continue;
        }
        if b == b'#' {
            let start = i;
            i += 1;
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_digit() || c == b'.' {
                    i += 1;
                } else {
                    break;
                }
            }
            let sym = std::str::from_utf8(bytes.get(start..i).unwrap_or(&[]))
                .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "invalid CDDL tag token"))?;
            tokens.push(CddlToken::Sym(sym.to_string()));
            continue;
        }
        if matches!(
            b,
            b'=' | b':'
                | b','
                | b'{'
                | b'}'
                | b'['
                | b']'
                | b'('
                | b')'
                | b'/'
                | b'?'
                | b'*'
                | b'+'
        ) {
            tokens.push(CddlToken::Sym((b as char).to_string()));
            i += 1;
            continue;
        }
        if b == b'-' || b.is_ascii_digit() {
            let start = i;
            if b == b'-' {
                i += 1;
            }
            let digit_start = i;
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_digit() {
                    i += 1;
                } else {
                    break;
                }
            }
            if i == digit_start {
                return Err(CborError::new(
                    ERR_CDDL_SYNTAX,
                    "invalid negative sign in CDDL",
                ));
            }
            let s = std::str::from_utf8(bytes.get(start..i).unwrap_or(&[]))
                .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "invalid integer token"))?;
            let val: i128 = s
                .parse()
                .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "CDDL integer overflow"))?;
            tokens.push(CddlToken::Int(val));
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while let Some(&c) = bytes.get(i) {
                if c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-') {
                    i += 1;
                } else {
                    break;
                }
            }
            let ident = std::str::from_utf8(bytes.get(start..i).unwrap_or(&[]))
                .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "invalid CDDL identifier"))?;
            tokens.push(CddlToken::Ident(ident.to_string()));
            continue;
        }
        return Err(CborError::new(
            ERR_CDDL_SYNTAX,
            format!("unexpected byte 0x{b:02x} in CDDL"),
        ));
    }
    Ok(tokens)
}

struct CddlParser<'a> {
    tokens: &'a [CddlToken],
    pos: usize,
}

impl<'a> CddlParser<'a> {
    fn peek(&self) -> Option<&CddlToken> {
        self.tokens.get(self.pos)
    }

    fn bump(&mut self) -> Option<&CddlToken> {
        let tok = self.tokens.get(self.pos)?;
        self.pos += 1;
        Some(tok)
    }

    fn expect_ident(&mut self) -> Result<String, CborError> {
        match self.bump() {
            Some(CddlToken::Ident(s)) => Ok(s.clone()),
            _ => Err(CborError::new(ERR_CDDL_SYNTAX, "expected CDDL identifier")),
        }
    }

    fn expect_sym(&mut self, expected: &str) -> Result<(), CborError> {
        match self.bump() {
            Some(CddlToken::Sym(s)) if s == expected => Ok(()),
            _ => Err(CborError::new(
                ERR_CDDL_SYNTAX,
                format!("expected '{expected}' in CDDL"),
            )),
        }
    }

    fn is_sym(&self, expected: &str) -> bool {
        matches!(self.peek(), Some(CddlToken::Sym(s)) if s == expected)
    }

    fn parse_type(&mut self, depth: usize) -> Result<CddlType, CborError> {
        if depth > 64 {
            return Err(CborError::new(
                ERR_CBOR_LIMIT_EXCEEDED,
                "CDDL parser nesting depth exceeded",
            ));
        }
        let first = self.parse_atom(depth)?;
        if !self.is_sym("/") {
            return Ok(first);
        }
        let mut choices = vec![first];
        while self.is_sym("/") {
            self.bump();
            choices.push(self.parse_atom(depth)?);
        }
        Ok(CddlType::Choice(choices))
    }

    fn parse_atom(&mut self, depth: usize) -> Result<CddlType, CborError> {
        match self.peek().cloned() {
            Some(CddlToken::Ident(name)) => {
                self.bump();
                Ok(match name.as_str() {
                    "any" => CddlType::Any,
                    "bool" => CddlType::Bool,
                    "null" | "nil" => CddlType::Null,
                    "uint" => CddlType::Uint,
                    "nint" => CddlType::Nint,
                    "int" => CddlType::Int,
                    "bstr" | "bytes" => CddlType::Bytes(None),
                    "tstr" | "text" => CddlType::Text(None),
                    "true" => CddlType::LiteralBool(true),
                    "false" => CddlType::LiteralBool(false),
                    _ => CddlType::RuleRef(name),
                })
            }
            Some(CddlToken::Int(n)) => {
                self.bump();
                Ok(CddlType::LiteralInt(n))
            }
            Some(CddlToken::Text(s)) => {
                self.bump();
                Ok(CddlType::LiteralText(s))
            }
            Some(CddlToken::Sym(s)) if s == "[" => self.parse_array_or_tuple(depth + 1),
            Some(CddlToken::Sym(s)) if s == "{" => self.parse_map(depth + 1),
            Some(CddlToken::Sym(s)) if s.starts_with("#6.") => {
                self.bump();
                let tag_num: u64 = s
                    .strip_prefix("#6.")
                    .unwrap_or("")
                    .parse()
                    .map_err(|_| CborError::new(ERR_CDDL_SYNTAX, "invalid #6.tag number"))?;
                self.expect_sym("(")?;
                let inner = self.parse_type(depth + 1)?;
                self.expect_sym(")")?;
                Ok(CddlType::Tagged(tag_num, Box::new(inner)))
            }
            Some(CddlToken::Sym(s)) if s == "(" => {
                self.bump();
                let inner = self.parse_type(depth + 1)?;
                self.expect_sym(")")?;
                Ok(inner)
            }
            _ => Err(CborError::new(
                ERR_CDDL_SYNTAX,
                "unexpected token in CDDL type expression",
            )),
        }
    }

    fn parse_array_or_tuple(&mut self, depth: usize) -> Result<CddlType, CborError> {
        self.expect_sym("[")?;
        if self.is_sym("]") {
            self.bump();
            return Ok(CddlType::Tuple(Vec::new()));
        }
        if self.is_sym("*") || self.is_sym("+") {
            let min = if self.is_sym("+") { 1 } else { 0 };
            self.bump();
            let elem = self.parse_type(depth)?;
            self.expect_sym("]")?;
            return Ok(CddlType::Array {
                elem: Box::new(elem),
                min,
                max: None,
            });
        }
        let mut elems = vec![self.parse_type(depth)?];
        while self.is_sym(",") {
            self.bump();
            if self.is_sym("]") {
                break;
            }
            elems.push(self.parse_type(depth)?);
        }
        self.expect_sym("]")?;
        Ok(CddlType::Tuple(elems))
    }

    fn parse_map(&mut self, depth: usize) -> Result<CddlType, CborError> {
        self.expect_sym("{")?;
        let mut fields = Vec::new();
        while !self.is_sym("}") {
            let optional = if self.is_sym("?") {
                self.bump();
                true
            } else {
                false
            };
            let key = match self.bump() {
                Some(CddlToken::Ident(k)) => CddlMapKey::Text(k.clone()),
                Some(CddlToken::Text(k)) => CddlMapKey::Text(k.clone()),
                Some(CddlToken::Int(n)) => CddlMapKey::Int(*n),
                _ => {
                    return Err(CborError::new(
                        ERR_CDDL_SYNTAX,
                        "expected CDDL map field key",
                    ));
                }
            };
            if self.is_sym(":") {
                self.bump();
            } else if self.is_sym("=>") {
                self.bump();
            } else {
                return Err(CborError::new(
                    ERR_CDDL_SYNTAX,
                    "expected ':' or '=>' in CDDL map field",
                ));
            }
            let value = self.parse_type(depth)?;
            fields.push(CddlMapField {
                key,
                value,
                optional,
            });
            if self.is_sym(",") {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_sym("}")?;
        Ok(CddlType::Map(fields))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cbor_sequence_roundtrip_rfc8742() {
        let limits = CborLimits::default();
        let seq = vec![
            CborValue::Unsigned(42),
            CborValue::Text("gift-seq".to_string()),
            CborValue::Array(vec![CborValue::Bool(true), CborValue::Null]),
        ];
        let bytes = encode_cbor_sequence(&seq, &limits).expect("encode seq");
        let decoded = decode_cbor_sequence(&bytes, &limits).expect("decode seq");
        assert_eq!(decoded, seq);
    }

    #[test]
    fn cddl_subset_validates_nested_tagged_map_and_rejects_bad_types() {
        let cddl = r#"
            envelope = #6.18(payload)
            payload = {
                id: uint,
                mode: "fast" / "strict",
                tags: [+ tstr],
                ? note: tstr
            }
        "#;
        let schema = parse_cddl_subset(cddl).expect("parse cddl");
        let valid = CborValue::Tag(
            18,
            Box::new(CborValue::Map(vec![
                (CborValue::Text("id".to_string()), CborValue::Unsigned(7)),
                (
                    CborValue::Text("mode".to_string()),
                    CborValue::Text("strict".to_string()),
                ),
                (
                    CborValue::Text("tags".to_string()),
                    CborValue::Array(vec![CborValue::Text("m4".to_string())]),
                ),
            ])),
        );
        assert_eq!(validate_cddl(&schema, "envelope", &valid, 32), Ok(()));

        let bad_mode = CborValue::Tag(
            18,
            Box::new(CborValue::Map(vec![
                (CborValue::Text("id".to_string()), CborValue::Unsigned(7)),
                (
                    CborValue::Text("mode".to_string()),
                    CborValue::Text("unsafe".to_string()),
                ),
                (
                    CborValue::Text("tags".to_string()),
                    CborValue::Array(vec![CborValue::Text("m4".to_string())]),
                ),
            ])),
        );
        assert_eq!(
            validate_cddl(&schema, "envelope", &bad_mode, 32)
                .unwrap_err()
                .code,
            ERR_CDDL_VALIDATION_FAILED
        );
    }
}
