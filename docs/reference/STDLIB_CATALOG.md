> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/reference/STDLIB_CATALOG.md)

# Gift Standard Library Catalog (`docs/reference/STDLIB_CATALOG.md`)

| Metadata | Normative Value |
| :--- | :--- |
| **Document Scope** | Authoritative reference catalog for the 58 shipped `std.*` modules and 7 proposed zero-keyword library extensions |
| **Shipped Inventory SSOT** | [`std/MANIFEST.json`](../../std/MANIFEST.json) · [`crates/gift-runtime/src/std_registry.rs`](../../crates/gift-runtime/src/std_registry.rs) · [`crates/gift-runtime/src/os_runtime.rs`](../../crates/gift-runtime/src/os_runtime.rs) |
| **Shipped Module Count** | **58** embedded `.gift` modules (`22` `ZoneA` + `26` `ZoneB` + `10` `ZoneC`) |
| **Proposed Extensions** | **7** library-layer extension proposals (**Not yet shipped** in `std/MANIFEST.json` or `STD_MODULES`) |
| **Normative Language** | RFC 2119 (`MUST`, `MUST NOT`, `SHALL`, `SHOULD`, `MAY`) |

## 1. Capability Bitmask & Three-Zone Governance

Every `std.*` module is assigned a single `ZoneTag` (`ZoneA`, `ZoneB`, or `ZoneC`) and a fail-closed `CapabilityGate` requirement (`CapFlag`). Under `CapabilityGate::deny_all()`, all `ZoneA` modules (`CapFlag::None`) remain unconditionally accessible, while any capability-gated `ZoneB`/`ZoneC` module fails closed unless explicitly granted at runtime.

### 1.1 `CapFlag` to `OsCapabilities` Bitmask Mapping

`crates/gift-runtime/src/os_runtime.rs` maps runtime `CapFlag` grants onto a 5-bit hardware/OS I/O bitmask (`OsCapabilities`) for sandboxed host execution, while non-I/O host policies are enforced directly by `CapabilityGate`:

| `CapFlag` (`std_registry.rs`) | `OsCapabilities` Bit(s) (`os_runtime.rs`) | Bitmask | Enforcement Scope |
| :--- | :--- | :---: | :--- |
| `None` | *(none)* | `0x00` | Pure deterministic computation, in-memory structures, or sandboxed deterministic ports |
| `AllowNet` | `CAP_BIT_NET_LOOPBACK` (`1 << 0`) | `0x01` | Network sockets, HTTP/TLS, SQL, distributed RPC, cache, events, outbox, and auth ports |
| `AllowFs` | `CAP_BIT_FS_READ` (`1 << 1`) \| `CAP_BIT_FS_WRITE` (`1 << 2`) | `0x06` | Sandboxed filesystem reads/writes, `io_uring`/IOCP `BufLease` completion I/O, reconciliation files |
| `AllowClock` | `CAP_BIT_CLOCK_MONOTONIC` (`1 << 3`) \| `CAP_BIT_CLOCK_WALL` (`1 << 4`) | `0x18` | Monotonic/civil clocks, cron recurrence, and rate-limiter time queries |
| `AllowEnv` | *(gate-only policy; `0x00` in 5-bit `OsCapabilities`)* | `0x00` | Environment variables, `SIGTERM` signal coordinator, and feature flag config |
| `AllowSubproc` | *(gate-only policy; `0x00` in 5-bit `OsCapabilities`)* | `0x00` | Subprocess spawning (`deterministic_in_dst = false`) |
| `AllowFfi` | *(gate-only policy; `0x00` in 5-bit `OsCapabilities`)* | `0x00` | SVD-verified MMIO register ports (`deterministic_in_dst = false`) |
| `AllowAi` | *(gate-only policy; `0x00` in 5-bit `OsCapabilities`)* | `0x00` | External AI/LLM orchestration returning `Untrusted<AgentProposal>` |

### 1.2 Industry Domain Taxonomy (`D01`–`D10`)

The standard library maps onto ten industry domains (see the canonical cross-domain architecture atlas in [`docs/domains/README.md`](../domains/README.md)):

- Domain `D01`: Financial Services, Payments, Core Banking & Trading Systems
- Domain `D02`: Cloud-Native Backends, Microservices, SaaS & Distributed Workflows
- Domain `D03`: Healthcare, Life Sciences, Clinical & Regulated Privacy Systems
- Domain `D04`: Aerospace, Automotive, Robotics, Industrial Control & Embedded Systems
- Domain `D05`: AI/ML Infrastructure, Agent Orchestration & Scientific/GPU Computing
- Domain `D06`: Cybersecurity, Cryptography, Identity (IAM) & Supply-Chain Integrity
- Domain `D07`: E-Commerce, Supply Chain, Logistics & Real-Time Operations
- Domain `D08`: Data Engineering, Streaming Analytics, Search & Event Platforms
- Domain `D09`: Telecom, 5G/NFV, High-Speed Networking, OS/eBPF & Storage Engines/Databases
- Domain `D10`: Interactive Web, Edge/Wasm, Desktop/CLI Tooling & Collaborative Applications

