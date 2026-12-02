> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md)

# Domain D03: Cryptography, Security, LangSec, Post-Quantum & Privacy Compliance

> **Normative Domain Architecture Specification.** The design baseline is Gift `v0.2.0` (`Clean Spec v1.0`). It uses the frozen **21-keyword** LL(1) surface grammar (`crates/gift-syntax`), the **Gift Workspace Dual-Wall** topology (`ARCHITECTURE.md`, `TRUST_BOUNDARY.md`), the isolated **Wall 2 TCB** micro-kernels (`tcb/gift-mk-crypto-ct`, `tcb/gift-mk-mpk-x86`, `tcb/gift-mk-memir`, `tcb/gift-mk-src-za`, `tcb/gift-verdict-mux`), the runtime (`crates/gift-runtime`), and operations core (`crates/gift-ops-core`). This specification introduces **zero new global keywords** and **zero new Wall 2 crates or external dependencies**.

## 1. Domain Scope & MECE Sub-Domain Decomposition

Domain D03 governs every security-critical boundary in a Gift system: preventing secret leakage through timing or memory persistence, surviving quantum-capable adversaries via NIST-standardized post-quantum cryptography, eliminating parser-differential exploits through Language-Theoretic Security (LangSec), enforcing capability-based identity and hardware-backed key lifecycles, guaranteeing reproducible tamper-evident software supply chains, isolating zero-knowledge proof witnesses, and enforcing non-resurrecting cryptographic erasure under privacy regulations.

These responsibilities partition into seven **mutually exclusive, collectively exhaustive (MECE)** sub-domains:

| Sub-Domain | Core Problem Solved | Primary Gift Boundary | Authoritative Standards & Wheels |
| :--- | :--- | :--- | :--- |
| **D03.1 Constant-Time Cryptographic Primitives** | Eliminates secret-dependent control flow, memory-index leakage, variable-latency instructions, and dead-store-eliminated secret residue. | Zone A (`std.crypto`, `std.secret`) + Wall 2 (`gift-mk-crypto-ct`) + Zone B (`SecretArena`) | `.text.gift_ct` (`G-CT-1..4`), `subtle`, `BINSEC/Rel` (`cargo-checkct`), `dudect-bencher` |
| **D03.2 Post-Quantum Cryptography & Crypto-Agility** | Protects confidentiality and authenticity against harvest-now-decrypt-later and cryptanalytically relevant quantum computers with fail-closed algorithm transitions. | Zone A policy/combiner (`GFTAGL01`) + Zone C audited crypto ports | NIST FIPS 203 (ML-KEM), NIST FIPS 204 (ML-DSA), hybrid TLS 1.3 (`X25519MLKEM768`), `aws-lc-rs`, `rustls` |
| **D03.3 LangSec Verified Protocol Parsers** | Eliminates shotgun parsing, parser differentials, infinite decompression loops, and ambiguous wire encodings before business logic executes. | Zone A total recognizers (`std.cbor`, bounded cursors) + Zone C `Untrusted<T>` ingress | RFC 9112 (HTTP/1.1), RFC 8446 (TLS 1.3), RFC 1035 (DNS), ITU-T X.690 (ASN.1 DER), RFC 5280 (X.509), RFC 7519 (JWT), RFC 9052 (COSE), RFC 8949 CDE (`GFCBOR1`) |
| **D03.4 IAM, KMS & HSM Key Lifecycle** | Eliminates ambient authority, cross-tenant IDOR/BOLA, raw key exposure in process RAM, and nonce reuse across key rotations. | Zone A RBAC/ABAC + Zone B (`std.auth`, `OsIoHost`) + Zone C `SecretSink` / ReBAC ports | PKCS#11 HSM, Cloud KMS, AWS Nitro Enclaves / Intel TDX / AMD SEV-SNP, SPIFFE/mTLS, OIDC/WebAuthn (`jsonwebtoken`, `openidconnect`, `webauthn-rs`) |
| **D03.5 Software Supply-Chain Security** | Defeats malicious build scripts, dependency confusion, lockfile tampering, and subverted compiler toolchains (*Trusting Trust*). | Wall 1 build/ops (`giftc pkg`, `gift-ops`) + Wall 2 independent verifier (`gift-verifier`) | SLSA Provenance v1.0, `DSSEv1`, CycloneDX 1.5, SPDX 2.3, `GFCAS2-Pkg`, `cargo-deny`, `cargo-vet`, 6-way DDC (`verify_six_way_ddc`) |
| **D03.6 Zero-Knowledge Witness Interfaces** | Connects untrusted Zone C ZK provers to verified Zone A public-input commitments without leaking private witnesses or accepting under-constrained proofs. | Zone A field-range & commitment kernels + Zone B `SecretArena` handoff + Zone C prover port | Groth16 / PLONK / Halo2 / STARK host adapters behind `Untrusted<ZkProof>` verification gates |
| **D03.7 Privacy Compliance & Crypto-Shredding PITR** | Enforces GDPR Article 17 ("Right to Erasure") across immutable backups and point-in-time recovery without breaking financial or audit conservation chains. | Zone A tombstone state machine + Zone B recovery lock + `gift-ops pitr` | Per-subject DEK isolation, 4-stage fail-closed recovery lock, `verify_pitr_shred_tombstones` |

### 1.1 D03.1 Constant-Time Cryptographic Primitives

