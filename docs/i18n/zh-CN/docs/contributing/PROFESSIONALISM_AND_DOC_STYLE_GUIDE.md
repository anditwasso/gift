> **语言**: [English](../../../../contributing/PROFESSIONALISM_AND_DOC_STYLE_GUIDE.md) | **简体中文**

# Gift 专业性、形式化严谨度与文档风格指南

- **状态**：规范性文档（RFC-2119）
- **适用范围**：根目录文档、`docs/`、`spec/`、`proofs/lean4/`、`crates/`、`tcb/`、`bin/` 与 `scripts/`
- **标准基线**：BCP 14（IETF RFC 2119 与 RFC 8174）、Rust API Guidelines 与 RFC 1574、Lean 4 / Mathlib4 文档规范，以及 POPL / PLDI / SOSP 成果评审标准

## 1. 规范性行文与术语诚实原则（RFC-2119）

在 Gift 规范性文档中，关键词 **MUST**（必须）、**MUST NOT**（严禁）、**REQUIRED**（必需）、**SHALL**（须）、**SHALL NOT**（不得）、**SHOULD**（应当）、**SHOULD NOT**（不应）、**RECOMMENDED**（推荐）、**MAY**（可以）与 **OPTIONAL**（可选），当且仅当以全大写英文形式出现时，按 RFC 2119 与 RFC 8174 的规定解释。

### 1.1 恒久技术真相与禁止内部开发行话

公开规范、根目录文档、源码文件、图表与证明模块 **MUST** 呈现为恒久有效的技术规范，而非按时间顺序堆叠的开发日志。

- **禁止开发日记标记**：活跃的根目录文档、`docs/`（`docs/archive/` 除外）、`spec/`、`proofs/` 与 Rust crate 中 **MUST NOT** 出现内部批次号、历史工作区代号或临时审计哈希（包括带编号的 batch/lane/stage 计数器、在 27-crate 工作区上沿用的历史 11-crate 工作区昵称，或旧版只读审计提交前缀）。历史发布说明仅归属于 `CHANGELOG.md`。
- **禁止宣传式修辞**：文件名、文档标题、公共 Rust/Lean 标识符、代码注释及生成代码模板 **MUST NOT** 使用自我吹嘘或营销修饰语（如最高级层级标签、夸张的质量或完美形容词，或厂商/crate 流行语）。应改用描述性、可证伪的技术名词（例如 `rust0_emitter`、`multi_target_codegen_standard`、`crate_catalog_synth`）。
- **禁止宿主机路径泄漏**：仓库中任何受跟踪文件均 **MAY** 不包含（即严禁包含）本地机器或沙盒容器的绝对路径（如容器工作根目录、macOS/Linux/Windows 用户主目录或临时构建产物目录）。所有清单与锁文件（包括 `spec/SSOT_LOCK.json`）**MUST** 使用相对于仓库根目录的 POSIX 路径。
- **纯英文规范主干与图表卫生**：活跃仓库主干（根目录文档、`docs/`、`proofs/`、`crates/`、`tcb/`、`bin/` 及所有渲染/源码 SVG、Mermaid 与 ASCII 图表）**MUST** 使用清晰一致的技术英文与纯 ASCII 标识符。Markdown 文档 **MUST NOT** 使用独立的 `---` 水平分隔线（应依靠 `##`/`###` 标题层级组织结构）。若维护多语言译本，**MUST** 置于 `docs/i18n/<locale>/` 下的专用镜像目录中。

### 1.2 证据层级诚实分类法（`T0`–`T3`）

所有形式化保证声明 **MUST** 采用[验证与证明矩阵](../../../../concepts/VERIFICATION_AND_PROOF_MATRIX.md)中规范定义的五个互斥证据层级。常量一致性检查脚本 **MUST NOT** 标注为 `L2.5` 或 `T2.5`，该层级严格保留给 Wall 2 可信计算基（TCB）的机械式 Rust 到 Lean 提取：

