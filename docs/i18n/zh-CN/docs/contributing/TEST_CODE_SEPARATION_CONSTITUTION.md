> **语言**: [English](../../../../contributing/TEST_CODE_SEPARATION_CONSTITUTION.md) | **简体中文**

# Gift 测试代码与生产代码物理隔离宪法

- **状态**：规范性文档（RFC-2119）
- **适用范围**：全部 Rust 工作区 crate（`crates/`、`tcb/`、`bin/`）、根目录集成与对抗测试套件（`tests/`）以及 Lean 4 形式化证明库（`proofs/lean4/`）
- **基线审计快照**：Git 提交 `da24c036`（27 个 Rust 工作区 crate、139 个 `src/*.rs` 文件、22 个外部 `tests/*.rs` 文件、96 个 `.lean` 文件）
- **关键词**：本文档中的关键词 **MUST**（必须）、**MUST NOT**（严禁）、**REQUIRED**（必需）、**SHALL**（须）、**SHALL NOT**（不得）、**SHOULD**（应当）、**SHOULD NOT**（不应）、**RECOMMENDED**（推荐）、**MAY**（可以）与 **OPTIONAL**（可选），当且仅当以全大写英文形式出现时，按 BCP 14（RFC 2119 与 RFC 8174）的规定解释。

## 1. 目的与规范性依据

生产源码树（`src/`）与验证套件（`tests/`、`benches/`、`fuzz/` 及 Lean 4 测试库）服务于截然不同的信任、编译与审计生命周期。将内联测试块混入生产 Rust 文件会导致 `da24c036` 基线审计中记录的四类系统性工程缺陷：

1. **SLOC 失真与脆弱剥离器**：标准第三方度量工具（`tokei`、`cloc`、`scc`、`git diff --stat`）无法将内联 `#[cfg(test)]` 代码块与生产代码分离。在 `da24c036` 快照中，`src/` 包含 113,312 原始 SLOC，其中 30,948 SLOC（27.3%）为内联测试，真实生产代码仅 82,364 SLOC。在 15 个 Wall 2 可信计算基（TCB）crate 中，内联测试使表观 `src/` SLOC 膨胀了 1.38 倍（+37.6%，从 5,703 真实生产 SLOC 膨胀至 7,849 表观 SLOC）。基于行扫描的花括号剥离权宜方案（`scripts/check_tcb_sloc.py::strip_cfg_test_blocks`）在遇到字符串字面量、原始字符串与多行属性时会失效，导致 17 个文件误算 `>= 5` SLOC（最高在 `crates/gift-lsp/src/stdio_servers.rs` 偏多 +226 SLOC，在 `crates/gift-syntax/src/lexer.rs` 偏多 +115 SLOC）。
2. **增量重编译扇出**：Cargo 将 `src/*.rs` 记录为非测试 `rlib` 目标的 dep-info 输入。即便仅修改内联 `#[cfg(test)] mod tests { ... }` 块中的一行代码，也会使 `rlib` 指纹失效并触发所有下游 crate 的级联重编译（`gift-tcb-core`：14 个传递依赖方；`gift-ir`：11 个传递依赖方；`gift-syntax`：3 个传递依赖方）。将测试迁至 `tests/` 或外部 `#[cfg(test)] mod tests;` 文件，可将测试编辑彻底排除出非测试 `rlib` dep-info。
3. **Wall 2 TCB 哈希污染**：安全审计、SLSA 溯源以及 `T2.5`/`T3` 形式化提取要求 `tcb/*/src/lib.rs` 与 `crates/gift-tcb-core/src/*.rs` 具备稳定的 SHA-256 摘要。内联测试迫使每次新增回归或对抗测试向量时，生产 TCB 哈希都发生抖动。
4. **源码视图与评审污染**：在 `da24c036` 中有 10 个生产文件的内联测试占比超过 40%（最高为 `crates/gift-codegen/src/elf64.rs` 的 80.1%：130 行生产代码对 524 行测试代码），严重污染 `cargo doc` `[src]` 页面、`git blame` 与 Pull Request 差异视图。

## 2. 第一条：零膨胀 `src/` 政策与分层 `tests/` 矩阵

生产 `src/` 目录 **MUST** 严格专用于交付运行时、编译器或验证器逻辑（与[验证与证明矩阵](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)中的保证层级对齐）。以下七类测试资产 **MUST NOT** 出现在任何 crate 的 `src/` 目录内：

- 类别 `T1` — **公共 API 与跨模块集成测试**：仅调用 `pub` API，零引用私有函数、字段或辅助项（覆盖 `da24c036` 中 132 个含内联测试文件中的 107 个）。规范位置：`<crate>/tests/main.rs` 聚合 `<crate>/tests/<module>.rs` 子模块（`cargo test -p <crate> --test main`）。
- 类别 `T2` — **红队与对抗安全向量**：畸形线格式载荷、伪造证书、权限/隔离绕过，以及 64 向量安全清单。规范位置：工作区 Cargo 测试目标 `<crate>/tests/redteam/` 或专用工作区测试 crate（Edition 2024；**MUST** 移除裸 `rustc --edition 2021` 调用；`cargo test --workspace --test '*redteam*'`）。
- 类别 `T3` — **差分与属性测试**：跨后端语义等价性（Cranelift 对原生对 Rust-0 对 VM）以及随机化 `proptest`/`quickcheck` 套件。规范位置：`tests/differential/` 或 `crates/gift-codegen/tests/differential/`（独立 CI 作业；慢速套件以 `RUN_SLOW_TESTS=1` 门控）。
- 类别 `T4` — **端到端与 CLI 子进程测试**：启动 `std::process::Command`、读写临时目录，并演练完整 `parse -> typeck -> codegen -> exec` 管线。规范位置：`bin/<cli>/tests/cli_e2e.rs` 或 `crates/<crate>/tests/e2e.rs`（`cargo test --test '*e2e*'`）。
- 类别 `T5` — **模糊测试目标与种子语料库**：`cargo-fuzz`、`libFuzzer` 或 `bolero` 驱动及二进制种子语料。规范位置：隔离 Cargo 工作区中的顶层 `fuzz/fuzz_targets/` 与 `fuzz/corpus/`，以保持根 `Cargo.lock` 洁净（定时 Fuzz CI / OSS-Fuzz）。
- 类别 `T6` — **黄金/快照夹具**：预期字节码、IR 文本快照、诊断记录与负向 `.gft` 语料文件。规范位置：`<crate>/tests/fixtures/` 或顶层 `tests/golden/`，将数据文件与 `.rs` 驱动分离；禁止在 `src/*.rs` 中嵌入数百行字符串夹具（`UPDATE_EXPECT=1` / 快照审查工作流）。
- 类别 `T7` — **微基准与性能回归**：`Instant::now()` 计时断言与吞吐/延迟回归驱动。规范位置：`<crate>/benches/<name>.rs`，配置 `[[bench]] harness = false`（`cargo bench`，排除出 `cargo test`）。

