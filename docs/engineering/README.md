# v1_0_spine_suite — Engineering Documentation & Diagram Atlas

Structured per **ISO/IEC/IEEE 42010** (Architecture Description) and generated deterministically by `giftc docs-sync`.

- **Source files scanned**: `4`
- **Standalone SVG diagrams**: `24`
- **SVG layout engine**: `Graphviz dot + Built-in deterministic fallback`
- **Interactive Offline Atlas**: [atlas/engineering_graphs.html](atlas/engineering_graphs.html)
- **Deterministic Inventory**: [ENGINEERING_MANIFEST.json](ENGINEERING_MANIFEST.json)

## ISO/IEC/IEEE 42010 Viewpoint Categories

| Category | Index | Scope |
| --- | --- | --- |
| **01. Architecture & Structure** | [01_architecture/INDEX.md](01_architecture/INDEX.md) | C4 Context/Container, Module DAG, Zone Topology, Domain Class Hierarchy, Mermaid/DOT sources, and Structurizr C4 DSL. |
| **02. Behavior, Protocols & Concurrency** | [02_behavior_and_protocols/INDEX.md](02_behavior_and_protocols/INDEX.md) | UML State Machine, Sequence Diagram, Control Flow Graph, Petri Net (PNML), and Saga 4-Way Recovery. |
| **03. Data, Security & Formal Proofs** | [03_data_security_and_proofs/INDEX.md](03_data_security_and_proofs/INDEX.md) | ERD & Schema Evolution, IFC/STRIDE Threat Model, MVS-2A Borrow Lifetime, Wall 2 GFC1 Proof DAG, and 16KB Stack/Fuel Heatmap. |
| **04. Industrial MBSE, Automation & Production Ops** | [04_industrial_mbse_and_ops/INDEX.md](04_industrial_mbse_and_ops/INDEX.md) | SysML v2 MBSE, IEC 61131-3 PLCopen XML SFC/ST, CycloneDX 1.5 SLSA SBOM, and W3C Observability / SIGTERM Drain. |
| **05. Enterprise Engineering Views** | [05_enterprise_views/INDEX.md](05_enterprise_views/INDEX.md) | DFD Data Flow, BPMN 2.0 Swimlane, Call Graph, Fault Tree Analysis (FTA), Event Storming, and Component/Service Mesh. |
| **06. Polyglot Contracts, Targets & Verification** | [06_contracts_and_targets/INDEX.md](06_contracts_and_targets/INDEX.md) | OpenAPI 3.1, Protobuf, TypeScript/Python SDK bindings, Wasm WIT, Embedded #![no_std] targets, Traceability, and Benchmarks. |

## All Projected Engineering Diagrams

