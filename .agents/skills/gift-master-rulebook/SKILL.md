---
name: gift-master-rulebook
description: 加载 Gift 单一代码库全域规则总册（SPEC-RULEBOOK-01，7 大规则域 45 条强制规则）、零延期执行铁律（Zero-Deferral Execution Law）与强制预检门禁。凡在仓库内执行任何跨模块设计、实现、重构、审计、测试、形式化证明或发布任务前必须加载本技能。
---

# Gift 全域规则总册与执行铁律（`SPEC-RULEBOOK-01`）

本技能将权威规范 [`docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md`](../../../docs/spec/MASTER_RULEBOOK_AND_ENFORCEMENT_MATRIX.md)（`SPEC-RULEBOOK-01`）的 **7 大规则域、45 条强制规则**、**零延期执行铁律**与**强制预检门禁**收口为代理执行前的唯一零歧义行为准则。

## 1. 零延期执行铁律（Zero-Deferral Execution Law）

- **严禁以未来路线图掩盖未完成项**：任何经审计确认的缺陷、缺失契约、断链、测试弱断言或卫生违规，**MUST NOT** 以“后续版本再做”“未来路线图跟踪”或“暂时跳过”为借口延期隐藏。
- **穷举清单与并发闭合**：开始变更前必须先穷举完整、逐项可核验的工作清单；按严格不重叠的文件边界并发执行各子任务，随后串行整合落盘并执行全量门禁验真。
- **诚实切线边界**：仅允许将 `SPEC-RULEBOOK-01` 明确冻结为 `0.2.0` 运行时落地的生产运行期控制器（`R-SYSIR-01..06`）标注为版本边界；所有 `0.1.0` 静态与编译期强控项必须当场闭环。

## 2. 强制预检门禁与零禁用模式红线

每次代码、规范或治理变更完成后，**MUST** 运行统一预检入口并确保全量通过（`0` 失败、`0` 字节码碎片）：

```bash
PYTHONDONTWRITEBYTECODE=1 python3 scripts/preflight.py --all
```

全仓严格执行以下**零禁用模式红线**：

- **非确定性与线性查找禁用**：Zone A/B 源码与生成物严禁 `HashMap`、`HashSet`、`RandomState`（统一使用 `DetIndexMap`/`BoundedSet`）；严禁热路径 `.iter().find(` 线性扫描反模式。
- **不安全与未完成占位禁用**：全核心工作区维持 `#![forbid(unsafe_code)]`，严禁 `unsafe`、`todo!()`、`unimplemented!()`、`unwrap()`、`expect()`、`panic!`。
- **编年史遗留命名禁用**：严禁 `wave_*_cmds.rs`、`world_apex_cmds.rs` 与 `crates/*/tests/` 下的 `gate[0-9]+_*.rs`（`gateNN_*`）。
- **隐私路径、禁用措辞与碎片禁用**：严禁任何本机盘符或宿主机绝对路径泄露（`check_ssot.py` Check 5）、严禁夸张或营销禁用词（`check_ssot.py` Check 6）、严禁遗留旧仓库 URL（Check 15c）与 `.github/work-tracking-contract.json` / `scripts/__pycache__/*.pyc` 碎片（Check 15d）。

## 3. 七大规则域 45 条强制规则（`SPEC-RULEBOOK-01`）

### 3.1 表层文法与词法规则（`R-SURF-01..08`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-SURF-01`** | **22 词零重载词表（`16+4+2`）**：16 全局保留词 + 4 上下文词（`by`/`within`/`round`/`in`）+ 2 循环词（`break`/`continue`），9 项冗余词清零；标识符纯 ASCII，前导 `_` 私有。 | `docs/spec/ref/tokens.json`；`v27_unified_lexer.rs` |
| **`R-SURF-02`** | **四类禁用记号清零**：硬拒止 `;`、`/*`、`@`、`?.`（仅允许 `//`/`///`/`//!` 行注释）。 | `v27_unified_lexer.rs`；`tokens.json` |
| **`R-SURF-03`** | **Trojan Source Bidi 零宽容**：源码任意位置禁 CVE-2021-42574 双向控制符，命中即报 `E-LEX-BIDI-CONTROL` / `E-LEX-BIDI`。 | `v27_unified_lexer.rs`；`p1_evolution_doctest_unicode.rs` |
| **`R-SURF-04`** | **禁链式比较运算符**：`==`/`!=`/`<`/`<=`/`>`/`>=` 严格非结合，禁 `a < b < c`。 | `v27_unified_cst.rs` |
| **`R-SURF-05`** | **Zone A/B 禁二进制浮点字面量**：仅允许十进制 `DecLit`/`SciLit` + `round(...)`；IEEE-754 仅限 Zone C `std.float.TotalF64`；时长后缀固定 `ns\|us\|ms\|s\|min\|h`。 | `v27_unified_lexer.rs`；`v27_unified_cst.rs` |
| **`R-SURF-06`** | **闭合 LL(1) 零冲突文法**：零 FIRST/FIRST 与零 FIRST/FOLLOW 冲突，`FE-02` 无分号续行确定性裁决。 | `docs/spec/ref/grammar.ebnf`；`scripts/check_ll1_grammar.py` |
| **`R-SURF-07`** | **输入字节硬上限（`16 MiB`）**：词法上限 `MAX_LEX_INPUT_BYTES = 16 MiB`（CLI 常规文件 `4 MiB`，LSP 单帧 `16 MiB`），超限失效封闭。 | `v27_unified_lexer.rs`；`crates/gift-cli/src/lib.rs` |
| **`R-SURF-08`** | **嵌套深度上限（`128`）与 0-panic 恢复**：`MAX_PARSE_DEPTH = 128`，畸形源码收敛至 `ErrorNode` 且含 `ErrorNode` 严禁进入代码生成。 | `v27_unified_cst.rs` |

