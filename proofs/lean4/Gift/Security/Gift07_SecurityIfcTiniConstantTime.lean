-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M1) @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-!
# Gift Mode 3 Security Formalization (Doc 100)
## Information Flow Control (TINI Non-Interference), Constant-Time Leakage Equivalence,
## and `Secret<T>` Drop Zeroization

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom `axiom`, zero `admit`).

Contents:
1. Two-point Security Lattice `Level` (`low ≤ high`), `join`, and lattice laws.
2. Imperative core language `AExp`, `BExp`, `Cmd` (including `ctSelect` constant-time move).
3. Stores `Store`, security contexts `SecCtx`, and `LowEquiv`.
4. Leakage-instrumented big-step operational semantics `Eval` recording branch (`br`)
   and memory-access (`mem`) events.
5. IFC typing judgment `IfcTyped` and Constant-Time typing judgment `CtTyped`.
6. Machine-checked proofs of:
   - `aexp_noninterference` and `bexp_noninterference`
   - `confinement_lemma`
   - `tini_noninterference` (Main Mode 3 TINI Non-Interference Theorem)
   - `ctTyped_implies_ifcTyped`
   - `constant_time_trace_equiv` (Main Constant-Time Leakage Equivalence Theorem)
   - `secret_zeroize_size`, `secret_zeroize_all_zero`, `secret_zeroize_indistinguishable`
   - Separation examples (implicit flow rejection, secret branch IFC vs CT separation).
-/

namespace Gift.Security.Mode3

/-! ## 1. Security Lattice -/

/-- Two-point security lattice: `low` (public) and `high` (secret). -/
inductive Level where
  | low
  | high
  deriving DecidableEq, Repr

namespace Level

/-- Lattice partial order: `low ≤ low`, `low ≤ high`, `high ≤ high`. -/
def leq : Level → Level → Prop
  | .low, _     => True
  | .high, .high => True
  | .high, .low  => False

instance : DecidableRel leq
  | .low, _      => isTrue trivial
  | .high, .high => isTrue trivial
  | .high, .low  => isFalse id

/-- Lattice join (least upper bound). -/
def join : Level → Level → Level
  | .low, l  => l
  | .high, _ => .high

theorem leq_refl (l : Level) : leq l l := by
  cases l <;> trivial

theorem leq_trans {a b c : Level} (hab : leq a b) (hbc : leq b c) : leq a c := by
  cases a <;> cases b <;> cases c <;> simp_all [leq]

theorem leq_antisymm {a b : Level} (hab : leq a b) (hba : leq b a) : a = b := by
  cases a <;> cases b <;> simp_all [leq]

theorem low_bot (l : Level) : leq .low l := by
  cases l <;> trivial

theorem high_top (l : Level) : leq l .high := by
  cases l <;> trivial

theorem join_comm (a b : Level) : join a b = join b a := by
  cases a <;> cases b <;> rfl

theorem join_assoc (a b c : Level) : join (join a b) c = join a (join b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem join_idem (a : Level) : join a a = a := by
  cases a <;> rfl

theorem join_low_left (l : Level) : join .low l = l := rfl

theorem join_low_right (l : Level) : join l .low = l := by
  cases l <;> rfl

theorem join_high_left (l : Level) : join .high l = .high := rfl

theorem join_high_right (l : Level) : join l .high = .high := by
  cases l <;> rfl

theorem leq_join_left (a b : Level) : leq a (join a b) := by
  cases a <;> cases b <;> trivial

theorem leq_join_right (a b : Level) : leq b (join a b) := by
  cases a <;> cases b <;> trivial

theorem join_lub {a b c : Level} (ha : leq a c) (hb : leq b c) : leq (join a b) c := by
  cases a <;> cases b <;> cases c <;> simp_all [leq, join]

theorem leq_low_iff {l : Level} : leq l .low ↔ l = .low := by
  cases l <;> simp [leq]

theorem high_leq_iff {l : Level} : leq .high l ↔ l = .high := by
  cases l <;> simp [leq]

theorem join_eq_low_iff {a b : Level} : join a b = .low ↔ a = .low ∧ b = .low := by
  cases a <;> cases b <;> simp [join]

/-- Lattice join is monotone in both arguments. -/
theorem join_mono {a₁ a₂ b₁ b₂ : Level}
    (ha : leq a₁ a₂) (hb : leq b₁ b₂) :
    leq (join a₁ b₁) (join a₂ b₂) := by
  apply join_lub
  · exact leq_trans ha (leq_join_left a₂ b₂)
  · exact leq_trans hb (leq_join_right a₂ b₂)

end Level

/-! ## 2. Imperative Core Language -/

/-- Program variable identifier. -/
abbrev Var := Nat

/-- Arithmetic expressions. -/
inductive AExp where
  | lit (n : Int)
  | var (x : Var)
  | add (e₁ e₂ : AExp)
  | sub (e₁ e₂ : AExp)
  | mul (e₁ e₂ : AExp)
  deriving DecidableEq, Repr

/-- Boolean expressions. -/
inductive BExp where
  | blit (b : Bool)
  | eq (e₁ e₂ : AExp)
  | lt (e₁ e₂ : AExp)
  | not (b : BExp)
  | and (b₁ b₂ : BExp)
  deriving DecidableEq, Repr

/-- Core imperative commands, including constant-time conditional select `ctSelect`. -/
inductive Cmd where
  | skip
  | assign (x : Var) (e : AExp)
  | seq (c₁ c₂ : Cmd)
  | ifCmd (b : BExp) (c₁ c₂ : Cmd)
  | whileCmd (b : BExp) (body : Cmd)
  | ctSelect (x : Var) (b : BExp) (e₁ e₂ : AExp)
  deriving DecidableEq, Repr

/-! ## 3. Store, Security Context, and Low-Equivalence -/

/-- Total store mapping variables to integers. -/
abbrev Store := Var → Int

/-- Functional store update. -/
def Store.update (σ : Store) (x : Var) (v : Int) : Store :=
  fun y => if y = x then v else σ y

/-- Security context assigning each variable a security level. -/
abbrev SecCtx := Var → Level

/-- Two stores are low-equivalent iff they agree on all `low` variables. -/
def LowEquiv (Γ : SecCtx) (σ₁ σ₂ : Store) : Prop :=
  ∀ x, Γ x = .low → σ₁ x = σ₂ x

theorem lowEquiv_refl (Γ : SecCtx) (σ : Store) : LowEquiv Γ σ σ :=
  fun _ _ => rfl

theorem lowEquiv_symm {Γ : SecCtx} {σ₁ σ₂ : Store} (h : LowEquiv Γ σ₁ σ₂) :
    LowEquiv Γ σ₂ σ₁ :=
  fun x hx => (h x hx).symm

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
    (h : LowEquiv Γ σ₁ σ₂) :
    LowEquiv Γ (Store.update σ₁ x v) (Store.update σ₂ x v) := by
  intro y hy
  simp only [Store.update]
  split
  · rfl
  · exact h y hy

theorem lowEquiv_update_high_both {Γ : SecCtx} {σ₁ σ₂ : Store} {x : Var} {v₁ v₂ : Int}
    (h : LowEquiv Γ σ₁ σ₂) (hx : Γ x = .high) :
    LowEquiv Γ (Store.update σ₁ x v₁) (Store.update σ₂ x v₂) := by
  exact lowEquiv_trans (lowEquiv_symm (lowEquiv_update_high hx))
    (lowEquiv_trans h (lowEquiv_update_high hx))

/-! ## 4. Expression Semantics, Security Levels, and Non-Interference -/

/-- Arithmetic expression evaluation. -/
def evalAExp (σ : Store) : AExp → Int
  | .lit n     => n
  | .var x     => σ x
  | .add e₁ e₂ => evalAExp σ e₁ + evalAExp σ e₂
  | .sub e₁ e₂ => evalAExp σ e₁ - evalAExp σ e₂
  | .mul e₁ e₂ => evalAExp σ e₁ * evalAExp σ e₂

/-- Boolean expression evaluation. -/
def evalBExp (σ : Store) : BExp → Bool
  | .blit b    => b
  | .eq e₁ e₂  => decide (evalAExp σ e₁ = evalAExp σ e₂)
  | .lt e₁ e₂  => decide (evalAExp σ e₁ < evalAExp σ e₂)
  | .not b     => !(evalBExp σ b)
  | .and b₁ b₂ => evalBExp σ b₁ && evalBExp σ b₂

/-- Computed security level (join of all referenced variables) of an arithmetic expression. -/
def aexpLevel (Γ : SecCtx) : AExp → Level
  | .lit _     => .low
  | .var x     => Γ x
  | .add e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .sub e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .mul e₁ e₂ => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)

