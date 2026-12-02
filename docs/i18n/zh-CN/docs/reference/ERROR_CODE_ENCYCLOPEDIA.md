> **语言**: [English](../../../../reference/ERROR_CODE_ENCYCLOPEDIA.md) | **简体中文**

# Gift 诊断与错误码百科全书

> **规范状态**：权威参考（`spec/machine/diagnostics_v1.json`，模式 `gift-diagnostics-v1`，共 **112** 个已注册码：**109** 个错误码 `E-*` 与 **3** 个警告码 `W-*`）
> **RFC 2119 约定**：`MUST`、`MUST NOT`、`REQUIRED`、`SHOULD`、`SHOULD NOT` 与 `MAY` 依 RFC 2119 及 RFC 8174 解释。

## 1. 分类体系、MECE 子系统划分与 `--llm-compact` 线协议格式

由 `giftc`、`gift-verifier`、`gift-lsp` 或 MCP 工具链发射的每条诊断均携带稳定大写标识符 `<SEV>-<PREFIX>-<SPECIFIC>`，其中 `<SEV>` 为 `E`（错误；非零退出码）或 `W`（警告；在 `--deny-warnings` 或严格 Zone A 构建中升级为错误）。本参考与 `spec/machine/diagnostics_v1.json` 保持严格 1:1 双射：零未注册码，全部 112 个已注册码按精确机器子系统 ID 划分为**八个互斥领域章节**。

| 章节 | 领域 | 精确机器子系统（`diagnostics_v1.json`） | 错误（`E-*`） | 警告（`W-*`） | 合计 |
| :---: | :--- | :--- | :---: | :---: | :---: |
| **§3** | 词法扫描、Lint 指令与语法 | `01_lexer` (12)、`01_lint` (1)、`01_syntax` (8) | 21 | 0 | 21 |
| **§4** | 类型、一致性、常量、代价、布局、模块、单态化、端口与可见性 | `02_types` (9)、`02_coherence` (3)、`02_const` (1)、`02_cost` (1)、`02_layout` (1)、`02_modules` (2)、`02_mono` (1)、`02_ports` (1)、`02_visibility` (6) | 25 | 0 | 25 |
| **§5** | ABI 接缝、效应、秘密与分区边界 | `02_abi` (2)、`02_effects` (3)、`02_secret` (3)、`02_zones` (3) | 11 | 0 | 11 |
| **§6** | MVS-2a 内存、线性资源与并发 | `03_memory` (16)、`03_concurrency` (4) | 19 | 1 | 20 |
| **§7** | `decide` 空洞与交互式合成 | `04_decide` (4) | 3 | 1 | 4 |
| **§8** | 恒定时间安全与确定性运行时 | `05_ct` (4)、`05_runtime` (2) | 5 | 1 | 6 |
| **§9** | 形式化核验、`GFC3-v1`、Wall-2 TCB 与 DDC | `06_ddc` (1)、`06_gfc3` (7)、`06_tcb` (6)、`06_verify` (1) | 15 | 0 | 15 |
| **§10** | 打包、许可证、测试与工作区 DAG | `08_pkg` (6)、`08_testing` (3)、`09_star11` (1) | 10 | 0 | 10 |
| **总计** | **全部已注册诊断** | **28 个子系统** | **109** | **3** | **112** |

### 1.1 规范 `--llm-compact` 线协议格式

当使用 `--llm-compact`（或 `--format llm-compact`）调用时，`giftc` 与 `gift-verifier` 向 `stdout` 输出以竖线分隔（`|`）的 UTF-8 行（字段内的 `|` 与 `\n` 转义为 `\|` 与 `\n`；退出码：`0` 无错、`1` 诊断失败、`2` 内部或 I/O 错误）：

- `OK|<cmd>|<path>|fn=<N>|ty=<N>|node=<N>|err=0|warn=<W>`
- `E|<path>:<L1>:<C1>-<L2>:<C2>|b<start>..<end>|<CODE>|<message>`（警告使用前缀 `W|<path>:...`）
- `W|<k>=<v>[,<k>=<v>...]`（附着于前一条诊断的反例见证）
- `M|mus=[<cid>:<L1>:<C1>..<L2>:<C2>,...]|mcs=[[<cid>]]`（MARCO MUS 与 MCS 子句跨度）
- `P|b<start>..<end>|<MachineApplicable|MaybeIncorrect>|<single-line replacement>`（源码映射修复补丁）

```text
E|src/ledger.gift:12:4-12:10|b210..216|E-DECIDE-UNSAT|decide obligation is unsatisfiable
M|mus=[0:8:2..8:18,2:12:4..12:10]|mcs=[[2]]
W|amount=-1
P|b210..216|MachineApplicable|0
```

## 2. 已注册旧别名对照表

`spec/machine/diagnostics_v1.json` 保留十个兼容诊断码，使下游工具与历史测试套件不会跨越子系统边界坍塌。新发射器 **SHOULD** 发射规范目标码；解析器与 SARIF 消费者 **MUST** 在不作跨子系统重映射的前提下同时识别两个标识符。

