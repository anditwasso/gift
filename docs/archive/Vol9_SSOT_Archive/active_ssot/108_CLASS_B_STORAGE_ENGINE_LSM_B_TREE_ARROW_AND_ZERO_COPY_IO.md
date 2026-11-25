# 108. Class B Swappable Storage Engine: Direct-I/O `io_uring` `GSP2` Hybrid LSM/CoW B-Tree, Zero-Copy `GFCAS2` Arrow/Parquet OLAP, DBSP Incremental Views & Online `N-1/N+1` Compaction (Gift v1.5 / v2.0 — Pure Design Specification)

> **Document ID:** `108_CLASS_B_STORAGE_ENGINE_LSM_B_TREE_ARROW_AND_ZERO_COPY_IO.md`  
> **Milestone:** M43 — Class B Swappable Internals (Gift v1.5 / v2.0), Track B6 (Pure Design Only — Zero Implementation Code)  
> **Status:** Normative Post-v1.0 Swappable Engine Architecture Specification (`edition = "2026"` Class A Frozen Boundary Preserved)  
> **Audit Rubric:** Permanent 25-Point Supreme Audit Constitution (`00_SUPREME_AUDIT_CONSTITUTION.md`)  
> **Normative Upstream Anchors:**  
> - `14_ZERO_DOWNTIME_SCHEMA_TYPESTATE_CPS_MIGRATION.md` (`N-1 / N+1` Expand-Contract Lifecycle, Bidirectional `@schema_lens`, `gift_schema_control`)  
> - `18_GOD_TIER_SECOND_HOSTILE_AUDIT_AND_COHERENCE_CHECK.md` (`TEN-REL-2`, `TS-CPS-1..3`, `TEN-CPS-3`, `IDEMP-1..3`)  
> - `52_STD_DB_SEARCH_ANALYTICS_UNIFIED_SIGNATURES.md` (Frozen `std.db`, `std.stream`, `std.analytics`, `std.search`, `std.cdc` Surface Signatures)  
> - `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` 4-Region Wire Frame, `CRC32C` + Keyed `BLAKE3`, Lock-Ordered `step_slice`, `GFENV1`)  
> - `59_ENGINEERING_DETAIL_RELPLAN_QUERY_OPTIMIZER_AND_4BACKEND_COMPILATION.md` (11-Operator `RelPlanIR`, Passes O1–O6, 4-Backend Lowering)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Crash-Recovery Bisimulation & Durable Effect Semantics)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Taxonomy & Active SSOT Registry)  
> - `102_FORMAL_QUERY_ALGEBRA_RELPLAN_AND_RLS_ISOLATION_PROOF.md` (Null-Free `T?` Bag Semantics, Theorem Q1 4-Backend Equivalence, Theorem Q2 Mandatory `TenantCap<'t>` RLS Pushdown, Theorem Q3 Zero-SQLi)  
> - `ADR-010`, `ADR-029`, `ADR-032`, `ADR-034`, `ADR-067`, `ADR-077`, `ADR-094`, `ADR-095`  
> **Hard Architectural Invariants:**  
> - **Surface & TCB Cost:** `+0` global keywords (`30`), `+0` `@` tokens (`0`), `+0` top-level constructs (`7`), `+0` EBNF productions (`169`), `+0` LOC / `+0` crates to Wall 2 `{syn, sha2}` TCB, **zero implementation code**.  
> - **Cryptographic Separation (HC-03 / HC-09):** `BLAKE3` exclusively outside Wall 2 with null-terminated ASCII domain prefixes `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`; `CRC32C` (4 B) for hardware-accelerated storage bit-rot detection; `SHA-256` strictly confined to Wall 2 (`GFC1 v2`, `GFI1 v2`, `schema.lock`).  
> - **Wire Naming Separation (NC-04):** `GSP2` = `PersistedCps<S>` durable checkpoints; `GFCAS2` = Merkle-tree content-addressed chunked blob store; `GFCBOR1` = RFC 8949 §4.2 Deterministic CBOR; `GFENV1` = envelope encryption & GDPR crypto-shredding; `GFWAL1` / `GFBT1` / `GFSST1` / `GFDB1` / `GFARR1` = Class B native storage on-disk formats.  
> - **Zero Magic Numbers (Constitution Law 9):** All operational ceilings, buffer depths, IOPS budgets, and timeouts reside in `gift.toml [storage.*]` and `[limits.*]`; only Class 1 wire/protocol constants (magic bytes, header field widths, 4 KiB / 16 KiB page alignments, tag partitions) are fixed.

---

## 0. Purpose, Class A / Class B Swappability Contract & Unified Architecture

Gift v1.0 froze **Class A**—the irreversible surface syntax, type/effect system, `RelPlan` query algebra, `TenantCap<'t>` isolation brands, `std.db` / `std.stream` / `std.analytics` signatures, `GSP2` / `GFCAS2` / `GFCBOR1` wire protocols, and Wall 2 `{syn, sha2}` verification kernel—while relying on battle-tested external wheels (PostgreSQL, DuckDB, Tantivy, S3/Object Store) for v1.0 deployment.

Milestone 43 Track B6 specifies **Gift v1.5 / v2.0 Class B Swappable Storage, Streaming & Zero-Copy I/O Internals**: high-performance native Zone C engines that plug cleanly underneath the **unchanged** v1.0 `std.db`, `std.stream`, and `std.analytics` effect boundaries. Switching a deployment from v1.0 external PostgreSQL/DuckDB to v1.5/v2.0 native storage requires **zero changes to Zone A `core_m0` logic, zero changes to Zone B application code, and zero re-verification of Wall 2 proofs**.

### 0.1 Class A Frozen Boundary vs. Class B Swappable Engine Matrix

| Frozen Class A Interface (v1.0 Immutable) | v1.0 Default Backend (Wheel-First) | v1.5/v2.0 Swappable Class B Native Backend (This Spec) | Equivalence Guarantee |
| :--- | :--- | :--- | :--- |
| **`std.db`** (`Db.Tx`, `step_slice`, `GSP2` store, `e2_outbox`, `gift_schema_control`) | PostgreSQL (`sqlx` + `sea-query`, `FORCE ROW LEVEL SECURITY`) | **Direct-I/O `io_uring` Native `GSP2` Hybrid Engine** (CoW B-Tree `GFBT1` + Leveled LSM `GFSST1` + `GFWAL1` WAL) (§1) | Exact SSI/MVCC + `GSP2` wire identity + `SimDisk` DST parity (`Theorem S1–S2`) |
| **`std.stream` + `std.analytics`** (`PullStream`, `PushSink`, `CasStreamRef`, `RelPlan` OLAP) | S3/FS `GFCAS2` + DuckDB / ClickHouse | **Zero-Copy `GFCAS2` + Apache Arrow / Parquet Direct-I/O Streamer** (`ArrowDmaLease`, $O(1)$ RAM) (§2) | Exact Theorem Q1 multiset/ordered equivalence + $O(1)$ RAM bound (`Theorem S3`) |
| **`std.analytics` Continuous Views** (`RelPlan` materialized rollups + `std.cdc`) | ClickHouse `ReplacingMergeTree` / periodic DuckDB batch | **DBSP / Differential Dataflow Incremental View Engine** ($O(\Delta)$ Z-set circuits over native LSM spines) (§3) | Exact $\mathcal{D} \circ Q \circ \mathcal{I}$ equivalence + `TenantCap<'t>` RLS (`Theorem IVM-1`) |
| **`@schema_lens` & Online DDL** (`gift_schema_control`, `N-1 / N+1` rolling deploys) | Postgres `CONCURRENTLY` + keyset `FOR UPDATE SKIP LOCKED` backfill | **Zero-Downtime Compaction-Piggyback Schema Lens Engine** (I/O-paced LSM/B-Tree compaction + lazy/in-flight upcast) (§4) | Zero OLTP tail-latency stalls + lossless canary rollback (`Theorem COMP-1`) |

