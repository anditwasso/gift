#![forbid(unsafe_code)]
//! Stage 15: RFC 8785 (JCS) Canonical `TurnEnvelope`, Cryptographic
//! `VerdictAttestation`, MUS Oscillation Detection, and `HUMAN_ONLY` Hole Lock.
//!
//! Pure, deterministic, zero-float, `#![forbid(unsafe_code)]`, strictly
//! `BTreeMap`/`BTreeSet` implementation using `sha2::Sha256`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Domain separator for Stage 15 keyed SHA-256 verdict attestations.
pub const VERDICT_DOMAIN_SEPARATOR: &str = "GIFT-VERDICT-V1";

/// Domain separator for deterministic MUS (Minimal Unsatisfiable Subset) fingerprints.
pub const MUS_FINGERPRINT_DOMAIN: &str = "GIFT-MUS-FP-V1";

/// Error code returned when an AI agent attempts to edit a `HumanOnly` hole.
pub const ERR_FORBIDDEN_HUMAN_ONLY_HOLE: &str = "ForbiddenHumanOnlyHole";

/// Access policy governing who may edit a semantic hole in a collaborative turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum HoleAccess {
    AiEditable,
    HumanOnly,
}

/// Canonical per-turn AI/human collaboration envelope.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnEnvelope {
    pub turn_id: u64,
    pub draft_sha256: String,
    pub visited_mus_fingerprints: BTreeSet<String>,
    pub holes: BTreeMap<String, HoleAccess>,
}

impl TurnEnvelope {
    /// Serializes this envelope into deterministic RFC 8785 (JCS) canonical JSON.
    pub fn to_canonical_jcs(&self) -> String {
        let value = serde_json::to_value(self).expect("TurnEnvelope is always JSON-serializable");
        canonical_jcs_json(&value)
    }

    /// Computes and records the deterministic MUS fingerprint for `mus_ids`.
    /// Returns `true` if this MUS fingerprint was already visited (oscillation).
    pub fn record_mus_fingerprint(&mut self, mus_ids: &[String]) -> bool {
        let fp = compute_mus_fingerprint(mus_ids);
        !self.visited_mus_fingerprints.insert(fp)
    }
}

/// Cryptographic attestation binding a canonical JCS `TurnEnvelope` to a verdict.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerdictAttestation {
    pub domain: String,
    pub envelope_jcs: String,
    pub verdict: String,
    pub mac_sha256: String,
}

/// Produces deterministic RFC 8785 (JCS) canonical JSON with UTF-16 sorted keys
/// and zero extraneous whitespace. Uses zero floating-point operations.
pub fn canonical_jcs_json(val: &Value) -> String {
    let mut out = String::new();
    write_jcs_value(&mut out, val);
    out
}

fn write_jcs_value(out: &mut String, val: &Value) {
    match val {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        Value::Number(num) => {
            let raw = num.to_string();
            if raw == "-0" {
                out.push('0');
            } else {
                out.push_str(&raw);
            }
        }
        Value::String(s) => write_jcs_string(out, s),
        Value::Array(items) => {
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_jcs_value(out, item);
            }
            out.push(']');
        }
        Value::Object(map) => {
            // RFC 8785 Section 3.2.3: sort object keys by UTF-16 code units.
            let mut sorted: BTreeMap<Vec<u16>, (&str, &Value)> = BTreeMap::new();
            for (k, v) in map {
                sorted.insert(k.encode_utf16().collect(), (k.as_str(), v));
            }
            out.push('{');
            for (idx, (_, (k, v))) in sorted.into_iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_jcs_string(out, k);
                out.push(':');
                write_jcs_value(out, v);
            }
            out.push('}');
        }
    }
}

/// RFC 8785 Section 3.2.2.2 string serialization.
fn write_jcs_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let code = c as u32;
                out.push_str(&format!("\\u{code:04x}"));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Physically rejects any AI edit targeting a `HumanOnly` hole (and fails closed
/// on undeclared holes).
pub fn check_ai_hole_edit(env: &TurnEnvelope, hole_id: &str) -> Result<(), String> {
    match env.holes.get(hole_id) {
        Some(HoleAccess::AiEditable) => Ok(()),
        Some(HoleAccess::HumanOnly) => Err(ERR_FORBIDDEN_HUMAN_ONLY_HOLE.to_string()),
        None => Err(format!("UnknownHole:{hole_id}")),
    }
}

/// Computes a deterministic SHA-256 fingerprint over the sorted, deduplicated
/// set of MUS identifiers.
pub fn compute_mus_fingerprint(mus_ids: &[String]) -> String {
    let sorted_ids: BTreeSet<&str> = mus_ids.iter().map(String::as_str).collect();
    let mut hasher = Sha256::new();
    hasher.update(MUS_FINGERPRINT_DOMAIN.as_bytes());
    hasher.update((sorted_ids.len() as u64).to_be_bytes());
    for id in sorted_ids {
        hasher.update((id.len() as u64).to_be_bytes());
        hasher.update(id.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

/// Detects AI repair-loop oscillation by checking whether the deterministic
/// SHA-256 fingerprint of sorted `mus_ids` is already present in
/// `env.visited_mus_fingerprints`.
pub fn detect_mus_oscillation(env: &TurnEnvelope, mus_ids: &[String]) -> bool {
    let fingerprint = compute_mus_fingerprint(mus_ids);
    env.visited_mus_fingerprints.contains(&fingerprint)
}

/// Issues a domain-separated keyed SHA-256 `VerdictAttestation` binding
/// `envelope_jcs` and `verdict` under `secret_key`.
pub fn issue_verdict_attestation(
    secret_key: &[u8],
    envelope_jcs: &str,
    verdict: &str,
) -> VerdictAttestation {
    let mac_sha256 = compute_verdict_mac(secret_key, envelope_jcs, verdict);
    VerdictAttestation {
        domain: VERDICT_DOMAIN_SEPARATOR.to_string(),
        envelope_jcs: envelope_jcs.to_string(),
        verdict: verdict.to_string(),
        mac_sha256,
    }
}

/// Verifies a `VerdictAttestation` against `secret_key` using constant-time
/// digest comparison. Tampering with any byte of `envelope_jcs`, `verdict`,
/// `domain`, or `mac_sha256` fails verification.
pub fn verify_verdict_attestation(secret_key: &[u8], att: &VerdictAttestation) -> bool {
    if att.domain != VERDICT_DOMAIN_SEPARATOR {
        return false;
    }
    let expected = compute_verdict_mac(secret_key, &att.envelope_jcs, &att.verdict);
    ct_eq_bytes(expected.as_bytes(), att.mac_sha256.as_bytes())
}

fn compute_verdict_mac(secret_key: &[u8], envelope_jcs: &str, verdict: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update((secret_key.len() as u64).to_be_bytes());
    hasher.update(secret_key);
    hasher.update(VERDICT_DOMAIN_SEPARATOR.as_bytes());
    hasher.update((envelope_jcs.len() as u64).to_be_bytes());
    hasher.update(envelope_jcs.as_bytes());
    hasher.update((verdict.len() as u64).to_be_bytes());
    hasher.update(verdict.as_bytes());
    format!("{:x}", hasher.finalize())
}

/// Constant-time byte slice equality without unsafe code.
fn ct_eq_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}
