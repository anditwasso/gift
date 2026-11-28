-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Abstract bisimulation, sourcemap, and shadow-oracle specification lemmas; concrete Rust lifter/oracle implementations are audited separately.
-- @spec(SPEC-M4)
-- @spec(SPEC-M5)
-- @spec(SPEC-M7)
-- @discipline(DataAndTooling)
-- @axis(GrammarAndTooling)

/-!
# Gift67: Semantic Lifting, `decide()` Conservatism, Shadow Oracle, SourceMap, and SMT Counterexample Soundness

Formalizes five core soundness guarantees for legacy-to-Gift semantic lifting
and verification roundtripping:

1. **Zone A Semantic Lifting Bisimulation**
   (`zone_a_single_step_bisim`, `zone_a_trace_bisim`, `zone_a_obs_preservation`, `zone_a_compose_bisim`):
   Lifting a deterministic foreign transition system onto the Gift pure core
   commutes with single-step transitions, arbitrary input traces, observables,
   and lifting composition.
2. **`decide()` Hole Conservatism**
   (`decide_hole_prevents_verified_complete`, `verified_complete_implies_no_unresolved_holes`,
   `decide_hole_conservatism_on_append`):
   Any module containing an unresolved `decide()` hole cannot be certified as
   `VerifiedComplete`, preventing false-positive proof claims on lifted legacy code.
3. **Differential Shadow Oracle Soundness**
   (`shadow_oracle_mismatch_refutes_equivalence`, `shadow_oracle_direct_input_refutation`,
   `globally_equivalent_implies_zero_uncaught_mismatches`):
   If a faithful finite shadow test corpus contains a mismatch without a static
   defect catch, the lifted program is provably non-equivalent to the legacy baseline.
4. **Bidirectional SourceMap Roundtrip**
   (`sourcemap_roundtrip_gift_rust_gift`, `sourcemap_roundtrip_opt`,
   `sourcemap_roundtrip_rust_gift_rust`):
   For an injective `.gift ↔ Rust-0` span table, forward and reverse span lookups
   form exact roundtrip inverses (`lookupGift (lookupRust span) = some span`).
5. **SMT-LIB2 Counterexample Translation Soundness**
   (`evalArith_rename`, `evalPred_rename`, `smt_counterexample_falsification_sound`,
   `smt_injective_renaming_no_aliasing`):
   Mapping a satisfying solver counterexample assignment through an injective
   variable renaming preserves constraint falsification in Gift (`evalGift (renameModel m) p = false`).
-/

namespace Gift.Wall2.Gift67

/-! ## 1. Zone A Semantic Lifting Bisimulation -/

/-- Multi-step execution of a deterministic step function over an input trace. -/
def runTrace {S I : Type} (step : S → I → S) : S → List I → S
  | s, []      => s
  | s, i :: is => runTrace step (step s i) is

/-- A Zone A semantic lifting homomorphism from a deterministic foreign machine
    `(SF, foreignStep)` onto the Gift pure core `(SG, giftStep)`. -/
structure ZoneALifting (SF SG I : Type) where
  foreignStep : SF → I → SF
  giftStep    : SG → I → SG
  liftState   : SF → SG
  step_comm   : ∀ (s : SF) (i : I), liftState (foreignStep s i) = giftStep (liftState s) i

