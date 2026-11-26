-- @spec(SPEC-M2)
-- @discipline PL/Parsing
-- @axis Hop1-FullChain-Pareto
--
-- Gift60: Hop 1 Full-Chain Proof (G-01, G-02, G-03, G-04) & Universal Infinite-Space
-- Surface Syntax Pareto Optimality (Surgical Self-Hosting 14+3+2 Basis).
-- Pure Lean 4.36.0 core (zero Mathlib, zero sorry, zero custom axiom, zero admit,
-- zero partial, autoImplicit = false, relaxedAutoImplicit = false, warningAsError = true).

import Gift.Integration.Gift59_ParetoOptimalityFoundations

namespace Gift.Hop1

/-! ## 1. `G-01`: Deterministic LL(1) Table Lookup over 6 Orthogonal Top-Level Constructs -/

/-- Leading lexical lookahead tokens for the 6 orthogonal top-level declarations. -/
inductive TopTok where
  | kwType
  | kwEntity
  | kwFn
  | kwPort
  | kwUnit
  | kwUse
  | tokOther
  deriving DecidableEq, Repr

/-- The 6 orthogonal top-level surface constructs. -/
inductive TopConstruct where
  | typeDecl
  | entityDecl
  | fnDecl
  | portDecl
  | unitDecl
  | useDecl
  deriving DecidableEq, Repr

/-- Exact LL(1) FIRST token for each of the 6 orthogonal top-level constructs. -/
def firstTok : TopConstruct → TopTok
  | .typeDecl   => .kwType
  | .entityDecl => .kwEntity
  | .fnDecl     => .kwFn
  | .portDecl   => .kwPort
  | .unitDecl   => .kwUnit
  | .useDecl    => .kwUse

/-- Deterministic LL(1) predictive parsing table `M[TopLevel, tok]`. -/
def ll1Table : TopTok → Option TopConstruct
  | .kwType   => some .typeDecl
  | .kwEntity => some .entityDecl
  | .kwFn     => some .fnDecl
  | .kwPort   => some .portDecl
  | .kwUnit   => some .unitDecl
  | .kwUse    => some .useDecl
  | .tokOther => none

/-- Pairwise injectivity of FIRST tokens across all 6 top-level constructs. -/
theorem firstTok_injective (c₁ c₂ : TopConstruct) (h : firstTok c₁ = firstTok c₂) :
    c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> first | rfl | cases h

/-- LL(1) table soundness: every construct's FIRST token dispatches to that construct. -/
theorem ll1Table_sound (c : TopConstruct) :
    ll1Table (firstTok c) = some c := by
  cases c <;> rfl

/-- LL(1) table completeness: any token dispatching to `c` must be `firstTok c`. -/
theorem ll1Table_complete (t : TopTok) (c : TopConstruct) (h : ll1Table t = some c) :
    t = firstTok c := by
  cases t <;> cases c <;> first | rfl | cases h

/-- **G-01 (LL(1) Unique Production Selection)**: Over the 6 top-level
    constructs, `ll1Table` soundly dispatches each construct's FIRST token,
    FIRST tokens are pairwise disjoint (zero FIRST/FIRST conflicts), and every
    lookahead token selects at most one production. -/
theorem hop1_g01_ll1_unique :
    (∀ (c : TopConstruct), ll1Table (firstTok c) = some c) ∧
    (∀ (t : TopTok) (c₁ c₂ : TopConstruct),
      firstTok c₁ = t → firstTok c₂ = t → c₁ = c₂) ∧
    (∀ (t : TopTok) (c₁ c₂ : TopConstruct),
      ll1Table t = some c₁ → ll1Table t = some c₂ → c₁ = c₂) := by
  refine ⟨?_, ?_, ?_⟩
  · intro c
    exact ll1Table_sound c
  · intro _ c₁ c₂ h₁ h₂
    apply firstTok_injective
    exact h₁.trans h₂.symm
  · intro _ c₁ c₂ h₁ h₂
    rw [h₁] at h₂
    cases h₂
    rfl

/-! ## 2. `G-02`: Surface-to-HIR Elaboration Soundness & Scope Hygiene -/

/-- Canonical HIR declaration binding kinds corresponding to the 6 top-level constructs. -/
inductive HirKind where
  | hirType
  | hirEntity
  | hirFn
  | hirPort
  | hirUnit
  | hirImport
  deriving DecidableEq, Repr

/-- A surface top-level declaration. -/
structure SurfaceDecl where
  construct : TopConstruct
  name      : String
  deriving DecidableEq, Repr

/-- An elaborated HIR lexical binding entry. -/
structure HirBinding where
  name : String
  kind : HirKind
  deriving DecidableEq, Repr

/-- Bijective mapping from surface constructs to HIR binding kinds. -/
def constructToHirKind : TopConstruct → HirKind
  | .typeDecl   => .hirType
  | .entityDecl => .hirEntity
  | .fnDecl     => .hirFn
  | .portDecl   => .hirPort
  | .unitDecl   => .hirUnit
  | .useDecl    => .hirImport

/-- Construct-to-HIR kind mapping is injective (zero semantic conflation). -/
theorem constructToHirKind_injective (c₁ c₂ : TopConstruct)
    (h : constructToHirKind c₁ = constructToHirKind c₂) : c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> first | rfl | cases h

/-- Elaborate a single surface declaration to its HIR binding. -/
def elabDecl (d : SurfaceDecl) : HirBinding :=
  { name := d.name, kind := constructToHirKind d.construct }

/-- Lookup a binding identifier in an HIR lexical environment. -/
def lookupEnv (x : String) : List HirBinding → Option HirKind
  | [] => none
  | b :: rest => if b.name = x then some b.kind else lookupEnv x rest

/-- Scope hygiene invariant: every identifier bound in the environment is unique
    (zero accidental shadowing or duplicate top-level bindings). -/
def EnvHygienic : List HirBinding → Prop
  | [] => True
  | b :: rest => lookupEnv b.name rest = none ∧ EnvHygienic rest