### 0.2 End-to-End Unified Zone C Storage & Zero-Copy I/O Topology

```text
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ ZONE A (core_m0: <=16 KB stack, <=64 KB state, 0-alloc, QF_LIA SMT, Wall 2 {syn, sha2})  │
│   Pure domain transitions (step / step_slice) · MicroBatch<R, 64> folding · @schema_lens │
└────────────────────────────────────────────┬─────────────────────────────────────────────┘
                                             │  Typed Effects (Class A Frozen ABI)
┌────────────────────────────────────────────▼─────────────────────────────────────────────┐
│ ZONE B (Gift App Host: MVS-2A, TenantCap<'t>, StaleView<Untrusted<T>>, PersistedCps<S>) │
│   std.db (Db.Tx, RelPlan)  │  std.stream (PullStream, PushSink)  │  std.analytics / cdc  │
└──────────────┬─────────────┴──────────────────┬──────────────────┴────────────┬──────────┘
               │                                │                               │
═══════════════╪════════════════════════════════╪═══════════════════════════════╪═══════════
               │       CLASS B SWAPPABLE ENGINE BOUNDARY (gift_host_firewall)   │
═══════════════▼════════════════════════════════▼═══════════════════════════════▼═══════════
┌──────────────────────────────────────────────────────────────────────────────────────────┐
│ ZONE C (Swappable Native Engines — gift-storage-v2, zero Wall 2 TCB impact)              │
│                                                                                          │
│  ┌────────────────────────────────────┐    ┌──────────────────────────────────────────┐  │
│  │ §1 Native GSP2 Hybrid Engine       │    │ §3 DBSP Incremental View Engine (IVM)    │  │
│  │  • CoW B-Tree (GFBT1): OLTP hot,   │───▶│  • RelPlan -> O(Δ) Z-Set Circuit         │  │
│  │    DesignTable, GSP2 checkpoints   │CDC │  • Tenant-sharded Integral Spines (LSM)  │  │
│  │  • Leveled LSM (GFSST1): e2_outbox,│Log │  • StaleView<T> + watermark fencing      │  │
│  │    CDC, GFTREC01, audit streams    │    │  • GFENV1 Z-Set Retraction (-1) Purge    │  │
│  │  • Unified WAL (GFWAL1) + Dual SB  │    └──────────────────────────────────────────┘  │
│  └─────────────────┬──────────────────┘                                                  │
│                    │  P2 Paced Compaction  ┌──────────────────────────────────────────┐  │
│  ┌─────────────────▼──────────────────┐    │ §2 Zero-Copy GFCAS2 + Arrow/Parquet OLAP │  │
│  │ §4 Online Compaction & Schema Lens │    │  • 4 MiB DMA-Aligned Merkle Leaves       │  │
│  │  • Token-bucket P0/P1/P2 I/O QoS   │    │  • ArrowDmaLease (zero-memcpy RecordBatch│  │
│  │  • In-flight N -> N+1 lens.upcast  │    │  • Credit-based StreamChan<Batch, 2..16> │  │
│  │  • Atomic VersionEdit root swap    │    │  • O(1) RAM for 50 GB–10 TB+ datasets    │  │
│  └─────────────────┬──────────────────┘    └────────────────────┬─────────────────────┘  │
│                    │                                            │                        │
│  ┌─────────────────▼────────────────────────────────────────────▼─────────────────────┐  │
│  │ Unified Direct-I/O BlockDevice & DMA Pool (AsyncDmaLease / TenantQuota debited)    │  │
│  │   Production: Linux io_uring (O_DIRECT, fixed bufs, IOSQE_IO_LINK) / kqueue / IOCP │  │
│  │   Tier 2 DST: SimDisk (512B torn writes, reorder, bit-rot, power-loss, ChaCha8Rng) │  │
│  └────────────────────────────────────────────────────────────────────────────────────┘  │
└──────────────────────────────────────────────────────────────────────────────────────────┘
```

---

## 1. Pillar 1 — Direct-I/O `io_uring` Native `GSP2` Embedded Storage Engine

### 1.1 Architectural Rationale: Why a Hybrid CoW B-Tree + Leveled LSM-Tree?

No single storage data structure dominates both Gift's OLTP aggregate/checkpoint workload and its append-heavy transactional outbox/CDC/flight-recorder workload. The native `GSP2` embedded engine unifies two specialized trees behind a **single crash-safe Write-Ahead Log (`GFWAL1`)** and a **single atomic dual-superblock (`GFDB1`)**:

1. **Copy-on-Write B-Tree (`GFBT1`) — OLTP Hot State & `GSP2` Checkpoints:**
   - Stores mutable `DesignTable` aggregates (Pattern A/B `step_slice` entities), `gift_cps_checkpoints` (`GSP2` frames), `gift_schema_control` epoch metadata, and `gift_idempotency_keys`.
   - **Why CoW B-Tree:** Delivers bounded $O(\log_B N)$ point reads (2–3 page hops, zero multi-level SSTable bloom/file fan-out), lock-free MVCC snapshot reads pinned to a single root page pointer, and zero in-place page overwrites (eliminating torn-page corruption of live committed data without double-write buffers).
2. **Leveled LSM-Tree (`GFSST1`) — Append-Heavy Logs, `e2_outbox`, CDC & DBSP Integral Spines:**
   - Stores `e2_outbox` event queues, `GFTREC01` flight-recorder traces, time-series audit logs, `gift_cas_stream_refs` Merkle-GC catalogs, and DBSP Z-set trace spines (§3).
   - **Why Leveled LSM:** Converts random/high-velocity writes into sequential 64 KiB compressed SSTable flushes (Zstd/LZ4), achieving 5–10× lower write amplification and 3–6× higher on-disk compression than B-Tree pages for append-oriented records.
3. **Cross-Tree Atomicity:** A single `Db.Tx` (e.g., mutating a `DesignTable` aggregate in `GFBT1` + inserting an `e2_outbox` event into `GFSST1` + updating a `GSP2` checkpoint in `GFBT1`) commits via **one atomic `GFWAL1` commit record** sharing a single monotonic `tx_lsn`. Both trees reflect either all effects of `tx_lsn` or none.

### 1.2 Direct-I/O (`O_DIRECT`) & `io_uring` Ring Architecture

To eliminate OS page-cache double buffering, unpredictable kernel writeback stalls (`dirty_background_ratio` cliffs), and uncounted tenant memory leaks, the engine bypasses the kernel page cache via `O_DIRECT` and manages its own tenant-accounted DMA buffer pool (`AsyncDmaLease`).

#### 1.2.1 `io_uring` Submission & Completion Discipline
- **Pre-Registered Fixed Resources:** At engine startup, all data/WAL file descriptors are registered via `IORING_REGISTER_FILES` and the 4 KiB-aligned `AsyncDmaLease` slab arena is registered via `IORING_REGISTER_BUFFERS`, eliminating per-I/O kernel `fget`/`fput` and page-pinning overhead.
- **Strict Durability Barrier Chains (`IOSQE_IO_LINK`):** Every WAL group-commit and superblock checkpoint emits a linked SQE chain:
  $$\text{SQE}_1(\texttt{WRITE\_FIXED}, \text{WAL batch}) \xrightarrow{\texttt{IOSQE\_IO\_LINK}} \text{SQE}_2(\texttt{FSYNC}, \texttt{FDATASYNC}) \xrightarrow{\texttt{IOSQE\_IO\_LINK}} \text{SQE}_3(\texttt{WRITE\_FIXED}, \text{Superblock}_{A/B}) \xrightarrow{\texttt{IOSQE\_IO\_LINK}} \text{SQE}_4(\texttt{FSYNC}, \texttt{FDATASYNC})$$
  If any SQE in the link fails (e.g., `EIO`, `ENOSPC`), `io_uring` cancels all subsequent linked SQEs with `-ECANCELED`, guaranteeing that a superblock pointer can **never** be persisted ahead of its referenced WAL or CoW pages.
