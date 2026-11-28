// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! SPEC-M6 Lifeline 4 (#29): Pass-5 Causal UI & DBSP Z-Set incremental differential projection operators.
//!
//!
//!   `DbspZSet<T>`: finitely supported Z-Set (`BTreeMap<T, i64>`) guaranteeing zero-weight pruning and deterministic order.
//!
//!   Operators: `add`, `negate`, `sub`, `map`, `filter`, `flat_map`, `join_delta`, `distinct_delta`,
//!   `DbspIntegrator` (∫), `DbspDifferentiator` (Δ).
//!
//!   `Pass5CausalUiEngine`: enforces causal clock and `schema_fp` consistency, emitting O(|Δ|) `UiPatchBatch<V>`.

use std::collections::{BTreeMap, BTreeSet};

/// Causal batch epoch (prevents out-of-order rendering, duplicate delivery, and schema drift).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CausalEpoch {
    pub logical_clock: u64,
    pub causal_tx_id: u64,
    pub schema_fp: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CausalUiError {
    SchemaDrift {
        expected: u64,
        actual: u64,
    },
    OutOfOrder {
        last_clock: u64,
        received_clock: u64,
    },
}

/// DBSP Z-Set: finitely supported map from elements to signed integer weights (`i64`).
/// Core invariant: every stored entry has strictly non-zero weight (`w != 0`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DbspZSet<T: Ord> {
    weights: BTreeMap<T, i64>,
}

impl<T: Ord> Default for DbspZSet<T> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<T: Ord> DbspZSet<T> {
    pub fn empty() -> Self {
        Self {
            weights: BTreeMap::new(),
        }
    }

    pub fn singleton(item: T, weight: i64) -> Self {
        let mut z = Self::empty();
        z.insert_delta(item, weight);
        z
    }

    pub fn from_pairs<I: IntoIterator<Item = (T, i64)>>(iter: I) -> Self {
        let mut z = Self::empty();
        for (item, w) in iter {
            z.insert_delta(item, w);
        }
        z
    }

    /// Accumulates delta weight, immediately removing entries that reach zero to preserve finite support.
    pub fn insert_delta(&mut self, item: T, delta: i64) {
        if delta == 0 {
            return;
        }
        match self.weights.get_mut(&item) {
            Some(w) => {
                let next = w.saturating_add(delta);
                if next == 0 {
                    self.weights.remove(&item);
                } else {
                    *w = next;
                }
            }
            None => {
                self.weights.insert(item, delta);
            }
        }
    }

    pub fn weight(&self, item: &T) -> i64 {
        self.weights.get(item).copied().unwrap_or(0)
    }

    pub fn len(&self) -> usize {
        self.weights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.weights.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&T, i64)> {
        self.weights.iter().map(|(k, &w)| (k, w))
    }

    /// Checks whether the Z-Set is a strict set (every weight equals +1).
    pub fn is_positive_set(&self) -> bool {
        self.weights.values().all(|&w| w == 1)
    }
}

impl<T: Ord + Clone> DbspZSet<T> {
    /// Abelian group addition: `self + rhs`
    pub fn add(&self, rhs: &Self) -> Self {
        let mut out = self.clone();
        for (k, w) in rhs.iter() {
            out.insert_delta(k.clone(), w);
        }
        out
    }

    /// Abelian group negation: `-self`
    pub fn negate(&self) -> Self {
        let mut out = Self::empty();
        for (k, w) in self.iter() {
            out.insert_delta(k.clone(), w.saturating_neg());
        }
        out
    }

    /// Abelian group subtraction: `self - rhs`
    pub fn sub(&self, rhs: &Self) -> Self {
        let mut out = self.clone();
        for (k, w) in rhs.iter() {
            out.insert_delta(k.clone(), w.saturating_neg());
        }
        out
    }

