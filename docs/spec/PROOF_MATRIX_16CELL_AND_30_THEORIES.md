---
id: SPEC-M8
status: frozen
cell: I1..I5->O1..O4/16Cell-Closure
discipline: Formal-Methods/Info-Theory
axis: 4Hop-4Axiom-Completeness
owns_goals: []
covers_goals: []
---

# Gift 顶层形式闭包：16 格证明矩阵、30 学科理论与冯·诺依曼自举坩埚（`SPEC-M8`）

## 1. `ADR-071` 六构造正交核心、136 条闭合 LL(1) 文法与统一语义格

全仓按 [`ADR-071`](../adr/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) 收口至唯一统一正交表层，废除历史上人为设定的原语数、关键字数与产生式数配额及双表层兼容分支，以机械可验证的文法正交性与格论语义取代经验配额：

- **六项正交顶层构造（Top-Level Orthogonal Basis）**——所有顶层声明均可选前置 `pub` 导出修饰符（或以单前导 `_` 标识模块私有），其 `FIRST` 集合两两互斥：
  1. **`type`**：代数数据类型（具名积类型记录 `type Vault<T>(balance: Int = 0)`、和类型 `type Result<T, E> = Ok(T) | Err(E)`、泛型参数 `<T>` 与名义新类型）；
  2. **`entity`**：有状态领域容器，封装状态字段、`always`/`keep` 不变式块、`_private` 私有辅助规则与原子状态跃迁方法；
  3. **`fn`**：纯函数与显式效应行函数（`! Eff1, Eff2`、泛型 `<T>`、返回类型 `-> Type` 与 `within Expr` 预算约束）；
  4. **`port`**：外部效应能力与 Zone C FFI 隔离防火墙边界（支持多方法 `{ fn ... }` 接口块与单签名形态）；
  5. **`unit`**：编译期可消去的物理量纲（自由阿贝尔群 $\mathbb{Z}^k$）与名义货币单位（如 `unit USD`、`unit Velocity = Meter / Second`）；
  6. **`use`**：显式、无通配符（禁 `*`）的词法作用域模块引入与 `pub use` 重导出。
