-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-
  Gift29_EscrowCrdtZeroCoordSafety.lean
  ==============================================================================
  Pure Lean 4.36.0 (no Mathlib) Machine-Checked Formalization:
    Escrow Reservations & PN-Counter CRDT Coordination-Free Non-Negative
    Invariant Safety (Balegas et al. Indigo / Shapiro et al. CRDTs).

  Contents:
    1. Core List Indexing, Update, and Summation Lemmas
    2. Escrow Bounded Counter across N Replicas (`EscrowState`)
       - Local invariant `∀ i, spent[i] ≤ rights[i]`
       - Coordination-free `localSpend`, `localDeposit`, `transferRight`
       - `escrow_local_spend_preserves_nonneg` (Zero-Coordination Safety)
       - `escrow_transfer_preserves_total_rights`
       - Multi-step trace safety `escrow_trace_zero_coord_safety`
    3. G-Counter & PN-Counter CRDTs (`GCounter`, `PNCounter`)
       - Join-semilattice laws: `gcounter_merge_comm`, `gcounter_merge_assoc`,
         `gcounter_merge_idem` (Strong Eventual Consistency / SEC)
       - Partial order, LUB property, and PN-Counter semilattice laws
    4. Escrow + CRDT Unifying Safety Theorem
       - `escrow_crdt_merge_preserves_nonneg`: asynchronous CRDT merges of
         locally bounded spend counters preserve global non-negativity
    5. Axiom Audit (`#print axioms`)
  ==============================================================================
-/

namespace Gift29.EscrowCrdtZeroCoordSafety

/-! ## Section 1: List Helpers & Summation Arithmetic -/

/-- Total sum of a list of natural numbers. -/
def listSum : List Nat → Nat
  | [] => 0
  | x :: xs => x + listSum xs

/-- Total 0-padded indexing into a list of natural numbers. -/
def getAt : List Nat → Nat → Nat
  | [], _ => 0
  | x :: _, 0 => x
  | _ :: xs, i + 1 => getAt xs i

/-- Length-preserving functional update at index `i`. -/
def setAt : List Nat → Nat → Nat → List Nat
  | [], _, _ => []
  | _ :: xs, 0, v => v :: xs
  | x :: xs, i + 1, v => x :: setAt xs i v

@[simp] theorem listSum_nil : listSum [] = 0 := rfl
@[simp] theorem listSum_cons (x : Nat) (xs : List Nat) :
    listSum (x :: xs) = x + listSum xs := rfl

@[simp] theorem getAt_nil (i : Nat) : getAt [] i = 0 := rfl
@[simp] theorem getAt_cons_zero (x : Nat) (xs : List Nat) :
    getAt (x :: xs) 0 = x := rfl
@[simp] theorem getAt_cons_succ (x : Nat) (xs : List Nat) (i : Nat) :
    getAt (x :: xs) (i + 1) = getAt xs i := rfl

@[simp] theorem setAt_nil (i v : Nat) : setAt [] i v = [] := rfl
@[simp] theorem setAt_cons_zero (x : Nat) (xs : List Nat) (v : Nat) :
    setAt (x :: xs) 0 v = v :: xs := rfl
@[simp] theorem setAt_cons_succ (x : Nat) (xs : List Nat) (i v : Nat) :
    setAt (x :: xs) (i + 1) v = x :: setAt xs i v := rfl

theorem setAt_length (xs : List Nat) (i v : Nat) :
    (setAt xs i v).length = xs.length := by
  induction xs generalizing i with
  | nil => simp
  | cons x xs ih =>
    cases i with
    | zero => simp
    | succ k => simp [ih]

theorem getAt_out_of_bounds (xs : List Nat) (i : Nat) (h : xs.length ≤ i) :
    getAt xs i = 0 := by
  induction xs generalizing i with
  | nil => simp
  | cons x xs ih =>
    cases i with
    | zero => simp at h
    | succ k =>
      simp only [List.length_cons] at h
      exact ih k (Nat.le_of_succ_le_succ h)

