---
name: gift-release-audit
description: 在 Gift 单仓执行公开发布前全量预检、Cargo/Lockfile/SPDX/REUSE 合规审计、GitHub Actions SHA 锁定检查、防泄露与零字节码残留扫描，以及产出可复现 -git.zip 与 -clean.zip 双版本归档包时强制加载本技能。严禁用于日常规范写作、跨语言仓库迁移、编写原生 Gift 代码或修改 Lean 4 证明。
---

# Gift 发布前全量预检、合规审计与双版本打包规范

本技能规定 Gift 单体仓库在打标签、合入发布分支、对外开源发布或交付离线归档包前必须通过的自动化审计门禁与可复现打包流程。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释，45 条主规则与门禁的 1:1 映射见 `references/release-gate-matrix.md`。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 执行发布前全量静态门禁（`scripts/preflight.py --all`）。
- 审计 `Cargo.toml` / `Cargo.lock` 工作区版本一致性、`REUSE.toml` 与 `LICENSES/` SPDX 覆盖率、`.github/workflows/*.yml` 40 位 Commit SHA 锁定及本机路径/隐私防泄露。
- 核查全仓 `.pyc` 与 `__pycache__` 零残留。
- 产出确定性、可复现的双版本交付归档包（`<prefix>-git.zip` 与 `<prefix>-clean.zip`）并计算 SHA-256 校验和。

### 1.2 负向排除（严禁触发本技能的场景）
- **修订 `docs/spec/`、`docs/adr/` 或同步双语指标文档**：应使用 `gift-ssot-docs`。
- **外部多语言仓库语义提升、空洞分诊或影子对拍**：应使用 `gift-polyglot-migration`。
- **开发编译器功能或修改 Rust/Lean 源码**：应使用对应的编译器开发或 Lean 4 证明技能。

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
1. **统一预检全集（`scripts/preflight.py --all`）**：覆盖 5 项 Core Engineering Gates（SSOT 投影零漂移、LL(1) 零冲突文法、73 份正向 `.gift` 语料、15/15 SSOT/断链/DAG/卫生检查、Rust-0 代码生成质量）与 3 项 Legacy Matrix Audits。
2. **REUSE 3.x 与 SPDX 覆盖审计**：核验 `REUSE.toml` 存在且语法完整、所有声明的 `SPDX-License-Identifier` 在 `LICENSES/<id>.txt` 均有对应纯净许可全文、存在全仓兜底映射或逐文件覆盖。
3. **Cargo 与 Lockfile 卫生审计**：核验根 `Cargo.toml` 唯一版本真源、`Cargo.lock` 在位、所有活跃 crate 清单不含绝对本机 `path = "/..."` 或 Windows 盘符路径泄露。
4. **GitHub Actions 供应链 SHA 锁定审计**：扫描 `.github/workflows/*.yml` 中全部外部 `uses:` 引用，要求锁定至 40 位不可变十六进制 Commit SHA（阻断浮动 `@main`/`@v4` 供应链篡改风险）。
5. **零字节码与临时碎片审计**：全仓扫描 `.pyc`、`.pyo` 与 `__pycache__/`，任一残留即阻断（历史残留严禁静默忽略，须先彻底清理）。
6. **防泄露与正负向隔离复核**：继承 `scripts/check_ssot.py` Check 5/6/10/15，阻断宿主机路径、个人隐私、夸张营销词及 `reject_*` 混入 `examples/`。

## 3. 双版本可复现 ZIP 打包契约

通过审计后，`--package <out_dir>` 确定性生成两份归档（固定 ZIP 时间戳与字典序归档路径，彻底排除 `target/`、`.gift_cache/`、`__pycache__/`、`*.pyc`、`.DS_Store`）：
- **`<prefix>-git.zip`**：完整仓库快照（包含 `.git/` 提交历史，用于内部归档与跨主机续研）。
- **`<prefix>-clean.zip`**：纯净开源源码发布包（不含 `.git/`，用于公开源码镜像与离线审查）。

> **诚实验证边界**：本脚本仅执行零外部依赖的静态预检与打包，不替代具备 Rust 2024 与 Lean 4.36.0 工具链主机上的 `cargo test --workspace`、`cargo clippy`、`gift-verifier` 与 `lake build` 实机验证。受限环境中未运行编译或证明命令时，必须在发布报告中明确声明未实机执行范围。

## 4. 随附资源索引

- **全量预检与双版本打包脚本**：`scripts/preflight_and_package.py`。
- **45 条主规则 1:1 自动化门禁映射表**：`references/release-gate-matrix.md`。
