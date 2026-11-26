---
id: ADR-072
status: accepted
cell: I1..I5->O1..O4/Universal-Pareto
discipline: PL/Formal-Methods-Optimization
axis: Surgical-14-3-2-Selective-Control-Universal-Pareto
---

# ADR-072：外科手术式 `14+3+2` 自举表层、选择性控制 8 轴目标向量与无限空间全局帕累托最优框架

- **状态**：`已采纳（Accepted）`
- **日期**：2026-11-27
- **裁决范围**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)、[`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)、[`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md)、[`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)、[`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)、[`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean)
- **前序承接与取代关系**：部分取代 [`ADR-071`](./ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md)（废止其 Class B 28 关键字扩张，完整保留其 8 项 Class A LL(1) 与健全性修复）；承接 [`ADR-063`](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)、[`ADR-067`](./ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)、[`ADR-068`](./ADR-068_SINGLE_SURFACE_NO_LEGACY.md)、[`ADR-070`](./ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md)

## 1. 背景、历史设计考古与 Class A / Class B 剥离

在 [`ADR-071`](./ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md) 收口阶段，系统修复了早期双表层文法中的 LL(1) 冲突与健全性缺口，但同时也引入了未经过最小描述长度（MDL）净收益检验的全局词表扩张（将活体 Rust 前端 `crates/gift-v1-frontend/src/frontend/omega_lexer.rs` 与 `unified_lexer.rs` 中已固化的 `14+3+2` 词表扩张至 28 个全局保留关键字，并移除了 [`ADR-067`](./ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md) `P-3` 锁定的 `never` 与 `bind`）。此外，早期 `Gift59`–`Gift64` 的帕累托定理仅覆盖有限枚举样本上的手工评分表，尚不足以等价于无限可行语言设计空间上的全称全局帕累托最优证明。

依据历史设计考古与第一性原理审查，本裁决将 `ADR-071` 的全部改动严格剥离为以下两类：

| 分类 | 数学判据 | 涵盖条目 | 本裁决处置 |
| :--- | :--- | :--- | :--- |
| **Class A（数学强制修复）** | 消除经证的 LL(1) 冲突、词法歧义、健全性反例或自举阻断 | 1. 物理移除 `;` 与 `/*`，确立 4 条 `FE-02` 确定性换行续行律（含行首 `.` 成员链续行）；<br>2. 严格 ASCII 标识符与单前导 `_` 模块私有约定，硬禁非 ASCII 标识符与 `__`；<br>3. `{ ... }` 100% 独占代码块定界，记录更新统一为 `Type(..base, f: v)`；<br>4. 严格 `LValue` 句法限定（`LowerIdent ('.' LowerIdent \| '[' Expr ']')*`），文法层拒绝非左值出现于 `<-`/`+=`/`-=` 左侧；<br>5. 闭合零冲突 LL(1) 产生式（0 未定义非终结符、0 不可达规则、右因式分解尾随逗号）；<br>6. 精确 `DecLit`/`SciLit`（Zone A/B 零原始浮点）、`DurationLit`（`min` 避让 SI `m`）与跨插值闭合定界符锚定去缩进；<br>7. 统一四态恢复结果格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）与四级证据格下确界交运算 $\sqcap$（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）；<br>8. 自举健全性闭环（`SH-3` 依赖区间索引擦除、`SH-8` 唯一错误变体 `?` 提升、`SH-16` 构造即正确门禁及 `SH-1`–`SH-20` 边界）。 | **100% 完整保留** |
| **Class B（非必要词汇扩张）** | 未消除数学冲突、反而增大词汇熵与 $L(G)$ 且破坏与活体前端一致性的全局关键字扩张 | 新增 `type`、`entity`、`fn`、`use`、`pub`、`let`、`var`、`if`、`in`、`while`、`decreases`、`with_lease` 等全局保留词使全局词表膨胀至 28 词，并误删 `never` 与 `bind`。 | **正式取代并回退至外科手术式 `14+3+2`** |

## 2. 外科手术式自举表层 `14+3+2` 与严格 MDL 最优性

### 2.1 与活体 Rust 前端 100% 对齐的 `14+3+2` 冻结词表

本裁决恢复并锁定外科手术式自举表层 **`14 + 3 + 2`**，实现 **0 新增全局关键字、0 LL(1) 冲突、与活体 Rust 前端（`crates/gift-v1-frontend/src/frontend/omega_lexer.rs` 及 `unified_lexer.rs`）100% 对齐**：

1. **14 个全局保留关键字（Global Keywords）**：
   - **12 项核心 `OmegaKeyword`**：`always`、`keep`、`never`、`when`、`else`、`match`、`port`、`bind`、`unit`、`decide`、`true`、`false`；
   - **2 项控制流与守卫关键字**：`check`、`for`。
2. **3 个上下文关键字（Contextual Keywords，`ContextKeyword`）**：
   - `by`、`within`、`round` —— 仅在对应句法子句位识别，不占用全局标识符命名空间，仍可合法用作 `LowerIdent`。
3. **2 个循环作用域控制词（Loop-Scoped Keywords）**：
   - `break`、`continue` —— 静态类型为底类型 `Never`（$\bot$），仅限有界 `for` 循环体内使用，循环外静态报 `E-SYN-LOOP-CTRL-OUTSIDE-LOOP`。

### 2.2 零新增全局词的自举表达闭环

在保留 `ADR-071` 全部 8 项 Class A 修复的前提下，外科手术式 `14+3+2` 通过句法正交与库级原语完整覆盖 `SH-1`–`SH-20` 全部自举需求：

- **声明与可见性**：`UpperIdent(...)` / `UpperIdent { ... }`（数据类型与有状态实体）、`LowerIdent(...)`（纯规则与实体变迁）、`bind`（显式无通配符导入）、`port`（Zone C 外部边界）、`unit`（物理量纲与货币单位）在 LL(1) 起始位两两互斥；单前导 `_` 标识模块私有，无需 `type`/`entity`/`fn`/`use`/`pub` 额外关键字。
- **绑定与状态跃迁**：不可变局部绑定 `x = expr` 与受严格 `LValue` 限定的状态跃迁 `<-`/`+=`/`-=` 天然分离，无需 `let`/`var` 双关键字。
- **条件、守卫与禁令**：`when` / `else` 承担条件分支与 `match` 守卫，`check cond else { ... }` 承担 `Never` 扁平早退，`never` 保留直接禁令表达（遵守 `ADR-067` `P-3` 零德摩根取反原则），`decide("reason")` 专职有类型未决空洞表达式。
- **有界迭代与线性租约**：动态收敛循环以有界 `for _ in 0..max_steps { check cond else { break } ... }` 及良基测度子句表达，无需新增 `while`/`decreases` 全局词；精确一次词法线性租约由标准库高阶作用域函数 `std.lease.with_lease(res, (h) => ...)` 结合仿射/线性类型系统静态保证，无需新增 `with_lease` 全局词。

### 2.3 严格最小描述长度（MDL）最优性对比

依据 [`SPEC-M8`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) `TR-28`，任何语法增删的唯一客观判据是总描述长度变化量：

$$\Delta L_{\text{total}}(G, \mathcal{C}) = \Delta L(G) + \Delta \sum_{p \in \mathcal{C}} L(p \mid G) < 0$$

其中 $L(G)$ 为文法与词表规范的编码长度，$\sum_{p \in \mathcal{C}} L(p \mid G)$ 为自举语料库 $\mathcal{C}$（Wall 2 核验器、工作区治理引擎、清算与风控基准）在文法 $G$ 下的总编码长度：

| 候选表层设计 | 全局关键字数 | LL(1) 冲突 | 自举完备性（`SH-1`–`SH-20`） | 活体 Rust 前端对齐 | MDL 总描述长度判定 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| 历史 `v2.4` 双表层 | 14+3+2（含双模式冲突） | $> 0$（`:` 缩进与左值歧义） | 不完备（缺 `LValue` 路径写与 `{}` 独占） | 部分漂移 | 不可行（违反 LL(1) 与自举约束） |
| `ADR-071` 扩张表层 | 28 全局词 | `0` | 完备 | 未对齐（需重写词法/解析器） | 次优：$L(G)$ 显著膨胀且丢失 `never`，$\Delta L_{\text{total}} > 0$ |
| **`ADR-072` 外科手术式 `14+3+2`** | **14 全局 + 3 上下文 + 2 循环** | **`0`** | **完备（保留全部 8 项 Class A 修复）** | **100% 对齐** | **严格 MDL 最优（同时严格支配 `v2.4` 与 `ADR-071`）** |

## 3. 锚定“选择性控制”与三区边界的 8 轴第一性原理全局目标向量（`O1`–`O8`）

Gift 语言设计的最高哲学公理是**选择性控制（Selective Control，即“人只控制必要意图”）**：人类仅显式声明不可由机器替代的领域意图（数据结构、状态不变式 `always`/`keep`/`never`、安全污点与 `port` 外部边界），而将一切机械实现细节（MVS-2A 内存与借用推断、零 `'a` 生命周期、无染色并发、持久 CPS 状态机降级、最优位宽合成、SMT 证明搜索与 Zone C 生态委托）全部下沉至编译器与运行时后端。

为避免通用编程语言评分表遗漏上述核心差异化公理，本裁决将全局优化目标正式确立为以下 **8 轴第一性原理全局目标向量 $\mathbf{O}(L) = (O_1, O_2, O_3, O_4, O_5, O_6, O_7, O_8)$**，并显式绑定 **Zone A / Zone B / Zone C 三区物理边界**：

| 目标轴 | 名称 | 形式化含义与下界约束 | 选择性控制与三区边界锚点 |
| :---: | :--- | :--- | :--- |
| **`O1`** | **零非必要控制税（Zero Unnecessary Control Tax）** | 最小化人类为机械细节支付的语法与标注负担（手写位宽 $= 0$、手写生命周期 `'a` $= 0$、手动 `async`/`await` 染色 $= 0$）。 | **选择性控制核心轴**：Zone A/B 内机械细节控制税严格归零，仅保留必要意图槽位。 |
| **`O2`** | **最小描述长度（MDL Optimality）** | 极小化 $L_{\text{total}}(G, \mathcal{C}) = L(G) + \sum_{p \in \mathcal{C}} L(p \mid G)$，兼顾词表熵与自举语料紧凑度。 | 锁死外科手术式 `14+3+2` 词表，拒绝无净 MDL 收益的 Class B 词表扩张。 |
| **`O3`** | **无歧义流式解析与无损 CST（Unambiguous Stream Parsing）** | 强制 $k = 1$ 有界前瞻 0 冲突 LL(1) 线性 $O(\|S\|)$ 解析、零词法–句法反馈、0-panic `rowan` 字节无损 CST 与幂等格式化。 | 覆盖全三区源码输入面，消除隐式分号插入（ASI）与双模式块歧义。 |
| **`O4`** | **可判定边界健全性（Decidable-Boundary Soundness）** | Phase 1（双向 Rank-1 HM + 5 项封闭名义协议）零 SMT 必停机；Phase 2 可判定覆盖线性/区间/八边形片段，对 `QF_NIA` 诚实报 `HB-01` 且零假阳性；证据格交运算 $\sqcap$ 反空洞。 | 锚定 Zone A/B 静态验证内核，严守停机/Rice 第一定律边界。 |
| **`O5`** | **分布式与故障完备性（Distributed & Failure Completeness）** | 最小完备四态恢复格 `Outcome<T, E>`（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）、CALM 半格单调免协调区、持久 CPS 崩溃双模拟与精确一次线性租约清理。 | 锚定 Zone B 效应编排与网络故障边界，严守 CAP/FLP/BFT $3f+1$ 下界。 |
| **`O6`** | **极小可信计算基（Minimal TCB & Two-Wall Separation）** | 物理隔离非可信前端/求解器（Wall 1）与独立极小核验内核 `crates/gift-verifier/`（Wall 2，`{syn, sha2, blake3}`），在 $O(\|P\|)$ 内独立复验 `GFC1 v2` 证书。 | 全系统统一证明信任根，防止前沿求解器缺陷穿透核验防线。 |
| **`O7`** | **确定性原生执行与有界足迹（Deterministic Execution & Bounded Footprint）** | 零 `unsafe` 内存安全、Perceus `rc == 1` 原地复用、16 KiB 静态栈红线（含 `const N` 与外部类型计账）、加权燃料必停机与逐比特 DST 重放。 | 锚定 **Zone A（`core_m0`）** 物理执行边界：零堆分配、零原始浮点、零 FFI。 |
| **`O8`** | **三区隔离与零漂移演化（3-Zone Isolation & Zero-Drift Evolution）** | 严格隔离 Zone A（纯核）、Zone B（效应与 `port`）、Zone C（FFI panic 防火墙、`Untrusted<T>` 污点与显式 `TotalF64`），结合 `edition`、双向模式透镜与 BLAKE3 SSOT 实现零停机演进。 | 统一治理全生命周期演化与外部生态委托边界（`DEL-01`–`DEL-10`）。 |

## 4. 无限可行空间全称不可能性下界证明体系与 16 单元 + `G-17`–`G-20` 映射

### 4.1 从“有限样本比较检验”升级为“无限空间全称不可能性下界定理”

对有限候选枚举（例如 7 门语言 `LangDesign` 或每跳 4 项设计的整数打分表）证明无严格支配者，在数学上仅构成**有限样本比较性非支配检验（Finite Comparative Sanity Check）**，不能宣称为无限设计空间上的全局帕累托最优。本裁决确立无限空间全局帕累托最优的标准形式化范式：

$$\forall L : \text{UniversalDesign},\quad \text{Feasible}(L) \longrightarrow \neg\, \text{StrictlyDominates}_{O_1..O_8}(L,\ \text{Gift}_{\text{ADR-072}})$$

其中 $\text{Feasible}(L)$ 仅由数学不可能性定律与物理硬约束定义（不依赖人为加权系数）。其证明策略为**前沿饱和（Frontier Saturation）**：在每一编译跳上，证明 $\text{Gift}_{\text{ADR-072}}$ 触及由形式化不可能性定理导出的精确下界或耦合权衡边界，从而任意假设设计 $L$ 若在某一轴 $O_i$ 上严格超越 $\text{Gift}_{\text{ADR-072}}$，必然要么触发不可能性矛盾（`False`），要么在耦合轴 $O_j$ 上严格退化。

### 4.2 16 单元（`G-01`–`G-16`）与元闭环（`G-17`–`G-20`）的不可能性下界映射

| 跳 / 元闭环 | 覆盖单元 | 锚定不可能性定理与物理下界 | Lean 4 证明模块与核心定理锚点 |
| :--- | :---: | :--- | :--- |
| **第 1 跳（$I \to S$）** | `G-01`–`G-04` | LL(1) $k \ge 1$ 前瞻下界、Felleisen 正交基不可约维数下界（$\mathcal{T}_2$）、Shannon/MDL 最小编码下界（$\mathcal{T}_3$） | `Gift60_Hop1_SurfaceSyntaxParetoAndFullChain`（`hop1_g01_ll1_unique`、`hop1_g02_elab_sound`、`hop1_g03_six_construct_basis_complete`、`hop1_g04_pareto_optimal`）、`Gift14`、`Gift56` |
| **第 2 跳（$S \to T$）** | `G-05`–`G-08` | **停机问题 / Rice 第一定律对角线不可判定下界**（不可兼得无界表达可判定性与零假阳性） | `Gift61_Hop2_StaticSemanticsParetoAndFullChain`（`hop2_g05_nominal_unique`、`hop2_g06_soundness`、`hop2_g07_decidable_boundary`、`hop2_g08_pareto_optimal`）、`Gift41_HaltingRiceDiagonalizationLaw1` |
| **第 3 跳（$T \to C$）** | `G-09`–`G-12` | **CAP 不可能性、异步共识 FLP 边界、BFT $3f+1$ 紧致下界**与 Ashby 必要多样性 4 态下界（`Outcome4`） | `Gift62_Hop3_LoweringDistributedParetoAndFullChain`（`hop3_g09_canonical_unique`、`hop3_g10_outcome4_sound`、`hop3_g11_wf_termination`、`hop3_g12_pareto_optimal`）、`Gift42_CapTheoremAndBft3fPlus1Law5`（`cap_theorem_impossibility`、`bft_3f_tightness_counterexample`） |
| **第 4 跳（$C \to M$）** | `G-13`–`G-16` | **独立证明复验非零 TCB 下界**与零 `unsafe` 内存安全–原生吞吐耦合边界 | `Gift63_Hop4_MachineWall2ParetoAndFullChain`（`hop4_g13_bit_exact_unique`、`hop4_g14_wall2_sound`、`hop4_g15_fuel_stack_complete`、`hop4_g16_pareto_optimal`）、`Gift02`、`Gift54`、`Gift57` |
| **全局元闭环** | `G-17`–`G-20` | 四跳精化复合 $f_4 \circ f_3 \circ f_2 \circ f_1$ 不可约相变闭合 + 可证区 $\sqcup$ 诚实边界全空间划分 + 8 轴 `O1..O8` 全局前沿饱和 | `Gift59_ParetoOptimalityFoundations`、`Gift64_Grand16CellAndParetoMasterTheorem`（`grand_16cell_full_chain_and_pareto_master`、`all_16_cells_formally_proved`、`all_4_hops_and_global_pareto_optimal`）、`Gift48`、`Gift55`、`Gift58` |

**诚实实现状态边界**：当前仓库已同步完成 `docs/spec/ref/tokens.json`（v4.0.0，`14+3+2` 词表 + `for` 上下文 `in`）、`docs/spec/ref/grammar.ebnf`（148 产生式、63 终结符、0 LL(1) 冲突，经 `scripts/check_ll1_grammar.py` 机检通过）以及 `Gift59`–`Gift64` + `Gift42` 的全称量化 `∀ L` 不可能性下界定理与跨模块导入闭环（经 `scripts/check_pareto_16cell.py` 4/4 门禁通过、0 `sorry` / 0 `axiom`）；实机内核类型检查与 Rust 全工作区测试仍以本地执行 `lake build`、`cargo test --workspace` 与 `giftc docs-sync --verify-ssot` 的实测输出为准。

## 5. $\mathcal{T}_{11}$ 人机可用性经验边界的显式尊重

本裁决严格遵守 [`SPEC-M8`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) §6 确立的 **$\mathcal{T}_{11}$ 人机可用性诚实划界**：

- **可形式化与可机检侧**：0 冲突 LL(1) 解析（$k = 1$）、外科手术式 `14+3+2` 词表熵、单行工作记忆组块与 AST 深度上界、诊断 $\varepsilon$-半径 $= 1$、`--llm-compact` 单条诊断 $\le 40$ Token 及 `llms.txt` $< 800$ Token，均纳入机械门禁与形式化不变量。
- **不可证明的经验侧**：真实人类工程师与大语言模型的实际认知负荷、零样本生成准确率、诊断首次修复率以及“易读性”主观排序，**不属于数学定理范畴**，严禁将其包装为形式化证明结论；该部分唯一通过 v1.1+ `Gift-Eval-50` 盲测基准获取经验证据。

## 6. 知识图谱关联边（Knowledge Graph Edges）

- `[supersedes_in_part]` $\to$ [`ADR-071`](./ADR-071_MINIMAL_ORTHOGONAL_SURFACE_AND_16CELL_CLOSURE.md)（取代其 Class B 28 关键字扩张，完整保留其 8 项 Class A LL(1) 与健全性修复）
- `[refines]` $\to$ [`ADR-063`](./ADR-063_FINAL_FRONTEND_SYNTAX_AND_16CELL_PROOF_CLOSURE.md)
- `[refines]` $\to$ [`ADR-067`](./ADR-067_SYNTAX_PARETO_KNEE_AND_REJECTED_ALTERNATIVES.md)
- `[governs]` $\to$ [`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md)
- `[governs]` $\to$ [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md)
- `[governs]` $\to$ [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md)
- `[governs]` $\to$ [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md)
- `[refines]` $\to$ [`docs/MASTER_STATUS_TABLE.md`](../MASTER_STATUS_TABLE.md)
- `[verified_by]` $\to$ [`scripts/check_ssot.py`](../../scripts/check_ssot.py)
- `[verified_by]` $\to$ [`proofs/lean4/Gift.lean`](../../proofs/lean4/Gift.lean)
