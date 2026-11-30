//! Brandner-style 64-loan bitset Non-Lexical Lifetimes (NLL) borrow checker
//! over [`PlaceTrie`] paths.
//!
//! Aligns with `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` §2.2.

use std::collections::BTreeMap;

use crate::place_trie::{Place, PlaceTrie};

/// Maximum number of concurrent loans supported by the 64-bit fast-path bitset.
pub const MAX_LOANS: usize = 64;

/// Compact identifier for a single borrow loan (`0..64`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LoanId(pub u8);

impl LoanId {
    /// Constructs a validated `LoanId` in `0..64`.
    pub fn new(id: u8) -> Result<Self, BorrowError> {
        if usize::from(id) >= MAX_LOANS {
            return Err(BorrowError::LoanBudgetExceeded {
                attempted: usize::from(id) + 1,
                limit: MAX_LOANS,
            });
        }
        Ok(Self(id))
    }

    /// Returns the 0-based index of this loan.
    #[must_use]
    pub const fn index(self) -> usize {
        self.0 as usize
    }

    /// Returns the single-bit mask corresponding to this loan.
    #[must_use]
    pub const fn bit(self) -> u64 {
        1u64 << (self.0 as u32)
    }
}

/// 64-bit bitmask representing a set of active [`LoanId`]s with O(1) lattice operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct LoanSet(pub u64);

impl LoanSet {
    /// The empty loan set.
    pub const EMPTY: Self = Self(0);

    /// Creates a loan set containing a single loan.
    #[must_use]
    pub const fn singleton(id: LoanId) -> Self {
        Self(id.bit())
    }

    /// Returns `true` iff no loans are present.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Returns the number of loans in the set.
    #[must_use]
    pub const fn len(self) -> u32 {
        self.0.count_ones()
    }

    /// Returns `true` iff `id` is a member of this set.
    #[must_use]
    pub const fn contains(self, id: LoanId) -> bool {
        (self.0 & id.bit()) != 0
    }

    /// Inserts `id` into the set.
    pub fn insert(&mut self, id: LoanId) {
        self.0 |= id.bit();
    }

    /// Removes `id` from the set.
    pub fn remove(&mut self, id: LoanId) {
        self.0 &= !id.bit();
    }

    /// Returns the union of two loan sets.
    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// Returns the intersection of two loan sets.
    #[must_use]
    pub const fn intersection(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    /// Returns the set difference `self \ other`.
    #[must_use]
    pub const fn difference(self, other: Self) -> Self {
        Self(self.0 & !other.0)
    }

    /// Iterates over all [`LoanId`]s in ascending order.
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
    /// Immutable shared borrow (`&T` / `FrozenView<T>`).
    Shared,
    /// Exclusive mutable borrow (`&mut T`).
    Mut,
}

/// A program point identifying a specific statement inside a CFG basic block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Point {
    /// Basic block identifier.
    pub block: u32,
    /// 0-based statement index within `block`.
    pub stmt: u32,
}

impl Point {
    /// Creates a new program point `(block, stmt)`.
    #[must_use]
    pub const fn new(block: u32, stmt: u32) -> Self {
        Self { block, stmt }
    }
}

/// Metadata for a single loan issued in a function body.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Loan {
    /// Unique 0..64 identifier for this loan.
    pub id: LoanId,
    /// Borrowed memory place.
    pub place: Place,
    /// Shared or mutable borrow kind.
    pub kind: BorrowKind,
    /// Local variable holding the borrow reference.
    pub holder: u32,
    /// Program point where this loan is issued.
    pub issued_at: Point,
}

/// Borrow-checking errors detected by the NLL solver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BorrowError {
    /// Attempted to mutate, mutably borrow, or move a place while an overlapping loan is live.
    MutWhileBorrowed {
        point: Point,
        place: Place,
        conflicting_loan: LoanId,
    },
    /// Attempted to read or shared-borrow a place while an overlapping mutable loan is live.
    ReadWhileMutBorrowed {
        point: Point,
        place: Place,
        conflicting_loan: LoanId,
    },
    /// Attempted to read, borrow, or move a place that is uninitialized, moved, or partially moved.
    UseAfterMove { point: Point, place: Place },
    /// Function exceeded the 64-loan bitset budget.
    LoanBudgetExceeded { attempted: usize, limit: usize },
}

