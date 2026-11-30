//! Hierarchical Place Trie for exact partial-move tracking, definite assignment,
//! CFG branch joining, and deterministic LIFO drop-plan synthesis.
//!
//! Aligns with `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` §2.2–§2.4.

use std::collections::BTreeMap;

/// A single projection step from a local variable root into a sub-place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjElem {
    /// Struct or tuple field projection by 0-based field index.
    Field(u32),
    /// Abstract array or slice element projection (`a[*]`).
    Index,
    /// Enum variant payload projection (`e@Tag`).
    Downcast(u32),
    /// Pointer or reference dereference projection (`*p`).
    Deref,
}

/// A hierarchical memory place rooted at a local variable ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    /// Local variable identifier.
    pub root: u32,
    /// Sequence of projections from `root` to the addressed sub-place.
    pub path: Vec<ProjElem>,
}

impl Place {
    /// Creates a root local place with an empty projection path.
    #[must_use]
    pub fn local(root: u32) -> Self {
        Self {
            root,
            path: Vec::new(),
        }
    }

    /// Creates a place with an explicit projection path.
    #[must_use]
    pub fn new(root: u32, path: Vec<ProjElem>) -> Self {
        Self { root, path }
    }

    /// Returns a new place extended with a single projection element.
    #[must_use]
    pub fn project(&self, elem: ProjElem) -> Self {
        let mut path = Vec::with_capacity(self.path.len() + 1);
        path.extend_from_slice(&self.path);
        path.push(elem);
        Self {
            root: self.root,
            path,
        }
    }

    /// Returns a new place projected to field `field_idx`.
    #[must_use]
    pub fn field(&self, field_idx: u32) -> Self {
        self.project(ProjElem::Field(field_idx))
    }

    /// Returns a new place projected to an abstract array element (`[*]`).
    #[must_use]
    pub fn index(&self) -> Self {
        self.project(ProjElem::Index)
    }

    /// Returns a new place projected to enum variant `variant_idx`.
    #[must_use]
    pub fn downcast(&self, variant_idx: u32) -> Self {
        self.project(ProjElem::Downcast(variant_idx))
    }

    /// Returns a new place extended with a dereference projection.
    #[must_use]
    pub fn deref_proj(&self) -> Self {
        self.project(ProjElem::Deref)
    }

    /// Returns the immediate parent place, or `None` if this is a root local.
    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        if self.path.is_empty() {
            return None;
        }
        Some(Self {
            root: self.root,
            path: self.path[..self.path.len() - 1].to_vec(),
        })
    }

    /// Returns `true` iff `self` is a prefix of (or equal to) `other`.
    #[must_use]
    pub fn is_prefix_of(&self, other: &Self) -> bool {
        self.root == other.root
            && self.path.len() <= other.path.len()
            && self.path[..] == other.path[..self.path.len()]
    }

    /// Returns `true` iff `self` and `other` may alias the same memory location.
    ///
    /// - Different roots never overlap.
    /// - Prefix paths (e.g., `a` and `a.x`) always overlap.
    /// - Distinct `Field(i)` vs `Field(j)` or `Downcast(u)` vs `Downcast(v)` at the
    ///   same depth are proven disjoint.
    /// - Abstract `Index` projections on the same base conservatively overlap.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        if self.root != other.root {
            return false;
        }
        for (a, b) in self.path.iter().zip(other.path.iter()) {
            if a == b {
                continue;
            }
            match (a, b) {
                (ProjElem::Field(_), ProjElem::Field(_))
                | (ProjElem::Downcast(_), ProjElem::Downcast(_)) => return false,
                _ => return true,
            }
        }
        true
    }
}

/// Per-node initialization state tracked inside [`PlaceTrie`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InitState {
    /// Definitely never initialized.
    Uninit,
    /// Definitely initialized (all subfields live).
    Init,
    /// Definitely moved out (all subfields moved).
    Moved,
    /// Some subfields are initialized while others are moved or uninitialized,
    /// or CFG branches disagreed on whether this node is initialized.
    PartiallyMoved,
}

/// Result of checking whether a place may be re-initialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReinitStatus {
    /// Target is currently uninitialized or moved; assignment needs no prior drop.
    Clean,
    /// Target is definitely live; assignment overwrites an initialized value.
    OverwriteLive,
    /// Target is partially moved; assignment overwrites remaining live subfields.
    OverwritePartial,
    /// Target is conditionally initialized across CFG branches; runtime drop flag needed.
    ConditionalDropRequired,
}

