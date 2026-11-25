# Vol 7.02 — Gift v1.0 编译器管线、10-Crate 无环工作区与分阶段硬验收契约
> **文档性质**：最终实现就绪级工程蓝图与验收契约（Final Implementation-Ready Engineering Blueprint & Acceptance Contract）  
> **适用范围**：Gift v1.0 统一标准（对齐 `Vol0`–`Vol9` 及 25 条最高审计宪法），纯设计规范（零 Rust 实现代码）  
> **目标受众**：核心编译器工程师、形式化验证工程师、AI 编码代理（Day-1 启动即可零歧义执行至 v1.0 与 Class B）  
> **核心铁律**：0 词法 `@` 符号｜7 个不可约顶层构造｜30 个冻结全局关键字｜零 `build.rs` 与零 proc-macro｜Wall 2 依赖严格锁定 `{syn, sha2}`｜证据格 `Proven > Dst > Trust` 严禁降级洗白

---

## 1. 无环 P0–P8 编译管线与 Salsa 2022 增量查询边界

### 1.1 全局单向数据流拓扑与零回环不变量

Gift 编译器采用严格单向、无反馈环（Strictly Acyclic）的 9 阶段管线架构。任何下游阶段均禁止反向修改上游 IR 或重新触发上游类型推导；所有跨模块依赖必须通过 **4-Hash `.gift_iface` 接口防火墙** 截断重算传播，从而在百万行级 Monorepo 中保障 `<50ms` 的热校验延迟。

```text
  [.gift 源码] ──► [P0: Lex/Parse] ──► CST + TriviaMap + RawAst
                         │
                         ▼ (Salsa Input: FileText / Durability::LOW)
                   [P1: Name/Resolve] ──► ResolvedAst + WorkspaceSymbolTable + GFI1 v2 Stub
                         │
                         ▼ (Salsa Firewall: 4-Hash .gift_iface Early-Cutoff)
                   [P2: Type/Effect/Coherence] ──► TypedCir (L1-CIR: Types, Row Effects, Zones, Typestates)
                         │
                         ▼
                   [P3: MVS-2A/MemIR/StackBound] ──► MemIrModule (Borrow/Move/CowArc/SplitDisjoint/StackProof)
                         │
                         ▼
                   [P3.5: M0-ANF/Verify/Wall 2] ──► M0AnfIr + GFC1 v2 Cert + Wall-2 Verdict
                         │
                         ▼
                   [P3.75: IFC/CT/RLS + Const VM] ──► TaintVerifiedCir + RelPlan(RLS) + ConstFoldedIr
                         │
                         ▼
                   [P4: Causal/CPS/Outbox] ──► CausalGraph + PersistedCpsIr + E2OutboxContract
                         │
                         ▼
                   [P5: Backend Codegen] ──► Rust-0 (core_m0/data_m1/dist_m2/app_host)
                                             | Cranelift (Dev JIT) | LLVM (Release/Embedded) | gift-vm (Const/Bytecode)
                         │
                         ▼
                   [P6–P8: Link / SLSA L4 / 3-Way DDC] ──► Native/Wasm Binary + SpanTable + SLSA L4 Provenance + DDC Seal
```

**管线全局硬不变量（Pipeline Global Invariants）**：
1. **单向无环性（Strict Acyclicity）**：阶段 $P_i$ 仅可读取 $P_{<i}$ 的不可变输出 IR，禁止任何 $P_{>i} \to P_i$ 的语义回调（例如禁止后端借用检查结果反推前端类型，或 SMT 结果反推语法消歧）。
2. **确定性字节等价（Bit-Exact Determinism）**：所有 IR 节点与符号表均使用 `BTreeMap` / `BTreeSet` 及确定性 Arena 索引（禁止 `HashMap` 遍历序泄露至 IR、证明项或生成代码），确保同一源码在任意 OS/CPU 架构下产生字节级一致的中间产物。
3. **零源码泄露映射（Zero-Leakage Diagnostic Mapping）**：后端（如 `rustc`、LLVM）若产生任何内部诊断，必须经 `SpanTable`（`GFTSPAN1`/`GFTSPAN2`）完全重映射为 `.gift` 源码级 `gift.diag.v1` 诊断；用户态严禁出现未翻译的 Rust 借用检查器报错（`0%` 泄露红线）。
4. **证据格单调性（Evidence Lattice Monotonicity）**：`Proven > Dst > Trust` 贯穿 `P3.5` 与 `P6–P8`；任何高置信度证明目标禁止依赖低置信度假设（触发 `E-VER-ASSUMPTION-WEAKER-THAN-PROOF`）。

---

### 1.2 P0–P8 九阶段精确契约总表

| 阶段 | 名称 | 归属 Crate | 输入 IR / 制品 | 输出 IR / 制品 | 核心不变量 | Salsa 2022 查询边界与 Durability |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **P0** | **Lex / Parse** | `gift-syntax` | UTF-8 `.gift` 源码字节流 | `GreenTree` (CST) + `TriviaMap` + `RawAst` | LL(1) 主文法 + $O(N)$ `FOLLOW_TYPE_ARGS` 消歧；禁用 `@` (`E-LEX-NO-AT`)；30 关键字冻结；`UpperIdent`/`LowerIdent` 词法强制；错误恢复产生 `Poison` 节点 | `parse_file(FileId)`；输入 `Durability::LOW`（用户文件）/ `HIGH`（`std.*`） |
| **P1** | **Name / Resolve** | `gift-check` | `RawAst` + `gift.toml` + `std.gift_iface` | `ResolvedAst` + `WorkspaceSymbolTable` + `GlobalDefId` | 文件系统即模块（无 `mod`）；跨包依赖无环；`use` 导入唯一解析；`#N` 字段槽位与 `wire_name` 绑定校验 | `resolve_module(ModuleSlot)`；依赖 `module_exports(DepSlot)` 实现跨文件隔离 |
| **P2** | **Type / Effect / Coherence** | `gift-check` | `ResolvedAst` | `TypedCir` (`L1-CIR`) + `TypeEffectHash` + `ZoneSeamHash` | Tarjan SCC 单态化 HM 推导 + Rémy 行效应 `[..e]`（禁止循环行）；`Z_A <: Z_B <: Z_C` 区域子类型；`coherent effect` 孤儿规则；`states {}` Typestate 转换合法性 | `check_item_sig(DefId)` 与 `check_item_body(DefId)` 分离；**4-Hash 防火墙核心截断点** |
| **P3** | **MVS-2A / MemIR / StackBound** | `gift-memir` | `TypedCir` (`L1-CIR`) | `MemIrModule` + `MemIRContractHash` + `StackBoundReport` | 拷贝/借用/可变借用/所有权四态计划 (`CopyVal < Borrow < MutBorrow < Own`)；`split_at_mut` 局部 `QF_LIA` 索引不相交证明；Zone A 静态栈上界证明（嵌入式 `<=16 KiB`）；`W-MEM-COW-QUADRATIC` 循环写时复制告警/拦截 | `lower_memir(DefId)`；仅当函数体或其调用签名 `MemIRContractHash` 变化时重算 |
| **P3.5** | **M0-ANF / Verify / Wall 2** | `gift-verify` + `gift-verifier` | `MemIrModule` + `spec` 契约 | `M0AnfIr` + `GFC1 v2` 证书 + `SpecSummaryHash` + `Wall2Verdict` | 严格 5 形态三地址平坦 `M0-ANF`（零循环/闭包/泛型/别名）；Tier 1 进程内求解器 + Tier 2/3 异步 Z3/cvc5 池生成 `GFC1 v2`；Wall 2 独立重提 VC 并校验证书；`AntiTautology` (`SAT(spec) && SAT(!spec)`) | **LSP 同步**：仅跑 Tier 1（`20ms` 预算）；**异步**：带外 `SmtWorkerPool`（`250ms` 防抖 + BLAKE3 VC 缓存），不阻塞 Salsa 主锁 |
| **P3.75** | **IFC / CT / RLS + Const VM** | `gift-check` + `gift-verify` + `gift-vm` | `M0AnfIr` + `TypedCir` | `TaintVerifiedCir` + `RelPlan(RLS)` + `ConstFoldedIr` | Mode 3 污点格（`Untrusted` / `SyntaxValidated` / `PolicyVerified` / `Secret`）；`std.crypto.ct` 恒定时间无秘密分支/访存；Rank-2 `'t` 租户品牌 + `\|>` 查询强制注入 RLS / 预 RRF 过滤；`const` 求值在隔离 `gift-vm` Role 4 执行 | `verify_ifc_ct_rls(DefId)` 与 `eval_const_item(DefId)`；纯函数无 I/O，结果可永久缓存至内容哈希变化 |
| **P4** | **Causal / CPS / Outbox** | `gift-causal` | `TaintVerifiedCir` + `MemIrModule` | `CausalGraph` + `PersistedCpsIr` + `E2OutboxContract` | 跨 `yield` 禁止持有 `Borrow`；Typestate 跨挂起点自动衰变为 `StaleView<D<S>>` (`TS-CPS-1..3`)；`CpsTenantHeader` MAC 绑定；`Db.tx` 内禁止 CPS 挂起；4-Way 恢复格（`Ok ⊑ Fail ⊑ Cancel ⊑ Halt`）+ 5 级幂等格校验 | `build_cps_and_outbox(DefId)` 在 Salsa 内纯计算；交互式 `CausalGraph` 增量维护位于 Salsa 之外 |
| **P5** | **Backend Codegen** | `gift-codegen-rust`（+ LLVM / Cranelift / `gift-vm`） | `MemIrModule` + `M0AnfIr` + `PersistedCpsIr` | Rust-0 4-Crate 产物（`core_m0`/`data_m1`/`dist_m2`/`app_host`）+ `GFTSPAN1` / Cranelift IR / LLVM IR / `GFVM1` 字节码 | `core_m0` 严格 `#![no_std] -F unsafe_code` 且零 `alloc`/零宏；`step()` 双缓冲 ABI（`<=64B` 栈返回）；`OneShotLease` 线性消费；`PersistedCps<S>` 无跨度 BLAKE3 `schema_hash`；`mtime` 字节差分写盘 | `codegen_module(ModuleSlot, TargetProfile)`；仅由 CLI `build`/`run`/`test` 触发，LSP 编辑态不执行后端代码生成 |
| **P6–P8** | **Link / SLSA L4 / 3-Way DDC** | `gift-cli` + `gift-verifier` | P5 产物 + Precompiled Sysroot `.rlib` + `GFC1 v2` | 原生可执行文件 / `wasm32-wasip2` + `SLSA L4` 溯源证明 + `3-Way DDC` 双编封条 | **P6 链接与重映射**：`mold`/`lld` 链接 + `cargo rustc --message-format=json` 拦截器；**P7 Wall 2 终审**：对最终 `core_m0` 源码与 `GFC1 v2` 执行 G1–G6 离线复核；**P8 供应链与 DDC**：无网络可复现构建、SLSA L4 签名与 Class B 三路异构双编等价验证 | 非 Salsa 查询；由构建编排器按 `ABI_KEY` + 内容哈希执行增量缓存与发布门控 |

