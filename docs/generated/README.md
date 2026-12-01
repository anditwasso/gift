# Historical Engineering Diagram Atlas

This atlas preserves projections from the earlier `giftc docs-sync` pipeline. The current branch retains the atlas and [.sync_lock.json](../.sync_lock.json) as historical records.

- **Source files scanned**: `80`
- **Standalone SVG diagrams**: `24`
- **SVG layout engine**: `Built-in deterministic pure-Rust SVG engine`
- **Former interactive atlas**. `atlas/engineering_graphs.html` was generated on demand.
- **Deterministic Inventory**: [engineering_manifest.json](engineering_manifest.json)

## ISO/IEC/IEEE 42010 Viewpoint Categories

| Category | Index | Scope |
| --- | --- | --- |
| **01. Architecture & Structure** | [views/01_architecture/INDEX.md](views/01_architecture/INDEX.md) | C4 Context/Container, Module DAG, Zone Topology, Domain Class Hierarchy, Mermaid/DOT sources, and Structurizr C4 DSL. |
| **02. Behavior, Protocols & Concurrency** | [views/02_behavior_and_protocols/INDEX.md](views/02_behavior_and_protocols/INDEX.md) | UML State Machine, Sequence Diagram, Control Flow Graph, Petri Net (PNML), and Saga 4-Way Recovery. |
| **03. Data, Security & Formal Proofs** | [views/03_data_security_and_proofs/INDEX.md](views/03_data_security_and_proofs/INDEX.md) | ERD & Schema Evolution, IFC/STRIDE Threat Model, MVS-2A Borrow Lifetime, Wall 2 GFC1 Proof DAG, and Target-Derived Stack Bound (<= thread_stack/4) & Fuel Heatmap. |
| **04. Industrial MBSE, Automation & Production Ops** | [views/04_industrial_mbse_and_ops/INDEX.md](views/04_industrial_mbse_and_ops/INDEX.md) | SysML v2 MBSE, IEC 61131-3 PLCopen XML SFC/ST, CycloneDX 1.5 SLSA SBOM, and W3C Observability / SIGTERM Drain. |
| **05. Enterprise Engineering Views** | [views/05_enterprise_views/INDEX.md](views/05_enterprise_views/INDEX.md) | DFD Data Flow, BPMN 2.0 Swimlane, Call Graph, Fault Tree Analysis (FTA), Event Storming, and Component/Service Mesh. |
| **06. Polyglot Contracts, Targets & Verification** | [contracts/INDEX.md](contracts/INDEX.md) | OpenAPI 3.1, Protobuf, TypeScript/Python SDK bindings, Wasm WIT, Embedded #![no_std] targets, Traceability, and Benchmarks. |

## All Projected Engineering Diagrams

