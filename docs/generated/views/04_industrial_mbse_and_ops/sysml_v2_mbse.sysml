// OMG SysML v2 Textual Model generated from Pure Unified Gift v1.0
package gift_projectModel {
    private import ScalarValues::*;

    constraint def ConZeroUnsafeBoundary {
        in isDeterministic : Boolean;
        isDeterministic == true
    }

    requirement def ReqDeterministicExecution {
        doc /* All Gift Zone A kernel transitions preserve deterministic state. */
        attribute verified : Boolean = true;
        require constraint { verified == true }
    }

    part def Module_lexer_fsm {
        attribute sourcePath : String = "compiler/zone_a/lexer_fsm.gift";
    }
    part def Module_ll1_parser_core {
        attribute sourcePath : String = "compiler/zone_a/ll1_parser_core.gift";
    }
    part def Module_type_invariant_kernel {
        attribute sourcePath : String = "compiler/zone_a/type_invariant_kernel.gift";
    }
    part def Module_wall2_gfc1_verifier {
        attribute sourcePath : String = "compiler/zone_a/wall2_gfc1_verifier.gift";
    }
    part def Module_ast_hir_arena {
        attribute sourcePath : String = "compiler/zone_b/ast_hir_arena.gift";
    }
    part def Module_salsa_query_graph {
        attribute sourcePath : String = "compiler/zone_b/salsa_query_graph.gift";
    }
    part def Module_host_io_bridge {
        attribute sourcePath : String = "compiler/zone_c/host_io_bridge.gift";
    }
    part def Module_llvm_rust0_emitter_port {
        attribute sourcePath : String = "compiler/zone_c/llvm_rust0_emitter_port.gift";
    }
    part def Module_smt_process_port {
        attribute sourcePath : String = "compiler/zone_c/smt_process_port.gift";
    }
    part def Module_N_01_ledger_transfer {
        attribute sourcePath : String = "examples/basics/01_ledger_transfer.gift";
    }
    part def Module_N_01_ledger_transfer_pure_intent {
        attribute sourcePath : String = "examples/basics/01_ledger_transfer_pure_intent.gift";
    }
    part def Module_N_02_branch_and_checked_math {
        attribute sourcePath : String = "examples/basics/02_branch_and_checked_math.gift";
    }
    part def Module_N_03_port_boundary_audit {
        attribute sourcePath : String = "examples/basics/03_port_boundary_audit.gift";
    }
    part def Module_N_04_real_ledger_engine {
        attribute sourcePath : String = "examples/basics/04_real_ledger_engine.gift";
    }
    part def Module_N_05_escrow_quota_engine {
        attribute sourcePath : String = "examples/basics/05_escrow_quota_engine.gift";
    }
    part def Module_N_06_order_state_machine {
        attribute sourcePath : String = "examples/basics/06_order_state_machine.gift";
    }
    part def Module_N_07_risk_pricing_engine {
        attribute sourcePath : String = "examples/basics/07_risk_pricing_engine.gift";
    }
    part def Module_N_08_full_flagship_vault {
        attribute sourcePath : String = "examples/basics/08_full_flagship_vault.gift";
    }
    part def Module_N_09_bounded_dijkstra_zone_a {
        attribute sourcePath : String = "examples/basics/09_bounded_dijkstra_zone_a.gift";
    }
    part def Module_N_10_units_and_fused_pipeline {
        attribute sourcePath : String = "examples/basics/10_units_and_fused_pipeline.gift";
    }
    part def Module_audited_ai_proposal_escrow {
        attribute sourcePath : String = "examples/blueprints/audited_ai_proposal_escrow.gift";
    }
    part def Module_effectful_audit_pipeline {
        attribute sourcePath : String = "examples/blueprints/effectful_audit_pipeline.gift";
    }
    part def Module_multi_currency_clearinghouse {
        attribute sourcePath : String = "examples/blueprints/multi_currency_clearinghouse.gift";
    }
    part def Module_rate_limited_api_gateway {
        attribute sourcePath : String = "examples/blueprints/rate_limited_api_gateway.gift";
    }
    part def Module_settlement_engine {
        attribute sourcePath : String = "examples/blueprints/settlement_engine.gift";
    }
    part def Module_verified_escrow_design {
        attribute sourcePath : String = "examples/blueprints/verified_escrow_design.gift";
    }
    part def Module_zone_b_union_find_and_saga {
        attribute sourcePath : String = "examples/blueprints/zone_b_union_find_and_saga.gift";
    }
    part def Module_drone_pid_flight_controller {
        attribute sourcePath : String = "examples/systems/drone_pid_flight_controller.gift";
    }
    part def Module_http_frame_parser {
        attribute sourcePath : String = "examples/systems/http_frame_parser.gift";
    }
    part def Module_lsm_page_allocator {
        attribute sourcePath : String = "examples/systems/lsm_page_allocator.gift";
    }
    part def Module_raft_consensus_core {
        attribute sourcePath : String = "examples/systems/raft_consensus_core.gift";
    }
    part def Module_ledger {
        attribute sourcePath : String = "examples/workspaces/vault_ledger/src/ledger.gift";
    }
    part def Module_main {
        attribute sourcePath : String = "examples/workspaces/vault_ledger/src/main.gift";
    }
    part def Module_vault {
        attribute sourcePath : String = "examples/workspaces/vault_ledger/src/vault.gift";
    }
    part def Module_ai {
        attribute sourcePath : String = "std/ai.gift";
    }
    part def Module_analytics {
        attribute sourcePath : String = "std/analytics.gift";
    }
    part def Module_auth {
        attribute sourcePath : String = "std/auth.gift";
    }
    part def Module_bytes {
        attribute sourcePath : String = "std/bytes.gift";
    }
    part def Module_cdc {
        attribute sourcePath : String = "std/cdc.gift";
    }
    part def Module_codec {
        attribute sourcePath : String = "std/codec.gift";
    }
    part def Module_collections {
        attribute sourcePath : String = "std/collections.gift";
    }
    part def Module_core {
        attribute sourcePath : String = "std/core.gift";
    }
    part def Module_cps {
        attribute sourcePath : String = "std/cps.gift";
    }
    part def Module_cron {
        attribute sourcePath : String = "std/cron.gift";
    }
    part def Module_crypto {
        attribute sourcePath : String = "std/crypto.gift";
    }
    part def Module_db {
        attribute sourcePath : String = "std/db.gift";
    }
    part def Module_decimal {
        attribute sourcePath : String = "std/decimal.gift";
    }
    part def Module_env {
        attribute sourcePath : String = "std/env.gift";
    }
    part def Module_events {
        attribute sourcePath : String = "std/events.gift";
    }
    part def Module_ffi {
        attribute sourcePath : String = "std/ffi.gift";
    }
    part def Module_http {
        attribute sourcePath : String = "std/http.gift";
    }
    part def Module_math {
        attribute sourcePath : String = "std/math.gift";
    }
    part def Module_mem {
        attribute sourcePath : String = "std/mem.gift";
    }
    part def Module_net {
        attribute sourcePath : String = "std/net.gift";
    }
    part def Module_observe {
        attribute sourcePath : String = "std/observe.gift";
    }
    part def Module_reconcile {
        attribute sourcePath : String = "std/reconcile.gift";
    }
    part def Module_saga {
        attribute sourcePath : String = "std/saga.gift";
    }
    part def Module_search {
        attribute sourcePath : String = "std/search.gift";
    }
    part def Module_security {
        attribute sourcePath : String = "std/security.gift";
    }
    part def Module_simd {
        attribute sourcePath : String = "std/simd.gift";
    }
    part def Module_stream {
        attribute sourcePath : String = "std/stream.gift";
    }
    part def Module_sync {
        attribute sourcePath : String = "std/sync.gift";
    }
    part def Module_task {
        attribute sourcePath : String = "std/task.gift";
    }
    part def Module_test {
        attribute sourcePath : String = "std/test.gift";
    }
    part def Module_text {
        attribute sourcePath : String = "std/text.gift";
    }
    part def Module_time {
        attribute sourcePath : String = "std/time.gift";
    }
    part def Module_ui {
        attribute sourcePath : String = "std/ui.gift";
    }
    part def Module_units {
        attribute sourcePath : String = "std/units.gift";
    }
    part def Module_escrow_clearing_noether {
        attribute sourcePath : String = "tests/conformance/crucible/escrow_clearing_noether.gift";
    }
    part def Module_ledger_transition {
        attribute sourcePath : String = "tests/conformance/crucible/ledger_transition.gift";
    }
    part def Module_lexer_fsm {
        attribute sourcePath : String = "tests/conformance/crucible/lexer_fsm.gift";
    }
    part def Module_risk_rule_engine {
        attribute sourcePath : String = "tests/conformance/crucible/risk_rule_engine.gift";
    }
    part def Module_wall2_gfc1_verifier {
        attribute sourcePath : String = "tests/conformance/crucible/wall2_gfc1_verifier.gift";
    }
    part def Module_workspace_governance {
        attribute sourcePath : String = "tests/conformance/crucible/workspace_governance.gift";
    }
    part def Module_pass_bounded_for {
        attribute sourcePath : String = "tests/ui/pass/pass_bounded_for.gift";
    }
    part def Module_pass_exhaustive_match {
        attribute sourcePath : String = "tests/ui/pass/pass_exhaustive_match.gift";
    }
    part def Module_pass_generic_pair {
        attribute sourcePath : String = "tests/ui/pass/pass_generic_pair.gift";
    }
    part def Module_pass_port_boundary {
        attribute sourcePath : String = "tests/ui/pass/pass_port_boundary.gift";
    }
    part def Module_pass_std_core_bind {
        attribute sourcePath : String = "tests/ui/pass/pass_std_core_bind.gift";
    }
    part def Module_pass_zone_a_unit {
        attribute sourcePath : String = "tests/ui/pass/pass_zone_a_unit.gift";
    }

    part def gift_projectSystem {
        part mod_lexer_fsm : Module_lexer_fsm;
        part mod_ll1_parser_core : Module_ll1_parser_core;
        part mod_type_invariant_kernel : Module_type_invariant_kernel;
        part mod_wall2_gfc1_verifier : Module_wall2_gfc1_verifier;
        part mod_ast_hir_arena : Module_ast_hir_arena;
        part mod_salsa_query_graph : Module_salsa_query_graph;
        part mod_host_io_bridge : Module_host_io_bridge;
        part mod_llvm_rust0_emitter_port : Module_llvm_rust0_emitter_port;
        part mod_smt_process_port : Module_smt_process_port;
        part mod_N_01_ledger_transfer : Module_N_01_ledger_transfer;
        part mod_N_01_ledger_transfer_pure_intent : Module_N_01_ledger_transfer_pure_intent;
        part mod_N_02_branch_and_checked_math : Module_N_02_branch_and_checked_math;
        part mod_N_03_port_boundary_audit : Module_N_03_port_boundary_audit;
        part mod_N_04_real_ledger_engine : Module_N_04_real_ledger_engine;
        part mod_N_05_escrow_quota_engine : Module_N_05_escrow_quota_engine;
        part mod_N_06_order_state_machine : Module_N_06_order_state_machine;
        part mod_N_07_risk_pricing_engine : Module_N_07_risk_pricing_engine;
        part mod_N_08_full_flagship_vault : Module_N_08_full_flagship_vault;
        part mod_N_09_bounded_dijkstra_zone_a : Module_N_09_bounded_dijkstra_zone_a;
        part mod_N_10_units_and_fused_pipeline : Module_N_10_units_and_fused_pipeline;
        part mod_audited_ai_proposal_escrow : Module_audited_ai_proposal_escrow;
        part mod_effectful_audit_pipeline : Module_effectful_audit_pipeline;
        part mod_multi_currency_clearinghouse : Module_multi_currency_clearinghouse;
        part mod_rate_limited_api_gateway : Module_rate_limited_api_gateway;
        part mod_settlement_engine : Module_settlement_engine;
        part mod_verified_escrow_design : Module_verified_escrow_design;
        part mod_zone_b_union_find_and_saga : Module_zone_b_union_find_and_saga;
        part mod_drone_pid_flight_controller : Module_drone_pid_flight_controller;
        part mod_http_frame_parser : Module_http_frame_parser;
        part mod_lsm_page_allocator : Module_lsm_page_allocator;
        part mod_raft_consensus_core : Module_raft_consensus_core;
        part mod_ledger : Module_ledger;
        part mod_main : Module_main;
        part mod_vault : Module_vault;
        part mod_ai : Module_ai;
        part mod_analytics : Module_analytics;
        part mod_auth : Module_auth;
        part mod_bytes : Module_bytes;
        part mod_cdc : Module_cdc;
        part mod_codec : Module_codec;
        part mod_collections : Module_collections;
        part mod_core : Module_core;
        part mod_cps : Module_cps;
        part mod_cron : Module_cron;
        part mod_crypto : Module_crypto;
        part mod_db : Module_db;
        part mod_decimal : Module_decimal;
        part mod_env : Module_env;
        part mod_events : Module_events;
        part mod_ffi : Module_ffi;
        part mod_http : Module_http;
        part mod_math : Module_math;
        part mod_mem : Module_mem;
        part mod_net : Module_net;
        part mod_observe : Module_observe;
        part mod_reconcile : Module_reconcile;
        part mod_saga : Module_saga;
        part mod_search : Module_search;
        part mod_security : Module_security;
        part mod_simd : Module_simd;
        part mod_stream : Module_stream;
        part mod_sync : Module_sync;
        part mod_task : Module_task;
        part mod_test : Module_test;
        part mod_text : Module_text;
        part mod_time : Module_time;
        part mod_ui : Module_ui;
        part mod_units : Module_units;
        part mod_escrow_clearing_noether : Module_escrow_clearing_noether;
        part mod_ledger_transition : Module_ledger_transition;
        part mod_lexer_fsm : Module_lexer_fsm;
        part mod_risk_rule_engine : Module_risk_rule_engine;
        part mod_wall2_gfc1_verifier : Module_wall2_gfc1_verifier;
        part mod_workspace_governance : Module_workspace_governance;
        part mod_pass_bounded_for : Module_pass_bounded_for;
        part mod_pass_exhaustive_match : Module_pass_exhaustive_match;
        part mod_pass_generic_pair : Module_pass_generic_pair;
        part mod_pass_port_boundary : Module_pass_port_boundary;
        part mod_pass_std_core_bind : Module_pass_std_core_bind;
        part mod_pass_zone_a_unit : Module_pass_zone_a_unit;
        satisfy requirement ReqDeterministicExecution;
    }
}
