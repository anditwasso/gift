# Gift 轮子优先生态复用与零兼容架构宪法（`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE`）

- **文档标识**：`GIFT-ARCH-WHEEL-REUSE-2026` · **Version `v1.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 唯一规范 Gift 仓库的零历史包袱纪律、唯一 P-1 规范前端收敛状态、全栈成熟开源代码组件复用矩阵（精确映射根目录 [`Cargo.toml`](../../Cargo.toml) 的 `[workspace.dependencies]` 24 项锁定依赖）、四层依赖隔离红线、五项核心自研边界，以及上游形式化证明复用与 Gift 独有定理的分界。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **工作区依赖清单与封闭边界**：根目录 [`Cargo.toml`](../../Cargo.toml) · [`BOUNDARY_MANIFEST.json`](../../BOUNDARY_MANIFEST.json)
  - **语言宪法与 P-1 零重载 22 词拐点（`ADR-072`）**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md)
  - **历史遗留退役与边缘边界锁定（`ADR-070` / `ADR-073`）**：[`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) · [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md)
  - **系统架构与单主干编译器规范**：[`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`V01_VERTICAL_SPINE_CHECKLIST.md`](./V01_VERTICAL_SPINE_CHECKLIST.md)
  - **形式化证明工程与实时指标快照**：[`proofs/README.md`](../../proofs/README.md) · [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md) · [`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml) · [`docs/spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md`](../spec/PROOF_MATRIX_16CELL_AND_30_THEORIES.md) · [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)
  - **设计认识论与意图边界**：[`docs/guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md`](../guides/DESIGN_EPISTEMOLOGY_AND_INTENT_BOUNDARIES.md) · [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)

---

## 1. 零历史包袱原则与唯一规范前端收敛

### 1.1 零兼容垫片与零平行前端宪法条文

1. **禁止双轨并存与兼容垫片**：现役 Rust 2024 11-Crate 工作区 **MUST NOT** 为已废弃的语法代际、旧版中间表示或历史内部模块保留运行期兼容垫片（Compatibility Shims）、`#[deprecated]` 转发桥接层或平行编译器前端。
2. **先吸收后物理删除**：在移除任何历史模块前，其全部有效设计不变量与被否决方案的工程论证 **MUST** 已完整吸收至规范文档（`docs/spec/`）或架构决策记录（`docs/adr/`），随后执行彻底物理删除，仅在只读归档目录与 ADR 谱系中保留历史追溯记录。
3. **单一真源直连原则**：全仓所有编译器通道、命令行子命令（`giftc`）、语言服务器（LSP）、确定性虚拟机（`gift-vm`）、Wall 2 证明核验器与集成测试套件 **MUST** 直连唯一权威的 P-1 规范前端入口，严禁任何子系统绕过主干另行解析源码。

### 1.2 已物理删除的三套旧前端与兼容垫片清单

随着 [`ADR-070`](../adr/ADR-070_FINAL_LEGACY_RETIREMENT_AND_DEV_GREENLIGHT.md) 完成历史兼容核（`gift-author-kernel`）的正式退役，以及 [`ADR-072`](../adr/ADR-072_SURGICAL_14_3_2_SELF_HOSTING_AND_UNIVERSAL_GLOBAL_PARETO.md) 与 [`ADR-073`](../adr/ADR-073_EDGE_BOUNDARY_LOCKS_AND_LEXICOGRAPHIC_PARETO_THEORY.md) 锁定 **P-1 零重载 22 词拐点**与三区边缘边界，仓库内曾并存的三套历史前端与过渡兼容垫片已全部执行物理删除：

