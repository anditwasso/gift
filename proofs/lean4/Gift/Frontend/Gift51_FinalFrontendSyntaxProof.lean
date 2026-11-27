-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2)
-- @spec(SPEC-M3)
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(GrammarAndTooling)

namespace Gift51_FinalFrontendSyntaxProof

/-! ## 1. Redundancy of `never` vs Explicit De Morgan Equivalence & Reachability Closure -/

def alwaysLaw {S : Type} (P : S → Prop) (reach : S → Prop) : Prop :=
  ∀ s, reach s → P s

def neverLaw {S : Type} (P : S → Prop) (reach : S → Prop) : Prop :=
  ∀ s, reach s → ¬ P s

theorem never_always_duality_and_monotonicity {S : Type} (P Q : S → Prop)
    (reach₁ reach₂ : S → Prop) :
    (neverLaw P reach₁ ↔ alwaysLaw (fun s => ¬ P s) reach₁) ∧
    ((∀ s, reach₂ s → reach₁ s) → neverLaw P reach₁ → neverLaw P reach₂) ∧
    (neverLaw P reach₁ → neverLaw Q reach₁ → neverLaw (fun s => P s ∨ Q s) reach₁) := by
  refine ⟨Iff.rfl, ?_, ?_⟩
  · intro hsub hnev s hr₂
    exact hnev s (hsub s hr₂)
  · intro hP hQ s hr hor
    cases hor with
    | inl hp => exact hP s hr hp
    | inr hq => exact hQ s hr hq

/-! ## 2. LL(1) Predictive Dispatch Bijection (`FE-01` & `check ... else` Guard) -/

inductive LookaheadTok where
  | lparen | lbrace | lbracket | kwElse | kwCheck | kwWhen
  deriving DecidableEq, Repr

inductive ProductionKind where
  | ctorCall
  | blockExpr
  | listLit
  | elseClause
  | checkGuard
  | whenBranch
  deriving DecidableEq, Repr

def dispatchLL1 : LookaheadTok → ProductionKind
  | .lparen   => .ctorCall
  | .lbrace   => .blockExpr
  | .lbracket => .listLit
  | .kwElse   => .elseClause
  | .kwCheck  => .checkGuard
  | .kwWhen   => .whenBranch

theorem dispatchLL1_injective (t₁ t₂ : LookaheadTok)
    (h : dispatchLL1 t₁ = dispatchLL1 t₂) : t₁ = t₂ := by
  cases t₁ with
  | lparen   => cases t₂ <;> first | rfl | cases h
  | lbrace   => cases t₂ <;> first | rfl | cases h
  | lbracket => cases t₂ <;> first | rfl | cases h
  | kwElse   => cases t₂ <;> first | rfl | cases h
  | kwCheck  => cases t₂ <;> first | rfl | cases h
  | kwWhen   => cases t₂ <;> first | rfl | cases h

theorem dispatchLL1_surjective (p : ProductionKind) :
    ∃ t : LookaheadTok, dispatchLL1 t = p := by
  cases p with
  | ctorCall   => exact ⟨.lparen, rfl⟩
  | blockExpr  => exact ⟨.lbrace, rfl⟩
  | listLit    => exact ⟨.lbracket, rfl⟩
  | elseClause => exact ⟨.kwElse, rfl⟩
  | checkGuard => exact ⟨.kwCheck, rfl⟩
  | whenBranch => exact ⟨.kwWhen, rfl⟩

/-! ## 3. Pure-Value Binding vs Unique `<-` Mutation Partition -/

inductive StmtOp where
  | bindEq
  | mutateAssign
  | mutateAdd
  | mutateSub
  deriving DecidableEq, Repr

def isPureBinding : StmtOp → Bool
  | .bindEq => true
  | _       => false

def isStateMutation : StmtOp → Bool
  | .bindEq => false
  | _       => true

def countMutations : List StmtOp → Nat
  | []         => 0
  | op :: rest => (if isStateMutation op then 1 else 0) + countMutations rest

def allPureBindings : List StmtOp → Bool
  | []         => true
  | op :: rest => isPureBinding op && allPureBindings rest

