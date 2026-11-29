---
id: SPEC-CONST-00
spec_id: SPEC-CONST-00
title: Gift 语言宪法与冻结数值总账
version: v3.3 (P-1 Zero-Overload 22-Keyword Knee, Wall 2 Hard Boundary & 4-Layer SSOT)
status: frozen
canonical_owner: docs/spec/00_CONSTITUTION_AND_NUMBERS.md
cell: I1-I5->O1-O4/All
discipline: Meta/Foundations
axis: Constitutional-SSOT
owns_goals: []
covers_goals: []
---

# Gift 语言宪法与冻结数值总账（SPEC-CONST-00）

本文档为 Gift 语言的唯一宪政级规范文件，确立工程元原则、M0 封闭控制边界、**P-1 零重载 22 关键字自举拐点**（`16` 全局 + `4` 上下文 + `2` 循环作用域，`150` 条 0 冲突 LL(1) 产生式；主锚定于 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)，并完整吸收已归档历史前驱 `ADR-071` 的全部 8 项 Class A LL(1) 与健全性修复，彻底消除顶层 `unit`/`decide` 语义重载并永久排除 9 项冗余关键字）、选择性控制 8 轴第一性原理全局目标向量（`O1`–`O8`）、大一统商纤维截面定理与全仓决策三条第一性元判断律、Thin 3-View + 仓内确定性投影信息架构、4 阶段闭环研发管线、四级证据格交汇律、4 跳 × 4 公理证明总纲索引及冻结主数值总账。除机器可读清单（如根目录 [`Cargo.toml`](../../Cargo.toml)、[`tokens.json`](./ref/tokens.json)、[`stdlib.sig`](./ref/stdlib.sig)、[`grammar.ebnf`](./ref/grammar.ebnf)、[`diagnostics.json`](./ref/diagnostics.json)、[`wire_formats.schema.json`](./ref/wire_formats.schema.json) 及 Lake 工程配置）外，本文档在所有文档规范中具有最高裁决优先级；其余规范文档不得复写本总账数值或硬编码易失统计计数，而应当通过相对链接引用本文档与确定性自动实测快照 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)。

## 1. 工程元原则与核心封闭边界

### 1.1 认知权与规范权分离

- **编译核零外部推理依赖**：大语言模型（LLM）与各类启发式认知代理仅作为编译器外部的用户或源码生成方运行，不得进入确定性编译热路径、类型推导、语义规约或可信计算基（TCB）。
- **确定性规范主权**：语言的合法性、等价性与安全性质的最终裁决权唯一归属于形式化语法、确定性静态分析与验证内核，以及经显式门控审查的人类工程主权。

### 1.2 P-1 零重载 22 关键字自举拐点（`16+4+2`）、`150` LL(1) 产生式与 `ADR-074` `TRAP-1..7`

- **选择性控制（Selective Control，人只控制必要意图）与三区物理边界**：人类仅显式声明必要意图（领域数据与实体、状态不变式 `always`/`keep`/`never`、物理量纲与货币 `unit`、安全污点与 `port` 外部边界及显式 `decide("...")` 空洞），编译器自动吸收机械细节（MVS-2A 内存与所有权推断、零 `'a` 生命周期、无染色并发、持久 CPS 降级、位宽合成与 Zone C 生态委托），并严格隔离三区物理与证据边界：

| 执行分区 | Rust 2024 目标层级（3-Zone Target Hierarchy） | 核心职责 | 强制最低证据等级 | 运行期与安全属性 |
| :--- | :--- | :--- | :---: | :--- |
| **Zone A（`core_m0`）** | **`Rust-0`**（Tier-0 可验证确定性子集） | 纯全停机确定性领域核（`unit`、`always`/`keep`/`never`） | `Proven` | `#![no_std]`、`#![forbid(unsafe_code)]`、0 堆分配、0 panic、0 无界循环/递归、0 运行期证明开销、目标派生静态栈界（`<= target.thread_stack_bytes / 4`） |
| **Zone B（`dist_m2`）** | **Safe Std/Async Rust 2024**（安全标准库与受控异步/状态机子集） | 有状态编排、代数效应、Saga、持久 CPS 与超时恢复 | `Dst` | `#![forbid(unsafe_code)]`、无染色 `PersistedCps<S>` 降级、确定性仿真（`GFTREC01`）、幂等恢复（四态 `Outcome<T, E>` 格） |
| **Zone C（`app_host`）** | **Full Host Rust 2024 + FFI**（完整宿主生态与受控 FFI 边界） | 外部宿主 FFI、HTTP/SQL/KMS 适配器（`port`）与显式 `TotalF64` | `Guarded` | 类型化 `HostPortAdapter`、`Untrusted<T>`（`IngressTainted<T>` → `VerifiedIngress<T>`）、`panic = "unwind"` 恐慌防火墙与零污染隔离 |

- **`Rust-0` 词源与五零内核语义（Etymology of `Rust-0`）**：`Rust-0` 命名源于 **Rust 2024 的 Tier-0（零级）可验证确定性受限子集**（精确白名单与黑名单见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)），其中后缀 **`-0`** 显式锚定五项不可退让的“零”硬不变量：
  1. **`0 unsafe`**：强制 `#![forbid(unsafe_code)]`，禁用裸指针、`extern "C"`、`union` 与非受控不安全块；
  2. **`0 heap alloc`（零堆分配）**：`#![no_std]` 零动态堆分配，仅允许栈上值语义与定界零分配容器（`DetIndexMap`/`BoundedSet`/`BoundedVec`/`BoundedStr`）；
  3. **`0 panic`（零恐慌/全函数）**：禁绝 `panic!`、`unwrap`/`expect` 与裸下标 `arr[i]`（经证明的区间索引统一经 `core_m0::verified_index` 擦除），溢出统一使用显式受检/饱和算术；
  4. **`0 unbounded loops`（零无界循环）**：禁用 `while`/`loop` 与任意直接/间接/方法递归环，仅允许静态有界 `for` 与无环调用图，保证全停机性与静态栈界可判定；
  5. **`0 runtime proof overhead`（零运行期证明开销）**：`always`/`keep`/`never` 不变式、`old(...)` 状态快照与物理量纲 `unit` 均在编译期经 SMT 与独立 Wall 2 `GFC1 v2` 证书静态核验并完全擦除，不在 Release 目标码中引入运行期证明检查开销。
