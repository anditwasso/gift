> **语言**: [English](../../../../rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md) | **简体中文**

# RFC-002：真实 GFC3 契约降级、物理独立 Wall 2 验证与 Charon/Aeneas T2.5/T3 提取

- **RFC 编号**：RFC-002
- **状态**：实施前规范（Normative Pre-Implementation Specification）
- **目标 Crate 与目录树**：`bin/giftc/`、`bin/gift-verifier/`、`crates/gift-ir/`、`crates/gift-verify/`、`crates/gift-tcb-core/`、`tcb/gift-mk-src-za/`、`tcb/gift-mk-memir/`、`tcb/gift-mk-crypto-ct/`、`tcb/gift-mk-mach-{x86,a64,rv64,wasm}/`、`tcb/gift-verdict-mux/`、`proofs/lean4/Gift/`、`scripts/`
- **规范锚点与跨 RFC 依赖**：
  - [Clean Spec §06：验证与 Wall 2 TCB](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)（5 平面信任边界、`T0–T3` 证明层级、5 级证据格、4 门 `mk_mask = 0x1FFF` 划分）
  - [RFC-001：跳出 `i64` 与后端收敛](RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md)（类型化 IR `TypeTable` 与非擦除 HIR/UPQ 表示）
  - [RFC-003：零漏洞运行时、C-ABI 与 SSOT](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md)（`#![deny(clippy::indexing_slicing, ...)]`、`SafeSliceCursor`、`gift-verdict-mux` 中的 `SealedGateReport`，以及 x86/Wasm 解码器加固）
  - [RFC-004：十大行业领域闭环](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)（跨越全部 10 大计算行业 `D01–D10` 的 `+0 Wall 2 TCB` 保证）
  - [RFC-005：双轴 MECE 概念边界宪章](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md)（双墙隔离、`S1–S4` 跨区接缝、`T0–T3` 证明层级与 Lean 4 三公理上限）
- **规范性用语**：RFC 2119（`MUST`、`MUST NOT`、`SHALL`、`SHALL NOT`、`SHOULD`、`MAY`）。

## 1. 执行摘要与取证问题陈述

形式化验证管线当前存在六处结构性空心闭环，导致无法主张真正的端到端 `T2` 产物健全性、`T2.5` 提取 TCB 精化或 `T3` 认证代码生成：

### 1.1 取证缺陷矩阵

