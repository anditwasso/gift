-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(TypeAndEffectSoundness)

import Gift.Core.Gift41_HaltingRiceDiagonalizationLaw1
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift61: Hop-2 Static Semantics Full Chain (G-05..G-08) & Universal Pareto Optimality -/

namespace Gift.Hop2

/-! ## Section 1: G-05 — Closed Nominal Protocols & RFC-2451 Crate-Ownership Anchor -/

inductive Protocol where
  | eq | ord | hash | codec | add
  deriving DecidableEq, Repr

theorem protocol_closed (p : Protocol) :
    p = .eq ∨ p = .ord ∨ p = .hash ∨ p = .codec ∨ p = .add := by
  cases p with
  | eq    => exact Or.inl rfl
  | ord   => exact Or.inr (Or.inl rfl)
  | hash  => exact Or.inr (Or.inr (Or.inl rfl))
  | codec => exact Or.inr (Or.inr (Or.inr (Or.inl rfl)))
  | add   => exact Or.inr (Or.inr (Or.inr (Or.inr rfl)))

abbrev CrateId := Nat
abbrev TypeId := Nat
abbrev WitnessId := Nat

structure NominalType where
  crate : CrateId
  tid   : TypeId
  deriving DecidableEq, Repr

structure ProtocolImpl where
  proto         : Protocol
  target        : NominalType
  definingCrate : CrateId
  witness       : WitnessId
  deriving DecidableEq, Repr

def satisfiesOrphanAnchor (impl : ProtocolImpl) : Prop :=
  impl.definingCrate = impl.target.crate

structure CoherentRegistry (reg : List ProtocolImpl) : Prop where
  anchor_ok : ∀ impl : ProtocolImpl, impl ∈ reg → satisfiesOrphanAnchor impl
  local_unique :
    ∀ i1 i2 : ProtocolImpl,
      i1 ∈ reg → i2 ∈ reg →
      i1.proto = i2.proto → i1.target = i2.target →
      i1.definingCrate = i2.definingCrate → i1.witness = i2.witness

theorem coherent_tail {hd : ProtocolImpl} {tl : List ProtocolImpl}
    (hcoh : CoherentRegistry (hd :: tl)) : CoherentRegistry tl where
  anchor_ok := fun impl hmem => hcoh.anchor_ok impl (List.Mem.tail hd hmem)
  local_unique := fun i1 i2 h1 h2 hp ht hc =>
    hcoh.local_unique i1 i2 (List.Mem.tail hd h1) (List.Mem.tail hd h2) hp ht hc

theorem coherent_witness_unique {reg : List ProtocolImpl}
    (hcoh : CoherentRegistry reg) {i1 i2 : ProtocolImpl}
    (h1 : i1 ∈ reg) (h2 : i2 ∈ reg)
    (hp : i1.proto = i2.proto) (ht : i1.target = i2.target) :
    i1.witness = i2.witness := by
  have ha1 : i1.definingCrate = i1.target.crate := hcoh.anchor_ok i1 h1
  have ha2 : i2.definingCrate = i2.target.crate := hcoh.anchor_ok i2 h2
  have hc : i1.definingCrate = i2.definingCrate := by rw [ha1, ha2, ht]
  exact hcoh.local_unique i1 i2 h1 h2 hp ht hc

def lookupWitness : List ProtocolImpl → Protocol → NominalType → Option WitnessId
  | [], _, _ => none
  | hd :: tl, p, t =>
    match decEq hd.proto p with
    | isTrue _ =>
      match decEq hd.target t with
      | isTrue _ => some hd.witness
      | isFalse _ => lookupWitness tl p t
    | isFalse _ => lookupWitness tl p t

