//! Acyclic module dependency graph (`ModuleGraph`) and Salsa-style incremental
//! revision database (`IncrementalDb`) with `GFI2-GUA` / `GFI2-PRIV` early-cutoff
//! recompilation (`spec/02_TYPE_SYSTEM_EFFECTS_AND_SEMANTICS.md` §3.1).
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
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        Self(id.into())
    }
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
    CycleDetected { cycle: Vec<ModuleId> },
    UnknownModule { module: ModuleId },
}

impl ModuleGraphError {
    #[must_use]
    pub const fn diag_code(&self) -> DiagCode {
        match self {
            Self::CycleDetected { .. } | Self::UnknownModule { .. } => DiagCode::EModPkgCycle,
        }
    }
    #[must_use]
    pub const fn code_str(&self) -> &'static str {
        self.diag_code().as_str()
    }
}

impl fmt::Display for ModuleGraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code_str();
        match self {
            Self::CycleDetected { cycle } => {
                write!(f, "{code}: dependency cycle detected: ")?;
                for (i, node) in cycle.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" -> ")?;
                    }
                    write!(f, "{node}")?;
                }
                Ok(())
            }
            Self::UnknownModule { module } => write!(f, "{code}: unknown module `{module}`"),
        }
    }
}

impl std::error::Error for ModuleGraphError {}

/// Directed module dependency graph (`add_dependency(a, b)` => `b` precedes `a`).
#[derive(Debug, Clone, Default)]
pub struct ModuleGraph {
    nodes: BTreeSet<ModuleId>,
    deps: BTreeMap<ModuleId, BTreeSet<ModuleId>>,
    rdeps: BTreeMap<ModuleId, BTreeSet<ModuleId>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum VisitColor {
    White,
    Gray,
    Black,
}

fn adj_list(map: &BTreeMap<ModuleId, BTreeSet<ModuleId>>, module: &ModuleId) -> Vec<ModuleId> {
    map.get(module)
        .map(|s| s.iter().cloned().collect())
        .unwrap_or_default()
}

impl ModuleGraph {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    #[must_use]
    pub fn contains(&self, module: &ModuleId) -> bool {
        self.nodes.contains(module)
    }
    #[must_use]
    pub fn dependencies(&self, module: &ModuleId) -> Vec<ModuleId> {
        adj_list(&self.deps, module)
    }
    #[must_use]
    pub fn dependents(&self, module: &ModuleId) -> Vec<ModuleId> {
        adj_list(&self.rdeps, module)
    }

    pub fn add_module(&mut self, module: impl Into<ModuleId>) {
        let m = module.into();
        self.nodes.insert(m.clone());
        self.deps.entry(m.clone()).or_default();
        self.rdeps.entry(m).or_default();
    }

    pub fn add_dependency(&mut self, from: impl Into<ModuleId>, depends_on: impl Into<ModuleId>) {
        let (from, dep) = (from.into(), depends_on.into());
        self.add_module(from.clone());
        self.add_module(dep.clone());
        self.deps
            .entry(from.clone())
            .or_default()
            .insert(dep.clone());
        self.rdeps.entry(dep).or_default().insert(from);
    }

    fn ensure_acyclic(&self) -> Result<(), ModuleGraphError> {
        self.detect_cycle().map_or(Ok(()), |cycle| {
            Err(ModuleGraphError::CycleDetected { cycle })
        })
    }

    /// Detects a dependency cycle via deterministic 3-color DFS, returning `[v, ..., u, v]`.
    #[must_use]
    pub fn detect_cycle(&self) -> Option<Vec<ModuleId>> {
        let mut color: BTreeMap<&ModuleId, VisitColor> =
            self.nodes.iter().map(|n| (n, VisitColor::White)).collect();
        let mut stack = Vec::new();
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
        for next in self.deps.get(node).into_iter().flatten() {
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
        stack.pop();
        color.insert(node, VisitColor::Black);
        None
    }

    /// Computes strongly connected components using deterministic Tarjan's algorithm.
    #[must_use]
    pub fn strongly_connected_components(&self) -> Vec<Vec<ModuleId>> {
        #[derive(Default)]
        struct State<'a> {
            index: usize,
            indices: BTreeMap<&'a ModuleId, usize>,
            lowlink: BTreeMap<&'a ModuleId, usize>,
            on_stack: BTreeSet<&'a ModuleId>,
            stack: Vec<&'a ModuleId>,
            sccs: Vec<Vec<ModuleId>>,
        }

        fn strongconnect<'a>(graph: &'a ModuleGraph, v: &'a ModuleId, st: &mut State<'a>) {
            let idx = st.index;
            st.index += 1;
            st.indices.insert(v, idx);
            st.lowlink.insert(v, idx);
            st.stack.push(v);
            st.on_stack.insert(v);

            for w in graph.deps.get(v).into_iter().flatten() {
                let cand = if !st.indices.contains_key(w) {
                    strongconnect(graph, w, st);
                    Some(st.lowlink[w])
                } else if st.on_stack.contains(w) {
                    Some(st.indices[w])
                } else {
                    None
                };
                if let Some(c) = cand {
                    st.lowlink.entry(v).and_modify(|l| *l = (*l).min(c));
                }
            }

            if st.lowlink[v] == st.indices[v] {
                let mut comp = Vec::new();
                while let Some(w) = st.stack.pop() {
                    st.on_stack.remove(w);
                    comp.push(w.clone());
                    if w == v {
                        break;
                    }
                }
                comp.sort();
                st.sccs.push(comp);
            }
        }

