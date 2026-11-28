-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Standalone algebraic rewrite and bounded-state soundness lemmas over pure Nat/List models; Rust bounded-integer overflow parity is verified separately.
-- @spec(SPEC-M4)
-- @spec(SPEC-M5)
-- @spec(SPEC-M7)
-- @discipline(DataAndTooling)
-- @axis(GrammarAndTooling)

/-!
# Gift66: Optimizer, Linear DMA, Bounded LSP LRU, and Monotonic ABI Soundness

Closes the top 5 formalization blind spots across the Gift optimizer, linear DMA
runtime, bounded LSP cache, and additive ABI evolution:

1. **Loop Bounds-Hoist Safety** (`bounds_hoist_in_range`):
   Hoisting `limit + offset ≤ sliceLen` out of an inner loop over `start ≤ i < limit`
   guarantees `i + offset < sliceLen` on every iteration, eliminating inner-loop
   bounds panic checks soundly.
2. **E-Graph Algebraic & Power-of-2 Rewrite Soundness**
   (`egraph_mul_pow2_sound`, `egraph_add_sub_cancel`, `egraph_mul_dist_add`):
   Core strength-reduction and algebraic rewrites over `Nat` are semantics-preserving.
3. **Linear DMA `OwnedBuf` Zero-UAF Cancel Invariant**
   (`dma_cancel_preserves_inflight_no_user_access`, `dma_no_user_access_until_complete`):
   Canceling an `inFlight` DMA buffer transitions to `cancelPending` and never grants
   `UserReadable` or `UserWritable` (nor allows freeing) until hardware `complete` arrives.
4. **Bounded LSP LRU Cache Invariant**
   (`lsp_lru_evict_preserves_cap`, `lsp_lru_list_insert_preserves_cap`):
   Inserting into a cache of size `n ≤ cap` with eviction when `n = cap` preserves
   `newLen ≤ cap` for every positive capacity `cap > 0`.
5. **Monotonic Additive ABI Evolution Preservation**
   (`monotonic_abi_preserves_prefix`, `monotonic_abi_preserves_prefix_chained`):
   Appending fields `v1 ++ extra` preserves every existing index `i < v1.length`.
-/

namespace Gift.OptimizerAndLspSoundness

/-! ## 1. Loop Bounds-Hoist Safety -/

/-- Hoisting `limit + offset ≤ sliceLen` guarantees every iteration `start ≤ i < limit`
    accesses `i + offset` strictly within `sliceLen`. -/
theorem bounds_hoist_in_range
    (start i limit offset sliceLen : Nat)
    (_h_lo : start ≤ i)
    (h_hi : i < limit)
    (h_hoist : limit + offset ≤ sliceLen) :
    i + offset < sliceLen := by
  omega

/-- Zero-offset special case of hoisted loop bounds safety. -/
theorem bounds_hoist_base_in_range
    (start i limit sliceLen : Nat)
    (_h_lo : start ≤ i)
    (h_hi : i < limit)
    (h_hoist : limit ≤ sliceLen) :
    i < sliceLen := by
  omega

/-- Windowed / SIMD-chunked loop bounds-hoist safety: every chunk `[i + offset, i + offset + windowLen)`
    fits within `sliceLen`. -/
theorem bounds_hoist_window_in_range
    (start i limit offset windowLen sliceLen : Nat)
    (_h_lo : start ≤ i)
    (h_hi : i + windowLen ≤ limit)
    (h_hoist : limit + offset ≤ sliceLen) :
    i + offset + windowLen ≤ sliceLen := by
  omega

/-- Universal quantifier form over all loop iterations `i ∈ [start, limit)`. -/
theorem bounds_hoist_forall_iter
    (start limit offset sliceLen : Nat)
    (h_hoist : limit + offset ≤ sliceLen) :
    ∀ i : Nat, start ≤ i → i < limit → i + offset < sliceLen := by
  intro i h_lo h_hi
  exact bounds_hoist_in_range start i limit offset sliceLen h_lo h_hi h_hoist

/-! ## 2. E-Graph Algebraic & Power-of-2 Rewrite Soundness -/

