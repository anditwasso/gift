-- File: Gift/V1/EpochMigrationL1.lean
-- Proof Tier: Level 1 (Abstract Meta-Theory; zero sorry, zero custom axiom)
set_option autoImplicit false

namespace Gift.EpochMigrationL1

structure WellBehavedLens (S V : Type) where
  get    : S → V
  put    : V → S → S
  getPut : ∀ (s : S), put (get s) s = s
  putGet : ∀ (v : V) (s : S), get (put v s) = v
  putPut : ∀ (v1 v2 : V) (s : S), put v2 (put v1 s) = put v2 s

def WellBehavedLens.comp {A B C : Type}
    (L1 : WellBehavedLens A B) (L2 : WellBehavedLens B C) : WellBehavedLens A C where
  get    := fun a => L2.get (L1.get a)
  put    := fun c a => L1.put (L2.put c (L1.get a)) a
  getPut := fun a => by rw [L2.getPut (L1.get a)]; exact L1.getPut a
  putGet := fun c a => by rw [L1.putGet (L2.put c (L1.get a)) a]; exact L2.putGet c (L1.get a)
  putPut := fun c1 c2 a => by
    rw [L1.putGet (L2.put c1 (L1.get a)) a]
    rw [L2.putPut c1 c2 (L1.get a)]
    exact L1.putPut (L2.put c1 (L1.get a)) (L2.put c2 (L1.get a)) a

structure EpochLens (S1 S2 : Type) where
  upcast        : S1 → S2
  downcast      : S2 → Option S1
  must1         : S1 → Prop
  must2         : S2 → Prop
  rollingGuard  : S2 → Prop
  preserveUp    : ∀ (s1 : S1), must1 s1 → must2 (upcast s1) ∧ rollingGuard (upcast s1)
  preserveDown  : ∀ (s2 : S2) (s1 : S1),
                    must2 s2 → rollingGuard s2 → downcast s2 = some s1 → must1 s1
  getPut        : ∀ (s1 : S1), must1 s1 → downcast (upcast s1) = some s1
  putGetGuarded : ∀ (s2 : S2) (s1 : S1),
                    must2 s2 → rollingGuard s2 → downcast s2 = some s1 → upcast s1 = s2

theorem rollback_lossless_under_guard {S1 S2 : Type} (L : EpochLens S1 S2)
    (s2 : S2) (s1 : S1)
    (hMust2 : L.must2 s2) (hGuard : L.rollingGuard s2)
    (hDown : L.downcast s2 = some s1) :
    L.must1 s1 ∧ L.upcast s1 = s2 ∧ L.downcast (L.upcast s1) = some s1 := by
  have hM1 : L.must1 s1 := L.preserveDown s2 s1 hMust2 hGuard hDown
  have hPG : L.upcast s1 = s2 := L.putGetGuarded s2 s1 hMust2 hGuard hDown
  have hGP : L.downcast (L.upcast s1) = some s1 := L.getPut s1 hM1
  exact ⟨hM1, hPG, hGP⟩

