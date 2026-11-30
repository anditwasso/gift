//! Acyclic module dependency graph (`ModuleGraph`) and Salsa-style incremental
//! revision database (`IncrementalDb`) with `GFI2-GUA` / `GFI2-PRIV` early-cutoff
//! recompilation (`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §3.1).
//!
//! Pure Rust `std` + `gift-ir`, zero external crates, zero `unsafe`.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256, domain_hash_fields};

/// 32-byte SHA-256 digest used for `GFI2-GUA` and `GFI2-PRIV` fingerprints.
pub type Digest32 = [u8; 32];

/// Canonical module identifier (e.g. `"core"`, `"math/vec"`, `"app/main"`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ModuleId(pub String);

impl ModuleId {
    /// Creates a new `ModuleId`.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }

    /// Returns the underlying module path string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for ModuleId {
    fn from(s: &str) -> Self {
        Self(s.to_owned())
    }
}

impl From<String> for ModuleId {
    fn from(s: String) -> Self {
        Self(s)
    }
}

impl AsRef<str> for ModuleId {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ModuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Errors produced by `ModuleGraph` cycle detection and `IncrementalDb` queries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModuleGraphError {
    /// Dependency cycle detected; `cycle` contains the exact closed loop `[A, B, ..., A]`.
    CycleDetected { cycle: Vec<ModuleId> },
    /// Queried module has not been registered in the graph or database.
    UnknownModule { module: ModuleId },
}

impl ModuleGraphError {
    /// Returns the canonical `gift_ir::diag::DiagCode` for this error.
    #[must_use]
    pub const fn diag_code(&self) -> DiagCode {
        match self {
            Self::CycleDetected { .. } | Self::UnknownModule { .. } => DiagCode::EModPkgCycle,
        }
    }

    /// Returns the canonical string error code.
    #[must_use]
    pub const fn code_str(&self) -> &'static str {
        self.diag_code().as_str()
    }
}

impl fmt::Display for ModuleGraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CycleDetected { cycle } => {
                write!(f, "{}: dependency cycle detected: ", self.code_str())?;
                for (i, node) in cycle.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" -> ")?;
                    }
                    write!(f, "{node}")?;
                }
                Ok(())
            }
            Self::UnknownModule { module } => {
                write!(f, "{}: unknown module `{module}`", self.code_str())
            }
        }
    }
}

impl std::error::Error for ModuleGraphError {}

/// Directed module dependency graph supporting exact cycle detection, Tarjan SCC
/// decomposition, and deterministic topological sorting.
///
/// Edge direction: `add_dependency(a, b)` records that `a` depends on `b`, so `b`
/// precedes `a` in topological compilation order.
#[derive(Debug, Clone, Default)]
pub struct ModuleGraph {
    nodes: BTreeSet<ModuleId>,
    /// `deps[a]` = set of modules that `a` directly depends on.
    deps: BTreeMap<ModuleId, BTreeSet<ModuleId>>,
    /// `rdeps[b]` = set of modules that directly depend on `b`.
    rdeps: BTreeMap<ModuleId, BTreeSet<ModuleId>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitColor {
    White,
    Gray,
    Black,
}

impl ModuleGraph {
    /// Creates an empty module graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a module node if not already present.
    pub fn add_module(&mut self, module: impl Into<ModuleId>) {
        let m = module.into();
        self.nodes.insert(m.clone());
        self.deps.entry(m.clone()).or_default();
        self.rdeps.entry(m).or_default();
    }

    /// Adds a directed dependency edge: `from` depends on `depends_on`.
    ///
    /// Automatically registers both `from` and `depends_on` as nodes.
    pub fn add_dependency(
        &mut self,
        from: impl Into<ModuleId>,
        depends_on: impl Into<ModuleId>,
    ) {
        let from = from.into();
        let dep = depends_on.into();
        self.add_module(from.clone());
        self.add_module(dep.clone());
        self.deps.entry(from.clone()).or_default().insert(dep.clone());
        self.rdeps.entry(dep).or_default().insert(from);
    }

    /// Returns the number of registered modules.
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    /// Returns `true` if no modules have been registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    /// Returns `true` if `module` is registered in the graph.
    #[must_use]
    pub fn contains(&self, module: &ModuleId) -> bool {
        self.nodes.contains(module)
    }

