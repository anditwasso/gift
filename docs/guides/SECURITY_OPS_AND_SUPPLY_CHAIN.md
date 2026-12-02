> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/guides/SECURITY_OPS_AND_SUPPLY_CHAIN.md)

# Security Operations, Release Verification & Supply-Chain Guide

> **Distilled Active Guide** — Consolidates enduring supply-chain security contracts (`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT`), operational runbook practices (`ARCHITECTURE_RUNBOOK`), and live `gift-ops` / release mechanics against [`bin/gift-ops/src/main.rs`](../../bin/gift-ops/src/main.rs), [`.github/workflows/release.yml`](../../.github/workflows/release.yml), and [`docs/governance/REPOSITORY_HYGIENE.md`](../governance/REPOSITORY_HYGIENE.md).

## 1. Release Provenance & Installer Verification

Gift publishes official binaries through GitHub Releases. The [release procedure](../governance/REPOSITORY_HYGIENE.md#release-procedure) describes signing, publication, and the recorded release state. The [release workflow](../../.github/workflows/release.yml) produces candidate artifacts.

- **Artifact Verification**: Installers [`scripts/install.sh`](../../scripts/install.sh) and [`scripts/install.ps1`](../../scripts/install.ps1) require authenticated GitHub CLI (`gh`), download release assets cleanly for Linux (`x86_64` / `aarch64`), macOS (`arm64`), or Windows (`x86_64`), and verify cryptographic digests against `SHA256SUMS`.
- **Bill of Materials**: The release workflow emits CycloneDX 1.5 SBOM metadata alongside release archives; local release contract invariants are verified by `python -B scripts/test_gift_release.py` and `python -B scripts/check_repository_hygiene.py`.
- **Build trust boundary.** Release jobs check out the GitHub event revision and build on clean runners. Attestation consumes the candidate artifacts of the same run after the signed tag passes source verification.
- **Code scanning.** Main branch protection evaluates CodeQL results for the candidate. For a false-positive disposition, record the verified source of the value and the relevant trust boundary on the corresponding alert. [CodeQL workflow](../../.github/workflows/codeql-analysis.yml)

## 2. Operations Lifecycle & `gift-ops` Scope (`GAP-V3-04`)

Use the [`gift-ops` command reference](../reference/CLI_REFERENCE.md#gift-ops-commands) for exact invocations. The built-in sample runs support the checks below. Production acceptance is tracked in [GAP-V3-04](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10).

| Operational Domain | Built-in sample checks | Evidence needed for live operation |
| :--- | :--- | :--- |
| **Package & Sysroot Integrity** | `pkg` (2-phase MVS + `GFCAS2-Pkg` digest), `sysroot` (ABI-keyed offline digest), `sbom` (deterministic SPDX 2.3 / CycloneDX 1.5) | Exercises built-in sample workspace/sysroot registries cleanly in-process; persistent store integration tracked under [`GAP-V3-04`](../../OPEN_GAPS.md). |
| **Provenance, Reproducibility & Privacy** | `ddc` compares sample digests, `publish` computes a content-addressed receipt digest, and `pitr` filters built-in records using tombstones. | Exercise real build trees, verify persistence and readback from live artifact stores, and verify any release signature through the release procedure. |
| **Resilience & Cost Telemetry** | `chaos` (deterministic WAL/halt fault scenarios), `telemetry` (`prometheus`/`otlp`/`json` export), `calibrate` (`p50`/`p95`/`p99` ns calibration) | Emits deterministic synthetic fault scenarios & telemetry metrics; live OTLP/Prometheus sink export tracked under `GAP-V3-04`. |

> Use `giftc pkg init|lock|check` for local `gift.toml`/`gift.lock` workspace hashing, and `.github/workflows/release.yml` for actual release artifact & CycloneDX SBOM emission ([`ROADMAP.md`](../../ROADMAP.md)).

## 3. Supply-Chain & Crypto-Agility Security Principles

These controls apply at distinct boundaries. Follow the linked owner for implementation and acceptance details.

1. **Capability scope.** The [compiler CLI](../reference/CLI_REFERENCE.md#giftc-commands) grants VM capabilities explicitly for each run. Per-dependency restrictions are a package policy concern under [Clean Spec §08](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md).
2. **Zero-RCE Compiler Execution Model**: `.gift` packages forbid arbitrary `build.rs` or procedural macro execution during compilation ([Clean Spec §08](../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md)); isolated Rust host builds in `Cargo.toml` remain `--locked`, feature-gated, and auditable via `Cargo.lock` and pinned 40-char Action SHAs.
3. **Deterministic Content Addressing & Provenance (`GFCAS2-Pkg` / SLSA-DSSE)**: Source trees and manifests are hashed cleanly over sorted `BTreeMap` paths using domain-separated SHA-256 / BLAKE3 leaves for bit-exact reproducibility (`SLSA Provenance v1.0` / `DSSEv1` pre-authentication encoding model).
4. **Fail-closed crypto agility.** If an application adopts an algorithm registry, require stable identifiers (`AlgId`), explicit deprecation/sunset policy, domain-separated integrity verification in constant time, and fail-closed rejection of unknown IDs, expired algorithms, or trailing bytes (`GFTAGL01` envelope design in [`spec/07`](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)). Official release signing follows the [release procedure](../governance/REPOSITORY_HYGIENE.md#release-procedure).
5. **Retention and erasure.** Production crypto-shredding requires bounded retention, scoped keys, and verified key destruction and restore behavior. Enforce the four-stage fail-closed recovery lock (`PENDING_SHRED_REPLAY` -> tombstone replay preventing key resurrection -> conservation/anchor verification -> readiness gate open); the current `pitr` sample exercises tombstone filtering (`GAP-V3-04`, [historical acceptance obligations](../../OPEN_GAPS.md#4-historical-acceptance-obligations)).

## 4. Production recovery and shutdown acceptance

Bind any replay to its checkpoint, ordered input and effect sequence, schedule, and expected readback. Keep business-effective time and recorded time distinct where bitemporal records are required. Verify committing or compensating an operation again yields the intended idempotent result, and show that erasure suppresses restored plaintext while retaining the permitted audit chain.

The [GSP2 wire contract](../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) requires authentication before payload decoding. The [wire structures](../../crates/gift-ir/src/wire.rs) and [persisted frame codec](../../crates/gift-effect/src/persisted_cps.rs) establish structural behavior. Production recovery requires evidence from the actual stored snapshot writer, authenticated reader, and restart path under H45-18 and H45-40. [Acceptance obligations](../../OPEN_GAPS.md#historical-obligation-routing)

Before opening traffic on restored state, replay required erasure records and verify retained-state integrity and access isolation. Exercise failures on an isolated synthetic tenant and preserve a minimized replay with the same failure. For graceful termination, verify readiness stops accepting new work, active leases drain within an explicit budget, and approved telemetry and committed checkpoints reach durable destinations before exit. Treat in-process tests as model or fixture evidence and confirm real signal, service and storage behavior separately. [Production operations gap](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

At the host boundary, connect traces to the originating request, effect, decision and retained record using stable correlation identity and ordered links. Verify propagation through each real process and sink. Preserve audit correlation through erasure without retaining prohibited plaintext. Bound telemetry dimensions and include only data that is permitted at that sink.

For a replayed incident, shadow divergence, contract drift, SLO breach or failed release guard, retain three artifacts in the responsible subsystem. Record the minimized and redacted reproducer that fails on the old revision, the proposed change to the affected constraint or boundary, and every unresolved decision with its owner and stable incident ID. Define stop and rollback conditions before rollout. When triggered, halt advancement, select a previously accepted release with a compatible data state, and verify restore and traffic readback. Close the incident after the accepted constraint, exact regression, affected call and data dependencies, and production observation meet their stated evidence requirements.