### 3.2 内核类型、内存与 Wall 2 TCB 规则（`R-WALL2-01..08`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-WALL2-01`** | **全内核 `#![forbid(unsafe_code)]`**：核心 crate 与 Zone A/B Rust-0 产物禁用 `unsafe`、裸指针、`union`、`extern "C"`；外部互操作唯一收口至 Zone C `port`。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **`R-WALL2-02`** | **独立最小 3 依赖 TCB**：`crates/gift-verifier/Cargo.toml` 严格限定仅引入 `{syn, sha2, blake3}`，严禁外围依赖进入核验边界。 | `crates/gift-verifier/Cargo.toml` |
| **`R-WALL2-03`** | **`giftc build` 强制过 Wall 2**：写出 Rust-0 前必经 `verify_wall2_bundle` 四道复验，任一违规即阻断且无跳过开关。 | `crates/gift-cli/src/cmd/core_cmds.rs`；`gift-verifier` |
| **`R-WALL2-04`** | **禁 `while`/`loop` 与调用递归环**：仅允许静态有界 `for`；自由函数与 `impl` 方法合并调用图必须严格无环。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **`R-WALL2-05`** | **禁 `HashMap`/宏/`'a`/`dyn` 与裸索引**：静拒非确定性哈希集合、自定义宏、显式生命周期、`dyn Trait`、裸下标 `arr[i]` 与 `unwrap`/`expect`/`panic!`。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **`R-WALL2-06`** | **Zone A 静态栈顶 `16 KiB` 硬封顶**：按 `-O0` 最坏调用路径累加栈帧，强制 `CORE_M0_MAX_STACK_BYTES = 16 KiB` 并饱和展开定长数组。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **`R-WALL2-07`** | **未知外部类型失效封闭**：严禁将未知外部/导入类型静默计为 `0` 字节，一律硬拒绝并报 `E-W2-UNKNOWN-TYPE-SIZE`。 | `crates/gift-verifier/src/rust0_ast_verifier.rs` |
| **`R-WALL2-08`** | **燃料有界停机与证据格单调交汇**：执行与求解受 `wcf_upper`/`FuelBudget` 硬截断；证据按 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 下确界聚合，阻断 `E-VER-PROOF-LAUNDERING`。 | `crates/gift-vm/src/`；`crates/gift-verifier/src/gfc1_cert.rs` |

### 3.3 全生命周期单源工程强控规则（`R-SYSIR-01..06`）

> 状态约定：以下 6 条规则均为 **`0.1.0` 静态强控 / `0.2.0` 运行时落地**。

| 规则编号 | 强制要求与覆盖平面 | 强控落点 |
| :--- | :--- | :--- |
| **`R-SYSIR-01`** | **唯一 `SystemSpecIR` 单源投影**：10 大生命周期平面统一投影自单一 `SystemSpecIR`，禁止平行无校验配置副本。 | `crates/gift-v1-frontend/`；`crates/gift-ops/src/` |
| **`R-SYSIR-02`** | **逻辑、`port` 契约与持久化演化（平面 1–3）**：纯领域不变式、`port` 边界闭合；持久化演化强制显式线缆标签、单调墓碑与双向模式透镜校验。 | `giftc check` / `giftc bindgen`；`gift-runtime-ledger` |
| **`R-SYSIR-03`** | **IFC 污点、四态恢复代数与韧性预算（平面 4–5）**：`Secret`/`Untrusted` 乘积格阻断越权；`Ok ⊑ Fail ⊑ Cancel ⊑ Halt` 禁对 `Cancel`/`Halt` 自动重试；外部调用须绑定 `within d`。 | `gift-security`；`tests/ui/fail/reject_non_idempotent_retry.gift` |
| **`R-SYSIR-04`** | **可观测性基数上界与轨迹传播（平面 6）**：静拒高基数无界指标标签；`PersistedCps` 挂起/恢复帧强制携带 `GFCP` 24B W3C TraceContext。 | `gift-ops`；`tests/ui/fail/reject_metric_cardinality.gift` |
| **`R-SYSIR-05`** | **部署 SLO 配额与真实 `[dependencies]` 供应链（平面 7–8）**：核验 `16 KiB` 栈顶与 `< 16 KiB` Wasm 体积；真实 `gift.toml`/`gift.lock` v2、PubGrub 解析与 Zero-RCE 沙箱。 | `verify_pkg_cmds.rs`（`pkg-resolve`）；`gift-ops` |
| **`R-SYSIR-06`** | **`HostPortAdapter` 装配根与确定性重放（平面 9–10）**：`compose-root` 一一闭合 `port` 生成 `.gift-build/Cargo.toml` 与 `host_bind.rs`；`replay` 与 `emit-targets` 驱动 `GFTREC01` 与多目标投影。 | `composition_root_gen.rs`；`projection_replay_cmds.rs` |

