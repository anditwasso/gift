// SPDX-License-Identifier: MPL-2.0
//! Gift Core v1.0 Layer 0 IR (`gift-ir`, `#![forbid(unsafe_code)]`).
//!
//! Provides the frozen 16-byte `UpqNode` GPQ-SSA spine layout (`upq`), compact 8-byte
//! `GFTSPAN1` debug spans (`span`), canonical diagnostic taxonomy and SARIF 2.1.0
//! serialization (`diag`: `E-LEX-*`, `E-SYN-*`, `E-TYP-*`, `E-MEM-*`, `E-EFF-*`,
//! `E-VER-*`, `E-CGN-*`, `E-RUN-*`), dominator tree (`dom`), deterministic hashing
//! (`hash`), module-level IR metadata and CFG builder (`module`), intra-procedural SSA
//! optimizer (`opt`), unified algebraic kernel primitives (`unified_kernel`), and
//! frozen wire protocol primitives (`wire`: `Outcome4`, `PrefixVarint-4`, `GFC3-v1`).
//!
//! Uses audited external crates (`egg`, `blake3`) by default via the
//! `industrial-wheels` feature, with an optional zero-dependency fallback mode
//! (`--no-default-features`).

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
pub mod types;
pub mod unified_kernel;
pub mod upq;
pub mod wire;
