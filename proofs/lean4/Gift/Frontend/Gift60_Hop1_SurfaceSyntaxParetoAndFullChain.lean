-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2) @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift60 — Hop 1 Full-Chain Proof (`G-01`..`G-04`) & Universal Infinite-Space Surface Syntax Pareto -/

namespace Gift.Hop1

/-! ## 1. `G-01`: Deterministic LL(1) Table Lookup over 6 Orthogonal Top-Level Constructs -/

inductive TopTok where
  | kwType | kwEntity | kwFn | kwPort | kwUnit | kwUse | tokOther
  deriving DecidableEq, Repr

inductive TopConstruct where
  | typeDecl | entityDecl | fnDecl | portDecl | unitDecl | useDecl
  deriving DecidableEq, Repr

def firstTok : TopConstruct → TopTok
  | .typeDecl   => .kwType
  | .entityDecl => .kwEntity
  | .fnDecl     => .kwFn
  | .portDecl   => .kwPort
  | .unitDecl   => .kwUnit
  | .useDecl    => .kwUse

def ll1Table : TopTok → Option TopConstruct
  | .kwType   => some .typeDecl
  | .kwEntity => some .entityDecl
  | .kwFn     => some .fnDecl
  | .kwPort   => some .portDecl
  | .kwUnit   => some .unitDecl
  | .kwUse    => some .useDecl
  | .tokOther => none

theorem firstTok_injective (c₁ c₂ : TopConstruct) (h : firstTok c₁ = firstTok c₂) : c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> first | rfl | cases h

theorem ll1Table_sound (c : TopConstruct) : ll1Table (firstTok c) = some c := by
  cases c <;> rfl

/-- **G-01 (LL(1) Unique Production Selection)**. -/
theorem hop1_g01_ll1_unique :
    (∀ (c : TopConstruct), ll1Table (firstTok c) = some c) ∧
    (∀ (t : TopTok) (c₁ c₂ : TopConstruct),
      firstTok c₁ = t → firstTok c₂ = t → c₁ = c₂) ∧
    (∀ (t : TopTok) (c₁ c₂ : TopConstruct),
      ll1Table t = some c₁ → ll1Table t = some c₂ → c₁ = c₂) := by
  refine ⟨ll1Table_sound, fun _ c₁ c₂ h₁ h₂ => firstTok_injective c₁ c₂ (h₁.trans h₂.symm), ?_⟩
  intro _ c₁ c₂ h₁ h₂
  rw [h₁] at h₂; cases h₂; rfl

/-! ## 2. `G-02`: Surface-to-HIR Elaboration Soundness & Scope Hygiene -/

inductive HirKind where
  | hirType | hirEntity | hirFn | hirPort | hirUnit | hirImport
  deriving DecidableEq, Repr

structure SurfaceDecl where
  construct : TopConstruct
  name      : String
  deriving DecidableEq, Repr

structure HirBinding where
  name : String
  kind : HirKind
  deriving DecidableEq, Repr

def constructToHirKind : TopConstruct → HirKind
  | .typeDecl   => .hirType
  | .entityDecl => .hirEntity
  | .fnDecl     => .hirFn
  | .portDecl   => .hirPort
  | .unitDecl   => .hirUnit
  | .useDecl    => .hirImport

def elabDecl (d : SurfaceDecl) : HirBinding :=
  { name := d.name, kind := constructToHirKind d.construct }

def lookupEnv (x : String) : List HirBinding → Option HirKind
  | [] => none
  | b :: rest => if b.name = x then some b.kind else lookupEnv x rest

def EnvHygienic : List HirBinding → Prop
  | [] => True
  | b :: rest => lookupEnv b.name rest = none ∧ EnvHygienic rest

def elabInsert (d : SurfaceDecl) (env : List HirBinding) : Option (List HirBinding) :=
  match lookupEnv d.name env with
  | some _ => none
  | none   => some (elabDecl d :: env)

def elabModule : List SurfaceDecl → List HirBinding → Option (List HirBinding)
  | [], env => some env
  | d :: ds, env =>
    match elabInsert d env with
    | none => none
    | some env' => elabModule ds env'

