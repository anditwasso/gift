-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift43: Lamport Clocks, Mattern/Fidge Vector Clock Isomorphism, and `LogicalMono` -/

namespace Gift43.LamportClocksAndVectorCausality

/-! ## 1. Vector Clocks (`VC`) and Lattice / Order Operations -/

def VC (N : Nat) : Type := Fin N → Nat
def vcZero (N : Nat) : VC N := fun _ => 0
def vcLe {N : Nat} (v₁ v₂ : VC N) : Prop := ∀ i : Fin N, v₁ i ≤ v₂ i
def vcLt {N : Nat} (v₁ v₂ : VC N) : Prop := vcLe v₁ v₂ ∧ ∃ i : Fin N, v₁ i < v₂ i
def vcConcurrent {N : Nat} (v₁ v₂ : VC N) : Prop := ¬ vcLe v₁ v₂ ∧ ¬ vcLe v₂ v₁
def vcJoin {N : Nat} (v₁ v₂ : VC N) : VC N := fun i => max (v₁ i) (v₂ i)
def vcTick {N : Nat} (p : Fin N) (v : VC N) : VC N := fun i => if i = p then v i + 1 else v i
def vcRecv {N : Nat} (p : Fin N) (localClock msgClock : VC N) : VC N :=
  vcTick p (vcJoin localClock msgClock)

/-! ## 2. Partial Order, Strict Order, Tick, and Join Semilattice Theorems -/

theorem vcLe_trans {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLe v₁ v₂) (h₂₃ : vcLe v₂ v₃) : vcLe v₁ v₃ :=
  fun i => Nat.le_trans (h₁₂ i) (h₂₃ i)

theorem vcLt_irrefl {N : Nat} (v : VC N) : ¬ vcLt v v :=
  fun ⟨_, i, hi⟩ => Nat.lt_irrefl (v i) hi

theorem vcLt_trans {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLt v₁ v₂) (h₂₃ : vcLt v₂ v₃) : vcLt v₁ v₃ := by
  rcases h₁₂ with ⟨hle₁₂, i, hlt₁₂⟩
  exact ⟨vcLe_trans hle₁₂ h₂₃.1, i, Nat.lt_of_lt_of_le hlt₁₂ (h₂₃.1 i)⟩

theorem vcLt_of_lt_of_le {N : Nat} {v₁ v₂ v₃ : VC N}
    (h₁₂ : vcLt v₁ v₂) (h₂₃ : vcLe v₂ v₃) : vcLt v₁ v₃ := by
  rcases h₁₂ with ⟨hle₁₂, i, hlt₁₂⟩
  exact ⟨vcLe_trans hle₁₂ h₂₃, i, Nat.lt_of_lt_of_le hlt₁₂ (h₂₃ i)⟩

theorem vcTick_strict_gt {N : Nat} (p : Fin N) (v : VC N) : vcLt v (vcTick p v) := by
  refine ⟨fun i => ?_, p, by simp [vcTick]⟩
  unfold vcTick; split <;> omega

theorem vcTick_other {N : Nat} {p i : Fin N} (h : i ≠ p) (v : VC N) :
    vcTick p v i = v i := by simp [vcTick, h]

/-! ## 3. Lamport Scalar Clocks (`LC`) -/

abbrev LC : Type := Nat
def lcTick (c : LC) : LC := c + 1
def lcMerge (c₁ c₂ : LC) : LC := max c₁ c₂ + 1

theorem lcTick_gt (c : LC) : c < lcTick c := Nat.lt_succ_self c

/-! ## 4. Distributed Event Graph and Happens-Before Relation -/

structure EventGraph (N : Nat) (E : Type) where
  proc : E → Fin N
  localNext : E → E → Prop
  localNext_same_proc : ∀ {e₁ e₂}, localNext e₁ e₂ → proc e₁ = proc e₂
  msgEdge : E → E → Prop

