-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(DeterminismAndNumerics)
/-
  Gift34_SimdLaneEquivAndUndoJournal.lean
  ==============================================================================
  Pure Lean 4.36.0 (zero Mathlib, zero sorry, zero custom axioms)

  Formalization & Machine-Checked Proofs for:
    Part 1: Portable Bit-Exact `std.simd` 4-Lane Vector Equivalence
            (AVX2 / NEON / Scalar Fallback Zero-Divergence Guarantee)
    Part 2: HFT Sub-µs `@in_place` Undo-Journal Atomic Rollback Soundness
            (Zero-Allocation In-Place Order-Book Mutation with Exact LIFO Abort)
    Part 3: Combined Vectorized HFT Slot Update & Atomic Rollback Theorem
  ==============================================================================
-/

namespace Gift34

/-!
================================================================================
PART 1: Portable Bit-Exact `std.simd` 4-Lane Vector Equivalence
================================================================================
-/

/-- Portable 4-lane SIMD vector (`std.simd.Vec4<T>`). -/
structure Vec4 (α : Type) where
  l0 : α
  l1 : α
  l2 : α
  l3 : α
  deriving DecidableEq, Repr

/-- Materialize the 4 lanes of a `Vec4` as an ordered 4-element scalar list. -/
def Vec4.toList {α : Type} (v : Vec4 α) : List α :=
  [v.l0, v.l1, v.l2, v.l3]

/-- Broadcast (splat) a scalar across all 4 lanes. -/
def vSplat {α : Type} (x : α) : Vec4 α :=
  { l0 := x, l1 := x, l2 := x, l3 := x }

/-- Zero integer vector. -/
def vZero : Vec4 Int :=
  vSplat 0

/-- Lane-wise unary map (`std.simd.vMap`). -/
def vMap {α β : Type} (f : α → β) (v : Vec4 α) : Vec4 β :=
  { l0 := f v.l0, l1 := f v.l1, l2 := f v.l2, l3 := f v.l3 }

/-- Lane-wise binary zip (`std.simd.vZipWith`). -/
def vZipWith {α β γ : Type} (f : α → β → γ) (a : Vec4 α) (b : Vec4 β) : Vec4 γ :=
  { l0 := f a.l0 b.l0
    l1 := f a.l1 b.l1
    l2 := f a.l2 b.l2
    l3 := f a.l3 b.l3 }

/-- Horizontal sum reduction across all 4 integer lanes (`std.simd.vReduceAdd`). -/
def vReduceAdd (v : Vec4 Int) : Int :=
  v.l0 + v.l1 + v.l2 + v.l3

/-- Lane-wise integer vector addition. -/
def vAdd (a b : Vec4 Int) : Vec4 Int :=
  vZipWith (· + ·) a b

/-- Lane-wise integer vector negation. -/
def vNeg (a : Vec4 Int) : Vec4 Int :=
  vMap (fun x => -x) a

/-- Scalar-list reference implementation for binary zip. -/
def scalarZipWith {α β γ : Type} (f : α → β → γ) : List α → List β → List γ
  | [], _ => []
  | _, [] => []
  | x :: xs, y :: ys => f x y :: scalarZipWith f xs ys

/-- Scalar-list reference implementation for unary map. -/
def scalarMap {α β : Type} (f : α → β) : List α → List β
  | [] => []
  | x :: xs => f x :: scalarMap f xs

/-- Scalar-list reference implementation for horizontal addition. -/
def scalarReduceAdd : List Int → Int
  | [] => 0
  | x :: xs => x + scalarReduceAdd xs

/--
**Theorem 1 (`simd_zipWith_equiv_scalar`)**:
Portable SIMD `vZipWith f a b` is bit-exact identical to lane-by-lane scalar
list computation `scalarZipWith f a.toList b.toList`, guaranteeing zero platform
divergence across AVX2, NEON, and scalar fallback backends.
-/
theorem simd_zipWith_equiv_scalar {α β γ : Type}
    (f : α → β → γ) (a : Vec4 α) (b : Vec4 β) :
    (vZipWith f a b).toList = scalarZipWith f a.toList b.toList :=
  rfl

/-- Lane-wise `vMap` is bit-exact identical to `scalarMap`. -/
theorem simd_map_equiv_scalar {α β : Type} (f : α → β) (v : Vec4 α) :
    (vMap f v).toList = scalarMap f v.toList :=
  rfl