theorem lookupWitness_sound
    (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (w : WitnessId) :
    lookupWitness reg p t = some w →
    ∃ impl : ProtocolImpl,
      impl ∈ reg ∧ impl.proto = p ∧ impl.target = t ∧ impl.witness = w := by
  induction reg with
  | nil => intro h; cases h
  | cons hd tl ih =>
    dsimp [lookupWitness]
    cases decEq hd.proto p with
    | isTrue hp =>
      cases decEq hd.target t with
      | isTrue ht => intro h; cases h; exact ⟨hd, List.Mem.head tl, hp, ht, rfl⟩
      | isFalse _ =>
        intro h; rcases ih h with ⟨impl, hmem, hmp, hmt, hmw⟩
        exact ⟨impl, List.Mem.tail hd hmem, hmp, hmt, hmw⟩
    | isFalse _ =>
      intro h; rcases ih h with ⟨impl, hmem, hmp, hmt, hmw⟩
      exact ⟨impl, List.Mem.tail hd hmem, hmp, hmt, hmw⟩

theorem lookupWitness_canonical
    (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (impl : ProtocolImpl) :
    CoherentRegistry reg → impl ∈ reg → impl.proto = p → impl.target = t →
    lookupWitness reg p t = some impl.witness := by
  induction reg with
  | nil => intro _ hmem _ _; cases hmem
  | cons hd tl ih =>
    intro hcoh hmem hmp hmt
    dsimp [lookupWitness]
    cases decEq hd.proto p with
    | isTrue hp =>
      cases decEq hd.target t with
      | isTrue ht =>
        have hweq : hd.witness = impl.witness :=
          coherent_witness_unique hcoh (List.Mem.head tl) hmem (Eq.trans hp hmp.symm) (Eq.trans ht hmt.symm)
        exact congrArg some hweq
      | isFalse hnt =>
        cases hmem with
        | head => exact absurd hmt hnt
        | tail _ htl => exact ih (coherent_tail hcoh) htl hmp hmt
    | isFalse hnp =>
      cases hmem with
      | head => exact absurd hmp hnp
      | tail _ htl => exact ih (coherent_tail hcoh) htl hmp hmt

/-- G-05 Main Export: Closed nominal protocols + RFC-2451 crate-ownership anchor uniqueness. -/
theorem hop2_g05_nominal_unique :
    (∀ p : Protocol, p = .eq ∨ p = .ord ∨ p = .hash ∨ p = .codec ∨ p = .add) ∧
    (∀ (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (i1 i2 : ProtocolImpl),
      CoherentRegistry reg →
      i1 ∈ reg → i2 ∈ reg →
      i1.proto = p → i2.proto = p →
      i1.target = t → i2.target = t →
      i1.definingCrate = t.crate ∧ i2.definingCrate = t.crate ∧ i1.witness = i2.witness) ∧
    (∀ (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (impl : ProtocolImpl),
      CoherentRegistry reg →
      impl ∈ reg →
      impl.proto = p →
      impl.target = t →
      lookupWitness reg p t = some impl.witness) := by
  refine ⟨protocol_closed, ?_, ?_⟩
  · intro reg p t i1 i2 hcoh h1 h2 hp1 hp2 ht1 ht2
    have ha1 : i1.definingCrate = t.crate := by rw [hcoh.anchor_ok i1 h1, ht1]
    have ha2 : i2.definingCrate = t.crate := by rw [hcoh.anchor_ok i2 h2, ht2]
    exact ⟨ha1, ha2, coherent_witness_unique hcoh h1 h2 (Eq.trans hp1 hp2.symm) (Eq.trans ht1 ht2.symm)⟩
  · intro reg p t impl hcoh hmem hmp hmt
    exact lookupWitness_canonical reg p t impl hcoh hmem hmp hmt

/-! ## Section 2: G-06 — 4-Tier Evidence Lattice & `Qual<T, C, I>` Non-Interference -/

inductive Evidence where
  | draft | guarded | dst | proven
  deriving DecidableEq, Repr

def evRank : Evidence → Nat
  | .draft => 0 | .guarded => 1 | .dst => 2 | .proven => 3

def evLe (a b : Evidence) : Prop := evRank a ≤ evRank b
def evMeet (a b : Evidence) : Evidence := if evRank a ≤ evRank b then a else b

theorem evMeet_comm (a b : Evidence) : evMeet a b = evMeet b a := by cases a <;> cases b <;> rfl
theorem evMeet_anti_vacuity : evMeet .draft .proven = .draft := rfl
theorem evMeet_draft_left (e : Evidence) : evMeet .draft e = .draft := by cases e <;> rfl
theorem evMeet_draft_right (e : Evidence) : evMeet e .draft = .draft := by cases e <;> rfl
theorem evRank_evMeet (a b : Evidence) : evRank (evMeet a b) = min (evRank a) (evRank b) := by
  cases a <;> cases b <;> rfl

theorem evMeet_le_left (a b : Evidence) : evLe (evMeet a b) a := by
  dsimp [evLe]; rw [evRank_evMeet]; omega

theorem evMeet_le_right (a b : Evidence) : evLe (evMeet a b) b := by
  dsimp [evLe]; rw [evRank_evMeet]; omega

theorem evMeet_monotone (a1 a2 b1 b2 : Evidence) (ha : evLe a1 a2) (hb : evLe b1 b2) :
    evLe (evMeet a1 b1) (evMeet a2 b2) := by
  dsimp [evLe] at ha hb ⊢; rw [evRank_evMeet, evRank_evMeet]; omega

inductive Conf where
  | pub | secret
  deriving DecidableEq, Repr

inductive Integ where
  | trusted | untrusted
  deriving DecidableEq, Repr

structure SecQual where
  conf  : Conf
  integ : Integ
  deriving DecidableEq, Repr

structure Qual (α : Type) where
  val  : α
  qual : SecQual
  deriving DecidableEq, Repr

def confJoin : Conf → Conf → Conf
  | .secret, _ => .secret
  | _, .secret => .secret
  | .pub, .pub => .pub

def integJoin : Integ → Integ → Integ
  | .untrusted, _      => .untrusted
  | _, .untrusted      => .untrusted
  | .trusted, .trusted => .trusted

def qualJoin (a b : SecQual) : SecQual :=
  { conf := confJoin a.conf b.conf, integ := integJoin a.integ b.integ }

def confFlows : Conf → Conf → Bool
  | .secret, .pub => false
  | _, _          => true

def integFlows : Integ → Integ → Bool
  | .untrusted, .trusted => false
  | _, _                 => true

def qualFlows (src dst : SecQual) : Bool :=
  confFlows src.conf dst.conf && integFlows src.integ dst.integ

def obsPublic {α : Type} (q : Qual α) : Option α :=
  match q.qual.conf with | .pub => some q.val | .secret => none

def obsTrusted {α : Type} (q : Qual α) : Option α :=
  match q.qual.integ with | .trusted => some q.val | .untrusted => none

def qualCombine {α β γ : Type} (f : α → β → γ) (x : Qual α) (y : Qual β) : Qual γ :=
  { val := f x.val y.val, qual := qualJoin x.qual y.qual }

/-- Confidentiality non-interference under `qualCombine`. -/
theorem qual_conf_noninterference {α β γ : Type}
    (f : α → β → γ) (s1 s2 : α) (pub : Qual β) (i1 i2 : Integ) :
    obsPublic (qualCombine f (Qual.mk s1 { conf := .secret, integ := i1 }) pub) =
    obsPublic (qualCombine f (Qual.mk s2 { conf := .secret, integ := i2 }) pub) := by
  cases pub with | mk _ pq => cases pq with | mk pc _ => cases pc <;> rfl

/-- Integrity non-interference under `qualCombine`. -/
theorem qual_integ_noninterference {α β γ : Type}
    (f : α → β → γ) (u : α) (tr : Qual β) (c : Conf) :
    obsTrusted (qualCombine f (Qual.mk u { conf := c, integ := .untrusted }) tr) = none := by
  cases tr with | mk _ tq => cases tq with | mk _ ti => cases ti <;> rfl

/-- G-06 Main Export: Evidence Lattice anti-vacuity/GLB laws and `Qual<T, C, I>` non-interference. -/
theorem hop2_g06_soundness :
    (evMeet .draft .proven = .draft) ∧
    (∀ e : Evidence, evMeet .draft e = .draft ∧ evMeet e .draft = .draft) ∧
    (∀ a b : Evidence, evMeet a b = evMeet b a ∧ evLe (evMeet a b) a ∧ evLe (evMeet a b) b) ∧
    (∀ i1 i2 : Integ,
      qualFlows { conf := .secret, integ := i1 } { conf := .pub, integ := i2 } = false) ∧
    (∀ c1 c2 : Conf,
      qualFlows { conf := c1, integ := .untrusted } { conf := c2, integ := .trusted } = false) ∧
    (∀ (α : Type) (s1 s2 : α) (i1 i2 : Integ),
      obsPublic (Qual.mk s1 { conf := .secret, integ := i1 }) =
      obsPublic (Qual.mk s2 { conf := .secret, integ := i2 })) := by
  refine ⟨evMeet_anti_vacuity, ?_, ?_, ?_, ?_, fun _ _ _ _ _ => rfl⟩
  · intro e; exact ⟨evMeet_draft_left e, evMeet_draft_right e⟩
  · intro a b; exact ⟨evMeet_comm a b, evMeet_le_left a b, evMeet_le_right a b⟩
  · intro i1 i2; cases i1 <;> cases i2 <;> rfl
  · intro c1 c2; cases c1 <;> cases c2 <;> rfl

/-! ## Section 3: G-07 — Two-Phase Verification Decision Procedure & Honest `HB-01` Boundary -/

inductive Ty where
  | tInt
  | tBool
  | tArrow (dom cod : Ty)
  deriving DecidableEq, Repr

inductive Expr where
  | eInt (n : Int)
  | eBool (b : Bool)
  | eVar (idx : Nat)
  | eAdd (e1 e2 : Expr)
  | eEq (e1 e2 : Expr)
  | eIf (c t e : Expr)
  | eLam (argTy : Ty) (body : Expr)
  | eApp (fn arg : Expr)
  deriving DecidableEq, Repr

def lookupEnv : List Ty → Nat → Option Ty
  | [], _          => none
  | t :: _, 0      => some t
  | _ :: rest, n+1 => lookupEnv rest n

def phase1Check : List Ty → Expr → Option Ty
  | _, .eInt _ => some .tInt
  | _, .eBool _ => some .tBool
  | env, .eVar idx => lookupEnv env idx
  | env, .eAdd e1 e2 =>
    match phase1Check env e1, phase1Check env e2 with
    | some .tInt, some .tInt => some .tInt
    | _, _ => none
  | env, .eEq e1 e2 =>
    match phase1Check env e1, phase1Check env e2 with
    | some t1, some t2 =>
      match decEq t1 t2 with | isTrue _ => some .tBool | isFalse _ => none
    | _, _ => none
  | env, .eIf c t e =>
    match phase1Check env c, phase1Check env t, phase1Check env e with
    | some .tBool, some tt, some te =>
      match decEq tt te with | isTrue _ => some tt | isFalse _ => none
    | _, _, _ => none
  | env, .eLam argTy body =>
    match phase1Check (argTy :: env) body with
    | some retTy => some (.tArrow argTy retTy)
    | none => none
  | env, .eApp fn arg =>
    match phase1Check env fn, phase1Check env arg with
    | some (.tArrow dom cod), some argTy =>
      match decEq dom argTy with | isTrue _ => some cod | isFalse _ => none
    | _, _ => none

inductive Phase1Result where
  | wellTyped (ty : Ty)
  | typeError
  deriving DecidableEq, Repr

def runPhase1HM (env : List Ty) (e : Expr) : Phase1Result :=
  match phase1Check env e with | some t => .wellTyped t | none => .typeError

theorem phase1HM_decidable_total (env : List Ty) (e : Expr) :
    (∃ t : Ty, runPhase1HM env e = .wellTyped t) ∨ runPhase1HM env e = .typeError := by
  dsimp [runPhase1HM]
  cases phase1Check env e with
  | some t => exact Or.inl ⟨t, rfl⟩
  | none   => exact Or.inr rfl

inductive LogicFragment where
  | interval | qfIdl | qfLia | qfNia
  deriving DecidableEq, Repr

inductive Obligation where
  | linearBound (lo x hi : Int)
  | diffBound (x y c : Int)
  | linearEq (a b c : Int)
  | nonLinearNia (x y z : Int)
  deriving DecidableEq, Repr

def classifyFragment : Obligation → LogicFragment
  | .linearBound _ _ _  => .interval
  | .diffBound _ _ _    => .qfIdl
  | .linearEq _ _ _     => .qfLia
  | .nonLinearNia _ _ _ => .qfNia

def obligationHolds : Obligation → Prop
  | .linearBound lo x hi  => lo ≤ x ∧ x ≤ hi
  | .diffBound x y c      => x - y ≤ c
  | .linearEq a b c       => a + b = c
  | .nonLinearNia x y z   => x * y = z

inductive Phase2Verdict where
  | proven | refuted | unknownHB01
  deriving DecidableEq, Repr

def runPhase2 : Obligation → Phase2Verdict
  | .linearBound lo x hi => if lo ≤ x ∧ x ≤ hi then .proven else .refuted
  | .diffBound x y c     => if x - y ≤ c then .proven else .refuted
  | .linearEq a b c      => if a + b = c then .proven else .refuted
  | .nonLinearNia _ _ _  => .unknownHB01

theorem runPhase2_sound (ob : Obligation) :
    runPhase2 ob = .proven → obligationHolds ob := by
  cases ob with
  | linearBound lo x hi => dsimp [runPhase2, obligationHolds]; by_cases h : lo ≤ x ∧ x ≤ hi <;> simp [h]
  | diffBound x y c     => dsimp [runPhase2, obligationHolds]; by_cases h : x - y ≤ c <;> simp [h]
  | linearEq a b c      => dsimp [runPhase2, obligationHolds]; by_cases h : a + b = c <;> simp [h]
  | nonLinearNia _ _ _  => intro h; cases h

theorem runPhase2_refuted_sound (ob : Obligation) :
    runPhase2 ob = .refuted → ¬ obligationHolds ob := by
  cases ob with
  | linearBound lo x hi => dsimp [runPhase2, obligationHolds]; by_cases h : lo ≤ x ∧ x ≤ hi <;> simp [h]
  | diffBound x y c     => dsimp [runPhase2, obligationHolds]; by_cases h : x - y ≤ c <;> simp [h]
  | linearEq a b c      => dsimp [runPhase2, obligationHolds]; by_cases h : a + b = c <;> simp [h]
  | nonLinearNia _ _ _  => intro h; cases h

theorem runPhase2_linear_decidable (ob : Obligation)
    (hlin : classifyFragment ob ≠ .qfNia) :
    runPhase2 ob = .proven ∨ runPhase2 ob = .refuted := by
  cases ob with
  | linearBound lo x hi => dsimp [runPhase2]; by_cases h : lo ≤ x ∧ x ≤ hi <;> simp [h]
  | diffBound x y c     => dsimp [runPhase2]; by_cases h : x - y ≤ c <;> simp [h]
  | linearEq a b c      => dsimp [runPhase2]; by_cases h : a + b = c <;> simp [h]
  | nonLinearNia _ _ _  => exact absurd rfl hlin

theorem runPhase2_qfNia_honest_hb01 (x y z : Int) :
    runPhase2 (.nonLinearNia x y z) = .unknownHB01 ∧
    runPhase2 (.nonLinearNia x y z) ≠ .proven :=
  ⟨rfl, fun h => by cases h⟩

inductive TwoPhaseVerdict where
  | phase1TypeError
  | phase2Proven (ty : Ty)
  | phase2Refuted (ty : Ty)
  | phase2UnknownHB01 (ty : Ty)
  deriving DecidableEq, Repr

def runTwoPhase (env : List Ty) (e : Expr) (ob : Obligation) : TwoPhaseVerdict :=
  match runPhase1HM env e with
  | .typeError => .phase1TypeError
  | .wellTyped ty =>
    match runPhase2 ob with
    | .proven      => .phase2Proven ty
    | .refuted     => .phase2Refuted ty
    | .unknownHB01 => .phase2UnknownHB01 ty

theorem runTwoPhase_no_false_accept (env : List Ty) (e : Expr) (ob : Obligation) (ty : Ty) :
    runTwoPhase env e ob = .phase2Proven ty →
    runPhase1HM env e = .wellTyped ty ∧ obligationHolds ob := by
  dsimp [runTwoPhase]
  cases runPhase1HM env e with
  | typeError => intro h; cases h
  | wellTyped _ =>
    cases hp2 : runPhase2 ob with
    | proven => intro h; cases h; exact ⟨rfl, runPhase2_sound ob hp2⟩
    | refuted => intro h; cases h
    | unknownHB01 => intro h; cases h

/-- G-07 Main Export: Two-phase verification decision procedure & honest `HB-01` boundary. -/
theorem hop2_g07_decidable_boundary :
    (∀ (env : List Ty) (e : Expr),
      (∃ t : Ty, runPhase1HM env e = .wellTyped t) ∨ runPhase1HM env e = .typeError) ∧
    (∀ ob : Obligation, runPhase2 ob = .proven → obligationHolds ob) ∧
    (∀ ob : Obligation, classifyFragment ob ≠ .qfNia →
      runPhase2 ob = .proven ∨ runPhase2 ob = .refuted) ∧
    (∀ x y z : Int,
      runPhase2 (.nonLinearNia x y z) = .unknownHB01 ∧
      runPhase2 (.nonLinearNia x y z) ≠ .proven) :=
  ⟨phase1HM_decidable_total, runPhase2_sound, runPhase2_linear_decidable, runPhase2_qfNia_honest_hb01⟩

/-! ## Section 4: G-08 — Universal Infinite-Space Hop-2 Pareto Optimality (Law #1) -/

structure StaticLanguageDesign where
  turingComplete       : Bool
  soundZeroFalseAccept : Bool
  decidableTotalCheck  : Bool
  zeroMechanicalTax    : Bool
  zeroIntentAnnotation : Bool
  deriving DecidableEq, Repr

def GiftSelectiveControl : StaticLanguageDesign :=
  { turingComplete := true, soundZeroFalseAccept := true,
    decidableTotalCheck := true, zeroMechanicalTax := true,
    zeroIntentAnnotation := false }

def RealizesStaticVerifier (L : StaticLanguageDesign) : Prop :=
  ∀ (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop),
    Gift41.NonTrivial M Safe →
    L.turingComplete = true → L.soundZeroFalseAccept = true → L.decidableTotalCheck = true →
    ∃ v3 : Gift41.Prog → Gift41.Verdict,
      Gift41.SoundVerdict3 M Safe v3 ∧
      (L.zeroIntentAnnotation = true → ∀ p : Gift41.Prog, v3 p ≠ .unknown)

def FeasibleHop2 (L : StaticLanguageDesign) : Prop := RealizesStaticVerifier L
def Hop2FeasibleUniverse : StaticLanguageDesign → Prop := FeasibleHop2

def boolScore : Bool → Nat | false => 0 | true => 1

def hop2ObjectiveVec (L : StaticLanguageDesign) (i : Fin 5) : Nat :=
  match i.val with
  | 0 => boolScore L.turingComplete
  | 1 => boolScore L.soundZeroFalseAccept
  | 2 => boolScore L.decidableTotalCheck
  | 3 => boolScore L.zeroMechanicalTax
  | _ => boolScore L.zeroIntentAnnotation

def WeaklyDominates (a b : StaticLanguageDesign) : Prop :=
  boolScore b.turingComplete       ≤ boolScore a.turingComplete ∧
  boolScore b.soundZeroFalseAccept ≤ boolScore a.soundZeroFalseAccept ∧
  boolScore b.decidableTotalCheck  ≤ boolScore a.decidableTotalCheck ∧
  boolScore b.zeroMechanicalTax    ≤ boolScore a.zeroMechanicalTax ∧
  boolScore b.zeroIntentAnnotation ≤ boolScore a.zeroIntentAnnotation

def StrictlyDominates (a b : StaticLanguageDesign) : Prop :=
  WeaklyDominates a b ∧
  (boolScore b.turingComplete       < boolScore a.turingComplete ∨
   boolScore b.soundZeroFalseAccept < boolScore a.soundZeroFalseAccept ∨
   boolScore b.decidableTotalCheck  < boolScore a.decidableTotalCheck ∨
   boolScore b.zeroMechanicalTax    < boolScore a.zeroMechanicalTax ∨
   boolScore b.zeroIntentAnnotation < boolScore a.zeroIntentAnnotation)

theorem strictlyDominates_iff_paretoDominates (a b : StaticLanguageDesign) :
    StrictlyDominates a b ↔
    Gift.Pareto.ParetoDominates (hop2ObjectiveVec a) (hop2ObjectiveVec b) := by
  constructor
  · intro ⟨⟨h0, h1, h2, h3, h4⟩, hStrict⟩
    refine ⟨?_, ?_⟩
    · intro ⟨v, hv⟩
      match v, hv with
      | 0, _     => exact h0
      | 1, _     => exact h1
      | 2, _     => exact h2
      | 3, _     => exact h3
      | 4, _     => exact h4
      | n + 5, h => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 5 n))
    · rcases hStrict with h | h | h | h | h
      · refine ⟨⟨0, by decide⟩, ?_⟩; dsimp [hop2ObjectiveVec]; exact h
      · refine ⟨⟨1, by decide⟩, ?_⟩; dsimp [hop2ObjectiveVec]; exact h
      · refine ⟨⟨2, by decide⟩, ?_⟩; dsimp [hop2ObjectiveVec]; exact h
      · refine ⟨⟨3, by decide⟩, ?_⟩; dsimp [hop2ObjectiveVec]; exact h
      · refine ⟨⟨4, by decide⟩, ?_⟩; dsimp [hop2ObjectiveVec]; exact h
  · intro ⟨hle, j, hj⟩
    have h0 : boolScore b.turingComplete ≤ boolScore a.turingComplete := by simpa [hop2ObjectiveVec] using hle ⟨0, by decide⟩
    have h1 : boolScore b.soundZeroFalseAccept ≤ boolScore a.soundZeroFalseAccept := by simpa [hop2ObjectiveVec] using hle ⟨1, by decide⟩
    have h2 : boolScore b.decidableTotalCheck ≤ boolScore a.decidableTotalCheck := by simpa [hop2ObjectiveVec] using hle ⟨2, by decide⟩
    have h3 : boolScore b.zeroMechanicalTax ≤ boolScore a.zeroMechanicalTax := by simpa [hop2ObjectiveVec] using hle ⟨3, by decide⟩
    have h4 : boolScore b.zeroIntentAnnotation ≤ boolScore a.zeroIntentAnnotation := by simpa [hop2ObjectiveVec] using hle ⟨4, by decide⟩
    refine ⟨⟨h0, h1, h2, h3, h4⟩, ?_⟩
    rcases j with ⟨v, hv⟩
    match v, hv, hj with
    | 0, _, hj    => exact Or.inl hj
    | 1, _, hj    => exact Or.inr (Or.inl hj)
    | 2, _, hj    => exact Or.inr (Or.inr (Or.inl hj))
    | 3, _, hj    => exact Or.inr (Or.inr (Or.inr (Or.inl hj)))
    | 4, _, hj    => exact Or.inr (Or.inr (Or.inr (Or.inr hj)))
    | n + 5, h, _ => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 5 n))

