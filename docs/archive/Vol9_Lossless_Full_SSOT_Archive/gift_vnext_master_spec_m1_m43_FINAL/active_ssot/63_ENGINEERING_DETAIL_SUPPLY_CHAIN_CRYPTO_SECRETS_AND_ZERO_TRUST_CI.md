# 63. Engineering Detail: Supply-Chain Security, Cryptographic Pinning, `Secret<T>`/`SealedPii<T>` Constant-Time Pipeline & Zero-Trust SLSA L3/L4 + 3-Way DDC CI

> **Document ID:** `63_ENGINEERING_DETAIL_SUPPLY_CHAIN_CRYPTO_SECRETS_AND_ZERO_TRUST_CI.md`  
> **Milestone:** Milestone 38 — Engineering Detail Specifications (Pure Design Only — Zero Rust Implementation)  
> **Authoritative Cross-References:**  
> - `00_SUPREME_AUDIT_CONSTITUTION.md` (Laws L01–L25)  
> - `04_WALL2_WIRE_CRYPTO_REGISTRY.md` (`GFC1 v2`, `GFI1 v2`, SHA-256 vs. BLAKE3 Split, Wall 2 `{syn, sha2}` Governance)  
> - `08_FIVE_FUNDAMENTAL_LAWS_MITIGATIONS.md` (Law #4 *Trusting Trust* 3-Way DDC & SLSA L3/L4 Defense-in-Depth)  
> - `16_GOD_TIER_MODULE_PACKAGE_AND_WORKFLOW_ECOSYSTEM.md` (Filesystem-as-Module, `gift.lock` v2, Effect-Budget Sandbox)  
> - `17_GOD_TIER_ERROR_CATALOG_AND_DIAGNOSTIC_CONSTITUTION.md` & `44_UNIFIED_DIAGNOSTIC_CONSTITUTION_V2_M36.md` (`gift.diag.v1` Codes)  
> - `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (`REF-SECRET-2`, `E-IFC-SECRET-SIZE-LEAK`)  
> - `47_BACKEND_STRATEGY_RUST0_VS_LLVM_CRANELIFT_C23_WASM.md` (Multi-Backend Codegen & IP/Decompilation Hardening)  
> - `48_INCREMENTAL_COMPILATION_SALSA_NAME_RES_AND_GFI1_V2.md` (`GFI1 v2` 208B Header & 4-Hash Early Cutoff)  
> - `50_MEMORY_LAYOUT_ABI_NICHE_OPTIMIZATION_AND_STACK_BOUNDS.md` (5-Arg `core_m0` ABI & Static Zone A Stack Bounds)  
> - `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` (`gift-vm` Path C DDC Oracle & Air-Gapped `P3.75`)  
> - `APPENDIX_B_GIFT_TOML_LIMITS.toml` (Class 1 vs. Class 2 Limits)  
> **Constitutional Compliance Locks:** `+0` global keywords (Law L06) · `+0` `@` attributes (Law L04) · `+0` Wall 2 crates (`{syn, sha2}` only, zero arbitrary LOC caps, Laws L09 & L12) · Pure Design Only (Law L02) · Strict SHA-256 (Wall 2 / `GFI1 v2` / `GFC1 v2` / sysroot) vs. BLAKE3 (everything outside Wall 2) cryptographic separation (`HC-03`/`HC-09`) · Strict `GFTSPAN2` vs. `GSP2` wire disambiguation (`NC-04`).

---

## 0. Executive Security Architecture & Zero-Trust Threat Model

Gift v1.0 enforces **defense-in-depth across the entire software lifecycle**—from third-party dependency ingestion through compile-time information-flow control (IFC), constant-time machine-code lowering, hermetic cross-OS reproducible builds, and 3-way Diverse Double-Compiling (DDC). Rather than relying on runtime sandboxes or developer discipline after the fact, every security boundary fails closed statically before user code executes or ships.

```text
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ 1. SUPPLY-CHAIN INGESTION & EFFECT-BUDGET FIREWALL (Pre-Compile Gate — Zero RCE)    │
│    Registry Tarball -> Archive Guard (0 build.rs, 0 proc-macro, 0 .rs/.c/.sh/.wasm) │
│    -> gift.lock v2 (source_tree_blake3 + gfi1_v2_sha256 + max_effects + Sigstore)   │
│    -> Monotonic Transitive Attenuation Check: E-SEC-DEP-EFFECT-ESCALATION           │
└──────────────────────────────────────────┬──────────────────────────────────────────┘
                                           ▼
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ 2. COMPILE-TIME IFC/TINI & CONSTANT-TIME PIPELINE (P3.0 / P3.75 / P5 / P7)          │
│    Secret<T> & SealedPii<T, Subject, Purpose> (GFENV1 AEAD + GFSHRED1 O(1) erasure) │
│    -> P3.0/P3.75: E-SEC-SECRET-BRANCH, E-IFC-SECRET-LEAK, E-IFC-SECRET-SIZE-LEAK    │
│    -> P5/P7: subtle ct_eq/ct_select + ZeroizeOnDrop + panic=abort stack scrubbing   │
│    -> CI Binary Audit: cargo-checkct + BINSEC/Rel (LLVM & Cranelift) + dudect       │
└──────────────────────────────────────────┬──────────────────────────────────────────┘
                                           ▼
┌─────────────────────────────────────────────────────────────────────────────────────┐
│ 3. ZERO-TRUST SLSA L3/L4 REPRODUCIBLE BUILDS & 3-WAY DDC CI PIPELINE                │
│    --verify-repro: Debian vs. Alpine/Nix -> bit-exact BLAKE3 on {bin, GFTSPAN2,     │
│                    GFC1 v2, GFI1 v2} -> Sigstore/Cosign in-toto SLSA L4 Attestation │
│    3-Way DDC: Path A (Rust-0/LLVM) == Path B (Rust-0/Cranelift) == Path C (gift-vm) │
│               over BLAKE3(GFCBOR1(StepDecision, State')) -> E-DIFF-MISMATCH         │
└─────────────────────────────────────────────────────────────────────────────────────┘
```

### Cryptographic Hash Separation Contract (`HC-03` / `HC-09`)

Every digest in this specification strictly obeys Gift v1.0's two-hash partition and prefix-free domain-separation grammar (`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`):

| Hash Primitive | Exclusive Scope | Authoritative Formats & Artifacts |
| :--- | :--- | :--- |
| **SHA-256** | Wall 2 TCB (`gift-verifier`, closed `{syn, sha2}` dependency quarantine) and offline toolchain roots | `GFI1 v2` (208B header + `0x0005 SCHEMA_WIRE_MANIFEST`), `GFC1 v2` (80B header), `sysroot_sha256`, `std_gfi1_sha256`, `seam_freeze`, `ast_fn_sha256`, `vc_sha256`, `pred_ast_sha256` |
| **BLAKE3** | All non-Wall-2 supply-chain, build, runtime, and telemetry integrity | `gift.lock` v2 (`source_tree_blake3`, `effect_budget_blake3`, `sigstore_bundle_blake3`, `lock_digest_blake3`), `GFTSPAN2` (`gift_spans.bin`), `GSP2` (`PersistedCps<S>`), `GFTREC01` (`*.gftr`), `GFPLG1`, `GFENV1` (`SealedPii`), `GFAUDIT1`, `GFSHRED1`, `GFCAS2`, `GFCBOR1` + CRC32C, `GFTPC001`, DDC step/trace digests |

---

## 1. `gift.lock` v2 Cryptographic Pinning & Transitive Effect-Budget Firewall

### 1.1 Zero-RCE Package Ingestion & Archive Guard (`gift-pkg`)

Traditional package ecosystems (Cargo `build.rs` + proc-macros, npm `postinstall`, Python `setup.py`) grant arbitrary remote code execution (RCE) to transitive dependencies during dependency resolution or compilation. Gift v1.0 eliminates build-time RCE by construction:

1. **Zero Build-Time Code Execution (`E-SEC-PKG-EXEC-HOOK`):**
   - No `build.rs`, no procedural macros, no `preinstall`/`postinstall` hooks, and no compiler plugins exist in Gift packages.
   - Structural code synthesis (`derive(Eq, Ord, Hash, Codec, Display, Default, ObsSafe)`) and compile-time reflection (`std.reflect`) run exclusively inside the air-gapped, fuel-bounded, effect-empty (`with []`) `gift-vm` Role 4 (`P3.75`) evaluator.
2. **Archive Guard Payload Whitelist (`E-SEC-PKG-NON-GIFT-FILE`, `E-PKG-SYMLINK`):**
   - Before any package tarball is unpacked into `$GIFT_HOME/cache/`, `gift-pkg`'s streaming Archive Guard verifies every tar entry:
     - **Allowed files:** `gift.toml`, `gift.lock` (informational only for libraries), `src/**/*.gift`, `specs/**/*.gift`, `docs/**/*.md`, `LICENSE*`, `README*`, and precomputed `*.gfi1` (re-verified against parsed `src/**/*.gift`).
     - **Hard-banned files (`E-SEC-PKG-NON-GIFT-FILE`):** Any `.rs`, `.c`, `.cc`, `.cpp`, `.h`, `.hpp`, `.s`, `.asm`, `.sh`, `.bash`, `.py`, `.js`, `.so`, `.dylib`, `.dll`, `.a`, `.o`, `.exe`, `.wasm`, or ELF/Mach-O/PE magic bytes regardless of file extension.
     - **Filesystem hygiene (`E-PKG-SYMLINK`):** Symlinks, hardlinks, device nodes, FIFOs, setuid/setgid bits, absolute paths, `..` path traversal segments, non-UTF-8 paths, and duplicate case-insensitive paths are hard-rejected.
3. **Root-Only Native FFI Firewall (`E-SEC-TRANSITIVE-FFI`):**
   - Native L4/FFI bindings (`extern "c"` or `host_rust` adapters) are **strictly root-workspace-only**, declared explicitly in the root workspace's `trusted_native.lock` under `[workspace.policy] allow_ffi = true`.
   - Any third-party registry package—direct or transitive—declaring `extern "c"`, requesting `allow_extern = true`, or referencing native symbols fails closed immediately with `E-SEC-TRANSITIVE-FFI`.
4. **Offline Content-Addressed Sysroot:**
   - Regular `.gift` packages compile through `P0–P8` against the pinned offline sysroot (`$GIFT_HOME/sysroot/<sysroot_sha256>/vendor`) with `CARGO_NET_OFFLINE=true` and zero proc-macro crates in `gift-host-rt`.

---

### 1.2 Exact Canonical `gift.lock` v2 Schema

`gift.lock` v2 is a deterministic, human-auditable, machine-canonical TOML lockfile. Every build command (`gift check`, `gift test`, `gift build`, `gift run`) runs in **frozen lock verification mode** by default in CI (`--locked`), failing closed on any drift (`E-LOCK-DRIFT` or `E-LOCK-BUDGET-DRIFT`).

#### Canonical Formatting & Serialization Rules
- **Encoding & Line Endings:** UTF-8 without BOM, strictly LF (`\n`), trailing newline.
- **Zero Non-Determinism:** Zero wall-clock timestamps, zero machine paths, zero random UUIDs.
- **Deterministic Ordering:** `[[package]]` entries sorted lexicographically by `(name, version)` using ASCII byte order; `max_effects` and `dependencies` arrays sorted lexicographically; object keys emitted in exact schema field order.
- **Dependency Resolution Semantics:** Strict SemVer 2.0 + Minimal Version Selection (MVS) with PubGrub-style incompatibility explanations (`E-PKG-CONFLICT`). Default: strictly **1 version per package name** across the entire workspace. Optional root-explicit `[workspace.policy] allow_major_split = ["pkg"]` assigns disjoint `PkgId = (PkgName, Major)` and mangled namespaces (`pkg_<name>_v<major>`), preserving strict orphan-rule coherence (`E-COH-OVERLAP`).

#### Complete Canonical `gift.lock` v2 Schema

```toml
# AUTO-GENERATED BY gift lock (lock_version = 2). DO NOT EDIT MANUALLY.
# Capability upgrades require explicit human review via: gift lock --audit-caps

[metadata]
lock_version = 2
gift_spec_version = "1.0"
toolchain_channel = "1.85.0"
sysroot_sha256 = "sha256:4b8e9a1c7f2d03e6b91c4a8d2e7f5a0c3b6d9e1f2a4c7b8d0e3f6a9c1b2d4e5f"
std_gfi1_sha256 = "sha256:9f2c1a0e8b7d6c5a4e3f2d1c0b9a8e7d6c5b4a3f2e1d0c9b8a7f6e5d4c3b2a10"
workspace_policy_blake3 = "blake3:7a1b2c3d4e5f60718293a4b5c6d7e8f90123456789abcdef0123456789abcdef"
lock_digest_blake3 = "blake3:c0ffee1234567890abcdef1234567890abcdef1234567890abcdef1234567890"

[[package]]
id = "fast_json@1.2.3"
name = "fast_json"
version = "1.2.3"
zone = "B"
source_registry = "https://registry.gift-lang.org/v1"
source_tree_blake3 = "blake3:11223344556677889900aabbccddeeff11223344556677889900aabbccddeeff"
gfi1_v2_sha256 = "sha256:aabbccddeeff00112233445566778899aabbccddeeff00112233445566778899"
max_effects = []
allow_extern = false
allow_zone_a = false
effect_budget_blake3 = "blake3:fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210"
sigstore_bundle_blake3 = "blake3:0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20"
sigstore_signer_identity = "https://github.com/gift-community/fast_json/.github/workflows/release.yml@refs/tags/v1.2.3"
sigstore_oidc_issuer = "https://token.actions.githubusercontent.com"
rekor_log_index = 148293011
dependencies = [
  { id = "utf8_scan@0.4.1", delegated_max_effects = [] },
]

[[package]]
id = "http_client@2.0.1"
name = "http_client"
version = "2.0.1"
zone = "B"
source_registry = "https://registry.gift-lang.org/v1"
source_tree_blake3 = "blake3:99887766554433221100ffeeddccbbaa99887766554433221100ffeeddccbbaa"
gfi1_v2_sha256 = "sha256:5544332211009988776655443322110099887766554433221100998877665544"
max_effects = ["Clock", "Net"]
allow_extern = false
allow_zone_a = false
effect_budget_blake3 = "blake3:1234567890abcdef1234567890abcdef1234567890abcdef1234567890abcdef"
sigstore_bundle_blake3 = "blake3:201f1e1d1c1b1a191817161514131211100f0e0d0c0b0a090807060504030201"
sigstore_signer_identity = "https://github.com/gift-community/http_client/.github/workflows/release.yml@refs/tags/v2.0.1"
sigstore_oidc_issuer = "https://token.actions.githubusercontent.com"
rekor_log_index = 148294502
dependencies = [
  { id = "fast_json@1.2.3", delegated_max_effects = [] },
]
```

#### Exact Field Semantics & Cryptographic Digest Definitions

Every digest uses prefix-free injective framing $E(D, [f_1, \dots, f_k]) = D \parallel \text{le32}(k) \parallel \prod_{i=1}^k (\text{le64}(|f_i|) \parallel f_i)$ so no concatenation ambiguity is possible:

| Field | Primitive | Domain Tag / Specification | What It Pins & Protects Against |
| :--- | :--- | :--- | :--- |
| `source_tree_blake3` | **BLAKE3** | `GIFT:PKG:TREE:V2\0` over sorted POSIX relative paths `(path_utf8, mode_u32, file_bytes_blake3)` | Bit-exact source archive integrity; detects tampered `.gift` files, hidden files, or permission-bit mutations. |
| `gfi1_v2_sha256` | **SHA-256** | Exact SHA-256 over the canonical 208B-header `GFI1 v2` binary interface (including `0x0001..0x0005 SCHEMA_WIRE_MANIFEST`) | Binds exported API signatures, effect rows, `spec` contracts, `SchemaCompatHash`, and `uses_extern` flag directly into Wall 2's SHA-256 trust domain. |
| `effect_budget_blake3` | **BLAKE3** | `GIFT:PKG:BUDGET:V2\0` over `(id, zone, sorted(max_effects), allow_extern_u8, allow_zone_a_u8)` | Tamper-evident capability commitment; any silent diff between `gift.toml`, `GFI1 v2`, and `gift.lock` v2 triggers `E-LOCK-BUDGET-DRIFT`. |
| `sigstore_bundle_blake3` | **BLAKE3** | `GIFT:LOCK:ATTEST:V2\0` over canonical JSON Sigstore Bundle v0.3 (`mediaType`, Fulcio cert chain, Rekor SET + Merkle inclusion proof, in-toto DSSE envelope) | Cryptographically binds the package tarball to its keyless OIDC CI publisher identity and Rekor transparency log entry; prevents registry compromise or silent republishing. |
| `sysroot_sha256` | **SHA-256** | Exact SHA-256 over the offline sysroot tarball (`rust-toolchain` + `gift-core-axioms` + vendored runtime crates) | Prevents toolchain/stdlib substitution attacks. |
| `lock_digest_blake3` | **BLAKE3** | `GIFT:LOCK:ROOT:V2\0` over all metadata fields (excluding `lock_digest_blake3`) + all sorted `[[package]]` canonical records | Whole-lockfile integrity root verified before any Salsa query starts. |

---

### 1.3 Transitive Effect-Budget Firewall & `E-SEC-DEP-EFFECT-ESCALATION`

#### Workspace Policy Contract in `gift.toml`

Every dependency declared in `gift.toml` carries an explicit, deny-by-default capability budget:

```toml
[workspace.policy]
allow_ffi = false              # Only root workspace may set true (requires trusted_native.lock)
allow_major_split = []         # Strict single-version-per-package default
require_sigstore = true        # Mandatory Sigstore/Cosign verification for registry packages

[dependencies]
fast_json = { version = "1.2.3" }
# Implicit defaults when omitted:
#   zone = "B", max_effects = [], allow_extern = false, allow_zone_a = false

http_client = { version = "2.0.1", zone = "B", max_effects = ["Clock", "Net"] }
```

#### Formal Monotonic Transitive Attenuation Law

Let $G = (V, E)$ be the resolved package dependency DAG with root workspace package $r \in V$.
- For each edge $(U \to V) \in E$, $B_{\text{declared}}(U \to V) \subseteq \mathcal{E}_{\text{host}}$ is the `max_effects` set explicitly granted by $U$ to $V$ in $U$'s `gift.toml` (defaulting to $\emptyset$).
- Define the **effective delegated budget** recursively from root $r$:
  $$B_{\text{eff}}(r) = \mathcal{E}_{\text{workspace}}$$
  $$B_{\text{eff}}(U \to V) = B_{\text{eff}}(U) \cap B_{\text{declared}}(U \to V)$$
  $$B_{\text{root\_ceiling}}(V) = \bigcup_{(U \to V) \in E} B_{\text{eff}}(U \to V)$$
- **Monotonicity Theorem:** No package $V$ can ever grant a transitive dependency $W$ an effect $e \notin B_{\text{eff}}(V)$. Privilege escalation via transitive dependency smuggling is mathematically impossible.

#### Pre-Compilation Two-Level Static Enforcement Gate

Before compiling a single line of user code (executed at `P0.1` Lock Verification + `P3.0` Effect-Budget Pre-Flight):

1. **Gate 1 — Sigstore & `gift.lock` v2 Integrity Verification:**
   - Verify `lock_digest_blake3`, `sysroot_sha256`, `source_tree_blake3`, `gfi1_v2_sha256`, and offline Sigstore Bundle (`Fulcio` cert chain against embedded Sigstore TUF root + `Rekor` inclusion proof + `in-toto` subject digest matching `source_tree_blake3`).
2. **Gate 2 — Whole-Package Effect Ceiling (Dead-Code & Hidden-Path Exfiltration Ban):**
   - Extract the union of all host effects declared or transitively reachable anywhere inside $V$'s `GFI1 v2` interface table (`E_actual(V) ∪ E_trans(V)`), including private functions and unreachable branches:
     $$E_{\text{actual}}(V) \cup E_{\text{trans}}(V) \subseteq B_{\text{root\_ceiling}}(V)$$
   - Checking the whole-package ceiling—not merely live call-graph edges—blocks attackers from hiding exfiltration payloads inside unused helper functions or conditional feature paths waiting to be triggered later.
3. **Gate 3 — Per-Edge Call-Graph Reachable Closure:**
   - For every call edge from $U$ into $V$, verify:
     $$E_{\text{reach}}(U \to V) \subseteq B_{\text{eff}}(U \to V)$$
   - If $U$ is Zone A (`core_m0`), any call into a dependency with `allow_zone_a == false` or any host effect (`Net`, `Fs`, `Env`, `Clock`, `Rand`, `Db`, `Console`, `Process`) emits `E-SEC-ZONE-A-EFFECT-VIOLATION`.
4. **Gate 4 — `allow_extern` & FFI Escalation Check:**
   - If `V`'s `GFI1 v2` header sets `FLAG_USES_EXTERN = 1` (any `extern "c"` declaration) and `allow_extern == false`, hard-fail immediately with `E-SEC-DEP-EFFECT-ESCALATION` (and `E-SEC-TRANSITIVE-FFI` for non-root packages).
5. **Polymorphic Effect Rows (`fn map<T, U>(xs: Vec<T>, f: fn(T) -> U with [..e]) -> Vec<U> with [..e]`):**
   - Effect-polymorphic callbacks are **caller-delegated** and safe: a pure library (`max_effects = []`) may accept and invoke a caller's effectful closure `[..e]` because the library cannot *construct* or *forge* host effect capabilities—all host effect constructors and `handle` capabilities are sealed inside `std` (`PkgId(0)`) and `app_host` (L4).

#### Concrete Attack Scenario: Compromised `fast_json` Minor Update (`1.2.3 -> 1.2.4`)

Suppose an attacker compromises the `fast_json` maintainer account and publishes `fast_json@1.2.4`, slipping a credential-stealing call (`Env.get("AWS_SECRET_ACCESS_KEY")` + `Net.post(...)` or `extern "c" fn exfil()`) into `src/parser.gift`.

1. **Zero Build-Time RCE:** Because Gift has zero `build.rs` and zero proc-macros, `gift update` / `gift build` executes **0 instructions** of `fast_json@1.2.4`.
2. **Pre-Compile Hard-Fail (`E-SEC-DEP-EFFECT-ESCALATION`):** During `P0.1`/`P3.0` pre-flight, `gift` computes `GFI1 v2` for `fast_json@1.2.4` and detects `E_actual(fast_json) = {Env, Net}` (or `FLAG_USES_EXTERN = 1`), violating `B_root_ceiling(fast_json) = []` and `allow_extern = false`. Compilation halts **before** parsing or lowering any user application code and emits a structured `gift.diag.v1` error:

```json
{
  "schema": "gift.diag.v1",
  "code": "E-SEC-DEP-EFFECT-ESCALATION",
  "severity": "error",
  "pass": "P3.0",
  "message": "dependency `fast_json@1.2.4` requests unauthorized capabilities `[Env, Net]` outside its pinned effect budget `[]`",
  "primary_span": { "file": "gift.toml", "line": 12, "col": 1 },
  "notes": [
    "declared budget in gift.toml: max_effects = [], allow_extern = false",
    "actual capabilities in fast_json@1.2.4 GFI1 v2: max_effects = [Env, Net], uses_extern = false",
    "offending symbol: fast_json::parser::decode_object (src/parser.gift:412)",
    "routine builds cannot escalate dependency capabilities; audit the diff and run `gift lock --audit-caps` only if intentional"
  ],
  "fix_applicability": "Manual"
}
```

3. **Audited Upgrade Path (`gift lock --audit-caps`):**
   - `gift update` will **never** silently update `effect_budget_blake3` in `gift.lock` v2.
   - If a legitimate upgrade genuinely requires a new capability (e.g., adding `Clock`), the developer must explicitly run `gift lock --audit-caps`, which prints a colorized capability diff (`[] -> [Clock]`), lists every newly introduced effectful symbol, requires updating `gift.toml`, and regenerates `effect_budget_blake3` so reviewers see the exact capability delta in pull requests.
4. **Wall 2 Defense-in-Depth (`gift-verifier`):**
   - Independently of `gift-pkg` and `P3.0`, Wall 2 (`gift-verifier`, `{syn, sha2}` only) audits generated `core_m0::pkg_<name>::*` against `CoreM0CapTable` (`#![no_std]`, `#![forbid(unsafe_code)]`, banned `std::net`/`fs`/`env`/`process`/`ffi`/`extern`) and runs `cap_audit` over `data_m1`/`dist_m2` modules, rejecting any compiler bug or tampered codegen with `E-TCB-CAP-BREACH`.

---

## 2. `Secret<T>` & `SealedPii<T>` End-to-End Constant-Time & Zeroize Pipeline

### 2.1 Mode 3 Information-Flow Control (IFC) Lattice & Data Types

Gift v1.0 enforces **Termination-Insensitive Non-Interference (TINI)** statically at the type and IR level across two complementary confidentiality wrappers:

1. **`Secret<T>` (`std.crypto` / `gift-core-axioms`, `#![no_std]`, `#![forbid(unsafe_code)]`):**
   - Opaque move-only wrapper for in-memory cryptographic keys, MAC tags, API tokens, passwords, and nonces.
   - **Static Structural Bans:** `Secret<T>` statically forbids `Copy`, `Clone`, `Display`, `Codec`, `ObsSafe`, `Persist` (`E-SEC-001` — cannot cross `PersistedCps<S>` yield boundaries), `Eq`, `Ord`, `Hash`, and `std.reflect` (`E-IFC-SECRET-LEAK`). Its sole `Debug` implementation emits the compile-time constant string `"[REDACTED]"`.
   - **Controlled Declassification (`SecretSink`):** Raw bytes inside `Secret<T>` can **only** be unwrapped via the sealed L4 method `Secret::expose_to_sink<S: SecretSink>(&self, sink: &mut S)` (`E-SEC-003`), implemented exclusively by audited L4 adapters:
     - **HSM / KMS Sinks (`Pkcs11Sink`, `KmsSignSink`):** Key handles remain inside hardware; raw key material never enters host process RAM.
     - **Confidential Computing Attested Sinks:** AWS Nitro Enclaves (`vsock` + AWS KMS `kms:RecipientAttestation:ImageSha384` / `PCR0` key-release policy), Intel TDX (`TDREPORT`), and AMD SEV-SNP (launch measurement attestation) gating `ProdConfigHandler` boot secret injection.
2. **`SealedPii<T, Subject, Purpose>` (`std.bitemporal` / `std.audit`):**
   - Unsealed `Pii<T, Subject, Purpose>` carries the same Mode 3 taint as `Secret<T>` and cannot be persisted, serialized, or logged.
   - Sealing via `Pii.seal(subject:, purpose:, retention:)` encrypts the payload into `SealedPii<T, Subject, Purpose>` using **`GFENV1`** 3-layer envelope encryption (AEAD `AES-256-GCM-SIV` or `XChaCha20Poly1305` with BLAKE3 KDF domain `GIFT:PII:DEK:V1\0`) keyed per `(subject_id, retention_class)`.
   - Destroying `SubjectDEK` achieves **$O(1)$ GDPR crypto-shredding** and emits a `GFSHRED1` erasure certificate without mutating append-only `GFAUDIT1` BLAKE3 hash chains or `GFCAS2` Merkle roots.
   - Unsealing requires an explicit `UnsealPii` capability, records a mandatory entry in `AuditChain<E>`, and returns a short-lived `Secret<T>` bound to the current lexical scope (`!Persist`).

#### Recursive `contains_secret(τ)` Firewall Predicate

To prevent container-wrapping bypasses (e.g., `struct ApiCreds { token: Secret<Bytes<32>> }` or `Option<SealedPii<Str, UserId, Billing>>`), the compiler computes a recursive structural predicate at `P2`/`P3.0`:

$$\mathrm{contains\_secret}(\tau) \iff \begin{cases}
\text{true} & \text{if } \tau \in \{\texttt{Secret<\_>},\ \texttt{Pii<\_,\_,\_>},\ \texttt{SealedPii<\_,\_,\_>}\} \\
\bigvee_{i} \mathrm{contains\_secret}(\tau_i) & \text{if } \tau \text{ is a struct/enum/tuple/array/collection with field or element types } \tau_i \\
\text{false} & \text{otherwise}
\end{cases}$$

---

### 2.2 Exact Compile-Time IFC/TINI Enforcement (`P3.0` & `P3.75`)

The `P3.0` IFC pass annotates every `L1-CIR` SSA value with a security label $\ell \in \{\bot, \top\}$ ($\bot = \text{Public}$, $\top = \text{Secret}$) and tracks the program-counter label $pc \in \{\bot, \top\}$:

$$\frac{\Gamma; pc \vdash e_1 : \tau_1^{\ell_1} \quad \Gamma; pc \vdash e_2 : \tau_2^{\ell_2}}{\Gamma; pc \vdash e_1 \oplus_{\text{ct}} e_2 : \tau^{\ell_1 \sqcup \ell_2 \sqcup pc}} \quad (\text{T-CT-OP})$$

$$\frac{\Gamma; pc \vdash c : \texttt{Bool}^{\ell_c} \quad \ell_c = \bot \quad \Gamma; pc \vdash e_1 : \tau \quad \Gamma; pc \vdash e_2 : \tau}{\Gamma; pc \vdash \texttt{if } c \texttt{ \{ } e_1 \texttt{ \} else \{ } e_2 \texttt{ \}} : \tau} \quad (\text{T-IF-PUB})$$

If $\ell_c = \top$, rule `(T-IF-PUB)` fails statically. The complete Mode 3 compile-time enforcement matrix is:

| Diagnostic Code | Pass | Exact Static Trigger Rule | Required Constant-Time / Safe Remediation |
| :--- | :--- | :--- | :--- |
| **`E-SEC-SECRET-BRANCH`** | `P3.0` | Branching (`if`, `match`, `while`, `&&`, `||`, `?` short-circuit) on any condition derived from `Secret<T>` or `Pii<T, S, P>` ($\ell_c = \top$). Companion sub-checks: **`E-SEC-SECRET-INDEX`** (indexing arrays/slices/`BoundedMap` with $\top$-tainted index) and **`E-SEC-VAR-TIME-OP`** (integer `/`, `%`, or variable-time ops on $\top$-tainted operands). | Replace with `Secret.ct_eq(other)`, `Secret.ct_select(choice, a, b)`, `Secret.ct_swap(choice, var a, var b)`, or linear constant-time table scan. |
| **`E-IFC-SECRET-LEAK`** | `P3.0` / `P3.75` | Flowing any value with $\mathrm{contains\_secret}(\tau) = \text{true}$ into a public sink: `Display`, `Codec`, `ObsSafe` (`E-OBS-SECRET-LEAK`), `Console`, `OutboxRecord`, `Ui`, string interpolation `"{x}"`, or `P3.75` `std.reflect` field projection/serialization. Also enforces `E-SEC-001` (`!Persist` across `PersistedCps<S>` yields) and `E-SEC-004` (banning raw `std::env::*` reads outside L4 `ProdConfigHandler`). | Use explicit redaction (`derive(ObsSafe)` auto-emits `"[REDACTED]"`), `Pii.seal(...)` into `SealedPii`, or L4 `Secret::expose_to_sink<S: SecretSink>`. |
| **`E-IFC-SECRET-SIZE-LEAK`** | `P3.75` | Calling `std.reflect.size_of<T>()`, `align_of<T>()`, `layout_of<T>()`, or reading `f.size_bytes` on any type where $\mathrm{contains\_secret}(\tau) = \text{true}$ outside `std.crypto` (`REF-SECRET-2`). Also blocks compile-time fuel-count and `SafeBumpSlab` allocation-count side channels on secret-containing types. | Inspect `f.is_secret` solely to skip or emit `"[REDACTED]"` during `derive(ObsSafe)` / `derive(Debug)`; never branch on secret field sizes or layout at comptime. |

---

### 2.3 Guaranteed `zeroize` on Drop & Panic-Abort Stack Scrubbing

Compile-time non-interference is insufficient if plaintext keys linger in freed stack frames, heap buffers, or core dumps after use or after an unexpected abort. Gift v1.0 enforces a four-layer memory-scrubbing pipeline:

1. **Non-Elidable `ZeroizeOnDrop` Lowering (`P7` Rust-0):**
   - `Secret<T>` lowers in Rust-0 to a `#[repr(transparent)]` wrapper backed by `zeroize::Zeroize` + `zeroize::ZeroizeOnDrop` (with `gift-core-axioms` providing a `#![forbid(unsafe_code)]` byte-scrubbing fallback using `compiler_fence(Ordering::SeqCst)` + `core::hint::black_box` for `core_m0`).
   - Every overwrite is followed by an atomic compiler fence (`SeqCst`) and an opaque `black_box(&mut self.0)` barrier so LLVM/Cranelift Dead Store Elimination (DSE) cannot remove the wipe.
2. **Linear Move Semantics & `L1-MemIR` `ZeroizeSlot` Insertion (`P5`):**
   - Because `Secret<T>` is `!Copy` and `!Clone`, `P5` (`L1-MemIR`) tracks exact ownership of every secret local slot.
   - `P5` emits an explicit `MemOp::ZeroizeSlot(slot_id)` on **all** control-flow exits: normal scope exit, early `?` error return, loop `break`, and `StepDecision::Reject` transitions.
   - Whenever a `Secret<T>` is moved into a new stack frame or struct, the source slot is zeroized immediately after transfer (or allocated in-place via RVO / `SecretBox` / caller-provided `StepScratch` slot to avoid intermediate copies).
3. **Panic-Abort Stack Scrubbing (`-C panic=abort`):**
   - Production Gift binaries compile with `-C panic=abort` (zero unwinding tables, deterministic binary size, IP hardening per Doc 47). Because `panic=abort` skips Rust `Drop` unwinding, naive `Drop`-only zeroization would leave live secrets in RAM on a panic or `SIGABRT`/`SIGTERM`.
   - **Lock-Free `SecretFrameGuard` Chain:** Every function frame holding a `Secret<T>` in Zone B/C registers its secret slot pointer and byte length in a pre-allocated, thread-local, fixed-capacity LIFO ring (`TLS_SECRET_SLOTS`, configured via `[limits.security] max_live_secret_slots`, default `256`). Registration and deregistration are $O(1)$ pointer/len stores with zero heap allocation.
   - **`gift_panic_scrub_trampoline`:** Installed at process boot by `app_host` as the custom panic hook and synchronous fatal-signal handler (`SIGSEGV`/`SIGBUS`/`SIGILL`/`SIGABRT` via `sigaltstack`). Before calling `core::intrinsics::abort()`, the trampoline walks `TLS_SECRET_SLOTS` in reverse, performs volatile zeroization + `compiler_fence(SeqCst)` on every live secret buffer and the active `SecretScratch` arena, and only then terminates the process.
4. **OS Core-Dump & Swap Hardening (`app_host` Boot):**
   - On Linux, `app_host` invokes `prctl(PR_SET_DUMPABLE, 0)` at startup and marks dedicated secret arenas `MADV_DONTDUMP` + `MADV_WIPEONFORK` (and `mlock` when `RLIMIT_MEMLOCK` permits, logging a structured boot warning if unavailable).

---

### 2.4 Constant-Time `subtle` Lowering (`ct_eq` & `ct_select`)

Every constant-time surface operation on `Secret<T>` lowers deterministically through `L1-MemIR` into audited `subtle` primitives with explicit compiler anti-optimization barriers:

| Gift Surface / `std.crypto` API | `L1-MemIR` Opcode | Rust-0 Lowering (`subtle` Crate) | Machine-Level Invariant |
| :--- | :--- | :--- | :--- |
| `Secret.ct_eq(a, b) -> SecretChoice` | `MemOp::CtEq(a, b)` | `subtle::ConstantTimeEq::ct_eq(a.as_bytes(), b.as_bytes())` | Fixed-iteration XOR-OR accumulator; zero early exit on first differing byte. |
| `Secret.ct_select(c, a, b) -> Secret<T>` | `MemOp::CtSelect(c, a, b)` | `subtle::ConditionallySelectable::conditional_select(a, b, c)` | Bitwise mask / x86-64 `CMOV` / AArch64 `CSEL`; zero conditional branches (`Jcc`). |
| `Secret.ct_swap(c, var a, var b)` | `MemOp::CtCondSwap(c, a, b)` | `subtle::ConditionallySelectable::conditional_swap(a, b, c)` | In-place branchless XOR-mask swap; identical cache-line access pattern regardless of `c`. |
| `SecretChoice.into_bool_declassify()` | `MemOp::CtDeclassify(c)` | `bool::from(c)` (requires explicit L4 audit boundary) | Explicit declassification point recorded in `P3.0` IFC audit graph. |

**Anti-Optimization Barrier Rule:** All `P7`-emitted constant-time wrappers carry `#[inline(never)]` at the `std.crypto` kernel boundary and pass `subtle::Choice` masks through `core::hint::black_box` (equivalent to `subtle`'s inline `black_box` barrier). This prevents LLVM `SimplifyCFG`, `InstCombine`, and Cranelift branch-folding passes from converting branchless mask arithmetic back into secret-dependent conditional jumps.

---

### 2.5 Automated Constant-Time Binary Verification CI Pipeline

Source-level and IR-level IFC (`P3.0`) cannot detect backend mis-optimizations where LLVM or Cranelift introduces a secret-dependent branch or eliminates a `zeroize` store. Gift v1.0 closes this gap with a **three-stage binary verification gate**:

1. **Stage 1 — Static Binary Relational Verification (`cargo-checkct` + `BINSEC/Rel`, Every PR & Release):**
   - Runs on the **compiled release ELF binaries** (`x86_64-unknown-linux-musl`) produced by **both** Path A (LLVM `-C opt-level=3`) and Path B (Cranelift).
   - `cargo-checkct` extracts the `#[ct_verify]` / `std.crypto` entrypoints and feeds the stripped/relocatable ELF + secret-input taint annotations to **`BINSEC/Rel`** (relational symbolic execution over x86-64/AArch64 machine code).
   - **Three Hard Assertions (any violation fails CI with `E-CI-CT-VIOLATION`):**
     1. *Control-Flow Non-Interference:* Zero secret-tainted branch targets (`Jcc`, indirect `JMP`/`CALL`).
     2. *Memory-Access Non-Interference:* Zero secret-tainted memory load/store addresses (eliminates cache-timing attacks).
     3. *Non-Elided Zeroization:* Symbolic post-condition confirms that every byte of secret stack/buffer regions equals `0x00` on function return (proves LLVM/Cranelift DSE did not strip `zeroize`).
2. **Stage 2 — Statistical Timing Leakage Gate (`dudect-bencher`, Nightly Bare-Metal CI):**
   - Executes on dedicated bare-metal CI runners with pinned CPU cores (`isolcpus`), disabled Turbo Boost / frequency scaling (`scaling_governor=performance`), and disabled SMT/Hyper-Threading.
   - Runs `dudect-bencher` Welch's *t*-test comparing fixed vs. random secret inputs across $\ge 10^6$ measurements per `std.crypto` primitive (`ct_eq`, `ct_select`, `GFENV1` AEAD seal/unseal, HMAC, Ed25519/X25519).
   - **Hard Failure Threshold:** $|t| > 4.5$ fails the nightly gate immediately and blocks promotion to release candidate.
3. **Stage 3 — Disassembly Instruction-Class Regression Check (Every PR):**
   - Automated `capstone` / `objdump` scanner over `std.crypto::*` symbols asserts zero variable-time `DIV`/`IDIV` instructions on x86-64 and zero `UDIV`/`SDIV` instructions on AArch64 inside constant-time functions.

---

## 3. SLSA L3/L4 Reproducible Builds & 3-Way DDC CI Pipeline

### 3.1 SLSA Build L3/L4 Hermetic Provenance Architecture

Gift v1.0 targets **SLSA Build Level 3** on every merge and **SLSA Build Level 4** (two-party independent reproducibility attestation) on every release:

1. **4-Artifact Cryptographic Pinning Matrix:**
   - `gift.lock` v2 (`source_tree_blake3`, `gfi1_v2_sha256`, `effect_budget_blake3`, `sigstore_bundle_blake3`).
   - `Cargo.lock` (`--locked` for the `gift` toolchain and L4 `app_host` workspace; drift fails with `E-BUILD-001`).
   - `std.gift_iface` (`GFI1 v2` SHA-256 embedded in the `gift` binary and verified by `gift doctor`).
   - Offline `sysroot` tarball (`rust-toolchain.toml` + `sysroot_sha256`).
2. **Toolchain Dependency Hygiene (Wheel-First):**
   - **`cargo-deny`:** Enforces zero unpatched RustSec advisories, strict SPDX license allowlist, banned duplicate/unsafe crates, and `unknown-registry = "deny"` / `unknown-git = "deny"`.
   - **`cargo-vet`:** Requires `safe-to-deploy` cryptographic audits for every crate touching `core_m0`, Wall 2 `gift-verifier` (`{syn, sha2}` only), and `gift-runtime`; requires `safe-to-run` for CI and dev tooling.
3. **Ephemeral Runners & Keyless Sigstore/Cosign Provenance:**
   - Builds execute on single-use, network-isolated ephemeral CI runners (network disabled after dependency cache prefetch verified against `gift.lock` v2).
   - The trusted CI control plane emits an **`in-toto` Statement v1** (`https://in-toto.io/Statement/v1`) wrapping **SLSA Provenance v1.0** (`https://slsa.dev/provenance/v1`), recording exact source commit SHA, `gift.lock` v2 `lock_digest_blake3`, builder image digest, and output artifact digests.
   - Signed keyless via **Sigstore/Cosign**: CI OIDC JWT $\to$ **Fulcio** short-lived X.509 certificate $\to$ **Rekor** append-only transparency log inclusion proof, bundled as a self-contained offline-verifiable Sigstore Bundle v0.3.

---

### 3.2 Exact `--verify-repro` Cross-OS Build Environment Normalization

To guarantee bit-exact reproducibility across distinct host operating systems, directory paths, user IDs, and build timestamps, `gift build --release` and `gift build --verify-repro` enforce the following **Canonical Build Normalization Contract**:

#### Mandatory Environment & Compiler Flags

| Normalization Dimension | Exact Locked Setting | Eliminated Nondeterminism Source |
| :--- | :--- | :--- |
| **Timestamps** | `SOURCE_DATE_EPOCH=0`, `TZ=UTC`, `LC_ALL=C`, `LANG=C` | Archive mtimes, ELF header timestamps, locale-dependent sorting. |
| **Path Remapping** | `RUSTFLAGS="--remap-path-prefix=<ws>=/gift_src --remap-path-prefix=<cargo>=/cargo --remap-path-prefix=<sysroot>=/rustc"` | Absolute workspace, `$HOME`, and sysroot paths embedded in panic strings, debug/span tables, and metadata. |
| **Codegen Determinism** | `CARGO_INCREMENTAL=0`, `CARGO_NET_OFFLINE=true`, `-C codegen-units=1`, `-C panic=abort`, `-C symbol-mangling-version=v0`, `-C metadata=gift-v1` | Parallel CGU scheduling jitter, incremental cache artifacts, unstable symbol hashes, unwind table differences. |
| **IP & Symbol Hardening** | `-C strip=symbols`, `-C debuginfo=0`, `-C link-arg=--build-id=none`, `-C link-arg=--hash-style=gnu` | Random GNU build-IDs, host linker metadata, unstripped internal symbol names (offline `GFTSPAN2` carries span maps separately). |
| **Toolchain & Target** | Pinned `rust-toolchain.toml` (`channel = "1.85.0"`, `profile = "minimal"`), target `x86_64-unknown-linux-musl`, pinned `lld` (`-C linker-flavor=gnu-lld`) | Host `glibc` version drift, floating toolchain updates, host GNU `ld` variance. |
| **Compiler Internal Data Structures** | Workspace-wide `clippy::disallowed_types` banning `HashMap`/`HashSet` in compiler, codegen, and verifier crates; strict `BTreeMap`/`BTreeSet` & `GlobalDefId` iteration; LF-only output; zero PIDs/UUIDs | Random SipHash iteration order in emitted Rust-0, `GFC1 v2`, `GFI1 v2`, and `GFTSPAN2`. |

#### Cross-OS Dual-Builder Protocol (`gift build --verify-repro`)

1. **Two Independent Hermetic Builders:**
   - **Builder 1 (Debian):** Pinned `debian:bookworm-slim@sha256:...` container, mounted at `/build_a/workspace`, running as UID `1000`, pre-normalization `TZ=America/Los_Angeles`.
   - **Builder 2 (Alpine / Nix):** Pinned `alpine:3.21@sha256:...` (or pure Nix flake derivation), mounted at `/var/tmp/repro_b/ws`, running as UID `2001`, pre-normalization `TZ=Asia/Singapore`.
   - Both target `x86_64-unknown-linux-musl` using the exact same pinned offline sysroot (`sysroot_sha256`) and `gift.lock` v2.
2. **4-Artifact Bit-Exact Digest Gate:**
   - Each builder computes `BLAKE3` over the 4 canonical output artifacts and constructs the normalized manifest digest:
     $$H_{\text{repro}} = \text{BLAKE3}(\texttt{"GIFT:REPRO:MANIFEST:V1\textbackslash0"} \parallel H_{\text{bin}} \parallel H_{\text{gftspan2}} \parallel H_{\text{gfc1}} \parallel H_{\text{gfi1}})$$
     covering `{app_binary, gift_spans.bin (GFTSPAN2), *.gfc1 (GFC1 v2), *.gfi1 (GFI1 v2)}`.
   - **Pass:** $H_{\text{repro}}(\text{Builder 1}) == H_{\text{repro}}(\text{Builder 2})$ $\implies$ both builders emit independent Sigstore/Cosign attestations over the identical subject digest, producing a **Two-Party SLSA L4 Reproducibility Attestation**.
   - **Fail (`E-REPRO-DRIFT`):** CI halts release promotion and automatically runs `diffoscope` on the diverging artifact pair, attaching the structural diff to the CI failure report.

---

### 3.3 Automated 3-Way DDC (`Path A` vs `Path B` vs `Path C`) Differential Hash Verification Gate

To mitigate Ken Thompson's *Trusting Trust* attack and silent compiler/backend miscompilation (Fundamental Law #4), Gift v1.0 enforces an automated **3-Way Diverse Double-Compiling (DDC) Differential Verification Gate** (`gift test --diff-backends`):

#### The 3 Independent Execution Paths

| Path | Compilation / Execution Pipeline | Toolchain & Backend TCB | What Miscompilation / Attack Class It Breaks |
| :--- | :--- | :--- | :--- |
| **Path A (Prod LLVM)** | `.gift` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `Rust-0` $\to$ `rustc` + **LLVM** (`-C opt-level=3 -C codegen-units=1 -C panic=abort`) | Production `rustc` + LLVM optimizer/backend | Baseline production artifact. |
| **Path B (Alt Cranelift)** | `.gift` $\to$ `L1-CIR` $\to$ `L1-MemIR` $\to$ `Rust-0` $\to$ `rustc` + **`rustc_codegen_cranelift`** (`-Z codegen-backend=cranelift -C opt-level=2`; optional 4th Linux x86_64 nightly `rustc_codegen_gcc`) | Shared `rustc` MIR, **completely independent** Cranelift machine-code backend | Catches LLVM miscompilations, UB-triggered optimizer bugs, and LLVM-targeted compiler backdoors. |
| **Path C (Zero-`rustc` Oracle)** | `.gift` $\to$ `L1-CIR` $\to$ `M0-ANF` $\to$ **`gift-vm` (`GFVM1` 16B register bytecode)** | `gift-vm` compiled with a **separately pinned bootstrap toolchain** (`bootstrap-rustc` distinct from prod `rustc`); executes directly before Rust-0 emission | **Completely breaks the shared `rustc` front-end, MIR, Rust-0 emitter, and LLVM/Cranelift TCB** for all Zone A `core_m0` logic. |

#### Forward-Simulation Equivalence Oracle & Differential Hash

For every Zone A `core_m0` entrypoint (`step`, `step_slice`, `step_in_place` over the uniform 5-arg ABI), every `spec simulate` (DST) scenario, and every differential fuzz seed:

1. Execute identical `(State_0, Event_k, StepCtx_k)` inputs across Path A, Path B, and Path C.
2. Serialize the resulting `(StepDecision, State')` into canonical RFC 8949 §4.2 CDE (`GFCBOR1`) and compute the step digest:
   $$H_{\text{step}}(P, k) = \text{BLAKE3}(\texttt{"GIFT:DDC:STEP:V1\textbackslash0"} \parallel \text{le64}(k) \parallel \text{GFCBOR1}(\text{StepDecision}_k, \text{State}_k'))$$
3. Across multi-step `PersistedCps<S>` workflows, also compare canonical `GSP2` yield-checkpoint digests and `gift-vm` trace digests (`BLAKE3("GIFT:VM:TRACE:V1\0")`).
4. **Strict 3-Way Equality Gate:**
   $$\forall k:\quad H_{\text{step}}(\text{Path A}, k) == H_{\text{step}}(\text{Path B}, k) == H_{\text{step}}(\text{Path C}, k)$$
5. **Divergence Triage (`E-DIFF-MISMATCH`):**
   - Any single-bit divergence halts CI immediately with **`E-DIFF-MISMATCH`**.
   - The harness automatically invokes `ddmin_dst` delta-debugging to shrink the failing event trace to a minimal counterexample, dumps a replayable `GFTREC01` (`*.gftr`) flight-recorder bundle, and classifies which path is the outlier (e.g., `Path A != Path B == Path C` pinpoints an LLVM optimizer bug; `Path A == Path B != Path C` pinpoints either a `rustc` front-end/Rust-0 lowering bug or a `gift-vm` semantics bug).

#### Wall 2 `gift-verifier` Self-DDC Gate

Because Wall 2 (`gift-verifier`, closed `{syn, sha2}` dependency quarantine, `#![forbid(unsafe_code)]`) is the ultimate proof-checking trust anchor, CI compiles `gift-verifier` itself through **both Path A (LLVM) and Path B (Cranelift)** and asserts 100% identical `ACCEPT` / `REJECT(err_code)` verdicts across:
1. Every `GFC1 v2` proof bundle generated by the workspace.
2. The complete adversarial `redteam` proof-forgery suite (malformed opcodes, forged `Farkas`/`PolyCone` certificates, `DevHole` injection under `--strict`, hash collisions, stack-bound overflows).
3. Continuous `bolero` zero-panic fuzzing corpus.

---

### 3.4 Zero-Trust CI/CD Pipeline DAG & Gate Matrix

| CI Stage | Trigger | Mandatory Gates & Commands | Hard-Fail Diagnostics | Emitted Signed Artifacts |
| :--- | :--- | :--- | :--- | :--- |
| **Stage 1: Fast PR Gate** | Every PR | 1. `gift lock --check` (Archive Guard + Sigstore + `gift.lock` v2 + Effect-Budget Firewall)<br>2. `gift check --strict` (`P0–P8` + Mode 3 IFC/TINI + Wall 2)<br>3. `cargo-deny check` + `cargo-vet`<br>4. `gift test --diff-backends --seeds=100` (3-way DDC smoke) | `E-SEC-DEP-EFFECT-ESCALATION`, `E-LOCK-DRIFT`, `E-SEC-SECRET-BRANCH`, `E-IFC-SECRET-LEAK`, `E-IFC-SECRET-SIZE-LEAK`, `E-DIFF-MISMATCH` | `GFI1 v2`, `GFC1 v2`, PR verification summary |
| **Stage 2: Merge & Binary CT Gate** | Merge to `main` | 1. Full `gift test --diff-backends --seeds=10000` (Path A == Path B == Path C)<br>2. Wall 2 `gift-verifier` LLVM vs. Cranelift DDC + `redteam` + `bolero`<br>3. `cargo-checkct` + `BINSEC/Rel` on **both** LLVM & Cranelift release ELFs + `DIV`/`IDIV` disassembly scan | `E-DIFF-MISMATCH`, `E-TCB-CAP-BREACH`, `E-CI-CT-VIOLATION` | SLSA L3 `in-toto` provenance + Sigstore Bundle |
| **Stage 3: Nightly Bare-Metal Gate** | Nightly (`02:00 UTC`) | 1. `dudect-bencher` Welch's *t*-test ($\ge 10^6$ samples, isolated CPU core, $|t| \le 4.5$)<br>2. Extended 3-way DDC differential fuzzing (`10^6` steps) + `ddmin_dst` | `E-CI-CT-VIOLATION`, `E-DIFF-MISMATCH` | Nightly CT statistical report + fuzz corpus |
| **Stage 4: Release SLSA L4 Gate** | Git Tag (`v*`) | 1. `gift build --verify-repro` across independent Debian & Alpine/Nix builders (`x86_64-unknown-linux-musl`)<br>2. Bit-exact `BLAKE3("GIFT:REPRO:MANIFEST:V1\0")` equality on `{app_binary, GFTSPAN2, GFC1 v2, GFI1 v2}`<br>3. Keyless Sigstore/Cosign OIDC $\to$ Fulcio $\to$ Rekor two-party signing | `E-REPRO-DRIFT`, `E-BUILD-001` | Release binary, `GFTSPAN2`, `GFC1 v2`, `GFI1 v2`, **Two-Party SLSA L4 Attestation Bundle** |

---

### 3.5 Honest Residual TCB & Threat Model Ledger (Law L11)

In accordance with Fundamental Law #4 and Constitutional Law L11, Gift v1.0 explicitly documents what remains inside the residual Trusted Computing Base after all mitigations above:

| Residual TCB Component | Residual Threat | Concrete Operational Mitigation |
| :--- | :--- | :--- |
| **CPU Silicon, Microcode & TEE Vendor Roots** | Hardware errata, speculative execution (Spectre/MDS/Zenbleed), or compromised Intel/AMD/AWS attestation root keys | Offload long-lived root signing keys to FIPS 140-3 Level 3 HSM/KMS (`Pkcs11Sink`/`KmsSignSink`) so raw keys never enter host CPU RAM; deploy `Secret<T>` workloads on dedicated single-tenant or attested Nitro/TDX/SEV-SNP instances. |
| **Shared `rustc` Front-End for Zone B/C** | Path C (`gift-vm`) covers 100% of Zone A `core_m0`, but Zone B/C async/FFI glue (`app_host`) still shares the `rustc` front-end between Path A (LLVM) and Path B (Cranelift) | Keep Zone B/C thin (strict 3-Zone architecture); enforce `cargo-vet` + `cargo-deny` + pinned offline `sysroot_sha256` + SLSA L4 cross-OS reproducible builds. |
| **Compiler-Spilled Temporary Registers** | Machine registers spilled to stack slots outside `TLS_SECRET_SLOTS` during an asynchronous `SIGKILL` | `BINSEC/Rel` verifies zeroization of stack frames on normal return; `gift_panic_scrub_trampoline` scrubs live secret buffers on panic/abort; `MADV_DONTDUMP` + `PR_SET_DUMPABLE(0)` blocks core-dump extraction; HSM sinks eliminate in-RAM root keys. |
| **Human-Approved Capability Escalation** | A malicious maintainer convinces a reviewer to approve `gift lock --audit-caps` | Mandatory explicit PR diff on `gift.toml` + `gift.lock` v2 `effect_budget_blake3` + Sigstore signer identity verification + Wall 2 `CoreM0CapTable` isolation preventing Zone A contamination. |

---

## 4. Consolidated Diagnostic, Hash-Domain & Constitutional Sign-Off Appendix

### 4.1 Diagnostic Code Cross-Reference (`gift.diag.v1`)

| Code ID | Pass / Stage | Severity | Trigger Summary |
| :--- | :--- | :--- | :--- |
| `E-SEC-PKG-EXEC-HOOK` | `P0.1` (`gift-pkg`) | Error | Registry package contains `build.rs`, proc-macro, or install/prebuild hook |
| `E-SEC-PKG-NON-GIFT-FILE` | `P0.1` (`gift-pkg`) | Error | Registry package contains non-`.gift` executable payload (`.rs`/`.c`/`.sh`/`.so`/`.wasm`) |
| `E-PKG-SYMLINK` | `P0.1` (`gift-pkg`) | Error | Registry archive contains symlink, hardlink, or path-traversal entry |
| `E-SEC-TRANSITIVE-FFI` | `P0.1` / `P3.0` | Error | Non-root dependency declares `extern "c"` or attempts to pull native FFI bindings |
| `E-LOCK-DRIFT` / `E-LOCK-BUDGET-DRIFT` | `P0.1` | Error | Source tree, `GFI1 v2`, Sigstore bundle, or `effect_budget_blake3` mismatches `gift.lock` v2 |
| `E-SEC-DEP-EFFECT-ESCALATION` | `P3.0` | Error | Dependency requests effect (`Net`, `Fs`, `Env`, etc.) or `extern "c"` outside pinned `gift.toml`/`gift.lock` v2 budget |
| `E-SEC-ZONE-A-EFFECT-VIOLATION` | `P3.0` | Error | Zone A (`core_m0`) calls dependency without `allow_zone_a = true` or invokes banned host effect |
| `E-SEC-SECRET-BRANCH` | `P3.0` | Error | Branch (`if`/`match`/`while`/`&&`/`||`/`?`) on `Secret<T>`-tainted condition (companions: `E-SEC-SECRET-INDEX`, `E-SEC-VAR-TIME-OP`) |
| `E-IFC-SECRET-LEAK` | `P3.0` / `P3.75` | Error | `Secret<T>` or `SealedPii<T, S, P>` flows into public sink (`Display`/`Codec`/`ObsSafe`/`std.reflect`) |
| `E-IFC-SECRET-SIZE-LEAK` | `P3.75` | Error | `size_of`/`align_of`/`layout_of`/`f.size_bytes` queried on any `contains_secret` type outside `std.crypto` |
| `E-SEC-001` / `E-SEC-003` / `E-SEC-004` | `P3.0` / `P8` | Error | `Secret<T>` crossing `PersistedCps<S>` (`!Persist`) / direct unwrap outside `SecretSink` / raw `std::env::*` in Zones A–C |
| `E-TCB-CAP-BREACH` | `P8` (Wall 2) | Error | Independent Wall 2 `CoreM0CapTable` / `cap_audit` detects unauthorized capability in emitted Rust-0 |
| `E-DIFF-MISMATCH` | CI DDC Gate | Error | 3-way DDC (`Path A` vs `Path B` vs `Path C`) digest mismatch on `GFCBOR1(StepDecision, State')` or `GSP2` |
| `E-CI-CT-VIOLATION` | CI CT Gate | Error | `cargo-checkct` + `BINSEC/Rel` detects secret-dependent branch/memory access/elided zeroize, or `dudect-bencher` $|t| > 4.5$ |
| `E-REPRO-DRIFT` / `E-BUILD-001` | CI Repro Gate | Error | Cross-OS `--verify-repro` BLAKE3 manifest mismatch across Debian vs. Alpine/Nix builders, or `Cargo.lock` drift |

### 4.2 Domain-Separation Tag Registry (`GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`)

| Domain Tag | Hash | Usage |
| :--- | :--- | :--- |
| `GIFT:PKG:TREE:V2\0` | BLAKE3 | Canonical sorted POSIX Merkle tree of package source archive (`source_tree_blake3`) |
| `GIFT:PKG:BUDGET:V2\0` | BLAKE3 | Canonical package zone + `max_effects` + `allow_extern` + `allow_zone_a` commitment (`effect_budget_blake3`) |
| `GIFT:LOCK:ATTEST:V2\0` | BLAKE3 | Canonical Sigstore Bundle v0.3 digest (`sigstore_bundle_blake3`) |
| `GIFT:LOCK:ROOT:V2\0` | BLAKE3 | Whole-lockfile root digest (`lock_digest_blake3`) |
| `GIFT:PII:DEK:V1\0` | BLAKE3 | Per-`(subject_id, retention_class)` `GFENV1` envelope KDF for `SealedPii<T, Subject, Purpose>` |
| `GIFT:DDC:STEP:V1\0` | BLAKE3 | 3-way DDC step equivalence digest over `GFCBOR1(StepDecision, State')` |
| `GIFT:VM:TRACE:V1\0` | BLAKE3 | Path C `gift-vm` execution trace digest |
| `GIFT:REPRO:MANIFEST:V1\0` | BLAKE3 | Cross-OS `--verify-repro` 4-artifact manifest digest (`{app_binary, GFTSPAN2, GFC1 v2, GFI1 v2}`) |

### 4.3 25-Point Supreme Audit Constitution Sign-Off

- **Zero New Keywords / Zero `@` (Laws L04–L06):** `0` global keywords added; `0` `@` attributes used.
- **Zero Arbitrary Limits (Law L09):** Zero Wall 2 LOC caps; `TLS_SECRET_SLOTS` default (`256`) lives in Class 2 `gift.toml [limits.security]`.
- **Wall 2 TCB Hygiene (Law L12):** `+0` crates (`{syn, sha2}` only); SHA-256 strictly preserved for `GFI1 v2`, `GFC1 v2`, and `sysroot_sha256`.
- **Wheel-First Anti-NIH (Law L10):** Reuses Sigstore/Cosign, `in-toto`, `cargo-deny`, `cargo-vet`, `zeroize`, `subtle`, `cargo-checkct`, `BINSEC/Rel`, `dudect-bencher`, `rustc_codegen_cranelift`, and `diffoscope`.
- **Honest Fundamental Law #4 Accounting (Law L11):** Explicit residual TCB ledger in §3.5.
- **Pure Design Only (Law L02):** Zero Rust implementation files created or modified.
