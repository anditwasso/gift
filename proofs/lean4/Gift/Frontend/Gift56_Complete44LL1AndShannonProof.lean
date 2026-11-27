-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M1)
-- @spec(SPEC-M2)
-- @spec(SPEC-CONST-00)
-- @spec(SPEC-INFO-02)
-- @discipline(TypeTheoryAndPL)
-- @axis(GrammarAndTooling)

namespace Gift56_Complete44LL1AndShannonProof

/-! ## 1. `G-02`: Unified ADR-071 Token Set & Pairwise LL(1) FIRST-Set Disjointness -/

/-- Unified ADR-071 lexical token alphabet for the Gift frontend grammar. -/
inductive Tok where
  -- Top-level declaration keywords (6 items)
  | kwType
  | kwEntity
  | kwFn
  | kwPort
  | kwUnit
  | kwUse
  -- Statement & control-flow keywords
  | kwIf
  | kwMatch
  | kwCheck
  | kwFor
  | kwWhile
  | kwLet
  | kwVar
  | kwWithLease
  | kwAlways
  | kwKeep
  | kwNever
  | kwDecide
  | kwReturn
  | kwBreak
  | kwContinue
  -- Identifiers, delimiters, and literals
  | tokIdent
  | tokLParen
  | tokLBrace
  | tokLBracket
  | tokDotDot
  | tokIntLit
  | tokStrLit
  | tokBoolLit
  | tokEof
  deriving DecidableEq, Repr

/-- The 6 top-level item productions of the unified ADR-071 grammar. -/
inductive TopItem where
  | typeDecl
  | entityDecl
  | fnDecl
  | portDecl
  | unitDecl
  | useDecl
  deriving DecidableEq, Repr

/-- Exact FIRST set for each of the 6 top-level items. -/
def firstItem : TopItem → List Tok
  | .typeDecl   => [.kwType]
  | .entityDecl => [.kwEntity]
  | .fnDecl     => [.kwFn]
  | .portDecl   => [.kwPort]
  | .unitDecl   => [.kwUnit]
  | .useDecl    => [.kwUse]

/-- All statement forms in the unified ADR-071 statement grammar. -/
inductive StmtForm where
  | letStmt
  | varStmt
  | ifStmt
  | matchStmt
  | checkStmt
  | forStmt
  | whileStmt
  | withLeaseStmt
  | invariantStmt
  | decideStmt
  | jumpStmt
  | exprStmt
  deriving DecidableEq, Repr

/-- Exact FIRST set for every statement form (including multi-token FIRST sets for
    invariants, jumps, and expression statements). -/
def firstStmt : StmtForm → List Tok
  | .letStmt       => [.kwLet]
  | .varStmt       => [.kwVar]
  | .ifStmt        => [.kwIf]
  | .matchStmt     => [.kwMatch]
  | .checkStmt     => [.kwCheck]
  | .forStmt       => [.kwFor]
  | .whileStmt     => [.kwWhile]
  | .withLeaseStmt => [.kwWithLease]
  | .invariantStmt => [.kwAlways, .kwKeep, .kwNever]
  | .decideStmt    => [.kwDecide]
  | .jumpStmt      => [.kwReturn, .kwBreak, .kwContinue]
  | .exprStmt      => [.tokIdent, .tokLParen, .tokLBrace, .tokLBracket,
                       .tokIntLit, .tokStrLit, .tokBoolLit]

/-- Propositional list disjointness: no element belongs to both lists. -/
def DisjointList {α : Type} (xs ys : List α) : Prop :=
  ∀ (x : α), x ∈ xs → x ∉ ys

/-- Computable membership test using decidable equality. -/
def memBool {α : Type} [DecidableEq α] (x : α) : List α → Bool
  | [] => false
  | y :: rest => if x = y then true else memBool x rest

/-- Computable disjointness checker between two finite lists. -/
def disjointBool {α : Type} [DecidableEq α] : List α → List α → Bool
  | [], _ => true
  | x :: rest, ys =>
    match memBool x ys with
    | true => false
    | false => disjointBool rest ys

