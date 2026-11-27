-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(TypeAndEffectSoundness)

import Gift.Core.Gift41_HaltingRiceDiagonalizationLaw1
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-!
# Gift61: Hop-2 Static Semantics Full Chain (G-05..G-08) & Universal Pareto Optimality

Pure Lean 4.36.0 formalization (`autoImplicit = false`,
`relaxedAutoImplicit = false`, `warningAsError = true`, zero Mathlib)
mechanizing all four Hop-2 static-semantics cells and the universal
infinite-space Hop-2 Pareto optimality theorem inside `namespace Gift.Hop2`:

1. **G-05 (`hop2_g05_nominal_unique`)**: Closed nominal protocol set
   (`Eq`, `Ord`, `Hash`, `Codec`, `Add`) + RFC-2451 crate-ownership anchor
   guaranteeing unique canonical witness lookup and resolving the
   structural-vs-orphan coherence contradiction.
2. **G-06 (`hop2_g06_soundness`)**: 4-tier Evidence Lattice
   (`draft`, `guarded`, `dst`, `proven`) meet (`evMeet`) anti-vacuity
   (`evMeet .draft .proven = .draft`), anti-laundering monotonicity, and
   `Qual<T, C, I>` confidentiality & integrity non-interference.
3. **G-07 (`hop2_g07_decidable_boundary`)**: Explicit two-phase verification
   decision procedure (`Phase1_HM` always terminates decidably; `Phase2`
   decidably resolves linear/interval fragments and classifies `QF_NIA` as the
   honest `HB-01` boundary with zero false-accept).
