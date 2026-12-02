-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 20: Zone C FFI Panic Firewall, Taint Validation, Linear Ownership & Zone Isolation.

import Gift.Core.Gift57_PerceusAndZoneCSoundness

namespace Gift20ZoneCFfi

universe u v w z

inductive HostOutcome (α : Type u) where
  | ok (val : α) | hostPanic (msg : String)
  deriving Repr, DecidableEq

inductive GiftOutcome (α : Type u) (ε : Type v) where
  | ok (val : α) | fail (err : ε) | cancel | halt (msg : String)
  deriving Repr, DecidableEq

abbrev Untrusted (α : Type u) := Gift57.Untrusted α
abbrev Untrusted.mk {α : Type u} (raw : α) : Untrusted α := Gift57.Untrusted.mk raw

structure Verified (α : Type u) where
  val : α
  deriving Repr, DecidableEq

def GiftOutcome.isHalt {α : Type u} {ε : Type v} : GiftOutcome α ε → Bool
  | .halt _ => true
  | _ => false

def GiftOutcome.isOk {α : Type u} {ε : Type v} : GiftOutcome α ε → Bool
  | .ok _ => true
  | _ => false

def GiftOutcome.bind {α : Type u} {β : Type w} {ε : Type v}
    (x : GiftOutcome α ε) (f : α → GiftOutcome β ε) : GiftOutcome β ε :=
  match x with
  | .ok a => f a
  | .fail e => .fail e
  | .cancel => .cancel
  | .halt msg => .halt msg

def ffiFirewall {α : Type u} {ε : Type v} : HostOutcome α → GiftOutcome (Untrusted α) ε
  | .ok v => .ok (Untrusted.mk v)
  | .hostPanic msg => .halt msg

def validate {α : Type u} (pred : α → Bool) (u : Untrusted α) : Option (Verified α) :=
  if pred u.raw then some (Verified.mk u.raw) else none