- 层级 `T0`（`T0_ConstantParity`）：自动化交叉检查，验证 Rust 与 Lean/JSON 之间线格式常量、操作码、位掩码与域分离标签的逐字节相等。非目标（Non-goal）：**不**证明可执行验证器逻辑的语义精化或翻译验证。
- 层级 `T1`（`T1_AbstractModel`）：在抽象语言、IR 或协议模型上经机器检查的 Lean 4 证明（`0 sorry`、`0` 自定义公理、`0 unsafe`、`0 partial`）。非目标：仅建立设计一致性，**不**证明 Rust 实现的正确性。
- 层级 `T2`（`T2_ArtifactCert`）：每次编译导出 `GFC3-v1` 证明证书与域回执，由物理隔离的 Wall 2 验证器微内核独立验真。非目标：可靠性以 Wall 2 内核实现及显式威胁模型假设为前提。
- 层级 `T2.5`（`T2_5_ExtractedTcb` / `L2.5`）：通过机械式 Rust 到 Lean 提取（如 Charon/Aeneas），证明可执行 Wall 2 TCB crate（`gift-tcb-core`、`gift-verdict-mux`）的功能精化。非目标：在机械提取与精化证明于 CI 中无错误编译之前，**MUST NOT** 宣称已达成。
- 层级 `T3`（`T3_CertifiedCodegen`）：经机器检查的端到端精化或翻译验证，将 `.gift` 源码语义经由 IR 链接至最终生成的机器码。非目标：在具体后端双模拟于 CI 中无错误编译之前，**MUST NOT** 宣称已达成。

### 1.3 模拟（Simulation）与双模拟（Bisimulation）的精确区分

- 单向模拟证明 **MUST** 命名为 `ForwardSimulation` 或 `BackwardSimulation`。
- 除非模块证明了对称的双向步进关系（或在具体源语义与目标语义上实例化了语义等价定理），否则 **MUST NOT** 使用 `Bisimulation` 一词。
- Lean 4 模型中的位运算 **MUST** 使用 `BitVec`（如 `BitVec 64` 配合 `^^^`、`|||`、`&&&`）或未解释抽象参数进行形式化，严禁用有符号整数算术（如 `|a| - |b|` 或 `a + b`）近似替代。

### 1.4 规范与复杂度声明的学术严谨度

1. **必须提供形式语义**：核心语言、内存与证明检查器规范（`spec/02`、`spec/03`、`spec/06`）**MUST** 使用标准推理规则表达类型判断、使用带标号迁移系统（LTS）表达堆/引用计数状态机，并使用显式演绎规则表达证书操作码，而不能仅靠散文描述。
2. **复杂度与最优性声明的三元绑定**：每一项复杂度界、信息论下界或最优性声明，**MUST** 在同一小节中同时说明：（a）精确前提条件（例如无 ABI 预着色冲突的严格 Conventional SSA），（b）最坏情况退化或回退行为（例如嵌套 `let`-多态在最坏情况下为 DEXPTIME-完全；启发式 IRC 回退），以及（c）一手同行评审文献引用（作者、会议/期刊、年份）。
3. **强制设置 `Failure Modes & Non-Goals` 章节**：每一份安全、验证或确定性规范 **MUST** 包含显式的 `Failure Modes & Non-Goals` 章节，写明不在防御范围内的攻击者模型（例如 Spectre 瞬态执行、物理 DPA）及可证伪的失效条件。
4. **散文零硬编码数字的单一事实源（SSOT）**：散文类文档（`README.md`、`PROJECT_STATUS.md`、`OPEN_GAPS.md`、`BENCHMARKS.md`）**MUST NOT** 硬编码易变的仓库统计数（模块数、定理数、SLOC、示例数）。易变指标 **MUST** 引用自动生成视图（`docs/generated/SYSTEM_SNAPSHOT.md`、`proofs/THEOREM_INDEX.md`）或由 CI 同步的确定性 `<!-- AUTO-METRIC:<key> -->` 锚点。

## 2. MECE 边界审查清单（每次 PR 与 RFC 强制执行）

