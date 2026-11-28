-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! Gift41: Fundamental Law #1 — Lawvere/Cantor Diagonalization, Halting Undecidability,
    Rice's Theorem, Sound-Implies-Incomplete, and 3-Valued Verifier Mandatory-Unknown. -/

namespace Gift41

universe u v

/-! ## 1. Lawvere Fixed-Point & Cantor Diagonalization -/

theorem lawvere_fixed_point {α : Type u} {β : Type v}
    (f : α → (α → β)) (hSurj : ∀ h : α → β, ∃ a : α, f a = h) (g : β → β) :
    ∃ b : β, g b = b := by
  obtain ⟨a₀, ha₀⟩ := hSurj (fun a => g (f a a))
  exact ⟨f a₀ a₀, (congrFun ha₀ a₀).symm⟩

theorem cantor_no_surjection {α : Type u} :
    ¬ ∃ f : α → (α → Bool), ∀ g : α → Bool, ∃ a : α, f a = g := by
  rintro ⟨f, hSurj⟩
  obtain ⟨b, hb⟩ := lawvere_fixed_point f hSurj (fun x => !x)
  cases b <;> cases hb

/-! ## 2. Abstract Computability Model (Turing / Kleene Indexing) -/

abbrev Prog : Type := Nat
abbrev Sem : Type := Nat → Option Nat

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

def sem (M : ComputabilityModel) (p : Prog) : Sem := M.eval p
def Halts (M : ComputabilityModel) (p : Prog) (x : Nat) : Prop := (M.eval p x).isSome = true
def Diverges (M : ComputabilityModel) (p : Prog) (x : Nat) : Prop := (M.eval p x).isSome = false
def SemEquiv (M : ComputabilityModel) (p q : Prog) : Prop := ∀ x : Nat, M.eval p x = M.eval q x

theorem reduce_sem_cases (M : ComputabilityModel) (p_yes e : Prog) :
    (M.Halts e e → M.SemEquiv (M.reduce p_yes e) p_yes) ∧
    (M.Diverges e e → M.SemEquiv (M.reduce p_yes e) M.p_div) :=
  ⟨fun hHalt x => (M.reduce_spec p_yes e x).1 hHalt,
   fun hDiv x => by rw [(M.reduce_spec p_yes e x).2 hDiv, M.p_div_spec x]⟩

end ComputabilityModel

/-! ## 3. Turing's Halting Problem Undecidability -/

def DecidesHalting (M : ComputabilityModel) (H : Prog → Nat → Bool) : Prop :=
  ∀ (p : Prog) (x : Nat), H p x = true ↔ M.Halts p x

def DecidesSelfHalting (M : ComputabilityModel) (H : Prog → Bool) : Prop :=
  ∀ p : Prog, H p = true ↔ M.Halts p p

theorem self_halting_undecidable (M : ComputabilityModel) :
    ¬ ∃ H : Prog → Bool, DecidesSelfHalting M H := by
  rintro ⟨H, hH⟩
  obtain ⟨p_diag, hp_diag⟩ := M.diag_closure (fun p _ => H p)
  have h1 : M.Halts p_diag p_diag ↔ H p_diag = false := hp_diag p_diag
  have h2 : H p_diag = true ↔ M.Halts p_diag p_diag := hH p_diag
  cases hVal : H p_diag
  · have hTrue : H p_diag = true := h2.mpr (h1.mpr hVal)
    rw [hVal] at hTrue; cases hTrue
  · have hFalse : H p_diag = false := h1.mp (h2.mp hVal)
    rw [hVal] at hFalse; cases hFalse

theorem halting_undecidable (M : ComputabilityModel) :
    ¬ ∃ H : Prog → Nat → Bool, DecidesHalting M H := by
  rintro ⟨H, hH⟩
  exact self_halting_undecidable M ⟨fun p => H p p, fun p => hH p p⟩

/-! ## 4. Rice's Theorem (Extensional & Semantic Forms) -/

def NonTrivial (M : ComputabilityModel) (P : Sem → Prop) : Prop :=
  (∃ p_yes : Prog, P (M.sem p_yes)) ∧ (∃ p_no : Prog, ¬ P (M.sem p_no))

def DecidesSemProp (M : ComputabilityModel) (P : Sem → Prop) (V : Prog → Bool) : Prop :=
  ∀ p : Prog, V p = true ↔ P (M.sem p)

def Extensional (M : ComputabilityModel) (Q : Prog → Prop) : Prop :=
  ∀ p q : Prog, M.SemEquiv p q → (Q p ↔ Q q)