private theorem eq_true_of_one_le_boolScore {b : Bool} (h : 1 ≤ boolScore b) : b = true := by
  cases b with | true => rfl | false => exact absurd h (by decide)

private theorem eq_true_of_zero_lt_boolScore {b : Bool} (h : 0 < boolScore b) : b = true := by
  cases b with | true => rfl | false => exact absurd h (by decide)

private theorem not_one_lt_boolScore (b : Bool) : ¬ (1 < boolScore b) := by cases b <;> decide

theorem giftSelectiveControl_feasible : FeasibleHop2 GiftSelectiveControl := by
  intro _ _ _ _ _ _
  refine ⟨fun _ => Gift41.Verdict.unknown, ⟨?_, ?_⟩, ?_⟩
  · intro _ h; cases h
  · intro _ h; cases h
  · intro h; cases h

/-- Universal Hop-2 Quadrilemma Impossibility via `Gift41.three_valued_verifier_must_return_unknown`. -/
theorem hop2_universal_quadrilemma_impossible
    (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop) (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign) (hFeas : FeasibleHop2 L) :
    ¬ (L.turingComplete = true ∧ L.soundZeroFalseAccept = true ∧
       L.decidableTotalCheck = true ∧ L.zeroIntentAnnotation = true) := by
  intro ⟨hTC, hSound, hDec, hZero⟩
  obtain ⟨v3, hV3Sound, hNoUnk⟩ := hFeas M Safe hNT hTC hSound hDec
  obtain ⟨p, hpUnk⟩ := Gift41.three_valued_verifier_must_return_unknown M Safe hNT v3 hV3Sound
  exact hNoUnk hZero p hpUnk

