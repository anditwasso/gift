> **语言**: [English](../../../../architecture/MECE_HARD_PROOF_MASTER_BLUEPRINT.md) | **简体中文**

# 证明级 6 平面全信息分形 MECE 架构蓝图

- **状态**：规范性架构锁定 —— 由 [`scripts/check_mece_blueprint.py`](../../../../../scripts/check_mece_blueprint.py)、[`scripts/check_star11_dag.py`](../../../../../scripts/check_star11_dag.py)、[`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 与 [`.github/workflows/lean4-and-mece-ci.yml`](../../../../../.github/workflows/lean4-and-mece-ci.yml) 机械强制核验。
- **宪法原则**：架构划分严格派生自信任边界、产物类型、无环依赖层次与代数完备性——**绝不**基于武断的行数上限或临时文件切割。
- **交叉引用**：算法级融合不变量与**同态融合（Homomorphic Fusion）公理（`F1`–`F4`）**形式化定义于 [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md)。

$$\text{Level 1 (Macro: } \mathcal{U} = \bigsqcup_{i=1}^{6} S_i\text{)} \;\supset\; \text{Level 2 (Meso: 6 Planes } A\text{–}F \text{ \& 27-Crate Dual-Wall DAG)} \;\supset\; \text{Level 3 (Micro: 101-OpCode 12-Family Algebra } \times \text{ 7 Consumers + Checks A–F)}$$

## 1. Level 1 —— 宏观 6 层整 Crate 商划分（$\mathcal{U} = \bigsqcup_{i=1}^{6} S_i$）

设 $\mathcal{U}$ 为仓库中全部现存文件的有限集合（规范化 POSIX 相对路径，排除 `.git/`、`target/`、`__pycache__/`、`node_modules/` 与 `*.pyc`）。六个顺序无关的整 Crate 前缀谓词 $P_1, \dots, P_6$ 将 $\mathcal{U}$ 划分为六个极小正交层次：

| 层次 | 整 Crate / 路径基 | 架构与信任角色 |
| :--- | :--- | :--- |
| **`S1`** | `crates/gift-syntax/`、`crates/gift-typeck/`、`crates/gift-ir/` | 语言前端（21 词 LL(1) 词法/解析/CST/fmt/doc）、双向类型系统、表征综合（`repr_synth`）与规范 128 位 UPQ-SSA IR |
| **`S2`** | `crates/gift-verify/`、`crates/gift-tcb-core/`、`tcb/`、`bin/gift-verifier/`、`proofs/lean4/`、`tests/` | Wall-1 SMT 组合求解验证（`z3` + `cvc5`）、物理隔离 Wall-2 TCB（`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`GFC3-v1` + 12 微内核）、Lean 4 元理论（`L1`）与红队测试套件 |
| **`S3`** | `crates/gift-mem/`、`crates/gift-effect/`、`crates/gift-codegen/`、`crates/gift-runtime/`、`crates/gift-ops-core/`、`bin/gift-ops/` | 所有权/NLL/Perceus 与代数效应分析、多目标代码生成（`x86_64`、`aarch64`、`riscv64`、`wasm32`、`cranelift`、`rust0`、`spirv`）、确定性 `UpqVm`/C-ABI 运行时与 Day-2 `gift-ops` CLI |
| **`S4`** | `std/`、`examples/` | Gift 编写的标准库（`58` 模块）与可执行展示语料库（`7` 个 `v1_showcase` + `10` 个 `product_showcase` + `1` 个 `langsec_http1_framer`） |
| **`S5`** | `bin/giftc/`、`crates/gift-lsp/`、`crates/gift-wasm-client/`、`playground/`、`editors/`、`compiler/` | 交互式开发者工具链（`giftc` CLI、LSP 3.17、DAP 1.68、活体 Wasm32 Playground）、编辑器集成与自举 Gift 编译器 |
| **`S6`** | 根目录文件、`docs/`、`spec/`、`scripts/`、`rfcs/`、`benchmarks/`、`contracts/`、`LICENSES/`、`.github/`、`.agents/`、`.cargo/`、`.devcontainer/`、`proofs/{README,THEOREM_INDEX}.md` | SSOT 规范、诊断/线协议注册表、架构图谱（`G01`–`G30`）、Diataxis 文档与失败关闭 CI 验证门禁 |

### Level 1 证明义务（已机械消解）

1. **两两不相交（$\forall i \neq j,\; S_i \cap S_j = \emptyset$）**：每个谓词 $P_i$ 均独立求值、不短路；[`scripts/check_mece_blueprint.py`](../../../../../scripts/check_mece_blueprint.py) 断言对任意 $f \in \mathcal{U}$ 均有 $|\{i \mid P_i(f)\}| = 1$（`0` 重叠）。
2. **集体穷尽（$\bigcup_{i=1}^{6} S_i = \mathcal{U}$）**：[`scripts/check_mece_blueprint.py`](../../../../../scripts/check_mece_blueprint.py) 断言全仓 `0` 无归属文件。
3. **整 Crate 原子性**：零 Crate 内切割——每个 Cargo 包完整归属单一层次（`S1`、`S2`、`S3` 或 `S5`），由 [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) Check C 协同校验。
4. **极小性（不可约性）**：合并任意两个层次都将坍塌一条不可约架构边界：
   - `S1` vs `S2`：隔离非可信语法/IR 构造与形式验证及物理隔离 Wall-2 TCB。
   - `S2` vs `S3`：隔离证明生成/核验与降级、代码生成及执行运行时。
   - `S3` vs `S4`：隔离 Rust 编译器/运行时实现与 Gift 编写的标准库及验证程序。
   - `S4` vs `S5`：隔离静态 Gift 语料库与交互式开发者工具及自举编译器。
   - `S5` vs `S6`：隔离可执行工具链与静态 SSOT 规范、图谱及 CI 治理。

## 2. 完整 6 平面全信息分形 MECE 矩阵

在 `S1..S6` 整 Crate 商划分内部，Gift 平台的每一项载信息关注点均精确投影至六个正交语义平面之一（**Plane A** 至 **Plane F**）。跨平面组合受 [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) 中的**同态融合公理（`F1`–`F4`）**约束，保证多阶段融合保持结构、确定性与信任边界隔离，而不复制状态或破坏整 Crate 原子性。

| 平面 | 全信息关注点 | 层次锚点 | 核心语义对象与不变量 | 统辖融合与门禁链接 |
| :--- | :--- | :---: | :--- | :--- |
| **Plane A** | **语言本体（Language Ontology）** | `S1` | 21 词 LL(1) 文法、无损 CST（$\text{text}(\text{CST}(s)) \equiv s$）、纯意图表面语法、名义类型、精化、精确 `Decimal`、规范格式化（`fmt`）与文档提取 | [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) 中的 `F1`–`F4`；CST/fmt 幂等性 |
| **Plane B** | **编译器与 IR 语义** | `S1`、`S3` *（分析）* | CST-to-IR 降级、双向类型与重数推断、表征综合（`repr_synth`）、128 位 UPQ-SSA 101-`OpCode` 12 族代数、`PlaceTrie`/NLL/Perceus 所有权、代数行效应与恢复代数 `R1`–`R8` | [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 中的 `Check A`、`Check B` |
| **Plane C** | **验证与物理隔离 Wall-2 TCB** | `S2` | IR-to-VC 提取（`vc_gen`）、有界 SMT 组合求解、`decide` 空洞与 MARCO MUS、`GFC3-v1` 证明证书、15 个物理隔离 Wall-2 Crate（`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`）、Lean 4（`v4.36.0`）元理论（`L1`）与红队套件 | [`scripts/check_star11_dag.py`](../../../../../scripts/check_star11_dag.py)；[`.github/workflows/lean4-and-mece-ci.yml`](../../../../../.github/workflows/lean4-and-mece-ci.yml) |
| **Plane D** | **执行、代码生成与目标平台** | `S3` *（后端与运行时）* | 7 个执行/代码生成引擎（`UpqVm`、`x86_64`、`aarch64`、`riscv64`、`wasm32`、`cranelift`、`rust0/`）、`SPIR-V`、多语言 SDK 绑定生成、`GFABI1` C-ABI、安全内存池与 Day-2 `gift-ops` 遥测 | [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 中的 `Check A`、`Check D` |
| **Plane E** | **生态、DX 与可执行语料** | `S4`、`S5` | `58` 模块 `std/` 标准库、`18` 个展示程序（`7` `v1_showcase`、`10` `product_showcase`、`1` `langsec_http1_framer`）、`giftc` CLI、LSP 3.17、DAP 1.68、Wasm32 Playground、编辑器文法与 `10` 模块自举 `compiler/` | [`scripts/check_mece_blueprint.py`](../../../../../scripts/check_mece_blueprint.py) 语料锁 |
| **Plane F** | **知识、规范、图谱与门禁** | `S6` | 机器校验规范与注册表（`spec/machine/`）、Diataxis 架构与参考文档（[`docs/README.md`](../README.md)）、`30` 张 Mermaid 图谱（`G01`–`G30`）、`RFC-001`–`RFC-005`、证明层级诚实原则（`T0`–`L3`）与失败关闭 CI 门禁 | [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 中的 `Check C`、`Check E`、`Check F` |

### 同态融合对齐（`F1`–`F4`）

每项跨平面 Pass 组合 MUST 满足 [`COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md`](COMPLETE_ALGORITHM_UNIVERSE_LEDGER.md) 记录的四项**同态融合公理（`F1`–`F4`）**：

- **`F1`（结构保持）**：跨 Plane A–D 融合相邻分析或降级步骤必须精确保持 `UpqModule` 语义与 `GFABI1` 布局不变量。
- **`F2`（确定性保持）**：融合后的 Pass 严格使用有序映射与集合（`BTreeMap`/`BTreeSet`，零 `HashMap`/`HashSet`），确保产物哈希跨运行与跨宿主逐比特一致。
- **`F3`（信任边界不跨越）**：融合绝不将 Wall-1 启发式编译（Plane A、B、D）并入 Wall-2 独立证明核验（Plane C）。
- **`F4`（失败关闭穷尽性）**：每个融合消费者显式处理全部 `101` 个冻结 `OpCode` 变体与全部已注册诊断码，零静默兜底。

## 3. Level 2 —— 中观 Crate、Pass、双墙 DAG 与 `rust0/` 分解

在宏观层次与六平面之内，工作区分解为由 [`scripts/check_star11_dag.py`](../../../../../scripts/check_star11_dag.py) 核验的无环 **27-Crate 双墙 DAG**：

- **无环层次流**：`S1 -> {S2 (Wall 1), S3} -> S5 -> S4`，并由 `S6` 正交治理。
- **双墙隔离**：**12** 个 Wall-1 Crate（`gift-syntax`、`gift-typeck`、`gift-ir`、`gift-verify`、`gift-mem`、`gift-effect`、`gift-codegen`、`gift-runtime`、`gift-ops-core`、`gift-lsp`、`gift-wasm-client`，加 CLI 二进制 `giftc` 与 `gift-ops`）与 **15** 个物理隔离 Wall-2 TCB Crate（`gift-tcb-core`、`gift-verdict-mux`、`12` 个 `tcb/gift-mk-*` 微内核与 `bin/gift-verifier`）之间保持**零**反向依赖。每个 Wall-2 库 Crate 强制 `#![no_std]`、`#![forbid(unsafe_code)]`、`0` 外部 Crate 依赖与 `0` 内联 `#[cfg(test)]` 模块。
- **Pass 阶段不相交**：每个编译阶段独占单一数据域跃迁：UTF-8 源码 $\to$ 无损 CST（`gift-syntax`）$\to$ 类型化/布局综合 `UpqModule`（`gift-typeck` + `gift-ir`）$\to$ 所有权/效应裁决（`gift-mem` + `gift-effect`）$\to$ SMT/GFC3 证书（`gift-verify` + `gift-tcb-core`）$\to$ 目标产物（`gift-codegen`）/ 确定性执行（`gift-runtime`）。

### `crates/gift-codegen/src/rust0/` 6 子模块 MECE 分解

为在不引入武断行数上限的前提下消除单体代码生成耦合，三区制可弹射 Rust-0 后端在薄门面（`crates/gift-codegen/src/rust0_masterpiece.rs`，$\le 50$ 行）之后分解为 `crates/gift-codegen/src/rust0/` 下的六个两两不相交子模块：

| 子模块 | 独占职责 |
| :--- | :--- |
| `mod.rs` | 公有 Rust-0 API 门面、三区编排与入口函数 |
| `types.rs` | `IrTypeInfo` $\to$ Rust 类型/结构体/枚举/标量投影与 `GFABI1` 布局发射 |
| `emit_expr.rs` | 纯 SSA 表达式降级、带检算术、标量转换与 `F64` 规范 NaN 辅助 |
| `emit_fn.rs` | 函数签名、CFG/基本块、控制流与 `Outcome4`/契约发射 |
| `workspace.rs` | 三区制（`ZoneA` / `ZoneB` / `ZoneC`）Cargo 工作区与清单综合 |
| `audit.rs` | 发射后静态区纯度、`#![forbid(unsafe_code)]` 与 `#![deny(unsafe_op_in_unsafe_fn)]` 检查 |

## 4. Level 3 —— 微观 101-`OpCode` 12 族代数 $\times$ 7 消费者与检查 `A`–`F`

在指令、诊断与跨平面粒度，[`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) 机械强制六项语义检查（`Check A` 至 `Check F`）。

### 4.1 101-`OpCode` 12 族划分（`crates/gift-ir/src/upq.rs`）

全部 **101** 个冻结 `GPQ-SSA` 操作码（`0x00..=0x64`，`ALL_OPCODES`）不相交地划分为 **12** 个 `OpCodeFamily` 变体：

| # | `OpCodeFamily` | 数量 | 覆盖冻结操作码 |
|---:|---|---:|---|
| 1 | `Arithmetic` | `8` | `IAdd`, `ISub`, `IMul`, `IDivS`, `IDivU`, `IRemS`, `IRemU`, `INeg` |
| 2 | `Float` | `6` | `FAdd`, `FSub`, `FMul`, `FDiv`, `FNeg`, `FRem` |
| 3 | `BitwiseShift` | `7` | `BitAnd`, `BitOr`, `BitXor`, `BitNot`, `Shl`, `ShrU`, `ShrS` |
| 4 | `ComparisonSelect` | `3` | `ICmp`, `FCmp`, `Select` |
| 5 | `ConversionCast` | `6` | `SExt`, `ZExt`, `Trunc`, `BitCast`, `IntToFloat`, `FloatToInt` |
| 6 | `ControlFlow` | `11` | `Param`, `Phi`, `Jump`, `Branch`, `Switch`, `Return`, `Call`, `TailCall`, `CallIndirect`, `Trap`, `Unreachable` |
| 7 | `MemoryPerceus` | `15` | `StackSlot`, `Load`, `Store`, `FieldAddr`, `IndexAddr`, `BorrowShared`, `BorrowMut`, `EndLoan`, `Alloc`, `Dup`, `Drop`, `DropReuse`, `ReuseConstruct`, `CowCheck`, `MemCopy` |
| 8 | `AggregateClosure` | `14` | `TupleNew`, `TupleProj`, `StructNew`, `StructProj`, `EnumNew`, `EnumTag`, `EnumPayload`, `ArrayNew`, `SliceNew`, `SliceLen`, `SliceGet`, `SliceSet`, `ClosureNew`, `ClosureEnv` |
| 9 | `EffectContractCost` | `14` | `EffPerform`, `EffHandle`, `EffResume`, `EffAbort`, `EvidenceGet`, `EvidencePush`, `EvidencePop`, `Assert`, `Assume`, `ProofWitness`, `GhostEval`, `CostTick`, `PotentialShift`, `ZoneBridge` |
| 10 | `ConcurrencyBarrier` | `2` | `Fence`, `EpochBarrier` |
| 11 | `SimdVector` | `6` | `VecSplat`, `VecLoad`, `VecStore`, `VecBinOp`, `VecReduce`, `VecShuffle` |
| 12 | `SystemConstant` | `9` | `Nop`, `ConstInt`, `ConstFloat`, `ConstBool`, `ConstSym`, `ConstUnit`, `ZeroInit`, `CtDeclassify`, `CtSelect` |
| | **合计** | **`101`** | $\sum_{k=1}^{12} |\text{Family}_k| = 101$（`0` 重叠，`0` 未归类操作码） |

### 4.2 七大核心 IR 消费者（100% 显式分发，零静默兜底）

每个核心 IR 消费者 MUST 显式处理全部 **101** 个 `OpCode` 变体（真实实现、确定性空操作/直通，或显式失败关闭不支持错误分支——零不透明 `_ =>` 兜底）：

1. `UpqVm`（`crates/gift-runtime/src/vm.rs`）
2. `cranelift_backend`（`crates/gift-codegen/src/cranelift_backend.rs`）
3. `wasm_emit`（`crates/gift-codegen/src/wasm_emit.rs`）
4. `x86_64`（`crates/gift-codegen/src/x86_64.rs`）
5. `aarch64`（`crates/gift-codegen/src/aarch64.rs`）
6. `riscv64`（`crates/gift-codegen/src/riscv64.rs`）
7. `vc_gen`（`crates/gift-verify/src/vc_gen.rs`）

### 4.3 `scripts/check_semantic_mece.py` 六项机械检查（`Check A`–`Check F`）

| 检查项 | 覆盖范围 | 失败关闭机械不变量 |
| :---: | :--- | :--- |
| **Check A** | 101-`OpCode` 代数 | `OpCodeFamily` + `ALL_OPCODES` 覆盖全部 `101` 操作码，且全部 `7` 个核心 IR 消费者显式覆盖 `101/101` |
| **Check B** | 诊断码双射 | `crates/gift-ir/src/diag.rs`（`define_diag_codes!`）中每条 `E-*` 诊断码均注册于 [`spec/machine/diagnostics_v1.json`](../../../../../spec/machine/diagnostics_v1.json)（`0` 未注册） |
| **Check C** | 原子性与零武断 SLOC 上限 | 治理脚本中零武断 LOC/SLOC 上限表（仅保留 Wall-2 硬安全不变量：`0` 外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]`、`0` 内联测试）；全部 `27` 个 Cargo Crate 原子映射至 `S1..S6` |
| **Check D** | 单体与外部 CI 守卫 | `rust0/` 保留全部 `6` 个高内聚子模块 + 薄 `rust0_masterpiece.rs` 门面（$\le 50$ 行）；`.github/workflows/lean4-and-mece-ci.yml` 锁定 `leanprover/lean4:v4.36.0` 并调用 `check_semantic_mece.py` |
| **Check E** | 跨平面确定性与安全 | 在经核验的分析/验证 Crate 中禁止非确定性 `HashMap`/`HashSet` 回退并强制 `#![forbid(unsafe_code)]` 纪律 |
| **Check F** | 全信息融合与 SSOT 一致性 | 校验跨平面蓝图、算法总账（`F1`–`F4`）与机器注册表对齐，零静默漂移 |

## 5. 自动化 CI 验证门禁与锁定语料计数

全部三个分形层级与全部六个平面均在每次 Pull Request 与推送时经由 [`.github/workflows/lean4-and-mece-ci.yml`](../../../../../.github/workflows/lean4-and-mece-ci.yml) 强制校验：

| 门禁脚本 | 强制层级 | 失败关闭不变量 |
| :--- | :---: | :--- |
| [`scripts/check_mece_blueprint.py`](../../../../../scripts/check_mece_blueprint.py) | Level 1（宏观） | `unowned == 0`、`multi_owned == 0`、精确 7 类语料计数、6 层 `S1..S6` 闭合 |
| [`scripts/check_star11_dag.py`](../../../../../scripts/check_star11_dag.py) | Level 2（中观） | 无环 27-Crate DAG、零 Wall-2 $\to$ Wall-1 依赖、零 Wall-2 外部依赖 |
| [`scripts/check_semantic_mece.py`](../../../../../scripts/check_semantic_mece.py) | Level 3（微观与跨平面） | 检查 `A`–`F`：101-`OpCode` 完备性、诊断注册、整 Crate 原子性、`rust0/` 拆分、Lean 4 CI 守卫、确定性与融合一致性 |

### 锁定语料计数

| 语料类别 | 路径 | 锁定数量 |
| :--- | :--- | ---: |
| 标准库 | `std/**/*.gift` | `58` |
| 核心展示应用 | `examples/v1_showcase/*.gift` | `7` |
| 产品业务领域 | `examples/product_showcase/*.gift` | `10` |
| LangSec 目标 | `examples/langsec_http1_framer/*.gift` | `1` |
| 自举编译器 | `compiler/**/*.gift` | `10` |
| Lean 4 元理论 | `proofs/lean4/**/*.lean` | `96` |
| 架构图谱 | `docs/diagrams/mmd/*.mmd` | `30` |
