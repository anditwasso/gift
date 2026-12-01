---
id: SPEC-LIFT-01
spec_id: SPEC-LIFT-01
title: Gift v1.0 外部仓库语义提升器与差分对拍边界规范
status: active
version: 0.1.0
canonical_owner: docs/spec/SEMANTIC_LIFTER_BOUNDARY_SPEC.md
cell: I1,I3,I5->O1,O3/Semantic-Lifting
discipline: Compiler/Interop-Lifting
axis: Differential-Lifter-Boundary
owns_goals: []
covers_goals: []
---

# Gift v1.0 外部仓库语义提升器与差分对拍边界规范

- **规范标识**：`@spec(SPEC-SEMANTIC-LIFTER-BOUNDARY)`
- **文档层级**：Layer 1（规范性边界契约）
- **参考实现**：`crates/gift-v1-frontend/src/codegen/p1_ast_semantic_lifter.rs`、`crates/gift-v1-frontend/src/codegen/p1_repo_lifter_scanner.rs`、`crates/gift-v1-frontend/src/codegen/p1_differential_shadow_oracle.rs`
- **形式化锚点**：`proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean`

---

## 1. 当前实现诚实定性与生产前端演进路线

本规范定义 Gift 外部仓库语义提升器（semantic lifter / decompiler）与双轨差分影子对拍器（differential shadow oracle）的规范性能力边界、不可信输入安全契约与证据格约束。文中的 `MUST`、`MUST NOT`、`SHOULD` 按 RFC 2119 规范性条款解释。

### 1.1 `v0.1.0` 词法与结构原型定性

当前仓库中的 `p1_ast_semantic_lifter.rs` 与 `p1_repo_lifter_scanner.rs` 为**无第三方解析器依赖的 Tier 1 词法/结构原型**（仅依赖 Rust `std` 与 `serde`，满足 `#![forbid(unsafe_code)]`，采用行级词法扫描、缩进/花括号块结构提取与关键字信号匹配，不调用外部编译器或语言服务器）：

- **当前已实现能力**：支持对 Rust、C/C++、Go、TypeScript、Python 源码树执行离线 Zone A / B / C 静态分区扫描，以整数基点（`0..=10000` bps）与有序集合（`BTreeMap`/`BTreeSet`）输出确定性迁移就绪度画像，提取基础记录类型、函数签名骨架与简单控制流，并对无法静态确证的片段保守发射显式 `decide("LIFT-HOLE ...")` 空洞。
- **当前明确未实现能力**：不执行预处理器宏展开、完整静态类型推导、trait/接口方法解析、跨编译单元符号绑定、指针别名分析或 SSA 数据流重构；因此 **MUST NOT** 将 `v0.1.0` 提升器宣称为语义等价自动编译器或无损反编译器。

### 1.2 生产级 AST/SSA 前端演进路线

面向生产级存量迁移，各源语言前端演进目标统一采用成熟生态编译器前端（wheel-first 原则），避免在 Gift 前端内重复维护多语言解析器：

| 源语言 | `v0.1.0` 当前前端 | 生产级 AST / SSA 目标前端 | 必需构建与类型上下文 |
| :--- | :--- | :--- | :--- |
| **Rust** | 无外部依赖词法/结构扫描原型 | `syn`（语法树）+ `ra_ap_hir`（宏展开、类型与 trait 解析） | `Cargo.toml`、`Cargo.lock`、目标三元组与启用的 `--features` 集合 |
| **C / C++** | 无外部依赖词法/结构扫描原型 | `libclang` / Clang LibTooling（完整预处理与类型化 AST） | `compile_commands.json`、预定义宏、头文件路径与目标平台 ABI |
| **Go** | 无外部依赖词法/结构扫描原型 | `go/types` + `go/ssa`（包级类型检查与 SSA 值流图） | `go.mod`、`go.sum`、`go.work` 与 `//go:build` 构建标签 |
| **TypeScript** | 无外部依赖词法/结构扫描原型 | `oxc`（高速解析与语义分析）+ `tsc` 类型检查器（控制流收窄） | `package.json`、依赖锁文件与完整 `tsconfig.json` |
| **Python** | 无外部依赖词法/结构扫描原型 | `ruff`（词法/AST 解析）+ `pyright`（静态类型推断与协议检查） | `pyproject.toml`、依赖锁文件、解释器版本与 `.pyi` 类型存根 |

### 1.3 确定性序列化与跨平台可复现约束

