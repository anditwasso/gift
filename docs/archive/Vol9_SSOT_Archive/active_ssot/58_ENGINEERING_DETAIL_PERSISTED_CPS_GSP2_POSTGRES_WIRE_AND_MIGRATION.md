# 58. Engineering Detail: `PersistedCps<S>` (`GSP2`) Wire Frame, Postgres DDL, Deadlock-Free Lock Ordering, Idempotency & Zero-Downtime Rolling Migration

> **Milestone 38 — Pure Design Specification Only (Zero Rust Implementation)**  
> **Document Role:** Byte-Exact Runtime Persistence, Wire Cryptography, PostgreSQL Storage Engine & Rolling-Evolution Engineering Specification for `gift-runtime`, `gift-codegen-rust` (`P7`), and `gift migrate`.  
> **Normative Upstream Dependencies:** Doc `14` (Zero-Downtime Schema, Typestate & CPS Migration Calculus), Doc `18` (`TS-CPS-1..3`, `TEN-CPS-3`, `IDEMP-1..3`), Doc `41` (MVS-2A, `StaleView`, `reenter<S>`, `!CPS`), Doc `49` (`P4`–`P7` CPS Transform & `GSP2`), Doc `51` (`SimRuntime` & `GFTREC01`), Doc `52` (Frozen 30 `std.*` Unified Signatures), `ADR-029`, `ADR-032`, `ADR-033`, `ADR-034`, `ADR-067`.  
> **Constitution Invariants Preserved:**
> - **Cryptographic Separation (HC-03 / HC-09):** `BLAKE3` exclusively outside Wall 2 with null-terminated ASCII domain prefixes `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`; `CRC32C` (4B) for storage bit-rot detection; `SHA-256` strictly confined to Wall 2 (`GFC1 v2`, `GFI1 v2`, `schema.lock` manifest hash).
> - **Wire Naming Separation (NC-04):** `GSP2` = `PersistedCps<S>` durable checkpoints exclusively; `GFTSPAN2` = debug/span symbols exclusively; `GFCBOR1` = RFC 8949 §4.2 Deterministic CBOR.
> - **Zero Magic Numbers (Constitution Law 9):** All operational ceilings (`max_cps_frame_bytes`, `warn_cps_frame_bytes`, `drain_ttl_secs`, `lock_timeout_ms`, `backfill_batch_size`, `idempotency_ttl_secs`) live in `gift.toml [limits.*]`; only Class 1 wire/protocol constants (header field widths, magic bytes, tag partitions) are fixed.
> - **Zero `@` / Frozen 30 Keywords / `+0 LOC` Wall 2 TCB:** All Gift examples use M36/M37 locked Return-First syntax (`-> T ! E with Eff`), `std.bytes.SchemaLens`, `std.durable.CpsMigration`, and zero `@` attributes.

---

## 1. Byte-Exact `GSP2` Checkpoint Wire Frame & `CpsTenantHeader` MAC

Every suspended durable workflow (`PersistedCps<S>`) is persisted as a single self-contained, authenticated **`GSP2`** binary frame stored in `gift_cps_checkpoints.gsp2_frame` (and mirrored into `GFTREC01` flight-recorder traces for time-travel `gift replay`).

### 1.1 Wire Frame Architecture Overview

A `GSP2` frame consists of **four contiguous byte regions** with **zero unauthenticated bytes**:

```text
+------------------------------------------------------------------------------+
| Region 1: CpsTenantHeader (Fixed 160-byte Little-Endian Binary Prefix)       |
|   Bytes [0..160): magic, wire_version, flags, key_id, role_tag, epoch_id,    |
|   fence_token, workflow_id[16], tenant_id[16], tenant_id_hash[32],           |
|   principal_id[16], frame_schema_hash[32], state_machine_pc,                 |
|   pinned_flags_inline, cbor_payload_len                                      |
+------------------------------------------------------------------------------+
| Region 2: Authenticated GFCBOR1 Payload (Exact cbor_payload_len Bytes)       |
|   Bytes [160 .. 160 + cbor_payload_len): RFC 8949 §4.2 CDE Canonical Map     |
|   { 1: workflow_name, 2: state_name, 3: pinned_flags_ext,                    |
|     4: compensate_stack, 5: locals_cbor }                                    |
+------------------------------------------------------------------------------+
| Region 3: mac_blake3_keyed_32B (Fixed 32-byte Keyed BLAKE3 Auth Tag)         |
|   Bytes [160 + L .. 192 + L): BLAKE3_KEYED(k_frame, Region 1 || Region 2)    |
+------------------------------------------------------------------------------+
| Region 4: frame_crc32c (Fixed 4-byte Castagnoli CRC32C Storage Trailer)      |
|   Bytes [192 + L .. 196 + L): u32 LE CRC32C over Bytes [0 .. 192 + L)        |
+------------------------------------------------------------------------------+
Total Frame Size = 196 + cbor_payload_len bytes (<= [limits.durable].max_cps_frame_bytes)
```

> **Design Rationale (Why Trailer MAC + CRC32C Instead of Header-Only MAC):** Placing `mac_blake3_keyed_32B` immediately after Region 2 allows single-pass streaming MAC computation on write (`hasher.update(header); hasher.update(cbor_payload)`) and single-pass constant-time verification on read **strictly before** invoking the `GFCBOR1` decoder. Placing `frame_crc32c` last enables cheap hardware-accelerated (`SSE4.2` / `ARMv8 CRC`) bit-rot detection (`E-INT-CRC-MISMATCH`) during WAL/storage scrubs without loading KMS keys.

---

### 1.2 Byte-Exact `CpsTenantHeader` Field Table (160 Bytes Fixed)

All multi-byte integers are **little-endian (LE)**, packed with zero implicit padding. Total fixed prefix = **160 bytes** (exactly 2.5 cache lines / 20 × 8-byte words).

| Offset | Size (B) | Field Name | Wire Type | Exact Value / Semantic Contract |
| :--- | :--- | :--- | :--- | :--- |
| `0x00` | `4` | `magic` | `[u8; 4]` | Exact ASCII `b"GSP2"` (`0x47 0x53 0x50 0x32`). Any other value -> `Halt(CpsCorruptMagic)`. |
| `0x04` | `1` | `wire_version` | `u8` | `0x02` (locked for Gift v1.0). Unknown version -> `Halt(CpsUnsupportedWireVersion)`. |
| `0x05` | `1` | `flags` | `u8` | Bitfield: `bit 0` = `HAS_PINNED_FLAGS_EXT` (key `3` present in CBOR); `bit 1` = `HAS_COMPENSATE_STACK` (key `4` non-empty); `bit 2` = `IS_IMPERSONATED_AUDIT` (originated under `Tenant.impersonate`); `bits 3..7` = MUST be `0` (`E-RT-GSP2-RESERVED-FLAGS`). |
| `0x06` | `2` | `key_id` | `u16` LE | Monotonic KMS key-rotation generation ID (`1..=65535`; `0` reserved invalid). Selects active or previous cluster root key $K_{\text{root}}[\text{key\_id}]$. |
| `0x08` | `2` | `role_tag` | `u16` LE | `Session<out Role>` discriminant (`RoleSpec` stable tag from `schema.lock`) re-verified by `DurableLease.reverify()` on resume. |
| `0x0A` | `2` | `reserved_pad` | `[u8; 2]` | MUST be `[0x00, 0x00]` (8-byte alignment for `epoch_id`). Non-zero -> reject before decode. |
| `0x0C` | `4` | `state_machine_pc` | `u32` LE | Fast-path dense basic-block jump index (`0..=N_states-1`) for **same-epoch** (`frame_schema_hash == local_hash`) $O(1)$ resume dispatch. Ignored on cross-epoch upcast, which resolves exclusively via position-independent `state_name` (CBOR key `2`). |
| `0x10` | `8` | `epoch_id` | `u64` LE | Workflow schema epoch $E \ge 1$ at checkpoint creation (`gift_schema_control` epoch). Prevents epoch confusion and cross-epoch splicing. |
| `0x18` | `8` | `fence_token` | `u64` LE | Monotonic storage `FencingToken` (`BIGSERIAL` / Raft term+index) from the lease that wrote this checkpoint. Bound into MAC and Postgres CAS guard. |
| `0x20` | `16` | `workflow_id` | `[u8; 16]` | Canonical 128-bit UUIDv7 workflow instance identifier (bijective with `gift_cps_checkpoints.workflow_id`). |
| `0x30` | `16` | `tenant_id` | `[u8; 16]` | Canonical 128-bit UUIDv7 `TenantId` $t_0$ for RLS binding (`SET LOCAL gift.tenant_id = $t_0`). |
| `0x40` | `32` | `tenant_id_hash` | `[u8; 32]` | Domain-separated tenant digest: `BLAKE3("GIFT:TENANT:HASH:V1\0" || tenant_id[16])`. Used as the fixed-width HKDF/BLAKE3 subkey salt and privacy-preserving metric/index routing key; verified on resume against `BLAKE3("GIFT:TENANT:HASH:V1\0" || worker_claimed_tenant)`. |
| `0x60` | `16` | `principal_id` | `[u8; 16]` | Canonical 128-bit `PrincipalId` $p_0$ of the actor who initiated the workflow (for `DurableLease.reverify()` and `GFAUDIT1`). |
| `0x70` | `32` | `frame_schema_hash` | `[u8; 32]` | Span-free, SCC-stratified schema fingerprint: `BLAKE3("GIFT:CPS:FRAME:V2\0" || CanonicalFrameSchema)` (Doc `49` §3.4). |
| `0x90` | `8` | `pinned_flags` | `u64` LE | Inline 64-bit bitset of boolean feature flags evaluated via `std.flags.eval_pinned` prior to first yield (covers 99% of workflows with zero CBOR overhead). Overflow/non-boolean flags spill to CBOR key `3` (`flags & 0x01 == 1`). |
| `0x98` | `4` | `cbor_payload_len` | `u32` LE | Exact byte length $L$ of Region 2 (`GFCBOR1` payload). Must satisfy `2 <= L <= [limits.durable].max_cps_frame_bytes` (default `262_144` B; compile-time warning `W-DUR-CPS-FRAME-LARGE` at `65_536` B) AND `196 + L == total_blob_len`. |
| `0x9C` | `4` | `header_reserved` | `[u8; 4]` | MUST be `[0x00; 4]` (pads Region 1 to exact `0xA0 = 160` bytes). Non-zero -> reject before decode. |

