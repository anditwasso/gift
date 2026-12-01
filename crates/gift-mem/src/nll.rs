//! Brandner-style 64-loan bitset Non-Lexical Lifetimes (NLL) borrow checker
//! over [`PlaceTrie`] paths (`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` §2.2).

use std::collections::BTreeMap;

use crate::place_trie::{Place, PlaceTrie};

/// Maximum number of concurrent loans supported by the 64-bit fast-path bitset.
pub const MAX_LOANS: usize = 64;

/// Compact identifier for a single borrow loan (`0..64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LoanId(pub u8);

impl LoanId {
    pub fn new(id: u8) -> Result<Self, BorrowError> {
        if usize::from(id) >= MAX_LOANS {
            return Err(BorrowError::LoanBudgetExceeded {
                attempted: usize::from(id) + 1,
                limit: MAX_LOANS,
            });
        }
        Ok(Self(id))
    }

    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }
    #[must_use]
    pub const fn bit(self) -> u64 {
        1u64 << (self.0 as u32)
    }
}

/// 64-bit bitmask representing a set of active [`LoanId`]s with O(1) lattice operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LoanSet(pub u64);

impl LoanSet {
    pub const EMPTY: Self = Self(0);
    #[must_use]
    pub const fn singleton(id: LoanId) -> Self {
        Self(id.bit())
    }
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
    #[must_use]
    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }
    #[must_use]
    pub const fn contains(self, id: LoanId) -> bool {
        (self.0 & id.bit()) != 0
    }
    pub fn insert(&mut self, id: LoanId) {
        self.0 |= id.bit();
    }
    pub fn remove(&mut self, id: LoanId) {
        self.0 &= !id.bit();
    }
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }
    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }
    #[must_use]
    pub const fn iter(self) -> LoanSetIter {
        LoanSetIter(self.0)
    }
}

/// Zero-allocation iterator over the set bits of a [`LoanSet`].
#[derive(Debug, Clone)]
pub struct LoanSetIter(u64);

impl Iterator for LoanSetIter {
    type Item = LoanId;
    fn next(&mut self) -> Option<Self::Item> {
        if self.0 == 0 {
            return None;
        }
        let tz = u8::try_from(self.0.trailing_zeros()).unwrap_or(0);
        self.0 &= self.0 - 1;
        Some(LoanId(tz))
    }
}

/// Mutability kind of a borrow loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BorrowKind {
    Shared,
    Mut,
}

/// A program point identifying a specific statement inside a CFG basic block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    pub block: u32,
    pub stmt: u32,
}

impl Point {
    #[must_use]
    pub const fn new(block: u32, stmt: u32) -> Self {
        Self { block, stmt }
    }
}

/// Metadata for a single loan issued in a function body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Loan {
    pub id: LoanId,
    pub place: Place,
    pub kind: BorrowKind,
    pub holder: u32,
    pub issued_at: Point,
}

/// Borrow-checking errors detected by the NLL solver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BorrowError {
    MutWhileBorrowed {
        point: Point,
        place: Place,
        conflicting_loan: LoanId,
    },
    ReadWhileMutBorrowed {
        point: Point,
        place: Place,
        conflicting_loan: LoanId,
    },
    UseAfterMove {
        point: Point,
        place: Place,
    },
    LoanBudgetExceeded {
        attempted: usize,
        limit: usize,
    },
}

/// Disjoint-field alias check over two [`Place`] paths.
#[must_use]
pub fn places_conflict(a: &Place, b: &Place) -> bool {
    a.overlaps(b)
}

/// A single CFG statement analyzed by [`BorrowChecker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    Assign {
        place: Place,
    },
    Read {
        place: Place,
    },
    Move {
        place: Place,
    },
    Borrow {
        holder: u32,
        place: Place,
        kind: BorrowKind,
    },
    UseHolder {
        holder: u32,
    },
    StorageDead {
        local: u32,
    },
}

/// A CFG basic block containing sequential statements and outgoing successor block IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: u32,
    pub stmts: Vec<Stmt>,
    pub successors: Vec<u32>,
}

impl BasicBlock {
    #[must_use]
    pub fn new(id: u32, stmts: Vec<Stmt>, successors: Vec<u32>) -> Self {
        Self {
            id,
            stmts,
            successors,
        }
    }
}

/// Control-flow graph input for the NLL borrow checker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BorrowCfg {
    pub locals: Vec<(u32, Option<u32>)>,
    pub blocks: BTreeMap<u32, BasicBlock>,
    pub entry: u32,
}

