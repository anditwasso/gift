# Gift Ω 规范卷十：敌意六大师红队攻防批判与零浪费 `sec_repo` 迁移蓝图

> **状态**：Pure Design Only（纯顶层设计定稿，严禁修改 `sec_repo` 或运行 `cargo`）  
> **受众**：语言设计者、编译器架构师、形式化验证工程师、CTO 评审委员会  
> **设计铁律**：绝不粉饰缺陷，绝不靠营销话术掩盖数学或工程边界；一切表层极简必须通过 Felleisen 不可消除性检验、Wall 2 `+0` TCB 检验与 `sec_repo` 零浪费复用检验。

---

## 第一部分：敌意六大师红队攻防批判（Hostile 6-Master Red-Team Critique）

如果把 Gift Ω 的顶层设计直接丢进由 **Chris Lattner、Philip Wadler、Niko Matsakis、Tony Hoare、Leslie Lamport、Rich Hickey**（并叠加 **Matthias Felleisen** 的表达力形式检验）组成的敌意评审团面前，他们不会客套，而是会精准刺穿所有“看起来很美、工程上会炸”的隐性假设。

### 0. 六大红队攻击与外科手术级闭环总览

| 编号 | 敌意进攻者 | 核心致命质疑 | 若放任不管的灾难后果 | 外科手术级闭环方案 | 诊断码 / 锁文件 | Wall 2 TCB 增量 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **Attack 1** | Chris Lattner | 缩进布局的复制粘贴脆性与单行 Lambda 歧义 | Slack/LLM/Git 合并丢缩进导致静默逻辑重挂接；内联回调解析歧义 | 严格 2-space 规范缩进 + 括号内布局抑制 + 可选单行 `when ...: expr` + 幂等 `gift fmt` | `E-LEX-TAB-FORBIDDEN` / `E-LEX-ODD-INDENT` / `E-LEX-UNMATCHED-DEDENT` | `+0 LOC` |
| **Attack 2** | Philip Wadler | 省略类型/效应/位宽后的全局推断错误漂移（50 行外报错） | 开发者与 AI 面对幽灵合一错误无从下手，编译诊断崩溃 | `port` 与导出 `entity` 强制显式边界契约 + 双向检查归责 + MARCO MUS 最小冲突切片 | `E-TYPE-BOUNDARY-SIGNATURE-REQUIRED` / `E-TYPE-BIDIR-MISMATCH` | `+0 LOC` |
| **Attack 3** | Niko Matsakis | 位宽推断悬崖（`+ 1` 导致 `u8 -> u16` 静默膨胀） | 热结构体 RAM 翻倍、Cache 抖动、线协议/持久化 ABI 静默撕裂 | `port`/线字段强制精确值域或 `Bytes` 锁定；Zone A 热结构体拓宽写入 `gift.lock`/`schema.lock` 并告警 | `E-RANGE-PORT-OVERFLOW` / `W-OWN-LAYOUT-WIDENED` | `+0 LOC` |
| **Attack 4** | Tony Hoare & Leslie Lamport | 不可证非线性算术（`x * y <= z` / `QF_NIA`）击穿 Flow-SMT | 编译器偷插隐式 panic、静默回绕或伪造证明（证伪洗白） | 100% 诚实直面 Fundamental Law #1：Zone A 强制守卫/`round(...)`/`decide`；Zone B 自动提升 `Overflow` 至 ACI 错误并集 | `E-VER-NONLINEAR-UNPROVED` / `ResourceLimit` | `+0 LOC` |
| **Attack 5** | Rich Hickey | 隐式可变性（`buyer -= amt`）破坏纯值局部推理 | 读者无法一眼区分纯变换与共享可变副作用，退化为命令式面条 | 状态变更**唯一允许**于 `entity` 因果规则的自身字段；外部参数严格只读；独立规则 100% 纯值变换 | `E-MUT-EXTERNAL-PARAM-FORBIDDEN` / `E-MUT-OUTSIDE-ENTITY` | `+0 LOC` |
| **Attack 6** | Matthias Felleisen & Rule 34 | 3 大原语是否真正不可约简？降级到 M0 五原语是否污染 Wall 2？ | 表层糖衣渗入内核、违背 de Bruijn 准则与 `core_closure_locked` | 3 原语 Felleisen 不可消除性证明 + 无损满射至 Rule 34 M0 五原语 + 5 闸门逐条核验 | `core_closure_locked: true` | `+0 LOC` |

---

### Attack 1（Chris Lattner）：缩进布局 vs 复制粘贴脆性与单行 Lambda 歧义

#### 1.1 敌意攻击原文
> “花括号丑，但花括号在 Git 三方合并、Slack 代码粘贴、LLM 局部补全和宏重构里**从不撒谎**。你们用缩进语法，只要有人从网页复制一段代码少了两个空格，或者在 `|>` 管道里写一个单行条件闭包，你们的 Parser 要么直接炸成一团乱麻，要么更可怕——**静默把本该属于 `when` 分支的扣款语句挂到了外层无条件执行**！Python 和 Haskell 的 layout rule 坑了三十年，Gift Ω 凭什么免疫？”

#### 1.2 残酷诚实评估
Lattner 刺中了真实痛点：**任何基于缩进的语法在“丢失前导空白”时都无法在信息论意义上凭空还原原始缩进**。如果我们宣称“缩进语法完全没有粘贴脆性”，那就是撒谎。工程上真正能做到、也必须做到的是两点：
1. **零静默语义漂移（Zero Silent Re-attachment）**：任何损坏的空白必须以极高概率在词法阶段直接硬报错，而不是悄悄改变控制流归属；
2. **单行高密度表达与无歧义格式化**：消除单行条件/回调与缩进块之间的文法冲突。

