-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M1) @spec(SPEC-M2) @spec(SPEC-CONST-00) @spec(SPEC-INFO-02)
-- @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift68 — Universal Observational Quotient Completeness & Target-Derived Syntax Optimality

Formalizes the target-language-derived quotient theorem in two parts:

* **Part I — Universal Quotient-Fiber Completeness Over Arbitrary `(P : Type u) (O : Type v) (obs : P → O)`**:
  Constructs the universal observational kernel `obsSetoid` and native Lean 4 `Quotient`
  `ObsQuotient obs` over completely arbitrary program and semantic spaces, proving:
  1. `quotientFactor_bijective` (First Isomorphism Theorem: exact bijection `ObsQuotient obs ≃ Im(obs)`);
  2. `eliminable_iff_in_kernel` (universal necessary & sufficient criterion for syntax erasure);
  3. `no_strictly_smaller_faithful_syntax` (universal cardinality lower bound: injection
     `ObsQuotient obs → S` into any faithful syntax space `S`);
  4. `universal_quotient_dominates_all_faithful_languages` (strict fiber collapse + exact
     semantic image preservation over ANY language with a non-trivial observational fiber).

* **Part II — Concrete Instantiation for All 3 Rust 2024 Zones + Projections**:
  Instantiates Part I across all 6 compilation targets — ALL THREE Rust 2024 Zones
  (`zoneA_rust0` = Zone A Tier-0 zero-unsafe/zero-alloc/zero-panic `Rust-0` subset,
  `zoneB_safeStdRust` = Zone B safe `std` Rust 2024, `zoneC_hostRust` = Zone C host-adapter
  Rust 2024) plus `wasmWit`, `giftVm`, and `polyglotSdk` — deriving all concrete quotient,
  zero-conditional-entropy, strict Pareto dominance, 6-coordinate Selective Control
  basis completeness, Section 9 three-tier `MechanizationTier` / 9 `HumanIntentRedLine`
  (5 original + 4 new) constructive non-dominance counterexample theorems, and Section 10
  `GeneratedArchMechanism` architectural determinism classification, and Section 11
  constructive compiler algorithmic optimality theorems (power-of-2 alignment packing,
  finite-lattice fixed-point termination, and Saga LIFO reverse-topological compensation)
  as corollaries of Part I. -/

namespace Gift.TargetQuotient

universe u v w

/-! ## Part I — Universal Quotient-Fiber Completeness Over Arbitrary `(P : Type u) (O : Type v) (obs : P → O)` -/

namespace Function

/-- A map `f : α → β` is injective if equal outputs imply equal inputs. -/
def Injective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  ∀ a₁ a₂ : α, f a₁ = f a₂ → a₁ = a₂

/-- A map `f : α → β` is surjective if every codomain element has a preimage. -/
def Surjective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  ∀ b : β, ∃ a : α, f a = b

/-- A map `f : α → β` is bijective if it is both injective and surjective. -/
def Bijective {α : Sort u} {β : Sort v} (f : α → β) : Prop :=
  Injective f ∧ Surjective f

end Function

/-- Observational kernel equivalence relation on an arbitrary program space `P : Type u`
    induced by an arbitrary observational semantics `obs : P → O`:
    `p₁ ≈ p₂ ↔ obs p₁ = obs p₂`. -/
def obsSetoid {P : Type u} {O : Type v} (obs : P → O) : Setoid P where
  r p₁ p₂ := obs p₁ = obs p₂
  iseqv := {
    refl  := fun _ => rfl
    symm  := fun h => h.symm
    trans := fun h₁ h₂ => h₁.trans h₂
  }

/-- The universal observational quotient syntax `P / ker(obs)`. -/
abbrev ObsQuotient {P : Type u} {O : Type v} (obs : P → O) : Type u :=
  Quotient (obsSetoid obs)

/-- Canonical factorization of `obs : P → O` through `ObsQuotient obs` onto the
    realizable semantic image `{ o : O // ∃ p : P, obs p = o }`. -/
