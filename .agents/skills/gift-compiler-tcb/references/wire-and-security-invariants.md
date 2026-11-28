# Gift Wire Contracts & Security Invariants

Grounded strictly in `docs/spec/ref/wire_formats.schema.json` (`gift.wire-formats-catalog/2`), `docs/spec/ref/diagnostics.json`, `crates/gift-verifier/src/`, `crates/gift-kernel-checker/src/wire_codecs.rs`, `crates/gift-codec/src/lib.rs`, `crates/gift-security/src/`, and [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../../docs/architecture/ARCHITECTURE_STANDARD.md) Sections 13–14 (`L1`–`L7` + 10-Pillar Constitution; `scripts/check_ssot.py` `28/28`, `Check 21 / 23 / 27–28`).

## 1. Ten Frozen Binary Wire Protocols (Active & Auxiliary, Collision-Free Magics)

All 10 implemented wire formats below match `docs/spec/ref/wire_formats.schema.json` verbatim:

| # | Protocol ID | Magic (Bytes) | Ver | Hash / Integrity | Crate Owner | Purpose & Limits |
| :---: | :--- | :--- | :---: | :--- | :--- | :--- |
| 1 | **`GFC1_V2`** | `GFC1` (4B) | 2 | `SHA-256` (pure SHA-256 in Wall 2 `{syn, sha2}`) | `gift-verifier` | Wall 2 independent proof DAG certificate (22 proof opcodes, 144B LE header in `gift-verifier` / 80B LE FlexCert header in `gift-kernel-checker`; zero `TrustHole 0xFF` in strict mode; max `16 MiB`) |
| 2 | **`GFI1_V2`** | `GFI1` (4B) | 2 | `SHA-256` | `gift-kernel-checker` | Salsa incremental module interface summary & early-cutoff firewall (208B LE header with `6x32B` hashes + 5-section directory in `gift-kernel-checker`; 4-hash tuple in `gift-v1-frontend`; max `4 MiB`) |
| 3 | **`GFTSPAN2`** | `GFTSPAN2` (8B) | 2 | `SHA-256` | `gift-kernel-checker` | Bidirectional source-map span table linking Gift `<->` CoreIR `<->` Rust-0 (domain-separated SHA-256 integrity; max `32 MiB`) |
| 4 | **`GFCBOR1`** | `GFCBOR1\0` (8B) | 1 | `BLAKE3 + CRC32C` | `gift-codec` | RFC 8949 Section 4.2 CDE deterministic canonical CBOR with bounded nesting/length DoS caps and 48B framed integrity header |
| 5 | **`GFTREC01`** | `GFTREC01` (8B) | 1 | `BLAKE3` (secondary: `SHA-256`) | `gift-runtime-ledger` | Deterministic shadow-replay & DST fault-injection flight-recorder journal with chained BLAKE3 binary frame/trace digests and per-frame SHA-256 logical chain |
| 6 | **`GFCP`** | `GFCP` (4B) | 1 | `none` | `gift-v1-frontend` | W3C TraceContext 24B automatic propagation frame (36B LE header: `trace_id[16]`, `span_id[8]`, `yield_point_id:u32`) for `PersistedCps` yield/resume |
| 7 | **`GFTAGL01`** | `GFTAGL01` (8B) | 1 | `SHA-256` | `gift-v1-frontend` | Post-quantum cryptographic agility versioned wire envelope (`ML-KEM-768+X25519` / `ML-DSA-65+Ed25519` / `AES-256-GCM`) with `GFTAGL01-INTEGRITY-TAG-V1\0` |
| 8 | **`GFVM1`** | `GFVM1` (5B) | 1 | `BLAKE3` | `gift-vm` | Deterministic register bytecode module with static `wcf_upper_bound:u64` fuel header and trailing BLAKE3 digest (max `1,048,576` instructions) |
| 9 | **`GFCAS2`** | `GFCAS2` (6B) | 2 | `SHA-256 / BLAKE3` | `gift-security` | Merkle/SLSA deterministic content-addressed artifact store binding (SHA-256 `0x00`/`0x01` leaf/node in `gift-security`; BLAKE3 `GIFT:CAS:BLOB:V1\0` in `gift-kernel-checker`) |
| 10 | **`GSP2`** *(auxiliary)* | `GSP2` (4B) | 2 | `BLAKE3` | `gift-kernel-checker` | `PersistedCps<S>` persisted state-machine snapshot (64B LE header + `GFCBOR1` payload + trailing BLAKE3 under `GIFT:GSP2:FRAME:V1\0`) |