theorem elabInsert_preserves_existing (d : SurfaceDecl)
    (env env' : List HirBinding) (x : String) (k : HirKind)
    (hins : elabInsert d env = some env') (hlook : lookupEnv x env = some k) :
    lookupEnv x env' = some k := by
  unfold elabInsert at hins
  cases hfresh : lookupEnv d.name env with
  | some _ => rw [hfresh] at hins; cases hins
  | none =>
    rw [hfresh] at hins; cases hins
    simp only [lookupEnv, elabDecl]
    by_cases hdx : d.name = x
    · rw [hdx] at hfresh; rw [hfresh] at hlook; cases hlook
    · simp only [hdx, ↓reduceIte]; exact hlook

theorem elabInsert_preserves_hygiene (d : SurfaceDecl) (env env' : List HirBinding)
    (hhyg : EnvHygienic env) (hins : elabInsert d env = some env') : EnvHygienic env' := by
  unfold elabInsert at hins
  cases hfresh : lookupEnv d.name env with
  | some _ => rw [hfresh] at hins; cases hins
  | none => rw [hfresh] at hins; cases hins; exact ⟨hfresh, hhyg⟩

/-- **G-02 (Elaboration Soundness & Scope Hygiene)**. -/
theorem hop1_g02_elab_sound (ds : List SurfaceDecl) (env env' : List HirBinding)
    (hhyg : EnvHygienic env) (helab : elabModule ds env = some env') :
    EnvHygienic env' ∧
    (∀ (x : String) (k : HirKind),
      lookupEnv x env = some k → lookupEnv x env' = some k) := by
  induction ds generalizing env with
  | nil => unfold elabModule at helab; cases helab; exact ⟨hhyg, fun _ _ h => h⟩
  | cons d rest ih =>
    unfold elabModule at helab
    cases hins : elabInsert d env with
    | none => rw [hins] at helab; cases helab
    | some env1 =>
      rw [hins] at helab
      have hres := ih env1 (elabInsert_preserves_hygiene d env env1 hhyg hins) helab
      exact ⟨hres.1, fun x k hlook => hres.2 x k (elabInsert_preserves_existing d env env1 x k hins hlook)⟩

/-! ## 3. `G-03`: ADR-067 P-1 Zero-Overload 22-Keyword Basis Completeness & 6-Slot Irreducibility -/

inductive SemanticIntent where
  | DataADT | StateLaw | Computation | WorldPort | DimensionUnit | ModuleUse
  deriving DecidableEq, Repr

def intentOf : TopConstruct → SemanticIntent
  | .typeDecl   => .DataADT
  | .entityDecl => .StateLaw
  | .fnDecl     => .Computation
  | .portDecl   => .WorldPort
  | .unitDecl   => .DimensionUnit
  | .useDecl    => .ModuleUse

def constructFor : SemanticIntent → TopConstruct
  | .DataADT       => .typeDecl
  | .StateLaw      => .entityDecl
  | .Computation   => .fnDecl
  | .WorldPort     => .portDecl
  | .DimensionUnit => .unitDecl
  | .ModuleUse     => .useDecl

def fullBasis : List TopConstruct :=
  [.typeDecl, .entityDecl, .fnDecl, .portDecl, .unitDecl, .useDecl]

def CoversAllIntents (S : List TopConstruct) : Prop :=
  ∀ (i : SemanticIntent), ∃ (c : TopConstruct), c ∈ S ∧ intentOf c = i

theorem intentOf_injective (c₁ c₂ : TopConstruct) (h : intentOf c₁ = intentOf c₂) : c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> first | rfl | cases h

theorem intentOf_constructFor (i : SemanticIntent) : intentOf (constructFor i) = i := by
  cases i <;> rfl

theorem fullBasis_covers_all : CoversAllIntents fullBasis := by
  intro i
  cases i
  · exact ⟨.typeDecl, List.Mem.head _, rfl⟩
  · exact ⟨.entityDecl, List.Mem.tail _ (List.Mem.head _), rfl⟩
  · exact ⟨.fnDecl, List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)), rfl⟩
  · exact ⟨.portDecl, List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))), rfl⟩
  · exact ⟨.unitDecl, List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _)))), rfl⟩
  · exact ⟨.useDecl, List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.tail _ (List.Mem.head _))))), rfl⟩

def b2n : Bool → Nat
  | true  => 1
  | false => 0

def hasConstruct (c : TopConstruct) : List TopConstruct → Bool
  | [] => false
  | x :: xs => if x = c then true else hasConstruct c xs

def countCovered (S : List TopConstruct) : Nat :=
  b2n (hasConstruct .typeDecl S) + b2n (hasConstruct .entityDecl S) +
  b2n (hasConstruct .fnDecl S) + b2n (hasConstruct .portDecl S) +
  b2n (hasConstruct .unitDecl S) + b2n (hasConstruct .useDecl S)

theorem hasConstruct_cons_eq (c : TopConstruct) (xs : List TopConstruct) :
    hasConstruct c (c :: xs) = true := by simp [hasConstruct]

theorem hasConstruct_cons_ne (c x : TopConstruct) (xs : List TopConstruct) (h : x ≠ c) :
    hasConstruct c (x :: xs) = hasConstruct c xs := by simp [hasConstruct, h]

theorem hasConstruct_of_mem (c : TopConstruct) (S : List TopConstruct) (h : c ∈ S) :
    hasConstruct c S = true := by
  induction S with
  | nil => cases h
  | cons x xs ih =>
    unfold hasConstruct
    cases h with
    | head => simp
    | tail _ htail =>
      by_cases hxc : x = c
      · simp [hxc]
      · simp [hxc, ih htail]

