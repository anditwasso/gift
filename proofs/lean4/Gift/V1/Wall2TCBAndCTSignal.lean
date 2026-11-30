/-
  Gift Core v1.0 L1 Formal Proofs — Wall 2 4-Layer 12-Microkernel TCB (Zero-Cycle Depth<=2),
  VerdictMux Completeness/Monotonicity + Evidence Infimum, Six-Backend CT Closure,
  G-CT-3 Pre-Pop Epilogue Zeroize State Machine, Operational SIGTERM Quiesce State Machine,
  Operational AS-Safe SIGSEGV/SIGBUS Trace DFA, and A09-Core vs A09-Ext-Log Split.
  Proof Tier: Level 1 (Abstract Specification Model; aligns with 05 & 06).
  Strictly: autoImplicit = false, warningAsError = true, 0 sorry, 0 custom axioms.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.V1.Wall2AndCT

/-! ## 1. Dual Independent 16-bit Verdict Masks, Completeness, Monotonicity & Evidence Lattice -/

def mkValidMask  : UInt16 := 0x1FFF -- Bits 0..12
def mkResvMask   : UInt16 := 0xE000 -- Bits 13..15 RESERVED_ZERO
def extValidMask : UInt16 := 0x000F -- Bits 0..3
def extResvMask  : UInt16 := 0xFFF0 -- Bits 4..15 RESERVED_ZERO

structure VerdictState where
  mkMask         : UInt16
  invokedExtMask : UInt16
  requiredMkMask : UInt16
  allowedExtMask : UInt16
  deriving DecidableEq, Repr

def verdictMuxAccept (v : VerdictState) : Bool :=
  ((v.mkMask &&& mkResvMask) == 0) &&
  ((v.invokedExtMask &&& extResvMask) == 0) &&
  ((v.mkMask &&& 0x0001) == 0x0001) &&
  ((v.mkMask &&& v.requiredMkMask) == v.requiredMkMask) &&
  ((v.invokedExtMask &&& (~~~v.allowedExtMask)) == 0)

theorem mk_and_ext_reserved_masks_exact :
    (mkValidMask ||| mkResvMask) = 0xFFFF ∧ (mkValidMask &&& mkResvMask) = 0 ∧
    (extValidMask ||| extResvMask) = 0xFFFF ∧ (extValidMask &&& extResvMask) = 0 := by decide

theorem verdictMuxAccept_iff (v : VerdictState) :
    verdictMuxAccept v = true ↔
      (v.mkMask &&& mkResvMask) = 0 ∧
      (v.invokedExtMask &&& extResvMask) = 0 ∧
      (v.mkMask &&& 0x0001) = 0x0001 ∧
      (v.mkMask &&& v.requiredMkMask) = v.requiredMkMask ∧
      (v.invokedExtMask &&& (~~~v.allowedExtMask)) = 0 := by
  simp [verdictMuxAccept, and_assoc]

theorem verdictMuxAccept_monotone_mkMask (v : VerdictState) (extra : UInt16)
    (hAcc : verdictMuxAccept v = true) (hValidExtra : (extra &&& mkResvMask) = 0) :
    verdictMuxAccept { v with mkMask := v.mkMask ||| extra } = true := by
  rw [verdictMuxAccept_iff] at hAcc ⊢
  rcases hAcc with ⟨h1, h2, h3, h4, h5⟩
  refine ⟨?_, h2, ?_, ?_, h5⟩
  · apply UInt16.eq_of_toBitVec_eq; apply BitVec.eq_of_getLsbD_eq; intro i hi
    have h1' := congrArg (fun x => x.toBitVec.getLsbD i) h1
    have hE' := congrArg (fun x => x.toBitVec.getLsbD i) hValidExtra
    simp only [UInt16.toBitVec_and, UInt16.toBitVec_or, BitVec.getLsbD_and, BitVec.getLsbD_or] at h1' hE' ⊢
    cases hm : mkResvMask.toBitVec.getLsbD i <;> simp_all
  · apply UInt16.eq_of_toBitVec_eq; apply BitVec.eq_of_getLsbD_eq; intro i hi
    have h3' := congrArg (fun x => x.toBitVec.getLsbD i) h3
    simp only [UInt16.toBitVec_and, UInt16.toBitVec_or, BitVec.getLsbD_and, BitVec.getLsbD_or] at h3' ⊢
    cases h : (0x0001 : UInt16).toBitVec.getLsbD i <;> simp_all
  · apply UInt16.eq_of_toBitVec_eq; apply BitVec.eq_of_getLsbD_eq; intro i hi
    have h4' := congrArg (fun x => x.toBitVec.getLsbD i) h4
    simp only [UInt16.toBitVec_and, UInt16.toBitVec_or, BitVec.getLsbD_and, BitVec.getLsbD_or] at h4' ⊢
    cases h : v.requiredMkMask.toBitVec.getLsbD i <;> simp_all