1. **`Secret<T>` Non-Interference**: Secret values are quarantined from observable channels. They cannot be serialized to persistent storage (`!Persist`), formatted into logs or traces (`!Observe`), exported across the `GFABI1` boundary (`E-ABI-SECRET-EXPORT`), or copied into Wasm linear memory.
2. **`G_CT` Downward Closure (`G-CT-1..4`)**: Any function operating on secret values executes in the isolated `.text.gift_ct` section and is audited by `gift-mk-crypto-ct` (`MK_ID = 12`):
   - **G-CT-1 (Section Isolation & ABI Binding)**: Every audited function must reside in `.text.gift_ct` (`NotInGiftCtSection`), with unique function IDs anchored cryptographically to Gate 0's `ct_abi_taint_sha256` commitment.
   - **G-CT-2 (Control-Flow & Memory-Access Non-Interference)**: Tracks a 64-register taint bitmask (`MAX_REGS = 64`) plus a conservative sticky `mem_tainted` lattice bit (once any secret register spills via `MemStore`, all subsequent `MemLoad` results inherit secret taint to prevent stack-alias taint laundering). Secret-tainted registers are rejected in `Branch` conditions (`SecretTaintedBranch`), `MemLoad`/`MemStore` base or index registers (`SecretTaintedMemAddr`), and variable-latency instructions `Div`/`Rem`/`Fdiv` (`SecretVarLatencyOp`).
   - **G-CT-3 (Strict Pre-Pop Epilogue Zeroization)**: Enforces a deterministic 7-transition `EpiloguePhase` state machine before returning from `.text.gift_ct`: `Active` -> `ZeroSimdAndFlags` -> `ZeroCallerSaved` -> `ZeroLocalSlots` -> `RestoreCalleeSaved` -> `ZeroCalleeSaveSlots` -> `PopStackFrame` -> `RetInstr`. Any out-of-order scrub or post-pop stack write fails closed (`InvalidEpilogueOrder`).
   - **G-CT-4 (Downward Closure)**: `DirectCall` may target only another `.text.gift_ct` function (`NonCtCallee`) whose `secret_param_mask` covers every secret-tainted argument register (`SecretArgMismatch`). `IndirectCall` and `PortDispatch` are unconditionally banned inside `.text.gift_ct` (`IndirectOrPortDispatch`).
3. **`SecretArena` Anti-DSE Zeroization (`crates/gift-runtime/src/secret_arena.rs`)**: Pooled heap storage for runtime secrets enforces two invariants under `#![forbid(unsafe_code)]`:
   - **Active-CT-Reader Quiesce Barrier**: Constant-time loops acquire an RAII `CtReadGuard` (`SecretArena::enter_ct_read`) synchronized under the arena mutex, incrementing `active_ct_readers`. Slot erasure (`zeroize_slot`) and shutdown (`quiesce_and_zeroize_all`) check `active_ct_readers == 0` under lock to prevent time-of-check-to-time-of-use (TOCTOU) zeroization while a CT loop is reading. On final `Drop`, mutex poison is recovered so a panic on another thread can never block secret erasure.
   - **Anti-DSE Barrier**: `zeroize_slice` is marked `#[inline(never)]`, writes `std::hint::black_box(0u8)` byte-by-byte, passes `&mut slice` through `std::hint::black_box`, and emits `compiler_fence(Ordering::SeqCst)` to defeat compiler Dead Store Elimination without `unsafe`.

### 1.2 D03.2 Post-Quantum Cryptography & Crypto-Agility

1. **Standardized PQC Primitives**: Gift adopts NIST-standardized lattice schemes exclusively through audited Zone C wheels rather than custom in-house lattice implementations:
   - **Key Encapsulation (NIST FIPS 203)**: `ML-KEM-768` (default CNSA/balanced security) and `ML-KEM-1024` (high-assurance CNSA 2.0) for key establishment.
   - **Digital Signatures (NIST FIPS 204)**: `ML-DSA-65` and `ML-DSA-87` for code signing, provenance attestations, and identity assertions.
   - **Hybrid Transport Security**: TLS 1.3 (`std.tls`) negotiates hybrid `X25519MLKEM768` key exchange via `rustls` backed by `aws-lc-rs` (or FIPS-validated `aws-lc-fips-sys`), guaranteeing confidentiality if either classical ECDH or module-LWE holds.
2. **Fail-Closed Crypto-Agility (`GFTAGL01`)**: Every persisted ciphertext, MAC, or signature envelope carries an immutable numeric `alg_id`, key epoch, and sunset timestamp checked in Zone A. Unknown algorithm IDs, expired/deprecated suites, mismatched key bitlengths, or trailing unparsed bytes fail closed before cryptographic verification begins.

### 1.3 D03.3 LangSec Verified Protocol Parsers

Gift enforces the LangSec principle that **input recognition must be total, terminating, and strictly separated from semantic processing**:

1. **HTTP/1.1 (`RFC 9112`)**: Rejects dual `Content-Length` + `Transfer-Encoding` headers, duplicate conflicting `Content-Length` values, obsolete line folding (`obs-fold`), and bare CR/LF framing anomalies at ingress to eliminate request smuggling.
2. **TLS 1.3 (`RFC 8446`)**: Enforces strict record-length bounds (`<= 16,384` plaintext bytes / `<= 16,640` ciphertext bytes), monotonic handshake state transitions, and zero trailing bytes in extensions.
3. **DNS (`RFC 1035`)**: Enforces strict backward-only compression pointer jumps (`target_offset < current_offset`) and bounded pointer hop depth (`<= 16`), mathematically eliminating cyclic pointer DoS.
4. **ASN.1 DER / X.509 (`ITU-T X.690`, `RFC 5280`)**: Rejects indefinite-length BER encodings, non-minimal length octets, non-canonical integer padding, and deeply nested constructed tags (`depth > max_depth`) prior to signature validation.
5. **JWT / COSE / `GFCBOR1`**: Enforces explicit asymmetric algorithm allowlists (`alg: none` and symmetric/asymmetric key-confusion downgrades rejected fail-closed), canonical RFC 8949 Core Deterministic Encoding (`std.cbor`), and strict `iss`/`aud`/`exp`/`nbf` validation against monotonic/logical time.

