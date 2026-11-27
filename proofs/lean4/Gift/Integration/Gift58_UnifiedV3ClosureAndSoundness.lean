-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-WORKFLOW-01) @spec(SPEC-HB-01) @spec(SPEC-RULEBOOK-01) @spec(SPEC-OVERVIEW-EN) @spec(SPEC-PQC-01) @spec(SPEC-INDEX-00) @spec(SPEC-LIFT-01)
-- @spec(SPEC-M8)
-- @spec(SPEC-M1)
-- @spec(SPEC-M2)
-- @spec(SPEC-M5)
-- @discipline(FormalVerificationAndLogic)
-- @axis(VerificationAndTCB)

/-!
# Gift Formal Verification Suite — Module 58
## Unified v3 Closure and ADR-071 Language-Design Soundness

Mechanizes the five core `ADR-071` language-design soundness theorems with
zero `sorry`, zero custom `axiom`, zero `admit`, and zero `partial`:

1. `Outcome4` Retry-Safety & Severity Lattice Monotonicity
2. `with_lease` Exact-Once Linearity Under Normal Return and Early Exit (`?` / `check` / `break`)
3. `Qual<T, C, I>` Commutative Product Lattice & Non-Interference
4. Nominal `Currency` & SI `UnitKind` Isolation
5. Well-Founded `while ... decreases m` Totality (Zero Silent Truncation)
-/

namespace Gift58_UnifiedV3ClosureAndSoundness

/-! ## Theorem 1: `Outcome4` Retry-Safety & Lattice Monotonicity -/

/-- Four-valued execution outcome distinguishing retryable domain failures from
    cooperative cancellation and unrecoverable halts. -/
inductive Outcome4 where
  | ok
  | fail
  | cancel
  | halt
  deriving DecidableEq, Repr

/-- Automatic retry predicate: only `.fail` is eligible for automatic retry. -/
def canAutoRetry : Outcome4 → Bool
  | .ok     => false
  | .fail   => true
  | .cancel => false
  | .halt   => false

/-- Severity rank encoding the total order `ok ≤ fail ≤ cancel ≤ halt`. -/
def outcomeRank : Outcome4 → Nat
  | .ok     => 0
  | .fail   => 1
  | .cancel => 2
  | .halt   => 3

/-- Severity partial order on `Outcome4`. -/
def outcomeLe (a b : Outcome4) : Prop :=
  outcomeRank a ≤ outcomeRank b

/-- Least upper bound (join) on the `Outcome4` severity lattice. -/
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
  cases o with
  | ok     => simp [canAutoRetry]
  | fail   => simp [canAutoRetry]
  | cancel => simp [canAutoRetry]
  | halt   => simp [canAutoRetry]

theorem outcome4_cancel_and_halt_never_retry :
    canAutoRetry .cancel = false ∧ canAutoRetry .halt = false :=
  ⟨rfl, rfl⟩

theorem outcomeJoin_comm (a b : Outcome4) :
    outcomeJoin a b = outcomeJoin b a := by
  cases a <;> cases b <;> rfl

