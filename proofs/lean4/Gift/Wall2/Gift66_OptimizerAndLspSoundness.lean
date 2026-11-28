-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Standalone algebraic rewrite and bounded-state soundness lemmas over pure Nat/List models; Rust bounded-integer overflow parity is verified separately.
-- @spec(SPEC-M4)
-- @spec(SPEC-M5)
-- @spec(SPEC-M7)
-- @discipline(DataAndTooling)
-- @axis(GrammarAndTooling)

namespace Gift.OptimizerAndLspSoundness

/-! ## 1. Loop Bounds-Hoist Safety -/

theorem bounds_hoist_in_range (start i limit offset sliceLen : Nat)
    (_h_lo : start ≤ i) (h_hi : i < limit) (h_hoist : limit + offset ≤ sliceLen) :
    i + offset < sliceLen := by
  omega

/-! ## 2. E-Graph Algebraic & Power-of-2 Rewrite Soundness -/

theorem egraph_mul_pow2_sound (x k : Nat) : x * 2 ^ k = x <<< k :=
  (Nat.shiftLeft_eq x k).symm

theorem egraph_add_sub_cancel (a b : Nat) : (a + b) - b = a := by omega

theorem egraph_mul_dist_add (x a b : Nat) : x * a + x * b = x * (a + b) :=
  (Nat.mul_add x a b).symm

/-! ## 3. Linear DMA `OwnedBuf` Zero-UAF Cancel Invariant -/

inductive DmaBufState where
  | idle | inFlight | cancelPending | released
  deriving DecidableEq, Repr

inductive DmaEvent where
  | submit | cancel | complete | dropBuf
  deriving DecidableEq, Repr

def dmaStep (s : DmaBufState) (e : DmaEvent) : DmaBufState :=
  match s, e with
  | .idle,          .submit   => .inFlight
  | .inFlight,      .cancel   => .cancelPending
  | .cancelPending, .cancel   => .cancelPending
  | .inFlight,      .complete => .idle
  | .cancelPending, .complete => .idle
  | .idle,          .dropBuf  => .released
  | st,             _         => st

def dmaRun : DmaBufState → List DmaEvent → DmaBufState
  | s, [] => s
  | s, e :: es => dmaRun (dmaStep s e) es

abbrev UserReadable (s : DmaBufState) : Prop := s = .idle
abbrev UserWritable (s : DmaBufState) : Prop := s = .idle
abbrev DmaActive (s : DmaBufState) : Prop := s = .inFlight ∨ s = .cancelPending

theorem dma_cancel_preserves_inflight_no_user_access :
    DmaActive (dmaStep .inFlight .cancel) ∧
    ¬ UserReadable (dmaStep .inFlight .cancel) ∧
    ¬ UserWritable (dmaStep .inFlight .cancel) := by
  refine ⟨Or.inr rfl, ?_, ?_⟩ <;> intro h <;> cases h

theorem dma_active_step_no_complete (s : DmaBufState) (e : DmaEvent)
    (h_act : DmaActive s) (h_nc : e ≠ .complete) : DmaActive (dmaStep s e) := by
  rcases h_act with rfl | rfl <;> cases e <;> simp [dmaStep, DmaActive] at *
  all_goals exact absurd rfl h_nc

theorem dma_no_user_access_until_complete (s : DmaBufState) (es : List DmaEvent)
    (h_act : DmaActive s) (h_nc : ∀ e ∈ es, e ≠ .complete) :
    DmaActive (dmaRun s es) ∧ ¬ UserReadable (dmaRun s es) ∧ ¬ UserWritable (dmaRun s es) := by
  induction es generalizing s with
  | nil =>
    rcases h_act with rfl | rfl
    · exact ⟨Or.inl rfl, by decide, by decide⟩
    · exact ⟨Or.inr rfl, by decide, by decide⟩
  | cons e rest ih =>
    have he : e ≠ .complete := h_nc e (List.Mem.head rest)
    have hrest : ∀ x ∈ rest, x ≠ .complete := fun x hx => h_nc x (List.Mem.tail e hx)
    exact ih (dmaStep s e) (dma_active_step_no_complete s e h_act he) hrest