### 1.4 D03.4 IAM, KMS & HSM Key Lifecycle & Rotation

1. **Zero-Ambient-Authority Lattice (`std.auth`)**: Global or thread-local authentication state is forbidden. `Principal<C>` is sealed and minted solely by Zone C AuthN adapters (`JwtVerifier`, `OidcVerifier`, `WebAuthnVerifier`, `MtlsVerifier`, `ApiKeyVerifier`). `TenantCap<T>` derives exclusively from `Principal` (never from `Untrusted<Req>`), and every tenant-scoped database transaction binds `TenantCap<T>` with database-level `FORCE ROW LEVEL SECURITY` defense-in-depth.
2. **Hardware Root-of-Trust (`SecretSink`)**: Long-lived root keys and signing keys never enter process RAM. Zone C adapters delegate signing and unwrapping to PKCS#11 HSMs, cloud KMS endpoints, or Confidential Computing enclaves (AWS Nitro Enclaves via `vsock` + `PCR0` KMS attestation policies, Intel TDX `TDREPORT`, AMD SEV-SNP launch measurement).
3. **Envelope Encryption & Dual-Active Rotation**: Data Encryption Keys (DEKs) are wrapped by hardware-resident Key Encryption Keys (KEKs). Rotation follows a monotonic epoch state machine (`Active` -> `VerifyOnly` -> `Retired` -> `Destroyed`) with bounded dual-active decrypt windows and strictly monotonic `Nonce96` counters (`std.crypto::next_nonce`) that statically prohibit nonce wraparound.

### 1.5 D03.5 Software Supply-Chain Security (SLSA, SBOM & 6-Way DDC)

1. **Zero-RCE Package Model**: `.gift` packages cannot execute arbitrary build scripts (`build.rs`) or procedural macros during compilation. Dependency graphs resolve deterministically via Minimal Version Selection (MVS) pinned by `GFCAS2-Pkg` SHA-256/BLAKE3 content digests over sorted `BTreeMap` paths (`gift-ops-core::mvs_pkg`).
2. **Wall 1 Dependency Quarantine & SBOM**: Wall 1 Rust dependencies are pinned via `Cargo.lock` (`--locked`), audited via `cargo-deny` and `cargo-vet`, and projected into deterministic CycloneDX 1.5 and SPDX 2.3 SBOMs (`gift-ops-core::sre_ops`). Wall 2 maintains strictly **0 external dependencies**.
3. **6-Way Diverse Double-Compiling (DDC)**: `gift-ops-core::ddc_audit::verify_six_way_ddc` enforces bit-exact SHA-256 digest agreement across six independent compilation and execution lanes (`DdcPath`: `CraneliftDev`, `LlvmRelease`, `WasmDet`, `Rv64Native`, `A64Native`, `ReferenceVm`). Any single-lane divergence or missing lane returns `DdcVerdict::Divergence` or `DdcVerdict::InsufficientPaths` fail-closed, neutralizing single-backend compiler trojans.

### 1.6 D03.6 Zero-Knowledge Circuit Witness Interfaces

Zero-knowledge proof systems (SNARKs/STARKs) require heavy elliptic-curve or finite-field polynomial arithmetic unsuitable for Zone A's 16 KiB stack ceiling, yet their public inputs and witness privacy require formal governance. Gift defines a strict **Witness Extraction Seam**:

1. **Zone A**: Validates domain preconditions, canonicalizes public inputs into a domain-separated `Word256` digest, enforces finite-field range bounds (`0 <= x < field_modulus`) using checked integer contracts (`always`/`keep`/`never`), and mints a linear witness descriptor referencing a `SecretSlot`.
2. **Zone B**: Coordinates `SecretArena::enter_ct_read` handoff to the prover under a `within` deadline budget, guaranteeing zero witness persistence or telemetry leakage.
3. **Zone C**: Executes the external prover wheel (Groth16/PLONK/Halo2/STARK) inside an isolated FFI tier and returns `Untrusted<ZkProof>`, which must pass verification against a pinned verification-key hash (`vk_hash`) and exact public-input commitment before any state transition accepts it.

### 1.7 D03.7 Privacy Compliance & GDPR Crypto-Shredding PITR

Deleting personal data from append-only write-ahead logs (WALs) and historical snapshots conflicts with immutable financial/audit ledgers. Gift resolves this via **cryptographic erasure paired with fail-closed PITR replay**:

1. **Per-Subject DEK Isolation**: Each data subject's PII fields are encrypted under a dedicated subject DEK wrapped by a KMS/HSM KEK, while non-PII ledger amounts and correlation IDs remain verifiable.
2. **Tombstone-Gated 4-Stage Recovery Lock**: On erasure, the subject DEK is destroyed in KMS/HSM and an immutable `ShredTombstone` record is appended to the tamper-evident recovery log (`GFTREC01` / `GSP2`). When restoring from an older snapshot, recovery enters `PENDING_SHRED_REPLAY`:
   - Stage 1: Authenticate snapshot (`GSP2` digest check before decoding).
   - Stage 2: Replay all `ShredTombstone` records and run `verify_pitr_shred_tombstones(restored_subject_ids, shred_tombstones)` (`gift-ops-core::ddc_audit`); any resurrected subject ID aborts recovery fail-closed.
   - Stage 3: Verify ledger conservation invariants and audit-chain anchors over the scrubbed state.
   - Stage 4: Open `RecoveryGate` readiness probes (`/readyz`) to traffic.

## 2. Exact Mapping to Gift Core Primitives

Gift satisfies all seven D03 sub-domains using only its existing **Three-Zone Architecture** (`Zone A <: Zone B <: Zone C`), **frozen 21-keyword grammar** (`17` global + `2` contextual + `2` loop-only), and **existing 15-crate Wall 2 TCB**.