#### Region 2: Canonical `GFCBOR1` Payload (Bytes `[160 .. 160 + L)`)

Encoded strictly under **RFC 8949 §4.2 Core Deterministic Encoding (CDE)** (`GFCBOR1`): strictly ascending integer map keys, minimal integer widths, zero indefinite-length containers, zero duplicate keys, and zero non-canonical NaN payloads.

```text
GFCBOR1 Top-Level Map (integer keys 1..=5 in strictly ascending order):
  1 => workflow_name:    tstr (<= 128 bytes, canonical Gift path e.g. "commerce.checkout.approve_refund")
  2 => state_name:       tstr (<= 64 bytes, position-independent yield-point symbol e.g. "AwaitShippingLabel")
  3 => pinned_flags_ext: bstr (present iff flags & 0x01 != 0; canonical GFCBOR1 map of non-bool/overflow flags)
  4 => compensate_stack: array of CompensateFrame (present iff flags & 0x02 != 0):
         [ { 1: epoch_id (u64),
             2: action_id (tstr <= 64 bytes),
             3: orig_idempotency_key (tstr <= 128 bytes, optional; set for Db.tx(idempotency:) frames),
             4: args_cbor (bstr, self-contained GFCBOR1 args for epoch_id's CompensateRegistry) }, ... ]
  5 => locals_cbor:      map { wire_key (u64 Tier 2 or Tier 3) => canonical_value }
         // Every persistent design handle D<S> live across the yield is encoded as StaleViewWire:
         // { 1: entity_id (bstr/tstr), 2: state_tag (u16), 3: version (i64), 4: snap_proj (map) }
         // Zero Secret<T> values may ever appear (statically banned by E-IFC-SECRET-PERSIST).
```

#### Region 3 & Region 4: Authentication Tag & Storage Trailer

| Offset | Size (B) | Field Name | Wire Type | Exact Formula |
| :--- | :--- | :--- | :--- | :--- |
| `0xA0 + L` | `32` | `mac_blake3_keyed_32B` | `[u8; 32]` | `BLAKE3_KEYED(k_frame, "GIFT:CPS:TENANT:V1\0" || Region1[0..160] || Region2[160..160+L])` |
| `0xC0 + L` | `4` | `frame_crc32c` | `u32` LE | Castagnoli `CRC32C` over `Bytes[0 .. 192 + L]` |

---

### 1.3 Hierarchical Key Derivation (HKDF / BLAKE3-KDF) & Keyed-MAC Verification

To bind every frame cryptographically to its **key generation, epoch, and tenant** without ever reusing the raw KMS root key directly on wire frames, `gift-runtime` derives a per-`(key_id, epoch_id, tenant_id_hash)` 32-byte MAC subkey $k_{\text{frame}}$ using **BLAKE3 Key Derivation Mode** (or HKDF-SHA256 when FIPS-140-3 mode is enabled in `gift.toml [security.fips]`; both produce a 32-byte key fed into `BLAKE3_KEYED` with domain separation):

#### Key Derivation Schedule

1. **Cluster Root Key Retrieval (Sealed `SecretSink` / KMS):**
   - $K_{\text{root}}[\text{key\_id}] \in \{0,1\}^{256}$ is loaded from KMS/HSM into a `zeroize`-protected `Secret<[u8; 32]>` slot. At most two generations (`key_id_curr`, `key_id_prev`) are active concurrently during rotation.
2. **Tenant- & Epoch-Scoped Subkey Derivation:**
   - **Standard Mode (BLAKE3-KDF, default):**
     $$k_{\text{epoch}} = \text{BLAKE3\_KEYED}\!\big(K_{\text{root}}[\text{key\_id}],\; \texttt{"GIFT:CPS:KDF:EPOCH:V1\textbackslash 0"} \,\|\, \text{le16}(\text{key\_id}) \,\|\, \text{le64}(\text{epoch\_id})\big)$$
     $$k_{\text{frame}} = \text{BLAKE3\_KEYED}\!\big(k_{\text{epoch}},\; \texttt{"GIFT:CPS:KDF:TENANT:V1\textbackslash 0"} \,\|\, \text{tenant\_id\_hash}[32]\big)$$
   - **FIPS-140-3 Mode (`HKDF-Expand` over `HMAC-SHA256`):**
     $$k_{\text{frame}} = \text{HKDF-Expand}_{\text{SHA256}}\!\big(\text{PRK} = K_{\text{root}}[\text{key\_id}],\; \text{info} = \texttt{"GIFT:CPS:KDF:V1\textbackslash 0"} \,\|\, \text{le16}(\text{key\_id}) \,\|\, \text{le64}(\text{epoch\_id}) \,\|\, \text{tenant\_id\_hash}[32],\; L = 32\big)$$
3. **Full-Frame Keyed MAC Computation:**
   $$\text{mac\_blake3\_keyed\_32B} = \text{BLAKE3\_KEYED}\!\big(k_{\text{frame}},\; \texttt{"GIFT:CPS:TENANT:V1\textbackslash 0"} \,\|\, \text{Bytes}[0..160] \,\|\, \text{Bytes}[160..160+L]\big)$$

#### Threat-Model Proof Table (4 Attack Classes Defeated)

| Attack Vector | Concrete Exploit Attempt | Exact Defense in `GSP2` | Failure Outcome |
| :--- | :--- | :--- | :--- |
| **1. Cross-Tenant Replay / Routing Confusion** | Buggy scheduler or compromised DB admin copies Tenant A's `gsp2_frame` into Tenant B's row or dispatches it on a worker scoped to Tenant B. | Worker computes `expected_tid_hash = BLAKE3("GIFT:TENANT:HASH:V1\0" || worker_tenant_id)`, verifies `ct_eq(header.tenant_id, worker_tenant_id)` AND `ct_eq(header.tenant_id_hash, expected_tid_hash)`, and derives $k_{\text{frame}}$ from `expected_tid_hash`. MAC fails cryptographically even if raw bytes are copied verbatim. | Immediate **`Halt(TenantIsolationViolation)`** + `GFAUDIT1` critical security alert **before** CBOR decode. |
| **2. Frame Tampering / CBOR Injection** | Attacker flips a `StaleView.version`, alters `locals_cbor` amount, modifies `pinned_flags`, or truncates `cbor_payload_len`. | `mac_blake3_keyed_32B` authenticates **every single byte** of Region 1 (including `cbor_payload_len`, `pinned_flags`, `state_machine_pc`, `role_tag`) AND Region 2 (`GFCBOR1`). Verified via `subtle::ConstantTimeEq` **prior** to parsing CBOR. | Immediate **`Halt(CpsMacVerificationFailed)`** + `GFAUDIT1` alert. Zero untrusted bytes reach CBOR decoder. |
| **3. Epoch Confusion / Cross-Epoch Splicing** | Attacker splices an epoch-`N` `locals_cbor` payload onto an epoch-`N+1` header (or swaps `state_machine_pc`) to bypass `SchemaLens`/`CpsMigration` invariants. | Both `epoch_id` (used in $k_{\text{frame}}$ derivation AND MAC transcript) and `frame_schema_hash` (in MAC transcript) are cryptographically bound to Region 2. Any mismatch fails MAC; same-epoch fast path additionally requires `header.frame_schema_hash == local_schema_hash`. | Immediate **`Halt(CpsMacVerificationFailed)`** or **`Halt(CpsEpochMismatch)`**. |
| **4. Stale-Worker / Split-Brain Replay** | Zombie worker from an expired lease tries to overwrite or replay an older `GSP2` snapshot with a stale `fence_token`. | `fence_token` is authenticated inside Region 1 AND enforced in Postgres via `WHERE tenant_id = $1 AND workflow_id = $2 AND fence_token = $expected_fence`. | Postgres `UPDATE` affects `0` rows -> **`Cancel(wf_id, .LeaseLost)`**; zombie aborts cleanly with zero side effects. |