| 缺陷类别 | 精确位置（`文件 : 行号 : 符号`） | 已核实根因 |
| :--- | :--- | :--- |
| **`GAP-V3-01` 玩具 SMT 与伪造 GFC3** | `bin/giftc/src/main.rs:670-807`（`verify_module`） | `L709-729` 忽略契约 `expr_src` 与函数体，构造永真式 `obl_i_fns == fn_count && obl_i_len == label.len() |- obl_i_fns + obl_i_len >= 0`。`L743-795` 将标签字符串哈希为虚拟 `sym_p`/`sym_q`，注入 `c_prem:[p]`、`c_imp:[!p, q]`、固定见证 `AntiTaut{p=true, q=true}`，且仅反驳 `last_chain`（`L780-794`）。 |
| **空心发射器与未接线求解组合** | `crates/gift-verify/src/gfc3_emit.rs:1369-1483`（`verify_module_contracts_and_emit_gfc3`）、`e2e_bridge.rs:16-91`、`portfolio.rs:54-58` | `L1373` 禁用反永真检查（`Gfc3Emitter::new(false)`）；`L1380-1404` 用虚拟 `fn_var <= arena.nodes.len()` 填充 Term DAG；`L1408-1450` 仅检查字面量常量并注入伪造 `add_refutation_pair(ob_var)`（`[ob_var]`、`[!ob_var]`），未调用 `SolverPortfolio` 或 `BuiltinDecisionEngine`。`portfolio.rs:54-58` 允许 `UncheckedExternalUnsat`，且 `BuiltinTrace` 与 `CarcaraVerifiedAlethe` 均未桥接至 `Gfc3Emitter`。 |
| **IR 与 GFC3 协议瓶颈** | `crates/gift-ir/src/module.rs:121-125`（`ContractDef`）；`crates/gift-tcb-core/src/gfc3.rs:37-44, 1089-1263` | `ContractDef` 仅存储原始 `expr_src: String`，缺少 `fn_def_id`、类型化 AST 根或 `GFTSPAN1` 跨度。`gfc3.rs` 硬编码 `CAP_TERMS=512, CAP_CLAUSES=512, CAP_LITS=4096, CAP_LIN_VARS=64`；`OP_ANTI_TAUT` 仅支持 `sub5 == 0`（前提可满足性 `w_sat`），缺少违例可达见证 `w_viol`；`L1244` 对 `TermNode::App` 与 `TermNode::AdtProj` 返回 `Val::Unset`。 |
| **Wall 2 盲信 Wall 1** | `tcb/gift-mk-src-za/src/lib.rs:34-70, 147-180`；`tcb/gift-mk-memir/src/lib.rs:70-77, 182-278`；`tcb/gift-mk-crypto-ct/src/lib.rs:79-134, 237-387`；`bin/gift-verifier/src/main.rs:221-275` | Gate 2（`gift-mk-src-za`、`gift-mk-memir`）直接信任 Wall 1 布尔值（`ZoneAPurityFlags`）与标量（`stack_frame_bytes`、`cow_fallback_count`、`cfg_paths`、`reuse_tokens`），未独立重解析 `source_bytes` 或解码 `MEMIR1`。Gate 3（`gift-mk-crypto-ct`）仅检查抽象 `CtInstr`/`EpilogueOp` 枚举与 `in_gift_ct_section: bool`，未检查机器码字节。`gift-verifier --verify-gfc3` 仅运行 Gate 1；12 个微内核仅在 `--self-test` 中以硬编码结构体演练。 |
| **仅正则 `T0` 与 `T2.5` Aeneas 阻塞项** | `scripts/verify_l25_tcb_equivalence.py:66-258`；`proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean:1-245`；`crates/gift-tcb-core/src/gfc3.rs:269, 359, 432, 549, 616-622, 741, 1238, 1254, 1308, 1315, 1485` | 当前一致性仅用正则核对 28 个静态线缆常量（`T0` 常量一致，0% 函数体语义）。`gfc3.rs` 因 `ExtCheckerFn` 函数指针（`L269`）、常量泛型 `read_bytes<const N>`（`L359`）、捕获闭包/迭代器链、`unreachable!()`（`L1485`）、嵌套 `Cursor<'a>` 借用以及 30+ 处裸 `[i]` 索引而阻塞 Charon/Aeneas `T2.5` 提取。 |
| **假定 `ForwardSim`、缺失成本互模拟与乌托邦盒点** | `BackendBisimulation.lean:138-204`；`Gift03_Mvs2aOwnershipPerceus.lean:147-181`；`Gift57_PerceusAndZoneCSoundness.lean:48-92`；`Gift59_ParetoOptimalityFoundations.lean:130-241`；`Gift64:137-143` | `BackendBisimulation` 将 `simElf`/`simWasm`/`simRust` 作为外部参数接收而非结构化构造；`stepCtInstr` 发射常量 `.aluStep`（使 CT 独立性退化为 `rfl`）并错误定义 `ctXor`/`ctOr`。`Gift03`/`Gift57` 缺少 Calf 相位分离成本单子、AARA 二项势能（与 `smtlib.rs:1449-1547` 对齐）以及多步 FBIP 零分配成本互模拟。`Gift59` 将 `FeasibleUniverse` 定义为非耦合笛卡尔盒，使得 `giftOptimal` 弱支配全部可行语言（乌托邦永真式）。 |

## 2. 架构规范

### 2.1 Wall 1 与 Wall 2 隔离、`S1–S4` 证据棘轮与 `+0 Wall 2 TCB` 行业保证

与 [Clean Spec §06](../../spec/06_VERIFICATION_AND_WALL2_TCB.md) 和 [RFC-005](RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md) 对齐：

