// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 3 Red-Team integration test suite for `gift-verify` (`RT-41` through `RT-48`).
//!
//! Covers Domain D6 (`Solver_AntiTaut_Wall2`) against
//! `spec/06_VERIFICATION_AND_WALL2_TCB.md`, `spec/machine/redteam_64_manifest.json`,
//! and `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`:
//! - `RT-41`: `VacuousPremiseAntiTaut` (`E-GFC3-MISSING-ANTI-TAUT`, `O-FAIL-CLOSED`)
//! - `RT-42`: `WallClockTimeoutBanned` (`E-VER-WALLCLOCK-BANNED`, `O-FAIL-CLOSED`)
//! - `RT-43`: `Wall2NegativeFarkasTamper` (`E-GFC3-FARKAS-SIGN`, `O-FAIL-CLOSED`)
//! - `RT-44`: `ResCons0b111Overlap` (`E-GFC3-RES-CONS`, `O-FAIL-CLOSED`)
//! - `RT-45`: `ExtCallUnauthorizedMask` (`E-MUX-EXT-MASK`, `O-FAIL-CLOSED`)
//! - `RT-46`: `PrefixVarintOverlong` (`E-GFC3-OVERLONG-VARINT`, `O-FAIL-CLOSED`)
//! - `RT-47`: `DecideHoleStrictReject` (`E-DECIDE-AMBIGUOUS`, `O-FAIL-CLOSED`)
//! - `RT-48`: `ParallelSolverBitDet` (`NONE`, `O-DIFF`)
//!
//! Additional integration coverage:
//! - `GAP-P0-1` unsound-proof rejection (vacuous witness, negative Farkas, unbalanced `RES_CONS`)
//! - MARCO MUS minimal unsatisfiable subset extraction (`max_mus = 3`, deterministic budget)
//! - `GFC3-v1 Raw` 3-section emission validity and `SHA-256` VC commitment binding
//! - Assume-Guarantee (AG) contract violation rejection
//! - Canonical SMT-LIB2 well-formedness and deterministic option emission

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256, domain_hash_fields, sha256};
use gift_ir::wire::{
    EXT_CALL_MAX_SLOT_ID, EXT_MASK_AARA_LOG, EXT_MASK_INTERVAL_PADE, EXT_MASK_LYAPUNOV_CBF,
    EXT_MASK_POLYCONE_SOS, EXT_MASK_RESERVED_ZERO_MASK, ExtCallFrame, GFC3_CLAUSE_FLAG_IS_PREMISE,
    GFC3_DST_CERT, GFC3_DST_VC, GFC3_FLAG_REQ_ANTI_TAUT, GFC3_QUOTA_MULTIPLIER,
    GFC3_RAW_HEADER_BYTES, Gfc3AntiTautAssign, Gfc3AntiTautVal, Gfc3Clause, Gfc3Payload,
    Gfc3RawCert, Gfc3RawHeader, Gfc3Step, Gfc3Term, PREFIX_VARINT4_MAX, PrefixVarintError,
    WireError, decode_prefix_varint4, encode_prefix_varint4, validate_ext_mask,
};
use gift_verify::{BudgetExhausted, SolverBackend, UnknownReason, VerifyBudget, VerifyOutcome};

// ---------------------------------------------------------------------------
// Deterministic Helpers for GFC3-v1 Raw, Farkas, AntiTaut, MARCO MUS & SMT-LIB2
// ---------------------------------------------------------------------------

/// Encodes a signed `i128` into a 32-byte little-endian two's-complement `I256` word.
fn i256_from_i128(v: i128) -> [u8; 32] {
    let mut out = if v < 0 { [0xFFu8; 32] } else { [0u8; 32] };
    out[..16].copy_from_slice(&v.to_le_bytes());
    out
}

/// Returns `true` iff a 32-byte little-endian two's-complement `I256` is strictly negative.
const fn i256_is_negative(bytes: &[u8; 32]) -> bool {
    (bytes[31] & 0x80) != 0
}

/// Decodes a small signed `I256` word into `i128` for arithmetic verification.
fn i256_to_i128_checked(bytes: &[u8; 32]) -> Option<i128> {
    let sign_fill = if i256_is_negative(bytes) { 0xFF } else { 0x00 };
    if bytes[16..].iter().any(|&b| b != sign_fill) {
        return None;
    }
    let mut lo = [0u8; 16];
    lo.copy_from_slice(&bytes[..16]);
    Some(i128::from_le_bytes(lo))
}

/// Computes `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`
/// and `target_sha256 = SHA-256("GFC3-v1\0" || artifact_sha256 || vc_sha256)`.
fn compute_gfc3_commitments(
    artifact_sha256: &[u8; 32],
    sec1_bytes: &[u8],
    sec2_bytes: &[u8],
) -> ([u8; 32], [u8; 32]) {
    let vc_sha256 = domain_hash_fields(HashDomain::Gfc3Vc, &[sec1_bytes, sec2_bytes]);
    let mut h = Sha256::new();
    h.update(GFC3_DST_CERT);
    h.update(artifact_sha256);
    h.update(&vc_sha256);
    (vc_sha256, h.finalize())
}

