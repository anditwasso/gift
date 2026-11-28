// SPDX-License-Identifier: MPL-2.0
// @spec(ADR-074, EXTERNAL_REPO_LIFTING_AND_BENCHMARK_PLAYBOOK)
#![forbid(unsafe_code)]

//! Multi-file large-project compiler workspace resolver and persistent incremental cache.
//!
//! Provides three deterministic, zero-unsafe subsystems using `BTreeMap`/`BTreeSet` exclusively:
//! 1. **MVS Package & Lockfile Resolver (`gift.toml` + `gift.lock`)**:
//!    Minimal Version Selection over [`SemVer`], deterministic cycle detection returning the exact
//!    cycle path, Kahn topological build ordering, and content-addressed `blake3_hex` lockfile
//!    digests over canonical sorted entries.
//! 2. **Cross-File Multi-Package Module & Symbol Visibility Resolver**:
//!    Indexes exported symbols (`type`, `fn`, `port`, `unit`) across `.gift` files, resolves
//!    qualified cross-file imports with visibility enforcement (`Public` / `Package` / `Private`),
//!    and deterministically rejects duplicate exports, unresolved symbols, and cyclic imports.
//! 3. **Persistent On-Disk Incremental Cache (`DiskIncrementalCache`)**:
//!    Content-addressed `(file_path -> input_hash, interface_hash, artifact_hash)` cache stored as
//!    canonical JSON via atomic write-to-temp + rename, supporting Salsa-style early-cutoff where
//!    body-only edits that preserve `interface_hash` do not invalidate downstream dependents.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Current canonical `gift.lock` schema version.
pub const LOCKFILE_FORMAT_VERSION: u32 = 1;

/// Current canonical on-disk incremental cache schema version.
pub const CACHE_SCHEMA_VERSION: u32 = 1;

// ============================================================================
// 0. Deterministic Cryptographic BLAKE3-256 Content-Addressed Hashing
// ============================================================================

/// Computes the 64-character lowercase hex BLAKE3-256 digest of `bytes`.
pub fn blake3_hex(bytes: &[u8]) -> String {
    blake3::hash(bytes).to_hex().to_string()
}

struct Blake3DomainStream {
    hasher: blake3::Hasher,
}

impl Blake3DomainStream {
    fn new(domain: &[u8]) -> Self {
        let mut s = Self {
            hasher: blake3::Hasher::new(),
        };
        s.update_bytes(domain);
        s
    }

    fn update_raw(&mut self, bytes: &[u8]) {
        self.hasher.update(bytes);
    }

    fn update_u64(&mut self, value: u64) {
        self.update_raw(&value.to_le_bytes());
    }

    fn update_bytes(&mut self, bytes: &[u8]) {
        self.update_u64(bytes.len() as u64);
        self.update_raw(bytes);
    }

    fn update_str(&mut self, text: &str) {
        self.update_bytes(text.as_bytes());
    }

    fn finish_hex(self) -> String {
        self.hasher.finalize().to_hex().to_string()
    }
}

// ============================================================================
// 1. Deterministic MVS Package & Lockfile Resolver (`gift.toml` + `gift.lock`)
// ============================================================================

/// Semantic version `(major, minor, patch)` with total lexicographical ordering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl SemVer {
    /// Creates a new `SemVer`.
    pub const fn new(major: u64, minor: u64, patch: u64) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Parses a strict `"major.minor.patch"` semantic version string.
    pub fn parse(input: &str) -> Result<Self, ResolveError> {
        let trimmed = input.trim();
        let mut parts = trimmed.split('.');
        let major_s = parts
            .next()
            .ok_or_else(|| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        let minor_s = parts
            .next()
            .ok_or_else(|| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        let patch_s = parts
            .next()
            .ok_or_else(|| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        if parts.next().is_some() {
            return Err(ResolveError::InvalidSemVer(trimmed.to_string()));
        }
        let major = major_s
            .parse::<u64>()
            .map_err(|_| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        let minor = minor_s
            .parse::<u64>()
            .map_err(|_| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        let patch = patch_s
            .parse::<u64>()
            .map_err(|_| ResolveError::InvalidSemVer(trimmed.to_string()))?;
        Ok(Self {
            major,
            minor,
            patch,
        })
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parsed representation of a package's `gift.toml` manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageManifest {
    pub name: String,
    pub version: SemVer,
    /// Minimum required versions per direct dependency (MVS lower bounds).
    pub dependencies: BTreeMap<String, SemVer>,
    /// Content digest of the package source archive or tree.
    pub source_digest: String,
}

impl PackageManifest {
    /// Constructs a new package manifest with an explicit source digest.
    pub fn new(
        name: impl Into<String>,
        version: SemVer,
        dependencies: BTreeMap<String, SemVer>,
        source_digest: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            version,
            dependencies,
            source_digest: source_digest.into(),
        }
    }

    /// Parses a minimal `gift.toml` manifest containing `[package]` and `[dependencies]` sections.
    pub fn parse_gift_toml(input: &str) -> Result<Self, ResolveError> {
        let mut section = String::new();
        let mut name: Option<String> = None;
        let mut version: Option<SemVer> = None;
        let mut source_digest: Option<String> = None;
        let mut dependencies = BTreeMap::new();

        for (line_idx, raw_line) in input.lines().enumerate() {
            let line = match raw_line.split_once('#') {
                Some((before, _)) => before.trim(),
                None => raw_line.trim(),
            };
            if line.is_empty() {
                continue;
            }
            if let Some(inner) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
                section = inner.trim().to_string();
                continue;
            }
            let (raw_key, raw_val) =
                line.split_once('=')
                    .ok_or_else(|| ResolveError::ManifestParseError {
                        line: line_idx + 1,
                        detail: format!("expected key = value, got `{line}`"),
                    })?;
            let key = raw_key.trim();
            let val = parse_toml_string(raw_val.trim()).ok_or_else(|| {
                ResolveError::ManifestParseError {
                    line: line_idx + 1,
                    detail: format!("expected quoted string value for `{key}`"),
                }
            })?;

            match section.as_str() {
                "package" => match key {
                    "name" => name = Some(val),
                    "version" => version = Some(SemVer::parse(&val)?),
                    "source_digest" => source_digest = Some(val),
                    other => {
                        return Err(ResolveError::ManifestParseError {
                            line: line_idx + 1,
                            detail: format!("unknown [package] key `{other}`"),
                        });
                    }
                },
                "dependencies" => {
                    let dep_ver = SemVer::parse(&val)?;
                    dependencies.insert(key.to_string(), dep_ver);
                }
                other => {
                    return Err(ResolveError::ManifestParseError {
                        line: line_idx + 1,
                        detail: format!("unsupported section `[{other}]`"),
                    });
                }
            }
        }

        let pkg_name = name.ok_or_else(|| ResolveError::ManifestParseError {
            line: 0,
            detail: "missing [package].name".to_string(),
        })?;
        let pkg_version = version.ok_or_else(|| ResolveError::ManifestParseError {
            line: 0,
            detail: "missing [package].version".to_string(),
        })?;
        let digest = source_digest
            .unwrap_or_else(|| blake3_hex(format!("{pkg_name}@{pkg_version}").as_bytes()));

        Ok(Self {
            name: pkg_name,
            version: pkg_version,
            dependencies,
            source_digest: digest,
        })
    }
}

fn parse_toml_string(raw: &str) -> Option<String> {
    raw.strip_prefix('"')
        .and_then(|s| s.strip_suffix('"'))
        .map(str::to_string)
}

/// Errors produced by MVS package resolution and lockfile validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    InvalidSemVer(String),
    ManifestParseError {
        line: usize,
        detail: String,
    },
    UnsatisfiedDependency {
        requester: String,
        dependency: String,
        required: SemVer,
    },
    DependencyCycle {
        cycle: Vec<String>,
    },
}

impl fmt::Display for ResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidSemVer(s) => write!(f, "invalid semver: `{s}`"),
            Self::ManifestParseError { line, detail } => {
                write!(f, "gift.toml parse error at line {line}: {detail}")
            }
            Self::UnsatisfiedDependency {
                requester,
                dependency,
                required,
            } => write!(
                f,
                "package `{requester}` requires `{dependency} >= {required}`, no matching version in registry"
            ),
            Self::DependencyCycle { cycle } => {
                write!(f, "dependency cycle detected: {}", cycle.join(" -> "))
            }
        }
    }
}

