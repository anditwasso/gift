-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(MemoryAndResourceSafety)
/-
  Gift v1.0–v2.0 Formal Verification Suite — Module 47
  Linear & Affine Type System Soundness: Exact-Once Resource Consumption
  (`OneShotLease`, `SyncPinLease`, `Db.Tx` — Zero Leak, Zero Double-Use)
-/

namespace Gift47

/-- Resource identifier (linear handle such as `OneShotLease`, `Db.Tx`, or `SyncPinLease`). -/
abbrev ResId := Nat

/-- Linear resource context: a list of currently live, unconsumed linear handles (unique IDs). -/
abbrev LinCtx := List ResId

/-- Linear expression language with exact-once resource lifecycle. -/
inductive LinExpr where
  | unit
  | consume (r : ResId)
  | seq (e₁ e₂ : LinExpr)
  | branch (cond : Bool) (e₁ e₂ : LinExpr)
  deriving Repr, DecidableEq

/-- Context splitting: `Split Γ Γ₁ Γ₂` means `Γ` is partitioned disjointly into `Γ₁` and `Γ₂`
    (every resource in `Γ` goes to EITHER `Γ₁` OR `Γ₂`, never both and never dropped). -/
inductive Split : LinCtx → LinCtx → LinCtx → Prop where
  | nil : Split [] [] []
  | left (r : ResId) {Γ Γ₁ Γ₂ : LinCtx} :
      Split Γ Γ₁ Γ₂ → Split (r :: Γ) (r :: Γ₁) Γ₂
  | right (r : ResId) {Γ Γ₁ Γ₂ : LinCtx} :
      Split Γ Γ₁ Γ₂ → Split (r :: Γ) Γ₁ (r :: Γ₂)

/-- Linear typing judgment: `LinTyped Γ e` means `e` consumes EVERY resource in `Γ`
    EXACTLY ONCE along every execution branch! -/
inductive LinTyped : LinCtx → LinExpr → Prop where
  | unit : LinTyped [] .unit
  | consume (r : ResId) : LinTyped [r] (.consume r)
  | seq {Γ Γ₁ Γ₂ : LinCtx} {e₁ e₂ : LinExpr} :
      Split Γ Γ₁ Γ₂ →
      LinTyped Γ₁ e₁ →
      LinTyped Γ₂ e₂ →
      LinTyped Γ (.seq e₁ e₂)
  | branch {Γ : LinCtx} {b : Bool} {e₁ e₂ : LinExpr} :
      LinTyped Γ e₁ →
      LinTyped Γ e₂ →
      LinTyped Γ (.branch b e₁ e₂)

/-- Runtime trace of consumed resource IDs. -/
def execTrace : LinExpr → List ResId
  | .unit           => []
  | .consume r      => [r]
  | .seq e₁ e₂      => execTrace e₁ ++ execTrace e₂
  | .branch b e₁ e₂ => if b then execTrace e₁ else execTrace e₂

/-- Count occurrences of resource `r` in a list. -/
def countRes (r : ResId) : List ResId → Nat
  | []      => 0
  | x :: xs => (if x == r then 1 else 0) + countRes r xs

theorem countRes_append (r : ResId) (xs ys : List ResId) :
    countRes r (xs ++ ys) = countRes r xs + countRes r ys := by
  induction xs with
  | nil => simp [countRes]
  | cons x xs ih =>
    simp only [List.cons_append, countRes, ih]
    omega

theorem split_countRes {Γ Γ₁ Γ₂ : LinCtx} (h : Split Γ Γ₁ Γ₂) (r : ResId) :
    countRes r Γ = countRes r Γ₁ + countRes r Γ₂ := by
  induction h with
  | nil => simp [countRes]
  | left x _ ih =>
    simp only [countRes, ih]
    omega
  | right x _ ih =>
    simp only [countRes, ih]
    omega

/-- Theorem 1: Linear Conservation — Every execution of a linearly typed expression
    consumes EVERY resource the EXACT same number of times it appears in `Γ`. -/
