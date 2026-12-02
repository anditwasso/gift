// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `cytron_ssa`.

use super::*;

const DIAMOND: &[(u32, u32)] = &[(0, 1), (0, 2), (1, 3), (2, 3)];
const LOOP: &[(u32, u32)] = &[(0, 1), (1, 2), (1, 3), (2, 1)];

fn b(id: u32) -> BlockId {
    BlockId(id)
}

fn mk_cfg(n: usize, edges: &[(u32, u32)]) -> (CfgGraph, DomTree) {
    let mut cfg = CfgGraph::new(n, b(0));
    for &(u, v) in edges {
        cfg.add_edge(b(u), b(v));
    }
    let dom = DomTree::compute(&cfg);
    (cfg, dom)
}

fn rop(var: u32, blk: u32, inst_idx: u32, is_def: bool, version: u32) -> RenamedOp {
    RenamedOp {
        var,
        block: b(blk),
        inst_idx,
        is_def,
        version,
    }
}

fn check_par_copy(copies: &[(u32, u32)], seq: &[(u32, u32)], init_pairs: &[(u32, i64)]) {
    let init: BTreeMap<u32, i64> = init_pairs.iter().copied().collect();
    let mut expected = init.clone();
    for &(dst, src) in copies {
        expected.insert(dst, *init.get(&src).expect("source initialized"));
    }
    let mut actual = init;
    for &(dst, src) in seq {
        let val = *actual.get(&src).expect("source initialized");
        actual.insert(dst, val);
    }
    for &(r, _) in init_pairs {
        assert_eq!(actual.get(&r), expected.get(&r));
    }
}

#[test]
fn diamond_dominance_frontiers() {
    let (cfg, dom) = mk_cfg(4, DIAMOND);
    let df = compute_dominance_frontiers(&cfg, &dom);
    assert!(df[0].is_empty() && df[3].is_empty());
    assert_eq!(
        (&df[1], &df[2]),
        (&BTreeSet::from([b(3)]), &BTreeSet::from([b(3)]))
    );
    for (idx, frontier) in df.iter().enumerate() {
        let blk = b(u32::try_from(idx).expect("small test CFG"));
        let expected: BTreeSet<BlockId> = dom.dominance_frontier(blk).iter().copied().collect();
        assert_eq!(frontier, &expected);
    }
}

#[test]
fn loop_dominance_frontiers_and_idf() {
    let (cfg, dom) = mk_cfg(4, LOOP);
    let df = compute_dominance_frontiers(&cfg, &dom);
    assert!(df[0].is_empty() && df[3].is_empty());
    assert_eq!(
        (&df[1], &df[2]),
        (&BTreeSet::from([b(1)]), &BTreeSet::from([b(1)]))
    );
    assert_eq!(
        compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)])),
        BTreeSet::from([b(1)])
    );
}

#[test]
fn nested_diamond_iterated_dominance_frontier() {
    let (cfg, dom) = mk_cfg(6, &[(0, 1), (0, 5), (1, 2), (1, 3), (2, 4), (3, 4), (4, 5)]);
    let df = compute_dominance_frontiers(&cfg, &dom);
    assert_eq!(
        (&df[2], &df[4]),
        (&BTreeSet::from([b(4)]), &BTreeSet::from([b(5)]))
    );
    assert_eq!(
        compute_iterated_dominance_frontier(&df, &BTreeSet::from([b(2)])),
        BTreeSet::from([b(4), b(5)])
    );
}

#[test]
fn minimal_ssa_diamond_phi_and_renaming() {
    let (cfg, dom) = mk_cfg(4, DIAMOND);
    let vars = BTreeMap::from([(
        0u32,
        vec![
            VarOp::def(b(0), 0),
            VarOp::def(b(1), 0),
            VarOp::use_at(b(2), 0),
            VarOp::use_at(b(3), 0),
        ],
    )]);
    let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
    assert_eq!(
        (ssa.total_phis(), ssa.version_counts.get(&0)),
        (1, Some(&3))
    );
    let b3_phis = ssa.phis_in(b(3));
    assert_eq!(b3_phis.len(), 1);
    assert_eq!((b3_phis[0].var, b3_phis[0].block), (0, b(3)));
    assert_eq!(b3_phis[0].incoming, vec![(b(1), 2), (b(2), 1)]);
    let phi_ver = b3_phis[0].result_version;
    assert_eq!(ssa.ops_in(b(0)), &[rop(0, 0, 0, true, 1)]);
    assert_eq!(ssa.ops_in(b(1)), &[rop(0, 1, 0, true, 2)]);
    assert_eq!(ssa.ops_in(b(2)), &[rop(0, 2, 0, false, 1)]);
    assert_eq!(ssa.ops_in(b(3)), &[rop(0, 3, 0, false, phi_ver)]);
}