impl BorrowCfg {
    #[must_use]
    pub fn new(entry: u32) -> Self {
        Self {
            locals: Vec::new(),
            blocks: BTreeMap::new(),
            entry,
        }
    }
    pub fn declare_local(&mut self, local_id: u32) {
        self.locals.push((local_id, None));
    }
    pub fn declare_local_with_fields(&mut self, local_id: u32, field_count: u32) {
        self.locals.push((local_id, Some(field_count)));
    }
    pub fn add_block(&mut self, block: BasicBlock) {
        self.blocks.insert(block.id, block);
    }

    fn initial_trie(&self) -> PlaceTrie {
        let mut trie = PlaceTrie::new();
        for &(id, fields) in &self.locals {
            match fields {
                Some(count) => trie.declare_local_with_fields(id, count),
                None => trie.declare_local(id),
            }
        }
        trie
    }

    fn predecessors(&self) -> BTreeMap<u32, Vec<u32>> {
        let mut preds: BTreeMap<u32, Vec<u32>> =
            self.blocks.keys().map(|&id| (id, Vec::new())).collect();
        for block in self.blocks.values() {
            for &succ in &block.successors {
                if let Some(list) = preds.get_mut(&succ) {
                    list.push(block.id);
                }
            }
        }
        preds
    }
}

/// Output of the NLL borrow checker, including point-wise live loan sets and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NllAnalysis {
    pub loans: Vec<Loan>,
    pub live_loans_before: BTreeMap<Point, LoanSet>,
    pub errors: Vec<BorrowError>,
}

impl NllAnalysis {
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }
    #[must_use]
    pub fn live_loans_at(&self, point: Point) -> LoanSet {
        self.live_loans_before
            .get(&point)
            .copied()
            .unwrap_or(LoanSet::EMPTY)
    }
}

/// Brandner-style 64-loan bitset NLL borrow checker.
#[derive(Debug, Default)]
pub struct BorrowChecker;

impl BorrowChecker {
    /// Runs full NLL borrow checking and returns the complete [`NllAnalysis`].
    #[must_use]
    pub fn analyze(cfg: &BorrowCfg) -> NllAnalysis {
        let (loans, stmt_loan_id, holder_loans) = match register_loans(cfg) {
            Ok(registered) => registered,
            Err((loans, err)) => {
                return NllAnalysis {
                    loans,
                    live_loans_before: BTreeMap::new(),
                    errors: vec![err],
                };
            }
        };
        let preds = cfg.predecessors();
        let reach = solve_forward_reaching(cfg, &preds, &stmt_loan_id, &holder_loans);
        let demand = solve_backward_demand(cfg, &holder_loans);
        let live_loans_before: BTreeMap<Point, LoanSet> = reach
            .iter()
            .map(|(&pt, &r)| {
                (
                    pt,
                    r.intersection(demand.get(&pt).copied().unwrap_or(LoanSet::EMPTY)),
                )
            })
            .collect();
        let trie_in = solve_place_trie_in(cfg, &preds);
        let errors = verify_statements(cfg, &loans, &live_loans_before, &trie_in);
        NllAnalysis {
            loans,
            live_loans_before,
            errors,
        }
    }

    /// Runs NLL borrow checking, returning `Ok(analysis)` if error-free or `Err(errors)`.
    pub fn check(cfg: &BorrowCfg) -> Result<NllAnalysis, Vec<BorrowError>> {
        let analysis = Self::analyze(cfg);
        if analysis.is_ok() {
            Ok(analysis)
        } else {
            Err(analysis.errors)
        }
    }
}

type RegisteredLoans = (Vec<Loan>, BTreeMap<Point, LoanId>, BTreeMap<u32, LoanSet>);

