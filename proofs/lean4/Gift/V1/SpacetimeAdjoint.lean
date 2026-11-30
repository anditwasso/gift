-- File: Gift/V1/SpacetimeAdjoint.lean
-- Level-1 Mechanized Core Skeleton in Lean 4 (0 sorry, 0 custom axioms, 0 external deps).
set_option autoImplicit false

namespace Gift.SpacetimeAdjoint

inductive Grade where
  | isoLocal   : Grade
  | adjAsync   : Grade
  | irrevHoriz : Grade
  deriving DecidableEq, Repr

def Grade.rank : Grade → Nat
  | .isoLocal   => 0
  | .adjAsync   => 1
  | .irrevHoriz => 2

def Grade.le (a b : Grade) : Prop := a.rank ≤ b.rank

def Grade.join : Grade → Grade → Grade
  | .isoLocal,   g           => g
  | g,           .isoLocal   => g
  | .adjAsync,   .adjAsync   => .adjAsync
  | .adjAsync,   .irrevHoriz => .irrevHoriz
  | .irrevHoriz, _           => .irrevHoriz

theorem Grade.join_comm (a b : Grade) : a.join b = b.join a := by cases a <;> cases b <;> rfl
theorem Grade.join_assoc (a b c : Grade) : (a.join b).join c = a.join (b.join c) := by cases a <;> cases b <;> cases c <;> rfl
theorem Grade.join_idem (a : Grade) : a.join a = a := by cases a <;> rfl

inductive Outcome (α : Type) where
  | ok     : α → Outcome α
  | fail   : Nat → Outcome α
  | cancel : Nat → Outcome α
  | halt   : Nat → Outcome α
  deriving DecidableEq, Repr

inductive Scope where
  | cancellable    : Scope
  | nonCancellable : Scope
  deriving DecidableEq, Repr

def AllowedInScope : Scope → Grade → Prop
  | .cancellable,    .irrevHoriz => False
  | .cancellable,    .isoLocal   => True
  | .cancellable,    .adjAsync   => True
  | .nonCancellable, _           => True

structure LocalState where
  free     : Nat
  reserved : Nat
  deriving DecidableEq, Repr

def LocalState.total (s : LocalState) : Nat := s.free + s.reserved

def localReserve (amt : Nat) (s : LocalState) : LocalState :=
  if amt ≤ s.free then { free := s.free - amt, reserved := s.reserved + amt } else s

def localReserveAdj (amt : Nat) (s : LocalState) : LocalState :=
  if amt ≤ s.reserved then { free := s.free + amt, reserved := s.reserved - amt } else s

theorem local_iso_conservation (amt : Nat) (s : LocalState) (h_bal : amt ≤ s.free) :
    localReserveAdj amt (localReserve amt s) = s ∧
    (localReserveAdj amt (localReserve amt s)).total = s.total := by
  have h_eq : localReserveAdj amt (localReserve amt s) = s := by
    cases s with
    | mk free reserved =>
      have h_res : amt ≤ reserved + amt := Nat.le_add_left amt reserved
      simp only [localReserve, localReserveAdj, h_bal, h_res, ite_true]
      congr 1
      · exact Nat.sub_add_cancel h_bal
      · exact Nat.add_sub_cancel reserved amt
  exact ⟨h_eq, congrArg LocalState.total h_eq⟩

structure RemoteState where
  free      : Nat
  escrowed  : Nat
  committed : Bool
  fence     : Nat
  deriving DecidableEq, Repr

def RemoteState.total (r : RemoteState) : Nat := r.free + r.escrowed

def applyForward (amt epoch : Nat) (r : RemoteState) : RemoteState :=
  if r.fence ≤ epoch then
    if r.committed = false then
      if amt ≤ r.free then
        { free := r.free - amt, escrowed := r.escrowed + amt, committed := true, fence := epoch }
      else r
    else r
  else r

def applyAdjoint (amt compEpoch : Nat) (r : RemoteState) : RemoteState :=
  if compEpoch < r.fence then r
  else if r.committed = true then
    if amt ≤ r.escrowed then
      { free := r.free + amt, escrowed := r.escrowed - amt, committed := false, fence := compEpoch }
    else { r with committed := false, fence := compEpoch }
  else { r with committed := false, fence := compEpoch }

