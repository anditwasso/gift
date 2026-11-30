//! Rust-0 Architectural Synthesis Engines (`codegen/arch/` from
//! `docs/architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md` §2.5).
//!
//! Deterministically synthesizes high-cohesion, low-coupling, SemVer-safe
//! Rust 2024 architecture skeletons across six orthogonal engines:
//! 1. [`plan_module_topology`]: acyclic Zone A/B/C module layering, thin
//!    `mod.rs` facade exports, and `pub(crate)` visibility tightening.
//! 2. [`emit_parse_dont_validate`]: `#[repr(transparent)]` zero-cost newtypes
//!    with boundary `try_new(raw) -> Result<Self, DomainError>` and
//!    `const fn get(self)`.
//! 3. [`emit_typestate_machine`]: zero-size `PhantomData<S>` compile-time
//!    typestate machines with sealed state markers and `step_in_place`.
//! 4. [`emit_dispatch_synth`]: closed static-monomorphized `enum` dispatch by
//!    default, with controlled `port` trait adapters only for open plugin ports.
//! 5. [`emit_semver_evolution_guard`]: `#[non_exhaustive]` structs, controlled
//!    constructors, getter accessors, and `GFCBOR1` tombstone assertions.
//! 6. [`emit_macro_skeletons`]: zero-runtime-cost `core::fmt::Display` and
//!    `core::error::Error` skeletons with zero proc-macros.
//!
//! Strictly adheres to Gift's `#![forbid(unsafe_code)]`, zero-external-crate,
//! deterministic `BTreeMap`/`BTreeSet`, and zero-`#[allow(...)]` standards.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::UpqModule;
use gift_ir::upq::ZoneTag;

/// Strict and reserved Rust 2024 keywords (including `gen`).
const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

// ============================================================================
// Identifier & Literal Hygiene Helpers
// ============================================================================

/// Returns `true` if `ident` is a strict or reserved Rust 2024 keyword.
#[must_use]
fn is_rust_keyword(ident: &str) -> bool {
    RUST_2024_KEYWORDS.contains(&ident)
}

/// Sanitizes an arbitrary identifier into a valid ASCII Rust snake/value identifier.
#[must_use]
fn sanitize_value_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    for (idx, ch) in raw.chars().enumerate() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            if idx == 0 && ch.is_ascii_digit() {
                out.push('_');
            }
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().all(|c| c == '_') {
        out.clear();
        out.push_str(fallback);
    }
    if is_rust_keyword(&out) {
        out.push_str("_ident");
    }
    out
}

/// Sanitizes an arbitrary identifier into a valid ASCII Rust type/variant identifier.
#[must_use]
fn sanitize_type_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 2);
    let mut capitalize_next = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() {
                if ch.is_ascii_digit() {
                    out.push('T');
                    out.push(ch);
                } else {
                    out.push(ch.to_ascii_uppercase());
                }
            } else if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if is_rust_keyword(&out) {
        out.push_str("Type");
    }
    out
}

/// Converts a CamelCase or raw identifier into a valid Rust 2024 `snake_case` identifier.
#[must_use]
fn to_snake_case(raw: &str, fallback: &str) -> String {
    let mut out = String::with_capacity(raw.len() + 4);
    let mut prev_is_lower_or_digit = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if ch.is_ascii_uppercase() {
                if prev_is_lower_or_digit && !out.ends_with('_') {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
                prev_is_lower_or_digit = false;
            } else {
                out.push(ch);
                prev_is_lower_or_digit = true;
            }
        } else if !out.is_empty() && !out.ends_with('_') {
            out.push('_');
            prev_is_lower_or_digit = false;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    sanitize_value_ident(&out, fallback)
}

/// Escapes a string for safe inclusion inside a Rust double-quoted string literal.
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

/// Returns `true` if a function name denotes an internal helper whose visibility
/// should be tightened to `pub(crate)`.
#[must_use]
fn is_internal_helper_name(name: &str) -> bool {
    name.starts_with('_')
        || name.starts_with("helper_")
        || name.starts_with("internal_")
        || name.starts_with("priv_")
}

// ============================================================================
// Engine 1: Topology Planner (`topology_planner.rs`)
// ============================================================================

/// Synthesized Rust visibility level for a planned module symbol.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SymbolVisibility {
    /// Exported outside the crate through the thin `mod.rs` facade.
    Pub,
    /// Tightened to crate-internal visibility for internal helpers.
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
///
/// Dependencies are permitted strictly from higher-rank layers to lower-rank
/// layers (`PolyShared < ZoneACore < ZoneBOrchestration < ZoneCFfiBoundary`),
/// guaranteeing an acyclic module DAG by construction.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum ArchLayer {
    /// Rank 0: zone-polymorphic shared pure helpers.
    PolyShared,
    /// Rank 1: Zone A deterministic zero-alloc core kernel.
    ZoneACore,
    /// Rank 2: Zone B effectful orchestration and persisted state machines.
    ZoneBOrchestration,
    /// Rank 3: Zone C external FFI and open plugin port boundary.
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
        match self {
            Self::PolyShared => "poly_shared",
            Self::ZoneACore => "zone_a_core",
            Self::ZoneBOrchestration => "zone_b_orchestration",
            Self::ZoneCFfiBoundary => "zone_c_ffi_boundary",
        }
    }

    /// Returns the strict topological rank (`0..=3`) of this layer.
    #[must_use]
    pub const fn rank(self) -> u8 {
        match self {
            Self::PolyShared => 0,
            Self::ZoneACore => 1,
            Self::ZoneBOrchestration => 2,
            Self::ZoneCFfiBoundary => 3,
        }
    }
}