---

### 1.4 Non-Bypassable 5-Step Resume Decode Gate

When `gift-runtime` claims a parked `GSP2` frame from `gift_cps_checkpoints`, it executes the following exact sequence before any user code or CBOR decoder runs:

1. **Length & Storage Integrity (`CRC32C`):** Assert `blob.len() >= 196`, `blob[0..4] == b"GSP2"`, `blob[4] == 0x02`, `reserved_pad == 0`, `header_reserved == 0`, `flags & 0xF8 == 0`, `196 + cbor_payload_len == blob.len()`, `cbor_payload_len <= max_cps_frame_bytes`, and `crc32c(blob[0..192+L]) == frame_crc32c`. On CRC failure -> `Halt(CpsStorageCorruption)` (`E-INT-CRC-MISMATCH`).
2. **Tenant Binding & Constant-Time MAC Gate:** Recompute `expected_tid_hash` from the row's `tenant_id` (authenticated by RLS) and worker claim context; assert `ct_eq(header.tenant_id, claimed_tenant_id)` and `ct_eq(header.tenant_id_hash, expected_tid_hash)`. Derive $k_{\text{frame}}$ using `header.key_id` (failing with `Halt(CpsUnknownKeyId)` if retired), recompute `expected_mac`, and assert `ct_eq(expected_mac, mac_blake3_keyed_32B)`. On mismatch -> emit `GFAUDIT1` security alert and return **`Halt(TenantIsolationViolation)`**.
3. **Epoch & `frame_schema_hash` Dispatch Classification:** Compare `(header.epoch_id, header.frame_schema_hash)` against the binary's compiled workflow registry:
   - Exact match -> **Fast Path** (jump via `state_machine_pc`, sanity-checking `pc_to_name[pc] == cbor.state_name`).
   - `header.epoch_id == current_epoch - 1` -> **Rolling Migration Path** (Tier I auto-upcast, Tier II `CpsMigration.upcast`, or Tier III retained `v_prev` / `cutover` per §3.4).
   - `header.epoch_id > current_epoch` -> **Refuse Claim** (should never occur because claim SQL filters `epoch_id = ANY($supported_epochs)`; if encountered, release lease cleanly without touching frame).
4. **Live Capability & Revocation Re-Verification (`TEN-CPS-3`):** Invoke `DurableLease<Role, Tenant>.reverify(header.tenant_id, header.principal_id, header.role_tag)` against live AuthZ/revocation state (e.g., SpiceDB `ZedToken` / OIDC revocation cache).
   - **If revoked or downgraded below `Role`:** Do **not** resume forward user code. Transition immediately to **`Cancel(wf_id, .LeaseRevoked)`**, decode only `compensate_stack` (CBOR key `4`), and unwind in LIFO order under **`SystemCompensateCap<t_0>`** (forbids forward steps and `impersonate`).
5. **Fresh Rank-2 Brand Injection & CBOR Decode:** Open a fresh existential tenant scope $\exists 't_{\text{resumed}}$ bound to `t_0`, decode `locals_cbor` (CBOR key `5`) under strict `GFCBOR1` CDE validation, re-brand all restored `StaleView<D<S>>` handles to `'t_resumed`, and enter the generated `loop { match __state }` trampoline.

---

## 2. Exact Postgres DDL & Deadlock-Free Canonical Lock Ordering

All tables below target **PostgreSQL 15+**, enforce **defense-in-depth multi-tenant isolation** (`ENABLE ROW LEVEL SECURITY` + `FORCE ROW LEVEL SECURITY` + explicit `WHERE tenant_id = $1`), and use **explicit column lists** (never `SELECT *`).

### 2.1 Complete PostgreSQL Schemas

#### A. Persistent `design` Entity Table (`gift_entity_<design>`)

Every `export design <Name>(id: <IdType>) in Db` compiles to a canonical table `gift_entity_<snake_name>` (shown here for `design Order(id: OrderId) in Db` with `spec unique` and `[storage.Order.indexes]`):

```sql
CREATE TABLE gift_entity_order (
  tenant_id          UUID        NOT NULL,
  id                 TEXT        NOT NULL, -- or BYTEA for fixed-width binary Id types
  state_tag          SMALLINT    NOT NULL CHECK (state_tag > 0), -- 0 reserved invalid; 1..=32767
  version            BIGINT      NOT NULL DEFAULT 0 CHECK (version >= 0),
  data_epoch         BIGINT      NOT NULL CHECK (data_epoch >= 1),
  writer_epoch       BIGINT      NOT NULL CHECK (writer_epoch >= 1),
  state_cbor         BYTEA       NOT NULL, -- RFC 8949 §4.2 GFCBOR1 map (+ UnknownFieldsTail on N-1)
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  -- Auto-materialized columns from `spec unique` (u_*) and `[storage.Order.indexes]` (idx_*):
  u_external_ref     TEXT,
  idx_customer_id    TEXT,

  PRIMARY KEY (tenant_id, id)
);

-- Standard typestate lifecycle index (accelerates Order.load<S> and RelPlan filters):
CREATE INDEX idx_gift_entity_order_state
  ON gift_entity_order (tenant_id, state_tag, updated_at DESC);

-- Auto-materialized unique & secondary indexes:
CREATE UNIQUE INDEX uq_gift_entity_order_external_ref
  ON gift_entity_order (tenant_id, u_external_ref)
  WHERE u_external_ref IS NOT NULL;

CREATE INDEX idx_gift_entity_order_customer
  ON gift_entity_order (tenant_id, idx_customer_id, updated_at DESC);

-- Mandatory Row-Level Security (zero superuser bypass for application role):
ALTER TABLE gift_entity_order ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_entity_order FORCE ROW LEVEL SECURITY;

CREATE POLICY gift_entity_order_tenant_isolation ON gift_entity_order
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

#### B. `gift_cps_checkpoints` & `gift_cps_quarantine`

