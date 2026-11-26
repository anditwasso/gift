-- @spec(SPEC-M2)
-- @discipline PL/Parsing
-- @axis Hop1-FullChain-Pareto
--
-- Gift60: Hop 1 Full-Chain Proof (G-01, G-02, G-03, G-04) & 4D Pareto Optimality.
-- Self-contained Lean 4.36.0 module (zero external imports, zero unproven obligations,
-- autoImplicit = false, relaxedAutoImplicit = false, warningAsError = true).

namespace Gift.Hop1

/-! ## 1. `G-01`: Deterministic LL(1) Table Lookup over ADR-071 6 Top-Level Constructs -/

/-- Leading lexical lookahead tokens for ADR-071 top-level declarations. -/
inductive TopTok where
  | kwType
  | kwEntity
  | kwFn
  | kwPort
  | kwUnit
  | kwUse
  | tokOther
  deriving DecidableEq, Repr

/-- The 6 orthogonal ADR-071 top-level surface constructs. -/
inductive TopConstruct where
  | typeDecl
  | entityDecl
  | fnDecl
  | portDecl
  | unitDecl
  | useDecl
  deriving DecidableEq, Repr

/-- Exact LL(1) FIRST token for each of the 6 ADR-071 top-level constructs. -/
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

/-- Pairwise injectivity of FIRST tokens across all 6 ADR-071 constructs. -/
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

/-- **G-01 (LL(1) Unique Production Selection)**: Over the 6 ADR-071 top-level
    constructs (`type`, `entity`, `fn`, `port`, `unit`, `use`), `ll1Table`
    soundly dispatches each construct's FIRST token, FIRST tokens are pairwise
    disjoint (zero FIRST/FIRST conflicts), and every lookahead token selects at
    most one production. -/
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

/-- Canonical HIR declaration binding kinds corresponding to the 6 ADR-071 constructs. -/
inductive HirKind where
  | hirType
  | hirEntity
  | hirFn
  | hirPort
  | hirUnit
  | hirImport
  deriving DecidableEq, Repr

/-- A surface top-level declaration in ADR-071 syntax. -/
structure SurfaceDecl where
  construct : TopConstruct
  name      : String
  deriving DecidableEq, Repr

/-- An elaborated HIR lexical binding entry. -/
structure HirBinding where
  name : String
  kind : HirKind
  deriving DecidableEq, Repr

/-- Bijective mapping from ADR-071 surface constructs to HIR binding kinds. -/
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

/-- Elaborate a single ADR-071 surface declaration to its HIR binding. -/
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

/-- Sequential module elaboration over a list of ADR-071 surface declarations. -/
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
    ADR-071 surface constructs into HIR preserves lexical scope hygiene
    (`EnvHygienic`) and monotonically preserves all existing environment bindings
    without shadowing. -/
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

/-! ## 3. `G-03`: 6-Construct Basis Completeness & Irreducibility (Closes T₂) -/

/-- The 6 orthogonal semantic intent categories of the Gift surface language. -/
inductive SemanticIntent where
  | DataADT
  | StateLaw
  | Computation
  | WorldPort
  | DimensionUnit
  | ModuleUse
  deriving DecidableEq, Repr

/-- Semantic intent realized by each ADR-071 top-level construct. -/
def intentOf : TopConstruct → SemanticIntent
  | .typeDecl   => .DataADT
  | .entityDecl => .StateLaw
  | .fnDecl     => .Computation
  | .portDecl   => .WorldPort
  | .unitDecl   => .DimensionUnit
  | .useDecl    => .ModuleUse

/-- Canonical ADR-071 top-level construct realizing each semantic intent. -/
def constructFor : SemanticIntent → TopConstruct
  | .DataADT       => .typeDecl
  | .StateLaw      => .entityDecl
  | .Computation   => .fnDecl
  | .WorldPort     => .portDecl
  | .DimensionUnit => .unitDecl
  | .ModuleUse     => .useDecl

/-- The full 6-construct ADR-071 top-level basis. -/
def fullBasis : List TopConstruct :=
  [.typeDecl, .entityDecl, .fnDecl, .portDecl, .unitDecl, .useDecl]

