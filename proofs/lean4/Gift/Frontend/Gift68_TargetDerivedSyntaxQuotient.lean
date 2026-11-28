-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M1) @spec(SPEC-M2) @spec(SPEC-CONST-00) @spec(SPEC-INFO-02)
-- @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-! # Gift68 — Target-Language-Derived Syntax Quotient & Zero-Conditional-Entropy Optimality

Formalizes the target-language-derived quotient theorem
("Target-Language-Derived Quotient & Zero-Conditional-Entropy Syntax Optimality"):
every mechanical target-language tax whose value is deterministically derivable from
`(TargetLang, IntentCore)` carries zero conditional entropy `H(x | AST, ∂) = 0`,
contributes zero observational behavior, and strictly increases surface syntactic/token
entropy if exposed in the surface language.

Consequently, the zero-tax target quotient `GiftQuotient` strictly Pareto-dominates
every surface language retaining `≥ 1` derivable target-language tax across all 5
compilation targets (`rust0`, `wasmWit`, `noStdEmbedded`, `giftVm`, `polyglotSdk`),
while the 6 Selective Control coordinates form an irreducible semantic basis. -/

import Gift.Core.Gift59_ParetoOptimalityFoundations

namespace Gift.TargetQuotient

/-! ## 1. Compilation Targets, 9 Derivable Mechanical Taxes, and 6 Selective Control Coordinates -/

/-- The 5 canonical compilation targets of the Gift compiler pipeline. -/
inductive TargetLang where
  | rust0
  | wasmWit
  | noStdEmbedded
  | giftVm
  | polyglotSdk
  deriving DecidableEq, Repr

/-- The 9 target-language mechanical taxes deterministically derivable from
    `(TargetLang, IntentCore)` with zero conditional entropy `H(x | AST, ∂) = 0`. -/
inductive DerivableTax where
  | lifetime
  | borrowMode
  | asyncColor
  | turbofish
  | autoTraitBound
  | bitwidthPack
  | stackFraming
  | wireTagNumber
  | proofPlumbing
  deriving DecidableEq, Repr

/-- The 6 irreducible human-intent Selective Control coordinates. -/
inductive SelectiveControlCoord where
  | domainType
  | effectRow
  | failureChannel
  | declarativeSpec
  | stateTransition
  | zoneBoundary
  deriving DecidableEq, Repr

def allTargets : List TargetLang :=
  [.rust0, .wasmWit, .noStdEmbedded, .giftVm, .polyglotSdk]

def allDerivableTaxes : List DerivableTax :=
  [.lifetime, .borrowMode, .asyncColor, .turbofish, .autoTraitBound,
   .bitwidthPack, .stackFraming, .wireTagNumber, .proofPlumbing]

def allSelectiveCoords : List SelectiveControlCoord :=
  [.domainType, .effectRow, .failureChannel, .declarativeSpec,
   .stateTransition, .zoneBoundary]

theorem allTargets_length : allTargets.length = 5 := rfl
theorem allDerivableTaxes_length : allDerivableTaxes.length = 9 := rfl
theorem allSelectiveCoords_length : allSelectiveCoords.length = 6 := rfl

theorem mem_allTargets (t : TargetLang) : t ∈ allTargets := by
  cases t
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))

theorem mem_allDerivableTaxes (d : DerivableTax) : d ∈ allDerivableTaxes := by
  cases d
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))))))

theorem mem_allSelectiveCoords (c : SelectiveControlCoord) : c ∈ allSelectiveCoords := by
  cases c
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))

/-! ## 2. Minimal Intent Core (`IntentCore`) and Target Mechanical Fiber (`TargetProgram`) -/

/-- Minimal human-intent AST over the 6 orthogonal Selective Control coordinates. -/
structure IntentCore where
  domainType      : Nat
  effectRow       : Nat
  failureChannel  : Nat
  declarativeSpec : Nat
  stateTransition : Nat
  zoneBoundary    : Nat
  deriving DecidableEq, Repr