fn stmt_idx(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

fn holder_loans_of(holder: u32, map: &BTreeMap<u32, LoanSet>) -> LoanSet {
    map.get(&holder).copied().unwrap_or(LoanSet::EMPTY)
}

fn stmt_killed_holder(stmt: &Stmt) -> Option<u32> {
    match stmt {
        Stmt::Borrow { holder, .. } => Some(*holder),
        Stmt::Assign { place } if place.path.is_empty() => Some(place.root),
        Stmt::StorageDead { local } => Some(*local),
        _ => None,
    }
}

fn union_sets(ids: &[u32], map: &BTreeMap<u32, LoanSet>) -> LoanSet {
    ids.iter()
        .filter_map(|id| map.get(id).copied())
        .fold(LoanSet::EMPTY, LoanSet::union)
}

fn register_loans(cfg: &BorrowCfg) -> Result<RegisteredLoans, (Vec<Loan>, BorrowError)> {
    let (mut loans, mut stmt_loan_id, mut holder_loans) =
        (Vec::new(), BTreeMap::new(), BTreeMap::<u32, LoanSet>::new());
    for block in cfg.blocks.values() {
        for (idx, stmt) in block.stmts.iter().enumerate() {
            let Stmt::Borrow {
                holder,
                place,
                kind,
            } = stmt
            else {
                continue;
            };
            let next_idx = loans.len();
            if next_idx >= MAX_LOANS {
                return Err((
                    loans,
                    BorrowError::LoanBudgetExceeded {
                        attempted: next_idx + 1,
                        limit: MAX_LOANS,
                    },
                ));
            }
            let id = LoanId(u8::try_from(next_idx).unwrap_or(0));
            let issued_at = Point::new(block.id, stmt_idx(idx));
            loans.push(Loan {
                id,
                place: place.clone(),
                kind: *kind,
                holder: *holder,
                issued_at,
            });
            stmt_loan_id.insert(issued_at, id);
            holder_loans.entry(*holder).or_default().insert(id);
        }
    }
    Ok((loans, stmt_loan_id, holder_loans))
}

fn check_readable_or_err(
    trie: &PlaceTrie,
    point: Point,
    place: &Place,
    errors: &mut Vec<BorrowError>,
) {
    if trie.check_readable(place).is_err() {
        errors.push(BorrowError::UseAfterMove {
            point,
            place: place.clone(),
        });
    }
}

fn verify_statements(
    cfg: &BorrowCfg,
    loans: &[Loan],
    live_loans_before: &BTreeMap<Point, LoanSet>,
    trie_in_block: &BTreeMap<u32, PlaceTrie>,
) -> Vec<BorrowError> {
    let mut errors = Vec::new();
    for block in cfg.blocks.values() {
        let mut trie = trie_in_block
            .get(&block.id)
            .cloned()
            .unwrap_or_else(|| cfg.initial_trie());
        for (idx, stmt) in block.stmts.iter().enumerate() {
            let point = Point::new(block.id, stmt_idx(idx));
            let active = live_loans_before
                .get(&point)
                .copied()
                .unwrap_or(LoanSet::EMPTY);
            match stmt {
                Stmt::Assign { place } => {
                    check_conflicts(point, place, active, loans, true, &mut errors);
                    let _ = trie.mark_init(place);
                }
                Stmt::Read { place } => {
                    check_readable_or_err(&trie, point, place, &mut errors);
                    check_conflicts(point, place, active, loans, false, &mut errors);
                }
                Stmt::Move { place } => {
                    check_conflicts(point, place, active, loans, true, &mut errors);
                    if trie.mark_moved(place).is_err() {
                        errors.push(BorrowError::UseAfterMove {
                            point,
                            place: place.clone(),
                        });
                    }
                }
                Stmt::Borrow {
                    holder,
                    place,
                    kind,
                } => {
                    check_readable_or_err(&trie, point, place, &mut errors);
                    check_conflicts(
                        point,
                        place,
                        active,
                        loans,
                        *kind == BorrowKind::Mut,
                        &mut errors,
                    );
                    let _ = trie.mark_init(&Place::local(*holder));
                }
                Stmt::UseHolder { holder } => {
                    check_readable_or_err(&trie, point, &Place::local(*holder), &mut errors);
                }
                Stmt::StorageDead { .. } => {}
            }
        }
    }
    errors
}

fn solve_forward_reaching(
    cfg: &BorrowCfg,
    preds: &BTreeMap<u32, Vec<u32>>,
    stmt_loan_id: &BTreeMap<Point, LoanId>,
    holder_loans: &BTreeMap<u32, LoanSet>,
) -> BTreeMap<Point, LoanSet> {
    let mut block_out: BTreeMap<u32, LoanSet> =
        cfg.blocks.keys().map(|&id| (id, LoanSet::EMPTY)).collect();
    let mut reach_before = BTreeMap::new();
    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values() {
            let mut state = preds
                .get(&block.id)
                .map_or(LoanSet::EMPTY, |ps| union_sets(ps, &block_out));
            for (idx, stmt) in block.stmts.iter().enumerate() {
                let point = Point::new(block.id, stmt_idx(idx));
                reach_before.insert(point, state);
                if let Some(h) = stmt_killed_holder(stmt) {
                    state = state.difference(holder_loans_of(h, holder_loans));
                }
                if let Stmt::Borrow { .. } = stmt
                    && let Some(&loan_id) = stmt_loan_id.get(&point)
                {
                    state.insert(loan_id);
                }
            }
            if block_out.get(&block.id).copied() != Some(state) {
                block_out.insert(block.id, state);
                changed = true;
            }
        }
    }
    reach_before
}

