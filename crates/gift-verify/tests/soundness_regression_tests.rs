#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Soundness regression tests for `gift-verify` (`vc_gen`, `smtlib`, `portfolio`, and `decide_hole`).
//!
//! Verifies fail-closed cross-contract contradiction detection in
//! `verify_module_vc_pipeline`, preservation of valid contracts (including
//! `examples/product_showcase/01_i18n_error_catalog.gift`), deterministic 101-opcode
//! IR summary extraction (`extract_fn_ir_summary`), fail-closed contract parsing
//! (`parse_contract_expr_strict`), fail-closed `SolverPortfolio` behavior on
//! nonlinear and budget-exhausted obligations, and fail-closed `Unknown` handling
//! in `solve_decide_hole` and its MARCO MUS oracle.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use gift_ir::module::{ContractDef, IrTypeInfo, TY_BOOL, TY_I64, TY_UNIT, UpqModule};
use gift_ir::span::DebugSpan;
use gift_ir::upq::{
    MultGrade, NodeFlags, NodeId, NodeMeta, OpCode, OperandEnc, TypeId, UnwindTier,
    UpqFunctionArena, UpqNode, ZoneTag,
};

use gift_verify::decide_hole::{
    DecideHoleConstraint, DecideHoleMetadata, DecideSolveError, solve_decide_hole,
};
use gift_verify::gfc3_emit::{GFC3_FLAG_REQ_ANTI_TAUT, GFC3_MAGIC};
use gift_verify::marco_mus::ConstraintId;
use gift_verify::portfolio::{PortfolioVerdict, SolverPortfolio, VerificationFailure};
use gift_verify::smtlib::{SmtLogic, SmtScript, Sort, Term, parse_contract_expr_strict};
use gift_verify::vc_gen::{VcGenError, extract_fn_ir_summary, verify_module_vc_pipeline};
use gift_verify::{UnknownReason, VerifyBudget};

fn contract(kind: &str, name: &str, expr_src: &str) -> ContractDef {
    ContractDef {
        kind: String::from(kind),
        name: Some(String::from(name)),
        expr_src: String::from(expr_src),
    }
}

fn hole_constraint(
    id: u32,
    start: u32,
    end: u32,
    excerpt: &str,
    term: Term,
) -> DecideHoleConstraint {
    DecideHoleConstraint {
        constraint_id: ConstraintId(id),
        span: DebugSpan { start, end },
        polarity: true,
        source_excerpt: String::from(excerpt),
        term,
    }
}

fn extract_gift_contracts(source: &str) -> Vec<ContractDef> {
    let mut out = Vec::new();
    for line in source.lines() {
        let trimmed = line.trim();
        for kind in ["always", "keep", "never"] {
            if let Some(rest) = trimmed.strip_prefix(kind)
                && rest.starts_with(char::is_whitespace)
                && let Some((label, expr)) = rest.trim_start().split_once(':')
            {
                out.push(ContractDef {
                    kind: String::from(kind),
                    name: Some(label.trim().to_owned()),
                    expr_src: expr.trim().to_owned(),
                });
            }
        }
    }
    out
}

#[test]
fn contradictory_always_and_keep_contracts_fail_closed() {
    let mut module = UpqModule::new("contradictory_keep");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module.contracts.push(contract("keep", "neg_x", "x < 0"));

    let mut budget = VerifyBudget::tier1_default();
    let err = verify_module_vc_pipeline(&module, [0x11u8; 32], None, &mut budget)
        .expect_err("contradictory always/keep contracts must fail closed without GFC3 cert");
    assert!(
        matches!(err, VcGenError::VacuousPremises { .. }),
        "expected VacuousPremises contradiction error, got {err:?}"
    );
}

#[test]
fn contradictory_always_and_never_contracts_fail_closed() {
    let mut module = UpqModule::new("contradictory_never");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module
        .contracts
        .push(contract("never", "forbid_nonneg_x", "x >= 0"));

    let mut budget = VerifyBudget::tier1_default();
    let err = verify_module_vc_pipeline(&module, [0x22u8; 32], None, &mut budget)
        .expect_err("contradictory always/never contracts must fail closed without GFC3 cert");
    assert!(
        matches!(err, VcGenError::VacuousPremises { .. }),
        "expected VacuousPremises contradiction error, got {err:?}"
    );
}

