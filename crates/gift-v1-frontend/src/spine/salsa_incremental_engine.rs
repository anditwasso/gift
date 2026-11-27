// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M3)

//! Salsa-style multi-file incremental compilation engine with `GFI1` 4-hash Early Cutoff.
//!
//! Guarantees:
//! - Pure `std` only, `#![forbid(unsafe_code)]`
//! - Strictly deterministic `BTreeMap` / `BTreeSet` / `VecDeque` collections (zero hash-randomized maps/sets)
//! - Orthogonal 4-hash `GFI1` interface fingerprinting:
//!   - `ast_hash`: full raw source hash
//!   - `sig_hash`: canonicalized public `fn` / `type` / `design` signatures
//!   - `effect_hash`: canonicalized `with ...` effect clauses
//!   - `proof_hash`: canonicalized `spec ...` specification clauses
//! - Early Cutoff: body-only edits change `ast_hash` while preserving `(sig_hash, effect_hash, proof_hash)`,
//!   recompiling only the edited file with zero downstream invalidations.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// `GFI1` wire-contract domain magic for 4-hash interface fingerprints.
pub const GFI1_MAGIC: &[u8; 4] = b"GFI1";

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// `GFI1` 4-hash interface digest for a single Gift source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
pub struct InterfaceHashes {
    /// Hash of the full raw source text (changes on any edit).
    pub ast_hash: u64,
    /// Hash of canonicalized public `fn` / `type` / `design` signatures.
    pub sig_hash: u64,
    /// Hash of canonicalized `with ...` effect clauses.
    pub effect_hash: u64,
    /// Hash of canonicalized `spec ...` specification clauses.
    pub proof_hash: u64,
}

impl InterfaceHashes {
    /// Returns `true` if any exported interface component (`sig_hash`, `effect_hash`, or `proof_hash`) differs.
    pub fn interface_changed(&self, other: &Self) -> bool {
        self.sig_hash != other.sig_hash
            || self.effect_hash != other.effect_hash
            || self.proof_hash != other.proof_hash
    }

    /// Returns `true` when `ast_hash` changed while `(sig_hash, effect_hash, proof_hash)` remained identical.
    pub fn is_early_cutoff(&self, other: &Self) -> bool {
        self.ast_hash != other.ast_hash && !self.interface_changed(other)
    }

    /// Computes a deterministic combined `GFI1` interface fingerprint from `(sig_hash, effect_hash, proof_hash)`.
    pub fn gfi1_interface_fingerprint(&self) -> u64 {
        let mut h = FNV_OFFSET_BASIS;
        for &b in GFI1_MAGIC {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        for part in [self.sig_hash, self.effect_hash, self.proof_hash] {
            for b in part.to_le_bytes() {
                h ^= u64::from(b);
                h = h.wrapping_mul(FNV_PRIME);
            }
        }
        h
    }
}

/// Versioned snapshot of a single source file stored in [`IncrementalDb`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileRevision {
    pub path: String,
    pub rev: u64,
    pub source: String,
    pub hashes: InterfaceHashes,
    pub imports: Vec<String>,
}

/// Summary statistics produced by an incremental update operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct IncrementalStats {
    pub total_files: usize,
    pub recompiled: usize,
    pub early_cutoffs: usize,
    pub cache_hits: usize,
}

/// Deterministic Salsa-style incremental compilation database with `GFI1` Early Cutoff.
#[derive(Debug, Clone, Default)]
pub struct IncrementalDb {
    files: BTreeMap<String, FileRevision>,
    declared_modules: BTreeMap<String, String>,
    reverse_deps: BTreeMap<String, BTreeSet<String>>,
    compile_counts: BTreeMap<String, u64>,
    last_recompiled: Vec<String>,
    global_rev: u64,
}

impl IncrementalDb {
    /// Creates an empty incremental compilation database.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current global revision counter.
    pub fn global_rev(&self) -> u64 {
        self.global_rev
    }

    /// Returns an immutable view of all tracked file revisions.
    pub fn files(&self) -> &BTreeMap<String, FileRevision> {
        &self.files
    }

    /// Looks up a file revision by path.
    pub fn get_file(&self, path: &str) -> Option<&FileRevision> {
        self.files.get(path)
    }

    /// Returns the cumulative number of times `path` has been compiled.
    pub fn compile_count(&self, path: &str) -> u64 {
        self.compile_counts.get(path).copied().unwrap_or(0)
    }

    /// Returns the sorted list of file paths recompiled during the most recent mutation.
    pub fn last_recompiled(&self) -> &[String] {
        &self.last_recompiled
    }