*(Reserved 11th registry slot in `wire_formats.schema.json`: `GFENV1` — 6B magic, v1, `BLAKE3`, `owner_crate: reserved` for future GDPR crypto-shredding envelope & CDC tombstone framing. Domain separation registry in `crates/gift-kernel-checker/src/wire_codecs.rs` freezes **22** tags: **11** TCB `SHA-256` + **11** Non-TCB `BLAKE3`.)*

## 2. Anti-DoS Depth, Size & Resource Caps

| Boundary | Constant / Limit | Location |
|---|---|---|
| **Lexer Input Size** | `16 MiB` max per source file | `gift-v1-frontend` (`E-LEX-INPUT-TOO-LARGE`) |
| **Parser Recursion Depth** | `MAX_PARSE_DEPTH = 128` | `gift-v1-frontend` |
| **GFC1 Certificate Size** | `MAX_GFC1_BYTES = 16 * 1024 * 1024` (16 MiB), `MAX_SECTIONS = 16`, `MAX_PROOF_STEPS = 524_288` | `crates/gift-verifier/src/gfc1_cert.rs` |
| **GFI1 / GFTSPAN2 Caps** | `GFI1 <= 4 MiB`, `GFTSPAN2 <= 32 MiB` | `crates/gift-kernel-checker/src/wire_codecs.rs` |
| **Zone A Stack Frame** | Target-derived bound `<= target.thread_stack_bytes / 4` (`gift.toml [limits.core_m0]` / `TargetStackPolicy`, default `16 KiB` ceiling; `Check 23`) | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **Canonical CBOR (`GFCBOR1\0`)** | Bounded nesting depth, bounded byte/sequence/map lengths, strictly sorted canonical map keys | `crates/gift-codec/src/lib.rs` |
| **Wall 2 Indexing** | Only `core_m0::verified_index` allowed for bounds-erased indexing; `while`/`loop`/recursion/async/unknown type sizes rejected (`E-W2-UNBOUNDED-LOOP`, `E-W2-CALL-CYCLE`, `E-W2-UNKNOWN-TYPE-SIZE`) | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **Wasm Edge Client** | `< 16 KiB` compiled Wasm artifact budget (`no_std`) | `crates/gift-client-wasm` |

## 3. Constant-Time, IFC & Zone C Firewall Rules

- **Constant-Time & IFC Discipline**: Never compare secrets or MACs with `==`, branch on secret-labeled values, or interpolate secrets into public strings (`E-SEC-SECRET-LEAKAGE`, `E-SEC-SECRET-IN-INTERP` in `crates/gift-security/src/ifc_ct_guard.rs`). Use `subtle::ConstantTimeEq` and zeroize secret buffers.
- **Cryptographic Domain Separation**: Never use FNV-1a64 for hashes, digests, or Merkle nodes. Use `BLAKE3` or `SHA-256` with explicit domain tags from the 22-tag registry (`LEAF_DOMAIN_TAG = 0x00`, `NODE_DOMAIN_TAG = 0x01` in `merkle_slsa.rs`).
- **Zone C Ingress Firewall (`crates/gift-security/src/zone_c_firewall.rs`)**: All external FFI, network, CLI, and AI-agent payloads enter as `Untrusted<T>` with origin/taint tracking and MUST pass `.validate(...)` before crossing into Zone A/B (`E-SEC-TAINT-UNVALIDATED-INGRESS`, `E-SEC-FIREWALL-AUDIT-MISSING`, `E-SEC-ZONE-C-FFI-IN-ZONE-A`).
