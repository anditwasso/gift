// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Unified Single-Spine Multi-File Semantic HIR (`SemanticProjectIR`).
//!
//! Lowers all `.gift` source files in a project into ONE canonical, strictly
//! deterministic typed semantic representation so verification, codegen,
//! deterministic simulation testing (DST), and all 24 engineering diagrams
//! derive from a single source of truth.
//!
//! Guarantees:
//! - Pure `std` only (zero external crate dependencies)
//! - `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` collections
//! - Zero floating-point types or operations
//! - Rust 2024 edition compliant

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

// ============================================================================
// Canonical Semantic HIR Types
// ============================================================================

/// Execution zone classification in the Gift 3-zone architecture.
///
/// Ordered by privilege lattice: `ZoneACoreM0 < ZoneBDistM2 < ZoneCHostAdapter`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HirZone {
    /// Pure, deterministic, zero-allocation core logic (`core_m0`).
    ZoneACoreM0,
    /// Distributed, durable, or effectful service logic (`dist_m2`).
    ZoneBDistM2,
    /// Host-adapter / FFI / external OS or I/O boundary (`host_adapter`).
    ZoneCHostAdapter,
}

impl HirZone {
    /// Canonical stable string representation of the zone.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::ZoneACoreM0 => "ZoneACoreM0",
            Self::ZoneBDistM2 => "ZoneBDistM2",
            Self::ZoneCHostAdapter => "ZoneCHostAdapter",
        }
    }

    /// Classify the highest-privilege execution zone required by an effect set.
    pub fn classify_effects(effects: &BTreeSet<String>) -> Self {
        if effects.is_empty() {
            return Self::ZoneACoreM0;
        }

        let mut zone = Self::ZoneACoreM0;
        for effect in effects {
            let eff_zone = classify_single_effect(effect);
            if eff_zone > zone {
                zone = eff_zone;
            }
        }
        zone
    }
}

impl fmt::Display for HirZone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Globally unique, deterministically assigned symbol identifier within a
/// [`SemanticProjectIR`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HirSymbolId(pub u32);

impl fmt::Display for HirSymbolId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sym#{}", self.0)
    }
}

/// Canonical typed semantic representation of a lowered Gift function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirFunction {
    pub id: HirSymbolId,
    pub module: String,
    pub name: String,
    pub zone: HirZone,
    pub effects: BTreeSet<String>,
    pub is_pure: bool,
    pub est_stack_bytes: u64,
    pub callees: Vec<String>,
}

/// Canonical typed semantic representation of a lowered Gift `design` state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HirDesign {
    pub id: HirSymbolId,
    pub module: String,
    pub name: String,
    pub states: Vec<(String, String)>,
    pub events: Vec<String>,
    pub invariants: Vec<String>,
}

/// Unified Single-Spine Multi-File Semantic HIR for an entire Gift project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticProjectIR {
    pub project_name: String,
    pub modules: BTreeSet<String>,
    pub functions: Vec<HirFunction>,
    pub designs: Vec<HirDesign>,
    pub cross_module_edges: BTreeSet<(String, String)>,
    pub canonical_digest: String,
}

impl SemanticProjectIR {
    /// Look up a lowered function by its canonical [`HirSymbolId`].
    pub fn function_by_id(&self, id: HirSymbolId) -> Option<&HirFunction> {
        self.functions.iter().find(|func| func.id == id)
    }

    /// Look up a lowered design state machine by its canonical [`HirSymbolId`].
    pub fn design_by_id(&self, id: HirSymbolId) -> Option<&HirDesign> {
        self.designs.iter().find(|design| design.id == id)
    }

    /// Return all functions belonging to `module` in canonical order.
    pub fn functions_in_module(&self, module: &str) -> Vec<&HirFunction> {
        self.functions
            .iter()
            .filter(|func| func.module == module)
            .collect()
    }

    /// Return all designs belonging to `module` in canonical order.
    pub fn designs_in_module(&self, module: &str) -> Vec<&HirDesign> {
        self.designs
            .iter()
            .filter(|design| design.module == module)
            .collect()
    }

    /// Return all functions classified into `zone` in canonical order.
    pub fn functions_in_zone(&self, zone: HirZone) -> Vec<&HirFunction> {
        self.functions
            .iter()
            .filter(|func| func.zone == zone)
            .collect()
    }

    /// Return all pure functions (`is_pure == true`) in canonical order.
    pub fn pure_functions(&self) -> Vec<&HirFunction> {
        self.functions.iter().filter(|func| func.is_pure).collect()
    }

    /// Return the maximum estimated stack frame size across all lowered functions.
    pub fn max_est_stack_bytes(&self) -> u64 {
        self.functions
            .iter()
            .map(|func| func.est_stack_bytes)
            .max()
            .unwrap_or(0)
    }

    /// Recompute the FNV-1a64 digest from all canonical fields and check it
    /// against `self.canonical_digest`.
    pub fn verify_canonical_digest(&self) -> bool {
        compute_canonical_digest(
            &self.project_name,
            &self.modules,
            &self.functions,
            &self.designs,
            &self.cross_module_edges,
        ) == self.canonical_digest
    }
}

// ============================================================================
// Public Entry Point
// ============================================================================

/// Deterministically lowers all `.gift` files in `files` into ONE canonical
/// [`SemanticProjectIR`] with a deterministic FNV-1a64 `canonical_digest`.
///
/// Non-`.gift` files (e.g., manifests or documentation) are ignored.
pub fn lower_to_semantic_hir(
    project_name: &str,
    files: &BTreeMap<String, String>,
) -> SemanticProjectIR {
    let mut modules = BTreeSet::new();
    let mut raw_functions: Vec<RawFunction> = Vec::new();
    let mut raw_designs: Vec<RawDesign> = Vec::new();
    let mut module_imports: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (path, source) in files {
        if !path.ends_with(".gift") {
            continue;
        }
        let parsed = parse_gift_file(path, source);
        modules.insert(parsed.module_name.clone());

        let import_entry = module_imports
            .entry(parsed.module_name.clone())
            .or_default();
        for imp in parsed.imports {
            import_entry.insert(imp);
        }

        raw_functions.extend(parsed.functions);
        raw_designs.extend(parsed.designs);
    }

    // Canonical sorting guarantees identical symbol IDs and digests regardless of
    // file path variations for identical module sets.
    raw_functions.sort_by(|a, b| {
        a.module
            .cmp(&b.module)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.effects.cmp(&b.effects))
            .then_with(|| a.callees.cmp(&b.callees))
    });

    raw_designs.sort_by(|a, b| {
        a.module
            .cmp(&b.module)
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.states.cmp(&b.states))
            .then_with(|| a.events.cmp(&b.events))
    });

    // Assign deterministic sequential HirSymbolIds across all functions then designs.
    let mut next_id: u32 = 1;
    let mut functions = Vec::with_capacity(raw_functions.len());
    for raw in raw_functions {
        let id = HirSymbolId(next_id);
        next_id = next_id.saturating_add(1);
        functions.push(HirFunction {
            id,
            module: raw.module,
            name: raw.name,
            zone: raw.zone,
            effects: raw.effects,
            is_pure: raw.is_pure,
            est_stack_bytes: raw.est_stack_bytes,
            callees: raw.callees,
        });
    }

    let mut designs = Vec::with_capacity(raw_designs.len());
    for raw in raw_designs {
        let id = HirSymbolId(next_id);
        next_id = next_id.saturating_add(1);
        designs.push(HirDesign {
            id,
            module: raw.module,
            name: raw.name,
            states: raw.states,
            events: raw.events,
            invariants: raw.invariants,
        });
    }

    let cross_module_edges = resolve_cross_module_edges(&modules, &module_imports, &functions);

    let canonical_digest = compute_canonical_digest(
        project_name,
        &modules,
        &functions,
        &designs,
        &cross_module_edges,
    );

    SemanticProjectIR {
        project_name: project_name.to_string(),
        modules,
        functions,
        designs,
        cross_module_edges,
        canonical_digest,
    }
}