    /// Linear operator `filter`: satisfies `L(a + b) = L(a) + L(b)`
    pub fn filter<P>(&self, mut pred: P) -> Self
    where
        P: FnMut(&T) -> bool,
    {
        let mut out = Self::empty();
        for (k, w) in self.iter() {
            if pred(k) {
                out.insert_delta(k.clone(), w);
            }
        }
        out
    }

    /// Linear operator `map`: satisfies `L(a + b) = L(a) + L(b)`
    pub fn map<U, F>(&self, mut f: F) -> DbspZSet<U>
    where
        U: Ord,
        F: FnMut(&T) -> U,
    {
        let mut out = DbspZSet::empty();
        for (k, w) in self.iter() {
            out.insert_delta(f(k), w);
        }
        out
    }

    /// Linear operator `flat_map`
    pub fn flat_map<U, I, F>(&self, mut f: F) -> DbspZSet<U>
    where
        U: Ord,
        I: IntoIterator<Item = U>,
        F: FnMut(&T) -> I,
    {
        let mut out = DbspZSet::empty();
        for (k, w) in self.iter() {
            for mapped in f(k) {
                out.insert_delta(mapped, w);
            }
        }
        out
    }

    /// Full distinct (normalizes positive weights to 1 and non-positive weights to 0).
    pub fn distinct(&self) -> Self {
        let mut out = Self::empty();
        for (k, w) in self.iter() {
            if w > 0 {
                out.insert_delta(k.clone(), 1);
            }
        }
        out
    }

    /// DBSP incremental distinct operator `Δ(distinct)`:
    /// Iterates only over keys in `delta` in O(|Δ| log |S|), 100% equivalent to full recomputation.
    pub fn distinct_delta(prev_integrated: &Self, delta: &Self) -> Self {
        let mut out = Self::empty();
        for (k, dw) in delta.iter() {
            let prev_w = prev_integrated.weight(k);
            let next_w = prev_w.saturating_add(dw);
            let prev_present = i64::from(prev_w > 0);
            let next_present = i64::from(next_w > 0);
            let diff = next_present - prev_present;
            if diff != 0 {
                out.insert_delta(k.clone(), diff);
            }
        }
        out
    }

    /// Full equi-join `self ⋈ rhs` (bilinear operator multiplying weights).
    pub fn join<U, K, O, FK1, FK2, FM>(
        &self,
        rhs: &DbspZSet<U>,
        mut key_l: FK1,
        mut key_r: FK2,
        mut merge: FM,
    ) -> DbspZSet<O>
    where
        U: Ord + Clone,
        K: Ord,
        O: Ord,
        FK1: FnMut(&T) -> K,
        FK2: FnMut(&U) -> K,
        FM: FnMut(&T, &U) -> O,
    {
        let mut rhs_index: BTreeMap<K, Vec<(&U, i64)>> = BTreeMap::new();
        for (r, wr) in rhs.iter() {
            rhs_index.entry(key_r(r)).or_default().push((r, wr));
        }

        let mut out = DbspZSet::empty();
        for (l, wl) in self.iter() {
            let kl = key_l(l);
            if let Some(matches) = rhs_index.get(&kl) {
                for &(r, wr) in matches {
                    out.insert_delta(merge(l, r), wl.saturating_mul(wr));
                }
            }
        }
        out
    }

    /// DBSP bilinear incremental join:
    /// `Δ(A ⋈ B) = (ΔA ⋈ B_prev) + (A_prev ⋈ ΔB) + (ΔA ⋈ ΔB)`
    pub fn join_delta<U, K, O, FK1, FK2, FM>(
        prev_l: &Self,
        delta_l: &Self,
        prev_r: &DbspZSet<U>,
        delta_r: &DbspZSet<U>,
        mut key_l: FK1,
        mut key_r: FK2,
        mut merge: FM,
    ) -> DbspZSet<O>
    where
        U: Ord + Clone,
        K: Ord,
        O: Ord + Clone,
        FK1: FnMut(&T) -> K,
        FK2: FnMut(&U) -> K,
        FM: FnMut(&T, &U) -> O,
    {
        let p1 = delta_l.join(prev_r, &mut key_l, &mut key_r, &mut merge);
        let p2 = prev_l.join(delta_r, &mut key_l, &mut key_r, &mut merge);
        let p3 = delta_l.join(delta_r, &mut key_l, &mut key_r, &mut merge);
        p1.add(&p2).add(&p3)
    }
}