impl std::error::Error for ResolveError {}

/// Single resolved package entry inside `gift.lock`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LockEntry {
    pub name: String,
    pub version: SemVer,
    pub source_digest: String,
    pub dependencies: BTreeMap<String, SemVer>,
}

/// Deterministic `gift.lock` resolution output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lockfile {
    pub format_version: u32,
    pub root_package: String,
    pub root_version: SemVer,
    /// Canonical sorted entries keyed by package name.
    pub packages: BTreeMap<String, LockEntry>,
    /// Topological build order (dependencies before dependents).
    pub build_order: Vec<String>,
    /// Content-addressed BLAKE3-256 hex digest over canonical sorted entries.
    pub lockfile_digest: String,
}

impl Lockfile {
    /// Recomputes the canonical BLAKE3-256 hex digest over all sorted entries.
    pub fn compute_digest(&self) -> String {
        let mut h = Blake3DomainStream::new(b"gift.lock.v1");
        h.update_u64(u64::from(self.format_version));
        h.update_str(&self.root_package);
        h.update_u64(self.root_version.major);
        h.update_u64(self.root_version.minor);
        h.update_u64(self.root_version.patch);
        h.update_u64(self.packages.len() as u64);
        for (pkg_name, entry) in &self.packages {
            h.update_str(pkg_name);
            h.update_str(&entry.name);
            h.update_u64(entry.version.major);
            h.update_u64(entry.version.minor);
            h.update_u64(entry.version.patch);
            h.update_str(&entry.source_digest);
            h.update_u64(entry.dependencies.len() as u64);
            for (dep_name, dep_ver) in &entry.dependencies {
                h.update_str(dep_name);
                h.update_u64(dep_ver.major);
                h.update_u64(dep_ver.minor);
                h.update_u64(dep_ver.patch);
            }
        }
        h.update_u64(self.build_order.len() as u64);
        for item in &self.build_order {
            h.update_str(item);
        }
        h.finish_hex()
    }

    /// Verifies that `self.lockfile_digest` matches the recomputed canonical digest.
    pub fn verify_digest(&self) -> bool {
        self.lockfile_digest == self.compute_digest()
    }

    /// Renders a deterministic canonical `gift.lock` textual representation.
    pub fn to_canonical_text(&self) -> String {
        let mut out = String::new();
        out.push_str(&format!("format_version = {}\n", self.format_version));
        out.push_str(&format!("root_package = \"{}\"\n", self.root_package));
        out.push_str(&format!("root_version = \"{}\"\n", self.root_version));
        out.push_str(&format!("lockfile_digest = \"{}\"\n", self.lockfile_digest));
        for entry in self.packages.values() {
            out.push_str("\n[[package]]\n");
            out.push_str(&format!("name = \"{}\"\n", entry.name));
            out.push_str(&format!("version = \"{}\"\n", entry.version));
            out.push_str(&format!("source_digest = \"{}\"\n", entry.source_digest));
            for (dep_name, dep_ver) in &entry.dependencies {
                out.push_str(&format!("dep.{dep_name} = \"{dep_ver}\"\n"));
            }
        }
        out
    }
}

/// Deterministic Minimal Version Selection (MVS) registry and resolver.
#[derive(Debug, Default, Clone)]
pub struct MvsResolver {
    registry: BTreeMap<String, BTreeMap<SemVer, PackageManifest>>,
}

impl MvsResolver {
    /// Creates an empty package registry.
    pub fn new() -> Self {
        Self {
            registry: BTreeMap::new(),
        }
    }

    /// Registers a package version manifest in the deterministic index.
    pub fn register(&mut self, manifest: PackageManifest) {
        self.registry
            .entry(manifest.name.clone())
            .or_default()
            .insert(manifest.version, manifest);
    }

    /// Returns the minimal published version of `name` that satisfies `>= min_version`.
    pub fn min_satisfying(&self, name: &str, min_version: SemVer) -> Option<&PackageManifest> {
        let versions = self.registry.get(name)?;
        versions
            .range(min_version..)
            .next()
            .map(|(_, manifest)| manifest)
    }

    /// Resolves `root` using Minimal Version Selection, checks for cycles, computes a deterministic
    /// Kahn topological build order, and emits a content-addressed [`Lockfile`].
    pub fn resolve(&self, root: &PackageManifest) -> Result<Lockfile, ResolveError> {
        // Phase 1: Monotone MVS fixed-point version selection.
        let mut selected: BTreeMap<String, SemVer> = BTreeMap::new();
        selected.insert(root.name.clone(), root.version);

        for (dep_name, req_ver) in &root.dependencies {
            if dep_name == &root.name {
                return Err(ResolveError::DependencyCycle {
                    cycle: vec![root.name.clone(), root.name.clone()],
                });
            }
            let chosen = self.min_satisfying(dep_name, *req_ver).ok_or_else(|| {
                ResolveError::UnsatisfiedDependency {
                    requester: root.name.clone(),
                    dependency: dep_name.clone(),
                    required: *req_ver,
                }
            })?;
            bump_selected(&mut selected, dep_name, chosen.version);
        }

        loop {
            let mut changed = false;
            let snapshot: Vec<(String, SemVer)> =
                selected.iter().map(|(k, v)| (k.clone(), *v)).collect();

            for (pkg_name, pkg_ver) in snapshot {
                let manifest = if pkg_name == root.name && pkg_ver == root.version {
                    root
                } else {
                    match self.registry.get(&pkg_name).and_then(|m| m.get(&pkg_ver)) {
                        Some(m) => m,
                        None => continue,
                    }
                };

                for (dep_name, req_ver) in &manifest.dependencies {
                    if dep_name == &root.name {
                        continue;
                    }
                    let chosen = self.min_satisfying(dep_name, *req_ver).ok_or_else(|| {
                        ResolveError::UnsatisfiedDependency {
                            requester: pkg_name.clone(),
                            dependency: dep_name.clone(),
                            required: *req_ver,
                        }
                    })?;
                    if bump_selected(&mut selected, dep_name, chosen.version) {
                        changed = true;
                    }
                }
            }

            if !changed {
                break;
            }
        }

        // Phase 2: Prune to packages reachable from `root` under the final MVS versions.
        let mut reachable: BTreeSet<String> = BTreeSet::new();
        let mut worklist: Vec<String> = vec![root.name.clone()];
        let mut adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

        while let Some(current) = worklist.pop() {
            if !reachable.insert(current.clone()) {
                continue;
            }
            let manifest = if current == root.name {
                root
            } else {
                let ver =
                    *selected
                        .get(&current)
                        .ok_or_else(|| ResolveError::UnsatisfiedDependency {
                            requester: root.name.clone(),
                            dependency: current.clone(),
                            required: SemVer::new(0, 0, 0),
                        })?;
                self.registry
                    .get(&current)
                    .and_then(|versions| versions.get(&ver))
                    .ok_or_else(|| ResolveError::UnsatisfiedDependency {
                        requester: root.name.clone(),
                        dependency: current.clone(),
                        required: ver,
                    })?
            };
            let deps_set = adj.entry(current.clone()).or_default();
            for dep_name in manifest.dependencies.keys() {
                deps_set.insert(dep_name.clone());
                if !reachable.contains(dep_name) {
                    worklist.push(dep_name.clone());
                }
            }
        }

        // Phase 3: Deterministic DFS cycle detection returning exact cycle path.
        if let Some(cycle) = detect_cycle_dfs(&adj, Some(&root.name)) {
            return Err(ResolveError::DependencyCycle { cycle });
        }

        // Phase 4: Deterministic Kahn topological sort (dependencies before dependents).
        let build_order = kahn_topo_sort(&adj);

        // Phase 5: Assemble canonical sorted LockEntry map and compute content-addressed digest.
        let mut packages = BTreeMap::new();
        for pkg_name in &reachable {
            let manifest = if pkg_name == &root.name {
                root
            } else {
                let ver =
                    *selected
                        .get(pkg_name)
                        .ok_or_else(|| ResolveError::UnsatisfiedDependency {
                            requester: root.name.clone(),
                            dependency: pkg_name.clone(),
                            required: SemVer::new(0, 0, 0),
                        })?;
                self.registry
                    .get(pkg_name)
                    .and_then(|versions| versions.get(&ver))
                    .ok_or_else(|| ResolveError::UnsatisfiedDependency {
                        requester: root.name.clone(),
                        dependency: pkg_name.clone(),
                        required: ver,
                    })?
            };
            let mut resolved_deps = BTreeMap::new();
            for dep_name in manifest.dependencies.keys() {
                if let Some(dep_ver) = selected.get(dep_name) {
                    resolved_deps.insert(dep_name.clone(), *dep_ver);
                }
            }
            packages.insert(
                pkg_name.clone(),
                LockEntry {
                    name: manifest.name.clone(),
                    version: manifest.version,
                    source_digest: manifest.source_digest.clone(),
                    dependencies: resolved_deps,
                },
            );
        }

        let mut lockfile = Lockfile {
            format_version: LOCKFILE_FORMAT_VERSION,
            root_package: root.name.clone(),
            root_version: root.version,
            packages,
            build_order,
            lockfile_digest: String::new(),
        };
        lockfile.lockfile_digest = lockfile.compute_digest();
        Ok(lockfile)
    }
}