#[test]
fn valid_consistent_always_and_keep_contracts_pass_pipeline() {
    let mut module = UpqModule::new("consistent_mod");
    module
        .contracts
        .push(contract("always", "nonneg_x", "x >= 0"));
    module
        .contracts
        .push(contract("keep", "still_nonneg_x", "x >= 0"));

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0x33u8; 32], None, &mut budget)
        .expect("consistent always/keep contracts must pass verification pipeline");
    assert_eq!(report.obligations_compiled, 2);
    assert_eq!(report.dual_witnesses.len(), 2);
    assert!(report.aara_certificate.verified);
    assert_eq!(&report.gfc3_bytes[0..8], &GFC3_MAGIC);
    let flags = u16::from_le_bytes([report.gfc3_bytes[10], report.gfc3_bytes[11]]);
    assert_eq!(flags & GFC3_FLAG_REQ_ANTI_TAUT, GFC3_FLAG_REQ_ANTI_TAUT);
}

#[test]
fn product_showcase_i18n_error_catalog_contracts_pass_pipeline() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/product_showcase/01_i18n_error_catalog.gift");
    let source = fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let contracts = extract_gift_contracts(&source);
    assert!(
        !contracts.is_empty(),
        "expected contracts in 01_i18n_error_catalog.gift"
    );

    let mut module = UpqModule::new("i18n_error_catalog");
    module.contracts = contracts;

    let mut budget = VerifyBudget::tier1_default();
    let report = verify_module_vc_pipeline(&module, [0x44u8; 32], None, &mut budget)
        .expect("01_i18n_error_catalog.gift contracts must pass verification pipeline");
    assert_eq!(report.obligations_compiled, module.contracts.len());
    assert_eq!(report.dual_witnesses.len(), module.contracts.len());
    assert!(report.aara_certificate.verified);
    assert_eq!(&report.gfc3_bytes[0..8], &GFC3_MAGIC);
}