---

### 1.3 各阶段深度工程契约（P0 → P8 细粒度规范）

1. **P0 (`gift-syntax`) 词法与语法契约**：
   - **换行感知虚拟分号**：维护 `newline_terminates` 状态机与严格二元续行集 `LINE_START_CONTINUATIONS = { |>, . }`；后缀 `(` 与 `[` 要求 `!leading_newline`；禁止无括号混用位运算 `&^|` 与比较/逻辑运算符。
   - **零 Turbofish 泛型实参**：`f<T>(x)` 通过前瞻表 `FOLLOW_TYPE_ARGS` 在 $O(N)$ 内线性消歧；嵌套 `>>` 在类型参数列表中自动拆分为两个 `>`；若检测到遗留 `::<` 或 `.<`，立即报 `E-SYN-TURBOFISH` 并附带 `MachineApplicable` 自动修复。
   - **无损保真与防栈溢出**：所有注释与空白存入旁路 `TriviaMap`（`////` 不作为外层文档注释），供 `gift fmt` 零列对齐（Zero Column Alignment）`O(1)` 差量格式化；递归下降深度受 `gift.toml [limits.parse_depth]` 保护（默认类 2 软上限 128）。
2. **P1 (`gift-check`) 名称解析与符号表契约**：
   - 确立全局唯一标识符 `GlobalDefId = (PkgId, FileId, DefId)`；`PkgId(0)` 保留给自举 `std.core`（含语言项与内建原语）。
   - 对 `design` 与 `type` 执行 `#N` 稳定字段编号及 `#N: _` 墓碑冲突检查，结合局部 `wire_name` 计算 `GIFT:FIELD:V2` BLAKE3 指纹，为 `schema.lock` 零停机演进提供前置保证。
3. **P2 (`gift-check`) 类型、效应、区域与一致性契约**：
   - **类型与效应**：Tarjan SCC 分组内执行单态化 Hindley-Milner 推导；行效应 `[E1, E2 | ..e]` 严禁出现无限递归行 `e = [E | e]`；所有泛型约束 `<T: Bound>` 静态脱糖为 `CoherentDict` 隐式字典传参（无 `trait`/`impl` 表面语法）；采用 Ordered Covered-Type 孤儿规则禁止跨包实例冲突。
   - **3-Zone 与 6-Layer 隔离**：依据 5 类触发器（Zone 标注、效应集、分配需求、非确定性/I/O、FFI 边界）推断或验证 `Z_A <: Z_B <: Z_C`；Zone A 函数禁止逃逸堆分配、禁止无界递归、禁止隐式浮点；Zone 跨界严格遵守 Seam S1–S5 边界契约。
   - **Typestate 状态机**：验证 `states { ... }` 穷尽性与 `from A | B -> C` 状态迁移图的合法性；禁止未消费的线性状态句柄被隐式丢弃。
4. **P3 (`gift-memir`) MVS-2A 内存计划与栈上界契约**：
   - **四步内存优化管线**：① 逃逸分析不动点计算 → ② `PlaceTree` 构建与局部 `QF_LIA` 索引不相交证明（自动降级为 `split_at_mut`） → ③ 逆向末次使用分析（Last-Use Move 消除冗余克隆）+ 循环 `CowArc` 提升（无法消除时触发 `W-MEM-COW-QUADRATIC`，在 `in_place` / Zone C 严格模式升级为硬错） → ④ 无色单态化 `no_alloc` / `in_place` 调用图验证。
   - **Rust-0 零借用报错防线**：`verify.rs` 对生成前的 `MemIrModule` 执行两阶段借用提升（如 `list.push(list.len())` 转为值优先 ANF 临时绑定）、决策树两阶段匹配（非叶节点仅借用、叶节点原子解构）、`CowArc::make_mut` 词法块收紧及 `FnOnce` 跨循环禁令（`E-MEM-FN-ONCE-IN-LOOP`），保证下游 `rustc` 借用错误率为 `0%`。
   - **栈上界证明**：对 Zone A 与嵌入式目标构建无环静态调用图，计算精确最坏栈帧字节数；Zone A `State` 超出 `gift.toml [limits.zone_a_state_warn_kb]`（默认 64 KiB）发 `W-MEM-STATE-LARGE`，超出硬门槛（默认 256 KiB）报 `E-MEM-STATE-TOO-LARGE`。
5. **P3.5 (`gift-verify` & `gift-verifier`) M0-ANF 降级与双墙验证契约**：
   - **M0-ANF 规范化**：将 Zone A 验证目标降级为仅含 5 种平坦三地址语句形态的纯 DAG（零 `use` 别名、零隐式 `?`、零闭包、零泛型、零循环），消除 VC 漂移空间。
   - **分层求解器流水线**：
     - **Tier 1（进程内确定性内核）**：纯 Rust 5 模块（`simplify` + `sat` CDCL(T) + `euf_adt` 2 规则无环 ADT + `idl` `i128` 增量 SPFA `QF_IDL` + `driver`），直接吐出原生 `GFC1 v2` RUP/EqChain/Farkas 证明；LSP 同步预算 `<20ms`。
     - **Tier 2/3（异步外部求解器池）**：常驻热 `z3`/`cvc5` SMT-LIB2 子进程池（禁止链接 `z3-sys` C++ FFI，超时发 `SIGKILL` 并由 OS 孤儿清理回收）；Zone A 严格验证由 `cvc5 --produce-proofs --proof-format=alethe` 翻译为 `GFC1 v2`；失败时调用 R6 有界 MARCO MUS/MCS 给出最小冲突核心与可运行反例。
     - **Wall 2 独立复核**：由零工作区依赖的 `gift-verifier` 读取 `M0-ANF` 源码与 `GFC1 v2`，从 AST 独立重提 VC 并用 3 原语核（RUP + `EqChain`/ADT + 手写 256 位定点 `I256` Farkas & `0x08 EuclidScale`）完成独立核验。
6. **P3.75 (`gift-check`/`gift-verify`/`gift-vm`) IFC/CT/RLS 与隔离常量求值契约**：
   - **Mode 3 污点与信息流控制（IFC）**：追踪字段级 `Untrusted<T>` 经 `SyntaxValidated<T>` 到 `PolicyVerified<T>` 的单调提升，禁止未经清洗的污点流入危险汇（SQL/Shell/HTML/SSRF）；`Secret<T>` 禁止流入日志、错误消息或非恒定时间分支。
   - **恒定时间（CT）与 RLS 注入**：`std.crypto.ct` 作用域内禁止任何依赖 `Secret<T>` 的条件跳转、数组索引或可变延迟指令；所有 `|>` 统一查询管道（Postgres / DuckDB / Tantivy）在 `RelPlan` 阶段必须持有 Rank-2 `'t` 租户凭证，强制注入行级安全（RLS）谓词与 Tantivy 预 RRF 租户过滤。
   - **隔离编译期求值（Air-Gapped Comptime）**：`const` 表达式在无网络、无文件系统、无 FFI、步数（`const_vm_fuel`）/内存受控的 `gift-vm`（Role 4）中确定性求值，彻底杜绝 `build.rs` 与 proc-macro 引发的供应链 RCE。