fn bump_selected(selected: &mut BTreeMap<String, SemVer>, name: &str, candidate: SemVer) -> bool {
    match selected.get(name) {
        Some(existing) if *existing >= candidate => false,
        _ => {
            selected.insert(name.to_string(), candidate);
            true
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DfsColor {
    Unvisited,
    Visiting,
    Visited,
}

fn detect_cycle_dfs(
    adj: &BTreeMap<String, BTreeSet<String>>,
    preferred_start: Option<&str>,
) -> Option<Vec<String>> {
    let mut colors: BTreeMap<String, DfsColor> = BTreeMap::new();
    let mut stack: Vec<String> = Vec::new();

    if let Some(start) = preferred_start
        && adj.contains_key(start)
        && let Some(cycle) = dfs_visit(start, adj, &mut colors, &mut stack)
    {
        return Some(cycle);
    }

    for node in adj.keys() {
        let color = colors.get(node).copied().unwrap_or(DfsColor::Unvisited);
        if color == DfsColor::Unvisited
            && let Some(cycle) = dfs_visit(node, adj, &mut colors, &mut stack)
        {
            return Some(cycle);
        }
    }
    None
}

fn dfs_visit(
    node: &str,
    adj: &BTreeMap<String, BTreeSet<String>>,
    colors: &mut BTreeMap<String, DfsColor>,
    stack: &mut Vec<String>,
) -> Option<Vec<String>> {
    colors.insert(node.to_string(), DfsColor::Visiting);
    stack.push(node.to_string());

    if let Some(neighbors) = adj.get(node) {
        for next in neighbors {
            match colors.get(next).copied().unwrap_or(DfsColor::Unvisited) {
                DfsColor::Visiting => {
                    let start_idx = stack.iter().position(|item| item == next).unwrap_or(0);
                    let mut cycle = stack.get(start_idx..).unwrap_or_default().to_vec();
                    cycle.push(next.clone());
                    return Some(cycle);
                }
                DfsColor::Unvisited => {
                    if let Some(cycle) = dfs_visit(next, adj, colors, stack) {
                        return Some(cycle);
                    }
                }
                DfsColor::Visited => {}
            }
        }
    }

    stack.pop();
    colors.insert(node.to_string(), DfsColor::Visited);
    None
}

/// Deterministic Kahn topological sort where every dependency appears before its dependents.
fn kahn_topo_sort(deps_of: &BTreeMap<String, BTreeSet<String>>) -> Vec<String> {
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for (node, deps) in deps_of {
        in_degree.entry(node.clone()).or_insert(0);
        for dep in deps {
            if deps_of.contains_key(dep) {
                *in_degree.entry(node.clone()).or_insert(0) += 1;
                dependents
                    .entry(dep.clone())
                    .or_default()
                    .insert(node.clone());
            }
        }
    }

    let mut ready: BTreeSet<String> = BTreeSet::new();
    for (node, deg) in &in_degree {
        if *deg == 0 {
            ready.insert(node.clone());
        }
    }

    let mut order = Vec::with_capacity(deps_of.len());
    while let Some(node) = ready.pop_first() {
        order.push(node.clone());
        if let Some(users) = dependents.get(&node) {
            for user in users {
                if let Some(deg) = in_degree.get_mut(user) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(user.clone());
                    }
                }
            }
        }
    }

    order
}

// ============================================================================
// 2. Cross-File Multi-Package Module & Symbol Visibility Resolver
// ============================================================================

/// Kind of exported Gift declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum SymbolKind {
    Type,
    Fn,
    Port,
    Unit,
}

impl SymbolKind {
    fn tag(self) -> &'static str {
        match self {
            Self::Type => "type",
            Self::Fn => "fn",
            Self::Port => "port",
            Self::Unit => "unit",
        }
    }
}

/// Visibility level of an exported symbol across files and packages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Visibility {
    Public,
    Package,
    Private,
}

impl Visibility {
    fn tag(self) -> &'static str {
        match self {
            Self::Public => "pub",
            Self::Package => "pkg",
            Self::Private => "priv",
        }
    }
}

/// Exported symbol declaration inside a `.gift` source module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ExportedSymbol {
    pub name: String,
    pub kind: SymbolKind,
    pub visibility: Visibility,
    /// Canonical public signature text (participates in `interface_hash`).
    pub signature: String,
}

/// Qualified cross-file symbol import inside a `.gift` source module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ModuleImport {
    pub target_module: String,
    pub symbol_name: String,
    pub alias: Option<String>,
}

/// Representation of a single `.gift` file in a multi-package workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GiftSourceModule {
    pub package_name: String,
    pub module_path: String,
    pub file_path: String,
    pub exports: Vec<ExportedSymbol>,
    pub imports: Vec<ModuleImport>,
    /// Implementation body (changes here affect `input_hash` but NOT `interface_hash`).
    pub body_source: String,
}

impl GiftSourceModule {
    /// Computes the content-addressed `interface_hash` solely from non-private exported symbols
    /// (sorted canonically by symbol name), enabling Salsa-style early-cutoff.
    pub fn interface_hash(&self) -> String {
        let mut canonical_exports: BTreeMap<&str, &ExportedSymbol> = BTreeMap::new();
        for sym in &self.exports {
            if sym.visibility != Visibility::Private {
                canonical_exports.insert(&sym.name, sym);
            }
        }
        let mut h = Blake3DomainStream::new(b"gift.module.interface.v1");
        h.update_str(&self.package_name);
        h.update_str(&self.module_path);
        h.update_u64(canonical_exports.len() as u64);
        for (name, sym) in canonical_exports {
            h.update_str(name);
            h.update_str(sym.kind.tag());
            h.update_str(sym.visibility.tag());
            h.update_str(&sym.signature);
        }
        h.finish_hex()
    }

    /// Computes the content-addressed `input_hash` covering exports, imports, and `body_source`.
    pub fn input_hash(&self) -> String {
        let mut h = Blake3DomainStream::new(b"gift.module.input.v1");
        h.update_str(&self.package_name);
        h.update_str(&self.module_path);
        h.update_str(&self.file_path);
        let mut sorted_exports = self.exports.clone();
        sorted_exports.sort();
        h.update_u64(sorted_exports.len() as u64);
        for sym in &sorted_exports {
            h.update_str(&sym.name);
            h.update_str(sym.kind.tag());
            h.update_str(sym.visibility.tag());
            h.update_str(&sym.signature);
        }
        let mut sorted_imports = self.imports.clone();
        sorted_imports.sort();
        h.update_u64(sorted_imports.len() as u64);
        for imp in &sorted_imports {
            h.update_str(&imp.target_module);
            h.update_str(&imp.symbol_name);
            if let Some(alias) = &imp.alias {
                h.update_u64(1);
                h.update_str(alias);
            } else {
                h.update_u64(0);
            }
        }
        h.update_str(&self.body_source);
        h.finish_hex()
    }
}