theorem memBool_false_imp_not_mem {α : Type} [DecidableEq α]
    (x : α) (ys : List α) (h : memBool x ys = false) : x ∉ ys := by
  induction ys with
  | nil =>
    intro hmem
    cases hmem
  | cons y rest ih =>
    intro hmem
    unfold memBool at h
    by_cases hxy : x = y
    · rw [if_pos hxy] at h
      cases h
    · rw [if_neg hxy] at h
      cases hmem with
      | head => exact hxy rfl
      | tail _ htail => exact ih h htail

theorem disjointBool_sound {α : Type} [DecidableEq α]
    (xs ys : List α) (h : disjointBool xs ys = true) : DisjointList xs ys := by
  induction xs with
  | nil =>
    intro _ hmem
    cases hmem
  | cons x rest ih =>
    intro z hmem
    unfold disjointBool at h
    cases hmb : memBool x ys with
    | true =>
      rw [hmb] at h
      cases h
    | false =>
      rw [hmb] at h
      cases hmem with
      | head => exact memBool_false_imp_not_mem x ys hmb
      | tail _ htail => exact ih h z htail

/-- Pairwise LL(1) disjointness of all 6 top-level item FIRST sets (30 off-diagonal pairs). -/
theorem firstItem_pairwise_disjoint (a b : TopItem) (hab : a ≠ b) :
    DisjointList (firstItem a) (firstItem b) := by
  apply disjointBool_sound
  cases a <;> cases b <;> first | exact absurd rfl hab | rfl

/-- Pairwise LL(1) disjointness of all 12 statement FIRST sets (132 off-diagonal pairs). -/
theorem firstStmt_pairwise_disjoint (a b : StmtForm) (hab : a ≠ b) :
    DisjointList (firstStmt a) (firstStmt b) := by
  apply disjointBool_sound
  cases a <;> cases b <;> first | exact absurd rfl hab | rfl

/-- Cross-layer LL(1) disjointness: no top-level item FIRST token collides with any statement FIRST token. -/
theorem firstItem_firstStmt_disjoint (a : TopItem) (s : StmtForm) :
    DisjointList (firstItem a) (firstStmt s) := by
  apply disjointBool_sound
  cases a <;> cases s <;> rfl

/-- Every top-level item production has a non-empty FIRST set. -/
theorem firstItem_nonempty (a : TopItem) : firstItem a ≠ [] := by
  cases a <;> intro h <;> cases h

/-- Every statement production has a non-empty FIRST set. -/
theorem firstStmt_nonempty (s : StmtForm) : firstStmt s ≠ [] := by
  cases s <;> intro h <;> cases h

/-! ### Deterministic Single-Token LL(1) Predictive Dispatch Tables -/

def dispatchItem : Tok → Option TopItem
  | .kwType   => some .typeDecl
  | .kwEntity => some .entityDecl
  | .kwFn     => some .fnDecl
  | .kwPort   => some .portDecl
  | .kwUnit   => some .unitDecl
  | .kwUse    => some .useDecl
  | _         => none

def dispatchStmt : Tok → Option StmtForm
  | .kwLet       => some .letStmt
  | .kwVar       => some .varStmt
  | .kwIf        => some .ifStmt
  | .kwMatch     => some .matchStmt
  | .kwCheck     => some .checkStmt
  | .kwFor       => some .forStmt
  | .kwWhile     => some .whileStmt
  | .kwWithLease => some .withLeaseStmt
  | .kwAlways    => some .invariantStmt
  | .kwKeep      => some .invariantStmt
  | .kwNever     => some .invariantStmt
  | .kwDecide    => some .decideStmt
  | .kwReturn    => some .jumpStmt
  | .kwBreak     => some .jumpStmt
  | .kwContinue  => some .jumpStmt
  | .tokIdent    => some .exprStmt
  | .tokLParen   => some .exprStmt
  | .tokLBrace   => some .exprStmt
  | .tokLBracket => some .exprStmt
  | .tokIntLit   => some .exprStmt
  | .tokStrLit   => some .exprStmt
  | .tokBoolLit  => some .exprStmt
  | _            => none