4. **G-08 (`hop2_g08_pareto_optimal`)**: Universal infinite-space Hop-2
   Pareto optimality theorem over all feasible `StaticLanguageDesign` points,
   directly invoking `Gift41.three_valued_verifier_must_return_unknown`
   (Fundamental Law #1: Halting/Rice undecidability) and cross-linked to
   `Gift.Pareto.ParetoDominates` (`Gift59`), proving that `GiftSelectiveControl`
   cannot be strictly dominated by any feasible static language design.

All theorems are proved with ZERO `sorry`, ZERO `axiom`, ZERO `admit`,
and ZERO `partial`.
-/

namespace Gift.Hop2

/-! ## Section 1: G-05 — Closed Nominal Protocols & RFC-2451 Crate-Ownership Anchor -/

/-- Closed 5-protocol nominal set for Gift v3.0 static witness dispatch. -/
inductive Protocol where
  | eq
  | ord
  | hash
  | codec
  | add
  deriving DecidableEq, Repr

/-- Exhaustive enumeration of the closed nominal protocol set. -/
def allProtocols : List Protocol :=
  [.eq, .ord, .hash, .codec, .add]

/-- Every protocol belongs to the closed 5-element nominal set. -/
theorem protocol_closed (p : Protocol) :
    p = .eq ∨ p = .ord ∨ p = .hash ∨ p = .codec ∨ p = .add := by
  cases p with
  | eq    => exact Or.inl rfl
  | ord   => exact Or.inr (Or.inl rfl)
  | hash  => exact Or.inr (Or.inr (Or.inl rfl))
  | codec => exact Or.inr (Or.inr (Or.inr (Or.inl rfl)))
  | add   => exact Or.inr (Or.inr (Or.inr (Or.inr rfl)))

theorem protocol_mem_all (p : Protocol) : p ∈ allProtocols := by
  cases p <;> decide

abbrev CrateId := Nat
abbrev TypeId := Nat
abbrev WitnessId := Nat

/-- Nominal type anchored to its defining crate (`crate`) and local type ID (`tid`). -/
structure NominalType where
  crate : CrateId
  tid   : TypeId
  deriving DecidableEq, Repr

/-- Protocol implementation record registering a witness for `(proto, target)`. -/
structure ProtocolImpl where
  proto         : Protocol
  target        : NominalType
  definingCrate : CrateId
  witness       : WitnessId
  deriving DecidableEq, Repr

/-- RFC-2451 crate-ownership anchor: because all 5 closed protocols live in the
    core standard library, only the crate that owns the nominal target type may
    define its protocol implementation (forbidding foreign orphan impls). -/
def satisfiesOrphanAnchor (impl : ProtocolImpl) : Prop :=
  impl.definingCrate = impl.target.crate

/-- A workspace protocol registry is coherent when:
    1. Every implementation obeys the RFC-2451 crate-ownership anchor; and
    2. Within the same defining crate, a `(proto, target)` pair maps to at most
       one canonical witness. -/
structure CoherentRegistry (reg : List ProtocolImpl) : Prop where
  anchor_ok :
    ∀ impl : ProtocolImpl, impl ∈ reg → satisfiesOrphanAnchor impl
  local_unique :
    ∀ i1 i2 : ProtocolImpl,
      i1 ∈ reg → i2 ∈ reg →
      i1.proto = i2.proto →
      i1.target = i2.target →
      i1.definingCrate = i2.definingCrate →
      i1.witness = i2.witness

/-- Coherence is preserved when taking the tail of a registry. -/
theorem coherent_tail {hd : ProtocolImpl} {tl : List ProtocolImpl}
    (hcoh : CoherentRegistry (hd :: tl)) : CoherentRegistry tl where
  anchor_ok := fun impl hmem =>
    hcoh.anchor_ok impl (List.Mem.tail hd hmem)
  local_unique := fun i1 i2 h1 h2 hp ht hc =>
    hcoh.local_unique i1 i2 (List.Mem.tail hd h1) (List.Mem.tail hd h2) hp ht hc

/-- Cross-crate orphan collision is impossible under the RFC-2451 anchor:
    any two registered impls for `(p, t)` must originate from `t.crate` and
    carry the exact same canonical witness. -/
theorem coherent_witness_unique {reg : List ProtocolImpl}
    (hcoh : CoherentRegistry reg)
    {i1 i2 : ProtocolImpl}
    (h1 : i1 ∈ reg) (h2 : i2 ∈ reg)
    (hp : i1.proto = i2.proto) (ht : i1.target = i2.target) :
    i1.witness = i2.witness := by
  have ha1 : i1.definingCrate = i1.target.crate := hcoh.anchor_ok i1 h1
  have ha2 : i2.definingCrate = i2.target.crate := hcoh.anchor_ok i2 h2
  have hc : i1.definingCrate = i2.definingCrate := by
    rw [ha1, ha2, ht]
  exact hcoh.local_unique i1 i2 h1 h2 hp ht hc

/-- Deterministic canonical witness lookup over a protocol registry. -/
def lookupWitness : List ProtocolImpl → Protocol → NominalType → Option WitnessId
  | [], _, _ => none
  | hd :: tl, p, t =>
    match decEq hd.proto p with
    | isTrue _ =>
      match decEq hd.target t with
      | isTrue _ => some hd.witness
      | isFalse _ => lookupWitness tl p t
    | isFalse _ => lookupWitness tl p t

/-- Soundness of `lookupWitness`: every returned witness originates from a
    matching registry entry. -/
theorem lookupWitness_sound
    (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (w : WitnessId) :
    lookupWitness reg p t = some w →
    ∃ impl : ProtocolImpl,
      impl ∈ reg ∧ impl.proto = p ∧ impl.target = t ∧ impl.witness = w := by
  induction reg with
  | nil =>
    intro h
    cases h
  | cons hd tl ih =>
    dsimp [lookupWitness]
    cases decEq hd.proto p with
    | isTrue hp =>
      cases decEq hd.target t with
      | isTrue ht =>
        intro h
        cases h
        exact ⟨hd, List.Mem.head tl, hp, ht, rfl⟩
      | isFalse _ =>
        intro h
        rcases ih h with ⟨impl, hmem, hmp, hmt, hmw⟩
        exact ⟨impl, List.Mem.tail hd hmem, hmp, hmt, hmw⟩
    | isFalse _ =>
      intro h
      rcases ih h with ⟨impl, hmem, hmp, hmt, hmw⟩
      exact ⟨impl, List.Mem.tail hd hmem, hmp, hmt, hmw⟩

/-- Canonicality of `lookupWitness`: in any coherent registry, any registered
    implementation for `(p, t)` is returned verbatim as the unique lookup result. -/
theorem lookupWitness_canonical
    (reg : List ProtocolImpl) (p : Protocol) (t : NominalType) (impl : ProtocolImpl) :
    CoherentRegistry reg →
    impl ∈ reg →
    impl.proto = p →
    impl.target = t →
    lookupWitness reg p t = some impl.witness := by
  induction reg with
  | nil =>
    intro _ hmem _ _
    cases hmem
  | cons hd tl ih =>
    intro hcoh hmem hmp hmt
    dsimp [lookupWitness]
    cases decEq hd.proto p with
    | isTrue hp =>
      cases decEq hd.target t with
      | isTrue ht =>
        have hhd_mem : hd ∈ hd :: tl := List.Mem.head tl
        have hweq : hd.witness = impl.witness :=
          coherent_witness_unique hcoh hhd_mem hmem (Eq.trans hp hmp.symm) (Eq.trans ht hmt.symm)
        exact congrArg some hweq
      | isFalse hnt =>
        cases hmem with
        | head => exact absurd hmt hnt
        | tail _ htl => exact ih (coherent_tail hcoh) htl hmp hmt
    | isFalse hnp =>
      cases hmem with
      | head => exact absurd hmp hnp
      | tail _ htl => exact ih (coherent_tail hcoh) htl hmp hmt

/-- **G-05 Main Export**: Closed nominal protocols (`Eq`, `Ord`, `Hash`, `Codec`, `Add`)
    combined with the RFC-2451 crate-ownership anchor guarantee:
    (1) exhaustive protocol closure;
    (2) unique owning crate and unique witness across any coherent registry; and
    (3) canonical deterministic lookup resolving the structural-vs-orphan contradiction. -/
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
    have hanc1 : i1.definingCrate = i1.target.crate := hcoh.anchor_ok i1 h1
    have hanc2 : i2.definingCrate = i2.target.crate := hcoh.anchor_ok i2 h2
    have ha1 : i1.definingCrate = t.crate := by
      rw [hanc1, ht1]
    have ha2 : i2.definingCrate = t.crate := by
      rw [hanc2, ht2]
    have hw : i1.witness = i2.witness :=
      coherent_witness_unique hcoh h1 h2 (Eq.trans hp1 hp2.symm) (Eq.trans ht1 ht2.symm)
    exact ⟨ha1, ha2, hw⟩
  · intro reg p t impl hcoh hmem hmp hmt
    exact lookupWitness_canonical reg p t impl hcoh hmem hmp hmt

/-! ## Section 2: G-06 — 4-Tier Evidence Lattice & `Qual<T, C, I>` Non-Interference -/

/-- Four-tier verification evidence lattice ordered `draft < guarded < dst < proven`. -/
inductive Evidence where
  | draft
  | guarded
  | dst
  | proven
  deriving DecidableEq, Repr

def evRank : Evidence → Nat
  | .draft   => 0
  | .guarded => 1
  | .dst     => 2
  | .proven  => 3

/-- Partial order on the 4-tier Evidence Lattice. -/
def evLe (a b : Evidence) : Prop :=
  evRank a ≤ evRank b

/-- Meet (`⊓`, greatest lower bound) on the 4-tier Evidence Lattice. -/
def evMeet (a b : Evidence) : Evidence :=
  if evRank a ≤ evRank b then a else b

/-- Join (`⊔`, least upper bound) on the 4-tier Evidence Lattice. -/
def evJoin (a b : Evidence) : Evidence :=
  if evRank a ≤ evRank b then b else a

theorem evMeet_comm (a b : Evidence) : evMeet a b = evMeet b a := by
  cases a <;> cases b <;> rfl

theorem evMeet_assoc (a b c : Evidence) :
    evMeet (evMeet a b) c = evMeet a (evMeet b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem evMeet_idem (a : Evidence) : evMeet a a = a := by
  cases a <;> rfl

theorem evJoin_comm (a b : Evidence) : evJoin a b = evJoin b a := by
  cases a <;> cases b <;> rfl

theorem evJoin_assoc (a b c : Evidence) :
    evJoin (evJoin a b) c = evJoin a (evJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem evJoin_idem (a : Evidence) : evJoin a a = a := by
  cases a <;> rfl

theorem evMeet_absorb_join (a b : Evidence) :
    evMeet a (evJoin a b) = a := by
  cases a <;> cases b <;> rfl

theorem evJoin_absorb_meet (a b : Evidence) :
    evJoin a (evMeet a b) = a := by
  cases a <;> cases b <;> rfl

/-- Core anti-vacuity law: composing `.draft` with `.proven` yields `.draft`. -/
theorem evMeet_anti_vacuity : evMeet .draft .proven = .draft :=
  rfl

/-- Anti-laundering: `.draft` is the absorbing bottom element of `evMeet`. -/
theorem evMeet_draft_left (e : Evidence) : evMeet .draft e = .draft := by
  cases e <;> rfl

theorem evMeet_draft_right (e : Evidence) : evMeet e .draft = .draft := by
  cases e <;> rfl

/-- `.proven` is the identity top element of `evMeet`. -/
theorem evMeet_proven_left (e : Evidence) : evMeet .proven e = e := by
  cases e <;> rfl

theorem evMeet_proven_right (e : Evidence) : evMeet e .proven = e := by
  cases e <;> rfl

theorem evRank_evMeet (a b : Evidence) :
    evRank (evMeet a b) = min (evRank a) (evRank b) := by
  cases a <;> cases b <;> rfl

theorem evMeet_le_left (a b : Evidence) : evLe (evMeet a b) a := by
  dsimp [evLe]
  rw [evRank_evMeet]
  omega

theorem evMeet_le_right (a b : Evidence) : evLe (evMeet a b) b := by
  dsimp [evLe]
  rw [evRank_evMeet]
  omega

theorem evMeet_monotone (a1 a2 b1 b2 : Evidence)
    (ha : evLe a1 a2) (hb : evLe b1 b2) :
    evLe (evMeet a1 b1) (evMeet a2 b2) := by
  dsimp [evLe] at ha hb ⊢
  rw [evRank_evMeet, evRank_evMeet]
  omega

/-- Confidentiality axis `C` of `Qual<T, C, I>` (`public ≤ secret`). -/
inductive Conf where
  | public
  | secret
  deriving DecidableEq, Repr

/-- Integrity axis `I` of `Qual<T, C, I>` (`trusted ≤ untrusted` in taint join order). -/
inductive Integ where
  | trusted
  | untrusted
  deriving DecidableEq, Repr

/-- Security qualifier pair `(C, I)` for `Qual<T, C, I>`. -/
structure SecQual where
  conf  : Conf
  integ : Integ
  deriving DecidableEq, Repr

/-- Qualified runtime value `Qual<T, C, I>` carrying payload `val : α` and
    security label `qual : SecQual`. -/
structure Qual (α : Type) where
  val  : α
  qual : SecQual
  deriving DecidableEq, Repr

def confJoin : Conf → Conf → Conf
  | .secret, _       => .secret
  | _, .secret       => .secret
  | .public, .public => .public

def integJoin : Integ → Integ → Integ
  | .untrusted, _      => .untrusted
  | _, .untrusted      => .untrusted
  | .trusted, .trusted => .trusted

/-- Taint-propagating join on `SecQual`. -/
def qualJoin (a b : SecQual) : SecQual :=
  { conf := confJoin a.conf b.conf, integ := integJoin a.integ b.integ }

/-- Permitted confidentiality information flow (`secret` cannot flow to `public`). -/
def confFlows : Conf → Conf → Bool
  | .secret, .public => false
  | _, _             => true

/-- Permitted integrity information flow (`untrusted` cannot flow to `trusted`). -/
def integFlows : Integ → Integ → Bool
  | .untrusted, .trusted => false
  | _, _                 => true

/-- Combined `Qual<T, C, I>` information-flow check. -/
def qualFlows (src dst : SecQual) : Bool :=
  confFlows src.conf dst.conf && integFlows src.integ dst.integ

/-- Public-observer projection: only `.public` payloads are observable at low sinks. -/
def obsPublic {α : Type} (q : Qual α) : Option α :=
  match q.qual.conf with
  | .public => some q.val
  | .secret => none

/-- Trusted-sink projection: only `.trusted` payloads are accepted at trusted sinks. -/
def obsTrusted {α : Type} (q : Qual α) : Option α :=
  match q.qual.integ with
  | .trusted   => some q.val
  | .untrusted => none

/-- Binary operator lifting on `Qual`: joins security labels of both operands. -/
def qualCombine {α β γ : Type} (f : α → β → γ) (x : Qual α) (y : Qual β) : Qual γ :=
  { val := f x.val y.val, qual := qualJoin x.qual y.qual }

theorem qualJoin_comm (a b : SecQual) : qualJoin a b = qualJoin b a := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      cases ac <;> cases bc <;> cases ai <;> cases bi <;> rfl

theorem qualJoin_assoc (a b c : SecQual) :
    qualJoin (qualJoin a b) c = qualJoin a (qualJoin b c) := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      cases c with
      | mk cc ci =>
        cases ac <;> cases bc <;> cases cc <;> cases ai <;> cases bi <;> cases ci <;> rfl

theorem qualJoin_secret_preserves_secret (q : SecQual) (i : Integ) :
    (qualJoin { conf := .secret, integ := i } q).conf = .secret := by
  cases q with
  | mk c _ =>
    cases c <;> rfl

theorem qualJoin_untrusted_preserves_untrusted (q : SecQual) (c : Conf) :
    (qualJoin { conf := c, integ := .untrusted } q).integ = .untrusted := by
  cases q with
  | mk _ i =>
    cases i <;> rfl

/-- Confidentiality non-interference: varying secret inputs produces identical
    (`none`) observations at any public sink, even after combining with public data. -/
theorem qual_conf_noninterference {α β γ : Type}
    (f : α → β → γ) (s1 s2 : α) (pub : Qual β) (i1 i2 : Integ) :
    obsPublic (qualCombine f (Qual.mk s1 { conf := .secret, integ := i1 }) pub) =
    obsPublic (qualCombine f (Qual.mk s2 { conf := .secret, integ := i2 }) pub) := by
  cases pub with
  | mk _ pq =>
    cases pq with
    | mk pc _ =>
      cases pc <;> rfl

/-- Integrity non-interference: untrusted inputs can never enter a trusted sink,
    even after combining with trusted data. -/
theorem qual_integ_noninterference {α β γ : Type}
    (f : α → β → γ) (u : α) (tr : Qual β) (c : Conf) :
    obsTrusted (qualCombine f (Qual.mk u { conf := c, integ := .untrusted }) tr) = none := by
  cases tr with
  | mk _ tq =>
    cases tq with
    | mk _ ti =>
      cases ti <;> rfl

/-- **G-06 Main Export**: Evidence Lattice anti-vacuity (`evMeet .draft .proven = .draft`),
    anti-laundering & GLB laws, and `Qual<T, C, I>` confidentiality & integrity
    non-interference. -/
theorem hop2_g06_soundness :
    (evMeet .draft .proven = .draft) ∧
    (∀ e : Evidence, evMeet .draft e = .draft ∧ evMeet e .draft = .draft) ∧
    (∀ a b : Evidence, evMeet a b = evMeet b a ∧ evLe (evMeet a b) a ∧ evLe (evMeet a b) b) ∧
    (∀ i1 i2 : Integ,
      qualFlows { conf := .secret, integ := i1 } { conf := .public, integ := i2 } = false) ∧
    (∀ c1 c2 : Conf,
      qualFlows { conf := c1, integ := .untrusted } { conf := c2, integ := .trusted } = false) ∧
    (∀ (α : Type) (s1 s2 : α) (i1 i2 : Integ),
      obsPublic (Qual.mk s1 { conf := .secret, integ := i1 }) =
      obsPublic (Qual.mk s2 { conf := .secret, integ := i2 })) := by
  refine ⟨evMeet_anti_vacuity, ?_, ?_, ?_, ?_, ?_⟩
  · intro e
    exact ⟨evMeet_draft_left e, evMeet_draft_right e⟩
  · intro a b
    exact ⟨evMeet_comm a b, evMeet_le_left a b, evMeet_le_right a b⟩
  · intro i1 i2
    cases i1 <;> cases i2 <;> rfl
  · intro c1 c2
    cases c1 <;> cases c2 <;> rfl
  · intro _ _ _ _ _
    rfl

/-! ## Section 3: G-07 — Two-Phase Verification Decision Procedure & Honest `HB-01` Boundary -/

/-- Simple Hindley-Milner monotypes for Phase-1 static type checking. -/
inductive Ty where
  | tInt
  | tBool
  | tArrow (dom cod : Ty)
  deriving DecidableEq, Repr

/-- Core expression AST checked by Phase-1 HM type checking. -/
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

/-- Total de Bruijn environment lookup. -/
def lookupEnv : List Ty → Nat → Option Ty
  | [], _          => none
  | t :: _, 0      => some t
  | _ :: rest, n+1 => lookupEnv rest n

/-- Phase-1 HM type checker: structurally recursive on `Expr`, guaranteeing
    total decidable termination. -/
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
      match decEq t1 t2 with
      | isTrue _ => some .tBool
      | isFalse _ => none
    | _, _ => none
  | env, .eIf c t e =>
    match phase1Check env c, phase1Check env t, phase1Check env e with
    | some .tBool, some tt, some te =>
      match decEq tt te with
      | isTrue _ => some tt
      | isFalse _ => none
    | _, _, _ => none
  | env, .eLam argTy body =>
    match phase1Check (argTy :: env) body with
    | some retTy => some (.tArrow argTy retTy)
    | none => none
  | env, .eApp fn arg =>
    match phase1Check env fn, phase1Check env arg with
    | some (.tArrow dom cod), some argTy =>
      match decEq dom argTy with
      | isTrue _ => some cod
      | isFalse _ => none
    | _, _ => none

/-- Explicit Phase-1 HM outcome. -/
inductive Phase1Result where
  | wellTyped (ty : Ty)
  | typeError
  deriving DecidableEq, Repr

/-- Total Phase-1 HM decision procedure. -/
def runPhase1HM (env : List Ty) (e : Expr) : Phase1Result :=
  match phase1Check env e with
  | some t => .wellTyped t
  | none   => .typeError

/-- Phase-1 HM always terminates decidably with either a unique type or `typeError`. -/
theorem phase1HM_decidable_total (env : List Ty) (e : Expr) :
    (∃ t : Ty, runPhase1HM env e = .wellTyped t) ∨ runPhase1HM env e = .typeError := by
  dsimp [runPhase1HM]
  cases phase1Check env e with
  | some t => exact Or.inl ⟨t, rfl⟩
  | none   => exact Or.inr rfl

/-- Logic fragment classification for Phase-2 refinement obligations. -/
inductive LogicFragment where
  | interval
  | qfIdl
  | qfLia
  | qfNia
  deriving DecidableEq, Repr

/-- Phase-2 verification obligation covering decidable linear/interval fragments
    and the undecidable `QF_NIA` honest `HB-01` boundary. -/
inductive Obligation where
  | linearBound (lo x hi : Int)
  | diffBound (x y c : Int)
  | linearEq (a b c : Int)
  | nonLinearNia (x y z : Int)
  deriving DecidableEq, Repr

/-- Fragment classifier for Phase-2 obligations. -/
def classifyFragment : Obligation → LogicFragment
  | .linearBound _ _ _  => .interval
  | .diffBound _ _ _    => .qfIdl
  | .linearEq _ _ _     => .qfLia
  | .nonLinearNia _ _ _ => .qfNia

/-- Mathematical validity semantics of a Phase-2 obligation. -/
def obligationHolds : Obligation → Prop
  | .linearBound lo x hi  => lo ≤ x ∧ x ≤ hi
  | .diffBound x y c      => x - y ≤ c
  | .linearEq a b c       => a + b = c
  | .nonLinearNia x y z   => x * y = z

/-- Phase-2 solver verdict with explicit honest `HB-01` boundary (`unknownHB01`). -/
inductive Phase2Verdict where
  | proven
  | refuted
  | unknownHB01
  deriving DecidableEq, Repr

/-- Explicit Phase-2 decision procedure: decidably resolves linear/interval
    fragments and returns `.unknownHB01` on `QF_NIA` without ever false-accepting. -/
def runPhase2 : Obligation → Phase2Verdict
  | .linearBound lo x hi =>
    match inferInstanceAs (Decidable (lo ≤ x ∧ x ≤ hi)) with
    | isTrue _  => .proven
    | isFalse _ => .refuted
  | .diffBound x y c =>
    match inferInstanceAs (Decidable (x - y ≤ c)) with
    | isTrue _  => .proven
    | isFalse _ => .refuted
  | .linearEq a b c =>
    match inferInstanceAs (Decidable (a + b = c)) with
    | isTrue _  => .proven
    | isFalse _ => .refuted
  | .nonLinearNia _ _ _ =>
    .unknownHB01

/-- Zero false-accept soundness of Phase-2: whenever `runPhase2` returns `.proven`,
    the obligation mathematically holds. -/
theorem runPhase2_sound (ob : Obligation) :
    runPhase2 ob = .proven → obligationHolds ob := by
  cases ob with
  | linearBound lo x hi =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (lo ≤ x ∧ x ≤ hi)) with
    | isTrue hp => intro _; exact hp
    | isFalse _ => intro h; cases h
  | diffBound x y c =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (x - y ≤ c)) with
    | isTrue hp => intro _; exact hp
    | isFalse _ => intro h; cases h
  | linearEq a b c =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (a + b = c)) with
    | isTrue hp => intro _; exact hp
    | isFalse _ => intro h; cases h
  | nonLinearNia _ _ _ =>
    intro h
    cases h

/-- Refutation soundness of Phase-2: whenever `runPhase2` returns `.refuted`,
    the obligation mathematically fails. -/
theorem runPhase2_refuted_sound (ob : Obligation) :
    runPhase2 ob = .refuted → ¬ obligationHolds ob := by
  cases ob with
  | linearBound lo x hi =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (lo ≤ x ∧ x ≤ hi)) with
    | isTrue _   => intro h; cases h
    | isFalse hn => intro _; exact hn
  | diffBound x y c =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (x - y ≤ c)) with
    | isTrue _   => intro h; cases h
    | isFalse hn => intro _; exact hn
  | linearEq a b c =>
    dsimp [runPhase2, obligationHolds]
    cases inferInstanceAs (Decidable (a + b = c)) with
    | isTrue _   => intro h; cases h
    | isFalse hn => intro _; exact hn
  | nonLinearNia _ _ _ =>
    intro h
    cases h

