#![forbid(unsafe_code)]
//! Compatibility facade for the modular LSP 3.17 IDE feature suite ([`crate::ide`]).

pub use crate::ide::*;

#[cfg(test)]
#[path = "ide_features_tests.rs"]
mod tests;