inductive HappensBefore {N : Nat} {E : Type} (G : EventGraph N E) : E → E → Prop where
  | local_step {e₁ e₂ : E} : G.localNext e₁ e₂ → HappensBefore G e₁ e₂
  | msg_step {s r : E} : G.msgEdge s r → HappensBefore G s r
  | trans {e₁ e₂ e₃ : E} : HappensBefore G e₁ e₂ → HappensBefore G e₂ e₃ → HappensBefore G e₁ e₃

def Concurrent {N : Nat} {E : Type} (G : EventGraph N E) (e₁ e₂ : E) : Prop :=
  ¬ HappensBefore G e₁ e₂ ∧ ¬ HappensBefore G e₂ e₁

/-! ## 5. Lamport's Clock Condition -/

structure LamportAssignment {N : Nat} {E : Type} (G : EventGraph N E) where
  lc : E → LC
  local_rule : ∀ {e₁ e₂}, G.localNext e₁ e₂ → lcTick (lc e₁) ≤ lc e₂
  msg_rule : ∀ {s r}, G.msgEdge s r → lcTick (lc s) ≤ lc r

theorem lamport_clock_condition {N : Nat} {E : Type} {G : EventGraph N E}
    (L : LamportAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    L.lc e₁ < L.lc e₂ := by
  induction h with
  | local_step hloc => exact Nat.lt_of_lt_of_le (lcTick_gt _) (L.local_rule hloc)
  | msg_step hmsg => exact Nat.lt_of_lt_of_le (lcTick_gt _) (L.msg_rule hmsg)
  | trans _ _ ih₁ ih₂ => exact Nat.lt_trans ih₁ ih₂

/-! ## 6. Vector Clock Protocol Soundness & Concurrent Detection -/

structure VectorClockAssignment {N : Nat} {E : Type} (G : EventGraph N E) where
  vc : E → VC N
  local_rule : ∀ {e₁ e₂}, G.localNext e₁ e₂ → vcLe (vcTick (G.proc e₂) (vc e₁)) (vc e₂)
  msg_rule : ∀ {s r}, G.msgEdge s r → vcLe (vcTick (G.proc r) (vc s)) (vc r)

theorem vector_clock_soundness {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    vcLt (V.vc e₁) (V.vc e₂) := by
  induction h with
  | local_step hloc =>
      exact vcLt_of_lt_of_le (vcTick_strict_gt (G.proc _) (V.vc _)) (V.local_rule hloc)
  | msg_step hmsg => exact vcLt_of_lt_of_le (vcTick_strict_gt (G.proc _) (V.vc _)) (V.msg_rule hmsg)
  | trans _ _ ih₁ ih₂ => exact vcLt_trans ih₁ ih₂

theorem vector_clock_concurrent_detection {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E}
    (hinc : ¬ vcLe (V.vc e₁) (V.vc e₂) ∧ ¬ vcLe (V.vc e₂) (V.vc e₁)) :
    ¬ HappensBefore G e₁ e₂ ∧ ¬ HappensBefore G e₂ e₁ :=
  ⟨fun h => hinc.1 (vector_clock_soundness V h).1, fun h => hinc.2 (vector_clock_soundness V h).1⟩

/-! ## 7. Mattern/Fidge Completeness & Full Causal Order Isomorphism -/

private theorem le_max_or {a b c : Nat} (h : a ≤ max b c) : a ≤ b ∨ a ≤ c :=
  (Nat.le_total b c).elim (fun hbc => Or.inr (Nat.max_eq_right hbc ▸ h))
    (fun hcb => Or.inl (Nat.max_eq_left hcb ▸ h))

private theorem hb_step_right {N : Nat} {E : Type} {G : EventGraph N E} {e₁ p e₂ : E}
    (h₁ : e₁ = p ∨ HappensBefore G e₁ p) (h₂ : HappensBefore G p e₂) :
    e₁ = e₂ ∨ HappensBefore G e₁ e₂ := by
  rcases h₁ with rfl | h
  · exact Or.inr h₂
  · exact Or.inr (HappensBefore.trans h h₂)

inductive CanonicalStep {N : Nat} {E : Type} (G : EventGraph N E)
    (vc : E → VC N) (rank : E → Nat) (e : E) : Prop where
  | init : vc e = vcTick (G.proc e) (vcZero N) → CanonicalStep G vc rank e
  | local_ev (prev : E) : G.localNext prev e → rank prev < rank e →
      vc e = vcTick (G.proc e) (vc prev) → CanonicalStep G vc rank e
  | recv_init (sender : E) : G.msgEdge sender e → rank sender < rank e →
      vc e = vcTick (G.proc e) (vc sender) → CanonicalStep G vc rank e
  | recv_local (prev sender : E) : G.localNext prev e → G.msgEdge sender e →
      rank prev < rank e → rank sender < rank e →
      vc e = vcRecv (G.proc e) (vc prev) (vc sender) → CanonicalStep G vc rank e

structure CanonicalVectorClock {N : Nat} {E : Type} (G : EventGraph N E)
    extends VectorClockAssignment G where
  rank : E → Nat
  own_pos : ∀ e : E, 0 < vc e (G.proc e)
  local_total : ∀ {e₁ e₂ : E},
      G.proc e₁ = G.proc e₂ →
      vc e₁ (G.proc e₁) ≤ vc e₂ (G.proc e₁) →
      e₁ = e₂ ∨ HappensBefore G e₁ e₂
  step_exact : ∀ e : E, CanonicalStep G vc rank e

theorem mattern_fidge_coord_implies_causal_aux {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) :
    ∀ (k : Nat) (e₁ e₂ : E),
      C.rank e₂ ≤ k →
      C.vc e₁ (G.proc e₁) ≤ C.vc e₂ (G.proc e₁) →
      e₁ = e₂ ∨ HappensBefore G e₁ e₂ := by
  intro k
  induction k with
  | zero =>
    intro e₁ e₂ hrank hle
    by_cases hp : G.proc e₁ = G.proc e₂
    · exact C.local_total hp hle
    · cases C.step_exact e₂ with
      | init hvc =>
        have := C.own_pos e₁
        rw [hvc, vcTick_other hp] at hle
        unfold vcZero at hle
        omega
      | local_ev _ _ hlt _ => omega
      | recv_init _ _ hlt _ => omega
      | recv_local _ _ _ _ hlt _ _ => omega
  | succ k ih =>
    intro e₁ e₂ hrank hle
    by_cases hp : G.proc e₁ = G.proc e₂
    · exact C.local_total hp hle
    · cases C.step_exact e₂ with
      | init hvc =>
        have := C.own_pos e₁
        rw [hvc, vcTick_other hp] at hle
        unfold vcZero at hle
        omega
      | local_ev prev hloc hlt hvc =>
        rw [hvc, vcTick_other hp] at hle
        exact hb_step_right (ih e₁ prev (by omega) hle) (.local_step hloc)
      | recv_init sender hmsg hlt hvc =>
        rw [hvc, vcTick_other hp] at hle
        exact hb_step_right (ih e₁ sender (by omega) hle) (.msg_step hmsg)
      | recv_local prev sender hloc hmsg hlt₁ hlt₂ hvc =>
        unfold vcRecv at hvc; rw [hvc, vcTick_other hp] at hle; unfold vcJoin at hle
        rcases le_max_or hle with h | h
        · exact hb_step_right (ih e₁ prev (by omega) h) (.local_step hloc)
        · exact hb_step_right (ih e₁ sender (by omega) h) (.msg_step hmsg)

theorem mattern_fidge_coord_test {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E}
    (hle : C.vc e₁ (G.proc e₁) ≤ C.vc e₂ (G.proc e₁)) :
    e₁ = e₂ ∨ HappensBefore G e₁ e₂ :=
  mattern_fidge_coord_implies_causal_aux C (C.rank e₂) e₁ e₂ (Nat.le_refl _) hle

theorem mattern_fidge_completeness {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E}
    (hlt : vcLt (C.vc e₁) (C.vc e₂)) :
    HappensBefore G e₁ e₂ := by
  rcases mattern_fidge_coord_test C (hlt.1 (G.proc e₁)) with rfl | hhb
  · exact False.elim (vcLt_irrefl (C.vc e₁) hlt)
  · exact hhb

theorem mattern_fidge_isomorphism {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) (e₁ e₂ : E) :
    HappensBefore G e₁ e₂ ↔ vcLt (C.vc e₁) (C.vc e₂) :=
  ⟨vector_clock_soundness C.toVectorClockAssignment, mattern_fidge_completeness C⟩

theorem mattern_fidge_concurrency_iff {N : Nat} {E : Type} {G : EventGraph N E}
    (C : CanonicalVectorClock G) {e₁ e₂ : E} (hne : e₁ ≠ e₂) :
    Concurrent G e₁ e₂ ↔ vcConcurrent (C.vc e₁) (C.vc e₂) :=
  ⟨fun ⟨h12, h21⟩ =>
    ⟨fun hle => (mattern_fidge_coord_test C (hle (G.proc e₁))).elim hne h12,
     fun hle => (mattern_fidge_coord_test C (hle (G.proc e₂))).elim (fun h => hne h.symm) h21⟩,
   vector_clock_concurrent_detection C.toVectorClockAssignment⟩

/-! ## 8. Gift's `LogicalMono`: Vector-to-Lamport Homomorphism -/

def sumPrefix (f : Nat → Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => sumPrefix f k + f k

theorem sumPrefix_le {f g : Nat → Nat} :
    ∀ k, (∀ i < k, f i ≤ g i) → sumPrefix f k ≤ sumPrefix g k
  | 0, _ => Nat.le_refl 0
  | k + 1, h =>
      Nat.add_le_add (sumPrefix_le k (fun i hi => h i (Nat.lt_succ_of_lt hi)))
        (h k (Nat.lt_succ_self k))

theorem sumPrefix_lt {f g : Nat → Nat} :
    ∀ k, (∀ i < k, f i ≤ g i) → (∃ j < k, f j < g j) →
      sumPrefix f k < sumPrefix g k
  | 0, _, ⟨_, hj, _⟩ => False.elim (Nat.not_lt_zero _ hj)
  | k + 1, hle, ⟨j, hj, hlt⟩ => by
    unfold sumPrefix
    by_cases hjk : j = k
    · rw [hjk] at hlt; have := sumPrefix_le k (fun i hi => hle i (Nat.lt_succ_of_lt hi)); omega
    · have ih := sumPrefix_lt k (fun i hi => hle i (Nat.lt_succ_of_lt hi)) ⟨j, by omega, hlt⟩
      have hk := hle k (Nat.lt_succ_self k); omega

def vcSum {N : Nat} (v : VC N) : LC :=
  sumPrefix (fun i => if h : i < N then v ⟨i, h⟩ else 0) N

theorem vcSum_strict_mono {N : Nat} {v₁ v₂ : VC N} (h : vcLt v₁ v₂) :
    vcSum v₁ < vcSum v₂ := by
  rcases h with ⟨hle, j, hlt⟩
  exact sumPrefix_lt N (fun i hi => by simp only [hi, dite_true]; exact hle ⟨i, hi⟩)
    ⟨j.val, j.isLt, by simp only [j.isLt, dite_true]; exact hlt⟩

def lamportOfVectorClock {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) : LamportAssignment G where
  lc e := vcSum (V.vc e)
  local_rule hloc :=
    Nat.succ_le_of_lt
      (vcSum_strict_mono (vcLt_of_lt_of_le (vcTick_strict_gt _ _) (V.local_rule hloc)))
  msg_rule hmsg :=
    Nat.succ_le_of_lt
      (vcSum_strict_mono (vcLt_of_lt_of_le (vcTick_strict_gt _ _) (V.msg_rule hmsg)))

theorem logicalMono_of_vectorClock {N : Nat} {E : Type} {G : EventGraph N E}
    (V : VectorClockAssignment G) {e₁ e₂ : E} (h : HappensBefore G e₁ e₂) :
    vcLt (V.vc e₁) (V.vc e₂) ∧ vcSum (V.vc e₁) < vcSum (V.vc e₂) :=
  ⟨vector_clock_soundness V h, lamport_clock_condition (lamportOfVectorClock V) h⟩

end Gift43.LamportClocksAndVectorCausality
