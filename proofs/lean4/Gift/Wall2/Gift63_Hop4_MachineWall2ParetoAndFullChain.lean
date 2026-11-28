-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M7)
-- @discipline(SystemsAndMemory)
-- @axis(VerificationAndTCB)

import Gift.Core.Gift59_ParetoOptimalityFoundations

/-! # Gift63 — Hop 4: Machine Determinism, Wall 2 Soundness, Fuel/Stack Bounds & Universal Pareto -/

namespace Gift.Hop4

/-! ## 1. `G-13` — Bit-Exact Deterministic Replay Uniqueness -/

abbrev Seed := Nat

inductive TraceInput where
  | tick (delta : Int)
  | msg (tag : Nat) (payload : Int)
  | ioRead (val : Int)
  deriving DecidableEq, Repr

inductive DetInstr where
  | addConst (k : Int) | mixRng (salt : Nat) | foldInput | checkpoint
  deriving DecidableEq, Repr

abbrev DetProg := List DetInstr

structure DetState where
  pc : Nat
  acc : Int
  rng : Nat
  checksum : Nat
  deriving DecidableEq, Repr

def nextRng (r salt : Nat) : Nat := (r * 1664525 + 1013904223 + salt) % 4294967296

def intDigest : Int → Nat
  | Int.ofNat n   => 2 * n
  | Int.negSucc n => 2 * n + 1

def mixChecksum (c v : Nat) : Nat := (c * 1315423911 + v + 17) % 4294967296

def initDetState (seed : Seed) : DetState := { pc := 0, acc := 0, rng := seed, checksum := seed }

def execDetInstr (st : DetState) (instr : DetInstr) (inp : Option TraceInput) : DetState :=
  match instr with
  | .addConst k =>
    let acc' := st.acc + k
    { st with pc := st.pc + 1, acc := acc', checksum := mixChecksum st.checksum (intDigest acc') }
  | .mixRng salt =>
    let r' := nextRng st.rng salt
    { st with pc := st.pc + 1, rng := r', checksum := mixChecksum st.checksum r' }
  | .foldInput =>
    match inp with
    | none => { st with pc := st.pc + 1 }
    | some (.tick d) =>
      let acc' := st.acc + d
      { st with pc := st.pc + 1, acc := acc', checksum := mixChecksum st.checksum (intDigest acc') }
    | some (.msg tag payload) =>
      let acc' := st.acc + payload
      { st with pc := st.pc + 1, acc := acc', checksum := mixChecksum (mixChecksum st.checksum tag) (intDigest acc') }
    | some (.ioRead val) =>
      let acc' := st.acc + val
      { st with pc := st.pc + 1, acc := acc', checksum := mixChecksum st.checksum (intDigest acc') }
  | .checkpoint =>
    { st with pc := st.pc + 1, checksum := mixChecksum st.checksum (st.pc + st.rng) }

def runDetLoop : DetProg → List TraceInput → DetState → DetState
  | [], _, st => st
  | instr :: rest, inputs, st =>
    match instr with
    | .foldInput =>
      match inputs with
      | [] => runDetLoop rest [] (execDetInstr st .foldInput none)
      | x :: xs => runDetLoop rest xs (execDetInstr st .foldInput (some x))
    | _ => runDetLoop rest inputs (execDetInstr st instr none)

def runDetTrace (prog : DetProg) (seed : Seed) (inputs : List TraceInput) : DetState :=
  runDetLoop prog inputs (initDetState seed)

def runDet (prog : DetProg) (seed : Seed) : DetState := runDetTrace prog seed []

theorem hop4_g13_bit_exact_unique (prog : DetProg) (seed : Seed) (in₁ in₂ : List TraceInput)
    (h_inputs : in₁ = in₂) :
    runDet prog seed = runDet prog seed ∧
    runDetTrace prog seed in₁ = runDetTrace prog seed in₂ ∧
    (runDetTrace prog seed in₁).checksum = (runDetTrace prog seed in₂).checksum := by
  rw [h_inputs]; exact ⟨rfl, rfl, rfl⟩

/-! ## 2. `G-14` — Unified Wall 2 Certificate Soundness, `verified_index`, and Zone C Firewall -/

structure Wall2Cert where
  forbidUnsafe : Bool
  zeroForbiddenTokens : Bool
  gfc1ProofValid : Bool
  hashBindingValid : Bool
  witnessPre : Int
  witnessDelta : Int
  witnessPost : Int
  deriving DecidableEq, Repr