| 退役代际 | 已物理删除的遗留模块集合 | 历史职责与退役动因 | 唯一权威替代路径 |
| :--- | :--- | :--- | :--- |
| **第一代：`omega_*` 前端家族** | `omega_lexer.rs`、`omega_elaborator.rs`、`omega_fmt.rs`、`omega_fuzzer.rs`、`omega_pareto_proof.rs` 及关联遗留集成测试 | 早期实验性表面语法词法、繁化与格式器；与冻结后的 P-1 22 词表层语法（零 `@`/`;`/`/*` 禁令）存在词法与产生式分歧，持续保留将造成语义漂移与重复维护。 | `frontend::p1_canonical` 词法/CST/格式化管线 |
| **第二代：`unified_*` 过渡前端家族** | `unified_lexer.rs`、`unified_cst.rs`、`unified_direct_lower.rs` | P-1 零重载拐点最终锁定前引入的过渡期前端实现；其语法树节点与降级逻辑已被统一单主干 HIR 完全吸收。 | `frontend::p1_canonical` + `spine_stage1_cst_hir` |
| **第三代：`legacy_compat` 兼容垫片层** | `legacy_compat.rs`（退役注册表与 `#[deprecated]` 转发垫片） | 曾用于将 `omega_*` / `unified_*` 调用路由至规范前端的过渡桥接层；全仓完成直连迁移后，兼容垫片已无存在必要，物理删除以彻底消除兼容债与死代码路径。 | 全仓直连 `frontend::p1_canonical::P1CanonicalFrontend` |

### 1.3 全仓直连唯一 P-1 规范前端拓扑

物理删除上述全部历史遗留后，编译链路收敛为单一不可旁路的确定性主干（完整 6 阶段规范见 [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md)）：

```text
[.gift 源码 / 多文件工作区]
          |
          v
  frontend::p1_canonical::P1CanonicalFrontend
  (唯一 P-1 零重载 22 词词法 / 0 冲突 LL(1)+Pratt 无损 CST / 直接 HIR 降级)
          |
          v
  spine_driver / spine_workspace_compiler
  (Stage 1..6 单主干: HIR -> THIR/效应/IFC -> MIR/MVS-2A -> Wall 2 GFC1 -> Rust-0 / gift-vm)
```

该拓扑由静态门禁强制保障：词表与产生式以 [`docs/spec/M1_LEXER_PHYSICAL.md`](../spec/M1_LEXER_PHYSICAL.md) 与 [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) 为唯一真源；任何非字符串/注释上下文中的 `@`、`;`、`/*` 词元均在词法阶段确定性拒绝，不允许通过兼容开关回退。

---

## 2. 成熟生态代码轮子复用矩阵与核心自研边界

### 2.1 轮子优先（Wheel-First）与反重复造轮子（Anti-NIH）原则

Gift 工程体系遵循严格的 **轮子优先（Wheel-First）** 架构纪律：

1. **优先复用成熟上游组件**：凡属通用编译基础设施（词法 DFA、无损语法树、增量重计算、LSP 协议、CLI 解析、多跨度诊断渲染、版本求解）、基础系统库（密码学哈希、常量时间原语、CBOR 编解码、定点金融算术、时区时间、线性时间正则）及 Zone C 宿主生态（异步运行时、HTTP/gRPC 传输、TLS、关系型存储、身份认证），**MUST** 复用工业界经过长期生产验证且许可证兼容（MIT / Apache-2.0 / BSD）的 Rust 生态标准 Crate，禁止自行重复实现。
2. **工作区统一版本锁定**：核心外部依赖 **MUST** 在根目录 [`Cargo.toml`](../../Cargo.toml) 的 `[workspace.dependencies]` 中集中声明版本与最小默认特性边界（`default-features = false`），各子 Crate 按需通过 `*.workspace = true` 显式引入，杜绝多版本分裂与隐式特性膨胀。
3. **四层依赖隔离**：复用外部组件不得破坏 Gift 的极小可信计算基（TCB）、`#![forbid(unsafe_code)]` 安全基线、`< 16 KiB` 共享 Wasm 体积红线与三区（Zone A / B / C）物理隔离。

### 2.2 全栈代码轮子复用矩阵（24 个子系统，精确映射根 `Cargo.toml`）

下表覆盖词法、CST、增量图、诊断、LSP、CLI/配置、包求解、密码学、CBOR、定点算术、时区时间、属性测试及 Zone C 异步网络/存储/TLS/认证共 **24 个子系统**，精确映射根目录 [`Cargo.toml`](../../Cargo.toml) 的 `[workspace.dependencies]` 锁定项及配套核心依赖：