theorem countCovered_cons_le (x : TopConstruct) (xs : List TopConstruct) :
    countCovered (x :: xs) ≤ countCovered xs + 1 := by
  unfold countCovered
  have hb : b2n true = 1 := rfl
  cases x
  · rw [hasConstruct_cons_eq, hasConstruct_cons_ne .entityDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .typeDecl xs (by decide), hasConstruct_cons_ne .portDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .typeDecl xs (by decide), hasConstruct_cons_ne .useDecl .typeDecl xs (by decide), hb]; omega
  · rw [hasConstruct_cons_ne .typeDecl .entityDecl xs (by decide), hasConstruct_cons_eq,
        hasConstruct_cons_ne .fnDecl .entityDecl xs (by decide), hasConstruct_cons_ne .portDecl .entityDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .entityDecl xs (by decide), hasConstruct_cons_ne .useDecl .entityDecl xs (by decide), hb]; omega
  · rw [hasConstruct_cons_ne .typeDecl .fnDecl xs (by decide), hasConstruct_cons_ne .entityDecl .fnDecl xs (by decide),
        hasConstruct_cons_eq, hasConstruct_cons_ne .portDecl .fnDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .fnDecl xs (by decide), hasConstruct_cons_ne .useDecl .fnDecl xs (by decide), hb]; omega
  · rw [hasConstruct_cons_ne .typeDecl .portDecl xs (by decide), hasConstruct_cons_ne .entityDecl .portDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .portDecl xs (by decide), hasConstruct_cons_eq,
        hasConstruct_cons_ne .unitDecl .portDecl xs (by decide), hasConstruct_cons_ne .useDecl .portDecl xs (by decide), hb]; omega
  · rw [hasConstruct_cons_ne .typeDecl .unitDecl xs (by decide), hasConstruct_cons_ne .entityDecl .unitDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .unitDecl xs (by decide), hasConstruct_cons_ne .portDecl .unitDecl xs (by decide),
        hasConstruct_cons_eq, hasConstruct_cons_ne .useDecl .unitDecl xs (by decide), hb]; omega
  · rw [hasConstruct_cons_ne .typeDecl .useDecl xs (by decide), hasConstruct_cons_ne .entityDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .useDecl xs (by decide), hasConstruct_cons_ne .portDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .useDecl xs (by decide), hasConstruct_cons_eq, hb]; omega

theorem countCovered_le_length (S : List TopConstruct) : countCovered S ≤ S.length := by
  induction S with
  | nil => exact Nat.le_refl 0
  | cons x xs ih => have := countCovered_cons_le x xs; simp only [List.length_cons]; omega

theorem coversAllIntents_imp_mem (S : List TopConstruct)
    (hcov : CoversAllIntents S) (i : SemanticIntent) : constructFor i ∈ S := by
  cases hcov i with
  | intro c hc =>
    have heq : c = constructFor i := intentOf_injective c _ (hc.2.trans (intentOf_constructFor i).symm)
    rw [← heq]; exact hc.1

theorem coversAllIntents_count_eq_six (S : List TopConstruct)
    (hcov : CoversAllIntents S) : countCovered S = 6 := by
  have h1 := hasConstruct_of_mem .typeDecl S (coversAllIntents_imp_mem S hcov .DataADT)
  have h2 := hasConstruct_of_mem .entityDecl S (coversAllIntents_imp_mem S hcov .StateLaw)
  have h3 := hasConstruct_of_mem .fnDecl S (coversAllIntents_imp_mem S hcov .Computation)
  have h4 := hasConstruct_of_mem .portDecl S (coversAllIntents_imp_mem S hcov .WorldPort)
  have h5 := hasConstruct_of_mem .unitDecl S (coversAllIntents_imp_mem S hcov .DimensionUnit)
  have h6 := hasConstruct_of_mem .useDecl S (coversAllIntents_imp_mem S hcov .ModuleUse)
  unfold countCovered; rw [h1, h2, h3, h4, h5, h6]; rfl

inductive GlobalKw17 where
  | kwAlways | kwKeep | kwNever | kwWhen | kwElse | kwCheck | kwMatch
  | kwFor | kwPort | kwBind | kwUnit | kwDecide | kwTrue | kwFalse
  | kwType | kwFn | kwUse
  deriving DecidableEq, Repr

inductive ContextualKw3 where
  | ctxWithin | ctxRound | ctxBy
  deriving DecidableEq, Repr

inductive LoopKw2 where
  | loopBreak | loopContinue
  deriving DecidableEq, Repr

inductive P1KneeKw where
  | global (k : GlobalKw17)
  | contextual (k : ContextualKw3)
  | loop (k : LoopKw2)
  | ctxIn
  deriving DecidableEq, Repr