        let mut st = State::default();
        for node in &self.nodes {
            if !st.indices.contains_key(node) {
                strongconnect(self, node, &mut st);
            }
        }
        st.sccs
    }

    /// Returns a deterministic dependencies-first topological ordering (lexicographic tie-break).
    pub fn topological_sort(&self) -> Result<Vec<ModuleId>, ModuleGraphError> {
        self.ensure_acyclic()?;
        let mut remaining: BTreeMap<ModuleId, usize> = BTreeMap::new();
        let mut ready: BTreeSet<ModuleId> = BTreeSet::new();
        for node in &self.nodes {
            let deg = self.deps.get(node).map_or(0, BTreeSet::len);
            remaining.insert(node.clone(), deg);
            if deg == 0 {
                ready.insert(node.clone());
            }
        }

        let mut order = Vec::with_capacity(self.nodes.len());
        while let Some(next) = ready.pop_first() {
            for dep in self.rdeps.get(&next).into_iter().flatten() {
                if let Some(deg) = remaining.get_mut(dep) {
                    *deg -= 1;
                    if *deg == 0 {
                        ready.insert(dep.clone());
                    }
                }
            }
            order.push(next);
        }
        Ok(order)
    }
}

/// Monotonic revision counter for `IncrementalDb`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Revision(pub u64);

impl Revision {
    #[must_use]
    pub const fn next(self) -> Self {
        Self(self.0 + 1)
    }
}

/// Split module input separating public interface (`GFI2-GUA`) from private bodies (`GFI2-PRIV`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ModuleSource {
    pub public_items: BTreeMap<String, String>,
    pub private_bodies: BTreeMap<String, String>,
}

impl ModuleSource {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_public(mut self, name: impl Into<String>, sig: impl Into<String>) -> Self {
        self.public_items.insert(name.into(), sig.into());
        self
    }
    pub fn with_private(mut self, name: impl Into<String>, body: impl Into<String>) -> Self {
        self.private_bodies.insert(name.into(), body.into());
        self
    }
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
    pub gfi2_gua: Digest32,
    pub gfi2_priv: Digest32,
}

fn hash_entries(
    domain: HashDomain,
    items: &BTreeMap<String, String>,
    mut feed: impl FnMut(&mut Sha256, &str, &str),
) -> Digest32 {
    let mut h = Sha256::new();
    h.update(domain.dst());
    h.update(&(items.len() as u64).to_le_bytes());
    for (k, v) in items {
        feed(&mut h, k, v);
    }
    h.finalize()
}

#[must_use]
pub fn compute_gfi2_gua(public_items: &BTreeMap<String, String>) -> Digest32 {
    hash_entries(HashDomain::Gfi2GuaMod, public_items, |h, name, sig| {
        let slot = domain_hash_fields(HashDomain::Gfi2GuaSlot, &[name.as_bytes(), sig.as_bytes()]);
        h.update_len_prefixed(name.as_bytes());
        h.update(&slot);
    })
}

#[must_use]
pub fn compute_gfi2_priv(private_bodies: &BTreeMap<String, String>) -> Digest32 {
    hash_entries(HashDomain::Gfi2Priv, private_bodies, |h, name, body| {
        h.update_len_prefixed(name.as_bytes());
        h.update_len_prefixed(body.as_bytes());
    })
}

/// Outcome of an incremental typecheck query on a single module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QueryOutcome {
    Recomputed,
    EarlyCutoff,
    Cached,
}