## 2. Shipped Standard Library Catalog (58 Embedded Modules)

All **58** modules below are currently shipped in `std/`, registered in [`std/MANIFEST.json`](../../std/MANIFEST.json), and enforced by `crates/gift-runtime/src/std_registry.rs::STD_MODULES`.

### 2.1 Core Family (`std/core/` — 15 Modules, All `ZoneA`)

| # | Module | Source Path | `ZoneTag` | `CapFlag` / `OsCapabilities` Bit(s) | DST Det. | Primary Domains | Responsibility |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 1 | `std.core` | `std/core/core.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Core identity, ordering, and fundamental invariants |
| 2 | `std.option` | `std/core/option.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Optional value representation without null |
| 3 | `std.result` | `std/core/result.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Typed recoverable error values |
| 4 | `std.outcome4` | `std/core/outcome4.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Four-way `Ok`/`Fail`/`Cancel`/`Halt` outcome algebra |
| 5 | `std.num` | `std/core/num.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Checked fixed-width integer arithmetic |
| 6 | `std.math` | `std/core/math.gift` | `ZoneA` | `None` (`0x00`) | Yes | D04, D05, D08, D09 | Deterministic mathematical primitives |
| 7 | `std.decimal` | `std/core/decimal.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D03, D07 | Exact fixed-scale `Decimal<S<=18>` arithmetic |
| 8 | `std.unit` | `std/core/unit.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D03, D04, D09 | SI dimensional unit algebra |
| 9 | `std.str` | `std/core/str.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | UTF-8 validated string operations |
| 10 | `std.bytes` | `std/core/bytes.gift` | `ZoneA` | `None` (`0x00`) | Yes | D06, D08, D09, D10 | Immutable byte slice and buffer utilities |
| 11 | `std.cmp` | `std/core/cmp.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Total ordering and equality witnesses |
| 12 | `std.hash` | `std/core/hash.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D06, D08, D09 | Domain-separated SHA-256 and BLAKE3 hashing |
| 13 | `std.fmt` | `std/core/fmt.gift` | `ZoneA` | `None` (`0x00`) | Yes | D02, D04, D09, D10 | Deterministic bounded text formatting |
| 14 | `std.slice` | `std/core/slice.gift` | `ZoneA` | `None` (`0x00`) | Yes | D04, D05, D09, D10 | Bounds-checked contiguous slice views |
| 15 | `std.iter` | `std/core/iter.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01–D10 | Deterministic pull iteration combinators |

### 2.2 Data Family (`std/data/` — 14 Modules: 5 `ZoneA`, 9 `ZoneB`)

