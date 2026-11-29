// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Single-Spine Binary Wire Bundle Emitter (`GFTSPAN1` + `GFI1` + `GFC1`) &
//! Bidirectional Traceability Bridge for Gift v1.0.
//!
//! Bridges the 6-stage single-spine compiler driver ([`crate::spine_driver`])
//! with the canonical binary wire contracts ([`crate::wire_contracts`]) and
//! bidirectional Diagram <-> Source <-> Proof traceability
//! ([`crate::source_map_traceability`]).
//!
//! Pure `std`, zero-`unsafe`, deterministic (`BTreeMap`/`BTreeSet`), Rust 2024
//! compliant.

const WIRE_MAGIC_GFC1: &str = "GFC1";
const WIRE_MAGIC_GFI1: &str = "GFI1";
const WIRE_MAGIC_GFTSPAN1: &str = "GFTSPAN1";
use crate::source_map_traceability::{GFC1_FORMAT_TAG, GFTSPAN1_FORMAT_TAG, TraceabilityIndex};
use crate::spine_driver::{SpineBuildOutput, UnifiedDiagnostic, spine_build_source};
use crate::wire_contracts::{
    GFC1_VERSION, GiftInterfaceTuple, SpanRecord, SpanTable, WireError, decode_gfc1_envelope,
    decode_gfi1, decode_gftspan1, encode_gfc1_envelope, sha256_u64,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Stage identifier for wire bundle packaging and round-trip verification diagnostics.
pub const STAGE_WIRE_BUNDLE: &str = "stage6_wire_bundle";
const ERR_E_WIRE_ROUNDTRIP_FAILED: &str = "E-WIRE-ROUNDTRIP-FAILED";

/// Complete cryptographically verifiable binary wire bundle produced from a
/// 6-stage single-spine compilation of a `.gift` source module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpineWireBundle {
    pub build_output: SpineBuildOutput,
    pub gftspan1_bytes: Vec<u8>,
    pub gfi1_bytes: Vec<u8>,
    pub gfc1_bytes: Vec<u8>,
    pub roundtrip_verified: bool,
    pub mapped_symbols: usize,
}

impl SpineWireBundle {
    /// Re-decodes all three binary wire payloads (`GFTSPAN1`, `GFI1`, `GFC1`)
    /// and verifies byte-exact re-encoding equality and checksum integrity.
    pub fn verify_roundtrip(&self) -> bool {
        verify_wire_payloads_roundtrip(&self.gftspan1_bytes, &self.gfi1_bytes, &self.gfc1_bytes)
            .is_ok()
    }
}

/// Builds a deterministic bidirectional [`TraceabilityIndex`] for a single
/// `.gift` source file.
pub fn build_traceability_index(file_name: &str, source: &str) -> TraceabilityIndex {
    let mut files = BTreeMap::new();
    files.insert(file_name.to_string(), source.to_string());
    TraceabilityIndex::build_from_sources(&files)
}

