# 104. Class B Distributed Consensus, Multi-Raft, VSR & Multi-Region Architecture (v1.5 / v2.0)

> **Document ID:** `104_CLASS_B_DISTRIBUTED_CONSENSUS_RAFT_PAXOS_VSR_AND_MULTI_REGION.md`  
> **Milestone:** Milestone 43 — Class B Swappable Internals (Track B2: Distributed Consensus & Multi-Region Replication)  
> **Target Release:** Gift v1.5 / v2.0 (Post-v1.0 Swappable Engine Architecture)  
> **Status:** Locked (Pure Design & Formal Specification Only — Zero Implementation Code)  
> **Class A Compatibility Guarantee:** Zero changes to Class A surface syntax (`Doc 97`), `core_m0` ABI (`Doc 94`), `GFC1 v2` Wall 2 TCB (`Doc 95`), `GSP2` wire format (`Doc 58`, `Doc 70`), `RelPlan` RLS semantics (`Doc 102`), or Distributed Soundness Theorems `D1`–`D4` (`Doc 96`).  
> **Cross-References:**  
> - `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` 160-byte `CpsTenantHeader` MAC, canonical `(tenant_id, type_hash, entity_id)` lock ordering)  
> - `70_V1_LOCK_PERSISTED_CPS_PARALLEL_RACE_COMPENSATE_SOUNDNESS.md` (`GSP2` Branch Ledger, monotone branch lattice, single-winner `race` CAS)  
> - `94_FORMAL_MVS2A_OWNERSHIP_STACK_BOUND_AND_PERCEUS_PROOF.md` (`core_m0` $\le 16\text{ KB}$ static stack bound, zero-heap Zone A execution)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Theorems `D1`–`D4`, Recovery Algebra Laws `R1`–`R8`, `E2` Outbox fencing, CALM barriers)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Registry v3)  
> - `102_FORMAL_QUERY_ALGEBRA_RELPLAN_AND_RLS_ISOLATION_PROOF.md` (`TenantCap` mandatory RLS pushdown)  
> - `ADR_PART4_DISTRIBUTED_DATA_AND_OPS.md` (`ADR-029`–`ADR-036`: Outcome/Idempotency lattices, `E2` Outbox, `stream.seal`, `EscrowQuota`, `LocalHome`)

---

## 1. Class B Swappable Engine Architecture & Class A Preservation Contract

Gift v1.0 ships on a battle-tested single-region ACID relational substrate (PostgreSQL + Patroni/Raft, `Doc 58`). Milestone 43 Track B2 specifies Gift v1.5/v2.0's **Class B swappable distributed consensus and multi-region replication engines** that sit strictly underneath the frozen Class A contracts of `std.db`, `PersistedCps<S>`, and `E2.Outbox`.

Every engine defined in this specification is a **behavioral refinement** of the v1.0 abstract ACID store $\mathcal{S}_{\text{PG}}$ (`Doc 96 §1.1`). A Zone A `core_m0` financial state machine or Zone B durable workflow compiles once against Class A semantics and executes identically—with zero source changes and zero Wall 2 TCB expansion—across PostgreSQL, TigerBeetle-style VSR, Multi-Raft, and Geo-Distributed CALM/Escrow clusters.

### 1.1 Abstract Swappable Engine Boundary (`ConsensusStorageContract`)

Every Class B storage and consensus engine $\mathcal{E}$ MUST expose five atomic, mathematically specified primitives to the Gift L4 runtime:

| Primitive | Formal Behavioral Contract | Class A Consumer |
| :--- | :--- | :--- |
| **`commit_tx(W, R, F_exp)`** | Atomically commits write-set $W = (\Delta D_{\text{ent}}, \Delta F_{\text{cps}}, \Delta B_{\text{ledger}}, \Delta \mathcal{Q}_{\text{outbox}})$ iff all read-set version/predicate guards $R$ hold and the active lease fence satisfies $f_{\text{cur}} = F_{\text{exp}}$; otherwise aborts with zero partial visibility. | `std.db` (`Db.Tx`), `PersistedCps` checkpoints, `E2.Outbox` `PENDING` enqueue |
| **`mint_fence(scope)`** | Returns a strictly monotonic 64-bit `FencingToken(u64)` within `scope` across all leader elections, view changes, shard splits, and regional handovers: $t_1 <_{\text{hb}} t_2 \implies f_1 < f_2$. | `PersistedCps` lease claim, `E2.Outbox` `DISPATCHING(fence)` pre-send lock |
| **`read_linearizable(K, mode)`** | Returns the exact state of canonical keys $K \subseteq \mathcal{K}$ reflecting all commits acknowledged prior to invocation (`mode = Strict` or `LeaseRead` under `CLOCK_BOOTTIME` bound), or fails closed (`FenceExpired` / `QuorumUnavailable`). | `std.db` reads, `SliceLoader`, `stream.seal(Quorum)` |
| **`apply_deterministic_batch(B)`** | For Zone A VSR engines only: replicates a batch $B$ of pure `core_m0` `step` / `step_slice` commands to a storage-fault-tolerant quorum and executes them deterministically on every replica with zero heap allocation. | Zone A sharded ledgers (`Account::step`, `step_slice`) |
| **`sync_snapshot(range, root_hash)`** | Transfers a Merkle-verified, `GSP2`-MAC-intact state checkpoint to a lagging, recovering, or newly split replica without violating tenant isolation (`TenantCap`). | Replica recovery, dynamic shard split, region handover |

### 1.2 Engine Selection & Workload Placement Matrix

Gift v1.5/v2.0 supports heterogeneous cluster deployments where Zone A ledgers, Zone B general workflows, and Geo-Distributed state co-exist under unified `std.db` and `std.durable` APIs:

| Engine Tier | Consensus & Storage Protocol | Consistency Model | Fault Tolerance Model | Target Gift Workload | Typical Write Latency |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **v1.0 Baseline** | PostgreSQL + Patroni (Raft) | Serializable / Row-Lock ACID | Crash-stop ($f$ nodes) | Single-region startups, general CRUD & workflows | 1–5 ms (intra-AZ) |
| **v1.5/v2.0 Zone A Engine (§2)** | **TigerBeetle-Style VSR** (Viewstamped Replication Revisited + PAR) | **Strict Serializability** (External Consistency) | **Crash + Storage Faults** (bit rot, torn/misdirected writes, lost `fsync`) | High-throughput Zone A sharded financial ledgers, clearing, settlement | 0.5–2 ms batched (100k–1M+ ops/s per shard) |
| **v1.5/v2.0 Zone B Engine (§3)** | **Multi-Raft** (Dynamic Range Split/Merge + `CLOCK_BOOTTIME` Leases) | **Strict Serializability** (per-shard & 2PC cross-shard) | Crash-recovery ($f$ nodes per Raft group) | Multi-tenant Zone B `PersistedCps`, Branch Ledger, `E2.Outbox`, `RelPlan` | 2–8 ms single-shard; 6–20 ms cross-shard 2PC |
| **v2.0 Multi-Region Engine (§4)** | **CALM + EscrowQuota + Local-Home Sharding** | **Explicit Hybrid**: AP (Tier 0), CP-Invariant/AP-Local (Tier 1), CP-Home/Global Barrier (Tier 2) | Regional outages + arbitrary WAN partitions | Global active-active SaaS, multi-region payments, inventory, quotas | **0 WAN RTT** (Tiers 0, 1, 2-Local); **1–2 WAN RTT** (Global Barrier / Borrow) |

### 1.3 Class A Refinement Invariant

Every Class B engine MUST preserve all four M42 distributed soundness theorems (`Doc 96 §1.3`):
1. **Theorem D1 (`PersistedCps` Weak Bisimulation):** No consensus failover, view change, shard split, or region handover may expose a half-committed `GSP2` frame, duplicate a non-idempotent step, or corrupt the monotone Branch Ledger.
2. **Theorem D2 (Canonical Lock Order Deadlock Freedom):** Cross-entity and cross-shard locking MUST strictly respect the canonical total order on `(tenant_id, type_hash, entity_id)`.
3. **Theorem D3 (Axiom A2 Cross-Epoch Migration Safety):** Replicated logs and snapshots MUST carry immutable `epoch` and `schema_hash` headers; replicas at Epoch $N$ MUST NEVER apply or claim state transitions tagged `epoch > N`.
4. **Theorem D4 (`E2.Outbox` & CALM Soundness):** An `E2` side effect MUST NEVER touch an external socket until its `DISPATCHING(fence_token)` state transition is durably committed to a failover-surviving consensus quorum.