def IntentCore.coord (i : IntentCore) : SelectiveControlCoord → Nat
  | .domainType      => i.domainType
  | .effectRow       => i.effectRow
  | .failureChannel  => i.failureChannel
  | .declarativeSpec => i.declarativeSpec
  | .stateTransition => i.stateTransition
  | .zoneBoundary    => i.zoneBoundary

def IntentCore.withCoord (i : IntentCore) (c : SelectiveControlCoord) (v : Nat) : IntentCore :=
  match c with
  | .domainType      => { i with domainType := v }
  | .effectRow       => { i with effectRow := v }
  | .failureChannel  => { i with failureChannel := v }
  | .declarativeSpec => { i with declarativeSpec := v }
  | .stateTransition => { i with stateTransition := v }
  | .zoneBoundary    => { i with zoneBoundary := v }

theorem IntentCore.coord_withCoord_eq
    (i : IntentCore) (c : SelectiveControlCoord) (v : Nat) :
    (i.withCoord c v).coord c = v := by
  cases c <;> rfl

theorem IntentCore.coord_withCoord_ne
    (i : IntentCore) (c c' : SelectiveControlCoord) (v : Nat) (hne : c' ≠ c) :
    (i.withCoord c v).coord c' = i.coord c' := by
  cases c <;> cases c' <;> first | exact absurd rfl hne | rfl

theorem IntentCore.ext_coord (i₁ i₂ : IntentCore)
    (h : ∀ c : SelectiveControlCoord, i₁.coord c = i₂.coord c) : i₁ = i₂ := by
  cases i₁
  cases i₂
  have h0 := h .domainType
  have h1 := h .effectRow
  have h2 := h .failureChannel
  have h3 := h .declarativeSpec
  have h4 := h .stateTransition
  have h5 := h .zoneBoundary
  simp only [IntentCore.coord] at h0 h1 h2 h3 h4 h5
  subst h0
  subst h1
  subst h2
  subst h3
  subst h4
  subst h5
  rfl

/-- Target-specific mechanical fiber storing concrete realizations of all 9 derivable taxes. -/
structure TargetFiber where
  lifetime       : Nat
  borrowMode     : Nat
  asyncColor     : Nat
  turbofish      : Nat
  autoTraitBound : Nat
  bitwidthPack   : Nat
  stackFraming   : Nat
  wireTagNumber  : Nat
  proofPlumbing  : Nat
  deriving DecidableEq, Repr

def TargetFiber.eval (f : TargetFiber) : DerivableTax → Nat
  | .lifetime       => f.lifetime
  | .borrowMode     => f.borrowMode
  | .asyncColor     => f.asyncColor
  | .turbofish      => f.turbofish
  | .autoTraitBound => f.autoTraitBound
  | .bitwidthPack   => f.bitwidthPack
  | .stackFraming   => f.stackFraming
  | .wireTagNumber  => f.wireTagNumber
  | .proofPlumbing  => f.proofPlumbing

/-- A lowered target-language program: the quotient intent core plus the target fiber. -/
structure TargetProgram where
  intent : IntentCore
  fiber  : TargetFiber
  deriving DecidableEq, Repr

/-! ## 3. Deterministic Target Synthesis (`synthTarget`) & Quotient Projection (`projectIntent`) -/

def targetCode : TargetLang → Nat
  | .rust0         => 1
  | .wasmWit       => 2
  | .noStdEmbedded => 3
  | .giftVm        => 4
  | .polyglotSdk   => 5