/-- Single-step Zone A semantic lifting bisimulation: lifting commutes with transition. -/
theorem zone_a_single_step_bisim
    {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (i : I) :
    L.liftState (L.foreignStep s i) = L.giftStep (L.liftState s) i :=
  L.step_comm s i

/-- Multi-step trace composition for deterministic state machines. -/
theorem runTrace_append
    {S I : Type} (step : S → I → S) (s : S) (t1 t2 : List I) :
    runTrace step s (t1 ++ t2) = runTrace step (runTrace step s t1) t2 := by
  induction t1 generalizing s with
  | nil => rfl
  | cons i rest ih =>
    simp only [runTrace]
    exact ih (step s i)

/-- Multi-step Zone A semantic lifting bisimulation over arbitrary input traces. -/
theorem zone_a_trace_bisim
    {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (trace : List I) :
    L.liftState (runTrace L.foreignStep s trace) =
      runTrace L.giftStep (L.liftState s) trace := by
  induction trace generalizing s with
  | nil => rfl
  | cons i rest ih =>
    simp only [runTrace]
    rw [ih (L.foreignStep s i), L.step_comm s i]

/-- Observable preservation under Zone A semantic lifting across any input trace. -/
theorem zone_a_obs_preservation
    {SF SG I O : Type} (L : ZoneALifting SF SG I)
    (obsForeign : SF → O) (obsGift : SG → O)
    (h_obs : ∀ s, obsGift (L.liftState s) = obsForeign s)
    (s : SF) (trace : List I) :
    obsGift (runTrace L.giftStep (L.liftState s) trace) =
      obsForeign (runTrace L.foreignStep s trace) := by
  rw [← zone_a_trace_bisim L s trace]
  exact h_obs (runTrace L.foreignStep s trace)

/-- Composing two Zone A semantic liftings yields a valid Zone A lifting. -/
def composeZoneALifting
    {S1 S2 S3 I : Type}
    (L1 : ZoneALifting S1 S2 I)
    (L2 : ZoneALifting S2 S3 I)
    (h_mid : L1.giftStep = L2.foreignStep) :
    ZoneALifting S1 S3 I where
  foreignStep := L1.foreignStep
  giftStep    := L2.giftStep
  liftState   := fun s => L2.liftState (L1.liftState s)
  step_comm   := fun s i => by
    rw [L1.step_comm s i, h_mid, L2.step_comm (L1.liftState s) i]

/-- Composed Zone A liftings preserve single-step bisimulation end-to-end. -/
theorem zone_a_compose_bisim
    {S1 S2 S3 I : Type}
    (L1 : ZoneALifting S1 S2 I)
    (L2 : ZoneALifting S2 S3 I)
    (h_mid : L1.giftStep = L2.foreignStep)
    (s : S1) (i : I) :
    L2.liftState (L1.liftState (L1.foreignStep s i)) =
      L2.giftStep (L2.liftState (L1.liftState s)) i :=
  (composeZoneALifting L1 L2 h_mid).step_comm s i

/-! ## 2. `decide()` Hole Conservatism -/

/-- Resolution status of a `decide()` proof hole in a lifted Gift module. -/
inductive HoleStatus where
  | unresolved
  | resolved
  deriving DecidableEq, Repr

/-- Top-level item inside a lifted Gift module. -/
inductive ModuleItem where
  | verifiedFn (name : String)
  | decideHole (id : Nat) (status : HoleStatus)
  deriving DecidableEq, Repr

/-- Certification level assigned by the Wall 2 verifier. -/
inductive CertLevel where
  | verifiedComplete
  | incompleteWithHoles
  | rejected
  deriving DecidableEq, Repr

/-- Returns `true` iff the module item is an unresolved `decide()` hole. -/
def isUnresolvedHole : ModuleItem → Bool
  | .verifiedFn _             => false
  | .decideHole _ .resolved   => false
  | .decideHole _ .unresolved => true

/-- Numeric weight of a module item toward the unresolved hole count. -/
def holeWeight : ModuleItem → Nat
  | .verifiedFn _             => 0
  | .decideHole _ .resolved   => 0
  | .decideHole _ .unresolved => 1

/-- Total count of unresolved `decide()` holes in a module. -/
def unresolvedHoleCount : List ModuleItem → Nat
  | []      => 0
  | x :: xs => holeWeight x + unresolvedHoleCount xs

/-- A module has an unresolved `decide()` hole iff some item satisfies `isUnresolvedHole`. -/
def HasUnresolvedHole (items : List ModuleItem) : Prop :=
  ∃ x ∈ items, isUnresolvedHole x = true

/-- Wall 2 conservative certification function: certifies `.verifiedComplete` only
    when `unresolvedHoleCount items = 0`. -/
def certifyModule (items : List ModuleItem) : CertLevel :=
  if unresolvedHoleCount items = 0 then
    .verifiedComplete
  else
    .incompleteWithHoles

/-- Predicate asserting that a module is certified `VerifiedComplete`. -/
abbrev VerifiedComplete (items : List ModuleItem) : Prop :=
  certifyModule items = .verifiedComplete

/-- Helper: right-append list membership. -/
theorem mem_append_right_of_mem {α : Type} (xs ys : List α) (x : α) (h : x ∈ ys) :
    x ∈ xs ++ ys := by
  induction xs with
  | nil => exact h
  | cons hd tl ih => exact List.Mem.tail hd ih

/-- An unresolved `decide()` hole contributes weight `1`. -/
theorem holeWeight_of_unresolved (x : ModuleItem) (h : isUnresolvedHole x = true) :
    holeWeight x = 1 := by
  cases x with
  | verifiedFn _ => cases h
  | decideHole _ st =>
    cases st with
    | unresolved => rfl
    | resolved => cases h

/-- Any module containing an unresolved `decide()` hole has strictly positive hole count. -/
theorem unresolvedHoleCount_pos_of_mem
    (items : List ModuleItem) (x : ModuleItem)
    (h_mem : x ∈ items) (h_unres : isUnresolvedHole x = true) :
    unresolvedHoleCount items > 0 := by
  induction items with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [unresolvedHoleCount]
    cases h_mem with
    | head =>
      rw [holeWeight_of_unresolved x h_unres]
      omega
    | tail _ h_tl =>
      have h_pos := ih h_tl
      omega

/-- Unresolved hole count is additive across module concatenation. -/
theorem unresolvedHoleCount_append (a b : List ModuleItem) :
    unresolvedHoleCount (a ++ b) = unresolvedHoleCount a + unresolvedHoleCount b := by
  induction a with
  | nil =>
    simp [unresolvedHoleCount]
  | cons hd tl ih =>
    simp only [List.cons_append, unresolvedHoleCount, ih]
    omega

/-- `decide()` Hole Conservatism: any module containing an unresolved `decide()` hole
    cannot be certified as `VerifiedComplete`. -/
theorem decide_hole_prevents_verified_complete
    (items : List ModuleItem)
    (h_hole : HasUnresolvedHole items) :
    ¬ VerifiedComplete items := by
  rcases h_hole with ⟨x, h_mem, h_unres⟩
  have h_pos : unresolvedHoleCount items > 0 :=
    unresolvedHoleCount_pos_of_mem items x h_mem h_unres
  intro h_cert
  unfold VerifiedComplete certifyModule at h_cert
  split at h_cert
  · omega
  · cases h_cert

/-- Contrapositive: a `VerifiedComplete` module contains zero unresolved `decide()` holes. -/
theorem verified_complete_implies_no_unresolved_holes
    (items : List ModuleItem)
    (h_cert : VerifiedComplete items) :
    ∀ x ∈ items, isUnresolvedHole x = false := by
  intro x h_mem
  cases h_val : isUnresolvedHole x with
  | false => rfl
  | true =>
    exfalso
    exact decide_hole_prevents_verified_complete items ⟨x, h_mem, h_val⟩ h_cert

/-- Concatenating a verified module with any module containing an unresolved `decide()` hole
    cannot be certified as `VerifiedComplete`. -/
theorem decide_hole_conservatism_on_append
    (a b : List ModuleItem)
    (h_hole : HasUnresolvedHole b) :
    ¬ VerifiedComplete (a ++ b) := by
  rcases h_hole with ⟨x, h_mem, h_unres⟩
  exact decide_hole_prevents_verified_complete (a ++ b)
    ⟨x, mem_append_right_of_mem a b x h_mem, h_unres⟩

/-! ## 3. Differential Shadow Oracle Soundness -/

/-- Global behavioral equivalence between a legacy baseline program and a lifted Gift program. -/
def GloballyEquivalent {I O : Type} (legacy lifted : I → O) : Prop :=
  ∀ x : I, lifted x = legacy x

/-- Single differential shadow test verdict comparing legacy and lifted outputs,
    paired with whether static analysis caught a defect on that input. -/
structure ShadowVerdict (I O : Type) where
  input        : I
  legacyOut    : O
  liftedOut    : O
  staticCaught : Bool

/-- A shadow verdict is faithful to `(legacy, lifted)` when its recorded outputs
    match actual program execution. -/
def VerdictFaithful {I O : Type} (legacy lifted : I → O) (v : ShadowVerdict I O) : Prop :=
  v.legacyOut = legacy v.input ∧ v.liftedOut = lifted v.input

/-- An uncaught mismatch: the lifted output disagrees with the legacy baseline
    and static analysis did not catch the defect. -/
def UncaughtMismatch {I O : Type} (v : ShadowVerdict I O) : Prop :=
  v.liftedOut ≠ v.legacyOut ∧ v.staticCaught = false

/-- Differential Shadow Oracle Soundness: if a faithful finite shadow test corpus
    contains an uncaught mismatch, the lifted program is provably non-equivalent
    to the legacy baseline (`¬ GloballyEquivalent`). -/
theorem shadow_oracle_mismatch_refutes_equivalence
    {I O : Type} (legacy lifted : I → O)
    (corpus : List (ShadowVerdict I O))
    (h_faithful : ∀ v ∈ corpus, VerdictFaithful legacy lifted v)
    (h_mismatch : ∃ v ∈ corpus, UncaughtMismatch v) :
    ¬ GloballyEquivalent legacy lifted := by
  intro h_equiv
  rcases h_mismatch with ⟨v, h_mem, h_neq, _⟩
  rcases h_faithful v h_mem with ⟨h_leg, h_lift⟩
  have h_eq : lifted v.input = legacy v.input := h_equiv v.input
  rw [← h_leg, ← h_lift] at h_eq
  exact h_neq h_eq

/-- Direct input-corpus form of Differential Shadow Oracle Soundness. -/
theorem shadow_oracle_direct_input_refutation
    {I O : Type} (legacy lifted : I → O) (staticCatch : I → Bool)
    (inputs : List I)
    (h_witness : ∃ x ∈ inputs, lifted x ≠ legacy x ∧ staticCatch x = false) :
    ¬ GloballyEquivalent legacy lifted := by
  intro h_equiv
  rcases h_witness with ⟨x, _, h_neq, _⟩
  exact h_neq (h_equiv x)

/-- Contrapositive: globally equivalent programs never produce an uncaught mismatch
    on any faithful finite shadow corpus. -/
theorem globally_equivalent_implies_zero_uncaught_mismatches
    {I O : Type} (legacy lifted : I → O)
    (corpus : List (ShadowVerdict I O))
    (h_faithful : ∀ v ∈ corpus, VerdictFaithful legacy lifted v)
    (h_equiv : GloballyEquivalent legacy lifted) :
    ∀ v ∈ corpus, ¬ UncaughtMismatch v := by
  intro v h_mem h_mis
  exact shadow_oracle_mismatch_refutes_equivalence legacy lifted corpus h_faithful ⟨v, h_mem, h_mis⟩ h_equiv

/-! ## 4. Bidirectional SourceMap Roundtrip -/

/-- Source location span in either `.gift` or generated `Rust-0`. -/
structure Span where
  fileId    : Nat
  byteStart : Nat
  byteEnd   : Nat
  deriving DecidableEq, Repr

/-- Bidirectional mapping entry between a `.gift` span and a `Rust-0` span. -/
structure SpanEntry where
  giftSpan : Span
  rustSpan : Span
  deriving DecidableEq, Repr

/-- Forward lookup: map a `.gift` span to its corresponding `Rust-0` span. -/
def lookupRust : List SpanEntry → Span → Option Span
  | [],      _ => none
  | e :: es, g => if e.giftSpan = g then some e.rustSpan else lookupRust es g

/-- Reverse lookup: map a `Rust-0` span back to its originating `.gift` span. -/
def lookupGift : List SpanEntry → Span → Option Span
  | [],      _ => none
  | e :: es, r => if e.rustSpan = r then some e.giftSpan else lookupGift es r

/-- Monadic reverse lookup over an `Option Span` produced by `lookupRust`. -/
def lookupGiftOpt (tbl : List SpanEntry) : Option Span → Option Span
  | none   => none
  | some r => lookupGift tbl r

/-- Injectivity of a `.gift ↔ Rust-0` span table in both directions (no conflicting
    `.gift` keys and no colliding `Rust-0` targets). -/
def TableInjective (tbl : List SpanEntry) : Prop :=
  ∀ e1 ∈ tbl, ∀ e2 ∈ tbl,
    (e1.giftSpan = e2.giftSpan → e1.rustSpan = e2.rustSpan) ∧
    (e1.rustSpan = e2.rustSpan → e1.giftSpan = e2.giftSpan)

/-- Any `some r` returned by `lookupRust` originates from a matching entry in the table. -/
theorem lookupRust_some_mem
    (tbl : List SpanEntry) (g r : Span)
    (h : lookupRust tbl g = some r) :
    ∃ e ∈ tbl, e.giftSpan = g ∧ e.rustSpan = r := by
  induction tbl with
  | nil => cases h
  | cons hd tl ih =>
    simp only [lookupRust] at h
    split at h
    · rename_i h_eq
      cases h
      exact ⟨hd, List.Mem.head tl, h_eq, rfl⟩
    · rcases ih h with ⟨e, h_mem, h_g, h_r⟩
      exact ⟨e, List.Mem.tail hd h_mem, h_g, h_r⟩

/-- Any `some g` returned by `lookupGift` originates from a matching entry in the table. -/
theorem lookupGift_some_mem
    (tbl : List SpanEntry) (r g : Span)
    (h : lookupGift tbl r = some g) :
    ∃ e ∈ tbl, e.giftSpan = g ∧ e.rustSpan = r := by
  induction tbl with
  | nil => cases h
  | cons hd tl ih =>
    simp only [lookupGift] at h
    split at h
    · rename_i h_eq
      cases h
      exact ⟨hd, List.Mem.head tl, rfl, h_eq⟩
    · rcases ih h with ⟨e, h_mem, h_g, h_r⟩
      exact ⟨e, List.Mem.tail hd h_mem, h_g, h_r⟩

/-- In an injective table, `lookupGift` recovers `e.giftSpan` from `e.rustSpan`. -/
theorem lookupGift_of_mem_injective
    (tbl : List SpanEntry) (e : SpanEntry)
    (h_inj : TableInjective tbl) (h_mem : e ∈ tbl) :
    lookupGift tbl e.rustSpan = some e.giftSpan := by
  induction tbl with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [lookupGift]
    split
    · rename_i h_req
      have h_geq : hd.giftSpan = e.giftSpan :=
        (h_inj hd (List.Mem.head tl) e h_mem).2 h_req
      rw [h_geq]
    · rename_i h_rne
      cases h_mem with
      | head =>
        exact absurd rfl h_rne
      | tail _ h_tl =>
        have h_inj_tl : TableInjective tl := by
          intro e1 h1 e2 h2
          exact h_inj e1 (List.Mem.tail hd h1) e2 (List.Mem.tail hd h2)
        exact ih h_inj_tl h_tl

/-- In an injective table, `lookupRust` recovers `e.rustSpan` from `e.giftSpan`. -/
theorem lookupRust_of_mem_injective
    (tbl : List SpanEntry) (e : SpanEntry)
    (h_inj : TableInjective tbl) (h_mem : e ∈ tbl) :
    lookupRust tbl e.giftSpan = some e.rustSpan := by
  induction tbl with
  | nil => cases h_mem
  | cons hd tl ih =>
    simp only [lookupRust]
    split
    · rename_i h_geq
      have h_req : hd.rustSpan = e.rustSpan :=
        (h_inj hd (List.Mem.head tl) e h_mem).1 h_geq
      rw [h_req]
    · rename_i h_gne
      cases h_mem with
      | head =>
        exact absurd rfl h_gne
      | tail _ h_tl =>
        have h_inj_tl : TableInjective tl := by
          intro e1 h1 e2 h2
          exact h_inj e1 (List.Mem.tail hd h1) e2 (List.Mem.tail hd h2)
        exact ih h_inj_tl h_tl

/-- Bidirectional SourceMap Roundtrip (`.gift → Rust-0 → .gift`):
    if `lookupRust tbl span = some r` in an injective table, then `lookupGift tbl r = some span`. -/
theorem sourcemap_roundtrip_gift_rust_gift
    (tbl : List SpanEntry) (span r : Span)
    (h_inj : TableInjective tbl)
    (h_fwd : lookupRust tbl span = some r) :
    lookupGift tbl r = some span := by
  rcases lookupRust_some_mem tbl span r h_fwd with ⟨e, h_mem, h_g, h_r⟩
  rw [← h_r, ← h_g]
  exact lookupGift_of_mem_injective tbl e h_inj h_mem

/-- Option-chained SourceMap roundtrip: for any entry `e` in an injective table,
    `lookupGiftOpt tbl (lookupRust tbl e.giftSpan) = some e.giftSpan`. -/
theorem sourcemap_roundtrip_opt
    (tbl : List SpanEntry) (e : SpanEntry)
    (h_inj : TableInjective tbl) (h_mem : e ∈ tbl) :
    lookupGiftOpt tbl (lookupRust tbl e.giftSpan) = some e.giftSpan := by
  rw [lookupRust_of_mem_injective tbl e h_inj h_mem]
  exact lookupGift_of_mem_injective tbl e h_inj h_mem

/-- Reverse Bidirectional SourceMap Roundtrip (`Rust-0 → .gift → Rust-0`):
    if `lookupGift tbl r = some span` in an injective table, then `lookupRust tbl span = some r`. -/
theorem sourcemap_roundtrip_rust_gift_rust
    (tbl : List SpanEntry) (r span : Span)
    (h_inj : TableInjective tbl)
    (h_rev : lookupGift tbl r = some span) :
    lookupRust tbl span = some r := by
  rcases lookupGift_some_mem tbl r span h_rev with ⟨e, h_mem, h_g, h_r⟩
  rw [← h_g, ← h_r]
  exact lookupRust_of_mem_injective tbl e h_inj h_mem

/-! ## 5. SMT-LIB2 Counterexample Translation Soundness -/

/-- Arithmetic expressions parameterized by variable identifier type `V`. -/
inductive ArithExpr (V : Type) where
  | lit (n : Nat)
  | var (v : V)
  | add (e1 e2 : ArithExpr V)
  | mul (e1 e2 : ArithExpr V)
  deriving DecidableEq, Repr

/-- Constraint predicates parameterized by variable identifier type `V`. -/
inductive Pred (V : Type) where
  | tt
  | ff
  | eq   (e1 e2 : ArithExpr V)
  | lt   (e1 e2 : ArithExpr V)
  | neg  (p : Pred V)
  | conj (p1 p2 : Pred V)
  | disj (p1 p2 : Pred V)
  deriving DecidableEq, Repr

/-- Evaluate an arithmetic expression under assignment `m : V → Nat`. -/
def evalArith {V : Type} (m : V → Nat) : ArithExpr V → Nat
  | .lit n     => n
  | .var v     => m v
  | .add e1 e2 => evalArith m e1 + evalArith m e2
  | .mul e1 e2 => evalArith m e1 * evalArith m e2

/-- Evaluate a constraint predicate under assignment `m : V → Nat`. -/
def evalPred {V : Type} (m : V → Nat) : Pred V → Bool
  | .tt         => true
  | .ff         => false
  | .eq e1 e2   => Nat.beq (evalArith m e1) (evalArith m e2)
  | .lt e1 e2   => Nat.blt (evalArith m e1) (evalArith m e2)
  | .neg p      => !(evalPred m p)
  | .conj p1 p2 => evalPred m p1 && evalPred m p2
  | .disj p1 p2 => evalPred m p1 || evalPred m p2

/-- Rename variables in an arithmetic expression via `f : V1 → V2`. -/
def renameArith {V1 V2 : Type} (f : V1 → V2) : ArithExpr V1 → ArithExpr V2
  | .lit n     => .lit n
  | .var v     => .var (f v)
  | .add e1 e2 => .add (renameArith f e1) (renameArith f e2)
  | .mul e1 e2 => .mul (renameArith f e1) (renameArith f e2)

/-- Rename variables in a constraint predicate via `f : V1 → V2`. -/
def renamePred {V1 V2 : Type} (f : V1 → V2) : Pred V1 → Pred V2
  | .tt         => .tt
  | .ff         => .ff
  | .eq e1 e2   => .eq (renameArith f e1) (renameArith f e2)
  | .lt e1 e2   => .lt (renameArith f e1) (renameArith f e2)
  | .neg p      => .neg (renamePred f p)
  | .conj p1 p2 => .conj (renamePred f p1) (renamePred f p2)
  | .disj p1 p2 => .disj (renamePred f p1) (renamePred f p2)

/-- Pull back an SMT-LIB2 solver model `m : VS → Nat` to Gift variables `VG → Nat`
    along variable renaming `rename : VG → VS`. -/
def renameModel {VG VS : Type} (rename : VG → VS) (m : VS → Nat) : VG → Nat :=
  fun v => m (rename v)

/-- Gift-side constraint evaluator. -/
def evalGift {VG : Type} (m : VG → Nat) (p : Pred VG) : Bool :=
  evalPred m p

/-- SMT-LIB2-side constraint evaluator. -/
def evalSmt {VS : Type} (m : VS → Nat) (p : Pred VS) : Bool :=
  evalPred m p

/-- Injectivity of a variable renaming `rename : VG → VS` from Gift to SMT-LIB2 symbols. -/
def VarRenamingInjective {VG VS : Type} (rename : VG → VS) : Prop :=
  ∀ v1 v2 : VG, rename v1 = rename v2 → v1 = v2

/-- Arithmetic evaluation commutes with variable renaming and model pullback. -/
theorem evalArith_rename
    {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (e : ArithExpr VG) :
    evalArith (renameModel rename m) e = evalArith m (renameArith rename e) := by
  induction e with
  | lit _ => rfl
  | var _ => rfl
  | add _ _ ih1 ih2 =>
    simp only [evalArith, renameArith, ih1, ih2]
  | mul _ _ ih1 ih2 =>
    simp only [evalArith, renameArith, ih1, ih2]

/-- Predicate evaluation commutes with variable renaming and model pullback. -/
theorem evalPred_rename
    {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (p : Pred VG) :
    evalGift (renameModel rename m) p = evalSmt m (renamePred rename p) := by
  induction p with
  | tt => rfl
  | ff => rfl
  | eq _ _ =>
    simp only [evalGift, evalSmt, evalPred, renamePred, evalArith_rename]
  | lt _ _ =>
    simp only [evalGift, evalSmt, evalPred, renamePred, evalArith_rename]
  | neg _ ih =>
    simp only [evalGift, evalSmt, evalPred, renamePred] at ih ⊢
    rw [ih]
  | conj _ _ ih1 ih2 =>
    simp only [evalGift, evalSmt, evalPred, renamePred] at ih1 ih2 ⊢
    rw [ih1, ih2]
  | disj _ _ ih1 ih2 =>
    simp only [evalGift, evalSmt, evalPred, renamePred] at ih1 ih2 ⊢
    rw [ih1, ih2]

/-- SMT-LIB2 Counterexample Translation Soundness: mapping a satisfying solver assignment
    for the negated encoded constraint through an injective variable renaming preserves
    constraint falsification in Gift (`evalGift (renameModel rename m) p = false`). -/
theorem smt_counterexample_falsification_sound
    {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (p : Pred VG)
    (_h_inj : VarRenamingInjective rename)
    (h_sat_neg : evalSmt m (.neg (renamePred rename p)) = true) :
    evalGift (renameModel rename m) p = false := by
  rw [evalPred_rename rename m p]
  simp only [evalSmt, evalPred] at h_sat_neg ⊢
  cases h : evalPred m (renamePred rename p) with
  | false => rfl
  | true =>
    rw [h] at h_sat_neg
    cases h_sat_neg

/-- Under an injective variable renaming, updating a single SMT-LIB2 symbol `rename v`
    never aliases or corrupts the translated value of any distinct Gift variable `v' ≠ v`. -/
theorem smt_injective_renaming_no_aliasing
    {VG VS : Type} [DecidableEq VS]
    (rename : VG → VS) (m : VS → Nat) (v v' : VG) (val : Nat)
    (h_inj : VarRenamingInjective rename)
    (h_ne : v' ≠ v) :
    renameModel rename (fun s => if s = rename v then val else m s) v' =
      renameModel rename m v' := by
  simp only [renameModel]
  split
  · rename_i h_eq
    exact absurd (h_inj v' v h_eq) h_ne
  · rfl

/-! ## 6. Master Conjunction Theorem -/

/-- Master conjunction unifying all five Wave World-Apex Track 9 soundness guarantees:
    1. Zone A Semantic Lifting Bisimulation (single-step and multi-step traces),
    2. `decide()` Hole Conservatism,
    3. Differential Shadow Oracle Soundness,
    4. Bidirectional `.gift ↔ Rust-0` SourceMap Roundtrip,
    5. SMT-LIB2 Counterexample Translation Soundness. -/
theorem semantic_lifting_and_sourcemap_master :
    (∀ {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (i : I),
      L.liftState (L.foreignStep s i) = L.giftStep (L.liftState s) i) ∧
    (∀ {SF SG I : Type} (L : ZoneALifting SF SG I) (s : SF) (trace : List I),
      L.liftState (runTrace L.foreignStep s trace) =
        runTrace L.giftStep (L.liftState s) trace) ∧
    (∀ (items : List ModuleItem),
      HasUnresolvedHole items → ¬ VerifiedComplete items) ∧
    (∀ {I O : Type} (legacy lifted : I → O) (corpus : List (ShadowVerdict I O)),
      (∀ v ∈ corpus, VerdictFaithful legacy lifted v) →
      (∃ v ∈ corpus, UncaughtMismatch v) →
      ¬ GloballyEquivalent legacy lifted) ∧
    (∀ (tbl : List SpanEntry) (span r : Span),
      TableInjective tbl → lookupRust tbl span = some r →
      lookupGift tbl r = some span) ∧
    (∀ {VG VS : Type} (rename : VG → VS) (m : VS → Nat) (p : Pred VG),
      VarRenamingInjective rename →
      evalSmt m (.neg (renamePred rename p)) = true →
      evalGift (renameModel rename m) p = false) :=
  ⟨fun L s i => zone_a_single_step_bisim L s i,
   fun L s trace => zone_a_trace_bisim L s trace,
   decide_hole_prevents_verified_complete,
   fun legacy lifted corpus hf hm =>
     shadow_oracle_mismatch_refutes_equivalence legacy lifted corpus hf hm,
   sourcemap_roundtrip_gift_rust_gift,
   fun rename m p hi hs =>
     smt_counterexample_falsification_sound rename m p hi hs⟩

end Gift.Wall2.Gift67