/-- Zero-intent forces coupled regression on Turing completeness, soundness, or decidability. -/
theorem zero_intent_forces_regression
    (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop) (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign) (hFeas : FeasibleHop2 L) (hZero : L.zeroIntentAnnotation = true) :
    L.turingComplete = false ∨ L.soundZeroFalseAccept = false ∨ L.decidableTotalCheck = false := by
  cases hTC : L.turingComplete with
  | false => exact Or.inl rfl
  | true =>
    cases hSound : L.soundZeroFalseAccept with
    | false => exact Or.inr (Or.inl rfl)
    | true =>
      cases hDec : L.decidableTotalCheck with
      | false => exact Or.inr (Or.inr rfl)
      | true => exact False.elim (hop2_universal_quadrilemma_impossible M Safe hNT L hFeas ⟨hTC, hSound, hDec, hZero⟩)

/-- Selective Control minimum-annotation lower bound under Fundamental Law #1. -/
theorem selective_control_min_annotation_lower_bound
    (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop) (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign) (hFeas : FeasibleHop2 L)
    (hTC : L.turingComplete = true) (hSound : L.soundZeroFalseAccept = true) (hDec : L.decidableTotalCheck = true) :
    L.zeroIntentAnnotation = false := by
  cases hZero : L.zeroIntentAnnotation with
  | false => rfl
  | true => exact False.elim (hop2_universal_quadrilemma_impossible M Safe hNT L hFeas ⟨hTC, hSound, hDec, hZero⟩)