| Category | Diagram | SVG | Nodes / Edges | Purpose |
| --- | --- | --- | --- | --- |
| `views/01_architecture` | **C4 Context & Container Architecture Diagram** | [arch_c4_context_container.svg](views/01_architecture/arch_c4_context_container.svg) ([mmd](views/01_architecture/arch_c4_context_container.mmd)) ([dot](views/01_architecture/arch_c4_context_container.dot)) | 84 / 83 | Models system actors, Gift runtime containers (core_m0 pure kernel, dist_m2 effectful orchestrator, Zone C host adapter, Wall 2 proof kernel), and external systems in C4 Level 1+2 notation. |
| `views/01_architecture` | **Module & Package Dependency DAG** | [arch_module_dependency_dag.svg](views/01_architecture/arch_module_dependency_dag.svg) ([mmd](views/01_architecture/arch_module_dependency_dag.mmd)) ([dot](views/01_architecture/arch_module_dependency_dag.dot)) | 79 / 78 | Projects Gift module imports, workspace members, and external package dependencies into a deterministic DAG grouped by workspace, local, and stdlib layers. |
| `views/01_architecture` | **Zone A/B/C Deployment & Security Boundary Topology** | [arch_zone_security_topology.svg](views/01_architecture/arch_zone_security_topology.svg) ([mmd](views/01_architecture/arch_zone_security_topology.mmd)) ([dot](views/01_architecture/arch_zone_security_topology.dot)) | 13 / 12 | Maps Gift designs, functions, algebraic effects, and host adapters onto the three-tier trust architecture: Zone A (core_m0 Pure), Zone B (dist_m2 Effectful), and Zone C (HostAdapter FFI). |
| `views/01_architecture` | **Domain Type & Record/Enum Class Hierarchy Diagram** | [arch_domain_type_hierarchy.svg](views/01_architecture/arch_domain_type_hierarchy.svg) ([mmd](views/01_architecture/arch_domain_type_hierarchy.mmd)) ([dot](views/01_architecture/arch_domain_type_hierarchy.dot)) | 69 / 14 | Visualizes Gift domain records, algebraic sum/enum types, type aliases, and design state entities along with their fields, variants, and composition relationships. |
| `views/02_behavior_and_protocols` | **UML State Machine Diagram — gift_project** | [uml_state_machine.svg](views/02_behavior_and_protocols/uml_state_machine.svg) | 7 / 8 | Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions. |
| `views/02_behavior_and_protocols` | **Sequence Diagram — gift_project** | [sequence_diagram.svg](views/02_behavior_and_protocols/sequence_diagram.svg) | 5 / 10 | Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return. |
| `views/02_behavior_and_protocols` | **Control Flow Graph (CFG) & Decision Tree — gift_project** | [control_flow_graph.svg](views/02_behavior_and_protocols/control_flow_graph.svg) | 1914 / 1690 | Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits. |
| `views/02_behavior_and_protocols` | **Petri Net Model (PNML) — gift_project** | [petri_net_model.svg](views/02_behavior_and_protocols/petri_net_model.svg) | 6 / 6 | Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks. |
| `views/02_behavior_and_protocols` | **Saga & 4-Way Outcome Recovery Flow — gift_project** | [saga_outcome_recovery.svg](views/02_behavior_and_protocols/saga_outcome_recovery.svg) | 14 / 15 | Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication. |
| `views/03_data_security_and_proofs` | **Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — gift_project** | [erd_schema_epoch.svg](views/03_data_security_and_proofs/erd_schema_epoch.svg) | 3 / 2 | Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots. |
| `views/03_data_security_and_proofs` | **Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — gift_project** | [ifc_tini_stride.svg](views/03_data_security_and_proofs/ifc_tini_stride.svg) | 543 / 762 | Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces. |
| `views/03_data_security_and_proofs` | **Ownership & MVS-2A Borrow Lifetime Graph — gift_project** | [mvs2a_borrow_lifetime.svg](views/03_data_security_and_proofs/mvs2a_borrow_lifetime.svg) | 1586 / 1380 | Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler. |
| `views/03_data_security_and_proofs` | **Wall 2 Formal Proof Dependency DAG (GFC1) — gift_project** | [wall2_gfc1_proof_dag.svg](views/03_data_security_and_proofs/wall2_gfc1_proof_dag.svg) | 67 / 129 | Traces formal proof dependencies from Preconditions & Axioms through Wall 2 Checked Rules to Conserved Invariants sealed in the GFC1 certificate. |
| `views/03_data_security_and_proofs` | **Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — gift_project** | [stack_redline_fuel_heatmap.svg](views/03_data_security_and_proofs/stack_redline_fuel_heatmap.svg) | 540 / 759 | Quantifies worst-case static call-stack depth in bytes against the Target-Derived Stack Bound (<= thread_stack/4, active budget 16384 B) alongside deterministic per-function fuel cost. |
| `views/04_industrial_mbse_and_ops` | **SysML v2 Textual Model & Block/State Graph** | [sysml_v2_mbse.svg](views/04_industrial_mbse_and_ops/sysml_v2_mbse.svg) | 82 / 82 | OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs. |
| `views/04_industrial_mbse_and_ops` | **PLCopen XML (IEC 61131-3 SFC & ST)** | [plcopen_iec61131_sfc.svg](views/04_industrial_mbse_and_ops/plcopen_iec61131_sfc.svg) | 7 / 6 | Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text. |
| `views/04_industrial_mbse_and_ops` | **CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph** | [cyclonedx_slsa_sbom.svg](views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.svg) | 80 / 79 | Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries. |
| `views/04_industrial_mbse_and_ops` | **Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology** | [prod_observability_sigterm.svg](views/04_industrial_mbse_and_ops/prod_observability_sigterm.svg) | 625 / 627 | End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology. |
| `views/05_enterprise_views` | **DFD Data Flow Diagram (Level 0/1)** | [dfd_data_flow.svg](views/05_enterprise_views/dfd_data_flow.svg) | 33 / 85 | Maps External Entities, Processes, and Data Stores across explicit Zone A/B/C trust boundaries for threat modeling and data lineage. |
| `views/05_enterprise_views` | **BPMN 2.0 Cross-Role Swimlane / Activity Diagram** | [bpmn_swimlane.svg](views/05_enterprise_views/bpmn_swimlane.svg) | 14 / 15 | Visualizes cross-role orchestration across Client, API/Entry, Core Design, and Storage/Effects swimlanes with XOR/AND gateway decisions. |
| `views/05_enterprise_views` | **Full Project Call Graph** | [call_graph.svg](views/05_enterprise_views/call_graph.svg) | 549 / 218 | Maps caller-to-callee invocation topology across modules and effect ports with exact fan-in and fan-out annotations. |
| `views/05_enterprise_views` | **Fault Tree Analysis (FTA)** | [fault_tree_fta.svg](views/05_enterprise_views/fault_tree_fta.svg) | 16 / 15 | Decomposes top-level system failure through Boolean OR/AND gates into basic fault events (overflow, guard violation, network partition, timeout) and minimal cut sets. |
| `views/05_enterprise_views` | **Event Storming Diagram** | [event_storming.svg](views/05_enterprise_views/event_storming.svg) | 16 / 16 | Traces domain-driven Event Storming sticky-note flows from Command through Aggregate/Design and Domain Event to Policy and Read Model. |
| `views/05_enterprise_views` | **Component & Service Mesh Interaction Topology** | [component_mesh.svg](views/05_enterprise_views/component_mesh.svg) | 85 / 34 | Maps services, typed Effect Ports (Db, Http, Queue, Cache), and protocol edges across the runtime mesh. |