/-- Horizontal `vReduceAdd` is bit-exact identical to `scalarReduceAdd`. -/
theorem simd_reduceAdd_equiv_scalar (v : Vec4 Int) :
    vReduceAdd v = scalarReduceAdd v.toList := by
  simp only [vReduceAdd, Vec4.toList, scalarReduceAdd]
  omega

/--
**Theorem 2 (`simd_add_comm`)**:
Integer vector addition is commutative.
-/
theorem simd_add_comm (a b : Vec4 Int) :
    vAdd a b = vAdd b a := by
  cases a
  cases b
  simp only [vAdd, vZipWith, Int.add_comm]

/--
**Theorem 3 (`simd_add_assoc`)**:
Integer vector addition is associative.
-/
theorem simd_add_assoc (a b c : Vec4 Int) :
    vAdd (vAdd a b) c = vAdd a (vAdd b c) := by
  cases a
  cases b
  cases c
  simp only [vAdd, vZipWith, Int.add_assoc]

/-- Right additive identity for `vAdd`. -/
theorem simd_add_zero_right (a : Vec4 Int) :
    vAdd a vZero = a := by
  cases a
  simp only [vAdd, vZipWith, vZero, vSplat, Int.add_zero]

/-- Left additive identity for `vAdd`. -/
theorem simd_add_zero_left (a : Vec4 Int) :
    vAdd vZero a = a := by
  cases a
  simp only [vAdd, vZipWith, vZero, vSplat, Int.zero_add]

/-- Additive inverse for `vAdd`. -/
theorem simd_add_neg_cancel (a : Vec4 Int) :
    vAdd a (vNeg a) = vZero := by
  cases a
  simp only [vAdd, vNeg, vMap, vZipWith, vZero, vSplat, Int.add_right_neg]

/-- Map fusion law for `Vec4`: two consecutive lane-wise maps fuse into one. -/
theorem simd_map_fusion {α β γ : Type} (f : β → γ) (g : α → β) (v : Vec4 α) :
    vMap f (vMap g v) = vMap (fun x => f (g x)) v :=
  rfl

/-- `vReduceAdd` is a homomorphism from `(Vec4 Int, vAdd)` to `(Int, +)`. -/
theorem simd_reduceAdd_vAdd (a b : Vec4 Int) :
    vReduceAdd (vAdd a b) = vReduceAdd a + vReduceAdd b := by
  simp only [vReduceAdd, vAdd, vZipWith]
  omega

/--
Backend-independence corollary: any two hardware lowering backends (e.g. AVX2
and ARM NEON) that both conform to the scalar-list lane specification produce
bit-exact identical `Vec4` results.
-/
theorem simd_backend_zero_divergence {α β γ : Type}
    (f : α → β → γ)
    (avx2 neon : Vec4 α → Vec4 β → Vec4 γ)
    (hAvx2 : ∀ a b, (avx2 a b).toList = scalarZipWith f a.toList b.toList)
    (hNeon : ∀ a b, (neon a b).toList = scalarZipWith f a.toList b.toList)
    (a : Vec4 α) (b : Vec4 β) :
    avx2 a b = neon a b := by
  have hList : (avx2 a b).toList = (neon a b).toList := by
    rw [hAvx2 a b, hNeon a b]
  cases h1 : avx2 a b
  cases h2 : neon a b
  rw [h1, h2] at hList
  simp only [Vec4.toList, List.cons.injEq, and_true] at hList
  rcases hList with ⟨rfl, rfl, rfl, rfl⟩
  rfl


/-!
================================================================================
PART 2: HFT Sub-µs `@in_place` Undo-Journal Atomic Rollback Soundness
================================================================================
-/

/-- Flat in-place mutable memory modeled as a total map from addresses to words. -/
abbrev Mem := Nat → Int

/-- LIFO undo log recording `(addr, oldVal)` before each in-place write. -/
abbrev UndoLog := List (Nat × Int)

/-- Primitive in-place memory write at `addr`. -/
def memWrite (m : Mem) (addr : Nat) (val : Int) : Mem :=
  fun a => if a = addr then val else m a

/--
Logged in-place write: captures `oldVal := m addr` onto the head of the LIFO
undo log, then mutates `addr` in place to `newVal`.
-/
def writeLogged (state : Mem × UndoLog) (addr : Nat) (newVal : Int) : Mem × UndoLog :=
  let (m, log) := state
  let oldVal := m addr
  (memWrite m addr newVal, (addr, oldVal) :: log)