### 3.4 二进制线格式、错误码与 CLI 契约规则（`R-WIRE-01..05`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-WIRE-01`** | **9 种核心线格式魔数冻结**：限定 `GFC1`、`GFI1`、`GFTSPAN1`、`GFCBOR1\0`、`GFTREC01`、`GFCP`、`GFTAGL01`、`GFVM1`、`GFCAS2`，禁未登记私有二进制格式。 | `docs/spec/ref/wire_formats.schema.json`；`gift-codec` |
| **`R-WIRE-02`** | **解码 DoS 与规范唯一编码红线**：强制字节上限（如 `MAX_GFC1_BYTES = 16 MiB`）、有界嵌套与规范唯一序列化，异常一律失效封闭拒绝。 | `gift-codec`；`gfc1_cert.rs`；`wire_codecs.rs` |
| **`R-WIRE-03`** | **统一 `diagnostics.json` 真源**：所有错误码须带域前缀（`E-LEX-*`/`E-SYN-*`/`E-TYP-*`/`E-EFF-*`/`E-VER-*`/`E-W2-*`/`E-REC-*`/`E-LIFT-*`），禁未登记裸字符串诊断。 | `docs/spec/ref/diagnostics.json`；`p1_diagnostic_repair_engine.rs` |
| **`R-WIRE-04`** | **`giftc explain <CODE>` 离线解释契约**：离线确定性检索 `diagnostics.json` 输出成因、规则与改写示例；未知码返回非零退出码。 | `crates/gift-cli/`；`diagnostics.json` |
| **`R-WIRE-05`** | **退出码契约**：`giftc` 为 `0`（成功）/ `1`（业务或门禁失败）/ `2`（CLI 语法或 `stdout` 失败）；`gift-verifier` 为 `0` / `2` / `10`（AST 违规）/ `11`（`GFC1 v2` 失败）/ `12`（I/O 失败）。 | `crates/gift-cli/src/main.rs`；`crates/gift-verifier/src/main.rs` |

### 3.5 专业测试与基准门禁规则（`R-TEST-01..06`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-TEST-01`** | **禁纯 `.contains()` 代码生成断言**：代码生成测试必须经 `syn` AST 结构解析、Wall 2 核验或 `gift-vm`/活体 `rustc` 语义执行验证。 | `crates/gift-cli/tests/integration/` |
| **`R-TEST-02`** | **禁盲 `.is_err()` 负向断言**：负向测试必须精确匹配目标错误码或具体错误变体，防止前置崩溃掩盖真实拦截。 | `crates/*/src/`；`crates/gift-cli/tests/integration/` |
| **`R-TEST-03`** | **18 项负例 `//~ ERROR` 指令驱动校验**：`tests/ui/fail/` 下全部 `18` 份负向固件携带显式错误码断言，并与纯正向 `examples/` 严格物理隔离。 | `tests/ui/fail/`；`check_ssot.py`（Check 10） |
| **`R-TEST-04`** | **底层高危 crate 内联对抗单测**：`gift-verifier`、`gift-vm`、`gift-codec`、`gift-numerics` 保留内联对抗单测，配合 `mutation-gate` 维持 `>= 85%` 击杀率目标。 | 四大核心 crate `src/` |
| **`R-TEST-05`** | **真实编译器驱动基准**：`giftc perf`、`nostd-check`、`cross-crate` 必须驱动真实编译管线与活体 `rustc -O3 -D warnings`，禁估算伪基准。 | `audit_ops_cmds.rs`；`tests/conformance/crucible/` |
| **`R-TEST-06`** | **`scripts/preflight.py` 单一薄预检入口**：离线静态预检统一收口至 `scripts/preflight.py`；历史 `check_50dim_completeness_matrix.py` 与 `check_language_completeness_matrix.py` 正式废弃。 | [`scripts/preflight.py`](../../../scripts/preflight.py) |

