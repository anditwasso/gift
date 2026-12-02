> **语言**: [English](../../../../guides/POLYGLOT_MIGRATION.md) | **简体中文**

# 多语言迁移与渐进式互操作指南（`v0.2.0`）

> **精炼现行指南** — 整合了跨生态语义/架构等价对照（`ROSETTA_STONE_MIGRATION_GUIDE`）、绞杀者模式（Strangler Fig）渐进落地流程（`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK`），以及诚实的语义提升边界（`SEMANTIC_LIFTER_BOUNDARY_SPEC`）。关于 21 关键字词法与禁止词元表，请参阅 [`AUTHORING_IDIOMATIC_GIFT.md`](AUTHORING_IDIOMATIC_GIFT.md)。

## 1. 语义与架构等价对照（`Rust` / `Go` / `TS` / `Python` -> Gift）

| 架构关注点 | Rust | Go | TypeScript / Python | Gift Clean Spec v1.0 架构 |
| :--- | :--- | :--- | :--- | :--- |
| **所有权与可变性** | 借用生命周期 `'a`、`let mut`、显式 `.clone()` | 垃圾回收引用、别名指针 | 可变 GC 对象 | 无 `'a` 的可变值语义（**MVS-2A**）；编译器自动推导借用与末次使用移动（`bind` 不可变；显式 `<-` 状态转移）。 |
| **错误与外部故障恢复** | `Result<T, E>`、`?`、`panic!` | `(T, error)`、`if err != nil` | 异常（`throw`、`try`/`catch`） | 领域层 `Result<T, E>`、`?` / `check`，叠加结构化外部 `Outcome4` 四态结果模型（`Ok`、`Fail`、`Cancel`、`Halt`），明确区分可重试故障与歧义故障。 |
| **宿主效应与能力** | Trait / `dyn Port` / 环境 std 调用 | 隐式接口 / 环境 std 调用 | `interface` / `Protocol` / 环境运行时 | 显式 `port` 边界声明 + 默认拒绝的 CLI `CapabilityGate`（`--allow-{net,fs,clock,env,ai}`）。 |
| **量纲单位与确定性** | 手写 newtype | 包装类型 / IEEE `float64` | 动态 `number` / `Decimal` | 名义 `unit` 量纲与受检算术。[Rust-0 证据契约](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) 描述了区间分析与发射边界。 |
| **模式演进与绑定** | Serde 属性 / protobuf 文件 | 结构体标签 / protobuf | 运行时 JSON / `.pyi` 漂移 | 按[线协议规范](../../../../../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)在契约边界声明线协议标签；通过 `bindgen` 生成宿主声明；`giftc pkg lock` 记录清单哈希。 |

## 2. 渐进式绞杀者（Strangler Fig）迁移工作流

切勿一次性重写仍在运转的遗留仓库。应抽取单一纯领域切片（计费不变量、状态机、解析器内核或常量时间校验器）并渐进迁移：

1. **界定边界切片**：将该切片建模为带有 `#N` 兼容 `type` 记录与显式 `port` 边界的 Zone A/B `.gift` 模块（`examples/v1_showcase/01_payment_ledger.gift`、`03_outcome4_async.gift`）。
2. **生成并验证边界声明。**
   - 通过 `giftc bindgen --lang <rust|ts|python|wit> <slice.gift> -o <out>` 发射宿主绑定。
   - 使用现行的[线协议与绑定入口](../../../../../contracts/README.md)。在应用边界定义 HTTP 与 RPC 模式，并使用其真实消费者进行测试。
   - 可选弹出 Rust 2024 crate 工作区（`giftc eject <slice.gift> -o <dir>`），以便 Rust 消费者直接集成其领域 crate。
3. **验证接缝与迁移后的行为。**
   - 使用 `giftc compat-check <baseline.gift> <candidate.gift>` 检查公共函数的存在性、参数数量与返回类型；并使用接缝专用测试夹具验证线协议标签、编码载荷与旧版模式兼容性。
   - 在相同的固定输入上运行新旧两套系统并对比可观测结果。使用 `giftc build <slice.gift> --verify-diff` 单独核验优化前后的 `UpqVm` 行为一致性。

### 影子对比与流量切换

面对不受信任的源码时，应从固定版本的只读检出或归档包开始。对条目数、解压体积与扫描范围设置上限（参考准入上限：目录深度 `<= 32`、单文件 `<= 4 MiB`、总计 `<= 256 MiB`、总文件数 `<= 50,000`）。拒绝逃逸根目录的路径以及可能改变读取目标的链接或重解析点条目。源码准入阶段不得执行项目脚本；如需运行遗留预言机，必须使用单独审批的执行环境。

定义带有稳定用例 ID 与有序步骤的非空用例集。固定源码修订版、回放输入、随机种子、时钟、外部应答与故障调度表。在边界处对比返回值、外部可见效应与恢复行为。将预期的静态拒绝与遗留运行时故障或有意语义差异分开记录。使用精确输出夹具验证兼容性，并在独立指标下报告覆盖率、未决空洞与复杂度。