/// Errors reported by [`PlaceTrie`] queries and transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceError {
    /// Referenced local variable has not been declared in this trie.
    UnknownLocal(u32),
    /// Attempted to read or move a place that was never initialized.
    UseOfUninit(Place),
    /// Attempted to read or move a place that was already moved out.
    UseAfterMove(Place),
    /// Attempted to read or move a place that is partially moved or only conditionally initialized.
    UseOfPartiallyMoved(Place),
}

/// Static vs. drop-flag-guarded drop kind emitted by [`PlaceTrie::compute_lifo_drops`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropKind {
    /// Place is definitely initialized; emit an unconditional static drop.
    Static,
    /// Place may or may not be initialized across CFG branches; guard with a 1-bit drop flag.
    Conditional,
}

/// A single drop obligation in deterministic LIFO order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DropObligation {
    /// Exact place (root local or live subfield) to drop.
    pub place: Place,
    /// Whether the drop is unconditional or guarded by a runtime drop flag.
    pub kind: DropKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaceNode {
    state: InitState,
    /// State inherited by children not explicitly materialized in `children`.
    implicit_child: InitState,
    /// True when this node itself is in a branch-joined `(I_may = 1, U_may = 1)` state.
    maybe_init: bool,
    /// Optional known child projections in declaration order (e.g., struct fields).
    known_children: Vec<ProjElem>,
    /// Explicitly materialized child nodes in deterministic order.
    children: BTreeMap<ProjElem, PlaceNode>,
}

impl PlaceNode {
    fn new(state: InitState) -> Self {
        Self {
            state,
            implicit_child: state,
            maybe_init: false,
            known_children: Vec::new(),
            children: BTreeMap::new(),
        }
    }

    fn new_with_fields(state: InitState, field_count: u32) -> Self {
        let known_children = (0..field_count).map(ProjElem::Field).collect();
        Self {
            state,
            implicit_child: state,
            maybe_init: false,
            known_children,
            children: BTreeMap::new(),
        }
    }

    fn new_maybe_init() -> Self {
        Self {
            state: InitState::PartiallyMoved,
            implicit_child: InitState::PartiallyMoved,
            maybe_init: true,
            known_children: Vec::new(),
            children: BTreeMap::new(),
        }
    }

    /// Creates a child node inheriting this node's implicit state.
    fn synthesize_child(&self) -> Self {
        if self.maybe_init {
            Self::new_maybe_init()
        } else {
            Self::new(self.implicit_child)
        }
    }

    /// Materializes `known_children` when splitting an unexpanded node.
    fn materialize_known_children(&mut self) {
        if self.known_children.is_empty() {
            return;
        }
        let template = self.synthesize_child();
        for &elem in &self.known_children {
            self.children
                .entry(elem)
                .or_insert_with(|| template.clone());
        }
    }

    /// Sets this node and all existing descendants to `target_state`, preserving `known_children`.
    fn set_subtree_state(&mut self, target_state: InitState) {
        self.state = target_state;
        self.implicit_child = target_state;
        self.maybe_init = false;
        for child in self.children.values_mut() {
            child.set_subtree_state(target_state);
        }
    }

    /// Recomputes this node's aggregate `state` from its materialized children and `implicit_child`.
    fn recompute_from_children(&mut self) {
        if self.children.is_empty() {
            return;
        }

        let all_known_present = !self.known_children.is_empty()
            && self
                .known_children
                .iter()
                .all(|elem| self.children.contains_key(elem));

        let all_children_uniform = |expected: InitState| -> bool {
            self.children
                .values()
                .all(|child| child.state == expected && !child.maybe_init)
        };

        for candidate in [InitState::Init, InitState::Moved, InitState::Uninit] {
            let unmaterialized_matches = all_known_present
                || (self.known_children.is_empty()
                    && !self.maybe_init
                    && self.implicit_child == candidate);
            if all_children_uniform(candidate) && unmaterialized_matches {
                self.state = candidate;
                self.implicit_child = candidate;
                self.maybe_init = false;
                return;
            }
        }

        self.state = InitState::PartiallyMoved;
        self.maybe_init = false;
    }

