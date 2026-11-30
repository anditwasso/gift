/-
  Gift Core v1.0 L1 Formal Proofs — MVS-2A, Perceus 3-State rc_word (`atomicDupChecked`,
  `atomicDrop` with Sticky Saturation), Nested `FrozenView` Enter/Exit Pairing,
  Place Trie Join-Semilattice & `dropPlan`, `perceus_free_shell`, and Deterministic Fork-Join Merge.
  Proof Tier: Level 1 (Abstract Specification Model; aligns with 03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md).
  Strictly: autoImplicit = false, warningAsError = true, 0 sorry, 0 custom axioms.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.V1.MemoryPerceus

/-! ## 1. Three-State Perceus Header, `atomicDupChecked`, `atomicDrop` & Safe Promotion -/

def u16Max : Nat := 65535

def headerSizeBytes (is64Bit : Bool) : Nat := if is64Bit then 16 else 8

theorem header_always_8byte_aligned (is64Bit : Bool) :
    headerSizeBytes is64Bit % 8 = 0 := by
  cases is64Bit <;> decide

structure PerceusHeader where
  rcWord          : Int
  scopedFreezeCnt : Nat
  satLimit        : Int
  hSatLtNeg1      : satLimit < -1

def PerceusHeader.isSingleThreaded (h : PerceusHeader) : Prop := 0 < h.rcWord
def PerceusHeader.isPureFrozen     (h : PerceusHeader) : Prop := h.rcWord = 0
def PerceusHeader.isAtomicShared   (h : PerceusHeader) : Prop := h.rcWord < 0

/-- Perceus in-place write & `reuse` are strictly restricted to `rc_word == 1 && scoped_freeze_cnt == 0`. -/
def canInPlaceReuse (h : PerceusHeader) : Bool :=
  (h.rcWord == 1) && (h.scopedFreezeCnt == 0)

theorem atomic_shared_never_reused (h : PerceusHeader) (hAtom : h.isAtomicShared) :
    canInPlaceReuse h = false := by
  have hne : h.rcWord ≠ 1 := by unfold PerceusHeader.isAtomicShared at hAtom; omega
  simp [canInPlaceReuse, hne]

theorem pure_frozen_never_reused (h : PerceusHeader) (hPF : h.isPureFrozen) :
    canInPlaceReuse h = false := by
  have hne : h.rcWord ≠ 1 := by unfold PerceusHeader.isPureFrozen at hPF; omega
  simp [canInPlaceReuse, hne]

theorem frozen_view_blocks_reuse (h : PerceusHeader) (hFrz : 0 < h.scopedFreezeCnt) :
    canInPlaceReuse h = false := by
  have hne : h.scopedFreezeCnt ≠ 0 := Nat.ne_of_gt hFrz
  simp [canInPlaceReuse, hne]

