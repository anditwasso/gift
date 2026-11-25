# Gift Unified Engineering Constitution (Layer 0 SSOT)

- **Doc ID**: `GIFT-CONST-L0-2026`
- **Version**: `v2.0` (Milestone 74 Zero-Loss Constitutional Fusion)
- **Standards**: ISO/IEC/IEEE 42010:2022, RFC 2119 / RFC 8174
- **SSOT Layer**: `0` (Normative Constitutional Root)
- **Authoritative Sources**: `ai_repo/SYSTEM_CONSTITUTION.md` (`G1–G10`, `Rule 34` M0/A1–A5/R1–R6/5-Gate/`v30.0–v35.0`) + `sec_repo/BOUNDARY_MANIFEST.json` + `sec_repo/crates/gift-author-kernel/M0_BOUNDARY_AXIOMS.md` + `spec/01` & `spec/08`

---

## 1. Meta-Methodology & Epistemic Discipline (`G1–G10`)

1. **Zero Hype & Falsifiable Boundaries (`GOV-01` / `G1`)**: All claims MUST state explicit preconditions, decidability limits, and empirical/formal evidence. Superlatives ("100% bug-free", "always decidable", "forever optimal") are **FORBIDDEN**.
2. **Evidence Admission Tiers (`GOV-03`)**:
   - **`[Tier-A]` (Implemented & Live-Verified)**: Compiled and verified in `sec_repo/crates/` by `cargo test` / `gate*` / `lean` exit 0.
   - **`[Tier-B]` (Designed & Ablation-Ready)**: Formally specified in `spec/00..10` with bounded migration path, not yet wired end-to-end in `crates/`.
   - **`[Tier-C]` (Exploratory / Out-of-Scope)**: Strictly excluded from mainline architectural premises.
3. **Zero Arbitrary Magic Numbers (`GOV-10` / `G2` / Rule 30–31)**: Every numeric threshold MUST cite (a) a math/physical/hardware constant (e.g., `64B` cache line, `16_384B` Zone A stack redline), (b) an empirical scaling law, or (c) an orthogonal irreducible derivation. Structural TCB minimization (`{syn, sha2}` only in Wall 2) replaces arbitrary LOC caps.
4. **Zero-AI-Inside-Compiler Iron Law (`TOOL-01` / Rule 34 `v31.0`)**: `zero_ai_inside_compiler = true`, `ai_role = "EXTERNAL_USER_ONLY"`. Compiler passes (`L0–L3`) MUST be 100% deterministic with zero LLM/stochastic code.
5. **M1+ Rust-Only Single Target (`GOV-15` / Rule 34 `v30.0`)**: `m0_js_policy = "FROZEN_COMPAT_ONLY"`, `m1_primary_target = "rust_only"`, `m1_js_expansion = "FORBIDDEN"`.
6. **Wheel-First Anti-NIH (`GOV-14` / Rule 34 `v35.0`)**: Reuse mature ecosystems (`rustc`/LLVM, `Z3`/`cvc5`/`Carcara`, LSP 3.17, Salsa, `egglog`, `ICU4X`, `jiff`, Sigstore/TUF, `cargo-vet`) via `DEL-01..DEL-10` boundary contracts.

---

## 2. Core–Surface Duality & Control-Structure Closure

### 2.1 Surface Language (Sole User-Facing Gift Syntax — `SYN-01..SYN-16`)
- **Three Felleisen-Irreducible Surface Primitives**:
  1. **Entity & Law** (`Name { ... }` / `Name:`): Data, enums, state machines, `always` invariants, `keep` conservation laws, `never` forbidden states, and guarded transitions.
  2. **Causal Rule** (`rule(x) = ...` / `rule(x) when cond { ... }`): Pure computation with local bindings, `when`/`else`, `match`, chained inequalities (`0 < x <= n`), and checked/proof-erased `+ - * / %`.
  3. **World Boundary** (`port Name { ... }` / `bind Name { ... }`): All I/O, DB, clock, audit, and FFI converge at port boundaries; internal rules never carry `with Eff` or `perform` boilerplate.