    /// Returns direct dependencies of `module` in deterministic sorted order.
    #[must_use]
    pub fn dependencies(&self, module: &ModuleId) -> Vec<ModuleId> {
        self.deps
            .get(module)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Returns direct downstream dependents of `module` in deterministic sorted order.
    #[must_use]
    pub fn dependents(&self, module: &ModuleId) -> Vec<ModuleId> {
        self.rdeps
            .get(module)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default()
    }

    /// Detects a dependency cycle via deterministic 3-color DFS and returns the
    /// exact closed cycle path `[v, ..., u, v]`, or `None` if the graph is acyclic.
    #[must_use]
    pub fn detect_cycle(&self) -> Option<Vec<ModuleId>> {
        let mut color: BTreeMap<&ModuleId, VisitColor> = self
            .nodes
            .iter()
            .map(|n| (n, VisitColor::White))
            .collect();
        let mut stack: Vec<&ModuleId> = Vec::new();

        for start in &self.nodes {
            if color.get(start) == Some(&VisitColor::White)
                && let Some(cycle) = self.dfs_cycle(start, &mut color, &mut stack)
            {
                return Some(cycle);
            }
        }
        None
    }

    fn dfs_cycle<'a>(
        &'a self,
        node: &'a ModuleId,
        color: &mut BTreeMap<&'a ModuleId, VisitColor>,
        stack: &mut Vec<&'a ModuleId>,
    ) -> Option<Vec<ModuleId>> {
        color.insert(node, VisitColor::Gray);
        stack.push(node);

        if let Some(neighbors) = self.deps.get(node) {
            for next in neighbors {
                match color.get(next) {
                    Some(&VisitColor::Gray) => {
                        if let Some(pos) = stack.iter().position(|&n| n == next) {
                            let mut cycle: Vec<ModuleId> =
                                stack[pos..].iter().map(|&n| n.clone()).collect();
                            cycle.push(next.clone());
                            return Some(cycle);
                        }
                    }
                    Some(&VisitColor::White) => {
                        if let Some(cycle) = self.dfs_cycle(next, color, stack) {
                            return Some(cycle);
                        }
                    }
                    Some(&VisitColor::Black) | None => {}
                }
            }
        }

        stack.pop();
        color.insert(node, VisitColor::Black);
        None
    }

    /// Computes strongly connected components using deterministic Tarjan's algorithm.
    #[must_use]
    pub fn strongly_connected_components(&self) -> Vec<Vec<ModuleId>> {
        struct TarjanState<'a> {
            index: usize,
            indices: BTreeMap<&'a ModuleId, usize>,
            lowlink: BTreeMap<&'a ModuleId, usize>,
            on_stack: BTreeSet<&'a ModuleId>,
            stack: Vec<&'a ModuleId>,
            sccs: Vec<Vec<ModuleId>>,
        }

        fn strongconnect<'a>(
            graph: &'a ModuleGraph,
            v: &'a ModuleId,
            st: &mut TarjanState<'a>,
        ) {
            let idx = st.index;
            st.index += 1;
            st.indices.insert(v, idx);
            st.lowlink.insert(v, idx);
            st.stack.push(v);
            st.on_stack.insert(v);

            if let Some(neighbors) = graph.deps.get(v) {
                for w in neighbors {
                    if !st.indices.contains_key(w) {
                        strongconnect(graph, w, st);
                        let w_low = st.lowlink[w];
                        let v_low = st.lowlink[v];
                        if w_low < v_low {
                            st.lowlink.insert(v, w_low);
                        }
                    } else if st.on_stack.contains(w) {
                        let w_idx = st.indices[w];
                        let v_low = st.lowlink[v];
                        if w_idx < v_low {
                            st.lowlink.insert(v, w_idx);
                        }
                    }
                }
            }

            if st.lowlink[v] == st.indices[v] {
                let mut component = Vec::new();
                while let Some(w) = st.stack.pop() {
                    st.on_stack.remove(w);
                    component.push(w.clone());
                    if w == v {
                        break;
                    }
                }
                component.sort();
                st.sccs.push(component);
            }
        }

        let mut st = TarjanState {
            index: 0,
            indices: BTreeMap::new(),
            lowlink: BTreeMap::new(),
            on_stack: BTreeSet::new(),
            stack: Vec::new(),
            sccs: Vec::new(),
        };

