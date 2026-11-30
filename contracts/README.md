# Gift Cross-Language Contracts & `GFABI1` Bindings (`v0.2.0`)

This directory stores cross-language IDL specifications and generated client/FFI binding sources for **Gift `v0.2.0`** (27-crate **Star-11** workspace), kept physically isolated from the normative machine specs in [`spec/machine/`](../spec/machine/) and documentation in [`docs/`](../docs/).

## `GFABI1` Stable ABI Contract

All cross-language binary interfaces in `v0.2.0` are governed by **`GFABI1`** (`crates/gift-codegen/src/abi_gfabi1.rs`):

- **Declaration-order layout**: Struct fields are laid out strictly in source declaration order with zero field reordering and zero niche compression.
- **`ZERO-PAD-INVARIANT`**: Every inter-field and trailing padding byte range `[start, end)` is explicitly tracked and must be zero-initialized.
- **Canonical `Outcome4` (24 bytes)**: `tag: u8` + 7-byte zero pad + 16-byte payload union.
- **1-byte ZST sentinel**: Zero-sized structs occupy a 1-byte zeroed sentinel slot across ABI boundaries.
- **Dynamic-boundary descriptors**: `VWT_v1` (Value Witness Table) and `PWT_v1` (Protocol/Port Witness Table) describe layout, ownership, and port evidence across `.so`/`.dll`/Wasm boundaries.

## Generating Bindings & Target Artifacts (`bin/giftc`)

Use the `v0.2.0` Star-11 compiler binary (`bin/giftc`) to emit `GFABI1`-compliant Rust bindings and 0-`rustc` native or deterministic WebAssembly artifacts:

```bash
# Generate GFABI1-compliant Rust FFI bindings
giftc bindgen --lang rust <file.gift>

# Compile 0-rustc target artifacts (Wasm-Det, Linux ELF64, Windows PE32+ .exe)
giftc build <file.gift> --target wasm  -o target/module.wasm
giftc build <file.gift> --target elf64 -o target/module.elf
giftc build <file.gift> --target pe64  -o target/module.exe

# Check, emit GFC3-v1 proof certificate, and audit via independent Wall 2 verifier
giftc check <file.gift> --verify --emit-gfc3 target/module.gfc3
gift-verifier --verify-gfc3 target/module.gfc3 --artifact-sha256 <64-hex-sha256>
```

For editor and AI-agent contract inspection over stdio:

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
