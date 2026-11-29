---
name: gift-release-audit
description: 在 Gift 单仓执行公开发布前全量预检、Thin 3-View 12 域主权（docs/DOMAIN_OWNERSHIP.toml）与 TRUST_BOUNDARY.md/OPEN_GAPS.md 合规核验、43 项工程合规标准（WS-01..WS-43）核验、11-crate 版本一致性与 Cargo/Lockfile/SPDX/REUSE 审计、GitHub Actions SHA 锁定检查、giftc evidence-gate 证据闸门核验、防泄露与零字节码残留扫描，以及产出跨平台可复现 -git.zip 与 -clean.zip 双版本归档包时强制加载本技能。严禁用于日常规范写作、跨语言仓库迁移、编写原生 Gift 代码、修改编译器内核或修改 Lean 4 证明。
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout. Do not invoke cargo, rustc, lean, or lake.
---

# Gift 发布前全量预检、合规审计与双版本打包规范

本技能规定 Gift 单体仓库在打标签、合入发布分支、对外开源发布或交付离线归档包前必须通过的自动化审计门禁、**43 项工程合规标准（`WS-01..WS-43`）**硬红线与可复现打包流程。真源锚点为 `docs/DOMAIN_OWNERSHIP.toml`（Thin 3-View 12 域主权）、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、唯一诊断注册表 `docs/spec/ref/diagnostics.json`、`ADR-072`/`ADR-074` 与 [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节（`L1`–`L7` 代码布局与永恒语义命名律 + 10-Pillar 宪法；`scripts/check_ssot.py` `28/28`，含 `Check 25` `11/11` 零 panic crate 与 `Check 27–28`；Lean 4 `1,434` 条实质定理、`-35.6%` 精简、68 叶模块、0 `sorry`）。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释，45 条主规则与门禁的 1:1 映射见 `references/release-gate-matrix.md`。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 执行发布前快速静态校验与全仓验证入口对齐（唯一命令 `just check` / `just verify`，离线打包由本技能脚本执行）。
- 核验 `docs/DOMAIN_OWNERSHIP.toml`（Thin 3-View 12 域主权）、`TRUST_BOUNDARY.md`（Wall 2 `{syn, sha2}` 纯 SHA-256、`GFC1 v2` 22 操作码、`GFTSPAN2`、目标派生栈界 `<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，无硬编码全局栈红线与任意 LOC 上限）、`OPEN_GAPS.md` 与唯一诊断注册表 `docs/spec/ref/diagnostics.json`（确认无已删除旧诊断 JSON 与无双语镜像残留）。
- 审计 `WS-01..WS-43`（重点核验 `WS-39..WS-43` 命名卫生、测试分层 SLA、工作区 MSRV 一致性、低资源构建预算与零表演式门禁）。
- 审计 `Cargo.toml` / `Cargo.lock` 11-crate 工作区版本一致性、`REUSE.toml` 与 `LICENSES/` SPDX 覆盖率、`.github/workflows/*.yml` 40 位 Commit SHA 锁定及本机路径/隐私防泄露。
- 核对 Stage 2 唯一发布证据闸门 `giftc evidence-gate`（四级证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`：Zone A `Proven` / Zone B `Dst` / Zone C `Guarded`，0 个未闭合 `decide(...)` 空洞）与 `tests/ui/fail/` 负向固件隔离。
- 核查全仓 `.pyc` 与 `__pycache__` 零残留，并产出确定性、跨平台可复现的双版本交付归档包（`<prefix>-git.zip` 与 `<prefix>-clean.zip`）与 SHA-256 校验和。

### 1.2 负向排除（严禁触发本技能的场景）
- **修订 `docs/spec/`、`docs/adr/` 或同步 Thin 3-View SSOT（`docs/DOMAIN_OWNERSHIP.toml`）**：应使用 `gift-ssot-docs`。
- **外部多语言仓库语义提升、空洞分诊或影子对拍**：应使用 `gift-polyglot-migration`。
- **修改 `crates/` 编译器/运行时源码或 Wall 2 验证器**：应使用 `gift-compiler-tcb`。
- **编写原生 `.gift` 程序或 `tests/ui/fail/` 负向固件**：应使用 `gift-author`。
- **修改或新增 `proofs/lean4/` 机械化证明**：应使用 `gift-formal-proofs`。

## 2. 发布前六道强制审计门禁与 `WS-39..WS-43` 硬红线

发版前必须使用本技能提供的零依赖脚本执行完整离线预检与打包（强制 `PYTHONDONTWRITEBYTECODE=1`）：

```bash
# 1. 仅执行核心硬门禁 + 发布合规检查（秒级快检，WS-40/WS-43）
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-release-audit/scripts/preflight_and_package.py --core-only

# 2. 执行完整发布前静态审计（不打包）
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-release-audit/scripts/preflight_and_package.py

# 3. 审计通过后，在指定输出目录生成 -git.zip 与 -clean.zip 双版本归档
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-release-audit/scripts/preflight_and_package.py \
  --package /tmp/gift-release-dist
```

脚本按顺序执行以下阻断检查：
1. **统一静态门禁（对齐 `just check` 与 `scripts/check_ssot.py` `28/28`）**：验证 Thin 3-View 12 域 SSOT 投影零漂移、`ADR-072`/`ADR-074` P-1 `22 keywords` 与 `TRAP-1..7` LL(1) 零冲突文法、正向 `.gift` 语料与 `tests/ui/fail/` 负向 `//~ ERROR` 固件隔离（所有诊断码均登记于唯一注册表 `docs/spec/ref/diagnostics.json`）、`11/11` 零 panic crate（`Check 25`）、`L1`–`L7` 代码布局与 10-Pillar 宪法（`Check 27–28`）、全仓断链/DAG/命名卫生检查与 Rust-0 代码生成质量。
2. **REUSE 3.x 与 SPDX 覆盖审计**：核验 `REUSE.toml` 存在且语法完整、所有声明的 `SPDX-License-Identifier` 在 `LICENSES/<id>.txt` 均有对应纯净许可全文、存在全仓兜底映射或逐文件覆盖。
3. **11-Crate 版本一致性、11/11 零 Panic 与 Wall 2 / Lockfile 卫生审计**：核验根 `Cargo.toml` 唯一版本真源（`0.1.0`、`edition = "2024"`、工作区 `rust-version`）、`rust-toolchain.toml` 精确工具链与 Dev Container/CI 一致、全部 `11/11` 工作区 crate 版本对齐与零 panic lints、`crates/gift-verifier` 严格维持 Wall 2 `{syn, sha2}` 纯 SHA-256（零 `blake3`）、`Cargo.lock` 在位、不含本机绝对路径泄露。
4. **GitHub Actions 供应链 SHA 锁定审计**：扫描 `.github/workflows/*.yml` 中全部外部 `uses:` 引用，要求锁定至 40 位不可变十六进制 Commit SHA（阻断浮动 `@main`/`@v4` 供应链篡改风险）。
5. **零字节码与临时碎片审计**：全仓扫描 `.pyc`、`.pyo` 与 `__pycache__/`，任一残留即阻断（历史残留严禁静默忽略，须先彻底清理）。
6. **防泄露、正负向隔离与 `evidence-gate` 复核**：阻断宿主机路径、个人隐私、夸张营销词及 `reject_*` 混入 `examples/`；具备工具链主机上的发布流程必须额外执行 `just verify` 与 `giftc evidence-gate <file.gift> --json` 核验三区最低证据格底线并对照 `OPEN_GAPS.md` 如实披露未决项。

### 2.1 发布必核工程红线（`WS-39..WS-43`，纳入 `WS-01..WS-43`）
- **`WS-39`（源码与测试命名卫生棘轮）**：严禁新增 `v27_`/`v28_`/`p1_`/`gate\d+`/`omega` 前缀、`wave_*_cmds.rs`、`world_apex_cmds.rs` 或遗留仓库 URL；命名卫生只进不退。
- **`WS-40`（测试分层 SLA）**：默认快速静态门禁（`just check`）须秒级完成；全仓完整验证统一经 `just verify` 执行，重型 `rustc` 编译、fuzzer 与长周期 DST 测试必须标记 `#[ignore = "slow: ..."]` 并隔离至专项轨道。
- **`WS-41`（工作区 MSRV 一致性与零编译告警）**：根 `Cargo.toml` 声明最低支持版本，根 `rust-toolchain.toml` 固定开发工具链；Dev Container、CI、Clippy 与 Rust-0 生成器须由 Check 35 证明版本一致。发布主机必须通过 `just verify` 中的 `cargo fmt --all -- --check` 与 `cargo clippy --workspace --all-targets --locked -- -D warnings` 零告警。
- **`WS-42`（容器与 CI 低资源构建预算）**：根 `Cargo.toml` 固化 `[profile.dev]`/`[profile.test]`/`[profile.release]` `debug = 0`；受限容器/CI 须隔离 `CARGO_TARGET_DIR`、设置 `CARGO_INCREMENTAL=0` 并采用单线程安全跑法（`CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1` 配合 `just verify`）；离线沙盒严禁调用 `cargo`/`rustc`/`lean`/`lake`，所有 Python 脚本强制 `PYTHONDONTWRITEBYTECODE=1`。
- **`WS-43`（零垃圾测试与零表演式门禁铁律）**：严禁保留或合入空断言、盲 `.is_err()`/纯 `.contains()` 垃圾测试、橡皮图章门禁或未实效占位证明；每道发布门禁必须可证伪且验证真实不变量。

## 3. 双版本跨平台可复现 ZIP 打包契约

通过审计后，`--package <out_dir>` 确定性生成两份归档（固定 ZIP 时间戳 `2026-01-01 00:00:00`、字典序归档路径、归一化 POSIX 权限 `0o100644`/`0o100755` 与 `create_system = 3`，彻底排除 `target/`、`.gift_cache/`、`__pycache__/`、`*.pyc`、`.DS_Store`）：
- **`<prefix>-git.zip`**：完整仓库快照（包含 `.git/` 提交历史，用于内部归档与跨主机续研）。
- **`<prefix>-clean.zip`**：纯净开源源码发布包（不含 `.git/`，用于公开源码镜像与离线审查）。

> **诚实验证边界（对齐 `TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md`）**：本脚本仅执行零外部依赖的静态预检与打包，不替代具备根 `rust-toolchain.toml` 所固定 Rust 工具链（Rust 2024 Edition）与 Lean 4.36.0 的主机上运行完整 `just verify`（含 `just check`、`cargo fmt`、`cargo clippy -- -D warnings`、`cargo test --workspace --locked`、Wasm `no_std` 最小体积核验、`giftc doctor`、`giftc docs-sync --verify-ssot .` 与 Lean 零 `sorry` 审计）及 `giftc evidence-gate` 实机验证。受限环境中未运行编译或证明命令时，必须在发布报告中明确声明未实机执行范围。

## 4. 随附资源索引

- **全量预检与双版本打包脚本**：`scripts/preflight_and_package.py`。
- **45 条主规则 1:1 自动化门禁映射表**：`references/release-gate-matrix.md`。

## Gotchas

- **跨平台 ZIP SHA-256 漂移**：切勿直接将 `stat().st_mode` 写入 `ZipInfo.external_attr`（不同宿主机 `umask` 会改变归档哈希）；必须归一化为 `0o100644`（普通文件）或 `0o100755`（含可执行位）。
- **11-Crate 版本与 MSRV 漂移（`WS-41`）**：根 `Cargo.toml` 的 `[workspace.package]` 是最低支持版本真源，`rust-toolchain.toml` 是精确开发工具链真源；Check 35 阻断 Cargo、Clippy、Dev Container、CI 与生成器之间的版本漂移。
- **负例与唯一诊断注册表隔离**：`tests/ui/fail/` 下所有负向 `.gift` 固件必须包含登记于 `docs/spec/ref/diagnostics.json` 的 `//~ ERROR <CODE>` 且严禁混入 `examples/`。
- **禁止字节码污染（`WS-42`）**：运行任何 Python 脚本前必须设置 `PYTHONDONTWRITEBYTECODE=1`，否则生成的 `__pycache__` 会直接导致 `zero_pycache` 门禁失败。
- **统一验证命令（`WS-40` / `WS-43`）**：日常快检统一使用 `just check`（或在打包脚本中加 `--core-only`），全仓完整验证统一使用 `just verify`。
- **受限环境不运行编译/证明工具（`WS-42`）**：严禁在受限沙盒中调用 `cargo`、`rustc`、`lean`、`lake`，并将 `just verify` 与 `giftc evidence-gate` 明确标注为实机发布主机必跑项。
