-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(DeterminismAndNumerics)
/-! # Gift34: Portable Bit-Exact `std.simd` 4-Lane Equivalence & HFT `@in_place` Undo-Journal Rollback -/

namespace Gift34

/-! ## Part 1: Portable Bit-Exact `std.simd` 4-Lane Vector Equivalence -/

structure Vec4 (α : Type) where
  l0 : α
  l1 : α
  l2 : α
  l3 : α
  deriving DecidableEq, Repr

def Vec4.toList {α : Type} (v : Vec4 α) : List α := [v.l0, v.l1, v.l2, v.l3]

def vZipWith {α β γ : Type} (f : α → β → γ) (a : Vec4 α) (b : Vec4 β) : Vec4 γ :=
  { l0 := f a.l0 b.l0, l1 := f a.l1 b.l1, l2 := f a.l2 b.l2, l3 := f a.l3 b.l3 }

def vReduceAdd (v : Vec4 Int) : Int := v.l0 + v.l1 + v.l2 + v.l3
def vAdd (a b : Vec4 Int) : Vec4 Int := vZipWith (· + ·) a b

def scalarZipWith {α β γ : Type} (f : α → β → γ) : List α → List β → List γ
  | [], _ => []
  | _, [] => []
  | x :: xs, y :: ys => f x y :: scalarZipWith f xs ys

def scalarReduceAdd : List Int → Int
  | [] => 0
  | x :: xs => x + scalarReduceAdd xs

/-- Portable SIMD `vZipWith` is bit-exact identical to lane-by-lane scalar `scalarZipWith`. -/
theorem simd_zipWith_equiv_scalar {α β γ : Type}
    (f : α → β → γ) (a : Vec4 α) (b : Vec4 β) :
    (vZipWith f a b).toList = scalarZipWith f a.toList b.toList := rfl

/-- Horizontal `vReduceAdd` is bit-exact identical to `scalarReduceAdd`. -/
theorem simd_reduceAdd_equiv_scalar (v : Vec4 Int) :
    vReduceAdd v = scalarReduceAdd v.toList := by
  simp only [vReduceAdd, Vec4.toList, scalarReduceAdd]; omega

theorem simd_add_comm (a b : Vec4 Int) : vAdd a b = vAdd b a := by
  cases a; cases b; simp only [vAdd, vZipWith, Int.add_comm]

theorem simd_add_assoc (a b c : Vec4 Int) : vAdd (vAdd a b) c = vAdd a (vAdd b c) := by
  cases a; cases b; cases c; simp only [vAdd, vZipWith, Int.add_assoc]

/-- Any two hardware backends (e.g. AVX2 and NEON) conforming to `scalarZipWith` are bit-exact identical. -/
theorem simd_backend_zero_divergence {α β γ : Type}
    (f : α → β → γ)
    (avx2 neon : Vec4 α → Vec4 β → Vec4 γ)
    (hAvx2 : ∀ a b, (avx2 a b).toList = scalarZipWith f a.toList b.toList)
    (hNeon : ∀ a b, (neon a b).toList = scalarZipWith f a.toList b.toList)
    (a : Vec4 α) (b : Vec4 β) :
    avx2 a b = neon a b := by
  have hList : (avx2 a b).toList = (neon a b).toList := by rw [hAvx2 a b, hNeon a b]
  cases h1 : avx2 a b
  cases h2 : neon a b
  rw [h1, h2] at hList
  simp only [Vec4.toList, List.cons.injEq, and_true] at hList
  rcases hList with ⟨rfl, rfl, rfl, rfl⟩
  rfl

/-! ## Part 2: HFT Sub-µs `@in_place` Undo-Journal Atomic Rollback Soundness -/

abbrev Mem := Nat → Int
abbrev UndoLog := List (Nat × Int)

def memWrite (m : Mem) (addr : Nat) (val : Int) : Mem :=
  fun a => if a = addr then val else m a

def writeLogged (state : Mem × UndoLog) (addr : Nat) (newVal : Int) : Mem × UndoLog :=
  let (m, log) := state
  (memWrite m addr newVal, (addr, m addr) :: log)

def rollback (m : Mem) : UndoLog → Mem
  | [] => m
  | (addr, oldVal) :: rest => rollback (memWrite m addr oldVal) rest

def applyOps (state : Mem × UndoLog) : List (Nat × Int) → Mem × UndoLog
  | [] => state
  | (addr, newVal) :: rest => applyOps (writeLogged state addr newVal) rest

def applyOpsUnlogged (m : Mem) : List (Nat × Int) → Mem
  | [] => m
  | (addr, newVal) :: rest => applyOpsUnlogged (memWrite m addr newVal) rest