- **3-Lane Priority Scheduling (P0 / P1 / P2):**
  - **Lane P0 (OLTP Critical Path):** WAL group-commit `fdatasync`, hot `GFBT1` point-read misses, `GSP2` checkpoint loads. Unthrottled; preempts P1/P2 in SQE submission order.
  - **Lane P1 (Streaming & IVM):** `GFCAS2` `std.stream` Arrow/Parquet read-ahead, DBSP delta ticks. Bounded by `TenantQuota.max_iops_p1`.
  - **Lane P2 (Background Maintenance):** LSM L0$\to$L$k$ compaction, CoW B-Tree page reclamation, `@schema_lens` cold backfill. Strictly governed by the token-bucket P99 feedback controller (§4.1).
- **Portable `BlockDevice` Abstraction:** Non-Linux hosts (macOS/BSD `F_NOCACHE` + `preadv`/`pwritev`, Windows `FILE_FLAG_NO_BUFFERING` + `IoRing`/IOCP) and Tier 2 DST (`SimDisk`) implement the exact same asynchronous `BlockDevice` contract (`submit_batch`, `poll_completions`, `sector_size`, `barrier_sync`).

#### 1.2.2 Tenant-Accounted Buffer Pool (`AsyncDmaLease`)
- Every 4 KiB / 16 KiB DMA frame is owned by a single-writer/multi-reader `AsyncDmaLease` debited against `TenantQuota.max_tenant_mem_bytes`.
- Eviction uses a scan-resistant **S3-FIFO** (Small / Main / Ghost FIFO queues) policy partitioned by `(tenant_id, lane)` so a noisy tenant running a full table scan or compaction cannot evict another tenant's hot `GFBT1` internal nodes.

### 1.3 Byte-Exact On-Disk Formats

All multi-byte integers are **little-endian (`LE`)**. Every on-disk block carries a trailing 4-byte Castagnoli `CRC32C` verified on every DMA read before parsing; any checksum mismatch immediately raises `E-INT-CRC-MISMATCH` (`Halt(StorageBitRot)`) without dereferencing corrupted offsets.

#### 1.3.1 Dual Ping-Pong Superblock (`GFDB1` — Pages 0 & 1, 4,096 B each)

The engine alternates writes between Page 0 (`Superblock A`, even `sb_seq`) and Page 1 (`Superblock B`, odd `sb_seq`). On mount, recovery reads both pages, validates both `CRC32C` trailers, and selects the valid superblock with the higher `sb_seq`.

| Offset | Size | Field | Type | Normative Invariant |
| :--- | :--- | :--- | :--- | :--- |
| `0x000` | `8` | `magic` | `[u8; 8]` | Exact ASCII `b"GFDB1\0\0\0"`. Any mismatch $\to$ `E-STOR-CORRUPT-MAGIC`. |
| `0x008` | `4` | `format_version` | `u32` LE | `1` for v1.5/v2.0. Unknown major version $\to$ fail-closed `E-STOR-UNSUPPORTED-VER`. |
| `0x00C` | `4` | `page_size_bytes` | `u32` LE | Power of two $\in \{4096, 16384\}$ (default `16384` for `GFBT1`). |
| `0x010` | `8` | `sb_seq` | `u64` LE | Strictly monotonic superblock sequence; `sb_seq % 2` selects slot A (`0`) or B (`1`). |
| `0x018` | `8` | `committed_lsn` | `u64` LE | Highest WAL LSN durably reflected in `btree_root_pgno` and `lsm_manifest_pgno`. |
| `0x020` | `8` | `wal_checkpoint_lsn` | `u64` LE | Earliest WAL LSN required for crash recovery replay (`wal_checkpoint_lsn <= committed_lsn`). |
| `0x028` | `8` | `btree_root_pgno` | `u64` LE | Root page number of the CoW B-Tree (`GFBT1`) at `committed_lsn`. |
| `0x030` | `8` | `freelist_root_pgno` | `u64` LE | Root page number of the epoch-reclaimed CoW free-page B-Tree. |
| `0x038` | `8` | `lsm_manifest_pgno` | `u64` LE | Root page number of the current LSM `VersionEdit` manifest. |
| `0x040` | `8` | `schema_control_pgno` | `u64` LE | Page storing `gift_schema_control` (`min_live_pod_epoch`, `active_write_epoch`, `min_stored_epoch`). |
| `0x048` | `32` | `cluster_id_hash` | `[u8; 32]` | `BLAKE3("GIFT:STOR:CLUSTER:V1\0" || cluster_uuid[16])` preventing cross-cluster file swap. |
| `0x068` | `3988` | `reserved_zero` | `[u8; 3988]` | MUST be all `0x00` bytes; non-zero rejected unless feature flag bit set. |
| `0xFFC` | `4` | `superblock_crc32c` | `u32` LE | Castagnoli `CRC32C` over `Bytes[0x000..0xFFC]`. |

#### 1.3.2 Write-Ahead Log Frame (`GFWAL1` — 4 KiB-Aligned Group-Commit Blocks)

| Offset | Size | Field | Type | Normative Invariant |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | `4` | `magic` | `[u8; 4]` | Exact ASCII `b"GFW1"` (`0x47 0x46 0x57 0x31`). |
| `0x04` | `2` | `op_tag` | `u16` LE | `1=BTREE_PUT`, `2=BTREE_DEL`, `3=LSM_PUT`, `4=LSM_DEL`, `5=GSP2_PUT`, `6=TX_COMMIT`, `7=TX_ABORT`, `8=SHRED_TOMBSTONE`, `9=LENS_EPOCH_ADVANCE`. |
| `0x06` | `2` | `flags` | `u16` LE | `bit 0 = COMPRESSED_LZ4`; `bits 1..15 = 0`. |
| `0x08` | `8` | `lsn` | `u64` LE | Strictly monotonic log sequence number ($1, 2, \dots$). |
| `0x10` | `8` | `tx_id` | `u64` LE | Transaction identifier binding multi-record `Db.Tx` batches. |
| `0x18` | `32` | `tenant_id_hash` | `[u8; 32]` | `BLAKE3("GIFT:TENANT:HASH:V1\0" || tenant_id[16])` for audit & tenant-scoped WAL scrub. |
| `0x38` | `4` | `payload_len` | `u32` LE | Byte length $L$ of `payload_bytes` ($\le \texttt{max\_wal\_record\_bytes}$). |
| `0x3C` | `4` | `header_crc32c` | `u32` LE | `CRC32C` over `Bytes[0x00..0x3C]` (enables fast header validation before reading $L$ bytes). |
| `0x40` | $L$ | `payload_bytes` | `[u8; L]` | Canonical key + `RowEnvelope` (`GFCBOR1`) or exact `GSP2` 4-region frame (Doc `58` §1). |
| `0x40+L` | `4` | `record_crc32c` | `u32` LE | `CRC32C` over `Bytes[0x00..0x40+L]`. |

#### 1.3.3 Copy-on-Write B-Tree Page (`GFBT1` — 16 KiB Fixed Page)

- **Header (64 B):** `magic = b"GFB1"`, `page_kind` (`1=INTERNAL`, `2=LEAF`, `3=OVERFLOW`, `4=FREELIST`), `level` (`u8`), `slot_count` (`u16`), `page_lsn` (`u64`), `pgno` (`u64`), `free_start` (`u16`), `free_end` (`u16`), `prefix_len` (`u16` — common `tenant_id[16] || table_id[4]` prefix compressed once per page), `reserved`.
- **Slotted Cell Directory:** Grows forward from `0x40`; variable-length cells grow backward from `0x3FFC`. Each leaf cell stores `(key_suffix, create_lsn, expire_lsn, data_epoch, writer_epoch, value_or_overflow_ptr)`.
- **Trailer (4 B at `0x3FFC`):** `CRC32C` over `Bytes[0x0000..0x3FFC]` plus embedded `pgno` (detecting both bit-rot and misdirected DMA writes where the disk controller wrote page $X$ to sector $Y$).

