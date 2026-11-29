-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 69: Host Capability Policy Isolation & VmSession K=256 Checkpoint Time-Travel Rewind Determinism.

namespace Gift69

/-! ### Part 1: Deno-Style `HostCapabilityPolicy` Fail-Closed Isolation -/

inductive HostCapKind where
  | read
  | write
  | net
  | env
  | db
  | run
  | clock
  | entropy
  deriving Repr, DecidableEq

abbrev CapPolicy := HostCapKind → Bool

def denyAll : CapPolicy := fun _ => false

def allowAll : CapPolicy := fun _ => true

def grant (p : CapPolicy) (k : HostCapKind) : CapPolicy :=
  fun q => if q = k then true else p q

/-- Fail-closed default posture: `denyAll` denies every host capability. -/
theorem denyAll_blocks_all (k : HostCapKind) : denyAll k = false :=
  rfl

/-- `allowAll` grants every host capability. -/
theorem allowAll_grants_all (k : HostCapKind) : allowAll k = true :=
  rfl

/-- Granting capability `k` authorizes `k` immediately. -/
theorem grant_allows_target (p : CapPolicy) (k : HostCapKind) :
    grant p k k = true := by
  simp [grant]

/-- Least-privilege isolation: granting `k1` never alters authorization for any distinct `k2`. -/
theorem grant_preserves_other (p : CapPolicy) (k1 k2 : HostCapKind) (h : k1 ≠ k2) :
    grant p k1 k2 = p k2 := by
  have hne : k2 ≠ k1 := fun heq => h heq.symm
  simp [grant, hne]

/-- Granting a single capability from `denyAll` leaves all other capabilities denied. -/
theorem denyAll_grant_isolates (k1 k2 : HostCapKind) (h : k1 ≠ k2) :
    grant denyAll k1 k2 = false := by
  rw [grant_preserves_other denyAll k1 k2 h]
  rfl

/-! ### Part 2: `VmSession` `K = 256` Time-Travel Checkpoint Rewind Determinism -/

/-- Canonical checkpoint stride `K = 256` used by `VmSession` / `GFTREC01` time-travel debugging. -/
def checkpointStride : Nat := 256

/-- Deterministic `n`-step execution of a pure state transition function `step`. -/
def runSteps {α : Type} (step : α → α) : Nat → α → α
  | 0, s => s
  | n + 1, s => runSteps step n (step s)

/-- Rewinding to a checkpoint at step `ckpt` and replaying forward to `target`. -/
def replayFromCheckpoint {α : Type} (step : α → α) (s0 : α) (ckpt target : Nat) : α :=
  runSteps step (target - ckpt) (runSteps step ckpt s0)

/-- Step-composition law: running `m` steps then `n` steps equals running `m + n` steps. -/
theorem runSteps_add {α : Type} (step : α → α) (m n : Nat) (s : α) :
    runSteps step n (runSteps step m s) = runSteps step (m + n) s := by
  induction m generalizing s with
  | zero =>
    rw [Nat.zero_add]
    rfl
  | succ m ih =>
    rw [Nat.succ_add]
    exact ih (step s)

/-- Exact checkpoint rewind determinism: replaying from any checkpoint `ckpt ≤ target`
    produces the bit-exact same state as executing `target` steps from `s0`. -/
theorem checkpoint_rewind_exact {α : Type} (step : α → α) (s0 : α) (ckpt target : Nat)
    (h : ckpt ≤ target) :
    replayFromCheckpoint step s0 ckpt target = runSteps step target s0 := by
  unfold replayFromCheckpoint
  rw [runSteps_add]
  rw [Nat.add_sub_of_le h]

/-- Nearest `K = 256`-aligned checkpoint index at or before `target`. -/
def alignedCheckpoint (target : Nat) : Nat :=
  (target / checkpointStride) * checkpointStride

/-- Every `K = 256`-aligned checkpoint precedes or equals `target`. -/
theorem alignedCheckpoint_le (target : Nat) : alignedCheckpoint target ≤ target := by
  unfold alignedCheckpoint
  rw [Nat.mul_comm]
  exact Nat.mul_div_le target checkpointStride

/-- Replaying from the nearest `K = 256` checkpoint recovers the exact state at `target`. -/
theorem aligned_k256_rewind_exact {α : Type} (step : α → α) (s0 : α) (target : Nat) :
    replayFromCheckpoint step s0 (alignedCheckpoint target) target = runSteps step target s0 :=
  checkpoint_rewind_exact step s0 (alignedCheckpoint target) target (alignedCheckpoint_le target)

end Gift69
