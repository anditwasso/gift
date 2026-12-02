-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M1) @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 07: Mode 3 IFC (TINI Non-Interference), Constant-Time Leakage Equivalence &
-- `Secret<T>` Zeroization.

namespace Gift.Security.Mode3

inductive Level where
  | low
  | high
  deriving DecidableEq, Repr

namespace Level

def leq : Level → Level → Prop
  | .low, _      => True
  | .high, .high => True
  | .high, .low  => False

instance : DecidableRel leq
  | .low, _      => isTrue trivial
  | .high, .high => isTrue trivial
  | .high, .low  => isFalse id

def join : Level → Level → Level
  | .low, l  => l
  | .high, _ => .high

theorem leq_refl (l : Level) : leq l l := by cases l <;> trivial
theorem leq_trans {a b c : Level} (hab : leq a b) (hbc : leq b c) : leq a c := by
  cases a <;> cases b <;> cases c <;> simp_all [leq]
theorem high_top (l : Level) : leq l .high := by cases l <;> trivial
theorem join_low_left (l : Level) : join .low l = l := rfl
theorem join_high_left (l : Level) : join .high l = .high := rfl
theorem join_high_right (l : Level) : join l .high = .high := by cases l <;> rfl
theorem leq_join_left (a b : Level) : leq a (join a b) := by cases a <;> cases b <;> trivial
theorem leq_join_right (a b : Level) : leq b (join a b) := by cases a <;> cases b <;> trivial
theorem join_lub {a b c : Level} (ha : leq a c) (hb : leq b c) : leq (join a b) c := by
  cases a <;> cases b <;> cases c <;> simp_all [leq, join]
theorem leq_low_iff {l : Level} : leq l .low ↔ l = .low := by cases l <;> simp [leq]
theorem high_leq_iff {l : Level} : leq .high l ↔ l = .high := by cases l <;> simp [leq]
theorem join_eq_low_iff {a b : Level} : join a b = .low ↔ a = .low ∧ b = .low := by
  cases a <;> cases b <;> simp [join]
theorem join_mono {a₁ a₂ b₁ b₂ : Level} (ha : leq a₁ a₂) (hb : leq b₁ b₂) :
    leq (join a₁ b₁) (join a₂ b₂) :=
  join_lub (leq_trans ha (leq_join_left a₂ b₂)) (leq_trans hb (leq_join_right a₂ b₂))

end Level

abbrev Var := Nat

inductive AExp where
  | lit (n : Int)
  | var (x : Var)
  | add (e₁ e₂ : AExp)
  | sub (e₁ e₂ : AExp)
  | mul (e₁ e₂ : AExp)
  deriving DecidableEq, Repr

inductive BExp where
  | blit (b : Bool)
  | eq (e₁ e₂ : AExp)
  | lt (e₁ e₂ : AExp)
  | not (b : BExp)
  | and (b₁ b₂ : BExp)
  deriving DecidableEq, Repr

inductive Cmd where
  | skip
  | assign (x : Var) (e : AExp)
  | seq (c₁ c₂ : Cmd)
  | ifCmd (b : BExp) (c₁ c₂ : Cmd)
  | whileCmd (b : BExp) (body : Cmd)
  | ctSelect (x : Var) (b : BExp) (e₁ e₂ : AExp)
  deriving DecidableEq, Repr

abbrev Store := Var → Int
def Store.update (σ : Store) (x : Var) (v : Int) : Store := fun y => if y = x then v else σ y
abbrev SecCtx := Var → Level
def LowEquiv (Γ : SecCtx) (σ₁ σ₂ : Store) : Prop := ∀ x, Γ x = .low → σ₁ x = σ₂ x

theorem lowEquiv_refl (Γ : SecCtx) (σ : Store) : LowEquiv Γ σ σ := fun _ _ => rfl
theorem lowEquiv_symm {Γ : SecCtx} {σ₁ σ₂ : Store} (h : LowEquiv Γ σ₁ σ₂) :
    LowEquiv Γ σ₂ σ₁ := fun x hx => (h x hx).symm