/-- Strength reduction of multiplication by `2 ^ k` to left shift `<<< k` over `Nat`. -/
theorem egraph_mul_pow2_sound (x k : Nat) : x * 2 ^ k = x <<< k :=
  (Nat.shiftLeft_eq x k).symm

/-- Additive-subtractive cancellation `(a + b) - b = a` over `Nat`. -/
theorem egraph_add_sub_cancel (a b : Nat) : (a + b) - b = a := by
  omega

/-- Left distributivity factoring `x * a + x * b = x * (a + b)` over `Nat`. -/
theorem egraph_mul_dist_add (x a b : Nat) : x * a + x * b = x * (a + b) :=
  (Nat.mul_add x a b).symm

/-- Right distributivity factoring `a * x + b * x = (a + b) * x` over `Nat`. -/
theorem egraph_right_dist_add (a b x : Nat) : a * x + b * x = (a + b) * x :=
  (Nat.add_mul a b x).symm

/-- Multiplicative identity rewrite `x * 1 = x`. -/
theorem egraph_mul_one_right (x : Nat) : x * 1 = x :=
  Nat.mul_one x

/-- Additive identity rewrite `x + 0 = x`. -/
theorem egraph_add_zero_right (x : Nat) : x + 0 = x :=
  Nat.add_zero x

/-- Multiplicative annihilator rewrite `x * 0 = 0`. -/
theorem egraph_mul_zero_right (x : Nat) : x * 0 = 0 :=
  Nat.mul_zero x

/-! ## 3. Linear DMA `OwnedBuf` Zero-UAF Cancel Invariant -/

/-- Lifecycle states of a linearly owned DMA buffer (`OwnedBuf`). -/
inductive DmaBufState where
  | idle
  | inFlight
  | cancelPending
  | released
  deriving DecidableEq, Repr

/-- Events driving the linear DMA buffer state machine. -/
inductive DmaEvent where
  | submit
  | cancel
  | complete
  | dropBuf
  deriving DecidableEq, Repr

/-- Deterministic state transition function for `OwnedBuf`.
    Note that `cancel` on `inFlight` transitions to `cancelPending` (never `idle`),
    and `dropBuf` is rejected while DMA owns the buffer. -/
def dmaStep (s : DmaBufState) (e : DmaEvent) : DmaBufState :=
  match s, e with
  | .idle,          .submit   => .inFlight
  | .inFlight,      .cancel   => .cancelPending
  | .cancelPending, .cancel   => .cancelPending
  | .inFlight,      .complete => .idle
  | .cancelPending, .complete => .idle
  | .idle,          .dropBuf  => .released
  | st,             _         => st

/-- Multi-step execution of a sequence of DMA events. -/
def dmaRun : DmaBufState → List DmaEvent → DmaBufState
  | s, [] => s
  | s, e :: es => dmaRun (dmaStep s e) es

/-- User may read the buffer only when it is `idle` (owned by user, not DMA). -/
abbrev UserReadable (s : DmaBufState) : Prop := s = .idle

/-- User may write the buffer only when it is `idle` (owned by user, not DMA). -/
abbrev UserWritable (s : DmaBufState) : Prop := s = .idle

/-- Buffer is actively owned by the DMA engine (`inFlight` or `cancelPending`). -/
abbrev DmaActive (s : DmaBufState) : Prop := s = .inFlight ∨ s = .cancelPending

/-- Issuing `cancel` on an `inFlight` buffer keeps it DMA-active (`cancelPending`)
    and grants neither `UserReadable` nor `UserWritable`. -/
theorem dma_cancel_preserves_inflight_no_user_access :
    DmaActive (dmaStep .inFlight .cancel) ∧
    ¬ UserReadable (dmaStep .inFlight .cancel) ∧
    ¬ UserWritable (dmaStep .inFlight .cancel) := by
  refine ⟨Or.inr rfl, ?_, ?_⟩ <;> intro h <;> cases h

