> **Language**: **English** | [简体中文](../../docs/i18n/zh-CN/examples/product_showcase/README.md)

# Gift Product Showcase Examples

Self-contained, verifiable Gift programs modeling 10 production backend business domains with pure intent types (`Int`, algebraic enums, untagged records) and inline `always`/`keep`/`never` contracts (136 total verified obligations).

## Catalog

| # | File | Business Domain | Verified Obligations | Verified Business Invariants | Expected Exit Code |
|---|---|---|---:|---|---:|
| 01 | `01_i18n_error_catalog.gift` | Multi-language payment error catalog (`zh-CN`, `en-US`, `ja-JP`) | 10 | Valid HTTP 4xx/5xx status range (`400..=599`), non-zero localized prompt template IDs, binary retryable flags (`0..=1`), distinct per-locale template namespaces | `136` |
| 02 | `02_order_inventory_saga.gift` | E-commerce order & anti-oversell inventory state machine | 17 | Strict stock conservation (`available + reserved + sold == total`), zero oversell (`available >= 0`), non-negative inventory buckets across reserve/confirm/cancel/refund | `150` |
| 03 | `03_rbac_tenant_policy.gift` | Multi-tenant RBAC & dual-approval transfer policy | 12 | Strict tenant isolation (zero cross-tenant authorization leaks), monotonic role hierarchy (`Viewer < Editor < Approver < Admin`), dual approval (`>= 2`) above threshold | `180` |
| 04 | `04_api_rate_limiter_quota.gift` | Token-bucket API rate limiter & tiered quota policy (`Free`/`Pro`/`Enterprise`) | 19 | Strict token bounds (`0 <= tokens <= capacity`), positive ceiling `Retry-After` delays, HTTP 429/400 and localized prompt template ID mapping | `165` |
| 05 | `05_webhook_idempotency_ledger.gift` | Idempotent payment webhook processor & replay-attack defense | 9 | Balance conservation (`merchant_bal + clearing_bal == total_pool`), non-negative clearing balance, zero double-credit on duplicate replays (`200` ACK, `409` conflict, `422` invalid/unfunded) | `195` |
| 06 | `06_ledger_reconciliation_3way.gift` | Three-way financial ledger reconciliation (Internal vs PSP vs Bank) | 15 | Reconciled item-count conservation, non-negative variance and settlement totals, exact fee conservation (`internal_cents == bank_cents + fee_cents`) on matched entries | `210` |
| 07 | `07_clinical_dosage_safety.gift` | Clinical dosage safety guard & contraindication veto enforcer | 13 | Hard single-dose and 24-hour cumulative ceilings, renal eGFR dose reduction, unconditional allergy veto (`approved_mg == 0`) | `220` |
| 08 | `08_circuit_breaker_retry_saga.gift` | Distributed circuit breaker & bounded exponential backoff retry saga | 17 | Fail-closed short-circuiting during open cooldown windows, half-open probe recovery thresholds, strictly bounded exponential backoff delays | `205` |
| 09 | `09_config_schema_validator.gift` | Typed service configuration schema validator & fail-closed boot guard | 11 | Non-privileged port range validation, bounded read/write timeouts, monotonic connection pool bounds (`min <= max`), queue-capped batch sizes | `215` |
| 10 | `10_multi_currency_fx_settlement.gift` | Multi-currency FX treasury & Nostro/Vostro fixed-point settlement engine | 13 | Exact basis-point integer arithmetic (`10000 bps = 1.0000`), strict conservation across principal credit, spread fee, and sub-unit rounding dust | `225` |

## Running and Verifying

Run type-checking, formal contract verification (with Wall 2 GFC3 certificate emission), and deterministic execution on any example with `giftc`:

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

To verify all 10 product showcase programs (`01..10`) across `check`, `run` golden exit parity, Wall 2 GFC3 verification + 1-bit tamper rejection, and `rust0` native execution in one pass:

```bash
python3 scripts/verify_cross_target_live.py
```
