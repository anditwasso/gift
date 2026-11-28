-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! # Gift40: Knaster-Tarski Fixed Points, CHC/Spacer Invariants, and Circular Assume-Guarantee -/

namespace Gift40

universe u v

/-! ## Section 1: Knaster-Tarski Least and Greatest Fixed Points -/

def Monotone {α : Type u} (F : (α → Prop) → (α → Prop)) : Prop :=
  ∀ P Q : α → Prop, (∀ x, P x → Q x) → ∀ x, F P x → F Q x

def IsPreFixedPoint {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop) : Prop :=
  ∀ x, F P x → P x

def IsPostFixedPoint {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop) : Prop :=
  ∀ x, P x → F P x

def lfp {α : Type u} (F : (α → Prop) → (α → Prop)) (x : α) : Prop :=
  ∀ P : α → Prop, (∀ y, F P y → P y) → P x

def gfp {α : Type u} (F : (α → Prop) → (α → Prop)) (x : α) : Prop :=
  ∃ P : α → Prop, (∀ y, P y → F P y) ∧ P x

theorem knaster_tarski_lfp_least {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop)
    (hPre : ∀ y, F P y → P y) : ∀ x, lfp F x → P x :=
  fun _ hx => hx P hPre

theorem knaster_tarski_lfp_prefixed {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (lfp F) x → lfp F x := fun x hFx P hPre =>
  hPre x (hMono (lfp F) P (knaster_tarski_lfp_least F P hPre) x hFx)

theorem knaster_tarski_lfp_postfixed {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, lfp F x → F (lfp F) x := fun _ hx =>
  hx (F (lfp F)) (fun y hFFy => hMono (F (lfp F)) (lfp F) (knaster_tarski_lfp_prefixed F hMono) y hFFy)

theorem knaster_tarski_lfp_fixedpoint_iff {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (lfp F) x ↔ lfp F x :=
  fun x => ⟨knaster_tarski_lfp_prefixed F hMono x, knaster_tarski_lfp_postfixed F hMono x⟩

theorem knaster_tarski_lfp_fixedpoint {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    F (lfp F) = lfp F :=
  funext fun x => propext (knaster_tarski_lfp_fixedpoint_iff F hMono x)

theorem knaster_tarski_gfp_greatest {α : Type u} (F : (α → Prop) → (α → Prop)) (P : α → Prop)
    (hPost : ∀ y, P y → F P y) : ∀ x, P x → gfp F x :=
  fun _ hx => ⟨P, hPost, hx⟩

theorem knaster_tarski_gfp_postfixed {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, gfp F x → F (gfp F) x := fun x ⟨P, hPost, hPx⟩ =>
  hMono P (gfp F) (knaster_tarski_gfp_greatest F P hPost) x (hPost x hPx)

theorem knaster_tarski_gfp_prefixed {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (gfp F) x → gfp F x := fun _ hFx =>
  ⟨F (gfp F), fun y hFy => hMono (gfp F) (F (gfp F)) (knaster_tarski_gfp_postfixed F hMono) y hFy, hFx⟩

theorem knaster_tarski_gfp_fixedpoint_iff {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    ∀ x, F (gfp F) x ↔ gfp F x :=
  fun x => ⟨knaster_tarski_gfp_prefixed F hMono x, knaster_tarski_gfp_postfixed F hMono x⟩

theorem knaster_tarski_gfp_fixedpoint {α : Type u} (F : (α → Prop) → (α → Prop)) (hMono : Monotone F) :
    F (gfp F) = gfp F :=
  funext fun x => propext (knaster_tarski_gfp_fixedpoint_iff F hMono x)

/-! ## Section 2: CHC / Spacer Inductive Invariant Soundness & Completeness -/

structure TransitionSystem (State : Type u) where
  Init  : State → Prop
  Trans : State → State → Prop
  Bad   : State → Prop

inductive Reach {State : Type u} (ts : TransitionSystem State) : State → Prop where
  | init {s : State} : ts.Init s → Reach ts s
  | step {s s' : State} : Reach ts s → ts.Trans s s' → Reach ts s'

structure ChcSolution {State : Type u} (ts : TransitionSystem State) where
  Inv   : State → Prop
  init  : ∀ s, ts.Init s → Inv s
  trans : ∀ s s', Inv s → ts.Trans s s' → Inv s'
  safe  : ∀ s, Inv s → ¬ ts.Bad s

theorem reach_implies_inv {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hInit : ∀ s, ts.Init s → Inv s) (hTrans : ∀ s s', Inv s → ts.Trans s s' → Inv s') :
    ∀ s, Reach ts s → Inv s := by
  intro s hReach
  induction hReach with
  | init hI => exact hInit _ hI
  | step _ hT ih => exact hTrans _ _ ih hT

theorem chc_inductive_invariant_sound {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hInit : ∀ s, ts.Init s → Inv s) (hTrans : ∀ s s', Inv s → ts.Trans s s' → Inv s')
    (hSafe : ∀ s, Inv s → ¬ ts.Bad s) : ∀ s, Reach ts s → ¬ ts.Bad s :=
  fun s hReach => hSafe s (reach_implies_inv ts Inv hInit hTrans s hReach)

def postOp {State : Type u} (ts : TransitionSystem State) (P : State → Prop) (s' : State) : Prop :=
  ts.Init s' ∨ ∃ s, P s ∧ ts.Trans s s'

theorem chc_clauses_iff_prefixed {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop) :
    ((∀ s, ts.Init s → Inv s) ∧ (∀ s s', Inv s → ts.Trans s s' → Inv s')) ↔
      IsPreFixedPoint (postOp ts) Inv := by
  constructor
  · intro ⟨hInit, hTrans⟩ s' hPost
    cases hPost with
    | inl hI => exact hInit s' hI
    | inr hStep => rcases hStep with ⟨s, hInv, hT⟩; exact hTrans s s' hInv hT
  · intro hPre
    exact ⟨fun s hI => hPre s (Or.inl hI), fun s s' hInv hT => hPre s' (Or.inr ⟨s, hInv, hT⟩)⟩

theorem reach_iff_lfp_postOp {State : Type u} (ts : TransitionSystem State) :
    ∀ s, Reach ts s ↔ lfp (postOp ts) s := by
  intro s
  constructor
  · intro hReach P hPre
    have hClauses := (chc_clauses_iff_prefixed ts P).mpr hPre
    exact reach_implies_inv ts P hClauses.1 hClauses.2 s hReach
  · intro hLfp
    apply hLfp (Reach ts)
    intro s' hPost
    cases hPost with
    | inl hI => exact Reach.init hI
    | inr hStep => rcases hStep with ⟨s0, hR0, hT⟩; exact Reach.step hR0 hT

theorem chc_sound_via_knaster_tarski {State : Type u} (ts : TransitionSystem State) (Inv : State → Prop)
    (hPre : IsPreFixedPoint (postOp ts) Inv) (hSafe : ∀ s, Inv s → ¬ ts.Bad s) :
    ∀ s, Reach ts s → ¬ ts.Bad s := fun s hReach =>
  hSafe s (knaster_tarski_lfp_least (postOp ts) Inv hPre s ((reach_iff_lfp_postOp ts s).mp hReach))

theorem chc_complete {State : Type u} (ts : TransitionSystem State)
    (hSafe : ∀ s, Reach ts s → ¬ ts.Bad s) : Nonempty (ChcSolution ts) :=
  ⟨{ Inv := Reach ts, init := fun _ hI => Reach.init hI,
     trans := fun _ _ hR hT => Reach.step hR hT, safe := hSafe }⟩

theorem spacer_frame_inductive_sound {State : Type u} (ts : TransitionSystem State)
    (F : Nat → State → Prop) (hInit0 : ∀ s, ts.Init s → F 0 s)
    (hMono : ∀ k s, F k s → F (k + 1) s) (hStep : ∀ k s s', F k s → ts.Trans s s' → F (k + 1) s')
    (k : Nat) (hConv : ∀ s, F (k + 1) s → F k s) (hSafeK : ∀ s, F k s → ¬ ts.Bad s) :
    ∀ s, Reach ts s → ¬ ts.Bad s := by
  have hInitK : ∀ m s, ts.Init s → F m s := by
    intro m; induction m with
    | zero => exact hInit0
    | succ m ih => exact fun s hI => hMono m s (ih s hI)
  exact chc_inductive_invariant_sound ts (F k) (hInitK k)
    (fun s s' hFk hT => hConv s' (hStep k s s' hFk hT)) hSafeK

/-! ## Section 3: Compositional Assume-Guarantee Circular Induction -/

theorem assume_guarantee_circular_sound {Val : Type u} (trA trB : Nat → Val) (PA PB : Val → Prop)
    (hA : ∀ n, (∀ k, k < n → PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k < n → PA (trA k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih
  exact ⟨hA m (fun k hk => (ih k hk).2), hB m (fun k hk => (ih k hk).1)⟩

theorem assume_guarantee_asymmetric_sound {Val : Type u} (trA trB : Nat → Val) (PA PB : Val → Prop)
    (hA : ∀ n, (∀ k, k < n → PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k ≤ n → PA (trA k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih
  have hPA : PA (trA m) := hA m (fun k hk => (ih k hk).2)
  have hPA_le : ∀ k, k ≤ m → PA (trA k) := fun k hk =>
    match Nat.eq_or_lt_of_le hk with
    | Or.inl hEq => hEq ▸ hPA
    | Or.inr hLt => (ih k hLt).1
  exact ⟨hPA, hB m hPA_le⟩

theorem assume_guarantee_stateful_sound {ValA : Type u} {ValB : Type v}
    (trA : Nat → ValA) (trB : Nat → ValB) (PA : ValA → Prop) (PB : ValB → Prop)
    (hA : ∀ n, (∀ k, k < n → PA (trA k) ∧ PB (trB k)) → PA (trA n))
    (hB : ∀ n, (∀ k, k < n → PA (trA k) ∧ PB (trB k)) → PB (trB n)) :
    ∀ n, PA (trA n) ∧ PB (trB n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => PA (trA m) ∧ PB (trB m)) n ?_
  intro m ih; exact ⟨hA m ih, hB m ih⟩

theorem assume_guarantee_n_component_sound {I : Type u} {Val : Type v}
    (tr : I → Nat → Val) (P : I → Val → Prop)
    (hComp : ∀ i n, (∀ j k, k < n → P j (tr j k)) → P i (tr i n)) :
    ∀ n i, P i (tr i n) := by
  intro n
  refine Nat.strongRecOn (motive := fun m => ∀ i, P i (tr i m)) n ?_
  intro m ih i; exact hComp i m (fun j k hk => ih k hk j)

end Gift40