7. **P4 (`gift-causal`) 因果图、持久化 CPS 与 E2 Outbox 契约**：
   - **持久化状态机（`PersistedCps<S>`）**：通过活变量分析（`liveness`）、最小状态帧（`frame`）、无跨度 BLAKE3 `schema_hash` 与平坦 `loop { match __bb }` 蹦床（`emit`）降级异步/长生命周期工作流；仅在 Tarjan SCC 递归环处插入 `Box`；挂起点强制附带 `CpsTenantHeader` MAC，恢复时调用 `DurableLease.reverify()`。
   - **Typestate 跨挂起点衰变与 4-Way 恢复**：挂起点后持有的 `D<S>` 自动衰变为 `StaleView<D<S>>`，必须经 `refresh()` 重新校验版本；强制执行 8 条恢复定律（R1–R8）与原子 `CommittedOk -> Compensated` 墓碑语义，严禁 `Db.tx` 跨越挂起点或 `>50ms` 外部预言机。
   - **因果切片导出**：生成规范化 `BTreeMap` 5 原语因果图，供 LSP 精确失效分析与 `--export-causal-ir`（`<4K` Token `L1-Slice` AI 上下文）消费。
8. **P5 (`gift-codegen-rust` 与多后端) 代码生成契约**：
   - **Rust-0（主生产后端）**：输出确定性 4-Crate 工作区——`core_m0`（`#![no_std] -F unsafe_code`，7 阶段 Sans-IO `step(&State, &Event, OneShotLease, &mut StepScratch) -> StepDecision`，所有整数经 `checked_*` 与 `Decimal<S>` `I256` 单次舍入）、`data_m1`（Zone C 零拷贝切片与 `CowArc`）、`dist_m2`（单态化 Koka 证据传参与 `PersistedCps<S>`）、`app_host`（`Box::new_uninit()` 双缓冲状态托管 + `ProdRuntime`/`SimRuntime` 接线）。写盘采用字节差分，未变更文件严格保留 `mtime` 以保护下游增量缓存。
   - **多后端职责切分总表**：

| 后端目标 | 引入阶段 | 输入 IR | 核心优势与定位 | Wall 2 / DDC 角色 |
| :--- | :--- | :--- | :--- | :--- |
| **Rust-0** (`gift-codegen-rust`) | `v0.1` | `MemIr` + `M0Anf` + `PersistedCps` | 生产默认后端；直接复用 `rustc`/LLVM 优化与零 `unsafe` 内存安全；输出 `core_m0` 供 Wall 2 审计 | **Wall 2 审计标的 + DDC 路 1** |
| **Cranelift** (Dev JIT) | `v1.0` | `MemIr` + `PersistedCps` | 跳过 Rust 文本往返，提供亚百毫秒 Dev 热重载与 `gift test` 极速编译 | **DDC 路 2（或辅助验证路）** |
| **LLVM** (Direct / Embedded) | `Class B` | `MemIr` + `M0Anf` | Cortex-M / RISC-V `#![no_std]` 裸机栈深 `<=16 KiB`、汇编级 CT 审计与 `wasm32-wasip2` 极致体积优化 | **DDC 路 2（Class B 生产路）** |
| **`gift-vm`** (`GFVM1` ISA) | `v0.5` (R4) / `v1.0` | `M0Anf` + `TypedCir` | 四重角色：Role 1 DST 参考执行、Role 2 REPL/脚本、Role 3 Class B DDC 独立语义基准、Role 4 P3.75 隔离 `const` 求值 | **DDC 路 3（独立语义基准）** |

9. **P6–P8 (`gift-cli` & `gift-verifier`) 链接、SLSA L4 与 3-Way DDC 契约**：
   - **P6 链接与错误拦截**：调用 `mold`/`lld` 或 Tier-0 直接 `rustc` 完成链接；`cargo rustc --message-format=json` 拦截器结合 `target/gift_spans.bin` 将任何底层错误 100% 映射回 `.gift` 行列，零 Rust 源码泄漏。
   - **P7 Wall 2 发布门控**：在离线受限环境中执行 `gift-verifier` G1–G6 全量检查（清单审计、M0-ANF 子集、Seam 冻结、线性租约、污点门控、GFC1 v2 证书核验）+ 离线 `rustc -F unsafe_code` 验证 `core_m0`。
   - **P8 供应链溯源与 3-Way DDC**：生成符合 SLSA Level 4 标准的不可伪造构建溯源清单（输入源码哈希 + 锁定 `gift.lock` + `ABI_KEY` + 工具链摘要）；Class B 交付额外执行 **3-Way DDC（Diverse Double-Compiling）**——使用 Rust-0 编译器、LLVM/Cranelift 后端与 `gift-vm` 参考解释器三路独立执行 Golden 与核心自举测试集，校验位级语义与输出完全一致，工程化消解 *Trusting Trust* 攻击面。

---

### 1.4 阶段失败模式、诊断前缀与 Salsa 2022 增量失效矩阵

**各阶段诊断编码前缀与恢复语义（对齐 72+ `gift.diag.v1` 宪法）**：
- `P0` (`E-LEX-*` / `E-SYN-*`)：遇到词法/语法错插入 `Poison` 节点并继续恢复解析，供 LSP 完整高亮，阻断进入 `P5`。
- `P1` (`E-RES-*`)：未解析符号、循环导入或 `#N` 槽位冲突；阻断受影响模块进入 `P2`。
- `P2` (`E-TYP-*` / `E-EFF-*` / `E-ZON-*`)：类型/行效应不匹配、孤儿规则冲突、Zone 越界或 Typestate 非法迁移；保留其余独立函数继续检查以提供完整诊断。
- `P3` (`E-MEM-*` / `W-MEM-*`)：借用冲突、循环写时复制告警（`W-MEM-COW-QUADRATIC`）或 Zone A 栈超限；阻断 `P5` 以防下游 `rustc` 报错。
- `P3.5` (`E-VER-*`)：VC 反例、`AntiTautology` 失败、证据格降级（`E-VER-ASSUMPTION-WEAKER-THAN-PROOF`）或 Wall 2 证书拒收；`--strict` 下硬阻断发布。
- `P3.75` (`E-IFC-*` / `E-CT-*` / `E-RLS-*` / `E-CST-*`)：污点入汇、非恒定时间分支、缺失租户 RLS 品牌或 `const` 越界/超时；一律硬阻断。
- `P4` (`E-CPS-*` / `E-REC-*`)：跨 `yield` 持有借用、未刷新 `StaleView`、`Db.tx` 跨挂起点或违反 R1–R8 恢复律；硬阻断。
- `P6–P8` (`E-LNK-*` / `E-SUP-*` / `E-DDC-*`)：Sysroot ABI 失配、Wall 2 离线终审失败、SLSA L4 溯源缺失或 3-Way DDC 哈希分歧；硬阻断发布。

**Salsa 2022 增量失效与带外隔离矩阵**：

| 编辑事件类型 | 受影响 `Durability` | 触发重算的最深阶段 | 4-Hash `.gift_iface` 防火墙行为 | 预期 P95 延迟 |
| :--- | :--- | :--- | :--- | :--- |
| **修改注释 / 空白 / 格式化** | `LOW` | `P0`（仅 `TriviaMap`） | `RawAst` 语义等价，**零下游重算** | `< 3 ms` |
| **修改私有函数体（未变签名/契约）** | `LOW` | 当前 `DefId` 的 `P2`→`P3`→`P3.5(Tier1)` | 4 个 SHA-256 哈希全不变，**跨模块 100% 早截断** | `< 20 ms` |
| **修改 `spec` 契约（未变类型/效应）** | `LOW` | 仅 `SpecSummaryHash` 变化 | 仅重触发依赖该 `spec` 的 `P3.5` 异步 `SmtWorkerPool`，跳过 `P2`/`P3` | `< 35 ms`（同步） |
| **修改公开函数签名 / 导出类型** | `LOW` | 直接依赖方的 `P1`→`P2` | 仅传播至直接消费该符号的 `ModuleSlot`（消除 `FileIndex` 全盘级联） | `< 50 ms`（单模块） |
| **修改 `gift.toml` 依赖或特性** | `MEDIUM` | 工作区依赖图与 `P1` | 重算受影响包；`std.*` (`Durability::HIGH`) 永不重解析 | `< 120 ms` |

> **带外状态隔离铁律**：Salsa 内部严禁存放可变图或子进程句柄。可变交互式 `CausalGraph`、`ropey::Rope` + UTF-16 代理对安全 `LineIndex`、以及 `250ms` 防抖的 `SmtWorkerPool`（`kill_on_drop` + OS 孤儿清理 + BLAKE3 VC 缓存）均运行于 Salsa 外部；LSP 进程配置 `lru = 128`（可于 `gift.toml [limits.lsp_lru_files]` 调整）与 `1.5 GiB` 软内存上限静默重建，保障百万行代码库长时零 OOM。

