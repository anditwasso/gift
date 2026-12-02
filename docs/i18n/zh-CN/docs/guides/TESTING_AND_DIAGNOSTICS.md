> **语言**: [English](../../../../guides/TESTING_AND_DIAGNOSTICS.md) | **简体中文**

# 测试、诊断、确定性仿真与 IDE 工作流指南

本指南涵盖开发者验证工作流、Clean Spec v1.0 诊断族修复方案（[`spec/machine/diagnostics_v1.json`](../../../../../spec/machine/diagnostics_v1.json) 中共 `98` 个诊断码）、确定性 `GFTREC01` 仿真回放、`giftc inspect` 分析，以及编辑器/智能体集成（`lsp` / `mcp`）。

## 1. 按变更范围划分的仓库门控

全部仓库级机械门控（`just docs-sync`、`just docs-check`、`verify_v02_world_standard.py`、`just dag`、`just sloc`、`just spec-check`、`just gates`、`just proofs`）均统一索引在一份权威触发矩阵中：[**`scripts/README.md`**](../../../../../scripts/README.md#verification-commands)。

> 在 ARM64 宿主上运行 `cargo test --workspace` 时，请传入 `--features gift-codegen/cranelift-cross`（[`ci.yml`](../../../../../.github/workflows/ci.yml)）。

---

## 2. Clean Spec v1.0 诊断族与最小修复手册

在默认启用 `industrial-cli` 特性时，`giftc` 使用 `miette` 渲染源码跨度。排查诊断码时，请始终对照 [`spec/machine/diagnostics_v1.json`](../../../../../spec/machine/diagnostics_v1.json)（`95` 个错误 + `3` 个警告）；对于 Clean Spec 注册表之外的发射器专属规则，请对照对应发射 crate（例如 [Rust-0 审计规则](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-audit-rules)）。

| 诊断前缀族 | 发射子系统 | 典型根因 | 最小权威修复 |
| :--- | :--- | :--- | :--- |
| **`E-LEX-*`**（`BIDI`、`CR`、`DOUBLE_UNDERSCORE`、`NO_AT`、`NO_SEMI`、`NO_BLOCK_COMMENT`、`NO_OPT_CHAIN`） | `gift-syntax`（词法器） | 不可见 Unicode Bidi 控制字符（`U+061C`、`U+200E..F`、`U+202A..E`、`U+2066..9`）、裸 `\r`、`__*` 名称、`@`、`;`、`/* */` 或 `?.`。 | 规范化为 LF、剥离 Bidi 码点、将 `__*` 改为单 `_` 私有名称、用换行 ASI / `?`/`??`/`match` / `//` 替换 `;`/`?.`/`/* */`。 |
| **`E-SYN-*`**（`LOOP_CTRL_OUTSIDE`、`WILDCARD_IMPORT`、`NO_UNSAFE`、`NO_MACRO`、`CHAIN_ASSIGN`、`UNMATCHED_DELIM`） | `gift-syntax`（解析器 / ASI） | `for` 循环外的 `break`/`continue`、`bind a.*`、`unsafe`、宏语法、`a = b = c` 或嵌套深度 `> 256`。 | 将循环控制留在 `for` 体内、使用显式 `bind` 项列表、通过 `port` 路由宿主 FFI、展开链式比较/赋值。 |
| **`E-TYP-*` / `E-VIS-*` / `E-COH-*` / `E-ABI-*` / `E-LAY-*`** | `gift-typeck` | 未标注的歧义表达式、多态递归（`HB-04`）、公共签名泄露私有类型、孤儿 `give`、跨 `GFABI1` 传递 `Secret<T>` 或零大小线性类型。 | 在模块/`port` 边界添加显式签名契约、避免在公共导出中暴露私有类型、将 `Secret<T>` 保留在 Zone A/B 边界内。 |
| **`E-MEM-*`**（`MOVE_WHILE_BORROWED`、`DISJOINT_FAIL`、`LINEAR_EARLY_EXIT`、`LOOP_BORROW_CONFLICT`、`VIEW_ESCAPE`） | `gift-mem`（`PlaceTrie`、NLL、Perceus） | 移动/修改处于活跃借用下的值、在 `?`/`break` 路径上未消费 `BufLease`，或将 `FrozenView` 返回到作用域之外。 | 在每条早退分支上消费线性句柄、拆分投影字段，或返回所有权值而非受限作用域视图。 |
| **`E-EFF-*` / `E-ZONE-*` / `E-CAP-*` / `E-PORT-*` / `E-TIME-*`** | `gift-effect`、`gift-typeck`、`gift-runtime` | `within` 中使用环境挂钟时间、非法的 `Zone A <-> Zone C` 调用、在 Zone C 外使用 `ptr2int`、缺少 `--allow-*` 能力，或在非 CPS 帧中挂起 CPS。 | 向 Zone B/C 传入显式 `port` 能力、在 `giftc run` 上授予 `--allow-{net,fs,clock,env,ai}`、保持 Zone A 纯净且有界。 |
| **`E-DECIDE-*` / `E-VER-*` / `E-GFC3-*` / `E-TCB-*` / `E-MUX-*`** | `gift-verify`、`gift-tcb-core`、`gift-verdict-mux` | 求解器预算耗尽（`QF_NIA` / 非线性边界）、`GFC3-v1` 中畸形/超长 varint 或 VC 哈希失配，或试图洗白证明。 | 收紧线性/区间守卫（`always`/`check`）、将 `--emit-gfc3` 重新绑定到精确源码/产物摘要，或使用显式 `decide("reason")`（降级为 `Trust`）。 |
| **`W-DECIDE-*` / `W-MEM-*` / `W-SEC-*`** | `gift-verify`、`gift-mem`、`gift-effect` | 歧义的非严格 `decide`、相邻可变字段存在伪共享风险，或依赖机密值的终止侧信道。 | 收窄领域边界、跨缓存行隔离可变字段，并保持机密循环次数为常量上界。 |

### 历史诊断映射纪律

处理历史缺陷报告或前代工作区迁移工单时，先在 [`spec/machine/repo_fused/repo_diagnostics_crosswalk.json`](../../../../../spec/machine/repo_fused/repo_diagnostics_crosswalk.json) 中查找导入的对应关系，再核实当前 crate 中实际发射该诊断的谓词与源码跨度，随后再采取行动。已知的谓词偏移（例如历史 Bidi 与链式赋值、能力预算与缺失编解码器、栈溢出与原子区排序等）记录于 [`OPEN_GAPS.md`](../../../../../OPEN_GAPS.md#historical-requirement-routing)。

---

## 3. 本地自检、确定性仿真与检视工作流

可直接对任意 `.gift` 模块运行以下 `giftc` 子命令（精确标志参考见 [CLI_REFERENCE.md](../../../../reference/CLI_REFERENCE.md#giftc-commands)）：

```sh
# 1. Verify all 9 linked subsystems + UpqNode (16B) + embedded std (58 modules)
cargo run --locked -p giftc -- doctor

# 2. Verify Tier-2 DST deterministic trace replay (GFTREC01, dual SimRuntime seed=2026)
cargo run --locked -p giftc -- test

# 3. Inspect IR Spine, 12-pass Optimizer, George-Appel IRC, Pettis-Hansen, Wall 1 ranges, and PersistedCps
cargo run --locked -p giftc -- inspect examples/v1_showcase/02_fib_compute.gift

# 4. Canonical formatting check, static lint (SARIF 2.1.0 model), and dry-run/in-place fix
cargo run --locked -p giftc -- fmt examples/v1_showcase/01_payment_ledger.gift --check
cargo run --locked -p giftc -- lint examples/v1_showcase/01_payment_ledger.gift
cargo run --locked -p giftc -- fix examples/v1_showcase/01_payment_ledger.gift
```

- **`giftc inspect` 的证据边界**：`inspect` 报告 Wall 1 IR/优化器计数器、IRC 寄存器命中率、Pettis-Hansen 基本块布局、Wall 1 `VerifiedRange` 数量以及 `PersistedCps` 帧分析。独立的密码学/语义验证另行通过 [`gift-verifier`](../../../../../TRUST_BOUNDARY.md#4-gate-verification-pipeline-bitmasks--gfc3-v1-certificate-binding) 执行。

---

## 4. 编写可靠回归测试与分诊闭环

将回归测试放在**发射该诊断的 crate**（`crates/gift-{syntax,typeck,mem,effect,verify,codegen,runtime}`）中；若进程退出行为属于契约一部分，则放在 CLI 集成测试中：

1. **成对保留正向与最小化负向夹具**：同时保留一个被接受的对照输入和一个最小化失败输入；确保篡改诊断码、源码跨度或严重级别——或错误接受无效输入——都会令测试失败。
2. **记录确定性回放种子**：对于随机化测试或混沌/确定性仿真测试（DST）回归，固定随机种子、`SimFault` 调度表、环境/特性标志及精确复现命令。
3. **在拒绝阶段根治**：在访问前校验索引、在依赖静态边界前先约束领域输入，并将宿主副作用路由至显式 `port` 接缝——然后同时重跑失败夹具与正向对照。

---

## 5. LSP（`3.17`）与 AI 原生 MCP 集成

- **VS Code 扩展**：本地扩展安装（`syntaxes/gift.tmLanguage.json`、`giftc` / `giftc-multiline` 问题匹配器、stdio LSP）请参阅 [`editors/vscode-gift/README.md`](../../../../../editors/vscode-gift/README.md)。
- **直接 stdio 服务与一次性智能体查询**：
  - `giftc lsp`（或 `giftc lsp --stdio`）— 启动基于 `Content-Length` 分帧的 JSON-RPC 3.17 语言服务器（`crates/gift-lsp`）。
  - `giftc mcp --stdio` — 启动按行分隔的 JSON-RPC MCP 服务器。
  - `giftc mcp <file.gift> [symbol]` — 无需常驻守护进程，直接返回一次性文档检查或符号悬停 JSON。
- **AI 智能体上下文预算控制**：保持固定语法前缀最小化（[`llms.txt`](../../../../../llms.txt)），在读取完整实现体前先通过 `giftc mcp <file.gift> [symbol]` 按需获取符号契约，并对固定前缀、检索切片与修复循环的 token 预算分别核算。
