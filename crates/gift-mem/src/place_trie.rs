//! Hierarchical Place Trie for exact partial-move tracking, definite assignment,
//! CFG branch joining, and deterministic LIFO drop-plan synthesis
//! (`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` §2.2–§2.4).

use std::collections::{BTreeMap, btree_map::Entry};

/// A single projection step from a local variable root into a sub-place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ProjElem {
    Field(u32),
    Index,
    Downcast(u32),
    Deref,
}

/// A hierarchical memory place rooted at a local variable ID.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Place {
    pub root: u32,
    pub path: Vec<ProjElem>,
}

impl Place {
    #[must_use]
    pub fn local(root: u32) -> Self {
        Self {
            root,
            path: Vec::new(),
        }
    }
    #[must_use]
    pub fn new(root: u32, path: Vec<ProjElem>) -> Self {
        Self { root, path }
    }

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

    #[must_use]
    pub fn field(&self, field_idx: u32) -> Self {
        self.project(ProjElem::Field(field_idx))
    }
    #[must_use]
    pub fn index(&self) -> Self {
        self.project(ProjElem::Index)
    }
    #[must_use]
    pub fn downcast(&self, variant_idx: u32) -> Self {
        self.project(ProjElem::Downcast(variant_idx))
    }
    #[must_use]
    pub fn deref_proj(&self) -> Self {
        self.project(ProjElem::Deref)
    }

    #[must_use]
    pub fn parent(&self) -> Option<Self> {
        (!self.path.is_empty()).then(|| Self {
            root: self.root,
            path: self.path[..self.path.len() - 1].to_vec(),
        })
    }

    #[must_use]
    pub fn is_prefix_of(&self, other: &Self) -> bool {
        self.root == other.root
            && self.path.len() <= other.path.len()
            && self.path[..] == other.path[..self.path.len()]
    }

    /// Returns `true` iff `self` and `other` may alias the same memory location.
    #[must_use]
    pub fn overlaps(&self, other: &Self) -> bool {
        if self.root != other.root {
            return false;
        }
        for (a, b) in self.path.iter().zip(other.path.iter()) {
            if a == b {
                continue;
            }
            return !matches!(
                (a, b),
                (ProjElem::Field(_), ProjElem::Field(_))
                    | (ProjElem::Downcast(_), ProjElem::Downcast(_))
            );
        }
        true
    }
}

/// Per-node initialization state tracked inside [`PlaceTrie`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum InitState {
    Uninit,
    Init,
    Moved,
    PartiallyMoved,
}

/// Result of checking whether a place may be re-initialized.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReinitStatus {
    Clean,
    OverwriteLive,
    OverwritePartial,
    ConditionalDropRequired,
}

/// Errors reported by [`PlaceTrie`] queries and transitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceError {
    UnknownLocal(u32),
    UseOfUninit(Place),
    UseAfterMove(Place),
    UseOfPartiallyMoved(Place),
}

/// Static vs. drop-flag-guarded drop kind emitted by [`PlaceTrie::compute_lifo_drops`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropKind {
    Static,
    Conditional,
}

/// A single drop obligation in deterministic LIFO order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DropObligation {
    pub place: Place,
    pub kind: DropKind,
}