fn solve_backward_demand(
    cfg: &BorrowCfg,
    holder_loans: &BTreeMap<u32, LoanSet>,
) -> BTreeMap<Point, LoanSet> {
    let mut block_in: BTreeMap<u32, LoanSet> =
        cfg.blocks.keys().map(|&id| (id, LoanSet::EMPTY)).collect();
    let mut demand_before = BTreeMap::new();
    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values().rev() {
            let mut state = union_sets(&block.successors, &block_in);
            for (idx, stmt) in block.stmts.iter().enumerate().rev() {
                let point = Point::new(block.id, stmt_idx(idx));
                if let Stmt::UseHolder { holder } = stmt {
                    state = state.union(holder_loans_of(*holder, holder_loans));
                } else if let Some(h) = stmt_killed_holder(stmt) {
                    state = state.difference(holder_loans_of(h, holder_loans));
                }
                demand_before.insert(point, state);
            }
            if block_in.get(&block.id).copied() != Some(state) {
                block_in.insert(block.id, state);
                changed = true;
            }
        }
    }
    demand_before
}

fn solve_place_trie_in(
    cfg: &BorrowCfg,
    preds: &BTreeMap<u32, Vec<u32>>,
) -> BTreeMap<u32, PlaceTrie> {
    let (mut block_in, mut block_out) = (BTreeMap::new(), BTreeMap::<u32, PlaceTrie>::new());
    if cfg.blocks.contains_key(&cfg.entry) {
        block_in.insert(cfg.entry, cfg.initial_trie());
    }
    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values() {
            let mut acc = (block.id == cfg.entry).then(|| cfg.initial_trie());
            if let Some(pred_list) = preds.get(&block.id) {
                for &p in pred_list {
                    if let Some(pred_out) = block_out.get(&p) {
                        acc = Some(match acc {
                            Some(existing) => PlaceTrie::join_branches(&existing, pred_out),
                            None => pred_out.clone(),
                        });
                    }
                }
            }
            let Some(in_state) = acc else { continue };
            if block_in.get(&block.id) != Some(&in_state) {
                block_in.insert(block.id, in_state.clone());
                changed = true;
            }
            let mut out_state = in_state;
            for stmt in &block.stmts {
                match stmt {
                    Stmt::Assign { place } => {
                        let _ = out_state.mark_init(place);
                    }
                    Stmt::Move { place } => {
                        let _ = out_state.mark_moved(place);
                    }
                    Stmt::Borrow { holder, .. } => {
                        let _ = out_state.mark_init(&Place::local(*holder));
                    }
                    Stmt::Read { .. } | Stmt::UseHolder { .. } | Stmt::StorageDead { .. } => {}
                }
            }
            if block_out.get(&block.id) != Some(&out_state) {
                block_out.insert(block.id, out_state);
                changed = true;
            }
        }
    }
    block_in
}

