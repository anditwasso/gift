// SPDX-License-Identifier: MPL-2.0
//! Wave 0 Red-Team 64-Vector Manifest Fixture Verification.
//!
//! Zero external crate dependencies: compiles standalone with
//! `rustc --edition 2021 --test tests/redteam/manifest_check.rs`
//! or as a standard Cargo integration test.
//!
//! Validates:
//! 1. `spec/machine/redteam_64_manifest.json` contains exactly 64 well-formed
//!    vectors (`RT-01`..`RT-64`, 8 domains `D1`..`D8` x 8 vectors each,
//!    deterministic `seed_dst` tags, valid oracles and milestone gates).
//! 2. Every non-`NONE` `expected_error_code` exists in
//!    `spec/machine/diagnostics_v1.json` with non-empty severity/subsystem/summary.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Minimal std-only JSON parser (RFC 8259 subset sufficient for spec manifests)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
#[allow(dead_code)]
enum Json {
    Null,
    Bool(bool),
    Number(i64),
    Str(String),
    Array(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    fn as_obj(&self) -> Option<&BTreeMap<String, Json>> {
        match self {
            Json::Object(m) => Some(m),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Json::Array(a) => Some(a),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Json::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Json::Number(n) => Some(*n),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() {
            match self.bytes[self.pos] {
                b' ' | b'\t' | b'\r' | b'\n' => self.pos += 1,
                _ => break,
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn expect(&mut self, ch: u8) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(b) if b == ch => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!(
                "expected '{}' at byte {}, found {:?}",
                ch as char, self.pos, other
            )),
        }
    }

    fn parse_value(&mut self) -> Result<Json, String> {
        self.skip_ws();
        match self.peek() {
            Some(b'{') => self.parse_object(),
            Some(b'[') => self.parse_array(),
            Some(b'"') => self.parse_string().map(Json::Str),
            Some(b't') => self.parse_literal(b"true", Json::Bool(true)),
            Some(b'f') => self.parse_literal(b"false", Json::Bool(false)),
            Some(b'n') => self.parse_literal(b"null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.parse_number(),
            other => Err(format!(
                "unexpected byte {:?} at offset {}",
                other, self.pos
            )),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes[self.pos..].starts_with(lit) {
            self.pos += lit.len();
            Ok(val)
        } else {
            Err(format!("invalid literal at byte {}", self.pos))
        }
    }

    fn parse_number(&mut self) -> Result<Json, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        while matches!(self.peek(), Some(b'0'..=b'9')) {
            self.pos += 1;
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| e.to_string())?;
        let n = s
            .parse::<i64>()
            .map_err(|e| format!("invalid integer `{}`: {}", s, e))?;
        Ok(Json::Number(n))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    if self.pos >= self.bytes.len() {
                        return Err("unterminated escape sequence".to_string());
                    }
                    let esc = self.bytes[self.pos];
                    self.pos += 1;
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
                            if self.pos + 4 > self.bytes.len() {
                                return Err("short \\u escape".to_string());
                            }
                            let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                                .map_err(|e| e.to_string())?;
                            self.pos += 4;
                            let code = u32::from_str_radix(hex, 16)
                                .map_err(|e| format!("bad \\u{}: {}", hex, e))?;
                            if let Some(c) = char::from_u32(code) {
                                out.push(c);
                            }
                        }
                        other => return Err(format!("invalid escape \\{}", other as char)),
                    }
                }
                _ => {
                    // Decode UTF-8 sequence starting at self.pos - 1
                    let start = self.pos - 1;
                    let s = std::str::from_utf8(&self.bytes[start..])
                        .map_err(|e| e.to_string())?;
                    let ch = s.chars().next().ok_or("unexpected EOF in string")?;
                    out.push(ch);
                    self.pos = start + ch.len_utf8();
                }
            }
        }
        Err("unterminated JSON string".to_string())
    }

    fn parse_array(&mut self) -> Result<Json, String> {
        self.expect(b'[')?;
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.parse_value()?);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b']') => {
                    self.pos += 1;
                    return Ok(Json::Array(items));
                }
                other => {
                    return Err(format!(
                        "expected ',' or ']' at byte {}, found {:?}",
                        self.pos, other
                    ))
                }
            }
        }
    }

    fn parse_object(&mut self) -> Result<Json, String> {
        self.expect(b'{')?;
        let mut map = BTreeMap::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(Json::Object(map));
        }
        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.expect(b':')?;
            let val = self.parse_value()?;
            map.insert(key, val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    return Ok(Json::Object(map));
                }
                other => {
                    return Err(format!(
                        "expected ',' or '}}' at byte {}, found {:?}",
                        self.pos, other
                    ))
                }
            }
        }
    }
}