/// Runs the 6-stage single-spine compiler (`spine_driver::spine_build_source`),
/// constructs bidirectional source/diagram/proof traceability via
/// `source_map_traceability`, packages the canonical `GFTSPAN1`, `GFI1`, and
/// `GFC1` binary wire contracts via `wire_contracts`, and performs byte-exact
/// in-memory round-trip verification before returning the [`SpineWireBundle`].
pub fn build_and_package_wire_bundle(
    crate_name: &str,
    file_name: &str,
    source: &str,
) -> Result<SpineWireBundle, Vec<UnifiedDiagnostic>> {
    // 1. Run all 6 mandatory single-spine stages (Stages 1-5 + Stage 6A Rust-0).
    let build_output = spine_build_source(crate_name, file_name, source)?;

    // 2. Build bidirectional Diagram <-> Source <-> Proof traceability index.
    let trace_index = build_traceability_index(file_name, source);
    let unique_symbols: BTreeSet<&str> = trace_index
        .entries
        .iter()
        .map(|entry| entry.symbol.as_str())
        .collect();
    let mapped_symbols = unique_symbols.len();

    // 3. Encode GFTSPAN1 canonical span table (sorted & deduplicated via BTreeSet).
    let span_table = build_span_table(&trace_index);
    let gftspan1_bytes = span_table.encode_gftspan1().map_err(|err| {
        vec![wire_roundtrip_diagnostic(
            file_name,
            format_wire_error(WIRE_MAGIC_GFTSPAN1, err),
        )]
    })?;

    // 4. Compute deterministic domain-separated hashes and encode GFC1 proof envelope.
    let ast_hash = compute_ast_hash(file_name, source);
    let sig_hash = compute_sig_hash(
        crate_name,
        &unique_symbols,
        &build_output.rust_artifact.lib_rs,
    );
    let effect_hash = compute_effect_hash(&build_output);

    let gfc1_payload = build_gfc1_certificate_payload(
        crate_name,
        file_name,
        &build_output,
        &trace_index,
        mapped_symbols,
        ast_hash,
        sig_hash,
        effect_hash,
    );
    let gfc1_bytes = encode_gfc1_envelope(GFC1_VERSION, &gfc1_payload).map_err(|err| {
        vec![wire_roundtrip_diagnostic(
            file_name,
            format_wire_error(WIRE_MAGIC_GFC1, err),
        )]
    })?;

    // 5. Bind GFI1 proof_hash directly to the canonical GFC1 payload and encode GFI1.
    let proof_hash = domain_sha256_u64(b"GFI1:PROOF\0", &gfc1_payload);
    let iface_tuple = GiftInterfaceTuple {
        module_name: crate_name.to_string(),
        ast_hash,
        sig_hash,
        effect_hash,
        proof_hash,
    };
    let gfi1_bytes = iface_tuple.encode_gfi1().map_err(|err| {
        vec![wire_roundtrip_diagnostic(
            file_name,
            format_wire_error(WIRE_MAGIC_GFI1, err),
        )]
    })?;

    // 6. Perform strict in-memory decode + byte-exact re-encode round-trip verification.
    let (decoded_spans, decoded_iface, decoded_gfc1) =
        verify_wire_payloads_roundtrip(&gftspan1_bytes, &gfi1_bytes, &gfc1_bytes)
            .map_err(|reason| vec![wire_roundtrip_diagnostic(file_name, reason)])?;

    let exact_match = decoded_spans == span_table
        && decoded_iface == iface_tuple
        && decoded_gfc1.version == GFC1_VERSION
        && decoded_gfc1.payload == gfc1_payload;

    if !exact_match {
        return Err(vec![wire_roundtrip_diagnostic(
            file_name,
            "decoded wire contract values diverged from encoded spine artifacts".to_string(),
        )]);
    }

    Ok(SpineWireBundle {
        build_output,
        gftspan1_bytes,
        gfi1_bytes,
        gfc1_bytes,
        roundtrip_verified: true,
        mapped_symbols,
    })
}

/// Converts a [`TraceabilityIndex`] into a deterministic, deduplicated `GFTSPAN1` [`SpanTable`].
fn build_span_table(trace_index: &TraceabilityIndex) -> SpanTable {
    let mut unique_records: BTreeSet<SpanRecord> = BTreeSet::new();
    let mut file_ids: BTreeMap<&str, u32> = BTreeMap::new();

    for entry in &trace_index.entries {
        let next_id = u32::try_from(file_ids.len()).unwrap_or(u32::MAX);
        let file_id = *file_ids
            .entry(entry.anchor.file.as_str())
            .or_insert(next_id);
        let record = SpanRecord {
            file_id,
            start_byte: u32::try_from(entry.anchor.start_byte).unwrap_or(u32::MAX),
            end_byte: u32::try_from(entry.anchor.end_byte).unwrap_or(u32::MAX),
            line: u32::try_from(entry.anchor.line).unwrap_or(u32::MAX),
            col: u32::try_from(entry.anchor.col).unwrap_or(u32::MAX),
        };
        unique_records.insert(record);
    }

    SpanTable::new(unique_records.into_iter().collect())
}

/// Computes a domain-separated 64-bit truncated SHA-256 digest over `domain || data`.
fn domain_sha256_u64(domain: &[u8], data: &[u8]) -> u64 {
    let mut buf = Vec::with_capacity(domain.len() + data.len());
    buf.extend_from_slice(domain);
    buf.extend_from_slice(data);
    sha256_u64(&buf)
}

fn compute_ast_hash(file_name: &str, source: &str) -> u64 {
    let mut buf = Vec::with_capacity(file_name.len() + source.len() + 1);
    buf.extend_from_slice(file_name.as_bytes());
    buf.push(0);
    buf.extend_from_slice(source.as_bytes());
    domain_sha256_u64(b"GFI1:AST\0", &buf)
}