/-- Deterministic synthesis of each of the 9 mechanical taxes from `(t, i)`. -/
def deriveTax (t : TargetLang) (i : IntentCore) : DerivableTax → Nat
  | .lifetime       => i.zoneBoundary + targetCode t
  | .borrowMode     => i.stateTransition + i.zoneBoundary
  | .asyncColor     => i.effectRow * targetCode t
  | .turbofish      => i.domainType + targetCode t
  | .autoTraitBound => i.domainType + i.effectRow
  | .bitwidthPack   => i.domainType * 8 + targetCode t
  | .stackFraming   => i.zoneBoundary * 4 + i.stateTransition
  | .wireTagNumber  => i.domainType + i.failureChannel + 1
  | .proofPlumbing  => i.declarativeSpec + i.stateTransition

/-- Deterministic synthesis of the full 9-tax target fiber. -/
def deriveFiber (t : TargetLang) (i : IntentCore) : TargetFiber where
  lifetime       := deriveTax t i .lifetime
  borrowMode     := deriveTax t i .borrowMode
  asyncColor     := deriveTax t i .asyncColor
  turbofish      := deriveTax t i .turbofish
  autoTraitBound := deriveTax t i .autoTraitBound
  bitwidthPack   := deriveTax t i .bitwidthPack
  stackFraming   := deriveTax t i .stackFraming
  wireTagNumber  := deriveTax t i .wireTagNumber
  proofPlumbing  := deriveTax t i .proofPlumbing

theorem deriveFiber_eval (t : TargetLang) (i : IntentCore) (d : DerivableTax) :
    (deriveFiber t i).eval d = deriveTax t i d := by
  cases d <;> rfl

/-- Deterministic compiler synthesis from the quotient `IntentCore` to a `TargetProgram`. -/
def synthTarget (t : TargetLang) (i : IntentCore) : TargetProgram where
  intent := i
  fiber  := deriveFiber t i

/-- Quotient projection forgetting the derivable mechanical fiber to recover `IntentCore`. -/
def projectIntent (_t : TargetLang) (p : TargetProgram) : IntentCore :=
  p.intent

/-- A target program is well-formed for `t` when its mechanical fiber equals `deriveFiber t p.intent`. -/
def WellFormedTarget (t : TargetLang) (p : TargetProgram) : Prop :=
  p.fiber = deriveFiber t p.intent

/-- **Theorem 1 (`target_quotient_roundtrip`)**:
    Projecting a deterministically synthesized target program recovers the exact `IntentCore`
    across all 5 compilation targets. -/
theorem target_quotient_roundtrip :
    ∀ (t : TargetLang) (i : IntentCore), projectIntent t (synthTarget t i) = i :=
  fun _ _ => rfl

theorem synthTarget_wellFormed (t : TargetLang) (i : IntentCore) :
    WellFormedTarget t (synthTarget t i) :=
  rfl

/-- Uniqueness of the canonical section: any well-formed target program with quotient `i`
    is definitionally equal to `synthTarget t i`. -/
theorem synthTarget_unique_wellFormed (t : TargetLang) (p : TargetProgram) (i : IntentCore)
    (hwf : WellFormedTarget t p) (hproj : projectIntent t p = i) :
    p = synthTarget t i := by
  cases p with
  | mk pi pf =>
    unfold projectIntent at hproj
    unfold WellFormedTarget at hwf
    subst hproj
    unfold synthTarget
    subst hwf
    rfl

/-- Zero conditional choice (`H(fiber(d) | AST, ∂) = log₂ 1 = 0`): for any target `t`,
    intent `i`, and derivable tax `d`, the fiber coordinate of every well-formed program
    is uniquely pinned to `deriveTax t i d`. -/
theorem conditional_entropy_zero_of_wellFormed
    (t : TargetLang) (p : TargetProgram) (i : IntentCore) (d : DerivableTax)
    (hwf : WellFormedTarget t p) (hproj : projectIntent t p = i) :
    p.fiber.eval d = deriveTax t i d := by
  have hp : p = synthTarget t i := synthTarget_unique_wellFormed t p i hwf hproj
  rw [hp]
  exact deriveFiber_eval t i d