def allGlobalKw17 : List GlobalKw17 :=
  [ .kwAlways, .kwKeep, .kwNever, .kwWhen, .kwElse, .kwCheck, .kwMatch,
    .kwFor, .kwPort, .kwBind, .kwUnit, .kwDecide, .kwTrue, .kwFalse,
    .kwType, .kwFn, .kwUse ]

def allContextualKw3 : List ContextualKw3 := [ .ctxWithin, .ctxRound, .ctxBy ]
def allLoopKw2 : List LoopKw2 := [ .loopBreak, .loopContinue ]

def p1KneeBasis : List P1KneeKw :=
  [ .global .kwAlways, .global .kwKeep, .global .kwNever, .global .kwWhen,
    .global .kwElse, .global .kwCheck, .global .kwMatch, .global .kwFor,
    .global .kwPort, .global .kwBind, .global .kwUnit, .global .kwDecide,
    .global .kwTrue, .global .kwFalse, .global .kwType, .global .kwFn,
    .global .kwUse,
    .contextual .ctxWithin, .contextual .ctxRound, .contextual .ctxBy,
    .loop .loopBreak, .loop .loopContinue, .ctxIn ]

def countGlobalKw : List P1KneeKw → Nat
  | [] => 0
  | .global _ :: rest => countGlobalKw rest + 1
  | _ :: rest => countGlobalKw rest

/-- Exact ADR-067 P-1 22-keyword budget (`17 global + 3 contextual + 2 loop = 22`). -/
theorem p1Knee_keyword_budget :
    allGlobalKw17.length = 17 ∧
    allContextualKw3.length = 3 ∧
    allLoopKw2.length = 2 ∧
    allGlobalKw17.length + allContextualKw3.length + allLoopKw2.length = 22 ∧
    countGlobalKw p1KneeBasis = 17 :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

def intentCarrierKw : SemanticIntent → P1KneeKw
  | .DataADT       => .global .kwType
  | .StateLaw      => .global .kwAlways
  | .Computation   => .global .kwFn
  | .WorldPort     => .global .kwPort
  | .DimensionUnit => .global .kwUnit
  | .ModuleUse     => .global .kwUse

theorem intentCarrierKw_mem_basis (i : SemanticIntent) : intentCarrierKw i ∈ p1KneeBasis := by
  cases i <;> decide

theorem intentCarrierKw_injective (i₁ i₂ : SemanticIntent)
    (h : intentCarrierKw i₁ = intentCarrierKw i₂) : i₁ = i₂ := by
  cases i₁ <;> cases i₂ <;> first | rfl | cases h

inductive SemanticDomain where
  | domType | domDimension | domFunction | domProofHole | domImport
  | domBinding | domPort | domLoop | domInvariant
  deriving DecidableEq, Repr

inductive SelfHostConstruct where
  | shDim | shRecord | shAdt | shEntity | shFn | shHole | shImport | shBinding
  | shBoundary | shBoundedLoop | shCollectionLoop | shInvAlways | shInvKeep | shInvNever
  deriving DecidableEq, Repr

def allSelfHostConstructs : List SelfHostConstruct :=
  [ .shDim, .shRecord, .shAdt, .shEntity, .shFn, .shHole, .shImport, .shBinding,
    .shBoundary, .shBoundedLoop, .shCollectionLoop, .shInvAlways, .shInvKeep, .shInvNever ]

def selfHostDomain : SelfHostConstruct → SemanticDomain
  | .shDim            => .domDimension
  | .shRecord | .shAdt | .shEntity => .domType
  | .shFn             => .domFunction
  | .shHole           => .domProofHole
  | .shImport         => .domImport
  | .shBinding        => .domBinding
  | .shBoundary       => .domPort
  | .shBoundedLoop | .shCollectionLoop => .domLoop
  | .shInvAlways | .shInvKeep | .shInvNever => .domInvariant

def selfHostPrimaryKw : SelfHostConstruct → P1KneeKw
  | .shDim            => .global .kwUnit
  | .shRecord | .shAdt | .shEntity => .global .kwType
  | .shFn             => .global .kwFn
  | .shHole           => .global .kwDecide
  | .shImport         => .global .kwUse
  | .shBinding        => .global .kwBind
  | .shBoundary       => .global .kwPort
  | .shBoundedLoop | .shCollectionLoop => .global .kwFor
  | .shInvAlways      => .global .kwAlways
  | .shInvKeep        => .global .kwKeep
  | .shInvNever       => .global .kwNever

def overloaded19PrimaryKw : SelfHostConstruct → P1KneeKw
  | .shDim | .shRecord | .shAdt | .shEntity => .global .kwUnit
  | .shFn | .shHole   => .global .kwDecide
  | .shImport | .shBinding => .global .kwBind
  | .shBoundary       => .global .kwPort
  | .shBoundedLoop | .shCollectionLoop => .global .kwFor
  | .shInvAlways      => .global .kwAlways
  | .shInvKeep        => .global .kwKeep
  | .shInvNever       => .global .kwNever

