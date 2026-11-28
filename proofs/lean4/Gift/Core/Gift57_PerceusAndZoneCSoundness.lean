-- SPDX-License-Identifier: MPL-2.0
-- @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-
  Gift57_PerceusAndZoneCSoundness.lean
  Formal Mechanization of:
    1. Perceus `refcount == 1` In-Place Reuse Observation Equivalence vs. Pure Value Semantics
    2. Zone C `Untrusted<T>` + `catch_unwind` Boundary Non-Contamination of `core_m0` Invariants


  Guarantees:
  - 0 `sorry`, 0 `admit`, 0 custom `axiom`, 0 `native_decide`
  - Pure Lean 4 Core (`Init`), Lean 4.36.0 compatible
-/


namespace Gift57


/-! ==========================================================================
    PART I: Perceus `refcount == 1` In-Place Reuse — Observation Equivalence
    ========================================================================== -/


abbrev Addr := Nat
abbrev Var  := String


structure Val where
  tag    : Nat
  field0 : Int
  field1 : Int
  deriving DecidableEq, Repr


structure Cell where
  payload : Val
  rc      : Nat
  deriving DecidableEq, Repr


abbrev Heap := Addr → Option Cell
abbrev Env  := Var → Addr


def updateHeap (h : Heap) (a : Addr) (c : Option Cell) : Heap :=
  fun x => if x = a then c else h x


def updateEnv (env : Env) (x : Var) (a : Addr) : Env :=
  fun v => if v = x then a else env v


def readVal (h : Heap) (a : Addr) : Option Val :=
  (h a).map Cell.payload


/-- Observable denotation of a configuration: value reachable from every live variable. -/
def observe (env : Env) (h : Heap) (v : Var) : Option Val :=
  readVal h (env v)


/-- Extensional observation equivalence between two `(Env, Heap)` states. -/
def ObsEquiv (e1 : Env) (h1 : Heap) (e2 : Env) (h2 : Heap) : Prop :=
  ∀ v : Var, observe e1 h1 v = observe e2 h2 v


/-- Perceus uniqueness invariant: whenever a live variable `x` points to a cell
    with `rc = 1`, no distinct live variable `y ≠ x` aliases that address. -/
def RefCountSound (env : Env) (h : Heap) : Prop :=
  ∀ x y : Var, ∀ c : Cell,
    h (env x) = some c → c.rc = 1 → y ≠ x → env y ≠ env x


/-- Fresh address predicate: unused by any variable in `env` and unallocated in `h`. -/
def IsFresh (env : Env) (h : Heap) (aFresh : Addr) : Prop :=
  (∀ v : Var, env v ≠ aFresh) ∧ h aFresh = none


/-- Pure value semantics for updating variable `x` to `newVal`:
    always allocates a fresh cell at `aFresh`, decrements/frees old cell, and rebinds `x`. -/
def dropOldCell (h : Heap) (a : Addr) : Heap :=
  match h a with
  | none => h
  | some c =>
    if c.rc ≤ 1 then updateHeap h a none
    else updateHeap h a (some { c with rc := c.rc - 1 })


def evalPureUpdate (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr) :
    Env × Heap × Nat :=
  let hDropped := dropOldCell h (env x)
  let hAlloc   := updateHeap hDropped aFresh (some { payload := newVal, rc := 1 })
  let envNext  := updateEnv env x aFresh
  (envNext, hAlloc, 1)  -- allocation count = 1


/-- Perceus in-place reuse semantics:
    when `h (env x) = some c` with `c.rc = 1`, overwrites `env x` in place (0 allocations);
    otherwise falls back to copy-on-write fresh allocation. -/
def evalPerceusUpdate (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr) :
    Env × Heap × Nat :=
  match h (env x) with
  | some c =>
    if c.rc = 1 then
      let hReused := updateHeap h (env x) (some { payload := newVal, rc := 1 })
      (env, hReused, 0) -- allocation count = 0 (in-place reuse)
    else
      evalPureUpdate env h x newVal aFresh
  | none =>
    evalPureUpdate env h x newVal aFresh


theorem dropOldCell_other (h : Heap) (a b : Addr) (hne : b ≠ a) :
    dropOldCell h a b = h b := by
  unfold dropOldCell
  cases h a with
  | none => rfl
  | some c =>
    by_cases hle : c.rc ≤ 1
    · simp [hle, updateHeap, hne]
    · simp [hle, updateHeap, hne]


/-- Main Theorem 1A: When `rc == 1` under `RefCountSound`, Perceus in-place reuse is
    observationally equivalent to pure value-semantics allocation. -/