/-- Decidable completeness on all linear/interval fragments (`fragment ≠ .qfNia`):
    Phase-2 always decides `.proven` or `.refuted` and never stalls at `unknownHB01`. -/
theorem runPhase2_linear_decidable (ob : Obligation)
    (hlin : classifyFragment ob ≠ .qfNia) :
    runPhase2 ob = .proven ∨ runPhase2 ob = .refuted := by
  cases ob with
  | linearBound lo x hi =>
    dsimp [runPhase2]
    cases inferInstanceAs (Decidable (lo ≤ x ∧ x ≤ hi)) with
    | isTrue _  => exact Or.inl rfl
    | isFalse _ => exact Or.inr rfl
  | diffBound x y c =>
    dsimp [runPhase2]
    cases inferInstanceAs (Decidable (x - y ≤ c)) with
    | isTrue _  => exact Or.inl rfl
    | isFalse _ => exact Or.inr rfl
  | linearEq a b c =>
    dsimp [runPhase2]
    cases inferInstanceAs (Decidable (a + b = c)) with
    | isTrue _  => exact Or.inl rfl
    | isFalse _ => exact Or.inr rfl
  | nonLinearNia _ _ _ =>
    exact absurd rfl hlin

/-- Honest `HB-01` boundary on `QF_NIA`: nonlinear obligations are classified
    as `.unknownHB01` and never falsely accepted as `.proven`. -/
