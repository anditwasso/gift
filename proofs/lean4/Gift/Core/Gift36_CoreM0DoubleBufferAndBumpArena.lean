-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-! Gift36: Zero-Allocation `core_m0` Double-Buffered Step ABI & Pooled Bump Arena Epoch Soundness. -/

namespace Gift36

/-! ### Part 1: Double-Buffered `core_m0` Step ABI -/

structure DoubleBuf (State : Type) where
  bank0 : State
  bank1 : State
  active : Bool

def DoubleBuf.readActive {State : Type} (db : DoubleBuf State) : State :=
  if db.active then db.bank1 else db.bank0

def DoubleBuf.readScratch {State : Type} (db : DoubleBuf State) : State :=
  if db.active then db.bank0 else db.bank1

def DoubleBuf.writeScratch {State : Type} (db : DoubleBuf State) (next : State) : DoubleBuf State :=
  if db.active then { db with bank0 := next } else { db with bank1 := next }

def DoubleBuf.commitFlip {State : Type} (db : DoubleBuf State) : DoubleBuf State :=
  { db with active := !db.active }

def coreM0Step {State Cmd : Type} (stepFn : State → Cmd → Option State)
    (db : DoubleBuf State) (cmd : Cmd) : DoubleBuf State :=
  match stepFn db.readActive cmd with
  | some next => (db.writeScratch next).commitFlip
  | none      => db

/-- Writing to scratch never mutates the active read-only state (`&State`). -/
theorem doubleBuf_writeScratch_preserves_active {State : Type} (db : DoubleBuf State) (next : State) :
    (db.writeScratch next).readActive = db.readActive := by
  cases ha : db.active <;> simp [DoubleBuf.writeScratch, DoubleBuf.readActive, ha]

/-- On successful transition, `commitFlip` publishes the exact `next` state. -/
theorem coreM0Step_success_publishes_next {State Cmd : Type}
    (stepFn : State → Cmd → Option State) (db : DoubleBuf State) (cmd : Cmd) (next : State)
    (hok : stepFn db.readActive cmd = some next) :
    (coreM0Step stepFn db cmd).readActive = next := by
  unfold coreM0Step; rw [hok]
  cases ha : db.active <;> simp [DoubleBuf.writeScratch, DoubleBuf.commitFlip, DoubleBuf.readActive, ha]

/-- On failed transition, the active state is preserved bit-for-bit. -/
theorem coreM0Step_failure_preserves_active {State Cmd : Type}
    (stepFn : State → Cmd → Option State) (db : DoubleBuf State) (cmd : Cmd)
    (hfail : stepFn db.readActive cmd = none) :
    (coreM0Step stepFn db cmd).readActive = db.readActive := by
  unfold coreM0Step; rw [hfail]

/-! ### Part 2: O(1)-Reset Pooled Bump Arena Epoch Soundness -/

structure BumpArena (cap : Nat) where
  epoch : Nat
  used : Nat
  bounded : used ≤ cap

structure BumpHandle where
  epoch : Nat
  offset : Nat
  size : Nat
  deriving Repr, DecidableEq

def BumpArena.init (cap : Nat) : BumpArena cap :=
  { epoch := 0, used := 0, bounded := Nat.zero_le cap }

def BumpArena.alloc {cap : Nat} (a : BumpArena cap) (sz : Nat) : Option (BumpHandle × BumpArena cap) :=
  if h : a.used + sz ≤ cap then
    some ({ epoch := a.epoch, offset := a.used, size := sz },
          { epoch := a.epoch, used := a.used + sz, bounded := h })
  else none

def BumpArena.reset {cap : Nat} (a : BumpArena cap) : BumpArena cap :=
  { epoch := a.epoch + 1, used := 0, bounded := Nat.zero_le cap }

def BumpHandle.validIn {cap : Nat} (h : BumpHandle) (a : BumpArena cap) : Prop :=
  h.epoch = a.epoch ∧ h.offset + h.size ≤ a.used

/-- Every successful bump allocation returns a valid in-bounds handle. -/
theorem bumpArena_alloc_valid {cap : Nat} (a a' : BumpArena cap) (sz : Nat) (h : BumpHandle)
    (hal : a.alloc sz = some (h, a')) : h.validIn a' := by
  unfold BumpArena.alloc at hal
  split at hal
  · cases hal; exact ⟨rfl, Nat.le_refl _⟩
  · cases hal

/-- Two sequential allocations in the same epoch occupy strictly disjoint byte ranges. -/
theorem bumpArena_alloc_disjoint {cap : Nat} (a a₁ a₂ : BumpArena cap) (sz₁ sz₂ : Nat)
    (h₁ h₂ : BumpHandle)
    (hal₁ : a.alloc sz₁ = some (h₁, a₁))
    (hal₂ : a₁.alloc sz₂ = some (h₂, a₂)) :
    h₁.offset + h₁.size ≤ h₂.offset := by
  unfold BumpArena.alloc at hal₁ hal₂
  split at hal₁
  · cases hal₁
    split at hal₂
    · cases hal₂; exact Nat.le_refl _
    · cases hal₂
  · cases hal₁

/-- O(1) reset invalidates all pre-reset handles (zero dangling use-after-reset). -/
theorem bumpArena_reset_invalidates_old {cap : Nat} (a : BumpArena cap) (h : BumpHandle)
    (hv : h.validIn a) : ¬ h.validIn a.reset := by
  intro hnew
  have _ : h.epoch = a.epoch := hv.1
  have _ : h.epoch = a.epoch + 1 := hnew.1
  omega

end Gift36