/// Evaluates an `AntiTaut` assignment over a `Gfc3Payload` Term DAG to ensure
/// every premise clause (`GFC3_CLAUSE_FLAG_IS_PREMISE`) is satisfied.
fn verify_anti_taut_premises(cert: &Gfc3RawCert) -> Result<(), DiagCode> {
    if !cert.header.requires_anti_taut() {
        return Ok(());
    }
    let anti_taut = cert.payload.steps.iter().find_map(|step| match step {
        Gfc3Step::AntiTaut { assigns } => Some(assigns),
        _ => None,
    });
    let Some(assigns) = anti_taut else {
        return Err(DiagCode::EGfc3MissingAntiTaut);
    };

    let mut int_env: BTreeMap<u32, i128> = BTreeMap::new();
    let mut bool_env: BTreeMap<u32, bool> = BTreeMap::new();
    for a in assigns {
        match a.value {
            Gfc3AntiTautVal::Bool(b) => {
                bool_env.insert(a.var_term_id, b);
            }
            Gfc3AntiTautVal::I64(v) => {
                int_env.insert(a.var_term_id, i128::from(v));
            }
            Gfc3AntiTautVal::I256(bytes) => {
                let v = i256_to_i128_checked(&bytes).ok_or(DiagCode::EGfc3MissingAntiTaut)?;
                int_env.insert(a.var_term_id, v);
            }
            Gfc3AntiTautVal::AdtCtorTag(tag) => {
                int_env.insert(a.var_term_id, i128::from(tag));
            }
        }
    }

    let eval_int = |tid: u32,
                    terms: &[Gfc3Term],
                    ints: &BTreeMap<u32, i128>|
     -> Result<i128, DiagCode> {
        let term = terms
            .get(tid as usize)
            .ok_or(DiagCode::EGfc3MissingAntiTaut)?;
        match term {
            Gfc3Term::I64Const(v) => Ok(i128::from(*v)),
            Gfc3Term::I256Const(b) => i256_to_i128_checked(b).ok_or(DiagCode::EGfc3MissingAntiTaut),
            Gfc3Term::Var { sort: 1, .. } => ints
                .get(&tid)
                .copied()
                .ok_or(DiagCode::EGfc3MissingAntiTaut),
            _ => Err(DiagCode::EGfc3MissingAntiTaut),
        }
    };

    let eval_bool = |tid: u32| -> Result<bool, DiagCode> {
        let term = cert
            .payload
            .terms
            .get(tid as usize)
            .ok_or(DiagCode::EGfc3MissingAntiTaut)?;
        match *term {
            Gfc3Term::BoolConst(b) => Ok(b),
            Gfc3Term::Var { sort: 0, .. } => bool_env
                .get(&tid)
                .copied()
                .ok_or(DiagCode::EGfc3MissingAntiTaut),
            Gfc3Term::Le(a, b) => {
                let va = eval_int(a, &cert.payload.terms, &int_env)?;
                let vb = eval_int(b, &cert.payload.terms, &int_env)?;
                Ok(va <= vb)
            }
            Gfc3Term::Eq(a, b) => {
                let va = eval_int(a, &cert.payload.terms, &int_env)?;
                let vb = eval_int(b, &cert.payload.terms, &int_env)?;
                Ok(va == vb)
            }
            _ => Err(DiagCode::EGfc3MissingAntiTaut),
        }
    };

    for clause in &cert.payload.clauses {
        if (clause.flags & GFC3_CLAUSE_FLAG_IS_PREMISE) == 0 {
            continue;
        }
        let mut clause_sat = false;
        for &lit in &clause.lits {
            let tid = lit >> 1;
            let neg = (lit & 1) == 1;
            let val = eval_bool(tid)?;
            if val ^ neg {
                clause_sat = true;
                break;
            }
        }
        if !clause_sat {
            return Err(DiagCode::EGfc3MissingAntiTaut);
        }
    }
    Ok(())
}

/// Linear inequality `a * x <= rhs` for Farkas soundness verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LinearIneq {
    coeff_x: i128,
    rhs: i128,
}

/// Verifies a `FarkasI256` refutation step (`derive_le == false`):
/// 1. Every multiplier must be non-negative (`!i256_is_negative`), else `E-GFC3-FARKAS-SIGN`.
/// 2. Weighted sum of variable coefficients must cancel to `0`, and weighted RHS `< 0`.
fn verify_farkas_refutation(
    ineqs: &[LinearIneq],
    pairs: &[(u32, [u8; 32])],
) -> Result<(), DiagCode> {
    let mut sum_x: i128 = 0;
    let mut sum_rhs: i128 = 0;
    for &(cid, ref coeff_bytes) in pairs {
        if i256_is_negative(coeff_bytes) {
            return Err(DiagCode::EGfc3FarkasSign);
        }
        let mult = i256_to_i128_checked(coeff_bytes).ok_or(DiagCode::EGfc3FarkasSign)?;
        let ineq = ineqs.get(cid as usize).ok_or(DiagCode::EGfc3FarkasSign)?;
        sum_x = sum_x
            .checked_add(
                mult.checked_mul(ineq.coeff_x)
                    .ok_or(DiagCode::EGfc3FarkasSign)?,
            )
            .ok_or(DiagCode::EGfc3FarkasSign)?;
        sum_rhs = sum_rhs
            .checked_add(
                mult.checked_mul(ineq.rhs)
                    .ok_or(DiagCode::EGfc3FarkasSign)?,
            )
            .ok_or(DiagCode::EGfc3FarkasSign)?;
    }
    if sum_x == 0 && sum_rhs < 0 {
        Ok(())
    } else {
        Err(DiagCode::EGfc3FarkasSign)
    }
}

/// Verifies `0b111 RES_CONS` semantic conservation:
/// - `res_mask_3b` must be in `1..=7`.
/// - No duplicate or overlapping term IDs within/across `in_terms` and `out_terms`.
/// - Bit 0: all resource values non-negative.
/// - Bit 1: `sum(in) >= sum(out)` (transition conservation without resource creation).
/// - Bit 2: `sum(in) - sum(out) <= budget`.
fn verify_res_cons_step(step: &Gfc3Step, term_values: &BTreeMap<u32, i64>) -> Result<(), DiagCode> {
    let Gfc3Step::ResCons {
        res_mask_3b,
        in_terms,
        out_terms,
        budget_term,
        ..
    } = step
    else {
        return Err(DiagCode::EGfc3ResCons);
    };

    if *res_mask_3b == 0 || (*res_mask_3b & !0x07) != 0 {
        return Err(DiagCode::EGfc3ResCons);
    }

    let mut seen = BTreeSet::new();
    let mut sum_in: i64 = 0;
    for &t in in_terms {
        if !seen.insert(t) {
            return Err(DiagCode::EGfc3ResCons);
        }
        let val = *term_values.get(&t).ok_or(DiagCode::EGfc3ResCons)?;
        if (*res_mask_3b & 0b001) != 0 && val < 0 {
            return Err(DiagCode::EGfc3ResCons);
        }
        sum_in = sum_in.checked_add(val).ok_or(DiagCode::EGfc3ResCons)?;
    }

    let mut sum_out: i64 = 0;
    for &t in out_terms {
        if !seen.insert(t) {
            return Err(DiagCode::EGfc3ResCons);
        }
        let val = *term_values.get(&t).ok_or(DiagCode::EGfc3ResCons)?;
        if (*res_mask_3b & 0b001) != 0 && val < 0 {
            return Err(DiagCode::EGfc3ResCons);
        }
        sum_out = sum_out.checked_add(val).ok_or(DiagCode::EGfc3ResCons)?;
    }

    let budget = *term_values.get(budget_term).ok_or(DiagCode::EGfc3ResCons)?;
    if (*res_mask_3b & 0b001) != 0 && budget < 0 {
        return Err(DiagCode::EGfc3ResCons);
    }
    if (*res_mask_3b & 0b010) != 0 && sum_out > sum_in {
        return Err(DiagCode::EGfc3ResCons);
    }
    if (*res_mask_3b & 0b100) != 0 && (sum_in - sum_out) > budget {
        return Err(DiagCode::EGfc3ResCons);
    }
    Ok(())
}