任何涉及规范、编译器 Pass、Wall 2 微内核、标准库模块或 Lean 4 模型的 Pull Request 与 RFC，在合并前 **MUST** 通过 MECE 边界审查的全部两半检查。

### 2.1 外包边界审计（跨组件不相交性）

1. **五平面归属**：每个被修改的产物必须且仅属于一个信任平面（Wall 0 提议平面、Wall 1 非受信任生产平面、Wall 2 隔离 15-Crate TCB、Plane 3 Lean 4 证明平面，或 Plane 4 运行时/硬件平面）。严禁存在从 Wall 1 指向 Wall 2 的依赖边（`just dag`）。
2. **三区制调用律**：Zone A（`core_m0`）绝不调用或捕获 Zone B/C 端口、`PtrInt`、`port Atomic` 或 `TestOnly` 模块；Zone C 入口始终将原始外部字节封装为 `Untrusted<T>`。
3. **零表层与 TCB 膨胀**：领域特性、标准库扩展与缺陷修复在冻结的 21 词 LL(1) 表层语法之外增加 `+0` 个全局关键字，并向 Wall 2 crate 增加 `+0` 个外部依赖或预算外 SLOC。
4. **Wall 1 与 Wall 2 测试代码物理隔离**：Wall 2 的 `src/` 目录包含 **0** 行测试代码（`G-TS-1`）；Wall 1 的 `src/*.rs` 文件包含 **0** 个内联 `#[cfg(test)] mod { ... }` 代码块（`G-TS-2`），且任何白盒 `src/<mod>/tests.rs` 文件均保持 `<= 250 SLOC`（`G-TS-3`）。
5. **单主文档 SSOT**：每个概念、诊断码与线格式表在 `docs/ARCHITECTURE.toml` 与 `spec/machine/*.json` 中均有且仅有一个规范所有者（零未注册 `E-*` 诊断码，零重复散文表格）。

### 2.2 内禀边界审计（内部完备性与无重叠）

1. **不相交代数划分**：每个枚举、位掩码、操作码 `sub5` 选择器、`GateId`/`mk_mask` 映射与 `UnknownReason` 分类均满足两两不相交且联合完备，所有保留位均按 fail-closed 原则拒绝。
2. **显式格底元与正交极性**：有界格（如 `EvidenceLevel`：`Unproved < Trust < Runtime < Dst < Proven`）定义显式的吸收底元，绝不将裁决极性（`GateStatus`）与保证强度（`EvidenceLevel`）混为一谈。
3. **Unknown 状态的 Fail-Closed 处理**：求解器、`decide` 空洞、MARCO MUS 预言机与解析器绝不将 `Unknown` 或预算耗尽升级为 `Unique` 或 `Unsat`，也绝不在 `InfraAbort` 后静默回退。
4. **洁净验证条件**：声明式不变量（`always`、`keep`、`never`）绝不将自身目标作为前提循环假设，在需要处携带双反重言式见证（`w_sat` + `w_viol`），并将所有安全关键元数据绑定进密码学摘要。
5. **单调证明层级诚实原则**：每条定理、每份 RFC 与每项 README 声明均须标注其精确的 `T0`–`T3` 层级并给出显式非目标。

## 3. Rust API Guidelines 与 RFC 1574 文档标准

### 3.1 Crate、模块与公开项覆盖率

- 每个非测试 `.rs` 文件 **MUST** 以 crate 级或模块级 `//!` 文档开头，概括其职责、协议/规范锚点与关键不变量。
- 每个公共（`pub`）模块、结构体、枚举、变体、trait、类型别名、常量、静态项与函数 **MUST** 具备 `///` 文档注释。
- 所有 Wall 1 crate 根文件（`src/lib.rs`）**MUST** 启用 `#![warn(missing_docs)]`（并逐步升级至 `#![deny(missing_docs)]`）。所有 15 个 Wall 2 TCB crate **MUST** 同时启用 `#![deny(missing_docs)]`、`#![forbid(unsafe_code)]` 以及 `#![cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unreachable))]`。
- CI **MUST** 强制执行 `RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" cargo doc --workspace --no-deps`。