/-- Rice's Theorem (axiom-free extensional form). -/
theorem rice_theorem_extensional (M : ComputabilityModel) (Q : Prog → Prop)
    (hExt : Extensional M Q) (hYes : ∃ p_yes : Prog, Q p_yes) (hNo : ∃ p_no : Prog, ¬ Q p_no) :
    ¬ ∃ V : Prog → Bool, ∀ p : Prog, V p = true ↔ Q p := by
  rintro ⟨V, hV⟩
  rcases hYes with ⟨p_yes, hp_yes⟩
  rcases hNo with ⟨p_no, hp_no⟩
  cases hDiv : V M.p_div
  · apply self_halting_undecidable M
    refine ⟨fun e => V (M.reduce p_yes e), fun e => ⟨fun hTrue => ?_, fun hHalt => ?_⟩⟩
    · have hQ : Q (M.reduce p_yes e) := (hV _).mp hTrue
      cases hEval : (M.eval e e).isSome
      · have hDivTrue : V M.p_div = true :=
          (hV M.p_div).mpr ((hExt _ _ ((M.reduce_sem_cases p_yes e).2 hEval)).mp hQ)
        rw [hDiv] at hDivTrue; cases hDivTrue
      · exact hEval
    · exact (hV _).mpr ((hExt _ _ ((M.reduce_sem_cases p_yes e).1 hHalt)).mpr hp_yes)
  · have hQDiv : Q M.p_div := (hV M.p_div).mp hDiv
    apply self_halting_undecidable M
    refine ⟨fun e => !(V (M.reduce p_no e)), fun e => ⟨fun hNotTrue => ?_, fun hHalt => ?_⟩⟩
    · have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · dsimp at hNotTrue; rw [h] at hNotTrue; cases hNotTrue
      cases hEval : (M.eval e e).isSome
      · have hVTrue : V (M.reduce p_no e) = true :=
          (hV _).mpr ((hExt _ _ ((M.reduce_sem_cases p_no e).2 hEval)).mpr hQDiv)
        rw [hVFalse] at hVTrue; cases hVTrue
      · exact hEval
    · have hVFalse : V (M.reduce p_no e) = false := by
        cases h : V (M.reduce p_no e)
        · rfl
        · exact False.elim (hp_no ((hExt _ _ ((M.reduce_sem_cases p_no e).1 hHalt)).mp ((hV _).mp h)))
      dsimp; rw [hVFalse]; rfl

/-- Rice's Theorem (semantic form), derived directly from `rice_theorem_extensional`. -/
theorem rice_theorem (M : ComputabilityModel) (P : Sem → Prop) (hNT : NonTrivial M P) :
    ¬ ∃ V : Prog → Bool, DecidesSemProp M P V :=
  rice_theorem_extensional M (fun p => P (M.sem p))
    (fun p q hEqv => by have h : M.sem p = M.sem q := funext hEqv; dsimp; rw [h]) hNT.1 hNT.2

/-! ## 5. Sound Static Verifiers Must Be Incomplete (Wall 1 / Wall 2 Justification) -/

def SoundVerifier (M : ComputabilityModel) (Safe : Sem → Prop) (verify : Prog → Bool) : Prop :=
  ∀ p : Prog, verify p = true → Safe (M.sem p)

def CompleteVerifier (M : ComputabilityModel) (Safe : Sem → Prop) (verify : Prog → Bool) : Prop :=
  ∀ p : Prog, Safe (M.sem p) → verify p = true

theorem sound_verifier_not_complete (M : ComputabilityModel) (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe) (verify : Prog → Bool) (hSound : SoundVerifier M Safe verify) :
    ¬ CompleteVerifier M Safe verify :=
  fun hComp => rice_theorem M Safe hNT ⟨verify, fun p => ⟨hSound p, hComp p⟩⟩

theorem sound_incomplete_corollary (M : ComputabilityModel) (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe) (verify : Prog → Bool) (hSound : SoundVerifier M Safe verify) :
    ∃ p : Prog, Safe (M.sem p) ∧ verify p = false := by
  apply Classical.byContradiction
  intro hNoWitness
  apply sound_verifier_not_complete M Safe hNT verify hSound
  intro p hSafe
  cases hVer : verify p
  · exact False.elim (hNoWitness ⟨p, hSafe, hVer⟩)
  · rfl

inductive Verdict : Type where
  | proved  : Verdict
  | refuted : Verdict
  | unknown : Verdict
  deriving DecidableEq, Repr

def SoundVerdict3 (M : ComputabilityModel) (Safe : Sem → Prop) (v3 : Prog → Verdict) : Prop :=
  (∀ p : Prog, v3 p = .proved → Safe (M.sem p)) ∧
  (∀ p : Prog, v3 p = .refuted → ¬ Safe (M.sem p))

theorem three_valued_verifier_must_return_unknown (M : ComputabilityModel) (Safe : Sem → Prop)
    (hNT : NonTrivial M Safe) (v3 : Prog → Verdict) (hSound : SoundVerdict3 M Safe v3) :
    ∃ p : Prog, v3 p = .unknown := by
  apply Classical.byContradiction
  intro hNeverUnknown
  apply rice_theorem M Safe hNT
  refine ⟨fun p => match v3 p with | .proved => true | _ => false, fun p => ⟨fun hTrue => ?_, fun hSafe => ?_⟩⟩
  · cases hv : v3 p
    · exact hSound.1 p hv
    · dsimp at hTrue; rw [hv] at hTrue; cases hTrue
    · dsimp at hTrue; rw [hv] at hTrue; cases hTrue
  · cases hv : v3 p
    · dsimp; rw [hv]
    · exact False.elim (hSound.2 p hv hSafe)
    · exact False.elim (hNeverUnknown ⟨p, hv⟩)

/-- Unified Gift Fundamental Law #1: packs Cantor, Halting, Rice, and 3-valued incompleteness. -/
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
  ⟨cantor_no_surjection, halting_undecidable M, fun P hNT => rice_theorem M P hNT,
   fun Safe hNT verify hSound => sound_incomplete_corollary M Safe hNT verify hSound,
   fun Safe hNT v3 hSound => three_valued_verifier_must_return_unknown M Safe hNT v3 hSound⟩

end Gift41
