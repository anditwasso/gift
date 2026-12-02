> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/guides/CODEGEN_AND_TARGETS.md)

# Code Generation, Ejection & Cross-Language Bindings Guide

This guide explains how to choose Cargo features, emit native/Wasm/SPIR-V/Rust-0/Cranelift artifacts, eject standalone 3-Zone Rust 2024 workspaces, generate polyglot bindings, and cross-check optimizer behavior with `UpqVm`. Normative lowering rules live in [Clean Spec §05](../../spec/05_DIRECT_IR_BACKENDS_AND_ABI.md); exact target IDs and aliases live in [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md#build-targets).

## 1. Choosing a Build & Codegen Lane

| Need | Command / Build Profile | Backend Implementation |
| --- | --- | --- |
| **Zero-`rustc` native executable or bytecode** | `giftc build <file.gift> --target <elf64\|pe64\|aarch64-elf64\|aarch64-macho64\|riscv64-elf64\|wasm\|spirv> -o <out>` | Direct emitters in [`crates/gift-codegen`](../../crates/gift-codegen/) (x86-64/AArch64/RV64 ELF, PE32+, Mach-O, Wasm32, SPIR-V 1.6). |
| **Cranelift ELF object (`host` or cross-arch)** | `giftc build <file.gift> --target cranelift` (build with `--features cranelift-cross` for AArch64 + RV64) | Cranelift backend enabled by default `cranelift-backend` feature in [`crates/gift-codegen/Cargo.toml`](../../crates/gift-codegen/Cargo.toml). |
| **Generated single-file Rust 2024 (`Rust-0`)** | `giftc build <file.gift> --target rust0 -o out.rs` | Rust 2024 source emitted under `#![forbid(unsafe_code)]`. The [Rust-0 evidence boundary](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md#rust0-evidence-boundary) explains how Wall 1 range records affect emission. |
| **Stand-alone 3-Zone Rust 2024 workspace** | `giftc eject <file.gift> -o ejected_ws` | Emits `core_domain/`, `app_workflow/`, and `host_runtime/` and audits the generated domain source. Pass the optional Zone C ecosystem-crate flag (see [CLI_REFERENCE.md](../reference/CLI_REFERENCE.md#giftc-commands)) to select curated Zone C dependencies for `host_runtime/Cargo.toml`. |
| **Cross-language host/client bindings** | `giftc bindgen --lang <rust\|ts\|python\|wit> <file.gift> [-o <out>]` | Generates `GFABI1`-aligned Rust 2024 interop, `.d.ts`, Python typing, or Wasm Component Model WIT ([contracts/](../../contracts/README.md)). |

> **Current validation scope (`GAP-V3-03`)**: Direct emitters and Cranelift object lanes produce target bytes directly from `UpqModule`, while native runtime execution parity on every hardware architecture remains tracked in [OPEN_GAPS.md](../../OPEN_GAPS.md).

## 2. Inspecting Optimization Passes & Differential Oracle Parity

Before shipping a build, compare unoptimized vs 12-pass optimized `UpqVm` execution and inspect synthesized representations:

```sh
# 1. Inspect compiler IR, optimization, layout, range, and frame counters
giftc inspect examples/v1_showcase/02_fib_compute.gift

# 2. Verify pre/post-optimization UpqVm output & stdout equivalence (100,000-step budget)
giftc build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.elf64 --verify-diff

# 3. Disable all mid-end IR optimizations for baseline emission
giftc build examples/v1_showcase/02_fib_compute.gift --target elf64 -o target/fib.noopt.elf64 --no-opt
```

Note: passing `--no-opt` disables optimization passes and therefore skips `--verify-diff`.

For a target claim, separately compile or load the exact emitted artifact with the target's real consumer. Compare accepted results, typed rejections and ordered visible effects on the same inputs. Test boundaries that matter to the slice, such as numeric overflow, bounded indexing or conservation. Include layout, resource usage and independent verification only when measured or checked for the named artifact. [Native and artifact acceptance](../../OPEN_GAPS.md#1-active-engineering-gaps-v03---v10)

## 3. UNIX Permissions & Output Directory Rule

When `--target` is `elf64`, `aarch64-elf64`, `aarch64-macho64`, or `riscv64-elf64` on Unix hosts, `giftc build` automatically applies `0o755` permissions to `-o <path>`. Ensure the parent directory of `-o <path>` already exists before running `giftc build`.

See [MULTI_TARGET_CODEGEN_STANDARD.md](../architecture/MULTI_TARGET_CODEGEN_STANDARD.md) and [RUST0_MASTERPIECE_CODEGEN_STANDARD.md](../architecture/RUST0_MASTERPIECE_CODEGEN_STANDARD.md) for the deep architectural guarantees of each pass.