        for node in &self.nodes {
            if !st.indices.contains_key(node) {
                strongconnect(self, node, &mut st);
            }
        }
        st.sccs
    }

    /// Returns a deterministic dependencies-first topological ordering of all modules.
    ///
    /// If `A` depends on `B`, `B` appears before `A`. Ties are broken lexicographically
    /// by `ModuleId`. Returns `Err(ModuleGraphError::CycleDetected)` with the exact
    /// cycle path if any cycle exists.
    pub fn topological_sort(&self) -> Result<Vec<ModuleId>, ModuleGraphError> {
        if let Some(cycle) = self.detect_cycle() {
            return Err(ModuleGraphError::CycleDetected { cycle });
        }

        // In-degree = number of unresolved dependencies for each module.
        let mut remaining_deps: BTreeMap<ModuleId, usize> = BTreeMap::new();
        let mut ready: BTreeSet<ModuleId> = BTreeSet::new();

        for node in &self.nodes {
            let deg = self.deps.get(node).map_or(0, BTreeSet::len);
            remaining_deps.insert(node.clone(), deg);
            if deg == 0 {
                ready.insert(node.clone());
            }
        }

        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(next) = ready.pop_first() {
            order.push(next.clone());
            if let Some(dependents) = self.rdeps.get(&next) {
                for dep in dependents {
                    if let Some(deg) = remaining_deps.get_mut(dep) {
                        *deg -= 1;
                        if *deg == 0 {
                            ready.insert(dep.clone());
                        }
                    }
                }
            }
        }

        Ok(order)
    }
}

/// Monotonic revision counter for `IncrementalDb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Revision(pub u64);

impl Revision {
    /// Returns the next revision number.
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// Split module input separating public interface signatures (`GFI2-GUA`)
/// from private/function implementation bodies (`GFI2-PRIV`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleSource {
    /// Exported / public interface items: `item_name -> canonical_signature`.
    pub public_items: BTreeMap<String, String>,
    /// Private items and function implementation bodies: `item_name -> body_source`.
    pub private_bodies: BTreeMap<String, String>,
}

impl ModuleSource {
    /// Creates an empty module source.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or updates a public interface signature slot.
    pub fn with_public(mut self, name: impl Into<String>, sig: impl Into<String>) -> Self {
        self.public_items.insert(name.into(), sig.into());
        self
    }

    /// Inserts or updates a private item or function body.
    pub fn with_private(mut self, name: impl Into<String>, body: impl Into<String>) -> Self {
        self.private_bodies.insert(name.into(), body.into());
        self
    }

    /// Computes both `GFI2-GUA` and `GFI2-PRIV` digests for this module source.
    #[must_use]
    pub fn digests(&self) -> ModuleDigests {
        ModuleDigests {
            gfi2_gua: compute_gfi2_gua(&self.public_items),
            gfi2_priv: compute_gfi2_priv(&self.private_bodies),
        }
    }
}

/// Pair of domain-separated SHA-256 digests for a single module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModuleDigests {
    /// `GFI2-GUA` public interface fingerprint (used for downstream early-cutoff).
    pub gfi2_gua: Digest32,
    /// `GFI2-PRIV` private/implementation body fingerprint.
    pub gfi2_priv: Digest32,
}

/// Computes the deterministic `GFI2-GUA` (public interface) digest using
/// `gift_ir::hash` FIPS 180-4 SHA-256 with `GFI2-GUA-SLOT` and `GFI2-GUA-MOD` domains.
#[must_use]
pub fn compute_gfi2_gua(public_items: &BTreeMap<String, String>) -> Digest32 {
    let mut mod_hasher = Sha256::new();
    mod_hasher.update(HashDomain::Gfi2GuaMod.dst());
    mod_hasher.update(&(public_items.len() as u64).to_le_bytes());

    for (name, sig) in public_items {
        let slot_digest = domain_hash_fields(
            HashDomain::Gfi2GuaSlot,
            &[name.as_bytes(), sig.as_bytes()],
        );
        mod_hasher.update_len_prefixed(name.as_bytes());
        mod_hasher.update(&slot_digest);
    }

    mod_hasher.finalize()
}

/// Computes the deterministic `GFI2-PRIV` (body) digest using
/// `gift_ir::hash` FIPS 180-4 SHA-256 with the `GFI2-PRIV` domain.
#[must_use]
pub fn compute_gfi2_priv(private_bodies: &BTreeMap<String, String>) -> Digest32 {
    let mut hasher = Sha256::new();
    hasher.update(HashDomain::Gfi2Priv.dst());
    hasher.update(&(private_bodies.len() as u64).to_le_bytes());

    for (name, body) in private_bodies {
        hasher.update_len_prefixed(name.as_bytes());
        hasher.update_len_prefixed(body.as_bytes());
    }

    hasher.finalize()
}

