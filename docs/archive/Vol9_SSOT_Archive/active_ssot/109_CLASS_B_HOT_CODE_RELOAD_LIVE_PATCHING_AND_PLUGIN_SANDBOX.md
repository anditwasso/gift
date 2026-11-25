# 109. Class B Swappable Internals: Hot Code Reload, Live Process Epoch Patching & Multi-Tenant Plugin Sandbox

> **Document ID:** `109_CLASS_B_HOT_CODE_RELOAD_LIVE_PATCHING_AND_PLUGIN_SANDBOX.md`  
> **Milestone:** Milestone 43 — Class B Swappable Internals (Track B7: Live Code Evolution, Multi-Tenant Density & Production Replay)  
> **Target Release:** Gift v1.5 / v2.0 (Post-v1.0 Swappable Runtime & Host Architecture)  
> **Status:** Locked Architectural Specification (Pure Design Only — Zero Implementation Code)  
> **Class A Compatibility:** Strictly Additive; **+0** Surface Keywords, **+0 LOC** Wall 2 TCB (`gift-verifier`), **0** Breaking Changes to `GFC1 v2`, `GSP2`, `GFCBOR1`, `GFVM1`, or `GFTREC01`  
> **Cross-References:**  
> - `51_RUNTIME_SCHEDULER_STRUCTURED_CONCURRENCY_AND_DST_ENGINE.md` (`SimRuntime`, `GFTREC01` v1, dual-mode scheduler)  
> - `53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md` (`GFVM1` 16-byte register ISA, `SafeBumpSlab`, `WCF_upper` fuel)  
> - `58_ENGINEERING_DETAIL_PERSISTED_CPS_GSP2_POSTGRES_WIRE_AND_MIGRATION.md` (`GSP2` 160-byte `CpsTenantHeader` MAC, `CasRef`, `ShutdownCoordinator`)  
> - `62_ENGINEERING_DETAIL_LSP_DAEMON_DAP_TIME_TRAVEL_AND_AI_MCP_PROTOCOL.md` (`GFTSPAN2` / `GSP2` debug spans, DAP time-travel protocol)  
> - `96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md` (Theorem D3 Axiom A2 4-Tier Compatibility Lattice, Strict Downward-Claim Prohibition)  
> - `98_ZERO_REDUNDANCY_SSOT_MASTER_INDEX_AND_UNIFIED_DIAGNOSTICS.md` (Unified Diagnostic Registry v3 naming taxonomy)  
> - `99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md` (Theorem S4 `CirBody -> GFVM1` lock-step simulation, Theorem S7 `GFVM1 == Rust-0` DDC oracle)  
> - `100_FORMAL_SECURITY_IFC_TINI_AND_CONSTANT_TIME_PROOF.md` (Mode 3 IFC TINI, `TenantCap` isolation, `Secret<T>` non-interference)

---

## 0. Executive Overview & Class A / Class B Architectural Boundary

Gift v1.0 locked the **Class A** irreversible bedrock: the core language semantics ($\lambda_{\text{Gift}}$), the Wall 2 proof kernel (`GFC1 v2`), the cryptographic persistence frame (`GSP2`), the canonical wire codec (`GFCBOR1`), the 16-byte register bytecode ISA (`GFVM1`), the flight-recorder format (`GFTREC01`), and the Axiom A2 cross-epoch migration lattice.

This specification defines **Track B7** of Gift v1.5/v2.0: four tightly coupled **Class B** swappable host/runtime subsystems that unlock live code evolution, untrusted multi-tenant extensibility, extreme serverless isolate density, and zero-overhead production reverse-debugging without touching a single line of the Wall 2 Trusted Computing Base:

```
┌──────────────────────────────────────────────────────────────────────────────┐
│                 GIFT v1.5 / v2.0 LIVE EVOLUTION & SANDBOX STACK              │
├──────────────────────────────┬───────────────────────────────────────────────┤
│ 1. GFPLG1 Plugin Engine      │ 2. Axiom A2 Live Process Epoch Handoff        │
│    • Signed GFVM1 bundles    │    • Dual-process Epoch k -> k+1 cutover      │
│    • TenantCap attenuation   │    • SO_REUSEPORT + SCM_RIGHTS FD passing     │
│    • Deterministic fuel cap  │    • Zero-drop TCP/HTTP + PersistedCps drain  │
│    • RCU atomic swap/rollback│    • E2 Outbox lease handoff (0 AMBIGUOUS)    │
├──────────────────────────────┼───────────────────────────────────────────────┤
│ 3. 10,000+ Isolate Density   │ 4. GFTREC01 Production Flight Recorder        │
│    • Shared RO code pages    │    • Lock-free per-worker ring buffer (<1%)   │
│    • Pooled SafeBumpSlab /   │    • Record-only-nondeterminism boundary      │
│      WasmGC arenas (<500us)  │    • Trigger-on-fault scrub + BLAKE3 MAC      │
│    • W-DRR + VFFQ fairness   │    • Logarithmic-checkpoint DAP reverse-step  │
└──────────────────────────────┴───────────────────────────────────────────────┘
                 ▲                                            ▲
                 │ Strict Class A Contract Boundary (Immutable)│
┌────────────────┴────────────────────────────────────────────┴────────────────┐
│  Class A Bedrock: GFVM1 ISA | GFC1 v2 | GSP2 MAC | GFCBOR1 | TenantCap | TINI│
└──────────────────────────────────────────────────────────────────────────────┘
```

### 0.1 Design Invariants (Non-Negotiable across Track B7)

1. **Zero Ambient Authority & Zero Host Memory Access:** No plugin (`GFPLG1`) or tenant isolate ever obtains a raw host pointer, shared mutable memory, OS file descriptor, ambient clock, or ambient PRNG. All host crossings traverse a typed, attenuated `PluginCapSet` membrane over canonical `GFCBOR1` values or tenant-scoped `CasRef` handles.
2. **Deterministic Termination & Fairness:** Every plugin invocation and tenant isolate executes under a finite, monotonically decreasing `GFVM1` fuel budget (`ChargeFuel(c)` at basic-block entry) and bounded bump-arena memory watermark. Infinite loops, allocation bombs, and noisy neighbors are structurally impossible.
3. **Zero-Drop Live Upgrades:** Upgrading a running service from Epoch $k$ to Epoch $k+1$ preserves every active TCP/HTTP request, every in-flight `PersistedCps<S>` continuation, every committed Saga `CompensateFrame`, and every `DISPATCHING` `E2` Outbox lease without fabricating spurious `AMBIGUOUS_HALT`s or tripping circuit breakers.
4. **Bit-Exact Production-to-Laptop Reverse Replay:** Any fault occurring across native `Rust-0` code, hot-loaded `GFPLG1` plugins, or mid-epoch handoffs produces a self-contained, zero-secret, PII-scrubbed `GFTREC01` trace that replays bit-identically and reverse-steps deterministically on an engineer's laptop.
5. **Honest Physical Boundary Compliance:** Consistent with Gift's Honest Boundary Manifesto, software-level `TenantCap` and arena isolation guarantees complete logical memory/capability non-interference but does not claim immunity to hardware speculative-execution side channels (Spectre/Meltdown/MDS) on shared physical cores; high-assurance workloads explicitly opt into process/microVM isolation tiers (Section 3.5).

---

## 1. Capability- & Fuel-Sandboxed `GFPLG1` Plugin Engine (`gift-vm`)

### 1.1 Architectural Role & Execution Model

The `GFPLG1` Plugin Engine allows a running Gift host process (compiled via Path A `Rust-0` or running on `gift-vm`) to hot-load, validate, execute, upgrade, and roll back third-party or customer-authored Gift modules at runtime without restarting the host, recompiling native binaries, or invoking `rustc`/LLVM.

Every plugin executes exclusively inside `gift-vm` (`#![forbid(unsafe_code)]`, 16-byte register `GFVM1` ISA, flat `u32` register windows, pooled `SafeBumpSlab` arena, and shared `gift-core-axioms::kernels`). By Theorem S7 (`99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md`), `GFVM1` execution is bit-exact with `Rust-0` on all verified deterministic programs, guaranteeing that plugins tested locally under `SimRuntime` behave identically when hot-loaded in production.

### 1.2 `GFPLG1` Signed Plugin Bundle Wire Format

A plugin artifact (`*.gfplg`) is an immutable, content-addressed binary container verified in a single linear pass before any instruction is eligible for dispatch. All multi-byte integers are canonical little-endian; structured metadata uses RFC 8949 Canonical CBOR (`GFCBOR1`).

#### 1.2.1 Fixed 128-Byte `GFPLG1` Header Layout