#[test]
fn minimal_ssa_loop_backedge_and_same_inst_use_before_def() {
    let (cfg, dom) = mk_cfg(4, LOOP);
    let vars = BTreeMap::from([(
        7u32,
        vec![
            VarOp::def(b(0), 0),
            VarOp::use_at(b(1), 0),
            VarOp::def(b(2), 0),
            VarOp::use_at(b(2), 0),
            VarOp::use_at(b(3), 0),
        ],
    )]);
    let ssa = construct_minimal_ssa(&cfg, &dom, &vars);
    assert_eq!(ssa.total_phis(), 1);
    let b1_phis = ssa.phis_in(b(1));
    assert_eq!((b1_phis.len(), b1_phis[0].result_version), (1, 2));
    assert_eq!(b1_phis[0].incoming, vec![(b(0), 1), (b(2), 3)]);
    assert_eq!(
        ssa.ops_in(b(2)),
        &[rop(7, 2, 0, false, 2), rop(7, 2, 0, true, 3)]
    );
    assert_eq!(ssa.ops_in(b(3))[0].version, 2);
}

#[test]
fn pruned_ssa_omits_dead_phi() {
    let (cfg, dom) = mk_cfg(4, DIAMOND);
    let vars = BTreeMap::from([(1u32, vec![VarOp::def(b(1), 0), VarOp::def(b(2), 0)])]);
    assert_eq!(
        construct_minimal_ssa(&cfg, &dom, &vars).phis_in(b(3)).len(),
        1
    );
    assert_eq!(construct_pruned_ssa(&cfg, &dom, &vars).total_phis(), 0);
}

#[test]
fn parallel_copy_two_cycle_swap() {
    let copies = [(1, 2), (2, 1)];
    let seq = sequentialize_parallel_copies(&copies, 99);
    assert_eq!(seq, vec![(99, 1), (1, 2), (2, 99)]);
    check_par_copy(&copies, &seq, &[(1, 100), (2, 200)]);
}

#[test]
fn parallel_copy_three_cycle_and_chain() {
    let copies = [(1, 2), (2, 3), (3, 1), (4, 1), (5, 5)];
    let seq = sequentialize_parallel_copies(&copies, 99);
    assert_eq!((seq.len(), seq[0]), (5, (4, 1)));
    check_par_copy(
        &copies,
        &seq,
        &[(1, 10), (2, 20), (3, 30), (4, 40), (5, 50)],
    );
}

#[test]
fn parallel_copy_multiple_disjoint_cycles_reuse_single_tmp() {
    let copies = [(1, 2), (2, 1), (3, 4), (4, 3), (5, 6), (6, 7)];
    let seq = sequentialize_parallel_copies(&copies, 99);
    assert_eq!(seq.len(), 8);
    assert!(seq.iter().any(|&(d, _)| d == 99));
    check_par_copy(
        &copies,
        &seq,
        &[
            (1, 11),
            (2, 22),
            (3, 33),
            (4, 44),
            (5, 55),
            (6, 66),
            (7, 77),
        ],
    );
}

#[test]
fn parallel_copy_acyclic_needs_no_tmp() {
    let copies = [(3, 4), (2, 3), (1, 2), (10, 4)];
    let seq = sequentialize_parallel_copies(&copies, 99);
    assert_eq!(seq.len(), 4);
    assert!(seq.iter().all(|&(d, s)| d != 99 && s != 99));
    check_par_copy(&copies, &seq, &[(1, 1), (2, 2), (3, 3), (4, 4), (10, 10)]);
}
