// SPDX-License-Identifier: MPL-2.0
//! Rust-0 Architectural Synthesis Engines (`codegen/arch/`, §2.5).
//!
//! Deterministically synthesizes Rust 2024 architecture skeletons across six engines:
//! 1. `plan_module_topology`: acyclic Zone A/B/C layering, thin `mod.rs`, `pub(crate)` tightening.
//! 2. `emit_parse_dont_validate`: `#[repr(transparent)]` newtypes with `try_new` and `const fn get`.
//! 3. `emit_typestate_machine`: `PhantomData<S>` typestate machines with sealed markers and `step_in_place`.
//! 4. `emit_dispatch_synth`: closed `enum` dispatch by default; `port` adapter only for open ports.
//! 5. `emit_semver_evolution_guard`: `#[non_exhaustive]` structs, constructors, getters, `GFCBOR1` tombstones.
//! 6. `emit_macro_skeletons`: zero-proc-macro `core::fmt::Display` and `core::error::Error` skeletons.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::UpqModule;
use gift_ir::upq::ZoneTag;

const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];
const INTERNAL_PREFIXES: &[&str] = &["_", "helper_", "internal_", "priv_"];
const DERIVE_COPY_ORD: &str = "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]";
const LAYER_META: [(&str, u8); 4] = [
    ("poly_shared", 0),
    ("zone_a_core", 1),
    ("zone_b_orchestration", 2),
    ("zone_c_ffi_boundary", 3),
];

// --- Template Tables for Engines 2-6 ---

const TPL_DOMAIN_ERROR: &str = concat!(
    "/// Explicit boundary validation error preserving failure visibility (`HIR-07`).\n",
    "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]\n",
    "pub enum DomainError {\n    /// Raw value fell below the inclusive lower bound.\n    BelowMin { min: i128 },\n",
    "    /// Raw value exceeded the inclusive upper bound.\n    AboveMax { max: i128 },\n}\n\n",
    "impl core::fmt::Display for DomainError {\n",
    "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {\n        match *self {\n",
    "            Self::BelowMin { min } => write!(f, \"value below minimum bound {min}\"),\n",
    "            Self::AboveMax { max } => write!(f, \"value above maximum bound {max}\"),\n        }\n    }\n}\n\n",
    "impl core::error::Error for DomainError {}\n\n",
);

const TPL_TYPESTATE_PREAMBLE: &str = concat!(
    "use core::marker::PhantomData;\n\nmod sealed {\n    pub trait Sealed {}\n}\n\n",
    "/// Sealed state marker trait for `$M`.\npub trait $ST: sealed::Sealed {}\n\n",
    "/// Sealed compile-time witness permitting transition `Self -> Next`.\n",
    "pub trait $TR<Next: $ST>: $ST {}\n\n",
);

const TPL_TYPESTATE_BODY: &str = concat!(
    "/// Zero-allocation typestate machine carrying zero-size `PhantomData<S>`.\n",
    "#[derive(Debug, Eq, PartialEq)]\npub struct $M<S: $ST> {\n    payload: u64,\n    _state: PhantomData<S>,\n}\n\n",
);

const TPL_TYPESTATE_INIT: &str = concat!(
    "impl $M<$INIT> {\n    /// Initializes `$M` in its canonical entry state `$INIT`.\n    #[must_use]\n",
    "    pub const fn new(payload: u64) -> Self {\n        Self {\n            payload,\n            _state: PhantomData,\n        }\n    }\n}\n\n",
);

const TPL_TYPESTATE_STEP: &str = concat!(
    "impl<S: $ST> $M<S> {\n    /// Reads the state machine payload.\n    #[must_use]\n",
    "    pub const fn payload(&self) -> u64 {\n        self.payload\n    }\n\n",
    "    /// In-place zero-allocation transition statically guarded by `$TR`.\n    #[must_use]\n",
    "    pub const fn step_in_place<Next>(self) -> $M<Next>\n    where\n        S: $TR<Next>,\n        Next: $ST,\n    {\n",
    "        $M {\n            payload: self.payload,\n            _state: PhantomData,\n        }\n    }\n}\n",
);