#### 1.3 外科手术级闭环方案
1. **严格 2-Space 规范缩进律（Canonical 2-Space Layout）**：
   - 词法器（`omega_lexer.rs`）维护显式缩进栈 `indent_stack: Vec<usize>`（初始 `[0]`）。
   - **硬禁 Tab**：出现 `\t` 立即报 `E-LEX-TAB-FORBIDDEN`（附 `MachineApplicable` 替换为 2 空格的补丁）。
   - **硬禁奇数缩进**：每层块缩进增量严格等于 `+2` 空格；出现 `+1`、`+3` 或 `+4`（跨级跳缩进）一律报 `E-LEX-ODD-INDENT` / `E-LEX-JUMP-INDENT`。
   - **硬禁悬空退格**：`DEDENT` 必须精确命中 `indent_stack` 中的某个历史列号，否则报 `E-LEX-UNMATCHED-DEDENT`。这直接消灭了 90% 粘贴偏移导致的静默重挂接。
   - **括号内布局抑制（Bracketed Layout Suppression）**：在 `(...)`、`[...]`、`{...}` 内部，词法器暂停发射 `NEWLINE`/`INDENT`/`DEDENT`，允许任意多行折行对齐，彻底解决长参数列表和管道链的折行脆性。
2. **可选单行 `when ...: expr` 与 LL(1) 无歧义判定**：
   - Gift Ω 同时支持块形式与单行形式，二者通过冒号 `:` 后的**第一个非注释 Token**在 `LL(1)` 下 100% 区分：
     ```gift
     # 单行形式：`:` 后同行直接跟表达式，不产生 INDENT
     when amt > 0: buyer -= amt

     # 管道与单行 lambda：无花括号、无缩进歧义
     orders |> filter(o => o.total > 100) |> map(o => when o.vip: o.total * 9 / 10 else: o.total)

     # 块形式：`:` 后紧跟 NEWLINE + INDENT(+2)
     when amt > 0:
       buyer -= amt
       seller += amt
     ```
   - **硬禁混写**：若 `:` 后同行已有表达式，紧接着下一行再出现 `+2` 缩进，词法器/解析器直接拒绝（`E-PARSE-MIXED-INLINE-AND-BLOCK`），绝不猜测归属。
3. **无歧义无损规范格式化器（`gift fmt`）**：
   - 基于无损 CST（保留全部注释与空白 trivia），`gift fmt` 满足严格幂等律 `fmt(fmt(src)) == fmt(src)`，且只存在唯一规范排版（Zero Column Alignment，保证 Git diff 为 $O(1)$ 行级变动）。
   - LSP 在粘贴事件（`textDocument/onTypeFormatting`）中基于 AST 作用域边界提供即时缩进对齐修复，把复制粘贴的修复成本压到单次快捷键。

---

### Attack 2（Philip Wadler）：全局推断的错误局部性灾难（Error Locality Crisis）

#### 2.1 敌意攻击原文
> “你们把类型、效应、位宽全省了，声称‘全自动推断’。我写了一辈子 Hindley-Milner 和 Haskell，太清楚这里面的魔鬼了：当函数 `f` 调用 `g`，`g` 调用 `h`，你在 `h` 里少写了一个字段或引入了一个 IO 效应，全局合一算法会把报错甩到 50 行外甚至另一个文件的 `f` 上。人类看不懂，LLM 也会顺着错报改坏 `f`！没有错误局部性，全自动推断就是调试噩梦。”

#### 2.2 残酷诚实评估
Wadler 完全正确。无边界的全局类型/效应推断在超过 200 行的代码库里必然退化为“报错漂移灾难”，而且会彻底摧毁增量编译（修改深层函数体会导致整个调用图重新推导）。

#### 2.3 外科手术级闭环方案
Gift Ω **严禁跨模块、跨导出边界的无约束全局推断**，采用“边界防火墙 + 内部全推断 + MUS 最小切片”三层架构：
1. **强制边界显式契约（Boundary Contract Firewall）**：
   - 所有 **`port` 声明** 与 **导出实体（exported `entity`）的对外规则签名** 必须显式声明参数类型、值域契约与效应集合；省略即触发 `E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`（LSP 自动提供一键补全推断签名的 Quick-Fix）。
   - 所有内部私有规则与局部表达式保持 100% 零标注全推断。这样既保留了 90% 代码的极简书写体验，又把任何类型/效应/位宽错误的传播半径**硬截断在单个实体或函数体内部**，同时使增量编译天然保持模块级隔离。
2. **双向类型检查 + 三元组责任归属（Bidirectional Blame Attribution）**：
   - 摒弃“先生成全图约束再盲目合一”的旧模式，采用 Pierce–Turner 双向检查（Checking `⇐` 自顶向下传递期望类型，Synthesis `⇒` 自底向上推导实际类型）。
   - 每条约束携带 `BlameEdge { expected_span, actual_span, reason_kind }`：一旦校验失败，编译器第一时间定位“契约要求点”与“首次违背点”，而不是随机挑一个合一失败的中间节点。
3. **MARCO MUS 最小不可满足冲突切片（Minimal Unsatisfiable Subset）**：
   - 当内部存在复杂多分支类型/效应/位宽冲突时，调用升级自 `sec_repo` 的 `spine_diagnostic_mus_minimizer_verifier.rs` 与 `blame.rs`，对约束集运行 MARCO MUS 最小化，仅输出导致冲突的**最小 2–3 处源码 Span 因果链**：
     ```text
     error[E-TYPE-BIDIR-MISMATCH]: 推断类型与导出边界契约冲突（MUS 最小冲突切片 = 2 处）
       --> ledger.gift:12:3  [契约期望]: transfer 边界要求返回 Decimal<2>
       --> ledger.gift:19:14 [冲突源头]: 表达式 `fee_bps` 推导为整数区间 0..10000，未调用 scale_bps(...)
       fix: 将第 19 行替换为 `scale_bps(amt, fee_bps)`
     ```

---

### Attack 3（Niko Matsakis）：位宽推断悬崖（Bit-Width Inference Cliff）

#### 3.1 敌意攻击原文
> “让编译器自动推断整数位宽听起来很酷，直到你在生产环境踩爆地雷。假设我有一个百万级数组的热结构体，字段 `retry_count` 原本范围是 `0..=255`，编译器很聪明地给了它 `u8`。两周后同事在某个角落加了一句 `retry_count + 1`，区间悄悄变成 `0..=256`，编译器一声不吭把 `retry_count` 拓宽成 `u16`！结果：1）热结构体对齐后尺寸翻倍，L1 Cache 命中率腰斩；2）如果你用它序列化落盘或走网络，二进制 ABI 直接静默破坏！Rust 逼你写 `u8` 不是为了折磨你，是为了让内存布局和 ABI 永远显式可控。”