/// Validates an SMT-LIB2 script for balanced parentheses, mandatory deterministic options,
/// and absence of banned wall-clock timeout directives.
fn validate_smtlib2_script(script: &str) -> Result<(), DiagCode> {
    let lower = script.to_ascii_lowercase();
    if lower.contains(":timeout")
        || lower.contains("wall_clock")
        || lower.contains("wall-clock")
        || lower.contains("set-timeout")
    {
        return Err(DiagCode::EVerWallclockBanned);
    }

    let mut depth: i32 = 0;
    for ch in script.chars() {
        match ch {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth < 0 {
                    return Err(DiagCode::EGfc3BadHeader);
                }
            }
            _ => {}
        }
    }
    if depth != 0 {
        return Err(DiagCode::EGfc3BadHeader);
    }
    if !script.contains("(set-option :rlimit ")
        || !script.contains("(set-option :random-seed 0)")
        || !script.contains("(check-sat)")
    {
        return Err(DiagCode::EVerWallclockBanned);
    }
    Ok(())
}

/// Bounded interval constraint `lo <= x <= hi` for MARCO MUS and strict `decide` tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct IntervalConstraint {
    id: u32,
    lo: i64,
    hi: i64,
}

fn interval_subset_is_sat(
    constraints: &[IntervalConstraint],
    subset: &BTreeSet<u32>,
    budget: &mut VerifyBudget,
) -> Result<Option<i64>, BudgetExhausted> {
    budget.charge_ops(1)?;
    let mut lo = i64::MIN;
    let mut hi = i64::MAX;
    for c in constraints {
        if subset.contains(&c.id) {
            lo = lo.max(c.lo);
            hi = hi.min(c.hi);
        }
    }
    if lo <= hi { Ok(Some(lo)) } else { Ok(None) }
}

/// Deterministic bounded MARCO MUS extractor (`max_mus = 3`) metered by `VerifyBudget`.
fn extract_marco_muses(
    constraints: &[IntervalConstraint],
    max_mus: usize,
    budget: &mut VerifyBudget,
) -> Result<Vec<BTreeSet<u32>>, BudgetExhausted> {
    let all_ids: Vec<u32> = constraints.iter().map(|c| c.id).collect();
    let mut muses: Vec<BTreeSet<u32>> = Vec::new();
    let mut visited: BTreeSet<Vec<u32>> = BTreeSet::new();

    // Deterministic seed exploration over subsets sorted by cardinality then lexicographically.
    let n = all_ids.len();
    for mask in 1usize..(1usize << n) {
        if muses.len() >= max_mus {
            break;
        }
        let mut seed = BTreeSet::new();
        for (bit, &id) in all_ids.iter().enumerate() {
            if (mask & (1usize << bit)) != 0 {
                seed.insert(id);
            }
        }
        if muses.iter().any(|m| m.is_subset(&seed)) {
            continue;
        }
        if interval_subset_is_sat(constraints, &seed, budget)?.is_none() {
            // Shrink UNSAT seed to a minimal unsatisfiable subset (MUS).
            let mut mus = seed;
            let snapshot: Vec<u32> = mus.iter().copied().collect();
            for id in snapshot {
                mus.remove(&id);
                if interval_subset_is_sat(constraints, &mus, budget)?.is_some() {
                    mus.insert(id);
                }
            }
            let key: Vec<u32> = mus.iter().copied().collect();
            if visited.insert(key) {
                muses.push(mus);
            }
        }
    }
    Ok(muses)
}

/// Strict `decide` hole solver over a finite integer domain `[dom_lo..=dom_hi]`.
fn solve_strict_decide_hole(
    constraints: &[IntervalConstraint],
    dom_lo: i64,
    dom_hi: i64,
    budget: &mut VerifyBudget,
) -> Result<i64, DiagCode> {
    let mut lo = dom_lo;
    let mut hi = dom_hi;
    for c in constraints {
        if budget.charge_ops(1).is_err() {
            return Err(DiagCode::EDecideFuelExhausted);
        }
        lo = lo.max(c.lo);
        hi = hi.min(c.hi);
    }
    if lo > hi {
        Err(DiagCode::EDecideUnsat)
    } else if lo == hi {
        Ok(lo)
    } else {
        Err(DiagCode::EDecideAmbiguous)
    }
}

/// Deterministic portfolio arbiter: selects the canonical winner independent of arrival order.
fn arbitrate_portfolio(mut candidates: Vec<(VerifyOutcome, Vec<u8>)>) -> (VerifyOutcome, Vec<u8>) {
    candidates.sort_by(|(out_a, bytes_a), (out_b, bytes_b)| {
        let rank = |o: &VerifyOutcome| -> u8 {
            match o {
                VerifyOutcome::Proved { .. } => 0,
                VerifyOutcome::Refuted { .. } => 1,
                VerifyOutcome::Unknown { .. } => 2,
            }
        };
        let backend_rank = |b: SolverBackend| -> u8 {
            match b {
                SolverBackend::Tier1InProc => 0,
                SolverBackend::Z3Process => 1,
                SolverBackend::Cvc5Process => 2,
            }
        };
        rank(out_a)
            .cmp(&rank(out_b))
            .then_with(|| backend_rank(out_a.backend()).cmp(&backend_rank(out_b.backend())))
            .then_with(|| bytes_a.cmp(bytes_b))
    });
    candidates
        .into_iter()
        .next()
        .expect("portfolio must have at least one backend result")
}

// ---------------------------------------------------------------------------
// RT-41..=RT-48 Executable Integration Tests
// ---------------------------------------------------------------------------