| 已注册兼容码 | 子系统 | 规范目标码 |
| :--- | :--- | :--- |
| `E-LEX-FORBIDDEN-AT` | `01_lexer` | `E-LEX-NO-AT` |
| `E-SYN-BIDI-TROJAN` | `01_lexer` | `E-LEX-BIDI` |
| `E-SYN-FORBIDDEN-BLOCK-COMMENT` | `01_lexer` | `E-LEX-NO-BLOCK-COMMENT` |
| `E-SYN-FORBIDDEN-SEMICOLON` | `01_lexer` | `E-LEX-NO-SEMI` |
| `E-SYN-NO-SEMICOLON` | `01_lexer` | `E-LEX-NO-SEMI` |
| `E-SYN-FORBIDDEN-OPT-CHAIN` | `01_syntax` | `E-LEX-NO-OPT-CHAIN` |
| `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `01_syntax` | `E-SYN-LOOP-CTRL-OUTSIDE` |
| `E-MOD-WILDCARD-IMPORT-FORBIDDEN` | `01_syntax` | `E-SYN-WILDCARD-IMPORT` |
| `E-MEM-STACK-OVERFLOW` | `03_memory` | `E-MEM-STACK-BOUND` |
| `E-PKG-CYCLIC-DEPENDENCY` | `08_pkg` | `E-MOD-PKG-CYCLE` |

## 3. 词法扫描、Lint 指令与语法（`01_lexer`、`01_lint`、`01_syntax` —— 21 个码）

### 3.1 `01_lexer`（12 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-LEX-BIDI` | 源码中出现 Unicode 双向控制字符（`U+061C`、`U+200E..U+200F`、`U+202A..U+202E`、`U+2066..U+2069`）。 | 移除原始双向控制字符；如确需可在字符串内使用 `\u{...}` 转义。 | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-LEX-CR` | 源码包含裸回车符（`\r`）；强制仅使用 LF 行尾。 | 通过 `giftc fmt` 将行尾统一规范化为 LF（`\n`）。 | `P\|b<s>..<e>\|MachineApplicable\|\n` |
| `E-LEX-DOUBLE-UNDERSCORE` | 用户标识符以 `__*` 开头（保留给编译器降级）。 | 重命名标识符以去掉前导双下划线（私有名称请使用 `_name`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|_name` |
| `E-LEX-FORBIDDEN-AT` | `E-LEX-NO-AT` 的兼容别名：v1.0 语法禁止 `@` 符号。 | 移除 `@`；使用 `by Eq, Codec` 表达协议派生或 `always`/`keep`/`never` 表达契约。 | `P\|b<s>..<e>\|MaybeIncorrect\|` |
| `E-LEX-NO-AT` | 字符串/注释之外出现 `@` 属性词元。 | 移除 `@` 属性；改用 `by` 协议子句、`within` 或 `gift.toml`。 | `P\|b<s>..<e>\|MaybeIncorrect\|` |
| `E-LEX-NO-BLOCK-COMMENT` | 遇到 `/* ... */` 块注释。 | 替换为 `//`、`///` 或 `//!` 行注释。 | `P\|b<s>..<e>\|MachineApplicable\|// <text>` |
| `E-LEX-NO-OPT-CHAIN` | 遇到 `?.` 可选链操作符。 | 替换为后缀 `?`、`??`、`|> f?` 或显式 `match`。 | `P\|b<s>..<e>\|MaybeIncorrect\|?` |
| `E-LEX-NO-SEMI` | 遇到显式 `;` 语句分隔符；ASI 使用换行虚拟分隔符（`VS`）。 | 删除 `;` 并使每条语句独占一行。 | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-BIDI-TROJAN` | `E-LEX-BIDI` 的兼容别名：拒绝双向覆盖字符。 | 从源文件中剥离原始双向控制字节。 | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-FORBIDDEN-BLOCK-COMMENT` | `E-LEX-NO-BLOCK-COMMENT` 的兼容别名。 | 将 `/* ... */` 转换为 `//` 行注释。 | `P\|b<s>..<e>\|MachineApplicable\|// <text>` |
| `E-SYN-FORBIDDEN-SEMICOLON` | `E-LEX-NO-SEMI` 的兼容别名。 | 移除行尾或行内 `;`。 | `P\|b<s>..<e>\|MachineApplicable\|` |
| `E-SYN-NO-SEMICOLON` | `E-LEX-NO-SEMI` 的兼容别名。 | 移除 `;` 并以换行结束语句。 | `P\|b<s>..<e>\|MachineApplicable\|` |

### 3.2 `01_lint`（1 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-LINT-INVALID-DIRECTIVE` | 无法识别或格式错误的 lint 指令注释。 | 使用 `// gift-lint: allow(<lint_id>, reason = "<non-empty>")` 并传入合法 `W-*` lint ID。 | `P\|b<s>..<e>\|MaybeIncorrect\|// gift-lint: allow(<id>, reason = "...")` |

