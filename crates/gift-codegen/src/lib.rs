#![forbid(unsafe_code)]
//! Gift Direct-IR 6-lane code generator (0-`rustc` main path), `GFABI1`, and `.text.gift_ct` closure.

pub mod aarch64;
pub mod abi_gfabi1;
pub mod ct_closure;
pub mod elf64;
pub mod macho64;
pub mod lanes;
pub mod native_isa;
pub mod pe64;
pub mod persisted_cps_emit;
pub mod polyglot_bindgen;
pub mod riscv64;
pub mod regalloc;
pub mod rust0_masterpiece;
pub mod rust_bindgen;
pub mod simd_native;
pub mod spirv_emit;
pub mod ssa_graph_color;
pub mod wasm_emit;
pub mod wasm_spirv;
pub mod x86_64;

pub use lanes::{BackendLane, CodegenConfig, TrapCode};
