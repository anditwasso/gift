> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/domains/D09_TELECOM_NETWORKING_AND_STORAGE_ENGINES.md)

# Domain D09: Telecom, 5G/NFV, High-Speed Networking, OS/eBPF & Storage Engines

| Metadata | Normative Value |
| :--- | :--- |
| **Document ID** | `GIFT-DOMAIN-D09` |
| **Specification Baseline** | `Gift Core v1.0` (21-Keyword Frozen LL(1) Grammar, 3-Zone Selective Control, 4-Tier Wall 2 TCB) |
| **Normative Language** | RFC 2119 (`MUST`, `MUST NOT`, `REQUIRED`, `SHALL`, `SHOULD`, `MAY`) |
| **Language & TCB Delta** | **+0 Global Keywords**, **+0 Wall 2 Crates**, **+0 Wall 2 SLOC** (100% mapped onto existing primitives) |
| **Canonical Cross-References** | [`spec/00_CONSTITUTION_AND_BOUNDARIES.md`](../../spec/00_CONSTITUTION_AND_BOUNDARIES.md), [`spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md`](../../spec/01_LEXER_GRAMMAR_21WORD_AND_FMT.md), [`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`](../../spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md), [`spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md), [`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md), [`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md), [`docs/reference/RUST_2024_ZONE_PARTITION.md`](../reference/RUST_2024_ZONE_PARTITION.md) |
| **Domain & Constitutional Links** | [Domain Atlas (`D01`–`D10`)](README.md) · [`RFC-004`](../rfcs/RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md) · [`RFC-005`](../rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) · [`G29` Ten-Domain Diagram](../diagrams/mmd/G29_world_ten_industry_domains.mmd) |

## 1. Domain Scope & MECE Sub-Domain Architecture

Domain D09 governs latency-critical packet planes, durable storage engines, fault-tolerant consensus systems, and hardware-isolated kernel/VMM data paths. Every workload in this domain imposes hard invariants on memory ownership, bounded tail latency, crash durability, and fault containment.

To avoid overlapping abstractions or unverified trust gaps, Domain D09 partitions cleanly into four **mutually exclusive, collectively exhaustive (MECE)** sub-domains:

### 1.1 Line-Rate Packet Processing & Telecom Data Planes (L2–L7 Proxies, 5G UPF/NFV, DPDK/XDP/eBPF)

This sub-domain covers high-throughput network functions operating at 10–400 Gbps per host: L2/L3 forwarders, L4/L7 load balancers and proxies, 5G Core User Plane Functions (UPF, GTP-U encapsulation/decapsulation, PFCP session enforcement, QoS policing), and kernel-bypass or in-kernel packet filters (DPDK, AF_XDP, eBPF/XDP).

- **Zero-Copy Packet Planes**: Ingress frames arrive in pre-allocated, cache-line-aligned descriptor rings (`BufLease<S, N>` and non-escaping `FrozenView<T>`). Packet parsing and header rewriting execute in-place under MVS-2A uniqueness (`never: CowClone` / `within CowClone(0) { ... }`), preventing hidden heap allocations or payload copies on the hot path.
- **Bounded Loops & Zero-Panic Invariants**: Header chains (Ethernet, stacked 802.1Q VLANs, IPv4 options, IPv6 extension headers, GTP-U extensions, HTTP/2/QUIC frames) `MUST` traverse bounded fixed-step ranges or carry a strictly decreasing natural-number termination measure verified by Gate 0 (`gift-mk-src-za`). Division, modulo, and slice indexing `MUST` be statically guarded via `always`/`check` headroom predicates so zero panic paths (`core::panicking::*`) exist in Zone A.
- **Per-Core Cache-Line Hygiene**: Per-flow counters, token buckets, and routing tables `MUST` partition across cores via `Disjoint Fork-Join` (Octagon disjointness proof) and 64-byte/128-byte `CACHE_LINE_SIZE` alignment (`W-MEM-FALSE-SHARING` enforced fail-closed in strict profiles).
- **Cryptographic Control & User Planes**: TLS 1.3, IPsec, QUIC, and 5G NAS/UPF integrity/cipher keys `MUST` be typed as `Secret<T>` and routed exclusively to `.text.gift_ct` (`Direct x86_64-CT` / `AArch64-CT` / `RV64-CT`) under `Wall 2C v2` (`gift-mk-crypto-ct`, `G-CT-1..4`), never entering standard JIT/LLVM/Wasm lanes (`R-01`).

### 1.2 Storage Engines & Databases (Page-Aligned `O_DIRECT`/`io_uring`, WAL/B+Tree/LSM/MVCC)

This sub-domain covers embedded and distributed storage engines: transactional key-value stores, relational page managers, write-ahead logs (WAL), B+Trees, Log-Structured Merge-trees (LSM), and Multi-Version Concurrency Control (MVCC) snapshot engines.

- **Page-Aligned Zero-Copy DMA**: All block I/O uses `O_DIRECT` with 4096-byte page-aligned linear buffers (`BufLease<S, 4096>`) submitted over completion-based asynchronous rings (`io_uring` on Linux, `IOCP` on Windows). Buffer ownership transfers exclusively to the kernel during flight and returns only upon terminal CQE reclamation.
- **WAL-First & Crash-Consistency Discipline**: Page mutations `MUST` preserve write-ahead ordering (log sequence number `page_lsn <= flushed_wal_lsn` before dirty page eviction). B+Tree splits/merges, LSM compaction manifests, and MVCC visibility intervals (`xmin`/`xmax` or hybrid logical timestamps) are expressed as pure Zone A state transitions with explicit `always`/`keep`/`never` invariants.
- **Checksummed Page Frames & Torn-Write Recovery**: Every on-disk WAL record and 4096-byte page frame `MUST` carry an explicit integrity digest (CRC-32C or BLAKE3) validated at the `Untrusted<PageFrame>` ingress seam before Zone A interpretation. Torn writes (partial 512-byte sector flushes across a 4096-byte page boundary) are detected deterministically on recovery and repaired via double-write buffers or checksummed WAL redo/undo replay.

### 1.3 Consensus & Replication Engines (Raft, Paxos, Viewstamped Replication)

This sub-domain covers strongly consistent replicated state machines (RSM): Raft, Multi-Paxos, Viewstamped Replication (VR), and metadata coordination services.

- **Pure Deterministic State Machines**: Core consensus transitions (term/ballot monotonicity, vote uniqueness per term, log-matching prefix induction, quorum intersection `2 * ack_count > cluster_size`, commit-index monotonicity) execute in Zone A as total, deterministic functions with zero ambient clock reads and zero hidden I/O.
- **Deterministic Simulation Testing (DST) & Linearizability**: Zone B orchestrates replication RPCs, heartbeats, and persistent log writes inside serializable `CausalFrame` steps (`step: (CausalFrame, Event) -> (CausalFrame', [EffectCmd], Outcome4)`). Under `port Sim` with `DetRng` (`ChaCha12`) and `PCT-d` priority-bounded scheduling, Jepsen-grade fault injectors introduce symmetric/asymmetric network partitions, packet reordering, clock drift, and crash-restart cycles, validating linearizability and shrinking any violation via `ddmin_dst` into replayable `GFTREC01` (`*.gftr`) regressions.
- **Partial Synchrony & Bounded Leases**: Election timeouts, leader leases, and client request budgets `MUST` be scoped via `within` over monotonic clock ticks (never ambient wall clocks, `E-TIME-WALL-IN-DEADLINE`). Under Tier 2 `profile-distributed-ops`, monotone gossip/anti-entropy paths run coordination-free (CALM), while non-monotone consensus state transitions require explicit quorum barriers.

### 1.4 Kernel, VMM & Hypervisor Isolation (`gift-mk-mpk-x86`, Memory-Safe Drivers)

This sub-domain covers in-process hardware isolation for untrusted C/C++ networking/storage stacks, lightweight Virtual Machine Monitors (VMMs), virtio/VFIO device backends, and memory-safe hardware drivers.

- **Hardware-Enforced In-Process Isolation**: Native Zone C libraries (such as DPDK PMDs, legacy compression/codec libraries, or storage SDKs) default to Tier 0 `Wasm-Det` SFI isolation. When zero-copy line-rate performance mandates native execution, systems opt into Tier 1a `MPK+Seccomp` (x86-64 Intel/AMD PKU) audited by `tcb/gift-mk-mpk-x86` (Bit 11 in `mk_mask`) or Tier 1b CHERI hardware capabilities. ARM MTE / Apple EMTE is constitutionally restricted to defense-in-depth bug-finding only and `MUST NOT` be relied upon as an isolation boundary (`E-FFI-MTE-NOT-ISOLATION`).
- **Memory-Safe Device & Virtualization Drivers**: Virtio-net, virtio-blk, NVMe queue-pair drivers, and SR-IOV/VFIO controllers isolate register/MMIO access behind `profile-embedded` `port Mmio` (audited by `gift-mk-mmio-svd` against `gift.lock`-pinned SVD digests) and quarantine raw pointer/DMA descriptor-ring setup inside Zone C-FFI (`host_ffi_quarantine`) with mandatory `// SAFETY:` proofs and `Untrusted<T>` ingress wrapping.

## 2. Exact Mapping to Gift Core Primitives (`Zone A <: Zone B <: Zone C`)

Domain D09 obeys Gift's strict unidirectional dependency DAG (`Zone C -> Zone B -> Zone A`) and enforces **zero new global keywords** and **zero Wall 2 bloat**. Every sub-domain responsibility maps directly onto existing Gift v1.0 constructs:

| Sub-Domain | Zone A (`core_domain`, `#![no_std]`, `#![forbid(unsafe_code)]`, `Proven`) | Zone B (`app_workflow`, `#![forbid(unsafe_code)]`, `Proven` / `Dst`) | Zone C (`host_runtime` C-Safe + `host_ffi_quarantine` C-FFI, `Trust`) |
| :--- | :--- | :--- | :--- |
| **1. Line-Rate Packet Processing** | Zero-alloc L2–L7 & GTP-U header parsers, ACL/NAT/QoS policy evaluators, fixed-width checksums (`I64`/`U64`/`U32`/`U8`), headroom-guarded arithmetic, `never: CowClone` | Flow-table orchestration, `BufLease<S, N>` Rx/Tx batch rings, `Disjoint Fork-Join` RSS worker sharding, `within` per-packet latency/fuel budgets, `Outcome4` drop/forward/halt routing | DPDK (`rte_eth_rx_burst`/`tx_burst`), AF_XDP / eBPF map & ringbuf bridges, NIC hardware offload adapters, `Untrusted<RawFrame>` ingress seam, Panic Firewall |
| **2. Storage Engines & Databases** | B+Tree node split/merge/key-order invariants, LSM compaction merge predicates, MVCC snapshot visibility rules, WAL record framing & page-header checksum verification | Page-aligned `BufLease<S, 4096>` `io_uring` submission/completion loops (`Tier L-Adj`), `Ring_Wal` (`NoCancelRegion`) vs. `Ring_Biz` split, `OrphanDmaTable` cancel drain, crash-consistency DST (`port Sim`) | Linux `io_uring` / Windows `IOCP` raw-fd rings, POSIX `O_DIRECT` / `fdatasync` / `fsync` syscalls, NVMe SPDK/passthru FFI bridges, aligned DMA slab allocator |
| **3. Consensus & Replication** | Raft/Paxos/VR state-machine step transitions, term/ballot & commit-index monotonicity, quorum intersection (`2 * votes > n`), log-matching induction predicates | `CausalFrame` step loop, `within` election/heartbeat/lease deadlines, `port Atomic` (`{Acquire, Release, AcqRel, SeqCst}`), Jepsen DST (`port Sim`, `PCT-d`, `GFTREC01`, `ddmin_dst`), `EpochLens` rolling upgrades | TCP/UDP/QUIC transport sockets, `SO_REUSEPORT` listeners, monotonic clock (`CLOCK_BOOTTIME` / `CLOCK_MONOTONIC`), `Untrusted<RpcPayload>` framing |
| **4. Kernel, VMM & Hypervisor** | Virtio/NVMe descriptor-ring state-machine invariants, MMIO register bitfield encoders, page-table permission lattice checks, capability attenuation rules | VMM vCPU/virtqueue orchestration (`Outcome4`), bounded device emulation loops, `SIGTERM` graceful flush & `SecretArena` zeroization sequencing | `MPK+Seccomp` (`WRPKRU` trampolines audited by `gift-mk-mpk-x86`), KVM/VFIO `ioctl` wrappers, `port Mmio` (`gift-mk-mmio-svd`), `host_ffi_quarantine` (`#![deny(unsafe_code)]`) |

### 2.1 Zone-Boundary Enforcement Rules for D09

1. **Zero-`usize` Wire Determinism**: Network packet offsets, page numbers, LSNs, and Raft log indices in Zone A and Zone B `MUST` use explicit fixed-width types (`U32`, `U64`, `I64`). Pointer-width `PtrInt` (`usize`/`isize`) is restricted exclusively to Zone C slice/FFI bridging (`T-02`).
2. **No Raw Atomics in Zone A**: Lock-free ring indices (`sq_head`/`sq_tail`, DPDK descriptor tails) `MUST` reside in Zone B behind `port Atomic` restricted to `{Acquire, Release, AcqRel, SeqCst}` (`E-MEM-ATOMIC-ZONE`, `E-MEM-ORDERING-ILLEGAL`). Bare `Relaxed` synchronization and `Consume` ordering are permanently prohibited.
3. **Mandatory Ingress Tainting**: Every byte buffer arriving from a NIC, AF_XDP socket, `io_uring` read completion, NVMe queue, or virtio ring `MUST` enter Zone B/A wrapped as `Untrusted<T>`. Zone A parsers consume `Untrusted<T>` via explicit bounds and checksum checks before producing validated domain types.
4. **Panic-Firewall Mode Selection**: High-speed host daemons `MUST` explicitly choose either `InProcessUnwindFirewall` (`panic = "unwind"`, `catch_unwind` confined solely to Zone C `run_panic_firewall`) or `OutOfProcessSandbox` (`panic = "abort"`, zero `catch_unwind`, C-FFI isolated in `Wasm-Det`/RLBox or separate OS processes) per `RUST_2024_ZONE_PARTITION.md` (`P0-1`).

## 3. Stress-Test & Zero-Keyword Gap Closure

Domain D09 stress-tests Gift Core v1.0 against three historically hard systems-engineering failure modes—asynchronous DMA cancellation, power-loss storage reordering, and eBPF-class kernel safety verification—without introducing a single new keyword or expanding the Wall 2 TCB.

### 3.1 Page-Aligned `BufLease<S, 4096>` Ownership Across `io_uring` Submission, Completion & Cancellation Orphan Drain

Completion-based asynchronous I/O (`io_uring` / `IOCP`) breaks stack-borrowed async models because cancelling a future while the kernel still holds a DMA pointer causes silent memory corruption (DMA use-after-free). Gift eliminates `Pin` and self-referential futures completely (`spec/03` §3) through the linear ($\Box_1$) type `BufLease<S, N>` parameterized by type-level state `S in {Idle, Submitted, Completed}` and static capacity `N` (`4096` for standard `O_DIRECT` storage pages).

#### Alignment & Ownership State Machine

1. **Page-Aligned Pool Allocation (Zone C)**: The Zone C `O_DIRECT` buffer pool allocates 4096-byte-aligned backing slabs (`align >= 4096`, `size % 4096 == 0`, compatible with 512B/4096B NVMe LBA formats) and hands out `BufLease<Idle, 4096>` tokens. Zone A/B enforces `offset % 4096 == 0` and `len == 4096` (or exact page multiples) via `always` contracts before submission.
2. **Exclusive Ownership Transfer on Submission (`Idle -> Submitted`)**: Calling `uring.submit_write(lease, lba)` consumes `BufLease<Idle, 4096>` by value and returns an `IoFlight<4096>` token carrying `BufLease<Submitted, 4096>`. During flight, user space holds zero pointers or slices into the backing page. Because `IoFlight<4096>` crosses an asynchronous kernel boundary, its effect row is statically locked to `Tier L-Adj`; attempting to hold an in-flight `IoFlight<4096>` inside a `Tier L-Strict` (`NoUnwind`) block fails closed at compile time (`E-MEM-DMA-TIER-VIOLATION`).
3. **Normal Completion (`Submitted -> Completed -> Idle`)**: Reaping the terminal CQE (verified to lack `IORING_CQE_F_MORE`) consumes `IoFlight<4096>` and yields `BufLease<Completed, 4096>` alongside the kernel byte count and status (`Outcome4`). The caller validates ingress data (if a read) and explicitly resets or returns the lease to `Idle`.
4. **Cancellation & Timeout Orphan Drain (`OrphanDmaTable`)**: If an enclosing `within` deadline expires or a `Fork-Join` sibling triggers `CANCEL`/`HALT`, the runtime `MUST NOT` deallocate or reuse the in-flight 4096-byte page. Instead, the `Tier L-Adj` LIFO compensation frame performs an $O(1)$ handoff:
   - Registers `(op_token, page_slab_id, alignment_meta)` in the runtime `OrphanDmaTable`.
   - Submits `IORING_OP_ASYNC_CANCEL` (or Windows `CancelIoEx`) for `op_token`.
   - Allows the cancelled Zone B task to unwind and exit deterministically without blocking on slow/wedged storage devices.
   - Only when the event loop later reaps the terminal CQE for `op_token` (confirming the kernel/DMA controller has relinquished all physical page references) does the runtime remove the entry from `OrphanDmaTable` and recycle the 4096-byte page back to the Perceus/slab pool.
5. **Graceful `SIGTERM` & `Ring_Wal` Immunity**: Per `spec/05` §5.3, business traffic runs on `Ring_Biz` while durability flushes run on a physically separate `Ring_Wal`. On `SIGTERM`, the signal coordinator halts new `Ring_Biz` ingress and drains cancellable flights via `OrphanDmaTable`, while `Ring_Wal` executes inside a `NoCancelRegion` until its final `fdatasync` CQE completes. Subsequent `_exit(0)` enters kernel `do_exit()`, which synchronously cancels and awaits all remaining in-flight `io_uring` DMA before reclaiming process page tables—guaranteeing zero DMA UAF even under `LEAK_ON_EXIT`.

### 3.2 Power-Loss Crash-Consistency Oracle (`fsync`/Barrier Ordering & Torn-Write Recovery)

Correctness of a storage engine depends not only on in-memory invariants, but on the set of states reachable after an instantaneous power cut at any instruction. Gift closes this gap with zero new syntax by modeling storage durability inside Zone B `port Sim` DST:

#### Mandatory Barrier Ordering Protocol

Every durable commit in a D09 storage engine `MUST` enforce a four-stage causal barrier sequence verified by Zone A LSN invariants and Zone B `port UringStorage`:

1. **Stage 1 — Checksummed WAL Frame Write**: Construct the WAL record with monotonic `lsn`, payload length, and CRC-32C/BLAKE3 checksum in a `BufLease<Idle, 4096>`, then submit via `Ring_Wal`.
2. **Stage 2 — WAL Durability Barrier (`IORING_OP_FSYNC`)**: Submit `fdatasync` (and parent-directory `fsync` whenever a new WAL segment file is created or renamed). A transaction `MUST NOT` acknowledge `Outcome4::Ok` to a client or advance `flushed_wal_lsn` until the terminal barrier CQE succeeds.
3. **Stage 3 — WAL-Gated Data Page Eviction**: Before any dirty B+Tree or LSM page is submitted for write-back, Zone A verifies the write-ahead precondition `always wal_ahead: page.lsn <= engine.flushed_wal_lsn`. Violations fail closed before any SQE is enqueued.
4. **Stage 4 — Checkpoint Manifest Atomic Swap**: After all dirty pages up to `checkpoint_lsn` pass their `fdatasync` barrier, write a new checksummed manifest file, `fsync` the manifest, execute atomic `rename`, and `fsync` the parent directory.

#### Adversarial Power-Loss Simulation Oracle (`port Sim`)

Under `port Sim`, the simulated block device maintains two distinct arrays: `volatile_cache` (pending writes since the last barrier) and `durable_media` (committed sectors). On every simulated power-loss event injected by `PCT-d` / `DetRng`:

- **Arbitrary Reordering**: Any subset of un-barriered `volatile_cache` blocks `MAY` be applied to `durable_media` in any order, while the remaining un-barriered blocks are discarded.
- **Torn 512-Byte Sector Writes**: Any in-flight 4096-byte page write not yet completed before power loss `MAY` persist an arbitrary prefix or subset of its eight 512-byte sectors (mixing old and new page bytes).
- **Recovery Oracle Verification**: The engine boots cold from `durable_media` alone, runs checksum validation and WAL redo/undo recovery, and asserts two properties: (a) **Prefix Linearizability**—the recovered database state equals an exact prefix of acknowledged commits with zero lost acknowledged transactions and zero partially applied transactions; and (b) **Structural Invariant Preservation**—all Zone A B+Tree/LSM/MVCC `always`/`keep` invariants hold on the recovered image. Any violation is deterministically shrunk by `ddmin_dst` and emitted as a `GFTREC01` (`*.gftr`) regression fixture.

### 3.3 eBPF-Equivalent Verifier Mapping to `gift-mk-src-za` + `gift-mk-memir`

The Linux eBPF verifier enforces strict static safety guarantees (bounded execution, memory/bounds safety, bounded stack, no kernel panics, leak-free references) so untrusted packet programs can execute safely at line rate. Gift provides an isomorphic—and cryptographically attested—verification guarantee using **only** its existing Wall 1 + Wall 2 micro-kernels (`gift-mk-src-za` Gate 0, `gift-mk-memir` Gate 2, `gift-tcb-core` Gate 1, and `gift-mk-mpk-x86` Gate 4), adding **zero** new Wall 2 crates and **zero** SLOC to the TCB:

| eBPF Verifier Safety Property | Gift Equivalent Mechanism (Wall 1 + Wall 2) | Exact TCB Enforcement Anchor & Rejection Reason |
| :--- | :--- | :--- |
| **1. DAG / Bounded Loop Termination** | Zone A forbids unbounded `loop`/`while` unless paired with a strictly decreasing natural-number measure (`decreases`); bounded `for` ranges only. | `gift-mk-src-za`: rejects `UnboundedLoopWithoutMeasure` and `NonDecreasingMeasure { site_id }` (`tcb/gift-mk-src-za/src/lib.rs`). |
| **2. Packet Bounds & No OOB Access** | `VerifiedRange` `i128` interval proofs + `GFC3-v1` Farkas/Octagon bounds checks (`always off + len <= pkt_len`); zero raw pointer arithmetic (`PtrInt !ZoneA`). | `gift-tcb-core` (`GFC3-v1` `FARKAS_I256` + `AntiTautologyWitness`) and `R-03` slice guards (`ArithFault`). |
| **3. Bounded Kernel Stack (`<= 512 B` eBPF / `<= 16 KiB` Zone A)** | Independent static call-graph DAG stack recomputation over local slots, register spills, and active borrows; rejects cyclic call graphs and tampered compiler claims. | `gift-mk-memir`: `verify_memir_with_frames` enforces `MAX_STACK_FRAME_BYTES` (`16_384` B hard ceiling; `<= 512` B eBPF profile enforced in Wall 1 budget), rejecting `StackFrameExceedsBound`, `TamperedStackFrameBound`, and `RecursiveCallCycle`. |
| **4. Zero Panics & Zero Div-by-Zero** | Forbids `panic`, `unwrap`, `expect`, `unreachable`, `todo`, and unguarded `/` or `%` operators in Zone A source. | `gift-mk-src-za`: independent raw UTF-8 lexer rejects `ForbiddenPanickingOrUnguardedDiv` and `ForbiddenUnsafe`. |
| **5. Reference & Socket/Map Leak Freedom** | Every linear $\Box_1$ resource (`BufLease`, socket/map ref) `MUST` have exact consumption count `== 1` across every CFG path. | `gift-mk-memir`: `check_linear_resources` rejects `LinearResourceLeak`, `LinearResourceDoubleUse`, and `UndeclaredLinearResource`. |
| **6. No Mutable Aliasing / Data Races** | MVS-2A uniqueness + Brandner 64-Loan NLL + zero `CowFallback` in Zone A; disjoint slice writes proven by Octagon domain. | `gift-mk-memir`: `check_borrows` rejects `MutableAliasing` and `ForbiddenCowFallback`; `gift-mk-src-za` rejects `ForbiddenHeapAlloc`. |
| **7. Helper / Map Capability Allowlisting** | Zone A forbids ambient I/O/network/FFI (`ForbiddenIoOrNetEffect`); Zone B/C access requires explicit first-order `port` declarations attenuated by `EffectManifest`. | `gift-mk-src-za`: rejects `ForbiddenIoOrNetEffect`; `gift-verdict-mux` validates `mk_mask` and `invoked_ext_mask` (`E-MUX-EXT-MASK`). |
| **8. In-Process Native Isolation (XDP/DPDK C PMDs)** | Hardware MPK (`PKEY_ZONE_A`) + `seccomp-bpf` + post-link `.text` gadget scan when running native C packet/storage drivers alongside verified code. | `gift-mk-mpk-x86` (Bit 11): rejects `RogueWrpkru`, `RogueXrstor`, `RogueSyscall`, `UnalignedTrampoline`, `MissingPkruCheck`, and `OverlappingTrampolines`. |

## 4. Canonical Idiomatic Gift v1.0 Code Blueprint

The blueprint below adheres strictly to the frozen **21-keyword LL(1) grammar** (`spec/01`), using zero `@` attributes, zero `;` semicolons, zero block comments, zero `unsafe`, and zero `usize`/`isize` types. It demonstrates a Zone A packet/page/consensus kernel composed with a Zone B `BufLease<Idle, 4096>` WAL barrier pipeline and Zone C `port` boundaries.

```gift
//! Domain D09 canonical blueprint: Zone A packet, storage-page, and Raft kernels
//! paired with Zone B page-aligned BufLease<Idle, 4096> WAL durability orchestration.

unit Bytes = U64
unit Micros = U64

type DropReason = | TruncatedFrame | BadVersion | BadChecksum | WalNotFlushed | StaleTerm

type GtpuHeader {
  #1 version: U8
  #2 msg_type: U8
  #3 payload_len: U32
  #4 teid: U32
} by Eq, Debug, Codec

type PageHeader {
  #1 page_id: U64
  #2 page_lsn: U64
  #3 key_count: U32
  #4 checksum_crc32c: U32
} by Eq, Debug, Codec

type RaftNode {
  #1 current_term: U64
  #2 commit_index: U64
  #3 last_log_index: U64
  #4 cluster_size: U32
} by Eq, Debug, Codec

/// Zone A: zero-alloc, bounded, panic-free GTP-U header admission check.
fn validate_gtpu_frame(raw_len: U32, hdr: GtpuHeader) -> Outcome4<GtpuHeader, DropReason> {
  always min_header: raw_len >= 8
  never header_overflow: hdr.payload_len > 65535
  check hdr.version == 1 else Outcome4.Fail(DropReason.BadVersion)
  check raw_len >= 8 + hdr.payload_len else Outcome4.Fail(DropReason.TruncatedFrame)
  keep bounded_payload: hdr.payload_len <= raw_len - 8
  Outcome4.Ok(hdr)
}

/// Zone A: WAL-before-page-flush invariant for 4096-byte B+Tree pages.
fn authorize_page_flush(
  page: PageHeader,
  flushed_wal_lsn: U64,
  computed_crc: U32
) -> Outcome4<PageHeader, DropReason> {
  always positive_keys: page.key_count <= 512
  check page.checksum_crc32c == computed_crc else Outcome4.Fail(DropReason.BadChecksum)
  check page.page_lsn <= flushed_wal_lsn else Outcome4.Fail(DropReason.WalNotFlushed)
  keep wal_ahead_invariant: page.page_lsn <= flushed_wal_lsn
  Outcome4.Ok(page)
}

/// Zone A: Raft commit-index advancement enforcing strict majority quorum and monotonicity.
fn advance_raft_commit(
  node: RaftNode,
  proposed_index: U64,
  ack_votes: U32
) -> Outcome4<RaftNode, DropReason> {
  always valid_cluster: node.cluster_size >= 1
  always bounded_proposal: proposed_index <= node.last_log_index
  check proposed_index >= node.commit_index else Outcome4.Fail(DropReason.StaleTerm)
  check ack_votes * 2 > node.cluster_size else Outcome4.Fail(DropReason.StaleTerm)
  bind next = RaftNode {
    current_term: node.current_term,
    commit_index: proposed_index,
    last_log_index: node.last_log_index,
    cluster_size: node.cluster_size
  }
  keep monotonic_commit: next.commit_index >= node.commit_index
  keep bounded_commit: next.commit_index <= next.last_log_index
  Outcome4.Ok(next)
}

/// Zone C boundary contract: page-aligned O_DIRECT io_uring storage port.
port UringStorage {
  fn submit_wal_page(
    lease: BufLease<Idle, 4096>,
    lba_offset: U64
  ) -> Outcome4<IoFlight<4096>, DropReason> by Io

  fn await_cqe(
    flight: IoFlight<4096>
  ) -> Outcome4<BufLease<Completed, 4096>, DropReason> by Io

  fn fsync_wal_barrier(
    wal_lsn: U64
  ) -> Outcome4<U64, DropReason> by Io

  fn recycle_page(
    lease: BufLease<Completed, 4096>
  ) -> BufLease<Idle, 4096>
}

/// Zone B: page-aligned WAL append and durability barrier under bounded deadline.
/// If `within 5000us` cancels while `flight` is active, Tier L-Adj registers the
/// in-flight 4096-byte page in `OrphanDmaTable` until the terminal CQE arrives.
fn commit_wal_page_durable(
  storage: UringStorage,
  lease: BufLease<Idle, 4096>,
  lba_offset: U64,
  wal_lsn: U64
) -> Outcome4<U64, DropReason> by Io {
  always page_aligned_offset: lba_offset % 4096 == 0
  within 5000us {
    bind flight = storage.submit_wal_page(lease, lba_offset)?
    bind completed = storage.await_cqe(flight)?
    bind _recycled = storage.recycle_page(completed)
    bind durable_lsn = storage.fsync_wal_barrier(wal_lsn)?
    keep durable_order: durable_lsn >= wal_lsn
    Outcome4.Ok(durable_lsn)
  }
}
```

> **Note on Zone Placement of `%`**: In `commit_wal_page_durable` (Zone B), the alignment precondition `lba_offset % 4096 == 0` is permitted with compile-time non-zero constant divisor `4096`. Inside Zone A pure kernels (`gift-mk-src-za`), raw `/` and `%` tokens are rejected lexically; bitmask alignment (`(lba_offset & 4095) == 0`) `MUST` be used in Zone A.

## 5. Crash-Consistency & Line-Rate Verification Matrix

| Sub-Domain & Property | Invariant / Failure Mode | Zone & Runtime Mechanism | Evidence Tier | Wall 2 Micro-Kernel / Gate | Target Budget / Envelope | Fail-Closed Action / Diagnostic |
| :--- | :--- | :--- | :---: | :--- | :--- | :--- |
| **Packet Plane: Loop Termination** | Malformed chained headers causing infinite packet loop (DoS) | Zone A bounded `for` / `decreases` measure | `Proven` (`L2`) | `gift-mk-src-za` (Gate 0) | `0` unbounded loops | Reject `UnboundedLoopWithoutMeasure` / `NonDecreasingMeasure` |
| **Packet Plane: Zero-Copy & Zero-Alloc** | Hidden `CowClone` or heap allocation on 100 Gbps Rx/Tx hot path | Zone A `never: CowClone` + MVS-2A `ReuseHit` | `Proven` (`L2`) | `gift-mk-src-za` + `gift-mk-memir` | `0` heap allocs, `0` `CowFallback` | Reject `E-MEM-PROMOTE-FORBIDDEN` / `ForbiddenCowFallback` |
| **Packet Plane: False Sharing** | Cross-core cache-line ping-pong on flow counters | Zone A/B `Disjoint Fork-Join` + 64B/128B alignment | `Proven` (`L2`) | Wall 1 Octagon + `liveness_layout` | `0` shared cache-line writes | Emit `W-MEM-FALSE-SHARING` (error in `--strict`) |
| **Packet Plane: Crypto Non-Interference** | Timing leak in TLS/IPsec/5G NAS MAC verification | Zone A `Secret<T>` -> `.text.gift_ct` (`R-01`) | `Proven` (`L2`) | `gift-mk-crypto-ct` (`Wall 2C v2`) | `0` secret branches/loads | Reject `E-CT-INDIRECT-CALL` / `E-CT-NO-HW-DIT` |
| **Storage: DMA UAF on Cancel** | Task timeout freeing `io_uring` buffer while kernel DMA active | Zone B `BufLease<S, 4096>` + `OrphanDmaTable` (`Tier L-Adj`) | `Proven` (`L2`) | `gift-mk-memir` (Gate 2) | `1` linear use per CFG path | Reject `E-MEM-DMA-TIER-VIOLATION` / `LinearResourceDoubleUse` |
| **Storage: WAL-Ahead Violation** | Dirty B+Tree page flushed before its WAL record is durable | Zone A `page.lsn <= flushed_wal_lsn` + `Ring_Wal` `NoCancelRegion` | `Proven` (`L2`) | `gift-tcb-core` (`GFC3-v1`) | `0` un-logged dirty flushes | Reject `E-VER-CONTRACT-VIOLATION` / `DropReason.WalNotFlushed` |
| **Storage: Torn Write & Reordering** | Power loss leaving half-written 4096B page or reordered sectors | Zone B `port Sim` adversarial cache + CRC-32C/BLAKE3 + WAL redo | `Dst` | `ddmin_dst` + `GFTREC01` (`*.gftr`) | 100% prefix linearizability | Fail CI gate; emit minimized `*.gftr` replay artifact |
| **Consensus: Quorum & Log Safety** | Split-brain dual leader or non-monotonic commit index | Zone A pure Raft/Paxos/VR transitions + `PCT-d` Jepsen DST | `Proven` (step) + `Dst` (cluster) | `gift-tcb-core` + `port Sim` | Depth `d >= 3` schedule coverage | Reject `E-VER-CONTRACT-VIOLATION`; shrink trace via `ddmin_dst` |
| **Kernel/VMM: Native FFI Containment** | Compromised C DPDK/NVMe driver corrupting Zone A or `Secret<T>` | Zone C Tier 1a `MPK+Seccomp` (or Tier 0 `Wasm-Det`) | `Proven` (gadget scan) + `Trust` (C code) | `gift-mk-mpk-x86` (Bit 11) | `0` rogue `WRPKRU`/`XRSTOR`/syscalls | Reject `RogueWrpkru` / `RogueXrstor` / `RogueSyscall` / `E-FFI-HW-FALLBACK-DENIED` |
| **Kernel/VMM: Stack Overflow** | Deep packet/driver call chain overflowing kernel/eBPF stack | Zone A static call-graph DAG stack recomputation | `Proven` (`L2`) | `gift-mk-memir` (`verify_memir_with_frames`) | `<= 16,384` B (Zone A) / `<= 512` B (eBPF) | Reject `StackFrameExceedsBound` / `TamperedStackFrameBound` |

## 6. Honest Residual Risk Boundary

In accordance with Gift's Proof-Tier Honesty Law (`spec/00` §6, §9 and `TRUST_BOUNDARY.md`), Domain D09 explicitly delineates what software verification guarantees from physical, hardware, and mathematical boundaries that software alone cannot eliminate:

1. **Storage Firmware Lies (Volatile Cache & Barrier Misreporting)**: Consumer SSDs, misconfigured RAID controllers, and virtualized hypervisor disks can acknowledge `fdatasync`, `FLUSHCACHE`, or NVMe `FUA` while holding dirty sectors in unbacked volatile DRAM. Neither `GFC3-v1` proofs nor `port Sim` crash oracles can prevent data loss when the storage hardware violates its own barrier contract. **Mitigation**: Combine end-to-end checksummed WAL/page recovery with enterprise power-loss-protected (PLP) NVMe drives and multi-node consensus replication across independent power/failure domains.
2. **Silent Media Bit-Rot & DRAM Bit Flips**: Post-write NAND charge decay, silent sector corruption, cosmic-ray single-event upsets, and DRAM Rowhammer flips occur beneath the ISA abstraction layer. **Mitigation**: Verify per-page CRC-32C/BLAKE3 checksums on every `Untrusted<PageFrame>` read, run periodic background scrubbers with replicated quorum read-repair, and deploy ECC DRAM on storage and consensus nodes.
3. **DMA, IOMMU, Kernel & Microarchitectural Root of Trust**: `BufLease<S, 4096>` and `OrphanDmaTable` eliminate userspace DMA use-after-free, and `gift-mk-mpk-x86` eliminates unauthorized `WRPKRU`/`XRSTOR`/syscall gadgets in `.text`, but a compromised NIC/NVMe firmware, misconfigured hardware IOMMU (VT-d / AMD-Vi), buggy OS kernel, or shared-core transient-execution side channel (Spectre, MDS, L1TF) sits outside the software proof boundary. **Mitigation**: Enforce mandatory hardware IOMMU isolation for DPDK/VFIO queues, pair MPK with strict `seccomp-bpf` filters, and delegate root cryptographic keys to external hardware boundaries (`SecretSink` / HSM / enclaves).
4. **Distributed Impossibilities (CAP, FLP, Two Generals) & Bounded DST Coverage**: Linearizable consensus engines (`Raft`/`Paxos`/`VR`) remain subject to CAP—minority partitions `MUST` sacrifice availability rather than violate safety—and rely on partial synchrony (`within` bounded deadlines) to circumvent FLP. Furthermore, `PCT-d` and Jepsen-style DST yield `Dst` evidence over explored schedules and fault models, never `Proven` universal liveness over unbounded asynchronous executions; `gift-verdict-mux` preserves this distinction without proof laundering (`Proven > Dst > Trust`).
5. **L1/L2 Verification vs. L3 Certified Compilation**: Current formal assurance covers Level 1 Lean 4 abstract models (`0 sorry`, `0` custom axioms) and Level 2 independent Wall 2 micro-kernel checks (`gift-tcb-core`, `gift-mk-src-za`, `gift-mk-memir`, `gift-mk-mpk-x86`, `gift-verdict-mux`). Full Level 3 mechanical extraction and machine-checked translation validation from `.gift` source to emitted native machine code is not yet claimed and remains tracked in [`OPEN_GAPS.md`](../../OPEN_GAPS.md).