## Standard Machine-Readable Exports

| Category | Artifact | Description |
| --- | --- | --- |
| `views/01_architecture` | [c4_workspace.dsl](views/01_architecture/c4_workspace.dsl) | Structurizr C4 Architecture Workspace DSL |
| `views/04_industrial_mbse_and_ops` | [cyclonedx_slsa_sbom.cdx.json](views/04_industrial_mbse_and_ops/cyclonedx_slsa_sbom.cdx.json) | CycloneDX 1.5 SBOM & SLSA Provenance |
| `views/02_behavior_and_protocols` | [petri_net.pnml](views/02_behavior_and_protocols/petri_net.pnml) | ISO/IEC 15909 Petri Net Markup Language (PNML) |
| `views/04_industrial_mbse_and_ops` | [plcopen_iec61131_sfc.xml](views/04_industrial_mbse_and_ops/plcopen_iec61131_sfc.xml) | IEC 61131-3 PLCopen XML (SFC / Structured Text) |
| `views/04_industrial_mbse_and_ops` | [prod_observability_sigterm.obs.json](views/04_industrial_mbse_and_ops/prod_observability_sigterm.obs.json) | OpenTelemetry W3C TraceContext & SIGTERM Graceful-Drain Runbook |
| `views/04_industrial_mbse_and_ops` | [sysml_v2_mbse.sysml](views/04_industrial_mbse_and_ops/sysml_v2_mbse.sysml) | OMG SysML v2 Textual Model (MBSE) |

## Polyglot Contracts, Targets & Verification Artifacts

| Artifact | Description |
| --- | --- |
| [client.d.ts](contracts/client.d.ts) | TypeScript Polyglot Client Contract Definitions |
| [client.py](contracts/client.py) | Python Polyglot Client SDK Bindings |
| [component.wit](contracts/component.wit) | WebAssembly Component Model (WIT) Interface |
| [embedded_no_std.rs](contracts/embedded_no_std.rs) | Embedded #![no_std] Zero-Alloc Rust Target |
| [openapi_3_1.json](contracts/openapi_3_1.json) | OpenAPI 3.1 REST Contract Specification |
| [perf_parity.md](contracts/perf_parity.md) | In-Process Zero-Alloc Performance Parity Report |
| [service.proto](contracts/service.proto) | Protocol Buffers (proto3) Service Contract |
| [traceability_index.json](contracts/traceability_index.json) | Source-Map & Artifact Bidirectional Traceability Index |
| [wasm_policy.json](contracts/wasm_policy.json) | Generated Engineering Artifact |
