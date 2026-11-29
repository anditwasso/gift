// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use gift_codec::wire_types::{
    ALL_DOMAIN_TAGS, ALL_WIRE_MAGICS, CANONICAL_DOMAIN_REGISTRY, CanonicalHashAlgorithm,
    DOMAIN_TAG_01, DOMAIN_TAG_02, DOMAIN_TAG_03, DOMAIN_TAG_04, DOMAIN_TAG_05, DOMAIN_TAG_06,
    DOMAIN_TAG_07, DOMAIN_TAG_08, DOMAIN_TAG_09, DOMAIN_TAG_10, DOMAIN_TAG_11, DOMAIN_TAG_12,
    DOMAIN_TAG_13, DOMAIN_TAG_14, DOMAIN_TAG_15, DOMAIN_TAG_16, DOMAIN_TAG_17, DOMAIN_TAG_18,
    DOMAIN_TAG_19, DOMAIN_TAG_20, DOMAIN_TAG_21, DOMAIN_TAG_22, MAGIC_GFC1, MAGIC_GFCAS2,
    MAGIC_GFCBOR1, MAGIC_GFCP, MAGIC_GFI1, MAGIC_GFTAGL01, MAGIC_GFTREC01, MAGIC_GFTSPAN1,
    MAGIC_GFVM1, WireFormatKind, is_valid_domain_tag,
};
use gift_codec::{
    CodecError, CodecLimits, GFCBOR1_MAGIC, TAG_BOOL, TAG_INT, TAG_MAP, WireSchema, WireVal,
    decode_gfcbor1, encode_gfcbor1, validate_evolution,
};

fn sample_values() -> Vec<WireVal> {
    let mut inner_map = BTreeMap::new();
    inner_map.insert(1, WireVal::Bool(true));
    inner_map.insert(2, WireVal::Int(i128::MIN));
    inner_map.insert(7, WireVal::Bytes(vec![0xde, 0xad, 0xbe, 0xef]));

    let mut outer_map = BTreeMap::new();
    outer_map.insert(
        10,
        WireVal::Seq(vec![WireVal::Int(0), WireVal::Int(i128::MAX)]),
    );
    outer_map.insert(20, WireVal::Map(inner_map));
    outer_map.insert(3, WireVal::Bytes(Vec::new()));

    vec![
        WireVal::Bool(false),
        WireVal::Bool(true),
        WireVal::Int(0),
        WireVal::Int(-1),
        WireVal::Int(42),
        WireVal::Int(i128::MIN),
        WireVal::Int(i128::MAX),
        WireVal::Bytes(Vec::new()),
        WireVal::Bytes(b"gift-gfcbor1".to_vec()),
        WireVal::Seq(Vec::new()),
        WireVal::Seq(vec![
            WireVal::Bool(true),
            WireVal::Int(-999_999_999_999),
            WireVal::Bytes(vec![0, 1, 2, 255]),
        ]),
        WireVal::Map(BTreeMap::new()),
        WireVal::Map(outer_map),
    ]
}

#[test]
fn gate28_round_trip_and_canonical_injectivity() {
    let limits = CodecLimits::default();
    let values = sample_values();

    let mut encoded_samples = Vec::with_capacity(values.len());
    for v in &values {
        let bytes = encode_gfcbor1(v, &limits).expect("canonical encode must succeed");
        let decoded = decode_gfcbor1(&bytes, &limits).expect("canonical decode must succeed");
        assert_eq!(&decoded, v, "round-trip decode(encode(v)) must equal v");

        // Re-encoding decoded value must yield bit-identical bytes.
        let reencoded = encode_gfcbor1(&decoded, &limits).expect("re-encode must succeed");
        assert_eq!(bytes, reencoded, "encoding must be deterministic");

        encoded_samples.push((v, bytes));
    }

    // Canonical injectivity: encode(v1) == encode(v2) => v1 == v2.
    for (i, (v1, b1)) in encoded_samples.iter().enumerate() {
        for (j, (v2, b2)) in encoded_samples.iter().enumerate() {
            if b1 == b2 {
                assert_eq!(
                    v1, v2,
                    "equal encodings at ({i}, {j}) must imply equal values"
                );
            }
            if v1 != v2 {
                assert_ne!(
                    b1, b2,
                    "distinct values at ({i}, {j}) must produce distinct encodings"
                );
            }
        }
    }
}

