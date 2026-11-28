// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Generic Type Parameters `<T, U>`, Deterministic Monomorphization Mangling,
//! and Static Polymorphic Recursion Rejection (`E-TYP-POLY-RECURSION`) for Gift v1.0.
//!
//! Design invariants:
//!
//!   `#![forbid(unsafe_code)]`
//!
//!   Strictly deterministic `BTreeMap`/`BTreeSet` collections (zero `HashMap`/`HashSet`).
//!
//!   Static polymorphic recursion rejection via Tarjan SCC decomposition over the
//!   Parameter Flow Graph `G_param` (`O(|V| + |E|)`): a recursive cycle is rejected
//!   with `E-TYP-POLY-RECURSION` iff any growing (`+1`) parameter edge lies inside a
//!   strongly connected component (including self-loops).
//!
//!   Deterministic, collision-free concrete instance mangling and sorted deduplication.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Canonical error code emitted when polymorphic recursion is statically detected.
pub const ERR_TYP_POLY_RECURSION: &str = "E-TYP-POLY-RECURSION";

/// Generic function definition with its declared type parameters and outgoing
/// recursive/generic call edges.
///
/// Each entry in `recursive_calls` is `(target_fn_name, type_arg_exprs)`, e.g.:
///
///   `("f".into(), vec!["T".into()])` (non-growing recursive call)
///
///   `("f".into(), vec!["Box<T>".into()])` (growing recursive call -> `E-TYP-POLY-RECURSION`)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct GenericFnDef {
    pub name: String,
    pub type_params: Vec<String>,
    pub recursive_calls: Vec<(String, Vec<String>)>,
}

/// Sanitize a single concrete type argument into a deterministic, identifier-safe
/// mangling segment.
///
/// Plain nominal identifiers (e.g. `"Int"`, `"Bool"`, `"MyType"`) are preserved verbatim.
/// Compound type expressions (e.g. `"Vec<Int>"`, `"Map<String, Bool>"`) are normalized
/// deterministically without collisions.
fn sanitize_type_arg(arg: &str) -> String {
    let trimmed = arg.trim();
    if !trimmed.is_empty()
        && trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return trimmed.to_owned();
    }

    let mut out = String::with_capacity(trimmed.len() + 8);
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            c if c.is_ascii_alphanumeric() || c == '_' => out.push(c),
            c if c.is_whitespace() => {}
            '<' => out.push_str("_lt_"),
            '>' => out.push_str("_gt_"),
            ',' => out.push_str("_c_"),
            ':' => {
                if chars.peek() == Some(&':') {
                    let _ = chars.next();
                    out.push_str("_ns_");
                } else {
                    out.push_str("_col_");
                }
            }
            '[' => out.push_str("_lb_"),
            ']' => out.push_str("_rb_"),
            '(' => out.push_str("_lp_"),
            ')' => out.push_str("_rp_"),
            '&' => out.push_str("_ref_"),
            '*' => out.push_str("_ptr_"),
            ';' => out.push_str("_semi_"),
            other => {
                use std::fmt::Write as _;
                let _ = write!(out, "_u{:x}_", other as u32);
            }
        }
    }
    out
}

/// Deterministically mangle a generic function name with its concrete type arguments.
///
/// Examples:
///
///   `mangle_mono_name("pair", &["Int", "Bool"])` -> `"pair__Int__Bool"`
///
///   `mangle_mono_name("id", &["Int"])` -> `"id__Int"`
///
///   `mangle_mono_name("unit_fn", &[])` -> `"unit_fn"`
pub fn mangle_mono_name(base: &str, concrete_args: &[&str]) -> String {
    let base_trimmed = base.trim();
    if concrete_args.is_empty() {
        return base_trimmed.to_owned();
    }
    let mut out = String::from(base_trimmed);
    for arg in concrete_args {
        out.push_str("__");
        out.push_str(&sanitize_type_arg(arg));
    }
    out
}

/// Deduplicate and deterministically sort concrete monomorphization instantiations.
///
/// Each request is `(base_fn_name, concrete_type_args)`.
pub fn monomorphize_instantiations(requests: &[(&str, Vec<&str>)]) -> BTreeSet<String> {
    let mut instances = BTreeSet::new();
    for (base, args) in requests {
        instances.insert(mangle_mono_name(base, args));
    }
    instances
}

/// Node identifier in the Parameter Flow Graph `G_param`: `(fn_name, param_index)`.
type ParamNode<'a> = (&'a str, usize);

/// Edge weight in `G_param`:
///
///   `Identity` (`0`): type parameter is passed through unchanged (`T -> T`).
///
///   `Growing` (`+1`): type parameter is strictly wrapped inside a type constructor (`T -> Box<T>`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FlowWeight {
    Identity,
    Growing,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct FlowEdge<'a> {
    to: ParamNode<'a>,
    weight: FlowWeight,
    expr: &'a str,
}