const TPL_OPEN_PORT: &str = concat!(
    "\n/// Explicitly gated Zone C open plugin port contract (`HIR-08`/`HIR-09`).\n",
    "pub trait $PT {\n    /// Returns the stable numeric port dispatch identifier.\n    fn port_id(&self) -> u32;\n",
    "    /// Returns the stable symbolic port name.\n    fn port_name(&self) -> &'static str;\n}\n\n",
    "impl $PT for $TY {\n    fn port_id(&self) -> u32 {\n        self.dispatch_id()\n    }\n\n",
    "    fn port_name(&self) -> &'static str {\n        self.variant_name()\n    }\n}\n\n",
    "/// Controlled boundary adapter shell for open plugin implementations.\n",
    "pub struct $AD<'a> {\n    inner: &'a dyn $PT,\n}\n\n",
    "impl<'a> $AD<'a> {\n    /// Wraps an open plugin port implementation.\n    #[must_use]\n",
    "    pub const fn new(inner: &'a dyn $PT) -> Self {\n        Self { inner }\n    }\n\n",
    "    /// Forwards dispatch identifier lookup through the port.\n    #[must_use]\n",
    "    pub fn dispatch_id(&self) -> u32 {\n        self.inner.port_id()\n    }\n\n",
    "    /// Forwards symbolic name lookup through the port.\n    #[must_use]\n",
    "    pub fn port_name(&self) -> &'static str {\n        self.inner.port_name()\n    }\n}\n",
);

const TPL_SEMVER_TAIL: &str = concat!(
    "\n    /// Returns `true` if `tag` is permanently retired in `TOMBSTONE_TAGS`.\n    #[must_use]\n",
    "    pub const fn is_tombstone_tag(tag: u32) -> bool {\n        let mut idx = 0;\n",
    "        while idx < Self::TOMBSTONE_TAGS.len() {\n            if Self::TOMBSTONE_TAGS[idx] == tag {\n",
    "                return true;\n            }\n            idx += 1;\n        }\n        false\n    }\n}\n\n",
    "const _: () = {\n    let mut i = 0;\n    while i < $TY::ACTIVE_FIELD_TAGS.len() {\n",
    "        let tag = $TY::ACTIVE_FIELD_TAGS[i];\n        let mut j = 0;\n",
    "        while j < $TY::TOMBSTONE_TAGS.len() {\n",
    "            assert!(tag != $TY::TOMBSTONE_TAGS[j], \"GFCBOR1 active tag collides with tombstone\");\n",
    "            j += 1;\n        }\n        let mut k = i + 1;\n",
    "        while k < $TY::ACTIVE_FIELD_TAGS.len() {\n",
    "            assert!(tag != $TY::ACTIVE_FIELD_TAGS[k], \"GFCBOR1 duplicate active field tag\");\n",
    "            k += 1;\n        }\n        i += 1;\n    }\n};\n",
);

// --- Identifier, Literal & Shared Emission Helpers ---

#[must_use]
fn sanitize_value_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    for (idx, ch) in raw.chars().enumerate() {
        if idx == 0 && ch.is_ascii_digit() {
            out.push('_');
        }
        out.push(if ch.is_ascii_alphanumeric() || ch == '_' {
            ch
        } else {
            '_'
        });
    }
    if out.is_empty() || out.chars().all(|c| c == '_') {
        out.clear();
        out.push_str(fallback);
    }
    if RUST_2024_KEYWORDS.contains(&out.as_str()) {
        out.push_str("_ident");
    }
    out
}

#[must_use]
fn sanitize_type_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    let mut cap = false;
    for ch in raw.chars() {
        if !ch.is_ascii_alphanumeric() {
            cap = true;
            continue;
        }
        if out.is_empty() && ch.is_ascii_digit() {
            out.push('T');
            out.push(ch);
        } else if out.is_empty() || cap {
            out.push(ch.to_ascii_uppercase());
            cap = false;
        } else {
            out.push(ch);
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if RUST_2024_KEYWORDS.contains(&out.as_str()) {
        out.push_str("Type");
    }
    out
}

#[must_use]
fn to_snake_case(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    let mut prev_ld = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if prev_ld && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
                prev_ld = false;
            } else {
                out.push(ch);
                prev_ld = true;
            }
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
            prev_ld = false;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    sanitize_value_ident(&out, fallback)
}