1. **物理双墙划分**：**Plane 1（Wall 1）** 由 `12` 个不可信的编译器、求解器、运行时与运维 crate 组成（`0 TCB`，向 Wall 2 零依赖边）。**Plane 2（Wall 2）** 由 `15` 个物理隔离、零外部依赖的 crate 组成（`#![forbid(unsafe_code)]`，全部 14 个库 crate 均 `#![no_std]`，DAG 深度 `<= 2`）：`crates/gift-tcb-core`（Bit `0`，出度 `0`）、`12` 个领域微内核 `tcb/gift-mk-*`（Bits `1..12`）、`tcb/gift-verdict-mux` 与 `bin/gift-verifier`。
2. **`S1–S4` 跨区接缝与 5 级证据棘轮**：所有验证裁决沿有界交半格 $\bot = \mathbf{Unproved}\;(0) \prec \mathbf{Trust}\;(1) \prec \mathbf{Runtime}\;(2) \prec \mathbf{Dst}\;(3) \prec \mathbf{Proven}\;(4) = \top$ 组合，满足 `meet(a, b) = min(a, b)`（空折叠为 `Unproved`），且与 `GateStatus ::= Passed(1) | Refuted(2) | Malformed(3) | Inconclusive(4)` 严格正交。跨越规范 `S1–S4` 跨区接缝（`S1` 入口 `ZoneC -> ZoneB`、`S2` 校验 `ZoneB -> ZoneA`、`S3` 效应分发 `ZoneB -> ZoneC-Safe`、`S4` 外部隔离 `ZoneC-Safe -> ZoneC-UnsafeFFI`）时，任何未经验证的跳变都会使证据单调降级，且**仅**能通过已密封的 Plane 2 Wall 2 `VerdictMux` 回执达到 `Proven`（`E-VER-EVIDENCE-LAUNDERING`、`E-VER-LAUNDER`、`E-TCB-SELF-CERT`）。
3. **跨越全部 10 大计算行业的 `+0 Wall 2 TCB` 保证（[RFC-004](RFC-004_WORLD_INDUSTRY_TEN_DOMAIN_CLOSURE.md)）**：`D01–D10` 中的每一种行业架构（金融、云/SaaS/CDC、密码学/语言安全（LangSec）、嵌入式/RTIC、电商/企业、科学计算/AI 张量、游戏/DSP、医疗健康、电信/存储、本地优先 UI/开发工具）均严格降级到冻结的 `GFC3-v1 Raw` 格式与 `mk_mask = 0x1FFF` 覆盖的 12 个微内核上。行业库位于 Zone A/B/C，新增 **`+0` Wall 2 crate**、**`+0` Wall 2 SLOC** 与 **`+0` 新 `mk_mask` 位**。

### 2.2 支柱 1：真实 GFC3-v1.1 契约降级与双见证反永真机制

1. **类型化契约 IR（`crates/gift-ir/src/module.rs`）**：

```rust
#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum ContractKind { Always, Keep, Never }

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum ContractScope {
    ModuleInvariant,
    FunctionPre { fn_def_id: u64 },
    FunctionPost { fn_def_id: u64 },
    StateTransition { fn_def_id: u64 },
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct TypedContractDef {
    pub contract_id: u32,
    pub kind: ContractKind,
    pub scope: ContractScope,
    pub name: Option<String>,
    pub span_offset: u32,
    pub span_len: u32,
    pub expr_root: u32, // Index into UpqModule::vc_expr_arena
    pub bound_vars: Vec<(String, u32, TypeId)>,
    pub expr_src: String, // Diagnostic display only; MUST NOT be parsed for semantics
}
```

2. **WP/SP VC 生成与产证求解组合（`crates/gift-verify/src/{vc_gen,portfolio,gfc3_emit}.rs`）**：
   - `generate_module_vcs(module: &UpqModule) -> Result<Vec<VcObligation>, VcGenError>` MUST 将 `UpqFunctionArena` 中的 SSA 基本块、分支守卫、受检算术、ADT 投影与线性守恒律降级为前提子句 `P`、目标子句 `G` 与否定目标子句 `!G`。
   - 生产模式下（`giftc verify`），`PortfolioConfig::forbid_unchecked_unsat` MUST 默认为 `true`；`ProofCertificate::UncheckedExternalUnsat` MUST 失效封闭拒绝。
   - Tier 1（`BuiltinDecisionEngine::ProofTrace`）与 Tier 2（经 `carcara` 验证的 `cvc5 --produce-proofs --proof-format-mode=alethe`）MUST 无损转译为 `Gfc3Emitter` 步骤（`RUP_ADD`、`FARKAS_I256`、`EQ_CHAIN`、`ADT_RULE`、`RES_CONS`）。
   - 发射证书前 MUST 通过两次独立的 SAT 查询：
     - `SAT(P)` 产出前提可满足性见证 `w_sat`（阻断 `P == false` 时的爆炸原理空洞真）。
     - `SAT(!G_ctx)` 产出违例可达性见证 `w_viol`（阻断 `G == true` 时的平凡/永真目标）。