```sql
CREATE TABLE gift_cps_checkpoints (
  tenant_id          UUID        NOT NULL,
  workflow_id        UUID        NOT NULL, -- UUIDv7 matching GSP2 header.workflow_id[16]
  workflow_name      TEXT        NOT NULL,
  epoch_id           BIGINT      NOT NULL CHECK (epoch_id >= 1),
  fence_token        BIGINT      NOT NULL DEFAULT 1 CHECK (fence_token >= 1),
  frame_schema_hash  BYTEA       NOT NULL CHECK (octet_length(frame_schema_hash) = 32),
  state_name         TEXT        NOT NULL,
  state_machine_pc   INTEGER     NOT NULL CHECK (state_machine_pc >= 0),
  status             TEXT        NOT NULL
                     CHECK (status IN ('Parked', 'Running', 'Completed', 'Cancelled', 'Quarantined', 'Halted')),
  next_wake_at       TIMESTAMPTZ,          -- NULL when awaiting external signal/event; set for sleep/timeout
  lease_owner        TEXT,
  lease_expires_at   TIMESTAMPTZ,
  gsp2_frame         BYTEA       NOT NULL, -- Complete authenticated GSP2 wire frame (§1)
  created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  PRIMARY KEY (tenant_id, workflow_id)
);

-- Ready-queue polling index (supports epoch-filtered SKIP LOCKED claims during rolling upgrades):
CREATE INDEX idx_gift_cps_ready_poll
  ON gift_cps_checkpoints (epoch_id, next_wake_at, tenant_id, workflow_id)
  WHERE status = 'Parked' AND next_wake_at IS NOT NULL;

-- Expired-lease recovery index:
CREATE INDEX idx_gift_cps_expired_leases
  ON gift_cps_checkpoints (lease_expires_at)
  WHERE status = 'Running';

-- Contract-gate & drain-monitoring partial index:
CREATE INDEX idx_gift_cps_active_by_epoch
  ON gift_cps_checkpoints (epoch_id, status)
  WHERE status IN ('Parked', 'Running');

ALTER TABLE gift_cps_checkpoints ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_cps_checkpoints FORCE ROW LEVEL SECURITY;

CREATE POLICY gift_cps_checkpoints_tenant_isolation ON gift_cps_checkpoints
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);

-- Operator-visible Quarantine DLQ for Tier III CpsMigration.cutover -> .Quarantine(reason):
CREATE TABLE gift_cps_quarantine (
  tenant_id          UUID        NOT NULL,
  workflow_id        UUID        NOT NULL,
  source_epoch_id    BIGINT      NOT NULL,
  target_epoch_id    BIGINT      NOT NULL,
  reason             TEXT        NOT NULL,
  gsp2_frame         BYTEA       NOT NULL,
  quarantined_at     TIMESTAMPTZ NOT NULL DEFAULT now(),
  PRIMARY KEY (tenant_id, workflow_id)
);

ALTER TABLE gift_cps_quarantine ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_cps_quarantine FORCE ROW LEVEL SECURITY;

CREATE POLICY gift_cps_quarantine_tenant_isolation ON gift_cps_quarantine
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

#### C. `gift_outbox` (3-Tier Fenced E2 Outbox)

```sql
CREATE TABLE gift_outbox (
  tenant_id          UUID        NOT NULL,
  outbox_id          BIGSERIAL   NOT NULL,
  workflow_id        UUID,                 -- NULL for non-workflow synchronous Db.tx outbox emits
  epoch_id           BIGINT      NOT NULL CHECK (epoch_id >= 1),
  step_seq           BIGINT      NOT NULL CHECK (step_seq >= 0),
  idempotency_key    TEXT        NOT NULL, -- e.g. "<workflow_id>:<epoch_id>:<step_seq>"
  e2_class           TEXT        NOT NULL
                     CHECK (e2_class IN ('IdempotentE2', 'ReconcilableE2', 'OpaqueNonIdempotentE2')),
  effect_target      TEXT        NOT NULL, -- e.g. "Shipping.reserve_label"
  status             TEXT        NOT NULL DEFAULT 'PENDING'
                     CHECK (status IN ('PENDING', 'DISPATCHING', 'ACKED', 'AMBIGUOUS_HALT', 'DLQ')),
  fence_token        BIGINT      NOT NULL DEFAULT 0, -- Monotonic pre-send DISPATCHING fence
  payload_cbor       BYTEA       NOT NULL, -- GFCBOR1 encoded E2 request payload
  attempt_count      INTEGER     NOT NULL DEFAULT 0 CHECK (attempt_count >= 0),
  next_attempt_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
  last_error         TEXT,
  created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),

  PRIMARY KEY (tenant_id, outbox_id),
  UNIQUE (tenant_id, idempotency_key)
);

-- Dispatch worker SKIP LOCKED queue index:
CREATE INDEX idx_gift_outbox_pending
  ON gift_outbox (next_attempt_at, tenant_id, outbox_id)
  WHERE status = 'PENDING';

-- Crash-recovery DISPATCHING fence scan index:
CREATE INDEX idx_gift_outbox_dispatching
  ON gift_outbox (updated_at, tenant_id, outbox_id)
  WHERE status = 'DISPATCHING';

ALTER TABLE gift_outbox ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_outbox FORCE ROW LEVEL SECURITY;

CREATE POLICY gift_outbox_tenant_isolation ON gift_outbox
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

#### D. `gift_idempotency` (5-State Outcome-Aligned Ledger)

```sql
CREATE TABLE gift_idempotency (
  tenant_id          UUID        NOT NULL,
  idempotency_key    TEXT        NOT NULL,
  req_blake3         BYTEA       NOT NULL CHECK (octet_length(req_blake3) = 32),
  status             TEXT        NOT NULL
                     CHECK (status IN ('Pending', 'CommittedOk', 'CommittedFail', 'Compensated', 'Halted')),
  resp_cbor          BYTEA,                -- Populated iff status = 'CommittedOk'
  err_cbor           BYTEA,                -- Populated iff status = 'CommittedFail' (cache_err: true)
  comp_key           TEXT,                 -- Populated iff status = 'Compensated' (k_comp reference)
  workflow_id        UUID,
  created_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  updated_at         TIMESTAMPTZ NOT NULL DEFAULT now(),
  expires_at         TIMESTAMPTZ NOT NULL, -- Default now() + [limits.idempotency].default_ttl_secs

  PRIMARY KEY (tenant_id, idempotency_key),
  CONSTRAINT chk_idemp_payload_consistency CHECK (
    (status = 'Pending'       AND resp_cbor IS NULL     AND err_cbor IS NULL) OR
    (status = 'CommittedOk'   AND resp_cbor IS NOT NULL AND err_cbor IS NULL) OR
    (status = 'CommittedFail' AND resp_cbor IS NULL     AND err_cbor IS NOT NULL) OR
    (status = 'Compensated'   AND comp_key  IS NOT NULL) OR
    (status = 'Halted')
  )
);

-- Batched TTL expiry sweeper index (never deletes 'Halted' rows awaiting operator reconciliation):
CREATE INDEX idx_gift_idempotency_expires
  ON gift_idempotency (expires_at)
  WHERE status <> 'Halted';

ALTER TABLE gift_idempotency ENABLE ROW LEVEL SECURITY;
ALTER TABLE gift_idempotency FORCE ROW LEVEL SECURITY;

CREATE POLICY gift_idempotency_tenant_isolation ON gift_idempotency
  USING (tenant_id = current_setting('gift.tenant_id', true)::uuid)
  WITH CHECK (tenant_id = current_setting('gift.tenant_id', true)::uuid);
```

**5-State Lifecycle Transition Rules (`IDEMP-1..3`):**

| Current `status` | Event / Trigger | Next `status` | Caller / Retry Behavior |
| :--- | :--- | :--- | :--- |
| *(absent)* | `with Db.tx(idempotency: k)` inserts claim row inside TX | `Pending` (uncommitted inside TX; held by row lock) | Concurrent duplicate request with same `k` blocks on PK lock until TX commits or rolls back. |
| `Pending` | TX body returns `Ok(v)` and `COMMIT`s | `CommittedOk` (`resp_cbor = GFCBOR1(v)`) | Subsequent retry with matching `req_blake3` returns cached `Ok(v)` without re-executing mutations. Mismatched `req_blake3` -> `Fail(DbErr.IdempotencyPayloadMismatch)` (`HTTP 409`). |
| `Pending` | TX body returns `Fail(e)` (default `cache_err: false`) or `Cancel` | *(row rolled back / absent)* | Full SQL `ROLLBACK`; outer `Retry` (Law R2) may safely retry transient failures. |
| `Pending` | TX body returns `Fail(e)` with `cache_err: true` (nominal wire-safe `E` per `IDEMP-1.b`) | `CommittedFail` (`err_cbor = GFCBOR1(e)`) via autonomous reject TX after rollback | Subsequent retry with matching `req_blake3` deterministically replays `Fail(e)`. |
| `CommittedOk` | Outer Saga `compensate { ... }` unwinds after downstream `Fail`/`Cancel` | `Compensated` (`comp_key = k_comp`) atomically inside compensation TX (§2.4) | Subsequent retry with original `k` returns **`Fail(DbErr.IdempotencyCompensated(k))`** (`HTTP 409/410`), permanently closing the Free-Money Exploit. |
| `CommittedOk` / `Pending` | Unrecoverable downstream `Halt(h)` (e.g., `OpaqueNonIdempotentE2` `AMBIGUOUS_HALT`) | `Halted` (Law R8 freezes remaining `compensate` stack) | Retry returns `Halt(IdempotencyHalted(k))`; exempt from TTL deletion until `gift ops resolve-halt`. |

#### E. Migration Control & Backfill Cursor Tables

```sql
CREATE TABLE gift_schema_control (
  service_name        TEXT        PRIMARY KEY,
  min_live_pod_epoch  BIGINT      NOT NULL CHECK (min_live_pod_epoch >= 1),
  active_write_epoch  BIGINT      NOT NULL CHECK (active_write_epoch >= 1),
  min_stored_epoch    BIGINT      NOT NULL CHECK (min_stored_epoch >= 1),
  migration_phase     TEXT        NOT NULL
                      CHECK (migration_phase IN ('STEADY', 'EXPAND', 'BACKFILL', 'CONTRACT')),
  updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE gift_pod_heartbeats (
  pod_id              TEXT        PRIMARY KEY,
  service_name        TEXT        NOT NULL,
  pod_epoch           BIGINT      NOT NULL CHECK (pod_epoch >= 1),
  supported_epochs    BIGINT[]    NOT NULL,
  last_heartbeat_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE TABLE gift_backfill_jobs (
  job_id              TEXT        PRIMARY KEY,
  table_name          TEXT        NOT NULL,
  target_epoch        BIGINT      NOT NULL CHECK (target_epoch >= 1),
  last_tenant_id      UUID,                 -- Keyset cursor part 1 (NULL before first batch)
  last_entity_id      TEXT,                 -- Keyset cursor part 2 (NULL before first batch)
  rows_migrated       BIGINT      NOT NULL DEFAULT 0,
  status              TEXT        NOT NULL
                      CHECK (status IN ('RUNNING', 'PAUSED_THROTTLED', 'COMPLETED', 'FAILED')),
  updated_at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
```