/-- Universal Infinite-Space Hop-2 Global Pareto Optimality. -/
theorem hop2_universal_global_pareto_optimal
    (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop) (hNT : Gift41.NonTrivial M Safe) :
    ∀ L : StaticLanguageDesign, FeasibleHop2 L → ¬ StrictlyDominates L GiftSelectiveControl := by
  intro L hFeas ⟨⟨hTC, hSound, hDec, _, _⟩, hStrict⟩
  rcases hStrict with h1 | h2 | h3 | h4 | h5
  · exact not_one_lt_boolScore L.turingComplete h1
  · exact not_one_lt_boolScore L.soundZeroFalseAccept h2
  · exact not_one_lt_boolScore L.decidableTotalCheck h3
  · exact not_one_lt_boolScore L.zeroMechanicalTax h4
  · exact hop2_universal_quadrilemma_impossible M Safe hNT L hFeas
      ⟨eq_true_of_one_le_boolScore hTC, eq_true_of_one_le_boolScore hSound,
       eq_true_of_one_le_boolScore hDec, eq_true_of_zero_lt_boolScore h5⟩

/-- Cross-link to `Gift.Pareto.ParetoDominates` over `Hop2FeasibleUniverse`. -/
theorem hop2_universal_pareto_in_gift_pareto
    (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop) (hNT : Gift41.NonTrivial M Safe) :
    ∀ L : StaticLanguageDesign, Hop2FeasibleUniverse L →
      ¬ Gift.Pareto.ParetoDominates (hop2ObjectiveVec L) (hop2ObjectiveVec GiftSelectiveControl) :=
  fun L hFeas hDom =>
    hop2_universal_global_pareto_optimal M Safe hNT L hFeas
      ((strictlyDominates_iff_paretoDominates L GiftSelectiveControl).mpr hDom)

