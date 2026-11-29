// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! RFC 6455 WebSocket wire frame codec (`FIN`, `RSV1..3`, opcode, masking key,
//! canonical 7/16/64-bit payload length, control frame bounds, and Section 7.4
//! close status code validation).

use std::error::Error;
use std::fmt;

use crate::protocol_constants::BUF_CAP_64K;

/// Maximum payload size (125 bytes) permitted on RFC 6455 control frames (`Close`, `Ping`, `Pong`).
pub const WS_MAX_CONTROL_PAYLOAD: usize = 125;

const ERR_WS_TRUNCATED: &str = "E-CODEC-WS-TRUNCATED";
const ERR_WS_INVALID_OPCODE: &str = "E-CODEC-WS-INVALID-OPCODE";
const ERR_WS_NONZERO_RSV: &str = "E-CODEC-WS-NONZERO-RSV";
const ERR_WS_CONTROL_FRAGMENTED: &str = "E-CODEC-WS-CONTROL-FRAGMENTED";
const ERR_WS_CONTROL_TOO_LARGE: &str = "E-CODEC-WS-CONTROL-TOO-LARGE";
const ERR_WS_NON_CANONICAL_LEN: &str = "E-CODEC-WS-NON-CANONICAL-LEN";
const ERR_WS_MSB_SET_LEN64: &str = "E-CODEC-WS-MSB-SET-LEN64";
const ERR_WS_INVALID_CLOSE_CODE: &str = "E-CODEC-WS-INVALID-CLOSE-CODE";
const ERR_WS_INVALID_UTF8: &str = "E-CODEC-WS-INVALID-UTF8";
const ERR_WS_PAYLOAD_LIMIT: &str = "E-CODEC-WS-PAYLOAD-LIMIT";
const ERR_WS_MASK_POLICY: &str = "E-CODEC-WS-MASK-POLICY";

/// Structured error returned by RFC 6455 frame encoding, decoding, or close validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsError {
    pub code: &'static str,
    pub message: String,
}

impl WsError {
    #[must_use]
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl fmt::Display for WsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl Error for WsError {}

/// Validated RFC 6455 Section 5.2 frame opcodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum WsOpcode {
    Continuation = 0x0,
    Text = 0x1,
    Binary = 0x2,
    Close = 0x8,
    Ping = 0x9,
    Pong = 0xA,
}

impl WsOpcode {
    /// Parses a 4-bit opcode nibble, rejecting reserved opcodes `0x3..=0x7` and `0xB..=0xF`.
    pub fn from_nibble(raw: u8) -> Result<Self, WsError> {
        match raw {
            0x0 => Ok(Self::Continuation),
            0x1 => Ok(Self::Text),
            0x2 => Ok(Self::Binary),
            0x8 => Ok(Self::Close),
            0x9 => Ok(Self::Ping),
            0xA => Ok(Self::Pong),
            other => Err(WsError::new(
                ERR_WS_INVALID_OPCODE,
                format!("reserved or invalid WebSocket opcode 0x{other:x}"),
            )),
        }
    }

    /// Returns `true` for control frames (`Close`, `Ping`, `Pong`).
    #[must_use]
    pub const fn is_control(self) -> bool {
        (self as u8) >= 0x8
    }
}

/// Validates whether `code` is legal on the wire in an RFC 6455 Close frame.
///
/// Per RFC 6455 Section 7.4:
/// - `1000..=1003` and `1007..=1014` and `3000..=4999` are valid on the wire.
/// - `1005`, `1006`, and `1015` are pseudo-codes that MUST NOT be transmitted on the wire.
#[must_use]
pub const fn is_valid_wire_close_code(code: u16) -> bool {
    matches!(code, 1000..=1003 | 1007..=1014 | 3000..=4999)
}

/// Encodes a validated Close frame payload (`2-byte BE code || UTF-8 reason`).
pub fn encode_close_payload(code: u16, reason: &str) -> Result<Vec<u8>, WsError> {
    if !is_valid_wire_close_code(code) {
        return Err(WsError::new(
            ERR_WS_INVALID_CLOSE_CODE,
            format!("invalid RFC 6455 wire close code {code}"),
        ));
    }
    let total_len = 2usize.saturating_add(reason.len());
    if total_len > WS_MAX_CONTROL_PAYLOAD {
        return Err(WsError::new(
            ERR_WS_CONTROL_TOO_LARGE,
            format!("close payload length {total_len} exceeds 125 bytes"),
        ));
    }
    let mut out = Vec::with_capacity(total_len);
    out.extend_from_slice(&code.to_be_bytes());
    out.extend_from_slice(reason.as_bytes());
    Ok(out)
}