---

### 1.5 核心二进制线格式与密码学哈希域隔离契约

| 线格式 / 哈希域 | 魔数 / 算法 | 生产阶段 | 消费阶段 | 核心工程不变量 |
| :--- | :--- | :--- | :--- | :--- |
| **源码跨度表** | `GFTSPAN1` / `GFTSPAN2` | `P5` (`gift-codegen-rust`) | `P6` (`gift-cli`) / `gift-lsp` | 双向确定性偏移映射，保证 `rustc` JSON 错误 100% 还原为 `.gift` 源码行列 |
| **紧凑接口存根** | `GFI1 v2` | `P1`–`P2` (`gift-check`) | 跨包依赖 / AI 协同 | 剥离函数体，保留签名/效应/Zone/`spec`，相比全量源码压缩约 80% Token |
| **双墙证明证书** | `GFC1 v2` (`SHA-256`) | `P3.5` (`gift-verify`) | `P3.5`/`P7` (`gift-verifier`) | 仅含 3 原语操作码（RUP / EqChain+2-Rule ADT / `I256` Farkas + `0x08 EuclidScale`）；Wall 2 仅用 `sha2` 校验 |
| **DST 确定性录像** | `GFTREC01` | `SimRuntime` (`gift test`) | `gift replay` | 记录随机种子、虚拟时钟与全部外部效应响应，支持跨平台位级精确复现 |
| **虚拟机字节码** | `GFVM1` | `P3.75` / `P5` | `gift-vm` (Role 1–4) | 确定性栈/寄存器定长指令集，无浮点非确定性、无原生指针，受 `fuel` 计费控制 |
| **哈希域隔离** | `SHA-256` vs `BLAKE3` | 全管线 | 全管线 | **Wall 2 TCB、`.gift_iface` 4-Hash 与 SLSA L4 统一使用 `SHA-256`**（锁定 `sha2` 依赖）；非 TCB 的 VC 缓存、`PersistedCps` `schema_hash` 与 `GIFT:FIELD:V2` 使用 `BLAKE3` 以追求吞吐 |

---

## 2. 10-Crate 无环工作区 DAG

### 2.1 分层拓扑图（Layer 0 – Layer 5）与零环不变量

整个 Gift 工具链由 **10 个职责正交的核心 Crate** 组成，严格按 6 层拓扑（Layer 0 至 Layer 5）组织为单一无环有向图（DAG）。其中 **`gift-verifier`（Wall 2 TCB）完全脱离工作区依赖图**，独立成岛。

```text
  [Layer 0 — 零工作区依赖基石]
    ├── gift-ir          (确定性 IR 脊柱、符号表、诊断模型、4-Hash .gift_iface、SpanTable)
    ├── gift-runtime     (内含 gift-core-axioms #![no_std] + gift-host-rt + 30 模块 std.* 契约)
    └── gift-verifier    ★ 独立安全孤岛：ZERO 工作区依赖，外部依赖严格锁定 {syn, sha2} ★

  [Layer 1 — 词法与语法前端]
    └── gift-syntax      ──► gift-ir

  [Layer 2 — 语义、类型、效应、区域与 IFC]
    └── gift-check       ──► gift-syntax, gift-ir

  [Layer 3 — 内存计划、因果/CPS 与形式化求解（三路并行解耦）]
    ├── gift-memir       ──► gift-ir, gift-check
    ├── gift-causal      ──► gift-ir, gift-check, gift-memir
    └── gift-verify      ──► gift-ir, gift-check, gift-memir

  [Layer 4 — 多后端代码生成]
    └── gift-codegen-rust──► gift-ir, gift-check, gift-memir, gift-causal, gift-verify
                             (注：严禁依赖 gift-runtime/gift-host-rt，仅生成对其的符号引用)

  [Layer 5 — 工具链驱动与语言服务器]
    └── gift-cli / gift-lsp ──► gift-syntax, gift-ir, gift-check, gift-memir,
                                gift-causal, gift-verify, gift-codegen-rust, gift-verifier
```

**零环与边界强制门控（CI Hard Invariants）**：
- **自动拓扑审计**：每次 PR 合并前，CI 运行 `cargo metadata --no-deps` 图遍历脚本与 `cargo deny check bans`，强制验证：① 边方向严格满足 `Layer(src) > Layer(dst)`；② `gift-verifier` 零工作区依赖且传递依赖仅允许 `syn`（最小词法底座）+ `sha2`；③ Layer 1–4 编译器 Crate 严禁依赖 `gift-runtime` 中的 `gift-host-rt`（`axum`/`sqlx` 等宿主运行时），防止编译期与运行期依赖污染。

---

### 2.2 10-Crate 职责、内部模块蓝图、工程 LOC 目标与依赖白名单

> 注：依据最高审计宪法第 9 条，表内“工程 LOC 目标预算”为工程人月与架构紧凑度的**参考规模预算**，而非机械截断红线；真正的硬门控是 **TCB 依赖白名单**、**零循环依赖** 与 **性能/验收 SLA**。

| # | Crate 名称 | 所在层级 | 对应管线 | 核心职责与内部子模块蓝图 | 工程 LOC 目标 | 允许的工作区依赖白名单 |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **1** | `gift-ir` | Layer 0 | 全管线脊柱 | `cir/`（确定性 `BTreeMap` `L1-CIR`）、`anf/`（5 形态 `M0-ANF`）、`iface/`（4-Hash `.gift_iface` 与 `GFI1 v2`）、`span/`（`GFTSPAN1` 双向表）、`diag/`（72+ `gift.diag.v1`）、`cert/`（`GFC1 v2` 线格式） | ~2,300 LOC | *无（Zero Workspace Deps）* |
| **2** | `gift-syntax` | Layer 1 | P0 | `lexer/`（零 `@`、30 关键字、`UpperIdent`/`LowerIdent`、虚拟分号）、`parser/`（10 级 Pratt + $O(N)$ `FOLLOW_TYPE_ARGS` + `Poison` 恢复）、`trivia/`（旁路 `TriviaMap`）、`fmt/`（零列对齐 `O(1)` 格式化） | ~2,400 LOC | `gift-ir` |
| **3** | `gift-check` | Layer 2 | P1, P2, P3.75(静态) | `resolve/`（`WorkspaceSymbolTable`、`#N` 槽位、`wire_name`）、`ty/`（Tarjan SCC HM + 行效应 `[..e]` + `CoherentDict`）、`zone/`（3-Zone + Seam S1–S5）、`typestate/`、`ifc/`（Mode 3 污点 + Rank-2 `'t` RLS） | ~5,500 LOC | `gift-ir`, `gift-syntax` |
| **4** | `gift-memir` | Layer 3 | P3 | `escape/`（逃逸不动点）、`place/`（`PlaceTree` + 局部 `QF_LIA` `split_at_mut`）、`plan/`（四态内存计划 + Last-Use Move + 循环 `CowArc` 提升）、`stack/`（Zone A 静态栈上界）、`verify.rs`（零借用错防线） | ~2,200 LOC | `gift-ir`, `gift-check` |
| **5** | `gift-causal` | Layer 3 | P4 | `graph/`（代际 `NodeId`、字段路径读写、`NodeStamp`）、`cps/`（`liveness`/`frame`/`schema_hash`/`emit` + `StaleView`）、`outbox/`（E2 Outbox + 4-Way 恢复 + 5 级幂等格）、`slice/`（`--export-causal-ir` `<4K` Token） | ~2,400 LOC | `gift-ir`, `gift-check`, `gift-memir` |
| **6** | `gift-verify` | Layer 3 | P3.5, P3.75(CT) | `vc/`（`M0-ANF` 降级与 5 类 VC 生成）、`tier1/`（5 模块纯 Rust 求解器 ~1,450 LOC）、`smt_pool/`（常驻 `z3`/`cvc5` 池 + Alethe→`GFC1 v2` + BLAKE3 缓存）、`marco/`（R6 MUS/MCS）、`ct/`（`std.crypto.ct` 审计） | ~4,200 LOC | `gift-ir`, `gift-check`, `gift-memir` |
| **7** | `gift-codegen-rust` | Layer 4 | P5 | `rust0/`（`core_m0`/`data_m1`/`dist_m2`/`app_host` + 双缓冲 `step()` + `mtime` 写盘）、`bindgen/`（OpenAPI/Proto/TS/Py/Go/Swift）、`backends/`（Cranelift/LLVM/`gift-vm` 目标适配层） | ~4,800 LOC | `gift-ir`, `gift-check`, `gift-memir`, `gift-causal`, `gift-verify` |
| **8** | `gift-runtime` | Layer 0 | 运行时与 `std.*` | 物理拆分为两子包：① `gift-core-axioms`（~450 LOC `#![no_std] -F unsafe_code`：`OneShotLease`、`BoundedMap`/`Set`、`Decimal<S>`/`I256`、`Untrusted`/`Verified`/`Secret`、`OutboxRecord`）；② `gift-host-rt`（`default = []`：`ProdRuntime` vs `SimRuntime` `GFTREC01`）+ 30 模块 `stdlib/std/*.gift` | ~4,500 LOC（含 axioms ~450） | *无（Zero Workspace Deps）* |
| **9** | `gift-verifier` | Layer 0（安全孤岛） | P3.5(Wall 2), P7 | 7 个精简模块：`manifest_audit`、`ast_subset`（5 形态 `M0-ANF`）、`seam_freeze`、`linear_lease`、`taint_gate`、`flex_cert`（AST 重提 VC + RUP/EqChain/ADT/65-LOC `I256` Farkas/`0x08 EuclidScale`）、`wire` | ~1,600–2,000 LOC（参考预算） | **零工作区依赖**；外部仅 `{syn, sha2}` |
| **10** | `gift-cli` / `gift-lsp` | Layer 5 | P6–P8 & IDE | `cli/`（13 个子命令 + Tier-0 `rustc` 直调 + Sysroot 管理 + `cargo rustc` JSON 拦截器 + SLSA L4 / DDC 编排）、`lsp/`（Salsa 2022 DB + `ModuleSlot` + `decide` 空洞 + `CALC-JOINT-BIDIR-REPAIR`） | ~4,200 LOC | 除 `gift-runtime` 外全部 Layer 0–4 Crate + `gift-verifier` |