| # | Module | Source Path | `ZoneTag` | `CapFlag` / `OsCapabilities` Bit(s) | DST Det. | Primary Domains | Responsibility |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 16 | `std.vec` | `std/data/vec.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D05, D08, D10 | Growable heap vector with Perceus reuse |
| 17 | `std.map` | `std/data/map.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01, D02, D07, D08 | Deterministic ordered map (zero `HashMap` entropy) |
| 18 | `std.set` | `std/data/set.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D06, D07, D08 | Deterministic ordered set |
| 19 | `std.bounded` | `std/data/bounded.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D04, D09 | Zero-alloc fixed-capacity `BoundedVec`/`Map`/`Set` |
| 20 | `std.queue` | `std/data/queue.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D07, D08, D09 | Bounded FIFO work queue |
| 21 | `std.ring` | `std/data/ring.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D04, D09 | Wait-free fixed-capacity ring buffer |
| 22 | `std.json` | `std/data/json.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D03, D05, D07, D10 | Strict RFC 8259 JSON codec with depth limits |
| 23 | `std.cbor` | `std/data/cbor.gift` | `ZoneA` | `None` (`0x00`) | Yes | D04, D06, D08, D09 | Canonical `GFCBOR1` RFC 8949 CDE wire codec |
| 24 | `std.csv` | `std/data/csv.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01, D03, D07, D08 | Streaming RFC 4180 CSV parser |
| 25 | `std.uuid` | `std/data/uuid.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01, D02, D03, D07 | Deterministic UUIDv7/UUIDv4 identifiers |
| 26 | `std.time` | `std/data/time.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | Yes | D01, D02, D03, D07, D09 | Monotonic and civil timestamps |
| 27 | `std.duration` | `std/data/duration.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D04, D09 | Checked nanosecond duration arithmetic |
| 28 | `std.tz` | `std/data/tz.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01, D02, D03, D07 | Pinned IANA timezone database conversions |
| 29 | `std.semver` | `std/data/semver.gift` | `ZoneA` | `None` (`0x00`) | Yes | D02, D06, D10 | Semantic Versioning 2.0.0 parser and comparator |

### 2.3 Systems Family (`std/sys/` — 15 Modules: 2 `ZoneA`, 5 `ZoneB`, 8 `ZoneC`)

| # | Module | Source Path | `ZoneTag` | `CapFlag` / `OsCapabilities` Bit(s) | DST Det. | Primary Domains | Responsibility |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 30 | `std.io` | `std/sys/io.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | Yes | D02, D08, D09, D10 | Effectful byte stream readers and writers |
| 31 | `std.fs` | `std/sys/fs.gift` | `ZoneC` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | Yes | D02, D08, D09, D10 | Capability-gated filesystem operations |
| 32 | `std.path` | `std/sys/path.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D06, D09, D10 | Normalized cross-platform path manipulation |
| 33 | `std.env` | `std/sys/env.gift` | `ZoneC` | `AllowEnv` (gate-only, `0x00`) | Yes | D02, D06, D10 | Capability-gated environment variables |
| 34 | `std.net` | `std/sys/net.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D02, D06, D09 | Capability-gated TCP/UDP sockets |
| 35 | `std.http` | `std/sys/http.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D05, D07, D10 | Structured HTTP/1.1-2-3 client and server ports |
| 36 | `std.tls` | `std/sys/tls.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D03, D06, D09 | Constant-time TLS 1.3 transport security |
| 37 | `std.crypto` | `std/sys/crypto.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D03, D06, D09 | Constant-time `.text.gift_ct` cryptographic primitives |
| 38 | `std.secret` | `std/sys/secret.gift` | `ZoneA` | `None` (`0x00`) | Yes | D01, D03, D06, D09 | Non-interfering `Secret<T>` with `SecretArena` zeroization |
| 39 | `std.sync` | `std/sys/sync.gift` | `ZoneB` | `None` (`0x00`) | Yes | D04, D05, D08, D09 | Disjoint Fork-Join and structured channels |
| 40 | `std.async_io` | `std/sys/async_io.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | Yes | D01, D08, D09 | Zero-`Pin` linear `BufLease` completion I/O |
| 41 | `std.signal` | `std/sys/signal.gift` | `ZoneC` | `AllowEnv` (gate-only, `0x00`) | Yes | D02, D09, D10 | Dedicated `SIGTERM` coordinator and quiesce drain |
| 42 | `std.process` | `std/sys/process.gift` | `ZoneC` | `AllowSubproc` (gate-only, `0x00`) | No | D02, D06, D10 | Capability-gated subprocess spawning |
| 43 | `std.wasm` | `std/sys/wasm.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D06, D09, D10 | Sandboxed `Wasm-Det` module host port |
| 44 | `std.mmio` | `std/sys/mmio.gift` | `ZoneC` | `AllowFfi` (gate-only, `0x00`) | No | D04, D09 | SVD-verified embedded MMIO register port |

### 2.4 Distributed & Application Family (`std/dist/` — 14 Modules: 12 `ZoneB`, 2 `ZoneC`)

| # | Module | Source Path | `ZoneTag` | `CapFlag` / `OsCapabilities` Bit(s) | DST Det. | Primary Domains | Responsibility |
| :-: | :--- | :--- | :---: | :--- | :---: | :--- | :--- |
| 45 | `std.sql` | `std/dist/sql.gift` | `ZoneC` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D03, D07, D08 | Parameterized SQL query port with taint defense |
| 46 | `std.tx` | `std/dist/tx.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D03, D07 | Linear `Db.Tx` transactional scope |
| 47 | `std.events` | `std/dist/events.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D02, D07, D08, D09 | CloudEvents/`GFCBOR1` typed event envelopes |
| 48 | `std.outbox` | `std/dist/outbox.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D07, D08 | Transactional Inbox/Outbox with `DISPATCHING` fence |
| 49 | `std.auth` | `std/dist/auth.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D01, D02, D03, D06, D10 | Compile-time `Principal`/`TenantCap` authz proofs |
| 50 | `std.cron` | `std/dist/cron.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | Yes | D01, D02, D07, D08 | Timezone-safe civil recurrence scheduler |
| 51 | `std.cache` | `std/dist/cache.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | Yes | D02, D07, D08, D09 | Bounded deterministic cache port |
| 52 | `std.ratelimit` | `std/dist/ratelimit.gift` | `ZoneB` | `AllowClock` (`CAP_BIT_CLOCK_MONOTONIC \| CAP_BIT_CLOCK_WALL`, `0x18`) | Yes | D01, D02, D06, D09 | Token-bucket and GCRA rate limiters |
| 53 | `std.flags` | `std/dist/flags.gift` | `ZoneB` | `AllowEnv` (gate-only, `0x00`) | Yes | D02, D07, D10 | Typed feature flag evaluation |
| 54 | `std.observe` | `std/dist/observe.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01–D10 | W3C TraceContext and `Secret`-safe structured spans |
| 55 | `std.reconcile` | `std/dist/reconcile.gift` | `ZoneB` | `AllowFs` (`CAP_BIT_FS_READ \| CAP_BIT_FS_WRITE`, `0x06`) | Yes | D01, D07, D08 | Three-way ledger reconciliation sagas |
| 56 | `std.ai` | `std/dist/ai.gift` | `ZoneC` | `AllowAi` (gate-only, `0x00`) | Yes | D02, D03, D05, D10 | `Untrusted<AgentProposal>` AI orchestration port |
| 57 | `std.ui` | `std/dist/ui.gift` | `ZoneB` | `None` (`0x00`) | Yes | D02, D03, D07, D10 | Pass-5 signed Causal DAG UI primitives |
| 58 | `std.test` | `std/dist/test.gift` | `ZoneB` | `None` (`0x00`) | Yes | D01–D10 | Unit, Property, Fuzz, Bench, and DST test ports |

