// SPDX-License-Identifier: MPL-2.0
//! v0.2.0 Verification Closure: Cargo-compiled integration test verifying
//! 64/64 red-team manifest completeness (`RT-01`..`RT-64`) and full gap-free
//! coverage across all 5 wave spec files (`tests/redteam/rt_wave1_spec.rs`..
//! `tests/redteam/rt_wave5_spec.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const WAVE_SPEC_FILES: [&str; 5] = [
    "tests/redteam/rt_wave1_spec.rs",
    "tests/redteam/rt_wave2_spec.rs",
    "tests/redteam/rt_wave3_spec.rs",
    "tests/redteam/rt_wave4_spec.rs",
    "tests/redteam/rt_wave5_spec.rs",
];

// ---------------------------------------------------------------------------
// Minimal std-only JSON parser (zero external dependencies)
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
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Json]> {
        match self {
            Self::Array(items) => Some(items.as_slice()),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Self::Str(text) => Some(text.as_str()),
            _ => None,
        }
    }

    fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Number(num) => Some(*num),
            _ => None,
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

    fn expect(&mut self, ch: u8) -> Result<(), String> {
        self.skip_ws();
        match self.peek() {
            Some(b) if b == ch => {
                self.pos += 1;
                Ok(())
            }
            other => Err(format!(
                "expected '{}' at byte {}, found {other:?}",
                ch as char, self.pos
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
            other => Err(format!("unexpected byte {other:?} at offset {}", self.pos)),
        }
    }

    fn parse_literal(&mut self, lit: &[u8], val: Json) -> Result<Json, String> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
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
        let slice = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|e| format!("invalid utf8 in number: {e}"))?;
        let n = slice
            .parse::<i64>()
            .map_err(|e| format!("invalid integer `{slice}` at byte {start}: {e}"))?;
        Ok(Json::Number(n))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        self.expect(b'"')?;
        let mut out = String::new();
        while let Some(b) = self.peek() {
            self.pos += 1;
            match b {
                b'"' => return Ok(out),
                b'\\' => {
                    let esc = self
                        .peek()
                        .ok_or_else(|| "unterminated escape in string".to_string())?;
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
                        other => {
                            return Err(format!(
                                "unsupported escape \\{} at byte {}",
                                other as char, self.pos
                            ));
                        }
                    }
                }
                other if other < 0x80 => out.push(other as char),
                _ => {
                    let start = self.pos - 1;
                    while let Some(next_b) = self.peek() {
                        if next_b == b'"' || next_b == b'\\' {
                            break;
                        }
                        self.pos += 1;
                    }
                    let chunk = std::str::from_utf8(&self.bytes[start..self.pos])
                        .map_err(|e| format!("invalid utf8 in string: {e}"))?;
                    out.push_str(chunk);
                }
            }
        }
        Err("unterminated string literal".to_string())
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
                        "expected ',' or ']' at byte {}, found {other:?}",
                        self.pos
                    ));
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
                        "expected ',' or '}}' at byte {}, found {other:?}",
                        self.pos
                    ));
                }
            }
        }
    }
}

fn parse_json(input: &str) -> Json {
    let mut parser = JsonParser::new(input);
    let value = parser.parse_value().expect("manifest must be valid JSON");
    parser.skip_ws();
    assert_eq!(
        parser.pos,
        parser.bytes.len(),
        "trailing characters after JSON root at byte {}",
        parser.pos
    );
    value
}

// ---------------------------------------------------------------------------
// Workspace discovery & ID extraction helpers
// ---------------------------------------------------------------------------

