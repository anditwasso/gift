> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-000_TEMPLATE.md)

---
id: ADR-NNN
title: "<Concise, neutral architectural decision title>"
status: proposed
date: YYYY-MM-DD
generation: "Gen 7"
spec_domain: "<Owning Clean Spec or RFC domain>"
supersedes: []
superseded_by: []
depends_on: []
---

# ADR-NNN: <Decision Title>

## Context and Problem

Describe the technical context, the concrete engineering or formal-verification problem to resolve, and the binding constraints.

## Decision

State the adopted design unambiguously using [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) normative keywords (`MUST`, `MUST NOT`, `SHOULD`, `MAY`).

## MECE Boundary Impact Checklist

Every proposed decision MUST satisfy the Dual-Axis MECE Concept Boundary Constitution ([`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)) before acceptance:

- [ ] **Containing Boundary**: Sibling concepts remain pairwise-disjoint and collectively exhaustive; zero dual ownership or orphan constructs introduced.
- [ ] **Intrinsic Boundary**: Internal states, variants, lattice elements, transitions, error modes, and ceilings are total and fail-closed.
- [ ] **Keyword Budget (`+0`)**: Zero new global, contextual, or loop-only keywords added to the frozen 21-word LL(1) surface ([`llms-spec.txt`](../../llms-spec.txt)).
- [ ] **Wall 2 TCB Budget (`+0`)**: Zero new Wall 2 crates, zero Wall 2 hard security invariant violations (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` inline tests), and zero external dependencies introduced ([`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)).

## Rejected Alternatives and Counterexamples

Document alternatives evaluated and rejected during review, including reproducible counterexamples or formal disqualifiers.

## Trade-Offs, Verification, and Rollback Boundaries

State positive gains, structural costs, and explicit residual limits. Specify positive and negative test cases, the real verification entrypoints (`just` gates, `giftc`, `gift-verifier`), required evidence tier (`T0`–`T3`), rollback or supersession triggers, and recovery paths for affected consumers and persisted state.

## Knowledge Graph Edges

Declare directed links to related ADRs, normative RFCs (`RFC-001`–`RFC-005`), specifications, domain blueprints ([`docs/domains/README.md`](../domains/README.md)), and verification assets.