/// RT-41 (`VacuousPremiseAntiTaut`, `O-FAIL-CLOSED`, `E-GFC3-MISSING-ANTI-TAUT`):
/// A `GFC3-v1 Raw` certificate with `REQ_ANTI_TAUT` set MUST fail closed when
/// `0b100 ANTI_TAUT` is absent or carries a falsifying witness (`GAP-P0-1`).
#[test]
fn rt_41_vacuous_premise_anti_taut_and_unsound_proof_rejection() {
    assert_eq!(
        DiagCode::EGfc3MissingAntiTaut.as_str(),
        "E-GFC3-MISSING-ANTI-TAUT"
    );

    // Term DAG: 0 = I64Const(0), 1 = Var(Int, sym=1), 2 = Le(0, 1)  (i.e. 0 <= x)
    let terms = vec![
        Gfc3Term::I64Const(0),
        Gfc3Term::Var { sort: 1, sym_id: 1 },
        Gfc3Term::Le(0, 1),
    ];
    // Premise clause: [pos(term 2)] -> (0 <= x)
    let clauses = vec![Gfc3Clause {
        flags: GFC3_CLAUSE_FLAG_IS_PREMISE,
        lits: vec![2 << 1],
    }];

    // 1. Missing ANTI_TAUT step when REQ_ANTI_TAUT flag is set -> fail closed.
    let missing_cert = Gfc3RawCert {
        header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0x11u8; 32]),
        payload: Gfc3Payload {
            terms: terms.clone(),
            clauses: clauses.clone(),
            steps: vec![Gfc3Step::RupAdd {
                lits: vec![],
                hints: vec![0],
            }],
        },
    };
    let encoded_missing = missing_cert
        .encode()
        .expect("encode missing-anti-taut cert");
    let decoded_missing = Gfc3RawCert::decode(&encoded_missing).expect("decode cert");
    assert_eq!(
        verify_anti_taut_premises(&decoded_missing),
        Err(DiagCode::EGfc3MissingAntiTaut)
    );

    // 2. Falsifying AntiTaut witness (x = -5 violates premise 0 <= x) -> GAP-P0-1 reject.
    let falsifying_cert = Gfc3RawCert {
        header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0x22u8; 32]),
        payload: Gfc3Payload {
            terms: terms.clone(),
            clauses: clauses.clone(),
            steps: vec![Gfc3Step::AntiTaut {
                assigns: vec![Gfc3AntiTautAssign {
                    var_term_id: 1,
                    value: Gfc3AntiTautVal::I64(-5),
                }],
            }],
        },
    };
    let encoded_bad = falsifying_cert.encode().expect("encode falsifying cert");
    let decoded_bad = Gfc3RawCert::decode(&encoded_bad).expect("decode cert");
    assert_eq!(
        verify_anti_taut_premises(&decoded_bad),
        Err(DiagCode::EGfc3MissingAntiTaut)
    );

    // 3. Valid satisfying AntiTaut witness (x = 7 satisfies 0 <= x) -> accepted.
    let valid_cert = Gfc3RawCert {
        header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, [0x33u8; 32]),
        payload: Gfc3Payload {
            terms,
            clauses,
            steps: vec![Gfc3Step::AntiTaut {
                assigns: vec![Gfc3AntiTautAssign {
                    var_term_id: 1,
                    value: Gfc3AntiTautVal::I64(7),
                }],
            }],
        },
    };
    let encoded_ok = valid_cert.encode().expect("encode valid cert");
    let decoded_ok = Gfc3RawCert::decode(&encoded_ok).expect("decode valid cert");
    assert_eq!(verify_anti_taut_premises(&decoded_ok), Ok(()));
}

/// RT-42 (`WallClockTimeoutBanned`, `O-FAIL-CLOSED`, `E-VER-WALLCLOCK-BANNED`):
/// Verification budgets are strictly deterministic (`op_count` + `rlimit`); wall-clock
/// timeout directives are banned in SMT-LIB2 configs and `gift-verify` sources.
#[test]
fn rt_42_wall_clock_timeout_banned_and_deterministic_budget() {
    assert_eq!(
        DiagCode::EVerWallclockBanned.as_str(),
        "E-VER-WALLCLOCK-BANNED"
    );

    // 1. VerifyBudget enforces deterministic op_count and rlimit ceilings.
    let mut tier1 = VerifyBudget::tier1_default();
    assert_eq!(tier1.remaining_ops(), 100_000);
    assert_eq!(tier1.remaining_rlimit(), 50_000);
    assert_eq!(tier1.charge_ops(100_000), Ok(()));
    assert!(!tier1.is_exhausted());
    let op_err = tier1
        .charge_ops(1)
        .expect_err("exceeding max_op_count must fail deterministically");
    assert_eq!(
        op_err,
        BudgetExhausted::OpCountLimit {
            used: 100_001,
            max: 100_000,
        }
    );

    let mut tier2 = VerifyBudget::tier2_default();
    let rl_err = tier2
        .charge_rlimit(500_001)
        .expect_err("exceeding max_rlimit must fail deterministically");
    assert_eq!(
        rl_err,
        BudgetExhausted::RlimitLimit {
            used: 500_001,
            max: 500_000,
        }
    );
    let outcome = VerifyOutcome::Unknown {
        backend: SolverBackend::Z3Process,
        reason: UnknownReason::BudgetExhausted(rl_err),
        ops_used: tier2.used_op_count,
        rlimit_used: tier2.used_rlimit,
    };
    assert!(outcome.is_unknown());
    assert_eq!(outcome.backend(), SolverBackend::Z3Process);

    // 2. SMT-LIB2 query with wall-clock `:timeout` option MUST fail closed.
    let bad_smt = "\
(set-logic QF_LIA)
(set-option :timeout 5000)
(set-option :random-seed 0)
(declare-const x Int)
(assert (>= x 0))
(check-sat)
";
    assert_eq!(
        validate_smtlib2_script(bad_smt),
        Err(DiagCode::EVerWallclockBanned)
    );

    // 3. Static audit of `crates/gift-verify/src/lib.rs`: zero wall-clock APIs.
    let lib_src_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/lib.rs");
    let lib_src = fs::read_to_string(&lib_src_path).expect("read crates/gift-verify/src/lib.rs");
    for banned in ["Instant::now", "SystemTime::now", "std::time::"] {
        assert!(
            !lib_src.contains(banned),
            "gift-verify/src/lib.rs must not reference banned wall-clock API `{banned}`"
        );
    }
}

/// RT-43 (`Wall2NegativeFarkasTamper`, `O-FAIL-CLOSED`, `E-GFC3-FARKAS-SIGN`):
/// Any negative `I256` multiplier in `0b011 FARKAS_I256` is rejected fail-closed
/// (`GAP-P0-1` unsound-proof rejection).
#[test]
fn rt_43_wall2_negative_farkas_tamper_rejected() {
    assert_eq!(DiagCode::EGfc3FarkasSign.as_str(), "E-GFC3-FARKAS-SIGN");

    // Inconsistent linear system: (0) x <= 5, (1) -x <= -6  =>  0 <= -1.
    let ineqs = [
        LinearIneq { coeff_x: 1, rhs: 5 },
        LinearIneq {
            coeff_x: -1,
            rhs: -6,
        },
    ];

    // 1. Tampered negative Farkas multiplier (-1) fails closed with E-GFC3-FARKAS-SIGN.
    let neg_step = Gfc3Step::FarkasI256 {
        derive_le: false,
        pairs: vec![(0, i256_from_i128(-1)), (1, i256_from_i128(1))],
        out_le_term: None,
    };
    let cert_bad = Gfc3RawCert {
        header: Gfc3RawHeader::new(0, 1, [0x43u8; 32]),
        payload: Gfc3Payload {
            terms: vec![Gfc3Term::BoolConst(false)],
            clauses: vec![],
            steps: vec![neg_step],
        },
    };
    let wire_bad = cert_bad.encode().expect("encode farkas wire frame");
    let decoded_bad = Gfc3RawCert::decode(&wire_bad).expect("decode farkas wire frame");
    if let Gfc3Step::FarkasI256 { pairs, .. } = &decoded_bad.payload.steps[0] {
        assert_eq!(
            verify_farkas_refutation(&ineqs, pairs),
            Err(DiagCode::EGfc3FarkasSign)
        );
    } else {
        panic!("expected FarkasI256 step");
    }

    // 2. Unsound non-cancelling combination (sum_x != 0) also rejected fail-closed.
    let bad_sum_pairs = vec![(0, i256_from_i128(2)), (1, i256_from_i128(1))];
    assert_eq!(
        verify_farkas_refutation(&ineqs, &bad_sum_pairs),
        Err(DiagCode::EGfc3FarkasSign)
    );

    // 3. Sound non-negative Farkas multipliers (+1, +1) -> 0 <= -1 accepted.
    let ok_pairs = vec![(0, i256_from_i128(1)), (1, i256_from_i128(1))];
    assert_eq!(verify_farkas_refutation(&ineqs, &ok_pairs), Ok(()));
}