| # | 子系统域 | 复用策略 | 根 `Cargo.toml` `[workspace.dependencies]` 映射（或独立 Crate 锁定） | 所属隔离层 | 工程职责与反重复造轮子说明 |
| :-: | :--- | :---: | :--- | :---: | :--- |
| 1 | **确定性词法扫描 DFA** | 薄封装 | `logos = "0.14"` | Tier 2（前端） | 复用成熟确定性 DFA 词法生成能力，与 P-1 22 词状态机及禁令词元规则对齐。 |
| 2 | **Unicode 标识与文本安全** | 纯复用 | `unicode-ident`、`unicode-normalization`、`unicode-bidi`（前端 Crate 锁定） | Tier 2（前端） | 遵循 UAX #31 标识符集合、NFC 归一化与双向控制字符防护，避免手写码点表。 |
| 3 | **无损具体语法树（CST）** | 纯复用 | `rowan = "0.15"` | Tier 2（前端） | 提供红绿无损语法树（保留空白、注释与错误恢复节点），直接支撑格式化与增量重解析。 |
| 4 | **代数文档漂亮打印** | 纯复用 | `pretty`（前端 Crate 锁定） | Tier 2（前端） | 基于 Wadler-Lindig 布局算法实现确定性代码格式化（`giftc fmt`），替代手工缩进拼接。 |
| 5 | **按需增量计算图** | 纯复用 | `salsa = "0.18"` | Tier 2（编译器） | 驱动多文件工作区与 LSP 的按需查询缓存与早期截断（Early Cutoff），与 `Gift18` 等价模型对齐。 |
| 6 | **多跨度编译诊断渲染** | 纯复用 | `miette = "7"` | Tier 2（CLI） | 负责多文件/多跨度源码标注、修复提示与结构化诊断展示，取代自研终端诊断排版器。 |
| 7 | **LSP 协议类型定义** | 纯复用 | `lsp-types = "0.97"` | Tier 2（LSP） | 复用标准 Language Server Protocol 3.17 类型契约，消除手写 JSON Schema 漂移。 |
| 8 | **LSP 传输与消息循环** | 纯复用 | `lsp-server = "0.7"` | Tier 2（LSP） | 复用标准 JSON-RPC 2.0 `stdio` 传输骨架与请求/通知路由。 |
| 9 | **命令行参数解析** | 纯复用 | `clap = "4"` | Tier 2（CLI） | 统一承载 `giftc` 全部子命令解析、参数校验与帮助文档生成。 |
| 10 | **结构化序列化框架** | 纯复用 | `serde = { version = "1", features = ["derive"] }` | Tier 0 / Tier 2 | 全仓统一数据结构序列化契约（IR 快照、`GFC1` 证书与清单结构）。 |
| 11 | **JSON / TOML / YAML 清单编解码** | 纯复用 | `serde_json = "1"`、`toml = "0.8"`（配套 `serde_yaml_ng`） | Tier 2（CLI） | 承载 `gift.toml`、`gift.lock`、SARIF 2.1.0 报告、JSON-RPC 与多语言契约清单读写。 |
| 12 | **包依赖版本求解（PubGrub）** | 纯复用 | `pubgrub = "0.2"` | Tier 2（包管理） | 采用冲突驱动（CDCL）PubGrub 算法执行版本约束求解并输出可读冲突溯源，替代手写回溯求解器。 |
| 13 | **Wall 2 Rust-0 AST 解析** | 纯复用 | `syn`（`gift-verifier` 受限特性：`full`, `parsing`, `visit`） | Tier 0（TCB） | 专供独立核验器 `gift-verifier` 解析 `Rust-0` 产出 AST，严禁引入完整编译前端。 |
| 14 | **工作区内容寻址哈希** | 纯复用 | `blake3 = "1.5"` | Tier 0 / Tier 2 | 承担源码指纹、`GFI1` 缓存键、`gift.lock` 锁哈希与可复现构建证明摘要。 |
| 15 | **Wall 2 标准密码学摘要** | 纯复用 | `sha2 = "0.10"` | Tier 0（TCB） | 承担 Wall 2 证书链、SLSA 产物校验与标准 SHA-256 兼容摘要计算。 |
| 16 | **常量时间比较原语** | 纯复用 | `subtle = "2.6"` | Tier 1 / Tier 3 | 提供编译器优化不可消除的常量时间相等比较与条件选择，支撑 Mode 3 防侧信道语义。 |
| 17 | **规范确定性 CBOR 线编码** | 薄封装 | `ciborium = "0.2"`（嵌入式/Wasm 侧按需对接 `#![no_std]` `minicbor`） | Tier 1 / Tier 3 | 复用成熟 CBOR 编解码器，外包极薄规范键序排序与 `CodecLimits` DoS 上界守卫。 |
| 18 | **精确十进制与定点算术** | 薄封装 | `rust_decimal = "1.36"`（Zone B/C 互操作）+ 零依赖核 `gift-numerics` | Tier 1 / Tier 3 | 宿主金融互操作层复用 `rust_decimal`；核心语义由零外部依赖 `gift-numerics` 实现 `Decimal<S>`、全序 `TotalF64Bits` 与 $\mathbb{Z}^7$ SI 量纲，确保与 Lean 4 `Gift08` 1:1 对齐。 |
| 19 | **时区、日历与时间算术** | 纯复用 | `jiff = "0.1"` | Tier 3（Zone C） | 复用工业级 IANA 时区数据库与 RFC 9557 日历算术，杜绝手写闰秒/夏令时逻辑，同时维持表层禁用模糊 `1d` 字面量不变量。 |
| 20 | **属性测试收缩与模糊驱动** | 纯复用 | `proptest = "1.5"` | Dev / Test | 复用结构化用例收缩（Shrinking）与随机化策略引擎，馈送编译器类型化程序生成器。 |
| 21 | **Zone C 异步运行时** | 纯复用 | `tokio = { version = "1", features = ["rt-multi-thread", "macros", "sync", "time"] }` | Tier 3（Zone C） | 承载异步 I/O 调度、定时器与协作取消；受静态效应行裁剪，不得渗入 Zone A/B 纯计算核。 |
| 22 | **Zone C HTTP / gRPC / TLS 网络传输** | 纯复用 | `reqwest = { version = "0.12", default-features = false, features = ["rustls-tls", "json"] }`、`tonic = "0.12"`、`rustls = "0.23"` | Tier 3（Zone C） | 复用纯 Rust TLS（`rustls`）、HTTP 客户端（`reqwest`）与 gRPC 传输（`tonic`），关闭 OpenSSL 隐式 C 依赖。 |
| 23 | **Zone C 关系型存储驱动** | 纯复用 | `sqlx = { version = "0.8", default-features = false, features = ["runtime-tokio", "postgres"] }` | Tier 3（Zone C） | 复用异步参数化 SQL 执行与连接池，结合 `RelPlan` 行级安全（RLS）策略消除 SQL 注入面。 |
| 24 | **Zone C 身份认证与外部工具链桥接** | 纯复用 | `jsonwebtoken = "9"`（另外部进程池复用 `z3`/`cvc5`/`carcara` 与 `rustc`+`lld`/`mold`） | Tier 3（Zone C） | 复用标准 JWT 签名/声明核验；原生机器码后端复用 `rustc` 与高速链接器，SMT 证明搜索通过独立子进程池严格隔离于 TCB 之外。 |