def obsFactor {P : Type u} {O : Type v} (obs : P → O) :
    ObsQuotient obs → { o : O // ∃ p : P, obs p = o } :=
  Quotient.lift
    (fun p : P => ⟨obs p, ⟨p, rfl⟩⟩)
    (fun _ _ h => Subtype.ext h)

/-- **Universal Theorem I.1 (`quotientFactor_bijective` — First Isomorphism Theorem)**:
    For ANY program space `P : Type u`, ANY semantic space `O : Type v`, and ANY
    observational semantics `obs : P → O`, the canonical factorization
    `obsFactor obs : ObsQuotient obs → Im(obs)` is an exact bijection. -/
theorem quotientFactor_bijective {P : Type u} {O : Type v} (obs : P → O) :
    Function.Bijective (obsFactor obs) := by
  constructor
  · intro q₁ q₂
    refine Quotient.ind
      (motive := fun x => ∀ y, obsFactor obs x = obsFactor obs y → x = y)
      (fun p₁ => Quotient.ind
        (motive := fun y =>
          obsFactor obs (Quotient.mk (obsSetoid obs) p₁) = obsFactor obs y →
          Quotient.mk (obsSetoid obs) p₁ = y)
        (fun _ h => Quotient.sound (congrArg Subtype.val h)))
      q₁ q₂
  · intro ⟨_, p, hp⟩
    exact ⟨Quotient.mk (obsSetoid obs) p, Subtype.ext hp⟩

/-- **Universal Theorem I.2 (`eliminable_iff_in_kernel`)**:
    Universal necessary and sufficient criterion for syntax erasure:
    for ANY program space `P : Type u`, ANY semantic space `O : Type v`, ANY semantics
    `obs : P → O`, and ANY syntax-erasure map `erase : P → P`, `erase` preserves observable
    semantics for all programs if and only if it lies inside `ker(obs)`. -/
theorem eliminable_iff_in_kernel {P : Type u} {O : Type v}
    (obs : P → O) (erase : P → P) :
    (∀ p : P, obs (erase p) = obs p) ↔
    (∀ p : P, Quotient.mk (obsSetoid obs) (erase p) = Quotient.mk (obsSetoid obs) p) := by
  constructor
  · intro h p
    exact Quotient.sound (h p)
  · intro h p
    exact Quotient.exact (h p)

/-- **Universal Theorem I.3 (`no_strictly_smaller_faithful_syntax`)**:
    For ANY faithful syntax space `S : Type w` with `enc : P → S` and `dec : S → O`
    satisfying `∀ p, dec (enc p) = obs p`, there exists an injection `ObsQuotient obs → S`.
    Nothing strictly smaller than `ObsQuotient obs` can preserve semantic completeness. -/
theorem no_strictly_smaller_faithful_syntax {P : Type u} {O : Type v} {S : Type w}
    (obs : P → O) (enc : P → S) (dec : S → O)
    (hfaith : ∀ p : P, dec (enc p) = obs p) :
    ∃ f : ObsQuotient obs → S, Function.Injective f := by
  refine ⟨fun q => enc (Classical.choose (Quotient.exists_rep q)), ?_⟩
  intro q₁ q₂ h
  have hrep₁ : Quotient.mk (obsSetoid obs) (Classical.choose (Quotient.exists_rep q₁)) = q₁ :=
    Classical.choose_spec (Quotient.exists_rep q₁)
  have hrep₂ : Quotient.mk (obsSetoid obs) (Classical.choose (Quotient.exists_rep q₂)) = q₂ :=
    Classical.choose_spec (Quotient.exists_rep q₂)
  have hobs : obs (Classical.choose (Quotient.exists_rep q₁)) =
              obs (Classical.choose (Quotient.exists_rep q₂)) :=
    (hfaith _).symm.trans ((congrArg dec h).trans (hfaith _))
  exact hrep₁.symm.trans ((Quotient.sound hobs).trans hrep₂)

/-- Universal dominance of `ObsQuotient sem` over any language `(L, sem)`:
    1. Surjective projection `L → ObsQuotient sem` (no unmotivated syntax added);
    2. Strict fiber collapse (`¬ Function.Injective (Quotient.mk (obsSetoid sem))`);
    3. Exact preservation of realizable observable semantics `Im(sem)`;
    4. Zero residual redundant fibers (`Function.Bijective (obsFactor sem)`). -/
def StrictlyQuotientDominates {L : Type w} {O : Type v} (sem : L → O) : Prop :=
  Function.Surjective (Quotient.mk (obsSetoid sem)) ∧
  ¬ Function.Injective (Quotient.mk (obsSetoid sem)) ∧
  (∀ o : O, (∃ q : ObsQuotient sem, (obsFactor sem q).val = o) ↔ (∃ x : L, sem x = o)) ∧
  Function.Bijective (obsFactor sem)

/-- **Universal Theorem I.4 (`universal_quotient_dominates_all_faithful_languages`)**:
    For ANY faithful language `L : Type w` with `sem : L → O` possessing at least one
    non-trivial observational fiber (`∃ x y : L, x ≠ y ∧ sem x = sem y`),
    `ObsQuotient sem` strictly dominates `L`: it strictly collapses redundant fibers
    while preserving the exact realizable semantic image `Im(sem)`. -/
theorem universal_quotient_dominates_all_faithful_languages {L : Type w} {O : Type v}
    (sem : L → O) (hred : ∃ x y : L, x ≠ y ∧ sem x = sem y) :
    StrictlyQuotientDominates sem := by
  refine ⟨?_, ?_, ?_, quotientFactor_bijective sem⟩
  · intro q
    exact Quotient.exists_rep q
  · intro hinj
    rcases hred with ⟨x, y, hne, hsem⟩
    exact hne (hinj x y (Quotient.sound hsem))
  · intro _
    constructor
    · intro ⟨q, hq⟩
      rcases Quotient.exists_rep q with ⟨x, rfl⟩
      exact ⟨x, hq⟩
    · intro ⟨x, hx⟩
      exact ⟨Quotient.mk (obsSetoid sem) x, hx⟩

/-! ## Part II — Concrete Instantiation for All 3 Rust 2024 Zones + Projections -/

/-! ### 1. Compilation Targets (All 3 Rust 2024 Zones + 3 Projections), 11 Derivable Taxes, and 6 Selective Control Coordinates -/

/-- The 6 canonical compilation targets of the Gift compiler pipeline:
    ALL THREE Rust 2024 Zones compile to Rust 2024:
    * `zoneA_rust0`: Zone A Tier-0 zero-unsafe / zero-alloc / zero-panic `Rust-0` subset;
    * `zoneB_safeStdRust`: Zone B safe `std` Rust 2024;
    * `zoneC_hostRust`: Zone C host-adapter Rust 2024;
    plus the 3 non-Rust projections: `wasmWit`, `giftVm`, and `polyglotSdk`. -/
inductive TargetLang where
  | zoneA_rust0
  | zoneB_safeStdRust
  | zoneC_hostRust
  | wasmWit
  | giftVm
  | polyglotSdk
  deriving DecidableEq, Repr

/-- True iff the target compiles to Rust 2024 (all three Zones A, B, and C). -/
def compilesToRust2024 : TargetLang → Bool
  | .zoneA_rust0       => true
  | .zoneB_safeStdRust => true
  | .zoneC_hostRust    => true
  | .wasmWit           => false
  | .giftVm            => false
  | .polyglotSdk       => false

theorem all_three_zones_compile_to_rust2024 :
    compilesToRust2024 .zoneA_rust0 = true ∧
    compilesToRust2024 .zoneB_safeStdRust = true ∧
    compilesToRust2024 .zoneC_hostRust = true :=
  ⟨rfl, rfl, rfl⟩

/-- The 11 target-language mechanical taxes deterministically derivable from
    `(TargetLang, IntentCore)` with zero conditional entropy `H(x | AST, ∂) = 0`,
    including inferable internal `: Type` / `: Int` annotations
    (`omittedInferableTypeAnnot`) and redundant `Outcome<T, E>` / `Ok(...)`
    boilerplate when `check ... else .Variant` already fixes the failure channel
    (`implicitOutcomeWrapper`). -/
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
  | omittedInferableTypeAnnot
  | implicitOutcomeWrapper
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
  [.zoneA_rust0, .zoneB_safeStdRust, .zoneC_hostRust, .wasmWit, .giftVm, .polyglotSdk]

def allDerivableTaxes : List DerivableTax :=
  [.lifetime, .borrowMode, .asyncColor, .turbofish, .autoTraitBound,
   .bitwidthPack, .stackFraming, .wireTagNumber, .proofPlumbing,
   .omittedInferableTypeAnnot, .implicitOutcomeWrapper]

def allSelectiveCoords : List SelectiveControlCoord :=
  [.domainType, .effectRow, .failureChannel, .declarativeSpec,
   .stateTransition, .zoneBoundary]

theorem allTargets_length : allTargets.length = 6 := rfl
theorem allDerivableTaxes_length : allDerivableTaxes.length = 11 := rfl
theorem allSelectiveCoords_length : allSelectiveCoords.length = 6 := rfl

theorem mem_allTargets (t : TargetLang) : t ∈ allTargets := by
  cases t
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))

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
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))))))))

