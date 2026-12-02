-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)

import Gift.Distributed.Gift42_CapTheoremAndBft3fPlus1Law5
import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift62: Hop-3 Lowering (`G-09`..`G-12`), Universal Infinite-Space Pareto Optimality,
    and Full-Chain Soundness -/

namespace Gift.Hop3

/-! ## Cell G-09: Canonical Wire Tag Encoding Injectivity (`Outcome4` & `GFCBOR1`) -/

inductive Outcome4 where
  | ok | fail | cancel | halt
  deriving DecidableEq, Repr

inductive Gfcbor1Tag where
  | unsignedInt | negativeInt | byteString | textString
  | array | map | semanticTag | simpleFloat
  deriving DecidableEq, Repr

inductive WireTag where
  | outcome (o : Outcome4)
  | gfcbor1 (t : Gfcbor1Tag)
  deriving DecidableEq, Repr

def encodeOutcomeTag : Outcome4 → Nat
  | .ok => 16
  | .fail => 17
  | .cancel => 18
  | .halt => 19

def decodeOutcomeTag : Nat → Option Outcome4
  | 16 => some .ok
  | 17 => some .fail
  | 18 => some .cancel
  | 19 => some .halt
  | _ => none

def encodeGfcbor1Tag : Gfcbor1Tag → Nat
  | .unsignedInt => 0
  | .negativeInt => 32
  | .byteString => 64
  | .textString => 96
  | .array => 128
  | .map => 160
  | .semanticTag => 192
  | .simpleFloat => 224

def decodeGfcbor1Tag : Nat → Option Gfcbor1Tag
  | 0 => some .unsignedInt
  | 32 => some .negativeInt
  | 64 => some .byteString
  | 96 => some .textString
  | 128 => some .array
  | 160 => some .map
  | 192 => some .semanticTag
  | 224 => some .simpleFloat
  | _ => none

def encodeTag : WireTag → Nat
  | .outcome o => encodeOutcomeTag o
  | .gfcbor1 t => encodeGfcbor1Tag t

def decodeTag (b : Nat) : Option WireTag :=
  match decodeOutcomeTag b with
  | some o => some (.outcome o)
  | none =>
    match decodeGfcbor1Tag b with
    | some t => some (.gfcbor1 t)
    | none => none

theorem decodeTag_encodeTag (w : WireTag) :
    decodeTag (encodeTag w) = some w := by
  cases w with
  | outcome o => cases o <;> rfl
  | gfcbor1 t => cases t <;> rfl

theorem hop3_g09_canonical_unique (a b : WireTag)
    (h : encodeTag a = encodeTag b) : a = b :=
  Option.some.inj
    ((decodeTag_encodeTag a).symm.trans ((congrArg decodeTag h).trans (decodeTag_encodeTag b)))

/-! ## Cell G-10: `Outcome4` Retry Safety & Crash-Checkpoint Roundtrip Preservation -/

def canAutoRetry : Outcome4 → Bool
  | .ok => false
  | .fail => true
  | .cancel => false
  | .halt => false

def outcomeRank : Outcome4 → Nat
  | .ok => 0
  | .fail => 1
  | .cancel => 2
  | .halt => 3

def outcomeJoin : Outcome4 → Outcome4 → Outcome4
  | .halt, _ => .halt
  | _, .halt => .halt
  | .cancel, _ => .cancel
  | _, .cancel => .cancel
  | .fail, _ => .fail
  | _, .fail => .fail
  | .ok, .ok => .ok

theorem outcome4_auto_retry_iff (o : Outcome4) :
    canAutoRetry o = true ↔ o = .fail := by
  cases o <;> decide

theorem outcome4_cancel_and_halt_never_retry :
    canAutoRetry .cancel = false ∧ canAutoRetry .halt = false :=
  ⟨rfl, rfl⟩

theorem outcomeJoin_comm (a b : Outcome4) :
    outcomeJoin a b = outcomeJoin b a := by
  cases a <;> cases b <;> rfl