/// Planned symbol placement and visibility decision within a submodule.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PlannedSymbol {
    /// Canonical `fn_def_id` from [`UpqModule`].
    pub fn_def_id: u64,
    /// Sanitized Rust function identifier.
    pub name: String,
    /// Assigned architectural layer.
    pub layer: ArchLayer,
    /// Tightened visibility (`pub` vs `pub(crate)`).
    pub visibility: SymbolVisibility,
    /// Whether this symbol is the module entry point.
    pub is_entry: bool,
}

/// Planned Rust submodule with strictly acyclic downward layer dependencies.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PlannedSubmodule {
    /// Canonical submodule identifier.
    pub name: String,
    /// Assigned architectural layer.
    pub layer: ArchLayer,
    /// Symbols placed in this submodule in deterministic order.
    pub symbols: Vec<PlannedSymbol>,
    /// Allowed lower-rank submodule dependencies (strictly acyclic).
    pub allowed_deps: Vec<String>,
}

/// Complete acyclic module topology plan and thin `mod.rs` facade output.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct TopologyPlan {
    /// Sanitized root module name.
    pub root_module: String,
    /// Ordered list of non-empty layer submodules (rank ascending).
    pub submodules: Vec<PlannedSubmodule>,
    /// Thin `mod.rs` public re-export items (`pub use <submod>::<sym>;`).
    pub public_exports: Vec<String>,
    /// Qualified names of internal helpers tightened to `pub(crate)`.
    pub internal_helpers: Vec<String>,
    /// Verified acyclicity flag over the planned submodule DAG.
    pub is_acyclic: bool,
    /// Synthesized thin `mod.rs` facade source code.
    pub facade_mod_rs: String,
}

