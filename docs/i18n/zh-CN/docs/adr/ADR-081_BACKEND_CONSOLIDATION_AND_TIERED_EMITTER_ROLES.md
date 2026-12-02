> **语言**: [English](../../../../../docs/adr/ADR-081_BACKEND_CONSOLIDATION_AND_TIERED_EMITTER_ROLES.md) | **简体中文**

# ADR-081：多后端整合与分层发射器职责裁决

- **ADR 编号**：`ADR-081`
- **状态**：已接受（`规范性架构决策`）
- **日期**：`2026-12-03`
- **作用域**：`crates/gift-codegen/`、`crates/gift-runtime/`、`crates/gift-ir/`、`bin/giftc/`
- **协调文档**：[`RFC-001`](../../../../../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md)、[`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../../../../../docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md)、[`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)、[`ADR-076`](../../../../../docs/adr/ADR-076_CLEAN_SPEC_STAR11_AND_ANTI_NIH_DUAL_LANE.md)
- **规范用语**：RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY`）

## 1. 背景与架构张力

Gift 维护单一的 GPQ-SSA 中间表示（`crates/gift-ir` 中的 `UpqModule` / `UpqFunctionArena`）以及气隙隔离、零外部依赖的 Wall 2 独立可信计算基（TCB）验证器（`gift-verifier` 与 12 个 `tcb/gift-mk-*` 微内核）。然而在 `gift-ir` 下游，[`RFC-001`](../../../../../docs/rfcs/RFC-001_ESCAPE_I64_AND_BACKEND_CONSOLIDATION.md) 与 [`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`](../../../../../docs/architecture/ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md) 之间形成了两股相互竞争的架构张力：

1. **反重复造轮子（Anti-NIH）维护压力（`RFC-001`）**：`crates/gift-codegen` 在已集成工业级代码生成 crate（`cranelift-*`、`object`、`wasm-encoder`、`wasmparser`）及可弹出 `Rust-0` 发射器（`rust0/`）的同时，积累了手写原生汇编器（`x86_64.rs`、`aarch64.rs`、`riscv64.rs`）。若将手写汇编器膨胀为完整优化编译器，将重复造 LLVM 与 Cranelift 数十年的工程轮子，形成不可持续的维护负担。
2. **可审计性、常量时间与差分验证保证压力（`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`）**：若一刀切删除全部直接原生发射器，将损失三项关键保证属性：
   - **零外部依赖原生自举与可审计性**（不依赖 Cranelift 或 LLVM 的 `--no-default-features` 编译路径）。
   - **6 路多样化双重编译（DDC）与差分测试**（`CraneliftDev`、经由 `Rust-0` 的 `LlvmRelease`、`WasmDet`、`Rv64Native`、`A64Native`、`ReferenceVm`），依靠独立降级路径捕获单后端误编译缺陷。
   - **面向 `Secret<T>` 内核的直接常量时间（`.text.gift_ct`）机器码发射**，避免通用优化后端（LLVM / Cranelift）将无分支掩码改写回依赖机密的条件分支或消除尾声清零存储。

本 ADR 为 `crates/gift-codegen` 与 `crates/gift-runtime` 中的每一个后端确立永久、明确的分层边界。

## 2. 裁决：两层后端整合架构

Gift 中的每一个执行与代码生成后端均被精确分配至以下两个规范层级之一；任何后端 `MUST NOT` 超越其所属层级的职责范围。

| 层级 | 定位与职责 | 归属后端 | 优化与特性作用域 |
| :--- | :--- | :--- | :--- |
| **Tier-1** | **生产主力后端** | `Cranelift`、`Rust-0`、`Wasm32`、`UpqVm` | 完整覆盖 `Gift Core v1.0` 语义（非标量结构体、带载荷枚举、切片、数组、单态化泛型、Zone A/B/C 契约）、工业级优化（`Cranelift` / `rustc -C opt-level=3`）、确定性沙箱及规范参考执行。 |
| **Tier-2** | **零外部依赖审计、差分与常量时间参考发射器** | 手写 `x86_64`、`aarch64`、`riscv64`（含直接 `pe64` / `macho64` 容器） | 从 `UpqModule` 直接降级的精简、可审计、零外部依赖路径，专用于差分预言机一致性、6 路 DDC 以及确定性 `.text.gift_ct` 常量时间发射。**严禁重复实现 LLVM/Cranelift 级优化 Pass。** |

### 2.1 Tier-1：生产主力后端

所有生产工作负载、发布二进制与生态集成 `MUST` 以四条 Tier-1 通道之一为目标：

1. **`Cranelift`（`crates/gift-codegen/src/cranelift_backend.rs`）**：主力快速原生后端，面向开发构建（`giftc build --target cranelift`）与跨架构 ELF 目标文件发射（通过 `--features cranelift-cross` 支持 `x86_64`、`aarch64`、`riscv64`），直接复用上游 `ISLE` 指令选择与 `regalloc2` 寄存器分配。
2. **`Rust-0`（`crates/gift-codegen/src/rust0/`，`giftc eject` / `--target rust0`）**：主力发布性能与宿主互操作后端。发射严格安全、可审计的 Rust 2024 源码（Zone A `core_domain` 采用 `#![no_std]`，Zone A/B/C-Safe 全域强制 `#![forbid(unsafe_code)]`），交由 `rustc -C opt-level=3`（LLVM）获得峰值原生优化、目标可移植性以及与精选 Zone C 生态 crate 的无缝集成。
3. **`Wasm32`（`crates/gift-codegen/src/wasm_emit.rs`）**：主力确定性沙箱与浏览器 Playground 后端（在 `wasm-industrial` 特性下使用 `wasm-encoder` / `wasmparser`，保留最小直接回退），提供硬件无关的 Wasm32 SFI 隔离与 Component Model（`WIT`）互操作。
4. **`UpqVm`（`crates/gift-runtime/src/vm.rs`）**：规范语义参考解释器与确定性仿真测试（DST）预言机（`--verify-diff`、`GFTREC01` 回放）。每个 Tier-1 与 Tier-2 后端在受支持切片上 `MUST` 与 `UpqVm` 的可观测返回值、陷阱与效应顺序保持一致。