---

### 2.3 关键边界铁律、Wheel-First 准入与 `std.prelude` 自举契约

1. **Wall 2 `gift-verifier` 零污染孤岛**：
   - `gift-verifier` 禁止引入 `gift-ir`、`num-bigint`、`toml`、`blake3`、`serde` 或任何过程宏；其内置精简 `wire` 模块直接解析 `GFC1 v2` 二进制格式与 256 位定点算术，确保表面语法糖、编译期求值或任何中端重构对 Wall 2 的 TCB 增量为 **+0**。
2. **Wheel-First 反造轮子准入原则（最高审计宪法第 10 条）**：
   - 仅 5 项不可替代的护城河组件坚持全自研：① 7 构造零 `@` LL(1) 前端；② MVS-2A 无生命周期内存计划器；③ 双墙 `GFC1 v2` + `{syn, sha2}` Wall 2 核验器；④ Typestate-CPS + 4-Way 恢复编译器；⑤ 统一 `|>` 零字符串多后端 RLS 查询管道。
   - 其余基础设施一律复用经过实战检验的 SOTA 开源组件：`salsa`（2022 增量框架）、`ropey`（编辑器文本缓冲）、`blake3`（非 Wall 2 缓存哈希）、`z3`/`cvc5`（外部 SMT 子进程）、`axum`/`sqlx`（`ProdRuntime`）、`cranelift`/`llvm`（后端代码生成）。
3. **`std.*` 30 模块单源预编译自举**：
   - 30 个冻结标准库模块（`std.core` 至 `std.plugin`）以纯 `.gift` 源码存放于 `stdlib/std/`，其中 `std.core` 为唯一允许声明语言项与底层原语的 `PkgId(0)` 模块。
   - 工具链构建期通过 `cargo xtask build-std` 预编译生成二进制 `std.gift_iface` 快照并随 Sysroot 分发；日常 `gift check` 加载全部 30 个标准库模块签名耗时 **`<1ms`**。

---

### 2.4 Crate 间反耦合接口契约（Anti-Coupling Contracts）

| 接口边界 | 允许传递的唯一数据契约 | 严格禁止的越界耦合 |
| :--- | :--- | :--- |
| `gift-syntax` → `gift-check` | 不可变 `RawAst` + `SpanId`（无 `TriviaMap` 细节） | 禁止类型推导读取注释/空白或修改 CST 节点 |
| `gift-check` → `gift-memir` / `gift-verify` / `gift-causal` | 已脱糖的 `TypedCir` (`L1-CIR`) + `WorkspaceSymbolTable` | 禁止 Layer 3 三个 Crate 互相调用语义推导或修改 `TypedCir` |
| `gift-verify` → `gift-verifier` | 仅限磁盘/内存字节流（`core_m0` 源码文本 + `GFC1 v2` 二进制） | **严禁任何内存数据结构共享或 Cargo 依赖引用**（物理隔离双墙） |
| `gift-codegen-rust` → `gift-runtime` | 仅生成对 `gift_core_axioms::*` 与 `gift_host_rt::*` 的符号调用文本 | 编译器二进制严禁链接 `axum`/`sqlx`/`tokio` 运行时库 |
| `gift-cli` / `gift-lsp` → Layer 1–4 | 仅通过 Salsa 2022 查询入口或无状态 Pass 编排器驱动 | 禁止 CLI/LSP 直接操纵底层 Arena 索引或绕过 P3.5/P7 门控 |

---

## 3. 极速构建与预编译 Sysroot 架构

Gift 编译到 Rust-0 的最大工程风险是“继承 Cargo 慢构建与慢链接”。为兑现“系统级安全 + 脚本级体感”，工具链在 `P5–P6` 强制实施四层极速构建架构。

### 3.1 四级编译与链接路径（Tier-0 Direct `rustc` Bypass）

| 构建档位 | 适用场景 | 执行路径 | 消除的开销 |
| :--- | :--- | :--- | :--- |
| **Tier-0（直通旁路）** | 单文件/纯 Zone A/C 程序、`gift run` 脚本、单元/DST 快速迭代 | **`gift-cli` 直接调用 `rustc`**，传入 `--extern gift_core_axioms=<sysroot>/libgift_core_axioms.rlib` 与 `-L dependency=<sysroot>/deps`，**完全跳过 `cargo` 进程与 `Cargo.lock` 解析** | 消除 100% Cargo 调度、依赖图解析与构建脚本检查开销（省去 350–900ms） |
| **Tier-1（精简内核）** | 含 `SimRuntime` DST 与标准库集合的多模块业务核心 | 调用共享缓存 Cargo，仅激活 `gift-host-rt` 的 `sim` 特性（零 `tokio`/`axum`/`sqlx`） | 依赖树缩减 >85%，零 proc-macro 编译 |
| **Tier-2（完整服务端）** | 含 Postgres RLS、HTTP 与 `PersistedCps<S>` 的后端服务 | 调用共享缓存 Cargo，按实际使用的效应集精准激活 `gift-host-rt` 特性子集（Effect-Pruned Features） | 未使用的数据库/搜索/流处理驱动永不进入编译图 |
| **Tier-3（发布与验证）** | `--release` / `--strict` / `wasm32-wasip2` / SLSA L4 | 启用 LTO/优化 + Wall 2 G1–G6 离线终审 + SLSA L4 溯源清单生成 | 确定性可复现，单源缓存跨项目复用 |

---

### 3.2 ABI 键控预编译 `.rlib` Sysroot 与 `$GIFT_HOME` 单共享缓存布局

1. **确定性 `ABI_KEY` 计算与目录规范**：
   - `<ABI_KEY>` 为五元组 `(rustc_semver_commit, target_triple, gift_abi_version, opt_level, feature_bitmask)` 的前 16 字节 SHA-256 十六进制摘要；任何 `rustc` 升级或目标切换自动命中隔离槽位，杜绝 ABI 错配。
   - 遵循最高审计宪法第 24 条，全机统一共享 `CARGO_TARGET_DIR` 与 `CARGO_HOME`，严禁在项目局部生成数 GB `target/` 膨胀目录：

```text
  $GIFT_HOME/
    ├── sysroot/<ABI_KEY>/
    │     ├── std.gift_iface              # 30 模块 std.* 预编译二进制接口 (<1ms 加载)
    │     ├── libgift_core_axioms.rlib    # Zone A #![no_std] -F unsafe_code 预编译公理库
    │     ├── libgift_host_rt_sim.rlib    # Tier-1 SimRuntime 预编译库
    │     └── deps/*.rlib                 # 效应裁剪后的预编译依赖快照（0 proc-macro）
    ├── target-cache/<ABI_KEY>/           # 全局唯一共享 CARGO_TARGET_DIR
    ├── vc-cache/blake3/                  # P3.5 SMT 验证条件与 GFC1 v2 持久化缓存
    └── toolchains/                       # 探测缓存（linker 路径、z3/cvc5 版本指纹）
```

2. **效应裁剪与空 Crate 消除**：
   - `gift-host-rt` 强制配置 `default = []`，全工作区 **0 `build.rs`、0 proc-macro**（序列/反序列化由 `gift-codegen-rust` 在 P5 直接生成平坦 Rust-0 代码，彻底消除 `serde_derive` 编译瓶颈）。
   - 若项目不含 Zone C 或不含持久化 CPS 工作流，P5 直接省略生成空的 `data_m1` 或 `dist_m2` Crate，减少 `rustc` 进程启动开销。

---

### 3.3 `mold` / `lld` 自动探测、Dev 链接优化与 `gift doctor` 自检契约

1. **链接器优先级自动探测**（支持 `gift.toml [build.linker]` 显式覆盖）：
   - Linux：`mold` → `lld` (`rust-lld`) → 系统默认 `ld`
   - macOS：`ld_prime`（Xcode 15+ 默认）→ `lld`
   - Windows：`lld-link` → `link.exe`
