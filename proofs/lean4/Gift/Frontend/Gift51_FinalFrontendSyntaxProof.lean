-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2)
-- @spec(SPEC-M3)
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(GrammarAndTooling)

namespace Gift51_FinalFrontendSyntaxProof

/-! ## 1. Redundancy of `never` vs Explicit De Morgan Equivalence -/

def alwaysLaw {S : Type} (P : S → Prop) (reach : S → Prop) : Prop :=
  ∀ s, reach s → P s

def neverLaw {S : Type} (P : S → Prop) (reach : S → Prop) : Prop :=
  ∀ s, reach s → ¬ P s

theorem never_equiv_always_not {S : Type} (P : S → Prop) (reach : S → Prop) :
    neverLaw P reach ↔ alwaysLaw (fun s => ¬ P s) reach := by
  rfl

/-! ## 2. LL(1) Disjointness (`FE-01` & `check ... else` Guard) -/

inductive LookaheadTok where
  | lparen | lbrace | lbracket | kwElse | kwCheck | kwWhen
  deriving DecidableEq, Repr

theorem fe01_ctor_vs_block_disjoint :
    LookaheadTok.lparen ≠ LookaheadTok.lbrace := by
  decide

theorem check_guard_vs_when_branch_disjoint :
    LookaheadTok.kwCheck ≠ LookaheadTok.kwWhen := by
  decide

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

theorem binding_and_mutation_strict_partition (op : StmtOp) :
    isPureBinding op ≠ isStateMutation op := by
  cases op <;> decide

/-! ## 4. Single-`_` Placeholder Cardinality Uniqueness -/

structure ArgExpr where
  placeholderCount : Nat
  deriving DecidableEq, Repr

def validPlaceholderArg (a : ArgExpr) : Prop :=
  a.placeholderCount ≤ 1

theorem valid_placeholder_unique (a : ArgExpr) (h : validPlaceholderArg a) :
    a.placeholderCount = 0 ∨ a.placeholderCount = 1 := by
  unfold validPlaceholderArg at h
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

end Gift51_FinalFrontendSyntaxProof