    /// Queries the effective `(InitState, maybe_init)` at a relative projection path.
    fn query_path(&self, path: &[ProjElem]) -> (InitState, bool) {
        if let Some((first, rest)) = path.split_first() {
            if let Some(child) = self.children.get(first) {
                child.query_path(rest)
            } else if self.maybe_init {
                (InitState::PartiallyMoved, true)
            } else {
                (self.implicit_child, false)
            }
        } else {
            (self.state, self.maybe_init)
        }
    }

    /// Recursively sets the state at `path` and updates ancestors on unwind.
    fn set_at_path(&mut self, path: &[ProjElem], target_state: InitState) {
        if let Some((first, rest)) = path.split_first() {
            self.materialize_known_children();
            let fallback = self.synthesize_child();
            let child = self.children.entry(*first).or_insert(fallback);
            child.set_at_path(rest, target_state);
            self.recompute_from_children();
        } else {
            self.set_subtree_state(target_state);
        }
    }

    /// Registers known child projections at `path` for exact partial-move rebuild and LIFO drops.
    fn register_children_at(&mut self, path: &[ProjElem], elems: &[ProjElem]) {
        if let Some((first, rest)) = path.split_first() {
            let fallback = self.synthesize_child();
            let child = self.children.entry(*first).or_insert(fallback);
            child.register_children_at(rest, elems);
        } else {
            self.known_children = elems.to_vec();
        }
    }

    /// Conservatively joins two nodes across CFG branches.
    fn join(a: &Self, b: &Self) -> Self {
        let mut known_children = a.known_children.clone();
        for &elem in &b.known_children {
            if !known_children.contains(&elem) {
                known_children.push(elem);
            }
        }

        // Fast path: neither branch has materialized children.
        if a.children.is_empty() && b.children.is_empty() {
            let (state, maybe_init) = join_leaf_states(a.state, a.maybe_init, b.state, b.maybe_init);
            return Self {
                state,
                implicit_child: state,
                maybe_init,
                known_children,
                children: BTreeMap::new(),
            };
        }

        // Collect all projection keys present in either branch (or known schema).
        let mut all_keys: Vec<ProjElem> = Vec::new();
        for &k in &known_children {
            if !all_keys.contains(&k) {
                all_keys.push(k);
            }
        }
        for &k in a.children.keys().chain(b.children.keys()) {
            if !all_keys.contains(&k) {
                all_keys.push(k);
            }
        }

        let mut joined_children = BTreeMap::new();
        for key in all_keys {
            let child_a = a
                .children
                .get(&key)
                .cloned()
                .unwrap_or_else(|| a.synthesize_child());
            let child_b = b
                .children
                .get(&key)
                .cloned()
                .unwrap_or_else(|| b.synthesize_child());
            joined_children.insert(key, Self::join(&child_a, &child_b));
        }

        let (implicit_child, implicit_maybe) = join_leaf_states(
            a.implicit_child,
            a.maybe_init,
            b.implicit_child,
            b.maybe_init,
        );

        let mut node = Self {
            state: InitState::PartiallyMoved,
            implicit_child,
            maybe_init: implicit_maybe,
            known_children,
            children: joined_children,
        };
        node.recompute_from_children();
        node
    }

    /// Emits deterministic LIFO drop obligations for this subtree.
    fn collect_lifo_drops(&self, prefix: &Place, out: &mut Vec<DropObligation>) {
        match self.state {
            InitState::Uninit | InitState::Moved => {}
            InitState::Init => {
                out.push(DropObligation {
                    place: prefix.clone(),
                    kind: DropKind::Static,
                });
            }
            InitState::PartiallyMoved => {
                if self.children.is_empty() {
                    if self.maybe_init {
                        out.push(DropObligation {
                            place: prefix.clone(),
                            kind: DropKind::Conditional,
                        });
                    }
                    return;
                }

                // Visit known children in exact reverse declaration order first.
                for &elem in self.known_children.iter().rev() {
                    let child_place = prefix.project(elem);
                    if let Some(child) = self.children.get(&elem) {
                        child.collect_lifo_drops(&child_place, out);
                    } else {
                        let synth = self.synthesize_child();
                        synth.collect_lifo_drops(&child_place, out);
                    }
                }

                // Visit any additional materialized children not listed in `known_children`.
                for (&elem, child) in self.children.iter().rev() {
                    if !self.known_children.contains(&elem) {
                        let child_place = prefix.project(elem);
                        child.collect_lifo_drops(&child_place, out);
                    }
                }
            }
        }
    }
}