/// Memoized Salsa-style revision record for a module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypecheckSummary {
    pub module: ModuleId,
    pub revision_computed: Revision,
    pub verified_at: Revision,
    pub gua_changed_at: Revision,
    pub priv_changed_at: Revision,
    pub digests: ModuleDigests,
    pub dep_gua_digests: BTreeMap<ModuleId, Digest32>,
    pub typecheck_count: u64,
}

/// Salsa-style incremental revision database with `GFI2-GUA` / `GFI2-PRIV` early cutoff.
#[derive(Debug, Clone, Default)]
pub struct IncrementalDb {
    revision: Revision,
    graph: ModuleGraph,
    sources: BTreeMap<ModuleId, ModuleSource>,
    summaries: BTreeMap<ModuleId, TypecheckSummary>,
}

impl IncrementalDb {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    #[must_use]
    pub const fn current_revision(&self) -> Revision {
        self.revision
    }
    #[must_use]
    pub const fn graph(&self) -> &ModuleGraph {
        &self.graph
    }
    #[must_use]
    pub fn summary(&self, module: &ModuleId) -> Option<&TypecheckSummary> {
        self.summaries.get(module)
    }
    #[must_use]
    pub fn typecheck_count(&self, module: &ModuleId) -> u64 {
        self.summaries.get(module).map_or(0, |s| s.typecheck_count)
    }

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

    pub fn add_dependency(
        &mut self,
        from: impl Into<ModuleId>,
        depends_on: impl Into<ModuleId>,
    ) -> Revision {
        self.revision = self.revision.next();
        self.graph.add_dependency(from, depends_on);
        self.revision
    }

    pub fn typecheck_module<F>(
        &mut self,
        module: &ModuleId,
        typecheck_fn: &mut F,
    ) -> Result<(QueryOutcome, TypecheckSummary), ModuleGraphError>
    where
        F: FnMut(&ModuleId, &ModuleSource, &BTreeMap<ModuleId, Digest32>),
    {
        self.graph.ensure_acyclic()?;
        self.typecheck_module_unchecked(module, typecheck_fn)
    }