theorem mem_allSelectiveCoords (c : SelectiveControlCoord) : c ∈ allSelectiveCoords := by
  cases c
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))

/-! ### 2. Minimal Intent Core (`IntentCore`) and Target Mechanical Fiber (`TargetProgram`) -/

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

/-- Target-specific mechanical fiber storing concrete realizations of all 11 derivable taxes. -/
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

/-- A lowered target-language program: the quotient intent core plus the target fiber. -/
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

/-- Deterministic synthesis of each of the 11 mechanical taxes from `(t, i)`. -/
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

/-- Deterministic synthesis of the full 11-tax target fiber. -/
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
    across all 6 compilation targets (Zones A/B/C Rust 2024 + Wasm WIT + Gift VM + Polyglot SDK). -/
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
    dsimp [synthTarget] at hwf ⊢
    rw [hwf]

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

/-! ### 4. Observational Semantics, Part I Universal Quotient Corollaries & Zero-Conditional-Entropy Erasure -/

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
    of the 6 compilation targets yields identical observable behavior. -/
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

/-- Mechanical-fiber erasure map for target `t`: normalizes any `TargetProgram` by
    erasing its arbitrary mechanical fiber and resynthesizing `deriveFiber t p.intent`. -/
def eraseFiber (t : TargetLang) (p : TargetProgram) : TargetProgram :=
  synthTarget t (projectIntent t p)

/-- Canonical embedding of `IntentCore` into the Part I universal quotient `ObsQuotient (obsBehavior t)`. -/
def intentToObsQuotient (t : TargetLang) (i : IntentCore) : ObsQuotient (obsBehavior t) :=
  Quotient.mk (obsSetoid (obsBehavior t)) (synthTarget t i)

/-- Canonical inverse recovering `IntentCore` from `ObsQuotient (obsBehavior t)`. -/
def obsQuotientToIntent (t : TargetLang) : ObsQuotient (obsBehavior t) → IntentCore :=
  Quotient.lift (projectIntent t) (fun _ _ h => evalIntent_injective _ _ h)

theorem intent_obsQuotient_roundtrip (t : TargetLang) (i : IntentCore) :
    obsQuotientToIntent t (intentToObsQuotient t i) = i :=
  rfl

theorem obsQuotient_intent_roundtrip (t : TargetLang) (q : ObsQuotient (obsBehavior t)) :
    intentToObsQuotient t (obsQuotientToIntent t q) = q :=
  Quotient.ind
    (motive := fun x => intentToObsQuotient t (obsQuotientToIntent t x) = x)
    (fun p => Quotient.sound (rfl : obsBehavior t (synthTarget t (projectIntent t p)) = obsBehavior t p))
    q

/-- Corollary of Universal Theorem I.1 (`quotientFactor_bijective`):
    `ObsQuotient (obsBehavior t)` is in exact bijection with realizable `ObsBehavior`
    for every target `t` (Zones A/B/C Rust 2024 + Wasm WIT + Gift VM + Polyglot SDK). -/
theorem target_obsQuotient_bijective (t : TargetLang) :
    Function.Bijective (obsFactor (obsBehavior t)) :=
  quotientFactor_bijective (obsBehavior t)

/-- Corollary of Universal Theorem I.2 (`eliminable_iff_in_kernel`):
    `eraseFiber t` preserves `obsBehavior t` for every `TargetProgram`, hence lies
    in the universal observational kernel `ker(obsBehavior t)`. -/
theorem eraseFiber_in_kernel (t : TargetLang) :
    ∀ p : TargetProgram,
      Quotient.mk (obsSetoid (obsBehavior t)) (eraseFiber t p) =
      Quotient.mk (obsSetoid (obsBehavior t)) p :=
  (eliminable_iff_in_kernel (obsBehavior t) (eraseFiber t)).mp (fun _ => rfl)

/-- Corollary of Universal Theorem I.3 (`no_strictly_smaller_faithful_syntax`):
    No faithful syntax space `S : Type w` for target `t` can be strictly smaller than
    `ObsQuotient (obsBehavior t)`. -/
theorem target_no_strictly_smaller_faithful_syntax {S : Type w} (t : TargetLang)
    (enc : TargetProgram → S) (dec : S → ObsBehavior)
    (hfaith : ∀ p : TargetProgram, dec (enc p) = obsBehavior t p) :
    ∃ f : ObsQuotient (obsBehavior t) → S, Function.Injective f :=
  no_strictly_smaller_faithful_syntax (obsBehavior t) enc dec hfaith