/// Conservative lattice join for two leaf `(InitState, maybe_init)` pairs.
fn join_leaf_states(
    a: InitState,
    a_maybe: bool,
    b: InitState,
    b_maybe: bool,
) -> (InitState, bool) {
    if a_maybe || b_maybe {
        return (InitState::PartiallyMoved, true);
    }
    match (a, b) {
        (InitState::Init, InitState::Init) => (InitState::Init, false),
        (InitState::Uninit, InitState::Uninit) => (InitState::Uninit, false),
        (InitState::Moved, InitState::Moved) => (InitState::Moved, false),
        (InitState::Uninit, InitState::Moved) | (InitState::Moved, InitState::Uninit) => {
            (InitState::Moved, false)
        }
        _ => (InitState::PartiallyMoved, true),
    }
}

/// Hierarchical trie tracking definite assignment and partial moves across local variables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceTrie {
    /// Local variable declaration order (used for exact LIFO drop synthesis).
    decl_order: Vec<u32>,
    /// Root trie nodes keyed by local variable ID.
    roots: BTreeMap<u32, PlaceNode>,
}

impl PlaceTrie {
    /// Creates an empty `PlaceTrie`.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Declares a new local variable in `Uninit` state.
    ///
    /// If `local_id` is already declared, its declaration order is preserved.
    pub fn declare_local(&mut self, local_id: u32) {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.roots.entry(local_id) {
            self.decl_order.push(local_id);
            entry.insert(PlaceNode::new(InitState::Uninit));
        }
    }

    /// Declares a new aggregate local variable with `field_count` fields (`Field(0)..Field(n)`).
    pub fn declare_local_with_fields(&mut self, local_id: u32, field_count: u32) {
        if let std::collections::btree_map::Entry::Vacant(entry) = self.roots.entry(local_id) {
            self.decl_order.push(local_id);
            entry.insert(PlaceNode::new_with_fields(InitState::Uninit, field_count));
        } else if let Some(node) = self.roots.get_mut(&local_id) {
            node.known_children = (0..field_count).map(ProjElem::Field).collect();
        }
    }