theorem lowEquiv_trans {Γ : SecCtx} {σ₁ σ₂ σ₃ : Store}
    (h₁₂ : LowEquiv Γ σ₁ σ₂) (h₂₃ : LowEquiv Γ σ₂ σ₃) : LowEquiv Γ σ₁ σ₃ :=
  fun x hx => Eq.trans (h₁₂ x hx) (h₂₃ x hx)

theorem lowEquiv_update_high {Γ : SecCtx} {σ : Store} {x : Var} {v : Int}
    (hx : Γ x = .high) : LowEquiv Γ σ (Store.update σ x v) := by
  intro y hy
  simp only [Store.update]
  split
  · next heq =>
      subst heq
      rw [hx] at hy
      cases hy
  · rfl

theorem lowEquiv_update_same {Γ : SecCtx} {σ₁ σ₂ : Store} {x : Var} {v : Int}
    (h : LowEquiv Γ σ₁ σ₂) : LowEquiv Γ (Store.update σ₁ x v) (Store.update σ₂ x v) := by
  intro y hy
  simp only [Store.update]
  split <;> first | rfl | exact h y hy

theorem lowEquiv_update_high_both {Γ : SecCtx} {σ₁ σ₂ : Store} {x : Var} {v₁ v₂ : Int}
    (h : LowEquiv Γ σ₁ σ₂) (hx : Γ x = .high) :
    LowEquiv Γ (Store.update σ₁ x v₁) (Store.update σ₂ x v₂) :=
  lowEquiv_trans (lowEquiv_symm (lowEquiv_update_high hx))
    (lowEquiv_trans h (lowEquiv_update_high hx))

def evalAExp (σ : Store) : AExp → Int
  | .lit n     => n
  | .var x     => σ x
  | .add e₁ e₂ => evalAExp σ e₁ + evalAExp σ e₂
  | .sub e₁ e₂ => evalAExp σ e₁ - evalAExp σ e₂
  | .mul e₁ e₂ => evalAExp σ e₁ * evalAExp σ e₂

def evalBExp (σ : Store) : BExp → Bool
  | .blit b    => b
  | .eq e₁ e₂  => decide (evalAExp σ e₁ = evalAExp σ e₂)
  | .lt e₁ e₂  => decide (evalAExp σ e₁ < evalAExp σ e₂)
  | .not b     => !(evalBExp σ b)
  | .and b₁ b₂ => evalBExp σ b₁ && evalBExp σ b₂

def aexpLevel (Γ : SecCtx) : AExp → Level
  | .lit _     => .low
  | .var x     => Γ x
  | .add e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .sub e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .mul e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)

def bexpLevel (Γ : SecCtx) : BExp → Level
  | .blit _    => .low
  | .eq e₁ e₂  => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .lt e₁ e₂  => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .not b     => bexpLevel Γ b
  | .and b₁ b₂ => Level.join (bexpLevel Γ b₁) (bexpLevel Γ b₂)

theorem aexp_noninterference {Γ : SecCtx} {σ₁ σ₂ : Store} {e : AExp}
    (hlow : LowEquiv Γ σ₁ σ₂) (hlev : aexpLevel Γ e = .low) :
    evalAExp σ₁ e = evalAExp σ₂ e := by
  induction e with
  | lit _ => rfl
  | var x => exact hlow x hlev
  | add _ _ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]
  | sub _ _ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]
  | mul _ _ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]

theorem bexp_noninterference {Γ : SecCtx} {σ₁ σ₂ : Store} {b : BExp}
    (hlow : LowEquiv Γ σ₁ σ₂) (hlev : bexpLevel Γ b = .low) :
    evalBExp σ₁ b = evalBExp σ₂ b := by
  induction b with
  | blit _ => rfl
  | eq _ _ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, aexp_noninterference hlow hlev.1, aexp_noninterference hlow hlev.2]
  | lt _ _ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, aexp_noninterference hlow hlev.1, aexp_noninterference hlow hlev.2]
  | not _ ih =>
    simp only [bexpLevel] at hlev
    simp only [evalBExp, ih hlev]
  | and _ _ ih₁ ih₂ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, ih₁ hlev.1, ih₂ hlev.2]