theorem outcomeJoin_assoc (a b c : Outcome4) :
    outcomeJoin (outcomeJoin a b) c = outcomeJoin a (outcomeJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

structure CpsState where
  stepPc    : Nat
  epoch     : Nat
  leaseHeld : Bool
  payload   : Nat
  lastOut   : Outcome4
  deriving DecidableEq, Repr

structure CheckpointFrame where
  version   : Nat
  tagByte   : Nat
  stepPc    : Nat
  epoch     : Nat
  leaseHeld : Bool
  payload   : Nat
  checksum  : Nat
  deriving DecidableEq, Repr

def frameChecksum (stepPc epoch : Nat) (leaseHeld : Bool) (payload tagByte : Nat) : Nat :=
  stepPc + epoch * 31 + (if leaseHeld then 1 else 0) * 7 + payload * 13 + tagByte * 17

def checkpoint (s : CpsState) : CheckpointFrame :=
  let tb := encodeOutcomeTag s.lastOut
  { version := 1, tagByte := tb, stepPc := s.stepPc, epoch := s.epoch
  , leaseHeld := s.leaseHeld, payload := s.payload
  , checksum := frameChecksum s.stepPc s.epoch s.leaseHeld s.payload tb }

def restore (f : CheckpointFrame) : Option CpsState :=
  if f.version = 1 ∧
     f.checksum = frameChecksum f.stepPc f.epoch f.leaseHeld f.payload f.tagByte then
    match decodeOutcomeTag f.tagByte with
    | some out =>
      some { stepPc := f.stepPc, epoch := f.epoch, leaseHeld := f.leaseHeld
           , payload := f.payload, lastOut := out }
    | none => none
  else none

theorem checkpoint_restore_roundtrip (s : CpsState) :
    restore (checkpoint s) = some s := by
  rcases s with ⟨_, _, _, _, out⟩
  cases out <;> simp [checkpoint, restore, decodeOutcomeTag, encodeOutcomeTag]

theorem hop3_g10_outcome4_sound (o : Outcome4) (s : CpsState) :
    (canAutoRetry o = true ↔ o = .fail) ∧
    restore (checkpoint s) = some s :=
  ⟨outcome4_auto_retry_iff o, checkpoint_restore_roundtrip s⟩

/-! ## Cell G-11: Well-Founded `while ... decreases m` Bound & Scoped `with_lease` Cleanup -/

def iterStep {State : Type} (step : State → State) : Nat → State → State
  | 0, s => s
  | k + 1, s => iterStep step k (step s)

theorem while_decreases_bound_aux
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s) :
    ∀ (n : Nat) (s : State), m s ≤ n →
      ∃ steps : Nat, steps ≤ m s ∧ guard (iterStep step steps s) = false := by
  intro n; induction n with
  | zero =>
    intro s hle; cases hg : guard s with
    | false => exact ⟨0, Nat.zero_le _, hg⟩
    | true => have := hdec s hg; omega
  | succ n ih =>
    intro s hle; cases hg : guard s with
    | false => exact ⟨0, Nat.zero_le _, hg⟩
    | true =>
      have := hdec s hg
      obtain ⟨k, hk, hterm⟩ := ih (step s) (by omega)
      exact ⟨k + 1, by omega, hterm⟩

theorem while_decreases_bound
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s₀ : State) :
    ∃ steps : Nat, steps ≤ m s₀ ∧ guard (iterStep step steps s₀) = false :=
  while_decreases_bound_aux guard step m hdec (m s₀) s₀ (Nat.le_refl (m s₀))

inductive LeaseExit where
  | normal (val : Int)
  | earlyExit (out : Outcome4)
  deriving DecidableEq, Repr

structure LeaseFrame where
  held         : Bool
  cleanupCount : Nat
  exitResult   : Option LeaseExit
  deriving DecidableEq, Repr

def acquireLease : LeaseFrame :=
  { held := true, cleanupCount := 0, exitResult := none }

def releaseLease (lf : LeaseFrame) (res : LeaseExit) : LeaseFrame :=
  if lf.held then { held := false, cleanupCount := lf.cleanupCount + 1, exitResult := some res }
  else { lf with exitResult := some res }