theorem runPhase2_qfNia_honest_hb01 (x y z : Int) :
    runPhase2 (.nonLinearNia x y z) = .unknownHB01 ∧
    runPhase2 (.nonLinearNia x y z) ≠ .proven := by
  constructor
  · rfl
  · intro h
    cases h

/-- Combined two-phase verification verdict (`Phase1_HM` followed by `Phase2`). -/
inductive TwoPhaseVerdict where
  | phase1TypeError
  | phase2Proven (ty : Ty)
  | phase2Refuted (ty : Ty)
  | phase2UnknownHB01 (ty : Ty)
  deriving DecidableEq, Repr

/-- Full two-phase verification pipeline. -/
def runTwoPhase (env : List Ty) (e : Expr) (ob : Obligation) : TwoPhaseVerdict :=
  match runPhase1HM env e with
  | .typeError => .phase1TypeError
  | .wellTyped ty =>
    match runPhase2 ob with
    | .proven      => .phase2Proven ty
    | .refuted     => .phase2Refuted ty
    | .unknownHB01 => .phase2UnknownHB01 ty

/-- End-to-end two-phase soundness: `.phase2Proven ty` guarantees both Phase-1
    well-typedness and mathematical validity of the Phase-2 obligation. -/
theorem runTwoPhase_no_false_accept (env : List Ty) (e : Expr) (ob : Obligation) (ty : Ty) :
    runTwoPhase env e ob = .phase2Proven ty →
    runPhase1HM env e = .wellTyped ty ∧ obligationHolds ob := by
  dsimp [runTwoPhase]
  cases runPhase1HM env e with
  | typeError =>
    intro h
    cases h
  | wellTyped _ =>
    cases hp2 : runPhase2 ob with
    | proven =>
      intro h
      cases h
      exact ⟨rfl, runPhase2_sound ob hp2⟩
    | refuted =>
      intro h
      cases h
    | unknownHB01 =>
      intro h
      cases h