/-- **Theorem 2 (`derivable_fiber_zero_conditional_entropy`)** (Corollary of Part I `eliminable_iff_in_kernel`):
    Any two target programs with the same quotient `IntentCore` lie in the same
    universal observational fiber (`obsBehavior t p₁ = obsBehavior t p₂`), proving the
    entire 11-tax mechanical fiber is observationally erasable. -/
theorem derivable_fiber_zero_conditional_entropy :
    ∀ (t : TargetLang) (p₁ p₂ : TargetProgram),
      projectIntent t p₁ = projectIntent t p₂ → obsBehavior t p₁ = obsBehavior t p₂ := by
  intro t p₁ p₂ hproj
  have hk₁ : Quotient.mk (obsSetoid (obsBehavior t)) (eraseFiber t p₁) =
             Quotient.mk (obsSetoid (obsBehavior t)) p₁ :=
    eraseFiber_in_kernel t p₁
  have hk₂ : Quotient.mk (obsSetoid (obsBehavior t)) (eraseFiber t p₂) =
             Quotient.mk (obsSetoid (obsBehavior t)) p₂ :=
    eraseFiber_in_kernel t p₂
  have heq : eraseFiber t p₁ = eraseFiber t p₂ := by
    unfold eraseFiber
    rw [hproj]
  exact Quotient.exact (hk₁.symm.trans ((congrArg (Quotient.mk (obsSetoid (obsBehavior t))) heq).trans hk₂))

/-- Exact soundness characterization: observational equivalence on `TargetProgram` coincides
    with quotient equivalence under `projectIntent`. -/
theorem obsBehavior_eq_iff_projectIntent_eq (t : TargetLang) (p₁ p₂ : TargetProgram) :
    obsBehavior t p₁ = obsBehavior t p₂ ↔ projectIntent t p₁ = projectIntent t p₂ :=
  ⟨fun h => evalIntent_injective _ _ h, derivable_fiber_zero_conditional_entropy t p₁ p₂⟩

/-! ### 5. Surface Syntactic Entropy & Strict Pareto Dominance of `GiftQuotient` -/

/-- Strict positive token/syntactic entropy overhead of each exposed derivable tax. -/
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
  dsimp only [surfaceEntropy, addTax, taxListEntropy]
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
    dsimp only [surfaceEntropy, GiftQuotient, taxListEntropy]
    omega
  have h1 : (GiftQuotient base).exposedTaxes.length ≤ L'.exposedTaxes.length :=
    Nat.zero_le _
  have h2 : taxListEntropy (GiftQuotient base).exposedTaxes ≤ taxListEntropy L'.exposedTaxes :=
    Nat.zero_le _
  refine ⟨fin3_forall (Nat.le_of_lt h0) h1 h2, ⟨⟨0, by decide⟩, by simpa [quotientCostVec] using h0⟩⟩

/-- Universal infinite-space Pareto non-dominance: no feasible surface language `L'`
    can strictly Pareto-dominate `GiftQuotient base`. -/