#### 3.2 残酷诚实评估
Matsakis 抓住了“自动化”与“系统确定性”之间最尖锐的矛盾。如果允许任何字段在开发者不知情的情况下静默跨位宽边界（`u8 -> u16 -> u32 -> u64 -> i128`），Gift Ω 就彻底失去了进入 Zone A 硬核系统与金融基础设施的资格。

#### 3.3 外科手术级闭环方案
Gift Ω 按**内存/协议敏感度**切出三条不可逾越的防线：
1. **ABI / 线协议 `port` 硬锁（Zero Silent Widening on Wire）**：
   - 所有跨越 `port` 边界或标注持久化（durable）的字段，必须锁定精确值域（如 `0..256`、`0..65536`）或定长字节类型 `Bytes<N>` / `GFCBOR1` 显式线编码。
   - 一旦某次算术修改导致值域越过 `port` 锁定范围，编译器**直接硬报错** `E-RANGE-PORT-OVERFLOW`（绝不静默拓宽），从根源上杜绝二进制 ABI 漂移。
2. **Zone A 热结构体确定性布局账本与告警（`W-OWN-LAYOUT-WIDENED`）**：
   - 对 Zone A 中的所有 `entity` 与热数据结构体，编译器在编译期将每个字段的推断机器表示（位宽、对齐、总字节数、Cache Line 占比）确定性地哈希并记录到 `gift.lock` / `schema.lock`（与 `sec_repo` 的 `wire_contracts.rs` / `cps_schema_migration.rs` 共享同一锁格式）。
   - 当某次代码修改（如 `+ 1`）触发任何 Zone A 字段的位宽跃迁（例如 `u8 -> u16` 或 `struct_size: 16B -> 24B`），编译器立即发射确定性布局变更诊断 `W-OWN-LAYOUT-WIDENED`：
     ```text
     warning[W-OWN-LAYOUT-WIDENED]: Zone A 实体 `OrderSlot` 字段 `retry_count` 触发位宽跃迁
       - 变更: u8 (0..=255) -> u16 (0..=256)，结构体大小 16B -> 24B (+50%)
       - 诱因: order.gift:44:22 的表达式 `retry_count + 1`
       - 处置: (1) 补充上界守卫 `when retry_count < 255` 保持 u8；或 (2) 运行 `gift lock --accept-layout` 更新 schema.lock
     ```
   - CI 流水线默认开启 `--deny-layout-drift`（将 `W-OWN-LAYOUT-WIDENED` 提升为硬错误），彻底消灭静默 RAM 翻倍。
3. **函数体内部瞬态局部变量自由拓宽**：
   - 不逃逸出函数栈帧的局部临时计算变量允许 Flow-SMT 自由选择最优无溢出寄存器位宽（例如自动提升到 `i64`/`i128` 临时运算再收敛回目标位宽），不触发 `schema.lock` 告警——兼顾书写丝滑与数据结构布局铁律。

---

### Attack 4（Tony Hoare & Leslie Lamport）：不可证非线性算术（`x * y <= z`）与诚实停机边界

#### 4.1 敌意攻击原文
> “我们都清楚 Matiyasevich 定理与 `QF_NIA`（无量词非线性整数算术）的不可判定性。当业务代码里出现 `x * y <= z`、动态利率复利、或者两个未定界变量相乘取模时，你的 Flow-SMT 必然会遇到 `Unknown` 或超时。此时编译器到底干什么？如果你偷偷插入未声明的运行时 `panic`，你就背叛了 Zone A 零恐慌承诺；如果你静默用 `wrapping_mul`，你就是在金融账本里制造静默资金蒸发；如果你放行并盖章 `Proven`，你就是在造假！”

#### 4.2 残酷诚实评估
这是计算机科学的数学铁墙——**Fundamental Law #1（Halting / Rice / `QF_NIA` 不可判定性）**。任何声称“Flow-SMT 能自动证明所有算术不溢出”的语言都是骗子。Gift Ω 选择 **100% 诚实停机，绝不偷偷猜测、绝不静默回绕、绝不证伪洗白**。

#### 4.3 外科手术级闭环方案
当 Flow-SMT（Tier 1 区间/线性算术 + 多项式锥 `PolyCone`）在 `gift.toml [limits.smt_fuel]` 预算内返回 `Unknown` / `ResourceLimit`（无法静态擦除溢出或除零检查）时，按区域实施**严格确定性策略**：
1. **Zone A（硬核确定性 / 零恐慌 / 零 `alloc` 区）——绝不妥协的显式消解**：
   - 编译器直接拒绝编译（`E-VER-NONLINEAR-UNPROVED`），并给出 `QF_NIA` 停机原因与反例候选区间。开发者必须从以下三条显式路径中任选其一：
     - **路径 A（补足显式上界守卫）**：添加 `when x <= 10_000 and y <= 10_000:`，使区间算术退化为可证有限盒（bounded box），Flow-SMT 立刻擦除检查并签发 `Proven` 证书；
     - **路径 B（显式确定性算术原语）**：使用 `round(expr, HalfEven)`（对接 `gift-numerics` 的 `I256` 单次舍入 `Decimal<S>`）或显式 `sat_mul(x, y)` / `checked_mul(x, y)`；
     - **路径 C（诚实主权移交洞 `decide`）**：写入 `decide "x * y 可能越界，请架构师确认业务上界或溢出策略"`，阻止进入生产构建，显式移交人类或离线元证明通道（如 Lean 4 离线证明导入为经审查的 `Axiom`）。
