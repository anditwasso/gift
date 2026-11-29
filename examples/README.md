# Gift 示例目录（`examples/`）

本目录仅收录**正向示例程序**：所有预期触发编译错误、诊断回归或压力测试的负向用例与编译器一致性夹具均隔离存放于 [`tests/`](../tests/README.md)，本目录**严禁**混入任何故意失败的源码文件。

核验口径分四级，逐级更强：`check`（类型/范式诊断零错误）→ `run`（参考解释器执行）→ `build`（Rust-0 发射 + Wall 2 静态核验）→ `rustc -O -D warnings`（产物零警告编译）。当前实测：

- **四级全绿**：`basics/01`–`10`（含 Wave 20 闭环后的集合/下标/循环控制正例 `09`）与 `blueprints/audited_ai_proposal_escrow`、`verified_escrow_design`。
- **显式 Zone C 端口示例**：`basics/00`（`std.console.Console`）、`basics/03`（`AuditLog`）、`basics/11`（`std.path`/`std.json`/`std.console.Console`）与 `blueprints/settlement_engine`、`rate_limited_api_gateway`、`effectful_audit_pipeline`（由宿主端口实现提供运行态能力）。
- **跨领域系统基准**：`systems/*.gift`、`blueprints/zone_b_union_find_and_saga`（完整闭环边界与收敛记录见 [OPEN_GAPS.md](../OPEN_GAPS.md) §3.5）。

上述边界不是静默豁免：不可执行项必须以 `E-VM-UNSUPPORTED-*` / `E-CGN-P1-UNSUPPORTED-*` 失败关闭，并由 `differential_e2e::gate74_5_declared_exclusions_fail_closed` 钉住；完整披露见 [OPEN_GAPS.md](../OPEN_GAPS.md) §3.5。

## 目录结构

```text
examples/
├── basics/                         # 渐进式单文件语法与核心原语教程（00..11，含 Hello World、路径/JSON CLI 与纯意图旗舰示例）
├── systems/                        # 4 份非金融系统工程核心基准（共识/协议/飞控/存储）
├── workspaces/
│   └── vault_ledger/               # 多文件工作区示范工程（gift.toml + src/）
├── blueprints/                     # 7 份生产级与单主干参考蓝图
└── showcase/                       # 4 份 100% Gift 端到端旗舰应用（CLI / API / Wasm32 / no_std 嵌入式）
```

## 1. `examples/basics/`（13 份单文件渐进教程）

从 [`00_hello_console.gift`](basics/00_hello_console.gift)、[`01_ledger_transfer.gift`](basics/01_ledger_transfer.gift)（含纯意图旗舰版 [`01_ledger_transfer_pure_intent.gift`](basics/01_ledger_transfer_pure_intent.gift)）至 [`11_path_and_json_cli.gift`](basics/11_path_and_json_cli.gift)，按概念复杂度递增编排，覆盖纯意图推导、受检算术、端口边界审计、账本引擎、托管配额、订单状态机、风险定价、完整金库状态机、纯 Zone A 定长图最短路松弛核与名义量纲管道组合：

- [`00_hello_console.gift`](basics/00_hello_console.gift) — 显式 Zone C `std.console.Console` 能力绑定与 `Hello, Gift!` 标准输出/错误输出入门
- [`01_ledger_transfer.gift`](basics/01_ledger_transfer.gift) — 账本转账与受检不变量基础
- [`01_ledger_transfer_pure_intent.gift`](basics/01_ledger_transfer_pure_intent.gift) — 纯意图（Pure-Intent）账本转账旗舰示例（零显式类型标注、零 `Outcome`/`Ok` 包装样板、零生命周期与借用，仅保留业务不变量与早退校验）
- [`02_branch_and_checked_math.gift`](basics/02_branch_and_checked_math.gift) — 条件分支与受检算术
- [`03_port_boundary_audit.gift`](basics/03_port_boundary_audit.gift) — `port` 外部边界与 `within` 预算审计
- [`04_real_ledger_engine.gift`](basics/04_real_ledger_engine.gift) — 复式账本核心引擎
- [`05_escrow_quota_engine.gift`](basics/05_escrow_quota_engine.gift) — 托管配额控制引擎
- [`06_order_state_machine.gift`](basics/06_order_state_machine.gift) — 订单代数状态机
- [`07_risk_pricing_engine.gift`](basics/07_risk_pricing_engine.gift) — 风险定价引擎
- [`08_full_flagship_vault.gift`](basics/08_full_flagship_vault.gift) — 完整金库状态机与管线组合
- [`09_bounded_dijkstra_zone_a.gift`](basics/09_bounded_dijkstra_zone_a.gift) — 纯 Zone A 有界循环（`for ... by`、`break`/`continue`、`always`/`keep`/`within`）表达定长图最短路松弛核，自动证明有界性与非负单调距离不变量
- [`10_units_and_fused_pipeline.gift`](basics/10_units_and_fused_pipeline.gift) — 名义量纲（`unit USD`、`unit Bps`）、`always` 守恒不变式与拉取式融合管道（`|>`）组合
- [`11_path_and_json_cli.gift`](basics/11_path_and_json_cli.gift) — 显式 Zone C `std.path`、`std.json` 与 `std.console.Console` 组合的确定性路径解析与 JSON 命令行工具示例