2. **Dev 配置深度调优与字节差分写盘**：
   - 自动注入 `[profile.dev.package."*"] debug = 0` 与 `opt-level = 0`，剥离第三方依赖巨量 DWARF 符号；用户代码行号通过轻量 `GFTSPAN1`（`target/gift_spans.bin`）精确映射。
   - P5 写盘前比对新旧 Rust-0 源码的 BLAKE3 摘要；字节未变文件不落盘、保留原 `mtime`，确保下游增量指纹 100% 命中。
3. **`gift doctor` 自动化环境自检契约**：
   - 一键校验 5 项环境不变量：① `rustc` 版本与 `ABI_KEY` 一致性；② `$GIFT_HOME/sysroot/<ABI_KEY>/` 各 `.rlib` 与 `std.gift_iface` 的 SHA-256 完整性；③ 最快可用链接器（`mold`/`lld`/`ld_prime`）探测状态；④ 外部 `z3`/`cvc5` 二进制版本与 `alethe` 证明输出能力；⑤ `CARGO_TARGET_DIR` 共享缓存权限与磁盘配额。

---

### 3.4 构建与检查性能 SLA 预算表

| 操作场景 | 目标指标（P95，标准 8 核开发机） | 关键技术保障 |
| :--- | :--- | :--- |
| **Warm `gift check`（单文件增量编辑）** | **`< 50 ms`**（LSP 热态目标 `< 35 ms`） | Salsa 2022 + `ModuleSlot` + 4-Hash `.gift_iface` 早截断 + `<1ms` `std.gift_iface` |
| **Warm `gift check`（跨文件签名变更，100 模块）** | **`< 120 ms`** | 仅重算受影响下游 `DefId`，跳过无关函数体与后端 |
| **LSP Tier-1 同步验证（Zone A `spec`）** | **`< 20 ms`** | 进程内纯 Rust 5 模块求解器（`QF_IDL` + EUF + ADT） |
| **Dev Rebuild（Tier-0 Direct `rustc` + `mold`/`lld`）** | **`< 200 ms`**（热增量）/ `<= 600 ms`（冷启动） | 跳过 `cargo` + 预编译 ABI-Keyed `.rlib` Sysroot + `mold`/`lld` + 字节差分写盘 |
| **Dev Rebuild（Tier-1 `SimRuntime` DST）** | **`<= 650 ms`**（热增量）/ `<= 1.8 s`（冷启动） | 效应裁剪 `sim` 特性 + `debug = 0` + 共享 `target-cache` |
| **Dev Rebuild（Tier-2 完整后端服务）** | **`<= 800 ms`**（热增量）/ `<= 2.5 s`（冷启动） | 零 proc-macro + 空 Crate 消除 + 增量链接 |
| **Wall 2 `gift-verifier` 独立核验（单 `core_m0`）** | **`< 100 ms`** | 5 形态 `M0-ANF` 单遍校验 + 3 原语 `GFC1 v2` 线性核验 |

---

### 3.5 Class 1 物理定律 vs Class 2 `gift.toml [limits.*]` 可配置边界

依据最高审计宪法第 9 条，编译器严禁散落硬编码魔数。所有限制严格划分为两类：
- **Class 1（不可变物理/数学/协议定律）**：30 全局关键字、0 `@` 词法禁令、Wall 2 `{syn, sha2}` 白名单、`I256` 定点算术位宽、`Proven > Dst > Trust` 证据格偏序、以及单向无环 P0–P8 拓扑。
- **Class 2（全部暴露于 `gift.toml [limits.*]` 的可配置工程默认项）**：`parse_depth`（默认 128）、`zone_a_state_warn_kb`（默认 64）、`zone_a_state_error_kb`（默认 256）、`tier1_timeout_ms`（默认 20）、`smt_timeout_ms`（默认 5000）、`marco_max_mus`（默认 3）、`const_vm_fuel`（默认 100,000）、`lsp_lru_files`（默认 128）、`lsp_soft_mem_mib`（默认 1536）。

---

## 4. 分阶段交付与硬验收门控（v0.1 → v0.5 → v1.0 → Class B）

本路线图采用“3 名资深 Rust 编译器工程师”为基准人月校准，严格执行**垂直切片优先、每阶段可独立交付、未达门控禁止进入下一阶段**的铁律。

### 4.1 四阶段功能切线（Feature Cutline）

#### Phase 1：`v0.1` 可构建可验证 MVP（Months 1–4，约 9.5–13 EM）
> **核心价值楔子（10x Wedge）**：将高关键度 Zone A/C 业务核心编译为 `-F unsafe_code` 的确定性 Rust Crate，自带种子化 DST 仿真测试与 Wall 2 独立审计。
- **包含范围（In-Scope）**：
  - `gift-syntax`：完整 7 顶层构造、30 冻结关键字、零 `@`、`f<T>(x)` 零 Turbofish、基础 `gift fmt`。
  - `gift-ir` & `gift-check`：`L1-CIR`、P1–P2 类型/行效应/3-Zone/基础污点与 `Decimal<S>`。
  - `gift-memir`：基础借用/移动规划 + `CowArc` + Zone A `BoundedMap`/`BoundedSet` 容量检查与栈上界估算。
  - `gift-verify` & `gift-verifier`：5 形态 `M0-ANF`、Tier-1 进程内求解器 + CLI `z3` 子进程回退、Wall 2 独立核验（AST 子集、`OneShotLease`、污点、Tier-1 `GFC1 v2`）。
  - `gift-codegen-rust` & `gift-runtime`：`core_m0`（`#![no_std] -F unsafe_code`）+ `data_m1` + `GFTSPAN1` 零泄漏映射；`gift-core-axioms` + E2 Outbox 契约 + `SimRuntime` 种子化 DST + `GFTREC01` 回放。
  - `gift-cli`：`new` / `check` / `verify` / `test` / `replay` / `build` / `run` / `fmt`；基础 Tier-0 `rustc` 直调。
- **明确排除（Out-of-Scope in v0.1）**：`gift-lsp`、`PersistedCps<S>`、`ProdRuntime`、`P3.75` CT/RLS/Const VM、Alethe→`GFC1 v2`、MARCO/Spacer、Cranelift/LLVM、包注册表。

#### Phase 2：`v0.5` 生产级后端平台（Months 5–10，增量 11–15 EM）
> **核心里程碑**：具备完整 IDE 体验、持久化工作流、多租户 RLS、生产级 HTTP/DB 运行时与亚 200ms 极速构建能力，可承载真实生产后端服务。
- **新增能力（Delta over v0.1）**：
  - `gift-lsp`：完整 Salsa 2022 增量数据库、4-Hash `.gift_iface` 防火墙、诊断/悬停/跳转/补全、带外 `250ms` 防抖 `SmtWorkerPool`。
  - `gift-causal` & `gift-runtime`：完整 `PersistedCps<S>` 持久化状态机 + `StaleView<D<S>>` 跨挂起点衰变 + `CpsTenantHeader` MAC + 4-Way 恢复格 + `ProdRuntime`（`axum`/`sqlx`/Postgres WAL & RLS）。
  - `P3.75`：完整 Mode 3 IFC、`std.crypto.ct` 恒定时间检查、统一 `|>` 查询 `RelPlan`（Postgres RLS + DuckDB + Tantivy 预 RRF）、`gift-vm` Role 4 隔离 `const` 求值。
  - `gift-verify`：常驻热 `z3`/`cvc5` 池、`cvc5` Alethe→`GFC1 v2` 证书翻译、BLAKE3 持久化 VC 缓存。
  - `gift-memir`：`PlaceTree` + 局部 `QF_LIA` `split_at_mut`、循环 `CowArc` 提升（`W-MEM-COW-QUADRATIC`）。
  - **Fast-Build & 工程化**：完整 ABI-Keyed 预编译 `.rlib` Sysroot、`mold`/`lld` 自动探测、单共享 `target-cache`、Git/Path 多包工作区与 `gift.lock`、`gift doc` / `gift doctor`。

#### Phase 3：`v1.0` 完整统一后端与生态标准（Months 11–18，增量 12–16 EM）
> **核心里程碑**：冻结 v1.0 语言与 30 模块 `std.*` ABI，完整支持零停机演进、AI 协同、多语言互操作与 SLSA L4 供应链安全。
- **新增能力（Delta over v0.5）**：
  - `gift-memir`：完整 `in_place` 硬约束检查、无色单态化 `no_alloc`、Perceus-lite 精准复用优化。
  - `gift-lsp` & AI 协同：`decide "..."` 4 阶段类型化空洞工作流、`CALC-JOINT-BIDIR-REPAIR` 快速修复、`--export-causal-ir` + `GFI1 v2` 紧凑存根（面向主流前沿 LLM，约 80% Token 压缩）。
  - `gift-verify`：R6 有界 MARCO MUS/MCS 最小冲突反例、Spacer CHC 与有界 `eventually` 活性证明、`gift verify --mutate-spec` 规范变异审计。
  - **零停机演进与互操作**：Axiom A2 跨 Epoch 迁移与 `schema.lock`（`EXPAND -> BACKFILL -> CONTRACT` 无锁 DDL）、`gift bindgen`（OpenAPI 3.1 / Protobuf v3 / TS+Zod / Python+Pydantic v2 / Go / Swift，带 `X-Gift-Schema-FP`）、`wasm32-wasip2` 目标、Cranelift Dev JIT 后端、内容寻址签名包注册表 `gift-pkg`、**P8 SLSA Level 4 构建溯源**。