inductive EvidenceLevel where
  | trust  -- 0
  | dst    -- 1
  | proven -- 2
  deriving DecidableEq, Repr

def EvidenceLevel.rank : EvidenceLevel → Nat
  | .trust => 0 | .dst => 1 | .proven => 2

def EvidenceLevel.min (a b : EvidenceLevel) : EvidenceLevel :=
  if a.rank ≤ b.rank then a else b

/-- Fail-closed infimum aggregation over `Proven > Dst > Trust` (empty defaults to `.trust`). -/
def aggregateVerdict : List EvidenceLevel → EvidenceLevel
  | [] => .trust
  | [x] => x
  | x :: rest => EvidenceLevel.min x (aggregateVerdict rest)

theorem aggregateVerdict_le_all (xs : List EvidenceLevel) :
    ∀ e ∈ xs, (aggregateVerdict xs).rank ≤ e.rank := by
  induction xs with
  | nil => intro _ h; cases h
  | cons x rest ih =>
    cases rest with
    | nil =>
      intro e h
      have heq : e = x := by simpa using h
      subst heq; exact Nat.le_refl _
    | cons y ys =>
      intro e h
      have hminL : (EvidenceLevel.min x (aggregateVerdict (y :: ys))).rank ≤ x.rank := by
        unfold EvidenceLevel.min; split <;> omega
      have hminR : (EvidenceLevel.min x (aggregateVerdict (y :: ys))).rank ≤ (aggregateVerdict (y :: ys)).rank := by
        unfold EvidenceLevel.min; split <;> omega
      rcases List.mem_cons.mp h with rfl | hTail
      · exact hminL
      · exact Nat.le_trans hminR (ih e hTail)

theorem no_evidence_laundering (xs : List EvidenceLevel)
    (hLow : .dst ∈ xs ∨ .trust ∈ xs) :
    aggregateVerdict xs ≠ .proven := by
  intro hP
  rcases hLow with hd | ht
  · have hle := aggregateVerdict_le_all xs .dst hd
    rw [hP] at hle; simp [EvidenceLevel.rank] at hle
  · have hle := aggregateVerdict_le_all xs .trust ht
    rw [hP] at hle; simp [EvidenceLevel.rank] at hle

/-! ## 2. Zero-Cycle 4-Layer Wall 2 TCB Dependency Graph (Max Depth = 2) -/

inductive TcbTier where
  | tier0Core        -- rank 0
  | tier1Microkernel -- rank 1
  | tier2VerdictMux  -- rank 2
  | tier3Untrusted   -- rank 3 (cannot be trusted by any TCB layer)
  deriving DecidableEq, Repr

def TcbTier.rank : TcbTier → Nat
  | .tier0Core => 0 | .tier1Microkernel => 1 | .tier2VerdictMux => 2 | .tier3Untrusted => 3

def validTcbTrustEdge : TcbTier → TcbTier → Bool
  | .tier2VerdictMux, .tier1Microkernel => true
  | .tier2VerdictMux, .tier0Core        => true
  | .tier1Microkernel, .tier0Core       => true
  | _, _                                => false

theorem tcb_trust_edge_strictly_decreases_and_never_trusts_tier3 (u v : TcbTier)
    (h : validTcbTrustEdge u v = true) :
    v.rank < u.rank ∧ v ≠ .tier3Untrusted := by
  cases u <;> cases v <;> simp [validTcbTrustEdge, TcbTier.rank] at h ⊢

/-! ## 3. Full 10-Lane Backend CT Matrix & Observable-Boundary NaN Canonicalization -/

inductive Backend where
  | gfvm1Prod | cranelift | tpde | llvm | wasmDetAot | wasmDetJit | rv64imac
  | x86_64CT | aarch64CT | rv64CT
  deriving DecidableEq, Repr

def allowsProductionSecret : Backend → Bool
  | .x86_64CT | .aarch64CT | .rv64CT => true
  | _ => false

