> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/architecture/COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)

# Gift Compiler Asymptotic Complexity, Zero-Overhead Codegen Quality & 4-Tier Ecosystem Wheel Quarantine Standard (`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY`)

This page documents performance targets, the 4-tier wheel quarantine boundary, and their evidence across the 3-binary toolchain (`giftc`, `gift-verifier`, `gift-ops`). Use [the compiler paths](README.md) for current call sites, [the 10-industry domain atlas](../domains/README.md) for cross-domain primitive reuse (`+0` global keywords), [the security reference](../reference/SECURITY_AND_THREAT_MODEL.md) for the 6-layer runtime stack, and [the benchmark procedure](../../BENCHMARKS.md) for target measurements.

## 1. Compiler Full-Stage Asymptotic Time & Space Complexity Contract

The table below records the design complexity targets by compilation stage. Applicability depends on each operator and input domain, and cross-platform determinism is verified through observable outputs.

| Compilation Stage | Implementing Crate | Time Bound | Space Bound | Core Mechanism & Degradation Guard |
| :--- | :--- | :---: | :---: | :--- |
| **Lexical Scanning & LL(1) CST Parsing** | [`crates/gift-syntax`](../../crates/gift-syntax/) | $O(N)$ | $O(N)$ | Deterministic single-pass DFA scanning + non-backtracking $k=1$ LL(1) / Pratt parser + error synchronization boundaries; prevents regex backtracking blowup. |
| **Type / MVS-2a / Effect Checking** | `gift-typeck`, `gift-mem`, `gift-effect` | $O(N \log N)$ | $O(N)$ | Bidirectional HM unification (path-compressed union-find) + `BTreeMap` symbol tables ($O(\log N)$) + sparse worklist borrow liveness; statically rejects polymorphic recursion (`HB-04`). |
| **Maranget Decision-Matrix Compilation** | `gift-typeck` / `gift-ir` | $O(M \cdot K)$ | $O(M \cdot K)$ | Necessity-column specialization building DAG-shared decision trees, checking exhaustiveness and dead arms simultaneously at compile time. |
| **Middle-End IR Optimization Pipeline** | [`crates/gift-ir`](../../crates/gift-ir/) (`unified_kernel`, `opt`) | $O(N \log N)$ | $O(N)$ | IPO L1i inlining, SCCP/GVN/LICM, fuel-bounded `egg`/E-Graph equality saturation, Click GCM, Polyhedral/SLP, and Pettis-Hansen block layout; strictly bounded lattice height and fuel. |
| **Register Allocation & Multi-Target Emission** | [`crates/gift-codegen`](../../crates/gift-codegen/) | $O(N \log N)$ | $O(N)$ | LexBFS-PEO chordal / George–Appel IRC coloring, Linear-Scan, Direct-IR emission (7 targets), Cranelift ELF, and Rust-0 (9-pass) emission. |
| **Independent Wall-2 `GFC3-v1` Re-Verification (`T2`)** | `gift-tcb-core`, `tcb/*`, `bin/gift-verifier` | $O(\lvert P \rvert + \lvert \pi \rvert)$ | $O(\lvert P \rvert + \lvert \pi \rvert)$ | Linear deterministic checking over a supplied proof DAG; complex proof search stays in Wall 1 / external solvers and never blocks Wall 2 ([TRUST_BOUNDARY.md](../../TRUST_BOUNDARY.md)). |

### 1.1 Hyperscale Incremental Scaling Contract (10 – 100M LOC Boundary)

