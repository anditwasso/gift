// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `pass_manager` (part 3: per-pass toggles & PassManager equivalence).

use super::tests_p2::build_full_pipeline_module;
use super::*;

#[test]
fn per_pass_toggles_isolate_each_stage() {
    let base = build_full_pipeline_module();

    // All disabled -> exact no-op.
    let mut m_none = base.clone();
    let r_none = run_unified_pipeline(&mut m_none, PassPipelineConfig::none());
    assert_eq!(r_none, PassPipelineReport::default());
    assert_eq!(m_none, base);

    // IPO only.
    let mut m_ipo = base.clone();
    let r_ipo = run_unified_pipeline(
        &mut m_ipo,
        PassPipelineConfig {
            enable_ipo: true,
            ..PassPipelineConfig::none()
        },
    );
    assert!(r_ipo.ipo_inlined >= 1);
    assert_eq!(r_ipo.sccp_folded, 0);
    assert_eq!(r_ipo.gvn_eliminated, 0);
    assert_eq!(r_ipo.egraph_rewrites, 0);
    assert_eq!(r_ipo.loops_detected, 0);
    assert_eq!(r_ipo.sroa_promoted, 0);
    assert_eq!(r_ipo.gcm_hoisted, 0);
    assert_eq!(r_ipo.slp_packs, 0);
    assert_eq!(r_ipo.dce_eliminated, 0);

    // SCCP/GVN only.
    let mut m_sg = base.clone();
    let r_sg = run_unified_pipeline(
        &mut m_sg,
        PassPipelineConfig {
            enable_sccp_gvn: true,
            ..PassPipelineConfig::none()
        },
    );
    assert_eq!(r_sg.ipo_inlined, 0);
    assert!(r_sg.sccp_folded >= 1);
    assert!(r_sg.gvn_eliminated >= 1);
    assert_eq!(r_sg.egraph_rewrites, 0);
    assert_eq!(r_sg.dce_eliminated, 0);

    // E-Graph only.
    let mut m_eg = base.clone();
    let r_eg = run_unified_pipeline(
        &mut m_eg,
        PassPipelineConfig {
            enable_egraph: true,
            ..PassPipelineConfig::none()
        },
    );
    assert_eq!(r_eg.ipo_inlined, 0);
    assert_eq!(r_eg.sccp_folded, 0);
    assert_eq!(r_eg.gvn_eliminated, 0);
    assert!(r_eg.egraph_rewrites >= 1);
    assert_eq!(r_eg.dce_eliminated, 0);

    // LoopOpt only.
    let mut m_loop = base.clone();
    let r_loop = run_unified_pipeline(
        &mut m_loop,
        PassPipelineConfig {
            enable_loop_opt: true,
            ..PassPipelineConfig::none()
        },
    );
    assert!(r_loop.loops_detected >= 1);
    assert_eq!(r_loop.total_mutations(), 0);
    assert_eq!(m_loop, base);

    // GCM only.
    let mut m_gcm = base.clone();
    let r_gcm = run_unified_pipeline(
        &mut m_gcm,
        PassPipelineConfig {
            enable_gcm: true,
            ..PassPipelineConfig::none()
        },
    );
    assert!(r_gcm.gcm_hoisted >= 1);
    assert_eq!(r_gcm.ipo_inlined, 0);
    assert_eq!(r_gcm.sccp_folded, 0);
    assert_eq!(r_gcm.dce_eliminated, 0);

    // DCE only (must not fold constants or run E-Graph).
    let mut m_dce = base.clone();
    let r_dce = run_unified_pipeline(
        &mut m_dce,
        PassPipelineConfig {
            enable_dce: true,
            ..PassPipelineConfig::none()
        },
    );
    assert!(r_dce.dce_eliminated >= 1);
    assert_eq!(r_dce.ipo_inlined, 0);
    assert_eq!(r_dce.sccp_folded, 0);
    assert_eq!(r_dce.gvn_eliminated, 0);
    assert_eq!(r_dce.egraph_rewrites, 0);
    assert_eq!(r_dce.gcm_hoisted, 0);
}

#[test]
fn pass_manager_matches_free_function() {
    let mut m1 = build_full_pipeline_module();
    let mut m2 = m1.clone();
    let cfg = PassPipelineConfig::o3();

    let r1 = PassManager::new(cfg).run(&mut m1);
    let r2 = run_unified_pipeline(&mut m2, cfg);

    assert_eq!(r1, r2);
    assert_eq!(m1, m2);
}
