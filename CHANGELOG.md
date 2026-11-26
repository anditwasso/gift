# 变更日志

本文件记录 Gift 仓库的所有显著变更。格式遵循 [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/)，版本号遵循 [语义化版本 2.0.0](https://semver.org/)。当前代码库位于 [`https://github.com/sec-platform/sec`](https://github.com/sec-platform/sec)，后续计划更名为 `gift`。

## [Unreleased]

### Planned

- 完成仓库由 `sec-platform/sec` 向 `gift` 的公开更名与链接迁移。
- 推进 `ADR-068` 登记的已知开放缺口 `GAP-01..03` 的实现与验证闭环（进展见 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)）。

## [2.9.0] - 2026-11-27

### Added

- **仓库内代理技能体系**：在 `.agents/skills/` 下新增 5 份标准代理技能（`gift-compiler-dev`、`gift-lean-proofs`、`gift-spec-ssot`、`gift-release-hygiene`、`gift-language-author`），并通过 [AGENTS.md](AGENTS.md) 确立统一触发边界与单写者纪律。
- **13 项静态 SSOT 与发布卫生门禁**：将 `scripts/check_ssot.py` 扩展至 13 项无外部依赖静态校验，覆盖工作区 11-Crate 一致性、零断链、零本机路径泄漏、100% Rust `@spec(...)` 追溯、正负示例隔离、分域目录树防扁平化、Diataxis 与 `docs/generated` 隔离、模块命名卫生与 `main.rs` 体积预算。
- **统一任务运行器与本地实机执行指南**：提供根目录 [justfile](justfile)（含 `ssot`、`docs-sync`、`test-serial`、`test`、`lint`、`proofs`、`verify`）及编号式下一会话执行指南 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)。

### Changed

- **Diataxis 文档分层与只读投影隔离**：退役原工程混杂目录，物理分离手工权威文档（`docs/architecture/`、`docs/reference/`、`docs/guides/`、`docs/governance/`）、自动生成只读投影（`docs/generated/`）与多语言契约源码（`contracts/`）；将 `docs/spec/ref/` 机读规范统一命名为 `grammar.ebnf`、`stdlib.sig` 与 `ast.schema.json`。
- **分域源码树与正负夹具分离**：按领域子目录重组 `gift-v1-frontend`、`gift-runtime-ledger`、`gift-cli` 及 `proofs/lean4/Gift/` 模块树；将用户面向示例收敛至 `examples/` 纯正例，负向诊断与自举压力夹具迁入 `tests/ui/fail/` 与 `tests/conformance/crucible/`。
- **CLI 模块化与单一领域集成测试入口**：将 `crates/gift-cli/src/main.rs` 拆分为 `src/cmd/` 子模块并收敛至 160 行内，清理版本后缀模块名，将全部 CLI 端到端门禁整合为按领域命名的单一集成测试二进制（`crates/gift-cli/tests/integration/main.rs`）并补充 fuzz-harness 门禁。
- **CI 与入口文档收口**：对齐 `.github/workflows/rust-lean-ci.yml`、`justfile`、`llms.txt`、`README.md` 与治理矩阵至 11-Crate 与 `docs/generated` 基线，修复 PR 模板与工作追踪契约中的陈旧路径。

## [0.1.0-preview] - 2026-11-27

### Added

- **语言与编译器基线**：确立 `ADR-068` 单一统一表层（14 个全局关键字、零 `@` 属性）及 6 阶段单主干编译器架构。
- **Rust 2024 工作区**：建立 11 个全量启用 `#![forbid(unsafe_code)]` 的活跃 crate（`gift-numerics`、`gift-codec`、`gift-security`、`gift-kernel-checker`、`gift-vm`、`gift-runtime-ledger`、`gift-v1-frontend`、`gift-verifier`、`gift-ops`、`gift-client-wasm`、`gift-cli`），包含独立 3 依赖 Wall 2 验证器、`no_std` `< 16 KiB` Wasm 客户端与 `giftc` 命令行工具。
- **Lean 4 形式化证明**：在 `proofs/lean4/` 纳入 57 个 Lean 4.36.0 模块（`0 sorry`、`0 admit`、`0 custom axiom`）及 Lake 构建与公理审计配置（`lakefile.toml`、`lean-toolchain`、`Gift.lean`、`Audit/AxiomCheck.lean`）。
- **文档、边界与验证门禁**：建立 `docs/spec/`、`docs/adr/`、`docs/MASTER_STATUS_TABLE.md`、`BOUNDARY_MANIFEST.json`、快速静态 SSOT 审计（`scripts/check_ssot.py`）与全量本地验证入口（`scripts/verify_all.sh`）。