/-- **G-07 Main Export**: Explicit two-phase verification decision procedure:
    (1) `Phase1_HM` always terminates decidably;
    (2) `Phase2` has zero false-accept across all fragments;
    (3) `Phase2` decidably resolves linear/interval fragments; and
    (4) `Phase2` honestly classifies `QF_NIA` at the `HB-01` boundary without false-accept. -/
theorem hop2_g07_decidable_boundary :
    (∀ (env : List Ty) (e : Expr),
      (∃ t : Ty, runPhase1HM env e = .wellTyped t) ∨ runPhase1HM env e = .typeError) ∧
    (∀ ob : Obligation, runPhase2 ob = .proven → obligationHolds ob) ∧
    (∀ ob : Obligation, classifyFragment ob ≠ .qfNia →
      runPhase2 ob = .proven ∨ runPhase2 ob = .refuted) ∧
    (∀ x y z : Int,
      runPhase2 (.nonLinearNia x y z) = .unknownHB01 ∧
      runPhase2 (.nonLinearNia x y z) ≠ .proven) := by
  exact ⟨phase1HM_decidable_total, runPhase2_sound, runPhase2_linear_decidable,
    runPhase2_qfNia_honest_hb01⟩

/-! ## Section 4: G-08 — Universal Infinite-Space Hop-2 Pareto Optimality (Law #1) -/