- **Frozen Global Keywords (12)**: `always`, `keep`, `never`, `when`, `else`, `match`, `port`, `bind`, `unit`, `decide`, `true`, `false`.
- **Frozen Contextual Keywords (3)**: `by`, `within`, `round`.
- **Dual-Mode Block Syntax (`SYN-05` / `ADR-053`)**: Explicit braces `{ ... }` (canonical primary style, zero indentation fragility, multiline zero-semicolon) + optional `:` indentation compatibility, lowering to byte-identical CST/IR (`ll1ConflictCount = 0`, exact 48 LL(1) outer productions + 14-level Pratt expressions).
- **Mandatory Boundary Signatures (`SYN-11`)**: `port` declarations and exported `entity` rules MUST carry explicit contracts (`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`); private/local rules retain zero-annotation Rank-1 inference.
- **Entity-Only Mutation (`SYN-12`)**: Mutation (`-=`, `+=`, `=`) is legal ONLY on an entity's own fields inside its causal transitions (`E-MUT-EXTERNAL-PARAM-FORBIDDEN`, `E-MUT-OUTSIDE-ENTITY`).
- **Permanent Surface Bans (`SYN-03`, `SYN-04`)**: Zero `@` attributes, zero macros, zero `let`/`var`/`mut`, zero `fn`/`design`/`spec`/`effect`/`handle`/`perform`/`with`, zero `+?`/`-?`/`*?`, zero manual bit-widths `u8..i64`, zero `unsafe`, zero `null`/`nil`, zero unbounded `while`/`loop`, zero `/* ... */` comments, zero Bidi Trojan-Source chars (`SYN-07`).

### 2.2 Locked M0 Kernel Primitives, Exclusion Axioms & Rules (`Rule 34`)
- **5 Irreducible M0 Kernel Primitives**: (1) State & Invariant; (2) Transition & Effect Boundary; (3) Belnap–Dunn 4-valued bilattice (`TRUE/FALSE/BOTH/NONE`) + MUS/MCS; (4) Pos/Neg transitive invalidation + monotonic tombstones; (5) Honest halting & sovereignty (`UnresolvedHole`/`ResourceLimit`/5-way `Verdict`).
- **M0→M1 Five-Gate Protocol (`GOV-12`)**: (1) Felleisen non-eliminability; (2) Decidability class + `ResourceLimit` exit; (3) Orthogonality + live consumption; (4) External adversarial tests; (5) Bit-identical M0 non-regression.
- **5 Exclusion Axioms (`A1–A5`)**: `A1` no continuous/float dynamics in M0; `A2` no in-step open-world ontology mutation (epoch switch only); `A3` no open pragmatics/game equilibria (`UnresolvedHole`); `A4` no self-verification or self-auth (`model_permit != host_grant`); `A5` no illusory lossless cross-layer inverse functor.
- **6 Irreducible Rules (`R1–R6`)**: `R1` Non-Collapse; `R2` Non-Amplification; `R3` Lexicographic Hard-First Dominance; `R4` Transitive Invalidation & Tombstones; `R5` Modality & Authority Orthogonality; `R6` Honest Budget Exhaustion (`ResourceLimit`).

---

## 3. Dual-Wall Verification, Evidence Lattice & Honest Boundaries