def execWithLease (body : Unit → LeaseExit) : LeaseFrame :=
  releaseLease acquireLease (body ())

theorem with_lease_normal_cleanup (body : Unit → LeaseExit) (v : Int)
    (h : body () = .normal v) :
    (execWithLease body).cleanupCount = 1 ∧
    (execWithLease body).held = false ∧
    (execWithLease body).exitResult = some (.normal v) := by
  dsimp [execWithLease, acquireLease, releaseLease]; rw [h]; exact ⟨rfl, rfl, rfl⟩

theorem with_lease_early_exit_cleanup (body : Unit → LeaseExit) (o : Outcome4)
    (h : body () = .earlyExit o) :
    (execWithLease body).cleanupCount = 1 ∧
    (execWithLease body).held = false ∧
    (execWithLease body).exitResult = some (.earlyExit o) := by
  dsimp [execWithLease, acquireLease, releaseLease]; rw [h]; exact ⟨rfl, rfl, rfl⟩

theorem hop3_g11_wf_termination
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s₀ : State)
    (normalBody earlyBody : Unit → LeaseExit)
    (v : Int) (o : Outcome4)
    (hnorm : normalBody () = .normal v)
    (hearly : earlyBody () = .earlyExit o) :
    (∃ steps : Nat, steps ≤ m s₀ ∧ guard (iterStep step steps s₀) = false) ∧
    ((execWithLease normalBody).cleanupCount = 1 ∧
     (execWithLease normalBody).held = false ∧
     (execWithLease normalBody).exitResult = some (.normal v)) ∧
    ((execWithLease earlyBody).cleanupCount = 1 ∧
     (execWithLease earlyBody).held = false ∧
     (execWithLease earlyBody).exitResult = some (.earlyExit o)) :=
  ⟨while_decreases_bound guard step m hdec s₀,
   with_lease_normal_cleanup normalBody v hnorm,
   with_lease_early_exit_cleanup earlyBody o hearly⟩

/-! ## Cell G-12: Universal Infinite-Space Hop-3 Pareto Optimality (Pigeonhole + CAP) -/

inductive OutcomeClass where
  | ok | fail | cancel | halt
  deriving DecidableEq, Repr

private theorem four_distinct_lt_implies_ge_four (a b c d n : Nat)
    (ha : a < n) (hb : b < n) (hc : c < n) (hd : d < n)
    (hab : a ≠ b) (hac : a ≠ c) (had : a ≠ d)
    (hbc : b ≠ c) (hbd : b ≠ d) (hcd : c ≠ d) : 4 ≤ n := by
  by_cases h : 4 ≤ n
  · exact h
  · rcases (by omega : a = 0 ∨ a = 1 ∨ a = 2) with rfl | rfl | rfl <;>
    rcases (by omega : b = 0 ∨ b = 1 ∨ b = 2) with rfl | rfl | rfl <;>
    rcases (by omega : c = 0 ∨ c = 1 ∨ c = 2) with rfl | rfl | rfl <;>
    rcases (by omega : d = 0 ∨ d = 1 ∨ d = 2) with rfl | rfl | rfl <;>
    first | exact absurd rfl hab | exact absurd rfl hac | exact absurd rfl had
          | exact absurd rfl hbc | exact absurd rfl hbd | exact absurd rfl hcd

theorem outcome_algebra_universal_lower_bound (n : Nat)
    (enc : OutcomeClass → Fin n)
    (hinj : ∀ a b : OutcomeClass, enc a = enc b → a = b) :
    4 ≤ n :=
  four_distinct_lt_implies_ge_four
    (enc .ok).val (enc .fail).val (enc .cancel).val (enc .halt).val n
    (enc .ok).isLt (enc .fail).isLt (enc .cancel).isLt (enc .halt).isLt
    (fun h => OutcomeClass.noConfusion (hinj .ok .fail (Fin.ext h)))
    (fun h => OutcomeClass.noConfusion (hinj .ok .cancel (Fin.ext h)))
    (fun h => OutcomeClass.noConfusion (hinj .ok .halt (Fin.ext h)))
    (fun h => OutcomeClass.noConfusion (hinj .fail .cancel (Fin.ext h)))
    (fun h => OutcomeClass.noConfusion (hinj .fail .halt (Fin.ext h)))
    (fun h => OutcomeClass.noConfusion (hinj .cancel .halt (Fin.ext h)))