/// DBSP integrator `∫`: accumulates Z-Set deltas into the current materialized state.
#[derive(Debug, Clone)]
pub struct DbspIntegrator<T: Ord + Clone> {
    state: DbspZSet<T>,
}

impl<T: Ord + Clone> Default for DbspIntegrator<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Ord + Clone> DbspIntegrator<T> {
    pub fn new() -> Self {
        Self {
            state: DbspZSet::empty(),
        }
    }

    pub fn step(&mut self, delta: &DbspZSet<T>) -> &DbspZSet<T> {
        for (k, w) in delta.iter() {
            self.state.insert_delta(k.clone(), w);
        }
        &self.state
    }

    pub fn current(&self) -> &DbspZSet<T> {
        &self.state
    }
}

/// DBSP differentiator `Δ`: outputs the difference `S_t - S_{t-1}` from the previous state.
#[derive(Debug, Clone)]
pub struct DbspDifferentiator<T: Ord + Clone> {
    prev: DbspZSet<T>,
}

impl<T: Ord + Clone> Default for DbspDifferentiator<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Ord + Clone> DbspDifferentiator<T> {
    pub fn new() -> Self {
        Self {
            prev: DbspZSet::empty(),
        }
    }

    pub fn step(&mut self, current: &DbspZSet<T>) -> DbspZSet<T> {
        let delta = current.sub(&self.prev);
        self.prev = current.clone();
        delta
    }
}

/// Framework-agnostic minimal client UI differential patch operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiPatchOp<V> {
    Upsert(V),
    Remove(V),
}

/// Deterministic differential patch batch emitted by Pass-5 causal UI projection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiPatchBatch<V> {
    pub epoch: CausalEpoch,
    pub deduplicated_tx: bool,
    pub ops: Vec<UiPatchOp<V>>,
}

/// Pass-5 causal UI incremental projection engine:
/// Consumes source-table delta `DbspZSet<Row>`, runs `filter -> map -> distinct_delta -> ∫`,
/// and emits a deterministic `UiPatchBatch<View>`.
pub struct Pass5CausalUiEngine<Row, View, Pred, Proj>
where
    Row: Ord + Clone,
    View: Ord + Clone,
    Pred: Fn(&Row) -> bool,
    Proj: Fn(&Row) -> View,
{
    expected_schema_fp: u64,
    last_clock: u64,
    seen_txs: BTreeSet<u64>,
    projected_multiset: DbspIntegrator<View>,
    distinct_view: DbspIntegrator<View>,
    predicate: Pred,
    projector: Proj,
    _marker: core::marker::PhantomData<Row>,
}