### 3.3 `01_syntax`（8 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-MOD-WILDCARD-IMPORT-FORBIDDEN` | `E-SYN-WILDCARD-IMPORT` 的兼容别名。 | 将通配符 `*` 替换为显式 `bind mod.{SymA, SymB}` 导入。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.{Sym}` |
| `E-SYN-CHAIN-ASSIGN` | 禁止非结合的链式赋值（`a = b = c`）。 | 拆分为连续两行的两条独立赋值语句。 | `P\|b<s>..<e>\|MaybeIncorrect\|b = c\na = b` |
| `E-SYN-FORBIDDEN-OPT-CHAIN` | `E-LEX-NO-OPT-CHAIN` 的兼容别名。 | 使用 `?`、`??` 或 `match` 替代 `?.`。 | `P\|b<s>..<e>\|MaybeIncorrect\|?` |
| `E-SYN-LOOP-CTRL-OUTSIDE` | `break` 或 `continue` 出现在外围 `for` 循环之外（或跨越 `fn`/lambda 边界）。 | 将 `break`/`continue` 移入目标 `for` 块内或正常返回值。 | `P\|b<s>..<e>\|MaybeIncorrect\|<expr>` |
| `E-SYN-LOOP-CTRL-OUTSIDE-LOOP` | `E-SYN-LOOP-CTRL-OUTSIDE` 的兼容别名。 | 将 `break`/`continue` 限制于 `for` 循环词法体内部。 | `P\|b<s>..<e>\|MaybeIncorrect\|<expr>` |
| `E-SYN-NO-MACRO` | 遇到句法宏或过程宏调用（`name!(...)`）。 | 直接调用强类型函数、`port` 方法或 `by` 协议派生。 | `P\|b<s>..<e>\|MaybeIncorrect\|<fn_call>(...)` |
| `E-SYN-NO-UNSAFE` | Gift 表层语法中出现 `unsafe` 关键字。 | 移除 `unsafe`；将底层操作隔离于返回 `Untrusted<T>` 的 Zone C `port` 之后。 | `P\|b<s>..<e>\|MaybeIncorrect\|cap.<method>(...)` |
| `E-SYN-WILDCARD-IMPORT` | 遇到通配符导入 `bind a.*`。 | 显式枚举导入条目（`bind a.{Item, helper}`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind a.{Item}` |

## 4. 类型、一致性、常量、代价、布局、模块、单态化、端口与可见性（25 个码）

### 4.1 `02_types`（9 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-API-AMBIGUOUS-STR-LEN` | 在 UTF-8 `Str` 上调用 `.len()`。 | 将 `.len()` 替换为 `.byte_len()` 或 `.char_count()`。 | `P\|b<s>..<e>\|MachineApplicable\|.byte_len()` |
| `E-CAP-NO-CODEC` | 缺乏 `Codec` 的类型跨越 `GFCBOR1`/JSON 线协议或持久化边界。 | 为带线标 `#N` 类型添加 `by Codec` 或排除不可序列化句柄（`PtrInt`、`Secret<T>`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|by Eq, Codec` |
| `E-CAP-NOT-PERSISTED` | 非 `Persisted` 值（缺少 `Codec && Send`，或持有 `BufLease`/`FrozenView`/`Secret<T>`）在 CPS 挂起点跨界活跃。 | 在挂起前释放句柄或提取 `Codec + Send` 标识符。 | `P\|b<s>..<e>\|MaybeIncorrect\|<extract_id>` |
| `E-CAP-NOT-SEND` | 缺乏 `Send` 的值被 Fork-Join 任务捕获或跨线程发送。 | 跨线程边界传递 `Send` 所有权值或 `PureFrozen` 数据。 | `P\|b<s>..<e>\|MaybeIncorrect\|<send_value>` |
| `E-STR-RAW-SLICE` | 对 UTF-8 `Str` 执行原始字节索引切片（`s[i..j]`）。 | 使用带检查的 UTF-8 切片（`s.slice_bytes(i, j)?`）或标量迭代。 | `P\|b<s>..<e>\|MaybeIncorrect\|s.slice_bytes(i, j)?` |
| `E-TYP-AMBIGUOUS` | `JPI_5` Rank-1 主类型推导无法确定唯一类型实参。 | 在局部添加类型标注（`bind x: T = ...`）或显式点号泛型（`f.<T>(...)`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|.<T>` |
| `E-TYP-BREAK-MIX` | `for` 循环混用带值 `break expr` 与裸 `break`（或不兼容的 break 值类型）。 | 使循环内所有 `break` 均不带值（`Unit`）或携带相同值类型（`T?`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|break <val>` |
| `E-TYP-BUDGET-EXCEEDED` | Rank-1 合一或单态化超出确定性 `type_ops` 预算。 | 在中间 `bind` 语句添加显式类型标注以阻断指数级类型膨胀。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind x: <Type> = ...` |
| `E-TYP-POLY-RECURSION` | 泛型函数以递增的类型实例化递归调用自身（`PolyRecCheck` 环）。 | 消除多态递归，或将该递归维度擦除于 `port` / 有界容器之后。 | `P\|b<s>..<e>\|MaybeIncorrect\|<monomorphic_sig>` |

### 4.2 `02_coherence`、`02_const`、`02_cost`、`02_layout`、`02_modules`、`02_mono`、`02_ports`（10 个错误）

| 诊断码 | 子系统 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- | :--- |
| `E-COH-CYCLE` | `02_coherence` | `by` 协议实例存在循环依赖（`G_coh` 环）。 | 提取共享基础记录以打破循环协议约束。 | `P\|b<s>..<e>\|MaybeIncorrect\|<acyclic_bound>` |
| `E-COH-ORPHAN` | `02_coherence` | 协议实例违反 RFC 2451 有序覆盖类型孤儿规则。 | 用本地 `type Wrapper { #1 inner: T }` 新类型包裹外部类型。 | `P\|b<s>..<e>\|MaybeIncorrect\|type LocalWrap { #1 inner: T }` |
| `E-COH-OVERLAP` | `02_coherence` | 针对可合一目标类型存在重叠 `by` 协议实例（禁止用户特化）。 | 移除重复实例或通过名义包装类型加以区分。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_duplicate>` |
| `E-CONST-CYCLE` | `02_const` | 编译期常量或数组长度求值存在环（`G_const` 环）。 | 将编译期常量整理为严格无环 DAG。 | `P\|b<s>..<e>\|MaybeIncorrect\|<const_expr>` |
| `E-COST-BOUND-UNPROVABLE` | `02_cost` | 声明的 `within` / AARA（$d \le 2$ LP）代价界无法消解为 Wall-2 `FARKAS_I256` + `RES_CONS` 证书。 | 显式限定循环次数或分配量、添加中间 `keep` 不变量或提高 `within` 预算。 | `P\|b<s>..<e>\|MaybeIncorrect\|within GasBudget(<N>) { ... }` |
| `E-LAY-INF-SIZE` | `02_layout` | 递归值 `type` 具有无限大小（`G_layout` 无间接层成环）。 | 使用索引句柄（`U64`）或间接容器打破大小环。 | `P\|b<s>..<e>\|MaybeIncorrect\|#2 next_idx: U64?` |
| `E-MOD-PKG-CYCLE` | `02_modules` | 包依赖图中存在有向依赖环（`G_pkg`）。 | 将共享定义提取至双方共同依赖的叶子包。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_cyclic_dep>` |
| `E-RES-MOD-VAL-COLLISION` | `02_modules` | 同一作用域内 `LowerIdent` 在 `ModNS` 与 `ValueNS` 间冲突。 | 重命名局部 `bind` 或为模块导入起别名（`bind a.b: alias`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind a.b: b_mod` |
| `E-MONO-LIMIT-EXCEEDED` | `02_mono` | 编译单元超出 `gift.toml [limits] max_mono_instances`（默认 `4,096`）。 | 将组合爆炸的常量泛型实例化替换为秩擦除视图或 `port` 分发。 | `P\|b<s>..<e>\|MaybeIncorrect\|<port_interface>` |
| `E-PORT-NOT-OBJ-SAFE` | `02_ports` | 动态分发 `port` 返回裸 `Self`、声明方法级泛型 `<U>` 或未封闭效应行。 | 将类型参数移至 `port` 头部并封闭每个 `fn` 签名上的效应行。 | `P\|b<s>..<e>\|MaybeIncorrect\|port P<T> { fn op(x: T) -> Outcome4 }` |

