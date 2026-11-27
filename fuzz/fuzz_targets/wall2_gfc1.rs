// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
#![no_main]
// NOTE: `#![forbid(unsafe_code)]` is intentionally omitted here because
// `libfuzzer_sys::fuzz_target!` expands to an `extern "C"` C-ABI symbol
// (`#[export_name = "rust_fuzzer_test_input"]`) with internal `unsafe` glue.
// All harness logic below and the fuzzed `gift-verifier` / `gift-kernel-checker`
// TCB crates are 100% safe Rust.

//! libFuzzer target: arbitrary binary slices into both Wall 2 TCB surfaces:
//! 1. `gift_verifier::gfc1_cert::Gfc1V2Cert::parse_and_verify` (binary header,
//!    section directory, SHA-256 trailer, proof opcodes, and round-trip `encode`),
//! 2. `gift_kernel_checker::verify_gfc1_proof` (topological `GfcProofDag` kernel,
//!    checked `i128` Farkas arithmetic, and zero-hole `TrustHole` rejection).

use gift_kernel_checker::{
    GFC1_V2_MAGIC, GfcFormula, GfcProofDag, GfcRule, GfcStep, GfcTerm, verify_gfc1_proof,
};
use gift_verifier::gfc1_cert::{BindingInputs, Gfc1V2Cert};
use libfuzzer_sys::fuzz_target;

const MAX_WALL2_INPUT_BYTES: usize = 64 * 1024;
const MAX_DAG_DEPTH: usize = 4;
const MAX_DAG_STEPS: usize = 32;

struct ByteCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ByteCursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn next_u8(&mut self) -> u8 {
        if self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            b
        } else {
            0
        }
    }

    fn next_usize(&mut self, modulo: usize) -> usize {
        if modulo == 0 {
            0
        } else {
            (self.next_u8() as usize) % modulo
        }
    }

    fn next_i128(&mut self) -> i128 {
        let mut buf = [0u8; 16];
        for slot in &mut buf {
            *slot = self.next_u8();
        }
        i128::from_le_bytes(buf)
    }

    fn next_ident(&mut self, prefix: &str) -> String {
        let tag = self.next_u8() % 8;
        format!("{prefix}{tag}")
    }
}

fn decode_term(cur: &mut ByteCursor<'_>, depth: usize) -> GfcTerm {
    if depth == 0 {
        return match cur.next_u8() % 2 {
            0 => GfcTerm::Var(cur.next_ident("x")),
            _ => GfcTerm::IntLit(cur.next_i128()),
        };
    }
    match cur.next_u8() % 6 {
        0 => GfcTerm::Var(cur.next_ident("x")),
        1 => GfcTerm::IntLit(cur.next_i128()),
        2 => {
            let op = if cur.next_u8() % 2 == 0 {
                "+".to_string()
            } else {
                cur.next_ident("f")
            };
            let arity = cur.next_usize(3);
            let mut args = Vec::with_capacity(arity);
            for _ in 0..arity {
                args.push(decode_term(cur, depth - 1));
            }
            GfcTerm::App(op, args)
        }
        3 => {
            let ctor = cur.next_ident("C");
            let arity = cur.next_usize(3);
            let mut args = Vec::with_capacity(arity);
            for _ in 0..arity {
                args.push(decode_term(cur, depth - 1));
            }
            GfcTerm::Ctor(ctor, args)
        }
        4 => GfcTerm::Select(
            Box::new(decode_term(cur, depth - 1)),
            Box::new(decode_term(cur, depth - 1)),
        ),
        _ => GfcTerm::Store(
            Box::new(decode_term(cur, depth - 1)),
            Box::new(decode_term(cur, depth - 1)),
            Box::new(decode_term(cur, depth - 1)),
        ),
    }
}

fn decode_formula(cur: &mut ByteCursor<'_>, depth: usize) -> GfcFormula {
    if depth == 0 {
        return match cur.next_u8() % 3 {
            0 => GfcFormula::Bot,
            1 => GfcFormula::Top,
            _ => GfcFormula::Eq(decode_term(cur, 1), decode_term(cur, 1)),
        };
    }
    match cur.next_u8() % 7 {
        0 => GfcFormula::Bot,
        1 => GfcFormula::Top,
        2 => GfcFormula::Eq(decode_term(cur, depth - 1), decode_term(cur, depth - 1)),
        3 => GfcFormula::Neq(decode_term(cur, depth - 1), decode_term(cur, depth - 1)),
        4 => GfcFormula::Le(decode_term(cur, depth - 1), decode_term(cur, depth - 1)),
        5 => GfcFormula::Not(Box::new(decode_formula(cur, depth - 1))),
        _ => {
            let len = cur.next_usize(4);
            let mut lits = Vec::with_capacity(len);
            for _ in 0..len {
                lits.push(decode_formula(cur, depth - 1));
            }
            GfcFormula::Clause(lits)
        }
    }
}

