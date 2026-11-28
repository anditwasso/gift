# 02. Behavior, Protocols & Concurrency — gift_project

[Master Engineering Index](../../README.md) · Offline HTML Atlas (`on-demand`, `.gitignore`-excluded) · [Manifest](../../engineering_manifest.json)

UML State Machine, Sequence Diagram, Control Flow Graph, Petri Net (PNML), and Saga 4-Way Recovery.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **UML State Machine Diagram — gift_project** | [SVG](uml_state_machine.svg) | 7 / 8 | Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions. |
| **Sequence Diagram — gift_project** | [SVG](sequence_diagram.svg) | 5 / 10 | Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return. |
| **Control Flow Graph (CFG) & Decision Tree — gift_project** | [SVG](control_flow_graph.svg) | 1914 / 1690 | Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits. |
| **Petri Net Model (PNML) — gift_project** | [SVG](petri_net_model.svg) | 6 / 6 | Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks. |
| **Saga & 4-Way Outcome Recovery Flow — gift_project** | [SVG](saga_outcome_recovery.svg) | 14 / 15 | Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication. |

### UML State Machine Diagram — gift_project

Models design state machines with states, guards, actions, conservation invariants, and Error/Halt transitions.

![UML State Machine Diagram — gift_project](uml_state_machine.svg)

### Sequence Diagram — gift_project

Traces end-to-end protocol choreography from Client through Entry fn, Design State Machine, Effect Handler, and Compensation/Return.

![Sequence Diagram — gift_project](sequence_diagram.svg)

### Control Flow Graph (CFG) & Decision Tree — gift_project

Maps intra-procedural basic blocks, conditional branches, exhaustive match decision trees, loop back-edges, and normal/error exits.

![Control Flow Graph (CFG) & Decision Tree — gift_project](control_flow_graph.svg)

### Petri Net Model (PNML) — gift_project

Formal Place/Transition Petri Net modeling token conservation across design state pools, guarded transitions, and fail-closed halt sinks.

![Petri Net Model (PNML) — gift_project](petri_net_model.svg)

### Saga & 4-Way Outcome Recovery Flow — gift_project

Visualizes Gift's 4-way outcome algebra (Ok / Fail / Cancel / Halt) and reverse-order idempotent compensation paths with receipt deduplication.

![Saga & 4-Way Outcome Recovery Flow — gift_project](saga_outcome_recovery.svg)

## Artifacts in `views/02_behavior_and_protocols/`

| File | Description |
| --- | --- |
| [petri_net.pnml](petri_net.pnml) | ISO/IEC 15909 Petri Net Markup Language (PNML) |