impl<Row, View, Pred, Proj> Pass5CausalUiEngine<Row, View, Pred, Proj>
where
    Row: Ord + Clone,
    View: Ord + Clone,
    Pred: Fn(&Row) -> bool,
    Proj: Fn(&Row) -> View,
{
    pub fn new(expected_schema_fp: u64, predicate: Pred, projector: Proj) -> Self {
        Self {
            expected_schema_fp,
            last_clock: 0,
            seen_txs: BTreeSet::new(),
            projected_multiset: DbspIntegrator::new(),
            distinct_view: DbspIntegrator::new(),
            predicate,
            projector,
            _marker: core::marker::PhantomData,
        }
    }

    /// Applies a source-table delta batch with causal epoch and returns a strictly minimal UI patch.
    pub fn apply_delta(
        &mut self,
        epoch: CausalEpoch,
        row_delta: &DbspZSet<Row>,
    ) -> Result<UiPatchBatch<View>, CausalUiError> {
        if epoch.schema_fp != self.expected_schema_fp {
            return Err(CausalUiError::SchemaDrift {
                expected: self.expected_schema_fp,
                actual: epoch.schema_fp,
            });
        }
        // Idempotent deduplication: duplicate causal_tx_id returns an empty patch immediately
        if self.seen_txs.contains(&epoch.causal_tx_id) {
            return Ok(UiPatchBatch {
                epoch,
                deduplicated_tx: true,
                ops: Vec::new(),
            });
        }
        if epoch.logical_clock < self.last_clock {
            return Err(CausalUiError::OutOfOrder {
                last_clock: self.last_clock,
                received_clock: epoch.logical_clock,
            });
        }

        // Step 1: Linear filter + linear projection (processes Δ only in O(|Δ|))
        let filtered = row_delta.filter(|r| (self.predicate)(r));
        let view_multiset_delta = filtered.map(|r| (self.projector)(r));

        // Step 2: Incremental distinct Δ(distinct)
        let distinct_patch =
            DbspZSet::distinct_delta(self.projected_multiset.current(), &view_multiset_delta);

        // Step 3: Advance internal integrator state and causal watermark
        self.projected_multiset.step(&view_multiset_delta);
        self.distinct_view.step(&distinct_patch);
        self.last_clock = epoch.logical_clock;
        self.seen_txs.insert(epoch.causal_tx_id);

        // Step 4: Convert ±1 Z-Set deltas into framework-agnostic UiPatchOp entries
        let mut ops = Vec::with_capacity(distinct_patch.len());
        for (view_item, w) in distinct_patch.iter() {
            if w > 0 {
                ops.push(UiPatchOp::Upsert(view_item.clone()));
            } else if w < 0 {
                ops.push(UiPatchOp::Remove(view_item.clone()));
            }
        }

        Ok(UiPatchBatch {
            epoch,
            deduplicated_tx: false,
            ops,
        })
    }

    pub fn materialized_view(&self) -> &DbspZSet<View> {
        self.distinct_view.current()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zset_abelian_group_and_linearity_laws() {
        let a = DbspZSet::from_pairs([("x", 2), ("y", -1)]);
        let b = DbspZSet::from_pairs([("y", 1), ("z", 3)]);

        // Zero-weight pruning and additive inverse law
        let sum = a.add(&b);
        assert_eq!(sum.weight(&"y"), 0);
        assert_eq!(sum.len(), 2);
        assert!(sum.add(&sum.negate()).is_empty());

        // Linear operator homomorphism: L(a + b) == L(a) + L(b)
        let lhs = a.add(&b).map(|s| s.len());
        let rhs = a.map(|s| s.len()).add(&b.map(|s| s.len()));
        assert_eq!(lhs, rhs);
    }

    #[test]
    fn integrator_and_differentiator_are_inverses() {
        let mut diff = DbspDifferentiator::new();
        let mut integ = DbspIntegrator::new();

        let s1 = DbspZSet::from_pairs([(1, 1), (2, 2)]);
        let s2 = DbspZSet::from_pairs([(2, 1), (3, 1)]);
        let s3 = DbspZSet::from_pairs([(3, 4)]);

        for s in [&s1, &s2, &s3] {
            let d = diff.step(s);
            assert_eq!(integ.step(&d), s);
        }
    }

    #[test]
    fn distinct_delta_matches_full_recomputation() {
        let mut integ_raw = DbspIntegrator::new();
        let mut integ_distinct = DbspIntegrator::new();

        let deltas = [
            DbspZSet::from_pairs([("a", 1), ("b", 2)]),
            DbspZSet::from_pairs([("b", -1), ("c", 1)]),
            DbspZSet::from_pairs([("b", -1), ("a", 3)]),
            DbspZSet::from_pairs([("a", -4)]),
        ];

        for d in &deltas {
            let dd = DbspZSet::distinct_delta(integ_raw.current(), d);
            let full_raw = integ_raw.step(d);
            let inc_distinct = integ_distinct.step(&dd);
            assert_eq!(inc_distinct, &full_raw.distinct());
            assert!(inc_distinct.is_positive_set());
        }
    }

    #[test]
    fn join_delta_matches_full_join() {
        let a0 = DbspZSet::from_pairs([((1u64, "alice"), 1), ((2u64, "bob"), 1)]);
        let b0 = DbspZSet::from_pairs([((1u64, 100i64), 1)]);

        let da = DbspZSet::from_pairs([((2u64, "bob"), -1), ((3u64, "carol"), 1)]);
        let db = DbspZSet::from_pairs([((1u64, 200i64), 1), ((3u64, 300i64), 1)]);

        let a1 = a0.add(&da);
        let b1 = b0.add(&db);

        let full0 = a0.join(&b0, |l| l.0, |r| r.0, |l, r| (l.0, l.1, r.1));
        let full1 = a1.join(&b1, |l| l.0, |r| r.0, |l, r| (l.0, l.1, r.1));
        let inc =
            DbspZSet::join_delta(&a0, &da, &b0, &db, |l| l.0, |r| r.0, |l, r| (l.0, l.1, r.1));

        assert_eq!(full0.add(&inc), full1);
    }

    #[test]
    fn pass5_causal_ui_enforces_order_dedup_and_emits_minimal_patches() {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
        struct OrderRow {
            id: u64,
            active: bool,
            customer: &'static str,
        }

        let fp = 0x1234_5678_9abc_def0;
        let mut engine = Pass5CausalUiEngine::new(
            fp,
            |r: &OrderRow| r.active,
            |r: &OrderRow| (r.id, r.customer),
        );

        // 1. Normal delta insert: 1 active row, 1 inactive row (filtered out)
        let d1 = DbspZSet::from_pairs([
            (
                OrderRow {
                    id: 1,
                    active: true,
                    customer: "Ada",
                },
                1,
            ),
            (
                OrderRow {
                    id: 2,
                    active: false,
                    customer: "Bob",
                },
                1,
            ),
        ]);
        let p1 = engine
            .apply_delta(
                CausalEpoch {
                    logical_clock: 10,
                    causal_tx_id: 1,
                    schema_fp: fp,
                },
                &d1,
            )
            .unwrap();
        assert_eq!(p1.ops, vec![UiPatchOp::Upsert((1, "Ada"))]);

        // 2. Duplicate transaction idempotent deduplication
        let p_dup = engine
            .apply_delta(
                CausalEpoch {
                    logical_clock: 10,
                    causal_tx_id: 1,
                    schema_fp: fp,
                },
                &d1,
            )
            .unwrap();
        assert!(p_dup.deduplicated_tx);
        assert!(p_dup.ops.is_empty());

        // 3. Reject regressed causal clock
        assert_eq!(
            engine.apply_delta(
                CausalEpoch {
                    logical_clock: 9,
                    causal_tx_id: 2,
                    schema_fp: fp
                },
                &d1
            ),
            Err(CausalUiError::OutOfOrder {
                last_clock: 10,
                received_clock: 9
            })
        );

        // 4. Reject schema fingerprint drift
        assert_eq!(
            engine.apply_delta(
                CausalEpoch {
                    logical_clock: 11,
                    causal_tx_id: 3,
                    schema_fp: 0x999
                },
                &d1
            ),
            Err(CausalUiError::SchemaDrift {
                expected: fp,
                actual: 0x999
            })
        );

        // 5. Deleting an active order emits a Remove patch
        let d2 = DbspZSet::from_pairs([(
            OrderRow {
                id: 1,
                active: true,
                customer: "Ada",
            },
            -1,
        )]);
        let p2 = engine
            .apply_delta(
                CausalEpoch {
                    logical_clock: 12,
                    causal_tx_id: 4,
                    schema_fp: fp,
                },
                &d2,
            )
            .unwrap();
        assert_eq!(p2.ops, vec![UiPatchOp::Remove((1, "Ada"))]);
        assert!(engine.materialized_view().is_empty());
    }
}
