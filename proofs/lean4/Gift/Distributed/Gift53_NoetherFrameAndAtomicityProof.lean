-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4)
-- @discipline(DistributedSystems)
-- @axis(ConcurrencyAndDistribution)

namespace Gift53_NoetherFrameAndAtomicityProof

/-! ## 1. Noether Double-Entry Conservation & Atomic Transfer Rollback (`G-15`) -/

theorem noether_symmetric_transfer_conserves
    (src dst amt : Nat) (h_bound : amt ≤ src) :
    (src - amt) + (dst + amt) = src + dst := by
  omega

structure LedgerPair where
  src : Nat
  dst : Nat
  deriving DecidableEq, Repr

def totalBalance (p : LedgerPair) : Nat :=
  p.src + p.dst

def doubleEntryTransfer (p : LedgerPair) (amt : Nat) : LedgerPair :=
  { src := p.src - amt, dst := p.dst + amt }

def atomicTransfer (p : LedgerPair) (amt : Nat) (commitOk : Bool) : LedgerPair :=
  if amt ≤ p.src then
    if commitOk then doubleEntryTransfer p amt else p
  else
    p

theorem noether_double_entry_conservation
    (p : LedgerPair) (amt : Nat) (h_bound : amt ≤ p.src) :
    totalBalance (doubleEntryTransfer p amt) = totalBalance p := by
  simp only [totalBalance, doubleEntryTransfer]
  omega

theorem atomic_transfer_rollback_preserves_state
    (p : LedgerPair) (amt : Nat) :
    atomicTransfer p amt false = p := by
  unfold atomicTransfer
  split
  · rfl
  · rfl

theorem atomic_transfer_insufficient_funds_rolls_back
    (p : LedgerPair) (amt : Nat) (commitOk : Bool) (h_insuff : p.src < amt) :
    atomicTransfer p amt commitOk = p := by
  unfold atomicTransfer
  split
  · rename_i h_bound
    omega
  · rfl

theorem atomic_transfer_always_conserves_total
    (p : LedgerPair) (amt : Nat) (commitOk : Bool) :
    totalBalance (atomicTransfer p amt commitOk) = totalBalance p := by
  unfold atomicTransfer
  split
  · rename_i h_bound
    cases commitOk
    · rfl
    · exact noether_double_entry_conservation p amt h_bound
  · rfl

/-! ## 2. Separation-Logic Frame Rule for Disjoint Entity Laws (`G-15`) -/

def disjoint {α : Type} [DecidableEq α] (a b : List α) : Prop :=
  ∀ x, x ∈ a → x ∉ b

theorem frame_preserves_disjoint_law
    {Field Val : Type} [DecidableEq Field]
    (s s' : Field → Val) (lawVars touched : List Field)
    (h_disj : disjoint lawVars touched)
    (h_frame : ∀ f, f ∉ touched → s' f = s f) :
    ∀ f, f ∈ lawVars → s' f = s f := by
  intro f hf
  apply h_frame
  exact h_disj f hf

/-! ## 3. Intra-Transition Invariant Atomicity / No-Reentrancy (`G-16`) -/

structure TransitionPhase where
  mutatingOpen : Bool
  observablePortCall : Bool
  deriving DecidableEq, Repr

def atomicTransitionSafe (p : TransitionPhase) : Bool :=
  !(p.mutatingOpen && p.observablePortCall)

theorem no_observable_port_during_open_mutation (p : TransitionPhase)
    (h_open : p.mutatingOpen = true) (h_safe : atomicTransitionSafe p = true) :
    p.observablePortCall = false := by
  cases hc : p.observablePortCall
  · rfl
  · simp [atomicTransitionSafe, h_open, hc] at h_safe

/-! ## 4. CALM Monotone Counter Confluence (`G-16`) -/

theorem calm_monotone_add_comm_assoc (s a b : Nat) :
    (s + a) + b = (s + b) + a := by
  omega

/-! ## 5. Perceus Heap-Store Model & RC = 1 In-Place Reuse Semantics (`G-18`) -/

abbrev Heap := Nat → Option (Nat × Int)

def evalRead (h : Heap) (addr : Nat) : Option Int :=
  match h addr with
  | none => none
  | some (_, v) => some v

def allocFresh (h : Heap) (freshAddr : Nat) (val : Int) : Heap :=
  fun a => if a = freshAddr then some (1, val) else h a

def freeCell (h : Heap) (addr : Nat) : Heap :=
  fun a => if a = addr then none else h a

def mutateInPlace (h : Heap) (addr : Nat) (newVal : Int) : Heap :=
  match h addr with
  | some (1, _) => fun a => if a = addr then some (1, newVal) else h a
  | _ => h

theorem allocFresh_reads_back_and_frames
    (h : Heap) (freshAddr : Nat) (val : Int) :
    evalRead (allocFresh h freshAddr val) freshAddr = some val ∧
    (∀ (a : Nat), a ≠ freshAddr → evalRead (allocFresh h freshAddr val) a = evalRead h a) := by
  constructor
  · simp [evalRead, allocFresh]
  · intro a h_ne
    simp [evalRead, allocFresh, h_ne]

theorem perceus_rc1_reuse_preserves_semantics
    (h : Heap) (addr : Nat) (oldVal newVal : Int)
    (h_rc1 : h addr = some (1, oldVal)) :
    evalRead (mutateInPlace h addr newVal) addr = some newVal ∧
    (∀ (a : Nat), a ≠ addr → mutateInPlace h addr newVal a = h a) := by
  constructor
  · unfold evalRead mutateInPlace
    rw [h_rc1]
    simp
  · intro a h_ne
    unfold mutateInPlace
    rw [h_rc1]
    simp [h_ne]

theorem perceus_rc1_reuse_equiv_free_alloc
    (h : Heap) (addr freshAddr : Nat) (oldVal newVal : Int)
    (h_rc1 : h addr = some (1, oldVal)) :
    evalRead (mutateInPlace h addr newVal) addr =
      evalRead (allocFresh (freeCell h addr) freshAddr newVal) freshAddr ∧
    (∀ (a : Nat), a ≠ addr → a ≠ freshAddr →
      evalRead (mutateInPlace h addr newVal) a =
        evalRead (allocFresh (freeCell h addr) freshAddr newVal) a) := by
  constructor
  · unfold evalRead mutateInPlace allocFresh
    rw [h_rc1]
    simp
  · intro a h_ne_addr h_ne_fresh
    unfold evalRead mutateInPlace allocFresh freeCell
    rw [h_rc1]
    simp [h_ne_addr, h_ne_fresh]

theorem perceus_shared_cell_forbids_inplace_mutation
    (h : Heap) (addr rc : Nat) (oldVal newVal : Int)
    (h_shared : h addr = some (rc, oldVal)) (h_ne1 : rc ≠ 1) :
    mutateInPlace h addr newVal = h := by
  unfold mutateInPlace
  rw [h_shared]
  cases rc with
  | zero => rfl
  | succ n =>
    cases n with
    | zero => exact absurd rfl h_ne1
    | succ _ => rfl

end Gift53_NoetherFrameAndAtomicityProof