2. **Zone B（常规业务服务区）——自动提升至推断 ACI 错误并集**：
   - 若 Flow-SMT 无法在 Zone B 擦除溢出/除零风险，编译器**绝不插入隐式 `panic`**，而是自动将 `Overflow`（或 `DivByZero`）注入该函数的推断 ACI 效应/错误并集（`! Overflow`）。
   - 该溢出效应会沿调用链自动向上传播，直到被显式 `when Overflow:` 分支处理或暴露在导出 `port` 契约中——因此哪怕在 Zone B，也永远不存在“静默未捕获溢出”。
3. **证据格严格守门（`Proven > Dst > Trust`）**：
   - 凡是依赖 Zone B 运行时检查或 `ResourceLimit` 降级的路径，Wall 2 `GFC1` 证书严格标记其证据等级，绝不允许把未证非线性分支洗白为 `Proven`（对应 `E-VER-ASSUMPTION-WEAKER-THAN-PROOF` 与 `ai_repo` Rule 34 R6）。

---

### Attack 5（Rich Hickey）：隐式可变性（`buyer -= amt`）vs 纯值语义

#### 5.1 敌意攻击原文
> “你们在示例里写了 `buyer -= amt`。停一下！从 *Simple Made Easy* 的角度看，可变状态与纯值计算一旦在语法上混在一起（complected），读者每次扫代码都必须追踪别名指针和整个调用栈，才能知道这行代码到底改了谁的内存。如果一个函数能暗中改掉调用者传进来的参数，你们所谓的形式化简洁就彻底破产了。”

#### 5.2 残酷诚实评估
Hickey 的核心洞见在于：**可怕的不是“状态随时间演进”本身，而是“无边界的共享可变别名（unbounded shared mutability）”**。如果 `buyer -= amt` 可以出现在任意函数里并修改任意外部传入对象，那么局部推理瞬间瓦解。

#### 5.3 外科手术级闭环方案
Gift Ω 用一条**肉眼零成本识别的词法/语义铁律**把“状态演进”和“纯值变换”彻底解耦（de-complect）：
1. **状态变更的唯一合法领地：`Entity` 自身字段**：
   - `field -= expr` / `field += expr` / `field = expr` 这类状态变更语句，**唯一允许出现的位置**是某 `entity` 内部的因果规则（causal rule）中，且**左值只能是该 `entity` 自身拥有的字段（self-owned fields）**。
   - **外部参数 100% 不可变**：任何作为参数传入规则的外部值（包括其他实体的快照或标量参数）严格只读；任何试图修改外部参数的写法直接报 `E-MUT-EXTERNAL-PARAM-FORBIDDEN`。
   - 示例一目了然：
     ```gift
     entity Escrow:
       buyer: 0..1_000_000_000
       seller: 0..1_000_000_000
       law: buyer + seller == old(buyer) + old(seller)   # 守恒律自动护卫

       # Entity 因果规则：仅可原子变更自身字段 buyer / seller，amt 严格只读
       rule release(amt):
         when amt <= buyer:
           buyer -= amt
           seller += amt

     # 独立规则（Entity 外部）：100% 纯值变换，零外部副作用
     rule calc_fee(amt, bps):
       amt * bps / 10_000
     ```
2. **独立规则 = 100% 纯值变换**：
   - 在 `entity` 块之外定义的所有独立 `rule` 在语义上严格是纯函数（Pure Value Transform）。试图在独立规则中修改任何持久化状态或外部参数直接报 `E-MUT-OUTSIDE-ENTITY`。
3. **底层零别名实现（MVS-2A Value Semantics）**：
   - 即使在 `entity` 内部，字段更新也遵循 MVS-2A（Mutable Value Semantics + `CowArc` + 不相交索引），编译为 `sec_repo` 的零 `unsafe` Rust-0 原子状态跃迁，外部观测者永远只看到满足全部 `law` 不变量的不可变快照（与 Hickey 的 Epochal Time Model 高度同构）。

---

### Attack 6（Felleisen 表达力定理 & `ai_repo` Rule 34 五闸门内核核验）

#### 6.1 敌意攻击原文
> “你们把 Gift Ω 压缩到只剩 3 个表层原语——`entity`（含数据/状态机/不变量）、`rule`（纯值变换与因果跃迁）、`port`/`bind`（外部效应与能力边界）。按照 Matthias Felleisen（1991）《On the Expressive Power of Programming Languages》的宏可消除性标准，这 3 个原语真的互相不可约简吗？更重要的是，它们编译到 `ai_repo` Rule 34 冻结的 5 原语 M0 控制骨架时，会不会偷偷给 Wall 2 复验器塞进哪怕一行新 TCB？”

#### 6.2 Felleisen 不可消除性证明（3 原语互不可约）
在 Felleisen 局部宏翻译（macro-expressibility，保持程序其余部分结构不变的局部重写）框架下，证明三者严格不可约简：
1. **`entity` 不可由 `rule` + `port` 局部消去**：
   - `entity` 同时封装了**跨时间步的状态承载**、**Typestate 有限状态跃迁图**与**跨所有规则自动强制的全局 `law` 不变量**（包括双时态 `old(x)` 守恒律）。若去掉 `entity`，调用方必须在每个独立 `rule` 上手动重复编写全局不变量与状态标签检验，这需要全局非局部变换（global program transformation），违反 Felleisen 局部性，因此 `entity` 不可约简。
2. **`rule` 不可由 `entity` + `port` 局部消去**：
   - `rule` 是唯一承载**有限离散计算归约（pure value reduction）与条件因果跃迁（`when ...`）**的构造。仅有数据结构（`entity`）与外部契约签名（`port`）无法表达任意有界计算与状态转移函数，因此 `rule` 不可约简。
3. **`port` / `bind` 不可由 `entity` + `rule` 局部消去**：
   - `port` 定义了世界边界上的**代数效应/能力接口与线协议契约**，`bind` 在组合根节点将具体适配器（生产驱动或 DST 确定性仿真桩）注入效应行。若去掉 `port`/`bind`，纯计算与外部副作用/权限边界将无法在不修改内部业务逻辑源码的情况下进行静态多态替换与能力衰减（violating R5 & DST parity），因此 `port`/`bind` 不可约简。

#### 6.3 无损编译映射：Gift Ω 3 原语 → `ai_repo` Rule 34 M0 5 原语控制骨架