3. **GFC3-v1.1 双见证协议与外部工作区（`crates/gift-tcb-core/src/gfc3.rs`）**：
   - 头部标志：`pub const GFC3_FLAG_REQ_DUAL_WITNESS: u16 = 0x0002;`（`GFC3_ALLOWED_FLAGS_MASK = 0x0003`，保留位 `0xFFFC` MUST 为零）。
   - 子句标志：`pub const CLAUSE_FLAG_IS_GOAL: u8 = 0x02;`（与 `CLAUSE_FLAG_IS_PREMISE = 0x01` 互斥；`0x00` 表示否定目标 `!G`；`0x03` 与 `0xFC` 失效封闭拒绝）。
   - `OP_ANTI_TAUT (0b100)` 语义：
     - `sub5 == 0`（`w_sat`）：验证赋值 `sigma` 满足所有 `CLAUSE_FLAG_IS_PREMISE` 子句。
     - `sub5 == 1`（`w_viol`）：验证赋值 `tau` 在遵守类型域约束的同时违反至少一条 `CLAUSE_FLAG_IS_GOAL` 子句。
   - `exec_anti_taut` MUST 通过结构化 β-归约（`Val::AdtCtor` 标签匹配 + `field_idx < len`）求值 `TermNode::AdtProj`，并通过经函数一致性校验的可选有限函数图表 `uf_entries: [(fn_id, arg_vals[], ret_val)]` 求值 `TermNode::App`。
   - 调用方提供的 `#![no_std]` 零堆工作区 `Gfc3Workspace<'w>` SHALL 取代固定 `CAP_*` 上限，提供 `default_64k()`（嵌入式）与 `standard_4m()`（`terms <= 16_384, clauses <= 16_384, lits <= 131_072, lin_vars <= 256`），并支持按义务流式证明单元在 `VerdictMux` 中以 Merkle 根聚合。

### 2.3 支柱 2：物理独立 Wall 2 四门重解析（`mk_mask = 0x1FFF`）

全部 12 个 Wall 2 微内核与 `gift-tcb-core` MUST 拒绝 Wall 1 摘要布尔值，仅对原始产物字节运作，清晰划分为四个规范 `VerdictMux` 门禁（`0x0001 | 0x0006 | 0x1878 | 0x0780 == 0x1FFF`，保留位 `0xE000 == 0`），并在 `tcb/gift-verdict-mux` 中由 `CrossGateBinding` 端到端密码学绑定：

| 门禁（`GateId`） | `allowed_mk_mask` | 所属微内核（`mk_mask` Bits `0..12`） | 唯一允许输入（原始字节） | 消除的 Wall 1 谎言字段 | 产出承诺 |
| :--- | :---: | :--- | :--- | :--- | :--- |
| **Gate 1（`Gate1Gfc3`，`0x01`）** | `0x0001` | `gift-tcb-core`（Bit `0`） | `gfc3_bytes: &[u8]`、`src_sha256`、`canonical_vc_skeleton_sha256` | 未绑定证明、缺失 `w_sat`/`w_viol`、复合 `RES_CONS` 掩码 | `vc_sha256`、`cert_sha256`、`dual_witness_ok`（唯一允许 `0x000F` 内非零 `invoked_ext_mask` 的门禁） |
| **Gate 2（`Gate2SrcMem`，`0x02`）** | `0x0006` | `gift-mk-src-za`（Bit `1`）、`gift-mk-memir`（Bit `2`） | 原始 Zone A UTF-8 `source_bytes: &[u8]` + 原始 `memir_bytes: &[u8]`（`MEMIR1`） | `ZoneAPurityFlags`、`inputs`/`outputs`、`termination_steps`、`cfg_paths`、`active_borrows`、`stack_frame_bytes`、`reuse_tokens`、`cow_fallback_count` | `src_sha256`、`canonical_vc_skeleton_sha256`、`ct_abi_taint_sha256`、`memir_sha256`、`verified_max_stack_bytes`、`verified_zero_cow` |
| **Gate 3（`Gate3MachSec`，`0x04`）** | `0x1878` | `gift-mk-mach-{rv64,a64,x86,wasm}`（Bits `3..6`）、`gift-mk-mpk-x86`（Bit `11`）、`gift-mk-crypto-ct`（Bit `12`） | 最终 ELF64/Mach-O/Wasm 二进制镜像、`ct_abi_taint_sha256`、`memir_sha256` | `CtInstr`、`EpilogueOp`、`in_gift_ct_section`、`loads_secret`、`returns_secret` | `bin_sha256`、`ct_section_sha256`、`taint_fixpoint_digest` |
| **Gate 4（`Gate4Domain`，`0x08`）** | `0x0780` | `gift-mk-epoch-lens`（Bit `7`）、`gift-mk-gpu-spirv`（Bit `8`）、`gift-mk-mmio-svd`（Bit `9`）、`gift-mk-rtic-srp`（Bit `10`） | 锚定于 `gift.lock` 的原始 lens/SPIR-V/SVD/SRP 产物字节 | 未经验证的 schema/GPU/MMIO/优先级元数据 | `domain_artifact_sha256`、逐内核密封回执 |

