# Gift 行星级规模工程与全编译器自动化宪法（`PLANETARY_SCALE_AND_FULL_COMPILER_AUTOMATION`）

- **文档标识**：`GIFT-ARCH-PLANETARY-AUTOMATION-2026` · **Version `v1.0.0`**
- **信息架构定位**：正交四层信息架构中的**工程实现蓝图（`docs/architecture/`）** —— 统一规范 Gift 编译器与工具链在三大纵深工程支柱上的第一性原理、渐近复杂度契约、数据格式与失效封闭不变量：(1) 从 10 LOC 脚本到 10M–100M LOC 行星级 Monorepo 的任意规模工程支持；(2) 基于单一事实源与证明级 IR 变换的“零样板”全编译器自动化；(3) 面向隐私合规、能耗碳排与关键领域因果可解释性的编译期人类价值护栏。
- **遵循标准**：ISO/IEC/IEEE 42010:2022、RFC 2119 / RFC 8174（`MUST`、`MUST NOT`、`SHALL`、`SHOULD`、`MAY`）
- **SSOT 权威交叉索引**：
  - **全语言 50 维机械完备性全景矩阵**：[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md)
  - **Rust 代码质量形式化可判定性与算法边界**：[`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md)
  - **终态 Rust-0 代码生成标准与 9 遍优化管线**：[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
  - **生命周期哲学、运行速度 Pareto 与可弹射架构**：[`LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md`](./LIFETIME_SPEED_PARETO_AND_EJECTABLE_RUST.md)
  - **编译器复杂度、代码生成质量与单一装配根**：[`COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md`](./COMPILER_OPTIMALITY_AND_CODEGEN_QUALITY.md) · [`SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md`](./SINGLE_COMPOSITION_ROOT_AND_PROJECTION_SPEC.md)
  - **单主干编译器架构与 Wall 2 宪法**：[`SINGLE_SPINE_COMPILER_SPEC.md`](./SINGLE_SPINE_COMPILER_SPEC.md) · [`RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md`](../spec/RUST0_SYNTAX_AND_WALL2_CONSTITUTION.md)
  - **关联核心实现底座**：[`p1_fast_build_monorepo.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/fast_build_monorepo.rs) · [`p1_epoch_migration_checker.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/schema/epoch_migration_checker.rs) · [`p1_ifc_ct_guard.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-security/src/ifc_ct_guard.rs)

## 1. 架构总纲：任意规模工程支持与零样板自动化原则

现代软件工程长期面临三类结构性失配：(a) 面向小型脚本设计的语言在跨过 100K–10M LOC 门槛后因全量索引、全局类型重算与菱形依赖失控而崩塌；(b) 面向大型组织的语言往往将大量机械性工作（序列化协议、数据库迁移、API 契约、性能反模式排查、容器与告警配置）转嫁为人工样板代码与易漂移的外部脚手架；(c) 隐私保护、计算能耗与高风险行业决策可解释性长期停留在上线后的事后合规补救，缺乏编译期机械约束。

Gift 坚持**“表层极简正交（+0 新增关键字），底层由编译器承担全部机械复杂度”**的设计宪法，将上述三大工程命题收口为一套确定性、可验证的编译器子系统群（共 9 个职责正交的 `p1_*` 引擎模块），并在全仓范围内强制执行四项通用红线：

1. **零表层语法膨胀（`+0` Keywords）**：本宪法涵盖的所有行星级索引、增量验证、自动合成、安全重构、并行归约、性能静态拦截、零运维清单生成与人类价值护栏，**MUST** 依托现有 P-1 冻结文法、属性元数据与 `gift.toml` 单一装配根驱动，**MUST NOT** 新增任何表层关键字。
2. **逐字节确定性与零非确定性容器**：全部 9 个模块 **MUST NOT** 使用 `HashMap`、`HashSet`、`RandomState`、墙钟时间戳或非确定性浮点归约；内部符号表、依赖图与合成产物遍历 **MUST** 统一采用 `BTreeMap` / `BTreeSet` 或规范词典序稠密数组，确保跨平台与跨并发度输出逐字节一致。
3. **失效封闭（Fail-Closed）**：当增量证书失配、依赖图成环、并行结合律不可证、性能反模式触发或隐私/能耗/可解释性护栏不满足时，对应模块 **MUST** 返回稳定结构化诊断码并阻断不安全产出，**MUST NOT** 静默放行或退化为未核验启发式。
4. **最小可信计算基（TCB）隔离**：自动化合成与重构引擎位于前端/工作区编排层，其生成或改写的全部核心逻辑仍须接受 Stage 5 Wall 2 独立核验器与 Stage 6A 9 遍终态管线（[`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md)）复核，杜绝证明绕过。

## 2. 任意规模工程支持（10 LOC → 100K LOC → 10M–100M LOC）

Gift 拒绝在“轻量脚本模式”与“重型企业级构建系统”之间制造割裂的语义断层。无论代码库处于 10 LOC 单文件原型、100K LOC 领域服务，还是 10M–100M LOC 跨数百支团队的行星级 Monorepo，编译器均遵循同一套增量、分片与内容寻址数学模型，使常驻内存、增量验证时间与依赖解析成本严格受限于当前工作集规模而非全仓总规模。

### 2.1 内存复杂度 $O(\text{active\_working\_set})$：`p1_planetary_scale_index.rs`

传统编译器与语言服务器在打开大型 Monorepo 时，倾向于将全仓 AST/CST 与符号表全量驻留内存，导致内存占用呈 $O(\text{total\_repo\_LOC})$ 线性甚至超线性膨胀。`p1_planetary_scale_index.rs` 通过三层正交机制将常驻内存严格锁定在 $O(\text{active\_working\_set})$：

1. **128 字节固定宽度 `GFI1` 二进制接口桩（Interface Stub）**：
   - 在 [`p1_fast_build_monorepo.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/fast_build_monorepo.rs) 确立的 `GFI1` 4-摘要早截断协议基础上，`p1_planetary_scale_index.rs` 将每个模块的冷态公开接口压缩为严格对齐的 **128 字节定长 `GFI1` 二进制桩**，在不加载模块源码与 CST 的前提下支撑跨模块类型检查、符号跳转与效应核验。
   - **空间上界测算**：即便在 100M LOC 行星级 Monorepo（按均值 200 LOC/模块计，约 $5 \times 10^5$ 个模块）下，全仓 `GFI1` 桩的连续内存占用仅约 $5 \times 10^5 \times 128\text{ B} \approx 64\text{ MiB}$，可由单机工作站轻松常驻。

