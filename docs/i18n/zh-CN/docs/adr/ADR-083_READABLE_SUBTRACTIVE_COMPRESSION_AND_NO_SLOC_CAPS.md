> **语言**: [English](../../../../../docs/adr/ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md) | **简体中文**

---
id: ADR-083
title: "可读减法压缩与永久废止武断文件/SLOC 硬上限裁决"
status: accepted
date: 2026-12-03
generation: "Gen 6"
spec_domain: "Engineering-Standards/Code-Quality/Wall2-TCB"
supersedes: []
superseded_by: []
depends_on:
  - ADR-065
  - ADR-075
  - ADR-077
  - ADR-078
---

# ADR-083：可读减法压缩与永久废止武断文件/SLOC 硬上限裁决

> **非规范性中文参考译本**：本文件对应规范性英文原件 [`ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md`](../../../../../docs/adr/ADR-083_READABLE_SUBTRACTIVE_COMPRESSION_AND_NO_SLOC_CAPS.md)。如存在表述差异，以规范性英文原件为准。

- **状态**：`Accepted`（已批准）
- **日期**：2026-12-03
- **裁决范围**：[`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py)、[`scripts/check_professionalism_and_hygiene.py`](../../../../../scripts/check_professionalism_and_hygiene.py)、[`docs/architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md`](../architecture/BOOTSTRAP_AND_TRUST_BOUNDARY_STRATEGY.md)
- **前序谱系**：承接 [`ADR-065`](ADR-065_V27_ALL45_CONVERGENCE_AND_ZONE_C_BOUNDARY.md)（三区制隔离）、[`ADR-075`](ADR-075_THREE_ZONE_RUST0_AND_SEMANTIC_OUTLINING.md)（三区 Rust-0 单一发射主干）、[`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)（五平面 SSOT 文档架构）与 [`ADR-078`](ADR-078_PERMANENT_RUST_COMPILER_AND_NON_SELF_HOSTING.md)（永久 Rust 编译器与 Wall-2 信任边界）。

## 1. 背景与问题

仓库早期阶段遗留的工程规范曾强制推行武断的单文件行数上限（例如 350 行或 500 行单文件硬切分规则）与阻断式 SLOC 天花板。根据古德哈特定律（Goodhart's Law），将原始代码行数设为硬性合规模板不仅无助于提升可审计性，反而会系统性劣化软件质量：

1. **无意义碎片化**：强行将高内聚的状态机、语法解析器或形式化证明模块按武断行数切分，会把紧密耦合的不变量打散到多个文件中，破坏局部推理能力，并无端扩大内部 `pub(crate)` 可见性表面。
2. **引入人造抽象层**：为了机械凑齐行数阈值，代码往往被迫引入透传包装类型、样板重导出胶水与生硬的拆分辅助文件，在未降低任何真实算法复杂度的前提下显著抬高认知负荷。
3. **压扁可读性的反模式**：惩罚性 SLOC 上限会诱导开发者将多行 `match` 分支、结构体字面量或 Lean 4 `cases` 分支强行压缩为超长单行代码，为了“刷低行数”而摧毁人工审计体验与变更差异（diff）清晰度。

## 2. 架构裁决

### 2.1 永久废止武断文件与 SLOC 硬上限

永久废止 Wall-1 编译器 crate、运行时/LSP crate、Lean 4 证明模块以及文档中一切遗留的武断单文件行数硬上限（包括历史上的 350 行与 500 行硬切分规则）以及阻断式 SLOC 天花板。

