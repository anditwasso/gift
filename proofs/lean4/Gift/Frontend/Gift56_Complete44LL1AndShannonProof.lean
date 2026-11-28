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
    · simp [hxy] at h
    · simp [hxy] at h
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

/-- Soundness and completeness of the computable membership test `memBool`. -/
theorem memBool_true_iff {α : Type} [DecidableEq α] (x : α) (ys : List α) :
    memBool x ys = true ↔ x ∈ ys := by
  induction ys with
  | nil =>
    constructor
    · intro h; cases h
    · intro h; cases h
  | cons y rest ih =>
    constructor
    · intro h
      unfold memBool at h
      by_cases hxy : x = y
      · subst hxy
        exact List.Mem.head rest
      · simp [hxy] at h
        exact List.Mem.tail y (ih.mp h)
    · intro h
      unfold memBool
      by_cases hxy : x = y
      · simp [hxy]
      · simp only [hxy, ↓reduceIte]
        cases h with
        | head => exact absurd rfl hxy
        | tail _ htail => exact ih.mpr htail

/-- Completeness of `disjointBool`: any disjoint pair of lists evaluates to `true`. -/
theorem disjointBool_complete {α : Type} [DecidableEq α]
    (xs ys : List α) (h : DisjointList xs ys) : disjointBool xs ys = true := by
  induction xs with
  | nil =>
    rfl
  | cons x rest ih =>
    unfold disjointBool
    cases hmb : memBool x ys with
    | true =>
      have hMem : x ∈ ys := (memBool_true_iff x ys).mp hmb
      exact absurd hMem (h x (List.Mem.head rest))
    | false =>
      apply ih
      intro z hz
      exact h z (List.Mem.tail x hz)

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
      simp only [hfa] at h
      by_cases hy : y = target
      · simp only [hy, ↓reduceIte] at h
        cases hmem with
        | head => rw [hfa, hy]
        | tail _ htail => exact ih h x htail
      · simp [hy] at h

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

/-- Completeness of `dispatchItem`: if the table selects item `a`, then `t ∈ firstItem a`. -/
theorem dispatchItem_complete (t : Tok) (a : TopItem)
    (h : dispatchItem t = some a) :
    t ∈ firstItem a := by
  cases t <;>
    simp [dispatchItem] at h <;>
    subst h <;>
    simp [firstItem]

/-- Exact LL(1) characterization for top-level item predictive dispatch. -/
theorem dispatchItem_iff (t : Tok) (a : TopItem) :
    dispatchItem t = some a ↔ t ∈ firstItem a := by
  constructor
  · exact dispatchItem_complete t a
  · exact dispatchItem_sound a t

/-- Completeness of `dispatchStmt`: if the table selects statement `s`, then `t ∈ firstStmt s`. -/
theorem dispatchStmt_complete (t : Tok) (s : StmtForm)
    (h : dispatchStmt t = some s) :
    t ∈ firstStmt s := by
  cases t <;>
    simp [dispatchStmt] at h <;>
    subst h <;>
    simp [firstStmt]

/-- Exact LL(1) characterization for statement predictive dispatch. -/
theorem dispatchStmt_iff (t : Tok) (s : StmtForm) :
    dispatchStmt t = some s ↔ t ∈ firstStmt s := by
  constructor
  · exact dispatchStmt_complete t s
  · exact dispatchStmt_sound s t

/-- Mutual exclusion between top-level and statement LL(1) dispatch tables:
    no token can simultaneously dispatch to both a `TopItem` and a `StmtForm`. -/
theorem dispatchItem_dispatchStmt_exclusive (t : Tok) (a : TopItem) (s : StmtForm)
    (hi : dispatchItem t = some a) (hs : dispatchStmt t = some s) : False := by
  have hta : t ∈ firstItem a := dispatchItem_complete t a hi
  have hts : t ∈ firstStmt s := dispatchStmt_complete t s hs
  have hDisj : DisjointList (firstItem a) (firstStmt s) := firstItem_firstStmt_disjoint a s
  exact hDisj t hta hts

/-- Non-starter tokens (`tokEof`, `tokDotDot`) are rejected by both LL(1) dispatchers
    and belong to no `firstItem` or `firstStmt` set. -/
theorem unowned_delimiter_tokens_rejected :
    (∀ a : TopItem, Tok.tokEof ∉ firstItem a ∧ Tok.tokDotDot ∉ firstItem a) ∧
    (∀ s : StmtForm, Tok.tokEof ∉ firstStmt s ∧ Tok.tokDotDot ∉ firstStmt s) := by
  constructor
  · intro a
    constructor
    · intro h
      have hd := dispatchItem_sound a .tokEof h
      cases hd
    · intro h
      have hd := dispatchItem_sound a .tokDotDot h
      cases hd
  · intro s
    constructor
    · intro h
      have hd := dispatchStmt_sound s .tokEof h
      cases hd
    · intro h
      have hd := dispatchStmt_sound s .tokDotDot h
      cases hd

/-- Unified LL(1) single-token lookahead classifier over an arbitrary token stream. -/
def classifyHead : List Tok → Option (Sum TopItem StmtForm)
  | [] => none
  | t :: _ =>
    match dispatchItem t with
    | some a => some (Sum.inl a)
    | none =>
      match dispatchStmt t with
      | some s => some (Sum.inr s)
      | none => none

