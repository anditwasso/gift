// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::unwrap_used, clippy::expect_used, clippy::panic)
)]
// @spec(SPEC-M6)

//! `gift-diagrams`: Engineering diagram projectors, AST graph extractors,
//! deterministic SVG layout engine, documentation generator, and self-contained
//! HTML5 Atlas composer for Gift.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Zero floating-point types or operations
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`)

pub mod ast_graph_extract;
pub mod atlas_composer;
pub mod diagram_bridge;
#[path = "arch_c4.rs"]
pub mod diagrams_arch_c4;
#[path = "behavior_flow/mod.rs"]
pub mod diagrams_behavior_flow;
#[path = "data_security/mod.rs"]
pub mod diagrams_data_security;
#[path = "enterprise_extra.rs"]
pub mod diagrams_enterprise_extra;
#[path = "industrial_ops/mod.rs"]
pub mod diagrams_industrial_ops;
pub mod doc_generator;
pub mod graph_projector;
pub mod svg_layout_engine;