fn find_workspace_root() -> PathBuf {
    let mut starts = Vec::new();
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        starts.push(PathBuf::from(manifest_dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }

    for start in starts {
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

fn expected_all_64_ids() -> BTreeSet<String> {
    (1..=64).map(|n| format!("RT-{n:02}")).collect()
}

fn extract_rt_ids(source: &str) -> BTreeSet<String> {
    let bytes = source.as_bytes();
    let mut ids = BTreeSet::new();
    let mut i = 0;

    while i + 5 <= bytes.len() {
        if &bytes[i..i + 3] == b"RT-"
            && bytes[i + 3].is_ascii_digit()
            && bytes[i + 4].is_ascii_digit()
        {
            let prev_ok = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
            let next_ok = i + 5 == bytes.len() || !bytes[i + 5].is_ascii_digit();
            if prev_ok && next_ok {
                if let Ok(id) = std::str::from_utf8(&bytes[i..i + 5]) {
                    ids.insert(id.to_string());
                }
                i += 5;
                continue;
            }
        }
        i += 1;
    }

    ids
}

fn load_manifest_vector_ids(root: &Path) -> BTreeSet<String> {
    let manifest_path = root.join("spec/machine/redteam_64_manifest.json");
    let raw = fs::read_to_string(&manifest_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", manifest_path.display()));
    let json = parse_json(&raw);
    let obj = json.as_obj().expect("manifest root must be a JSON object");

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

    let mut ids = BTreeSet::new();
    let mut domain_counts: BTreeMap<String, usize> = BTreeMap::new();

    for (idx, item) in vectors.iter().enumerate() {
        let entry = item
            .as_obj()
            .unwrap_or_else(|| panic!("vector[{idx}] must be a JSON object"));
        let expected_id = format!("RT-{:02}", idx + 1);
        let expected_seed = format!("GIFT:REDTEAM:V1:{:02}", idx + 1);

        let id = entry
            .get("id")
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("vector[{idx}] missing string `id`"));
        let domain = entry
            .get("domain")
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("{id}: missing string `domain`"));
        let name = entry
            .get("name")
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("{id}: missing string `name`"));
        let seed_dst = entry
            .get("seed_dst")
            .and_then(Json::as_str)
            .unwrap_or_else(|| panic!("{id}: missing string `seed_dst`"));

        assert_eq!(id, expected_id, "vector[{idx}] must have sequential id");
        assert!(!name.trim().is_empty(), "{id}: `name` must be non-empty");
        assert_eq!(seed_dst, expected_seed, "{id}: `seed_dst` mismatch");
        assert!(ids.insert(id.to_string()), "duplicate vector id {id}");

        *domain_counts.entry(domain.to_string()).or_insert(0) += 1;
    }

    assert_eq!(
        domain_counts.len(),
        8,
        "manifest must have 8 domains D1..D8"
    );
    for d in 1..=8 {
        let key = format!("D{d}");
        assert_eq!(
            domain_counts.get(&key).copied().unwrap_or(0),
            8,
            "domain {key} must have exactly 8 vectors"
        );
    }

    ids
}

// ---------------------------------------------------------------------------
// Integration tests
// ---------------------------------------------------------------------------

#[test]
fn redteam_manifest_contains_all_64_vectors_rt01_to_rt64() {
    let root = find_workspace_root();
    let manifest_ids = load_manifest_vector_ids(&root);
    let expected = expected_all_64_ids();

    assert_eq!(
        manifest_ids, expected,
        "spec/machine/redteam_64_manifest.json must contain exact IDs RT-01..RT-64"
    );
}

#[test]
fn redteam_five_wave_specs_exist_and_cover_all_64_ids_with_zero_gaps() {
    let root = find_workspace_root();
    let manifest_ids = load_manifest_vector_ids(&root);
    let expected = expected_all_64_ids();

    let mut covered_ids: BTreeSet<String> = BTreeSet::new();
    let mut id_owner: BTreeMap<String, &'static str> = BTreeMap::new();

    for rel_path in WAVE_SPEC_FILES {
        let full_path = root.join(rel_path);
        assert!(
            full_path.is_file(),
            "missing required red-team wave spec file: {}",
            full_path.display()
        );

        let content = fs::read_to_string(&full_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", full_path.display()));
        assert!(
            !content.trim().is_empty(),
            "red-team wave spec file is empty: {rel_path}"
        );

        let file_ids = extract_rt_ids(&content);
        assert!(
            !file_ids.is_empty(),
            "red-team wave spec file contains zero RT-NN vector IDs: {rel_path}"
        );

        for id in file_ids {
            if let Some(prev_file) = id_owner.insert(id.clone(), rel_path) {
                panic!("red-team vector {id} is duplicated across {prev_file} and {rel_path}");
            }
            covered_ids.insert(id);
        }
    }

    let missing: Vec<&String> = expected.difference(&covered_ids).collect();
    let unexpected: Vec<&String> = covered_ids.difference(&expected).collect();

    assert!(
        missing.is_empty(),
        "red-team wave spec files have gaps; missing vector IDs: {missing:?}"
    );
    assert!(
        unexpected.is_empty(),
        "red-team wave spec files contain out-of-range vector IDs: {unexpected:?}"
    );
    assert_eq!(
        covered_ids, manifest_ids,
        "wave spec coverage must match spec/machine/redteam_64_manifest.json 1:1"
    );
}
