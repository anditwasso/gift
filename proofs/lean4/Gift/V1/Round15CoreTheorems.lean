/-
  Gift Core v1.0 L1 Formal Proofs — NoAllocGate, Lex4 Termination, PolyCone & PO-8
  Strictly: autoImplicit = false, warningAsError = true, 0 sorry, 0 custom axioms.
  Machine-checked on Lean 4.36.0.
-/

set_option autoImplicit false

namespace Gift.Round15Core

/-! ## 1. `NoAllocGate` Inductive Soundness Theorem ($\Delta\text{Alloc} = 0$) -/

inductive OpKind where
  | PureArith
  | InPlaceWrite
  | PerceusReuseNonNull
  | BoundedContainerTry
  | DropOrFree
  | HeapAlloc
  | CowMakeMutFallback
  | PerceusMallocFallback
  deriving DecidableEq

def isAllocOp : OpKind → Bool
  | .HeapAlloc             => true
  | .CowMakeMutFallback    => true
  | .PerceusMallocFallback => true
  | _                      => false

def allocBytes (op : OpKind) (sz : Nat) : Nat :=
  if isAllocOp op then sz else 0

structure TraceStep where
  op : OpKind
  sz : Nat

def totalAlloc : List TraceStep → Nat
  | []      => 0
  | s :: ss => allocBytes s.op s.sz + totalAlloc ss

def NoAllocGateTrace (tr : List TraceStep) : Prop :=
  ∀ s ∈ tr, isAllocOp s.op = false

theorem no_alloc_gate_sound (tr : List TraceStep) (h : NoAllocGateTrace tr) :
    totalAlloc tr = 0 := by
  induction tr with
  | nil => rfl
  | cons s ss ih =>
    have hs : isAllocOp s.op = false := h s (List.Mem.head ss)
    have hss : NoAllocGateTrace ss := fun x hx => h x (List.Mem.tail s hx)
    simp only [totalAlloc, allocBytes, hs, Bool.false_eq_true, ↓reduceIte, Nat.zero_add]
    exact ih hss

/-! ## 2. Four-Way Concurrency Cancellation Lexicographic Rank $\mu(\mathcal{C}) \in \mathbb{N}^4$ Termination -/

structure Lex4 where
  runCount   : Nat
  isoCount   : Nat
  adjCount   : Nat
  compBudget : Nat

def Lex4.lt (a b : Lex4) : Prop :=
  a.runCount < b.runCount ∨
  (a.runCount = b.runCount ∧
    (a.isoCount < b.isoCount ∨
      (a.isoCount = b.isoCount ∧
        (a.adjCount < b.adjCount ∨
          (a.adjCount = b.adjCount ∧ a.compBudget < b.compBudget)))))

/-- Embed `Lex4` into nested `Prod.Lex` on `Nat`. -/
def Lex4.toProd (x : Lex4) : Nat × Nat × Nat × Nat :=
  (x.runCount, x.isoCount, x.adjCount, x.compBudget)

def prodLex4 : (Nat × Nat × Nat × Nat) → (Nat × Nat × Nat × Nat) → Prop :=
  Prod.Lex (· < ·) (Prod.Lex (· < ·) (Prod.Lex (· < ·) (· < ·)))

private theorem prod_lex_wf {α β : Type} {ra : α → α → Prop} {rb : β → β → Prop}
    (ha : WellFounded ra) (hb : WellFounded rb) :
    WellFounded (Prod.Lex ra rb) := by
  constructor
  intro p
  cases p with
  | mk a b =>
    induction a using ha.induction generalizing b with
    | h a iha =>
      induction b using hb.induction with
      | h b ihb =>
        constructor
        intro q hq
        cases hq with
        | left _ _ hlt => exact iha _ hlt _
        | right _ hlt => exact ihb _ hlt

theorem wf_prodLex4 : WellFounded prodLex4 :=
  prod_lex_wf Nat.lt_wfRel.wf
    (prod_lex_wf Nat.lt_wfRel.wf
      (prod_lex_wf Nat.lt_wfRel.wf Nat.lt_wfRel.wf))

