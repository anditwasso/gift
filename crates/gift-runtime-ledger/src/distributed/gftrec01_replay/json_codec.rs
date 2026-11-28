//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Self-contained deterministic JSON codec for `GftRec01Trace` (zero external dependencies).

use super::trace::{decode_port_kind, encode_direction, encode_port_kind};
use super::types::{
    GftRec01Trace, PortDirection, PortFaultKind, PortOutcome, RecordedPortFrame, RedactionPolicy,
    ReplayError,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

impl GftRec01Trace {
    /// Serializes the trace to canonical deterministic JSON (fixed field order,
    /// `BTreeMap`/`BTreeSet` lexicographical ordering, RFC 8259 escaping).
    pub fn to_deterministic_json(&self) -> String {
        let value = trace_to_json_value(self);
        let mut out = String::new();
        write_json_value(&mut out, &value);
        out
    }

    /// Deserializes a `GftRec01Trace` from deterministic JSON without yet running
    /// `verify_chain_integrity()`.
    pub fn from_deterministic_json(input: &str) -> Result<Self, ReplayError> {
        let mut parser = JsonParser::new(input);
        let value = parser.parse_value()?;
        parser.skip_whitespace();
        if !parser.is_eof() {
            return Err(ReplayError::JsonParseError {
                offset: parser.pos,
                message: "unexpected trailing characters after JSON value".to_string(),
            });
        }
        trace_from_json_value(&value)
    }

    /// Deserializes a `GftRec01Trace` from deterministic JSON and immediately
    /// verifies full hash-chain integrity.
    pub fn from_deterministic_json_verified(input: &str) -> Result<Self, ReplayError> {
        let trace = Self::from_deterministic_json(input)?;
        trace.verify_chain_integrity()?;
        Ok(trace)
    }
}

// ============================================================================
// 6. Self-Contained Deterministic JSON Codec (Zero External Dependencies)
// ============================================================================

#[derive(Debug, Clone, PartialEq, Eq)]
enum JsonValue {
    Null,
    Bool(bool),
    U64(u64),
    Str(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

fn write_json_string(out: &mut String, s: &str) {
    out.push('\u{22}');
    for ch in s.chars() {
        match ch {
            '\u{22}' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32;
                let _ = fmt::write(out, format_args!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out.push('\u{22}');
}

fn write_json_value(out: &mut String, value: &JsonValue) {
    match value {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::U64(n) => {
            let _ = fmt::write(out, format_args!("{n}"));
        }
        JsonValue::Str(s) => write_json_string(out, s),
        JsonValue::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_value(out, item);
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            out.push('{');
            for (idx, (k, v)) in map.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_json_string(out, k);
                out.push(':');
                write_json_value(out, v);
            }
            out.push('}');
        }
    }
}

fn outcome_to_json_value(outcome: &PortOutcome) -> JsonValue {
    match outcome {
        PortOutcome::Ok => JsonValue::Str("Ok".to_string()),
        PortOutcome::Err { code, message } => {
            let mut inner = BTreeMap::new();
            inner.insert("code".to_string(), JsonValue::Str(code.clone()));
            inner.insert("message".to_string(), JsonValue::Str(message.clone()));
            let mut outer = BTreeMap::new();
            outer.insert("Err".to_string(), JsonValue::Object(inner));
            JsonValue::Object(outer)
        }
        PortOutcome::Fault(fault) => {
            let fault_val = match fault {
                PortFaultKind::Timeout => JsonValue::Str("Timeout".to_string()),
                PortFaultKind::Disconnect => JsonValue::Str("Disconnect".to_string()),
                PortFaultKind::OutOfOrder {
                    expected_seq,
                    observed_seq,
                } => {
                    let mut inner = BTreeMap::new();
                    inner.insert("expected_seq".to_string(), JsonValue::U64(*expected_seq));
                    inner.insert("observed_seq".to_string(), JsonValue::U64(*observed_seq));
                    let mut wrapper = BTreeMap::new();
                    wrapper.insert("OutOfOrder".to_string(), JsonValue::Object(inner));
                    JsonValue::Object(wrapper)
                }
                PortFaultKind::HostPanic => JsonValue::Str("HostPanic".to_string()),
                PortFaultKind::CorruptPayload => JsonValue::Str("CorruptPayload".to_string()),
            };
            let mut outer = BTreeMap::new();
            outer.insert("Fault".to_string(), fault_val);
            JsonValue::Object(outer)
        }
    }
}

fn trace_to_json_value(trace: &GftRec01Trace) -> JsonValue {
    let mut policy_obj = BTreeMap::new();
    policy_obj.insert(
        "redact_inline_credentials".to_string(),
        JsonValue::Bool(trace.redaction_policy.redact_inline_credentials),
    );
    policy_obj.insert(
        "replacement".to_string(),
        JsonValue::Str(trace.redaction_policy.replacement.clone()),
    );
    policy_obj.insert(
        "sensitive_keys".to_string(),
        JsonValue::Array(
            trace
                .redaction_policy
                .sensitive_keys
                .iter()
                .cloned()
                .map(JsonValue::Str)
                .collect(),
        ),
    );

    let mut frames_arr = Vec::with_capacity(trace.frames.len());
    for frame in &trace.frames {
        let mut payload_obj = BTreeMap::new();
        for (k, v) in &frame.payload {
            payload_obj.insert(k.clone(), JsonValue::Str(v.clone()));
        }

        let mut frame_obj = BTreeMap::new();
        frame_obj.insert(
            "correlation_id".to_string(),
            JsonValue::Str(frame.correlation_id.clone()),
        );
        frame_obj.insert(
            "direction".to_string(),
            JsonValue::Str(encode_direction(frame.direction).to_string()),
        );
        frame_obj.insert("frame_fnv1a".to_string(), JsonValue::U64(frame.frame_fnv1a));
        frame_obj.insert(
            "frame_sha256".to_string(),
            JsonValue::Str(frame.frame_sha256.clone()),
        );
        frame_obj.insert(
            "logical_clock".to_string(),
            JsonValue::U64(frame.logical_clock),
        );
        frame_obj.insert("node".to_string(), JsonValue::U64(u64::from(frame.node)));
        frame_obj.insert("prio".to_string(), JsonValue::U64(u64::from(frame.prio)));
        frame_obj.insert(
            "operation".to_string(),
            JsonValue::Str(frame.operation.clone()),
        );
        frame_obj.insert("outcome".to_string(), outcome_to_json_value(&frame.outcome));
        frame_obj.insert("payload".to_string(), JsonValue::Object(payload_obj));
        frame_obj.insert(
            "port".to_string(),
            JsonValue::Str(encode_port_kind(frame.port).to_string()),
        );
        frame_obj.insert(
            "prev_chain_sha256".to_string(),
            JsonValue::Str(frame.prev_chain_sha256.clone()),
        );
        frame_obj.insert(
            "redacted_field_count".to_string(),
            JsonValue::U64(frame.redacted_field_count),
        );
        frame_obj.insert("seq".to_string(), JsonValue::U64(frame.seq));
        frames_arr.push(JsonValue::Object(frame_obj));
    }

    let mut root = BTreeMap::new();
    root.insert("chain_fnv1a".to_string(), JsonValue::U64(trace.chain_fnv1a));
    root.insert(
        "chain_sha256".to_string(),
        JsonValue::Str(trace.chain_sha256.clone()),
    );
    root.insert("frames".to_string(), JsonValue::Array(frames_arr));
    root.insert("magic".to_string(), JsonValue::Str(trace.magic.clone()));
    root.insert(
        "redaction_policy".to_string(),
        JsonValue::Object(policy_obj),
    );
    root.insert("seed".to_string(), JsonValue::U64(trace.seed));
    root.insert(
        "version".to_string(),
        JsonValue::U64(u64::from(trace.version)),
    );
    JsonValue::Object(root)
}

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn is_eof(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_whitespace(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\n' | b'\r' | b'\t') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn err(&self, message: impl Into<String>) -> ReplayError {
        ReplayError::JsonParseError {
            offset: self.pos,
            message: message.into(),
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, ReplayError> {
        self.skip_whitespace();
        let Some(b) = self.peek() else {
            return Err(self.err("unexpected end of JSON input"));
        };
        match b {
            b'\x22' => self.parse_string().map(JsonValue::Str),
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b't' => self.expect_literal(b"true", JsonValue::Bool(true)),
            b'f' => self.expect_literal(b"false", JsonValue::Bool(false)),
            b'n' => self.expect_literal(b"null", JsonValue::Null),
            b'0'..=b'9' => self.parse_u64().map(JsonValue::U64),
            other => Err(self.err(format!("unexpected byte 0x{other:02x}"))),
        }
    }

    fn expect_literal(&mut self, lit: &[u8], val: JsonValue) -> Result<JsonValue, ReplayError> {
        if self
            .bytes
            .get(self.pos..)
            .is_some_and(|rest| rest.starts_with(lit))
        {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(self.err("invalid JSON literal"))
        }
    }

    fn parse_u64(&mut self) -> Result<u64, ReplayError> {
        let start = self.pos;
        let mut acc: u64 = 0;
        let mut saw_digit = false;
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                saw_digit = true;
                let digit = u64::from(b - b'0');
                acc = acc
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(digit))
                    .ok_or_else(|| self.err("u64 integer overflow"))?;
                self.pos += 1;
            } else {
                break;
            }
        }
        if !saw_digit {
            return Err(ReplayError::JsonParseError {
                offset: start,
                message: "expected unsigned integer".to_string(),
            });
        }
        Ok(acc)
    }

    fn parse_hex4(&mut self) -> Result<u16, ReplayError> {
        let mut value: u16 = 0;
        for _ in 0..4 {
            let Some(b) = self.peek() else {
                return Err(self.err("incomplete \\uXXXX escape"));
            };
            let nibble = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => return Err(self.err("invalid hex digit in \\uXXXX escape")),
            };
            value = (value << 4) | nibble;
            self.pos += 1;
        }
        Ok(value)
    }

    fn parse_string(&mut self) -> Result<String, ReplayError> {
        if self.peek() != Some(b'\x22') {
            return Err(self.err("expected '\"'"));
        }
        self.pos += 1;
        let mut out = String::new();

        while let Some(b) = self.peek() {
            match b {
                b'\x22' => {
                    self.pos += 1;
                    return Ok(out);
                }
                b'\\' => {
                    self.pos += 1;
                    let Some(esc) = self.peek() else {
                        return Err(self.err("unterminated escape sequence"));
                    };
                    self.pos += 1;
                    match esc {
                        b'\x22' => out.push('\u{22}'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{08}'),
                        b'f' => out.push('\u{0C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            let ch = char::from_u32(u32::from(code))
                                .ok_or_else(|| self.err("invalid unicode scalar in \\uXXXX"))?;
                            out.push(ch);
                        }
                        _ => return Err(self.err("unsupported string escape")),
                    }
                }
                _ => {
                    let slice = self
                        .bytes
                        .get(self.pos..)
                        .ok_or_else(|| self.err("unexpected end of JSON string"))?;
                    let rest = std::str::from_utf8(slice)
                        .map_err(|_| self.err("invalid UTF-8 in JSON string"))?;
                    let Some(ch) = rest.chars().next() else {
                        return Err(self.err("unexpected end of JSON string"));
                    };
                    out.push(ch);
                    self.pos += ch.len_utf8();
                }
            }
        }

        Err(self.err("unterminated JSON string"))
    }

    fn parse_array(&mut self) -> Result<JsonValue, ReplayError> {
        self.pos += 1; // skip '['
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let item = self.parse_value()?;
            items.push(item);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b']') => {
                    self.pos += 1;
                    return Ok(JsonValue::Array(items));
                }
                _ => return Err(self.err("expected ',' or ']' in JSON array")),
            }
        }
    }

    fn parse_object(&mut self) -> Result<JsonValue, ReplayError> {
        self.pos += 1; // skip '{'
        let mut map = BTreeMap::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_whitespace();
            let key = self.parse_string()?;
            self.skip_whitespace();
            if self.peek() != Some(b':') {
                return Err(self.err("expected ':' after object key"));
            }
            self.pos += 1;
            let value = self.parse_value()?;
            map.insert(key, value);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(JsonValue::Object(map));
                }
                _ => return Err(self.err("expected ',' or '}' in JSON object")),
            }
        }
    }
}

