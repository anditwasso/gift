-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M3) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 69: Host Capability Policy Isolation & VmSession K=256 Checkpoint Time-Travel Rewind Determinism.

namespace Gift69

-- Part 1: Deno-Style HostCapabilityPolicy Fail-Closed Isolation

inductive HostCapKind where
  | read | write | net | env | db | run | clock | entropy
  deriving Repr, DecidableEq

abbrev CapPolicy := HostCapKind → Bool

def denyAll : CapPolicy := fun _ => false
def allowAll : CapPolicy := fun _ => true
def grant (p : CapPolicy) (k : HostCapKind) : CapPolicy := fun q => if q = k then true else p q

theorem denyAll_blocks_all (k : HostCapKind) : denyAll k = false := rfl
theorem allowAll_grants_all (k : HostCapKind) : allowAll k = true := rfl
theorem grant_allows_target (p : CapPolicy) (k : HostCapKind) :
    grant p k k = true := by simp [grant]

theorem grant_preserves_other (p : CapPolicy) (k1 k2 : HostCapKind) (h : k1 ≠ k2) :
    grant p k1 k2 = p k2 := by simp [grant, Ne.symm h]

theorem denyAll_grant_isolates (k1 k2 : HostCapKind) (h : k1 ≠ k2) :
    grant denyAll k1 k2 = false := by rw [grant_preserves_other denyAll k1 k2 h]; rfl

-- Part 2: VmSession K = 256 Time-Travel Checkpoint Rewind Determinism

def checkpointStride : Nat := 256

def runSteps {α : Type} (step : α → α) : Nat → α → α
  | 0, s => s
  | n + 1, s => runSteps step n (step s)

def replayFromCheckpoint {α : Type} (step : α → α) (s0 : α) (ckpt target : Nat) : α :=
  runSteps step (target - ckpt) (runSteps step ckpt s0)

theorem runSteps_add {α : Type} (step : α → α) (m n : Nat) (s : α) :
    runSteps step n (runSteps step m s) = runSteps step (m + n) s := by
  induction m generalizing s with
  | zero => rw [Nat.zero_add]; rfl
  | succ _ ih => rw [Nat.succ_add]; exact ih (step s)

theorem checkpoint_rewind_exact {α : Type} (step : α → α) (s0 : α) (ckpt target : Nat)
    (h : ckpt ≤ target) :
    replayFromCheckpoint step s0 ckpt target = runSteps step target s0 := by
  unfold replayFromCheckpoint; rw [runSteps_add, Nat.add_sub_of_le h]

def alignedCheckpoint (target : Nat) : Nat := (target / checkpointStride) * checkpointStride

theorem alignedCheckpoint_le (target : Nat) : alignedCheckpoint target ≤ target := by
  unfold alignedCheckpoint; rw [Nat.mul_comm]; exact Nat.mul_div_le target checkpointStride

theorem aligned_k256_rewind_exact {α : Type} (step : α → α) (s0 : α) (target : Nat) :
    replayFromCheckpoint step s0 (alignedCheckpoint target) target = runSteps step target s0 :=
  checkpoint_rewind_exact step s0 (alignedCheckpoint target) target (alignedCheckpoint_le target)

end Gift69