/// Resolved cross-file import binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ResolvedSymbolRef {
    pub importing_module: String,
    pub local_name: String,
    pub target_package: String,
    pub target_module: String,
    pub target_file: String,
    pub symbol_name: String,
    pub kind: SymbolKind,
    pub visibility: Visibility,
}

/// Errors produced during cross-file module and symbol resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceSymbolError {
    DuplicateModule {
        module_path: String,
        first_file: String,
        second_file: String,
    },
    DuplicateExport {
        module_path: String,
        symbol_name: String,
    },
    UnresolvedModule {
        importing_module: String,
        target_module: String,
    },
    UnresolvedSymbol {
        importing_module: String,
        target_module: String,
        symbol_name: String,
    },
    VisibilityViolation {
        importing_module: String,
        importing_package: String,
        target_module: String,
        target_package: String,
        symbol_name: String,
        visibility: Visibility,
    },
    CyclicModuleImport {
        cycle: Vec<String>,
    },
}

impl fmt::Display for WorkspaceSymbolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateModule {
                module_path,
                first_file,
                second_file,
            } => write!(
                f,
                "duplicate module `{module_path}` defined in both `{first_file}` and `{second_file}`"
            ),
            Self::DuplicateExport {
                module_path,
                symbol_name,
            } => write!(
                f,
                "duplicate exported symbol `{symbol_name}` in module `{module_path}`"
            ),
            Self::UnresolvedModule {
                importing_module,
                target_module,
            } => write!(
                f,
                "module `{importing_module}` imports unknown module `{target_module}`"
            ),
            Self::UnresolvedSymbol {
                importing_module,
                target_module,
                symbol_name,
            } => write!(
                f,
                "module `{importing_module}` imports unknown symbol `{target_module}::{symbol_name}`"
            ),
            Self::VisibilityViolation {
                importing_module,
                importing_package,
                target_module,
                target_package,
                symbol_name,
                visibility,
            } => write!(
                f,
                "module `{importing_module}` (package `{importing_package}`) cannot access {:?} symbol `{target_module}::{symbol_name}` from package `{target_package}`",
                visibility
            ),
            Self::CyclicModuleImport { cycle } => {
                write!(f, "cyclic module import detected: {}", cycle.join(" -> "))
            }
        }
    }
}

impl std::error::Error for WorkspaceSymbolError {}

/// Fully resolved multi-file workspace symbol table and module dependency graph.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedWorkspaceGraph {
    pub modules: BTreeMap<String, GiftSourceModule>,
    pub symbol_index: BTreeMap<String, BTreeMap<String, ExportedSymbol>>,
    pub resolved_imports: BTreeMap<String, Vec<ResolvedSymbolRef>>,
    /// Deterministic topological compilation order (imported modules before importers).
    pub topo_order: Vec<String>,
    /// Reverse adjacency map: `module_path -> direct importing modules`.
    pub reverse_deps: BTreeMap<String, BTreeSet<String>>,
}

/// Resolves all cross-file symbols, visibility rules, and module import cycles deterministically.
pub struct WorkspaceSymbolResolver;

impl WorkspaceSymbolResolver {
    /// Indexes all `.gift` modules, checks for duplicate modules/exports, detects cyclic module
    /// imports, and resolves every qualified import with visibility checks.
    pub fn resolve_workspace(
        source_modules: &[GiftSourceModule],
    ) -> Result<ResolvedWorkspaceGraph, WorkspaceSymbolError> {
        let mut modules: BTreeMap<String, GiftSourceModule> = BTreeMap::new();
        for module in source_modules {
            if let Some(existing) = modules.get(&module.module_path) {
                return Err(WorkspaceSymbolError::DuplicateModule {
                    module_path: module.module_path.clone(),
                    first_file: existing.file_path.clone(),
                    second_file: module.file_path.clone(),
                });
            }
            modules.insert(module.module_path.clone(), module.clone());
        }

        // Index exported symbols per module and reject duplicate exports.
        let mut symbol_index: BTreeMap<String, BTreeMap<String, ExportedSymbol>> = BTreeMap::new();
        for (mod_path, module) in &modules {
            let mut mod_symbols: BTreeMap<String, ExportedSymbol> = BTreeMap::new();
            for sym in &module.exports {
                if mod_symbols.contains_key(&sym.name) {
                    return Err(WorkspaceSymbolError::DuplicateExport {
                        module_path: mod_path.clone(),
                        symbol_name: sym.name.clone(),
                    });
                }
                mod_symbols.insert(sym.name.clone(), sym.clone());
            }
            symbol_index.insert(mod_path.clone(), mod_symbols);
        }

        // Build module dependency adjacency graph and validate target modules exist.
        let mut deps_adj: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        let mut reverse_deps: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for mod_path in modules.keys() {
            deps_adj.insert(mod_path.clone(), BTreeSet::new());
            reverse_deps.insert(mod_path.clone(), BTreeSet::new());
        }

        for (mod_path, module) in &modules {
            for imp in &module.imports {
                if !modules.contains_key(&imp.target_module) {
                    return Err(WorkspaceSymbolError::UnresolvedModule {
                        importing_module: mod_path.clone(),
                        target_module: imp.target_module.clone(),
                    });
                }
                if let Some(deps) = deps_adj.get_mut(mod_path) {
                    deps.insert(imp.target_module.clone());
                }
                if let Some(rev) = reverse_deps.get_mut(&imp.target_module) {
                    rev.insert(mod_path.clone());
                }
            }
        }

        // Deterministic DFS cycle detection on module imports.
        if let Some(cycle) = detect_cycle_dfs(&deps_adj, None) {
            return Err(WorkspaceSymbolError::CyclicModuleImport { cycle });
        }

        // Deterministic Kahn topological order (dependencies before dependents).
        let topo_order = kahn_topo_sort(&deps_adj);

        // Resolve qualified imports and enforce visibility rules.
        let mut resolved_imports: BTreeMap<String, Vec<ResolvedSymbolRef>> = BTreeMap::new();
        for (mod_path, module) in &modules {
            let mut refs = Vec::with_capacity(module.imports.len());
            for imp in &module.imports {
                let target_mod = modules.get(&imp.target_module).ok_or_else(|| {
                    WorkspaceSymbolError::UnresolvedModule {
                        importing_module: mod_path.clone(),
                        target_module: imp.target_module.clone(),
                    }
                })?;
                let target_sym = symbol_index
                    .get(&imp.target_module)
                    .and_then(|mod_syms| mod_syms.get(&imp.symbol_name))
                    .ok_or_else(|| WorkspaceSymbolError::UnresolvedSymbol {
                        importing_module: mod_path.clone(),
                        target_module: imp.target_module.clone(),
                        symbol_name: imp.symbol_name.clone(),
                    })?;

                let allowed = match target_sym.visibility {
                    Visibility::Public => true,
                    Visibility::Package => module.package_name == target_mod.package_name,
                    Visibility::Private => module.module_path == target_mod.module_path,
                };
                if !allowed {
                    return Err(WorkspaceSymbolError::VisibilityViolation {
                        importing_module: mod_path.clone(),
                        importing_package: module.package_name.clone(),
                        target_module: target_mod.module_path.clone(),
                        target_package: target_mod.package_name.clone(),
                        symbol_name: target_sym.name.clone(),
                        visibility: target_sym.visibility,
                    });
                }

                let local_name = imp.alias.clone().unwrap_or_else(|| target_sym.name.clone());
                refs.push(ResolvedSymbolRef {
                    importing_module: mod_path.clone(),
                    local_name,
                    target_package: target_mod.package_name.clone(),
                    target_module: target_mod.module_path.clone(),
                    target_file: target_mod.file_path.clone(),
                    symbol_name: target_sym.name.clone(),
                    kind: target_sym.kind,
                    visibility: target_sym.visibility,
                });
            }
            refs.sort();
            resolved_imports.insert(mod_path.clone(), refs);
        }

        Ok(ResolvedWorkspaceGraph {
            modules,
            symbol_index,
            resolved_imports,
            topo_order,
            reverse_deps,
        })
    }
}

