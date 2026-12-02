> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/THREAT_MODEL_AND_TRUST_BOUNDARY.md)

# Gift Threat Model & Trust Boundary Specification

> **Normative Status**: Authoritative Security Reference  
> **Benchmarks**: seL4 (minimal unbypassable TCB & monotonic CSpace capabilities), Wasmtime / `cap-std` (handle-based filesystem sandboxing & bounded deterministic execution), and SLSA v1.0 Level 4 + Sigstore (hermetic reproducible builds & fail-closed provenance verification).  
> **RFC 2119 Convention**: The key words **MUST**, **MUST NOT**, **REQUIRED**, **SHOULD**, **SHOULD NOT**, and **MAY** in this document are to be interpreted as described in RFC 2119 and RFC 8174.

---

## 1. Security Objectives & Protected Assets

Gift's security architecture is designed around five primary assets:

1. **Verdict Integrity (`Wall 2` Assurance)**: An untrusted compiler or malicious artifact **MUST NOT** be able to obtain `OverallVerdict::Accepted` from `gift-verifier` without genuinely satisfying all required verification gates bound to a single artifact digest.
2. **Secret Confidentiality (`Secret<T>` & `SecretArena`)**: Cryptographic keys and secret payloads **MUST NOT** leak through heap/swap dumps, core files, non-constant-time branches, memory-address indexing, signed-overflow traps, or unauthenticated FFI reads, and **MUST** be reliably zeroized against Dead-Store Elimination (DSE) upon deallocation or shutdown.
3. **Host Capability Containment (Filesystem, Network, Environment, FFI)**: Guest code executing in Zone A/B **MUST NOT** escape its attenuated `CapabilityPolicy`, traverse symlinks/hardlinks outside its root directory handle, reach unauthorized loopback/metadata network endpoints, or corrupt host memory across C-ABI boundaries.
4. **Deterministic Availability (Bounded Resource & Anti-DoS)**: Untrusted inputs (source files, `GFC3-v1` proof certificates, HTTP responses, cache keys, scheduled tasks, generational arenas) **MUST NOT** trigger unbounded memory growth, stack overflow, infinite livelock, arena bricking, or panics inside the TCB or FFI boundary.
5. **Supply-Chain & Build Provenance Integrity**: Published toolchains, standard library modules, and third-party `GFCAS2-Pkg` packages **MUST** be cryptographically verifiable fail-closed against hermetic build provenance and capability ceilings.

---

## 2. Attacker Capabilities & Threat Actors

This threat model evaluates defenses against five explicit adversary classes (canonical actor table in [`SECURITY_AND_THREAT_MODEL.md`](SECURITY_AND_THREAT_MODEL.md)):

- Adversary `A1` (Compromised or Buggy Wall 1 Compiler): Full control over `giftc`, optimizer passes, SMT/portfolio solvers, and code generators; can emit malformed `GFC3-v1` streams, forged proof steps, mismatched gate receipts, unbounded Wasm memory, rogue `SYSCALL` opcodes, or silently miscompiled machine code. Target surface: Wall 2 (`gift-tcb-core`, `gift-verdict-mux`, 12 `gift-mk-*` microkernels).
- Adversary `A2` (Malicious Guest / Dependency Package): Arbitrary valid or invalid `.gift` source in a dependency or Zone B/C module attempting capability escalation (`Fs`/`Net`/`Ffi`), fuel/memory/cache exhaustion, lock poisoning via panics, or fake self-reported scheduler metrics. Target surface: `gift-typeck`, `gift-runtime`, `CapFsHost`, `StructuredScheduler`, `mvs_pkg`.
- Adversary `A3` (Concurrent Local OS / Network Adversary): Concurrent filesystem mutation (symlink/hardlink TOCTOU races within writable subtrees), hostile peer responses (HTTP/1.1 CL.TE smuggling, control characters), and loopback/IMDS SSRF probing. Target surface: `os_runtime`, `std_host_bridge`, `StrictHttp11Parser`, `NetPolicyGuard`.
- Adversary `A4` (Software Side-Channel Observer): Observes execution timing, program counter traces, cache-line access patterns, and runtime trap/error oracles (`IntOverflow` on `i64::MIN`) on shared CPU cores *(physical EM/power DPA and microarchitectural transient execution sit outside scope; see §7)*. Target surface: `.text.gift_ct`, `std/sys/crypto.gift`, `gift-mk-crypto-ct`, `SecretArena`.
- Adversary `A5` (Supply-Chain & Release-Pipeline Adversary): Attempts CI cache poisoning, malicious transitive Rust crate injection, release tarball tampering (Tar-Slip, unsigned binaries), or installer signature downgrades when `cosign` is absent. Target surface: `.github/workflows/`, `scripts/install.sh`, `Cargo.lock`, `flake.lock`, `mvs_pkg`.