1. **Gate 2 — 源码与 MemIR（`tcb/gift-mk-src-za`、`tcb/gift-mk-memir`）**：
   - `gift-mk-src-za`：基于 `source_bytes` 的独立 `#![no_std]`、零依赖 LL(1) 词法/语法分析器。拒绝 `alloc`/`Box`/`Vec`/Zone B-C 效应、`port` 调用、未受守卫的 `/` 或 `%`、`panic`/`todo`/`unreachable` 以及无终止秩的循环。直接从解析后的 AST 提取规范 VC 骨架与 `Secret<T>` ABI 污点掩码。
   - `gift-mk-memir`：`MEMIR1`（`magic = "MEMIR1\0\0"`、`src_sha256[32]`、类型布局表、函数/基本块/指令流）的独立解码器。执行前向线性寄存器 CFG 不动点（Fixed Point）、PC 级 NLL 活跃借用位图、基于 `Call` 图的 Kahn 拓扑排序 + 自底向上 `maxStack(entry) <= 16_384`，以及零 `CowFallback` 操作码的 `DropRcCheck` -> `ReuseAlloc` 支配性检查。
2. **Gate 3 — 机器码与恒定时间（`tcb/gift-mk-crypto-ct` + `gift-mk-mach-*` + `gift-mk-mpk-x86`）**：解析物理 ELF64/Mach-O/Wasm 头部以定位 `.text.gift_ct` 节边界与符号入口。从 `ct_abi_taint_sha256` 初始化 `CtTaintState { reg_taint: u64, flags_taint: bool, stack_taint: [u64; 32] }` 并运行工作列表污点不动点，在 x86-64、AArch64、RV64 与 Wasm32 上对称强制 `G-CT-1..4`（禁止秘密污点分支/间接跳转/内存基址或变址操作数、恒定延迟 ALU 白名单、严格 `RET` 前尾声清零以及硬件 `DIT`/`DOITM`/`Zkt` 门禁）。
3. **Wall 2 生产入口（`bin/gift-verifier/src/main.rs`）**：新增 `--verify-bundle <dir|bundle.gfb>`，顺序调用 Gates 1–4 并将密封的 `GateReport` 回执传入 `VerdictMux::strict_all_gates`（强制 `r.mk_mask != 0 && (r.mk_mask & !r.gate.allowed_mk_mask()) == 0` 与全字段 `attestation_sha256`）。缺失门禁、保留位违规（`0xE000` / `0xFFF0`）或哈希失配 MUST 以非零码退出（`OverallVerdict::Rejected`）。

### 2.4 支柱 3：`gfc3_kernel.rs` 的 Charon/Aeneas -> Lean 4 `T2.5` 提取

1. **Aeneas 友好重构（`crates/gift-tcb-core/src/gfc3_kernel.rs`、`i256.rs`）**：
   - 将纯验证核 `verify_gfc3_core` 拆分至 `gfc3_kernel.rs`（零 `ExtCheckerFn` 函数指针；外部分发位于 `gfc3_ext.rs` 中经封闭枚举 `enum ExtSlotDispatch` 完成）。
   - 将全部捕获闭包与迭代器适配器（`.iter().all()`、`.take()`、`read_child`）替换为显式 `while i < n` 循环与具名自由函数。
   - 将 `read_bytes<const N>` 替换为非泛型 `read_bytes8` 与 `read_bytes32`。
   - 将生命周期嵌套结构体 `Cursor<'a>` 替换为值偏移 `pos: &mut usize` + 显式 `data: &[u8]`。
   - 将全部裸 `[i]` 索引与 `unreachable!()`（`L1485`）替换为显式边界检查，返回 `Err(Gfc3Error::CapacityExceeded | InvalidStepSub5(_))`（与 [RFC-003](RFC-003_ZERO_VULNERABILITY_RUNTIME_CABI_AND_SSOT.md) SEC-11 协同）。
2. **机械化提取与精化管线**：
   - `charon cargo --crate gift-tcb-core --preset=aeneas --dest artifacts/llbc/gift_tcb_core.llbc`
   - `aeneas -backend lean -split-files -dest proofs/lean4/Gift/Extracted/ artifacts/llbc/gift_tcb_core.llbc`
   - 手写并机检的桥接文件 `proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean` 导入 `Gift.Extracted.Funs` 并证明：
     - `i256_checked_add_sound` 与 `i256_checked_mul_sound`（`[u64; 4]` 二进制补码到 `Int` 的同态）
     - `decode_encode_roundtrip`（`PrefixVarint4` 双射）
     - `exec_rup_l3_sound`、`exec_farkas_l3_sound`、`exec_anti_taut_dual_l3_sound`
     - `T2.5` 主定理 `rust_verify_gfc3_l3_sound`：
       `Funs.verify_gfc3_core input art = .ok v -> Gfc3Spec.ValidHeader input /\ Gfc3Spec.UnsatClauses (decodeInputClauses input) /\ (v.dualWitnessVerified -> NonVacuousAndNonTautological input)`