### 4.3 `02_visibility`（6 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-VIS-EXPORT-COLLISION` | `lib.gift` 或 `workspace.gift` 在同一名称下导出了两个不同符号。 | 为其中一项重导出起别名（`bind b.Entry: BEntry`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind b.Entry: BEntry` |
| `E-VIS-FACADE-NON-EXPORT` | `lib.gift` 或 `workspace.gift` 包含非导出声明或重导出了 `_` 前缀的 `private(_)` 条目。 | 将门面文件限制为对非 `_` 条目的路径级 `bind` 重导出。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.PublicItem` |
| `E-VIS-LEAK` | 导出条目签名引用了可见性更低（`private(_)` 或未导出）的类型或端口。 | 以匹配或更高可见性重导出所引用类型，或将其不透明封装。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind mod.ReferencedType` |
| `E-VIS-MANIFEST-DRIFT` | 推导出的 `ExportManifest` 摘要与 `lib.gift` / `workspace.gift` 门面 AST 不一致。 | 运行 `giftc check` 重新生成清单以对齐门面与锁摘要。 | `P\|b<s>..<e>\|MaybeIncorrect\|<regenerate_manifest>` |
| `E-VIS-PRIVATE-FIELD` | 外部模块读取、写入或构造了 `_` 前缀私有结构体字段。 | 使用类型旁定义的包级构造函数或访问器。 | `P\|b<s>..<e>\|MaybeIncorrect\|Type.get_field(x)` |
| `E-VIS-PRIVATE-ITEM` | 外部模块引用了 `_` 前缀 `private(_)` 顶层条目。 | 调用模块导出的公共入口，或若确需包内可见则去掉 `_` 前缀。 | `P\|b<s>..<e>\|MaybeIncorrect\|<public_item>` |

## 5. ABI 接缝、效应、秘密与分区边界（`02_abi`、`02_effects`、`02_secret`、`02_zones` —— 11 个码）

| 诊断码 | 子系统 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- | :--- |
| `E-ABI-LINEAR-ZST-FORBIDDEN` | `02_abi` | 裸 `ZstLinear`（$q = 1$、零大小）跨越 `GFABI1` 边界（外部调用方可通过字节拷贝复制令牌）。 | 替换为非零大小代数句柄（`GfHandle16`）或将线性见证保留在 Gift 内部。 | `P\|b<s>..<e>\|MaybeIncorrect\|handle: GfHandle16` |
| `E-ABI-SECRET-EXPORT` | `02_abi` | `Secret<T>` 出现在公共或 `GFABI1` FFI 签名中。 | 仅导出密封密文、MAC 标签或不透明 `SecretSlotId` 句柄。 | `P\|b<s>..<e>\|MaybeIncorrect\|slot: SecretSlotId` |
| `E-EFF-LINEAR-MULTISHOT` | `02_effects` | 线性值（$q = 1$）被多发或可中止的效应处理器捕获（违反 `M1`）。 | 将处理器恢复限定为单发/仿射，或在执行效应前消费该线性资源。 | `P\|b<s>..<e>\|MaybeIncorrect\|<consume_before_effect>` |
| `E-EFF-NON-REENTRANT` | `02_effects` | 非可重入效应处理器在自身帧仍活跃时被递归调用。 | 将处理器重构为不可重入，或将共享状态外提至活跃处理器帧之外。 | `P\|b<s>..<e>\|MaybeIncorrect\|<hoist_call>` |
| `E-EFF-NONTERM` | `02_effects` | Zone A 函数未能通过良基结构终止检查（`G_eff` 检查）。 | 确保递归/循环递减非负整数秩，或将无界循环迁至 Zone B。 | `P\|b<s>..<e>\|MaybeIncorrect\|always dec_rank: n >= 0` |
| `E-SEC-EXPOSE-CPS` | `02_secret` | `Secret<T>.expose_scoped(\|plain\| ...)` 跨越 CPS 挂起点或逃逸其 Rank-2 作用域。 | 在 `.expose_scoped` 内同步执行恒定时间操作，禁止挂起。 | `P\|b<s>..<e>\|MaybeIncorrect\|<sync_ct_block>` |
| `E-SEC-FORBIDDEN-IMPL` | `02_secret` | 尝试为 `Secret<T>` 添加自定义 `by Debug`、`Eq`、`Hash`、`Codec` 或 `PureFrozen` 约束/实现。 | 移除禁用协议；仅通过 `std.crypto` 恒定时间原语比较秘密。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_protocol>` |
| `E-SEC-PC-PERSIST` | `02_secret` | 秘密污点控制流（`pc_secret = true`）执行了 `GSP2`、`GFTREC01`、I/O 或 `CowFallback`。 | 在持久化或输出 I/O 前以无分支 `CtSelect` 替代依赖秘密的分支。 | `P\|b<s>..<e>\|MaybeIncorrect\|ct_select(cond, a, b)` |
| `E-ZONE-BOUNDARY` | `02_zones` | 更严格分区未通过 `port` 调用较宽松分区，或 `PolyZone` 残留至单态化后，或 `!ZoneA` 渗入 Zone A。 | 通过来自 Zone B/C 的 `port` 参数反转调用，或将编排迁至 Zone B。 | `P\|b<s>..<e>\|MaybeIncorrect\|by <PortName>` |
| `E-ZONE-CAPTURE-VIOLATION` | `02_zones` | Zone A 闭包捕获了 Zone B/C 句柄或违反单调回调分区序（`M2`）。 | 在构造闭包前先提取纯 Zone A 数据值。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind v = handle.snapshot()` |
| `E-ZONE-PTRINT-FORBIDDEN` | `02_zones` | 在 Zone C 之外使用了 `PtrInt` 或原始指针到整数转换。 | 在 Zone A/B 中以定宽 `U64` 偏移量或不透明代数句柄替代 `PtrInt`。 | `P\|b<s>..<e>\|MaybeIncorrect\|U64` |