- **三区 Rust 2024 目标层级隔离律**：Zone A（`Rust-0`）$\subset$ Zone B（`Safe Std/Async Rust 2024`）$\subset$ Zone C（`Full Host Rust 2024 + FFI`）构成严格单向包含与依赖隔离层级；`core_m0` 与 `dist_m2` 严禁反向依赖 Zone C 宿主生态（如 `tokio`/`sqlx`/`libc`），跨区调用必须经显式 `port` 契约并按四级证据格下确界交运算（$\sqcap$）单调核算证据等级。

- **P-1 零重载 22 关键字自举拐点（`16 + 4 + 2 = 22`）与 `150` 条闭合 LL(1) 产生式**：表层文法（[`tokens.json`](./ref/tokens.json) 与 [`grammar.ebnf`](./ref/grammar.ebnf)）以 **0 LL(1) 冲突**、**`150` 条闭合 LL(1) 产生式**、**`73` 个唯一终结符**及 **22 个关键字（`16 + 4 + 2`）** 锁定自举帕累托拐点，并受 `MAX_PARSE_DEPTH = 128` 与 `16 MiB` 有界输入上限保护：
  1. **16 个全局保留关键字**：`always`、`keep`、`never`、`when`、`else`、`check`、`match`、`for`、`port`、`bind`、`type`、`unit`、`fn`、`decide`、`true`、`false`；
  2. **4 个上下文关键字（Contextual Keywords）**：`by`、`within`、`round`、`in`（仅在对应句法子句上下文识别，不占用全局标识符命名空间）；
  3. **2 个循环作用域控制词（Loop-Domain Keywords）**：`break`、`continue`（类型为 `Never` $\bot$，仅限有界 `for` 循环体内）。
- **P-1 严格零重载分工与 9 项冗余关键字永久清零**：
  - `type` 独占数据结构（积类型记录、和类型 ADT 与有状态领域实体）；`unit` 严格限定编译期可消去的物理量纲（$\mathbb{Z}^k$）与 ISO-4217 货币单位；`fn` 独占顶层函数、实体方法与 `port` 操作签名；`decide("reason")` 严格限定表达式级未决类型化空洞（`DecideHole`），彻底消除历史方案中 `unit`/`decide` 一词多义的认知与解析重载；
  - 永久保持 **零 `pub` / `let` / `var` / `if` / `while` / `decreases` / `with_lease` / `return` / `as`**（模块私有由前导 `_` 表达，不可变绑定与状态跃迁由 `=`/`bind` 与严格 `LValue` 限定的 `<-`/`+=`/`-=` 表达，条件由 `when`/`else` 与 `check ... else` 表达，有界循环由 `for pat in xs` 与 `for cond by rank` 表达，线性租约由库级 `std.sync.with_lease` 表达，早退由后缀 `?` 与 `Never` $\bot$ 表达，模块导入与类型转换拒绝通配与隐式 `as`）。
- **保留全部 8 项 Class A LL(1) 与健全性修复**：标识符限定为纯 ASCII（`UpperIdent`、`LowerIdent` 以及模块私有前导下划线 `_UpperIdent`、`_LowerIdent`）；Zone A/B 严格禁绝原始二进制浮点字面量，统一使用精确十进制 `DecLit`、`SciLit` 及进制整数（`HexLit`、`BinLit`、`OctLit`），时长字面量 `DurationLit` 固定采用 `ns|us|ms|s|min|h`（以 `min` 规避与 SI 米制 `m` 的冲突）；词法/CST 层物理禁绝 `;`、`/* */`、`@`、`?.`、Trojan Source Bidi 控制字符与无括号链式比较，采用唯一 `{ ... }` 块定界、`Type(..base, f: v)` 记录更新、纯值方法配严格 `LValue` 限定的 `<-`/`+=`/`-=` 状态跃迁。
- **`ADR-074` 永久否决伪优雅陷阱索引（`TRAP-1..7`）**：依据 [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md) §3，以下 7 项违背 Priority-1 硬约束或导致人/AI/LSP 三方帕累托退化的语法糖永久禁止引入：
  - **`TRAP-1`**（`-> T ! E`）：`!` 独占代数效应行，值错误显式使用 `Result<T, E>` / `Outcome<T, E>`；
  - **`TRAP-2`**（`x := e`）：禁止双拼写短声明符，统一使用 `bind`；
  - **`TRAP-3`**（`=` 合并 `<-`）：永久分离等式/绑定 `=` 与受控 `LValue` 状态跃迁 `<-`/`+=`/`-=`；
  - **`TRAP-4`**（`x => e` / `|x| e` 匿名闭包）：禁用匿名闭包，使用具名私有辅助函数 `fn _helper(...)` 与标准库组合子；
  - **`TRAP-5`**（`f<T>(x)` / `?.` / 缩进块）：禁表达式尖括号泛型歧义、禁 `?.` 静默空值链、全语言唯一 `{ ... }` 块定界；
  - **`TRAP-6`**（静默默认 `round(x)`）：强制双参 `round(expr, mode)` 显式锁定舍入模式；
  - **`TRAP-7`**（双轨 `fn = Expr`）：禁止单行等号函数缩写，统一采用 `{ ... }` 尾表达式返回。