def outcomeClassToOutcome4 : OutcomeClass → Outcome4
  | .ok => .ok
  | .fail => .fail
  | .cancel => .cancel
  | .halt => .halt

def outcome4ToFin4 : Outcome4 → Fin 4
  | .ok => ⟨0, by decide⟩
  | .fail => ⟨1, by decide⟩
  | .cancel => ⟨2, by decide⟩
  | .halt => ⟨3, by decide⟩

def outcomeClassToFin4 (c : OutcomeClass) : Fin 4 :=
  outcome4ToFin4 (outcomeClassToOutcome4 c)

theorem outcomeClassToFin4_injective (a b : OutcomeClass)
    (h : outcomeClassToFin4 a = outcomeClassToFin4 b) : a = b := by
  cases a <;> cases b <;> first | rfl | exact absurd (congrArg Fin.val h) (by decide)

def boolToNat : Bool → Nat
  | false => 0
  | true => 1

private theorem boolToNat_le_one (b : Bool) : boolToNat b ≤ 1 := by
  cases b <;> decide

private theorem eq_true_of_pos_boolToNat {b : Bool} (h : 0 < boolToNat b) : b = true := by
  cases b with
  | false => exact absurd h (Nat.lt_irrefl 0)
  | true => rfl

private theorem zeroIndicator_le_one (n : Nat) : (if n = 0 then 1 else 0) ≤ 1 := by
  cases n with
  | zero => exact Nat.le_refl 1
  | succ _ => exact Nat.zero_le 1

structure UniversalHop3Design where
  outcomeCard                      : Nat
  coloringTax                      : Nat
  coreHeapAllocs                   : Nat
  retryAndCrashSound               : Bool
  scopedCleanupSound               : Bool
  claimsAvailableUnderPartition    : Bool
  claimsLinearizableUnderPartition : Bool
  deriving DecidableEq, Repr

structure FeasibleHop3 (L : UniversalHop3Design) : Prop where
  separatesOutcomes :
    ∃ enc : OutcomeClass → Fin L.outcomeCard,
      ∀ a b : OutcomeClass, enc a = enc b → a = b
  capRealizable :
    ∃ P : Gift42.CapTheoremAndBft3fPlus1Law5.RegisterProtocol Bool,
      (L.claimsAvailableUnderPartition = true →
        Gift42.CapTheoremAndBft3fPlus1Law5.Available P) ∧
      (L.claimsLinearizableUnderPartition = true →
        Gift42.CapTheoremAndBft3fPlus1Law5.Linearizable P false)

theorem feasible_no_coord_free_cp (L : UniversalHop3Design) (hF : FeasibleHop3 L) :
    ¬ (L.claimsAvailableUnderPartition = true ∧ L.claimsLinearizableUnderPartition = true) := by
  intro ⟨ha, hl⟩; obtain ⟨P, hA, hL⟩ := hF.capRealizable
  exact Gift42.CapTheoremAndBft3fPlus1Law5.cap_theorem_impossibility false true (by decide) P
    ⟨hA ha, hL hl⟩

def giftHop3 : UniversalHop3Design :=
  { outcomeCard := 4, coloringTax := 0, coreHeapAllocs := 0
  , retryAndCrashSound := true, scopedCleanupSound := true
  , claimsAvailableUnderPartition := false, claimsLinearizableUnderPartition := true }

theorem giftHop3_feasible : FeasibleHop3 giftHop3 where
  separatesOutcomes := ⟨outcomeClassToFin4, outcomeClassToFin4_injective⟩
  capRealizable :=
    ⟨ Gift42.CapTheoremAndBft3fPlus1Law5.cpProtocol false
    , fun h => Bool.noConfusion h
    , fun _ => Gift42.CapTheoremAndBft3fPlus1Law5.cpProtocol_linearizable false ⟩