// ============================================================================
// Zone & Purity Classification
// ============================================================================

fn normalize_effect_key(effect: &str) -> String {
    let leaf = effect.rsplit("::").next().unwrap_or(effect);
    let leaf = leaf.rsplit('.').next().unwrap_or(leaf);
    let base = leaf.split('<').next().unwrap_or(leaf);
    base.trim().to_ascii_lowercase()
}

fn is_pure_effect(effect: &str) -> bool {
    matches!(
        normalize_effect_key(effect).as_str(),
        "pure" | "core" | "core_m0" | "corem0" | "zone_a" | "zonea"
    )
}

fn classify_single_effect(effect: &str) -> HirZone {
    let key = normalize_effect_key(effect);
    if matches!(
        key.as_str(),
        "pure" | "core" | "core_m0" | "corem0" | "zone_a" | "zonea"
    ) {
        return HirZone::ZoneACoreM0;
    }

    if matches!(
        key.as_str(),
        "ffi"
            | "host"
            | "host_adapter"
            | "hostadapter"
            | "zone_c"
            | "zonec"
            | "fs"
            | "file"
            | "filesystem"
            | "os"
            | "sys"
            | "syscall"
            | "env"
            | "process"
            | "shell"
            | "extern"
            | "c_abi"
            | "cabi"
            | "socket"
            | "raw_io"
            | "rawio"
            | "io"
            | "stdio"
            | "console"
            | "http"
            | "sql"
            | "db"
            | "database"
            | "adapter"
            | "bridge"
    ) {
        return HirZone::ZoneCHostAdapter;
    }

    // All other effects (Clock, Rand, Consensus, Raft, Rpc, Net, Queue, Audit,
    // Log, Persist, Store, Lease, Actor, Workflow, domain effects, etc.) belong
    // to Zone B (`dist_m2`).
    HirZone::ZoneBDistM2
}

fn compute_is_pure(effects: &BTreeSet<String>, is_extern: bool) -> bool {
    if is_extern {
        return false;
    }
    effects.is_empty() || effects.iter().all(|eff| is_pure_effect(eff))
}

// ============================================================================
// Cross-Module Edge Resolution
// ============================================================================