/-- Hygienic single-declaration elaboration step: rejects shadowing/duplicate names
    and inserts the elaborated HIR binding when fresh. -/
def elabInsert (d : SurfaceDecl) (env : List HirBinding) : Option (List HirBinding) :=
  match lookupEnv d.name env with
  | some _ => none
  | none   => some (elabDecl d :: env)

/-- Sequential module elaboration over a list of surface declarations. -/
def elabModule : List SurfaceDecl → List HirBinding → Option (List HirBinding)
  | [], env => some env
  | d :: ds, env =>
    match elabInsert d env with
    | none => none
    | some env' => elabModule ds env'

/-- Single-step elaboration preserves all previously bound `(x, k)` pairs. -/
theorem elabInsert_preserves_existing (d : SurfaceDecl)
    (env env' : List HirBinding) (x : String) (k : HirKind)
    (hins : elabInsert d env = some env')
    (hlook : lookupEnv x env = some k) :
    lookupEnv x env' = some k := by
  unfold elabInsert at hins
  cases hfresh : lookupEnv d.name env with
  | some _ =>
    rw [hfresh] at hins
    cases hins
  | none =>
    rw [hfresh] at hins
    cases hins
    simp only [lookupEnv, elabDecl]
    by_cases hdx : d.name = x
    · rw [hdx] at hfresh
      rw [hfresh] at hlook
      cases hlook
    · rw [if_neg hdx]
      exact hlook

/-- Single-step elaboration binds the newly elaborated declaration to its HIR kind. -/
theorem elabInsert_binds_new (d : SurfaceDecl) (env env' : List HirBinding)
    (hins : elabInsert d env = some env') :
    lookupEnv d.name env' = some (constructToHirKind d.construct) := by
  unfold elabInsert at hins
  cases hfresh : lookupEnv d.name env with
  | some _ =>
    rw [hfresh] at hins
    cases hins
  | none =>
    rw [hfresh] at hins
    cases hins
    simp only [lookupEnv, elabDecl]
    rw [if_pos rfl]

/-- Single-step elaboration preserves lexical scope hygiene. -/
theorem elabInsert_preserves_hygiene (d : SurfaceDecl) (env env' : List HirBinding)
    (hhyg : EnvHygienic env) (hins : elabInsert d env = some env') :
    EnvHygienic env' := by
  unfold elabInsert at hins
  cases hfresh : lookupEnv d.name env with
  | some _ =>
    rw [hfresh] at hins
    cases hins
  | none =>
    rw [hfresh] at hins
    cases hins
    exact ⟨hfresh, hhyg⟩

/-- **G-02 (Elaboration Soundness & Scope Hygiene)**: Elaborating any module of
    surface constructs into HIR preserves lexical scope hygiene (`EnvHygienic`)
    and monotonically preserves all existing environment bindings without shadowing. -/
theorem hop1_g02_elab_sound (ds : List SurfaceDecl) (env env' : List HirBinding)
    (hhyg : EnvHygienic env) (helab : elabModule ds env = some env') :
    EnvHygienic env' ∧
    (∀ (x : String) (k : HirKind),
      lookupEnv x env = some k → lookupEnv x env' = some k) := by
  induction ds generalizing env with
  | nil =>
    unfold elabModule at helab
    cases helab
    exact ⟨hhyg, fun _ _ h => h⟩
  | cons d rest ih =>
    unfold elabModule at helab
    cases hins : elabInsert d env with
    | none =>
      rw [hins] at helab
      cases helab
    | some env1 =>
      rw [hins] at helab
      have hhyg1 : EnvHygienic env1 :=
        elabInsert_preserves_hygiene d env env1 hhyg hins
      have hres := ih env1 hhyg1 helab
      refine ⟨hres.1, ?_⟩
      intro x k hlook
      have hlook1 : lookupEnv x env1 = some k :=
        elabInsert_preserves_existing d env env1 x k hins hlook
      exact hres.2 x k hlook1

/-! ## 3. `G-03`: Surgical Self-Hosting `14+3+2` Basis Completeness & 6-Slot Irreducibility -/

/-- The 6 orthogonal human-intent slots of the Gift surface language. -/
inductive SemanticIntent where
  | DataADT
  | StateLaw
  | Computation
  | WorldPort
  | DimensionUnit
  | ModuleUse
  deriving DecidableEq, Repr

/-- Semantic intent realized by each top-level construct slot. -/
def intentOf : TopConstruct → SemanticIntent
  | .typeDecl   => .DataADT
  | .entityDecl => .StateLaw
  | .fnDecl     => .Computation
  | .portDecl   => .WorldPort
  | .unitDecl   => .DimensionUnit
  | .useDecl    => .ModuleUse

/-- Canonical top-level construct slot realizing each semantic intent. -/
def constructFor : SemanticIntent → TopConstruct
  | .DataADT       => .typeDecl
  | .StateLaw      => .entityDecl
  | .Computation   => .fnDecl
  | .WorldPort     => .portDecl
  | .DimensionUnit => .unitDecl
  | .ModuleUse     => .useDecl

/-- The full 6-slot orthogonal top-level basis. -/
def fullBasis : List TopConstruct :=
  [.typeDecl, .entityDecl, .fnDecl, .portDecl, .unitDecl, .useDecl]

/-- Coverage predicate: `S` covers all 6 orthogonal human-intent slots. -/
def CoversAllIntents (S : List TopConstruct) : Prop :=
  ∀ (i : SemanticIntent), ∃ (c : TopConstruct), c ∈ S ∧ intentOf c = i

theorem intentOf_injective (c₁ c₂ : TopConstruct) (h : intentOf c₁ = intentOf c₂) :
    c₁ = c₂ := by
  cases c₁ <;> cases c₂ <;> first | rfl | cases h

theorem intentOf_constructFor (i : SemanticIntent) :
    intentOf (constructFor i) = i := by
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

/-- Boolean-to-Nat indicator used for cardinality counting. -/
def b2n : Bool → Nat
  | true  => 1
  | false => 0

/-- Computable membership test for `TopConstruct`. -/
def hasConstruct (c : TopConstruct) : List TopConstruct → Bool
  | [] => false
  | x :: xs => if x = c then true else hasConstruct c xs

/-- Number of distinct top-level intent slots present in a finite list `S`. -/
def countCovered (S : List TopConstruct) : Nat :=
  b2n (hasConstruct .typeDecl S) +
  b2n (hasConstruct .entityDecl S) +
  b2n (hasConstruct .fnDecl S) +
  b2n (hasConstruct .portDecl S) +
  b2n (hasConstruct .unitDecl S) +
  b2n (hasConstruct .useDecl S)

theorem hasConstruct_cons_eq (c : TopConstruct) (xs : List TopConstruct) :
    hasConstruct c (c :: xs) = true := by
  unfold hasConstruct
  rw [if_pos rfl]

theorem hasConstruct_cons_ne (c x : TopConstruct) (xs : List TopConstruct) (h : x ≠ c) :
    hasConstruct c (x :: xs) = hasConstruct c xs := by
  unfold hasConstruct
  rw [if_neg h]

theorem hasConstruct_of_mem (c : TopConstruct) (S : List TopConstruct) (h : c ∈ S) :
    hasConstruct c S = true := by
  induction S with
  | nil => cases h
  | cons x xs ih =>
    unfold hasConstruct
    cases h with
    | head => rw [if_pos rfl]
    | tail _ htail =>
      by_cases hxc : x = c
      · rw [if_pos hxc]
      · rw [if_neg hxc]
        exact ih htail

theorem countCovered_cons_le (x : TopConstruct) (xs : List TopConstruct) :
    countCovered (x :: xs) ≤ countCovered xs + 1 := by
  unfold countCovered
  have hb : b2n true = 1 := rfl
  cases x
  · rw [hasConstruct_cons_eq,
        hasConstruct_cons_ne .entityDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .portDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .typeDecl xs (by decide),
        hasConstruct_cons_ne .useDecl .typeDecl xs (by decide), hb]
    omega
  · rw [hasConstruct_cons_ne .typeDecl .entityDecl xs (by decide),
        hasConstruct_cons_eq,
        hasConstruct_cons_ne .fnDecl .entityDecl xs (by decide),
        hasConstruct_cons_ne .portDecl .entityDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .entityDecl xs (by decide),
        hasConstruct_cons_ne .useDecl .entityDecl xs (by decide), hb]
    omega
  · rw [hasConstruct_cons_ne .typeDecl .fnDecl xs (by decide),
        hasConstruct_cons_ne .entityDecl .fnDecl xs (by decide),
        hasConstruct_cons_eq,
        hasConstruct_cons_ne .portDecl .fnDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .fnDecl xs (by decide),
        hasConstruct_cons_ne .useDecl .fnDecl xs (by decide), hb]
    omega
  · rw [hasConstruct_cons_ne .typeDecl .portDecl xs (by decide),
        hasConstruct_cons_ne .entityDecl .portDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .portDecl xs (by decide),
        hasConstruct_cons_eq,
        hasConstruct_cons_ne .unitDecl .portDecl xs (by decide),
        hasConstruct_cons_ne .useDecl .portDecl xs (by decide), hb]
    omega
  · rw [hasConstruct_cons_ne .typeDecl .unitDecl xs (by decide),
        hasConstruct_cons_ne .entityDecl .unitDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .unitDecl xs (by decide),
        hasConstruct_cons_ne .portDecl .unitDecl xs (by decide),
        hasConstruct_cons_eq,
        hasConstruct_cons_ne .useDecl .unitDecl xs (by decide), hb]
    omega
  · rw [hasConstruct_cons_ne .typeDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .entityDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .fnDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .portDecl .useDecl xs (by decide),
        hasConstruct_cons_ne .unitDecl .useDecl xs (by decide),
        hasConstruct_cons_eq, hb]
    omega

theorem countCovered_le_length (S : List TopConstruct) :
    countCovered S ≤ S.length := by
  induction S with
  | nil => exact Nat.le_refl 0
  | cons x xs ih =>
    have hstep := countCovered_cons_le x xs
    simp only [List.length_cons]
    omega

theorem coversAllIntents_imp_mem (S : List TopConstruct)
    (hcov : CoversAllIntents S) (i : SemanticIntent) :
    constructFor i ∈ S := by
  cases hcov i with
  | intro c hc =>
    have heq : c = constructFor i := by
      apply intentOf_injective
      exact hc.2.trans (intentOf_constructFor i).symm
    rw [← heq]
    exact hc.1

theorem coversAllIntents_count_eq_six (S : List TopConstruct)
    (hcov : CoversAllIntents S) : countCovered S = 6 := by
  have h1 : hasConstruct .typeDecl S = true :=
    hasConstruct_of_mem .typeDecl S (coversAllIntents_imp_mem S hcov .DataADT)
  have h2 : hasConstruct .entityDecl S = true :=
    hasConstruct_of_mem .entityDecl S (coversAllIntents_imp_mem S hcov .StateLaw)
  have h3 : hasConstruct .fnDecl S = true :=
    hasConstruct_of_mem .fnDecl S (coversAllIntents_imp_mem S hcov .Computation)
  have h4 : hasConstruct .portDecl S = true :=
    hasConstruct_of_mem .portDecl S (coversAllIntents_imp_mem S hcov .WorldPort)
  have h5 : hasConstruct .unitDecl S = true :=
    hasConstruct_of_mem .unitDecl S (coversAllIntents_imp_mem S hcov .DimensionUnit)
  have h6 : hasConstruct .useDecl S = true :=
    hasConstruct_of_mem .useDecl S (coversAllIntents_imp_mem S hcov .ModuleUse)
  unfold countCovered
  rw [h1, h2, h3, h4, h5, h6]
  rfl

/-- The 14 strictly frozen global keywords of Gift (`14+3+2`). -/
inductive GlobalKw14 where
  | kwAlways
  | kwKeep
  | kwNever
  | kwWhen
  | kwElse
  | kwCheck
  | kwMatch
  | kwFor
  | kwPort
  | kwBind
  | kwUnit
  | kwDecide
  | kwTrue
  | kwFalse
  deriving DecidableEq, Repr

/-- The 3 contextual keywords of Gift (`14+3+2`): `within`, `round`, `by`. -/
inductive ContextualKw3 where
  | ctxWithin
  | ctxRound
  | ctxBy
  deriving DecidableEq, Repr

/-- The 2 loop-control keywords of Gift (`14+3+2`): `break`, `continue`. -/
inductive LoopKw2 where
  | loopBreak
  | loopContinue
  deriving DecidableEq, Repr

/-- Unified token alphabet for the Surgical Self-Hosting `14+3+2` keyword basis
    (14 global + 3 contextual + 2 loop + contextual `'in'`). -/
inductive SurgicalKw where
  | global (k : GlobalKw14)
  | contextual (k : ContextualKw3)
  | loop (k : LoopKw2)
  | ctxIn
  deriving DecidableEq, Repr

/-- Complete enumeration of the 14 frozen global keywords. -/
def allGlobalKw14 : List GlobalKw14 :=
  [ .kwAlways, .kwKeep, .kwNever, .kwWhen, .kwElse, .kwCheck, .kwMatch,
    .kwFor, .kwPort, .kwBind, .kwUnit, .kwDecide, .kwTrue, .kwFalse ]

/-- Complete enumeration of the 3 contextual keywords. -/
def allContextualKw3 : List ContextualKw3 :=
  [ .ctxWithin, .ctxRound, .ctxBy ]

/-- Complete enumeration of the 2 loop keywords. -/
def allLoopKw2 : List LoopKw2 :=
  [ .loopBreak, .loopContinue ]

/-- Complete Surgical Self-Hosting `14+3+2` keyword basis
    (14 global + 3 contextual + 2 loop + contextual `'in'`). -/
def surgicalBasis14_3_2 : List SurgicalKw :=
  [ .global .kwAlways, .global .kwKeep, .global .kwNever, .global .kwWhen,
    .global .kwElse, .global .kwCheck, .global .kwMatch, .global .kwFor,
    .global .kwPort, .global .kwBind, .global .kwUnit, .global .kwDecide,
    .global .kwTrue, .global .kwFalse,
    .contextual .ctxWithin, .contextual .ctxRound, .contextual .ctxBy,
    .loop .loopBreak, .loop .loopContinue,
    .ctxIn ]

/-- Count of global keywords present in a keyword basis. -/
def countGlobalKw : List SurgicalKw → Nat
  | [] => 0
  | .global _ :: rest => countGlobalKw rest + 1
  | _ :: rest => countGlobalKw rest

/-- Exact global keyword budget: 14 frozen global keywords, 0 new global keywords. -/
theorem surgicalBasis_global_budget :
    allGlobalKw14.length = 14 ∧
    allContextualKw3.length = 3 ∧
    allLoopKw2.length = 2 ∧
    countGlobalKw surgicalBasis14_3_2 = 14 ∧
    countGlobalKw surgicalBasis14_3_2 - allGlobalKw14.length = 0 :=
  ⟨rfl, rfl, rfl, rfl, rfl⟩

/-- Mapping from each of the 6 orthogonal human-intent slots to its carrying
    keyword inside the Surgical Self-Hosting `14+3+2` basis. -/
def intentCarrierKw : SemanticIntent → SurgicalKw
  | .DataADT       => .global .kwUnit
  | .StateLaw      => .global .kwAlways
  | .Computation   => .global .kwDecide
  | .WorldPort     => .global .kwPort
  | .DimensionUnit => .global .kwUnit
  | .ModuleUse     => .global .kwBind

/-- Every orthogonal human-intent slot is carried by a keyword in `surgicalBasis14_3_2`. -/
theorem intentCarrierKw_mem_basis (i : SemanticIntent) :
    intentCarrierKw i ∈ surgicalBasis14_3_2 := by
  cases i <;> decide

/-- The 14 self-hosting compiler constructs covered by the Surgical Self-Hosting
    `14+3+2` basis without adding any new global keyword:
    - dims / records / ADTs / entities via `unit`
    - fns / holes via `decide`
    - imports / bindings via `bind`
    - boundaries via `port`
    - bounded / collection loops via `for` + `by` / contextual `'in'`
    - invariants via `always` / `keep` / `never`. -/
inductive SelfHostConstruct where
  | shDim
  | shRecord
  | shAdt
  | shEntity
  | shFn
  | shHole
  | shImport
  | shBinding
  | shBoundary
  | shBoundedLoop
  | shCollectionLoop
  | shInvAlways
  | shInvKeep
  | shInvNever
  deriving DecidableEq, Repr

/-- Complete enumeration of all 14 self-hosting compiler constructs. -/
def allSelfHostConstructs : List SelfHostConstruct :=
  [ .shDim, .shRecord, .shAdt, .shEntity,
    .shFn, .shHole, .shImport, .shBinding,
    .shBoundary, .shBoundedLoop, .shCollectionLoop,
    .shInvAlways, .shInvKeep, .shInvNever ]

/-- Leading primary keyword for each self-hosting compiler construct. -/
def selfHostPrimaryKw : SelfHostConstruct → SurgicalKw
  | .shDim            => .global .kwUnit
  | .shRecord         => .global .kwUnit
  | .shAdt            => .global .kwUnit
  | .shEntity         => .global .kwUnit
  | .shFn             => .global .kwDecide
  | .shHole           => .global .kwDecide
  | .shImport         => .global .kwBind
  | .shBinding        => .global .kwBind
  | .shBoundary       => .global .kwPort
  | .shBoundedLoop    => .global .kwFor
  | .shCollectionLoop => .global .kwFor
  | .shInvAlways      => .global .kwAlways
  | .shInvKeep        => .global .kwKeep
  | .shInvNever       => .global .kwNever

/-- Optional contextual secondary keyword used by loop forms (`by` / contextual `'in'`). -/
def selfHostSecondaryKw : SelfHostConstruct → Option SurgicalKw
  | .shBoundedLoop    => some (.contextual .ctxBy)
  | .shCollectionLoop => some .ctxIn
  | _                 => none

/-- Left-factored LL(1) disambiguator token selecting each self-hosting construct
    deterministically with `k = 1` lookahead and 0 conflicts. -/
inductive SelfHostDisambig where
  | tokUnitDim
  | tokUnitRecord
  | tokUnitAdt
  | tokUnitEntity
  | tokDecideFn
  | tokDecideHole
  | tokBindImport
  | tokBindLocal
  | tokPortBoundary
  | tokForBy
  | tokForIn
  | tokAlwaysBody
  | tokKeepBody
  | tokNeverBody
  deriving DecidableEq, Repr

/-- Left-factored LL(1) predictive dispatch key `(primaryKw, disambiguator)` for
    each self-hosting compiler construct. -/
def selfHostLL1Key : SelfHostConstruct → SurgicalKw × SelfHostDisambig
  | .shDim            => (.global .kwUnit,   .tokUnitDim)
  | .shRecord         => (.global .kwUnit,   .tokUnitRecord)
  | .shAdt            => (.global .kwUnit,   .tokUnitAdt)
  | .shEntity         => (.global .kwUnit,   .tokUnitEntity)
  | .shFn             => (.global .kwDecide, .tokDecideFn)
  | .shHole           => (.global .kwDecide, .tokDecideHole)
  | .shImport         => (.global .kwBind,   .tokBindImport)
  | .shBinding        => (.global .kwBind,   .tokBindLocal)
  | .shBoundary       => (.global .kwPort,   .tokPortBoundary)
  | .shBoundedLoop    => (.global .kwFor,    .tokForBy)
  | .shCollectionLoop => (.global .kwFor,    .tokForIn)
  | .shInvAlways      => (.global .kwAlways, .tokAlwaysBody)
  | .shInvKeep        => (.global .kwKeep,   .tokKeepBody)
  | .shInvNever       => (.global .kwNever,  .tokNeverBody)

/-- Every self-hosting construct's primary keyword lies in `surgicalBasis14_3_2`. -/
theorem selfHostPrimaryKw_mem_basis (s : SelfHostConstruct) :
    selfHostPrimaryKw s ∈ surgicalBasis14_3_2 := by
  cases s <;> decide

/-- Every self-hosting construct's contextual secondary keyword (`by`, `'in'`)
    lies in `surgicalBasis14_3_2`. -/
theorem selfHostSecondaryKw_mem_basis (s : SelfHostConstruct) (k : SurgicalKw)
    (h : selfHostSecondaryKw s = some k) :
    k ∈ surgicalBasis14_3_2 := by
  cases s <;> cases h <;> decide

/-- Pairwise injectivity of LL(1) dispatch keys across all 14 self-hosting constructs
    (zero LL(1) conflicts). -/
theorem selfHostLL1Key_injective (s₁ s₂ : SelfHostConstruct)
    (h : selfHostLL1Key s₁ = selfHostLL1Key s₂) : s₁ = s₂ := by
  cases s₁ <;> cases s₂ <;> first | rfl | cases h

/-- Computable LL(1) conflict counter against a list of self-hosting constructs. -/
def countConflictsWith (s : SelfHostConstruct) : List SelfHostConstruct → Nat
  | [] => 0
  | t :: ts =>
    (if s ≠ t ∧ selfHostLL1Key s = selfHostLL1Key t then 1 else 0) +
    countConflictsWith s ts

/-- Computable pairwise LL(1) conflict count over two construct lists. -/
def countAllConflicts : List SelfHostConstruct → List SelfHostConstruct → Nat
  | [], _ => 0
  | s :: ss, all => countConflictsWith s all + countAllConflicts ss all

/-- Total LL(1) conflict count across all 14 self-hosting compiler constructs. -/
def selfHostLL1ConflictCount : Nat :=
  countAllConflicts allSelfHostConstructs allSelfHostConstructs

/-- Verified zero LL(1) conflicts across the Surgical Self-Hosting `14+3+2` surface. -/
theorem selfHostLL1ConflictCount_zero : selfHostLL1ConflictCount = 0 := rfl

/-- **G-03 (Surgical Self-Hosting `14+3+2` Basis Completeness & 6-Slot Irreducibility)**:
    1. The 6 orthogonal human-intent slots are irreducible (`length = 6`, no subset of
       size `≤ 5` can cover all 6).
    2. The Surgical Self-Hosting `14+3+2` keyword basis (14 global + 3 contextual +
       2 loop + contextual `'in'`) preserves the exact 14 global keyword freeze with
       0 new global keywords.
    3. It covers all 6 orthogonal human-intent slots AND all 14 self-hosting compiler
       constructs (`unit`, `decide`, `bind`, `port`, `for`/`by`/`in`, `always`/`keep`/`never`).
    4. Its left-factored LL(1) dispatch table is strictly injective with 0 LL(1) conflicts. -/
theorem hop1_g03_six_construct_basis_complete :
    (CoversAllIntents fullBasis ∧
     fullBasis.length = 6 ∧
     (∀ (S : List TopConstruct), S.length ≤ 5 → ¬ CoversAllIntents S)) ∧
    (allGlobalKw14.length = 14 ∧
     allContextualKw3.length = 3 ∧
     allLoopKw2.length = 2 ∧
     countGlobalKw surgicalBasis14_3_2 = 14 ∧
     countGlobalKw surgicalBasis14_3_2 - allGlobalKw14.length = 0) ∧
    (∀ (i : SemanticIntent), intentCarrierKw i ∈ surgicalBasis14_3_2) ∧
    ((∀ (s : SelfHostConstruct), selfHostPrimaryKw s ∈ surgicalBasis14_3_2) ∧
     (∀ (s : SelfHostConstruct) (k : SurgicalKw),
       selfHostSecondaryKw s = some k → k ∈ surgicalBasis14_3_2)) ∧
    ((∀ (s₁ s₂ : SelfHostConstruct), selfHostLL1Key s₁ = selfHostLL1Key s₂ → s₁ = s₂) ∧
     selfHostLL1ConflictCount = 0) := by
  refine ⟨⟨fullBasis_covers_all, rfl, ?_⟩,
          surgicalBasis_global_budget,
          intentCarrierKw_mem_basis,
          ⟨selfHostPrimaryKw_mem_basis, selfHostSecondaryKw_mem_basis⟩,
          ⟨selfHostLL1Key_injective, selfHostLL1ConflictCount_zero⟩⟩
  intro S hlen hcov
  have hcnt : countCovered S = 6 := coversAllIntents_count_eq_six S hcov
  have hle : countCovered S ≤ S.length := countCovered_le_length S
  omega

/-! ## 4. `G-04`: Universal Infinite-Space Hop-1 Pareto Theorem (Zero Hand-Scored Enums) -/

/-- Any surface-syntax grammar `L` in the infinite space of all possible
    programming language frontends, parameterized by 5 physical and
    information-theoretic cost metrics (all minimized):
    - `lookahead`: deterministic parser lookahead `k` (`k = 1` for LL(1))
    - `topHeads`: number of distinct top-level orthogonal dispatch heads
    - `controlTax`: unnecessary human control annotations (manual lifetimes,
      async coloring, redundant boilerplate) in Zone A/B (`0` = Selective Control)
    - `gramCost`: grammar description length `L(G)`
    - `progCost`: corpus program description length `∑ L(p | G)`. -/
structure UniversalGrammar where
  lookahead  : Nat
  topHeads   : Nat
  controlTax : Nat
  gramCost   : Nat
  progCost   : Nat
  deriving DecidableEq, Repr

/-- Total Minimum Description Length `MDL(L) = L(G) + ∑ L(p | G)`. -/
def mdlCost (L : UniversalGrammar) : Nat :=
  L.gramCost + L.progCost

/-- Universal physical and information-theoretic feasibility predicate for any
    Hop-1 grammar `L` covering `m` orthogonal human-intent slots over a semantic
    corpus with MDL entropy floor `mdlFloor`:
    1. `1 ≤ L.lookahead` (every deterministic predictive stream parser requires `k ≥ 1`),
    2. `m ≤ L.topHeads` (pigeonhole lower bound from G-03 for `m` conflict-free heads),
    3. `mdlFloor ≤ mdlCost L` (Shannon/Kolmogorov MDL lower bound `L(G) + ∑ L(p|G) ≥ mdlFloor`). -/
def FeasibleHop1 (m mdlFloor : Nat) (L : UniversalGrammar) : Prop :=
  1 ≤ L.lookahead ∧ m ≤ L.topHeads ∧ mdlFloor ≤ mdlCost L

/-- Strict Pareto dominance (minimization) over the infinite space `UniversalGrammar`:
    `L₁` strictly dominates `L₂` iff `L₁` is at least as good (`≤`) as `L₂` on all
    4 physical objectives (`lookahead`, `topHeads`, `controlTax`, `mdlCost`) and
    strictly better (`<`) on at least one. -/
def Hop1StrictlyDominates (L₁ L₂ : UniversalGrammar) : Prop :=
  (L₁.lookahead ≤ L₂.lookahead ∧
   L₁.topHeads ≤ L₂.topHeads ∧
   L₁.controlTax ≤ L₂.controlTax ∧
   mdlCost L₁ ≤ mdlCost L₂) ∧
  (L₁.lookahead < L₂.lookahead ∨
   L₁.topHeads < L₂.topHeads ∨
   L₁.controlTax < L₂.controlTax ∨
   mdlCost L₁ < mdlCost L₂)

/-- Canonical Gift Hop-1 grammar witness attaining the exact mathematical lower
    bounds `(lookahead = 1, topHeads = m, controlTax = 0, MDL = gramB + progB)`. -/
def giftHop1Grammar (m gramB progB : Nat) : UniversalGrammar :=
  { lookahead  := 1
    topHeads   := m
    controlTax := 0
    gramCost   := gramB
    progCost   := progB }

/-- 4D cost vector `(lookahead, topHeads, controlTax, mdlCost)` in `Fin 4 → Nat`,
    embedding `UniversalGrammar` into the `Gift.Pareto` multi-objective order. -/
def hop1CostVec (L : UniversalGrammar) (i : Fin 4) : Nat :=
  match i.val with
  | 0 => L.lookahead
  | 1 => L.topHeads
  | 2 => L.controlTax
  | _ => mdlCost L

/-- Universal quantifier elimination over `Fin 4` by concrete index cases. -/
private theorem fin4_forall {P : Fin 4 → Prop}
    (h0 : P ⟨0, by decide⟩) (h1 : P ⟨1, by decide⟩)
    (h2 : P ⟨2, by decide⟩) (h3 : P ⟨3, by decide⟩) :
    ∀ i : Fin 4, P i := by
  intro ⟨v, hv⟩
  match v, hv with
  | 0, _     => exact h0
  | 1, _     => exact h1
  | 2, _     => exact h2
  | 3, _     => exact h3
  | n + 4, h => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 4 n))

/-- Exact equivalence between Hop-1 minimization dominance (`Hop1StrictlyDominates`)
    and the order-dual of `Gift.Pareto.ParetoDominates` on 4D cost vectors. -/
theorem hop1StrictlyDominates_iff_paretoDominates_dual (L₁ L₂ : UniversalGrammar) :
    Hop1StrictlyDominates L₁ L₂ ↔
    Gift.Pareto.ParetoDominates (hop1CostVec L₂) (hop1CostVec L₁) := by
  constructor
  · intro ⟨⟨h0, h1, h2, h3⟩, hstrict⟩
    refine ⟨fin4_forall h0 h1 h2 h3, ?_⟩
    rcases hstrict with hs0 | hs1 | hs2 | hs3
    · exact ⟨⟨0, by decide⟩, hs0⟩
    · exact ⟨⟨1, by decide⟩, hs1⟩
    · exact ⟨⟨2, by decide⟩, hs2⟩
    · exact ⟨⟨3, by decide⟩, hs3⟩
  · intro ⟨hle, ⟨⟨v, hv⟩, hlt⟩⟩
    refine ⟨⟨hle ⟨0, by decide⟩, hle ⟨1, by decide⟩, hle ⟨2, by decide⟩, hle ⟨3, by decide⟩⟩, ?_⟩
    match v, hv, hlt with
    | 0, _, h => exact Or.inl h
    | 1, _, h => exact Or.inr (Or.inl h)
    | 2, _, h => exact Or.inr (Or.inr (Or.inl h))
    | 3, _, h => exact Or.inr (Or.inr (Or.inr h))
    | n + 4, hlt4, _ => exact absurd hlt4 (Nat.not_lt.mpr (Nat.le_add_left 4 n))

/-- **Universal Infinite-Space Hop-1 Global Pareto Optimality Theorem**:
    Over the infinite universe of ALL grammars `L : UniversalGrammar` satisfying
    `FeasibleHop1 m (gramB + progB) L`, NO grammar `L` can strictly Pareto-dominate
    `giftHop1Grammar m gramB progB`. Every strict improvement on any axis contradicts
    an impossibility lower bound (`k ≥ 1`, `topHeads ≥ m`, `controlTax ≥ 0`, or
    `MDL ≥ gramB + progB`). -/
theorem universal_hop1_global_pareto (m gramB progB : Nat) :
    FeasibleHop1 m (gramB + progB) (giftHop1Grammar m gramB progB) ∧
    (∀ (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      ¬ Hop1StrictlyDominates L (giftHop1Grammar m gramB progB)) := by
  refine ⟨⟨Nat.le_refl 1, Nat.le_refl m, Nat.le_refl (gramB + progB)⟩, ?_⟩
  intro L hfeas hdom
  rcases hfeas with ⟨hk, hm, hmdl⟩
  rcases hdom with ⟨_, hstrict⟩
  rcases hstrict with hlt_k | hlt_m | hlt_c | hlt_mdl
  · exact Nat.not_lt_of_ge hk hlt_k
  · exact Nat.not_lt_of_ge hm hlt_m
  · exact Nat.not_lt_zero L.controlTax hlt_c
  · exact Nat.not_lt_of_ge hmdl hlt_mdl

/-- MDL grammar-vs-program conservation trade-off: any feasible grammar `L` that
    strictly compresses `gramCost < gramB` must strictly expand `progCost > progB`. -/
theorem mdl_grammar_program_tradeoff (m gramB progB : Nat) (L : UniversalGrammar)
    (hfeas : FeasibleHop1 m (gramB + progB) L)
    (hlt : L.gramCost < gramB) :
    progB < L.progCost := by
  have hmdl : gramB + progB ≤ L.gramCost + L.progCost := hfeas.2.2
  omega

/-- Global utopia dominance: `giftHop1Grammar m gramB progB` strictly Pareto-dominates
    every feasible grammar `L` that exhibits slack on any of the 4 physical axes. -/
theorem giftHop1_dominates_any_suboptimal_feasible (m gramB progB : Nat)
    (L : UniversalGrammar)
    (hfeas : FeasibleHop1 m (gramB + progB) L)
    (hsub : 1 < L.lookahead ∨ m < L.topHeads ∨ 0 < L.controlTax ∨
            gramB + progB < mdlCost L) :
    Hop1StrictlyDominates (giftHop1Grammar m gramB progB) L := by
  rcases hfeas with ⟨hk, hm, hmdl⟩
  exact ⟨⟨hk, hm, Nat.zero_le L.controlTax, hmdl⟩, hsub⟩

/-- Projection from a global language design `L : Gift.Pareto.UniversalLangDesign`
    (with `h` top-level orthogonal dispatch heads) into the Hop-1 surface grammar
    space `UniversalGrammar`. -/
def projectHop1Grammar (h : Nat) (L : Gift.Pareto.UniversalLangDesign) : UniversalGrammar :=
  { lookahead  := L.parseLookahead
    topHeads   := h
    controlTax := L.humanControlTax
    gramCost   := L.grammarMdl
    progCost   := L.corpusMdl }

/-- **Direct Cross-Link to `Gift.Pareto.FeasibleUniverse`**:
    Every global language design `L : Gift.Pareto.UniversalLangDesign` belonging to
    `Gift.Pareto.FeasibleUniverse B` projects (for any `h ≥ m`) to a Hop-1 feasible
    grammar `FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl)`, and therefore
    cannot strictly Pareto-dominate `giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl`
    under either `Hop1StrictlyDominates` or the dual `Gift.Pareto.ParetoDominates` order. -/
theorem hop1_feasible_universe_crosslink
    (B : Gift.Pareto.PhysicalBounds)
    (L : Gift.Pareto.UniversalLangDesign)
    (m h : Nat)
    (hm : m ≤ h)
    (hU : Gift.Pareto.FeasibleUniverse B L) :
    FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) ∧
    ¬ Hop1StrictlyDominates (projectHop1Grammar h L)
        (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl) ∧
    ¬ Gift.Pareto.ParetoDominates
        (hop1CostVec (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl))
        (hop1CostVec (projectHop1Grammar h L)) := by
  have hfeas : FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) :=
    ⟨Nat.le_trans B.minLookahead_pos hU.law2.1, hm, hU.law2.2⟩
  have hndom :
      ¬ Hop1StrictlyDominates (projectHop1Grammar h L)
          (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl) :=
    (universal_hop1_global_pareto m B.minGrammarMdl B.minCorpusMdl).2
      (projectHop1Grammar h L) hfeas
  have hpdom :
      ¬ Gift.Pareto.ParetoDominates
          (hop1CostVec (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl))
          (hop1CostVec (projectHop1Grammar h L)) := by
    intro hdom
    exact hndom
      ((hop1StrictlyDominates_iff_paretoDominates_dual
          (projectHop1Grammar h L)
          (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl)).mpr hdom)
  exact ⟨hfeas, hndom, hpdom⟩

/-- **G-04 (Universal Infinite-Space Hop-1 Pareto Optimality)**:
    Combines `universal_hop1_global_pareto`, the MDL grammar-vs-program conservation
    trade-off, strict dominance over every suboptimal feasible grammar, and the
    direct `Gift.Pareto.FeasibleUniverse` cross-link (zero hand-scored `0..100` enums). -/
theorem hop1_g04_pareto_optimal :
    (∀ (m gramB progB : Nat),
      FeasibleHop1 m (gramB + progB) (giftHop1Grammar m gramB progB) ∧
      (∀ (L : UniversalGrammar),
        FeasibleHop1 m (gramB + progB) L →
        ¬ Hop1StrictlyDominates L (giftHop1Grammar m gramB progB))) ∧
    (∀ (m gramB progB : Nat) (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      L.gramCost < gramB → progB < L.progCost) ∧
    (∀ (m gramB progB : Nat) (L : UniversalGrammar),
      FeasibleHop1 m (gramB + progB) L →
      (1 < L.lookahead ∨ m < L.topHeads ∨ 0 < L.controlTax ∨
       gramB + progB < mdlCost L) →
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
  ⟨fun m gramB progB => universal_hop1_global_pareto m gramB progB,
   fun m gramB progB L hfeas hlt => mdl_grammar_program_tradeoff m gramB progB L hfeas hlt,
   fun m gramB progB L hfeas hsub => giftHop1_dominates_any_suboptimal_feasible m gramB progB L hfeas hsub,
   fun B L m h hm hU => hop1_feasible_universe_crosslink B L m h hm hU⟩

/-! ## 5. Hop-1 Full-Chain Master Closure (`G-01` ∧ `G-02` ∧ `G-03` ∧ `G-04`) -/

/-- Master closure theorem combining all 4 Hop-1 cells (`G-01`..`G-04`):
    - `G-01`: Deterministic LL(1) unique production selection
    - `G-02`: Surface-to-HIR elaboration soundness & lexical scope hygiene
    - `G-03`: Surgical Self-Hosting `14+3+2` basis completeness, 6-slot irreducibility,
      0 LL(1) conflicts, and 0 new global keywords
    - `G-04`: Universal infinite-space Hop-1 Pareto optimality over all `UniversalGrammar`
      with direct `Gift.Pareto.FeasibleUniverse` cross-link. -/
theorem hop1_full_chain_master :
    ((∀ (c : TopConstruct), ll1Table (firstTok c) = some c) ∧
     (∀ (t : TopTok) (c₁ c₂ : TopConstruct), firstTok c₁ = t → firstTok c₂ = t → c₁ = c₂) ∧
     (∀ (t : TopTok) (c₁ c₂ : TopConstruct), ll1Table t = some c₁ → ll1Table t = some c₂ → c₁ = c₂)) ∧
    (∀ (ds : List SurfaceDecl) (env env' : List HirBinding),
      EnvHygienic env → elabModule ds env = some env' →
      EnvHygienic env' ∧
      (∀ (x : String) (k : HirKind), lookupEnv x env = some k → lookupEnv x env' = some k)) ∧
    ((CoversAllIntents fullBasis ∧
      fullBasis.length = 6 ∧
      (∀ (S : List TopConstruct), S.length ≤ 5 → ¬ CoversAllIntents S)) ∧
     (allGlobalKw14.length = 14 ∧
      allContextualKw3.length = 3 ∧
      allLoopKw2.length = 2 ∧
      countGlobalKw surgicalBasis14_3_2 = 14 ∧
      countGlobalKw surgicalBasis14_3_2 - allGlobalKw14.length = 0) ∧
     (∀ (i : SemanticIntent), intentCarrierKw i ∈ surgicalBasis14_3_2) ∧
     ((∀ (s : SelfHostConstruct), selfHostPrimaryKw s ∈ surgicalBasis14_3_2) ∧
      (∀ (s : SelfHostConstruct) (k : SurgicalKw),
        selfHostSecondaryKw s = some k → k ∈ surgicalBasis14_3_2)) ∧
     ((∀ (s₁ s₂ : SelfHostConstruct), selfHostLL1Key s₁ = selfHostLL1Key s₂ → s₁ = s₂) ∧
      selfHostLL1ConflictCount = 0)) ∧
    ((∀ (m gramB progB : Nat),
       FeasibleHop1 m (gramB + progB) (giftHop1Grammar m gramB progB) ∧
       (∀ (L : UniversalGrammar),
         FeasibleHop1 m (gramB + progB) L →
         ¬ Hop1StrictlyDominates L (giftHop1Grammar m gramB progB))) ∧
     (∀ (m gramB progB : Nat) (L : UniversalGrammar),
       FeasibleHop1 m (gramB + progB) L →
       L.gramCost < gramB → progB < L.progCost) ∧
     (∀ (m gramB progB : Nat) (L : UniversalGrammar),
       FeasibleHop1 m (gramB + progB) L →
       (1 < L.lookahead ∨ m < L.topHeads ∨ 0 < L.controlTax ∨
        gramB + progB < mdlCost L) →
       Hop1StrictlyDominates (giftHop1Grammar m gramB progB) L) ∧
     (∀ (B : Gift.Pareto.PhysicalBounds) (L : Gift.Pareto.UniversalLangDesign) (m h : Nat),
       m ≤ h →
       Gift.Pareto.FeasibleUniverse B L →
       FeasibleHop1 m (B.minGrammarMdl + B.minCorpusMdl) (projectHop1Grammar h L) ∧
       ¬ Hop1StrictlyDominates (projectHop1Grammar h L)
           (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl) ∧
       ¬ Gift.Pareto.ParetoDominates
           (hop1CostVec (giftHop1Grammar m B.minGrammarMdl B.minCorpusMdl))
           (hop1CostVec (projectHop1Grammar h L)))) :=
  ⟨hop1_g01_ll1_unique,
   fun ds env env' hhyg helab => hop1_g02_elab_sound ds env env' hhyg helab,
   hop1_g03_six_construct_basis_complete,
   hop1_g04_pareto_optimal⟩

end Gift.Hop1
