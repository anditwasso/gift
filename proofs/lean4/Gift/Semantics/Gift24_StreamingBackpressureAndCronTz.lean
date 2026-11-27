-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-
  Gift v1.0–v2.0 Formal Verification Suite — Module 24
  Bounded Streaming Backpressure (`std.stream`), Civil-Timezone Cron
  Effectively-Once Safety (`std.cron`), and Sharded Ledger Conservation
-/

namespace Gift24

/-! ### Part 1: Bounded Stream Channel Backpressure (Zero OOM) -/

structure BoundedQueue (α : Type) (cap : Nat) where
  items : List α
  bounded : items.length ≤ cap

inductive PushResult (α : Type) (cap : Nat) where
  | accepted (q : BoundedQueue α cap)
  | backpressure (q : BoundedQueue α cap)

def BoundedQueue.empty (cap : Nat) : BoundedQueue α cap :=
  { items := [], bounded := Nat.zero_le cap }

def BoundedQueue.tryPush {α : Type} {cap : Nat} (q : BoundedQueue α cap) (x : α) : PushResult α cap :=
  if h : q.items.length < cap then
    .accepted {
      items := q.items ++ [x]
      bounded := by
        rw [List.length_append, List.length_singleton]
        exact h
    }
  else
    .backpressure q

def BoundedQueue.tryPop {α : Type} {cap : Nat} (q : BoundedQueue α cap) : Option α × BoundedQueue α cap :=
  match h : q.items with
  | [] => (none, q)
  | x :: xs =>
    (some x, {
      items := xs
      bounded := by
        have hb := q.bounded
        rw [h, List.length_cons] at hb
        omega
    })

inductive QueueOp (α : Type) where
  | push (x : α)
  | pop

def applyOp {α : Type} {cap : Nat} (q : BoundedQueue α cap) : QueueOp α → BoundedQueue α cap
  | .push x =>
    match q.tryPush x with
    | .accepted q' => q'
    | .backpressure q' => q'
  | .pop => (q.tryPop).2

def applyOps {α : Type} {cap : Nat} (q : BoundedQueue α cap) (ops : List (QueueOp α)) : BoundedQueue α cap :=
  ops.foldl applyOp q

/-- Theorem 1: Bounded Memory Backpressure Invariant across arbitrary op streams. -/
theorem boundedQueue_trace_preserves_cap {α : Type} {cap : Nat}
    (q : BoundedQueue α cap) (ops : List (QueueOp α)) :
    (applyOps q ops).items.length ≤ cap :=
  (applyOps q ops).bounded

theorem boundedQueue_push_backpressure_at_cap {α : Type} {cap : Nat}
    (q : BoundedQueue α cap) (x : α) (hfull : q.items.length = cap) :
    q.tryPush x = .backpressure q := by
  unfold BoundedQueue.tryPush
  have hnot : ¬ (q.items.length < cap) := by omega
  simp [hnot]

/-! ### Part 2: Civil-Timezone Cron Effectively-Once Occurrence Safety -/

structure OccurrenceKey where
  jobId : Nat
  civilSlot : Nat
  deriving Repr, DecidableEq

abbrev FiredLog := List OccurrenceKey

/-- Atomic CAS firing check: fires iff `key` has not yet been recorded. -/
def tryFire (log : FiredLog) (key : OccurrenceKey) : Bool × FiredLog :=
  if key ∈ log then
    (false, log)
  else
    (true, key :: log)

/-- Theorem 2: Once fired, any duplicate trigger for the same civil occurrence is rejected. -/
theorem cron_effectively_once (log : FiredLog) (key : OccurrenceKey) :
    let (_, log₁) := tryFire log key
    tryFire log₁ key = (false, log₁) := by
  unfold tryFire
  by_cases h : key ∈ log
  · simp [h]
  · simp [h]

/-- Theorem 3: Firing preserves uniqueness (`Nodup`) of the fired occurrence log. -/
theorem cron_log_nodup (log : FiredLog) (key : OccurrenceKey) (hnd : log.Nodup) :
    (tryFire log key).2.Nodup := by
  unfold tryFire
  by_cases h : key ∈ log
  · simp [h, hnd]
  · simp [h, List.nodup_cons, hnd]