/-- Any single non-`complete` event preserves `DmaActive`. -/
theorem dma_active_step_no_complete
    (s : DmaBufState) (e : DmaEvent)
    (h_act : DmaActive s) (h_nc : e ≠ .complete) :
    DmaActive (dmaStep s e) := by
  rcases h_act with rfl | rfl <;> cases e <;> simp [dmaStep, DmaActive] at *
  all_goals exact absurd rfl h_nc

/-- Any trace of events without `complete` starting from a DMA-active state
    never grants `UserReadable` or `UserWritable`. -/
theorem dma_no_user_access_until_complete
    (s : DmaBufState) (es : List DmaEvent)
    (h_act : DmaActive s)
    (h_nc : ∀ e ∈ es, e ≠ .complete) :
    DmaActive (dmaRun s es) ∧
    ¬ UserReadable (dmaRun s es) ∧
    ¬ UserWritable (dmaRun s es) := by
  induction es generalizing s with
  | nil =>
    rcases h_act with rfl | rfl
    · exact ⟨Or.inl rfl, by decide, by decide⟩
    · exact ⟨Or.inr rfl, by decide, by decide⟩
  | cons e rest ih =>
    have he : e ≠ .complete := h_nc e (List.Mem.head rest)
    have hrest : ∀ x ∈ rest, x ≠ .complete := fun x hx => h_nc x (List.Mem.tail e hx)
    exact ih (dmaStep s e) (dma_active_step_no_complete s e h_act he) hrest

/-- Hardware `complete` from any DMA-active state (`inFlight` or `cancelPending`)
    restores both `UserReadable` and `UserWritable`. -/
theorem dma_complete_restores_user_access
    (s : DmaBufState) (h_act : DmaActive s) :
    UserReadable (dmaStep s .complete) ∧ UserWritable (dmaStep s .complete) := by
  rcases h_act with rfl | rfl <;> exact ⟨rfl, rfl⟩

/-- Attempting to drop/free a buffer while DMA is active cannot reach `released` (Zero-UAF). -/
theorem dma_drop_while_active_prevented
    (s : DmaBufState) (h_act : DmaActive s) :
    dmaStep s .dropBuf ≠ .released := by
  rcases h_act with rfl | rfl <;> intro h <;> cases h

/-! ## 4. Bounded LSP LRU Cache Invariant -/

/-- Size transition of a bounded LRU cache on lookup/insert:
    a cache hit promotes without changing length; a miss at capacity evicts one
    entry before inserting; a miss below capacity increments length by 1. -/
def lruInsertLen (n cap : Nat) (hit : Bool) : Nat :=
  if hit then
    n
  else if n = cap then
    (n - 1) + 1
  else
    n + 1

/-- Inserting into an LSP LRU cache of size `n ≤ cap` with eviction when `n = cap`
    preserves `newLen ≤ cap` for any positive capacity `cap > 0`. -/
theorem lsp_lru_evict_preserves_cap
    (n cap : Nat) (hit : Bool)
    (h_cap : cap > 0)
    (h_bound : n ≤ cap) :
    lruInsertLen n cap hit ≤ cap := by
  unfold lruInsertLen
  split
  · exact h_bound
  · split <;> omega

/-- Concrete list-backed LRU miss insertion: evicts the oldest entry when at capacity
    and pushes the new entry. -/
def lruInsertList {α : Type} (entries : List α) (cap : Nat) (x : α) : List α :=
  if entries.length = cap then
    match entries with
    | [] => [x]
    | _ :: rest => x :: rest
  else
    x :: entries

/-- List-backed LRU insertion preserves `entries.length ≤ cap` for `cap > 0`. -/
theorem lsp_lru_list_insert_preserves_cap
    {α : Type} (entries : List α) (cap : Nat) (x : α)
    (h_cap : cap > 0)
    (h_bound : entries.length ≤ cap) :
    (lruInsertList entries cap x).length ≤ cap := by
  unfold lruInsertList
  split
  · rename_i h_eq
    cases entries with
    | nil =>
      simp only [List.length_nil] at h_eq
      omega
    | cons _ rest =>
      simp only [List.length_cons] at h_eq
      simp only [List.length_cons]
      omega
  · rename_i h_ne
    simp only [List.length_cons]
    omega