/-! ## 4. Observational Semantics & Zero-Conditional-Entropy Erasure -/

/-- Observable runtime/verification behavior across the 6 Selective Control dimensions. -/
structure ObsBehavior where
  dataShape     : Nat
  effectTrace   : Nat
  outcomeCode   : Nat
  specVerdict   : Nat
  stateDelta    : Nat
  isolationZone : Nat
  deriving DecidableEq, Repr

/-- Pure semantic evaluator over the quotient `IntentCore`. -/
def evalIntent (i : IntentCore) : ObsBehavior where
  dataShape     := i.domainType
  effectTrace   := i.effectRow
  outcomeCode   := i.failureChannel
  specVerdict   := i.declarativeSpec
  stateDelta    := i.stateTransition
  isolationZone := i.zoneBoundary

/-- Observational semantics of a lowered target program, factoring through the quotient core. -/
def obsBehavior (t : TargetLang) (p : TargetProgram) : ObsBehavior :=
  evalIntent (projectIntent t p)

theorem obsBehavior_factors_through_quotient (t : TargetLang) (p : TargetProgram) :
    obsBehavior t p = evalIntent (projectIntent t p) :=
  rfl

theorem obsBehavior_fiber_irrelevant (t : TargetLang) (i : IntentCore)
    (f₁ f₂ : TargetFiber) :
    obsBehavior t ⟨i, f₁⟩ = obsBehavior t ⟨i, f₂⟩ :=
  rfl

/-- Cross-target observational invariance: synthesizing the same `IntentCore` to any two
    of the 5 compilation targets yields identical observable behavior. -/
theorem obsBehavior_target_invariant (t₁ t₂ : TargetLang) (i : IntentCore) :
    obsBehavior t₁ (synthTarget t₁ i) = obsBehavior t₂ (synthTarget t₂ i) :=
  rfl

theorem evalIntent_injective (i₁ i₂ : IntentCore) (h : evalIntent i₁ = evalIntent i₂) :
    i₁ = i₂ := by
  cases i₁
  cases i₂
  unfold evalIntent at h
  cases h
  rfl

/-- **Theorem 2 (`derivable_fiber_zero_conditional_entropy`)**:
    Any two target programs with the same quotient `IntentCore` have identical observable
    behavior, proving the entire 9-tax mechanical fiber is observationally erasable. -/
theorem derivable_fiber_zero_conditional_entropy :
    ∀ (t : TargetLang) (p₁ p₂ : TargetProgram),
      projectIntent t p₁ = projectIntent t p₂ → obsBehavior t p₁ = obsBehavior t p₂ := by
  intro t p₁ p₂ hproj
  unfold obsBehavior
  rw [hproj]

/-- Exact soundness characterization: observational equivalence on `TargetProgram` coincides
    with quotient equivalence under `projectIntent`. -/
theorem obsBehavior_eq_iff_projectIntent_eq (t : TargetLang) (p₁ p₂ : TargetProgram) :
    obsBehavior t p₁ = obsBehavior t p₂ ↔ projectIntent t p₁ = projectIntent t p₂ :=
  ⟨fun h => evalIntent_injective _ _ h, derivable_fiber_zero_conditional_entropy t p₁ p₂⟩

/-! ## 5. Surface Syntactic Entropy & Strict Pareto Dominance of `GiftQuotient` -/

/-- Strict positive token/syntactic entropy overhead of each exposed derivable tax. -/
def taxEntropyCost : DerivableTax → Nat
  | .lifetime       => 2
  | .borrowMode     => 1
  | .asyncColor     => 2
  | .turbofish      => 2
  | .autoTraitBound => 2
  | .bitwidthPack   => 1
  | .stackFraming   => 2
  | .wireTagNumber  => 1
  | .proofPlumbing  => 3

theorem taxEntropyCost_pos (d : DerivableTax) : 0 < taxEntropyCost d := by
  cases d <;> decide

