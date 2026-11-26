# Gift Monorepo Engineering Governance & Documentation Protocol

> **Scope**: Repository engineering governance, documentation write admission, complete change closure, and verification discipline for **Unified Gift Monorepo (`v2.9+`)**. This protocol governs the Gift repository itself and is not imposed on downstream user Gift applications. Historical Chinese governance originals are archived read-only under `docs/archive/sec_legacy_governance/`.

## 1. Four-Layer Unidirectional Authority & Identity Domains

<a id="documentation-identity-domains"></a>

1. **Strict Unidirectional SSOT Chain** (see [`SPEC-INFO-02`](spec/WORLD_STANDARD_DOCS_ARCHITECTURE.md)):
   - **Layer 1 (Normative SSOT)**: [`docs/spec/*.md`](spec/00_CONSTITUTION_AND_NUMBERS.md) (11 specs + `docs/spec/ref/` machine-readable contracts) and [`docs/adr/ADR-*.md`](adr/README.md) (`ADR-056`–`ADR-069` + [`ADR_LINEAGE_MASTER_001_TO_065.md`](adr/ADR_LINEAGE_MASTER_001_TO_065.md)).
   - **Layer 2 (Machine-Checked Proofs)**: `proofs/lean4/Gift01..Gift57.lean` (57 Lean 4.36.0 modules, `0 sorry` / `0 admit` / `0 custom axiom`), bound upstream via `-- @spec(<ID>)`.
   - **Layer 3 (Sovereign Pure-Rust Implementation)**: `crates/` (12 Rust 2024 crates, `#![forbid(unsafe_code)]`), bound upstream via `// @spec(<ID>)`.
   - **Layer 0 (Read-Only Auto-Projections)**: [`llms.txt`](../llms.txt), [`docs/MASTER_STATUS_TABLE.md`](MASTER_STATUS_TABLE.md), and `docs/.sync_lock.json` — generated exclusively by `giftc docs-sync .` and **never hand-edited**.
2. **Quarantined Non-Normative Zones**:
   - `docs/archive/` (indexed by [`docs/archive/00_ARCHIVE_INDEX.md`](archive/00_ARCHIVE_INDEX.md)) and `legacy/sec-ts-control-plane/` are strictly read-only historical references and must never override Layer 1 SSOT or be depended upon by active Rust crates.
   - Machine-readable repository boundaries are locked in [`BOUNDARY_MANIFEST.json`](../BOUNDARY_MANIFEST.json).
3. **Path & Format Hygiene**:
   - All active documentation and source files must use pure-ASCII paths, UTF-8 without BOM, LF line endings, and deterministic `BTreeMap`/`BTreeSet` serialization.
   - Monolingual discipline applies by default (no duplicate bilingual mirror files).

## 2. Documentation Write Admission & ASMRVE Review

<a id="documentation-write-admission"></a>

1. **Write Admission Rule**: When an implementation edit, refactor, test addition, or single run does not change a stable public contract, architectural boundary, safety/proof invariant, rationale, or open gap, the `docs/` write set stays empty. Real errors, omissions, or semantic changes must be corrected directly in the single owning normative document — never patched by appending contradictory addenda.
2. **Single-Owner Semantics**: Each semantic rule is defined in exactly one owning specification; downstream compiler, runtime, CLI, and migration documents reference it and state only their integration boundary.
3. **ASMRVE Six-Lens Review Checklist** (used as review lenses, not mandatory per-page templates):
   - **Architecture**: problem, necessity, owner, boundary, and rejected alternatives.
   - **Semantics**: meaning, invariants, inputs/outputs, relations, and diagnostic codes.
   - **Mechanism**: algorithm, ordering, concurrency, resource bounds, cancellation, failure, and recovery.
   - **Realization**: actual code, data structures, target profiles, and build/runtime cost.
   - **Verification**: exact subject, revision, environment, claims, evidence, counterexamples, and honest unknowns.
   - **Evolution**: compatibility, migration, preservation, reversal conditions, and retirement.
4. **Deletion Counterfactuals**: Before deleting or archiving any module, spec, or legacy asset, verify its independent value, live consumers, failure-recovery cost, and migration path. Compression may merge synonymous obligations but must preserve boundary conditions and counterexamples.

## 3. Complete Change Closure & Single-Writer Execution

<a id="complete-change-closure"></a>

1. **Single-Writer & Disjoint Ownership**: Each logical run keeps one mutable candidate workspace. Parallel delegation is permitted only with disjoint file ownership; multiple writers must never concurrently mutate the same owner.
2. **Observation vs. Mutation Separation**: Read-only audits and searches must never silently mutate workspace state. Work identity hierarchy is governed by [`config/repository/work-tracking-contract.json`](../config/repository/work-tracking-contract.json).
3. **Failure Discipline**: Diagnose root owners, broken preconditions, and impact closures; never bypass failures by inflating timeouts, deleting assertions, or skipping gates.
4. **Complete Closure Over Local Green**: File existence or isolated unit-test passes never substitute for full-chain verification. Before freezing a candidate tree, run the local verification suite:
   ```bash
   cargo check --workspace --offline --all-targets
   cargo test --workspace --offline
   cargo build --offline -p gift-client-wasm --target wasm32-unknown-unknown --profile gift-wasm-client
   cargo run --offline -p gift-cli --bin giftc -- doctor
   cargo run --offline -p gift-cli --bin giftc -- docs-sync --verify-ssot .
   bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version
   ```
   In memory-constrained environments, run serially (`CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1 RUSTFLAGS="-C debuginfo=0 -C link-arg=-fuse-ld=bfd"`).

## 4. Hosted CI Budget & Release Discipline

- **Hosted CI Is a Scarce Final-Evidence Resource**: GitHub Actions and CodeQL are reserved for final frozen candidate trees to collect evidence that cannot be reproduced locally — never for exploration, trial-and-error, or parameter tuning.
- **Core Product & Runtime Invariants**: Cross-cutting product boundaries, cognitive separation, bitemporal/Belnap semantics, and Day-2 operational invariants are consolidated in [`docs/engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md`](engineering/CORE_PRODUCT_AND_RUNTIME_INVARIANTS.md).
