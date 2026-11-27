# Gift Wire Contracts & Security Invariants

Grounded in `docs/spec/ref/wire_formats.schema.json`, `crates/gift-verifier/src/`, `crates/gift-codec/src/lib.rs`, and `crates/gift-security/src/`.

## 1. Nine Core Active Binary Wire Protocols (Collision-Free Magics)

| Protocol | Magic Bytes | Hash / Integrity | Crate Owner | Purpose |
|---|---|---|---|---|
| **GFC1 (v2)** | `GFC1v2` (6B) | `SHA-256` | `gift-verifier` | Wall 2 independent proof DAG certificate (zero `TrustHole 0xFF` in strict mode) |
| **GFI1 (v2)** | `GFI1v2` (6B) | `BLAKE3` | `gift-v1-frontend` | Salsa incremental module interface summary & 4-hash early-cutoff firewall (`ast`/`sig`/`effect`/`proof`) |
| **GFTSPAN1** | `GFTSPAN1` (8B) | `BLAKE3` | `gift-v1-frontend` | Bidirectional source-map span table linking Gift <-> CoreIR <-> Rust-0 |
| **GFCBOR1** | `GFCBOR1\0` (8B) | `BLAKE3` + `CRC32C` | `gift-codec` | RFC 8949 deterministic canonical CBOR with strict DoS nesting/length caps |
| **GFTREC01** | `GFTREC01` (8B) | `BLAKE3` | `gift-runtime-ledger` | Deterministic shadow-replay & DST fault-injection journal |
| **GFCP** | `GFCP` (4B) | W3C 24B TraceContext | `gift-runtime-ledger` | PersistedCps yield/resume frame carrying `trace_id[16]` + `span_id[8]` + `yield_point_id:u32` |
| **GFTAGL01** | `GFTAGL01` (8B) | `SHA-256` | `gift-security` | Post-quantum crypto-agility wire envelope (`ML-KEM-768+X25519`, `ML-DSA-65+Ed25519`, `AES-256-GCM`) |
| **GFVM1** | `GFVM1` (5B) | `BLAKE3` | `gift-vm` | 16-byte register bytecode module with static `WCF_upper: u64` fuel header |
| **GFCAS2** | `GFCAS2` (6B) | `BLAKE3` | `gift-security` / `gift-ops` | Merkle/SLSA deterministic content-addressed artifact store binding |

*(Additional registry entries in `wire_formats.schema.json`: `GSP2` production symbolication table and reserved `GFENV1` GDPR crypto-shredding envelope.)*

## 2. Anti-DoS Depth, Size & Resource Caps

| Boundary | Constant / Limit | Location |
|---|---|---|
| **Lexer Input Size** | `16 MiB` max per source file | `gift-v1-frontend` (`E-LEX-INPUT-TOO-LARGE`) |
| **Parser Recursion Depth** | `MAX_PARSE_DEPTH = 128` | `gift-v1-frontend` |
| **GFC1 Certificate Size** | `MAX_GFC1_BYTES = 16 * 1024 * 1024` (16 MiB), `MAX_SECTIONS = 16`, `MAX_PROOF_STEPS = 524_288` | `crates/gift-verifier/src/gfc1_cert.rs` |
| **Zone A Stack Frame** | `CORE_M0_MAX_STACK_BYTES = 16 * 1024` (16 KiB) | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **Canonical CBOR (`GFCBOR1\0`)** | Bounded nesting depth, bounded byte/sequence/map lengths, strictly sorted canonical map keys | `crates/gift-codec/src/lib.rs` |
| **Wall 2 Indexing** | Only `core_m0::verified_index` allowed for bounds-erased indexing; `while`/`loop`/recursion/async/unknown type sizes rejected | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **Wasm Edge Client** | `< 16 KiB` compiled Wasm artifact budget (`no_std`) | `crates/gift-client-wasm` |

## 3. Constant-Time, IFC & Zone C Firewall Rules

- **Constant-Time Discipline**: Never compare secrets or MACs with `==` or branch on secret-labeled values (`E-SEC-TIMING-BRANCH` in `crates/gift-security/src/p1_ifc_ct_guard.rs`). Use `subtle::ConstantTimeEq` and zeroize secret buffers (`zeroize`).
- **Cryptographic Domain Separation**: Never use FNV-1a64 for hashes, digests, or Merkle nodes. Use `BLAKE3` or `SHA-256` with explicit domain tags (`LEAF_DOMAIN_TAG = 0x00`, `NODE_DOMAIN_TAG = 0x01` in `merkle_slsa.rs`).
- **Zone C Ingress Firewall (`crates/gift-security/src/zone_c_firewall.rs`)**: All external FFI, network, CLI, and AI-agent payloads enter as `Untrusted<T>` with origin/taint tracking and MUST pass `.validate(...)` before converting via `into_core_m0` or `into_dist_m2` (`E-SEC-TAINT-UNVALIDATED-INGRESS`, `E-SEC-UNTRUSTED-SINK`).
