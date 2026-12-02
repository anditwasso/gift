-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift29: Escrow Reservations & G/PN-Counter CRDT Coordination-Free Non-Negative Safety -/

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
@[simp] theorem listSum_cons (x : Nat) (xs : List Nat) : listSum (x :: xs) = x + listSum xs := rfl
@[simp] theorem getAt_nil (i : Nat) : getAt [] i = 0 := rfl
@[simp] theorem getAt_cons_zero (x : Nat) (xs : List Nat) : getAt (x :: xs) 0 = x := rfl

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
  | cons _ _ ih =>
    cases i with
    | zero => simp
    | succ _ => simp [ih]

theorem getAt_setAt_eq (xs : List Nat) (i v : Nat) (h : i < xs.length) :
    getAt (setAt xs i v) i = v := by
  induction xs generalizing i with
  | nil => simp at h
  | cons _ _ ih =>
    cases i with
    | zero => simp
    | succ k =>
      simp only [List.length_cons] at h
      exact ih k (Nat.lt_of_succ_lt_succ h)

theorem getAt_setAt_ne (xs : List Nat) (i j v : Nat) (hne : i ≠ j) :
    getAt (setAt xs i v) j = getAt xs j := by
  induction xs generalizing i j with
  | nil => simp
  | cons _ _ ih =>
    cases i with
    | zero =>
      cases j with
      | zero => exact absurd rfl hne
      | succ _ => simp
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
  | cons _ _ ih =>
    cases i with
    | zero =>
      simp only [setAt_cons_zero, getAt_cons_zero, listSum_cons]
      omega
    | succ k =>
      simp only [List.length_cons] at h
      simp only [setAt_cons_succ, getAt_cons_succ, listSum_cons]
      have := ih k (Nat.lt_of_succ_lt_succ h)
      omega

theorem listSum_setAt_sub (xs : List Nat) (i amt : Nat)
    (h : i < xs.length) (hle : amt ≤ getAt xs i) :
    listSum (setAt xs i (getAt xs i - amt)) + amt = listSum xs := by
  induction xs generalizing i with
  | nil => simp at h
  | cons _ _ ih =>
    cases i with
    | zero =>
      simp only [setAt_cons_zero, getAt_cons_zero, listSum_cons] at hle ⊢
      omega
    | succ k =>
      simp only [List.length_cons] at h
      simp only [setAt_cons_succ, getAt_cons_succ, listSum_cons] at hle ⊢
      have := ih k (Nat.lt_of_succ_lt_succ h) hle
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
      have htail := ih ys (Nat.succ.inj hlen) (fun k => hle (k + 1))
      simp only [listSum_cons]
      omega

/-! ## Section 2: Escrow Bounded Counter Model (Balegas Indigo) -/

/-- Distributed Escrow Bounded Counter state across `N = rights.length` replicas. -/
structure EscrowState where
  rights : List Nat
  spent  : List Nat
  deriving Repr, DecidableEq

def EscrowState.numReplicas (s : EscrowState) : Nat := s.rights.length
def EscrowState.rightsAt (s : EscrowState) (r : Nat) : Nat := getAt s.rights r
def EscrowState.spentAt (s : EscrowState) (r : Nat) : Nat := getAt s.spent r
def EscrowState.localAvail (s : EscrowState) (r : Nat) : Nat := s.rightsAt r - s.spentAt r
def EscrowState.totalRights (s : EscrowState) : Nat := listSum s.rights
def EscrowState.totalSpent (s : EscrowState) : Nat := listSum s.spent

def EscrowState.globalBalance (s : EscrowState) : Int :=
  (s.totalRights : Int) - (s.totalSpent : Int)

/-- Local Escrow Safety Invariant: matching replica arrays and `∀ i, spent[i] ≤ rights[i]`. -/
def EscrowInv (s : EscrowState) : Prop :=
  s.spent.length = s.rights.length ∧ ∀ i, getAt s.spent i ≤ getAt s.rights i

/-- Global Non-Negative Balance Invariant (both in `Nat` order and signed `Int`). -/
def GlobalNonNeg (s : EscrowState) : Prop :=
  s.totalSpent ≤ s.totalRights ∧ s.globalBalance ≥ 0

def EscrowState.init (initialRights : List Nat) : EscrowState :=
  { rights := initialRights, spent := List.replicate initialRights.length 0 }

theorem getAt_replicate_zero (n i : Nat) : getAt (List.replicate n 0) i = 0 := by
  induction n generalizing i with
  | zero => simp
  | succ _ ih =>
    cases i with
    | zero => simp [List.replicate]
    | succ m => exact ih m

theorem escrow_init_inv (initialRights : List Nat) :
    EscrowInv (EscrowState.init initialRights) :=
  ⟨by simp [EscrowState.init], fun i => by simp [EscrowState.init, getAt_replicate_zero]⟩