- **136 条闭合零冲突 LL(1) 产生式与 28 冻结词表**：
  - 完整表层文法唯一归属 [`docs/spec/ref/grammar.ebnf`](./ref/grammar.ebnf)，由零外部依赖分析器 [`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py) 机械校验通过：**136 条闭合产生式、68 个终结符、0 个未定义非终结符、0 条不可达规则、0 个禁用 `;` 终结符、0 个 LL(1) `FIRST/FIRST` 与 `FIRST/FOLLOW` 冲突**；
  - 词法关键字总数固定为 **28 个**（唯一机器可读真源见 [`docs/spec/ref/tokens.json`](./ref/tokens.json)）：`type`、`entity`、`fn`、`port`、`unit`、`use`、`pub`、`let`、`var`、`if`、`else`、`match`、`when`、`check`、`for`、`in`、`while`、`decreases`、`break`、`continue`、`always`、`keep`、`within`、`round`、`with_lease`、`decide`、`true`、`false`；
  - 物理词法层永久移除 `;`、`@`、`?.` 与块注释 `/*`（`0` `@` 属性、`0` `;` 分号），采用单一 `{ ... }` 块定界与显式 `Newline` 续行律。
- **零语义重载的控制流、绑定与资源原语**：
  - **不可变与可变显式分离**：`let Pattern (':' Type)? '=' Expr` 声明不可变局部绑定；`var Ident (':' Type)? '=' Expr` 声明可变局部槽位；状态跃迁操作符 `<-`、`+=`、`-=` 在上下文无关文法层严格限定于左值路径（`LValue`），拒绝任意表达式左端赋值；
  - **条件分支与模式守卫正交**：`if` / `else` 专用于条件分支（值级 `IfExpr` 强制 `else`，语句级 `IfStmt` 允许省略 `else`）；`when` **仅**作为 `match` 分支守卫（`Pattern ('when' Expr)? '=>' (Block | Expr)`）；`check cond else { ... }` 专用于底类型 `Never`（$\bot$）扁平早退守卫；
  - **显式良基迭代与线性租约**：`while Expr 'decreases' Expr Block` 强制显式非负严格递减测度以保证良基停机（并列 `for Pattern 'in' Expr Block` 模式解构迭代）；`with_lease Ident '=' Expr Block` 承载词法作用域内的精确一次（exact-once）线性租约清理语义；
  - **受控未决空洞与显式预算**：`decide("reason")` **仅**作为表达式层有类型洞（`DecideHole`）退出顶层声明位；`within Expr Block` 限定因果超时/预算域；`round` 强制显式数值舍入模式。
- **统一四态恢复格 `Outcome<T, E>` 与四级证据格交运算（$\sqcap$）**：
  - **四态恢复格**：外部扰动与结构化并发取消统一收口为唯一规范类型 `Outcome<T, E> = Ok(T) | Fail(E) | Cancel | Halt`，满足偏序 `Ok ⊑ Fail ⊑ Cancel ⊑ Halt`（多分支汇合取上确界 $\sqcup$；仅 `Fail` 允许自动重试，`Cancel` 与 `Halt` 静态禁绝静默重试或降格）；
  - **四级证据格交汇律**：全系统唯一采用偏序证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`，任意函数或验证单元的有效证据等级由自身证据与传递调用闭包内全部依赖证据通过**下确界交运算（meet, $\sqcap$）**聚合确定：

    $$\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{Call}^*(f)} \text{Ev}(g)$$

    调用闭包中任意 `decide("reason")` 洞（`Draft`）、运行期守卫（`Guarded`）或模拟测试（`Dst`）均单调降级整条证明链，由独立最小 TCB 内核 Wall 2（`crates/gift-verifier/`）阻断任何越级证据提升。

## 2. 4 跳 × 4 公理 = 16 格证明矩阵（`G-01`–`G-20`）

主链：$I \xrightarrow{f_1} S \xrightarrow{f_2} T \xrightarrow{f_3} C \xrightarrow{f_4} M$ × `{唯一性, 健全性, 完备性, 最优性}`。本矩阵与 `ADR-071` 六构造正交表层、136 条零冲突 LL(1) 文法及统一 Wall 2 TCB（`crates/gift-verifier/`）100% 对齐，并保证 16 格核心证明单元（`G-01`–`G-16`）与 4 项元闭环（`G-17`–`G-20`）的**每一项**均同时具备具体 **Lean 4 全链证明模块（`Gift01`–`Gift64`）** 与 **形式化帕累托最优证明（`Gift59`–`Gift64`）**，彻底闭合历史遗留的 $\mathcal{T}_2$/$\mathcal{T}_3$/$\mathcal{T}_8$/$\mathcal{T}_9$ 未形式化缺口。

| 编号 | 坐标（跳 × 公理） | 形式化证明义务 | Lean 4 全链证明模块（`Gift01`–`Gift64`） | 形式化帕累托最优证明（`Gift59`–`Gift64`） | 归属规范（主 / 协） |
| :---: | :--- | :--- | :--- | :--- | :--- |
| **`G-01`** | 第 1 跳 ($I \to S$) × 唯一性 | `ADR-071` 136 条闭合产生式 LL(1) `FIRST`/`FOLLOW` 零冲突（`scripts/check_ll1_grammar.py`）；Pratt 优先级与无损 CST/`fmt` 往返 | `Gift14`、`Gift12`、`Gift51`、`Gift56`、`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain` | `Gift60`（Hop-1 `hop1_g04_pareto_optimal`）· `Gift59` · `Gift64` | `SPEC-M2`（主）· `SPEC-M1` |
| **`G-02`** | 第 1 跳 ($I \to S$) × 健全性 | 6 顶层正交构造展开保持静态绑定、`let`/`var` 与 `LValue` 跃迁限定、`with_lease` 作用域与 `Never` 早退 | `Gift49_OmegaElaborationSoundness`、`Gift16`、`Gift14`、`Gift58`、`Gift60` | `Gift60`（Hop-1 零语义重载最小表层失真界）· `Gift59` · `Gift64` | `SPEC-M2`（主）· `SPEC-M3` |
| **`G-03`** | 第 1 跳 ($I \to S$) × 完备性 | 6 正交顶层构造（`type`/`entity`/`fn`/`port`/`unit`/`use`）与 28 冻结词表 Felleisen 宏观可表达完备且不可约（$\mathcal{T}_2$）；Maranget 模式穷尽 | `Gift14`、`Gift28_MarangetPatternMatrixSoundness`、`Gift56`、`Gift60` | `Gift60`（Hop-1 $\mathcal{T}_2$ 不可约正交基与 4D 帕累托最优）· `Gift59` · `Gift64` | `SPEC-M2`（主） |
| **`G-04`** | 第 1 跳 ($I \to S$) × 最优性 | $O(n)$ 零回溯线性解析；香农信源–信道与 MDL 最小文法前沿（$\mathcal{T}_3$） | `Gift14`、`Gift56_Complete44LL1AndShannonProof`、`Gift60` | `Gift60`（`hop1_g04_pareto_optimal`：Hop-1 $\mathcal{T}_3$ 率失真与 4D 前沿）· `Gift59` · `Gift64` | `SPEC-M2`（主）· `SPEC-M1` |
| **`G-05`** | 第 2 跳 ($S \to T$) × 唯一性 | 双向 Rank-1 HM + Robinson MGU 唯一主类型；5 项最小封闭名义协议（`Eq`/`Ord`/`Hash`/`Codec`/`Add`）RFC-2451 一致性；`TotalF64` 全序 | `Gift32`、`Gift11`、`Gift08`、`Gift61_Hop2_StaticSemanticsParetoAndFullChain` | `Gift61`（Hop-2 零 SMT 亚 50ms 可判定主类型前沿）· `Gift59` · `Gift64` | `SPEC-M4`（主） |
| **`G-06`** | 第 2 跳 ($S \to T$) × 健全性 | 核心进展与保型；证据格交运算 $\sqcap$ 防空洞证明与 Wall 2 `GFC1` 无环信任；IFC/TINI；分离逻辑帧规则；`with_lease` 线性一次消费 | `Gift01`、`Gift02`、`Gift04`、`Gift07`、`Gift13`、`Gift37`、`Gift39`、`Gift47`、`Gift53`、`Gift54`、`Gift61` | `Gift61`（Hop-2 静态健全性–标注开销 4D 帕累托前沿）· `Gift59` · `Gift64` | `SPEC-M4`（主）· `SPEC-M7` |
| **`G-07`** | 第 2 跳 ($S \to T$) × 完备性 | 线性/区间/多面锥可判定性；CHC/AG 不动点；MARCO 1-极小 MUS；停机/Rice 第一定律诚实边界 | `Gift22`、`Gift31`、`Gift38`、`Gift40`、`Gift41`、`Gift46`、`Gift61` | `Gift61`（Hop-2 可判定验证覆盖–求解时延 4D 帕累托边界）· `Gift59` · `Gift64` | `SPEC-M4`（主） |
| **`G-08`** | 第 2 跳 ($S \to T$) × 最优性 | 多面体抽象解释最优位宽合成（`u8..i128`）；Flow-SMT 溢出擦除；Salsa 2022 早停截断 | `Gift18`、`Gift15`、`Gift49`、`Gift61` | `Gift61`（`hop2_g08_pareto_optimal`：Hop-2 位宽紧致度与增量记忆化帕累托最优）· `Gift59` · `Gift64` | `SPEC-M4`（主）· `SPEC-M5` |
| **`G-09`** | 第 3 跳 ($T \to C$) × 唯一性 | 规范 `GFCBOR1` 单射（`hop3_g09_canonical_unique`）；双向 Schema 演进透镜（`GetPut`/`PutGet`/`PutPut`）零漂移迁移（$\mathcal{T}_9$）；Lamport/向量因果序 | `Gift11`、`Gift33`、`Gift43`、`Gift62_Hop3_LoweringDistributedParetoAndFullChain` | `Gift62`（Hop-3 规范线缆紧凑性–零停机演化前沿）· `Gift59` · `Gift64` | `SPEC-M3`（主）· `SPEC-M6` |
| **`G-10`** | 第 3 跳 ($T \to C$) × 健全性 | CompCert 遍模拟；SSA 支配；`PersistedCps`、`Outcome<T, E>` 四态恢复格重试安全（`hop3_g10_outcome4_sound`）与 `StaleSnapshot<E>`/`OccHandle<E>` 崩溃双模拟；CALM/MPST/Escrow/Raft/DBSP/RLS | `Gift10`、`Gift05`、`Gift06`、`Gift09`、`Gift25`、`Gift29`、`Gift30`、`Gift42`、`Gift45`、`Gift53`、`Gift62` | `Gift62`（Hop-3 崩溃原子性–协调开销 4D 帕累托前沿）· `Gift59` · `Gift64` | `SPEC-M4`（主）· `SPEC-M6` |
| **`G-11`** | 第 3 跳 ($T \to C$) × 完备性 | `while ... decreases` 良基终止与 `with_lease` 精确一次清理（`hop3_g11_wf_termination`）；Lamport `WF1` 公平性；结构化并发取消与流背压 | `Gift17`、`Gift24`、`Gift26`、`Gift27`、`Gift62` | `Gift62`（Hop-3 活性保证–测度证明代价帕累托最优）· `Gift59` · `Gift64` | `SPEC-M4`（主） |
| **`G-12`** | 第 3 跳 ($T \to C$) × 最优性 | 静态证据零开销效应擦除；DBSP $O(\|\Delta\|)$ 增量视图（v1.2 下游）；`GFI1` 增量等价（$\mathcal{T}_9$）；寄存器着色与 SIMD 通道等价 | `Gift15`、`Gift25`、`Gift34`、`Gift45`、`Gift62` | `Gift62`（`hop3_g12_pareto_optimal`：Hop-3 零染色效应、重试安全与零分配 4D 帕累托最优）· `Gift59` · `Gift64` | `SPEC-M6`（主）· `SPEC-M7` |
| **`G-13`** | 第 4 跳 ($C \to M$) × 唯一性 | 逐比特 DST 重放唯一性（`hop4_g13_bit_exact_unique`）；三路 DDC（`LLVM`/`Cranelift`/`gift-vm`）等价（$\mathcal{T}_8$）；Merkle-BLAKE3 SLSA 绑定 | `Gift17`、`Gift23`、`Gift44`、`Gift63_Hop4_MachineWall2ParetoAndFullChain` | `Gift63`（Hop-4 确定性复现–执行吞吐 4D 帕累托前沿）· `Gift59` · `Gift64` | `SPEC-M7`（主）· `SPEC-M5` |
| **`G-14`** | 第 4 跳 ($C \to M$) × 健全性 | MVS-2A + Perceus `rc == 1` 原地复用；Wall 2 统一核验与 `core_m0::verified_index` 认证索引（`hop4_g14_wall2_sound`）；Zone C FFI panic 防火墙与 `Untrusted<T>` 污点；供应链沙盒 | `Gift03`、`Gift19`、`Gift20`、`Gift54`、`Gift57_PerceusAndZoneCSoundness`、`Gift58`、`Gift63` | `Gift63`（Hop-4 零 `unsafe` 内存安全–极小 Wall 2 TCB 4D 帕累托最优）· `Gift59` · `Gift64` | `SPEC-M7`（主）· `SPEC-M4` |
| **`G-15`** | 第 4 跳 ($C \to M$) × 完备性 | `gift-vm` 加权燃料终止与含 `const N`/外部类型计账的 16 KiB 静态栈界（`hop4_g15_fuel_stack_complete`）；AI `Untrusted<Proposal>` 策略闸门；`ObsSafe` 有界基数遥测 | `Gift21`、`Gift23`、`Gift35`、`Gift63` | `Gift63`（Hop-4 沙盒有界停机–可观测性保真度 4D 帕累托前沿）· `Gift59` · `Gift64` | `SPEC-M7`（主）· `SPEC-M4` |
| **`G-16`** | 第 4 跳 ($C \to M$) × 最优性 | `core_m0` 零分配双缓冲与 $O(1)$ 凹凸竞技场；16 KiB 栈红线；HFT 撤销日志；`< 16 KiB` Wasm 与无闪烁 Pass-5 UI | `Gift03`、`Gift12`、`Gift34`、`Gift36`、`Gift57`、`Gift63` | `Gift63`（`hop4_g16_pareto_optimal`：Hop-4 TCB 极小性、零分配原生速度与独立核验 4D 帕累托最优）· `Gift59` · `Gift64` | `SPEC-M7`（主）· `SPEC-M6` |
| **`G-17`** | 元闭环 1（端到端复合） | $f_4 \circ f_3 \circ f_2 \circ f_1 : I \to M$ 非重言式全栈语义双模拟与行为精化保持（闭合 $\mathcal{T}_8$） | `Gift48_EndToEndWholeStackFusion`、`Gift55_Grand16CellCompositionalFusion`、`Gift58_UnifiedV3ClosureAndSoundness`、`Gift64_Grand16CellAndParetoMasterTheorem` | `Gift64`（`grand_16cell_full_chain_and_pareto_master`）· `Gift59`（`giftV30_global_pareto_optimal`） | `SPEC-M5`（主） |
| **`G-18`** | 元闭环 2（冯·诺依曼自举） | 三阶自举与三路 DDC $G_1 \equiv_{\text{BLAKE3}} G_2$（免疫 Ken Thompson 后门），增量与全量编译逐比特等价（闭合 $\mathcal{T}_9$） | `Gift15`、`Gift44`、`Gift63`、`Gift64` | `Gift64`（全栈自举不动点与零漂移增量编译复合最优）· `Gift59`（6D 全局非支配前沿） | `SPEC-M5`（主） |
| **`G-19`** | 元闭环 3（人机零信任） | `decide("reason")` 有类型洞、`Outcome<T, E>` 诚实停机与 `Untrusted<Proposal>` 经证据格交运算 $\sqcap$ 由统一 Wall 2（`crates/gift-verifier/`）独立核验 | `Gift02`、`Gift21`、`Gift54`、`Gift63`、`Gift64` | `Gift64`（全局零信任核验、TCB 极小性与反空洞健全性复合最优）· `Gift59` | `SPEC-M7`（主）· `SPEC-M4` |
| **`G-20`** | 元闭环 4（信息论最优） | `ADR-071` 6 顶层正交构造、28 冻结词表与 136 条闭合 LL(1) 产生式在 6 维全局语言设计空间上严格支配历史双表层并位于全局帕累托前沿（闭合 $\mathcal{T}_2$/$\mathcal{T}_3$） | `Gift14`、`Gift56`、`Gift59_ParetoOptimalityFoundations`、`Gift60`、`Gift64` | `Gift59`（`giftV30_dominates_giftV24` + `giftV30_global_pareto_optimal`）· `Gift60` · `Gift64` | `SPEC-M5`（主）· `SPEC-M1` · `SPEC-M2` |

### 2.1 目标坐标的唯一归属契约（机器可执行）

`G-01`–`G-20` 的归属不得靠散文推理，必须由**类型化声明 + 双向机器门禁**保证。三层约定：

1. **权威载体是 Frontmatter，而不是表**：每份 `docs/spec/*.md` 必须显式声明两个数组——
   - `owns_goals`：本规范**承担主要形式化证明义务并拥有最终裁决权**的目标编号；
   - `covers_goals`：本规范**详细规约**的全部目标编号（含 `owns_goals` 与被协作者身份覆盖的部分）。
   - `covers_goals` 的语义严格排除“仅引述/仅索引”：总纲（`SPEC-CONST-00`）、信息架构（`SPEC-INFO-01`/`SPEC-INFO-02`）与本矩阵自身（`SPEC-M8`）一律声明 `[]`，不参与归属分配。
2. **上表是 Frontmatter 的人工投影**：`归属规范（主 / 协）` 列的 `SPEC-*` 集合必须与 `{S | 目标 ∈ covers_goals(S)}` 完全相等；`（主）` 项必须与 `owns_goals` 的持有者一致。
3. **五条不变量由 `giftc docs-sync` 强制**（实现见 `crates/gift-cli/src/ssot/ssot_sync.rs::verify_goal_ownership`，接入 `sync_monorepo_ssot` 硬门禁）：
   - **I1 完备且唯一**：$\biguplus_{S} \texttt{owns\_goals}(S) = \{G\text{-}01, \dots, G\text{-}20\}$（每个目标恰有一个主责规范，无遗漏无重叠）；
   - **I2 单调包含**：$\texttt{owns\_goals}(S) \subseteq \texttt{covers\_goals}(S)$；
   - **I3 全域覆盖**：$\bigcup_{S} \texttt{covers\_goals}(S) = \{G\text{-}01, \dots, G\text{-}20\}$；
   - **I4 投影一致**：§2 表格的 `归属规范` 列与 `covers_goals` 双向相等（散文不得脱离契约）；
   - **I5 编号合法**：任何越界编号（如 `G-21`、`G-00`）或未归属 `docs/spec` 的 `SPEC-*` 引用即失败。
   违反任一条即输出 `GOAL_OWNERSHIP_DRIFT` 并拒绝 `IN_SYNC` 结论。

   **适用范围（诚实边界）**：I1 的全域无缺口与 I3 的全域无真空仅在**至少一份规范声明了非空 `covers_goals`** 时生效；全部规范一律显式 `[]` 的轻量夹具仓（`docs-sync` 单测所用的临时单仓）只受 I0/I2/I5 约束。真实仓库的非空性由 `ssot_sync::goal_ownership_tests::real_repo_goal_ownership_is_consistent` 独立强制（断言覆盖声明总量 $\ge 20$），因此“清空全部声明以规避门禁”会被测试而非门禁拦下。

> **迁移说明**：在引入本契约前，`M1`–`M5` 头部曾以散文声明“覆盖 `G-xx`”，其中 `SPEC-M2` 误引第 2 跳完备性坐标 `G-07`、`SPEC-M3` 误引 `G-07`/`G-10`/`G-19`、`SPEC-M4` 声称覆盖 `G-08`–`G-18` 而实际只规约第 2 跳、`SPEC-M6`/`SPEC-M7` 缺失声明。全部四类偏差（含 `SPEC-M7` 的 `owns_goals: [G-13, G-14, G-15, G-16, G-19]` 与 `covers_goals: [G-06, G-12, G-13, G-14, G-15, G-16, G-19]`）均已按上表收口，并由 `I4` 防止复发。

### 2.2 形式化帕累托最优证明族（`Gift59`–`Gift64`）与历史缺口闭合

为消除以往仅证“单点健全/完备”而未机械证明“无严格支配替代方案（Pareto Undominated）”的结构缺口，新增六项形式化帕累托最优与全链闭合模块（`Gift59`–`Gift64`，并由 [`scripts/check_pareto_16cell.py`](../../scripts/check_pareto_16cell.py) 独立机检），逐跳并全局覆盖 `G-01`–`G-20`：

1. **`Gift59_ParetoOptimalityFoundations`（多目标帕累托理论与 6D 全局语言前沿）**：形式化严格多目标帕累托偏序、正权重标量化最优性，并在 6 维全局语言设计空间（`Soundness`、`Expressiveness`、`ParseDeterminism`、`TcbMinimality`、`Ergonomics`、`SelfHostability`）上证明 `Gift v3.0 (ADR-071)` 严格支配历史双表层设计（`giftV30_dominates_giftV24`）且位于全局非支配帕累托前沿（`giftV30_global_pareto_optimal`）。
2. **`Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`（Hop-1 全链与 4D 帕累托最优，闭合 $\mathcal{T}_2$/$\mathcal{T}_3$）**：覆盖 `G-01`–`G-04`，机械化 `ADR-071` 六顶层正交构造（`type`/`entity`/`fn`/`port`/`unit`/`use`）的确定性 LL(1) 分派、展开保真、Felleisen 宏观可表达完备性与不可约性（$\mathcal{T}_2$），以及 Hop-1 4D 帕累托最优（`hop1_g04_pareto_optimal`，闭合 $\mathcal{T}_3$）。
3. **`Gift61_Hop2_StaticSemanticsParetoAndFullChain`（Hop-2 全链与 4D 帕累托最优）**：覆盖 `G-05`–`G-08`，机械化双向 Rank-1 HM + 5 项最小封闭名义协议唯一性、证据格交运算 $\sqcap$ 反空洞健全性、可判定验证诚实边界，以及 Hop-2 4D 帕累托最优（`hop2_g08_pareto_optimal`）。
4. **`Gift62_Hop3_LoweringDistributedParetoAndFullChain`（Hop-3 全链与 4D 帕累托最优，支撑 $\mathcal{T}_9$）**：覆盖 `G-09`–`G-12`，机械化 `GFCBOR1` 与恢复标签规范编码单射（`hop3_g09_canonical_unique`）、`Outcome<T, E>` 四态恢复格重试安全与崩溃检查点双模拟（`hop3_g10_outcome4_sound`）、`while ... decreases` 良基停机界与 `with_lease` 全路径精确一次清理（`hop3_g11_wf_termination`），以及 Hop-3 4D 帕累托最优（`hop3_g12_pareto_optimal`）。
5. **`Gift63_Hop4_MachineWall2ParetoAndFullChain`（Hop-4 全链与 4D 帕累托最优，支撑 $\mathcal{T}_8$）**：覆盖 `G-13`–`G-16`，机械化逐比特 DST 确定性重放（`hop4_g13_bit_exact_unique`）、统一 Wall 2（`crates/gift-verifier/`）核验与 `core_m0::verified_index` + Zone C 污点防火墙健全性（`hop4_g14_wall2_sound`）、加权燃料终止与含 `const N`/外部类型的 16 KiB 静态栈界（`hop4_g15_fuel_stack_complete`），以及 Hop-4 4D 帕累托最优（`hop4_g16_pareto_optimal`）。
6. **`Gift64_Grand16CellAndParetoMasterTheorem`（全局 16 格 + 4 元闭环总定理，闭合 $\mathcal{T}_2$/$\mathcal{T}_3$/$\mathcal{T}_8$/$\mathcal{T}_9$）**：组合 `Gift59`–`Gift63` 证成 `grand_16cell_full_chain_and_pareto_master`，在 `Fin 4 × Fin 4` 全部 16 格与 4 项元闭环（`G-17`–`G-20`）上建立零空洞全链复合健全性与全局多目标非支配帕累托前沿。

## 3. 30 门交叉学科理论基石（`T-01`–`T-30`）

1. **T-01** Curry-Howard 同构（`always`/`keep`/`check`）· **T-02** Knuth LL(1) DPDA（`Gift14`, `Gift56`, `Gift60`）· **T-03** Hindley-Milner 与 Robinson MGU（`Gift32`, `Gift61`）· **T-04** 精化类型（`Gift22`, `Gift54`, `Gift61`）· **T-05** Tait-Girard 逻辑关系强规范化（`Gift38`）· **T-06** Reynolds 参数化与自由定理（`Gift46`）· **T-07** Plotkin-Pretnar 代数效应（`Gift04`, `Gift62`）· **T-08** Girard 线性/仿射逻辑（`Gift47`, `with_lease`, `Gift62`）· **T-09** 分离逻辑帧规则（`Gift39`, `Gift53`）· **T-10** Perceus 精确引用计数与 FBIP（`Gift03`, `Gift57`, `Gift63`）· **T-11** Maranget 模式决策矩阵（`Gift28`）· **T-12** CompCert 前后向遍模拟（`Gift10`, `Gift48`, `Gift58`, `Gift64`）· **T-13** 抽象解释（`Karr ⊗ Octagon ⊗ Interval`, `ADR-060`, `Gift61`）· **T-14** Knaster-Tarski CHC 不动点与假设–保证（`Gift40`）· **T-15** MARCO 最小不可满足子集（`Gift31`, `Gift61`）· **T-16** Gödel/Turing/Rice 第一定律对角线界限（`Gift41`, `Gift55`, `Gift64`）· **T-17** Shannon 信源–信道编码与 Kraft-McMillan（`Gift56`, `Gift60`）· **T-18** Kolmogorov 描述复杂度与 MDL（`Gift56`, `Gift59`, `Gift60`, `Gift64`）· **T-19** Noether 守恒律（`keep`, `Gift53`）· **T-20** 自由阿贝尔群 $\mathbb{Z}^k$ 量纲代数（`unit`, `Gift08`）· **T-21** Goguen-Meseguer IFC/TINI 无干涉（`Gift07`）· **T-22** 恒定时间密码安全（`Gift07`）· **T-23** Merkle 树与 SLSA 供应链绑定（`Gift44`, `Gift19`, `Gift63`）· **T-24** CAP 与 BFT $3f+1$ 定律（`Gift42`）· **T-25** CALM 单调性定理（`Gift06`, `Gift62`）· **T-26** 多方会话类型 MPST（`Gift06`, `Gift47`）· **T-27** Lamport 时钟、向量因果序与 WF1 公平性（`Gift26`, `Gift43`, `Gift62`）· **T-28** DBSP 增量 Z-Set 微积分（`Gift25`, `Gift62`）· **T-29** 双向透镜（`GetPut`/`PutGet`/`PutPut`, `Gift33`, `Gift62`）· **T-30** Salsa 2022 早停截断增量记忆化（`Gift18`, `Gift61`, `Gift64`）。

## 4. 香农最优编码与冯·诺依曼自举试炼场

- **香农信源–信道最优**：完整 `ADR-071` 单一正交表层文法（6 项顶层构造 + 28 冻结词表 + 136 条闭合零冲突 LL(1) 产生式，经 [`scripts/check_ll1_grammar.py`](../../scripts/check_ll1_grammar.py) 机械验证）满足即时前缀无歧义性；`llms.txt` 顶部内联 `< 450` Token 实用语法与反模式速查卡；在文法约束解码（GCD，v1.1+）下基于 LL(1) 预测表实现 $O(1)$ 下一 Token 掩码计算。
- **冯·诺依曼自举试炼场**（`tests/conformance/crucible/`，共 6 份规范基准文件）：
  1. `tests/conformance/crucible/wall2_gfc1_verifier.gift`（`CRUCIBLE-01`，Zone A）—— Wall 2 `GFC1 v2` 证明 DAG 核验器（有界 `for`/`while ... decreases`、`Err(...)?` `Never` 早退、`let`/`var` 局部累加器与 `SH-3` 区间索引）；
  2. `tests/conformance/crucible/workspace_governance.gift`（`CRUCIBLE-02`，Zone B）—— 工作区租约（`with_lease`）与影响图 BFS 治理引擎（纯值方法 + `LValue` `<-` Perceus 原地复用、`[:]` 映射、语句级 `if` 与 `match ... when` 守卫）；
  3. `tests/conformance/crucible/escrow_clearing_noether.gift`（`CRUCIBLE-03`，Zone A+B）—— 多方托管清算（`unit USD`、`entity` + `always`/`keep`、`_` 私有规则、`Untrusted<USD>`、`round(..., HalfEven)` 与 `within 3s`）；
  4. `tests/conformance/crucible/lexer_fsm.gift` —— 确定性词法状态机（28 冻结词表、`var` + `<-`/`+=`/`-=`、显式 `while ... decreases` 与有界 `for`、零 `@`/零 `;`）；
  5. `tests/conformance/crucible/ledger_transition.gift` —— 含 `keep` 守恒与 `round` 显式舍入的账本状态跃迁；
  6. `tests/conformance/crucible/risk_rule_engine.gift` —— 含 `port` 外部边界 + `within` 预算、重入防护、穷尽 `match`（含 `when` 守卫）与 `Outcome<T, E>` 的风控规则引擎。

## 5. 30 门理论 → 冻结前端硬规则（可判据映射）

§3 只给出理论**引用**，本节给出每门理论在表层语法与静态语义上**派生出的可判定规则**。这是“理论不再只是装饰”的唯一判据：每一行都必须能指向一条可被门禁或类型检查器机械执行的约束，或明确标注为“未落地”。

### 5.1 第一批 10 门（构造与可读性的物理/认知下界）

| 编号 | 理论 | 冻结为前端硬规则（可判据） | 仓内锚点 |
| :---: | :--- | :--- | :--- |
| **`TR-01`** | 诺特（对称 ⇔ 守恒） | 守恒优先由**对称资源流**表达（`amt: from -> to` 形式的结构性转移），`keep` 只保留真正非平凡的全局业务守恒；能用对称表达却手写两遍者视为设计债 | `SPEC-M2` §2、`Gift53` |
| **`TR-02`** | 米田引理（对象即其态射族） | 模块边界统一为**提供/依赖态射对偶**：`entity`/`type` 公开契约 = Provide，`port` = Require，5 项封闭名义协议（`Eq`/`Ord`/`Hash`/`Codec`/`Add`）= 纯态射契约；不引入开放 `interface`/`trait` 碎片 | `SPEC-M2` §1、`SPEC-M4` §1 |
| **`TR-03`** | 吉拉尔线性逻辑 | 可复制纯信息 `Value` 与**恰好消费一次**的线性资源（`with_lease` 词法租约作用域）在类型层原生区分；双花/漏补偿/凭证丢失在类型层不可写出 | `Gift47`、`Gift62`、`SPEC-M4` §2.3 |
| **`TR-04`** | 塔斯基（对象语言 / 元语言分层） | `always`/`keep`/`decreases` 构成**元语言谓词与测度子集**：纯值、必停机、零分配、零副作用；禁止在其中调用有副作用函数、修改外部状态或读取运行期时钟 | `SPEC-M4` §1、`E-VER-INVARIANT-BROKEN-AT-CALL` |
| **`TR-05`** | 弗雷格组合性 | **组合不变性**：任意代码片段剥离外层上下文后语义 100% 不变。`let`（不可变绑定）、`var`（局部可变槽位）与 `LValue` 限定的 `<-`/`+=`/`-=`（状态跃迁）在任何作用域下含义恒定 | `SPEC-M2` §2、`ADR-071` §3、`E-PAR-IMMUTABLE-REBIND` |
| **`TR-06`** | 兰道尔（擦除是唯一有代价操作） | **显著性 ∝ 不可逆性**：可逆纯操作（`let`、`\|>`、`.`）零摩擦隐身；一切信息擦除/不可逆动作（`var` 与 `<-`/`+=`/`-=`、`port` 写入、`round`、`decide("reason")`、`?`）必须带显式视觉标记 | `SPEC-M2` §2–§3、`SPEC-M1` §2 |
| **`TR-07`** | 阿什比必要多样性 | 内部机械扰动（溢出/越界/悬垂/对齐）多样性由编译器**全部吸收**，人类控制度 = 0；外部扰动固定为唯一四态恢复格 **`Outcome<T, E> = Ok \| Fail \| Cancel \| Halt`**（成功 / 可重试业务失败 / 取消 / 不可重试停机），少于 4 态即违反控制律下界 | `SPEC-M4` §2.2、`Gift62`、`Outcome<T, E>` |
| **`TR-08`** | 西蒙有限理性 + 考恩 $4\pm1$ | **单行工作记忆组块深度 $\le 4$**：读懂一行所需并发心智组块（字段集、隐式位宽、挂起位置、`let`/`var`/`<-` 语义、隐式错误通道）不得超过 4 | `SPEC-M2` §3、`SPEC-M7`（禁手写位宽） |
| **`TR-09`** | 机制设计（激励相容） | **诚实必须是最省力路径**：保留强不变式的代价不得高于删弱它（歧义处提供 `decide("reason")` 有类型洞与 `check ... else` 运行期守卫作为出口），否则必然诱发“删弱律法讨好编译器” | `SPEC-M4` §4、`E-VER-NONLINEAR-UNPROVED`（`HB-01`） |
| **`TR-10`** | 戴克斯特拉构造即正确 | 正确性前移：守恒、防双花、防泄漏、防重入、防死锁由 **`TR-01`+`TR-03`+`TR-06`+`TR-04`+`TR-07` 构造性保证**；SMT 与 Wall 2 只承担剩余非平凡数值契约 | `SPEC-M4` §1、`Gift55`、`Gift61` |

### 5.2 第二批 10 门（边界、单调性与膜结构）

| 编号 | 理论 | 冻结为前端硬规则（可判据） | 仓内锚点 |
| :---: | :--- | :--- | :--- |
| **`TR-11`** | 帕纳斯信息隐藏 | `entity` **永不泄露存储与拓扑秘密**（禁 `#[sql]`、分片键、RPC 与 `@` 注解）；存储/拓扑秘密 100% 锁死在 `port` 外部能力边界与 Zone C 适配器层 | `SPEC-M2` §1、`SPEC-M4` §1（`FE-04`）、`SPEC-M6` §2.1 |
| **`TR-12`** | Knaster–Tarski + CALM | 被识别为**半格单调**的律法（`keep count >= old(count)`、只增账本、集合并）自动获得无锁/零共识/抗分区编译形态；非单调律法不得伪装单调 | `Gift06`（CALM）、`Gift40`（不动点）、`Gift62` |
| **`TR-13`** | 结构归纳 / 数据类型泛型 | 类型宇宙封闭（`type` 积 + 和 + `unit` 量纲 + 定界容器）下，`Eq`/`Ord`/`Hash`/`Codec`/`Diff`/`Lens` 由编译器**结构归纳自动合成**；永久零 `@` 宏、零构建期 RCE | `SPEC-M1` §2（禁 `@`）、`Gift28` |
| **`TR-14`** | 亚历山大模式语言（强中心律） | `giftc fmt` 在每个 `entity` 内强制**规范尺度分层序**：字段（核）→ `always`/`keep`（法）→ `_私有规则`（内壳）→ 公开变迁（外壳），视线由最稳定数学核滑向外层接口 | `SPEC-M2` §4 |
| **`TR-15`** | 卡尼曼双系统 | **视觉显著性 ∝ 语义危险度**：高危动作（`var`/`<-`、`check ... else`、`port`、`with_lease`、`within`、`round`、`decide("reason")`、`?`）必须带 System-1 级视觉锚点，审阅者无需逻辑推理即可在 50 ms 内定位全部风险点 | `SPEC-M1` §2、`SPEC-M2` §2–§3 |
| **`TR-16`** | 相对论光锥 + 兰波特时钟 | **表层永久禁止环境全局时间函数**；物理时间只能经 `port`（`Clock`）或因果超时边界 `within d` 进入，保证实体内演算处于纯逻辑因果序、可逐比特重放 | `SPEC-M4` §2、`Gift43` |
| **`TR-17`** | HoTT 单价公理 | 跨版本演化由编译器可核验的**双向同构/透镜元数据**承担（零 `@` 注解）：旧版本已证的 `always`/`keep` 与存量数据沿同构自动输运，消灭手写迁移脚本 | `SPEC-M3` §3、`Gift33`、`Gift62` |
| **`TR-18`** | 免疫系统 / 反脆弱膜 | 五层隔离膜各司其职：畸形字节 → `rowan` `ErrorNode`；外部脏输入 → `Untrusted<T>`；跨挂起旧状态 → 只读 `StaleSnapshot<E>`（写入须经 `OccHandle<E>`）；不可判定非线性 → `HB-01`；不可恢复断连/故障终态 → `Outcome::Halt` 锁定膜（禁静默重试与降格） | `SPEC-M4` §2.2、`SPEC-M6` §2.3、`SPEC-M7` |
| **`TR-19`** | 伽罗瓦连接 | 一切“编译器自动算出”（位宽收缩、静态栈深、效应闭包、污点格、良基秩）统一建模为显式 $(\alpha, \gamma)$：$\gamma(\alpha(c)) = c$ 处静默擦除开销；$\gamma(\alpha(c)) \supsetneq c$ 处必须点名缺失信息（反例或守卫），禁黑盒启发式 | `SPEC-M4` §1（Phase 2）、`Gift22`、`Gift61` |
| **`TR-20`** | 冯·诺依曼自复制 | **不动点验真**：用 Gift 自身语法写出 Wall 2 内核与工作区治理引擎；凡写这 300–500 行时卡手之处，即唯一值得修的语法缺陷 | `tests/conformance/crucible/`、`SPEC-M5` §3 |

### 5.3 第三批 10 门（类型论、格论与编码下界）

| 编号 | 理论 | 冻结为前端硬规则（可判据） | 仓内锚点 |
| :---: | :--- | :--- | :--- |
| **`TR-21`** | Curry–Howard–Lambek | `Never`（$\bot$）与 `()`（$\top$）为一等类型；`check cond else { e }` 仅需 $\Gamma \vdash e : \bot$，由爆炸原理自动保证早退，**禁止**为其写特例控制流硬编码 | `SPEC-M2` §3、`E-TYP-GUARD-MUST-BE-NEVER` |
| **`TR-22`** | 雷诺兹参数多态 / 免费定理 | 纯泛型代码**永久封禁运行期 `Any`/`typeof`/向下转型**（`E-TYP-NO-RUNTIME-TYPE-INSPECT`），使 `FE-04` 边界签名免费附带参数化不变量 | `SPEC-M4` §1 |
| **`TR-23`** | 分离逻辑帧规则 | 变迁只改 `memo` 时，写足迹 $\text{Footprint} = \{\text{memo}\}$，**仅重验足迹相交律法**，其余由帧规则免证保留；Wall 2 复杂度从 $O(\lvert\text{Entity}\rvert)$ 降至 $O(\lvert\text{Touched}\rvert)$ | `SPEC-M4` §2、`Gift39`、`Gift53` |
| **`TR-24`** | 构造主义 BHK 解释 | 所有静态拒绝码**必须携带构造性见证**（具体违反的字段赋值、具体漏匹配构造子、具体最短依赖环），消灭“无法证明”式黑盒报错 | `SPEC-M5` §1（`--llm-compact` 反例字段）、`Gift31`、`Gift61` |
| **`TR-25`** | 精化演算 | `ADR-071` 将 `decide("reason")` 锁定为专用表达式层有类型洞（`DecideHole`），允许在洞未实现前即锁定外层类型与契约骨架，支持自顶向下可验证增量开发（同时经证据格交运算 $\sqcap$ 阻断 `Proven` 越级证明） | `SPEC-M4` §4、`SPEC-M5` §1.2、`Gift54` |
| **`TR-26`** | 格林认知维度（6 把尺子） | 低黏滞（零列对齐、尾逗号、内部零标注、别名）；零隐藏依赖（`let`/`var`/`<-` 分野 + `FE-04` + 禁 `Clock.now()`）；抗过早承诺（禁手写位宽 + `decide("reason")` 洞）；抗笔误（$\ge 2$ 字段强制具名 + 零字段遮蔽）；渐进可评估（`rowan` 0-panic + `decide("reason")` 半成品可跑）；高领域贴近（`100USD`、`0 < amt <= buyer`、对称资源流） | `SPEC-M1`–`SPEC-M3` 全节 |
| **`TR-27`** | 伯克霍夫格论 | 语言内 **5 套属性全部公理化为有界格**（分区格、可见性格、证据格 `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` 交运算 $\sqcap$、恢复格 `Outcome<T, E>` 并运算 $\sqcup$、安全乘积格）；`if`/`match` 多分支汇合由格运算唯一决定，与书写顺序无关 | `SPEC-M4` §2、`Gift54`、`Gift61` |
| **`TR-28`** | 最小描述长度（MDL） | 增删 1 个关键字或产生式的唯一客观判据是 $\Delta L_{\text{total}} = \Delta L(G) + \Delta \sum_{p} L(p \mid G) < 0$（模型长度 + 真实程序集编码长度），**不是**只看 $L(G)$ 最小；双表层、`:` 缩进双模式、`;` 分号、尾随闭包、手写位宽因 $\Delta L_{\text{total}} > 0$ 被永久切除 | `SPEC-CONST-00`、`ADR-066`、`ADR-071`、`Gift59`、`Gift60` |
| **`TR-29`** | 区域演算 + SSA 支配 + Perceus | 唯一保留 `{ ... }` 词法块与 `with_lease` 词法租约、禁 `goto`、禁逃逸可变引用、禁局部 `port` 闭包逃逸 ⇒ 零生命周期标注（0 个 `'a`）下用纯区域推断 + `rc == 1` 就地复用生成零 `unsafe` 零堆分配 Zone A 码 | `SPEC-M7`、`Gift57`、`Gift63` |
| **`TR-30`** | 30 门理论合流（冻结宪法） | 六维宪法见 §1：`ADR-071` 6 顶层正交构造（`type`/`entity`/`fn`/`port`/`unit`/`use`）+ 28 冻结词表 + 136 条闭合零冲突 LL(1) 产生式 + `let`/`var`/`LValue` `<-` 分区 + `if`/`else`/`when`/`while ... decreases`/`with_lease`/`decide("reason")` + `Outcome<T, E>` 与证据格交运算 $\sqcap$ + 统一 Wall 2 与 `Gift01`–`Gift64` 全链及帕累托闭环 | §1、`SPEC-CONST-00`、`Gift64` |

### 5.4 合流总纲（一段话，不放宽任何数值）

> 用 **诺特对称流 + 吉拉尔线性租约 + 塔斯基单调性**把正确性前移为“构造即正确”；用 **兰道尔擦除显著性 + 卡尼曼 System-1 锚点 + 考恩 $\le 4$ 组块**锁死人类瞬时可读性；用 **米田对偶 + 帕纳斯变化轴 + 伽罗瓦连接**锁死模块与推导边界；最后用 **冯·诺依曼自举**（Gift 写出自己的 Wall 2 内核）与 **`Gift59`–`Gift64` 形式化帕累托最优证明族**完成不动点验真。

**诚实边界**：`TR-01`（对称资源流）、`TR-12`（半格单调 CRDT 编译）、`TR-13`（结构归纳自动合成）、`TR-25`（`decide("reason")` 局部后置契约）目前在仓内**尚无完整端到端实现**；它们不构成已交付能力，实现状态以 `crates/` 实测为准，禁止把本节当作实现证明。

## 6. 十条不可约主定理（$\mathcal{T}_1$–$\mathcal{T}_{10}$）与第十一条诚实划界

`G-01`–`G-20` 是**覆盖单元**（跳 × 公理），$\mathcal{T}_1$–$\mathcal{T}_{10}$ 是**命题单元**（要证的定理本身）。二者不是同一编号空间的替代关系：一个 $\mathcal{T}$ 可横跨多个 `G` 单元，一个 `G` 单元也可被多条 $\mathcal{T}$ 支撑。演进把控的唯一提问方式是：**“它推进了 $\mathcal{T}_1$–$\mathcal{T}_{10}$ 里的哪一条？”**——推进则做，不推进一律砍掉。

| 定理 | 名称 | 形式化命题（要证什么） | 方法 | 证成后永久锁死 | 主要 `G` 单元 | 当前诚实状态 |
| :---: | :--- | :--- | :--- | :--- | :--- | :--- |
| **$\mathcal{T}_1$** | 物理词法与即时前缀码 | $\forall S \in \Sigma_{\text{UTF-8}}^*$：物理预检 $\Phi$ + `ADR-071` 136 条闭合零冲突 LL(1) 文法 + Pratt 优先级 + `rowan` CST 构成满足 Kraft–McMillan 不等式的 $O(\|S\|)$ 即时前缀无歧义码，0-panic、零词法反馈、零 Bidi 错位，且 $\text{reconstruct}(\text{parse}(S)) = S$ | 自动机理论 + 良基归纳 | 任意字节输入下句法绝对无歧义、线性时间、零崩溃、字节无损 | `G-01`、`G-04` | `scripts/check_ll1_grammar.py` 机检 136 产生式 0 冲突；`Gift14`/`Gift56`/`Gift60` 齐备，待活体 `lake build` |
| **$\mathcal{T}_2$** | 6 正交构造完备且不可约 | `ADR-071` 6 顶层正交构造 $\mathcal{B}_6 = \{\texttt{type}, \texttt{entity}, \texttt{fn}, \texttt{port}, \texttt{unit}, \texttt{use}\}$ 满足：完备（任意受效应与不变式约束的规格可保结构编码）+ 不可约（$\forall c_i \in \mathcal{B}_6,\ \mathcal{L}\setminus\{c_i\} <_{\text{macro}} \mathcal{L}$） | Felleisen 宏观可表达性 + 代数语义 | 语法不含任何业务意图却能承接一切意图，且 6 构造一个不能少 | `G-03`、`G-20` | 已由 `Gift59` + `Gift60` + `Gift64` 完成形式化不可约性与帕累托闭合，待活体 `lake build` |
| **$\mathcal{T}_3$** | 香农信源–信道帕累托最优 | 语法要素二分：零检错废话 $H(t\mid\text{Intent})=0 \wedge \text{Detect}(t)=0$ 的表层编码长度严格 0 bit；保留的 28 冻结词表与 136 条闭合 LL(1) 产生式均落在 $R^*(D)$ 与 6D 全局帕累托前沿，实现错误半径 $=1$ 与 10 行切片 $D_{\text{local}}=0$ | 信源/信道编码 + 率失真 + 多目标帕累托 | 用数学终结“越短越好 vs 越好懂”之争 | `G-20`、`G-04` | 已由 `Gift56`/`Gift59`/`Gift60`/`Gift64` 闭合形式化前沿并由 `scripts/check_pareto_16cell.py` 独立机检；经验认知基线待 `Gift-Eval-50`（v1.1+） |
| **$\mathcal{T}_4$** | 两相语义可判定与安全 | Phase 1（双向 Rank-1 HM + 效应行 + 5 项封闭名义协议 + 禁多态递归）零 SMT 必终止且产出唯一主类型；进展与保型：`with_lease` 闭包不逃逸、`StaleSnapshot<E>` 禁直写（须经 `OccHandle<E>`）、`Secret<T>` 满足 TINI 且禁入插值、守卫无部分移动 | 结构操作语义 + 逻辑关系 + IFC 格 | 类型检查 100% 可判定且亚 50 ms | `G-05`、`G-06` | `Gift32`/`Gift53`/`Gift61` 齐备，待活体 `lake build` |
| **$\mathcal{T}_5$** | 精确数值、$\mathbb{Z}^k$ 量纲与最优布局 | 量纲消去（0 运行开销）；`I256` 单舍入 + 显式余数 $\sum a_i + \rho = \text{total}$；`Karr ⊗ Octagon ⊗ Interval` 上 $N$ 元守恒合成位宽永不溢出且对齐降序 `#[repr(C)]` 达最小体积；越界 `QF_NIA` 强制 fail-closed | 多面体抽象解释 + 自由阿贝尔群 | 兼得数学精确、极限压缩与零静默溢出 | `G-08` | `Gift08`/`Gift22`/`Gift61` 齐备，待活体 `lake build` |
| **$\mathcal{T}_6$** | 事务原子性与崩溃并发双模拟 | 不变式原子性：跃迁启动后至闭合前静态禁绝可观察 `port` 与重入；崩溃/超时双模拟：`within d` + `while ... decreases` + `with_lease` + `PersistedCps<S>` + `Outcome<T, E>` 四态恢复格 + 拉取式 `\|>` 与参考语义弱双模拟，有界超时无死锁且首错/取消点一致 | Hoare 逻辑 + 定时会话类型 + 弱双模拟 | 并发、挂起、断电与超时绝不撕裂不变式 | `G-10`、`G-11` | `Gift53`/`Gift05`/`Gift62` 齐备，待活体 `lake build` |
| **$\mathcal{T}_7$** | 证据格防空洞证明（Anti-Vacuity）与 de Bruijn TCB | $\text{Ev}(f) = \text{SelfEv}(f) \sqcap \bigsqcap_{g \in \text{Call}^*(f)} \text{Ev}(g)$，传递依赖中任何 `decide("reason")` 洞阻断 `Proven`；全仓唯一独立极小 `crates/gift-verifier/`（`{syn, sha2, blake3}`）直接解析最终 Rust-0 `.rs`（含 `core_m0::verified_index`、`while`/`loop`/方法递归拦截及 `const N`/外部类型静态栈计账）并在 $O(\|P\|)$ 内复验 `GFC1 v2` | 格论 + 翻译验证 | 前端或求解器有 Bug 也绝过不了 Wall 2 | `G-14`、`G-19` | `Gift54`/`Gift63`/`Gift64` + `crates/gift-verifier/` TCB 统一，待活体构建复测 |
| **$\mathcal{T}_8$** | 全栈语义等价双模拟 | 对任意良类型且过 Wall 2 的 $P$：$\llbracket P\rrbracket_{\text{Surface}} \approx \llbracket \mathcal{E}(P)\rrbracket_{\text{CoreIR}} \approx \llbracket \text{VM}(P)\rrbracket_{\text{gift-vm}} \approx \llbracket \text{Rust0}(P)\rrbracket_{\text{rustc -O3}}$，且 Zone A 静态栈深 $\le 16$ KiB | 遍模拟 + 跨跳双模拟 | 表层写并证出的语义逐比特等于机器码 | `G-13`、`G-17` | 已由 `Gift48`/`Gift55`/`Gift57`/`Gift58`/`Gift63`/`Gift64` 闭合全栈双模拟与主定理，待活体全量构建复测 |
| **$\mathcal{T}_9$** | 增量等价、诊断极小与零漂移演化 | `GFI1` 早停与全量编译逐比特等价且 `SyncSet` 把语法错误爆炸半径锁进单 `{}`；诊断输出 1-极小 MARCO MUS + 真实反例 + 零 IR 泄漏；`blake3` 覆盖 100% 生产 Rust 且 `migrate` 满足 $\text{CoreIR}(\text{after}) = \text{CoreIR}(\text{before})$ | 数据处理不等式 + MUS + 哈希承诺 | IDE/诊断/文档/证明/迁移 100% 忠实 | `G-12`、`G-09`、`G-18` | 已由 `Gift18`/`Gift31`/`Gift33`/`Gift44`/`Gift62`/`Gift64` 闭合形式化等价证明；`SPEC-M7` 目标归属已收口，待 `docs-sync` 全量实测 |
| **$\mathcal{T}_{10}$** | 不可判定边界诚实闭合 | 严格给出 5 类不可能性下界（停机/Rice/`QF_NIA`、规约–意图鸿沟、外部预言机漂移、硬件/`rustc` TCB、CAP/FLP/两将军），并证明“可证区 $\mathcal{T}_1..\mathcal{T}_9$ $\sqcup$ 显式诚实边界 $\text{HB-*}/\text{DEL-*}$ = 全空间” | 对角线法 + 分布式下界 | 消灭一切虚假宣称与隐藏假设 | `G-07`、`G-20` | `Gift41`/`Gift55`/`Gift64` 齐备，待活体 `lake build` |
| **$\mathcal{T}_{11}$** | 人机可用性的诚实划界（`Track J`） | **可证侧**（可机械判定的可用性判据）：LL(1) 冲突数 $=0$（136 条闭合产生式）、6 顶层正交构造与 28 冻结词表、单行 AST 深度上界、诊断 $\varepsilon$-半径 $=1$、`--llm-compact` 单条 $\le 40$ Token、`llms.txt` $< 800$ Token（内联速查卡 $< 450$ Token）。**不可证侧**：真实开发者与模型的实际认知负荷、零样本幻觉率、“最好写”的主观排序——只能由 `Gift-Eval-50`（v1.1+）盲测给出**经验证据**，不构成定理 | 可判定判据 + 经验基准协议 | 禁止把经验结论伪装成定理；禁止用主观偏好否定可证判据 | `G-20` | 可证侧已由 `check_ll1_grammar.py`、`check_pareto_16cell.py` 与 `Gift59`/`Gift60`/`Gift64` 机检与形式化闭合；不可证侧待 `v1.1+` 基准实测 |

### 6.1 剩余实证验证门禁（按当前仓态追踪）

1. **形式化证明活体核验（$\mathcal{T}_1$–$\mathcal{T}_{10}$）**：`Gift01`–`Gift64`（含闭合 $\mathcal{T}_2$/$\mathcal{T}_3$/$\mathcal{T}_8$/$\mathcal{T}_9$ 与四跳/全局帕累托最优证明族 `Gift59`–`Gift64`）已完成规范层与全链矩阵对齐，仍须经活体 `lake build` 确认全量 0 `sorry` / 0 `axiom` 机器核验闭环。
2. **Wall 2 TCB 与全工作区实测（$\mathcal{T}_7$–$\mathcal{T}_9$）**：全仓 Wall 2 TCB 已统一收口至 `crates/gift-verifier/`（`{syn, sha2, blake3}`），并纳入 `core_m0::verified_index`、`while`/`loop`/方法递归拦截及 `const N`/外部类型栈计账要求，仍须经活体 `cargo test --workspace`、`cargo test -p gift-verifier` 与 `giftc docs-sync --verify-ssot` 复判零漂移闭环。
3. **人机经验基线（$\mathcal{T}_{11}$ 不可证侧）**：真实开发者与模型认知负荷、零样本准确率与诊断修复率待 `v1.1+` `Gift-Eval-50` 盲测补齐经验证据。

> **编号纪律**：$\mathcal{T}_{11}$ 原名 `Track J`，是与 $\mathcal{T}_1$–$\mathcal{T}_{10}$ 并列的“诚实划界定理”，纳入统一编号空间以消除无载体孤证。$\mathcal{T}_{11}$ 的可证侧条款与本规范 §5 的 `TR-08`/`TR-26` 判据同源，不另立标准。

## 7. 四跳四公理推导与认识论诚实分层

### 7.1 为什么恰好是 4 跳 × 4 公理 = 封闭 16 格证明网

任何语言将人类意图转化为物理机器执行，必须且仅须经历 **4 次不可约信息载体相变**：

$$I \text{（意图）} \xrightarrow{\;f_1\;} S \text{（源码字节）} \xrightarrow{\;f_2\;} T \text{（语法树）} \xrightarrow{\;f_3\;} C \text{（已证语义核）} \xrightarrow{\;f_4\;} M \text{（物理裸机）}$$

对任意带结构映射 $f_k : X \to Y$，全部正交问题由 **3 条纯数学映射公理（唯一性、保真性、完备性）+ 1 条物理资源公理（最优性）** 穷尽。四跳首尾复合 $F = f_4 \circ f_3 \circ f_2 \circ f_1$ 将 `G-01`–`G-20` 静态封闭约束为非重言式端到端双模拟与全局帕累托最优总定理（`Gift48` + `Gift53`–`Gift64`）。

### 7.2 认识论诚实分层与双半圆方法论

| 层级 | 占比 | 验证机制 | 代表范围 |
| :--- | :---: | :--- | :--- |
| **1. 纯机器可检定理** | **~80%** | Lean 4.36.0 (`P1`) 0 `sorry` / 0 `axiom` | LL(1)、Pratt、CST、HM 可判定、进展保型、Maranget、量纲、位宽对齐、帧规则、Wall 2、全栈双模拟与四跳/全局帕累托前沿（含 `Gift48`、`Gift53`–`Gift64`） |
| **2. 带显式前提的条件定理** | **~10%** | 固定前提下的归约/反例证明 | `G-03`/`G-04`（相对参考演算 $\lambda_{\text{Ref}}$ 的 6 构造不可约归约与错误半径 $=1$、`D_{\text{local}}=0` 下的香农信道极小性，由 `Gift59`/`Gift60`/`Gift64` 显式编码前提） |
| **3. 物理与经验前沿** | **~10%** | `HB-*` 诚实边界 + 双半圆自举证伪 | 考恩 $4\pm 1$ 组块、人类直觉、硅片 SEU/Spectre、`rustc`/LLVM TCB；必须靠“上半圆演绎闭环 + 下半圆自举实战”联合验真 |

> **非唯一性与外部双轴**：即使 20 项证明目标全部闭合，语法仍只在同构意义下唯一，并在冲突权衡上形成帕累托前沿曲线（`TD-1`–`TD-5`，由 `Gift59`–`Gift64` 形式化刻画）；单程序四跳之外存在两条横切外部轴——**时间演化轴（$t \to t'$）**与**多主体物理工作区轴（Multi-Agent Workspace，由 `crates/gift-ops` 承载）**。

## 知识图谱关联边

- `[depends_on]` $\to$ [SPEC-00 语言宪法与冻结数值总账](./00_CONSTITUTION_AND_NUMBERS.md)
- `[refines]` $\to$ [SPEC-M4 静态语义、两相证明与安全规范](./M4_SEMANTICS_TYPES_PROOFS.md)
- `[realizes]` $\to$ [ADR-063 前端表层语法收敛与 16 单元证明闭环](../adr/ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[realizes]` $\to$ [ADR-064 香农意图槽位模型与 20 项证明目标](../adr/ADR-064_SHANNON_INTENT_SLOTS_AND_20_PROOF_GOALS.md)
- `[realizes]` $\to$ [ADR-071 极简正交表层文法、零语义重载契约与 16 单元闭环锁定](../adr/ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md)
- `[verified_by]` $\to$ [scripts/check_ll1_grammar.py](../../scripts/check_ll1_grammar.py)
- `[verified_by]` $\to$ [scripts/check_pareto_16cell.py](../../scripts/check_pareto_16cell.py)