#[test]
fn decide_hole_phase2_unknown_never_certifies_unique_solution() {
    // `?h_1 * ?h_1 == 0`: Phase 1 finds `0`, but Phase 2 (`?h_1 * ?h_1 == 0 && ?h_1 != 0`)
    // is nonlinear and returns `Unknown(IncompleteTheory)`. Must fail closed, never UniqueSolution.
    let mut meta = DecideHoleMetadata::new(1, TY_I64, DebugSpan { start: 0, end: 12 }, true);
    meta.constraints.push(hole_constraint(
        1,
        0,
        12,
        "?h_1 * ?h_1 == 0",
        Term::eq(
            Term::mul(Term::var("?h_1"), Term::var("?h_1")),
            Term::int_val(0),
        ),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let err = solve_decide_hole(&meta, &mut budget)
        .expect_err("inconclusive Phase 2 uniqueness check must not certify UniqueSolution");
    assert_eq!(
        err,
        DecideSolveError::Unknown(UnknownReason::IncompleteTheory)
    );
}

#[test]
fn decide_hole_marco_oracle_unknown_never_fabricates_mus() {
    // Direct interval check triggers MARCO (`?h_2 >= 10` vs `?h_2 <= 5`), while constraint 3
    // (`?h_2 * ?h_2 == 49`) causes subset queries in MARCO to return `Unknown(IncompleteTheory)`.
    // The oracle must fail closed with `DecideSolveError::Unknown` rather than fabricating a MUS.
    let mut meta = DecideHoleMetadata::new(2, TY_I64, DebugSpan { start: 0, end: 20 }, true);
    meta.constraints.push(hole_constraint(
        1,
        0,
        10,
        "?h_2 >= 10",
        Term::ge(Term::var("?h_2"), Term::int_val(10)),
    ));
    meta.constraints.push(hole_constraint(
        2,
        11,
        20,
        "?h_2 <= 5",
        Term::le(Term::var("?h_2"), Term::int_val(5)),
    ));
    meta.constraints.push(hole_constraint(
        3,
        21,
        36,
        "?h_2 * ?h_2 == 49",
        Term::eq(
            Term::mul(Term::var("?h_2"), Term::var("?h_2")),
            Term::int_val(49),
        ),
    ));

    let mut budget = VerifyBudget::tier1_default();
    let err = solve_decide_hole(&meta, &mut budget).expect_err(
        "inconclusive MARCO subset query must fail closed instead of fabricating a MUS",
    );
    assert_eq!(
        err,
        DecideSolveError::Unknown(UnknownReason::IncompleteTheory)
    );
}

#[test]
fn extract_fn_ir_summary_captures_arithmetic_and_records() {
    let mut module = UpqModule::new("ir_summary_arithmetic_records");
    module.intern_default_types();

    let transfer_ty = TypeId(10);
    module.types.push(IrTypeInfo {
        id: transfer_ty,
        name: String::from("Transfer"),
        is_copy: true,
        is_linear: false,
        is_secret: false,
        field_count: 2,
        size_bytes: 16,
        align_bytes: 8,
    });
    module.type_fields.insert(
        transfer_ty.raw(),
        vec![
            (String::from("total"), TY_I64),
            (String::from("fee"), TY_I64),
        ],
    );

    let fn_def_id = 1u64;
    module
        .fn_param_names
        .insert(fn_def_id, vec![String::from("amount")]);

    let mut arena = UpqFunctionArena::new(fn_def_id, 1);
    let inline_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let span = DebugSpan { start: 0, end: 8 };

    let n_amount = arena.push_node(
        UpqNode::new(OpCode::Param, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_I64,
        span,
    );
    let n_fee = arena.push_node(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            5,
            0,
        ),
        TY_I64,
        span,
    );
    let n_total = arena.push_node(
        UpqNode::new(
            OpCode::IAdd,
            inline_meta,
            NodeFlags::EMPTY,
            n_amount.raw(),
            n_fee.raw(),
            0,
        ),
        TY_I64,
        span,
    );
    let n_rec = arena.push_node(
        UpqNode::new(
            OpCode::StructNew,
            inline_meta,
            NodeFlags::EMPTY,
            n_total.raw(),
            n_fee.raw(),
            0,
        ),
        transfer_ty,
        span,
    );
    let n_out = arena.push_node(
        UpqNode::new(
            OpCode::StructProj,
            inline_meta,
            NodeFlags::EMPTY,
            n_rec.raw(),
            0,
            0,
        ),
        TY_I64,
        span,
    );

    let mut locals = BTreeMap::new();
    locals.insert(n_fee.raw(), String::from("fee"));
    locals.insert(n_total.raw(), String::from("total"));
    locals.insert(n_rec.raw(), String::from("rec"));
    locals.insert(n_out.raw(), String::from("out_total"));
    module.fn_local_names.insert(fn_def_id, locals);
    module.functions.push(arena);

    let facts_first = extract_fn_ir_summary(&module, 0);
    let facts_second = extract_fn_ir_summary(&module, 0);
    assert!(
        !facts_first.is_empty(),
        "expected non-empty IR summary facts"
    );
    assert_eq!(
        facts_first, facts_second,
        "extract_fn_ir_summary must be deterministic across repeated calls"
    );
    assert!(facts_first.iter().any(|f| f == "fee == 5"));
    assert!(facts_first.iter().any(|f| f == "total == (amount + fee)"));
    assert!(facts_first.iter().any(|f| f == "rec.total == total"));
    assert!(facts_first.iter().any(|f| f == "rec.fee == fee"));
    assert!(
        facts_first
            .iter()
            .any(|f| f == "rec == Transfer(total: total, fee: fee)")
    );
    assert!(facts_first.iter().any(|f| f == "out_total == rec.total"));
}

#[test]
fn parse_contract_expr_strict_rejects_malformed_and_overflow() {
    let invalid_cases = [
        "",
        "   ",
        "x ==",
        "(x >= 0",
        "x >= 0)",
        "x @ y",
        "x == 1 2",
        "x == 999999999999999999999999999999",
        "x == 9223372036854775808",
        "x == -9223372036854775809",
    ];

    for expr in invalid_cases {
        let Err(err) = parse_contract_expr_strict(expr) else {
            panic!("malformed or overflowing contract `{expr}` must fail closed with Err");
        };
        assert!(
            !err.is_empty(),
            "expected non-empty diagnostic for invalid contract `{expr}`"
        );
    }
}

#[test]
fn extract_fn_ir_summary_oob_and_strict_parser_valid_contracts() {
    let empty_module = UpqModule::new("empty_summary_mod");
    assert!(extract_fn_ir_summary(&empty_module, 0).is_empty());
    assert!(extract_fn_ir_summary(&empty_module, 42).is_empty());

    let valid_cases = [
        "x >= 0 && (x + 1) > 0",
        "balance - fee >= 0",
        "delta >= -9223372036854775807",
    ];
    for expr in valid_cases {
        let term = parse_contract_expr_strict(expr)
            .unwrap_or_else(|e| panic!("valid contract `{expr}` should parse, got: {e}"));
        assert!(
            !matches!(term, Term::ConstBool(true) | Term::ConstInt(0)),
            "valid relational contract `{expr}` must not collapse to a trivial literal"
        );
    }
}

#[test]
fn extract_fn_ir_summary_covers_extended_scalar_select_tuple_and_enum_opcodes() {
    let mut module = UpqModule::new("ir_summary_101_opcodes");
    module.intern_default_types();
    let fn_def_id = 7u64;
    module
        .fn_param_names
        .insert(fn_def_id, vec![String::from("x")]);

    let mut arena = UpqFunctionArena::new(fn_def_id, 1);
    let inline_meta = NodeMeta::pack(
        ZoneTag::ZoneA,
        UnwindTier::NoUnwind,
        MultGrade::Unrestricted,
        OperandEnc::Inline3,
    );
    let span = DebugSpan { start: 0, end: 8 };

    let n_x = arena.push_node(
        UpqNode::new(OpCode::Param, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_I64,
        span,
    );
    let n_two = arena.push_node(
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY,
            2,
            0,
        ),
        TY_I64,
        span,
    );
    let n_flag = arena.push_node(
        UpqNode::new(OpCode::ConstBool, inline_meta, NodeFlags::EMPTY, 1, 0, 0),
        TY_BOOL,
        span,
    );
    let n_zero = arena.push_node(
        UpqNode::new(OpCode::ZeroInit, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_I64,
        span,
    );
    let n_neg = arena.push_node(
        UpqNode::new(OpCode::INeg, inline_meta, NodeFlags::EMPTY, n_x.raw(), 0, 0),
        TY_I64,
        span,
    );
    let n_q = arena.push_node(
        UpqNode::new(
            OpCode::IDivS,
            inline_meta,
            NodeFlags::EMPTY,
            n_x.raw(),
            n_two.raw(),
            0,
        ),
        TY_I64,
        span,
    );
    let n_r = arena.push_node(
        UpqNode::new(
            OpCode::IRemS,
            inline_meta,
            NodeFlags::EMPTY,
            n_x.raw(),
            n_two.raw(),
            0,
        ),
        TY_I64,
        span,
    );
    let n_chosen = arena.push_node(
        UpqNode::new(
            OpCode::Select,
            inline_meta,
            NodeFlags::EMPTY,
            n_flag.raw(),
            n_neg.raw(),
            n_q.raw(),
        ),
        TY_I64,
        span,
    );
    let n_pair = arena.push_node(
        UpqNode::new(
            OpCode::TupleNew,
            inline_meta,
            NodeFlags::EMPTY,
            n_q.raw(),
            n_r.raw(),
            NodeId::NONE.raw(),
        ),
        TY_I64,
        span,
    );
    let n_first = arena.push_node(
        UpqNode::new(
            OpCode::TupleProj,
            inline_meta,
            NodeFlags::EMPTY,
            n_pair.raw(),
            0,
            0,
        ),
        TY_I64,
        span,
    );
    let n_status = arena.push_node(
        UpqNode::new(
            OpCode::EnumNew,
            inline_meta,
            NodeFlags::EMPTY,
            2,
            n_r.raw(),
            0,
        ),
        TY_I64,
        span,
    );
    let n_tag = arena.push_node(
        UpqNode::new(
            OpCode::EnumTag,
            inline_meta,
            NodeFlags::EMPTY,
            n_status.raw(),
            0,
            0,
        ),
        TY_I64,
        span,
    );
    let n_payload = arena.push_node(
        UpqNode::new(
            OpCode::EnumPayload,
            inline_meta,
            NodeFlags::EMPTY,
            n_status.raw(),
            0,
            0,
        ),
        TY_I64,
        span,
    );
    // Non-scalar structural/control/proof opcodes must be handled explicitly without spurious equations.
    let _ = arena.push_node(
        UpqNode::new(OpCode::Nop, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_UNIT,
        span,
    );
    let _ = arena.push_node(
        UpqNode::new(OpCode::CostTick, inline_meta, NodeFlags::EMPTY, 1, 0, 0),
        TY_UNIT,
        span,
    );
    let _ = arena.push_node(
        UpqNode::new(OpCode::Fence, inline_meta, NodeFlags::EMPTY, 0, 0, 0),
        TY_UNIT,
        span,
    );

    let mut locals = BTreeMap::new();
    locals.insert(n_two.raw(), String::from("two"));
    locals.insert(n_flag.raw(), String::from("flag"));
    locals.insert(n_zero.raw(), String::from("zero"));
    locals.insert(n_neg.raw(), String::from("neg_x"));
    locals.insert(n_q.raw(), String::from("q"));
    locals.insert(n_r.raw(), String::from("r"));
    locals.insert(n_chosen.raw(), String::from("chosen"));
    locals.insert(n_pair.raw(), String::from("pair"));
    locals.insert(n_first.raw(), String::from("first"));
    locals.insert(n_status.raw(), String::from("status"));
    locals.insert(n_tag.raw(), String::from("tag"));
    locals.insert(n_payload.raw(), String::from("payload"));
    module.fn_local_names.insert(fn_def_id, locals);
    module.functions.push(arena);

    let facts = extract_fn_ir_summary(&module, 0);
    assert_eq!(facts, extract_fn_ir_summary(&module, 0));
    assert!(facts.iter().any(|f| f == "flag == true"));
    assert!(facts.iter().any(|f| f == "zero == 0"));
    assert!(facts.iter().any(|f| f == "neg_x == (0 - x)"));
    assert!(facts.iter().any(|f| f == "q == (x / two)"));
    assert!(facts.iter().any(|f| f == "r == (x % two)"));
    assert!(
        facts
            .iter()
            .any(|f| f == "chosen == (when flag { neg_x } else { q })")
    );
    assert!(facts.iter().any(|f| f == "pair.f0 == q"));
    assert!(facts.iter().any(|f| f == "pair.f1 == r"));
    assert!(facts.iter().any(|f| f == "pair == Tuple(q, r)"));
    assert!(facts.iter().any(|f| f == "first == pair.f0"));
    assert!(facts.iter().any(|f| f == "status.tag == 2"));
    assert!(facts.iter().any(|f| f == "tag == status.tag"));
    assert!(facts.iter().any(|f| f == "payload == status.payload"));
}

#[test]
fn portfolio_builtin_fails_closed_on_nonlinear_and_exhausted_budget() {
    let portfolio = SolverPortfolio::builtin_only(true);

    // 1. Nonlinear conjecture cannot be decided by Tier-1 QF_LIA engine -> must fail closed.
    let mut nonlinear_script = SmtScript::new(SmtLogic::QfLia);
    nonlinear_script.declare_const("x", Sort::Int);
    let nonlinear_conjecture =
        Term::ge(Term::mul(Term::var("x"), Term::var("x")), Term::int_val(0));
    let mut budget = VerifyBudget::tier1_default();
    let verdict = portfolio.verify_validity(&nonlinear_script, &nonlinear_conjecture, &mut budget);
    assert!(
        !verdict.is_verified(),
        "nonlinear obligation must never be falsely certified as Verified"
    );
    assert!(
        matches!(
            verdict,
            PortfolioVerdict::Failed {
                failure: VerificationFailure::UnknownVerdict { .. },
                ..
            }
        ),
        "expected UnknownVerdict for nonlinear obligation, got {verdict:?}"
    );

    // 2. Exhausted budget must fail closed even on a simple linear obligation.
    let mut linear_script = SmtScript::new(SmtLogic::QfLia);
    linear_script.declare_const("x", Sort::Int);
    linear_script.assert(Term::ge(Term::var("x"), Term::int_val(0)));
    let mut exhausted = VerifyBudget {
        max_op_count: 0,
        max_rlimit: 0,
        used_op_count: 0,
        used_rlimit: 0,
    };
    let linear_verdict = portfolio.verify_validity(
        &linear_script,
        &Term::ge(Term::var("x"), Term::int_val(0)),
        &mut exhausted,
    );
    assert!(
        !linear_verdict.is_verified(),
        "zero-budget portfolio query must fail closed instead of certifying Verified"
    );
}

#[test]
fn vc_pipeline_fails_closed_on_malformed_and_overflowing_contracts() {
    for (label, bad_expr) in [
        ("overflow_lit", "x == 999999999999999999999999999999"),
        ("unclosed_paren", "(x >= 0"),
    ] {
        let mut module = UpqModule::new("malformed_contract_mod");
        module.contracts.push(contract("always", label, bad_expr));
        let mut budget = VerifyBudget::tier1_default();
        let err = verify_module_vc_pipeline(&module, [0x55u8; 32], None, &mut budget)
            .expect_err("malformed contract must fail closed without issuing a GFC3 cert");
        assert!(
            matches!(err, VcGenError::ParseError { .. }),
            "expected VcGenError::ParseError for `{bad_expr}`, got {err:?}"
        );
    }
}