## 6. MVS-2a 内存、线性资源与并发（`03_memory`、`03_concurrency` —— 20 个码）

### 6.1 `03_memory`（15 个错误 + 1 个警告）

| 诊断码 | 严重度 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :---: | :--- | :--- | :--- |
| `E-MEM-ATOMIC-ZONE` | Error | 在确定性 Zone A 内使用了原始原子类型或 `Relaxed` 内存序。 | 在 Zone A 中使用 MVS-2a 值更新或不相交 Fork-Join；将 `port Atomic` 保留在 Zone B。 | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_value_update>` |
| `E-MEM-DISJOINT-FAIL` | Error | Place Trie 别名分析无法证明两个并发可变访问互不相交。 | 使用 `when i != j` 守卫或单所有权容器交换方法。 | `P\|b<s>..<e>\|MaybeIncorrect\|when i != j { ... }` |
| `E-MEM-DMA-TIER-VIOLATION` | Error | 在途 DMA `BufLease<S, N>` 违反层级规则（如跨越 `Tier L-Strict` 或使用未钉扎缓冲区）。 | 通过线性 `BufLease` 分配并在退出作用域前完成或在 `OrphanDmaTable` 登记。 | `P\|b<s>..<e>\|MaybeIncorrect\|<complete_buf_lease>` |
| `E-MEM-FROZENVIEW-INTERIORMUT` | Error | 在包含内部可变性的类型上构造 `FrozenView<T>`。 | 移除内部可变字段或仅冻结 `PureFrozen` 数据。 | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_frozen_type>` |
| `E-MEM-LINEAR-EARLY-EXIT` | Error | 线性值（$q = 1$）在 `?` 早退传播或 `break` 路径上未消费。 | 在 `?` 或 `break` 之前显式消费/释放该线性句柄。 | `P\|b<s>..<e>\|MaybeIncorrect\|release(handle)` |
| `E-MEM-LINEAR-SPLIT-STATE` | Error | 线性值在一个 `when`/`match` 分支被消费而在另一分支仍活跃地抵达汇合点。 | 在所有分支上对称地消费该线性值。 | `P\|b<s>..<e>\|MaybeIncorrect\|else { release(handle) }` |
| `E-MEM-LOAN-LIMIT` | Error | 函数超出 `MAX_LOANS_PER_FN = 1024` 个活跃 Brandner NLL 借用上限。 | 缩短视图作用域或将嵌套借用拆入辅助函数。 | `P\|b<s>..<e>\|MaybeIncorrect\|<split_helper_fn>` |
| `E-MEM-LOOP-BORROW-CONFLICT` | Error | 跨越 `for` 循环回边携带的活跃借用与下一轮迭代的修改冲突。 | 在循环体内重新派生视图或使用定宽 `U64` 索引。 | `P\|b<s>..<e>\|MaybeIncorrect\|<index_u64>` |
| `E-MEM-MOVE-WHILE-BORROWED` | Error | 在存在活跃借用或 `FrozenView`（`scoped_freeze_cnt > 0`）期间移动或修改绑定。 | 在修改或移动所有者前结束视图的最后一次使用。 | `P\|b<s>..<e>\|MaybeIncorrect\|<reorder_before_mut>` |
| `E-MEM-PARTIAL-LOOP` | Error | 值或字段在 `for` 循环内部被移动且未在所有回边上重新初始化。 | 在循环内传递只读视图或在下一轮迭代前重新绑定。 | `P\|b<s>..<e>\|MaybeIncorrect\|<borrow_view>` |
| `E-MEM-PROMOTE-FORBIDDEN` | Error | 作用域视图/租约被提升超出所有者生命期，或在 Zone A 触发隐式 `CowClone` 提升。 | 返回所有权值，或消除别名以满足 `never: CowClone`。 | `P\|b<s>..<e>\|MaybeIncorrect\|<owned_return>` |
| `E-MEM-PUREFROZEN-VIOLATION` | Error | 处于 `T by PureFrozen` 位置的类型未满足 `Send && !HasLinear && !HasArena && !HasInteriorMut && !HasFinalizer`。 | 从共享类型中剥离线性/可变/Arena 字段。 | `P\|b<s>..<e>\|MaybeIncorrect\|<pure_frozen_struct>` |
| `E-MEM-STACK-BOUND` | Error | 静态调用图栈帧超出目标高水位边界（$\mathbb{C}_{\max}$，如 Zone A 中 `16 KiB`）。 | 缩小栈上定长数组或将大缓冲区迁至有界 Arena。 | `P\|b<s>..<e>\|MaybeIncorrect\|<bounded_arena_buf>` |
| `E-MEM-STACK-OVERFLOW` | Error | `E-MEM-STACK-BOUND` 的兼容别名（超出 Zone A 16 KiB 静态栈上限）。 | 缩减栈帧大小或将大型局部数组外提出递归/深层调用链。 | `P\|b<s>..<e>\|MaybeIncorrect\|<bounded_arena_buf>` |
| `E-MEM-VIEW-ESCAPE` | Error | `FrozenView<T>` 通过返回、字段存储或闭包捕获逃逸其声明词法作用域。 | 在返回或捕获前按值拷贝所需标量字段。 | `P\|b<s>..<e>\|MaybeIncorrect\|bind val = v.field` |
| `W-MEM-FALSE-SHARING` | Warning | 独立修改的并发/原子字段共享同一条 64 字节缓存行。 | 将热点字段拆分为按缓存行填充对齐的结构体。 | `P\|b<s>..<e>\|MaybeIncorrect\|<split_cache_line>` |