inductive Event where
  | br (b : Bool)
  | mem (x : Var)
  deriving DecidableEq, Repr

abbrev Trace := List Event

def aexpTrace : AExp → Trace
  | .lit _     => []
  | .var x     => [.mem x]
  | .add e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂
  | .sub e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂
  | .mul e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂

def bexpTrace : BExp → Trace
  | .blit _    => []
  | .eq e₁ e₂  => aexpTrace e₁ ++ aexpTrace e₂
  | .lt e₁ e₂  => aexpTrace e₁ ++ aexpTrace e₂
  | .not b     => bexpTrace b
  | .and b₁ b₂ => bexpTrace b₁ ++ bexpTrace b₂

inductive Eval : Cmd → Store → Store → Trace → Prop where
  | skip {σ} : Eval .skip σ σ []
  | assign {σ x e} :
      Eval (.assign x e) σ (Store.update σ x (evalAExp σ e)) (aexpTrace e ++ [.mem x])
  | seq {c₁ c₂ σ σ' σ'' tr₁ tr₂} :
      Eval c₁ σ σ' tr₁ → Eval c₂ σ' σ'' tr₂ → Eval (.seq c₁ c₂) σ σ'' (tr₁ ++ tr₂)
  | ifTrue {b c₁ c₂ σ σ' tr} :
      evalBExp σ b = true → Eval c₁ σ σ' tr →
      Eval (.ifCmd b c₁ c₂) σ σ' (bexpTrace b ++ [.br true] ++ tr)
  | ifFalse {b c₁ c₂ σ σ' tr} :
      evalBExp σ b = false → Eval c₂ σ σ' tr →
      Eval (.ifCmd b c₁ c₂) σ σ' (bexpTrace b ++ [.br false] ++ tr)
  | whileFalse {b body σ} :
      evalBExp σ b = false → Eval (.whileCmd b body) σ σ (bexpTrace b ++ [.br false])
  | whileTrue {b body σ σ' σ'' tr₁ tr₂} :
      evalBExp σ b = true → Eval body σ σ' tr₁ → Eval (.whileCmd b body) σ' σ'' tr₂ →
      Eval (.whileCmd b body) σ σ'' (bexpTrace b ++ [.br true] ++ tr₁ ++ tr₂)
  | ctSelect {σ x b e₁ e₂} :
      Eval (.ctSelect x b e₁ e₂) σ
        (Store.update σ x (if evalBExp σ b then evalAExp σ e₁ else evalAExp σ e₂))
        (bexpTrace b ++ aexpTrace e₁ ++ aexpTrace e₂ ++ [.mem x])

theorem eval_deterministic {c : Cmd} {σ σ₁ σ₂ : Store} {tr₁ tr₂ : Trace}
    (h₁ : Eval c σ σ₁ tr₁) (h₂ : Eval c σ σ₂ tr₂) : σ₁ = σ₂ ∧ tr₁ = tr₂ := by
  induction h₁ generalizing σ₂ tr₂ with
  | skip =>
    cases h₂
    exact ⟨rfl, rfl⟩
  | assign =>
    cases h₂
    exact ⟨rfl, rfl⟩
  | seq _ _ ih₁ ih₂ =>
    cases h₂ with
    | seq h₂a h₂b =>
      have ⟨hσm, htr₁⟩ := ih₁ h₂a
      subst hσm
      have ⟨hσf, htr₂⟩ := ih₂ h₂b
      exact ⟨hσf, by rw [htr₁, htr₂]⟩
  | ifTrue hb₁ _ ih =>
    cases h₂ with
    | ifTrue _ h₂t =>
      have ⟨hσ, htr⟩ := ih h₂t
      exact ⟨hσ, by rw [htr]⟩
    | ifFalse hb₂ _ =>
      rw [hb₁] at hb₂
      cases hb₂
  | ifFalse hb₁ _ ih =>
    cases h₂ with
    | ifTrue hb₂ _ =>
      rw [hb₁] at hb₂
      cases hb₂
    | ifFalse _ h₂f =>
      have ⟨hσ, htr⟩ := ih h₂f
      exact ⟨hσ, by rw [htr]⟩
  | whileFalse hb₁ =>
    cases h₂ with
    | whileFalse _ => exact ⟨rfl, rfl⟩
    | whileTrue hb₂ _ _ =>
      rw [hb₁] at hb₂
      cases hb₂
  | whileTrue hb₁ _ _ ihBody ihLoop =>
    cases h₂ with
    | whileFalse hb₂ =>
      rw [hb₁] at hb₂
      cases hb₂
    | whileTrue _ h₂Body h₂Loop =>
      have ⟨hσm, htr₁⟩ := ihBody h₂Body
      subst hσm
      have ⟨hσf, htr₂⟩ := ihLoop h₂Loop
      exact ⟨hσf, by rw [htr₁, htr₂]⟩
  | ctSelect =>
    cases h₂
    exact ⟨rfl, rfl⟩

inductive IfcTyped (Γ : SecCtx) : Level → Cmd → Prop where
  | skip {pc} : IfcTyped Γ pc .skip
  | assign {pc x e} : Level.leq (Level.join pc (aexpLevel Γ e)) (Γ x) → IfcTyped Γ pc (.assign x e)
  | seq {pc c₁ c₂} : IfcTyped Γ pc c₁ → IfcTyped Γ pc c₂ → IfcTyped Γ pc (.seq c₁ c₂)
  | ifCmd {pc b c₁ c₂} :
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) c₁ →
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) c₂ →
      IfcTyped Γ pc (.ifCmd b c₁ c₂)
  | whileCmd {pc b body} :
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) body →
      IfcTyped Γ pc (.whileCmd b body)
  | ctSelect {pc x b e₁ e₂} :
      Level.leq (Level.join pc (Level.join (bexpLevel Γ b)
        (Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)))) (Γ x) →
      IfcTyped Γ pc (.ctSelect x b e₁ e₂)