---

## 2. TigerBeetle-Style Viewstamped Replication Revisited (VSR) for Zone A Sharded Financial Ledgers

For Zone A financial ledgers—where double-entry `@conservation`, deterministic replay, sub-millisecond tail latency, and immunity to silent disk corruption are paramount—Gift v1.5/v2.0 provides a dedicated **TigerBeetle-Style VSR** engine.

### 2.1 Architectural Rationale: Why VSR Over Raft/Paxos for Zone A

1. **Deterministic Batch-Oriented State-Machine Replication:** Zone A `core_m0` transitions (`Account::step`, `step_slice`) are pure, bounded-time, zero-allocation functions. Replicating compact command batches (`Prepare` messages containing up to $B_{\max}$ commands) and executing `core_m0` deterministically on all replicas minimizes network amplification and eliminates nondeterministic lock-table divergence.
2. **Storage-Fault Tolerance as a First-Class Primitive:** Classic Raft and Paxos assume a *crash-stop* or *crash-recovery* model where local disks are reliable once `fsync` returns. In production fleets, disks exhibit silent bit rot, torn writes, misdirected writes, phantom writes, and firmware write-cache lies. Following the Protocol-Aware Recovery (PAR / Ctrl) model pioneered by TigerBeetle, Gift's VSR engine treats local storage faults identically to network packet loss—repairing corrupt local sectors from healthy quorum peers rather than silently propagating corruption or halting the cluster.
3. **Zero-Allocation Hot Path Alignment:** VSR's static ring buffers, fixed-size message headers, and pre-allocated storage grids match `core_m0`'s $\le 16\text{ KB}$ static stack bound and zero-heap execution model (`Doc 94`), eliminating GC pauses and allocator fragmentation spikes.

### 2.2 Cluster Topology, Views & Normal-Case Protocol

A Zone A VSR shard consists of a static replica group $R = \{0, 1, \dots, N-1\}$ (typically $N = 3$ or $N = 5$, or even-numbered $N = 6$ with flexible quorums; see §2.3.3).

#### 2.2.1 Deterministic View & Primary Assignment
- Every replica maintains a durable monotonic view number $v \in \mathbb{N}$ and status $s \in \{\mathsf{Normal}, \mathsf{ViewChange}, \mathsf{Recovering}, \mathsf{StateSync}\}$.
- Primary assignment is purely deterministic with zero election races:
  $$p(v) = v \bmod N$$