/// Extract all identifier tokens (sequences of ASCII alphanumeric or `_`) from a type expression.
fn extract_ident_tokens(expr: &str) -> BTreeSet<&str> {
    let mut tokens = BTreeSet::new();
    let bytes = expr.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            tokens.insert(&expr[start..i]);
        } else {
            i += 1;
        }
    }
    tokens
}

/// Classify how a caller's type parameter `param` flows into `arg_expr`:
///
///   `None`: `param` does not appear as an identifier token in `arg_expr` (ground/unrelated).
///
///   `Some(FlowWeight::Identity)`: `arg_expr` (trimmed) is identically `param`.
///
///   `Some(FlowWeight::Growing)`: `param` appears inside a larger type constructor expression.
fn classify_param_flow(param: &str, arg_expr: &str) -> Option<FlowWeight> {
    let trimmed = arg_expr.trim();
    if trimmed == param {
        return Some(FlowWeight::Identity);
    }
    let tokens = extract_ident_tokens(trimmed);
    if tokens.contains(param) {
        Some(FlowWeight::Growing)
    } else {
        None
    }
}

/// Deterministic Tarjan SCC state using strictly `BTreeMap`/`BTreeSet`.
struct TarjanState<'a> {
    next_index: usize,
    indices: BTreeMap<ParamNode<'a>, usize>,
    lowlinks: BTreeMap<ParamNode<'a>, usize>,
    on_stack: BTreeSet<ParamNode<'a>>,
    stack: Vec<ParamNode<'a>>,
    scc_id: BTreeMap<ParamNode<'a>, usize>,
    next_scc: usize,
}

impl<'a> TarjanState<'a> {
    fn new() -> Self {
        Self {
            next_index: 0,
            indices: BTreeMap::new(),
            lowlinks: BTreeMap::new(),
            on_stack: BTreeSet::new(),
            stack: Vec::new(),
            scc_id: BTreeMap::new(),
            next_scc: 0,
        }
    }

    fn strongconnect(
        &mut self,
        v: ParamNode<'a>,
        adj: &BTreeMap<ParamNode<'a>, BTreeSet<FlowEdge<'a>>>,
    ) {
        let idx = self.next_index;
        self.next_index += 1;
        self.indices.insert(v, idx);
        self.lowlinks.insert(v, idx);
        self.stack.push(v);
        self.on_stack.insert(v);

        if let Some(edges) = adj.get(&v) {
            for edge in edges {
                let w = edge.to;
                if !self.indices.contains_key(&w) {
                    self.strongconnect(w, adj);
                    let low_w = self.lowlinks[&w];
                    if let Some(low_v) = self.lowlinks.get_mut(&v)
                        && low_w < *low_v
                    {
                        *low_v = low_w;
                    }
                } else if self.on_stack.contains(&w) {
                    let idx_w = self.indices[&w];
                    if let Some(low_v) = self.lowlinks.get_mut(&v)
                        && idx_w < *low_v
                    {
                        *low_v = idx_w;
                    }
                }
            }
        }

        if self.lowlinks[&v] == self.indices[&v] {
            let current_scc = self.next_scc;
            self.next_scc += 1;
            while let Some(w) = self.stack.pop() {
                self.on_stack.remove(&w);
                self.scc_id.insert(w, current_scc);
                if w == v {
                    break;
                }
            }
        }
    }
}