    /// Returns direct dependent file paths that import `path`.
    pub fn direct_dependents(&self, path: &str) -> Vec<String> {
        self.reverse_deps
            .get(path)
            .map(|deps| deps.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Returns all transitive dependent file paths that depend on `path` (excluding `path` itself).
    pub fn transitive_dependents(&self, path: &str) -> Vec<String> {
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();

        if let Some(direct) = self.reverse_deps.get(path) {
            for dep in direct {
                if dep != path && visited.insert(dep.clone()) {
                    queue.push_back(dep.clone());
                }
            }
        }

        while let Some(current) = queue.pop_front() {
            if let Some(next_deps) = self.reverse_deps.get(&current) {
                for dep in next_deps {
                    if dep != path && visited.insert(dep.clone()) {
                        queue.push_back(dep.clone());
                    }
                }
            }
        }

        visited.into_iter().collect()
    }

    /// Inserts or updates a file's source and runs incremental invalidation with `GFI1` 4-hash Early Cutoff.
    ///
    /// - Identical source: 0 recompiles, all files are cache hits.
    /// - Body-only edit (`ast_hash` changed, `(sig_hash, effect_hash, proof_hash)` unchanged):
    ///   triggers Early Cutoff (`recompiled == 1`, `early_cutoffs == 1`, 0 downstream recompiles).
    /// - New file or interface edit (`sig_hash`, `effect_hash`, or `proof_hash` changed):
    ///   deterministically invalidates and recompiles `path` plus all transitive dependents.
    pub fn set_file(&mut self, path: &str, source: &str) -> IncrementalStats {
        let extracted = extract_file_interface(source);
        let key = path.to_string();

        if let Some(existing) = self.files.get(&key) {
            if existing.hashes.ast_hash == extracted.hashes.ast_hash && existing.source == source {
                self.last_recompiled.clear();
                let total_files = self.files.len();
                return IncrementalStats {
                    total_files,
                    recompiled: 0,
                    early_cutoffs: 0,
                    cache_hits: total_files,
                };
            }

            let is_early_cutoff = existing.hashes.is_early_cutoff(&extracted.hashes);
            let old_declared = self.declared_modules.get(&key).cloned();
            let module_name_changed = old_declared != extracted.declared_module;

            self.global_rev = self.global_rev.saturating_add(1);
            let rev = self.global_rev;

            let updated = FileRevision {
                path: key.clone(),
                rev,
                source: source.to_string(),
                hashes: extracted.hashes,
                imports: extracted.imports,
            };
            self.files.insert(key.clone(), updated);

            match extracted.declared_module {
                Some(name) => {
                    self.declared_modules.insert(key.clone(), name);
                }
                None => {
                    self.declared_modules.remove(&key);
                }
            }

            self.rebuild_reverse_deps();

            if is_early_cutoff && !module_name_changed {
                self.record_compile(&key);
                self.last_recompiled = vec![key];
                let total_files = self.files.len();
                return IncrementalStats {
                    total_files,
                    recompiled: 1,
                    early_cutoffs: 1,
                    cache_hits: total_files.saturating_sub(1),
                };
            }

            let mut to_recompile = BTreeSet::new();
            to_recompile.insert(key.clone());
            for dep in self.transitive_dependents(&key) {
                to_recompile.insert(dep);
            }

            for target in &to_recompile {
                self.record_compile(target);
                if target != &key {
                    if let Some(dep_rev) = self.files.get_mut(target) {
                        dep_rev.rev = rev;
                    }
                }
            }

            let recompiled = to_recompile.len();
            self.last_recompiled = to_recompile.into_iter().collect();
            let total_files = self.files.len();
            return IncrementalStats {
                total_files,
                recompiled,
                early_cutoffs: 0,
                cache_hits: total_files.saturating_sub(recompiled),
            };
        }

        // Brand-new file insertion.
        self.global_rev = self.global_rev.saturating_add(1);
        let rev = self.global_rev;

        let revision = FileRevision {
            path: key.clone(),
            rev,
            source: source.to_string(),
            hashes: extracted.hashes,
            imports: extracted.imports,
        };
        self.files.insert(key.clone(), revision);

        if let Some(name) = extracted.declared_module {
            self.declared_modules.insert(key.clone(), name);
        }

        self.rebuild_reverse_deps();

        let mut to_recompile = BTreeSet::new();
        to_recompile.insert(key.clone());
        for dep in self.transitive_dependents(&key) {
            to_recompile.insert(dep);
        }

        for target in &to_recompile {
            self.record_compile(target);
            if target != &key {
                if let Some(dep_rev) = self.files.get_mut(target) {
                    dep_rev.rev = rev;
                }
            }
        }

        let recompiled = to_recompile.len();
        self.last_recompiled = to_recompile.into_iter().collect();
        let total_files = self.files.len();
        IncrementalStats {
            total_files,
            recompiled,
            early_cutoffs: 0,
            cache_hits: total_files.saturating_sub(recompiled),
        }
    }

    /// Removes a file from the database and invalidates its transitive dependents.
    pub fn remove_file(&mut self, path: &str) -> IncrementalStats {
        if !self.files.contains_key(path) {
            self.last_recompiled.clear();
            let total_files = self.files.len();
            return IncrementalStats {
                total_files,
                recompiled: 0,
                early_cutoffs: 0,
                cache_hits: total_files,
            };
        }

        let dependents = self.transitive_dependents(path);
        self.files.remove(path);
        self.declared_modules.remove(path);
        self.compile_counts.remove(path);
        self.rebuild_reverse_deps();

        self.global_rev = self.global_rev.saturating_add(1);
        let rev = self.global_rev;

        let mut recompiled_list = Vec::with_capacity(dependents.len());
        for dep in dependents {
            if let Some(dep_rev) = self.files.get_mut(&dep) {
                dep_rev.rev = rev;
                self.record_compile(&dep);
                recompiled_list.push(dep);
            }
        }

        let recompiled = recompiled_list.len();
        self.last_recompiled = recompiled_list;
        let total_files = self.files.len();
        IncrementalStats {
            total_files,
            recompiled,
            early_cutoffs: 0,
            cache_hits: total_files.saturating_sub(recompiled),
        }
    }

    fn record_compile(&mut self, path: &str) {
        let entry = self.compile_counts.entry(path.to_string()).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    fn rebuild_reverse_deps(&mut self) {
        let mut module_keys_by_file: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for path in self.files.keys() {
            let declared = self.declared_modules.get(path).map(String::as_str);
            module_keys_by_file.insert(path.clone(), canonical_module_keys(path, declared));
        }

        let mut next_reverse: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (importer_path, rev) in &self.files {
            for imp in &rev.imports {
                for (target_path, target_keys) in &module_keys_by_file {
                    if target_path == importer_path {
                        continue;
                    }
                    if import_matches_target(imp, target_keys) {
                        next_reverse
                            .entry(target_path.clone())
                            .or_default()
                            .insert(importer_path.clone());
                    }
                }
            }
        }

        self.reverse_deps = next_reverse;
    }
}

/// Computes the `GFI1` 4-hash [`InterfaceHashes`] directly from Gift source text.
pub fn compute_interface_hashes(source: &str) -> InterfaceHashes {
    extract_file_interface(source).hashes
}

// ============================================================================
// Internal Extraction & Deterministic Hashing
// ============================================================================

struct ExtractedInterface {
    hashes: InterfaceHashes,
    imports: Vec<String>,
    declared_module: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    StrLit(String),
    Arrow,
    ColonColon,
    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Semi,
    Comma,
    Punct(String),
}

impl Tok {
    fn is_ident(&self, expected: &str) -> bool {
        matches!(self, Self::Ident(s) if s == expected)
    }

    fn push_canonical(&self, out: &mut String) {
        if !out.is_empty() {
            out.push(' ');
        }
        match self {
            Self::Ident(s) => out.push_str(s),
            Self::StrLit(s) => {
                out.push('"');
                out.push_str(s);
                out.push('"');
            }
            Self::Arrow => out.push_str("->"),
            Self::ColonColon => out.push_str("::"),
            Self::LBrace => out.push('{'),
            Self::RBrace => out.push('}'),
            Self::LParen => out.push('('),
            Self::RParen => out.push(')'),
            Self::LBracket => out.push('['),
            Self::RBracket => out.push(']'),
            Self::Semi => out.push(';'),
            Self::Comma => out.push(','),
            Self::Punct(s) => out.push_str(s),
        }
    }
}

fn fnv1a_domain(domain: &[u8], items: &[String]) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    for &b in GFI1_MAGIC {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h ^= u64::from(b':');
    h = h.wrapping_mul(FNV_PRIME);
    for &b in domain {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h ^= 0xff;
    h = h.wrapping_mul(FNV_PRIME);
    for item in items {
        for &b in item.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(FNV_PRIME);
        }
        h ^= 0x00;
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn fnv1a_raw(domain: &[u8], raw: &str) -> u64 {
    let mut h = FNV_OFFSET_BASIS;
    for &b in GFI1_MAGIC {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h ^= u64::from(b':');
    h = h.wrapping_mul(FNV_PRIME);
    for &b in domain {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h ^= 0xff;
    h = h.wrapping_mul(FNV_PRIME);
    for &b in raw.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(FNV_PRIME);
    }
    h
}

fn tokenize(source: &str) -> Vec<Tok> {
    let chars: Vec<char> = source.chars().collect();
    let len = chars.len();
    let mut tokens = Vec::new();
    let mut idx = 0;

    while idx < len {
        let ch = chars[idx];

        if ch.is_whitespace() {
            idx += 1;
            continue;
        }

        // Line comment: // ...
        if ch == '/' && idx + 1 < len && chars[idx + 1] == '/' {
            idx += 2;
            while idx < len && chars[idx] != '\n' {
                idx += 1;
            }
            continue;
        }

        // Block comment: /* ... */
        if ch == '/' && idx + 1 < len && chars[idx + 1] == '*' {
            idx += 2;
            while idx + 1 < len && !(chars[idx] == '*' && chars[idx + 1] == '/') {
                idx += 1;
            }
            idx = (idx + 2).min(len);
            continue;
        }

        // String literal
        if ch == '"' {
            idx += 1;
            let mut literal = String::new();
            while idx < len && chars[idx] != '"' {
                if chars[idx] == '\\' && idx + 1 < len {
                    literal.push(chars[idx]);
                    literal.push(chars[idx + 1]);
                    idx += 2;
                } else {
                    literal.push(chars[idx]);
                    idx += 1;
                }
            }
            if idx < len && chars[idx] == '"' {
                idx += 1;
            }
            tokens.push(Tok::StrLit(literal));
            continue;
        }

        // Identifier or numeric literal
        if ch.is_alphanumeric() || ch == '_' {
            let start = idx;
            while idx < len && (chars[idx].is_alphanumeric() || chars[idx] == '_') {
                idx += 1;
            }
            let word: String = chars[start..idx].iter().collect();
            tokens.push(Tok::Ident(word));
            continue;
        }

        // Multi-char operators
        if idx + 1 < len {
            let next = chars[idx + 1];
            match (ch, next) {
                ('-', '>') => {
                    tokens.push(Tok::Arrow);
                    idx += 2;
                    continue;
                }
                (':', ':') => {
                    tokens.push(Tok::ColonColon);
                    idx += 2;
                    continue;
                }
                ('=', '=')
                | ('!', '=')
                | ('<', '=')
                | ('>', '=')
                | ('&', '&')
                | ('|', '|')
                | ('=', '>') => {
                    let mut op = String::with_capacity(2);
                    op.push(ch);
                    op.push(next);
                    tokens.push(Tok::Punct(op));
                    idx += 2;
                    continue;
                }
                _ => {}
            }
        }

        match ch {
            '{' => tokens.push(Tok::LBrace),
            '}' => tokens.push(Tok::RBrace),
            '(' => tokens.push(Tok::LParen),
            ')' => tokens.push(Tok::RParen),
            '[' => tokens.push(Tok::LBracket),
            ']' => tokens.push(Tok::RBracket),
            ';' => tokens.push(Tok::Semi),
            ',' => tokens.push(Tok::Comma),
            other => tokens.push(Tok::Punct(other.to_string())),
        }
        idx += 1;
    }

    tokens
}

fn extract_file_interface(source: &str) -> ExtractedInterface {
    let ast_hash = fnv1a_raw(b"AST", source);
    let tokens = tokenize(source);

    let mut sig_items: Vec<String> = Vec::new();
    let mut effect_items: Vec<String> = Vec::new();
    let mut proof_items: Vec<String> = Vec::new();
    let mut imports_set: BTreeSet<String> = BTreeSet::new();
    let mut declared_module: Option<String> = None;

    let mut idx = 0;
    while idx < tokens.len() {
        if tokens[idx].is_ident("module") {
            idx += 1;
            let mut mod_path = String::new();
            while idx < tokens.len()
                && !matches!(tokens[idx], Tok::Semi | Tok::LBrace | Tok::RBrace)
            {
                match &tokens[idx] {
                    Tok::Ident(s) => mod_path.push_str(s),
                    Tok::ColonColon => mod_path.push_str("::"),
                    Tok::Punct(p) if p == "." => mod_path.push('.'),
                    _ => break,
                }
                idx += 1;
            }
            if !mod_path.is_empty() {
                declared_module = Some(mod_path);
            }
            if idx < tokens.len() && matches!(tokens[idx], Tok::Semi) {
                idx += 1;
            }
            continue;
        }

        if tokens[idx].is_ident("use") {
            idx += 1;
            if idx < tokens.len() {
                if let Tok::StrLit(path_lit) = &tokens[idx] {
                    if !path_lit.is_empty() {
                        imports_set.insert(path_lit.clone());
                    }
                    idx += 1;
                } else {
                    let mut imp_path = String::new();
                    while idx < tokens.len()
                        && !matches!(tokens[idx], Tok::Semi | Tok::LBrace | Tok::RBrace)
                    {
                        match &tokens[idx] {
                            Tok::Ident(s) => imp_path.push_str(s),
                            Tok::ColonColon => imp_path.push_str("::"),
                            Tok::Punct(p) if p == "." || p == "/" => imp_path.push_str(p),
                            _ => break,
                        }
                        idx += 1;
                    }
                    let trimmed = imp_path.trim_end_matches("::").to_string();
                    if !trimmed.is_empty() {
                        imports_set.insert(trimmed);
                    }
                    if idx < tokens.len() && matches!(tokens[idx], Tok::LBrace) {
                        idx = skip_balanced_braces(&tokens, idx);
                    }
                }
            }
            if idx < tokens.len() && matches!(tokens[idx], Tok::Semi) {
                idx += 1;
            }
            continue;
        }

        if tokens[idx].is_ident("spec") {
            let (clause, next_idx) = collect_spec_item(&tokens, idx);
            if !clause.is_empty() {
                proof_items.push(clause);
            }
            idx = next_idx;
            continue;
        }

        if tokens[idx].is_ident("pub") {
            if idx + 1 < tokens.len() {
                if tokens[idx + 1].is_ident("fn") {
                    idx = parse_fn_decl(
                        &tokens,
                        idx,
                        true,
                        &mut sig_items,
                        &mut effect_items,
                        &mut proof_items,
                    );
                    continue;
                }
                if tokens[idx + 1].is_ident("type") || tokens[idx + 1].is_ident("effect") {
                    idx = parse_type_decl(&tokens, idx, true, &mut sig_items);
                    continue;
                }
                if tokens[idx + 1].is_ident("design") {
                    idx = parse_design_decl(
                        &tokens,
                        idx,
                        true,
                        &mut sig_items,
                        &mut effect_items,
                        &mut proof_items,
                    );
                    continue;
                }
            }
            idx += 1;
            continue;
        }

        if tokens[idx].is_ident("fn") {
            idx = parse_fn_decl(
                &tokens,
                idx,
                false,
                &mut sig_items,
                &mut effect_items,
                &mut proof_items,
            );
            continue;
        }

        if tokens[idx].is_ident("type") || tokens[idx].is_ident("effect") {
            idx = parse_type_decl(&tokens, idx, false, &mut sig_items);
            continue;
        }

        if tokens[idx].is_ident("design") {
            idx = parse_design_decl(
                &tokens,
                idx,
                false,
                &mut sig_items,
                &mut effect_items,
                &mut proof_items,
            );
            continue;
        }

        if matches!(tokens[idx], Tok::LBrace) {
            idx = skip_balanced_braces(&tokens, idx);
            continue;
        }

        idx += 1;
    }

    let sig_hash = fnv1a_domain(b"SIG", &sig_items);
    let effect_hash = fnv1a_domain(b"EFF", &effect_items);
    let proof_hash = fnv1a_domain(b"PRF", &proof_items);

    ExtractedInterface {
        hashes: InterfaceHashes {
            ast_hash,
            sig_hash,
            effect_hash,
            proof_hash,
        },
        imports: imports_set.into_iter().collect(),
        declared_module,
    }
}

fn parse_fn_decl(
    tokens: &[Tok],
    start: usize,
    is_pub: bool,
    sig_items: &mut Vec<String>,
    effect_items: &mut Vec<String>,
    proof_items: &mut Vec<String>,
) -> usize {
    let mut idx = start;
    let mut sig_buf = String::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if paren_depth == 0 && bracket_depth == 0 {
            if matches!(tok, Tok::LBrace | Tok::Semi) {
                break;
            }
            if tok.is_ident("with") {
                let (clause, next_idx) = collect_with_clause(tokens, idx);
                if !clause.is_empty() {
                    effect_items.push(clause);
                }
                idx = next_idx;
                continue;
            }
            if tok.is_ident("spec") {
                let (clause, next_idx) = collect_header_spec_clause(tokens, idx);
                if !clause.is_empty() {
                    proof_items.push(clause);
                }
                idx = next_idx;
                continue;
            }
        }

        match tok {
            Tok::LParen => paren_depth += 1,
            Tok::RParen => paren_depth = paren_depth.saturating_sub(1),
            Tok::LBracket => bracket_depth += 1,
            Tok::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }

        if is_pub {
            tok.push_canonical(&mut sig_buf);
        }
        idx += 1;
    }

    if is_pub && !sig_buf.is_empty() {
        sig_items.push(sig_buf);
    }

    if idx < tokens.len() && matches!(tokens[idx], Tok::LBrace) {
        skip_balanced_braces(tokens, idx)
    } else if idx < tokens.len() && matches!(tokens[idx], Tok::Semi) {
        idx + 1
    } else {
        idx
    }
}

fn parse_type_decl(
    tokens: &[Tok],
    start: usize,
    is_pub: bool,
    sig_items: &mut Vec<String>,
) -> usize {
    let mut idx = start;
    let mut sig_buf = String::new();

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if matches!(tok, Tok::LBrace) {
            let end_idx = skip_balanced_braces(tokens, idx);
            if is_pub {
                for inner in &tokens[idx..end_idx] {
                    inner.push_canonical(&mut sig_buf);
                }
            }
            idx = end_idx;
            if idx < tokens.len() && matches!(tokens[idx], Tok::Semi) {
                if is_pub {
                    tokens[idx].push_canonical(&mut sig_buf);
                }
                idx += 1;
            }
            break;
        }
        if is_pub {
            tok.push_canonical(&mut sig_buf);
        }
        idx += 1;
        if matches!(tok, Tok::Semi) {
            break;
        }
    }

    if is_pub && !sig_buf.is_empty() {
        sig_items.push(sig_buf);
    }

    idx
}

fn parse_design_decl(
    tokens: &[Tok],
    start: usize,
    is_pub: bool,
    sig_items: &mut Vec<String>,
    effect_items: &mut Vec<String>,
    proof_items: &mut Vec<String>,
) -> usize {
    let mut idx = start;
    let mut header_buf = String::new();

    while idx < tokens.len() && !matches!(tokens[idx], Tok::LBrace | Tok::Semi) {
        if tokens[idx].is_ident("with") {
            let (clause, next_idx) = collect_with_clause(tokens, idx);
            if !clause.is_empty() {
                effect_items.push(clause);
            }
            idx = next_idx;
            continue;
        }
        if tokens[idx].is_ident("spec") {
            let (clause, next_idx) = collect_header_spec_clause(tokens, idx);
            if !clause.is_empty() {
                proof_items.push(clause);
            }
            idx = next_idx;
            continue;
        }
        if is_pub {
            tokens[idx].push_canonical(&mut header_buf);
        }
        idx += 1;
    }

    if is_pub && !header_buf.is_empty() {
        sig_items.push(header_buf);
    }

    if idx >= tokens.len() {
        return idx;
    }

    if matches!(tokens[idx], Tok::Semi) {
        return idx + 1;
    }

    if !is_pub {
        return skip_balanced_braces(tokens, idx);
    }

    // Scan public design body: extract nested signatures, `with` clauses, and `spec` clauses
    // while skipping method implementation bodies.
    idx += 1; // consume opening `{`
    let mut member_buf = String::new();

    while idx < tokens.len() && !matches!(tokens[idx], Tok::RBrace) {
        if tokens[idx].is_ident("spec") {
            flush_member_sig(&mut member_buf, sig_items);
            let (clause, next_idx) = collect_spec_item(tokens, idx);
            if !clause.is_empty() {
                proof_items.push(clause);
            }
            idx = next_idx;
            continue;
        }

        if tokens[idx].is_ident("with") {
            flush_member_sig(&mut member_buf, sig_items);
            let (clause, next_idx) = collect_with_clause(tokens, idx);
            if !clause.is_empty() {
                effect_items.push(clause);
            }
            idx = next_idx;
            continue;
        }

        if tokens[idx].is_ident("pub") && idx + 1 < tokens.len() {
            if tokens[idx + 1].is_ident("fn") {
                flush_member_sig(&mut member_buf, sig_items);
                idx = parse_fn_decl(tokens, idx, true, sig_items, effect_items, proof_items);
                continue;
            }
            if tokens[idx + 1].is_ident("type") {
                flush_member_sig(&mut member_buf, sig_items);
                idx = parse_type_decl(tokens, idx, true, sig_items);
                continue;
            }
        }

        if tokens[idx].is_ident("fn") || tokens[idx].is_ident("on") {
            flush_member_sig(&mut member_buf, sig_items);
            idx = parse_fn_decl(tokens, idx, true, sig_items, effect_items, proof_items);
            continue;
        }

        if matches!(tokens[idx], Tok::LBrace) {
            flush_member_sig(&mut member_buf, sig_items);
            idx = skip_balanced_braces(tokens, idx);
            continue;
        }

        tokens[idx].push_canonical(&mut member_buf);
        if matches!(tokens[idx], Tok::Semi | Tok::Comma) {
            flush_member_sig(&mut member_buf, sig_items);
        }
        idx += 1;
    }

    flush_member_sig(&mut member_buf, sig_items);

    if idx < tokens.len() && matches!(tokens[idx], Tok::RBrace) {
        idx + 1
    } else {
        idx
    }
}

fn flush_member_sig(member_buf: &mut String, sig_items: &mut Vec<String>) {
    if !member_buf.is_empty() {
        sig_items.push(std::mem::take(member_buf));
    }
}

fn collect_with_clause(tokens: &[Tok], start: usize) -> (String, usize) {
    let mut idx = start;
    let mut buf = String::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if idx > start && paren_depth == 0 && bracket_depth == 0 {
            if matches!(tok, Tok::LBrace | Tok::RBrace | Tok::Semi | Tok::Arrow)
                || tok.is_ident("spec")
                || tok.is_ident("where")
                || tok.is_ident("with")
            {
                break;
            }
        }
        match tok {
            Tok::LParen => paren_depth += 1,
            Tok::RParen => paren_depth = paren_depth.saturating_sub(1),
            Tok::LBracket => bracket_depth += 1,
            Tok::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        tok.push_canonical(&mut buf);
        idx += 1;
    }

    (buf, idx)
}

fn collect_header_spec_clause(tokens: &[Tok], start: usize) -> (String, usize) {
    let mut idx = start;
    let mut buf = String::new();
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if idx > start && paren_depth == 0 && bracket_depth == 0 {
            if matches!(tok, Tok::LBrace | Tok::RBrace | Tok::Semi | Tok::Arrow)
                || tok.is_ident("with")
                || tok.is_ident("spec")
                || tok.is_ident("where")
            {
                break;
            }
        }
        match tok {
            Tok::LParen => paren_depth += 1,
            Tok::RParen => paren_depth = paren_depth.saturating_sub(1),
            Tok::LBracket => bracket_depth += 1,
            Tok::RBracket => bracket_depth = bracket_depth.saturating_sub(1),
            _ => {}
        }
        tok.push_canonical(&mut buf);
        idx += 1;
    }

    (buf, idx)
}

fn collect_spec_item(tokens: &[Tok], start: usize) -> (String, usize) {
    let mut idx = start;
    let mut buf = String::new();

    while idx < tokens.len() {
        let tok = &tokens[idx];
        if matches!(tok, Tok::LBrace) {
            let end_idx = skip_balanced_braces(tokens, idx);
            for inner in &tokens[idx..end_idx] {
                inner.push_canonical(&mut buf);
            }
            idx = end_idx;
            if idx < tokens.len() && matches!(tokens[idx], Tok::Semi) {
                idx += 1;
            }
            break;
        }
        if matches!(tok, Tok::RBrace) {
            break;
        }
        if matches!(tok, Tok::Semi) {
            idx += 1;
            break;
        }
        if idx > start
            && (tok.is_ident("pub")
                || tok.is_ident("fn")
                || tok.is_ident("type")
                || tok.is_ident("design")
                || tok.is_ident("spec")
                || tok.is_ident("with")
                || tok.is_ident("use")
                || tok.is_ident("module"))
        {
            break;
        }
        tok.push_canonical(&mut buf);
        idx += 1;
    }

    (buf, idx)
}

fn skip_balanced_braces(tokens: &[Tok], open_idx: usize) -> usize {
    if open_idx >= tokens.len() || !matches!(tokens[open_idx], Tok::LBrace) {
        return open_idx;
    }
    let mut depth: usize = 0;
    let mut idx = open_idx;
    while idx < tokens.len() {
        match tokens[idx] {
            Tok::LBrace => depth += 1,
            Tok::RBrace => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return idx + 1;
                }
            }
            _ => {}
        }
        idx += 1;
    }
    idx
}

fn canonical_module_keys(path: &str, declared_module: Option<&str>) -> Vec<String> {
    let mut keys = BTreeSet::new();
    let normalized = path.replace('\\', "/");
    let stripped_ext = normalized
        .strip_suffix(".gift")
        .unwrap_or(normalized.as_str());

    keys.insert(normalized.clone());
    keys.insert(stripped_ext.to_string());
    keys.insert(stripped_ext.replace('/', "::"));

    if let Some(stem) = stripped_ext.rsplit('/').next() {
        if !stem.is_empty() {
            keys.insert(stem.to_string());
        }
    }

    if let Some(mod_name) = declared_module {
        if !mod_name.is_empty() {
            keys.insert(mod_name.to_string());
        }
    }

    keys.into_iter().collect()
}

fn import_matches_target(import_spec: &str, target_keys: &[String]) -> bool {
    let normalized = import_spec
        .strip_prefix("crate::")
        .unwrap_or(import_spec)
        .trim_end_matches("::");

    for key in target_keys {
        if normalized == key || import_spec == key {
            return true;
        }
        if let Some(rest) = normalized.strip_prefix(key.as_str()) {
            if rest.starts_with("::") {
                return true;
            }
        }
    }
    false
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    const BASE_MATH: &str = r#"
module math;

pub fn fee(amount: i64) -> i64
    with Clock
    spec amount > 0
{
    let base = 10;
    return base + amount / 100;
}

fn private_helper(v: i64) -> i64 {
    return v * 2;
}
"#;

    const LEDGER_SRC: &str = r#"
module ledger;
use math::fee;

pub type Transfer {
    amount: i64,
    fee: i64,
}

pub fn apply_transfer(amount: i64) -> i64
    with Ledger, Clock
    spec amount > 0
{
    let f = fee(amount);
    return amount - f;
}
"#;

    const APP_SRC: &str = r#"
module app;
use ledger::apply_transfer;

pub fn run_app(amount: i64) -> i64
    with Ledger, Clock
{
    return apply_transfer(amount);
}
"#;

    const UNRELATED_SRC: &str = r#"
module metrics;

pub fn version() -> i64 {
    return 1;
}
"#;

    #[test]
    fn body_only_edit_triggers_early_cutoff_with_zero_downstream_recompiles() {
        let mut db = IncrementalDb::new();
        let s1 = db.set_file("src/math.gift", BASE_MATH);
        assert_eq!(s1.total_files, 1);
        assert_eq!(s1.recompiled, 1);
        assert_eq!(s1.early_cutoffs, 0);
        assert_eq!(s1.cache_hits, 0);

        let s2 = db.set_file("src/ledger.gift", LEDGER_SRC);
        assert_eq!(s2.total_files, 2);
        assert_eq!(s2.recompiled, 1);
        assert_eq!(s2.cache_hits, 1);

        let s3 = db.set_file("src/app.gift", APP_SRC);
        assert_eq!(s3.total_files, 3);
        assert_eq!(s3.recompiled, 1);
        assert_eq!(s3.cache_hits, 2);

        let s4 = db.set_file("src/metrics.gift", UNRELATED_SRC);
        assert_eq!(s4.total_files, 4);
        assert_eq!(s4.recompiled, 1);
        assert_eq!(s4.cache_hits, 3);

        let old_hashes = db.get_file("src/math.gift").expect("math exists").hashes;
        let ledger_before = db.compile_count("src/ledger.gift");
        let app_before = db.compile_count("src/app.gift");
        let metrics_before = db.compile_count("src/metrics.gift");

        // Edit ONLY the function body and private helper inside math.gift.
        let edited_math = r#"
module math;

pub fn fee(amount: i64) -> i64
    with Clock
    spec amount > 0
{
    // New body implementation + comment
    let base = 42;
    let bonus = private_helper(base);
    return bonus + amount / 50;
}

fn private_helper(v: i64) -> i64 {
    return v * 3 + 1;
}
"#;

        let stats = db.set_file("src/math.gift", edited_math);
        let new_hashes = db.get_file("src/math.gift").expect("math exists").hashes;

        assert_ne!(old_hashes.ast_hash, new_hashes.ast_hash);
        assert_eq!(old_hashes.sig_hash, new_hashes.sig_hash);
        assert_eq!(old_hashes.effect_hash, new_hashes.effect_hash);
        assert_eq!(old_hashes.proof_hash, new_hashes.proof_hash);
        assert!(old_hashes.is_early_cutoff(&new_hashes));
        assert_eq!(
            old_hashes.gfi1_interface_fingerprint(),
            new_hashes.gfi1_interface_fingerprint()
        );

        // Early Cutoff: ONLY math.gift recompiled, 0 downstream dependents recompiled!
        assert_eq!(stats.total_files, 4);
        assert_eq!(stats.recompiled, 1);
        assert_eq!(stats.early_cutoffs, 1);
        assert_eq!(stats.cache_hits, 3);
        assert_eq!(db.last_recompiled(), &["src/math.gift".to_string()]);

        assert_eq!(db.compile_count("src/math.gift"), 2);
        assert_eq!(db.compile_count("src/ledger.gift"), ledger_before);
        assert_eq!(db.compile_count("src/app.gift"), app_before);
        assert_eq!(db.compile_count("src/metrics.gift"), metrics_before);
    }

    #[test]
    fn signature_edit_invalidates_transitive_dependents_deterministically() {
        let mut db = IncrementalDb::new();
        db.set_file("src/math.gift", BASE_MATH);
        db.set_file("src/ledger.gift", LEDGER_SRC);
        db.set_file("src/app.gift", APP_SRC);
        db.set_file("src/metrics.gift", UNRELATED_SRC);

        let old_hashes = db.get_file("src/math.gift").expect("math exists").hashes;

        // Change public signature: parameter type i64 -> i128.
        let sig_changed_math = r#"
module math;

pub fn fee(amount: i128) -> i64
    with Clock
    spec amount > 0
{
    let base = 10;
    return base + amount / 100;
}
"#;

        let stats = db.set_file("src/math.gift", sig_changed_math);
        let new_hashes = db.get_file("src/math.gift").expect("math exists").hashes;

        assert_ne!(old_hashes.ast_hash, new_hashes.ast_hash);
        assert_ne!(old_hashes.sig_hash, new_hashes.sig_hash);
        assert_eq!(old_hashes.effect_hash, new_hashes.effect_hash);
        assert_eq!(old_hashes.proof_hash, new_hashes.proof_hash);
        assert!(old_hashes.interface_changed(&new_hashes));

        // math -> ledger -> app must all recompile; unrelated metrics stays cached.
        assert_eq!(stats.total_files, 4);
        assert_eq!(stats.recompiled, 3);
        assert_eq!(stats.early_cutoffs, 0);
        assert_eq!(stats.cache_hits, 1);
        assert_eq!(
            db.last_recompiled(),
            &[
                "src/app.gift".to_string(),
                "src/ledger.gift".to_string(),
                "src/math.gift".to_string(),
            ]
        );
        assert_eq!(db.compile_count("src/math.gift"), 2);
        assert_eq!(db.compile_count("src/ledger.gift"), 2);
        assert_eq!(db.compile_count("src/app.gift"), 2);
        assert_eq!(db.compile_count("src/metrics.gift"), 1);
    }

    #[test]
    fn effect_clause_and_proof_clause_edits_invalidate_dependents_independently() {
        let mut db = IncrementalDb::new();
        db.set_file("src/math.gift", BASE_MATH);
        db.set_file("src/ledger.gift", LEDGER_SRC);
        db.set_file("src/app.gift", APP_SRC);

        let before = db.get_file("src/math.gift").expect("math exists").hashes;

        // 1. Effect-only edit: `with Clock` -> `with Clock, Net`
        let effect_edited = r#"
module math;

pub fn fee(amount: i64) -> i64
    with Clock, Net
    spec amount > 0
{
    let base = 10;
    return base + amount / 100;
}
"#;
        let eff_stats = db.set_file("src/math.gift", effect_edited);
        let after_eff = db.get_file("src/math.gift").expect("math exists").hashes;

        assert_eq!(before.sig_hash, after_eff.sig_hash);
        assert_ne!(before.effect_hash, after_eff.effect_hash);
        assert_eq!(before.proof_hash, after_eff.proof_hash);
        assert_eq!(eff_stats.recompiled, 3);
        assert_eq!(eff_stats.early_cutoffs, 0);
        assert_eq!(eff_stats.cache_hits, 0);

        // 2. Proof-only edit: `spec amount > 0` -> `spec amount >= 100`
        let proof_edited = r#"
module math;

pub fn fee(amount: i64) -> i64
    with Clock, Net
    spec amount >= 100
{
    let base = 10;
    return base + amount / 100;
}
"#;
        let proof_stats = db.set_file("src/math.gift", proof_edited);
        let after_proof = db.get_file("src/math.gift").expect("math exists").hashes;

        assert_eq!(after_eff.sig_hash, after_proof.sig_hash);
        assert_eq!(after_eff.effect_hash, after_proof.effect_hash);
        assert_ne!(after_eff.proof_hash, after_proof.proof_hash);
        assert_eq!(proof_stats.recompiled, 3);
        assert_eq!(proof_stats.early_cutoffs, 0);
        assert_eq!(proof_stats.cache_hits, 0);
    }

    #[test]
    fn identical_source_is_full_cache_hit() {
        let mut db = IncrementalDb::new();
        db.set_file("src/math.gift", BASE_MATH);
        db.set_file("src/ledger.gift", LEDGER_SRC);

        let rev_before = db.global_rev();
        let stats = db.set_file("src/math.gift", BASE_MATH);

        assert_eq!(db.global_rev(), rev_before);
        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.recompiled, 0);
        assert_eq!(stats.early_cutoffs, 0);
        assert_eq!(stats.cache_hits, 2);
        assert!(db.last_recompiled().is_empty());
    }