- **Monotonic Fencing Token Packing:** Every committed operation $\mathsf{op} \in \mathbb{N}$ in view $v$ yields a globally unique, strictly increasing 64-bit `FencingToken`:
  $$\mathsf{FencingToken}(v, \mathsf{op}) \;=\; (v \ll 40) \;\mid\; (\mathsf{op} \mathbin{\&} \mathsf{0xFF\_FFFF\_FFFF})$$
  supporting up to $2^{24}$ view changes ($> 16.7\text{M}$) and $2^{40}$ operations ($\approx 1.1 \times 10^{12}$ batches) per view. Whenever a view change occurs ($v' > v$), the new view's `FencingToken` strictly dominates all tokens ever issued in view $v$, automatically fencing stale `E2.Outbox` dispatchers and `PersistedCps` workers.

#### 2.2.2 Normal-Case Pipelined Replication
1. **Batch Ingress & Client Session Deduplication:** The primary $p(v)$ aggregates incoming Zone A `core_m0` requests into a fixed-cap batch (`<= 8,192` ledger transfers or `<= 256` `step_slice` invocations), tagged with `(client_id, session_id, request_num)` for exact-once client deduplication.
2. **Cryptographic Hash-Chaining (`Prepare`):** For slot $\mathsf{op} = \mathsf{op}_{\text{prev}} + 1$, the primary computes:
   - `body_checksum` $= \mathcal{H}_{\text{BLAKE3-128}}(\text{batch\_bytes})$
   - `parent_checksum` $= \text{header}[\mathsf{op}-1].\text{checksum}$
   - `header_checksum` $= \mathcal{H}_{\text{BLAKE3-128}}(\text{view} \,\|\, \mathsf{op} \,\|\, \text{commit} \,\|\, \text{parent\_checksum} \,\|\, \text{body\_checksum} \,\|\, \text{epoch})$
   The primary writes the `Prepare` to its own Direct-I/O WAL and simultaneously pipelines `Prepare` messages to backup replicas (up to a bounded pipeline depth $P_{\max}$, e.g. $P_{\max} = 32$, preventing unbounded memory growth).
3. **Backup Durability & `PrepareOk`:** Each backup validates `header_checksum`, `body_checksum`, `view == local_view`, and `parent_checksum` linkage, writes the entry to its Direct-I/O WAL (`O_DIRECT` + `fdatasync`), and returns `PrepareOk(v, op, checksum, replica_id)`.
4. **Quorum Commit & Deterministic Execution:** Once the primary receives $Q_r - 1$ matching `PrepareOk` messages (forming replication quorum $Q_r$ including itself) AND all prior slots $\le \mathsf{op} - 1$ are committed:
   - The primary advances `commit_number = op`.
   - The primary executes the batch deterministically through the `core_m0` state machine (§2.4), updating the in-memory/grid state and appending any resulting `E2.Outbox` `PENDING` frames.
   - Replies are returned to clients; `commit_number` is piggybacked on subsequent `Prepare` and periodic `Commit` heartbeat messages so backups execute the identical deterministic state-machine transition.

### 2.3 Storage-Fault Tolerance & Protocol-Aware Recovery (PAR)

Gift's VSR engine assumes that **any single replica's local disk may silently corrupt, drop, tear, or misdirect any sector at any time**.

#### 2.3.1 On-Disk Layout (Direct I/O, Zero Page Cache)
Every VSR replica operates directly on a pre-allocated raw block file or NVMe namespace opened with `O_DIRECT | O_DSYNC` (bypassing the OS page cache to eliminate silent write-back caching and opaque dirty-page eviction):

1. **4-Copy Quorum Superblock:** Four physically separated superblock sectors (`SB[0..3]`) store `(sequence, view, op_checkpoint, checkpoint_root_hash, vsr_headers_checksum, cluster_id, replica_id, epoch)`. Superblock updates alternate across copies; on boot, the replica selects the highest valid `sequence` supported by a superblock checksum quorum ($\ge 2$ intact copies or highest intact copy validated against peer headers).
2. **Ring-Buffered Checksummed WAL:** Fixed-size ring buffer of `(HeaderRing, PrepareRing)` storing recent uncommitted and uncheckpointed `Prepare` slots. Every slot is doubly authenticated by its `header_checksum` and `parent_checksum` chain.
3. **Content-Addressed Immutable Grid (LSM / B-Tree Forest):** Committed Zone A ledger state and `GSP2` / `E2.Outbox` tables reside in fixed-size (e.g., 64 KiB) immutable blocks. Every block pointer carries `(block_address, block_checksum)`. Reading a block whose content fails `block_checksum` does **not** crash the replica or return corrupted state; instead, it triggers asynchronous **Grid Repair** from a healthy peer holding the identical deterministic checkpoint.

#### 2.3.2 Protocol-Aware Recovery (PAR) & Nack Quorum Safety
A classic subtle bug in naive crash-recovery protocols is treating a corrupted local WAL slot as "never written": if a replica forgets a slot it previously acknowledged with `PrepareOk`, a subsequent view change could lose a committed operation!

Gift's VSR engine enforces strict **PAR Nack Discipline**:
- **Distinguishing Corrupt/Torn vs. Unwritten:** Every WAL slot has a three-state local classification on boot: `Valid(header)`, `Corrupt(slot_idx)` (checksum mismatch / torn write), or `Blank(slot_idx)`.
- **Targeted Peer Repair:** Upon detecting `Corrupt(slot_idx)`, the replica MUST NOT participate in view-change truncation for `slot_idx`. Instead, it issues `RequestPrepare(slot_idx, expected_checksum)` to peers. Because the operation was replicated to $Q_r$ nodes, at least $Q_r - 1$ healthy peers retain the intact bytes (or have checkpointed past it).
- **Nack Quorum Rule:** A view-change primary may only discard/truncate an uncommitted tail slot $\mathsf{op}$ if a **Nack Quorum** of $Q_{\text{nack}} = N - Q_r + 1$ replicas affirmatively prove (via intact, uncorrupted WAL headers) that they never prepared $\mathsf{op}$ in any prior view. If corruptions prevent forming either a valid `Prepare` or a valid `Nack Quorum`, the replica enters `FailClosed(Halt)` rather than risking silent ledger divergence.

#### 2.3.3 Flexible Quorums (View-Change vs. Replication)
To optimize both write latency and fault resilience (including even-sized clusters such as $N = 6$ across 3 AZs with 2 replicas per AZ):
- Replication quorum $Q_r$ and View-Change quorum $Q_v$ MUST satisfy:
  $$Q_r + Q_v > N \qquad \text{and} \qquad Q_v \ge \left\lfloor \frac{N}{2} \right\rfloor + 1$$
- Standard configurations:
  - **$N = 3$:** $Q_r = 2, Q_v = 2$ (tolerates 1 node/disk fault).
  - **$N = 5$:** $Q_r = 3, Q_v = 3$ (tolerates 2 node/disk faults).
  - **$N = 6$ (3 AZs $\times$ 2 nodes):** $Q_r = 3, Q_v = 4$ (replication completes with only 3 nodes—surviving an entire AZ outage + 1 slow node on the write path—while view change intersects every possible replication quorum because $3 + 4 = 7 > 6$).

#### 2.3.4 View Change & Deterministic State Sync
- **View Change (`StartViewChange` $\to$ `DoViewChange` $\to$ `StartView`):** Triggered when a backup's `CLOCK_BOOTTIME` primary-heartbeat timeout expires. Replicas increment $v \to v+1$, broadcast `StartViewChange(v+1)`, and upon receiving $Q_v - 1$ matching messages send `DoViewChange(v+1, log_suffix_headers, last_normal_view, op, commit)` to the new deterministic primary $p(v+1)$. Once $p(v+1)$ collects $Q_v$ `DoViewChange` messages (including itself), it selects the log suffix with the highest `(last_normal_view, op)`, repairs any missing/corrupt body payloads via peer fetch, updates its superblock, and broadcasts `StartView`.
- **State Sync (Checkpoint Transfer):** When a replica falls behind the cluster's `op_checkpoint` (WAL wrapped), it enters `StateSync`: it fetches the latest quorum-certified `Superblock` (`checkpoint_root_hash`), walks the deterministic Merkle tree of the Grid to identify differing 64 KiB blocks, fetches only missing/corrupt blocks from peers, verifies every block's `BLAKE3` checksum against `checkpoint_root_hash`, and atomically installs the superblock before rejoining `Normal` mode.

### 2.4 Zero-Alloc Zone A `core_m0` Deterministic State-Machine Integration

The VSR commit loop directly drives Gift's verified Zone A `core_m0` kernel (`Doc 94`, Large State Pattern A & Pattern B):

1. **Deterministic Input Framing:** Every committed VSR batch carries canonical `GFCBOR1`-encoded events plus a deterministic `StepCtx` derived exclusively from the VSR `Prepare` header:
   - `logical_ts`: Primary's monotonic timestamp committed in the `Prepare` header (identical on all replicas).
   - `rng_seed`: $\mathcal{H}_{\text{BLAKE3}}(\text{cluster\_id} \,\|\, v \,\|\, \mathsf{op})$ feeding `ChaCha8Rng` (bit-exact across all replicas).
   - `fence_token`: $\mathsf{FencingToken}(v, \mathsf{op})$.
2. **Pre-Allocated Working-Set Execution:** For each `step_slice` event in the batch:
   - The VSR state machine sorts `event.touched_keys()` in canonical `(tenant_id, type_hash, entity_id)` order (up to $W \le 16$ entities).
   - It loads the $W$ entity states from the Grid into a pre-allocated, statically sized `WorkingSet<K, V, W>` slab (zero `malloc`/`free`; host stack strictly $\le 16\text{ KB}$).
   - It invokes `step_slice(&ws, &event, OneShotLease<StepCap>, &mut scratch)`.
   - Only entries marked in `scratch.dirty_mask: u32` are written back to the in-memory Grid write buffer.
3. **Atomic `@conservation` & `E2.Outbox` Commit:**
   - Any `E2.Outbox` `PENDING` effects emitted in `scratch.outbox` are written into the shard's deterministic outbox table within the **exact same** `op` execution.
   - Because `core_m0` transitions are Tier-1 SMT-proven to conserve value across $W$ (`QF_LIA` frame rule), every VSR checkpoint deterministically preserves global shard `@conservation` bit-for-bit across all $N$ replicas.
4. **Cross-Shard Zone A Transfers (Two-Phase Pending Ledger Protocol):**
   - Transfers between two VSR shards $S_A$ and $S_B$ never hold cross-shard VSR locks across the state-machine loop. Instead, they execute via TigerBeetle-style **Two-Phase Pending Transfers** wrapped in Gift's `std.durable` Saga:
     1. *Phase 1 (Reserve):* Shard $S_A$ commits `PendingDebit(tx_id, amount, timeout_ts)` (moving `amount` from `available` to `pending_out`, conserving `available + pending_out = const`).
     2. *Phase 2 (Credit):* Shard $S_B$ commits idempotent `Credit(tx_id, amount)` keyed by `tx_id`.
     3. *Phase 3 (Post/Void):* Shard $S_A$ commits `PostPending(tx_id)` (finalizing debit) on ack, or `VoidPending(tx_id)` after `timeout_ts` + reconciliation if Phase 2 never committed.
   - At every single instant across crashes and partitions, $\sum \text{accounts} + \sum \text{pending\_escrow} = \text{const}$.

---

## 3. Multi-Raft & Partitioned Consensus for General Zone B Workloads

While Zone A financial ledgers benefit from VSR's rigid fixed-schema batching and Direct-I/O grid, general Zone B workloads (`PersistedCps<S>`, `GSP2` Branch Ledgers, `E2.Outbox` queues, `RelPlan` tenant tables, and heterogeneous aggregates) require elastic horizontal scaling, dynamic key-range rebalancing, and ad-hoc multi-key transactions. Gift v1.5/v2.0 serves these workloads via a **Multi-Raft** engine.

### 3.1 Partitioned Keyspace & Canonical Prefix Co-Location

The global keyspace $\mathcal{K}$ is a single lexicographically ordered byte space structured strictly around Gift's canonical lock key (`Doc 58 §2.2`, `Doc 96 Theorem D2`):
$$k \;=\; (\,\mathsf{tenant\_id}\,[16\text{B}] \;\|\; \mathsf{table\_namespace}\,[2\text{B}] \;\|\; \mathsf{type\_hash}\,[32\text{B}] \;\|\; \mathsf{entity\_id}\,)$$

- **Contiguous Ranges (`RaftGroup`):** The keyspace is partitioned into contiguous, non-overlapping ranges $R_i = [k_{\text{start}}^{(i)}, k_{\text{end}}^{(i)})$. Each range is replicated by an independent Raft consensus group ($N = 3$ or $N = 5$) with its own Raft log, leader, term, and snapshot lifecycle.
- **Meta-Range (`Range 0`):** A dedicated, always-replicated system Raft group stores the authoritative `RangeDescriptor` directory:
  $$\mathsf{RangeDescriptor} \;=\; \langle\, \mathsf{range\_id},\; [k_{\text{start}}, k_{\text{end}}),\; \mathsf{range\_epoch},\; \mathsf{replicas}[N],\; \mathsf{home\_region} \,\rangle$$
  Router caches on Zone B worker nodes cache descriptors optimistically and refresh immediately upon receiving `EpochMismatch(latest_descriptor)`.
- **Tenant Prefix Co-Location:** Because `tenant_id` is the most significant prefix of every key, a tenant's entity rows (`D_ent`), `PersistedCps` frames (`F_cps`), Branch Ledger (`B_ledger`), and `E2.Outbox` rows (`O_outbox`) naturally co-locate in the same Raft group (for small/medium tenants) or a contiguous set of Raft groups (for mega-tenants). This keeps the majority of `PersistedCps` checkpoints and `E2.Outbox` enqueues as **single-Raft-group commits** (zero 2PC overhead) while guaranteeing that `TenantCap` RLS range scans (`Doc 102`) touch only Raft groups intersecting `[tenant_id, tenant_id + 1)`.

### 3.2 Dynamic Shard Splitting & Merging (Epoch-Fenced, Zero-Downtime)

#### 3.2.1 Dynamic Shard Split Protocol
Splits trigger automatically when a range exceeds its size budget (default `128 MiB`), sustained write QPS threshold, or when a hot tenant isolates onto its own range.

1. **Tenant-Boundary Preference:** The split-key selector first searches for a `tenant_id` boundary within the middle 50% of the range's key distribution to preserve single-shard tenant locality. If a single mega-tenant dominates the range, it splits on `(tenant_id, type_hash, entity_id)` midpoint.
2. **Atomic Raft Split Entry:** The parent range leader proposes `SplitCommand(split_key, new_range_id, expected_epoch)` through its Raft log.
3. **Deterministic Commit Point ($i_{\text{split}}$):** Every replica of the parent range applies `SplitCommand` identically at Raft log index $i_{\text{split}}$:
   - Parent range updates its descriptor to $[k_{\text{start}}, k_{\text{split}})$ and increments `range_epoch` ($e \to e + 1$).
   - Child range $R_{\text{child}} = [k_{\text{split}}, k_{\text{end}})$ is instantiated on the same initial replica set with `child_epoch = 1`, inheriting the exact MVCC/LSM snapshot view at $i_{\text{split}}$ (zero data copy via copy-on-write LSM/MVCC prefix views).
   - The parent leader registers the updated descriptors in `Range 0` (Meta-Range).
4. **Epoch-Fenced Stale Request Rejection:** Any in-flight client or 2PC coordinator request targeting $k \ge k_{\text{split}}$ with stale `range_epoch = e` is deterministically rejected with `EpochMismatch(parent_desc, child_desc)`—never applied to the wrong shard.
5. **Rebalancing:** Once split, the cluster placement controller asynchronously transfers replicas of $R_{\text{child}}$ to under-utilized nodes via standard Raft `AddLearner` $\to$ `SnapshotSync` $\to$ `PromoteVoter` $\to$ `RemoveVoter` (joint consensus / single-node membership change).

#### 3.2.2 Dynamic Shard Merge Protocol
When two adjacent ranges $R_L = [a, b)$ and $R_R = [b, c)$ remain below low-water size/QPS thresholds for a sustained hysteresis window:
1. **Replica Alignment:** Placement controller aligns $R_R$'s replica set to match $R_L$'s replica set.
2. **Freeze Right Range (`PrepareMerge`):** $R_R$ commits a `PrepareMerge(target = R_L, epoch_R)` entry in its Raft log. After this index, $R_R$ rejects all new writes and drains any active local 2PC intents or `DISPATCHING` lease claims.
3. **Atomic Absorption (`CommitMerge`):** $R_L$ commits `CommitMerge(source = R_R, snapshot_at_freeze, new_epoch = max(e_L, e_R) + 1)` extending its upper bound to $[a, c)$ and atomically absorbing $R_R$'s state and Meta-Range entry.
4. **Teardown:** $R_R$'s Raft group is tombstoned and garbage-collected once `CommitMerge` is durable on a quorum of $R_L$.

### 3.3 Lease-Reads with `CLOCK_BOOTTIME` Bounded Drift

To serve linearizable Zone B reads (`std.db`, `SliceLoader`, `PersistedCps` state loads) in **0 extra quorum RTTs** without ever trusting wall-clock `CLOCK_REALTIME` (which jumps backward/forward under NTP slews or leap seconds):

#### 3.3.1 Monotonic Clock & Drift Model
- Every node measures lease intervals strictly via `CLOCK_BOOTTIME` (Linux `CLOCK_BOOTTIME` / equivalent OS monotonic clock that **continues advancing during VM suspend, live migration, and host sleep**—unlike `CLOCK_MONOTONIC` which freezes during suspend).
- Hardware crystal frequency drift relative to real time is bounded by $\rho_{\max}$ (default $\rho_{\max} = 5 \times 10^{-4}$, i.e., 500 ppm—over $5\times$ wider than typical quartz oscillator drift).
- A guard margin $\delta_{\text{guard}}$ (default $50\text{ ms}$) absorbs OS scheduler preemption and kernel timer slack.

#### 3.3.2 Leader Lease Acquisition & Self-Fencing Formula
1. **Lease Heartbeat:** Leader $L$ records its local `CLOCK_BOOTTIME` $t_{\text{send}}$ immediately *before* broadcasting a Raft heartbeat / `AppendEntries(term, lease_seq)` to followers.
2. **Follower Election Promise:** Upon receiving a valid heartbeat from the current term's leader, each follower resets its local election timer using `CLOCK_BOOTTIME` for duration $L_{\text{lease}}$, promising not to grant a vote to any candidate for at least $L_{\text{lease}}$ on its own `CLOCK_BOOTTIME`.
3. **Leader Safe Local Read Window:** Once $L$ receives quorum acknowledgments for `lease_seq`, its guaranteed linearizable local read deadline is:
   $$t_{\text{safe}} \;=\; t_{\text{send}} + \frac{L_{\text{lease}}}{1 + \rho_{\max}} - \delta_{\text{guard}}$$
4. **Zero-RTT Linearizable Read Execution:** For any read arriving at $t_{\text{now}} \le t_{\text{safe}}$:
   - Leader verifies it has applied at least one entry in its current term (`apply_index >= term_start_index`, ensuring all prior committed writes are reflected in its local state machine).
   - Leader serves the read directly from local memory/MVCC storage in **0 network RTTs**.
5. **Automatic Self-Fencing on Pause/Freeze:** If a `SIGSTOP`, GC stall, or VM live-migration freeze causes $t_{\text{now}} > t_{\text{safe}}$, the leader **immediately self-fences**—refusing all local reads and writes until it either renews the lease via a fresh quorum heartbeat or steps down.
6. **Adaptive Lease Sizing:** $L_{\text{lease}}$ adapts smoothly to network tail latency via $\text{clamp}(\text{EWMA}_{\text{rtt}} + 4 \cdot \text{MAD}_{\text{rtt}}, [L_{\min}, L_{\max}])$ (e.g., $[500\text{ ms}, 5000\text{ ms}]$) with heartbeat interval $h = L_{\text{lease}} / 3$.

### 3.4 Fencing Tokens & `E2.Outbox` / `PersistedCps` Integration

- Every Raft group exports a strictly monotonic 64-bit `FencingToken`:
  $$\mathsf{FencingToken}(\mathsf{term}, \mathsf{index}) \;=\; (\mathsf{term} \ll 40) \;\mid\; (\mathsf{index} \mathbin{\&} \mathsf{0xFF\_FFFF\_FFFF})$$
- **Pre-Send `DISPATCHING` Fence (`Doc 96 Theorem D4`):** Before any Zone B worker writes an `E2` request to an external socket, it commits `PENDING -> DISPATCHING(fence_token)` through the owning Raft group. The Raft state machine enforces `incoming_fence > high_water_fence` atomically at apply time.
- **Stale Worker Fencing:** If a partitioned worker wakes up after a 60s freeze and attempts to checkpoint `PersistedCps` or acknowledge an `E2.Outbox` row with a stale `fence_token`, the Raft state machine deterministically rejects the commit with `FencedOut`, forcing immediate worker abort without corrupting durable state.

### 3.5 Cross-Shard Transactions & Canonical `(tenant_id, type_hash, entity_id)` Lock Ordering

When a Zone B `Db.Tx` or multi-aggregate `step_slice` spans keys across $m > 1$ Raft groups ($R_1, \dots, R_m$), Multi-Raft executes a **Pipelined Parallel 2PC** protocol that strictly preserves Gift's M42 **Theorem D2 (Deadlock Freedom)**:

1. **Canonical Key Sorting & Anchor Selection:**
   - All statically declared touched keys $K = \{k_1, \dots, k_n\}$ are deduplicated and sorted in strict ascending `Ord` order on `(tenant_id, type_hash, entity_id)`:
     $$k_1 < k_2 < \dots < k_n$$
   - The Raft group owning the canonical minimum key $k_1$ is designated the **Transaction Anchor Group** ($R_{\text{anchor}}$). No external coordinator database is required.
2. **Transaction Record & Write Intents:**
   - The coordinator writes `TxRecord(tx_id, status = PENDING, participants = [R_1..R_m], commit_hlc, ttl)` in $R_{\text{anchor}}$ and stages provisional **Write Intents** (`Intent(k_j, new_val, tx_id, anchor_key = k_1)`) across participating Raft groups.
   - **Deadlock-Free Lock Acquisition:**
     - *Static `step_slice` / Pre-Declared `Db.Tx`:* Because every transaction acquires exclusive intents strictly in ascending canonical order $k_1 < k_2 < \dots < k_n$, the global distributed Wait-For Graph (WFG) is a strict DAG—deadlock is mathematically impossible (Theorem D2).
     - *Dynamic Interactive `Db.Tx` (where a later query discovers an unpredicted key $k' < k_{\text{held}}$):* To guarantee zero distributed deadlocks even when dynamic keys violate static pre-sorting, lock conflict resolution uses deterministic **Wound-Wait / Priority Abort** ordered by `(tx_priority, start_hlc, tx_id)`: an older transaction wounds/aborts a younger holder or a younger transaction restarts with backoff (`ChaCha8Rng` full jitter), never forming a wait cycle.
3. **Atomic Commit Point (1 Raft Commit):**
   - Once all participating Raft groups acknowledge their provisional Write Intents (and verify `range_epoch` and `FencingToken`), the coordinator issues a single atomic Raft commit to $R_{\text{anchor}}$ flipping `TxRecord.status` from `PENDING` to `COMMITTED` at timestamp `commit_hlc`.
   - The transaction is now **durably committed and externally linearizable**; the coordinator immediately replies `Ok` to the caller.
4. **Asynchronous Intent Resolution & Read-Time Recovery:**
   - Participating Raft groups asynchronously convert `Intent` rows into finalized MVCC versions (`ResolveIntent`).
   - If another transaction reads a key with an unresolved `Intent(tx_id, anchor_key)` before background cleanup finishes, it inspects `TxRecord(tx_id)` at $R_{\text{anchor}}$: if `COMMITTED`, it observes the intent's value; if `ABORTED` or expired, it ignores and cleans up the intent; if `PENDING`, it waits/wounds per the deterministic conflict rule.
5. **Consistent Multi-Shard `RelPlan` Scans (`Doc 102`):**
   - Read-only `TenantCap`-scoped `RelPlan` queries spanning multiple Raft groups read at a single Hybrid Logical Clock (HLC) snapshot timestamp `read_ts` (bounded by uncertainty window $\varepsilon_{\text{HLC}}$). If a shard encounters an intent with $t_{\text{intent}} \in [\text{read\_ts}, \text{read\_ts} + \varepsilon_{\text{HLC}}]$, it performs a deterministic **read-restart** at `read_ts' = t_intent + 1` (CockroachDB-style uncertainty restart) to preserve strict serializability.

---

## 4. Geo-Distributed Active-Active via CALM + Escrow + Local-Home Sharding

The CAP Theorem and the speed of light ($c_{\text{fiber}} \approx 200\text{ km/ms}$, yielding $40\text{–}180\text{ ms}$ inter-continental WAN RTT) cannot be engineered away. Instead of pretending global strong consistency is free—or silently sacrificing invariants with untyped LWW—Gift v2.0 encodes the **CAP boundary directly into the type system and Class B multi-region engine** via a **3-Tier Coordination Funnel**.

### 4.1 The Three-Tier Geo-Distributed Coordination Funnel

```
  Incoming Multi-Region Request
               │
               ├──► Tier 0: Monotonic / Join-Semilattice (std.calm)
               │      • 0 WAN RTT (Local Commit + Async Anti-Entropy)
               │      • AP / Strong Eventual Consistency (CALM Theorem)
               │
               ├──► Tier 1: Conserved Supply / Budget (EscrowQuota<R, C>)
               │      • 0 WAN RTT on ~99.5% Fast Path (Local Escrow Spend)
               │      • Global @conservation ALWAYS holds (even under WAN partition)
               │      • Async Watermark Top-Up | 1 WAN RTT Borrow or FailClosed
               │
               └──► Tier 2: Non-Monotonic / Entity-Authoritative (LocalHome<R>)
                      • 0 WAN RTT for Home-Resident Entities (Intra-Region Quorum)
                      • Explicit CrossRegionCall / Fenced Home Migration
                      • Global Non-Monotonic Invariants → Explicit stream.seal(Quorum)
                        (1–2 WAN RTT CP Barrier; fails closed on WAN partition)
```

#### 4.1.1 Tier 0: Monotonic & CRDT Operations (`std.calm` — 0 WAN RTT)
- **Supported Types:** Sealed join-semilattice combinators (`Max`, `Min`, `SetUnion`, `MapUnion`, `GCounter`, `Lww<T, Hlc>`, `Product`) whose Associativity, Commutativity, and Idempotence (ACI) are proven via `GFC1 v2` self-composition or mandatory DST property verification (`ADR-035`).
- **Execution:** Any region $r \in \mathcal{R}$ accepts writes locally into its regional Raft/VSR store in **0 WAN RTT**.
- **Anti-Entropy Propagation:** Regional engines asynchronously exchange delta-state / Merkle-tree diffs over persistent regional CDC streams. Because $\sqcup$ is ACI, arbitrary reordering, duplication, or prolonged WAN partitions converge deterministically to the exact same state once connectivity heals.
- **Safety Boundary:** Non-monotonic observations (`negate`, `exact_count`, `threshold_below`) are **statically forbidden** on open `Stream<T, Monotone>` values without crossing an explicit Tier 2 barrier (§4.1.4).

#### 4.1.2 Tier 1: Escrow-Budget Conservation (`EscrowQuota<R, C>` — 0 WAN RTT Fast Path)
For globally conserved quantities (inventory stock, API rate-limit budgets, tenant credit limits, treasury liquidity pools) where global `@conservation` MUST NEVER be violated even under a total WAN partition, Gift v2.0 implements the **O'Neil Escrow / Demarcation Protocol** natively in the Class B engine:

- **Global Conservation Invariant:** A total conserved supply $S$ is partitioned across a central reserve $E_0 \ge 0$ and per-region local escrow buckets $E_r \ge 0$ ($r \in \mathcal{R}$):
  $$S \;=\; E_0 \;+\; \sum_{r \in \mathcal{R}} E_r \;+\; \sum_{t \in \text{InFlight}} \text{amount}(t), \qquad \forall r.\; E_r \ge 0$$
- **0-WAN-RTT Local Spend:** A regional transaction in `Db.Tx<LocalHome<R>>` checks `E_r >= delta` and decrements `E_r -= delta` locally inside region $r$'s Raft/VSR group. Even if every transatlantic link is severed, $\sum_{r} \text{spent}_r \le S$ holds unconditionally—overselling or negative balance is mathematically impossible.
- **Asynchronous Watermark Top-Up Saga:**
  - Each region configures `(low_watermark_r, target_r, high_watermark_r)`.
  - When $E_r < \text{low\_watermark}_r$, a background `std.durable` rebalancer initiates a fenced cross-region **Escrow Transfer Saga** from $E_0$ (or a surplus region $E_s > \text{high\_watermark}_s$):
    1. Source region commits `EscrowDebitPending(transfer_id, amount, fence)` (moving `amount` into `InFlight`).
    2. Destination region commits idempotent `EscrowCredit(transfer_id, amount)`.
    3. Source region commits `EscrowFinalize(transfer_id)` (or `EscrowVoid(transfer_id)` on timeout + reconciliation).
  - At every state transition, $E_{\text{src}}' + E_{\text{dst}}' + \text{InFlight}' = E_{\text{src}} + E_{\text{dst}} + \text{InFlight}$.
- **Explicit Local Exhaustion Policy:** If a burst exhausts $E_r < \delta$ before top-up completes, the Gift type signature requires the caller to explicitly select one of two policies:
  - `EscrowPolicy::Borrow(deadline)`: Synchronously attempts a 1-WAN-RTT emergency borrow from $E_0$ or peer regions bounded strictly by `after(deadline)` (failing closed with `EscrowTimeout` if partitioned).
  - `EscrowPolicy::FailClosed`: Immediately returns `Err(InsufficientLocalEscrow { available: E_r, requested: delta })` in 0 WAN RTT without blocking on the WAN.

#### 4.1.3 Tier 2: Local-Home Sharding & Fenced Home Migration (`LocalHome<R>`)
- **Phantom-Typed Home Affinity:** Every non-CRDT entity carries a phantom region tag `LocalHome<R>` (e.g., `LocalHome<UsEast>`, `LocalHome<EuCentral>`, `LocalHome<ApSoutheast>`). The Raft leader (or VSR primary) for that entity's shard resides strictly in region $R$, enabling **0 WAN RTT** strongly consistent reads and writes for home-resident traffic.
- **Explicit Cross-Region Access:** Accessing an entity whose home is $R_2$ from a worker in $R_1$ is never silent. It must either:
  1. Issue an explicit `CrossRegionCall<R_1 -> R_2>` RPC routed to $R_2$'s leader (paying 1 WAN RTT, visible in cost/latency traces), or
  2. Trigger an **Atomic Fenced Home-Region Migration** when an entity permanently relocates (e.g., user/tenant moves from `EU` to `APAC`):
     $$\mathsf{ACTIVE}(R_1, e) \;\xrightarrow{\text{freeze\_home}}\; \mathsf{MIGRATING}(R_1 \to R_2, e+1) \;\xrightarrow{\text{transfer\_state + GSP2}}\; \mathsf{ACTIVE}(R_2, e+1)$$
     During `MIGRATING(e+1)`, $R_1$ rejects new writes with `HomeMigrating(R_2, e+1)`, drains any in-flight `PersistedCps` local steps, transfers the `GSP2`-authenticated state + high-water `FencingToken` to $R_2$, and atomically activates $R_2$ with `fence_R2 > fence_R1`.

#### 4.1.4 Explicit Typed Global Consensus Barrier (`stream.seal` & `GlobalBarrier`)
Whenever business logic requires a **non-monotonic global invariant** across multiple regions (e.g., global email uniqueness, global `exact_count`, global `threshold_below`, or cross-region atomic Zone A `must` invariant), the request MUST cross an explicit typed consensus barrier:

| Barrier Mode | Protocol Mechanics | CAP Profile | Permitted Zones | Partition Failure Outcome |
| :--- | :--- | :--- | :--- | :--- |
| **`SealMode::Quorum(Q, deadline)`** | Global Multi-Raft / Paxos / VSR quorum commit across regions spanning $Q$ (1–2 WAN RTT); returns `Sealed<T, GlobalExact>`. | **CP** (Strict Serializability / Linearizability) | **Zone A, Zone B, Zone C** (Mandatory for Zone A non-monotone `must` & `E2`) | Fails closed with `Err(SealTimeout::Partitioned { partial_lattice_snapshot })` (preserving sound monotone lower bounds). |
| **`SealMode::Watermark(epoch, grace, late_policy)`** | Regional watermark advancement across CDC streams with bounded grace window; returns `Sealed<T, WindowedApprox>`. | **AP** (Bounded Staleness) | **Zone B, Zone C only** (Statically rejected in Zone A) | Advances with explicit `LateArrival` policy (`Drop`, `Compensate`, `SideOutput`). |

### 4.2 Multi-Region Disaster Recovery (RPO / RTO) & `E2.Outbox` Safety

| Deployment Profile | Replication Topology | Local Write Latency | RPO (Data Loss) | RTO (Failover) | `E2.Outbox` Failover Guarantee |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **`SingleRegion-HA`** | 3 AZs within 1 region (VSR or Multi-Raft) | 1–3 ms | **0** | $< 10\text{ s}$ | Zero duplicate dispatch; `DISPATCHING(fence)` committed to AZ quorum. |
| **`MultiRegion-LocalHome-AsyncDR`** | Local 3-AZ quorum in Home $R$ + async WAL stream to DR region $R'$ | **0 WAN RTT** | $< 1\text{ s}$ (async lag) | $30\text{–}120\text{ s}$ (fenced promotion) | **Strict Rule:** If region $R$ fails ungracefully, un-replicated `DISPATCHING` rows in $R$ may have reached external vendors; DR promotion MUST fence $R$ (bump global `region_epoch`) and transition ambiguous in-flight `E2` rows to `RECONCILING` (`ReconcilableE2`) or `AMBIGUOUS_HALT` (`OpaqueNonIdempotentE2`)—never blind retry. |
| **`MultiRegion-SyncWitness`** | 3 regions (or 2 regions + lightweight witness) forming synchronous VSR/Raft quorum | **1 WAN RTT** | **0** | $< 15\text{ s}$ | Full Theorem D4 preservation across entire regional loss; `DISPATCHING(fence)` survives regional outage intact. |

---

## 5. Deterministic Simulation Testing (DST) for Consensus (`SimNet` / `SimDisk`)

No distributed consensus protocol is trustworthy on whiteboard proofs alone. Every Class B consensus engine in Gift v1.5/v2.0 (VSR, Multi-Raft, and Multi-Region CALM/Escrow) is designed from day one to run **unmodified** inside Gift's single-threaded, bit-exact **Deterministic Simulation Testing (DST)** harness (`SimRuntime`, `SimNet`, `SimDisk`).

### 5.1 Single-Threaded Bit-Exact Simulation Architecture

- **Zero Simulation-Only Forks:** Consensus state machines, WAL writers, lease timers, 2PC coordinators, and Escrow rebalancers consume I/O, time, and randomness solely through pure dependency-injected contracts:
  - `NetPort` $\mapsto$ `SimNet` (in DST) vs. `io_uring` / QUIC / TCP (in production).
  - `DiskPort` $\mapsto$ `SimDisk` (in DST) vs. `O_DIRECT` NVMe / POSIX `fsync` (in production).
  - `ClockPort` $\mapsto$ `LogicalMono` virtual `CLOCK_BOOTTIME` + virtual `CLOCK_REALTIME` (in DST) vs. Linux VDSO clocks (in production).
  - `RngPort` $\mapsto$ seeded `ChaCha8Rng` (in DST) vs. OS CSPRNG (in production).
- **Discrete-Event Priority Queue:** A single-threaded event loop pops the next scheduled event `(virtual_ns, event_seq, target_node, payload)` in strict deterministic order.
- **Bit-Exact Reproducibility:** Given `(binary_hash, seed: u64, fault_profile)`, every run produces the exact same sequence of network packets, disk sector writes, leader elections, `PersistedCps` checkpoints, and `GFTREC01` flight-recorder traces—enabling instant local reproduction of 1-in-a-million distributed Heisenbugs.

### 5.2 `SimNet` — Jepsen-Grade Network Fault Injection

`SimNet` models a fully adversarial asynchronous WAN/LAN fabric controlled by `ChaCha8Rng`:
1. **Asymmetric Partitions:** Directed drop matrices $P[u][v] \in [0, 1]$ allowing $A \to B$ delivery while silently dropping $B \to A$ (critical for exposing VSR view-change livelock and Raft lease-read bugs).
2. **Non-Transitive Partitions:** $A \leftrightarrow B$ and $B \leftrightarrow C$ open while $A \not\leftrightarrow C$ (testing split-vote pre-vote logic and quorum intersection).
3. **Packet Pathology:** Arbitrary reordering, duplication (testing idempotency of `Prepare`, `AppendEntries`, and `EscrowCredit`), silent bit-flip corruption (testing `BLAKE3` checksum rejection), and Pareto tail-latency spikes.
4. **Two Generals Socket Cuts:** Deterministic injection of TCP `RST` / `504 Gateway Timeout` *immediately after* the `FaultyExternalOracle` commits an `E2` side effect, verifying `ReconcilableE2` read-replica lag absorption and `OpaqueNonIdempotentE2` fail-closed `AMBIGUOUS_HALT`.
5. **Multi-Region Latency Topology:** Configurable inter-region RTT matrices (e.g., `us-east <-> eu-central = 78ms ± 15ms`, `eu-central <-> ap-southeast = 165ms ± 30ms`) with correlated congestion storms.

### 5.3 `SimDisk` — Storage-Fault & Gray-Failure Injection

`SimDisk` faithfully models hostile physical storage hardware and hypervisor gray failures:
1. **Strict Unflushed-Cache Crash Semantics:** Writes enter a per-node `unflushed_sector_map`. On simulated power loss (`CrashNode`), `SimDisk` nondeterministically (seeded by `ChaCha8Rng`) drops any subset of unflushed sectors, reorders writes, or injects **512-byte torn sector writes**—unless preceded by an explicit `fsync(fd)` + `fsync(parent_dir)` barrier.
2. **Latent Sector Errors (LSE) & Silent Bit Rot:** Random single-bit or multi-byte flips injected into persisted WAL or Grid blocks on read, verifying VSR's double-checksum detection and PAR peer repair without halting the cluster.
3. **Misdirected & Phantom Writes:** A write acknowledged by the disk controller silently lands at a wrong sector offset or fails to persist (verifying superblock sequence numbers and `parent_checksum` chains).
4. **Gray Failures & Clock Adversaries:**
   - **Slow Disk (`fsync` Stall):** Single replica's `fsync` stalls for 5–30 virtual seconds (testing adaptive lease sizing and VSR backup laggard isolation).
   - **Process Freeze (`SIGSTOP` / VM Live Migration):** Entire node freezes for 60 virtual seconds while `CLOCK_BOOTTIME` continues advancing, verifying immediate lease self-fencing upon wake-up.
   - **Clock Pathology:** Instantaneous `CLOCK_REALTIME` jumps ($\pm 1\text{ hour}$) confirming zero impact on consensus leases, plus adversarial per-node `CLOCK_BOOTTIME` frequency skew up to $\pm \rho_{\max}$ (and negative-test runs exceeding $\rho_{\max}$ to verify detection/alarming).

### 5.4 Continuous Invariant Oracles & Automated Shrinking (`ddmin_dst`)

Every DST run executes four continuous, zero-false-negative verification oracles:
1. **Strict Serializability / Linearizability Oracle (Porcupine / Wing-Gong):** Records `(invoke_ts, complete_ts, op, result)` for every client operation across Zone A VSR and Zone B Multi-Raft; verifies a valid real-time-preserving total serialization order exists.
2. **Global Conservation Oracle:** At every commit boundary and post-partition quiescence point, verifies $\sum \text{accounts} + \sum \text{pending\_transfers} + \sum \text{escrow\_in\_flight} = S_0$ across all shards and regions.
3. **Consensus Safety Oracle:** Continuously asserts: (a) Election Safety (at most one primary/leader per `(group, view/term)`), (b) Log Matching & Prefix Integrity (identical committed entries at every `(group, index)` across all non-corrupt replicas), and (c) Strict `FencingToken` Monotonicity across all `E2.Outbox` dispatches.
4. **Automated Delta-Debugging Shrinker (`ddmin_dst`):** When any seed triggers an invariant violation, `ddmin_dst` automatically binary-searches and prunes irrelevant fault injections, partitions, and client ops to emit a minimal reproducible `GFTREC01` failure trace (typically $< 20$ events) for deterministic debugging.

### 5.5 Mandatory Jepsen-Grade Chaos Release Matrix

Before any Class B consensus engine release is promoted, it MUST pass $10^6+$ simulated cluster-hours across the following mandatory chaos matrix:

| Scenario ID | Target Engine | Injected Fault Combination | Mandatory Verification Oracle |
| :--- | :--- | :--- | :--- |
| **`DST-VSR-01`** | Zone A VSR | Asymmetric partition + continuous primary kills every 2s | Strict serializability + Election Safety + zero lost commits |
| **`DST-VSR-02`** | Zone A VSR | Silent WAL bit-rot on 1 replica + crash of 1 other replica during view change ($N=5$ or $N=6$) | PAR peer repair succeeds; Nack Quorum prevents truncation of committed ops |
| **`DST-VSR-03`** | Zone A VSR | Double-disk corruption exceeding $f$ on same slot | Fail-closed `Halt` (zero silent divergence or ledger corruption) |
| **`DST-VSR-04`** | Zone A VSR | Torn 512B superblock writes + misdirected Grid block write | Superblock quorum recovery + Grid Repair restores bit-exact `checkpoint_root_hash` |
| **`DST-MR-01`** | Zone B Multi-Raft | 60s `SIGSTOP` VM freeze on leader + `CLOCK_REALTIME` $\pm 1\text{h}$ jump + dual-leader traffic | `CLOCK_BOOTTIME` self-fencing prevents stale lease-read; `FencedOut` blocks stale writes |
| **`DST-MR-02`** | Zone B Multi-Raft | Dynamic shard split & merge triggered mid-flight during cross-shard 2PC | Zero deadlocks (Theorem D2), zero lost intents, clean `EpochMismatch` redirect |
| **`DST-MR-03`** | Zone B Multi-Raft | Concurrent `PersistedCps` `parallel`/`race`/`compensate` + leader failover + `E2.Outbox` TCP RST | Theorem D1 weak bisimulation + Theorem D4 exact-once/reconcile/halt compliance |
| **`DST-GEO-01`** | Multi-Region CALM+Escrow | Total 3-way WAN partition + local burst exhausting `EscrowQuota` in all regions + re-heal | Global `@conservation` holds at every instant; zero oversell; clean post-heal convergence |
| **`DST-GEO-02`** | Multi-Region LocalHome | Atomic `ACTIVE(R1) -> MIGRATING -> ACTIVE(R2)` handover under simultaneous regional packet loss | Monotonic `FencingToken` across regions; zero split-brain entity owners |
| **`DST-GEO-03`** | Multi-Region Barrier | `stream.seal(Quorum)` during WAN partition + `ReconcilableE2` 30s read-replica lag | `SealTimeout::Partitioned` fail-closed in Zone A; `gift-reconciler` absorbs lag without duplicate dispatch |

---

## 6. Formal Safety & Liveness Proof Obligations (Class B Refinement)

Every Class B engine is governed by five formal proof obligations establishing that it refines Gift's Class A axioms without hidden assumptions.

### 6.1 Theorem B2.1 (VSR Storage-Fault-Tolerant Strict Serializability)
**Statement:** In a VSR cluster of $N$ replicas with replication quorum $Q_r$ and view-change quorum $Q_v$ satisfying $Q_r + Q_v > N$, if at most $f_c$ replicas are crashed and $f_s$ replicas suffer storage corruption on any given slot $\mathsf{op}$ such that $f_c + f_s \le N - Q_v$ and $f_c + f_s < Q_r$, then:
1. Every acknowledged `core_m0` batch at $\mathsf{op}$ survives all view changes and appears at the exact same index $\mathsf{op}$ with identical `body_checksum` on every healthy replica.
2. Any corrupt local sector on a replica is detected with overwhelming probability ($1 - 2^{-128}$ per `BLAKE3-128` block) and repaired from a healthy peer holding the unique valid payload for `(v, op)` or `checkpoint_root_hash`.
3. Client-observed histories are strictly serializable (external consistency).

**Proof Sketch:** By quorum intersection ($Q_r + Q_v > N$), every view-change quorum $Q_v$ contains at least one replica from the replication quorum $Q_r$ of any committed operation $\mathsf{op}$. By the PAR Nack Quorum rule (§2.3.2), a corrupt replica refuses to nack $\mathsf{op}$, and since $f_c + f_s < Q_r$, at least one uncorrupted replica in $Q_r$ retains the intact `Prepare` header and body (or a checkpoint covering $\mathsf{op}$), preventing truncation and enabling deterministic repair before `StartView` completes. Real-time ordering follows because reads and writes linearize at the unique primary $p(v)$ in view order. $\square$

### 6.2 Theorem B2.2 (Multi-Raft `CLOCK_BOOTTIME` Lease-Read Linearizability)
**Statement:** Assume all nodes' `CLOCK_BOOTTIME` clocks drift at rate $\le \rho_{\max}$ relative to physical time and network/OS scheduling jitter is bounded by $\delta_{\text{guard}}$. If leader $L$ in term $T$ serves a local read at $t_{\text{now}} \le t_{\text{send}} + \frac{L_{\text{lease}}}{1 + \rho_{\max}} - \delta_{\text{guard}}$ after applying at least one entry in term $T$, then no leader $L'$ in any term $T' > T$ can have committed any write prior to the real-time instant $t_{\text{now}}$.

**Proof Sketch:** Let $\tau_{\text{send}}$ be the physical time when $L$ recorded $t_{\text{send}}$. Every follower $F$ in the acknowledging quorum $Q$ received the heartbeat at physical time $\tau_F \ge \tau_{\text{send}}$ and will not vote for any higher term until its `CLOCK_BOOTTIME` advances by $L_{\text{lease}}$, which requires at least $\Delta \tau_F \ge \frac{L_{\text{lease}}}{1 + \rho_{\max}}$ physical time. Meanwhile, $L$'s local clock advances from $t_{\text{send}}$ to $t_{\text{now}}$ in physical time at most $\Delta \tau_L \le \frac{t_{\text{now}} - t_{\text{send}}}{1 - \rho_{\max}}$ (absorbed conservatively into $\delta_{\text{guard}}$). Thus at the physical moment $L$ completes the read, a majority $Q$ of replicas have not yet voted for any $T' > T$, so by Raft's Quorum Intersection, no leader in $T' > T$ can exist or have committed any write. $\square$

### 6.3 Theorem B2.3 (Cross-Shard Deadlock Freedom & Split/Merge Safety)
**Statement:** Under Multi-Raft with dynamic splits/merges:
1. Every statically declared multi-shard `Db.Tx` or `step_slice` acquiring intents in canonical `(tenant_id, type_hash, entity_id)` order is strictly deadlock-free.
2. No split at $i_{\text{split}}$ or merge at `CommitMerge` can cause a key $k$ to be simultaneously writable on two Raft groups or lose an uncommitted `PENDING` `TxRecord`.

**Proof Sketch:** (1) Canonical `Ord` on `(tenant_id, type_hash, entity_id)` defines a strict total order across the entire keyspace $\mathcal{K}$ invariant under range boundaries; hence any wait-for edge $T_1 \to T_2$ implies $\max\text{held}(T_1) < \max\text{held}(T_2)$, prohibiting cycles (`Doc 96 Theorem D2`). (2) `SplitCommand` and `PrepareMerge`/`CommitMerge` are serialized inside the Raft log and guarded by strictly increasing `range_epoch`; every intent and client request carries `expected_epoch`, making dual-owner writes impossible. $\square$

### 6.4 Theorem B2.4 (Escrow Conservation Under Arbitrary WAN Partitions)
**Statement:** For any `EscrowQuota<R, C>` with initial supply $S_0 \ge 0$, under arbitrary WAN partitions, packet loss, and regional crashes, at every global cut:
$$\sum_{r \in \mathcal{R}} \text{spent}_r \;+\; E_0 \;+\; \sum_{r \in \mathcal{R}} E_r \;+\; \sum_{t \in \text{InFlight}} \text{amount}(t) \;=\; S_0 \qquad \land \qquad \forall r.\; E_r \ge 0$$

**Proof Sketch:** Every local spend preserves $\text{spent}_r + E_r = \text{const}$ while enforcing $E_r \ge \delta \implies E_r' \ge 0$. Every cross-region top-up Saga moves `amount` atomically from $E_{\text{src}}$ to `InFlight` (phase 1), and via idempotent `transfer_id` either to $E_{\text{dst}}$ (phase 2) or back to $E_{\text{src}}$ (void), preserving the global sum as an inductive invariant over every single-region atomic transition. $\square$

### 6.5 Theorem B2.5 (Class B $\sqsubseteq$ Class A Refinement)
**Statement:** Every Class B engine satisfying `ConsensusStorageContract` (§1.1) and Theorems B2.1–B2.4 refines the abstract ACID store $\mathcal{S}_{\text{PG}}$ (`Doc 96 §1.1`), thereby preserving M42 Theorems `D1` (`PersistedCps` weak bisimulation), `D2` (deadlock freedom), `D3` (Axiom A2 epoch migration), and `D4` (`E2.Outbox` & CALM minimization) verbatim without modifying any Class A proof.

### 6.6 Honest Boundary Accounting (Residual Assumptions)
Consistent with Gift's Honest Boundary Manifesto:
- **FLP Liveness Bound:** Under prolonged total network asynchrony, safety (strict serializability, `@conservation`, fencing) ALWAYS holds, while liveness (progress) requires eventual partial synchrony (GST) broken by `ChaCha8Rng` full-jitter backoff.
- **Clock Drift Bound ($\rho_{\max}$):** If a faulty host's `CLOCK_BOOTTIME` drifts faster than $\rho_{\max}$ (e.g., broken hypervisor TSC), lease-read linearizability could be violated; deployments requiring immunity to arbitrary clock drift may set `read_mode = QuorumReadIndex` (trading 1 intra-region RTT for zero clock assumptions).
- **Double-Fault Storage Ceiling:** If more than $f$ replicas simultaneously suffer unrecoverable storage corruption on the exact same WAL slot or Grid block, VSR fails closed (`Halt`) rather than silently serving corrupt data.

---

## 7. Diagnostic Codes & Day-2 Operational Contracts

### 7.1 Unified Diagnostic Registry Extensions (Class B Consensus & Multi-Region)

All new runtime/static diagnostics follow Gift's Unified Diagnostic Registry (`Doc 98`) with zero collision against the 466 Class A codes:

| Diagnostic Code | Phase / Layer | Trigger Condition & Remediation |
| :--- | :--- | :--- |
| **`E-CONS-FENCED-OUT`** | L4 Runtime | Worker attempted commit or `DISPATCHING` claim with stale `FencingToken`; abort local work immediately and re-acquire lease. |
| **`E-CONS-STORAGE-HALT`** | VSR PAR | Corruptions exceed $f$ / Nack Quorum unachievable on slot $\mathsf{op}$; replica halts fail-closed to prevent ledger divergence. |
| **`E-CONS-LEASE-EXPIRED`** | Multi-Raft | Leader `CLOCK_BOOTTIME` exceeded $t_{\text{safe}}$ (e.g., VM freeze); self-fenced local read, falling back to `ReadIndex` or step-down. |
| **`E-SHARD-EPOCH-MISMATCH`** | Multi-Raft | Request targeted a range after dynamic split/merge; router refreshes `RangeDescriptor` from `Range 0` and retries transparently. |
| **`E-ESCROW-EXHAUSTED`** | Tier 1 Geo | Local `EscrowQuota` $E_r < \delta$ under `EscrowPolicy::FailClosed` or `Borrow(deadline)` timeout during WAN partition. |
| **`E-CALM-BARRIER-REQUIRED`** | Static (`P2.5`) | Non-monotonic operation on `Stream<T, Monotone>` without explicit `stream.seal(Quorum | Watermark)` barrier. |
| **`E-GEO-ZONEA-WATERMARK`** | Static (`P2.5`) | Attempted `SealMode::Watermark` (AP bounded staleness) inside a Zone A `must` or `E2` guard; requires `SealMode::Quorum`. |
| **`E-DST-INVARIANT-BREACH`** | Tier 2 DST | Porcupine linearizability, conservation, or election safety oracle failed; emits minimized `GFTREC01` seed trace via `ddmin_dst`. |

### 7.2 Day-2 SRE Operational Surface (`gift ops`)

Design-only CLI/control-plane contracts for operating Class B consensus and multi-region clusters:
- `gift ops consensus status --cluster <id>`: Displays VSR view/op/superblock health, PAR repair counters, or Multi-Raft range count, leader distribution, and `CLOCK_BOOTTIME` lease headroom.
- `gift ops shard split <range_id> --key <canonical_key>` / `gift ops shard merge <left_id> <right_id>`: Manual override for planned tenant isolation or post-event consolidation.
- `gift ops escrow inspect <quota_id>` / `gift ops escrow rebalance --from <R1> --to <R2> --amount <N>`: Inspects per-region $E_r$ / $E_0$ / `InFlight` conservation ledger and triggers fenced manual rebalancing.
- `gift ops region migrate-home <entity_key> --to <region> --expect-fence <tok>`: Executes an audited, fenced `ACTIVE -> MIGRATING -> ACTIVE` home-region transfer.
- `gift ops dst run --profile <jepsen_matrix> --seeds <N>` / `gift ops dst replay <trace.gftrec01>`: Executes bit-exact `SimNet`/`SimDisk` consensus chaos campaigns and replays shrunk failure traces.

---

## 8. Architecture Decision Summary (Track B2 Lock)

| Decision ID | Component | Locked Class B Design Decision | Class A Invariant Preserved |
| :--- | :--- | :--- | :--- |
| **B2-D1** | Engine Boundary | Swappable `ConsensusStorageContract` strictly below `std.db` / `PersistedCps` / `E2.Outbox`. | Zero syntax, ABI, `GSP2`, or Wall 2 TCB changes. |
| **B2-D2** | Zone A Ledger Engine | TigerBeetle-style VSR with `O_DIRECT` 4-copy superblock, double-checksummed hash-chained WAL, PAR Nack Quorum, flexible quorums ($Q_r + Q_v > N$), and zero-alloc `core_m0` batch execution. | `core_m0` $\le 16\text{ KB}$ stack (`Doc 94`), exact `@conservation`. |
| **B2-D3** | Zone B General Engine | Multi-Raft over canonical `(tenant_id, type_hash, entity_id)` keyspace with tenant-aware epoch-fenced splits/merges, `CLOCK_BOOTTIME` adaptive lease-reads, and canonical-order pipelined 2PC. | Theorem `D2` deadlock freedom, `RelPlan` `TenantCap` RLS (`Doc 102`). |
| **B2-D4** | Geo-Distributed Active-Active | Explicit 3-tier coordination funnel: Tier 0 `std.calm` (0 WAN RTT), Tier 1 `EscrowQuota<R, C>` (0 WAN RTT fast path + unconditional `@conservation`), Tier 2 `LocalHome<R>` + explicit `stream.seal(Quorum | Watermark)`. | Theorem `D4` CALM & `E2.Outbox` safety, Honest CAP Boundary. |
| **B2-D5** | Consensus Verification | Single-threaded bit-exact `SimNet`/`SimDisk` DST with asymmetric partitions, torn writes, bit-rot, 60s VM freezes, Porcupine linearizability + conservation oracles, and `ddmin_dst` shrinking. | `GFTREC01` deterministic replay parity (`Law R8`). |