### 2.1 Cargo 链接器聚合规则

每个 crate 的 `tests/` 目录 **SHOULD** 采用单二进制多模块聚合模式（由 `tests/main.rs` 声明 `mod wire; mod egraph; ...`），而非数十个顶层 `tests/*.rs` 独立二进制。此举可消除每个测试文件重复调用链接器的开销，并允许在 `tests/common/mod.rs` 中共享测试辅助函数而不触发 dead-code 警告。

### 2.2 内部 Crate Doctest 裁剪

未作为独立公共库发布的内部编译器 crate，除非显式维护可运行的 API doctest，否则 **SHOULD** 在 `Cargo.toml` 中设置 `[lib] doctest = false`，以避免 `cargo test` 期间产生冗余的 `rustdoc` 编译单元。

## 3. 第二条：私有白盒单元测试例外红线（双轨制）

### 3.1 Wall 2 TCB Crate（15 个 Crate）——绝对零容忍

Wall 2 包含 `crates/gift-tcb-core`、全部 12 个 `tcb/gift-mk-*` 微内核、`tcb/gift-verdict-mux` 与 `bin/gift-verifier`。

- Wall 2 crate 的 `src/` 目录 **MUST** 包含 **0 行** `#[cfg(test)]` 代码、**0** 个 `#[test]` 函数以及 **0** 个 `tests.rs` / `*_tests.rs` 文件。
- 所有单元测试、边界向量与负向证书检查 **MUST** 位于 `<tcb-crate>/tests/`。
- Wall 2 生产 crate **MUST NOT** 导出占位 `verify_stub` 函数，且 **MUST** 强制启用 `#![forbid(unsafe_code)]`、`#![deny(missing_docs)]` 以及 `#![cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]`。
- 若 Wall 2 测试需要读取内部协议常量（在 `da24c036` 中仅此一例：`tcb/gift-mk-gpu-spirv/src/lib.rs` 中的 `STORAGE_CLASS_WORKGROUP`），该常量 **MUST** 提升为只读 `pub const`（或迁入共享的 `gift-tcb-core` 线格式常量表）。Crate **MUST NOT** 为迎合测试而保留内联测试或暴露可变内部状态。
- 一旦 Wall 2 `src/` 实现零测试代码，`scripts/check_tcb_sloc.py` **MUST** 移除 `strip_cfg_test_blocks()` 并直接度量 `src/`，使外部工具（`tokei`、`cloc`）与官方 TCB SLOC 预算达成 0.0% 偏差。

### 3.2 Wall 1 Crate（12 个非 TCB Crate）——零内联块，严格外部文件红线

Wall 1 包含 `crates/` 下的全部非 TCB 库 crate 以及 `bin/` 下的非 TCB 二进制（`bin/giftc`、`bin/gift-ops`）。

- Wall 1 生产 `.rs` 文件 **MUST NOT** 包含任何内联 `#[cfg(test)] mod <name> { ... }` 代码块或裸 `#[test] fn` 项（硬上限：**0 行内联测试**）。
- 当某模块确需白盒访问私有函数、内部状态机或私有结构体字段，且无法在不削弱封装的前提下通过 `pub` API 测试时，**仅允许**采用以下外部文件形式：
  1. 生产文件 `src/foo.rs`（或 `src/foo/mod.rs`）**MAY** 在末尾添加单行模块声明：
     - `#[cfg(test)] mod tests;`，解析至 `src/foo/tests.rs`（Rust 2018/2024 原生支持，无需将 `src/foo.rs` 重命名为 `mod.rs`）；或
     - `#[cfg(test)] #[path = "foo_tests.rs"] mod tests;`，解析至 `src/foo_tests.rs`。
  2. 外部白盒文件（`src/<mod>/tests.rs` 或 `src/<mod>_tests.rs`）**MUST** 仅包含直接引用父模块至少一个私有符号的最小白盒单元测试。
  3. 每个白盒测试文件 **MUST NOT** 超过 **250 SLOC**（CI 强制硬上限）。同一模块的所有黑盒、集成、黄金与 E2E 测试 **MUST** 置于 `<crate>/tests/`。
  4. 当未访问任何私有符号时，**MUST NOT** 创建白盒测试文件（`da24c036` 中 107 个零私有符号文件 **MUST** 直接迁至 `<crate>/tests/`）。

## 4. 第三条：Lean 4 定理与测试及反例的物理隔离

参照 Mathlib4 的 Lake 库拓扑，`proofs/lean4/lakefile.toml` **MUST** 将核心形式化理论与可执行向量、反例物理划分为四个独立的 Lake 库：

| Lake 目标（`lakefile.toml`） | 是否在 `defaultTargets` 中？ | 允许内容 | 禁止内容 |
| :--- | :--- | :--- | :--- |
| `lean_lib Gift` | **是** | 形式化定义、公理化规范、核心元定理，以及 `T1`/`T2`/`T2.5`/`T3` 精化证明。 | `#eval`、`#check`、`#guard_msgs`、具体字节数组黄金向量、反例构造、教程 `example` 块，或 `import GiftTest` / `import Counterexamples`。 |
| `lean_lib Audit`（仅 `Audit.AxiomCheck`） | **是** | `#print axioms` 卫生审计，验证全部 `Gift` 定理满足零 `sorryAx`、零自定义公理、零 `unsafe` 与零 `partial`。 | 具体测试向量或计算回归套件。 |
| `lean_lib GiftTest` | **否**（经由 `lake build GiftTest` 构建） | 从 `Audit/GoldenVectors.lean` 迁移的黄金字节/协议向量、`#guard_msgs` 诊断回归，以及 `by decide` 有限模型单元测试。 | **MUST NOT** 被 `Gift` 导入；**MUST NOT** 计入 `proofs/THEOREM_INDEX.md` 核心定理总数。 |
| `lean_lib Counterexamples` | **否**（经由 `lake build Counterexamples` 构建） | 显式反模型（如违反线性性、单调性或 BFT `3f+1` 界）以及红队攻击反例。 | **MUST NOT** 被 `Gift` 导入；**MUST NOT** 计入核心定理总数。 |

