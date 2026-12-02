> **语言**: [English](../../../../governance/WORLD_STANDARD_ENGINEERING_RULES.md) | **简体中文**

# Gift 工程规则与验证标准（统一 SSOT）

本文档是 Gift 单体仓库的唯一仓库级宪法，整合了强制格式化、代码注释、可读减法压缩、形式化验证诚实原则、轮子优先（反重复造轮子（Anti-NIH））依赖治理、MECE 边界纪律（`RFC-004` / `RFC-005`）以及 CI 门控标准。

## 1. 格式化与可读减法压缩（零排版挤压）

- **严禁伪行压缩**：绝不得为人为压低 SLOC 而将多行结构体、`if/else` 代码块、`match` 分支或 Lean `cases ... with | ... | ...` 分支折叠成超长单行。
- **Rust 规范格式化**：全部工作区 crate 中的每个 `.rs` 文件必须通过 `cargo fmt --all -- --check`（最大行宽 100）。所有 Wall 2 独立可信计算基（TCB）SLOC 预算（`scripts/check_tcb_sloc.py`）均严格在 `cargo fmt` *之后*度量。
- **Lean 4 可读证明压缩**：遵循可读证明压缩纪律（`lsernau/grh-lean` 可读标准，绝不使用单行压缩导出）：
  - **命题不可变性**：压缩期间公开定理、引理、定义与结构体签名不可改变。
  - **仅限真实结构化约**：执行 剖析（Profile）-> 展平（Flatten）-> 化简（`simp`/`omega`/`decide` 融合）-> 折叠共享辅助项 -> 剪除死私有引理 -> 收窄导入。
  - **可读排版**：保持行宽 `<= 100` 字符、采用地道多行缩进，当出现多分支或长项时每个 `| branch =>` 独占缩进新行。
  - **内核卫生**：零 `sorry`、`admit`、自定义 `axiom`、`unsafe`、`partial` 或 `native_decide`；绝不调高 `maxHeartbeats`；始终通过 `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check` 验证。

## 2. 规范代码注释、文档与专业化标准（`RFC-005`）

- **解释“为什么”而非“做什么”（Google 工程实践）**：注释用于阐明不变量、非显而易见的设计理由、边界条件、安全/性能权衡与规范引用——绝不复述代码字面行为。若代码不够清晰，应优先重构命名与结构。
- **永恒技术陈述与零宣传/流水账行话**：活跃正文、注释与规范必须读来像永恒技术规范，而非按时间排列的开发日志。禁止在现行 27-crate 工作区中使用内部批次/冲刺计数、遗留代号、独立 `---` 水平分隔线及夸大宣传用语（参见 [`PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md`](../../../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md)）。每条 `TODO` 必须写明具体意图与完成判据。
- **Rust 文档规范（RFC 1574 与 Rust API 指南）**：
  - 为 crate/模块提供 `//!` 概览，为公开项提供自包含 `///` 文档。
  - 模块/类型摘要以名词短语开头，方法摘要以第三人称单数动词开头（`Returns ...`、`Verifies ...`），避免 `This method ...` 等赘语。
  - 在适用处补充 `# Errors`、`# Panics`、`# Examples` 与 `// SAFETY:` 证明。
  - 通过 `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` 强制零警告、零失效文档内链。
- **Lean 4 文档规范（Lean 4 / Mathlib 风格）**：
  - 使用 `/-! ... -/` 撰写模块概览，使用 `/-- ... -/` 撰写声明文档（多行文档字符串中 `/--` 与 `-/` 各自独占一行，行宽折行至 `<= 100` 字符）。
  - 用平实散文陈述谓词、类型与定理的数学或工程含义，而非机械复述 Lean 语法；保持公开声明兼容 `linter.missingDocs`。

## 3. 轮子优先依赖纪律与双墙信任边界

- **Wall 1（`giftc`、`gift-runtime`、工具链）**：在可选 Cargo 特性门控之后复用成熟工业级 crate（`cranelift`、`egg`、`wasm-encoder`/`wasmparser`、`blake3`、`object`、`lsp-types`、`clap` 等）。自研发射器严格限定在最小零依赖自举与诊断目标范围内。
- **Wall 2（`gift-verifier`、`gift-tcb-core`、`gift-verdict-mux`、12 个微内核）**：严格气隙隔离、`0` 外部依赖、`#![no_std]` 库、`#![forbid(unsafe_code)]`，并严格控制在 `rustfmt` 后的 SLOC 预算内。

## 4. MECE 边界治理与证据层级诚实原则（`RFC-004` / `RFC-005`）

每份规范、注册表与领域划分必须满足两条正交 MECE 轴：**外延边界 MECE**（兄弟规范与 crate 间每个概念仅有单一权威归属方）与**内涵边界 MECE**（位模式、枚举判别值、线协议字段与失效封闭拒绝状态互斥且穷尽）。

所有形式化保证宣称必须采用四个互斥证据层级（`T0`–`T3`），绝不得将常量一致性与机械源码提取混为一谈：

- **T0（常量与模式一致性）**：自动逐字节交叉核验 Rust TCB crate 与 Lean/JSON 之间的线协议常量、操作码、位掩码与域分离标签（`proofs/lean4/Gift/Refinement/TcbRustEquivalence.lean` + `scripts/verify_l25_tcb_equivalence.py`）。
- **T1（抽象机械化模型）**：独立的 Lean 4 设计一致性证明（`0 sorry`、`0` 自定义公理）；不证明 Rust 实现正确性。
- **T2（独立证书校验）**：每次编译导出 `GFC3-v1` 证明证书，由气隙隔离的 Wall 2 验证器内核独立核验。
- **T3（经认证的实现精化）**：完整的机械化 Rust-to-Lean 提取（如 Charon/Aeneas）或机器校验翻译验证。在 CI 实现端到端机械验证之前绝不得宣称。

## 5. 强制机器门控

所有变更在提交或发布打包前必须通过统一门控套件：

1. `cargo fmt --all -- --check`
2. `cargo clippy --workspace --all-targets -- -D warnings`
3. `cargo test --workspace`
4. `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps`
5. `LEAN_ABORT_ON_PANIC=1 lake build && lake exe axiom-check`（在 `proofs/lean4` 目录）
6. `python3 scripts/verify_l25_tcb_equivalence.py`
7. `python3 scripts/extract_constitution_and_standards.py --check`
8. `python3 scripts/verify_v02_world_standard.py`（强制校验遗留卫生、工作区 crate DAG、`rustfmt` 后 TCB SLOC、Clean Spec、资产计数、格式化、Lean `<= 100` 字符可读性与 `rustdoc`）
9. `python3 scripts/verify_bootstrap.py` & `python3 scripts/verify_cross_target_live.py` & `python3 scripts/test_gift_release.py`