theorem outcomeJoin_assoc (a b c : Outcome4) :
    outcomeJoin (outcomeJoin a b) c = outcomeJoin a (outcomeJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem outcomeJoin_idem (a : Outcome4) :
    outcomeJoin a a = a := by
  cases a <;> rfl

theorem outcomeJoin_monotone (a₁ a₂ b₁ b₂ : Outcome4)
    (ha : outcomeLe a₁ a₂) (hb : outcomeLe b₁ b₂) :
    outcomeLe (outcomeJoin a₁ b₁) (outcomeJoin a₂ b₂) := by
  cases a₁ <;> cases a₂ <;> cases b₁ <;> cases b₂ <;>
    (dsimp [outcomeLe, outcomeRank, outcomeJoin] at ha hb ⊢; omega)

theorem outcomeJoin_upper_bound (a b : Outcome4) :
    outcomeLe a (outcomeJoin a b) ∧ outcomeLe b (outcomeJoin a b) := by
  cases a <;> cases b <;> (dsimp [outcomeLe, outcomeRank, outcomeJoin]; omega)

/-! ## Theorem 2: `with_lease` Exact-Once Linearity Under Early Exit -/

/-- Step outcome of a scoped body inside `with_lease`: either a normal value
    return or an early control-flow exit (`?` / `check` / `break`). -/
inductive StepRes where
  | normal (v : Int)
  | earlyExit (code : Nat)
  deriving DecidableEq, Repr

/-- Operational state tracking whether the lease is currently held, how many times
    cleanup has executed, and the final propagated step result. -/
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

/-- Operational semantics for `with_lease`: acquires the resource, evaluates `body`,
    and deterministically runs cleanup exactly once before returning or propagating
    any early exit. -/
def execWithLease (body : Unit → StepRes) : LeaseState :=
  let st0 := acquireLease
  let res := body ()
  releaseLease st0 res

theorem with_lease_exact_once_cleanup (body : Unit → StepRes) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).acquired = false := by
  dsimp [execWithLease, acquireLease, releaseLease]
  exact ⟨rfl, rfl⟩

theorem with_lease_normal_exit_linear (body : Unit → StepRes) (v : Int)
    (h : body () = .normal v) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).result = some (.normal v) := by
  dsimp [execWithLease, acquireLease, releaseLease]
  rw [h]
  exact ⟨rfl, rfl⟩

theorem with_lease_early_exit_linear (body : Unit → StepRes) (code : Nat)
    (h : body () = .earlyExit code) :
    (execWithLease body).leaseCleanupCount = 1 ∧
    (execWithLease body).result = some (.earlyExit code) := by
  dsimp [execWithLease, acquireLease, releaseLease]
  rw [h]
  exact ⟨rfl, rfl⟩

/-! ## Theorem 3: `Qual<T, C, I>` Commutative Product Lattice & Non-Interference -/

/-- Confidentiality axis (`public ≤ secret`). -/
inductive Conf where
  | public
  | secret
  deriving DecidableEq, Repr

/-- Integrity axis (`trusted ≤ untrusted` in taint join order). -/
inductive Integ where
  | trusted
  | untrusted
  deriving DecidableEq, Repr

/-- Security qualifier product lattice element `Qual<T, C, I>`. -/
structure SecQual where
  conf : Conf
  integ : Integ
  deriving DecidableEq, Repr

def confJoin : Conf → Conf → Conf
  | .secret, _       => .secret
  | _, .secret       => .secret
  | .public, .public => .public

def confMeet : Conf → Conf → Conf
  | .public, _       => .public
  | _, .public       => .public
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

theorem confJoin_comm (a b : Conf) : confJoin a b = confJoin b a := by
  cases a <;> cases b <;> rfl

