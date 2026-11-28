// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Wall 2 Proof-Driven Bounds & Overflow Check Elimination for Release Rust-0 codegen.
//!
//! Uses exact `i128` interval arithmetic over verified variable ranges to statically
//! prove when binary `i64` arithmetic operations cannot overflow. Proven-safe operations
//! lower to branchless `wrapping_*` methods with inline proof citations; unverified or
//! potentially overflowing operations safely retain `checked_*` methods.

use std::collections::BTreeMap;

/// A Wall 2 verified inclusive integer interval `[min, max]` for a named variable,
/// backed by a proof certificate identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRange {
    pub var: String,
    pub min: i128,
    pub max: i128,
    pub proof_cert_id: String,
}

/// Supported binary arithmetic operators for proof-erased Rust-0 lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ArithOp {
    Add,
    Sub,
    Mul,
}

impl ArithOp {
    /// Returns the branchless wrapping Rust method name for this operator.
    #[must_use]
    pub const fn wrapping_method(self) -> &'static str {
        match self {
            Self::Add => "wrapping_add",
            Self::Sub => "wrapping_sub",
            Self::Mul => "wrapping_mul",
        }
    }

    /// Returns the checked Rust method name for this operator.
    #[must_use]
    pub const fn checked_method(self) -> &'static str {
        match self {
            Self::Add => "checked_add",
            Self::Sub => "checked_sub",
            Self::Mul => "checked_mul",
        }
    }
}

/// Binary arithmetic expression in intermediate representation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprIr {
    pub lhs: String,
    pub op: ArithOp,
    pub rhs: String,
}

/// Result of lowering a binary expression with Wall 2 proof-driven check erasure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProofErasureResult {
    pub emitted_rust: String,
    pub checks_eliminated: usize,
    pub checks_retained: usize,
    pub proof_citations: Vec<String>,
}

const I64_MIN_I128: i128 = i64::MIN as i128;
const I64_MAX_I128: i128 = i64::MAX as i128;

/// Computes the exact inclusive `[min, max]` interval for `lhs op rhs` in `i128`.
///
/// Returns `None` if either input interval is inverted (`min > max`) or if the
/// exact `i128` interval arithmetic itself overflows.
fn compute_exact_interval(
    lhs: &VerifiedRange,
    op: ArithOp,
    rhs: &VerifiedRange,
) -> Option<(i128, i128)> {
    if lhs.min > lhs.max || rhs.min > rhs.max {
        return None;
    }

    match op {
        ArithOp::Add => {
            let out_min = lhs.min.checked_add(rhs.min)?;
            let out_max = lhs.max.checked_add(rhs.max)?;
            Some((out_min, out_max))
        }
        ArithOp::Sub => {
            let out_min = lhs.min.checked_sub(rhs.max)?;
            let out_max = lhs.max.checked_sub(rhs.min)?;
            Some((out_min, out_max))
        }
        ArithOp::Mul => {
            let p1 = lhs.min.checked_mul(rhs.min)?;
            let p2 = lhs.min.checked_mul(rhs.max)?;
            let p3 = lhs.max.checked_mul(rhs.min)?;
            let p4 = lhs.max.checked_mul(rhs.max)?;
            let out_min = p1.min(p2).min(p3).min(p4);
            let out_max = p1.max(p2).max(p3).max(p4);
            Some((out_min, out_max))
        }
    }
}

/// Returns `true` if the inclusive interval `[min, max]` fits strictly within `i64::MIN..=i64::MAX`.
const fn fits_within_i64(min: i128, max: i128) -> bool {
    min <= max && min >= I64_MIN_I128 && max <= I64_MAX_I128
}