theorem perceus_reuse_obs_equiv
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h)
    (hCell  : h (env x) = some c)
    (hRc1   : c.rc = 1)
    (hFresh : IsFresh env h aFresh) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    let (eV, hV, _) := evalPureUpdate    env h x newVal aFresh
    ObsEquiv eP hP eV hV := by
  simp only [evalPerceusUpdate, hCell, hRc1, ite_true, evalPureUpdate]
  intro v
  unfold observe readVal
  by_cases hv : v = x
  · subst hv
    simp [updateHeap, updateEnv]
  · have hNoAlias : env v ≠ env x := hSound x v c hCell hRc1 hv
    have hNotFresh : env v ≠ aFresh := hFresh.1 v
    have hDrop : dropOldCell h (env x) (env v) = h (env v) :=
      dropOldCell_other h (env x) (env v) hNoAlias
    simp [updateHeap, updateEnv, hv, hNoAlias, hNotFresh, hDrop]


/-- Theorem 1B: Perceus `rc == 1` in-place reuse performs strictly zero heap allocations. -/
theorem perceus_reuse_zero_alloc
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hCell : h (env x) = some c) (hRc1 : c.rc = 1) :
    (evalPerceusUpdate env h x newVal aFresh).2.2 = 0 := by
  simp [evalPerceusUpdate, hCell, hRc1]


/-- Theorem 1C: Perceus `rc == 1` in-place reuse preserves `RefCountSound`. -/
theorem perceus_reuse_preserves_rc_sound
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h)
    (hCell  : h (env x) = some c)
    (hRc1   : c.rc = 1) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    RefCountSound eP hP := by
  simp only [evalPerceusUpdate, hCell, hRc1, ite_true]
  intro u w cu hcu hrc hw
  by_cases hu : env u = env x
  · -- Since `env u = env x` and `c.rc = 1`, `u` must equal `x` (by uniqueness).
    have hux : u = x := by
      by_cases hneq : u = x
      · exact hneq
      · exfalso
        exact hSound x u c hCell hRc1 hneq hu
    subst hux
    exact hSound u w c hCell hRc1 hw
  · -- Address `env u` was untouched by `updateHeap` at `env x`.
    have hOrig : h (env u) = some cu := by
      simpa [updateHeap, hu] using hcu
    exact hSound u w cu hOrig hrc hw


/-- Theorem 1D (Full Branch Equivalence): For ANY reference count state (unique `rc = 1`
    or shared `rc > 1`), `evalPerceusUpdate` is observationally equivalent to `evalPureUpdate`. -/
theorem perceus_step_obs_equiv_all_rc
    (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h)
    (hFresh : IsFresh env h aFresh) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    let (eV, hV, _) := evalPureUpdate    env h x newVal aFresh
    ObsEquiv eP hP eV hV := by
  cases hCell : h (env x) with
  | none =>
    simp only [evalPerceusUpdate, hCell]
    intro v; rfl
  | some c =>
    by_cases hRc1 : c.rc = 1
    · exact perceus_reuse_obs_equiv env h x c newVal aFresh hSound hCell hRc1 hFresh
    · simp only [evalPerceusUpdate, hCell, hRc1, ite_false]
      intro v; rfl


/-! ==========================================================================
    PART II: Zone C `Untrusted<T>` + `catch_unwind` Non-Contamination of `core_m0`
    ========================================================================== -/


/-- Opaque taint wrapper for values crossing from Zone C (FFI / unsafe Rust). -/
structure Untrusted.{u} (α : Type u) where
  raw : α
  deriving DecidableEq, Repr


/-- Execution outcome of a Zone C foreign call before `catch_unwind` interception. -/
inductive ZoneCOutcome (α : Type) where
  | ok (val : Untrusted α)
  | panicked (panicMsg : String)
  deriving DecidableEq, Repr


/-- Result of the `catch_unwind` + validation firewall at the Zone C -> Zone A seam. -/
inductive BoundaryResult (β : Type) where
  | admitted (clean : β)
  | rejected (reason : String)
  deriving DecidableEq, Repr


/-- Sanitization validator bridging `Untrusted α` to a verified `core_m0` input `β`. -/
structure BoundaryValidator (α β : Type) (Safe : β → Prop) where
  validate : α → Option β
  sound    : ∀ a b, validate a = some b → Safe b


/-- Zone C boundary firewall: intercepts any unwind/panic and rejects any
    `Untrusted<T>` payload failing deterministic validation. -/
