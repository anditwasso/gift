// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Gift v1.0 Built-in Collections & Error-Sum Lifting (`| ..SubErr`) Rust-0 Lowering.
//!
//! Lowers Gift v1.0 deterministic built-in collection types (`Option<T>`,
//! `Result<T, E>`, `Vec<T>`, `BTreeMap<K, V>`, `BoundedVec<T, N>`) and
//! zero-ceremony error-sum lifting (`| ..SubErr`) into clean, `#![forbid(unsafe_code)]`
//! Rust 2024 source code.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` internal state (zero `HashMap`/`HashSet`)
//!
//!   Rejects non-deterministic hash collections (`HashMap`, `HashSet`) with
//!   `E-COL-NONDETERMINISTIC`
//!
//!   Emits capacity-guarded `BoundedVec<T, const CAP: usize>` runtime shim with
//!   `try_push(&mut self, v: T) -> Result<(), &'static str>` enforcing `len < CAP`
//!
//!   Emits `pub enum` + `impl From<SubErr> for SuperErr` (plus `Display` and
//!   `std::error::Error`) for zero-ceremony `| ..SubErr` error lifting

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Error code emitted when a non-deterministic hash-based collection
/// (`HashMap` or `HashSet`) is encountered during Rust-0 lowering.
pub const ERR_COL_NONDETERMINISTIC: &str = "E-COL-NONDETERMINISTIC";

/// Error code emitted when an invalid or empty type identifier is encountered.
pub const ERR_COL_INVALID_TYPE: &str = "E-COL-INVALID-TYPE";

/// Gift v1.0 collection and type representation for Rust-0 lowering.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum CollectionType {
    /// Optional value: lowers to `Option<T>`.
    Option(Box<CollectionType>),
    /// Fallible result: lowers to `Result<T, E>`.
    Result(Box<CollectionType>, Box<CollectionType>),
    /// Dynamic contiguous list: lowers to `Vec<T>`.
    Vec(Box<CollectionType>),
    /// Deterministic ordered map: lowers to `std::collections::BTreeMap<K, V>`.
    BTreeMap(Box<CollectionType>, Box<CollectionType>),
    /// Fixed-capacity bounded vector: lowers to `BoundedVec<T, N>`.
    BoundedVec {
        elem: Box<CollectionType>,
        cap: usize,
    },
    /// Named nominal or primitive type (e.g., `"u64"`, `"String"`, `"OrderId"`).
    Named(String),
}

impl fmt::Display for CollectionType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Option(inner) => write!(f, "Option<{inner}>"),
            Self::Result(ok, err) => write!(f, "Result<{ok}, {err}>"),
            Self::Vec(inner) => write!(f, "Vec<{inner}>"),
            Self::BTreeMap(k, v) => write!(f, "BTreeMap<{k}, {v}>"),
            Self::BoundedVec { elem, cap } => write!(f, "BoundedVec<{elem}, {cap}>"),
            Self::Named(name) => write!(f, "{name}"),
        }
    }
}

/// Returns the deterministic set of banned non-deterministic collection type names.
pub fn banned_nondeterministic_collections() -> BTreeSet<&'static str> {
    BTreeSet::from(["HashMap", "HashSet"])
}

/// Returns the deterministic mapping of banned collection names to their
/// Gift v1.0 deterministic replacements.
pub fn deterministic_collection_replacements() -> BTreeMap<&'static str, &'static str> {
    BTreeMap::from([
        ("HashMap", "std::collections::BTreeMap"),
        ("HashSet", "std::collections::BTreeSet"),
    ])
}

/// Extracts the terminal type identifier from a possibly path-qualified or
/// generic-suffixed type string (e.g. `"std::collections::HashMap<K, V>"` -> `"HashMap"`).
fn extract_terminal_type_ident(raw: &str) -> &str {
    let trimmed = raw.trim();
    let without_generics = trimmed.split('<').next().unwrap_or(trimmed).trim();
    without_generics
        .rsplit("::")
        .next()
        .unwrap_or(without_generics)
        .trim()
}

