---
name: gift-release-audit
description: 在 Gift 单仓执行公开发布前全量预检、11-crate 版本一致性与 Cargo/Lockfile/SPDX/REUSE 合规审计、GitHub Actions SHA 锁定检查、giftc evidence-gate 证据闸门核验、防泄露与零字节码残留扫描，以及产出跨平台可复现 -git.zip 与 -clean.zip 双版本归档包时强制加载本技能。严禁用于日常规范写作、跨语言仓库迁移、编写原生 Gift 代码、修改编译器内核或修改 Lean 4 证明。
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout. Do not invoke cargo, rustc, lean, or lake.
---

# Gift 发布前全量预检、合规审计与双版本打包规范

本技能规定 Gift 单体仓库在打标签、合入发布分支、对外开源发布或交付离线归档包前必须通过的自动化审计门禁与可复现打包流程。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释，45 条主规则与门禁的 1:1 映射见 `references/release-gate-matrix.md`。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 执行发布前全量静态门禁（`scripts/preflight.py --all`）。
- 审计 `Cargo.toml` / `Cargo.lock` 11-crate 工作区版本一致性、`REUSE.toml` 与 `LICENSES/` SPDX 覆盖率、`.github/workflows/*.yml` 40 位 Commit SHA 锁定及本机路径/隐私防泄露。
- 核对 Stage 2 唯一发布证据闸门 `giftc evidence-gate`（四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`：Zone A `Proven` / Zone B `Dst` / Zone C `Guarded`，0 个未闭合 `decide(...)` 空洞）与 `tests/ui/fail/` 30 份负向固件隔离。
- 核查全仓 `.pyc` 与 `__pycache__` 零残留。
- 产出确定性、跨平台可复现的双版本交付归档包（`<prefix>-git.zip` 与 `<prefix>-clean.zip`）并计算 SHA-256 校验和。

### 1.2 负向排除（严禁触发本技能的场景）
- **修订 `docs/spec/`、`docs/adr/` 或同步双语指标文档**：应使用 `gift-ssot-docs`。
- **外部多语言仓库语义提升、空洞分诊或影子对拍**：应使用 `gift-polyglot-migration`。
- **修改 `crates/` 编译器/运行时源码或 Wall 2 验证器**：应使用 `gift-compiler-tcb`。
- **编写原生 `.gift` 程序或 `tests/ui/fail/` 负向固件**：应使用 `gift-author`。
- **修改或新增 `proofs/lean4/` 机械化证明**：应使用 `gift-formal-proofs`。

## 2. 发布前六道强制审计门禁

发版前必须使用本技能提供的零依赖脚本执行完整离线预检（强制 `PYTHONDONTWRITEBYTECODE=1`）：

```bash
# 1. 仅执行全量发布前静态审计（不打包）
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-release-audit/scripts/preflight_and_package.py

# 2. 全量审计通过后，在指定输出目录生成 -git.zip 与 -clean.zip 双版本归档
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-release-audit/scripts/preflight_and_package.py \
  --package /tmp/gift-release-dist
```

脚本按顺序执行以下阻断检查：
1. **统一预检全集（`scripts/preflight.py --all`）**：覆盖 5 项 Core Engineering Gates（SSOT 投影零漂移、LL(1) 零冲突文法、73 份正向 `.gift` 语料与 `tests/ui/fail/` 30 份负向 `//~ ERROR` 固件隔离、15/15 SSOT/断链/DAG/卫生检查、Rust-0 代码生成质量）与 3 项 Legacy Matrix Audits。
2. **REUSE 3.x 与 SPDX 覆盖审计**：核验 `REUSE.toml` 存在且语法完整、所有声明的 `SPDX-License-Identifier` 在 `LICENSES/<id>.txt` 均有对应纯净许可全文、存在全仓兜底映射或逐文件覆盖。
3. **11-Crate 版本一致性与 Cargo/Lockfile 卫生审计**：核验根 `Cargo.toml` 唯一版本真源（`0.1.0`）、全部 11 个工作区 crate 均通过 `version.workspace = true` 或等值声明对齐、`Cargo.lock` 在位、所有活跃 crate 清单不含绝对本机 `path = "/..."` 或 Windows 盘符路径泄露。
4. **GitHub Actions 供应链 SHA 锁定审计**：扫描 `.github/workflows/*.yml` 中全部外部 `uses:` 引用，要求锁定至 40 位不可变十六进制 Commit SHA（阻断浮动 `@main`/`@v4` 供应链篡改风险）。
5. **零字节码与临时碎片审计**：全仓扫描 `.pyc`、`.pyo` 与 `__pycache__/`，任一残留即阻断（历史残留严禁静默忽略，须先彻底清理）。
6. **防泄露、正负向隔离与 `evidence-gate` 复核**：继承 `scripts/check_ssot.py` Check 5/6/10/15，阻断宿主机路径、个人隐私、夸张营销词及 `reject_*` 混入 `examples/`；具备工具链主机上的发布流程必须额外执行 `giftc evidence-gate <file.gift> --json` 核验三区最低证据格底线。

## 3. 双版本跨平台可复现 ZIP 打包契约

通过审计后，`--package <out_dir>` 确定性生成两份归档（固定 ZIP 时间戳 `2026-01-01 00:00:00`、字典序归档路径、归一化 POSIX 权限 `0o100644`/`0o100755` 与 `create_system = 3`，彻底排除 `target/`、`.gift_cache/`、`__pycache__/`、`*.pyc`、`.DS_Store`）：
- **`<prefix>-git.zip`**：完整仓库快照（包含 `.git/` 提交历史，用于内部归档与跨主机续研）。
- **`<prefix>-clean.zip`**：纯净开源源码发布包（不含 `.git/`，用于公开源码镜像与离线审查）。

> **诚实验证边界**：本脚本仅执行零外部依赖的静态预检与打包，不替代具备 Rust 2024 与 Lean 4.36.0 工具链主机上的 `cargo test --workspace`、`cargo clippy`、`giftc evidence-gate`、`gift-verifier` 与 `lake build` 实机验证。受限环境中未运行编译或证明命令时，必须在发布报告中明确声明未实机执行范围。

## 4. 随附资源索引

- **全量预检与双版本打包脚本**：`scripts/preflight_and_package.py`。
- **45 条主规则 1:1 自动化门禁映射表**：`references/release-gate-matrix.md`。

## Gotchas

- **跨平台 ZIP SHA-256 漂移**：切勿直接将 `stat().st_mode` 写入 `ZipInfo.external_attr`（不同宿主机 `umask` 会改变归档哈希）；必须归一化为 `0o100644`（普通文件）或 `0o100755`（含可执行位）。
- **11-Crate 版本漂移**：根 `Cargo.toml` 的 `[workspace.package].version` 是唯一版本真源，任何成员 crate 硬编码其他版本号或数量偏离 11 个都会被阻断。
- **30 份负例严格隔离**：`tests/ui/fail/` 下全部 30 份负向 `.gift` 固件必须包含已注册 `//~ ERROR <CODE>` 且严禁混入 `examples/`。
- **禁止字节码污染**：运行任何 Python 脚本前必须设置 `PYTHONDONTWRITEBYTECODE=1`，否则生成的 `__pycache__` 会直接导致 `zero_pycache` 门禁失败。
- **受限环境不运行编译/证明工具**：严禁在受限沙盒中调用 `cargo`、`rustc`、`lean`、`lake`，并将 `giftc evidence-gate` 与 `cargo test` 明确标注为实机发布主机必跑项。