theorem memWrite_self_restore (m : Mem) (addr : Nat) (newVal : Int) :
    ∀ a, memWrite (memWrite m addr newVal) addr (m addr) a = m a := by
  intro a; simp only [memWrite]
  split
  · rename_i h; subst h; rfl
  · rfl

theorem rollback_congr {m₁ m₂ : Mem} (h : ∀ a, m₁ a = m₂ a) (log : UndoLog) :
    ∀ a, rollback m₁ log a = rollback m₂ log a := by
  induction log generalizing m₁ m₂ with
  | nil => exact h
  | cons entry rest ih =>
    rcases entry with ⟨addr, oldVal⟩
    apply ih; intro a; simp only [memWrite]
    split
    · rfl
    · exact h a

theorem undo_journal_batch_invariant (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    ∀ a, rollback (applyOps (m, log) ops).1 (applyOps (m, log) ops).2 a = rollback m log a := by
  induction ops generalizing m log with
  | nil => intro _; rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    intro a
    simp only [applyOps, writeLogged]
    rw [ih (memWrite m addr newVal) ((addr, m addr) :: log) a]
    simp only [rollback]
    exact rollback_congr (memWrite_self_restore m addr newVal) log a

/-- HFT `@in_place` Atomic Rollback Theorem: any sequence of logged mutations rolls back bit-for-bit to `m₀`. -/
theorem undo_journal_batch_rollback_exact (m₀ : Mem) (ops : List (Nat × Int)) :
    let (m', log') := applyOps (m₀, []) ops
    ∀ a, rollback m' log' a = m₀ a :=
  undo_journal_batch_invariant m₀ [] ops

/-- Commit equivalence: discarding the undo log matches unlogged in-place execution bit-for-bit. -/
theorem undo_journal_commit_equiv_unlogged (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    ∀ a, (applyOps (m, log) ops).1 a = applyOpsUnlogged m ops a := by
  induction ops generalizing m log with
  | nil => intro _; rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    exact ih (memWrite m addr newVal) ((addr, m addr) :: log)

/-- Zero-allocation capacity bound: `ops.length` writes push strictly `ops.length` undo entries. -/
theorem undo_journal_log_length (m : Mem) (log : UndoLog) (ops : List (Nat × Int)) :
    (applyOps (m, log) ops).2.length = log.length + ops.length := by
  induction ops generalizing m log with
  | nil => simp [applyOps]
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    simp only [applyOps, writeLogged]
    rw [ih (memWrite m addr newVal) ((addr, m addr) :: log)]
    simp only [List.length_cons]; omega

/-- Frame preservation: untouched addresses retain their original value even before rollback. -/
theorem undo_journal_untouched_preserved (m : Mem) (log : UndoLog) (ops : List (Nat × Int))
    (a : Nat) (hFresh : ∀ p ∈ ops, p.1 ≠ a) :
    (applyOps (m, log) ops).1 a = m a := by
  induction ops generalizing m log with
  | nil => rfl
  | cons op rest ih =>
    rcases op with ⟨addr, newVal⟩
    have hNeq : addr ≠ a := hFresh (addr, newVal) (List.Mem.head rest)
    have hRestFresh : ∀ p ∈ rest, p.1 ≠ a := fun p hp => hFresh p (List.Mem.tail _ hp)
    simp only [applyOps, writeLogged]
    rw [ih (memWrite m addr newVal) ((addr, m addr) :: log) hRestFresh]
    simp only [memWrite]
    have hANeq : a ≠ addr := fun h => hNeq h.symm
    simp [hANeq]

/-! ## Part 3: Combined Vectorized HFT Order-Book Slot Update & Atomic Rollback -/

def memLoadVec4 (m : Mem) (base : Nat) : Vec4 Int :=
  { l0 := m base, l1 := m (base + 1), l2 := m (base + 2), l3 := m (base + 3) }

def vec4WriteOps (base : Nat) (v : Vec4 Int) : List (Nat × Int) :=
  [(base, v.l0), (base + 1, v.l1), (base + 2, v.l2), (base + 3, v.l3)]

/-- Vectorized SIMD order-book update followed by undo-journal rollback restores all memory bit-for-bit. -/
theorem simd_tx_add_and_atomic_rollback (m₀ : Mem) (base : Nat) (delta : Vec4 Int) :
    let updated := vAdd (memLoadVec4 m₀ base) delta
    let (m', log') := applyOps (m₀, []) (vec4WriteOps base updated)
    ∀ a, rollback m' log' a = m₀ a := by
  dsimp only
  exact undo_journal_batch_rollback_exact m₀ (vec4WriteOps base (vAdd (memLoadVec4 m₀ base) delta))

end Gift34