def validateOutcome {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (u : Untrusted α) : GiftOutcome (Verified α) ε :=
  match validate pred u with
  | some v => .ok v
  | none => .fail onReject

def ffiCallValidated {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (h : HostOutcome α) : GiftOutcome (Verified α) ε :=
  (ffiFirewall h).bind (validateOutcome pred onReject)

theorem ffi_panic_never_escapes {α : Type u} {ε : Type v} (msg : String) :
    ffiFirewall (ε := ε) (HostOutcome.hostPanic (α := α) msg) = GiftOutcome.halt msg := rfl

theorem ffi_return_always_untrusted {α : Type u} {ε : Type v} (h : HostOutcome α) :
    (∃ v : α, ffiFirewall (ε := ε) h = GiftOutcome.ok (Untrusted.mk v)) ∨
    (∃ msg : String, ffiFirewall (ε := ε) h = GiftOutcome.halt msg) := by
  cases h with
  | ok v => exact .inl ⟨v, rfl⟩
  | hostPanic msg => exact .inr ⟨msg, rfl⟩

theorem validate_sound {α : Type u} (pred : α → Bool) (u : Untrusted α) (v : Verified α) :
    validate pred u = some v → pred v.val = true := by
  unfold validate; cases h : pred u.raw <;> intro hEq <;> simp at hEq
  subst hEq; exact h

theorem validate_preserves_val {α : Type u} (pred : α → Bool) (u : Untrusted α) (v : Verified α) :
    validate pred u = some v → v.val = u.raw := by
  unfold validate; cases h : pred u.raw <;> intro hEq <;> simp at hEq
  subst hEq; rfl

theorem validate_complete {α : Type u} (pred : α → Bool) (u : Untrusted α)
    (h : pred u.raw = true) : validate pred u = some (Verified.mk u.raw) := by simp [validate, h]

theorem validate_rejects_invalid {α : Type u} (pred : α → Bool) (u : Untrusted α)
    (h : pred u.raw = false) : validate pred u = none := by simp [validate, h]

theorem ffiCallValidated_sound {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (h : HostOutcome α) (v : Verified α) :
    ffiCallValidated pred onReject h = GiftOutcome.ok v →
    pred v.val = true ∧ h = HostOutcome.ok v.val := by
  cases h with
  | hostPanic _ => intro hEq; simp [ffiCallValidated, ffiFirewall, GiftOutcome.bind] at hEq
  | ok x =>
    intro hEq; simp [ffiCallValidated, ffiFirewall, GiftOutcome.bind, validateOutcome] at hEq
    cases hv : validate pred (Untrusted.mk x) with
    | none => simp [hv] at hEq
    | some w =>
      simp [hv] at hEq; subst hEq
      exact ⟨validate_sound pred (Untrusted.mk x) w hv,
        by rw [validate_preserves_val pred (Untrusted.mk x) w hv]⟩

inductive Owner where
  | giftOwned | hostOwned | freed
  deriving Repr, DecidableEq

def handoffToHost : Owner → Option Owner
  | .giftOwned => some .hostOwned
  | _ => none
def reclaimFromHost : Owner → Option Owner
  | .hostOwned => some .giftOwned
  | _ => none
def freeByGift : Owner → Option Owner
  | .giftOwned => some .freed
  | _ => none
def freeByHost : Owner → Option Owner
  | .hostOwned => some .freed
  | _ => none

theorem ffi_zero_double_free :
    freeByGift Owner.freed = none ∧
    freeByHost Owner.freed = none ∧
    freeByGift Owner.hostOwned = none ∧
    freeByHost Owner.giftOwned = none := ⟨rfl, rfl, rfl, rfl⟩

inductive FfiAction where
  | handoff | reclaim | giftFree | hostFree
  deriving Repr, DecidableEq

def stepOwner (s : Owner) : FfiAction → Option Owner
  | .handoff => handoffToHost s
  | .reclaim => reclaimFromHost s
  | .giftFree => freeByGift s
  | .hostFree => freeByHost s

def runTrace : Owner → List FfiAction → Option Owner
  | s, [] => some s
  | s, a :: as =>
      match stepOwner s a with
      | some s' => runTrace s' as
      | none => none

def FfiAction.isFree : FfiAction → Bool
  | .giftFree => true
  | .hostFree => true
  | _ => false

def countFrees : List FfiAction → Nat
  | [] => 0
  | a :: as => (if a.isFree then 1 else 0) + countFrees as

theorem freed_is_absorbing (a : FfiAction) : stepOwner Owner.freed a = none := by cases a <;> rfl
theorem no_use_after_free (a : FfiAction) (rest : List FfiAction) :
    runTrace Owner.freed (a :: rest) = none := by
  simp [runTrace, freed_is_absorbing]

theorem free_action_leads_to_freed (s s' : Owner) (a : FfiAction)
    (hFree : a.isFree = true) (hStep : stepOwner s a = some s') : s' = Owner.freed := by
  cases a <;> cases s <;> simp [FfiAction.isFree, stepOwner, freeByGift, freeByHost] at hFree hStep
  all_goals exact hStep.symm

theorem ffi_trace_zero_double_free :
    ∀ (trace : List FfiAction) (s s' : Owner),
      runTrace s trace = some s' → countFrees trace ≤ 1
  | [], _, _, _ => by simp [countFrees]
  | a :: rest, s, s', hRun => by
    simp only [runTrace] at hRun
    cases hStep : stepOwner s a with
    | none => simp [hStep] at hRun
    | some sMid =>
      simp [hStep] at hRun
      cases hIsFree : a.isFree with
      | false => simp [countFrees, hIsFree]; exact ffi_trace_zero_double_free rest sMid s' hRun
      | true =>
        have hFreed := free_action_leads_to_freed s sMid a hIsFree hStep; subst hFreed
        cases rest with
        | nil => simp [countFrees, hIsFree]
        | cons b bs => rw [no_use_after_free b bs] at hRun; cases hRun

theorem handoff_reclaim_roundtrip :
    runTrace Owner.giftOwned [FfiAction.handoff, FfiAction.reclaim] = some Owner.giftOwned := rfl

theorem double_free_trace_impossible (trace : List FfiAction) (s : Owner)
    (hGe : countFrees trace ≥ 2) : runTrace s trace = none := by
  cases hRun : runTrace s trace with
  | none => rfl
  | some s' => have hLe := ffi_trace_zero_double_free trace s s' hRun; omega

def guardedFfiCall {α : Type u} {ε : Type v}
    (s : Owner) (h : HostOutcome α) : Option (Owner × GiftOutcome (Untrusted α) ε) :=
  match handoffToHost s with
  | none => none
  | some sHost =>
    match h with
    | .ok v =>
        match reclaimFromHost sHost with
        | some sGift => some (sGift, GiftOutcome.ok (Untrusted.mk v))
        | none => none
    | .hostPanic msg =>
        match freeByHost sHost with
        | some sFreed => some (sFreed, GiftOutcome.halt msg)
        | none => none

theorem guardedFfiCall_panic_quarantines {α : Type u} {ε : Type v} (msg : String) :
    guardedFfiCall (ε := ε) Owner.giftOwned (HostOutcome.hostPanic (α := α) msg) =
    some (Owner.freed, GiftOutcome.halt msg) := rfl

theorem guardedFfiCall_ok_reclaims_and_taints {α : Type u} {ε : Type v} (v : α) :
    guardedFfiCall (ε := ε) Owner.giftOwned (HostOutcome.ok v) =
    some (Owner.giftOwned, GiftOutcome.ok (Untrusted.mk v)) := rfl

theorem guardedFfiCall_rejects_non_giftOwned {α : Type u} {ε : Type v}
    (s : Owner) (h : HostOutcome α) (hNotGift : s ≠ Owner.giftOwned) :
    guardedFfiCall (ε := ε) s h = none := by
  cases s with
  | giftOwned => exact absurd rfl hNotGift
  | _ => rfl

theorem guardedFfiCall_panic_blocks_subsequent_call {α : Type u} {ε : Type v}
    (msg : String) (s' : Owner) (out : GiftOutcome (Untrusted α) ε) (h₂ : HostOutcome α)
    (hPanic : guardedFfiCall (ε := ε) Owner.giftOwned (HostOutcome.hostPanic msg) =
      some (s', out)) :
    guardedFfiCall (ε := ε) s' h₂ = none := by
  rw [guardedFfiCall_panic_quarantines] at hPanic
  injection hPanic with hPair; injection hPair with hOwner _; subst hOwner
  exact guardedFfiCall_rejects_non_giftOwned Owner.freed h₂ (by intro hEq; cases hEq)

theorem guardedFfiCall_post_state_invariant {α : Type u} {ε : Type v}
    (s s' : Owner) (h : HostOutcome α) (out : GiftOutcome (Untrusted α) ε)
    (hCall : guardedFfiCall (ε := ε) s h = some (s', out)) :
    s = Owner.giftOwned ∧
    ((out.isHalt = true ∧ s' = Owner.freed) ∨
     (out.isOk = true ∧ s' = Owner.giftOwned)) := by
  cases s with
  | giftOwned =>
    cases h with
    | ok _ =>
      rw [guardedFfiCall_ok_reclaims_and_taints] at hCall
      injection hCall with hPair; injection hPair with hOwner hOut; subst hOwner; subst hOut
      exact ⟨rfl, .inr ⟨rfl, rfl⟩⟩
    | hostPanic _ =>
      rw [guardedFfiCall_panic_quarantines] at hCall
      injection hCall with hPair; injection hPair with hOwner hOut; subst hOwner; subst hOut
      exact ⟨rfl, .inl ⟨rfl, rfl⟩⟩
  | _ => simp [guardedFfiCall, handoffToHost] at hCall

inductive Zone where
  | zoneA | zoneB | zoneC
  deriving Repr, DecidableEq

def ffiAllowedInZone : Zone → Bool
  | .zoneA => false
  | .zoneB => false
  | .zoneC => true

theorem zone_ab_zero_ffi_contamination (z : Zone) :
    ffiAllowedInZone z = true ↔ z = Zone.zoneC := by cases z <;> decide

end Gift20ZoneCFfi