inductive CtTyped (Γ : SecCtx) : Cmd → Prop where
  | skip : CtTyped Γ .skip
  | assign {x e} : Level.leq (aexpLevel Γ e) (Γ x) → CtTyped Γ (.assign x e)
  | seq {c₁ c₂} : CtTyped Γ c₁ → CtTyped Γ c₂ → CtTyped Γ (.seq c₁ c₂)
  | ifCmd {b c₁ c₂} :
      bexpLevel Γ b = .low → CtTyped Γ c₁ → CtTyped Γ c₂ → CtTyped Γ (.ifCmd b c₁ c₂)
  | whileCmd {b body} : bexpLevel Γ b = .low → CtTyped Γ body → CtTyped Γ (.whileCmd b body)
  | ctSelect {x b e₁ e₂} :
      Level.leq (Level.join (bexpLevel Γ b)
        (Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂))) (Γ x) →
      CtTyped Γ (.ctSelect x b e₁ e₂)

theorem ctTyped_implies_ifcTyped {Γ : SecCtx} {c : Cmd} (hct : CtTyped Γ c) :
    IfcTyped Γ .low c := by
  induction hct with
  | skip => exact IfcTyped.skip
  | assign hle => exact IfcTyped.assign (by simpa [Level.join_low_left] using hle)
  | seq _ _ ih₁ ih₂ => exact IfcTyped.seq ih₁ ih₂
  | ifCmd hb _ _ ih₁ ih₂ =>
    exact IfcTyped.ifCmd
      (by simpa [Level.join_low_left, hb] using ih₁)
      (by simpa [Level.join_low_left, hb] using ih₂)
  | whileCmd hb _ ih => exact IfcTyped.whileCmd (by simpa [Level.join_low_left, hb] using ih)
  | ctSelect hle => exact IfcTyped.ctSelect (by simpa [Level.join_low_left] using hle)

