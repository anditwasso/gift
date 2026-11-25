# 02. Behavior, Protocols & Concurrency — v1_0_spine_suite

[Master Engineering Index](../README.md) · [Offline HTML Atlas](../atlas/engineering_graphs.html) · [Manifest](../ENGINEERING_MANIFEST.json)

UML State Machine, Sequence Diagram, Control Flow Graph, Petri Net (PNML), and Saga 4-Way Recovery.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **UML State Machine Diagram — v1_0_spine_suite** | [SVG](uml_state_machine.svg) | 8 / 12 | Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions. |
| **Sequence Diagram — v1_0_spine_suite** | [SVG](sequence_diagram.svg) | 5 / 10 | Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return. |
| **Control Flow Graph (CFG) & Decision Tree — v1_0_spine_suite** | [SVG](control_flow_graph.svg) | 55 / 42 | Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits. |
| **Petri Net Model (PNML) — v1_0_spine_suite** | [SVG](petri_net_model.svg) | 7 / 10 | Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks. |
| **Saga & 4-Way Outcome Recovery Flow — v1_0_spine_suite** | [SVG](saga_outcome_recovery.svg) | 16 / 17 | Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication. |

### UML State Machine Diagram — v1_0_spine_suite

Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions.

![UML State Machine Diagram — v1_0_spine_suite](uml_state_machine.svg)

### Sequence Diagram — v1_0_spine_suite

Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return.

![Sequence Diagram — v1_0_spine_suite](sequence_diagram.svg)

### Control Flow Graph (CFG) & Decision Tree — v1_0_spine_suite

Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits.

![Control Flow Graph (CFG) & Decision Tree — v1_0_spine_suite](control_flow_graph.svg)

### Petri Net Model (PNML) — v1_0_spine_suite

Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks.

![Petri Net Model (PNML) — v1_0_spine_suite](petri_net_model.svg)

### Saga & 4-Way Outcome Recovery Flow — v1_0_spine_suite

Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication.

![Saga & 4-Way Outcome Recovery Flow — v1_0_spine_suite](saga_outcome_recovery.svg)

## Artifacts in `02_behavior_and_protocols/`

| File | Description |
| --- | --- |
| [petri_net.pnml](petri_net.pnml) | ISO/IEC 15909 Petri Net Markup Language (PNML) |