### 4.1 `da24c036` 必需的 Lean 4 整改措施

1. 将 `proofs/lean4/Audit/GoldenVectors.lean`（918 原始行、35 条定理、22 个 `by decide`/`by rfl` 黄金向量）迁至非默认 `lean_lib GiftTest` 下的 `proofs/lean4/GiftTest/GoldenVectors.lean`。
2. 更新 `scripts/sync_docs.py`，分别报告 `Core Theorems (Gift)` 与 `Verification Vectors (GiftTest)`，确保测试向量绝不虚增核心定理指标。
3. 将 `justfile` 证明目标拆分为 `lake build`（核心 `Gift` + `Audit.AxiomCheck`）与 `lake build GiftTest Counterexamples`（形式化测试套件）。

## 5. 第四条：自动化 CI 强制门禁与 PR/RFC 审查清单

以下全部六项测试隔离门禁以及文档与静态分析门禁 **MUST** 作为 fail-closed CI 检查运行（在 `scripts/check_professionalism_and_hygiene.py` 与工作区 CI 工作流中实现）：

1. **`G-TS-1`（Wall 2 零测试门禁）**：15 个 Wall 2 TCB crate 中任何 `src/` 目录下出现 `#[cfg(test)]`、`#[test]`、`tests.rs` 或 `*_tests.rs` 即构建失败。
2. **`G-TS-2`（Wall 1 零内联块门禁）**：生产 `src/*.rs` 文件中出现任何内联 `#[cfg(test)] mod <name> { ... }` 代码块或裸 `#[test] fn` 即构建失败。仅允许单行 `#[cfg(test)] mod tests;`（或 `#[path = "*_tests.rs"]`）外部声明。
3. **`G-TS-3`（白盒红线门禁）**：Wall 1 中任何 `src/**/tests.rs` 或 `src/**/*_tests.rs` 文件超过 250 SLOC 或缺乏私有符号访问依据即构建失败。
4. **`G-TS-4`（直接 TCB SLOC 度量）**：`scripts/check_tcb_sloc.py` 不依赖 `strip_cfg_test_blocks()` 直接度量 `src/`，与 `tokei`/`cloc` 达成 0 行偏差。
5. **`G-TS-5`（统一 Edition 2024 红队目标）**：根 `tests/redteam/` 文件迁入 Cargo Edition 2024 工作区测试目标；消除裸 `rustc --edition 2021` 命令及 `tests/redteam/` 下的历史零测试占位文件。
6. **`G-TS-6`（Lean 4 库隔离门禁）**：`proofs/lean4/Gift/` **MUST NOT** 包含 `#eval`、`#check`、`#guard_msgs`、`import GiftTest` 或 `import Counterexamples`。
7. **统一 Clippy、Rustdoc 与卫生门禁**：每次 PR **MUST** 通过 `cargo clippy --workspace --all-targets -- -D warnings`、`RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps`，以及 `docs/contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md` §2 中的 MECE 边界审查清单。

## 6. 完整 27-Crate 汇总与 132 文件迁移台账（`da24c036`）

### 6.1 Crate 级基线矩阵（全部 27 个工作区 Crate + 根红队测试）