切换流量前，必须在线协议接缝处验证真实消费者，涵盖新旧模式兼容、预期拒绝以及故障后回放。保留可逆灰度金丝雀与书面回滚条件。为每项未决语义决策追踪其 ID、归属边界以及解除该未决项所需的证据。原有的 `compare-repo`、`LIFT-HOLE` 标记与 `gift-lift.lock.json` 报告契约可在[退役清单](../../../../archive/README.md#retired-file-inventory)中检索。

## 3. 语义边界与证据

受莱斯定理（Rice's theorem）与规范—意图鸿沟（Spec–Intent Gap，参见 [`VERIFICATION_AND_PROOF_MATRIX.md`](../concepts/VERIFICATION_AND_PROOF_MATRIX.md)）制约，**将任意遗留仓库完全无损地自动反编译为 Zone A 证明在理论上是不可能的**：

| 决策路径 | 需保留的信息 | 所需证据 |
| --- | --- | --- |
| 提升纯领域逻辑 | 值语义、数值行为与显式编写的不变量 | 在边界输入上对比行为，并解除所声明的全部证明义务。 |
| 仅翻译结构切片 | 源码形态、稳定标识与显式未决假设 | 追踪翻译后的形态，并记录带类型空洞及其证据边界。 |
| 保留宿主接缝 | 反射、动态分派、外部资源、外部指针与 ABI 契约 | 在 `port` 处声明能力，并跨接缝测试资源清理、超时、畸形值与类型化失败。 |

差分对比是适用于上述全部三种决策的证据方法。在准入阶段，必须计入宏与构建期展开、动态分派与反射、异常清理路径、浮点边界情况、原生 ABI 与未定义行为假设。为每项未决决策保留稳定标识及其证据输入（包括源符号、修订版、源码跨度与原因），并以源码摘要标识该证据快照。

重新同步时，按受影响符号逐一对比上次签收的上游版本、新上游版本与当前本地译本。仅上游变更时需重新翻译并补充新证据；仅本地变更时须保持其影响范围可见；并发变更时须显式消解冲突，并使受影响符号的旧等价结论失效。未决决策、有限影子对比与已证纯关系承载不同层级的证据，凡是所依赖行为的必要证据尚未结案的切换一律拒绝。

历史提升器设计曾使用 Tier 0 表示带证明的精确纯提升、Tier 1 表示带类型空洞的近似翻译、Tier 2 表示有限影子一致性、Tier 3 表示位于 Zone C 接缝处的永久不透明隔离。这些标签仅描述原始设计，其确切来源载于[退役清单](../../../../archive/README.md#retired-file-inventory)。

### 零静默丢弃的各语言高危构造与 Clean Spec 迁移红线

切勿静默丢弃、削弱或启发式猜测不可证明或不安全源语义的不变量。必须将其永久隔离在 Zone C `port` 接缝之后，或发射显式 `decide("reason")` 类型空洞（`E-ZONE-BOUNDARY`、`E-SYN-NO-UNSAFE`）：

| 源生态 | 高危构造（绝不静默丢弃） | 强制 Gift 处置方式 |
| :--- | :--- | :--- |
| **Rust 源码** | 未展开的 `macro_rules!` / 过程宏、HRTB `for<'a>`、`unsafe`、裸指针、`Pin`、`UnsafeCell`、`extern "C"` | 将 `unsafe`/`extern "C"`/FFI 隔离在 Zone C `port` 后；对未展开或不可判定的纯逻辑发射 `decide("...")`。 |
| **Go 源码** | `reflect`、`any` / 动态类型断言、`defer`/`panic`/`recover`、隐式 `init()` 顺序、`goroutine`+`cgo` | 将并发协调路由至 Zone B `port` + `Outcome4`；将 `unsafe.Pointer`/`cgo` 隔离至 Zone C；对反射/非局部 panic 标注 `decide("...")`。 |
| **TypeScript 源码** | `any`、未受检的 `as unknown as T` 强转、IEEE-754 `NaN`/`-0`、`eval`、`Proxy`/`Reflect`、N-API 插件 | 将精确十进制数转换为 `Decimal<S>`；将 `eval`/宿主插件隔离在 Zone C `port` 后；在无类型分支处发射 `decide("...")`。 |
| **Python 源码** | 无类型动态分派、可变默认参数、用异常做控制流、`*args`/`**kwargs`、`ctypes`/`cffi` | 将 FFI/元类/动态导入隔离至 Zone C；将控制流异常改写为显式 `Outcome4` / `check ... else`。 |
| **C / C++ 源码** | 预处理器词元粘贴、模板元编程、指针算术、严格别名 / 有符号溢出 UB、`setjmp`/`longjmp`、位域 ABI | 将原始内存、指针算术与 C ABI 接缝隔离在 Zone C `port` 后；在 Zone A/B 中显式界定整数算术范围。 |

迁移过程中须执行四项 Clean Spec v1.0 硬性改写（参见 [`AUTHORING_IDIOMATIC_GIFT.md`](AUTHORING_IDIOMATIC_GIFT.md)）：

1. **Zone A/B 禁止二进制浮点**：将 `0.1` 类十进制假设转换为带显式舍入规则的 `Decimal<S>`（或将 IEEE-754 `TotalF64` 限制在 Zone C）。
2. **禁止链式比较**：将 `0 <= x < n` 展开为 `0 <= x && x < n`。
3. **Zone A 禁止无界循环**：将 `while cond` 循环改写为有界 `for ... in ...` 迭代，或将无界事件循环移至 Zone B/C 宿主边界。
4. **规范化时长单位**：将时长统一为 `ns`、`us`、`ms`、`s`、`min`、`h`（切勿用 `m` 表示分钟，以避免与 SI 长度单位米冲突）。

> **`v0.2.0` CLI 范围说明**：当前 `v0.2.0`（`bin/giftc/src/main.rs`）通过 `giftc bindgen`、`giftc eject`、`giftc compat-check`、`giftc check` 与 `giftc build --verify-diff` 执行渐进式迁移，而非自动化整仓 `lift-repo` 驱动（[`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md)）。