| Category | Diagram | SVG | Nodes / Edges | Purpose |
| --- | --- | --- | --- | --- |
| `01_architecture` | **C4 Context & Container Architecture Diagram** | [arch_c4_context_container.svg](01_architecture/arch_c4_context_container.svg) ([mmd](01_architecture/arch_c4_context_container.mmd)) ([dot](01_architecture/arch_c4_context_container.dot)) | 10 / 9 | Models system actors, Gift runtime containers (core_m0 pure kernel, dist_m2 effectful orchestrator, Zone C host adapter, Wall 2 proof kernel), and external systems in C4 Level 1+2 notation. |
| `01_architecture` | **Module & Package Dependency DAG** | [arch_module_dependency_dag.svg](01_architecture/arch_module_dependency_dag.svg) ([mmd](01_architecture/arch_module_dependency_dag.mmd)) ([dot](01_architecture/arch_module_dependency_dag.dot)) | 5 / 4 | Projects Gift module imports, workspace members, and external package dependencies into a deterministic DAG grouped by workspace, local, and stdlib layers. |
| `01_architecture` | **Zone A/B/C Deployment & Security Boundary Topology** | [arch_zone_security_topology.svg](01_architecture/arch_zone_security_topology.svg) ([mmd](01_architecture/arch_zone_security_topology.mmd)) ([dot](01_architecture/arch_zone_security_topology.dot)) | 26 / 30 | Maps Gift designs, functions, algebraic effects, and host adapters onto the three-tier trust architecture: Zone A (core_m0 Pure), Zone B (dist_m2 Effectful), and Zone C (HostAdapter FFI). |
| `01_architecture` | **Domain Type & Record/Enum Class Hierarchy Diagram** | [arch_domain_type_hierarchy.svg](01_architecture/arch_domain_type_hierarchy.svg) ([mmd](01_architecture/arch_domain_type_hierarchy.mmd)) ([dot](01_architecture/arch_domain_type_hierarchy.dot)) | 6 / 2 | Visualizes Gift domain records, algebraic sum/enum types, type aliases, and design state entities along with their fields, variants, and composition relationships. |
| `02_behavior_and_protocols` | **UML State Machine Diagram — v1_0_spine_suite** | [uml_state_machine.svg](02_behavior_and_protocols/uml_state_machine.svg) | 8 / 12 | Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions. |
| `02_behavior_and_protocols` | **Sequence Diagram — v1_0_spine_suite** | [sequence_diagram.svg](02_behavior_and_protocols/sequence_diagram.svg) | 5 / 10 | Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return. |
| `02_behavior_and_protocols` | **Control Flow Graph (CFG) & Decision Tree — v1_0_spine_suite** | [control_flow_graph.svg](02_behavior_and_protocols/control_flow_graph.svg) | 55 / 42 | Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits. |
| `02_behavior_and_protocols` | **Petri Net Model (PNML) — v1_0_spine_suite** | [petri_net_model.svg](02_behavior_and_protocols/petri_net_model.svg) | 7 / 10 | Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks. |
| `02_behavior_and_protocols` | **Saga & 4-Way Outcome Recovery Flow — v1_0_spine_suite** | [saga_outcome_recovery.svg](02_behavior_and_protocols/saga_outcome_recovery.svg) | 16 / 17 | Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication. |
| `03_data_security_and_proofs` | **Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — v1_0_spine_suite** | [erd_schema_epoch.svg](03_data_security_and_proofs/erd_schema_epoch.svg) | 11 / 7 | Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots. |
| `03_data_security_and_proofs` | **Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — v1_0_spine_suite** | [ifc_tini_stride.svg](03_data_security_and_proofs/ifc_tini_stride.svg) | 24 / 42 | Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces. |
| `03_data_security_and_proofs` | **Ownership & MVS-2A Borrow Lifetime Graph — v1_0_spine_suite** | [mvs2a_borrow_lifetime.svg](03_data_security_and_proofs/mvs2a_borrow_lifetime.svg) | 116 / 107 | Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler. |
| `03_data_security_and_proofs` | **Wall 2 Formal Proof Dependency DAG (GFC1) — v1_0_spine_suite** | [wall2_gfc1_proof_dag.svg](03_data_security_and_proofs/wall2_gfc1_proof_dag.svg) | 20 / 89 | Traces formal proof dependencies from Preconditions & Axioms through Wall 2 Checked Rules to Conserved Invariants sealed in the GFC1 certificate. |
| `03_data_security_and_proofs` | **Call-Stack Depth (16KB Redline) & Fuel Cost Heatmap — v1_0_spine_suite** | [stack_redline_fuel_heatmap.svg](03_data_security_and_proofs/stack_redline_fuel_heatmap.svg) | 23 / 41 | Quantifies worst-case static call-stack depth in bytes against the 16 KB (16,384 B) Zone A redline alongside deterministic per-function fuel cost. |
| `04_industrial_mbse_and_ops` | **SysML v2 Textual Model & Block/State Graph** | [sysml_v2_mbse.svg](04_industrial_mbse_and_ops/sysml_v2_mbse.svg) | 17 / 21 | OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs. |
| `04_industrial_mbse_and_ops` | **PLCopen XML (IEC 61131-3 SFC & ST)** | [plcopen_iec61131_sfc.svg](04_industrial_mbse_and_ops/plcopen_iec61131_sfc.svg) | 6 / 6 | Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text. |
| `04_industrial_mbse_and_ops` | **CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph** | [cyclonedx_slsa_sbom.svg](04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.svg) | 6 / 5 | Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries. |
| `04_industrial_mbse_and_ops` | **Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology** | [prod_observability_sigterm.svg](04_industrial_mbse_and_ops/prod_observability_sigterm.svg) | 34 / 37 | End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology. |
| `05_enterprise_views` | **DFD Data Flow Diagram (Level 0/1)** | [dfd_data_flow.svg](05_enterprise_views/dfd_data_flow.svg) | 8 / 16 | Maps External Entities, Processes, and Data Stores across explicit Zone A/B/C trust boundaries for threat modeling and data lineage. |
| `05_enterprise_views` | **BPMN 2.0 Cross-Role Swimlane / Activity Diagram** | [bpmn_swimlane.svg](05_enterprise_views/bpmn_swimlane.svg) | 11 / 11 | Visualizes cross-role orchestration across Client, API/Entry, Core Design, and Storage/Effects swimlanes with XOR/AND gateway decisions. |
| `05_enterprise_views` | **Full Project Call Graph** | [call_graph.svg](05_enterprise_views/call_graph.svg) | 22 / 19 | Maps caller-to-callee invocation topology across modules and effect ports with exact fan-in and fan-out annotations. |
| `05_enterprise_views` | **Fault Tree Analysis (FTA)** | [fault_tree_fta.svg](05_enterprise_views/fault_tree_fta.svg) | 15 / 14 | Decomposes top-level system failure through Boolean OR/AND gates into basic fault events (overflow, guard violation, network partition, timeout) and minimal cut sets. |
| `05_enterprise_views` | **Event Storming Diagram** | [event_storming.svg](05_enterprise_views/event_storming.svg) | 12 / 13 | Traces domain-driven Event Storming sticky-note flows from Command through Aggregate/Design and Domain Event to Policy and Read Model. |
| `05_enterprise_views` | **Component & Service Mesh Interaction Topology** | [component_mesh.svg](05_enterprise_views/component_mesh.svg) | 10 / 10 | Maps services, typed Effect Ports (Db, Http, Queue, Cache), and protocol edges across the runtime mesh. |