theorem ifcTyped_pc_anti_monotone {Γ : SecCtx} {pc₁ pc₂ : Level} {c : Cmd}
    (htype : IfcTyped Γ pc₂ c) (hle : Level.leq pc₁ pc₂) : IfcTyped Γ pc₁ c := by
  induction htype generalizing pc₁ with
  | skip => exact IfcTyped.skip
  | assign hax =>
    exact IfcTyped.assign (Level.leq_trans (Level.join_mono hle (Level.leq_refl _)) hax)
  | seq _ _ ih₁ ih₂ => exact IfcTyped.seq (ih₁ hle) (ih₂ hle)
  | ifCmd _ _ ih₁ ih₂ =>
    exact IfcTyped.ifCmd
      (ih₁ (Level.join_mono hle (Level.leq_refl _)))
      (ih₂ (Level.join_mono hle (Level.leq_refl _)))
  | whileCmd _ ih => exact IfcTyped.whileCmd (ih (Level.join_mono hle (Level.leq_refl _)))
  | ctSelect hax =>
    exact IfcTyped.ctSelect (Level.leq_trans (Level.join_mono hle (Level.leq_refl _)) hax)

/-- Confinement: commands typed under `pc = .high` never modify any `low` variable. -/
theorem confinement_lemma {Γ : SecCtx} {c : Cmd} {σ σ' : Store} {tr : Trace}
    (htype : IfcTyped Γ .high c) (heval : Eval c σ σ' tr) : LowEquiv Γ σ σ' := by
  induction heval with
  | skip => exact lowEquiv_refl Γ _
  | assign =>
    cases htype with
    | assign hle =>
      rw [Level.join_high_left, Level.high_leq_iff] at hle
      exact lowEquiv_update_high hle
  | seq _ _ ih₁ ih₂ =>
    cases htype with
    | seq ht₁ ht₂ => exact lowEquiv_trans (ih₁ ht₁) (ih₂ ht₂)
  | ifTrue _ _ ih =>
    cases htype with
    | ifCmd ht₁ _ =>
      rw [Level.join_high_left] at ht₁
      exact ih ht₁
  | ifFalse _ _ ih =>
    cases htype with
    | ifCmd _ ht₂ =>
      rw [Level.join_high_left] at ht₂
      exact ih ht₂
  | whileFalse _ => exact lowEquiv_refl Γ _
  | whileTrue _ _ _ ihBody ihLoop =>
    cases htype with
    | whileCmd htbody =>
      have htbody' := htbody
      rw [Level.join_high_left] at htbody'
      exact lowEquiv_trans (ihBody htbody') (ihLoop (IfcTyped.whileCmd htbody))
  | ctSelect =>
    cases htype with
    | ctSelect hle =>
      rw [Level.join_high_left, Level.high_leq_iff] at hle
      exact lowEquiv_update_high hle

/-- Main Mode 3 TINI Non-Interference Theorem. -/
theorem tini_noninterference {Γ : SecCtx} {pc : Level} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (htype : IfcTyped Γ pc c) (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁) (heval₂ : Eval c σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' := by
  induction heval₁ generalizing pc σ₂ σ₂' tr₂ with
  | skip =>
    cases heval₂
    exact hlow
  | @assign _ x _ =>
    cases heval₂
    cases htype with
    | assign hle =>
      cases hgx : Γ x with
      | high => exact lowEquiv_update_high_both hlow hgx
      | low =>
        rw [hgx, Level.leq_low_iff, Level.join_eq_low_iff] at hle
        rw [aexp_noninterference hlow hle.2]
        exact lowEquiv_update_same hlow
  | seq _ _ ih₁ ih₂ =>
    cases heval₂ with
    | seq he₂a he₂b =>
      cases htype with
      | seq ht₁ ht₂ => exact ih₂ ht₂ (ih₁ ht₁ hlow he₂a) he₂b
  | @ifTrue b _ _ _ _ _ hb₁ he₁ ih =>
    cases htype with
    | ifCmd ht₁ ht₂ =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = true := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | ifTrue _ he₂ => exact ih ht₁ hlow he₂
        | ifFalse hb₂f _ =>
          rw [hb₂] at hb₂f
          cases hb₂f
      | high =>
        rw [hblev, Level.join_high_right] at ht₁ ht₂
        exact lowEquiv_trans (lowEquiv_symm (confinement_lemma ht₁ he₁))
          (lowEquiv_trans hlow (confinement_lemma
            (IfcTyped.ifCmd
              (by simpa [Level.join_high_left] using ht₁)
              (by simpa [Level.join_high_left] using ht₂)) heval₂))
  | @ifFalse b _ _ _ _ _ hb₁ he₁ ih =>
    cases htype with
    | ifCmd ht₁ ht₂ =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = false := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | ifTrue hb₂t _ =>
          rw [hb₂] at hb₂t
          cases hb₂t
        | ifFalse _ he₂ => exact ih ht₂ hlow he₂
      | high =>
        rw [hblev, Level.join_high_right] at ht₁ ht₂
        exact lowEquiv_trans (lowEquiv_symm (confinement_lemma ht₂ he₁))
          (lowEquiv_trans hlow (confinement_lemma
            (IfcTyped.ifCmd
              (by simpa [Level.join_high_left] using ht₁)
              (by simpa [Level.join_high_left] using ht₂)) heval₂))
  | @whileFalse b _ _ hb₁ =>
    cases htype with
    | whileCmd htbody =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = false := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | whileFalse _ => exact hlow
        | whileTrue hb₂t _ _ =>
          rw [hb₂] at hb₂t
          cases hb₂t
      | high =>
        rw [hblev, Level.join_high_right] at htbody
        exact lowEquiv_trans hlow
          (confinement_lemma
            (IfcTyped.whileCmd (by simpa [Level.join_high_left] using htbody)) heval₂)
  | @whileTrue b body _ _ _ _ _ hb₁ heBody₁ heLoop₁ ihBody ihLoop =>
    cases htype with
    | whileCmd htbody =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = true := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | whileFalse hb₂f =>
          rw [hb₂] at hb₂f
          cases hb₂f
        | whileTrue _ heBody₂ heLoop₂ =>
          exact ihLoop (IfcTyped.whileCmd htbody) (ihBody htbody hlow heBody₂) heLoop₂
      | high =>
        rw [hblev, Level.join_high_right] at htbody
        have htHigh : IfcTyped Γ .high (.whileCmd b body) :=
          IfcTyped.whileCmd (by simpa [Level.join_high_left] using htbody)
        exact lowEquiv_trans
          (lowEquiv_symm (confinement_lemma htHigh (Eval.whileTrue hb₁ heBody₁ heLoop₁)))
          (lowEquiv_trans hlow (confinement_lemma htHigh heval₂))
  | @ctSelect _ x _ _ _ =>
    cases heval₂
    cases htype with
    | ctSelect hle =>
      cases hgx : Γ x with
      | high => exact lowEquiv_update_high_both hlow hgx
      | low =>
        rw [hgx, Level.leq_low_iff, Level.join_eq_low_iff,
            Level.join_eq_low_iff, Level.join_eq_low_iff] at hle
        rw [bexp_noninterference hlow hle.2.1,
            aexp_noninterference hlow hle.2.2.1,
            aexp_noninterference hlow hle.2.2.2]
        exact lowEquiv_update_same hlow

/-- Main Constant-Time Leakage Equivalence Theorem. -/
theorem constant_time_trace_equiv {Γ : SecCtx} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hct : CtTyped Γ c) (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁) (heval₂ : Eval c σ₂ σ₂' tr₂) :
    tr₁ = tr₂ := by
  induction heval₁ generalizing σ₂ σ₂' tr₂ with
  | skip =>
    cases heval₂
    rfl
  | assign =>
    cases heval₂
    rfl
  | seq he₁a _ ih₁ ih₂ =>
    cases heval₂ with
    | seq he₂a he₂b =>
      cases hct with
      | seq hct₁ hct₂ =>
        rw [ih₁ hct₁ hlow he₂a,
            ih₂ hct₂
              (tini_noninterference (ctTyped_implies_ifcTyped hct₁) hlow he₁a he₂a)
              he₂b]
  | @ifTrue b _ _ _ _ _ hb₁ _ ih =>
    cases hct with
    | ifCmd hblev hct₁ _ =>
      have hb₂ : evalBExp σ₂ b = true := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | ifTrue _ he₂ => rw [ih hct₁ hlow he₂]
      | ifFalse hb₂f _ =>
        rw [hb₂] at hb₂f
        cases hb₂f
  | @ifFalse b _ _ _ _ _ hb₁ _ ih =>
    cases hct with
    | ifCmd hblev _ hct₂ =>
      have hb₂ : evalBExp σ₂ b = false := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | ifTrue hb₂t _ =>
        rw [hb₂] at hb₂t
        cases hb₂t
      | ifFalse _ he₂ => rw [ih hct₂ hlow he₂]
  | @whileFalse b _ _ hb₁ =>
    cases hct with
    | whileCmd hblev _ =>
      have hb₂ : evalBExp σ₂ b = false := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | whileFalse _ => rfl
      | whileTrue hb₂t _ _ =>
        rw [hb₂] at hb₂t
        cases hb₂t
  | @whileTrue b _ _ _ _ _ _ hb₁ heBody₁ _ ihBody ihLoop =>
    cases hct with
    | whileCmd hblev hctBody =>
      have hb₂ : evalBExp σ₂ b = true := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | whileFalse hb₂f =>
        rw [hb₂] at hb₂f
        cases hb₂f
      | whileTrue _ heBody₂ heLoop₂ =>
        rw [ihBody hctBody hlow heBody₂,
            ihLoop (CtTyped.whileCmd hblev hctBody)
              (tini_noninterference (ctTyped_implies_ifcTyped hctBody) hlow heBody₁ heBody₂)
              heLoop₂]
  | ctSelect =>
    cases heval₂
    rfl

/-- Unified Mode 3 Security Theorem: `CtTyped` implies both TINI non-interference and
trace equivalence. -/
theorem ctTyped_unified_security {Γ : SecCtx} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hct : CtTyped Γ c) (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁) (heval₂ : Eval c σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' ∧ tr₁ = tr₂ :=
  ⟨tini_noninterference (ctTyped_implies_ifcTyped hct) hlow heval₁ heval₂,
   constant_time_trace_equiv hct hlow heval₁ heval₂⟩

structure SecretBuf where
  bytes : Array UInt8
  deriving DecidableEq, Repr

def zeroize (buf : SecretBuf) : SecretBuf := { bytes := buf.bytes.map (fun _ => (0 : UInt8)) }

theorem secret_zeroize_size (buf : SecretBuf) :
    (zeroize buf).bytes.size = buf.bytes.size := by simp [zeroize]

theorem secret_zeroize_all_zero (buf : SecretBuf) (i : Nat) (h : i < (zeroize buf).bytes.size) :
    (zeroize buf).bytes[i] = 0 := by simp [zeroize]

theorem secret_zeroize_indistinguishable {buf₁ buf₂ : SecretBuf}
    (hlen : buf₁.bytes.size = buf₂.bytes.size) : zeroize buf₁ = zeroize buf₂ := by
  cases buf₁
  cases buf₂
  simp only [zeroize, SecretBuf.mk.injEq]
  apply Array.ext
  · simp [hlen]
  · intro _ _ _
    simp

namespace Examples

def highVar : Var := 1
def sampleCtx : SecCtx
  | 0 => .low
  | _ => .high
def secretBranchCmd : Cmd := .ifCmd (.eq (.var highVar) (.lit 0)) .skip .skip

/-- Strict separation witness: `secretBranchCmd` is IFC-typed but rejected by `CtTyped`. -/
theorem secret_branch_ifc_ok_ct_rejected :
    IfcTyped sampleCtx .low secretBranchCmd ∧ ¬ CtTyped sampleCtx secretBranchCmd :=
  ⟨IfcTyped.ifCmd IfcTyped.skip IfcTyped.skip, fun h => by
    cases h with
    | ifCmd hb _ _ => simp [sampleCtx, highVar, bexpLevel, aexpLevel, Level.join] at hb⟩

end Examples

end Gift.Security.Mode3