fn parse_json(input: &str) -> Json {
    let mut p = Parser::new(input);
    let val = p.parse_value().expect("valid JSON");
    p.skip_ws();
    assert_eq!(
        p.pos,
        p.bytes.len(),
        "trailing characters after JSON root at byte {}",
        p.pos
    );
    val
}

// ---------------------------------------------------------------------------
// Workspace discovery helpers
// ---------------------------------------------------------------------------

fn find_repo_root() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        candidates.push(PathBuf::from(manifest_dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }

    for start in candidates {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(dir) = cur {
            if dir.join("spec/machine/redteam_64_manifest.json").is_file() {
                return dir.to_path_buf();
            }
            cur = dir.parent();
        }
    }
    panic!("could not locate workspace root containing spec/machine/redteam_64_manifest.json");
}

fn req_non_empty_str<'a>(obj: &'a BTreeMap<String, Json>, field: &str, ctx: &str) -> &'a str {
    let s = obj
        .get(field)
        .and_then(Json::as_str)
        .unwrap_or_else(|| panic!("{}: missing string field `{}`", ctx, field));
    assert!(
        !s.trim().is_empty(),
        "{}: field `{}` must be non-empty",
        ctx,
        field
    );
    s
}

// ---------------------------------------------------------------------------
// Red-Team 64-Vector Manifest Verification Tests
// ---------------------------------------------------------------------------

