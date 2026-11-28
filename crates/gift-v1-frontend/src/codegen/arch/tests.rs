//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Comprehensive unit tests for Wave 18 Rust-0 architectural synthesis (`codegen::arch`).

use super::*;
use crate::workspace_manifest::Rust0ArchitectureLimits;

const ERR_ARCH_HIR09_EXPLICIT_REQUIRED: &str = "E-ARCH-HIR09-EXPLICIT-REQUIRED";

#[test]
fn topology_planner_single_crate_for_pure_zone_a_and_workspace_on_io_ports() {
    let limits = Rust0ArchitectureLimits::default();

    let pure_zone_a = CrateTopologyInput {
        package_name: "ledger_core".to_string(),
        has_io_ports: false,
        has_zone_c_adapters: false,
        has_zone_b_workflows: false,
        rust0_core_body: "pub const fn zero() -> i64 { 0 }".to_string(),
    };
    let pure_plan = plan_rust0_crate_topology(&pure_zone_a, &limits);
    assert_eq!(pure_plan.kind, PlannedTopologyKind::SingleCrate);
    assert!(pure_plan.enforces_no_std_core);

    let with_io_ports = CrateTopologyInput {
        package_name: "ledger_service".to_string(),
        has_io_ports: true,
        has_zone_c_adapters: false,
        has_zone_b_workflows: false,
        rust0_core_body: "pub const fn zero() -> i64 { 0 }".to_string(),
    };
    let workspace_plan = plan_rust0_crate_topology(&with_io_ports, &limits);
    assert_eq!(
        workspace_plan.kind,
        PlannedTopologyKind::ThreeZoneHexagonalWorkspace
    );
    assert!(workspace_plan.enforces_no_std_core);
    assert!(workspace_plan.reason.contains("io_ports"));
}

#[test]
fn parse_dont_validate_privatizes_fields_and_emits_try_new_for_public_invariants() {
    let limits = Rust0ArchitectureLimits::default();

    let spec = InvariantStructSpec {
        name: "PositiveAmount".to_string(),
        is_public: true,
        error_ty: "String".to_string(),
        fields: vec![
            InvariantFieldSpec {
                name: "cents".to_string(),
                rust_ty: "i64".to_string(),
                is_copy: true,
            },
            InvariantFieldSpec {
                name: "currency".to_string(),
                rust_ty: "String".to_string(),
                is_copy: false,
            },
        ],
        always_predicates: vec!["cents > 0".to_string()],
    };

    assert!(should_privatize_fields(&spec, &limits));
    let emitted = emit_parse_dont_validate_struct(&spec, &limits);
    assert!(emitted.contains("pub struct PositiveAmount {"));
    assert!(emitted.contains("    cents: i64,"));
    assert!(emitted.contains("    currency: String,"));
    assert!(!emitted.contains("    pub cents: i64,"));
    assert!(!emitted.contains("    pub currency: String,"));
    assert!(
        emitted.contains("pub fn try_new(cents: i64, currency: String) -> Result<Self, String>")
    );
    assert!(emitted.contains("if !(cents > 0)"));
    assert!(emitted.contains("pub fn cents(&self) -> i64"));
    assert!(emitted.contains("pub fn currency(&self) -> &String"));

    // Plain struct without invariants retains public fields and omits try_new.
    let plain_spec = InvariantStructSpec {
        name: "PlainNote".to_string(),
        is_public: true,
        error_ty: "String".to_string(),
        fields: vec![InvariantFieldSpec {
            name: "id".to_string(),
            rust_ty: "u64".to_string(),
            is_copy: true,
        }],
        always_predicates: Vec::new(),
    };
    assert!(!should_privatize_fields(&plain_spec, &limits));
    let plain_emitted = emit_parse_dont_validate_struct(&plain_spec, &limits);
    assert!(plain_emitted.contains("    pub id: u64,"));
    assert!(!plain_emitted.contains("fn try_new"));
}