- **8 轴第一性原理全局目标向量（`O1`–`O8`）**：全系统以 `O1` 零非必要控制税、`O2` 最小描述长度（MDL）、`O3` 无歧义流式 LL(1) 解析、`O4` 可判定边界健全性、`O5` 分布式与故障完备性、`O6` 极小 Wall 2 TCB、`O7` 确定性原生执行与有界足迹、`O8` 三区隔离与零漂移演化构成完整全局优化目标空间（详见 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §3）。
- **后端吸收复杂度**：语法设计坚持结构正交与可判定性，将类型推导、Perceus 原地复用与形式化证明负担下沉至编译器与求解器后端，禁止引入平行方言或绕过 `SPEC-M1..M3` 形成第二套用户规范。

### 1.3 M0 五项不可约控制原语与封闭控制脊柱

M0 抽象机在架构上遵循“控制结构封闭、领域内容开放”的边界公理：内核仅对五项不可约控制原语实施封闭约束，所有具体业务语义、数据结构与外部协议均保持在内核之外。

1. **状态与不变式（State & Invariant）**：以离散、有限可判定的状态空间及其全局不变式约束（`always`、`keep`、`never`）作为演化的唯一事实载体。
2. **迁移与效应边界（Transition & Effect Boundary）**：所有状态演化必须通过显式声明的迁移与 `port` 代数效应边界发生，禁止隐式副作用穿透纯计算内核。
3. **冲突保留与归责（Conflict Preservation & Blame）**：采用 Belnap–Dunn 四值双格语义保留矛盾信息而非静默覆盖，并结合最小不可满足子集（MUS）与最小修正子集（MCS）提供可追溯的确定性归责。
4. **因果依赖与传递失效（Causal Dependency & Transitive Invalidation）**：通过正负依赖闭包与单调墓碑维护增量推导的因果一致性，确保上游变更触发完备的传递失效。
5. **诚实停机与主权升级（Honest Halting & Sovereignty Escalation）**：面对不可判定性、欠约束输入或求解资源耗尽时，系统必须以未决空洞（`decide("reason")` / `UnresolvedHole`）、资源上限（`ResourceLimit`）及统一四态结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）诚实停机，并将决策权显式升级至外部主权方（完整诚实边界与可判定性划界见 [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)）。

### 1.4 生态复用优先、双墙验证、Wall 2 依赖硬边界与统一四级证据格

- **生态复用优先原则**：优先评估并复用成熟、经过检验的基础组件（`syn`、`salsa`、`z3`/`cvc5`、`petgraph`、`clap`、`rowan`），所有外部库调用与 FFI 封装于 `port` 与 Zone C 边界之内；外部存量工程向 Gift 的语义提升、保守 `decide()` 标记与双向 SourceMap 约束遵循 [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)。
- **双墙验证体系与 Wall 2 独立 TCB 依赖硬边界**：Wall 1（非可信前端与求解层）与 Wall 2（独立最小 TCB 内核校验层 `crates/gift-verifier/`，见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)）物理隔离。Wall 2 独立 TCB 严格锁定以下两条硬边界：
  - **依赖集合硬边界 `{syn, sha2}`（纯 SHA-256，禁 `blake3`）**：`crates/gift-verifier/Cargo.toml` 仅允许 `{syn, sha2}` 两个外部依赖，全部 TCB 内密码学摘要统一采用纯 SHA-256，**严禁在 Wall 2 TCB 内引入 `blake3`**（`blake3` 仅限非 TCB 缓存/回放组件）以及 `serde`/`tokio`/`clap`/`anyhow` 等外围依赖；
  - **零 LOC 上限（Zero LOC Cap）**：Wall 2 极小 TCB 的纯净度与可审计性由依赖隔离（`{syn, sha2}`）、`#![forbid(unsafe_code)]` 与形式化不变式保障，**永久不设任何人为代码行数（LOC）硬上限**。
- **统一四级证据格与交运算（Meet, $\sqcap$）**：全系统唯一采用四级偏序证据格：

  $$\texttt{Draft} \sqsubseteq \texttt{Guarded} \sqsubseteq \texttt{Dst} \sqsubseteq \texttt{Proven}$$

  任意模块、函数或组合验证单元的有效证据等级由其自身证据与调用闭包内全部依赖证据通过**下确界（meet, $\sqcap$）**聚合确定：

  $$\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{callees}(f)} \text{Ev}(g)$$

  任何包含 `decide("reason")` 未决空洞、运行期守卫（`Guarded`）或确定性模拟测试（`Dst`）的调用链均单调降级至最弱依赖等级，静态禁绝证据越级伪升（`E-VER-PROOF-LAUNDERING`）。
- **零停机演进与干净退役**：通过显式线缆标签、单调墓碑与双向模式透镜支持无停机演化；历史组件在全部有效不变量被吸收且确认零活跃消费者后予以物理退役（如 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)），已被取代的历史架构裁决统一归档至 [`docs/adr/superseded/`](../adr/superseded/)。

### 1.5 Thin 3-View + 仓内确定性投影信息架构与四阶段闭环研发管线