3. **将 `T0` 常量一致与 `T2.5` 提取分离（`scripts/verify_l3_aeneas_bridge.py`）**：
   - 在 CI 中重新提取并运行 `git diff --exit-code proofs/lean4/Gift/Extracted/`，验证 `Gfc3L3Refinement.lean` 导入了 `Gift.Extracted.Funs`，并执行 `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check`（严格限定于 3 公理上限 `[propext, Classical.choice, Quot.sound]`）。保留 28 常量检查仅作为快速 **`T0`** 回归守卫；**仅当** Aeneas 与 `Gfc3L3Refinement.lean` 均通过时才授予 **`T2.5`** 状态。

### 2.5 支柱 4：Calf/AARA/FBIP 成本互模拟、具体 `BackendBisimulation`（`T3`）与 `Gift59` 纯化

1. **Calf 相位分离、AARA 二项势能与多步 FBIP（`Gift03`、`Gift57`）**：
   - 定义 `structure Cost3 where steps : Nat; allocs : Nat; peakStack : Nat` 与 `inductive Phase | extensional | intensional`。
   - 形式化与 `crates/gift-verify/src/smtlib.rs:1449-1547`（`AaraBinomialPotential`）同构的 `binom` 与 `evalPotential`，并证明 `aara_amortized_bound`：每步满足 `stepCost + Phi(s') <= Phi(s)` 蕴含 `sum(stepCost) <= Phi(s0) - Phi(sm) <= Phi(s0)`。
   - 将 `Gift57` 升级为多步 `execPureTrace` / `execPerceusTrace`，并证明 `fbip_zero_alloc_cost_bisim`：满足 Gate 2 `rc == 1` 尺寸/对齐复用不变量的每条多步轨迹，均与纯函数式执行强值互模拟，且累计堆分配成本严格为 `0`。
2. **具体小步编译器互模拟（`BackendBisimulation.lean`）**：
   - 定义具体的 `UpqCoreProg`、`WasmCoreProg` 与 `Rust0CoreProg` 及确定性小步语义（`DeterministicLts`）、可执行编译器 `compileUpqToWasm` 与 `compileUpqToRust0`，以及结构化构造的 `upqToWasmForwardSim` / `upqToRust0ForwardSim` 实例（无外部 `ForwardSim` 假设参数）。
   - 将 `ctXor`/`ctOr` 修正为真实按位运算（`BitVec 64` `^^^`/`|||`），将 `CtLeakEvent` 升级为 `{ alu(pc, opTag, latency), branch(pc, taken), memAccess(pc, addr) }`，并证明 `ct_taint_free_trace_equiv`（Gate 3 无污点程序的泄漏轨迹无干扰性）。
3. **将 `Gift59`（及 `Gift60-64`）纯化为耦合权衡流形**：
   - 删除 `giftOptimal` 与 `giftOptimal_weakly_dominates_all_feasible`。
   - 在 `FeasibleManifold P L` 中以四条跨轴耦合不等式替代非耦合盒边界：
     1. **MDL 语法-语料双曲权衡**：`grammarMdl L + corpusMdl L >= H_domain /\ (grammarMdl L < K_basis -> overloadCount L >= K_basis - grammarMdl L)`
     2. **Rice/停机覆盖率-税负权衡**（锚定 `Gift41`）：`autoProofCoverage L + decidableSafetyMargin L <= C_rice /\ (humanControlTax L = 0 -> mustEscalateOrBound L)`
     3. **Wall 2 TCB 与证书开销权衡**：`wall2TcbSize L * proofOverheadFactor L >= K_check`
     4. **CAP/PACELC 一致性-延迟权衡**（锚定 `Gift42`）：`strongConsistency L = true -> coordLatencyCost L >= delta_net \/ calmMonotonicOnly L = true`
   - 证明反乌托邦哨兵定理 `no_utopia_point_in_coupled_manifold`（给出两个互不支配的可行点以证不存在乌托邦点）与 `gift_on_nondegenerate_pareto_frontier`（证明任一轴上的严格改进必迫使另一耦合轴退化）。更新 `Gift64::g20_universal_global_pareto` 以同时引用这两条定理。

## 3. 有序实施计划（精确签名与依赖 DAG）

执行 DAG：`Phase A (A1 -> A2 -> A3 || A4 -> A5)`、`Phase B (B1 || B2 || B3 -> B4)`、`Phase C (C1 -> C2 -> C3 -> C4)`、`Phase D (D1 || D2 || D3 || D4)` 汇聚至统一的负例测试与 `T2.5`/`T3` CI 门禁。