| 字节偏移 | 长度（B） | 字段标识 | 语义与不变量 |
| :---: | :---: | :--- | :--- |
| `0..4` | 4 | `magic` | 固定魔数 `b"GFI1"`，标识接口桩格式。 |
| `4..6` | 2 | `version` | 格式版本号（大端无符号 `u16`），版本不兼容时失效封闭重建。 |
| `6..8` | 2 | `flags_and_zone` | Zone 分区位掩码（Zone A/B/C）、可见性级别与确定性特征标志。 |
| `8..40` | 32 | `gfi1_interface_hash` | 涵盖公开签名、公开类型、公开效应与公开契约的域分离 SHA-256 摘要。 |
| `40..72` | 32 | `private_body_hash` | 模块私有实现体摘要，与 `gfi1_interface_hash` 物理隔离以支撑早截断。 |
| `72..104` | 32 | `gfc1_contract_root` | 模块级公开 Assume-Guarantee 契约根摘要（对接 `p1_scalable_ag_verifier.rs`）。 |
| `104..112` | 8 | `effect_row_bitset` | 模块对外暴露的规范化效应行位图，支持 $O(1)$ 效应树摇与边界预筛。 |
| `112..120` | 8 | `shard_and_symbol_meta` | 所属分片槽位编号（`u32`）与公开导出符号计数（`u32`）。 |
| `120..128` | 8 | `payload_offset_len` | 按需延迟加载的扩展符号表段在冷索引文件中的偏移与字节长度。 |