fn resolve_cross_module_edges(
    modules: &BTreeSet<String>,
    module_imports: &BTreeMap<String, BTreeSet<String>>,
    functions: &[HirFunction],
) -> BTreeSet<(String, String)> {
    let mut edges = BTreeSet::new();

    // Map leaf module names (e.g. "ledger") -> full module paths (e.g. "app::ledger")
    let mut leaf_to_modules: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for m in modules {
        if let Some(leaf) = m.rsplit("::").next() {
            leaf_to_modules
                .entry(leaf.to_string())
                .or_default()
                .insert(m.clone());
        }
    }

    // Map function names -> modules defining them, and per-module defined function sets.
    let mut fn_to_modules: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut module_local_fns: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for func in functions {
        fn_to_modules
            .entry(func.name.clone())
            .or_default()
            .insert(func.module.clone());
        module_local_fns
            .entry(func.module.clone())
            .or_default()
            .insert(func.name.clone());
    }

    // 1. Explicit `use` imports between project modules.
    for (from_mod, imports) in module_imports {
        for imp in imports {
            if let Some(target) = resolve_module_target(imp, modules, &leaf_to_modules) {
                if target != *from_mod {
                    edges.insert((from_mod.clone(), target));
                }
            }
        }
    }

    // 2. Qualified and unqualified cross-module function calls.
    for func in functions {
        let local_fns = module_local_fns.get(&func.module);
        for callee in &func.callees {
            if let Some((prefix, _)) = callee.rsplit_once("::") {
                if let Some(target) = resolve_module_target(prefix, modules, &leaf_to_modules) {
                    if target != func.module {
                        edges.insert((func.module.clone(), target));
                    }
                }
            } else if let Some((prefix, _)) = callee.split_once('.') {
                if let Some(target) = resolve_module_target(prefix, modules, &leaf_to_modules) {
                    if target != func.module {
                        edges.insert((func.module.clone(), target));
                    }
                }
            } else {
                let defined_locally = local_fns.is_some_and(|set| set.contains(callee));
                if !defined_locally {
                    if let Some(owners) = fn_to_modules.get(callee) {
                        if owners.len() == 1 {
                            if let Some(owner) = owners.iter().next() {
                                if *owner != func.module {
                                    edges.insert((func.module.clone(), owner.clone()));
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    edges
}

fn resolve_module_target(
    raw_path: &str,
    modules: &BTreeSet<String>,
    leaf_to_modules: &BTreeMap<String, BTreeSet<String>>,
) -> Option<String> {
    let normalized = raw_path.replace('.', "::");
    let trimmed = normalized.trim_matches(':');
    if trimmed.is_empty() {
        return None;
    }

    // Exact match first.
    if modules.contains(trimmed) {
        return Some(trimmed.to_string());
    }

    // Progressively strip trailing symbol segments (e.g. `app::ledger::transfer` -> `app::ledger`).
    let mut current = trimmed;
    while let Some((prefix, _)) = current.rsplit_once("::") {
        if modules.contains(prefix) {
            return Some(prefix.to_string());
        }
        current = prefix;
    }

    // Fall back to unique leaf match on the prefix segments (handles `use ledger::transfer`
    // when the module is declared as `module app::ledger`).
    let first_seg = trimmed.split("::").next().unwrap_or(trimmed);
    if let Some(candidates) = leaf_to_modules.get(first_seg) {
        if candidates.len() == 1 {
            return candidates.iter().next().cloned();
        }
    }

    None
}

// ============================================================================
// Deterministic FNV-1a64 Canonical Digest
// ============================================================================

const FNV1A_64_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_64_PRIME: u64 = 0x0000_0100_0000_01b3;

struct Fnv1a64Hasher {
    state: u64,
}

impl Fnv1a64Hasher {
    const fn new() -> Self {
        Self {
            state: FNV1A_64_OFFSET_BASIS,
        }
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.state ^= u64::from(byte);
            self.state = self.state.wrapping_mul(FNV1A_64_PRIME);
        }
    }

    fn write_u64(&mut self, value: u64) {
        self.write_bytes(&value.to_le_bytes());
    }

    fn write_str(&mut self, text: &str) {
        self.write_u64(text.len() as u64);
        self.write_bytes(text.as_bytes());
    }

    fn finish_hex(&self) -> String {
        format!("{:016x}", self.state)
    }
}

fn compute_canonical_digest(
    project_name: &str,
    modules: &BTreeSet<String>,
    functions: &[HirFunction],
    designs: &[HirDesign],
    cross_module_edges: &BTreeSet<(String, String)>,
) -> String {
    let mut hasher = Fnv1a64Hasher::new();
    hasher.write_str("GIFT-SINGLE-SPINE-HIR-V1");
    hasher.write_str(project_name);

    hasher.write_u64(modules.len() as u64);
    for module_name in modules {
        hasher.write_str(module_name);
    }

    hasher.write_u64(functions.len() as u64);
    for func in functions {
        hasher.write_u64(u64::from(func.id.0));
        hasher.write_str(&func.module);
        hasher.write_str(&func.name);
        hasher.write_str(func.zone.as_str());
        hasher.write_u64(u64::from(func.is_pure));
        hasher.write_u64(func.est_stack_bytes);

        hasher.write_u64(func.effects.len() as u64);
        for effect in &func.effects {
            hasher.write_str(effect);
        }

        hasher.write_u64(func.callees.len() as u64);
        for callee in &func.callees {
            hasher.write_str(callee);
        }
    }

    hasher.write_u64(designs.len() as u64);
    for design in designs {
        hasher.write_u64(u64::from(design.id.0));
        hasher.write_str(&design.module);
        hasher.write_str(&design.name);

        hasher.write_u64(design.states.len() as u64);
        for (field, ty) in &design.states {
            hasher.write_str(field);
            hasher.write_str(ty);
        }

        hasher.write_u64(design.events.len() as u64);
        for event in &design.events {
            hasher.write_str(event);
        }

        hasher.write_u64(design.invariants.len() as u64);
        for inv in &design.invariants {
            hasher.write_str(inv);
        }
    }

    hasher.write_u64(cross_module_edges.len() as u64);
    for (from_mod, to_mod) in cross_module_edges {
        hasher.write_str(from_mod);
        hasher.write_str(to_mod);
    }

    hasher.finish_hex()
}

// ============================================================================
// Resilient Token-Aware Gift v1.0 Parser
// ============================================================================

struct RawFunction {
    module: String,
    name: String,
    zone: HirZone,
    effects: BTreeSet<String>,
    is_pure: bool,
    est_stack_bytes: u64,
    callees: Vec<String>,
}

struct RawDesign {
    module: String,
    name: String,
    states: Vec<(String, String)>,
    events: Vec<String>,
    invariants: Vec<String>,
}

struct ParsedGiftFile {
    module_name: String,
    imports: Vec<String>,
    functions: Vec<RawFunction>,
    designs: Vec<RawDesign>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Ident(String),
    Number(String),
    Str(String),
    DoubleColon,
    Arrow,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    LAngle,
    RAngle,
    Comma,
    Semi,
    Colon,
    Dot,
    Eq,
    Op(String),
}

impl Token {
    fn as_ident(&self) -> Option<&str> {
        match self {
            Self::Ident(s) => Some(s.as_str()),
            _ => None,
        }
    }

    fn is_ident(&self, expected: &str) -> bool {
        self.as_ident() == Some(expected)
    }

    fn render(&self) -> &str {
        match self {
            Self::Ident(s) | Self::Number(s) | Self::Str(s) | Self::Op(s) => s.as_str(),
            Self::DoubleColon => "::",
            Self::Arrow => "->",
            Self::LBrace => "{",
            Self::RBrace => "}",
            Self::LParen => "(",
            Self::RParen => ")",
            Self::LBracket => "[",
            Self::RBracket => "]",
            Self::LAngle => "<",
            Self::RAngle => ">",
            Self::Comma => ",",
            Self::Semi => ";",
            Self::Colon => ":",
            Self::Dot => ".",
            Self::Eq => "=",
        }
    }
}

fn tokenize(source: &str) -> Vec<Token> {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut idx = 0usize;
    let mut tokens = Vec::new();

    while idx < len {
        let ch = bytes[idx];

        // Whitespace
        if ch.is_ascii_whitespace() {
            idx += 1;
            continue;
        }

        // Line comment `// ...`
        if ch == b'/' && idx + 1 < len && bytes[idx + 1] == b'/' {
            idx += 2;
            while idx < len && bytes[idx] != b'\n' {
                idx += 1;
            }
            continue;
        }

        // Block comment `/* ... */` (supports nesting)
        if ch == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
            idx += 2;
            let mut depth = 1usize;
            while idx < len && depth > 0 {
                if bytes[idx] == b'/' && idx + 1 < len && bytes[idx + 1] == b'*' {
                    depth += 1;
                    idx += 2;
                } else if bytes[idx] == b'*' && idx + 1 < len && bytes[idx + 1] == b'/' {
                    depth -= 1;
                    idx += 2;
                } else {
                    idx += 1;
                }
            }
            continue;
        }

        // String literal `"..."`
        if ch == b'"' {
            let start = idx;
            idx += 1;
            while idx < len {
                if bytes[idx] == b'\\' && idx + 1 < len {
                    idx += 2;
                    continue;
                }
                if bytes[idx] == b'"' {
                    idx += 1;
                    break;
                }
                idx += 1;
            }
            tokens.push(Token::Str(source[start..idx].to_string()));
            continue;
        }

        // Char literal `'x'` or `'\n'`
        if ch == b'\'' {
            let start = idx;
            if idx + 2 < len && bytes[idx + 1] == b'\\' && idx + 3 < len && bytes[idx + 3] == b'\''
            {
                idx += 4;
                tokens.push(Token::Str(source[start..idx].to_string()));
                continue;
            }
            if idx + 2 < len && bytes[idx + 2] == b'\'' {
                idx += 3;
                tokens.push(Token::Str(source[start..idx].to_string()));
                continue;
            }
            idx += 1;
            tokens.push(Token::Op("'".to_string()));
            continue;
        }

        // Identifier
        if ch.is_ascii_alphabetic() || ch == b'_' {
            let start = idx;
            idx += 1;
            while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                idx += 1;
            }
            tokens.push(Token::Ident(source[start..idx].to_string()));
            continue;
        }

        // Number (with optional unit/decimal suffix, purely as source token text)
        if ch.is_ascii_digit() {
            let start = idx;
            idx += 1;
            while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                idx += 1;
            }
            if idx + 1 < len && bytes[idx] == b'.' && bytes[idx + 1].is_ascii_digit() {
                idx += 1;
                while idx < len && (bytes[idx].is_ascii_alphanumeric() || bytes[idx] == b'_') {
                    idx += 1;
                }
            }
            tokens.push(Token::Number(source[start..idx].to_string()));
            continue;
        }

        // Two-character tokens
        if idx + 1 < len {
            let pair = (ch, bytes[idx + 1]);
            match pair {
                (b':', b':') => {
                    tokens.push(Token::DoubleColon);
                    idx += 2;
                    continue;
                }
                (b'-', b'>') => {
                    tokens.push(Token::Arrow);
                    idx += 2;
                    continue;
                }
                (b'=', b'>')
                | (b'=', b'=')
                | (b'!', b'=')
                | (b'<', b'=')
                | (b'>', b'=')
                | (b'&', b'&')
                | (b'|', b'|')
                | (b'|', b'>')
                | (b'+', b'=')
                | (b'-', b'=')
                | (b'*', b'=')
                | (b'/', b'=')
                | (b'.', b'.') => {
                    tokens.push(Token::Op(source[idx..idx + 2].to_string()));
                    idx += 2;
                    continue;
                }
                _ => {}
            }
        }

        // Single-character punctuation
        let tok = match ch {
            b'{' => Token::LBrace,
            b'}' => Token::RBrace,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            b'[' => Token::LBracket,
            b']' => Token::RBracket,
            b'<' => Token::LAngle,
            b'>' => Token::RAngle,
            b',' => Token::Comma,
            b';' => Token::Semi,
            b':' => Token::Colon,
            b'.' => Token::Dot,
            b'=' => Token::Eq,
            _ => Token::Op((ch as char).to_string()),
        };
        tokens.push(tok);
        idx += 1;
    }

    tokens
}

fn derive_module_name_from_path(path: &str) -> String {
    let trimmed = path
        .trim_start_matches("./")
        .trim_start_matches('/')
        .trim_start_matches("src/");
    let without_ext = trimmed.strip_suffix(".gift").unwrap_or(trimmed);
    let segments: Vec<&str> = without_ext
        .split(['/', '\\'])
        .filter(|seg| !seg.is_empty())
        .collect();
    if segments.is_empty() {
        "root".to_string()
    } else {
        segments.join("::")
    }
}

fn parse_gift_file(path: &str, source: &str) -> ParsedGiftFile {
    let tokens = tokenize(source);
    let mut parser = GiftParser::new(tokens);
    let mut parsed = parser.parse_file();
    if parsed.module_name.is_empty() {
        parsed.module_name = derive_module_name_from_path(path);
    }
    let module_name = parsed.module_name.clone();
    for func in &mut parsed.functions {
        func.module = module_name.clone();
    }
    for design in &mut parsed.designs {
        design.module = module_name.clone();
    }
    parsed
}

struct GiftParser {
    tokens: Vec<Token>,
    pos: usize,
}

impl GiftParser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, pos: 0 }
    }

    fn peek(&self) -> Option<&Token> {
        self.tokens.get(self.pos)
    }

    fn advance(&mut self) -> Option<&Token> {
        if self.pos < self.tokens.len() {
            let tok = &self.tokens[self.pos];
            self.pos += 1;
            Some(tok)
        } else {
            None
        }
    }

    fn parse_file(&mut self) -> ParsedGiftFile {
        let mut module_name = String::new();
        let mut imports = Vec::new();
        let mut functions = Vec::new();
        let mut designs = Vec::new();

        while let Some(tok) = self.peek().cloned() {
            if tok.is_ident("pub") || tok.is_ident("pure") || tok.is_ident("async") {
                self.advance();
                continue;
            }

            if tok.is_ident("extern") {
                self.advance();
                // Optional ABI string like `extern "C" fn ...`
                if matches!(self.peek(), Some(Token::Str(_))) {
                    self.advance();
                }
                if self.peek().is_some_and(|t| t.is_ident("fn")) {
                    if let Some(func) = self.parse_function(true) {
                        functions.push(func);
                    }
                }
                continue;
            }

            if tok.is_ident("module") {
                self.advance();
                let parsed_mod = self.parse_path();
                if !parsed_mod.is_empty() && module_name.is_empty() {
                    module_name = parsed_mod;
                }
                self.consume_optional_semi();
                continue;
            }

            if tok.is_ident("use") {
                self.advance();
                let parsed_imports = self.parse_use_paths();
                imports.extend(parsed_imports);
                self.consume_optional_semi();
                continue;
            }

            if tok.is_ident("fn") {
                if let Some(func) = self.parse_function(false) {
                    functions.push(func);
                }
                continue;
            }

            if tok.is_ident("design") {
                if let Some(design) = self.parse_design() {
                    designs.push(design);
                }
                continue;
            }

            // Skip balanced blocks of non-fn/non-design declarations (`type`, `effect`, `spec`, etc.)
            if matches!(tok, Token::LBrace) {
                self.skip_balanced(Token::LBrace, Token::RBrace);
                continue;
            }

            self.advance();
        }

        ParsedGiftFile {
            module_name,
            imports,
            functions,
            designs,
        }
    }

    fn consume_optional_semi(&mut self) {
        if matches!(self.peek(), Some(Token::Semi)) {
            self.advance();
        }
    }

    fn parse_path(&mut self) -> String {
        let mut parts = Vec::new();
        while let Some(tok) = self.peek() {
            if let Some(ident) = tok.as_ident() {
                parts.push(ident.to_string());
                self.advance();
                if matches!(self.peek(), Some(Token::DoubleColon | Token::Dot)) {
                    self.advance();
                } else {
                    break;
                }
            } else {
                break;
            }
        }
        parts.join("::")
    }

    fn parse_use_paths(&mut self) -> Vec<String> {
        let mut prefix_parts = Vec::new();
        let mut results = Vec::new();

        while let Some(tok) = self.peek().cloned() {
            match tok {
                Token::Ident(ident) => {
                    if ident == "as" {
                        // Skip alias `as Alias`
                        self.advance();
                        if matches!(self.peek(), Some(Token::Ident(_))) {
                            self.advance();
                        }
                        break;
                    }
                    prefix_parts.push(ident);
                    self.advance();
                    if matches!(self.peek(), Some(Token::DoubleColon | Token::Dot)) {
                        self.advance();
                    } else {
                        break;
                    }
                }
                Token::LBrace => {
                    // Grouped import `use foo::bar::{a, b}` -> prefix is `foo::bar`
                    self.skip_balanced(Token::LBrace, Token::RBrace);
                    break;
                }
                Token::Op(ref op) if op == "*" => {
                    self.advance();
                    break;
                }
                _ => break,
            }
        }

        if !prefix_parts.is_empty() {
            results.push(prefix_parts.join("::"));
        }
        results
    }

    fn parse_function(&mut self, is_extern: bool) -> Option<RawFunction> {
        // Consume `fn`
        self.advance();

        let name = match self.peek()?.as_ident() {
            Some(ident) => {
                let s = ident.to_string();
                self.advance();
                s
            }
            None => return None,
        };

        // Optional generic parameters `<T, U>`
        if matches!(self.peek(), Some(Token::LAngle)) {
            self.skip_balanced(Token::LAngle, Token::RAngle);
        }

        // Parameter list `(...)`
        let param_stack_bytes = if matches!(self.peek(), Some(Token::LParen)) {
            self.parse_param_stack_bytes()
        } else {
            0
        };

        // Return type `-> ...` and/or `with ...` effect clauses in either order
        let mut effects = BTreeSet::new();
        if is_extern {
            effects.insert("Ffi".to_string());
        }

        while let Some(tok) = self.peek().cloned() {
            match tok {
                Token::LBrace | Token::Semi => break,
                Token::Arrow => {
                    self.advance();
                    self.skip_type_expr();
                }
                Token::Ident(ref kw) if kw == "with" => {
                    self.advance();
                    self.parse_effect_list(&mut effects);
                }
                _ => {
                    self.advance();
                }
            }
        }

        // Function body `{ ... }` or `;` for extern/interface declarations
        let (body_stack_bytes, callees) = if matches!(self.peek(), Some(Token::LBrace)) {
            self.parse_function_body()
        } else {
            self.consume_optional_semi();
            (0, Vec::new())
        };

        let zone = if is_extern {
            HirZone::ZoneCHostAdapter
        } else {
            HirZone::classify_effects(&effects)
        };
        let is_pure = compute_is_pure(&effects, is_extern);

        // Base frame (32 bytes) + params + body locals/spills, 16-byte aligned.
        let raw_bytes = 32u64
            .saturating_add(param_stack_bytes)
            .saturating_add(body_stack_bytes);
        let est_stack_bytes = align_up_16(raw_bytes);

        Some(RawFunction {
            module: String::new(),
            name,
            zone,
            effects,
            is_pure,
            est_stack_bytes,
            callees,
        })
    }

    fn parse_param_stack_bytes(&mut self) -> u64 {
        // Consume `(`
        self.advance();
        let mut depth = 1usize;
        let mut param_tokens: Vec<Token> = Vec::new();
        let mut total_bytes: u64 = 0;

        while let Some(tok) = self.advance().cloned() {
            match tok {
                Token::LParen => {
                    depth += 1;
                    param_tokens.push(tok);
                }
                Token::RParen => {
                    depth -= 1;
                    if depth == 0 {
                        if !param_tokens.is_empty() {
                            total_bytes = total_bytes
                                .saturating_add(estimate_param_bytes(&param_tokens));
                        }
                        break;
                    }
                    param_tokens.push(tok);
                }
                Token::Comma if depth == 1 => {
                    if !param_tokens.is_empty() {
                        total_bytes =
                            total_bytes.saturating_add(estimate_param_bytes(&param_tokens));
                        param_tokens.clear();
                    }
                }
                _ => {
                    param_tokens.push(tok);
                }
            }
        }

        total_bytes
    }

    fn skip_type_expr(&mut self) {
        let mut angle_depth = 0usize;
        let mut paren_depth = 0usize;
        let mut bracket_depth = 0usize;

        while let Some(tok) = self.peek() {
            if angle_depth == 0
                && paren_depth == 0
                && bracket_depth == 0
                && (matches!(tok, Token::LBrace | Token::Semi) || tok.is_ident("with"))
            {
                break;
            }
            match tok {
                Token::LAngle => angle_depth += 1,
                Token::RAngle => angle_depth = angle_depth.saturating_sub(1),
                Token::LParen => paren_depth += 1,
                Token::RParen => paren_depth = paren_depth.saturating_sub(1),
                Token::LBracket => bracket_depth += 1,
                Token::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
                _ => {}
            }
            self.advance();
        }
    }

    fn parse_effect_list(&mut self, effects: &mut BTreeSet<String>) {
        // Support `with Eff`, `with Eff1, Eff2`, `with Eff1 + Eff2`,
        // `with (Eff1, Eff2)`, `with [Eff1, Eff2]`.
        let wrapped_delim = match self.peek() {
            Some(Token::LParen) => Some(Token::RParen),
            Some(Token::LBracket) => Some(Token::RBracket),
            _ => None,
        };
        if wrapped_delim.is_some() {
            self.advance();
        }

        while let Some(tok) = self.peek().cloned() {
            if let Some(ref close) = wrapped_delim {
                if tok == *close {
                    self.advance();
                    break;
                }
            } else if matches!(tok, Token::LBrace | Token::Semi | Token::Arrow) {
                break;
            }

            if let Some(ident) = tok.as_ident() {
                let mut eff_name = ident.to_string();
                self.advance();
                while matches!(self.peek(), Some(Token::DoubleColon | Token::Dot)) {
                    self.advance();
                    if let Some(next_ident) = self.peek().and_then(Token::as_ident) {
                        eff_name.push_str("::");
                        eff_name.push_str(next_ident);
                        self.advance();
                    } else {
                        break;
                    }
                }
                // Skip optional generic args on an effect, e.g. `State<Ledger>`
                if matches!(self.peek(), Some(Token::LAngle)) {
                    self.skip_balanced(Token::LAngle, Token::RAngle);
                }
                effects.insert(eff_name);
                continue;
            }

            if matches!(tok, Token::Comma)
                || matches!(tok, Token::Op(ref s) if s == "+" || s == "|")
            {
                self.advance();
                continue;
            }

            if wrapped_delim.is_none() {
                break;
            }
            self.advance();
        }
    }

    fn parse_function_body(&mut self) -> (u64, Vec<String>) {
        let start_pos = self.pos;
        self.skip_balanced(Token::LBrace, Token::RBrace);
        let end_pos = self.pos;

        if end_pos <= start_pos + 2 {
            return (0, Vec::new());
        }

        let body = &self.tokens[start_pos + 1..end_pos - 1];
        let mut locals: u64 = 0;
        let mut control_flow: u64 = 0;
        let mut callees = BTreeSet::new();

        let mut idx = 0usize;
        while idx < body.len() {
            if let Some(ident) = body[idx].as_ident() {
                match ident {
                    "let" | "var" => {
                        locals = locals.saturating_add(1);
                    }
                    "if" | "match" | "for" | "while" | "loop" => {
                        control_flow = control_flow.saturating_add(1);
                    }
                    _ => {}
                }

                // Detect call expressions:
                // - `foo(`
                // - `mod::foo(` or `a::b::foo(`
                // - `obj.method(`
                if !is_gift_keyword(ident) {
                    let mut path_end = idx;
                    let mut segments = vec![ident.to_string()];
                    let mut saw_dot = false;

                    while path_end + 2 < body.len() {
                        match (&body[path_end + 1], body[path_end + 2].as_ident()) {
                            (Token::DoubleColon, Some(next_seg)) if !saw_dot => {
                                segments.push(next_seg.to_string());
                                path_end += 2;
                            }
                            (Token::Dot, Some(next_seg)) => {
                                saw_dot = true;
                                segments.push(next_seg.to_string());
                                path_end += 2;
                            }
                            _ => break,
                        }
                    }

                    // Optional turbofish / type application `foo::<T>(` or `foo.<T>(`
                    let mut call_lparen = path_end + 1;
                    if call_lparen + 1 < body.len()
                        && matches!(body[call_lparen], Token::DoubleColon | Token::Dot)
                        && matches!(body[call_lparen + 1], Token::LAngle)
                    {
                        let mut depth = 0usize;
                        let mut scan = call_lparen + 1;
                        while scan < body.len() {
                            match body[scan] {
                                Token::LAngle => depth += 1,
                                Token::RAngle => {
                                    depth = depth.saturating_sub(1);
                                    if depth == 0 {
                                        call_lparen = scan + 1;
                                        break;
                                    }
                                }
                                _ => {}
                            }
                            scan += 1;
                        }
                    }

                    if call_lparen < body.len() && matches!(body[call_lparen], Token::LParen) {
                        let callee_name = if saw_dot {
                            segments.join(".")
                        } else {
                            segments.join("::")
                        };
                        callees.insert(callee_name);
                        idx = path_end + 1;
                        continue;
                    }
                }
            }
            idx += 1;
        }

        let call_count = callees.len() as u64;
        let body_stack_bytes = locals
            .saturating_mul(16)
            .saturating_add(control_flow.saturating_mul(16))
            .saturating_add(call_count.saturating_mul(16));

        (body_stack_bytes, callees.into_iter().collect())
    }

    fn parse_design(&mut self) -> Option<RawDesign> {
        // Consume `design`
        self.advance();

        let name = match self.peek()?.as_ident() {
            Some(ident) => {
                let s = ident.to_string();
                self.advance();
                s
            }
            None => return None,
        };

        // Optional generics `<T>`
        if matches!(self.peek(), Some(Token::LAngle)) {
            self.skip_balanced(Token::LAngle, Token::RAngle);
        }

        // Advance to `{`
        while let Some(tok) = self.peek() {
            if matches!(tok, Token::LBrace) {
                break;
            }
            if matches!(tok, Token::Semi) {
                self.advance();
                return Some(RawDesign {
                    module: String::new(),
                    name,
                    states: Vec::new(),
                    events: Vec::new(),
                    invariants: Vec::new(),
                });
            }
            self.advance();
        }

        if !matches!(self.peek(), Some(Token::LBrace)) {
            return None;
        }

        let start_pos = self.pos;
        self.skip_balanced(Token::LBrace, Token::RBrace);
        let end_pos = self.pos;
        let body = if end_pos > start_pos + 2 {
            self.tokens[start_pos + 1..end_pos - 1].to_vec()
        } else {
            Vec::new()
        };

        let mut states = Vec::new();
        let mut events_set = BTreeSet::new();
        let mut invariants = Vec::new();

        parse_design_body(&body, &mut states, &mut events_set, &mut invariants);

        Some(RawDesign {
            module: String::new(),
            name,
            states,
            events: events_set.into_iter().collect(),
            invariants,
        })
    }

    fn skip_balanced(&mut self, open: Token, close: Token) {
        if self.peek() != Some(&open) {
            return;
        }
        self.advance();
        let mut depth = 1usize;
        while let Some(tok) = self.advance() {
            if *tok == open {
                depth += 1;
            } else if *tok == close {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
        }
    }
}

fn parse_design_body(
    body: &[Token],
    states: &mut Vec<(String, String)>,
    events: &mut BTreeSet<String>,
    invariants: &mut Vec<String>,
) {
    let mut idx = 0usize;
    while idx < body.len() {
        let Some(kw) = body[idx].as_ident() else {
            idx += 1;
            continue;
        };

        match kw {
            "state" => {
                idx += 1;
                if idx < body.len() && matches!(body[idx], Token::LBrace) {
                    let close_idx = find_matching_delim(body, idx, &Token::LBrace, &Token::RBrace);
                    parse_state_fields(&body[idx + 1..close_idx], states);
                    idx = close_idx + 1;
                } else {
                    let next_idx = parse_single_state_field(body, idx, states);
                    idx = next_idx;
                }
            }
            "var" => {
                idx += 1;
                let next_idx = parse_single_state_field(body, idx, states);
                idx = next_idx;
            }
            "on" | "event" => {
                idx += 1;
                if let Some(event_name) = body.get(idx).and_then(Token::as_ident) {
                    events.insert(event_name.to_string());
                    idx += 1;
                }
                // Skip optional params `(...)`, guard `when ...`, and handler block `{ ... }`
                while idx < body.len() {
                    match body[idx] {
                        Token::LParen => {
                            let close =
                                find_matching_delim(body, idx, &Token::LParen, &Token::RParen);
                            idx = close + 1;
                        }
                        Token::LBrace => {
                            let close =
                                find_matching_delim(body, idx, &Token::LBrace, &Token::RBrace);
                            idx = close + 1;
                            break;
                        }
                        Token::Semi => {
                            idx += 1;
                            break;
                        }
                        _ => {
                            if is_design_section_keyword(body[idx].as_ident()) {
                                break;
                            }
                            idx += 1;
                        }
                    }
                }
            }
            "must" | "forbid" | "conserves" | "invariant" => {
                let (clause, next_idx) = collect_invariant_clause(body, idx);
                if !clause.is_empty() {
                    invariants.push(clause);
                }
                idx = next_idx;
            }
            "spec" => {
                idx += 1;
                // Optional spec identifier `spec Conservation { ... }`
                if idx < body.len() && body[idx].as_ident().is_some() {
                    let next_is_brace =
                        idx + 1 < body.len() && matches!(body[idx + 1], Token::LBrace);
                    if next_is_brace {
                        idx += 1;
                    }
                }
                if idx < body.len() && matches!(body[idx], Token::LBrace) {
                    let close = find_matching_delim(body, idx, &Token::LBrace, &Token::RBrace);
                    let spec_body = &body[idx + 1..close];
                    let before_count = invariants.len();
                    parse_spec_block(spec_body, invariants);
                    if invariants.len() == before_count && !spec_body.is_empty() {
                        invariants.push(format!("spec {}", join_tokens(spec_body)));
                    }
                    idx = close + 1;
                } else {
                    let (clause, next_idx) = collect_invariant_clause(body, idx.saturating_sub(1));
                    if !clause.is_empty() {
                        invariants.push(clause);
                    }
                    idx = next_idx;
                }
            }
            "fn" => {
                // Skip nested helper methods inside design blocks cleanly.
                idx += 1;
                while idx < body.len() {
                    if matches!(body[idx], Token::LBrace) {
                        let close =
                            find_matching_delim(body, idx, &Token::LBrace, &Token::RBrace);
                        idx = close + 1;
                        break;
                    }
                    if matches!(body[idx], Token::Semi) {
                        idx += 1;
                        break;
                    }
                    idx += 1;
                }
            }
            _ => {
                idx += 1;
            }
        }
    }
}

fn parse_spec_block(spec_body: &[Token], invariants: &mut Vec<String>) {
    let mut idx = 0usize;
    while idx < spec_body.len() {
        if let Some(kw) = spec_body[idx].as_ident() {
            if matches!(kw, "must" | "forbid" | "conserves" | "invariant") {
                let (clause, next_idx) = collect_invariant_clause(spec_body, idx);
                if !clause.is_empty() {
                    invariants.push(clause);
                }
                idx = next_idx;
                continue;
            }
        }
        idx += 1;
    }
}

fn parse_state_fields(slice: &[Token], states: &mut Vec<(String, String)>) {
    let mut idx = 0usize;
    while idx < slice.len() {
        if matches!(slice[idx], Token::Comma | Token::Semi) {
            idx += 1;
            continue;
        }
        let next_idx = parse_single_state_field(slice, idx, states);
        if next_idx <= idx {
            idx += 1;
        } else {
            idx = next_idx;
        }
    }
}

fn parse_single_state_field(
    slice: &[Token],
    start: usize,
    states: &mut Vec<(String, String)>,
) -> usize {
    let mut idx = start;
    if idx >= slice.len() {
        return idx;
    }

    let Some(field_name) = slice[idx].as_ident() else {
        return idx + 1;
    };
    idx += 1;

    if idx >= slice.len() || !matches!(slice[idx], Token::Colon) {
        return idx;
    }
    idx += 1;

    let mut angle_depth = 0usize;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;
    let ty_start = idx;

    while idx < slice.len() {
        if angle_depth == 0
            && paren_depth == 0
            && bracket_depth == 0
            && (matches!(slice[idx], Token::Comma | Token::Semi | Token::Eq)
                || is_design_section_keyword(slice[idx].as_ident()))
        {
            break;
        }
        match slice[idx] {
            Token::LAngle => angle_depth += 1,
            Token::RAngle => angle_depth = angle_depth.saturating_sub(1),
            Token::LParen => paren_depth += 1,
            Token::RParen => paren_depth = paren_depth.saturating_sub(1),
            Token::LBracket => bracket_depth += 1,
            Token::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        idx += 1;
    }

    let ty_str = join_type_tokens(&slice[ty_start..idx]);
    states.push((field_name.to_string(), ty_str));

    // Skip optional initializer `= expr`
    if idx < slice.len() && matches!(slice[idx], Token::Eq) {
        idx += 1;
        let mut depth = 0usize;
        while idx < slice.len() {
            match slice[idx] {
                Token::LParen | Token::LBracket | Token::LBrace => depth += 1,
                Token::RParen | Token::RBracket | Token::RBrace => {
                    depth = depth.saturating_sub(1);
                }
                Token::Comma | Token::Semi if depth == 0 => {
                    idx += 1;
                    break;
                }
                _ => {
                    if depth == 0 && is_design_section_keyword(slice[idx].as_ident()) {
                        break;
                    }
                }
            }
            idx += 1;
        }
    } else if idx < slice.len() && matches!(slice[idx], Token::Comma | Token::Semi) {
        idx += 1;
    }

    idx
}

fn collect_invariant_clause(slice: &[Token], start: usize) -> (String, usize) {
    let mut idx = start;
    let mut depth = 0usize;

    if idx < slice.len() {
        idx += 1; // include leading keyword
    }

    while idx < slice.len() {
        match slice[idx] {
            Token::LParen | Token::LBracket | Token::LBrace => depth += 1,
            Token::RParen | Token::RBracket | Token::RBrace => {
                if depth == 0 {
                    break;
                }
                depth -= 1;
            }
            Token::Semi if depth == 0 => {
                let text = join_tokens(&slice[start..idx]);
                return (text, idx + 1);
            }
            _ => {
                if depth == 0 && is_design_section_keyword(slice[idx].as_ident()) {
                    break;
                }
            }
        }
        idx += 1;
    }

    (join_tokens(&slice[start..idx]), idx)
}

fn find_matching_delim(slice: &[Token], open_idx: usize, open: &Token, close: &Token) -> usize {
    let mut depth = 0usize;
    let mut idx = open_idx;
    while idx < slice.len() {
        if slice[idx] == *open {
            depth += 1;
        } else if slice[idx] == *close {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return idx;
            }
        }
        idx += 1;
    }
    slice.len().saturating_sub(1)
}

fn is_design_section_keyword(ident: Option<&str>) -> bool {
    matches!(
        ident,
        Some(
            "state"
                | "var"
                | "on"
                | "event"
                | "must"
                | "forbid"
                | "conserves"
                | "invariant"
                | "spec"
                | "fn"
        )
    )
}

fn is_gift_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "module"
            | "use"
            | "pub"
            | "type"
            | "effect"
            | "fn"
            | "handle"
            | "spec"
            | "design"
            | "let"
            | "var"
            | "if"
            | "else"
            | "match"
            | "for"
            | "in"
            | "while"
            | "loop"
            | "break"
            | "continue"
            | "return"
            | "with"
            | "on"
            | "when"
            | "must"
            | "forbid"
            | "conserves"
            | "fail"
            | "true"
            | "false"
    )
}