/// Disjoint-field alias check over two [`Place`] paths.
///
/// Returns `true` iff `a` and `b` overlap (e.g., `a` and `a.x` conflict),
/// and `false` iff they are proven disjoint (e.g., `a.x` and `a.y` are disjoint).
#[must_use]
pub fn places_conflict(a: &Place, b: &Place) -> bool {
    a.overlaps(b)
}

/// A single CFG statement analyzed by [`BorrowChecker`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stmt {
    /// Initializes or overwrites `place`.
    Assign { place: Place },
    /// Reads `place` without moving ownership.
    Read { place: Place },
    /// Moves ownership out of `place`.
    Move { place: Place },
    /// Issues a borrow of `place` stored into `holder`.
    Borrow {
        holder: u32,
        place: Place,
        kind: BorrowKind,
    },
    /// Uses the reference stored in `holder`, keeping its loan(s) live up to this point.
    UseHolder { holder: u32 },
    /// Marks a local variable dead, killing any loans held by `local`.
    StorageDead { local: u32 },
}

/// A CFG basic block containing sequential statements and outgoing successor block IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BasicBlock {
    pub id: u32,
    pub stmts: Vec<Stmt>,
    pub successors: Vec<u32>,
}

impl BasicBlock {
    /// Creates a new basic block with the given ID, statements, and successor IDs.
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
    /// Declared locals as `(local_id, optional_field_count)`.
    pub locals: Vec<(u32, Option<u32>)>,
    /// Basic blocks indexed by `BasicBlock::id`.
    pub blocks: BTreeMap<u32, BasicBlock>,
    /// Entry block ID.
    pub entry: u32,
}

impl BorrowCfg {
    /// Creates an empty CFG with the given entry block ID.
    #[must_use]
    pub fn new(entry: u32) -> Self {
        Self {
            locals: Vec::new(),
            blocks: BTreeMap::new(),
            entry,
        }
    }

    /// Declares a scalar local variable.
    pub fn declare_local(&mut self, local_id: u32) {
        self.locals.push((local_id, None));
    }

    /// Declares an aggregate local variable with `field_count` fields.
    pub fn declare_local_with_fields(&mut self, local_id: u32, field_count: u32) {
        self.locals.push((local_id, Some(field_count)));
    }

    /// Inserts or replaces a basic block in the CFG.
    pub fn add_block(&mut self, block: BasicBlock) {
        self.blocks.insert(block.id, block);
    }

    fn initial_trie(&self) -> PlaceTrie {
        let mut trie = PlaceTrie::new();
        for &(id, fields) in &self.locals {
            if let Some(count) = fields {
                trie.declare_local_with_fields(id, count);
            } else {
                trie.declare_local(id);
            }
        }
        trie
    }

    fn predecessors(&self) -> BTreeMap<u32, Vec<u32>> {
        let mut preds: BTreeMap<u32, Vec<u32>> = self
            .blocks
            .keys()
            .copied()
            .map(|id| (id, Vec::new()))
            .collect();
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
    /// All loans issued in the function, indexed by [`LoanId::index`].
    pub loans: Vec<Loan>,
    /// Point-wise active loans immediately before each statement executes.
    pub live_loans_before: BTreeMap<Point, LoanSet>,
    /// All borrow and move errors detected.
    pub errors: Vec<BorrowError>,
}

impl NllAnalysis {
    /// Returns `true` iff no borrow or move errors were detected.
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.errors.is_empty()
    }

    /// Returns the set of active loans immediately before `point`.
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
            Err((partial_loans, err)) => {
                return NllAnalysis {
                    loans: partial_loans,
                    live_loans_before: BTreeMap::new(),
                    errors: vec![err],
                };
            }
        };

        let preds = cfg.predecessors();
        let reach_before = solve_forward_reaching(cfg, &preds, &stmt_loan_id, &holder_loans);
        let demand_before = solve_backward_demand(cfg, &holder_loans);

        // Point-wise active loans = forward_reaching ∩ backward_demand.
        let mut live_loans_before = BTreeMap::new();
        for (&point, &reach) in &reach_before {
            let demand = demand_before
                .get(&point)
                .copied()
                .unwrap_or(LoanSet::EMPTY);
            live_loans_before.insert(point, reach.intersection(demand));
        }

        let trie_in_block = solve_place_trie_in(cfg, &preds);
        let errors = verify_statements(cfg, &loans, &live_loans_before, &trie_in_block);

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