#[must_use]
fn escape_rust_str(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

#[must_use]
fn rust0_header(doc: &str) -> String {
    format!("#![forbid(unsafe_code)]\n//! {doc}\n\n")
}

fn push_tpl(out: &mut String, tpl: &str, subs: &[(&str, &str)]) {
    let mut rendered = String::from(tpl);
    for &(k, v) in subs {
        rendered = rendered.replace(k, v);
    }
    out.push_str(&rendered);
}

#[must_use]
fn dedup_type_idents(items: &[&str], fallback: &str) -> (Vec<String>, BTreeSet<String>) {
    let (mut unique, mut seen) = (Vec::with_capacity(items.len()), BTreeSet::new());
    for &raw in items {
        let ident = sanitize_type_ident(raw, fallback);
        if seen.insert(ident.clone()) {
            unique.push(ident);
        }
    }
    (unique, seen)
}

fn emit_unit_enum(out: &mut String, ty: &str, variants: &[String]) {
    out.push_str(DERIVE_COPY_ORD);
    let _ = writeln!(out, "\npub enum {ty} {{");
    for v in variants {
        let _ = writeln!(out, "    {v},");
    }
    out.push_str("}\n\n");
}

fn emit_match_method(
    out: &mut String,
    doc: &str,
    sig: &str,
    arms: impl IntoIterator<Item = (String, String)>,
) {
    let _ = write!(
        out,
        "    /// {doc}\n    #[must_use]\n    {sig} {{\n        match self {{\n"
    );
    for (variant, expr) in arms {
        let _ = writeln!(out, "            Self::{variant} => {expr},");
    }
    out.push_str("        }\n    }\n");
}

fn emit_u32_const_slice(
    out: &mut String,
    doc: &str,
    name: &str,
    vals: impl IntoIterator<Item = u32>,
) {
    let csv = vals
        .into_iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "    /// {doc}\n    pub const {name}: &[u32] = &[{csv}];\n\n"
    );
}

// --- Engine 1: Topology Planner (`topology_planner.rs`) ---

/// Synthesized Rust visibility level for a planned module symbol.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SymbolVisibility {
    Pub,
    PubCrate,
}

impl SymbolVisibility {
    /// Returns the Rust 2024 visibility modifier keyword.
    #[must_use]
    pub const fn as_rust_keyword(self) -> &'static str {
        match self {
            Self::Pub => "pub",
            Self::PubCrate => "pub(crate)",
        }
    }
}

/// Acyclic architectural layer ordered strictly from lowest to highest rank.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ArchLayer {
    PolyShared,
    ZoneACore,
    ZoneBOrchestration,
    ZoneCFfiBoundary,
}

impl ArchLayer {
    /// Maps a GPQ-SSA [`ZoneTag`] to its canonical architectural layer.
    #[must_use]
    pub const fn from_zone(zone: ZoneTag) -> Self {
        match zone {
            ZoneTag::PolyZone => Self::PolyShared,
            ZoneTag::ZoneA => Self::ZoneACore,
            ZoneTag::ZoneB => Self::ZoneBOrchestration,
            ZoneTag::ZoneC => Self::ZoneCFfiBoundary,
        }
    }

    /// Returns the deterministic Rust submodule name for this layer.
    #[must_use]
    pub const fn module_name(self) -> &'static str {
        LAYER_META[self as usize].0
    }

    /// Returns the strict topological rank (`0..=3`) of this layer.
    #[must_use]
    pub const fn rank(self) -> u8 {
        LAYER_META[self as usize].1
    }
}

/// Planned symbol placement and visibility decision within a submodule.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PlannedSymbol {
    pub fn_def_id: u64,
    pub name: String,
    pub layer: ArchLayer,
    pub visibility: SymbolVisibility,
    pub is_entry: bool,
}