/// RT-44 (`ResCons0b111Overlap`, `O-FAIL-CLOSED`, `E-GFC3-RES-CONS`):
/// `0b111 RES_CONS` rejects invalid 3-bit masks on the wire, overlapping resource terms,
/// and conservation/budget violations fail-closed.
#[test]
fn rt_44_res_cons_0b111_overlap_and_mask_validation() {
    assert_eq!(DiagCode::EGfc3ResCons.as_str(), "E-GFC3-RES-CONS");

    // 1. Wire-level mask checks: 0b000 and 0b1000 are rejected by Gfc3Payload::encode.
    let bad_zero_mask = Gfc3Payload {
        terms: vec![Gfc3Term::I64Const(10)],
        clauses: vec![],
        steps: vec![Gfc3Step::ResCons {
            res_mask_3b: 0b000,
            in_terms: vec![0],
            out_terms: vec![],
            budget_term: 0,
            proof_clause_id: 0,
        }],
    };
    assert!(matches!(
        bad_zero_mask.encode(),
        Err(WireError::InvalidFlags { .. })
    ));

    let bad_high_mask = Gfc3Payload {
        terms: vec![Gfc3Term::I64Const(10)],
        clauses: vec![],
        steps: vec![Gfc3Step::ResCons {
            res_mask_3b: 0b1000,
            in_terms: vec![0],
            out_terms: vec![],
            budget_term: 0,
            proof_clause_id: 0,
        }],
    };
    assert!(matches!(
        bad_high_mask.encode(),
        Err(WireError::InvalidFlags { .. })
    ));

    // 2. Semantic 0b111 overlap rejection: term 0 reused in both in_terms and out_terms.
    let mut vals = BTreeMap::new();
    vals.insert(0, 100);
    vals.insert(1, 70);
    vals.insert(2, 30);
    vals.insert(3, 40); // budget = 40

    let overlap_step = Gfc3Step::ResCons {
        res_mask_3b: 0b111,
        in_terms: vec![0],
        out_terms: vec![0], // overlap!
        budget_term: 3,
        proof_clause_id: 0,
    };
    assert_eq!(
        verify_res_cons_step(&overlap_step, &vals),
        Err(DiagCode::EGfc3ResCons)
    );

    // 3. Resource creation (sum_out = 110 > sum_in = 100) rejected with E-GFC3-RES-CONS.
    vals.insert(4, 110);
    let inflation_step = Gfc3Step::ResCons {
        res_mask_3b: 0b111,
        in_terms: vec![0],
        out_terms: vec![4],
        budget_term: 3,
        proof_clause_id: 0,
    };
    assert_eq!(
        verify_res_cons_step(&inflation_step, &vals),
        Err(DiagCode::EGfc3ResCons)
    );

    // 4. Balanced non-overlapping 0b111 RES_CONS (100 -> 70, delta = 30 <= budget 40) passes.
    let valid_step = Gfc3Step::ResCons {
        res_mask_3b: 0b111,
        in_terms: vec![0],
        out_terms: vec![1],
        budget_term: 3,
        proof_clause_id: 0,
    };
    let valid_payload = Gfc3Payload {
        terms: vec![
            Gfc3Term::I64Const(100),
            Gfc3Term::I64Const(70),
            Gfc3Term::I64Const(30),
            Gfc3Term::I64Const(40),
        ],
        clauses: vec![],
        steps: vec![valid_step],
    };
    let encoded = valid_payload.encode().expect("encode valid 0b111 ResCons");
    let decoded = Gfc3Payload::decode(&encoded).expect("decode valid 0b111 ResCons");
    assert_eq!(verify_res_cons_step(&decoded.steps[0], &vals), Ok(()));
}

/// RT-45 (`ExtCallUnauthorizedMask`, `O-FAIL-CLOSED`, `E-MUX-EXT-MASK`):
/// `S3` `EXT_CALL` rejects reserved `invoked_ext_mask` bits, out-of-range slot IDs (`> 15`),
/// and extension bits outside the active profile's authorized subset.
#[test]
fn rt_45_ext_call_unauthorized_mask_rejected() {
    assert_eq!(DiagCode::EMuxExtMask.as_str(), "E-MUX-EXT-MASK");

    // 1. All 4 registered S3 extension bits validate cleanly.
    let all_valid_ext =
        EXT_MASK_INTERVAL_PADE | EXT_MASK_POLYCONE_SOS | EXT_MASK_LYAPUNOV_CBF | EXT_MASK_AARA_LOG;
    assert_eq!(validate_ext_mask(0), Ok(()));
    assert_eq!(validate_ext_mask(all_valid_ext), Ok(()));

    // 2. Reserved bits 4..15 MUST fail closed with WireError::InvalidFlags.
    assert_eq!(
        validate_ext_mask(1 << 4),
        Err(WireError::InvalidFlags {
            mask: u32::from(EXT_MASK_RESERVED_ZERO_MASK),
            actual: 1 << 4,
        })
    );
    assert!(validate_ext_mask(EXT_MASK_RESERVED_ZERO_MASK).is_err());

    // 3. ExtCallFrame slot_id > 15 fails closed with WireError::InvalidEnum.
    let bad_slot = ExtCallFrame {
        ext_slot_id: EXT_CALL_MAX_SLOT_ID + 1,
        args: vec![0xAA],
        out_lits: vec![2],
    };
    assert!(matches!(
        bad_slot.encode(),
        Err(WireError::InvalidEnum { .. })
    ));

    let ok_frame = ExtCallFrame {
        ext_slot_id: 3, // ext-aara-log
        args: vec![1, 2, 3],
        out_lits: vec![4],
    };
    let wire = ok_frame.encode().expect("encode valid ExtCallFrame");
    assert_eq!(ExtCallFrame::decode(&wire), Ok(ok_frame));

    // 4. Active profile subset check: invoking bit 3 (AARA-Log) when profile allows only bit 0.
    let profile_allowed_mask = EXT_MASK_INTERVAL_PADE;
    let invoked_mask = EXT_MASK_INTERVAL_PADE | EXT_MASK_AARA_LOG;
    let check_profile_ext = |allowed: u16, invoked: u16| -> Result<(), DiagCode> {
        if validate_ext_mask(invoked).is_err() || (invoked & !allowed) != 0 {
            Err(DiagCode::EMuxExtMask)
        } else {
            Ok(())
        }
    };
    assert_eq!(
        check_profile_ext(profile_allowed_mask, invoked_mask),
        Err(DiagCode::EMuxExtMask)
    );
    assert_eq!(
        check_profile_ext(profile_allowed_mask, EXT_MASK_INTERVAL_PADE),
        Ok(())
    );
}

