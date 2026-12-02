> **Language**: **English** | [简体中文](../../../docs/i18n/zh-CN/.agents/skills/gift-compiler-tcb/SKILL.md)

---
name: gift-compiler-tcb
description: Develop or audit the Gift Rust compiler, runtime, CLI, LSP, wire formats, and isolated Wall 2 verifier in the dual-wall workspace.
---

# gift-compiler-tcb

1. Locate the owning crate in [ARCHITECTURE.md](../../../ARCHITECTURE.md), [Cargo.toml](../../../Cargo.toml), [SYSTEM_SNAPSHOT.md](../../../docs/generated/SYSTEM_SNAPSHOT.md), [docs/architecture/](../../../docs/architecture/README.md), and [Clean Spec](../../../spec/README.md). Check exact CLI dispatch and flags in [CLI_REFERENCE.md](../../../docs/reference/CLI_REFERENCE.md).
2. Use [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md) and [wire registry](../../../spec/machine/wire_protocols_v1.json) for isolation, dependency, budget, and wire constraints. Keep all first-party crate entrypoints under `#![forbid(unsafe_code)]`, keep Wall 2 (`crates/gift-tcb-core`, `tcb/`, `bin/gift-verifier`) free of third-party crates and `#![no_std]` for libraries, and keep compiler hot paths free of `HashMap`/`HashSet`.
3. Run `just dag`, `just sloc`, and `python -B scripts/verify_v02_world_standard.py` for static trust-boundary checks. Use the Rust CI jobs in [CI](../../../.github/workflows/ci.yml) (`just check`, `just clippy`, `just test`) for executable compiler verification.

Use [gift-author](../gift-author/SKILL.md) for Gift source and [gift-formal-proofs](../gift-formal-proofs/SKILL.md) for Lean. All wire, DAG, and security invariants live in [docs/architecture/](../../../docs/architecture/README.md) and [TRUST_BOUNDARY.md](../../../TRUST_BOUNDARY.md).