def selfHostSecondaryKw : SelfHostConstruct → Option P1KneeKw
  | .shBoundedLoop    => some (.contextual .ctxBy)
  | .shCollectionLoop => some .ctxIn
  | _                 => none

inductive SelfHostDisambig where
  | tokUnitDim | tokTypeRecord | tokTypeAdt | tokTypeEntity | tokFnDecl | tokDecideHole
  | tokUseImport | tokBindLocal | tokPortBoundary | tokForBy | tokForIn
  | tokAlwaysBody | tokKeepBody | tokNeverBody
  deriving DecidableEq, Repr

def selfHostLL1Key : SelfHostConstruct → P1KneeKw × SelfHostDisambig
  | .shDim            => (.global .kwUnit,   .tokUnitDim)
  | .shRecord         => (.global .kwType,   .tokTypeRecord)
  | .shAdt            => (.global .kwType,   .tokTypeAdt)
  | .shEntity         => (.global .kwType,   .tokTypeEntity)
  | .shFn             => (.global .kwFn,     .tokFnDecl)
  | .shHole           => (.global .kwDecide, .tokDecideHole)
  | .shImport         => (.global .kwUse,    .tokUseImport)
  | .shBinding        => (.global .kwBind,   .tokBindLocal)
  | .shBoundary       => (.global .kwPort,   .tokPortBoundary)
  | .shBoundedLoop    => (.global .kwFor,    .tokForBy)
  | .shCollectionLoop => (.global .kwFor,    .tokForIn)
  | .shInvAlways      => (.global .kwAlways, .tokAlwaysBody)
  | .shInvKeep        => (.global .kwKeep,   .tokKeepBody)
  | .shInvNever       => (.global .kwNever,  .tokNeverBody)

theorem selfHostPrimaryKw_mem_basis (s : SelfHostConstruct) : selfHostPrimaryKw s ∈ p1KneeBasis := by
  cases s <;> decide

theorem selfHostSecondaryKw_mem_basis (s : SelfHostConstruct) (k : P1KneeKw)
    (h : selfHostSecondaryKw s = some k) : k ∈ p1KneeBasis := by
  cases s <;> cases h <;> decide

theorem selfHostLL1Key_injective (s₁ s₂ : SelfHostConstruct)
    (h : selfHostLL1Key s₁ = selfHostLL1Key s₂) : s₁ = s₂ := by
  cases s₁ <;> cases s₂ <;> first | rfl | cases h

theorem selfHost_zero_cross_domain_overload (s₁ s₂ : SelfHostConstruct)
    (h : selfHostPrimaryKw s₁ = selfHostPrimaryKw s₂) : selfHostDomain s₁ = selfHostDomain s₂ := by
  cases s₁ <;> cases s₂ <;> first | rfl | cases h

def countConflictsWith (s : SelfHostConstruct) : List SelfHostConstruct → Nat
  | [] => 0
  | t :: ts => (if s ≠ t ∧ selfHostLL1Key s = selfHostLL1Key t then 1 else 0) + countConflictsWith s ts

def countAllConflicts : List SelfHostConstruct → List SelfHostConstruct → Nat
  | [], _ => 0
  | s :: ss, all => countConflictsWith s all + countAllConflicts ss all

def selfHostLL1ConflictCount : Nat :=
  countAllConflicts allSelfHostConstructs allSelfHostConstructs

theorem selfHostLL1ConflictCount_zero : selfHostLL1ConflictCount = 0 := rfl

def countOverloadsWith (kw : SelfHostConstruct → P1KneeKw) (s : SelfHostConstruct) : List SelfHostConstruct → Nat
  | [] => 0
  | t :: ts => (if kw s = kw t ∧ selfHostDomain s ≠ selfHostDomain t then 1 else 0) + countOverloadsWith kw s ts

def countAllOverloads (kw : SelfHostConstruct → P1KneeKw) : List SelfHostConstruct → List SelfHostConstruct → Nat
  | [], _ => 0
  | s :: ss, all => countOverloadsWith kw s all + countAllOverloads kw ss all

def p1KneeOverloadCount : Nat :=
  countAllOverloads selfHostPrimaryKw allSelfHostConstructs allSelfHostConstructs

theorem p1KneeOverloadCount_zero : p1KneeOverloadCount = 0 := rfl

def overloaded19OverloadCount : Nat :=
  countAllOverloads overloaded19PrimaryKw allSelfHostConstructs allSelfHostConstructs

theorem overloaded19OverloadCount_pos : 0 < overloaded19OverloadCount := by decide