inductive AtomicDupResult where
  | ok (h' : PerceusHeader)
  | halt

inductive AtomicDropResult where
  | keep (h' : PerceusHeader)
  | freeWithAcq
  | saturatedNoOp (h' : PerceusHeader)

/-- Spec-aligned `atomicDupChecked`: hitting `RC_ATOMIC_SAT_LIMIT` triggers `Outcome4::HALT`. -/
def atomicDupChecked (h : PerceusHeader) : AtomicDupResult :=
  if h.rcWord ≤ h.satLimit then .halt
  else .ok { h with rcWord := h.rcWord - 1 }

/-- `atomicDrop`: sticky saturation never frees; `-1` triggers terminal free with `Acquire` fence; `< -1` stays negative. -/
def atomicDrop (h : PerceusHeader) : AtomicDropResult :=
  if h.rcWord ≤ h.satLimit then .saturatedNoOp h
  else if h.rcWord = -1 then .freeWithAcq
  else .keep { h with rcWord := h.rcWord + 1 }

theorem atomicDupChecked_preserves_negative (h h' : PerceusHeader)
    (hAtom : h.isAtomicShared) (hOk : atomicDupChecked h = .ok h') :
    h'.isAtomicShared ∧ h'.rcWord ≠ 0 := by
  unfold atomicDupChecked at hOk
  split at hOk
  · cases hOk
  · cases hOk
    unfold PerceusHeader.isAtomicShared at *
    dsimp only
    exact ⟨by omega, by omega⟩

theorem atomicDrop_saturated_never_freed (h : PerceusHeader) (hSat : h.rcWord ≤ h.satLimit) :
    atomicDrop h = .saturatedNoOp h := by
  simp [atomicDrop, hSat]

theorem atomicDrop_lt_neg1_stays_negative_and_never_frees (h : PerceusHeader)
    (hAboveSat : h.satLimit < h.rcWord) (hLt : h.rcWord < -1) :
    ∃ h', atomicDrop h = .keep h' ∧ h'.isAtomicShared ∧ h'.rcWord = h.rcWord + 1 := by
  have hNotLe : ¬ (h.rcWord ≤ h.satLimit) := by omega
  have hNe : h.rcWord ≠ -1 := by omega
  refine ⟨{ h with rcWord := h.rcWord + 1 }, ?_, ?_, rfl⟩
  · simp [atomicDrop, hNotLe, hNe]
  · unfold PerceusHeader.isAtomicShared; dsimp only; omega

theorem atomicDrop_neg1_is_terminal_free (h : PerceusHeader) (hEq : h.rcWord = -1) :
    atomicDrop h = .freeWithAcq := by
  have hNotLe : ¬ (-1 ≤ h.satLimit) := by have := h.hSatLtNeg1; omega
  simp [atomicDrop, hEq, hNotLe]

/-- Safe promotion `(>0) -> (<0)` requires `scoped_freeze_cnt == 0` AND `satLimit < -rcWord`. -/
def promoteToAtomicSharedSafe (h : PerceusHeader) : Option PerceusHeader :=
  if 0 < h.rcWord ∧ h.scopedFreezeCnt = 0 ∧ h.satLimit < -h.rcWord then
    some { h with rcWord := -h.rcWord }
  else none

theorem promoteSafe_stays_above_satLimit (h h' : PerceusHeader)
    (hp : promoteToAtomicSharedSafe h = some h') :
    h'.isAtomicShared ∧ h.satLimit < h'.rcWord ∧ h'.scopedFreezeCnt = 0 := by
  unfold promoteToAtomicSharedSafe at hp
  split at hp
  · rename_i hc
    injection hp with heq
    subst heq
    exact ⟨by unfold PerceusHeader.isAtomicShared; dsimp only; omega, hc.2.2, hc.2.1⟩
  · cases hp

/-! ## 2. Nested `FrozenView` `scoped_freeze_cnt` Enter/Exit Pairing & Non-LIFO Safety -/

inductive FreezeEnterResult where
  | ok (h' : PerceusHeader)
  | halt

def enterFrozenView (h : PerceusHeader) : FreezeEnterResult :=
  if h.rcWord ≤ 0 then .ok h
  else if h.scopedFreezeCnt ≥ u16Max then .halt
  else .ok { h with scopedFreezeCnt := h.scopedFreezeCnt + 1 }

def exitFrozenView (h : PerceusHeader) : PerceusHeader :=
  if h.rcWord ≤ 0 then h
  else { h with scopedFreezeCnt := h.scopedFreezeCnt - 1 }

theorem frozenView_noop_on_nonpositive_rc (h : PerceusHeader) (hLe : h.rcWord ≤ 0) :
    enterFrozenView h = .ok h ∧ exitFrozenView h = h := by
  simp [enterFrozenView, exitFrozenView, hLe]

theorem enter_exit_non_lifo_no_premature_unfreeze (h h1 h2 h3 : PerceusHeader)
    (hLocal : 0 < h.rcWord) (hCap : h.scopedFreezeCnt + 1 < u16Max)
    (he1 : enterFrozenView h = .ok h1)
    (he2 : enterFrozenView h1 = .ok h2)
    (hx1 : h3 = exitFrozenView h2) :
    0 < h3.scopedFreezeCnt ∧ canInPlaceReuse h3 = false := by
  have hNotLe : ¬ (h.rcWord ≤ 0) := by omega
  have hNotMax1 : ¬ (h.scopedFreezeCnt ≥ u16Max) := by omega
  simp [enterFrozenView, hNotLe, hNotMax1] at he1
  subst he1
  have hNotMax2 : ¬ (h.scopedFreezeCnt + 1 ≥ u16Max) := by omega
  simp [enterFrozenView, hNotLe, hNotMax2] at he2
  subst he2
  simp [exitFrozenView, hNotLe] at hx1
  subst hx1
  have hPos : 0 < h.scopedFreezeCnt + 1 := Nat.succ_pos _
  exact ⟨hPos, frozen_view_blocks_reuse _ hPos⟩

theorem enter_exit_roundtrip (h h1 : PerceusHeader)
    (hLocal : 0 < h.rcWord) (hCap : h.scopedFreezeCnt < u16Max)
    (he : enterFrozenView h = .ok h1) :
    exitFrozenView h1 = h := by
  have hNotLe : ¬ (h.rcWord ≤ 0) := by omega
  have hNotMax : ¬ (h.scopedFreezeCnt ≥ u16Max) := by omega
  simp [enterFrozenView, hNotLe, hNotMax] at he
  subst he
  cases h
  simp [exitFrozenView, hNotLe]

/-! ## 3. `perceus_free_shell` Pre-Move Uniqueness & Acquire Fence Safety -/

structure ShellFreeAction where
  wasUniqueOrSeparated : Bool
  hadAcquireFence      : Bool
  rcAtFree             : Int
  scopedFreezeAtFree   : Nat
  deriving DecidableEq, Repr

def SafeShellFree (a : ShellFreeAction) : Prop :=
  a.wasUniqueOrSeparated = true ∧
  a.scopedFreezeAtFree = 0 ∧
  (a.rcAtFree = 1 ∨ (a.rcAtFree = -1 ∧ a.hadAcquireFence = true))

theorem atomic_shell_free_requires_acquire_fence (a : ShellFreeAction)
    (hSafe : SafeShellFree a) (hNeg : a.rcAtFree = -1) :
    a.hadAcquireFence = true := by
  rcases hSafe with ⟨_, _, h1 | ⟨_, hf⟩⟩
  · omega
  · exact hf

/-! ## 4. Place Trie 2-Bit Bitmap Join-Semilattice & Spec-Exact `dropPlan` -/

inductive InitState where
  | uninit    -- (0, 0)
  | moved     -- (0, 1)
  | live      -- (1, 0)
  | splitCond -- (1, 1)
  deriving DecidableEq, Repr

def InitState.join (a b : InitState) : InitState :=
  match a, b with
  | .uninit, x | x, .uninit => x
  | .moved, .moved => .moved
  | .live, .live => .live
  | _, _ => .splitCond

def InitState.joinAll (xs : List InitState) : InitState :=
  xs.foldl InitState.join .uninit

theorem initJoin_comm (a b : InitState) : a.join b = b.join a := by cases a <;> cases b <;> rfl
theorem initJoin_assoc (a b c : InitState) : (a.join b).join c = a.join (b.join c) := by
  cases a <;> cases b <;> cases c <;> rfl
theorem initJoin_idem (a : InitState) : a.join a = a := by cases a <;> rfl

theorem initJoinAll_splits_if_live_and_moved (xs : List InitState)
    (hL : .live ∈ xs) (hM : .moved ∈ xs) :
    InitState.joinAll xs = .splitCond := by
  have hFoldSplit : ∀ (l : List InitState), l.foldl InitState.join .splitCond = .splitCond := by
    intro l; induction l with
    | nil => rfl
    | cons x t ih =>
      have hx : InitState.splitCond.join x = .splitCond := by cases x <;> rfl
      simpa [List.foldl, hx] using ih
  have hAcc : ∀ (l : List InitState) (acc : InitState),
      (acc = .live ∨ .live ∈ l) → (acc = .moved ∨ .moved ∈ l) →
      l.foldl InitState.join acc = .splitCond := by
    intro l; induction l with
    | nil =>
      intro acc h1 h2
      rcases h1 with rfl | h1 <;> rcases h2 with h2 | h2 <;> simp at *
    | cons x t ih =>
      intro acc h1 h2
      simp only [List.foldl]
      cases hSplit : acc.join x with
      | splitCond => exact hFoldSplit t
      | uninit =>
        have hPair : acc = .uninit ∧ x = .uninit := by cases acc <;> cases x <;> simp_all [InitState.join]
        rcases hPair with ⟨rfl, rfl⟩
        apply ih .uninit <;> simp_all
      | live =>
        apply ih .live (Or.inl rfl)
        rcases h2 with rfl | h2
        · cases x <;> simp [InitState.join] at hSplit
        · rcases List.mem_cons.mp h2 with rfl | hMem
          · cases acc <;> simp [InitState.join] at hSplit
          · exact Or.inr hMem
      | moved =>
        apply ih .moved
        · rcases h1 with rfl | h1
          · cases x <;> simp [InitState.join] at hSplit
          · rcases List.mem_cons.mp h1 with rfl | hMem
            · cases acc <;> simp [InitState.join] at hSplit
            · exact Or.inr hMem
        · exact Or.inl rfl
  exact hAcc xs .uninit (Or.inr hL) (Or.inr hM)

inductive DropAction where
  | nop | staticDropWhole | condDropWhole | recurseFields
  deriving DecidableEq, Repr

/-- Spec-exact `03` §2.3 L71 rule: `.uninit`/`.moved` ALWAYS return `.nop`; `(1,1) ∧ ¬PartialMoved` uses Drop Flag. -/
def dropPlan (st : InitState) (partialMoved : Bool) : DropAction :=
  match st with
  | .uninit    => .nop
  | .moved     => .nop
  | .live      => if partialMoved then .recurseFields else .staticDropWhole
  | .splitCond => if partialMoved then .recurseFields else .condDropWhole

theorem uninit_and_moved_always_nop (pm : Bool) :
    dropPlan .uninit pm = .nop ∧ dropPlan .moved pm = .nop := ⟨rfl, rfl⟩

theorem partial_moved_split_never_whole_drops :
    dropPlan .splitCond true = .recurseFields := rfl

theorem intact_split_uses_drop_flag :
    dropPlan .splitCond false = .condDropWhole := rfl

/-! ## 5. Disjoint Fork-Join Linear Safety & Deterministic `Outcome4` Merge -/

inductive BranchOutcome where
  | ok | fail | cancel | halt
  deriving DecidableEq, Repr

def BranchOutcome.rank : BranchOutcome → Nat
  | .ok => 0 | .fail => 1 | .cancel => 2 | .halt => 3

def mergeStep (acc : Option (Nat × BranchOutcome)) (item : Nat × BranchOutcome) :
    Option (Nat × BranchOutcome) :=
  match acc with
  | none => some item
  | some (bIdx, bOut) =>
      if item.2.rank > bOut.rank then some item else some (bIdx, bOut)

def mergeIndexed : Nat → List BranchOutcome → Option (Nat × BranchOutcome) → Option (Nat × BranchOutcome)
  | _, [], acc => acc
  | idx, o :: rest, acc => mergeIndexed (idx + 1) rest (mergeStep acc (idx, o))

def mergeOutcomes (xs : List BranchOutcome) : Option (Nat × BranchOutcome) :=
  mergeIndexed 0 xs none

private theorem mergeIndexed_preserves_halt (idx : Nat) (xs : List BranchOutcome) (bIdx : Nat) :
    mergeIndexed idx xs (some (bIdx, .halt)) = some (bIdx, .halt) := by
  induction xs generalizing idx with
  | nil => rfl
  | cons o rest ih =>
    have hNoGt : ¬ (o.rank > BranchOutcome.halt.rank) := by cases o <;> decide
    simp only [mergeIndexed, mergeStep, hNoGt, ↓reduceIte]
    exact ih (idx + 1)

theorem mergeOutcomes_halt_dominates (xs : List BranchOutcome) (hHalt : .halt ∈ xs) :
    ∃ idx, mergeOutcomes xs = some (idx, .halt) := by
  have hGen : ∀ (start : Nat) (l : List BranchOutcome) (acc : Option (Nat × BranchOutcome)),
      (.halt ∈ l) → ∃ idx, mergeIndexed start l acc = some (idx, .halt) := by
    intro start l
    induction l generalizing start with
    | nil => intro _ h; cases h
    | cons o rest ih =>
      intro acc hMem
      simp only [mergeIndexed]
      cases acc with
      | none =>
        rcases List.mem_cons.mp hMem with rfl | hTail
        · exact ⟨start, mergeIndexed_preserves_halt (start + 1) rest start⟩
        · exact ih (start + 1) (some (start, o)) hTail
      | some p =>
        cases p with
        | mk bIdx bOut =>
          cases bOut with
          | halt =>
            have hNoGt : ¬ (o.rank > BranchOutcome.halt.rank) := by cases o <;> decide
            simp only [mergeStep, hNoGt, ↓reduceIte]
            exact ⟨bIdx, mergeIndexed_preserves_halt (start + 1) rest bIdx⟩
          | ok =>
            rcases List.mem_cons.mp hMem with rfl | hTail
            · have hGt : BranchOutcome.halt.rank > BranchOutcome.ok.rank := by decide
              simp only [mergeStep, hGt, ↓reduceIte]
              exact ⟨start, mergeIndexed_preserves_halt (start + 1) rest start⟩
            · exact ih (start + 1) (mergeStep (some (bIdx, .ok)) (start, o)) hTail
          | fail =>
            rcases List.mem_cons.mp hMem with rfl | hTail
            · have hGt : BranchOutcome.halt.rank > BranchOutcome.fail.rank := by decide
              simp only [mergeStep, hGt, ↓reduceIte]
              exact ⟨start, mergeIndexed_preserves_halt (start + 1) rest start⟩
            · exact ih (start + 1) (mergeStep (some (bIdx, .fail)) (start, o)) hTail
          | cancel =>
            rcases List.mem_cons.mp hMem with rfl | hTail
            · have hGt : BranchOutcome.halt.rank > BranchOutcome.cancel.rank := by decide
              simp only [mergeStep, hGt, ↓reduceIte]
              exact ⟨start, mergeIndexed_preserves_halt (start + 1) rest start⟩
            · exact ih (start + 1) (mergeStep (some (bIdx, .cancel)) (start, o)) hTail
  exact hGen 0 xs none hHalt

structure ForkJoinBranchSpec where
  hasUninterruptibleFFI : Bool
  splitsBufLease        : Bool
  returnsStrictZstNoCln : Bool
  canEmitNonOk          : Bool
  deriving DecidableEq, Repr

def ForkJoinGroupSafe (branches : List ForkJoinBranchSpec) : Prop :=
  (∀ b ∈ branches, b.hasUninterruptibleFFI = false) ∧
  (∀ b ∈ branches, b.splitsBufLease = false) ∧
  ((∃ b ∈ branches, b.returnsStrictZstNoCln = true) →
    ∀ s ∈ branches, s.canEmitNonOk = false)

theorem fork_join_strict_zst_forbids_any_sibling_non_ok
    (branches : List ForkJoinBranchSpec) (b s : ForkJoinBranchSpec)
    (hSafe : ForkJoinGroupSafe branches)
    (hb : b ∈ branches) (hs : s ∈ branches)
    (hz : b.returnsStrictZstNoCln = true) :
    s.canEmitNonOk = false :=
  hSafe.2.2 ⟨b, hb, hz⟩ s hs

end Gift.V1.MemoryPerceus