/// Planned Rust submodule with strictly acyclic downward layer dependencies.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PlannedSubmodule {
    pub name: String,
    pub layer: ArchLayer,
    pub symbols: Vec<PlannedSymbol>,
    pub allowed_deps: Vec<String>,
}

/// Complete acyclic module topology plan and thin `mod.rs` facade output.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TopologyPlan {
    pub root_module: String,
    pub submodules: Vec<PlannedSubmodule>,
    pub public_exports: Vec<String>,
    pub internal_helpers: Vec<String>,
    pub is_acyclic: bool,
    pub facade_mod_rs: String,
}

/// Engine 1 (`topology_planner.rs`): plans acyclic Zone A/B/C module layering,
/// thin `mod.rs` facade exports, and `pub(crate)` visibility tightening.
#[must_use]
pub fn plan_module_topology(module: &UpqModule) -> TopologyPlan {
    let root_module = to_snake_case(&module.name, "gift_module");
    let mut by_layer: BTreeMap<ArchLayer, Vec<PlannedSymbol>> = BTreeMap::new();
    let mut internal_helpers = Vec::new();

    for sig in &module.fn_sigs {
        let layer = ArchLayer::from_zone(sig.zone);
        let is_entry = module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main";
        let is_internal = INTERNAL_PREFIXES.iter().any(|p| sig.name.starts_with(p));
        let visibility = if is_entry || sig.zone == ZoneTag::ZoneC {
            SymbolVisibility::Pub
        } else if is_internal || (module.entry_fn_id.is_some() && sig.zone == ZoneTag::PolyZone) {
            SymbolVisibility::PubCrate
        } else {
            SymbolVisibility::Pub
        };
        let name = sanitize_value_ident(&sig.name, "fn_item");
        if visibility == SymbolVisibility::PubCrate {
            internal_helpers.push(format!("{}::{name}", layer.module_name()));
        }
        by_layer.entry(layer).or_default().push(PlannedSymbol {
            fn_def_id: sig.fn_def_id,
            name,
            layer,
            visibility,
            is_entry,
        });
    }

    let mut submodules = Vec::with_capacity(by_layer.len());
    let mut present: Vec<ArchLayer> = Vec::with_capacity(by_layer.len());
    for (layer, mut symbols) in by_layer {
        symbols.sort_by(|a, b| {
            a.fn_def_id
                .cmp(&b.fn_def_id)
                .then_with(|| a.name.cmp(&b.name))
        });
        let allowed_deps = present
            .iter()
            .filter(|prev| prev.rank() < layer.rank())
            .map(|prev| String::from(prev.module_name()))
            .collect();
        present.push(layer);
        submodules.push(PlannedSubmodule {
            name: String::from(layer.module_name()),
            layer,
            symbols,
            allowed_deps,
        });
    }

    let rank_by_name: BTreeMap<&str, u8> = submodules
        .iter()
        .map(|s| (s.name.as_str(), s.layer.rank()))
        .collect();
    let is_acyclic = submodules.iter().all(|sub| {
        sub.allowed_deps.iter().all(|dep| {
            rank_by_name
                .get(dep.as_str())
                .is_some_and(|&r| r < sub.layer.rank())
        })
    });

    let mut public_exports = Vec::new();
    let mut facade_mod_rs =
        rust0_header(&format!("Thin acyclic facade for module `{root_module}`."));
    for sub in &submodules {
        let vis = if sub
            .symbols
            .iter()
            .any(|s| s.visibility == SymbolVisibility::Pub)
        {
            "pub"
        } else {
            "pub(crate)"
        };
        let _ = writeln!(facade_mod_rs, "{vis} mod {};", sub.name);
    }
    if !submodules.is_empty() {
        let _ = writeln!(facade_mod_rs);
    }
    for sub in &submodules {
        for sym in sub
            .symbols
            .iter()
            .filter(|s| s.visibility == SymbolVisibility::Pub)
        {
            let reexport = format!("pub use {}::{};", sub.name, sym.name);
            let _ = writeln!(facade_mod_rs, "{reexport}");
            public_exports.push(reexport);
        }
    }

    TopologyPlan {
        root_module,
        submodules,
        public_exports,
        internal_helpers,
        is_acyclic,
        facade_mod_rs,
    }
}