#### Phase 4：`Class B` 高安全与形式化认证轨道（Post-v1.0，独立专项轨道）
> **核心里程碑**：面向金融清算核心、航空/工业嵌入式与高对抗安全场景，交付可机检的端到端形式化背书与反 *Trusting Trust* 认证。
- **新增能力（Delta over v1.0）**：
  - **LLVM 生产与嵌入式后端**：支持 Cortex-M / RISC-V `#![no_std]` 裸机目标，附带硬件级最坏栈深（`<=16 KiB`）与汇编级恒定时间（CT）验证。
  - **3-Way DDC（Diverse Double-Compiling）**：Rust-0 编译器、LLVM/Cranelift 后端与 `gift-vm`（Role 3）三路异构编译/执行校验，达成位级确定性自举等价。
  - **Lean 4 机检定理门控（Vol8）**：将 `Vol8_Lean4_Core_Gate_16`（16 条核心可靠性定理）与 `Vol8_Lean4_Extended_32`（32 条扩展并发/CPS/IFC/财务定理）与 Wall 2 `GFC1 v2` 核语义对齐并全部 `sorry`-free 通过 CI。

---

### 4.2 36 项 Golden Conformance 黄金一致性测试矩阵与强制门槛

36 套 Golden Conformance 测试集按 6 大核心域均分为 6 组（每组 6 套，覆盖正向编译、运行时位级输出、负向诊断码精确匹配与反例验证），作为各阶段**不可妥协的硬性发布门槛**：

| 测试域（每域 6 套） | 测试编号与逐项验收契约 | `v0.1` 门槛 | `v0.5` 门槛 | `v1.0` 门槛 | `Class B` 门槛 |
| :--- | :--- | :---: | :---: | :---: | :---: |
| **G1：词法、文法与诊断** | `GC-01` 7 构造/30 关键字、`GC-02` 零 `@` 拦截、`GC-03` `f<T>(x)` 零 Turbofish、`GC-04` 换行虚拟分号、`GC-05` 72+ 诊断码、`GC-06` `gift fmt` 幂等性 | **6/6** (`01..06`) | 6/6 | 6/6 | 6/6 |
| **G2：类型、效应、区域与 MVS-2A** | `GC-07` 行效应与循环行拦截、`GC-08` `CoherentDict` 孤儿规则、`GC-09` 3-Zone Seam S1–S5、`GC-10` MVS-2A 零借用错、`GC-11` `split_at_mut` 证明、`GC-12` `W-MEM-COW-QUADRATIC` | **4/6** (`07..10`) | **6/6** (`07..12`) | 6/6 | 6/6 |
| **G3：双墙验证与财务精确性** | `GC-13` `M0-ANF` + Tier-1 `GFC1 v2`、`GC-14` Wall 2 独立复核与 `OneShotLease`、`GC-15` `Decimal<S>`/`FxLeg` `conserves`、`GC-16` Alethe→`GFC1 v2`、`GC-17` MARCO MUS 反例、`GC-18` Spacer CHC/`eventually` | **2/6** (`13..14`) | **4/6** (`13..16`) | **6/6** (`13..18`) | 6/6 |
| **G4：IFC/CT/RLS 与隔离 Comptime** | `GC-19` Mode 3 污点流、`GC-20` `std.crypto.ct` 恒定时间、`GC-21` Rank-2 `'t` Postgres RLS、`GC-22` `gift-vm` Role 4 隔离 `const`、`GC-23` Tantivy 预 RRF 过滤、`GC-24` DuckDB `\|>` 统一查询 | 0/6 | **4/6** (`19..22`) | **6/6** (`19..24`) | 6/6 |
| **G5：持久 CPS、恢复格与 DST** | `GC-25` `SimRuntime` 种子化 DST、`GC-26` `GFTREC01` 位级回放、`GC-27` `PersistedCps<S>` + `CpsTenantHeader`、`GC-28` `StaleView` 跨挂起点衰变、`GC-29` 4-Way 恢复格 R1–R8、`GC-30` E2 Outbox 5 级幂等 | 0/6 | **4/6** (`25..28`) | **6/6** (`25..30`) | 6/6 |
| **G6：演进、互操作、LSP 与供应链** | `GC-31` `schema.lock` 无锁迁移、`GC-32` `decide` 空洞与 `GFI1 v2`、`GC-33` Salsa 增量/全量等价性、`GC-34` `gift bindgen` 多语言契约、`GC-35` `wasm32-wasip2` 产物、`GC-36` SLSA L4 可复现溯源 | 0/6 | 0/6 | **6/6** (`31..36`) | 6/6 |
| **合计强制通过率** | **36 套全量（零 Flaky、零 `#[ignore]`、全平台 CI 绿灯）** | **12/36** | **24/36** | **36/36** | **36/36 + 48/48 Lean4 + 3-Way DDC** |

---

### 4.3 跨阶段性能与可信度 SLA 硬门控总表

| 验收维度 | `v0.1` 硬门控 | `v0.5` 硬门控 | `v1.0` 硬门控 | `Class B` 硬门控 |
| :--- | :--- | :--- | :--- | :--- |
| **Golden Conformance** | **12 / 36** | **24 / 36** | **36 / 36** | **36 / 36** + 48/48 Lean 4 |
| **Warm `gift check` (P95)** | `< 150 ms`（非 Salsa 全量小包） | **`< 50 ms`**（Salsa 2022） | **`< 50 ms`**（100K+ LOC） | **`< 50 ms`** |
| **Tier-0 Dev Rebuild (P95)** | `<= 600 ms` | **`< 200 ms`**（`mold`/`lld` + Sysroot） | **`< 200 ms`** | **`< 200 ms`** |
| **`rustc` 借用错泄露至用户态** | **0%** | **0%** | **0%** | **0%** |
| **Wall 2 `gift-verifier` 外部依赖** | 严格 `{syn, sha2}` | 严格 `{syn, sha2}` | 严格 `{syn, sha2}` | 严格 `{syn, sha2}` + 形式化对应 |
| **`core_m0` 安全性** | `#![no_std] -F unsafe_code` | `#![no_std] -F unsafe_code` | `#![no_std] -F unsafe_code` | + 硬件栈深 `<=16 KiB` & 汇编 CT |
| **构建供应链与反后门** | 零 `build.rs` / 零 proc-macro | + 锁定 `gift.lock` | + **SLSA Level 4** 可复现 | + **3-Way DDC** 位级等价 |

---

### 4.4 显式熔断机制与范围蔓延否决红线（Kill-Switch & Scope-Creep Rejection Criteria）

以下 10 条为**一票否决级熔断规则（Hard Kill-Switches）**。任意 PR、设计变更或发布候选若触碰任意一条，CI 或架构委员会必须立即阻断合并，禁止以“临时妥协 / 后续清理”为由放行：

1. **【熔断-01】Wall 2 TCB 污染红线**：`gift-verifier` 引入任何工作区 Crate 依赖，或引入 `{syn, sha2}` 之外的任何外部 Crate（如 `num-bigint`/`serde`/`toml`/`z3-sys`），立即熔断。
2. **【熔断-02】工作区 DAG 成环或层越界红线**：10-Crate 工作区出现任何循环依赖，或编译器层（Layer 1–4）依赖 `gift-host-rt` 运行时，立即熔断。
3. **【熔断-03】语法宪法破戒红线**：词法器重新引入 `@` 符号、突破 30 个冻结全局关键字上限、引入第 8 个顶层构造（如 `trait`/`impl`/`class`/`mod`），或引入 Turbofish `::<` / `.<`，立即熔断。
4. **【熔断-04】供应链 RCE 红线**：编译器、运行时或标准库引入任何 `build.rs` 构建脚本、Rust proc-macro 或允许编译期 `const` 访问网络/文件系统/环境变量，立即熔断。
5. **【熔断-05】证据格洗白红线**：任何验证路径允许在 `--strict` 或 Zone A 下静默降级 `Proven -> Dst` / `Proven -> Trust`，或允许高置信度定理引用未证明假设，立即熔断。
6. **【熔断-06】Rust 借用错误泄露红线**：任何通过 `gift-check` + `gift-memir` 的合法 `.gift` 程序在下游 `rustc` 阶段触发原生借用检查器报错（E0382/E0499/E0502/E0597 等），视为 P0 级编译器缺陷，阻塞发布。
7. **【熔断-07】增量与全量语义漂移红线**：Salsa 2022 增量校验结果与从零冷启动全量校验结果出现任何诊断差异或 IR 哈希漂移，立即熔断。
8. **【熔断-08】Golden 回归与性能退化红线**：任意已通过的 Golden Conformance 用例回退，或 Warm `gift check` 突破 `50ms` / Tier-0 Dev Rebuild 突破 `200ms`（在 v0.5+）且连续 2 个周期未修复，冻结新特性合入。
9. **【熔断-09】硬裁切范围蔓延红线（v0.1–v1.0 期间无条件否决）**：在 `v1.0` 达成 36/36 Golden 之前，**无条件拒绝**以下 4 类高耗散范围蔓延需求进入主仓：
   - ❌ **原生 UI 渲染栈（`std.ui` / Taffy / Vello / DOM 绑定）**：18–30+ EM 巨坑；前端统一经 `gift bindgen` 生成的强类型 OpenAPI/TS+Zod/Swift 客户端接入。
   - ❌ **原生 GPU Kernel 编译器（`std.gpu` / CubeCL）**：统一通过 Zone C `TrustedNative` Rust FFI 隔离接入。
   - ❌ **分布式 MPST + CALM / `dfir_rs` 编排编译器**：10–16 EM 独立领域，推迟至 v1.5+ 独立扩展团队。
   - ❌ **自研 50M–80M 垂类 AI 模型训练与 GPU 集群管线**：12–24 ML-EM；v1.0 仅交付 `--export-causal-ir` 与 `GFI1 v2` 协议服务主流前沿模型，待真实 `.gift` 语料 `>=10,000` 模块后再立项。