fn stmt_index_u32(idx: usize) -> u32 {
    u32::try_from(idx).unwrap_or(u32::MAX)
}

fn register_loans(cfg: &BorrowCfg) -> Result<RegisteredLoans, (Vec<Loan>, BorrowError)> {
    let mut loans = Vec::new();
    let mut stmt_loan_id: BTreeMap<Point, LoanId> = BTreeMap::new();
    let mut holder_loans: BTreeMap<u32, LoanSet> = BTreeMap::new();

    for block in cfg.blocks.values() {
        for (idx, stmt) in block.stmts.iter().enumerate() {
            if let Stmt::Borrow {
                holder,
                place,
                kind,
            } = stmt
            {
                let next_idx = loans.len();
                if next_idx >= MAX_LOANS {
                    let err = BorrowError::LoanBudgetExceeded {
                        attempted: next_idx + 1,
                        limit: MAX_LOANS,
                    };
                    return Err((loans, err));
                }
                let id = LoanId(u8::try_from(next_idx).unwrap_or(0));
                let point = Point::new(block.id, stmt_index_u32(idx));
                loans.push(Loan {
                    id,
                    place: place.clone(),
                    kind: *kind,
                    holder: *holder,
                    issued_at: point,
                });
                stmt_loan_id.insert(point, id);
                holder_loans.entry(*holder).or_default().insert(id);
            }
        }
    }

    Ok((loans, stmt_loan_id, holder_loans))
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
            let point = Point::new(block.id, stmt_index_u32(idx));
            let active = live_loans_before
                .get(&point)
                .copied()
                .unwrap_or(LoanSet::EMPTY);

            match stmt {
                Stmt::Assign { place } => {
                    check_write_conflicts(point, place, active, loans, &mut errors);
                    let _ = trie.mark_init(place);
                }
                Stmt::Read { place } => {
                    if trie.check_readable(place).is_err() {
                        errors.push(BorrowError::UseAfterMove {
                            point,
                            place: place.clone(),
                        });
                    }
                    check_read_conflicts(point, place, active, loans, &mut errors);
                }
                Stmt::Move { place } => {
                    check_write_conflicts(point, place, active, loans, &mut errors);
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
                    if trie.check_readable(place).is_err() {
                        errors.push(BorrowError::UseAfterMove {
                            point,
                            place: place.clone(),
                        });
                    }
                    match kind {
                        BorrowKind::Shared => {
                            check_read_conflicts(point, place, active, loans, &mut errors);
                        }
                        BorrowKind::Mut => {
                            check_write_conflicts(point, place, active, loans, &mut errors);
                        }
                    }
                    let _ = trie.mark_init(&Place::local(*holder));
                }
                Stmt::UseHolder { holder } => {
                    let holder_place = Place::local(*holder);
                    if trie.check_readable(&holder_place).is_err() {
                        errors.push(BorrowError::UseAfterMove {
                            point,
                            place: holder_place,
                        });
                    }
                }
                Stmt::StorageDead { local: _ } => {}
            }
        }
    }
    errors
}

fn holder_kill_set(holder: u32, holder_loans: &BTreeMap<u32, LoanSet>) -> LoanSet {
    holder_loans
        .get(&holder)
        .copied()
        .unwrap_or(LoanSet::EMPTY)
}