### 3.2 RFC 1574 摘要句语法规范

- 函数与方法的 `///` 文档注释 **MUST** 以简洁的第三人称单数陈述动词短语开头（例如 `Parses ...`、`Verifies ...`、`Computes ...`、`Returns ...`、`Emits ...`）。
- **MUST NOT** 使用祈使句开头（`Parse ...`、`Compute ...`、`Emit ...`）或冗余前缀（`This function ...`、`This method ...`）。
- 类型与模块摘要 **SHOULD** 以简洁的名词短语开头（例如 `Decoded 48-byte GFC3-v1 container header.`）。

### 3.3 强制契约章节（`C-FAILURE`、`C-PANIC`、`C-SAFETY`）

- **`# Errors`**：每个返回 `Result<T, E>` 的 `pub fn` **MUST** 包含 `# Errors` 章节，列举错误变体（或失败类别）及其精确触发条件。
- **`# Panics`**：每个可能发生 panic（经由 `panic!`、`unwrap`、`expect`、未检查索引或断言）的 `pub fn` **MUST** 包含 `# Panics` 章节，说明触发 panic 的条件。
- **`# Safety`**：每个 `pub unsafe fn` **MUST** 包含 `# Safety` 章节，明确调用方必须维持的全部不变量。每个 `unsafe { ... }` 代码块之前 **MUST** 紧跟 `// SAFETY: ...` 注释，论证这些不变量在该调用点为何成立。
- **`# Examples`**：核心公共算法与线格式编解码器 **SHOULD** 在 `# Examples` 下提供最小可运行的 doctest。
- **Clippy 门禁**：CI **MUST** 运行 `cargo clippy --workspace --all-targets -- -D warnings -D clippy::missing_errors_doc -D clippy::missing_panics_doc -D clippy::missing_safety_doc -D clippy::undocumented_unsafe_blocks`。

### 3.4 行内注释（`//`）：说明“为什么”，而非“做什么”

行内 `//` 注释 **MUST** 解释非显而易见的不变量、安全权衡、边界条件或规范条款（例如 `// Spec 06 §3.1: reject non-zero reserved flags fail-closed.`）。注释 **MUST NOT** 复述字面控制流、遗留被注释掉的死代码，或记录按时间线堆叠的开发历史。

## 4. Lean 4 / Mathlib4 文档注释标准

### 4.1 模块头模板（`/-! ... -/`）

`proofs/lean4/` 下的每个 `.lean` 文件 **MUST** 以 `/-! ... -/` 模块文档注释开头（严禁仅用 `--` 头注释），并包含以下结构：

```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# <Concise Technical Title>

`[Evidence: T1 Abstract Model]`

<One-paragraph summary of what this module formalizes.>

## Main definitions
* `Namespace.DefName`: <Plain-language meaning.>

## Main statements
* `Namespace.theorem_name`: <Plain-language theorem statement.>

## Scope and Non-Goals
* <Explicit boundaries and what is NOT proved here.>

## References
* <Author(s), Venue Year.>
-/
```

### 4.2 声明文档注释（`/-- ... -/`）与内核卫生

- 每个公共 `def`、`abbrev`、`structure`、`inductive`、`class` 与 `theorem` **MUST** 附带 `/-- ... -/` 文档注释，用平实英文解释其数学或工程含义，而非复述 Lean 语法。
- 对于多行文档注释，`/--` 与 `-/` **MUST** 各自独占一行，与声明对齐，且每行折行宽度 `<= 100` 列。
- `proofs/lean4/lakefile.toml` **MUST** 启用 `autoImplicit = false`、`warningAsError = true`，并在历史文档债清零后启用 `weak.linter.missingDocs = true`。
- 声明 **MUST** 保持惯用的多行排版（多分支定义每个 `| constructor` 或 `| branch =>` 独占一行），并维持零 `sorry`、零 `admit`、零自定义 `axiom`、零 `unsafe`、零 `partial` 与零 `native_decide`。