theorem confJoin_assoc (a b c : Conf) :
    confJoin (confJoin a b) c = confJoin a (confJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem confJoin_idem (a : Conf) : confJoin a a = a := by
  cases a <;> rfl

theorem confMeet_comm (a b : Conf) : confMeet a b = confMeet b a := by
  cases a <;> cases b <;> rfl

theorem confMeet_assoc (a b c : Conf) :
    confMeet (confMeet a b) c = confMeet a (confMeet b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem confMeet_idem (a : Conf) : confMeet a a = a := by
  cases a <;> rfl

theorem integJoin_comm (a b : Integ) : integJoin a b = integJoin b a := by
  cases a <;> cases b <;> rfl

theorem integJoin_assoc (a b c : Integ) :
    integJoin (integJoin a b) c = integJoin a (integJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem integJoin_idem (a : Integ) : integJoin a a = a := by
  cases a <;> rfl

theorem integMeet_comm (a b : Integ) : integMeet a b = integMeet b a := by
  cases a <;> cases b <;> rfl

theorem integMeet_assoc (a b c : Integ) :
    integMeet (integMeet a b) c = integMeet a (integMeet b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem integMeet_idem (a : Integ) : integMeet a a = a := by
  cases a <;> rfl

theorem qualJoin_comm (a b : SecQual) : qualJoin a b = qualJoin b a := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      dsimp [qualJoin]
      rw [confJoin_comm ac bc, integJoin_comm ai bi]

theorem qualJoin_assoc (a b c : SecQual) :
    qualJoin (qualJoin a b) c = qualJoin a (qualJoin b c) := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      cases c with
      | mk cc ci =>
        dsimp [qualJoin]
        rw [confJoin_assoc ac bc cc, integJoin_assoc ai bi ci]

theorem qualJoin_idem (a : SecQual) : qualJoin a a = a := by
  cases a with
  | mk ac ai =>
    dsimp [qualJoin]
    rw [confJoin_idem ac, integJoin_idem ai]

theorem qualMeet_comm (a b : SecQual) : qualMeet a b = qualMeet b a := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      dsimp [qualMeet]
      rw [confMeet_comm ac bc, integMeet_comm ai bi]

theorem qualMeet_assoc (a b c : SecQual) :
    qualMeet (qualMeet a b) c = qualMeet a (qualMeet b c) := by
  cases a with
  | mk ac ai =>
    cases b with
    | mk bc bi =>
      cases c with
      | mk cc ci =>
        dsimp [qualMeet]
        rw [confMeet_assoc ac bc cc, integMeet_assoc ai bi ci]

theorem qualMeet_idem (a : SecQual) : qualMeet a a = a := by
  cases a with
  | mk ac ai =>
    dsimp [qualMeet]
    rw [confMeet_idem ac, integMeet_idem ai]

/-- Confidentiality non-interference: `secret` never downgrades to `public`
    under `qualJoin` without an explicit `declassify` gate. -/
theorem qual_secret_no_downgrade (a b : SecQual) (h : a.conf = .secret) :
    (qualJoin a b).conf = .secret ∧
    (qualJoin b a).conf = .secret ∧
    (qualJoin a b).conf ≠ .public := by
  cases a with
  | mk ac _ =>
    cases b with
    | mk bc _ =>
      dsimp at h
      subst h
      cases bc <;> refine ⟨rfl, rfl, ?_⟩ <;> (intro hc; cases hc)

/-- Integrity non-interference: `untrusted` never upgrades to `trusted`
    under `qualJoin` without an explicit `validate` gate. -/
theorem qual_untrusted_no_upgrade (a b : SecQual) (h : a.integ = .untrusted) :
    (qualJoin a b).integ = .untrusted ∧
    (qualJoin b a).integ = .untrusted ∧
    (qualJoin a b).integ ≠ .trusted := by
  cases a with
  | mk _ ai =>
    cases b with
    | mk _ bi =>
      dsimp at h
      subst h
      cases bi <;> refine ⟨rfl, rfl, ?_⟩ <;> (intro hi; cases hi)

/-! ## Theorem 4: Nominal `Currency` & SI `UnitKind` Isolation -/

/-- Nominal ISO-4217 currency tags. -/
inductive Currency where
  | USD
  | EUR
  | CNY
  | SGD
  deriving DecidableEq, Repr

/-- Phantom-typed monetary value indexed by nominal `Currency` and fixed decimal `scale`. -/
structure Money (c : Currency) (scale : Nat) where
  minorUnits : Int
  deriving DecidableEq, Repr

/-- Type-safe monetary addition statically requiring identical currency `c` and `scale`. -/
def addMoney {c : Currency} {scale : Nat} (a b : Money c scale) : Money c scale :=
  { minorUnits := a.minorUnits + b.minorUnits }

theorem currency_usd_ne_eur : Currency.USD ≠ Currency.EUR := by
  intro h
  cases h

theorem addMoney_preserves_currency_and_scale
    {c : Currency} {scale : Nat} (a b : Money c scale) :
    (addMoney a b).minorUnits = a.minorUnits + b.minorUnits :=
  rfl

theorem addMoney_comm {c : Currency} {scale : Nat} (a b : Money c scale) :
    addMoney a b = addMoney b a := by
  cases a with
  | mk ma =>
    cases b with
    | mk mb =>
      dsimp [addMoney]
      rw [Int.add_comm]

/-- Nominal SI / physical unit tags preventing cross-dimension conflation. -/
inductive UnitKind where
  | minute
  | meter
  | second
  | kilogram
  deriving DecidableEq, Repr

/-- Dimension-indexed scalar quantity. -/
structure Quantity (u : UnitKind) where
  value : Int
  deriving DecidableEq, Repr

/-- Type-safe dimensional addition statically requiring identical `UnitKind`. -/
def addQuantity {u : UnitKind} (a b : Quantity u) : Quantity u :=
  { value := a.value + b.value }

theorem unit_minute_ne_meter : UnitKind.minute ≠ UnitKind.meter := by
  intro h
  cases h

theorem addQuantity_comm {u : UnitKind} (a b : Quantity u) :
    addQuantity a b = addQuantity b a := by
  cases a with
  | mk va =>
    cases b with
    | mk vb =>
      dsimp [addQuantity]
      rw [Int.add_comm]

/-! ## Theorem 5: Well-Founded `while ... decreases m` Totality -/

/-- `k`-step iteration of a deterministic state transition `step`. -/
def iterStep {State : Type} (step : State → State) : Nat → State → State
  | 0, s     => s
  | k + 1, s => iterStep step k (step s)

/-- Auxiliary bounded-measure induction proving termination within `m s` steps. -/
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
    | false =>
      exact ⟨0, Nat.zero_le (m s), hg⟩
    | true =>
      have hlt : m (step s) < m s := hdec s hg
      omega
  | succ n ih =>
    intro s hle
    cases hg : guard s with
    | false =>
      exact ⟨0, Nat.zero_le (m s), hg⟩
    | true =>
      have hlt : m (step s) < m s := hdec s hg
      have hle' : m (step s) ≤ n := by omega
      obtain ⟨k, hk, hterm⟩ := ih (step s) hle'
      refine ⟨k + 1, ?_, ?_⟩
      · omega
      · exact hterm

/-- Well-founded totality theorem: any loop whose step strictly decreases `m : State → Nat`
    whenever `guard s = true` terminates in at most `m s₀` steps with `guard = false`
    (zero silent fuel truncation). -/
theorem while_decreases_totality
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s₀ : State) :
    ∃ k : Nat, k ≤ m s₀ ∧ guard (iterStep step k s₀) = false :=
  while_decreases_terminates_aux guard step m hdec (m s₀) s₀ (Nat.le_refl (m s₀))

/-- Total well-founded `while ... decreases m` loop evaluator (no `partial`). -/
def whileDecreases
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s : State) : State :=
  if hg : guard s = true then
    whileDecreases guard step m hdec (step s)
  else
    s
termination_by m s
decreasing_by
  exact hdec s hg

/-- Postcondition theorem: `whileDecreases` always exits with `guard = false`
    (guaranteeing genuine loop exit with zero silent truncation). -/
theorem while_decreases_postcondition
    {State : Type} (guard : State → Bool) (step : State → State) (m : State → Nat)
    (hdec : ∀ s : State, guard s = true → m (step s) < m s)
    (s : State) :
    guard (whileDecreases guard step m hdec s) = false := by
  rw [whileDecreases]
  cases Decidable.em (guard s = true) with
  | inl hg =>
    rw [dif_pos hg]
    exact while_decreases_postcondition guard step m hdec (step s)
  | inr hg =>
    rw [dif_neg hg]
    cases hb : guard s with
    | false => rfl
    | true => exact absurd hb hg
termination_by m s
decreasing_by
  exact hdec s hg

end Gift58_UnifiedV3ClosureAndSoundness