### 2.2 Tier-2：零外部依赖审计、差分与常量时间参考发射器

手写原生发射器（`crates/gift-codegen/src/x86_64.rs`、`aarch64.rs`、`riscv64.rs`）在严格的职责收敛边界内永久保留：

1. **差分预言机与 6 路 DDC 基线**：提供独立、零外部依赖的降级路径，与 `UpqVm`、`Cranelift` 和 `Rust-0` 交叉核验（`qemu-aarch64` / `qemu-riscv64` / 宿主 `x86_64` 一致性），在不依赖单一外部代码生成库的前提下检出编译器误编译。
2. **常量时间（`.text.gift_ct`）参考发射**：针对由 Wall 2 `gift-mk-crypto-ct`（`G-CT-1..4`）审计的 `Secret<T>` 内核，Tier-2 发射器产出确定性、非推测的机器指令序列，绝不引入依赖机密的分支、依赖机密的内存索引加载或被死存储消除删去的尾声清零。
3. **硬性反 NIH 作用域上限**：Tier-2 发射器 `MUST NOT` 演变为通用优化编译器。具体而言，Tier-2 发射器 `MUST NOT` 实现：
   - 与 `ISLE` 或 LLVM SelectionDAG/GlobalISel 竞争的自研 SSA 到机器指令选择 DSL。
   - 自研自动向量化器、多面体循环嵌套调度器或微架构级指令调度器。
   - 超出固定 `GFABI1` 调用约定与审计/差分执行所需最小符号表之外的目标 ABI 扩张（如 C 可变参数 FFI、C++ 异常展开、DWARF 调试信息生成）。
   - 任何不透明的 `_ =>` 操作码兜底分支：`gift-ir` 中的每个 `OpCode` 变体 `MUST` 被显式匹配——要么干净降级，要么返回结构化的不支持操作码错误并失效封闭拒绝。

## 3. 否决方案

### 3.1 否决方案 A：一刀切删除全部手写原生汇编器