10. **【熔断-10】魔数硬编码回潮红线**：在编译器中新增未归类于 Class 1（物理/数学/协议定律）的硬编码上限（如私自写死 AST 深度、求解器步数、状态字节数而不暴露至 `gift.toml [limits.*]`），立即打回重构。

---

### 4.5 五大基础理论不可能定理的工程缓解与残余风险账本（宪法第 11 条）

| 基础不可能定理 | 管线工程缓解机制 | 明确残余风险边界（诚实披露） |
| :--- | :--- | :--- |
| **Halting / Rice / `QF_NIA`** | Zone A 强制无环有界递归 + `M0-ANF` + `QF_IDL`/EUF/ADT + `I256` 定点线性化；超界目标显式标记 `Dst` 或 `Trust` | 任意非线性算术与无界循环仍可能返回 `Unknown`，需人工补充归纳不变式或显式降级边界 |
| **Spec-to-Intent 语义鸿沟** | `AntiTautology` (`SAT(spec) && SAT(!spec)`) + `gift verify --mutate-spec` 规范变异测试 + `GC` 示例校验 | 形式化证明仅保证实现满足所写 `spec`，无法自动判定业务意图本身是否写错 |
| **Oracle Drift（外部世界漂移）** | `SimRuntime` DST + `E2 Outbox` 5 级幂等格 + 4-Way 恢复格（`AmbiguousHalt`）+ `std.reconcile` 对账 | 外部第三方 API 非幂等抖动无法在纯静态阶段消除，依赖运行时对账与人工介入 |
| ***Trusting Trust*（编译器后门）** | 零 `build.rs`/proc-macro + Wall 2 `{syn, sha2}` 独立核验 + SLSA L4 + Class B **3-Way DDC** | 硬件微码/CPU 硅片级物理后门超出软件编译器防线范围 |
| **CAP / FLP / Two Generals** | `FencingToken` + 原子 `CommittedOk -> Compensated` 墓碑 + `SealMode::Quorum` (CP) vs `Watermark` (AP) 显式选择 | 异步网络分区下可用性与强一致性仍遵循 CAP 权衡，编译器强制开发者显式声明而非隐式掩盖 |

---

## 5. Day-1 启动就绪清单与 Week-1 垂直切片契约

当用户下达实现绿灯指令时，Day-1 至 Week-1 严格按以下确定性排期执行（零探索、零返工、首周即产出端到端可验证二进制）：

| 排期 | 交付目标与涉及 Crate | 强制日终验收标准（Exit Gate） |
| :--- | :--- | :--- |
| **Day 1** | 10-Crate Cargo Workspace 骨架 + 单共享 `CARGO_TARGET_DIR` + CI 守卫 | `cargo metadata` DAG 零环脚本绿灯；`cargo deny` 锁定 `gift-verifier` 仅 `{syn, sha2}`；`GC-01..36` 测试目录就位 |
| **Day 2** | `gift-ir`（最小 `L1-CIR` + `GFTSPAN1` + `gift.diag.v1`）+ `gift-syntax`（LL(1) 子集） | 零 `@` 词法拦截生效；`f<T>(x)` 零 Turbofish 解析通过；`GC-01`、`GC-02`、`GC-03` 绿灯 |
| **Day 3** | `gift-check`（P1–P2 最小类型/效应/Zone 核）+ `gift-memir`（最小借用/移动） | 正确拒绝 Zone A 非法分配与跨 Zone 越界；`verify.rs` 输出无借用冲突的 `MemIrModule` |
| **Day 4** | `gift-codegen-rust`（`core_m0` 双缓冲 `step()` + `GFTSPAN1`）+ `gift-runtime`（`gift-core-axioms`） | 生成的 `core_m0` 通过离线 `rustc -F unsafe_code` 编译，零警告、零堆分配 |
| **Day 5** | `gift-verifier`（`ast_subset` + `linear_lease` + `GFC1 v2` 最小核）+ `gift-cli`（Tier-0 直调） | 端到端跑通 `examples/vault_mvp.gift`（P0 → P8 全通 + Wall 2 离线绿灯 + 输出确定性业务结果） |

> **Week 2+ 推进铁律**：以 Week-1 垂直切片为基线，严格按 `v0.1`（12/36）→ `v0.5`（24/36，`<50ms` check / `<200ms` rebuild）→ `v1.0`（36/36 + SLSA L4）→ `Class B`（48/48 Lean 4 + 3-Way DDC）逐项点亮验收门控，任何违反 10 条熔断红线的提交自动阻断，直至全标准交付闭环。

### 5.2 CI 自动化门控流水线矩阵（PR / Nightly / Release）

每次代码合入与版本发布均由以下 6 条不可绕过的自动化 CI 流水线强制裁决，任一红灯即阻断合入：

| CI 任务名 | 触发时机 | 核心执行命令与检查标的 | 硬性阻断条件（Fail-Closed） |
| :--- | :--- | :--- | :--- |
| **`ci-dag-audit`** | Every PR | `cargo metadata --no-deps` 拓扑校验 + `cargo deny check bans` | 10-Crate 出现任意环边、Layer 越界、或 Layer 1–4 引入 `gift-host-rt` |
| **`ci-wall2-hygiene`** | Every PR | 审计 `gift-verifier` 传递依赖树 + 离线 `rustc -F unsafe_code` | `gift-verifier` 出现工作区依赖或 `{syn, sha2}` 以外的外部依赖，或 `core_m0` 出现 `unsafe` |
| **`ci-golden-conformance`** | Every PR | 全量运行当前里程碑激活的 `GC-01..36`（含正向编译、位级输出与诊断码快照） | 低于阶段门槛（`v0.1`: 12/36、`v0.5`: 24/36、`v1.0`: 36/36），或出现 1 例 `rustc` 借用错泄露 |
| **`ci-salsa-equiv`** | Every PR (`v0.5+`) | 随机编辑序列 Fuzz：对比 Salsa 2022 增量结果与从零冷启动全量结果 | 出现任何诊断差异、4-Hash `.gift_iface` 漂移或 `L1-CIR` 字节不一致 |
| **`ci-perf-sla`** | Nightly & Release | 标准基准库（100 模块 / 100K LOC）压测 Warm `gift check` 与 Tier-0 Rebuild | P95 连续 2 周期超出 `<50ms` (`gift check`) 或 `<200ms` (Tier-0 Dev Rebuild) |
| **`ci-repro-slsa-ddc`** | Release (`v1.0` / `Class B`) | 双机离线无网络构建对比 + SLSA L4 溯源签名 + Class B 三路 DDC / Lean 4 (`Vol8`) | 构建产物 SHA-256 不一致、SLSA 校验失败、三路 DDC 语义分歧或任意 Lean 4 定理含 `sorry` |

### 5.3 版本冻结与跨卷 SSOT 一致性签核

1. **零漂移联动要求**：本蓝图作为 `Vol7` 实现契约，与 `Vol1`（7 构造/30 关键字文法）、`Vol2`（MVS-2A 与行效应语义）、`Vol3`（Wall 2 与 Mode 3 安全）、`Vol4`（PersistedCps 与 4-Way 恢复）、`Vol5`（30 模块 `std.*`）、`Vol6`（`GFC1 v2`/`GFI1 v2`/`GFTSPAN1`/`GFTREC01`/`GFVM1` 线格式）及 `Vol8`（Lean 4 48 条定理门控）构成单一事实源（SSOT）。
2. **变更控制铁律**：任何涉及阶段边界调整、Crate 依赖新增或验收门槛下调的提案，必须先提交正式 ADR 并在本契约与 `Vol0` 索引中同步更新，严禁在实现代码中“先斩后奏”偏离本蓝图。