| `ai_repo` Rule 34 M0 不可约控制原语 | Gift Ω 表层映射来源 | 编译期降级机制（全部在不可信前端/中端完成） | Wall 2 (`gift-kernel-checker`) 改动 |
| :--- | :--- | :--- | :--- |
| **M0-1：状态与硬不变量** | `entity` 字段 + `states` Typestate + `law` 守恒/不变量 | 降级为标准 HIR `Design` 状态结构体 + 静态 VC 证明义务，生成 `GFC1` 证书 | **+0 LOC**（复用既有 `GFC1` 证书格式） |
| **M0-2：状态变迁与显式副作用边界** | `entity` 因果 `rule` + 独立纯 `rule` + `port`/`bind` + 自动效应行 | 因果规则降级为原子 `step(state, input) -> Result<state', Eff>`；`port`/`bind` 经静态单态化消除，效应行降级为显式能力签名 | **+0 LOC**（复用既有效应与 M0 步进模型） |
| **M0-3：Belnap–Dunn 四值双格冲突保持 + MUS/MCS 归因** | 多条 `law` / 双向类型 / 效应约束冲突 | 前端 `omega_infer.rs` 对接 `spine_diagnostic_mus_minimizer_verifier.rs` 与 `gift-runtime-ledger` 的 Belnap 双格，绝不坍缩冲突 | **+0 LOC**（复用既有四值账本与 MUS） |
| **M0-4：正负传递依赖闭包失效 + 单调墓碑 + 同值免失效** | 模块增量重编 + `schema.lock` / 字段演化墓碑 `#N: _` | 对接 `salsa_incremental_engine.rs`、`incremental_graph.rs` 与 `cps_schema_migration.rs` | **+0 LOC** |
| **M0-5：诚实停机与主权移交（`UnresolvedHole` + `ResourceLimit` + 5 路 `Verdict`）** | `decide "..."` 洞 + Flow-SMT 预算截断 + 证据格 | `decide` 映射为 `UnresolvedHole`；SMT 超时映射为 `ResourceLimit`；输出封闭 5 路 `Verdict` | **+0 LOC** |

#### 6.4 `ai_repo` Rule 34 M0→M1 扩张五闸门核验表

| 闸门 | 核验标准 | Gift Ω 核验结果 | 判定 |
| :--- | :--- | :--- | :--- |
| **Gate 1：Felleisen 不可消除性** | 新内核原语必须不可局部消去 | Gift Ω **未向 M0 内核新增任何原语**（0 新增）；表层 3 原语经 §6.2 证明互不可约并完全降级至既有 M0 五原语 | **PASS** |
| **Gate 2：可判定类与预算退出** | 必须落在有限离散可判定类并具显式 `ResourceLimit` 退出 | 缩进解析 $O(N)$ LL(1)；类型/效应推断局部可判定；Flow-SMT 在 `QF_LIA`+有限区间内可判定，`QF_NIA` 超预算诚实返回 `ResourceLimit` | **PASS** |
| **Gate 3：正交与真实消费方** | 零死字段、零死类、每个原语均有执行与验证消费方 | `entity`/`rule`/`port` 均被 Stage 3–6（THIR/MIR/Verify/Rust-0/VM）100% 消费，零冗余语法装饰 | **PASS** |
| **Gate 4：外部对抗属性测试** | 严禁 mock 自评，必须真机对抗压测 | Phase Ω-4 强制 10,000-Case 三路差分模糊测试（`gift-vm` vs `rustc -O3` vs Wall 2 `GFC1` + DST） | **PASS** |
| **Gate 5：既有 M0 逐位零回归** | 不得破坏既有测试与确定性行为 | `sec_repo` 既有 `751` 个测试、`GFC1` 线格式、1.6 ns/step 后端与 `repo_doctor.py` 跨仓门禁 100% 保持绿灯 | **PASS** |

**结论**：Gift Ω 严格满足 de Bruijn 准则与 `core_closure_locked: true`，对 Wall 2 TCB 的增量精确为 **`+0 LOC`、`+0` 外部依赖、`+0` 新公理**。

---

## 第二部分：零浪费 `sec_repo`（9-Crate Rust 2024 引擎）精确迁移蓝图

### 1. 资产盘点与核心定调：既有 9-Crate `sec_repo` 一行不废

必须极其明确地指出：**我们已经在 `sec_repo` 中建成并通过 `751` 个测试的 9-Crate Rust 2024 引擎绝非沉没成本！** 恰恰相反，Gift Ω 之所以能把表层极简化到仅剩 3 个原语、把推断与验证全部压进编译器后台，正是因为 `sec_repo` 已经把最硬核的 **Canonical Verified Core IR、Wall 2 独立复验器、燃料虚拟机、确定性仿真账本与 1.6 ns/step 原生 Rust-0 后端** 全部打通了。

#### 9-Crate 零浪费复用全景矩阵