---

### 2.2 Deadlock-Free Canonical `FOR UPDATE` Lock Ordering

Cyclic deadlocks in PostgreSQL (`SQLSTATE 40P01`) arise when Transaction $T_1$ locks row $A$ then requests row $B$, while $T_2$ locks row $B$ then requests row $A$ — both within a single table (`Account.transfer(a, b)` vs `Account.transfer(b, a)`) and across heterogeneous tables (`Order` + `Inventory` vs `Inventory` + `Order`).

#### Canonical Global Lock Key Total Order

Gift v1.0 assigns every persistent `design` entity instance a globally total, deterministic **Canonical Lock Key**:

$$\text{LockKey}(e) \;=\; \big(\,\text{tenant\_id} : \text{UUID},\;\; \text{entity\_type\_hash} : \text{u64},\;\; \text{entity\_id} : \text{Bytes}\,\big)$$

where:
$$\text{entity\_type\_hash}(D) \;=\; \text{u64\_le}\!\Big(\text{BLAKE3}\!\big(\texttt{"GIFT:ENTITY:TYPE:V1\textbackslash 0"} \,\|\, \text{utf8}(\text{canonical\_design\_path}(D))\big)[0..8]\Big)$$

- Ordering is **lexicographic unsigned byte order** on `(tenant_id_bytes[16], entity_type_hash_u64_be, entity_id_utf8_or_raw_bytes)`.
- `P1.5` (`gift-check`) verifies pairwise uniqueness of `entity_type_hash` across all `design ... in Db` types in the workspace (`E-WIRE-ENTITY-HASH-COLLISION`, probability $< 10^{-15}$).

#### Theorem (Static / Deterministic Cyclic Deadlock Freedom)

*Let $\mathcal{T}$ be any set of concurrent `Db.tx` transactions executing on PostgreSQL where every transaction acquires all row-level write locks strictly in ascending $\text{LockKey}$ order before mutating any row. Then the PostgreSQL wait-for graph $G_{\text{wait}} = (\mathcal{T}, E)$ is strictly acyclic (a DAG), and cyclic lock deadlocks (`40P01`) among Gift `Db.tx` transactions are mathematically impossible.*

**Proof Sketch:** Suppose for contradiction a cycle $T_1 \to T_2 \to \dots \to T_k \to T_1$ exists in $G_{\text{wait}}$. An edge $T_i \to T_{i+1}$ means $T_i$ is waiting on some lock $L_i$ currently held by $T_{i+1}$. Because $T_{i+1}$ is itself waiting on $L_{i+1}$ while holding $L_i$, and every transaction acquires locks in strictly ascending $\text{LockKey}$ order, we have $\text{LockKey}(L_i) < \text{LockKey}(L_{i+1})$ for all $i \pmod k$. By transitivity, $\text{LockKey}(L_1) < \text{LockKey}(L_1)$, a contradiction. $\blacksquare$

#### Exact Multi-Entity `Db.tx` Execution Protocol (`SqlxAdapter`)

1. **Transaction Preamble & RLS Binding:**
   ```sql
   BEGIN ISOLATION LEVEL READ COMMITTED;
   SELECT set_config('gift.tenant_id', $tenant_id::text, true);
   SELECT set_config('lock_timeout', ($lock_timeout_ms || 'ms'), true);
   SELECT set_config('statement_timeout', ($stmt_timeout_ms || 'ms'), true);
   ```
2. **Idempotency Claim (when `idempotency: key` is present):**
   ```sql
   INSERT INTO gift_idempotency (tenant_id, idempotency_key, req_blake3, status, workflow_id, expires_at)
   VALUES ($1, $2, $3, 'Pending', $4, now() + make_interval(secs => $5))
   ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
   RETURNING idempotency_key;
   ```
   - If `0` rows returned: issue `SELECT req_blake3, status, resp_cbor, err_cbor FROM gift_idempotency WHERE tenant_id = $1 AND idempotency_key = $2 FOR SHARE;` (blocks cleanly if an in-flight TX holds `Pending`, then dispatches per the 5-state table in §2.1.D).
