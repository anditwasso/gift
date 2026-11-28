// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M1)

//! Generic record (Pass 2.5), generic function (Pass 6), and generic enum
//! (Pass 0.5) monomorphization and call-site type inference for
//! [`crate::surface_desugarer`].

mod enums;
mod functions;
mod helpers;
mod records;

pub(super) use enums::desugar_generic_enums;
pub(super) use functions::desugar_generic_functions;
pub(super) use helpers::parse_explicit_type_args;
pub(super) use records::{
    collect_generic_record_names, desugar_generic_records, rewrite_concrete_generic_record_refs,
};
