-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M5) @discipline(DataAndTooling) @axis(SecurityAndIsolation)
/-
  Gift v1.0–v2.0 Formal Verification Suite — Module 35
  Observability `ObsSafe` Non-Interference (Zero Secret Leakage into Logs/Metrics)
  and Compile-Time Bounded Metric Cardinality Budget (`E-OBS-UNBOUNDED-CARDINALITY`)
-/

namespace Gift35

/-! ### Part 1: `ObsSafe` Secret Non-Interference in Logs & Traces -/

inductive SecLabel where
  | pub
  | secret
  deriving Repr, DecidableEq

structure TaggedVal where
  label : SecLabel
  payload : Int
  deriving Repr, DecidableEq

/-- Public-equivalent state pair: all `.pub` values agree, `.secret` values may differ arbitrarily. -/
def PubEquiv (s₁ s₂ : Nat → TaggedVal) : Prop :=
  ∀ k, (s₁ k).label = (s₂ k).label ∧ ((s₁ k).label = .pub → (s₁ k).payload = (s₂ k).payload)

/-- Safe telemetry emitter: only `ObsSafe` (`.pub`) values are emitted verbatim; `.secret` values are redacted. -/
def emitObs (v : TaggedVal) : Option Int :=
  match v.label with
  | .pub    => some v.payload
  | .secret => none

def emitLog (keys : List Nat) (s : Nat → TaggedVal) : List (Option Int) :=
  keys.map (fun k => emitObs (s k))

/-- Theorem 1: `ObsSafe` Telemetry Non-Interference — Logs/Traces are strictly independent of `Secret<T>`. -/
theorem obsSafe_noninterference (keys : List Nat) (s₁ s₂ : Nat → TaggedVal)
    (heq : PubEquiv s₁ s₂) :
    emitLog keys s₁ = emitLog keys s₂ := by
  induction keys with
  | nil => rfl
  | cons k ks ih =>
    simp only [emitLog, List.map_cons]
    have hhead : emitObs (s₁ k) = emitObs (s₂ k) := by
      have hk := heq k
      rcases hk with ⟨hlbl, hval⟩
      unfold emitObs
      cases h1 : (s₁ k).label with
      | pub =>
        have h2 : (s₂ k).label = .pub := hlbl.symm.trans h1
        rw [h2]
        exact congrArg some (hval h1)
      | secret =>
        have h2 : (s₂ k).label = .secret := hlbl.symm.trans h1
        rw [h2]
    rw [hhead]; exact congrArg (List.cons _) ih

/-- Theorem 2: No `Secret<T>` payload ever appears as `some _` in an `ObsSafe` emission. -/
theorem obsSafe_secret_always_redacted (v : TaggedVal) (hsec : v.label = .secret) :
    emitObs v = none := by
  unfold emitObs
  rw [hsec]

/-! ### Part 2: Bounded Metric Label Cardinality (`E-OBS-UNBOUNDED-CARDINALITY`) -/

/-- A metric schema specifies finite domain bounds `d_i` for each label dimension. -/
def cardinalityBound : List Nat → Nat
  | [] => 1
  | d :: ds => d * cardinalityBound ds

/-- A concrete label tuple conforms to a bounded schema if each coordinate is `< d_i`. -/
def ValidLabelTuple : List Nat → List Nat → Prop
  | [], [] => True
  | d :: ds, x :: xs => x < d ∧ ValidLabelTuple ds xs
  | _, _ => False

/-- Encoding a valid label tuple into a unique index `< cardinalityBound dims` (mixed-radix injection). -/
def encodeLabel : List Nat → List Nat → Nat
  | [], [] => 0
  | _ :: ds, x :: xs => x * cardinalityBound ds + encodeLabel ds xs
  | _, _ => 0