| 任务 | 目标文件 | 精确结构体 / 函数 / 定理签名 |
| :--- | :--- | :--- |
| **A1** | `crates/gift-ir/src/module.rs` | `ContractKind`、`ContractScope`、`TypedContractDef`、`UpqModule::typed_contracts: Vec<TypedContractDef>`、`VcExprArena` |
| **A2** | `crates/gift-verify/src/vc_gen.rs` *（新增）* | `pub fn generate_module_vcs(module: &UpqModule) -> Result<Vec<VcObligation>, VcGenError>`、`pub fn lower_fn_to_premises(arena: &UpqFunctionArena, ...) -> Vec<Term>` |
| **A3** | `crates/gift-verify/src/{portfolio,smtlib}.rs` | `PortfolioConfig::forbid_unchecked_unsat: bool`、`translate_builtin_trace_to_gfc3`、`parse_carcara_alethe_to_gfc3` |
| **A4** | `crates/gift-tcb-core/src/gfc3.rs`、`crates/gift-verify/src/gfc3_emit.rs` | `GFC3_FLAG_REQ_DUAL_WITNESS = 0x0002`、`CLAUSE_FLAG_IS_GOAL = 0x02`、`State::exec_anti_taut(..., sub5: u8, ...)`、`Gfc3Workspace<'w>` |
| **A5** | `bin/giftc/src/main.rs`、`crates/gift-verify/src/gfc3_emit.rs` | 重写 `verify_module` 与 `verify_module_contracts_and_emit_gfc3`；删除 `L709-795` 永真式与 `L1448` 伪造 `add_refutation_pair` |
| **B1** | `tcb/gift-mk-src-za/src/lib.rs` | 删除 `ZoneAPurityFlags`；新增 `pub fn verify_zone_a_source(source_bytes: &[u8]) -> ZoneAVerdict`、`ZaLexer`、`ZaParser`、`check_purity_and_totality`、`extract_vc_skeleton_and_ct_abi`（Gate 2，Bit `1`） |
| **B2** | `tcb/gift-mk-memir/src/lib.rs` | 删除标量 `MemIrCertificate`；新增 `pub fn verify_memir_bytes(memir_bytes: &[u8], expected_src_sha256: &[u8; 32]) -> MemIrVerdict`、`decode_memir1`、`check_linear_cfg_fixpoint`、`check_nll_borrows`、`compute_dag_max_stack`、`check_perceus_reuse_dom`（Gate 2，Bit `2`） |
| **B3** | `tcb/gift-mk-crypto-ct/src/lib.rs`、`tcb/gift-mk-mach-*/src/lib.rs` | 删除 `CtInstr`/`EpilogueOp`/`in_gift_ct_section`；新增 `pub fn verify_ct_binary(image: &[u8], arch: TargetArch, ct_abi_taint_sha256: &[u8; 32], abi_table: &[CtAbiEntry]) -> Result<CtVerdict, CtViolation>`、`CtTaintState`（Gate 3，Bits `3..6, 11..12`） |
| **B4** | `tcb/gift-verdict-mux/src/lib.rs`、`bin/gift-verifier/src/main.rs` | `CrossGateBinding`、`VerdictMux::strict_all_gates`（`mk_mask = 0x1FFF`）、`gift-verifier --verify-bundle <dir>` |
| **C1** | `crates/gift-tcb-core/src/gfc3_kernel.rs` *（新增）* 与 `i256.rs` | `pub fn verify_gfc3_core(input: &[u8], artifact_sha256: &[u8; 32], ws: &mut Gfc3Workspace) -> Result<Gfc3Verdict, Gfc3Error>`（零 Aeneas 阻塞项） |
| **C2** | `proofs/lean4/Gift/Extracted/{Types,Funs}.lean` *（生成）* | Charon + Aeneas 生成的 `Funs.{verify_gfc3_core, decode_prefix_varint4, exec_rup, exec_farkas, exec_anti_taut, i256_checked_add, i256_checked_mul}` |
| **C3** | `proofs/lean4/Gift/Refinement/Gfc3L3Refinement.lean` *（新增）* | `i256_checked_add_sound`、`i256_checked_mul_sound`、`exec_rup_l3_sound`、`exec_farkas_l3_sound`、`exec_anti_taut_dual_l3_sound`、`rust_verify_gfc3_l3_sound` |
| **C4** | `scripts/verify_l3_aeneas_bridge.py` *（新增）* | `verify_llbc_freshness()`、`verify_extracted_lean_diff()`、`verify_axiom_check_clean()` |
| **D1** | `proofs/lean4/Gift/Core/Gift03_Mvs2aOwnershipPerceus.lean` | `Cost3`、`Phase`、`binom`、`evalPotential`、`aara_amortized_bound`、`perceus_calf_extensional_bisim`、`perceus_fbip_cost_refinement` |
| **D2** | `proofs/lean4/Gift/Core/Gift57_PerceusAndZoneCSoundness.lean` | `CostTrace`、`execPureTrace`、`execPerceusTrace`、`CostBisim`、`fbip_zero_alloc_cost_bisim`、`aara_potential_matches_perceus_reuse` |
| **D3** | `proofs/lean4/Gift/Refinement/BackendBisimulation.lean` | `UpqCoreInstr`、`compileUpqToWasm`、`compileUpqToRust0`、`upqToWasmForwardSim`、`upqToRust0ForwardSim`、`concrete_multi_target_bisim`、`ct_taint_free_trace_equiv` |
| **D4** | `proofs/lean4/Gift/Core/Gift59_ParetoOptimalityFoundations.lean`、`Gift60-64` | 删除 `giftOptimal`；新增 `CouplingParams`、`FeasibleManifold`、`no_utopia_point_in_coupled_manifold`、`gift_on_nondegenerate_pareto_frontier`；更新 `Gift64::g20_universal_global_pareto` |