/// Decodes and validates an RFC 6455 Close frame payload.
///
/// Returns `Ok(None)` for an empty 0-byte payload, `Err` for a 1-byte payload or
/// invalid close code / non-UTF-8 reason, and `Ok(Some((code, reason)))` otherwise.
pub fn decode_close_payload(payload: &[u8]) -> Result<Option<(u16, String)>, WsError> {
    if payload.is_empty() {
        return Ok(None);
    }
    if payload.len() < 2 {
        return Err(WsError::new(
            ERR_WS_INVALID_CLOSE_CODE,
            "non-empty Close frame payload must be at least 2 bytes",
        ));
    }
    if payload.len() > WS_MAX_CONTROL_PAYLOAD {
        return Err(WsError::new(
            ERR_WS_CONTROL_TOO_LARGE,
            "Close frame payload exceeds 125 bytes",
        ));
    }
    let code_arr: [u8; 2] = payload
        .get(..2)
        .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "missing close code"))?
        .try_into()
        .map_err(|_| WsError::new(ERR_WS_TRUNCATED, "missing close code"))?;
    let code = u16::from_be_bytes(code_arr);
    if !is_valid_wire_close_code(code) {
        return Err(WsError::new(
            ERR_WS_INVALID_CLOSE_CODE,
            format!("invalid RFC 6455 wire close code {code}"),
        ));
    }
    let reason_bytes = payload
        .get(2..)
        .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "invalid close reason slice"))?;
    let reason = std::str::from_utf8(reason_bytes)
        .map_err(|_| WsError::new(ERR_WS_INVALID_UTF8, "Close frame reason is not valid UTF-8"))?;
    Ok(Some((code, reason.to_string())))
}

/// Parsed or constructible RFC 6455 WebSocket frame (with unmasked logical `payload`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WsFrame {
    pub fin: bool,
    pub rsv1: bool,
    pub rsv2: bool,
    pub rsv3: bool,
    pub opcode: WsOpcode,
    pub masking_key: Option<[u8; 4]>,
    pub payload: Vec<u8>,
}

/// Policy and DoS bounds for the RFC 6455 WebSocket frame codec.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WsCodecConfig {
    pub max_payload_bytes: usize,
    pub allow_rsv_bits: bool,
    /// `Some(true)` requires masked frames (server-side), `Some(false)` requires unmasked
    /// frames (client-side), `None` accepts both.
    pub require_masked: Option<bool>,
}

impl Default for WsCodecConfig {
    fn default() -> Self {
        Self {
            max_payload_bytes: BUF_CAP_64K * 16,
            allow_rsv_bits: false,
            require_masked: None,
        }
    }
}

fn validate_frame_invariants(frame: &WsFrame, config: &WsCodecConfig) -> Result<(), WsError> {
    if !config.allow_rsv_bits && (frame.rsv1 || frame.rsv2 || frame.rsv3) {
        return Err(WsError::new(
            ERR_WS_NONZERO_RSV,
            "non-zero RSV bits are forbidden when no extension is negotiated",
        ));
    }
    if frame.opcode.is_control() {
        if !frame.fin {
            return Err(WsError::new(
                ERR_WS_CONTROL_FRAGMENTED,
                "RFC 6455 control frames MUST NOT be fragmented (FIN must be true)",
            ));
        }
        if frame.payload.len() > WS_MAX_CONTROL_PAYLOAD {
            return Err(WsError::new(
                ERR_WS_CONTROL_TOO_LARGE,
                format!(
                    "control frame payload {} exceeds 125 bytes",
                    frame.payload.len()
                ),
            ));
        }
    }
    if frame.payload.len() > config.max_payload_bytes {
        return Err(WsError::new(
            ERR_WS_PAYLOAD_LIMIT,
            format!(
                "frame payload {} exceeds max_payload_bytes {}",
                frame.payload.len(),
                config.max_payload_bytes
            ),
        ));
    }
    if let Some(expected_mask) = config.require_masked
        && frame.masking_key.is_some() != expected_mask
    {
        return Err(WsError::new(
            ERR_WS_MASK_POLICY,
            format!(
                "masking policy violation: expected masked={expected_mask}, got {}",
                frame.masking_key.is_some()
            ),
        ));
    }
    if frame.opcode == WsOpcode::Close {
        let _ = decode_close_payload(&frame.payload)?;
    }
    Ok(())
}