| Layer / Zone | Gift Primitives & Modules | Security Invariants Enforced | Zero-Keyword / Zero-Bloat Proof |
| :--- | :--- | :--- | :--- |
| **Zone A (`core_m0`)** | `std.crypto`, `std.secret`, `std.hash`, `std.cbor`, `std.bounded`; `type` with `#N` wire tags, `always`/`keep`/`never`, `check ... else`, branchless `^`/`|`/`>>` bit-folding | Pure total execution, zero heap allocation, `<= 16,384 B` static stack frame, strict `G_CT` non-interference, canonical wire recognition, monotonic nonces, field-range checks | Uses only existing `type`, `fn`, `bind`, `always`, `keep`, `never`, `when`, `else`, `check`, `match`, `for`; zero new keywords |
| **Wall 2 TCB (Isolated, 0 External Deps)** | `gift-tcb-core` (Gate 1 `GFC3-v1`), `gift-mk-src-za` (Bit 1, Gate 0), `gift-mk-memir` (Bit 2, Gate 2), `gift-mk-mpk-x86` (Bit 11, Gate 3), `gift-mk-crypto-ct` (Bit 12, Gate 3), `gift-verdict-mux` | Independent raw-source purity & `ct_abi_taint_sha256` commitment, linear `Box1` exact-once use & 16 KiB stack recomputation, `WRPKRU`/`XRSTOR`/`SYSCALL` gadget ban, `G-CT-1..4` register/memory taint & 7-step epilogue verification, anti-laundering infimum (`Trust < Dst < Proven`) | Zero new micro-kernels; zero new Wall 2 external crates; preserves `#![no_std]` and `#![forbid(unsafe_code)]` |
| **Zone B (`dist_m2`)** | `OsIoHost` (`OsCapabilities`, `CapabilityGate`, `NetHostPolicy`), `SecretArena` (`CtReadGuard`, `zeroize_slice`), `std.auth`, `std.observe`, `std.outbox`, `Outcome4`, `within` | Deny-by-default 5-bit OS capability gating, SSRF blocking (`127.0.0.0/8`, `169.254.0.0/16`, `fe80::/10`, `0.0.0.0`), canonical symlink/path-traversal sandboxing, TOCTOU-free CT-reader quiesce zeroization, bounded `within` deadlines | Uses existing `port`, `within`, `by`, and runtime libraries; zero new syntax |
| **Zone C (`app_host`)** | Audited crypto wheels (`aws-lc-rs`, `aws-lc-fips-sys`, `rustls`, `subtle`, `jsonwebtoken`, `openidconnect`, `webauthn-rs`), `std.tls`, `SecretSink` (HSM/KMS/TEE), FFI Isolation Ladder (`Wasm-Det` -> `MPK+Seccomp` -> `CHERI` -> `IsolatedPool`/`trusted_native.lock`), `InProcessUnwindFirewall` | Heavy PQC/TLS/ZK/HSM execution isolated outside Zone A; `Untrusted<T>` ingress taint quarantine; C/C++ memory corruption contained via Wasm SFI or MPK/CHERI (ARM MTE strictly banned as isolation boundary); `panic = "unwind"` firewall in host release vs `panic = "abort"` in `release-sandbox` | Configured strictly via `gift.toml`, `port` contracts, and `trusted_native.lock`; zero new keywords |

## 3. Stress-Test & Zero-Keyword Gap Closure

Adversarial red-teaming of Domain D03 against Gift's constitutional constraints surfaces four high-severity tensions. Each is closed structurally without adding language keywords or inflating Wall 2.

### 3.1 Stress-Test 1: PQC Key-Size & Stack-Budget Tension vs. 16 KiB Zone A Ceiling

**The Tension**: `tcb/gift-mk-memir/src/lib.rs` enforces a hard constitutional stack ceiling of `MAX_STACK_FRAME_BYTES = 16_384` bytes (16 KiB) across the entire Zone A call graph (`MemIrRejectReason::StackFrameExceedsBound`). By contrast, NIST FIPS 203 and FIPS 204 artifacts and intermediate lattice structures are large:

| Scheme | Public Key | Secret Key | Ciphertext / Signature | Naive Matrix / Working State | Fits 16 KiB Zone A Stack? |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **ML-KEM-768** (FIPS 203) | 1,184 B | 2,400 B | 1,088 B (ct) | ~8–12 KiB (NTT polys + `3x3` matrix) | Marginal; leaves < 4 KiB for call graph |
| **ML-KEM-1024** (FIPS 203) | 1,568 B | 3,168 B | 1,568 B (ct) | ~14–18 KiB (`4x4` matrix) | **Exceeds 16 KiB** |
| **ML-DSA-65** (FIPS 204) | 1,952 B | 4,032 B | 3,309 B (sig) | ~35–48 KiB (`6x5` `i32` polys) | **Exceeds 16 KiB (3x)** |
| **ML-DSA-87** (FIPS 204) | 2,592 B | 4,896 B | 4,627 B (sig) | ~56–72 KiB (`8x7` `i32` polys) | **Exceeds 16 KiB (4.5x)** |

Passing ML-KEM or ML-DSA keys by value into Zone A functions or expanding `k x l` polynomial matrices on the stack causes immediate `gift-mk-memir` rejection and risks stack-overflow faults on constrained targets.

