// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `ssa_graph_color` (part 2: tight budget, chordal PEO, and operand extraction).

use super::tests_p1::*;
use super::*;
use gift_ir::module::{CfgBuilder, TY_I64};
use gift_ir::span::DebugSpan;
use gift_ir::upq::MultGrade;

#[test]
fn tight_budget_exercises_freeze_and_potential_spill_safely() {
    let mut cfg = single_block_cfg();
    let v: Vec<NodeId> = (10u64..16).map(|i| emit_const(&mut cfg, i)).collect();
    let s0 = emit_pure(&mut cfg, OpCode::Select, v[0].raw(), v[1].raw(), v[2].raw());
    let s1 = emit_pure(&mut cfg, OpCode::Select, v[3].raw(), v[4].raw(), v[5].raw());
    let sum = emit_pure(&mut cfg, OpCode::IAdd, s0.raw(), s1.raw(), 0);
    emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);
    let arena = cfg.finish(14, 1);
    let (graph, plan) = (
        build_interference_graph(&arena),
        allocate_registers_irc(&arena, 3),
    );
    assert!(plan.spill_slots >= 1 && verify_irc_coloring(&graph, &plan));
}

#[test]
fn verifier_rejects_conflicting_register_assignment() {
    let mut cfg = single_block_cfg();
    let (a, b) = (emit_const(&mut cfg, 1), emit_const(&mut cfg, 2));
    let sum = emit_pure(&mut cfg, OpCode::IAdd, a.raw(), b.raw(), 0);
    emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);
    let arena = cfg.finish(15, 1);
    let graph = build_interference_graph(&arena);
    let mut plan = allocate_registers_irc(&arena, ALLOCATABLE_REGS.len());
    assert!(verify_irc_coloring(&graph, &plan));
    plan.locations[b.index()] = plan.locations[a.index()];
    assert!(!verify_irc_coloring(&graph, &plan));
}

#[test]
fn lex_bfs_peo_exact_coloring_on_chordal_ssa_graph() {
    let graph = graph_from_edges(
        &[0, 1, 2, 3, 4],
        &[(0, 1), (0, 2), (1, 2), (1, 3), (2, 3), (2, 4)],
    );
    let peo = lex_bfs_peo(&graph);
    assert!(peo.len() == 5 && is_perfect_elimination_order(&graph, &peo));
    let plan = color_chordal_ssa_peo(&graph, 5, 3).expect("chordal chi=3 fits k=3");
    assert_eq!(
        (plan.spill_slots, plan.actual_spills, plan.register_assigned),
        (0, 0, 5)
    );
    assert!(verify_irc_coloring(&graph, &plan) && color_chordal_ssa_peo(&graph, 5, 2).is_none());
}

#[test]
fn lex_bfs_peo_rejects_non_chordal_cycles_and_irc_falls_back() {
    let c4 = graph_from_edges(&[0, 1, 2, 3], &[(0, 1), (1, 2), (2, 3), (3, 0)]);
    assert!(
        !is_perfect_elimination_order(&c4, &lex_bfs_peo(&c4))
            && color_chordal_ssa_peo(&c4, 4, 4).is_none()
    );
    let c5 = graph_from_edges(&[0, 1, 2, 3, 4], &[(0, 1), (1, 2), (2, 3), (3, 4), (4, 0)]);
    assert!(
        !is_perfect_elimination_order(&c5, &lex_bfs_peo(&c5))
            && color_chordal_ssa_peo(&c5, 5, 4).is_none()
    );
    let mut irc = IrcState::new(&c5, 3);
    irc.run();
    let plan = irc.build_plan(5, 3);
    assert!(plan.spill_slots == 0 && verify_irc_coloring(&c5, &plan));
}

#[test]
fn chordal_peo_achieves_exact_chromatic_number_and_coalesces_moves() {
    let mut p4 = graph_from_edges(&[0, 1, 2, 3], &[(0, 2), (2, 3), (3, 1)]);
    p4.add_move_edge(0, 3);
    assert!(is_perfect_elimination_order(&p4, &lex_bfs_peo(&p4)));
    let plan = color_chordal_ssa_peo(&p4, 4, 2).expect("P_4 has chi=2");
    assert_eq!((plan.spill_slots, plan.moves_coalesced), (0, 1));
    assert!(plan.locations[0] == plan.locations[3] && verify_irc_coloring(&p4, &plan));
}