所有扫描报告、空洞索引与对拍计分卡 **MUST** 使用有序集合（`BTreeMap`/`BTreeSet`）与定点数/整数基点算术（零浮点运算），确保同一不可变源码快照在不同主机架构与操作系统上产出逐比特一致的 `.gift` 骨架与 JSON 元数据。

---

## 2. 四层反编译器能力边界矩阵（Tier 0–Tier 3）

外部代码提升产物严格受 Gift 证据格偏序 `Proven > Dst > Trust` 约束。工具链、报告生成器与 CI 门禁 **MUST NOT** 将 `Dst` 或 `Trust` 等级的产物伪升或标注为 `Proven`。

| 能力层级 | 源语言范围 | 所需前端与校验基础设施 | 输出形态 | 证据等级与门禁约束 |
| :--- | :--- | :--- | :--- | :--- |
| **Tier 0：确定性精确提升** | 源语言纯值域确定性子集（无 `unsafe`、无隐式全局可变状态、显式类型签名、有界循环与可判定算术） | 生产级类型化 AST/SSA 前端 + `giftc check` 回环校验 + Wall 2 / Lean 4 核验内核 | 完整 P-1 `.gift` 模块，**0 个未闭合 `decide()` 洞** | **`Proven`**（须同时通过 `giftc check` 回环校验与 Wall 2 静态证明） |
| **Tier 1：类型引导保守提升** | 常规业务与系统逻辑（含未显式声明的不变量、隐式溢出、未界定循环或外部 I/O 边界） | `v0.1.0` 词法/结构原型或生产级类型化前端 | P-1 `.gift` 骨架 + **零静默丢失的显式 `decide()` 洞** | **`UnverifiedHole`**（严禁进入 `--release` 或标记为 `VerifiedComplete`；闭合后按实际校验方式重新定级） |
| **Tier 2：AI 迭代合成与双轨影子对拍** | 含隐式状态机、复杂前置条件或跨模块业务契约的存量模块 | 生产级前端 + 非可信 AI 候选合成器 + 真实双轨影子执行器（原仓基线可执行体 vs Gift/Rust-0 候选可执行体） | 闭合空洞后的 `.gift` 源码 + `compare_scorecard.json` 差分对拍计分卡 | **`Dst`**（确定性影子对拍证据；有限语料 100% 通过率 **MUST NOT** 伪升为 `Proven`） |
| **Tier 3：永久 Zone C FFI 不可提升区** | `asm!` 内联汇编、自定义分配器、依赖 UB 的 C/C++、C-ABI 原生扩展、动态 `eval`/元类与 MMIO 驱动 | 静态边界扫描器（`p1_repo_lifter_scanner.rs`）+ Zone C 契约生成器 | 保留原语言极薄实现，仅生成 Gift `port` 契约与 `FfiErrorCode` 防火墙垫片 | **`Trust`**（显式信任根，强制登记于 TCB 审计清单，**MUST NOT** 标注为 `Proven` 或 `Dst`） |

### 2.1 证据格单调性与零静默丢失条款

1. **零静默丢失（Zero Silent Drop）**：Tier 1 提升器遇到任何超出当前前端可判定范围的语法或语义节点时，**MUST** 发射带源码位置与原因码的显式 `decide("LIFT-HOLE ...")` 洞，**MUST NOT** 静默省略语句、弱化分支条件或凭启发式猜测未声明不变量。
2. **双轨影子对拍三分类仲裁**：Tier 2 对拍器（`p1_differential_shadow_oracle.rs`）对每条语料用例实施互斥三分类——精确行为一致（`ExactMatch`）、静态缺陷拦截（`StaticDefectCatch`，归类至 `IntegerOverflow`、`OutOfBoundsAccess`、`UnhandledStateTransition`、`NullOrNilDereference`、`NonDeterministicIteration`、`UnboundedResourceGrowth`、`UnsafeFfiBoundary` 七类规范缺陷）或未解释行为分歧（`BehavioralDivergence`）。凡存在任意 `BehavioralDivergence`，判定 `verdict_pass = false`。
3. **禁止证据伪升**：双轨影子对拍通过仅产出 `Dst` 证据；仅当闭合后的 `.gift` 模块通过 `giftc check` 与 Wall 2 证明核验且未闭合空洞数为 `0` 时，方可晋升为 `Proven`。
4. **Zone C 永久隔离**：命中 Tier 3 特征的符号 **MUST** 隔离至 Zone C 边界之后，不得通过剥离 `unsafe` 标注或注释屏蔽方式强行降级为 Zone A/B 代码。

---

## 3. 五门主流源语言硬边界清单