/-- **G-03 (ADR-067 P-1 Zero-Overload 22-Keyword Basis Completeness & 6-Slot Irreducibility)**. -/
theorem hop1_g03_six_construct_basis_complete :
    (CoversAllIntents fullBasis ∧
     fullBasis.length = 6 ∧
     (∀ (S : List TopConstruct), S.length ≤ 5 → ¬ CoversAllIntents S)) ∧
    (allGlobalKw17.length = 17 ∧
     allContextualKw3.length = 3 ∧
     allLoopKw2.length = 2 ∧
     allGlobalKw17.length + allContextualKw3.length + allLoopKw2.length = 22 ∧
     countGlobalKw p1KneeBasis = 17) ∧
    ((∀ (i : SemanticIntent), intentCarrierKw i ∈ p1KneeBasis) ∧
     (∀ (i₁ i₂ : SemanticIntent), intentCarrierKw i₁ = intentCarrierKw i₂ → i₁ = i₂)) ∧
    ((∀ (s : SelfHostConstruct), selfHostPrimaryKw s ∈ p1KneeBasis) ∧
     (∀ (s : SelfHostConstruct) (k : P1KneeKw),
       selfHostSecondaryKw s = some k → k ∈ p1KneeBasis)) ∧
    ((∀ (s₁ s₂ : SelfHostConstruct),
       selfHostPrimaryKw s₁ = selfHostPrimaryKw s₂ → selfHostDomain s₁ = selfHostDomain s₂) ∧
     p1KneeOverloadCount = 0 ∧
     0 < overloaded19OverloadCount) ∧
    ((∀ (s₁ s₂ : SelfHostConstruct), selfHostLL1Key s₁ = selfHostLL1Key s₂ → s₁ = s₂) ∧
     selfHostLL1ConflictCount = 0) := by
  refine ⟨⟨fullBasis_covers_all, rfl, ?_⟩,
          p1Knee_keyword_budget,
          ⟨intentCarrierKw_mem_basis, intentCarrierKw_injective⟩,
          ⟨selfHostPrimaryKw_mem_basis, selfHostSecondaryKw_mem_basis⟩,
          ⟨selfHost_zero_cross_domain_overload, p1KneeOverloadCount_zero, overloaded19OverloadCount_pos⟩,
          ⟨selfHostLL1Key_injective, selfHostLL1ConflictCount_zero⟩⟩
  intro S hlen hcov
  have hcnt := coversAllIntents_count_eq_six S hcov
  have hle := countCovered_le_length S
  omega

/-! ## 4. `G-04`: Universal Infinite-Space Hop-1 Pareto Theorem (with ADR-067 P-1) -/

structure UniversalGrammar where
  lookahead     : Nat
  topHeads      : Nat
  overloadCount : Nat
  controlTax    : Nat
  gramCost      : Nat
  progCost      : Nat
  deriving DecidableEq, Repr

def mdlCost (L : UniversalGrammar) : Nat := L.gramCost + L.progCost
def UniversalGrammar.zeroCrossDomainOverload (L : UniversalGrammar) : Prop := L.overloadCount = 0
abbrev zeroCrossDomainOverload := UniversalGrammar.zeroCrossDomainOverload

def FeasibleHop1 (m mdlFloor : Nat) (L : UniversalGrammar) : Prop :=
  1 ≤ L.lookahead ∧ m ≤ L.topHeads ∧ mdlFloor ≤ mdlCost L

def Hop1StrictlyDominates (L₁ L₂ : UniversalGrammar) : Prop :=
  (L₁.lookahead ≤ L₂.lookahead ∧ L₁.topHeads ≤ L₂.topHeads ∧
   L₁.overloadCount ≤ L₂.overloadCount ∧ L₁.controlTax ≤ L₂.controlTax ∧
   mdlCost L₁ ≤ mdlCost L₂) ∧
  (L₁.lookahead < L₂.lookahead ∨ L₁.topHeads < L₂.topHeads ∨
   L₁.overloadCount < L₂.overloadCount ∨ L₁.controlTax < L₂.controlTax ∨
   mdlCost L₁ < mdlCost L₂)

def giftHop1Grammar (m gramB progB : Nat) : UniversalGrammar :=
  { lookahead := 1, topHeads := m, overloadCount := 0, controlTax := 0, gramCost := gramB, progCost := progB }

def hop1CostVec (L : UniversalGrammar) (i : Fin 5) : Nat :=
  match i.val with
  | 0 => L.lookahead
  | 1 => L.topHeads
  | 2 => L.overloadCount
  | 3 => L.controlTax
  | _ => mdlCost L

private theorem fin5_forall {P : Fin 5 → Prop}
    (h0 : P ⟨0, by decide⟩) (h1 : P ⟨1, by decide⟩) (h2 : P ⟨2, by decide⟩)
    (h3 : P ⟨3, by decide⟩) (h4 : P ⟨4, by decide⟩) : ∀ i : Fin 5, P i := by
  intro ⟨v, hv⟩
  match v, hv with
  | 0, _     => exact h0
  | 1, _     => exact h1
  | 2, _     => exact h2
  | 3, _     => exact h3
  | 4, _     => exact h4
  | n + 5, h => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 5 n))

