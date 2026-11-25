workspace "v1_0_spine_suite" "C4 Context & Container Architecture for v1_0_spine_suite v1.0.0" {
    model {
        actor_client = person "Operator / API Client" "Interacts with v1_0_spine_suite"
        sys_v1_0_spine_suite = softwareSystem "v1_0_spine_suite" "Pure Unified Gift v1.0 System" {
            c4_mod_compliance_audit_pipeline = container "Module compliance.audit_pipeline (03_effectful_audit_pipeline.gift)" "Gift component" "Gift v1.0 Module"
            c4_mod_finance_escrow = container "Module finance.escrow (02_verified_escrow_design.gift)" "Gift component" "Gift v1.0 Module"
            c4_mod_finance_settlement = container "Module finance.settlement (01_settlement_engine.gift)" "Gift component" "Gift v1.0 Module"
            c4_mod_tests_adversarial_negatives = container "Module tests.adversarial_negatives (04_adversarial_negatives.gift)" "Gift component" "Gift v1.0 Module"
            cnt_core_m0 = container "Zone A: core_m0 Pure Kernel (1 designs, 16 pure fns)" "Gift container" "Gift v1.0 / Rust 2024"
            cnt_dist_m2 = container "Zone B: dist_m2 Effectful Orchestrator (4 effectful fns)" "Gift container" "Gift v1.0 / Rust 2024"
            cnt_wall2_kernel = container "Wall 2 Proof & Conservation Kernel (GFC1 v2)" "Gift container" "Gift v1.0 / Rust 2024"
            cnt_zone_c_host = container "Zone C: Typed HostAdapter Boundary (0 FFI adapters)" "Gift container" "Gift v1.0 / Rust 2024"
        }
        ext_eff_Audit = softwareSystem "External Audit Service (Effect Target)" "External dependency or effect target" "External"

        actor_client -> cnt_dist_m2 "Invokes commands & queries [Gift ABI]" "Sync"
        c4_mod_compliance_audit_pipeline -> cnt_dist_m2 "hosted in" "Sync"
        c4_mod_finance_escrow -> cnt_core_m0 "hosted in" "Sync"
        c4_mod_finance_settlement -> cnt_core_m0 "hosted in" "Sync"
        c4_mod_tests_adversarial_negatives -> cnt_dist_m2 "hosted in" "Sync"
        cnt_core_m0 -> cnt_wall2_kernel "Verified by conservation invariants [GFC1]" "Async / Boundary"
        cnt_dist_m2 -> cnt_core_m0 "Dispatches pure steps [Zero-Alloc Step ABI]" "Sync"
        cnt_dist_m2 -> cnt_zone_c_host "Delegates capability effects [CPS / OneShotLease]" "Async / Boundary"
        cnt_zone_c_host -> ext_eff_Audit "Taint-checked HostAdapter bridge" "Async / Boundary"
    }
    views {
        systemContext sys_v1_0_spine_suite "SystemContext" {
            include *
            autoLayout
        }
        container sys_v1_0_spine_suite "Containers" {
            include *
            autoLayout
        }
        styles {
            element "Person" {
                shape Person
                background #08427b
                color #ffffff
            }
            element "Container" {
                shape RoundedBox
                background #438dd5
                color #ffffff
            }
            element "External" {
                background #999999
                color #ffffff
            }
        }
    }
}
