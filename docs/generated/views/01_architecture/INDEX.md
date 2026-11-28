# 01. Architecture & Structure — gift_project

[Master Engineering Index](../../README.md) · Offline HTML Atlas (`on-demand`, `.gitignore`-excluded) · [Manifest](../../engineering_manifest.json)

C4 Context/Container, Module DAG, Zone Topology, Domain Class Hierarchy, Mermaid/DOT sources, and Structurizr C4 DSL.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **C4 Context & Container Architecture Diagram** | [SVG](arch_c4_context_container.svg) · [Mermaid](arch_c4_context_container.mmd) · [DOT](arch_c4_context_container.dot) | 84 / 83 | Models system actors, Gift runtime containers (core_m0 pure kernel, dist_m2 effectful orchestrator, Zone C host adapter, Wall 2 proof kernel), and external systems in C4 Level 1+2 notation. |
| **Module & Package Dependency DAG** | [SVG](arch_module_dependency_dag.svg) · [Mermaid](arch_module_dependency_dag.mmd) · [DOT](arch_module_dependency_dag.dot) | 79 / 78 | Projects Gift module imports, workspace members, and external package dependencies into a deterministic DAG grouped by workspace, local, and stdlib layers. |
| **Zone A/B/C Deployment & Security Boundary Topology** | [SVG](arch_zone_security_topology.svg) · [Mermaid](arch_zone_security_topology.mmd) · [DOT](arch_zone_security_topology.dot) | 13 / 12 | Maps Gift designs, functions, algebraic effects, and host adapters onto the three-tier trust architecture: Zone A (core_m0 Pure), Zone B (dist_m2 Effectful), and Zone C (HostAdapter FFI). |
| **Domain Type & Record/Enum Class Hierarchy Diagram** | [SVG](arch_domain_type_hierarchy.svg) · [Mermaid](arch_domain_type_hierarchy.mmd) · [DOT](arch_domain_type_hierarchy.dot) | 69 / 14 | Visualizes Gift domain records, algebraic sum/enum types, type aliases, and design state entities along with their fields, variants, and composition relationships. |

### C4 Context & Container Architecture Diagram

Models system actors, Gift runtime containers (core_m0 pure kernel, dist_m2 effectful orchestrator, Zone C host adapter, Wall 2 proof kernel), and external systems in C4 Level 1+2 notation.

![C4 Context & Container Architecture Diagram](arch_c4_context_container.svg)

### Module & Package Dependency DAG

Projects Gift module imports, workspace members, and external package dependencies into a deterministic DAG grouped by workspace, local, and stdlib layers.

![Module & Package Dependency DAG](arch_module_dependency_dag.svg)

### Zone A/B/C Deployment & Security Boundary Topology

Maps Gift designs, functions, algebraic effects, and host adapters onto the three-tier trust architecture: Zone A (core_m0 Pure), Zone B (dist_m2 Effectful), and Zone C (HostAdapter FFI).

![Zone A/B/C Deployment & Security Boundary Topology](arch_zone_security_topology.svg)

### Domain Type & Record/Enum Class Hierarchy Diagram

Visualizes Gift domain records, algebraic sum/enum types, type aliases, and design state entities along with their fields, variants, and composition relationships.

![Domain Type & Record/Enum Class Hierarchy Diagram](arch_domain_type_hierarchy.svg)

## Artifacts in `views/01_architecture/`

| File | Description |
| --- | --- |
| [c4_workspace.dsl](c4_workspace.dsl) | Structurizr C4 Architecture Workspace DSL |