theorem hop1StrictlyDominates_iff_paretoDominates_dual (L₁ L₂ : UniversalGrammar) :
    Hop1StrictlyDominates L₁ L₂ ↔
    Gift.Pareto.ParetoDominates (hop1CostVec L₂) (hop1CostVec L₁) := by
  constructor
  · intro ⟨⟨h0, h1, h2, h3, h4⟩, hstrict⟩
    refine ⟨fin5_forall h0 h1 h2 h3 h4, ?_⟩
    rcases hstrict with hs0 | hs1 | hs2 | hs3 | hs4
    · exact ⟨⟨0, by decide⟩, by simpa [hop1CostVec] using hs0⟩
    · exact ⟨⟨1, by decide⟩, by simpa [hop1CostVec] using hs1⟩
    · exact ⟨⟨2, by decide⟩, by simpa [hop1CostVec] using hs2⟩
    · exact ⟨⟨3, by decide⟩, by simpa [hop1CostVec] using hs3⟩
    · exact ⟨⟨4, by decide⟩, by simpa [hop1CostVec] using hs4⟩
  · intro ⟨hle, ⟨⟨v, hv⟩, hlt⟩⟩
    have h0 : L₁.lookahead ≤ L₂.lookahead := by simpa [hop1CostVec] using hle ⟨0, by decide⟩
    have h1 : L₁.topHeads ≤ L₂.topHeads := by simpa [hop1CostVec] using hle ⟨1, by decide⟩
    have h2 : L₁.overloadCount ≤ L₂.overloadCount := by simpa [hop1CostVec] using hle ⟨2, by decide⟩
    have h3 : L₁.controlTax ≤ L₂.controlTax := by simpa [hop1CostVec] using hle ⟨3, by decide⟩
    have h4 : mdlCost L₁ ≤ mdlCost L₂ := by simpa [hop1CostVec] using hle ⟨4, by decide⟩
    refine ⟨⟨h0, h1, h2, h3, h4⟩, ?_⟩
    match v, hv, hlt with
    | 0, _, h => exact Or.inl h
    | 1, _, h => exact Or.inr (Or.inl h)
    | 2, _, h => exact Or.inr (Or.inr (Or.inl h))
    | 3, _, h => exact Or.inr (Or.inr (Or.inr (Or.inl h)))
    | 4, _, h => exact Or.inr (Or.inr (Or.inr (Or.inr h)))
    | n + 5, hlt5, _ => exact absurd hlt5 (Nat.not_lt.mpr (Nat.le_add_left 5 n))