#[test]
fn redteam_manifest_64_vectors_structure_is_valid() {
    let root = find_repo_root();
    let manifest_path = root.join("spec/machine/redteam_64_manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {}", manifest_path.display(), e));
    let json = parse_json(&raw);
    let obj = json.as_obj().expect("manifest root must be JSON object");

    let declared_count = obj
        .get("count")
        .and_then(Json::as_i64)
        .expect("manifest must have integer `count`");
    assert_eq!(declared_count, 64, "manifest `count` must be 64");

    let vectors = obj
        .get("vectors")
        .and_then(Json::as_arr)
        .expect("manifest must have `vectors` array");
    assert_eq!(vectors.len(), 64, "manifest `vectors` length must be 64");

    let valid_oracles: BTreeSet<&str> = ["O-FAIL-CLOSED", "O-PASS", "O-DIFF"]
        .into_iter()
        .collect();
    let valid_gates: BTreeSet<&str> = ["S1", "S2", "S3", "S4", "S5"].into_iter().collect();

    let mut seen_ids = BTreeSet::new();
    let mut seen_names = BTreeSet::new();
    let mut domain_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (idx, item) in vectors.iter().enumerate() {
        let v = item
            .as_obj()
            .unwrap_or_else(|| panic!("vector[{}] must be a JSON object", idx));
        let expected_id = format!("RT-{:02}", idx + 1);
        let expected_seed = format!("GIFT:REDTEAM:V1:{:02}", idx + 1);

        let id = req_non_empty_str(v, "id", &expected_id);
        let domain = req_non_empty_str(v, "domain", id);
        let _domain_name = req_non_empty_str(v, "domain_name", id);
        let name = req_non_empty_str(v, "name", id);
        let oracle = req_non_empty_str(v, "expected_oracle", id);
        let err_code = req_non_empty_str(v, "expected_error_code", id);
        let gate = req_non_empty_str(v, "milestone_gate", id);
        let seed_dst = req_non_empty_str(v, "seed_dst", id);

        assert_eq!(id, expected_id, "vector[{}] must have sequential id", idx);
        assert_eq!(seed_dst, expected_seed, "{}: seed_dst mismatch", id);
        assert!(seen_ids.insert(id.to_string()), "duplicate id {}", id);
        assert!(
            seen_names.insert(name.to_string()),
            "duplicate vector name {}",
            name
        );
        assert!(
            valid_oracles.contains(oracle),
            "{}: invalid expected_oracle `{}`",
            id,
            oracle
        );
        assert!(
            valid_gates.contains(gate),
            "{}: invalid milestone_gate `{}`",
            id,
            gate
        );

        if oracle == "O-FAIL-CLOSED" {
            assert_ne!(
                err_code, "NONE",
                "{}: O-FAIL-CLOSED vector must specify a concrete expected_error_code",
                id
            );
        } else if oracle == "O-PASS" {
            assert_eq!(
                err_code, "NONE",
                "{}: O-PASS vector must use expected_error_code `NONE`",
                id
            );
        }

        *domain_counts.entry(domain.to_string()).or_insert(0) += 1;
    }

    assert_eq!(domain_counts.len(), 8, "expected exactly 8 domains D1..D8");
    for d in 1..=8 {
        let key = format!("D{}", d);
        let count = domain_counts.get(&key).copied().unwrap_or(0);
        assert_eq!(count, 8, "domain {} must have exactly 8 vectors", key);
    }
}

#[test]
fn redteam_expected_error_codes_exist_in_diagnostics_v1() {
    let root = find_repo_root();
    let manifest_raw = fs::read_to_string(root.join("spec/machine/redteam_64_manifest.json"))
        .expect("read redteam_64_manifest.json");
    let diag_raw = fs::read_to_string(root.join("spec/machine/diagnostics_v1.json"))
        .expect("read diagnostics_v1.json");

    let manifest = parse_json(&manifest_raw);
    let diag_root = parse_json(&diag_raw);

    let diag_obj = diag_root
        .as_obj()
        .expect("diagnostics_v1.json root must be object");
    let total_codes = diag_obj
        .get("total_codes")
        .and_then(Json::as_i64)
        .expect("diagnostics_v1.json must have `total_codes`");
    let diagnostics = diag_obj
        .get("diagnostics")
        .and_then(Json::as_obj)
        .expect("diagnostics_v1.json must have `diagnostics` map");
    assert_eq!(
        diagnostics.len() as i64,
        total_codes,
        "diagnostics_v1.json `total_codes` must match `diagnostics` entry count"
    );

    let vectors = manifest
        .as_obj()
        .and_then(|o| o.get("vectors"))
        .and_then(Json::as_arr)
        .expect("manifest `vectors` array");

    let mut checked_codes = 0usize;
    for item in vectors {
        let v = item.as_obj().expect("vector object");
        let id = req_non_empty_str(v, "id", "vector");
        let code = req_non_empty_str(v, "expected_error_code", id);
        if code == "NONE" {
            continue;
        }
        checked_codes += 1;
        let entry = diagnostics
            .get(code)
            .and_then(Json::as_obj)
            .unwrap_or_else(|| {
                panic!(
                    "{}: expected_error_code `{}` not found in spec/machine/diagnostics_v1.json",
                    id, code
                )
            });
        let _severity = req_non_empty_str(entry, "severity", code);
        let _subsystem = req_non_empty_str(entry, "subsystem", code);
        let _summary = req_non_empty_str(entry, "summary", code);
    }

    assert!(
        checked_codes > 0,
        "expected at least one vector with a concrete diagnostic error code"
    );
}
