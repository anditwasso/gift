#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
//! Multi-target code generator for Gift GPQ-SSA (`UpqModule`) lowering.
//!
//! Implements direct native machine-code emission (`x86_64`, `aarch64`, `riscv64`),
//! WebAssembly and SPIR-V bytecode emission, optional Cranelift object generation,
//! `GFABI1` calling conventions, `.text.gift_ct` constant-time closure auditing,
//! and ejectable Rust 2024 workspace synthesis per `spec/05_DIRECT_IR_BACKENDS_AND_ABI.md`.

/// AArch64 (ARM64) machine-code emitter, `UpqModule` lowering, and ELF64 builder.
pub mod aarch64;
/// `GFABI1` canonical binary interface layout and calling-convention rules.
pub mod abi_gfabi1;
/// Architecture-specific target feature and instruction synthesis helpers.
pub mod arch_synth;
/// Shared backend lowering utilities, symbol tables, and diagnostic helpers.
pub mod backend_common;
/// Optional Cranelift ISLE/`regalloc2` ELF64 object-file compiler backend.
pub mod cranelift_backend;
/// Constant-time `.text.gift_ct` section closure verification and lowering.
pub mod ct_closure;
/// Standalone Linux ELF64 executable and object container emitter.
pub mod elf64;
/// Instruction selection and list-scheduling passes over GPQ-SSA IR.
pub mod isel_sched;
/// Compilation lane routing across direct native, Cranelift, Wasm, and Rust-0 targets.
pub mod lanes;
/// Standalone macOS Mach-O 64-bit executable container emitter.
pub mod macho64;
/// Target-neutral native ISA abstractions and machine register descriptors.
pub mod native_isa;
/// Standalone Windows PE32+ (PE64) executable container emitter.
pub mod pe64;
/// Serializable `PersistedCps` state-machine lowering and frame-layout emission.
pub mod persisted_cps_emit;
/// Profile-guided basic-block ordering and Pettis-Hansen code layout passes.
pub mod pgo_bolt_layout;
/// Multi-language host SDK binding generator (C, TypeScript, Python, Swift).
pub mod polyglot_bindgen;
/// Linear-scan register allocation compatibility shim and location descriptors.
pub mod regalloc;
/// RISC-V 64-bit (`RV64IM`) machine-code encoder, lowering, and ELF64 validator.
pub mod riscv64;
/// Decomposed Rust 2024 single-crate and three-zone workspace emitter and auditor.
pub mod rust0;
/// Compatibility facade re-exporting [`rust0`] symbols.
pub mod rust0_masterpiece;
/// Rust host binding generator for `GFABI1` module interfaces.
pub mod rust_bindgen;
/// Native AVX2 and NEON SIMD instruction lowering for packed vector IR nodes.
pub mod simd_native;
/// Effect-pruned Zone C runtime dependency manifest synthesizer for ejected hosts.
pub mod sota_wheels_synth;
/// SPIR-V compute-shader binary module emitter.
pub mod spirv_emit;
/// Chordal SSA LexBFS-PEO and George-Appel iterated register coalescing allocator.
pub mod ssa_graph_color;
/// Deterministic WebAssembly (`wasm32`) binary module emitter and validator.
pub mod wasm_emit;
/// x86-64 (`SysV` and `Win64`) machine-code assembler and `UpqModule` lowering engine.
pub mod x86_64;
