-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-
  Gift31_MarcoMusAndWitnessSoundness.lean
  ==========================================================================
  Pure Lean 4.36.0 (no Mathlib, zero sorry, zero custom axioms) formalization of:
    1. Constraint Satisfaction, Monotonicity of UNSAT & Antitonicity of SAT
    2. Minimal Unsatisfiable Subsets (MUS) & Strict-Subset Minimality Equivalence
    3. MARCO Deletion-Based MUS Shrinker (`shrinkMus`) Soundness & Minimality
       (Liffiton & Malik, "Enumerating Infeasibility: Finding Multiple MUSes Quickly")
    4. MARCO Dual MSS Grower (`growMss`) & Map-Blocking Soundness (`blockUp` / `blockDown`)
    5. Counterexample Witness Refutation Soundness & Entailment-MUS Explanation Bridge
    6. Concrete Executable Instantiation & Machine-Checked Reduction
  ==========================================================================
-/

namespace Gift31.MarcoMus

-- ==========================================================================
-- Section 1: Core Semantic Framework
-- ==========================================================================

/-- A constraint set is represented as a finite list of constraints. -/
abbrev CSet (Constraint : Type) := List Constraint

/-- A counterexample witness is a concrete model. -/
abbrev Witness (Model : Type) := Model

/-- Set-theoretic inclusion on constraint lists. -/
def Subset {Constraint : Type} (S₁ S₂ : CSet Constraint) : Prop :=
  ∀ c, c ∈ S₁ → c ∈ S₂

/-- Strict set-theoretic inclusion on constraint lists. -/
def StrictSubset {Constraint : Type} (S₁ S₂ : CSet Constraint) : Prop :=
  Subset S₁ S₂ ∧ ∃ c, c ∈ S₂ ∧ c ∉ S₁

