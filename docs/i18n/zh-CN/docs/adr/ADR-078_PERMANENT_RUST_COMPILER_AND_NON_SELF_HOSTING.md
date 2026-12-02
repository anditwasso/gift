> **语言**: [English](../../../../../docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md) | **简体中文**

---
id: ADR-078
title: "永久 Rust 编译器（`giftc`）与显式非目标的 Stage-1/2/3 自举裁决"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Compiler-Architecture/Trust-Boundary/Verification-Strategy"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-072
  - ADR-075
---

# ADR-078：永久 Rust 编译器（`giftc`）与显式非目标的 Stage-1/2/3 自举裁决

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md`](../../../../../docs/adr/ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)。如存在表述差异，以规范性英文原件为准。

- **状态**：`Accepted`（已批准）
- **日期**：2026-12-03
- **裁决范围**：[`OPEN_GAPS.md`](../../OPEN_GAPS.md)、[`PROJECT_STATUS.md`](../../PROJECT_STATUS.md)、[`ROADMAP.md`](../../ROADMAP.md)、[`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md)、[`scripts/verify_bootstrap.py`](../../../../../scripts/verify_bootstrap.py)、[`compiler/README.md`](../../../../../compiler/README.md)
- **前序谱系**：承接 [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（三区制隔离）、[`ADR-072`](ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)（单一主干架构）与 [`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)（三区可弹出 Rust-0 单一发射主干），并正式替代此前在 `GAP-V3-02` 中追踪的 Stage-1/2/3 自举目标。

## 1. 背景与问题

早期里程碑计划曾将使用 `.gift` 编写 Stage-1 -> Stage-2 -> Stage-3 自举编译器（`SHA256(S2) == SHA256(S3)`）列为 `GAP-V3-02` 的闭合标准。第一性原理下的安全性、形式化验证与工程经济学分析表明，追求自举的 Wall-1 编译器与 Gift 的核心宪法架构背道而驰：

1. **自举无法解决“信任之信任（Trusting Trust）”问题**：用语言自身重写编译器时，任何误编译缺陷或供应链后门都会在 Stage 2 与 Stage 3 中以完全一致的方式复现。
2. **重复维护编译器带来高昂无效税**：在 Rust 2024 `giftc` 工作区之外再维护第二套完整生产编译器（词法、语法、类型检查、SMT 桥接、12 遍优化、多目标代码生成、LSP、DAP），会复制数万行不可信 Wall-1 代码，却无法在 Wall-2 之上带来任何额外的健全性收益。
3. **信任边界错位**：在 Gift 的双墙宪法下，Wall 1（`giftc`）永久不可信；全部健全性保证均来自气隙隔离的零依赖 Wall-2 独立可信计算基（TCB）（`gift-tcb-core`、12 个微内核、`gift-verifier`）与机械化形式化证明。

## 2. 架构裁决

**正式确立 Rust `giftc` 为 Gift 的永久唯一生产编译器；将 `.gift` 实现 Stage-1/2/3 自举正式声明为永久非目标（Non-Goal）。**

本裁决建立在四根第一性原理支柱之上：

### 2.1 独立极小 Wall-2 TCB + 形式化证明：从架构上切断循环信任

Gift 通过结构性隔离而非编译器自编译切断 Ken Thompson 的 *Trusting Trust* 循环信任闭环：

- **气隙隔离的 Wall-2 验证（`gift-tcb-core` / `gift-verifier`）**：每一项安全与正确性声明均由零外部依赖、`#![no_std]`、`#![forbid(unsafe_code)]` 的 Wall-2 独立可信计算基（TCB）基于 `GFC3-v1` 证明证书与四门领域微内核独立核验。即便 Wall-1 `giftc` 二进制被攻陷，也无法伪造通过验证的裁决。
- **机械化证明阶梯（`T0` -> `L1` -> `L2` -> `L2.5` -> `L3`）**：形式化保证高度聚焦于极小 Wall-2 TCB（`T0` 线协议/常量一致性、`L1`/`L2` Lean 4 元理论与线协议精化、`L2.5` `gift-tcb-core` 的 Charon/Aeneas 提取以及 `L3` 具体后端精化），使可信面比任何完整编译器小几个数量级。

### 2.2 多后端差分编译与跨目标执行一致性

独立多后端差分校验在误编译检测能力上严格强于同构自举不动点：

- **四目标实时一致性与 6 路差分验证**：Gift 持续跨独立执行与代码生成路径交叉验证产物——原生 `elf64`/`pe64`、`wasm`（Wasm32）、`rust0`（经 `rustc --edition 2024 -C opt-level=3 -D warnings` 编译）、`UpqVm`，外加 `Cranelift`、`aarch64`（`qemu-aarch64`）与 `riscv64`（`qemu-riscv64`）——并配合 `--verify-diff` 优化前后等价性检查。
- **正交缺陷暴露**：自举编译器中的共享语义缺陷会静默达成 `SHA256(S2) == SHA256(S3)`，而多个独立后端（`UpqVm` vs. 直接原生 vs. Cranelift vs. `rustc` Rust-0 vs. Node Wasm）能立即暴露语义分歧。

### 2.3 零无效维护税（反重复造轮子工业先例）

与 **Gleam**、**Typst**、**Roc** 等现代语言的成功工业实践一致，将 `giftc` 永久保留在 Rust 2024 严格遵循 Gift 的反重复造轮子（Anti-NIH）宪法：

- **直接复用成熟系统基础设施**：Rust `giftc` 直接复用经过实战检验的工业级 crate（`cranelift-*`、`wasm-*`、`lsp-types`、`z3`/`cvc5` SMT-LIB2 桥接、`blake3`），无需在 `.gift` 中重复造轮子重写后端、链接器与协议栈。
- **聚焦高杠杆工程算力**：将工程算力集中投入核心护城河——Wall-2 TCB 数学健全性、`L2.5`/`L3` 形式化证明、十大行业标准库（`D01`–`D10`）以及 LSP/DAP/Playground 开发者体验。

### 2.4 `compiler/*.gift` 的正式重定位

`compiler/**/*.gift` 下的 10 个纯意图模块（含 `compiler/bootstrap_driver.gift`）永久保留，并正式重定义为 Gift 的：

> **语言表达力、Stage-0 确定性与四目标执行一致性基准套件（Language Expressiveness, Stage-0 Determinism & 4-Target Execution Parity Reference Suite）**

其由 `scripts/verify_bootstrap.py` 机械强制执行的具体职责为：

1. **表达力自测（Dogfooding）**：验证 Gift 冻结的 21 词纯意图表层语法能清晰表达真实编译器领域数据结构、状态机与三区边界（`10/10` 模块通过 `giftc check`）。
2. **Stage-0 构建确定性**：验证 `giftc` 在 `elf64`/`pe64`、`wasm`、`gfc3` 与 `rust0` 上的 Pass 1 == Pass 2 位精确 SHA-256 可复现性。
3. **四目标实时执行一致性与 Wall-2 验收**：验证原生、`rust0`、`wasm` 与 `UpqVm` 返回完全一致的非零运行时裁决，并配合独立的 `gift-verifier` `GFC3-v1` 验收。

## 3. 后果与缺口处置

1. **`GAP-V3-02` 自举范围正式收口（由 `ADR-078` 替代）**：`GAP-V3-02` 中的 Stage-1/2/3 自举与自编译 Wheeler DDC 条款正式收口为 **Resolved / Superseded by ADR-078（非目标）**；仅保留真实剩余的 Wall-1 后端整合清理项（退役重复遗留汇编路径）作为工程卫生追踪。
2. **文档与脚本同步对齐**：`OPEN_GAPS.md`、`PROJECT_STATUS.md`、`ROADMAP.md`、`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`、`scripts/verify_bootstrap.py` 及其 `zh-CN` 镜像必须（MUST）将 Rust `giftc` 明确为永久正式编译器，并将 `compiler/*.gift` 明确为基准套件。
3. **可逆性约束**：若未来欲重新开启自举目标，须提交替代性 RFC，证明其能带来无法通过 Wall-2 TCB 形式化证明与多后端差分验证以更低成本获得的净安全性或健全性收益。
