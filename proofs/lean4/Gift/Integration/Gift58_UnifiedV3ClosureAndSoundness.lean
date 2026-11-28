-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-WORKFLOW-01) @spec(SPEC-HB-01) @spec(SPEC-RULEBOOK-01) @spec(SPEC-OVERVIEW-EN) @spec(SPEC-PQC-01) @spec(SPEC-INDEX-00) @spec(SPEC-LIFT-01)
-- @spec(SPEC-M8)
-- @spec(SPEC-M1)
-- @spec(SPEC-M2)
-- @spec(SPEC-M5)
-- @discipline(FormalVerificationAndLogic)
-- @axis(VerificationAndTCB)

import Gift.Semantics.Gift61_Hop2_StaticSemanticsParetoAndFullChain
import Gift.Distributed.Gift62_Hop3_LoweringDistributedParetoAndFullChain

/-!
# Gift Formal Verification Suite — Module 58
Unified v3 closure and ADR-071 language-design soundness:
1. `Outcome4` retry-safety & severity lattice monotonicity
2. `with_lease` exact-once linearity under normal return and early exit
3. `Qual<T, C, I>` commutative product lattice & non-interference
4. Nominal `Currency` & SI `UnitKind` isolation
5. Well-founded `while ... decreases m` totality & postcondition
-/

namespace Gift58_UnifiedV3ClosureAndSoundness

/-! ## 1. `Outcome4` Retry-Safety & Lattice Monotonicity -/

abbrev Outcome4 := Gift.Hop3.Outcome4

def canAutoRetry : Outcome4 → Bool
  | .fail => true
  | _     => false

def outcomeRank : Outcome4 → Nat
  | .ok     => 0
  | .fail   => 1
  | .cancel => 2
  | .halt   => 3

def outcomeLe (a b : Outcome4) : Prop := outcomeRank a ≤ outcomeRank b

def outcomeJoin : Outcome4 → Outcome4 → Outcome4
  | .halt, _   => .halt
  | _, .halt   => .halt
  | .cancel, _ => .cancel
  | _, .cancel => .cancel
  | .fail, _   => .fail
  | _, .fail   => .fail
  | .ok, .ok   => .ok

theorem outcome4_auto_retry_iff (o : Outcome4) :
    canAutoRetry o = true ↔ o = .fail := by
  cases o <;> simp [canAutoRetry]

theorem outcome4_cancel_and_halt_never_retry :
    canAutoRetry .cancel = false ∧ canAutoRetry .halt = false :=
  ⟨rfl, rfl⟩

theorem outcomeJoin_monotone (a₁ a₂ b₁ b₂ : Outcome4)
    (ha : outcomeLe a₁ a₂) (hb : outcomeLe b₁ b₂) :
    outcomeLe (outcomeJoin a₁ b₁) (outcomeJoin a₂ b₂) := by
  cases a₁ <;> cases a₂ <;> cases b₁ <;> cases b₂ <;>
    (dsimp [outcomeLe, outcomeRank, outcomeJoin] at ha hb ⊢; omega)

/-! ## 2. `with_lease` Exact-Once Linearity Under Early Exit -/

inductive StepRes where
  | normal (v : Int)
  | earlyExit (code : Nat)
  deriving DecidableEq, Repr

structure LeaseState where
  acquired : Bool
  leaseCleanupCount : Nat
  result : Option StepRes
  deriving DecidableEq, Repr

def acquireLease : LeaseState :=
  { acquired := true, leaseCleanupCount := 0, result := none }

def releaseLease (st : LeaseState) (res : StepRes) : LeaseState :=
  if st.acquired then
    { acquired := false, leaseCleanupCount := st.leaseCleanupCount + 1, result := some res }
  else
    { st with result := some res }

def execWithLease (body : Unit → StepRes) : LeaseState :=
  releaseLease acquireLease (body ())

theorem with_lease_exact_once_cleanup (body : Unit → StepRes) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).acquired = false :=
  ⟨rfl, rfl⟩

theorem with_lease_normal_exit_linear (body : Unit → StepRes) (v : Int)
    (h : body () = .normal v) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).result = some (.normal v) := by
  dsimp [execWithLease, acquireLease, releaseLease]; rw [h]; exact ⟨rfl, rfl⟩

theorem with_lease_early_exit_linear (body : Unit → StepRes) (code : Nat)
    (h : body () = .earlyExit code) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).result = some (.earlyExit code) := by
  dsimp [execWithLease, acquireLease, releaseLease]; rw [h]; exact ⟨rfl, rfl⟩

/-! ## 3. `Qual<T, C, I>` Commutative Product Lattice & Non-Interference -/

abbrev Conf := Gift.Hop2.Conf
abbrev Integ := Gift.Hop2.Integ
abbrev SecQual := Gift.Hop2.SecQual

def confJoin : Conf → Conf → Conf
  | .secret, _ => .secret
  | _, .secret => .secret
  | .pub, .pub => .pub

def confMeet : Conf → Conf → Conf
  | .pub, _          => .pub
  | _, .pub          => .pub
  | .secret, .secret => .secret