- **Wall 1 / Wall 2 Isolation (`VER-06`, `VER-07`)**: Untrusted Wall 1 solvers pass ONLY immutable `GFC1 v2` certificates (opcodes `0x01..0x0B`; `0xFF TrustHole` unconditionally rejected in `--strict`/Zone A) + `PredAst` hash to Wall 2 (`gift-kernel-checker`: `#![forbid(unsafe_code)]`, pure function, `{syn, sha2}` minimal TCB).
- **Non-Vacuity Gate (`VER-08`)**: Non-trivial specs require `AntiTautologyWitness` `(M+, M-)`.
- **Evidence Lattice (`VER-09`)**: `Proven > Dst > Trust`; $\mathcal{E}(B) \preceq \bigsqcap_i \mathcal{E}(A_i)$ (anti-proof-laundering).
- **8 Honest Mathematical/Physical Boundaries (`HB-01..HB-08`)**:
  - `HB-01`: Halting / Rice / `QF_NIA` undecidability & unbounded Zone B/C heap (`ResourceLimit` + Zone A totality + `MemoryBudget`).
  - `HB-02`: Spec-to-Intent semantic gap (mitigated via `--mutate-spec` + `AntiTautologyWitness`).
  - `HB-03`: External Oracle Drift (`Untrusted<T>`, E2 Outbox, `std.reconcile`, `GFTREC01`).
  - `HB-04`: *Trusting Trust* & Hardware TCB (mitigated via 3-way DDC, SLSA L3/L4, HSM/TEE).
  - `HB-05`: CAP / FLP / Two Generals (mitigated via CALM, `EscrowQuota`, `FencingToken`, `after(d)`).
  - `HB-06`: Information-theoretic loss of dead-stored intermediates under `-O3` algebraic e-graph erasure (`--debug`/`-O0` & CPS checkpoints guarantee full inspection).
  - `HB-07`: Future civil-time-to-UTC bijections & locale collation drift (delegated to version-pinned `ICU4X` + `jiff` TZDB).
  - `HB-08`: Microarchitectural Spectre/Meltdown & physical EM/power leaks (isolated via Zone C HSM/TEE + `BINSEC/Rel` binary CT audit).

---

## 4. Security, Memory, Supply Chain & Evolution Redlines

- **3-Zone Isolation (`SEC-01`, `SEC-02`)**: Zone A (`core_m0`: `#![no_std]`, 0 alloc, `<= 16 KiB` / 32-frame stack, 0 FFI/IO); Zone B (`dist_m2`: `PersistedCps<S>`, 0 direct FFI); Zone C (`app_host`: sole legal FFI host with `catch_unwind` + `TaintGate` sanitizer).
- **Zero-Alloc & Quality Gate (`MEM-01..MEM-07`)**: Workspace-wide `#![forbid(unsafe_code)]`, `#[repr(C)] #[repr(align(64))]`, `!needs_drop`, `BTreeMap`/`BTreeSet` only (ban `HashMap`/`HashSet`), zero `dyn` dispatch, zero `#[allow(...)]`, `10,000 bps` 8-point codegen audit, `extreme_release` (`opt-level=3`, `lto="fat"`, `codegen-units=1`, `panic="abort"`).
- **Mode 3 IFC & Multi-Tenant RLS (`SEC-03..SEC-05`)**: `Secret<T>` non-interference + zero-on-drop; `Untrusted<T>` taint firewall; Pre-RRF tenant pushdown.
- **Zero-RCE Supply Chain (`SEC-07`, `SEC-08`)**: Zero `build.rs`, zero proc-macros, air-gapped `gift-vm` comptime, monotonic capability attenuation ($\text{Cap}(\text{dep}) \subseteq \text{Grant}(\text{parent}, \text{dep}) \subseteq \text{Cap}(\text{parent})$).
- **Zero-Downtime Evolution (`SEC-09`)**: `GIFT:FIELD:V2` BLAKE3 field IDs, `#N: _` permanent tombstones, `schema.lock` cliff guard (`W-OWN-LAYOUT-WIDENED`), `EXPAND -> BACKFILL -> CONTRACT`.
- **Single-Language Diagnostics (`TOOL-04`, `TOOL-05`)**: Zero `.rs`/`rustc` leakage, zero banned academic jargon, 5-field proof-grade diagnostics (`GFTSPAN1` span, canonical code, derivation chain, witness/MUS, `MachineApplicable` fix-it) + SARIF 2.1.0.