全仓文档与工程事实严格遵循 **Thin 3-View + In-Repo Deterministic Projections** 单向权威信息架构（完整模型、12 域主权锚定与历史 Layer 0–3 废除声明见 [`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](./WORLD_STANDARD_DOCS_ARCHITECTURE.md)）与**四阶段闭环研发管线**（生产闭环工程工作流规范见 [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)，涵盖 `spec-trace` → `evidence-gate` → `build`/`lift-repo` → `feedback-ingest`）：

- **Thin 3-View + 仓内确定性投影信息架构**：
  1. **View 1 · 机器可执行真值视图（Executable Ground Truth）**：根目录 [`Cargo.toml`](../../Cargo.toml)、`proofs/lean4/` Lake 证明工程、[`tokens.json`](./ref/tokens.json)、[`grammar.ebnf`](./ref/grammar.ebnf)、[`stdlib.sig`](./ref/stdlib.sig)、[`diagnostics.json`](./ref/diagnostics.json)、[`wire_formats.schema.json`](./ref/wire_formats.schema.json) 及 `crates/`/`tests/`，拥有最高机器裁决权；
  2. **View 2 · 人工编写规范与治理意图视图（Authored Normative & Governance Intent）**：`docs/spec/` 冻结规范、活跃 `docs/adr/` 决策记录（历史取代归档位于 [`docs/adr/superseded/`](../adr/superseded/)）、`docs/GOVERNANCE.md`，以及显式锚定的 `docs/DOMAIN_OWNERSHIP.toml`（12 域单一主权注册表）、`TRUST_BOUNDARY.md` 与 `OPEN_GAPS.md`，严禁硬编码易失统计数字；
  3. **View 3 · 薄入口与导航视图（Thin Entry & Navigation）**：根目录与子目录轻量化入口导览（如 `README.md`、`docs/README.md`），只承担路由职责而不充当第二事实源；
  4. **In-Repo Deterministic Projections · 仓内确定性派生投影（$H(x \mid \mathcal{I}, \partial) = 0$）**：[`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)、[`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)、`llms.txt`、`docs/.sync_lock.json` 以及 `docs/generated/views/` 下的 24 张仓内 SVG 工程视图，全部由确定性同步引擎自动投影生成，禁止人工编辑且严禁被上层视图反向依赖。
- **四阶段闭环研发管线（4-Stage Closed-Loop Development Pipeline）**：
  1. **Stage 1 · 规范与机器契约冻结**：于 View 1/View 2 冻结 P-1 零重载 22 关键字词表、`150` 条 0 冲突 LL(1) 文法与架构裁决，通过 `scripts/check_ll1_grammar.py` 与 `scripts/check_ssot.py` 静态校验单一真源与链接完备性；
  2. **Stage 2 · 形式化证明与全称帕累托闭环**：于 `proofs/lean4/`（7 域无环 DAG，实时模块数与定理统计唯一见 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)，`0 sorry / 0 custom axiom`）机械化证明 16 格矩阵、无限空间全称不可能性下界与 Rust-0/优化器/LSP/语义提升健全性定理，并与跨语言黄金测试向量（`proofs/lean4/Audit/GoldenVectors.lean` ↔ `tests/conformance/lean_rust_golden_vectors.json` ↔ `crates/gift-vm/tests/lean_golden_parity_e2e.rs`）双向对拍，经 `scripts/check_pareto_16cell.py` 与 `lake build` 锁闭数学真值；
  3. **Stage 3 · 编译器前端、双墙核验与自举试炼实现**：于 Rust 2024 工作区（`crates/`）同步实现词法/无损 CST、两相语义证明、单主干降级与独立极小 TCB Wall 2（`crates/gift-verifier/`），并以 `tests/conformance/crucible/` 自举基准与全工作区测试验真；
  4. **Stage 4 · 自动投影、实测快照与零漂移闭环同步**：由 `giftc docs-sync` 刷新仓内确定性投影 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)、[`MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md) 与 `docs/generated/views/` 只读视图；任何实测漂移、影子分歧或运行态故障经 `giftc feedback-ingest` 确定性回流至 Stage 1，形成严格闭环。

### 1.6 统一字典序帕累托理论与三项锁定边缘边界（EB-1 至 EB-3）

依据 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)，Gift 将全局语言与编译器设计优化严格形式化为三层**统一字典序帕累托理论（Unified Lexicographic Pareto Theory）**，并在此框架下锁定三项不可越界的工程边缘边界：

- **统一字典序帕累托三层结构**：
  1. **第一优先级 · 硬可行域底线（Hard Ground = Priority-1 Feasibility）**：由形式化不可能性定理（LL(1) 流式解析与词表正交下界、停机/Rice 不可判定边界、CAP/FLP/BFT $3f+1$ 下界、独立复验极小 Wall 2 TCB 下界）及架构刚性不变量（`Zone A/B/C` 物理隔离、四级证据格交汇律、编译核零外部推理依赖）共同界定严格可行域 $\mathcal{F}$；任何违背第一优先级约束的设计均属于不可行解，不得以软指标收益进行补偿置换。
  2. **第二优先级 · 软权衡帕累托前沿（Soft Trade-offs = Pareto Frontier）**：在可行域 $\mathcal{F}$ 内部，沿 8 轴全局目标向量（`O1`–`O8`）求取全称非支配帕累托前沿 $\mathcal{P}(\mathcal{F})$；前沿上任意两项可行设计之间仅存在耦合轴权衡而无严格支配关系，所有语法与架构裁决均须锚定于该前沿。
  3. **第三优先级 · 实证校准与权重收敛（Empirical Calibration = Weight Convergence）**：对于前沿 $\mathcal{P}(\mathcal{F})$ 内部无法仅由先验定理唯一决定的偏好权重（对应 $\mathcal{T}_{11}$ 人机可用性边界），依托可复现基准测试、自举试炼（`tests/conformance/crucible/`）与真实工程指标实施闭环校准，驱动权重向量经验收敛而不动摇第一优先级硬可行域。
