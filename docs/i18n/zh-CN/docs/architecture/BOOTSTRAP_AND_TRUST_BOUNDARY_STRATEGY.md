> **语言**: [English](../../../../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md) | **简体中文**

# Gift 自举（Self-Hosting）、燃料有界停机与信任边界策略

> 本架构规范正式确立 Gift 关于非图灵完备 Zone A 编译、燃料有界停机、为何明确拒绝完整 Wall-1（`giftc`）自举、三二进制工具链与 6 层运行时栈如何维持严格权限分离，以及 Wall-1（Rust + 反重复造轮子工业级轮子）与 Wall-2（零依赖 Rust TCB）如何在统一 `T0`–`T3` 证明层级上演进的第一性原理立场。实时 SLOC 与二进制体积见 [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) 与 [`BENCHMARKS.md`](../../BENCHMARKS.md)。

**文档编号**：`GIFT-ARCH-BOOTSTRAP-TRUST-STRATEGY-2026` · **版本**：`v0.3.0` · **层级**：工程架构规范（`docs/architecture/`）· **规范性词汇**：RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）。

**交叉引用**：信任边界、SLOC 预算与安全（[`TRUST_BOUNDARY.md`](../../TRUST_BOUNDARY.md)、[`SECURITY_AND_THREAT_MODEL.md`](../reference/SECURITY_AND_THREAT_MODEL.md)、[`spec/06_VERIFICATION_AND_WALL2_TCB.md`](../../spec/06_VERIFICATION_AND_WALL2_TCB.md)）；4 层轮子隔离与后端架构（[`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)）；10 大行业零关键字域架构（`D01`–`D10`，[`docs/domains/README.md`](../domains/README.md)）；实时 Crate 拓扑与经验证体积（[`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology)、[`BENCHMARKS.md`](../../BENCHMARKS.md)）；形式证明矩阵与开放缺口（[`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)、[`OPEN_GAPS.md`](../../OPEN_GAPS.md)）；`T2.5` Rust-to-Lean 等价桥（[`TcbRustEquivalence.lean`](../../../../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean)、[`verify_l25_tcb_equivalence.py`](../../../../../scripts/verify_l25_tcb_equivalence.py)）；永久 Rust `giftc` 非自举架构裁决（[`ADR-078`](../adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)）；语言表达力、Stage-0 确定性与四目标执行一致性基准套件（[`compiler/README.md`](../../../../../compiler/README.md)、[`compiler/bootstrap_driver.gift`](../../../../../compiler/bootstrap_driver.gift)）。

## 1. 为何编译器 Pass 不需要无界图灵完备性

系统编程语言设计中常见的误区是：语言核心层必须允许任意无界循环，才能编写编译器 Pass 或验证程序。第一性原理编译理论恰恰证明了相反结论：

1. **有限输入上的结构递归与有界 Pass**：每个核心前端、验证与 IR 变换都在有限、不可变的输入产物（源码字节切片、AST、SSA 内存池或证明证书）上运行：
   - **词法扫描**（`compiler/zone_a/lexer.gift`）是在输入字节上严格 $O(n)$ 步停机的有限状态转换器。
   - **LL(1) 解析**（`compiler/zone_a/parser.gift`，`k = 1`，嵌套深度 `<= 64`）受词元数与文法深度结构性约束。
   - **类型合一、线性 MemIR 借用检查与效应行消解**（`compiler/zone_b/{typeck,memir,effect}.gift`）在有限符号表、有限基本块与有限效应行上运行。
   - **SSA 构造、支配树与 `GFC3-v1` 证书核验**（`cytron_ssa`、`compiler/zone_a/tcb_check.gift`、`gift-tcb-core`）遍历有限图或线性证明流，具有确定性步数上界。
2. **CompCert 先例**：CompCert（Leroy 等）已在工业尺度上证明，完整的优化 C 编译器（前端、RTL/SSA 优化、寄存器分配验证与多目标机器码发射）几乎全部可用 Coq 中**非图灵完备**的全函数语言 Gallina 写成。结构递减 Pass 天然停机；非结构不动点迭代（如数据流分析）接受显式递减的燃料计数器；OS I/O、CLI 编排与非可信启发式预处理则居于薄宿主外壳之中。
3. **Gift 的三区制分离（`Zone C -> Zone B -> Zone A`）与 6 层运行时栈**：Gift 在语言语义与 6 层无环运行时栈上强制执行同一架构边界（[`SECURITY_AND_THREAT_MODEL.md §2`](../reference/SECURITY_AND_THREAT_MODEL.md)）：
   - **Zone A（`core_m0`）**：纯函数、全函数、非图灵完备核区（`0` 堆分配、`0` `port`/FFI、`0` `unsafe`），承载确定性状态机、词法/句法预测器与 `GFC3-v1` 单步校验。
   - **Zone B（`dist_m2`）**：托管、确定性分析与燃料有界不动点 Pass（结构化类型检查、MemIR 借用平衡、效应行消解、IR 优化），严禁直接访问 OS 或 FFI。
   - **Zone C（`app_host`）**：宿主边界，掌管 OS I/O、文件系统/网络/LSP 传输、启发式搜索编排与经审计外部运行时轮子——经由 6 层运行时栈暴露（L0 隔离的 `gift-secret-mem`/`gift-ffi-bridge` -> L1 单一所有权资源内核 -> L2 `OsKernelHost` 13 位能力沙箱 -> L3 `StdHostBridge` -> L4 `UpqVm` 与 `NativeHostRuntime` -> L5 `TestOnly` DST/Jepsen 测试夹具）。

依赖方向 **MUST** 严格自上而下（`Zone C -> Zone B -> Zone A`）。将 I/O 与启发式搜索置于 Zone B/C，使 Zone A 在全部十大行业域中均保持全函数、可判定与极简可审计（[`docs/domains/README.md`](../domains/README.md)）。

## 2. 燃料有界停机（`fuel`）

当算法涉及开放搜索、协作式多任务或无法由结构递归静态保证停机的不动点迭代时，Gift 用**燃料有界执行（fuel-bounded execution）**取代无界循环。

### 2.1 形式化定义

`fuel` 是显式、严格单调递减的步数预算（$f \in \mathbb{N}$，运行时以 `u64` 表示），传入每个可能不停机的求值或搜索状态——直接类比 **Wasmtime fuel** 与 **EVM gas**：

```text
Step : (State, fuel: u64) ->
  | Done(Value, fuel_rem)                where fuel_rem <= fuel
  | Yield(State', fuel - cost)           where cost >= 1 and fuel >= cost
  | Cancel(FuelExhausted { budget })     when  fuel < cost
```

- **严格单调性**：每次基本跃迁消耗确定性代价 $c \ge 1$，保证至多在 $\lfloor \text{budget} / c_{\min} \rfloor$ 步内停机。
- **确定性失败关闭结果**：耗尽 `fuel` **MUST NOT** 挂起、触发不安全 Panic 或产生非确定性挂钟超时；它确定性跃迁至 `Cancel(FuelExhausted)`（或显式求解器预算耗尽诊断），跨机器与目标平台保持逐比特可复现性。

### 2.2 在 Gift 各引擎中的强制落地

| 引擎 / 子系统 | Crate / 位置 | 燃料机制与确定性耗尽行为 |
| :--- | :--- | :--- |
| **`UpqVm` 参考虚拟机** | [`crates/gift-runtime`](../../../../../crates/gift-runtime/src/vm.rs) | 增量 `VmStepper` 约束差分求值（`giftc build --verify-diff`）与执行循环；算术陷阱（`0x0010..0x0015`）映射至不可重试的 `Outcome4::Halt`。 |
| **`StructuredScheduler` 与 `c_abi` / `StdHostBridge`** | [`crates/gift-runtime`](../../../../../crates/gift-runtime/src/) | 协作式确定性异步任务在宿主计量的 `fuel_budget` 下运行；耗尽返回 `TaskOutcome::Cancel(CancelReason::FuelExhausted { budget })`。L2–L4 能力策略与 L0 `gift-ffi-bridge` 对原生/Cranelift、Rust-0 与 Wasm 宿主调用强制失败关闭门禁。 |
| **`decide` SMT / 证明搜索** | [`crates/gift-verify`](../../../../../crates/gift-verify/) · [`diag.rs`](../../../../../crates/gift-ir/src/diag.rs) | 约束求解器搜索步数；耗尽发射诊断 `E-DECIDE-FUEL-EXHAUSTED`，避免在不可判定算术（`QF_NIA`）上挂死。 |
| **E-Graph 与八边形 CEGAR** | [`crates/gift-ir`](../../../../../crates/gift-ir/) · [`range_cert.rs`](../../../../../crates/gift-verify/src/range_cert.rs) | Stage 4 UW PLSE `egg` 等式饱和在固定迭代/节点燃料下运行；局部 CEGAR 紧致八边形精化上限为 `DEFAULT_OCTAGON_FUEL = 4_096`（最多 `24` 个变量），超限失败关闭回退至健全标量区间。 |

## 3. 为何明确拒绝完整 Wall-1（`giftc`）自举（反架构判定）

Gift **明确拒绝**将整个生产编译器（`giftc` 及全部 Wall-1 Crate）用 Gift 自身重写的传统虚荣里程碑。两项第一性原理理由主导此裁决：

1. **直接违背 4 层反重复造轮子（Anti-NIH）轮子隔离原则**：
   - Wall-1 依靠 Feature 门禁后经审计的生态轮子实现工业级代码生成、优化与 IDE 体验（[`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md §5`](ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md#5-tier-2-与-tier-3完整反重复造轮子anti-nih工业级轮子栈默认启用)）：Bytecode Alliance Cranelift（`cranelift-{codegen,frontend,module,object}`、`ISLE`、`regalloc2`、`target-lexicon`、`object`）——涵盖与 `elf64`、`macho64`、`pe64`、`wasm`、`rust0`、`UpqVm` 并列的 **Cranelift AOT 原生可执行文件发射**（`--target cranelift-exe`）——以及 `wasm-encoder` + `wasmparser`、UW PLSE `egg`、`blake3`、`lsp-types`、`serde`/`serde_json`/`toml`、`clap`、`miette`，外加经由 Lane 2B（`giftc eject` / `--target rust0`）接入的 `rustc -C opt-level=3`（LLVM）。
   - 用 Gift 重写指令选择、SSA 寄存器分配、Wasm 二进制编码、等式饱和、BLAKE3 与 LSP 协议管道将耗费数年维护预算、拉低代码质量并直接违背 Gift 的 Anti-NIH 纪律。
2. **Ken Thompson 的《Reflections on Trusting Trust》（1984）**：
   - 自举**既不证明形式健全性，也不证明安全性**。正如 Thompson 所证，被植入后门或存在误编译的 Stage-0 编译器二进制可以静默将同一缺陷注入 Stage-1 与 Stage-2 产物，同时完美通过逐比特不动点自举校验（`sha256(Stage-1) == sha256(Stage-2)`）。
   - 真正的信任来自**独立核验**（Wall-2 `gift-verifier`）、**6 路多元双重编译（DDC）**（`gift-ops ddc`）、差分执行（`--verify-diff`）以及机器核验形式证明——绝非循环自编译。

**规范性三二进制策略**：Wall-1 清晰拆分为 `giftc`（编写、编译、本地执行/测试、LSP/MCP、本地 `pkg`）与 `gift-ops`（6 路 DDC、sysroot、SBOM、GDPR PITR、SRE 探针、`GFTREC01` 重放），而 Wall-2 保持为物理隔离的独立 `gift-verifier` 二进制。

## 4. Zone A / Wall-2 与手写零依赖 Rust TCB 的权衡分析

更深层的架构问题是：**Wall-2（物理隔离 TCB 验证器）** 应以纯 Zone A Gift 编写，还是维持手写、零依赖、`#![no_std]`、`#![forbid(unsafe_code)]` Rust。其权衡如下：

| 维度 | 手写零依赖 Rust Wall-2 TCB（现行 SSOT） | Zone A Gift 编写的 Wall-2 验证器（假设方案） |
| :--- | :--- | :--- |
| **形式纯度与停机性** | 依托 `#![no_std]`、`#![forbid(unsafe_code)]`、`just dag`（`0` 外部 Crate）、`scripts/check_tcb_sloc.py`（`just sloc`）、`src/` 内零内联 `#[cfg(test)]` 以及严格有界循环纪律；Rust 语言本身允许未加守卫的无界循环。 | 通过语言构造（Zone A `core_m0` 保证）强制全函数、零堆、零 `port` 与有界执行。 |
| **与 Lean 4 的零漂移对齐（`T0` / `T1` / `T2.5`）** | **`T1` 抽象模型 + `T2` 线协议精化 + `T0`/`T2.5` [`TcbRustEquivalence.lean`](../../../../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean)**：**96** 个 `.lean` 文件、**27,697** 条经审计声明（`lake exe axiom-check`），以及 **28/28** 线协议常量、操作码、位掩码与域隔离标签通过 [`verify_l25_tcb_equivalence.py`](../../../../../scripts/verify_l25_tcb_equivalence.py) 与 `crates/gift-tcb-core/src/gfc3.rs`、`tcb/gift-verdict-mux/src/lib.rs` 机械交叉校验。完整 **`T3` Charon/Aeneas** Rust-to-Lean 函数级提取仍开放。 | 与 Lean 4 纯函数核心语义距离更近，若 Gift-to-machine 编译器可信，未来直接提取或对应更简单。 |
| **性能与二进制体积** | 由独立宿主 `rustc` 直接编译，零运行时开销；宪法上限（核心 `<= 2,000`、多路复用器 `<= 220`、验证器 `<= 400`、单微内核 `<= 450`）由 [`check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py) 审计并在 [`SYSTEM_SNAPSHOT.md`](../generated/SYSTEM_SNAPSHOT.md#workspace-topology) 实时投影。 | 须依赖 Gift 自身代码生成后端（Tier 1、Cranelift 或 Rust-0 弹射）抵达原生代码，在匹配宿主 `rustc` 可审计性前多出一层间接转换。 |
| **自举与 Wall-1 / Wall-2 独立性** | **严格独立于 `giftc`**：Wall-1 至 Wall-2 零依赖边（`just dag`），彻底消除编译器与验证器之间的循环信任。 | **破坏独立性**，除非由已认证 Stage-0 编译器编译或经外部翻译验证器核验——否则重新引入 Trusting Trust 循环。 |

### 4.1 `compiler/zone_{a,b,c}/*.gift`、`compiler/bootstrap_driver.gift` 与 `examples/v1_showcase/` 的角色

Gift 维护一套完整的 10 文件三区制 Gift 编译器核心（`compiler/zone_a/{lexer,parser,tcb_check}.gift`、`compiler/zone_b/{typeck,memir,effect}.gift`、`compiler/zone_c/{codegen,runtime,ops}.gift`），由 [`compiler/bootstrap_driver.gift`](../../../../../compiler/bootstrap_driver.gift) 统一驱动；其定位**并非**替代 `giftc` 或破坏 Wall-2 独立性，而是作为**可执行自吃狗粮与多目标差分预言机**（`scripts/verify_bootstrap.py`），并与 `examples/v1_showcase/` 中的 **7 个** 活体展示应用（含 [`07_full_stack_runtime_app.gift`](../../../../../examples/v1_showcase/07_full_stack_runtime_app.gift)）互补：

- **语言自吃狗粮（Dogfooding）**：在真实编译器与运行时管线上验证 Gift 三区制分层（`core_m0` / `dist_m2` / `app_host`）、`I64` 全算术、线标签结构体、穷举 `match` 与燃料计账。
- **多目标差分预言机**：在 `elf64`、`rust0`、Node `wasm` 与 `UpqVm`（`108`）上编译并执行 `compiler/bootstrap_driver.gift`；`scripts/verify_cross_target_live.py` 则跨 Cranelift AOT（`--target cranelift-exe`）、`elf64`、`macho64`、`pe64`、`wasm`、`rust0` 与 `GFC3` 验证 `examples/v1_showcase/01..07`。
- **逐比特可复现性门禁**：校验发射出的 `elf64`、`wasm`、`gfc3` 与 `rust0` 产物满足 **Pass 1 == Pass 2 SHA-256** 确定性，即时捕获非确定性 `HashMap` 遍历或宿主环境泄漏。

## 5. 长期演进路线：今日统一 `T0`–`T2.5`，明日 `T3` 机械化保证

Gift 的信任边界路线图依托统一的 **`T0`–`T3` 证明层级阶梯**，将务实编译器工程与形式保证演进清晰解耦：

1. **Wall-1（永久架构 —— 非可信工业级宿主）**：
   - 保持 Wall-1（`giftc` 与 `gift-ops`）基于 **Rust + 经审计工业级轮子**（`cranelift-*`、`wasm-encoder`/`wasmparser`、`egg`、`blake3`、`lsp-types`、`clap`、`miette`，外加 Lane 2B `giftc eject` -> `rustc`/LLVM），并由 6 层 `gift-runtime` 栈支撑。
   - 未经独立核验绝不将 Wall-1 产物提升至 `EvidenceLevel::Trust` 以上；持续扩展跨后端差分覆盖（`GAP-V3-03`）与 `UpqVm` `--verify-diff` 校验。
2. **Wall-2（当前 `T0` + `T1` + `T2` + `T2.5` 闭合与卫生门禁）**：
   - 坚守严格 `0` 外部 Crate、全库 `#![no_std]`、`#![forbid(unsafe_code)]`、`src/` 下 `0` 内联 `#[cfg(test)]` 以及硬性 SLOC 预算（核心 `<= 2,000`、多路复用器 `<= 220`、验证器 `<= 400`、单微内核 `<= 450`），由 `just dag` 与 [`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py)（`just sloc`）审计。
   - 维护 **`T0` / `T2.5` Rust-to-Lean TCB 交叉等价性**（[`TcbRustEquivalence.lean`](../../../../../proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean) + [`scripts/verify_l25_tcb_equivalence.py`](../../../../../scripts/verify_l25_tcb_equivalence.py)）：**96** 个 `.lean` 文件、**27,697** 条经审计声明（`lake exe axiom-check`），以及 **28/28** 线协议常量、操作码、位掩码与域隔离标签在 Lean 4 与 Rust（`gfc3.rs`、`gift-verdict-mux`）之间机械交叉校验。
3. **Wall-2（长期 `T3` 演进 —— Charon/Aeneas 提取与翻译验证）**：
   - **诚实的 `T2.5` 与 `T3` 区分**：`T2.5` 证明 Lean 4 与 Rust TCB 之间逐比特的常量、操作码、位掩码、域标签一致性及关键谓词定理；它**不**对完整 Rust TCB 控制流执行机械提取或函数级双模拟证明。
   - 随着 Rust-to-Lean 函数级翻译工具链（**Charon/Aeneas** 级别管线）成熟，将 Wall-2 从 **`T0`–`T2.5`** 推进至 **`T3` 机器核验精化**：
     - **路径 A（基于 Charon/Aeneas 的可验证安全 Rust TCB）**：将 `#![no_std]`、`#![forbid(unsafe_code)]` 的 Rust Wall-2 Crate 机械翻译至 Lean 4，并针对 `T1`/`T2` 形式规范（`proofs/lean4/`）消解完整函数级精化。
     - **路径 B（翻译验证与提取）**：从 Lean 4 提取经认证的证书核验器，或将非可信 Wall-1 代码生成与形式验证的翻译验证器配对，在不牺牲 Wall-1 反重复造轮子工业性能与 Wall-2 物理隔离简洁性的前提下闭合 `T3` 双模拟缺口。