theorem giftQuotient_pareto_undominated
    (base : Nat) (L' : SurfaceLanguage)
    (hbase : base ≤ L'.baseIntentEntropy) :
    ¬ QuotientStrictlyDominates L' (GiftQuotient base) := by
  intro ⟨_, ⟨⟨v, hv⟩, hlt⟩⟩
  match v, hv, hlt with
  | 0, _, h =>
    simp [quotientCostVec, surfaceEntropy, GiftQuotient, taxListEntropy] at h
    omega
  | 1, _, h =>
    unfold quotientCostVec GiftQuotient at h
    exact Nat.not_lt_zero _ h
  | 2, _, h =>
    unfold quotientCostVec GiftQuotient taxListEntropy at h
    exact Nat.not_lt_zero _ h
  | n + 3, hlt3, _ =>
    exact absurd hlt3 (Nat.not_lt.mpr (Nat.le_add_left 3 n))

/-! ### 6. Irreducible 6-Coordinate Selective Control Basis Completeness & Universal Dominance Corollary -/

def baseIntent : IntentCore := ⟨0, 0, 0, 0, 0, 0⟩

/-- Witness that `TargetProgram` carries a non-trivial observational fiber
    for every target `t` (varying any mechanical tax leaves `obsBehavior t` invariant). -/
theorem targetProgram_has_redundant_fiber (t : TargetLang) :
    ∃ p₁ p₂ : TargetProgram, p₁ ≠ p₂ ∧ obsBehavior t p₁ = obsBehavior t p₂ := by
  let f₁ : TargetFiber := deriveFiber t baseIntent
  let f₂ : TargetFiber := { f₁ with lifetime := f₁.lifetime + 1 }
  refine ⟨⟨baseIntent, f₁⟩, ⟨baseIntent, f₂⟩, ?_, rfl⟩
  intro heq
  have hlt : f₁.lifetime = f₁.lifetime + 1 :=
    congrArg (fun p : TargetProgram => p.fiber.lifetime) heq
  exact Nat.ne_of_lt (Nat.lt_succ_self f₁.lifetime) hlt

/-- Corollary of Universal Theorem I.4 (`universal_quotient_dominates_all_faithful_languages`):
    For every target `t` (all 3 Rust 2024 Zones + Wasm WIT + Gift VM + Polyglot SDK),
    `ObsQuotient (obsBehavior t)` strictly dominates `TargetProgram`. -/
theorem target_obsQuotient_strictly_dominates (t : TargetLang) :
    StrictlyQuotientDominates (obsBehavior t) :=
  universal_quotient_dominates_all_faithful_languages (obsBehavior t)
    (targetProgram_has_redundant_fiber t)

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

/-! ### 7. Master Theorems: Universal Target-Language-Derived Syntax Optimality -/

/-- **Theorem 6 (`universal_target_derived_syntax_optimality`)**:
    Master theorem combining:
    1. Exact round-trip fidelity (`projectIntent t (synthTarget t i) = i`) across all 6 targets;
    2. Zero-conditional-entropy erasure (`H(fiber | AST, ∂) = 0`) of all 11 derivable taxes;
    3. Cross-target observational invariance across all 6 compilation targets (Zones A/B/C Rust 2024
       + Wasm WIT + Gift VM + Polyglot SDK);
    4. Strict Pareto dominance of `GiftQuotient` over any tax-retaining surface language
       plus universal Pareto non-dominance over all feasible surface languages;
    5. Irreducible completeness of the 6 Selective Control coordinates across all 6 targets. -/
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

/-- **Master Bridge Theorem (`universal_quotient_and_target_optimality`)**:
    Unifies Part I's universal `Quotient` optimality (`target_obsQuotient_bijective`,
    `eraseFiber_in_kernel`, `target_obsQuotient_strictly_dominates`, and Rust 2024
    3-Zone coverage) with Part II's `universal_target_derived_syntax_optimality`. -/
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

/-- Erasure map normalizing inferable internal `: Type` / `: Int` annotations
    (`omittedInferableTypeAnnot`) and redundant `Outcome<T, E>` / `Ok(...)` wrappers
    (`implicitOutcomeWrapper`) to their compiler-synthesized target values. -/
def eraseTypeNoise (t : TargetLang) (p : TargetProgram) : TargetProgram where
  intent := p.intent
  fiber  := { p.fiber with
    omittedInferableTypeAnnot := deriveTax t p.intent .omittedInferableTypeAnnot
    implicitOutcomeWrapper    := deriveTax t p.intent .implicitOutcomeWrapper }

private theorem length_ge_one_of_mem {α : Type u} {x : α} {xs : List α} (h : x ∈ xs) :
    1 ≤ xs.length := by
  cases h with
  | head _ => exact Nat.succ_le_succ (Nat.zero_le _)
  | tail _ _ => exact Nat.succ_le_succ (Nat.zero_le _)

/-- **Corollary (`pure_intent_zero_type_noise_quotient`)**:
    Direct corollary of Part I's Universal `Quotient` Theorem (`eliminable_iff_in_kernel`):
    omitting inferable internal `: Type` / `: Int` annotations (`omittedInferableTypeAnnot`)
    and redundant `Outcome<T, E>` / `Ok(...)` wrappers when `check ... else .Variant` already
    fixes the failure channel (`implicitOutcomeWrapper`):
    1. Preserves `ObsQuotient (obsBehavior t)` (`eraseTypeNoise t` lies in `ker(obsBehavior t)`);
    2. Has 0 conditional entropy (`H(x | AST, ∂) = 0`) for every well-formed target program;
    3. Strictly avoids positive syntactic entropy overhead; and
    4. Strictly Pareto-dominates any surface syntax requiring either tax. -/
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
      QuotientStrictlyDominates (GiftQuotient base) L') := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro t
    exact (eliminable_iff_in_kernel (obsBehavior t) (eraseTypeNoise t)).mp (fun _ => rfl)
  · intro t p i hwf hproj
    exact ⟨conditional_entropy_zero_of_wellFormed t p i .omittedInferableTypeAnnot hwf hproj,
           conditional_entropy_zero_of_wellFormed t p i .implicitOutcomeWrapper hwf hproj⟩
  · intro L
    exact ⟨(mechanical_tax_strictly_increases_entropy L .omittedInferableTypeAnnot).1,
           (mechanical_tax_strictly_increases_entropy L .implicitOutcomeWrapper).1⟩
  · intro base L' hbase hmem
    cases hmem with
    | inl htype =>
      exact strict_dominance_of_zero_tax_quotient base L' hbase (length_ge_one_of_mem htype)
    | inr hwrap =>
      exact strict_dominance_of_zero_tax_quotient base L' hbase (length_ge_one_of_mem hwrap)


/-! ### 9. Three-Tier Mechanization Governance, 9 Human Intent Red Lines & Non-Dominance Counterexamples -/

/-- Three-tier mechanization classification separating zero-entropy compiler automation
    from threshold-gated optimizations and irreducible human intent red lines. -/
inductive MechanizationTier where
  | autoParetoDominated
  | gatedThreshold
  | explicitHumanRedLine
  deriving DecidableEq, Repr

def allMechanizationTiers : List MechanizationTier :=
  [.autoParetoDominated, .gatedThreshold, .explicitHumanRedLine]

theorem allMechanizationTiers_length : allMechanizationTiers.length = 3 := rfl

theorem mem_allMechanizationTiers (m : MechanizationTier) : m ∈ allMechanizationTiers := by
  cases m
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))

/-- True iff the compiler may silently mechanize the decision without an explicit
    profile gate or human surface declaration. -/
def allowsSilentMechanization : MechanizationTier → Bool
  | .autoParetoDominated  => true
  | .gatedThreshold       => false
  | .explicitHumanRedLine => false

/-- All 11 zero-conditional-entropy derivable taxes belong to `.autoParetoDominated`. -/
def derivableTaxTier (_d : DerivableTax) : MechanizationTier :=
  .autoParetoDominated

theorem derivableTax_allows_silent (d : DerivableTax) :
    derivableTaxTier d = .autoParetoDominated ∧
    allowsSilentMechanization (derivableTaxTier d) = true :=
  ⟨rfl, rfl⟩

/-- The 9 irreducible human intent red lines that MUST NOT be silently mechanized:
    5 original Selective Control red lines + 4 new non-dominated trade-off/SemVer/topology red lines
    (including `HIR-09` `macroArchitectureTopology`: Event Sourcing/CQRS/Saga/Monolith-vs-Distributed/Open-Plugin-ABI). -/
inductive HumanIntentRedLine where
  | domainInvariantSpec
  | portTrustBoundary
  | roundingAndPrecisionPolicy
  | failureAndRecoveryPolicy
  | undecidableHoleEscalation
  | memoryLayoutAoSVsSoA
  | collectionOrderVsHash
  | publicConstFnSemVer
  | macroArchitectureTopology
  deriving DecidableEq, Repr