## 3. Standard Library Extension Proposals (Not Yet Shipped)

> **Strict Honesty Boundary**: The **7** modules listed below are **proposed zero-keyword library-layer contracts** motivated by industry domains D01–D10. None of these modules exist in `std/MANIFEST.json`, `crates/gift-runtime/src/std_registry.rs`, or the shipped 58-module standard library today. Implementing any of them `MUST` add **+0 global keywords** and **+0 Wall 2 TCB crates**, landing strictly as Tier 1 library `.gift` modules and `port` contracts with accompanying `port Sim` DST coverage.

| Proposal | Proposed Target Path | Proposed `ZoneTag` | Proposed `CapFlag` / `OsCapabilities` | Primary Domains | Zero-Keyword Library Contract & Core Primitives |
| :--- | :--- | :---: | :--- | :--- | :--- |
| **`std.dist.search`** | `std/dist/search.gift` | `ZoneC` (port) / `ZoneB` (planner) | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | D02, D05, D07, D08 | Hybrid lexical/vector search port returning `Untrusted<SearchHit>` pages with bounded `within` latency and result-count budgets; zero raw query-string concatenation. |
| **`std.dist.analytics`** | `std/dist/analytics.gift` | `ZoneB` | `AllowNet` (`0x01`) or `AllowFs` (`0x06`) | D01, D02, D07, D08 | Incremental OLAP and bounded-window streaming aggregation (DBSP-style delta operators) with deterministic fixed-order reduction and `Outcome4` backpressure. |
| **`std.dist.cdc`** | `std/dist/cdc.gift` | `ZoneB` | `AllowNet` (`CAP_BIT_NET_LOOPBACK`, `0x01`) | D01, D02, D08, D09 | Change Data Capture stream port carrying monotonic LSN/offset cursors, `fence_token` ordering, and `GFCBOR1` event envelopes for idempotent replay. |
| **`std.data.bitemporal`** | `std/data/bitemporal.gift` | `ZoneA` | `None` (`0x00`) | D01, D03, D07 | Pure valid-time × transaction-time bitemporal record algebra enforcing non-overlapping interval invariants (`always`/`keep`) for auditable financial and clinical corrections. |
| **`std.data.crdt`** | `std/data/crdt.gift` | `ZoneA` | `None` (`0x00`) | D02, D09, D10 | Pure join-semilattice CRDTs (G-Counter, PN-Counter, OR-Set, LWW-Register) with checked associative, commutative, and idempotent (`ACI`) merge laws for coordination-free CALM execution. |
| **`std.sys.privacy`** | `std/sys/privacy.gift` | `ZoneA` | `None` (`0x00`) | D01, D03, D06 | Purpose-bound `Phi<T, Purpose>` protected-data wrapper enforcing compile-time purpose attenuation, mandatory redaction, and `!Observe`/`!Persist` non-interference alongside `Secret<T>`. |
| **`std.math.tensor`** | `std/math/tensor.gift` | `ZoneA` | `None` (`0x00`) | D04, D05, D08 | Statically shaped, bounds-checked deterministic tensor views (`DetF32`/`DetF64` under `profile-compute`) lowering to VLA-SIMD or SPIR-V 1.6 kernels with zero hidden heap allocation. |