## Standard Machine-Readable Exports

| Category | Artifact | Description |
| --- | --- | --- |
| `01_architecture` | [c4_workspace.dsl](01_architecture/c4_workspace.dsl) | Structurizr C4 Architecture Workspace DSL |
| `04_industrial_mbse_and_ops` | [cyclonedx_slsa_sbom.cdx.json](04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json) | CycloneDX 1.5 SBOM & SLSA Provenance |
| `02_behavior_and_protocols` | [petri_net.pnml](02_behavior_and_protocols/petri_net.pnml) | ISO/IEC 15909 Petri Net Markup Language (PNML) |
| `04_industrial_mbse_and_ops` | [plcopen_iec61131_sfc.xml](04_industrial_mbse_and_ops/plcopen_iec61131_sfc.xml) | IEC 61131-3 PLCopen XML (SFC / Structured Text) |
| `04_industrial_mbse_and_ops` | [prod_observability_sigterm.obs.json](04_industrial_mbse_and_ops/prod_observability_sigterm.obs.json) | OpenTelemetry W3C TraceContext & SIGTERM Graceful-Drain Runbook |
| `04_industrial_mbse_and_ops` | [sysml_v2_mbse.sysml](04_industrial_mbse_and_ops/sysml_v2_mbse.sysml) | OMG SysML v2 Textual Model (MBSE) |

## Polyglot Contracts, Targets & Verification Artifacts

| Artifact | Description |
| --- | --- |
| [client.d.ts](06_contracts_and_targets/client.d.ts) | TypeScript Polyglot Client Contract Definitions |
| [client.py](06_contracts_and_targets/client.py) | Python Polyglot Client SDK Bindings |
| [component.wit](06_contracts_and_targets/component.wit) | WebAssembly Component Model (WIT) Interface |
| [embedded_no_std.rs](06_contracts_and_targets/embedded_no_std.rs) | Embedded #![no_std] Zero-Alloc Rust Target |
| [openapi_3_1.json](06_contracts_and_targets/openapi_3_1.json) | OpenAPI 3.1 REST Contract Specification |
| [perf_parity.md](06_contracts_and_targets/perf_parity.md) | In-Process Zero-Alloc Performance Parity Report |
| [service.proto](06_contracts_and_targets/service.proto) | Protocol Buffers (proto3) Service Contract |
| [traceability_index.json](06_contracts_and_targets/traceability_index.json) | Source-Map & Artifact Bidirectional Traceability Index |
| [wasm_policy.json](06_contracts_and_targets/wasm_policy.json) | Generated Engineering Artifact |
