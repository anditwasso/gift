# 11. Forensic Errata Ledger (30 Resolved Contradictions) & Zero-Magic-Limits Classification

## 1. Resolved Naming & Wire Collisions (NC-01 .. NC-05)
- **NC-01**: Lock `Principal<C>`, `TenantCap<T>`, `AuthzProof<P, R>`; purge `ActorScope` / `ActorTenant`.
- **NC-02**: Unify `StaleView<T, M = ()>` (`pub type StaleCache<T> = StaleView<T, CacheMeta>`).
- **NC-03**: Lock `CoreErr { code: ErrorCode(u32), span: SpanId(u32), ctx: [i64; 2] }` (24B, zero uninit padding).
- **NC-04**: `GFTSPAN2` = debug/span symbol table ONLY; `GSP2` = `PersistedCps<S>` snapshot ONLY.
- **NC-05**: Frozen v1.0 Standard Library = **30 modules** (explicitly including `std.analytics`).

## 2. Resolved Hidden P0–P2 Contradictions (HC-01 .. HC-12)
- **HC-01 (P0)**: `StepCtx` stays strictly 32B `#[repr(C)] Copy`; `pinned_flags` lives in Zone B `CpsFrameHeader`; `std.cache` uses `&TenantCap<T>`.
- **HC-02 (P0)**: Purge `LogicalUtc` -> use canonical `WallTime` (`EpochNanos(i64)`) / `EpochMillis(i64)`.
- **HC-03 (P0)**: All cryptographic domain tags normalized to `GIFT:<SUBSYSTEM>:<KIND>:V<N>\0`.
- **HC-04 (P0)**: `SchemaCompatHash([u8; 32])` (SHA-256, 64 hex chars); 12B `GCB1` frame uses truncated prefix `schema_fp64: u64`.
- **HC-05 (P0)**: Uniform 5-arg `step_in_place` everywhere (zero-journal embedded uses `InPlaceScratch<Infallible, 0, MAX_OUTBOX>`).
- **HC-06 (P1)**: `SystemCap<JobTag>.scope_tenant(row.tenant_id)` locked as the background-claimer RLS escalation seam.
- **HC-07 (P1)**: `unicode_ver` lives in `GFI1 v2`, `gift.lock v2`, and `GFTREC01` (removed from `GFC1 v2`).
- **HC-08 (P1)**: Single LTS pin `rust-toolchain = "1.90.0"` (deprecating `1.85.0`).
- **HC-09 (P1)**: `gift.lock v2` uses BLAKE3 for archive/tree/tzdb/unicode and SHA-256 strictly for Wall 2 `iface_sha256` & `sysroot_sha256`.
- **HC-10 (P1)**: Purge `@cps sleep` from `std.time::Clock`; rename `gift-vm` `ValueSlot::Timestamp` -> `ValueSlot::WallTime(i64)`.
- **HC-11 (P2)**: Retire fixed crate-count labels; govern strictly by acyclic Cargo workspace DAG & 4-tier quarantine.
- **HC-12 (P2)**: Tag `std.ui`, `std.gpu`, `wgpu`, `CubeCL` as `POST-V1.0 / OUT-OF-SCOPE`.

## 3. Purged Magic-Number & LOC-Cap Zombies (MZ-01 .. MZ-13)
All 13 legacy hardcoded ceilings (`<= 64 KB` state, all Wall 2 / Tier 1 / CPS LOC caps, `16_384` stack, `10_000` CPS checkpoints, `16_384` Obs ring, `5_000` Outbox pending, `64` partition queue, `25_000ms` shutdown grace, `4 KiB` claim-check, `k=60` RRF, `1M` shadow gate, `16 MiB` wire cap, `512` DFA states) are reclassified strictly into Class 1 physical/mathematical laws vs. Class 2 `gift.toml [limits.*]` defaults (see `APPENDIX_B_GIFT_TOML_LIMITS.toml`).