- **三项锁定边缘边界（Locked Edge Boundaries，证据与裁决详见 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)）**：
  - **`EB-1` · 原生正交语法与 LLM 预训练先验边界（Native Syntax vs LLM Priors）**：坚守 P-1 零重载 `16 + 4 + 2 = 22` 词表与 0 冲突 LL(1) 正交文法，禁止为迁就传统语言在 LLM 预训练语料中的统计先验而回退冗余关键字或破坏正交性；面向大语言模型的生成质量与首通率统一由编译器外部的结构化机器诊断、规范格式化器与紧凑接口摘要予以补偿。
  - **`EB-2` · 混合 `60/30/10` 自举划分边界（Hybrid 60/30/10 Self-Hosting Split）**：确立编译器与运行时演进的混合自举比例——约 `60%` 声明式语义校验、IR 变换、静态分析与领域核心逻辑归属 Gift 自举实现（Zone A/B）；约 `30%` 高性能低层宿主管线、并发调度与基础运行时保留于 Rust 实现；约 `10%` 极小独立复验核（Wall 2）与外部求解器/生态桥接严格锚定于隔离边界（Zone C / 独立 TCB），兼顾自举闭环与极小 TCB 确定性。
  - **`EB-3` · v0.1 垂直主干切线边界（v0.1 Vertical Spine Cutline）**：划定 v0.1 首个端到端垂直主干切片的刚性交付切线，优先贯通“P-1 词法/无损 CST $\to$ 确定性类型与不变式校验 $\to$ 单主干 IR 降级 $\to$ Rust 代码生成与可执行产物 $\to$ 独立 Wall 2 核验”最小闭环；非核心扩展库、高阶增量优化与 Zone C 广度适配统一后置，防止范围蔓延削弱单主干交付确定性。

### 1.7 大一统商纤维截面定理（Unified Quotient-Fiber Section Theorem）

Gift 的语言表层设计、单主干编译器架构与单体仓库信息组织并非三套彼此割裂的经验规范，而是同一条第一性代数结构定理在不同工程维度上的严格同构实例——**大一统商纤维截面定理（Unified Quotient-Fiber Section Theorem）**：

$$\mathcal{X} \cong \mathcal{I} \rtimes_\partial \prod_{k} \mathcal{M}_k$$

其中：

- $\mathcal{X}$ 表示目标系统的完备语义、运行或工程工件总空间；
- $\mathcal{I}$ 表示**不可约人类意图基空间（Irreducible Human Intent Base）**，仅保留无法由确定性算法唯一消去的人类领域语义、不变式、量纲、架构裁决与边界契约；
- $\partial$ 表示**边界约束与耦合投影算子（Boundary & Coupling Morphism）**，将不可约意图与平台/验证/治理边界显式绑定，决定机械纤维的合法截面；
- $\prod_k \mathcal{M}_k$ 表示**正交确定性机械纤维积空间（Deterministic Mechanical Fiber Product）**，每条纤维 $\mathcal{M}_k$ 在给定 $(\mathcal{I}, \partial)$ 后均满足零自由度、可确定性合成或投影重建；
- $\rtimes_\partial$ 表示受边界算子 $\partial$ 作用的纤维半直积重构，意味着人类主权只需锁定最小商截面 $\mathcal{I}$ 与边界 $\partial$，即可无损生成并校验全量机械纤维，彻底消解跨层手写同步税。

该定理在 Gift 全栈三大核心领域呈现严格结构同构：

| 工程维度 | 不可约意图基 $\mathcal{I}$ | 边界耦合算子 $\partial$ | 确定性机械纤维积 $\prod_k \mathcal{M}_k$ | 工程收敛性质 |
| :--- | :--- | :--- | :--- | :--- |
| **语言去机械税**（Surface Language） | P-1 零重载 22 关键字、`type`/`unit`/`fn`/`port`、不变式 `always`/`keep`/`never` 与 `decide("...")` 空洞 | 三区边界（Zone A/B/C）、LL(1) 闭合文法与目标平台预算 | 内存所有权与 MVS-2A 推断、零 `'a` 生命周期、无染色并发、持久 CPS 降级与位宽合成 | 人类仅声明必要意图，机械实现税由编译器确定性吸收（`O1`/`O2`） |
| **编译器四纤维合成 $\Phi_T$**（Compiler Synthesis） | 经前端校验的规范化程序 IR 与不变式规格 | 目标契约 $T$（栈界、线协议 `GFTSPAN2`/`GSP2`、证据门禁与 Wall 2 `{syn, sha2}`） | $\Phi_T(\mathcal{I}) \in \mathcal{M}_{\text{mem}} \times \mathcal{M}_{\text{eff}} \times \mathcal{M}_{\text{proof}} \times \mathcal{M}_{\text{code}}$（内存/所有权、效应/持久 CPS、证据格与 `GFC1 v2` 证明证书、原生 Rust-0/Wasm 代码） | 四纤维正交合成、独立 Wall 2 复验，杜绝跨纤维隐式耦合与证据越级 |
| **仓库零漂移信息组织**（Monorepo IA） | View 1 机器可执行真源 + View 2 人工编写的单一主权规范与 ADR | `docs/DOMAIN_OWNERSHIP.toml`（12 域主权）、`scripts/check_ssot.py` 与 `giftc docs-sync`（BLAKE3 锁） | `docs/generated/SSOT_METRICS_SNAPSHOT.md`、`docs/MASTER_STATUS_TABLE.md`、`llms.txt` 与 24 张仓内 SVG 工程视图 | 单一真源单向投影，派生视图可随时销毁重建，根除手工计数与文档漂移 |

### 1.8 全仓决策三条第一性元判断律

基于大一统商纤维截面定理与统一字典序帕累托框架，全仓所有语言语法演化、编译器实现、形式化证明与文档信息组织决策必须无条件服从以下**三条第一性元判断律**：

