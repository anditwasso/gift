-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M5) @discipline(DataAndTooling) @axis(SecurityAndIsolation)
-- Module 35: Observability `ObsSafe` Non-Interference and Bounded Metric Cardinality.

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

def PubEquiv (s₁ s₂ : Nat → TaggedVal) : Prop :=
  ∀ k, (s₁ k).label = (s₂ k).label ∧ ((s₁ k).label = .pub → (s₁ k).payload = (s₂ k).payload)

def emitObs (v : TaggedVal) : Option Int :=
  match v.label with
  | .pub    => some v.payload
  | .secret => none

def emitLog (keys : List Nat) (s : Nat → TaggedVal) : List (Option Int) :=
  keys.map (fun k => emitObs (s k))

/-- `ObsSafe` telemetry non-interference: logs are independent of `.secret` payloads. -/
theorem obsSafe_noninterference (keys : List Nat) (s₁ s₂ : Nat → TaggedVal)
    (heq : PubEquiv s₁ s₂) : emitLog keys s₁ = emitLog keys s₂ := by
  induction keys with
  | nil => rfl
  | cons k ks ih =>
    simp only [emitLog, List.map_cons]
    have hhead : emitObs (s₁ k) = emitObs (s₂ k) := by
      rcases heq k with ⟨hlbl, hval⟩
      unfold emitObs
      cases h1 : (s₁ k).label with
      | pub =>
        rw [hlbl.symm.trans h1]
        exact congrArg some (hval h1)
      | secret =>
        rw [hlbl.symm.trans h1]
    rw [hhead]; exact congrArg (List.cons _) ih

/-- No `.secret` payload is ever emitted verbatim by `emitObs`. -/
theorem obsSafe_secret_always_redacted (v : TaggedVal) (hsec : v.label = .secret) :
    emitObs v = none := by
  unfold emitObs; rw [hsec]

/-! ### Part 2: Bounded Metric Label Cardinality (`E-OBS-UNBOUNDED-CARDINALITY`) -/

def cardinalityBound : List Nat → Nat
  | [] => 1
  | d :: ds => d * cardinalityBound ds

def ValidLabelTuple : List Nat → List Nat → Prop
  | [], [] => True
  | d :: ds, x :: xs => x < d ∧ ValidLabelTuple ds xs
  | _, _ => False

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

/-- Every statically accepted metric schema maps valid label tuples below `maxBudget`. -/
theorem bounded_metric_cardinality_sound (dims : List Nat) (maxBudget : Nat)
    (hbudget : cardinalityBound dims ≤ maxBudget) (vals : List Nat) (hv : ValidLabelTuple dims vals) :
    encodeLabel dims vals < maxBudget :=
  Nat.lt_of_lt_of_le (encodeLabel_lt_bound dims vals hv) hbudget

end Gift35
