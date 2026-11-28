//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

const BUF_CAP_4K: usize = 4_096;
use super::cursor::{Cursor, WireError, bounded_cap};
use super::limits::{
    CBOR_PREALLOC_CAP, MAX_CBOR_DEPTH_ZONE_A, MAX_CBOR_DEPTH_ZONE_C, MAX_CBOR_ITEMS,
    MAX_GSP2_PAYLOAD_BYTES,
};

// ============================================================================
// 7. GFCBOR1 (strict RFC 8949 Section 4.2 CDE canonical CBOR, iterative parser, DoS-hardened).
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CborValue {
    Unsigned(u64),
    Negative(i128), // Represents -1 - n
    Bytes(Vec<u8>),
    Text(String),
    Array(Vec<CborValue>),
    Map(Vec<(CborValue, CborValue)>), // Strictly sorted in RFC 8949 Section 4.2 CDE byte order
    Bool(bool),
    Null,
}

#[derive(Debug, Clone, Copy)]
pub struct CborLimits {
    pub max_depth: usize,
    pub max_bytes: usize,
    pub max_items: usize,
}

impl CborLimits {
    pub const ZONE_A: Self = Self {
        max_depth: MAX_CBOR_DEPTH_ZONE_A,
        max_bytes: 64 * 1024,
        max_items: BUF_CAP_4K,
    };
    pub const ZONE_C: Self = Self {
        max_depth: MAX_CBOR_DEPTH_ZONE_C,
        max_bytes: MAX_GSP2_PAYLOAD_BYTES,
        max_items: MAX_CBOR_ITEMS,
    };
}

fn encode_cbor_head(major: u8, val: u64, out: &mut Vec<u8>) {
    let mt = major << 5;
    if val < 24 {
        out.push(mt | (val as u8));
    } else if val <= u64::from(u8::MAX) {
        out.push(mt | 24);
        out.push(val as u8);
    } else if val <= u64::from(u16::MAX) {
        out.push(mt | 25);
        out.extend_from_slice(&(val as u16).to_be_bytes());
    } else if val <= u64::from(u32::MAX) {
        out.push(mt | 26);
        out.extend_from_slice(&(val as u32).to_be_bytes());
    } else {
        out.push(mt | 27);
        out.extend_from_slice(&val.to_be_bytes());
    }
}