/-! ## 5. Monotonic Additive ABI Evolution Preservation -/

/-- Appending fields `v1 ++ extra` never shrinks the ABI field table length. -/
theorem monotonic_abi_length_ge {α : Type} (v1 extra : List α) :
    v1.length ≤ (v1 ++ extra).length := by
  rw [List.length_append]
  omega

/-- Appending additive fields `v1 ++ extra` preserves every existing field at
    index `i < v1.length`. -/
theorem monotonic_abi_preserves_prefix
    {α : Type} (v1 extra : List α) (i : Nat) (h : i < v1.length) :
    (v1 ++ extra)[i]'(by rw [List.length_append]; omega) = v1[i] := by
  induction v1 generalizing i with
  | nil =>
    simp only [List.length_nil] at h
    omega
  | cons hd tl ih =>
    cases i with
    | zero =>
      rfl
    | succ j =>
      simp only [List.length_cons] at h
      exact ih j (by omega)

/-- Chained monotonic additive ABI upgrades (`(v1 ++ extra1) ++ extra2`) preserve
    every original v1 field index. -/
theorem monotonic_abi_preserves_prefix_chained
    {α : Type} (v1 extra1 extra2 : List α) (i : Nat) (h : i < v1.length) :
    ((v1 ++ extra1) ++ extra2)[i]'(by rw [List.length_append, List.length_append]; omega) = v1[i] := by
  have h1 : i < (v1 ++ extra1).length := by rw [List.length_append]; omega
  calc
    ((v1 ++ extra1) ++ extra2)[i]'(by rw [List.length_append, List.length_append]; omega)
        = (v1 ++ extra1)[i]'h1 :=
          monotonic_abi_preserves_prefix (v1 ++ extra1) extra2 i h1
    _ = v1[i] :=
          monotonic_abi_preserves_prefix v1 extra1 i h

/-! ## 6. Master Conjunction Theorem -/

/-- Master conjunction closing all 5 formalization blind spots:
    1. Loop bounds-hoist safety,
    2. E-Graph power-of-2 & algebraic rewrite soundness,
    3. Linear DMA `OwnedBuf` zero-UAF cancel invariant (single-step & arbitrary traces),
    4. Bounded LSP LRU cache capacity invariant,
    5. Monotonic additive ABI evolution prefix preservation. -/
theorem optimizer_and_lsp_master :
    (∀ start i limit offset sliceLen : Nat,
      start ≤ i → i < limit → limit + offset ≤ sliceLen → i + offset < sliceLen) ∧
    (∀ x k : Nat, x * 2 ^ k = x <<< k) ∧
    (∀ a b : Nat, (a + b) - b = a) ∧
    (∀ x a b : Nat, x * a + x * b = x * (a + b)) ∧
    (DmaActive (dmaStep .inFlight .cancel) ∧
      ¬ UserReadable (dmaStep .inFlight .cancel) ∧
      ¬ UserWritable (dmaStep .inFlight .cancel)) ∧
    (∀ (s : DmaBufState) (es : List DmaEvent),
      DmaActive s → (∀ e ∈ es, e ≠ .complete) →
      DmaActive (dmaRun s es) ∧
      ¬ UserReadable (dmaRun s es) ∧
      ¬ UserWritable (dmaRun s es)) ∧
    (∀ (n cap : Nat) (hit : Bool),
      cap > 0 → n ≤ cap → lruInsertLen n cap hit ≤ cap) ∧
    (∀ {α : Type} (v1 extra : List α) (i : Nat) (h : i < v1.length),
      (v1 ++ extra)[i]'(by rw [List.length_append]; omega) = v1[i]) :=
  ⟨bounds_hoist_in_range,
   egraph_mul_pow2_sound,
   egraph_add_sub_cancel,
   egraph_mul_dist_add,
   dma_cancel_preserves_inflight_no_user_access,
   dma_no_user_access_until_complete,
   lsp_lru_evict_preserves_cap,
   monotonic_abi_preserves_prefix⟩

end Gift.OptimizerAndLspSoundness
