# Gift 全语言 10 维机械完备性与最优性全景矩阵（`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX`）

- **文档标识**：`GIFT-ARCH-COMPLETENESS-MATRIX-2026` · **Version `v1.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 以 10 个正交工程维度刻画 Gift 语言编译器、运行时、安全边界、开发者工具链与生态集成的机械完备性矩阵，并绑定至 CI 静态门禁 **Gate 7**（[`scripts/check_language_completeness_matrix.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_language_completeness_matrix.py)）。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **CI 门禁脚本与工作流**：[`scripts/check_language_completeness_matrix.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_language_completeness_matrix.py) · [`scripts/check_rust0_codegen_quality.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_rust0_codegen_quality.py) · [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) · [`.github/workflows/rust-lean-ci.yml`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/workflows/rust-lean-ci.yml)
  - **工作区依赖清单**：根目录 [`Cargo.toml`](../../Cargo.toml)
  - **关联架构规范**：[`ARCHITECTURE_STANDARD.md`](./ARCHITECTURE_STANDARD.md) · [`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) · [`WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md`](./WHEEL_FIRST_ECOSYSTEM_AND_PROOF_REUSE.md)
  - **冻结语言规范**：[`docs/spec/00_CONSTITUTION_AND_NUMBERS.md`](../spec/00_CONSTITUTION_AND_NUMBERS.md) · [`docs/spec/M2_SYNTAX_CST_FMT.md`](../spec/M2_SYNTAX_CST_FMT.md) · [`docs/spec/M4_SEMANTICS_TYPES_PROOFS.md`](../spec/M4_SEMANTICS_TYPES_PROOFS.md) · [`docs/spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md`](../spec/M5_TOOLCHAIN_CLI_LSP_PARETO.md) · [`docs/spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)

## 1. 矩阵范围与方法论边界

本文档将 Gift 单主干编译器与工具链的工程完备性分解为 **10 个相互正交的验证维度**，覆盖从物理类型表示、控制流与高阶抽象降级、人机协同诊断修复、无损规范排版、可复现构建缓存、跨代状态迁移、信息流与侧信道防护、常驻语言服务器内存上界，到单一装配根、生态轮子锁定与全仓核心模块确定性纪律的完整闭环。