theorem getAt_setAt_eq (xs : List Nat) (i v : Nat) (h : i < xs.length) :
    getAt (setAt xs i v) i = v := by
  induction xs generalizing i with
  | nil => simp at h
  | cons x xs ih =>
    cases i with
    | zero => simp
    | succ k =>
      simp only [List.length_cons] at h
      exact ih k (Nat.lt_of_succ_lt_succ h)

theorem getAt_setAt_ne (xs : List Nat) (i j v : Nat) (hne : i ≠ j) :
    getAt (setAt xs i v) j = getAt xs j := by
  induction xs generalizing i j with
  | nil => simp
  | cons x xs ih =>
    cases i with
    | zero =>
      cases j with
      | zero => exact absurd rfl hne
      | succ k => simp
    | succ m =>
      cases j with
      | zero => simp
      | succ k =>
        simp only [setAt_cons_succ, getAt_cons_succ]
        exact ih m k (fun h => hne (congrArg Nat.succ h))

theorem listSum_setAt_add (xs : List Nat) (i amt : Nat) (h : i < xs.length) :
    listSum (setAt xs i (getAt xs i + amt)) = listSum xs + amt := by
  induction xs generalizing i with
  | nil => simp at h
  | cons x xs ih =>
    cases i with
    | zero =>
      simp only [setAt_cons_zero, getAt_cons_zero, listSum_cons]
      omega
    | succ k =>
      simp only [List.length_cons] at h
      simp only [setAt_cons_succ, getAt_cons_succ, listSum_cons]
      have hk := ih k (Nat.lt_of_succ_lt_succ h)
      omega

theorem listSum_setAt_sub (xs : List Nat) (i amt : Nat)
    (h : i < xs.length) (hle : amt ≤ getAt xs i) :
    listSum (setAt xs i (getAt xs i - amt)) + amt = listSum xs := by
  induction xs generalizing i with
  | nil => simp at h
  | cons x xs ih =>
    cases i with
    | zero =>
      simp only [setAt_cons_zero, getAt_cons_zero, listSum_cons] at hle ⊢
      omega
    | succ k =>
      simp only [List.length_cons] at h
      simp only [setAt_cons_succ, getAt_cons_succ, listSum_cons] at hle ⊢
      have hk := ih k (Nat.lt_of_succ_lt_succ h) hle
      omega

theorem listSum_le_of_pointwise (xs ys : List Nat)
    (hlen : xs.length = ys.length)
    (hle : ∀ i, getAt xs i ≤ getAt ys i) :
    listSum xs ≤ listSum ys := by
  induction xs generalizing ys with
  | nil =>
    cases ys with
    | nil => simp
    | cons _ _ => simp at hlen
  | cons x xs ih =>
    cases ys with
    | nil => simp at hlen
    | cons y ys =>
      simp only [List.length_cons] at hlen
      have h0 : x ≤ y := hle 0
      have htail : listSum xs ≤ listSum ys :=
        ih ys (Nat.succ.inj hlen) (fun k => hle (k + 1))
      simp only [listSum_cons]
      omega

/-! ## Section 2: Escrow Bounded Counter Model (Balegas Indigo) -/

/-- Distributed Escrow Bounded Counter state across `N = rights.length` replicas. -/
structure EscrowState where
  rights : List Nat
  spent  : List Nat
  deriving Repr, DecidableEq

/-- Number of replicas `N`. -/
def EscrowState.numReplicas (s : EscrowState) : Nat := s.rights.length

/-- Escrow rights held by replica `r`. -/
def EscrowState.rightsAt (s : EscrowState) (r : Nat) : Nat := getAt s.rights r

/-- Cumulative amount spent locally at replica `r`. -/
def EscrowState.spentAt (s : EscrowState) (r : Nat) : Nat := getAt s.spent r

/-- Local available budget at replica `r`. -/
def EscrowState.localAvail (s : EscrowState) (r : Nat) : Nat :=
  s.rightsAt r - s.spentAt r

/-- Global sum of all escrow rights across all `N` replicas. -/
def EscrowState.totalRights (s : EscrowState) : Nat := listSum s.rights

/-- Global sum of all local spends across all `N` replicas. -/
def EscrowState.totalSpent (s : EscrowState) : Nat := listSum s.spent