#[test]
fn state_machine_synth_selects_typestate_for_acyclic_and_step_in_place_for_cyclic() {
    let limits = Rust0ArchitectureLimits::default();

    let acyclic_graph = DesignTransitionGraph {
        name: "Escrow".to_string(),
        states: vec![
            "Draft".to_string(),
            "Funded".to_string(),
            "Settled".to_string(),
        ],
        edges: vec![
            StateTransitionEdge {
                from_state: "Draft".to_string(),
                event: "Fund".to_string(),
                to_state: "Funded".to_string(),
            },
            StateTransitionEdge {
                from_state: "Funded".to_string(),
                event: "Settle".to_string(),
                to_state: "Settled".to_string(),
            },
        ],
    };
    assert!(!has_transition_cycle(&acyclic_graph));
    let (acyclic_strategy, acyclic_code) = emit_state_machine_rust0(&acyclic_graph, &limits);
    assert_eq!(acyclic_strategy, StateMachineStrategy::TypestatePhantomData);
    assert!(acyclic_code.contains("PhantomData"));
    assert!(acyclic_code.contains("pub trait EscrowState: sealed::Sealed"));

    let cyclic_graph = DesignTransitionGraph {
        name: "CircuitBreaker".to_string(),
        states: vec![
            "Closed".to_string(),
            "Open".to_string(),
            "HalfOpen".to_string(),
        ],
        edges: vec![
            StateTransitionEdge {
                from_state: "Closed".to_string(),
                event: "Trip".to_string(),
                to_state: "Open".to_string(),
            },
            StateTransitionEdge {
                from_state: "Open".to_string(),
                event: "Probe".to_string(),
                to_state: "HalfOpen".to_string(),
            },
            StateTransitionEdge {
                from_state: "HalfOpen".to_string(),
                event: "Reset".to_string(),
                to_state: "Closed".to_string(),
            },
        ],
    };
    assert!(has_transition_cycle(&cyclic_graph));
    let (cyclic_strategy, cyclic_code) = emit_state_machine_rust0(&cyclic_graph, &limits);
    assert_eq!(
        cyclic_strategy,
        StateMachineStrategy::EventDrivenStepInPlace
    );
    assert!(cyclic_code.contains("step_in_place"));
}

#[test]
fn dispatch_strategy_respects_scopes_and_zero_box_dyn_invariant() {
    let limits = Rust0ArchitectureLimits::default();
    assert_eq!(limits.monomorph_max_port_combos, 16);

    assert_eq!(
        select_dispatch_strategy(DispatchScope::ClosedWorkspace, 64, &limits),
        DispatchStrategy::ClosedEnumStatic
    );
    assert_eq!(
        select_dispatch_strategy(DispatchScope::PortStaticEvidence, 1, &limits),
        DispatchStrategy::GenericMonomorphized
    );
    assert_eq!(
        select_dispatch_strategy(DispatchScope::PortStaticEvidence, 16, &limits),
        DispatchStrategy::GenericMonomorphized
    );
    assert_eq!(
        select_dispatch_strategy(DispatchScope::PortStaticEvidence, 17, &limits),
        DispatchStrategy::StackBorrowedDynRef
    );
    assert_eq!(
        select_dispatch_strategy(DispatchScope::OpenPluginBoundary, 4, &limits),
        DispatchStrategy::VersionedAbiHandle
    );

    let stack_dyn_sig = emit_port_param_signature(
        "store",
        "LedgerStore",
        DispatchStrategy::StackBorrowedDynRef,
    );
    assert_eq!(stack_dyn_sig, "store: &mut dyn LedgerStore");
    assert!(!stack_dyn_sig.contains("Box<dyn"));
}

#[test]
fn evolution_safe_enum_emits_non_exhaustive_only_for_public_semver_evolving() {
    let evolving = emit_evolution_safe_enum(
        "SettlementError",
        &["InsufficientFunds", "AccountFrozen"],
        PublicEvolutionContract::PublicSemVerEvolving,
    );
    assert!(evolving.contains("#[non_exhaustive]"));
    assert!(evolving.contains("pub enum SettlementError {"));

    let closed = emit_evolution_safe_enum(
        "InternalPhase",
        &["Init", "Running", "Done"],
        PublicEvolutionContract::ClosedInternal,
    );
    assert!(!closed.contains("#[non_exhaustive]"));
    assert!(closed.contains("pub enum InternalPhase {"));
}

