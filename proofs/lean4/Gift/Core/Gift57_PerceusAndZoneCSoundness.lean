-- SPDX-License-Identifier: MPL-2.0
-- @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-! Gift57: Perceus `rc == 1` In-Place Reuse Observation Equivalence & Zone C `Untrusted<T>` Boundary Non-Contamination. -/

namespace Gift57

/-! ### Part I: Perceus `refcount == 1` In-Place Reuse — Observation Equivalence -/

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

def readVal (h : Heap) (a : Addr) : Option Val := (h a).map Cell.payload
def observe (env : Env) (h : Heap) (v : Var) : Option Val := readVal h (env v)

def ObsEquiv (e1 : Env) (h1 : Heap) (e2 : Env) (h2 : Heap) : Prop :=
  ∀ v : Var, observe e1 h1 v = observe e2 h2 v

def RefCountSound (env : Env) (h : Heap) : Prop :=
  ∀ x y : Var, ∀ c : Cell, h (env x) = some c → c.rc = 1 → y ≠ x → env y ≠ env x

def IsFresh (env : Env) (h : Heap) (aFresh : Addr) : Prop :=
  (∀ v : Var, env v ≠ aFresh) ∧ h aFresh = none

def dropOldCell (h : Heap) (a : Addr) : Heap :=
  match h a with
  | none => h
  | some c =>
    if c.rc ≤ 1 then updateHeap h a none
    else updateHeap h a (some { c with rc := c.rc - 1 })

def evalPureUpdate (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr) :
    Env × Heap × Nat :=
  (updateEnv env x aFresh,
   updateHeap (dropOldCell h (env x)) aFresh (some { payload := newVal, rc := 1 }), 1)

def evalPerceusUpdate (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr) :
    Env × Heap × Nat :=
  match h (env x) with
  | some c =>
    if c.rc = 1 then
      (env, updateHeap h (env x) (some { payload := newVal, rc := 1 }), 0)
    else evalPureUpdate env h x newVal aFresh
  | none => evalPureUpdate env h x newVal aFresh

theorem dropOldCell_other (h : Heap) (a b : Addr) (hne : b ≠ a) :
    dropOldCell h a b = h b := by
  unfold dropOldCell
  cases h a with
  | none => rfl
  | some c => by_cases hle : c.rc ≤ 1 <;> simp [hle, updateHeap, hne]

/-- Under `RefCountSound` and `rc = 1`, Perceus in-place reuse is observationally equivalent to pure allocation. -/
theorem perceus_reuse_obs_equiv
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h) (hCell : h (env x) = some c)
    (hRc1 : c.rc = 1) (hFresh : IsFresh env h aFresh) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    let (eV, hV, _) := evalPureUpdate    env h x newVal aFresh
    ObsEquiv eP hP eV hV := by
  simp only [evalPerceusUpdate, hCell, hRc1, ite_true, evalPureUpdate]
  intro v; unfold observe readVal
  by_cases hv : v = x
  · subst hv; simp [updateHeap, updateEnv]
  · have hNoAlias : env v ≠ env x := hSound x v c hCell hRc1 hv
    have hNotFresh : env v ≠ aFresh := hFresh.1 v
    have hDrop : dropOldCell h (env x) (env v) = h (env v) :=
      dropOldCell_other h (env x) (env v) hNoAlias
    simp [updateHeap, updateEnv, hv, hNoAlias, hNotFresh, hDrop]

/-- Perceus `rc == 1` in-place reuse performs strictly zero heap allocations. -/
theorem perceus_reuse_zero_alloc
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hCell : h (env x) = some c) (hRc1 : c.rc = 1) :
    (evalPerceusUpdate env h x newVal aFresh).2.2 = 0 := by
  simp [evalPerceusUpdate, hCell, hRc1]

/-- Perceus `rc == 1` in-place reuse preserves `RefCountSound`. -/
theorem perceus_reuse_preserves_rc_sound
    (env : Env) (h : Heap) (x : Var) (c : Cell) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h) (hCell : h (env x) = some c) (hRc1 : c.rc = 1) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    RefCountSound eP hP := by
  simp only [evalPerceusUpdate, hCell, hRc1, ite_true]
  intro u w cu hcu hrc hw
  by_cases hu : env u = env x
  · have hux : u = x := by
      by_cases hneq : u = x
      · exact hneq
      · exact False.elim (hSound x u c hCell hRc1 hneq hu)
    subst hux; exact hSound u w c hCell hRc1 hw
  · exact hSound u w cu (by simpa [updateHeap, hu] using hcu) hrc hw

/-- Full branch equivalence: for any refcount state (`rc = 1` or `rc > 1`), Perceus matches pure semantics. -/
theorem perceus_step_obs_equiv_all_rc
    (env : Env) (h : Heap) (x : Var) (newVal : Val) (aFresh : Addr)
    (hSound : RefCountSound env h) (hFresh : IsFresh env h aFresh) :
    let (eP, hP, _) := evalPerceusUpdate env h x newVal aFresh
    let (eV, hV, _) := evalPureUpdate    env h x newVal aFresh
    ObsEquiv eP hP eV hV := by
  cases hCell : h (env x) with
  | none => simp only [evalPerceusUpdate, hCell]; intro _; rfl
  | some c =>
    by_cases hRc1 : c.rc = 1
    · exact perceus_reuse_obs_equiv env h x c newVal aFresh hSound hCell hRc1 hFresh
    · simp only [evalPerceusUpdate, hCell, hRc1, ite_false]; intro _; rfl

