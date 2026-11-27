-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-
  Gift41_HaltingRiceDiagonalizationLaw1.lean
  ==============================================================================
  Gift's Fundamental Law #1 (Machine-Checked Computability Limits):
    1. Lawvere Fixed-Point Theorem & Cantor Diagonalization
    2. Abstract Computability Model (Turing / Kleene Indexing)
    3. Turing's Halting Problem Undecidability
    4. Rice's Theorem (Semantic & Extensional Forms)
    5. Sound-Implies-Incomplete Corollary & 3-Valued Verifier Unknown Theorem
       (Mathematical Justification for Gift's `--strict` vs `dev` + Wall 2)

  Pure Lean 4.36.0 core (no Mathlib), 0 `sorry`, 0 custom `axiom`, 0 `admit`.
-/

namespace Gift41

/-! ## Section 1: Lawvere Fixed-Point Theorem & Cantor Diagonalization -/

/-- **Lawvere's Fixed-Point Theorem** (point-surjective form):
    If `f : α → (α → β)` is surjective, then every endomorphism `g : β → β`
    has a fixed point `b` with `g b = b`. -/
theorem lawvere_fixed_point {α : Type u} {β : Type v}
    (f : α → (α → β))
    (hSurj : ∀ h : α → β, ∃ a : α, f a = h)
    (g : β → β) :
    ∃ b : β, g b = b := by
  let diag : α → β := fun a => g (f a a)
  obtain ⟨a₀, ha₀⟩ := hSurj diag
  refine ⟨f a₀ a₀, ?_⟩
  have hEq : f a₀ a₀ = g (f a₀ a₀) := congrFun ha₀ a₀
  exact hEq.symm

/-- Boolean negation has no fixed point. -/
theorem bool_not_no_fixed_point (b : Bool) : (!b) ≠ b := by
  cases b <;> decide

/-- **Cantor's Theorem** (Boolean characteristic-function form):
    For any type `α`, there is no surjection `f : α → (α → Bool)`. -/
theorem cantor_no_surjection {α : Type u} :
    ¬ ∃ f : α → (α → Bool), ∀ g : α → Bool, ∃ a : α, f a = g := by
  rintro ⟨f, hSurj⟩
  obtain ⟨b, hb⟩ := lawvere_fixed_point f hSurj (fun x => !x)
  exact bool_not_no_fixed_point b hb

/-- **Cantor's Theorem** (Propositional powerset form):
    For any type `α`, there is no surjection `f : α → (α → Prop)`. -/
theorem cantor_prop_no_surjection {α : Type u} :
    ¬ ∃ f : α → (α → Prop), ∀ g : α → Prop, ∃ a : α, f a = g := by
  rintro ⟨f, hSurj⟩
  let diag : α → Prop := fun a => ¬ f a a
  obtain ⟨a₀, ha₀⟩ := hSurj diag
  have hEq : f a₀ a₀ = ¬ f a₀ a₀ := congrFun ha₀ a₀
  have hNot : ¬ f a₀ a₀ := fun h => (hEq ▸ h) h
  exact hNot (hEq.symm ▸ hNot)

/-- Specialization of Cantor's theorem to `Nat`:
    the set of total boolean predicates `Nat → Bool` is uncountable. -/
theorem cantor_nat_uncountable :
    ¬ ∃ f : Nat → (Nat → Bool), ∀ g : Nat → Bool, ∃ n : Nat, f n = g :=
  cantor_no_surjection

/-! ## Section 2: Abstract Computability Model (Turing / Kleene Indexing) -/

/-- Gödel / Kleene program indices. -/
abbrev Prog : Type := Nat

/-- Denotational partial-function semantics of a program on `Nat`.
    `some v` represents termination with output `v`; `none` represents divergence. -/
abbrev Sem : Type := Nat → Option Nat

/-- Abstract Universal Computability Model (Turing / Kleene acceptable indexing):
    - `eval p x` is the partial evaluation of program `p` on input `x`.
    - `p_div` is an everywhere-diverging program (`∀ x, eval p_div x = none`).
    - `diag_closure` captures closure under diagonal self-application: for any
      total boolean decider `D : Prog → Nat → Bool`, there exists a program `p_diag`
      that halts on `x` iff `D x x = false`.
    - `reduce` / `reduce_spec` captures Kleene's s-m-n / Rice reduction: for any
      target program `p_target` and program `e`, `reduce p_target e` behaves like
      `p_target` if `e` halts on `e`, and diverges (`none`) otherwise. -/
structure ComputabilityModel where
  eval : Prog → Nat → Option Nat
  p_div : Prog
  p_div_spec : ∀ x : Nat, eval p_div x = none
  diag_closure : ∀ D : Prog → Nat → Bool,
    ∃ p_diag : Prog, ∀ x : Nat, (eval p_diag x).isSome = true ↔ D x x = false
  reduce : Prog → Prog → Prog
  reduce_spec : ∀ (p_target e x : Nat),
    ((eval e e).isSome = true → eval (reduce p_target e) x = eval p_target x) ∧
    ((eval e e).isSome = false → eval (reduce p_target e) x = none)

namespace ComputabilityModel

/-- Denotational semantics of program `p` in model `M`. -/
def sem (M : ComputabilityModel) (p : Prog) : Sem :=
  M.eval p

/-- Program `p` halts on input `x` iff `M.eval p x` returns `some _`. -/
def Halts (M : ComputabilityModel) (p : Prog) (x : Nat) : Prop :=
  (M.eval p x).isSome = true

/-- Program `p` diverges on input `x` iff `M.eval p x = none`. -/
def Diverges (M : ComputabilityModel) (p : Prog) (x : Nat) : Prop :=
  (M.eval p x).isSome = false

/-- Extensional semantic equivalence of two programs. -/
def SemEquiv (M : ComputabilityModel) (p q : Prog) : Prop :=
  ∀ x : Nat, M.eval p x = M.eval q x

/-- `Halts` and `Diverges` are exact complements. -/
theorem halts_iff_not_diverges (M : ComputabilityModel) (p : Prog) (x : Nat) :
    M.Halts p x ↔ ¬ M.Diverges p x := by
  unfold Halts Diverges
  cases h : (M.eval p x).isSome <;> simp

/-- `p_div` diverges on every input. -/
theorem p_div_diverges (M : ComputabilityModel) (x : Nat) :
    M.Diverges M.p_div x := by
  unfold Diverges
  rw [M.p_div_spec x]
  rfl

/-- Reduction lemma matching Kleene's Rice reduction:
    `M.reduce p_yes e` is semantically equivalent to `p_yes` when `e` halts on `e`,
    and semantically equivalent to `M.p_div` (diverges everywhere) otherwise. -/
theorem reduce_sem_cases (M : ComputabilityModel) (p_yes e : Prog) :
    (M.Halts e e → M.SemEquiv (M.reduce p_yes e) p_yes) ∧
    (M.Diverges e e → M.SemEquiv (M.reduce p_yes e) M.p_div) := by
  constructor
  · intro hHalt x
    exact (M.reduce_spec p_yes e x).1 hHalt
  · intro hDiv x
    rw [(M.reduce_spec p_yes e x).2 hDiv, M.p_div_spec x]

/-- Functional-extensionality version of `reduce_sem_cases`. -/
theorem reduce_sem_eq (M : ComputabilityModel) (p_yes e : Prog) :
    (M.Halts e e → M.sem (M.reduce p_yes e) = M.sem p_yes) ∧
    (M.Diverges e e → M.sem (M.reduce p_yes e) = M.sem M.p_div) := by
  constructor
  · intro hHalt
    funext x
    exact (M.reduce_sem_cases p_yes e).1 hHalt x
  · intro hDiv
    funext x
    exact (M.reduce_sem_cases p_yes e).2 hDiv x

end ComputabilityModel

/-! ## Section 3: Turing's Halting Problem Undecidability -/

/-- A total decider `H : Prog → Nat → Bool` decides the general Halting Problem. -/
def DecidesHalting (M : ComputabilityModel) (H : Prog → Nat → Bool) : Prop :=
  ∀ (p : Prog) (x : Nat), H p x = true ↔ M.Halts p x

/-- A total decider `H : Prog → Bool` decides the Self-Halting Problem (`eval p p` halts). -/
def DecidesSelfHalting (M : ComputabilityModel) (H : Prog → Bool) : Prop :=
  ∀ p : Prog, H p = true ↔ M.Halts p p

/-- **Self-Halting Problem Undecidability**:
    No total decider `H : Prog → Bool` can decide whether `M.eval p p` halts. -/
theorem self_halting_undecidable (M : ComputabilityModel) :
    ¬ ∃ H : Prog → Bool, DecidesSelfHalting M H := by
  rintro ⟨H, hH⟩
  let D : Prog → Nat → Bool := fun p _ => H p
  obtain ⟨p_diag, hp_diag⟩ := M.diag_closure D
  have h1 : M.Halts p_diag p_diag ↔ H p_diag = false := hp_diag p_diag
  have h2 : H p_diag = true ↔ M.Halts p_diag p_diag := hH p_diag
  cases hVal : H p_diag
  · have hHalt : M.Halts p_diag p_diag := h1.mpr hVal
    have hTrue : H p_diag = true := h2.mpr hHalt
    rw [hVal] at hTrue
    cases hTrue
  · have hHalt : M.Halts p_diag p_diag := h2.mp hVal
    have hFalse : H p_diag = false := h1.mp hHalt
    rw [hVal] at hFalse
    cases hFalse

/-- **Turing's Halting Problem Undecidability**:
    No total decider `H : Prog → Nat → Bool` can decide whether `M.eval p x` halts
    for all programs `p` and inputs `x`. -/
theorem halting_undecidable (M : ComputabilityModel) :
    ¬ ∃ H : Prog → Nat → Bool, DecidesHalting M H := by
  rintro ⟨H, hH⟩
  apply self_halting_undecidable M
  refine ⟨fun p => H p p, ?_⟩
  intro p
  exact hH p p

/-! ## Section 4: Rice's Theorem (Undecidability of Non-Trivial Semantic Properties) -/

/-- A semantic property `P : Sem → Prop` is non-trivial iff at least one program
    satisfies it and at least one program does not. -/
def NonTrivial (M : ComputabilityModel) (P : Sem → Prop) : Prop :=
  (∃ p_yes : Prog, P (M.sem p_yes)) ∧ (∃ p_no : Prog, ¬ P (M.sem p_no))

/-- A total decider `V : Prog → Bool` decides the semantic property `P`. -/
def DecidesSemProp (M : ComputabilityModel) (P : Sem → Prop) (V : Prog → Bool) : Prop :=
  ∀ p : Prog, V p = true ↔ P (M.sem p)

/-- **Rice's Theorem**:
    No total decider `V : Prog → Bool` can decide any non-trivial semantic property `P`
    of program denotations `M.sem p`. -/
theorem rice_theorem (M : ComputabilityModel) (P : Sem → Prop)
    (hNT : NonTrivial M P) :
    ¬ ∃ V : Prog → Bool, DecidesSemProp M P V := by
  rintro ⟨V, hV⟩
  rcases hNT with ⟨⟨p_yes, hYes⟩, ⟨p_no, hNo⟩⟩
  cases hDiv : V M.p_div
  · -- Case 1: `V M.p_div = false`, so `¬ P (M.sem M.p_div)`.
    -- Reduce self-halting of `e` to `P (M.sem (M.reduce p_yes e))`.
    apply self_halting_undecidable M
    refine ⟨fun e => V (M.reduce p_yes e), ?_⟩
    intro e
    dsimp only
    constructor
    · intro hTrue
      have hP : P (M.sem (M.reduce p_yes e)) := (hV _).mp hTrue
      cases hEval : (M.eval e e).isSome
      · have hEq : M.sem (M.reduce p_yes e) = M.sem M.p_div :=
          (M.reduce_sem_eq p_yes e).2 hEval
        rw [hEq] at hP
        have hDivTrue : V M.p_div = true := (hV M.p_div).mpr hP
        rw [hDiv] at hDivTrue
        cases hDivTrue
      · exact hEval
    · intro hHalt
      have hEq : M.sem (M.reduce p_yes e) = M.sem p_yes :=
        (M.reduce_sem_eq p_yes e).1 hHalt
      apply (hV _).mpr
      rw [hEq]
      exact hYes
  · -- Case 2: `V M.p_div = true`, so `P (M.sem M.p_div)`.
    -- Reduce self-halting of `e` to `¬ P (M.sem (M.reduce p_no e))`.
    have hPDiv : P (M.sem M.p_div) := (hV M.p_div).mp hDiv
    apply self_halting_undecidable M
    refine ⟨fun e => !(V (M.reduce p_no e)), ?_⟩
    intro e
    dsimp only
    constructor
    · intro hNotTrue
      have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · rw [h] at hNotTrue; cases hNotTrue
      cases hEval : (M.eval e e).isSome
      · have hEq : M.sem (M.reduce p_no e) = M.sem M.p_div :=
          (M.reduce_sem_eq p_no e).2 hEval
        have hP : P (M.sem (M.reduce p_no e)) := hEq.symm ▸ hPDiv
        have hVTrue : V (M.reduce p_no e) = true := (hV _).mpr hP
        rw [hVFalse] at hVTrue
        cases hVTrue
      · exact hEval
    · intro hHalt
      have hEq : M.sem (M.reduce p_no e) = M.sem p_no :=
        (M.reduce_sem_eq p_no e).1 hHalt
      have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · exfalso
          have hP : P (M.sem (M.reduce p_no e)) := (hV _).mp h
          rw [hEq] at hP
          exact hNo hP
      rw [hVFalse]
      rfl

/-- An extensional property on program indices `Prog → Prop` respects `SemEquiv`. -/
def Extensional (M : ComputabilityModel) (Q : Prog → Prop) : Prop :=
  ∀ p q : Prog, M.SemEquiv p q → (Q p ↔ Q q)

/-- **Rice's Theorem (Axiom-Free Extensional Form)**:
    Directly on `Q : Prog → Prop` respecting `M.SemEquiv`, without even invoking `funext`. -/
theorem rice_theorem_extensional (M : ComputabilityModel) (Q : Prog → Prop)
    (hExt : Extensional M Q)
    (hYes : ∃ p_yes : Prog, Q p_yes)
    (hNo : ∃ p_no : Prog, ¬ Q p_no) :
    ¬ ∃ V : Prog → Bool, ∀ p : Prog, V p = true ↔ Q p := by
  rintro ⟨V, hV⟩
  rcases hYes with ⟨p_yes, hp_yes⟩
  rcases hNo with ⟨p_no, hp_no⟩
  cases hDiv : V M.p_div
  · apply self_halting_undecidable M
    refine ⟨fun e => V (M.reduce p_yes e), ?_⟩
    intro e
    dsimp only
    constructor
    · intro hTrue
      have hQ : Q (M.reduce p_yes e) := (hV _).mp hTrue
      cases hEval : (M.eval e e).isSome
      · have hEqv : M.SemEquiv (M.reduce p_yes e) M.p_div :=
          (M.reduce_sem_cases p_yes e).2 hEval
        have hQDiv : Q M.p_div := (hExt _ _ hEqv).mp hQ
        have hDivTrue : V M.p_div = true := (hV M.p_div).mpr hQDiv
        rw [hDiv] at hDivTrue
        cases hDivTrue
      · exact hEval
    · intro hHalt
      have hEqv : M.SemEquiv (M.reduce p_yes e) p_yes :=
        (M.reduce_sem_cases p_yes e).1 hHalt
      exact (hV _).mpr ((hExt _ _ hEqv).mpr hp_yes)
  · have hQDiv : Q M.p_div := (hV M.p_div).mp hDiv
    apply self_halting_undecidable M
    refine ⟨fun e => !(V (M.reduce p_no e)), ?_⟩
    intro e
    dsimp only
    constructor
    · intro hNotTrue
      have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · rw [h] at hNotTrue; cases hNotTrue
      cases hEval : (M.eval e e).isSome
      · have hEqv : M.SemEquiv (M.reduce p_no e) M.p_div :=
          (M.reduce_sem_cases p_no e).2 hEval
        have hQ : Q (M.reduce p_no e) := (hExt _ _ hEqv).mpr hQDiv
        have hVTrue : V (M.reduce p_no e) = true := (hV _).mpr hQ
        rw [hVFalse] at hVTrue
        cases hVTrue
      · exact hEval
    · intro hHalt
      have hEqv : M.SemEquiv (M.reduce p_no e) p_no :=
        (M.reduce_sem_cases p_no e).1 hHalt
      have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · exfalso
          exact hp_no ((hExt _ _ hEqv).mp ((hV _).mp h))
      rw [hVFalse]
      rfl

/-! ## Section 5: Gift Wall 1/2 Justification — Sound Static Verifiers Must Be Incomplete -/

/-- A terminating static verifier `verify : Prog → Bool` is **sound** for a semantic
    safety property `Safe : Sem → Prop` if `verify p = true` guarantees `Safe (M.sem p)`. -/
def SoundVerifier (M : ComputabilityModel) (Safe : Sem → Prop) (verify : Prog → Bool) : Prop :=
  ∀ p : Prog, verify p = true → Safe (M.sem p)

/-- A terminating static verifier `verify : Prog → Bool` is **complete** for `Safe`
    if every safe program is accepted (`verify p = true`). -/
def CompleteVerifier (M : ComputabilityModel) (Safe : Sem → Prop) (verify : Prog → Bool) : Prop :=
  ∀ p : Prog, Safe (M.sem p) → verify p = true

/-- **Constructive Incompleteness**:
    No sound, terminating static verifier can be complete for any non-trivial
    semantic safety property `Safe`. -/
theorem sound_verifier_not_complete (M : ComputabilityModel)
    (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe)
    (verify : Prog → Bool)
    (hSound : SoundVerifier M Safe verify) :
    ¬ CompleteVerifier M Safe verify := by
  intro hComp
  apply rice_theorem M Safe hNT
  refine ⟨verify, ?_⟩
  intro p
  exact ⟨hSound p, hComp p⟩

/-- **Gift Wall 1/2 Justification Corollary (`sound_incomplete_corollary`)**:
    For ANY non-trivial semantic safety property `Safe` and ANY sound, terminating
    static verifier `verify : Prog → Bool`, there MUST exist a genuinely safe program `p`
    on which `verify` returns `false` (unknown / unprovable).

    This mathematically justifies Gift's `--strict` vs `dev` + Wall 2 architecture:
    Wall 1 static verification can never be both sound and complete for non-trivial
    semantic properties, so honest systems must expose `unknown` (`--strict` reject
    or `dev` / Wall 2 guarded fallback / explicit proof certificates). -/
theorem sound_incomplete_corollary (M : ComputabilityModel)
    (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe)
    (verify : Prog → Bool)
    (hSound : SoundVerifier M Safe verify) :
    ∃ p : Prog, Safe (M.sem p) ∧ verify p = false := by
  apply Classical.byContradiction
  intro hNoWitness
  apply sound_verifier_not_complete M Safe hNT verify hSound
  intro p hSafe
  cases hVer : verify p
  · exfalso
    exact hNoWitness ⟨p, hSafe, hVer⟩
  · rfl

/-- Three-valued static verification verdict matching Gift's Wall 1 verifier. -/
inductive Verdict : Type where
  | proved  : Verdict
  | refuted : Verdict
  | unknown : Verdict
  deriving DecidableEq, Repr

/-- Soundness of a 3-valued static verifier:
    - `.proved` guarantees `Safe (M.sem p)`
    - `.refuted` guarantees `¬ Safe (M.sem p)` -/
def SoundVerdict3 (M : ComputabilityModel) (Safe : Sem → Prop) (v3 : Prog → Verdict) : Prop :=
  (∀ p : Prog, v3 p = .proved → Safe (M.sem p)) ∧
  (∀ p : Prog, v3 p = .refuted → ¬ Safe (M.sem p))

/-- **Three-Valued Verifier Mandatory-Unknown Theorem**:
    Every sound, terminating 3-valued static verifier for a non-trivial semantic
    property `Safe` MUST return `.unknown` on at least one program `p`. -/
theorem three_valued_verifier_must_return_unknown (M : ComputabilityModel)
    (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe)
    (v3 : Prog → Verdict)
    (hSound : SoundVerdict3 M Safe v3) :
    ∃ p : Prog, v3 p = .unknown := by
  apply Classical.byContradiction
  intro hNeverUnknown
  apply rice_theorem M Safe hNT
  refine ⟨fun p => match v3 p with | .proved => true | _ => false, ?_⟩
  intro p
  dsimp only
  constructor
  · intro hTrue
    cases hv : v3 p
    · exact hSound.1 p hv
    · rw [hv] at hTrue; cases hTrue
    · rw [hv] at hTrue; cases hTrue
  · intro hSafe
    cases hv : v3 p
    · rfl
    · exfalso; exact hSound.2 p hv hSafe
    · exfalso; exact hNeverUnknown ⟨p, hv⟩

/-! ## Section 6: Unified Packaging — Gift Fundamental Law #1 -/

/-- **Gift Fundamental Law #1 (Machine-Checked Computability Limits)**:
    Packs Cantor Diagonalization, Turing's Halting Problem Undecidability,
    Rice's Theorem, Sound-Implies-Incomplete Static Verification, and
    Mandatory-Unknown for 3-Valued Verifiers into a single certified theorem. -/
theorem gift_fundamental_law_1 (M : ComputabilityModel) :
    (¬ ∃ f : Nat → (Nat → Bool), ∀ g : Nat → Bool, ∃ n : Nat, f n = g) ∧
    (¬ ∃ H : Prog → Nat → Bool, DecidesHalting M H) ∧
    (∀ P : Sem → Prop, NonTrivial M P → ¬ ∃ V : Prog → Bool, DecidesSemProp M P V) ∧
    (∀ (Safe : Sem → Prop), NonTrivial M Safe →
      ∀ verify : Prog → Bool, SoundVerifier M Safe verify →
        ∃ p : Prog, Safe (M.sem p) ∧ verify p = false) ∧
    (∀ (Safe : Sem → Prop), NonTrivial M Safe →
      ∀ v3 : Prog → Verdict, SoundVerdict3 M Safe v3 →
        ∃ p : Prog, v3 p = .unknown) :=
  ⟨cantor_nat_uncountable,
   halting_undecidable M,
   fun P hNT => rice_theorem M P hNT,
   fun Safe hNT verify hSound => sound_incomplete_corollary M Safe hNT verify hSound,
   fun Safe hNT v3 hSound => three_valued_verifier_must_return_unknown M Safe hNT v3 hSound⟩

end Gift41

/-! ## Section 7: Axiom Audit (`#print axioms`) -/

#print axioms Gift41.lawvere_fixed_point
#print axioms Gift41.cantor_no_surjection
#print axioms Gift41.cantor_prop_no_surjection
#print axioms Gift41.cantor_nat_uncountable
#print axioms Gift41.self_halting_undecidable
#print axioms Gift41.halting_undecidable
#print axioms Gift41.rice_theorem
#print axioms Gift41.rice_theorem_extensional
#print axioms Gift41.sound_verifier_not_complete
#print axioms Gift41.sound_incomplete_corollary
#print axioms Gift41.three_valued_verifier_must_return_unknown
#print axioms Gift41.gift_fundamental_law_1
