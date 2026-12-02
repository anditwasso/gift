// SPDX-License-Identifier: MPL-2.0
//! Compatibility facade for the decomposed [`crate::rust0`] Rust-0 code generator
//! and `10,000 bps` static quality auditor.

pub use crate::rust0::*;

#[cfg(test)]
#[path = "rust0_masterpiece_tests.rs"]
mod tests;
