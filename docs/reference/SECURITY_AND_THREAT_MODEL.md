> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/SECURITY_AND_THREAT_MODEL.md)

# Gift Security Architecture & Threat Model Reference

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-REF-SECURITY-THREAT-MODEL-2026` |
| **Status** | Authoritative Security Reference (`Gift Core v1.0` / `v0.2.0` Workspace Alignment) |
| **Design Benchmarks** | seL4 (minimal unbypassable TCB & monotonic CSpace revocation), Wasmtime / `cap-std` (handle-locked filesystem sandboxing & bounded deterministic execution), NIST FIPS 203 / 204 (post-quantum cryptography), SLSA v1.0 Level 4 + Sigstore (hermetic reproducible builds) |
| **Normative Conventions** | `MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, `MAY` per RFC 2119 and RFC 8174 |
| **Authoritative Cross-References** | [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) · [`OPEN_GAPS.md`](../../OPEN_GAPS.md) · [`ARCHITECTURE.md`](../../ARCHITECTURE.md) · [`D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md`](../domains/D03_CRYPTOGRAPHY_SECURITY_AND_LANGSEC.md) · [`D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md`](../domains/D08_HEALTHCARE_MEDTECH_AND_LIFE_SCIENCES.md) · [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) · [`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) |

## 1. Protected Assets, Adversary Model, and Minimal Roots of Trust

### 1.1 Protected Security Assets

1. **Verdict Integrity (Wall 2 Assurance)**: An untrusted compiler or malicious artifact `MUST NOT` obtain `OverallVerdict::Accepted` from `gift-verifier` without genuinely satisfying all required verification gates cryptographically bound to a single `artifact_sha256`.
2. **Cryptographic Secrecy (`CryptoSecret` / `SecretArena`)**: Cryptographic keys and secret material `MUST NOT` leak via heap/swap dumps, core files, non-constant-time branches, secret-indexed memory accesses, variable-latency instructions, overflow trap oracles, or unauthenticated FFI reads, and `MUST` be deterministically zeroized against Dead-Store Elimination (DSE) on deallocation or shutdown.
3. **Regulated Privacy & Purpose Integrity (`PrivacyPhi`)**: Protected health information (PHI) and personally identifiable information (PII) `MUST NOT` bypass consent/audit gates or leak into unredacted logs, traces, or wire egress, while remaining free to use normal clinical branching, division, and encrypted persistence without false constant-time rejection.
4. **Host Capability Containment**: Guest code executing in Zone A/B `MUST NOT` escalate its attenuated `CapabilityPolicy`, traverse symlinks or hardlinks outside its directory handle, reach unauthorized loopback/private/metadata network endpoints, or corrupt host memory across C-ABI boundaries.
5. **Deterministic Availability & Supply-Chain Provenance**: Untrusted inputs (`GFC3-v1` certificates, HTTP responses, caches, scheduled tasks, generational arenas) `MUST NOT` trigger unbounded memory growth, stack overflow, arena bricking, or TCB panics, and published artifacts `MUST` be verifiable fail-closed against hermetic build provenance and 6-way Diverse Double-Compiling (DDC).

### 1.2 Threat Actors

| ID | Adversary Class | Assumed Capabilities | Primary Target Surface |
| :---: | :--- | :--- | :--- |
| **A1** | **Compromised or Buggy Wall 1 Compiler** | Full control over `giftc`, optimizers, SMT solvers, and codegen. Can emit malformed `GFC3-v1` streams, forged proof steps, spliced gate receipts, unbounded Wasm memory, rogue `SYSCALL` opcodes, or miscompiled machine code. | Wall 2 (`gift-tcb-core`, `gift-verdict-mux`, 12 `tcb/gift-mk-*` microkernels) |
| **A2** | **Malicious Guest or Dependency Package** | Arbitrary `.gift` source in a dependency or Zone B/C module; attempts capability escalation, fuel/memory/cache exhaustion, lock poisoning via panics, or self-reported scheduler spoofing. | `gift-typeck`, `gift-runtime`, `OsKernelHost`, `StructuredScheduler`, `mvs_pkg` |
| **A3** | **Concurrent Local OS / Network Adversary** | Concurrent symlink/hardlink TOCTOU races within writable subtrees, hostile HTTP/1.1 CL.TE smuggling responses, DNS rebinding, and loopback/IMDS SSRF probing. | `os_runtime`, `std_host_bridge`, `NetPolicyGuard`, `StrictHttp11Parser` |
| **A4** | **Software Side-Channel Observer** | Observes execution timing, program-counter traces, cache-line access patterns, and runtime trap/error oracles on shared CPU cores. *(Physical EM/power DPA and microarchitectural transient execution sit outside software proof scope; see §7.)* | `.text.gift_ct`, `std/sys/crypto.gift`, `gift-mk-crypto-ct`, `SecretArena` |
| **A5** | **Supply-Chain & Release-Pipeline Adversary** | Attempts CI cache poisoning, malicious transitive crate injection, release tarball tampering (Tar-Slip), or installer signature downgrade when `cosign` is absent. | `Cargo.lock`, `GFCAS2-Pkg`, release workflows, `gift-ops` |

### 1.3 Minimal Roots of Trust (Dual-Wall TCB)

- **Wall 2 Isolated Verification TCB (15 crates, `0` external dependencies, hard SLOC ceiling `<= 8,020` post-`rustfmt`)**: `crates/gift-tcb-core` (`<= 2,000` SLOC, `#![no_std]`, `#![forbid(unsafe_code)]`), `tcb/gift-verdict-mux` (`<= 220` SLOC, `#![no_std]`, `#![forbid(unsafe_code)]`), 12 domain microkernels `tcb/gift-mk-*` (`<= 450` SLOC each / `<= 5,400` combined, `#![no_std]`, `#![forbid(unsafe_code)]`), and standalone CLI `bin/gift-verifier` (`<= 400` SLOC, `#![forbid(unsafe_code)]`). Wall 2 crates `MUST` enforce panic-freedom (`clippy::indexing_slicing`, `unwrap_used`, `expect_used`, `panic`, `unreachable` denied) and contain `0` inline `#[cfg(test)]` lines in `src/`.
- **Quarantined L0 Unsafe Adapters (Strictly Outside Wall 2)**: `crates/gift-secret-mem` (OS page protection and volatile zeroization) and `crates/gift-ffi-bridge` (`extern "C"` boundary, pointer validation, and panic firewall).
- **Host OS Kernel, Hardware & Proof Kernel**: OS virtual memory, `openat2`, `mlock`, `seccomp-bpf`, `getrandom`, CPU Data-Independent Timing (`DIT`/`DOITM`), and the Lean 4 kernel (`propext`, `Classical.choice`, `Quot.sound`).

## 2. Six-Layer MECE Runtime Defense-in-Depth Stack

To eliminate overlapping host facades, split secret arenas, and silent capability escalation across runtime components, `crates/gift-runtime` and its two quarantined L0 adapters form a strict acyclic six-layer defense-in-depth stack. Each layer owns an exclusive responsibility with zero duplicated physical OS, arena, secret, or scheduler instances.

```text
+------------------------------------------------------------------------------+
| L5: Verification & Chaos Harness (TestOnly Domain: SimHost / Jepsen / Oracle)|
|     VirtualClock, 4-Axis 12-Fault Injection, Incomplete-Op Linearizability   |
+--------------------------------------+---------------------------------------+
                                       | (test domain only; banned in prod)
+--------------------------------------v---------------------------------------+
| L4: Execution & ABI Frontends (`UpqVm` + `NativeHostRuntime`)                |
|     Host-Metered `VmStepper`, Frozen `ArithFault (0x0010..0x0015) -> HALT`,  |
|     CDT Cascading `CapHandle` CSpace, `GFABI1` / `Outcome4` / `GFPORT1`      |
+--------------------------------------+---------------------------------------+
                                       | shared `&HostKernel` + `StdHostBridge`
+--------------------------------------v---------------------------------------+
| L3: High-Level `std.*` Service Bridge (`StdHostBridge`)                      |
|     Strict RFC 9112 HTTP/1.1, Bounded WAL `TxStore`, O(log N) RateLimiter,   |
|     58 `std.*` Modules Classified by 3-Way `DstClass` (Pure/SimMocked/NonDet)|
+--------------------------------------+---------------------------------------+
                                       | delegates ALL OS/Arena/Secret ops
+--------------------------------------v---------------------------------------+
| L2: Unified Capability & OS Sandbox (`OsKernelHost` + `CapabilityPolicy`)    |
|     Monotonic `B^5 -> 13-bit CapSet -> Policy -> CapHandle`, `cap-std` Dir,  |
|     6-Class IPv4/IPv6 SSRF Guard, Append-Only SHA-256 Hash-Chained Audit Log |
+--------------------------------------+---------------------------------------+
                                       |
+--------------------------------------v---------------------------------------+
| L1: Core Resource Kernel (`#![forbid(unsafe_code)]`, Single Physical Owners) |
|     `GenerationalArena` (Non-Secret Only; Retires u32::MAX), `SecretArena`   |
|     (Sole Secret Owner; Per-Slot CT Readers), `StructuredScheduler`,         |
|     `SignalCoordinator` (`Ring_Biz`/`Ring_Wal` + `ForceRevoked`), `ChaCha12` |
+--------------------------------------+---------------------------------------+
                                       | sole audited `unsafe` boundary
+--------------------------------------v---------------------------------------+
| L0: Quarantined OS Primitives (`gift-secret-mem` & `gift-ffi-bridge`)        |
|     `mmap` + `PROT_NONE` Guard Pages + `mlock` + `MADV_DONTDUMP`/`WIPEONFORK`|
|     + Volatile `zeroize`; `extern "C"` Entry + `catch_unwind` + Poison Latch |
+------------------------------------------------------------------------------+
```

Per-layer ownership boundaries (see the authoritative layer topology in [`ARCHITECTURE.md`](../../ARCHITECTURE.md)):

- Layer `L0` (`crates/gift-secret-mem`, `crates/gift-ffi-bridge`): Audited OS memory protection (`mmap`, `PROT_NONE`, `mlock`, `MADV_DONTDUMP`, `MADV_WIPEONFORK`, `PR_SET_DUMPABLE=0`, volatile `zeroize`) and raw `extern "C" fn gift_host_call` / `__gift_rt_*` pointer validation, `catch_unwind`, and sticky `poisoned` latch. Forbidden: policy decisions, business logic, or Wall 2 TCB verification.
- Layer `L1` (`arena.rs`, `secret_arena.rs`, `async_sched.rs`, `signal_coord.rs`, `det_collections.rs`): Single physical owner of `GenerationalArena` (non-secret heap only, retiring exhausted `u32::MAX` generations), `SecretArena` (sole owner of all secret bytes with per-slot `AtomicUsize` CT-reader counts and `in_use` validation), `StructuredScheduler` (host-metered quanta + bounded `VecDeque` trace), `SignalCoordinator` (`signal-hook`/`signalfd` + `Ring_Biz`/`Ring_Wal` + `ForceRevoked` timeout), and unbiased `ChaCha12` `DetRng`. Forbidden: OS filesystem/network/env/process syscalls, `std.*` protocol parsing, and any `unsafe` code (`#![forbid(unsafe_code)]`).
- Layer `L2` (`os_runtime.rs`, `std_registry.rs`): Sole owner of the Unified Capability Lattice (`CapabilityPolicy` + monotonic `attenuate()`), `cap-std` dirfd filesystem sandbox, 6-class IPv4/IPv6 SSRF guard, `Env`/`Process`/`Clock` policies, and append-only SHA-256 hash-chained audit log. Forbidden: `UpqVm` execution, HTTP/SQL/cache/rate-limit protocol state, and exposing `clear_audit_log()`.
- Layer `L3` (`std_host_bridge.rs`): Stateful `std.*` drivers (`http`, `tls`, `sql`, `tx`, `outbox`, `cache`, `ratelimit`, `observe`, `crypto`, `secret`, `async_io`, `ai`) delegating all OS/Arena/Secret/Scheduler calls to L1+L2; fail-closed `getrandom` sealing; `httparse` RFC 9112 anti-smuggling; 3-way `DstClass` (`PureDet`, `SimMockedDet`, `NonDetExternal`). Forbidden: duplicating `OsKernelHost`/`Arena`/`Scheduler` ownership or exposing `os_host_mut()` / `arena_mut()`.
- Layer `L4` (`vm.rs`, `c_abi.rs`): Two peer frontends over the shared L1–L3 kernel: `UpqVm` (`VmStepper` preemptive fuel/cancel, frozen `ArithFault 0x0010..0x0015 -> Outcome4.HALT`, bounded `stdout`/`aggregates`, fail-closed `eff_idx`) and `NativeHostRuntime` (CDT cascading `CapHandle` CSpace, `GFABI1`/`Outcome4`/`GFPORT1`/`BudgetEntryV1`). Forbidden: trusting caller-supplied `cap_mask` or mapping arithmetic traps to retryable `Fail`.
- Layer `L5` (`dst_runtime.rs`, `jepsen_linearizability.rs`, `diff_oracle.rs`): Shared `VirtualClock`, 4-axis 12-fault injection (`NetFault`, `DiskFault`, `NodeFault`, `ClockFault`), incomplete-op linearizability (`return_time: Option<u64>`), and 3-way trap/cost-aware differential oracle (`GFTREC01` 32B+48B BLAKE3). Forbidden: linking into production OS execution paths outside the `TestOnly` compile domain.

## 3. The Dual Taint Lattice (`CryptoSecret` vs. `PrivacyPhi` vs. `Untrusted` vs. `Clean`)

Gift separates **confidentiality/constant-time enforcement**, **regulated privacy/purpose limitation**, and **ingress integrity** into orthogonal information-flow classes so clinical, financial, and enterprise workflows never suffer false constant-time rejections while cryptographic keys retain strict non-interference.

$$\mathcal{L}_{\text{sec}} = \mathcal{L}_{\text{CT}} \times \mathcal{L}_{\text{PHI}} \times \mathcal{L}_{\text{Integrity}}$$

The four orthogonal sensitivity classes (canonical boundary table in [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)):

- Class `CryptoSecret` (`Secret<T>` via `std.secret` + `pc_secret` + `.text.gift_ct`): Defends against timing, cache-index, variable-latency, and memory-remnant extraction of cryptographic keys. Branching/division is **forbidden** (`gift-mk-crypto-ct` `G-CT-1..4` rejects secret-tainted branches, memory addresses, `Div`/`Rem`/`Fdiv`); `GSP2`/`GFTREC01` persistence is **forbidden** (`!Persisted`, `E-SEC-EXPOSE-CPS`, `E-SEC-PC-PERSIST`); raw logging/egress is **forbidden** (`E-SEC-FORBIDDEN-IMPL`, `E-ABI-SECRET-EXPORT`, `E-OBS-SECRET-LEAK`). Transition: scoped `.expose_scoped` inside `.text.gift_ct` + `SecretArena` CT-reader quiesce and volatile zeroization.
- Class `PrivacyPhi` (`Phi<T, Purpose>` via `private(_)` `_payload` + omitted raw `Codec` + redacted `Debug`): Defends against unauthorized disclosure, unredacted logging, purpose creep, and unaudited PHI/PII access. Branching/division is **allowed** (clinical conditionals, dosing arithmetic, and cohort checks run without triggering `G-CT`); persistence is **allowed via controlled boundary** (encrypted-at-rest `GSP2` payloads with per-subject DEK and redacted hash references in `GFTREC01`); raw logging/egress is **blocked by default** (`E-VIS-PRIVATE-FIELD`, `E-CAP-NO-CODEC`). Transition: explicit Zone B combinator (`by ConsentPort, AuditPort`) validating live `ConsentProof`, appending a redacted `GFTREC01` audit frame, and projecting minimum-necessary fields or `k`-anonymized cohorts (`min_class >= k`).
- Class `Untrusted` (`Untrusted<T>`, Zone C ingress wrapper, Gate 6): Defends against injection, parser differentials, shotgun parsing, integer/length spoofing, and malformed wire frames. Branching/division is allowed only inside a bounded LangSec validator/recognizer; direct Zone A persistence and ingress are **blocked** (`E-ZONE-BOUNDARY`) until validated. Transition: single-pass Zone A/B total recognizer (`validate` / bounded `std.cbor`/`std.json`) enforcing `MAX_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`, and domain contracts promotes values to `Clean`.
- Class `Clean` (validated nominal Zone A/B domain values such as `Decimal<S>`, SI `unit`, and bounded types): Defends against domain invariant violations and arithmetic overflow. Branching/division (checked fixed-width arithmetic + `VerifiedRange` narrowing), persistence (`Persisted(T) => Codec(T) && Send(T)`), and wire egress (explicit `by Codec` and `#N` wire tags) are **allowed**. Transition: enters Zone A kernels directly with `always`/`keep`/`never` contracts verified via Wall 2 `GFC3-v1`.

**Zero-Keyword & Zero-Wall-2-Bloat Property**: Separating `PrivacyPhi` from `CryptoSecret` adds `0` global keywords and `0` SLOC to Wall 2. `CryptoSecret` uses existing `Secret<T>` and `gift-mk-crypto-ct`; `PrivacyPhi` uses existing `_`-prefixed `private(_)` encapsulation, omitted `by Codec`, and statically checked `by` effect rows; `Untrusted` uses the existing Zone C ingress gate.

## 4. `OsRuntime` Capability Bitmask and Host Isolation Invariants

### 4.1 Complete Orthogonal `OsRuntime` Capability Bitmask

Every authority in Gift projects monotonically along a single lossless chain: compile-time 5-axis negative lattice `B^5` -> module 13-bit `CapSet` -> runtime `CapabilityPolicy` -> host-issued CSpace `CapHandle`. Because read/write, monotonic/wall clock, and loopback/egress authorities occupy **distinct orthogonal bits**, round-trip conversions can never silently escalate privileges.

| Bit | Capability Flag | Scope & Default Posture (Deny-by-Default) | Scoped Policy Constraint (`CapabilityPolicy`) |
| :-: | :--- | :--- | :--- |
| `0` | **`FsRead`** | Read-only access to files beneath the pinned root directory handle | `fs_read_prefixes: BTreeSet<NormalizedRelPath>` + `max_file_bytes` |
| `1` | **`FsWrite`** | Atomic create/write/rename beneath the pinned root directory handle (never implied by `FsRead`) | `fs_write_prefixes: BTreeSet<NormalizedRelPath>` + `max_file_bytes` |
| `2` | **`NetLoopback`** | Localhost TCP/UDP sockets (`127.0.0.0/8`, `::1/128`) only | Explicit `allow_loopback` + exact `(IpAddr, PortRange)` allowlist |
| `3` | **`NetEgress`** | Outbound/external network sockets (`std.net`, `std.http`, `std.tls`) | Explicit `(IpNet, PortRange)` allowlist after post-resolve `classify_ip()` |
| `4` | **`ClockMono`** | Monotonic / boot-time clocks (`CLOCK_MONOTONIC`, `CLOCK_BOOTTIME`) for leases and deadlines | Deterministic virtual clock under `SimHost`; never implies `ClockWall` |
| `5` | **`ClockWall`** | Civil wall-clock timestamps (`std.time`, `std.cron`, UUIDv7) | Prohibited in deterministic deadline contexts (`E-TIME-WALL-IN-DEADLINE`) |
| `6` | **`Env`** | Read-only access to explicitly allowlisted process environment variables (`std.env`, `std.flags`) | `env_allow_keys: BTreeSet<String>` (deny-by-default; never exposes full `environ`) |
| `7` | **`Process`** | Controlled child process spawning (`std.process`) | `subproc_allow_bins: BTreeSet<NormalizedRelPath>`, mandatory `env_clear()`, `RLIMIT_*`, no shell (`execve` only) |
| `8` | **`Stdio`** | Standard streams (`stdin`/`stdout`/`stderr`, `std.io`) | Separate from `FsRead`/`FsWrite`; bounded `stdout` byte quota |
| `9` | **`Signal`** | OS termination/quiesce signal coordination (`std.signal`) | Separate from `Env`; wired exclusively to `SignalCoordinator` |
| `10` | **`Ffi`** | Sandboxed foreign/Wasm/MMIO host boundary (`std.wasm`, `std.mmio`, Zone C ports) | Subject to FFI isolation ladder (`Wasm-Det`/`RLBox` -> `MPK+Seccomp`/`CHERI` -> `IsolatedPool`/`trusted_native.lock`) |
| `11` | **`Ai`** | External AI/LLM inference ports (`std.ai`) | `ai_allow_models: BTreeSet<String>`; outputs wrapped in `Untrusted<AgentProposal>` |
| `12` | **`Entropy`** | OS cryptographic randomness (`getrandom`, `port CryptoRng`) | Zone B/C only; banned in Zone A |

### 4.2 SSRF, Symlink/Hardlink TOCTOU, and Audit-Log Invariants

1. **Complete 6-Class MECE IPv4/IPv6 SSRF Classifier**: Before any socket `connect` or `bind` (including `tcp_bind_loopback`), `NetPolicyGuard` normalizes IPv4-mapped IPv6 (`::ffff:0:0/96`) and NAT64 (`64:ff9b::/96`) addresses and partitions every resolved `IpAddr` into exactly one of six mutually exclusive classes:
   - **Class 1 (Unspecified)**: `0.0.0.0/8`, `::/128` -> **DENY**.
   - **Class 2 (Loopback)**: `127.0.0.0/8`, `::1/128` -> **DENY** unless `NetLoopback` + explicit address/port rule.
   - **Class 3 (Link-Local / Cloud IMDS)**: `169.254.0.0/16`, `fe80::/10` -> **DENY** unconditionally.
   - **Class 4 (Private / Internal / CGNAT / ULA)**: `10.0.0.0/8`, `172.16.0.0/12`, `192.168.0.0/16`, `100.64.0.0/10`, `fc00::/7` -> **DENY** unless explicit CIDR allowlist under `NetEgress`.
   - **Class 5 (Multicast / Broadcast / Documentation / Reserved)**: `224.0.0.0/4`, `240.0.0.0/4`, `255.255.255.255/32`, `192.0.0.0/24`, `192.0.2.0/24`, `198.18.0.0/15`, `198.51.100.0/24`, `203.0.113.0/24`, `ff00::/8`, `2001:db8::/32`, `100::/64` -> **DENY**.
   - **Class 6 (Global Public Unicast)**: Complement of Classes 1–5 -> **DENY** unless `NetEgress` + matching `(IpNet, PortRange)` allowlist.
   - **HTTP/1.1 Anti-Smuggling (`RFC 9112`)**: `StrictHttp11Parser` (`httparse`) `MUST` require `\r\n\r\n` strictly (rejecting bare `\n\n`), reject all control bytes (`0x00..=0x20`, `0x7F`) in request paths, reject duplicate `Content-Length`, reject `Content-Length` + `Transfer-Encoding` coexistence, and enforce exact `body.len() == Content-Length`.
2. **Symlink & Hardlink TOCTOU Elimination**: Path-string `canonicalize()` followed by `File::open()` is forbidden. `OsKernelHost` operates strictly through handle-locked `cap-std::fs::Dir` (`openat2(RESOLVE_BENEATH | RESOLVE_NO_SYMLINKS)`), verifies `metadata.nlink() == 1` to block hardlink escapes outside the sandbox, generates temporary filenames using 128-bit `getrandom` nonces with `O_CREAT | O_EXCL | O_NOFOLLOW`, and commits atomically via `fdatasync`, `renameat`, and `fsync(dirfd)`.
3. **Tamper-Evident Append-Only Audit Log**: Every L2 capability check and OS operation appends an immutable `AuditEntry` chained via `SHA-256("GIFT-AUDIT-v1\0" || prev_hash || seq || elapsed_nanos || effect || decision || target || bytes)`. Any mutating `clear_audit_log()` API is strictly prohibited.

### 4.3 C-ABI Panic Firewall & Cascading CSpace Invariants

- **Quarantined `extern "C"` Entrypoint (`crates/gift-ffi-bridge`)**: All native/C/Cranelift/Wasm host calls cross `extern "C" fn gift_host_call` (plus `__gift_rt_*` symbols), validating pointer alignment, non-overlap, and `in_len`/`out_cap` bounds before entering Rust.
- **Unwind Containment & Sticky Poison Latch**: Every C-ABI entrypoint wraps execution in `std::panic::catch_unwind`; any caught panic sets a sticky atomic `poisoned` latch, redacts internal panic details, and returns a `ZERO-PAD-INVARIANT` 24-byte `Outcome4` (`tag = 3 (HALT)`, `pad0 = [0u8; 7]`). Subsequent calls against a poisoned runtime fail closed immediately (`RuntimePoisoned`).
- **Cascading CSpace Capability Revocation**: `CapSlot` records `{ generation: u32, granted_caps: CapSet, parent: Option<CapHandle>, active: bool }` with `O(1)` free-list allocation and `MAX_CAP_SLOTS` cap. Revoking a parent `CapHandle` recursively revokes every active descendant in its Capability Derivation Tree (CDT).
- **Secret Boundary Enforcement**: `NativeHostRuntime` `MUST NOT` expose `pub arena_mut()`. Both non-CT `ArenaReadI64` and `ArenaWriteI64` query slot classification directly and reject any `AllocKind::Secret` handle with `SecretBoundaryViolation` (`Outcome4.HALT`).

## 5. Post-Quantum Cryptography (FIPS 203 / FIPS 204) and Crypto-Agility

Gift adopts NIST-standardized post-quantum schemes exclusively through audited Zone C cryptographic wheels (`aws-lc-rs` / FIPS-validated `aws-lc-fips-sys` and `rustls` hybrid `X25519MLKEM768`) rather than custom in-house lattice implementations, while resolving the fundamental stack-budget tension between large PQC keys and Zone A's `16 KiB` (`MAX_STACK_FRAME_BYTES = 16_384`) Wall 2 ceiling (`gift-mk-memir`):

| Standard & Scheme | Public Key | Secret Key | Ciphertext / Signature | Working Matrix State | Zone Placement & Stack Strategy |
| :--- | ---: | ---: | ---: | ---: | :--- |
| **NIST FIPS 203 `ML-KEM-768`** | 1,184 B | 2,400 B | 1,088 B (ct) | ~8–12 KiB | Zone C wheel (`PqcKemPort`); secret key held in `SecretArena`, public key/ct in linear `BufLease`; Zone A holds 32 B `SecretSlot` + `Word256` digests (`< 2 KiB` stack) |
| **NIST FIPS 203 `ML-KEM-1024`** | 1,568 B | 3,168 B | 1,568 B (ct) | ~14–18 KiB (exceeds 16 KiB) | Zone C wheel (`PqcKemPort`) + `SecretArena` / `BufLease` indirection; zero raw key bytes on Zone A stack |
| **NIST FIPS 204 `ML-DSA-65`** | 1,952 B | 4,032 B | 3,309 B (sig) | ~35–48 KiB (3x 16 KiB) | Zone C wheel (`PqcSigPort`) + `SecretSink` (HSM/KMS/TEE) for long-lived root signing keys |
| **NIST FIPS 204 `ML-DSA-87`** | 2,592 B | 4,896 B | 4,627 B (sig) | ~56–72 KiB (4.5x 16 KiB) | Zone C wheel (`PqcSigPort`) + `SecretSink` (HSM/KMS/TEE) for CNSA 2.0 code-signing and release attestations |

- **Constant-Time Hybrid Combiner in Zone A**: After Zone C executes classical (`X25519`) and post-quantum (`ML-KEM-768/1024`) decapsulation, Zone A combines the two 32-byte shared secrets (`Word256`) using domain-separated hashing inside `.text.gift_ct` (`gift-mk-crypto-ct` audited), guaranteeing confidentiality if either classical ECDH or module-LWE holds.
- **Fail-Closed Crypto-Agility (`GFTAGL01`)**: Every persisted ciphertext, MAC, or signature envelope carries an immutable numeric `alg_id`, `key_epoch`, `sunset_epoch`, `payload_len`, and `trailing_bytes == 0` verified in Zone A before any Zone C cryptographic operation executes. Unknown algorithms, expired suites, or trailing bytes fail closed immediately.

## 6. Complete 7×6 MECE STRIDE Threat Matrix

| Domain | **S**poofing | **T**ampering | **R**epudiation | **I**nfo Disclosure | **D**enial of Service | **E**levation of Privilege |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1. `UpqVm` & Fuel/Trap** | Forged `fn_def_id` / `std.*` symbol -> exact signature lookup + `CapabilityPolicy` | Malformed `UpqNode`/`Phi`/`EffIdx` -> fail-closed `MalformedIr` | Missing step/effect trace -> `VmRunResult` + `GFTREC01` | Secret-dependent `0 - i64::MIN` trap -> branchless `>>>` CT reduction | Infinite loop, deep recursion, unbounded `stdout`/`aggregates` -> `max_steps`, `MAX_CALL_DEPTH`, byte caps | Unrecognized host call returning `Ok(0)` -> fail-closed `HostUnavailable` |
| **2. `OsRuntime` (FS/Net/Env/Proc)** | DNS rebinding, IPv4-mapped `::ffff:127.0.0.1` -> post-resolve 6-class `classify_ip()` | Symlink TOCTOU, hardlink (`nlink > 1`) -> `cap-std` `Dir` (`openat2`) + `nlink == 1` | `clear_audit_log()` erasure -> delete method + SHA-256 hash chain | Path/env leakage -> `fs_read_prefixes` + `env_allow_keys` allowlists | Predictable temp-file collision, huge file -> 128-bit `getrandom` + `max_file_bytes` | `FsRead -> AllowFs -> FsWrite` round-trip -> orthogonal 13-bit `CapSet` |
| **3. `StdHostBridge`** | Host-header spoofing -> strict `Host` & `SocketAddr` check | HTTP/1.1 CL.TE / bare `\n\n` smuggling -> `httparse` + reject dup `CL`/bare LF | Unlogged bypass via `os_host_mut()` -> delete `os_host_mut()` | Weak `/dev/urandom` fallback, unzeroed caller buffer -> fail-closed `getrandom` + `Zeroizing` | Unbounded `TxStore`, `BoundedCache` overhead, O(N) `RateLimiter` -> byte quotas + O(log N) eviction | Cross-tenant cache/rate-limit poisoning -> per-tenant key cap + `CapSet` |
| **4. C-ABI & `gift-ffi-bridge`** | Forged `CapHandle` / caller `cap_mask` -> host CSpace `(slot, gen)` lookup | Unaligned/null ptrs, non-zero `GFABI1` pad -> ptr check + `ZERO-PAD-INVARIANT` | Unattributed FFI calls -> `CapHandle` logged in L2 audit chain | Non-CT `ArenaReadI64` on `Secret`, panic message leak -> `SecretBoundaryViolation` + redacted `HALT` | Panic unwind UB, `cap_table` exhaustion -> `catch_unwind` + sticky `poisoned` + `MAX_CAP_SLOTS` | Orphan child handles after revoke, `arena_mut()` bypass -> CDT cascade revoke + delete `arena_mut()` |
| **5. `SecretArena` & `SignalCoordinator`** | Stale `SecretSlotId` -> generational handle + `in_use` check | Concurrent zeroize during CT read -> per-slot `AtomicUsize` readers | Missing shutdown audit -> `ShutdownReport` + `Ring_Wal` flush in `NoCancelRegion` | Swap, core dump, DSE, `fork()` -> `gift-secret-mem` (`mlock`, `MADV_DONTDUMP`, `WIPEONFORK`, `PROT_NONE`, `zeroize`) | Global reader starvation, mutex poison, `QuiescingCt` deadlock -> per-slot readers + poison recovery + `ForceRevoked` timeout | OS `SIGTERM` bypassing zeroization -> real `signal-hook`/`signalfd` thread |
| **6. `StructuredScheduler` & `GenerationalArena`** | Task spoofing `TaskId`/`NurseryId` -> host-minted opaque IDs | Self-reported `fuel_used=0` or `elapsed_ns=u64::MAX` -> host-metered `VmStepper` quanta | Unbounded/missing trace -> bounded `VecDeque` ring + `GFTREC01` | Cross-task state leak on panic -> `catch_unwind` -> `TaskOutcome::Halt` + nursery cancel | `u32::MAX` generation bricking, unbounded trace -> retire `u32::MAX` slots + bounded ring | Task escaping nursery cancel/deadline -> pre-poll + back-edge cancel check |
| **7. Wall 2 TCB & Supply Chain** | Forged `GateReport` / `Trust` stub -> `SealedGateReport` + zero stubs (`E-TCB-SELF-CERT`) | x86 decode desync, Mach-O trailing bytes, Tar-Slip -> fail-closed decoders + pre-extract scan | Hardcoded `"HARDENED"` doctor -> live `PR_SET_DUMPABLE` + 4-gate check | `.text.gift_ct` stack spill taint laundering -> CFG fixpoint + `stack_slot_taint` | Unbounded Wasm memory, TCB `[i]` panic -> `maximum: Some(...)` + `SafeSliceCursor` | Spliced `artifact_sha256`, fail-open installer -> unified mux digest + fail-closed `cosign` + 6-way DDC |

## 7. Honest Residual Risk Boundary and Explicit Non-Goals

In accordance with [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md) and [`OPEN_GAPS.md`](../../OPEN_GAPS.md), Gift separates verified controls, open engineering gaps, and irreducible mathematical or physical limits.

### 7.1 Open Engineering Boundaries (`v0.2.0` to `v1.0`)

- **Full Contract VC Lowering & Level 3 Extraction (`GAP-V3-01`, `GAP-V3-03`)**: Wall 2 (`gift-tcb-core`, 12 `tcb/gift-mk-*` microkernels, `gift-verdict-mux`) and `gift-verifier` are operational with zero external dependencies and automated T0 wire-constant parity against Lean 4 (`0 sorry`, `0` custom axioms). Full automated lowering of arbitrary `.gift` contracts through Gates 2–4 and mechanical Level 3 Rust-to-Lean extraction of compiler and verifier crates remain open engineering deliverables.
- **L0 Quarantined Crates & Live Production Ops (`GAP-V3-04`, `GAP-V1-01`, `GAP-V1-02`)**: Extracting `gift-secret-mem` and `gift-ffi-bridge`, wiring `cap-std` dirfd sandboxing and `signal-hook` into `gift-runtime`, connecting `gift-ops` (`pitr`, `ddc`, `sbom`, `publish`) to live KMS/HSM/persistent stores, and executing native macOS ARM64 / Windows x86-64 / bare-metal `dudect` runners remain tracked for `v0.3`–`v1.0`.

### 7.2 Irreducible Mathematical, Physical, and Operational Limits (Explicit Non-Goals)

1. **Physical and Microarchitectural Side Channels**: Software constant-time verification (`gift-mk-crypto-ct` + `BINSEC/Rel`) enforces architectural program-counter and memory-access non-interference; it does **not** eliminate speculative transient execution (Spectre v1/v2/v4, Meltdown, MDS, LVI), SMT sibling contention, DVFS throttling (Hertzbleed), Rowhammer/DRAM bit flips, or physical power/EM side channels (SPA/DPA). High-value private keys `MUST` reside inside dedicated HSM, KMS, or attested enclave boundaries (`SecretSink`).
2. **Compromised Host OS Kernel, Hypervisor, or Silicon**: If the host OS kernel, root account, hypervisor, CPU microcode, or TEE attestation root is compromised, `mlock`, `MADV_DONTDUMP`, `openat2`, `seccomp-bpf`, and `PR_SET_DUMPABLE` cannot protect process memory or capability isolation.
3. **Unchecked Zone C Foreign Library Internals**: Memory corruption or data races occurring *inside* external C/C++ libraries invoked across Zone C FFI cannot be prevented by Gift's type system; Gift confines its guarantee to the isolation tier (`Wasm-Det`/`RLBox` -> `MPK+Seccomp`/`CHERI` -> `IsolatedPool`), `Untrusted<T>` ingress quarantine, and `gift-ffi-bridge` panic containment.
4. **Decidability & Spec-to-Intent Gaps**: By Rice's Theorem, the Halting Problem, and Landi's alias undecidability, arbitrary nonlinear arithmetic (`QF_NIA`) and exact interprocedural aliasing cannot be decided automatically; deterministic solver budgets fail closed (`Unknown`) rather than laundering evidence. Formal verification proves `code |= spec`, never `spec |= human_intent`—operator-granted broad capabilities, misconfigured clinical/business rules, or under-constrained external ZK circuits remain outside compiler proof scope.
5. **Distributed Impossibilities (CAP / FLP / Two Generals)**: Non-monotone distributed state transitions (including external KMS key release or cross-replica tombstone compaction) cannot simultaneously achieve strong consistency and availability during network partitions; Gift fails closed on partition for CP operations and requires explicit reconciliation sagas for opaque external side effects.