/// Statically reject polymorphic recursion across a set of generic function definitions.
///
/// Builds the Parameter Flow Graph `G_param` over `(fn_name, param_idx)` nodes and
/// decomposes it into deterministic Tarjan SCCs. Since all edge weights are in `{0, +1}`,
/// a strictly positive weight cycle (unbounded monomorphization growth) exists iff some
/// `FlowWeight::Growing` (`+1`) edge connects two nodes in the same SCC (including a
/// self-loop).
///
/// Returns `Ok(())` if all recursive cycles are non-growing (bounded monomorphization),
/// or `Err("E-TYP-POLY-RECURSION: ...")` on the first deterministic violation.
pub fn check_no_poly_recursion(defs: &[GenericFnDef]) -> Result<(), String> {
    let mut fn_map: BTreeMap<&str, &GenericFnDef> = BTreeMap::new();
    for def in defs {
        fn_map.insert(def.name.as_str(), def);
    }

    let mut nodes: BTreeSet<ParamNode<'_>> = BTreeSet::new();
    let mut adj: BTreeMap<ParamNode<'_>, BTreeSet<FlowEdge<'_>>> = BTreeMap::new();

    for (&fn_name, def) in &fn_map {
        for param_idx in 0..def.type_params.len() {
            nodes.insert((fn_name, param_idx));
        }

        for (target_name, arg_exprs) in &def.recursive_calls {
            let Some(target_def) = fn_map.get(target_name.as_str()) else {
                continue;
            };

            for (target_param_idx, arg_expr) in arg_exprs.iter().enumerate() {
                if target_param_idx >= target_def.type_params.len() {
                    continue;
                }
                let dst: ParamNode<'_> = (target_def.name.as_str(), target_param_idx);

                for (src_param_idx, src_param_name) in def.type_params.iter().enumerate() {
                    if let Some(weight) = classify_param_flow(src_param_name.as_str(), arg_expr) {
                        let src: ParamNode<'_> = (fn_name, src_param_idx);
                        adj.entry(src).or_default().insert(FlowEdge {
                            to: dst,
                            weight,
                            expr: arg_expr.as_str(),
                        });
                    }
                }
            }
        }
    }

    let mut tarjan = TarjanState::new();
    for &node in &nodes {
        if !tarjan.indices.contains_key(&node) {
            tarjan.strongconnect(node, &adj);
        }
    }

    for (&src, edges) in &adj {
        let Some(&src_scc) = tarjan.scc_id.get(&src) else {
            continue;
        };
        for edge in edges {
            if edge.weight == FlowWeight::Growing && tarjan.scc_id.get(&edge.to) == Some(&src_scc) {
                let src_param = &fn_map[src.0].type_params[src.1];
                let dst_param = &fn_map[edge.to.0].type_params[edge.to.1];
                return Err(format!(
                    "{ERR_TYP_POLY_RECURSION}: growing recursive type argument `{}` \
                     passes `{}` from `{}<{}>` into `{}<{}>` within a recursive cycle",
                    edge.expr.trim(),
                    src_param,
                    src.0,
                    fn_map[src.0].type_params.join(", "),
                    edge.to.0,
                    dst_param,
                ));
            }
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mangle_basic_and_nested_names() {
        assert_eq!(
            mangle_mono_name("pair", &["Int", "Bool"]),
            "pair__Int__Bool"
        );
        assert_eq!(mangle_mono_name("id", &["Int"]), "id__Int");
        assert_eq!(mangle_mono_name("unit_fn", &[]), "unit_fn");
        assert_eq!(
            mangle_mono_name("wrap", &["Vec<Int>"]),
            "wrap__Vec_lt_Int_gt_"
        );
    }

    #[test]
    fn monomorphize_instantiations_deduplicates_and_sorts() {
        let requests = vec![
            ("pair", vec!["Int", "Bool"]),
            ("id", vec!["String"]),
            ("pair", vec!["Int", "Bool"]),
            ("id", vec!["Bool"]),
        ];
        let result = monomorphize_instantiations(&requests);
        let expected: BTreeSet<String> = [
            "id__Bool".to_owned(),
            "id__String".to_owned(),
            "pair__Int__Bool".to_owned(),
        ]
        .into_iter()
        .collect();
        assert_eq!(result, expected);
    }

    #[test]
    fn allows_monomorphic_and_ground_recursion() {
        let defs = vec![
            GenericFnDef {
                name: "f".into(),
                type_params: vec!["T".into()],
                recursive_calls: vec![
                    ("f".into(), vec!["T".into()]),
                    ("f".into(), vec!["Int".into()]),
                    ("f".into(), vec!["Tree".into()]),
                ],
            },
            GenericFnDef {
                name: "swap_rec".into(),
                type_params: vec!["T".into(), "U".into()],
                recursive_calls: vec![("swap_rec".into(), vec!["U".into(), "T".into()])],
            },
        ];
        assert!(check_no_poly_recursion(&defs).is_ok());
    }

    #[test]
    fn allows_non_cyclic_type_wrapping() {
        let defs = vec![
            GenericFnDef {
                name: "outer".into(),
                type_params: vec!["T".into()],
                recursive_calls: vec![("inner".into(), vec!["Box<T>".into()])],
            },
            GenericFnDef {
                name: "inner".into(),
                type_params: vec!["U".into()],
                recursive_calls: vec![],
            },
        ];
        assert!(check_no_poly_recursion(&defs).is_ok());
    }

    #[test]
    fn rejects_direct_polymorphic_recursion() {
        let defs = vec![GenericFnDef {
            name: "f".into(),
            type_params: vec!["T".into()],
            recursive_calls: vec![("f".into(), vec!["Vec<T>".into()])],
        }];
        let err = check_no_poly_recursion(&defs).unwrap_err();
        assert!(
            err.starts_with("E-TYP-POLY-RECURSION:"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn rejects_mutual_and_permuted_polymorphic_recursion() {
        let mutual = vec![
            GenericFnDef {
                name: "f".into(),
                type_params: vec!["T".into()],
                recursive_calls: vec![("g".into(), vec!["Box<T>".into()])],
            },
            GenericFnDef {
                name: "g".into(),
                type_params: vec!["U".into()],
                recursive_calls: vec![("f".into(), vec!["U".into()])],
            },
        ];
        let err = check_no_poly_recursion(&mutual).unwrap_err();
        assert!(
            err.starts_with("E-TYP-POLY-RECURSION:"),
            "unexpected error: {err}"
        );

        let permuted = vec![GenericFnDef {
            name: "p".into(),
            type_params: vec!["T".into(), "U".into()],
            recursive_calls: vec![("p".into(), vec!["U".into(), "Option<T>".into()])],
        }];
        let err2 = check_no_poly_recursion(&permuted).unwrap_err();
        assert!(
            err2.starts_with("E-TYP-POLY-RECURSION:"),
            "unexpected error: {err2}"
        );
    }
}