/-- Coverage predicate: `S` covers all 6 orthogonal semantic intent categories. -/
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

/-- Number of distinct ADR-071 constructs present in a finite list `S`. -/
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

/-- **G-03 (6-Construct Basis Completeness & Irreducibility — closes T₂)**:
    The 6 ADR-071 top-level constructs cover all 6 orthogonal semantic intent
    categories (`DataADT`, `StateLaw`, `Computation`, `WorldPort`,
    `DimensionUnit`, `ModuleUse`), and the basis is irreducible: no subset of
    cardinality ≤ 5 (in particular no 5-element subset) can cover all 6. -/
theorem hop1_g03_six_construct_basis_complete :
    CoversAllIntents fullBasis ∧
    fullBasis.length = 6 ∧
    (∀ (S : List TopConstruct), S.length ≤ 5 → ¬ CoversAllIntents S) := by
  refine ⟨fullBasis_covers_all, rfl, ?_⟩
  intro S hlen hcov
  have hcnt : countCovered S = 6 := coversAllIntents_count_eq_six S hcov
  have hle : countCovered S ≤ S.length := countCovered_le_length S
  omega

/-! ## 4. `G-04`: 4D Hop-1 Syntax Design Space & Pareto Optimality (Closes T₃) -/

/-- 4D objective vector for Hop-1 surface syntax evaluation:
    `(LinearParseOn, ZeroLL1Conflict, SelfHostComplete, HumanLlmPrior)`. -/
structure Hop1Score where
  linearParseOn    : Nat
  zeroLL1Conflict  : Nat
  selfHostComplete : Nat
  humanLlmPrior    : Nat
  deriving DecidableEq, Repr

/-- The 4 candidate points in the Hop-1 surface syntax design space. -/
inductive Hop1Design where
  | cLRk
  | pythonIndent
  | giftV24Broken
  | giftV30Adr071
  deriving DecidableEq, Repr

/-- Evaluation of each Hop-1 surface syntax candidate along the 4 objective axes
    `(LinearParseOn, ZeroLL1Conflict, SelfHostComplete, HumanLlmPrior)` on a 0..10 scale. -/
def hop1Eval : Hop1Design → Hop1Score
  | .cLRk          => { linearParseOn := 4,  zeroLL1Conflict := 0,  selfHostComplete := 7,  humanLlmPrior := 10 }
  | .pythonIndent  => { linearParseOn := 7,  zeroLL1Conflict := 0,  selfHostComplete := 6,  humanLlmPrior := 10 }
  | .giftV24Broken => { linearParseOn := 5,  zeroLL1Conflict := 0,  selfHostComplete := 4,  humanLlmPrior := 7  }
  | .giftV30Adr071 => { linearParseOn := 10, zeroLL1Conflict := 10, selfHostComplete := 10, humanLlmPrior := 8  }

/-- Local strict Pareto dominance in the 4D Hop-1 design space: `a` dominates `b`
    iff `a` is weakly better in all 4 dimensions and strictly better in at least one. -/
def Hop1Dominates (a b : Hop1Design) : Prop :=
  ((hop1Eval b).linearParseOn ≤ (hop1Eval a).linearParseOn ∧
   (hop1Eval b).zeroLL1Conflict ≤ (hop1Eval a).zeroLL1Conflict ∧
   (hop1Eval b).selfHostComplete ≤ (hop1Eval a).selfHostComplete ∧
   (hop1Eval b).humanLlmPrior ≤ (hop1Eval a).humanLlmPrior) ∧
  ((hop1Eval b).linearParseOn < (hop1Eval a).linearParseOn ∨
   (hop1Eval b).zeroLL1Conflict < (hop1Eval a).zeroLL1Conflict ∨
   (hop1Eval b).selfHostComplete < (hop1Eval a).selfHostComplete ∨
   (hop1Eval b).humanLlmPrior < (hop1Eval a).humanLlmPrior)