### 2.3 四层依赖隔离红线（Dependency Quarantine）

为防止生态复用引发 TCB 膨胀或确定性破坏，工作区实施严格的四层单向依赖隔离：

| 隔离层级 | 覆盖 Crate 范围 | 允许引入的外部依赖集合 | 强制禁止项（`MUST NOT`） |
| :--- | :--- | :--- | :--- |
| **Tier 0：Wall 2 极小 TCB** | `gift-kernel-checker`、`gift-verifier` | 仅限 `syn`、`sha2`、`blake3`、`serde`、`serde_json` | 严禁引入 SMT 求解器（`z3`/`cvc5`/`carcara`）、异步运行时（`tokio`）、网络/数据库驱动或 `unsafe` 代码。 |
| **Tier 1：零外部依赖核心层** | `gift-codec`、`gift-numerics`、`gift-security`、`gift-client-wasm` | 零外部依赖（纯 `std` 或 `#![no_std]`） | 严禁环境权威（时钟、随机数、文件系统、网络），确保 `gift-client-wasm` 发布产物 `< 16 KiB`。 |
| **Tier 2：编译器、CLI 与 LSP 工具层** | `gift-v1-frontend`、`gift-cli` | `logos`、`rowan`、`pretty`、`salsa`、`miette`、`lsp-types`、`lsp-server`、`clap`、`pubgrub`、`serde`/`serde_json`/`toml`、`blake3`、Unicode 套件及外部 `z3`/`cvc5`/`carcara` 进程 IPC | 严禁耦合 Zone C 业务宿主运行时，严禁在分析热路径使用随机种子 `HashMap`/`HashSet`。 |
| **Tier 3：Zone C 宿主与效应适配器层** | `gift-ops` 及宿主效应绑定 | `tokio`、`reqwest`、`tonic`、`rustls`、`sqlx`、`jsonwebtoken`、`subtle`、`ciborium`、`rust_decimal`、`jiff` | 必须默认关闭非必要特性（`default-features = false`）并按静态效应行裁剪；所有跨域调用必须通过 Zone C FFI 防火墙。 |

