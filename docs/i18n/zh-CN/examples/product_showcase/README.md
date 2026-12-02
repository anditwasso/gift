> **语言**: [English](../../../../../examples/product_showcase/README.md) | **简体中文**

# Gift 产品级示范示例集

使用纯意图类型（`Int`、代数枚举、无标签记录）与内联 `always`/`keep`/`never` 契约编写的自包含、可验证 Gift 程序，覆盖 10 个生产后端业务领域（共计 136 项已验证义务）。

## 目录

| # | 文件 | 业务领域 | 已验证义务数 | 已验证业务不变量 | 预期退出码 |
|---|---|---|---:|---|---:|
| 01 | `01_i18n_error_catalog.gift` | 多语言支付错误目录（`zh-CN`、`en-US`、`ja-JP`） | 10 | 合法 HTTP 4xx/5xx 状态码范围（`400..=599`）、非零本地化提示模板 ID、二值可重试标志（`0..=1`）、各语言区域互异的模板命名空间 | `136` |
| 02 | `02_order_inventory_saga.gift` | 电商订单与防超卖库存状态机 | 17 | 严格库存守恒（`available + reserved + sold == total`）、零超卖（`available >= 0`）、预占/确认/取消/退款全程非负库存桶 | `150` |
| 03 | `03_rbac_tenant_policy.gift` | 多租户 RBAC 与双人审批转账策略 | 12 | 严格租户隔离（零跨租户越权泄漏）、单调角色层级（`Viewer < Editor < Approver < Admin`）、超阈值双人审批（`>= 2`） | `180` |
| 04 | `04_api_rate_limiter_quota.gift` | 令牌桶 API 限流器与分级配额策略（`Free`/`Pro`/`Enterprise`） | 19 | 严格令牌界限（`0 <= tokens <= capacity`）、正向上取整 `Retry-After` 延迟、HTTP 429/400 与本地化提示模板 ID 映射 | `165` |
| 05 | `05_webhook_idempotency_ledger.gift` | 幂等支付 Webhook 处理器与重放攻击防御 | 9 | 余额守恒（`merchant_bal + clearing_bal == total_pool`）、非负清算余额、重复重放零重复入账（`200` 确认、`409` 冲突、`422` 无效/余额不足） | `195` |
| 06 | `06_ledger_reconciliation_3way.gift` | 三方金融账本对账（内部账 vs 支付服务商 vs 银行） | 15 | 对账条目数守恒、非负差额与结算总额、匹配条目精确手续费守恒（`internal_cents == bank_cents + fee_cents`） | `210` |
| 07 | `07_clinical_dosage_safety.gift` | 临床剂量安全守卫与禁忌症否决执行器 | 13 | 硬性单次剂量与 24 小时累计上限、肾功能 eGFR 减量调整、无条件过敏否决（`approved_mg == 0`） | `220` |
| 08 | `08_circuit_breaker_retry_saga.gift` | 分布式熔断器与有界指数退避重试 Saga | 17 | 熔断冷却窗口内失效即关闭短路、半开探测恢复阈值、严格有界的指数退避延迟 | `205` |
| 09 | `09_config_schema_validator.gift` | 强类型服务配置 Schema 校验器与失效即关闭启动守卫 | 11 | 非特权端口范围校验、有界读写超时、单调连接池上下界（`min <= max`）、受队列上限约束的批处理大小 | `215` |
| 10 | `10_multi_currency_fx_settlement.gift` | 多币种外汇司库与 Nostro/Vostro 定点结算引擎 | 13 | 精确基点整数算术（`10000 bps = 1.0000`）、本金入账、点差费用与次单位舍入尾差之间的严格守恒 | `225` |

## 运行与验证

使用 `giftc` 对任意示例执行类型检查、形式化契约验证（含 Wall 2 GFC3 证书生成）与确定性运行：

```bash
# Type-check
giftc check examples/product_showcase/01_i18n_error_catalog.gift

# Verify contracts and emit GFC3 certificate
giftc verify --emit-gfc3 /tmp/01.gfc3 examples/product_showcase/01_i18n_error_catalog.gift

# Execute and inspect deterministic exit code
giftc run examples/product_showcase/01_i18n_error_catalog.gift           # exits 136
giftc run examples/product_showcase/06_ledger_reconciliation_3way.gift   # exits 210
giftc run examples/product_showcase/10_multi_currency_fx_settlement.gift # exits 225
```

如需一次性对全部 10 个产品示范程序（`01..10`）完成 `check`、`run` 黄金退出码一致性、Wall 2 GFC3 校验 + 1 比特篡改拒绝以及 `rust0` 原生执行验证：

```bash
python3 scripts/verify_cross_target_live.py
```