These mechanisms are design targets for large-scale incremental workloads. Actual latency and memory require measurements pinned to a machine, corpus, working set, and cold/warm state. [Historical performance obligations](../../OPEN_GAPS.md#historical-obligation-routing)
1. **$O(\text{active\_working\_set})$ LRU CST Memory Working Set**: Unopened or inactive modules may evict green-tree bodies, retaining only lightweight 3-tier `GFI2` (`GFI2-GUA` / `GFI2-PRIV` / `GFI2-SRC`) content-addressed digests.
2. **$O(\lvert F \rvert)$ Assume-Guarantee Compositional Verification Target**: Records local assumptions, guarantees, and evidence per exported unit; short-circuits only when the interfaces, effects, and proof contracts actually consumed by downstream modules are unchanged. Incremental results are compared against a full build at the same revision, recording affected closures and worst-case work.
3. **Zone A Deterministic Tree-Reduction Parallelism**: Uses fixed chunking and merge order. Parallel plans are permitted only when arithmetic and failure semantics allow reassociation or reordering, preserving exact conditions for floating-point rounding, overflow, early exits, and aliased writes. Cross-thread results are verified against the declared serial reference.
4. **Static Performance Anti-Patterns**: Growing-input workloads are used to expose unbounded allocations inside loops, cross-module `N+1` queries, and implicit quadratic complexity. Complexity claims record input size, working set, cache state, and exercised execution paths.

## 2. Rust-0 Emission & Unified `T0`–`T3` Proof Evidence Boundary

The [Rust-0 evidence boundary](RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) owns the implemented emitter scope (`T2` static audit and differential checks). [The Gift65 model](../../proofs/lean4/Gift/Integration/Gift65_Rust0SpeedPareto.lean) gives a `T1` abstract model comparison. Hardware timing and `T3` certified target parity require measurements and mechanical extraction against the configured build and workload.

## 3. 4-Tier Ecosystem Wheel Quarantine Boundary & Zone C 21/21 Ejection Matrix

> **Critical Distinction (`v0.2.0`)**: The four quarantine tiers MUST remain strictly separated:
> 1. **Tier 0 (Wall-2 TCB)**: Strictly `0` external dependencies, `#![no_std]` libraries, `#![forbid(unsafe_code)]`, and `0` inline `src/` tests ([Trust Boundary](../../TRUST_BOUNDARY.md)).
> 2. **Tier 1 / Tier 2 (Wall-1 Compiler & Toolchain)**: Zero-external-dependency Direct-IR bootstrap lane (Tier 1) and default-enabled industrial compiler/LSP/Ops libraries (Tier 2); see [Toolchain Configuration](../reference/TOOLCHAIN.md) for exact dependency closures.
> 3. **Tier 3 (Ejected Target Project Zone C Ecosystem, `giftc eject` Effect-Pruned Wheel Injection)**: When generating a user's Three-Zone Rust workspace `host_runtime/Cargo.toml`, [`crates/gift-codegen/src/sota_wheels_synth.rs`](../../crates/gift-codegen/src/sota_wheels_synth.rs) prunes and injects only the external libraries from the `21/21` matrix below whose effect categories appear in the source (never leaking into `core_domain` Zone A or Gift's Wall-2 TCB).

### 3.1 `sota_wheels_synth.rs` 21/21 Ejected Target Zone C Ecosystem Wheel Matrix

The table below maps 1-to-1 to `crates/gift-codegen/src/sota_wheels_synth.rs::SOTA_WHEELS_REGISTRY` (Tier 2/3 libraries are synthesized into ejected target projects strictly by effect pruning):