1. **条件熵入库律（Conditional Entropy Admission Law）**：

   $$H(x \mid \mathcal{I}, \partial) = 0 \implies \text{禁手写、禁入可变真源}$$

   任何可由既有不可约意图基 $\mathcal{I}$ 与确定性边界/投影算子 $\partial$ 唯一计算、聚合或渲染得到的工件 $x$（包括活跃 Crate/Lean 模块/定理实时计数、跨文档状态总表、指标快照、`llms.txt` 索引与仓内 SVG 拓扑图），其条件熵恒为零，**严禁人工手写维护、严禁写入人工编写的可变规范真源**，必须完全交由确定性同步管线自动投影生成；仅当 $H(x \mid \mathcal{I}, \partial) > 0$（包含不可约的新意图、新规范约束或新架构裁决）时，才准许写入其在 `docs/DOMAIN_OWNERSHIP.toml` 中登记的唯一权威真源载体。
2. **纤维正交与诚实边界律（Fiber Orthogonality & Honest Boundary Law）**：

   $$\text{Wall 1} \perp \text{Wall 2} \quad \wedge \quad \text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{callees}(f)} \text{Ev}(g)$$

   非可信前端/推导/求解纤维（Wall 1）与独立最小 TCB 复验纤维（Wall 2，`crates/gift-verifier/`，仅允许 `{syn, sha2}` 纯 SHA-256）必须保持物理与依赖严格正交，Zone A/B/C 三区执行边界不可混叠。全仓**严禁证据洗白（`E-VER-PROOF-LAUNDERING`）**：不得以自然语言宣称、单元测试或静态约定冒充形式化 `Proven` 证据，不得掩盖 `decide("...")` 未决空洞或不可判定边界，一切尚未闭环的实现缺口必须诚实显式登记于 `OPEN_GAPS.md` 并与 `TRUST_BOUNDARY.md` 保持一致。
3. **词典序棘轮单调律（Lexicographic Ratchet Monotonicity Law）**：

   $$V_1 = 0 \text{（一票否决）} \quad \wedge \quad \Delta\text{Constraint}^{+} \implies \Delta\text{LegacyDebt}^{-}$$

   第一优先级硬可行域违规计数 $V_1 = 0$ 具有绝对一票否决权：任何引入 `unsafe`、`sorry`/`admit`/自定义公理、LL(1) 冲突、Wall 2 依赖越界、证据格绕过或静态门禁失败的变更均为不可行解，不得以任何软指标收益（如短期便利性、代码行数或 LLM 预训练先验迎合）进行折中交换。同时，在严格保持 $V_1 = 0$ 的前提下，全仓演进必须遵循单调棘轮机制——**每新增一项冻结约束、规范模型或架构裁决，必须在同一变更集中同步吸收并物理退役与之冲突的旧债、过时分层编号、重复定义与遗留路径**，严禁累积平行规范或历史双轨债。

### 1.9 纯意图目标函数原则（Pure-Intent Objective Function Principle）