fn json_err(message: impl Into<String>) -> ReplayError {
    ReplayError::JsonParseError {
        offset: 0,
        message: message.into(),
    }
}

fn expect_obj<'a>(
    val: &'a JsonValue,
    ctx: &str,
) -> Result<&'a BTreeMap<String, JsonValue>, ReplayError> {
    match val {
        JsonValue::Object(map) => Ok(map),
        _ => Err(json_err(format!("expected JSON object for {ctx}"))),
    }
}

fn expect_str<'a>(val: &'a JsonValue, ctx: &str) -> Result<&'a str, ReplayError> {
    match val {
        JsonValue::Str(s) => Ok(s.as_str()),
        _ => Err(json_err(format!("expected JSON string for {ctx}"))),
    }
}

fn expect_u64(val: &JsonValue, ctx: &str) -> Result<u64, ReplayError> {
    match val {
        JsonValue::U64(n) => Ok(*n),
        _ => Err(json_err(format!("expected JSON u64 for {ctx}"))),
    }
}

fn expect_bool(val: &JsonValue, ctx: &str) -> Result<bool, ReplayError> {
    match val {
        JsonValue::Bool(b) => Ok(*b),
        _ => Err(json_err(format!("expected JSON bool for {ctx}"))),
    }
}

fn expect_arr<'a>(val: &'a JsonValue, ctx: &str) -> Result<&'a [JsonValue], ReplayError> {
    match val {
        JsonValue::Array(arr) => Ok(arr.as_slice()),
        _ => Err(json_err(format!("expected JSON array for {ctx}"))),
    }
}