### 2.4 仅自研的五项不可替代核心护城河

在全栈 24 个子系统最大化复用成熟开源轮子的前提下，Gift **严格将自研投入收敛于以下 5 项承载语言独有语义与最小 TCB 的核心组件**，除此之外原则上不立项自研基础库：

1. **P-1 规范前端与单主干静态语义中枢（`gift-v1-frontend`：`p1_canonical` + `spine_stage1..4`）**：承载 `ADR-072` 锁定的 P-1 零重载 22 词 LL(1)+Pratt 语法、Rémy 代数效应行推理、3-Zone（A/B/C）隔离门禁、Mode 3 IFC/TINI 无干涉污点检查与 MVS-2A 无借用错误内存规划。上述语义耦合于 Gift 独有的语言宪法，无通用外部轮子可替代。
2. **Wall 2 独立极小可信核验内核（`gift-kernel-checker` + `gift-verifier`）**：独立于编译器前端与不可信外部求解器之外的失效封闭（Fail-Closed）核验层，验证 `GFC1 v2` 证明 DAG（无条件拒绝 `GfcRule::TrustHole`），并直接复核 `Rust-0` 产出 AST 与四级证据格（`Draft ⊑ Guarded ⊑ Dst ⊑ Proven`）单调性。
3. **确定性加权燃料字节码虚拟机（`gift-vm`）**：提供低延迟开发/测试闭环执行器、受检 `i128` 算术与加权燃料上界（`wcf_upper`）停机保证，并作为三路差分编译（LLVM / Cranelift / `gift-vm`）的独立语义参考预言机。
4. **分布式凭证账本与确定性模拟测试运行时（`gift-runtime-ledger` + Tier 2 DST）**：实现 Belnap 四值态断连不变量（在 `UnknownDisconnect(⊥)` 下严格禁止自动冲正与盲目补偿，仅允许只读探针收敛）、词典序事件优先队列调度、可控故障注入与单命令 `GFTREC01` 轨迹确定性重放。
5. **确定性 `Rust-0` 零分配代码生成器与线协议发射器（`p1_rust0_pass` / `spine_stage6_rust0`）**：将经由 Wall 2 核验的 MIR 降级为无 `unsafe`、无 `#[allow(...)]` 抑制、无 `dyn` 动态分派且满足热路径零堆分配与栈上界红线的规范 `Rust-0` 源码，并同步输出 `GFTSPAN1`/`GFI1`/`GFC1` 双向源码追溯契约。