#### 1.3.4 Immutable LSM SSTable (`GFSST1`)

- **Data Blocks (64 KiB uncompressed, Zstd/LZ4 compressed):** Sorted by canonical physical key `tenant_id[16] || table_id[4] || entity_key || inv_lsn[8]`, where `inv_lsn = u64::MAX - create_lsn` places the newest MVCC version first for $O(1)$ point lookup. Each block ends with a 5-byte trailer (`compression_tag[1] || crc32c[4]`).
- **Filter Block:** Per-tenant-prefix **Ribbon Filter** (30% smaller than Bloom at 1% FPR, 10 bits/key) keyed on `(tenant_id[16], table_id[4], entity_key)`.
- **Index & `GFSST1` Footer (64 B):** Two-level fence-pointer index + min/max `(tenant_id, key, lsn)` metadata for instant range pruning + `schema_epoch_min` / `schema_epoch_max` (used by §4.2 compaction-time `@schema_lens` migration) + `magic = b"GFS1"` + `footer_crc32c`.

### 1.4 MVCC Snapshot Isolation, `TenantCap<'t>` Physical Prefixing & `step_slice` Integration

1. **Physical Tenant Isolation by Key Structure:**
   Every key in both `GFBT1` and `GFSST1` is unconditionally prefixed by the 16-byte canonical `tenant_id` derived from the caller's `TenantCap<'t>`:
   $$\text{PhysKey} = \texttt{tenant\_id}[16] \parallel \texttt{table\_id}[4] \parallel \texttt{pk\_canonical\_bytes} \parallel (\texttt{u64::MAX} - \texttt{lsn})[8]$$
   Every cursor opened under `TenantCap<'t>` sets hard hardware-checked range bounds $[\texttt{tenant\_id} \parallel 0x00\dots,\; \texttt{tenant\_id} \parallel 0x\text{FF}\dots]$. Even a buggy query planner or corrupted index cannot seek across a tenant prefix boundary.
2. **Lock-Free MVCC Snapshots:**
   A read-only transaction captures `(snap_lsn, btree_root_pgno, lsm_version_arc)` in a single atomic pointer load. It traverses immutable CoW pages and immutable SSTables without acquiring any page latches or blocking concurrent writers.
3. **Serializable `step_slice` & Optimistic Write-Write Conflict Detection:**
   - Write transactions (`Db.Tx`) executing M24 `step_slice` acquire in-memory sorted-ID row locks in canonical `(tenant_id, table_id, pk_bytes)` order (matching Doc `58` deadlock-free lock ordering) and verify `read_version == current_version` at commit time (First-Committer-Wins SSI).
   - Conflicting writers receive typed `Err(DbErr::SerializationConflict)` and are deterministically retried by the Zone B `Db.Tx` retry harness.
   - `GSP2` checkpoints are stored verbatim (all 4 regions intact, including `mac_blake3_keyed_32B` and `frame_crc32c`) keyed by `(tenant_id, workflow_id)` with atomic `fence_token` compare-and-swap (`stored.fence_token < incoming.fence_token`, else `E-CPS-FENCE-STALE`).

### 1.5 Crash Recovery Protocol & Deterministic `SimDisk` Fault-Injection Parity

#### Theorem S1 (Crash-Consistency & Prefix-Closed Durability)
*For any sequence of committed transactions $T_1, \dots, T_k$ and arbitrary power-loss crash occurring at any 512-byte sector write boundary, the recovery procedure $\mathcal{R}(\text{Disk})$ reconstructs a database state $D^*$ satisfying:*
1. **All-or-Nothing Atomicity:** *Every transaction $T_i$ whose `TX_COMMIT` WAL record was acknowledged after `FDATASYNC` is present in $D^*$; no uncommitted transaction $T_u$ has any partial effect in $D^*$.*
2. **Zero Silent Corruption:** *Any torn sector write or bit-rot in a committed superblock, WAL tail, or CoW page is either healed by falling back to the alternate valid superblock / truncating the incomplete WAL tail, or deterministically trapped via `E-INT-CRC-MISMATCH`.*

**3-Phase Recovery Protocol ($\mathcal{R}$):**
1. **Superblock Selection:** Read Page 0 and Page 1; discard any page failing `magic` or `CRC32C`; pick the surviving page with maximum `sb_seq` yielding `(btree_root_pgno, lsm_manifest_pgno, wal_checkpoint_lsn)`.
2. **WAL Redo Scan:** Sequentially read `GFWAL1` from `wal_checkpoint_lsn`. Stop cleanly at the first incomplete/CRC-failing tail record (torn uncommitted write). Buffer records by `tx_id`; apply only transactions with a valid `TX_COMMIT` record idempotently to the CoW B-Tree mem-delta and LSM MemTable.
3. **Checkpoint & Fence:** Flush recovered state to new CoW pages, `FDATASYNC`, flip the alternate superblock (`sb_seq + 1`), and `FDATASYNC` before opening the engine to live traffic.

#### `SimDisk` Deterministic Fault-Injection Parity (Tier 2 DST)
In `gift test --dst`, the production `io_uring` `BlockDevice` is swapped for **`SimDisk`**, an in-memory 512-byte-sector-addressed virtual NVMe device driven by `ChaCha8Rng` and `EventPQ`:

| Fault Class | `SimDisk` Deterministic Model | Verified Invariant |
| :--- | :--- | :--- |
| **Torn Sector Writes** | Splits any 4 KiB/16 KiB write into 512 B sectors; on injected power-loss, persists an arbitrary random subset of sectors. | Superblock ping-pong + WAL tail truncation recover exact `committed_lsn` (`Theorem S1`). |
| **Write Reordering** | Buffers all pending writes in a volatile write-back cache; on crash without intervening `FDATASYNC`, drops or reorders arbitrary un-synced writes. | Proves every `IOSQE_IO_LINK` barrier is sufficient; zero dangling `btree_root_pgno` pointers. |
| **Silent Bit-Rot & Misdirected Writes** | Flips random bits in cold pages or swaps two sector payloads on read. | 100% trapped by `CRC32C` + embedded `pgno` check (`E-INT-CRC-MISMATCH`). |
| **`ENOSPC` / `EIO` & Latency Spikes** | Injects transient/permanent errors on WAL, compaction, or SSTable flush SQEs. | Engine transitions cleanly to read-only quarantine (`QuarantineGuard`) without corrupting committed state. |

---

## 2. Pillar 2 — Zero-Copy Columnar OLAP & 50GB+ Bounded-RAM Streaming (`GFCAS2` + Apache Arrow / Parquet)

### 2.1 Constant $O(1)$ RAM Memory-Budget Proof for Arbitrary 50 GB+ Datasets

Gift v1.0 locked `GFCAS2` Merkle-tree chunking (`CAS_CHUNK_BYTES = 4 MiB`, `FANOUT = 128`, `CHECKPOINT_STRIDE = 64 MiB`) and bounded pull-streams (`StreamChan<T, CAP>`, `CAP` $\in [2, 16]$). Gift v1.5/v2.0 extends this directly to **columnar OLAP (`std.analytics`)** over multi-gigabyte and multi-terabyte Parquet/Arrow datasets with a provable $O(1)$ RAM ceiling.

