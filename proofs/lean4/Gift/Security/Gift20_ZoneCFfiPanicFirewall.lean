-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-
  Gift20_ZoneCFfiPanicFirewall.lean
  =============================================================================
  Pure Lean 4.36.0 (no Mathlib, zero sorry, zero custom axioms, zero unsafe)
  formalization of Pure Unified Gift's Zone C FFI Boundary Firewall:
    1. Host FFI Outcomes (`HostOutcome`) & Gift 4-Way Outcome Lattice (`GiftOutcome`)
    2. Mandatory Ingress Taint (`Untrusted`) & Explicit Boundary Validation (`Verified`)
    3. Deterministic Panic Containment (`ffiFirewall`)
    4. Linear FFI Ownership Handoff State Machine (`Owner`, single-step & trace-level
       zero-double-free, no use-after-free, panic quarantine)
    5. End-to-End Composed Zone C Call Pipeline & Zone Isolation Floor
-/

namespace Gift20ZoneCFfi

-- ============================================================================
-- Section 1: Host FFI Outcomes, Gift 4-Way Outcome Lattice, & Taint Wrappers
-- ============================================================================

/-- Raw outcome crossing the C / Rust ABI boundary from a Zone C host adapter. -/
inductive HostOutcome (α : Type u) where
  | ok (val : α)
  | hostPanic (msg : String)
  deriving Repr, DecidableEq

/-- Gift's 4-way Outcome Lattice separating normal values, typed domain failures,
    cooperative cancellation, and unrecoverable containment halts. -/
inductive GiftOutcome (α : Type u) (ε : Type v) where
  | ok (val : α)
  | fail (err : ε)
  | cancel
  | halt (msg : String)
  deriving Repr, DecidableEq

/-- Mandatory taint wrapper for every value crossing from Zone C into Gift.
    Prevents direct use as a verified value without passing a boundary gate. -/
structure Untrusted (α : Type u) where
  raw : α
  deriving Repr, DecidableEq

/-- Boundary-validated wrapper produced only by passing an explicit predicate gate. -/
structure Verified (α : Type u) where
  val : α
  deriving Repr, DecidableEq

/-- Predicate checking whether a `GiftOutcome` is a containment halt. -/
def GiftOutcome.isHalt {α : Type u} {ε : Type v} : GiftOutcome α ε → Bool
  | .halt _ => true
  | _       => false

/-- Predicate checking whether a `GiftOutcome` is a normal `ok` value. -/
def GiftOutcome.isOk {α : Type u} {ε : Type v} : GiftOutcome α ε → Bool
  | .ok _ => true
  | _     => false

/-- Monadic bind on Gift's 4-way Outcome Lattice: `fail`, `cancel`, and `halt`
    short-circuit without executing downstream continuations. -/
def GiftOutcome.bind {α : Type u} {β : Type w} {ε : Type v}
    (x : GiftOutcome α ε) (f : α → GiftOutcome β ε) : GiftOutcome β ε :=
  match x with
  | .ok a     => f a
  | .fail e   => .fail e
  | .cancel   => .cancel
  | .halt msg => .halt msg

/-- Severity rank in the 4-way Outcome Lattice: `ok < fail < cancel < halt`. -/
def GiftOutcome.severity {α : Type u} {ε : Type v} : GiftOutcome α ε → Nat
  | .ok _     => 0
  | .fail _   => 1
  | .cancel   => 2
  | .halt _   => 3

-- ============================================================================
-- Section 2: Zone C FFI Panic Firewall & Explicit Boundary Validator
-- ============================================================================

/-- Zone C FFI boundary firewall (`catch_unwind` + mandatory ingress tainting).
    Traps every `HostOutcome.hostPanic` into `GiftOutcome.halt` and wraps every
    normal `HostOutcome.ok v` into `Untrusted.mk v`. -/
def ffiFirewall {α : Type u} {ε : Type v} : HostOutcome α → GiftOutcome (Untrusted α) ε
  | .ok v          => .ok (Untrusted.mk v)
  | .hostPanic msg => .halt msg

/-- Explicit taint-clearing gate: promotes `Untrusted α` to `Verified α` iff
    the boundary invariant predicate `pred` holds on the raw payload. -/
def validate {α : Type u} (pred : α → Bool) (u : Untrusted α) : Option (Verified α) :=
  if pred u.raw then some (Verified.mk u.raw) else none

/-- Lifts `validate` into Gift's 4-way Outcome Lattice, turning validation
    rejection into a typed domain failure `GiftOutcome.fail err`. -/