// ============================================================================
// 3. Persistent On-Disk Incremental Cache (`DiskIncrementalCache`)
// ============================================================================

/// Content-addressed fingerprint entry stored per `.gift` source file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheEntry {
    pub file_path: String,
    pub input_hash: String,
    pub interface_hash: String,
    pub artifact_hash: String,
    /// Snapshot of direct upstream dependency `interface_hash` values when this file was compiled.
    pub dep_interface_hashes: BTreeMap<String, String>,
}

/// On-disk JSON envelope for [`DiskIncrementalCache`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheSnapshot {
    pub schema_version: u32,
    pub entries: BTreeMap<String, CacheEntry>,
    pub snapshot_digest: String,
}

impl CacheSnapshot {
    fn compute_digest(schema_version: u32, entries: &BTreeMap<String, CacheEntry>) -> String {
        let mut h = Blake3DomainStream::new(b"gift.incremental_cache.v1");
        h.update_u64(u64::from(schema_version));
        h.update_u64(entries.len() as u64);
        for (path, entry) in entries {
            h.update_str(path);
            h.update_str(&entry.file_path);
            h.update_str(&entry.input_hash);
            h.update_str(&entry.interface_hash);
            h.update_str(&entry.artifact_hash);
            h.update_u64(entry.dep_interface_hashes.len() as u64);
            for (dep_path, dep_iface_hash) in &entry.dep_interface_hashes {
                h.update_str(dep_path);
                h.update_str(dep_iface_hash);
            }
        }
        h.finish_hex()
    }
}

/// Current state of a file supplied to the incremental cache planner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileBuildInput {
    pub file_path: String,
    pub input_hash: String,
    pub interface_hash: String,
    /// Direct upstream dependency file paths.
    pub dependencies: BTreeSet<String>,
}

/// Incremental rebuild classification for a single file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FileCacheStatus {
    /// Input hash and all upstream dependency `interface_hash` values match the cache.
    CleanHit,
    /// File body changed (`input_hash` differs), so this file recompiles, but `interface_hash` is
    /// unchanged -> Salsa-style early-cutoff prevents downstream invalidation.
    RecompiledEarlyCutoff,
    /// File is new or its `interface_hash` changed -> recompiles and invalidates downstream users.
    RecompiledInterfaceChanged,
    /// File's own `input_hash` is unchanged, but at least one upstream dependency changed its
    /// `interface_hash` (or dependency set changed) -> must recompile.
    InvalidatedByUpstream,
}

/// Deterministic rebuild plan produced by [`DiskIncrementalCache::plan_incremental_rebuild`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncrementalPlan {
    pub statuses: BTreeMap<String, FileCacheStatus>,
    pub files_to_rebuild: Vec<String>,
    pub cache_hits: Vec<String>,
    pub early_cutoffs: Vec<String>,
}

/// Errors produced when loading or atomically saving [`DiskIncrementalCache`].
#[derive(Debug)]
pub enum CacheError {
    Io {
        context: String,
        source: std::io::Error,
    },
    Json(serde_json::Error),
    UnsupportedSchemaVersion(u32),
    CorruptedDigest {
        expected: String,
        actual: String,
    },
}

impl fmt::Display for CacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { context, source } => write!(f, "cache I/O error ({context}): {source}"),
            Self::Json(err) => write!(f, "cache JSON error: {err}"),
            Self::UnsupportedSchemaVersion(v) => {
                write!(f, "unsupported cache schema version: {v}")
            }
            Self::CorruptedDigest { expected, actual } => write!(
                f,
                "cache digest mismatch: expected `{expected}`, computed `{actual}`"
            ),
        }
    }
}

impl std::error::Error for CacheError {}

impl From<serde_json::Error> for CacheError {
    fn from(err: serde_json::Error) -> Self {
        Self::Json(err)
    }
}

static ATOMIC_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

/// Persistent content-addressed incremental cache with atomic on-disk JSON persistence and
/// Salsa-style early-cutoff invalidation.
#[derive(Debug, Clone)]
pub struct DiskIncrementalCache {
    cache_path: PathBuf,
    entries: BTreeMap<String, CacheEntry>,
}

impl DiskIncrementalCache {
    /// Opens an existing cache file on disk (verifying its canonical digest) or initializes an
    /// empty cache targeting `cache_path` if the file does not yet exist.
    pub fn open_or_create(cache_path: impl Into<PathBuf>) -> Result<Self, CacheError> {
        let path = cache_path.into();
        if !path.exists() {
            return Ok(Self {
                cache_path: path,
                entries: BTreeMap::new(),
            });
        }

        let raw = fs::read(&path).map_err(|source| CacheError::Io {
            context: format!("reading {}", path.display()),
            source,
        })?;
        let snapshot: CacheSnapshot = serde_json::from_slice(&raw)?;
        if snapshot.schema_version != CACHE_SCHEMA_VERSION {
            return Err(CacheError::UnsupportedSchemaVersion(
                snapshot.schema_version,
            ));
        }
        let actual = CacheSnapshot::compute_digest(snapshot.schema_version, &snapshot.entries);
        if snapshot.snapshot_digest != actual {
            return Err(CacheError::CorruptedDigest {
                expected: snapshot.snapshot_digest,
                actual,
            });
        }

        Ok(Self {
            cache_path: path,
            entries: snapshot.entries,
        })
    }

    /// Returns the on-disk path of this cache file.
    pub fn cache_path(&self) -> &Path {
        &self.cache_path
    }

    /// Looks up a cached file entry by `file_path`.
    pub fn get(&self, file_path: &str) -> Option<&CacheEntry> {
        self.entries.get(file_path)
    }

    /// Returns all cached entries in canonical sorted order.
    pub fn entries(&self) -> &BTreeMap<String, CacheEntry> {
        &self.entries
    }

    /// Inserts or updates a file's cached fingerprint entry.
    pub fn upsert(&mut self, entry: CacheEntry) {
        self.entries.insert(entry.file_path.clone(), entry);
    }

    /// Removes a file entry from the cache.
    pub fn remove(&mut self, file_path: &str) -> Option<CacheEntry> {
        self.entries.remove(file_path)
    }

    /// Atomically persists the cache as canonical JSON using write-to-temp + `sync_all` + rename.
    /// Returns the canonical `snapshot_digest`.
    pub fn save_atomic(&self) -> Result<String, CacheError> {
        let digest = CacheSnapshot::compute_digest(CACHE_SCHEMA_VERSION, &self.entries);
        let snapshot = CacheSnapshot {
            schema_version: CACHE_SCHEMA_VERSION,
            entries: self.entries.clone(),
            snapshot_digest: digest.clone(),
        };
        let encoded = serde_json::to_vec_pretty(&snapshot)?;

        let parent = match self.cache_path.parent() {
            Some(p) if !p.as_os_str().is_empty() => {
                fs::create_dir_all(p).map_err(|source| CacheError::Io {
                    context: format!("creating cache directory {}", p.display()),
                    source,
                })?;
                p.to_path_buf()
            }
            _ => PathBuf::from("."),
        };

        let file_name = self
            .cache_path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("gift_incremental_cache.json");
        let seq = ATOMIC_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = parent.join(format!(".{file_name}.tmp.{}.{seq}", std::process::id()));

        let write_result = (|| -> std::io::Result<()> {
            let mut file = fs::File::create(&tmp_path)?;
            file.write_all(&encoded)?;
            file.sync_all()?;
            Ok(())
        })();

        if let Err(source) = write_result {
            let _ = fs::remove_file(&tmp_path);
            return Err(CacheError::Io {
                context: format!("writing temp cache file {}", tmp_path.display()),
                source,
            });
        }

        if let Err(source) = fs::rename(&tmp_path, &self.cache_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(CacheError::Io {
                context: format!(
                    "atomically renaming {} to {}",
                    tmp_path.display(),
                    self.cache_path.display()
                ),
                source,
            });
        }

        Ok(digest)
    }

