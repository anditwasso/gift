-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M1) @spec(SPEC-M2) @spec(SPEC-CONST-00) @spec(SPEC-INFO-02)
-- @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-! # Gift56 — ADR-071 LL(1) FIRST-Set Disjointness, 6-Slot Basis, & Shannon Parity Minimality -/

namespace Gift56_Complete44LL1AndShannonProof

inductive Tok where
  | kwType | kwEntity | kwFn | kwPort | kwUnit | kwUse
  | kwIf | kwMatch | kwCheck | kwFor | kwWhile | kwLet | kwVar
  | kwWithLease | kwAlways | kwKeep | kwNever | kwDecide
  | kwReturn | kwBreak | kwContinue
  | tokIdent | tokLParen | tokLBrace | tokLBracket | tokDotDot
  | tokIntLit | tokStrLit | tokBoolLit | tokEof
  deriving DecidableEq, Repr

inductive TopItem where
  | typeDecl | entityDecl | fnDecl | portDecl | unitDecl | useDecl
  deriving DecidableEq, Repr

def firstItem : TopItem → List Tok
  | .typeDecl   => [.kwType]
  | .entityDecl => [.kwEntity]
  | .fnDecl     => [.kwFn]
  | .portDecl   => [.kwPort]
  | .unitDecl   => [.kwUnit]
  | .useDecl    => [.kwUse]

inductive StmtForm where
  | letStmt | varStmt | ifStmt | matchStmt | checkStmt | forStmt | whileStmt
  | withLeaseStmt | invariantStmt | decideStmt | jumpStmt | exprStmt
  deriving DecidableEq, Repr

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

def DisjointList {α : Type} (xs ys : List α) : Prop := ∀ (x : α), x ∈ xs → x ∉ ys

def memBool {α : Type} [DecidableEq α] (x : α) : List α → Bool
  | [] => false
  | y :: rest => if x = y then true else memBool x rest

def disjointBool {α : Type} [DecidableEq α] : List α → List α → Bool
  | [], _ => true
  | x :: rest, ys =>
    match memBool x ys with
    | true => false
    | false => disjointBool rest ys

theorem memBool_false_imp_not_mem {α : Type} [DecidableEq α]
    (x : α) (ys : List α) (h : memBool x ys = false) : x ∉ ys := by
  induction ys with
  | nil => intro hmem; cases hmem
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
  | nil => intro _ hmem; cases hmem
  | cons x rest ih =>
    intro z hmem
    unfold disjointBool at h
    cases hmb : memBool x ys with
    | true => rw [hmb] at h; cases h
    | false =>
      rw [hmb] at h
      cases hmem with
      | head => exact memBool_false_imp_not_mem x ys hmb
      | tail _ htail => exact ih h z htail

theorem firstItem_pairwise_disjoint (a b : TopItem) (hab : a ≠ b) :
    DisjointList (firstItem a) (firstItem b) := by
  apply disjointBool_sound
  cases a <;> cases b <;> first | exact absurd rfl hab | rfl

theorem firstStmt_pairwise_disjoint (a b : StmtForm) (hab : a ≠ b) :
    DisjointList (firstStmt a) (firstStmt b) := by
  apply disjointBool_sound
  cases a <;> cases b <;> first | exact absurd rfl hab | rfl

theorem firstItem_firstStmt_disjoint (a : TopItem) (s : StmtForm) :
    DisjointList (firstItem a) (firstStmt s) := by
  apply disjointBool_sound
  cases a <;> cases s <;> rfl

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
  | .kwAlways | .kwKeep | .kwNever => some .invariantStmt
  | .kwDecide    => some .decideStmt
  | .kwReturn | .kwBreak | .kwContinue => some .jumpStmt
  | .tokIdent | .tokLParen | .tokLBrace | .tokLBracket
  | .tokIntLit | .tokStrLit | .tokBoolLit => some .exprStmt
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
  | nil => intro _ hmem; cases hmem
  | cons a rest ih =>
    intro x hmem
    unfold allMatch at h
    cases hfa : f a with
    | none => rw [hfa] at h; cases h
    | some y =>
      simp only [hfa] at h
      by_cases hy : y = target
      · simp only [hy, ↓reduceIte] at h
        cases hmem with
        | head => rw [hfa, hy]
        | tail _ htail => exact ih h x htail
      · simp [hy] at h

theorem dispatchItem_sound (a : TopItem) (t : Tok) (ht : t ∈ firstItem a) :
    dispatchItem t = some a :=
  allMatch_sound dispatchItem a (firstItem a) (by cases a <;> rfl) t ht

theorem dispatchStmt_sound (s : StmtForm) (t : Tok) (ht : t ∈ firstStmt s) :
    dispatchStmt t = some s :=
  allMatch_sound dispatchStmt s (firstStmt s) (by cases s <;> rfl) t ht

theorem firstItem_unique_owner (a b : TopItem) (t : Tok)
    (ha : t ∈ firstItem a) (hb : t ∈ firstItem b) : a = b := by
  have h1 := dispatchItem_sound a t ha
  have h2 := dispatchItem_sound b t hb
  rw [h1] at h2; injection h2

theorem firstStmt_unique_owner (a b : StmtForm) (t : Tok)
    (ha : t ∈ firstStmt a) (hb : t ∈ firstStmt b) : a = b := by
  have h1 := dispatchStmt_sound a t ha
  have h2 := dispatchStmt_sound b t hb
  rw [h1] at h2; injection h2

theorem dispatchItem_complete (t : Tok) (a : TopItem) (h : dispatchItem t = some a) :
    t ∈ firstItem a := by
  cases t <;> simp [dispatchItem] at h <;> subst h <;> simp [firstItem]