/// Checks whether `name` refers to a banned non-deterministic collection
/// (`HashMap` or `HashSet`), returning the matched banned identifier if so.
fn check_nondeterministic_name(name: &str) -> Option<&'static str> {
    let ident = extract_terminal_type_ident(name);
    banned_nondeterministic_collections()
        .into_iter()
        .find(|&banned| banned == ident)
}

/// Lowers a Gift v1.0 [`CollectionType`] into its canonical Rust 2024 type syntax.
///
/// Rejects `"HashMap"` and `"HashSet"` (whether bare, path-qualified, or nested
/// inside another collection) with [`ERR_COL_NONDETERMINISTIC`] (`E-COL-NONDETERMINISTIC`).
pub fn lower_collection_type_to_rust(ty: &CollectionType) -> Result<String, String> {
    match ty {
        CollectionType::Option(inner) => {
            let inner_rs = lower_collection_type_to_rust(inner)?;
            Ok(format!("Option<{inner_rs}>"))
        }
        CollectionType::Result(ok, err) => {
            let ok_rs = lower_collection_type_to_rust(ok)?;
            let err_rs = lower_collection_type_to_rust(err)?;
            Ok(format!("Result<{ok_rs}, {err_rs}>"))
        }
        CollectionType::Vec(elem) => {
            let elem_rs = lower_collection_type_to_rust(elem)?;
            Ok(format!("Vec<{elem_rs}>"))
        }
        CollectionType::BTreeMap(key, val) => {
            let key_rs = lower_collection_type_to_rust(key)?;
            let val_rs = lower_collection_type_to_rust(val)?;
            Ok(format!("std::collections::BTreeMap<{key_rs}, {val_rs}>"))
        }
        CollectionType::BoundedVec { elem, cap } => {
            let elem_rs = lower_collection_type_to_rust(elem)?;
            Ok(format!("BoundedVec<{elem_rs}, {cap}>"))
        }
        CollectionType::Named(name) => {
            let trimmed = name.trim();
            if trimmed.is_empty() {
                return Err(format!(
                    "{ERR_COL_INVALID_TYPE}: empty type name cannot be lowered to Rust"
                ));
            }
            if let Some(banned) = check_nondeterministic_name(trimmed) {
                let replacement = deterministic_collection_replacements()
                    .get(banned)
                    .copied()
                    .unwrap_or("std::collections::BTreeMap");
                return Err(format!(
                    "{ERR_COL_NONDETERMINISTIC}: `{trimmed}` is forbidden in Gift v1.0 deterministic Rust-0 lowering; use `{replacement}` instead"
                ));
            }
            Ok(trimmed.to_string())
        }
    }
}