/// Outcome of an incremental typecheck query on a single module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryOutcome {
    /// The module's typechecker actually executed at the current revision.
    Recomputed,
    /// Dependencies were re-verified, all observed `GFI2-GUA` digests matched,
    /// and this module's own digests were unchanged: re-typecheck skipped via early cutoff.
    EarlyCutoff,
    /// Already verified at the current revision.
    Cached,
}

/// Memoized Salsa-style revision record for a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypecheckSummary {
    pub module: ModuleId,
    /// Revision at which this module was last actually typechecked.
    pub revision_computed: Revision,
    /// Latest revision at which this summary was verified up to date.
    pub verified_at: Revision,
    /// Latest revision at which `digests.gfi2_gua` changed (public interface watermark).
    pub gua_changed_at: Revision,
    /// Latest revision at which `digests.gfi2_priv` changed (private body watermark).
    pub priv_changed_at: Revision,
    /// Cached `GFI2-GUA` and `GFI2-PRIV` digests.
    pub digests: ModuleDigests,
    /// Direct dependency `GFI2-GUA` digests observed during the last typecheck.
    pub dep_gua_digests: BTreeMap<ModuleId, Digest32>,
    /// Total number of times the typechecker executed for this module.
    pub typecheck_count: u64,
}

/// Salsa-style incremental revision database supporting `GFI2-GUA` / `GFI2-PRIV`
/// early-cutoff recompilation across a `ModuleGraph`.
#[derive(Debug, Clone, Default)]
pub struct IncrementalDb {
    revision: Revision,
    graph: ModuleGraph,
    sources: BTreeMap<ModuleId, ModuleSource>,
    summaries: BTreeMap<ModuleId, TypecheckSummary>,
}

impl IncrementalDb {
    /// Creates an empty incremental database at revision `0`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current global revision counter.
    #[must_use]
    pub const fn current_revision(&self) -> Revision {
        self.revision
    }

    /// Borrows the underlying `ModuleGraph`.
    #[must_use]
    pub const fn graph(&self) -> &ModuleGraph {
        &self.graph
    }

    /// Registers or updates a module's source, advancing the database revision.
    pub fn set_module_source(
        &mut self,
        module: impl Into<ModuleId>,
        source: ModuleSource,
    ) -> Revision {
        let id = module.into();
        self.revision = self.revision.next();
        self.graph.add_module(id.clone());
        self.sources.insert(id, source);
        self.revision
    }

    /// Adds a directed dependency (`from` depends on `depends_on`), advancing the revision.
    pub fn add_dependency(
        &mut self,
        from: impl Into<ModuleId>,
        depends_on: impl Into<ModuleId>,
    ) -> Revision {
        self.revision = self.revision.next();
        self.graph.add_dependency(from, depends_on);
        self.revision
    }

    /// Returns the memoized `TypecheckSummary` for `module`, if any.
    #[must_use]
    pub fn summary(&self, module: &ModuleId) -> Option<&TypecheckSummary> {
        self.summaries.get(module)
    }

    /// Returns how many times `module` has actually been typechecked.
    #[must_use]
    pub fn typecheck_count(&self, module: &ModuleId) -> u64 {
        self.summaries
            .get(module)
            .map_or(0, |s| s.typecheck_count)
    }

    /// Incrementally typechecks `module` (and any stale transitive dependencies),
    /// invoking `typecheck_fn` only when early-cutoff does not apply.
    pub fn typecheck_module<F>(
        &mut self,
        module: &ModuleId,
        typecheck_fn: &mut F,
    ) -> Result<(QueryOutcome, TypecheckSummary), ModuleGraphError>
    where
        F: FnMut(&ModuleId, &ModuleSource, &BTreeMap<ModuleId, Digest32>),
    {
        if let Some(cycle) = self.graph.detect_cycle() {
            return Err(ModuleGraphError::CycleDetected { cycle });
        }
        self.typecheck_module_unchecked(module, typecheck_fn)
    }

    /// Incrementally typechecks every module in the graph in deterministic
    /// topological order, returning each module's `QueryOutcome`.
    pub fn typecheck_all<F>(
        &mut self,
        typecheck_fn: &mut F,
    ) -> Result<BTreeMap<ModuleId, QueryOutcome>, ModuleGraphError>
    where
        F: FnMut(&ModuleId, &ModuleSource, &BTreeMap<ModuleId, Digest32>),
    {
        let order = self.graph.topological_sort()?;
        let mut outcomes = BTreeMap::new();
        for module in order {
            let (outcome, _) = self.typecheck_module_unchecked(&module, typecheck_fn)?;
            outcomes.insert(module, outcome);
        }
        Ok(outcomes)
    }