structure UniversalWeaklyDominates (a b : UniversalHop3Design) : Prop where
  outcomeCard_le    : a.outcomeCard ≤ b.outcomeCard
  coloringTax_le    : a.coloringTax ≤ b.coloringTax
  coreHeapAllocs_le : a.coreHeapAllocs ≤ b.coreHeapAllocs
  retrySound_ge     : boolToNat b.retryAndCrashSound ≤ boolToNat a.retryAndCrashSound
  cleanupSound_ge   : boolToNat b.scopedCleanupSound ≤ boolToNat a.scopedCleanupSound
  avail_ge : boolToNat b.claimsAvailableUnderPartition ≤
    boolToNat a.claimsAvailableUnderPartition
  linearizable_ge : boolToNat b.claimsLinearizableUnderPartition ≤
    boolToNat a.claimsLinearizableUnderPartition

def UniversalStrictlyDominates (a b : UniversalHop3Design) : Prop :=
  UniversalWeaklyDominates a b ∧
  (a.outcomeCard < b.outcomeCard ∨
   a.coloringTax < b.coloringTax ∨
   a.coreHeapAllocs < b.coreHeapAllocs ∨
   boolToNat b.retryAndCrashSound < boolToNat a.retryAndCrashSound ∨
   boolToNat b.scopedCleanupSound < boolToNat a.scopedCleanupSound ∨
   boolToNat b.claimsAvailableUnderPartition < boolToNat a.claimsAvailableUnderPartition ∨
   boolToNat b.claimsLinearizableUnderPartition < boolToNat a.claimsLinearizableUnderPartition)

theorem hop3_universal_global_pareto_optimal :
    ∀ L : UniversalHop3Design, FeasibleHop3 L → ¬ UniversalStrictlyDominates L giftHop3 := by
  rintro L hF ⟨hWeak, hCard | hColor | hAlloc | hRetry | hClean | hAvail | hLin⟩
  · obtain ⟨enc, hinj⟩ := hF.separatesOutcomes
    have := outcome_algebra_universal_lower_bound L.outcomeCard enc hinj
    dsimp [giftHop3] at hCard; omega
  · dsimp [giftHop3] at hColor; omega
  · dsimp [giftHop3] at hAlloc; omega
  · exact Nat.not_lt.mpr (boolToNat_le_one _) hRetry
  · exact Nat.not_lt.mpr (boolToNat_le_one _) hClean
  · exact feasible_no_coord_free_cp L hF
      ⟨eq_true_of_pos_boolToNat hAvail, eq_true_of_pos_boolToNat hWeak.linearizable_ge⟩
  · exact Nat.not_lt.mpr (boolToNat_le_one _) hLin

/-! ### Cross-Link to `Gift.Pareto` (`Gift59_ParetoOptimalityFoundations`) & Feasible Universe -/

abbrev Hop3FeasibleUniverse : UniversalHop3Design → Prop := FeasibleHop3

def hop3ObjectiveVec (L : UniversalHop3Design) (i : Fin 7) : Nat :=
  match i.val with
  | 0 => 5 - L.outcomeCard
  | 1 => if L.coloringTax = 0 then 1 else 0
  | 2 => if L.coreHeapAllocs = 0 then 1 else 0
  | 3 => boolToNat L.retryAndCrashSound
  | 4 => boolToNat L.scopedCleanupSound
  | 5 => boolToNat L.claimsAvailableUnderPartition
  | _ => boolToNat L.claimsLinearizableUnderPartition