fn solve_forward_reaching(
    cfg: &BorrowCfg,
    preds: &BTreeMap<u32, Vec<u32>>,
    stmt_loan_id: &BTreeMap<Point, LoanId>,
    holder_loans: &BTreeMap<u32, LoanSet>,
) -> BTreeMap<Point, LoanSet> {
    let mut block_out: BTreeMap<u32, LoanSet> = cfg
        .blocks
        .keys()
        .copied()
        .map(|id| (id, LoanSet::EMPTY))
        .collect();
    let mut reach_before: BTreeMap<Point, LoanSet> = BTreeMap::new();

    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values() {
            let mut state = LoanSet::EMPTY;
            if let Some(pred_list) = preds.get(&block.id) {
                for &p in pred_list {
                    if let Some(&pred_out) = block_out.get(&p) {
                        state = state.union(pred_out);
                    }
                }
            }

            for (idx, stmt) in block.stmts.iter().enumerate() {
                let point = Point::new(block.id, stmt_index_u32(idx));
                reach_before.insert(point, state);
                match stmt {
                    Stmt::Borrow { holder, .. } => {
                        let killed = holder_kill_set(*holder, holder_loans);
                        state = state.difference(killed);
                        if let Some(&loan_id) = stmt_loan_id.get(&point) {
                            state.insert(loan_id);
                        }
                    }
                    Stmt::Assign { place } if place.path.is_empty() => {
                        let killed = holder_kill_set(place.root, holder_loans);
                        state = state.difference(killed);
                    }
                    Stmt::StorageDead { local } => {
                        let killed = holder_kill_set(*local, holder_loans);
                        state = state.difference(killed);
                    }
                    _ => {}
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
    let mut block_in: BTreeMap<u32, LoanSet> = cfg
        .blocks
        .keys()
        .copied()
        .map(|id| (id, LoanSet::EMPTY))
        .collect();
    let mut demand_before: BTreeMap<Point, LoanSet> = BTreeMap::new();

    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values().rev() {
            let mut state = LoanSet::EMPTY;
            for &succ in &block.successors {
                if let Some(&succ_in) = block_in.get(&succ) {
                    state = state.union(succ_in);
                }
            }

            for (idx, stmt) in block.stmts.iter().enumerate().rev() {
                let point = Point::new(block.id, stmt_index_u32(idx));
                match stmt {
                    Stmt::UseHolder { holder } => {
                        let needed = holder_kill_set(*holder, holder_loans);
                        state = state.union(needed);
                    }
                    Stmt::Borrow { holder, .. } => {
                        let killed = holder_kill_set(*holder, holder_loans);
                        state = state.difference(killed);
                    }
                    Stmt::Assign { place } if place.path.is_empty() => {
                        let killed = holder_kill_set(place.root, holder_loans);
                        state = state.difference(killed);
                    }
                    Stmt::StorageDead { local } => {
                        let killed = holder_kill_set(*local, holder_loans);
                        state = state.difference(killed);
                    }
                    _ => {}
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
    let mut block_in: BTreeMap<u32, PlaceTrie> = BTreeMap::new();
    let mut block_out: BTreeMap<u32, PlaceTrie> = BTreeMap::new();

    if cfg.blocks.contains_key(&cfg.entry) {
        block_in.insert(cfg.entry, cfg.initial_trie());
    }

    let mut changed = true;
    while changed {
        changed = false;
        for block in cfg.blocks.values() {
            let in_state = if block.id == cfg.entry {
                let mut acc = cfg.initial_trie();
                if let Some(pred_list) = preds.get(&block.id) {
                    for &p in pred_list {
                        if let Some(pred_out) = block_out.get(&p) {
                            acc = PlaceTrie::join_branches(&acc, pred_out);
                        }
                    }
                }
                acc
            } else {
                let mut acc: Option<PlaceTrie> = None;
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
                let Some(t) = acc else {
                    continue;
                };
                t
            };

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

fn check_write_conflicts(
    point: Point,
    place: &Place,
    active: LoanSet,
    loans: &[Loan],
    errors: &mut Vec<BorrowError>,
) {
    for loan_id in active.iter() {
        let loan = &loans[loan_id.index()];
        if places_conflict(place, &loan.place) {
            errors.push(BorrowError::MutWhileBorrowed {
                point,
                place: place.clone(),
                conflicting_loan: loan_id,
            });
        }
    }
}

fn check_read_conflicts(
    point: Point,
    place: &Place,
    active: LoanSet,
    loans: &[Loan],
    errors: &mut Vec<BorrowError>,
) {
    for loan_id in active.iter() {
        let loan = &loans[loan_id.index()];
        if loan.kind == BorrowKind::Mut && places_conflict(place, &loan.place) {
            errors.push(BorrowError::ReadWhileMutBorrowed {
                point,
                place: place.clone(),
                conflicting_loan: loan_id,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disjoint_field_mut_borrows_are_allowed() {
        let a = Place::local(0);
        let ax = a.field(0);
        let ay = a.field(1);

        assert!(!places_conflict(&ax, &ay));
        assert!(places_conflict(&a, &ax));
        assert!(places_conflict(&a.index(), &a.index()));

        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local_with_fields(0, 2); // a
        cfg.declare_local(1); // r1
        cfg.declare_local(2); // r2
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a },
                Stmt::Borrow {
                    holder: 1,
                    place: ax,
                    kind: BorrowKind::Mut,
                },
                Stmt::Borrow {
                    holder: 2,
                    place: ay,
                    kind: BorrowKind::Mut,
                },
                Stmt::UseHolder { holder: 1 },
                Stmt::UseHolder { holder: 2 },
            ],
            vec![],
        ));

        let analysis = BorrowChecker::check(&cfg);
        assert!(analysis.is_ok(), "unexpected errors: {analysis:?}");
    }

    #[test]
    fn conflicting_mut_borrows_and_read_while_mut_borrowed_fail() {
        let a = Place::local(0);
        let ax = a.field(0);

        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local_with_fields(0, 2); // a
        cfg.declare_local(1); // r1
        cfg.declare_local(2); // r2
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::Borrow {
                    holder: 1,
                    place: a.clone(),
                    kind: BorrowKind::Mut,
                },
                // Conflicting mutable borrow of subfield a.x while a is mutably borrowed.
                Stmt::Borrow {
                    holder: 2,
                    place: ax.clone(),
                    kind: BorrowKind::Mut,
                },
                // Reading a.x while a is mutably borrowed.
                Stmt::Read { place: ax.clone() },
                Stmt::UseHolder { holder: 1 },
                Stmt::UseHolder { holder: 2 },
            ],
            vec![],
        ));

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

        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local(0); // a
        cfg.declare_local(1); // r
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::Borrow {
                    holder: 1,
                    place: a.clone(),
                    kind: BorrowKind::Shared,
                },
                Stmt::UseHolder { holder: 1 },
                // r is dead here -> loan 0 released non-lexically before scope exit.
                Stmt::Assign { place: a },
            ],
            vec![],
        ));

        let analysis = BorrowChecker::check(&cfg).expect("NLL early release must succeed");
        assert!(analysis.live_loans_at(Point::new(0, 2)).contains(LoanId(0)));
        assert!(analysis.live_loans_at(Point::new(0, 3)).is_empty());
    }

    #[test]
    fn loop_back_edge_detects_cross_iteration_borrow_conflict() {
        let a = Place::local(0);

        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local(0); // a
        cfg.declare_local(1); // r
        // Entry initializes `a` and jumps to loop header (block 1).
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::Borrow {
                    holder: 1,
                    place: a.clone(),
                    kind: BorrowKind::Shared,
                },
            ],
            vec![1],
        ));
        // Loop body mutates `a`, then uses `r` and loops back to block 1.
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

        let mut cfg = BorrowCfg::new(0);
        cfg.declare_local(0);
        cfg.add_block(BasicBlock::new(
            0,
            vec![
                Stmt::Assign { place: a.clone() },
                Stmt::Move { place: a.clone() },
                Stmt::Read { place: a.clone() },
            ],
            vec![],
        ));

        let errors = BorrowChecker::check(&cfg).expect_err("expected use-after-move");
        assert_eq!(
            errors,
            vec![BorrowError::UseAfterMove {
                point: Point::new(0, 2),
                place: a,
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
            stmts.push(Stmt::Borrow {
                holder: i,
                place: a.clone(),
                kind: BorrowKind::Shared,
            });
        }
        cfg.add_block(BasicBlock::new(0, stmts, vec![]));

        let errors = BorrowChecker::check(&cfg).expect_err("expected loan budget error");
        assert_eq!(
            errors,
            vec![BorrowError::LoanBudgetExceeded {
                attempted: 65,
                limit: MAX_LOANS,
            }]
        );
    }
}