依据统一字典序帕累托理论（[`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)）与大一统商纤维截面定理（§1.7），Gift 确立**纯意图目标函数原则（Pure-Intent Objective Function Principle）**作为表层语法与静态语义的最高收敛律：

$$\operatorname{lex-min}\big(V_1 = 0,\ \mathbf{J}_2\big)$$

1. **机器可派生工程约束全面提升至编译器目标函数**：一切可由程序约束、调用上下文与目标契约确定性推导的工程要求，一律从人类表层语法中移除并提升至编译器的字典序目标函数 `lex-min(V1=0, J2)` 自动求解与合成，包括但不限于：
   - **整型位宽选择与打包**（`u8..i128`，由区间/八角形抽象解释与布局优化合成）；
   - **生命周期标注与借用模式**（`'a`、`&`/`&mut`，由 MVS-2A 所有权与 Perceus 原地复用推断）；
   - **异步染色与持久状态机降级**（`async`/`await`，由效应行与 `PersistedCps<S>` 无染色合成）；
   - **机械 Trait 约束**（自动特征界由编译器结合最小封闭名义协议静态推导）；
   - **可推导的内部 `: Type` / `: Int` 标注**（内部 `Param`、`Field` 与 `TypeFieldDecl` 上可由使用上下文与不变式唯一推导的 `: Type` / `: Int` 标注，见 [`grammar.ebnf`](./ref/grammar.ebnf) 与 [`M2_SYNTAX_CST_FMT.md`](./M2_SYNTAX_CST_FMT.md) §1）；
   - **冗余 `Outcome` / `Ok(...)` 机械包装**（在无四态恢复歧义的纯值或可推导内部路径上，编译器通过 `lex-min(V1=0, J2)` 自动消除强制手写的冗余 `Outcome`/`Ok(...)` 包装样板，见 [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md) §1）。
2. **显式领域与量纲类型的边界律**：显式领域类型与物理/货币量纲类型（`unit`、`Decimal<C, S>` 等）在内部代码中保持**可选（Optional）**，仅用于增强人类意图清晰度或锚定空集合/字面量推导；**仅在外部 `port`（Zone C / FFI）边界强制要求显式类型签名**（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`），在不引入内部标注税的前提下锁定跨区类型防火墙。

## 2. 4 跳 × 4 公理封闭证明总纲（索引）

Gift 的端到端形式化完备性采用“4 跳编译流水线 × 4 项核心公理”的二维正交结构进行组织，构成 16 格核心封闭证明矩阵，并结合 4 项跨层边界证明义务，共同组成 `G-01` 至 `G-20` 共 20 项证明目标，底层由 `T-01` 至 `T-30` 共 30 项形式化理论支撑，并由 Lean 4 形式化证明库（`0 sorry / 0 custom axiom`，实时叶模块数与定理总数唯一投影于 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）承载机械化校验。抽象元理论证明与机械提取认证编译在仓库中严格区分。

- **单一规范真源声明**：本文档仅保留上述总纲级索引，不重复列举 16 格矩阵明细或 `G-01`..`G-20` 逐项定理状态。完整的 16 格封闭矩阵、`G-01`..`G-20` 证明目标台账、`T-01`..`T-30` 理论索引及 6 大 CS 学科 × 7 条正交性质轴规范定义唯一归属并维护于 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)；实测模块数、定理数与工作区统计唯一归属 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)。
- **无限空间全称不可能性下界与 16 单元闭环锚点（`Gift59`–`Gift67` + `Gift41`/`Gift42`）**：在 `Gift01`–`Gift58` 基线之上，`Gift59`–`Gift64` 构成 16 单元全链与帕累托最优证明族（主定理 `grand_16cell_full_chain_and_pareto_master`），`Gift65`–`Gift67` 进一步闭合 Rust-0 运行速度帕累托前沿、优化器/DMA/LSP/单调 ABI 健全性及语义提升/SourceMap/SMT 反例翻译健全性。依据 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) §4，严格区分有限枚举上的比较性非支配检验与无限可行空间全称量化不可能性下界定理（$\forall L : \text{UniversalDesign},\ \text{Feasible}(L) \to \neg\,\text{StrictlyDominates}_{O_1..O_8}(L, \text{Gift})$），将四跳前沿分别锚定于 LL(1)/正交基/MDL 与 P-1 零重载 22 关键字拐点下界（`Gift60`）、停机/Rice 不可判定边界（`Gift61` + `Gift41`）、CAP/FLP/BFT $3f+1$ 下界（`Gift62` + `Gift42`）与独立复验最小 TCB 下界（`Gift63`），并显式尊重 $\mathcal{T}_{11}$ 人机可用性经验边界。
- **目标语言商纤维与零条件熵语法最优性证明（`Gift68` Target-Derived Syntax Quotient）**：由 [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean) 形式化证明 `target_quotient_roundtrip`、`derivable_fiber_zero_conditional_entropy`、`strict_dominance_of_zero_tax_quotient`、`irreducible_basis_completeness` 与总定理 `universal_target_derived_syntax_optimality`（0 `sorry` / 0 自定义公理）；全表 22 关键字在全称商判据（`eliminable_iff_in_kernel`）下的完整划分见 [`M2_SYNTAX_CST_FMT.md`](./M2_SYNTAX_CST_FMT.md) §7。
- **运行时能力策略与时间旅行检查点确定性证明（`Gift69` · 70 叶模块闭环）**：`Gift69_CapabilityAndTimeTravel.lean`（与 `Gift01`–`Gift68` 及 `SharedKernelIr.lean` 共同构成 70 个 Lean 4 形式化证明叶模块，0 `sorry` / 0 自定义公理）形式化刻画默认拒绝 `--allow-*` 最小权限能力格与 `GFTREC01` / DAP 1.68 时间旅行检查点重放的确定性等价定理。

## 3. 冻结主数值总账（Frozen Numbers Ledger · P-1 零重载 22 关键字自举拐点）

| 编号 | 冻结指标 | 冻结数值 | 范围与规范真源说明 |
| :--- | :--- | :--- | :--- |
| N-01 | 不可约内核原语与 Class A 正交修复 | `3` 不可约原语 / `8` 项 Class A 修复 | 主锚定于 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) / [`ADR-074`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)（完整吸收已归档历史前驱 `ADR-071` 全部 8 项 Class A LL(1) 与健全性修复），结合 P-1 零重载原则收口顶层构造 |
| N-02 | P-1 零重载自举词表与 LL(1) 文法预算 | `16 + 4 + 2 = 22` 关键字 / `150` LL(1) 产生式 | `16` 全局保留关键字（含零重载 `type`/`unit`/`fn`/`decide`）+ `4` 上下文关键字（`by`/`within`/`round`/`in`）+ `2` 循环作用域控制词（`break`/`continue`），`150` 条 0 冲突 LL(1) 产生式（`73` 唯一终结符，`MAX_PARSE_DEPTH = 128`）；永久否决 `TRAP-1..7` 及 9 项冗余关键字，真源见 [`tokens.json`](./ref/tokens.json) 与 [`grammar.ebnf`](./ref/grammar.ebnf) |
| N-03 | `@`、`;` 与 `/*` 词法记号数量 | `0` | 物理词法层完全移除 `@` 属性前缀、`;` 语句终结符与 `/*` 块注释，统一由 `FE-02` 4 律无分号续行裁决 |
| N-04 | 证据格层级（Evidence Lattice Tiers） | `4` | `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`，跨依赖聚合唯一采用下确界交运算（$\sqcap$） |
| N-05 | 恢复结果格状态数（`Outcome<T, E>`） | `4` | `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`（无 `Retryable`），真源见 [`stdlib.sig`](./ref/stdlib.sig) |
| N-06 | 封闭证明矩阵与证明目标 | `16` 格 / `20` 项 | 4 跳 × 4 公理核心封闭矩阵，对应 `G-01`..`G-20`（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-07 | 支撑形式化理论数量 | `30` | `T-01`..`T-30` 完整形式化理论族（详见 [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)） |
| N-08 | 标准库分层模块数量 | `58` 个 `std.*` 模块 | 58 个分层标准库模块（在原始 34 模块基线上扩展核心容器、量纲数值、加密认证、RFC 编解码与宿主能力模块），真源见 [`stdlib.sig`](./ref/stdlib.sig) 与 [`std/README.md`](../../std/README.md) |
| N-09 | Wasm 客户端体积预算 | `< 16 KiB` | 面向客户端边界的 Wasm 产物硬性体积预算（详见 [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)） |
| N-10 | Wall 2 独立 TCB 依赖边界与 LOC 政策 | `{syn, sha2}`（纯 SHA-256，禁 `blake3`）/ 零 LOC 上限 | `crates/gift-verifier/` 仅允许 `{syn, sha2}` 两个外部依赖，纯 SHA-256 校验（严禁引入 `blake3`），不设人为代码行数（LOC）上限（详见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)） |
| N-11 | `GFC1 v2` 证明证书完整操作码集 | `22` 操作码（`0x01..0x0B`, `0x10..0x19`, `0xFF`） | Wall 2 独立证明 DAG 证书 `GFC1 v2` 冻结操作码空间（含严格模式禁用的 `0xFF` `TrustHole` 哨兵），真源见 [`wire_formats.schema.json`](./ref/wire_formats.schema.json) |
| N-12 | 双向源映射与持久 CPS 快照线格式 | `GFTSPAN2` / `GSP2` | 双向源码映射跨度表（`GFTSPAN2`，演进自 `GFTSPAN1`）与 `PersistedCps<S>` 持久状态机快照（`GSP2`）规范线协议，真源见 [`wire_formats.schema.json`](./ref/wire_formats.schema.json) |
| N-13 | 目标派生静态栈界（Zone A `core_m0`） | `<= target.thread_stack_bytes / 4` + `gift.toml [limits.core_m0]` | Zone A 保守静态栈深硬边界按目标线程栈派生（默认 `<= target.thread_stack_bytes / 4`，由 `gift.toml [limits.core_m0]` 配置；嵌入式 64 KiB 目标默认 `16 KiB`），详见 [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md) |
| N-14 | 全局目标向量、信息架构与四阶段闭环管线 | `8` 轴 `O1..O8` / Thin 3-View + 仓内投影 / `4` 阶段闭环 | 锚定选择性控制、大一统商纤维截面定理与三条第一性元判断律（`Gift59`–`Gift67` + `Gift41`/`Gift42`，主定理 `grand_16cell_full_chain_and_pareto_master`）；信息架构以 [`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](./WORLD_STANDARD_DOCS_ARCHITECTURE.md) 统一链接 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 与 [`docs/adr/superseded/`](../adr/superseded/) |
| N-15 | 四级依赖轮子宪法（4-Tier Wheel Constitution） | Tier 0 `{syn, sha2}` / Tier 1 `#![no_std]` / Tier 2 `offline-core` / Tier 3 `offline-core` vs `sota-wheels` | 四级外部依赖分层边界：Tier 0（Wall 2 核验器）严格锁定 `{syn, sha2}`；Tier 1（Zone A 核）严守 `#![no_std]` 与 `< 16 KiB` Wasm 约束；Tier 2（编译器与 CLI）默认 `offline-core` 零网络可复现构建；Tier 3（Zone C 宿主与编解码/数值/安全桥接）区分零依赖 `offline-core` 基线与经 `--features sota-wheels` 启用的成熟生产生态轮子，并在 CI 执行双模式一致性校验（详见 [`ARCHITECTURE_STANDARD.md`](../architecture/ARCHITECTURE_STANDARD.md) §28） |

> **易失实测计数引用规则**：活跃 Rust 2024 工作区 Crate 数量（真源 [`Cargo.toml`](../../Cargo.toml)）与 Lean 4 形式化证明叶模块数、机械化定理总数（真源 [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean) 与 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)）属于易失实测指标，不在本冻结总账中硬编码，统一以仓内确定性自动实测快照 [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md) 为唯一实时真源。

## 知识图谱关联边

- `[refines]` $\to$ [`PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](./PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- `[refines]` $\to$ [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](./RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
- `[refines]` $\to$ [`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- `[refines]` $\to$ [`CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md`](./CLOSED_LOOP_ENGINEERING_WORKFLOW_SPEC.md)
- `[refines]` $\to$ [`SEMANTIC_LIFTER_BOUNDARY_SPEC.md`](./SEMANTIC_LIFTER_BOUNDARY_SPEC.md)
- `[refines]` $\to$ [`M1_LEXER_PHYSICAL.md`](./M1_LEXER_PHYSICAL.md)
- `[refines]` $\to$ [`M2_SYNTAX_CST_FMT.md`](./M2_SYNTAX_CST_FMT.md)
- `[refines]` $\to$ [`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[refines]` $\to$ [`M6_UI_CLIENT_BOUNDARY_PASS5.md`](./M6_UI_CLIENT_BOUNDARY_PASS5.md)
- `[refines]` $\to$ [`WORLD_STANDARD_DOCS_ARCHITECTURE.md`](./WORLD_STANDARD_DOCS_ARCHITECTURE.md)
- `[refines]` $\to$ [`tokens.json`](./ref/tokens.json)
- `[refines]` $\to$ [`grammar.ebnf`](./ref/grammar.ebnf)
- `[refines]` $\to$ [`stdlib.sig`](./ref/stdlib.sig)
- `[refines]` $\to$ [`wire_formats.schema.json`](./ref/wire_formats.schema.json)
- `[refines]` $\to$ [`Gift.lean`](../../proofs/lean4/Gift.lean)
- `[proves]` $\to$ [`Gift68_TargetDerivedSyntaxQuotient.lean`](../../proofs/lean4/Gift/Frontend/Gift68_TargetDerivedSyntaxQuotient.lean)
- `[projects_to]` $\to$ [`SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
- `[references]` $\to$ [`docs/adr/superseded/`](../adr/superseded/)（含历史前驱 `ADR-071`，其 8 项 Class A 修复已由现役 `ADR-072`/`ADR-074` 完整吸收）
- `[references]` $\to$ [`QUICKSTART_HUMAN_5MIN.md`](../guides/QUICKSTART_HUMAN_5MIN.md)
- `[realizes]` $\to$ [`ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md`](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[realizes]` $\to$ [`ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md`](../adr/ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)
- `[realizes]` $\to$ [`ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)
- `[realizes]` $\to$ [`ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
- `[realizes]` $\to$ [`ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
- `[realizes]` $\to$ [`ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md`](../adr/ADR-074_GLOBAL_SYNTAX_REFINEMENT_AND_HUMAN_AI_LSP_PARETO.md)