#### Theorem S3 (Constant $O(1)$ RAM Bound for Arbitrary-Size Streaming OLAP)
*Let $D$ be a `GFCAS2` columnar dataset of arbitrary total size $N$ (e.g., $N = 50\text{ GB}$ to $10\text{ TB}$), tree fanout $F = 128$, leaf chunk size $B_{\text{leaf}} = 4\text{ MiB}$, stream ring capacity $C \in [2, 16]$, active projected columns $K_{\text{col}}$, and Arrow batch size $B_{\text{batch}}$ (configured in `gift.toml [storage.olap]`). For any streaming `RelPlan` (filter, project, streaming map, hash-partitioned or pre-sorted aggregation, Parquet export), peak Zone C resident RAM $M_{\text{peak}}$ satisfies:*
$$M_{\text{peak}} \;\le\; \underbrace{C \cdot B_{\text{batch}}}_{\text{StreamChan in-flight}} \;+\; \underbrace{2 \cdot B_{\text{leaf}}}_{\text{Double-buffered DMA read-ahead}} \;+\; \underbrace{\lceil \log_{128}(N / B_{\text{leaf}}) \rceil \cdot 4\text{ KiB}}_{\text{GFCAS2 Merkle path (}\le 20\text{ KiB for 10 TB)}} \;+\; \underbrace{M_{\text{agg\_spill\_budget}}}_{\text{Bounded tenant cap}} \;=\; O(1)$$
*In particular, for a 50 GB dataset ($12{,}800$ leaves, Merkle height $= 3$), `CAP = 4`, $B_{\text{batch}} = 2\text{ MiB}$, and zero-spill streaming filter/project/fold, $M_{\text{peak}} \le 16.02\text{ MiB}$—strictly independent of $N$.*

**External Spill-to-`GSP2` Guarantee for Blocking Operators:** When a `RelPlan` contains a blocking operator (`group_by` with high cardinality or global `order_by`) whose working set exceeds `TenantQuota.max_olap_operator_mem_bytes`, the engine automatically spills sorted runs / hash partitions to tenant-scoped temporary `GFSST1` spill files on `io_uring` Direct-I/O and executes a $k$-way merge in $O(1)$ RAM—never triggering OOM or violating tenant quotas.

### 2.2 Zero-Copy `GFCAS2` $\leftrightarrow$ Apache Arrow `RecordBatch` Memory Mapping

Traditional OLAP pipelines incur 3–4 full memory copies (disk $\to$ kernel page cache $\to$ userspace read buffer $\to$ decompressed Parquet page $\to$ Arrow heap allocation $\to$ serialization buffer). Gift's Class B OLAP engine eliminates intermediate copies via **`ArrowDmaLease`**:

1. **Dual-Aligned Columnar Storage (`GFARR1` / Aligned Parquet):**
   - `GFCAS2` leaf chunks storing native Arrow IPC (`GFARR1`) frames align every Arrow data, offset, and validity buffer to **64-byte SIMD boundaries** inside 4 KiB-aligned `O_DIRECT` DMA frames.
   - For standard Parquet files stored in `GFCAS2`, uncompressed or dictionary-encoded pages are read directly into `AsyncDmaLease` slabs; compressed pages (Zstd/LZ4) decompress in a single pass directly into pre-allocated 64-byte-aligned Arrow `Buffer` slabs from the tenant's `ChunkPool`.
2. **Zero-Copy Buffer Handoff (`ArrowDmaLease`):**
   - Each `RecordBatch` emitted through `PullStream<ArrowBatch>` wraps immutable `ArrowDmaLease` slices (reference-counted pointers into the pinned `io_uring` registered buffer pool) rather than heap-allocated `Vec<u8>` copies.
   - Downstream vectorized operators (SIMD filter bitmasking, `Decimal<S>` vectorized arithmetic, DuckDB/DataFusion/Polars FFI via the **Arrow C Data Interface** `ArrowArray` / `ArrowSchema` ABI) consume the exact DMA memory address with **zero `memcpy`**.
3. **Affine Cancellation & Instant Reclamation (`R-Stream-Affine-Drop`):**
   - If a consumer cancels early (e.g., `limit(100)`, `timeout`, or HTTP/2 `RST_STREAM`), dropping the `StreamRx<ArrowBatch>` synchronously decrements the `ArrowDmaLease` refcounts, returns all pooled DMA buffers to the tenant `ChunkPool` in $O(1)$, and enqueues a `CancelSignal` to abort pending `io_uring` read-ahead SQEs via `IORING_OP_ASYNC_CANCEL`—performing **zero async I/O inside `drop`**.

### 2.3 Demand-Driven Backpressure & `RelPlan` Pushdown

```text
  Consumer (std.stream / HTTP/2 / Zone A MicroBatch<R,64>)
        │  pull next(deadline)  [1 credit]
        ▼
  StreamChan<ArrowBatch, CAP=4>  (bounded SPSC ring; stalls producer when full)
        │  credit refill -> max_inflight_sqes = CAP - queued
        ▼
  RelPlan Pushdown Planner (Parquet RowGroup Min/Max + Bloom Skip + Column Projection)
        │  issues range reads ONLY for surviving RowGroups & projected column byte ranges
        ▼
  GFCAS2 Merkle Reader (open_at(chunk_index)) -> io_uring Lane P1 (O_DIRECT, fixed bufs)
```

- **Byte-Range Column Pruning:** On a 100-column, 50 GB Parquet dataset where a `RelPlan` projects 3 columns and filters `created_at >= $t0`, the planner reads only the Parquet footer + `GFCAS2` internal Merkle nodes ($\sim 32\text{ KiB}$), prunes non-matching RowGroups via min/max statistics, and issues `io_uring` vectored reads exclusively for the 3 projected column byte ranges.
- **Exact `RelPlan` Theorem Q1 Bijection:**
  - Gift's null-free `T?` maps 1-to-1 to Arrow's validity bitmap (no SQL 3-valued `UNKNOWN` propagation).
  - Gift's exact `Decimal<S>` (`I128`/`I256`) maps 1-to-1 to Arrow `Decimal128`/`Decimal256` with compile-time scale verification (`E-OLAP-SCALE-MISMATCH`).
  - Gift's `TotalF64` enforces canonical quiet NaN (`0x7FF8_0000_0000_0000`) and `-0.0 < +0.0` normalization at the ingest boundary so vectorized Arrow/Parquet sorts match Postgres and Zone A `BoundedFold` bit-for-bit.

### 2.4 Resumable `StreamCheckpoint` & `GFENV1` GDPR Crypto-Shredding on Parquet

- **Resumable Macro-Batch Checkpoints:** Every `CHECKPOINT_STRIDE = 64 MiB` (50 GB $= 800$ checkpoints $\ll \texttt{MAX\_CPS\_CHECKPOINTS} = 10{,}000$), the streaming pipeline persists a constant-size `StreamCheckpoint<Acc>` ($\le 4\text{ KiB}$) inside a `GSP2` frame recording `(cas_root_hash, row_group_idx, batch_idx, running_blake3_chain, acc)`. On crash or `SIGTERM` (draining the current 64 MiB stride within `drain_ttl_secs`), resume invokes `CasStreamReader::open_at(chunk_index)` in $O(\log_{128} N)$ Merkle hops without re-scanning earlier gigabytes.
- **`GFENV1` Crypto-Shredding on Immutable Parquet:** Because `GFCAS2` chunks are content-addressed and immutable, `CdcOp::ShredSubject { tenant_id, subject_id, shred_lsn }` executes a bounded $O(1)$-RAM streaming compaction:
  1. Locate Parquet RowGroups whose Bloom/min-max filter may contain `subject_id` (skipping all other RowGroups in $O(1)$ by reusing their existing `GFCAS2` Merkle hashes!).
  2. Stream only matching RowGroups through `PullStream<ArrowBatch>`, filter out `row.subject_id == subject_id`, and emit new `GFCAS2` leaf chunks.
  3. Atomically swap the dataset's root `CasStreamRef` in `gift_cas_stream_refs`, schedule Merkle-walk GC for unreferenced old leaves after `CAS_GC_GRACE_SECS`, and emit a signed `ShredReceipt` fenced by `shred_lsn`.