structure EpochSTS (S Obs : Type) where
  must : S → Prop
  step : S → Obs → S → Prop
  stepPreservesMust : ∀ (s s' : S) (o : Obs), must s → step s o s' → must s'

inductive MultiStep {S Obs : Type} (M : EpochSTS S Obs) : S → List Obs → S → Prop where
  | refl : ∀ (s : S), MultiStep M s [] s
  | cons : ∀ {s1 s2 s3 : S} {o : Obs} {tr : List Obs},
             M.step s1 o s2 → MultiStep M s2 tr s3 → MultiStep M s1 (o :: tr) s3

structure CrossEpochBisimWitness {S1 S2 Obs : Type}
    (M1 : EpochSTS S1 Obs) (M2 : EpochSTS S2 Obs) (L : EpochLens S1 S2) where
  mustEq1 : M1.must = L.must1
  mustEq2 : M2.must = L.must2
  stepPreservesGuard : ∀ (s2 s2' : S2) (o : Obs),
    L.must2 s2 → L.rollingGuard s2 → M2.step s2 o s2' → L.rollingGuard s2'
  simForward : ∀ (s1 s1' : S1) (o : Obs),
    L.must1 s1 → M1.step s1 o s1' → M2.step (L.upcast s1) o (L.upcast s1')
  simBackward : ∀ (s2 s2' : S2) (s1 : S1) (o : Obs),
    L.must2 s2 → L.rollingGuard s2 → L.downcast s2 = some s1 →
    M2.step s2 o s2' → ∃ s1' : S1, L.downcast s2' = some s1' ∧ M1.step s1 o s1'

def bisimRel {S1 S2 : Type} (L : EpochLens S1 S2) (s1 : S1) (s2 : S2) : Prop :=
  L.must1 s1 ∧ L.must2 s2 ∧ L.rollingGuard s2 ∧ L.upcast s1 = s2

theorem axiom_a2_single_step_bisim {S1 S2 Obs : Type}
    {M1 : EpochSTS S1 Obs} {M2 : EpochSTS S2 Obs} {L : EpochLens S1 S2}
    (W : CrossEpochBisimWitness M1 M2 L) :
    (∀ s1 s2 s1' o, bisimRel L s1 s2 → M1.step s1 o s1' →
      ∃ s2', M2.step s2 o s2' ∧ bisimRel L s1' s2') ∧
    (∀ s1 s2 s2' o, bisimRel L s1 s2 → M2.step s2 o s2' →
      ∃ s1', M1.step s1 o s1' ∧ bisimRel L s1' s2') := by
  constructor
  · intro s1 s2 s1' o ⟨hM1, _, _, hEq⟩ hStep1
    subst hEq
    have hM1' : L.must1 s1' := by
      have h1 : M1.must s1 := by rw [W.mustEq1]; exact hM1
      have h2 : M1.must s1' := M1.stepPreservesMust s1 s1' o h1 hStep1
      rw [W.mustEq1] at h2; exact h2
    have hUp' := L.preserveUp s1' hM1'
    exact ⟨L.upcast s1', W.simForward s1 s1' o hM1 hStep1, ⟨hM1', hUp'.1, hUp'.2, rfl⟩⟩
  · intro s1 s2 s2' o ⟨hM1, hM2, hG2, hEq⟩ hStep2
    have hDown : L.downcast s2 = some s1 := by rw [← hEq]; exact L.getPut s1 hM1
    obtain ⟨s1', hDown', hStep1⟩ := W.simBackward s2 s2' s1 o hM2 hG2 hDown hStep2
    have hM2' : L.must2 s2' := by
      have h1 : M2.must s2 := by rw [W.mustEq2]; exact hM2
      have h2 : M2.must s2' := M2.stepPreservesMust s2 s2' o h1 hStep2
      rw [W.mustEq2] at h2; exact h2
    have hG2' : L.rollingGuard s2' := W.stepPreservesGuard s2 s2' o hM2 hG2 hStep2
    have hM1' : L.must1 s1' := L.preserveDown s2' s1' hM2' hG2' hDown'
    have hUpEq : L.upcast s1' = s2' := L.putGetGuarded s2' s1' hM2' hG2' hDown'
    exact ⟨s1', hStep1, ⟨hM1', hM2', hG2', hUpEq⟩⟩

theorem axiom_a2_trace_forward {S1 S2 Obs : Type}
    {M1 : EpochSTS S1 Obs} {M2 : EpochSTS S2 Obs} {L : EpochLens S1 S2}
    (W : CrossEpochBisimWitness M1 M2 L) :
    ∀ {s1 s1' : S1} {s2 : S2} {tr : List Obs},
      bisimRel L s1 s2 → MultiStep M1 s1 tr s1' →
      ∃ s2', MultiStep M2 s2 tr s2' ∧ bisimRel L s1' s2' := by
  intro s1 s1' s2 tr hRel hMulti
  induction hMulti generalizing s2 with
  | refl s => exact ⟨s2, MultiStep.refl s2, hRel⟩
  | cons hStep hRest ih =>
    obtain ⟨s2_mid, hStep2, hRelMid⟩ := (axiom_a2_single_step_bisim W).1 _ _ _ _ hRel hStep
    obtain ⟨s2_end, hRest2, hRelEnd⟩ := ih hRelMid
    exact ⟨s2_end, MultiStep.cons hStep2 hRest2, hRelEnd⟩

theorem axiom_a2_trace_backward {S1 S2 Obs : Type}
    {M1 : EpochSTS S1 Obs} {M2 : EpochSTS S2 Obs} {L : EpochLens S1 S2}
    (W : CrossEpochBisimWitness M1 M2 L) :
    ∀ {s2 s2' : S2} {s1 : S1} {tr : List Obs},
      bisimRel L s1 s2 → MultiStep M2 s2 tr s2' →
      ∃ s1', MultiStep M1 s1 tr s1' ∧ bisimRel L s1' s2' := by
  intro s2 s2' s1 tr hRel hMulti
  induction hMulti generalizing s1 with
  | refl s => exact ⟨s1, MultiStep.refl s1, hRel⟩
  | cons hStep hRest ih =>
    obtain ⟨s1_mid, hStep1, hRelMid⟩ := (axiom_a2_single_step_bisim W).2 _ _ _ _ hRel hStep
    obtain ⟨s1_end, hRest1, hRelEnd⟩ := ih hRelMid
    exact ⟨s1_end, MultiStep.cons hStep1 hRest1, hRelEnd⟩

end Gift.EpochMigrationL1