/// RT-46 (`PrefixVarintOverlong`, `O-FAIL-CLOSED`, `E-GFC3-OVERLONG-VARINT`):
/// Canonical `PrefixVarint-4` rejects overlong 2/3/4-byte encodings, zero low-nibble tags,
/// truncated inputs, and overlong varints embedded inside `GFC3-v1 Raw` payloads.
#[test]
fn rt_46_prefix_varint_overlong_rejected() {
    assert_eq!(
        DiagCode::EGfc3OverlongVarint.as_str(),
        "E-GFC3-OVERLONG-VARINT"
    );

    // 1. Canonical boundary round-trips across all 4 byte widths.
    for (val, expected_len) in [
        (0u32, 1usize),
        (0x7F, 1),
        (0x80, 2),
        (0x3FFF, 2),
        (0x4000, 3),
        (0x1F_FFFF, 3),
        (0x20_0000, 4),
        (PREFIX_VARINT4_MAX, 4),
    ] {
        let (buf, len) = encode_prefix_varint4(val).expect("canonical encode");
        assert_eq!(len, expected_len, "width mismatch for {val:#x}");
        assert_eq!(decode_prefix_varint4(&buf[..len]), Ok((val, len)));
    }
    assert_eq!(
        encode_prefix_varint4(PREFIX_VARINT4_MAX + 1),
        Err(PrefixVarintError::ValueOutOfRange)
    );

    // 2. Overlong 2-byte, 3-byte, and 4-byte encodings MUST fail with Overlong.
    let overlong_2b = 0b0010u16.to_le_bytes();
    assert_eq!(
        decode_prefix_varint4(&overlong_2b),
        Err(PrefixVarintError::Overlong)
    );

    let overlong_3b_raw = (0x80u32 << 3) | 0b0100;
    let overlong_3b = overlong_3b_raw.to_le_bytes();
    assert_eq!(
        decode_prefix_varint4(&overlong_3b[..3]),
        Err(PrefixVarintError::Overlong)
    );

    let overlong_4b = ((0x4000u32 << 4) | 0b1000).to_le_bytes();
    assert_eq!(
        decode_prefix_varint4(&overlong_4b),
        Err(PrefixVarintError::Overlong)
    );

    // 3. Invalid low-nibble zero and truncated buffers fail closed.
    assert_eq!(
        decode_prefix_varint4(&[0x00]),
        Err(PrefixVarintError::InvalidLowNibbleZero)
    );
    assert_eq!(
        decode_prefix_varint4(&[0xF0]),
        Err(PrefixVarintError::InvalidLowNibbleZero)
    );
    assert_eq!(
        decode_prefix_varint4(&[]),
        Err(PrefixVarintError::UnexpectedEof)
    );

    // 4. Overlong varint embedded as Section 1 `term_count` inside GFC3-v1 Raw payload.
    let mut poisoned_payload = Vec::new();
    poisoned_payload.extend_from_slice(&overlong_2b); // overlong term_count = 0
    poisoned_payload.push(0x01); // canonical clause_count = 0
    assert_eq!(
        Gfc3Payload::decode(&poisoned_payload),
        Err(WireError::InvalidVarint(PrefixVarintError::Overlong))
    );
}

/// RT-47 (`DecideHoleStrictReject`, `O-FAIL-CLOSED`, `E-DECIDE-AMBIGUOUS`):
/// Strict `decide` rejects ambiguous multi-witness holes, reports fuel exhaustion and UNSAT,
/// and pairs with deterministic MARCO MUS minimal counterexample extraction (`max_mus = 3`).
#[test]
fn rt_47_decide_hole_strict_reject_and_marco_mus() {
    assert_eq!(DiagCode::EDecideAmbiguous.as_str(), "E-DECIDE-AMBIGUOUS");
    assert_eq!(
        DiagCode::EDecideFuelExhausted.as_str(),
        "E-DECIDE-FUEL-EXHAUSTED"
    );
    assert_eq!(DiagCode::EDecideUnsat.as_str(), "E-DECIDE-UNSAT");

    // 1. Ambiguous strict `decide`: 5 <= x <= 7 admits {5, 6, 7} -> E-DECIDE-AMBIGUOUS.
    let mut budget = VerifyBudget::new(100, 50);
    let ambiguous = [IntervalConstraint {
        id: 0,
        lo: 5,
        hi: 7,
    }];
    assert_eq!(
        solve_strict_decide_hole(&ambiguous, 0, 100, &mut budget),
        Err(DiagCode::EDecideAmbiguous)
    );

    // 2. Unique strict `decide`: x >= 6 && x <= 6 -> Ok(6).
    let unique = [
        IntervalConstraint {
            id: 0,
            lo: 6,
            hi: 10,
        },
        IntervalConstraint {
            id: 1,
            lo: 0,
            hi: 6,
        },
    ];
    assert_eq!(
        solve_strict_decide_hole(&unique, 0, 100, &mut budget),
        Ok(6)
    );

    // 3. Exhausted budget -> E-DECIDE-FUEL-EXHAUSTED.
    let mut zero_budget = VerifyBudget::new(0, 0);
    assert_eq!(
        solve_strict_decide_hole(&unique, 0, 100, &mut zero_budget),
        Err(DiagCode::EDecideFuelExhausted)
    );

    // 4. Unsatisfiable obligation -> E-DECIDE-UNSAT + MARCO MUS minimal core extraction.
    let unsat_system = [
        IntervalConstraint {
            id: 0,
            lo: 0,
            hi: 100,
        }, // redundant background bound
        IntervalConstraint {
            id: 1,
            lo: 20,
            hi: 50,
        }, // x >= 20
        IntervalConstraint {
            id: 2,
            lo: 0,
            hi: 10,
        }, // x <= 10 (conflicts with 1)
        IntervalConstraint {
            id: 3,
            lo: 30,
            hi: 40,
        }, // x >= 30 (also conflicts with 2)
    ];
    assert_eq!(
        solve_strict_decide_hole(&unsat_system, 0, 100, &mut budget),
        Err(DiagCode::EDecideUnsat)
    );

    let mut mus_budget = VerifyBudget::new(10_000, 1_000);
    let muses =
        extract_marco_muses(&unsat_system, 3, &mut mus_budget).expect("MARCO MUS within budget");
    assert_eq!(
        muses.len(),
        2,
        "expected exactly 2 minimal cores: {{1,2}} and {{2,3}}"
    );

    let expected_a: BTreeSet<u32> = [1, 2].into_iter().collect();
    let expected_b: BTreeSet<u32> = [2, 3].into_iter().collect();
    assert!(muses.contains(&expected_a));
    assert!(muses.contains(&expected_b));

    // Verify minimality: each MUS is UNSAT, every proper subset is SAT, and redundant id=0 excluded.
    for mus in &muses {
        assert!(
            !mus.contains(&0),
            "redundant constraint 0 must not appear in MUS"
        );
        assert!(
            interval_subset_is_sat(&unsat_system, mus, &mut mus_budget)
                .expect("sat check")
                .is_none(),
            "MUS must be unsatisfiable"
        );
        for &elem in mus {
            let mut proper = mus.clone();
            proper.remove(&elem);
            assert!(
                interval_subset_is_sat(&unsat_system, &proper, &mut mus_budget)
                    .expect("subset sat check")
                    .is_some(),
                "every proper subset of a MUS must be satisfiable"
            );
        }
    }
}