/-- G-08 Main Export: Universal Infinite-Space Hop-2 Pareto Optimality (Law #1). -/
theorem hop2_g08_pareto_optimal :
    FeasibleHop2 GiftSelectiveControl ∧
    (∀ (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop),
      Gift41.NonTrivial M Safe →
      (∀ L : StaticLanguageDesign, FeasibleHop2 L →
        ¬ (L.turingComplete = true ∧
           L.soundZeroFalseAccept = true ∧
           L.decidableTotalCheck = true ∧
           L.zeroIntentAnnotation = true)) ∧
      (∀ L : StaticLanguageDesign, FeasibleHop2 L →
        L.zeroIntentAnnotation = true →
        L.turingComplete = false ∨ L.soundZeroFalseAccept = false ∨ L.decidableTotalCheck = false) ∧
      (∀ L : StaticLanguageDesign, FeasibleHop2 L →
        L.turingComplete = true → L.soundZeroFalseAccept = true → L.decidableTotalCheck = true →
        L.zeroIntentAnnotation = false) ∧
      (∀ L : StaticLanguageDesign, FeasibleHop2 L →
        ¬ StrictlyDominates L GiftSelectiveControl) ∧
      (∀ L : StaticLanguageDesign, Hop2FeasibleUniverse L →
        ¬ Gift.Pareto.ParetoDominates (hop2ObjectiveVec L) (hop2ObjectiveVec GiftSelectiveControl))) := by
  refine ⟨giftSelectiveControl_feasible, ?_⟩
  intro M Safe hNT
  exact ⟨fun L hFeas => hop2_universal_quadrilemma_impossible M Safe hNT L hFeas,
         fun L hFeas hZero => zero_intent_forces_regression M Safe hNT L hFeas hZero,
         fun L hFeas hTC hS hD => selective_control_min_annotation_lower_bound M Safe hNT L hFeas hTC hS hD,
         hop2_universal_global_pareto_optimal M Safe hNT,
         hop2_universal_pareto_in_gift_pareto M Safe hNT⟩

/-! ## Section 5: Unified Hop-2 Full-Chain Closure (`G-05 ∧ G-06 ∧ G-07 ∧ G-08`) -/

theorem hop2_full_chain_closure :
    (∀ p : Protocol, p = .eq ∨ p = .ord ∨ p = .hash ∨ p = .codec ∨ p = .add) ∧
    (evMeet .draft .proven = .draft) ∧
    (∀ ob : Obligation, runPhase2 ob = .proven → obligationHolds ob) ∧
    (∀ (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop),
      Gift41.NonTrivial M Safe →
      ∀ L : StaticLanguageDesign, FeasibleHop2 L →
        ¬ StrictlyDominates L GiftSelectiveControl) :=
  ⟨hop2_g05_nominal_unique.1, hop2_g06_soundness.1, hop2_g07_decidable_boundary.2.1,
   fun M Safe hNT => (hop2_g08_pareto_optimal.2 M Safe hNT).2.2.2.1⟩

end Gift.Hop2
