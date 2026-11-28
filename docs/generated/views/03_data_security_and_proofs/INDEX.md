# 03. Data, Security & Formal Proofs — gift_project

[Master Engineering Index](../../README.md) · Offline HTML Atlas (`on-demand`, `.gitignore`-excluded) · [Manifest](../../engineering_manifest.json)

ERD & Schema Evolution, IFC/STRIDE Threat Model, MVS-2A Borrow Lifetime, Wall 2 GFC1 Proof DAG, and Target-Derived Stack Bound (<= thread_stack/4) & Fuel Heatmap.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — gift_project** | [SVG](erd_schema_epoch.svg) | 3 / 2 | Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots. |
| **Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — gift_project** | [SVG](ifc_tini_stride.svg) | 543 / 762 | Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces. |
| **Ownership & MVS-2A Borrow Lifetime Graph — gift_project** | [SVG](mvs2a_borrow_lifetime.svg) | 1586 / 1380 | Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler. |
| **Wall 2 Formal Proof Dependency DAG (GFC1) — gift_project** | [SVG](wall2_gfc1_proof_dag.svg) | 67 / 129 | Traces formal proof dependencies from Preconditions & Axioms through Wall 2 Checked Rules to Conserved Invariants sealed in the GFC1 certificate. |
| **Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — gift_project** | [SVG](stack_redline_fuel_heatmap.svg) | 540 / 759 | Quantifies worst-case static call-stack depth in bytes against the Target-Derived Stack Bound (<= thread_stack/4, active budget 16384 B) alongside deterministic per-function fuel cost. |

### Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — gift_project

Maps typed Gift records, enum domains, design state schemas, v1->v2 zero-downtime epoch migrations, and retired tombstone slots.

![Entity-Relationship Diagram (ERD) & Schema Epoch Evolution — gift_project](erd_schema_epoch.svg)

### Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — gift_project

Enforces High/Secret vs Low/Public non-interference (TINI), tracks Ingress Taint -> Sanitizer -> Clean boundaries, and maps STRIDE threat surfaces.

![Information Flow & Threat Model Diagram (IFC / TINI / STRIDE) — gift_project](ifc_tini_stride.svg)

### Ownership & MVS-2A Borrow Lifetime Graph — gift_project

Visualizes deterministic MVS-2A unique ownership, shared/mutable borrow lifetimes, value moves, and lexical NLL release edges per function and design handler.

![Ownership & MVS-2A Borrow Lifetime Graph — gift_project](mvs2a_borrow_lifetime.svg)

### Wall 2 Formal Proof Dependency DAG (GFC1) — gift_project

Traces formal proof dependencies from Preconditions & Axioms through Wall 2 Checked Rules to Conserved Invariants sealed in the GFC1 certificate.

![Wall 2 Formal Proof Dependency DAG (GFC1) — gift_project](wall2_gfc1_proof_dag.svg)

### Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — gift_project

Quantifies worst-case static call-stack depth in bytes against the Target-Derived Stack Bound (<= thread_stack/4, active budget 16384 B) alongside deterministic per-function fuel cost.

![Call-Stack Depth (Target-Derived Stack Bound <= thread_stack/4) & Fuel Cost Heatmap — gift_project](stack_redline_fuel_heatmap.svg)