    /// Computes a deterministic incremental rebuild plan with Salsa-style early-cutoff:
    /// - If a file's `input_hash` changed while its `interface_hash` remained identical, it is
    ///   marked [`FileCacheStatus::RecompiledEarlyCutoff`].
    /// - Downstream dependents compare their cached `dep_interface_hashes` against each direct
    ///   upstream dependency's current `interface_hash`: if all match and the dependent's own
    ///   `input_hash` is unchanged, the dependent remains a [`FileCacheStatus::CleanHit`].
    pub fn plan_incremental_rebuild(&self, inputs: &[FileBuildInput]) -> IncrementalPlan {
        let mut by_path: BTreeMap<String, &FileBuildInput> = BTreeMap::new();
        for inp in inputs {
            by_path.insert(inp.file_path.clone(), inp);
        }

        let mut statuses = BTreeMap::new();
        let mut files_to_rebuild = Vec::new();
        let mut cache_hits = Vec::new();
        let mut early_cutoffs = Vec::new();

        for (file_path, inp) in &by_path {
            let status = match self.entries.get(file_path) {
                None => FileCacheStatus::RecompiledInterfaceChanged,
                Some(cached) => {
                    let upstream_changed = has_upstream_interface_changed(cached, inp, &by_path);
                    if cached.input_hash != inp.input_hash {
                        if cached.interface_hash == inp.interface_hash && !upstream_changed {
                            FileCacheStatus::RecompiledEarlyCutoff
                        } else {
                            FileCacheStatus::RecompiledInterfaceChanged
                        }
                    } else if upstream_changed {
                        FileCacheStatus::InvalidatedByUpstream
                    } else {
                        FileCacheStatus::CleanHit
                    }
                }
            };

            statuses.insert(file_path.clone(), status);
            match status {
                FileCacheStatus::CleanHit => cache_hits.push(file_path.clone()),
                FileCacheStatus::RecompiledEarlyCutoff => {
                    files_to_rebuild.push(file_path.clone());
                    early_cutoffs.push(file_path.clone());
                }
                FileCacheStatus::RecompiledInterfaceChanged
                | FileCacheStatus::InvalidatedByUpstream => {
                    files_to_rebuild.push(file_path.clone());
                }
            }
        }

        IncrementalPlan {
            statuses,
            files_to_rebuild,
            cache_hits,
            early_cutoffs,
        }
    }

    /// Records compiled artifacts for `inputs` using the caller-provided artifact hash function,
    /// capturing each file's current direct dependency `interface_hash` map.
    pub fn record_compiled_inputs<F>(&mut self, inputs: &[FileBuildInput], mut artifact_fn: F)
    where
        F: FnMut(&FileBuildInput) -> String,
    {
        let mut interface_by_path: BTreeMap<String, String> = BTreeMap::new();
        for inp in inputs {
            interface_by_path.insert(inp.file_path.clone(), inp.interface_hash.clone());
        }

        for inp in inputs {
            let mut dep_interface_hashes = BTreeMap::new();
            for dep_path in &inp.dependencies {
                if let Some(dep_iface) = interface_by_path.get(dep_path) {
                    dep_interface_hashes.insert(dep_path.clone(), dep_iface.clone());
                }
            }
            let artifact_hash = artifact_fn(inp);
            self.upsert(CacheEntry {
                file_path: inp.file_path.clone(),
                input_hash: inp.input_hash.clone(),
                interface_hash: inp.interface_hash.clone(),
                artifact_hash,
                dep_interface_hashes,
            });
        }
    }
}

