# 变更日志

本文件记录 Gift 仓库的所有显著变更。格式遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)，版本号遵循 [语义化版本 2.0.0](https://semver.org/)。当前代码库位于 [`https://github.com/sec-platform/sec`](https://github.com/sec-platform/sec)，后续计划更名为 `gift`。

## [Unreleased]

### Planned

- 完成仓库由 `sec-platform/sec` 向 `gift` 的公开更名与链接迁移。
- 推进 `ADR-068` 登记的已知开放缺口 `GAP-01..03` 的实现与验证闭环（进展见 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)）。

## [0.1.0-preview] - 2026-11-27

### Added

- **语言与编译器基线**：确立 `ADR-068` 单一统一表层（14 个全局关键字、零 `@` 属性）及 6 阶段单主干编译器架构。
- **Rust 2024 工作区**：建立 11 个全量启用 `#![forbid(unsafe_code)]` 的活跃 crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`），包含独立 3 依赖 Wall 2 验证器、`no_std` `< 16 KiB` Wasm 客户端与 `giftc` 命令行工具。
- **Lean 4 形式化证明**：在 `proofs/lean4/` 纳入 57 个 Lean 4.36.0 模块（`0 sorry`、`0 admit`、`0 custom axiom`）及 Lake 构建与公理审计配置（`lakefile.toml`、`lean-toolchain`、`Gift.lean`、`Audit/AxiomCheck.lean`）。
- **文档、边界与验证门禁**：建立 `docs/spec/`、`docs/adr/`、`docs/MASTER_STATUS_TABLE.md`、`BOUNDARY_MANIFEST.json`、快速静态 SSOT 审计（`scripts/check_ssot.py`）与全量本地验证入口（`scripts/verify_all.sh`）。