def catchUnwindFirewall {α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (out : ZoneCOutcome α) : BoundaryResult β :=
  match out with
  | .panicked msg => .rejected ("zone_c_unwind:" ++ msg)
  | .ok untrusted =>
    match v.validate untrusted.raw with
    | none       => .rejected "zone_c_taint_validation_failed"
    | some clean => .admitted clean


/-- `core_m0` state transition gated by the Zone C boundary firewall.
    On `.rejected`, performs 0-byte commit (returns `st` unchanged). -/
def coreM0Step {S β : Type} (applySafe : S → β → S)
    (st : S) (res : BoundaryResult β) : S :=
  match res with
  | .rejected _ => st
  | .admitted b => applySafe st b


/-- Theorem 2A (Panic / Unwind Isolation): Any Zone C panic leaves `core_m0`
    bit-for-bit identical and preserves every invariant `Inv`. -/
theorem zoneC_panic_non_contamination {S α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S)
    (st : S) (msg : String) :
    coreM0Step applySafe st (catchUnwindFirewall v (.panicked msg)) = st := by
  rfl


/-- Theorem 2B (Taint Rejection Isolation): Any malformed `Untrusted<T>` payload
    rejected by the validator leaves `core_m0` bit-for-bit identical. -/
theorem zoneC_invalid_taint_non_contamination {S α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S)
    (st : S) (u : Untrusted α) (hFail : v.validate u.raw = none) :
    coreM0Step applySafe st (catchUnwindFirewall v (.ok u)) = st := by
  simp [catchUnwindFirewall, hFail, coreM0Step]


/-- Main Theorem 2C (Single-Step Non-Contamination):
    For ANY Zone C outcome (adversarial payload OR unwind/panic), if `Inv st` holds
    and `applySafe` preserves `Inv` on validated inputs, `Inv` is unconditionally
    preserved across the Zone C boundary. -/
theorem zoneC_firewall_invariant_preservation {S α β : Type}
    {Inv : S → Prop} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe)
    (applySafe : S → β → S)
    (hSafePres : ∀ s b, Inv s → Safe b → Inv (applySafe s b))
    (st : S) (hInv : Inv st) (out : ZoneCOutcome α) :
    Inv (coreM0Step applySafe st (catchUnwindFirewall v out)) := by
  cases out with
  | panicked msg =>
    simpa [catchUnwindFirewall, coreM0Step] using hInv
  | ok u =>
    simp only [catchUnwindFirewall]
    cases hVal : v.validate u.raw with
    | none =>
      simpa [coreM0Step] using hInv
    | some clean =>
      simp only [coreM0Step]
      exact hSafePres st clean hInv (v.sound u.raw clean hVal)


/-- Multi-step execution of a trace of Zone C boundary calls against `core_m0`. -/
def coreM0RunTrace {S α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S) :
    S → List (ZoneCOutcome α) → S
  | st, [] => st
  | st, out :: rest =>
    let st' := coreM0Step applySafe st (catchUnwindFirewall v out)
    coreM0RunTrace v applySafe st' rest


/-- Theorem 2D (Multi-Step Trace Non-Contamination):
    An arbitrary finite sequence of Zone C calls (mixing panics, tainted inputs,
    and valid inputs) can never contaminate `core_m0` invariants. -/
theorem zoneC_trace_non_contamination {S α β : Type}
    {Inv : S → Prop} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe)
    (applySafe : S → β → S)
    (hSafePres : ∀ s b, Inv s → Safe b → Inv (applySafe s b))
    (trace : List (ZoneCOutcome α)) :
    ∀ st : S, Inv st → Inv (coreM0RunTrace v applySafe st trace) := by
  induction trace with
  | nil =>
    intro st hInv
    exact hInv
  | cons out rest ih =>
    intro st hInv
    apply ih
    exact zoneC_firewall_invariant_preservation v applySafe hSafePres st hInv out


/-! ### Concrete `core_m0` Instantiation: Bounded Conservation Ledger -/


structure CoreM0Ledger where
  acctA : Nat
  acctB : Nat
  total : Nat
  deriving DecidableEq, Repr


def LedgerInv (s : CoreM0Ledger) : Prop :=
  s.acctA + s.acctB = s.total


def SafeTransfer (amt : Nat) : Prop :=
  amt > 0 ∧ amt ≤ 1000000


def transferValidator : BoundaryValidator Int Nat SafeTransfer where
  validate raw :=
    if hPos : raw > 0 then
      let n := raw.toNat
      if hBound : n ≤ 1000000 then some n else none
    else none
  sound raw n h := by
    by_cases hPos : raw > 0
    · simp only [hPos, dite_true] at h
      by_cases hBound : raw.toNat ≤ 1000000
      · simp only [hBound, dite_true, Option.some.injEq] at h
        subst h
        refine ⟨?_, hBound⟩
        omega
      · simp [hBound] at h
    · simp [hPos] at h


def applyTransfer (s : CoreM0Ledger) (amt : Nat) : CoreM0Ledger :=
  if amt ≤ s.acctA then
    { acctA := s.acctA - amt, acctB := s.acctB + amt, total := s.total }
  else
    s


theorem applyTransfer_preserves_inv (s : CoreM0Ledger) (amt : Nat)
    (hInv : LedgerInv s) (_hSafe : SafeTransfer amt) :
    LedgerInv (applyTransfer s amt) := by
  unfold applyTransfer LedgerInv at *
  by_cases hle : amt ≤ s.acctA
  · simp only [hle, ite_true]
    omega
  · simp only [hle, ite_false]
    exact hInv


/-- Theorem 2E: Concrete `core_m0` conservation ledger is unconditionally immune
    to arbitrary Zone C panics and untrusted raw integer inputs. -/
theorem coreM0_concrete_bounded_conservation
    (trace : List (ZoneCOutcome Int)) (init : CoreM0Ledger) (hInit : LedgerInv init) :
    LedgerInv (coreM0RunTrace transferValidator applyTransfer init trace) :=
  zoneC_trace_non_contamination transferValidator applyTransfer
    applyTransfer_preserves_inv trace init hInit


end Gift57