## 5. 八组规范前后改写示例

以下八组前后对照展示了从历史写法升级至 Gift 规范风格的具体方式。

### 示例 1：根目录文档——清除开发日记行话并修正证据层级（`README.md`）

**改写前：**
```markdown
## Verified Architecture (Internal Batch 31-33)

- **Lean 4.36.0 Formal Library (L1 + L2 + L2.5)**: 96 `.lean` modules, 27,697 audited declarations
  covering L1 Abstract Models, L2 Wire/IR Refinement (`BackendBisimulation.lean`), and
  L2.5 Rust-to-Lean TCB Cross-Equivalence (`TcbRustEquivalence.lean`: 28/28 constants checked).
```

**改写后：**
```markdown
## Architecture & Verification Scope (`v0.2.0`)

- **Formal Assurance Boundary** (counts synchronized via `docs/generated/SYSTEM_SNAPSHOT.md`):
  - **T1 (Abstract Mechanized Models)**: Lean 4.36.0 modules verified by `lake exe axiom-check`
    with zero `sorry` and zero custom axioms. These proofs establish abstract design consistency
    and do **not** prove semantic refinement of the Rust implementation.
  - **T0 (TCB Wire-Constant Parity)**: `scripts/verify_tcb_constant_parity.py` checks byte-exact
    equality of 28 wire constants, opcodes, bitmasks, and domain-separation tags between
    `crates/gift-tcb-core` / `tcb/gift-verdict-mux` and `Gift/Refinement/TcbWireConstants.lean`.
  - **T2.5 / T3 (Certified Implementation Refinement — Open)**: Mechanical Rust-to-Lean extraction
    (e.g., via Charon/Aeneas) remains open; see [OPEN_GAPS.md](../../../../../OPEN_GAPS.md).
```

### 示例 2：Lean T0 一致性模块——消除 `Translation-Validation` 误用（`TcbWireConstants.lean`）

**改写前：**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
Gift Core v1.0 L2.5 Translation-Validation / Rust-to-Lean TCB Cross-Equivalence Bridge.

Formalizes the exact wire constants, opcodes, bitmasks, and domain-separation tags from:
- `crates/gift-tcb-core/src/gfc3.rs`
- `tcb/gift-verdict-mux/src/lib.rs`
-/
```

**改写后：**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# GFC3 & Verdict-Mux Wire-Constant Parity Specification

`[Evidence: T0 Constant Parity]`

Mirrors the 28 normative wire constants, 3-bit proof opcodes, bitmasks, and domain-separation
tags defined in `crates/gift-tcb-core/src/gfc3.rs` and `tcb/gift-verdict-mux/src/lib.rs`.

## Scope and Non-Goals
* Byte-level equality between these Lean definitions and Rust source literals is checked by
  `scripts/verify_tcb_constant_parity.py`.
* This module does **not** perform translation validation or prove semantic refinement of the
  Rust verifier functions.

## Main definitions
* `GFC3_RAW_MAGIC`, `GFC3_VERSION`, `GFC3_ALLOWED_FLAGS_MASK`: Container header constants.
* `OP_RUP_ADD` .. `OP_RES_CONS`: Section 3 proof-step 3-bit opcodes.
* `MK_ALL_12_MASK`, `ALL_GATES_MASK`: Verdict-multiplexer bitmask constants.
-/
```

### 示例 3：Lean 模拟模型——修正 `Bisimulation` 命名与 `BitVec 64` 语义

**改写前：**
```lean
-- Gift Core v1.0 L2 IR/Backend Refinement: UPQ SSA trace LTS, forward simulation,
-- branchless CT, multi-target equivalence.
namespace Gift.Refinement.BackendBisimulation

def stepCtInstr (pc : Nat) (rf : RegFile) (ins : CtInstr) : RegFile × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (ctSelectVal (rf c) (rf t) (rf f))
    | .ctXor dst a b      => rf.set dst (Int.ofNat (rf a).natAbs - Int.ofNat (rf b).natAbs)
    | .ctOr dst a b       => rf.set dst (rf a + rf b)
  (rf', .aluStep pc ins.opTag)
```