#[test]
fn chordal_clique_exceeding_k_triggers_none_for_irc_fallback() {
    let mut k5 = InterferenceGraph::default();
    for u in 0u32..5 {
        for v in (u + 1)..5 {
            k5.add_interference(u, v);
        }
    }
    assert!(
        is_perfect_elimination_order(&k5, &lex_bfs_peo(&k5))
            && color_chordal_ssa_peo(&k5, 5, 4).is_none()
    );
    let exact = color_chordal_ssa_peo(&k5, 5, 5).expect("K_5 fits k=5");
    assert_eq!((exact.spill_slots, exact.register_assigned), (0, 5));
    assert!(verify_irc_coloring(&k5, &exact));
}

#[test]
fn allocate_registers_irc_uses_chordal_fast_path_with_abi_coalescing() {
    let mut cfg = CfgBuilder::new();
    let (b0, b1, b2, b3) = (
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
        cfg.new_block(),
    );
    for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] {
        cfg.add_edge(src, dst);
    }
    cfg.switch_to_block(b0);
    let p0 = emit_pure(&mut cfg, OpCode::Param, 0, 0, 0);
    let cond = emit_const(&mut cfg, 1);
    emit_term(&mut cfg, OpCode::Branch, cond.raw(), b1.raw(), b2.raw());
    cfg.switch_to_block(b1);
    let k1 = emit_const(&mut cfg, 7);
    let v1 = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), k1.raw(), 0);
    emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
    cfg.switch_to_block(b2);
    let k2 = emit_const(&mut cfg, 9);
    let v2 = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), k2.raw(), 0);
    emit_term(&mut cfg, OpCode::Jump, b3.raw(), 0, 0);
    cfg.switch_to_block(b3);
    let phi = emit_phi(&mut cfg, &[b1.raw(), v1.raw(), b2.raw(), v2.raw()]);
    emit_term(&mut cfg, OpCode::Return, phi.raw(), 0, 0);
    let arena = cfg.finish(16, 1);
    let graph = build_interference_graph(&arena);
    assert!(is_perfect_elimination_order(&graph, &lex_bfs_peo(&graph)));
    for k in [ALLOCATABLE_REGS.len(), 2] {
        let plan = allocate_registers_irc(&arena, k);
        assert_eq!(
            (plan.spill_slots, plan.actual_spills, plan.potential_spills),
            (0, 0, 0)
        );
        assert_eq!(
            (
                plan.register_assigned,
                plan.register_hit_rate_pct(),
                plan.distinct_registers_used(),
                plan.moves_coalesced
            ),
            (plan.total_values, 100, 2, 2)
        );
        assert_eq!(
            plan.locations[p0.index()],
            Some(Location::Reg(ALLOCATABLE_REGS[0]))
        );
        assert_eq!(
            plan.locations[phi.index()],
            Some(Location::Reg(ALLOCATABLE_REGS[0]))
        );
        assert_eq!(plan.locations[v1.index()], plan.locations[phi.index()]);
        assert_eq!(plan.locations[v2.index()], plan.locations[phi.index()]);
        assert!(verify_irc_coloring(&graph, &plan));
    }
}

#[test]
fn operand_extraction_ignores_inline_agg_tag_and_unused_call_zero_slots() {
    let mut cfg = single_block_cfg();
    let (n0, n1) = (emit_const(&mut cfg, 11), emit_const(&mut cfg, 22));
    let call0 = cfg.emit(
        UpqNode::new(
            OpCode::Call,
            meta(MultGrade::Unrestricted, OperandEnc::Inline3),
            NodeFlags::EMPTY,
            5,
            0,
            0,
        ),
        TY_I64,
        DebugSpan::DUMMY,
    );
    let agg = emit_pure(&mut cfg, OpCode::StructNew, 0, n1.raw(), 0);
    let sum = emit_pure(&mut cfg, OpCode::IAdd, call0.raw(), agg.raw(), 0);
    emit_term(&mut cfg, OpCode::Return, sum.raw(), 0, 0);
    let arena = cfg.finish(99, 1);
    let graph = build_interference_graph(&arena);
    assert_eq!(graph.use_counts.get(&n0.raw()).copied().unwrap_or(0), 0);
    assert_eq!(graph.use_counts.get(&n1.raw()).copied().unwrap_or(0), 1);
}
