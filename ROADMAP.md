# Gift Roadmap

This roadmap governs forward milestone cutlines beyond [`PROJECT_STATUS.md`](PROJECT_STATUS.md) (`v0.2.0`) and [`CHANGELOG.md`](CHANGELOG.md). Every release gate maps deterministically to explicit acceptance criteria in [`OPEN_GAPS.md`](OPEN_GAPS.md) and API freeze policies in [`STABILITY.md`](STABILITY.md).

## Milestone Sequence, Closure Cutlines & Freeze Rules

| Milestone | Release Theme & Freeze Criteria | Required `OPEN_GAPS` Closures | Governance & Spec Gate |
| --- | --- | --- | --- |
| **`v0.2.x`** *(Patch Line)* | Harden Clean Spec v1.0 compliance, Star-11 DAG/SLOC/Spec/Docs invariants, and Wall 2 verification without breaking frozen contracts. Publish private release assets via [release procedure](docs/governance/REPOSITORY_HYGIENE.md#release-procedure). | Maintain live baseline in [`PROJECT_STATUS.md`](PROJECT_STATUS.md) | [STABILITY.md](STABILITY.md) · [SECURITY.md](SECURITY.md) |
| **`v0.3.0`** *(End-to-End Proofs & Bootstrap)* | Wire real `.gift` contract obligations across Gates 1–4, verify emitted machine binaries across native runners, and achieve Stage-2/Stage-3 bootstrap fixed-point compilation over `compiler/zone_{a,b,c}/*.gift`. | **`GAP-V3-01`** · **`GAP-V3-02`** · **`GAP-V3-03`** | `just wave0-gate` + `gift-ops ddc` fixed point |
| **`v0.4.0`** *(Production Ops & Tooling)* | Replace sample payloads in `gift-ops` (`ddc`, `pkg`, `publish`, `pitr`, `sbom`, `telemetry`) with live persistent stores, real build trees, and external telemetry collectors; align VS Code DAP support if scheduled. | **`GAP-V3-04`** (+ DAP item in [`OPEN_GAPS.md §2`](OPEN_GAPS.md#2-verification-and-environment-boundaries)) | Integration tests across persistent stores |
| **`v1.0.0`** *(Permanent Core & ABI Freeze)* | Complete cross-platform hardware-in-the-loop runners (`x86_64`, `aarch64`, `rv64`, Windows, macOS), close hosted provenance where permitted, and permanently lock Clean Spec v1.0, wire schemas (`GFC3-v1`, `GFI2`, `GFTSPAN1`, `GFABI1`), and CLI compatibility. | **`GAP-V1-01`** · **`GAP-V1-02`** | [RFC process](rfcs/README.md) · [GOVERNANCE.md](GOVERNANCE.md) · [STABILITY.md](STABILITY.md) |
