-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(VerificationAndTCB)
/-
  Gift10_CompilerPassSimulation.lean
  ==============================================================================
  Gift Doc 99 — CompCert-Style Compiler Pass Forward Simulation,
  Pipeline Composition (P0 -> P1 -> ... -> P8),
  Determinism => Backward Simulation, and ANF / DCE Semantic Preservation.

  Self-contained pure Lean 4.36.0 formalization (no Mathlib, zero `sorry`,
  zero custom `axiom`, zero `admit`).
-/

namespace GiftCompilerSim

/-! ## Part 1: Labeled Transition Systems & Observable Event Traces -/

/-- A Labeled Transition System (CompCert-style) parameterized by observable `Event`s. -/
structure Lts (Event : Type) where
  State : Type
  init  : State
  step  : State → Option Event → State → Prop
  final : State → Int → Prop

/-- Convert an optional single-step event into a trace fragment. -/
def emit {Event : Type} (ev : Option Event) : List Event :=
  match ev with
  | none   => []
  | some e => [e]

/-- Multi-step execution accumulating observable events in execution order. -/
inductive StarStep {Event : Type} (L : Lts Event) :
    L.State → List Event → L.State → Prop where
  | refl (s : L.State) :
      StarStep L s [] s
  | step {s₁ s₂ s₃ : L.State} {ev : Option Event} {tr : List Event} :
      L.step s₁ ev s₂ →
      StarStep L s₂ tr s₃ →
      StarStep L s₁ (emit ev ++ tr) s₃

/-- Lift a single transition to a one-step `StarStep`. -/
theorem StarStep.single {Event : Type} {L : Lts Event}
    {s₁ s₂ : L.State} {ev : Option Event}
    (h : L.step s₁ ev s₂) :
    StarStep L s₁ (emit ev) s₂ := by
  have h1 := StarStep.step h (StarStep.refl s₂)
  simpa using h1

/-- Multi-step executions compose sequentially with trace concatenation. -/
theorem StarStep.trans {Event : Type} {L : Lts Event}
    {s₁ s₂ s₃ : L.State} {tr₁ tr₂ : List Event}
    (h₁ : StarStep L s₁ tr₁ s₂)
    (h₂ : StarStep L s₂ tr₂ s₃) :
    StarStep L s₁ (tr₁ ++ tr₂) s₃ := by
  induction h₁ with
  | refl _ =>
      simpa using h₂
  | step hstep _ ih =>
      rw [List.append_assoc]
      exact StarStep.step hstep (ih h₂)

/-- An LTS terminates with observable trace `tr` and exit/return value `r`. -/
def Terminates {Event : Type} (L : Lts Event) (tr : List Event) (r : Int) : Prop :=
  ∃ sf, StarStep L L.init tr sf ∧ L.final sf r

/-! ## Part 2: Forward Simulation & Pipeline Composition -/

/-- CompCert-style (star) forward simulation from `L₁` to `L₂`.
    Each single step of `L₁` is simulated by zero or more steps of `L₂`
    producing the exact same observable event fragment. -/