/-- Theorem 4: Distinct civil slots or job IDs never collide under `OccurrenceKey`. -/
theorem cron_distinct_keys_independent (log : FiredLog) (k₁ k₂ : OccurrenceKey)
    (hne : k₁ ≠ k₂) (hnot : k₂ ∉ log) :
    (tryFire (tryFire log k₁).2 k₂).1 = true := by
  unfold tryFire
  by_cases h₁ : k₁ ∈ log
  · simp [h₁, hnot]
  · have hnot2 : k₂ ∉ k₁ :: log := by
      simp [List.mem_cons]
      exact ⟨Ne.symm hne, hnot⟩
    simp [h₁, hnot2]

/-! ### Part 3: Sharded Ledger Global Conservation -/

abbrev ShardedLedger := List Int

def totalSupply : ShardedLedger → Int
  | [] => 0
  | x :: xs => x + totalSupply xs

/-- Add `delta` to shard index `idx` if in bounds. -/
def updateShard (L : ShardedLedger) (idx : Nat) (delta : Int) : ShardedLedger :=
  match L, idx with
  | [], _ => []
  | x :: xs, 0 => (x + delta) :: xs
  | x :: xs, n + 1 => x :: updateShard xs n delta

theorem updateShard_length (L : ShardedLedger) (idx : Nat) (delta : Int) :
    (updateShard L idx delta).length = L.length := by
  induction L generalizing idx with
  | nil => simp [updateShard]
  | cons x xs ih =>
    cases idx with
    | zero => simp [updateShard]
    | succ n => simp [updateShard, ih]

theorem totalSupply_updateShard (L : ShardedLedger) (idx : Nat) (delta : Int)
    (h : idx < L.length) :
    totalSupply (updateShard L idx delta) = totalSupply L + delta := by
  induction L generalizing idx with
  | nil => cases h
  | cons x xs ih =>
    cases idx with
    | zero =>
      simp only [updateShard, totalSupply]
      omega
    | succ n =>
      simp only [updateShard, totalSupply]
      have h' : n < xs.length := by simp at h; omega
      rw [ih n h']
      omega

/-- Atomic cross-shard transfer: deduct `amt` from shard `i` and credit `amt` to shard `j`. -/
def transferShard (L : ShardedLedger) (i j : Nat) (amt : Int) : ShardedLedger :=
  updateShard (updateShard L i (-amt)) j amt

/-- Theorem 5: Sharded Ledger Global Conservation (exact invariant across all shards). -/
theorem sharded_transfer_conserves_total (L : ShardedLedger) (i j : Nat) (amt : Int)
    (hi : i < L.length) (hj : j < L.length) :
    totalSupply (transferShard L i j amt) = totalSupply L := by
  unfold transferShard
  have hj' : j < (updateShard L i (-amt)).length := by
    rw [updateShard_length]
    exact hj
  rw [totalSupply_updateShard _ j amt hj']
  rw [totalSupply_updateShard L i (-amt) hi]
  omega

/-- Theorem 6: Arbitrary batch of cross-shard transfers conserves global supply. -/
def applyTransfers (L : ShardedLedger) : List (Nat × Nat × Int) → ShardedLedger
  | [] => L
  | (i, j, amt) :: rest =>
    if i < L.length ∧ j < L.length then
      applyTransfers (transferShard L i j amt) rest
    else
      applyTransfers L rest

theorem sharded_batch_conserves_total (L : ShardedLedger) (txs : List (Nat × Nat × Int)) :
    totalSupply (applyTransfers L txs) = totalSupply L := by
  induction txs generalizing L with
  | nil => rfl
  | cons tx rest ih =>
    rcases tx with ⟨i, j, amt⟩
    simp only [applyTransfers]
    split
    · next h =>
      rw [ih (transferShard L i j amt)]
      exact sharded_transfer_conserves_total L i j amt h.1 h.2
    · exact ih L

#print axioms boundedQueue_trace_preserves_cap
#print axioms boundedQueue_push_backpressure_at_cap
#print axioms cron_effectively_once
#print axioms cron_log_nodup
#print axioms cron_distinct_keys_independent
#print axioms sharded_transfer_conserves_total
#print axioms sharded_batch_conserves_total

end Gift24
