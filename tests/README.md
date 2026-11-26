# Gift 测试与一致性夹具目录（`tests/`）

本目录集中维护 Gift 编译器的**负向诊断回归夹具**与**自举一致性验证套件**；面向用户的正向可运行示例存放于 [`examples/`](../examples/README.md)。

## 1. `tests/ui/fail/`（7 份负向诊断夹具）

预期全部在编译与静态检验阶段以非零状态码被拒绝：

- `reject_at_attr.gift`、`reject_undeclared_effect.gift`、`reject_type_mismatch.gift`、`reject_non_exhaustive_match.gift`、`reject_duration_unit.gift`、`reject_unknown_type.gift`、`adversarial_negatives.gift`。

## 2. `tests/conformance/crucible/`（6 份自举一致性模块）

采用唯一语义命名（无重复数字前缀），全部通过默认 `giftc check` 校验（机器可读清单见 [`docs/spec/ref/self_host_crucible_manifest.json`](../docs/spec/ref/self_host_crucible_manifest.json)）：

- `lexer_fsm.gift`、`wall2_gfc1_verifier.gift`、`ledger_transition.gift`、`workspace_governance.gift`、`escrow_clearing_noether.gift`、`risk_rule_engine.gift`。
