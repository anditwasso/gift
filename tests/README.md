# Gift 测试与一致性夹具目录（`tests/`）

本目录集中维护 Gift 编译器的**负向诊断回归夹具**与**自举一致性验证套件**；面向用户的正向可运行示例存放于 [`examples/`](../examples/README.md)。

## 1. `tests/ui/fail/`（18 份负向诊断夹具）

预期全部在编译与静态检验阶段以非零状态码被拒绝（完整错误码索引见 [`tests/ui/README.md`](./ui/README.md)）：

- 17 份 `reject_*.gift` 单故障负向回归夹具：`reject_at_attr.gift`、`reject_bidi_trojan.gift`、`reject_block_comment.gift`、`reject_conservation_breach.gift`、`reject_duration_unit.gift`、`reject_metric_cardinality.gift`、`reject_non_exhaustive_match.gift`、`reject_non_idempotent_retry.gift`、`reject_optional_chain.gift`、`reject_retired_keywords.gift`、`reject_semicolon.gift`、`reject_type_mismatch.gift`、`reject_unbounded_loop.gift`、`reject_undeclared_effect.gift`、`reject_unknown_type.gift`、`reject_zone_a_effect.gift`、`reject_zone_a_recursive_adt.gift`。
- 1 份复合对抗负向夹具：`adversarial_negatives.gift`。

本地回归命令：

```bash
cargo test -p gift-cli --test integration differential_e2e
cargo test -p gift-cli --test integration single_spine_oracle_e2e
```

## 2. `tests/conformance/crucible/`（6 份自举一致性模块）

采用唯一语义命名（无重复数字前缀），全部通过默认 `giftc check` 校验（机器可读清单见 [`docs/spec/ref/self_host_crucible_manifest.json`](../docs/spec/ref/self_host_crucible_manifest.json)）：

- `lexer_fsm.gift`、`wall2_gfc1_verifier.gift`、`ledger_transition.gift`、`workspace_governance.gift`、`escrow_clearing_noether.gift`、`risk_rule_engine.gift`。