/-- Fundamental Bridge Theorem: local per-replica bounds imply global non-negativity. -/
theorem escrow_inv_implies_global_nonneg (s : EscrowState) (h : EscrowInv s) :
    GlobalNonNeg s := by
  have hle : s.totalSpent ≤ s.totalRights := listSum_le_of_pointwise s.spent s.rights h.1 h.2
  exact ⟨hle, by
    unfold EscrowState.globalBalance
    omega⟩

/-- Coordination-free local decrement at replica `r` by `amt`. -/
def localSpend (s : EscrowState) (r : Nat) (amt : Nat) : Option EscrowState :=
  if r < s.rights.length ∧ getAt s.spent r + amt ≤ getAt s.rights r then
    some { rights := s.rights, spent := setAt s.spent r (getAt s.spent r + amt) }
  else none

/-- Coordination-free local increment (deposit) at replica `r` by `amt`. -/
def localDeposit (s : EscrowState) (r : Nat) (amt : Nat) : Option EscrowState :=
  if r < s.rights.length then
    some { rights := setAt s.rights r (getAt s.rights r + amt), spent := s.spent }
  else none

/-- Escrow right transfer of `amt` from replica `r₁` to replica `r₂`. -/
def transferRight (s : EscrowState) (r₁ r₂ : Nat) (amt : Nat) : Option EscrowState :=
  if r₁ < s.rights.length ∧ r₂ < s.rights.length ∧
      getAt s.spent r₁ + amt ≤ getAt s.rights r₁ then
    let rights1 := setAt s.rights r₁ (getAt s.rights r₁ - amt)
    let rights2 := setAt rights1 r₂ (getAt rights1 r₂ + amt)
    some { rights := rights2, spent := s.spent }
  else none

/-- **Escrow Zero-Coordination Safety Theorem (`escrow_local_spend_preserves_nonneg`)**. -/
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
    have hinv' :
        EscrowInv { rights := s.rights, spent := setAt s.spent r (getAt s.spent r + amt) } := by
      refine ⟨by simp [setAt_length, hlen], fun i => ?_⟩
      dsimp only
      by_cases hi : r = i
      · subst hi
        rw [getAt_setAt_eq s.spent r _ (by omega)]
        exact hguard
      · rw [getAt_setAt_ne s.spent r i _ hi]
        exact hpt i
    exact ⟨hinv', escrow_inv_implies_global_nonneg _ hinv', rfl,
      listSum_setAt_add s.spent r amt (by omega)⟩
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
    have hinv' :
        EscrowInv { rights := setAt s.rights r (getAt s.rights r + amt), spent := s.spent } := by
      refine ⟨by simp [setAt_length, hlen], fun i => ?_⟩
      dsimp only
      by_cases hi : r = i
      · subst hi
        rw [getAt_setAt_eq s.rights r _ hr]
        have := hpt r
        omega
      · rw [getAt_setAt_ne s.rights r i _ hi]
        exact hpt i
    exact ⟨hinv', escrow_inv_implies_global_nonneg _ hinv',
      listSum_setAt_add s.rights r amt hr, rfl⟩
  · cases hstep

/-- **Escrow Right-Transfer Conservation & Safety Theorem**
(`escrow_transfer_preserves_total_rights`). -/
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
      refine ⟨by simp [hlen2, hlen], fun i => ?_⟩
      dsimp only
      by_cases hi2 : r₂ = i
      · subst hi2
        change getAt s.spent r₂ ≤ getAt (setAt rights1 r₂ (getAt rights1 r₂ + amt)) r₂
        rw [getAt_setAt_eq rights1 r₂ _ (by omega)]
        by_cases h12 : r₁ = r₂
        · subst h12
          change getAt s.spent r₁ ≤
            getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) r₁ + amt
          rw [getAt_setAt_eq s.rights r₁ _ hr1]
          have := hpt r₁
          omega
        · change getAt s.spent r₂ ≤ getAt (setAt s.rights r₁ (getAt s.rights r₁ - amt)) r₂ + amt
          rw [getAt_setAt_ne s.rights r₁ r₂ _ h12]
          have := hpt r₂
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
    exact ⟨htotal, rfl, hinv', escrow_inv_implies_global_nonneg _ hinv'⟩
  · cases hstep

/-- Operations in an asynchronous multi-replica Escrow execution trace. -/
inductive EscrowOp where
  | spend    (r amt : Nat)
  | deposit  (r amt : Nat)
  | transfer (r₁ r₂ amt : Nat)
  deriving Repr, DecidableEq