/// Emits a clean, `#![forbid(unsafe_code)]` Rust 2024 runtime shim for
/// `pub struct BoundedVec<T, const CAP: usize>` enforcing `len < CAP` in
/// `try_push(&mut self, v: T) -> Result<(), &'static str>`.
pub fn emit_bounded_vec_runtime_shim() -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    out.push_str(
        "/// Capacity-guarded vector runtime shim emitted by Gift v1.0 Rust-0 lowering.\n",
    );
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]\n");
    out.push_str("pub struct BoundedVec<T, const CAP: usize> {\n");
    out.push_str("    inner: Vec<T>,\n");
    out.push_str("}\n\n");
    out.push_str("impl<T, const CAP: usize> Default for BoundedVec<T, CAP> {\n");
    out.push_str("    fn default() -> Self {\n");
    out.push_str("        Self::new()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");
    out.push_str("impl<T, const CAP: usize> BoundedVec<T, CAP> {\n");
    out.push_str("    /// Creates an empty `BoundedVec` with pre-reserved capacity `CAP`.\n");
    out.push_str("    pub fn new() -> Self {\n");
    out.push_str("        Self {\n");
    out.push_str("            inner: Vec::with_capacity(CAP),\n");
    out.push_str("        }\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns the compile-time maximum capacity `CAP`.\n");
    out.push_str("    pub const fn capacity(&self) -> usize {\n");
    out.push_str("        CAP\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns the current number of stored elements.\n");
    out.push_str("    pub fn len(&self) -> usize {\n");
    out.push_str("        self.inner.len()\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns `true` if the vector contains no elements.\n");
    out.push_str("    pub fn is_empty(&self) -> bool {\n");
    out.push_str("        self.inner.is_empty()\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns `true` if `len() >= CAP`.\n");
    out.push_str("    pub fn is_full(&self) -> bool {\n");
    out.push_str("        self.inner.len() >= CAP\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Attempts to append `v`, enforcing `self.len() < CAP`.\n");
    out.push_str("    pub fn try_push(&mut self, v: T) -> Result<(), &'static str> {\n");
    out.push_str("        if self.inner.len() < CAP {\n");
    out.push_str("            self.inner.push(v);\n");
    out.push_str("            Ok(())\n");
    out.push_str("        } else {\n");
    out.push_str("            Err(\"E-COL-BOUNDED-VEC-OVERFLOW: BoundedVec capacity exceeded\")\n");
    out.push_str("        }\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Removes and returns the last element, or `None` if empty.\n");
    out.push_str("    pub fn pop(&mut self) -> Option<T> {\n");
    out.push_str("        self.inner.pop()\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns a shared reference to the element at `index`, if in bounds.\n");
    out.push_str("    pub fn get(&self, index: usize) -> Option<&T> {\n");
    out.push_str("        self.inner.get(index)\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns the stored elements as a contiguous slice.\n");
    out.push_str("    pub fn as_slice(&self) -> &[T] {\n");
    out.push_str("        self.inner.as_slice()\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Returns a deterministic slice iterator over the stored elements.\n");
    out.push_str("    pub fn iter(&self) -> std::slice::Iter<'_, T> {\n");
    out.push_str("        self.inner.iter()\n");
    out.push_str("    }\n\n");
    out.push_str("    /// Removes all elements while retaining capacity.\n");
    out.push_str("    pub fn clear(&mut self) {\n");
    out.push_str("        self.inner.clear();\n");
    out.push_str("    }\n");
    out.push_str("}\n");
    out
}

/// Emits a Rust 2024 `pub enum` plus `impl From<SubErr> for SuperErr` (as well
/// as `std::fmt::Display` and `std::error::Error`) for zero-ceremony Gift v1.0
/// error-sum lifting (`| ..SubErr`).
pub fn emit_error_sum_lifting_enum(
    super_name: &str,
    own_variants: &[&str],
    sub_enum: &str,
) -> String {
    emit_error_sum_lifting_enum_multi(super_name, own_variants, &[sub_enum])
}