### 6.2 `03_concurrency`（4 个错误）

| 诊断码 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- |
| `E-MEM-FORK-LINEAR-UNRECOVERABLE` | 线性资源被移入可取消 Fork-Join 分支且未注册取消恢复逻辑。 | 将线性资源创建限定在子分支内或注册确定性清理。 | `P\|b<s>..<e>\|MaybeIncorrect\|<scoped_child_linear>` |
| `E-MEM-FORK-UNINTERRUPTIBLE-FFI` | 在结构化 Fork-Join 任务中调用了不可中断的阻塞 Zone C FFI。 | 将阻塞 FFI 委托给支持 `CancelSignal` 的有界工作 `port`。 | `P\|b<s>..<e>\|MaybeIncorrect\|<interruptible_port>` |
| `E-MEM-ORDERING-ILLEGAL` | 非法的原子内存序（如加载使用 `Release`、存储使用 `Acquire`，或 CAS 失败序强于成功序）。 | 加载使用 `Acquire`/`SeqCst`，存储使用 `Release`/`SeqCst`。 | `P\|b<s>..<e>\|MachineApplicable\|Ordering.Acquire` |
| `E-MEM-PAR-LINEAR-CAPTURE` | 并行 Fork-Join 分支捕获了同一个线性句柄或独占租约。 | 在 fork 前将资源拆分为互不相交的切片或句柄。 | `P\|b<s>..<e>\|MaybeIncorrect\|<disjoint_split>` |

## 7. `decide` 空洞与交互式合成（`04_decide` —— 4 个码）

| 诊断码 | 严重度 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :---: | :--- | :--- | :--- |
| `E-DECIDE-AMBIGUOUS` | Error | 严格 / Zone A `decide` 空洞允许两个不同见证（`M1 != M2`）。 | 利用报告的 `W\|` 见证加强外围 `always`/`keep` 约束，或显式写出表达式。 | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |
| `E-DECIDE-FUEL-EXHAUSTED` | Error | `decide` 求解器在证明唯一性或 UNSAT 前耗尽确定性 `Op-Count`/`rlimit` 燃料。 | 将约束简化为线性 `QF_IDL`/`QF_LIA` 或直接提供表达式。 | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |
| `E-DECIDE-UNSAT` | Error | 不存在满足当前活跃 `decide` 约束的表达式；随附 MARCO `M\|mus=[...]|mcs=[...]`。 | 放宽或修正所报告最小修正集（`mcs`）中的某一条子句。 | `P\|b<s>..<e>\|MachineApplicable\|<mcs_fix>` |
| `W-DECIDE-AMBIGUOUS` | Warning | 非严格 Zone B/C `decide` 空洞允许多个见证（`M1 != M2`）。 | 在运行 `giftc build`（会拒绝未闭合空洞）前收紧约束或填补空洞。 | `P\|b<s>..<e>\|MaybeIncorrect\|<explicit_expr>` |

## 8. 恒定时间安全与确定性运行时（`05_ct`、`05_runtime` —— 6 个码）