2. **按需物化 CST 与确定性 LRU 淘汰**：
   - 无损具体语法树（CST）仅针对当前活跃编辑缓冲区及正在执行深度分析的工作集模块按需解析并缓存；
   - 协同常驻 LSP 内存护栏（[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 维度 `#8`），所有已物化 CST 受显式字节预算与文档数上限约束，超限时依据单调递增的确定性逻辑访问时钟执行 $O(\log W_{\text{active}})$ LRU 淘汰，淘汰后仅保留其 128B `GFI1` 桩，确保长期运行零内存泄漏。
3. **前缀分片索引（Sharded Index）与局部失效**：
   - 全仓模块索引按规范化模块路径（`domain::pkg::module`）经确定性词典边界划分为固定数量的分片（Shard），单次编辑仅失效并重算受影响分片的局部 `BTreeMap` 索引段，避免全局锁争用与全仓重哈希。

### 2.2 验证复杂度 $O(|F|)$：`p1_scalable_ag_verifier.rs`

全程序形式化验证与跨过程数据流分析在大型代码库中常因调用链展开而退化为 $O(|W|^2)$ 甚至指数复杂度，导致开发者在保存文件后等待数分钟。`p1_scalable_ag_verifier.rs` 通过**假设-保证（Assume-Guarantee, AG）组合分解**、**内容寻址 `GFC1` 证书摘要**与 **1-hop 早截断**，将常规编辑的增量验证复杂度严格收敛至单函数体规模 $O(|F|)$：

1. **函数级 Assume-Guarantee 契约边界**：
   - 每个公开函数 $f$ 在验证语义上被封装为三元组 $\langle A_f, G_f, E_f \rangle$（前置假设、后置保证、效应行上界）。验证调用者 $g$ 时，验证器 **MUST NOT** 内联展开被调函数 $f$ 的实现体，而仅引用 $f$ 已核验的公开契约 $\langle A_f, G_f, E_f \rangle$。由此，验证单个函数 $f$ 的计算量严格正比于函数自身 MIR 规模 $|F|$ 与其直接调用签名集合大小，与全仓总代码量 $|W|$ 解耦。
2. **内容寻址 `GFC1` 证明摘要（Content-Addressed Certificate Digest）**：
   - 每次通过 Wall 2 独立核验器验证的函数级证明均生成确定性 `GFC1` 证书摘要：
     $$\text{digest}_{\text{GFC1}}(f) = \text{SHA256}\Big(\text{domain} \parallel \text{hash}(\text{MIR}_f) \parallel \text{hash}(A_f, G_f, E_f) \parallel \bigoplus_{d \in \text{direct\_deps}(f)} \text{gfi1\_interface\_hash}(d)\Big)$$
   - 摘要直接复用本地与 REAPI v2 远程内容寻址缓存（CAS，参见 [`p1_fast_build_monorepo.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/workspace/fast_build_monorepo.rs) 维度 `#40`），在团队成员与 CI 节点间实现零重复证明计算。
3. **1-hop 早截断传播律（1-Hop Early-Cutoff）**：
   - **0-hop 截断（私有体变更）**：若编辑仅修改函数 $f$ 的内部实现体而未改变其公开契约与 `gfi1_interface_hash`，则仅重验 $f$ 自身（$O(|F|)$），全仓其余所有调用方 0 次重验。
   - **1-hop 截断（契约强化或等价重构）**：若上游模块 $m$ 的公开接口桩发生变更，验证调度器仅沿反向依赖边通知 $m$ 的**直接 1-hop 消费方**集合 $\text{Users}_1(m)$。当任一直接消费方 $u \in \text{Users}_1(m)$ 在新契约下重新证成与其原先完全一致的 `gfi1_interface_hash(u)` 与 `gfc1_contract_root(u)` 时，失效传播于 1-hop 边界立即截断，绝不向 2-hop 及更深层下游扩散。

### 2.3 多团队无环治理与 MVS 菱形依赖消解：`p1_monorepo_governance_graph.rs`

在拥有数百个业务域与数千个内部包的超大规模 Monorepo 中，架构腐化的首要诱因是隐式循环依赖、跨团队私有边界越权以及版本解析器的非确定性回溯震荡。`p1_monorepo_governance_graph.rs` 将组织架构边界编码为编译期可机检的有向无环图（DAG）契约：

1. **全局无环包/域治理门禁**：
   - 对全仓包依赖图与业务域分层图执行确定性 Kahn 拓扑排序（词典序最小就绪队列）与 Tarjan 强连通分量（SCC）检测；任一新增边引入跨包或跨业务域环路时，编译器 **MUST** 立即拒绝并输出极小环路证人路径（诊断码 `E-GOV-DEP-CYCLE`）。
   - 结合四级导出可见性晶格（`private` $\prec$ `pkg` $\prec$ `domain` $\prec$ `public`）与声明式团队所有权边界（Owners Manifest），阻断未经域接口授权的内部模块穿透依赖（`E-GOV-VISIBILITY-VIOLATION`）。
2. **最小版本选择（MVS）与菱形依赖确定性消解**：
   - 针对外部与内部版本化依赖的菱形汇聚场景（$A \to B(v_1),\; A \to C(v_2),\; B \to D(\ge 1.2),\; C \to D(\ge 1.5)$），采用 **Minimal Version Selection（MVS）** 确定性算法在半格（Semilattice）上直接取各可达约束的最小上界版本（本例中确定选取 $D@1.5$），以近线性多项式时间完成解析，消除 SAT/回溯求解器在超大规模依赖图中的组合爆炸与“无锁文件漂移”现象。
   - **失效封闭边界**：若同一主版本轨道内的菱形约束出现不兼容声明，或不同主版本导致全局效应孤儿规则冲突（Coherence Conflict），解析器 **MUST** 发射 `E-GOV-MVS-CONFLICT` 并列出冲突最小版本链，严禁静默链接双份不兼容状态机。

### 2.4 任意规模渐近复杂度与资源上界对照矩阵

| 工程规模层级 | 典型代码规模与模块数 | 常驻内存上界 | 单次增量验证复杂度 | 依赖与治理图解析 | 关键承载机制 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| **微型脚本（Tier 0）** | 10–1K LOC（1–5 模块） | $< 16\text{ MiB}$ | $O(|F|)$（亚 10ms） | 单包直通零开销 | 轻量 CST + 零配置直出 |
| **领域服务（Tier 1）** | 10K–100K LOC（50–500 模块） | $O(\text{active\_working\_set})$（$< 64\text{ MiB}$） | $O(|F|)$ + 0/1-hop 截断 | 本地 DAG + MVS | `GFI1` 桩 + 本地 `GFC1` 缓存 |
| **组织工作区（Tier 2）** | 1M–10M LOC（5K–50K 模块） | $O(\text{active\_working\_set})$（桩 $\le 6.4\text{ MiB}$） | $O(|F|)$ + REAPI v2 CAS | 多域可见性 DAG + MVS | 分片索引 + LRU CST 淘汰 |
| **行星级 Monorepo（Tier 3）** | 10M–100M LOC（50K–500K 模块） | $O(\text{active\_working\_set})$（全仓桩 $\le 64\text{ MiB}$） | $O(|F|)$ + 远程 CAS 命中 | 跨团队无环治理 + MVS | 全栈分片 + 1-hop 早截断 |

## 3. 编译器自动做完一切机械工作（零样板原则）

在常规工程实践中，约 60%–80% 的代码变更与缺陷源于围绕核心领域模型反复手写的机械胶水：多协议编解码、数据库建表与迁移脚本、跨仓重构、手写并发归约、低级性能反模式修补以及容器与监控清单维护。Gift 确立**零样板原则（Zero-Boilerplate Principle）**：凡可由类型化领域模型、效应签名与区间不变量在编译期机械推导的工作，**SHALL** 全部收归编译器确定性自动合成与静态拦截。

### 3.1 单一事实源自动合成：`p1_compiler_auto_synthesis.rs`

开发者仅需在 `.gift` 源码中以单一事实源（Single Source of Truth）定义领域 `record`、`enum`、`design` 状态机、`unit` 量纲与区间不变量；`p1_compiler_auto_synthesis.rs` 直接消费经过类型检查与 Wall 2 核验的规范化 Schema IR，确定性同步合成六类下游工程产物，彻底消除“代码、数据库、API 文档与测试模型各写一份”的漂移根源：

| 合成目标 | 派生依据（单一事实源） | 确定性与质量契约 |
| :--- | :--- | :--- |
| **1. 确定性 Codec** | `record` / `enum` 字段序、量纲与区间约束 | 自动生成 `GFCBOR1` 规范二进制与 Canonical JSON 编解码器；解码端自带长度/嵌套深度 DoS 上限与区间不变量复核，零 `unsafe`、零反射。 |
| **2. SQL DDL** | 领域聚合根、主键/唯一索引属性、`ScaledI64` 与 `BoundedStr<N>` | 生成强类型 SQL DDL（`CHECK` 约束直接映射 Gift 区间与非空约束、定点十进制映射精确 `NUMERIC`/`BIGINT` 标度），杜绝应用层与数据库约束脱节。 |
| **3. 零停机迁移脚本** | 相邻 Schema 纪元差异（协同 [`p1_epoch_migration_checker.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-runtime-ledger/src/schema/epoch_migration_checker.rs)） | 自动生成两阶段 **Expand-Contract** 零停机迁移脚本（新增可空/默认值列 → 双写回填 → 切换读路径 → 清理旧列）；若检测到破坏性字段删改或类型收窄且缺失双向透镜，发射 `E-SYNTH-UNSAFE-MIGRATION` 阻断发布。 |
| **4. OpenAPI 3.1 契约** | 公开 HTTP 效应端口、请求/响应类型与错误枚举 | 确定性输出键序规范的 OpenAPI 3.1 JSON/YAML，所有枚举变体、字段最小/最大长度与数值区间自动映射为 JSON Schema 约束。 |
| **5. Protobuf v3 Schema** | 跨服务 RPC 端口与显式稳定字段编号（Field Tag） | 合成带保留编号（`reserved`）防复用保护的 `.proto` 定义，阻断跨版本线缆号碰撞。 |
| **6. 性质测试生成器** | 领域类型结构、Wall 2 区间约束与不变量谓词 | 自动合成满足类型前置条件的确定性 `Arbitrary` / `proptest` 生成器与边界值（最小值、最大值、零点、溢出邻域）缩减策略，直接接入模糊测试与差分预言机。 |

### 3.2 编译器证明级全仓安全重构与死代码清理：`p1_auto_refactor_engine.rs`

传统基于正则表达式或弱语义 IDE 的跨仓重构在面对同名遮蔽、泛型实例化、模式解构与跨包重导出时极易引入静默语义破坏。`p1_auto_refactor_engine.rs` 基于类型化 HIR/MIR、完整 Def-Use 链与 `p1_planetary_scale_index.rs` 提供的分片符号引用图，提供**编译器证明级（Compiler-Proven）**全仓自动化重构与死代码清理：

1. **语义保真重构事务**：支持跨分片精准符号重命名、函数参数增删与借用签名演进、模块拆分与符号迁移。每项重构事务在落盘前 **MUST** 通过三项机械校验：(a) 目标作用域零名称遮蔽与冲突；(b) 全仓调用点类型与效应行保持良构；(c) 对涉及纯度或契约变更的重构，自动触发受影响 1-hop 节点的 `GFC1` 增量复核。
2. **死代码与不可达分支精准清理**：结合全仓可达性分析（从显式声明的二进制入口、导出库 API、`@test`/`@dst` 入口及外部 FFI 锚点出发）与 Maranget 决策树死分支判定，精确识别未引用私有助手、冗余导入与不可达枚举分支，产出最小可审阅补丁（Unified Patch）。
3. **持久化与外部边界安全护栏**：对标注外部导出、`PersistedCps` 持久化历史状态变体或 Zone C FFI 符号的目标，清理引擎 **MUST** 视为活跃根节点予以保留，严禁因局部未调用而误删历史反序列化路径（违规尝试触发 `E-REFACT-PROTECTED-ROOT`）。

### 3.3 Zone A 纯计算确定性自动并行树归约：`p1_auto_parallel_planner.rs`

手写多线程并行循环极易引入数据竞争、非确定性浮点累加误差与死锁。`p1_auto_parallel_planner.rs` 充分利用 Gift 三区隔离中 **Zone A 纯计算核**的静态保证，在不要求开发者编写任何锁或线程原语的前提下，自动规划确定性并行执行：

1. **三项静态准入前提（缺一即失效封闭退回顺序执行）**：
   - **纯度与无共享可变性**：循环体或管道算子 **MUST** 静态落位于 Zone A 纯计算子集（零外部效应、零共享可变状态、零非确定性源）；
   - **代数结合律与幺元证明**：归约算子 $\oplus$ **MUST** 具备已登记或 Wall 2 证成的结合律 $(a \oplus b) \oplus c = a \oplus (b \oplus c)$ 与幺元 $e$（如饱和/无溢出整数加法、定点 `ScaledI64` 守恒求和、`min`/`max`、位运算与受限布尔归约）；
   - **代价阈值门禁**：基于静态迭代下界与循环体指令权重估算并行收益，仅当计算粒度高于确定性分片调度开销阈值时启用并行计划，避免对微小数组产生线程唤醒负优化。
2. **固定拓扑二叉树归约与逐比特确定性**：
   - 并行规划器将输入切片按固定分块大小（Chunk Size，与运行期物理 CPU 核数解耦）切分为叶节点，并按**静态固定的平衡二叉树拓扑**执行自底向上规约；
   - 无论底层工作窃取线程池在运行期以何种时序完成各叶块计算，父节点合并顺序严格固定，从而保证多核并行输出与单线程参考顺序输出**逐比特完全一致**，完整保留确定性仿真（DST）与三路差分预言机的可复现性。

### 3.4 高级架构师级性能缺陷静态拦截：`p1_auto_perf_bug_detector.rs`

线上系统最昂贵的性能事故往往并非微观指令级损耗，而是架构层的算法与 IO 反模式。`p1_auto_perf_bug_detector.rs` 在 MIR 控制流图（CFG）、循环嵌套树（Loop Nest Tree）与效应调用图上执行静态分析，于编译期精准拦截三类高危性能缺陷并输出带精确 `GFTSPAN1` 跨度的诊断与修复建议：

| 缺陷类别 | 静态检测算法（MIR / CFG / 效应图） | 诊断码 | 编译器建议的 1-Step Fix-It 策略 |
| :--- | :--- | :--- | :--- |
| **1. 循环内 N+1 效应查询** | 识别任意自然循环（Natural Loop）及其传递调用闭包子图中，包含依赖循环归纳变量的外部存储或 RPC 读效应（`Db` / `Http` / `Rpc`），且无批量聚合算子包裹。 | `E-PERF-N-PLUS-ONE` | 提示将循环内单条键集合外提为批量查询（`batch_get` / `IN (...)`）并在内存中通过 `BTreeMap` 关联。 |
| **2. 循环内无界堆分配** | 在循环体内检测到未绑定静态上界且逃逸出单次迭代或反复重建的动态容器构造（如 `Vec::new` / 动态字符串拼接 / 无 `with_capacity` 扩容），同时验证其生命周期可安全外提。 | `E-PERF-UNBOUNDED-LOOP-ALLOC` | 建议将缓冲区外提至循环前导块并采用 `clear()` 复用，或降级为 Zone A 定长 `BoundedStr<N>` / 栈数组。 |
| **3. 隐式 $O(N^2)$ 算法退化** | 检测嵌套循环中对同一集合执行线性查找（`.iter().find(` / 嵌套成员判等）、循环内头部删除/切片重拷贝，或未利用有序结构的重复全量扫描。 | `E-PERF-IMPLICIT-QUADRATIC` | 建议预构建 `BTreeMap` / `BTreeSet` / `SmallLinearMap` 索引，或改写为有序归并双指针单遍扫描。 |

> **可判定性诚实声明**：依据 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 第 2 节确立的三层可判定性边界，静态循环边界在一般动态输入规模下不可完备判定。因此，`p1_auto_perf_bug_detector.rs` 对明确静态可证的反模式默认报错阻断；对存在显式微小常量上界（如已知 `N <= 16` 的 `SmallLinearMap`）的合法小循环精确豁免，并允许通过带理由注释的结构化属性 `#[perf_budget(bounded_n = ...)]` 纳入审计追踪，杜绝静默忽略。

### 3.5 零运维 Distroless 容器与 K8s / Prometheus 清单自动合成：`p1_zero_ops_deploy_gen.rs`

将编译期已掌握的二进制特性、效应拓扑与资源上界直接投影为基础设施清单，可消除开发与运维配置脱节导致的权限过度授予、OOMKill 与漏告警。`p1_zero_ops_deploy_gen.rs` 在构建发布产物时确定性同步合成三类基础设施交付物：

1. **最小攻击面 Distroless OCI 镜像清单**：
   - 仅打包静态链接的 Rust-0 发布二进制与必要 CA 根证书包，基底强制采用零 Shell、零包管理器的 Distroless 镜像；
   - 强制非特权固定 UID/GID、只读根文件系统（`readOnlyRootFilesystem: true`）、丢弃全部 Linux Capabilities（`drop: ["ALL"]`），并依据程序可达效应行自动裁剪 `seccomp` 系统调用白名单（例如无网络效应的批处理服务彻底禁绝 `socket`/`connect`）。
2. **Kubernetes 部署与弹性清单**：
   - 自动生成 `Deployment`、`Service`、`NetworkPolicy`（按编译期外部效应端点白名单收口出站规则）与 `PodDisruptionBudget`；
   - 依据 Zone A/B 静态栈帧上界、估算工作集内存与并行规划器核数上限合成合理的 `resources.requests/limits`；自动绑定编译期生成的健康探针（`/healthz`、`/readyz`）与优雅停机 `terminationGracePeriodSeconds`（对齐运行期 `SIGTERM` 排空窗口）。
3. **Prometheus 告警与可观测性规则清单**：
   - 依据公开效应端口、领域错误枚举变体与延迟预算自动合成标准化 Prometheus Recording Rules 与 Alerting Rules（覆盖错误率突增、P99 尾延迟越界、队列背压信用耗尽与 `PersistedCps` 恢复失败），确保服务上线首日即具备零漂移可观测性闭环。

## 4. 编译期人类价值护栏（隐私、能耗与可解释性）：`p1_world_betterment_audit.rs`

工程系统的卓越不仅体现在吞吐、内存与构建速度，更体现在系统对个体隐私权、地球物理能耗边界以及关键公共领域决策透明度的结构性尊重。传统研发流程将隐私合规（如 GDPR）、绿色计算与算法可解释性推迟至上线后的法务抽查与人工审计，成本高昂且极易随代码迭代失效。

`p1_world_betterment_audit.rs` 将三类核心人类价值约束编码为**编译期一等静态护栏**，协同 [`p1_ifc_ct_guard.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-security/src/ifc_ct_guard.rs) 与 Wall 2 独立核验器共同形成不可旁路的机械防线：

### 4.1 隐私保护：PII / GDPR 加密碎纸（Crypto-Shredding）与强制 TTL

1. **静态 PII 污点域与持久化约束**：
   - 所有承载个人可识别信息（`Pii<T>`）的领域字段与数据流在静态信息流格上与普通业务数据严格隔离；
   - 任何将 `Pii<T>` 写入持久化存储、缓存或 `PersistedCps` 快照的代码路径，**MUST** 同时满足两项编译期静态不变量：
     1. **显式有界 TTL**：声明明确的数据保留期上限（`ttl_seconds`），禁止无界永久留存（缺失或超限触发 `E-ETHICS-PII-UNBOUNDED-TTL`）；
     2. **主体级加密碎纸密钥域（Crypto-Shredding Key Domain）**：数据落盘前 **MUST** 经由按数据主体（Subject ID）隔离的密钥封装域加密；当用户行使 GDPR“被遗忘权”时，系统仅需销毁对应主体密钥即可在 $O(1)$ 时间内使全链路主库、备份与历史日志中的关联密文在密码学意义上不可逆失效（未绑定密钥域触发 `E-ETHICS-PII-NO-SHRED-KEY`）。
2. **日志与遥测零泄露守卫**：
   - `p1_world_betterment_audit.rs` 协同 [`p1_ifc_ct_guard.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-security/src/ifc_ct_guard.rs) 静态拦截一切未经显式脱敏/单向哈希净化即流向标准输出、诊断日志、Prometheus 标签或错误字符串的 `Pii<T>` 数据流（`E-ETHICS-PII-LEAK`）。

### 4.2 绿色计算：微焦耳（$\mu\text{J}$）能耗与碳排静态预算

1. **确定性编译期能耗代价模型**：
   - 在 MIR 与效应图上，依据目标架构的保守整数能耗权重表（指令执行、L2/L3 缓存未命中访存、SSD/数据库写放大与外部网络往返），为每个声明了能耗预算的服务入口或周期性作业计算单次调用的最坏/典型静态能耗估算上界（单位：微焦耳 $\mu\text{J}$，全程采用纯整数算术避免浮点非确定性）；
   - 结合 `gift.toml` 中声明的部署区域电网碳强度系数（$\text{gCO}_2\text{e}/\text{kWh}$ 整数毫克标度），同步折算为预期碳排放预算上界。
2. **回归阻断门禁**：
   - 当某次代码变更（如引入额外序列化往返、冗余全表扫描或高频轮询）导致静态微焦耳估算突破声明预算上限时，编译器 **MUST** 发射 `E-ETHICS-ENERGY-BUDGET-EXCEEDED` 并定位能耗增量最大的前 3 个 MIR 基本块或效应调用点，推动开发者在合入前完成算法降耗。

### 4.3 金融、医疗与公共设施：`GFTREC01` 因果可解释追踪

在金融信贷/清结算、临床辅助决策、能源调度与交通控制等直接影响人类生命财产与公共利益的高风险领域，“黑盒拒绝”或“事后无法还原决策因果链”属于不可接受的系统缺陷。

1. **强制 `GFTREC01` 因果追踪契约**：
   - 对标注为高影响决策域（`domain_class ∈ {Finance, Healthcare, PublicInfra}`）的判定函数与状态转移，`p1_world_betterment_audit.rs` 在编译期静态核验其所有对外生效的决策出口（批准、拒绝、限流、告警或物理致动）前，**MUST** 发射一条结构化、确定性编码的 **`GFTREC01`** 因果可解释追踪记录。
2. **`GFTREC01` 记录结构不变量**：
   - 每条 `GFTREC01` 记录采用规范定长头加确定性 `GFCBOR1` 载荷封装，**MUST** 包含：
     - `magic = b"GFTREC01"` 与单调逻辑时间戳（`LogicalMono`）；
     - 脱敏输入特征哈希摘要与决策上下文标识；
     - 命中的精确业务规则编号、分支路径指纹与对应的 `GFC1` 证明证书摘要；
     - 决定本次分支走向的关键阈值与反事实边界距离（如“因负债收入比超过静态规则阈值 $R_{\max}$ 触发拒绝”），确保受影响个体与监管机构可获得确定性、可复算的因果解释。
3. **防优化擦除与失效封闭**：
   - 编译器优化遍（含死代码清理与常量折叠）**MUST NOT** 消除标记为 `GFTREC01` 的因果记录效应；若任一高影响决策出口存在未覆盖的 `GFTREC01` 发射路径，编译期立即触发 `E-ETHICS-TRACE-MISSING` 阻断构建。

## 5. 全链路集成拓扑与统一诊断契约

本宪法定义的 9 个 `p1_*` 核心引擎并非孤立外挂脚本，而是以正交分层的方式嵌入 Gift 单主干编译器、工作区调度器与 CI 门禁流水线中，与 [`RUST0_MASTERPIECE_CODEGEN_STANDARD.md`](./RUST0_MASTERPIECE_CODEGEN_STANDARD.md) 的 Stage 6A 9 遍管线形成端到端闭环：

```text
[任意规模源码工作区: 10 LOC -> 100K LOC -> 10M-100M LOC Monorepo]
         |
         +--> [工作区索引与治理层]
         |      |-- p1_planetary_scale_index.rs    (128B GFI1 桩 + 分片索引 + LRU CST 淘汰)
         |      +-- p1_monorepo_governance_graph.rs (无环 DAG 治理 + 可见性晶格 + MVS 菱形消解)
         |
         +--> [单主干前端与增量验证层 (Stage 1-5)]
         |      |-- p1_scalable_ag_verifier.rs     (O(|F|) Assume-Guarantee + GFC1 摘要 + 1-hop 早截断)
         |      |-- p1_auto_refactor_engine.rs     (证明级全仓安全重构与死代码清理)
         |      |-- p1_auto_perf_bug_detector.rs   (N+1 / 循环无界分配 / 隐式 O(N^2) 静态拦截)
         |      +-- p1_world_betterment_audit.rs   (PII 加密碎纸 & TTL / 微焦耳碳排 / GFTREC01 因果追踪)
         |
         +--> [零样板自动合成与并行规划层 (Stage 5.5 - 6A)]
         |      |-- p1_compiler_auto_synthesis.rs  (Codec / SQL DDL / 零停机迁移 / OpenAPI / Proto / 性质生成器)
         |      |-- p1_auto_parallel_planner.rs    (Zone A 纯计算确定性并行二叉树归约)
         |      +-- Stage 6A 9 遍 Rust-0 管线      (见 RUST0_MASTERPIECE_CODEGEN_STANDARD.md)
         |
         +--> [零运维交付与独立核验层 (Stage 6B / Wall 2)]
                |-- p1_zero_ops_deploy_gen.rs      (Distroless OCI / K8s / NetworkPolicy / Prometheus)
                +-- 独立 gift-verifier Wall 2 复核 (零 unsafe / 逐字节可复现终态交付)
```

### 5.1 统一诊断码与承载模块总表

| 承载模块 | 核心职责域 | 典型稳定诊断码 | 确定性与安全红线 |
| :--- | :--- | :--- | :--- |
| `p1_planetary_scale_index.rs` | 128B `GFI1` 桩、分片索引、LRU CST 淘汰 | `E-IDX-STUB-CORRUPT`、`E-IDX-MEM-BUDGET` | $O(\text{active\_working\_set})$；0 `HashMap`；确定性逻辑时钟 |
| `p1_scalable_ag_verifier.rs` | $O(|F|)$ AG 验证、`GFC1` 摘要、1-hop 截断 | `E-VER-AG-PRECOND`、`E-VER-GFC1-MISMATCH` | 逐函数分解；失效封闭；兼容 REAPI v2 CAS |
| `p1_monorepo_governance_graph.rs` | 无环治理 DAG、可见性晶格、MVS 解析 | `E-GOV-DEP-CYCLE`、`E-GOV-VISIBILITY-VIOLATION`、`E-GOV-MVS-CONFLICT` | Kahn 词典序拓扑；多项式 MVS 半格解析 |
| `p1_compiler_auto_synthesis.rs` | Codec / DDL / 迁移 / OpenAPI / Proto / 性质生成器 | `E-SYNTH-UNSAFE-MIGRATION`、`E-SYNTH-TAG-COLLISION` | 单一事实源；键序规范；逐字节可复现 |
| `p1_auto_refactor_engine.rs` | 证明级全仓重构与死代码清理 | `E-REFACT-SHADOW-CONFLICT`、`E-REFACT-PROTECTED-ROOT` | 语义保真校验；保护导出与 `PersistedCps` 根节点 |
| `p1_auto_parallel_planner.rs` | Zone A 确定性并行树归约 | `E-PAR-NON-ASSOCIATIVE`、`E-PAR-IMPURE-BODY` | 固定二叉树拓扑；并行与顺序逐比特等价 |
| `p1_auto_perf_bug_detector.rs` | N+1、循环无界分配、隐式 $O(N^2)$ 拦截 | `E-PERF-N-PLUS-ONE`、`E-PERF-UNBOUNDED-LOOP-ALLOC`、`E-PERF-IMPLICIT-QUADRATIC` | MIR/CFG/效应图静态分析；附 1-Step Fix-It |
| `p1_zero_ops_deploy_gen.rs` | Distroless 容器、K8s 与 Prometheus 清单 | `E-OPS-UNBOUNDED-EGRESS`、`E-OPS-PROBE-MISSING` | 零 Shell 非 root 只读根；效应白名单裁剪 |
| `p1_world_betterment_audit.rs` | PII 加密碎纸与 TTL、能耗碳排、`GFTREC01` | `E-ETHICS-PII-UNBOUNDED-TTL`、`E-ETHICS-PII-LEAK`、`E-ETHICS-ENERGY-BUDGET-EXCEEDED`、`E-ETHICS-TRACE-MISSING` | 纯整数能耗模型；与 IFC 格联动；禁止优化擦除追踪 |

## 6. 诚实工程边界与静态校验命令

### 6.1 静态编译期能力与动态物理世界边界

严格遵循 [`RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md`](./RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) 确立的可计算性诚实原则，本宪法明确划定静态编译器自动化与外部物理/组织闭环的分工边界：

1. **增量验证与 Rice 定理边界**：`p1_scalable_ag_verifier.rs` 保证验证粒度严格分解至 $O(|F|)$ 与 1-hop 早截断，但单个函数体内部若包含一般非线性整数算术（`QF_NIA`）或复杂循环不变量，仍受有界燃料与超时约束，无法证成时 **MUST** 失效封闭保留运行期检查或要求开发者补充辅助不变量。
2. **静态性能与能耗模型的物理近似性**：`p1_auto_perf_bug_detector.rs` 与 `p1_world_betterment_audit.rs` 的静态复杂度与微焦耳估算属于**确定性代理上界模型**，无法替代真实生产数据分布下的数据库查询计划剖析、真实服务器硬件功率计采样及两段 PGO/BOLT 动态反馈闭环（[`COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md`](./COMPLETE_LANGUAGE_OPTIMALITY_MATRIX.md) 维度 `#28`）。
3. **合规与可解释性的技术—组织协同**：编译期强制 `Pii<T>` TTL、加密碎纸密钥域与 `GFTREC01` 因果追踪可消除绝大部分代码级隐私泄露与黑盒决策缺陷，但密钥托管生命周期（KMS 物理销毁策略）、数据中心实际电网碳强度核算及司法辖区具体合规条款仍需依托组织级治理与外部审计流程共同闭环。

### 6.2 本地静态校验与实机复核命令

在不依赖编译器的轻量环境中，可通过仓库内置纯 Python 静态门禁（[`scripts/check_ssot.py`](https://github.com/sec-platform/gift/blob/4867f6f134e48e906ce32a5ea55dd2839e148ad7/scripts/check_ssot.py)）核验文档链接完整性、禁用词卫生与无本地路径泄漏；在具备完整 Rust 2024 与 Lean 4 工具链的构建机上再执行全工作区实机编译测试：

```bash
# 1. 纯 Python 静态卫生、SSOT 与内部相对链接完整性核验（零外部依赖）
python3 scripts/check_ssot.py

# 2. 具备 Rust 2024 工具链的目标主机全工作区单测与 Clippy 零告警核验
cargo test --workspace --locked
cargo clippy --workspace --all-targets -- -W clippy::pedantic -D warnings
```