/-- Global balance in `Int` (non-vacuous signed balance `totalRights - totalSpent`). -/
def EscrowState.globalBalance (s : EscrowState) : Int :=
  (s.totalRights : Int) - (s.totalSpent : Int)

/-- Local Escrow Safety Invariant: matching replica arrays and `∀ i, spent[i] ≤ rights[i]`. -/
def EscrowInv (s : EscrowState) : Prop :=
  s.spent.length = s.rights.length ∧ ∀ i, getAt s.spent i ≤ getAt s.rights i

/-- Global Non-Negative Balance Invariant (both in `Nat` order and signed `Int`). -/
def GlobalNonNeg (s : EscrowState) : Prop :=
  s.totalSpent ≤ s.totalRights ∧ s.globalBalance ≥ 0

/-- Initial escrow state given an initial allocation of rights across `N` replicas. -/
def EscrowState.init (initialRights : List Nat) : EscrowState :=
  { rights := initialRights, spent := List.replicate initialRights.length 0 }

theorem getAt_replicate_zero (n i : Nat) : getAt (List.replicate n 0) i = 0 := by
  induction n generalizing i with
  | zero => simp
  | succ k ih =>
    cases i with
    | zero => simp [List.replicate]
    | succ m => exact ih m

theorem escrow_init_inv (initialRights : List Nat) :
    EscrowInv (EscrowState.init initialRights) := by
  constructor
  · simp [EscrowState.init]
  · intro i
    simp [EscrowState.init, getAt_replicate_zero]

/-- Fundamental Bridge Theorem: local per-replica bounds imply global non-negativity. -/
theorem escrow_inv_implies_global_nonneg (s : EscrowState) (h : EscrowInv s) :
    GlobalNonNeg s := by
  rcases h with ⟨hlen, hpt⟩
  have hle : s.totalSpent ≤ s.totalRights :=
    listSum_le_of_pointwise s.spent s.rights hlen hpt
  refine ⟨hle, ?_⟩
  unfold EscrowState.globalBalance
  omega

/--
  Coordination-free local decrement at replica `r` by `amt`.
  Replica `r` ONLY inspects its own local `spent[r]` and `rights[r]`:
  allowed iff `r < N` and `spent[r] + amt ≤ rights[r]`.
  Zero distributed locks and zero consensus round-trips!
-/
def localSpend (s : EscrowState) (r : Nat) (amt : Nat) : Option EscrowState :=
  if r < s.rights.length ∧ getAt s.spent r + amt ≤ getAt s.rights r then
    some { rights := s.rights, spent := setAt s.spent r (getAt s.spent r + amt) }
  else
    none

/--
  Coordination-free local increment (deposit) at replica `r` by `amt`.
  Always safe locally when `r < N`; adds `amt` to replica `r`'s escrow rights.
-/
def localDeposit (s : EscrowState) (r : Nat) (amt : Nat) : Option EscrowState :=
  if r < s.rights.length then
    some { rights := setAt s.rights r (getAt s.rights r + amt), spent := s.spent }
  else
    none

/--
  Escrow right transfer of `amt` from replica `r₁` to replica `r₂`.
  Allowed iff `r₁` has at least `amt` unspent local rights:
  `spent[r₁] + amt ≤ rights[r₁]`.
  Works uniformly for both `r₁ ≠ r₂` and `r₁ = r₂` (no-op).
-/
def transferRight (s : EscrowState) (r₁ r₂ : Nat) (amt : Nat) : Option EscrowState :=
  if r₁ < s.rights.length ∧ r₂ < s.rights.length ∧
      getAt s.spent r₁ + amt ≤ getAt s.rights r₁ then
    let rights1 := setAt s.rights r₁ (getAt s.rights r₁ - amt)
    let rights2 := setAt rights1 r₂ (getAt rights1 r₂ + amt)
    some { rights := rights2, spent := s.spent }
  else
    none