def validateOutcome {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (u : Untrusted α) : GiftOutcome (Verified α) ε :=
  match validate pred u with
  | some v => .ok v
  | none   => .fail onReject

/-- End-to-end Zone C FFI call pipeline: firewall containment followed by
    mandatory boundary validation. -/
def ffiCallValidated {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (h : HostOutcome α) : GiftOutcome (Verified α) ε :=
  (ffiFirewall h).bind (validateOutcome pred onReject)

-- ============================================================================
-- Section 3: Core Firewall & Validation Soundness Theorems
-- ============================================================================

/-- **Theorem 1 (`ffi_panic_never_escapes`)**:
    Every `HostOutcome.hostPanic` is deterministically trapped into
    `GiftOutcome.halt`, preventing UB unwinding across the C/Rust ABI. -/
theorem ffi_panic_never_escapes {α : Type u} {ε : Type v} (msg : String) :
    ffiFirewall (ε := ε) (HostOutcome.hostPanic (α := α) msg) = GiftOutcome.halt msg := rfl

/-- Corollary: `ffiFirewall` maps any host panic to a halted outcome (`isHalt = true`)
    and never to `ok`, `fail`, or `cancel`. -/
theorem ffi_panic_is_halt {α : Type u} {ε : Type v} (msg : String) :
    (ffiFirewall (ε := ε) (HostOutcome.hostPanic (α := α) msg)).isHalt = true := rfl

/-- Corollary: `halt` is a left-absorbing element of `GiftOutcome.bind`, so a trapped
    host panic can never invoke any downstream Gift continuation. -/
theorem halt_absorbs_bind {α : Type u} {β : Type w} {ε : Type v}
    (msg : String) (f : α → GiftOutcome β ε) :
    GiftOutcome.bind (GiftOutcome.halt (α := α) (ε := ε) msg) f = GiftOutcome.halt msg := rfl

/-- Corollary: `halt` sits strictly at the top of the 4-way Outcome Lattice. -/
theorem halt_top_severity {α : Type u} {ε : Type v} (o : GiftOutcome α ε) (msg : String) :
    o.severity ≤ (GiftOutcome.halt (α := α) (ε := ε) msg).severity := by
  cases o <;> simp [GiftOutcome.severity]

/-- **Theorem 2 (`ffi_return_always_untrusted`)**:
    Every return from `ffiFirewall` is either a `GiftOutcome.ok` explicitly wrapped
    in `Untrusted.mk v` or a `GiftOutcome.halt`. In particular, no non-halting return
    can bypass `Untrusted` or directly produce `Verified`. -/
theorem ffi_return_always_untrusted {α : Type u} {ε : Type v} (h : HostOutcome α) :
    (∃ v : α, ffiFirewall (ε := ε) h = GiftOutcome.ok (Untrusted.mk v)) ∨
    (∃ msg : String, ffiFirewall (ε := ε) h = GiftOutcome.halt msg) := by
  cases h with
  | ok v =>
    exact Or.inl ⟨v, rfl⟩
  | hostPanic msg =>
    exact Or.inr ⟨msg, rfl⟩

/-- Equivalent non-halting form: if `ffiFirewall h` does not halt, it must be
    `GiftOutcome.ok (Untrusted.mk v)` for some raw `v : α`. -/
theorem ffi_non_halt_is_untrusted {α : Type u} {ε : Type v} (h : HostOutcome α)
    (hNoHalt : (ffiFirewall (ε := ε) h).isHalt = false) :
    ∃ v : α, ffiFirewall (ε := ε) h = GiftOutcome.ok (Untrusted.mk v) := by
  cases h with
  | ok v => exact ⟨v, rfl⟩
  | hostPanic msg => simp [ffiFirewall, GiftOutcome.isHalt] at hNoHalt

/-- **Theorem 3 (`validate_sound`)**:
    Every `Verified` value exiting Zone C via `validate` is guaranteed to satisfy
    the boundary invariant `pred`. -/
theorem validate_sound {α : Type u} (pred : α → Bool) (u : Untrusted α) (v : Verified α) :
    validate pred u = some v → pred v.val = true := by
  unfold validate
  cases h : pred u.raw with
  | false =>
    intro hEq
    simp at hEq
  | true =>
    intro hEq
    simp at hEq
    subst hEq
    exact h

/-- `validate` preserves the underlying payload without silent mutation. -/
theorem validate_preserves_val {α : Type u} (pred : α → Bool) (u : Untrusted α) (v : Verified α) :
    validate pred u = some v → v.val = u.raw := by
  unfold validate
  cases h : pred u.raw with
  | false =>
    intro hEq
    simp at hEq
  | true =>
    intro hEq
    simp at hEq
    subst hEq
    rfl

/-- Completeness of `validate`: whenever `pred u.raw = true`, validation succeeds. -/
theorem validate_complete {α : Type u} (pred : α → Bool) (u : Untrusted α)
    (h : pred u.raw = true) :
    validate pred u = some (Verified.mk u.raw) := by
  simp [validate, h]

/-- Rejection soundness: whenever `pred u.raw = false`, validation returns `none`. -/
theorem validate_rejects_invalid {α : Type u} (pred : α → Bool) (u : Untrusted α)
    (h : pred u.raw = false) :
    validate pred u = none := by
  simp [validate, h]

/-- End-to-end pipeline soundness: any `ok v` produced by `ffiCallValidated`
    satisfies `pred v.val = true` and originated from `HostOutcome.ok v.val`. -/
theorem ffiCallValidated_sound {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (h : HostOutcome α) (v : Verified α) :
    ffiCallValidated pred onReject h = GiftOutcome.ok v →
    pred v.val = true ∧ h = HostOutcome.ok v.val := by
  cases h with
  | hostPanic msg =>
    intro hEq
    simp [ffiCallValidated, ffiFirewall, GiftOutcome.bind] at hEq
  | ok x =>
    intro hEq
    simp [ffiCallValidated, ffiFirewall, GiftOutcome.bind, validateOutcome] at hEq
    cases hv : validate pred (Untrusted.mk x) with
    | none =>
      simp [hv] at hEq
    | some w =>
      simp [hv] at hEq
      subst hEq
      have hPred := validate_sound pred (Untrusted.mk x) w hv
      have hVal := validate_preserves_val pred (Untrusted.mk x) w hv
      exact ⟨hPred, by rw [hVal]⟩

/-- End-to-end panic containment: `ffiCallValidated` still traps every host panic
    into `GiftOutcome.halt msg` without running `validate`. -/
theorem ffiCallValidated_traps_panic {α : Type u} {ε : Type v}
    (pred : α → Bool) (onReject : ε) (msg : String) :
    ffiCallValidated pred onReject (HostOutcome.hostPanic (α := α) msg) = GiftOutcome.halt msg := rfl

-- ============================================================================
-- Section 4: Linear FFI Ownership Handoff State Machine
-- ============================================================================

/-- Exclusive linear ownership state for a heap/FFI resource crossing Zone C. -/
inductive Owner where
  | giftOwned
  | hostOwned
  | freed
  deriving Repr, DecidableEq

/-- Hand off ownership from Gift to Host (valid only when `giftOwned`). -/
def handoffToHost : Owner → Option Owner
  | .giftOwned => some .hostOwned
  | .hostOwned => none
  | .freed     => none

/-- Reclaim ownership from Host back to Gift (valid only when `hostOwned`). -/
def reclaimFromHost : Owner → Option Owner
  | .hostOwned => some .giftOwned
  | .giftOwned => none
  | .freed     => none

/-- Free a resource on the Gift side (valid only when `giftOwned`). -/
def freeByGift : Owner → Option Owner
  | .giftOwned => some .freed
  | .hostOwned => none
  | .freed     => none

/-- Free a resource on the Host side (valid only when `hostOwned`). -/
def freeByHost : Owner → Option Owner
  | .hostOwned => some .freed
  | .giftOwned => none
  | .freed     => none

/-- **Theorem 4 (`ffi_zero_double_free`)**:
    Under ownership-guarded transitions:
      1. A `freed` resource can NEVER be freed again by Gift (`freeByGift .freed = none`),
      2. A `freed` resource can NEVER be freed again by Host (`freeByHost .freed = none`),
      3. A `hostOwned` resource can NEVER be freed by Gift (`freeByGift .hostOwned = none`),
      4. A `giftOwned` resource can NEVER be freed by Host (`freeByHost .giftOwned = none`). -/
theorem ffi_zero_double_free :
    freeByGift Owner.freed = none ∧
    freeByHost Owner.freed = none ∧
    freeByGift Owner.hostOwned = none ∧
    freeByHost Owner.giftOwned = none :=
  ⟨rfl, rfl, rfl, rfl⟩

/-- Ownership actions in a multi-step FFI resource lifecycle. -/
inductive FfiAction where
  | handoff
  | reclaim
  | giftFree
  | hostFree
  deriving Repr, DecidableEq

/-- Single-step ownership transition function. -/
def stepOwner (s : Owner) : FfiAction → Option Owner
  | .handoff  => handoffToHost s
  | .reclaim  => reclaimFromHost s
  | .giftFree => freeByGift s
  | .hostFree => freeByHost s

/-- Multi-step execution of an ownership action trace. -/
def runTrace : Owner → List FfiAction → Option Owner
  | s, []      => some s
  | s, a :: as =>
    match stepOwner s a with
    | some s' => runTrace s' as
    | none    => none

/-- Predicate identifying actions that deallocate the resource. -/
def FfiAction.isFree : FfiAction → Bool
  | .giftFree => true
  | .hostFree => true
  | _         => false

/-- Count how many free actions occur in an action trace. -/
def countFrees : List FfiAction → Nat
  | []      => 0
  | a :: as => (if a.isFree then 1 else 0) + countFrees as

/-- `Owner.freed` is strictly absorbing: no ownership action can ever succeed
    once a resource has been freed (eliminating use-after-free and double-free). -/
theorem freed_is_absorbing (a : FfiAction) :
    stepOwner Owner.freed a = none := by
  cases a <;> rfl

/-- No non-empty trace can succeed starting from `Owner.freed`. -/
theorem no_use_after_free (a : FfiAction) (rest : List FfiAction) :
    runTrace Owner.freed (a :: rest) = none := by
  simp [runTrace, freed_is_absorbing]

/-- Any successful free action transitions the resource directly to `Owner.freed`. -/
theorem free_action_leads_to_freed (s s' : Owner) (a : FfiAction)
    (hFree : a.isFree = true) (hStep : stepOwner s a = some s') :
    s' = Owner.freed := by
  cases a with
  | handoff => simp [FfiAction.isFree] at hFree
  | reclaim => simp [FfiAction.isFree] at hFree
  | giftFree =>
    cases s with
    | giftOwned => simp [stepOwner, freeByGift] at hStep; exact hStep.symm
    | hostOwned => simp [stepOwner, freeByGift] at hStep
    | freed     => simp [stepOwner, freeByGift] at hStep
  | hostFree =>
    cases s with
    | giftOwned => simp [stepOwner, freeByHost] at hStep
    | hostOwned => simp [stepOwner, freeByHost] at hStep; exact hStep.symm
    | freed     => simp [stepOwner, freeByHost] at hStep

/-- **Theorem 5 (`ffi_trace_zero_double_free`)**:
    In ANY valid multi-step ownership trace starting from ANY state `s`,
    at most ONE free action (`giftFree` or `hostFree`) can ever occur. -/
theorem ffi_trace_zero_double_free :
    ∀ (trace : List FfiAction) (s s' : Owner),
      runTrace s trace = some s' → countFrees trace ≤ 1
  | [], _, _, _ => by
    simp [countFrees]
  | a :: rest, s, s', hRun => by
    simp only [runTrace] at hRun
    cases hStep : stepOwner s a with
    | none =>
      simp [hStep] at hRun
    | some sMid =>
      simp [hStep] at hRun
      cases hIsFree : a.isFree with
      | false =>
        have ih := ffi_trace_zero_double_free rest sMid s' hRun
        simp [countFrees, hIsFree]
        exact ih
      | true =>
        have hFreed := free_action_leads_to_freed s sMid a hIsFree hStep
        subst hFreed
        cases rest with
        | nil =>
          simp [countFrees, hIsFree]
        | cons b bs =>
          have hImpossible := no_use_after_free b bs
          rw [hImpossible] at hRun
          cases hRun

/-- **Theorem 6 (`handoff_reclaim_roundtrip`)**:
    Linear ownership handoff to Host followed by reclamation by Gift is an exact
    identity on `Owner.giftOwned`, preserving linear exclusivity. -/
theorem handoff_reclaim_roundtrip :
    runTrace Owner.giftOwned [FfiAction.handoff, FfiAction.reclaim] = some Owner.giftOwned := rfl

-- ============================================================================
-- Section 5: Panic Quarantine Guard & Zone Isolation Floor
-- ============================================================================

/-- Combined Zone C call with linear ownership tracking and `QuarantineGuard`:
    - Before calling Host, Gift hands off ownership (`giftOwned -> hostOwned`).
    - On `HostOutcome.ok v`, Host returns ownership (`hostOwned -> giftOwned`)
      and yields `GiftOutcome.ok (Untrusted.mk v)`.
    - On `HostOutcome.hostPanic msg`, `QuarantineGuard` closes/frees the poisoned
      host resource (`hostOwned -> freed`) and traps the panic into `GiftOutcome.halt msg`. -/
def guardedFfiCall {α : Type u} {ε : Type v}
    (s : Owner) (h : HostOutcome α) : Option (Owner × GiftOutcome (Untrusted α) ε) :=
  match handoffToHost s with
  | none => none
  | some sHost =>
    match h with
    | .ok v =>
      match reclaimFromHost sHost with
      | some sGift => some (sGift, GiftOutcome.ok (Untrusted.mk v))
      | none       => none
    | .hostPanic msg =>
      match freeByHost sHost with
      | some sFreed => some (sFreed, GiftOutcome.halt msg)
      | none        => none

/-- On host panic, `guardedFfiCall` deterministically quarantines (frees) the
    poisoned resource and traps the panic into `GiftOutcome.halt`. -/
theorem guardedFfiCall_panic_quarantines {α : Type u} {ε : Type v} (msg : String) :
    guardedFfiCall (ε := ε) Owner.giftOwned (HostOutcome.hostPanic (α := α) msg) =
    some (Owner.freed, GiftOutcome.halt msg) := rfl

/-- On normal host return, `guardedFfiCall` restores `Owner.giftOwned` and wraps
    the return value in `Untrusted.mk v`. -/
theorem guardedFfiCall_ok_reclaims_and_taints {α : Type u} {ε : Type v} (v : α) :
    guardedFfiCall (ε := ε) Owner.giftOwned (HostOutcome.ok v) =
    some (Owner.giftOwned, GiftOutcome.ok (Untrusted.mk v)) := rfl

/-- A freed or already host-owned resource cannot be handed off into `guardedFfiCall`. -/
theorem guardedFfiCall_rejects_non_giftOwned {α : Type u} {ε : Type v}
    (s : Owner) (h : HostOutcome α) (hNotGift : s ≠ Owner.giftOwned) :
    guardedFfiCall (ε := ε) s h = none := by
  cases s with
  | giftOwned => exact absurd rfl hNotGift
  | hostOwned => rfl
  | freed     => rfl

/-- Gift's 3-Zone architecture: Zone A (`core_m0`), Zone B (`dist_m2`), Zone C (`app_host`). -/
inductive Zone where
  | zoneA
  | zoneB
  | zoneC
  deriving Repr, DecidableEq

/-- Static Zone Floor gate: raw FFI and `UnsafeCap` are permitted strictly in Zone C. -/
def ffiAllowedInZone : Zone → Bool
  | .zoneA => false
  | .zoneB => false
  | .zoneC => true

/-- Zero contamination of Zone A and Zone B: raw FFI is statically forbidden outside Zone C. -/
theorem zone_ab_zero_ffi_contamination (z : Zone) :
    ffiAllowedInZone z = true ↔ z = Zone.zoneC := by
  cases z <;> decide

end Gift20ZoneCFfi

-- ============================================================================
-- Section 6: Axiom Audit (`#print axioms`)
-- ============================================================================

#print axioms Gift20ZoneCFfi.ffi_panic_never_escapes
#print axioms Gift20ZoneCFfi.ffi_panic_is_halt
#print axioms Gift20ZoneCFfi.halt_absorbs_bind
#print axioms Gift20ZoneCFfi.halt_top_severity
#print axioms Gift20ZoneCFfi.ffi_return_always_untrusted
#print axioms Gift20ZoneCFfi.ffi_non_halt_is_untrusted
#print axioms Gift20ZoneCFfi.validate_sound
#print axioms Gift20ZoneCFfi.validate_preserves_val
#print axioms Gift20ZoneCFfi.validate_complete
#print axioms Gift20ZoneCFfi.ffiCallValidated_sound
#print axioms Gift20ZoneCFfi.ffiCallValidated_traps_panic
#print axioms Gift20ZoneCFfi.ffi_zero_double_free
#print axioms Gift20ZoneCFfi.freed_is_absorbing
#print axioms Gift20ZoneCFfi.no_use_after_free
#print axioms Gift20ZoneCFfi.ffi_trace_zero_double_free
#print axioms Gift20ZoneCFfi.handoff_reclaim_roundtrip
#print axioms Gift20ZoneCFfi.guardedFfiCall_panic_quarantines
#print axioms Gift20ZoneCFfi.guardedFfiCall_ok_reclaims_and_taints
#print axioms Gift20ZoneCFfi.guardedFfiCall_rejects_non_giftOwned
#print axioms Gift20ZoneCFfi.zone_ab_zero_ffi_contamination