| # | Ecosystem Crate & Pinned Version | Functional Domain | Ejection Tier | Trigger Effect Category / Engineering Responsibility |
| :-: | :--- | :--- | :---: | :--- |
| 1 | `logos = "0.14"` | Lexical Frontend | Tier 2 Tooling | `CompilerFrontend`: deterministic DFA lexical scanner. |
| 2 | `rowan = "0.15"` | Syntax Tree Frontend | Tier 2 Tooling | `CompilerFrontend`: immutable red-green lossless CST. |
| 3 | `salsa = "0.18"` | Incremental Computation | Tier 2 Tooling | `CompilerFrontend`, `Lsp`: on-demand incremental queries and early-cutoff caching. |
| 4 | `lsp-server = "0.7"` | Language Server | Tier 2 Tooling | `Lsp`: JSON-RPC 2.0 stdio transport skeleton. |
| 5 | `lsp-types = "0.97"` | Language Server | Tier 2 Tooling | `Lsp`: LSP 3.17 protocol type definitions. |
| 6 | `miette = "7"` | Compiler Diagnostics | Tier 2 Tooling | `Cli`: multi-span terminal diagnostic rendering. |
| 7 | `clap = "4"` | CLI Parsing | Tier 2 Tooling | `Cli`: structured CLI argument parsing and help generation. |
| 8 | `toml = "0.8"` | Manifest Parsing | Tier 2 Tooling | `Pkg`, `Config`: deterministic manifest and lockfile parsing. |
| 9 | `pubgrub = "0.2"` | Dependency Resolution | Tier 2 Tooling | `Pkg`: CDCL conflict-driven version solver. |
| 10 | `blake3 = "1.5"` | Content-Addressed Hashing | Tier 1 Bridge | `Crypto`, `Hash`, `Audit`: fast deterministic digests. |
| 11 | `subtle = "2.6"` | Side-Channel Defense | Tier 1 Bridge | `Crypto`, `Secret`, `Auth`: constant-time comparison primitives. |
| 12 | `ciborium = "0.2"` | Canonical Wire Encoding | Tier 3 Zone C | `Codec`, `Wire`, `Events`: bounded CBOR encoding/decoding. |
| 13 | `rust_decimal = "1.36"` | Financial Fixed-Point Decimal | Tier 3 Zone C | `Ledger`, `Money`, `Decimal`: decimal financial interoperability. |
| 14 | `jiff = "0.1"` | Timezones & Calendars | Tier 3 Zone C | `Clock`, `Time`, `Cron`: embedded TZDB calendar calculations. |
| 15 | `tokio = "1"` | Zone C Async Runtime | Tier 3 Zone C | `Async`, `Net`, `Http`, `Grpc`, `Db`, `Io`: effect-pruned async execution, forbidden in Zone A. |
| 16 | `reqwest = "0.12"` | Zone C HTTP Transport | Tier 3 Zone C | `Http`, `Net`, `Ai`: pure `rustls-tls`, `json` transport client. |
| 17 | `tonic = "0.12"` | Zone C gRPC Transport | Tier 3 Zone C | `Grpc`: HTTP/2 gRPC host adapter. |
| 18 | `sqlx = "0.8"` | Zone C Relational Storage | Tier 3 Zone C | `Db`, `Sql`, `Storage`: `postgres` async parameterized queries. |
| 19 | `rustls = "0.23"` | Zone C TLS Security | Tier 3 Zone C | `Tls`, `Http`, `Net`: pure-Rust TLS 1.2/1.3 protocol stack. |
| 20 | `jsonwebtoken = "9"` | Zone C Token Verification | Tier 3 Zone C | `Auth`, `Jwt`: standard JWT verification and claim decoding. |
| 21 | `proptest = "1.5"` | Property & Shrinking Tests | Dev / Test | `Test`: structured test-case shrinking, forbidden in production dependencies. |

*(Note: 5 additional `COMPILER_BACKEND_WHEELS` Cranelift crates are gated under the `CompilerBackend` category; see `sota_wheels_synth.rs` and [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md).)*

### 3.2 Zone C Host Boundary & 6-Layer Runtime Defense-in-Depth Contract

Every host, FFI, or external-wheel adapter placed in Zone C **MUST** attach to the 6-layer acyclic runtime stack ([`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)) and enforce four defenses:
1. **Unidirectional Dual-Taint Lattice Sanitization (`Untrusted<T>` -> `Clean`; `CryptoSecret` decoupled from `PrivacyPhi`)**: Zone A is strictly forbidden from calling FFI directly; Zone B invokes external boundaries only through an explicit `port`, forcing return values into `Untrusted<T>` until range, schema, or signature validation promotes them into the core.
2. **L0 `gift-ffi-bridge` Panic Firewall & `Secret<T>` Redaction**: External calls pass through `catch_unwind` + a sticky poison lock folding panics into 24B `Outcome4::HALT`; dynamic panic text that may carry `Secret<T>` context **MUST NOT** propagate into state machines or logs.
3. **L2 Orthogonal 13-Bit Capability & Bounded Budget Contract**: Every cross-boundary host call MUST bind a `CapabilityPolicy` (splitting `FsRead`/`FsWrite`, `NetLoopback`/`NetEgress`, `ClockMono`/`ClockWall`, `Env`/`Process`) and `S2 BudgetEntryV1`; timeouts or exhaustion map directly to `Outcome4::CANCEL` or `HALT`.
4. **Append-Only SHA-256 Audit Chain & `GFTREC01` Forensics**: Every FFI fault and policy denial is appended to a tamper-evident hash-chained audit log supporting deterministic replay and security audits.