/-- Local Pareto optimality: `d` is Pareto-optimal in the Hop-1 design space iff
    no candidate `other : Hop1Design` strictly dominates `d`. -/
def Hop1ParetoOptimal (d : Hop1Design) : Prop :=
  ∀ (other : Hop1Design), ¬ Hop1Dominates other d

/-- `giftV30Adr071` strictly dominates `giftV24Broken` across all 4 dimensions. -/
theorem giftV30Adr071_dominates_giftV24Broken :
    Hop1Dominates .giftV30Adr071 .giftV24Broken := by
  unfold Hop1Dominates hop1Eval
  decide

/-- `giftV30Adr071` is strictly Pareto-optimal across `{cLRk, pythonIndent, giftV24Broken, giftV30Adr071}`. -/
theorem giftV30Adr071_pareto_optimal :
    Hop1ParetoOptimal .giftV30Adr071 := by
  intro other hdom
  cases other <;> exact absurd hdom (by unfold Hop1Dominates hop1Eval; decide)

/-- `giftV24Broken` is NOT Pareto-optimal (strictly dominated by `giftV30Adr071`). -/
theorem giftV24Broken_not_pareto_optimal :
    ¬ Hop1ParetoOptimal .giftV24Broken := by
  intro hpo
  exact hpo .giftV30Adr071 giftV30Adr071_dominates_giftV24Broken

/-- **G-04 (Hop-1 4D Pareto Optimality — closes T₃)**: Across the 4D Hop-1 syntax
    design space `(LinearParseOn, ZeroLL1Conflict, SelfHostComplete, HumanLlmPrior)`
    over `{cLRk, pythonIndent, giftV24Broken, giftV30Adr071}`, `giftV30Adr071`
    strictly dominates `giftV24Broken`, is strictly Pareto-optimal across the
    entire design space, and refutes Pareto-optimality of `giftV24Broken`. -/
theorem hop1_g04_pareto_optimal :
    Hop1Dominates .giftV30Adr071 .giftV24Broken ∧
    Hop1ParetoOptimal .giftV30Adr071 ∧
    ¬ Hop1ParetoOptimal .giftV24Broken :=
  ⟨giftV30Adr071_dominates_giftV24Broken,
   giftV30Adr071_pareto_optimal,
   giftV24Broken_not_pareto_optimal⟩

/-! ## 5. Hop-1 Full-Chain Master Closure (`G-01` ∧ `G-02` ∧ `G-03` ∧ `G-04`) -/

/-- Master closure theorem combining all 4 Hop-1 cells (`G-01`..`G-04`) and
    closing both T₂ (6-construct irreducibility) and T₃ (4D Pareto optimality). -/
theorem hop1_full_chain_master :
    ((∀ (c : TopConstruct), ll1Table (firstTok c) = some c) ∧
     (∀ (t : TopTok) (c₁ c₂ : TopConstruct), firstTok c₁ = t → firstTok c₂ = t → c₁ = c₂) ∧
     (∀ (t : TopTok) (c₁ c₂ : TopConstruct), ll1Table t = some c₁ → ll1Table t = some c₂ → c₁ = c₂)) ∧
    (∀ (ds : List SurfaceDecl) (env env' : List HirBinding),
      EnvHygienic env → elabModule ds env = some env' →
      EnvHygienic env' ∧
      (∀ (x : String) (k : HirKind), lookupEnv x env = some k → lookupEnv x env' = some k)) ∧
    (CoversAllIntents fullBasis ∧
     fullBasis.length = 6 ∧
     (∀ (S : List TopConstruct), S.length ≤ 5 → ¬ CoversAllIntents S)) ∧
    (Hop1Dominates .giftV30Adr071 .giftV24Broken ∧
     Hop1ParetoOptimal .giftV30Adr071 ∧
     ¬ Hop1ParetoOptimal .giftV24Broken) :=
  ⟨hop1_g01_ll1_unique,
   fun ds env env' hhyg helab => hop1_g02_elab_sound ds env env' hhyg helab,
   hop1_g03_six_construct_basis_complete,
   hop1_g04_pareto_optimal⟩

end Gift.Hop1