    #[test]
    fn diamond_dependency_and_design_body_early_cutoff() {
        let mut db = IncrementalDb::new();

        let core_v1 = r#"
module core;

pub design Vault {
    balance: i64,
    pub fn deposit(delta: i64) -> i64
        with Ledger
        spec delta > 0
    {
        return balance + delta;
    }
}
"#;
        let left = "module left; use core; pub fn l(x: i64) -> i64 { return x; }";
        let right = "module right; use core; pub fn r(x: i64) -> i64 { return x; }";
        let top = "module top; use left; use right; pub fn t(x: i64) -> i64 { return l(x) + r(x); }";

        db.set_file("core.gift", core_v1);
        db.set_file("left.gift", left);
        db.set_file("right.gift", right);
        db.set_file("top.gift", top);

        // Body-only edit inside `pub design Vault` method triggers Early Cutoff.
        let core_v2 = r#"
module core;

pub design Vault {
    balance: i64,
    pub fn deposit(delta: i64) -> i64
        with Ledger
        spec delta > 0
    {
        let next = balance + delta + 0;
        return next;
    }
}
"#;
        let cutoff_stats = db.set_file("core.gift", core_v2);
        assert_eq!(cutoff_stats.recompiled, 1);
        assert_eq!(cutoff_stats.early_cutoffs, 1);
        assert_eq!(cutoff_stats.cache_hits, 3);

        // Public design state field edit invalidates diamond once per node (4 total).
        let core_v3 = r#"
module core;

pub design Vault {
    balance: i128,
    pub fn deposit(delta: i64) -> i64
        with Ledger
        spec delta > 0
    {
        let next = balance + delta;
        return next;
    }
}
"#;
        let inv_stats = db.set_file("core.gift", core_v3);
        assert_eq!(inv_stats.total_files, 4);
        assert_eq!(inv_stats.recompiled, 4);
        assert_eq!(inv_stats.early_cutoffs, 0);
        assert_eq!(inv_stats.cache_hits, 0);
        assert_eq!(db.compile_count("top.gift"), 2);
    }

    #[test]
    fn cyclic_imports_terminate_cleanly() {
        let mut db = IncrementalDb::new();
        db.set_file("a.gift", "use b; pub fn fa(x: i64) -> i64 { return x; }");
        db.set_file("b.gift", "use a; pub fn fb(x: i64) -> i64 { return x; }");

        let stats = db.set_file("a.gift", "use b; pub fn fa(x: i128) -> i128 { return x; }");
        assert_eq!(stats.total_files, 2);
        assert_eq!(stats.recompiled, 2);
        assert_eq!(stats.early_cutoffs, 0);
        assert_eq!(stats.cache_hits, 0);
    }
}