def stepEscrow (s : EscrowState) : EscrowOp → Option EscrowState
  | .spend r amt => localSpend s r amt
  | .deposit r amt => localDeposit s r amt
  | .transfer r₁ r₂ amt => transferRight s r₁ r₂ amt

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
  | spend r amt => exact (escrow_local_spend_preserves_nonneg s s' r amt hinv hstep).1
  | deposit r amt => exact (escrow_local_deposit_preserves_nonneg s s' r amt hinv hstep).1
  | transfer r₁ r₂ amt =>
    exact (escrow_transfer_preserves_total_rights s s' r₁ r₂ amt hinv hstep).2.2.1

/-- **Multi-Step Zero-Coordination Trace Safety Theorem**. -/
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
  | cons op _ ih =>
    simp only [execTrace] at hexec
    cases hstep : stepEscrow s op with
    | none => simp [hstep] at hexec
    | some s1 =>
      simp only [hstep] at hexec
      exact ih s1 (stepEscrow_preserves_inv s s1 op hinv hstep) hexec

/-! ## Section 3: G-Counter & PN-Counter CRDTs (Shapiro et al.) -/

abbrev GCounter := Nat → Nat
def GCounter.zero : GCounter := fun _ => 0

def GCounter.inc (c : GCounter) (r : Nat) (amt : Nat) : GCounter :=
  fun i => if i = r then c i + amt else c i

def GCounter.merge (a b : GCounter) : GCounter := fun i => max (a i) (b i)
def GCounter.le (a b : GCounter) : Prop := ∀ i, a i ≤ b i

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

theorem gcounter_le_trans {a b c : GCounter}
    (hab : GCounter.le a b) (hbc : GCounter.le b c) : GCounter.le a c :=
  fun i => Nat.le_trans (hab i) (hbc i)

/-- `GCounter.merge` is the exact Least Upper Bound (join) for `GCounter.le`. -/
theorem gcounter_merge_is_lub (a b : GCounter) :
    GCounter.le a (GCounter.merge a b) ∧
    GCounter.le b (GCounter.merge a b) ∧
    (∀ u, GCounter.le a u → GCounter.le b u → GCounter.le (GCounter.merge a b) u) :=
  ⟨fun i => Nat.le_max_left (a i) (b i),
   fun i => Nat.le_max_right (a i) (b i),
   fun _ hau hbu i => Nat.max_le.mpr ⟨hau i, hbu i⟩⟩

theorem gcounter_value_mono (n : Nat) {a b : GCounter} (hle : GCounter.le a b) :
    GCounter.value n a ≤ GCounter.value n b := by
  induction n with
  | zero => simp [GCounter.value]
  | succ k ih =>
    simp only [GCounter.value]
    have := hle k
    omega

/-- Positive-Negative Counter CRDT (pair of G-Counters `pos` and `neg`). -/
structure PNCounter where
  pos : GCounter
  neg : GCounter

def PNCounter.zero : PNCounter := { pos := GCounter.zero, neg := GCounter.zero }

def PNCounter.inc (pn : PNCounter) (r amt : Nat) : PNCounter :=
  { pos := GCounter.inc pn.pos r amt, neg := pn.neg }

def PNCounter.dec (pn : PNCounter) (r amt : Nat) : PNCounter :=
  { pos := pn.pos, neg := GCounter.inc pn.neg r amt }

def PNCounter.merge (a b : PNCounter) : PNCounter :=
  { pos := GCounter.merge a.pos b.pos, neg := GCounter.merge a.neg b.neg }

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

/-- **Escrow-Bounded CRDT Merge Non-Negativity Theorem (`escrow_crdt_merge_preserves_nonneg`)**. -/
theorem escrow_crdt_merge_preserves_nonneg
    (N : Nat) (rights spentA spentB : GCounter)
    (hA : GCounter.le spentA rights)
    (hB : GCounter.le spentB rights) :
    GCounter.le (GCounter.merge spentA spentB) rights ∧
    GCounter.value N (GCounter.merge spentA spentB) ≤ GCounter.value N rights ∧
    (GCounter.value N rights : Int) -
      (GCounter.value N (GCounter.merge spentA spentB) : Int) ≥ 0 := by
  have hle := (gcounter_merge_is_lub spentA spentB).2.2 rights hA hB
  have hval := gcounter_value_mono N hle
  exact ⟨hle, hval, by omega⟩

/-- Corollary for PN-Counters: merging two non-negative escrow PN-Counter replicas
preserves non-negativity. -/
theorem pncounter_escrow_merge_nonneg
    (N : Nat) (a b : PNCounter)
    (ha : GCounter.le a.neg a.pos)
    (hb : GCounter.le b.neg b.pos) :
    GCounter.le (PNCounter.merge a b).neg (PNCounter.merge a b).pos ∧
    PNCounter.value N (PNCounter.merge a b) ≥ 0 := by
  have hres := escrow_crdt_merge_preserves_nonneg N (GCounter.merge a.pos b.pos) a.neg b.neg
    (gcounter_le_trans ha (gcounter_merge_is_lub a.pos b.pos).1)
    (gcounter_le_trans hb (gcounter_merge_is_lub a.pos b.pos).2.1)
  exact ⟨hres.1, hres.2.2⟩

end Gift29.EscrowCrdtZeroCoordSafety