fn get_field<'a>(
    obj: &'a BTreeMap<String, JsonValue>,
    key: &str,
) -> Result<&'a JsonValue, ReplayError> {
    obj.get(key)
        .ok_or_else(|| json_err(format!("missing required JSON field '{key}'")))
}

fn outcome_from_json_value(val: &JsonValue) -> Result<PortOutcome, ReplayError> {
    match val {
        JsonValue::Str(s) if s == "Ok" => Ok(PortOutcome::Ok),
        JsonValue::Object(map) => {
            if let Some(err_val) = map.get("Err") {
                let err_obj = expect_obj(err_val, "outcome.Err")?;
                let code = expect_str(get_field(err_obj, "code")?, "outcome.Err.code")?.to_string();
                let message =
                    expect_str(get_field(err_obj, "message")?, "outcome.Err.message")?.to_string();
                Ok(PortOutcome::Err { code, message })
            } else if let Some(fault_val) = map.get("Fault") {
                let fault = match fault_val {
                    JsonValue::Str(s) => match s.as_str() {
                        "Timeout" => PortFaultKind::Timeout,
                        "Disconnect" => PortFaultKind::Disconnect,
                        "HostPanic" => PortFaultKind::HostPanic,
                        "CorruptPayload" => PortFaultKind::CorruptPayload,
                        other => {
                            return Err(json_err(format!("unknown fault kind '{other}'")));
                        }
                    },
                    JsonValue::Object(fmap) => {
                        let ooo_val = fmap
                            .get("OutOfOrder")
                            .ok_or_else(|| json_err("expected OutOfOrder fault object"))?;
                        let ooo_obj = expect_obj(ooo_val, "Fault.OutOfOrder")?;
                        let expected_seq = expect_u64(
                            get_field(ooo_obj, "expected_seq")?,
                            "Fault.OutOfOrder.expected_seq",
                        )?;
                        let observed_seq = expect_u64(
                            get_field(ooo_obj, "observed_seq")?,
                            "Fault.OutOfOrder.observed_seq",
                        )?;
                        PortFaultKind::OutOfOrder {
                            expected_seq,
                            observed_seq,
                        }
                    }
                    _ => return Err(json_err("invalid Fault variant encoding")),
                };
                Ok(PortOutcome::Fault(fault))
            } else {
                Err(json_err("unknown PortOutcome object variant"))
            }
        }
        _ => Err(json_err("invalid PortOutcome JSON encoding")),
    }
}