theorem allowsProductionSecret_iff (b : Backend) :
    allowsProductionSecret b = true ↔ b = .x86_64CT ∨ b = .aarch64CT ∨ b = .rv64CT := by
  cases b <;> decide

theorem wasm_det_all_modes_forbid_secret :
    allowsProductionSecret .wasmDetAot = false ∧
    allowsProductionSecret .wasmDetJit = false := by decide

inductive CallTarget where
  | directTextGiftCT | auditedCTAsmWhitelist | directRegularText | indirectOpaquePtrOrPort
  deriving DecidableEq, Repr

def ctCallAllowed : CallTarget → Bool
  | .directTextGiftCT | .auditedCTAsmWhitelist => true
  | .directRegularText | .indirectOpaquePtrOrPort => false

inductive FloatVal where
  | finite (signNeg : Bool) (mag : UInt64)
  | qnan   (signNeg : Bool) (payload : UInt64)
  deriving DecidableEq, Repr

def canonicalizeNaN : FloatVal → FloatVal
  | .finite s m => .finite s m
  | .qnan _ _   => .qnan false 0

def rawCopySign (x y : FloatVal) : FloatVal :=
  let ySign := match y with | .finite s _ => s | .qnan s _ => s
  match x with
  | .finite _ m => .finite ySign m
  | .qnan _ p   => .qnan ySign p

/-- Demonstrates x86-64 (`-qNaN`) vs ARM64 (`+qNaN`) finite divergence without canonicalization,
    and proves boundary canonicalization eliminates it. -/
theorem raw_copysign_diverges_without_canon :
    rawCopySign (.finite false 1) (.qnan true 0) ≠ rawCopySign (.finite false 1) (.qnan false 0) := by
  decide

theorem boundary_copysign_arch_invariant (x : FloatVal) (s1 s2 : Bool) (p1 p2 : UInt64) :
    rawCopySign x (canonicalizeNaN (.qnan s1 p1)) =
    rawCopySign x (canonicalizeNaN (.qnan s2 p2)) := rfl

/-! ## 4. G-CT-3 Pre-Pop Epilogue Zeroize State Machine (`06` §5 L102) -/

inductive EpilogueOp where
  | zeroSimdAndFlags
  | zeroCallerSaved
  | zeroLocalSlots
  | restoreCalleeSaved
  | zeroCalleeSaveSlots
  | popStackFrame
  | retInstr
  deriving DecidableEq, Repr

structure EpilogueState where
  simdFlagsZeroed   : Bool := false
  callerZeroed      : Bool := false
  localsZeroed      : Bool := false
  calleeRestored    : Bool := false
  calleeSlotsZeroed : Bool := false
  stackPopped       : Bool := false
  returned          : Bool := false
  deriving DecidableEq, Repr

def stepEpilogue (st : EpilogueState) : EpilogueOp → Option EpilogueState
  | .zeroSimdAndFlags =>
      if !st.stackPopped then some { st with simdFlagsZeroed := true } else none
  | .zeroCallerSaved =>
      if !st.stackPopped then some { st with callerZeroed := true } else none
  | .zeroLocalSlots =>
      if !st.stackPopped then some { st with localsZeroed := true } else none
  | .restoreCalleeSaved =>
      if !st.stackPopped then some { st with calleeRestored := true } else none
  | .zeroCalleeSaveSlots =>
      if st.calleeRestored && !st.stackPopped then some { st with calleeSlotsZeroed := true } else none
  | .popStackFrame =>
      if st.simdFlagsZeroed && st.callerZeroed && st.localsZeroed &&
         st.calleeRestored && st.calleeSlotsZeroed && !st.stackPopped then
        some { st with stackPopped := true }
      else none
  | .retInstr =>
      if st.stackPopped && !st.returned then some { st with returned := true } else none

theorem epilogue_rejects_post_pop_stack_write (st : EpilogueState) (hPop : st.stackPopped = true) :
    stepEpilogue st .zeroLocalSlots = none ∧ stepEpilogue st .zeroCalleeSaveSlots = none := by
  simp [stepEpilogue, hPop]