theorem applyAdjoint_idempotent (amt compEpoch : Nat) (r : RemoteState) :
    applyAdjoint amt compEpoch (applyAdjoint amt compEpoch r) = applyAdjoint amt compEpoch r := by
  by_cases h1 : compEpoch < r.fence
  · simp [applyAdjoint, h1]
  · by_cases h2 : r.committed = true
    · by_cases h3 : amt ≤ r.escrowed
      · simp [applyAdjoint, h1, h2, h3]
      · simp [applyAdjoint, h1, h2, h3]
    · simp [applyAdjoint, h1, h2]

theorem tombstone_rejects_zombie_forward
    (amt epoch : Nat) (r : RemoteState) (h_fence : r.fence ≤ epoch + 1) :
    applyForward amt epoch (applyAdjoint amt (epoch + 1) r) = applyAdjoint amt (epoch + 1) r := by
  have h_not_lt : ¬ (epoch + 1 < r.fence) := Nat.not_lt.mpr h_fence
  have h_not_le : ¬ (epoch + 1 ≤ epoch) := Nat.not_succ_le_self epoch
  by_cases h2 : r.committed = true
  · by_cases h3 : amt ≤ r.escrowed
    · simp [applyAdjoint, applyForward, h_not_lt, h2, h3, h_not_le]
    · simp [applyAdjoint, applyForward, h_not_lt, h2, h3, h_not_le]
  · simp [applyAdjoint, applyForward, h_not_lt, h2, h_not_le]

theorem cross_lightcone_normal_conservation
    (amt epoch : Nat) (r : RemoteState)
    (h_uncomm : r.committed = false) (h_fence : r.fence ≤ epoch) (h_bal : amt ≤ r.free) :
    let r1 := applyForward amt epoch r
    let r2 := applyAdjoint amt (epoch + 1) r1
    r2.free = r.free ∧ r2.escrowed = r.escrowed ∧ r2.committed = false ∧ r2.total = r.total := by
  have h_not_lt : ¬ (epoch + 1 < epoch) := Nat.not_lt.mpr (Nat.le_succ epoch)
  have h_esc    : amt ≤ r.escrowed + amt := Nat.le_add_left amt r.escrowed
  simp only [applyForward, applyAdjoint, h_fence, h_uncomm, h_bal, h_not_lt, h_esc,
             ite_true, ite_false, RemoteState.total]
  refine ⟨Nat.sub_add_cancel h_bal, Nat.add_sub_cancel r.escrowed amt, trivial, ?_⟩
  rw [Nat.sub_add_cancel h_bal, Nat.add_sub_cancel r.escrowed amt]

structure LightConeNet where
  distDelay : Nat
  gst       : Nat
  delta     : Nat
  h_phys    : distDelay ≤ delta

inductive ForwardHistory where
  | committedBefore    : ForwardHistory
  | droppedInPartition : ForwardHistory
  | delayedZombieAfter : ForwardHistory
  deriving DecidableEq, Repr

def execHistory (amt epoch : Nat) (r0 : RemoteState) : ForwardHistory → RemoteState
  | .committedBefore    => applyAdjoint amt (epoch + 1) (applyForward amt epoch r0)
  | .droppedInPartition => applyAdjoint amt (epoch + 1) r0
  | .delayedZombieAfter => applyForward amt epoch (applyAdjoint amt (epoch + 1) r0)

theorem post_gst_eventual_conservation
    (net : LightConeNet) (t_abort amt epoch : Nat)
    (r0 : RemoteState) (hist : ForwardHistory)
    (h_uncomm : r0.committed = false) (h_fence : r0.fence ≤ epoch) (h_bal : amt ≤ r0.free) :
    ∃ t_recv : Nat,
      max t_abort net.gst + net.distDelay ≤ t_recv ∧
      t_recv ≤ max t_abort net.gst + net.delta ∧
      let r_final := execHistory amt epoch r0 hist
      r_final.free = r0.free ∧ r_final.escrowed = r0.escrowed ∧
      r_final.committed = false ∧ r_final.total = r0.total := by
  refine ⟨max t_abort net.gst + net.distDelay, Nat.le_refl _,
          Nat.add_le_add_left net.h_phys (max t_abort net.gst), ?_⟩
  have h_fence1 : r0.fence ≤ epoch + 1 := Nat.le_trans h_fence (Nat.le_succ epoch)
  have h_not_lt : ¬ (epoch + 1 < r0.fence) := Nat.not_lt.mpr h_fence1
  cases hist with
  | committedBefore => exact cross_lightcone_normal_conservation amt epoch r0 h_uncomm h_fence h_bal
  | droppedInPartition => simp [execHistory, applyAdjoint, h_not_lt, h_uncomm, RemoteState.total]
  | delayedZombieAfter =>
    rw [execHistory, tombstone_rejects_zombie_forward amt epoch r0 h_fence1]
    simp [applyAdjoint, h_not_lt, h_uncomm, RemoteState.total]