### 3.6 形式化证明与反编译器诚实边界规则（`R-FORMAL-01..06`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-FORMAL-01`** | **67 模块 / 1,794 定理全量闭环**：`proofs/lean4/` 维护 `Gift01`–`Gift67`，全局强制 `autoImplicit = false`、`relaxedAutoImplicit = false`、`warningAsError = true`。 | `proofs/lean4/Gift.lean`；`lakefile.toml` |
| **`R-FORMAL-02`** | **零逃逸与三公理白名单**：`0 sorry`、`0 admit`、`0 partial`、`0 unsafe`、`0` 自定义 `axiom`，公理严格限定 `{propext, Classical.choice, Quot.sound}`。 | `scripts/verify_lean_zero_sorry.sh`；`AxiomCheck.lean` |
| **`R-FORMAL-03`** | **7 域严格无环 DAG**：`proofs/lean4/Gift/` 七大验证域跨域导入 0 强连通环（Tarjan 算法检测）。 | `check_ssot.py`（Check 14 Part A） |
| **`R-FORMAL-04`** | **`AxiomCheck` 声明数下限防空跑**：内置 `minCheckedDeclarations = 1700` 下限守卫，低于阈值强制返回退出码 `1`。 | `proofs/lean4/Audit/AxiomCheck.lean` |
| **`R-FORMAL-05`** | **抽象元理论 vs 端到端认证编译诚实界限**：`Gift01`–`Gift67` 证明抽象元理论模型可靠性，不宣称对 Rust 源码的 CompCert 式端到端提取；实现层靠 Wall 2 与 3 引擎对拍保障。 | `HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md` |
| **`R-FORMAL-06`** | **反编译器 Tier 0–3 矩阵与 CWE-22/DoS 上限**：Tier 0（`Proven`）/ Tier 1（`UnverifiedHole` 阻断 `--release`）/ Tier 2（`Dst` 禁伪升 `Proven`）/ Tier 3（Zone C `Trust`）；`O_NOFOLLOW` + CWE-22 拒止 + 最大深度 `32` / 单文件 `4 MiB` / 总字节 `256 MiB` / `50,000` 文件 / 前 `8 KiB` 二进制嗅探。 | `SEMANTIC_LIFTER_BOUNDARY_SPEC.md`；`p1_repo_lifter_scanner.rs` |

### 3.7 开源治理与工程卫生规则（`R-OSS-01..06`）

| 规则编号 | 强制要求与冻结数值 | 强控落点 |
| :--- | :--- | :--- |
| **`R-OSS-01`** | **`0.1.0` 单一工作区版本真源**：根 `Cargo.toml` `[workspace.package].version = "0.1.0"` 由全部 11 个活跃 crate 继承，与 `BOUNDARY_MANIFEST.json` 严格一一匹配。 | `Cargo.toml`；`BOUNDARY_MANIFEST.json`；Check 1–2 |
| **`R-OSS-02`** | **`gift-lang/gift` 单一仓库身份**：全仓唯一公开身份 `https://github.com/gift-lang/gift`，清零一切遗留仓库链接。 | `Cargo.toml`；Check 15c |
| **`R-OSS-03`** | **`MPL-2.0` 全仓单一许可证一致**：根工作区、11 个 crate、`LICENSE`、`NOTICE` 与 `CITATION.cff` 统一声明 `MPL-2.0`。 | `Cargo.toml`；`LICENSE`；`NOTICE`；`CITATION.cff` |
| **`R-OSS-04`** | **中英双语入口、零断链与零孤儿可达**：根目录与法律文件保持英文；`docs/` 采用正式简体中文，全部活跃文档从 `docs/README.md` 零孤儿可达且零断链。 | `docs/README.md`；Check 3、Check 7、Check 14 Part B |
| **`R-OSS-05`** | **源码纯英文注释、纯 ASCII 路径与 100% `@spec(...)`**：Rust/Lean 源码纯英文技术注释，全仓纯 ASCII 路径，`crates/*/src/**/*.rs` 100% 携带 `@spec(...)`，无平铺散落且 `main.rs <= 400` 行。 | Check 8、Check 9、Check 11、Check 13 |
| **`R-OSS-06`** | **Check 15 零残留与学术措辞门禁**：零 `wave_*_cmds.rs` / `world_apex_cmds.rs` / `gate[0-9]+_*.rs`、零本机路径泄露、零禁用营销措辞、零 `work-tracking-contract.json` 与 `__pycache__/*.pyc` 碎片。 | [`scripts/check_ssot.py`](../../../scripts/check_ssot.py)（Check 5、6、15） |