/-- **Universal Infinite-Space Hop-1 Global Pareto Optimality Theorem**. -/
theorem universal_hop1_global_pareto (m gramB progB : Nat) :
    FeasibleHop1 m (gramB + progB) (giftHop1Grammar m gramB progB) ∧
    zeroCrossDomainOverload (giftHop1Grammar m gramB progB) ∧
    (∀ (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      ¬ Hop1StrictlyDominates L (giftHop1Grammar m gramB progB)) := by
  refine ⟨⟨Nat.le_refl 1, Nat.le_refl m, Nat.le_refl (gramB + progB)⟩, rfl, ?_⟩
  intro L ⟨hk, hm, hmdl⟩ ⟨_, hstrict⟩
  rcases hstrict with hlt_k | hlt_m | hlt_ov | hlt_c | hlt_mdl
  · exact Nat.not_lt_of_ge hk hlt_k
  · exact Nat.not_lt_of_ge hm hlt_m
  · exact Nat.not_lt_zero L.overloadCount hlt_ov
  · exact Nat.not_lt_zero L.controlTax hlt_c
  · exact Nat.not_lt_of_ge hmdl hlt_mdl

theorem mdl_grammar_program_tradeoff (m gramB progB : Nat) (L : UniversalGrammar)
    (hfeas : FeasibleHop1 m (gramB + progB) L) (hlt : L.gramCost < gramB) :
    progB < L.progCost := by
  have hmdl : gramB + progB ≤ L.gramCost + L.progCost := hfeas.2.2; omega

theorem giftHop1_dominates_any_suboptimal_feasible (m gramB progB : Nat)
    (L : UniversalGrammar) (hfeas : FeasibleHop1 m (gramB + progB) L)
    (hsub : 1 < L.lookahead ∨ m < L.topHeads ∨ 0 < L.overloadCount ∨
            0 < L.controlTax ∨ gramB + progB < mdlCost L) :
    Hop1StrictlyDominates (giftHop1Grammar m gramB progB) L := by
  rcases hfeas with ⟨hk, hm, hmdl⟩
  exact ⟨⟨hk, hm, Nat.zero_le L.overloadCount, Nat.zero_le L.controlTax, hmdl⟩, hsub⟩

theorem giftHop1_dominates_overloaded_19kw_and_bloated_28kw
    (progB : Nat) (L₁ L₂ : UniversalGrammar)
    (hfeas₁ : FeasibleHop1 6 (22 + progB) L₁) (h19 : L₁.gramCost ≤ 19) (hoverload : 1 ≤ L₁.overloadCount)
    (hfeas₂ : FeasibleHop1 6 (22 + progB) L₂) (h28 : 28 ≤ L₂.gramCost) (hprog₂ : progB ≤ L₂.progCost) :
    Hop1StrictlyDominates (giftHop1Grammar 6 22 progB) L₁ ∧
    progB + 3 ≤ L₁.progCost ∧
    Hop1StrictlyDominates (giftHop1Grammar 6 22 progB) L₂ := by
  have hov : 0 < L₁.overloadCount := Nat.lt_of_lt_of_le (by decide : 0 < 1) hoverload
  have hpen₁ : progB + 3 ≤ L₁.progCost := by have := hfeas₁.2.2; unfold mdlCost at this; omega
  have hmdl₂ : 22 + progB < mdlCost L₂ := by unfold mdlCost; omega
  exact ⟨giftHop1_dominates_any_suboptimal_feasible 6 22 progB L₁ hfeas₁ (Or.inr (Or.inr (Or.inl hov))),
         hpen₁,
         giftHop1_dominates_any_suboptimal_feasible 6 22 progB L₂ hfeas₂ (Or.inr (Or.inr (Or.inr (Or.inr hmdl₂))))⟩

def projectHop1Grammar (h : Nat) (L : Gift.Pareto.UniversalLangDesign) : UniversalGrammar :=
  { lookahead := L.parseLookahead, topHeads := h, overloadCount := L.overloadCount,
    controlTax := L.humanControlTax, gramCost := L.grammarMdl, progCost := L.corpusMdl }

theorem hop1_feasible_universe_crosslink
    (B : Gift.Pareto.PhysicalBounds) (L : Gift.Pareto.UniversalLangDesign)
    (m h : Nat) (hm : m ≤ h) (hU : Gift.Pareto.FeasibleUniverse B L) :
    FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) ∧
    ¬ Hop1StrictlyDominates (projectHop1Grammar h L)
        (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl) ∧
    ¬ Gift.Pareto.ParetoDominates
        (hop1CostVec (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl))
        (hop1CostVec (projectHop1Grammar h L)) := by
  have hfeas : FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) :=
    ⟨Nat.le_trans B.minLookahead_pos hU.law2.1, hm, hU.law2.2⟩
  have hndom := (universal_hop1_global_pareto m B.minGrammarMdl B.minCorpusMdl).2.2
    (projectHop1Grammar h L) hfeas
  exact ⟨hfeas, hndom, fun hdom =>
    hndom ((hop1StrictlyDominates_iff_paretoDominates_dual _ _).mpr hdom)⟩

/-- **G-04 (Universal Infinite-Space Hop-1 Pareto Optimality with ADR-067 P-1)**. -/
theorem hop1_g04_pareto_optimal :
    (∀ (m gramB progB : Nat),
      FeasibleHop1 m (gramB + progB) (giftHop1Grammar m gramB progB) ∧
      zeroCrossDomainOverload (giftHop1Grammar m gramB progB) ∧
      (∀ (L : UniversalGrammar),
        FeasibleHop1 m (gramB + progB) L →
        ¬ Hop1StrictlyDominates L (giftHop1Grammar m gramB progB))) ∧
    (∀ (m gramB progB : Nat) (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      L.gramCost < gramB → progB < L.progCost) ∧
    (∀ (m gramB progB : Nat) (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      (1 < L.lookahead ∨ m < L.topHeads ∨ 0 < L.overloadCount ∨
       0 < L.controlTax ∨ gramB + progB < mdlCost L) →
      Hop1StrictlyDominates (giftHop1Grammar m gramB progB) L) ∧
    (∀ (B : Gift.Pareto.PhysicalBounds) (L : Gift.Pareto.UniversalLangDesign) (m h : Nat),
      m ≤ h →
      Gift.Pareto.FeasibleUniverse B L →
      FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) ∧
      ¬ Hop1StrictlyDominates (projectHop1Grammar h L)
          (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl) ∧
      ¬ Gift.Pareto.ParetoDominates
          (hop1CostVec (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl))
          (hop1CostVec (projectHop1Grammar h L))) :=
  ⟨universal_hop1_global_pareto, mdl_grammar_program_tradeoff,
   giftHop1_dominates_any_suboptimal_feasible, hop1_feasible_universe_crosslink⟩

end Gift.Hop1
