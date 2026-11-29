// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Rust-0 codegen module entry exposing the deterministic 19-module `StdBinding`
//! shim generator (`std_shims`).

pub mod std_shims;

pub use std_shims::{
    EmittedStdShims, RUST0_STD_19_MODULES, ShimFnSpec, StdShimCallRef, StdShimError,
    emit_pruned_std_shims, is_rust0_std_19_module, lookup_std_shim_fn, module_shim_functions,
};