theorem encodeLabel_lt_bound (dims vals : List Nat) (h : ValidLabelTuple dims vals) :
    encodeLabel dims vals < cardinalityBound dims := by
  induction dims generalizing vals with
  | nil =>
    cases vals with
    | nil => simp [encodeLabel, cardinalityBound]
    | cons _ _ => cases h
  | cons d ds ih =>
    cases vals with
    | nil => cases h
    | cons x xs =>
      rcases h with ⟨hx, hxs⟩
      have hrec := ih xs hxs
      simp only [encodeLabel, cardinalityBound]
      have hmul : (x + 1) * cardinalityBound ds ≤ d * cardinalityBound ds :=
        Nat.mul_le_mul_right (cardinalityBound ds) hx
      have hadd : x * cardinalityBound ds + cardinalityBound ds = (x + 1) * cardinalityBound ds := by
        rw [Nat.add_mul, Nat.one_mul]
      omega

theorem encodeLabel_injective (dims v₁ v₂ : List Nat)
    (h₁ : ValidLabelTuple dims v₁) (h₂ : ValidLabelTuple dims v₂)
    (heq : encodeLabel dims v₁ = encodeLabel dims v₂) : v₁ = v₂ := by
  induction dims generalizing v₁ v₂ with
  | nil =>
    cases v₁ with
    | nil =>
      cases v₂ with
      | nil => rfl
      | cons _ _ => exact False.elim h₂
    | cons _ _ => exact False.elim h₁
  | cons d ds ih =>
    cases v₁ with
    | nil => exact False.elim h₁
    | cons x₁ xs₁ =>
      cases v₂ with
      | nil => exact False.elim h₂
      | cons x₂ xs₂ =>
        rcases h₁ with ⟨hx₁, hxs₁⟩
        rcases h₂ with ⟨hx₂, hxs₂⟩
        have hb₁ := encodeLabel_lt_bound ds xs₁ hxs₁
        have hb₂ := encodeLabel_lt_bound ds xs₂ hxs₂
        simp only [encodeLabel] at heq
        have hx_eq : x₁ = x₂ := by
          rcases Nat.lt_trichotomy x₁ x₂ with hlt | heqx | hgt
          · have hle : (x₁ + 1) * cardinalityBound ds ≤ x₂ * cardinalityBound ds :=
              Nat.mul_le_mul_right _ hlt
            have hstep : x₁ * cardinalityBound ds + cardinalityBound ds = (x₁ + 1) * cardinalityBound ds := by
              rw [Nat.add_mul, Nat.one_mul]
            omega
          · exact heqx
          · have hle : (x₂ + 1) * cardinalityBound ds ≤ x₁ * cardinalityBound ds :=
              Nat.mul_le_mul_right _ hgt
            have hstep : x₂ * cardinalityBound ds + cardinalityBound ds = (x₂ + 1) * cardinalityBound ds := by
              rw [Nat.add_mul, Nat.one_mul]
            omega
        subst hx_eq
        have htail : encodeLabel ds xs₁ = encodeLabel ds xs₂ := by omega
        rw [ih xs₁ xs₂ hxs₁ hxs₂ htail]

/-- Theorem 3: Bounded Metric Cardinality — Every statically accepted metric schema
    maps all distinct valid label combinations injectively into `< cardinalityBound dims`
    (guaranteed bounded time-series memory, zero cardinality explosion). -/
theorem bounded_metric_cardinality_sound (dims : List Nat) (maxBudget : Nat)
    (hbudget : cardinalityBound dims ≤ maxBudget) (vals : List Nat) (hv : ValidLabelTuple dims vals) :
    encodeLabel dims vals < maxBudget :=
  Nat.lt_of_lt_of_le (encodeLabel_lt_bound dims vals hv) hbudget

#print axioms obsSafe_noninterference
#print axioms obsSafe_secret_always_redacted
#print axioms encodeLabel_lt_bound
#print axioms encodeLabel_injective
#print axioms bounded_metric_cardinality_sound

end Gift35