fn compute_sig_hash(crate_name: &str, symbols: &BTreeSet<&str>, emitted_lib_rs: &str) -> u64 {
    let mut buf = Vec::new();
    buf.extend_from_slice(crate_name.as_bytes());
    buf.push(0);
    for sym in symbols {
        buf.extend_from_slice(sym.as_bytes());
        buf.push(b'\n');
    }
    buf.push(0);
    buf.extend_from_slice(emitted_lib_rs.as_bytes());
    domain_sha256_u64(b"GFI1:SIG\0", &buf)
}

fn compute_effect_hash(build_output: &SpineBuildOutput) -> u64 {
    let mut summary = String::new();
    let _ = writeln!(
        summary,
        "stages={}",
        build_output.check_report.stages_passed.join(",")
    );
    let _ = writeln!(
        summary,
        "modules={};exprs={};folded={};dead={};zero_alloc={};clones_elim={}",
        build_output.check_report.module_count,
        build_output.check_report.checked_expr_count,
        build_output.check_report.constants_folded,
        build_output.check_report.dead_stmts_removed,
        build_output.rust_artifact.hot_path_zero_alloc,
        build_output.rust_artifact.clones_eliminated,
    );
    domain_sha256_u64(b"GFI1:EFF\0", summary.as_bytes())
}

fn build_gfc1_certificate_payload(
    crate_name: &str,
    file_name: &str,
    build_output: &SpineBuildOutput,
    trace_index: &TraceabilityIndex,
    mapped_symbols: usize,
    ast_hash: u64,
    sig_hash: u64,
    effect_hash: u64,
) -> Vec<u8> {
    let proof_steps: BTreeSet<&str> = trace_index
        .entries
        .iter()
        .filter_map(|entry| entry.proof_step_id.as_deref())
        .collect();

    let mut payload = String::new();
    let _ = writeln!(payload, "format={GFC1_FORMAT_TAG}");
    let _ = writeln!(payload, "span_format={GFTSPAN1_FORMAT_TAG}");
    let _ = writeln!(payload, "crate={crate_name}");
    let _ = writeln!(payload, "file={file_name}");
    let _ = writeln!(
        payload,
        "stages_passed={}",
        build_output.check_report.stages_passed.join(",")
    );
    let _ = writeln!(
        payload,
        "wall2_designs_verified={}",
        build_output.check_report.wall2_designs_verified
    );
    let _ = writeln!(payload, "mapped_symbols={mapped_symbols}");
    let _ = writeln!(payload, "ast_hash={ast_hash:016x}");
    let _ = writeln!(payload, "sig_hash={sig_hash:016x}");
    let _ = writeln!(payload, "effect_hash={effect_hash:016x}");
    let _ = writeln!(payload, "proof_step_count={}", proof_steps.len());
    for step in proof_steps {
        let _ = writeln!(payload, "proof_step={step}");
    }
    payload.into_bytes()
}

/// Decodes all three binary wire contracts and verifies that re-encoding each
/// decoded structure reproduces the exact input byte slices.
fn verify_wire_payloads_roundtrip(
    gftspan1_bytes: &[u8],
    gfi1_bytes: &[u8],
    gfc1_bytes: &[u8],
) -> Result<
    (
        SpanTable,
        GiftInterfaceTuple,
        crate::wire_contracts::Gfc1Envelope,
    ),
    String,
> {
    let decoded_spans = decode_gftspan1(gftspan1_bytes)
        .map_err(|err| format_wire_error(WIRE_MAGIC_GFTSPAN1, err))?;
    let reencoded_spans = decoded_spans
        .encode_gftspan1()
        .map_err(|err| format_wire_error(WIRE_MAGIC_GFTSPAN1, err))?;
    if reencoded_spans != gftspan1_bytes {
        return Err("GFTSPAN1 re-encoded bytes did not match original wire payload".to_string());
    }

    let decoded_iface =
        decode_gfi1(gfi1_bytes).map_err(|err| format_wire_error(WIRE_MAGIC_GFI1, err))?;
    let reencoded_iface = decoded_iface
        .encode_gfi1()
        .map_err(|err| format_wire_error(WIRE_MAGIC_GFI1, err))?;
    if reencoded_iface != gfi1_bytes {
        return Err("GFI1 re-encoded bytes did not match original wire payload".to_string());
    }

    let decoded_gfc1 =
        decode_gfc1_envelope(gfc1_bytes).map_err(|err| format_wire_error(WIRE_MAGIC_GFC1, err))?;
    let reencoded_gfc1 = encode_gfc1_envelope(decoded_gfc1.version, &decoded_gfc1.payload)
        .map_err(|err| format_wire_error(WIRE_MAGIC_GFC1, err))?;
    if reencoded_gfc1 != gfc1_bytes {
        return Err("GFC1 re-encoded bytes did not match original wire payload".to_string());
    }

    Ok((decoded_spans, decoded_iface, decoded_gfc1))
}