/--
LIFO rollback: replays `(addr, oldVal)` entries from head (most recent write)
to tail (earliest write), restoring memory in exact reverse order.
-/
def rollback (m : Mem) : UndoLog → Mem
  | [] => m
  | (addr, oldVal) :: rest => rollback (memWrite m addr oldVal) rest

/-- Execute a batch of in-place logged writes sequentially. -/
def applyOps (state : Mem × UndoLog) : List (Nat × Int) → Mem × UndoLog
  | [] => state
  | (addr, newVal) :: rest => applyOps (writeLogged state addr newVal) rest

/-- Direct unlogged execution of a batch of in-place writes (commit semantics). -/
def applyOpsUnlogged (m : Mem) : List (Nat × Int) → Mem
  | [] => m
  | (addr, newVal) :: rest => applyOpsUnlogged (memWrite m addr newVal) rest

/-- Overwriting `addr` and immediately restoring `m addr` is the identity on `Mem`. -/
theorem memWrite_self_restore (m : Mem) (addr : Nat) (newVal : Int) :
    ∀ a, memWrite (memWrite m addr newVal) addr (m addr) a = m a := by
  intro a
  simp only [memWrite]
  split
  · rename_i h
    subst h
    rfl
  · rfl

/-- `rollback` preserves pointwise memory equivalence. -/
theorem rollback_congr {m₁ m₂ : Mem} (h : ∀ a, m₁ a = m₂ a) (log : UndoLog) :
    ∀ a, rollback m₁ log a = rollback m₂ log a := by
  induction log generalizing m₁ m₂ with
  | nil => exact h
  | cons entry rest ih =>
    rcases entry with ⟨addr, oldVal⟩
    apply ih
    intro a
    simp only [memWrite]
    split
    · rfl
    · exact h a

/-- `rollback` decomposes across concatenated undo logs (nested savepoints). -/
theorem rollback_append (m : Mem) (log₁ log₂ : UndoLog) :
    ∀ a, rollback m (log₁ ++ log₂) a = rollback (rollback m log₁) log₂ a := by
  induction log₁ generalizing m with
  | nil => intro a; rfl
  | cons entry rest ih =>
    rcases entry with ⟨addr, oldVal⟩
    exact ih (memWrite m addr oldVal)

/--
**Theorem 4 (`undo_journal_single_write_rollback`)**:
Logging a single in-place write and rolling back restores every address in
memory identically (`∀ a, m' a = m a`).
-/
theorem undo_journal_single_write_rollback (m : Mem) (addr : Nat) (newVal : Int) :
    let (m', log') := writeLogged (m, []) addr newVal
    ∀ a, rollback m' log' a = m a := by
  intro a
  exact memWrite_self_restore m addr newVal a