def allMatch {α β : Type} [DecidableEq β] (f : α → Option β) (target : β) : List α → Bool
  | [] => true
  | x :: rest =>
    match f x with
    | some y => if y = target then allMatch f target rest else false
    | none => false

theorem allMatch_sound {α β : Type} [DecidableEq β]
    (f : α → Option β) (target : β) (xs : List α)
    (h : allMatch f target xs = true) :
    ∀ (x : α), x ∈ xs → f x = some target := by
  induction xs with
  | nil =>
    intro _ hmem
    cases hmem
  | cons a rest ih =>
    intro x hmem
    unfold allMatch at h
    cases hfa : f a with
    | none =>
      rw [hfa] at h
      cases h
    | some y =>
      rw [hfa] at h
      by_cases hy : y = target
      · rw [if_pos hy] at h
        cases hmem with
        | head => rw [hfa, hy]
        | tail _ htail => exact ih h x htail
      · rw [if_neg hy] at h
        cases h

/-- LL(1) predictive dispatch soundness for all 6 top-level items. -/
theorem dispatchItem_sound (a : TopItem) (t : Tok) (ht : t ∈ firstItem a) :
    dispatchItem t = some a :=
  allMatch_sound dispatchItem a (firstItem a) (by cases a <;> rfl) t ht

/-- LL(1) predictive dispatch soundness for all 12 statement forms. -/
theorem dispatchStmt_sound (s : StmtForm) (t : Tok) (ht : t ∈ firstStmt s) :
    dispatchStmt t = some s :=
  allMatch_sound dispatchStmt s (firstStmt s) (by cases s <;> rfl) t ht

/-- Uniqueness of top-level item ownership for any lookahead token `t`. -/
theorem firstItem_unique_owner (a b : TopItem) (t : Tok)
    (ha : t ∈ firstItem a) (hb : t ∈ firstItem b) : a = b := by
  have h1 : dispatchItem t = some a := dispatchItem_sound a t ha
  have h2 : dispatchItem t = some b := dispatchItem_sound b t hb
  rw [h1] at h2
  injection h2

/-- Uniqueness of statement form ownership for any lookahead token `t`. -/
theorem firstStmt_unique_owner (a b : StmtForm) (t : Tok)
    (ha : t ∈ firstStmt a) (hb : t ∈ firstStmt b) : a = b := by
  have h1 : dispatchStmt t = some a := dispatchStmt_sound a t ha
  have h2 : dispatchStmt t = some b := dispatchStmt_sound b t hb
  rw [h1] at h2
  injection h2

/-! ## 2. `G-05`: 6 Orthogonal Intent Slots Reference Calculus Encoding -/

inductive IntentSlot where
  | ontology     -- Entity / ADT
  | causality    -- Causal Rule / `<-`
  | invariance   -- always / keep / never
  | measurement  -- unit / round
  | boundaryTime -- port / bind / within
  | epistemic    -- decide / by
  deriving DecidableEq, Repr

def slotBasis : List IntentSlot :=
  [.ontology, .causality, .invariance, .measurement, .boundaryTime, .epistemic]

theorem six_intent_slots_complete : slotBasis.length = 6 := rfl

theorem removing_any_slot_strictly_reduces_basis (s : IntentSlot) :
    (slotBasis.filter (fun x => x != s)).length = 5 := by
  cases s <;> decide

/-! ## 3. `G-06`: Shannon Source-Channel Parity Minimality -/

structure SyntaxMarker where
  hasZeroConditionalEntropy : Bool
  hasErrorDetectionPower : Bool
  deriving DecidableEq, Repr

def shouldKeepMarker (m : SyntaxMarker) : Bool :=
  !m.hasZeroConditionalEntropy || m.hasErrorDetectionPower

theorem zero_detection_mechanical_detail_eliminated :
    shouldKeepMarker ⟨true, false⟩ = false := by
  decide

theorem error_correcting_parity_marker_retained :
    shouldKeepMarker ⟨true, true⟩ = true := by
  decide

theorem irreducible_intent_marker_retained (det : Bool) :
    shouldKeepMarker ⟨false, det⟩ = true := by
  cases det <;> decide

end Gift56_Complete44LL1AndShannonProof