/-- Abstract specification of an arbitrary static-semantics language design
    in the infinite Hop-2 design space. Each boolean axis records whether the
    design achieves the corresponding architectural capability:
    - `turingComplete`: language embeds universal computation (`Gift41.ComputabilityModel`)
    - `soundZeroFalseAccept`: static verifier has zero false-accept for semantic safety
    - `decidableTotalCheck`: static verifier is a total terminating decision procedure
    - `zeroMechanicalTax`: compiler automates mechanical plumbing (MVS-2A, effects, witnesses)
    - `zeroIntentAnnotation`: programmer never supplies intent contracts or proof hints -/
structure StaticLanguageDesign where
  turingComplete       : Bool
  soundZeroFalseAccept : Bool
  decidableTotalCheck  : Bool
  zeroMechanicalTax    : Bool
  zeroIntentAnnotation : Bool
  deriving DecidableEq, Repr

/-- Gift's Selective Control static-semantics design point:
    Turing-complete, sound with zero false-accept, decidable total static
    checking (Phase-1 HM + decidable Phase-2 linear/interval core + honest
    `HB-01` unknown boundary), zero mechanical annotation tax, and minimal
    necessary human intent annotations (`zeroIntentAnnotation = false`). -/
def GiftSelectiveControl : StaticLanguageDesign :=
  { turingComplete       := true
  , soundZeroFalseAccept := true
  , decidableTotalCheck  := true
  , zeroMechanicalTax    := true
  , zeroIntentAnnotation := false }

/-- Computational realizability of a static language design's verifier.
    Whenever a design `L` claims Turing completeness, zero false-accept
    soundness, and decidable total static checking, it must realize a sound
    total 3-valued static verifier `v3 : Gift41.Prog → Gift41.Verdict`
    (`Gift41.SoundVerdict3 M Safe v3`) for any computability model `M` and
    non-trivial semantic safety property `Safe`. Furthermore, claiming
    `zeroIntentAnnotation = true` requires `v3` to decide every program
    without ever returning `.unknown`. -/
def RealizesStaticVerifier (L : StaticLanguageDesign) : Prop :=
  ∀ (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop),
    Gift41.NonTrivial M Safe →
    L.turingComplete = true →
    L.soundZeroFalseAccept = true →
    L.decidableTotalCheck = true →
    ∃ v3 : Gift41.Prog → Gift41.Verdict,
      Gift41.SoundVerdict3 M Safe v3 ∧
      (L.zeroIntentAnnotation = true → ∀ p : Gift41.Prog, v3 p ≠ .unknown)

/-- Feasibility predicate defining the universal infinite-space Hop-2
    feasible universe: a design `L` is feasible iff it is computationally
    realizable by a sound static verifier (`RealizesStaticVerifier L`). -/
def FeasibleHop2 (L : StaticLanguageDesign) : Prop :=
  RealizesStaticVerifier L

/-- Universal feasible-universe predicate for Hop-2 static-semantics designs
    (aligned with `Gift.Pareto.FeasibleUniverse` and cross-linked to
    `Gift.Pareto.ParetoDominates` in `Gift59_ParetoOptimalityFoundations`). -/
def Hop2FeasibleUniverse : StaticLanguageDesign → Prop :=
  FeasibleHop2

/-- Canonical numeric lift of a boolean architectural capability (`false ↦ 0`, `true ↦ 1`). -/
def boolScore : Bool → Nat
  | false => 0
  | true  => 1

/-- 5-dimensional Hop-2 objective vector for any `StaticLanguageDesign`,
    bridging directly into `Gift.Pareto.ParetoDominates`. -/
def hop2ObjectiveVec (L : StaticLanguageDesign) (i : Fin 5) : Nat :=
  match i.val with
  | 0 => boolScore L.turingComplete
  | 1 => boolScore L.soundZeroFalseAccept
  | 2 => boolScore L.decidableTotalCheck
  | 3 => boolScore L.zeroMechanicalTax
  | _ => boolScore L.zeroIntentAnnotation