| Crate 路径 | 信任域 | `src/` 文件数 | 生产原始行 | 生产 SLOC | 内联测试原始行 | 内联测试 SLOC | 内联占比 | 外部 `tests/` 文件数 | 外部测试原始行 | 外部测试 SLOC | 内联 `#[test]` | 外部 `#[test]` |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| `bin/gift-ops` | Wall 1 | 1 | 555 | 501 | 188 | 172 | 25.3% | 0 | 0 | 0 | 9 | 0 |
| `bin/gift-verifier` | Wall 2 TCB | 1 | 340 | 318 | 62 | 60 | 15.4% | 0 | 0 | 0 | 2 | 0 |
| `bin/giftc` | Wall 1 | 1 | 1,603 | 1,453 | 407 | 384 | 20.2% | 0 | 0 | 0 | 16 | 0 |
| `crates/gift-codegen` | Wall 1 | 26 | 24,480 | 21,848 | 11,205 | 10,462 | 31.4% | 4 | 2,946 | 2,560 | 174 | 20 |
| `crates/gift-effect` | Wall 1 | 7 | 3,658 | 3,203 | 1,733 | 1,631 | 32.1% | 1 | 875 | 695 | 35 | 12 |
| `crates/gift-ir` | Wall 1 | 24 | 18,700 | 16,679 | 6,742 | 6,298 | 26.5% | 1 | 459 | 396 | 168 | 2 |
| `crates/gift-lsp` | Wall 1 | 6 | 2,486 | 2,244 | 480 | 421 | 16.2% | 2 | 408 | 349 | 12 | 7 |
| `crates/gift-mem` | Wall 1 | 6 | 3,129 | 2,792 | 1,037 | 965 | 24.9% | 1 | 275 | 208 | 30 | 4 |
| `crates/gift-ops-core` | Wall 1 | 7 | 2,004 | 1,698 | 760 | 674 | 27.5% | 1 | 137 | 127 | 25 | 4 |
| `crates/gift-runtime` | Wall 1 | 14 | 6,767 | 5,583 | 3,368 | 2,935 | 33.2% | 1 | 86 | 74 | 76 | 4 |
| `crates/gift-syntax` | Wall 1 | 12 | 10,727 | 9,620 | 2,009 | 1,788 | 15.8% | 0 | 0 | 0 | 72 | 0 |
| `crates/gift-tcb-core` | Wall 2 TCB | 5 | 1,970 | 1,814 | 802 | 732 | 28.9% | 2 | 1,398 | 1,149 | 13 | 12 |
| `crates/gift-typeck` | Wall 1 | 8 | 5,677 | 5,159 | 1,616 | 1,520 | 22.2% | 1 | 667 | 518 | 35 | 12 |
| `crates/gift-verify` | Wall 1 | 8 | 6,484 | 5,881 | 1,655 | 1,552 | 20.3% | 1 | 1,308 | 1,086 | 53 | 11 |
| `tcb/gift-mk-crypto-ct` | Wall 2 TCB | 1 | 394 | 357 | 185 | 178 | 32.0% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-epoch-lens` | Wall 2 TCB | 1 | 278 | 242 | 70 | 65 | 20.1% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-gpu-spirv` | Wall 2 TCB | 1 | 462 | 427 | 94 | 87 | 16.9% | 0 | 0 | 0 | 3 | 0 |
| `tcb/gift-mk-mach-a64` | Wall 2 TCB | 1 | 200 | 159 | 104 | 81 | 34.2% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mach-rv64` | Wall 2 TCB | 1 | 326 | 279 | 83 | 67 | 20.3% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mach-wasm` | Wall 2 TCB | 1 | 383 | 331 | 82 | 74 | 17.6% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-mach-x86` | Wall 2 TCB | 1 | 377 | 326 | 133 | 119 | 26.1% | 0 | 0 | 0 | 6 | 0 |
| `tcb/gift-mk-memir` | Wall 2 TCB | 1 | 311 | 269 | 150 | 143 | 32.5% | 0 | 0 | 0 | 3 | 0 |
| `tcb/gift-mk-mmio-svd` | Wall 2 TCB | 1 | 296 | 257 | 149 | 143 | 33.5% | 0 | 0 | 0 | 5 | 0 |
| `tcb/gift-mk-mpk-x86` | Wall 2 TCB | 1 | 228 | 189 | 120 | 106 | 34.5% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-rtic-srp` | Wall 2 TCB | 1 | 405 | 369 | 206 | 201 | 33.7% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-mk-src-za` | Wall 2 TCB | 1 | 213 | 172 | 97 | 90 | 31.3% | 0 | 0 | 0 | 4 | 0 |
| `tcb/gift-verdict-mux` | Wall 2 TCB | 1 | 212 | 194 | 0 | 0 | 0.0% | 1 | 68 | 65 | 0 | 1 |
| `tests/redteam/`（根目录） | 根测试 | 0 | 0 | 0 | 0 | 0 | 0.0% | 6 | 2,346 | 2,081 | 0 | 23 |
| **工作区合计（27 个 Crate）** | **Wall 1 + Wall 2 + 根目录** | **139** | **92,665** | **82,364** | **33,537** | **30,948** | **26.6%** | **22** | **10,973** | **9,308** | **772** | **112** |

### 6.2 已合规的 `src/*.rs` 文件（139 个文件中的 7 个，无需操作）

以下 7 个文件在 `da24c036` 时已满足 0 行内联测试：
- `crates/gift-codegen/src/lib.rs`（30 原始行 / 27 SLOC）
- `crates/gift-ir/src/lib.rs`（38 原始行 / 24 SLOC）
- `crates/gift-lsp/src/lib.rs`（13 原始行 / 10 SLOC）
- `crates/gift-ops-core/src/lib.rs`（35 原始行 / 28 SLOC）
- `crates/gift-runtime/src/lib.rs`（37 原始行 / 28 SLOC）
- `crates/gift-tcb-core/src/mux_types.rs`（54 原始行 / 45 SLOC）
- `tcb/gift-verdict-mux/src/lib.rs`（212 原始行 / 194 SLOC；带外部 `tests/mux_tests.rs` 的 Wall 2 标杆 crate）

### 6.3 迁移策略分布（全部 132 个待迁移 `src/*.rs` 文件）

| 策略代码 | 定义 | 文件数 | 内联测试原始行 | 内联测试 SLOC | `#[test]` 数量 |
| :--- | :--- | ---: | ---: | ---: | ---: |
| `A-DIRECT-EXT` | Wall 1 纯公共 API 测试：直接迁至 `<crate>/tests/main.rs` 子模块，零可见性改动。 | 92 | 19,049 | 17,591 | 498 |
| `B-TCB-PURE` | Wall 2 TCB 纯公共 API 测试：直接迁至 `<tcb-crate>/tests/`（`src/` 降至 0 行测试）。 | 15 | 2,181 | 1,999 | 62 |
| `B-TCB-CONST` | Wall 2 TCB 单一协议常量引用：提升为只读 `pub const`，随后迁至 `<tcb-crate>/tests/`。 | 1 | 94 | 87 | 3 |
| `B-TCB-CLI` | Wall 2 TCB CLI（`bin/gift-verifier`）：迁至 `bin/gift-verifier/tests/cli_verify.rs`（子进程或薄 `lib.rs` 分发）。 | 1 | 62 | 60 | 2 |
| `C1-CONST-EXT` | Wall 1 仅含内部常量引用：黑盒测试迁至 `<crate>/tests/`；仅在封装确有必要时于 `src/<mod>/tests.rs` 保留最小常量检查。 | 6 | 2,926 | 2,634 | 39 |
| `C2-SPLIT-MOD` | Wall 1 含私有辅助符号引用：黑盒/E2E 测试迁至 `<crate>/tests/main.rs`；最小私有白盒单元测试（`<= 250 SLOC`）隔离至 `src/<mod>/tests.rs`。 | 15 | 8,630 | 8,021 | 143 |
| `D-BIN-CLI` | Wall 1 CLI 二进制（`giftc`、`gift-ops`）：CLI/E2E 测试迁至 `tests/cli_integration.rs`；参数解析单元测试隔离至 `src/tests.rs`。 | 2 | 595 | 556 | 25 |
| **合计** | **全部含内联测试的 `src/*.rs` 文件** | **132** | **33,537** | **30,948** | **772** |

### 6.4 逐文件完整迁移表（全部 132 个文件）

| # | 源文件（`da24c036`） | 生产原始行 | 内联测试原始行 | 内联占比 | `#[test]` | 私有符号数 | 策略 | 目标位置与动作 |
| ---: | :--- | ---: | ---: | ---: | ---: | ---: | :--- | :--- |
| 1 | `bin/gift-ops/src/main.rs` | 555 | 188 | 25.3% | 9 | 4 | `D-BIN-CLI` | `bin/gift-ops/tests/cli_integration.rs` + `src/tests.rs`（仅 CLI 参数解析器白盒测试） |
| 2 | `bin/gift-verifier/src/main.rs` | 340 | 62 | 15.4% | 2 | 7 | `B-TCB-CLI` | `bin/gift-verifier/tests/cli_verify.rs`（`src/` 零测试；子进程或薄 `lib.rs` 分发） |
| 3 | `bin/giftc/src/main.rs` | 1,603 | 407 | 20.2% | 16 | 23 | `D-BIN-CLI` | `bin/giftc/tests/cli_integration.rs` + `src/tests.rs`（仅 CLI 参数解析器白盒测试） |
| 4 | `crates/gift-codegen/src/aarch64.rs` | 1,755 | 1,412 | 44.6% | 14 | 8 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod aarch64;`）+ `src/aarch64/tests.rs`（`BranchFixupKind`、`ET_EXEC`、`LowerCtx`） |
| 5 | `crates/gift-codegen/src/abi_gfabi1.rs` | 144 | 52 | 26.5% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod abi_gfabi1;` |
| 6 | `crates/gift-codegen/src/arch_synth.rs` | 749 | 309 | 29.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod arch_synth;` |
| 7 | `crates/gift-codegen/src/backend_common.rs` | 478 | 387 | 44.7% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod backend_common;` |
| 8 | `crates/gift-codegen/src/cranelift_backend.rs` | 915 | 497 | 35.2% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod cranelift_backend;` |
| 9 | `crates/gift-codegen/src/ct_closure.rs` | 140 | 58 | 29.3% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod ct_closure;` |
| 10 | `crates/gift-codegen/src/elf64.rs` | 130 | 524 | 80.1% | 3 | 7 | `C1-CONST-EXT` | `crates/gift-codegen/tests/main.rs`（`mod elf64;`）+ 可选 `src/elf64/tests.rs`（仅内部常量） |
| 11 | `crates/gift-codegen/src/isel_sched.rs` | 1,223 | 376 | 23.5% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod isel_sched;` |
| 12 | `crates/gift-codegen/src/lanes.rs` | 183 | 32 | 14.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod lanes;` |
| 13 | `crates/gift-codegen/src/macho64.rs` | 887 | 291 | 24.7% | 3 | 2 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod macho64;`）+ `src/macho64/tests.rs`（`CS_DEFAULT_IDENT`、`parse_fixed_cstr`） |
| 14 | `crates/gift-codegen/src/native_isa.rs` | 235 | 38 | 13.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod native_isa;` |
| 15 | `crates/gift-codegen/src/pe64.rs` | 902 | 886 | 49.6% | 10 | 3 | `C1-CONST-EXT` | `crates/gift-codegen/tests/main.rs`（`mod pe64;`）+ 可选 `src/pe64/tests.rs`（仅内部常量） |
| 16 | `crates/gift-codegen/src/persisted_cps_emit.rs` | 956 | 282 | 22.8% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod persisted_cps_emit;` |
| 17 | `crates/gift-codegen/src/pgo_bolt_layout.rs` | 550 | 218 | 28.4% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod pgo_bolt_layout;` |
| 18 | `crates/gift-codegen/src/polyglot_bindgen.rs` | 1,640 | 603 | 26.9% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod polyglot_bindgen;` |
| 19 | `crates/gift-codegen/src/regalloc.rs` | 148 | 212 | 58.9% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod regalloc;` |
| 20 | `crates/gift-codegen/src/riscv64.rs` | 2,185 | 1,581 | 42.0% | 15 | 13 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod riscv64;`）+ `src/riscv64/tests.rs`（`LowerCtx`、`OPCODE_AUIPC`、`OPCODE_BRANCH`） |
| 21 | `crates/gift-codegen/src/rust0_emitter.rs` *（已重命名）* | 3,369 | 710 | 17.4% | 9 | 4 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod rust0_emitter;`）+ `src/rust0_emitter/tests.rs`（`I64_MAX_128`、`I64_MIN_128`、`RUST_2024_KEYWORDS`） |
| 22 | `crates/gift-codegen/src/rust_bindgen.rs` | 592 | 279 | 32.0% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod rust_bindgen;` |
| 23 | `crates/gift-codegen/src/simd_native.rs` | 438 | 220 | 33.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod simd_native;` |
| 24 | `crates/gift-codegen/src/crate_catalog_synth.rs` *（已重命名）* | 460 | 167 | 26.6% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod crate_catalog_synth;` |
| 25 | `crates/gift-codegen/src/spirv_emit.rs` | 1,322 | 337 | 20.3% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-codegen/tests/main.rs` -> `mod spirv_emit;` |
| 26 | `crates/gift-codegen/src/ssa_graph_color.rs` | 1,202 | 390 | 24.5% | 13 | 1 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod ssa_graph_color;`）+ `src/ssa_graph_color/tests.rs`（`IrcState`） |
| 27 | `crates/gift-codegen/src/wasm_emit.rs` | 1,760 | 684 | 28.0% | 12 | 8 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod wasm_emit;`）+ `src/wasm_emit/tests.rs`（`OP_END`、`SEC_CODE`、`SEC_FUNCTION`） |
| 28 | `crates/gift-codegen/src/x86_64.rs` | 2,087 | 660 | 24.0% | 9 | 3 | `C2-SPLIT-MOD` | `crates/gift-codegen/tests/main.rs`（`mod x86_64;`）+ `src/x86_64/tests.rs`（`FnStorage`、`is_callee_saved_reg`、`lower_function`） |
| 29 | `crates/gift-effect/src/buf_lease.rs` | 733 | 287 | 28.1% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod buf_lease;` |
| 30 | `crates/gift-effect/src/driver.rs` | 316 | 401 | 55.9% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod driver;` |
| 31 | `crates/gift-effect/src/lib.rs` | 244 | 96 | 28.2% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod lib;` |
| 32 | `crates/gift-effect/src/outcome4.rs` | 527 | 200 | 27.5% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod outcome4;` |
| 33 | `crates/gift-effect/src/persisted_cps.rs` | 1,127 | 359 | 24.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod persisted_cps;` |
| 34 | `crates/gift-effect/src/recovery.rs` | 392 | 242 | 38.2% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod recovery;` |
| 35 | `crates/gift-effect/src/row_effects.rs` | 319 | 148 | 31.7% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-effect/tests/main.rs` -> `mod row_effects;` |
| 36 | `crates/gift-ir/src/alias_escape_sroa.rs` | 800 | 296 | 27.0% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod alias_escape_sroa;` |
| 37 | `crates/gift-ir/src/cytron_ssa.rs` | 403 | 205 | 33.7% | 10 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod cytron_ssa;` |
| 38 | `crates/gift-ir/src/diag.rs` | 747 | 168 | 18.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod diag;` |
| 39 | `crates/gift-ir/src/dom.rs` | 690 | 138 | 16.7% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod dom;` |
| 40 | `crates/gift-ir/src/egraph.rs` | 2,475 | 417 | 14.4% | 14 | 3 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs`（`mod egraph;`）+ `src/egraph/tests.rs`（`const_int_value`、`make_const_int`、`make_inline_op`） |
| 41 | `crates/gift-ir/src/hash.rs` | 369 | 180 | 32.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod hash;` |
| 42 | `crates/gift-ir/src/ipo_inliner.rs` | 937 | 366 | 28.1% | 7 | 1 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs`（`mod ipo_inliner;`）+ `src/ipo_inliner/tests.rs`（`clone_callee_body`） |
| 43 | `crates/gift-ir/src/jump_table_match.rs` | 424 | 259 | 37.9% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod jump_table_match;` |
| 44 | `crates/gift-ir/src/liveness_layout.rs` | 787 | 353 | 31.0% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod liveness_layout;` |
| 45 | `crates/gift-ir/src/loop_opt.rs` | 1,061 | 409 | 27.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod loop_opt;` |
| 46 | `crates/gift-ir/src/module.rs` | 408 | 230 | 36.1% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod module;` |
| 47 | `crates/gift-ir/src/opt.rs` | 238 | 139 | 36.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod opt;` |
| 48 | `crates/gift-ir/src/pass_manager.rs` | 371 | 449 | 54.8% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod pass_manager;` |
| 49 | `crates/gift-ir/src/polyhedral_vec.rs` | 584 | 231 | 28.3% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod polyhedral_vec;` |
| 50 | `crates/gift-ir/src/repr_synth.rs` | 474 | 287 | 37.7% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod repr_synth;` |
| 51 | `crates/gift-ir/src/sccp_gvn_licm.rs` | 1,729 | 555 | 24.3% | 10 | 3 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs`（`mod sccp_gvn_licm;`）+ `src/sccp_gvn_licm/tests.rs`（`block_range`、`const_bool_value`、`const_int_value`） |
| 52 | `crates/gift-ir/src/sea_of_nodes_gcm.rs` | 1,092 | 516 | 32.1% | 9 | 2 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs`（`mod sea_of_nodes_gcm;`）+ `src/sea_of_nodes_gcm/tests.rs`（`build_cfg_from_arena`、`try_apply_gcm_reorder`） |
| 53 | `crates/gift-ir/src/span.rs` | 314 | 132 | 29.6% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod span;` |
| 54 | `crates/gift-ir/src/structurizer.rs` | 876 | 345 | 28.3% | 7 | 1 | `C2-SPLIT-MOD` | `crates/gift-ir/tests/main.rs`（`mod structurizer;`）+ `src/structurizer/tests.rs`（`v_let`） |
| 55 | `crates/gift-ir/src/test_support.rs` | 290 | 122 | 29.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod test_support;` |
| 56 | `crates/gift-ir/src/unified_kernel.rs` | 472 | 111 | 19.0% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod unified_kernel;` |
| 57 | `crates/gift-ir/src/upq.rs` | 976 | 282 | 22.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod upq;` |
| 58 | `crates/gift-ir/src/wire.rs` | 2,145 | 552 | 20.5% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-ir/tests/main.rs` -> `mod wire;` |
| 59 | `crates/gift-lsp/src/ide_features.rs` | 936 | 54 | 5.5% | 3 | 7 | `C1-CONST-EXT` | `crates/gift-lsp/tests/main.rs`（`mod ide_features;`）+ 可选 `src/ide_features/tests.rs`（仅内部常量） |
| 60 | `crates/gift-lsp/src/json_rpc.rs` | 565 | 83 | 12.8% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod json_rpc;` |
| 61 | `crates/gift-lsp/src/mcp_bridge.rs` | 68 | 17 | 20.0% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod mcp_bridge;` |
| 62 | `crates/gift-lsp/src/stdio_servers.rs` | 638 | 270 | 29.7% | 1 | 1 | `C1-CONST-EXT` | `crates/gift-lsp/tests/main.rs`（`mod stdio_servers;`）+ 可选 `src/stdio_servers/tests.rs`（仅内部常量） |
| 63 | `crates/gift-lsp/src/workspace_index.rs` | 266 | 56 | 17.4% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-lsp/tests/main.rs` -> `mod workspace_index;` |
| 64 | `crates/gift-mem/src/bounded.rs` | 532 | 110 | 17.1% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod bounded;` |
| 65 | `crates/gift-mem/src/driver.rs` | 829 | 341 | 29.1% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod driver;` |
| 66 | `crates/gift-mem/src/lib.rs` | 263 | 123 | 31.9% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod lib;` |
| 67 | `crates/gift-mem/src/nll.rs` | 613 | 168 | 21.5% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod nll;` |
| 68 | `crates/gift-mem/src/perceus.rs` | 398 | 154 | 27.9% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod perceus;` |
| 69 | `crates/gift-mem/src/place_trie.rs` | 494 | 141 | 22.2% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-mem/tests/main.rs` -> `mod place_trie;` |
| 70 | `crates/gift-ops-core/src/ddc_audit.rs` | 98 | 79 | 44.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod ddc_audit;` |
| 71 | `crates/gift-ops-core/src/doctor.rs` | 250 | 28 | 10.1% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod doctor;` |
| 72 | `crates/gift-ops-core/src/flight_recorder.rs` | 416 | 147 | 26.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod flight_recorder;` |
| 73 | `crates/gift-ops-core/src/health_metrics.rs` | 475 | 125 | 20.8% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod health_metrics;` |
| 74 | `crates/gift-ops-core/src/mvs_pkg.rs` | 197 | 191 | 49.2% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod mvs_pkg;` |
| 75 | `crates/gift-ops-core/src/sre_ops.rs` | 533 | 190 | 26.3% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-ops-core/tests/main.rs` -> `mod sre_ops;` |
| 76 | `crates/gift-runtime/src/arena.rs` | 316 | 345 | 52.2% | 10 | 1 | `C2-SPLIT-MOD` | `crates/gift-runtime/tests/main.rs`（`mod arena;`）+ `src/arena/tests.rs`（`zeroize_bytes`） |
| 77 | `crates/gift-runtime/src/async_sched.rs` | 1,078 | 469 | 30.3% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod async_sched;` |
| 78 | `crates/gift-runtime/src/c_abi.rs` | 738 | 393 | 34.7% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod c_abi;` |
| 79 | `crates/gift-runtime/src/det_collections.rs` | 119 | 24 | 16.8% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod det_collections;` |
| 80 | `crates/gift-runtime/src/diff_oracle.rs` | 177 | 249 | 58.5% | 7 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod diff_oracle;` |
| 81 | `crates/gift-runtime/src/dst_runtime.rs` | 240 | 72 | 23.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod dst_runtime;` |
| 82 | `crates/gift-runtime/src/jepsen_linearizability.rs` | 521 | 146 | 21.9% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod jepsen_linearizability;` |
| 83 | `crates/gift-runtime/src/os_runtime.rs` | 747 | 426 | 36.3% | 10 | 1 | `C1-CONST-EXT` | `crates/gift-runtime/tests/main.rs`（`mod os_runtime;`）+ 可选 `src/os_runtime/tests.rs`（仅内部常量） |
| 84 | `crates/gift-runtime/src/secret_arena.rs` | 194 | 63 | 24.5% | 4 | 1 | `C2-SPLIT-MOD` | `crates/gift-runtime/tests/main.rs`（`mod secret_arena;`）+ `src/secret_arena/tests.rs`（`ArenaInner`） |
| 85 | `crates/gift-runtime/src/signal_coord.rs` | 97 | 27 | 21.8% | 1 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod signal_coord;` |
| 86 | `crates/gift-runtime/src/std_host_bridge.rs` | 1,406 | 356 | 20.2% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod std_host_bridge;` |
| 87 | `crates/gift-runtime/src/std_registry.rs` | 157 | 32 | 16.9% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-runtime/tests/main.rs` -> `mod std_registry;` |
| 88 | `crates/gift-runtime/src/vm.rs` | 940 | 766 | 44.9% | 12 | 1 | `C1-CONST-EXT` | `crates/gift-runtime/tests/main.rs`（`mod vm;`）+ 可选 `src/vm/tests.rs`（仅内部常量） |
| 89 | `crates/gift-syntax/src/asi.rs` | 388 | 186 | 32.4% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod asi;` |
| 90 | `crates/gift-syntax/src/cst.rs` | 855 | 186 | 17.9% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod cst;` |
| 91 | `crates/gift-syntax/src/doc.rs` | 367 | 153 | 29.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod doc;` |
| 92 | `crates/gift-syntax/src/fmt.rs` | 1,441 | 252 | 14.9% | 11 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod fmt;` |
| 93 | `crates/gift-syntax/src/lexer.rs` | 639 | 205 | 24.3% | 9 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lexer;` |
| 94 | `crates/gift-syntax/src/lib.rs` | 240 | 89 | 27.1% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lib;` |
| 95 | `crates/gift-syntax/src/lint.rs` | 875 | 70 | 7.4% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod lint;` |
| 96 | `crates/gift-syntax/src/lower.rs` | 2,320 | 295 | 11.3% | 7 | 3 | `C2-SPLIT-MOD` | `crates/gift-syntax/tests/main.rs`（`mod lower;`）+ `src/lower/tests.rs`（`child_of_kind`、`children_of_kind`、`synthesize_record_wire_tags`） |
| 97 | `crates/gift-syntax/src/migrate.rs` | 539 | 136 | 20.1% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod migrate;` |
| 98 | `crates/gift-syntax/src/module_loader.rs` | 854 | 231 | 21.3% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod module_loader;` |
| 99 | `crates/gift-syntax/src/parser.rs` | 1,820 | 132 | 6.8% | 8 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod parser;` |
| 100 | `crates/gift-syntax/src/token.rs` | 389 | 74 | 16.0% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-syntax/tests/main.rs` -> `mod token;` |
| 101 | `crates/gift-tcb-core/src/gfc3.rs` | 1,504 | 684 | 31.3% | 8 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod gfc3;`（`src/` 零测试） |
| 102 | `crates/gift-tcb-core/src/i256.rs` | 174 | 81 | 31.8% | 3 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod i256;`（`src/` 零测试） |
| 103 | `crates/gift-tcb-core/src/lib.rs` | 112 | 21 | 15.8% | 1 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod lib;`（`src/` 零测试） |
| 104 | `crates/gift-tcb-core/src/sha256.rs` | 126 | 16 | 11.3% | 1 | 0 | `B-TCB-PURE` | `crates/gift-tcb-core/tests/main.rs` -> `mod sha256;`（`src/` 零测试） |
| 105 | `crates/gift-typeck/src/decimal_unit.rs` | 845 | 159 | 15.8% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod decimal_unit;` |
| 106 | `crates/gift-typeck/src/driver.rs` | 736 | 466 | 38.8% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod driver;` |
| 107 | `crates/gift-typeck/src/exhaustiveness.rs` | 573 | 112 | 16.4% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod exhaustiveness;` |
| 108 | `crates/gift-typeck/src/jpi5.rs` | 1,597 | 257 | 13.9% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod jpi5;` |
| 109 | `crates/gift-typeck/src/lattice.rs` | 459 | 172 | 27.3% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod lattice;` |
| 110 | `crates/gift-typeck/src/lib.rs` | 306 | 126 | 29.2% | 4 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod lib;` |
| 111 | `crates/gift-typeck/src/module_graph.rs` | 543 | 147 | 21.3% | 2 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod module_graph;` |
| 112 | `crates/gift-typeck/src/visibility.rs` | 618 | 177 | 22.3% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-typeck/tests/main.rs` -> `mod visibility;` |
| 113 | `crates/gift-verify/src/congruence_euf_arith.rs` | 676 | 240 | 26.2% | 15 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod congruence_euf_arith;` |
| 114 | `crates/gift-verify/src/e2e_bridge.rs` | 92 | 98 | 51.6% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod e2e_bridge;` |
| 115 | `crates/gift-verify/src/gfc3_emit.rs` | 1,484 | 283 | 16.0% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod gfc3_emit;` |
| 116 | `crates/gift-verify/src/lib.rs` | 214 | 82 | 27.7% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod lib;` |
| 117 | `crates/gift-verify/src/marco_mus.rs` | 443 | 151 | 25.4% | 3 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod marco_mus;` |
| 118 | `crates/gift-verify/src/portfolio.rs` | 579 | 197 | 25.4% | 6 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod portfolio;` |
| 119 | `crates/gift-verify/src/range_cert.rs` | 1,320 | 469 | 26.2% | 12 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod range_cert;` |
| 120 | `crates/gift-verify/src/smtlib.rs` | 1,676 | 135 | 7.5% | 5 | 0 | `A-DIRECT-EXT` | `crates/gift-verify/tests/main.rs` -> `mod smtlib;` |
| 121 | `tcb/gift-mk-crypto-ct/src/lib.rs` | 394 | 185 | 32.0% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-crypto-ct/tests/lib_tests.rs`（`src/` 零测试） |
| 122 | `tcb/gift-mk-epoch-lens/src/lib.rs` | 278 | 70 | 20.1% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-epoch-lens/tests/lib_tests.rs`（`src/` 零测试） |
| 123 | `tcb/gift-mk-gpu-spirv/src/lib.rs` | 462 | 94 | 16.9% | 3 | 1 | `B-TCB-CONST` | `tcb/gift-mk-gpu-spirv/tests/lib_tests.rs`（导出只读 `pub const STORAGE_CLASS_WORKGROUP`） |
| 124 | `tcb/gift-mk-mach-a64/src/lib.rs` | 200 | 104 | 34.2% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-a64/tests/lib_tests.rs`（`src/` 零测试） |
| 125 | `tcb/gift-mk-mach-rv64/src/lib.rs` | 326 | 83 | 20.3% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-rv64/tests/lib_tests.rs`（`src/` 零测试） |
| 126 | `tcb/gift-mk-mach-wasm/src/lib.rs` | 383 | 82 | 17.6% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-wasm/tests/lib_tests.rs`（`src/` 零测试） |
| 127 | `tcb/gift-mk-mach-x86/src/lib.rs` | 377 | 133 | 26.1% | 6 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mach-x86/tests/lib_tests.rs`（`src/` 零测试） |
| 128 | `tcb/gift-mk-memir/src/lib.rs` | 311 | 150 | 32.5% | 3 | 0 | `B-TCB-PURE` | `tcb/gift-mk-memir/tests/lib_tests.rs`（`src/` 零测试） |
| 129 | `tcb/gift-mk-mmio-svd/src/lib.rs` | 296 | 149 | 33.5% | 5 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mmio-svd/tests/lib_tests.rs`（`src/` 零测试） |
| 130 | `tcb/gift-mk-mpk-x86/src/lib.rs` | 228 | 120 | 34.5% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-mpk-x86/tests/lib_tests.rs`（`src/` 零测试） |
| 131 | `tcb/gift-mk-rtic-srp/src/lib.rs` | 405 | 206 | 33.7% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-rtic-srp/tests/lib_tests.rs`（`src/` 零测试） |
| 132 | `tcb/gift-mk-src-za/src/lib.rs` | 213 | 97 | 31.3% | 4 | 0 | `B-TCB-PURE` | `tcb/gift-mk-src-za/tests/lib_tests.rs`（`src/` 零测试） |

## 7. 量化收益与分阶段推进顺序

| 工程指标 | `da24c036` 基线 | 实施宪法后目标 | 净改善 |
| :--- | ---: | ---: | :--- |
| `src/*.rs` 总原始行数 | 126,202 | 92,665 | -33,537 行（-26.6%） |
| `src/*.rs` 总 SLOC | 113,312 | 82,364 | -30,948 SLOC（-27.3%） |
| 含内联 `#[cfg(test)]` 块的 `src/*.rs` 文件数 | 132 / 139（95.0%） | 0 / 139（0.0%） | 100% 消除 |
| Wall 2 TCB `src/` 内联测试行数（原始 / SLOC） | 2,337 / 2,146 | 0 / 0 | 100% 消除 |
| 外部工具（`tokei`/`cloc`）TCB SLOC 膨胀率 | 1.38x（+37.6%） | 1.00x（0.0% 误差） | 审计精确一致 |
| `check_tcb_sloc.py` 误差 `>= 5` SLOC 的文件数 | 17（最大 +226 SLOC） | 0 | 移除脆弱剥离器 |
| 测试编辑触发的传递枢纽重编译边数 | 28（`tcb-core` 14 + `ir` 11 + `syntax` 3） | 0 | 非测试 `rlib` dep-info 隔离 |
| 测试占比 `> 40%` 的生产文件数 | 10（最高 `elf64.rs` 80.1%） | 0 | 洁净 `cargo doc` 与 `git blame` |
| 默认 Lake 目标内的 Lean 4 黄金向量 | 918 行 / 35 条定理 | 0 行 | 隔离至 `lean_lib GiftTest` |

### 分阶段推进

1. **第一阶段（Wall 2 TCB 收口）**：迁移全部 14 个待合规 Wall 2 TCB crate（2,337 行原始测试代码，`B-TCB-*`），从 `scripts/check_tcb_sloc.py` 中移除 `strip_cfg_test_blocks()`，并在 CI 中启用 `G-TS-1`。
2. **第二阶段（零可见性改动 Wall 1 迁移）**：将全部 92 个 `A-DIRECT-EXT` Wall 1 文件迁入 `<crate>/tests/main.rs` 子模块，并为内部 crate 配置 `[lib] doctest = false`。
3. **第三阶段（白盒拆分、Lean 4 隔离与门禁锁定）**：将其余 23 个 `C1`/`C2`/`D` 文件拆分为 `<crate>/tests/main.rs` 与 `<= 250` SLOC 的 `src/<mod>/tests.rs`，将 `Audit/GoldenVectors.lean` 迁至 `GiftTest/GoldenVectors.lean`，将 `tests/redteam/` 迁至 Edition 2024 Cargo 目标，并在 CI 中锁定 `G-TS-1` 至 `G-TS-6`。