fn decode_rule(cur: &mut ByteCursor<'_>, step_bound: usize, premise_bound: usize) -> GfcRule {
    let idx_mod = step_bound.saturating_add(2).max(1);
    let prem_mod = premise_bound.saturating_add(2).max(1);
    match cur.next_u8() % 13 {
        0 => GfcRule::Assume(cur.next_usize(prem_mod)),
        1 => GfcRule::Refl(decode_term(cur, 2)),
        2 => GfcRule::Symm(cur.next_usize(idx_mod)),
        3 => GfcRule::Trans(cur.next_usize(idx_mod), cur.next_usize(idx_mod)),
        4 => {
            let count = cur.next_usize(4);
            let mut arg_eqs = Vec::with_capacity(count);
            for _ in 0..count {
                arg_eqs.push(cur.next_usize(idx_mod));
            }
            GfcRule::Cong {
                fn_name: cur.next_ident("f"),
                arg_eqs,
            }
        }
        5 => GfcRule::AdtDisjoint {
            lhs_ctor: cur.next_ident("C"),
            rhs_ctor: cur.next_ident("C"),
            eq_step: cur.next_usize(idx_mod),
        },
        6 => GfcRule::MapSelectSame {
            m: decode_term(cur, 1),
            k: decode_term(cur, 1),
            v: decode_term(cur, 1),
        },
        7 => GfcRule::MapSelectDiff {
            m: decode_term(cur, 1),
            k1: decode_term(cur, 1),
            k2: decode_term(cur, 1),
            v: decode_term(cur, 1),
            neq_step: cur.next_usize(idx_mod),
        },
        8 => GfcRule::FarkasSum {
            lhs_step: cur.next_usize(idx_mod),
            rhs_step: cur.next_usize(idx_mod),
        },
        9 => GfcRule::FarkasContra {
            le_step: cur.next_usize(idx_mod),
        },
        10 => GfcRule::Contradiction {
            pos_step: cur.next_usize(idx_mod),
            neg_step: cur.next_usize(idx_mod),
        },
        11 => GfcRule::Resolution {
            left_step: cur.next_usize(idx_mod),
            right_step: cur.next_usize(idx_mod),
            pivot: decode_formula(cur, 2),
        },
        _ => GfcRule::TrustHole,
    }
}

fuzz_target!(|data: &[u8]| {
    if data.len() > MAX_WALL2_INPUT_BYTES {
        return;
    }

    // 1. Binary GFC1 v2 certificate parsing, verification, bindings, and canonical re-encode.
    for strict in [true, false] {
        if let Ok(cert) = Gfc1V2Cert::parse_and_verify(data, strict) {
            let bindings = BindingInputs {
                gift_src: Some(data),
                rust0_src: Some(data),
                target_bin: Some(data),
            };
            let _ = cert.verify_bindings(&bindings);

            if let Ok(reencoded) = cert.encode() {
                let reparsed = Gfc1V2Cert::parse_and_verify(&reencoded, strict)
                    .expect("re-encoded GFC1 v2 certificate must re-verify cleanly");
                assert_eq!(reparsed, cert, "GFC1 v2 certificate round-trip mismatch");
            }
        }
    }

    // 2. Structured GfcProofDag verification in `gift-kernel-checker`.
    let mut cur = ByteCursor::new(data);
    let magic = if cur.next_u8() % 8 == 0 {
        cur.next_ident("BAD")
    } else {
        GFC1_V2_MAGIC.to_string()
    };
    let premise_count = cur.next_usize(8);
    let mut premises = Vec::with_capacity(premise_count);
    for _ in 0..premise_count {
        premises.push(decode_formula(&mut cur, MAX_DAG_DEPTH - 1));
    }
    let step_count = cur.next_usize(MAX_DAG_STEPS + 1);
    let mut steps = Vec::with_capacity(step_count);
    for i in 0..step_count {
        let rule = decode_rule(&mut cur, i, premise_count);
        let conclusion = decode_formula(&mut cur, MAX_DAG_DEPTH - 1);
        steps.push(GfcStep { rule, conclusion });
    }
    let target = decode_formula(&mut cur, MAX_DAG_DEPTH - 1);
    let has_trust_hole = steps.iter().any(|s| matches!(s.rule, GfcRule::TrustHole));

    let dag = GfcProofDag {
        magic,
        premises,
        steps,
        target,
    };

    let res = verify_gfc1_proof(&dag);
    if has_trust_hole {
        assert!(
            res.is_err(),
            "zero-hole Wall 2 kernel must never accept a DAG containing TrustHole"
        );
    }
});