/// Lowers `expr` to Release Rust-0 code using Wall 2 `VerifiedRange` facts in `env`.
///
/// When exact `i128` interval arithmetic proves that every possible value of `lhs op rhs`
/// lies within `i64::MIN..=i64::MAX`, emits branchless `wrapping_add`/`wrapping_sub`/`wrapping_mul`
/// with an inline proof citation comment and records `checks_eliminated = 1`.
/// Otherwise, safely retains `checked_add`/`checked_sub`/`checked_mul` with `checks_retained = 1`.
#[must_use]
pub fn lower_with_proof_erasure(
    expr: &ExprIr,
    env: &BTreeMap<String, VerifiedRange>,
) -> ProofErasureResult {
    let proven_bounds =
        env.get(&expr.lhs)
            .zip(env.get(&expr.rhs))
            .and_then(|(lhs_range, rhs_range)| {
                let (out_min, out_max) = compute_exact_interval(lhs_range, expr.op, rhs_range)?;
                if fits_within_i64(out_min, out_max) {
                    Some((lhs_range, rhs_range, out_min, out_max))
                } else {
                    None
                }
            });

    if let Some((lhs_range, rhs_range, out_min, out_max)) = proven_bounds {
        let mut proof_citations = Vec::with_capacity(2);
        proof_citations.push(lhs_range.proof_cert_id.clone());
        if rhs_range.proof_cert_id != lhs_range.proof_cert_id {
            proof_citations.push(rhs_range.proof_cert_id.clone());
        }

        let certs_joined = proof_citations.join(", ");
        let emitted_rust = format!(
            "{lhs}.{method}({rhs}) /* Wall2 proof-erased: [{out_min}..={out_max}] within i64; certs: {certs_joined} */",
            lhs = expr.lhs,
            method = expr.op.wrapping_method(),
            rhs = expr.rhs,
        );

        ProofErasureResult {
            emitted_rust,
            checks_eliminated: 1,
            checks_retained: 0,
            proof_citations,
        }
    } else {
        let emitted_rust = format!(
            "{lhs}.{method}({rhs}) /* Wall2 check retained: overflow not statically ruled out */",
            lhs = expr.lhs,
            method = expr.op.checked_method(),
            rhs = expr.rhs,
        );

        ProofErasureResult {
            emitted_rust,
            checks_eliminated: 0,
            checks_retained: 1,
            proof_citations: Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(var: &str, min: i128, max: i128, cert: &str) -> VerifiedRange {
        VerifiedRange {
            var: var.to_owned(),
            min,
            max,
            proof_cert_id: cert.to_owned(),
        }
    }

    fn insert_range(env: &mut BTreeMap<String, VerifiedRange>, vr: VerifiedRange) {
        env.insert(vr.var.clone(), vr);
    }

    #[test]
    fn test_add_proof_erased_within_i64() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("a", 0, 1_000_000, "wall2-cert-a"));
        insert_range(&mut env, range("b", -500_000, 2_000_000, "wall2-cert-b"));

        let expr = ExprIr {
            lhs: "a".to_owned(),
            op: ArithOp::Add,
            rhs: "b".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 1);
        assert_eq!(result.checks_retained, 0);
        assert_eq!(
            result.proof_citations,
            vec!["wall2-cert-a".to_owned(), "wall2-cert-b".to_owned()]
        );
        assert!(result.emitted_rust.starts_with("a.wrapping_add(b)"));
        assert!(result.emitted_rust.contains("wall2-cert-a"));
        assert!(result.emitted_rust.contains("wall2-cert-b"));
    }

    #[test]
    fn test_sub_proof_erased_within_i64() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("balance", 100, 10_000, "cert-bal"));
        insert_range(&mut env, range("fee", 0, 100, "cert-fee"));

        let expr = ExprIr {
            lhs: "balance".to_owned(),
            op: ArithOp::Sub,
            rhs: "fee".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 1);
        assert_eq!(result.checks_retained, 0);
        assert!(result.emitted_rust.starts_with("balance.wrapping_sub(fee)"));
        assert!(result.emitted_rust.contains("[0..=10000]"));
    }

    #[test]
    fn test_mul_proof_erased_mixed_signs() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("x", -1_000_000, 500_000, "cert-x"));
        insert_range(&mut env, range("y", -2_000_000, 3_000_000, "cert-y"));

        let expr = ExprIr {
            lhs: "x".to_owned(),
            op: ArithOp::Mul,
            rhs: "y".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 1);
        assert_eq!(result.checks_retained, 0);
        assert!(result.emitted_rust.starts_with("x.wrapping_mul(y)"));
        assert!(
            result
                .emitted_rust
                .contains("[-3000000000000..=2000000000000]")
        );
    }

    #[test]
    fn test_exact_i64_boundaries_are_proven_safe() {
        let mut env = BTreeMap::new();
        insert_range(
            &mut env,
            range(
                "hi",
                i128::from(i64::MAX) - 10,
                i128::from(i64::MAX) - 5,
                "cert-hi",
            ),
        );
        insert_range(&mut env, range("delta", 0, 5, "cert-delta"));
        insert_range(
            &mut env,
            range(
                "lo",
                i128::from(i64::MIN) + 5,
                i128::from(i64::MIN) + 10,
                "cert-lo",
            ),
        );

        let add_expr = ExprIr {
            lhs: "hi".to_owned(),
            op: ArithOp::Add,
            rhs: "delta".to_owned(),
        };
        let add_res = lower_with_proof_erasure(&add_expr, &env);
        assert_eq!(add_res.checks_eliminated, 1);
        assert!(add_res.emitted_rust.starts_with("hi.wrapping_add(delta)"));

        let sub_expr = ExprIr {
            lhs: "lo".to_owned(),
            op: ArithOp::Sub,
            rhs: "delta".to_owned(),
        };
        let sub_res = lower_with_proof_erasure(&sub_expr, &env);
        assert_eq!(sub_res.checks_eliminated, 1);
        assert!(sub_res.emitted_rust.starts_with("lo.wrapping_sub(delta)"));
    }

    #[test]
    fn test_add_overflow_retains_checked() {
        let mut env = BTreeMap::new();
        insert_range(
            &mut env,
            range(
                "max_val",
                i128::from(i64::MAX),
                i128::from(i64::MAX),
                "cert-max",
            ),
        );
        insert_range(&mut env, range("one", 1, 1, "cert-one"));

        let expr = ExprIr {
            lhs: "max_val".to_owned(),
            op: ArithOp::Add,
            rhs: "one".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 0);
        assert_eq!(result.checks_retained, 1);
        assert!(result.proof_citations.is_empty());
        assert!(result.emitted_rust.starts_with("max_val.checked_add(one)"));
    }

    #[test]
    fn test_sub_underflow_retains_checked() {
        let mut env = BTreeMap::new();
        insert_range(
            &mut env,
            range(
                "min_val",
                i128::from(i64::MIN),
                i128::from(i64::MIN),
                "cert-min",
            ),
        );
        insert_range(&mut env, range("one", 1, 1, "cert-one"));

        let expr = ExprIr {
            lhs: "min_val".to_owned(),
            op: ArithOp::Sub,
            rhs: "one".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 0);
        assert_eq!(result.checks_retained, 1);
        assert!(result.proof_citations.is_empty());
        assert!(result.emitted_rust.starts_with("min_val.checked_sub(one)"));
    }

    #[test]
    fn test_mul_i64_min_by_neg_one_retains_checked() {
        let mut env = BTreeMap::new();
        insert_range(
            &mut env,
            range("min_val", i128::from(i64::MIN), 0, "cert-min"),
        );
        insert_range(&mut env, range("sign", -1, 1, "cert-sign"));

        let expr = ExprIr {
            lhs: "min_val".to_owned(),
            op: ArithOp::Mul,
            rhs: "sign".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 0);
        assert_eq!(result.checks_retained, 1);
        assert!(result.proof_citations.is_empty());
        assert!(result.emitted_rust.starts_with("min_val.checked_mul(sign)"));
    }

    #[test]
    fn test_missing_and_inverted_ranges_retain_checked() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("known", 0, 10, "cert-known"));
        insert_range(&mut env, range("bad", 20, 10, "cert-inverted"));

        let missing_expr = ExprIr {
            lhs: "known".to_owned(),
            op: ArithOp::Add,
            rhs: "unknown".to_owned(),
        };
        let missing_res = lower_with_proof_erasure(&missing_expr, &env);
        assert_eq!(missing_res.checks_eliminated, 0);
        assert_eq!(missing_res.checks_retained, 1);
        assert!(
            missing_res
                .emitted_rust
                .starts_with("known.checked_add(unknown)")
        );

        let inverted_expr = ExprIr {
            lhs: "known".to_owned(),
            op: ArithOp::Mul,
            rhs: "bad".to_owned(),
        };
        let inverted_res = lower_with_proof_erasure(&inverted_expr, &env);
        assert_eq!(inverted_res.checks_eliminated, 0);
        assert_eq!(inverted_res.checks_retained, 1);
        assert!(
            inverted_res
                .emitted_rust
                .starts_with("known.checked_mul(bad)")
        );
    }

    #[test]
    fn test_i128_extreme_bounds_do_not_panic() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("huge", i128::MIN, i128::MAX, "cert-huge"));

        for op in [ArithOp::Add, ArithOp::Sub, ArithOp::Mul] {
            let expr = ExprIr {
                lhs: "huge".to_owned(),
                op,
                rhs: "huge".to_owned(),
            };
            let result = lower_with_proof_erasure(&expr, &env);
            assert_eq!(result.checks_eliminated, 0);
            assert_eq!(result.checks_retained, 1);
            assert!(result.emitted_rust.contains(op.checked_method()));
        }
    }

    #[test]
    fn test_same_var_deduplicates_citations() {
        let mut env = BTreeMap::new();
        insert_range(&mut env, range("n", -1000, 1000, "cert-n"));

        let expr = ExprIr {
            lhs: "n".to_owned(),
            op: ArithOp::Mul,
            rhs: "n".to_owned(),
        };

        let result = lower_with_proof_erasure(&expr, &env);
        assert_eq!(result.checks_eliminated, 1);
        assert_eq!(result.proof_citations, vec!["cert-n".to_owned()]);
        assert!(result.emitted_rust.starts_with("n.wrapping_mul(n)"));
    }

    #[test]
    fn test_zero_overflow_soundness_over_concrete_samples() {
        let sample_intervals: &[(i64, i64)] = &[
            (-10, 10),
            (i64::MIN, i64::MIN + 8),
            (i64::MAX - 8, i64::MAX),
            (-1_000_000_000, 1_000_000_000),
            (0, 3_037_000_499), // floor(sqrt(i64::MAX))
        ];

        for &(a_min, a_max) in sample_intervals {
            for &(b_min, b_max) in sample_intervals {
                let mut env = BTreeMap::new();
                insert_range(
                    &mut env,
                    range("a", i128::from(a_min), i128::from(a_max), "cert-a"),
                );
                insert_range(
                    &mut env,
                    range("b", i128::from(b_min), i128::from(b_max), "cert-b"),
                );

                for op in [ArithOp::Add, ArithOp::Sub, ArithOp::Mul] {
                    let expr = ExprIr {
                        lhs: "a".to_owned(),
                        op,
                        rhs: "b".to_owned(),
                    };
                    let res = lower_with_proof_erasure(&expr, &env);

                    if res.checks_eliminated == 1 {
                        // Soundness invariant: if check was erased, every endpoint and midpoint
                        // in the interval must have identical checked and wrapping results.
                        let a_mid = a_min + (a_max - a_min) / 2;
                        let b_mid = b_min + (b_max - b_min) / 2;
                        for a in [a_min, a_mid, a_max] {
                            for b in [b_min, b_mid, b_max] {
                                let (checked, wrapped) = match op {
                                    ArithOp::Add => (a.checked_add(b), a.wrapping_add(b)),
                                    ArithOp::Sub => (a.checked_sub(b), a.wrapping_sub(b)),
                                    ArithOp::Mul => (a.checked_mul(b), a.wrapping_mul(b)),
                                };
                                assert_eq!(
                                    checked,
                                    Some(wrapped),
                                    "Soundness violation for {a} {op:?} {b}"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