---

## 3. Pillar 3 — Incremental View Maintenance (DBSP / Differential Dataflow)

### 3.1 Mathematical Foundation: Multi-Tenant $\mathbb{Z}$-Sets & Stream Differentiation

To compile `RelPlan` continuous queries (`std.analytics.view`) into $O(\Delta)$ real-time materialized views without full-table rescans, Gift v1.5/v2.0 embeds a **DBSP (Database Stream Processor)** engine over **multi-tenant $\mathbb{Z}$-sets** (abelian groups of weighted tuples):

1. **Multi-Tenant $\mathbb{Z}$-Set:** A relation state at discrete logical tick $t \in \mathbb{N}$ (aligned to WAL/CDC `lsn` batches) is a function with finite support:
   $$R : (\text{TenantId} \times \text{Tuple}) \to \mathbb{Z}$$
   where $R(\tau, x) > 0$ denotes insertion/multiplicity, $R(\tau, x) < 0$ denotes deletion/retraction, and $R(\tau, x) = 0$ denotes absence. $\mathbb{Z}$-sets form an abelian group under pointwise addition $(R_1 + R_2)(\tau, x) = R_1(\tau, x) + R_2(\tau, x)$ and negation $(-R)(\tau, x) = -R(\tau, x)$.
2. **Stream Operators:** Over infinite streams $\mathcal{S}_A = \mathbb{N} \to A$:
   - **Unit Delay ($z^{-1}$):** $(z^{-1} s)[0] = 0$, $(z^{-1} s)[t] = s[t-1]$ for $t > 0$.
   - **Differentiation ($\mathcal{D}$):** $\mathcal{D}(s) = s - z^{-1}(s)$ (converts a stream of full snapshots into a stream of deltas $\Delta s$).
   - **Integration ($\mathcal{I}$):** $\mathcal{I}(s)[t] = \sum_{i=0}^{t} s[i]$ (accumulates a stream of deltas into the current materialized relation; $\mathcal{I} = \mathcal{D}^{-1}$).
3. **Incrementalization Theorem (Fundamental Theorem of DBSP):**
   For any relational query $Q$, its **incremental version** $Q^{\Delta} \triangleq \mathcal{D} \circ Q \circ \mathcal{I}$ satisfies the exact invariant:
   $$\forall t \in \mathbb{N}: \quad \mathcal{I}\!\left(Q^{\Delta}(\Delta R)\right)[t] \;=\; Q\!\left(\mathcal{I}(\Delta R)[t]\right)$$
   and composes modularly across operator pipelines: $(Q_2 \circ Q_1)^{\Delta} = Q_2^{\Delta} \circ Q_1^{\Delta}$.

### 3.2 Compiling `RelPlan` Continuous Queries into $O(\Delta)$ DBSP Circuits

Every continuous `RelPlan` passes through the identical `TEN-REL-2` RLS pushdown pass ($\mathcal{T}_{\text{RLS}}$, Doc `102` §4) and Passes O1–O4 before lowering to a **DBSP Dataflow Circuit**:

| `RelPlan` Operator | Algebraic Class | Incremental Circuit Form $Q^{\Delta}(\Delta A, \Delta B)$ | Per-Tick Time Complexity | State Footprint (Native LSM Spine) |
| :--- | :--- | :--- | :--- | :--- |
| **`filter(p)`** | Linear | $\sigma_p(\Delta A)$ | $O(\|\Delta A\|)$ | **Zero state** (stateless) |
| **`map` / `select`** | Linear | $\pi_f(\Delta A)$ | $O(\|\Delta A\|)$ | **Zero state** (stateless) |
| **`union_all`** | Linear | $\Delta A + \Delta B$ | $O(\|\Delta A\| + \|\Delta B\|)$ | **Zero state** (stateless) |
| **`distinct`** | Non-linear (Threshold) | $\mathcal{D}(\text{distinct}(\mathcal{I}(\Delta A)))$ via weight sign-flip ($0 \leftrightarrow >0$) | $O(\|\Delta A\| \log \|A\|)$ | Key $\to \mathbb{Z}$ count spine |
| **`join` (Equi-Join)** | Bilinear | $(\Delta A \bowtie \Delta B) + (\Delta A \bowtie z^{-1}\mathcal{I}(B)) + (z^{-1}\mathcal{I}(A) \bowtie \Delta B)$ | $O(\|\Delta A\| \cdot d_B + \|\Delta B\| \cdot d_A)$ | Join-key indexed $\mathcal{I}(A), \mathcal{I}(B)$ spines |
| **`left_join`** | Bilinear + Anti-Join | Inner incremental join + null-padding delta on left keys transitioning $0 \leftrightarrow >0$ match count | $O(\|\Delta A\| \cdot d_B + \|\Delta B\| \cdot d_A)$ | Indexed $\mathcal{I}(A), \mathcal{I}(B)$ + match-count spine |
| **`group_by` + Linear `agg`** (`count`, `sum` on `I256`/`Decimal<S>`) | Abelian Group Homomorphism | Pointwise delta update on group accumulator: $G[k] \leftarrow G[k] + \sum_{x \in \Delta A_k} w(x) \cdot v(x)$ | $O(\|\Delta A\| \log \|G\|)$ | Group-key $\to$ exact `I256` accumulator spine |
| **`group_by` + Lattice `agg`** (`min`, `max`) | Ordered Spine | Update per-group sorted multiset spine; emit delta iff extremum changes | $O(\|\Delta A\| \log \|A_k\|)$ | Sorted `(group_key, val)` LSM spine |
| **`order_by` + `limit(K)`** | Bounded Top-K | Maintain sorted spine; emit retraction/insertion iff delta intersects top-$K$ boundary | $O(\|\Delta A\| \log \|A\|)$ | Sorted order-key LSM spine |
| **`bm25` / `vector_knn` / `rrf_fuse`** | External / Non-Z-Set | Rejected for strict `ContinuousMode::Incremental` (`E-IVM-NON-INCREMENTAL`); allowed only under explicit `ContinuousMode::MicroBatchRefresh` | Bounded by micro-batch SLA | External Tantivy/ANN index |

> **Exact Numeric Determinism in Incremental `sum`/`avg`:** Because Gift bans raw IEEE-754 floating-point drift in financial aggregations and enforces exact `Decimal<S>` (`I256`) and `TotalF64` (Doc `101`), incremental additions followed by retractions ($+x$ then $-x$) are **strictly associative and invertible** ($a + x - x = a$ with zero rounding residue), guaranteeing that an incrementally maintained view is bit-for-bit identical to a fresh batch recomputation!

### 3.3 Strict `TenantCap<'t>` RLS Isolation & Multi-Tenant State Partitioning

#### Theorem IVM-1 (Tenant Non-Interference for Incremental Materialized Views)
*Let $V = \mathcal{C}(\mathcal{T}_{\text{RLS}}(Q))$ be a DBSP circuit compiled from a tenant-fenced `RelPlan` $Q$. Let $\Delta D_1, \Delta D_2$ be any two CDC delta streams that agree on all records belonging to tenant $\tau$ ($\Delta D_1|_{\tau} = \Delta D_2|_{\tau}$). Then at every tick $t \in \mathbb{N}$:*
1. **Output Non-Interference:** *The materialized view slice returned to `cap: TenantCap<'t>` (where $\mathsf{cap.tenant\_id} = \tau$) is identical under $\Delta D_1$ and $\Delta D_2$.*
2. **State-Spine Physical Isolation:** *Every internal DBSP integral spine $\mathcal{I}(R)$ stored in the native `GSP2` LSM (`GFSST1`) prefixes all keys with `tenant_id[16] || circuit_id[8] || operator_id[4] || key_bytes`. No join, aggregation, or Top-K operator can ever probe or merge tuples across distinct `tenant_id` prefixes.*
3. **Bounded Per-Tenant Memory & Spill:** *Each tenant's in-memory DBSP working set is debited against `TenantQuota.max_ivm_trace_bytes`; exceeding the cap spills cold spine partitions to `GFSST1` on Lane P1 without affecting other tenants' incremental tick latency.*

