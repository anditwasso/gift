# Gift 作者兼容内核（`FROZEN_COMPAT_ONLY`）

> **角色定位（`ADR-066`）**：冻结兼容内核，保留面向 `design-converged` JSON Schema（`schema/author/first-layer/codec-parameters.json`）的读取器、`M0` 5 原语 `core_closure_lock` 及历史回归门禁（`gate11`–`gate40`）。现役 Gift 语言统一编译主干由 `crates/gift-v1-frontend` 与 `crates/gift-cli`（`giftc`）承担。

## 构建与本地验证

```bash
cargo test --offline -p gift-author-kernel
```

- 编译期通过 `build.rs` 嵌入 `schema/author/first-layer/codec-parameters.json` 与 `schema/source/binding-lock-1.schema.json`，不进行运行时网络或环境 URL 解析；
- `tests/reader.rs` 使用 `examples/第一层作者/names-and-roots/` 测试向量，与 `legacy/sec-ts-control-plane/tools/documentation/codec_parameters.py` 核对图构造成果的一致性；
- 有界 JSON Schema 校验器（`jsonschema 0.60.2`）仅接纳安全整数边界 `[-(2^53-1), 2^53-1]`，缺绑定或超预算时诚实返回 `NeedsSurfaceBinding`、`ResourceLimit` 或 `GrammarCapabilityUnsupported`。
