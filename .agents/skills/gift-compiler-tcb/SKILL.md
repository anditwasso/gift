---
name: gift-compiler-tcb
description: Develop or audit the Gift Rust compiler, runtime, CLI, LSP, wire formats, and isolated Wall 2 verifier in the Star-11 workspace.
---

# gift-compiler-tcb

1. Locate the owner in [architecture](../../../ARCHITECTURE.md), the [workspace manifest](../../../Cargo.toml), and [Clean Spec](../../../spec/README.md). Follow the normal CLI or library entrypoint to its implementation and tests.
2. Use the [trust boundary](../../../TRUST_BOUNDARY.md) and [wire registry](../../../spec/machine/wire_protocols_v1.json) for isolation, dependency, budget, and wire constraints. Keep all first-party crate entry points under `#![forbid(unsafe_code)]` and keep Wall 2 independent of Wall 1 and third-party crates.
3. Run `just dag` and `just sloc` for the static trust-boundary checks. Use the Rust CI jobs in [CI](../../../.github/workflows/ci.yml) for compiler behavior on the exact revision. Report static and executable evidence separately.

Use [gift-author](../gift-author/SKILL.md) for Gift source and [gift-formal-proofs](../gift-formal-proofs/SKILL.md) for Lean. The bundled [former crate topology](references/crate-dag-and-spine.md) and Rust scanner describe earlier workspace assumptions.