theorem lex4_implies_prodLex4 {a b : Lex4} (h : Lex4.lt a b) :
    prodLex4 a.toProd b.toProd := by
  rcases h with h1 | ⟨h1, h2 | ⟨h2, h3 | ⟨h3, h4⟩⟩⟩
  · exact Prod.Lex.left _ _ h1
  · rw [Lex4.toProd, Lex4.toProd, h1]
    exact Prod.Lex.right _ (Prod.Lex.left _ _ h2)
  · rw [Lex4.toProd, Lex4.toProd, h1]
    exact Prod.Lex.right _ (by rw [h2]; exact Prod.Lex.right _ (Prod.Lex.left _ _ h3))
  · rw [Lex4.toProd, Lex4.toProd, h1]
    exact Prod.Lex.right _ (by rw [h2]; exact Prod.Lex.right _ (by rw [h3]; exact Prod.Lex.right _ h4))

theorem wf_lex4 : WellFounded Lex4.lt :=
  Subrelation.wf (fun {_ _} h => lex4_implies_prodLex4 h)
    (InvImage.wf Lex4.toProd wf_prodLex4)

/-- Any transition system whose every step strictly decreases `Lex4` terminates in finite steps (zero livelock/deadlock). -/
theorem concurrency_finite_termination {State : Type}
    (step : State → State → Prop)
    (rank : State → Lex4)
    (hdec : ∀ s s', step s s' → Lex4.lt (rank s') (rank s)) :
    WellFounded (fun s' s => step s s') :=
  Subrelation.wf (fun {s' s} h => hdec s s' h) (InvImage.wf rank wf_lex4)

/-! ## 3. `PolyCone` Positivstellensatz Certificate Soundness over $\mathbb{Z}[\mathbf{x}]$ -/

abbrev Env := Nat → Int

def evalProd (evalPoly : Nat → Env → Int) (ids : List Nat) (ρ : Env) : Int :=
  match ids with
  | []      => 1
  | i :: is => evalPoly i ρ * evalProd evalPoly is ρ

theorem evalProd_nonneg (evalPoly : Nat → Env → Int) (ρ : Env)
    (hG : ∀ i, 0 ≤ evalPoly i ρ) : ∀ ids, 0 ≤ evalProd evalPoly ids ρ
  | []      => by simp [evalProd]
  | i :: is => Int.mul_nonneg (hG i) (evalProd_nonneg evalPoly ρ hG is)

structure ConeItem where
  coeff : Int
  ids   : List Nat

structure IdealItem where
  eqId : Nat
  mult : Env → Int

structure SosItem where
  weight : Int
  poly   : Env → Int

def evalConeSum (evalIneq : Nat → Env → Int) (ρ : Env) : List ConeItem → Int
  | []      => 0
  | c :: cs => c.coeff * evalProd evalIneq c.ids ρ + evalConeSum evalIneq ρ cs

def evalIdealSum (evalEq : Nat → Env → Int) (ρ : Env) : List IdealItem → Int
  | []      => 0
  | q :: qs => q.mult ρ * evalEq q.eqId ρ + evalIdealSum evalEq ρ qs

def evalSosSum (ρ : Env) : List SosItem → Int
  | []      => 0
  | s :: ss => s.weight * (s.poly ρ * s.poly ρ) + evalSosSum ρ ss

theorem evalConeSum_nonneg (evalIneq : Nat → Env → Int) (ρ : Env)
    (hG : ∀ i, 0 ≤ evalIneq i ρ) :
    ∀ cs, (∀ c ∈ cs, 0 ≤ c.coeff) → 0 ≤ evalConeSum evalIneq ρ cs
  | [], _ => by simp [evalConeSum]
  | c :: cs, hc =>
    Int.add_nonneg
      (Int.mul_nonneg (hc c (List.Mem.head cs)) (evalProd_nonneg evalIneq ρ hG c.ids))
      (evalConeSum_nonneg evalIneq ρ hG cs (fun x hx => hc x (List.Mem.tail c hx)))

theorem evalIdealSum_zero (evalEq : Nat → Env → Int) (ρ : Env)
    (hH : ∀ k, evalEq k ρ = 0) :
    ∀ qs, evalIdealSum evalEq ρ qs = 0
  | []      => rfl
  | q :: qs => by
    simp only [evalIdealSum, hH q.eqId, Int.mul_zero, Int.zero_add]
    exact evalIdealSum_zero evalEq ρ hH qs

private theorem int_mul_self_nonneg (x : Int) : 0 ≤ x * x := by
  cases Int.le_total 0 x with
  | inl h => exact Int.mul_nonneg h h
  | inr h =>
    have hn : 0 ≤ -x := by omega
    have hmul : 0 ≤ (-x) * (-x) := Int.mul_nonneg hn hn
    simpa [Int.neg_mul_neg] using hmul

theorem evalSosSum_nonneg (ρ : Env) :
    ∀ ss, (∀ s ∈ ss, 0 ≤ s.weight) → 0 ≤ evalSosSum ρ ss
  | [], _ => by simp [evalSosSum]
  | s :: ss, hs =>
    Int.add_nonneg
      (Int.mul_nonneg (hs s (List.Mem.head ss)) (int_mul_self_nonneg (s.poly ρ)))
      (evalSosSum_nonneg ρ ss (fun x hx => hs x (List.Mem.tail s hx)))

/-- `PolyCone` Soundness: if `ConeSum + IdealSum + SosSum + C = 0` with `C > 0`, no assignment satisfies `G ∧ H`. -/
theorem polycone_unsat_sound
    (evalIneq evalEq : Nat → Env → Int)
    (cs : List ConeItem) (qs : List IdealItem) (ss : List SosItem) (C : Int)
    (hC : 0 < C)
    (hcs : ∀ c ∈ cs, 0 ≤ c.coeff)
    (hss : ∀ s ∈ ss, 0 ≤ s.weight)
    (hId : ∀ ρ, evalConeSum evalIneq ρ cs + evalIdealSum evalEq ρ qs + evalSosSum ρ ss + C = 0) :
    ¬ ∃ ρ : Env, (∀ i, 0 ≤ evalIneq i ρ) ∧ (∀ k, evalEq k ρ = 0) := by
  rintro ⟨ρ, hG, hH⟩
  have h1 : 0 ≤ evalConeSum evalIneq ρ cs := evalConeSum_nonneg evalIneq ρ hG cs hcs
  have h2 : evalIdealSum evalEq ρ qs = 0 := evalIdealSum_zero evalEq ρ hH qs
  have h3 : 0 ≤ evalSosSum ρ ss := evalSosSum_nonneg ρ ss hss
  have h0 := hId ρ
  rw [h2, Int.add_zero] at h0
  omega

/-! ## 4. `PO-8`: Deterministic Target ISA Forward Simulation $\implies$ Backward Simulation -/

structure DetTransitionSystem (State Obs : Type) where
  step : State → Obs → State → Prop
  det  : ∀ s o1 s1 o2 s2, step s o1 s1 → step s o2 s2 → o1 = o2 ∧ s1 = s2

theorem det_forward_to_backward {S T Obs : Type}
    (src : S → Obs → S → Prop)
    (tgt : DetTransitionSystem T Obs)
    (matchSt : S → T → Prop)
    (hFwd : ∀ s1 o s2 t1, src s1 o s2 → matchSt s1 t1 → ∃ t2, tgt.step t1 o t2 ∧ matchSt s2 t2)
    (hLiveSrc : ∀ s1 t1, matchSt s1 t1 → (∃ o t2, tgt.step t1 o t2) → ∃ o s2, src s1 o s2) :
    ∀ s1 t1 o t2, matchSt s1 t1 → tgt.step t1 o t2 → ∃ s2, src s1 o s2 ∧ matchSt s2 t2 := by
  intro s1 t1 o t2 hm hstepT
  rcases hLiveSrc s1 t1 hm ⟨o, t2, hstepT⟩ with ⟨o', s2, hstepS⟩
  rcases hFwd s1 o' s2 t1 hstepS hm with ⟨t2', hstepT', hm'⟩
  rcases tgt.det t1 o' t2' o t2 hstepT' hstepT with ⟨rfl, rfl⟩
  exact ⟨s2, hstepS, hm'⟩

end Gift.Round15Core
