# Gift 示例目录（`examples/`）

本目录仅收录面向用户与开发者的 **100% 可编译、可运行正向示例程序**。所有预期触发编译错误、诊断回归或压力测试的负向用例与编译器一致性夹具均隔离存放于 [`tests/`](../tests/README.md)，本目录**严禁**混入任何故意失败的源码文件。

## 目录结构

```text
examples/
├── basics/                         # 渐进式单文件语法与核心原语教程（01..08）
├── workspaces/
│   └── vault_ledger/               # 多文件工作区示范工程（gift.toml + src/）
└── blueprints/                     # 6 份生产级与单主干参考蓝图
```

## 1. `examples/basics/`（8 份单文件渐进教程）

从 `01_ledger_transfer.gift` 至 `08_full_flagship_vault.gift`，按概念复杂度递增编排，覆盖受检算术、端口边界审计、账本引擎、托管配额、订单状态机、风险定价与完整金库状态机。

## 2. `examples/workspaces/vault_ledger/`（多文件工作区示范）

演示标准多模块工程布局（`gift.toml` 及 `src/{ledger,vault,main}.gift`）。

## 3. `examples/blueprints/`（6 份生产与单主干蓝图）

- `multi_currency_clearinghouse.gift`、`rate_limited_api_gateway.gift`、`audited_ai_proposal_escrow.gift`
- `settlement_engine.gift`、`verified_escrow_design.gift`、`effectful_audit_pipeline.gift`