| Offset | Size | Field | Specification / Invariant |
| :--- | :---: | :--- | :--- |
| `0x00` | `8 B` | `magic` | Exact ASCII bytes `"GFPLG1\x00\x00"` (`0x4746504C47310000`). |
| `0x08` | `2 B` | `format_version` | `u16 = 1` (v1.5/v2.0). Unknown major versions rejected (`E-PLG-UNSUPPORTED-VERSION`). |
| `0x0A` | `2 B` | `plugin_zone` | `0x0001 = ZoneA_Pure` (requires `GFC1 v2` proof cert), `0x0002 = ZoneB_Effectful` (capability-attenuated). Zone C plugins are **statically forbidden** (`E-PLG-ZONE-C-FORBIDDEN`). |
| `0x0C` | `4 B` | `flags` | Bit 0: `HAS_GFC1_CERT`; Bit 1: `HAS_GFTSPAN2`; Bit 2: `DETERMINISTIC_ONLY`; Bit 3: `TENANT_SCOPED_KEY`; Bits 4..31: reserved (`0`). |
| `0x10` | `8 B` | `host_abi_epoch` | Minimum compatible Host Plugin ABI Epoch (`u64`). |
| `0x18` | `8 B` | `declared_wcf_upper` | Static worst-case fuel upper bound (`u64`, mandatory finite bound for `ZoneA_Pure`; advisory ceiling for `ZoneB_Effectful`). |
| `0x20` | `4 B` | `max_arena_bytes` | Declared peak `SafeBumpSlab` allocation bound (`u32`, capped by host policy $\le 16\text{ MiB}$). |
| `0x24` | `4 B` | `section_count` | Number of TLV sections following header (`3 <= section_count <= 8`). |
| `0x28` | `32 B` | `bundle_merkle_root` | Domain-separated `BLAKE3("GIFT:PLG:V1\0" || section_hash_0 || ... || section_hash_n)`. Serves as canonical `plugin_hash`. |
| `0x48` | `32 B` | `signer_pubkey` | Ed25519 public key (matched against host's pinned trust store or tenant-delegated PKI). |
| `0x68` | `24 B` | `reserved_pad` | Must be all-zero bytes (checked during header validation). |

Immediately following the last section is a mandatory **64-byte Ed25519 signature trailer** over `BLAKE3("GIFT:PLG:SIG:V1\0" || header[0x00..0x80] || bundle_merkle_root)`.

#### 1.2.2 Mandatory & Optional TLV Sections

| Section ID | Name | Mandatory | Contents & Verification Rule |
| :---: | :--- | :---: | :--- |
| `0x01` | `GFI1_MANIFEST` | **Yes** | Canonical `GFCBOR1` `PluginManifest`: `plugin_id`, `semver`, exported entrypoints with exact `GFCBOR1` input/output type hashes, required `PluginCapSet`, required `HostCall` op-table, and declared `ObsSafe` telemetry labels. |
| `0x02` | `GFVM1_BYTECODE` | **Yes** | Verified `GFVM1` module (`CONSTS`, `TYPES`, `DFAS`, `SWITCHES`, `FUNCS`, 16-byte `CODE` array). Verified in $O(|V|+|E|)$ by the linear `GFVM1` bytecode verifier (well-typed registers, valid jump targets, mandatory `ChargeFuel` at every basic-block entry and loop back-edge). |
| `0x03` | `GFC1_PROOF_CERT` | **Zone A: Yes** | Standard Wall 2 `GFC1 v2` topological-DAG proof certificate attesting Zone A `spec`/`must` invariants and `WCF_upper` finiteness. Checked by unmodified `gift-verifier` (+0 LOC TCB). |
| `0x04` | `GFTSPAN2_DEBUG` | Optional | Source-level debug/profile symbols (`SymMapSection`, `LocalVarMapSection`) enabling `gift debug --replay` to step seamlessly from host code into plugin source lines. |
| `0x05` | `SCHEMA_LENS_TABLE` | Optional | Pure `GFVM1` state-migration lenses (`k -> k+1`) for stateful plugins holding durable tenant-scoped KV/entity state. |

### 1.3 Strict `TenantCap` Attenuation & Zero-Host-Memory Membrane

A plugin never receives the host's ambient `TenantCap` or direct references to host memory structures. Instead, the host synthesizes an **attenuated, unforgeable `PluginCapHandle`** bound to a single `(tenant_id, plugin_slot_id, invocation_epoch)` tuple.

#### Definition 1.1 (Capability Attenuation Lattice)
Let $\mathcal{C}_{\text{host}}(T)$ be the capability set held by the host for tenant $T$, and let $\mathcal{C}_{\text{req}}(P)$ be the capability set declared in plugin $P$'s `GFI1_MANIFEST`, and $\mathcal{C}_{\text{pol}}(T, P)$ be the host operator's security policy for $(T, P)$. Admission succeeds if and only if:
$$\mathcal{C}_{\text{req}}(P) \;\subseteq\; \mathcal{C}_{\text{pol}}(T, P) \;\subseteq\; \mathcal{C}_{\text{host}}(T)$$
The effective runtime capability set granted to $P$ is $\mathcal{C}_{\text{eff}} = \mathcal{C}_{\text{req}}(P)$ (strict least privilege).

#### 1.3.1 Host-Plugin Membrane Rules

| Boundary Dimension | Strict Enforcement Rule |
| :--- | :--- |
| **Memory Isolation** | Plugin registers (`R`) and heap (`SafeBumpSlab`) are index-addressed (`u32` handle + bounds-checked slice) inside `gift-vm`. Zero raw pointers, zero shared mutable buffers, zero access to host stack/heap/globals. |
| **Data Crossing (`HostCall`)** | Arguments and return values cross the membrane exclusively as canonical `GFCBOR1` byte slices validated against `DecodeLimits` (`MAX_DECODE_DEPTH = 64`, `MAX_ALLOC_BYTES = 16 MiB`) or immutable `CasRef` handles verified to match `tenant_id`. |
| **`TenantCap` Enforcement** | Every plugin `HostCall` targeting storage (`Db.Query`, `Kv.Get/Put`, `Cas.Read`), messaging (`Events.Emit`), or HTTP (`Http.Call` allowlisted egress) implicitly injects the host-bound `tenant_id` outside plugin control. A plugin cannot supply or override `tenant_id` (enforcing Doc `102` RLS pushdown soundness). |
| **`Secret<T>` Non-Interference** | Host `Secret<T>` values are **never** serialized across the plugin membrane unless an explicit policy-granted `SecretSinkCap(plugin_id, secret_class)` exists; even then, `Secret<T>` stays opaque inside `GFVM1` tainted registers and cannot flow to `Observe`, `GFTREC01`, or return values (`E-SEC-002`, Doc `100`). |
| **Determinism & Clock/RNG** | Plugins cannot invoke OS wall-clock or `OsRng`. Clock reads (`Clock.Now`) and randomness (`Rng.Draw`) are virtualized host calls recorded in `GFTREC01` (`sim_clock_ns`, `rng_draw`) and driven deterministically by `SimRuntime` during replay. |
| **Zero `Zone C` FFI** | `GFPLG1` bytecode has no FFI opcode. Native host acceleration is exposed exclusively through the closed, pure `gift-core-axioms::kernels` intrinsic table (`IntrinsicCall`). |

### 1.4 Deterministic Fuel Quotas & Cost Schedule

Every plugin execution configuration $\mathcal{V} = \langle \mathsf{pc}, \mathsf{base}, R, A, F, \phi \rangle$ carries a monotonically decreasing integer fuel counter $\phi \in \mathbb{N}$ initialized to $\phi_0 = \min(\mathsf{host\_max\_fuel}, \mathsf{tenant\_invocation\_budget})$.

1. **Basic-Block & Loop-Back-Edge Metering:** The `GFVM1` verifier rejects any plugin binary lacking a `ChargeFuel(c)` instruction ($c \ge 1$) at every basic-block entry and every CFG back-edge (`E-PLG-UNMETERED-LOOP`).
2. **Weighted Cost Schedule (Canonical across `gift-vm` versions):**
   - Scalar register arithmetic / branch: `1` fuel unit per instruction.
   - `SafeBumpSlab` allocation of $b$ bytes: $2 + \lceil b / 64 \rceil$ fuel units (simultaneously enforces `arena_used + b <= max_arena_bytes`).
   - `IntrinsicCall` (e.g., `BLAKE3`, `StaticDfaView`, `GFCBOR1` decode/encode): base `16` + $\lceil \text{input\_bytes} / 32 \rceil$ fuel units.
   - `HostCall` membrane crossing: base `250` + $\lceil \text{payload\_bytes} / 64 \rceil$ fuel units + operation-specific weight (e.g., `Kv.Get = 500`, `Db.Query = 2_000`).
3. **Dual-Level Fuel Governance:**
   - **Per-Invocation Hard Cap (`invocation_fuel_cap`):** Traps deterministically with `PluginTrap::OutOfFuel { pc, consumed, cap }` the instant $\phi < c$ *before* executing the instruction or mutating host state.
   - **Per-Tenant Sustained Rate Limit (`tenant_fuel_per_sec`):** Enforced via a GCRA token bucket at plugin entry; excess calls fail fast with `HostFailure::QuotaExceeded(PluginFuel)` before allocating an arena.
4. **Zone A Static Fuel Guarantee:** For `ZoneA_Pure` plugins carrying a valid `GFC1 v2` certificate, if $\phi_0 \ge \mathsf{declared\_wcf\_upper}$, Lemma D.1 (`99_FORMAL_COMPILER_PASS_SIMULATION_AND_SEMANTIC_PRESERVATION.md`) guarantees zero mid-step `OutOfFuel` traps.

### 1.5 Atomic Hot-Loading, Canary Verification & Instant Rollback

Plugins are mounted into named **Plugin Slots** (`slot_id: SlotName`, e.g., `tenant:acme/pricing-rule`) managed by an immutable, epoch-reclaimed RCU (Read-Copy-Update) dispatch table.

#### 1.5.1 Plugin Slot State Machine

```
  [UNLOADED] ──load(bundle)──▶ [VERIFYING]
                                 │  (Ed25519 sig + BLAKE3 root + GFVM1 verify
                                 │   + GFC1 cert + TenantCap policy check)
                         ┌───────┴───────┐
                    (fail)               (pass)
                         ▼                 ▼
                    [REJECTED]      [STAGED_CANARY]
                                           │  (Optional shadow-replay against
                                           │   recent GFTREC01 window + dry-run)
                                   ┌───────┴───────┐
                              (fail)               (pass)
                                   ▼                 ▼
                              [EVICTED]    [ACTIVE_EPOCH(v+1)] ◄──(Atomic pointer swap)
                                             │    ▲
                        (auto-rollback /     │    │  (instant rollback:
                         operator trigger)   ▼    │   pointer swap to v)
                                     [ROLLED_BACK(v)] ──▶ [DRAINING(v+1)] ──▶ [RECLAIMED]
```

#### 1.5.2 Atomic Swap & Zero-Contention Reclamation Protocol

1. **Immutable Version Pinning:** Each active slot entry is an immutable descriptor `(slot_version: u64, plugin_hash: [u8; 32], code_arc, manifest, prev_version_ptr)`.
2. **Wait-Free Read-Side Dispatch:** Incoming host requests read the slot's current version pointer via an atomic acquire load inside an epoch-based reclamation (EBR) guard. Zero mutexes on the hot path.
3. **Atomic Cutover:** Replacing version $v$ with $v+1$ executes a single atomic Compare-And-Swap (`CAS(slot_ptr, v, v+1)`). Requests already in flight on version $v$ finish cleanly on $v$ (preserving per-request semantic consistency); all new requests observe $v+1$ immediately.
4. **Transactional State Rollback on Trap:** Because plugins cannot mutate host memory directly and all stateful `HostCall` writes (`Db.Tx`, `Kv.Put`) are buffered or bound to an atomic `Db.tx` savepoint (`SAVEPOINT gift_plg_<inv_id>`), any `PluginTrap` (`OutOfFuel`, `ArenaExhausted`, `CapabilityDenied`, `InvariantViolation`, `SchemaMismatch`) immediately executes `ROLLBACK TO SAVEPOINT` and discards the plugin's `SafeBumpSlab` in $O(1)$. Zero partial host mutations survive a plugin trap.
5. **Instant Autonomous & Operator Rollback (`< 1 ms`):** The host retains the last known-good version $v$ (`prev_version_ptr`, pinned in read-only memory) for a configurable rollback window (`PLUGIN_ROLLBACK_HOLD_SECS = 3_600`). If version $v+1$ breaches the **Plugin Health Guard** (e.g., trap rate $> 5\%$ over 20 invocations, $p_{99}$ fuel $> 2\times$ baseline, or any `InvariantViolation`), the host atomically swaps `slot_ptr` back to $v$ in a single CAS, emits a `PluginAutoRollback` `Observe` event + `GFTREC01` fault marker, and quarantines `v+1`'s `plugin_hash`.

### 1.6 Formal Soundness Theorems for `GFPLG1`

#### Theorem P1 (Zero Host Memory Escape & `TenantCap` Non-Escalation)
*For any verified `GFPLG1` bundle $P$ admitted under policy $\mathcal{C}_{\text{pol}}(T, P)$ and any sequence of `GFVM1` transitions $\mathcal{V}_0 \longrightarrow^* \mathcal{V}_n$:*
1. *(Memory Containment)* Every read and write performed by $\mathcal{V}_i$ accesses solely register window $R[0..\mathsf{reg\_count})$ or arena slice $A[0..\mathsf{max\_arena\_bytes})$ owned exclusively by the invocation. No host memory address outside $(R, A)$ is addressable or observable.
2. *(Capability Monotonicity)* Every `HostCall` emitted by $P$ is authorized by $\mathcal{C}_{\text{eff}} \subseteq \mathcal{C}_{\text{host}}(T)$ and carries the host-injected `tenant_id` $= T$. $P$ cannot forge, amplify, or transfer a capability belonging to any tenant $T' \neq T$.

*Proof Sketch:* (1) Follows from `#![forbid(unsafe_code)]` in `gift-vm`, linear bytecode verification of all `u32` register indices against `FUNCS[f].reg_count`, and bounds-checked handle indexing into `SafeBumpSlab` (`53_GIFT_VM_GFVM1_AND_P375_CONST_REFLECT_FORMAL_AUDIT.md`). (2) `PluginCapHandle` is an opaque integer index into the host's per-invocation capability table populated strictly with $\mathcal{C}_{\text{eff}}$; `GFVM1` provides no instruction to mint or mutate table entries, and all storage/egress adapters derive `tenant_id` solely from the host table entry. $\blacksquare$

#### Theorem P2 (Deterministic Fuel Termination & Host Liveness)
*For any verified `GFPLG1` bundle $P$ and finite initial fuel $\phi_0 \in \mathbb{N}$, execution halts in at most $\phi_0$ basic-block transitions with either `Ok(val_cbor)` or a deterministic `PluginTrap`, never starving host worker threads.*

*Proof Sketch:* The `GFVM1` linear verifier enforces that every CFG cycle contains at least one `ChargeFuel(c)` instruction with $c \ge 1$. Because $\phi \in \mathbb{N}$ strictly decreases on every cycle iteration and never increases, well-founded induction on $(\mathbb{N}, <)$ guarantees termination in $\le \phi_0$ metered steps. Bounded `HostCall` timeouts prevent external I/O starvation. $\blacksquare$

#### Theorem P3 (Atomic Swap & Trap Rollback Observational Equivalence)
*If a plugin invocation traps at any step $j$, the observable host database and memory state after cleanup is indistinguishable from the state immediately prior to invocation, save for bounded `Observe` telemetry and `GFTREC01` fault recording.*

*Proof Sketch:* Direct host memory is immutable from inside `gift-vm` (Theorem P1). All effectful writes traverse `Db.Tx` savepoints or staged `CasRef` blobs (`STAGING` state, never pinned). On trap, `ROLLBACK TO SAVEPOINT` reverts all transactional mutations atomically, `STAGING` blobs remain unreferenced and are reaped after `CAS_STAGING_TTL`, and `SafeBumpSlab` is reset in $O(1)$. $\blacksquare$

---

## 2. Zero-Downtime Live Process Epoch Handoff (Axiom A2 Live Patching)

### 2.1 Problem Statement & Scope

In Gift v1.0, rolling upgrades across a fleet rely on Axiom A2 (`96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md`, Theorem D3) across distinct cluster pods/nodes. Gift v1.5/v2.0 extends Axiom A2 to **single-node / same-host zero-downtime live process epoch handoff** (supporting bare-metal, single-binary `gift ops upgrade`, edge POPs, and blue/green pod in-place patching):

- **Goal:** Upgrade a running Gift service process from **Epoch $k$** (`P_old`) to **Epoch $k+1$** (`P_new`) on the same host with:
  1. **Zero dropped TCP/HTTP/gRPC connections** (no `ECONNREFUSED`, no `RST` on active requests, no TLS handshake failures),
  2. **Zero dropped or stranded in-flight `PersistedCps<S>` workflows** (across Tiers I, II, and III of Axiom A2),
  3. **Zero deploy-induced `AMBIGUOUS_HALT`s** or false circuit-breaker trips on `E2` Outbox dispatches, and
  4. **Instant atomic abort** back to Epoch $k$ if Epoch $k+1$ fails startup, schema-contract verification, or canary readiness.

### 2.2 Dual-Process Socket & Lease Handoff Architecture

Rather than mutating native machine code in-place inside a running OS process (which breaks `build_hash` attestation, `GFTSPAN2` symbol tables, and deterministic `GFTREC01` replay), Gift v1.5/v2.0 achieves live patching via a **Coordinated Dual-Process Epoch Handoff** mediated by a minimal, crash-safe **`EpochHandoffCoordinator`** over a local Unix Domain Socket (`$GIFT_RUN_DIR/handoff.sock`, `0600` permissions, peer-UID verified via `SO_PEERCRED`).

```
  Client TCP/TLS Traffic
           │
           ▼
   ┌───────────────────────────────┐
   │ Kernel Socket Queue (L4)      │  SO_REUSEPORT + BPF/eBPF or SCM_RIGHTS
   └───┬───────────────────────┬───┘
       │ (Draining Epoch k)    │ (Accepting Epoch k+1)
       ▼                       ▼
┌─────────────────────┐  UDS  ┌─────────────────────┐
│ Process P_old (Ep k)│◄─────►│ Process P_new(Ep k+1)│
│ • Supports: {k}     │ Ctrl  │ • Supports: {k, k+1} │
│ • Drains active reqs│ + FD  │   (Tiers I-II) or    │
│ • Drains Ep k CPS   │ Pass  │   {k+1} (Tier III)   │
│ • Settles E2 leases │       │ • Runs Contract Gate │
└──────────┬──────────┘       └──────────┬──────────┘
           │                             │
           └──────────────┬──────────────┘
                          ▼
       ┌─────────────────────────────────────┐
       │  PostgreSQL GSP2 + E2 Outbox + CAS  │
       │  (Fenced Epoch Claim & CompReg_k+1) │
       └─────────────────────────────────────┘
```

### 2.3 The 6-Phase Live Epoch Handoff Protocol

Every live handoff executes a strictly ordered, timeout-bounded finite state machine (`HandoffState`). Every state transition is logged to `gift_operator_audit_log` with `(handoff_id, from_build_hash, to_build_hash, from_epoch, to_epoch)`.

| Phase | State | Actions Executed | Failure / Abort Behavior |
| :---: | :--- | :--- | :--- |
| **1** | `PREPARE` | Operator or supervisor invokes `gift ops live-upgrade --binary <new_bin> --drain-ttl <T>`. `P_old` verifies `<new_bin>`'s embedded `GFI1` manifest signature and spawns `P_new` with `--handoff-fd <uds_fd> --parent-epoch k`. | If spawn or signature check fails, `P_old` stays sole active process (`0` impact). |
| **2** | `VERIFY_CONTRACT` | `P_new` runs the **Axiom A2 Compatibility Gate** against PostgreSQL metadata and `P_old`'s live schema hash: classifies every workflow/entity transition into **Tier I (Zero-Copy)**, **Tier II (`@schema_lens` Verified)**, or **Tier III (Drain & Cutover)**; verifies $\mathsf{CompReg}_{k+1} \supseteq \mathsf{CompReg}_k$; pre-warms `gift-vm` plugin slots (`GFPLG1`) and DB connection pools. | If any compatibility violation, missing lens, or `CompReg` gap is detected (`E-HOT-EPOCH-INCOMPATIBLE`), `P_new` exits cleanly and `P_old` cancels handoff (`0` impact). |
| **3** | `DUAL_LISTEN` | `P_old` transfers listening socket FDs (TCP/TLS/HTTP2/gRPC) to `P_new` via `SCM_RIGHTS` (or `P_new` binds `SO_REUSEPORT` on the same `(addr, port)` tuple). `P_new` passes `/readyz` self-checks and sends `HANDOFF_READY(epoch=k+1)` over UDS. | If `P_new` fails `/readyz` within `HANDOFF_READY_TIMEOUT_MS` (default `10_000 ms`), `P_new` closes FDs and exits; `P_old` never stopped accepting traffic. |
| **4** | `CUTOVER_INGRESS` | `P_old` stops calling `accept()` on listening FDs (leaving `P_new` as sole acceptor of new TCP connections), sends HTTP/2 `GOAWAY` / HTTP/1.1 `Connection: close` on idle keep-alive connections, and enters **Bounded Drain Mode**. All new workflows are created at Epoch $k+1$ by `P_new`. | Point of forward commitment for new traffic; if `P_new` crashes during early canary window (`CANARY_WATCH_MS = 5_000 ms`), `P_old` (still holding listening FDs in suspended state until Phase 5) can immediately resume `accept()` on `ROLLBACK_TO_K`. |
| **5** | `DRAIN_AND_MIGRATE` | `P_old` executes **Water-Filling Drain** (Section 2.4) across active HTTP requests, live `PersistedCps` frames, and `DISPATCHING` `E2` Outbox leases. `P_new` immediately claims and upcasts Tier I/II Epoch $k$ frames on next wake; `P_old` exclusively drains Tier III Epoch $k$ frames up to `drain_ttl`. | Timed-out non-terminal Tier III frames at `drain_ttl` transition to `P_new`'s mandatory cutover handler $\gamma_{k \to k+1}$ (`Upcast` / `CompensateAndRestart` / `Quarantine`). |
| **6** | `COMMIT_AND_RETIRE` | Once `P_old` reaches `0` active connections, `0` held `DISPATCHING` leases, and `0` in-flight Tier III steps (or `drain_ttl` completes), `P_old` flushes `Observe` and `GFTREC01` ring buffers, closes listening FDs, sends `HANDOFF_COMPLETE`, and exits `0`. `P_new` updates cluster epoch watermark to $k+1$. | `P_new` is now sole active process; `P_old` binary remains pinned on disk for fast operator rollback if needed. |

### 2.4 Live `PersistedCps<S>` Migration & `E2` Outbox Lease Continuity

Live process handoff preserves every mathematical guarantee of **Theorem D3 (Axiom A2)** and **Theorem D4a (`E2` Outbox)** through four strict operational mechanisms:

1. **Zero-Interference Epoch Claim Partitioning:**
   - During Phases 4–5, `P_old` restricts its Postgres claimer strictly to `WHERE epoch <= k` (**Strict Downward-Claim Prohibition** — `P_old` never touches an Epoch $k+1$ frame).
   - For **Tier I (Zero-Copy)** and **Tier II (`@schema_lens`)** workflows, `P_new` advertises `Supp(P_new) = {k, k+1}` and claims both Epoch $k$ and $k+1$ frames immediately. When `P_new` claims an Epoch $k$ frame $\kappa$, it validates the 160-byte `CpsTenantHeader` MAC, applies the verified pure lens $\lambda_{k \to k+1}(\kappa)$ in $O(1)$ inside the same `Db.Tx`, and writes back an Epoch $k+1$ `GSP2` frame with updated `epoch_id = k+1`.
   - For **Tier III (Incompatible Control-Flow / Yield-Point Change)** workflows, `P_new` advertises `Supp(P_new) = {k+1}` during `[t_0, t_0 + drain_ttl]`, leaving `P_old` to complete Epoch $k$ frames cleanly. At `t_0 + drain_ttl`, `P_new` invokes the statically verified total cutover function $\gamma_{k \to k+1}(\kappa)$ (`Upcast`, `CompensateAndRestart` via $\mathsf{CompReg}_{k+1}$, or `Quarantine`).
2. **Preemptive Checkpoint-and-Yield on Live Handoff:**
   - Active `PersistedCps` workflows currently executing a CPU step in `P_old` receive a cooperative `HandoffYieldRequested` signal at their next `ChargeFuel` or structured-concurrency safepoint. Instead of aborting the workflow, `P_old` flushes a clean `GSP2` checkpoint at the next natural yield boundary (or completes the current bounded `Db.Tx`, since `!CPS` guarantees every `Db.Tx` is finite and short) and releases the workflow lease so `P_new` can resume it seamlessly.
3. **Water-Filling `ShutdownCoordinator` Budget & `E2` Settlement:**
   - `P_old` reuses Gift's water-filling drain budget (`GIFT_SHUTDOWN_GRACE_MS = 25_000 ms`, extensible for Tier III `drain_ttl`): unused ingress/DB drain budget flows directly into Phase 4 **`E2` Outbox `DISPATCHING` settlement** so in-flight HTTP calls to external payment/webhook providers finish and commit their terminal receipt before `P_old` exits.
   - Any connection aborted solely because `P_old`'s grace window expired records `HostFailure::ShutdownAborted`, which is **strictly excluded** from 2-Tier Circuit Breaker failure counters (preventing deploy-induced fleet-wide breaker trips).
   - Timed-out `DISPATCHING` rows are neither reset to `PENDING` nor locally flipped to `AMBIGUOUS_HALT`; `P_new` evaluates them once after `DISPATCH_LEASE_TTL` using the 3-way `E2` policy (`IdempotentE2` retry, `ReconcilableE2` reconcile, `OpaqueNonIdempotentE2` halt).
4. **Immutable Compensation Registry Continuity:**
   - Every committed `CompensateFrame` from Epoch $k$ retains its `(ep_c, action_id, args_cbor)`. Because Phase 2 verifies $\mathsf{CompReg}_{k+1} \supseteq \mathsf{CompReg}_k$, any Saga rollback triggered in `P_new` after live handoff decodes and executes Epoch $k$ compensations in exact LIFO order.

### 2.5 Formal Theorem for Live Process Epoch Handoff

#### Theorem H1 (Zero-Drop Connection & Workflow Continuity under Live Handoff)
*Under a valid 6-Phase Live Epoch Handoff from Epoch $k$ (`P_old`) to Epoch $k+1$ (`P_new`) with non-crashing host kernel and `drain_ttl` exceeding max active request duration:*
1. *(Zero Connection Drops)* At every instant $t$ across Phases 1–6, at least one healthy process holds and accepts on the listening socket FD(s); every accepted TCP connection is served to completion by either `P_old` (if accepted pre-cutover) or `P_new` (if accepted post-cutover).
2. *(Workflow Weak Bisimulation)* Every live `PersistedCps<S>` workflow satisfies Theorem D3 (Safety, Zero-Stranding Progress, Saga Continuity) and remains weakly bisimilar ($\approx$) to uninterrupted execution across the process boundary.
3. *(Zero False `AMBIGUOUS_HALT`s)* No `E2` Outbox dispatch that settles within the water-filling grace budget transitions to `AMBIGUOUS_HALT`, and no `ShutdownAborted` event increments any endpoint circuit breaker.

*Proof Sketch:* (1) `P_new` binds/receives the listening FD and passes `/readyz` in Phase 3 strictly *before* `P_old` ceases `accept()` in Phase 4; kernel backlog queues absorb any sub-millisecond handoff overlap without `ECONNREFUSED`. (2) Because `P_old` and `P_new` coordinate exclusively through MAC-authenticated `GSP2` rows in PostgreSQL under canonical lock ordering `(tenant_id, type_hash, entity_id)` and Strict Downward-Claim Prohibition, the dual-process handoff is an instance of the rolling $\{k, k+1\}$ cluster model proved in Theorem D3 (`96_FORMAL_PERSISTED_CPS_CRASH_BISIMULATION_AND_DISTRIBUTED_PROOFS.md`). (3) Follows directly from water-filling Phase 4 `E2` settlement and the breaker exclusion rule for `HostFailure::ShutdownAborted`. $\blacksquare$

---

## 3. Multi-Tenant Serverless / Edge Isolate Density (10,000+ Isolates / Node)

### 3.1 Density Target & Architectural Principles

Running 10,000+ isolated tenant workloads on a single commodity node (e.g., 16–64 vCPU, 16–64 GiB RAM) is impossible with OS processes or containers (whose kernel page tables, thread stacks, and libc/runtime heaps cost 15–50 MiB and 50–300 ms cold start each). Gift v1.5/v2.0 achieves **10,000+ isolates per node** with **sub-millisecond ($< 500\ \mu\text{s}$) cold start** by combining two swappable, memory-safe execution engines behind a unified **`IsolateHost` ABI**:

1. **Primary Engine (`gift-vm` Native Isolate):** Executes `GFVM1` bytecode with shared read-only module pages and pooled `SafeBumpSlab` arenas. Zero JIT compilation latency; instant cold start.
2. **Edge / Polyglot Engine (`WasmGC` Isolate):** Compiles Gift `L1-CIR` (via `wasm32-wasip2` + WasmGC proposal) into ahead-of-time (AOT) compiled shared immutable native code pages with per-isolate pooled bump/GC heaps and WIT component-model capability membranes.

### 3.2 Memory Architecture & Footprint Budget

The core insight enabling 10,000+ density is **strict separation of immutable shared code/metadata from mutable per-isolate bump arenas**:

```
┌─────────────────────────────────────────────────────────────────────────┐
│                SHARED IMMUTABLE READ-ONLY REGION (1x per build_hash)    │
│  [ GFVM1 CODE / AOT WasmGC .text ] [ CONSTS ] [ DFAS ] [ TYPES ] [GFC1] │
└───────────────────┬─────────────────────┬─────────────────────┬─────────┘
                    │ RO ref              │ RO ref              │ RO ref
        ┌───────────▼──────────┐ ┌────────▼─────────────┐ ┌─────▼──────────────┐
        │ Isolate #1 (Tenant A)│ │ Isolate #2 (Tenant B)│ │ Isolate #10,000    │
        │ • RegWindow (8 KiB)  │ │ • RegWindow (8 KiB)  │ │ • RegWindow (8 KiB)│
        │ • SafeBumpSlab(64KiB)│ │ • SafeBumpSlab(64KiB)│ │ • HIBERNATED       │
        │ • CapTable (4 KiB)   │ │ • CapTable (4 KiB)   │ │   (GSP2 CasRef:    │
        │ • Fuel/DRR (256 B)   │ │ • Fuel/DRR (256 B)   │ │    ~4 KiB index)   │
        └──────────────────────┘ └──────────────────────┘ └────────────────────┘
```

#### 3.2.1 Per-Isolate Resident Memory Budget (Target Capacity Model)

| Component | Active Small Isolate | Warm Idle Isolate | Hibernated Isolate |
| :--- | :---: | :---: | :---: |
| Immutable Code / `DFAS` / `TYPES` (amortized) | Shared (`~0 KiB` marginal) | Shared (`~0 KiB` marginal) | Shared (`~0 KiB` marginal) |
| Isolate Control Block (`IsolateCB`: `TenantCap`, fuel, DRR, trace ctx) | `4 KiB` | `4 KiB` | `1 KiB` (index entry) |
| Register Window / Wasm Call Stack (`R`) | `16 KiB` | `0 KiB` (returned to pool) | `0 KiB` |
| Pooled `SafeBumpSlab` / WasmGC Nursery (`A`) | `64 KiB` – `256 KiB` | `64 KiB` (retained slab) | `0 KiB` (`GFCBOR1` in `CasStore`) |
| **Total Marginal RAM per Isolate** | **`84 – 276 KiB`** | **`68 KiB`** | **`~1 KiB`** |
| **10,000 Isolates Aggregate RAM** | **`~1.5 – 2.7 GiB`** | **`~680 MiB`** | **`~10 MiB`** |

#### 3.2.2 Pooled Bump Arenas & Sub-Millisecond Cold-Start Pipeline

To eliminate `malloc`/`mmap`/page-fault jitter on cold start, the `IsolateHost` maintains pre-warmed, zeroed **Slab Size Classes**:
- **Class S0 (`64 KiB`)** — Micro-handlers, auth hooks, webhook validators.
- **Class S1 (`256 KiB`)** — Standard API & workflow step handlers (default).
- **Class S2 (`1 MiB`)** — Medium document/JSON/CBOR transformers.
- **Class S3 (`4 MiB` – `16 MiB`)** — Heavy batch/analytics isolates (capped at `MAX_ALLOC_BYTES = 16 MiB`).

**Cold-Start Latency Breakdown (Target: `< 500 us` $p_{99}$):**

| Stage | Operation | Target Budget |
| :---: | :--- | :---: |
| 1 | Lookup/map cached immutable `GFPLG1` / AOT `WasmGC` module by `plugin_hash` | `< 15 us` |
| 2 | Pop pre-zeroed `SafeBumpSlab` + `RegWindow` from lock-free per-core slab pool | `< 5 us` |
| 3 | Populate attenuated `PluginCapTable` from verified `TenantCap` + policy cache | `< 20 us` |
| 4 | Hydrate `InitialState` from `GSP2` / `CasRef` snapshot (if stateful) via `GFCBOR1` | `< 150 us` |
| 5 | Initialize `GFVM1` / WasmGC entry frame & enter first `ChargeFuel` block | `< 10 us` |
| **Total** | **End-to-End Cold Start (Stateless / Stateful)** | **`~50 us` / `~200 us` (`< 500 us` $p_{99}$)** |

**$O(1)$ Arena Reset & Zero Cross-Tenant GC Pauses:**
- For request-scoped `gift-vm` isolates, completing a request resets the `SafeBumpSlab` bump pointer to `0` (and zeroes touched pages asynchronously in a background scrubber thread before returning the slab to another tenant — preventing inter-tenant residual memory leakage).
- For `WasmGC` isolates, each isolate owns an **independent nursery heap** (never a global stop-the-world GC across tenants). GC collection work is charged directly against the isolate's fuel budget (`ChargeFuel`), so a garbage-heavy tenant slows only itself and never induces tail-latency spikes on neighboring tenants.

#### 3.2.3 Transparent Isolate Hibernation & Hydration

When node RAM crosses the high-watermark (`ISOLATE_POOL_HIGH_WM = 0.75 * mem_budget`), the **LRU-by-Idle-Time Hibernator** transparently evicts idle stateful isolates:
1. Wait until isolate is at a clean yield point (never mid-transaction).
2. Serialize live isolate state + `PersistedCps` frame into canonical `GFCBOR1` wrapped in a MAC-authenticated `GSP2` envelope and store in local NVMe/RAM-tier `CasStore` under tenant-scoped `CasKey`.
3. Scrub and return the `SafeBumpSlab` to the slab pool.
4. On the next incoming request, the `IsolateHost` hydrates the isolate from `CasStore` in `< 400 us` before dispatching.

### 3.3 Strict CPU, Fuel & Memory Fairness Scheduler

The `IsolateHost` runs a fixed pool of pinned OS worker threads (`N_workers = available_cores`, zero thread-per-tenant) driven by a **Two-Level Weighted Deficit Round-Robin (W-DRR) + Virtual-Fuel Fair Queuing (VFFQ)** scheduler:

1. **Level 1 — Tenant Fair Queue (VFFQ):** Each active tenant $T$ has weight $w_T > 0$ (derived from `TenantQuota` tier) and tracks virtual fuel consumed $V_T = \text{actual\_fuel}_T / w_T$. The scheduler always picks the runnable tenant with minimum $V_T$, guaranteeing that:
   - Under saturation, no single tenant exceeds `MAX_SINGLE_TENANT_WORKER_SHARE = 0.50` (matching Gift's locked multi-tenant quota policy), and any tenant receives at least $w_T / \sum_{j \in \text{active}} w_j$ of total CPU fuel.
   - When the node is underutilized, scheduling is **work-conserving** (idle cores serve available burst demand up to `tenant_burst_cap`).
2. **Level 2 — Cooperative Fuel-Quantum Preemption:** Within a tenant's queue, each isolate runs for at most one **Fuel Quantum** (`ISOLATE_QUANTUM_FUEL = 10_000` ticks $\approx 50\text{–}100\ \mu\text{s}$). At the `ChargeFuel` boundary where the quantum expires, `gift-vm` (or WasmGC epoch-check trap) parks the isolate's `RegWindow` in $O(1)$ and yields the worker core to the next tenant in the VFFQ heap.
3. **Hard Memory Watermarks:** Every isolate enforces `isolate_arena_bytes <= max_isolate_arena_bytes`, and every tenant enforces $\sum_{i \in T} \text{arena}_i + \text{cas\_staging}_T \le \text{max\_tenant\_mem\_bytes}$. Exceeding either limit fails deterministically with `HostFailure::QuotaExceeded(Memory)` without affecting other tenants.
4. **Control-Plane Bulkhead Isolation:** Consistent with Gift's bulkhead architecture, `/livez`, `/readyz`, `/metrics`, `EpochHandoffCoordinator`, and `GFTREC01` ring-buffer flushing execute on a dedicated 1–2 core `control_plane_rt` that is never shared with tenant isolates.

### 3.4 Honest Physical Security Boundaries (Microarchitectural Isolation Tiers)

Per Gift's **Honest Boundary Manifesto**, software-enforced `GFVM1` / `WasmGC` sandboxing provides mathematical logical isolation (Theorem P1) but shares physical CPU caches, branch predictors, and speculative execution pipelines across isolates on the same core. Gift v1.5/v2.0 exposes three explicit, operator-selectable **Tenant Isolation Tiers**:

| Isolation Tier | Mechanism | Density / Node | Cold Start | Threat Model Covered |
| :--- | :--- | :---: | :---: | :--- |
| **Tier S1 (Shared-Core Isolate)** | `gift-vm` / `WasmGC` pooled `SafeBumpSlab`, coarsened virtual clock (`>= 1 ms` jitter on untrusted plugins), zero raw pointers | **10,000+** | `< 500 us` | First-party multi-tenant SaaS, verified `ZoneA_Pure` plugins, logical tenant bugs & DoS |
| **Tier S2 (Core-Pinned / Process-Pool)** | Dedicated OS worker process + `seccomp-bpf` + SMT-sibling avoidance + `Secret<T>` constant-time kernels | **500 – 2,000** | `< 2 ms` | Semi-trusted customer plugins handling sensitive PII/financial data |
| **Tier S3 (MicroVM Hardware Sandbox)** | `gift-vm` inside lightweight KVM microVM (e.g., Firecracker/Cloud Hypervisor) per high-assurance tenant | **100 – 500** | `50 – 150 ms` | Hostile untrusted third-party code requiring hardware Spectre/MDS boundary |

### 3.5 Formal Theorem for Multi-Tenant Isolate Density & Fairness

#### Theorem I1 (Bounded Memory, $O(1)$ Scrubbing & Weighted Fair Fuel Allocation)
*For a node running $M$ concurrent isolates across $K$ tenants under the `IsolateHost` VFFQ + pooled-slab architecture:*
1. *(Zero OOM Cascade)* Total mutable isolate memory is strictly bounded by $\min(M_{\text{pool\_cap}}, \sum_{T=1}^K \mathsf{max\_tenant\_mem\_bytes}_T)$. Any isolate attempting to exceed its slab or tenant cap traps locally with `QuotaExceeded(Memory)` without triggering OS OOM-killer or corrupting sibling isolates.
2. *(Zero Residual Data Leakage)* Every slab returned to the shared pool is zero-scrubbed before reassignment to any tenant $T' \neq T$, preventing cross-tenant uninitialized-memory disclosure.
3. *(Bounded Starvation / Latency Fairness)* Under contention with $K_{\text{act}}$ active tenants of equal weight, any runnable tenant's wait time between consecutive fuel quanta is strictly bounded by $(K_{\text{act}} - 1) \cdot T_{\text{quantum}}$, independent of whether any neighbor executes an infinite loop.

*Proof Sketch:* (1) Every allocation checks both `slab.remaining >= size` and atomic `tenant_mem_counter.fetch_add(size) <= cap` before advancing the bump pointer. (2) The slab pool transitions every released slab through a mandatory `DIRTY -> SCRUBBING -> CLEAN` state machine; only `CLEAN` slabs enter the cross-tenant free list. (3) Follows from Theorem P2 (every isolate yields at `ISOLATE_QUANTUM_FUEL`) and the standard VFFQ worst-case fair lag bound. $\blacksquare$

---

## 4. Live Replay Debugging (`GFTREC01` Production Flight Recorder)

### 4.1 Zero-Overhead Production Capture Architecture

Traditional production tracing records every function call or variable mutation, incurring 20–100% CPU overhead and gigabytes of PII-laden logs. Gift exploits **Determinism by Construction** (Theorem S7: `core_m0` and `GFVM1` are 100% deterministic given their boundary inputs) to build a **sub-1% CPU overhead, zero-allocation production flight recorder** (`GFTREC01` v1.5).

#### 4.1.1 The Record-Only-Nondeterminism Principle

On the hot path, the production runtime **never** records internal pure computations, register values, or intermediate local variables. It records **only** the minimal nondeterministic boundary events required for `SimRuntime` to reconstruct the exact execution state bit-for-bit:

1. **Periodic `InitialSnapshot` Anchor:** Reference to the entity/workflow's pre-window `GSP2` `State` CBOR + `PersistedCps<S>` frame + `CasRef` blob digests (captured once per ring wrap or workflow resume, not per step).
2. **`event_stream` (Stream 1):** Domain events (`seq`, `logical_tick`, `W3C trace_ctx`, `event_cbor`, `state_hash_before`, `decision_tag`, `state_hash_after`).
3. **`host_outcomes` (Stream 2):** Every Zone C `HostCall` and plugin membrane crossing (`call_id`, `adapter_id`, `op_id`, `request_digest`, `Ok(cbor) | Err(HostFailure) | Panic(HostPanicErr)`, `sim_clock_ns`, `rng_draw`).
4. **`scheduler_and_evolution_stream` (Stream 3 — v1.5 Extension):** Nondeterministic runtime decisions:
   - `RaceWinner(branch_ledger_id, arm_idx)`
   - `PluginSwapEvent(slot_id, old_plugin_hash, new_plugin_hash, logical_tick)`
   - `PluginFuelTrap(slot_id, pc, consumed_fuel, cap)`
   - `EpochHandoffEvent(from_epoch, to_epoch, from_build_hash, to_build_hash, logical_tick)`
5. **`fault_markers` (Stream 4):** Triggering anomaly markers (`AmbiguousHalt`, `StepRejectAnomaly`, `PluginTrap`, `SagaCompensateFail`, `SigtermInjected`, `LeaseExpired`, `HostPanic`, `OperatorSnapshot`).

#### 4.1.2 Lock-Free Per-Worker Ring Buffer Design

```
  Worker Thread (Hot Path: < 40 ns / event, 0 heap allocs, 0 syscalls)
       │
       ▼  atomic store (release) to 64B cache-line aligned slot
  ┌────┬────┬────┬────┬────┬────┬────┬────┬────┬────┬────┬────┐
  │ E0 │ E1 │ E2 │ .. │ .. │ En │    │    │    │    │    │    │  GIFT_REC_RING_BYTES
  └────┴────┴────┴────┴────┴────┴────┴────┴────┴────┴────┴────┘  (e.g., 8 MiB / worker)
       ▲  (overwrite oldest in steady state)       │
       │                                           │ (ONLY on Fault Marker or
       │                                           │  Operator Snapshot Trigger)
       │                                           ▼
       │                             ┌─────────────────────────────┐
       │                             │ Background Flusher (Ctrl RT)│
       │                             │ 1. Freeze ring window       │
       │                             │ 2. Scrub @pii (keyed BLAKE3)│
       │                             │ 3. Verify 0 Secret<T>       │
       │                             │ 4. Seal chained BLAKE3 MAC  │
       │                             │ 5. Write tenant *.gftr blob │
       │                             └─────────────────────────────┘
```

- **Zero Hot-Path Contention:** Each worker thread writes to its own thread-local SPSC ring buffer (no global lock, no cross-core cache-line bouncing).
- **Zero Allocation:** Fixed pre-allocated ring memory (`GIFT_REC_RING_BYTES = 8 MiB` default per worker, configurable `2 MiB..64 MiB`). Payloads exceeding inline slot size (`512 B`) reference immutable `CasRef` digests rather than copying large blobs into the ring.
- **Zero Overhead When Healthy:** In steady-state healthy operation, the ring simply wraps in memory — **zero disk I/O, zero network I/O, zero compression CPU, zero serialization allocations**. CPU overhead is empirically bounded below `< 1%` (a single cache-line memcpy + atomic index increment per boundary event).
- **Zero-Leak Security & Privacy Scrubbing:**
  - `Secret<T>` is structurally absent from `State`/`Event`/`PersistedCps` (`E-SEC-001`) and stripped from `HostCall` logs (`request_digest` only — raw secret bytes never enter the ring buffer).
  - `@pii(scrub = Hash | Mask | Drop)` fields are scrubbed *before* externalization by the background flusher using a **per-incident ephemeral keyed BLAKE3** (`K_incident`), which preserves equality joins and `BoundedStr<N>` length invariants during replay while preventing raw PII from ever leaving production.

### 4.2 `GFTREC01` v1.5 Wire Format Extension (Backward-Compatible)

`GFTREC01` v1.5 preserves the locked 96-byte v1 header (`magic = "GFTREC01"`, `version`, `flags`, `build_hash`, `epoch_id`, `design_id_hash`, `initial_state_hash`, `config_digest`, scrubbed `SimConfig`) and adds two optional backward-compatible header flags:
- `FLAG_HAS_PLUGIN_MANIFESTS (0x0010)`: Embeds a `PluginTable` mapping every `plugin_hash` executed during the trace window to its `slot_id`, `host_abi_epoch`, and optional embedded `GFPLG1` bundle (or content-addressed registry URI) so offline laptop replay has exact plugin bytecode.
- `FLAG_HAS_EPOCH_HANDOFF (0x0020)`: Records `EpochHandoffEvent` transitions (`build_hash_k -> build_hash_k+1`) so traces spanning a live Axiom A2 upgrade hydrate both epochs' decoders cleanly.

Every frame in the `*.gftr` file carries a chained BLAKE3 integrity tag:
$$\mathsf{frame\_mac}_i = \mathsf{BLAKE3}(\texttt{"GIFT:REC:MAC:V1\0"} \;\|\; \mathsf{frame\_mac}_{i-1} \;\|\; \mathsf{frame\_bytes}_i)$$
guaranteeing tamper-evidence and truncation detection (`E-OPS-RPL-CORRUPT-TRACE`).

### 4.3 Deterministic Laptop Replay & Logarithmic-Space Reverse-Stepping

An engineer downloads a failed tenant trace (`gift ops fetch-trace <incident_id> -o fail.gftr`) and launches interactive time-travel debugging on a laptop with a single command:

`gift debug --replay fail.gftr --verify-hashes --break-at-fault`

#### 4.3.1 Hydration & Verification Gate

1. **Integrity & Build Attestation:** Validates `GFTREC01` magic, chained `frame_mac` (`E-OPS-RPL-CORRUPT-TRACE`), host `build_hash` (`E-OPS-RPL-BUILD-MISMATCH`), and every referenced `GFPLG1` `plugin_hash` (`E-PLG-RPL-HASH-MISMATCH`).
2. **Deterministic Hydration:** Boots local `SimRuntime` + `ReplayHostDriver` from `InitialSnapshot`, pre-loads the recorded `host_outcomes` and `scheduler_and_evolution_stream` queues, and attaches `GFTSPAN2` (`target/gift_spans.bin` + plugin `GFTSPAN2_DEBUG` sections) to map compiled symbols and `PersistedCps` yield points back to exact Gift source lines and variable names.
3. **Per-Step Hash Verification:** As `SimRuntime` replays each `logical_tick`, it verifies `BLAKE3(state_after) == event.state_hash_after`. Any mismatch immediately halts with `E-OPS-RPL-DIVERGENCE`, pinpointing the exact tick where local code diverged from production.

#### 4.3.2 Logarithmic-Space Reverse-Stepping Engine (Checkpoint Pebble Tree)

Reverse-stepping (`step-back`, `reverse-next`, `reverse-continue`, `goto-tick <T>`, `reverse-watch <expr>`) does **not** record a full memory dump on every instruction. Instead, the local `SimRuntime` debugger maintains a **Logarithmic-Space Checkpoint Pebble Tree** (inspired by classical reversible checkpointing / `rr` replay):

1. **Coarse-Grained Snapshot Anchors:** During initial forward pass to the fault tick $T_{\text{fault}}$, `SimRuntime` captures lightweight in-memory `State + PersistedCps + PluginArena` snapshots at exponentially spaced intervals (or fixed stride $C = 64$ events, capped at a bounded RAM budget `DAP_CHECKPOINT_BUDGET_MB = 512 MiB` with logarithmic thinning as trace length grows).
2. **Exact Reverse-Step Execution (`goto-tick(t - 1)`):**
   - Locate the nearest cached checkpoint $t_c \le t - 1$.
   - Clone $t_c$ into a scratch `SimRuntime` instance in $O(1)$ (copy-on-write `CowArc` state).
   - Deterministically replay forward from $t_c \to t - 1$ using the recorded `GFTREC01` boundary inputs (zero network, zero disk, zero DB — pure in-memory `core_m0` + `GFVM1` execution at $> 100,000$ ticks/sec, completing in `< 1 ms` for typical stride $C = 64$).
   - Within a single `GFVM1` plugin invocation, instruction-level reverse-stepping replays from the plugin's entry snapshot to target `fuel_remaining + 1` (since fuel strictly decreases per basic block, `(logical_tick, invocation_id, fuel_remaining)` forms a **strict total order** over every program point).
3. **Seamless Host $\leftrightarrow$ Plugin Stack & Secret Masking:**
   - Via `GFTSPAN2`, the DAP adapter collapses `RuntimeGlue` and `HideFrame` frames, renders logical `PersistedCps` await chains alongside `GFPLG1` plugin call frames as a single unified call stack, pretty-prints `Bounded*` and `Decimal`/`Money` types, and hard-masks any local marked `is_secret == true` to `<REDACTED:Secret<T>>`.
4. **1-Command Regression & Shrinking Export:**
   - `gift replay fail.gftr --shrink --to-dst-test tests/regressions/inc_42.gift` automatically delta-debugs the `GFTREC01` event sequence to the minimal failing prefix that reproduces the fault and emits a standalone deterministic `@dst` test case.

### 4.4 Formal Theorem for `GFTREC01` Replay & Reverse-Stepping

#### Theorem R1 (Bit-Exact Forward/Reverse Replay Equivalence & Zero-Secret Leakage)
*For any verified Gift program $P$ (including hot-loaded `GFPLG1` plugins and Axiom A2 epoch handoffs) whose production execution produces a valid `GFTREC01` trace $\mathcal{R}$ terminating at tick $T_{\text{fault}}$:*
1. *(Bit-Exact Forward Determinism)* Replaying $\mathcal{R}$ in `SimRuntime` from `InitialSnapshot` reproduces the exact sequence of `state_hash_after` digests and fault markers at every tick $0 \le t \le T_{\text{fault}}$, with zero divergence (`E-OPS-RPL-DIVERGENCE` is impossible unless a TCB/hardware bug occurred).
2. *(Reverse-Step Soundness)* For every tick $t \in [1, T_{\text{fault}}]$ and every `GFVM1` plugin step $(t, \phi)$, executing `goto-tick(t - 1)` via the Checkpoint Pebble Tree produces a machine state bit-identical to the forward state at $t - 1$.
3. *(Zero-Secret Non-Interference)* No byte of any `Secret<T>` value ever appears in $\mathcal{R}$ or in any DAP inspection frame.

*Proof Sketch:* (1) Every pure computation in `core_m0` and `GFVM1` is deterministic (Theorem S7); every nondeterministic input (events, `HostCall` outcomes, virtual clock, RNG draws, `race` winners, plugin swaps, epoch handoffs) is captured verbatim in $\mathcal{R}$. By induction on $t$, the replayed state equals the production state at every tick. (2) By (1), replaying from any valid checkpoint $t_c \le t - 1$ to $t - 1$ is a pure function of $(\text{snapshot}(t_c), \mathcal{R}[t_c..t-1])$, yielding the unique bit-identical state at $t - 1$. (3) `Secret<T>` is statically excluded from `State`/`Event`/`PersistedCps`/`Observe` (`E-SEC-001`, `E-SEC-002`, Doc `100`), `HostCall` logs record only `request_digest`, and `GFTSPAN2` `is_secret` enforces unconditional DAP redaction. $\blacksquare$

---

## 5. Cross-Cutting Synergy Matrix (How the Four Pillars Compose)

The four Track B7 subsystems are architected as a single cohesive runtime rather than four bolted-on features:

| Interaction Pair | Exact Behavioral Contract |
| :--- | :--- |
| **`GFPLG1` $\times$ Axiom A2 Live Handoff** | During Phase 2 (`VERIFY_CONTRACT`), `P_new` receives the active `PluginSlot` manifest table from `P_old` over UDS, pre-loads and verifies all active `GFPLG1` bundles before Phase 3 (`DUAL_LISTEN`), and ensures zero plugin cold-start spike at cutover. |
| **`GFPLG1` $\times$ 10,000+ Isolate Density** | Every `GFPLG1` plugin runs as an isolate on the exact same `IsolateHost` pooled `SafeBumpSlab` + VFFQ scheduler. Tenant plugins and tenant serverless handlers share one unified `TenantQuota` memory/fuel envelope. |
| **Live Handoff $\times$ 10,000+ Isolate Density** | Before `P_old` retires in Phase 5, warm stateful isolates in `P_old` are hibernated into `GSP2` `CasRef` snapshots (taking `< 200 us` each); `P_new` hydrates them lazily on next request without dropping tenant state. |
| **All Three $\times$ `GFTREC01` Flight Recorder** | `PluginSwapEvent`, `PluginFuelTrap`, `IsolateQuotaExceeded`, and `EpochHandoffEvent` are first-class Stream 3 markers in `GFTREC01` v1.5, guaranteeing that a failure triggered *during* a hot plugin reload or live epoch handoff under multi-tenant contention still replays and reverse-steps deterministically on a laptop. |

---

## 6. Class B Diagnostic Registry Extensions (Unified Registry v3 Aligned)

All new diagnostics follow the locked Doc `98` taxonomy (`E-<DOMAIN>-<SUB>-<NAME>`), with zero collisions against the 466 locked Class A codes:

| Canonical Code | Subsystem | Trigger Condition & Deterministic Recovery Action |
| :--- | :--- | :--- |
| `E-PLG-VER-UNSUPPORTED-VERSION` | `GFPLG1` Loader | `GFPLG1` header `format_version` unsupported by host runtime; reject bundle before dispatch. |
| `E-PLG-VER-ZONE-C-FORBIDDEN` | `GFPLG1` Loader | Plugin attempts to declare `Zone C` or native FFI; structurally forbidden in sandboxed plugins. |
| `E-PLG-VER-BAD-SIGNATURE` | `GFPLG1` Loader | Ed25519 signature or `bundle_merkle_root` fails verification against trusted PKI; reject bundle. |
| `E-PLG-VER-UNMETERED-LOOP` | `GFVM1` Verifier | CFG back-edge lacks a `ChargeFuel(c >= 1)` instruction; reject bundle (preserves Theorem P2). |
| `E-PLG-CAP-ESCALATION` | `GFPLG1` Membrane | `PluginManifest` requests capability outside $\mathcal{C}_{\text{pol}}(T, P) \subseteq \mathcal{C}_{\text{host}}(T)$; reject admission. |
| `E-PLG-RUN-OUT-OF-FUEL` | `gift-vm` Runtime | Fuel counter $\phi < c$; trap deterministically, `ROLLBACK TO SAVEPOINT`, drop `SafeBumpSlab`. |
| `E-PLG-RUN-AUTO-ROLLBACK` | `PluginSlot` Guard | Version $v+1$ breached trap-rate or invariant guard; atomic CAS rollback to $v$ and quarantine $v+1$. |
| `E-PLG-RPL-HASH-MISMATCH` | `gift replay` | Local plugin bundle hash differs from `plugin_hash` recorded in `GFTREC01` `PluginTable`. |
| `E-HOT-EPOCH-INCOMPATIBLE` | Live Handoff | Phase 2 Axiom A2 contract check found missing `@schema_lens` or dropped $\mathsf{CompReg}_k$ decoder; abort handoff cleanly. |
| `E-HOT-HANDOFF-READY-TIMEOUT` | Live Handoff | `P_new` failed `/readyz` within `HANDOFF_READY_TIMEOUT_MS`; terminate `P_new`, retain `P_old`. |
| `E-HOT-DOWNWARD-CLAIM-VIOLATION` | Live Handoff | Invariant assertion: Epoch $k$ worker attempted to claim $\mathsf{ep} > k$ frame; immediate fail-closed abort. |
| `E-ISO-MEM-ARENA-EXHAUSTED` | `IsolateHost` | Isolate exceeded `max_isolate_arena_bytes` or `max_tenant_mem_bytes`; trap with `QuotaExceeded(Memory)`. |
| `E-ISO-CPU-FUEL-RATE-LIMITED` | `IsolateHost` | Tenant exceeded `tenant_fuel_per_sec` GCRA bucket; shed with `429` + `Retry-After`. |
| `E-ISO-TIER-POLICY-MISMATCH` | `IsolateHost` | Untrusted plugin requested on `Tier S1` when operator policy mandates `Tier S2`/`S3`; deny admission. |
| `E-RPL-RING-OVERFLOW-DROPPED` | `GFTREC01` Flusher | Burst rate exceeded `GIFT_REC_RING_BYTES` before flush; emit explicit `WindowTruncated` marker (never silent gaps). |

---

## 7. Verification, SLO Targets & Formal Proof Obligations (Track B7)

### 7.1 Target Operational SLOs (Reference Commodity Node: 32 vCPU / 32 GiB RAM)

| Metric | Target SLO | Measurement Boundary |
| :--- | :---: | :--- |
| `GFPLG1` Atomic Hot-Swap / Rollback Latency | `< 1 ms` ($p_{99.9}$) | Single atomic RCU CAS + EBR guard |
| `GFPLG1` Trap Rollback State Consistency | `100%` (0 leaked writes) | `Db.Tx` savepoint + `SafeBumpSlab` reset |
| Live Epoch Handoff Dropped TCP Connections | `0` | Phases 1–6 under 10k RPS sustained load |
| Live Epoch Handoff Deploy-Induced `AMBIGUOUS_HALT`s | `0` | Water-filling Phase 4 `E2` settlement |
| Isolate Density per 32 GiB Node | `>= 10,000` isolates | Pooled `SafeBumpSlab` + `CasStore` hibernation |
| Isolate Cold-Start Latency (Stateless / Stateful) | `< 100 us` / `< 500 us` ($p_{99}$) | Pre-zeroed slab pop + cached RO module |
| `GFTREC01` Production Hot-Path CPU Overhead | `< 1.0%` | Lock-free SPSC ring buffer, zero syscalls |
| Laptop `gift debug --replay` `step-back` Latency | `< 5 ms` ($p_{99}$) | Checkpoint Pebble Tree ($C = 64$) in `SimRuntime` |

### 7.2 Formal Mechanization & Tier 2 DST Chaos Suite

1. **Lean 4 / TLA+ Proof Targets (Extending M42 `GiftDistributed` & `GiftSim`):**
   - `GiftPlugin/SandboxNonEscalation.lean` — Mechanization of Theorems **P1**, **P2**, **P3** over `GFVM1` abstract machine.
   - `GiftLiveHandoff/DualProcessEpochHandoff.tla` — TLA+ model checking of the 6-Phase Handoff protocol with arbitrary crashes of `P_old` or `P_new` at every phase boundary, verifying Theorem **H1** (zero dropped connections, zero stranded `PersistedCps` frames, zero downward claims).
   - `GiftReplay/PebbleReverseEquiv.lean` — Mechanization of Theorem **R1** (equivalence of checkpoint-pebble reverse-stepping to forward execution).
2. **Tier 2 `SimRuntime` Deterministic Chaos Matrix:**
   - **Chaos-B7-1 (Plugin Trap Storm):** Inject `OutOfFuel` and `ArenaExhausted` traps at every instruction offset inside a hot-loaded `GFPLG1` plugin; assert 0 leaked DB rows, 0 leaked `CasRef` pins, and automatic CAS rollback to version $v$.
   - **Chaos-B7-2 (Mid-Handoff Kill -9):** Crash `P_new` during Phases 2, 3, and 4 and crash `P_old` during Phase 5 under active Tier I/II/III `PersistedCps` workflows and `E2` dispatches; assert 0 lost workflows and 0 false `AMBIGUOUS_HALT`s.
   - **Chaos-B7-3 (10,000-Tenant Noisy-Neighbor Flood):** Run 9,999 well-behaved isolates alongside 1 adversarial infinite-loop + allocation-bomb tenant; assert $p_{99}$ latency of honest tenants remains within $1.2\times$ baseline and total node RSS stays below `ISOLATE_POOL_HIGH_WM`.
   - **Chaos-B7-4 (Cross-Epoch Reverse-Step Roundtrip):** Trigger a fault immediately after a `PluginSwapEvent` and `EpochHandoffEvent`, materialize `*.gftr`, replay forward and reverse-step backward across both boundaries; assert 0 `E-OPS-RPL-DIVERGENCE` and 0 `Secret<T>` bytes in trace.

---

## 8. Class A Non-Regression & Track B7 Architectural Decision Summary

| Decision ID (M43 Track B7) | Core Decision | Class A Impact |
| :--- | :--- | :--- |
| **B7-D1 (`GFPLG1` Container)** | Signed, content-addressed `GFVM1` plugin bundle with mandatory `ChargeFuel` verification, `TenantCap` attenuation, and RCU atomic swap/rollback. | **Zero** (`GFVM1` ISA & `GFC1 v2` unchanged; +0 LOC Wall 2 TCB). |
| **B7-D2 (Dual-Process Handoff)** | Same-host Axiom A2 live patching via UDS `SCM_RIGHTS`/`SO_REUSEPORT` dual-process handoff rather than unsafe in-process binary patching. | **Zero** (Preserves `build_hash`, `GFTSPAN2`, and Theorem D3 verbatim). |
| **B7-D3 (Pooled Isolate Density)** | 10,000+ isolates/node via shared RO code pages, pre-zeroed `SafeBumpSlab`/WasmGC arenas, VFFQ fuel preemption, and 3 explicit physical isolation tiers (`S1`–`S3`). | **Zero** (Reuses `TenantQuota`, `GSP2`, and `CasRef` unchanged). |
| **B7-D4 (`GFTREC01` v1.5 Reverse Replay)** | Lock-free per-worker ring buffer recording only nondeterminism (`< 1%` overhead), trigger-on-fault keyed-BLAKE3 PII scrubbing, and logarithmic-space Checkpoint Pebble Tree DAP reverse-stepping. | **Zero** (Backward-compatible flag extension on locked `GFTREC01` v1). |