#[test]
fn gate28_rejects_trailing_garbage_and_non_canonical_map_keys() {
    let limits = CodecLimits::default();

    // Trailing garbage rejection.
    let mut bytes = encode_gfcbor1(&WireVal::Bool(true), &limits).expect("encode bool");
    bytes.push(0x00);
    assert_eq!(
        decode_gfcbor1(&bytes, &limits),
        Err(CodecError::TrailingBytes { remaining: 1 })
    );

    // Non-monotonic map keys (tag 5 followed by tag 2).
    let mut non_monotonic = Vec::new();
    non_monotonic.extend_from_slice(GFCBOR1_MAGIC);
    non_monotonic.push(TAG_MAP);
    non_monotonic.extend_from_slice(&2u32.to_be_bytes());
    non_monotonic.extend_from_slice(&5u32.to_be_bytes());
    non_monotonic.push(TAG_BOOL);
    non_monotonic.push(0x01);
    non_monotonic.extend_from_slice(&2u32.to_be_bytes());
    non_monotonic.push(TAG_BOOL);
    non_monotonic.push(0x00);
    assert_eq!(
        decode_gfcbor1(&non_monotonic, &limits),
        Err(CodecError::NonCanonicalMapKeyOrder { prev: 5, next: 2 })
    );

    // Duplicate map keys (tag 7 followed by tag 7).
    let mut duplicate_key = Vec::new();
    duplicate_key.extend_from_slice(GFCBOR1_MAGIC);
    duplicate_key.push(TAG_MAP);
    duplicate_key.extend_from_slice(&2u32.to_be_bytes());
    duplicate_key.extend_from_slice(&7u32.to_be_bytes());
    duplicate_key.push(TAG_INT);
    duplicate_key.extend_from_slice(&1i128.to_be_bytes());
    duplicate_key.extend_from_slice(&7u32.to_be_bytes());
    duplicate_key.push(TAG_INT);
    duplicate_key.extend_from_slice(&2i128.to_be_bytes());
    assert_eq!(
        decode_gfcbor1(&duplicate_key, &limits),
        Err(CodecError::DuplicateMapKey { tag: 7 })
    );
}

#[test]
fn gate28_dos_rejection_max_depth_and_max_bytes() {
    let limits = CodecLimits {
        max_depth: 4,
        max_bytes: 64,
    };

    // Build a sequence nested 5 levels deep (leaf sits at depth 5 > max_depth 4).
    let mut deep = WireVal::Bool(true);
    for _ in 0..5 {
        deep = WireVal::Seq(vec![deep]);
    }
    assert_eq!(
        encode_gfcbor1(&deep, &limits),
        Err(CodecError::MaxDepthExceeded {
            depth: 5,
            max_depth: 4,
        })
    );

    // Encode with permissive depth, then verify decoder rejects it under tight limits.
    let permissive = CodecLimits {
        max_depth: 16,
        max_bytes: 1024,
    };
    let deep_bytes = encode_gfcbor1(&deep, &permissive).expect("permissive encode succeeds");
    assert_eq!(
        decode_gfcbor1(&deep_bytes, &limits),
        Err(CodecError::MaxDepthExceeded {
            depth: 5,
            max_depth: 4,
        })
    );

    // Byte length DoS rejection on both encode and decode.
    let oversized = WireVal::Bytes(vec![0xAB; 64]);
    let enc_err = encode_gfcbor1(&oversized, &limits).expect_err("oversized encode must fail");
    assert!(
        matches!(enc_err, CodecError::MaxBytesExceeded { max_bytes: 64, .. }),
        "expected MaxBytesExceeded, got {enc_err:?}"
    );

    let oversized_bytes = encode_gfcbor1(&oversized, &permissive).expect("permissive encode");
    assert_eq!(
        decode_gfcbor1(&oversized_bytes, &limits),
        Err(CodecError::MaxBytesExceeded {
            actual: oversized_bytes.len(),
            max_bytes: 64,
        })
    );
}