    /// Registers known child projections (e.g., nested struct fields) at `place`.
    pub fn register_children(&mut self, place: &Place, elems: &[ProjElem]) -> Result<(), PlaceError> {
        let root = self
            .roots
            .get_mut(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))?;
        root.register_children_at(&place.path, elems);
        Ok(())
    }

    /// Returns the declaration order of local variables in this trie.
    #[must_use]
    pub fn declaration_order(&self) -> &[u32] {
        &self.decl_order
    }

    /// Returns the current [`InitState`] of `place`, or `None` if its root is undeclared.
    #[must_use]
    pub fn state_of(&self, place: &Place) -> Option<InitState> {
        self.roots
            .get(&place.root)
            .map(|root| root.query_path(&place.path).0)
    }

    /// Marks `place` (and all its descendants) as initialized, collapsing ancestors back
    /// to `Init` whenever all sibling fields are initialized.
    pub fn mark_init(&mut self, place: &Place) -> Result<(), PlaceError> {
        let root = self
            .roots
            .get_mut(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))?;
        root.set_at_path(&place.path, InitState::Init);
        Ok(())
    }

    /// Marks `place` (and all its descendants) as moved, propagating `PartiallyMoved`
    /// to ancestors (or `Moved` if all sibling fields are now moved).
    ///
    /// Returns an error if `place` is not currently definitely initialized.
    pub fn mark_moved(&mut self, place: &Place) -> Result<(), PlaceError> {
        self.check_readable(place)?;
        let root = self
            .roots
            .get_mut(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))?;
        root.set_at_path(&place.path, InitState::Moved);
        Ok(())
    }

    /// Verifies that `place` is definitely initialized and safe to read.
    pub fn check_readable(&self, place: &Place) -> Result<(), PlaceError> {
        let root = self
            .roots
            .get(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))?;
        let (state, _maybe) = root.query_path(&place.path);
        match state {
            InitState::Init => Ok(()),
            InitState::Uninit => Err(PlaceError::UseOfUninit(place.clone())),
            InitState::Moved => Err(PlaceError::UseAfterMove(place.clone())),
            InitState::PartiallyMoved => Err(PlaceError::UseOfPartiallyMoved(place.clone())),
        }
    }

    /// Checks the re-initialization status of `place`, reporting whether an existing live
    /// or partially live value must be dropped before overwriting.
    pub fn check_reinit(&self, place: &Place) -> Result<ReinitStatus, PlaceError> {
        let root = self
            .roots
            .get(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))?;
        let (state, maybe_init) = root.query_path(&place.path);
        let status = match state {
            InitState::Uninit | InitState::Moved => ReinitStatus::Clean,
            InitState::Init => ReinitStatus::OverwriteLive,
            InitState::PartiallyMoved => {
                if maybe_init {
                    ReinitStatus::ConditionalDropRequired
                } else {
                    ReinitStatus::OverwritePartial
                }
            }
        };
        Ok(status)
    }

    /// Conservatively merges two `PlaceTrie` states across CFG branches.
    ///
    /// Any place initialized on one branch and uninitialized or moved on the other
    /// becomes `PartiallyMoved` (requiring a conditional drop flag and rejecting reads).
    #[must_use]
    pub fn join_branches(a: &Self, b: &Self) -> Self {
        let mut decl_order = a.decl_order.clone();
        for &id in &b.decl_order {
            if !decl_order.contains(&id) {
                decl_order.push(id);
            }
        }

        let mut roots = BTreeMap::new();
        for &id in &decl_order {
            let joined = match (a.roots.get(&id), b.roots.get(&id)) {
                (Some(na), Some(nb)) => PlaceNode::join(na, nb),
                (Some(na), None) => PlaceNode::join(na, &PlaceNode::new(InitState::Uninit)),
                (None, Some(nb)) => PlaceNode::join(&PlaceNode::new(InitState::Uninit), nb),
                (None, None) => continue,
            };
            roots.insert(id, joined);
        }

        Self { decl_order, roots }
    }

    /// Computes the exact deterministic LIFO drop plan in reverse declaration order,
    /// skipping uninitialized or moved locals and moved subfields.
    #[must_use]
    pub fn compute_lifo_drops(&self) -> Vec<DropObligation> {
        let mut drops = Vec::new();
        for &local_id in self.decl_order.iter().rev() {
            if let Some(root) = self.roots.get(&local_id) {
                root.collect_lifo_drops(&Place::local(local_id), &mut drops);
            }
        }
        drops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_move_field_a_allows_reading_field_b() {
        let mut trie = PlaceTrie::new();
        trie.declare_local_with_fields(0, 2);

        let s = Place::local(0);
        let sa = s.field(0);
        let sb = s.field(1);

        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::Clean));
        assert!(trie.mark_init(&s).is_ok());
        assert_eq!(trie.state_of(&s), Some(InitState::Init));

        // Move s.a; s becomes PartiallyMoved, s.a is Moved, s.b remains Init.
        assert!(trie.mark_moved(&sa).is_ok());
        assert_eq!(trie.state_of(&s), Some(InitState::PartiallyMoved));
        assert_eq!(trie.state_of(&sa), Some(InitState::Moved));
        assert_eq!(trie.state_of(&sb), Some(InitState::Init));

        // Reading s.b succeeds; reading s.a or whole s fails.
        assert_eq!(trie.check_readable(&sb), Ok(()));
        assert_eq!(trie.check_readable(&sa), Err(PlaceError::UseAfterMove(sa.clone())));
        assert_eq!(
            trie.check_readable(&s),
            Err(PlaceError::UseOfPartiallyMoved(s.clone()))
        );

        // Moving a nested descendant propagates Moved downwards.
        let sa_nested = sa.field(0);
        assert_eq!(trie.state_of(&sa_nested), Some(InitState::Moved));
        assert_eq!(
            trie.check_readable(&sa_nested),
            Err(PlaceError::UseAfterMove(sa_nested))
        );
    }

    #[test]
    fn rebuilding_partially_moved_struct_restores_full_init() {
        let mut trie = PlaceTrie::new();
        trie.declare_local_with_fields(0, 2);

        let s = Place::local(0);
        let sa = s.field(0);
        let sb = s.field(1);

        assert!(trie.mark_init(&s).is_ok());
        assert!(trie.mark_moved(&sa).is_ok());
        assert_eq!(trie.check_reinit(&sa), Ok(ReinitStatus::Clean));
        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwritePartial));

        // Re-initialize s.a -> whole s collapses back to Init.
        assert!(trie.mark_init(&sa).is_ok());
        assert_eq!(trie.state_of(&sa), Some(InitState::Init));
        assert_eq!(trie.state_of(&sb), Some(InitState::Init));
        assert_eq!(trie.state_of(&s), Some(InitState::Init));
        assert_eq!(trie.check_readable(&s), Ok(()));
        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwriteLive));
    }

    #[test]
    fn conditional_branch_init_and_move_join_conservatively() {
        let mut base = PlaceTrie::new();
        base.declare_local(0); // x: initialized only on branch A
        base.declare_local(1); // y: initialized before branch, moved only on branch B
        base.declare_local_with_fields(2, 2); // s: s.0 moved on branch A, s.1 intact on both

        let x = Place::local(0);
        let y = Place::local(1);
        let s = Place::local(2);

        assert!(base.mark_init(&y).is_ok());
        assert!(base.mark_init(&s).is_ok());

        let mut branch_a = base.clone();
        assert!(branch_a.mark_init(&x).is_ok());
        assert!(branch_a.mark_moved(&s.field(0)).is_ok());

        let mut branch_b = base.clone();
        assert!(branch_b.mark_moved(&y).is_ok());

        let joined = PlaceTrie::join_branches(&branch_a, &branch_b);

        // x: Init vs Uninit -> PartiallyMoved (cannot read, conditional drop).
        assert_eq!(joined.state_of(&x), Some(InitState::PartiallyMoved));
        assert!(joined.check_readable(&x).is_err());
        assert_eq!(
            joined.check_reinit(&x),
            Ok(ReinitStatus::ConditionalDropRequired)
        );

        // y: Init vs Moved -> PartiallyMoved (cannot read, conditional drop).
        assert_eq!(joined.state_of(&y), Some(InitState::PartiallyMoved));
        assert!(joined.check_readable(&y).is_err());

        // s.0: Moved vs Init -> PartiallyMoved; s.1: Init vs Init -> Init (still readable!).
        assert_eq!(joined.state_of(&s.field(0)), Some(InitState::PartiallyMoved));
        assert_eq!(joined.check_readable(&s.field(1)), Ok(()));

        // LIFO drops reflect reverse declaration order: s (s.1 static, s.0 cond), y (cond), x (cond).
        assert_eq!(
            joined.compute_lifo_drops(),
            vec![
                DropObligation {
                    place: s.field(1),
                    kind: DropKind::Static,
                },
                DropObligation {
                    place: s.field(0),
                    kind: DropKind::Conditional,
                },
                DropObligation {
                    place: y,
                    kind: DropKind::Conditional,
                },
                DropObligation {
                    place: x,
                    kind: DropKind::Conditional,
                },
            ]
        );
    }

    #[test]
    fn lifo_drop_ordering_skips_moved_subfields_and_uninit_locals() {
        let mut trie = PlaceTrie::new();
        trie.declare_local(10); // first declared, stays Init
        trie.declare_local(20); // second declared, stays Uninit (skipped)
        trie.declare_local_with_fields(30, 3); // third declared, field 1 moved
        trie.declare_local(40); // fourth declared, moved completely (skipped)

        assert!(trie.mark_init(&Place::local(10)).is_ok());
        assert!(trie.mark_init(&Place::local(30)).is_ok());
        assert!(trie.mark_moved(&Place::local(30).field(1)).is_ok());
        assert!(trie.mark_init(&Place::local(40)).is_ok());
        assert!(trie.mark_moved(&Place::local(40)).is_ok());

        let drops = trie.compute_lifo_drops();
        assert_eq!(
            drops,
            vec![
                DropObligation {
                    place: Place::local(30).field(2),
                    kind: DropKind::Static,
                },
                DropObligation {
                    place: Place::local(30).field(0),
                    kind: DropKind::Static,
                },
                DropObligation {
                    place: Place::local(10),
                    kind: DropKind::Static,
                },
            ]
        );
    }
}