fn format_wire_error(contract: &str, err: WireError) -> String {
    format!("{contract} wire verification failed: {err}")
}

fn wire_roundtrip_diagnostic(file_name: &str, reason: String) -> UnifiedDiagnostic {
    UnifiedDiagnostic {
        code: ERR_E_WIRE_ROUNDTRIP_FAILED.to_string(),
        stage: STAGE_WIRE_BUNDLE.to_string(),
        file: file_name.to_string(),
        line: 1,
        col: 1,
        message: reason,
        derivation: vec![
            "Stage 6 wire contract packaging (`GFTSPAN1`, `GFI1`, `GFC1`)".to_string(),
            "In-memory decode and byte-exact re-encode verification failed".to_string(),
        ],
        witness: None,
        fix_hint: "inspect wire contract encoding versions and FNV-1a64 checksum bounds"
            .to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ERR_E_PAT_NON_EXHAUSTIVE: &str = "E-PAT-NON-EXHAUSTIVE";
    const ERR_E_VER_NONNEG_VIOLATED: &str = "E-VER-NONNEG-VIOLATED";
    use crate::wire_contracts::{GFC1_MAGIC, GFI1_MAGIC, GFTSPAN1_MAGIC};

    const VALID_VAULT_SOURCE: &str = r#"
module ledger.vault;

fn compute_fee(amt: Int) -> Int {
    amt +? 1
}

design Vault {
    state from_bal: Int = 100;
    state to_bal: Int = 0;
    on Transfer(amt: Int) when from_bal >= amt {
        from_bal = from_bal -? amt;
        to_bal = to_bal +? amt;
    }
    spec conserves from_bal + to_bal;
}
"#;

    #[test]
    fn wire_bundle_emits_valid_magic_headers_for_all_three_contracts() {
        let bundle =
            build_and_package_wire_bundle("ledger_vault", "vault.gift", VALID_VAULT_SOURCE)
                .expect("valid single-spine program must produce wire bundle");

        assert!(bundle.roundtrip_verified);
        assert_eq!(bundle.build_output.check_report.wall2_designs_verified, 1);
        assert!(bundle.gftspan1_bytes.starts_with(GFTSPAN1_MAGIC));
        assert!(bundle.gfi1_bytes.starts_with(GFI1_MAGIC));
        assert!(bundle.gfc1_bytes.starts_with(GFC1_MAGIC));
        assert!(
            bundle
                .build_output
                .rust_artifact
                .lib_rs
                .contains("#![forbid(unsafe_code)]")
        );
    }

    #[test]
    fn wire_bundle_passes_byte_exact_roundtrip_and_detects_corruption() {
        let bundle =
            build_and_package_wire_bundle("ledger_vault", "vault.gift", VALID_VAULT_SOURCE)
                .expect("wire bundle packaging must succeed");

        assert!(bundle.roundtrip_verified);
        assert!(bundle.verify_roundtrip());

        let decoded_spans =
            decode_gftspan1(&bundle.gftspan1_bytes).expect("GFTSPAN1 bytes must decode cleanly");
        assert_eq!(
            decoded_spans
                .encode_gftspan1()
                .expect("GFTSPAN1 re-encode must succeed"),
            bundle.gftspan1_bytes
        );
        assert!(!decoded_spans.entries.is_empty());

        let decoded_iface =
            decode_gfi1(&bundle.gfi1_bytes).expect("GFI1 bytes must decode cleanly");
        assert_eq!(decoded_iface.module_name, "ledger_vault");
        assert_eq!(
            decoded_iface
                .encode_gfi1()
                .expect("GFI1 re-encode must succeed"),
            bundle.gfi1_bytes
        );

        let decoded_gfc1 =
            decode_gfc1_envelope(&bundle.gfc1_bytes).expect("GFC1 envelope must decode cleanly");
        assert_eq!(decoded_gfc1.version, GFC1_VERSION);
        assert_eq!(
            encode_gfc1_envelope(decoded_gfc1.version, &decoded_gfc1.payload)
                .expect("GFC1 re-encode must succeed"),
            bundle.gfc1_bytes
        );

        let mut corrupted_span_bundle = bundle.clone();
        let last_span_idx = corrupted_span_bundle.gftspan1_bytes.len() - 1;
        corrupted_span_bundle.gftspan1_bytes[last_span_idx] ^= 0x01;
        assert!(!corrupted_span_bundle.verify_roundtrip());

        let mut corrupted_gfi_bundle = bundle.clone();
        corrupted_gfi_bundle.gfi1_bytes[0] = b'X';
        assert!(!corrupted_gfi_bundle.verify_roundtrip());

        let mut corrupted_gfc_bundle = bundle;
        let last_gfc_idx = corrupted_gfc_bundle.gfc1_bytes.len() - 1;
        corrupted_gfc_bundle.gfc1_bytes[last_gfc_idx] ^= 0xff;
        assert!(!corrupted_gfc_bundle.verify_roundtrip());
    }

    #[test]
    fn wire_bundle_provides_bidirectional_symbol_and_proof_traceability() {
        let bundle =
            build_and_package_wire_bundle("ledger_vault", "vault.gift", VALID_VAULT_SOURCE)
                .expect("wire bundle packaging must succeed");

        // Expect module + fn + design + 2 states + on + spec mapped.
        assert!(bundle.mapped_symbols >= 6);

        let index = build_traceability_index("vault.gift", VALID_VAULT_SOURCE);
        let fn_entries = index.lookup_by_symbol("ledger::compute_fee");
        assert!(!fn_entries.is_empty());

        let design_entries = index.lookup_by_symbol("ledger::Vault");
        assert!(!design_entries.is_empty());

        let proof_step_id = design_entries[0]
            .proof_step_id
            .as_deref()
            .expect("design declaration must carry a GFC1 proof step ID");
        let by_proof = index.lookup_by_proof_step(proof_step_id);
        assert!(!by_proof.is_empty());

        let node_lookup = index
            .lookup_by_node("behavior_cfg", "cfg::fn::ledger::compute_fee")
            .expect("CFG diagram node for compute_fee must resolve");
        assert_eq!(node_lookup.anchor.file, "vault.gift");

        let decoded_spans =
            decode_gftspan1(&bundle.gftspan1_bytes).expect("GFTSPAN1 bytes must decode");
        let expected_line = u32::try_from(node_lookup.anchor.line).unwrap_or(u32::MAX);
        assert!(
            decoded_spans
                .entries
                .iter()
                .any(|rec| rec.line == expected_line),
            "decoded GFTSPAN1 table must contain the traced function declaration line"
        );
    }

    #[test]
    fn wire_bundle_rejects_invalid_gift_sources_with_diagnostics() {
        let bad_at_attr = "@pure fn broken() -> Int { 1 }";
        let at_diags = build_and_package_wire_bundle("bad_attr", "bad_attr.gift", bad_at_attr)
            .expect_err("@-attribute syntax must be rejected");
        assert!(!at_diags.is_empty());

        let bad_match = r#"
            type Kind = A | B | C;
            fn pick(k: Kind) -> Int {
                match k {
                    Kind.A => 1,
                    Kind.B => 2,
                }
            }
        "#;
        let match_diags = build_and_package_wire_bundle("bad_match", "bad_match.gift", bad_match)
            .expect_err("non-exhaustive match must be rejected");
        assert!(
            match_diags
                .iter()
                .any(|d| d.code == ERR_E_PAT_NON_EXHAUSTIVE)
        );

        let weak_vault = r#"
            design WeakVault {
                state from_bal: Int = 100;
                state to_bal: Int = 0;
                on Transfer(amt: Int) when amt >= 0 {
                    from_bal = from_bal -? amt;
                    to_bal = to_bal +? amt;
                }
                spec conserves from_bal + to_bal;
            }
        "#;
        let ver_diags = build_and_package_wire_bundle("weak_vault", "weak_vault.gift", weak_vault)
            .expect_err("leaking design must be rejected by Stage 5 verification");
        assert!(
            ver_diags
                .iter()
                .any(|d| d.code == ERR_E_VER_NONNEG_VIOLATED && d.witness.is_some())
        );
    }

    #[test]
    fn wire_bundle_is_bit_exact_deterministic_across_repeated_builds() {
        let first = build_and_package_wire_bundle("ledger_vault", "vault.gift", VALID_VAULT_SOURCE)
            .expect("first wire bundle build must succeed");
        let second =
            build_and_package_wire_bundle("ledger_vault", "vault.gift", VALID_VAULT_SOURCE)
                .expect("second wire bundle build must succeed");

        assert_eq!(first, second);
    }
}
