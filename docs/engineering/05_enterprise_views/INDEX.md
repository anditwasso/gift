# 05. Enterprise Engineering Views — v1_0_spine_suite

[Master Engineering Index](../README.md) · [Offline HTML Atlas](../atlas/engineering_graphs.html) · [Manifest](../ENGINEERING_MANIFEST.json)

DFD Data Flow, BPMN 2.0 Swimlane, Call Graph, Fault Tree Analysis (FTA), Event Storming, and Component/Service Mesh.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **DFD Data Flow Diagram (Level 0/1)** | [SVG](dfd_data_flow.svg) | 8 / 16 | Maps External Entities, Processes, and Data Stores across explicit Zone A/B/C trust boundaries for threat modeling and data lineage. |
| **BPMN 2.0 Cross-Role Swimlane / Activity Diagram** | [SVG](bpmn_swimlane.svg) | 11 / 11 | Visualizes cross-role orchestration across Client, API/Entry, Core Design, and Storage/Effects swimlanes with XOR/AND gateway decisions. |
| **Full Project Call Graph** | [SVG](call_graph.svg) | 22 / 19 | Maps caller-to-callee invocation topology across modules and effect ports with exact fan-in and fan-out annotations. |
| **Fault Tree Analysis (FTA)** | [SVG](fault_tree_fta.svg) | 15 / 14 | Decomposes top-level system failure through Boolean OR/AND gates into basic fault events (overflow, guard violation, network partition, timeout) and minimal cut sets. |
| **Event Storming Diagram** | [SVG](event_storming.svg) | 12 / 13 | Traces domain-driven Event Storming sticky-note flows from Command through Aggregate/Design and Domain Event to Policy and Read Model. |
| **Component & Service Mesh Interaction Topology** | [SVG](component_mesh.svg) | 10 / 10 | Maps services, typed Effect Ports (Db, Http, Queue, Cache), and protocol edges across the runtime mesh. |

### DFD Data Flow Diagram (Level 0/1)

Maps External Entities, Processes, and Data Stores across explicit Zone A/B/C trust boundaries for threat modeling and data lineage.

![DFD Data Flow Diagram (Level 0/1)](dfd_data_flow.svg)

### BPMN 2.0 Cross-Role Swimlane / Activity Diagram

Visualizes cross-role orchestration across Client, API/Entry, Core Design, and Storage/Effects swimlanes with XOR/AND gateway decisions.

![BPMN 2.0 Cross-Role Swimlane / Activity Diagram](bpmn_swimlane.svg)

### Full Project Call Graph

Maps caller-to-callee invocation topology across modules and effect ports with exact fan-in and fan-out annotations.

![Full Project Call Graph](call_graph.svg)

### Fault Tree Analysis (FTA)

Decomposes top-level system failure through Boolean OR/AND gates into basic fault events (overflow, guard violation, network partition, timeout) and minimal cut sets.

![Fault Tree Analysis (FTA)](fault_tree_fta.svg)

### Event Storming Diagram

Traces domain-driven Event Storming sticky-note flows from Command through Aggregate/Design and Domain Event to Policy and Read Model.

![Event Storming Diagram](event_storming.svg)

### Component & Service Mesh Interaction Topology

Maps services, typed Effect Ports (Db, Http, Queue, Cache), and protocol edges across the runtime mesh.

![Component & Service Mesh Interaction Topology](component_mesh.svg)