/-- Computed security level (join of all referenced variables) of a boolean expression. -/
def bexpLevel (Γ : SecCtx) : BExp → Level
  | .blit _    => .low
  | .eq e₁ e₂  => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .lt e₁ e₂  => Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)
  | .not b     => bexpLevel Γ b
  | .and b₁ b₂ => Level.join (bexpLevel Γ b₁) (bexpLevel Γ b₂)

/-- Low-typed arithmetic expressions evaluate identically on low-equivalent stores. -/
theorem aexp_noninterference {Γ : SecCtx} {σ₁ σ₂ : Store} {e : AExp}
    (hlow : LowEquiv Γ σ₁ σ₂) (hlev : aexpLevel Γ e = .low) :
    evalAExp σ₁ e = evalAExp σ₂ e := by
  induction e with
  | lit n => rfl
  | var x =>
    exact hlow x hlev
  | add e₁ e₂ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]
  | sub e₁ e₂ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]
  | mul e₁ e₂ ih₁ ih₂ =>
    simp only [aexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalAExp, ih₁ hlev.1, ih₂ hlev.2]

/-- Low-typed boolean expressions evaluate identically on low-equivalent stores. -/
theorem bexp_noninterference {Γ : SecCtx} {σ₁ σ₂ : Store} {b : BExp}
    (hlow : LowEquiv Γ σ₁ σ₂) (hlev : bexpLevel Γ b = .low) :
    evalBExp σ₁ b = evalBExp σ₂ b := by
  induction b with
  | blit v => rfl
  | eq e₁ e₂ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, aexp_noninterference hlow hlev.1, aexp_noninterference hlow hlev.2]
  | lt e₁ e₂ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, aexp_noninterference hlow hlev.1, aexp_noninterference hlow hlev.2]
  | not b ih =>
    simp only [bexpLevel] at hlev
    simp only [evalBExp, ih hlev]
  | and b₁ b₂ ih₁ ih₂ =>
    simp only [bexpLevel, Level.join_eq_low_iff] at hlev
    simp only [evalBExp, ih₁ hlev.1, ih₂ hlev.2]

/-- Security level of an arithmetic expression is monotone in the security context. -/
theorem aexpLevel_ctx_monotone {Γ₁ Γ₂ : SecCtx}
    (hle : ∀ x, Level.leq (Γ₁ x) (Γ₂ x)) (e : AExp) :
    Level.leq (aexpLevel Γ₁ e) (aexpLevel Γ₂ e) := by
  induction e with
  | lit _ => exact Level.leq_refl .low
  | var x => exact hle x
  | add _ _ ih₁ ih₂ => exact Level.join_mono ih₁ ih₂
  | sub _ _ ih₁ ih₂ => exact Level.join_mono ih₁ ih₂
  | mul _ _ ih₁ ih₂ => exact Level.join_mono ih₁ ih₂

/-- Security level of a boolean expression is monotone in the security context. -/
theorem bexpLevel_ctx_monotone {Γ₁ Γ₂ : SecCtx}
    (hle : ∀ x, Level.leq (Γ₁ x) (Γ₂ x)) (b : BExp) :
    Level.leq (bexpLevel Γ₁ b) (bexpLevel Γ₂ b) := by
  induction b with
  | blit _ => exact Level.leq_refl .low
  | eq e₁ e₂ => exact Level.join_mono (aexpLevel_ctx_monotone hle e₁) (aexpLevel_ctx_monotone hle e₂)
  | lt e₁ e₂ => exact Level.join_mono (aexpLevel_ctx_monotone hle e₁) (aexpLevel_ctx_monotone hle e₂)
  | not _ ih => exact ih
  | and _ _ ih₁ ih₂ => exact Level.join_mono ih₁ ih₂