    fn typecheck_module_unchecked<F>(
        &mut self,
        module: &ModuleId,
        typecheck_fn: &mut F,
    ) -> Result<(QueryOutcome, TypecheckSummary), ModuleGraphError>
    where
        F: FnMut(&ModuleId, &ModuleSource, &BTreeMap<ModuleId, Digest32>),
    {
        if !self.graph.contains(module) {
            return Err(ModuleGraphError::UnknownModule {
                module: module.clone(),
            });
        }

        if let Some(existing) = self.summaries.get(module)
            && existing.verified_at == self.revision
        {
            return Ok((QueryOutcome::Cached, existing.clone()));
        }

        // Recursively verify direct dependencies first so their GFI2-GUA digests are fresh.
        let deps = self.graph.dependencies(module);
        let mut current_dep_guas = BTreeMap::new();
        for dep in &deps {
            let (_, dep_summary) = self.typecheck_module_unchecked(dep, typecheck_fn)?;
            current_dep_guas.insert(dep.clone(), dep_summary.digests.gfi2_gua);
        }

        let source = self
            .sources
            .get(module)
            .cloned()
            .unwrap_or_default();
        let current_digests = source.digests();

        // Salsa early-cutoff check:
        // Skip re-typechecking if this module's own (GFI2-GUA, GFI2-PRIV) digests AND
        // all direct dependencies' GFI2-GUA digests match the last computed summary.
        if let Some(prev) = self.summaries.get_mut(module)
            && prev.digests == current_digests
            && prev.dep_gua_digests == current_dep_guas
        {
            prev.verified_at = self.revision;
            return Ok((QueryOutcome::EarlyCutoff, prev.clone()));
        }

        // Execute typecheck for this module.
        typecheck_fn(module, &source, &current_dep_guas);

        let (prev_count, gua_changed_at, priv_changed_at) = match self.summaries.get(module) {
            Some(prev) => {
                let gua_at = if prev.digests.gfi2_gua == current_digests.gfi2_gua {
                    prev.gua_changed_at
                } else {
                    self.revision
                };
                let priv_at = if prev.digests.gfi2_priv == current_digests.gfi2_priv {
                    prev.priv_changed_at
                } else {
                    self.revision
                };
                (prev.typecheck_count, gua_at, priv_at)
            }
            None => (0, self.revision, self.revision),
        };

        let summary = TypecheckSummary {
            module: module.clone(),
            revision_computed: self.revision,
            verified_at: self.revision,
            gua_changed_at,
            priv_changed_at,
            digests: current_digests,
            dep_gua_digests: current_dep_guas,
            typecheck_count: prev_count + 1,
        };
        self.summaries.insert(module.clone(), summary.clone());
        Ok((QueryOutcome::Recomputed, summary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_detection_reports_exact_cycle_path_and_toposort_is_deterministic() {
        // Acyclic diamond: app -> {lib_a, lib_b}, lib_a -> core, lib_b -> core.
        let mut g = ModuleGraph::new();
        g.add_dependency("app", "lib_b");
        g.add_dependency("app", "lib_a");
        g.add_dependency("lib_a", "core");
        g.add_dependency("lib_b", "core");

        assert_eq!(g.detect_cycle(), None);
        let order = g.topological_sort().unwrap();
        assert_eq!(
            order,
            vec![
                ModuleId::from("core"),
                ModuleId::from("lib_a"),
                ModuleId::from("lib_b"),
                ModuleId::from("app"),
            ]
        );

        // Introduce a 3-node cycle: a -> b -> c -> a.
        let mut cyclic = ModuleGraph::new();
        cyclic.add_dependency("a", "b");
        cyclic.add_dependency("b", "c");
        cyclic.add_dependency("c", "a");

        let cycle = cyclic.detect_cycle().expect("cycle must be detected");
        assert_eq!(
            cycle,
            vec![
                ModuleId::from("a"),
                ModuleId::from("b"),
                ModuleId::from("c"),
                ModuleId::from("a"),
            ]
        );
        let err = cyclic.topological_sort().unwrap_err();
        assert_eq!(err.diag_code(), DiagCode::EModPkgCycle);
        assert_eq!(err, ModuleGraphError::CycleDetected { cycle });

        // Tarjan SCC groups {a, b, c} together.
        let sccs = cyclic.strongly_connected_components();
        assert_eq!(
            sccs,
            vec![vec![
                ModuleId::from("a"),
                ModuleId::from("b"),
                ModuleId::from("c"),
            ]]
        );
    }

    #[test]
    fn early_cutoff_skips_downstream_when_gfi2_gua_unchanged_and_invalidates_when_changed() {
        let mut db = IncrementalDb::new();
        let core = ModuleId::from("core");
        let mid = ModuleId::from("mid");
        let app = ModuleId::from("app");

        db.set_module_source(
            core.clone(),
            ModuleSource::new()
                .with_public("add", "fn(I64, I64) -> I64")
                .with_private("add", "a + b"),
        );
        db.set_module_source(
            mid.clone(),
            ModuleSource::new()
                .with_public("double", "fn(I64) -> I64")
                .with_private("double", "core.add(x, x)"),
        );
        db.set_module_source(
            app.clone(),
            ModuleSource::new()
                .with_public("main", "fn() -> I64")
                .with_private("main", "mid.double(21)"),
        );
        db.add_dependency(mid.clone(), core.clone());
        db.add_dependency(app.clone(), mid.clone());

        // Pass 1: Cold build typechecks all 3 modules.
        let mut executed: Vec<ModuleId> = Vec::new();
        let outcomes1 = db
            .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
            .unwrap();
        assert_eq!(outcomes1[&core], QueryOutcome::Recomputed);
        assert_eq!(outcomes1[&mid], QueryOutcome::Recomputed);
        assert_eq!(outcomes1[&app], QueryOutcome::Recomputed);
        assert_eq!(executed, vec![core.clone(), mid.clone(), app.clone()]);
        let rev_after_cold = db.current_revision();

        // Pass 2: Edit ONLY a private body in `core` (GFI2-PRIV changes, GFI2-GUA unchanged).
        db.set_module_source(
            core.clone(),
            ModuleSource::new()
                .with_public("add", "fn(I64, I64) -> I64")
                .with_private("add", "let tmp = a; tmp + b"),
        );
        executed.clear();
        let outcomes2 = db
            .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
            .unwrap();

        // `core` recomputes its own body, but `mid` and `app` hit EarlyCutoff!
        assert_eq!(outcomes2[&core], QueryOutcome::Recomputed);
        assert_eq!(outcomes2[&mid], QueryOutcome::EarlyCutoff);
        assert_eq!(outcomes2[&app], QueryOutcome::EarlyCutoff);
        assert_eq!(executed, vec![core.clone()]);
        assert_eq!(db.typecheck_count(&core), 2);
        assert_eq!(db.typecheck_count(&mid), 1);
        assert_eq!(db.typecheck_count(&app), 1);
        assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_after_cold);

        // Pass 3: Change `core`'s public signature (GFI2-GUA changes).
        let rev_gua_change = db.set_module_source(
            core.clone(),
            ModuleSource::new()
                .with_public("add", "fn(I128, I128) -> I128")
                .with_private("add", "let tmp = a; tmp + b"),
        );
        executed.clear();
        let outcomes3 = db
            .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
            .unwrap();

        // `core` recomputes and `mid` (direct dependent) is invalidated and recomputes.
        // Because `mid`'s own GFI2-GUA is still `fn(I64) -> I64`, `app` still gets EarlyCutoff!
        assert_eq!(outcomes3[&core], QueryOutcome::Recomputed);
        assert_eq!(outcomes3[&mid], QueryOutcome::Recomputed);
        assert_eq!(outcomes3[&app], QueryOutcome::EarlyCutoff);
        assert_eq!(executed, vec![core.clone(), mid.clone()]);
        assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_gua_change);
        assert_eq!(db.typecheck_count(&core), 3);
        assert_eq!(db.typecheck_count(&mid), 2);
        assert_eq!(db.typecheck_count(&app), 1);

        // Pass 4: Now change `mid`'s public signature (GFI2-GUA changes) -> `app` invalidates.
        db.set_module_source(
            mid.clone(),
            ModuleSource::new()
                .with_public("double", "fn(I128) -> I128")
                .with_private("double", "core.add(x, x)"),
        );
        executed.clear();
        let outcomes4 = db
            .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
            .unwrap();
        assert_eq!(outcomes4[&core], QueryOutcome::EarlyCutoff);
        assert_eq!(outcomes4[&mid], QueryOutcome::Recomputed);
        assert_eq!(outcomes4[&app], QueryOutcome::Recomputed);
        assert_eq!(executed, vec![mid.clone(), app.clone()]);
        assert_eq!(db.typecheck_count(&app), 2);
    }
}