theorem binding_and_mutation_exact_partition (op : StmtOp) :
    (isPureBinding op = true ↔ op = .bindEq) ∧
    (isStateMutation op = true ↔ op ≠ .bindEq) ∧
    (isPureBinding op ≠ isStateMutation op) := by
  cases op with
  | bindEq       => simp [isPureBinding, isStateMutation]
  | mutateAssign => simp [isPureBinding, isStateMutation]
  | mutateAdd    => simp [isPureBinding, isStateMutation]
  | mutateSub    => simp [isPureBinding, isStateMutation]

theorem allPureBindings_iff_zero_mutations (ops : List StmtOp) :
    allPureBindings ops = true ↔ countMutations ops = 0 := by
  induction ops with
  | nil =>
    simp [allPureBindings, countMutations]
  | cons op rest ih =>
    cases op with
    | bindEq =>
      simp [allPureBindings, countMutations, isPureBinding, isStateMutation, ih]
    | mutateAssign =>
      simp [allPureBindings, countMutations, isPureBinding, isStateMutation]
    | mutateAdd =>
      simp [allPureBindings, countMutations, isPureBinding, isStateMutation]
    | mutateSub =>
      simp [allPureBindings, countMutations, isPureBinding, isStateMutation]

/-! ## 4. Single-`_` Placeholder Cardinality Uniqueness & Call-Site Bound -/

structure ArgExpr where
  placeholderCount : Nat
  deriving DecidableEq, Repr

def validPlaceholderArg (a : ArgExpr) : Prop :=
  a.placeholderCount ≤ 1

def totalPlaceholders : List ArgExpr → Nat
  | []        => 0
  | a :: rest => a.placeholderCount + totalPlaceholders rest

theorem valid_placeholder_unique (a : ArgExpr) (h : validPlaceholderArg a) :
    a.placeholderCount = 0 ∨ a.placeholderCount = 1 := by
  unfold validPlaceholderArg at h
  omega

theorem totalPlaceholders_le_length (args : List ArgExpr)
    (h : ∀ a ∈ args, validPlaceholderArg a) :
    totalPlaceholders args ≤ args.length := by
  induction args with
  | nil =>
    simp [totalPlaceholders]
  | cons a rest ih =>
    have ha : a.placeholderCount ≤ 1 := h a (by simp)
    have hrest : totalPlaceholders rest ≤ rest.length :=
      ih (fun x hx => h x (by simp [hx]))
    simp only [totalPlaceholders, List.length_cons]
    omega

/-! ## 5. N-Ary Non-Negative Conservation Bitwidth Soundness (n ≥ 3) -/

def sumList : List Nat → Nat
  | []      => 0
  | x :: xs => x + sumList xs

theorem elem_le_sumList : ∀ (xs : List Nat) (x : Nat), x ∈ xs → x ≤ sumList xs
  | [], _, h => by cases h
  | y :: ys, x, h => by
      simp only [List.mem_cons] at h
      simp only [sumList]
      cases h with
      | inl hxy =>
          subst hxy
          omega
      | inr hmem =>
          have ih := elem_le_sumList ys x hmem
          omega

theorem nary_conservation_field_upper_bound
    (fields : List Nat) (cap : Nat)
    (h_conserve : sumList fields ≤ cap) :
    ∀ f ∈ fields, f ≤ cap := by
  intro f hf
  have hle := elem_le_sumList fields f hf
  omega

theorem sumList_append (xs ys : List Nat) :
    sumList (xs ++ ys) = sumList xs + sumList ys := by
  induction xs with
  | nil =>
    simp [sumList]
  | cons x rest ih =>
    simp only [List.cons_append, sumList, ih]
    omega

theorem nary_conservation_sublist_cap (xs ys : List Nat) (cap : Nat)
    (h : sumList (xs ++ ys) ≤ cap) :
    sumList xs ≤ cap ∧ sumList ys ≤ cap := by
  rw [sumList_append] at h
  constructor
  · omega
  · omega

end Gift51_FinalFrontendSyntaxProof