/-! ### Part II: Zone C `Untrusted<T>` + `catch_unwind` Non-Contamination of `core_m0` -/

structure Untrusted.{u} (α : Type u) where
  raw : α
  deriving DecidableEq, Repr

inductive ZoneCOutcome (α : Type) where
  | ok (val : Untrusted α)
  | panicked (panicMsg : String)
  deriving DecidableEq, Repr

inductive BoundaryResult (β : Type) where
  | admitted (clean : β)
  | rejected (reason : String)
  deriving DecidableEq, Repr

structure BoundaryValidator (α β : Type) (Safe : β → Prop) where
  validate : α → Option β
  sound    : ∀ a b, validate a = some b → Safe b

def catchUnwindFirewall {α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (out : ZoneCOutcome α) : BoundaryResult β :=
  match out with
  | .panicked msg => .rejected ("zone_c_unwind:" ++ msg)
  | .ok untrusted =>
    match v.validate untrusted.raw with
    | none       => .rejected "zone_c_taint_validation_failed"
    | some clean => .admitted clean

def coreM0Step {S β : Type} (applySafe : S → β → S)
    (st : S) (res : BoundaryResult β) : S :=
  match res with
  | .rejected _ => st
  | .admitted b => applySafe st b

/-- Single-step non-contamination: any Zone C outcome (panic or untrusted payload) preserves `Inv`. -/
theorem zoneC_firewall_invariant_preservation {S α β : Type}
    {Inv : S → Prop} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S)
    (hSafePres : ∀ s b, Inv s → Safe b → Inv (applySafe s b))
    (st : S) (hInv : Inv st) (out : ZoneCOutcome α) :
    Inv (coreM0Step applySafe st (catchUnwindFirewall v out)) := by
  cases out with
  | panicked _ => simpa [catchUnwindFirewall, coreM0Step] using hInv
  | ok u =>
    simp only [catchUnwindFirewall]
    cases hVal : v.validate u.raw with
    | none => simpa [coreM0Step] using hInv
    | some clean =>
      simp only [coreM0Step]
      exact hSafePres st clean hInv (v.sound u.raw clean hVal)

def coreM0RunTrace {S α β : Type} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S) :
    S → List (ZoneCOutcome α) → S
  | st, [] => st
  | st, out :: rest => coreM0RunTrace v applySafe (coreM0Step applySafe st (catchUnwindFirewall v out)) rest

/-- Multi-step trace non-contamination: arbitrary sequences of Zone C calls preserve `Inv`. -/
theorem zoneC_trace_non_contamination {S α β : Type}
    {Inv : S → Prop} {Safe : β → Prop}
    (v : BoundaryValidator α β Safe) (applySafe : S → β → S)
    (hSafePres : ∀ s b, Inv s → Safe b → Inv (applySafe s b))
    (trace : List (ZoneCOutcome α)) :
    ∀ st : S, Inv st → Inv (coreM0RunTrace v applySafe st trace) := by
  induction trace with
  | nil => exact fun _ hInv => hInv
  | cons out _ ih =>
    exact fun st hInv => ih _ (zoneC_firewall_invariant_preservation v applySafe hSafePres st hInv out)

/-! ### Concrete `core_m0` Instantiation: Bounded Conservation Ledger -/

structure CoreM0Ledger where
  acctA : Nat
  acctB : Nat
  total : Nat
  deriving DecidableEq, Repr

def LedgerInv (s : CoreM0Ledger) : Prop := s.acctA + s.acctB = s.total
def SafeTransfer (amt : Nat) : Prop := amt > 0 ∧ amt ≤ 1000000

def transferValidator : BoundaryValidator Int Nat SafeTransfer where
  validate raw :=
    if raw > 0 then
      let n := raw.toNat
      if n ≤ 1000000 then some n else none
    else none
  sound raw n h := by
    by_cases hPos : raw > 0
    · simp only [hPos, ite_true] at h
      by_cases hBound : raw.toNat ≤ 1000000
      · simp only [hBound, ite_true, Option.some.injEq] at h
        subst h; refine ⟨?_, hBound⟩; omega
      · simp [hBound] at h
    · simp [hPos] at h

def applyTransfer (s : CoreM0Ledger) (amt : Nat) : CoreM0Ledger :=
  if amt ≤ s.acctA then { acctA := s.acctA - amt, acctB := s.acctB + amt, total := s.total } else s

theorem applyTransfer_preserves_inv (s : CoreM0Ledger) (amt : Nat)
    (hInv : LedgerInv s) (_hSafe : SafeTransfer amt) :
    LedgerInv (applyTransfer s amt) := by
  unfold applyTransfer LedgerInv at *
  by_cases hle : amt ≤ s.acctA
  · simp only [hle, ite_true]; omega
  · simp only [hle, ite_false]; exact hInv

/-- Concrete `core_m0` conservation ledger is unconditionally immune to Zone C panics and untrusted inputs. -/
theorem coreM0_concrete_bounded_conservation
    (trace : List (ZoneCOutcome Int)) (init : CoreM0Ledger) (hInit : LedgerInv init) :
    LedgerInv (coreM0RunTrace transferValidator applyTransfer init trace) :=
  zoneC_trace_non_contamination transferValidator applyTransfer applyTransfer_preserves_inv trace init hInit

end Gift57