/-- A model satisfies a constraint set iff it satisfies every constraint in the set. -/
def SatisfiesSet {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (M : Model) (S : CSet Constraint) : Prop :=
  ∀ c ∈ S, Sat M c

/-- A constraint set is satisfiable iff there exists a model satisfying all its constraints. -/
def IsSat {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (S : CSet Constraint) : Prop :=
  ∃ M : Model, SatisfiesSet Sat M S

/-- A constraint set is unsatisfiable iff no model satisfies all its constraints. -/
def IsUnsat {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (S : CSet Constraint) : Prop :=
  ¬ IsSat Sat S

/-- A Minimal Unsatisfiable Subset (MUS): UNSAT, and removing any single constraint restores SAT. -/
def IsMus {Constraint Model : Type} [DecidableEq Constraint]
    (Sat : Model → Constraint → Prop) (S : CSet Constraint) : Prop :=
  IsUnsat Sat S ∧ ∀ c ∈ S, IsSat Sat (S.erase c)

/-- Equivalent strict-subset characterization of a MUS: UNSAT, and every strict subset is SAT. -/
def IsMusStrict {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (S : CSet Constraint) : Prop :=
  IsUnsat Sat S ∧ ∀ T : CSet Constraint, StrictSubset T S → IsSat Sat T

/-- A Maximal Satisfiable Subset (MSS) relative to a universe `U` of constraints. -/
def IsMss {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (U S : CSet Constraint) : Prop :=
  Subset S U ∧ IsSat Sat S ∧ ∀ c ∈ U, c ∉ S → IsUnsat Sat (c :: S)

/-- A sound and complete Boolean SAT oracle with respect to `Sat`. -/
def OracleSoundComplete {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (oracle : CSet Constraint → Bool) : Prop :=
  ∀ S : CSet Constraint, oracle S = true ↔ IsSat Sat S

/-- A witness model refutes a specification constraint iff it violates `spec`. -/
def refutesSpec {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (M : Witness Model) (spec : Constraint) : Prop :=
  ¬ Sat M spec

/-- Semantic consequence: every model satisfying all premises also satisfies `spec`. -/
def SemanticConsequence {Constraint Model : Type}
    (Sat : Model → Constraint → Prop) (premises : CSet Constraint) (spec : Constraint) : Prop :=
  ∀ M : Model, SatisfiesSet Sat M premises → Sat M spec


-- ==========================================================================
-- Section 2: List & Subset Helper Lemmas (Pure Lean 4 Core)
-- ==========================================================================

theorem subset_refl {Constraint : Type} (S : CSet Constraint) : Subset S S :=
  fun _ h => h

theorem subset_trans {Constraint : Type} {S₁ S₂ S₃ : CSet Constraint}
    (h₁₂ : Subset S₁ S₂) (h₂₃ : Subset S₂ S₃) : Subset S₁ S₃ :=
  fun c hc => h₂₃ c (h₁₂ c hc)

theorem mem_erase_of_ne {Constraint : Type} [DecidableEq Constraint]
    {a b : Constraint} {l : List Constraint} (hne : a ≠ b) (hmem : a ∈ l) :
    a ∈ l.erase b := by
  induction l with
  | nil => cases hmem
  | cons x xs ih =>
    simp only [List.erase_cons]
    by_cases hxb : (x == b) = true
    · have hxeq : x = b := eq_of_beq hxb
      simp only [hxb, ↓reduceIte]
      cases hmem with
      | head => exact absurd hxeq hne
      | tail _ h => exact h
    · simp only [hxb]
      cases hmem with
      | head => exact List.Mem.head _
      | tail _ h => exact List.Mem.tail _ (ih h)

theorem mem_of_mem_erase {Constraint : Type} [DecidableEq Constraint]
    {a b : Constraint} {l : List Constraint} (h : a ∈ l.erase b) : a ∈ l := by
  induction l with
  | nil => simp at h
  | cons x xs ih =>
    simp only [List.erase_cons] at h
    by_cases hxb : (x == b) = true
    · simp only [hxb, ↓reduceIte] at h
      exact List.Mem.tail _ h
    · simp only [hxb] at h
      cases h with
      | head => exact List.Mem.head _
      | tail _ h' => exact List.Mem.tail _ (ih h')

theorem erase_subset {Constraint : Type} [DecidableEq Constraint]
    (S : CSet Constraint) (c : Constraint) : Subset (S.erase c) S :=
  fun _ h => mem_of_mem_erase h

theorem not_mem_erase_of_nodup {Constraint : Type} [DecidableEq Constraint]
    {c : Constraint} {l : List Constraint} (hnodup : l.Nodup) : c ∉ l.erase c := by
  induction l with
  | nil => simp
  | cons x xs ih =>
    rw [List.nodup_cons] at hnodup
    rcases hnodup with ⟨hx_not_in, hxs_nodup⟩
    simp only [List.erase_cons]
    by_cases hxc : (x == c) = true
    · have hxeq : x = c := eq_of_beq hxc
      simp only [hxc, ↓reduceIte]
      rw [← hxeq]
      exact hx_not_in
    · simp only [hxc]
      intro hmem
      cases hmem with
      | head =>
        have : (c == c) = true := beq_self_eq_true c
        exact hxc this
      | tail _ htail => exact ih hxs_nodup htail

theorem erase_cons_self {Constraint : Type} [DecidableEq Constraint]
    (c : Constraint) (l : List Constraint) : (c :: l).erase c = l := by
  simp

theorem erase_cons_of_ne {Constraint : Type} [DecidableEq Constraint]
    {c x : Constraint} (hne : c ≠ x) (l : List Constraint) :
    (c :: l).erase x = c :: l.erase x := by
  simp only [List.erase_cons]
  have hbeq : (c == x) = false := beq_false_of_ne hne
  simp [hbeq]

theorem mem_erase_of_dup {Constraint : Type} [DecidableEq Constraint]
    {c : Constraint} {l : List Constraint} (hc : c ∈ l) : c ∈ (c :: l).erase c := by
  rw [erase_cons_self]
  exact hc


-- ==========================================================================
-- Section 3: Monotonicity of UNSAT & Antitonicity of SAT
-- ==========================================================================

/-- Contrapositive of UNSAT monotonicity: every subset of a SAT set is SAT. -/
theorem sat_antitone {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {S₁ S₂ : CSet Constraint}
    (hsub : Subset S₁ S₂) (hsat : IsSat Sat S₂) : IsSat Sat S₁ := by
  rcases hsat with ⟨M, hM⟩
  exact ⟨M, fun c hc => hM c (hsub c hc)⟩

/-- Monotonicity of UNSAT: every superset of an UNSAT set is UNSAT. -/
theorem unsat_monotone {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {S₁ S₂ : CSet Constraint}
    (hsub : Subset S₁ S₂) (hunsat : IsUnsat Sat S₁) : IsUnsat Sat S₂ := by
  intro hsat₂
  exact hunsat (sat_antitone hsub hsat₂)

/-- Two constraint lists with the same elements have identical satisfiability. -/
theorem sat_iff_of_subset_both {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {S₁ S₂ : CSet Constraint}
    (h₁₂ : Subset S₁ S₂) (h₂₁ : Subset S₂ S₁) :
    IsSat Sat S₁ ↔ IsSat Sat S₂ :=
  ⟨sat_antitone h₂₁, sat_antitone h₁₂⟩

/-- Two constraint lists with the same elements have identical unsatisfiability. -/
theorem unsat_iff_of_subset_both {Constraint Model : Type}
    {Sat : Model → Constraint → Prop} {S₁ S₂ : CSet Constraint}
    (h₁₂ : Subset S₁ S₂) (h₂₁ : Subset S₂ S₁) :
    IsUnsat Sat S₁ ↔ IsUnsat Sat S₂ :=
  ⟨unsat_monotone h₁₂, unsat_monotone h₂₁⟩


-- ==========================================================================
-- Section 4: MUS Structural Properties & Equivalence with Strict Minimality
-- ==========================================================================

/-- Every MUS is automatically duplicate-free (`Nodup`). -/
theorem mus_nodup {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint}
    (hmus : IsMus Sat S) : S.Nodup := by
  rcases hmus with ⟨hunsat, hmin⟩
  suffices ∀ l₁ l₂ : List Constraint, S = l₁ ++ l₂ → l₂.Nodup by
    exact this [] S rfl
  intro l₁ l₂ heq
  induction l₂ generalizing l₁ with
  | nil => exact List.nodup_nil
  | cons x xs ih =>
    rw [List.nodup_cons]
    refine ⟨?_, ?_⟩
    · intro hx_in_xs
      have hx_in_S : x ∈ S := by
        rw [heq]
        exact List.mem_append_right l₁ (List.Mem.head xs)
      have hsat_erase : IsSat Sat (S.erase x) := hmin x hx_in_S
      have hsub : Subset S (S.erase x) := by
        intro c hc
        by_cases hcx : c = x
        · subst hcx
          rw [heq]
          clear heq hsat_erase hx_in_S hmin hunsat ih
          induction l₁ with
          | nil =>
            simp only [List.nil_append]
            exact mem_erase_of_dup hx_in_xs
          | cons y ys ihy =>
            simp only [List.cons_append, List.erase_cons]
            by_cases hyc : (y == c) = true
            · simp only [hyc, ↓reduceIte]
              exact List.mem_append_right ys (List.Mem.head xs)
            · simp only [hyc]
              exact List.Mem.tail y ihy
        · exact mem_erase_of_ne hcx hc
      exact hunsat (sat_antitone hsub hsat_erase)
    · have heq' : S = (l₁ ++ [x]) ++ xs := by
        rw [heq, List.append_assoc]
        rfl
      exact ih (l₁ ++ [x]) heq'

/-- Every MUS satisfies strict-subset minimality: every strict subset is SAT. -/
theorem isMus_implies_isMusStrict {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint}
    (hmus : IsMus Sat S) : IsMusStrict Sat S := by
  refine ⟨hmus.1, ?_⟩
  intro T ⟨hsub, c, hcS, hcNotT⟩
  have hsub_erase : Subset T (S.erase c) := by
    intro x hxT
    have hxS : x ∈ S := hsub x hxT
    have hne : x ≠ c := fun h => hcNotT (h ▸ hxT)
    exact mem_erase_of_ne hne hxS
  exact sat_antitone hsub_erase (hmus.2 c hcS)

/-- Conversely, a duplicate-free strictly minimal UNSAT set is a MUS. -/
theorem isMusStrict_implies_isMus {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {S : CSet Constraint}
    (hnodup : S.Nodup) (hstrict : IsMusStrict Sat S) : IsMus Sat S := by
  refine ⟨hstrict.1, ?_⟩
  intro c hcS
  apply hstrict.2 (S.erase c)
  refine ⟨erase_subset S c, c, hcS, not_mem_erase_of_nodup hnodup⟩


-- ==========================================================================
-- Section 5: MARCO Deletion-Based MUS Shrinker (`shrinkMus`)
-- ==========================================================================

/--
  Tail-recursive deletion-based MUS shrinker (Liffiton & Malik, MARCO `shrink`).
  Invariant:
    * `kept ++ rem` is UNSAT.
    * Every element `x ∈ kept` is necessary: `(kept.erase x) ++ rem` is SAT.
  At each step, we test removing `c` from `kept ++ (c :: rest)`:
    * If `oracle (kept ++ rest) = true` (SAT), `c` is necessary and moved to `kept`.
    * If `oracle (kept ++ rest) = false` (UNSAT), `c` is redundant and dropped.
-/
def shrinkMusAux {Constraint : Type}
    (oracle : CSet Constraint → Bool)
    (kept : CSet Constraint) : CSet Constraint → CSet Constraint
  | [] => kept
  | c :: rest =>
      if oracle (kept ++ rest) then
        shrinkMusAux oracle (c :: kept) rest
      else
        shrinkMusAux oracle kept rest

/-- Executable deletion-based MUS shrinker starting from an UNSAT seed `S`. -/
def shrinkMus {Constraint : Type}
    (oracle : CSet Constraint → Bool) (S : CSet Constraint) : CSet Constraint :=
  shrinkMusAux oracle [] S

/-- `shrinkMusAux` always returns a subset of `kept ++ rem` (independent of oracle soundness). -/
theorem shrinkMusAux_subset {Constraint : Type}
    (oracle : CSet Constraint → Bool) (kept rem : CSet Constraint) :
    Subset (shrinkMusAux oracle kept rem) (kept ++ rem) := by
  induction rem generalizing kept with
  | nil =>
    simp only [shrinkMusAux, List.append_nil]
    exact subset_refl kept
  | cons c rest ih =>
    simp only [shrinkMusAux]
    split
    · intro x hx
      have hx' := ih (c :: kept) x hx
      simp only [List.cons_append, List.mem_cons, List.mem_append] at hx' ⊢
      rcases hx' with rfl | hkept | hrest
      · exact Or.inr (Or.inl rfl)
      · exact Or.inl hkept
      · exact Or.inr (Or.inr hrest)
    · intro x hx
      have hx' := ih kept x hx
      simp only [List.mem_append] at hx' ⊢
      rcases hx' with hkept | hrest
      · exact Or.inl hkept
      · exact Or.inr (List.Mem.tail c hrest)

/-- `shrinkMus` always returns a subset of its input `S`. -/
theorem shrinkMus_subset {Constraint : Type}
    (oracle : CSet Constraint → Bool) (S : CSet Constraint) :
    Subset (shrinkMus oracle S) S := by
  simpa [shrinkMus] using shrinkMusAux_subset oracle [] S

/-- Master loop-invariant theorem for `shrinkMusAux`. -/
private theorem shrinkMusAux_invariant {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    (kept rem : CSet Constraint)
    (hunsat : IsUnsat Sat (kept ++ rem))
    (hmin : ∀ x ∈ kept, IsSat Sat ((kept.erase x) ++ rem)) :
    IsMus Sat (shrinkMusAux oracle kept rem) := by
  induction rem generalizing kept with
  | nil =>
    simp only [shrinkMusAux]
    refine ⟨by simpa using hunsat, ?_⟩
    intro x hx
    simpa using hmin x hx
  | cons c rest ih =>
    simp only [shrinkMusAux]
    by_cases htest : oracle (kept ++ rest) = true
    · simp only [htest, ↓reduceIte]
      have hsat_drop : IsSat Sat (kept ++ rest) := (horacle _).mp htest
      have hc_not_in_kept : c ∉ kept := by
        intro hc_in_kept
        have hsub : Subset (kept ++ c :: rest) (kept ++ rest) := by
          intro x hx
          simp only [List.mem_append, List.mem_cons] at hx ⊢
          rcases hx with hxk | rfl | hxr
          · exact Or.inl hxk
          · exact Or.inl hc_in_kept
          · exact Or.inr hxr
        exact hunsat (sat_antitone hsub hsat_drop)
      have hunsat' : IsUnsat Sat ((c :: kept) ++ rest) := by
        have hsub : Subset (kept ++ c :: rest) ((c :: kept) ++ rest) := by
          intro x hx
          simp only [List.cons_append, List.mem_append, List.mem_cons] at hx ⊢
          rcases hx with hxk | rfl | hxr
          · exact Or.inr (Or.inl hxk)
          · exact Or.inl rfl
          · exact Or.inr (Or.inr hxr)
        exact unsat_monotone hsub hunsat
      have hmin' : ∀ x ∈ c :: kept, IsSat Sat (((c :: kept).erase x) ++ rest) := by
        intro x hx
        cases hx with
        | head =>
          rw [erase_cons_self]
          exact hsat_drop
        | tail _ hx_kept =>
          have hne : c ≠ x := fun h => hc_not_in_kept (h ▸ hx_kept)
          rw [erase_cons_of_ne hne]
          have hsat_prev : IsSat Sat ((kept.erase x) ++ c :: rest) := hmin x hx_kept
          have hsub : Subset ((c :: kept.erase x) ++ rest) ((kept.erase x) ++ c :: rest) := by
            intro y hy
            simp only [List.cons_append, List.mem_cons, List.mem_append] at hy ⊢
            rcases hy with rfl | hyk | hyr
            · exact Or.inr (Or.inl rfl)
            · exact Or.inl hyk
            · exact Or.inr (Or.inr hyr)
          exact sat_antitone hsub hsat_prev
      exact ih (c :: kept) hunsat' hmin'
    · simp only [htest]
      have hunsat_drop : IsUnsat Sat (kept ++ rest) := by
        intro hsat
        exact htest ((horacle _).mpr hsat)
      have hmin' : ∀ x ∈ kept, IsSat Sat ((kept.erase x) ++ rest) := by
        intro x hx
        have hsat_prev : IsSat Sat ((kept.erase x) ++ c :: rest) := hmin x hx
        have hsub : Subset ((kept.erase x) ++ rest) ((kept.erase x) ++ c :: rest) := by
          intro y hy
          simp only [List.mem_append] at hy ⊢
          rcases hy with hyk | hyr
          · exact Or.inl hyk
          · exact Or.inr (List.Mem.tail c hyr)
        exact sat_antitone hsub hsat_prev
      exact ih kept hunsat_drop hmin'

/--
  Theorem 1 (UNSAT Preservation): Given a sound & complete SAT oracle and an UNSAT seed `S`,
  `shrinkMus` always returns an UNSAT subset `U ⊆ S`.
-/
theorem shrinkMus_preserves_unsat {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S : CSet Constraint}
    (hunsat : IsUnsat Sat S) :
    IsUnsat Sat (shrinkMus oracle S) ∧ Subset (shrinkMus oracle S) S := by
  have hmus : IsMus Sat (shrinkMus oracle S) :=
    shrinkMusAux_invariant horacle [] S (by simpa using hunsat) (by intro x hx; cases hx)
  exact ⟨hmus.1, shrinkMus_subset oracle S⟩

/--
  Theorem 2 (MUS Minimality): Every element kept in the output of `shrinkMus` is strictly
  necessary — removing it restores satisfiability.
-/
theorem shrinkMus_is_minimal {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S : CSet Constraint}
    (hunsat : IsUnsat Sat S) :
    ∀ c ∈ shrinkMus oracle S, IsSat Sat ((shrinkMus oracle S).erase c) := by
  have hmus : IsMus Sat (shrinkMus oracle S) :=
    shrinkMusAux_invariant horacle [] S (by simpa using hunsat) (by intro x hx; cases hx)
  exact hmus.2

/-- Combined MUS Soundness: `shrinkMus` produces a true MUS subset of `S`. -/
theorem shrinkMus_is_mus {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S : CSet Constraint}
    (hunsat : IsUnsat Sat S) :
    IsMus Sat (shrinkMus oracle S) ∧ Subset (shrinkMus oracle S) S :=
  ⟨shrinkMusAux_invariant horacle [] S (by simpa using hunsat) (by intro x hx; cases hx),
   shrinkMus_subset oracle S⟩

/-- Strict-subset MUS minimality of `shrinkMus` output. -/
theorem shrinkMus_is_mus_strict {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S : CSet Constraint}
    (hunsat : IsUnsat Sat S) :
    IsMusStrict Sat (shrinkMus oracle S) :=
  isMus_implies_isMusStrict (shrinkMus_is_mus horacle hunsat).1

/-- Output of `shrinkMus` is automatically duplicate-free, even if `S` contained duplicates. -/
theorem shrinkMus_nodup {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S : CSet Constraint}
    (hunsat : IsUnsat Sat S) :
    (shrinkMus oracle S).Nodup :=
  mus_nodup (shrinkMus_is_mus horacle hunsat).1


-- ==========================================================================
-- Section 6: MARCO Dual MSS Grower (`growMss`) & Map-Blocking Soundness
-- ==========================================================================

/--
  MARCO `grow`: greedily extends a SAT seed `acc` with candidate constraints from `rem`
  whenever adding a candidate preserves satisfiability, yielding a Maximal Satisfiable Subset (MSS).
-/
def growMssAux {Constraint : Type}
    (oracle : CSet Constraint → Bool)
    (acc : CSet Constraint) : CSet Constraint → CSet Constraint
  | [] => acc
  | c :: rest =>
      if oracle (c :: acc) then
        growMssAux oracle (c :: acc) rest
      else
        growMssAux oracle acc rest

/-- Executable MSS grower relative to universe `U` starting from a SAT seed `S`. -/
def growMss {Constraint : Type}
    (oracle : CSet Constraint → Bool) (S U : CSet Constraint) : CSet Constraint :=
  growMssAux oracle S U

theorem growMssAux_subset_acc {Constraint : Type}
    (oracle : CSet Constraint → Bool) (acc rem : CSet Constraint) :
    Subset acc (growMssAux oracle acc rem) := by
  induction rem generalizing acc with
  | nil => exact subset_refl acc
  | cons c rest ih =>
    simp only [growMssAux]
    split
    · intro x hx
      exact ih (c :: acc) x (List.Mem.tail c hx)
    · exact ih acc

theorem growMssAux_subset_union {Constraint : Type}
    (oracle : CSet Constraint → Bool) (acc rem : CSet Constraint) :
    Subset (growMssAux oracle acc rem) (acc ++ rem) := by
  induction rem generalizing acc with
  | nil =>
    simp only [growMssAux, List.append_nil]
    exact subset_refl acc
  | cons c rest ih =>
    simp only [growMssAux]
    split
    · intro x hx
      have hx' := ih (c :: acc) x hx
      simp only [List.cons_append, List.mem_cons, List.mem_append] at hx' ⊢
      rcases hx' with rfl | hacc | hrest
      · exact Or.inr (Or.inl rfl)
      · exact Or.inl hacc
      · exact Or.inr (Or.inr hrest)
    · intro x hx
      have hx' := ih acc x hx
      simp only [List.mem_append] at hx' ⊢
      rcases hx' with hacc | hrest
      · exact Or.inl hacc
      · exact Or.inr (List.Mem.tail c hrest)

private theorem growMssAux_invariant {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    (acc rem : CSet Constraint)
    (hsat : IsSat Sat acc) :
    IsSat Sat (growMssAux oracle acc rem) ∧
    ∀ c ∈ rem, c ∉ growMssAux oracle acc rem → IsUnsat Sat (c :: growMssAux oracle acc rem) := by
  induction rem generalizing acc with
  | nil =>
    simp only [growMssAux]
    exact ⟨hsat, fun _ h => by cases h⟩
  | cons c rest ih =>
    simp only [growMssAux]
    by_cases htest : oracle (c :: acc) = true
    · simp only [htest, ↓reduceIte]
      have hsat' : IsSat Sat (c :: acc) := (horacle _).mp htest
      rcases ih (c :: acc) hsat' with ⟨hsat_res, hmax_rest⟩
      refine ⟨hsat_res, ?_⟩
      intro x hx hx_not
      cases hx with
      | head =>
        have hc_in : c ∈ growMssAux oracle (c :: acc) rest :=
          growMssAux_subset_acc oracle (c :: acc) rest c (List.Mem.head acc)
        exact absurd hc_in hx_not
      | tail _ hx_rest =>
        exact hmax_rest x hx_rest hx_not
    · simp only [htest]
      have hunsat_c : IsUnsat Sat (c :: acc) := by
        intro hsat_c
        exact htest ((horacle _).mpr hsat_c)
      rcases ih acc hsat with ⟨hsat_res, hmax_rest⟩
      refine ⟨hsat_res, ?_⟩
      intro x hx hx_not
      cases hx with
      | head =>
        have hsub : Subset (c :: acc) (c :: growMssAux oracle acc rest) := by
          intro y hy
          cases hy with
          | head => exact List.Mem.head _
          | tail _ hy_acc =>
            exact List.Mem.tail c (growMssAux_subset_acc oracle acc rest y hy_acc)
        exact unsat_monotone hsub hunsat_c
      | tail _ hx_rest =>
        exact hmax_rest x hx_rest hx_not

/-- `growMss` returns a Maximal Satisfiable Subset (MSS) of `U` extending the SAT seed `S ⊆ U`. -/
theorem growMss_is_mss {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {oracle : CSet Constraint → Bool}
    (horacle : OracleSoundComplete Sat oracle)
    {S U : CSet Constraint}
    (hsub : Subset S U)
    (hsat : IsSat Sat S) :
    IsMss Sat U (growMss oracle S U) ∧ Subset S (growMss oracle S U) := by
  rcases growMssAux_invariant horacle S U hsat with ⟨hsat_res, hmax⟩
  refine ⟨⟨?_, hsat_res, hmax⟩, growMssAux_subset_acc oracle S U⟩
  intro x hx
  have hx' := growMssAux_subset_union oracle S U x hx
  simp only [List.mem_append] at hx'
  rcases hx' with hxS | hxU
  · exact hsub x hxS
  · exact hxU

/--
  MARCO `blockUp` Soundness: Blocking all supersets of an UNSAT core/MUS `U` never misses
  any SAT subset and never misses any distinct MUS (no strict superset of `U` can be a MUS).
-/
theorem marco_block_up_sound {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {U S : CSet Constraint}
    (hunsat : IsUnsat Sat U) (hstrict : StrictSubset U S) :
    IsUnsat Sat S ∧ ¬ IsMus Sat S := by
  refine ⟨unsat_monotone hstrict.1 hunsat, ?_⟩
  intro hmus
  have hstrict_mus := isMus_implies_isMusStrict hmus
  exact hunsat (hstrict_mus.2 U hstrict)

/--
  MARCO `blockDown` Soundness: Blocking all subsets of a SAT set/MSS `M` never misses
  any UNSAT subset or any MUS.
-/
theorem marco_block_down_sound {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop} {M S : CSet Constraint}
    (hsat : IsSat Sat M) (hsub : Subset S M) :
    IsSat Sat S ∧ ¬ IsMus Sat S := by
  have hsatS : IsSat Sat S := sat_antitone hsub hsat
  exact ⟨hsatS, fun hmus => hmus.1 hsatS⟩


-- ==========================================================================
-- Section 7: Counterexample Witness Refutation Soundness
-- ==========================================================================

/--
  Theorem 3 (Counterexample Witness Refutation Soundness):
  If a concrete witness model `M` satisfies all `premises` and refutes `spec` (`¬ Sat M spec`),
  then `spec` is NOT a semantic consequence of `premises` (zero false-positive counterexamples).
-/
theorem counterexample_witness_sound {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {premises : CSet Constraint} {spec : Constraint}
    {M : Witness Model}
    (hprem : SatisfiesSet Sat M premises)
    (hrefute : refutesSpec Sat M spec) :
    ¬ SemanticConsequence Sat premises spec := by
  intro hcons
  exact hrefute (hcons M hprem)

/-- Counterexample monotonicity: a counterexample for `premises₂` also refutes any weaker `premises₁ ⊆ premises₂`. -/
theorem counterexample_witness_antitone_premises {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {premises₁ premises₂ : CSet Constraint} {spec : Constraint}
    {M : Witness Model}
    (hsub : Subset premises₁ premises₂)
    (hprem₂ : SatisfiesSet Sat M premises₂)
    (hrefute : refutesSpec Sat M spec) :
    ¬ SemanticConsequence Sat premises₁ spec :=
  counterexample_witness_sound (fun c hc => hprem₂ c (hsub c hc)) hrefute

/--
  Classical completeness of counterexample witnesses:
  `spec` fails to follow from `premises` iff there exists a concrete counterexample witness.
-/
theorem not_consequence_iff_exists_witness {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {premises : CSet Constraint} {spec : Constraint} :
    (¬ SemanticConsequence Sat premises spec) ↔
    (∃ M : Witness Model, SatisfiesSet Sat M premises ∧ refutesSpec Sat M spec) := by
  constructor
  · intro hnot
    exact Classical.byContradiction fun hno =>
      hnot fun M hM =>
        Classical.byContradiction fun hnspec =>
          hno ⟨M, hM, hnspec⟩
  · rintro ⟨M, hM, href⟩
    exact counterexample_witness_sound hM href

/--
  Dual UNSAT Refutation Soundness (SMT proof-by-contradiction bridge):
  If `negSpec` semantically negates `spec` and `negSpec :: premises` is UNSAT,
  then `spec` is a semantic consequence of `premises`.
-/
theorem unsat_refutation_implies_consequence {Constraint Model : Type}
    {Sat : Model → Constraint → Prop}
    {premises : CSet Constraint} {spec negSpec : Constraint}
    (hneg : ∀ M : Model, Sat M negSpec ↔ ¬ Sat M spec)
    (hunsat : IsUnsat Sat (negSpec :: premises)) :
    SemanticConsequence Sat premises spec := by
  intro M hM
  exact Classical.byContradiction fun hnspec =>
    hunsat ⟨M, fun c hc => by
      cases hc with
      | head => exact (hneg M).mpr hnspec
      | tail _ hcp => exact hM c hcp⟩

/--
  MUS Explanation Soundness for Specification Verification:
  Given a MUS `U` of `negSpec :: premises`:
    * If `negSpec ∈ U`, then `U.erase negSpec` is a minimal sufficient subset of premises
      that entails `spec`, and dropping ANY premise from `U.erase negSpec` yields a
      counterexample witness refuting `spec`!
    * If `negSpec ∉ U`, then `U` is a minimal contradictory subset of `premises` alone
      (vacuous truth / inconsistent specification premises).
-/
theorem mus_explains_consequence {Constraint Model : Type} [DecidableEq Constraint]
    {Sat : Model → Constraint → Prop}
    {premises : CSet Constraint} {spec negSpec : Constraint}
    {U : CSet Constraint}
    (hneg : ∀ M : Model, Sat M negSpec ↔ ¬ Sat M spec)
    (hmus : IsMus Sat U)
    (hsub : Subset U (negSpec :: premises)) :
    (negSpec ∈ U →
      SemanticConsequence Sat (U.erase negSpec) spec ∧
      ∀ p ∈ U.erase negSpec, ¬ SemanticConsequence Sat ((U.erase negSpec).erase p) spec) ∧
    (negSpec ∉ U →
      Subset U premises ∧ IsUnsat Sat U) := by
  constructor
  · intro hneg_in
    have hcons : SemanticConsequence Sat (U.erase negSpec) spec := by
      apply unsat_refutation_implies_consequence hneg
      have hsub_u : Subset U (negSpec :: U.erase negSpec) := by
        intro c hc
        by_cases hcn : c = negSpec
        · subst hcn; exact List.Mem.head _
        · exact List.Mem.tail _ (mem_erase_of_ne hcn hc)
      exact unsat_monotone hsub_u hmus.1
    refine ⟨hcons, ?_⟩
    intro p hp_in
    have hp_U : p ∈ U := mem_of_mem_erase hp_in
    have hp_ne_neg : p ≠ negSpec := by
      intro heq
      subst heq
      exact not_mem_erase_of_nodup (mus_nodup hmus) hp_in
    rcases hmus.2 p hp_U with ⟨M, hM⟩
    have hM_neg : Sat M negSpec := hM negSpec (mem_erase_of_ne hp_ne_neg.symm hneg_in)
    have hM_refute : refutesSpec Sat M spec := (hneg M).mp hM_neg
    apply counterexample_witness_sound _ hM_refute
    intro c hc
    have hc_not_p : c ≠ p := by
      intro heq
      subst heq
      have hnodup_e : (U.erase negSpec).Nodup :=
        List.Nodup.erase negSpec (mus_nodup hmus)
      exact not_mem_erase_of_nodup hnodup_e hc
    exact hM c (mem_erase_of_ne hc_not_p (mem_of_mem_erase (mem_of_mem_erase hc)))
  · intro hneg_not_in
    refine ⟨?_, hmus.1⟩
    intro c hc
    have hc' := hsub c hc
    cases hc' with
    | head => exact absurd hc hneg_not_in
    | tail _ hcp => exact hcp


-- ==========================================================================
-- Section 8: Concrete Executable Instantiation (Finite Propositional Atoms)
-- ==========================================================================

namespace ConcreteDemo

/-- Propositional literal over 3 Boolean variables `{0, 1, 2}`: `(varId, polarity)`. -/
structure Lit where
  var : Fin 3
  pol : Bool
  deriving DecidableEq, Repr

/-- A concrete model is a truth assignment `Fin 3 → Bool`. -/
abbrev PropModel := Fin 3 → Bool

/-- Decidable satisfaction of a literal. -/
def propSatBool (M : PropModel) (l : Lit) : Bool :=
  M l.var == l.pol

def propSat (M : PropModel) (l : Lit) : Prop :=
  propSatBool M l = true

/-- All 8 truth assignments over `Fin 3`. -/
def allModels : List PropModel :=
  [ fun v => match v with | ⟨0, _⟩ => false | ⟨1, _⟩ => false | ⟨2, _⟩ => false,
    fun v => match v with | ⟨0, _⟩ => false | ⟨1, _⟩ => false | ⟨2, _⟩ => true,
    fun v => match v with | ⟨0, _⟩ => false | ⟨1, _⟩ => true  | ⟨2, _⟩ => false,
    fun v => match v with | ⟨0, _⟩ => false | ⟨1, _⟩ => true  | ⟨2, _⟩ => true,
    fun v => match v with | ⟨0, _⟩ => true  | ⟨1, _⟩ => false | ⟨2, _⟩ => false,
    fun v => match v with | ⟨0, _⟩ => true  | ⟨1, _⟩ => false | ⟨2, _⟩ => true,
    fun v => match v with | ⟨0, _⟩ => true  | ⟨1, _⟩ => true  | ⟨2, _⟩ => false,
    fun v => match v with | ⟨0, _⟩ => true  | ⟨1, _⟩ => true  | ⟨2, _⟩ => true ]

/-- Executable SAT oracle over `Fin 3` literals. -/
def propOracle (S : CSet Lit) : Bool :=
  allModels.any (fun M => S.all (propSatBool M))

/-- Example UNSAT seed: `[x₀, x₁, ¬x₀, x₂]` has unique MUS `{x₀, ¬x₀}`. -/
def x0  : Lit := ⟨⟨0, by decide⟩, true⟩
def nx0 : Lit := ⟨⟨0, by decide⟩, false⟩
def x1  : Lit := ⟨⟨1, by decide⟩, true⟩
def x2  : Lit := ⟨⟨2, by decide⟩, true⟩

def demoSeed : CSet Lit := [x0, x1, nx0, x2]

/-- Machine-checked evaluation: `shrinkMus` extracts `[nx0, x0]` (exact 2-element MUS). -/
theorem demo_shrinkMus_result :
    shrinkMus propOracle demoSeed = [nx0, x0] := by
  decide

end ConcreteDemo

end Gift31.MarcoMus


-- ==========================================================================
-- Section 9: Axiom Verification (`#print axioms`)
-- ==========================================================================

#print axioms Gift31.MarcoMus.sat_antitone
#print axioms Gift31.MarcoMus.unsat_monotone
#print axioms Gift31.MarcoMus.mus_nodup
#print axioms Gift31.MarcoMus.isMus_implies_isMusStrict
#print axioms Gift31.MarcoMus.isMusStrict_implies_isMus
#print axioms Gift31.MarcoMus.shrinkMus_subset
#print axioms Gift31.MarcoMus.shrinkMus_preserves_unsat
#print axioms Gift31.MarcoMus.shrinkMus_is_minimal
#print axioms Gift31.MarcoMus.shrinkMus_is_mus
#print axioms Gift31.MarcoMus.shrinkMus_is_mus_strict
#print axioms Gift31.MarcoMus.shrinkMus_nodup
#print axioms Gift31.MarcoMus.growMss_is_mss
#print axioms Gift31.MarcoMus.marco_block_up_sound
#print axioms Gift31.MarcoMus.marco_block_down_sound
#print axioms Gift31.MarcoMus.counterexample_witness_sound
#print axioms Gift31.MarcoMus.counterexample_witness_antitone_premises
#print axioms Gift31.MarcoMus.not_consequence_iff_exists_witness
#print axioms Gift31.MarcoMus.unsat_refutation_implies_consequence
#print axioms Gift31.MarcoMus.mus_explains_consequence
#print axioms Gift31.MarcoMus.ConcreteDemo.demo_shrinkMus_result