#[test]
fn macro_architecture_skeleton_enforces_hir09_and_emits_explicit_patterns() {
    let limits = Rust0ArchitectureLimits::default();

    // Missing explicit declaration must fail closed with E-ARCH-HIR09-EXPLICIT-REQUIRED.
    let undeclared = MacroArchSpec {
        domain_name: "Order".to_string(),
        declared: None,
        events_or_steps: vec!["Created".to_string()],
        query_fields: vec![("total_cents".to_string(), "i64".to_string())],
    };
    let undeclared_res = emit_macro_architecture_skeleton(&undeclared, &limits);
    assert!(undeclared_res.is_err());
    if let Err(err) = undeclared_res {
        assert!(err.contains(ERR_ARCH_HIR09_EXPLICIT_REQUIRED));
    }

    // EventSourcing skeleton.
    let es_spec = MacroArchSpec {
        domain_name: "Payment".to_string(),
        declared: Some(ExplicitMacroArchitecture::EventSourcing),
        events_or_steps: vec!["Authorized".to_string(), "Captured".to_string()],
        query_fields: vec![("amount".to_string(), "i64".to_string())],
    };
    let es_res = emit_macro_architecture_skeleton(&es_spec, &limits);
    assert!(es_res.is_ok());
    if let Ok(es_code) = es_res {
        assert!(es_code.contains("Payment"));
        assert!(es_code.contains("Authorized"));
        assert!(es_code.contains("Captured"));
        assert!(es_code.contains("#![forbid(unsafe_code)]"));
        assert!(!es_code.contains("unsafe {"));
        assert!(!es_code.contains("unsafe fn"));
    }

    // CQRS skeleton.
    let cqrs_spec = MacroArchSpec {
        domain_name: "Inventory".to_string(),
        declared: Some(ExplicitMacroArchitecture::Cqrs),
        events_or_steps: vec!["Restock".to_string(), "Reserve".to_string()],
        query_fields: vec![("available".to_string(), "u64".to_string())],
    };
    let cqrs_res = emit_macro_architecture_skeleton(&cqrs_spec, &limits);
    assert!(cqrs_res.is_ok());
    if let Ok(cqrs_code) = cqrs_res {
        assert!(cqrs_code.contains("Inventory"));
        assert!(cqrs_code.contains("Restock"));
        assert!(cqrs_code.contains("Reserve"));
        assert!(cqrs_code.contains("#![forbid(unsafe_code)]"));
        assert!(!cqrs_code.contains("unsafe {"));
        assert!(!cqrs_code.contains("unsafe fn"));
    }

    // Saga skeleton.
    let saga_spec = MacroArchSpec {
        domain_name: "Checkout".to_string(),
        declared: Some(ExplicitMacroArchitecture::Saga),
        events_or_steps: vec![
            "ReserveStock".to_string(),
            "ChargeCard".to_string(),
            "ShipOrder".to_string(),
        ],
        query_fields: Vec::new(),
    };
    let saga_res = emit_macro_architecture_skeleton(&saga_spec, &limits);
    assert!(saga_res.is_ok());
    if let Ok(saga_code) = saga_res {
        assert!(saga_code.contains("Checkout"));
        assert!(saga_code.contains("ReserveStock"));
        assert!(saga_code.contains("ChargeCard"));
        assert!(saga_code.contains("ShipOrder"));
        assert!(saga_code.contains("#![forbid(unsafe_code)]"));
        assert!(!saga_code.contains("unsafe {"));
        assert!(!saga_code.contains("unsafe fn"));
    }
}

#[test]
fn synthesize_rust0_architecture_orchestrates_end_to_end() {
    let limits = Rust0ArchitectureLimits::default();
    let spec = Rust0ArchSynthesisSpec {
        topology: CrateTopologyInput {
            package_name: "clearing_engine".to_string(),
            has_io_ports: true,
            has_zone_c_adapters: false,
            has_zone_b_workflows: true,
            rust0_core_body: "pub const fn ok() -> bool { true }".to_string(),
        },
        invariant_structs: vec![InvariantStructSpec {
            name: "AccountBalance".to_string(),
            is_public: true,
            error_ty: "String".to_string(),
            fields: vec![InvariantFieldSpec {
                name: "balance".to_string(),
                rust_ty: "i64".to_string(),
                is_copy: true,
            }],
            always_predicates: vec!["balance >= 0".to_string()],
        }],
        state_graphs: vec![DesignTransitionGraph {
            name: "Transfer".to_string(),
            states: vec!["Created".to_string(), "Committed".to_string()],
            edges: vec![StateTransitionEdge {
                from_state: "Created".to_string(),
                event: "Commit".to_string(),
                to_state: "Committed".to_string(),
            }],
        }],
        macro_arch: Some(MacroArchSpec {
            domain_name: "Transfer".to_string(),
            declared: Some(ExplicitMacroArchitecture::EventSourcing),
            events_or_steps: vec!["Created".to_string(), "Committed".to_string()],
            query_fields: vec![("amount".to_string(), "i64".to_string())],
        }),
    };

    let res = synthesize_rust0_architecture(&spec, &limits);
    assert!(res.is_ok());
    if let Ok(report) = res {
        assert_eq!(
            report.topology_plan.kind,
            PlannedTopologyKind::ThreeZoneHexagonalWorkspace
        );
        assert_eq!(report.emitted_structs.len(), 1);
        assert!(report.emitted_structs[0].contains("pub fn try_new"));
        assert_eq!(report.emitted_state_machines.len(), 1);
        assert_eq!(
            report.emitted_state_machines[0].0,
            StateMachineStrategy::TypestatePhantomData
        );
        assert!(report.emitted_macro_skeleton.is_some());
    }
}