**改写后（重命名为 `AbstractForwardSimulation.lean`）：**
```lean
-- SPDX-License-Identifier: MPL-2.0
/-!
# Abstract Forward Simulation and Branchless ALU Trace Non-Interference

`[Evidence: T1 Abstract Model]`

Defines a generic labeled transition system (`UpqLts`), weak forward simulation (`ForwardSim`),
and a deterministic-target trace-preservation theorem (Leroy, CACM 2009, §2.1). Models a 64-bit
branchless ALU core over `BitVec 64` whose program-counter/opcode trace is independent of
register values.

## Scope and Non-Goals
* Proves abstract simulation lemmas; does **not** instantiate `ForwardSim` on concrete UPQ IR
  versus x86-64/Wasm32/Rust-0 target semantics.
* `CtLeakEvent` captures only `(pc, opTag)` (program-counter model) and does **not** model
  cache-line timing, microarchitectural speculation, or power side channels.
-/
namespace Gift.Refinement.AbstractForwardSimulation

/-- Evaluates a single branchless 64-bit ALU instruction and emits its PC/opcode event. -/
def stepCtInstr (pc : Nat) (rf : RegId → BitVec 64) (ins : CtInstr) :
    (RegId → BitVec 64) × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (if rf c != 0#64 then rf t else rf f)
    | .ctXor dst a b      => rf.set dst (rf a ^^^ rf b)
    | .ctOr dst a b       => rf.set dst (rf a ||| rf b)
  (rf', .aluStep pc ins.opTag)
```

### 示例 4：类型系统规范——形式推理规则与复杂度引文（`spec/02`）

**改写前：**
```markdown
### 2.1 Five-Dimensional Joint Principal Inference (Rank-1, Zero Proof Tax)
The compiler jointly infers five static metadata components in a single fixed-point pass:
$\Gamma \vdash e : (\tau, q, \varepsilon, \phi, \kappa)$.
For any unambiguous legal expression, the solver MUST converge to a unique principal type,
or emit `E-TYP-AMBIGUOUS`.
```

**改写后：**
```markdown
### 2.1 Five-Component Static Judgment & Core Typing Rules

Under context $\Gamma$ (mapping variables to $(\sigma, q)$) and path constraint
$\Phi \in \mathcal{I}_{\text{Oct}}$, the judgment
$\Gamma; \Phi \vdash e : (\tau, \varepsilon, \phi, \kappa)$ assigns a Rank-1 monotype $\tau$,
effect/error row $\varepsilon = (\rho_{\text{port}}, \rho_{\text{err}})$, octagonal
postcondition $\phi$, and negative-capability vector $\kappa \in \mathbb{B}^5$.

$$\frac{(x : (\forall \bar{\alpha}.\,\tau,\, q)) \in \Gamma \quad q \in \{1, \omega\} \quad \theta = [\bar{\alpha} \mapsto \bar{\tau'}]}
       {\Gamma; \Phi \vdash x : (\theta\tau,\; \emptyset,\; \Phi,\; \kappa(\theta\tau))} \;\text{(T-Var)}$$

$$\frac{\Gamma_1; \Phi \vdash e_1 : ((\tau_1 \xrightarrow{\varepsilon_f} \tau_2),\; \varepsilon_1,\; \Phi_1,\; \kappa_1) \quad
        \Gamma_2; \Phi_1 \vdash e_2 : (\tau_1,\; \varepsilon_2,\; \Phi_2,\; \kappa_2) \quad
        \Gamma = \Gamma_1 +_{\mathcal{Q}} \Gamma_2}
       {\Gamma; \Phi \vdash e_1\;e_2 : (\tau_2,\; \varepsilon_1 \cup \varepsilon_2 \cup \varepsilon_f,\; \Phi_2,\; \kappa(\tau_2))} \;\text{(T-App)}$$

- **Normative Requirement**: For any expression free of unresolved overloaded port calls, the
  solver **MUST** compute a principal type scheme minimal under $\sqsubseteq$, or emit
  `E-TYP-AMBIGUOUS`.
- **Complexity & Failure Mode**: Rank-1 `let`-polymorphism unification is DEXPTIME-complete
  in the worst case under deeply nested `let` bindings (Mairson, POPL 1990). Implementations
  **MUST** enforce a deterministic `type_ops` budget and fail closed with `E-TYP-BUDGET-EXCEEDED`.
```