fn estimate_param_bytes(tokens: &[Token]) -> u64 {
    // Find type portion after `:`
    if let Some(colon_pos) = tokens.iter().position(|t| matches!(t, Token::Colon)) {
        if let Some(first_ty) = tokens.get(colon_pos + 1).and_then(Token::as_ident) {
            return match first_ty {
                "bool" | "u8" | "i8" | "u16" | "i16" | "u32" | "i32" | "u64" | "i64" | "usize"
                | "isize" => 8,
                "u128" | "i128" | "Decimal" => 16,
                "String" | "Vec" | "BTreeMap" | "BTreeSet" => 24,
                _ => 16,
            };
        }
    }
    16
}

const fn align_up_16(bytes: u64) -> u64 {
    let min_frame = if bytes < 32 { 32 } else { bytes };
    (min_frame.saturating_add(15)) & !15
}

fn join_type_tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    for tok in tokens {
        let piece = tok.render();
        if !out.is_empty() && matches!(tok, Token::Comma) {
            out.push_str(", ");
            continue;
        }
        if out.ends_with(", ") {
            out.push_str(piece);
            continue;
        }
        out.push_str(piece);
    }
    out
}

fn join_tokens(tokens: &[Token]) -> String {
    let mut out = String::new();
    for (idx, tok) in tokens.iter().enumerate() {
        let piece = tok.render();
        if idx > 0 {
            let prev = &tokens[idx - 1];
            let no_space = matches!(
                prev,
                Token::LParen | Token::LBracket | Token::DoubleColon | Token::Dot
            ) || matches!(
                tok,
                Token::RParen
                    | Token::RBracket
                    | Token::Comma
                    | Token::Semi
                    | Token::DoubleColon
                    | Token::Dot
            );
            if !no_space {
                out.push(' ');
            }
        }
        out.push_str(piece);
    }
    out
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_multi_file_project() -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();

        files.insert(
            "src/ledger.gift".to_string(),
            r#"
module ledger

design Vault {
    state {
        total_supply: u64,
        locked: bool
    }
    on Deposit(amount: u64) when amount > 0 {
        total_supply = total_supply + amount;
    }
    on Withdraw(amount: u64) when !locked {
        total_supply = total_supply - amount;
    }
    spec Conservation {
        must total_supply >= 0;
        forbid locked && total_supply == 0;
        conserves total_supply;
    }
}

pub fn validate_amount(amount: u64) -> bool {
    let ok = amount > 0;
    if ok {
        return true;
    }
    false
}

pub fn transfer(from_bal: u64, to_bal: u64, amount: u64) -> u64 {
    if validate_amount(amount) {
        let updated = from_bal - amount;
        return updated + to_bal;
    }
    from_bal
}
"#
            .to_string(),
        );

        files.insert(
            "src/settlement.gift".to_string(),
            r#"
module settlement
use ledger::transfer;

pub fn settle_batch(a: u64, b: u64, amt: u64) -> u64 with Clock, Audit {
    let res = ledger::transfer(a, b, amt);
    res
}
"#
            .to_string(),
        );

        files.insert(
            "src/host_bridge.gift".to_string(),
            r#"
module host_bridge
use settlement::settle_batch;

pub fn persist_settlement(a: u64, b: u64, amt: u64) -> u64 with Clock, Fs, Ffi {
    let settled = settle_batch(a, b, amt);
    write_wal(settled)
}

extern "C" fn write_wal(val: u64) -> u64;
"#
            .to_string(),
        );

        // Non-.gift file must be ignored cleanly.
        files.insert(
            "gift.toml".to_string(),
            "[package]\nname = \"treasury\"\n".to_string(),
        );

        files
    }

    #[test]
    fn lowers_multi_file_project_into_single_canonical_hir() {
        let files = sample_multi_file_project();
        let ir = lower_to_semantic_hir("treasury", &files);

        assert_eq!(ir.project_name, "treasury");
        assert_eq!(ir.modules.len(), 3);
        assert!(ir.modules.contains("ledger"));
        assert!(ir.modules.contains("settlement"));
        assert!(ir.modules.contains("host_bridge"));

        // 5 functions across 3 modules, 1 design
        assert_eq!(ir.functions.len(), 5);
        assert_eq!(ir.designs.len(), 1);

        // Every symbol has a unique deterministic sequential HirSymbolId starting at 1.
        let mut seen_ids = BTreeSet::new();
        for func in &ir.functions {
            assert!(seen_ids.insert(func.id));
        }
        for design in &ir.designs {
            assert!(seen_ids.insert(design.id));
        }
        assert_eq!(seen_ids.len(), 6);
        assert_eq!(seen_ids.first(), Some(&HirSymbolId(1)));
        assert_eq!(seen_ids.last(), Some(&HirSymbolId(6)));

        // Cross-module dependency graph
        assert!(
            ir.cross_module_edges
                .contains(&("settlement".to_string(), "ledger".to_string()))
        );
        assert!(
            ir.cross_module_edges
                .contains(&("host_bridge".to_string(), "settlement".to_string()))
        );
        assert_eq!(ir.cross_module_edges.len(), 2);

        // Digest format & integrity
        assert_eq!(ir.canonical_digest.len(), 16);
        assert!(ir.canonical_digest.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(ir.verify_canonical_digest());
    }

    #[test]
    fn classifies_all_three_zones_and_purity_correctly() {
        let files = sample_multi_file_project();
        let ir = lower_to_semantic_hir("treasury", &files);

        let transfer = ir
            .functions
            .iter()
            .find(|f| f.name == "transfer")
            .expect("transfer fn");
        assert_eq!(transfer.zone, HirZone::ZoneACoreM0);
        assert!(transfer.is_pure);
        assert!(transfer.effects.is_empty());
        assert_eq!(transfer.callees, vec!["validate_amount".to_string()]);

        let settle = ir
            .functions
            .iter()
            .find(|f| f.name == "settle_batch")
            .expect("settle_batch fn");
        assert_eq!(settle.zone, HirZone::ZoneBDistM2);
        assert!(!settle.is_pure);
        assert!(settle.effects.contains("Clock"));
        assert!(settle.effects.contains("Audit"));
        assert_eq!(settle.callees, vec!["ledger::transfer".to_string()]);

        let persist = ir
            .functions
            .iter()
            .find(|f| f.name == "persist_settlement")
            .expect("persist_settlement fn");
        // Zone C dominates Zone B when both Clock and Fs/Ffi are present.
        assert_eq!(persist.zone, HirZone::ZoneCHostAdapter);
        assert!(!persist.is_pure);
        assert!(persist.effects.contains("Ffi"));
        assert!(persist.effects.contains("Fs"));
        assert!(persist.effects.contains("Clock"));

        let extern_wal = ir
            .functions
            .iter()
            .find(|f| f.name == "write_wal")
            .expect("write_wal extern fn");
        assert_eq!(extern_wal.zone, HirZone::ZoneCHostAdapter);
        assert!(!extern_wal.is_pure);
        assert!(extern_wal.effects.contains("Ffi"));
    }

    #[test]
    fn extracts_design_states_events_and_invariants() {
        let files = sample_multi_file_project();
        let ir = lower_to_semantic_hir("treasury", &files);

        let vault = &ir.designs[0];
        assert_eq!(vault.module, "ledger");
        assert_eq!(vault.name, "Vault");
        assert_eq!(
            vault.states,
            vec![
                ("total_supply".to_string(), "u64".to_string()),
                ("locked".to_string(), "bool".to_string()),
            ]
        );
        assert_eq!(
            vault.events,
            vec!["Deposit".to_string(), "Withdraw".to_string()]
        );
        assert_eq!(vault.invariants.len(), 3);
        assert!(vault.invariants[0].starts_with("must "));
        assert!(vault.invariants[1].starts_with("forbid "));
        assert!(vault.invariants[2].starts_with("conserves "));
    }

    #[test]
    fn canonical_digest_is_deterministic_and_sensitive_to_changes() {
        let files_a = sample_multi_file_project();
        let mut files_b = BTreeMap::new();
        // Insert in reverse order to verify complete order independence.
        for (k, v) in files_a.iter().rev() {
            files_b.insert(k.clone(), v.clone());
        }

        let ir_a = lower_to_semantic_hir("treasury", &files_a);
        let ir_b = lower_to_semantic_hir("treasury", &files_b);
        assert_eq!(ir_a, ir_b);
        assert_eq!(ir_a.canonical_digest, ir_b.canonical_digest);

        // Changing project name changes digest.
        let ir_renamed = lower_to_semantic_hir("treasury_v2", &files_a);
        assert_ne!(ir_a.canonical_digest, ir_renamed.canonical_digest);

        // Tampering with IR invalidates verify_canonical_digest.
        let mut tampered = ir_a.clone();
        tampered.functions[0].est_stack_bytes += 16;
        assert!(!tampered.verify_canonical_digest());
    }

    #[test]
    fn ignores_keywords_inside_comments_and_strings() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/clean.gift".to_string(),
            r#"
module clean
// fn ghost_line_comment() {}
/* design GhostBlock {
     /* nested fn ghost_nested() {} */
   } */