---

## 3. 形式化证明生态复用矩阵与 Gift 独有定理边界

### 3.1 形式化证明复用原则与离线可复现 TCB 边界

1. **证明复用与反重复构造**：Gift 的机械化验证工程（[`proofs/README.md`](../../proofs/README.md)）严格遵循“上游结论复用、独有边界自证”原则——通用数学基础、标准容器引理、SMT 证书细化与经典编译/并发/分布式验证范式直接引用成熟上游生态或权威文献结论，避免在仓库内重复构造基础数学库或重新验证通用工业后端。
2. **极小公理可信基与离线可复现性（Lean 4.36.0）**：[`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml) 全局强制 `autoImplicit = false`、`relaxedAutoImplicit = false` 与 `warningAsError = true`。全部 **93 个模块（1,790 条机检定理：1,745 条 public + 45 条 private）** 经由 [`proofs/lean4/Audit/AxiomCheck.lean`](../../proofs/lean4/Audit/AxiomCheck.lean) 执行传递公理白名单审计，仅依赖 Lean 4.36.0 校验内核及三项标准公理（`propext`、`Classical.choice`、`Quot.sound`），`sorry`、`admit`、`unsafe`、`partial` 与自定义 `axiom` 计数均为 **0**。可选外部 Lean 4 依赖（`Mathlib4`、`Batteries`、`lean-smt`）在 [`proofs/lean4/lakefile.toml`](../../proofs/lean4/lakefile.toml) 中仅为**默认注释关闭的可选块（optional commented-out blocks，未在默认构建中启用）**，以确保默认核心构建 `Gift` 与 `Audit` 零网络依赖、完全离线可复现。

### 3.2 上游权威形式化证明库与经典验证框架复用矩阵

下表清晰界定 Gift 对 7 个主流形式化验证生态与经典机检成果的复用方式，以及与 Gift 本地证明边界的衔接接口：

| # | 上游证明生态 / 框架 | 生态定位与语言 | 集成方式（对应 `lakefile.toml` / 架构契约） | 直接引用的上游结论或架构范式 | 与 Gift 本地证明/工具链的衔接边界 |
| :-: | :--- | :--- | :---: | :--- | :--- |
| 1 | **`Mathlib4`** | Lean 4 综合数学库 | `lakefile.toml` 可选注释块（默认注释关闭，未启用；`rev = "v4.36.0"`） | `Mathlib.Order.Minimal`、`PartialOrder` / 格理论、有限集合基数与有序域代数基础。 | 支撑多目标帕雷托偏序、$\mathbb{Z}^7$ 量纲群结构与 Shannon 熵下界对照；隔离于独立桥接工作区，不破坏核心 `Gift` 离线构建。 |
| 2 | **`Batteries`** | Lean 4 标准库扩展 | `lakefile.toml` 可选注释块（默认注释关闭，未启用；`rev = "v4.36.0"`） | 通用不可变容器（`Array`、`RBMap`、`ByteArray`）、可判定谓词与标准集合引理。 | 避免在扩展桥接目标中重复编写基础数据结构归纳引理，确保证明工作聚焦于领域不变量。 |
| 3 | **`lean-smt`** | Lean 4 SMT 证明桥接 | `lakefile.toml` 可选注释块（默认注释关闭，未启用；`ufmg-smite/lean-smt`） | 将 `cvc5`/`z3` 产出的外部 Alethe/SMT 证明重构为 Lean 4 内核可检查证明项的策略管线。 | 严格限定于不可信证明搜索与辅助重构侧，不向 Lean 内核或 Wall 2 引入任何外部信任公理。 |
| 4 | **`Carcara`** | Rust 独立 Alethe SMT 证明检查与细化器 | 外部 Wall 2 证书细化前置器（非 Lake 依赖） | Alethe 证书语法解析、多步规则细化与 `lia_generic` 线性整数算术消解。 | 替代自研大型 Alethe 检查器，在进入 Wall 2 极小 `GFC1` 内核前完成外部 SMT 证书细化与预检。 |
| 5 | **CompCert** | Coq 机检验证 C 编译器 | 文献级语义契约与模拟范式复用 | 多遍编译前向/后向语义模拟（Forward/Backward Simulation）与可观测事件迹等价框架。 | `Gift10_CompilerPassSimulation` 与 `Gift45_SsaDominanceAndLivenessPass` 直接沿用其模拟图分解范式；底层机器码生成复用工业后端并通过三路差分编译对冲后端风险。 |
| 6 | **Iris** | Coq 高阶并发分离逻辑框架 | 文献级语义契约与框架规则复用 | 堆局部性框架规则（Frame Rule）、资源代数（RA）与并发不变量协议公理化方法。 | `Gift39_SeparationLogicFrameRule` 与 `Gift03_Mvs2aOwnershipPerceus` 直接对齐其所有权与局部性接口，避免重复建设通用步进索引高阶并发模型。 |
| 7 | **Verdi** | Coq 分布式系统验证框架 | 文献级故障模型与分解范式复用 | 网络故障变换器（丢包、乱序、分区、重启）与 Raft 日志匹配安全性状态机分解范式。 | `Gift30_QuorumConsensusRaftSafety` 与 `Gift42_CapTheoremAndBft3fPlus1Law5` 对齐其故障模型边界；Gift 聚焦于自身 CALM/Escrow/Belnap 断连与 DST 确定性复现证明。 |

### 3.3 Gift 独有的 1,790 条帕雷托与三区边界机检定理边界

在复用上述上游数学基础、证明细化器与经典验证范式的基础上，Gift 本地 Lean 4.36.0 证明套件（完整逐模块清单见 [`proofs/THEOREM_INDEX.md`](../../proofs/THEOREM_INDEX.md)，实时统计见 [`docs/generated/SSOT_METRICS_SNAPSHOT.md`](../generated/SSOT_METRICS_SNAPSHOT.md)）聚焦于 **93 个模块、1,790 条机检定理（1,745 条 `public` + 45 条 `private`，0 `sorry`）** 的独有核心定理：

| 验证域 | 模块数 | 机检定理数（public + private） | Gift 独有核心证明对象（不可由通用上游库替代） | 对应规范与主定理标识 |
| :--- | :---: | :---: | :--- | :--- |
| **Core** | 14 | 327（325 + 2） | $\lambda_{\text{Gift}}$ 核心演算健全性、MVS-2A 非词法借用与 Perceus 复用安全、`core_m0` 双缓冲/Arena 释放、停机/Rice 对角化下界（`Gift41`）及 Perceus × Zone C 联合健全性（`Gift57`）。 | `SPEC-CONST-00`, `SPEC-M1`, `SPEC-M2` |
| **Frontend** | 10 | 273（261 + 12） | 完整 44 产生式 LL(1) 无冲突性、Maranget 模式矩阵完备性、表层繁化保义与无损格式化往返，以及 Hop 1 全链与基于 LL(1)/基底维度下界的全域 $\forall L$ Pareto 最优性（`Gift60`）。 | `SPEC-M1`, `SPEC-M7` (`G-01`–`G-04`) |
| **Semantics** | 13 | 259（239 + 20） | 代数效应行多态与处理器安全、持久化 CPS 崩溃双模拟（**L1 抽象模型**：证明对象为 Lean 抽象转换语义模型，非 Rust 生产运行时机器码级精化）、全序 `TotalF64` 与 $\mathbb{Z}^7$ SI 量纲、Salsa 缓存等价、`gift-vm` 燃料终止性、双向 Schema Lens，以及 Hop 2 基于 Rice/停机下界的全域 $\forall L$ Pareto 最优性（`Gift61`）。 | `SPEC-M3`, `SPEC-M6` (`G-05`–`G-08`) |
| **Distributed** | 9 | 224（219 + 5） | CALM 单调性与多方会话类型、结构化并发协作取消与 DST 确定性复现、Escrow/CRDT 零协调安全、CAP/FLP/$3f+1$ 下界（`Gift42`），以及 Hop 3 基于 CAP/FLP 下界的全域 $\forall L$ Pareto 最优性（`Gift62`）。 | `SPEC-M4` (`G-09`–`G-12`) |
| **Security** | 8 | 121（121 + 0） | Mode 3 信息流控制（IFC/TINI）与恒定时间执行、零 RCE 供应链能力沙箱、Zone C FFI 防火墙、AI 不可信代理 HITL 门禁、Zanzibar ReBAC 与 BLAKE3 Merkle/SLSA 绑定。 | `SPEC-M2`, `SPEC-M5`, `SPEC-M6` |
| **Wall2** | 8 | 176（174 + 2） | 三原语 `GFC1` 证明检查内核、非线性多面体锥与区间证书、MARCO MUS、CHC 不动点、`Rust-0` 证据格单调性与反空洞防伪升，以及 Hop 4 基于双墙 TCB 分离下界的全域 $\forall L$ Pareto 最优性（`Gift63`）。 | `SPEC-M6`, `SPEC-M8` (`G-13`–`G-16`) |
| **Integration** | 9 | 180（180 + 0） | 跨特性正交兼容、端到端全栈保义定理（`Gift48` / `G-17`，**L1 抽象模型**：证明对象为 Lean 端到端抽象模型链，非 Rust 编译器源码级精化）、统一闭环定理（`Gift58` / `G-18`）、无限可行设计空间全域 Pareto 前沿（`Gift59` / `G-20`）与顶层联合主定理 `Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master`（`Gift64`）。 | `SPEC-M1..M8`, `SPEC-CONST-00` (`G-17`, `G-18`, `G-20`) |
| **V1** | 11 | 195（191 + 4） | Gift v1.0 冻结核心演算、三区隔离与 P-1 22 词语法/语义收敛机检定理套件（`Gift.V1.*`）。 | `SPEC-CONST-00`, `ADR-072`, `ADR-074` |
| **Audit 与根聚合模块** | 11（2 Audit + 9 聚合） | 35（35 + 0） | 传递公理白名单审计（`Audit.AxiomCheck`）、黄金向量校验（`Audit.GoldenVectors`）及 `Gift` / 域级根聚合入口模块。 | `Audit.AxiomCheck`, `Audit.GoldenVectors` |
| **合计** | **93** | **1,790（1,745 public + 45 private）** | **全域 $\forall L$ 帕雷托非支配性 + 三区（A/B/C）与 `EB-1..EB-3` 边界 + 双墙 TCB 闭环** | **0 `sorry`，仅依赖 3 项标准公理** |

### 3.4 形式化边界与诚实性声明

1. **无限空间全域量化（$\forall L$）而非有限评分表**：`Gift59`–`Gift64` 的全域帕雷托定理均以选择性控制（Selective Control，即开发者仅声明必要领域意图与不变量，编译器自动推断内存、并发、持久化与证明搜索等机械细节）及四类形式化不可能性下界（LL(1) 预测与正交基底维度、Rice/停机不可判定性、CAP/FLP 不可能性、双墙 TCB 分离）界定可行语言设计空间，在全称量化 $\forall L$ 上证明不存在严格 Pareto 支配者；主定理不依赖任何有限竞品手工评分表。
2. **形式证明、L1 抽象模型边界与实证评估的严格分界**：上述 1,790 条机检定理（1,745 条 `public` + 45 条 `private`）严格证明的是给定形式公理与不可能性下界内的逻辑健全性、可判定边界、三区隔离不变量与多目标前沿非支配性；其中 `Gift48` 端到端全栈保义定理与持久化 CPS 崩溃双模拟均属于 **L1 抽象模型（Abstract Model）** 级机械化证明，而非对 Rust 编译器/运行时源码的机器码级精化验证；涉及人类认知负荷、存量团队工程迁移成本、第三方外部预言机漂移率或大语言模型代码生成通过率等经验性指标，均不属于形式证明的前提或结论，必须通过独立实证基准（如 `Gift-Eval-50` 与生产灰度观测）持续评估。