1. **正交性约束**：每一维度对应独立的静态可检不变量与明确的代码承载模块，避免不同子系统的缺陷相互掩盖。
2. **机械可证原则**：全部 10 个维度均由零外部依赖的纯 Python 3.11+ 静态门禁 [`check_language_completeness_matrix.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_language_completeness_matrix.py)（Gate 7）在每次 CI 运行中机械核验；门禁仅采纳源码级确定性检查，不依赖人工抽查或主观评审。
3. **诚实边界声明**：Gate 7 属于静态结构、符号契约与确定性卫生门禁，与 CI 中的 `cargo test --workspace --locked`、Wasm `< 16 KiB` 体积门禁及 Lean 4.36.0 零 `sorry` 核验形成分层互补，静态门禁本身不替代实机编译与形式化定理证明。

## 2. 全语言 10 维完备性全景矩阵

| 维度 | 工程维度名称 | 核心承载模块 | 强制不变量（RFC 2119） | Gate 7 机械核验锚点 |
| :-: | :--- | :--- | :--- | :--- |
| **1** | **全 8 类数据类型最优物理选型** | `p1_type_representation_synth.rs` + [`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs) | 编译器 **MUST** 根据静态位宽、容量上界、量纲与递归结构合成最小内存占用且确定性的物理表示，避免无界堆分配与隐式装箱。 | 校验 `p1_type_representation_synth.rs` 存在且暴露公共选型接口，且 [`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs) 覆盖 `BoundedStr`、`ScaledI64`、`SmallLinearMap` 与 `Box<`。 |
| **2** | **迭代器融合与闭包最小捕获** | `p1_closure_and_iter_fusion.rs` | 管道与集合遍历 **MUST** 在 MIR/降级阶段执行流式融合以消除中间堆集合，闭包捕获集合 **MUST** 收敛至实际读取/变异的最小自由变量子集。 | 校验 `p1_closure_and_iter_fusion.rs` 存在、暴露公共 API，并同时具备闭包捕获分析与迭代器融合实现。 |
| **3** | **统一诊断与 AI 1 步 Fix-It** | `p1_diagnostic_repair_engine.rs` | 所有编译期错误 **MUST** 映射至规范前缀错误码并附带精确跨度与机器可直接应用的最小单步修复补丁（1-Step Fix-It）。 | 校验 `p1_diagnostic_repair_engine.rs` 存在、暴露公共 API，并覆盖统一诊断码与单步 Fix-It 修复引擎。 |
| **4** | **无损规范格式化与幂等性** | `p1_canonical_formatter.rs` | 规范格式化器 **MUST** 保持注释与语法语义零丢失，并满足严格幂等律 $\text{fmt}(\text{fmt}(s)) = \text{fmt}(s)$。 | 校验 `p1_canonical_formatter.rs` 存在、暴露公共 API，并覆盖无损规范排版与幂等性不变量。 |
| **5** | **排列无关可复现构建缓存** | `repro_build_cache.rs` | 构建缓存键与产出摘要 **MUST** 对输入文件遍历顺序、环境时间戳及主机路径无关，满足排列无关的逐字节可复现性。 | 校验 `repro_build_cache.rs` 存在、暴露公共 API，并覆盖规范排序哈希摘要与缓存键计算。 |
| **6** | **跨代 Schema 与 `PersistedCps` 迁移检查** | `p1_epoch_migration_checker.rs` | 跨代数据结构演进与持久化续延（`PersistedCps`）恢复 **MUST** 经静态兼容性与双向透镜检查，阻断破坏性状态反序列化。 | 校验 `p1_epoch_migration_checker.rs` 存在、暴露公共 API，并覆盖 `PersistedCps` 与跨代 Schema 迁移核验。 |
| **7** | **IFC 污点格与常量时间防侧信道** | `p1_ifc_ct_guard.rs` | 秘密域数据 **MUST NOT** 未经显式降密流向公开汇点，且秘密条件分支与比较 **MUST** 强制路由至常量时间原语以防时序侧信道。 | 校验 `p1_ifc_ct_guard.rs` 存在、暴露公共 API，并覆盖 IFC 污点格传播与常量时间侧信道守卫。 |
| **8** | **常驻 LSP 联想与有界内存** | [`crates/gift-cli/src/lsp/server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs) | 常驻语言服务器 **MUST** 在不完整输入下提供确定性代码补全，并通过显式消息体上限、修订历史上限与 LRU 淘汰将常驻内存严格封顶。 | 校验 `IncrementalLspDb`、`MAX_OPEN_DOCUMENTS`、`MAX_REVISION_HISTORY`、`MAX_LSP_MESSAGE_BYTES`、`evict_lru_if_needed`、`complete_at_position` 及零 `HashMap`/`HashSet`。 |
| **9** | **单一装配根 + 21/21 SOTA 轮子 + 24 图零漂移投影** | [`composition_root_gen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/composition_root_gen/mod.rs)、[`Cargo.toml`](../../Cargo.toml)、[`graph_projector.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/graph_projector.rs)、[`p1_diagram_bridge.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/diagram_bridge.rs) | 工作区依赖与端口装配 **MUST** 收口于 `gift.toml` 单一装配根，根目录锁定全部 21 项 `sota-wheels` 依赖，且 P-1 IR **MUST** 零漂移投影为全部 24 种工程图。 | 校验 `GiftManifest`/`ONE_BEST_DEFAULT_WHEELS`/`verify_port_coherence`/`generate_hidden_cargo_workspace`、根 `Cargo.toml` 21/21 轮子、`project_all_engineering_graphs` 24 图不变量与 P-1 桥接。 |
| **10** | **7 项新增核心模块确定性与规范可追溯性** | 维度 1–7 全部 7 个新增 Rust 源文件 | 全部新增核心编译器/工具链 Rust 模块 **MUST** 杜绝非确定性哈希容器与线性查找退化，且 **MUST** 100% 绑定规范追溯头。 | 校验全部 7 个文件均满足 0 `HashMap`、0 `HashSet`、0 `.iter().find(` 且 100% 包含 `// @spec(`。 |

## 3. 各维度技术契约与细化说明

### 3.1 维度 1：全 8 类数据类型最优物理选型

为在 `#![forbid(unsafe_code)]` 安全子集内兼顾 Zone A 零堆分配约束与通用系统表达力，物理表示合成器（`p1_type_representation_synth.rs`）与 Rust-0 发射器（[`p1_rust0_pass.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/rust0_pass/mod.rs)）对语言中的 8 类数据类型执行静态最优布局选型：

1. **有界整数与位宽缩窄标量**：依据 Wall 2 静态区间证书选择最小对齐原语位宽（`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`）。
2. **物理与金融量纲新类型（`unit`）**：统一降级为 `#[repr(transparent)]` 单字段零开销包装结构体，保持与底层标量完全一致的寄存器 ABI。
3. **定点十进制数值（`Dec`）**：采用无浮点舍入误差的缩放整数表示 `ScaledI64`，保证金融计算在跨平台架构下逐位一致。
4. **有界短字符串**：对静态长度上界已知的字符串采用栈内联定长表示 `BoundedStr`，消除热路径 `String` 堆分配。
5. **小容量确定性键值映射**：对元素上界可控的小型关联集合选用连续数组扫描的 `SmallLinearMap`，提升缓存局部性并保持确定性顺序；大容量有序集合降级为 `BTreeMap`。
6. **值记录（`record`）与状态机（`design`）**：按字段自然对齐降序重排以消除内部填充空洞，状态机结构体附加 `#[repr(C)]` 与 `#[repr(align(64))]`。
7. **封闭代数和类型（`enum`）**：采用最小判别式标签与空位优化（Niche Optimization）布局，配合 Maranget 决策树实现无回溯分支。
8. **递归代数类型**：仅对构成类型大小环路的自引用字段自动插入最小间接层 `Box<T>`，避免开发者在源码层手工标注指针包装。

### 3.2 维度 2：迭代器融合与闭包最小捕获

1. **流式迭代器融合**：`p1_closure_and_iter_fusion.rs` 将链式 `map`、`filter`、`fold` 等集合管道在 MIR 阶段融合为单遍循环状态机，避免在管道中间分配临时 `Vec`，使内存占用从 $O(k \cdot N)$ 降至 $O(1)$ 额外空间。
2. **闭包最小自由变量捕获**：按实际读写路径精确推导闭包捕获集合，对只读标量优先按值复制，对只读大对象优先不可变借用，避免捕获整个外层结构体导致多余的生命周期冲突与拷贝开销。

### 3.3 维度 3：统一诊断与 AI 1 步 Fix-It

`p1_diagnostic_repair_engine.rs` 将词法、语法、类型、效应、借用与验证阶段的错误统一收口至单一结构化诊断模型：每条诊断携带稳定错误码、精确字节跨度（`GFTSPAN1`）、极小冲突原因摘要以及可直接应用且保证不破坏词法结构的单步文本编辑建议（1-Step Fix-It），同时服务人类终端阅读与自动化代码代理的单轮自愈。

### 3.4 维度 4：无损规范格式化与幂等性

`p1_canonical_formatter.rs` 基于无损具体语法树（CST）与注释保留机制输出唯一规范文本形式，消除团队风格分歧并保证任意合法源码经一次规范化后再次格式化保持逐字节不变（$\text{fmt}(\text{fmt}(s)) = \text{fmt}(s)$）。

### 3.5 维度 5：排列无关可复现构建缓存

`repro_build_cache.rs` 对模块依赖图、编译选项与源码单元按规范词典序归一化后计算内容寻址密码学摘要，剥离文件系统遍历顺序、主机绝对路径与墙钟时间戳等非确定性熵源，确保相同输入集合在任意排列顺序下命中同一缓存键并产出逐字节一致的构建结果。

### 3.6 维度 6：跨代 Schema 与 `PersistedCps` 迁移检查

`p1_epoch_migration_checker.rs` 针对长生命周期工作流与持久化续延快照（`PersistedCps`）在编译期核验相邻 Schema 纪元（Epoch）之间的字段增删、类型变窄与状态标签演化，确保历史在途续延记录在系统升级后具备确定性的迁移路径，阻断静默数据截断或反序列化崩溃。

### 3.7 维度 7：IFC 污点格与常量时间防侧信道

`p1_ifc_ct_guard.rs` 在静态信息流控制（IFC）格上追踪 `Untrusted<T>` 入站污点与 `Secret<T>` 机密标签：外部不可信输入未经显式净化器验证禁止进入核心计算域；机密数据禁止作为普通条件分支判定条件或数组下标，其等价比较与条件选择强制路由至常量时间原语（后端绑定 `subtle`），消除基于执行时间的侧信道泄露。

### 3.8 维度 8：常驻 LSP 联想与有界内存

[`crates/gift-cli/src/lsp/server.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-cli/src/lsp/server/mod.rs) 中的 `IncrementalLspDb` 在常驻编辑会话中提供上下文感知的确定性补全（`complete_at_position`），并通过三项硬上界保证长时间运行无内存泄露：
- 单条 JSON-RPC 消息体上限：`MAX_LSP_MESSAGE_BYTES`（16 MiB）；
- 单文档修订历史快照上限：`MAX_REVISION_HISTORY`（64 条）；
- 同时驻留文档上限：`MAX_OPEN_DOCUMENTS`（512 份），超限时通过 `evict_lru_if_needed` 按确定性逻辑访问时钟执行 $O(\log N)$ LRU 淘汰。

### 3.9 维度 9：单一装配根、21/21 SOTA 轮子与 24 图零漂移投影

本维度将全仓架构收口与生态复用绑定为三项联合不变量（详细规范见 [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md) 与 [`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md)）：
1. **单一装配根**：[`composition_root_gen.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-ops/src/composition_root_gen/mod.rs) 通过 `GiftManifest`、`ONE_BEST_DEFAULT_WHEELS`（34 项能力域）、`verify_port_coherence` 与 `generate_hidden_cargo_workspace` 实现单一清单装配与编译期 Coherence 唯一性校验。
2. **21/21 SOTA 轮子锁定**：根目录 [`Cargo.toml`](../../Cargo.toml) `[workspace.dependencies]` 完整锁定全部 21 项 `sota-wheels` 生态依赖（`logos`、`rowan`、`salsa`、`lsp-server`、`lsp-types`、`miette`、`clap`、`toml`、`pubgrub`、`blake3`、`subtle`、`ciborium`、`rust_decimal`、`jiff`、`tokio`、`reqwest`、`tonic`、`sqlx`、`rustls`、`jsonwebtoken`、`proptest`）。
3. **24 图零漂移投影**：[`graph_projector.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/graph_projector.rs)（`project_all_engineering_graphs`）与 [`p1_diagram_bridge.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/diagrams/diagram_bridge.rs) 直接从 P-1 语义 IR 投影生成全部 24 种工程视图，杜绝手绘文档图与代码实现脱节。

### 3.10 维度 10：核心模块确定性、复杂度与规范追溯纪律

为确保新增核心模块与现有 11-Crate 主干保持同等确定性与复杂度标准，Gate 7 对维度 1–7 对应的全部 7 个核心 Rust 文件施加三条统一红线：
1. **零非确定性哈希容器**：注释与字符串外 0 处 `HashMap` 与 `HashSet`，统一采用 `BTreeMap`/`BTreeSet` 或稠密句柄索引数组。
2. **零隐式线性扫描退化**：注释与字符串外 0 处 `.iter().find(`，防止符号表与 IR 查表退化为 $O(N^2)$。
3. **100% 规范可追溯**：每个核心模块均须包含 `// @spec(...)` 规范绑定注释，纳入 [`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py) 全仓追溯检查。

## 4. CI 门禁接入与本地校验命令

Gate 7 已接入 GitHub Actions 工作流 [`.github/workflows/rust-lean-ci.yml`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/.github/workflows/rust-lean-ci.yml) 的 `ssot-and-p1-static-gates` 阶段（位于 Gate 6 [`check_rust0_codegen_quality.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_rust0_codegen_quality.py) 之后），在进入耗时的 Rust 工作区编译与 Lean 4 证明核验之前快速阻断任意维度的结构缺失或确定性退化。

本地复核命令（零外部依赖，仅需 Python 3.11+）：

```bash
# 运行 Gate 7 全语言 10 维机械完备性门禁（人类可读输出）
python3 scripts/check_language_completeness_matrix.py

# 输出机读 JSON 报告
python3 scripts/check_language_completeness_matrix.py --json

# 联动运行全仓 SSOT 与链接完整性检查
python3 scripts/check_ssot.py
```


## 5. Wave Z 扩展：全生命周期 40 维正交完备性矩阵（#11–#50，合计 50 维，Gate 8）

在 Gate 7 已封板的 10 个核心维度之上，Wave Z 以 **+0 新增表层关键字** 在 [`crates/gift-v1-frontend/src/`](https://github.com/sec-platform/gift/tree/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src) 落地 10 组共 40 个正交工程维度（`#11`–`#50`），由 **Gate 8**（[`scripts/check_50dim_completeness_matrix.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_50dim_completeness_matrix.py)）执行静态门禁核验，并与 [`PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md`](../spec/PQC_AND_SUPPLY_CHAIN_SLSA_CONTRACT.md) 保持双向一致。

| 组别 | 覆盖维度 | 核心承载模块 | 关键 Pareto 能力闭环（+0 关键字） |
| :-: | :--- | :--- | :--- |
| **1** | **#11–#14** 并发、取消、背压与锁序 | [`p1_structured_concurrency.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/structured_concurrency.rs) | 逆序不可屏蔽异步释放终结态、拉取式线性信用背压、静态锁偏序环路拦截（`E-CONC-LOCK-ORDER-CYCLE`）、`gift.toml` 零成本调度器切换（Tokio / DST / Embassy）。 |
| **2** | **#15–#18** 缓存行、SoA 与零拷贝 DMA | [`p1_cache_soa_dma_layout.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/opt/cache_soa_dma_layout.rs) | 128B `CachePadded` 与冷热字段拆分、循环投影自动 SoA 降级、线性 `OwnedBuf` DMA/`io_uring` 所有权防取消 UAF、ELF `.stack_sizes` 16 KiB 核验与 Zone B 大结构体自动装箱。 |
| **3** | **#19–#22** 类型系统深水区 | [`p1_deep_type_system.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/spine/passes/deep_type_system.rs) | 单态化配额与同宽指针共享（`E-TYPE-POLY-REC`）、递归 ADT SCC 检测（Zone A 禁环改索引 / Zone B 环边自动装箱）、零关键字幻影 ZST 仿射 Typestate、型变不动点推导与跨包 RFC-2451 孤儿检查。 |
| **4** | **#23–#26** 弹性容错、熔断与优雅停机 | [`p1_resilience_runtime.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/resilience_runtime.rs) | `L0` 非幂等静态禁重试（`E-REC-RETRY-NON-IDEMPOTENT`）+ Full-Jitter 重试预算、三态熔断/信号量舱壁/CoDel 过载卸载、死信毒丸隔离（DLT）、OS `SIGTERM`/`SIGINT` `/readyz` 503 排空。 |
| **5** | **#27–#30** 调试、PGO 与可观测性 | [`p1_debug_pgo_observability.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/debug_pgo_observability.rs) | `GFTSPAN1` → DWARF `.debug_line` 与薄 DAP 代理、火焰图符号还原与两段 PGO/BOLT 管线、指标高基数静态拦截（`E-OBS-UNBOUNDED-CARDINALITY`）、W3C 24B `TraceContext` 跨 `PersistedCps`/`GSP2` 自动透传。 |
| **6** | **#31–#34** 供应链安全、零 RCE 与 PQC | [`p1_supply_chain_pqc.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/analysis/security/supply_chain_pqc.rs) | 逐依赖效应预算沙箱、零 RCE 离线隔离构建审计、SLSA L3/L4 DSSE 溯源信封与 CycloneDX SBOM、密码敏捷 `AlgId` 信封与 ML-KEM-768/ML-DSA-65 混合后量子套件。 |
| **7** | **#35–#38** 跨语言互操作与存量迁移 | [`p1_interop_lifter_shadow.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/lifter/interop_lifter_shadow.rs) | `giftc lift` 存量 Rust/SQL/OpenAPI/Protobuf 反升骨架、脱敏 `GFTREC01` 影子双跑比对与切流凭证、C `.h` 与版本化 WIT 单调加性 ABI 门禁、跨语言零 unwind `FfiErrorCode` 防火墙。 |
| **8** | **#39–#42** 极速编链与百万行 Monorepo | [`p1_fast_build_monorepo.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/fast_build_monorepo.rs) | `<50ms` 开发态 Cranelift + `mold`/`lld` + ABI-keyed sysroot 配置、LPT 并行前端与 REAPI v2 远程 CAS、按效应行裁剪依赖轮子与原生体积门禁、按包 `.rlib` 与 `GFI1` 接口桩早截断。 |
| **9** | **#43–#46** 变异测试、三路差分与混沌 | [`p1_mutation_diff_jepsen.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/fuzzers/harness/mutation_diff_jepsen.rs) | TCB 定向变异门禁（`>=85%` 杀死率）、确定性 `ddmin` 反例缩减与回归种子库、VM/`rustc -O3`/`wasm32` 三路逐比特差分预言机、Jepsen 非对称分区/负向时钟跳变与线性一致性核验。 |
| **10** | **#47–#50** 20 年演化、文档测试与 Unicode | [`p1_evolution_doctest_unicode.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/frontend/evolution_doctest_unicode.rs) | 多代无损 CST 幂等自动迁移（`giftc fix-edition`）、可执行文档测试提取（`giftc test-doc`）、Unicode 16 NFC/Bidi 词法守卫 + 零 ReDoS 线性 DFA 正则 + 显式 IANA `tzdb`、API 日落门禁与 AI 按需符号骨架摘要（`giftc ai-skeleton`）。 |