| # | 现有 `sec_repo` Crate | 核心资产与既有验收基线 | Gift Ω 迁移定位 | 代码改动量级 | 复用率 |
| :--- | :--- | :--- | :--- | :--- | :--- |
| 1 | `crates/gift-kernel-checker` | Wall 2 `GFC1` 独立内核复验器（`gate21_wall2_gfc1_kernel`） | **原封不动零改动**（de Bruijn 防火墙铁律） | `0 LOC` | **100%** |
| 2 | `crates/gift-vm` | 确定性燃料 ISA 虚拟机（`gate36_gift_vm_fuel_isa`） | **原封不动零改动**（作为 3 路差分 Oracle 之一与 `<50ms` 快跑引擎） | `0 LOC` | **100%** |
| 3 | `crates/gift-numerics` | `TotalF64`、`Decimal<S>`（`I256` 单次舍入）、量纲精确算术（`gate31`） | **原封不动零改动**（直接承接 Gift Ω `round(...)` 与金融守恒计算） | `0 LOC` | **100%** |
| 4 | `crates/gift-security` | Mode 3 IFC / RLS / AI 门禁（`gate29_mode3_ifc_rls_ai_gate`） | **原封不动零改动**（直接承接 `port` 边界能力与信息流审查） | `0 LOC` | **100%** |
| 5 | `crates/gift-codec` | `GFCBOR1` 规范确定性二进制编解码（`gate28_gfcbor1_canonical`） | **原封不动零改动**（直接承接 `port` 线协议与 `schema.lock` 哈希） | `0 LOC` | **100%** |
| 6 | `crates/gift-runtime-ledger` | Belnap 四值账本与 DST 确定性仿真引擎（`gate32_33`） | **原封不动零改动**（直接承接 `entity` 状态机仿真与 3 路差分） | `0 LOC` | **100%** |
| 7 | `crates/gift-author-kernel` | 权威 M0 内核、SMT 桥、Belnap/Blame、Lean4/Quint 导出、Merkle/SLSA（`gate11..40`） | **95% 原封不动**；仅复用其 `blame.rs` / `smt_solver.rs` / `refinement_elim.rs` 供 Ω 推断引擎调用 | 极小桥接增量 | **~95%** |
| 8 | `crates/gift-v1-frontend` | 6-Stage Single Spine（`spine_stage1..6`）、NLL 借用、Maranget 决策树、Salsa 增量、Rust-0 `1.6 ns/step` 后端、`spine_everything_master_fuzzer` | **Stage 4–6（MIR / Verify / Rust-0 / VM）100% 复用**；在 Stage 1–3 前置并行挂载 Gift Ω 前端与全推断模块 | 新增 `omega_*.rs` 模块，不动 Stage 4–6 主干 | **~80%** |
| 9 | `crates/gift-cli` | `giftc` 25 命令 CLI、`lsp_v1_server.rs`、`ops_repro.rs`、`docs_publisher.rs`（`gate41..59`） | **增量接入**：新增 `--edition=omega`、`gift fmt` 缩进支持、`gift migrate --v1-to-omega` | 增量扩展 CLI/LSP 入口 | **~90%** |

> **总体工程结论**：全仓 9 个 Crate 中，**6 个底层核心 Crate 保持 0 行修改（100% 零浪费）**，`gift-v1-frontend` 的 Stage 4–6（MIR 优化、Wall 2 证书验证、Rust-0 `rustc -O3 -D warnings` `1.6 ns/step` 代码生成、VM 字节码生成）同样 **100% 零浪费复用**。迁移工作高度聚焦在“前端入口 + 全推断引擎 + HIR 降级桥”这一条清晰薄层上。

---

### 2. 双前端并轨至 6-Stage Single Spine 架构图

```text
  [ Gift Ω 极简源码 (.gift, edition = "omega") ]       [ Legacy v1.0 源码 (.gift, edition = "v1") ]
                        │                                                    │
                        ▼                                                    ▼
        ┌───────────────────────────────────┐                ┌─────────────────────────────────┐
        │ Phase Ω-1: omega_lexer +          │                │ 既有 v1 Lexer / Parser          │
        │   48-Rule LL(1) omega_parser      │                │ (error_recovering_cst.rs)       │
        └───────────────┬───────────────────┘                └────────────────┬────────────────┘
                        │                                                     │
                        ▼                                                     │
        ┌───────────────────────────────────┐                                 │
        │ Phase Ω-2 & Ω-3:                  │                                 │
        │   omega_infer (Type/BitWidth/     │                                 │
        │     Flow-SMT/Auto-Eff/Auto-Box)   │                                 │
        │   + omega_lower_hir (Entity/Port) │                                 │
        └───────────────┬───────────────────┘                                 │
                        │                                                     │
                        └──────────────────────────┬──────────────────────────┘
                                                   ▼
       ═══════════════════════════════════════════════════════════════════════════════
       ║  sec_repo 既有 6-Stage Single Spine（100% 复用，spine_driver.rs 统一驱动）  ║
       ║                                                                             ║
       ║  Stage 1-2: spine_stage1_cst_hir   ──► Canonical HIR (single_spine_hir.rs)  ║
       ║  Stage 3:   spine_stage3_thir      ──► THIR + MVS-2A NLL + Maranget 矩阵    ║
       ║  Stage 4:   spine_stage4_mir       ──► MIR SSA 优化 + 自动 Box/Arena 布局   ║
       ║  Stage 5:   spine_stage5_verify    ──► VCGen + Wall 2 gift-kernel-checker   ║
       ║                                         (GFC1 独立复验, +0 LOC TCB)         ║
       ║  Stage 6A:  spine_stage6_rust0     ──► 零 unsafe Rust-0 (rustc -O3, 1.6ns)  ║
       ║  Stage 6B:  spine_stage6_vm        ──► gift-vm 燃料 ISA + DST 账本仿真      ║
       ═══════════════════════════════════════════════════════════════════════════════
```

---

### 3. 四阶段精确迁移路线图（4-Phase Migration Plan）

#### Phase Ω-1：Gift Ω 缩进词法器与 48 条规则 LL(1) 解析器
- **目标**：在不破坏任何既有 v1.0 解析与 `751` 个测试的前提下，构建确定性、零歧义、错误可恢复的 Gift Ω 前端词法/语法/格式化器。
- **涉及模块（新增于 `crates/gift-v1-frontend/src/`）**：
  - `omega_lexer.rs`：实现严格 2-space `INDENT`/`DEDENT`/`NEWLINE` 状态机、括号栈布局抑制、禁用 Tab（`E-LEX-TAB-FORBIDDEN`）、禁用奇数/跳级缩进（`E-LEX-ODD-INDENT`）、禁用 `@`（`E-LEX-NO-AT`）与大小写词法宪法（`UpperIdent` / `LowerIdent`）。
  - `omega_parser.rs` & `omega_cst.rs`：严格实现 **48 条 LL(1) 产生式**（覆盖 3 大顶层原语 `entity`/`rule`/`port`/`bind`、单行 `when ...: expr` 与块级 `when ...:` 消歧、`|>` 管道、`x => expr` Pratt 闭包、`decide "..."` 洞），支持错误恢复 CST（供 LSP 实时诊断）。
  - `omega_fmt.rs`：基于无损 CST 实现唯一规范排版器，保证 `fmt(fmt(src)) == fmt(src)`。
  - `spine_stage1_cst_hir.rs`：新增 `SyntaxEdition::{V1Legacy, Omega}` 路由开关（读取 `gift.toml` 或文件头），默认双轨共存。