以下清单界定五门主流源语言中不可自动无损提升的语法与语义硬边界。命中下列任一项时，提升器 **MUST** 按表内默认落点降级为显式 `decide()` 洞或隔离至 Zone C。

| 源语言 | 不可自动无损提升的语法/语义硬边界 | 构建清单与编译上下文依赖 | 默认落点 |
| :--- | :--- | :--- | :--- |
| **Rust** | 未展开声明宏与过程宏（`macro_rules!` / `proc-macro`）；`unsafe` 块、裸指针、`Pin` 自引用与 `UnsafeCell` 内部可变性；原子内存序（`Ordering`）与无锁并发；高阶生命周期（HRTB）与自定义 `GlobalAlloc`；内联汇编（`asm!`）与 `extern "C"` | `Cargo.toml`、`Cargo.lock`、`build.rs` 输出、目标三元组与 `--features` 配置 | 宏/复杂 trait 留 `decide()` 洞；`unsafe`/`asm!`/自定义分配器隔离至 **Tier 3（Zone C）** |
| **C / C++** | 预处理器条件编译与宏令牌拼接；指针别名与严格别名违背（type punning）；未定义行为（有符号溢出、越界指针算术、未初始化读、数据竞争）；C++ 模板元编程、虚函数多态、异常栈展开与隐式构造析构；`setjmp`/`longjmp` 与平台相关位域布局 | `compile_commands.json`、`CMakeLists.txt`/`Makefile`、目标 ABI 与系统头文件快照 | 确定性纯函数子集可入 Tier 1；UB 依赖、指针算术、C-ABI 与位域隔离至 **Tier 3（Zone C）** |
| **Go** | `goroutine` 隐式调度与 `channel` 运行时竞争；`interface{}`/`any` 动态类型断言与 `reflect` 反射；`unsafe.Pointer`/`uintptr` 指针转换；`cgo` 原生互操作；`init()` 隐式包初始化序、`defer`/`panic`/`recover` 非局部控制流与 GC 终结器 | `go.mod`、`go.sum`、`go.work`、`//go:build` 标签与目标 `GOOS`/`GOARCH` | 反射/非局部控制流留 `decide()` 洞；`unsafe`/`cgo` 隔离至 **Tier 3（Zone C）** |
| **TypeScript** | `any` 与未受检类型断言（`as unknown as T`）；原型链动态修改与 `Proxy`/`Reflect` 元编程；隐式类型强制转换与 IEEE-754 `NaN`/`-0` 语义；`eval`/`new Function` 动态求值；微任务/宏任务事件循环交错；N-API 原生插件 | `package.json`、包锁文件（`package-lock.json`/`pnpm-lock.yaml`）与 `tsconfig.json`（含 `strict` 开关与 `paths`） | `any`/动态结构留 `decide()` 洞；`eval`/N-API 原生扩展隔离至 **Tier 3（Zone C）** |
| **Python** | 运行时动态类型与猴子补丁（monkey patching）；元类（metaclass）、描述符与 `__getattribute__`/`__getattr__` 拦截；`eval`/`exec`/`importlib` 动态代码加载；C-API/`ctypes`/`cffi` 原生扩展与 GIL 并发假设；可变默认参数与异常驱动控制流 | `pyproject.toml`、锁文件、目标 Python 版本、`pyrightconfig.json` 与 `.pyi` 存根 | 缺类型注解或动态分派留 `decide()` 洞；`eval`/元类/C-API 原生扩展隔离至 **Tier 3（Zone C）** |

---

## 4. 不可信外部仓库安全契约

外部存量仓库在扫描与提升阶段 **MUST** 视为不可信输入。`giftc lift-repo` 及其底层扫描器 **MUST** 保持零外部代码执行（禁止执行目标仓库的 `build.rs`、过程宏、`setup.py`、`postinstall` 脚本或任意编译器插件），并强制实施以下三类安全边界。

### 4.1 路径规范化与目录穿越防护（CWE-22）

