// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `liveness_layout` (part 2: loop layout, record packing & empty inputs).

use super::tests_p1::{TestCfg, field};
use super::*;
use crate::module::TY_BOOL;
use crate::upq::UnwindTier;

#[test]
fn pettis_hansen_prioritizes_loop_body_chain_over_cold_error_exit() {
    let mut g = TestCfg::new();
    let [b0, b1, b2, b3, b4] = g.blocks();
    g.at(b0);
    let cond = g.param(0, TY_BOOL);
    g.jump(b1);
    g.at(b1);
    g.branch(cond, b2, b3);
    g.at(b2);
    g.term(OpCode::Unreachable, UnwindTier::NoUnwind, 0, 0, 0);
    g.at(b3);
    let res_val = g.i64(1);
    g.branch(cond, b1, b4);
    g.at(b4);
    g.ret(res_val);
    g.edges(&[(b0, b1), (b1, b2), (b1, b3), (b3, b1), (b3, b4)]);

    let arena = g.finish(11);
    let plan = plan_pettis_hansen_layout(&arena);
    assert_eq!(plan.ordered_blocks.first().copied(), Some(0));
    assert_eq!(plan.ordered_blocks.last().copied(), Some(2));
    assert_eq!(plan.cold_blocks, vec![2]);
    assert!(plan.fallthrough_edges >= 1);
    assert_eq!(plan, plan_pettis_hansen_layout(&arena));
}

#[test]
fn pack_record_eliminates_internal_padding_and_preserves_ties() {
    let specs = [
        field("flag_a", 1, 1, 10, false),
        field("id_first", 8, 8, 10, false),
        field("tag", 2, 2, 10, false),
        field("count", 4, 4, 10, false),
        field("id_second", 8, 8, 10, false),
        field("flag_b", 1, 1, 10, false),
    ];
    let layout = pack_record_layout(&specs, &[]);
    let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
    let offsets: Vec<u32> = layout.fields.iter().map(|f| f.offset).collect();
    assert_eq!(
        names,
        vec!["id_first", "id_second", "count", "tag", "flag_a", "flag_b"]
    );
    assert_eq!(offsets, vec![0, 8, 16, 20, 22, 23]);
    assert_eq!(
        (
            layout.total_size,
            layout.total_align,
            layout.padding_bytes,
            layout.cache_lines
        ),
        (24, 8, 0, 1)
    );
}

#[test]
fn pack_record_groups_high_affinity_hot_fields_in_same_cache_line() {
    let specs: Vec<FieldSpec> = (0..10u32)
        .map(|i| {
            field(
                &format!("f{i}"),
                8,
                8,
                if i == 0 || i == 9 { 100 } else { 5 },
                false,
            )
        })
        .collect();
    let layout = pack_record_layout(&specs, &[(0, 9, 500)]);
    assert_eq!(
        (
            layout.total_size,
            layout.total_align,
            layout.padding_bytes,
            layout.cache_lines
        ),
        (80, 8, 0, 2)
    );
    let line_of = |name: &str| {
        layout
            .fields
            .iter()
            .find(|f| f.name == name)
            .map(|f| f.cache_line)
    };
    assert_eq!(line_of("f0"), Some(0));
    assert_eq!(line_of("f9"), Some(0));
}

#[test]
fn pack_record_isolates_concurrent_write_fields_on_128_byte_boundaries() {
    let specs = [
        field("read_mostly_id", 8, 8, 50, false),
        field("writer_a_seq", 8, 8, 100, true),
        field("writer_b_seq", 8, 8, 100, true),
    ];
    let layout = pack_record_layout(&specs, &[]);
    assert_eq!(layout.total_align, FALSE_SHARING_ISOLATION_BYTES);
    assert_eq!(
        (layout.fields[0].name.as_str(), layout.fields[0].offset),
        ("read_mostly_id", 0)
    );
    for (i, (name, expected_off)) in [("writer_a_seq", 128), ("writer_b_seq", 256)]
        .into_iter()
        .enumerate()
    {
        let f = &layout.fields[i + 1];
        assert_eq!((f.name.as_str(), f.offset), (name, expected_off));
        assert!(f.offset.is_multiple_of(128) && f.concurrent_write);
    }
    assert_eq!((layout.total_size, layout.cache_lines), (384, 6));
}

#[test]
fn empty_inputs_handled_deterministically() {
    let empty = UpqFunctionArena::new(99, 1);
    let liveness = compute_liveness_and_last_uses(&empty);
    assert!(
        liveness.converged
            && liveness.live_in.is_empty()
            && liveness.live_out.is_empty()
            && liveness.last_use_nodes.is_empty()
    );

    let plan = plan_pettis_hansen_layout(&empty);
    assert!(
        plan.ordered_blocks.is_empty()
            && plan.cold_blocks.is_empty()
            && plan.fallthrough_edges == 0
    );

    let layout = pack_record_layout(&[], &[]);
    assert!(layout.fields.is_empty());
    assert_eq!(
        (
            layout.total_size,
            layout.total_align,
            layout.padding_bytes,
            layout.cache_lines
        ),
        (0, 1, 0, 0)
    );
}