// --- Engine 2: Parse-Don't-Validate Newtype Synthesizer (`parse_dont_validate.rs`) ---

/// Engine 2 (`parse_dont_validate.rs`): synthesizes a `#[repr(transparent)]`
/// zero-cost newtype with boundary `try_new(raw) -> Result<Self, DomainError>` and `const fn get(self)`.
#[must_use]
pub fn emit_parse_dont_validate(
    unit_name: &str,
    inner_ty: &str,
    min: Option<i128>,
    max: Option<i128>,
) -> String {
    let ty = sanitize_type_ident(unit_name, "DomainUnit");
    let inner = match inner_ty.trim() {
        "" => "i64",
        t => t,
    };
    let mut out = rust0_header(&format!(
        "Parse-don't-validate zero-cost newtype for `{ty}`."
    ));
    out.push_str(TPL_DOMAIN_ERROR);
    let _ = write!(
        out,
        concat!(
            "/// Zero-cost validated domain newtype wrapping `{inner}`.\n#[repr(transparent)]\n",
            "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]\n",
            "pub struct {ty}({inner});\n\nimpl {ty} {{\n",
            "    /// Validates `raw` once at the boundary and constructs a `{ty}`.\n",
            "    pub const fn try_new(raw: {inner}) -> Result<Self, DomainError> {{\n",
        ),
        ty = ty,
        inner = inner,
    );
    for (bound, op, variant, field) in
        [(min, "<", "BelowMin", "min"), (max, ">", "AboveMax", "max")]
    {
        if let Some(val) = bound {
            let _ = write!(
                out,
                "        if raw {op} {val} {{\n            return Err(DomainError::{variant} {{ {field}: {val} }});\n        }}\n"
            );
        }
    }
    let _ = write!(
        out,
        "        Ok(Self(raw))\n    }}\n\n    /// Returns the validated underlying `{inner}` value.\n    #[must_use]\n    pub const fn get(self) -> {inner} {{\n        self.0\n    }}\n}}\n",
    );
    out
}

// --- Engine 3: Compile-Time Typestate Machine Synthesizer (`typestate_synth.rs`) ---

/// Engine 3 (`typestate_synth.rs`): synthesizes zero-size `PhantomData<S>`
/// compile-time typestate structs, sealed state markers, and `step_in_place`.
#[must_use]
pub fn emit_typestate_machine(
    machine_name: &str,
    states: &[&str],
    transitions: &[(&str, &str, &str)],
) -> String {
    let m = sanitize_type_ident(machine_name, "StateMachine");
    let (st, tr) = (format!("{m}State"), format!("{m}Transition"));
    let raw_states: BTreeSet<&str> = states.iter().copied().collect();
    let (mut unique_states, mut seen) = dedup_type_idents(states, "State");

    let mut valid_edges: BTreeSet<(String, String)> = BTreeSet::new();
    let mut by_from: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for &(a, b, c) in transitions {
        let (rf, re, rt) = if raw_states.contains(b) && !raw_states.contains(c) {
            (a, c, b)
        } else {
            (a, b, c)
        };
        let (from_ty, to_ty, event_fn) = (
            sanitize_type_ident(rf, "FromState"),
            sanitize_type_ident(rt, "ToState"),
            to_snake_case(re, "advance"),
        );
        for s in [&from_ty, &to_ty] {
            if seen.insert(s.clone()) {
                unique_states.push(s.clone());
            }
        }
        valid_edges.insert((from_ty.clone(), to_ty.clone()));
        by_from.entry(from_ty).or_default().push((event_fn, to_ty));
    }

    let subs = [
        ("$M", m.as_str()),
        ("$ST", st.as_str()),
        ("$TR", tr.as_str()),
    ];
    let mut out = rust0_header(&format!(
        "Compile-time typestate machine `{m}` with sealed state markers."
    ));
    push_tpl(&mut out, TPL_TYPESTATE_PREAMBLE, &subs);
    for s in &unique_states {
        let _ = write!(
            out,
            "/// Zero-size state marker `{s}`.\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]\npub struct {s};\nimpl sealed::Sealed for {s} {{}}\nimpl {st} for {s} {{}}\n\n",
        );
    }
    for (from_ty, to_ty) in &valid_edges {
        let _ = writeln!(out, "impl {tr}<{to_ty}> for {from_ty} {{}}");
    }
    if !valid_edges.is_empty() {
        let _ = writeln!(out);
    }
    push_tpl(&mut out, TPL_TYPESTATE_BODY, &subs);
    if let Some(init) = unique_states.first() {
        push_tpl(&mut out, TPL_TYPESTATE_INIT, &[("$M", &m), ("$INIT", init)]);
    }
    push_tpl(&mut out, TPL_TYPESTATE_STEP, &subs);
    for (from_ty, edges) in by_from {
        let _ = write!(out, "\nimpl {m}<{from_ty}> {{\n");
        let mut used: BTreeSet<String> = BTreeSet::new();
        for (event_fn, to_ty) in edges {
            let method = if used.insert(event_fn.clone()) {
                event_fn
            } else {
                let dis = format!("{event_fn}_to_{}", to_snake_case(&to_ty, "next"));
                used.insert(dis.clone());
                dis
            };
            let _ = write!(
                out,
                "    /// Transitions `{from_ty}` -> `{to_ty}` in place.\n    #[must_use]\n    pub const fn {method}(self) -> {m}<{to_ty}> {{\n        self.step_in_place::<{to_ty}>()\n    }}\n",
            );
        }
        let _ = writeln!(out, "}}");
    }
    out
}