/// Encodes a [`WsFrame`] into RFC 6455 wire bytes with minimal canonical payload length.
pub fn encode_ws_frame(frame: &WsFrame, config: &WsCodecConfig) -> Result<Vec<u8>, WsError> {
    validate_frame_invariants(frame, config)?;

    let b0 = (u8::from(frame.fin) << 7)
        | (u8::from(frame.rsv1) << 6)
        | (u8::from(frame.rsv2) << 5)
        | (u8::from(frame.rsv3) << 4)
        | (frame.opcode as u8);

    let len = frame.payload.len();
    let mask_bit = if frame.masking_key.is_some() {
        0x80u8
    } else {
        0u8
    };

    let mut out = Vec::with_capacity(14 + len);
    out.push(b0);

    if len <= 125 {
        out.push(mask_bit | (len as u8));
    } else if len <= usize::from(u16::MAX) {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(len as u16).to_be_bytes());
    } else {
        let len_u64 = u64::try_from(len)
            .map_err(|_| WsError::new(ERR_WS_PAYLOAD_LIMIT, "payload length exceeds u64"))?;
        if (len_u64 >> 63) != 0 {
            return Err(WsError::new(
                ERR_WS_MSB_SET_LEN64,
                "64-bit WebSocket payload length MSB must be zero",
            ));
        }
        out.push(mask_bit | 127);
        out.extend_from_slice(&len_u64.to_be_bytes());
    }

    if let Some(key) = frame.masking_key {
        out.extend_from_slice(&key);
        let start = out.len();
        out.extend_from_slice(&frame.payload);
        if let Some(masked_slice) = out.get_mut(start..) {
            apply_mask(masked_slice, &key);
        }
    } else {
        out.extend_from_slice(&frame.payload);
    }

    Ok(out)
}

/// Decodes a single RFC 6455 frame from `bytes`, returning `(WsFrame, bytes_consumed)`.
pub fn decode_ws_frame(bytes: &[u8], config: &WsCodecConfig) -> Result<(WsFrame, usize), WsError> {
    let b0 = bytes
        .first()
        .copied()
        .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "empty WebSocket frame"))?;
    let b1 = bytes
        .get(1)
        .copied()
        .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "truncated WebSocket frame header"))?;

    let fin = (b0 & 0x80) != 0;
    let rsv1 = (b0 & 0x40) != 0;
    let rsv2 = (b0 & 0x20) != 0;
    let rsv3 = (b0 & 0x10) != 0;
    let opcode = WsOpcode::from_nibble(b0 & 0x0F)?;

    if !config.allow_rsv_bits && (rsv1 || rsv2 || rsv3) {
        return Err(WsError::new(
            ERR_WS_NONZERO_RSV,
            "non-zero RSV bits are forbidden when no extension is negotiated",
        ));
    }

    let masked = (b1 & 0x80) != 0;
    if let Some(expected_mask) = config.require_masked
        && masked != expected_mask
    {
        return Err(WsError::new(
            ERR_WS_MASK_POLICY,
            format!("masking policy violation: expected masked={expected_mask}, got {masked}"),
        ));
    }

    let mut pos = 2usize;
    let len_code = b1 & 0x7F;
    let payload_len = match len_code {
        0..=125 => usize::from(len_code),
        126 => {
            let ext: [u8; 2] = bytes
                .get(pos..pos + 2)
                .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "truncated 16-bit payload length"))?
                .try_into()
                .map_err(|_| WsError::new(ERR_WS_TRUNCATED, "truncated 16-bit payload length"))?;
            pos += 2;
            let val = u16::from_be_bytes(ext);
            if val < 126 {
                return Err(WsError::new(
                    ERR_WS_NON_CANONICAL_LEN,
                    format!("non-canonical 16-bit WebSocket length {val} < 126"),
                ));
            }
            usize::from(val)
        }
        127 => {
            let ext: [u8; 8] = bytes
                .get(pos..pos + 8)
                .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "truncated 64-bit payload length"))?
                .try_into()
                .map_err(|_| WsError::new(ERR_WS_TRUNCATED, "truncated 64-bit payload length"))?;
            pos += 8;
            let val = u64::from_be_bytes(ext);
            if (val >> 63) != 0 {
                return Err(WsError::new(
                    ERR_WS_MSB_SET_LEN64,
                    "64-bit WebSocket payload length has MSB set",
                ));
            }
            if val <= u64::from(u16::MAX) {
                return Err(WsError::new(
                    ERR_WS_NON_CANONICAL_LEN,
                    format!("non-canonical 64-bit WebSocket length {val} <= 65535"),
                ));
            }
            usize::try_from(val)
                .map_err(|_| WsError::new(ERR_WS_PAYLOAD_LIMIT, "64-bit length exceeds usize"))?
        }
        _ => {
            return Err(WsError::new(
                ERR_WS_NON_CANONICAL_LEN,
                "invalid 7-bit WebSocket payload length code",
            ));
        }
    };

    if opcode.is_control() {
        if !fin {
            return Err(WsError::new(
                ERR_WS_CONTROL_FRAGMENTED,
                "RFC 6455 control frames MUST NOT be fragmented",
            ));
        }
        if payload_len > WS_MAX_CONTROL_PAYLOAD {
            return Err(WsError::new(
                ERR_WS_CONTROL_TOO_LARGE,
                format!("control frame payload {payload_len} exceeds 125 bytes"),
            ));
        }
    }

    if payload_len > config.max_payload_bytes {
        return Err(WsError::new(
            ERR_WS_PAYLOAD_LIMIT,
            format!(
                "frame payload {payload_len} exceeds max_payload_bytes {}",
                config.max_payload_bytes
            ),
        ));
    }

    let masking_key = if masked {
        let key: [u8; 4] = bytes
            .get(pos..pos + 4)
            .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "truncated 4-byte masking key"))?
            .try_into()
            .map_err(|_| WsError::new(ERR_WS_TRUNCATED, "truncated 4-byte masking key"))?;
        pos += 4;
        Some(key)
    } else {
        None
    };

    let end = pos
        .checked_add(payload_len)
        .ok_or_else(|| WsError::new(ERR_WS_PAYLOAD_LIMIT, "payload end offset overflow"))?;
    let raw_payload = bytes
        .get(pos..end)
        .ok_or_else(|| WsError::new(ERR_WS_TRUNCATED, "truncated WebSocket frame payload"))?;

    let mut payload = raw_payload.to_vec();
    if let Some(key) = masking_key {
        apply_mask(&mut payload, &key);
    }

    if opcode == WsOpcode::Close {
        let _ = decode_close_payload(&payload)?;
    }

    Ok((
        WsFrame {
            fin,
            rsv1,
            rsv2,
            rsv3,
            opcode,
            masking_key,
            payload,
        },
        end,
    ))
}