fn check_conflicts(
    point: Point,
    place: &Place,
    active: LoanSet,
    loans: &[Loan],
    is_write: bool,
    errors: &mut Vec<BorrowError>,
) {
    for loan_id in active.iter() {
        let loan = &loans[loan_id.index()];
        if (is_write || loan.kind == BorrowKind::Mut) && places_conflict(place, &loan.place) {
            let err = if is_write {
                BorrowError::MutWhileBorrowed {
                    point,
                    place: place.clone(),
                    conflicting_loan: loan_id,
                }
            } else {
                BorrowError::ReadWhileMutBorrowed {
                    point,
                    place: place.clone(),
                    conflicting_loan: loan_id,
                }
            };
            errors.push(err);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn borrow(holder: u32, place: Place, kind: BorrowKind) -> Stmt {
        Stmt::Borrow {
            holder,
            place,
            kind,
        }
    }

    fn single_block_cfg(locals: &[(u32, Option<u32>)], stmts: Vec<Stmt>) -> BorrowCfg {
        let mut cfg = BorrowCfg::new(0);
        for &(id, fields) in locals {
            match fields {
                Some(n) => cfg.declare_local_with_fields(id, n),
                None => cfg.declare_local(id),
            }
        }
        cfg.add_block(BasicBlock::new(0, stmts, vec![]));
        cfg
    }

    #[test]
    fn disjoint_field_mut_borrows_are_allowed() {
        let (a, ax, ay) = (
            Place::local(0),
            Place::local(0).field(0),
            Place::local(0).field(1),
        );
        assert!(!places_conflict(&ax, &ay));
        assert!(places_conflict(&a, &ax));
        assert!(places_conflict(&a.index(), &a.index()));

        let cfg = single_block_cfg(
            &[(0, Some(2)), (1, None), (2, None)],
            vec![
                Stmt::Assign { place: a },
                borrow(1, ax, BorrowKind::Mut),
                borrow(2, ay, BorrowKind::Mut),
                Stmt::UseHolder { holder: 1 },
                Stmt::UseHolder { holder: 2 },
            ],
        );
        let analysis = BorrowChecker::check(&cfg);
        assert!(analysis.is_ok(), "unexpected errors: {analysis:?}");
    }

    #[test]
    fn conflicting_mut_borrows_and_read_while_mut_borrowed_fail() {
        let (a, ax) = (Place::local(0), Place::local(0).field(0));
        let cfg = single_block_cfg(
            &[(0, Some(2)), (1, None), (2, None)],
            vec![
                Stmt::Assign { place: a.clone() },
                borrow(1, a, BorrowKind::Mut),
                borrow(2, ax.clone(), BorrowKind::Mut),
                Stmt::Read { place: ax.clone() },
                Stmt::UseHolder { holder: 1 },
                Stmt::UseHolder { holder: 2 },
            ],
        );
        let errors = BorrowChecker::check(&cfg).expect_err("expected borrow conflicts");
        assert!(errors.contains(&BorrowError::MutWhileBorrowed {
            point: Point::new(0, 2),
            place: ax.clone(),
            conflicting_loan: LoanId(0),
        }));
        assert!(errors.contains(&BorrowError::ReadWhileMutBorrowed {
            point: Point::new(0, 3),
            place: ax,
            conflicting_loan: LoanId(0),
        }));
    }

    #[test]
    fn non_lexical_early_release_allows_mutation_after_last_use() {
        let a = Place::local(0);
        let cfg = single_block_cfg(
            &[(0, None), (1, None)],
            vec![
                Stmt::Assign { place: a.clone() },
                borrow(1, a.clone(), BorrowKind::Shared),
                Stmt::UseHolder { holder: 1 },
                Stmt::Assign { place: a },
            ],
        );
        let analysis = BorrowChecker::check(&cfg).expect("NLL early release must succeed");
        assert!(analysis.live_loans_at(Point::new(0, 2)).contains(LoanId(0)));
        assert!(analysis.live_loans_at(Point::new(0, 3)).is_empty());
    }

    #[test]
    fn loop_back_edge_detects_cross_iteration_borrow_conflict() {
        let a = Place::local(0);
        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local(0);
        cfg.declare_local(1);
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a.clone() },
                borrow(1, a.clone(), BorrowKind::Shared),
            ],
            vec![1],
        ));
        cfg.add_block(BasicBlock::new(
            1,
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::UseHolder { holder: 1 },
            ],
            vec![1, 2],
        ));
        cfg.add_block(BasicBlock::new(2, vec![], vec![]));

        let errors = BorrowChecker::check(&cfg).expect_err("expected loop borrow conflict");
        assert!(errors.contains(&BorrowError::MutWhileBorrowed {
            point: Point::new(1, 0),
            place: a,
            conflicting_loan: LoanId(0),
        }));
    }

    #[test]
    fn use_after_move_is_detected() {
        let a = Place::local(0);
        let cfg = single_block_cfg(
            &[(0, None)],
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::Move { place: a.clone() },
                Stmt::Read { place: a.clone() },
            ],
        );
        let errors = BorrowChecker::check(&cfg).expect_err("expected use-after-move");
        assert_eq!(
            errors,
            vec![BorrowError::UseAfterMove {
                point: Point::new(0, 2),
                place: a
            }]
        );
    }

    #[test]
    fn exceeding_64_loan_budget_returns_budget_error() {
        let a = Place::local(0);
        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local(0);
        let mut stmts = vec![Stmt::Assign { place: a.clone() }];
        for i in 1..=65u32 {
            cfg.declare_local(i);
            stmts.push(borrow(i, a.clone(), BorrowKind::Shared));
        }
        cfg.add_block(BasicBlock::new(0, stmts, vec![]));

        let errors = BorrowChecker::check(&cfg).expect_err("expected loan budget error");
        assert_eq!(
            errors,
            vec![BorrowError::LoanBudgetExceeded {
                attempted: 65,
                limit: MAX_LOANS
            }]
        );
    }
}