inductive TypedOp : Scope → Grade → Nat → Type where
  | isoOp   : (sc : Scope) → (amt : Nat) → TypedOp sc .isoLocal 0
  | adjOp   : (sc : Scope) → (amt : Nat) → (lv : Nat) → (0 < lv) → TypedOp sc .adjAsync lv
  | irrevOp : (lv : Nat) → (0 < lv) → TypedOp .nonCancellable .irrevHoriz lv
  | seq     : {sc : Scope} → {g1 g2 : Grade} → {l1 l2 : Nat} →
              TypedOp sc g1 l1 → TypedOp sc g2 l2 → TypedOp sc (g1.join g2) (l1 + l2)

theorem allowed_join {sc : Scope} {g1 g2 : Grade}
    (h1 : AllowedInScope sc g1) (h2 : AllowedInScope sc g2) :
    AllowedInScope sc (g1.join g2) := by
  cases sc <;> cases g1 <;> cases g2 <;> simp [AllowedInScope, Grade.join] at h1 h2 ⊢

theorem typedOp_respects_scope {sc : Scope} {g : Grade} {lv : Nat}
    (op : TypedOp sc g lv) : AllowedInScope sc g := by
  induction op with
  | isoOp sc _ => cases sc <;> trivial
  | adjOp sc _ _ _ => cases sc <;> trivial
  | irrevOp _ _ => trivial
  | seq _ _ ih1 ih2 => exact allowed_join ih1 ih2

theorem irrev_forbidden_in_cancellable_cone
    {lv : Nat} (op : TypedOp .cancellable .irrevHoriz lv) : False :=
  typedOp_respects_scope op

inductive HorizonObs where
  | confirmed | definitelyDropped | unknownPartition
  deriving DecidableEq, Repr

def stepIrrevHorizon (opId : Nat) : HorizonObs → Outcome Unit
  | .confirmed => .ok ()
  | .definitelyDropped => .fail opId
  | .unknownPartition => .halt opId

theorem spacetime_adjoint_conservation
    (net : LightConeNet) (t_abort opId amt epoch : Nat)
    (s : LocalState) (h_local : amt ≤ s.free)
    (r0 : RemoteState) (hist : ForwardHistory)
    (h_uncomm : r0.committed = false) (h_fence : r0.fence ≤ epoch) (h_remote : amt ≤ r0.free) :
    (localReserveAdj amt (localReserve amt s) = s ∧
     (localReserveAdj amt (localReserve amt s)).total = s.total) ∧
    ((∀ r : RemoteState,
        applyAdjoint amt (epoch + 1) (applyAdjoint amt (epoch + 1) r) =
        applyAdjoint amt (epoch + 1) r) ∧
     (∃ t_recv : Nat,
        max t_abort net.gst + net.distDelay ≤ t_recv ∧
        t_recv ≤ max t_abort net.gst + net.delta ∧
        let r_final := execHistory amt epoch r0 hist
        r_final.free = r0.free ∧ r_final.escrowed = r0.escrowed ∧
        r_final.committed = false ∧ r_final.total = r0.total)) ∧
    ((∀ {lv : Nat}, TypedOp .cancellable .irrevHoriz lv → False) ∧
     stepIrrevHorizon opId .unknownPartition = .halt opId) := by
  refine ⟨local_iso_conservation amt s h_local, ?_, ?_⟩
  · exact ⟨fun r => applyAdjoint_idempotent amt (epoch + 1) r,
           post_gst_eventual_conservation net t_abort amt epoch r0 hist h_uncomm h_fence h_remote⟩
  · exact ⟨fun op => irrev_forbidden_in_cancellable_cone op, rfl⟩

end Gift.SpacetimeAdjoint