fn trace_from_json_value(val: &JsonValue) -> Result<GftRec01Trace, ReplayError> {
    let root = expect_obj(val, "GftRec01Trace")?;
    let magic = expect_str(get_field(root, "magic")?, "magic")?.to_string();
    let version_u64 = expect_u64(get_field(root, "version")?, "version")?;
    let version = u32::try_from(version_u64).map_err(|_| json_err("version exceeds u32"))?;
    let seed = expect_u64(get_field(root, "seed")?, "seed")?;
    let chain_sha256 = expect_str(get_field(root, "chain_sha256")?, "chain_sha256")?.to_string();
    let chain_fnv1a = expect_u64(get_field(root, "chain_fnv1a")?, "chain_fnv1a")?;

    let policy_obj = expect_obj(get_field(root, "redaction_policy")?, "redaction_policy")?;
    let replacement = expect_str(
        get_field(policy_obj, "replacement")?,
        "redaction_policy.replacement",
    )?
    .to_string();
    let redact_inline_credentials = expect_bool(
        get_field(policy_obj, "redact_inline_credentials")?,
        "redaction_policy.redact_inline_credentials",
    )?;
    let keys_arr = expect_arr(
        get_field(policy_obj, "sensitive_keys")?,
        "redaction_policy.sensitive_keys",
    )?;
    let mut sensitive_keys = BTreeSet::new();
    for item in keys_arr {
        sensitive_keys.insert(expect_str(item, "sensitive_keys[]")?.to_string());
    }

    let frames_arr = expect_arr(get_field(root, "frames")?, "frames")?;
    let mut frames = Vec::with_capacity(frames_arr.len());
    for item in frames_arr {
        let fobj = expect_obj(item, "frames[]")?;
        let seq = expect_u64(get_field(fobj, "seq")?, "frame.seq")?;
        let logical_clock = expect_u64(get_field(fobj, "logical_clock")?, "frame.logical_clock")?;
        let prio = match fobj.get("prio") {
            Some(v) => u8::try_from(expect_u64(v, "frame.prio")?)
                .map_err(|_| json_err("frame.prio exceeds u8"))?,
            None => 0,
        };
        let node = match fobj.get("node") {
            Some(v) => u16::try_from(expect_u64(v, "frame.node")?)
                .map_err(|_| json_err("frame.node exceeds u16"))?,
            None => 0,
        };
        let port_str = expect_str(get_field(fobj, "port")?, "frame.port")?;
        let port = decode_port_kind(port_str)
            .ok_or_else(|| json_err(format!("unknown HostPortKind '{port_str}'")))?;
        let operation = expect_str(get_field(fobj, "operation")?, "frame.operation")?.to_string();
        let dir_str = expect_str(get_field(fobj, "direction")?, "frame.direction")?;
        let direction = match dir_str {
            "Inbound" => PortDirection::Inbound,
            "Outbound" => PortDirection::Outbound,
            other => return Err(json_err(format!("unknown PortDirection '{other}'"))),
        };
        let correlation_id =
            expect_str(get_field(fobj, "correlation_id")?, "frame.correlation_id")?.to_string();

        let payload_obj = expect_obj(get_field(fobj, "payload")?, "frame.payload")?;
        let mut payload = BTreeMap::new();
        for (k, v) in payload_obj {
            payload.insert(k.clone(), expect_str(v, "frame.payload[]")?.to_string());
        }

        let outcome = outcome_from_json_value(get_field(fobj, "outcome")?)?;
        let redacted_field_count = expect_u64(
            get_field(fobj, "redacted_field_count")?,
            "frame.redacted_field_count",
        )?;
        let prev_chain_sha256 = expect_str(
            get_field(fobj, "prev_chain_sha256")?,
            "frame.prev_chain_sha256",
        )?
        .to_string();
        let frame_sha256 =
            expect_str(get_field(fobj, "frame_sha256")?, "frame.frame_sha256")?.to_string();
        let frame_fnv1a = expect_u64(get_field(fobj, "frame_fnv1a")?, "frame.frame_fnv1a")?;

        frames.push(RecordedPortFrame {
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
        });
    }

    Ok(GftRec01Trace {
        magic,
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