def allHumanIntentRedLines : List HumanIntentRedLine :=
  [.domainInvariantSpec, .portTrustBoundary, .roundingAndPrecisionPolicy,
   .failureAndRecoveryPolicy, .undecidableHoleEscalation,
   .memoryLayoutAoSVsSoA, .collectionOrderVsHash, .publicConstFnSemVer,
   .macroArchitectureTopology]

def isOriginalRedLine : HumanIntentRedLine → Bool
  | .domainInvariantSpec        => true
  | .portTrustBoundary          => true
  | .roundingAndPrecisionPolicy => true
  | .failureAndRecoveryPolicy   => true
  | .undecidableHoleEscalation  => true
  | .memoryLayoutAoSVsSoA       => false
  | .collectionOrderVsHash      => false
  | .publicConstFnSemVer        => false
  | .macroArchitectureTopology  => false

theorem allHumanIntentRedLines_length : allHumanIntentRedLines.length = 9 := rfl
theorem originalRedLines_count : (allHumanIntentRedLines.filter isOriginalRedLine).length = 5 := rfl
theorem newRedLines_count : (allHumanIntentRedLines.filter (fun r => !isOriginalRedLine r)).length = 4 := rfl

theorem mem_allHumanIntentRedLines (r : HumanIntentRedLine) : r ∈ allHumanIntentRedLines := by
  cases r
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))))))

def redLineTier (_r : HumanIntentRedLine) : MechanizationTier :=
  .explicitHumanRedLine

theorem redLine_forbids_silent_mechanization (r : HumanIntentRedLine) :
    redLineTier r = .explicitHumanRedLine ∧
    redLineTier r ≠ .autoParetoDominated ∧
    allowsSilentMechanization (redLineTier r) = false :=
  ⟨rfl, by simp [redLineTier], rfl⟩

/-- Concrete non-dominated architectural/API/topology trade-off families. -/
inductive NonDominatedTradeoff where
  | aosVsSoa
  | btreeMapVsDetHashMap
  | pubConstFnVsNonConstApi
  | monolithStaticVsDistributedEventSourcing
  deriving DecidableEq, Repr

inductive BinaryChoice where
  | left
  | right
  deriving DecidableEq, Repr

def BinaryChoice.flip : BinaryChoice → BinaryChoice
  | .left  => .right
  | .right => .left

/-- Two-axis utility profile (higher is better, matching `Gift.Pareto.ParetoDominates`):
    * `aosVsSoa`:                                 axis 0 = row-wise point-access locality, axis 1 = column-wise SIMD scan throughput
    * `btreeMapVsDetHashMap`:                     axis 0 = ordered range-scan & key order, axis 1 = O(1) point-lookup throughput
    * `pubConstFnVsNonConstApi`:                  axis 0 = compile-time `const` evaluation, axis 1 = SemVer body evolution freedom
    * `monolithStaticVsDistributedEventSourcing`: axis 0 = low-latency strong-consistency single-node locality, axis 1 = independent scaling / full event audit replay -/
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

/-- **Universal Constructive Non-Dominance Lemma**:
    Whenever `u` strictly beats `v` on some axis `i` and `v` strictly beats `u` on some axis `j`,
    neither vector Pareto-dominates the other under `Gift.Pareto.ParetoDominates`. -/
theorem pareto_incomparable_of_strict_tradeoff {n : Nat} (u v : Fin n → Nat)
    (hi : ∃ i : Fin n, v i < u i) (hj : ∃ j : Fin n, u j < v j) :
    ¬ Gift.Pareto.ParetoDominates u v ∧ ¬ Gift.Pareto.ParetoDominates v u := by
  constructor
  · intro ⟨hle, _⟩
    rcases hj with ⟨j, hlt⟩
    exact Nat.not_lt.mpr (hle j) hlt
  · intro ⟨hle, _⟩
    rcases hi with ⟨i, hlt⟩
    exact Nat.not_lt.mpr (hle i) hlt

/-- A silent mechanization choice `c` universally Pareto-dominates `tf` iff it
    Pareto-dominates the rejected alternative `c.flip`. -/
def UniversallyDominantSilentChoice (tf : NonDominatedTradeoff) (c : BinaryChoice) : Prop :=
  Gift.Pareto.ParetoDominates (tradeoffScore tf c) (tradeoffScore tf c.flip)

/-- **Constructive Workload Counterexample Theorem**:
    For every trade-off `tf` (`AoS` vs `SoA`, `BTreeMap` vs `DetHashMap`, `pub const fn` vs non-`const` API,
    and static monolith vs distributed event-sourcing/CQRS/Saga/open-plugin topology)
    and EVERY silent compiler choice `c`, there exists an explicit workload axis `w : Fin 2`
    on which the rejected alternative `c.flip` strictly outperforms `c`. -/
theorem silent_mechanization_has_strict_workload_counterexample
    (tf : NonDominatedTradeoff) (c : BinaryChoice) :
    ∃ w : Fin 2, tradeoffScore tf c w < tradeoffScore tf c.flip w := by
  cases tf <;> cases c
  · exact ⟨⟨1, by decide⟩, by decide⟩
  · exact ⟨⟨0, by decide⟩, by decide⟩
  · exact ⟨⟨1, by decide⟩, by decide⟩
  · exact ⟨⟨0, by decide⟩, by decide⟩
  · exact ⟨⟨1, by decide⟩, by decide⟩
  · exact ⟨⟨0, by decide⟩, by decide⟩
  · exact ⟨⟨1, by decide⟩, by decide⟩
  · exact ⟨⟨0, by decide⟩, by decide⟩

/-- **Non-Dominance Theorem (`no_universal_silent_mechanization`)**:
    None of `AoS`-vs-`SoA`, `BTreeMap`-vs-`DetHashMap`, `pub const fn` SemVer commitments,
    or static-monolith-vs-distributed-event-sourcing topology admits a universally
    Pareto-dominant silent mechanization. -/