fn push_unique<T: PartialEq>(dst: &mut Vec<T>, iter: impl IntoIterator<Item = T>) {
    for item in iter {
        if !dst.contains(&item) {
            dst.push(item);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaceNode {
    state: InitState,
    implicit_child: InitState,
    maybe_init: bool,
    known_children: Vec<ProjElem>,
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
        Self {
            known_children: (0..field_count).map(ProjElem::Field).collect(),
            ..Self::new(state)
        }
    }

    fn synthesize_child(&self) -> Self {
        if self.maybe_init {
            Self {
                maybe_init: true,
                ..Self::new(InitState::PartiallyMoved)
            }
        } else {
            Self::new(self.implicit_child)
        }
    }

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

    fn set_subtree_state(&mut self, target: InitState) {
        self.state = target;
        self.implicit_child = target;
        self.maybe_init = false;
        for child in self.children.values_mut() {
            child.set_subtree_state(target);
        }
    }

    fn recompute_from_children(&mut self) {
        if self.children.is_empty() {
            return;
        }
        let all_known = !self.known_children.is_empty()
            && self
                .known_children
                .iter()
                .all(|e| self.children.contains_key(e));
        for cand in [InitState::Init, InitState::Moved, InitState::Uninit] {
            let uniform = self
                .children
                .values()
                .all(|c| c.state == cand && !c.maybe_init);
            let unmat_ok = all_known
                || (self.known_children.is_empty()
                    && !self.maybe_init
                    && self.implicit_child == cand);
            if uniform && unmat_ok {
                self.state = cand;
                self.implicit_child = cand;
                self.maybe_init = false;
                return;
            }
        }
        self.state = InitState::PartiallyMoved;
        self.maybe_init = false;
    }

    fn query_path(&self, path: &[ProjElem]) -> (InitState, bool) {
        match path.split_first() {
            Some((first, rest)) => match self.children.get(first) {
                Some(child) => child.query_path(rest),
                None if self.maybe_init => (InitState::PartiallyMoved, true),
                None => (self.implicit_child, false),
            },
            None => (self.state, self.maybe_init),
        }
    }

    fn set_at_path(&mut self, path: &[ProjElem], target: InitState) {
        if let Some((first, rest)) = path.split_first() {
            self.materialize_known_children();
            let fallback = self.synthesize_child();
            self.children
                .entry(*first)
                .or_insert(fallback)
                .set_at_path(rest, target);
            self.recompute_from_children();
        } else {
            self.set_subtree_state(target);
        }
    }

    fn register_children_at(&mut self, path: &[ProjElem], elems: &[ProjElem]) {
        if let Some((first, rest)) = path.split_first() {
            let fallback = self.synthesize_child();
            self.children
                .entry(*first)
                .or_insert(fallback)
                .register_children_at(rest, elems);
        } else {
            self.known_children = elems.to_vec();
        }
    }

    fn join(a: &Self, b: &Self) -> Self {
        let mut known_children = a.known_children.clone();
        push_unique(&mut known_children, b.known_children.iter().copied());
        if a.children.is_empty() && b.children.is_empty() {
            let (state, maybe_init) =
                join_leaf_states(a.state, a.maybe_init, b.state, b.maybe_init);
            return Self {
                state,
                implicit_child: state,
                maybe_init,
                known_children,
                children: BTreeMap::new(),
            };
        }
        let mut all_keys = Vec::new();
        push_unique(&mut all_keys, known_children.iter().copied());
        push_unique(
            &mut all_keys,
            a.children.keys().chain(b.children.keys()).copied(),
        );
        let children = all_keys
            .into_iter()
            .map(|k| {
                let ca = a
                    .children
                    .get(&k)
                    .cloned()
                    .unwrap_or_else(|| a.synthesize_child());
                let cb = b
                    .children
                    .get(&k)
                    .cloned()
                    .unwrap_or_else(|| b.synthesize_child());
                (k, Self::join(&ca, &cb))
            })
            .collect();
        let (implicit_child, maybe_init) = join_leaf_states(
            a.implicit_child,
            a.maybe_init,
            b.implicit_child,
            b.maybe_init,
        );
        let mut node = Self {
            state: InitState::PartiallyMoved,
            implicit_child,
            maybe_init,
            known_children,
            children,
        };
        node.recompute_from_children();
        node
    }

    fn collect_lifo_drops(&self, prefix: &Place, out: &mut Vec<DropObligation>) {
        match self.state {
            InitState::Uninit | InitState::Moved => {}
            InitState::Init => out.push(DropObligation {
                place: prefix.clone(),
                kind: DropKind::Static,
            }),
            InitState::PartiallyMoved if self.children.is_empty() => {
                if self.maybe_init {
                    out.push(DropObligation {
                        place: prefix.clone(),
                        kind: DropKind::Conditional,
                    });
                }
            }
            InitState::PartiallyMoved => {
                for &elem in self.known_children.iter().rev() {
                    let cp = prefix.project(elem);
                    match self.children.get(&elem) {
                        Some(child) => child.collect_lifo_drops(&cp, out),
                        None => self.synthesize_child().collect_lifo_drops(&cp, out),
                    }
                }
                for (&elem, child) in self.children.iter().rev() {
                    if !self.known_children.contains(&elem) {
                        child.collect_lifo_drops(&prefix.project(elem), out);
                    }
                }
            }
        }
    }
}

fn join_leaf_states(a: InitState, a_maybe: bool, b: InitState, b_maybe: bool) -> (InitState, bool) {
    if a_maybe || b_maybe {
        return (InitState::PartiallyMoved, true);
    }
    match (a, b) {
        (InitState::Init, InitState::Init) => (InitState::Init, false),
        (InitState::Uninit, InitState::Uninit) => (InitState::Uninit, false),
        (InitState::Moved, InitState::Moved)
        | (InitState::Uninit, InitState::Moved)
        | (InitState::Moved, InitState::Uninit) => (InitState::Moved, false),
        _ => (InitState::PartiallyMoved, true),
    }
}

/// Hierarchical trie tracking definite assignment and partial moves across local variables.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlaceTrie {
    decl_order: Vec<u32>,
    roots: BTreeMap<u32, PlaceNode>,
}

impl PlaceTrie {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn root(&self, place: &Place) -> Result<&PlaceNode, PlaceError> {
        self.roots
            .get(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))
    }
    fn root_mut(&mut self, place: &Place) -> Result<&mut PlaceNode, PlaceError> {
        self.roots
            .get_mut(&place.root)
            .ok_or(PlaceError::UnknownLocal(place.root))
    }

    pub fn declare_local(&mut self, local_id: u32) {
        if let Entry::Vacant(entry) = self.roots.entry(local_id) {
            self.decl_order.push(local_id);
            entry.insert(PlaceNode::new(InitState::Uninit));
        }
    }

    pub fn declare_local_with_fields(&mut self, local_id: u32, field_count: u32) {
        match self.roots.entry(local_id) {
            Entry::Vacant(entry) => {
                self.decl_order.push(local_id);
                entry.insert(PlaceNode::new_with_fields(InitState::Uninit, field_count));
            }
            Entry::Occupied(mut entry) => {
                entry.get_mut().known_children = (0..field_count).map(ProjElem::Field).collect();
            }
        }
    }

    pub fn register_children(
        &mut self,
        place: &Place,
        elems: &[ProjElem],
    ) -> Result<(), PlaceError> {
        self.root_mut(place)?
            .register_children_at(&place.path, elems);
        Ok(())
    }
    #[must_use]
    pub fn declaration_order(&self) -> &[u32] {
        &self.decl_order
    }
    #[must_use]
    pub fn state_of(&self, place: &Place) -> Option<InitState> {
        self.roots
            .get(&place.root)
            .map(|r| r.query_path(&place.path).0)
    }
    pub fn mark_init(&mut self, place: &Place) -> Result<(), PlaceError> {
        self.root_mut(place)?
            .set_at_path(&place.path, InitState::Init);
        Ok(())
    }
    pub fn mark_moved(&mut self, place: &Place) -> Result<(), PlaceError> {
        self.check_readable(place)?;
        self.root_mut(place)?
            .set_at_path(&place.path, InitState::Moved);
        Ok(())
    }

    pub fn check_readable(&self, place: &Place) -> Result<(), PlaceError> {
        match self.root(place)?.query_path(&place.path).0 {
            InitState::Init => Ok(()),
            InitState::Uninit => Err(PlaceError::UseOfUninit(place.clone())),
            InitState::Moved => Err(PlaceError::UseAfterMove(place.clone())),
            InitState::PartiallyMoved => Err(PlaceError::UseOfPartiallyMoved(place.clone())),
        }
    }

    pub fn check_reinit(&self, place: &Place) -> Result<ReinitStatus, PlaceError> {
        let (state, maybe_init) = self.root(place)?.query_path(&place.path);
        Ok(match state {
            InitState::Uninit | InitState::Moved => ReinitStatus::Clean,
            InitState::Init => ReinitStatus::OverwriteLive,
            InitState::PartiallyMoved if maybe_init => ReinitStatus::ConditionalDropRequired,
            InitState::PartiallyMoved => ReinitStatus::OverwritePartial,
        })
    }

    #[must_use]
    pub fn join_branches(a: &Self, b: &Self) -> Self {
        let mut decl_order = a.decl_order.clone();
        push_unique(&mut decl_order, b.decl_order.iter().copied());
        let uninit = PlaceNode::new(InitState::Uninit);
        let roots = decl_order
            .iter()
            .filter_map(|&id| match (a.roots.get(&id), b.roots.get(&id)) {
                (Some(na), Some(nb)) => Some((id, PlaceNode::join(na, nb))),
                (Some(na), None) => Some((id, PlaceNode::join(na, &uninit))),
                (None, Some(nb)) => Some((id, PlaceNode::join(&uninit, nb))),
                (None, None) => None,
            })
            .collect();
        Self { decl_order, roots }
    }

    #[must_use]
    pub fn compute_lifo_drops(&self) -> Vec<DropObligation> {
        let mut drops = Vec::new();
        for &id in self.decl_order.iter().rev() {
            if let Some(root) = self.roots.get(&id) {
                root.collect_lifo_drops(&Place::local(id), &mut drops);
            }
        }
        drops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drop_ob(place: Place, kind: DropKind) -> DropObligation {
        DropObligation { place, kind }
    }

    #[test]
    fn partial_move_field_a_allows_reading_field_b() {
        let mut trie = PlaceTrie::new();
        trie.declare_local_with_fields(0, 2);
        let (s, sa, sb) = (
            Place::local(0),
            Place::local(0).field(0),
            Place::local(0).field(1),
        );

        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::Clean));
        assert!(trie.mark_init(&s).is_ok());
        assert_eq!(trie.state_of(&s), Some(InitState::Init));

        assert!(trie.mark_moved(&sa).is_ok());
        assert_eq!(
            (trie.state_of(&s), trie.state_of(&sa), trie.state_of(&sb)),
            (
                Some(InitState::PartiallyMoved),
                Some(InitState::Moved),
                Some(InitState::Init)
            )
        );
        assert_eq!(trie.check_readable(&sb), Ok(()));
        assert_eq!(
            trie.check_readable(&sa),
            Err(PlaceError::UseAfterMove(sa.clone()))
        );
        assert_eq!(
            trie.check_readable(&s),
            Err(PlaceError::UseOfPartiallyMoved(s))
        );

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
        let (s, sa, sb) = (
            Place::local(0),
            Place::local(0).field(0),
            Place::local(0).field(1),
        );

        assert!(trie.mark_init(&s).is_ok());
        assert!(trie.mark_moved(&sa).is_ok());
        assert_eq!(trie.check_reinit(&sa), Ok(ReinitStatus::Clean));
        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwritePartial));

        assert!(trie.mark_init(&sa).is_ok());
        assert_eq!(
            (trie.state_of(&sa), trie.state_of(&sb), trie.state_of(&s)),
            (
                Some(InitState::Init),
                Some(InitState::Init),
                Some(InitState::Init)
            )
        );
        assert_eq!(trie.check_readable(&s), Ok(()));
        assert_eq!(trie.check_reinit(&s), Ok(ReinitStatus::OverwriteLive));
    }

    #[test]
    fn conditional_branch_init_and_move_join_conservatively() {
        let mut base = PlaceTrie::new();
        base.declare_local(0);
        base.declare_local(1);
        base.declare_local_with_fields(2, 2);
        let (x, y, s) = (Place::local(0), Place::local(1), Place::local(2));

        assert!(base.mark_init(&y).is_ok());
        assert!(base.mark_init(&s).is_ok());

        let mut branch_a = base.clone();
        assert!(branch_a.mark_init(&x).is_ok());
        assert!(branch_a.mark_moved(&s.field(0)).is_ok());
        let mut branch_b = base;
        assert!(branch_b.mark_moved(&y).is_ok());

        let joined = PlaceTrie::join_branches(&branch_a, &branch_b);
        assert_eq!(joined.state_of(&x), Some(InitState::PartiallyMoved));
        assert!(joined.check_readable(&x).is_err());
        assert_eq!(
            joined.check_reinit(&x),
            Ok(ReinitStatus::ConditionalDropRequired)
        );
        assert_eq!(joined.state_of(&y), Some(InitState::PartiallyMoved));
        assert!(joined.check_readable(&y).is_err());
        assert_eq!(
            joined.state_of(&s.field(0)),
            Some(InitState::PartiallyMoved)
        );
        assert_eq!(joined.check_readable(&s.field(1)), Ok(()));
        assert_eq!(
            joined.compute_lifo_drops(),
            vec![
                drop_ob(s.field(1), DropKind::Static),
                drop_ob(s.field(0), DropKind::Conditional),
                drop_ob(y, DropKind::Conditional),
                drop_ob(x, DropKind::Conditional),
            ]
        );
    }

    #[test]
    fn lifo_drop_ordering_skips_moved_subfields_and_uninit_locals() {
        let mut trie = PlaceTrie::new();
        trie.declare_local(10);
        trie.declare_local(20);
        trie.declare_local_with_fields(30, 3);
        trie.declare_local(40);
        assert!(trie.mark_init(&Place::local(10)).is_ok());
        assert!(trie.mark_init(&Place::local(30)).is_ok());
        assert!(trie.mark_moved(&Place::local(30).field(1)).is_ok());
        assert!(trie.mark_init(&Place::local(40)).is_ok());
        assert!(trie.mark_moved(&Place::local(40)).is_ok());
        assert_eq!(
            trie.compute_lifo_drops(),
            vec![
                drop_ob(Place::local(30).field(2), DropKind::Static),
                drop_ob(Place::local(30).field(0), DropKind::Static),
                drop_ob(Place::local(10), DropKind::Static),
            ]
        );
    }
}
