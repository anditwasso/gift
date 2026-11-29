---
name: gift-polyglot-migration
description: 在 Gift 单仓中将外部多语言仓库（Rust、Go、TypeScript、Python、C/C++）渐进迁移至 Gift ADR-072/ADR-074（P-1 22 keywords、TRAP-1..7）表层语法时加载本技能；覆盖 lift-repo、compare-repo、remap-trace、holes-triage、sync-upstream 五大工作流、TRUST_BOUNDARY.md 与 OPEN_GAPS.md 诚实边界声明、decide("LIFT-HOLE ...") / decide("INCIDENT-...") 分批收敛闭环、影子差分对拍及 WS-01..WS-43 工程硬红线。严禁用于从零编写原生 Gift 代码、修改编译器内核、编写 Lean 4 证明或执行发布审计打包。
compatibility: Requires Python 3.10+ (stdlib only) and a Gift repository checkout. Do not invoke cargo, rustc, lean, or lake.
---

# Gift 跨语言存量仓库迁移与语义提升工作流

本技能指导 AI 代理与工程师以**诚实边界、零静默丢弃、分批可审计收敛**的方式，将外部存量 Rust、Go、TypeScript、Python 或 C/C++ 代码库渐进迁移至 Gift `ADR-072`/`ADR-074` 冻结的 **P-1 `22 keywords`（`16 + 4 + 2`）**表层语法（严格规避 `TRAP-1..7`），并全程遵守 **43 项工程合规标准（`WS-01..WS-43`）**。文中「必须（MUST）」「严禁（MUST NOT）」「应当（SHOULD）」按 RFC 2119 解释，真源锚点为 `docs/DOMAIN_OWNERSHIP.toml`（Thin 3-View 12 域主权）、`TRUST_BOUNDARY.md`、`OPEN_GAPS.md`、唯一诊断注册表 `docs/spec/ref/diagnostics.json`、[`docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](../../../docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md)（`SPEC-LIFT-01`）、[`docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](../../../docs/spec/CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)（`SPEC-WORKFLOW-01`）、[`docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md`](../../../docs/governance/WORLD_STANDARDS_COMPLIANCE_MATRIX.md)（`WS-01..WS-43`）、[`docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../../../docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)（`R-FORMAL-06`）与 [`docs/architecture/ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节（`L1`–`L7` 代码布局与永恒语义命名律 + 10-Pillar 宪法；`scripts/check_ssot.py` `28/28`，含 `Check 27–28`）。

## 1. 适用范围与负向排除

### 1.1 适用场景
- 对外部 Rust、Go、TypeScript、Python、C/C++ 仓库执行 Zone A/B/C 静态扫描与 `.gift` 骨架提升（`giftc lift-repo`）。
- 构建或评估旧实现与 Gift/Rust-0 候选实现的双轨影子差分语料与记分卡（`giftc compare-repo`）。
- 将 Rust-0 panic 堆栈或折叠火焰图通过双向 SourceMap（`GFTSPAN2`）回映至 `.gift` 源码跨度（`giftc remap-trace`）。
- 对提升产物或 `gift-lift.lock.json` 中的 `decide("LIFT-HOLE ...")` 与 Stage 4 回写的 `decide("INCIDENT-...")` 未决空洞执行分层分批收敛（`giftc holes-triage` 与本技能脚本 `scripts/triage_lift_holes.py`）。
- 在上游原仓持续演进时执行符号级三路同步与冲突降级（`giftc sync-upstream`）。

### 1.2 负向排除（严禁触发本技能的场景）
- **从零编写原生 Gift 领域程序或 `tests/ui/fail/` 负向固件**：应使用 `gift-author`，不走语义提升器路径。
- **修改 `crates/` 编译器前端、Wall 2 验证器（`{syn, sha2}` 纯 SHA-256）或运行时源码**：应使用 `gift-compiler-tcb`。
- **编写或修复 `proofs/lean4/` 形式化定理**：应使用 `gift-formal-proofs`。
- **修订 `docs/spec/`、`docs/adr/` 或同步 Thin 3-View SSOT（`docs/DOMAIN_OWNERSHIP.toml`）**：应使用 `gift-ssot-docs`。
- **执行发版预检、SPDX 审计或双版本 ZIP 打包**：应使用 `gift-release-audit`。

## 2. 诚实边界声明、四层能力矩阵（Tier 0–Tier 3）与 `WS-01..WS-43` 硬红线

执行任何跨语言迁移前，必须对照 `TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md` 向调用方与审计记录明确以下不可逾越的物理与数学边界：

1. **`v0.1.0` 前端定性**：当前 `giftc lift-repo` 底层为**无外部编译器依赖的 Tier 1 词法/结构原型**，不执行宏展开、完整静态类型推导、trait/接口方法解析、跨编译单元绑定或指针别名分析。**严禁**宣称其为语义等价自动编译器或无损反编译器。
2. **四层能力与统一证据格单调性（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）**：
   - **Tier 0（确定性精确提升）**：纯值域确定性子集 + 生产级前端 + `0` 未闭合洞 + `giftc check` 与 Wall 2（`{syn, sha2}` 纯 SHA-256、`GFC1 v2` 22 操作码、目标派生栈界 `<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`，无硬编码全局栈红线与任意 LOC 上限）核验 $\to$ `Proven`（Zone A 最低准入底线，允许 `--release`）。
   - **Tier 1（类型引导保守提升）**：生成 P-1 `.gift` 骨架 + 显式 `decide("LIFT-HOLE ...")` 洞 $\to$ `Draft`（**全区强制阻断 `--release` 与 `giftc evidence-gate`**）。
   - **Tier 2（AI 迭代合成 + 双轨影子对拍）**：旧实现 vs Gift/Rust-0 候选在影子语料上对拍（`ExactMatch` / `StaticDefectCatch` / `BehavioralDivergence`）$\to$ `Dst`（Zone B 最低准入底线；**严禁将有限语料 100% 通过率伪升为 `Proven`**，违者报 `E-VER-PROOF-LAUNDERING`，均登记于唯一诊断注册表 `docs/spec/ref/diagnostics.json`）。
   - **Tier 3（永久 Zone C FFI 不可提升区）**：`asm!`、自定义分配器、UB 依赖 C/C++、C-ABI 原生扩展、动态 `eval`/元类 $\to$ `Guarded`（Zone C 最低准入底线；保留薄原语言实现，仅生成 `port` 契约、`Untrusted<T>` 边界校验与 `FfiErrorCode` 防火墙垫片）。
3. **不可自动证明边界**：受 Rice 定理、C/C++ 未定义行为（UB）、IEEE-754 浮点非结合性及外部并发/网络副作用限制，影子对拍仅具备**反驳完备性**（捕获任意 `BehavioralDivergence` 即证不等价），绝不构成全输入空间等价证明。
4. **不可信仓库零代码执行安全契约（CWE-22 / `O_NOFOLLOW` / DoS）**：
   - 严禁执行目标仓库的 `build.rs`、过程宏、`setup.py`、`postinstall` 或任意外部构建脚本。
   - 严格拒绝含 `..`、`\`、`\0`、前导 `/` 或驱动器前缀的路径；跳过符号链接与非普通文件；遵守默认资源配额（最大目录深度 `32` 层、单文件 `4 MiB`、仓库总字节 `256 MiB`、最多 `50,000` 文件、前 `8 KiB` 二进制嗅探）。

### 2.1 迁移工程硬红线（`WS-39..WS-43`，纳入 `WS-01..WS-43`）
- **`WS-39` 与 `L7`（永恒语义命名卫生棘轮）**：提升产出的 `.gift` 文件、测试固件与锁文件条目严禁新增 `v27_`/`v28_`/`p1_`/`v1_`/`gate\d+`/`omega` 或版本/波次前后缀（由 [`ARCHITECTURE_STANDARD.md`](../../../docs/architecture/ARCHITECTURE_STANDARD.md) 第 13–14 节与 `scripts/check_ssot.py` `Check 27–28` 机械拦截）。
- **`WS-40`（测试分层 SLA）**：离线分诊脚本（`scripts/triage_lift_holes.py`）与快速静态门禁（`just check`）须保持秒级反馈；重型 `rustc` 编译对拍、大语料影子测试与 fuzzer 隔离至 `#[ignore = "slow: ..."]` 与完整流水线 `just verify`。
- **`WS-41`（工作区 MSRV 与零编译告警）**：迁移产出的 Rust-0 候选及对拍测试须使用根 `Cargo.toml` 声明的工作区 MSRV，并与 `rust-toolchain.toml` 固定版本保持一致；宿主 CI 须通过 `just verify`（含 `cargo clippy --workspace --all-targets --locked -- -D warnings` 零告警）。
- **`WS-42`（容器与 CI 低资源构建预算）**：受限宿主机/CI 运行 `giftc` 或 Rust 影子对拍时须隔离 `CARGO_TARGET_DIR`、保持 `debug = 0` 与 `CARGO_INCREMENTAL=0` 并采用单线程安全跑法（`CARGO_BUILD_JOBS=1 RUST_TEST_THREADS=1` 配合 `just verify`）；离线沙盒内严禁调用 `cargo`/`rustc`/`lean`/`lake`，Python 脚本强制 `PYTHONDONTWRITEBYTECODE=1`。
- **`WS-43`（零垃圾测试与零表演式门禁铁律）**：严禁空断言、盲 `.is_err()`/纯 `.contains()` 影子语料、橡皮图章门禁或未实效占位证明；每个差分用例必须验证可证伪的输入/输出等价性或规范缺陷捕获。

## 3. 五大跨语言迁移 CLI 工作流

> 注意：在禁止运行 `cargo`/`rustc`/`lean`/`lake` 的受限环境中，仅可运行本技能自带的纯 Python 离线工具（`scripts/triage_lift_holes.py`）与静态检查，并在汇报中如实声明 `giftc` 命令仅作为本地复现指引而未实机执行。

### 3.1 阶段 1：离线扫描与保守骨架提升（`lift-repo`）
```bash
giftc lift-repo <repo_dir> --out <lifted_dir> --json
```
- 产出 Zone A/B/C 迁移就绪度画像（`0..=10000` bps 定点数）、保守 P-1 `.gift` 骨架、`gift-lift.lock.json` 与双向 SourceMap（`GFTSPAN2`）。
- 所有超出当前前端可判定范围的构造必须显式保留为 `decide("LIFT-HOLE <reason>")`，严禁静默丢弃（详见 `references/rosetta-lift-patterns.md`）。

### 3.2 阶段 2：空洞分诊与分批收敛（`holes-triage` + 本技能 Python 脚本）
使用本技能提供的零依赖离线分诊脚本扫描提升目录或锁文件：
```bash
PYTHONDONTWRITEBYTECODE=1 python3 .agents/skills/gift-polyglot-migration/scripts/triage_lift_holes.py \
  <lifted_dir_or_lock_json> --batch-size 10 --format markdown
```
如需在具备 `giftc` 二进制的环境执行编译器内置排序：
```bash
giftc holes-triage <holes_json> --top 20 --json
```
**分批收敛闭环纪律**：
1. **Batch 1（Zone A 纯核心优先）**：先闭合无副作用的纯领域算法、不变量与状态机空洞，满足目标派生栈界（`<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]`），最快达到 `Proven` 基线。
2. **Batch 2（Zone B 效应与编排边界）**：收敛 `port` 签名、`within d` 超时、`Outcome<T, E>` 恢复格与显式错误传播，闭合后进入双轨影子对拍（`Dst`）。
3. **Batch 3（Zone C 永久隔离确认）**：将 `unsafe`/FFI/`asm!`/动态反射显式定界为 `port` + `Untrusted<T>` + `FfiErrorCode` 垫片并登记至 TCB 清单（`Guarded`），不强行提升。
4. 每闭合一个批次，必须对照 `ADR-072`/`ADR-074` 与 `references/rosetta-lift-patterns.md` 检查是否违反 P-1 `22 keywords` 零重载约束及 `TRAP-1..7`（禁 `;`/`/*`/`@`/`?.`、禁 `let`/`var`/`if`/`while`/`return`/`as`、禁 `-> T ! E`/`x := e`/`x => e`/`round(x)`/`fn = Expr`；和类型用 `type E = | A(Int) | B`，绑定用 `bind x = expr`）。

### 3.3 阶段 3：双轨影子差分对拍（`compare-repo`）
按 `assets/shadow-corpus.schema.json` 构造差分语料 JSON（含 `project_name`、`cases`、`metrics`），执行：
```bash
giftc compare-repo <corpus_json> --json
```
- 核对三分类结果：`ExactMatch`、`StaticDefectCatch`（7 类规范缺陷）与 `BehavioralDivergence`。
- 只要 `behavioral_divergences > 0`，`verdict_pass` 必为 `false`，必须回退排查，严禁人工覆盖为通过。

### 3.4 阶段 4：跨层堆栈与火焰图回映（`remap-trace`）
当生成的 Rust-0 产物在测试或灰度中产出堆栈或火焰图时，使用双向 SourceMap（`GFTSPAN2`）还原 `.gift` 源码位置：
```bash
giftc remap-trace --map <sourcemap.json> <trace_file>
giftc remap-trace --map <sourcemap.json> --flamegraph <folded_stacks.txt>
```

### 3.5 阶段 5：上游演进三路同步（`sync-upstream`）
上游原仓合入新提交后，按 `GiftLiftLockfile`（`rel_path`/`symbol`/`upstream_ast_hash`/`base_gift_hash`/`resolved_holes`）执行符号级三路合并：
```bash
giftc sync-upstream <sync_manifest_json> --out-lock <gift-lift.lock.json> --json
```
- 上游与本地同时变更的符号必触发 `E-SYNC-CONFLICT`，自动降级为 `Draft` 并吊销旧有 `Proven`/`Dst` 认证；必须重新进入阶段 2–3 收敛并通过 `giftc evidence-gate` 重新核验。

## 4. 随附资源索引

- **离线空洞分诊脚本**：`scripts/triage_lift_holes.py`（纯 Python 标准库，支持 `.gift` 目录与真实 `GiftLiftLockfile` JSON，按 Zone A/B/C 与文件聚合输出 JSON/Markdown 收敛批次）。
- **五语言等价映射与防静默丢弃清单**：`references/rosetta-lift-patterns.md`。
- **影子差分语料 Schema**：`assets/shadow-corpus.schema.json`。

## Gotchas

- **锁文件真实字段**：`gift-lift.lock.json` 由 `GiftLiftLockfile` / `LiftLockSymbol` 序列化，键为 `rel_path::symbol`，字段为 `rel_path`、`symbol`、`upstream_ast_hash`、`base_gift_hash`、`resolved_holes`；切勿假设不存在的 `honesty_label` 或 `gift_path` 字段。
- **单行注释误报**：扫描 `.gift` 源码时必须先剥离字符串字面量外的 `//` 注释，避免注释示例中的 `decide("LIFT-HOLE ...")` 污染待收敛批次。
- **词边界分区分类**：Zone B/C 信号词（如 `ub`/`io`/`db`）必须使用 `\b` 词边界正则匹配，避免 `public`/`function`/`feedback` 产生误判。
- **Stage 4 事故空洞**：运行态 `giftc feedback-ingest` 回写的 `decide("INCIDENT-...")` 同样将模块锁定为 `Draft`，必须与 `LIFT-HOLE` 一并分诊收敛。
- **命名卫生与零垃圾对拍（`WS-39` / `WS-43`）**：禁止为提升模块或对拍测试添加 `v27_`/`v28_`/`p1_`/`gate\d+`/`omega` 前缀，禁止空断言或形式化过关语料。
- **禁止执行编译与证明工具（`WS-42`）**：在受限沙盒中严禁调用 `cargo`、`rustc`、`lean`、`lake` 或目标仓库中的任何构建脚本；运行 Python 脚本强制前缀 `PYTHONDONTWRITEBYTECODE=1`，宿主验证统一通过 `just check` / `just verify`。