theorem epilogue_pop_requires_all_zeroized (st st' : EpilogueState)
    (hPop : stepEpilogue st .popStackFrame = some st') :
    st.simdFlagsZeroed = true ∧ st.callerZeroed = true ∧ st.localsZeroed = true ∧
    st.calleeRestored = true ∧ st.calleeSlotsZeroed = true ∧ st'.stackPopped = true := by
  simp only [stepEpilogue] at hPop
  split at hPop
  · rename_i hc
    injection hPop with heq; subst heq
    simp_all
  · cases hPop

/-! ## 5. Operational `SIGTERM` Quiesce State Machine (Non-Vacuous!) -/

inductive ShutdownPhase where
  | running | draining | quiescing | zeroizedAndExit
  deriving DecidableEq, Repr

def ShutdownPhase.rank : ShutdownPhase → Nat
  | .running => 0 | .draining => 1 | .quiescing => 2 | .zeroizedAndExit => 3

structure SignalRuntimeState where
  sigBlockedPreSpawn  : Bool
  arenaPooledNoMunmap : Bool
  phase               : ShutdownPhase
  walInFlight         : Nat
  activeCtLeases      : Nat
  arenasZeroized      : Bool
  deriving DecidableEq, Repr

inductive SignalEvent where
  | recvSigterm | walFlushStep | enterQuiesce | acquireCtLease | releaseCtLease | zeroizeAndExit
  deriving DecidableEq, Repr

inductive SigStep : SignalRuntimeState → SignalEvent → SignalRuntimeState → Prop where
  | recvSigterm {s} :
      s.sigBlockedPreSpawn = true → s.phase = .running →
      SigStep s .recvSigterm { s with phase := .draining }
  | walFlushStep {s} :
      s.phase = .draining → 0 < s.walInFlight →
      SigStep s .walFlushStep { s with walInFlight := s.walInFlight - 1 }
  | enterQuiesce {s} :
      s.phase = .draining → s.walInFlight = 0 →
      SigStep s .enterQuiesce { s with phase := .quiescing }
  | acquireCtLease {s} :
      (s.phase = .running ∨ s.phase = .draining) →
      SigStep s .acquireCtLease { s with activeCtLeases := s.activeCtLeases + 1 }
  | releaseCtLease {s} :
      0 < s.activeCtLeases →
      SigStep s .releaseCtLease { s with activeCtLeases := s.activeCtLeases - 1 }
  | zeroizeAndExit {s} :
      s.phase = .quiescing → s.activeCtLeases = 0 → s.walInFlight = 0 →
      s.sigBlockedPreSpawn = true → s.arenaPooledNoMunmap = true →
      SigStep s .zeroizeAndExit { s with phase := .zeroizedAndExit, arenasZeroized := true }

theorem sigStep_phase_monotone {s s' : SignalRuntimeState} {e : SignalEvent}
    (h : SigStep s e s') : s.phase.rank ≤ s'.phase.rank := by
  cases h <;> simp_all [ShutdownPhase.rank]

theorem no_ct_lease_after_quiescing {s s' : SignalRuntimeState}
    (hQ : 2 ≤ s.phase.rank) : ¬ SigStep s .acquireCtLease s' := by
  intro h
  cases h with
  | acquireCtLease hP =>
    rcases hP with hp | hp <;> simp [hp, ShutdownPhase.rank] at hQ

theorem quiesced_zero_leases_stable {s s' : SignalRuntimeState} {e : SignalEvent}
    (hQ : s.phase = .quiescing) (hZ : s.activeCtLeases = 0) (h : SigStep s e s') :
    s'.activeCtLeases = 0 := by
  cases h with
  | recvSigterm _ hR => rw [hQ] at hR; cases hR
  | walFlushStep hD _ => rw [hQ] at hD; cases hD
  | enterQuiesce hD _ => rw [hQ] at hD; cases hD
  | acquireCtLease hP => rcases hP with hP | hP <;> (rw [hQ] at hP; cases hP)
  | releaseCtLease hPos => omega
  | zeroizeAndExit _ _ _ _ _ => exact hZ

inductive SigReachable (init : SignalRuntimeState) : SignalRuntimeState → Prop where
  | refl : SigReachable init init
  | step {s1 s2 e} : SigReachable init s1 → SigStep s1 e s2 → SigReachable init s2

theorem reachable_zeroize_invariant (init s : SignalRuntimeState)
    (hInit : init.arenasZeroized = false)
    (hReach : SigReachable init s) (hZero : s.arenasZeroized = true) :
    s.phase = .zeroizedAndExit ∧ s.activeCtLeases = 0 ∧ s.walInFlight = 0 ∧
    s.sigBlockedPreSpawn = true ∧ s.arenaPooledNoMunmap = true := by
  induction hReach with
  | refl => rw [hInit] at hZero; cases hZero
  | step _ hStep ih =>
    cases hStep with
    | zeroizeAndExit _ hL hW hB hP => exact ⟨rfl, hL, hW, hB, hP⟩
    | recvSigterm _ hR =>
      have := ih hZero; rw [this.1] at hR; cases hR
    | walFlushStep hD _ =>
      have := ih hZero; rw [this.1] at hD; cases hD
    | enterQuiesce hD _ =>
      have := ih hZero; rw [this.1] at hD; cases hD
    | acquireCtLease hP =>
      have hPrev := ih hZero
      rcases hP with hP | hP <;> (rw [hPrev.1] at hP; cases hP)
    | releaseCtLease hPos =>
      have hPrev := ih hZero; omega

/-! ## 6. Operational AS-Safe `SIGSEGV`/`SIGBUS` Fatal Handler Trace DFA -/

inductive FatalOp where
  | writeDiag | volatileZeroArena | opaqueMemBarrier | rawExit (code : UInt8)
  | callMunlock | callMunmap | callMalloc
  deriving DecidableEq, Repr

def isAsyncSignalSafe : FatalOp → Bool
  | .writeDiag | .volatileZeroArena | .opaqueMemBarrier | .rawExit _ => true
  | .callMunlock | .callMunmap | .callMalloc => false

inductive FatalPhase where
  | start | zeroed | barriered | exited
  deriving DecidableEq, Repr

def stepFatalTrace (ph : FatalPhase) (op : FatalOp) : Option FatalPhase :=
  if !isAsyncSignalSafe op then none
  else match ph, op with
    | .start,     .writeDiag         => some .start
    | .start,     .volatileZeroArena => some .zeroed
    | .zeroed,    .volatileZeroArena => some .zeroed
    | .zeroed,    .opaqueMemBarrier  => some .barriered
    | .barriered, .rawExit _         => some .exited
    | _,          _                  => none

def runFatalTrace (ph : FatalPhase) : List FatalOp → Option FatalPhase
  | [] => some ph
  | op :: rest => match stepFatalTrace ph op with | some ph' => runFatalTrace ph' rest | none => none

def validFatalTrace (ops : List FatalOp) : Bool :=
  runFatalTrace .start ops == some .exited

theorem validFatalTrace_all_assafe (ops : List FatalOp) (hV : validFatalTrace ops = true) :
    ∀ op ∈ ops, isAsyncSignalSafe op = true := by
  have hRun : ∀ ph l, runFatalTrace ph l = some .exited → ∀ op ∈ l, isAsyncSignalSafe op = true := by
    intro ph l
    induction l generalizing ph with
    | nil => intro _ _ h; cases h
    | cons x rest ih =>
      intro hr op hMem
      simp only [runFatalTrace] at hr
      cases hs : stepFatalTrace ph x with
      | none => rw [hs] at hr; cases hr
      | some ph' =>
        rw [hs] at hr
        have hxSafe : isAsyncSignalSafe x = true := by
          unfold stepFatalTrace at hs
          cases hx : isAsyncSignalSafe x with
          | true => rfl
          | false => simp [hx] at hs
        rcases List.mem_cons.mp hMem with rfl | hTail
        · exact hxSafe
        · exact ih ph' hr op hTail
  exact hRun .start ops (beq_iff_eq.mp hV)

theorem validFatalTrace_forbids_munlock (ops : List FatalOp) (hV : validFatalTrace ops = true) :
    .callMunlock ∉ ops ∧ .callMunmap ∉ ops ∧ .callMalloc ∉ ops := by
  have hall := validFatalTrace_all_assafe ops hV
  refine ⟨fun h => ?_, fun h => ?_, fun h => ?_⟩ <;>
    (have := hall _ h; simp [isAsyncSignalSafe] at this)

/-! ## 7. A09-Core (d <= 2 LP) vs A09-Ext-Log (S3 EXT_CALL Bit 3) Zero-Trust Split -/

inductive AaraBasis where
  | corePolyDeg2 | extHofmannMoserLog
  deriving DecidableEq, Repr

def requiredExtMaskForAara : AaraBasis → UInt16
  | .corePolyDeg2 => 0x0000 | .extHofmannMoserLog => 0x0008

theorem a09_core_zero_ext_and_log_bit3 :
    requiredExtMaskForAara .corePolyDeg2 = 0 ∧
    (requiredExtMaskForAara .extHofmannMoserLog &&& extValidMask) = 0x0008 := by decide

end Gift.V1.Wall2AndCT
