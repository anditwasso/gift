//! Gift Core v1.0 Layer 0 IR (`gift-ir`).
//!
//! Provides the frozen 16-byte `UpqNode` GPQ-SSA spine layout, compact 8-byte
//! `GFTSPAN1` debug spans, canonical 98-code diagnostic taxonomy and SARIF 2.1.0
//! serialization, dominator tree, deterministic hashing, module-level IR
//! metadata and CFG builder, intra-procedural SSA optimizer, unified minimal
//! algebraic kernel primitives (`unified_kernel`), and frozen wire protocol
//! primitives (`Outcome4`, `PrefixVarint-4`, `GFC3-v1 Raw` header).
//!
//! Uses Tier-2 industrial wheels (`egg`, `blake3`) by default via the
//! `industrial-wheels` feature, with an optional zero-dependency fallback mode
//! (`--no-default-features`). Strictly `#![forbid(unsafe_code)]`.

#![forbid(unsafe_code)]

pub mod alias_escape_sroa;
pub mod cytron_ssa;
pub mod diag;
pub mod dom;
pub mod egraph;
pub mod hash;
pub mod ipo_inliner;
pub mod jump_table_match;
pub mod liveness_layout;
pub mod loop_opt;
pub mod module;
pub mod opt;
pub mod pass_manager;
pub mod polyhedral_vec;
pub mod repr_synth;
pub mod sccp_gvn_licm;
pub mod sea_of_nodes_gcm;
pub mod span;
pub mod structurizer;
pub mod test_support;
pub mod unified_kernel;
pub mod upq;
pub mod wire;