/// Engine 1 (`topology_planner.rs`): plans acyclic Zone A/B/C module layering,
/// thin `mod.rs` facade exports, and `pub(crate)` visibility tightening for
/// internal helpers.
#[must_use]
pub fn plan_module_topology(module: &UpqModule) -> TopologyPlan {
    let root_module = to_snake_case(&module.name, "gift_module");
    let mut by_layer: BTreeMap<ArchLayer, Vec<PlannedSymbol>> = BTreeMap::new();
    let mut internal_helpers = Vec::new();

    for sig in &module.fn_sigs {
        let layer = ArchLayer::from_zone(sig.zone);
        let is_entry = module.entry_fn_id == Some(sig.fn_def_id) || sig.name == "main";
        let visibility = if is_entry || sig.zone == ZoneTag::ZoneC {
            SymbolVisibility::Pub
        } else if is_internal_helper_name(&sig.name)
            || (module.entry_fn_id.is_some() && sig.zone == ZoneTag::PolyZone)
        {
            SymbolVisibility::PubCrate
        } else {
            SymbolVisibility::Pub
        };

        let sanitized_name = sanitize_value_ident(&sig.name, "fn_item");
        if visibility == SymbolVisibility::PubCrate {
            internal_helpers.push(format!("{}::{sanitized_name}", layer.module_name()));
        }

        by_layer.entry(layer).or_default().push(PlannedSymbol {
            fn_def_id: sig.fn_def_id,
            name: sanitized_name,
            layer,
            visibility,
            is_entry,
        });
    }

    let mut submodules = Vec::with_capacity(by_layer.len());
    let mut present_layers: Vec<ArchLayer> = Vec::with_capacity(by_layer.len());

    for (layer, mut symbols) in by_layer {
        symbols.sort_by(|a, b| a.fn_def_id.cmp(&b.fn_def_id).then_with(|| a.name.cmp(&b.name)));
        let allowed_deps: Vec<String> = present_layers
            .iter()
            .filter(|prev| prev.rank() < layer.rank())
            .map(|prev| String::from(prev.module_name()))
            .collect();
        present_layers.push(layer);
        submodules.push(PlannedSubmodule {
            name: String::from(layer.module_name()),
            layer,
            symbols,
            allowed_deps,
        });
    }

    // Verify strict topological rank ordering across all planned dependency edges.
    let rank_by_name: BTreeMap<&str, u8> = submodules
        .iter()
        .map(|sub| (sub.name.as_str(), sub.layer.rank()))
        .collect();
    let is_acyclic = submodules.iter().all(|sub| {
        sub.allowed_deps.iter().all(|dep| {
            rank_by_name
                .get(dep.as_str())
                .is_some_and(|&dep_rank| dep_rank < sub.layer.rank())
        })
    });

    let mut public_exports = Vec::new();
    let mut facade_mod_rs = String::new();
    let _ = writeln!(facade_mod_rs, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        facade_mod_rs,
        "//! Thin acyclic facade for module `{root_module}`."
    );
    let _ = writeln!(facade_mod_rs);

    for sub in &submodules {
        let has_public_symbol = sub
            .symbols
            .iter()
            .any(|sym| sym.visibility == SymbolVisibility::Pub);
        let mod_vis = if has_public_symbol {
            "pub"
        } else {
            "pub(crate)"
        };
        let _ = writeln!(facade_mod_rs, "{mod_vis} mod {};", sub.name);
    }

    if !submodules.is_empty() {
        let _ = writeln!(facade_mod_rs);
    }

    for sub in &submodules {
        for sym in &sub.symbols {
            if sym.visibility == SymbolVisibility::Pub {
                let reexport = format!("pub use {}::{};", sub.name, sym.name);
                let _ = writeln!(facade_mod_rs, "{reexport}");
                public_exports.push(reexport);
            }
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

// ============================================================================
// Engine 2: Parse-Don't-Validate Newtype Synthesizer (`parse_dont_validate.rs`)
// ============================================================================

/// Engine 2 (`parse_dont_validate.rs`): synthesizes a `#[repr(transparent)]`
/// zero-cost newtype with boundary `try_new(raw) -> Result<Self, DomainError>`
/// and `const fn get(self)`.
#[must_use]
pub fn emit_parse_dont_validate(
    unit_name: &str,
    inner_ty: &str,
    min: Option<i128>,
    max: Option<i128>,
) -> String {
    let ty_ident = sanitize_type_ident(unit_name, "DomainUnit");
    let inner = inner_ty.trim();
    let inner = if inner.is_empty() { "i64" } else { inner };

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Parse-don't-validate zero-cost newtype for `{ty_ident}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Explicit boundary validation error preserving failure visibility (`HIR-07`)."
    );
    let _ = writeln!(
        out,
        "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]"
    );
    let _ = writeln!(out, "pub enum DomainError {{");
    let _ = writeln!(out, "    /// Raw value fell below the inclusive lower bound.");
    let _ = writeln!(out, "    BelowMin {{ min: i128 }},");
    let _ = writeln!(out, "    /// Raw value exceeded the inclusive upper bound.");
    let _ = writeln!(out, "    AboveMax {{ max: i128 }},");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for DomainError {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    let _ = writeln!(out, "        match *self {{");
    let _ = writeln!(
        out,
        "            Self::BelowMin {{ min }} => write!(f, \"value below minimum bound {{min}}\"),"
    );
    let _ = writeln!(
        out,
        "            Self::AboveMax {{ max }} => write!(f, \"value above maximum bound {{max}}\"),"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::error::Error for DomainError {{}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Zero-cost validated domain newtype wrapping `{inner}`."
    );
    let _ = writeln!(out, "#[repr(transparent)]");
    let _ = writeln!(
        out,
        "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]"
    );
    let _ = writeln!(out, "pub struct {ty_ident}({inner});");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {ty_ident} {{");
    let _ = writeln!(
        out,
        "    /// Validates `raw` once at the boundary and constructs a `{ty_ident}`."
    );
    let _ = writeln!(
        out,
        "    pub const fn try_new(raw: {inner}) -> Result<Self, DomainError> {{"
    );
    if let Some(lo) = min {
        let _ = writeln!(out, "        if raw < {lo} {{");
        let _ = writeln!(out, "            return Err(DomainError::BelowMin {{ min: {lo} }});");
        let _ = writeln!(out, "        }}");
    }
    if let Some(hi) = max {
        let _ = writeln!(out, "        if raw > {hi} {{");
        let _ = writeln!(out, "            return Err(DomainError::AboveMax {{ max: {hi} }});");
        let _ = writeln!(out, "        }}");
    }
    let _ = writeln!(out, "        Ok(Self(raw))");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Returns the validated underlying `{inner}` value.");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn get(self) -> {inner} {{");
    let _ = writeln!(out, "        self.0");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    out
}

// ============================================================================
// Engine 3: Compile-Time Typestate Machine Synthesizer (`typestate_synth.rs`)
// ============================================================================

/// Engine 3 (`typestate_synth.rs`): synthesizes zero-size `PhantomData<S>`
/// compile-time typestate structs, sealed state markers, and `step_in_place`
/// so illegal state transitions are statically unrepresentable.
#[must_use]
pub fn emit_typestate_machine(
    machine_name: &str,
    states: &[&str],
    transitions: &[(&str, &str, &str)],
) -> String {
    let machine_ty = sanitize_type_ident(machine_name, "StateMachine");
    let state_trait = format!("{machine_ty}State");
    let transition_trait = format!("{machine_ty}Transition");

    let mut unique_states: Vec<String> = Vec::new();
    let mut seen_states: BTreeSet<String> = BTreeSet::new();
    let raw_state_set: BTreeSet<&str> = states.iter().copied().collect();

    for &raw_state in states {
        let sanitized = sanitize_type_ident(raw_state, "State");
        if seen_states.insert(sanitized.clone()) {
            unique_states.push(sanitized);
        }
    }

    // Resolve each transition tuple cleanly whether supplied as
    // `(from, event, to)` or `(from, to, event)`.
    let mut resolved_transitions: Vec<(String, String, String)> = Vec::new();
    let mut valid_edges: BTreeSet<(String, String)> = BTreeSet::new();

    for &(a, b, c) in transitions {
        let (raw_from, raw_event, raw_to) =
            if raw_state_set.contains(b) && !raw_state_set.contains(c) {
                (a, c, b)
            } else {
                (a, b, c)
            };
        let from_ty = sanitize_type_ident(raw_from, "FromState");
        let to_ty = sanitize_type_ident(raw_to, "ToState");
        let event_fn = to_snake_case(raw_event, "advance");

        if seen_states.insert(from_ty.clone()) {
            unique_states.push(from_ty.clone());
        }
        if seen_states.insert(to_ty.clone()) {
            unique_states.push(to_ty.clone());
        }

        valid_edges.insert((from_ty.clone(), to_ty.clone()));
        resolved_transitions.push((from_ty, event_fn, to_ty));
    }

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Compile-time typestate machine `{machine_ty}` with sealed state markers."
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "use core::marker::PhantomData;");
    let _ = writeln!(out);
    let _ = writeln!(out, "mod sealed {{");
    let _ = writeln!(out, "    pub trait Sealed {{}}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Sealed state marker trait for `{machine_ty}`."
    );
    let _ = writeln!(out, "pub trait {state_trait}: sealed::Sealed {{}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Sealed compile-time witness permitting transition `Self -> Next`."
    );
    let _ = writeln!(
        out,
        "pub trait {transition_trait}<Next: {state_trait}>: {state_trait} {{}}"
    );
    let _ = writeln!(out);

    for state_ty in &unique_states {
        let _ = writeln!(out, "/// Zero-size state marker `{state_ty}`.");
        let _ = writeln!(
            out,
            "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]"
        );
        let _ = writeln!(out, "pub struct {state_ty};");
        let _ = writeln!(out, "impl sealed::Sealed for {state_ty} {{}}");
        let _ = writeln!(out, "impl {state_trait} for {state_ty} {{}}");
        let _ = writeln!(out);
    }

    for (from_ty, to_ty) in &valid_edges {
        let _ = writeln!(out, "impl {transition_trait}<{to_ty}> for {from_ty} {{}}");
    }
    if !valid_edges.is_empty() {
        let _ = writeln!(out);
    }

    let _ = writeln!(
        out,
        "/// Zero-allocation typestate machine carrying zero-size `PhantomData<S>`."
    );
    let _ = writeln!(out, "#[derive(Debug, Eq, PartialEq)]");
    let _ = writeln!(out, "pub struct {machine_ty}<S: {state_trait}> {{");
    let _ = writeln!(out, "    payload: u64,");
    let _ = writeln!(out, "    _state: PhantomData<S>,");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    if let Some(initial_state) = unique_states.first() {
        let _ = writeln!(out, "impl {machine_ty}<{initial_state}> {{");
        let _ = writeln!(
            out,
            "    /// Initializes `{machine_ty}` in its canonical entry state `{initial_state}`."
        );
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    pub const fn new(payload: u64) -> Self {{");
        let _ = writeln!(out, "        Self {{");
        let _ = writeln!(out, "            payload,");
        let _ = writeln!(out, "            _state: PhantomData,");
        let _ = writeln!(out, "        }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "impl<S: {state_trait}> {machine_ty}<S> {{");
    let _ = writeln!(out, "    /// Reads the state machine payload.");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn payload(&self) -> u64 {{");
    let _ = writeln!(out, "        self.payload");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// In-place zero-allocation transition statically guarded by `{transition_trait}`."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    pub const fn step_in_place<Next>(self) -> {machine_ty}<Next>"
    );
    let _ = writeln!(out, "    where");
    let _ = writeln!(out, "        S: {transition_trait}<Next>,");
    let _ = writeln!(out, "        Next: {state_trait},");
    let _ = writeln!(out, "    {{");
    let _ = writeln!(out, "        {machine_ty} {{");
    let _ = writeln!(out, "            payload: self.payload,");
    let _ = writeln!(out, "            _state: PhantomData,");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    // Group named transitions by source state for clean idiomatic impl blocks.
    let mut transitions_by_from: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    for (from_ty, event_fn, to_ty) in resolved_transitions {
        transitions_by_from
            .entry(from_ty)
            .or_default()
            .push((event_fn, to_ty));
    }

    for (from_ty, edges) in transitions_by_from {
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {machine_ty}<{from_ty}> {{");
        let mut used_methods: BTreeSet<String> = BTreeSet::new();
        for (event_fn, to_ty) in edges {
            let method_name = if used_methods.insert(event_fn.clone()) {
                event_fn
            } else {
                let disambiguated = format!("{event_fn}_to_{}", to_snake_case(&to_ty, "next"));
                used_methods.insert(disambiguated.clone());
                disambiguated
            };
            let _ = writeln!(
                out,
                "    /// Transitions `{from_ty}` -> `{to_ty}` in place."
            );
            let _ = writeln!(out, "    #[must_use]");
            let _ = writeln!(
                out,
                "    pub const fn {method_name}(self) -> {machine_ty}<{to_ty}> {{"
            );
            let _ = writeln!(out, "        self.step_in_place::<{to_ty}>()");
            let _ = writeln!(out, "    }}");
        }
        let _ = writeln!(out, "}}");
    }

    out
}

// ============================================================================
// Engine 4: Static vs. Open-Port Dispatch Synthesizer (`dispatch_synth.rs`)
// ============================================================================

/// Engine 4 (`dispatch_synth.rs`): emits closed static-monomorphized `enum`
/// dispatch by default (zero virtual dispatch), and a controlled `port` trait
/// adapter shell ONLY when `is_open_plugin_port == true`.
#[must_use]
pub fn emit_dispatch_synth(
    enum_name: &str,
    variants: &[&str],
    is_open_plugin_port: bool,
) -> String {
    let enum_ty = sanitize_type_ident(enum_name, "DispatchKind");
    let mut unique_variants: Vec<String> = Vec::new();
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for &raw_variant in variants {
        let variant_ty = sanitize_type_ident(raw_variant, "Variant");
        if seen.insert(variant_ty.clone()) {
            unique_variants.push(variant_ty);
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Closed static-monomorphized dispatch enum `{enum_ty}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]"
    );
    let _ = writeln!(out, "pub enum {enum_ty} {{");
    for variant in &unique_variants {
        let _ = writeln!(out, "    {variant},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {enum_ty} {{");
    let _ = writeln!(
        out,
        "    /// Static monomorphized dispatch tag with zero vtable overhead."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn dispatch_id(self) -> u32 {{");
    let _ = writeln!(out, "        match self {{");
    for (idx, variant) in unique_variants.iter().enumerate() {
        let _ = writeln!(out, "            Self::{variant} => {idx},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
    let _ = writeln!(out, "    /// Static monomorphized variant label.");
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn variant_name(self) -> &'static str {{");
    let _ = writeln!(out, "        match self {{");
    for variant in &unique_variants {
        let _ = writeln!(out, "            Self::{variant} => \"{variant}\",");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");

    if is_open_plugin_port {
        let port_trait = format!("{enum_ty}Port");
        let adapter_ty = format!("{enum_ty}PortAdapter");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "/// Explicitly gated Zone C open plugin port contract (`HIR-08`/`HIR-09`)."
        );
        let _ = writeln!(out, "pub trait {port_trait} {{");
        let _ = writeln!(out, "    /// Returns the stable numeric port dispatch identifier.");
        let _ = writeln!(out, "    fn port_id(&self) -> u32;");
        let _ = writeln!(out, "    /// Returns the stable symbolic port name.");
        let _ = writeln!(out, "    fn port_name(&self) -> &'static str;");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl {port_trait} for {enum_ty} {{");
        let _ = writeln!(out, "    fn port_id(&self) -> u32 {{");
        let _ = writeln!(out, "        self.dispatch_id()");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    fn port_name(&self) -> &'static str {{");
        let _ = writeln!(out, "        self.variant_name()");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "/// Controlled boundary adapter shell for open plugin implementations."
        );
        let _ = writeln!(out, "pub struct {adapter_ty}<'a> {{");
        let _ = writeln!(out, "    inner: &'a dyn {port_trait},");
        let _ = writeln!(out, "}}");
        let _ = writeln!(out);
        let _ = writeln!(out, "impl<'a> {adapter_ty}<'a> {{");
        let _ = writeln!(out, "    /// Wraps an open plugin port implementation.");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(
            out,
            "    pub const fn new(inner: &'a dyn {port_trait}) -> Self {{"
        );
        let _ = writeln!(out, "        Self {{ inner }}");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    /// Forwards dispatch identifier lookup through the port.");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    pub fn dispatch_id(&self) -> u32 {{");
        let _ = writeln!(out, "        self.inner.port_id()");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out);
        let _ = writeln!(out, "    /// Forwards symbolic name lookup through the port.");
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(out, "    pub fn port_name(&self) -> &'static str {{");
        let _ = writeln!(out, "        self.inner.port_name()");
        let _ = writeln!(out, "    }}");
        let _ = writeln!(out, "}}");
    }

    out
}

// ============================================================================
// Engine 5: SemVer & GFCBOR1 Evolution Guard (`semver_evolution.rs`)
// ============================================================================

/// Engine 5 (`semver_evolution.rs`): emits `#[non_exhaustive]`, controlled
/// constructors, getter accessors, and `GFCBOR1` tombstone assertions
/// (`const TOMBSTONE_TAGS: &[u32]`).
#[must_use]
pub fn emit_semver_evolution_guard(
    type_name: &str,
    fields: &[(&str, &str, u32)],
    tombstones: &[u32],
) -> String {
    let ty_ident = sanitize_type_ident(type_name, "VersionedRecord");

    let mut sanitized_fields: Vec<(String, String, u32)> = Vec::with_capacity(fields.len());
    let mut seen_fields: BTreeSet<String> = BTreeSet::new();
    for &(raw_name, raw_ty, cbor_tag) in fields {
        let mut field_ident = to_snake_case(raw_name, "field");
        if !seen_fields.insert(field_ident.clone()) {
            field_ident = format!("{field_ident}_{cbor_tag}");
            seen_fields.insert(field_ident.clone());
        }
        let ty_str = raw_ty.trim();
        let ty_str = if ty_str.is_empty() { "u64" } else { ty_str };
        sanitized_fields.push((field_ident, String::from(ty_str), cbor_tag));
    }

    let sorted_tombstones: BTreeSet<u32> = tombstones.iter().copied().collect();

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! SemVer-hardened `GFCBOR1` evolution guard for `{ty_ident}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Backward-compatible `GFCBOR1` record guarded against breaking field additions."
    );
    let _ = writeln!(out, "#[non_exhaustive]");
    let _ = writeln!(out, "#[derive(Debug, Clone, Eq, PartialEq)]");
    let _ = writeln!(out, "pub struct {ty_ident} {{");
    for (field_ident, field_ty, cbor_tag) in &sanitized_fields {
        let _ = writeln!(out, "    /// `GFCBOR1` field tag `{cbor_tag}`.");
        let _ = writeln!(out, "    {field_ident}: {field_ty},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {ty_ident} {{");
    let _ = writeln!(out, "    /// `GFCBOR1` schema protocol version.");
    let _ = writeln!(out, "    pub const GFCBOR1_SCHEMA_VERSION: u32 = 1;");
    let _ = writeln!(out);

    let active_tags_csv: Vec<String> = sanitized_fields
        .iter()
        .map(|(_, _, tag)| tag.to_string())
        .collect();
    let _ = writeln!(out, "    /// Active `GFCBOR1` field tags in declaration order.");
    let _ = writeln!(
        out,
        "    pub const ACTIVE_FIELD_TAGS: &[u32] = &[{}];",
        active_tags_csv.join(", ")
    );
    let _ = writeln!(out);

    let tombstone_tags_csv: Vec<String> = sorted_tombstones
        .iter()
        .map(u32::to_string)
        .collect();
    let _ = writeln!(
        out,
        "    /// Permanently retired `GFCBOR1` field tags forbidden from reuse."
    );
    let _ = writeln!(
        out,
        "    pub const TOMBSTONE_TAGS: &[u32] = &[{}];",
        tombstone_tags_csv.join(", ")
    );
    let _ = writeln!(out);

    // Controlled constructor.
    let params_csv: Vec<String> = sanitized_fields
        .iter()
        .map(|(name, ty, _)| format!("{name}: {ty}"))
        .collect();
    let _ = writeln!(
        out,
        "    /// Controlled constructor preserving `#[non_exhaustive]` SemVer evolution."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    pub const fn new({}) -> Self {{",
        params_csv.join(", ")
    );
    let _ = writeln!(out, "        Self {{");
    for (field_ident, _, _) in &sanitized_fields {
        let _ = writeln!(out, "            {field_ident},");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");

    // Getter accessors.
    for (field_ident, field_ty, cbor_tag) in &sanitized_fields {
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "    /// Read-only accessor for `{field_ident}` (`GFCBOR1` tag `{cbor_tag}`)."
        );
        let _ = writeln!(out, "    #[must_use]");
        let _ = writeln!(
            out,
            "    pub const fn {field_ident}(&self) -> &{field_ty} {{"
        );
        let _ = writeln!(out, "        &self.{field_ident}");
        let _ = writeln!(out, "    }}");
    }

    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Returns `true` if `tag` is permanently retired in `TOMBSTONE_TAGS`."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn is_tombstone_tag(tag: u32) -> bool {{");
    let _ = writeln!(out, "        let mut idx = 0;");
    let _ = writeln!(out, "        while idx < Self::TOMBSTONE_TAGS.len() {{");
    let _ = writeln!(out, "            if Self::TOMBSTONE_TAGS[idx] == tag {{");
    let _ = writeln!(out, "                return true;");
    let _ = writeln!(out, "            }}");
    let _ = writeln!(out, "            idx += 1;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        false");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Compile-time GFCBOR1 tombstone & duplicate-tag assertion.
    let _ = writeln!(
        out,
        "const _: () = {{"
    );
    let _ = writeln!(out, "    let mut i = 0;");
    let _ = writeln!(out, "    while i < {ty_ident}::ACTIVE_FIELD_TAGS.len() {{");
    let _ = writeln!(out, "        let tag = {ty_ident}::ACTIVE_FIELD_TAGS[i];");
    let _ = writeln!(out, "        let mut j = 0;");
    let _ = writeln!(out, "        while j < {ty_ident}::TOMBSTONE_TAGS.len() {{");
    let _ = writeln!(
        out,
        "            assert!(tag != {ty_ident}::TOMBSTONE_TAGS[j], \"GFCBOR1 active tag collides with tombstone\");"
    );
    let _ = writeln!(out, "            j += 1;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        let mut k = i + 1;");
    let _ = writeln!(out, "        while k < {ty_ident}::ACTIVE_FIELD_TAGS.len() {{");
    let _ = writeln!(
        out,
        "            assert!(tag != {ty_ident}::ACTIVE_FIELD_TAGS[k], \"GFCBOR1 duplicate active field tag\");"
    );
    let _ = writeln!(out, "            k += 1;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        i += 1;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}};");

    out
}

// ============================================================================
// Engine 6: Zero-Proc-Macro Display & Error Skeletons (`macro_skeletons.rs`)
// ============================================================================

/// Engine 6 (`macro_skeletons.rs`): emits zero-runtime-cost
/// `core::fmt::Display` and `core::error::Error` skeletons with zero
/// proc-macros and zero `#[allow(...)]`.
#[must_use]
pub fn emit_macro_skeletons(type_name: &str, error_variants: &[(&str, &str)]) -> String {
    let ty_ident = sanitize_type_ident(type_name, "AppError");
    let mut unique_variants: Vec<(String, String)> = Vec::with_capacity(error_variants.len());
    let mut seen: BTreeSet<String> = BTreeSet::new();

    for &(raw_variant, raw_msg) in error_variants {
        let variant_ty = sanitize_type_ident(raw_variant, "Variant");
        if seen.insert(variant_ty.clone()) {
            unique_variants.push((variant_ty, escape_rust_str(raw_msg)));
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Zero-proc-macro `Display` and `Error` skeleton for `{ty_ident}`."
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]"
    );
    let _ = writeln!(out, "pub enum {ty_ident} {{");
    for (variant, _) in &unique_variants {
        let _ = writeln!(out, "    {variant},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl {ty_ident} {{");
    let _ = writeln!(
        out,
        "    /// Returns the static zero-allocation diagnostic message."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn message(self) -> &'static str {{");
    let _ = writeln!(out, "        match self {{");
    for (variant, escaped_msg) in &unique_variants {
        let _ = writeln!(out, "            Self::{variant} => \"{escaped_msg}\",");
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for {ty_ident} {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    let _ = writeln!(out, "        f.write_str(self.message())");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::error::Error for {ty_ident} {{}}");

    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use gift_ir::module::{IrFnSig, TY_I64, TY_UNIT, UpqModule};
    use gift_ir::upq::{UnwindTier, ZoneTag};

    use super::{
        ArchLayer, SymbolVisibility, emit_dispatch_synth, emit_macro_skeletons,
        emit_parse_dont_validate, emit_semver_evolution_guard, emit_typestate_machine,
        plan_module_topology,
    };

    /// Verifies that synthesized Rust 2024 source has balanced `()`, `[]`, `{}`
    /// delimiters (respecting string literals and line comments), starts with
    /// `#![forbid(unsafe_code)]`, has zero `#[allow(`, zero `#![allow(`, zero
    /// `unsafe` blocks/items, and optionally zero `dyn ` occurrences.
    fn assert_rust0_hygiene(src: &str, forbid_dyn: bool) {
        assert!(
            src.starts_with("#![forbid(unsafe_code)]"),
            "missing #![forbid(unsafe_code)] header:\n{src}"
        );
        assert!(
            !src.contains("#[allow(") && !src.contains("#![allow("),
            "unexpected allow attribute in synthesized source:\n{src}"
        );
        assert!(
            !src.contains("unsafe {")
                && !src.contains("unsafe fn")
                && !src.contains("unsafe impl")
                && !src.contains("unsafe trait"),
            "unexpected unsafe construct in synthesized source:\n{src}"
        );
        if forbid_dyn {
            assert!(
                !src.contains("dyn "),
                "unexpected dynamic dispatch in closed synthesized source:\n{src}"
            );
        }

        let mut stack: Vec<char> = Vec::new();
        for line in src.lines() {
            let trimmed = line.trim_start();
            if trimmed.starts_with("//") {
                continue;
            }
            let mut in_string = false;
            let mut escaped = false;
            let mut chars = line.chars().peekable();
            while let Some(ch) = chars.next() {
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if ch == '\\' {
                        escaped = true;
                    } else if ch == '"' {
                        in_string = false;
                    }
                    continue;
                }
                if ch == '/' && chars.peek() == Some(&'/') {
                    break;
                }
                match ch {
                    '"' => in_string = true,
                    '(' | '[' | '{' => stack.push(ch),
                    ')' => assert_eq!(stack.pop(), Some('('), "unmatched `)` in:\n{src}"),
                    ']' => assert_eq!(stack.pop(), Some('['), "unmatched `]` in:\n{src}"),
                    '}' => assert_eq!(stack.pop(), Some('{'), "unmatched `}}` in:\n{src}"),
                    _ => {}
                }
            }
            assert!(!in_string, "unterminated string literal in:\n{src}");
        }
        assert!(
            stack.is_empty(),
            "unclosed delimiters {stack:?} in:\n{src}"
        );
    }

    fn make_sig(id: u64, name: &str, zone: ZoneTag) -> IrFnSig {
        IrFnSig {
            fn_def_id: id,
            name: String::from(name),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: if name == "main" { TY_UNIT } else { TY_I64 },
            zone,
            forbid_cow_clone: zone == ZoneTag::ZoneA,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    #[test]
    fn test_plan_module_topology_acyclic_zones_and_visibility() {
        let mut module = UpqModule::new("OrderLedger");
        module.entry_fn_id = Some(2);
        module.fn_sigs.push(make_sig(4, "ffi_export_order", ZoneTag::ZoneC));
        module.fn_sigs.push(make_sig(2, "main", ZoneTag::ZoneB));
        module.fn_sigs.push(make_sig(1, "compute_fee", ZoneTag::ZoneA));
        module.fn_sigs.push(make_sig(3, "_helper_round", ZoneTag::ZoneA));
        module.fn_sigs.push(make_sig(5, "shared_hash", ZoneTag::PolyZone));

        let plan = plan_module_topology(&module);
        assert_eq!(plan.root_module, "order_ledger");
        assert!(plan.is_acyclic);
        assert_eq!(plan.submodules.len(), 4);

        // Layers must be ordered strictly by ascending topological rank.
        assert_eq!(plan.submodules[0].layer, ArchLayer::PolyShared);
        assert_eq!(plan.submodules[1].layer, ArchLayer::ZoneACore);
        assert_eq!(plan.submodules[2].layer, ArchLayer::ZoneBOrchestration);
        assert_eq!(plan.submodules[3].layer, ArchLayer::ZoneCFfiBoundary);

        // Lower layers cannot depend on higher layers.
        assert!(plan.submodules[0].allowed_deps.is_empty());
        assert_eq!(plan.submodules[1].allowed_deps, vec!["poly_shared"]);
        assert_eq!(
            plan.submodules[2].allowed_deps,
            vec!["poly_shared", "zone_a_core"]
        );
        assert_eq!(
            plan.submodules[3].allowed_deps,
            vec!["poly_shared", "zone_a_core", "zone_b_orchestration"]
        );

        // Internal helpers are tightened to pub(crate) and excluded from public facade exports.
        assert!(
            plan.internal_helpers
                .contains(&String::from("zone_a_core::_helper_round"))
        );
        assert!(
            plan.internal_helpers
                .contains(&String::from("poly_shared::shared_hash"))
        );
        assert!(
            plan.public_exports
                .contains(&String::from("pub use zone_a_core::compute_fee;"))
        );
        assert!(
            plan.public_exports
                .contains(&String::from("pub use zone_b_orchestration::main;"))
        );
        assert!(
            plan.public_exports
                .contains(&String::from("pub use zone_c_ffi_boundary::ffi_export_order;"))
        );
        assert!(!plan.facade_mod_rs.contains("pub use zone_a_core::_helper_round;"));
        assert!(plan.facade_mod_rs.contains("pub(crate) mod poly_shared;"));

        let helper_sym = plan.submodules[1]
            .symbols
            .iter()
            .find(|s| s.name == "_helper_round")
            .expect("helper symbol present");
        assert_eq!(helper_sym.visibility, SymbolVisibility::PubCrate);
        assert_eq!(helper_sym.visibility.as_rust_keyword(), "pub(crate)");

        assert_rust0_hygiene(&plan.facade_mod_rs, true);
    }

    #[test]
    fn test_emit_parse_dont_validate_bounded_and_unbounded() {
        let bounded = emit_parse_dont_validate("TcpPort", "u16", Some(1), Some(65_535));
        assert_rust0_hygiene(&bounded, true);
        assert!(bounded.contains("#[repr(transparent)]"));
        assert!(bounded.contains("pub struct TcpPort(u16);"));
        assert!(bounded.contains("pub const fn try_new(raw: u16) -> Result<Self, DomainError>"));
        assert!(bounded.contains("if raw < 1"));
        assert!(bounded.contains("if raw > 65535"));
        assert!(bounded.contains("pub const fn get(self) -> u16"));
        assert!(bounded.contains("impl core::fmt::Display for DomainError"));
        assert!(bounded.contains("impl core::error::Error for DomainError {}"));

        let unbounded = emit_parse_dont_validate("OpaqueHandle", "u64", None, None);
        assert_rust0_hygiene(&unbounded, true);
        assert!(unbounded.contains("pub struct OpaqueHandle(u64);"));
        assert!(!unbounded.contains("if raw <"));
        assert!(!unbounded.contains("if raw >"));
    }

    #[test]
    fn test_emit_typestate_machine_sealed_and_step_in_place() {
        let code = emit_typestate_machine(
            "PaymentFlow",
            &["Draft", "Authorized", "Captured"],
            &[
                ("Draft", "authorize", "Authorized"),
                ("Authorized", "capture", "Captured"),
            ],
        );
        assert_rust0_hygiene(&code, true);
        assert!(code.contains("use core::marker::PhantomData;"));
        assert!(code.contains("mod sealed {"));
        assert!(code.contains("pub trait PaymentFlowState: sealed::Sealed {}"));
        assert!(code.contains("pub struct Draft;"));
        assert!(code.contains("pub struct Authorized;"));
        assert!(code.contains("pub struct Captured;"));
        assert!(code.contains("impl PaymentFlowTransition<Authorized> for Draft {}"));
        assert!(code.contains("impl PaymentFlowTransition<Captured> for Authorized {}"));
        assert!(!code.contains("impl PaymentFlowTransition<Captured> for Draft {}"));
        assert!(code.contains("_state: PhantomData<S>,"));
        assert!(code.contains("pub const fn step_in_place<Next>(self) -> PaymentFlow<Next>"));
        assert!(code.contains("pub const fn authorize(self) -> PaymentFlow<Authorized>"));
        assert!(code.contains("pub const fn capture(self) -> PaymentFlow<Captured>"));

        // Also verify `(from, to, event)` argument order auto-detection.
        let alt = emit_typestate_machine(
            "Lease",
            &["Open", "Closed"],
            &[("Open", "Closed", "close_lease")],
        );
        assert_rust0_hygiene(&alt, true);
        assert!(alt.contains("impl LeaseTransition<Closed> for Open {}"));
        assert!(alt.contains("pub const fn close_lease(self) -> Lease<Closed>"));
    }

    #[test]
    fn test_emit_dispatch_synth_closed_vs_open_port() {
        let closed = emit_dispatch_synth("CodecStrategy", &["Json", "Cbor", "Binary"], false);
        assert_rust0_hygiene(&closed, true);
        assert!(closed.contains("pub enum CodecStrategy {"));
        assert!(closed.contains("Self::Json => 0,"));
        assert!(closed.contains("Self::Cbor => 1,"));
        assert!(closed.contains("Self::Binary => 2,"));
        assert!(!closed.contains("CodecStrategyPort"));
        assert!(!closed.contains("PortAdapter"));

        let open = emit_dispatch_synth("CodecStrategy", &["Json", "Cbor"], true);
        assert_rust0_hygiene(&open, false);
        assert!(open.contains("pub trait CodecStrategyPort {"));
        assert!(open.contains("pub struct CodecStrategyPortAdapter<'a> {"));
        assert!(open.contains("inner: &'a dyn CodecStrategyPort,"));
        assert!(open.contains("impl CodecStrategyPort for CodecStrategy {"));
    }

    #[test]
    fn test_emit_semver_evolution_guard_non_exhaustive_and_tombstones() {
        let code = emit_semver_evolution_guard(
            "AccountSnapshot",
            &[("account_id", "u64", 1), ("balance_cents", "i64", 3)],
            &[2, 7],
        );
        assert_rust0_hygiene(&code, true);
        assert!(code.contains("#[non_exhaustive]"));
        assert!(code.contains("pub struct AccountSnapshot {"));
        assert!(!code.contains("pub account_id:"));
        assert!(code.contains("pub const ACTIVE_FIELD_TAGS: &[u32] = &[1, 3];"));
        assert!(code.contains("pub const TOMBSTONE_TAGS: &[u32] = &[2, 7];"));
        assert!(code.contains("pub const fn new(account_id: u64, balance_cents: i64) -> Self"));
        assert!(code.contains("pub const fn account_id(&self) -> &u64"));
        assert!(code.contains("pub const fn balance_cents(&self) -> &i64"));
        assert!(code.contains("pub const fn is_tombstone_tag(tag: u32) -> bool"));
        assert!(code.contains("GFCBOR1 active tag collides with tombstone"));
    }

    #[test]
    fn test_emit_macro_skeletons_display_and_error() {
        let code = emit_macro_skeletons(
            "LedgerError",
            &[
                ("InvalidAmount", "amount must be \"positive\""),
                ("DuplicateEntry", "duplicate ledger entry"),
            ],
        );
        assert_rust0_hygiene(&code, true);
        assert!(code.contains("pub enum LedgerError {"));
        assert!(code.contains("Self::InvalidAmount => \"amount must be \\\"positive\\\"\","));
        assert!(code.contains("Self::DuplicateEntry => \"duplicate ledger entry\","));
        assert!(code.contains("impl core::fmt::Display for LedgerError {"));
        assert!(code.contains("impl core::error::Error for LedgerError {}"));
        assert!(!code.contains("macro_rules!"));
        assert!(!code.contains("proc_macro"));

        let empty = emit_macro_skeletons("NeverError", &[]);
        assert_rust0_hygiene(&empty, true);
        assert!(empty.contains("impl core::error::Error for NeverError {}"));
    }
}