**Zero-Keyword Gap Closure**:
1. **Handle-Passing & Arena Indirection**: Zone A never holds raw PQC keys, ciphertexts, or signatures by value. Instead, Zone B/C stores raw key material in `SecretArena` (for secret keys) and linear `BufLease` buffers (for public keys, ciphertexts, and signatures). Zone A receives fixed-size 32-byte descriptors (`SecretSlot`, `PqcEnvelopeMeta`, `Word256` digests), keeping peak Zone A stack usage under **2 KiB** (leaving > 14 KiB headroom under `MAX_STACK_FRAME_BYTES = 16_384`).
2. **Wheel-First Lattice Execution in Zone C**: Full FIPS 203/204 NTT, polynomial sampling, and rejection-sampling loops execute in audited Zone C wheels (`aws-lc-rs`) behind typed `port` declarations (`PqcKemPort`, `PqcSigPort`), keeping heavy lattice math out of both Zone A and Wall 2.
3. **Constant-Time Hybrid Combiner in Zone A**: After Zone C produces the 32-byte classical shared secret (`X25519`) and 32-byte PQC shared secret (`ML-KEM-768/1024`), Zone A executes the constant-time domain-separated combiner and policy checks over `Word256` registers inside `.text.gift_ct` with zero heap allocation and zero stack pressure.

### 3.2 Stress-Test 2: Microarchitectural Side-Channel Honest Boundary vs. `G_CT`

**The Tension**: Static constant-time verification (`gift-mk-crypto-ct`, `G-CT-1..4`) operates over an abstract register-and-memory instruction stream (`CtInstr`) in the **program-counter (PC) and memory-address leakage model**. However, modern superscalar CPUs and optimizing compiler backends break naive source-level constant-time assumptions through:
- **Backend Lowering Hazards**: LLVM or Cranelift optimization passes can convert branchless bitwise masks back into conditional branches (`cmov` -> `jcc`) or elide zeroization stores.
- **Transient Execution**: Spectre (v1/v2/v4), Meltdown, Retbleed, and register-file sampling (Downfall/Zenbleed) can leak secret registers across speculative paths even when architectural control flow is branchless.
- **Hardware Microarchitecture**: Data-dependent memory prefetchers (DMP), variable-latency multiplier/SIMD paths when hardware data-independent timing (`ARM PSTATE.DIT` / `x86 DOITM`) is disabled, SMT sibling-core cache contention, DVFS frequency throttling (Hertzbleed), and physical power/EM emanations (DPA/SPA).

**Zero-Keyword Gap Closure**:
1. **Post-Link Binary CT Auditing (Defense-in-Depth)**: Every `.text.gift_ct` release ELF binary emitted by LLVM or Cranelift is audited in CI using `BINSEC/Rel` (`cargo-checkct`) to verify absence of secret-dependent branches/loads and non-elided zeroization at the actual machine-instruction level, paired with nightly bare-metal `dudect-bencher` Welch's t-test (`|t| > 4.5` fails CI).
2. **CPU DIT/DOITM Runtime Enforcement**: Zone B/C host entrypoints into `.text.gift_ct` assert hardware Data-Independent Timing mode where supported by the ISA (`PSTATE.DIT` on ARMv8.4+, `DOITM` on x86-64).
3. **Hardware Root-of-Trust Escape for High-Value Keys**: Because software cannot eliminate transient execution or physical side channels on shared-core hosts, root signing keys and KEKs are placed behind `SecretSink` (HSM, cloud KMS, or attested Nitro/TDX/SEV-SNP enclaves) so raw key bytes never touch application CPU registers.

### 3.3 Stress-Test 3: Zero-Knowledge Circuit Witness Extraction Seam

**The Tension**: ZK proving requires passing private witness values (`Secret<T>`) to a Zone C arithmetic-circuit prover while keeping public inputs canonical and preventing under-constrained circuit soundness failures (such as silent `I64` vs. prime-field modulus `p` wraparound or unvalidated witness injection). Introducing ad-hoc ZK keywords would bloat the 21-keyword grammar; putting SNARK verifiers in Wall 2 would shatter its SLOC and zero-dependency ceilings.

**Zero-Keyword Gap Closure**:
1. **Zone A Witness-Binding & Field-Range Gate**: A pure Zone A kernel validates exact domain bounds (`always` inequalities ensuring every witness limb fits strictly inside the target prime field modulus without wraparound), computes the canonical `Word256` public-input commitment, and emits an immutable `ZkWitnessDescriptor` referencing a live `SecretSlot`.
2. **Zone B Quiesced `SecretArena` Handoff**: The host prover reads the private witness strictly inside a `SecretArena::enter_ct_read` scope, guaranteeing that the witness cannot be logged (`!Observe`), persisted (`!Persist`), or zeroized mid-proof.
3. **Zone C Untrusted Proof Quarantine**: The proof returned by the Zone C prover wheel is typed as `Untrusted<ZkProof>`. Downstream Zone A transitions accept a verified state update only after the verifier port confirms the proof against both a pinned verification-key digest (`vk_hash: Word256`) and the exact Zone A public-input commitment (`pub_hash: Word256`).

### 3.4 Stress-Test 4: Formal LangSec Total-Parser Termination & Anti-Shotgun-Parser Guarantee

**The Tension**: Real-world security protocols (ASN.1 DER, DNS, HTTP/1.1, CBOR) contain nested structures, length prefixes, and compression pointers that trigger stack overflow, infinite loops, or parser differentials when parsed lazily across multiple layers ("shotgun parsing").