def taxListEntropy : List DerivableTax → Nat
  | []        => 0
  | d :: rest => taxEntropyCost d + taxListEntropy rest

theorem taxListEntropy_pos_of_length_ge_one (xs : List DerivableTax)
    (hlen : 1 ≤ xs.length) : 0 < taxListEntropy xs := by
  cases xs with
  | nil => cases hlen
  | cons d rest =>
    unfold taxListEntropy
    have hpos : 0 < taxEntropyCost d := taxEntropyCost_pos d
    omega

/-- A surface language over the 6 Selective Control coordinates plus a finite list
    of exposed target-language mechanical taxes. -/
structure SurfaceLanguage where
  baseIntentEntropy : Nat
  exposedTaxes      : List DerivableTax
  deriving DecidableEq, Repr

def surfaceEntropy (L : SurfaceLanguage) : Nat :=
  L.baseIntentEntropy + taxListEntropy L.exposedTaxes

def addTax (L : SurfaceLanguage) (d : DerivableTax) : SurfaceLanguage :=
  { L with exposedTaxes := d :: L.exposedTaxes }

/-- Observable expressive power of a surface language `L` on target `t`. -/
def RealizableBehavior (_L : SurfaceLanguage) (t : TargetLang) (b : ObsBehavior) : Prop :=
  ∃ (p : TargetProgram), obsBehavior t p = b

theorem realizable_iff_intent_exists (L : SurfaceLanguage) (t : TargetLang) (b : ObsBehavior) :
    RealizableBehavior L t b ↔ ∃ (i : IntentCore), obsBehavior t (synthTarget t i) = b := by
  constructor
  · intro ⟨p, hp⟩
    exact ⟨projectIntent t p, hp⟩
  · intro ⟨i, hi⟩
    exact ⟨synthTarget t i, hi⟩

/-- **Theorem 3 (`mechanical_tax_strictly_increases_entropy`)**:
    Adding any derivable target-language tax `d : DerivableTax` to a surface language `L`
    strictly increases syntactic/token entropy while leaving observable expressive power
    completely unchanged across every target language. -/
theorem mechanical_tax_strictly_increases_entropy
    (L : SurfaceLanguage) (d : DerivableTax) :
    surfaceEntropy L < surfaceEntropy (addTax L d) ∧
    (∀ (t : TargetLang) (b : ObsBehavior),
      RealizableBehavior (addTax L d) t b ↔ RealizableBehavior L t b) := by
  refine ⟨?_, fun _ _ => Iff.rfl⟩
  unfold surfaceEntropy addTax taxListEntropy
  have hpos : 0 < taxEntropyCost d := taxEntropyCost_pos d
  omega

/-- The zero-tax target-derived quotient language `GiftQuotient`. -/
def GiftQuotient (baseEntropy : Nat) : SurfaceLanguage where
  baseIntentEntropy := baseEntropy
  exposedTaxes      := []

/-- Multi-objective cost vector minimized by surface languages:
    (0) total surface syntactic/token entropy,
    (1) exposed mechanical tax count,
    (2) derivable conditional-entropy overhead. -/
def quotientCostVec (L : SurfaceLanguage) (k : Fin 3) : Nat :=
  match k.val with
  | 0 => surfaceEntropy L
  | 1 => L.exposedTaxes.length
  | _ => taxListEntropy L.exposedTaxes

/-- Strict Pareto dominance in cost-minimization order, bridged directly to
    `Gift.Pareto.ParetoDominates` from `Gift59_ParetoOptimalityFoundations`. -/
def QuotientStrictlyDominates (L₁ L₂ : SurfaceLanguage) : Prop :=
  Gift.Pareto.ParetoDominates (quotientCostVec L₂) (quotientCostVec L₁)

