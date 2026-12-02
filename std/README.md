> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/std/README.md)

# Gift Standard Library (`std/`)

[MANIFEST.json](MANIFEST.json) is the single source of truth for all embedded `std.*` modules, their disk paths, Three-Zone tier (`ZoneA` / `ZoneB` / `ZoneC`), capability requirements, and descriptions. See [SYSTEM_SNAPSHOT.md](../docs/generated/SYSTEM_SNAPSHOT.md) for the live module count.

## Module Families

| Directory | Responsibility |
| --- | --- |
| [`core/`](core/) | Core identity/ordering primitives, option/result/outcome types, numerics, units, slices |
| [`data/`](data/) | Collections, canonical encodings, identifiers, and deterministic time utilities |
| [`sys/`](sys/) | Capability-gated host ports for filesystem, networking, processes, clocks, and synchronization |
| [`dist/`](dist/) | Distributed workflows, escrow/CRDT state, rate limiters, telemetry, and transaction helpers |

Language rules live in [Clean Spec v1.0](../spec/README.md); runnable programs live in [examples/](../examples/README.md); CLI commands live in [TOOLCHAIN.md](../docs/reference/TOOLCHAIN.md).

## Behavioral acceptance

When adding a library operation, bind its signature, effects and capability requirements to a single owning contract. Where an intrinsic has several implementations, assess each real consumer against that contract, including failure behavior and the specified per-operation fuel. Compare encoded values and ordered external effect traces separately. Track coverage by symbol and supported provider or backend. Source inventory and successful parsing cover different properties than cross-backend or provider execution. [Inherited acceptance](../OPEN_GAPS.md#historical-obligation-routing)