structure ForwardSim {Event : Type} (L₁ L₂ : Lts Event) where
  R         : L₁.State → L₂.State → Prop
  sim_init  : R L₁.init L₂.init
  sim_final : ∀ {s₁ s₂ r}, R s₁ s₂ → L₁.final s₁ r → L₂.final s₂ r
  sim_step  : ∀ {s₁ s₁' s₂ ev},
                R s₁ s₂ →
                L₁.step s₁ ev s₁' →
                ∃ s₂', StarStep L₂ s₂ (emit ev) s₂' ∧ R s₁' s₂'

/-- Forward simulation lifts from single steps to arbitrary-length `StarStep` traces. -/
theorem forwardSim_preserves_star {Event : Type} {L₁ L₂ : Lts Event}
    (sim : ForwardSim L₁ L₂)
    {s₁ s₁' : L₁.State} {tr : List Event} {s₂ : L₂.State}
    (hstar : StarStep L₁ s₁ tr s₁')
    (hrel : sim.R s₁ s₂) :
    ∃ s₂', StarStep L₂ s₂ tr s₂' ∧ sim.R s₁' s₂' := by
  induction hstar generalizing s₂ with
  | refl _ =>
      exact ⟨s₂, StarStep.refl s₂, hrel⟩
  | step hstep _ ih =>
      obtain ⟨s₂_mid, hstar_mid, hrel_mid⟩ := sim.sim_step hrel hstep
      obtain ⟨s₂_end, hstar_end, hrel_end⟩ := ih hrel_mid
      exact ⟨s₂_end, StarStep.trans hstar_mid hstar_end, hrel_end⟩

/-- Forward simulation preserves terminating executions (both return value and trace). -/
theorem forwardSim_preserves_terminates {Event : Type} {L₁ L₂ : Lts Event}
    (sim : ForwardSim L₁ L₂)
    {tr : List Event} {r : Int}
    (hterm : Terminates L₁ tr r) :
    Terminates L₂ tr r := by
  obtain ⟨sf₁, hstar₁, hfin₁⟩ := hterm
  obtain ⟨sf₂, hstar₂, hrel⟩ := forwardSim_preserves_star sim hstar₁ sim.sim_init
  exact ⟨sf₂, hstar₂, sim.sim_final hrel hfin₁⟩

/-- Reflexivity of forward simulation: every LTS simulates itself. -/
def forwardSim_refl {Event : Type} (L : Lts Event) : ForwardSim L L where
  R := fun s₁ s₂ => s₁ = s₂
  sim_init := rfl
  sim_final := fun hEq hfin => hEq ▸ hfin
  sim_step := fun hEq hstep => ⟨_, StarStep.single (hEq ▸ hstep), rfl⟩

/-- Transitivity / vertical composition of forward simulations.
    Composing pass `L₁ → L₂` with pass `L₂ → L₃` yields a single forward simulation `L₁ → L₃`. -/
def forwardSim_comp {Event : Type} {L₁ L₂ L₃ : Lts Event}
    (sim₁₂ : ForwardSim L₁ L₂)
    (sim₂₃ : ForwardSim L₂ L₃) :
    ForwardSim L₁ L₃ where
  R := fun s₁ s₃ => ∃ s₂, sim₁₂.R s₁ s₂ ∧ sim₂₃.R s₂ s₃
  sim_init := ⟨L₂.init, sim₁₂.sim_init, sim₂₃.sim_init⟩
  sim_final := fun ⟨_, h₁₂, h₂₃⟩ hfin₁ =>
    sim₂₃.sim_final h₂₃ (sim₁₂.sim_final h₁₂ hfin₁)
  sim_step := fun ⟨_, h₁₂, h₂₃⟩ hstep₁ => by
    obtain ⟨s₂', hstar₂, h₁₂'⟩ := sim₁₂.sim_step h₁₂ hstep₁
    obtain ⟨s₃', hstar₃, h₂₃'⟩ := forwardSim_preserves_star sim₂₃ hstar₂ h₂₃
    exact ⟨s₃', hstar₃, ⟨s₂', h₁₂', h₂₃'⟩⟩

/-- End-to-end 8-pass pipeline composition (`P0 → P1 → P2 → P3 → P4 → P5 → P6 → P7 → P8`). -/
def forwardSim_pipeline_8 {Event : Type}
    {P0 P1 P2 P3 P4 P5 P6 P7 P8 : Lts Event}
    (s01 : ForwardSim P0 P1) (s12 : ForwardSim P1 P2)
    (s23 : ForwardSim P2 P3) (s34 : ForwardSim P3 P4)
    (s45 : ForwardSim P4 P5) (s56 : ForwardSim P5 P6)
    (s67 : ForwardSim P6 P7) (s78 : ForwardSim P7 P8) :
    ForwardSim P0 P8 :=
  forwardSim_comp s01
    (forwardSim_comp s12
      (forwardSim_comp s23
        (forwardSim_comp s34
          (forwardSim_comp s45
            (forwardSim_comp s56
              (forwardSim_comp s67 s78))))))

/-! ## Part 3: Determinism => Backward Simulation (CompCert Theorem) -/

/-- An LTS is deterministic if transitions are functional, final states cannot step,
    and each final state has a unique return value. -/
structure Deterministic {Event : Type} (L : Lts Event) : Prop where
  det_step         : ∀ {s ev₁ ev₂ s₁ s₂},
                       L.step s ev₁ s₁ → L.step s ev₂ s₂ → ev₁ = ev₂ ∧ s₁ = s₂
  det_final_nostep : ∀ {s r ev s'},
                       L.final s r → L.step s ev s' → False
  det_final_unique : ∀ {s r₁ r₂},
                       L.final s r₁ → L.final s r₂ → r₁ = r₂

/-- In a deterministic LTS, any two terminating executions from the same state
    produce the exact same return value and observable trace. -/
theorem deterministic_star_final_unique {Event : Type} {L : Lts Event}
    (hdet : Deterministic L)
    {s sf₁ sf₂ : L.State} {tr₁ tr₂ : List Event} {r₁ r₂ : Int}
    (hstar₁ : StarStep L s tr₁ sf₁) (hfin₁ : L.final sf₁ r₁)
    (hstar₂ : StarStep L s tr₂ sf₂) (hfin₂ : L.final sf₂ r₂) :
    r₁ = r₂ ∧ tr₁ = tr₂ := by
  induction hstar₁ generalizing tr₂ with
  | refl s =>
      cases hstar₂ with
      | refl _ =>
          exact ⟨hdet.det_final_unique hfin₁ hfin₂, rfl⟩
      | step hstep₂ _ =>
          exact False.elim (hdet.det_final_nostep hfin₁ hstep₂)
  | step hstep₁ hrest₁ ih =>
      cases hstar₂ with
      | refl _ =>
          exact False.elim (hdet.det_final_nostep hfin₂ hstep₁)
      | step hstep₂ hrest₂ =>
          obtain ⟨hev, hs⟩ := hdet.det_step hstep₁ hstep₂
          subst hev
          subst hs
          obtain ⟨hr, htr⟩ := ih hfin₁ hrest₂
          exact ⟨hr, congrArg (emit _ ++ ·) htr⟩

/-- **CompCert Determinism Theorem**:
    If `ForwardSim L₁ L₂`, `L₂` is deterministic, and `L₁` terminates with result `r`
    and trace `tr`, then EVERY terminating execution of `L₂` produces the exact same
    result `r` and observable trace `tr`. -/
theorem forwardSim_implies_backward_final {Event : Type} {L₁ L₂ : Lts Event}
    (sim : ForwardSim L₁ L₂)
    (hdet : Deterministic L₂)
    {tr₁ tr₂ : List Event} {r₁ r₂ : Int}
    (hterm₁ : Terminates L₁ tr₁ r₁)
    (hterm₂ : Terminates L₂ tr₂ r₂) :
    r₂ = r₁ ∧ tr₂ = tr₁ := by
  obtain ⟨sf₂', hstar₂', hfin₂'⟩ := forwardSim_preserves_terminates sim hterm₁
  obtain ⟨sf₂, hstar₂, hfin₂⟩ := hterm₂
  exact deterministic_star_final_unique hdet hstar₂ hfin₂ hstar₂' hfin₂'

/-! ## Part 4: Concrete Source & ANF Expression Languages -/

abbrev Var := Nat
abbrev Env := Var → Int

/-- Environment extension updating variable `x` to value `v`. -/
def Env.extend (ρ : Env) (x : Var) (v : Int) : Env :=
  fun y => if y = x then v else ρ y

theorem Env.extend_eq (ρ : Env) (x : Var) (v : Int) :
    Env.extend ρ x v x = v := by
  simp [Env.extend]

theorem Env.extend_ne (ρ : Env) (x y : Var) (v : Int) (h : y ≠ x) :
    Env.extend ρ x v y = ρ y := by
  simp [Env.extend, h]

/-- Binary arithmetic operators. -/
inductive BinOp where
  | add
  | sub
  | mul
  deriving DecidableEq, Repr

def evalBinOp (op : BinOp) (a b : Int) : Int :=
  match op with
  | .add => a + b
  | .sub => a - b
  | .mul => a * b

/-- Source expression language with nested subexpressions, `let`-bindings, and conditionals. -/
inductive SrcExpr where
  | lit (n : Int)
  | var (x : Var)
  | binop (op : BinOp) (e₁ e₂ : SrcExpr)
  | letE (x : Var) (e₁ e₂ : SrcExpr)
  | ifZero (cond tBranch fBranch : SrcExpr)
  deriving Repr

/-- Big-step evaluator for `SrcExpr`. -/
def evalSrc (ρ : Env) : SrcExpr → Int
  | .lit n => n
  | .var x => ρ x
  | .binop op e₁ e₂ => evalBinOp op (evalSrc ρ e₁) (evalSrc ρ e₂)
  | .letE x e₁ e₂ =>
      let v₁ := evalSrc ρ e₁
      evalSrc (Env.extend ρ x v₁) e₂
  | .ifZero c t f =>
      if evalSrc ρ c == 0 then evalSrc ρ t else evalSrc ρ f

/-- Upper bound strictly greater than all variables appearing in `e`. -/
def srcBound : SrcExpr → Nat
  | .lit _ => 0
  | .var x => x + 1
  | .binop _ e₁ e₂ => max (srcBound e₁) (srcBound e₂)
  | .letE x e₁ e₂ => max (x + 1) (max (srcBound e₁) (srcBound e₂))
  | .ifZero c t f => max (srcBound c) (max (srcBound t) (srcBound f))

/-- Agreement of environments below `srcBound e` implies identical evaluation. -/
theorem evalSrc_agree {e : SrcExpr} {ρ₁ ρ₂ : Env} {b : Nat}
    (hb : srcBound e ≤ b)
    (hagree : ∀ y, y < b → ρ₁ y = ρ₂ y) :
    evalSrc ρ₁ e = evalSrc ρ₂ e := by
  induction e generalizing ρ₁ ρ₂ b with
  | lit n => rfl
  | var x =>
      simp only [srcBound] at hb
      exact hagree x (Nat.lt_of_lt_of_le (Nat.lt_succ_self x) hb)
  | binop op e₁ e₂ ih₁ ih₂ =>
      simp only [srcBound] at hb
      have hb₁ : srcBound e₁ ≤ b := Nat.le_trans (Nat.le_max_left _ _) hb
      have hb₂ : srcBound e₂ ≤ b := Nat.le_trans (Nat.le_max_right _ _) hb
      simp only [evalSrc, ih₁ hb₁ hagree, ih₂ hb₂ hagree]
  | letE x e₁ e₂ ih₁ ih₂ =>
      simp only [srcBound] at hb
      have hxb : x + 1 ≤ b := Nat.le_trans (Nat.le_max_left _ _) hb
      have hrest : max (srcBound e₁) (srcBound e₂) ≤ b :=
        Nat.le_trans (Nat.le_max_right _ _) hb
      have hb₁ : srcBound e₁ ≤ b := Nat.le_trans (Nat.le_max_left _ _) hrest
      have hb₂ : srcBound e₂ ≤ b := Nat.le_trans (Nat.le_max_right _ _) hrest
      have hv : evalSrc ρ₁ e₁ = evalSrc ρ₂ e₁ := ih₁ hb₁ hagree
      simp only [evalSrc, hv]
      apply ih₂ hb₂
      intro y hy
      by_cases hyx : y = x
      · subst hyx; simp [Env.extend]
      · simp [Env.extend, hyx, hagree y hy]
  | ifZero c t f ihc iht ihf =>
      simp only [srcBound] at hb
      have hbc : srcBound c ≤ b := Nat.le_trans (Nat.le_max_left _ _) hb
      have htf : max (srcBound t) (srcBound f) ≤ b :=
        Nat.le_trans (Nat.le_max_right _ _) hb
      have hbt : srcBound t ≤ b := Nat.le_trans (Nat.le_max_left _ _) htf
      have hbf : srcBound f ≤ b := Nat.le_trans (Nat.le_max_right _ _) htf
      simp only [evalSrc, ihc hbc hagree, iht hbt hagree, ihf hbf hagree]

/-- Atomic expressions in A-Normal Form (literals or variables). -/
inductive Atom where
  | lit (n : Int)
  | var (x : Var)
  deriving DecidableEq, Repr

def evalAtom (ρ : Env) : Atom → Int
  | .lit n => n
  | .var x => ρ x

def atomBound : Atom → Nat
  | .lit _ => 0
  | .var x => x + 1

theorem evalAtom_agree {a : Atom} {ρ₁ ρ₂ : Env} {b : Nat}
    (hb : atomBound a ≤ b)
    (hagree : ∀ y, y < b → ρ₁ y = ρ₂ y) :
    evalAtom ρ₁ a = evalAtom ρ₂ a := by
  cases a with
  | lit _ => rfl
  | var x =>
      simp only [atomBound] at hb
      exact hagree x (Nat.lt_of_lt_of_le (Nat.lt_succ_self x) hb)

/-- Primitive right-hand sides in ANF: operands are strictly atomic. -/
inductive Prim where
  | atom (a : Atom)
  | binop (op : BinOp) (a₁ a₂ : Atom)
  deriving DecidableEq, Repr

def evalPrim (ρ : Env) : Prim → Int
  | .atom a => evalAtom ρ a
  | .binop op a₁ a₂ => evalBinOp op (evalAtom ρ a₁) (evalAtom ρ a₂)

/-- A-Normal Form (ANF) expression IR. -/
inductive AnfExpr where
  | halt (a : Atom)
  | letPrim (x : Var) (p : Prim) (body : AnfExpr)
  | letJoin (x : Var) (rhs : AnfExpr) (body : AnfExpr)
  | ifZero (cond : Atom) (tBranch fBranch : AnfExpr)
  deriving Repr

/-- Big-step evaluator for `AnfExpr`. -/
def evalAnf (ρ : Env) : AnfExpr → Int
  | .halt a => evalAtom ρ a
  | .letPrim x p body =>
      let v := evalPrim ρ p
      evalAnf (Env.extend ρ x v) body
  | .letJoin x rhs body =>
      let v := evalAnf ρ rhs
      evalAnf (Env.extend ρ x v) body
  | .ifZero c t f =>
      if evalAtom ρ c == 0 then evalAnf ρ t else evalAnf ρ f

/-! ## Part 5: Concrete ANF Lowering Pass (`toAnf`) & Soundness Proof -/

/-- Continuation-passing ANF conversion threading a fresh-variable counter `next`. -/
def toAnfAux (e : SrcExpr) (next : Var) (k : Atom → Var → AnfExpr) : AnfExpr :=
  match e with
  | .lit n => k (.lit n) next
  | .var x => k (.var x) next
  | .binop op e₁ e₂ =>
      toAnfAux e₁ next fun a₁ n₁ =>
        toAnfAux e₂ n₁ fun a₂ n₂ =>
          .letPrim n₂ (.binop op a₁ a₂) (k (.var n₂) (n₂ + 1))
  | .letE x e₁ e₂ =>
      let r := next
      .letJoin r
        (toAnfAux e₁ (r + 1) fun a₁ n₁ =>
          .letPrim x (.atom a₁) (toAnfAux e₂ n₁ fun a₂ _ => .halt a₂))
        (k (.var r) (r + 1))
  | .ifZero c t f =>
      toAnfAux c next fun ac nc =>
        .letJoin nc
          (.ifZero ac
            (toAnfAux t (nc + 1) fun at_ _ => .halt at_)
            (toAnfAux f (nc + 1) fun af_ _ => .halt af_))
          (k (.var nc) (nc + 1))

/-- Top-level ANF lowering pass: `SrcExpr → AnfExpr`. -/
def toAnf (e : SrcExpr) : AnfExpr :=
  toAnfAux e (srcBound e) (fun a _ => .halt a)

/-- Core CPS invariant for `toAnfAux`: preserves exact source semantics and
    only allocates temporaries `≥ next`, never clobbering variables `< next`. -/
theorem toAnfAux_sound (e : SrcExpr) :
    ∀ (next : Var) (k : Atom → Var → AnfExpr) (ρ : Env) (target : Int),
      srcBound e ≤ next →
      (∀ (a : Atom) (n' : Var) (ρ' : Env),
        next ≤ n' →
        atomBound a ≤ n' →
        (∀ y, y < next → ρ' y = ρ y) →
        evalAtom ρ' a = evalSrc ρ e →
        evalAnf ρ' (k a n') = target) →
      evalAnf ρ (toAnfAux e next k) = target := by
  induction e with
  | lit n =>
      intro next k ρ target _ hk
      exact hk (.lit n) next ρ (Nat.le_refl _) (Nat.zero_le _) (fun _ _ => rfl) rfl
  | var x =>
      intro next k ρ target hb hk
      simp only [srcBound] at hb
      exact hk (.var x) next ρ (Nat.le_refl _) hb (fun _ _ => rfl) rfl
  | binop op e₁ e₂ ih₁ ih₂ =>
      intro next k ρ target hb hk
      simp only [srcBound] at hb
      have hb₁ : srcBound e₁ ≤ next := Nat.le_trans (Nat.le_max_left _ _) hb
      have hb₂ : srcBound e₂ ≤ next := Nat.le_trans (Nat.le_max_right _ _) hb
      simp only [toAnfAux]
      apply ih₁ next _ ρ target hb₁
      intro a₁ n₁ ρ₁ hle₁ hab₁ hagree₁ hev₁
      have hb₂' : srcBound e₂ ≤ n₁ := Nat.le_trans hb₂ hle₁
      apply ih₂ n₁ _ ρ₁ target hb₂'
      intro a₂ n₂ ρ₂ hle₂ hab₂ hagree₂ hev₂
      have hev₁' : evalAtom ρ₂ a₁ = evalSrc ρ e₁ := by
        rw [evalAtom_agree hab₁ hagree₂, hev₁]
      have hev₂' : evalAtom ρ₂ a₂ = evalSrc ρ e₂ := by
        rw [hev₂, evalSrc_agree hb₂ hagree₁]
      simp only [evalAnf, evalPrim, hev₁', hev₂']
      apply hk (.var n₂) (n₂ + 1) (Env.extend ρ₂ n₂ (evalBinOp op (evalSrc ρ e₁) (evalSrc ρ e₂)))
      · exact Nat.le_trans (Nat.le_trans hle₁ hle₂) (Nat.le_succ _)
      · exact Nat.le_refl _
      · intro y hy
        have hyn₁ : y < n₁ := Nat.lt_of_lt_of_le hy hle₁
        have hyn₂ : y < n₂ := Nat.lt_of_lt_of_le hyn₁ hle₂
        have hne : y ≠ n₂ := Nat.ne_of_lt hyn₂
        rw [Env.extend_ne _ _ _ _ hne, hagree₂ y hyn₁, hagree₁ y hy]
      · simp [evalAtom, Env.extend, evalSrc]
  | letE x e₁ e₂ ih₁ ih₂ =>
      intro next k ρ target hb hk
      simp only [srcBound] at hb
      have hrest : max (srcBound e₁) (srcBound e₂) ≤ next :=
        Nat.le_trans (Nat.le_max_right _ _) hb
      have hb₁ : srcBound e₁ ≤ next := Nat.le_trans (Nat.le_max_left _ _) hrest
      have hb₂ : srcBound e₂ ≤ next := Nat.le_trans (Nat.le_max_right _ _) hrest
      simp only [toAnfAux, evalAnf]
      have hrhs :
          evalAnf ρ
            (toAnfAux e₁ (next + 1) fun a₁ n₁ =>
              AnfExpr.letPrim x (Prim.atom a₁)
                (toAnfAux e₂ n₁ fun a₂ _ => AnfExpr.halt a₂)) =
          evalSrc ρ (SrcExpr.letE x e₁ e₂) := by
        apply ih₁ (next + 1) _ ρ _ (Nat.le_trans hb₁ (Nat.le_succ _))
        intro a₁ n₁ ρ₁ hle₁ _ hagree₁ hev₁
        simp only [evalAnf, evalPrim, hev₁]
        apply ih₂ n₁ _ (Env.extend ρ₁ x (evalSrc ρ e₁)) _
          (Nat.le_trans hb₂ (Nat.le_trans (Nat.le_succ _) hle₁))
        intro a₂ _ ρ₂ _ _ _ hev₂
        simp only [evalAnf, hev₂, evalSrc]
        apply evalSrc_agree hb₂
        intro y hy
        by_cases hyx : y = x
        · subst hyx; simp [Env.extend]
        · simp [Env.extend, hyx, hagree₁ y (Nat.lt_succ_of_lt hy)]
      rw [hrhs]
      apply hk (.var next) (next + 1) (Env.extend ρ next (evalSrc ρ (.letE x e₁ e₂)))
      · exact Nat.le_succ _
      · exact Nat.le_refl _
      · intro y hy
        exact Env.extend_ne _ _ _ _ (Nat.ne_of_lt hy)
      · simp [evalAtom, Env.extend]
  | ifZero c t f ihc iht ihf =>
      intro next k ρ target hb hk
      simp only [srcBound] at hb
      have hbc : srcBound c ≤ next := Nat.le_trans (Nat.le_max_left _ _) hb
      have htf : max (srcBound t) (srcBound f) ≤ next :=
        Nat.le_trans (Nat.le_max_right _ _) hb
      have hbt : srcBound t ≤ next := Nat.le_trans (Nat.le_max_left _ _) htf
      have hbf : srcBound f ≤ next := Nat.le_trans (Nat.le_max_right _ _) htf
      simp only [toAnfAux]
      apply ihc next _ ρ target hbc
      intro ac nc ρc hlec _ hagreec hevc
      simp only [evalAnf]
      have ht_eval :
          evalAnf ρc (toAnfAux t (nc + 1) fun at_ _ => AnfExpr.halt at_) = evalSrc ρ t := by
        apply iht (nc + 1) _ ρc _ (Nat.le_trans hbt (Nat.le_trans hlec (Nat.le_succ _)))
        intro at_ _ ρt _ _ _ hevt
        simp only [evalAnf, hevt]
        exact evalSrc_agree hbt hagreec
      have hf_eval :
          evalAnf ρc (toAnfAux f (nc + 1) fun af_ _ => AnfExpr.halt af_) = evalSrc ρ f := by
        apply ihf (nc + 1) _ ρc _ (Nat.le_trans hbf (Nat.le_trans hlec (Nat.le_succ _)))
        intro af_ _ ρf _ _ _ hevf
        simp only [evalAnf, hevf]
        exact evalSrc_agree hbf hagreec
      have hbranch :
          (if evalAtom ρc ac == 0 then
            evalAnf ρc (toAnfAux t (nc + 1) fun at_ _ => AnfExpr.halt at_)
          else
            evalAnf ρc (toAnfAux f (nc + 1) fun af_ _ => AnfExpr.halt af_)) =
          evalSrc ρ (SrcExpr.ifZero c t f) := by
        rw [hevc, ht_eval, hf_eval]
        rfl
      rw [hbranch]
      apply hk (.var nc) (nc + 1) (Env.extend ρc nc (evalSrc ρ (.ifZero c t f)))
      · exact Nat.le_trans hlec (Nat.le_succ _)
      · exact Nat.le_refl _
      · intro y hy
        have hync : y < nc := Nat.lt_of_lt_of_le hy hlec
        rw [Env.extend_ne _ _ _ _ (Nat.ne_of_lt hync), hagreec y hy]
      · simp [evalAtom, Env.extend]

/-- **ANF Semantic Preservation Theorem**:
    For every source expression `e` and environment `ρ`,
    evaluating the ANF-lowered program yields the exact same result as `evalSrc`. -/
theorem toAnf_sound (ρ : Env) (e : SrcExpr) :
    evalAnf ρ (toAnf e) = evalSrc ρ e := by
  unfold toAnf
  apply toAnfAux_sound e (srcBound e) (fun a _ => .halt a) ρ (evalSrc ρ e) (Nat.le_refl _)
  intro a _ ρ' _ _ _ hev
  exact hev

/-! ## Part 6: Concrete Dead Code Elimination Pass (`dce`) & Soundness Proof -/

/-- Decidable check whether variable `x` occurs free in an `Atom`. -/
def freeInAtom (x : Var) : Atom → Bool
  | .lit _ => false
  | .var y => y == x

/-- Decidable check whether variable `x` occurs free in a `Prim`. -/
def freeInPrim (x : Var) : Prim → Bool
  | .atom a => freeInAtom x a
  | .binop _ a₁ a₂ => freeInAtom x a₁ || freeInAtom x a₂

/-- Decidable check whether variable `x` occurs free in an `AnfExpr`. -/
def freeInAnf (x : Var) : AnfExpr → Bool
  | .halt a => freeInAtom x a
  | .letPrim y p body =>
      freeInPrim x p || (if y == x then false else freeInAnf x body)
  | .letJoin y rhs body =>
      freeInAnf x rhs || (if y == x then false else freeInAnf x body)
  | .ifZero c t f =>
      freeInAtom x c || freeInAnf x t || freeInAnf x f

/-- Purity predicate for ANF primitives (all primitives in this pure IR fragment are pure). -/
def isPurePrim : Prim → Bool
  | .atom _ => true
  | .binop _ _ _ => true

/-- Purity predicate for ANF expressions. -/
def isPureAnf : AnfExpr → Bool
  | .halt _ => true
  | .letPrim _ p body => isPurePrim p && isPureAnf body
  | .letJoin _ rhs body => isPureAnf rhs && isPureAnf body
  | .ifZero _ t f => isPureAnf t && isPureAnf f

/-- Updating an unused variable does not affect `evalAtom`. -/
theorem evalAtom_unused (a : Atom) (ρ : Env) (x : Var) (v : Int)
    (h : freeInAtom x a = false) :
    evalAtom (Env.extend ρ x v) a = evalAtom ρ a := by
  cases a with
  | lit _ => rfl
  | var y =>
      simp only [freeInAtom, beq_eq_false_iff_ne] at h
      exact Env.extend_ne ρ x y v h

/-- Updating an unused variable does not affect `evalPrim`. -/
theorem evalPrim_unused (p : Prim) (ρ : Env) (x : Var) (v : Int)
    (h : freeInPrim x p = false) :
    evalPrim (Env.extend ρ x v) p = evalPrim ρ p := by
  cases p with
  | atom a =>
      exact evalAtom_unused a ρ x v h
  | binop op a₁ a₂ =>
      simp only [freeInPrim, Bool.or_eq_false_iff] at h
      simp only [evalPrim, evalAtom_unused a₁ ρ x v h.1, evalAtom_unused a₂ ρ x v h.2]

/-- Environment update commutation lemmas for shadowed vs. distinct binders. -/
theorem Env.extend_shadow (ρ : Env) (x : Var) (v₁ v₂ : Int) :
    Env.extend (Env.extend ρ x v₁) x v₂ = Env.extend ρ x v₂ := by
  funext z
  by_cases hzx : z = x
  · subst hzx; simp [Env.extend]
  · simp [Env.extend, hzx]

theorem Env.extend_comm (ρ : Env) (x y : Var) (v₁ v₂ : Int) (hne : y ≠ x) :
    Env.extend (Env.extend ρ x v₁) y v₂ = Env.extend (Env.extend ρ y v₂) x v₁ := by
  funext z
  by_cases hzy : z = y
  · subst hzy
    simp [Env.extend, hne]
  · by_cases hzx : z = x
    · subst hzx; simp [Env.extend, hzy]
    · simp [Env.extend, hzy, hzx]

/-- Updating an unused variable does not affect `evalAnf`. -/
theorem evalAnf_unused (e : AnfExpr) :
    ∀ (ρ : Env) (x : Var) (v : Int),
      freeInAnf x e = false →
      evalAnf (Env.extend ρ x v) e = evalAnf ρ e := by
  induction e with
  | halt a =>
      intro ρ x v h
      exact evalAtom_unused a ρ x v h
  | letPrim y p body ih =>
      intro ρ x v h
      simp only [freeInAnf, Bool.or_eq_false_iff] at h
      have hp := evalPrim_unused p ρ x v h.1
      simp only [evalAnf, hp]
      by_cases hyx : y = x
      · subst hyx
        rw [Env.extend_shadow]
      · have hne : (y == x) = false := beq_false_of_ne hyx
        have hbody : freeInAnf x body = false := by
          simpa [hne] using h.2
        rw [Env.extend_comm ρ x y v (evalPrim ρ p) hyx]
        exact ih (Env.extend ρ y (evalPrim ρ p)) x v hbody
  | letJoin y rhs body ih_rhs ih_body =>
      intro ρ x v h
      simp only [freeInAnf, Bool.or_eq_false_iff] at h
      have hrhs := ih_rhs ρ x v h.1
      simp only [evalAnf, hrhs]
      by_cases hyx : y = x
      · subst hyx
        rw [Env.extend_shadow]
      · have hne : (y == x) = false := beq_false_of_ne hyx
        have hbody : freeInAnf x body = false := by
          simpa [hne] using h.2
        rw [Env.extend_comm ρ x y v (evalAnf ρ rhs) hyx]
        exact ih_body (Env.extend ρ y (evalAnf ρ rhs)) x v hbody
  | ifZero c t f iht ihf =>
      intro ρ x v h
      simp only [freeInAnf, Bool.or_eq_false_iff] at h
      have hc := evalAtom_unused c ρ x v h.1.1
      have ht := iht ρ x v h.1.2
      have hf := ihf ρ x v h.2
      simp only [evalAnf, hc, ht, hf]

/-- Dead Code Elimination (`dce`) pass on `AnfExpr`:
    removes any pure `let x = e₁ in e₂` binding whose bound variable `x` is unused in `e₂`. -/
def dce : AnfExpr → AnfExpr
  | .halt a => .halt a
  | .letPrim x p body =>
      let body' := dce body
      if isPurePrim p && !freeInAnf x body' then body'
      else .letPrim x p body'
  | .letJoin x rhs body =>
      let rhs' := dce rhs
      let body' := dce body
      if isPureAnf rhs' && !freeInAnf x body' then body'
      else .letJoin x rhs' body'
  | .ifZero c t f =>
      .ifZero c (dce t) (dce f)

/-- **Dead Code Elimination Soundness Theorem**:
    eliminating unused pure `let`-bindings preserves exact evaluation results. -/
theorem dce_sound (ρ : Env) (e : AnfExpr) :
    evalAnf ρ (dce e) = evalAnf ρ e := by
  induction e generalizing ρ with
  | halt a => rfl
  | letPrim x p body ih =>
      simp only [dce]
      by_cases hcond : (isPurePrim p && !freeInAnf x (dce body)) = true
      · simp only [hcond, ↓reduceIte]
        have hunused : freeInAnf x (dce body) = false := by
          simp only [Bool.and_eq_true, Bool.not_eq_true'] at hcond
          exact hcond.2
        simp only [evalAnf]
        rw [← ih (Env.extend ρ x (evalPrim ρ p))]
        exact (evalAnf_unused (dce body) ρ x (evalPrim ρ p) hunused).symm
      · simp only [hcond, Bool.false_eq_true, ↓reduceIte, evalAnf]
        exact ih (Env.extend ρ x (evalPrim ρ p))
  | letJoin x rhs body ih_rhs ih_body =>
      simp only [dce]
      by_cases hcond : (isPureAnf (dce rhs) && !freeInAnf x (dce body)) = true
      · simp only [hcond, ↓reduceIte]
        have hunused : freeInAnf x (dce body) = false := by
          simp only [Bool.and_eq_true, Bool.not_eq_true'] at hcond
          exact hcond.2
        simp only [evalAnf]
        rw [← ih_body (Env.extend ρ x (evalAnf ρ rhs))]
        exact (evalAnf_unused (dce body) ρ x (evalAnf ρ rhs) hunused).symm
      · simp only [hcond, Bool.false_eq_true, ↓reduceIte, evalAnf]
        rw [ih_rhs ρ]
        exact ih_body (Env.extend ρ x (evalAnf ρ rhs))
  | ifZero c t f iht ihf =>
      simp only [dce, evalAnf, iht ρ, ihf ρ]

/-! ## Part 7: End-to-End CompCert Bridge for `toAnf` + `dce` Pipeline -/

/-- Two-state big-step LTS wrapper for a deterministic pure evaluator. -/
inductive EvalState where
  | running
  | done (v : Int)
  deriving DecidableEq, Repr

/-- Big-step LTS for a `SrcExpr` evaluated in `ρ`. -/
def srcLts (e : SrcExpr) (ρ : Env) : Lts Unit where
  State := EvalState
  init  := .running
  step  := fun s ev s' => s = .running ∧ ev = none ∧ s' = .done (evalSrc ρ e)
  final := fun s r => s = .done r

/-- Big-step LTS for an `AnfExpr` evaluated in `ρ`. -/
def anfLts (e : AnfExpr) (ρ : Env) : Lts Unit where
  State := EvalState
  init  := .running
  step  := fun s ev s' => s = .running ∧ ev = none ∧ s' = .done (evalAnf ρ e)
  final := fun s r => s = .done r

/-- `anfLts` is deterministic. -/
theorem anfLts_deterministic (e : AnfExpr) (ρ : Env) :
    Deterministic (anfLts e ρ) where
  det_step := by
    intro s ev₁ ev₂ s₁ s₂ h₁ h₂
    rcases h₁ with ⟨_, rfl, rfl⟩
    rcases h₂ with ⟨_, rfl, rfl⟩
    exact ⟨rfl, rfl⟩
  det_final_nostep := by
    intro s r ev s' hfin hstep
    rcases hstep with ⟨rfl, _, _⟩
    cases hfin
  det_final_unique := by
    intro s r₁ r₂ h₁ h₂
    cases h₁
    cases h₂
    rfl

/-- Forward simulation for the ANF lowering pass `SrcExpr → AnfExpr`. -/
def toAnf_forwardSim (e : SrcExpr) (ρ : Env) :
    ForwardSim (srcLts e ρ) (anfLts (toAnf e) ρ) where
  R := fun s₁ s₂ => s₁ = s₂
  sim_init := rfl
  sim_final := fun hEq hfin => hEq ▸ hfin
  sim_step := by
    intro s₁ s₁' s₂ ev hEq hstep
    subst hEq
    rcases hstep with ⟨rfl, rfl, rfl⟩
    refine ⟨.done (evalAnf ρ (toAnf e)), StarStep.single ⟨rfl, rfl, rfl⟩, ?_⟩
    rw [toAnf_sound ρ e]

/-- Forward simulation for the DCE optimization pass `AnfExpr → AnfExpr`. -/
def dce_forwardSim (e : AnfExpr) (ρ : Env) :
    ForwardSim (anfLts e ρ) (anfLts (dce e) ρ) where
  R := fun s₁ s₂ => s₁ = s₂
  sim_init := rfl
  sim_final := fun hEq hfin => hEq ▸ hfin
  sim_step := by
    intro s₁ s₁' s₂ ev hEq hstep
    subst hEq
    rcases hstep with ⟨rfl, rfl, rfl⟩
    refine ⟨.done (evalAnf ρ (dce e)), StarStep.single ⟨rfl, rfl, rfl⟩, ?_⟩
    rw [dce_sound ρ e]

/-- Composed forward simulation for the 2-pass pipeline `toAnf ∘ dce`. -/
def anf_dce_pipeline_forwardSim (e : SrcExpr) (ρ : Env) :
    ForwardSim (srcLts e ρ) (anfLts (dce (toAnf e)) ρ) :=
  forwardSim_comp (toAnf_forwardSim e ρ) (dce_forwardSim (toAnf e) ρ)

/-- End-to-end backward semantic preservation for `dce (toAnf e)` via CompCert Determinism. -/
theorem anf_dce_pipeline_backward_sound (e : SrcExpr) (ρ : Env)
    {tr₁ tr₂ : List Unit} {r₁ r₂ : Int}
    (hterm₁ : Terminates (srcLts e ρ) tr₁ r₁)
    (hterm₂ : Terminates (anfLts (dce (toAnf e)) ρ) tr₂ r₂) :
    r₂ = r₁ ∧ tr₂ = tr₁ :=
  forwardSim_implies_backward_final
    (anf_dce_pipeline_forwardSim e ρ)
    (anfLts_deterministic (dce (toAnf e)) ρ)
    hterm₁
    hterm₂

end GiftCompilerSim

/-! ## Part 8: Axiom Audit (`#print axioms`) -/

#print axioms GiftCompilerSim.forwardSim_refl
#print axioms GiftCompilerSim.forwardSim_comp
#print axioms GiftCompilerSim.forwardSim_pipeline_8
#print axioms GiftCompilerSim.forwardSim_preserves_star
#print axioms GiftCompilerSim.forwardSim_preserves_terminates
#print axioms GiftCompilerSim.forwardSim_implies_backward_final
#print axioms GiftCompilerSim.toAnf_sound
#print axioms GiftCompilerSim.dce_sound
#print axioms GiftCompilerSim.anf_dce_pipeline_forwardSim
#print axioms GiftCompilerSim.anf_dce_pipeline_backward_sound