### 示例 5：内存规范——以带标号迁移系统替代密集散文（`spec/03`）

**改写前：**
```markdown
- Monotonic transition law and freeze blocking: only `(>0) -> (<0)` (only legal when
  `scoped_freeze_cnt == 0`) and `(>0) -> (==0)` are permitted; `(<0)` MUST NOT return to
  `(>0)`; `(==0)` is a permanent absorbing terminal state and cannot be entered directly from
  `(<0)` to prevent concurrent UAF races.
```

**改写后：**
```markdown
### 1.2 Perceus Header State Machine (LTS)

Let each heap object header state be $(r, f) \in \mathbb{Z} \times [0, 2^{16}-1]$, where
$r = \text{rc\_word}$ and $f = \text{scoped\_freeze\_cnt}$. Valid transitions are strictly:

$$\frac{r > 0 \quad f = 0}{(r, f) \xrightarrow{\text{escape\_atomic}} (-r, 0)} \;\text{(RC-Escape)} \qquad
  \frac{r > 0 \quad f = 0 \quad \text{PureFrozen}(T)}{(r, f) \xrightarrow{\text{freeze\_perm}} (0, 0)} \;\text{(RC-Freeze)}$$

$$\frac{r = 1 \quad f = 0}{(r, f) \xrightarrow{\text{reuse}} (1, 0)} \;\text{(RC-Reuse)} \qquad
  \frac{r < 0 \quad r > \text{RC\_SAT}}{(r, f) \xrightarrow{\text{dec\_atomic}} (r + 1, f)} \;\text{(RC-DecAtomic)}$$

- **Normative Prohibition**: Implementations **MUST NOT** emit any transition from $r < 0$ to
  $r \ge 0$ (except deallocation upon the unique atomic transition $r: -1 \to 0$ followed by an
  `Acquire` fence) and **MUST NOT** perform in-place reuse unless $r = 1 \land f = 0$.
```

### 示例 6：Rust 公共 API 与生成代码——中性描述性标识符（`crates/gift-codegen/src/rust0_emitter.rs`）

**改写前（宣传式命名）：**
```rust
//! Ejectable Rust-0 emitter using promotional superlative identifiers.
pub const MAX_QUALITY_BPS: u32 = 10_000;
// Emitted header written into user-generated Rust output with promotional adjectives.
```

**改写后（中性、可证伪标识符）：**
```rust
//! Ejectable Rust 2024 (`Rust-0`) code emitter and 16-rule (`R01`-`R16`) conformance auditor.
//!
//! Implements `docs/architecture/RUST0_CODEGEN_STANDARD.md`:
//! - Emits `#![forbid(unsafe_code)]` Rust 2024 code with zero `#[allow(...)]` suppressions.
//! - Guarantees byte-exact determinism via `BTreeMap`/`BTreeSet` symbol ordering.
//! - Erases overflow checks only when `gift_verify::range_cert::VerifiedRange` proves bounds in `i128`.

/// Maximum static conformance score in basis points (`100.00%`).
pub const RUST0_AUDIT_MAX_BPS: u32 = 10_000;
/// Number of normative Rust-0 conformance rules (`R01`-`R16`).
pub const RUST0_AUDIT_RULE_COUNT: u32 = 16;