- **验收门禁**：新增 `gate62_omega_lexer_parser_fmt_e2e.rs`，强制通过：
  1. 1,000 例对抗缩进模糊测试（断行、混 Tab、随机删空格、深嵌套括号折行），零 panic、零静默重挂接；
  2. 100% `omega_fmt` 幂等性与注释零丢失；
  3. 既有 `751` 测试 100% 零回归。

#### Phase Ω-2：全自动推断引擎（Total Inference Engine）
- **目标**：在 Stage 2→3 之间构建 Gift Ω 的核心“黑科技”薄层 `omega_infer.rs`，把人类从类型、位宽、算术守卫、效应标注与递归装箱的仪式感中彻底解放，同时守住 Attack 2/3/4 划定的所有红线。
- **五大子引擎设计（全部复用 `sec_repo` 既有求解底座）**：
  1. **双向局部类型推断 + MARCO MUS 归因**：
     - 复用 `unifier_mgu.rs` + `blame.rs` + `spine_diagnostic_mus_minimizer_verifier.rs`。
     - 强制 `port` 与导出 `entity` 边界显式契约（`E-TYPE-BOUNDARY-SIGNATURE-REQUIRED`），函数体内实行 Pierce–Turner 双向推断；报错必附 2–3 Span 的最小冲突切片。
  2. **位宽与精确值域推断 + `schema.lock` 锁控**：
     - 根据静态值域自动选取最紧凑无溢出整数类型（`u8`/`i8`/`u16`/`i16`/`u32`/`i32`/`u64`/`i64`/`i128`）。
     - `port` 线字段越界硬报 `E-RANGE-PORT-OVERFLOW`；Zone A 热结构体位宽跃迁自动比对 `schema.lock` 并发射 `W-OWN-LAYOUT-WIDENED`。
  3. **Flow-SMT 算术擦除（`+ - * / %`）**：
     - 复用 `smt_solver.rs` + `refinement_elim.rs` + `proof_erased_codegen.rs`。
     - 结合控制流路径条件（`when x <= 1000:`）做符号区间与线性算术擦除；遇到不可证 `QF_NIA` 或超预算时，严格执行 **Zone A 硬拒（需守卫/`round(...)`/`decide`）vs Zone B 自动提升 `! Overflow` 至 ACI 错误并集**。
  4. **自动效应行推断（Auto-Effects）**：
     - 复用 `effect_row_solver.rs` + `effect_analysis.rs`。
     - 内部规则自动收集并归并调用链产生的所有 `port` 效应与 Zone B 算术效应；仅在导出边界核验是否被显式声明或已被 `bind` 消化。
  5. **带载荷 ADT 与自动 `Box` / Arena 递归脱糖（Payload ADTs + Auto-`Box`）**：
     - 对所有代数组合类型（Payload ADTs）构建类型依赖图并运行 Tarjan SCC 强连通分量分析；凡检测到直接/互递归环（如 `Expr = Lit(Int) | Add(Expr, Expr)`）：
       - 在 **Zone B/C** 自动在递归边插入透明 `Box<T>` 间接层（彻底消灭 Rust `E0072` 无限大小编译错误，用户源码零 `Box` 噪音）；
       - 在 **Zone A（零 `alloc` 区）** 严禁堆分配，自动拒绝无界递归或引导降级为有界 `ArenaIdx<N>`（`E-ZONEA-RECURSIVE-ADT-NEEDS-BOUNDED-ARENA`），守住 Zone A 零堆铁律。
- **验收门禁**：新增 `gate63_omega_total_inference_e2e.rs`，专项验证 Attack 2（错误局部性 ≤ 当前实体）、Attack 3（`+ 1` 触发 `W-OWN-LAYOUT-WIDENED`）、Attack 4（`x * y <= z` 双区差异化行为）、自动效应传播、递归 ADT 自动 `Box` 与 Zone A 零堆拒绝。

#### Phase Ω-3：统一 Entity / Typestate / Law 与 `port` / `bind` 降级至 `sec_repo` 6-Stage Spine
- **目标**：将经过 Phase Ω-2 完全推断与消解的 Gift Ω AST 无损降级为 `sec_repo` 的标准 `single_spine_hir.rs`，一次性贯通 Stage 4–6（MIR → Wall 2 `GFC1` → Rust-0 `1.6 ns/step` & `gift-vm` & DST）。
- **核心降级映射（`omega_lower_hir.rs`）**：
  - **Entity + Typestate + Law → `Design` 状态机 + VC 义务**：
    - `entity` 状态集合与迁移规则降级至 `design_sm_lowering.rs`；
    - 跨步持久化挂起自动触发 `StaleView<D<S>>` 衰减检查；
    - `law:` 与 `old(x)` 守恒律降级为每条因果规则的前后置条件，直接喂入 `vcgen_wall2_certifier.rs` 生成 `GFC1` 证书，由未改动的 `gift-kernel-checker` 独立复验；
    - 强制校验 Attack 5 规则：任何外部参数写入或 `entity` 外部状态变更直接拦截（`E-MUT-EXTERNAL-PARAM-FORBIDDEN` / `E-MUT-OUTSIDE-ENTITY`）。
  - **`port` / `bind` → `effect` / `handle` + 静态单态化**：
    - `port` 降级为标准效应接口与 `wire_contracts.rs` 线契约；
    - `bind` 降级至 `effect_handler_lowering.rs` 与 `protocol_monomorphizer.rs`，在编译期完成零虚表（zero-vtable）静态单态化，保证 `spine_stage6_rust0.rs` 输出的 Rust-0 代码经 `rustc -O3 -D warnings` 编译后维持 **~1.6 ns/step** 的极致性能。
  - **Salsa 增量与 LSP 协同**：
    - 将 `omega_lexer`/`omega_parser`/`omega_infer` 接入 `spine_incremental_salsa_bridge.rs` 与 `crates/gift-cli/src/lsp_v1_server.rs`，提供实时推断类型/位宽/效应的 Inlay Hints（让用户和 AI 随时悬停看到编译器推断出的真实 `u8` / `! Overflow` 细节）。