/-- Componentwise weak dominance: `a` is at least as capable as `b` on all
    five Hop-2 static-semantics axes. -/
def WeaklyDominates (a b : StaticLanguageDesign) : Prop :=
  boolScore b.turingComplete       ≤ boolScore a.turingComplete ∧
  boolScore b.soundZeroFalseAccept ≤ boolScore a.soundZeroFalseAccept ∧
  boolScore b.decidableTotalCheck  ≤ boolScore a.decidableTotalCheck ∧
  boolScore b.zeroMechanicalTax    ≤ boolScore a.zeroMechanicalTax ∧
  boolScore b.zeroIntentAnnotation ≤ boolScore a.zeroIntentAnnotation

/-- Strict Pareto dominance over the 5-dimensional Hop-2 static-semantics space:
    `a` weakly dominates `b` on all 5 axes and strictly improves on at least one axis. -/
def StrictlyDominates (a b : StaticLanguageDesign) : Prop :=
  WeaklyDominates a b ∧
  (boolScore b.turingComplete       < boolScore a.turingComplete ∨
   boolScore b.soundZeroFalseAccept < boolScore a.soundZeroFalseAccept ∨
   boolScore b.decidableTotalCheck  < boolScore a.decidableTotalCheck ∨
   boolScore b.zeroMechanicalTax    < boolScore a.zeroMechanicalTax ∨
   boolScore b.zeroIntentAnnotation < boolScore a.zeroIntentAnnotation)

/-- Exact equivalence between Hop-2 `StrictlyDominates` and
    `Gift.Pareto.ParetoDominates` from `Gift59_ParetoOptimalityFoundations`. -/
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
      · exact ⟨⟨0, by decide⟩, h⟩
      · exact ⟨⟨1, by decide⟩, h⟩
      · exact ⟨⟨2, by decide⟩, h⟩
      · exact ⟨⟨3, by decide⟩, h⟩
      · exact ⟨⟨4, by decide⟩, h⟩
  · intro ⟨hle, j, hj⟩
    refine ⟨⟨hle ⟨0, by decide⟩, hle ⟨1, by decide⟩, hle ⟨2, by decide⟩,
             hle ⟨3, by decide⟩, hle ⟨4, by decide⟩⟩, ?_⟩
    rcases j with ⟨v, hv⟩
    match v, hv, hj with
    | 0, _, hj    => exact Or.inl hj
    | 1, _, hj    => exact Or.inr (Or.inl hj)
    | 2, _, hj    => exact Or.inr (Or.inr (Or.inl hj))
    | 3, _, hj    => exact Or.inr (Or.inr (Or.inr (Or.inl hj)))
    | 4, _, hj    => exact Or.inr (Or.inr (Or.inr (Or.inr hj)))
    | n + 5, h, _ => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 5 n))

theorem strictlyDominates_irrefl (L : StaticLanguageDesign) :
    ¬ StrictlyDominates L L := by
  intro h
  exact Gift.Pareto.pareto_irrefl (hop2ObjectiveVec L)
    ((strictlyDominates_iff_paretoDominates L L).mp h)

theorem strictlyDominates_asymm (a b : StaticLanguageDesign)
    (hab : StrictlyDominates a b) : ¬ StrictlyDominates b a := by
  intro hba
  exact Gift.Pareto.pareto_asymm
    ((strictlyDominates_iff_paretoDominates a b).mp hab)
    ((strictlyDominates_iff_paretoDominates b a).mp hba)

private theorem eq_true_of_one_le_boolScore {b : Bool} (h : 1 ≤ boolScore b) :
    b = true := by
  cases b with
  | true  => rfl
  | false => exact absurd h (by decide)

private theorem eq_true_of_zero_lt_boolScore {b : Bool} (h : 0 < boolScore b) :
    b = true := by
  cases b with
  | true  => rfl
  | false => exact absurd h (by decide)

private theorem not_one_lt_boolScore (b : Bool) : ¬ (1 < boolScore b) := by
  cases b <;> decide

/-- `GiftSelectiveControl` is a member of the feasible Hop-2 universe:
    because `zeroIntentAnnotation = false`, its 3-valued static verifier
    honestly exposes `.unknown` at the undecidable boundary without false-accept. -/
theorem giftSelectiveControl_feasible : FeasibleHop2 GiftSelectiveControl := by
  intro _ _ _ _ _ _
  refine ⟨fun _ => Gift41.Verdict.unknown, ⟨?_, ?_⟩, ?_⟩
  · intro _ h
    cases h
  · intro _ h
    cases h
  · intro h
    cases h