// Emitted header written into user-generated Rust output:
"#![no_std]\n#![forbid(unsafe_code)]\n//! Generated Zone A Rust-0 domain crate for `{mod_display}`.\n"
```

### 示例 7：Wall 2 TCB Rustdoc——补齐 `//!`、`///` 与 `# Errors`（`crates/gift-tcb-core/src/gfc3.rs`）

**改写前：**
```rust
use crate::i256::I256;
use crate::sha256::Sha256;

pub const GFC3_HEADER_LEN: usize = 48;

pub struct Gfc3Header { ... }

impl Gfc3Header {
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> { ... }
}
```

**改写后：**
```rust
//! `GFC3-v1 Raw` certificate parser and zero-dependency proof verifier (Wall 2 Tier 0 TCB).
//!
//! Implements the 48-byte little-endian container header, Section 1 topological Term DAG,
//! Section 2 explicit-length input clauses, and Section 3 8-opcode linear proof stream
//! specified in `spec/06_VERIFICATION_AND_WALL2_TCB.md` §3.1.
//!
//! # Security Invariants
//! - Fails closed on any unknown opcode, non-zero reserved flag bit, DAG cycle, or trailing byte.
//! - Enforces bounded step quota `16 * (48 + payload_len)` to prevent algorithmic-complexity DoS.

use crate::i256::I256;
use crate::sha256::Sha256;

/// Fixed byte length of a `GFC3-v1 Raw` container header.
pub const GFC3_HEADER_LEN: usize = 48;

/// Decoded 48-byte `GFC3-v1 Raw` container header.
pub struct Gfc3Header { ... }

impl Gfc3Header {
    /// Parses and validates a 48-byte `GFC3-v1 Raw` header from the prefix of `input`.
    ///
    /// # Errors
    /// Returns [`Gfc3Error::Truncated`] if `input.len() < GFC3_HEADER_LEN`,
    /// [`Gfc3Error::BadMagic`] if the 8-byte magic differs from `GFC3RAW\0`,
    /// [`Gfc3Error::UnsupportedVersion`] if `version != 1`,
    /// [`Gfc3Error::UnknownFlags`] if any bit outside [`GFC3_ALLOWED_FLAGS_MASK`] is set,
    /// or [`Gfc3Error::PayloadTooLarge`] if `payload_len > GFC3_MAX_PAYLOAD_LEN`.
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> { ... }
}
```

### 示例 8：RFC 1574 第三人称动词与 `# Errors` 契约（`crates/gift-ops-core/src/flight_recorder.rs`）

**改写前：**
```rust
/// Decode and verify a single `GFTREC01` frame. Rejects truncated, corrupted, or trailing bytes fail-closed.
pub fn decode_frame(bytes: &[u8]) -> Result<FlightRecordFrame, FlightRecordError>
```

**改写后：**
```rust
/// Decodes and authenticates a single `GFTREC01` flight-recorder frame.
///
/// # Errors
/// Returns [`FlightRecordError::Truncated`] on short input,
/// [`FlightRecordError::BadMagic`] on magic or version mismatch,
/// [`FlightRecordError::ChecksumMismatch`] if frame digest verification fails, or
/// [`FlightRecordError::TrailingBytes`] if unread bytes remain after the frame payload.
pub fn decode_frame(bytes: &[u8]) -> Result<FlightRecordFrame, FlightRecordError>
```

## 6. 自动化 CI 集成

本指南与 `docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md` 中的全部规则，均通过 `scripts/check_professionalism_and_hygiene.py`、`cargo clippy`、`cargo doc` 与 `lake build` 机械强制执行：

```makefile
# justfile
prof-check:
    python3 -B scripts/check_professionalism_and_hygiene.py --repo .
    cargo clippy --workspace --all-targets -- \
        -D warnings \
        -D clippy::missing_errors_doc \
        -D clippy::missing_panics_doc \
        -D clippy::missing_safety_doc \
        -D clippy::undocumented_unsafe_blocks
    RUSTDOCFLAGS="-D warnings -D rustdoc::broken_intra_doc_links" \
        cargo doc --workspace --no-deps
```