- 代码库门禁**严禁**以武断的单文件行数作为合入阻断条件。
- [`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py) 统计的生产代码 SLOC 与测试代码 SLOC 永久定位为**非阻断性参考审计指标**，且仅在规范化格式化（`cargo fmt --all -- --check`）*之后*进行度量。

### 2.2 可读减法压缩准则

Gift 正式确立**可读减法压缩（Readable Subtractive Compression）**作为永久性的代码与证明精简准则：

1. **仅按真实内聚职责拆分**：仅当模块确实演变为承载多重独立职责的巨无霸模块、且存在清晰领域边界时，才执行模块拆分；严禁为凑行数或为并行编辑而人为切分高内聚文件。
2. **真正的减法精简**：降低代码体积与认知负荷**必须**严格来源于消除重复逻辑、表驱动分发、提取共享辅助函数、清理死代码/无用引理以及代数或策略（tactic）化简；严禁通过压扁可读性、将控制流堆砌至单行巨长代码或删减清晰结构来“刷行数”。
3. **规范化排版与列宽纪律**：
   - 全部 Rust 源文件必须通过 `cargo fmt --all -- --check`（规范化 100 字符列宽）。
   - 全部 Lean 4 证明模块必须保持惯用的多行缩进与单行严格 `<= 100` 字符可读性；凡出现多分支或非平凡项时，每个 `| branch =>` 均须独占缩进行，并原样保留所有公开定理、引理与定义签名。

### 2.3 永久保留的 Wall-2 独立可信计算基（TCB）安全硬不变量

废止武断行数上限**绝不**意味着放松信任边界安全约束。针对全部 15 个 Wall-2 独立可信计算基（TCB）crate（`crates/gift-tcb-core`、`tcb/gift-verdict-mux`、`tcb/gift-mk-*` 下的 12 个微内核 crate 以及 `bin/gift-verifier`）的安全硬不变量保持**永久强制与阻断生效**：

| 维度 | 策略类别 | 规范性要求 |
| :--- | :--- | :--- |
| 单文件 350/500 行硬切分规则 | **已永久废止** | 彻底移除；仅在出现真实内聚职责边界时拆分模块。 |
| 生产代码 / 测试代码 SLOC 统计 | **仅作参考审计** | 仅在 `rustfmt` 之后输出审计遥测，永不阻断 CI。 |
| Wall-2 库 crate 的 `#![no_std]` | **安全硬不变量** | 全部 14 个 Wall-2 库 crate 强制启用（`gift-verifier` 为 CLI 二进制）。 |
| `#![forbid(unsafe_code)]` | **安全硬不变量** | 全部 Wall-2 crate 根文件（`src/lib.rs` / `src/main.rs`）强制声明。 |
| 零外部第三方依赖 | **安全硬不变量** | Wall-2 的 `[dependencies]` 严禁引入任何第三方 crate（仅允许本地工作区 `gift-*` crate）。 |
| 测试与生产代码物理分离 | **安全硬不变量** | `src/` 目录内零内联 `#[cfg(test)]` 模块；测试代码严格存放于 `tests/` 下。 |
| Wall-2 生产路径零 panic | **安全硬不变量** | Wall-2 生产验证路径严禁出现 `unwrap()`、`expect()` 或 `panic!()`，仅允许故障关闭的结构化裁决返回。 |
| 独立微内核拓扑 | **安全硬不变量** | `tcb/gift-mk-*` 下严格保持 12 个独立微内核 crate。 |

## 3. 自动化门禁与校验机制

本裁决通过仓库现有质量门禁实现机械化执行，同时不引入任何武断行数阻断项：

1. **Wall-2 安全与参考 SLOC 门禁**：[`scripts/check_tcb_sloc.py`](../../../../../scripts/check_tcb_sloc.py) 以阻断模式强制校验 `#![no_std]`、`#![forbid(unsafe_code)]`、零外部依赖及 12 个微内核数量，同时仅将 `rustfmt` 之后的 SLOC 作为参考遥测输出。
2. **测试分离与文档规范门禁**：[`scripts/check_professionalism_and_hygiene.py`](../../../../../scripts/check_professionalism_and_hygiene.py) 强制校验 `src/` 与 `tests/` 物理分离（`TEST-SEP`）、rustdoc API 规范（`RUSTDOC-API`）与中性技术文风（`PROF-JARGON`）。
3. **格式化与形式化证明内核门禁**：`cargo fmt --all -- --check` 强制校验规范化 Rust 排版；Lean 4 CI 强制校验 `<= 100` 字符可读证明，并保持零 `sorry`、零 `admit`、零自定义 `axiom` 与零 `native_decide`。

## 4. 影响与权衡

- **保护局部推理能力**：高内聚的编译器遍、线格式解码器与形式化证明可保持在同一自包含模块中，不再因武断文件行数阈值而被强行肢解。
- **保障审计级变更差异**：彻底消除“刷行数”激励，确保重构提交真正削减重复代码、分支深度与状态耦合，而非靠压缩空白字符制造虚假精简。
- **防范巨无霸模块失控的护栏**：在取消机械行数天花板后，代码评审须依据职责内聚度、依赖扇出与圈/认知复杂度评估模块边界；一旦模块出现清晰的独立领域职责，应及时按职责拆分。