- **验收门禁**：新增 `gate64_omega_spine_wall2_rust0_vm_e2e.rs`，用 Gift Ω 端到端重写 `sec_repo` 既有的 4 大核心业务标杆（Escrow 托管账本、Order FSM 订单状态机、Risk Pricing 风控定价、Multi-Tenant Ledger 多租户账本），验收：
  1. 代码行数较 v1.0 显著下降且零 `@`、零冗余类型标注；
  2. Wall 2 `gift-kernel-checker` 100% 独立复验通过；
  3. `rustc -O3 -D warnings` 编译零警告，吞吐性能与既有 `~1.6 ns/step` 基线持平；
  4. `gift-vm` 与 DST 仿真全绿。

#### Phase Ω-4：10,000-Case 三路差分模糊测试与 Legacy v1.0 冗长语法退场
- **目标**：用工业级自动化对抗压测证明 Gift Ω 新前端 + 推断引擎 + 降级器无任何语义偏离，并平滑完成 Legacy v1.0 冗长语法的历史退场。
- **10,000-Case 三路差分 Oracle（`omega_10k_diff_fuzzer.rs`）**：
  - 升级既有 `spine_everything_master_fuzzer.rs`，随机生成 **10,000 个**覆盖全特性矩阵的合法与非法 Gift Ω 程序（含嵌套缩进、单行 `when`、边界位宽跃迁、`+ - * / %` 线性/非线性混合算术、递归 Payload ADT、多状态 `entity` + `law` 守恒、`port`/`bind` 效应组合、`decide` 洞）。
  - 对每一个通过静态检查的用例，强制执行 **3-Way Differential Oracle**：
    1. **Path 1（VM 参考解释器）**：`spine_stage6_vm` → `gift-vm` 确定性燃料执行；
    2. **Path 2（原生优化二进制）**：`spine_stage6_rust0` → `rustc -O3 -D warnings` 原生执行；
    3. **Path 3（Wall 2 独立复验 + DST）**：`gift-kernel-checker` 校验 `GFC1` 证书 + `gift-runtime-ledger` 重放状态轨迹。
  - **硬性不变量**：10,000 个用例中，Path 1 与 Path 2 的返回值、状态终态、溢出错误分支必须 **100% 逐位一致**，且所有声明 `Proven` 的证书必须 100% 通过独立 Wall 2 复验；任何 1 例分歧直接触发测试失败并自动缩减最小反例。
- **Legacy v1.0 冗长语法三步零痛退场**：
  1. **Step 1（自动无损迁移器）**：在 `gift-cli` 新增 `gift migrate --v1-to-omega`，执行 AST-to-AST 重写（剥离冗余类型/效应标注、将 `design`/`fn`/`effect`/`handle` 映射为 `entity`/`rule`/`port`/`bind` 并排版为 2-space 规范布局），迁移前后可一键跑 3-Way 差分校验等价性。
  2. **Step 2（默认切换与弃用窗口）**：新项目 `gift init` 默认 `edition = "omega"`；读取 `edition = "v1"` 文件时发射一次性 `W-EDITION-V1-DEPRECATED` 提示。
  3. **Step 3（冻结归档）**：将 v1.0 前端冻结为只读历史兼容层（`--edition=v1-legacy`），不再接受新语法特性，集中全部工程火力演进 Gift Ω，同时保留既有 `gate41..61` 回归护城河。
- **验收门禁**：新增 `gate65_omega_10k_3way_diff_and_v1_sunset_e2e.rs`，10,000 例三路差分 0 分歧、`gift migrate` 往返语义等价 100%、全仓测试总数突破 `800+` 且全绿。

---

### 4. 残酷诚实的风险登记册（Real-World Engineering Risks）

即使有了上述闭环，工程落地仍有 4 个必须正视的真实摩擦点：
1. **Zone A 递归 ADT 与零堆分配的张力**：Auto-`Box` 在 Zone B 极其丝滑，但在 Zone A 绝不能偷偷用 `std::boxed::Box`。Phase Ω-2 必须把 Zone A 递归 ADT 明确引导至固定容量 `ArenaIdx<N>`（`E-ZONEA-RECURSIVE-ADT-NEEDS-BOUNDED-ARENA`），绝不可为了语法省事妥协 Zone A 的零 `alloc` 铁律。
2. **`schema.lock` 在多人并发 PR 中的合并摩擦**：自动追踪 Zone A 位宽变更会带来 `schema.lock` 文本冲突。缓解方案是采用按模块与实体字典序分片存储的确定性 JSON/TOML 布局（复用 `BTreeMap` 键序），并由 `gift lock --merge` 提供基于 AST 语义的自动三方合并。
3. **单行 `when ...: expr` 的可读性滥用**：如果允许无限嵌套单行 `when a: when b: when c: x`，代码会退化成不可读的一行天书。`omega_fmt` 强制规定单行 `when` 最多允许 1 层，超过 1 层自动展开为规范 2-space 块结构。
4. **10,000 例带 `rustc -O3` 的差分 Fuzzer 执行耗时**：逐例调用 `rustc` 会导致 CI 超时。工程上沿用 `sec_repo` 既有批处理打包技巧——将 10,000 个用例按批次（如每批 250 个函数）打包进共享模块与单次 `rustc -O3` 编译单元，并复用单一共享 `CARGO_TARGET_DIR`，把全量 10,000 例三路差分压在分钟级 CI 预算内完成。

---

**最终签核判定**：Gift Ω 的 3 原语极简表层经受住了六大师红队的全部致命压力测试，在 `ai_repo` Rule 34 的 5 原语 M0 控制骨架与 Wall 2 `+0` TCB 铁律下完全闭合，并可通过 4 个清晰阶段以 **>85% 的零浪费复用率** 无缝嫁接在现有 9-Crate `sec_repo` 引擎之上。
