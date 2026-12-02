> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/contracts/README.md)

# Gift Cross-Language Contracts

Use the [Clean Spec wire and ABI chapter](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md) for normative layouts and the [stability policy](../STABILITY.md) for versioning. To integrate or migrate a real slice, generate declarations from its current Gift source and verify the consumer across the seam. [Migration workflow](../docs/guides/POLYGLOT_MIGRATION.md)

## Generate and check bindings

```sh
giftc bindgen --lang rust examples/v1_showcase/01_payment_ledger.gift
```

The [CLI reference](../docs/reference/CLI_REFERENCE.md#giftc-commands) lists accepted binding languages. Use an application-owned schema and compatibility tests for HTTP or RPC interfaces. Cross-process wire compatibility, failure handling and provider readback have separate acceptance evidence. [Open obligations](../OPEN_GAPS.md#4-historical-acceptance-obligations)

Treat a generated declaration, an encoded value and the profile of a running host as three integration surfaces. Check generated symbols for collisions, compile or import the declarations in the named host, then round-trip real boundary values with both supported schema versions if the contract evolves. Check tag identity, old and unknown fields, exact numeric representations and deny paths as specified by the application contract. A component host also validates the declared imports and binds the expected exports before the first call. For embedded state transitions, assert that rejected inputs or a full outbox preserve committed state and externally visible output. [Schema and ABI contract](../spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md)

## Predecessor examples

The predecessor OpenAPI, Protobuf, WIT, TypeScript, Python and embedded Rust examples are reproducible from their original Git paths. They belong to the predecessor interface and its example sources. [Historical provenance](../docs/archive/README.md#retired-executable-and-interface-examples)