private theorem fin3_forall {P : Fin 3 → Prop}
    (h0 : P ⟨0, by decide⟩) (h1 : P ⟨1, by decide⟩) (h2 : P ⟨2, by decide⟩) :
    ∀ i : Fin 3, P i := by
  intro ⟨v, hv⟩
  match v, hv with
  | 0, _     => exact h0
  | 1, _     => exact h1
  | 2, _     => exact h2
  | n + 3, h => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 3 n))

/-- **Theorem 4 (`strict_dominance_of_zero_tax_quotient`)**:
    Any surface language `L'` retaining `≥ 1` derivable target-language tax
    (with base intent entropy at least `base`) is strictly Pareto-dominated by
    the zero-tax quotient `GiftQuotient base`. -/
theorem strict_dominance_of_zero_tax_quotient
    (base : Nat) (L' : SurfaceLanguage)
    (hbase : base ≤ L'.baseIntentEntropy)
    (htax : 1 ≤ L'.exposedTaxes.length) :
    QuotientStrictlyDominates (GiftQuotient base) L' := by
  have hent : 0 < taxListEntropy L'.exposedTaxes :=
    taxListEntropy_pos_of_length_ge_one L'.exposedTaxes htax
  have h0 : surfaceEntropy (GiftQuotient base) < surfaceEntropy L' := by
    unfold surfaceEntropy GiftQuotient taxListEntropy
    omega
  have h1 : (GiftQuotient base).exposedTaxes.length ≤ L'.exposedTaxes.length :=
    Nat.zero_le _
  have h2 : taxListEntropy (GiftQuotient base).exposedTaxes ≤ taxListEntropy L'.exposedTaxes :=
    Nat.zero_le _
  refine ⟨fin3_forall (Nat.le_of_lt h0) h1 h2, ⟨⟨0, by decide⟩, h0⟩⟩

/-- Universal infinite-space Pareto non-dominance: no feasible surface language `L'`
    can strictly Pareto-dominate `GiftQuotient base`. -/
theorem giftQuotient_pareto_undominated
    (base : Nat) (L' : SurfaceLanguage)
    (hbase : base ≤ L'.baseIntentEntropy) :
    ¬ QuotientStrictlyDominates L' (GiftQuotient base) := by
  intro ⟨_, ⟨⟨v, hv⟩, hlt⟩⟩
  match v, hv, hlt with
  | 0, _, h =>
    unfold quotientCostVec surfaceEntropy GiftQuotient taxListEntropy at h
    omega
  | 1, _, h =>
    unfold quotientCostVec GiftQuotient at h
    exact Nat.not_lt_zero _ h
  | 2, _, h =>
    unfold quotientCostVec GiftQuotient taxListEntropy at h
    exact Nat.not_lt_zero _ h
  | n + 3, hlt3, _ =>
    exact absurd hlt3 (Nat.not_lt.mpr (Nat.le_add_left 3 n))

/-! ## 6. Irreducible 6-Coordinate Selective Control Basis Completeness -/

def baseIntent : IntentCore := ⟨0, 0, 0, 0, 0, 0⟩

/-- Two intent cores differ strictly on coordinate `c` and agree on all other 5 coordinates. -/
def DiffersOnlyOn (c : SelectiveControlCoord) (i₁ i₂ : IntentCore) : Prop :=
  i₁.coord c ≠ i₂.coord c ∧
  ∀ (c' : SelectiveControlCoord), c' ≠ c → i₁.coord c' = i₂.coord c'

/-- **Theorem 5 (`irreducible_basis_completeness`)**:
    For every target `t : TargetLang` and every Selective Control coordinate
    `c : SelectiveControlCoord`, there exist two well-formed target programs differing
    ONLY on `c` with strictly distinct observable behaviors (`obsBehavior t p₁ ≠ obsBehavior t p₂`).
    Hence no coordinate of the 6-coordinate basis can be quotiented away without semantic loss. -/
theorem irreducible_basis_completeness (t : TargetLang) (c : SelectiveControlCoord) :
    ∃ (p₁ p₂ : TargetProgram),
      WellFormedTarget t p₁ ∧
      WellFormedTarget t p₂ ∧
      DiffersOnlyOn c (projectIntent t p₁) (projectIntent t p₂) ∧
      obsBehavior t p₁ ≠ obsBehavior t p₂ := by
  refine ⟨synthTarget t baseIntent, synthTarget t (baseIntent.withCoord c 1),
    synthTarget_wellFormed t baseIntent,
    synthTarget_wellFormed t (baseIntent.withCoord c 1), ?_, ?_⟩
  · refine ⟨?_, ?_⟩
    · rw [target_quotient_roundtrip, target_quotient_roundtrip, IntentCore.coord_withCoord_eq]
      cases c <;> decide
    · intro c' hne
      rw [target_quotient_roundtrip, target_quotient_roundtrip,
          IntentCore.coord_withCoord_ne baseIntent c c' 1 hne]
  · intro heq
    have hi : baseIntent = baseIntent.withCoord c 1 :=
      evalIntent_injective baseIntent (baseIntent.withCoord c 1) heq
    have hcoord : baseIntent.coord c = (baseIntent.withCoord c 1).coord c :=
      congrArg (fun i => i.coord c) hi
    rw [IntentCore.coord_withCoord_eq] at hcoord
    cases c <;> exact absurd hcoord (by decide)

/-! ## 7. Master Theorem: Universal Target-Language-Derived Syntax Optimality -/

/-- **Theorem 6 (`universal_target_derived_syntax_optimality`)**:
    Master theorem combining:
    1. Exact round-trip fidelity (`projectIntent t (synthTarget t i) = i`) across all 5 targets;
    2. Zero-conditional-entropy erasure (`H(fiber | AST, ∂) = 0`) of all 9 derivable taxes;
    3. Cross-target observational invariance across all 5 compilation targets;
    4. Strict Pareto dominance of `GiftQuotient` over any tax-retaining surface language
       plus universal Pareto non-dominance over all feasible surface languages;
    5. Irreducible completeness of the 6 Selective Control coordinates across all 5 targets. -/
theorem universal_target_derived_syntax_optimality :
    (∀ (t : TargetLang) (i : IntentCore), projectIntent t (synthTarget t i) = i) ∧
    (∀ (t : TargetLang) (p₁ p₂ : TargetProgram),
      projectIntent t p₁ = projectIntent t p₂ → obsBehavior t p₁ = obsBehavior t p₂) ∧
    (∀ (t₁ t₂ : TargetLang) (i : IntentCore),
      obsBehavior t₁ (synthTarget t₁ i) = obsBehavior t₂ (synthTarget t₂ i)) ∧
    ((∀ (base : Nat) (L' : SurfaceLanguage),
      base ≤ L'.baseIntentEntropy → 1 ≤ L'.exposedTaxes.length →
      QuotientStrictlyDominates (GiftQuotient base) L') ∧
     (∀ (base : Nat) (L' : SurfaceLanguage),
      base ≤ L'.baseIntentEntropy →
      ¬ QuotientStrictlyDominates L' (GiftQuotient base))) ∧
    (∀ (t : TargetLang) (c : SelectiveControlCoord),
      ∃ (p₁ p₂ : TargetProgram),
        WellFormedTarget t p₁ ∧
        WellFormedTarget t p₂ ∧
        DiffersOnlyOn c (projectIntent t p₁) (projectIntent t p₂) ∧
        obsBehavior t p₁ ≠ obsBehavior t p₂) :=
  ⟨target_quotient_roundtrip,
   derivable_fiber_zero_conditional_entropy,
   obsBehavior_target_invariant,
   ⟨strict_dominance_of_zero_tax_quotient, giftQuotient_pareto_undominated⟩,
   irreducible_basis_completeness⟩

end Gift.TargetQuotient
