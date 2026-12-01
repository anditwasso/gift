# Gift Cross-Language Contracts & `GFABI1` Bindings (`v0.2.0`)

This directory stores cross-language IDL specifications and generated client/FFI binding sources for **Gift `v0.2.0`** (27-crate **Star-11** workspace), kept physically isolated from the normative machine specs in [`spec/machine/`](../spec/machine/) and documentation in [`docs/`](../docs/).

## GFABI1 ABI Contract

The `GFABI1` design defines layout and boundary contracts. See the [current stability policy](../STABILITY.md) for the status of applicable interfaces.

- **Declaration-order layout**: Struct fields are laid out strictly in source declaration order with zero field reordering and zero niche compression.
- **`ZERO-PAD-INVARIANT`**: Every inter-field and trailing padding byte range `[start, end)` is explicitly tracked and must be zero-initialized.
- **Canonical `Outcome4` (24 bytes)**: `tag: u8` + 7-byte zero pad + 16-byte payload union.
- **1-byte ZST sentinel**: Zero-sized structs occupy a 1-byte zeroed sentinel slot across ABI boundaries.
- **Dynamic-boundary descriptors**: `VWT_v1` (Value Witness Table) and `PWT_v1` (Protocol/Port Witness Table) describe layout, ownership, and port evidence across `.so`/`.dll`/Wasm boundaries.

## Generating Bindings & Target Artifacts (`bin/giftc`)

The following commands use the [bundled ledger example](../examples/v1_showcase/01_payment_ledger.gift). See the [toolchain reference](../docs/reference/TOOLCHAIN.md) for available targets and language options.

```bash
# Generate GFABI1-compliant Rust FFI bindings
giftc bindgen --lang rust examples/v1_showcase/01_payment_ledger.gift

# Compile 0-rustc target artifacts (Wasm-Det, Linux ELF64, Windows PE32+ .exe)
giftc build examples/v1_showcase/01_payment_ledger.gift --target wasm -o target/module.wasm
giftc build examples/v1_showcase/01_payment_ledger.gift --target elf64 -o target/module.elf
giftc build examples/v1_showcase/01_payment_ledger.gift --target pe64 -o target/module.exe

# Emit a demonstration certificate and verify it against the input source
giftc verify examples/v1_showcase/01_payment_ledger.gift --emit-gfc3 target/module.gfc3
gift-verifier --verify-gfc3 target/module.gfc3 --artifact examples/v1_showcase/01_payment_ledger.gift
```

The [trust boundary](../TRUST_BOUNDARY.md) explains what this certificate proves. For editor and AI-agent contract inspection over stdio:

```bash
giftc lsp --stdio
giftc mcp --stdio
```

## Contract Artifacts in `contracts/`

| File | Target / Standard | Description |
| :--- | :--- | :--- |
| `openapi_3_1.json` | OpenAPI 3.1 | HTTP / JSON service interface specification. |
| `service.proto` | Protobuf v3 / gRPC | RPC service and message wire definitions. |
| `component.wit` | Wasm Component Model (WIT) | Deterministic WebAssembly (`Wasm-Det`) component interface. |
| `client.d.ts` | TypeScript | Strongly typed client declarations and interface stubs. |
| `client.py` | Python 3 | Frozen dataclass and `Protocol` client bindings. |
| `embedded_no_std.rs` | Rust `#![no_std]` | `#![forbid(unsafe_code)]` static interface bindings aligned with `GFABI1` for embedded targets. |
