> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md)

---
id: ADR-064
status: frozen
cell: I1-I5->O1-O4/Pareto
discipline: Meta/Information-Theory
axis: Shannon-Intent-Optimality
---

# ADR-064: Shannon Source–Channel Optimality, 6-Slot Intent Basis, 20 Proof Goals, and Final `TD-1`–`TD-5` Decisions

- **Status**: Accepted & Locked
- **Refines**: [Core Constitution](../archive/README.md#v01-corpus-disposition) · [M1](../archive/README.md#v01-corpus-disposition) · [M2](../archive/README.md#v01-corpus-disposition) · [M3](../archive/README.md#v01-corpus-disposition) · [M4](../archive/README.md#v01-corpus-disposition) · [M5](../archive/README.md#v01-corpus-disposition)

## Core Decisions
1. **6 Orthogonal Intent Slots**: Language syntax hardcodes no business-specific intent and instead provides exactly 6 orthogonal intent slots (Ontology, Causality, Laws, Units/Dimensions, Boundaries/Time, and Unknown Holes); all mechanical details with conditional entropy $H(\text{Detail} \mid \text{Intent}) = 0$ (bitwidth, alignment, borrowing, overflow erasure, async coloring) incur strictly 0 bits of surface encoding.
2. **Shannon Channel Error-Correction Redundancy Law**: Every retained explicit marker (`FE-04` boundary signatures, `<-` vs `=`, `check ... else`, `always`/`keep`/`never`) serves as minimal error-correcting parity bits, guaranteeing an error radius $= 1$ and zero local distortion on 10-line slices read outside an IDE.
3. **5 Permanent Pareto-Frontier Decisions (`TD-1`–`TD-5`)**:
   - `TD-1`: Adopt the sole bounded loop `for` (plus in-loop `break`/`continue : Never`) and permanently forbid `while`/`loop`;
   - `TD-2`: Leading `_helper` denotes module-private visibility, while 4-tier cross-package visibility is governed by `gift.toml [exports]`;
   - `TD-3`: Separate flat early exit into `check cond else { e : Never }` (zero overloading on `when`);
   - `TD-4`: Reserve `port` exclusively for impure external effects, using structural function signatures `T: { ... }` for pure static generic bounds;
   - `TD-5`: Remove dual-mode `:` indentation blocks and lock `{ ... }` blocks and `[:]` map literals as the sole form.
4. **20 Closed Proof Goals (`G-01`–`G-20`)**: Strictly derived from 4 phase transitions ($I \to S \to T \to C \to M$) × 4 axioms (Uniqueness, Fidelity, Completeness, Optimality), closed end-to-end by `Gift01`–`Gift55`.

## MECE & Normative Cross-References

- **Selective Control & Zero-Keyword Domain Closure**: [`../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md`](../concepts/LANGUAGE_PHILOSOPHY_AND_SELECTIVE_CONTROL.md) · [`../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Normative Core Constitution & Proof Matrix**: [`../../spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md) · [`../concepts/VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)
- **MECE Concept Boundary Constitution**: [`../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
