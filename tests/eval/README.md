# Gift-Eval-50 评测套件与 E-09 确定性仿真说明

本目录承载 Gift 语言与运行时的综合评测清单 [`gift_eval_50_manifest.json`](./gift_eval_50_manifest.json)（规范编号 `SPEC-M5` / `E-09`），用于对编译器前端、Wall-2 形式验证内核、Belnap 凭证账本运行时以及确定性仿真（Deterministic Simulation Testing, DST）框架进行可复现、可证伪的跨领域回归评估。

## 1. 评测集构成（共 50 题）

清单以机器可读 JSON 作为单一事实源，按隔离域与系统职责划分为五个正交子集：

| 领域标识（`domain`） | 题号范围 | 题量 | 覆盖目标与核心约束 |
| :--- | :--- | ---: | :--- |
| `zone_a_ledger_risk_algo` | `GE50-01` – `GE50-20` | 20 | Zone A 账本清算、资金守恒、风控状态机与有界确定性算法（零浮点、溢出检查、终止度量） |
| `zone_b_distributed_saga_graph` | `GE50-21` – `GE50-35` | 15 | Zone B 分布式协议、Belnap Saga 补偿、Escrow/CRDT 收敛与确定性图算法 |
| `zone_c_ffi_firewall` | `GE50-36` – `GE50-40` | 5 | Zone C FFI 异常隔离防火墙、`Untrusted` 边界解析、`within` 超时控制与规范线缆编解码 |
| `security_ifc` | `GE50-41` – `GE50-45` | 5 | 信息流控制（IFC）显式/隐式信道阻断、审计降密门控、污点隔离与多租户格约束 |
| `self_hosting_subkernel` | `GE50-46` – `GE50-50` | 5 | 自举子核组件（ADR-071 零 `@` 词法机、Pratt 解析器、GFC1 证明 DAG 校验、穷尽性检查、Core-M0 降级） |

## 2. E-09 1,000-Seed 确定性仿真框架

配套的 1,000-seed 确定性仿真框架实现于 [`crates/gift-runtime-ledger/src/distributed/dst_1000_harness.rs`](../../crates/gift-runtime-ledger/src/distributed/dst_1000_harness.rs)，并在 [`crates/gift-runtime-ledger/src/lib.rs`](../../crates/gift-runtime-ledger/src/lib.rs) 中以 `pub mod dst_1000_harness;` 导出。

### 2.1 确定性与零依赖约束

- 启用 `#![forbid(unsafe_code)]`，不引入任何外部新依赖，仅使用标准库与 `serde`。
- 禁止使用浮点数、`HashMap`/`HashSet` 及任何操作系统熵源或真实挂钟时间；全部随机决策由确定性 `SplitMix64` 伪随机发生器驱动，有序映射统一采用 `BTreeMap`/`BTreeSet`，保证同一 `(seed, steps_per_seed, FaultSchedule)` 在多次运行下输出比特级一致的 `DstSuiteReport` 与 `final_trace_digest`。

### 2.2 故障调度模型（`FaultSchedule`）

`FaultSchedule` 以整数基点（`0..=10_000` bps）参数化六类确定性故障注入事件：

- `NetworkPartition`：任意两节点间双向链路隔离与恢复；
- `MessageReorder`：在途协议消息按确定性步数延迟乱序投递；
- `MessageDrop`：在途消息静默丢弃并触发 `UnknownDisconnect` 隔离；
- `ClockSkew`：节点逻辑时钟正向/负向确定性偏移；
- `NodeCrash` 与 `NodeRestart`：节点骤停与重启恢复。

### 2.3 逐步不变量校验与最小反例定位

入口函数 `run_dst_1000_suite(seeds: u64, steps_per_seed: usize) -> DstSuiteReport` 在每个种子的每一步执行完毕后强制调用 `check_ledger_invariants`：

1. **Noether 总资金守恒**：校验凭证账本满足 `available_budget + locked_budget + committed_budget == initial_budget`、锁定金额与活跃 `ReservePending`/`UnknownDisconnect` 凭证之和严格一致，且集群各节点余额之和恒等于初始总额。
2. **非负余额不变量**：校验账本各桶与全部节点账户余额均不小于 `0`。
3. **Belnap 未知态安全**：校验处于 `UnknownDisconnect` 的凭证严格拒绝自动作废（`attempt_auto_void`）与提前补偿（`attempt_ctd_compensation`）。

一旦任意一步触发违背，框架立即短路终止，并在 `DstSuiteReport.minimal_counterexample` 中返回精确的可复现 `(seed, step)`、违背类型、账本快照与最近注入的故障窗口。

## 3. 本地验证命令

在具备 Rust 工具链的本地环境中，可执行以下命令验证 DST 框架与单元测试（含比特级可复现性与 1,000-seed 守恒测试）：

```bash
cargo test -p gift-runtime-ledger dst_1000_harness
```

可使用标准 Python 校验评测清单 JSON 的语法完整性与分领域配额：

```bash
python3 -c 'import json; d=json.load(open("tests/eval/gift_eval_50_manifest.json")); assert len(d["tasks"])==50'
```