1. **输入路径拒绝规则**：所有相对路径在索引前 **MUST** 规范化为 UTF-8 POSIX 逻辑路径；凡包含父目录段（`..`）、反斜杠分隔符（`\`）、NUL 字节（`\0`）、前导绝对路径斜杠（`/`）或操作系统驱动器前缀的路径，**MUST** 立即拒绝并发射 `E-LIFT-PATH-TRAVERSAL`。
2. **输出目录包含性断言**：向 `--out` 写入任意生成 `.gift` 文件、报告或锁文件前，写入器 **MUST** 验证规范化目标路径严格位于规范化输出根目录之内（`canonical_target.starts_with(canonical_out_root)`），防止恶意模块名或路径片段导致目录逸出覆写。

### 4.2 符号链接与特殊文件防护（`O_NOFOLLOW`）

1. **禁止符号链接穿越**：目录遍历器与文件读取器 **MUST** 使用 `symlink_metadata`（`lstat` 语义）识别目录项，并在打开源文件时采用 `O_NOFOLLOW`（POSIX）或等效句柄校验机制；任何符号链接条目（尤其是逃逸仓库根目录的链接或循环链接）**MUST** 拒绝跟随并记录安全告警（`W-LIFT-SYMLINK-SKIPPED`），消除检查与打开之间的 TOCTOU 竞态窗口。
2. **拒绝非普通文件**：对命名管道（FIFO）、UNIX 套接字、块/字符设备等非普通文件（`!file_type.is_file()`），读取器 **MUST** 跳过处理，防止扫描进程因打开特殊设备文件而永久阻塞。

### 4.3 资源配额与二进制载荷嗅探

为防止恶意构造的深层目录树、超大单文件或伪装源码扩展名的二进制载荷触发内存耗尽（DoS），扫描器 **MUST** 强制执行可配置且默认开启的 fail-closed 资源上限：

| 防护项 | 默认上限（可经 CLI 显式收紧或调优） | 超限或命中行为 |
| :--- | :--- | :--- |
| 最大目录递归深度 | `32` 层 | 停止下钻并发射 `E-LIFT-DEPTH-EXCEEDED` |
| 单文件读取字节上限 | `4 MiB`（`4,194,304` 字节） | 拒绝完整载入并发射 `E-LIFT-FILE-TOO-LARGE` |
| 仓库总扫描字节上限 | `256 MiB`（`268,435,456` 字节） | 中止扫描并发射 `E-LIFT-REPO-BYTES-EXCEEDED` |
| 仓库最大文件数上限 | `50,000` 文件 | 中止扫描并发射 `E-LIFT-FILE-COUNT-EXCEEDED` |
| 二进制内容嗅探窗口 | 前 `8 KiB` 字节（检测 NUL 字节与无效 UTF-8） | 判定为非文本二进制载荷并跳过提升，登记于扫描报告 |

---

## 5. 大规模 `decide()` 洞治理、上游三路同步与形式化边界

### 5.1 内容寻址 `HoleId` 与三级诚实标签

在大规模仓库渐进迁移中，依赖易变行号追踪空洞会导致上游提交后历史审计失效。提升器 **MUST** 为每个 `decide()` 洞生成确定性内容寻址标识：

```text
HoleId = BLAKE3("GIFT-LIFT-HOLE-V1\0" || rel_path || "\0" || symbol || "\0" || ast_span_digest || "\0" || reason_code)
```

每个已提升符号与模块在清单、报告与编译器输出中 **MUST** 显式携带三级诚实标签之一：

| 诚实标签 | 语义定义 | 对应证据等级 | `--release` 门禁 |
| :--- | :--- | :---: | :--- |
| **`VerifiedPure`** | 未闭合 `decide()` 洞数为 `0`，且通过 `giftc check` 与 Wall 2 / Lean 4 静态核验 | `Proven` | 允许 |
| **`ShadowChecked`** | 未闭合 `decide()` 洞数为 `0`，且在真实双轨影子对拍语料上零未捕获分歧，但尚未完成全量静态证明 | `Dst` | 仅受控灰度/显式策略放行，禁止标注 `Proven` |
| **`UnverifiedHole`** | 包含至少 1 个未闭合 `decide()` 洞，或上游冲突后尚未重新核验 | 无有效证明 | **强制阻断** |

### 5.2 `gift-lift.lock.json` 与上游符号级三路合并

增量迁移工作区 **MUST** 维护按 `BTreeMap` 键序确定性序列化的 `gift-lift.lock.json`，逐符号登记三元组指纹与空洞闭合状态：

```json
{
  "schema_version": 1,
  "symbols": {
    "raft::on_append_entries": {
      "base_upstream_hash": "blake3:...",
      "lifted_gift_hash": "blake3:...",
      "honesty_label": "VerifiedPure",
      "hole_resolutions": ["blake3:..."]
    }
  }
}
```

当上游仓库持续演进并重新运行提升时，同步器以 `(base_upstream_hash, current_upstream_hash, local_gift_hash)` 执行**符号级三路合并**：

1. **上游未变**：保留本地 `.gift` 实现、已闭合空洞及既有诚实标签。
2. **上游变更且本地未修改**：自动重新提升该符号并刷新 `base_upstream_hash`。
3. **上游与本地同时变更（三路冲突）**：标记为 `UpstreamConflict`，**MUST** 立即将该符号降级为 `UnverifiedHole` 并吊销旧有 `VerifiedPure`/`ShadowChecked` 认证，要求人工合并后重新通过静态核验或双轨对拍，严禁静默覆盖本地证明或沿用过期认证。

### 5.3 形式化证明范围（`Gift67`）与不可证明边界

[`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean) 在 Lean 4 中形式化证明了五项核心元定理：