pub fn real_fn() -> u64 {
    let s = "fn ghost_string() {} design Fake {}";
    42
}
"#
            .to_string(),
        );

        let ir = lower_to_semantic_hir("clean_proj", &files);
        assert_eq!(ir.functions.len(), 1);
        assert_eq!(ir.functions[0].name, "real_fn");
        assert!(ir.designs.is_empty());
    }

    #[test]
    fn stack_estimation_scales_monotonically_and_aligns_16() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/stack.gift".to_string(),
            r#"
module stack

pub fn tiny() -> u64 {
    1
}

pub fn heavier(a: u64, b: String, c: Vec<u64>) -> u64 {
    let x = a;
    var y = 0;
    if x > 0 {
        for i in 0..10 {
            y = helper(x);
        }
    }
    y
}

fn helper(v: u64) -> u64 {
    v
}
"#
            .to_string(),
        );

        let ir = lower_to_semantic_hir("stack_test", &files);
        let tiny = ir
            .functions
            .iter()
            .find(|f| f.name == "tiny")
            .expect("tiny");
        let heavier = ir
            .functions
            .iter()
            .find(|f| f.name == "heavier")
            .expect("heavier");

        assert_eq!(tiny.est_stack_bytes % 16, 0);
        assert_eq!(heavier.est_stack_bytes % 16, 0);
        assert!(tiny.est_stack_bytes >= 32);
        assert!(heavier.est_stack_bytes > tiny.est_stack_bytes);
        assert_eq!(ir.max_est_stack_bytes(), heavier.est_stack_bytes);
    }

    #[test]
    fn supports_pure_effect_annotation_and_query_helpers() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/math.gift".to_string(),
            r#"