/// Generalized multi-sub-enum version of [`emit_error_sum_lifting_enum`],
/// supporting one or more lifted `| ..SubErr` sub-error sums deterministically.
pub fn emit_error_sum_lifting_enum_multi(
    super_name: &str,
    own_variants: &[&str],
    sub_enums: &[&str],
) -> String {
    let super_ident = super_name.trim();
    let mut seen_variants: BTreeSet<String> = BTreeSet::new();
    let mut clean_own: Vec<String> = Vec::new();

    for &variant in own_variants {
        let trimmed = variant.trim();
        if !trimmed.is_empty() && seen_variants.insert(trimmed.to_string()) {
            clean_own.push(trimmed.to_string());
        }
    }

    let mut clean_subs: Vec<(String, String)> = Vec::new();
    for &sub in sub_enums {
        let trimmed_path = sub.trim();
        if trimmed_path.is_empty() {
            continue;
        }
        let variant_ident = extract_terminal_type_ident(trimmed_path).to_string();
        if seen_variants.insert(variant_ident.clone()) {
            clean_subs.push((variant_ident, trimmed_path.to_string()));
        }
    }

    let mut out = String::new();
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    out.push_str(&format!("pub enum {super_ident} {{\n"));
    for variant in &clean_own {
        out.push_str(&format!("    {variant},\n"));
    }
    for (variant_ident, sub_path) in &clean_subs {
        out.push_str(&format!("    {variant_ident}({sub_path}),\n"));
    }
    out.push_str("}\n\n");

    for (variant_ident, sub_path) in &clean_subs {
        out.push_str(&format!("impl From<{sub_path}> for {super_ident} {{\n"));
        out.push_str(&format!("    fn from(err: {sub_path}) -> Self {{\n"));
        out.push_str(&format!("        Self::{variant_ident}(err)\n"));
        out.push_str("    }\n");
        out.push_str("}\n\n");
    }

    out.push_str(&format!("impl std::fmt::Display for {super_ident} {{\n"));
    out.push_str("    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {\n");
    out.push_str("        match self {\n");
    for variant in &clean_own {
        out.push_str(&format!(
            "            Self::{variant} => write!(f, \"{super_ident}::{variant}\"),\n"
        ));
    }
    for (variant_ident, _) in &clean_subs {
        out.push_str(&format!(
            "            Self::{variant_ident}(err) => write!(f, \"{{err}}\"),\n"
        ));
    }
    out.push_str("        }\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    out.push_str(&format!("impl std::error::Error for {super_ident} {{}}\n"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lowers_all_builtin_collection_types() {
        let opt = CollectionType::Option(Box::new(CollectionType::Named("u64".into())));
        assert_eq!(lower_collection_type_to_rust(&opt).unwrap(), "Option<u64>");

        let res = CollectionType::Result(
            Box::new(CollectionType::Named("String".into())),
            Box::new(CollectionType::Named("AppErr".into())),
        );
        assert_eq!(
            lower_collection_type_to_rust(&res).unwrap(),
            "Result<String, AppErr>"
        );

        let vec_ty = CollectionType::Vec(Box::new(CollectionType::Named("i32".into())));
        assert_eq!(lower_collection_type_to_rust(&vec_ty).unwrap(), "Vec<i32>");

        let map_ty = CollectionType::BTreeMap(
            Box::new(CollectionType::Named("String".into())),
            Box::new(CollectionType::BoundedVec {
                elem: Box::new(CollectionType::Option(Box::new(CollectionType::Named(
                    "u8".into(),
                )))),
                cap: 32,
            }),
        );
        assert_eq!(
            lower_collection_type_to_rust(&map_ty).unwrap(),
            "std::collections::BTreeMap<String, BoundedVec<Option<u8>, 32>>"
        );
    }

    #[test]
    fn rejects_hashmap_and_hashset_nondeterministic() {
        let hm = CollectionType::Named("HashMap".into());
        let err_hm = lower_collection_type_to_rust(&hm).unwrap_err();
        assert!(err_hm.contains(ERR_COL_NONDETERMINISTIC));

        let hs = CollectionType::Named("std::collections::HashSet".into());
        let err_hs = lower_collection_type_to_rust(&hs).unwrap_err();
        assert!(err_hs.contains(ERR_COL_NONDETERMINISTIC));

        let nested =
            CollectionType::Vec(Box::new(CollectionType::Named("HashMap<u64, u64>".into())));
        let err_nested = lower_collection_type_to_rust(&nested).unwrap_err();
        assert!(err_nested.contains(ERR_COL_NONDETERMINISTIC));
    }

    #[test]
    fn emits_bounded_vec_runtime_shim_with_capacity_guard() {
        let shim = emit_bounded_vec_runtime_shim();
        assert!(shim.contains("#![forbid(unsafe_code)]"));
        assert!(shim.contains("pub struct BoundedVec<T, const CAP: usize>"));
        assert!(shim.contains("pub fn try_push(&mut self, v: T) -> Result<(), &'static str>"));
        assert!(shim.contains("if self.inner.len() < CAP"));
    }

    #[test]
    fn emits_error_sum_lifting_enum_and_from_impl() {
        let emitted = emit_error_sum_lifting_enum("AppErr", &["InvalidInput", "Timeout"], "IoErr");
        assert!(emitted.contains("pub enum AppErr {"));
        assert!(emitted.contains("    InvalidInput,"));
        assert!(emitted.contains("    Timeout,"));
        assert!(emitted.contains("    IoErr(IoErr),"));
        assert!(emitted.contains("impl From<IoErr> for AppErr {"));
        assert!(emitted.contains("Self::IoErr(err)"));
        assert!(emitted.contains("impl std::fmt::Display for AppErr {"));
        assert!(emitted.contains("impl std::error::Error for AppErr {}"));
    }
}