### 3.4 Output Safety (`StaleView`), Watermarks & `GFENV1` Z-Set Retractions

- **Type-Level Staleness Enforcement:** Reading a DBSP materialized view through `std.analytics` returns `StaleView<Row>` (tagged with `view_lsn`), preventing stale view rows from directly authorizing Zone A `E2` mutations without re-reading the authoritative `DesignTable` inside `Db.Tx` (preserving Universe Closure #7 invariants).
- **Bounded Read-Your-Writes (`wait_watermark`):** Callers needing causal consistency invoke `Analytics.wait_watermark(tx_lsn, deadline)`, which suspends cooperatively until the DBSP circuit commits tick `view_lsn >= tx_lsn` or returns `Err(Timeout)`.
- **`GFENV1` GDPR Crypto-Shredding Propagation:** When `CdcOp::ShredSubject { tenant_id, subject_id, shred_lsn }` arrives from `e2_outbox` / `GFWAL1`:
  1. The DBSP ingress looks up all active tuples for `(tenant_id, subject_id)` in the input spine and injects exact negative Z-set weights ($w = -1$) into the circuit, retracting every derived aggregate, join output, and Top-K entry in $O(\Delta)$.
  2. A physical LSM compaction barrier is scheduled for that tenant's spine range to expunge tombstones from disk, emitting a signed `ShredReceipt` fenced by `shred_lsn`.

---

## 4. Pillar 4 — Zero-Downtime Online Compaction & Schema Lens (`N-1 / N+1`)

### 4.1 Non-Blocking Background Compaction Under OLTP Tail-Latency SLAs

Background LSM compaction and CoW B-Tree garbage collection are notorious causes of P99 OLTP latency spikes due to SSD write-buffer saturation and lock contention. Gift's Class B engine eliminates compaction-induced stalls via **lock-free versioned swaps** and **closed-loop P99 I/O pacing**:

1. **Zero-Lock Reader Isolation (`VersionSet` Pinning):**
   - Compaction reads immutable L$k$ and L$(k+1)$ SSTables, merges/deduplicates keys, drops expired MVCC versions older than `min_active_snap_lsn` (and `GFENV1` shredded tombstones), and writes brand-new L$(k+1)$ SSTables.
   - Once `FDATASYNC` completes on the new SSTables, the compactor appends a single atomic `VersionEdit` to the LSM manifest and flips the superblock pointer. Old SSTables remain open until all readers pinned to older `snap_lsn`s release their reference counts—**zero reader locks, zero write stalls**.
2. **Closed-Loop P99 Tail-Latency Feedback Controller:**
   - Lane P2 (compaction + B-Tree vacuum + cold `@schema_lens` backfill) draws I/O tokens from a leaky bucket whose refill rate $R_{\text{P2}}$ is dynamically governed by observed Lane P0 OLTP P99 latency $L_{\text{P99}}$ relative to `gift.toml [storage.compaction] p99_oltp_latency_ceiling_ms` ($L_{\text{max}}$):
     $$R_{\text{P2}}(t+1) \;=\; \begin{cases} \min(R_{\max},\; R_{\text{P2}}(t) \cdot 1.10) & \text{if } L_{\text{P99}} < 0.7 \cdot L_{\max} \\ R_{\text{P2}}(t) & \text{if } 0.7 \cdot L_{\max} \le L_{\text{P99}} \le 0.9 \cdot L_{\max} \\ \max(R_{\min},\; R_{\text{P2}}(t) \cdot 0.50) & \text{if } L_{\text{P99}} > 0.9 \cdot L_{\max} \end{cases}$$
   - Every compaction I/O batch is capped at `compaction_chunk_bytes` (default `256 KiB`) so P0 OLTP WAL syncs never queue behind multi-megabyte compaction writes.

### 4.2 Native Engine Integration of Bidirectional `@schema_lens` (`N-1 / N+1` Rolling Window)

Gift v1.0 locked the 3-phase Expand-Contract rolling lifecycle (`EXPAND` $\to$ `MIGRATE` $\to$ `CONTRACT`) with at most 2 adjacent schema epochs $\{N, N+1\}$ live concurrently in `gift_schema_control` (`min_live_pod_epoch`, `active_write_epoch`, `min_stored_epoch`) and SMT-verified bidirectional `@schema_lens` laws (`GetPut`, `PutGet` / `guard_while_rolling`, Invariant Preservation).

In Gift v1.5/v2.0, the native `GSP2` storage engine embeds the `RowEnvelope` directly into `GFBT1` and `GFSST1` cells:
$$\text{RowEnvelope} = (\texttt{data\_epoch}: u64,\; \texttt{writer\_epoch}: u64,\; \texttt{version}: u64,\; \texttt{state\_cbor}: \text{GFCBOR1},\; \texttt{unknown\_fields\_tail}: \text{Bytes})$$

| Deploy Phase | Cluster Epoch Window | On-Read Behavior (Hot Path) | On-Write Behavior (OLTP) | Background Compaction Behavior (Lane P2) |
| :--- | :--- | :--- | :--- | :--- |
| **Phase 1: `EXPAND`** | `min_live_pod_epoch = N`, `N` and `N+1` pods coexisting | `N+1` reading `writer_epoch == N` runs `lens.upcast` in-memory (lazy, zero write); `N` reading `N+1` reads legacy tags & preserves `unknown_fields_tail`. | `N+1` dual-writes `New` + `lens.downcast(New)` tags with `writer_epoch = N+1` (enabling instant lossless canary rollback). | Standard LSM/B-Tree compaction only; **MUST NOT** drop `N` legacy tags while `min_live_pod_epoch < N+1` (`E-COMPAT-PREMATURE-DROP` guard). |
| **Phase 2: `MIGRATE`** | `min_live_pod_epoch >= N+1` (all `N` pods drained), `min_stored_epoch = N` | `N+1` reads `data_epoch == N+1` directly (0 lens cost) or lazily upcasts cold `N` rows. | `N+1` writes single-format `N+1` tags (`data_epoch = N+1`). | **Compaction-Time Piggyback Migration:** Compactor scans SSTables/CoW pages where `schema_epoch_min < N+1`, executes SMT-verified `lens.upcast` in-flight, strips `N` dual-write tags, writes `data_epoch = N+1` with **zero extra write amplification**, and advances `min_stored_epoch = N+1` once all SSTables/pages pass. |
| **Phase 3: `CONTRACT`** | `min_stored_epoch >= N+1` | Zero lens overhead; pure `N+1` decode. | Pure `N+1` writes; legacy tags permanently `@tombstone(k)`. | Normal steady-state compaction; legacy `N` secondary indexes / blue-green aliases reclaimed. |

#### Theorem COMP-1 (Zero-Write-Amplification Rolling Migration & Lossless Rollback)
*Under the 3-phase compaction-piggyback protocol governed by `gift_schema_control`:*
1. **Lossless Canary Rollback:** *At any point during Phase 1 (`EXPAND`), terminating all `N+1` pods leaves 100% of mutated rows decodable by `N` pods with zero data loss (`GetPut` + `guard_while_rolling`).*
2. **Zero Blocking DDL Locks:** *Secondary index creation and DBSP materialized view schema upgrades execute as asynchronous blue/green shadow builds from `cutover_lsn` + WAL tail catch-up, followed by an atomic metadata pointer flip in `schema_control_pgno`—zero `ACCESS EXCLUSIVE` or write-blocking stalls.*
3. **Bounded Compaction Progress:** *Every SSTable footer records `schema_epoch_min`, allowing Phase 2 migration to target exclusively SSTables/CoW subtrees containing epoch $N$ rows and skip already-migrated epoch $N+1$ files in $O(1)$.*

---

## 5. Declarative `gift.toml` Configuration, Diagnostics & Formal Verification Matrix

### 5.1 Zero-Magic-Numbers Configuration Schema (`gift.toml`)

All operational ceilings obey Constitution Law 9 and are validated at startup (invalid or out-of-range values fail closed before opening storage files):

```toml
[storage]
backend = "native_gsp2"                  # "postgres" (v1.0 default) | "native_gsp2" (v1.5/v2.0)
io_driver = "io_uring"                   # "io_uring" | "portable_direct" | "sim_disk"
direct_io = true                         # O_DIRECT bypass of OS page cache
page_size_bytes = 16384                  # 4096 | 16384 (GFBT1 page size)
wal_group_commit_max_wait_us = 250       # Max group-commit batching latency
max_wal_record_bytes = 16777216          # 16 MiB ceiling per single WAL record

[storage.buffer_pool]
total_dma_pool_bytes = 2147483648        # 2 GiB registered fixed io_uring slab arena
eviction_policy = "s3_fifo_tenant_fair"  # Scan-resistant per-tenant fair S3-FIFO

[storage.olap]
cas_chunk_bytes = 4194304                # 4 MiB GFCAS2 leaf (Class 1 aligned)
arrow_batch_max_bytes = 2097152          # 2 MiB zero-copy RecordBatch ceiling
stream_ring_cap = 4                      # StreamChan<ArrowBatch, CAP> in [2..=16]
checkpoint_stride_bytes = 67108864       # 64 MiB PersistedCps StreamCheckpoint stride
max_olap_operator_mem_bytes = 67108864   # 64 MiB spill-to-GFSST1 threshold per tenant

[storage.ivm]
enabled = true
max_ivm_trace_bytes_per_tenant = 134217728  # 128 MiB RAM trace cap before LSM spill
watermark_tick_interval_ms = 50             # Bounded CDC -> DBSP micro-tick interval

[storage.compaction]
compaction_max_mb_per_sec = 200          # Upper bound on Lane P2 bandwidth
compaction_min_mb_per_sec = 4            # Floor to prevent L0 starvation
compaction_chunk_bytes = 262144          # 256 KiB per P2 I/O submission
p99_oltp_latency_ceiling_ms = 5          # Feedback controller P0 SLA target
schema_lens_piggyback_enabled = true     # In-flight N -> N+1 migration in Phase 2
```

### 5.2 Class B Diagnostic & Runtime Error Codes (Aligned with Doc `98`)

| Code | Severity | Trigger Condition | Recovery / Fail-Closed Action |
| :--- | :--- | :--- | :--- |
| **`E-STOR-CORRUPT-MAGIC`** | Fatal / Quarantine | Superblock (`GFDB1`), WAL (`GFW1`), B-Tree (`GFB1`), or SSTable (`GFS1`) magic mismatch | Fall back to alternate superblock or quarantine node (`QuarantineGuard`). |
| **`E-INT-CRC-MISMATCH`** | Fatal / Quarantine | `CRC32C` or embedded `pgno` verification failure on DMA read | Never parse corrupt bytes; trap into `Halt(StorageBitRot)` and alert SRE. |
| **`E-STOR-UNSUPPORTED-VER`** | Fatal | On-disk `format_version` newer than binary capability | Refuse mount; preserve disk state untouched. |
| **`E-STOR-TENANT-BOUNDS`** | Fatal (Bug Trap) | Cursor seek attempted outside caller's `TenantCap<'t>` 16-byte prefix | Hard abort transaction; emit critical security telemetry. |
| **`E-OLAP-SCALE-MISMATCH`** | Compile / Load | Parquet/Arrow `Decimal` scale mismatches `RelPlan` `Decimal<S>` | Reject stream open before reading RowGroups. |
| **`E-OLAP-NONCANON-F64`** | Runtime / Ingest | Raw Parquet `f64` contains non-canonical NaN payload under strict mode | Canonicalize to `0x7FF8_0000_0000_0000` or quarantine per policy. |
| **`E-IVM-NON-INCREMENTAL`** | Compile-Time | `RelPlan` containing `bm25`/`vector_knn`/`rrf_fuse` declared `ContinuousMode::Incremental` | Require `ContinuousMode::MicroBatchRefresh` or split query. |
| **`W-STOR-COMPACTION-THROTTLED`** | Operational Warn | Lane P2 pinned at `compaction_min_mb_per_sec` for $> 60\text{s}$ due to P0 SLA pressure | Advisory telemetry for capacity scaling; OLTP remains protected. |

### 5.3 Formal Invariants & Tier 2 DST (`SimDisk`) Verification Matrix

| Formal Theorem / Invariant | Mathematical Statement | Automated Tier 2 DST (`SimDisk`) Harness |
| :--- | :--- | :--- |
| **Theorem S1 (Crash-Consistency)** | $\forall$ crash cuts at 512 B sector granularity, $\mathcal{R}(\text{Disk})$ recovers exact prefix of `FDATASYNC`-committed `Db.Tx`s with zero partial transactions. | `gift test --dst --simdisk-powerloss` (10,000 randomized `ChaCha8Rng` crash seeds across WAL, CoW B-Tree, LSM flush, and superblock flips). |
| **Theorem S2 (Backend Equivalence)** | Native `GSP2` engine produces bit-for-bit identical `RelPlan`, `step_slice`, and `GSP2` resume outcomes as PostgreSQL / `MemDb`. | `gift test --dst --differential-db` (differential oracle running identical workloads on `MemDb` and `NativeGsp2(SimDisk)`). |
| **Theorem S3 ($O(1)$ RAM OLAP)** | Peak streaming RAM $M_{\text{peak}}$ is strictly bounded by $O(1)$ independent of dataset size $N \ge 50\text{ GB}$. | `gift test --dst --olap-oom-fence` (synthetic 50 GB sparse `MemCasStream` executed under a hard 32 MiB `TenantQuota.max_tenant_mem_bytes` cap). |
| **Theorem IVM-1 (DBSP & RLS Soundness)** | $\mathcal{I}(Q^{\Delta}(\Delta D))[t] = Q(\mathcal{I}(\Delta D)[t])$ AND $\Delta D_1|_{\tau} = \Delta D_2|_{\tau} \implies V_{\tau}(\Delta D_1) = V_{\tau}(\Delta D_2)$. | `gift test --dst --ivm-equivalence` (compares incremental DBSP output against full batch `RelPlan` recomputation on every tick, including `ShredSubject` retractions). |
| **Theorem COMP-1 (`N-1/N+1` Online Compaction)** | Concurrent `N`/`N+1` pods + Phase 1/2/3 compaction + mid-compaction power loss preserve `GetPut`, zero zombie PII, and bounded P0 latency. | `gift test --dst --rolling-skew --simdisk-compaction` (mixed-epoch pods + canary rollback + `GFENV1` shred + injected compaction crashes). |

### 5.4 Milestone 43 Track B6 ADR Anchor Summary

- **`ADR-128` (Track B6 — Swappable Native `GSP2` Hybrid Storage, Zero-Copy `GFCAS2` Arrow OLAP, DBSP IVM & Online Compaction):** Locks the pure-design Class B storage, streaming, incremental view, and online compaction architecture strictly underneath Gift v1.0's frozen `std.db` / `std.stream` / `std.analytics` / `RelPlan` / `TenantCap<'t>` interfaces (`+0` keywords, `+0` EBNF productions, `+0` Wall 2 TCB LOC), mandating `O_DIRECT` `io_uring` durability barriers, `SimDisk` Tier 2 DST parity, $O(1)$-RAM `ArrowDmaLease` zero-copy streaming, $\mathbb{Z}$-set DBSP incremental views with physical tenant prefixing, and P99-paced compaction-time `@schema_lens` migration.