theorem linear_trace_count_exact {Γ : LinCtx} {e : LinExpr} (ht : LinTyped Γ e) (r : ResId) :
    countRes r (execTrace e) = countRes r Γ := by
  induction ht with
  | unit => rfl
  | consume x =>
    simp [execTrace, countRes]
  | seq hsplit _ _ ih₁ ih₂ =>
    simp only [execTrace]
    rw [countRes_append, ih₁, ih₂, ← split_countRes hsplit]
  | branch _ _ ih₁ ih₂ =>
    simp only [execTrace]
    split
    · exact ih₁
    · exact ih₂

theorem countRes_eq_zero_of_not_mem {xs : List ResId} {r : ResId}
    (hnot : r ∉ xs) : countRes r xs = 0 := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    simp only [countRes]
    have hne : (x == r) = false := by
      simp only [beq_eq_false_iff_ne]
      intro hx
      exact hnot (hx ▸ List.mem_cons_self)
    rw [hne]
    have hnotxs : r ∉ xs := fun hm => hnot (List.mem_cons_of_mem x hm)
    simp [ih hnotxs]

theorem countRes_eq_one_of_nodup_mem {xs : List ResId} {r : ResId}
    (hnd : xs.Nodup) (hmem : r ∈ xs) : countRes r xs = 1 := by
  induction xs with
  | nil => cases hmem
  | cons x xs ih =>
    rw [List.nodup_cons] at hnd
    rcases hnd with ⟨hnotmem, hndxs⟩
    simp only [countRes]
    cases List.mem_cons.mp hmem with
    | inl heq =>
      subst heq
      have hzero : countRes r xs = 0 := countRes_eq_zero_of_not_mem hnotmem
      simp [hzero]
    | inr htail =>
      have hne : (x == r) = false := by
        simp only [beq_eq_false_iff_ne]
        intro hx
        exact hnotmem (hx ▸ htail)
      rw [hne]
      simp [ih hndxs htail]

/-- Theorem 2: Exact-Once Resource Consumption (Zero Leak & Zero Double-Use) —
    For any unique linear context `Γ` (`Γ.Nodup`), every live handle `r ∈ Γ` is
    consumed EXACTLY ONCE (`countRes r (execTrace e) = 1`), and any handle not in `Γ`
    is NEVER touched (`countRes r (execTrace e) = 0`)! -/
theorem linear_exact_once_no_leak_no_double_use {Γ : LinCtx} {e : LinExpr}
    (hnd : Γ.Nodup) (ht : LinTyped Γ e) :
    (∀ r ∈ Γ, countRes r (execTrace e) = 1) ∧
    (∀ r, r ∉ Γ → countRes r (execTrace e) = 0) := by
  constructor
  · intro r hmem
    rw [linear_trace_count_exact ht r]
    exact countRes_eq_one_of_nodup_mem hnd hmem
  · intro r hnot
    rw [linear_trace_count_exact ht r]
    exact countRes_eq_zero_of_not_mem hnot

/-- Theorem 3: Double-Use Rejection — Trying to consume the same resource twice in sequence
    is UNTYPABLE in a singleton context `[r]`. -/
theorem linear_double_use_rejected (r : ResId) :
    ¬ LinTyped [r] (.seq (.consume r) (.consume r)) := by
  intro h
  have hc := linear_trace_count_exact h r
  simp [execTrace, countRes] at hc

/-- Theorem 4: Resource Leak Rejection — Ignoring/dropping a live linear resource `[r]`
    via `.unit` is UNTYPABLE. -/
theorem linear_leak_rejected (r : ResId) :
    ¬ LinTyped [r] .unit := by
  intro h
  have hc := linear_trace_count_exact h r
  simp [execTrace, countRes] at hc

#print axioms split_countRes
#print axioms linear_trace_count_exact
#print axioms linear_exact_once_no_leak_no_double_use
#print axioms linear_double_use_rejected
#print axioms linear_leak_rejected

end Gift47