/-! ## 5. Leakage-Instrumented Big-Step Operational Semantics -/

/-- Observable side-channel leakage events: branch outcomes and memory accesses. -/
inductive Event where
  | br (b : Bool)
  | mem (x : Var)
  deriving DecidableEq, Repr

/-- Side-channel leakage trace. -/
abbrev Trace := List Event

/-- Memory-access trace emitted when evaluating an arithmetic expression. -/
def aexpTrace : AExp → Trace
  | .lit _     => []
  | .var x     => [.mem x]
  | .add e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂
  | .sub e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂
  | .mul e₁ e₂ => aexpTrace e₁ ++ aexpTrace e₂

/-- Memory-access trace emitted when evaluating a boolean expression. -/
def bexpTrace : BExp → Trace
  | .blit _    => []
  | .eq e₁ e₂  => aexpTrace e₁ ++ aexpTrace e₂
  | .lt e₁ e₂  => aexpTrace e₁ ++ aexpTrace e₂
  | .not b     => bexpTrace b
  | .and b₁ b₂ => bexpTrace b₁ ++ bexpTrace b₂

/--
Leakage-instrumented big-step semantics `Eval c σ σ' tr`.
Every branch records `.br b` and every variable read/write records `.mem x`.
`ctSelect` evaluates condition and both operands unconditionally with no `.br` event.
-/
inductive Eval : Cmd → Store → Store → Trace → Prop where
  | skip {σ} :
      Eval .skip σ σ []
  | assign {σ x e} :
      Eval (.assign x e) σ (Store.update σ x (evalAExp σ e)) (aexpTrace e ++ [.mem x])
  | seq {c₁ c₂ σ σ' σ'' tr₁ tr₂} :
      Eval c₁ σ σ' tr₁ →
      Eval c₂ σ' σ'' tr₂ →
      Eval (.seq c₁ c₂) σ σ'' (tr₁ ++ tr₂)
  | ifTrue {b c₁ c₂ σ σ' tr} :
      evalBExp σ b = true →
      Eval c₁ σ σ' tr →
      Eval (.ifCmd b c₁ c₂) σ σ' (bexpTrace b ++ [.br true] ++ tr)
  | ifFalse {b c₁ c₂ σ σ' tr} :
      evalBExp σ b = false →
      Eval c₂ σ σ' tr →
      Eval (.ifCmd b c₁ c₂) σ σ' (bexpTrace b ++ [.br false] ++ tr)
  | whileFalse {b body σ} :
      evalBExp σ b = false →
      Eval (.whileCmd b body) σ σ (bexpTrace b ++ [.br false])
  | whileTrue {b body σ σ' σ'' tr₁ tr₂} :
      evalBExp σ b = true →
      Eval body σ σ' tr₁ →
      Eval (.whileCmd b body) σ' σ'' tr₂ →
      Eval (.whileCmd b body) σ σ'' (bexpTrace b ++ [.br true] ++ tr₁ ++ tr₂)
  | ctSelect {σ x b e₁ e₂} :
      Eval (.ctSelect x b e₁ e₂) σ
        (Store.update σ x (if evalBExp σ b then evalAExp σ e₁ else evalAExp σ e₂))
        (bexpTrace b ++ aexpTrace e₁ ++ aexpTrace e₂ ++ [.mem x])

/-- Big-step operational semantics `Eval` is deterministic in both final store and trace. -/
theorem eval_deterministic {c : Cmd} {σ σ₁ σ₂ : Store} {tr₁ tr₂ : Trace}
    (h₁ : Eval c σ σ₁ tr₁) (h₂ : Eval c σ σ₂ tr₂) :
    σ₁ = σ₂ ∧ tr₁ = tr₂ := by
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
    | whileFalse _ =>
      exact ⟨rfl, rfl⟩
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

/-- Sequential composition is associative in the leakage-instrumented big-step semantics. -/
theorem eval_seq_assoc {c₁ c₂ c₃ : Cmd} {σ σ' : Store} {tr : Trace}
    (h : Eval (.seq (.seq c₁ c₂) c₃) σ σ' tr) :
    Eval (.seq c₁ (.seq c₂ c₃)) σ σ' tr := by
  cases h with
  | seq h₁₂ h₃ =>
    cases h₁₂ with
    | seq h₁ h₂ =>
      rw [List.append_assoc]
      exact Eval.seq h₁ (Eval.seq h₂ h₃)

/-! ## 6. Information Flow Control (IFC) and Constant-Time Typing -/

/--
Volpano-Smith-style IFC typing judgment `IfcTyped Γ pc c`.
Prevents both explicit (`high → low`) and implicit (branching under `pc = .high`) flows.
-/
inductive IfcTyped (Γ : SecCtx) : Level → Cmd → Prop where
  | skip {pc} :
      IfcTyped Γ pc .skip
  | assign {pc x e} :
      Level.leq (Level.join pc (aexpLevel Γ e)) (Γ x) →
      IfcTyped Γ pc (.assign x e)
  | seq {pc c₁ c₂} :
      IfcTyped Γ pc c₁ →
      IfcTyped Γ pc c₂ →
      IfcTyped Γ pc (.seq c₁ c₂)
  | ifCmd {pc b c₁ c₂} :
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) c₁ →
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) c₂ →
      IfcTyped Γ pc (.ifCmd b c₁ c₂)
  | whileCmd {pc b body} :
      IfcTyped Γ (Level.join pc (bexpLevel Γ b)) body →
      IfcTyped Γ pc (.whileCmd b body)
  | ctSelect {pc x b e₁ e₂} :
      Level.leq
        (Level.join pc
          (Level.join (bexpLevel Γ b)
            (Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂))))
        (Γ x) →
      IfcTyped Γ pc (.ctSelect x b e₁ e₂)

/--
Constant-Time typing judgment `CtTyped Γ c`.
Forbids branching (`ifCmd`, `whileCmd`) on `high` expressions while allowing `ctSelect`
on `high` conditions when the destination variable's level dominates the operands.
-/
inductive CtTyped (Γ : SecCtx) : Cmd → Prop where
  | skip :
      CtTyped Γ .skip
  | assign {x e} :
      Level.leq (aexpLevel Γ e) (Γ x) →
      CtTyped Γ (.assign x e)
  | seq {c₁ c₂} :
      CtTyped Γ c₁ →
      CtTyped Γ c₂ →
      CtTyped Γ (.seq c₁ c₂)
  | ifCmd {b c₁ c₂} :
      bexpLevel Γ b = .low →
      CtTyped Γ c₁ →
      CtTyped Γ c₂ →
      CtTyped Γ (.ifCmd b c₁ c₂)
  | whileCmd {b body} :
      bexpLevel Γ b = .low →
      CtTyped Γ body →
      CtTyped Γ (.whileCmd b body)
  | ctSelect {x b e₁ e₂} :
      Level.leq
        (Level.join (bexpLevel Γ b)
          (Level.join (aexpLevel Γ e₁) (aexpLevel Γ e₂)))
        (Γ x) →
      CtTyped Γ (.ctSelect x b e₁ e₂)

/-- Every constant-time typed command is also IFC-typed under `pc = .low`. -/
theorem ctTyped_implies_ifcTyped {Γ : SecCtx} {c : Cmd} (hct : CtTyped Γ c) :
    IfcTyped Γ .low c := by
  induction hct with
  | skip =>
    exact IfcTyped.skip
  | assign hle =>
    exact IfcTyped.assign (by simpa [Level.join_low_left] using hle)
  | seq _ _ ih₁ ih₂ =>
    exact IfcTyped.seq ih₁ ih₂
  | ifCmd hb _ _ ih₁ ih₂ =>
    apply IfcTyped.ifCmd
    · simpa [Level.join_low_left, hb] using ih₁
    · simpa [Level.join_low_left, hb] using ih₂
  | whileCmd hb _ ih =>
    apply IfcTyped.whileCmd
    simpa [Level.join_low_left, hb] using ih
  | ctSelect hle =>
    exact IfcTyped.ctSelect (by simpa [Level.join_low_left] using hle)

/-- PC subsumption (anti-monotonicity): lowering the program counter preserves `IfcTyped`. -/
theorem ifcTyped_pc_anti_monotone {Γ : SecCtx} {pc₁ pc₂ : Level} {c : Cmd}
    (htype : IfcTyped Γ pc₂ c) (hle : Level.leq pc₁ pc₂) :
    IfcTyped Γ pc₁ c := by
  induction htype generalizing pc₁ with
  | skip =>
    exact IfcTyped.skip
  | assign hax =>
    apply IfcTyped.assign
    exact Level.leq_trans (Level.join_mono hle (Level.leq_refl _)) hax
  | seq _ _ ih₁ ih₂ =>
    exact IfcTyped.seq (ih₁ hle) (ih₂ hle)
  | ifCmd _ _ ih₁ ih₂ =>
    apply IfcTyped.ifCmd
    · exact ih₁ (Level.join_mono hle (Level.leq_refl _))
    · exact ih₂ (Level.join_mono hle (Level.leq_refl _))
  | whileCmd _ ih =>
    apply IfcTyped.whileCmd
    exact ih (Level.join_mono hle (Level.leq_refl _))
  | ctSelect hax =>
    apply IfcTyped.ctSelect
    exact Level.leq_trans (Level.join_mono hle (Level.leq_refl _)) hax

/-! ## 7. Confinement Lemma & Mode 3 TINI Non-Interference -/

/--
Confinement Lemma: commands typed under `pc = .high` never modify any `low` variable.
-/
theorem confinement_lemma {Γ : SecCtx} {c : Cmd} {σ σ' : Store} {tr : Trace}
    (htype : IfcTyped Γ .high c) (heval : Eval c σ σ' tr) :
    LowEquiv Γ σ σ' := by
  induction heval with
  | skip =>
    exact lowEquiv_refl Γ _
  | assign =>
    cases htype with
    | assign hle =>
      rw [Level.join_high_left, Level.high_leq_iff] at hle
      exact lowEquiv_update_high hle
  | seq _ _ ih₁ ih₂ =>
    cases htype with
    | seq ht₁ ht₂ =>
      exact lowEquiv_trans (ih₁ ht₁) (ih₂ ht₂)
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
  | whileFalse _ =>
    exact lowEquiv_refl Γ _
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

/--
Main Mode 3 TINI Non-Interference Theorem:
If `c` is IFC-typed, and two terminating executions start from low-equivalent stores
`σ₁` and `σ₂`, then their final stores `σ₁'` and `σ₂'` are low-equivalent.
-/
theorem tini_noninterference {Γ : SecCtx} {pc : Level} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (htype : IfcTyped Γ pc c)
    (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁)
    (heval₂ : Eval c σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' := by
  induction heval₁ generalizing pc σ₂ σ₂' tr₂ with
  | skip =>
    cases heval₂
    exact hlow
  | @assign σ₁ x e =>
    cases heval₂
    cases htype with
    | assign hle =>
      cases hgx : Γ x with
      | high =>
        exact lowEquiv_update_high_both hlow hgx
      | low =>
        rw [hgx, Level.leq_low_iff, Level.join_eq_low_iff] at hle
        have ha : evalAExp σ₁ e = evalAExp σ₂ e := aexp_noninterference hlow hle.2
        rw [ha]
        exact lowEquiv_update_same hlow
  | seq _ _ ih₁ ih₂ =>
    cases heval₂ with
    | seq he₂a he₂b =>
      cases htype with
      | seq ht₁ ht₂ =>
        have hmid : LowEquiv Γ _ _ := ih₁ ht₁ hlow he₂a
        exact ih₂ ht₂ hmid he₂b
  | @ifTrue b c₁ c₂ σ₁ σ₁' tr₁ hb₁ he₁ ih =>
    cases htype with
    | ifCmd ht₁ ht₂ =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = true := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | ifTrue _ he₂ =>
          exact ih ht₁ hlow he₂
        | ifFalse hb₂f _ =>
          rw [hb₂] at hb₂f
          cases hb₂f
      | high =>
        rw [hblev, Level.join_high_right] at ht₁ ht₂
        have hconf₁ : LowEquiv Γ σ₁ σ₁' := confinement_lemma ht₁ he₁
        have hconf₂ : LowEquiv Γ σ₂ σ₂' :=
          confinement_lemma (IfcTyped.ifCmd (by simpa [Level.join_high_left] using ht₁)
                                            (by simpa [Level.join_high_left] using ht₂)) heval₂
        exact lowEquiv_trans (lowEquiv_symm hconf₁) (lowEquiv_trans hlow hconf₂)
  | @ifFalse b c₁ c₂ σ₁ σ₁' tr₁ hb₁ he₁ ih =>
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
        | ifFalse _ he₂ =>
          exact ih ht₂ hlow he₂
      | high =>
        rw [hblev, Level.join_high_right] at ht₁ ht₂
        have hconf₁ : LowEquiv Γ σ₁ σ₁' := confinement_lemma ht₂ he₁
        have hconf₂ : LowEquiv Γ σ₂ σ₂' :=
          confinement_lemma (IfcTyped.ifCmd (by simpa [Level.join_high_left] using ht₁)
                                            (by simpa [Level.join_high_left] using ht₂)) heval₂
        exact lowEquiv_trans (lowEquiv_symm hconf₁) (lowEquiv_trans hlow hconf₂)
  | @whileFalse b body σ₁ hb₁ =>
    cases htype with
    | whileCmd htbody =>
      cases hblev : bexpLevel Γ b with
      | low =>
        have hb₂ : evalBExp σ₂ b = false := by
          rw [← bexp_noninterference hlow hblev]
          exact hb₁
        cases heval₂ with
        | whileFalse _ =>
          exact hlow
        | whileTrue hb₂t _ _ =>
          rw [hb₂] at hb₂t
          cases hb₂t
      | high =>
        rw [hblev, Level.join_high_right] at htbody
        have hconf₂ : LowEquiv Γ σ₂ σ₂' :=
          confinement_lemma (IfcTyped.whileCmd (by simpa [Level.join_high_left] using htbody)) heval₂
        exact lowEquiv_trans hlow hconf₂
  | @whileTrue b body σ₁ σ₁m σ₁' tr₁a tr₁b hb₁ heBody₁ heLoop₁ ihBody ihLoop =>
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
          have hmid : LowEquiv Γ σ₁m _ := ihBody htbody hlow heBody₂
          exact ihLoop (IfcTyped.whileCmd htbody) hmid heLoop₂
      | high =>
        rw [hblev, Level.join_high_right] at htbody
        have htHigh : IfcTyped Γ .high (.whileCmd b body) :=
          IfcTyped.whileCmd (by simpa [Level.join_high_left] using htbody)
        have hconf₁ : LowEquiv Γ σ₁ σ₁' :=
          confinement_lemma htHigh (Eval.whileTrue hb₁ heBody₁ heLoop₁)
        have hconf₂ : LowEquiv Γ σ₂ σ₂' :=
          confinement_lemma htHigh heval₂
        exact lowEquiv_trans (lowEquiv_symm hconf₁) (lowEquiv_trans hlow hconf₂)
  | @ctSelect σ₁ x b e₁ e₂ =>
    cases heval₂
    cases htype with
    | ctSelect hle =>
      cases hgx : Γ x with
      | high =>
        exact lowEquiv_update_high_both hlow hgx
      | low =>
        rw [hgx, Level.leq_low_iff, Level.join_eq_low_iff,
            Level.join_eq_low_iff, Level.join_eq_low_iff] at hle
        have hb : evalBExp σ₁ b = evalBExp σ₂ b := bexp_noninterference hlow hle.2.1
        have he₁ : evalAExp σ₁ e₁ = evalAExp σ₂ e₁ := aexp_noninterference hlow hle.2.2.1
        have he₂ : evalAExp σ₁ e₂ = evalAExp σ₂ e₂ := aexp_noninterference hlow hle.2.2.2
        rw [hb, he₁, he₂]
        exact lowEquiv_update_same hlow

/-! ## 8. Main Constant-Time Leakage Equivalence Theorem -/

/--
Main Constant-Time Theorem:
If `c` is Constant-Time typed (`CtTyped Γ c`) and two executions start from low-equivalent
stores `σ₁` and `σ₂`, then their observable branch and memory-access traces are identical
(`tr₁ = tr₂`). An attacker observing the trace learns zero bits of `Secret`.
-/
theorem constant_time_trace_equiv {Γ : SecCtx} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hct : CtTyped Γ c)
    (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁)
    (heval₂ : Eval c σ₂ σ₂' tr₂) :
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
        have htr₁ : _ = _ := ih₁ hct₁ hlow he₂a
        have hmid : LowEquiv Γ _ _ :=
          tini_noninterference (ctTyped_implies_ifcTyped hct₁) hlow he₁a he₂a
        have htr₂ : _ = _ := ih₂ hct₂ hmid he₂b
        rw [htr₁, htr₂]
  | @ifTrue b c₁ c₂ σ₁ σ₁' tr₁ hb₁ _ ih =>
    cases hct with
    | ifCmd hblev hct₁ _ =>
      have hb₂ : evalBExp σ₂ b = true := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | ifTrue _ he₂ =>
        have htr := ih hct₁ hlow he₂
        rw [htr]
      | ifFalse hb₂f _ =>
        rw [hb₂] at hb₂f
        cases hb₂f
  | @ifFalse b c₁ c₂ σ₁ σ₁' tr₁ hb₁ _ ih =>
    cases hct with
    | ifCmd hblev _ hct₂ =>
      have hb₂ : evalBExp σ₂ b = false := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | ifTrue hb₂t _ =>
        rw [hb₂] at hb₂t
        cases hb₂t
      | ifFalse _ he₂ =>
        have htr := ih hct₂ hlow he₂
        rw [htr]
  | @whileFalse b body σ₁ hb₁ =>
    cases hct with
    | whileCmd hblev _ =>
      have hb₂ : evalBExp σ₂ b = false := by
        rw [← bexp_noninterference hlow hblev]
        exact hb₁
      cases heval₂ with
      | whileFalse _ =>
        rfl
      | whileTrue hb₂t _ _ =>
        rw [hb₂] at hb₂t
        cases hb₂t
  | @whileTrue b body σ₁ σ₁m σ₁' tr₁a tr₁b hb₁ heBody₁ _ ihBody ihLoop =>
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
        have htr₁ : tr₁a = _ := ihBody hctBody hlow heBody₂
        have hmid : LowEquiv Γ σ₁m _ :=
          tini_noninterference (ctTyped_implies_ifcTyped hctBody) hlow heBody₁ heBody₂
        have htr₂ : tr₁b = _ := ihLoop (CtTyped.whileCmd hblev hctBody) hmid heLoop₂
        rw [htr₁, htr₂]
  | ctSelect =>
    cases heval₂
    rfl

/-- Unified Mode 3 Security Theorem: any constant-time typed command simultaneously
    satisfies TINI non-interference and zero-leakage constant-time trace equivalence. -/
theorem ctTyped_unified_security {Γ : SecCtx} {c : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hct : CtTyped Γ c)
    (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval c σ₁ σ₁' tr₁)
    (heval₂ : Eval c σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' ∧ tr₁ = tr₂ := by
  have hifc : IfcTyped Γ .low c := ctTyped_implies_ifcTyped hct
  have hni : LowEquiv Γ σ₁' σ₂' := tini_noninterference hifc hlow heval₁ heval₂
  have htr : tr₁ = tr₂ := constant_time_trace_equiv hct hlow heval₁ heval₂
  exact ⟨hni, htr⟩

/-- Compositional Mode 3 security: sequential composition of constant-time commands
    jointly preserves both TINI low-equivalence and exact trace equivalence. -/
theorem ctTyped_seq_joint_security {Γ : SecCtx} {c₁ c₂ : Cmd}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hct₁ : CtTyped Γ c₁) (hct₂ : CtTyped Γ c₂)
    (hlow : LowEquiv Γ σ₁ σ₂)
    (heval₁ : Eval (.seq c₁ c₂) σ₁ σ₁' tr₁)
    (heval₂ : Eval (.seq c₁ c₂) σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' ∧ tr₁ = tr₂ := by
  have hctSeq : CtTyped Γ (.seq c₁ c₂) := CtTyped.seq hct₁ hct₂
  have hifcSeq : IfcTyped Γ .low (.seq c₁ c₂) := ctTyped_implies_ifcTyped hctSeq
  have hLowOut : LowEquiv Γ σ₁' σ₂' := tini_noninterference hifcSeq hlow heval₁ heval₂
  have hTrace : tr₁ = tr₂ := constant_time_trace_equiv hctSeq hlow heval₁ heval₂
  exact ⟨hLowOut, hTrace⟩

/-- Constant-time select emits an identical observable trace on any two stores,
    even when secret inputs differ arbitrarily. -/
theorem ctSelect_trace_store_independent {x : Var} {b : BExp} {e₁ e₂ : AExp}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (he₁ : Eval (.ctSelect x b e₁ e₂) σ₁ σ₁' tr₁)
    (he₂ : Eval (.ctSelect x b e₁ e₂) σ₂ σ₂' tr₂) :
    tr₁ = tr₂ := by
  cases he₁
  cases he₂
  rfl

/-- Writing a secret-conditioned `ctSelect` to a `high` destination preserves `LowEquiv`
    and emits a store-independent trace. -/
theorem ctSelect_high_dest_safe {Γ : SecCtx} {x : Var} {b : BExp} {e₁ e₂ : AExp}
    {σ₁ σ₁' σ₂ σ₂' : Store} {tr₁ tr₂ : Trace}
    (hx : Γ x = .high)
    (hlow : LowEquiv Γ σ₁ σ₂)
    (he₁ : Eval (.ctSelect x b e₁ e₂) σ₁ σ₁' tr₁)
    (he₂ : Eval (.ctSelect x b e₁ e₂) σ₂ σ₂' tr₂) :
    LowEquiv Γ σ₁' σ₂' ∧ tr₁ = tr₂ := by
  have hct : CtTyped Γ (.ctSelect x b e₁ e₂) := by
    apply CtTyped.ctSelect
    rw [hx]
    exact Level.high_top _
  exact ctTyped_unified_security hct hlow he₁ he₂

/-! ## 9. `Secret<T>` Buffer Drop Zeroization -/

/-- Backing byte buffer for Gift's `Secret<T>` wrapper. -/
structure SecretBuf where
  bytes : Array UInt8
  deriving DecidableEq, Repr

/--
Drop zeroization operation: overwrites every byte in the `Secret<T>` backing buffer with `0`.
-/
def zeroize (buf : SecretBuf) : SecretBuf :=
  { bytes := buf.bytes.map (fun _ => (0 : UInt8)) }

/-- Zeroization preserves the buffer length. -/
theorem secret_zeroize_size (buf : SecretBuf) :
    (zeroize buf).bytes.size = buf.bytes.size := by
  simp [zeroize]

/-- After `zeroize buf`, every valid index holds `0`. -/
theorem secret_zeroize_all_zero (buf : SecretBuf) (i : Nat)
    (h : i < (zeroize buf).bytes.size) :
    (zeroize buf).bytes[i] = 0 := by
  simp [zeroize]

/-- Any two `Secret<T>` buffers of equal length become identical after drop zeroization. -/
theorem secret_zeroize_indistinguishable {buf₁ buf₂ : SecretBuf}
    (hlen : buf₁.bytes.size = buf₂.bytes.size) :
    zeroize buf₁ = zeroize buf₂ := by
  cases buf₁ with
  | mk b₁ =>
    cases buf₂ with
    | mk b₂ =>
      simp only [zeroize, SecretBuf.mk.injEq]
      apply Array.ext
      · simp [hlen]
      · intro i hi₁ hi₂
        simp

/-- Drop zeroization is idempotent: zeroizing an already-zeroized buffer is a no-op. -/
theorem secret_zeroize_idempotent (buf : SecretBuf) :
    zeroize (zeroize buf) = zeroize buf := by
  apply secret_zeroize_indistinguishable
  exact secret_zeroize_size buf

/-- After drop zeroization, any valid byte index in two `Secret<T>` buffers reads identically
    as `0`, erasing any secret distinguishing byte. -/
theorem secret_zeroize_erases_difference (buf₁ buf₂ : SecretBuf) (i : Nat)
    (hi₁ : i < (zeroize buf₁).bytes.size)
    (hi₂ : i < (zeroize buf₂).bytes.size) :
    (zeroize buf₁).bytes[i] = (zeroize buf₂).bytes[i] ∧
    (zeroize buf₁).bytes[i] = 0 := by
  have h₁ : (zeroize buf₁).bytes[i] = 0 := secret_zeroize_all_zero buf₁ i hi₁
  have h₂ : (zeroize buf₂).bytes[i] = 0 := secret_zeroize_all_zero buf₂ i hi₂
  exact ⟨by rw [h₁, h₂], h₁⟩

/-! ## 10. Concrete Security Separation Examples -/

namespace Examples

def lowVar : Var := 0
def highVar : Var := 1
def highOut : Var := 2

def sampleCtx : SecCtx
  | 0 => .low
  | _ => .high

/-- Classic implicit flow: `if (highVar == 0) then lowVar := 1 else lowVar := 0`. -/
def implicitFlowCmd : Cmd :=
  .ifCmd (.eq (.var highVar) (.lit 0))
    (.assign lowVar (.lit 1))
    (.assign lowVar (.lit 0))

/-- IFC rejects the implicit flow. -/
theorem implicit_flow_rejected : ¬ IfcTyped sampleCtx .low implicitFlowCmd := by
  intro h
  cases h with
  | ifCmd ht₁ _ =>
    cases ht₁ with
    | assign hle =>
      simp [sampleCtx, lowVar, highVar, aexpLevel, bexpLevel, Level.join, Level.leq] at hle

/-- Secret branch with no low writes: `if (highVar == 0) then skip else skip`. -/
def secretBranchCmd : Cmd :=
  .ifCmd (.eq (.var highVar) (.lit 0)) .skip .skip

/-- IFC accepts `secretBranchCmd` (no low state is modified), but `CtTyped` rejects it. -/
theorem secret_branch_ifc_ok_ct_rejected :
    IfcTyped sampleCtx .low secretBranchCmd ∧ ¬ CtTyped sampleCtx secretBranchCmd := by
  constructor
  · exact IfcTyped.ifCmd IfcTyped.skip IfcTyped.skip
  · intro h
    cases h with
    | ifCmd hb _ _ =>
      simp [sampleCtx, highVar, bexpLevel, aexpLevel, Level.join] at hb

/-- Constant-time conditional select on a secret condition writing to a high output. -/
def ctSecretSelectCmd : Cmd :=
  .ctSelect highOut (.eq (.var highVar) (.lit 0)) (.lit 42) (.lit 99)

/-- `ctSecretSelectCmd` is both Constant-Time typed and IFC-typed. -/
theorem ct_select_well_typed :
    CtTyped sampleCtx ctSecretSelectCmd ∧ IfcTyped sampleCtx .low ctSecretSelectCmd := by
  have hct : CtTyped sampleCtx ctSecretSelectCmd := by
    apply CtTyped.ctSelect
    simp [sampleCtx, highOut, highVar, bexpLevel, aexpLevel, Level.join, Level.leq]
  exact ⟨hct, ctTyped_implies_ifcTyped hct⟩

/-- Two concrete stores agreeing on `lowVar = 0` while differing on `highVar` (`0` vs `1`). -/
def storeHigh0 : Store := fun x => if x = highVar then 0 else 0
def storeHigh1 : Store := fun x => if x = highVar then 1 else 0

/-- `storeHigh0` and `storeHigh1` are low-equivalent under `sampleCtx`. -/
theorem sample_stores_lowEquiv : LowEquiv sampleCtx storeHigh0 storeHigh1 := by
  intro x hx
  cases x with
  | zero =>
    simp [storeHigh0, storeHigh1, highVar]
  | succ _ =>
    simp [sampleCtx] at hx

/-- Classic explicit flow: `lowVar := highVar`. -/
def explicitFlowCmd : Cmd :=
  .assign lowVar (.var highVar)

/-- IFC rejects the explicit flow `lowVar := highVar`. -/
theorem explicit_flow_rejected : ¬ IfcTyped sampleCtx .low explicitFlowCmd := by
  intro h
  cases h with
  | assign hle =>
    simp [sampleCtx, lowVar, highVar, aexpLevel, Level.join, Level.leq] at hle

/-- Operational counterexample: `explicitFlowCmd` violates TINI non-interference on
    the low-equivalent stores `storeHigh0` and `storeHigh1`. -/
theorem explicit_flow_violates_noninterference :
    ∃ σ₁' σ₂' tr₁ tr₂,
      LowEquiv sampleCtx storeHigh0 storeHigh1 ∧
      Eval explicitFlowCmd storeHigh0 σ₁' tr₁ ∧
      Eval explicitFlowCmd storeHigh1 σ₂' tr₂ ∧
      ¬ LowEquiv sampleCtx σ₁' σ₂' := by
  refine ⟨_, _, _, _, sample_stores_lowEquiv, Eval.assign, Eval.assign, ?_⟩
  intro hLow
  have h0 := hLow lowVar rfl
  simp [Store.update, evalAExp, storeHigh0, storeHigh1, lowVar, highVar] at h0

/-- Operational counterexample: `implicitFlowCmd` violates TINI non-interference on
    low-equivalent stores `storeHigh0` and `storeHigh1`. -/
theorem implicit_flow_violates_noninterference :
    ∃ σ₁' σ₂' tr₁ tr₂,
      LowEquiv sampleCtx storeHigh0 storeHigh1 ∧
      Eval implicitFlowCmd storeHigh0 σ₁' tr₁ ∧
      Eval implicitFlowCmd storeHigh1 σ₂' tr₂ ∧
      ¬ LowEquiv sampleCtx σ₁' σ₂' := by
  have hb0 : evalBExp storeHigh0 (.eq (.var highVar) (.lit 0)) = true := by
    simp [evalBExp, evalAExp, storeHigh0, highVar]
  have hb1 : evalBExp storeHigh1 (.eq (.var highVar) (.lit 0)) = false := by
    simp [evalBExp, evalAExp, storeHigh1, highVar]
  have he1 : Eval implicitFlowCmd storeHigh0
      (Store.update storeHigh0 lowVar 1)
      (bexpTrace (.eq (.var highVar) (.lit 0)) ++ [.br true] ++ (aexpTrace (.lit 1) ++ [.mem lowVar])) :=
    Eval.ifTrue hb0 Eval.assign
  have he2 : Eval implicitFlowCmd storeHigh1
      (Store.update storeHigh1 lowVar 0)
      (bexpTrace (.eq (.var highVar) (.lit 0)) ++ [.br false] ++ (aexpTrace (.lit 0) ++ [.mem lowVar])) :=
    Eval.ifFalse hb1 Eval.assign
  refine ⟨_, _, _, _, sample_stores_lowEquiv, he1, he2, ?_⟩
  intro hLow
  have h0 := hLow lowVar rfl
  simp [Store.update, lowVar] at h0

/-- Operational IFC-vs-CT separation: `secretBranchCmd` preserves `LowEquiv` on final stores
    yet emits distinct branch traces (`tr₁ ≠ tr₂`), leaking the secret condition. -/
theorem secret_branch_leaks_trace_operationally :
    ∃ σ₁' σ₂' tr₁ tr₂,
      LowEquiv sampleCtx storeHigh0 storeHigh1 ∧
      Eval secretBranchCmd storeHigh0 σ₁' tr₁ ∧
      Eval secretBranchCmd storeHigh1 σ₂' tr₂ ∧
      LowEquiv sampleCtx σ₁' σ₂' ∧
      tr₁ ≠ tr₂ := by
  have hb0 : evalBExp storeHigh0 (.eq (.var highVar) (.lit 0)) = true := by
    simp [evalBExp, evalAExp, storeHigh0, highVar]
  have hb1 : evalBExp storeHigh1 (.eq (.var highVar) (.lit 0)) = false := by
    simp [evalBExp, evalAExp, storeHigh1, highVar]
  have he1 : Eval secretBranchCmd storeHigh0 storeHigh0
      (bexpTrace (.eq (.var highVar) (.lit 0)) ++ [.br true] ++ []) :=
    Eval.ifTrue hb0 Eval.skip
  have he2 : Eval secretBranchCmd storeHigh1 storeHigh1
      (bexpTrace (.eq (.var highVar) (.lit 0)) ++ [.br false] ++ []) :=
    Eval.ifFalse hb1 Eval.skip
  refine ⟨storeHigh0, storeHigh1, _, _, sample_stores_lowEquiv, he1, he2, sample_stores_lowEquiv, ?_⟩
  intro hEq
  simp [bexpTrace, aexpTrace, highVar] at hEq

/-- Operational constant-time witness: `ctSecretSelectCmd` computes distinct secret outputs
    (`42 ≠ 99`) while emitting identical traces (`tr₁ = tr₂`) and preserving `LowEquiv`. -/
theorem ct_select_secret_trace_invariant_operationally :
    ∃ σ₁' σ₂' tr₁ tr₂,
      LowEquiv sampleCtx storeHigh0 storeHigh1 ∧
      Eval ctSecretSelectCmd storeHigh0 σ₁' tr₁ ∧
      Eval ctSecretSelectCmd storeHigh1 σ₂' tr₂ ∧
      LowEquiv sampleCtx σ₁' σ₂' ∧
      tr₁ = tr₂ ∧
      σ₁' highOut ≠ σ₂' highOut := by
  refine ⟨_, _, _, _, sample_stores_lowEquiv, Eval.ctSelect, Eval.ctSelect, ?_, rfl, ?_⟩
  · exact (ctTyped_unified_security ct_select_well_typed.1 sample_stores_lowEquiv Eval.ctSelect Eval.ctSelect).1
  · intro hOut
    simp [Store.update, evalBExp, evalAExp, storeHigh0, storeHigh1, highVar, highOut] at hOut

/-- Constant-time select writing a secret-dependent result into a `low` variable. -/
def ctSelectLeakCmd : Cmd :=
  .ctSelect lowVar (.eq (.var highVar) (.lit 0)) (.lit 42) (.lit 99)

/-- Both `CtTyped` and `IfcTyped` reject `ctSelect` targeting a `low` destination on a secret guard. -/
theorem ct_select_to_low_on_secret_rejected :
    ¬ CtTyped sampleCtx ctSelectLeakCmd ∧ ¬ IfcTyped sampleCtx .low ctSelectLeakCmd := by
  constructor
  · intro h
    cases h with
    | ctSelect hle =>
      simp [sampleCtx, lowVar, highVar, bexpLevel, aexpLevel, Level.join, Level.leq] at hle
  · intro h
    cases h with
    | ctSelect hle =>
      simp [sampleCtx, lowVar, highVar, bexpLevel, aexpLevel, Level.join, Level.leq] at hle

end Examples

end Gift.Security.Mode3

/-! ## 11. Axiom Audit -/
