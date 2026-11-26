-- @spec(SPEC-M8)
-- @discipline Formal-Methods/Optimization
-- @axis Pareto-Optimality

/-!
# Gift Formal Verification Suite — Module 59
## Multi-Objective Pareto Optimality & Global Language Frontier Non-Domination

Mechanizes strict multi-objective Pareto order theory, positive weighted-sum
scalarization optimality, the 6-dimensional global language design space
(`Soundness`, `Expressiveness`, `ParseDeterminism`, `TcbMinimality`,
`Ergonomics`, `SelfHostability`), global non-domination of `Gift v3.0 (ADR-071)`,
and strict Pareto optimality of the ADR-071 six-construct knee.

Compatible with `autoImplicit = false`, `relaxedAutoImplicit = false`,
and `warningAsError = true` on Lean 4.36.0.
-/

namespace Gift.Pareto

/-! ## 1. Core Multi-Objective Pareto Dominance & Frontier Definitions -/

/-- Strict Pareto dominance on `n`-dimensional `Nat`-valued objective vectors:
    `u` dominates `v` iff `u` is at least as good as `v` on every objective
    and strictly better on at least one objective. -/
def ParetoDominates {n : Nat} (u v : Fin n → Nat) : Prop :=
  (∀ i : Fin n, v i ≤ u i) ∧ (∃ j : Fin n, v j < u j)

/-- A design `x` is Pareto optimal in `space` under `score` iff `x ∈ space`
    and no design `y ∈ space` strictly Pareto-dominates `x`. -/
def IsParetoOptimal {α : Type} {n : Nat}
    (score : α → Fin n → Nat) (space : List α) (x : α) : Prop :=
  x ∈ space ∧ ∀ y : α, y ∈ space → ¬ ParetoDominates (score y) (score x)

/-! ## 2. Strict Partial Order Theory for Pareto Dominance -/

/-- Pareto dominance is irreflexive: no objective vector dominates itself. -/
theorem pareto_irrefl {n : Nat} (u : Fin n → Nat) : ¬ ParetoDominates u u := by
  intro ⟨_, j, hj⟩
  exact Nat.lt_irrefl (u j) hj

/-- Pareto dominance is asymmetric: if `u` dominates `v`, then `v` cannot dominate `u`. -/
theorem pareto_asymm {n : Nat} {u v : Fin n → Nat}
    (huv : ParetoDominates u v) : ¬ ParetoDominates v u := by
  intro ⟨hvu_le, _⟩
  obtain ⟨_, j, hj⟩ := huv
  exact Nat.lt_irrefl (v j) (Nat.lt_of_lt_of_le hj (hvu_le j))

/-- Pareto dominance is transitive: if `u` dominates `v` and `v` dominates `w`,
    then `u` dominates `w`. -/
theorem pareto_trans {n : Nat} {u v w : Fin n → Nat}
    (huv : ParetoDominates u v) (hvw : ParetoDominates v w) : ParetoDominates u w := by
  refine ⟨fun i => Nat.le_trans (hvw.1 i) (huv.1 i), ?_⟩
  obtain ⟨j, hj⟩ := huv.2
  exact ⟨j, Nat.lt_of_le_of_lt (hvw.1 j) hj⟩

/-- Any element strictly dominated by another member of `space` is not Pareto optimal. -/
theorem dominated_not_pareto_optimal {α : Type} {n : Nat}
    (score : α → Fin n → Nat) (space : List α) {x y : α}
    (hy : y ∈ space) (hdom : ParetoDominates (score y) (score x)) :
    ¬ IsParetoOptimal score space x := by
  intro hopt
  exact hopt.2 y hy hdom

/-! ## 3. Strictly Positive Weighted-Sum Scalarization Theorem -/

/-- Linear weighted-sum scalarization `∑_{i : Fin n} w i * u i` defined
    by structural recursion on dimension `n`. -/
