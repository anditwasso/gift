# 贡献指南

欢迎向 Gift 仓库提交代码、形式化证明、文档修订与缺陷报告。参与协作前，请先阅读 [GOVERNANCE.md](GOVERNANCE.md)、[docs/GOVERNANCE.md](docs/GOVERNANCE.md) 与 [.github/CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md)。若发现安全漏洞，请勿提交公开 Issue，而应按 [.github/SECURITY.md](.github/SECURITY.md) 指引私下报告；常规使用问题请参阅 [.github/SUPPORT.md](.github/SUPPORT.md)。

仓库地址：[`https://github.com/gift-lang/gift`](https://github.com/gift-lang/gift)。

## 5 分钟本地上手与唯一验证入口

日常开发与合入验证只锁定两条面向人类的核心命令（定义见 [justfile](justfile)，详细环境与受限容器说明见 [docs/guides/ARCHITECTURE_RUNBOOK.md](docs/guides/ARCHITECTURE_RUNBOOK.md) 与 [docs/governance/LOCAL_VERIFICATION_CHECKLIST.md](docs/governance/LOCAL_VERIFICATION_CHECKLIST.md)）：

```bash
# 1. 日常快速检查（< 1 分钟）：核心静态预检（含 28/28 SSOT 门禁）+ rustfmt + 工作区快速测试
just check

# 2. 合入 / 发版前全量门禁：核心预检（仅执行一次）+ fmt/clippy + 快/慢全量测试 + Wasm 客户端体积门禁 + 28/28 SSOT + Lean 4.36.0 零 sorry 审计
just verify
```

在内存或 CPU 受限的容器环境中，可直接追加 `--serial` 串行执行：`just check --serial` / `just verify --serial`。细粒度辅助命令（如 `just preflight`、`just docs-sync`、`just lint`、`just proofs`）详见 [justfile](justfile)。

### 调试行号说明（`RUSTFLAGS="-C debuginfo=2"`）

[Cargo.toml](Cargo.toml) 默认对 `dev`、`test`、`release` 档位关闭 DWARF 调试信息（`debug = 0`、`strip = "debuginfo"`），以避免调试符号将 `target/` 膨胀至约 28 GB 并拖慢每次链接。需要定位崩溃或断言的源码行号时，无需改动 `Cargo.toml`，在单次命令中显式覆写即可：

```bash
RUSTFLAGS="-C debuginfo=2" cargo test -p <crate> <test_name>
```

## 硬性仓库不变量

所有 Pull Request 合入前必须严格满足以下硬性不变量：

1. **内存安全、零 Panic 与 `unsafe` 边界（`11/11` 零 Panic Crate + `10/11` `#![forbid(unsafe_code)]`）**：Rust 代码须遵循 Rust 2024 Edition（MSRV `1.100`，见 [rust-toolchain.toml](rust-toolchain.toml)）。全部 `11/11` 工作区 Crate 在非测试构建中强制执行零 Panic / 零越界切片硬门禁；`10/11` 严格强制 `#![forbid(unsafe_code)]`，仅 `crates/gift-client-wasm` 在非 `wasm32` 宿主目标强制 `#![forbid(unsafe_code)]`，在 `wasm32` 目标使用 `#![deny(unsafe_code)]` 并仅对线性内存与 C-ABI 导出边界的极窄项级代码授予 `#[allow(unsafe_code)]`（详见 [TRUST_BOUNDARY.md](TRUST_BOUNDARY.md)）。
2. **Wall 2 TCB 纯净化（严格 `{syn, sha2}`、纯 SHA-256、零 LOC 上限）**：独立验证器 `crates/gift-verifier` 严格仅允许 `{syn, sha2}` 两个直接依赖，仅使用纯 SHA-256（严禁引入 `blake3`、`serde`、`toml`、`num-bigint`、`tokio`、`clap` 等依赖）；不设人为代码行数（LOC）上限，以可审计的最小 TCB 依赖面与形式化语义为准。
3. **Lean 4.36.0 形式化证明门禁（`68` 叶模块 / `1,434` 实质性定理 / 零 `sorry`）**：Lean 4 证明变更须兼容 [proofs/lean4/lean-toolchain](proofs/lean4/lean-toolchain)（Lean 4.36.0），在精简 `-35.6%` 冗余证明后的 `68` 个叶模块与 `1,434` 条实质性定理基线上严格保持 `0 sorry`、`0 admit`、`0 custom axiom`，并通过 [proofs/lean4/Audit/AxiomCheck.lean](proofs/lean4/Audit/AxiomCheck.lean) 审计。
4. **单一诊断真源（`docs/spec/ref/diagnostics.json`）**：所有编译器诊断码、级别与结构契约均以 [docs/spec/ref/diagnostics.json](docs/spec/ref/diagnostics.json) 为唯一权威真源，严禁另建平行诊断清单或手工复制。
5. **Thin 3-View 域主权注册表（`docs/DOMAIN_OWNERSHIP.toml`）**：规范、ADR 与状态投影的域主权与归属边界以 [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) 为准；任何跨 crate 依赖、目标资源预算（按 `gift.toml` `[limits.*]` 分目标配置，而非全局固定硬红线）或模块状态变更，须在同一 PR 中同步核查 [BOUNDARY_MANIFEST.json](BOUNDARY_MANIFEST.json)、[docs/spec/00_CONSTITUTION_AND_NUMBERS.md](docs/spec/00_CONSTITUTION_AND_NUMBERS.md) 与 [docs/MASTER_STATUS_TABLE.md](docs/MASTER_STATUS_TABLE.md)。

## 代码布局、命名规范与十支柱工程标准

权威规范见 [docs/architecture/ARCHITECTURE_STANDARD.md](docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节与 [docs/DOMAIN_OWNERSHIP.toml](docs/DOMAIN_OWNERSHIP.toml) `[code_layout]`（本文件仅作薄视图索引，不重复定义规范表）：

- **禁止按任意行数（LOC）拆分**：严禁按任意 LOC 上限拆分 Rust 文件；仅沿 Parnas 正交变化轴、信任边界或生产/测试边界拆分模块。
- **100% 特性门控隔离**：`fuzzers`、`diagrams` 与 `experimental-passes` 严格 `100%` 特性门控隔离；核心编译器模块 MUST NOT 导入可选特性域。
- **扁平目录收敛、永恒命名与合规测试纪律**：扁平领域目录的直接 `.rs` 文件数须保持 `<= 16`（超出时按内聚子域归组），`*_tests.rs` 不得混置于扁平生产目录中；保持 `WS-39 = 0/0` 永恒语义命名（零遗留阶段/版本前缀），并严格遵守 WS-43 合规测试标准（零空洞或表演性测试）。
- **自动化门禁校验**：上述规则由 [scripts/check_ssot.py](scripts/check_ssot.py) 全量 **`28/28`** 项 SSOT 门禁自动校验（含 **Check 27** 代码布局/命名规范与 **Check 28** WS-43/合规性检查）。

## 工作跟踪契约与 Pull Request 流程

- 所有功能开发、缺陷修复、架构演进及规范变更均须关联对应的 Issue、RFC（[rfcs/README.md](rfcs/README.md)）、ADR（[docs/adr/README.md](docs/adr/README.md)）或已知缺口（[OPEN_GAPS.md](OPEN_GAPS.md)）。
- 从默认分支切出主题明确的特性或修复分支，保持单次 PR 变更范围聚焦、可独立审阅。
- 在 PR 描述中简要说明变更动机、关联工单/ADR 编号，以及本地实际执行的 `just check` / `just verify` 结果摘要。

## 提交信息规范（Conventional Commits）

提交标题须采用 `<type>(<scope>): <subject>` 格式，保持简明、客观的陈述语气：

- 常用 `<type>`：`feat`、`fix`、`proof`、`docs`、`refactor`、`test`、`ci`、`chore`。
- 常用 `<scope>`：具体 crate 名（如 `gift-verifier`、`gift-v1-frontend`）、`lean4`、`spec`、`adr`、`ssot`。
- 示例：`fix(gift-verifier): enforce strict wire framing bounds`、`proof(lean4): close lemma in core semantics`。
