// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `dom`.

use super::*;

const fn b(id: u32) -> BlockId {
    BlockId(id)
}
fn ids(xs: &[u32]) -> Vec<BlockId> {
    xs.iter().map(|&x| b(x)).collect()
}
fn cfg_from(adj: &[&[u32]]) -> CfgView {
    CfgView::from_succs(b(0), adj.iter().map(|s| ids(s)).collect())
}

fn assert_strategies_agree(cfg: &CfgView) -> DomTree {
    let semi = DomTree::compute_with_strategy(cfg, DomStrategy::SemiNca);
    let blt = DomTree::compute_with_strategy(cfg, DomStrategy::BalancedLengauerTarjan);
    assert_eq!(semi.idoms(), blt.idoms(), "Semi-NCA and BLT idom mismatch");
    for i in 0..cfg.num_blocks() {
        let blk = b(i as u32);
        assert_eq!(
            semi.dom_children(blk),
            blt.dom_children(blk),
            "dom_children mismatch at {blk:?}"
        );
        assert_eq!(
            semi.dominance_frontier(blk),
            blt.dominance_frontier(blk),
            "df mismatch at {blk:?}"
        );
    }
    DomTree::compute(cfg)
}

fn check_idoms(dom: &DomTree, pairs: &[(u32, u32)]) {
    for &(blk, parent) in pairs {
        assert_eq!(dom.idom(b(blk)), b(parent));
    }
}

fn check_df(dom: &DomTree, pairs: &[(u32, &[u32])]) {
    for &(blk, df) in pairs {
        assert_eq!(dom.dominance_frontier(b(blk)), ids(df));
    }
}

#[test]
fn diamond_cfg_dom_and_frontiers() {
    let cfg = cfg_from(&[&[1, 2], &[3], &[3], &[]]);
    let dom = assert_strategies_agree(&cfg);
    assert_eq!(dom.strategy(), DomStrategy::SemiNca);
    assert_eq!(dom.idom(b(0)), BlockId::NONE);
    check_idoms(&dom, &[(1, 0), (2, 0), (3, 0)]);
    assert_eq!(dom.dom_children(b(0)), ids(&[1, 2, 3]));
    assert!(dom.dominates(b(0), b(3)) && !dom.dominates(b(1), b(3)) && !dom.dominates(b(2), b(3)));
    check_df(&dom, &[(0, &[]), (1, &[3]), (2, &[3]), (3, &[])]);
    let loops = compute_loops(&cfg, &dom);
    assert!(loops.is_reducible() && loops.loop_headers().is_empty());
}

#[test]
fn linear_chain_and_unreachable_block() {
    let mut cfg = CfgView::new(6, b(0));
    for (u, v) in [(0, 1), (1, 2), (2, 3), (3, 4), (5, 3)] {
        cfg.add_edge(b(u), b(v));
    }
    let dom = assert_strategies_agree(&cfg);
    assert_eq!(dom.reachable_count(), 5);
    assert!(!dom.is_reachable(b(5)) && dom.idom(b(5)) == BlockId::NONE);
    for i in 1..5 {
        assert_eq!(dom.idom(b(i)), b(i - 1));
        assert!(dom.strictly_dominates(b(0), b(i)));
        assert_eq!(dom.dominance_frontier(b(i)), &[]);
    }
    assert_eq!(dom.dominance_frontier(b(0)), &[]);
}

#[test]
fn nested_natural_loops_and_depths() {
    let cfg = cfg_from(&[&[1], &[2, 5], &[3, 4], &[2], &[1], &[]]);
    let dom = assert_strategies_agree(&cfg);
    check_idoms(&dom, &[(1, 0), (2, 1), (3, 2), (4, 2), (5, 1)]);
    check_df(&dom, &[(1, &[1]), (2, &[1, 2]), (3, &[2]), (4, &[1])]);
    let forest = compute_loops(&cfg, &dom);
    assert!(forest.is_reducible() && forest.loop_headers() == ids(&[1, 2]));
    let outer = forest.loop_by_header(b(1)).expect("outer loop");
    assert_eq!(
        (outer.depth, outer.parent_header, &outer.blocks),
        (1, BlockId::NONE, &ids(&[1, 2, 3, 4]))
    );
    let inner = forest.loop_by_header(b(2)).expect("inner loop");
    assert_eq!(
        (inner.depth, inner.parent_header, &inner.blocks),
        (2, b(1), &ids(&[2, 3]))
    );
    for (blk, depth) in [(0, 0), (1, 1), (2, 2), (3, 2), (4, 1), (5, 0)] {
        assert_eq!(forest.loop_depth(b(blk)), depth);
    }
}

#[test]
fn irreducible_two_entry_loop_detected() {
    let cfg = cfg_from(&[&[1, 2], &[2, 3], &[1, 3], &[]]);
    let dom = assert_strategies_agree(&cfg);
    check_idoms(&dom, &[(1, 0), (2, 0), (3, 0)]);
    check_df(&dom, &[(1, &[2, 3]), (2, &[1, 3])]);
    let forest = compute_loops(&cfg, &dom);
    assert!(
        !forest.is_reducible(),
        "two-entry cycle must be flagged irreducible"
    );
    assert_eq!(forest.irreducible_sccs.len(), 1);
    assert!(forest.loop_headers().is_empty());
    let irr = &forest.sccs[forest.irreducible_sccs[0]];
    assert!(irr.is_cyclic && irr.blocks == ids(&[1, 2]));
}

#[test]
fn hybrid_threshold_switches_to_blt_above_4096() {
    let n = SEMI_NCA_THRESHOLD + 4;
    let mut cfg = CfgView::new(n, b(0));
    for i in 0..(n - 1) {
        cfg.add_edge(b(i as u32), b((i + 1) as u32));
        if i + 2 < n && i % 64 == 0 {
            cfg.add_edge(b(i as u32), b((i + 2) as u32));
        }
    }
    let dom = DomTree::compute(&cfg);
    assert_eq!(dom.strategy(), DomStrategy::BalancedLengauerTarjan);
    assert_eq!(dom.reachable_count(), n);
    assert_eq!(
        dom.idoms(),
        DomTree::compute_with_strategy(&cfg, DomStrategy::SemiNca).idoms()
    );
}
