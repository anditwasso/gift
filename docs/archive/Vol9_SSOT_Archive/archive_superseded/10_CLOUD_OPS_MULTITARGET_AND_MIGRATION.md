# 10. Cloud-Native Day-2 Ops (`gift ops`), Multi-Target & 4-Stage Strangler Fig Migration

## 1. Cloud-Native Day-2 Ops (`gift ops`, 99.995% SLA)
- **Distroless Musl Packaging**: Static `musl` reproducible binary (`SOURCE_DATE_EPOCH=0`, `aws-lc-rs`+`rustls`, `rust-toolchain = "1.90.0"`) in `gcr.io/distroless/static-debian12:nonroot` (~10–25 MB, zero shell, read-only rootfs); `GFTSPAN2` + CycloneDX SBOM attached as Cosign-signed OCI 1.1 referrers.
- **Isolated `control_plane_rt :9090`**: `/livez` (`CLOCK_BOOTTIME` watchdog, stays 200 during drain), `/readyz` (4-gate check: `config && schema_epoch && recovery_gate == OPEN && !is_draining`), Prometheus `/metrics` + OTLP push.
- **Workload-Aware KEDA Autoscaling**: Breaker-gated `e2_outbox` lag, DRR active-tenant queue depth, and `PersistedCps` runnable count; `maxReplicaCount` derived dynamically from PgBouncer pool budget (`gift ops check-capacity`).
- **GDPR-Safe 3-Stage PITR Restore**: CloudNativePG/`pgBackRest` restores with `gift_cluster_state.recovery_gate = 'PENDING_SHRED_REPLAY'` (`/readyz` = 503) -> Stage 1 `gift ops replay-shred-tombstones` (WORM `GFSHRED1` replay prevents backup resurrection of `SubjectDEK`) -> Stage 2 `gift ops verify-ledger --from-anchor --quarantine-pitr-dispatching` -> Stage 3 `gift ops open-cluster-gate`.
- **Chaos GameDays (`GD-01..GD-04`)**: Chaos Mesh + `ChaosHook` strictly on `SYNTHETIC_CANARY` tenants with `<5s` customer-SLO dead-man's switch and automatic `GFTREC01` regression export.

## 2. Multi-Target & Zero-Drift Polyglot SDKs
- **Wasm/Edge**: `wasm32-wasip2` + WIT/`wit-bindgen` (`wazero` for Go, `Chicory` for JVM, `jco` for TS/Node).
- **Embedded `#![no_std]`**: Cortex-M / RISC-V (`Embassy` / `embedded-hal`), `StaticDoubleBuf` / `step_in_place`, `PTR=4` static stack proof.
- **Polyglot SDKs (`gift bindgen`)**: Zero-drift TS (Zod), Python (Pydantic v2), Go, Swift, OpenAPI 3.1, and Protobuf generated from `GFI1 v2` `SCHEMA_WIRE_MANIFEST` with `X-Gift-Schema-FP` drift enforcement.

## 3. 4-Stage Zero-Risk Strangler Fig Migration Playbook
1. **Stage 1 (Day 1 — Embedded Core)**: 50–150 LOC Zone A rule embedded in-process (Rust crate / Go `wazero` / Python wheel / Java Chicory / TS `jco`), zero infra change, `<5s` flag rollback.
2. **Stage 2 (Week 2 — Shadow Mode)**: Envoy/`tower` 100% async mirror into `ShadowRuntime` (forced `Db.Tx ROLLBACK`, blocked prod outbound URLs, memory Outbox capture), gate: `0` divergences over `1,000,000` real requests (`GFTREC01` diff capture).
3. **Stage 3 (Month 1 — Canary Cutover + Shared Postgres)**: Consistent-hash `tenant_id` shift (`1% -> 10% -> 50% -> 100%`), isolated `gift_sys` schema + `row_version` optimistic fencing + `gift bindgen` SDKs, `<30s` rollback.
4. **Stage 4 (Quarter 1 — Verified Domain Core)**: Retire legacy code/shims, lock CI `--strict --verify-repro`, `GFTREC01` regression corpus, and `std.reconcile` 3-way reconciliation.