- **提议**：彻底删除 `x86_64.rs`、`aarch64.rs` 与 `riscv64.rs`，仅保留 `Cranelift`、`Rust-0`、`Wasm32` 与 `UpqVm`。
- **否决理由**：
  1. 破坏零外部依赖原生编译路径（`--no-default-features`），使全部原生发射彻底绑定外部 crate 依赖图（`cranelift-*` 或 `rustc`/LLVM）。
  2. 瓦解 6 路多样化双重编译（`DdcPath::Rv64Native`、`DdcPath::A64Native`），丧失独立于 Cranelift 与 LLVM 的原生差分测试基线。
  3. 丧失直接、非优化的 `.text.gift_ct` 常量时间发射通道，无法在优化器外隔离 `Secret<T>` 内核的时序泄漏风险。

### 3.2 否决方案 B：试图用手写原生汇编器取代 Cranelift 与 LLVM

- **提议**：将手写 `x86_64`/`aarch64`/`riscv64` 发射器持续扩张为 Gift 的主力优化生产后端，以完全摆脱 `cranelift-*` 与 `rustc`/LLVM 依赖。
- **否决理由**：
  1. 违背 Gift 的反重复造轮子（Anti-NIH）宪法（`ADR-076`、`ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md`）：在多架构上追平 LLVM `-O3` 代码质量、SIMD 降级与平台 ABI 覆盖需要数百人年的编译器后端持续投入。
  2. 分散工程资源，削弱对 Gift 真正差异化核心（选择性控制三区隔离、MVS-2A 内存安全、SMT/Wall-2 携证验证与确定性仿真）的投入。
  3. 在 `Cranelift` 与 `rustc`/LLVM 已受全行业持续模糊测试与验证的生产场景中，显著放大隐蔽误编译缺陷的引入风险。

## 4. 演进与治理规则

1. **新语言特性落地顺序**：任何新的 `UpqModule` 操作码或类型布局特性 `MUST` 优先在 `UpqVm` 落地，随后接入 Tier-1 后端（`Cranelift`、`Rust-0`、`Wasm32`）。Tier-2 发射器 `MUST` 同步更新其穷尽 `OpCode` 匹配，要么干净实现降级（若属于 Zone A / 常量时间 / DDC 一致性所需），要么返回显式失效封闭的 `UnsupportedOp` 诊断。
2. **强制穷尽 MECE 门控**：`scripts/check_semantic_mece.py` 在全部 Tier-1 与 Tier-2 后端上强制检查 101/101 显式 `OpCode` 匹配且零不透明 `_ =>` 兜底分支。
3. **Wall 2 TCB 独立性**：Tier-1 与 Tier-2 后端均严格位于不可信的 Wall 1（`crates/gift-codegen`）内；两层均 `MUST NOT` 向 Wall 2（`crates/gift-tcb-core`、`tcb/*`、`bin/gift-verifier`）引入任何依赖边。
4. **证明层级诚实原则**：Tier-1 与 Tier-2 一致性测试（`UpqVm` `--verify-diff`、`qemu-aarch64`、`qemu-riscv64`）确立的是已测输入上的 `L2` 差分证据；经认证的机器码精化（`L3`）仍在 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md) 中明确保持开放状态（`GAP-V3-01`、`GAP-V3-03`）。

## 5. 架构后果

- **正向收益**：工程投入聚焦于四条清晰的 Tier-1 生产主力通道（`Cranelift`、`Rust-0`、`Wasm32`、`UpqVm`），同时保留精简、零外部依赖的 Tier-2 发射器支撑审计、6 路 DDC 与常量时间发射。
- **权衡取舍**：Tier-2 发射器有意产出未优化的原生代码，并对不支持的高层宿主特性执行显式拒绝；需要高性能原生二进制或完整宿主 FFI 的用户应使用 Tier-1 `Cranelift` 或 `Rust-0`（`giftc eject`）。
- **治理清晰度**：彻底消除 `RFC-001` 后端整合目标与 `ANTI_NIH_INDUSTRIAL_BACKEND_ARCHITECTURE.md` 双通道保证设计之间的边界歧义。