fn decode_cbor_head_canonical(cur: &mut Cursor<'_>) -> Result<(u8, u64), WireError> {
    let ib = cur.read_u8()?;
    let major = ib >> 5;
    let ai = ib & 0x1F;
    let val = match ai {
        0..=23 => u64::from(ai),
        24 => {
            let v = u64::from(cur.read_u8()?);
            if v < 24 {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        25 => {
            let b = cur.read_bytes(2)?;
            let arr: [u8; 2] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from(u16::from_be_bytes(arr));
            if v <= u64::from(u8::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        26 => {
            let b = cur.read_bytes(4)?;
            let arr: [u8; 4] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from(u32::from_be_bytes(arr));
            if v <= u64::from(u16::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        27 => {
            let b = cur.read_bytes(8)?;
            let arr: [u8; 8] = b.try_into().map_err(|_| WireError::UnexpectedEof)?;
            let v = u64::from_be_bytes(arr);
            if v <= u64::from(u32::MAX) {
                return Err(WireError::NonCanonicalVarint);
            }
            v
        }
        31 => return Err(WireError::UnsupportedCborFeature("indefinite length")),
        _ => {
            return Err(WireError::UnsupportedCborFeature(
                "reserved additional info",
            ));
        }
    };
    Ok((major, val))
}

/// RFC 8949 Section 4.2 CDE key ordering: ascending by canonical byte length, then lexicographically.
fn cde_key_cmp(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

pub fn encode_gfcbor1(val: &CborValue, limits: CborLimits) -> Result<Vec<u8>, WireError> {
    let mut out = Vec::new();
    encode_cbor_inner(val, 0, limits, &mut out)?;
    if out.len() > limits.max_bytes {
        return Err(WireError::LimitExceeded("GFCBOR1 max_bytes"));
    }
    Ok(out)
}

fn encode_cbor_inner(
    val: &CborValue,
    depth: usize,
    limits: CborLimits,
    out: &mut Vec<u8>,
) -> Result<(), WireError> {
    if depth > limits.max_depth {
        return Err(WireError::MaxDepthExceeded(depth));
    }
    match val {
        CborValue::Unsigned(n) => encode_cbor_head(0, *n, out),
        CborValue::Negative(n) => {
            if *n >= 0 {
                return Err(WireError::NonCanonicalVarint);
            }
            let enc = (-1i128 - *n) as u64;
            encode_cbor_head(1, enc, out);
        }
        CborValue::Bytes(b) => {
            encode_cbor_head(2, b.len() as u64, out);
            out.extend_from_slice(b);
        }
        CborValue::Text(s) => {
            encode_cbor_head(3, s.len() as u64, out);
            out.extend_from_slice(s.as_bytes());
        }
        CborValue::Array(items) => {
            encode_cbor_head(4, items.len() as u64, out);
            for item in items {
                encode_cbor_inner(item, depth + 1, limits, out)?;
            }
        }
        CborValue::Map(entries) => {
            // Encode all keys, sort per RFC 8949 Section 4.2, and reject duplicates.
            let mut encoded_pairs: Vec<(Vec<u8>, Vec<u8>)> = Vec::with_capacity(entries.len());
            for (k, v) in entries {
                let mut kb = Vec::new();
                let mut vb = Vec::new();
                encode_cbor_inner(k, depth + 1, limits, &mut kb)?;
                encode_cbor_inner(v, depth + 1, limits, &mut vb)?;
                encoded_pairs.push((kb, vb));
            }
            encoded_pairs.sort_by(|(ka, _), (kb, _)| cde_key_cmp(ka, kb));
            for w in encoded_pairs.windows(2) {
                match (w.first(), w.get(1)) {
                    (Some(a), Some(b)) if a.0 == b.0 => {
                        return Err(WireError::DuplicateKey);
                    }
                    _ => {}
                }
            }
            encode_cbor_head(5, encoded_pairs.len() as u64, out);
            for (kb, vb) in encoded_pairs {
                out.extend_from_slice(&kb);
                out.extend_from_slice(&vb);
            }
        }
        CborValue::Bool(false) => out.push(0xF4),
        CborValue::Bool(true) => out.push(0xF5),
        CborValue::Null => out.push(0xF6),
    }
    Ok(())
}

enum CborFrame {
    Array {
        remaining: usize,
        items: Vec<CborValue>,
    },
    Map {
        remaining_pairs: usize,
        entries: Vec<(CborValue, CborValue)>,
        pending_key: Option<(CborValue, Vec<u8>)>,
        prev_key_bytes: Option<Vec<u8>>,
        expecting_key: bool,
    },
}

/// Purely iterative (zero-recursion) `GFCBOR1` decoder guarding against deep-nesting stack overflow and out-of-order key attacks.
pub fn decode_gfcbor1(bytes: &[u8], limits: CborLimits) -> Result<CborValue, WireError> {
    if bytes.len() > limits.max_bytes {
        return Err(WireError::LimitExceeded("GFCBOR1 max_bytes"));
    }
    let mut cur = Cursor::new(bytes);
    let mut stack: Vec<CborFrame> = Vec::new();
    let mut item_count: usize = 0;

    loop {
        item_count = item_count.saturating_add(1);
        if item_count > limits.max_items {
            return Err(WireError::LimitExceeded("GFCBOR1 max_items"));
        }

        let elem_start = cur.pos;
        let (major, arg) = decode_cbor_head_canonical(&mut cur)?;
        let produced: Option<CborValue> = match major {
            0 => Some(CborValue::Unsigned(arg)),
            1 => Some(CborValue::Negative(-1i128 - i128::from(arg))),
            2 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor bytes"))?;
                if len > limits.max_bytes {
                    return Err(WireError::LimitExceeded("cbor bytes"));
                }
                Some(CborValue::Bytes(cur.read_bytes(len)?.to_vec()))
            }
            3 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor text"))?;
                if len > limits.max_bytes {
                    return Err(WireError::LimitExceeded("cbor text"));
                }
                let raw = cur.read_bytes(len)?;
                let s = std::str::from_utf8(raw).map_err(|_| WireError::InvalidUtf8OrNul)?;
                Some(CborValue::Text(s.to_owned()))
            }
            4 => {
                let len =
                    usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor array"))?;
                if len == 0 {
                    Some(CborValue::Array(Vec::new()))
                } else {
                    let next_depth = stack.len() + 1;
                    if next_depth > limits.max_depth {
                        return Err(WireError::MaxDepthExceeded(next_depth));
                    }
                    let cap = bounded_cap(len, CBOR_PREALLOC_CAP, cur.remaining(), 1);
                    stack.push(CborFrame::Array {
                        remaining: len,
                        items: Vec::with_capacity(cap),
                    });
                    None
                }
            }
            5 => {
                let len = usize::try_from(arg).map_err(|_| WireError::LimitExceeded("cbor map"))?;
                if len == 0 {
                    Some(CborValue::Map(Vec::new()))
                } else {
                    let next_depth = stack.len() + 1;
                    if next_depth > limits.max_depth {
                        return Err(WireError::MaxDepthExceeded(next_depth));
                    }
                    let cap = bounded_cap(len, CBOR_PREALLOC_CAP, cur.remaining(), 2);
                    stack.push(CborFrame::Map {
                        remaining_pairs: len,
                        entries: Vec::with_capacity(cap),
                        pending_key: None,
                        prev_key_bytes: None,
                        expecting_key: true,
                    });
                    None
                }
            }
            7 => match arg {
                20 => Some(CborValue::Bool(false)),
                21 => Some(CborValue::Bool(true)),
                22 => Some(CborValue::Null),
                _ => return Err(WireError::UnsupportedCborFeature("simple/float")),
            },
            _ => return Err(WireError::UnsupportedCborFeature("cbor tag")),
        };

        let Some(mut val) = produced else {
            continue;
        };
        let mut val_raw_end = cur.pos;
        let mut val_raw_start = elem_start;

        // Reduce upward along the explicit stack.
        loop {
            match stack.pop() {
                None => {
                    cur.finish_exact()?;
                    return Ok(val);
                }
                Some(CborFrame::Array {
                    mut remaining,
                    mut items,
                }) => {
                    items.push(val);
                    remaining -= 1;
                    if remaining == 0 {
                        val = CborValue::Array(items);
                        val_raw_start = 0; // Container keys are re-encoded at the parent level to obtain exact canonical bytes
                        val_raw_end = 0;
                    } else {
                        stack.push(CborFrame::Array { remaining, items });
                        break;
                    }
                }
                Some(CborFrame::Map {
                    mut remaining_pairs,
                    mut entries,
                    mut pending_key,
                    mut prev_key_bytes,
                    expecting_key,
                }) => {
                    if expecting_key {
                        let key_bytes = if val_raw_end > val_raw_start {
                            bytes
                                .get(val_raw_start..val_raw_end)
                                .ok_or(WireError::UnexpectedEof)?
                                .to_vec()
                        } else {
                            encode_gfcbor1(&val, limits)?
                        };
                        if let Some(ref prev) = prev_key_bytes {
                            match cde_key_cmp(prev, &key_bytes) {
                                std::cmp::Ordering::Equal => return Err(WireError::DuplicateKey),
                                std::cmp::Ordering::Greater => {
                                    return Err(WireError::NonCanonicalOrder("GFCBOR1 map keys"));
                                }
                                std::cmp::Ordering::Less => {}
                            }
                        }
                        prev_key_bytes = Some(key_bytes.clone());
                        pending_key = Some((val, key_bytes));
                        stack.push(CborFrame::Map {
                            remaining_pairs,
                            entries,
                            pending_key,
                            prev_key_bytes,
                            expecting_key: false,
                        });
                        break;
                    } else {
                        let (k, _) = pending_key.take().ok_or(WireError::UnexpectedEof)?;
                        entries.push((k, val));
                        remaining_pairs -= 1;
                        if remaining_pairs == 0 {
                            val = CborValue::Map(entries);
                            val_raw_start = 0;
                            val_raw_end = 0;
                        } else {
                            stack.push(CborFrame::Map {
                                remaining_pairs,
                                entries,
                                pending_key: None,
                                prev_key_bytes,
                                expecting_key: true,
                            });
                            break;
                        }
                    }
                }
            }
        }
    }
}
