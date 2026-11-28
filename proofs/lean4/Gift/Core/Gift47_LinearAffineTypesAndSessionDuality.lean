-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(MemoryAndResourceSafety)
/-! Gift47: Linear & Affine Type System Soundness (Exact-Once Resource Consumption). -/

namespace Gift47

abbrev ResId := Nat
abbrev LinCtx := List ResId

inductive LinExpr where
  | unit
  | consume (r : ResId)
  | seq (e₁ e₂ : LinExpr)
  | branch (cond : Bool) (e₁ e₂ : LinExpr)
  deriving Repr, DecidableEq

inductive Split : LinCtx → LinCtx → LinCtx → Prop where
  | nil : Split [] [] []
  | left (r : ResId) {Γ Γ₁ Γ₂ : LinCtx} : Split Γ Γ₁ Γ₂ → Split (r :: Γ) (r :: Γ₁) Γ₂
  | right (r : ResId) {Γ Γ₁ Γ₂ : LinCtx} : Split Γ Γ₁ Γ₂ → Split (r :: Γ) Γ₁ (r :: Γ₂)

inductive LinTyped : LinCtx → LinExpr → Prop where
  | unit : LinTyped [] .unit
  | consume (r : ResId) : LinTyped [r] (.consume r)
  | seq {Γ Γ₁ Γ₂ : LinCtx} {e₁ e₂ : LinExpr} :
      Split Γ Γ₁ Γ₂ → LinTyped Γ₁ e₁ → LinTyped Γ₂ e₂ → LinTyped Γ (.seq e₁ e₂)
  | branch {Γ : LinCtx} {b : Bool} {e₁ e₂ : LinExpr} :
      LinTyped Γ e₁ → LinTyped Γ e₂ → LinTyped Γ (.branch b e₁ e₂)

def execTrace : LinExpr → List ResId
  | .unit           => []
  | .consume r      => [r]
  | .seq e₁ e₂      => execTrace e₁ ++ execTrace e₂
  | .branch b e₁ e₂ => if b then execTrace e₁ else execTrace e₂

def countRes (r : ResId) : List ResId → Nat
  | []      => 0
  | x :: xs => (if x == r then 1 else 0) + countRes r xs

theorem countRes_append (r : ResId) (xs ys : List ResId) :
    countRes r (xs ++ ys) = countRes r xs + countRes r ys := by
  induction xs with
  | nil => simp [countRes]
  | cons x xs ih => simp only [List.cons_append, countRes, ih]; omega

theorem split_countRes {Γ Γ₁ Γ₂ : LinCtx} (h : Split Γ Γ₁ Γ₂) (r : ResId) :
    countRes r Γ = countRes r Γ₁ + countRes r Γ₂ := by
  induction h with
  | nil => simp [countRes]
  | left _ _ ih => simp only [countRes, ih]; omega
  | right _ _ ih => simp only [countRes, ih]; omega

/-- Linear conservation: every execution consumes each resource the exact count in `Γ`. -/
theorem linear_trace_count_exact {Γ : LinCtx} {e : LinExpr} (ht : LinTyped Γ e) (r : ResId) :
    countRes r (execTrace e) = countRes r Γ := by
  induction ht with
  | unit => rfl
  | consume _ => simp [execTrace, countRes]
  | seq hsplit _ _ ih₁ ih₂ =>
    simp only [execTrace]
    rw [countRes_append, ih₁, ih₂, ← split_countRes hsplit]
  | branch _ _ ih₁ ih₂ =>
    simp only [execTrace]; split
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
      exact fun hx => hnot (hx ▸ List.mem_cons_self)
    rw [hne]
    simp [ih (fun hm => hnot (List.mem_cons_of_mem x hm))]

theorem countRes_eq_one_of_nodup_mem {xs : List ResId} {r : ResId}
    (hnd : xs.Nodup) (hmem : r ∈ xs) : countRes r xs = 1 := by
  induction xs with
  | nil => cases hmem
  | cons x xs ih =>
    rcases List.nodup_cons.mp hnd with ⟨hnotmem, hndxs⟩
    simp only [countRes]
    cases List.mem_cons.mp hmem with
    | inl heq =>
      subst heq
      simp [countRes_eq_zero_of_not_mem hnotmem]
    | inr htail =>
      have hne : (x == r) = false := by
        simp only [beq_eq_false_iff_ne]
        exact fun hx => hnotmem (hx ▸ htail)
      rw [hne]
      simp [ih hndxs htail]

/-- Exact-once resource consumption (zero leak, zero double-use) for any `Nodup` context `Γ`. -/
theorem linear_exact_once_no_leak_no_double_use {Γ : LinCtx} {e : LinExpr}
    (hnd : Γ.Nodup) (ht : LinTyped Γ e) :
    (∀ r ∈ Γ, countRes r (execTrace e) = 1) ∧
    (∀ r, r ∉ Γ → countRes r (execTrace e) = 0) :=
  ⟨fun r hmem => by rw [linear_trace_count_exact ht r]; exact countRes_eq_one_of_nodup_mem hnd hmem,
   fun r hnot => by rw [linear_trace_count_exact ht r]; exact countRes_eq_zero_of_not_mem hnot⟩

/-- Double-use rejection: consuming `[r]` twice in sequence is untypable. -/
theorem linear_double_use_rejected (r : ResId) :
    ¬ LinTyped [r] (.seq (.consume r) (.consume r)) := by
  intro h; have hc := linear_trace_count_exact h r; simp [execTrace, countRes] at hc

/-- Resource leak rejection: dropping `[r]` via `.unit` is untypable. -/
theorem linear_leak_rejected (r : ResId) : ¬ LinTyped [r] .unit := by
  intro h; have hc := linear_trace_count_exact h r; simp [execTrace, countRes] at hc

end Gift47