def integJoin : Integ → Integ → Integ
  | .untrusted, _      => .untrusted
  | _, .untrusted      => .untrusted
  | .trusted, .trusted => .trusted

def integMeet : Integ → Integ → Integ
  | .trusted, _            => .trusted
  | _, .trusted            => .trusted
  | .untrusted, .untrusted => .untrusted

def qualJoin (a b : SecQual) : SecQual :=
  { conf := confJoin a.conf b.conf, integ := integJoin a.integ b.integ }

def qualMeet (a b : SecQual) : SecQual :=
  { conf := confMeet a.conf b.conf, integ := integMeet a.integ b.integ }

theorem qualJoin_comm (a b : SecQual) : qualJoin a b = qualJoin b a := by
  cases a with | mk ac ai => cases b with | mk bc bi =>
    cases ac <;> cases ai <;> cases bc <;> cases bi <;> rfl

theorem qualMeet_comm (a b : SecQual) : qualMeet a b = qualMeet b a := by
  cases a with | mk ac ai => cases b with | mk bc bi =>
    cases ac <;> cases ai <;> cases bc <;> cases bi <;> rfl

theorem qual_secret_no_downgrade (a b : SecQual) (h : a.conf = .secret) :
    (qualJoin a b).conf = .secret ∧
    (qualJoin b a).conf = .secret ∧
    (qualJoin a b).conf ≠ .pub := by
  cases a with | mk ac _ => cases b with | mk bc _ =>
    dsimp at h; subst h
    cases bc <;> refine ⟨rfl, rfl, ?_⟩ <;> (intro hc; cases hc)

theorem qual_untrusted_no_upgrade (a b : SecQual) (h : a.integ = .untrusted) :
    (qualJoin a b).integ = .untrusted ∧
    (qualJoin b a).integ = .untrusted ∧
    (qualJoin a b).integ ≠ .trusted := by
  cases a with | mk _ ai => cases b with | mk _ bi =>
    dsimp at h; subst h
    cases bi <;> refine ⟨rfl, rfl, ?_⟩ <;> (intro hi; cases hi)

/-! ## 4. Nominal `Currency` & SI `UnitKind` Isolation -/

inductive Currency where | USD | EUR | CNY | SGD
  deriving DecidableEq, Repr

structure Money (c : Currency) (scale : Nat) where
  minorUnits : Int
  deriving DecidableEq, Repr

def addMoney {c : Currency} {scale : Nat} (a b : Money c scale) : Money c scale :=
  { minorUnits := a.minorUnits + b.minorUnits }

theorem currency_usd_ne_eur : Currency.USD ≠ Currency.EUR := by
  intro h; cases h

inductive UnitKind where | minute | meter | second | kilogram
  deriving DecidableEq, Repr

structure Quantity (u : UnitKind) where
  value : Int
  deriving DecidableEq, Repr

def addQuantity {u : UnitKind} (a b : Quantity u) : Quantity u :=
  { value := a.value + b.value }

theorem unit_minute_ne_meter : UnitKind.minute ≠ UnitKind.meter := by
  intro h; cases h

/-! ## 5. Well-Founded `while ... decreases m` Totality -/

def iterStep {State : Type} (step : State → State) : Nat → State → State
  | 0, s     => s
  | k + 1, s => iterStep step k (step s)

theorem while_decreases_terminates_aux
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s) :
    ∀ (n : Nat) (s : State), m s ≤ n →
      ∃ k : Nat, k ≤ m s ∧ guard (iterStep step k s) = false := by
  intro n
  induction n with
  | zero =>
    intro s hle
    cases hg : guard s with
    | false => exact ⟨0, Nat.zero_le (m s), hg⟩
    | true => have hlt := hdec s hg; omega
  | succ n ih =>
    intro s hle
    cases hg : guard s with
    | false => exact ⟨0, Nat.zero_le (m s), hg⟩
    | true =>
      have hlt := hdec s hg
      obtain ⟨k, hk, hterm⟩ := ih (step s) (by omega)
      exact ⟨k + 1, by omega, hterm⟩

theorem while_decreases_totality
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s₀ : State) :
    ∃ k : Nat, k ≤ m s₀ ∧ guard (iterStep step k s₀) = false :=
  while_decreases_terminates_aux guard step m hdec (m s₀) s₀ (Nat.le_refl (m s₀))

def whileDecreases
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s : State) : State :=
  if hg : guard s = true then
    let _ := hg
    whileDecreases guard step m hdec (step s)
  else
    s
termination_by m s
decreasing_by exact hdec s hg

theorem while_decreases_postcondition
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s : State) :
    guard (whileDecreases guard step m hdec s) = false := by
  rw [whileDecreases]
  split
  · exact while_decreases_postcondition guard step m hdec (step s)
  · rename_i hg
    cases hb : guard s with
    | false => rfl
    | true => exact absurd hb hg
termination_by m s
decreasing_by exact hdec s ‹_›

end Gift58_UnifiedV3ClosureAndSoundness