**Zero-Keyword Gap Closure**:
1. **Single-Pass Total Recognizer Before Business Logic**: Raw network bytes arrive in Zone C wrapped in `Untrusted<Bytes>`. Business logic cannot access raw buffers; it accepts only typed records produced by a single Zone A total recognizer.
2. **Well-Founded Decreasing Measure (`gift-mk-src-za` & `gift-mk-memir`)**: Every parser loop maintains an explicit `remaining = limit - pos` measure and a `depth_left` counter. Gate 0 (`gift-mk-src-za`) checks strictly decreasing `TerminationStep` measures (`measure_after < measure_before`), while Gate 2 (`gift-mk-memir`) rejects cyclic call graphs (`RecursiveCallCycle`), proving termination in finite steps without recursion.
3. **Protocol-Specific Canonicality Rules**:
   - **DNS**: Compression pointers enforce `always backward_only: target_offset < current_offset` and `always hop_budget: hops_left > 0`, proving loop freedom in at most 16 hops.
   - **ASN.1 DER**: Multi-byte lengths enforce minimal canonical encoding (`length >= 128` for long form, no leading `0x00` length octets, zero indefinite lengths).
   - **HTTP/1.1**: Framing recognizer encodes `Content-Length` vs. `Transfer-Encoding` as mutually exclusive states; receiving both transitions immediately to `ParseErr::AmbiguousFraming`.

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The following pure Gift v1.0 blueprint uses **only the frozen 21-keyword LL(1) grammar** (zero `@` attributes, zero `;` semicolons, zero `/* */` block comments, zero `unsafe`) and demonstrates how Zone A constant-time kernels, LangSec total recognizers, PQC-hybrid agility gates, ZK witness commitments, and GDPR crypto-shredding tombstones compose cleanly with Zone C ports.

```gift
//! Domain D03 Blueprint — PQC-Hybrid Agility, LangSec Recognizer, ZK Seam & GDPR PITR
//! Pure Clean Spec v1.0 (21-keyword LL(1) grammar, Zone A core + Zone C port contracts)

/// 256-bit cryptographic digest, commitment, or authentication tag (4 x 64-bit words).
type Word256 {
  #1 w0: I64
  #2 w1: I64
  #3 w2: I64
  #4 w3: I64
}

/// Handle to a live secret inside SecretArena (32 B on stack; raw PQC key stays in arena).
type SecretSlot {
  #1 arena_id: I64
  #2 slot_offset: I64
  #3 byte_len: I64
  #4 zeroized: I64
}

/// Fail-closed GFTAGL01 crypto-agility envelope header (alg_id: 10=X25519MLKEM768, 11=MLDSA65).
type PqcEnvelopeMeta {
  #1 alg_id: I64
  #2 key_epoch: I64
  #3 sunset_epoch: I64
  #4 payload_len: I64
  #5 trailing_bytes: I64
}

/// Bounded LangSec cursor for zero-recursion total wire recognition.
type ParseCursor {
  #1 pos: I64
  #2 limit: I64
  #3 depth_left: I64
}

/// Validated TLV frame header produced strictly by the Zone A total recognizer.
type TlvFrame {
  #1 tag: I64
  #2 value_offset: I64
  #3 value_len: I64
  #4 next_pos: I64
}

/// Canonical ZK witness-extraction commitment binding a SecretSlot to public inputs.
type ZkWitnessCommit {
  #1 slot: SecretSlot
  #2 vk_hash: Word256
  #3 pub_inputs_hash: Word256
  #4 limb_count: I64
}

/// GDPR crypto-shredding PITR subject state (0=Active, 1=Shredded).
type SubjectKeyState {
  #1 subject_id: I64
  #2 key_epoch: I64
  #3 shredded: I64
}

type SecurityErr = | UnknownAlg | ExpiredSuite | TrailingBytes | InvalidBounds | DepthExceeded | ResurrectedSubject

/// Zone C port delegating heavy FIPS 203/204 lattice math to audited wheels (aws-lc-rs).
port PqcKemPort {
  fn decap_hybrid(dk_slot: SecretSlot, ct_handle: I64) -> Word256
}

/// Zone C port delegating root KEK unwrapping and signing to HSM/KMS/Nitro Enclave.
port SecretSinkPort {
  fn unwrap_dek(kek_epoch: I64, wrapped_handle: I64) -> SecretSlot
  fn destroy_subject_dek(subject_id: I64, key_epoch: I64) -> I64
}

/// Zone C port executing isolated ZK proof generation and verification over Untrusted bytes.
port ZkProverPort {
  fn verify_proof(vk_hash: Word256, pub_inputs_hash: Word256, proof_handle: I64) -> I64
}

/// Zone A (.text.gift_ct): Branchless 256-bit digest equality (returns 1 iff equal, 0 else).
fn ct_word256_eq(a: Word256, b: Word256) -> I64 {
  bind d0 = a.w0 ^ b.w0
  bind d1 = a.w1 ^ b.w1
  bind d2 = a.w2 ^ b.w2
  bind d3 = a.w3 ^ b.w3
  bind diff = d0 | d1 | d2 | d3
  bind r32 = diff | (diff >> 32)
  bind r16 = r32 | (r32 >> 16)
  bind r8 = r16 | (r16 >> 8)
  bind r4 = r8 | (r8 >> 4)
  bind r2 = r4 | (r4 >> 2)
  bind r1 = (r2 | (r2 >> 1)) & 1
  bind eq = 1 - r1
  keep binary_lo: eq >= 0
  keep binary_hi: eq <= 1
  eq
}

/// Zone A: Fail-closed GFTAGL01 PQC algorithm-agility gate (rejects unknown, expired, trailing).
fn verify_pqc_envelope(meta: PqcEnvelopeMeta, current_epoch: I64) -> I64 {
  always valid_current: current_epoch >= 0
  check meta.alg_id == 10 || meta.alg_id == 11 else 0
  check meta.key_epoch <= current_epoch else 0
  check current_epoch < meta.sunset_epoch else 0
  check meta.payload_len > 0 && meta.payload_len <= 16384 else 0
  check meta.trailing_bytes == 0 else 0
  1
}

/// Zone A: LangSec total bounded TLV recognizer step with strictly decreasing remaining bytes.
fn recognize_tlv_step(cur: ParseCursor, tag: I64, declared_len: I64) -> TlvFrame {
  always valid_cursor: cur.pos >= 0 && cur.pos <= cur.limit
  always bounded_depth: cur.depth_left > 0
  always valid_header: cur.limit - cur.pos >= 4
  always valid_len: declared_len >= 0 && declared_len <= cur.limit - cur.pos - 4
  never cursor_stall: cur.pos + 4 + declared_len <= cur.pos
  bind val_off = cur.pos + 4
  bind next_pos = val_off + declared_len
  keep strictly_advances: next_pos > cur.pos
  keep within_limit: next_pos <= cur.limit
  TlvFrame {
    tag: tag,
    value_offset: val_off,
    value_len: declared_len,
    next_pos: next_pos
  }
}

/// Zone A: Validates ZK witness field-range preconditions before Zone B SecretArena handoff.
fn bind_zk_witness(slot: SecretSlot, vk_hash: Word256, pub_hash: Word256, limb_count: I64) -> ZkWitnessCommit {
  always live_secret: slot.arena_id > 0 && slot.byte_len > 0 && slot.zeroized == 0
  always bounded_limbs: limb_count >= 1 && limb_count <= 4
  never leaked_zeroized: slot.zeroized != 0
  ZkWitnessCommit {
    slot: slot,
    vk_hash: vk_hash,
    pub_inputs_hash: pub_hash,
    limb_count: limb_count
  }
}

/// Zone A: Monotonic GDPR crypto-shredding transition preventing PITR subject resurrection.
fn apply_shred_tombstone(state: SubjectKeyState) -> SubjectKeyState {
  always valid_subject: state.subject_id > 0
  always valid_flag: state.shredded == 0 || state.shredded == 1
  bind next = SubjectKeyState {
    subject_id: state.subject_id,
    key_epoch: state.key_epoch,
    shredded: 1
  }
  keep irreversible_shred: next.shredded == 1
  next
}
```

