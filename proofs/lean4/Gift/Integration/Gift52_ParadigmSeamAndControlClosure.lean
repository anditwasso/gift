-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2)
-- @spec(SPEC-M3)
-- @spec(SPEC-M4)
-- @discipline(TypeTheoryAndPL)
-- @axis(TypeAndEffectSoundness)

namespace Gift52_ParadigmSeamAndControlClosure

/-! ## 1. `check cond else { e : Never }` & Statement `when` Soundness (`G-09`) -/

inductive CtrlTy where
  | neverTy
  | unitTy
  | valTy
  deriving DecidableEq, Repr

def validFlatGuardElse (t : CtrlTy) : Bool :=
  t == .neverTy

def validWhenWithoutElse (t : CtrlTy) : Bool :=
  t == .unitTy || t == .neverTy

theorem flat_guard_requires_never (t : CtrlTy) :
    validFlatGuardElse t = true ↔ t = .neverTy := by
  cases t <;> simp [validFlatGuardElse]

theorem when_without_else_rejects_value :
    validWhenWithoutElse .valTy = false := by
  decide

/-! ## 2. Scoped `port` Closure Non-Escape & Cross-Suspend `StaleView` (`G-10`) -/

structure ClosureCap where
  capturesScopedPort : Bool
  escapesScope : Bool
  deriving DecidableEq, Repr

def closureSafe (c : ClosureCap) : Bool :=
  !(c.capturesScopedPort && c.escapesScope)

theorem scoped_port_closure_cannot_escape (c : ClosureCap)
    (h_cap : c.capturesScopedPort = true) (h_safe : closureSafe c = true) :
    c.escapesScope = false := by
  cases he : c.escapesScope
  · rfl
  · simp [closureSafe, h_cap, he] at h_safe

structure EntityBinding where
  crossedSuspend : Bool
  attemptsMutate : Bool
  deriving DecidableEq, Repr

def staleViewSafe (b : EntityBinding) : Bool :=
  !(b.crossedSuspend && b.attemptsMutate)

theorem suspended_binding_forbids_mutation (b : EntityBinding)
    (h_sus : b.crossedSuspend = true) (h_safe : staleViewSafe b = true) :
    b.attemptsMutate = false := by
  cases hm : b.attemptsMutate
  · rfl
  · simp [staleViewSafe, h_sus, hm] at h_safe

/-! ## 3. String Interpolation Taint Homomorphism (`G-11`) -/

inductive Taint where
  | clean
  | untrusted
  | secret
  deriving DecidableEq, Repr

def interpJoin : Taint → Taint → Option Taint
  | .secret, _        => none
  | _, .secret        => none
  | .untrusted, _     => some .untrusted
  | _, .untrusted     => some .untrusted
  | .clean, .clean    => some .clean

theorem secret_never_allowed_in_interp (t : Taint) :
    interpJoin .secret t = none ∧ interpJoin t .secret = none := by
  cases t <;> simp [interpJoin]

theorem untrusted_monotone_in_interp (t : Taint) (h : t ≠ .secret) :
    interpJoin .untrusted t = some .untrusted := by
  cases t with
  | clean => rfl
  | untrusted => rfl
  | secret => contradiction

/-! ## 4. Bounded Semilattice Join Properties (Commutativity, Associativity, Idempotence) -/

inductive Zone where
  | zA | zB | zC
  deriving DecidableEq, Repr

def zoneJoin : Zone → Zone → Zone
  | .zC, _   => .zC
  | _, .zC   => .zC
  | .zB, _   => .zB
  | _, .zB   => .zB
  | .zA, .zA => .zA

theorem zoneJoin_comm (a b : Zone) : zoneJoin a b = zoneJoin b a := by
  cases a <;> cases b <;> rfl

theorem zoneJoin_assoc (a b c : Zone) : zoneJoin (zoneJoin a b) c = zoneJoin a (zoneJoin b c) := by
  cases a <;> cases b <;> cases c <;> rfl

theorem zoneJoin_idem (a : Zone) : zoneJoin a a = a := by
  cases a <;> rfl

end Gift52_ParadigmSeamAndControlClosure