| 诊断码 | 子系统 | 严重度 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :---: | :--- | :--- | :--- |
| `E-CT-INDIRECT-CALL` | `05_ct` | Error | `.text.gift_ct` 恒定时间单元内出现间接调用或动态 `port` 分发。 | 替换为对经过审计的 CT 辅助函数的直接单态调用。 | `P\|b<s>..<e>\|MaybeIncorrect\|ct_helper(x)` |
| `E-CT-NO-HW-DIT` | `05_ct` | Error | 严格 CT 策略下目标 CPU 缺乏硬件数据无关时序支持（`DIT`/`DOITM`）。 | 切换至支持 DIT/DOITM 的 CPU 配置或显式选择纯软件 CT 策略。 | `P\|b<s>..<e>\|MaybeIncorrect\|--target <dit_target>` |
| `E-OBS-SECRET-LEAK` | `05_ct` | Error | `Secret<T>` 流入分支条件、内存索引、变延迟操作或可观测 I/O/遥测汇点。 | 使用无分支 `std.crypto` 原语（`ct_eq`、`CtSelect`）并对日志脱敏。 | `P\|b<s>..<e>\|MaybeIncorrect\|ct_select(mask, a, b)` |
| `W-SEC-TERMINATION-CHANNEL` | `05_ct` | Warning | Zone B（`M3` TINI 边界）检测到依赖秘密的循环终止次数。 | 在固定公开上界上迭代并经由 `CtSelect` 累加。 | `P\|b<s>..<e>\|MaybeIncorrect\|for i in 0..fixed_len { ... }` |
| `E-TIME-WALL-IN-DEADLINE` | `05_runtime` | Error | 在确定性 `within` 截止时间或超时中使用了 `UtcInstant` / 挂钟时间。 | 使用单调逻辑/虚拟时间（`std.duration`）设定截止时间与超时。 | `P\|b<s>..<e>\|MaybeIncorrect\|within 50ms { ... }` |
| `E-UPG-IDEMPOTENCY-EPOCH` | `05_runtime` | Error | `IdempotencyKey` 嵌入了 `code_epoch` 或与活跃 `EpochLens` 重放纪元不匹配。 | 从幂等键中移除 `code_epoch` 并提供经核验的 `EpochLens` 迁移适配器。 | `P\|b<s>..<e>\|MaybeIncorrect\|<epoch_free_key>` |

## 9. 形式化核验、`GFC3-v1`、Wall-2 TCB 与 DDC（`06_ddc`、`06_gfc3`、`06_tcb`、`06_verify` —— 15 个码）

| 诊断码 | 子系统 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- | :--- |
| `E-DDC-HASH-MISMATCH` | `06_ddc` | 多样化双编译检测到独立自举编译器间存在 1-bit SHA-256 不一致。 | 审计确定性构建标志（`SOURCE_DATE_EPOCH=0`、`--remap-path-prefix`）及非确定性映射迭代。 | `P\|b<s>..<e>\|MaybeIncorrect\|<repro_build_flags>` |
| `E-GFC3-BAD-HEADER` | `06_gfc3` | `GFC3-v1 Raw` 头部截断（<48B）、魔数错误（`GFC3RAW\0`）、版本非法或保留标志位非零。 | 使用匹配的 `giftc verify` 重新生成证书并检查传输完整性。 | `P\|b<s>..<e>\|MaybeIncorrect\|<regenerate_gfc3>` |
| `E-GFC3-FARKAS-SIGN` | `06_gfc3` | `FARKAS_I256` 步骤提供了负乘子（$\lambda_i < 0$）。 | 修正 Wall-1 证明发射，使全部 Farkas 乘子均为非负 `I256`。 | `P\|b<s>..<e>\|MaybeIncorrect\|<nonneg_farkas>` |
| `E-GFC3-MISSING-ANTI-TAUT` | `06_gfc3` | 缺少必需的 `REQ_ANTI_TAUT` 位、前提为空真（`UNSAT(P)`）或目标为重言式（`UNSAT(!G)`）。 | 确保前置条件可满足且后置条件非平凡（`w_sat` + `w_viol`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|always valid_dom: <sat_pred>` |
| `E-GFC3-OVERLONG-VARINT` | `06_gfc3` | `GFC3-v1` 流中出现非规范/过长 `PrefixVarint-4` 编码。 | 以低半字节非零的最短规范 `PrefixVarint-4` 形式编码每个整数。 | `P\|b<s>..<e>\|MaybeIncorrect\|<canonical_pv4>` |
| `E-GFC3-QUOTA` | `06_gfc3` | 证书超出 `64 MiB` 载荷上限或线性步数配额 `16 * (48 + payload_len)`。 | 将大型义务拆分为模块化 `keep` 引理，使每份证书满足配额。 | `P\|b<s>..<e>\|MaybeIncorrect\|<split_lemma>` |
| `E-GFC3-RES-CONS` | `06_gfc3` | `0b111 RES_CONS` 资源守恒检查失败或包含非法/重叠位图。 | 确保每次状态跃迁在 `I256` 算术下保持精确守恒。 | `P\|b<s>..<e>\|MaybeIncorrect\|keep conserved: <lhs> == <rhs>` |
| `E-GFC3-VC-MISMATCH` | `06_gfc3` | `target_sha256` / `GFC3-VC\0` 承诺与产物或第 1+2 节字节不匹配。 | 向 `gift-verifier --artifact` 传入精确匹配的产物或重新发射证书。 | `P\|b<s>..<e>\|MaybeIncorrect\|<matching_artifact>` |
| `E-MUX-EXT-MASK` | `06_tcb` | `gift-verdict-mux` 观测到未授权、越界（v1.0 中 `> 3`）或不匹配的 `invoked_ext_mask` 位。 | 针对相同产物摘要仅注册经批准的 `ABI-S3` 扩展（`0..=3`）。 | `P\|b<s>..<e>\|MaybeIncorrect\|<aligned_ext_mask>` |
| `E-TCB-OUT-DEGREE` | `06_tcb` | Wall-2 TCB crate 导入了第三方 crate 或超出依赖出度（`gift-tcb-core` MUST 为 0）。 | 从 Wall-2 `Cargo.toml` 清单中移除全部外部与 Wall-1 依赖。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_tcb_dep>` |
| `E-TCB-SELF-CERT` | `06_tcb` | 不受信任的 Wall-1（`giftc`）或 Zone B/C 组件尝试链接 TCB 或自签发 `Proven`。 | 由 Wall-1 发射 `GFC3-v1`，并仅从独立 `gift-verifier` 获取裁决。 | `P\|b<s>..<e>\|MaybeIncorrect\|<decouple_tcb>` |
| `E-TCB-UNSAFE` | `06_tcb` | Wall-2 内检测到 `unsafe`、缺少 `#![forbid(unsafe_code)]` 或可 panic 的索引/unwrap。 | 使用返回 `Result` 的带检查切片游标并强制 `#![no_std]` + `#![forbid(unsafe_code)]`。 | `P\|b<s>..<e>\|MaybeIncorrect\|slice.get(i)` |
| `E-VER-LAUNDER` | `06_tcb` | 跨分区或模块边界尝试证明或裁决洗白（`Unproved < Trust < Runtime < Dst < Proven`）。 | 以 Wall-2 `Proven` 回执消解被调方，或降级调用方的证据声明。 | `P\|b<s>..<e>\|MaybeIncorrect\|<downgrade_or_prove>` |
| `E-VER-WALLCLOCK-BANNED` | `06_tcb` | Wall-1/Wall-2 核验路径引用了挂钟系统调用（`SystemTime`/`Instant`）。 | 将挂钟检查替换为确定性 `Op-Count` / `step_quota` 预算。 | `P\|b<s>..<e>\|MaybeIncorrect\|<step_quota_check>` |
| `E-VER-EVIDENCE-LAUNDERING` | `06_verify` | 未经 Wall-2 认证的 `CoreReceipt` 即尝试将 `Unproved`/`Runtime` 证据升级为 `Proven`。 | 在声称 `Proven` 前生成经 Wall-2 核验通过的合法 `GFC3-v1` 证书。 | `P\|b<s>..<e>\|MaybeIncorrect\|<wall2_receipt>` |

