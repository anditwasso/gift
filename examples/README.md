# Gift 示例与一致性验证套件索引

本目录包含面向使用者的正向可运行 `.gift` 示例程序，以及当前由集成测试直接引用的负向诊断夹具与自举验证套件。为保持现有 Rust E2E 集成测试路径稳定，目录结构暂保持原位；后续在本地编译重构阶段计划将负向诊断夹具独立迁至 `tests/ui/fail/`。

## 1. 正向可运行示例（User-Facing Showcase）

| 路径 | 定位与内容说明 |
| :--- | :--- |
| `examples/v2_4_programs/`（除 `*_reject_*.gift` 外的 9 个正向文件） | 单文件入门与核心特性示例（账本转账、受检算术、端口边界审计、托管配额、订单状态机、风险定价与金库旗舰示例）。 |
| `examples/v1_0_workspace_demo/` | 多文件工作区示范工程（含 `gift.toml` 与 `src/{ledger,main,vault}.gift`）。 |
| `examples/v1_0_production_blueprints/` | 面向生产业务建模的 3 份领域蓝图（多币种清算所、限流 API 网关、受审 AI 提案托管）。 |
| `examples/v1_0_spine_suite/`（`01`–`03` 正向文件） | 单主干编译管线端到端正向示例（结算引擎、受验证托管设计与效应审计管道）。 |

## 2. 负向诊断夹具（预期编译/验证拒收）

以下文件用于验证编译器对非法语法、未声明效应、类型失配与非穷尽匹配的静态拒收能力，**不应**作为正向运行示例：

- `examples/v2_4_programs/` 中的 5 个 `*_reject_*.gift` 文件（`04_reject_at_attr.gift`、`05_reject_undeclared_effect.gift`、`06_reject_type_mismatch.gift`、`08_reject_non_exhaustive_match.gift`、`13_reject_duration_unit.gift`、`14_reject_unknown_type.gift` 共 6 份负向用例）。
- `examples/v1_0_spine_suite/04_adversarial_negatives.gift`。

## 3. 自举验证套件（Bootstrap Crucible）

- `examples/self_host_crucible/`：包含 6 份编译器与核心控制面自举验证模块（清单与目标映射见 [`docs/spec/ref/self_host_crucible_manifest.json`](../docs/spec/ref/self_host_crucible_manifest.json)），全部通过默认 `giftc check` 静态校验。