theorem dispatchStmt_complete (t : Tok) (s : StmtForm) (h : dispatchStmt t = some s) :
    t ∈ firstStmt s := by
  cases t <;> simp [dispatchStmt] at h <;> subst h <;> simp [firstStmt]

theorem dispatchItem_dispatchStmt_exclusive (t : Tok) (a : TopItem) (s : StmtForm)
    (hi : dispatchItem t = some a) (hs : dispatchStmt t = some s) : False :=
  firstItem_firstStmt_disjoint a s t (dispatchItem_complete t a hi) (dispatchStmt_complete t s hs)

theorem unowned_delimiter_tokens_rejected :
    (∀ a : TopItem, Tok.tokEof ∉ firstItem a ∧ Tok.tokDotDot ∉ firstItem a) ∧
    (∀ s : StmtForm, Tok.tokEof ∉ firstStmt s ∧ Tok.tokDotDot ∉ firstStmt s) := by
  refine ⟨fun a => ⟨fun h => ?_, fun h => ?_⟩, fun s => ⟨fun h => ?_, fun h => ?_⟩⟩
  · cases dispatchItem_sound a .tokEof h
  · cases dispatchItem_sound a .tokDotDot h
  · cases dispatchStmt_sound s .tokEof h
  · cases dispatchStmt_sound s .tokDotDot h

def classifyHead : List Tok → Option (Sum TopItem StmtForm)
  | [] => none
  | t :: _ =>
    match dispatchItem t with
    | some a => some (Sum.inl a)
    | none =>
      match dispatchStmt t with
      | some s => some (Sum.inr s)
      | none => none

theorem classifyHead_item_suffix_independent (a : TopItem) (t : Tok) (rest : List Tok)
    (ht : t ∈ firstItem a) :
    classifyHead (t :: rest) = some (Sum.inl a) := by
  have hd := dispatchItem_sound a t ht
  dsimp only [classifyHead]; rw [hd]

theorem classifyHead_stmt_suffix_independent (s : StmtForm) (t : Tok) (rest : List Tok)
    (ht : t ∈ firstStmt s) :
    classifyHead (t :: rest) = some (Sum.inr s) := by
  have hds := dispatchStmt_sound s t ht
  have hdi : dispatchItem t = none := by
    cases h : dispatchItem t with
    | none => rfl
    | some a => exact absurd h (fun hEq => dispatchItem_dispatchStmt_exclusive t a s hEq hds)
  dsimp only [classifyHead]; rw [hdi, hds]

/-! ## `G-05`: 6 Orthogonal Intent Slots Reference Calculus Encoding -/

inductive IntentSlot where
  | ontology | causality | invariance | measurement | boundaryTime | epistemic
  deriving DecidableEq, Repr

def slotBasis : List IntentSlot :=
  [.ontology, .causality, .invariance, .measurement, .boundaryTime, .epistemic]

theorem six_intent_slots_complete : slotBasis.length = 6 := rfl

theorem removing_any_slot_strictly_reduces_basis (s : IntentSlot) :
    (slotBasis.filter (fun x => x != s)).length = 5 := by
  cases s <;> decide

theorem removing_slot_excludes_and_shrinks (s : IntentSlot) :
    (slotBasis.filter (fun x => x != s)).length < slotBasis.length ∧
    s ∉ slotBasis.filter (fun x => x != s) := by
  constructor
  · rw [removing_any_slot_strictly_reduces_basis s, six_intent_slots_complete]; omega
  · intro hMem
    have hCond := (List.mem_filter.mp hMem).2
    cases s <;> simp at hCond

/-! ## `G-06`: Shannon Source-Channel Parity Minimality -/

structure SyntaxMarker where
  hasZeroConditionalEntropy : Bool
  hasErrorDetectionPower : Bool
  deriving DecidableEq, Repr

def shouldKeepMarker (m : SyntaxMarker) : Bool :=
  !m.hasZeroConditionalEntropy || m.hasErrorDetectionPower

theorem shouldKeepMarker_true_iff (m : SyntaxMarker) :
    shouldKeepMarker m = true ↔
      (m.hasZeroConditionalEntropy = false ∨ m.hasErrorDetectionPower = true) := by
  cases m with
  | mk z d => cases z <;> cases d <;> simp [shouldKeepMarker]

theorem filter_length_le {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).length ≤ xs.length := by
  induction xs with
  | nil => simp [List.filter]
  | cons x rest ih =>
    cases hx : p x <;> simp [List.filter, hx] <;> omega

theorem parity_filter_sound (ms : List SyntaxMarker) (m : SyntaxMarker) :
    m ∈ ms.filter shouldKeepMarker ↔
      m ∈ ms ∧ (m.hasZeroConditionalEntropy = false ∨ m.hasErrorDetectionPower = true) := by
  rw [List.mem_filter, shouldKeepMarker_true_iff]

theorem parity_filter_strictly_shrinks_on_mechanical (ms : List SyntaxMarker)
    (hMech : SyntaxMarker.mk true false ∈ ms) :
    (ms.filter shouldKeepMarker).length < ms.length := by
  induction ms with
  | nil => cases hMech
  | cons x xs ih =>
    have hLe := filter_length_le shouldKeepMarker xs
    cases hMech with
    | head => simp [List.filter, shouldKeepMarker]; omega
    | tail _ hTail =>
      have hStrict := ih hTail
      cases hx : shouldKeepMarker x with
      | true => simp only [List.filter_cons, hx, ↓reduceIte, List.length_cons]; omega
      | false => simp only [List.filter_cons, hx, Bool.false_eq_true, ↓reduceIte, List.length_cons]; omega

end Gift56_Complete44LL1AndShannonProof