/--
General batch invariant: for any initial state `(m, log)` and any arbitrary
sequence of writes `ops`, rolling back the resulting state `(m', log')` yields
the exact same memory as rolling back `(m, log)`.
-/
theorem undo_journal_batch_invariant (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    ∀ a, rollback (applyOps (m, log) ops).1 (applyOps (m, log) ops).2 a = rollback m log a := by
  induction ops generalizing m log with
  | nil =>
    intro a
    rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    intro a
    simp only [applyOps, writeLogged]
    have hRest := ih (memWrite m addr newVal) ((addr, m addr) :: log) a
    rw [hRest]
    simp only [rollback]
    exact rollback_congr (memWrite_self_restore m addr newVal) log a

/--
**Theorem 5 (`undo_journal_batch_rollback_exact`)**:
**HFT `@in_place` Atomic Rollback Theorem** — executing ANY arbitrary sequence
of in-place logged mutations `ops : List (Nat × Int)` (including repeated
overwrites to the same address) and then calling `rollback` restores EVERY
address in memory to its EXACT pre-transaction state `m₀`.
-/
theorem undo_journal_batch_rollback_exact (m₀ : Mem) (ops : List (Nat × Int)) :
    let (m', log') := applyOps (m₀, []) ops
    ∀ a, rollback m' log' a = m₀ a := by
  exact undo_journal_batch_invariant m₀ [] ops

/--
**Commit Equivalence Theorem**:
On transaction commit (discarding the undo log), the final memory produced by
`applyOps` is bit-exact identical to unlogged in-place execution `applyOpsUnlogged`.
-/
theorem undo_journal_commit_equiv_unlogged (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    ∀ a, (applyOps (m, log) ops).1 a = applyOpsUnlogged m ops a := by
  induction ops generalizing m log with
  | nil =>
    intro a
    rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    exact ih (memWrite m addr newVal) ((addr, m addr) :: log)

/--
**Zero-Allocation Capacity Bound Theorem**:
Every logged write pushes exactly 1 entry to the undo log, so a transaction of
`ops.length` writes requires strictly `ops.length` pre-allocated undo slots.
-/
theorem undo_journal_log_length (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    (applyOps (m, log) ops).2.length = log.length + ops.length := by
  induction ops generalizing m log with
  | nil =>
    simp [applyOps]
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    simp only [applyOps, writeLogged]
    rw [ih (memWrite m addr newVal) ((addr, m addr) :: log)]
    simp only [List.length_cons]
    omega

/--
**Frame Preservation Theorem**:
Any address `a` not touched by `ops` retains its original value even before
rollback.
-/
theorem undo_journal_untouched_preserved (m : Mem) (log : UndoLog) (ops : List (Nat × Int))
    (a : Nat) (hFresh : ∀ p ∈ ops, p.1 ≠ a) :
    (applyOps (m, log) ops).1 a = m a := by
  induction ops generalizing m log with
  | nil => rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    have hNeq : addr ≠ a := hFresh (addr, newVal) (List.Mem.head rest)
    have hRestFresh : ∀ p ∈ rest, p.1 ≠ a :=
      fun p hp => hFresh p (List.Mem.tail _ hp)
    simp only [applyOps, writeLogged]
    rw [ih (memWrite m addr newVal) ((addr, m addr) :: log) hRestFresh]
    simp only [memWrite]
    have hANeq : a ≠ addr := fun h => hNeq h.symm
    simp [hANeq]


/-!
================================================================================
PART 3: Combined Vectorized HFT Order-Book Slot Update & Atomic Rollback
================================================================================
-/

/-- Read 4 contiguous memory slots starting at `base` into a portable `Vec4 Int`. -/
def memLoadVec4 (m : Mem) (base : Nat) : Vec4 Int :=
  { l0 := m base
    l1 := m (base + 1)
    l2 := m (base + 2)
    l3 := m (base + 3) }

/-- Construct the 4 logged write operations for a vectorized slot update. -/
def vec4WriteOps (base : Nat) (v : Vec4 Int) : List (Nat × Int) :=
  [(base, v.l0), (base + 1, v.l1), (base + 2, v.l2), (base + 3, v.l3)]

/--
**Theorem 6 (`simd_tx_add_and_atomic_rollback`)**:
Loading 4 contiguous HFT order-book slots into a `Vec4 Int`, applying a
portable SIMD vector addition `vAdd`, writing the 4 updated lanes in place
through the undo journal, and aborting via `rollback` restores the entire
memory (all 4 lanes and every other address) bit-for-bit to `m₀`.
-/
theorem simd_tx_add_and_atomic_rollback (m₀ : Mem) (base : Nat) (delta : Vec4 Int) :
    let updated := vAdd (memLoadVec4 m₀ base) delta
    let (m', log') := applyOps (m₀, []) (vec4WriteOps base updated)
    ∀ a, rollback m' log' a = m₀ a := by
  dsimp only
  exact undo_journal_batch_rollback_exact m₀ (vec4WriteOps base (vAdd (memLoadVec4 m₀ base) delta))

end Gift34

/-!
================================================================================
AXIOM AUDIT (`#print axioms`)
================================================================================
-/

#print axioms Gift34.simd_zipWith_equiv_scalar
#print axioms Gift34.simd_map_equiv_scalar
#print axioms Gift34.simd_reduceAdd_equiv_scalar
#print axioms Gift34.simd_add_comm
#print axioms Gift34.simd_add_assoc
#print axioms Gift34.simd_add_zero_right
#print axioms Gift34.simd_add_zero_left
#print axioms Gift34.simd_add_neg_cancel
#print axioms Gift34.simd_map_fusion
#print axioms Gift34.simd_reduceAdd_vAdd
#print axioms Gift34.simd_backend_zero_divergence
#print axioms Gift34.undo_journal_single_write_rollback
#print axioms Gift34.undo_journal_batch_invariant
#print axioms Gift34.undo_journal_batch_rollback_exact
#print axioms Gift34.undo_journal_commit_equiv_unlogged
#print axioms Gift34.undo_journal_log_length
#print axioms Gift34.undo_journal_untouched_preserved
#print axioms Gift34.simd_tx_add_and_atomic_rollback