## 2. `examples/systems/`（4 份非金融系统核心基准）

面向通用系统软件的跨领域 P-1 核心示例（基准对照见 [`EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md`](../docs/guides/EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK.md)）：

- [`raft_consensus_core.gift`](systems/raft_consensus_core.gift) — 分布式 Raft 共识核心状态机（任期单调 `keep`、`commit_index` 边界与防重复投票）
- [`http_frame_parser.gift`](systems/http_frame_parser.gift) — 零拷贝 HTTP/1.1 帧解析器（`Untrusted<T>` 污点隔离、有界切片与请求走私阻断）
- [`drone_pid_flight_controller.gift`](systems/drone_pid_flight_controller.gift) — 嵌入式无人机 PID 飞控与看门狗（名义量纲 `unit`、积分限幅与 `#![no_std]` 安全红线）
- [`lsm_page_allocator.gift`](systems/lsm_page_allocator.gift) — LSM-Tree 页分配器与 WAL 核（空闲/已分配页守恒、LSN 单调性与四态 `Outcome`）

## 3. `examples/workspaces/vault_ledger/`（多文件工作区示范）

演示标准多模块工程布局（[`gift.toml`](workspaces/vault_ledger/gift.toml) 及 `src/{ledger,vault,main}.gift`）。

## 4. `examples/blueprints/`（7 份生产与单主干蓝图）

- [`multi_currency_clearinghouse.gift`](blueprints/multi_currency_clearinghouse.gift)、[`rate_limited_api_gateway.gift`](blueprints/rate_limited_api_gateway.gift)、[`audited_ai_proposal_escrow.gift`](blueprints/audited_ai_proposal_escrow.gift)
- [`settlement_engine.gift`](blueprints/settlement_engine.gift)、[`verified_escrow_design.gift`](blueprints/verified_escrow_design.gift)、[`effectful_audit_pipeline.gift`](blueprints/effectful_audit_pipeline.gift)
- [`zone_b_union_find_and_saga.gift`](blueprints/zone_b_union_find_and_saga.gift) — Zone B 通用算法（并查集连通分量聚合）与跨 `port`（`TopologyStore`、`SagaCoordinator`）分布式 Saga 状态同步与补偿编排

## 5. `examples/showcase/`（4 份 100% Gift 端到端旗舰应用）

以下 4 个端到端展示工程完全以 P-1 Gift 源码编写，覆盖命令行工具、Web API 服务、浏览器 Wasm32 与 `#![no_std]` 嵌入式控制四大场景：

- `examples/showcase/01_logfmt_cli` — 确定性结构化日志分析 CLI 工具（结合 `std.console`、`std.fs`、`std.path`、`std.json`、`std.csv`、`std.regex` 与 Deno 风格 `--allow-*` 能力标志）
- `examples/showcase/02_ledger_api_service` — 三区六边形 HTTP + JSON + DB 账本 API 服务（结合 `std.money`、`std.problem`、`std.trace`、`std.cloudevents`、`std.http_link` 与 `GFTREC01` 可回放审计日志）
- `examples/showcase/03_wasm_form_validator` — 纯 `#![no_std]` Wasm32 浏览器表单校验组件（结合 `std.uri`、`std.semver`、`std.unicode_guard`，满足 `< 16 KiB` 体积预算）
- `examples/showcase/04_embedded_pid_controller` — 纯 Zone A `#![no_std]` 零堆分配嵌入式 PID 飞控与看门狗（量纲 `unit`、`&mut StepScratch` 双缓冲与 `<= 16 KiB` 静态栈界证明）