/--
  **Escrow Zero-Coordination Safety Theorem (`escrow_local_spend_preserves_nonneg`)**:
  If a state satisfies `EscrowInv` and replica `r` executes `localSpend r amt`
  using only its local guard `spent[r] + amt ≤ rights[r]`, then the resulting
  state preserves `EscrowInv` AND guarantees global balance `totalRights - totalSpent ≥ 0`
  (with exact accounting `totalRights' = totalRights` and `totalSpent' = totalSpent + amt`)
  without any distributed lock or consensus round-trip.
-/
theorem escrow_local_spend_preserves_nonneg
    (s s' : EscrowState) (r amt : Nat)
    (hinv : EscrowInv s)
    (hstep : localSpend s r amt = some s') :
    EscrowInv s' ∧
    GlobalNonNeg s' ∧
    s'.totalRights = s.totalRights ∧
    s'.totalSpent = s.totalSpent + amt := by
  unfold localSpend at hstep
  split at hstep
  · rename_i hcond
    injection hstep with hs'
    subst hs'
    rcases hinv with ⟨hlen, hpt⟩
    rcases hcond with ⟨hr, hguard⟩
    have hinv' : EscrowInv { rights := s.rights, spent := setAt s.spent r (getAt s.spent r + amt) } := by
      constructor
      · simp [setAt_length, hlen]
      · intro i
        dsimp only
        by_cases hi : r = i
        · subst hi
          have hr_spent : r < s.spent.length := by omega
          rw [getAt_setAt_eq s.spent r _ hr_spent]
          exact hguard
        · rw [getAt_setAt_ne s.spent r i _ hi]
          exact hpt i
    have hnn' := escrow_inv_implies_global_nonneg _ hinv'
    have hspent : listSum (setAt s.spent r (getAt s.spent r + amt)) = listSum s.spent + amt :=
      listSum_setAt_add s.spent r amt (by omega)
    exact ⟨hinv', hnn', rfl, hspent⟩
  · cases hstep

/-- Local deposit preserves `EscrowInv` and `GlobalNonNeg`, increasing `totalRights` by `amt`. -/
theorem escrow_local_deposit_preserves_nonneg
    (s s' : EscrowState) (r amt : Nat)
    (hinv : EscrowInv s)
    (hstep : localDeposit s r amt = some s') :
    EscrowInv s' ∧
    GlobalNonNeg s' ∧
    s'.totalRights = s.totalRights + amt ∧
    s'.totalSpent = s.totalSpent := by
  unfold localDeposit at hstep
  split at hstep
  · rename_i hr
    injection hstep with hs'
    subst hs'
    rcases hinv with ⟨hlen, hpt⟩
    have hinv' : EscrowInv { rights := setAt s.rights r (getAt s.rights r + amt), spent := s.spent } := by
      constructor
      · simp [setAt_length, hlen]
      · intro i
        dsimp only
        by_cases hi : r = i
        · subst hi
          rw [getAt_setAt_eq s.rights r _ hr]
          have h0 := hpt r
          omega
        · rw [getAt_setAt_ne s.rights r i _ hi]
          exact hpt i
    have hnn' := escrow_inv_implies_global_nonneg _ hinv'
    have hrights : listSum (setAt s.rights r (getAt s.rights r + amt)) = listSum s.rights + amt :=
      listSum_setAt_add s.rights r amt hr
    exact ⟨hinv', hnn', hrights, rfl⟩
  · cases hstep

/--
  **Escrow Right-Transfer Conservation & Safety Theorem (`escrow_transfer_preserves_total_rights`)**:
  Transferring `amt` escrow rights from replica `r₁` to replica `r₂` preserves
  `totalRights` exactly, preserves `totalSpent`, maintains `∀ i, spent[i] ≤ rights[i]`,
  and therefore preserves global non-negativity `GlobalNonNeg`.
-/
theorem escrow_transfer_preserves_total_rights
    (s s' : EscrowState) (r₁ r₂ amt : Nat)
    (hinv : EscrowInv s)
    (hstep : transferRight s r₁ r₂ amt = some s') :
    s'.totalRights = s.totalRights ∧
    s'.totalSpent = s.totalSpent ∧
    EscrowInv s' ∧
    GlobalNonNeg s' := by
  unfold transferRight at hstep
  split at hstep
  · rename_i hcond
    injection hstep with hs'
    subst hs'
    rcases hinv with ⟨hlen, hpt⟩
    rcases hcond with ⟨hr1, hr2, hguard⟩
    let rights1 := setAt s.rights r₁ (getAt s.rights r₁ - amt)
    let rights2 := setAt rights1 r₂ (getAt rights1 r₂ + amt)
    have hlen1 : rights1.length = s.rights.length := setAt_length s.rights r₁ _
    have hlen2 : rights2.length = s.rights.length := by
      change (setAt rights1 r₂ (getAt rights1 r₂ + amt)).length = s.rights.length
      rw [setAt_length, hlen1]
    have hsum1 : listSum rights1 + amt = listSum s.rights :=
      listSum_setAt_sub s.rights r₁ amt hr1 (by omega)
    have hsum2 : listSum rights2 = listSum rights1 + amt :=
      listSum_setAt_add rights1 r₂ amt (by omega)
    have htotal : listSum rights2 = listSum s.rights := by omega
    have hinv' : EscrowInv { rights := rights2, spent := s.spent } := by
      constructor
      · simp [hlen2, hlen]
      · intro i
        dsimp only
        by_cases hi2 : r₂ = i
        · subst hi2
          have hr2' : r₂ < rights1.length := by omega
          change getAt s.spent r₂ ≤ getAt (setAt rights1 r₂ (getAt rights1 r₂ + amt)) r₂
          rw [getAt_setAt_eq rights1 r₂ _ hr2']
          by_cases h12 : r₁ = r₂
          · subst h12
            change getAt s.spent r₁ ≤ getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) r₁ + amt
            rw [getAt_setAt_eq s.rights r₁ _ hr1]
            have h0 := hpt r₁
            omega
          · change getAt s.spent r₂ ≤ getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) r₂ + amt
            rw [getAt_setAt_ne s.rights r₁ r₂ _ h12]
            have h0 := hpt r₂
            omega
        · change getAt s.spent i ≤ getAt (setAt rights1 r₂ (getAt rights1 r₂ + amt)) i
          rw [getAt_setAt_ne rights1 r₂ i _ hi2]
          by_cases hi1 : r₁ = i
          · subst hi1
            change getAt s.spent r₁ ≤ getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) r₁
            rw [getAt_setAt_eq s.rights r₁ _ hr1]
            omega
          · change getAt s.spent i ≤ getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) i
            rw [getAt_setAt_ne s.rights r₁ i _ hi1]
            exact hpt i
    have hnn' := escrow_inv_implies_global_nonneg _ hinv'
    exact ⟨htotal, rfl, hinv', hnn'⟩
  · cases hstep

/-- Operations in an asynchronous multi-replica Escrow execution trace. -/
inductive EscrowOp where
  | spend    (r amt : Nat)
  | deposit  (r amt : Nat)
  | transfer (r₁ r₂ amt : Nat)
  deriving Repr, DecidableEq

/-- Execute a single escrow operation. -/
def stepEscrow (s : EscrowState) : EscrowOp → Option EscrowState
  | .spend r amt => localSpend s r amt
  | .deposit r amt => localDeposit s r amt
  | .transfer r₁ r₂ amt => transferRight s r₁ r₂ amt

/-- Execute an arbitrary sequence of interleaved operations across replicas. -/
def execTrace (s : EscrowState) : List EscrowOp → Option EscrowState
  | [] => some s
  | op :: ops =>
    match stepEscrow s op with
    | none => none
    | some s1 => execTrace s1 ops

/-- Single-step invariant preservation across all escrow operations. -/
theorem stepEscrow_preserves_inv (s s' : EscrowState) (op : EscrowOp)
    (hinv : EscrowInv s) (hstep : stepEscrow s op = some s') :
    EscrowInv s' := by
  cases op with
  | spend r amt =>
    exact (escrow_local_spend_preserves_nonneg s s' r amt hinv hstep).1
  | deposit r amt =>
    exact (escrow_local_deposit_preserves_nonneg s s' r amt hinv hstep).1
  | transfer r₁ r₂ amt =>
    exact (escrow_transfer_preserves_total_rights s s' r₁ r₂ amt hinv hstep).2.2.1

/--
  **Multi-Step Zero-Coordination Trace Safety Theorem**:
  Starting from any valid `EscrowState` (such as `EscrowState.init`), ANY
  arbitrary interleaved sequence of local spends, local deposits, and right
  transfers across all `N` replicas preserves `EscrowInv` and `GlobalNonNeg`.
-/
theorem escrow_trace_zero_coord_safety
    (s s' : EscrowState) (ops : List EscrowOp)
    (hinv : EscrowInv s)
    (hexec : execTrace s ops = some s') :
    EscrowInv s' ∧ GlobalNonNeg s' := by
  induction ops generalizing s with
  | nil =>
    simp only [execTrace] at hexec
    injection hexec with hs'
    subst hs'
    exact ⟨hinv, escrow_inv_implies_global_nonneg s hinv⟩
  | cons op rest ih =>
    simp only [execTrace] at hexec
    cases hstep : stepEscrow s op with
    | none => simp [hstep] at hexec
    | some s1 =>
      simp only [hstep] at hexec
      have hinv1 := stepEscrow_preserves_inv s s1 op hinv hstep
      exact ih s1 hinv1 hexec

/-! ## Section 3: G-Counter & PN-Counter CRDTs (Shapiro et al.) -/

/-- Grow-Only Counter CRDT mapping replica ID `Nat` to its monotonic local count. -/
abbrev GCounter := Nat → Nat

/-- Initial all-zero G-Counter. -/
def GCounter.zero : GCounter := fun _ => 0

/-- Local increment at replica `r` by `amt`. -/
def GCounter.inc (c : GCounter) (r : Nat) (amt : Nat) : GCounter :=
  fun i => if i = r then c i + amt else c i

/-- Pointwise maximum join (merge) for G-Counters. -/
def GCounter.merge (a b : GCounter) : GCounter :=
  fun i => max (a i) (b i)

/-- Pointwise partial order on G-Counters. -/
def GCounter.le (a b : GCounter) : Prop :=
  ∀ i, a i ≤ b i

/-- Sum of a G-Counter across replicas `0, 1, ..., n - 1`. -/
def GCounter.value : Nat → GCounter → Nat
  | 0, _ => 0
  | n + 1, c => GCounter.value n c + c n

/-- **G-Counter Merge Commutativity**: `merge a b = merge b a`. -/
theorem gcounter_merge_comm (a b : GCounter) :
    GCounter.merge a b = GCounter.merge b a := by
  funext i
  exact Nat.max_comm (a i) (b i)

/-- **G-Counter Merge Associativity**: `merge (merge a b) c = merge a (merge b c)`. -/
theorem gcounter_merge_assoc (a b c : GCounter) :
    GCounter.merge (GCounter.merge a b) c = GCounter.merge a (GCounter.merge b c) := by
  funext i
  exact Nat.max_assoc (a i) (b i) (c i)

/-- **G-Counter Merge Idempotence**: `merge a a = a`. -/
theorem gcounter_merge_idem (a : GCounter) :
    GCounter.merge a a = a := by
  funext i
  exact Nat.max_self (a i)

/-- `GCounter.le` is reflexive. -/
theorem gcounter_le_refl (a : GCounter) : GCounter.le a a :=
  fun i => Nat.le_refl (a i)

/-- `GCounter.le` is transitive. -/
theorem gcounter_le_trans {a b c : GCounter}
    (hab : GCounter.le a b) (hbc : GCounter.le b c) : GCounter.le a c :=
  fun i => Nat.le_trans (hab i) (hbc i)

/-- `GCounter.le` is antisymmetric. -/
theorem gcounter_le_antisymm {a b : GCounter}
    (hab : GCounter.le a b) (hba : GCounter.le b a) : a = b := by
  funext i
  exact Nat.le_antisymm (hab i) (hba i)

/-- `GCounter.merge` is the exact Least Upper Bound (join) for `GCounter.le`. -/
theorem gcounter_merge_is_lub (a b : GCounter) :
    GCounter.le a (GCounter.merge a b) ∧
    GCounter.le b (GCounter.merge a b) ∧
    (∀ u, GCounter.le a u → GCounter.le b u → GCounter.le (GCounter.merge a b) u) := by
  refine ⟨?_, ?_, ?_⟩
  · intro i; exact Nat.le_max_left (a i) (b i)
  · intro i; exact Nat.le_max_right (a i) (b i)
  · intro u hau hbu i
    exact Nat.max_le.mpr ⟨hau i, hbu i⟩

/-- Local increment is inflationary in the G-Counter lattice. -/
theorem gcounter_inc_inflationary (c : GCounter) (r amt : Nat) :
    GCounter.le c (GCounter.inc c r amt) := by
  intro i
  unfold GCounter.inc
  split <;> omega

/-- G-Counter `value` is monotone with respect to `GCounter.le`. -/
theorem gcounter_value_mono (n : Nat) {a b : GCounter} (hle : GCounter.le a b) :
    GCounter.value n a ≤ GCounter.value n b := by
  induction n with
  | zero => simp [GCounter.value]
  | succ k ih =>
    simp only [GCounter.value]
    have hk := hle k
    omega

/-- Positive-Negative Counter CRDT (pair of G-Counters `pos` and `neg`). -/
structure PNCounter where
  pos : GCounter
  neg : GCounter

/-- Initial all-zero PN-Counter. -/
def PNCounter.zero : PNCounter :=
  { pos := GCounter.zero, neg := GCounter.zero }

/-- Local increment at replica `r` by `amt`. -/
def PNCounter.inc (pn : PNCounter) (r amt : Nat) : PNCounter :=
  { pos := GCounter.inc pn.pos r amt, neg := pn.neg }

/-- Local decrement at replica `r` by `amt`. -/
def PNCounter.dec (pn : PNCounter) (r amt : Nat) : PNCounter :=
  { pos := pn.pos, neg := GCounter.inc pn.neg r amt }

/-- Componentwise join (merge) for PN-Counters. -/
def PNCounter.merge (a b : PNCounter) : PNCounter :=
  { pos := GCounter.merge a.pos b.pos, neg := GCounter.merge a.neg b.neg }

/-- Signed global value of a PN-Counter across `n` replicas. -/
def PNCounter.value (n : Nat) (pn : PNCounter) : Int :=
  (GCounter.value n pn.pos : Int) - (GCounter.value n pn.neg : Int)

/-- **PN-Counter Merge Commutativity** (SEC). -/
theorem pncounter_merge_comm (a b : PNCounter) :
    PNCounter.merge a b = PNCounter.merge b a := by
  unfold PNCounter.merge
  rw [gcounter_merge_comm a.pos b.pos, gcounter_merge_comm a.neg b.neg]

/-- **PN-Counter Merge Associativity** (SEC). -/
theorem pncounter_merge_assoc (a b c : PNCounter) :
    PNCounter.merge (PNCounter.merge a b) c = PNCounter.merge a (PNCounter.merge b c) := by
  unfold PNCounter.merge
  rw [gcounter_merge_assoc a.pos b.pos c.pos, gcounter_merge_assoc a.neg b.neg c.neg]

/-- **PN-Counter Merge Idempotence** (SEC). -/
theorem pncounter_merge_idem (a : PNCounter) :
    PNCounter.merge a a = a := by
  cases a with
  | mk p n =>
    unfold PNCounter.merge
    rw [gcounter_merge_idem p, gcounter_merge_idem n]

/-! ## Section 4: Unifying Bridge — Escrow-Bounded CRDT Merge Safety -/

/--
  **Escrow-Bounded CRDT Merge Non-Negativity Theorem (`escrow_crdt_merge_preserves_nonneg`)**:
  Suppose every replica `i < N` holds an escrow right bound `rights i`, and two
  divergent CRDT views `spentA`, `spentB : GCounter` each satisfy the local escrow
  bound (`∀ i, spentA i ≤ rights i` and `∀ i, spentB i ≤ rights i`).
  Then their asynchronous CRDT merge `GCounter.merge spentA spentB`:
    1. Still satisfies the per-replica escrow bound `∀ i, merge spentA spentB i ≤ rights i`, AND
    2. Guarantees global non-negativity `(GCounter.value N rights : Int) - (GCounter.value N (GCounter.merge spentA spentB) : Int) ≥ 0`.
  Thus, combining Balegas Indigo Escrow Reservations with Shapiro G-Counter/PN-Counter
  CRDT merges yields Strong Eventual Consistency (SEC) AND global non-negativity
  with zero distributed coordination!
-/
theorem escrow_crdt_merge_preserves_nonneg
    (N : Nat) (rights spentA spentB : GCounter)
    (hA : GCounter.le spentA rights)
    (hB : GCounter.le spentB rights) :
    GCounter.le (GCounter.merge spentA spentB) rights ∧
    GCounter.value N (GCounter.merge spentA spentB) ≤ GCounter.value N rights ∧
    (GCounter.value N rights : Int) - (GCounter.value N (GCounter.merge spentA spentB) : Int) ≥ 0 := by
  have hle : GCounter.le (GCounter.merge spentA spentB) rights :=
    (gcounter_merge_is_lub spentA spentB).2.2 rights hA hB
  have hval : GCounter.value N (GCounter.merge spentA spentB) ≤ GCounter.value N rights :=
    gcounter_value_mono N hle
  refine ⟨hle, hval, ?_⟩
  omega

/--
  Corollary for PN-Counters: if two PN-Counter replicas `a` and `b` both have
  `a.neg ≤ a.pos` and `b.neg ≤ b.pos` pointwise (each replica only decrements
  within its own local positive escrow), then `PNCounter.merge a b` preserves
  pointwise non-negativity AND global non-negativity `PNCounter.value N (merge a b) ≥ 0`.
-/
theorem pncounter_escrow_merge_nonneg
    (N : Nat) (a b : PNCounter)
    (ha : GCounter.le a.neg a.pos)
    (hb : GCounter.le b.neg b.pos) :
    GCounter.le (PNCounter.merge a b).neg (PNCounter.merge a b).pos ∧
    PNCounter.value N (PNCounter.merge a b) ≥ 0 := by
  have hposA : GCounter.le a.pos (GCounter.merge a.pos b.pos) :=
    (gcounter_merge_is_lub a.pos b.pos).1
  have hposB : GCounter.le b.pos (GCounter.merge a.pos b.pos) :=
    (gcounter_merge_is_lub a.pos b.pos).2.1
  have hnegA : GCounter.le a.neg (GCounter.merge a.pos b.pos) :=
    gcounter_le_trans ha hposA
  have hnegB : GCounter.le b.neg (GCounter.merge a.pos b.pos) :=
    gcounter_le_trans hb hposB
  have hres := escrow_crdt_merge_preserves_nonneg N (GCounter.merge a.pos b.pos) a.neg b.neg hnegA hnegB
  exact ⟨hres.1, hres.2.2⟩

end Gift29.EscrowCrdtZeroCoordSafety

/-! ## Section 5: Axiom Audit -/

#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_inv_implies_global_nonneg
#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_local_spend_preserves_nonneg
#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_local_deposit_preserves_nonneg
#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_transfer_preserves_total_rights
#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_trace_zero_coord_safety
#print axioms Gift29.EscrowCrdtZeroCoordSafety.gcounter_merge_comm
#print axioms Gift29.EscrowCrdtZeroCoordSafety.gcounter_merge_assoc
#print axioms Gift29.EscrowCrdtZeroCoordSafety.gcounter_merge_idem
#print axioms Gift29.EscrowCrdtZeroCoordSafety.gcounter_merge_is_lub
#print axioms Gift29.EscrowCrdtZeroCoordSafety.pncounter_merge_comm
#print axioms Gift29.EscrowCrdtZeroCoordSafety.pncounter_merge_assoc
#print axioms Gift29.EscrowCrdtZeroCoordSafety.pncounter_merge_idem
#print axioms Gift29.EscrowCrdtZeroCoordSafety.escrow_crdt_merge_preserves_nonneg
#print axioms Gift29.EscrowCrdtZeroCoordSafety.pncounter_escrow_merge_nonneg
