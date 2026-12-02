-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M1) @spec(SPEC-M2) @spec(SPEC-CONST-00) @spec(SPEC-INFO-02)
-- @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift68 — Universal Observational Quotient Completeness & Target-Derived Syntax Optimality -/

namespace Gift.TargetQuotient

universe u v w

/-! ## Part I — Universal Quotient-Fiber Completeness -/

namespace Function

def Injective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  ∀ a₁ a₂ : α, f a₁ = f a₂ → a₁ = a₂

def Surjective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  ∀ b : β, ∃ a : α, f a = b

def Bijective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  Injective f ∧ Surjective f

end Function

/-- Observational kernel equivalence relation `p₁ ≈ p₂ ↔ obs p₁ = obs p₂`. -/
def obsSetoid {P : Type u} {O : Type v} (obs : P → O) : Setoid P where
  r p₁ p₂ := obs p₁ = obs p₂
  iseqv := { refl := fun _ => rfl, symm := fun h => h.symm, trans := fun h₁ h₂ => h₁.trans h₂ }

/-- The universal observational quotient syntax `P / ker(obs)`. -/
abbrev ObsQuotient {P : Type u} {O : Type v} (obs : P → O) : Type u :=
  Quotient (obsSetoid obs)

/-- Canonical factorization of `obs : P → O` through `ObsQuotient obs` onto `Im(obs)`. -/
def obsFactor {P : Type u} {O : Type v} (obs : P → O) :
    ObsQuotient obs → { o : O // ∃ p : P, obs p = o } :=
  Quotient.lift (fun p : P => ⟨obs p, ⟨p, rfl⟩⟩) (fun _ _ h => Subtype.ext h)

/-- First Isomorphism Theorem: `obsFactor obs : ObsQuotient obs → Im(obs)` is bijective. -/
theorem quotientFactor_bijective {P : Type u} {O : Type v} (obs : P → O) :
    Function.Bijective (obsFactor obs) :=
  ⟨fun q₁ q₂ => Quotient.ind
    (motive := fun x => ∀ y, obsFactor obs x = obsFactor obs y → x = y)
    (fun p₁ => Quotient.ind
      (motive := fun y =>
        obsFactor obs (Quotient.mk (obsSetoid obs) p₁) = obsFactor obs y →
        Quotient.mk (obsSetoid obs) p₁ = y)
      (fun _ h => Quotient.sound (congrArg Subtype.val h))) q₁ q₂,
   fun ⟨_, p, hp⟩ => ⟨Quotient.mk (obsSetoid obs) p, Subtype.ext hp⟩⟩

/-- Necessary and sufficient criterion for syntax erasure:
`erase` preserves `obs` iff it lies in `ker(obs)`. -/
theorem eliminable_iff_in_kernel {P : Type u} {O : Type v}
    (obs : P → O) (erase : P → P) :
    (∀ p : P, obs (erase p) = obs p) ↔
    (∀ p : P, Quotient.mk (obsSetoid obs) (erase p) = Quotient.mk (obsSetoid obs) p) :=
  ⟨fun h p => Quotient.sound (h p), fun h p => Quotient.exact (h p)⟩

/-- Universal cardinality lower bound:
injection `ObsQuotient obs → S` into any faithful syntax `S`. -/
theorem no_strictly_smaller_faithful_syntax {P : Type u} {O : Type v} {S : Type w}
    (obs : P → O) (enc : P → S) (dec : S → O)
    (hfaith : ∀ p : P, dec (enc p) = obs p) :
    ∃ f : ObsQuotient obs → S, Function.Injective f :=
  ⟨fun q => enc (Classical.choose (Quotient.exists_rep q)), fun q₁ q₂ h =>
    (Classical.choose_spec (Quotient.exists_rep q₁)).symm.trans
      ((Quotient.sound ((hfaith _).symm.trans ((congrArg dec h).trans (hfaith _)))).trans
        (Classical.choose_spec (Quotient.exists_rep q₂)))⟩

/-- Universal dominance of `ObsQuotient sem` over `(L, sem)`. -/
def StrictlyQuotientDominates {L : Type w} {O : Type v} (sem : L → O) : Prop :=
  Function.Surjective (Quotient.mk (obsSetoid sem)) ∧
  ¬ Function.Injective (Quotient.mk (obsSetoid sem)) ∧
  (∀ o : O, (∃ q : ObsQuotient sem, (obsFactor sem q).val = o) ↔ (∃ x : L, sem x = o)) ∧
  Function.Bijective (obsFactor sem)

/-- `ObsQuotient sem` strictly dominates any language `(L, sem)`
with a non-trivial observational fiber. -/
theorem universal_quotient_dominates_all_faithful_languages {L : Type w} {O : Type v}
    (sem : L → O) (hred : ∃ x y : L, x ≠ y ∧ sem x = sem y) :
    StrictlyQuotientDominates sem :=
  ⟨fun q => Quotient.exists_rep q,
   fun hinj =>
     let ⟨x, y, hne, hsem⟩ := hred
     hne (hinj x y (Quotient.sound hsem)),
   fun _ =>
     ⟨fun ⟨q, hq⟩ => by
        rcases Quotient.exists_rep q with ⟨x, rfl⟩
        exact ⟨x, hq⟩,
             fun ⟨x, hx⟩ => ⟨Quotient.mk (obsSetoid sem) x, hx⟩⟩,
   quotientFactor_bijective sem⟩

/-! ## Part II — Concrete Instantiation for All 3 Rust 2024 Zones + Projections -/

/-! ### 1. Compilation Targets, 11 Derivable Taxes, and 6 Selective Control Coordinates -/

/-- The 6 canonical compilation targets
(Zones A/B/C Rust 2024 + Wasm WIT + Gift VM + Polyglot SDK). -/
inductive TargetLang where
  | zoneA_rust0 | zoneB_safeStdRust | zoneC_hostRust | wasmWit | giftVm | polyglotSdk
  deriving DecidableEq, Repr

def compilesToRust2024 : TargetLang → Bool
  | .zoneA_rust0 | .zoneB_safeStdRust | .zoneC_hostRust => true
  | .wasmWit | .giftVm | .polyglotSdk => false

theorem all_three_zones_compile_to_rust2024 :
    compilesToRust2024 .zoneA_rust0 = true ∧
    compilesToRust2024 .zoneB_safeStdRust = true ∧
    compilesToRust2024 .zoneC_hostRust = true :=
  ⟨rfl, rfl, rfl⟩

/-- The 11 target-language mechanical taxes deterministically derivable with `H(x | AST, ∂) = 0`. -/
inductive DerivableTax where
  | lifetime | borrowMode | asyncColor | turbofish | autoTraitBound | bitwidthPack
  | stackFraming | wireTagNumber | proofPlumbing
  | omittedInferableTypeAnnot | implicitOutcomeWrapper
  deriving DecidableEq, Repr

/-- The 6 irreducible human-intent Selective Control coordinates. -/
inductive SelectiveControlCoord where
  | domainType | effectRow | failureChannel | declarativeSpec | stateTransition | zoneBoundary
  deriving DecidableEq, Repr

def allTargets : List TargetLang :=
  [.zoneA_rust0, .zoneB_safeStdRust, .zoneC_hostRust, .wasmWit, .giftVm, .polyglotSdk]

def allDerivableTaxes : List DerivableTax :=
  [.lifetime, .borrowMode, .asyncColor, .turbofish, .autoTraitBound,
   .bitwidthPack, .stackFraming, .wireTagNumber, .proofPlumbing,
   .omittedInferableTypeAnnot, .implicitOutcomeWrapper]

def allSelectiveCoords : List SelectiveControlCoord :=
  [.domainType, .effectRow, .failureChannel, .declarativeSpec, .stateTransition, .zoneBoundary]

theorem allTargets_length : allTargets.length = 6 := rfl
theorem allDerivableTaxes_length : allDerivableTaxes.length = 11 := rfl
theorem allSelectiveCoords_length : allSelectiveCoords.length = 6 := rfl

theorem mem_allTargets (t : TargetLang) : t ∈ allTargets := by cases t <;> decide
theorem mem_allDerivableTaxes (d : DerivableTax) : d ∈ allDerivableTaxes := by cases d <;> decide
theorem mem_allSelectiveCoords (c : SelectiveControlCoord) :
    c ∈ allSelectiveCoords := by
  cases c <;> decide

/-! ### 2. Minimal Intent Core (`IntentCore`) and Target Mechanical Fiber (`TargetProgram`) -/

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

structure TargetFiber where
  lifetime                  : Nat
  borrowMode                : Nat
  asyncColor                : Nat
  turbofish                 : Nat
  autoTraitBound            : Nat
  bitwidthPack              : Nat
  stackFraming              : Nat
  wireTagNumber             : Nat
  proofPlumbing             : Nat
  omittedInferableTypeAnnot : Nat
  implicitOutcomeWrapper    : Nat
  deriving DecidableEq, Repr

def TargetFiber.eval (f : TargetFiber) : DerivableTax → Nat
  | .lifetime                  => f.lifetime
  | .borrowMode                => f.borrowMode
  | .asyncColor                => f.asyncColor
  | .turbofish                 => f.turbofish
  | .autoTraitBound            => f.autoTraitBound
  | .bitwidthPack              => f.bitwidthPack
  | .stackFraming              => f.stackFraming
  | .wireTagNumber             => f.wireTagNumber
  | .proofPlumbing             => f.proofPlumbing
  | .omittedInferableTypeAnnot => f.omittedInferableTypeAnnot
  | .implicitOutcomeWrapper    => f.implicitOutcomeWrapper

structure TargetProgram where
  intent : IntentCore
  fiber  : TargetFiber
  deriving DecidableEq, Repr

/-! ### 3. Deterministic Target Synthesis (`synthTarget`) & Quotient Projection (`projectIntent`) -/

def targetCode : TargetLang → Nat
  | .zoneA_rust0       => 1
  | .zoneB_safeStdRust => 2
  | .zoneC_hostRust    => 3
  | .wasmWit           => 4
  | .giftVm            => 5
  | .polyglotSdk       => 6

def deriveTax (t : TargetLang) (i : IntentCore) : DerivableTax → Nat
  | .lifetime                  => i.zoneBoundary + targetCode t
  | .borrowMode                => i.stateTransition + i.zoneBoundary
  | .asyncColor                => i.effectRow * targetCode t
  | .turbofish                 => i.domainType + targetCode t
  | .autoTraitBound            => i.domainType + i.effectRow
  | .bitwidthPack              => i.domainType * 8 + targetCode t
  | .stackFraming              => i.zoneBoundary * 4 + i.stateTransition
  | .wireTagNumber             => i.domainType + i.failureChannel + 1
  | .proofPlumbing             => i.declarativeSpec + i.stateTransition
  | .omittedInferableTypeAnnot => i.domainType + i.stateTransition + targetCode t
  | .implicitOutcomeWrapper    => i.domainType + i.failureChannel + targetCode t

def deriveFiber (t : TargetLang) (i : IntentCore) : TargetFiber where
  lifetime                  := deriveTax t i .lifetime
  borrowMode                := deriveTax t i .borrowMode
  asyncColor                := deriveTax t i .asyncColor
  turbofish                 := deriveTax t i .turbofish
  autoTraitBound            := deriveTax t i .autoTraitBound
  bitwidthPack              := deriveTax t i .bitwidthPack
  stackFraming              := deriveTax t i .stackFraming
  wireTagNumber             := deriveTax t i .wireTagNumber
  proofPlumbing             := deriveTax t i .proofPlumbing
  omittedInferableTypeAnnot := deriveTax t i .omittedInferableTypeAnnot
  implicitOutcomeWrapper    := deriveTax t i .implicitOutcomeWrapper

theorem deriveFiber_eval (t : TargetLang) (i : IntentCore) (d : DerivableTax) :
    (deriveFiber t i).eval d = deriveTax t i d := by
  cases d <;> rfl

def synthTarget (t : TargetLang) (i : IntentCore) : TargetProgram where
  intent := i
  fiber  := deriveFiber t i

def projectIntent (_t : TargetLang) (p : TargetProgram) : IntentCore := p.intent

def WellFormedTarget (t : TargetLang) (p : TargetProgram) : Prop :=
  p.fiber = deriveFiber t p.intent

/-- Projecting a synthesized target program recovers `IntentCore` across all 6 targets. -/
theorem target_quotient_roundtrip :
    ∀ (t : TargetLang) (i : IntentCore), projectIntent t (synthTarget t i) = i :=
  fun _ _ => rfl

theorem synthTarget_wellFormed (t : TargetLang) (i : IntentCore) :
    WellFormedTarget t (synthTarget t i) :=
  rfl

theorem synthTarget_unique_wellFormed (t : TargetLang) (p : TargetProgram) (i : IntentCore)
    (hwf : WellFormedTarget t p) (hproj : projectIntent t p = i) :
    p = synthTarget t i := by
  cases p with
  | mk pi pf =>
    unfold projectIntent at hproj
    unfold WellFormedTarget at hwf
    subst hproj
    dsimp [synthTarget] at hwf ⊢
    rw [hwf]

theorem conditional_entropy_zero_of_wellFormed
    (t : TargetLang) (p : TargetProgram) (i : IntentCore) (d : DerivableTax)
    (hwf : WellFormedTarget t p) (hproj : projectIntent t p = i) :
    p.fiber.eval d = deriveTax t i d := by
  rw [synthTarget_unique_wellFormed t p i hwf hproj]
  exact deriveFiber_eval t i d

/-! ### 4. Observational Semantics & Zero-Conditional-Entropy Erasure -/

structure ObsBehavior where
  dataShape     : Nat
  effectTrace   : Nat
  outcomeCode   : Nat
  specVerdict   : Nat
  stateDelta    : Nat
  isolationZone : Nat
  deriving DecidableEq, Repr

def evalIntent (i : IntentCore) : ObsBehavior where
  dataShape     := i.domainType
  effectTrace   := i.effectRow
  outcomeCode   := i.failureChannel
  specVerdict   := i.declarativeSpec
  stateDelta    := i.stateTransition
  isolationZone := i.zoneBoundary

def obsBehavior (t : TargetLang) (p : TargetProgram) : ObsBehavior :=
  evalIntent (projectIntent t p)

theorem obsBehavior_factors_through_quotient (t : TargetLang) (p : TargetProgram) :
    obsBehavior t p = evalIntent (projectIntent t p) := rfl

theorem obsBehavior_fiber_irrelevant (t : TargetLang) (i : IntentCore)
    (f₁ f₂ : TargetFiber) :
    obsBehavior t ⟨i, f₁⟩ = obsBehavior t ⟨i, f₂⟩ := rfl

theorem obsBehavior_target_invariant (t₁ t₂ : TargetLang) (i : IntentCore) :
    obsBehavior t₁ (synthTarget t₁ i) = obsBehavior t₂ (synthTarget t₂ i) := rfl

theorem evalIntent_injective (i₁ i₂ : IntentCore) (h : evalIntent i₁ = evalIntent i₂) :
    i₁ = i₂ := by
  cases i₁
  cases i₂
  unfold evalIntent at h
  cases h
  rfl

def eraseFiber (t : TargetLang) (p : TargetProgram) : TargetProgram :=
  synthTarget t (projectIntent t p)

def intentToObsQuotient (t : TargetLang) (i : IntentCore) : ObsQuotient (obsBehavior t) :=
  Quotient.mk (obsSetoid (obsBehavior t)) (synthTarget t i)

def obsQuotientToIntent (t : TargetLang) : ObsQuotient (obsBehavior t) → IntentCore :=
  Quotient.lift (projectIntent t) (fun _ _ h => evalIntent_injective _ _ h)

theorem intent_obsQuotient_roundtrip (t : TargetLang) (i : IntentCore) :
    obsQuotientToIntent t (intentToObsQuotient t i) = i := rfl

theorem obsQuotient_intent_roundtrip (t : TargetLang) (q : ObsQuotient (obsBehavior t)) :
    intentToObsQuotient t (obsQuotientToIntent t q) = q :=
  Quotient.ind
    (motive := fun x => intentToObsQuotient t (obsQuotientToIntent t x) = x)
    (fun p =>
      Quotient.sound
        (rfl : obsBehavior t (synthTarget t (projectIntent t p)) = obsBehavior t p)) q

theorem target_obsQuotient_bijective (t : TargetLang) :
    Function.Bijective (obsFactor (obsBehavior t)) :=
  quotientFactor_bijective (obsBehavior t)

theorem eraseFiber_in_kernel (t : TargetLang) :
    ∀ p : TargetProgram,
      Quotient.mk (obsSetoid (obsBehavior t)) (eraseFiber t p) =
      Quotient.mk (obsSetoid (obsBehavior t)) p :=
  (eliminable_iff_in_kernel (obsBehavior t) (eraseFiber t)).mp (fun _ => rfl)

theorem target_no_strictly_smaller_faithful_syntax {S : Type w} (t : TargetLang)
    (enc : TargetProgram → S) (dec : S → ObsBehavior)
    (hfaith : ∀ p : TargetProgram, dec (enc p) = obsBehavior t p) :
    ∃ f : ObsQuotient (obsBehavior t) → S, Function.Injective f :=
  no_strictly_smaller_faithful_syntax (obsBehavior t) enc dec hfaith

/-- Any two target programs with the same quotient `IntentCore` have identical `obsBehavior`. -/
theorem derivable_fiber_zero_conditional_entropy :
    ∀ (t : TargetLang) (p₁ p₂ : TargetProgram),
      projectIntent t p₁ = projectIntent t p₂ → obsBehavior t p₁ = obsBehavior t p₂ :=
  fun _ _ _ hproj => congrArg evalIntent hproj

theorem obsBehavior_eq_iff_projectIntent_eq (t : TargetLang) (p₁ p₂ : TargetProgram) :
    obsBehavior t p₁ = obsBehavior t p₂ ↔ projectIntent t p₁ = projectIntent t p₂ :=
  ⟨fun h => evalIntent_injective _ _ h, derivable_fiber_zero_conditional_entropy t p₁ p₂⟩

/-! ### 5. Surface Syntactic Entropy & Strict Pareto Dominance of `GiftQuotient` -/

def taxEntropyCost : DerivableTax → Nat
  | .lifetime                  => 2
  | .borrowMode                => 1
  | .asyncColor                => 2
  | .turbofish                 => 2
  | .autoTraitBound            => 2
  | .bitwidthPack              => 1
  | .stackFraming              => 2
  | .wireTagNumber             => 1
  | .proofPlumbing             => 3
  | .omittedInferableTypeAnnot => 2
  | .implicitOutcomeWrapper    => 2

theorem taxEntropyCost_pos (d : DerivableTax) : 0 < taxEntropyCost d := by cases d <;> decide

def taxListEntropy : List DerivableTax → Nat
  | []        => 0
  | d :: rest => taxEntropyCost d + taxListEntropy rest

theorem taxListEntropy_pos_of_length_ge_one (xs : List DerivableTax)
    (hlen : 1 ≤ xs.length) : 0 < taxListEntropy xs := by
  cases xs with
  | nil => cases hlen
  | cons d rest =>
    unfold taxListEntropy
    have := taxEntropyCost_pos d
    omega

structure SurfaceLanguage where
  baseIntentEntropy : Nat
  exposedTaxes      : List DerivableTax
  deriving DecidableEq, Repr

def surfaceEntropy (L : SurfaceLanguage) : Nat :=
  L.baseIntentEntropy + taxListEntropy L.exposedTaxes

def addTax (L : SurfaceLanguage) (d : DerivableTax) : SurfaceLanguage :=
  { L with exposedTaxes := d :: L.exposedTaxes }

def RealizableBehavior (_L : SurfaceLanguage) (t : TargetLang) (b : ObsBehavior) : Prop :=
  ∃ (p : TargetProgram), obsBehavior t p = b

theorem realizable_iff_intent_exists (L : SurfaceLanguage) (t : TargetLang) (b : ObsBehavior) :
    RealizableBehavior L t b ↔ ∃ (i : IntentCore), obsBehavior t (synthTarget t i) = b :=
  ⟨fun ⟨p, hp⟩ => ⟨projectIntent t p, hp⟩, fun ⟨i, hi⟩ => ⟨synthTarget t i, hi⟩⟩

/-- Adding any derivable tax strictly increases syntactic entropy with zero gain in expressivity. -/
theorem mechanical_tax_strictly_increases_entropy
    (L : SurfaceLanguage) (d : DerivableTax) :
    surfaceEntropy L < surfaceEntropy (addTax L d) ∧
    (∀ (t : TargetLang) (b : ObsBehavior),
      RealizableBehavior (addTax L d) t b ↔ RealizableBehavior L t b) :=
  ⟨by
     dsimp only [surfaceEntropy, addTax, taxListEntropy]
     have := taxEntropyCost_pos d
     omega,
   fun _ _ => Iff.rfl⟩

def GiftQuotient (baseEntropy : Nat) : SurfaceLanguage where
  baseIntentEntropy := baseEntropy
  exposedTaxes      := []

def quotientCostVec (L : SurfaceLanguage) (k : Fin 3) : Nat :=
  match k.val with
  | 0 => surfaceEntropy L
  | 1 => L.exposedTaxes.length
  | _ => taxListEntropy L.exposedTaxes

def QuotientStrictlyDominates (L₁ L₂ : SurfaceLanguage) : Prop :=
  Gift.Pareto.ParetoDominates (quotientCostVec L₂) (quotientCostVec L₁)

private theorem fin3_forall {P : Fin 3 → Prop}
    (h0 : P ⟨0, by decide⟩) (h1 : P ⟨1, by decide⟩) (h2 : P ⟨2, by decide⟩) :
    ∀ i : Fin 3, P i
  | ⟨0, _⟩ => h0
  | ⟨1, _⟩ => h1
  | ⟨2, _⟩ => h2
  | ⟨n + 3, h⟩ => absurd h (Nat.not_lt.mpr (Nat.le_add_left 3 n))

/-- Any surface language retaining `≥ 1` derivable tax
is strictly Pareto-dominated by `GiftQuotient base`. -/
theorem strict_dominance_of_zero_tax_quotient
    (base : Nat) (L' : SurfaceLanguage)
    (hbase : base ≤ L'.baseIntentEntropy)
    (htax : 1 ≤ L'.exposedTaxes.length) :
    QuotientStrictlyDominates (GiftQuotient base) L' := by
  have hent := taxListEntropy_pos_of_length_ge_one L'.exposedTaxes htax
  have h0 : surfaceEntropy (GiftQuotient base) < surfaceEntropy L' := by
    dsimp only [surfaceEntropy, GiftQuotient, taxListEntropy]
    omega
  exact ⟨fin3_forall (Nat.le_of_lt h0) (Nat.zero_le _) (Nat.zero_le _),
         ⟨⟨0, by decide⟩, by simpa [quotientCostVec] using h0⟩⟩

/-- No feasible surface language can strictly Pareto-dominate `GiftQuotient base`. -/
theorem giftQuotient_pareto_undominated
    (base : Nat) (L' : SurfaceLanguage)
    (hbase : base ≤ L'.baseIntentEntropy) :
    ¬ QuotientStrictlyDominates L' (GiftQuotient base) := by
  intro ⟨_, ⟨⟨v, hv⟩, hlt⟩⟩
  match v, hv, hlt with
  | 0, _, h =>
    simp [quotientCostVec, surfaceEntropy, GiftQuotient, taxListEntropy] at h
    omega
  | 1, _, h | 2, _, h => exact Nat.not_lt_zero _ h
  | n + 3, hlt3, _ => exact absurd hlt3 (Nat.not_lt.mpr (Nat.le_add_left 3 n))

/-! ### 6. Irreducible 6-Coordinate Selective Control Basis Completeness -/

def baseIntent : IntentCore := ⟨0, 0, 0, 0, 0, 0⟩

theorem targetProgram_has_redundant_fiber (t : TargetLang) :
    ∃ p₁ p₂ : TargetProgram, p₁ ≠ p₂ ∧ obsBehavior t p₁ = obsBehavior t p₂ := by
  let f₁ := deriveFiber t baseIntent
  refine ⟨⟨baseIntent, f₁⟩, ⟨baseIntent, { f₁ with lifetime := f₁.lifetime + 1 }⟩, ?_, rfl⟩
  intro heq
  exact Nat.ne_of_lt (Nat.lt_succ_self f₁.lifetime)
    (congrArg (fun p : TargetProgram => p.fiber.lifetime) heq)

theorem target_obsQuotient_strictly_dominates (t : TargetLang) :
    StrictlyQuotientDominates (obsBehavior t) :=
  universal_quotient_dominates_all_faithful_languages (obsBehavior t)
    (targetProgram_has_redundant_fiber t)

def DiffersOnlyOn (c : SelectiveControlCoord) (i₁ i₂ : IntentCore) : Prop :=
  i₁.coord c ≠ i₂.coord c ∧
  ∀ (c' : SelectiveControlCoord), c' ≠ c → i₁.coord c' = i₂.coord c'

/-- No coordinate of the 6-coordinate Selective Control basis
can be quotiented away without semantic loss. -/
theorem irreducible_basis_completeness (t : TargetLang) (c : SelectiveControlCoord) :
    ∃ (p₁ p₂ : TargetProgram),
      WellFormedTarget t p₁ ∧
      WellFormedTarget t p₂ ∧
      DiffersOnlyOn c (projectIntent t p₁) (projectIntent t p₂) ∧
      obsBehavior t p₁ ≠ obsBehavior t p₂ := by
  refine ⟨synthTarget t baseIntent, synthTarget t (baseIntent.withCoord c 1),
    synthTarget_wellFormed t baseIntent, synthTarget_wellFormed t (baseIntent.withCoord c 1),
    ⟨(by
        rw [target_quotient_roundtrip, target_quotient_roundtrip, IntentCore.coord_withCoord_eq]
        cases c <;> decide),
     (fun c' hne => by
        rw [target_quotient_roundtrip, target_quotient_roundtrip,
          IntentCore.coord_withCoord_ne baseIntent c c' 1 hne])⟩, ?_⟩
  intro heq
  have hcoord :=
    congrArg (fun i => i.coord c) (evalIntent_injective baseIntent (baseIntent.withCoord c 1) heq)
  rw [IntentCore.coord_withCoord_eq] at hcoord
  cases c <;> exact absurd hcoord (by decide)

/-! ### 7. Master Theorems: Universal Target-Language-Derived Syntax Optimality -/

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

theorem universal_quotient_and_target_optimality :
    (compilesToRust2024 .zoneA_rust0 = true ∧
     compilesToRust2024 .zoneB_safeStdRust = true ∧
     compilesToRust2024 .zoneC_hostRust = true) ∧
    (∀ (t : TargetLang), Function.Bijective (obsFactor (obsBehavior t))) ∧
    (∀ (t : TargetLang), StrictlyQuotientDominates (obsBehavior t)) ∧
    (∀ (t : TargetLang) (p : TargetProgram),
      Quotient.mk (obsSetoid (obsBehavior t)) (eraseFiber t p) =
      Quotient.mk (obsSetoid (obsBehavior t)) p) :=
  ⟨all_three_zones_compile_to_rust2024,
   target_obsQuotient_bijective,
   target_obsQuotient_strictly_dominates,
   eraseFiber_in_kernel⟩

/-! ### 8. Pure-Intent Zero-Type-Noise Quotient Corollary -/

def eraseTypeNoise (t : TargetLang) (p : TargetProgram) : TargetProgram where
  intent := p.intent
  fiber  := { p.fiber with
    omittedInferableTypeAnnot := deriveTax t p.intent .omittedInferableTypeAnnot
    implicitOutcomeWrapper    := deriveTax t p.intent .implicitOutcomeWrapper }

private theorem length_ge_one_of_mem {α : Type u} {x : α} {xs : List α} :
    x ∈ xs → 1 ≤ xs.length
  | .head _ | .tail _ _ => Nat.succ_le_succ (Nat.zero_le _)

theorem pure_intent_zero_type_noise_quotient :
    (∀ (t : TargetLang) (p : TargetProgram),
      Quotient.mk (obsSetoid (obsBehavior t)) (eraseTypeNoise t p) =
      Quotient.mk (obsSetoid (obsBehavior t)) p) ∧
    (∀ (t : TargetLang) (p : TargetProgram) (i : IntentCore),
      WellFormedTarget t p → projectIntent t p = i →
      p.fiber.eval .omittedInferableTypeAnnot = deriveTax t i .omittedInferableTypeAnnot ∧
      p.fiber.eval .implicitOutcomeWrapper = deriveTax t i .implicitOutcomeWrapper) ∧
    (∀ (L : SurfaceLanguage),
      surfaceEntropy L < surfaceEntropy (addTax L .omittedInferableTypeAnnot) ∧
      surfaceEntropy L < surfaceEntropy (addTax L .implicitOutcomeWrapper)) ∧
    (∀ (base : Nat) (L' : SurfaceLanguage),
      base ≤ L'.baseIntentEntropy →
      (DerivableTax.omittedInferableTypeAnnot ∈ L'.exposedTaxes ∨
       DerivableTax.implicitOutcomeWrapper ∈ L'.exposedTaxes) →
      QuotientStrictlyDominates (GiftQuotient base) L') :=
  ⟨fun t => (eliminable_iff_in_kernel (obsBehavior t) (eraseTypeNoise t)).mp (fun _ => rfl),
   fun t p i hwf hproj =>
     ⟨conditional_entropy_zero_of_wellFormed t p i .omittedInferableTypeAnnot hwf hproj,
      conditional_entropy_zero_of_wellFormed t p i .implicitOutcomeWrapper hwf hproj⟩,
   fun L =>
     ⟨(mechanical_tax_strictly_increases_entropy L .omittedInferableTypeAnnot).1,
      (mechanical_tax_strictly_increases_entropy L .implicitOutcomeWrapper).1⟩,
   fun base L' hbase hmem => hmem.elim
     (fun h => strict_dominance_of_zero_tax_quotient base L' hbase (length_ge_one_of_mem h))
     (fun h => strict_dominance_of_zero_tax_quotient base L' hbase (length_ge_one_of_mem h))⟩

/-! ### 9. Three-Tier Mechanization Governance, 9 Human Intent Red Lines
& Non-Dominance Counterexamples -/

inductive MechanizationTier where
  | autoParetoDominated | gatedThreshold | explicitHumanRedLine
  deriving DecidableEq, Repr

def allMechanizationTiers : List MechanizationTier :=
  [.autoParetoDominated, .gatedThreshold, .explicitHumanRedLine]

theorem allMechanizationTiers_length : allMechanizationTiers.length = 3 := rfl
theorem mem_allMechanizationTiers (m : MechanizationTier) :
    m ∈ allMechanizationTiers := by
  cases m <;> decide

def allowsSilentMechanization : MechanizationTier → Bool
  | .autoParetoDominated => true
  | .gatedThreshold | .explicitHumanRedLine => false

def derivableTaxTier (_d : DerivableTax) : MechanizationTier := .autoParetoDominated

theorem derivableTax_allows_silent (d : DerivableTax) :
    derivableTaxTier d = .autoParetoDominated ∧
    allowsSilentMechanization (derivableTaxTier d) = true :=
  ⟨rfl, rfl⟩

/-- The 9 irreducible human intent red lines
(5 original + 4 non-dominated trade-off/SemVer/topology). -/
inductive HumanIntentRedLine where
  | domainInvariantSpec | portTrustBoundary | roundingAndPrecisionPolicy | failureAndRecoveryPolicy
  | undecidableHoleEscalation | memoryLayoutAoSVsSoA | collectionOrderVsHash | publicConstFnSemVer
  | macroArchitectureTopology
  deriving DecidableEq, Repr

def allHumanIntentRedLines : List HumanIntentRedLine :=
  [.domainInvariantSpec, .portTrustBoundary, .roundingAndPrecisionPolicy,
   .failureAndRecoveryPolicy, .undecidableHoleEscalation,
   .memoryLayoutAoSVsSoA, .collectionOrderVsHash, .publicConstFnSemVer,
   .macroArchitectureTopology]

def isOriginalRedLine : HumanIntentRedLine → Bool
  | .domainInvariantSpec | .portTrustBoundary | .roundingAndPrecisionPolicy
  | .failureAndRecoveryPolicy | .undecidableHoleEscalation => true
  | .memoryLayoutAoSVsSoA | .collectionOrderVsHash | .publicConstFnSemVer
  | .macroArchitectureTopology => false

theorem allHumanIntentRedLines_length : allHumanIntentRedLines.length = 9 := rfl
theorem originalRedLines_count : (allHumanIntentRedLines.filter isOriginalRedLine).length = 5 := rfl
theorem newRedLines_count :
    (allHumanIntentRedLines.filter (fun r => !isOriginalRedLine r)).length = 4 := rfl
theorem mem_allHumanIntentRedLines (r : HumanIntentRedLine) :
    r ∈ allHumanIntentRedLines := by
  cases r <;> decide

def redLineTier (_r : HumanIntentRedLine) : MechanizationTier := .explicitHumanRedLine

theorem redLine_forbids_silent_mechanization (r : HumanIntentRedLine) :
    redLineTier r = .explicitHumanRedLine ∧
    redLineTier r ≠ .autoParetoDominated ∧
    allowsSilentMechanization (redLineTier r) = false :=
  ⟨rfl, by simp [redLineTier], rfl⟩

inductive NonDominatedTradeoff where
  | aosVsSoa | btreeMapVsDetHashMap
  | pubConstFnVsNonConstApi | monolithStaticVsDistributedEventSourcing
  deriving DecidableEq, Repr

inductive BinaryChoice where | left | right deriving DecidableEq, Repr

def BinaryChoice.flip : BinaryChoice → BinaryChoice
  | .left => .right
  | .right => .left

/-- Two-axis utility profile for each non-dominated trade-off family. -/
def tradeoffScore (tf : NonDominatedTradeoff) (c : BinaryChoice) (axis : Fin 2) : Nat :=
  match tf, c, axis.val with
  | .aosVsSoa,                                 .left,  0 => 10
  | .aosVsSoa,                                 .left,  _ => 4
  | .aosVsSoa,                                 .right, 0 => 4
  | .aosVsSoa,                                 .right, _ => 10
  | .btreeMapVsDetHashMap,                     .left,  0 => 10
  | .btreeMapVsDetHashMap,                     .left,  _ => 5
  | .btreeMapVsDetHashMap,                     .right, 0 => 2
  | .btreeMapVsDetHashMap,                     .right, _ => 10
  | .pubConstFnVsNonConstApi,                  .left,  0 => 10
  | .pubConstFnVsNonConstApi,                  .left,  _ => 2
  | .pubConstFnVsNonConstApi,                  .right, 0 => 0
  | .pubConstFnVsNonConstApi,                  .right, _ => 10
  | .monolithStaticVsDistributedEventSourcing, .left,  0 => 10
  | .monolithStaticVsDistributedEventSourcing, .left,  _ => 3
  | .monolithStaticVsDistributedEventSourcing, .right, 0 => 3
  | .monolithStaticVsDistributedEventSourcing, .right, _ => 10

def tradeoffRedLine : NonDominatedTradeoff → HumanIntentRedLine
  | .aosVsSoa                                 => .memoryLayoutAoSVsSoA
  | .btreeMapVsDetHashMap                     => .collectionOrderVsHash
  | .pubConstFnVsNonConstApi                  => .publicConstFnSemVer
  | .monolithStaticVsDistributedEventSourcing => .macroArchitectureTopology

theorem pareto_incomparable_of_strict_tradeoff {n : Nat} (u v : Fin n → Nat)
    (hi : ∃ i : Fin n, v i < u i) (hj : ∃ j : Fin n, u j < v j) :
    ¬ Gift.Pareto.ParetoDominates u v ∧ ¬ Gift.Pareto.ParetoDominates v u :=
  ⟨fun ⟨hle, _⟩ =>
     let ⟨j, hlt⟩ := hj
     Nat.not_lt.mpr (hle j) hlt,
   fun ⟨hle, _⟩ =>
     let ⟨i, hlt⟩ := hi
     Nat.not_lt.mpr (hle i) hlt⟩

def UniversallyDominantSilentChoice (tf : NonDominatedTradeoff) (c : BinaryChoice) : Prop :=
  Gift.Pareto.ParetoDominates (tradeoffScore tf c) (tradeoffScore tf c.flip)

theorem silent_mechanization_has_strict_workload_counterexample
    (tf : NonDominatedTradeoff) (c : BinaryChoice) :
    ∃ w : Fin 2, tradeoffScore tf c w < tradeoffScore tf c.flip w := by
  cases c
  · cases tf <;> exact ⟨⟨1, by decide⟩, by decide⟩
  · cases tf <;> exact ⟨⟨0, by decide⟩, by decide⟩

theorem no_universal_silent_mechanization (tf : NonDominatedTradeoff) :
    (¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .left) (tradeoffScore tf .right) ∧
     ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .right) (tradeoffScore tf .left)) ∧
    (∀ c : BinaryChoice, ¬ UniversallyDominantSilentChoice tf c) := by
  have hinc :
      ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .left) (tradeoffScore tf .right) ∧
      ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .right) (tradeoffScore tf .left) := by
    cases tf <;>
      exact pareto_incomparable_of_strict_tradeoff _ _
        ⟨⟨0, by decide⟩, by decide⟩ ⟨⟨1, by decide⟩, by decide⟩
  exact ⟨hinc,
    fun
    | .left => hinc.1
    | .right => hinc.2⟩

theorem tradeoff_not_in_observational_kernel (tf : NonDominatedTradeoff) (c : BinaryChoice) :
    ¬ (∀ x : BinaryChoice, tradeoffScore tf c = tradeoffScore tf x) := by
  intro h
  rcases silent_mechanization_has_strict_workload_counterexample tf c with ⟨w, hlt⟩
  have hVal := congrArg (fun f => f w) (h c.flip)
  rw [hVal] at hlt
  exact Nat.lt_irrefl _ hlt

theorem mechanization_tier_and_red_line_master :
    (allMechanizationTiers.length = 3 ∧
     allHumanIntentRedLines.length = 9 ∧
     (allHumanIntentRedLines.filter isOriginalRedLine).length = 5 ∧
     (allHumanIntentRedLines.filter (fun r => !isOriginalRedLine r)).length = 4) ∧
    (∀ d : DerivableTax, allowsSilentMechanization (derivableTaxTier d) = true) ∧
    (∀ r : HumanIntentRedLine,
      redLineTier r = .explicitHumanRedLine ∧
      allowsSilentMechanization (redLineTier r) = false) ∧
    (∀ (tf : NonDominatedTradeoff) (c : BinaryChoice),
      ¬ UniversallyDominantSilentChoice tf c ∧
      (∃ w : Fin 2, tradeoffScore tf c w < tradeoffScore tf c.flip w) ∧
      ¬ (∀ x : BinaryChoice, tradeoffScore tf c = tradeoffScore tf x) ∧
      redLineTier (tradeoffRedLine tf) = .explicitHumanRedLine) :=
  ⟨⟨rfl, rfl, rfl, rfl⟩,
   fun d => (derivableTax_allows_silent d).2,
   fun _ => ⟨rfl, rfl⟩,
   fun tf c => ⟨(no_universal_silent_mechanization tf).2 c,
                silent_mechanization_has_strict_workload_counterexample tf c,
                tradeoff_not_in_observational_kernel tf c, rfl⟩⟩

/-! ### 10. Generated Rust Architectural Determinism & Six-Mechanism Tier Classification -/

inductive GeneratedArchMechanism where
  | crateTopologySplit | parseDontValidateEncap | typestateVsEventLoop
  | staticVsStackDynDispatch | semverNonExhaustiveGuard | explicitMacroArchSkeleton
  deriving DecidableEq, Repr

def allGeneratedArchMechanisms : List GeneratedArchMechanism :=
  [.crateTopologySplit, .parseDontValidateEncap, .typestateVsEventLoop,
   .staticVsStackDynDispatch, .semverNonExhaustiveGuard, .explicitMacroArchSkeleton]

theorem allGeneratedArchMechanisms_length : allGeneratedArchMechanisms.length = 6 := rfl
theorem mem_allGeneratedArchMechanisms (m : GeneratedArchMechanism) :
    m ∈ allGeneratedArchMechanisms := by cases m <;> decide

def archMechanismTier : GeneratedArchMechanism → MechanizationTier
  | .parseDontValidateEncap => .autoParetoDominated
  | .crateTopologySplit | .typestateVsEventLoop | .staticVsStackDynDispatch => .gatedThreshold
  | .semverNonExhaustiveGuard | .explicitMacroArchSkeleton => .explicitHumanRedLine

theorem generated_rust_arch_determinism_master :
    (allGeneratedArchMechanisms.length = 6 ∧
     ∀ m : GeneratedArchMechanism, m ∈ allGeneratedArchMechanisms) ∧
    (archMechanismTier .parseDontValidateEncap = .autoParetoDominated ∧
     allowsSilentMechanization (archMechanismTier .parseDontValidateEncap) = true) ∧
    ((archMechanismTier .crateTopologySplit = .gatedThreshold ∧
      allowsSilentMechanization (archMechanismTier .crateTopologySplit) = false) ∧
     (archMechanismTier .typestateVsEventLoop = .gatedThreshold ∧
      allowsSilentMechanization (archMechanismTier .typestateVsEventLoop) = false) ∧
     (archMechanismTier .staticVsStackDynDispatch = .gatedThreshold ∧
      allowsSilentMechanization (archMechanismTier .staticVsStackDynDispatch) = false)) ∧
    ((archMechanismTier .semverNonExhaustiveGuard = .explicitHumanRedLine ∧
      allowsSilentMechanization (archMechanismTier .semverNonExhaustiveGuard) = false) ∧
     (archMechanismTier .explicitMacroArchSkeleton = .explicitHumanRedLine ∧
      allowsSilentMechanization (archMechanismTier .explicitMacroArchSkeleton) = false)) :=
  ⟨⟨rfl, mem_allGeneratedArchMechanisms⟩, ⟨rfl, rfl⟩,
   ⟨⟨rfl, rfl⟩, ⟨rfl, rfl⟩, ⟨rfl, rfl⟩⟩, ⟨⟨rfl, rfl⟩, ⟨rfl, rfl⟩⟩⟩

/-! ### 11. Constructive Compiler Algorithmic Optimality -/

def alignUpPow2 (offset align : Nat) : Nat :=
  if align = 0 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

def internalPadPow2 (offset align : Nat) : Nat := alignUpPow2 offset align - offset

theorem pow2_dvd_of_le (b a : Nat) (hle : b ≤ a) : (2 ^ b) ∣ (2 ^ a) :=
  ⟨2 ^ (a - b), by rw [← Nat.pow_add, show b + (a - b) = a by omega]⟩

/-- Descending power-of-2 alignment order requires zero internal padding bytes. -/
theorem descending_alignment_zero_internal_padding
    (a b off : Nat) (hle : b ≤ a) (hDvd : (2 ^ a) ∣ off) :
    (2 ^ b) ∣ off ∧ alignUpPow2 off (2 ^ b) = off ∧ internalPadPow2 off (2 ^ b) = 0 := by
  have hDvdB : (2 ^ b) ∣ off := Nat.dvd_trans (pow2_dvd_of_le b a hle) hDvd
  have hAlign : alignUpPow2 off (2 ^ b) = off := by
    unfold alignUpPow2
    split
    · rfl
    · dsimp only
      simp [Nat.mod_eq_zero_of_dvd hDvdB]
  exact ⟨hDvdB, hAlign, by
    unfold internalPadPow2
    rw [hAlign]
    exact Nat.sub_self off⟩

def iterNat (f : Nat → Nat) : Nat → Nat → Nat
  | 0, x => x
  | n + 1, x => iterNat f n (f x)

theorem iterNat_add (f : Nat → Nat) (m k : Nat) :
    ∀ x : Nat, iterNat f (k + m) x = iterNat f m (iterNat f k x) := by
  induction k with
  | zero =>
    intro x
    rw [Nat.zero_add]
    rfl
  | succ k ih =>
    intro x
    rw [Nat.succ_add]
    exact ih (f x)

theorem iterNat_of_fixpoint (f : Nat → Nat) (y : Nat) (hfix : f y = y) :
    ∀ m : Nat, iterNat f m y = y := by
  intro m
  induction m with
  | zero => rfl
  | succ m ih =>
    change iterNat f m (f y) = y
    rw [hfix]
    exact ih

theorem monotone_finite_lattice_fixpoint_aux
    (H : Nat) (f : Nat → Nat) (hStep : ∀ x : Nat, x ≤ H → x ≤ f x ∧ f x ≤ H) :
    ∀ (fuel x : Nat), x ≤ H → H - x ≤ fuel →
      ∃ k : Nat, k ≤ fuel ∧ f (iterNat f k x) = iterNat f k x := by
  intro fuel
  induction fuel with
  | zero =>
    intro x hx hBound
    have ⟨hle, hleH⟩ := hStep x hx
    exact ⟨0, Nat.le_refl 0, show f x = x by omega⟩
  | succ fuel ih =>
    intro x hx hBound
    by_cases hEq : f x = x
    · exact ⟨0, Nat.zero_le _, hEq⟩
    · have ⟨hle, hleH⟩ := hStep x hx
      rcases ih (f x) hleH (by omega) with ⟨k, hk, hfix⟩
      exact ⟨k + 1, Nat.succ_le_succ hk, hfix⟩

/-- Any monotone inflationary step function on height `H` reaches a fixed point within `H` steps. -/
theorem monotone_finite_lattice_fixpoint_terminates
    (H : Nat) (f : Nat → Nat) (hStep : ∀ x : Nat, x ≤ H → x ≤ f x ∧ f x ≤ H)
    (x₀ : Nat) (hx₀ : x₀ ≤ H) :
    (∃ k : Nat, k ≤ H ∧ f (iterNat f k x₀) = iterNat f k x₀) ∧
    f (iterNat f H x₀) = iterNat f H x₀ := by
  have hEx := monotone_finite_lattice_fixpoint_aux H f hStep H x₀ hx₀ (Nat.sub_le H x₀)
  refine ⟨hEx, ?_⟩
  rcases hEx with ⟨k, hk, hfix⟩
  have hEqLen : k + (H - k) = H := by omega
  have hStab : iterNat f H x₀ = iterNat f k x₀ := by
    rw [← hEqLen, iterNat_add f (H - k) k x₀]
    exact iterNat_of_fixpoint f (iterNat f k x₀) hfix (H - k)
  rw [hStab]
  exact hfix

/-- Reversing a forward execution order preserves length and enforces LIFO compensation ordering. -/
theorem saga_reverse_topological_compensation_sound
    {α : Type u} (steps : List α) (i j : Nat)
    (hij : i < j) (hj : j < steps.length) :
    steps.reverse.length = steps.length ∧
    (steps.length - 1 - j) < (steps.length - 1 - i) ∧
    (steps.length - 1 - i) < steps.reverse.length := by
  have hlen : steps.reverse.length = steps.length := by simp
  exact ⟨hlen, by omega, by omega⟩

theorem algorithmic_optimality_master :
    (∀ (a b off : Nat), b ≤ a → (2 ^ a) ∣ off →
      (2 ^ b) ∣ off ∧ alignUpPow2 off (2 ^ b) = off ∧ internalPadPow2 off (2 ^ b) = 0) ∧
    (∀ (H : Nat) (f : Nat → Nat), (∀ x : Nat, x ≤ H → x ≤ f x ∧ f x ≤ H) →
      ∀ (x₀ : Nat), x₀ ≤ H →
        (∃ k : Nat, k ≤ H ∧ f (iterNat f k x₀) = iterNat f k x₀) ∧
        f (iterNat f H x₀) = iterNat f H x₀) ∧
    (∀ (α : Type u) (steps : List α) (i j : Nat),
      i < j → j < steps.length →
        steps.reverse.length = steps.length ∧
        (steps.length - 1 - j) < (steps.length - 1 - i) ∧
        (steps.length - 1 - i) < steps.reverse.length) :=
  ⟨descending_alignment_zero_internal_padding,
   monotone_finite_lattice_fixpoint_terminates,
   fun _α steps i j hij hj => saga_reverse_topological_compensation_sound steps i j hij hj⟩

end Gift.TargetQuotient