## 5. Wall 2 Microkernel & Threat-Model Matrix

Every threat class in Domain D03 maps to a concrete enforcement boundary, fail-closed rejection code, and honest assurance tier (`L1/T1` Lean abstract model, `L2/T0` Wall 2 verifier / wire parity, or `L3/T3` planned mechanical Rust extraction).

| Threat Class | Concrete Attack Vector | Enforcing Component (Wall / Zone) | Fail-Closed Rejection / Diagnostic | Evidence Tier in `v0.2.0` |
| :--- | :--- | :--- | :--- | :--- |
| **Timing & Cache Side Channel (PC Model)** | Secret-dependent `when` branch, lookup-table index, or `Div`/`Rem`/`Fdiv` on secret word | Wall 2 `gift-mk-crypto-ct` (`MK_ID = 12`, `G-CT-2`) + Gate 0 `ct_abi_taint_sha256` | `SecretTaintedBranch`, `SecretTaintedMemAddr`, `SecretVarLatencyOp` | `L2/T0` micro-kernel + `BINSEC/Rel` CI gate |
| **CT Callee Escape / Indirect Dispatch** | Calling a non-CT helper, dynamic dispatch, or host `port` from `.text.gift_ct` | Wall 2 `gift-mk-crypto-ct` (`G-CT-4`) | `NonCtCallee`, `SecretArgMismatch`, `IndirectOrPortDispatch` | `L2/T0` micro-kernel |
| **Stack / Register Secret Residue** | Out-of-order epilogue scrub, post-pop stack write, or compiler DSE removing zeroization | Wall 2 `gift-mk-crypto-ct` (`G-CT-3` `EpiloguePhase`) + Zone B `SecretArena::zeroize_slice` | `InvalidEpilogueOrder`, `SecretArenaError::ActiveCtReaders` | `L2/T0` + runtime anti-DSE (`black_box` + `SeqCst`) |
| **PQC Stack Exhaustion / Zone A Bloat** | Materializing ML-KEM/ML-DSA matrices on Zone A stack (`> 16,384 B`) | Wall 2 `gift-mk-memir` (`MK_ID = 2`, `MAX_STACK_FRAME_BYTES`) | `StackFrameExceedsBound`, `TamperedStackFrameBound` | `L2/T0` independent call-graph recomputation |
| **Zone C Memory Corruption / FFI Escape** | C/C++ buffer overflow in crypto/parser wheel overwriting Zone A or `SecretArena` | Zone C `Wasm-Det` (Tier 0) or `MPK+Seccomp` audited by Wall 2 `gift-mk-mpk-x86` (`MK_ID = 11`) | `RogueWrpkru`, `RogueXrstor`, `RogueSyscall`, `MissingPkruCheck` | `L2/T0` ELF binary scan (`gift-mk-mpk-x86`) |
| **LangSec Parser DoS & Shotgun Parsing** | Cyclic DNS pointers, nested ASN.1 bombs, HTTP CL/TE smuggling, trailing bytes | Wall 2 `gift-mk-src-za` (`MK_ID = 1`) + `gift-mk-memir` + Zone A total recognizers | `UnboundedLoopWithoutMeasure`, `NonDecreasingMeasure`, `RecursiveCallCycle` | `L2/T0` Gate 0/2 + Zone A contracts |
| **Ambient Authority / SSRF / Path Traversal** | Forged `TenantCap`, unauthenticated route, IMDS `169.254.169.254` SSRF, symlink escape | Zone B `OsIoHost` (`OsCapabilities`, `NetHostPolicy`) + `std.auth` | `OsIoError` / `E-CAP-*` / `E-AUTH-UNCHECKED-ENDPOINT` / `E-AUTH-MISSING-TENANT-CAP` | `L2/T0` compile-time + deny-by-default runtime |
| **Proof Laundering / Compromised Wall 1** | Forged `GFC3-v1` certificate, `TrustHole` injection, or missing micro-kernel receipt | Wall 2 `gift-tcb-core` + `gift-verdict-mux` (`verdict_mux_accept`, `aggregate_evidence`) | `OverallVerdict::Rejected` (`Trust < Dst < Proven` infimum) | `L1/T1` Lean (`verdictMuxAccept_iff`) + `L2/T0` |
| **Compiler Trojan (*Trusting Trust*)** | Subverted LLVM/rustc backend injecting backdoor into crypto or auth code | `gift-ops-core::ddc_audit::verify_six_way_ddc` (6 independent `DdcPath` lanes) | `DdcVerdict::Divergence`, `DdcVerdict::InsufficientPaths` | `L2/T0` 6-way bit-exact SHA-256 parity |
| **GDPR PITR Subject Resurrection** | Restoring historical snapshot resurrects erased PII subject | `gift-ops-core::ddc_audit::verify_pitr_shred_tombstones` + 4-stage recovery lock | `Err(resurrected_ids)` (blocks `/readyz` `RecoveryGate`) | `L2/T0` tombstone gate (`GAP-V3-04` live store) |