## 10. 打包、许可证、测试与工作区 DAG（`08_pkg`、`08_testing`、`09_star11` —— 10 个码）

| 诊断码 | 子系统 | 触发摘要 | 修复提示 | `--llm-compact` 补丁模式 |
| :--- | :--- | :--- | :--- | :--- |
| `E-LIC-FORBIDDEN` | `08_pkg` | 依赖 SPDX 许可证超出免费商用开源白名单（`MIT`、`Apache-2.0`、`BSD`、`MPL-2.0`、`Unicode-3.0`）。 | 替换为白名单内的替代依赖并通过 SPDX 扫描。 | `P\|b<s>..<e>\|MaybeIncorrect\|<allowlisted_dep>` |
| `E-PKG-CAP-ESCAPE` | `08_pkg` | 高阶闭包或回调尝试将宿主能力偷渡至已授权包沙箱之外。 | 将能力使用限定于已授权包内部词法作用域并仅返回纯数据。 | `P\|b<s>..<e>\|MaybeIncorrect\|<return_pure_data>` |
| `E-PKG-CAP-EXCEEDED` | `08_pkg` | 包调用了超出其 `gift.toml` 清单或父级衰减能力策略的宿主效应。 | 移除未授权效应，或在 `gift.toml` 中显式声明并审计。 | `P\|b<s>..<e>\|MaybeIncorrect\|<declare_cap_in_toml>` |
| `E-PKG-CYCLIC-DEPENDENCY` | `08_pkg` | `E-MOD-PKG-CYCLE` 的兼容别名：包或工作区依赖图成环。 | 将共享类型提取至无环叶子包。 | `P\|b<s>..<e>\|MaybeIncorrect\|<break_pkg_cycle>` |
| `E-PKG-EFFECT-MISMATCH` | `08_pkg` | 依赖的 `GFI2-GUA` 效应签名超出了 `GFCAS2-Pkg` / `gift.lock` 中钉扎的上限。 | 审计依赖升级并拒绝意外效应升级，或在 `gift.toml` 重新审批。 | `P\|b<s>..<e>\|MaybeIncorrect\|<pin_effect_ceiling>` |
| `E-PKG-KEY-COLLISION` | `08_pkg` | 两个工作区包声明了相同的规范包键或域命名空间。 | 在 `gift.toml` 中分配全局唯一的包名。 | `P\|b<s>..<e>\|MaybeIncorrect\|name = "<unique_pkg>"` |
| `E-REGR-ORPHAN` | `08_testing` | 已录制的 `.gftr`（`GFTREC01`）回归轨迹未绑定至任何活跃测试或规约目标。 | 将 `.gftr` 文件绑定至活跃 `by Sim` 回归测试或移除过时轨迹。 | `P\|b<s>..<e>\|MaybeIncorrect\|<bind_gftr_test>` |
| `E-TEST-DOMAIN-LEAK` | `08_testing` | 生产 Zone A/B/C 模块引用了 `TestOnly` 条目（`by Test`/`Sim`/`Prop`/`Fuzz`/`Bench`）。 | 将 `TestOnly` 桩限定于 `*_test.gift` 或 `tests/`，并通过 `port` 适配器注入生产实现。 | `P\|b<s>..<e>\|MaybeIncorrect\|<prod_port_adapter>` |
| `E-TEST-ORPHAN-WHITEBOX` | `08_testing` | 白盒 `*_test.gift` 文件入度非零或缺少对应目标源码模块。 | 将共享辅助迁移至 `TestOnly` 支撑模块；禁止从其他文件导入 `*_test.gift`。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_test_import>` |
| `E-STAR11-COUPLING` | `09_star11` | 违反双墙无环工作区 DAG 的禁止跨 crate 依赖（Wall 1 -> Wall 2 或同层横向耦合）。 | 将共享原语下沉至更底层 crate，保持 Wall 1 与 Wall 2 严格解耦。 | `P\|b<s>..<e>\|MaybeIncorrect\|<remove_forbidden_dep>` <!-- lint-ignore: PROF-JARGON --> |
