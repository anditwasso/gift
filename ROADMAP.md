# Gift Roadmap

This roadmap governs forward milestone cutlines beyond [`PROJECT_STATUS.md`](PROJECT_STATUS.md) (`v0.2.0` + Wave 24–25 closures) and [`CHANGELOG.md`](CHANGELOG.md). Every release gate maps deterministically to explicit acceptance criteria in [`OPEN_GAPS.md`](OPEN_GAPS.md) and API freeze policies in [`STABILITY.md`](STABILITY.md).

## Milestone Sequence, Closure Cutlines & Freeze Rules

| Milestone | Release Theme & Freeze Criteria | Required `OPEN_GAPS` Closures | Governance & Spec Gate |
| --- | --- | --- | --- |
| **`v0.2.x`** *(Patch Line)* | Maintain the verified Wave 24–25 baseline (`61/61` cross-target showcase, `10/10` Stage-1/Stage-2 bootstrap, `95` Lean modules / `1,820` theorems at L1+L2, `58/58` `std.*`, Wall 2 15/15 SLOC budgets, Day-2 SRE `gift-ops`, LSP 3.17 + VS Code v1.0) and publish private release assets via [release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure). | Maintain live baseline in [`PROJECT_STATUS.md`](PROJECT_STATUS.md) | [STABILITY.md](STABILITY.md) · [SECURITY.md](SECURITY.md) |
| **`v0.3.0`** *(L3 Extraction, Full Proofs & Self-Compilation)* | Complete **L3 mechanical Rust-to-Lean extraction**, wire arbitrary `.gift` contract obligations across Gates 1–4, and achieve **full compiler self-compilation replacing Rust `giftc`** (Stage-2 -> Stage-3 fixed point over `compiler/**/*.gift`). | **`GAP-V3-01`** · **`GAP-V3-02`** · **`GAP-V3-03`** | `just wave0-gate` + `gift-ops ddc` Stage-2/3 fixed point |
| **`v0.4.0`** *(Production Ops & Tooling)* | Connect Day-2 SRE `gift-ops` (`ddc`, `pkg`, `publish`, `pitr`, `sbom`, `telemetry`) to external persistent stores, real build trees, and live OTLP/Prometheus collectors; implement `giftc debug --dap` to align with VS Code v1.0. | **`GAP-V3-04`** (+ DAP item in [`OPEN_GAPS.md §2`](OPEN_GAPS.md#2-verification-and-environment-boundaries)) | Integration tests across persistent stores |
| **`v1.0.0`** *(Permanent Core & ABI Freeze)* | Complete **native macOS ARM64**, **native Windows x86-64**, and **Linux AArch64 / RISC-V 64** hardware-in-the-loop execution runners, close hosted provenance where permitted, and permanently lock Clean Spec v1.0, wire schemas (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`), and CLI compatibility. | **`GAP-V1-01`** · **`GAP-V1-02`** | [RFC process](rfcs/README.md) · [GOVERNANCE.md](GOVERNANCE.md) · [STABILITY.md](STABILITY.md) |