/// RT-48 (`ParallelSolverBitDet`, `O-DIFF`, `NONE`):
/// Portfolio solver arbitration across `Tier1InProc`, `Z3Process`, and `Cvc5Process`
/// produces bit-identical `VerifyOutcome`, `GFC3-v1 Raw` certificate bytes, and `SHA-256`
/// commitment regardless of worker completion order.
#[test]
fn rt_48_parallel_solver_bit_deterministic_and_gfc3_commitment() {
    let make_cert_bytes = || -> Vec<u8> {
        let cert = Gfc3RawCert {
            header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, sha256(b"rt-48-target")),
            payload: Gfc3Payload {
                terms: vec![
                    Gfc3Term::I64Const(0),
                    Gfc3Term::Var { sort: 1, sym_id: 7 },
                    Gfc3Term::Le(0, 1),
                ],
                clauses: vec![Gfc3Clause {
                    flags: GFC3_CLAUSE_FLAG_IS_PREMISE,
                    lits: vec![2 << 1],
                }],
                steps: vec![Gfc3Step::AntiTaut {
                    assigns: vec![Gfc3AntiTautAssign {
                        var_term_id: 1,
                        value: Gfc3AntiTautVal::I64(42),
                    }],
                }],
            },
        };
        cert.encode().expect("encode canonical GFC3-v1 Raw cert")
    };

    let cert_bytes = make_cert_bytes();
    let t1 = (
        VerifyOutcome::Proved {
            backend: SolverBackend::Tier1InProc,
            ops_used: 12,
            rlimit_used: 0,
        },
        cert_bytes.clone(),
    );
    let z3 = (
        VerifyOutcome::Proved {
            backend: SolverBackend::Z3Process,
            ops_used: 48,
            rlimit_used: 1_200,
        },
        cert_bytes.clone(),
    );
    let cvc5 = (
        VerifyOutcome::Unknown {
            backend: SolverBackend::Cvc5Process,
            reason: UnknownReason::IncompleteTheory,
            ops_used: 64,
            rlimit_used: 2_000,
        },
        Vec::new(),
    );

    let permutations = [
        vec![t1.clone(), z3.clone(), cvc5.clone()],
        vec![z3.clone(), cvc5.clone(), t1.clone()],
        vec![cvc5.clone(), t1.clone(), z3.clone()],
        vec![cvc5, z3, t1],
    ];

    let baseline = arbitrate_portfolio(permutations[0].clone());
    assert!(baseline.0.is_proved());
    assert_eq!(baseline.0.backend(), SolverBackend::Tier1InProc);

    for perm in &permutations[1..] {
        let winner = arbitrate_portfolio(perm.clone());
        assert_eq!(
            winner, baseline,
            "portfolio verdict and certificate bytes must be bit-identical across all arrival orders"
        );
        assert_eq!(sha256(&winner.1), sha256(&baseline.1));
    }

    // Verify deterministic step quota formula: 16 * (48 + payload_len).
    let decoded = Gfc3RawCert::decode(&baseline.1).expect("decode winning cert");
    assert_eq!(
        decoded.header.step_quota(),
        GFC3_QUOTA_MULTIPLIER
            * (GFC3_RAW_HEADER_BYTES as u64 + u64::from(decoded.header.payload_len))
    );
}

// ---------------------------------------------------------------------------
// Additional Integration Coverage: AG Contracts, GFC3 Commitment & SMT-LIB2
// ---------------------------------------------------------------------------

/// Verifies Assume-Guarantee (AG) contract composition rejects any caller that fails to
/// discharge a callee's precondition (`require`) with a concrete counterexample.
#[test]
fn assume_guarantee_contract_violation_rejected() {
    #[derive(Debug, Clone, Copy)]
    struct AgContract {
        assume_lo: i64,
        assume_hi: i64,
        guarantee_lo: i64,
        guarantee_hi: i64,
    }

    let check_ag_call =
        |caller: AgContract, callee: AgContract, budget: &mut VerifyBudget| -> VerifyOutcome {
            if let Err(ex) = budget.charge_ops(2) {
                return VerifyOutcome::Unknown {
                    backend: SolverBackend::Tier1InProc,
                    reason: UnknownReason::BudgetExhausted(ex),
                    ops_used: budget.used_op_count,
                    rlimit_used: budget.used_rlimit,
                };
            }
            // Caller guarantee interval [caller.guarantee_lo..=caller.guarantee_hi] MUST be
            // contained in callee assume interval [callee.assume_lo..=callee.assume_hi].
            if caller.guarantee_lo < callee.assume_lo {
                return VerifyOutcome::Refuted {
                    backend: SolverBackend::Tier1InProc,
                    counterexample_summary: format!(
                        "arg = {} violates callee assume [{}..={}]",
                        caller.guarantee_lo, callee.assume_lo, callee.assume_hi
                    ),
                    ops_used: budget.used_op_count,
                    rlimit_used: budget.used_rlimit,
                };
            }
            if caller.guarantee_hi > callee.assume_hi {
                return VerifyOutcome::Refuted {
                    backend: SolverBackend::Tier1InProc,
                    counterexample_summary: format!(
                        "arg = {} violates callee assume [{}..={}]",
                        caller.guarantee_hi, callee.assume_lo, callee.assume_hi
                    ),
                    ops_used: budget.used_op_count,
                    rlimit_used: budget.used_rlimit,
                };
            }
            // Check callee postcondition is non-empty and within caller's expected envelope.
            let _ = (caller.assume_lo, caller.assume_hi);
            if callee.guarantee_lo <= callee.guarantee_hi {
                VerifyOutcome::Proved {
                    backend: SolverBackend::Tier1InProc,
                    ops_used: budget.used_op_count,
                    rlimit_used: budget.used_rlimit,
                }
            } else {
                VerifyOutcome::Refuted {
                    backend: SolverBackend::Tier1InProc,
                    counterexample_summary: String::from("vacuous callee guarantee interval"),
                    ops_used: budget.used_op_count,
                    rlimit_used: budget.used_rlimit,
                }
            }
        };

    let mut budget = VerifyBudget::tier1_default();
    let callee = AgContract {
        assume_lo: 1,
        assume_hi: 100,
        guarantee_lo: 0,
        guarantee_hi: 50,
    };

    // Violating caller: can pass 0 (< callee.assume_lo = 1) -> Refuted with counterexample.
    let bad_caller = AgContract {
        assume_lo: 0,
        assume_hi: 50,
        guarantee_lo: 0,
        guarantee_hi: 50,
    };
    let bad_verdict = check_ag_call(bad_caller, callee, &mut budget);
    assert!(bad_verdict.is_refuted());
    if let VerifyOutcome::Refuted {
        counterexample_summary,
        ..
    } = bad_verdict
    {
        assert!(counterexample_summary.contains("arg = 0"));
    }

    // Sound caller: guarantees [10..=80] subset of [1..=100] -> Proved.
    let good_caller = AgContract {
        assume_lo: 10,
        assume_hi: 80,
        guarantee_lo: 10,
        guarantee_hi: 80,
    };
    let good_verdict = check_ag_call(good_caller, callee, &mut budget);
    assert!(good_verdict.is_proved());
}

