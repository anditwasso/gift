> **语言**: [English](../../../../spec/08_TOOLCHAIN_TESTING_LSP_AND_PKG.md) | **简体中文**
> *注：本文为英文规范性原件的非规范性简体中文参考译本；如有语义歧义，一律以英文规范性原件为准。*

# 08 · 工程工具链、运行时分层、测试模糊测试、百万行 LSP 与包安全规范

| 元数据项 | 规范值 |
| :--- | :--- |
| **文档编号** | `GIFT-CLEAN-SPEC-08` |
| **规范版本** | `Gift Core v1.0`（Clean Spec v1.0 SSOT） |
| **规范状态** | `Normative` |
| **规范用语** | 本文档中的 `MUST`、`MUST NOT`、`REQUIRED`、`SHALL`、`SHOULD`、`MAY` 按 [RFC 2119](https://datatracker.ietf.org/doc/html/rfc2119) 解释 |

## 1. 工具链核心架构不变量与 3-Binary 正交切分

1. **零 `@`、零 `rustc`、零 `test_*` 字符串魔法**：测试发现、派生、FFI 隔离、构建缓存与诊断抑制一律不使用 `@` 注解、不使用 `rustc` 主路径、不依赖 `test_*`/`bench_*` 函数名前缀约定。
2. **零构建期任意代码执行**：永久禁止 `build.rs` 与过程宏；外部 Schema 代码生成统一收口至零能力 `Wasm-Det` 纯函数生成器与 `GFCAS2-Build`。
3. **统一输出格式与 3 路退出码契约**：所有静态检查、验证、重构与审计输出均 `MUST` 支持 `--format <human|json|sarif|llm-compact>`（含 OASIS SARIF 2.1.0 与 `--llm-compact`）。退出码严格三分：`0`（零错误）、`1`（用户源码、契约、类型或验证失败）、`2`（CLI 参数非法、I/O 故障或编译器内部不变量违背）。
4. **3-Binary 互不相交职责切分（Containing MECE）**：工具链按信任墙与生命周期严格划分为三个独立可执行文件，禁止跨二进制重叠子命令或混用信任背书：

| 二进制 | 信任墙 | 独占生命周期域 | 独占子命令集合 | 严禁越界职责 |
| :--- | :---: | :--- | :--- | :--- |
| **`giftc`** | Wall 1 | 源码编写、前端/IR/优化/代码生成、本地执行与测试、IDE/AI 协议、本地包清单 | `check`, `verify`, `build`, `run`, `test`, `fmt`, `lint`, `fix`, `doc`, `inspect`, `compat-check`, `bindgen`, `eject`, `lsp`, `mcp`, `doctor`（仅编译器子系统）, `pkg`（`init/add/update/lock/check`，复用 `gift-ops-core` MVS 与 `GFCAS2-Pkg`） | 严禁宣称 Wall 2 独立终审背书；严禁承载集群级 SRE 探针、PITR 粉碎或 SBOM 发布签名 |
| **`gift-verifier`** | Wall 2（0 外部依赖） | 独立零信任 4-Gate 产物与证明核验 | `verify-gfc3`（Gate 1）、`verify-gate2`（`src-za`/`memir`）、`verify-gate3`（`rv64`/`a64`/`x86`/`wasm`/`mpk`/`ct`）、`verify-gate4`（`epoch-lens`/`spirv`/`mmio`/`srp`）、`gates`、`self-test`（保留 `--*` 兼容标志） | 严禁引入第三方 crate、网络 I/O、求解器启发式或代码生成 |
| **`gift-ops`** | Wall 1（运维控制面） | 供应链鉴证、可复现构建、Day-2 SRE 与 GDPR 合规 | `sysroot`, `ddc`, `sbom`, `publish`, `pitr`, `chaos`, `probe`（`/startupz`、`/livez`、`/readyz`、`/metrics`）, `telemetry`（仅 OTLP 推送导出，严禁与 `probe /metrics` 重复）, `calibrate`, `replay`（生产 `GFTREC01` 回放审计）, `doctor`（仅运维控制面健康与 `ops_hardening_posture`） | 严禁编译 `.gift` 源码；严禁重复维护不兼容的 `pkg` 锁格式；严禁将自身姿态混同于 Wall 2 TCB |

## 2. 零 `@` 测试、仿真、属性、模糊、基准与测试-代码分离体系

### 2.1 双正交发现机制（编译域 × 一阶 `port`）

一个顶层函数成为可执行测试/验证入口，当且仅当同时满足：
1. **编译域**：位于 `*_test.gift`、`tests/`、`fuzz/` 或 `benches/`；
2. **一阶 `port`**：签名声明 `port Test`、`port Sim`、`port Prop`、`port Fuzz` 或 `port Bench` 之一。

- 以上 5 个测试端口在类型系统中强制标注 **`TestOnly !ZoneA`**；测试入口函数仅接受 0 个业务参数或框架注入的单一 `port` 测试上下文，且任何 Zone A/B/C 生产构建（`giftc build`）`MUST NOT` 编译、链接或引用任何 `TestOnly` 符号或测试编译域（违者报 **`E-TEST-DOMAIN-LEAK`**）。白盒测试文件 `<stem>_test.gift` 严格保持 0 入度（禁止被其他模块导入）并与同目录 `<stem>.gift` 1:1 词干配对（无配对目标报 **`E-TEST-ORPHAN-WHITEBOX`**），运行于 `TestOnly` 域对 `<stem>.gift` 拥有 `private(_)` 白盒权限；`RevDepCSR` 为其维护 `EdgeKind::WhiteBox` 边并订阅 `(GFI2-GUA, GFI2-PRIV)`（48B `GFI2_PRIV_header` 冻结于 `wire_protocols_v1.json`）。

### 2.2 `by Arbitrary`、`ChoiceTape` Shortlex、`ddmin_dst`、`GFTREC01` 帧表与 DST 故障模型

- 代数类型通过 `by Arbitrary` 零宏合成跨架构确定性生成器，消费有限字节流 `ChoiceTape`。
- `ChoiceTape` 缩减严格沿良基 **Shortlex 序**（先长度更短，等长按无符号字典序更小）单调收敛；确定性伪随机数范围采样 `DetRng::next_range` `MUST` 采用无模偏拒绝采样（禁止直接 `% upper`）。
- `port Sim` 捕获失败时，**`ddmin_dst`** 二分剔除无关故障注入事件与空闲时钟片，输出最小因果轨迹；`SimHost` 故障注入器 `MUST` 覆盖 **4 轴 12 类正交故障**：网络轴（延迟/丢包/乱序/重复/比特篡改/分区）、存储轴（超时/撕裂写/崩溃丢 `fsync`/位翻转/磁盘满）、节点轴（进程暂停 `ProcessPause` / 崩溃重启 `CrashRestart`）与时钟轴（阶跃跳变 `StepJumpNs` / 速率漂移 `RateDriftPpm`）。
- 线性化检验器 `HistoryOp` `MUST` 将返回时间与输出建模为可选值（支持崩溃/分区导致的未返回在途操作），差分预言机 `MUST` 同时比对正常返回与陷阱终止态（`Return` / `Trap`）、执行步数与审计摘要一致性。
- **统一 `GFTREC01` `FrameKind` 冻结编码（`0x0001..0x000C`）**：运行时飞行记录仪、`gift-ops replay` 与 `tests/regressions/*.gftr` `MUST` 共享同一 `frame_kind` 空间（`0x0001 Step`、`0x0002 Effect`、`0x0003 Checkpoint`、`0x0004 AmbiguousHalt`、`0x0005 ShredTombstone`、`0x0006 SimNet`、`0x0007 SimClock`、`0x0008 SimFault`、`0x0009 SimRng`、`0x000A Reserved`、`0x000B ReproMeta`、`0x000C ChoiceTape`），禁止在工具链与运行时之间分叉编号。凡缩减得到的失败反例，`MUST` 自动落盘至 `tests/regressions/<sym16>_<fail16>.gftr` 并绑定目标符号哈希（孤儿轨迹报 **`E-REGR-ORPHAN`**），每次 `giftc test` 默认全量确定性回放。

### 2.3 `b.black_box` 与 Tier 2 `profile-superopt-fuzz`

- **`b.black_box`**：严格作为 `port Bench` 上的普通成员方法定义，严禁扩张 L0 核心原语集；后端将其降级为不透明优化屏障。
- **Tier 2 `profile-superopt-fuzz`**：在 GPQ 优化后挂载 **`GpqCovPass`**（边覆盖位图 + CMP-Log 多字节拆分）并直接链接商用免费 [**`LibAFL`**](https://crates.io/crates/libafl) 驱动多核模糊测试。

### 2.4 Wall 1 与 Wall 2 测试-代码物理分离规则

- **Wall 2 TCB 零容忍隔离**：`crates/gift-tcb-core`、`tcb/gift-mk-*`、`tcb/gift-verdict-mux` 与 `bin/gift-verifier` 的 `src/` 生产源码树内 `MUST NOT` 包含任何内联 `#[cfg(test)]` 模块、测试桩或演示断言（`0` 测试行）；所有 Wall 2 单元测试、边界向量与红队回归 `MUST` 物理放置于独立 `tests/` 集成测试目录，防止测试代码膨胀审阅面或干扰 TCB SLOC 审计。
- **Wall 1 源码/测试边界**：所有零私有符号依赖的黑盒与集成测试 `MUST` 置于 `<crate>/tests/` 目录，禁止滞留于 `src/*_tests.rs`；仅在确实需要访问 crate 私有内部数据结构时，允许在 Wall 1 crate 内部保留受限白盒测试文件，并受独立代码行门禁约束。

## 3. 1M LOC Salsa 2022 增量引擎、三层 `GFI2` 摘要与 LSP 3.17 / MCP 2.0 边界

### 3.1 三层正交 `GFI2` 摘要与 Early Cutoff

全链路增量 Early Cutoff `MUST` 基于单一事实源模块计算的完整 **256-bit `SHA-256`** 摘要（严禁 4 字节或 64-bit 截断），并将模块指纹严格划分为三层互斥摘要：

| 摘要层级 | 域分离前缀 | 强制纳入内容 | 强制排除内容 | 失效传播边界 |
| :--- | :--- | :--- | :--- | :--- |
| **`GFI2-GUA`**（256-bit） | `GFI2-GUA-MOD\0` | 导出 `fn`/`type`/`port`/`unit` 签名、效果行、Zone 标签、公开 `always`/`keep`/`never` 契约、公开重导出 | 私有项、私有导入、函数体、空白与注释 | 触发所有 `EdgeKind::PublicDep` 与 `EdgeKind::WhiteBox` 依赖方 |
| **`GFI2-PRIV`**（256-bit） | `GFI2-PRIV\0` | 去 trivia 规范化后的私有项、私有导入、函数体与局部 `check` 子句 | 空白、行注释（`//`/`///`）、原始字节偏移 | 仅触发当前模块 IR/求解缓存与同词干 `EdgeKind::WhiteBox`（`<stem>_test.gift`） |
| **`GFI2-SRC`**（256-bit） | `GFI2-SRC-V1\0` | 原始 UTF-8 源码完整字节流 | 无 | 仅更新 `LineIndex`、`GFTSPAN1` 字节偏移与格式化投影 |

- 依赖图采用增量 **`RevDepCSR`** 反向压缩稀疏行矩阵，显式区分 `EdgeKind::PublicDep` 与 `EdgeKind::WhiteBox`；瞬态数据分配于线程局部 **`ScratchGuard`**，跨修订只读结构打包为 **`Arc<PackedSlab>`**。

### 3.2 两阶段反向引用查找

- **阶段 1**：每包不可变内存映射 **`fst`** 分片导出索引 + 每模块缓存行对齐 **64B `IdentBloom`** 粗筛（未命中零解析、零 I/O）；
- **阶段 2**：仅对命中候选模块按需触发 Salsa 精确语义绑定校验。

### 3.3 LSP 3.17 与 MCP 2.0 正交工具面及四项强制重构

`gift-lsp` 通过同一 Salsa 2022 `WorkspaceIndex` 为人类编辑器（LSP 3.17，`giftc lsp --stdio`，`Content-Length` 帧）与外部 AI Agent（MCP 2.0，`giftc mcp --stdio`，换行分隔 JSON-RPC 2.0）提供零漂移投影，二者按职责严格划分：

- **LSP 3.17 独占能力**：`didOpen`/`didChange`/`didClose`、`publishDiagnostics`、`completion`（覆盖全部 58 个 `std.*` 模块，严禁硬编码子集）、`references`、`prepareRename`/`rename`、`codeAction`、`formatting`、`semanticTokens/full`。所有内部集合遍历 `MUST` 使用确定性有序容器（`BTreeMap`/`BTreeSet`），禁止 `HashMap` 引入非确定性排序；快捷修复严禁生成 `keep true` 等空真契约，缺省后置条件须插入显式 `decide` 洞。
- **MCP 2.0 独占能力**：统一 8 工具 `McpTool::ALL` 注册表（`tools/list` 必须完整暴露全部 8 项，禁止隐藏扩展工具），独占 `gift.gfi2_summary`（返回完整 64-hex `gfi2_gua_sha256`/`gfi2_priv_sha256`）、`gift.solve_decide_hole`（MARCO MUS/MCS）、`gift.export_causal_quadruple`（`gift.causal_quadruple.v1`）与 `gift.apply_patch_preview`（纯内存干跑 + `SpecImmutableGuard`）。共享查询（`hover`/`definition`/`inlayHint`）复用与 LSP 完全一致的底层查询函数。
- **LSP 3.17 四项强制重构与不动点 `giftc fix`**：
  - **跨包语义 `Rename`**：冲突前置校验 + 同步更新测试域；
  - **`Extract Function`**：自动切片自由变量并经行多态归约推导**最小充分 `port` 行**；
  - **Zone 感知 `Auto-Import`**：按当前光标所在 Zone 与编译域严格过滤候选（Zone A 屏蔽 Zone B/C 与 `TestOnly`）；
  - **不动点 `giftc fix` + `SpecImmutableGuard`**：仅自动应用标记为 `MachineApplicable` 的结构化补丁直至收敛（上限 16 轮，支持 `--fill-decide`）；落盘前 `SpecImmutableGuard` `MUST` 拦截任何修改、削弱或删除 `always`/`keep`/`never`/`check` 契约、精化谓词、Zone 声明、公开 `port` 边界或 `trusted_native.lock` 的自动修复补丁（用户显式触发的语义 `LSP Rename` 在保持 AST 语义等价的前提下允许同步重命名契约内引用的标识符）。

## 4. 包管理、菱形依赖、`GFCAS2-Pkg` 防投毒与供应链运维契约

### 4.1 MVS、`MajorCompat` 与 `GFCAS2-Pkg` 零执行审计

1. **MVS 最小版本选择**：依赖解析始终选择满足所有下界约束的最小版本，无回溯启发式漂移；环状包依赖立即拒止（`E-MOD-PKG-CYCLE`）。
2. **`PkgKey = (Name, MajorCompat, Hash64)` 菱形隔离**：当 `Major >= 1` 时 `MajorCompat = (Major, 0)`，`Major == 0` 时 `MajorCompat = (0, Minor)`（兼容 SemVer 0.x 破坏性变更，严禁静默合并 `0.1.0` 与 `0.2.0`）；同 `(Name, MajorCompat)` 经 MVS 收敛共享类型与 Coherence，跨主版本完全隔离。`Hash64` 仅作符号修饰短标签（碰撞报 `E-PKG-KEY-COLLISION`），完整校验强制用 256-bit `BLAKE3`。
3. **`GFCAS2-Pkg` 四元 `BLAKE3` 与零执行能力审计**：
   - 绑定 256-bit `BLAKE3` 四元摘要 `(h_src, h_manifest, h_effect, h_gen)`；
   - 安装期**严格零执行**，纯静态重算 `EffectManifest` 并校验 `h_effect`（不匹配报 `E-PKG-EFFECT-MISMATCH`）；
   - **调用边符号级单调衰减与高阶闭包能力闭合（菱形安全闭合）**：对任意跨包调用边 $P \to C::f$，强校验 $\text{Eff}(f) \subseteq B_{\text{eff}}^{\text{path}}(P) \cap B_{P \to C}$（违者报 `E-PKG-CAP-EXCEEDED`）；若传入高阶闭包/端口参数 $\rho_{\text{arg}}$ 至 $C::\text{apply}(f)$，要求 $\text{Eff}_{\text{own}}(C::f) \subseteq B_{P \to C}$、$\theta(\rho_{\text{arg}}) \subseteq B_{\text{eff}}^{\text{path}}(P)$ 且该高阶参数满足 `!Escape(C)`（禁止跨包逃逸或持久化，违者报 **`E-PKG-CAP-ESCAPE`**）。敏感端口永久禁止存入全局静态存储（`!GlobalStatic`）并禁止包级 `init()` 构造器。
4. **零 `build.rs` / 零 proc-macro**：外部 Schema 生成器统一以零能力 `Wasm-Det` 纯函数运行并由 `GFCAS2-Build` 按内容寻址缓存。

### 4.2 6 路 DDC、GDPR PITR 粉碎、确定性 SBOM 与 SRE 生命周期状态机

1. **6 路异构 DDC 正交验证**：`gift-ops ddc` `MUST` 校验全部 6 条独立后端/执行引擎集合（`DirectX86_64`、`DirectAArch64`、`DirectRiscv64`、`CraneliftX86_64`、`WasmDet`、`ReferenceVm`），缺失任一通道或存在 1-bit 语义/摘要差异即报 `E-DDC-HASH-MISMATCH` 失败闭环。
2. **GDPR PITR 密码学粉碎闭环**：`gift-ops pitr` 统一归口 `replay_pitr_scrub` 与 `verify_pitr_shred_tombstones`，通过 `GFTREC01` `ShredTombstone`（`0x0005`）帧与 Merkle 擦除墓碑验证租户密钥销毁后快照与回放日志不可恢复。
3. **确定性 SBOM 与商用免费许可门禁**：`gift-ops sbom` 输出 SPDX 2.3（必含基于 `SOURCE_DATE_EPOCH` 的确定性 `creationInfo.created`、`licenseDeclared`/`licenseConcluded` 与实际 crate 版本）及 CycloneDX 1.5；任何非商用免费白名单许可在打包与发布前硬拦截（`E-LIC-FORBIDDEN`）。
4. **无非法状态 SRE 生命周期 FSM**：`gift-ops probe` 采用代数枚举 `LifecycleState = Booting(RecoveryGate) | Ready | Draining | Finalizing | Halted | Deadlocked` 消除布尔组合非法状态，确定性投影为 `/startupz`（`!Booting`）、`/livez`（`!Halted && !Deadlocked`）、`/readyz`（`Ready`）与 `/metrics`（错误计数键严格受限于注册诊断码集合，杜绝高基数指标爆炸）。

## 5. 6 层无环运行时栈、统一能力投影与 Zone C 分级 FFI 隔离

### 5.1 6 层无环运行时栈（L0–L5）

为消除运行时宿主门面重叠、秘密内存分叉与能力静默提权，运行时严格按 6 层单向依赖组织：

| 层级 | 职责边界（ME） | 强制约束与禁止行为 |
| :---: | :--- | :--- |
| **L0 隔离原语层** | 仅包含 `gift-secret-mem`（`PROT_NONE` 护卫页、`mlock`、`MADV_DONTDUMP`/`MADV_WIPEONFORK`、抗 DSE 易失归零）与 `gift-ffi-bridge`（`extern "C"` 入口、指针/对齐校验、`catch_unwind` 与粘滞中毒锁） | 唯一允许受 Miri 审计 `unsafe` 的边界；零策略逻辑、零 TCB 核验 |
| **L1 核心资源核** | 独占唯一物理实例：`GenerationalArena`（仅非秘密堆）、`SecretArena`（独占全部秘密字节，接入 L0）、`StructuredScheduler`（宿主计量燃料）、`SignalCoordinator`（`Ring_Biz` / `Ring_Wal` 双环 + `ForceRevoked` 超时）、`ChaCha12` `DetRng` | `#![forbid(unsafe_code)]`；零 OS 系统调用、零协议解析 |
| **L2 统一能力与 OS 沙箱** | 独占统一能力投影链：`B^5` 负能力格 -> 13-bit 正交 `CapSet`（显式拆分 `FsRead`/`FsWrite`、`ClockMono`/`ClockWall`、`NetLoopback`/`NetExternal`、`Stdio`/`EnvRead`/`Signal`/`Subproc`/`Ffi`/`Ai`/`Entropy`）-> `CapabilityPolicy` -> 6 类 IPv4/IPv6 SSRF 互斥分类与 `cap-std` 目录句柄沙箱 + 不可擦除 SHA-256 哈希链审计日志 | 严禁往返转换提权；严禁提供清空审计日志接口 |
| **L3 `std.*` 宿主服务桥** | 实现 `http`/`tls`/`sql`/`tx`/`outbox`/`cache`/`ratelimit`/`observe`/`ai` 等有状态驱动，**全部委托** L1/L2；58 个 `std.*` 模块按 3 态 `DstClass`（`PureDet` / `SimMockedDet` / `NonDetExternal`）精确分类 | 严禁复制 `OsIoHost`/`Arena`/`Scheduler` 实例；严禁暴露裸 `&mut Arena` 绕过秘密与审计门禁 |
| **L4 执行与 ABI 前端** | `UpqVm`（增量抢占式 `VmStepper`，强制 `ArithFault 0x0010..0x0015` 映射为不可重试 `HALT`）与 `NativeHostRuntime`（`CapHandle` 级联吊销 CSpace + `GFABI1`/`Outcome4`/`GFPORT1`/`BudgetEntryV1`）共享同一 L1–L3 内核 | 严禁信任调用方自报 `cap_mask`；严禁将算术陷阱降级为可重试 `FAIL` |
| **L5 验证与混沌测试面** | `SimHost`、Jepsen 线性化检验器与 3 路差分预言机 | 仅限测试编译域，严禁未经 `port Sim` 链接进生产路径 |

### 5.2 Zone C 分级零妥协 FFI 隔离规范

| 分级 | 隔离后端 | 强制规则与适用场景 |
| :--- | :--- | :--- |
| **Level 0（默认强制）** | [**`RLBox`**](https://rlbox.dev/) / `Wasm-Det`（+ Segue / ColorGuard） | 所有 Zone C 原生依赖默认经软件故障隔离（SFI）沙箱加载；跨边界返回值强制标记 `Untrusted<T>` |
| **Level 1（Tier 2 `profile-hw-isolation`）** | **`MPK + Seccomp`**（x86-64） / **`CHERI`**（能力硬件） | 显式启用 `profile-hw-isolation` 时可用；`MPK` 路径 `MUST` 配合 `gift-mk-mpk-x86` 扫描杜绝未授权 `WRPKRU`/`XRSTOR`。**明令禁止单独使用 ARM MTE 充当安全隔离边界**（MTE 4-bit 标签仅具 1/16 概率碰撞抗性，仅可作调试辅助） |
| **逃生舱（显式审计）** | **`IsolatedPool`**（独立 OS 进程池） / **`trusted_native.lock`** | 极少数无法沙箱化的原生驱动/库：`IsolatedPool` 通过 IPC 隔离进程故障；直接链接需在 `trusted_native.lock` 中逐符号哈希锚定并降级证据等级为 `Trust` |

## 6. 高频标准库商用免费轮子清单

所有标准库高频基础组件均强制采用 100% 商用免费开源许可（MIT / Apache-2.0 / Unicode-3.0 兼容）的成熟轮子，禁止重复造轮子或引入 GPL 依赖：

| 能力领域 | 推荐/冻结轮子 | 确定性与安全契约 |
| :--- | :--- | :--- |
| UTF-8 向量化校验 | `simdutf8` | 线性时间无分支 UTF-8 验证 |
| Unicode 分词与规范化 | `icu_segmenter` / `icu_normalizer`（ICU4X） | 零宿主系统 ICU 依赖、跨平台结果一致 |
| 正则表达式 | `regex-automata` | 强制 $O(M \cdot N)$ 自动机引擎，彻底防御 ReDoS 回溯爆炸 |
| 日期、时间与时区 | `jiff` + `tzdb-bundle-always` | 内嵌确定性时区数据库，消除宿主 `/usr/share/zoneinfo` 漂移 |
| 确定性伪随机数 | `rand_chacha`（锁定 **`ChaCha12`**） | 唯一实现 `port DetRng`，全 6 端逐比特一致 |
| 密码学安全随机源 | `getrandom` | 仅通过 `port CryptoRng` 在 Zone B/C 暴露，Zone A 禁止调用 |

> **原仓诊断与工具链锚点**。历史交叉表 `machine/repo_fused/repo_diagnostics_crosswalk.json` 保留历史基线提交（prior baseline commit）的导入记录，含原样匹配、导入时匹配和退役标记。现行诊断的意义由 `machine/diagnostics_v1.json` 和实际发出诊断的阶段定义。沿用历史处理策略前，须核对原触发条件、现行诊断和实际输出。`stdlib.sig` 与 `wire_formats.schema.json` 的原件摘要保存在 `machine/repo_fused/repo_extra_anchors.json`。