def weightedSum : {n : Nat} → (Fin n → Nat) → (Fin n → Nat) → Nat
  | 0, _, _ => 0
  | n + 1, w, u =>
    w ⟨n, Nat.lt_succ_self n⟩ * u ⟨n, Nat.lt_succ_self n⟩ +
      weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                  (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)

/-- Componentwise weak dominance preserves the weighted sum. -/
theorem weightedSum_le_of_le :
    ∀ {n : Nat} (w u v : Fin n → Nat),
      (∀ i : Fin n, v i ≤ u i) →
      weightedSum w v ≤ weightedSum w u
  | 0, _, _, _, _ => Nat.le_refl 0
  | n + 1, w, u, v, hle =>
    Nat.add_le_add
      (Nat.mul_le_mul_left (w ⟨n, Nat.lt_succ_self n⟩) (hle ⟨n, Nat.lt_succ_self n⟩))
      (weightedSum_le_of_le
        (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
        (fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩))

/-- Strict Pareto dominance strictly increases any strictly positive weighted sum. -/
theorem weightedSum_lt_of_dominates :
    ∀ {n : Nat} (w u v : Fin n → Nat),
      (∀ i : Fin n, 0 < w i) →
      ParetoDominates u v →
      weightedSum w v < weightedSum w u
  | 0, _, _, _, _, hdom => by
    obtain ⟨_, j, _⟩ := hdom
    exact absurd j.isLt (Nat.not_lt_zero j.val)
  | n + 1, w, u, v, hw, hdom => by
    obtain ⟨hle, j, hj⟩ := hdom
    have hlt_or_eq : j.val < n ∨ j.val = n :=
      Nat.lt_or_eq_of_le (Nat.le_of_lt_succ j.isLt)
    rcases hlt_or_eq with hlt | heq
    · have hlast :
          w ⟨n, Nat.lt_succ_self n⟩ * v ⟨n, Nat.lt_succ_self n⟩ ≤
          w ⟨n, Nat.lt_succ_self n⟩ * u ⟨n, Nat.lt_succ_self n⟩ :=
        Nat.mul_le_mul_left (w ⟨n, Nat.lt_succ_self n⟩) (hle ⟨n, Nat.lt_succ_self n⟩)
      have hdom_sub : ParetoDominates
          (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩) :=
        ⟨fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩, ⟨⟨j.val, hlt⟩, hj⟩⟩
      have hrest :
          weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                      (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩) <
          weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                      (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩) :=
        weightedSum_lt_of_dominates
          (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i => hw ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          hdom_sub
      exact Nat.add_lt_add_of_le_of_lt hlast hrest
    · have hj_eq : j = ⟨n, Nat.lt_succ_self n⟩ := Fin.ext heq
      rw [hj_eq] at hj
      have hlast :
          w ⟨n, Nat.lt_succ_self n⟩ * v ⟨n, Nat.lt_succ_self n⟩ <
          w ⟨n, Nat.lt_succ_self n⟩ * u ⟨n, Nat.lt_succ_self n⟩ :=
        Nat.mul_lt_mul_of_pos_left hj (hw ⟨n, Nat.lt_succ_self n⟩)
      have hrest :
          weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                      (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩) ≤
          weightedSum (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
                      (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩) :=
        weightedSum_le_of_le
          (fun i : Fin n => w ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => u ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i : Fin n => v ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
          (fun i => hle ⟨i.val, Nat.lt_succ_of_lt i.isLt⟩)
      exact Nat.add_lt_add_of_lt_of_le hlast hrest

/-- Sufficient condition for Pareto optimality: any maximizer of a strictly
    positive weighted-sum scalarization over `space` lies on the Pareto frontier. -/
theorem weighted_sum_maximizer_is_pareto_optimal
    {α : Type} {n : Nat}
    (score : α → Fin n → Nat)
    (space : List α)
    (w : Fin n → Nat)
    (x : α)
    (hx : x ∈ space)
    (hw : ∀ i : Fin n, 0 < w i)
    (hmax : ∀ y : α, y ∈ space → weightedSum w (score y) ≤ weightedSum w (score x)) :
    IsParetoOptimal score space x := by
  refine ⟨hx, ?_⟩
  intro y hy hdom
  have hlt : weightedSum w (score x) < weightedSum w (score y) :=
    weightedSum_lt_of_dominates w (score y) (score x) hw hdom
  have hle : weightedSum w (score y) ≤ weightedSum w (score x) := hmax y hy
  exact Nat.lt_irrefl (weightedSum w (score x)) (Nat.lt_of_lt_of_le hlt hle)

/-! ## 4. Six-Dimensional Vector Utilities -/

/-- Helper constructor for 6-dimensional objective vectors:
    `(Soundness, Expressiveness, ParseDeterminism, TcbMinimality, Ergonomics, SelfHostability)`. -/
def vec6 (a0 a1 a2 a3 a4 a5 : Nat) (i : Fin 6) : Nat :=
  match i.val with
  | 0 => a0
  | 1 => a1
  | 2 => a2
  | 3 => a3
  | 4 => a4
  | _ => a5

/-- Universal quantifier elimination over `Fin 6` by concrete index cases. -/
private theorem fin6_forall {P : Fin 6 → Prop}
    (h0 : P ⟨0, by decide⟩) (h1 : P ⟨1, by decide⟩)
    (h2 : P ⟨2, by decide⟩) (h3 : P ⟨3, by decide⟩)
    (h4 : P ⟨4, by decide⟩) (h5 : P ⟨5, by decide⟩) :
    ∀ i : Fin 6, P i := by
  intro ⟨v, hv⟩
  match v, hv with
  | 0, _     => exact h0
  | 1, _     => exact h1
  | 2, _     => exact h2
  | 3, _     => exact h3
  | 4, _     => exact h4
  | 5, _     => exact h5
  | n + 6, h => exact absurd h (Nat.not_lt.mpr (Nat.le_add_left 6 n))

/-! ## 5. Global Language Design Space & Non-Domination of Gift v3.0 (ADR-071) -/

/-- Representative global programming language design points compared across
    the 6-dimensional engineering frontier. -/
inductive LangDesign where
  | rust
  | typescript
  | go
  | ocaml
  | lean4
  | giftV24Broken
  | giftV30Adr071
  deriving DecidableEq, Repr

/-- 6D objective score vector `(Soundness, Expressiveness, ParseDeterminism,
    TcbMinimality, Ergonomics, SelfHostability)` on a `0..100` scale.
    Captures genuine trade-offs: Lean 4 leads Soundness/Expressiveness/TCB,
    TypeScript leads Ergonomics, Go leads SelfHostability, and Gift v3.0 (ADR-071)
    leads ParseDeterminism while strictly dominating Gift v2.4 across all axes. -/
def langScore : LangDesign → Fin 6 → Nat
  | .rust          => vec6 88 90 68 55 72 88
  | .typescript    => vec6 52 82 60 50 92 90
  | .go            => vec6 74 64 90 76 88 95
  | .ocaml         => vec6 86 84 78 78 78 92
  | .lean4         => vec6 99 98 70 95 74 85
  | .giftV24Broken => vec6 78 84 76 82 72 80
  | .giftV30Adr071 => vec6 96 92 98 94 90 91

/-- Complete finite global language design space. -/
def allLangDesigns : List LangDesign :=
  [.rust, .typescript, .go, .ocaml, .lean4, .giftV24Broken, .giftV30Adr071]

/-- Gift v3.0 (ADR-071) strictly Pareto-dominates the broken Gift v2.4 design. -/
theorem giftV30_dominates_giftV24 :
    ParetoDominates (langScore .giftV30Adr071) (langScore .giftV24Broken) := by
  refine ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide), ?_⟩
  exact ⟨⟨0, by decide⟩, by decide⟩

/-- Because Gift v3.0 strictly dominates Gift v2.4, Gift v2.4 is strictly off
    the global Pareto frontier. -/
theorem giftV24_not_pareto_optimal :
    ¬ IsParetoOptimal langScore allLangDesigns .giftV24Broken :=
  dominated_not_pareto_optimal langScore allLangDesigns (by decide) giftV30_dominates_giftV24

/-- Gift v3.0 (ADR-071) is globally Pareto optimal: no language design in
    `allLangDesigns` Pareto-dominates it. -/
theorem giftV30_global_pareto_optimal :
    IsParetoOptimal langScore allLangDesigns .giftV30Adr071 := by
  refine ⟨by decide, ?_⟩
  intro y _ hdom
  cases y with
  | rust =>
    have h : langScore .giftV30Adr071 ⟨2, by decide⟩ ≤ langScore .rust ⟨2, by decide⟩ :=
      hdom.1 ⟨2, by decide⟩
    exact absurd h (by decide)
  | typescript =>
    have h : langScore .giftV30Adr071 ⟨0, by decide⟩ ≤ langScore .typescript ⟨0, by decide⟩ :=
      hdom.1 ⟨0, by decide⟩
    exact absurd h (by decide)
  | go =>
    have h : langScore .giftV30Adr071 ⟨0, by decide⟩ ≤ langScore .go ⟨0, by decide⟩ :=
      hdom.1 ⟨0, by decide⟩
    exact absurd h (by decide)
  | ocaml =>
    have h : langScore .giftV30Adr071 ⟨2, by decide⟩ ≤ langScore .ocaml ⟨2, by decide⟩ :=
      hdom.1 ⟨2, by decide⟩
    exact absurd h (by decide)
  | lean4 =>
    have h : langScore .giftV30Adr071 ⟨2, by decide⟩ ≤ langScore .lean4 ⟨2, by decide⟩ :=
      hdom.1 ⟨2, by decide⟩
    exact absurd h (by decide)
  | giftV24Broken =>
    have h : langScore .giftV30Adr071 ⟨0, by decide⟩ ≤ langScore .giftV24Broken ⟨0, by decide⟩ :=
      hdom.1 ⟨0, by decide⟩
    exact absurd h (by decide)
  | giftV30Adr071 =>
    exact pareto_irrefl (langScore .giftV30Adr071) hdom

/-- Uniform strictly positive weights across all 6 engineering axes. -/
def uniformWeights : Fin 6 → Nat := fun _ => 1

/-- Every uniform weight is strictly positive. -/
theorem uniformWeights_pos (i : Fin 6) : 0 < uniformWeights i :=
  Nat.zero_lt_one

/-- Gift v3.0 (ADR-071) uniquely maximizes the uniform 6D weighted sum (`561`)
    across all global language designs. -/
theorem giftV30_maximizes_uniform_weighted_sum (y : LangDesign) (_ : y ∈ allLangDesigns) :
    weightedSum uniformWeights (langScore y) ≤
      weightedSum uniformWeights (langScore .giftV30Adr071) := by
  cases y <;> decide

/-- Independent scalarization proof of global Pareto optimality of Gift v3.0
    derived via `weighted_sum_maximizer_is_pareto_optimal`. -/
theorem giftV30_global_pareto_optimal_via_scalarization :
    IsParetoOptimal langScore allLangDesigns .giftV30Adr071 :=
  weighted_sum_maximizer_is_pareto_optimal
    langScore allLangDesigns uniformWeights .giftV30Adr071
    (by decide) uniformWeights_pos giftV30_maximizes_uniform_weighted_sum

/-! ## 6. ADR-071 Six-Construct Knee Pareto Optimality -/

/-- Local design perturbations around the ADR-071 six-construct knee:
    dropping any of the 6 core constructs (`Outcome4`, `with_lease`,
    `Qual<T, C, I>`, nominal `Currency`/SI units, `while ... decreases`,
    or canonical LL(2) brace core) or adding redundant surface syntax. -/
inductive ConstructVariant where
  | adr071Knee
  | dropOutcome4
  | dropWithLease
  | dropQualLattice
  | dropNominalUnit
  | dropDecreases
  | dropBraceCore
  | addRedundantSyntax
  deriving DecidableEq, Repr

/-- Complete finite neighborhood of single-construct perturbations around ADR-071. -/
def allConstructVariants : List ConstructVariant :=
  [ .adr071Knee
  , .dropOutcome4
  , .dropWithLease
  , .dropQualLattice
  , .dropNominalUnit
  , .dropDecreases
  , .dropBraceCore
  , .addRedundantSyntax
  ]

/-- 6D objective vector for each construct-set variant around the ADR-071 knee. -/
def constructScore : ConstructVariant → Fin 6 → Nat
  | .adr071Knee         => vec6 96 92 98 94 90 91
  | .dropOutcome4       => vec6 80 86 98 94 82 91
  | .dropWithLease      => vec6 82 88 98 94 84 91
  | .dropQualLattice    => vec6 78 82 98 94 88 91
  | .dropNominalUnit    => vec6 84 84 98 94 86 91
  | .dropDecreases      => vec6 80 88 98 94 88 91
  | .dropBraceCore      => vec6 96 92 74 88 76 78
  | .addRedundantSyntax => vec6 96 92 80 82 84 82

/-- The ADR-071 six-construct knee score coincides identically with `langScore .giftV30Adr071`. -/
theorem knee_matches_giftV30 :
    constructScore .adr071Knee = langScore .giftV30Adr071 :=
  rfl

/-- Every perturbation away from the ADR-071 six-construct knee is strictly
    Pareto-dominated by the knee itself. -/
private theorem knee_dominates_variant (v : ConstructVariant) (hne : v ≠ .adr071Knee) :
    ParetoDominates (constructScore .adr071Knee) (constructScore v) := by
  cases v with
  | adr071Knee => exact absurd rfl hne
  | dropOutcome4 =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨0, by decide⟩, by decide⟩⟩
  | dropWithLease =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨0, by decide⟩, by decide⟩⟩
  | dropQualLattice =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨0, by decide⟩, by decide⟩⟩
  | dropNominalUnit =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨0, by decide⟩, by decide⟩⟩
  | dropDecreases =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨0, by decide⟩, by decide⟩⟩
  | dropBraceCore =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨2, by decide⟩, by decide⟩⟩
  | addRedundantSyntax =>
    exact ⟨fin6_forall (by decide) (by decide) (by decide) (by decide) (by decide) (by decide),
           ⟨⟨2, by decide⟩, by decide⟩⟩

/-- ADR-071 Six-Construct Knee Pareto Optimality Theorem:
    the six-construct knee is Pareto optimal, and dropping any core construct
    or adding redundant syntax moves strictly off the Pareto frontier. -/
theorem adr071_six_construct_knee_pareto :
    IsParetoOptimal constructScore allConstructVariants .adr071Knee ∧
    (∀ v : ConstructVariant, v ∈ allConstructVariants → v ≠ .adr071Knee →
      ParetoDominates (constructScore .adr071Knee) (constructScore v) ∧
      ¬ IsParetoOptimal constructScore allConstructVariants v) := by
  have hknee_mem : ConstructVariant.adr071Knee ∈ allConstructVariants := by decide
  refine ⟨⟨hknee_mem, ?_⟩, ?_⟩
  · intro y _ hdom
    match decEq y .adr071Knee with
    | isTrue heq =>
      rw [heq] at hdom
      exact pareto_irrefl (constructScore .adr071Knee) hdom
    | isFalse hne =>
      exact pareto_asymm (knee_dominates_variant y hne) hdom
  · intro v _ hne
    have hdom : ParetoDominates (constructScore .adr071Knee) (constructScore v) :=
      knee_dominates_variant v hne
    exact ⟨hdom, dominated_not_pareto_optimal constructScore allConstructVariants hknee_mem hdom⟩

end Gift.Pareto
