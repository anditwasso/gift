//! Gift Core v1.0 Layer 0 IR (`gift-ir`).
//!
//! Provides the frozen 16-byte `UpqNode` GPQ-SSA spine layout, compact 8-byte
//! `GFTSPAN1` debug spans, canonical diagnostic taxonomy, and frozen wire
//! protocol primitives (`Outcome4`, `PrefixVarint-4`, `GFC3-v1 Raw` header).
//!
//! Zero external dependencies; `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod diag;
pub mod span;
pub mod upq;
pub mod wire;