1. **Zone A 双模拟保持**（`zone_a_single_step_bisim`、`zone_a_trace_bisim`、`zone_a_obs_preservation`）：在给定满足单步交换律（`step_comm`）的确定性状态机同态前提下，提升变换在任意有限输入轨迹上保持状态双模拟与可观测等价。
2. **`decide()` 空洞保守性**（`decide_hole_prevents_verified_complete`、`decide_hole_conservatism_on_append`）：任何包含至少一个未闭合 `decide()` 洞的模块及其拼接结果均不可获得 `VerifiedComplete` 认证。
3. **差分影子对拍反驳可靠性**（`shadow_oracle_mismatch_refutes_equivalence`）：在忠实有限影子语料中发现任一未由静态缺陷拦截解释的分歧，即可逻辑反驳全局行为等价（`¬ GloballyEquivalent`）。
4. **双向源映射精确往返**（`sourcemap_roundtrip_gift_rust_gift`、`sourcemap_roundtrip_rust_gift_rust`）：单射 `.gift ↔ Rust-0` 位置表保证正反向跨层映射互逆。
5. **SMT-LIB2 反例翻译可靠性**（`smt_counterexample_falsification_sound`）：单射变量重命名下的外部求解器反例模型拉回保持 Gift 约束证伪性。

上述定理的适用边界受基本数学与物理定律限制，以下四类问题**明确位于自动形式化证明范围之外**：

- **Rice 定理与程序等价不可判定性**：对任意图灵完备外部程序，判定其与提升后程序是否全局等价不可判定；影子对拍（Tier 2）仅具**反驳完备性**（捕获分歧即证不等价），绝不构成全输入空间的等价证明。
- **C/C++ 未定义行为（UB）**：触发 UB 的源程序不存在良定义操作语义，无法满足 `ZoneALifting` 的 `step_comm` 同态前提，必须划归 Tier 3（Zone C）。
- **IEEE-754 浮点非结合性与硬件舍入差异**：浮点算术不满足实数结合律，受 FMA 融合、舍入模式、次正规数与 `NaN` 载荷影响；除非显式建模为定点数或 `Decimal`，不得声称跨平台逐比特算术等价。
- **外部副作用与并发非确定性**：网络报文时序、时钟漂移、文件系统竞态、操作系统线程调度及外部进程状态均超出 `ZoneALifting` 纯确定性转移模型，仅能通过 Zone B `port` 效应契约与 Zone C `Trust` 防火墙实施边界隔离。

## 知识图谱关联边

- **诚实边界与可判定性宪法**：[`HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md`](./HONEST_BOUNDARY_AND_DECIDABILITY_CONSTITUTION.md)
- **外部工程语义提升与基准手册**：[`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](../guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)
- **形式化可靠性证明（Gift67）**：[`Gift67_SemanticLiftingAndSourceMapSoundness.lean`](../../proofs/lean4/Gift/Wall2/Gift67_SemanticLiftingAndSourceMapSoundness.lean)
- **上位宪法与数字索引**：[`00_CONSTITUTION_AND_NUMBERS.md`](./00_CONSTITUTION_AND_NUMBERS.md)
- **语义、类型与证明规范**：[`M4_SEMANTICS_TYPES_PROOFS.md`](./M4_SEMANTICS_TYPES_PROOFS.md)
- **工程实现模块**：[`p1_ast_semantic_lifter.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/lifter/ast_semantic_lifter/mod.rs) · [`p1_repo_lifter_scanner.rs`](https://github.com/sec-platform/gift/blob/0c76c5d9ed936102d1040ff886584a94343d1bb4/crates/gift-v1-frontend/src/codegen/lifter/repo_lifter_scanner.rs) · [`p1_differential_shadow_oracle.rs`](https://github.com/sec-platform/gift/blob/94d27b90af29ac56e5fafd69c1233ccfbde9088d/crates/gift-v1-frontend/src/codegen/opt/differential_shadow_oracle.rs)