theorem dma_complete_restores_user_access (s : DmaBufState) (h_act : DmaActive s) :
    UserReadable (dmaStep s .complete) ∧ UserWritable (dmaStep s .complete) := by
  rcases h_act with rfl | rfl <;> exact ⟨rfl, rfl⟩

theorem dma_drop_while_active_prevented (s : DmaBufState) (h_act : DmaActive s) :
    dmaStep s .dropBuf ≠ .released := by
  rcases h_act with rfl | rfl <;> intro h <;> cases h

/-! ## 4. Bounded LSP LRU Cache Invariant -/

def lruInsertLen (n cap : Nat) (hit : Bool) : Nat :=
  if hit then n else if n = cap then (n - 1) + 1 else n + 1

theorem lsp_lru_evict_preserves_cap (n cap : Nat) (hit : Bool)
    (h_cap : cap > 0) (h_bound : n ≤ cap) : lruInsertLen n cap hit ≤ cap := by
  unfold lruInsertLen; split
  · exact h_bound
  · split <;> omega

def lruInsertList {α : Type} (entries : List α) (cap : Nat) (x : α) : List α :=
  if entries.length = cap then
    match entries with | [] => [x] | _ :: rest => x :: rest
  else x :: entries

theorem lsp_lru_list_insert_preserves_cap {α : Type} (entries : List α) (cap : Nat) (x : α)
    (h_cap : cap > 0) (h_bound : entries.length ≤ cap) :
    (lruInsertList entries cap x).length ≤ cap := by
  unfold lruInsertList; split
  · rename_i h_eq
    cases entries with
    | nil => simp only [List.length_nil] at h_eq; omega
    | cons _ rest => simp only [List.length_cons] at h_eq ⊢; omega
  · rename_i h_ne; simp only [List.length_cons]; omega

/-! ## 5. Monotonic Additive ABI Evolution Preservation -/

theorem monotonic_abi_preserves_prefix {α : Type} (v1 extra : List α) (i : Nat) (h : i < v1.length) :
    (v1 ++ extra)[i]'(by rw [List.length_append]; omega) = v1[i] := by
  induction v1 generalizing i with
  | nil => simp only [List.length_nil] at h; omega
  | cons hd tl ih =>
    cases i with
    | zero => rfl
    | succ j => simp only [List.length_cons] at h; exact ih j (by omega)

theorem monotonic_abi_preserves_prefix_chained {α : Type} (v1 extra1 extra2 : List α) (i : Nat)
    (h : i < v1.length) :
    ((v1 ++ extra1) ++ extra2)[i]'(by rw [List.length_append, List.length_append]; omega) = v1[i] := by
  have h1 : i < (v1 ++ extra1).length := by rw [List.length_append]; omega
  calc
    ((v1 ++ extra1) ++ extra2)[i]'(by rw [List.length_append, List.length_append]; omega)
        = (v1 ++ extra1)[i]'h1 := monotonic_abi_preserves_prefix (v1 ++ extra1) extra2 i h1
    _ = v1[i] := monotonic_abi_preserves_prefix v1 extra1 i h

/-! ## 6. Master Conjunction Theorem -/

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
      DmaActive (dmaRun s es) ∧ ¬ UserReadable (dmaRun s es) ∧ ¬ UserWritable (dmaRun s es)) ∧
    (∀ (n cap : Nat) (hit : Bool), cap > 0 → n ≤ cap → lruInsertLen n cap hit ≤ cap) ∧
    (∀ {α : Type} (v1 extra : List α) (i : Nat) (h : i < v1.length),
      (v1 ++ extra)[i]'(by rw [List.length_append]; omega) = v1[i]) :=
  ⟨bounds_hoist_in_range, egraph_mul_pow2_sound, egraph_add_sub_cancel, egraph_mul_dist_add,
   dma_cancel_preserves_inflight_no_user_access, dma_no_user_access_until_complete,
   lsp_lru_evict_preserves_cap, monotonic_abi_preserves_prefix⟩

end Gift.OptimizerAndLspSoundness