#[test]
fn gate28_permanent_tombstone_non_reuse() {
    let v1 = WireSchema::new(BTreeSet::from([1, 2, 3]), BTreeSet::new());
    let v2 = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::from([2]));

    // Valid evolution: retire tag 2 into tombstones and add fresh tag 4.
    assert_eq!(validate_evolution(&v1, &v2), Ok(()));

    // Reject reusing tombstoned tag 2 in v3 (even if kept in tombstones or removed from tombstones).
    let v3_reuse_active_only = WireSchema::new(BTreeSet::from([1, 2, 3, 4]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v2, &v3_reuse_active_only),
        Err(CodecError::TombstoneReused { tag: 2 })
    );

    let v3_reuse_overlap = WireSchema::new(BTreeSet::from([1, 2, 3, 4]), BTreeSet::from([2]));
    assert_eq!(
        validate_evolution(&v2, &v3_reuse_overlap),
        Err(CodecError::TombstoneReused { tag: 2 })
    );

    // Reject dropping a tombstone without reusing it (non-monotonic tombstones).
    let v3_dropped_tombstone = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v2, &v3_dropped_tombstone),
        Err(CodecError::TombstoneDropped { tag: 2 })
    );

    // Reject retiring an active tag without adding it to tombstones.
    let v2_unrecorded_retire = WireSchema::new(BTreeSet::from([1, 3]), BTreeSet::new());
    assert_eq!(
        validate_evolution(&v1, &v2_unrecorded_retire),
        Err(CodecError::RetiredTagNotTombstoned { tag: 2 })
    );

    // Reject an internally overlapping new schema (`active_tags ∩ tombstones != ∅`).
    let v2_self_overlap = WireSchema::new(BTreeSet::from([1, 3, 4]), BTreeSet::from([2, 4]));
    assert_eq!(
        validate_evolution(&v2, &v2_self_overlap),
        Err(CodecError::InvalidSchemaOverlap { tag: 4 })
    );
}

#[test]
fn property_500_canonical_roundtrip_and_corrupt_bytes_zero_panic() {
    let limits = CodecLimits::default();
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    let next_u64 = |s: &mut u64| -> u64 {
        let mut x = *s;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        *s = x;
        x
    };
    for case in 0..500u64 {
        let k1 = (next_u64(&mut state) % 1000) as u32;
        let k2 = k1.wrapping_add(1 + (next_u64(&mut state) % 100) as u32);
        let v1 = i128::from((next_u64(&mut state) as i64) / 4);
        let mut m_ab = BTreeMap::new();
        m_ab.insert(k1, WireVal::Int(v1));
        m_ab.insert(k2, WireVal::Bool((case & 1) == 0));
        let mut m_ba = BTreeMap::new();
        m_ba.insert(k2, WireVal::Bool((case & 1) == 0));
        m_ba.insert(k1, WireVal::Int(v1));

        let b_ab = encode_gfcbor1(&WireVal::Map(m_ab.clone()), &limits).expect("encode ab");
        let b_ba = encode_gfcbor1(&WireVal::Map(m_ba), &limits).expect("encode ba");
        assert_eq!(
            b_ab, b_ba,
            "canonical bytes must be order-independent on case {case}"
        );
        let decoded = decode_gfcbor1(&b_ab, &limits).expect("decode canonical");
        assert_eq!(decoded, WireVal::Map(m_ab));

        // Corrupt arbitrary byte slice and ensure decode never panics.
        let mut corrupt = b_ab;
        let idx = (next_u64(&mut state) as usize) % corrupt.len();
        corrupt[idx] ^= 0xFF;
        let _ = decode_gfcbor1(&corrupt, &limits);
    }
}

// ============================================================================
// Pure-std deterministic JSON parser for `docs/spec/ref/wire_formats.schema.json`
// ============================================================================

#[derive(Debug)]
enum JsonVal {
    Null,
    Bool(bool),
    Number(i64),
    Str(String),
    Array(Vec<JsonVal>),
    Object(BTreeMap<String, JsonVal>),
}