**Wall 2 Budget Discipline**: All D03 verification duties bind directly to the existing **15 Wall 2 crates** (`0` external dependencies, `#![forbid(unsafe_code)]`, `#![no_std]` library kernels). No new Wall 2 micro-kernel is introduced, preserving the constitutional air-gap enforced by `just dag` and `just sloc`.

## 6. Honest Residual Risk Boundary

This section records baseline verification, open engineering work, and limits shared by software languages and verifiers. The [trust boundary](../../TRUST_BOUNDARY.md) and [open engineering gaps](../../OPEN_GAPS.md) describe current assurance and acceptance criteria.

### 6.1 Verified in the `v0.2.0` Baseline

1. **Isolated Wall 2 Micro-Kernels**: `gift-mk-crypto-ct`, `gift-mk-mpk-x86`, `gift-mk-memir`, `gift-mk-src-za`, `gift-tcb-core`, and `gift-verdict-mux` compile cleanly as `#![no_std]`, `#![forbid(unsafe_code)]`, zero-external-dependency crates with unit tests and automated **T0** wire-constant parity against Lean 4 (`0 sorry`, `0` custom axioms).
2. **Runtime Isolation Primitives**: `SecretArena` (anti-DSE zeroization + CT-reader quiesce barrier), `OsIoHost` (5-bit fail-closed `OsCapabilities`, SSRF `NetHostPolicy`, canonical symlink-safe filesystem sandboxing), and `gift-ops-core` (6-way DDC checker, GDPR PITR tombstone verifier, CycloneDX/SPDX SBOM generators) are implemented under `#![forbid(unsafe_code)]`.

### 6.2 Active Engineering Gaps (`v0.3 -> v1.0`)

1. **End-to-End Compiler-to-Gate 2/3 Wiring (`GAP-V3-01`, `GAP-V3-03`)**: Lowering arbitrary `.gift` `always`/`keep`/`never` contracts and `.text.gift_ct` machine sections automatically from `giftc` into Gates 2–4 and achieving **Level 3 / T3** mechanical Rust-to-Lean extraction of the verifier crates remain open engineering items.
2. **Live Production Persistence & Hardware Runners (`GAP-V3-04`, `GAP-V1-01`, `GAP-V1-02`)**: Connecting `gift-ops pitr`, `ddc`, `sbom`, and `publish` to live KMS/HSM backends, persistent encrypted stores, hosted OIDC/Sigstore provenance, and native macOS ARM64 / Windows x86-64 / bare-metal `dudect` runners is tracked for `v0.4`–`v1.0`.
3. **Non-Scalar Byte-Slice Ergonomics**: Full first-class `U8` and zero-copy `BytesView` parity across all backends for complex protocol parsers (HTTP/1.1, ASN.1 DER, TLS) is in progress alongside `I64` scalar verification.

### 6.3 Irreducible Mathematical & Physical Residual Risks

1. **Silicon, Microcode & TEE Vendor Root of Trust**: Software verification cannot prevent Rowhammer/DRAM bit flips, CPU errata, compromised firmware/microcode, or subverted TEE attestation roots (Intel/AMD/AWS Nitro). Mitigation relies on ECC memory, `GFCBOR1` CRC32C/BLAKE3 framing, hardware HSMs, and multi-vendor attestation diversity.
2. **Transient Execution & Physical Side Channels**: `G_CT` (`gift-mk-crypto-ct`) enforces architectural PC and memory-access non-interference; it does **not** eliminate speculative execution (Spectre/Meltdown), microarchitectural port/cache contention across SMT siblings, or physical power/EM emanations. High-value private keys must remain inside dedicated HSM/KMS/enclave boundaries (`SecretSink`).
3. **Backend Codegen Lowering Drift**: Until **Level 3 / T3** certified backend extraction is complete, LLVM or Cranelift optimization passes could introduce non-CT instruction sequences; post-link binary auditing (`BINSEC/Rel` / `cargo-checkct`) and 6-way DDC remain mandatory release gates.
4. **ZK Circuit Spec-to-Intent Gap**: Gift verifies witness-binding preconditions and public-input commitments at the language boundary, but cannot prove that an external Zone C arithmetic circuit (R1CS/PLONKish) is free of under-constrained polynomial bugs; external circuit formal auditing remains mandatory.
5. **External KMS / HSM Availability & Key-Custody Compromise**: Under network partitions (CAP), hardware key-release dependencies fail closed (trading availability for confidentiality), and physical/administrative compromise of the external KMS/HSM operator sits outside the binary's trust boundary.

## 7. Normative Cross-References

- **Domain Atlas Index**: [`docs/domains/README.md`](README.md)
- **Ten-Domain Industrial Closure**: [`RFC-004: Ten-Domain Industrial Closure`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)
- **Dual-Axis MECE Constitution**: [`RFC-005: Dual-Axis MECE Concept Boundary Constitution`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)
- **Visual Architecture Map**: [`G29: Ten-Industry Domain Closure`](../diagrams/mmd/G29_world_ten_industry_domains.mmd)
- **Core Normative Specs & Trust Boundary**: [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md`](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)