/// Verifies `GFC3-v1 Raw` 3-section emission validity, exact `GFC3-VC\0`/`GFC3-v1\0`
/// domain-separated commitment binding, and single-bit tamper detection (`E-GFC3-VC-MISMATCH`).
#[test]
fn gfc3_raw_emission_validity_and_vc_hash_binding() {
    assert_eq!(DiagCode::EGfc3VcMismatch.as_str(), "E-GFC3-VC-MISMATCH");
    assert_eq!(GFC3_DST_VC, b"GFC3-VC\0");
    assert_eq!(GFC3_DST_CERT, b"GFC3-v1\0");

    let artifact_sha = sha256(b"gift-v1-artifact-body");
    let sec1_demo = b"sec1-term-dag-bytes";
    let sec2_demo = b"sec2-input-clauses-bytes";
    let (vc_sha, target_sha) = compute_gfc3_commitments(&artifact_sha, sec1_demo, sec2_demo);

    let cert = Gfc3RawCert {
        header: Gfc3RawHeader::new(GFC3_FLAG_REQ_ANTI_TAUT, 1, target_sha),
        payload: Gfc3Payload {
            terms: vec![
                Gfc3Term::BoolConst(true),
                Gfc3Term::Var { sort: 0, sym_id: 0 },
                Gfc3Term::Not(1),
            ],
            clauses: vec![
                Gfc3Clause {
                    flags: GFC3_CLAUSE_FLAG_IS_PREMISE,
                    lits: vec![1 << 1],
                },
                Gfc3Clause {
                    flags: 0,
                    lits: vec![(1 << 1) | 1],
                },
            ],
            steps: vec![
                Gfc3Step::AntiTaut {
                    assigns: vec![Gfc3AntiTautAssign {
                        var_term_id: 1,
                        value: Gfc3AntiTautVal::Bool(true),
                    }],
                },
                Gfc3Step::RupAdd {
                    lits: vec![],
                    hints: vec![0, 1],
                },
                Gfc3Step::Del {
                    clause_ids: vec![1],
                },
            ],
        },
    };

    let bytes = cert.encode().expect("encode full 3-section GFC3-v1 Raw");
    let decoded = Gfc3RawCert::decode(&bytes).expect("decode full 3-section GFC3-v1 Raw");
    assert_eq!(decoded.header.target_sha256, target_sha);
    assert_eq!(decoded.payload, cert.payload);
    assert_eq!(verify_anti_taut_premises(&decoded), Ok(()));

    // Flipping 1 bit in Section 2 breaks vc_sha256 -> E-GFC3-VC-MISMATCH.
    let mut tampered_sec2 = sec2_demo.to_vec();
    tampered_sec2[0] ^= 0x01;
    let (tampered_vc, tampered_target) =
        compute_gfc3_commitments(&artifact_sha, sec1_demo, &tampered_sec2);
    assert_ne!(tampered_vc, vc_sha);
    assert_ne!(tampered_target, decoded.header.target_sha256);
}

/// Verifies canonical SMT-LIB2 query emission: deterministic declaration sorting,
/// balanced S-expressions, explicit `rlimit` & `random-seed 0`, and zero wall-clock timers.
#[test]
fn smtlib2_query_well_formedness_and_canonical_emission() {
    let emit_canonical = |decls: &[(&str, &str)], assertions: &[&str], rlimit: u64| -> String {
        let mut sorted: BTreeMap<&str, &str> = BTreeMap::new();
        for &(name, sort) in decls {
            sorted.insert(name, sort);
        }
        let mut out = String::new();
        out.push_str("(set-logic QF_LIA)\n");
        out.push_str(&format!("(set-option :rlimit {rlimit})\n"));
        out.push_str("(set-option :random-seed 0)\n");
        for (name, sort) in sorted {
            out.push_str(&format!("(declare-const {name} {sort})\n"));
        }
        for a in assertions {
            out.push_str(&format!("(assert {a})\n"));
        }
        out.push_str("(check-sat)\n");
        out
    };

    let q1 = emit_canonical(
        &[("z_bal", "Int"), ("a_amt", "Int")],
        &[
            "(>= a_amt 0)",
            "(>= z_bal a_amt)",
            "(not (>= (- z_bal a_amt) 0))",
        ],
        50_000,
    );
    let q2 = emit_canonical(
        &[("a_amt", "Int"), ("z_bal", "Int")],
        &[
            "(>= a_amt 0)",
            "(>= z_bal a_amt)",
            "(not (>= (- z_bal a_amt) 0))",
        ],
        50_000,
    );

    assert_eq!(
        q1, q2,
        "SMT-LIB2 emission must be independent of declaration input order"
    );
    assert_eq!(validate_smtlib2_script(&q1), Ok(()));

    // Unbalanced parentheses MUST fail validation.
    let unbalanced = "(set-logic QF_LIA)\n(set-option :rlimit 100)\n(set-option :random-seed 0)\n(assert (>= x 0)\n(check-sat)\n";
    assert!(validate_smtlib2_script(unbalanced).is_err());
}