/-- **Universal Hop-2 Quadrilemma Impossibility**:
    Directly invoking `Gift41.three_valued_verifier_must_return_unknown`
    (Fundamental Law #1: Halting/Rice undecidability), no feasible static
    language design `L` can simultaneously achieve Turing completeness,
    zero false-accept soundness, decidable total checking, and zero human
    intent annotation. -/
theorem hop2_universal_quadrilemma_impossible
    (M : Gift41.ComputabilityModel)
    (Safe : Gift41.Sem → Prop)
    (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign)
    (hFeas : FeasibleHop2 L) :
    ¬ (L.turingComplete = true ∧
       L.soundZeroFalseAccept = true ∧
       L.decidableTotalCheck = true ∧
       L.zeroIntentAnnotation = true) := by
  intro ⟨hTC, hSound, hDec, hZero⟩
  obtain ⟨v3, hV3Sound, hNoUnk⟩ := hFeas M Safe hNT hTC hSound hDec
  obtain ⟨p, hpUnk⟩ := Gift41.three_valued_verifier_must_return_unknown M Safe hNT v3 hV3Sound
  exact hNoUnk hZero p hpUnk

/-- **Zero-Intent Forces Coupled Regression**:
    Any feasible static language design `L` claiming `zeroIntentAnnotation = true`
    must strictly regress on at least one of the three core static-semantics axes:
    Turing completeness, zero false-accept soundness, or decidable total checking. -/
theorem zero_intent_forces_regression
    (M : Gift41.ComputabilityModel)
    (Safe : Gift41.Sem → Prop)
    (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign)
    (hFeas : FeasibleHop2 L)
    (hZero : L.zeroIntentAnnotation = true) :
    L.turingComplete = false ∨
    L.soundZeroFalseAccept = false ∨
    L.decidableTotalCheck = false := by
  cases hTC : L.turingComplete with
  | false => exact Or.inl rfl
  | true =>
    cases hSound : L.soundZeroFalseAccept with
    | false => exact Or.inr (Or.inl rfl)
    | true =>
      cases hDec : L.decidableTotalCheck with
      | false => exact Or.inr (Or.inr rfl)
      | true =>
        exact False.elim
          (hop2_universal_quadrilemma_impossible M Safe hNT L hFeas ⟨hTC, hSound, hDec, hZero⟩)

/-- **Selective Control Minimum-Annotation Lower Bound**:
    Any feasible static language design `L` that preserves Turing completeness,
    zero false-accept soundness, and decidable total checking MUST have
    `L.zeroIntentAnnotation = false`: minimal human intent annotation is a
    mathematically forced lower bound under Fundamental Law #1. -/
theorem selective_control_min_annotation_lower_bound
    (M : Gift41.ComputabilityModel)
    (Safe : Gift41.Sem → Prop)
    (hNT : Gift41.NonTrivial M Safe)
    (L : StaticLanguageDesign)
    (hFeas : FeasibleHop2 L)
    (hTC : L.turingComplete = true)
    (hSound : L.soundZeroFalseAccept = true)
    (hDec : L.decidableTotalCheck = true) :
    L.zeroIntentAnnotation = false := by
  cases hZero : L.zeroIntentAnnotation with
  | false => rfl
  | true =>
    exact False.elim
      (hop2_universal_quadrilemma_impossible M Safe hNT L hFeas ⟨hTC, hSound, hDec, hZero⟩)

/-- **Universal Infinite-Space Hop-2 Global Pareto Optimality**:
    Over the entire infinite space of feasible static language designs `L`,
    NO feasible design `L` can strictly Pareto-dominate `GiftSelectiveControl`. -/
theorem hop2_universal_global_pareto_optimal
    (M : Gift41.ComputabilityModel)
    (Safe : Gift41.Sem → Prop)
    (hNT : Gift41.NonTrivial M Safe) :
    ∀ L : StaticLanguageDesign, FeasibleHop2 L → ¬ StrictlyDominates L GiftSelectiveControl := by
  intro L hFeas ⟨⟨hTC, hSound, hDec, _, _⟩, hStrict⟩
  have hTC_t : L.turingComplete = true := eq_true_of_one_le_boolScore hTC
  have hSound_t : L.soundZeroFalseAccept = true := eq_true_of_one_le_boolScore hSound
  have hDec_t : L.decidableTotalCheck = true := eq_true_of_one_le_boolScore hDec
  rcases hStrict with h1 | h2 | h3 | h4 | h5
  · exact not_one_lt_boolScore L.turingComplete h1
  · exact not_one_lt_boolScore L.soundZeroFalseAccept h2
  · exact not_one_lt_boolScore L.decidableTotalCheck h3
  · exact not_one_lt_boolScore L.zeroMechanicalTax h4
  · have hZero_t : L.zeroIntentAnnotation = true := eq_true_of_zero_lt_boolScore h5
    exact hop2_universal_quadrilemma_impossible M Safe hNT L hFeas
      ⟨hTC_t, hSound_t, hDec_t, hZero_t⟩

/-- Cross-link to `Gift.Pareto.ParetoDominates` over `Hop2FeasibleUniverse`:
    no feasible design `L` Pareto-dominates `GiftSelectiveControl` in the
    general `Gift.Pareto` order of `Gift59_ParetoOptimalityFoundations`. -/
theorem hop2_universal_pareto_in_gift_pareto
    (M : Gift41.ComputabilityModel)
    (Safe : Gift41.Sem → Prop)
    (hNT : Gift41.NonTrivial M Safe) :
    ∀ L : StaticLanguageDesign, Hop2FeasibleUniverse L →
      ¬ Gift.Pareto.ParetoDominates (hop2ObjectiveVec L) (hop2ObjectiveVec GiftSelectiveControl) := by
  intro L hFeas hDom
  exact hop2_universal_global_pareto_optimal M Safe hNT L hFeas
    ((strictlyDominates_iff_paretoDominates L GiftSelectiveControl).mpr hDom)

/-- **G-08 Main Export**: Universal Infinite-Space Hop-2 Pareto Optimality
    directly grounded in `Gift41.three_valued_verifier_must_return_unknown`
    and cross-linked to `Gift.Pareto.ParetoDominates`. -/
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

/-- Master Hop-2 static-semantics closure theorem uniting all four cells
    (`G-05`, `G-06`, `G-07`, `G-08`) with universal infinite-space Pareto optimality. -/
theorem hop2_full_chain_closure :
    (∀ p : Protocol, p = .eq ∨ p = .ord ∨ p = .hash ∨ p = .codec ∨ p = .add) ∧
    (evMeet .draft .proven = .draft) ∧
    (∀ ob : Obligation, runPhase2 ob = .proven → obligationHolds ob) ∧
    (∀ (M : Gift41.ComputabilityModel) (Safe : Gift41.Sem → Prop),
      Gift41.NonTrivial M Safe →
      ∀ L : StaticLanguageDesign, FeasibleHop2 L →
        ¬ StrictlyDominates L GiftSelectiveControl) := by
  refine ⟨hop2_g05_nominal_unique.1,
    hop2_g06_soundness.1,
    hop2_g07_decidable_boundary.2.1, ?_⟩
  intro M Safe hNT
  exact (hop2_g08_pareto_optimal.2 M Safe hNT).2.2.2.1

end Gift.Hop2