module math

pub fn add(a: u64, b: u64) -> u64 with Pure {
    a + b
}

pub fn now_plus(a: u64) -> u64 with (Clock) {
    a
}
"#
            .to_string(),
        );

        let ir = lower_to_semantic_hir("math_pkg", &files);
        assert_eq!(ir.functions_in_module("math").len(), 2);
        assert_eq!(ir.designs_in_module("math").len(), 0);
        assert_eq!(ir.pure_functions().len(), 1);
        assert_eq!(ir.pure_functions()[0].name, "add");
        assert_eq!(ir.functions_in_zone(HirZone::ZoneACoreM0).len(), 1);
        assert_eq!(ir.functions_in_zone(HirZone::ZoneBDistM2).len(), 1);
        assert_eq!(ir.functions_in_zone(HirZone::ZoneCHostAdapter).len(), 0);

        let first_id = ir.functions[0].id;
        assert_eq!(ir.function_by_id(first_id), Some(&ir.functions[0]));
        assert_eq!(ir.design_by_id(HirSymbolId(999)), None);
    }

    #[test]
    fn handles_empty_project_and_path_derived_module_names() {
        let empty = BTreeMap::new();
        let empty_ir = lower_to_semantic_hir("empty", &empty);
        assert!(empty_ir.modules.is_empty());
        assert!(empty_ir.functions.is_empty());
        assert!(empty_ir.designs.is_empty());
        assert!(empty_ir.cross_module_edges.is_empty());
        assert_eq!(empty_ir.max_est_stack_bytes(), 0);
        assert!(empty_ir.verify_canonical_digest());

        let mut no_mod_decl = BTreeMap::new();
        no_mod_decl.insert(
            "src/payments/escrow.gift".to_string(),
            "pub fn ping() -> u64 { 1 }".to_string(),
        );
        let derived_ir = lower_to_semantic_hir("derived", &no_mod_decl);
        assert!(derived_ir.modules.contains("payments::escrow"));
        assert_eq!(derived_ir.functions[0].module, "payments::escrow");
    }

    #[test]
    fn resolves_dot_calls_and_unqualified_cross_module_calls() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/auth.gift".to_string(),
            "module auth\npub fn verify_sig(x: u64) -> bool { true }\n".to_string(),
        );
        files.insert(
            "src/api.gift".to_string(),
            "module api\npub fn handle_req(x: u64) -> bool { auth.verify_sig(x) }\n".to_string(),
        );
        files.insert(
            "src/worker.gift".to_string(),
            "module worker\npub fn run_job(x: u64) -> bool { verify_sig(x) }\n".to_string(),
        );

        let ir = lower_to_semantic_hir("service", &files);
        assert!(
            ir.cross_module_edges
                .contains(&("api".to_string(), "auth".to_string()))
        );
        assert!(
            ir.cross_module_edges
                .contains(&("worker".to_string(), "auth".to_string()))
        );
        assert_eq!(ir.cross_module_edges.len(), 2);
    }

    #[test]
    fn parses_inline_state_and_var_declarations_in_design() {
        let mut files = BTreeMap::new();
        files.insert(
            "src/order.gift".to_string(),
            r#"
module order

design OrderBook {
    state open_orders: u64 = 0;
    var filled_orders: u64 = 0;
    event Cancel(id: u64);
    on Place(qty: u64) {
        open_orders = open_orders + qty;
    }
    must open_orders >= 0;
    conserves open_orders + filled_orders;
}
"#
            .to_string(),
        );

        let ir = lower_to_semantic_hir("exchange", &files);
        assert_eq!(ir.designs.len(), 1);
        let d = &ir.designs[0];
        assert_eq!(
            d.states,
            vec![
                ("open_orders".to_string(), "u64".to_string()),
                ("filled_orders".to_string(), "u64".to_string()),
            ]
        );
        assert_eq!(d.events, vec!["Cancel".to_string(), "Place".to_string()]);
        assert_eq!(d.invariants.len(), 2);
    }
}