3. **Canonical Pre-Lock Acquisition (Auto-Slices & Hoisted Multi-Design TXs):**
   - `P1.5` synthesizes pure `touched_keys()`, deduplicates and sorts by `(tenant_id, entity_type_hash, entity_id)` ascending, and groups contiguous runs by `entity_type_hash`.
   - For each design table $D_j$ **strictly in ascending `entity_type_hash` order**, `SqlxAdapter` executes one batched lock query:
     ```sql
     SELECT id, state_tag, version, data_epoch, writer_epoch, state_cbor
       FROM gift_entity_<design_j>
      WHERE tenant_id = $1
        AND id = ANY($2::text[])
      ORDER BY id COLLATE "C" ASC
        FOR UPDATE;
     ```
     *(Note: `COLLATE "C"` is mandatory so PostgreSQL's sort order matches byte-lexicographic `Ord` in Rust/Gift regardless of database locale!)*
   - Verify `returned_rows.len() == expected_unique_keys.len()` (else `ROLLBACK` + `Fail(DbErr.EntityNotFound)`).
4. **Zone A Pure Transition & Batched Dirty-Mask Write-Back:**
   - Decode rows into pooled `WorkingSet<Id, State, W>` (capturing `UnknownFieldsTail` in Zone B outside `core_m0`).
   - Invoke pure `core_m0::step_slice` (or `core_m0::step`), yielding `StepDecision::Commit { dirty_mask, outbox_events }`.
   - For each design table $D_j$ with non-zero dirty bits, emit one batched `UNNEST` `UPDATE` with optimistic version guard:
     ```sql
     UPDATE gift_entity_<design_j> AS t
        SET state_tag    = u.state_tag,
            version      = t.version + 1,
            data_epoch   = u.data_epoch,
            writer_epoch = $writer_epoch,
            state_cbor   = u.state_cbor,
            updated_at   = now()
       FROM UNNEST(
              $1::text[],
              $2::smallint[],
              $3::bigint[],
              $4::bigint[],
              $5::bytea[]
            ) AS u(id, state_tag, expected_version, data_epoch, state_cbor)
      WHERE t.tenant_id = $tenant_id
        AND t.id        = u.id
        AND t.version   = u.expected_version;
     ```
     Assert `rows_affected == dirty_mask.count_ones()` (any mismatch -> `ROLLBACK` + `Halt(DbInvariantViolation)`).
5. **Outbox Enqueue + Idempotency Finalize + `COMMIT`:**
   - Batch-insert `outbox_events` into `gift_outbox` (`status = 'PENDING'`).
   - Update `gift_idempotency SET status = 'CommittedOk', resp_cbor = $resp, updated_at = now() WHERE tenant_id = $1 AND idempotency_key = $2 AND status = 'Pending'`.
   - `COMMIT;`.

#### Dynamic Multi-Step `Db.tx` Guard (When Keys Depend on Prior Reads)

If a `Db.tx` loads a key $K_2$ dynamically from the payload of an already-locked entity $K_1$ (cannot be hoisted statically by `P1.5`):
- `TxLockOrderGuard` tracks `max_acquired_lock_key` inside the active `DbTxFrame`.
- If $\text{LockKey}(K_2) > \text{max\_acquired\_lock\_key}$: proceed immediately (strictly ascending; deadlock-free).
- If $\text{LockKey}(K_2) < \text{max\_acquired\_lock\_key}$: **do not** block on `FOR UPDATE`. First attempt `FOR UPDATE NOWAIT`; if immediately acquired, succeed. If `SQLSTATE 55P03` (`lock_not_available`), immediately `ROLLBACK` and return retryable `DbErr.LockOrderContention { needed_keys: [K1, K2] }` so the outer `Retry` handler re-enters `Db.tx` with both keys pre-sorted in canonical order!

---

### 2.3 Exact SQL for `Order.reenter<S>(stale, mode)`

After a durable workflow suspends into `GSP2`, any live `Order<Paid>` handle automatically decays to `StaleView<Order<Paid>>` (`TS-CPS-1`, `E-STATE-STALE-ACROSS-YIELD`). To mutate the order after resuming, the workflow must enter a `!CPS` `with Db.tx(...)` block and linearly consume `stale`:

```gift
// Gift v1.0 surface call (M37 locked signature, Doc 52):
with Db.tx(idempotency: cmd.key) {
  let order: Order<Paid> = Order.reenter<Paid>(stale, mode: .StrictVersion)?
  order.ship(tracking_id)?
}
```

#### Exact Lowered SQL & Verification Protocol (`P7` -> `SqlxAdapter`)

1. **Pre-Lock Registration:** `Order.reenter<S>` participates in the `Db.tx` canonical lock order `(tenant_id, entity_type_hash(Order), stale.entity_id)`.
2. **Exact Parameterized SQL Query:**
   ```sql
   SELECT id, state_tag, version, data_epoch, writer_epoch, state_cbor
     FROM gift_entity_order
    WHERE tenant_id = $1
      AND id        = $2
      FOR UPDATE;
   ```
3. **Runtime State & Optimistic Version Verification:**
   - **Row Missing:** Return `Fail(DbErr.EntityNotFound { entity: "Order", id: stale.entity_id })` (and `ROLLBACK`).
   - **State Tag Mismatch (`row.state_tag != Paid::TAG`):** Return:
     ```text
     Fail(StaleState {
       entity:         "Order",
       id:             stale.entity_id,
       expected_state: Paid::TAG,
       actual_state:   row.state_tag,
       expected_ver:   stale.version,
       actual_ver:     row.version,
     })
     ```
   - **Version Mismatch under `ReenterMode.StrictVersion` (`row.version != stale.version`):** Return `Fail(StaleState { ... })` as above.
   - **Version Mismatch under `ReenterMode.StateOnly` (`row.state_tag == Paid::TAG`, `row.version != stale.version`):** Permitted! Decode fresh `row.state_cbor` (applying `SchemaLens.upcast` if `writer_epoch < current_epoch`) and bind `row.version` as the new optimistic baseline for the trailing `UPDATE`.
4. **Linearity Enforcement (`E-STATE-STALE-CONSUMED`):** `P2.5`/`P4` moves `stale` by value (`Own -> Consumed`) into `reenter`. Any subsequent reference to `stale` along the same control-flow path is a hard compile error.

---

### 2.4 Exact SQL for Atomic `CommittedOk -> Compensated` Tombstone (Closing the Free-Money Exploit)

When a `let x = with Db.tx(idempotency: k) { ... } compensate { ... }` unwinds after a downstream `Fail` or `Cancel` (`IDEMP-2`), the runtime executes the following **single ACID PostgreSQL transaction** so that the compensating domain mutation and the invalidation of the original idempotency key `k` commit atomically or not at all:

```sql
-- ============================================================================
-- Atomic Saga Compensation + Idempotency Tombstone Transaction
-- Inputs: $tenant_id (UUID), $orig_key (TEXT), $k_comp (TEXT),
--         $comp_req_blake3 (BYTEA 32B), $wf_id (UUID), $ttl_secs (BIGINT)
-- Derivation: k_comp = hex(BLAKE3("GIFT:IDEMP:COMP:V1\0" || orig_key))
-- ============================================================================
BEGIN ISOLATION LEVEL READ COMMITTED;
SELECT set_config('gift.tenant_id', $tenant_id::text, true);
SELECT set_config('lock_timeout', ($lock_timeout_ms || 'ms'), true);

-- Step 1: Idempotency claim for the compensation itself (prevents double-refund on retry)
INSERT INTO gift_idempotency (
  tenant_id, idempotency_key, req_blake3, status, workflow_id, expires_at
)
VALUES (
  $tenant_id, $k_comp, $comp_req_blake3, 'Pending', $wf_id,
  now() + make_interval(secs => $ttl_secs)
)
ON CONFLICT (tenant_id, idempotency_key) DO NOTHING
RETURNING idempotency_key;
-- (If 0 rows: read k_comp status; if already 'CommittedOk', ROLLBACK and return cached Ok(()).)

-- Step 2: Atomically tombstone the ORIGINAL idempotency key (CommittedOk -> Compensated)
-- Locked strictly BEFORE domain entity rows so all compensation TXs share canonical order.
UPDATE gift_idempotency
   SET status     = 'Compensated',
       comp_key   = $k_comp,
       updated_at = now()
 WHERE tenant_id       = $tenant_id
   AND idempotency_key = $orig_key
   AND status          = 'CommittedOk'
RETURNING idempotency_key, status;

-- Branching on Step 2 RETURNING result:
--   - 1 row returned ('Compensated'): proceed to Step 3.
--   - 0 rows returned: inspect current status of $orig_key:
--       * status = 'Compensated' -> already compensated by prior attempt; ROLLBACK & return Ok(()).
--       * status = 'Halted'      -> ROLLBACK & return Halt(IdempotencyHalted($orig_key)).
--       * absent / 'CommittedFail' -> original TX never committed; nothing to undo; ROLLBACK & return Ok(()).

-- Step 3: Execute compensating domain mutation under canonical (tenant_id, entity_type_hash, id) lock order
-- (e.g., Account.credit(cmd.account_id, cmd.amount) via FOR UPDATE + dirty-mask UNNEST UPDATE + gift_outbox)
-- ... [canonical entity lock + UPDATE + outbox INSERT] ...

-- Step 4: Finalize compensation idempotency record & COMMIT atomically
UPDATE gift_idempotency
   SET status     = 'CommittedOk',
       resp_cbor  = $comp_resp_cbor,
       updated_at = now()
 WHERE tenant_id       = $tenant_id
   AND idempotency_key = $k_comp
   AND status          = 'Pending';

COMMIT;
```

#### Retry Read-Gate SQL (Defeating Client Replay of `$orig_key`)

When a client subsequently retries the original request with `$orig_key`:

```sql
SELECT req_blake3, status, resp_cbor, err_cbor, comp_key
  FROM gift_idempotency
 WHERE tenant_id       = $tenant_id
   AND idempotency_key = $orig_key
   FOR SHARE;
```

- Because `status = 'Compensated'`, the runtime immediately aborts `Db.tx` and returns **`Fail(DbErr.IdempotencyCompensated { key: $orig_key, comp_key })`** (`HTTP 409 Conflict` / `410 Gone`). The caller is forced to issue a fresh idempotency key for a new checkout attempt; the Free-Money Exploit is impossible.

---

## 3. Zero-Downtime Rolling-Upgrade Interleaving (`EXPAND -> BACKFILL -> CONTRACT`)

During a rolling deployment from **v1 (epoch `N`)** to **v2 (epoch `N+1`)**, v1 and v2 pods run concurrently against the **same PostgreSQL cluster** and **same `gift_cps_checkpoints` / `gift_outbox` tables**.

### 3.1 Cluster Window Invariant & Pod Startup Guard

$$\text{LiveEpochs}(\text{Cluster}) \subseteq \{N, N+1\}$$

On startup (before passing Kubernetes/systemd readiness), every pod at epoch $E$ executes:
1. Upsert its row in `gift_pod_heartbeats (pod_id, service_name, pod_epoch = E, supported_epochs = [E-1, E], last_heartbeat_at = now())`.
2. Query `SELECT min_live_pod_epoch, active_write_epoch, min_stored_epoch, migration_phase FROM gift_schema_control WHERE service_name = $1`.
3. **Adjacent-Epoch Check:** If $E > \text{min\_live\_pod\_epoch} + 1$, immediately fail startup with **`E-RT-EPOCH-SKIP-FORBIDDEN`** (preventing $\{N, N+2\}$ clusters).
4. **Refresh `min_live_pod_epoch`:** A lightweight leader/heartbeat tick computes `MIN(pod_epoch)` over all pods with `last_heartbeat_at > now() - [limits.migration].pod_heartbeat_ttl_secs`.

---

### 3.2 Concurrent v1 / v2 Interleaving Protocol (`EXPAND` Phase)

Before any v2 pod starts, `gift migrate apply --phase expand` runs zero-lock additive DDL under `SET LOCAL lock_timeout = '<lock_timeout_ms>ms'` with exponential retry:
- `ALTER TABLE gift_entity_<D> ADD COLUMN idx_<new> <TYPE> NULL;` (instant metadata-only in PG 11+).
- `CREATE INDEX CONCURRENTLY IF NOT EXISTS ...` (strictly outside `BEGIN/COMMIT`).
- **Backfill Partial Index:** `CREATE INDEX CONCURRENTLY IF NOT EXISTS idx_<D>_backfill_e<N+1> ON gift_entity_<D> (tenant_id, id) WHERE data_epoch < <N+1>;`.
- Sets `gift_schema_control.migration_phase = 'EXPAND'` while keeping `active_write_epoch = N`.

Once v2 pods roll out alongside v1 pods, **all 4 read/write interleavings** are governed by `writer_epoch`, `SchemaLens<V1, V2>` (`std.bytes`), `StateLens`, and Zone B `UnknownFieldsTail`:

| Interleaving Scenario | Row State in Postgres | Exact Runtime Behavior | Lossless Rollback / Safety Guarantee |
| :--- | :--- | :--- | :--- |
| **1. v2 Reads v1-Written Row** | `data_epoch = N`, `writer_epoch = N` | v2 decodes v1 tags from `state_cbor`, invokes pure Zone A **`SchemaLens.upcast(v1)`** (and `StateLens.upcast` if `states` split/merged), and enters `core_m0` with a verified `V2` value. | Zero crashes; SMT-proven `OrderV1.invariants(old) ==> OrderV2.invariants(upcast(old))`. |
| **2. v2 Writes Row During `EXPAND` (`min_live_pod_epoch < N+1`)** | Updated to `data_epoch = N+1`, `writer_epoch = N+1` | v2 checks `guard_while_rolling(v2)` (rejects lossy sub-cent/new-state values until v1 drains; `W-COMPAT-LOSSY-LENS-GUARDED`), then **dual-writes**: emits both v2 CBOR tags AND `SchemaLens.downcast(v2)` legacy v1 tags, writes v1-compatible `state_tag` (with sub-state mirror tag in CBOR if split), and populates both legacy and new `idx_*`/`u_*` SQL columns. | v1 pods read v2-written rows without error; instant canary rollback to v1 is 100% lossless. |
| **3. v1 Reads & Mutates v2-Written Row** | Starts `writer_epoch = N+1`; v1 writes back `writer_epoch = N` | v1's `SqlxAdapter` decodes known v1 tags into Zone A `core_m0` and captures unrecognized v2 tags verbatim in Zone B **`UnknownFieldsTail`** (canonical sorted `GFCBOR1` bytes). On `Commit`, v1 merges updated v1 tags + `UnknownFieldsTail` and sets `writer_epoch = N` (leaving `data_epoch` unchanged). | v1 never silently clobbers additive v2 tags (`#7: priority`). |
| **4. v2 Reads Row After v1 Mutated It (Stale-Mirror Case)** | `data_epoch = N+1`, **`writer_epoch = N`** | Because `writer_epoch == N < N+1`, v2 knows a v1 pod mutated the legacy v1 tags while carrying forward stale v2 mirror tags in `UnknownFieldsTail`. v2 **discards** all v2-only derived tags covered by `SchemaLens` and **re-runs `SchemaLens.upcast`** from the authoritative v1 tags! | Eliminates stale-mirror split-brain permanently. |

#### Concurrent Parked `GSP2` Checkpoints During v1 / v2 Interleaving

1. **Epoch-Filtered Lease Claims:** Every worker's `SKIP LOCKED` claim query includes `AND epoch_id = ANY($supported_epochs::bigint[])`:
   - v1 pods pass `supported_epochs = [N-1, N]` -> **never claim** an epoch `N+1` `GSP2` checkpoint.
   - v2 pods pass `supported_epochs = [N, N+1]` -> claim both `N` and `N+1` checkpoints.
2. **Tiered Resume Dispatch on v2 Pods (`Gsp2ResumeDispatcher`):**
   - **Tier I (Additive Frame Locals):** v2 automatically upcasts `locals_cbor` (`From<Frame_N> for Frame_N1`), updates `epoch_id = N+1`, and resumes natively.
   - **Tier II (Breaking Frame Locals, Same Control Cut):** v2 runs SMT-verified `CpsMigration.upcast(frame_N) -> frame_N1` (`with []`), re-authenticates `GSP2` under `epoch_id = N+1`, and resumes natively.
   - **Tier III (Control-Cut / `compensate` / `must` Change):** v2 executes the embedded retained `v_prev` state machine for epoch `N` until `drain_ttl` (`[limits.migration].drain_ttl_secs`) expires. Any long-lived workflow still parked at epoch `N` after `drain_ttl` executes `CpsMigration.cutover(frame_N)` atomically under its `fence_token`, yielding `.Upcast(frame_N1)` (SMT-proven), `.CompensateAndRestart` (LIFO unwind via retained `CompensateRegistry`), or `.Quarantine(reason)` (moved to `gift_cps_quarantine` + `GFAUDIT1`).

---

### 3.3 Tombstone `#N` Enforcement Across Compiler, Lockfile & Runtime

To prevent wire-tag reuse (`E-COMPAT-TAG-REUSE`) and premature drops (`E-COMPAT-PREMATURE-DROP`), Gift v1.0 enforces tombstones across **three layers**:

1. **Surface & `schema.lock` Layer (`P1.5` / `P5`):**
   - Tier 3 integer tags: `#2: _` (single) or `#3..=4: _` (contiguous range) inside `design` fields or `states { ... }`.
   - Tier 2 local `wire_name` tags: `_ as "legacy_promo_code"` (permanently reserves `BLAKE3("GIFT:FIELD:V2\0" || "legacy_promo_code") | 2^63`).
   - `gift check --compat --against schema.lock` diffs the live `SchemaWireManifest` (`GFI1 v2` Section `0x0005`) against `schema.lock`:
     - Removing a field or state without a prior `EXPAND`/`BACKFILL` cycle -> **`E-COMPAT-PREMATURE-DROP`**.
     - Assigning any active field/state to a tombstoned `#N` or `wire_name` -> **`E-COMPAT-TAG-REUSE`**.
     - Removing/narrowing a `states` node referenced by any live `PersistedCps<S>` workflow without an Axiom A2 `SchemaLens`/`CpsMigration` -> **`E-WIRE-STATE-EVOLUTION-BREAK`**.
2. **Codegen & Wire Serialization Layer (`P7`):**
   - Generated `GFCBOR1` encoders never emit tombstoned tags.
   - During `CONTRACT` (`min_stored_epoch >= N+1`), `GFCBOR1` decoders strip any residual tombstoned keys if encountered in archived snapshots and emit a `W-RT-TOMBSTONED-TAG-SEEN` counter metric.
3. **State-Tag SQL Enforcement (`gift migrate`):**
   - A retired `state_tag` cannot be hard-tombstoned (`#k: _`) until the `CONTRACT` gate proves zero rows in `gift_entity_<D>` carry `state_tag = k` (`E-COMPAT-STATE-RETIRE-NONEMPTY`).

---

### 3.4 `BACKFILL` Phase: Keyset Cursor Checkpointing & Adaptive Throttling

Once all v1 pods have terminated and `gift_schema_control.min_live_pod_epoch >= N+1`:

1. **Phase Activation:** `gift migrate apply --phase backfill` atomically sets `active_write_epoch = N+1, migration_phase = 'BACKFILL'` in `gift_schema_control`. From this instant:
   - All live v2 writes emit native `N+1` `state_tag`s, stop dual-writing legacy v1 tags, lift `guard_while_rolling`, and stamp `data_epoch = N+1, writer_epoch = N+1` (lazy on-read/write upgrade automatically shrinks the partial index!).
2. **Throttled Keyset `FOR UPDATE SKIP LOCKED` Backfill Loop:**
   Before each batch, the backfill worker checks PostgreSQL health against `gift.toml [limits.migration]`:
   - Replica lag: `SELECT COALESCE(EXTRACT(EPOCH FROM MAX(replay_lag)) * 1000, 0) FROM pg_stat_replication` $\le$ `max_replica_lag_ms`.
   - Dead-tuple ratio: `SELECT n_dead_tup::float / GREATEST(n_live_tup, 1) FROM pg_stat_user_tables WHERE relname = $table` $\le$ `max_dead_tuple_ratio`.
   - If either threshold is exceeded: update `gift_backfill_jobs.status = 'PAUSED_THROTTLED'` and sleep with backoff until autovacuum/replicas catch up.
3. **Exact Batch Claim + Upgrade + Cursor Checkpoint Transaction:**
   - **Step A (Claim Batch via Partial Index, RLS-Compliant):**
     The worker selects up to `backfill_batch_size` (default `500`) cold `(tenant_id, id)` keys past the last cursor `(last_tenant_id, last_entity_id)` using `SystemCap<BackfillJob>` (enumerating tenants or scanning via a dedicated `gift_backfill_reader` view that returns only `(tenant_id, id)` keys for `WHERE data_epoch < N+1`, then opening per-tenant transactions with `SET LOCAL gift.tenant_id = $t` — preserving `FORCE ROW LEVEL SECURITY` with zero superuser bypass!).
   - **Step B (Per-Tenant Upgrade Transaction):**
     ```sql
     BEGIN ISOLATION LEVEL READ COMMITTED;
     SELECT set_config('gift.tenant_id', $tenant_id::text, true);
     SELECT set_config('lock_timeout', ($lock_timeout_ms || 'ms'), true);

     SELECT id, state_tag, version, data_epoch, writer_epoch, state_cbor
       FROM gift_entity_order
      WHERE tenant_id  = $tenant_id
        AND data_epoch < $target_epoch
        AND id         > COALESCE($last_entity_id, '')
      ORDER BY id COLLATE "C" ASC
      LIMIT $batch_size
        FOR UPDATE SKIP LOCKED;
     ```
     For each returned row: run `SchemaLens.upcast` / `StateLens.upcast` in Zone A, re-encode canonical `GFCBOR1` at `data_epoch = N+1, writer_epoch = N+1`, update `state_tag` and materialized `idx_*`/`u_*` columns, and batch-`UPDATE` with `version = version + 1`.
   - **Step C (Atomic Cursor Checkpoint):**
     Inside the **same** transaction (or immediately after per-tenant commit for cross-tenant jobs):
     ```sql
     UPDATE gift_backfill_jobs
        SET last_tenant_id = $batch_max_tenant_id,
            last_entity_id = $batch_max_entity_id,
            rows_migrated  = rows_migrated + $batch_count,
            status         = 'RUNNING',
            updated_at     = now()
      WHERE job_id = $job_id;
     COMMIT;
     ```
     If the backfill worker crashes at any instant, restarting resumes cleanly from `(last_tenant_id, last_entity_id)`; any rows skipped due to concurrent `SKIP LOCKED` traffic are either upgraded lazily by live traffic or swept in a final pass starting from `(NULL, NULL)` until `0` rows match `WHERE data_epoch < N+1`.
4. **Zero-Lock `NOT NULL` Promotion (PostgreSQL 12+ Scan-Free Protocol):**
   ```sql
   -- 1. Brief SHARE UPDATE EXCLUSIVE (zero read/write block):
   ALTER TABLE gift_entity_order
     ADD CONSTRAINT chk_order_priority_nn CHECK (idx_priority IS NOT NULL) NOT VALID;
   -- 2. Full scan under SHARE UPDATE EXCLUSIVE (concurrent reads/writes unimpeded):
   ALTER TABLE gift_entity_order VALIDATE CONSTRAINT chk_order_priority_nn;
   -- 3. Instant metadata-only SET NOT NULL (PG 12+ trusts validated CHECK constraint):
   ALTER TABLE gift_entity_order ALTER COLUMN idx_priority SET NOT NULL;
   -- 4. Clean up temporary CHECK constraint:
   ALTER TABLE gift_entity_order DROP CONSTRAINT chk_order_priority_nn;
   ```

---

### 3.5 Safe `CONTRACT` Gate Check (`gift migrate verify-contract`)

Transitioning from `BACKFILL` to `CONTRACT` is **irreversible** (canary rollback to v1 is no longer possible once legacy columns/tags are dropped). Therefore, `gift migrate apply --phase contract` refuses to proceed unless **all 6 gate predicates** evaluate to `TRUE` atomically:

| Gate # | Safety Property | Exact SQL / Cluster Verification Query | Failure Diagnostic |
| :--- | :--- | :--- | :--- |
| **G1** | **Zero Live v1 Pods** | `SELECT COUNT(*) = 0 FROM gift_pod_heartbeats WHERE service_name = $svc AND pod_epoch < $target_epoch AND last_heartbeat_at > now() - make_interval(secs => $grace_secs)` AND `gift_schema_control.min_live_pod_epoch >= $target_epoch` | `E-MIG-CONTRACT-OLD-PODS-ALIVE` |
| **G2** | **Zero Cold Entity Rows** | For every migrated `design` table $D$: `SELECT NOT EXISTS (SELECT 1 FROM gift_entity_<D> WHERE data_epoch < $target_epoch LIMIT 1)` (uses partial backfill index -> $O(1)$) | `E-MIG-CONTRACT-COLD-ROWS-REMAIN` |
| **G3** | **Zero Retired `state_tag` Rows** | For every state tag $k$ scheduled for hard `#k: _` tombstone: `SELECT NOT EXISTS (SELECT 1 FROM gift_entity_<D> WHERE state_tag = $k LIMIT 1)` | `E-COMPAT-STATE-RETIRE-NONEMPTY` |
| **G4** | **Zero Active Old-Epoch `GSP2` Frames** | `SELECT NOT EXISTS (SELECT 1 FROM gift_cps_checkpoints WHERE epoch_id < $target_epoch AND status IN ('Parked', 'Running') LIMIT 1)` (uses `idx_gift_cps_active_by_epoch` -> $O(1)$) | `E-MIG-CONTRACT-OLD-CPS-ACTIVE` |
| **G5** | **Zero In-Flight Old-Epoch Outbox Rows** | `SELECT NOT EXISTS (SELECT 1 FROM gift_outbox WHERE epoch_id < $target_epoch AND status IN ('PENDING', 'DISPATCHING') LIMIT 1)` | `E-MIG-CONTRACT-OLD-OUTBOX-ACTIVE` |
| **G6** | **All Constraints Validated & Backfills Complete** | `SELECT NOT EXISTS (SELECT 1 FROM pg_constraint WHERE conrelid = 'gift_entity_<D>'::regclass AND NOT convalidated)` AND `SELECT NOT EXISTS (SELECT 1 FROM gift_backfill_jobs WHERE target_epoch = $target_epoch AND status <> 'COMPLETED')` | `E-MIG-CONTRACT-BACKFILL-INCOMPLETE` |

#### Exact `CONTRACT` Execution Sequence (After G1–G6 Pass)

1. Update `gift_schema_control SET min_stored_epoch = $target_epoch, migration_phase = 'CONTRACT', updated_at = now()`.
2. Drop temporary backfill partial indexes and retired indexes strictly outside transactions:
   ```sql
   DROP INDEX CONCURRENTLY IF EXISTS idx_order_backfill_e2;
   DROP INDEX CONCURRENTLY IF EXISTS idx_gift_entity_order_legacy_col;
   ```
3. Drop retired SQL columns under `lock_timeout` retry loop:
   ```sql
   SET LOCAL lock_timeout = '2000ms';
   ALTER TABLE gift_entity_order DROP COLUMN IF EXISTS idx_legacy_col;
   ```
4. Deploy Release `N+2` (pruning `SchemaLens<V1, V2>`, `StateLens`, and retained `v_prev` CPS handlers; locking retired tags as `#N: _` tombstones in `schema.lock`).
5. Update `gift_schema_control SET migration_phase = 'STEADY', updated_at = now()`.

---

## 4. Tier 2 DST Parity & `gift.toml [limits.*]` Configuration Surface

Every invariant in §§1–3 is deterministically verified in `gift test --dst --rolling-skew` on `MemDb` + `SimRuntime` (`GFTREC01`) before touching production PostgreSQL:
- **Wire & Crypto Parity:** `MemDb` stores byte-identical `GSP2` frames (exact 160B header + `GFCBOR1` + 32B `mac_blake3_keyed_32B` + 4B `CRC32C`), fuzzing cross-tenant replay, single-bit flips, epoch splicing, and stale `fence_token` writes.
- **Lock-Order & Idempotency Parity:** `MemDb` runs an exact lock-graph cycle detector over `(tenant_id, entity_type_hash, id)` and executes deterministic fault-injection scenarios for `Order.reenter<S>` version skew and Attack 4A (post-commit `Fail` -> `compensate` -> `CommittedOk -> Compensated` -> client retry replay).
- **Rolling-Skew Parity:** `SimRuntime` spawns mixed v1 (`N`) and v2 (`N+1`) virtual pods against one `MemDb` instance with random crashes at every CPS yield, concurrent `SKIP LOCKED` backfill, and mid-`EXPAND` canary rollback.

```toml
# Canonical Class 2 Operational Budgets (Zero Hardcoded Magic Numbers)
[limits.durable]
warn_cps_frame_bytes   = 65_536
max_cps_frame_bytes    = 262_144
lease_duration_secs    = 30

[limits.idempotency]
default_ttl_secs       = 86_400

[limits.migration]
drain_ttl_secs         = 86_400
pod_heartbeat_ttl_secs = 60
contract_grace_secs    = 120
lock_timeout_ms        = 2_000
lock_retry_max         = 10
lock_retry_backoff_ms  = 500
backfill_batch_size    = 500
max_replica_lag_ms     = 500
max_dead_tuple_ratio   = 0.15
```