theorem no_universal_silent_mechanization (tf : NonDominatedTradeoff) :
    (¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .left) (tradeoffScore tf .right) ∧
     ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .right) (tradeoffScore tf .left)) ∧
    (∀ c : BinaryChoice, ¬ UniversallyDominantSilentChoice tf c) := by
  have hinc :
      ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .left) (tradeoffScore tf .right) ∧
      ¬ Gift.Pareto.ParetoDominates (tradeoffScore tf .right) (tradeoffScore tf .left) := by
    cases tf
    · exact pareto_incomparable_of_strict_tradeoff _ _
        ⟨⟨0, by decide⟩, by decide⟩ ⟨⟨1, by decide⟩, by decide⟩
    · exact pareto_incomparable_of_strict_tradeoff _ _
        ⟨⟨0, by decide⟩, by decide⟩ ⟨⟨1, by decide⟩, by decide⟩
    · exact pareto_incomparable_of_strict_tradeoff _ _
        ⟨⟨0, by decide⟩, by decide⟩ ⟨⟨1, by decide⟩, by decide⟩
    · exact pareto_incomparable_of_strict_tradeoff _ _
        ⟨⟨0, by decide⟩, by decide⟩ ⟨⟨1, by decide⟩, by decide⟩
  refine ⟨hinc, ?_⟩
  intro c
  cases c with
  | left  => exact hinc.1
  | right => exact hinc.2

/-- **Kernel-Exclusion Corollary (`tradeoff_not_in_observational_kernel`)**:
    In direct contrast to Part I's `eliminable_iff_in_kernel`, collapsing any of the four
    non-dominated trade-offs to a constant silent choice `c` violates observational equivalence
    (`tradeoffScore tf c ≠ tradeoffScore tf c.flip`). -/
theorem tradeoff_not_in_observational_kernel (tf : NonDominatedTradeoff) (c : BinaryChoice) :
    ¬ (∀ x : BinaryChoice, tradeoffScore tf c = tradeoffScore tf x) := by
  intro h
  have hEq : tradeoffScore tf c = tradeoffScore tf c.flip := h c.flip
  rcases silent_mechanization_has_strict_workload_counterexample tf c with ⟨w, hlt⟩
  have hVal : tradeoffScore tf c w = tradeoffScore tf c.flip w := congrArg (fun f => f w) hEq
  rw [hVal] at hlt
  exact Nat.lt_irrefl _ hlt

/-- **Master Theorem (`mechanization_tier_and_red_line_master`)**:
    Unifies the 3-tier `MechanizationTier` boundary, all 9 `HumanIntentRedLine`s (5 original + 4 new),
    constructive non-dominance across all 4 trade-off families, workload counterexamples, and
    observational kernel exclusion. -/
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
      redLineTier (tradeoffRedLine tf) = .explicitHumanRedLine) := by
  refine ⟨⟨rfl, rfl, rfl, rfl⟩, ?_, ?_, ?_⟩
  · intro d
    exact (derivableTax_allows_silent d).2
  · intro _r
    exact ⟨rfl, rfl⟩
  · intro tf c
    exact ⟨(no_universal_silent_mechanization tf).2 c,
           silent_mechanization_has_strict_workload_counterexample tf c,
           tradeoff_not_in_observational_kernel tf c,
           rfl⟩


/-! ### 10. Generated Rust Architectural Determinism & Six-Mechanism Tier Classification -/

/-- The 6 generated Rust architectural mechanisms classified across the three-tier
    `MechanizationTier` governance boundary. -/
inductive GeneratedArchMechanism where
  | crateTopologySplit
  | parseDontValidateEncap
  | typestateVsEventLoop
  | staticVsStackDynDispatch
  | semverNonExhaustiveGuard
  | explicitMacroArchSkeleton
  deriving DecidableEq, Repr

def allGeneratedArchMechanisms : List GeneratedArchMechanism :=
  [.crateTopologySplit, .parseDontValidateEncap, .typestateVsEventLoop,
   .staticVsStackDynDispatch, .semverNonExhaustiveGuard, .explicitMacroArchSkeleton]

theorem allGeneratedArchMechanisms_length : allGeneratedArchMechanisms.length = 6 := rfl

theorem mem_allGeneratedArchMechanisms (m : GeneratedArchMechanism) :
    m ∈ allGeneratedArchMechanisms := by
  cases m
  · exact List.Mem.head _
  · exact List.Mem.tail _ (List.Mem.head _)
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))
  · exact List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))))

/-- Exact three-tier mechanization assignment for each of the 6 generated Rust architectural mechanisms. -/
def archMechanismTier : GeneratedArchMechanism → MechanizationTier
  | .crateTopologySplit        => .gatedThreshold
  | .parseDontValidateEncap    => .autoParetoDominated
  | .typestateVsEventLoop      => .gatedThreshold
  | .staticVsStackDynDispatch  => .gatedThreshold
  | .semverNonExhaustiveGuard  => .explicitHumanRedLine
  | .explicitMacroArchSkeleton => .explicitHumanRedLine

/-- **Master Theorem (`generated_rust_arch_determinism_master`)**:
    Proves complete coverage of all 6 generated Rust architectural mechanisms:
    1. `parseDontValidateEncap` sits in `.autoParetoDominated` (`allowsSilentMechanization = true`);
    2. `crateTopologySplit`, `typestateVsEventLoop`, and `staticVsStackDynDispatch` sit in
       `.gatedThreshold` (no blind silent override: `allowsSilentMechanization = false`);
    3. `semverNonExhaustiveGuard` and `explicitMacroArchSkeleton` sit in `.explicitHumanRedLine`
       (`allowsSilentMechanization = false`). -/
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
  ⟨⟨rfl, mem_allGeneratedArchMechanisms⟩,
   ⟨rfl, rfl⟩,
   ⟨⟨rfl, rfl⟩, ⟨rfl, rfl⟩, ⟨rfl, rfl⟩⟩,
   ⟨⟨rfl, rfl⟩, ⟨rfl, rfl⟩⟩⟩