## 4. 验收标准与对抗验证门禁

| 门禁 ID | 验证目标 | 对抗 / 回归测试 | 强制通过标准 |
| :--- | :--- | :--- | :--- |
| **V01** | `GAP-V3-01` 闭环 | 输入包含以下情形的 `.gift` 夹具：(a) 矛盾前提 `always x > 5 && x < 2`，(b) 平凡永真式 `keep 1 + 1 == 2`，(c) 无守卫扣款上的伪不变量 `keep balance >= 0` | 三者在 `giftc verify` 下均失效封闭失败（`ExitCode != 0`）；合法受守卫契约发射的 `.gfc3` 被 `gift-verifier` 接受，且翻转任意 1 位即被拒绝。 |
| **V02** | Gate 2 源码独立性（`Bit 1`） | 传入含 `alloc` 或未守卫 `/` 且附带伪造元数据的 Zone A 源码 | `gift-mk-src-za::verify_zone_a_source` 仅凭 `source_bytes` 拒绝。 |
| **V03** | Gate 2 MemIR 独立性（`Bit 2`） | 传入含递归环、栈深度 `> 16_384`、重复消费 `ReuseToken` 或 `CowFallback` 的 `MEMIR1` 流 | `gift-mk-memir::verify_memir_bytes` 100% 拒绝全部违规。 |
| **V04** | Gate 3 机器码 CT（`Bits 3..6, 11..12`） | 传入含秘密污点 `Jcc`、秘密 SIB 变址、`IDIV` 或缺失尾声清零的已编译 `.text.gift_ct` 二进制 | `gift-mk-crypto-ct::verify_ct_binary` 100% 拒绝；干净 CT 二进制通过 `VerdictMux::strict_all_gates`。 |
| **V05** | 跨门 `0x1FFF` 绑定 | 向 `gift-verifier --verify-bundle` 提供产物 A 的有效 Gate 1/2 回执与产物 B 的有效 Gate 3 回执（或在 `0xE000`/`0xFFF0` 中置任意保留位） | `OverallVerdict::Rejected`（`ExitCode != 0`）。 |
| **V06** | Charon/Aeneas `T2.5` 零漂移 | 在固定版本 Charon/Aeneas 容器中运行 `scripts/verify_l3_aeneas_bridge.py` | `git diff --exit-code proofs/lean4/Gift/Extracted/` 退出码 0；`LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check` 报告 0 `sorry`、0 `admit`、0 自定义 `axiom`、0 `unsafe`、0 `partial`、0 `native_decide`。 |
| **V07** | TCB 卫生与 SLOC | 运行 `cargo fmt --all -- --check` 后执行 `check_tcb_sloc.py` | `#![no_std]`、`#![forbid(unsafe_code)]`、0 外部依赖，以及 `rustfmt` 后 Wall 2 SLOC 上限（`gift-tcb-core <= 2,000`、`gift-verdict-mux <= 220`、`gift-verifier <= 400`，各 `gift-mk-*` 位于其宪章上限内）全部通过。 |

## 5. 证明层级诚实原则边界

在 Phases A、B、C、D 全部通过门禁 `V01..V07` 之前，文档 MUST NOT 宣称 `T2.5` 提取 TCB 精化、`T3` 认证代码生成或完整 Wall 2 独立性。完成后，`T2.5` 状态仅适用于 `crates/gift-tcb-core/src/{gfc3_kernel.rs, i256.rs}`；所有未提取的编译器与运行时 crate MUST 继续按其已验证层级（`T0` / `T1` / `T2`）诚实报告。