#[inline]
fn apply_mask(data: &mut [u8], key: &[u8; 4]) {
    for (byte, &mask_byte) in data.iter_mut().zip(key.iter().cycle()) {
        *byte ^= mask_byte;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_7_16_and_64_bit_masked_and_unmasked_frames() {
        let cfg = WsCodecConfig {
            max_payload_bytes: 128 * 1024,
            allow_rsv_bits: false,
            require_masked: None,
        };
        for (len, key) in [
            (5usize, Some([0x37, 0xFA, 0x21, 0x3D])),
            (300usize, None),
            (70_000usize, Some([0xAA, 0xBB, 0xCC, 0xDD])),
        ] {
            let frame = WsFrame {
                fin: true,
                rsv1: false,
                rsv2: false,
                rsv3: false,
                opcode: WsOpcode::Binary,
                masking_key: key,
                payload: vec![0x42; len],
            };
            let wire = encode_ws_frame(&frame, &cfg).expect("encode ws");
            let (decoded, consumed) = decode_ws_frame(&wire, &cfg).expect("decode ws");
            assert_eq!(consumed, wire.len());
            assert_eq!(decoded, frame);
        }
    }

    #[test]
    fn validates_close_codes_control_bounds_and_non_canonical_lengths() {
        let close_payload = encode_close_payload(1000, "normal shutdown").expect("close 1000");
        assert_eq!(
            decode_close_payload(&close_payload),
            Ok(Some((1000, "normal shutdown".to_string())))
        );
        // 1005 and 1006 are pseudo-codes forbidden on the wire
        assert_eq!(
            encode_close_payload(1005, "").unwrap_err().code,
            ERR_WS_INVALID_CLOSE_CODE
        );
        assert_eq!(
            encode_close_payload(1006, "").unwrap_err().code,
            ERR_WS_INVALID_CLOSE_CODE
        );

        let cfg = WsCodecConfig::default();
        // Non-canonical 16-bit length encoding for payload len 5 (< 126)
        let non_canon = [0x82u8, 126, 0x00, 0x05, 1, 2, 3, 4, 5];
        assert_eq!(
            decode_ws_frame(&non_canon, &cfg).unwrap_err().code,
            ERR_WS_NON_CANONICAL_LEN
        );
        // Fragmented Ping rejected
        let frag_ping = [0x09u8, 0x00];
        assert_eq!(
            decode_ws_frame(&frag_ping, &cfg).unwrap_err().code,
            ERR_WS_CONTROL_FRAGMENTED
        );
        // Non-zero RSV rejected
        let bad_rsv = [0xC1u8, 0x00];
        assert_eq!(
            decode_ws_frame(&bad_rsv, &cfg).unwrap_err().code,
            ERR_WS_NONZERO_RSV
        );
    }
}