---

## 3. Minimal Roots of Trust (TCB Inventory)

Every security claim in Gift rests explicitly on the following roots of trust. No hidden trust assumptions are permitted outside this list:

1. **Wall 2 Verification TCB (15 Rust Crates, Hard Security Invariants; Zero Arbitrary LOC/SLOC Caps)**:
   - `crates/gift-tcb-core` (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps, `0` inline tests): `GFC3-v1 Raw` parser, Hinted-RUP, `EQ_CHAIN`, `FARKAS_I256`, `ANTI_TAUT`, `RES_CONS`, SHA-256, and `I256`.
   - `tcb/gift-verdict-mux` (`#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps, `0` inline tests): 4-gate fail-closed verdict aggregator with sealed receipts bound to a single `artifact_sha256`.
   - `tcb/gift-mk-*` (12 domain microkernels, `#![no_std]`, `#![forbid(unsafe_code)]`, `0` external deps, `0` inline tests): `src-za`, `memir`, `mach-{x86,a64,rv64,wasm}`, `mpk-x86`, `crypto-ct`, `epoch-lens`, `gpu-spirv`, `mmio-svd`, `rtic-srp`.
   - `bin/gift-verifier` (`std` CLI only, `#![forbid(unsafe_code)]`, `0` external deps, `0` inline tests): Standalone verifier entrypoint.
   - **TCB Panic-Freedom Gate**: All Wall 2 crates **MUST** enforce `#![deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable)]`, using zero-copy `SafeSliceCursor` bounds-checked decoding and strongly typed `#[repr(u8)]` enums instead of `const panic!`.
2. **Minimal Audited Zone C Unsafe Adapters (Quarantined Outside Wall 2)**:
   - `crates/gift-secret-mem`: Isolated OS memory-protection wrapper (`mmap`, `mprotect(PROT_NONE)` guard pages, `mlock`, `MADV_DONTDUMP`/`MADV_NOCORE`, `PR_SET_DUMPABLE=0`, `zeroize` volatile scrub + `SeqCst` compiler fence).
   - `crates/gift-ffi-bridge`: Isolated `extern "C" fn gift_host_call` boundary with pointer/length validation, `CapHandle` CSpace lookup, `std::panic::catch_unwind`, and sticky `poisoned` latch.
3. **Host OS Kernel & Hardware**: Correct enforcement of virtual memory isolation, `openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)`, `mlock`, `seccomp-bpf`, OS CSPRNG (`getrandom`), and CPU Data-Independent Timing (`DIT`/`DOITM`) where required by CT policy.
4. **Build Toolchain & Proof Kernel**: The Rust compiler (`rustc`/LLVM) building Wall 2 binaries (mitigated against trusting-trust attacks via Diverse Double-Compiling, `E-DDC-HASH-MISMATCH`) and the Lean 4 kernel (`propext`, `Classical.choice`, `Quot.sound`) auditing `T1` abstract models.

---

## 4. Wall 1 vs. Wall 2 Zero-Trust Architecture

Gift enforces a strict asymmetric trust boundary: **Wall 1 is completely untrusted by Wall 2**. Wall 1 may use audited external crates (`cranelift`, `egg`, `wasm-encoder`, `salsa`, `z3`/`cvc5`, `cap-std`, `hmac`, `sha2`, `blake3`, `httparse`) behind feature gates, whereas Wall 2 has **zero third-party dependencies** and **zero dependency edges from Wall 1**.

```mermaid
flowchart TB
    subgraph W1["Wall 1 — UNTRUSTED PRODUCER PLANE (giftc, Solvers, Optimizers, Runtime)"]
        SRC[".gift Source & gift.toml"]
        FE["Frontend & Type/Effect/Mem Checkers"]
        OPT["GPQ-SSA Optimizer & Codegen\n(Native ELF/Mach-O/PE, Wasm32, Rust-0)"]
        SOLVE["SMT Portfolio & GFC3 Emitter"]
        SRC --> FE --> OPT
        FE --> SOLVE
    end

    subgraph WIRE["FROZEN ZERO-TRUST WIRE BOUNDARY (Fail-Closed Parsing)"]
        ART["Compiled Artifact\n(artifact_sha256)"]
        CERT["GFC3-v1 Raw Certificate\n(vc_sha256, target_sha256)"]
    end

    OPT --> ART
    SOLVE --> CERT

    subgraph W2["Wall 2 — AIR-GAPPED TCB (0 External Deps, #![no_std] Libs, #![forbid(unsafe_code)])"]
        G1["Gate 1: gift-tcb-core\n(GFC3-v1 Proof & Anti-Vacuity)"]
        G2["Gate 2: src-za / memir\n(Zone A & IR Invariants)"]
        G3["Gate 3: mach-{x86,a64,rv64,wasm}\nmpk-x86 / crypto-ct / gpu-spirv"]
        G4["Gate 4: epoch-lens / mmio-svd / rtic-srp\n(Domain & Migration Seals)"]
        MUX["gift-verdict-mux\n(SealedGateReport + Unified artifact_sha256\n+ Distinct GateId + Fail-Closed Verdict)"]
        G1 --> MUX
        G2 --> MUX
        G3 --> MUX
        G4 --> MUX
    end

    CERT --> G1
    ART --> G1
    ART --> G2
    ART --> G3
    ART --> G4
    MUX --> OUT["OverallVerdict::Accepted | Rejected"]
```

### 4.1 Zero-Trust Invariants Across the Wall 1 / Wall 2 Seam

1. **No Self-Certification (`E-TCB-SELF-CERT`)**: `GateReport` construction is sealed (`SealedGateReport`); external callers and Wall 1 crates **MUST NOT** construct `Proven` receipts directly. All `verify_stub` functions returning `EvidenceLevel::Trust` are prohibited inside Wall 2 microkernels.
2. **Cross-Gate Artifact Binding (`E-MUX-EXT-MASK`)**: `VerdictMux::finalize` **MUST** verify that all 4 gates submitted distinct `GateId`s, valid domain-separation tags, and an identical `artifact_sha256` digest—preventing mix-and-match splicing of Gate 1–2 receipts from benign artifact $A$ with Gate 3–4 receipts from malicious artifact $B$.
3. **Fail-Closed Instruction & Bytecode Decoding**:
   - `gift-mk-mach-x86` **MUST** reject every unrecognized opcode regardless of `ct_mode` (no wildcard `_ => {}` 1-byte skip, preventing instruction-stream desynchronization and hidden `SYSCALL` smuggling).
   - `gift-mk-mpk-x86` **MUST** scan `.text` for rogue `SYSCALL (0F 05)`, `SYSENTER (0F 34)`, `INT (CD xx)`, and `WRMSR (0F 30)`, and enforce an exact 26-byte `ENDBR64 .. WRPKRU .. RDPKRU .. CMP(imm != 0) .. JNE -> UD2` trampoline (paired with host `seccomp-bpf` blocking `pkey_mprotect`/`rt_sigreturn` PKRU tampering).
   - `gift-mk-mach-wasm` **MUST** reject unbounded linear memories (`maximum: None`), reject non-deterministic `f32`/`f64` opcodes when `forbid_floats = true`, and validate control-stack depth (`<= 64`) and operand-stack balance (`<= 256`).
   - `gift-mk-crypto-ct` **MUST** decode real `.text.gift_ct` machine bytes into a basic-block CFG, track both register and stack-slot taint bitmaps via worklist fixpoint iteration, and enforce interprocedural `secret_param_mask` contracts.
4. **Honest Assurance Disclosure**: In `v0.2.0`, `gift-verifier --verify-gfc3` executes Gate 1 against `GFC3-v1` certificates; full end-to-end wiring of Gates 2–4 from `giftc` and `L2.5`/`L3` mechanical Rust extraction remain explicitly tracked in `OPEN_GAPS.md` and are never overstated.

---

## 5. STRIDE Threat Matrix & Engineering Mitigations

| Domain | STRIDE Threat | Concrete Attack Vector | Mandatory Normative Mitigation | Verification Gate |
| :--- | :--- | :--- | :--- | :--- |
| **Filesystem Sandbox** | Tampering / Info Disclosure | Concurrent symlink swap between `canonicalize()` and `File::open()` (TOCTOU), hardlink escape, or predictable temp-file DoS. | Handle-locked `CapFsHost` via `cap-std` (`openat2(RESOLVE_BENEATH \| RESOLVE_NO_SYMLINKS)`), `nlink == 1` check, 128-bit `getrandom` temp names with `O_CREAT \| O_EXCL \| O_NOFOLLOW`, `fdatasync`, `renameat`, `fsync(dirfd)`. | `RT-A01`, `RT-A02` |
| **Network & HTTP** | Spoofing / Tampering | Loopback/IMDS SSRF (`127.0.0.1`, `::ffff:127.0.0.1`, `169.254.169.254`), HTTP/1.1 CL.TE response smuggling, control-char header injection. | `NetPolicyGuard` validates resolved `SocketAddr` (including IPv4-mapped IPv6) against `(IpNet, PortRange)` allowlists; `StrictHttp11Parser` (`httparse`) rejects bare `\n\n`, control bytes, and duplicate/conflicting `Content-Length`/`Transfer-Encoding`. | `RT-A04`, `RT-A05` |
| **Cryptography & Secrets** | Info Disclosure | Non-cryptographic hash used as HMAC, hardcoded seal key, DSE stripping `black_box` zeroization, swap/core dump leakage, `0 - i64::MIN` trap oracle. | Audited `hmac` + `sha2` / `blake3` + `getrandom` ephemeral keys; `gift-secret-mem` (`mmap` + `PROT_NONE` guard pages + `mlock` + `MADV_DONTDUMP` + `PR_SET_DUMPABLE=0` + `zeroize` volatile scrub); branchless `>>>` reduction in `std/sys/crypto.gift` (`ct_word_eq`/`ct_tag_eq`/`ct_word_select`). | `RT-B01`, `RT-B02`, `RT-B03`, BINSEC/Rel, `dudect` (`\|t\| < 4.5`) |
| **FFI, Signals & Runtime** | Elevation of Privilege / DoS | Forged caller `cap_mask`, Rust panic unwinding across C-ABI (UB), `Secret` read over non-CT ABI, silent `Ok(0)` host-call stubs, fake scheduler fuel/time, arena generation overflow bricking. | `gift-ffi-bridge` (`extern "C"` + `CapHandle` CSpace lookup + `catch_unwind` + sticky `poisoned` latch + `AllocKind::Secret` denial); real `signal-hook`/`signalfd` shutdown thread with bounded `Condvar` drain; fail-closed `UpqVm::exec_std_host_call`; host-metered `VmStepper` fuel/clock; retire `u32::MAX` arena slots. | `RT-C01`–`RT-C05` |
| **Wall 2 TCB & Audit Log** | Repudiation / Elevation of Privilege | Splicing Gate receipts across artifacts, x86 decode desync smuggling `SYSCALL`, odd-node Merkle second-preimage collision (`[A,B,C]` vs `[A,B,C,C]`), `clear_audit_log()`, hardcoded `"HARDENED"` doctor output. | `SealedGateReport` + unified `artifact_sha256` in `VerdictMux`; fail-closed x86/MPK/Wasm/CT verifiers; RFC 6962 odd-node promotion in `compute_merkle_root`; append-only SHA-256 hash-chained audit log (remove `clear_audit_log()`); live kernel/TCB posture probing in `gift-ops doctor`. | `RT-D01`–`RT-D05` |
| **Native Emitters & Supply Chain** | Tampering | Mach-O trailing unsigned bytes, writable PE `.idata` / missing `GUARD_CF`, unverified CI dependencies, mutable release cache, fail-open `install.sh` skipping `cosign`, Tar-Slip extraction. | Strict `dataoff + datasize == len` in `macho64.rs` + `CS_RUNTIME`; read-only `.rdata` + `.pdata` + `GUARD_CF` in `pe64.rs`; CI `cargo deny check` + `cargo audit`; hermetic offline release images + `SOURCE_DATE_EPOCH` + `--remap-path-prefix` + SLSA v1.0 in-toto DSSE (`actions/attest-build-provenance`); fail-closed `install.sh` + pre-extraction Tar-Slip scan. | SLSA L4 CI gate, `cargo deny`, `cargo audit` |

---

## 6. Known Physical & Mathematical Hard Boundaries

No programming language or formal verifier can circumvent fundamental results of computability theory, distributed-systems theory, or semiconductor physics. Gift states these boundaries explicitly alongside its engineering mitigations:

| Hard Boundary | Theoretical / Physical Law | Practical Consequence in Gift | Concrete Mitigation |
| :--- | :--- | :--- | :--- |
| **Verification Completeness** | Rice's Theorem & Halting Problem (Turing 1936; Rice 1953) | No sound, terminating verifier can decide all behavioral properties or nonlinear arithmetic (`QF_NIA` / quantified formulas). | Deterministic `Op-Count`/`rlimit` budgets; fail-closed `Unknown` (`E-VER-TIMEOUT`, never silent `Proven`); interactive `decide` + MARCO MUS/MCS feedback; optional Lean 4 proof discharge. |
| **Static Alias Precision** | Landi's Alias Undecidability (Landi, LOPLAS 1992) | Exact interprocedural pointer/reference aliasing is undecidable in general. | Conservative `PlaceTrie` disjointness (`E-MEM-DISJOINT-FAIL`) and Perceus runtime `CowFallback`, projected transparently via LSP `inlayHint` and gated by `forbid_cow_clone` (`E-COST-COW-FORBIDDEN`). |
| **Type Inference Complexity** | Hindley-Milner `let`-Polymorphism is DEXPTIME-complete (Mairson, POPL 1990; Kfoury et al., POPL 1990) | Pathological deeply nested `let` chains can cause exponential type-scheme blowup. | Deterministic `type_ops` budget failing closed with `E-TYP-BUDGET-EXCEEDED`. |
| **Register Coloring Optimality** | Pre-colored / aliased graph coloring is NP-complete (Pereira & Palsberg, APLAS 2005) | $O(\|V\|+\|E\|)$ LexBFS-PEO exact coloring holds only on strict CSSA without ABI pre-coloring conflicts. | Verify `is_perfect_elimination_order`; fall back deterministically to George-Appel Iterated Register Coalescing (TOPLAS 1996). |
| **Distributed Coordination** | CAP Theorem (Gilbert & Lynch 2002), FLP Impossibility (Fischer et al. 1985), Two-Generals Problem | Non-monotone distributed state transitions cannot guarantee strong consistency without synchronous coordination (`>= 1 RTT`). | CALM monotonicity classifier (`E-CALM-NONMONOTONE-ZERO-RTT`) + bounded Escrow CRDTs for `0 RTT` local quotas + explicit `EpochBarrier` for non-monotone transitions. |
| **Hardware Timing & Microarchitecture** | CPU DIT/DOITM, Speculative Execution (Spectre/Meltdown), Physical Side Channels | Software branchless code cannot defend against speculative transient execution, electromagnetic/power DPA, or CPUs with data-dependent instruction latency unless hardware DIT is enabled. | Enforce `E-CT-NO-HW-DIT` under strict CT policies; explicitly classify transient execution and physical probing as out-of-scope non-goals (§7). |
| **Specification / Oracle Drift** | Formal Verification Gap | A proof checks conformance to a formal specification, not to unformalized human intent; `T1` abstract Lean models do not imply `T3` implementation refinement. | Strict `T0`/`T1`/`T2`/`T3` labeling, anti-vacuity (`REQ_ANTI_TAUT`), DST fault-injection testing, and transparent `OPEN_GAPS.md` tracking. |

---

## 7. Explicit Non-Goals

To maintain audit honesty, Gift explicitly declares the following threat classes **OUT OF SCOPE** of its language and Wall 2 TCB guarantees:

1. **Physical & Microarchitectural Side Channels**: Power analysis (SPA/DPA), electromagnetic emanations, fault injection (voltage/clock glitching, Rowhammer), and microarchitectural transient execution (Spectre v1/v2/v4, Meltdown, MDS, LVI) are not mitigated by Gift's software constant-time model.
2. **Compromised Host OS Kernel or Hypervisor**: If the host OS kernel, root user, or hypervisor is compromised, `mlock`, `MADV_DONTDUMP`, `openat2`, `seccomp-bpf`, and `PR_SET_DUMPABLE` cannot protect process memory or capability isolation.
3. **Unchecked Zone C Foreign Code**: Bugs, memory corruption, or data races occurring *inside* external C/C++/Rust libraries invoked across Zone C FFI cannot be prevented by Gift's type system; Gift confines its guarantee to the `gift-ffi-bridge` boundary (authorization, secret-slot isolation, and panic containment).
4. **End-to-End Certified Compilation (`T3` / `L3`) in `v0.2.0`**: Gift does not currently claim machine-checked semantic refinement from `.gift` source through `rustc`/Cranelift/LLVM to target machine code.
5. **Maliciously Accepted Capability Grants**: If an operator explicitly grants a package broad filesystem or network capabilities in `gift.toml` or runs `install.sh --insecure-skip-verify`, Gift enforces the granted policy faithfully and does not second-guess operator intent.

---

## 8. Vulnerability Reporting & Verification Posture

- **Coordinated Vulnerability Disclosure**: Report suspected security vulnerabilities privately following [SECURITY.md](../../SECURITY.md) rather than opening public issues.
- **Honest Runtime Posture Reporting**: `gift-ops doctor` **MUST** derive its security posture strictly from live runtime checks (`PR_SET_DUMPABLE == 0`, live `VerdictMux` 4-gate self-check, `mlock` capability probe, and SHA-256 KATs) and **MUST NOT** emit hardcoded `"HARDENED"` labels.
- **Fail-Closed Artifact Installation**: Release artifacts **MUST** be verified via Sigstore Cosign against SLSA v1.0 in-toto DSSE provenance in Rekor before execution. Missing verification tooling **MUST** abort installation fail-closed unless an operator explicitly passes `--insecure-skip-verify`.