// --- Engine 4: Static vs. Open-Port Dispatch Synthesizer (`dispatch_synth.rs`) ---

/// Engine 4 (`dispatch_synth.rs`): emits closed static-monomorphized `enum`
/// dispatch by default, and a controlled `port` trait adapter shell ONLY when `is_open_plugin_port`.
#[must_use]
pub fn emit_dispatch_synth(
    enum_name: &str,
    variants: &[&str],
    is_open_plugin_port: bool,
) -> String {
    let ty = sanitize_type_ident(enum_name, "DispatchKind");
    let (unique, _) = dedup_type_idents(variants, "Variant");
    let mut out = rust0_header(&format!(
        "Closed static-monomorphized dispatch enum `{ty}`."
    ));
    emit_unit_enum(&mut out, &ty, &unique);
    let _ = writeln!(out, "impl {ty} {{");
    emit_match_method(
        &mut out,
        "Static monomorphized dispatch tag with zero vtable overhead.",
        "pub const fn dispatch_id(self) -> u32",
        unique
            .iter()
            .enumerate()
            .map(|(i, v)| (v.clone(), i.to_string())),
    );
    let _ = writeln!(out);
    emit_match_method(
        &mut out,
        "Static monomorphized variant label.",
        "pub const fn variant_name(self) -> &'static str",
        unique.iter().map(|v| (v.clone(), format!("\"{v}\""))),
    );
    let _ = writeln!(out, "}}");
    if is_open_plugin_port {
        let (port, adapter) = (format!("{ty}Port"), format!("{ty}PortAdapter"));
        push_tpl(
            &mut out,
            TPL_OPEN_PORT,
            &[("$TY", &ty), ("$PT", &port), ("$AD", &adapter)],
        );
    }
    out
}

// --- Engine 5: SemVer & GFCBOR1 Evolution Guard (`semver_evolution.rs`) ---