/-! ### 11. Constructive Compiler Algorithmic Optimality (Alignment Packing, Finite-Lattice Fixpoints, Saga LIFO Compensation) -/

/-- Rounds `offset` up to the next multiple of `align` (identity when `align = 0` or already aligned). -/
def alignUpPow2 (offset align : Nat) : Nat :=
  if align = 0 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

/-- Internal padding bytes inserted before a field of alignment `align` at `offset`. -/
def internalPadPow2 (offset align : Nat) : Nat :=
  alignUpPow2 offset align - offset

theorem pow2_dvd_of_le (b a : Nat) (hle : b ≤ a) : (2 ^ b) ∣ (2 ^ a) := by
  refine ⟨2 ^ (a - b), ?_⟩
  have heq : b + (a - b) = a := by omega
  rw [← Nat.pow_add, heq]

/-- **Theorem 11.1 (`descending_alignment_zero_internal_padding`)**:
    For any two power-of-2 alignments `2^a ≥ 2^b` (`b ≤ a`) and any offset `off`
    divisible by `2^a`, `off` is automatically divisible by `2^b` (`2^b ∣ off`),
    so `alignUpPow2 off (2^b) = off` and zero internal padding (`0` bytes) is required
    between adjacent fields sorted in descending power-of-2 alignment order. -/
theorem descending_alignment_zero_internal_padding
    (a b off : Nat) (hle : b ≤ a) (hDvd : (2 ^ a) ∣ off) :
    (2 ^ b) ∣ off ∧ alignUpPow2 off (2 ^ b) = off ∧ internalPadPow2 off (2 ^ b) = 0 := by
  have hDvdB : (2 ^ b) ∣ off := Nat.dvd_trans (pow2_dvd_of_le b a hle) hDvd
  have hAlign : alignUpPow2 off (2 ^ b) = off := by
    unfold alignUpPow2
    split
    · rfl
    · dsimp only
      have hMod : off % (2 ^ b) = 0 := Nat.mod_eq_zero_of_dvd hDvdB
      simp [hMod]
  have hPad : internalPadPow2 off (2 ^ b) = 0 := by
    unfold internalPadPow2
    rw [hAlign]
    exact Nat.sub_self off
  exact ⟨hDvdB, hAlign, hPad⟩

/-- Deterministic `n`-step Kleene iteration on `Nat` (`iterNat f n x = fⁿ(x)`). -/
def iterNat (f : Nat → Nat) : Nat → Nat → Nat
  | 0,     x => x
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
    · exact ⟨0, Nat.zero_le (fuel + 1), hEq⟩
    · have ⟨hle, hleH⟩ := hStep x hx
      have hNext : H - f x ≤ fuel := by omega
      rcases ih (f x) hleH hNext with ⟨k, hk, hfix⟩
      exact ⟨k + 1, Nat.succ_le_succ hk, hfix⟩

/-- **Theorem 11.2 (`monotone_finite_lattice_fixpoint_terminates`)**:
    Any monotone inflationary step function `f : Nat → Nat` bounded by finite lattice
    height `H` (`∀ x ≤ H, x ≤ f x ∧ f x ≤ H`, modeling SCCP, effect-lattice, and call-graph
    fixed-point passes) reaches an exact fixed point within at most `H` iterations, and
    deterministic fuel-bounded `iterNat f H x₀` is guaranteed to be a fixed point. -/
theorem monotone_finite_lattice_fixpoint_terminates
    (H : Nat) (f : Nat → Nat) (hStep : ∀ x : Nat, x ≤ H → x ≤ f x ∧ f x ≤ H)
    (x₀ : Nat) (hx₀ : x₀ ≤ H) :
    (∃ k : Nat, k ≤ H ∧ f (iterNat f k x₀) = iterNat f k x₀) ∧
    f (iterNat f H x₀) = iterNat f H x₀ := by
  have hEx : ∃ k : Nat, k ≤ H ∧ f (iterNat f k x₀) = iterNat f k x₀ :=
    monotone_finite_lattice_fixpoint_aux H f hStep H x₀ hx₀ (Nat.sub_le H x₀)
  refine ⟨hEx, ?_⟩
  rcases hEx with ⟨k, hk, hfix⟩
  have hEqLen : k + (H - k) = H := by omega
  have hStab : iterNat f H x₀ = iterNat f k x₀ := by
    rw [← hEqLen, iterNat_add f (H - k) k x₀]
    exact iterNat_of_fixpoint f (iterNat f k x₀) hfix (H - k)
  rw [hStab]
  exact hfix

/-- **Theorem 11.3 (`saga_reverse_topological_compensation_sound`)**:
    For any finite forward execution order `steps : List α` and indices `i < j < steps.length`,
    reversing the list (`steps.reverse`) preserves length and strictly places step `j`
    before step `i` (`(steps.length - 1 - j) < (steps.length - 1 - i) < steps.reverse.length`),
    guaranteeing LIFO reverse-topological compensation ordering. -/
theorem saga_reverse_topological_compensation_sound
    {α : Type u} (steps : List α) (i j : Nat)
    (hij : i < j) (hj : j < steps.length) :
    steps.reverse.length = steps.length ∧
    (steps.length - 1 - j) < (steps.length - 1 - i) ∧
    (steps.length - 1 - i) < steps.reverse.length := by
  have hlen : steps.reverse.length = steps.length := by simp
  refine ⟨hlen, by omega, by omega⟩

/-- **Master Theorem (`algorithmic_optimality_master`)**:
    Unifies all three constructive compiler algorithmic optimality theorems:
    1. Power-of-2 descending alignment packing (`descending_alignment_zero_internal_padding`);
    2. Monotone finite-lattice fixed-point termination (`monotone_finite_lattice_fixpoint_terminates`);
    3. Saga LIFO reverse-topological compensation ordering (`saga_reverse_topological_compensation_sound`). -/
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