/-- Lookahead sufficiency (`k = 1`) for top-level items: any stream starting with
    `t ∈ firstItem a` deterministically classifies as `Sum.inl a`, independent of `rest`. -/
theorem classifyHead_item_suffix_independent (a : TopItem) (t : Tok) (rest : List Tok)
    (ht : t ∈ firstItem a) :
    classifyHead (t :: rest) = some (Sum.inl a) := by
  have hd : dispatchItem t = some a := dispatchItem_sound a t ht
  dsimp only [classifyHead]
  rw [hd]

/-- Lookahead sufficiency (`k = 1`) for statements: any stream starting with
    `t ∈ firstStmt s` deterministically classifies as `Sum.inr s`, independent of `rest`. -/
theorem classifyHead_stmt_suffix_independent (s : StmtForm) (t : Tok) (rest : List Tok)
    (ht : t ∈ firstStmt s) :
    classifyHead (t :: rest) = some (Sum.inr s) := by
  have hds : dispatchStmt t = some s := dispatchStmt_sound s t ht
  have hdi : dispatchItem t = none := by
    cases h : dispatchItem t with
    | none => rfl
    | some a => exact absurd h (fun hEq => dispatchItem_dispatchStmt_exclusive t a s hEq hds)
  dsimp only [classifyHead]
  rw [hdi, hds]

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

/-- `slotBasis` covers every orthogonal `IntentSlot` and has exact cardinality 6. -/
theorem slotBasis_complete_and_six :
    (∀ s : IntentSlot, s ∈ slotBasis) ∧ slotBasis.length = 6 := by
  constructor
  · intro s
    cases s <;> simp [slotBasis]
  · exact six_intent_slots_complete

/-- Removing any `IntentSlot` strictly reduces the basis size and excludes that slot. -/
theorem removing_slot_excludes_and_shrinks (s : IntentSlot) :
    (slotBasis.filter (fun x => x != s)).length < slotBasis.length ∧
    s ∉ slotBasis.filter (fun x => x != s) := by
  constructor
  · rw [removing_any_slot_strictly_reduces_basis s, six_intent_slots_complete]
    omega
  · intro hMem
    have hCond := (List.mem_filter.mp hMem).2
    cases s <;> simp at hCond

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

/-- Exact logical characterization of retained syntax markers under Shannon parity minimality. -/
theorem shouldKeepMarker_true_iff (m : SyntaxMarker) :
    shouldKeepMarker m = true ↔
      (m.hasZeroConditionalEntropy = false ∨ m.hasErrorDetectionPower = true) := by
  cases m with
  | mk z d =>
    cases z <;> cases d <;> simp [shouldKeepMarker]

/-- Exact logical characterization of eliminated mechanical syntax markers. -/
theorem shouldKeepMarker_false_iff (m : SyntaxMarker) :
    shouldKeepMarker m = false ↔
      (m.hasZeroConditionalEntropy = true ∧ m.hasErrorDetectionPower = false) := by
  cases m with
  | mk z d =>
    cases z <;> cases d <;> simp [shouldKeepMarker]

/-- Filtering a list never increases its length. -/
theorem filter_length_le {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).length ≤ xs.length := by
  induction xs with
  | nil =>
    simp [List.filter]
  | cons x rest ih =>
    cases hx : p x with
    | true =>
      simp [List.filter, hx]
      omega
    | false =>
      simp [List.filter, hx]
      omega

/-- Inductive grammar pruning soundness: filtering any marker list by `shouldKeepMarker`
    retains every irreducible-intent or error-detecting marker and eliminates all
    zero-entropy zero-detection mechanical markers. -/
theorem parity_filter_sound (ms : List SyntaxMarker) (m : SyntaxMarker) :
    m ∈ ms.filter shouldKeepMarker ↔
      m ∈ ms ∧ (m.hasZeroConditionalEntropy = false ∨ m.hasErrorDetectionPower = true) := by
  rw [List.mem_filter, shouldKeepMarker_true_iff]

/-- Inductive length reduction: Shannon parity pruning strictly reduces marker count
    whenever at least one zero-entropy zero-detection mechanical marker is present. -/
theorem parity_filter_strictly_shrinks_on_mechanical (ms : List SyntaxMarker)
    (hMech : SyntaxMarker.mk true false ∈ ms) :
    (ms.filter shouldKeepMarker).length < ms.length := by
  induction ms with
  | nil =>
    cases hMech
  | cons x xs ih =>
    have hLe : (xs.filter shouldKeepMarker).length ≤ xs.length :=
      filter_length_le shouldKeepMarker xs
    cases hMech with
    | head =>
      simp [List.filter, shouldKeepMarker]
      omega
    | tail _ hTail =>
      have hStrict := ih hTail
      cases hx : shouldKeepMarker x with
      | true =>
        simp only [List.filter_cons, hx, ↓reduceIte, List.length_cons]
        omega
      | false =>
        simp only [List.filter_cons, hx, Bool.false_eq_true, ↓reduceIte, List.length_cons]
        omega

end Gift56_Complete44LL1AndShannonProof