    pub fn typecheck_all<F>(
        &mut self,
        typecheck_fn: &mut F,
    ) -> Result<BTreeMap<ModuleId, QueryOutcome>, ModuleGraphError>
    where
        F: FnMut(&ModuleId, &ModuleSource, &BTreeMap<ModuleId, Digest32>),
    {
        let mut outcomes = BTreeMap::new();
        for module in self.graph.topological_sort()? {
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

        let mut dep_gua_digests = BTreeMap::new();
        for dep in self.graph.dependencies(module) {
            let (_, dep_summary) = self.typecheck_module_unchecked(&dep, typecheck_fn)?;
            dep_gua_digests.insert(dep, dep_summary.digests.gfi2_gua);
        }

        let source = self.sources.get(module).cloned().unwrap_or_default();
        let digests = source.digests();
        if let Some(prev) = self.summaries.get_mut(module)
            && prev.digests == digests
            && prev.dep_gua_digests == dep_gua_digests
        {
            prev.verified_at = self.revision;
            return Ok((QueryOutcome::EarlyCutoff, prev.clone()));
        }

        typecheck_fn(module, &source, &dep_gua_digests);
        let rev = self.revision;
        let (prev_count, gua_changed_at, priv_changed_at) =
            self.summaries.get(module).map_or((0, rev, rev), |p| {
                let gua = if p.digests.gfi2_gua == digests.gfi2_gua {
                    p.gua_changed_at
                } else {
                    rev
                };
                let priv_ = if p.digests.gfi2_priv == digests.gfi2_priv {
                    p.priv_changed_at
                } else {
                    rev
                };
                (p.typecheck_count, gua, priv_)
            });
        let summary = TypecheckSummary {
            module: module.clone(),
            revision_computed: rev,
            verified_at: rev,
            gua_changed_at,
            priv_changed_at,
            digests,
            dep_gua_digests,
            typecheck_count: prev_count + 1,
        };
        self.summaries.insert(module.clone(), summary.clone());
        Ok((QueryOutcome::Recomputed, summary))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(names: &[&str]) -> Vec<ModuleId> {
        names.iter().copied().map(ModuleId::from).collect()
    }
    fn src(name: &str, sig: &str, body: &str) -> ModuleSource {
        ModuleSource::new()
            .with_public(name, sig)
            .with_private(name, body)
    }
    fn run_all(db: &mut IncrementalDb) -> (BTreeMap<ModuleId, QueryOutcome>, Vec<ModuleId>) {
        let mut executed = Vec::new();
        let outcomes = db
            .typecheck_all(&mut |m, _, _| executed.push(m.clone()))
            .unwrap();
        (outcomes, executed)
    }

    #[test]
    fn cycle_detection_reports_exact_cycle_path_and_toposort_is_deterministic() {
        let mut g = ModuleGraph::new();
        for (a, b) in [
            ("app", "lib_b"),
            ("app", "lib_a"),
            ("lib_a", "core"),
            ("lib_b", "core"),
        ] {
            g.add_dependency(a, b);
        }
        assert_eq!(g.detect_cycle(), None);
        assert_eq!(
            g.topological_sort().unwrap(),
            ids(&["core", "lib_a", "lib_b", "app"])
        );

        let mut cyclic = ModuleGraph::new();
        for (a, b) in [("a", "b"), ("b", "c"), ("c", "a")] {
            cyclic.add_dependency(a, b);
        }
        let cycle = cyclic.detect_cycle().expect("cycle must be detected");
        assert_eq!(cycle, ids(&["a", "b", "c", "a"]));
        let err = cyclic.topological_sort().unwrap_err();
        assert_eq!(err.diag_code(), DiagCode::EModPkgCycle);
        assert_eq!(err, ModuleGraphError::CycleDetected { cycle });
        assert_eq!(
            cyclic.strongly_connected_components(),
            vec![ids(&["a", "b", "c"])]
        );
    }

    #[test]
    fn early_cutoff_skips_downstream_when_gfi2_gua_unchanged_and_invalidates_when_changed() {
        let mut db = IncrementalDb::new();
        let (core, mid, app) = (
            ModuleId::from("core"),
            ModuleId::from("mid"),
            ModuleId::from("app"),
        );

        db.set_module_source(core.clone(), src("add", "fn(I64, I64) -> I64", "a + b"));
        db.set_module_source(
            mid.clone(),
            src("double", "fn(I64) -> I64", "core.add(x, x)"),
        );
        db.set_module_source(app.clone(), src("main", "fn() -> I64", "mid.double(21)"));
        db.add_dependency(mid.clone(), core.clone());
        db.add_dependency(app.clone(), mid.clone());

        let (o1, e1) = run_all(&mut db);
        assert_eq!(
            (o1[&core], o1[&mid], o1[&app]),
            (
                QueryOutcome::Recomputed,
                QueryOutcome::Recomputed,
                QueryOutcome::Recomputed
            )
        );
        assert_eq!(e1, vec![core.clone(), mid.clone(), app.clone()]);
        let rev_after_cold = db.current_revision();

        db.set_module_source(
            core.clone(),
            src("add", "fn(I64, I64) -> I64", "let tmp = a; tmp + b"),
        );
        let (o2, e2) = run_all(&mut db);
        assert_eq!(
            (o2[&core], o2[&mid], o2[&app]),
            (
                QueryOutcome::Recomputed,
                QueryOutcome::EarlyCutoff,
                QueryOutcome::EarlyCutoff
            )
        );
        assert_eq!(e2, vec![core.clone()]);
        assert_eq!(
            (
                db.typecheck_count(&core),
                db.typecheck_count(&mid),
                db.typecheck_count(&app)
            ),
            (2, 1, 1)
        );
        assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_after_cold);

        let rev_gua = db.set_module_source(
            core.clone(),
            src("add", "fn(I128, I128) -> I128", "let tmp = a; tmp + b"),
        );
        let (o3, e3) = run_all(&mut db);
        assert_eq!(
            (o3[&core], o3[&mid], o3[&app]),
            (
                QueryOutcome::Recomputed,
                QueryOutcome::Recomputed,
                QueryOutcome::EarlyCutoff
            )
        );
        assert_eq!(e3, vec![core.clone(), mid.clone()]);
        assert_eq!(db.summary(&core).unwrap().gua_changed_at, rev_gua);
        assert_eq!(
            (
                db.typecheck_count(&core),
                db.typecheck_count(&mid),
                db.typecheck_count(&app)
            ),
            (3, 2, 1)
        );

        db.set_module_source(
            mid.clone(),
            src("double", "fn(I128) -> I128", "core.add(x, x)"),
        );
        let (o4, e4) = run_all(&mut db);
        assert_eq!(
            (o4[&core], o4[&mid], o4[&app]),
            (
                QueryOutcome::EarlyCutoff,
                QueryOutcome::Recomputed,
                QueryOutcome::Recomputed
            )
        );
        assert_eq!(e4, vec![mid.clone(), app.clone()]);
        assert_eq!(db.typecheck_count(&app), 2);
    }
}
