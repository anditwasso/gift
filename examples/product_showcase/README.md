# Gift Product Showcase Examples

Self-contained, verifiable Gift programs modeling production backend business logic with pure intent types (`Int`, algebraic enums, untagged records) and inline `always`/`keep`/`never` contracts.

## Catalog

| # | File | Business Domain | Verified Business Invariants | Expected Exit Code |
|---|---|---|---|---:|
| 01 | `01_i18n_error_catalog.gift` | Multi-language payment error catalog (`zh-CN`, `en-US`, `ja-JP`) | Valid HTTP 4xx/5xx status range (`400..=599`), non-zero localized prompt template IDs, binary retryable flags (`0..=1`), distinct per-locale template namespaces | `136` |
| 02 | `02_order_inventory_saga.gift` | E-commerce order & anti-oversell inventory state machine | Strict stock conservation (`available + reserved + sold == total`), zero oversell (`available >= 0`), non-negative inventory buckets across reserve/confirm/cancel/refund | `150` |
| 03 | `03_rbac_tenant_policy.gift` | Multi-tenant RBAC & dual-approval transfer policy | Strict tenant isolation (zero cross-tenant authorization leaks), monotonic role hierarchy (`Viewer < Editor < Approver < Admin`), dual approval (`>= 2`) above threshold | `180` |
| 04 | `04_api_rate_limiter_quota.gift` | Token-bucket API rate limiter & tiered quota policy (`Free`/`Pro`/`Enterprise`) | Strict token bounds (`0 <= tokens <= capacity`), positive ceiling `Retry-After` delays, HTTP 429/400 and localized prompt template ID mapping | `165` |
| 05 | `05_webhook_idempotency_ledger.gift` | Idempotent payment webhook processor & replay-attack defense | Balance conservation (`merchant_bal + clearing_bal == total_pool`), non-negative clearing balance, zero double-credit on duplicate replays (`200` ACK, `409` conflict, `422` invalid/unfunded) | `195` |

## Running and Verifying

Run type-checking, formal contract verification, and deterministic execution on any example with `giftc`:

```bash
# Type-check
giftc check examples/product_showcase/04_api_rate_limiter_quota.gift
giftc check examples/product_showcase/05_webhook_idempotency_ledger.gift

# Verify contracts
giftc verify examples/product_showcase/04_api_rate_limiter_quota.gift
giftc verify examples/product_showcase/05_webhook_idempotency_ledger.gift

# Execute and inspect exit code
giftc run examples/product_showcase/04_api_rate_limiter_quota.gift   # exits 165
giftc run examples/product_showcase/05_webhook_idempotency_ledger.gift # exits 195
```

Replace the file path with `01_i18n_error_catalog.gift` (`136`), `02_order_inventory_saga.gift` (`150`), or `03_rbac_tenant_policy.gift` (`180`) to run the remaining showcase programs.