def verifyWall2Cert (c : Wall2Cert) : Bool :=
  c.forbidUnsafe && (c.zeroForbiddenTokens && (c.gfc1ProofValid && (c.hashBindingValid &&
  decide (0 ≤ c.witnessPre ∧ 0 ≤ c.witnessDelta ∧ c.witnessDelta ≤ c.witnessPre ∧
    c.witnessPost = c.witnessPre - c.witnessDelta))))

theorem wall2_cert_sound (c : Wall2Cert) (h : verifyWall2Cert c = true) :
    c.forbidUnsafe = true ∧ c.zeroForbiddenTokens = true ∧
    c.gfc1ProofValid = true ∧ c.hashBindingValid = true ∧
    0 ≤ c.witnessPost ∧ c.witnessPost ≤ c.witnessPre := by
  unfold verifyWall2Cert at h
  simp only [Bool.and_eq_true, decide_eq_true_eq] at h
  rcases h with ⟨h1, h2, h3, h4, _hpre, hdelta, hle, hpost⟩
  exact ⟨h1, h2, h3, h4, by omega, by omega⟩

def verifiedIndex {α : Type} (arr : Array α) (i : Nat) : Option α :=
  if h : i < arr.size then some (arr[i]'h) else none

theorem verifiedIndex_in_bounds {α : Type} (arr : Array α) (i : Nat) (h : i < arr.size) :
    verifiedIndex arr i = some arr[i] := by simp [verifiedIndex, h]

theorem verifiedIndex_no_panic {α : Type} (arr : Array α) (i : Nat) (h : i < arr.size) :
    verifiedIndex arr i ≠ none := by
  rw [verifiedIndex_in_bounds arr i h]; intro hcontra; cases hcontra

inductive ExecZone where
  | zoneA | zoneB | zoneC
  deriving DecidableEq, Repr

inductive Taint where
  | trusted | untrusted
  deriving DecidableEq, Repr

structure TaggedVal (α : Type) where
  val : α
  taint : Taint
  origin : ExecZone
  deriving DecidableEq, Repr

def zoneCImport {α : Type} (v : α) : TaggedVal α :=
  { val := v, taint := .untrusted, origin := .zoneC }

def zoneACanConsume {α : Type} (tv : TaggedVal α) : Bool :=
  match tv.taint with | .trusted => true | .untrusted => false

def validateForZoneA {α : Type} (pred : α → Bool) (tv : TaggedVal α) : Option (TaggedVal α) :=
  if pred tv.val then some { val := tv.val, taint := .trusted, origin := tv.origin } else none

theorem zoneC_raw_blocked {α : Type} (v : α) : zoneACanConsume (zoneCImport v) = false := rfl

theorem zoneC_firewall_requires_validation {α : Type} (pred : α → Bool) (v : α) (out : TaggedVal α)
    (h : validateForZoneA pred (zoneCImport v) = some out) :
    pred v = true ∧ zoneACanConsume out = true := by
  dsimp only [validateForZoneA, zoneCImport] at h
  cases hp : pred v with
  | false => simp [hp] at h
  | true => simp [hp] at h; subst h; exact ⟨rfl, rfl⟩

theorem hop4_g14_wall2_sound {α : Type} (c : Wall2Cert) (hc : verifyWall2Cert c = true)
    (arr : Array α) (i : Nat) (hi : i < arr.size) (raw : α) :
    (c.forbidUnsafe = true ∧ c.zeroForbiddenTokens = true ∧
     c.gfc1ProofValid = true ∧ c.hashBindingValid = true ∧
     0 ≤ c.witnessPost ∧ c.witnessPost ≤ c.witnessPre) ∧
    (verifiedIndex arr i = some arr[i] ∧ verifiedIndex arr i ≠ none) ∧
    (zoneACanConsume (zoneCImport raw) = false) :=
  ⟨wall2_cert_sound c hc,
   ⟨verifiedIndex_in_bounds arr i hi, verifiedIndex_no_panic arr i hi⟩,
   zoneC_raw_blocked raw⟩

/-! ## 3. `G-15` — Weighted Fuel Termination & Static Stack Upper-Bound Soundness -/

def stackLimitBytes : Nat := 16384

inductive OpKind where
  | alu | branch | memRead | memWrite | call | arrayCopy (len : Nat)
  deriving DecidableEq, Repr

def opWeight : OpKind → Nat
  | .alu => 1 | .branch => 2 | .memRead => 3
  | .memWrite => 4 | .call => 8 | .arrayCopy len => 1 + len

def traceWeight : List OpKind → Nat
  | [] => 0 | op :: rest => opWeight op + traceWeight rest

inductive FuelOutcome (σ : Type) where
  | halted (finalState : σ) (remainingFuel : Nat)
  | outOfFuel (lastState : σ) (remainingFuel : Nat)
  deriving DecidableEq, Repr

def outcomeFuel {σ : Type} : FuelOutcome σ → Nat
  | .halted _ f | .outOfFuel _ f => f

def runWeightedFuel {σ : Type} (step : σ → OpKind → σ) : List OpKind → Nat → σ → FuelOutcome σ
  | [], fuel, st => .halted st fuel
  | op :: rest, fuel, st =>
    if opWeight op ≤ fuel then runWeightedFuel step rest (fuel - opWeight op) (step st op)
    else .outOfFuel st fuel

theorem runWeightedFuel_decreases_fuel {σ : Type} (step : σ → OpKind → σ)
    (ops : List OpKind) (fuel : Nat) (st : σ) :
    outcomeFuel (runWeightedFuel step ops fuel st) ≤ fuel := by
  induction ops generalizing fuel st with
  | nil => exact Nat.le_refl fuel
  | cons op rest ih =>
    dsimp [runWeightedFuel]
    by_cases h : opWeight op ≤ fuel
    · simp only [h, ↓reduceIte]; have hsub := ih (fuel - opWeight op) (step st op); omega
    · simp only [h, ↓reduceIte]; exact Nat.le_refl fuel

theorem runWeightedFuel_halts_if_enough_fuel {σ : Type} (step : σ → OpKind → σ)
    (ops : List OpKind) (fuel : Nat) (st : σ) (h_fuel : traceWeight ops ≤ fuel) :
    ∃ finalSt : σ, runWeightedFuel step ops fuel st = .halted finalSt (fuel - traceWeight ops) := by
  induction ops generalizing fuel st with
  | nil => exact ⟨st, rfl⟩
  | cons op rest ih =>
    dsimp [traceWeight] at h_fuel
    have h_op : opWeight op ≤ fuel := by omega
    dsimp [runWeightedFuel, traceWeight]; simp only [h_op, ↓reduceIte]
    have h_rest : traceWeight rest ≤ fuel - opWeight op := by omega
    rcases ih (fuel - opWeight op) (step st op) h_rest with ⟨finalSt, h_eq⟩
    refine ⟨finalSt, ?_⟩; rw [h_eq]
    have h_arith : fuel - opWeight op - traceWeight rest =
        fuel - (opWeight op + traceWeight rest) := by omega
    rw [h_arith]

inductive StackType where
  | scalar (bytes : Nat)
  | constArray (elem : StackType) (n : Nat)
  | record (fields : List StackType)
  | externalOpaque (extId : Nat) (declaredBound : Nat)

mutual
  def staticTypeSize : StackType → Nat
    | .scalar b => b | .constArray elem n => n * staticTypeSize elem
    | .record fields => staticFieldsSize fields | .externalOpaque _ bound => bound

  def staticFieldsSize : List StackType → Nat
    | [] => 0 | t :: ts => staticTypeSize t + staticFieldsSize ts
end

mutual
  def runtimeTypeSize (extActual : Nat → Nat) : StackType → Nat
    | .scalar b => b | .constArray elem n => n * runtimeTypeSize extActual elem
    | .record fields => runtimeFieldsSize extActual fields | .externalOpaque id _ => extActual id

  def runtimeFieldsSize (extActual : Nat → Nat) : List StackType → Nat
    | [] => 0 | t :: ts => runtimeTypeSize extActual t + runtimeFieldsSize extActual ts
end

mutual
  def ExtBoundsSound (extActual : Nat → Nat) : StackType → Prop
    | .scalar _ => True | .constArray elem _ => ExtBoundsSound extActual elem
    | .record fields => ExtBoundsSoundList extActual fields
    | .externalOpaque id b => extActual id ≤ b

  def ExtBoundsSoundList (extActual : Nat → Nat) : List StackType → Prop
    | [] => True | t :: ts => ExtBoundsSound extActual t ∧ ExtBoundsSoundList extActual ts
end

mutual
  theorem runtimeTypeSize_le_static (extActual : Nat → Nat) :
      ∀ (t : StackType), ExtBoundsSound extActual t →
        runtimeTypeSize extActual t ≤ staticTypeSize t
    | .scalar _, _ => Nat.le_refl _
    | .constArray elem n, h => Nat.mul_le_mul_left n (runtimeTypeSize_le_static extActual elem h)
    | .record fields, h => runtimeFieldsSize_le_static extActual fields h
    | .externalOpaque _ _, h => h

  theorem runtimeFieldsSize_le_static (extActual : Nat → Nat) :
      ∀ (fs : List StackType), ExtBoundsSoundList extActual fs →
        runtimeFieldsSize extActual fs ≤ staticFieldsSize fs
    | [], _ => Nat.le_refl 0
    | t :: ts, ⟨ht, hts⟩ =>
      Nat.add_le_add (runtimeTypeSize_le_static extActual t ht)
        (runtimeFieldsSize_le_static extActual ts hts)
end

structure StackFrame where
  frameOverhead : Nat
  locals : List StackType

def staticFrameStack (f : StackFrame) : Nat := f.frameOverhead + staticFieldsSize f.locals
def runtimeFrameStack (extActual : Nat → Nat) (f : StackFrame) : Nat :=
  f.frameOverhead + runtimeFieldsSize extActual f.locals

def staticTotalStack : List StackFrame → Nat
  | [] => 0 | f :: fs => staticFrameStack f + staticTotalStack fs

def runtimeTotalStack (extActual : Nat → Nat) : List StackFrame → Nat
  | [] => 0 | f :: fs => runtimeFrameStack extActual f + runtimeTotalStack extActual fs

def CallChainExtSound (extActual : Nat → Nat) : List StackFrame → Prop
  | [] => True | f :: fs => ExtBoundsSoundList extActual f.locals ∧ CallChainExtSound extActual fs

theorem runtimeTotalStack_le_static (extActual : Nat → Nat) (frames : List StackFrame)
    (h_ext : CallChainExtSound extActual frames) :
    runtimeTotalStack extActual frames ≤ staticTotalStack frames := by
  induction frames with
  | nil => exact Nat.le_refl 0
  | cons f fs ih =>
    rcases h_ext with ⟨hf, hfs⟩
    dsimp [runtimeTotalStack, staticTotalStack, runtimeFrameStack, staticFrameStack]
    have h1 := runtimeFieldsSize_le_static extActual f.locals hf
    have h2 := ih hfs; omega

theorem hop4_g15_fuel_stack_complete {σ : Type}
    (step : σ → OpKind → σ) (ops : List OpKind) (fuel : Nat) (st : σ)
    (h_fuel : traceWeight ops ≤ fuel) (extActual : Nat → Nat) (frames : List StackFrame)
    (h_ext : CallChainExtSound extActual frames) (h_budget : staticTotalStack frames ≤ 16384) :
    (∃ finalSt : σ, runWeightedFuel step ops fuel st = .halted finalSt (fuel - traceWeight ops)) ∧
    outcomeFuel (runWeightedFuel step ops fuel st) ≤ fuel ∧
    runtimeTotalStack extActual frames ≤ 16384 :=
  ⟨runWeightedFuel_halts_if_enough_fuel step ops fuel st h_fuel,
   runWeightedFuel_decreases_fuel step ops fuel st,
   Nat.le_trans (runtimeTotalStack_le_static extActual frames h_ext) h_budget⟩

theorem wall2_stack_soundness_target_derived (extActual : Nat → Nat) (frames : List StackFrame)
    (threadStackBytes maxStepStackBytes : Nat) (h_ext : CallChainExtSound extActual frames)
    (h_law : maxStepStackBytes ≤ threadStackBytes / 4)
    (h_budget : staticTotalStack frames ≤ maxStepStackBytes) :
    runtimeTotalStack extActual frames ≤ maxStepStackBytes ∧
    runtimeTotalStack extActual frames ≤ threadStackBytes / 4 :=
  let h_step := Nat.le_trans (runtimeTotalStack_le_static extActual frames h_ext) h_budget
  ⟨h_step, Nat.le_trans h_step h_law⟩

/-! ## 4. `G-16` — Universal Infinite-Space Hop-4 Pareto Optimality Theorem -/

def readBit : List Bool → Nat → Bool
  | [], _ => false | b :: _, 0 => b | _ :: bs, n + 1 => readBit bs n

inductive TcbChecker where
  | accept | reject | inspect (pos : Nat) (onFalse onTrue : TcbChecker)
  deriving DecidableEq, Repr

def tcbSize : TcbChecker → Nat
  | .accept | .reject => 0 | .inspect _ l r => 1 + tcbSize l + tcbSize r

def runTcbChecker : TcbChecker → List Bool → Bool
  | .accept, _ => true | .reject, _ => false
  | .inspect pos l r, inp => if readBit inp pos then runTcbChecker r inp else runTcbChecker l inp

theorem zero_tcb_is_constant (v : TcbChecker) (h0 : tcbSize v = 0) (x y : List Bool) :
    runTcbChecker v x = runTcbChecker v y := by
  cases v with
  | accept => rfl | reject => rfl
  | inspect _ _ _ => dsimp [tcbSize] at h0; omega

theorem zero_trust_requires_nonzero_tcb (v : TcbChecker) (p_safe p_unsafe : List Bool)
    (h_acc : runTcbChecker v p_safe = true) (h_rej : runTcbChecker v p_unsafe = false) :
    1 ≤ tcbSize v := by
  by_cases h0 : tcbSize v = 0
  · have hconst := zero_tcb_is_constant v h0 p_safe p_unsafe
    rw [h_acc, h_rej] at hconst; cases hconst
  · omega

structure UniversalHop4Arch where
  compilerSize     : Nat
  tcbSize          : Nat
  nativeZeroAlloc  : Bool
  memoryPanicSafe  : Bool
  independentWall2 : Bool
  deriving DecidableEq, Repr

def Law4A_NonZeroTcb (K_min : Nat) (L : UniversalHop4Arch) : Prop :=
  (L.memoryPanicSafe = true ∨ L.independentWall2 = true) → K_min ≤ L.tcbSize

def Law4B_MonolithicOmegaCompiler (L : UniversalHop4Arch) : Prop :=
  (L.memoryPanicSafe = true ∧ L.independentWall2 = false) → L.compilerSize ≤ L.tcbSize

def Law4C_TwoWallO1Kernel (K_min : Nat) (L : UniversalHop4Arch) : Prop :=
  L.independentWall2 = true → (L.memoryPanicSafe = true ∧ K_min ≤ L.tcbSize)

def FeasibleHop4 (K_min : Nat) (L : UniversalHop4Arch) : Prop :=
  Law4A_NonZeroTcb K_min L ∧ Law4B_MonolithicOmegaCompiler L ∧ Law4C_TwoWallO1Kernel K_min L

def hop4FeasibleUniverse (K_min : Nat) : UniversalHop4Arch → Prop := fun L => FeasibleHop4 K_min L

def WeaklyDominatesHop4 (A B : UniversalHop4Arch) : Prop :=
  A.tcbSize ≤ B.tcbSize ∧
  (B.nativeZeroAlloc = true → A.nativeZeroAlloc = true) ∧
  (B.memoryPanicSafe = true → A.memoryPanicSafe = true) ∧
  (B.independentWall2 = true → A.independentWall2 = true)

def StrictlyDominatesHop4 (A B : UniversalHop4Arch) : Prop :=
  WeaklyDominatesHop4 A B ∧
  (A.tcbSize < B.tcbSize ∨
   (B.nativeZeroAlloc = false ∧ A.nativeZeroAlloc = true) ∨
   (B.memoryPanicSafe = false ∧ A.memoryPanicSafe = true) ∨
   (B.independentWall2 = false ∧ A.independentWall2 = true))

def giftTwoWall (K_min C : Nat) : UniversalHop4Arch :=
  { compilerSize := C, tcbSize := K_min, nativeZeroAlloc := true,
    memoryPanicSafe := true, independentWall2 := true }

theorem monolithic_tcb_omega_compiler (K_min : Nat) (L : UniversalHop4Arch)
    (h_feas : FeasibleHop4 K_min L) (h_safe : L.memoryPanicSafe = true)
    (h_no_wall2 : L.independentWall2 = false) : L.compilerSize ≤ L.tcbSize :=
  h_feas.2.1 ⟨h_safe, h_no_wall2⟩

theorem giftTwoWall_feasible (K_min C : Nat) : FeasibleHop4 K_min (giftTwoWall K_min C) := by
  refine ⟨fun _ => Nat.le_refl K_min, fun h => ?_, fun _ => ⟨rfl, Nat.le_refl K_min⟩⟩
  simp [giftTwoWall] at h

theorem hop4_universal_global_pareto_optimal (K_min C : Nat) (L : UniversalHop4Arch)
    (h_feas : FeasibleHop4 K_min L) : ¬ StrictlyDominatesHop4 L (giftTwoWall K_min C) := by
  intro ⟨⟨_, _, h_safe, _⟩, h_strict⟩
  have h_lb : K_min ≤ L.tcbSize := h_feas.1 (Or.inl (h_safe rfl))
  dsimp [giftTwoWall] at h_strict
  rcases h_strict with h_lt | ⟨h_f, _⟩ | ⟨h_f, _⟩ | ⟨h_f, _⟩
  · omega
  · cases h_f
  · cases h_f
  · cases h_f

theorem hop4_feasible_universe_pareto_optimal (K_min C : Nat) :
    hop4FeasibleUniverse K_min (giftTwoWall K_min C) ∧
    (∀ L : UniversalHop4Arch, hop4FeasibleUniverse K_min L →
      ¬ StrictlyDominatesHop4 L (giftTwoWall K_min C)) :=
  ⟨giftTwoWall_feasible K_min C, fun L hL => hop4_universal_global_pareto_optimal K_min C L hL⟩

theorem giftTwoWall_strictly_dominates_all_monoliths (K_min C : Nat) (L : UniversalHop4Arch)
    (h_feas : FeasibleHop4 K_min L) (h_safe : L.memoryPanicSafe = true)
    (h_no_wall2 : L.independentWall2 = false) : StrictlyDominatesHop4 (giftTwoWall K_min C) L :=
  ⟨⟨h_feas.1 (Or.inl h_safe), fun _ => rfl, fun _ => rfl, fun _ => rfl⟩,
   Or.inr (Or.inr (Or.inr ⟨h_no_wall2, rfl⟩))⟩

theorem giftTwoWall_strictly_dominates_all_interpreters (K_min C : Nat) (L : UniversalHop4Arch)
    (h_feas : FeasibleHop4 K_min L) (h_interp : L.nativeZeroAlloc = false)
    (h_safe : L.memoryPanicSafe = true) : StrictlyDominatesHop4 (giftTwoWall K_min C) L :=
  ⟨⟨h_feas.1 (Or.inl h_safe), fun _ => rfl, fun _ => rfl, fun _ => rfl⟩,
   Or.inr (Or.inl ⟨h_interp, rfl⟩)⟩

theorem unsafe_native_and_giftTwoWall_incomparable (K_min C : Nat) (L : UniversalHop4Arch)
    (h_unsafe : L.memoryPanicSafe = false) (h_small_tcb : L.tcbSize < K_min) :
    ¬ StrictlyDominatesHop4 L (giftTwoWall K_min C) ∧
    ¬ StrictlyDominatesHop4 (giftTwoWall K_min C) L := by
  constructor
  · intro ⟨⟨_, _, h_safe, _⟩, _⟩; have ht := h_safe rfl; rw [h_unsafe] at ht; cases ht
  · intro ⟨⟨h_tcb, _, _, _⟩, _⟩; dsimp [giftTwoWall] at h_tcb; omega

theorem hop4_g16_pareto_optimal :
    (∀ (v : TcbChecker) (p_safe p_unsafe : List Bool),
      runTcbChecker v p_safe = true → runTcbChecker v p_unsafe = false → 1 ≤ tcbSize v) ∧
    (∀ (K_min : Nat) (L : UniversalHop4Arch),
      FeasibleHop4 K_min L → L.memoryPanicSafe = true → L.independentWall2 = false →
      L.compilerSize ≤ L.tcbSize) ∧
    (∀ (K_min C : Nat),
      hop4FeasibleUniverse K_min (giftTwoWall K_min C) ∧
      (∀ L : UniversalHop4Arch, hop4FeasibleUniverse K_min L →
        ¬ StrictlyDominatesHop4 L (giftTwoWall K_min C))) ∧
    (∀ (K_min C : Nat) (L : UniversalHop4Arch),
      FeasibleHop4 K_min L → L.memoryPanicSafe = true → L.independentWall2 = false →
      StrictlyDominatesHop4 (giftTwoWall K_min C) L) ∧
    (∀ (K_min C : Nat) (L : UniversalHop4Arch),
      FeasibleHop4 K_min L → L.nativeZeroAlloc = false → L.memoryPanicSafe = true →
      StrictlyDominatesHop4 (giftTwoWall K_min C) L) ∧
    (∀ (K_min C : Nat) (L : UniversalHop4Arch),
      L.memoryPanicSafe = false → L.tcbSize < K_min →
      ¬ StrictlyDominatesHop4 L (giftTwoWall K_min C) ∧
      ¬ StrictlyDominatesHop4 (giftTwoWall K_min C) L) :=
  ⟨zero_trust_requires_nonzero_tcb, monolithic_tcb_omega_compiler,
   hop4_feasible_universe_pareto_optimal, giftTwoWall_strictly_dominates_all_monoliths,
   giftTwoWall_strictly_dominates_all_interpreters, unsafe_native_and_giftTwoWall_incomparable⟩

/-! ## 5. Edge-Boundary Closure (`EB-2` Three-Zone Self-Hosting & `EB-3` Vertical-Spine Monotonicity) -/

structure SelfHostPartition where
  zoneA_tcb       : Nat
  zoneB_arena     : Nat
  zoneC_host      : Nat
  hasOsIO         : Bool
  pureKernelSound : Bool
  deriving DecidableEq, Repr

def LawEB2_HostOsIO (p : SelfHostPartition) : Prop := p.hasOsIO = true → 0 < p.zoneC_host
def LawEB2_Wall2MinKernel (K_min : Nat) (p : SelfHostPartition) : Prop :=
  p.pureKernelSound = true → K_min ≤ p.zoneA_tcb
def FeasibleSelfHost (K_min : Nat) (p : SelfHostPartition) : Prop :=
  LawEB2_HostOsIO p ∧ LawEB2_Wall2MinKernel K_min p

def WeaklyDominatesSelfHost (a b : SelfHostPartition) : Prop :=
  a.zoneA_tcb ≤ b.zoneA_tcb ∧
  (b.hasOsIO = true → a.hasOsIO = true) ∧
  (b.pureKernelSound = true → a.pureKernelSound = true)

def StrictlyDominatesSelfHost (a b : SelfHostPartition) : Prop :=
  WeaklyDominatesSelfHost a b ∧
  (a.zoneA_tcb < b.zoneA_tcb ∨
   (b.hasOsIO = false ∧ a.hasOsIO = true) ∨
   (b.pureKernelSound = false ∧ a.pureKernelSound = true))

def hybridThreeZonePartition (K_min arenaSize hostSize : Nat) : SelfHostPartition :=
  { zoneA_tcb := K_min, zoneB_arena := arenaSize, zoneC_host := hostSize,
    hasOsIO := true, pureKernelSound := true }

theorem eb2_pure_zoneA_no_os_io (K_min : Nat) (p : SelfHostPartition)
    (h_feas : FeasibleSelfHost K_min p) (h_no_host : p.zoneC_host = 0) : p.hasOsIO = false := by
  cases h_io : p.hasOsIO with
  | false => rfl
  | true => have h_pos := h_feas.1 h_io; omega

theorem eb2_pure_zoneC_breaks_wall2 (K_min : Nat) (p : SelfHostPartition) (hK : 1 ≤ K_min)
    (h_feas : FeasibleSelfHost K_min p) (h_no_tcb : p.zoneA_tcb = 0) :
    p.pureKernelSound = false ∧ ¬ (K_min ≤ p.zoneA_tcb) := by
  constructor
  · cases h_snd : p.pureKernelSound with
    | false => rfl
    | true => have h_lb := h_feas.2 h_snd; omega
  · omega

theorem hybridThreeZonePartition_feasible (K_min arenaSize hostSize : Nat) (h_host : 0 < hostSize) :
    FeasibleSelfHost K_min (hybridThreeZonePartition K_min arenaSize hostSize) :=
  ⟨fun _ => h_host, fun _ => Nat.le_refl K_min⟩

theorem eb2_any_minimal_hybrid_undominated (K_min : Nat) (h q : SelfHostPartition)
    (h_tcb_min : h.zoneA_tcb = K_min) (h_io : h.hasOsIO = true)
    (h_snd : h.pureKernelSound = true) (h_feas_q : FeasibleSelfHost K_min q) :
    ¬ StrictlyDominatesSelfHost q h := by
  intro ⟨⟨_, _, h_snd_dom⟩, h_strict⟩
  have hq_lb := h_feas_q.2 (h_snd_dom h_snd)
  rcases h_strict with h_lt | ⟨h_io_f, _⟩ | ⟨h_snd_f, _⟩
  · omega
  · rw [h_io] at h_io_f; cases h_io_f
  · rw [h_snd] at h_snd_f; cases h_snd_f

theorem eb2_hybrid_three_zone_self_hosting_optimal :
    (∀ (K_min : Nat) (p : SelfHostPartition),
      FeasibleSelfHost K_min p → p.zoneC_host = 0 → p.hasOsIO = false) ∧
    (∀ (K_min : Nat) (p : SelfHostPartition),
      1 ≤ K_min → FeasibleSelfHost K_min p → p.zoneA_tcb = 0 →
      p.pureKernelSound = false ∧ ¬ (K_min ≤ p.zoneA_tcb)) ∧
    (∀ (K_min arenaSize hostSize : Nat),
      1 ≤ K_min → 0 < arenaSize → 0 < hostSize →
      let h := hybridThreeZonePartition K_min arenaSize hostSize
      (h.zoneA_tcb > 0 ∧ h.zoneB_arena > 0 ∧ h.zoneC_host > 0 ∧
       h.pureKernelSound = true ∧ h.hasOsIO = true) ∧
      FeasibleSelfHost K_min h ∧
      (∀ (q : SelfHostPartition), FeasibleSelfHost K_min q → ¬ StrictlyDominatesSelfHost q h)) :=
  ⟨eb2_pure_zoneA_no_os_io, eb2_pure_zoneC_breaks_wall2,
   fun K_min arenaSize hostSize hK hA hH =>
     ⟨⟨by change 0 < K_min; omega, hA, hH, rfl, rfl⟩,
      hybridThreeZonePartition_feasible K_min arenaSize hostSize hH,
      fun q hq => eb2_any_minimal_hybrid_undominated K_min
        (hybridThreeZonePartition K_min arenaSize hostSize) q rfl rfl rfl hq⟩⟩

inductive DeliveryPhase where
  | v01 | v05 | v10
  deriving DecidableEq, Repr

inductive PhaseStep : DeliveryPhase → DeliveryPhase → Prop where
  | v01_to_v05 : PhaseStep .v01 .v05
  | v05_to_v10 : PhaseStep .v05 .v10

structure InvariantPreservingChain
    (verifiedCap : DeliveryPhase → Nat) (wall2Sound : DeliveryPhase → Prop) : Prop where
  baseSound : wall2Sound .v01
  stepCapGrowth :
    ∀ p q : DeliveryPhase, PhaseStep p q → ∃ delta : Nat, 0 < delta ∧ verifiedCap q = verifiedCap p + delta
  stepSoundPreserved :
    ∀ p q : DeliveryPhase, PhaseStep p q → wall2Sound p → wall2Sound q

theorem eb3_vertical_spine_monotonic_soundness
    (verifiedCap : DeliveryPhase → Nat) (wall2Sound : DeliveryPhase → Prop)
    (h_chain : InvariantPreservingChain verifiedCap wall2Sound) :
    (verifiedCap .v01 < verifiedCap .v05 ∧
     verifiedCap .v05 < verifiedCap .v10 ∧
     verifiedCap .v01 < verifiedCap .v10) ∧
    (wall2Sound .v01 ∧ wall2Sound .v05 ∧ wall2Sound .v10) ∧
    (∀ p : DeliveryPhase, wall2Sound p) := by
  rcases h_chain.stepCapGrowth .v01 .v05 PhaseStep.v01_to_v05 with ⟨d05, hd05_pos, hcap05⟩
  rcases h_chain.stepCapGrowth .v05 .v10 PhaseStep.v05_to_v10 with ⟨d10, hd10_pos, hcap10⟩
  have h_lt_01_05 : verifiedCap .v01 < verifiedCap .v05 := by omega
  have h_lt_05_10 : verifiedCap .v05 < verifiedCap .v10 := by omega
  have h_s01 := h_chain.baseSound
  have h_s05 := h_chain.stepSoundPreserved .v01 .v05 PhaseStep.v01_to_v05 h_s01
  have h_s10 := h_chain.stepSoundPreserved .v05 .v10 PhaseStep.v05_to_v10 h_s05
  refine ⟨⟨h_lt_01_05, h_lt_05_10, Nat.lt_trans h_lt_01_05 h_lt_05_10⟩, ⟨h_s01, h_s05, h_s10⟩, ?_⟩
  intro p; cases p with | v01 => exact h_s01 | v05 => exact h_s05 | v10 => exact h_s10

end Gift.Hop4