impl JsonVal {
    fn as_object(&self) -> &BTreeMap<String, JsonVal> {
        match self {
            Self::Object(map) => map,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[JsonVal] {
        match self {
            Self::Array(items) => items,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_str(&self) -> &str {
        match self {
            Self::Str(s) => s.as_str(),
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_u64(&self) -> u64 {
        match self {
            Self::Number(n) => u64::try_from(*n).expect("expected non-negative JSON integer"),
            other => panic!("expected JSON integer, got {other:?}"),
        }
    }

    fn as_bool(&self) -> bool {
        match self {
            Self::Bool(b) => *b,
            other => panic!("expected JSON boolean, got {other:?}"),
        }
    }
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

    fn skip_ws(&mut self) {
        while let Some(&b) = self.bytes.get(self.pos) {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next_byte(&mut self) -> Result<u8, String> {
        let b = self
            .bytes
            .get(self.pos)
            .copied()
            .ok_or_else(|| format!("unexpected EOF at byte {}", self.pos))?;
        self.pos += 1;
        Ok(b)
    }

    fn expect_bytes(&mut self, expected: &[u8]) -> Result<(), String> {
        for &want in expected {
            let got = self.next_byte()?;
            if got != want {
                return Err(format!(
                    "expected byte 0x{want:02x}, got 0x{got:02x} at byte {}",
                    self.pos - 1
                ));
            }
        }
        Ok(())
    }

    fn parse_root(&mut self) -> Result<JsonVal, String> {
        let val = self.parse_value()?;
        self.skip_ws();
        if self.pos != self.bytes.len() {
            return Err(format!("trailing JSON content at byte {}", self.pos));
        }
        Ok(val)
    }

    fn parse_value(&mut self) -> Result<JsonVal, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(JsonVal::Str),
            Some(b't') => {
                self.expect_bytes(b"true")?;
                Ok(JsonVal::Bool(true))
            }
            Some(b'f') => {
                self.expect_bytes(b"false")?;
                Ok(JsonVal::Bool(false))
            }
            Some(b'n') => {
                self.expect_bytes(b"null")?;
                Ok(JsonVal::Null)
            }
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            Some(other) => Err(format!(
                "unexpected byte 0x{other:02x} at byte {}",
                self.pos
            )),
            None => Err(format!("unexpected EOF at byte {}", self.pos)),
        }
    }

    fn parse_object(&mut self) -> Result<JsonVal, String> {
        self.expect_bytes(b"{")?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonVal::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            self.expect_bytes(b":")?;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.next_byte()? {
                b',' => continue,
                b'}' => return Ok(JsonVal::Object(map)),
                other => {
                    return Err(format!(
                        "expected ',' or '}}' in JSON object, got 0x{other:02x} at byte {}",
                        self.pos - 1
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonVal, String> {
        self.expect_bytes(b"[")?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonVal::Array(items));
        }
        loop {
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.next_byte()? {
                b',' => continue,
                b']' => return Ok(JsonVal::Array(items)),
                other => {
                    return Err(format!(
                        "expected ',' or ']' in JSON array, got 0x{other:02x} at byte {}",
                        self.pos - 1
                    ));
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect_bytes(b"\"")?;
        let mut out = String::new();
        loop {
            let b = self.next_byte()?;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self.next_byte()?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code: u32 = 0;
                            for _ in 0..4 {
                                let h = self.next_byte()?;
                                let digit = match h {
                                    b'0'..=b'9' => u32::from(h - b'0'),
                                    b'a'..=b'f' => u32::from(h - b'a' + 10),
                                    b'A'..=b'F' => u32::from(h - b'A' + 10),
                                    _ => {
                                        return Err(format!(
                                            "invalid hex digit 0x{h:02x} in \\u escape at byte {}",
                                            self.pos - 1
                                        ));
                                    }
                                };
                                code = (code << 4) | digit;
                            }
                            let ch = char::from_u32(code).ok_or_else(|| {
                                format!("invalid unicode scalar U+{code:04X} at byte {}", self.pos)
                            })?;
                            out.push(ch);
                        }
                        other => {
                            return Err(format!(
                                "invalid JSON escape \\x{other:02x} at byte {}",
                                self.pos - 1
                            ));
                        }
                    }
                }
                byte if byte < 0x20 => {
                    return Err(format!(
                        "unescaped control byte 0x{byte:02x} in JSON string at byte {}",
                        self.pos - 1
                    ));
                }
                byte if byte.is_ascii() => out.push(char::from(byte)),
                _ => {
                    let start = self.pos - 1;
                    let rest = std::str::from_utf8(&self.bytes[start..]).map_err(|e| {
                        format!("invalid UTF-8 in JSON string at byte {start}: {e}")
                    })?;
                    let ch = rest
                        .chars()
                        .next()
                        .ok_or_else(|| format!("unexpected EOF in UTF-8 char at byte {start}"))?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
    }

    fn parse_number(&mut self) -> Result<JsonVal, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while let Some(b) = self.peek() {
            if b.is_ascii_digit() {
                self.pos += 1;
            } else {
                break;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("invalid UTF-8 in JSON number: {e}"))?;
        let n = raw
            .parse::<i64>()
            .map_err(|e| format!("invalid JSON integer '{raw}' at byte {start}: {e}"))?;
        Ok(JsonVal::Number(n))
    }
}

/// Decodes a wire literal from `wire_formats.schema.json` (where `\0` denotes the
/// NUL byte `0x00`) into its exact canonical wire byte sequence.
fn decode_schema_wire_bytes(encoded: &str) -> Vec<u8> {
    let raw = encoded.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut idx = 0;
    while idx < raw.len() {
        if raw[idx] == b'\\' {
            assert!(
                idx + 1 < raw.len() && raw[idx + 1] == b'0',
                "unexpected escape sequence in wire_formats.schema.json literal: {encoded:?}"
            );
            out.push(0x00);
            idx += 2;
        } else {
            out.push(raw[idx]);
            idx += 1;
        }
    }
    out
}

#[test]
fn wire_types_matches_wire_formats_schema_json_byte_for_byte() {
    let schema_path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/spec/ref/wire_formats.schema.json");
    let raw = fs::read_to_string(&schema_path).unwrap_or_else(|e| {
        panic!(
            "failed to read canonical wire schema at {}: {e}",
            schema_path.display()
        )
    });

    let root = JsonParser::new(&raw)
        .parse_root()
        .expect("wire_formats.schema.json must parse as valid JSON");
    let root_obj = root.as_object();

    assert_eq!(
        root_obj.get("schema").expect("missing 'schema'").as_str(),
        "gift.wire-formats-catalog/2"
    );
    assert!(root_obj.get("frozen").expect("missing 'frozen'").as_bool());

    // ------------------------------------------------------------------------
    // 1. Verify all 9 primary Wire Magics 100% byte-for-byte against schema
    // ------------------------------------------------------------------------
    let formats = root_obj
        .get("formats")
        .expect("missing 'formats'")
        .as_array();
    let primary_formats: Vec<&BTreeMap<String, JsonVal>> = formats
        .iter()
        .map(JsonVal::as_object)
        .filter(|entry| !entry.contains_key("status"))
        .collect();

    let explicit_magics: [&[u8]; 9] = [
        MAGIC_GFC1.as_slice(),
        MAGIC_GFI1.as_slice(),
        MAGIC_GFTSPAN1.as_slice(),
        MAGIC_GFCBOR1.as_slice(),
        MAGIC_GFTREC01.as_slice(),
        MAGIC_GFCP.as_slice(),
        MAGIC_GFTAGL01.as_slice(),
        MAGIC_GFVM1.as_slice(),
        MAGIC_GFCAS2.as_slice(),
    ];

    assert_eq!(
        primary_formats.len(),
        9,
        "wire_formats.schema.json must define exactly 9 primary frozen wire formats"
    );
    assert_eq!(WireFormatKind::ALL.len(), 9);
    assert_eq!(ALL_WIRE_MAGICS.len(), 9);
    assert_eq!(GFCBOR1_MAGIC.as_slice(), MAGIC_GFCBOR1.as_slice());

    let mut seen_magics: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (idx, entry) in primary_formats.iter().enumerate() {
        let kind = WireFormatKind::ALL[idx];
        let schema_id = entry.get("id").expect("missing format 'id'").as_str();
        let magic_literal = entry.get("magic").expect("missing format 'magic'").as_str();
        let magic_len = usize::try_from(
            entry
                .get("magic_bytes")
                .expect("missing format 'magic_bytes'")
                .as_u64(),
        )
        .expect("magic_bytes must fit usize");

        let schema_magic_bytes = decode_schema_wire_bytes(magic_literal);
        assert_eq!(
            schema_id,
            kind.schema_id(),
            "wire format id mismatch at index {idx}"
        );
        assert_eq!(
            schema_magic_bytes.len(),
            magic_len,
            "schema magic_bytes length mismatch for {schema_id}"
        );
        assert_eq!(
            kind.magic(),
            schema_magic_bytes.as_slice(),
            "WireFormatKind::{kind:?} magic drifted from wire_formats.schema.json ({schema_id})"
        );
        assert_eq!(
            ALL_WIRE_MAGICS[idx],
            schema_magic_bytes.as_slice(),
            "ALL_WIRE_MAGICS[{idx}] drifted from wire_formats.schema.json ({schema_id})"
        );
        assert_eq!(
            explicit_magics[idx],
            schema_magic_bytes.as_slice(),
            "MAGIC_* constant at index {idx} drifted from wire_formats.schema.json ({schema_id})"
        );
        assert_eq!(
            WireFormatKind::detect_magic(&schema_magic_bytes),
            Some(kind),
            "detect_magic failed for schema magic {schema_id}"
        );
        assert!(
            seen_magics.insert(schema_magic_bytes),
            "duplicate wire magic in schema at index {idx} ({schema_id})"
        );
    }
    assert_eq!(seen_magics.len(), 9);

    // ------------------------------------------------------------------------
    // 2. Verify all 22 cryptographic domain separation tags 100% byte-for-byte
    // ------------------------------------------------------------------------
    let registry = root_obj
        .get("domain_separation_registry")
        .expect("missing 'domain_separation_registry'")
        .as_object();
    assert_eq!(registry.get("total").expect("missing 'total'").as_u64(), 22);
    assert_eq!(
        registry
            .get("tcb_sha256_count")
            .expect("missing 'tcb_sha256_count'")
            .as_u64(),
        12
    );
    assert_eq!(
        registry
            .get("non_tcb_blake3_count")
            .expect("missing 'non_tcb_blake3_count'")
            .as_u64(),
        10
    );

    let domains = registry
        .get("domains")
        .expect("missing 'domains'")
        .as_array();
    assert_eq!(
        domains.len(),
        22,
        "wire_formats.schema.json must define exactly 22 domain separation tags"
    );
    assert_eq!(ALL_DOMAIN_TAGS.len(), 22);
    assert_eq!(CANONICAL_DOMAIN_REGISTRY.len(), 22);

    let explicit_domain_tags: [&[u8]; 22] = [
        DOMAIN_TAG_01,
        DOMAIN_TAG_02,
        DOMAIN_TAG_03,
        DOMAIN_TAG_04,
        DOMAIN_TAG_05,
        DOMAIN_TAG_06,
        DOMAIN_TAG_07,
        DOMAIN_TAG_08,
        DOMAIN_TAG_09,
        DOMAIN_TAG_10,
        DOMAIN_TAG_11,
        DOMAIN_TAG_12,
        DOMAIN_TAG_13,
        DOMAIN_TAG_14,
        DOMAIN_TAG_15,
        DOMAIN_TAG_16,
        DOMAIN_TAG_17,
        DOMAIN_TAG_18,
        DOMAIN_TAG_19,
        DOMAIN_TAG_20,
        DOMAIN_TAG_21,
        DOMAIN_TAG_22,
    ];

    let mut seen_tags: BTreeSet<Vec<u8>> = BTreeSet::new();
    let mut sha256_count = 0usize;
    let mut blake3_count = 0usize;

    for (idx, item) in domains.iter().enumerate() {
        let entry = item.as_object();
        let spec = CANONICAL_DOMAIN_REGISTRY[idx];

        let schema_id = entry.get("id").expect("missing domain 'id'").as_u64();
        let expected_id = u64::try_from(idx + 1).expect("domain index fits u64");
        assert_eq!(schema_id, expected_id, "domain id mismatch at index {idx}");
        assert_eq!(
            u64::from(spec.id),
            schema_id,
            "CANONICAL_DOMAIN_REGISTRY[{idx}].id drifted from schema"
        );

        let tag_literal = entry.get("tag").expect("missing domain 'tag'").as_str();
        let schema_tag_bytes = decode_schema_wire_bytes(tag_literal);
        assert!(
            is_valid_domain_tag(&schema_tag_bytes),
            "schema domain tag #{schema_id} failed canonical syntax validation"
        );
        assert_eq!(
            ALL_DOMAIN_TAGS[idx],
            schema_tag_bytes.as_slice(),
            "ALL_DOMAIN_TAGS[{idx}] drifted from wire_formats.schema.json (domain #{schema_id})"
        );
        assert_eq!(
            spec.tag,
            schema_tag_bytes.as_slice(),
            "CANONICAL_DOMAIN_REGISTRY[{idx}].tag drifted from wire_formats.schema.json (domain #{schema_id})"
        );
        assert_eq!(
            explicit_domain_tags[idx],
            schema_tag_bytes.as_slice(),
            "DOMAIN_TAG_{schema_id:02} drifted from wire_formats.schema.json"
        );

        let schema_alg = entry
            .get("algorithm")
            .expect("missing domain 'algorithm'")
            .as_str();
        let schema_tier = entry.get("tier").expect("missing domain 'tier'").as_str();
        let expected_alg = match schema_alg {
            "SHA-256" => {
                assert_eq!(
                    schema_tier, "TCB",
                    "SHA-256 domain #{schema_id} must be TCB"
                );
                sha256_count += 1;
                CanonicalHashAlgorithm::Sha256
            }
            "BLAKE3" => {
                assert_eq!(
                    schema_tier, "Non-TCB",
                    "BLAKE3 domain #{schema_id} must be Non-TCB"
                );
                blake3_count += 1;
                CanonicalHashAlgorithm::Blake3
            }
            other => panic!("unexpected algorithm '{other}' in schema domain #{schema_id}"),
        };
        assert_eq!(
            spec.algorithm, expected_alg,
            "CANONICAL_DOMAIN_REGISTRY[{idx}].algorithm drifted from schema (domain #{schema_id})"
        );

        let schema_purpose = entry
            .get("purpose")
            .expect("missing domain 'purpose'")
            .as_str();
        assert_eq!(
            spec.purpose, schema_purpose,
            "CANONICAL_DOMAIN_REGISTRY[{idx}].purpose drifted from schema (domain #{schema_id})"
        );

        assert!(
            seen_tags.insert(schema_tag_bytes),
            "duplicate domain tag in schema at domain #{schema_id}"
        );
    }

    assert_eq!(seen_tags.len(), 22);
    assert_eq!(sha256_count, 12);
    assert_eq!(blake3_count, 10);
}

#[test]
fn protocol_constants_ssot_invariants() {
    use gift_codec::protocol_constants::{
        BUF_CAP_2K, BUF_CAP_4K, BUF_CAP_16K, BUF_CAP_64K, MANIFEST_CARGO_TOML, MANIFEST_GIFT_LOCK,
        MANIFEST_GIFT_TOML, MANIFEST_LIMITS_TOML, WIRE_MAGIC_GFC1, WIRE_MAGIC_GFCBOR1,
        WIRE_MAGIC_GFI1, WIRE_MAGIC_GFTPC001, WIRE_MAGIC_GFTREC01, WIRE_MAGIC_GFTSPAN1,
        WIRE_MAGIC_GFTSPAN2, WIRE_MAGIC_GFVM1, WIRE_MAGIC_GSP2,
    };

    let wire_magics: [&str; 9] = [
        WIRE_MAGIC_GFC1,
        WIRE_MAGIC_GFI1,
        WIRE_MAGIC_GSP2,
        WIRE_MAGIC_GFTSPAN1,
        WIRE_MAGIC_GFTSPAN2,
        WIRE_MAGIC_GFTREC01,
        WIRE_MAGIC_GFTPC001,
        WIRE_MAGIC_GFCBOR1,
        WIRE_MAGIC_GFVM1,
    ];
    let mut distinct_magics: BTreeSet<&str> = BTreeSet::new();
    for magic in wire_magics {
        assert!(!magic.is_empty(), "wire magic must be non-empty");
        assert!(magic.is_ascii(), "wire magic `{magic}` must be ASCII");
        assert!(
            distinct_magics.insert(magic),
            "wire magic `{magic}` must be distinct"
        );
    }
    assert_eq!(distinct_magics.len(), wire_magics.len());

    let manifests: [&str; 4] = [
        MANIFEST_GIFT_TOML,
        MANIFEST_GIFT_LOCK,
        MANIFEST_CARGO_TOML,
        MANIFEST_LIMITS_TOML,
    ];
    let mut distinct_manifests: BTreeSet<&str> = BTreeSet::new();
    for name in manifests {
        assert!(!name.is_empty(), "manifest name must be non-empty");
        assert!(name.is_ascii(), "manifest name `{name}` must be ASCII");
        assert!(
            name.ends_with(".toml") || name.ends_with(".lock"),
            "manifest name `{name}` must end with .toml or .lock"
        );
        assert!(
            distinct_manifests.insert(name),
            "manifest name `{name}` must be distinct"
        );
    }
    assert_eq!(distinct_manifests.len(), manifests.len());

    let buf_caps: [usize; 4] = [BUF_CAP_2K, BUF_CAP_4K, BUF_CAP_16K, BUF_CAP_64K];
    for cap in buf_caps {
        assert!(
            cap.is_power_of_two(),
            "buffer capacity {cap} must be a power of two"
        );
    }
    for pair in buf_caps.windows(2) {
        if let [prev, next] = pair {
            assert!(
                prev < next,
                "buffer capacities must be strictly ascending: {prev} < {next}"
            );
        }
    }
}