/// Engine 5 (`semver_evolution.rs`): emits `#[non_exhaustive]`, controlled
/// constructors, getter accessors, and `GFCBOR1` tombstone assertions.
#[must_use]
pub fn emit_semver_evolution_guard(
    type_name: &str,
    fields: &[(&str, &str, u32)],
    tombstones: &[u32],
) -> String {
    let ty = sanitize_type_ident(type_name, "VersionedRecord");
    let mut sanitized: Vec<(String, String, u32)> = Vec::with_capacity(fields.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for &(raw_name, raw_ty, tag) in fields {
        let mut ident = to_snake_case(raw_name, "field");
        if !seen.insert(ident.clone()) {
            ident = format!("{ident}_{tag}");
            seen.insert(ident.clone());
        }
        let ty_str = match raw_ty.trim() {
            "" => "u64",
            t => t,
        };
        sanitized.push((ident, String::from(ty_str), tag));
    }
    let sorted_tombstones: BTreeSet<u32> = tombstones.iter().copied().collect();

    let mut out = rust0_header(&format!(
        "SemVer-hardened `GFCBOR1` evolution guard for `{ty}`."
    ));
    let _ = write!(
        out,
        "/// Backward-compatible `GFCBOR1` record guarded against breaking field additions.\n#[non_exhaustive]\n#[derive(Debug, Clone, Eq, PartialEq)]\npub struct {ty} {{\n",
    );
    for (ident, fty, tag) in &sanitized {
        let _ = write!(
            out,
            "    /// `GFCBOR1` field tag `{tag}`.\n    {ident}: {fty},\n"
        );
    }
    let _ = write!(
        out,
        "}}\n\nimpl {ty} {{\n    /// `GFCBOR1` schema protocol version.\n    pub const GFCBOR1_SCHEMA_VERSION: u32 = 1;\n\n"
    );
    emit_u32_const_slice(
        &mut out,
        "Active `GFCBOR1` field tags in declaration order.",
        "ACTIVE_FIELD_TAGS",
        sanitized.iter().map(|(_, _, t)| *t),
    );
    emit_u32_const_slice(
        &mut out,
        "Permanently retired `GFCBOR1` field tags forbidden from reuse.",
        "TOMBSTONE_TAGS",
        sorted_tombstones.iter().copied(),
    );

    let params = sanitized
        .iter()
        .map(|(n, t, _)| format!("{n}: {t}"))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "    /// Controlled constructor preserving `#[non_exhaustive]` SemVer evolution.\n    #[must_use]\n    pub const fn new({params}) -> Self {{\n        Self {{\n",
    );
    for (ident, _, _) in &sanitized {
        let _ = writeln!(out, "            {ident},");
    }
    out.push_str("        }\n    }\n");
    for (ident, fty, tag) in &sanitized {
        let _ = write!(
            out,
            "\n    /// Read-only accessor for `{ident}` (`GFCBOR1` tag `{tag}`).\n    #[must_use]\n    pub const fn {ident}(&self) -> &{fty} {{\n        &self.{ident}\n    }}\n",
        );
    }
    push_tpl(&mut out, TPL_SEMVER_TAIL, &[("$TY", &ty)]);
    out
}

// --- Engine 6: Zero-Proc-Macro Display & Error Skeletons (`macro_skeletons.rs`) ---

/// Engine 6 (`macro_skeletons.rs`): emits zero-runtime-cost `core::fmt::Display`
/// and `core::error::Error` skeletons with zero proc-macros and zero `#[allow(...)]`.
#[must_use]
pub fn emit_macro_skeletons(type_name: &str, error_variants: &[(&str, &str)]) -> String {
    let ty = sanitize_type_ident(type_name, "AppError");
    let mut unique: Vec<(String, String)> = Vec::with_capacity(error_variants.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();
    for &(raw_v, raw_msg) in error_variants {
        let v = sanitize_type_ident(raw_v, "Variant");
        if seen.insert(v.clone()) {
            unique.push((v, escape_rust_str(raw_msg)));
        }
    }
    let mut out = rust0_header(&format!(
        "Zero-proc-macro `Display` and `Error` skeleton for `{ty}`."
    ));
    let names: Vec<String> = unique.iter().map(|(v, _)| v.clone()).collect();
    emit_unit_enum(&mut out, &ty, &names);
    let _ = writeln!(out, "impl {ty} {{");
    emit_match_method(
        &mut out,
        "Returns the static zero-allocation diagnostic message.",
        "pub const fn message(self) -> &'static str",
        unique.into_iter().map(|(v, msg)| (v, format!("\"{msg}\""))),
    );
    let _ = write!(
        out,
        "}}\n\nimpl core::fmt::Display for {ty} {{\n    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{\n        f.write_str(self.message())\n    }}\n}}\n\nimpl core::error::Error for {ty} {{}}\n",
    );
    out
}
