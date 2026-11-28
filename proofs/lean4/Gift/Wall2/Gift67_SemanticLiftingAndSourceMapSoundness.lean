-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Abstract bisimulation, sourcemap, and shadow-oracle specification lemmas; concrete Rust lifter/oracle implementations are audited separately.
-- @spec(SPEC-M4)
-- @spec(SPEC-M5)
-- @spec(SPEC-M7)
-- @discipline(DataAndTooling)
-- @axis(GrammarAndTooling)

namespace Gift.Wall2.Gift67

/-! ## 1. Zone A Semantic Lifting Bisimulation -/

def runTrace {S I : Type} (step : S → I → S) : S → List I → S
  | s, []      => s
  | s, i :: is => runTrace step (step s i) is

structure ZoneALifting (SF SG I : Type) where
  foreignStep : SF → I → SF
  giftStep    : SG → I → SG
  liftState   : SF → SG
  step_comm   : ∀ (s : SF) (i : I), liftState (foreignStep s i) = giftStep (liftState s) i

theorem zone_a_single_step_bisim {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (i : I) :
    L.liftState (L.foreignStep s i) = L.giftStep (L.liftState s) i := L.step_comm s i

theorem runTrace_append {S I : Type} (step : S → I → S) (s : S) (t1 t2 : List I) :
    runTrace step s (t1 ++ t2) = runTrace step (runTrace step s t1) t2 := by
  induction t1 generalizing s with
  | nil => rfl
  | cons i rest ih => simp only [runTrace]; exact ih (step s i)

theorem zone_a_trace_bisim {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (trace : List I) :
    L.liftState (runTrace L.foreignStep s trace) = runTrace L.giftStep (L.liftState s) trace := by
  induction trace generalizing s with
  | nil => rfl
  | cons i rest ih => simp only [runTrace]; rw [ih (L.foreignStep s i), L.step_comm s i]

/-! ## 2. `decide()` Hole Conservatism -/

inductive HoleStatus where
  | unresolved | resolved
  deriving DecidableEq, Repr

inductive ModuleItem where
  | verifiedFn (name : String)
  | decideHole (id : Nat) (status : HoleStatus)
  deriving DecidableEq, Repr

inductive CertLevel where
  | verifiedComplete | incompleteWithHoles | rejected
  deriving DecidableEq, Repr

def isUnresolvedHole : ModuleItem → Bool
  | .verifiedFn _             => false
  | .decideHole _ .resolved   => false
  | .decideHole _ .unresolved => true

def holeWeight : ModuleItem → Nat
  | .verifiedFn _             => 0
  | .decideHole _ .resolved   => 0
  | .decideHole _ .unresolved => 1

def unresolvedHoleCount : List ModuleItem → Nat
  | []      => 0
  | x :: xs => holeWeight x + unresolvedHoleCount xs

def HasUnresolvedHole (items : List ModuleItem) : Prop :=
  ∃ x ∈ items, isUnresolvedHole x = true

def certifyModule (items : List ModuleItem) : CertLevel :=
  if unresolvedHoleCount items = 0 then .verifiedComplete else .incompleteWithHoles

abbrev VerifiedComplete (items : List ModuleItem) : Prop :=
  certifyModule items = .verifiedComplete

theorem holeWeight_of_unresolved (x : ModuleItem) (h : isUnresolvedHole x = true) :
    holeWeight x = 1 := by
  cases x with
  | verifiedFn _ => cases h
  | decideHole _ st => cases st with | unresolved => rfl | resolved => cases h

theorem unresolvedHoleCount_pos_of_mem (items : List ModuleItem) (x : ModuleItem)
    (h_mem : x ∈ items) (h_unres : isUnresolvedHole x = true) : unresolvedHoleCount items > 0 := by
  induction items with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [unresolvedHoleCount]
    cases h_mem with
    | head => rw [holeWeight_of_unresolved x h_unres]; omega
    | tail _ h_tl => have h_pos := ih h_tl; omega

theorem decide_hole_prevents_verified_complete (items : List ModuleItem)
    (h_hole : HasUnresolvedHole items) : ¬ VerifiedComplete items := by
  rcases h_hole with ⟨x, h_mem, h_unres⟩
  have h_pos := unresolvedHoleCount_pos_of_mem items x h_mem h_unres
  intro h_cert; unfold VerifiedComplete certifyModule at h_cert
  split at h_cert
  · omega
  · cases h_cert

/-! ## 3. Differential Shadow Oracle Soundness -/

def GloballyEquivalent {I O : Type} (legacy lifted : I → O) : Prop := ∀ x : I, lifted x = legacy x

structure ShadowVerdict (I O : Type) where
  input        : I
  legacyOut    : O
  liftedOut    : O
  staticCaught : Bool

def VerdictFaithful {I O : Type} (legacy lifted : I → O) (v : ShadowVerdict I O) : Prop :=
  v.legacyOut = legacy v.input ∧ v.liftedOut = lifted v.input

def UncaughtMismatch {I O : Type} (v : ShadowVerdict I O) : Prop :=
  v.liftedOut ≠ v.legacyOut ∧ v.staticCaught = false

theorem shadow_oracle_mismatch_refutes_equivalence {I O : Type} (legacy lifted : I → O)
    (corpus : List (ShadowVerdict I O)) (h_faithful : ∀ v ∈ corpus, VerdictFaithful legacy lifted v)
    (h_mismatch : ∃ v ∈ corpus, UncaughtMismatch v) : ¬ GloballyEquivalent legacy lifted := by
  intro h_equiv
  rcases h_mismatch with ⟨v, h_mem, h_neq, _⟩
  rcases h_faithful v h_mem with ⟨h_leg, h_lift⟩
  have h_eq : lifted v.input = legacy v.input := h_equiv v.input
  rw [← h_leg, ← h_lift] at h_eq; exact h_neq h_eq

/-! ## 4. Bidirectional SourceMap Roundtrip -/

structure Span where
  fileId    : Nat
  byteStart : Nat
  byteEnd   : Nat
  deriving DecidableEq, Repr

structure SpanEntry where
  giftSpan : Span
  rustSpan : Span
  deriving DecidableEq, Repr

def lookupRust : List SpanEntry → Span → Option Span
  | [],      _ => none
  | e :: es, g => if e.giftSpan = g then some e.rustSpan else lookupRust es g

def lookupGift : List SpanEntry → Span → Option Span
  | [],      _ => none
  | e :: es, r => if e.rustSpan = r then some e.giftSpan else lookupGift es r

def TableInjective (tbl : List SpanEntry) : Prop :=
  ∀ e1 ∈ tbl, ∀ e2 ∈ tbl,
    (e1.giftSpan = e2.giftSpan → e1.rustSpan = e2.rustSpan) ∧
    (e1.rustSpan = e2.rustSpan → e1.giftSpan = e2.giftSpan)

theorem lookupRust_some_mem (tbl : List SpanEntry) (g r : Span) (h : lookupRust tbl g = some r) :
    ∃ e ∈ tbl, e.giftSpan = g ∧ e.rustSpan = r := by
  induction tbl with
  | nil => cases h
  | cons hd tl ih =>
    simp only [lookupRust] at h; split at h
    · rename_i h_eq; cases h; exact ⟨hd, List.Mem.head tl, h_eq, rfl⟩
    · rcases ih h with ⟨e, h_mem, h_g, h_r⟩; exact ⟨e, List.Mem.tail hd h_mem, h_g, h_r⟩

theorem lookupGift_some_mem (tbl : List SpanEntry) (r g : Span) (h : lookupGift tbl r = some g) :
    ∃ e ∈ tbl, e.giftSpan = g ∧ e.rustSpan = r := by
  induction tbl with
  | nil => cases h
  | cons hd tl ih =>
    simp only [lookupGift] at h; split at h
    · rename_i h_eq; cases h; exact ⟨hd, List.Mem.head tl, rfl, h_eq⟩
    · rcases ih h with ⟨e, h_mem, h_g, h_r⟩; exact ⟨e, List.Mem.tail hd h_mem, h_g, h_r⟩

theorem lookupGift_of_mem_injective (tbl : List SpanEntry) (e : SpanEntry)
    (h_inj : TableInjective tbl) (h_mem : e ∈ tbl) : lookupGift tbl e.rustSpan = some e.giftSpan := by
  induction tbl with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [lookupGift]; split
    · rename_i h_req; rw [(h_inj hd (List.Mem.head tl) e h_mem).2 h_req]
    · rename_i h_rne
      cases h_mem with
      | head => exact absurd rfl h_rne
      | tail _ h_tl => exact ih (fun e1 h1 e2 h2 => h_inj e1 (List.Mem.tail hd h1) e2 (List.Mem.tail hd h2)) h_tl

theorem lookupRust_of_mem_injective (tbl : List SpanEntry) (e : SpanEntry)
    (h_inj : TableInjective tbl) (h_mem : e ∈ tbl) : lookupRust tbl e.giftSpan = some e.rustSpan := by
  induction tbl with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [lookupRust]; split
    · rename_i h_geq; rw [(h_inj hd (List.Mem.head tl) e h_mem).1 h_geq]
    · rename_i h_gne
      cases h_mem with
      | head => exact absurd rfl h_gne
      | tail _ h_tl => exact ih (fun e1 h1 e2 h2 => h_inj e1 (List.Mem.tail hd h1) e2 (List.Mem.tail hd h2)) h_tl

theorem sourcemap_roundtrip_gift_rust_gift (tbl : List SpanEntry) (span r : Span)
    (h_inj : TableInjective tbl) (h_fwd : lookupRust tbl span = some r) :
    lookupGift tbl r = some span := by
  rcases lookupRust_some_mem tbl span r h_fwd with ⟨e, h_mem, h_g, h_r⟩
  rw [← h_r, ← h_g]; exact lookupGift_of_mem_injective tbl e h_inj h_mem

theorem sourcemap_roundtrip_rust_gift_rust (tbl : List SpanEntry) (r span : Span)
    (h_inj : TableInjective tbl) (h_rev : lookupGift tbl r = some span) :
    lookupRust tbl span = some r := by
  rcases lookupGift_some_mem tbl r span h_rev with ⟨e, h_mem, h_g, h_r⟩
  rw [← h_g, ← h_r]; exact lookupRust_of_mem_injective tbl e h_inj h_mem

/-! ## 5. SMT-LIB2 Counterexample Translation Soundness -/

inductive ArithExpr (V : Type) where
  | lit (n : Nat) | var (v : V) | add (e1 e2 : ArithExpr V) | mul (e1 e2 : ArithExpr V)
  deriving DecidableEq, Repr

inductive Pred (V : Type) where
  | tt | ff | eq (e1 e2 : ArithExpr V) | lt (e1 e2 : ArithExpr V)
  | neg (p : Pred V) | conj (p1 p2 : Pred V) | disj (p1 p2 : Pred V)
  deriving DecidableEq, Repr

def evalArith {V : Type} (m : V → Nat) : ArithExpr V → Nat
  | .lit n => n | .var v => m v
  | .add e1 e2 => evalArith m e1 + evalArith m e2
  | .mul e1 e2 => evalArith m e1 * evalArith m e2

def evalPred {V : Type} (m : V → Nat) : Pred V → Bool
  | .tt => true | .ff => false
  | .eq e1 e2 => Nat.beq (evalArith m e1) (evalArith m e2)
  | .lt e1 e2 => Nat.blt (evalArith m e1) (evalArith m e2)
  | .neg p => !(evalPred m p)
  | .conj p1 p2 => evalPred m p1 && evalPred m p2
  | .disj p1 p2 => evalPred m p1 || evalPred m p2

def renameArith {V1 V2 : Type} (f : V1 → V2) : ArithExpr V1 → ArithExpr V2
  | .lit n => .lit n | .var v => .var (f v)
  | .add e1 e2 => .add (renameArith f e1) (renameArith f e2)
  | .mul e1 e2 => .mul (renameArith f e1) (renameArith f e2)

def renamePred {V1 V2 : Type} (f : V1 → V2) : Pred V1 → Pred V2
  | .tt => .tt | .ff => .ff
  | .eq e1 e2 => .eq (renameArith f e1) (renameArith f e2)
  | .lt e1 e2 => .lt (renameArith f e1) (renameArith f e2)
  | .neg p => .neg (renamePred f p)
  | .conj p1 p2 => .conj (renamePred f p1) (renamePred f p2)
  | .disj p1 p2 => .disj (renamePred f p1) (renamePred f p2)

def renameModel {VG VS : Type} (rename : VG → VS) (m : VS → Nat) : VG → Nat := fun v => m (rename v)
def evalGift {VG : Type} (m : VG → Nat) (p : Pred VG) : Bool := evalPred m p
def evalSmt {VS : Type} (m : VS → Nat) (p : Pred VS) : Bool := evalPred m p
def VarRenamingInjective {VG VS : Type} (rename : VG → VS) : Prop :=
  ∀ v1 v2 : VG, rename v1 = rename v2 → v1 = v2

theorem evalArith_rename {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (e : ArithExpr VG) :
    evalArith (renameModel rename m) e = evalArith m (renameArith rename e) := by
  induction e with
  | lit _ => rfl | var _ => rfl
  | add _ _ ih1 ih2 => simp only [evalArith, renameArith, ih1, ih2]
  | mul _ _ ih1 ih2 => simp only [evalArith, renameArith, ih1, ih2]

theorem evalPred_rename {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (p : Pred VG) :
    evalGift (renameModel rename m) p = evalSmt m (renamePred rename p) := by
  induction p with
  | tt => rfl | ff => rfl
  | eq _ _ => simp only [evalGift, evalSmt, evalPred, renamePred, evalArith_rename]
  | lt _ _ => simp only [evalGift, evalSmt, evalPred, renamePred, evalArith_rename]
  | neg _ ih => simp only [evalGift, evalSmt, evalPred, renamePred] at ih ⊢; rw [ih]
  | conj _ _ ih1 ih2 => simp only [evalGift, evalSmt, evalPred, renamePred] at ih1 ih2 ⊢; rw [ih1, ih2]
  | disj _ _ ih1 ih2 => simp only [evalGift, evalSmt, evalPred, renamePred] at ih1 ih2 ⊢; rw [ih1, ih2]

theorem smt_counterexample_falsification_sound {VG VS : Type} (rename : VG → VS) (m : VS → Nat)
    (p : Pred VG) (_h_inj : VarRenamingInjective rename)
    (h_sat_neg : evalSmt m (.neg (renamePred rename p)) = true) :
    evalGift (renameModel rename m) p = false := by
  rw [evalPred_rename rename m p]
  simp only [evalSmt, evalPred] at h_sat_neg ⊢
  cases h : evalPred m (renamePred rename p) with
  | false => rfl
  | true => rw [h] at h_sat_neg; cases h_sat_neg

theorem smt_injective_renaming_no_aliasing {VG VS : Type} [DecidableEq VS]
    (rename : VG → VS) (m : VS → Nat) (v v' : VG) (val : Nat)
    (h_inj : VarRenamingInjective rename) (h_ne : v' ≠ v) :
    renameModel rename (fun s => if s = rename v then val else m s) v' =
      renameModel rename m v' := by
  simp only [renameModel]; split
  · rename_i h_eq; exact absurd (h_inj v' v h_eq) h_ne
  · rfl

/-! ## 6. Master Conjunction Theorem -/

theorem semantic_lifting_and_sourcemap_master :
    (∀ {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (i : I),
      L.liftState (L.foreignStep s i) = L.giftStep (L.liftState s) i) ∧
    (∀ {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (trace : List I),
      L.liftState (runTrace L.foreignStep s trace) = runTrace L.giftStep (L.liftState s) trace) ∧
    (∀ (items : List ModuleItem), HasUnresolvedHole items → ¬ VerifiedComplete items) ∧
    (∀ {I O : Type} (legacy lifted : I → O) (corpus : List (ShadowVerdict I O)),
      (∀ v ∈ corpus, VerdictFaithful legacy lifted v) →
      (∃ v ∈ corpus, UncaughtMismatch v) → ¬ GloballyEquivalent legacy lifted) ∧
    (∀ (tbl : List SpanEntry) (span r : Span),
      TableInjective tbl → lookupRust tbl span = some r → lookupGift tbl r = some span) ∧
    (∀ {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (p : Pred VG),
      VarRenamingInjective rename →
      evalSmt m (.neg (renamePred rename p)) = true →
      evalGift (renameModel rename m) p = false) :=
  ⟨fun L s i => zone_a_single_step_bisim L s i,
   fun L s trace => zone_a_trace_bisim L s trace,
   decide_hole_prevents_verified_complete,
   fun legacy lifted corpus hf hm => shadow_oracle_mismatch_refutes_equivalence legacy lifted corpus hf hm,
   sourcemap_roundtrip_gift_rust_gift,
   fun rename m p hi hs => smt_counterexample_falsification_sound rename m p hi hs⟩

end Gift.Wall2.Gift67