fn has_upstream_interface_changed(
    cached: &CacheEntry,
    current: &FileBuildInput,
    current_inputs: &BTreeMap<String, &FileBuildInput>,
) -> bool {
    if cached.dep_interface_hashes.len() != current.dependencies.len() {
        return true;
    }
    for dep_path in &current.dependencies {
        let Some(cached_dep_iface) = cached.dep_interface_hashes.get(dep_path) else {
            return true;
        };
        let Some(current_dep) = current_inputs.get(dep_path) else {
            return true;
        };
        if cached_dep_iface != &current_dep.interface_hash {
            return true;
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

    fn deps(pairs: &[(&str, SemVer)]) -> BTreeMap<String, SemVer> {
        let mut map = BTreeMap::new();
        for (name, ver) in pairs {
            map.insert((*name).to_string(), *ver);
        }
        map
    }

    fn dep_set(paths: &[&str]) -> BTreeSet<String> {
        let mut set = BTreeSet::new();
        for p in paths {
            set.insert((*p).to_string());
        }
        set
    }

    #[test]
    fn test_mvs_minimal_version_selection_and_pruning() {
        let mut resolver = MvsResolver::new();

        // lsm_store@1.1.0 pulls in legacy_crc, whereas 1.3.0 drops it; 1.9.0 is newer than needed.
        resolver.register(PackageManifest::new(
            "legacy_crc",
            SemVer::new(0, 9, 0),
            BTreeMap::new(),
            "sha-legacy-crc-090",
        ));
        resolver.register(PackageManifest::new(
            "lsm_store",
            SemVer::new(1, 1, 0),
            deps(&[("legacy_crc", SemVer::new(0, 9, 0))]),
            "sha-lsm-110",
        ));
        resolver.register(PackageManifest::new(
            "lsm_store",
            SemVer::new(1, 3, 0),
            BTreeMap::new(),
            "sha-lsm-130",
        ));
        resolver.register(PackageManifest::new(
            "lsm_store",
            SemVer::new(1, 9, 0),
            BTreeMap::new(),
            "sha-lsm-190",
        ));
        resolver.register(PackageManifest::new(
            "net_http",
            SemVer::new(2, 0, 0),
            deps(&[("lsm_store", SemVer::new(1, 3, 0))]),
            "sha-net-http-200",
        ));

        let root = PackageManifest::new(
            "raft_core",
            SemVer::new(1, 0, 0),
            deps(&[
                ("lsm_store", SemVer::new(1, 1, 0)),
                ("net_http", SemVer::new(2, 0, 0)),
            ]),
            "sha-raft-core-100",
        );

        let lock = resolver
            .resolve(&root)
            .expect("MVS resolution should succeed");
        assert_eq!(lock.packages["lsm_store"].version, SemVer::new(1, 3, 0));
        assert_eq!(lock.packages["net_http"].version, SemVer::new(2, 0, 0));
        assert!(
            !lock.packages.contains_key("legacy_crc"),
            "pruned transitive dependency from superseded version must not remain in lockfile"
        );
        assert_eq!(lock.build_order, vec!["lsm_store", "net_http", "raft_core"]);
        assert!(lock.verify_digest());
    }

    #[test]
    fn test_mvs_dependency_cycle_detection_returns_exact_path() {
        let mut resolver = MvsResolver::new();
        resolver.register(PackageManifest::new(
            "nav_imu",
            SemVer::new(1, 0, 0),
            deps(&[("actuator_bus", SemVer::new(1, 0, 0))]),
            "sha-nav-imu",
        ));
        resolver.register(PackageManifest::new(
            "actuator_bus",
            SemVer::new(1, 0, 0),
            deps(&[("nav_imu", SemVer::new(1, 0, 0))]),
            "sha-actuator-bus",
        ));

        let root = PackageManifest::new(
            "flight_ctrl",
            SemVer::new(0, 4, 2),
            deps(&[("nav_imu", SemVer::new(1, 0, 0))]),
            "sha-flight-ctrl",
        );

        let err = resolver
            .resolve(&root)
            .expect_err("cyclic dependency graph must fail");
        assert_eq!(
            err,
            ResolveError::DependencyCycle {
                cycle: vec![
                    "nav_imu".to_string(),
                    "actuator_bus".to_string(),
                    "nav_imu".to_string(),
                ],
            }
        );
    }

    #[test]
    fn test_lockfile_determinism_and_gift_toml_parsing() {
        let root_toml = r#"
# Flight telemetry workspace root
[package]
name = "flight_ctrl"
version = "0.5.1"
source_digest = "digest-flight-ctrl"

[dependencies]
raft_core = "1.2.0"
net_http = "2.1.0"
"#;
        let root =
            PackageManifest::parse_gift_toml(root_toml).expect("valid gift.toml should parse");

        let pkgs = vec![
            PackageManifest::new(
                "lsm_store",
                SemVer::new(1, 4, 0),
                BTreeMap::new(),
                "digest-lsm",
            ),
            PackageManifest::new(
                "raft_core",
                SemVer::new(1, 2, 0),
                deps(&[("lsm_store", SemVer::new(1, 4, 0))]),
                "digest-raft",
            ),
            PackageManifest::new(
                "net_http",
                SemVer::new(2, 1, 0),
                deps(&[("lsm_store", SemVer::new(1, 4, 0))]),
                "digest-http",
            ),
        ];

        let mut forward = MvsResolver::new();
        for p in &pkgs {
            forward.register(p.clone());
        }
        let mut reverse = MvsResolver::new();
        for p in pkgs.iter().rev() {
            reverse.register(p.clone());
        }

        let lock_a = forward.resolve(&root).expect("forward resolve");
        let lock_b = reverse.resolve(&root).expect("reverse resolve");

        assert_eq!(lock_a, lock_b);
        assert_eq!(lock_a.lockfile_digest, lock_b.lockfile_digest);
        assert_eq!(lock_a.lockfile_digest.len(), 64);
        assert_eq!(lock_a.to_canonical_text(), lock_b.to_canonical_text());
        assert!(lock_a.verify_digest());
    }

    #[test]
    fn test_cross_file_symbol_resolution_and_visibility_rules() {
        let raft_log = GiftSourceModule {
            package_name: "raft_core".to_string(),
            module_path: "raft_core::log".to_string(),
            file_path: "packages/raft_core/src/log.gift".to_string(),
            exports: vec![
                ExportedSymbol {
                    name: "AppendEntries".to_string(),
                    kind: SymbolKind::Type,
                    visibility: Visibility::Public,
                    signature: "type AppendEntries { term: u64 }".to_string(),
                },
                ExportedSymbol {
                    name: "append_entry".to_string(),
                    kind: SymbolKind::Fn,
                    visibility: Visibility::Package,
                    signature: "fn append_entry(term: u64) -> bool".to_string(),
                },
                ExportedSymbol {
                    name: "RaftTransport".to_string(),
                    kind: SymbolKind::Port,
                    visibility: Visibility::Public,
                    signature: "port RaftTransport".to_string(),
                },
                ExportedSymbol {
                    name: "ConsensusNode".to_string(),
                    kind: SymbolKind::Unit,
                    visibility: Visibility::Private,
                    signature: "unit ConsensusNode".to_string(),
                },
            ],
            imports: vec![],
            body_source: "fn append_entry(term: u64) -> bool { true }".to_string(),
        };

        let raft_state = GiftSourceModule {
            package_name: "raft_core".to_string(),
            module_path: "raft_core::state".to_string(),
            file_path: "packages/raft_core/src/state.gift".to_string(),
            exports: vec![],
            imports: vec![
                ModuleImport {
                    target_module: "raft_core::log".to_string(),
                    symbol_name: "append_entry".to_string(),
                    alias: None,
                },
                ModuleImport {
                    target_module: "raft_core::log".to_string(),
                    symbol_name: "AppendEntries".to_string(),
                    alias: Some("Entries".to_string()),
                },
            ],
            body_source: "// internal raft state".to_string(),
        };

        let http_rpc = GiftSourceModule {
            package_name: "net_http".to_string(),
            module_path: "net_http::rpc".to_string(),
            file_path: "packages/net_http/src/rpc.gift".to_string(),
            exports: vec![],
            imports: vec![ModuleImport {
                target_module: "raft_core::log".to_string(),
                symbol_name: "RaftTransport".to_string(),
                alias: None,
            }],
            body_source: "// http rpc bridge".to_string(),
        };

        let graph = WorkspaceSymbolResolver::resolve_workspace(&[
            http_rpc.clone(),
            raft_state.clone(),
            raft_log.clone(),
        ])
        .expect("valid cross-file imports should resolve");

        assert_eq!(graph.topo_order[0], "raft_core::log");
        assert_eq!(graph.resolved_imports["raft_core::state"].len(), 2);
        assert_eq!(
            graph.resolved_imports["net_http::rpc"][0].kind,
            SymbolKind::Port
        );

        // Cross-package import of Package-visible symbol must fail with VisibilityViolation.
        let mut illegal_http = http_rpc.clone();
        illegal_http.imports.push(ModuleImport {
            target_module: "raft_core::log".to_string(),
            symbol_name: "append_entry".to_string(),
            alias: None,
        });
        let err = WorkspaceSymbolResolver::resolve_workspace(&[raft_log.clone(), illegal_http])
            .expect_err("package-visible symbol must not be accessible cross-package");
        assert!(matches!(
            err,
            WorkspaceSymbolError::VisibilityViolation {
                visibility: Visibility::Package,
                ..
            }
        ));

        // Unresolved symbol detection.
        let mut missing_sym_http = http_rpc;
        missing_sym_http.imports.push(ModuleImport {
            target_module: "raft_core::log".to_string(),
            symbol_name: "NonExistentSymbol".to_string(),
            alias: None,
        });
        let missing_err =
            WorkspaceSymbolResolver::resolve_workspace(&[raft_log.clone(), missing_sym_http])
                .expect_err("unknown symbol must fail");
        assert_eq!(
            missing_err,
            WorkspaceSymbolError::UnresolvedSymbol {
                importing_module: "net_http::rpc".to_string(),
                target_module: "raft_core::log".to_string(),
                symbol_name: "NonExistentSymbol".to_string(),
            }
        );

        // Duplicate export detection.
        let mut dup_log = raft_log;
        dup_log.exports.push(ExportedSymbol {
            name: "AppendEntries".to_string(),
            kind: SymbolKind::Type,
            visibility: Visibility::Public,
            signature: "type AppendEntries { term: u64 }".to_string(),
        });
        let dup_err = WorkspaceSymbolResolver::resolve_workspace(&[dup_log])
            .expect_err("duplicate export must fail");
        assert_eq!(
            dup_err,
            WorkspaceSymbolError::DuplicateExport {
                module_path: "raft_core::log".to_string(),
                symbol_name: "AppendEntries".to_string(),
            }
        );
    }

    #[test]
    fn test_cross_file_cyclic_module_import_detection() {
        let memtable = GiftSourceModule {
            package_name: "lsm_store".to_string(),
            module_path: "lsm_store::memtable".to_string(),
            file_path: "packages/lsm_store/src/memtable.gift".to_string(),
            exports: vec![ExportedSymbol {
                name: "MemTable".to_string(),
                kind: SymbolKind::Type,
                visibility: Visibility::Public,
                signature: "type MemTable".to_string(),
            }],
            imports: vec![ModuleImport {
                target_module: "lsm_store::wal".to_string(),
                symbol_name: "WalFrame".to_string(),
                alias: None,
            }],
            body_source: String::new(),
        };

        let wal = GiftSourceModule {
            package_name: "lsm_store".to_string(),
            module_path: "lsm_store::wal".to_string(),
            file_path: "packages/lsm_store/src/wal.gift".to_string(),
            exports: vec![ExportedSymbol {
                name: "WalFrame".to_string(),
                kind: SymbolKind::Type,
                visibility: Visibility::Public,
                signature: "type WalFrame".to_string(),
            }],
            imports: vec![ModuleImport {
                target_module: "lsm_store::compaction".to_string(),
                symbol_name: "Compactor".to_string(),
                alias: None,
            }],
            body_source: String::new(),
        };

        let compaction = GiftSourceModule {
            package_name: "lsm_store".to_string(),
            module_path: "lsm_store::compaction".to_string(),
            file_path: "packages/lsm_store/src/compaction.gift".to_string(),
            exports: vec![ExportedSymbol {
                name: "Compactor".to_string(),
                kind: SymbolKind::Unit,
                visibility: Visibility::Public,
                signature: "unit Compactor".to_string(),
            }],
            imports: vec![ModuleImport {
                target_module: "lsm_store::memtable".to_string(),
                symbol_name: "MemTable".to_string(),
                alias: None,
            }],
            body_source: String::new(),
        };

        let err = WorkspaceSymbolResolver::resolve_workspace(&[memtable, wal, compaction])
            .expect_err("cyclic module imports must fail");
        assert_eq!(
            err,
            WorkspaceSymbolError::CyclicModuleImport {
                cycle: vec![
                    "lsm_store::compaction".to_string(),
                    "lsm_store::memtable".to_string(),
                    "lsm_store::wal".to_string(),
                    "lsm_store::compaction".to_string(),
                ],
            }
        );
    }

    #[test]
    fn test_disk_incremental_cache_early_cutoff_preserves_downstream() {
        let temp_dir = crate::TestTempDir::new().expect("create temp dir");
        let cache_file = temp_dir.path().join("incremental_cache.json");

        let wal_v1 = GiftSourceModule {
            package_name: "lsm_store".to_string(),
            module_path: "lsm_store::wal".to_string(),
            file_path: "packages/lsm_store/src/wal.gift".to_string(),
            exports: vec![ExportedSymbol {
                name: "WalRecord".to_string(),
                kind: SymbolKind::Type,
                visibility: Visibility::Public,
                signature: "type WalRecord { seq: u64 }".to_string(),
            }],
            imports: vec![],
            body_source: "fn encode_v1() -> u64 { 1 }".to_string(),
        };
        let raft_log = GiftSourceModule {
            package_name: "raft_core".to_string(),
            module_path: "raft_core::log".to_string(),
            file_path: "packages/raft_core/src/log.gift".to_string(),
            exports: vec![ExportedSymbol {
                name: "LogStore".to_string(),
                kind: SymbolKind::Unit,
                visibility: Visibility::Public,
                signature: "unit LogStore".to_string(),
            }],
            imports: vec![],
            body_source: "// raft log implementation".to_string(),
        };
        let http_server = GiftSourceModule {
            package_name: "net_http".to_string(),
            module_path: "net_http::server".to_string(),
            file_path: "packages/net_http/src/server.gift".to_string(),
            exports: vec![],
            imports: vec![],
            body_source: "// net_http server".to_string(),
        };

        let initial_inputs = vec![
            FileBuildInput {
                file_path: wal_v1.file_path.clone(),
                input_hash: wal_v1.input_hash(),
                interface_hash: wal_v1.interface_hash(),
                dependencies: dep_set(&[]),
            },
            FileBuildInput {
                file_path: raft_log.file_path.clone(),
                input_hash: raft_log.input_hash(),
                interface_hash: raft_log.interface_hash(),
                dependencies: dep_set(&["packages/lsm_store/src/wal.gift"]),
            },
            FileBuildInput {
                file_path: http_server.file_path.clone(),
                input_hash: http_server.input_hash(),
                interface_hash: http_server.interface_hash(),
                dependencies: dep_set(&["packages/raft_core/src/log.gift"]),
            },
        ];

        let mut cache =
            DiskIncrementalCache::open_or_create(&cache_file).expect("initialize empty cache");
        cache.record_compiled_inputs(&initial_inputs, |inp| {
            blake3_hex(format!("artifact:{}", inp.input_hash).as_bytes())
        });
        let saved_digest = cache.save_atomic().expect("atomic cache save");
        assert_eq!(saved_digest.len(), 64);

        // Reload from disk and edit ONLY wal.gift's private implementation body.
        let reloaded = DiskIncrementalCache::open_or_create(&cache_file)
            .expect("reload persisted cache from disk");
        let mut wal_v2 = wal_v1;
        wal_v2.body_source = "fn encode_v2_fast() -> u64 { 42 }".to_string();
        assert_ne!(wal_v2.input_hash(), initial_inputs[0].input_hash);
        assert_eq!(wal_v2.interface_hash(), initial_inputs[0].interface_hash);

        let updated_inputs = vec![
            FileBuildInput {
                file_path: wal_v2.file_path.clone(),
                input_hash: wal_v2.input_hash(),
                interface_hash: wal_v2.interface_hash(),
                dependencies: dep_set(&[]),
            },
            initial_inputs[1].clone(),
            initial_inputs[2].clone(),
        ];

        let plan = reloaded.plan_incremental_rebuild(&updated_inputs);
        assert_eq!(
            plan.statuses["packages/lsm_store/src/wal.gift"],
            FileCacheStatus::RecompiledEarlyCutoff
        );
        assert_eq!(
            plan.statuses["packages/raft_core/src/log.gift"],
            FileCacheStatus::CleanHit
        );
        assert_eq!(
            plan.statuses["packages/net_http/src/server.gift"],
            FileCacheStatus::CleanHit
        );
        assert_eq!(plan.early_cutoffs, vec!["packages/lsm_store/src/wal.gift"]);
        assert_eq!(
            plan.files_to_rebuild,
            vec!["packages/lsm_store/src/wal.gift"]
        );
        assert_eq!(
            plan.cache_hits,
            vec![
                "packages/net_http/src/server.gift",
                "packages/raft_core/src/log.gift",
            ]
        );
    }

    #[test]
    fn test_disk_incremental_cache_interface_change_invalidation_and_tamper_detection() {
        let temp_dir = crate::TestTempDir::new().expect("create temp dir");
        let cache_file = temp_dir.path().join("cache_invalidation.json");

        let inputs_v1 = vec![
            FileBuildInput {
                file_path: "packages/lsm_store/src/wal.gift".to_string(),
                input_hash: blake3_hex(b"wal-input-1"),
                interface_hash: blake3_hex(b"wal-iface-1"),
                dependencies: dep_set(&[]),
            },
            FileBuildInput {
                file_path: "packages/raft_core/src/log.gift".to_string(),
                input_hash: blake3_hex(b"log-input-1"),
                interface_hash: blake3_hex(b"log-iface-1"),
                dependencies: dep_set(&["packages/lsm_store/src/wal.gift"]),
            },
            FileBuildInput {
                file_path: "packages/flight_ctrl/src/loop.gift".to_string(),
                input_hash: blake3_hex(b"loop-input-1"),
                interface_hash: blake3_hex(b"loop-iface-1"),
                dependencies: dep_set(&["packages/raft_core/src/log.gift"]),
            },
        ];

        let mut cache = DiskIncrementalCache::open_or_create(&cache_file).expect("create cache");
        cache.record_compiled_inputs(&inputs_v1, |inp| {
            blake3_hex(format!("obj:{}", inp.input_hash).as_bytes())
        });
        cache.save_atomic().expect("persist initial cache");

        // Change wal.gift's exported interface_hash -> direct dependent log.gift is invalidated,
        // while flight_ctrl/loop.gift remains a CleanHit because log.gift's interface is unchanged.
        let mut inputs_v2 = inputs_v1;
        inputs_v2[0].input_hash = blake3_hex(b"wal-input-2");
        inputs_v2[0].interface_hash = blake3_hex(b"wal-iface-2");

        let plan = cache.plan_incremental_rebuild(&inputs_v2);
        assert_eq!(
            plan.statuses["packages/lsm_store/src/wal.gift"],
            FileCacheStatus::RecompiledInterfaceChanged
        );
        assert_eq!(
            plan.statuses["packages/raft_core/src/log.gift"],
            FileCacheStatus::InvalidatedByUpstream
        );
        assert_eq!(
            plan.statuses["packages/flight_ctrl/src/loop.gift"],
            FileCacheStatus::CleanHit
        );

        // Tamper with persisted JSON on disk and verify digest check rejects corruption.
        let raw = fs::read_to_string(&cache_file).expect("read persisted cache");
        let corrupted = raw.replacen(&inputs_v2[1].input_hash, &"0".repeat(64), 1);
        assert_ne!(corrupted, raw, "tampered payload must differ from original");
        fs::write(&cache_file, corrupted).expect("write tampered cache");

        let err = DiskIncrementalCache::open_or_create(&cache_file)
            .expect_err("tampered cache file must fail digest verification");
        assert!(matches!(err, CacheError::CorruptedDigest { .. }));
    }

    #[test]
    fn test_blake3_hex_matches_canonical_empty_vector() {
        let digest = blake3_hex(b"");
        assert_eq!(digest.len(), 64);
        assert_eq!(
            digest,
            "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
        );
    }
}