theorem hop3_pareto_dominates_feasible_universe :
    Hop3FeasibleUniverse giftHop3 ∧
    ∀ L : UniversalHop3Design, Hop3FeasibleUniverse L →
      ¬ Gift.Pareto.ParetoDominates (hop3ObjectiveVec L) (hop3ObjectiveVec giftHop3) := by
  refine ⟨giftHop3_feasible, fun L hF ⟨hle, j, hj⟩ => ?_⟩
  match hjv : j.val with
  | 0 =>
    obtain ⟨enc, hinj⟩ := hF.separatesOutcomes
    have := outcome_algebra_universal_lower_bound L.outcomeCard enc hinj
    simp only [hop3ObjectiveVec, hjv, giftHop3] at hj; omega
  | 1 =>
    simp only [hop3ObjectiveVec, hjv, giftHop3, ↓reduceIte] at hj
    have := zeroIndicator_le_one L.coloringTax; omega
  | 2 =>
    simp only [hop3ObjectiveVec, hjv, giftHop3, ↓reduceIte] at hj
    have := zeroIndicator_le_one L.coreHeapAllocs; omega
  | 3 =>
    dsimp [hop3ObjectiveVec] at hj; rw [hjv] at hj
    exact Nat.not_lt.mpr (boolToNat_le_one _) hj
  | 4 =>
    dsimp [hop3ObjectiveVec] at hj; rw [hjv] at hj
    exact Nat.not_lt.mpr (boolToNat_le_one _) hj
  | 5 =>
    dsimp [hop3ObjectiveVec] at hj; rw [hjv] at hj
    exact feasible_no_coord_free_cp L hF
      ⟨eq_true_of_pos_boolToNat hj, eq_true_of_pos_boolToNat (hle ⟨6, by decide⟩)⟩
  | 6 =>
    dsimp [hop3ObjectiveVec] at hj; rw [hjv] at hj
    exact Nat.not_lt.mpr (boolToNat_le_one _) hj
  | n + 7 =>
    have h := j.isLt; rw [hjv] at h; omega

theorem hop3_g12_pareto_optimal :
    FeasibleHop3 giftHop3 ∧
    (∀ L : UniversalHop3Design, FeasibleHop3 L → ¬ UniversalStrictlyDominates L giftHop3) ∧
    (∀ L : UniversalHop3Design, Hop3FeasibleUniverse L →
      ¬ Gift.Pareto.ParetoDominates (hop3ObjectiveVec L) (hop3ObjectiveVec giftHop3)) :=
  ⟨giftHop3_feasible, hop3_universal_global_pareto_optimal,
    hop3_pareto_dominates_feasible_universe.2⟩

/-! ## Full-Chain Hop-3 Compositional Closure (`G-09` ∧ `G-10` ∧ `G-11` ∧ `G-12`) -/

theorem hop3_full_chain_soundness
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s₀ : State)
    (wa wb : WireTag) (htag : encodeTag wa = encodeTag wb)
    (o : Outcome4) (cps : CpsState)
    (normalBody earlyBody : Unit → LeaseExit)
    (v : Int) (eo : Outcome4)
    (hnorm : normalBody () = .normal v)
    (hearly : earlyBody () = .earlyExit eo) :
    (wa = wb) ∧
    ((canAutoRetry o = true ↔ o = .fail) ∧ restore (checkpoint cps) = some cps) ∧
    ((∃ steps : Nat, steps ≤ m s₀ ∧ guard (iterStep step steps s₀) = false) ∧
     ((execWithLease normalBody).cleanupCount = 1 ∧
      (execWithLease normalBody).held = false ∧
      (execWithLease normalBody).exitResult = some (.normal v)) ∧
     ((execWithLease earlyBody).cleanupCount = 1 ∧
      (execWithLease earlyBody).held = false ∧
      (execWithLease earlyBody).exitResult = some (.earlyExit eo))) ∧
    (FeasibleHop3 giftHop3 ∧
     (∀ L : UniversalHop3Design, FeasibleHop3 L → ¬ UniversalStrictlyDominates L giftHop3) ∧
     (∀ L : UniversalHop3Design, Hop3FeasibleUniverse L →
       ¬ Gift.Pareto.ParetoDominates (hop3ObjectiveVec L) (hop3ObjectiveVec giftHop3))) :=
  ⟨hop3_g09_canonical_unique wa wb htag,
   hop3_g10_outcome4_sound o cps,
   hop3_g11_wf_termination guard step m hdec s₀ normalBody earlyBody v eo hnorm hearly,
   hop3_g12_pareto_optimal⟩

end Gift.Hop3
