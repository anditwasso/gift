-- SPDX-License-Identifier: Apache-2.0
/-!
# Abstract Parametric LTS Forward Simulation (`UpqLts`)

[Evidence: T1 Abstract Model]

This module is an **L1/L2 Abstract Parametric LTS Simulation** over abstract
labeled transition systems (`UpqLts`), parameterized by caller-supplied
`ForwardSim` and `DeterministicLts` hypotheses (`MultiTargetBundle`). It proves
that any abstract `ForwardSim` into a `DeterministicLts` preserves termination,
exit codes, and observable `ObsEvent` traces, and includes an abstract
branchless `CtInstr` trace-shape model.

## Non-Goals

* This module is **NOT** an end-to-end bisimulation of concrete machine-code
  emitters (`elf64X86_64`, `wasm32`, `rust0`); no concrete compiler pass or
  target-semantics `ForwardSim` instance is constructed here (see
  `docs/rfcs/RFC-002_TRUE_GFC3_INDEPENDENT_WALL2_AND_AENEAS_L3.md` and
  `docs/reference/GLOSSARY_AND_TERMINOLOGY_CONSTITUTION.md`).
* The abstract `CtInstr` model verifies trace-shape independence only and does
  not model `BitVec` semantics or physical hardware microarchitectural leakage.
-/
set_option autoImplicit false

namespace Gift.Refinement.BackendBisimulation

/-! ## 1. UPQ SSA Observable Trace Semantics & Labeled Transition Systems -/

inductive ObsEvent where
  | printI64 (value : Int)
  | portIo (portId : Nat) (payload : Int)
  | trap (code : Nat)
  deriving DecidableEq, Repr

inductive BackendTarget where
  | elf64X86_64
  | wasm32
  | rust0
  deriving DecidableEq, Repr

structure UpqLts where
  State : Type
  init  : State
  step  : State → Option ObsEvent → State → Prop
  final : State → Int → Prop

def emitObs : Option ObsEvent → List ObsEvent
  | none => []
  | some e => [e]

inductive StarStep (L : UpqLts) : L.State → List ObsEvent → L.State → Prop where
  | refl (s : L.State) : StarStep L s [] s
  | step {s₁ s₂ s₃ : L.State} {ev : Option ObsEvent} {tr : List ObsEvent} :
      L.step s₁ ev s₂ → StarStep L s₂ tr s₃ → StarStep L s₁ (emitObs ev ++ tr) s₃

theorem StarStep.trans {L : UpqLts} {s₁ s₂ s₃ : L.State} {tr₁ tr₂ : List ObsEvent}
    (h₁ : StarStep L s₁ tr₁ s₂) (h₂ : StarStep L s₂ tr₂ s₃) :
    StarStep L s₁ (tr₁ ++ tr₂) s₃ := by
  induction h₁ with
  | refl _ => simpa using h₂
  | step hstep _ ih =>
    rw [List.append_assoc]
    exact StarStep.step hstep (ih h₂)

def Terminates (L : UpqLts) (tr : List ObsEvent) (code : Int) : Prop :=
  ∃ sf : L.State, StarStep L L.init tr sf ∧ L.final sf code

structure DeterministicLts (L : UpqLts) : Prop where
  stepUnique  : ∀ {s ev₁ ev₂ s₁ s₂}, L.step s ev₁ s₁ → L.step s ev₂ s₂ → ev₁ = ev₂ ∧ s₁ = s₂
  finalNoStep : ∀ {s code ev s'}, L.final s code → L.step s ev s' → False
  finalUnique : ∀ {s c₁ c₂}, L.final s c₁ → L.final s c₂ → c₁ = c₂

theorem deterministic_terminates_unique {L : UpqLts} (hDet : DeterministicLts L)
    {s sf₁ sf₂ : L.State} {tr₁ tr₂ : List ObsEvent} {c₁ c₂ : Int}
    (h₁ : StarStep L s tr₁ sf₁) (hf₁ : L.final sf₁ c₁)
    (h₂ : StarStep L s tr₂ sf₂) (hf₂ : L.final sf₂ c₂) :
    c₁ = c₂ ∧ tr₁ = tr₂ := by
  induction h₁ generalizing tr₂ with
  | refl _ =>
    cases h₂ with
    | refl _ => exact ⟨hDet.finalUnique hf₁ hf₂, rfl⟩
    | step hstep₂ _ => exact False.elim (hDet.finalNoStep hf₁ hstep₂)
  | step hstep₁ _ ih =>
    cases h₂ with
    | refl _ => exact False.elim (hDet.finalNoStep hf₂ hstep₁)
    | step hstep₂ hrest₂ =>
      obtain ⟨rfl, rfl⟩ := hDet.stepUnique hstep₁ hstep₂
      obtain ⟨hc, htr⟩ := ih hf₁ hrest₂
      exact ⟨hc, congrArg (emitObs _ ++ ·) htr⟩

/-! ## 2. Forward Simulation & Preservation of Termination and Exit Code -/

structure ForwardSim (src tgt : UpqLts) where
  rel      : src.State → tgt.State → Prop
  simInit  : rel src.init tgt.init
  simFinal : ∀ {s₁ s₂ code}, rel s₁ s₂ → src.final s₁ code → tgt.final s₂ code
  simStep  : ∀ {s₁ s₁' s₂ ev}, rel s₁ s₂ → src.step s₁ ev s₁' →
               ∃ s₂', StarStep tgt s₂ (emitObs ev) s₂' ∧ rel s₁' s₂'

theorem forward_sim_preserves_star {src tgt : UpqLts} (sim : ForwardSim src tgt)
    {s₁ s₁' : src.State} {tr : List ObsEvent} {s₂ : tgt.State}
    (hStar : StarStep src s₁ tr s₁') (hRel : sim.rel s₁ s₂) :
    ∃ s₂', StarStep tgt s₂ tr s₂' ∧ sim.rel s₁' s₂' := by
  induction hStar generalizing s₂ with
  | refl _ => exact ⟨s₂, StarStep.refl s₂, hRel⟩
  | step hStep _ ih =>
    obtain ⟨s₂Mid, hStarMid, hRelMid⟩ := sim.simStep hRel hStep
    obtain ⟨s₂End, hStarEnd, hRelEnd⟩ := ih hRelMid
    exact ⟨s₂End, StarStep.trans hStarMid hStarEnd, hRelEnd⟩

theorem forward_sim_preserves_termination {src tgt : UpqLts}
    (sim : ForwardSim src tgt) {tr : List ObsEvent} {code : Int}
    (hTerm : Terminates src tr code) :
    Terminates tgt tr code := by
  obtain ⟨sf₁, hStar₁, hFin₁⟩ := hTerm
  obtain ⟨sf₂, hStar₂, hRel⟩ := forward_sim_preserves_star sim hStar₁ sim.simInit
  exact ⟨sf₂, hStar₂, sim.simFinal hRel hFin₁⟩

theorem forward_sim_preserves_exit_code {src tgt : UpqLts}
    (sim : ForwardSim src tgt) (hDetTgt : DeterministicLts tgt)
    {trSrc trTgt : List ObsEvent} {codeSrc codeTgt : Int}
    (hSrc : Terminates src trSrc codeSrc)
    (hTgt : Terminates tgt trTgt codeTgt) :
    codeSrc = codeTgt ∧ trSrc = trTgt := by
  obtain ⟨sf₁, hStar₁, hFin₁⟩ := forward_sim_preserves_termination sim hSrc
  obtain ⟨sf₂, hStar₂, hFin₂⟩ := hTgt
  exact deterministic_terminates_unique hDetTgt hStar₁ hFin₁ hStar₂ hFin₂

/-! ## 3. Branchless `ct_select` Constant-Time Trace Independence -/

inductive CtLeakEvent where
  | aluStep (pc : Nat) (opTag : Nat)
  deriving DecidableEq, Repr

abbrev RegId := Nat

inductive CtInstr where
  | ctSelect (dst condReg trueReg falseReg : RegId)
  | ctXor (dst lhs rhs : RegId)
  | ctOr (dst lhs rhs : RegId)
  | ctSub (dst lhs rhs : RegId)
  deriving DecidableEq, Repr

def CtInstr.opTag : CtInstr → Nat
  | .ctSelect _ _ _ _ => 1
  | .ctXor _ _ _ => 2
  | .ctOr _ _ _ => 3
  | .ctSub _ _ _ => 4

abbrev RegFile := RegId → Int

def RegFile.set (rf : RegFile) (r : RegId) (v : Int) : RegFile :=
  fun q => if q == r then v else rf q

def ctSelectVal (cond a b : Int) : Int := if cond != 0 then a else b

def stepCtInstr (pc : Nat) (rf : RegFile) (ins : CtInstr) : RegFile × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (ctSelectVal (rf c) (rf t) (rf f))
    | .ctXor dst a b      => rf.set dst (Int.ofNat (rf a).natAbs - Int.ofNat (rf b).natAbs)
    | .ctOr dst a b       => rf.set dst (rf a + rf b)
    | .ctSub dst a b      => rf.set dst (rf a - rf b)
  (rf', .aluStep pc ins.opTag)

def evalCtProgram (pc : Nat) (rf : RegFile) : List CtInstr → RegFile × List CtLeakEvent
  | [] => (rf, [])
  | ins :: rest =>
    let (rf₁, ev) := stepCtInstr pc rf ins
    let (rf₂, tr) := evalCtProgram (pc + 1) rf₁ rest
    (rf₂, ev :: tr)

theorem stepCtInstr_leak_independent (pc : Nat) (rf₁ rf₂ : RegFile) (ins : CtInstr) :
    (stepCtInstr pc rf₁ ins).2 = (stepCtInstr pc rf₂ ins).2 := rfl

theorem ct_select_branchless_trace_independence
    (pc : Nat) (rf₁ rf₂ : RegFile) (prog : List CtInstr) :
    (evalCtProgram pc rf₁ prog).2 = (evalCtProgram pc rf₂ prog).2 := by
  induction prog generalizing pc rf₁ rf₂ with
  | nil => rfl
  | cons ins rest ih =>
    simp only [evalCtProgram, stepCtInstr]
    exact congrArg (CtLeakEvent.aluStep pc ins.opTag :: ·) (ih (pc + 1) _ _)

theorem ct_select_single_instr_trace_independence
    (pc : Nat) (dst c t f : RegId) (rf₁ rf₂ : RegFile) :
    (stepCtInstr pc rf₁ (.ctSelect dst c t f)).2 =
      (stepCtInstr pc rf₂ (.ctSelect dst c t f)).2 := rfl

/-! ## 4. Multi-Target Observable Equivalence across ELF64 / Wasm32 / Rust-0 -/

structure MultiTargetBundle where
  upq     : UpqLts
  elf64   : UpqLts
  wasm32  : UpqLts
  rust0   : UpqLts
  detElf  : DeterministicLts elf64
  detWasm : DeterministicLts wasm32
  detRust : DeterministicLts rust0
  simElf  : ForwardSim upq elf64
  simWasm : ForwardSim upq wasm32
  simRust : ForwardSim upq rust0

theorem multi_target_observable_equivalence
    (B : MultiTargetBundle)
    {trSrc trElf trWasm trRust : List ObsEvent}
    {codeSrc codeElf codeWasm codeRust : Int}
    (hSrc  : Terminates B.upq trSrc codeSrc)
    (hElf  : Terminates B.elf64 trElf codeElf)
    (hWasm : Terminates B.wasm32 trWasm codeWasm)
    (hRust : Terminates B.rust0 trRust codeRust) :
    (Terminates B.elf64 trSrc codeSrc ∧
     Terminates B.wasm32 trSrc codeSrc ∧
     Terminates B.rust0 trSrc codeSrc) ∧
    (codeElf = codeWasm ∧ codeWasm = codeRust ∧ codeElf = codeSrc) ∧
    (trElf = trWasm ∧ trWasm = trRust ∧ trElf = trSrc) := by
  have ⟨hCElf, hTrElf⟩   := forward_sim_preserves_exit_code B.simElf B.detElf hSrc hElf
  have ⟨hCWasm, hTrWasm⟩ := forward_sim_preserves_exit_code B.simWasm B.detWasm hSrc hWasm
  have ⟨hCRust, hTrRust⟩ := forward_sim_preserves_exit_code B.simRust B.detRust hSrc hRust
  exact ⟨⟨forward_sim_preserves_termination B.simElf hSrc,
          forward_sim_preserves_termination B.simWasm hSrc,
          forward_sim_preserves_termination B.simRust hSrc⟩,
         ⟨hCElf.symm.trans hCWasm, hCWasm.symm.trans hCRust, hCElf.symm⟩,
         ⟨hTrElf.symm.trans hTrWasm, hTrWasm.symm.trans hTrRust, hTrElf.symm⟩⟩

/-! ## 5. T1 Abstract Core Stack-VM Compiler Forward Simulation (Scalars + Aggregates) -/

inductive CoreVal where
  | i64 (v : Int)
  | agg (tag : Nat) (fields : List CoreVal)

inductive UpqCoreInstr where
  | pushInt (v : Int)
  | add
  | mul
  | structNew (arity : Nat)
  | structProj (idx : Nat)
  | enumNew (tag : Nat) (arity : Nat)
  | enumTag
  | enumPayload (idx : Nat)
  | emitPrint
  | haltRet
  deriving DecidableEq, Repr

abbrev UpqCoreProg := List UpqCoreInstr

inductive WasmCoreInstr where
  | wI64Const (v : Int)
  | wI64Add
  | wI64Mul
  | wAllocAgg (tag : Nat) (arity : Nat)
  | wLoadTag
  | wLoadField (idx : Nat)
  | wPrintI64
  | wReturn
  deriving DecidableEq, Repr

abbrev WasmCoreProg := List WasmCoreInstr

inductive Rust0CoreInstr where
  | rLit (v : Int)
  | rAdd
  | rMul
  | rConstruct (tag : Nat) (arity : Nat)
  | rTag
  | rField (idx : Nat)
  | rPrint
  | rRet
  deriving DecidableEq, Repr

abbrev Rust0CoreProg := List Rust0CoreInstr

def compileInstrToWasm : UpqCoreInstr → WasmCoreInstr
  | .pushInt v      => .wI64Const v
  | .add            => .wI64Add
  | .mul            => .wI64Mul
  | .structNew n    => .wAllocAgg 0 n
  | .structProj i   => .wLoadField i
  | .enumNew t n    => .wAllocAgg t n
  | .enumTag        => .wLoadTag
  | .enumPayload i  => .wLoadField i
  | .emitPrint      => .wPrintI64
  | .haltRet        => .wReturn

def compileUpqToWasm (p : UpqCoreProg) : WasmCoreProg :=
  p.map compileInstrToWasm

def compileInstrToRust0 : UpqCoreInstr → Rust0CoreInstr
  | .pushInt v      => .rLit v
  | .add            => .rAdd
  | .mul            => .rMul
  | .structNew n    => .rConstruct 0 n
  | .structProj i   => .rField i
  | .enumNew t n    => .rConstruct t n
  | .enumTag        => .rTag
  | .enumPayload i  => .rField i
  | .emitPrint      => .rPrint
  | .haltRet        => .rRet

def compileUpqToRust0 (p : UpqCoreProg) : Rust0CoreProg :=
  p.map compileInstrToRust0

structure CoreExecState (Instr : Type) where
  pc    : Nat
  stack : List CoreVal
  halted : Option Int

def takeRev : Nat → List CoreVal → Option (List CoreVal × List CoreVal)
  | 0, stk => some ([], stk)
  | n + 1, v :: rest =>
    match takeRev n rest with
    | some (xs, rem) => some (xs ++ [v], rem)
    | none => none
  | _ + 1, [] => none

def listGetD (xs : List CoreVal) (idx : Nat) : Option CoreVal :=
  match xs, idx with
  | x :: _, 0 => some x
  | _ :: rest, n + 1 => listGetD rest n
  | [], _ => none

def evalAggOp (tag arity : Nat) (stk : List CoreVal) : Option (List CoreVal) :=
  match takeRev arity stk with
  | some (fields, rem) => some (.agg tag fields :: rem)
  | none => none

def stepUpqInstr (ins : UpqCoreInstr) (st : CoreExecState UpqCoreInstr) :
    Option (Option ObsEvent × CoreExecState UpqCoreInstr) :=
  match st.halted with
  | some _ => none
  | none =>
    match ins with
    | .pushInt v =>
      some (none, { pc := st.pc + 1, stack := .i64 v :: st.stack, halted := none })
    | .add =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a + b) :: rest, halted := none })
      | _ => none
    | .mul =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a * b) :: rest, halted := none })
      | _ => none
    | .structNew n =>
      match evalAggOp 0 n st.stack with
      | some stk' => some (none, { pc := st.pc + 1, stack := stk', halted := none })
      | none => none
    | .structProj i =>
      match st.stack with
      | .agg _ fields :: rest =>
        match listGetD fields i with
        | some v => some (none, { pc := st.pc + 1, stack := v :: rest, halted := none })
        | none => none
      | _ => none
    | .enumNew t n =>
      match evalAggOp t n st.stack with
      | some stk' => some (none, { pc := st.pc + 1, stack := stk', halted := none })
      | none => none
    | .enumTag =>
      match st.stack with
      | .agg t _ :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (Int.ofNat t) :: rest, halted := none })
      | _ => none
    | .enumPayload i =>
      match st.stack with
      | .agg _ fields :: rest =>
        match listGetD fields i with
        | some v => some (none, { pc := st.pc + 1, stack := v :: rest, halted := none })
        | none => none
      | _ => none
    | .emitPrint =>
      match st.stack with
      | .i64 v :: rest =>
        some (some (.printI64 v), { pc := st.pc + 1, stack := rest, halted := none })
      | _ => none
    | .haltRet =>
      match st.stack with
      | .i64 v :: _ =>
        some (none, { pc := st.pc + 1, stack := st.stack, halted := some v })
      | _ => none

def stepWasmInstr (ins : WasmCoreInstr) (st : CoreExecState WasmCoreInstr) :
    Option (Option ObsEvent × CoreExecState WasmCoreInstr) :=
  match st.halted with
  | some _ => none
  | none =>
    match ins with
    | .wI64Const v =>
      some (none, { pc := st.pc + 1, stack := .i64 v :: st.stack, halted := none })
    | .wI64Add =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a + b) :: rest, halted := none })
      | _ => none
    | .wI64Mul =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a * b) :: rest, halted := none })
      | _ => none
    | .wAllocAgg t n =>
      match evalAggOp t n st.stack with
      | some stk' => some (none, { pc := st.pc + 1, stack := stk', halted := none })
      | none => none
    | .wLoadTag =>
      match st.stack with
      | .agg t _ :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (Int.ofNat t) :: rest, halted := none })
      | _ => none
    | .wLoadField i =>
      match st.stack with
      | .agg _ fields :: rest =>
        match listGetD fields i with
        | some v => some (none, { pc := st.pc + 1, stack := v :: rest, halted := none })
        | none => none
      | _ => none
    | .wPrintI64 =>
      match st.stack with
      | .i64 v :: rest =>
        some (some (.printI64 v), { pc := st.pc + 1, stack := rest, halted := none })
      | _ => none
    | .wReturn =>
      match st.stack with
      | .i64 v :: _ =>
        some (none, { pc := st.pc + 1, stack := st.stack, halted := some v })
      | _ => none

def stepRust0Instr (ins : Rust0CoreInstr) (st : CoreExecState Rust0CoreInstr) :
    Option (Option ObsEvent × CoreExecState Rust0CoreInstr) :=
  match st.halted with
  | some _ => none
  | none =>
    match ins with
    | .rLit v =>
      some (none, { pc := st.pc + 1, stack := .i64 v :: st.stack, halted := none })
    | .rAdd =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a + b) :: rest, halted := none })
      | _ => none
    | .rMul =>
      match st.stack with
      | .i64 b :: .i64 a :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (a * b) :: rest, halted := none })
      | _ => none
    | .rConstruct t n =>
      match evalAggOp t n st.stack with
      | some stk' => some (none, { pc := st.pc + 1, stack := stk', halted := none })
      | none => none
    | .rTag =>
      match st.stack with
      | .agg t _ :: rest =>
        some (none, { pc := st.pc + 1, stack := .i64 (Int.ofNat t) :: rest, halted := none })
      | _ => none
    | .rField i =>
      match st.stack with
      | .agg _ fields :: rest =>
        match listGetD fields i with
        | some v => some (none, { pc := st.pc + 1, stack := v :: rest, halted := none })
        | none => none
      | _ => none
    | .rPrint =>
      match st.stack with
      | .i64 v :: rest =>
        some (some (.printI64 v), { pc := st.pc + 1, stack := rest, halted := none })
      | _ => none
    | .rRet =>
      match st.stack with
      | .i64 v :: _ =>
        some (none, { pc := st.pc + 1, stack := st.stack, halted := some v })
      | _ => none

def progGet {α : Type} : List α → Nat → Option α
  | [], _ => none
  | x :: _, 0 => some x
  | _ :: xs, n + 1 => progGet xs n

theorem progGet_map {α β : Type} (f : α → β) :
    ∀ (xs : List α) (n : Nat), progGet (xs.map f) n = (progGet xs n).map f
  | [], _ => rfl
  | _ :: _, 0 => rfl
  | _ :: xs, n + 1 => progGet_map f xs n

def upqCoreLts (p : UpqCoreProg) : UpqLts where
  State := CoreExecState UpqCoreInstr
  init := { pc := 0, stack := [], halted := none }
  step s ev s' :=
    ∃ ins, progGet p s.pc = some ins ∧ stepUpqInstr ins s = some (ev, s')
  final s code := s.halted = some code

def wasmCoreLts (p : WasmCoreProg) : UpqLts where
  State := CoreExecState WasmCoreInstr
  init := { pc := 0, stack := [], halted := none }
  step s ev s' :=
    ∃ ins, progGet p s.pc = some ins ∧ stepWasmInstr ins s = some (ev, s')
  final s code := s.halted = some code

def rust0CoreLts (p : Rust0CoreProg) : UpqLts where
  State := CoreExecState Rust0CoreInstr
  init := { pc := 0, stack := [], halted := none }
  step s ev s' :=
    ∃ ins, progGet p s.pc = some ins ∧ stepRust0Instr ins s = some (ev, s')
  final s code := s.halted = some code

theorem wasmCore_deterministic (p : WasmCoreProg) : DeterministicLts (wasmCoreLts p) where
  stepUnique := by
    intro s ev₁ ev₂ s₁ s₂ ⟨i₁, hp₁, hs₁⟩ ⟨i₂, hp₂, hs₂⟩
    rw [hp₁] at hp₂
    cases hp₂
    rw [hs₁] at hs₂
    cases hs₂
    exact ⟨rfl, rfl⟩
  finalNoStep := by
    intro s code ev s' hf ⟨ins, _, hs⟩
    simp only [wasmCoreLts] at hf
    simp [stepWasmInstr, hf] at hs
  finalUnique := by
    intro s c₁ c₂ h₁ h₂
    simp only [wasmCoreLts] at h₁ h₂
    rw [h₁] at h₂
    exact Option.some.inj h₂

theorem rust0Core_deterministic (p : Rust0CoreProg) : DeterministicLts (rust0CoreLts p) where
  stepUnique := by
    intro s ev₁ ev₂ s₁ s₂ ⟨i₁, hp₁, hs₁⟩ ⟨i₂, hp₂, hs₂⟩
    rw [hp₁] at hp₂
    cases hp₂
    rw [hs₁] at hs₂
    cases hs₂
    exact ⟨rfl, rfl⟩
  finalNoStep := by
    intro s code ev s' hf ⟨ins, _, hs⟩
    simp only [rust0CoreLts] at hf
    simp [stepRust0Instr, hf] at hs
  finalUnique := by
    intro s c₁ c₂ h₁ h₂
    simp only [rust0CoreLts] at h₁ h₂
    rw [h₁] at h₂
    exact Option.some.inj h₂

def stateRel (I₁ I₂ : Type) (s₁ : CoreExecState I₁) (s₂ : CoreExecState I₂) : Prop :=
  s₁.pc = s₂.pc ∧ s₁.stack = s₂.stack ∧ s₁.halted = s₂.halted

private theorem step_compile_wasm_exact
    (ins : UpqCoreInstr) (pc : Nat) (stk : List CoreVal)
    (ev : Option ObsEvent) (s₁' : CoreExecState UpqCoreInstr)
    (hStep : stepUpqInstr ins { pc := pc, stack := stk, halted := none } = some (ev, s₁')) :
    ∃ s₂', stepWasmInstr (compileInstrToWasm ins)
        { pc := pc, stack := stk, halted := none } = some (ev, s₂') ∧
      stateRel UpqCoreInstr WasmCoreInstr s₁' s₂' := by
  cases ins with
  | pushInt v =>
    simp [stepUpqInstr] at hStep
    rcases hStep with ⟨rfl, rfl⟩
    exact ⟨{ pc := pc + 1, stack := .i64 v :: stk, halted := none }, rfl, rfl, rfl, rfl⟩
  | add =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons b r =>
      cases b with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 vb =>
        cases r with
        | nil => simp [stepUpqInstr] at hStep
        | cons a rest =>
          cases a with
          | agg _ _ => simp [stepUpqInstr] at hStep
          | i64 va =>
            simp [stepUpqInstr] at hStep
            rcases hStep with ⟨rfl, rfl⟩
            exact ⟨{ pc := pc + 1, stack := .i64 (va + vb) :: rest, halted := none },
              rfl, rfl, rfl, rfl⟩
  | mul =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons b r =>
      cases b with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 vb =>
        cases r with
        | nil => simp [stepUpqInstr] at hStep
        | cons a rest =>
          cases a with
          | agg _ _ => simp [stepUpqInstr] at hStep
          | i64 va =>
            simp [stepUpqInstr] at hStep
            rcases hStep with ⟨rfl, rfl⟩
            exact ⟨{ pc := pc + 1, stack := .i64 (va * vb) :: rest, halted := none },
              rfl, rfl, rfl, rfl⟩
  | structNew n =>
    simp only [stepUpqInstr] at hStep
    cases hEv : evalAggOp 0 n stk with
    | none => simp [hEv] at hStep
    | some stk' =>
      simp [hEv] at hStep
      rcases hStep with ⟨rfl, rfl⟩
      exact ⟨{ pc := pc + 1, stack := stk', halted := none },
        by simp [compileInstrToWasm, stepWasmInstr, hEv], rfl, rfl, rfl⟩
  | structProj i =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp only [stepUpqInstr] at hStep
        cases hGet : listGetD fields i with
        | none => simp [hGet] at hStep
        | some v =>
          simp [hGet] at hStep
          rcases hStep with ⟨rfl, rfl⟩
          exact ⟨{ pc := pc + 1, stack := v :: rest, halted := none },
            by simp [compileInstrToWasm, stepWasmInstr, hGet], rfl, rfl, rfl⟩
  | enumNew t n =>
    simp only [stepUpqInstr] at hStep
    cases hEv : evalAggOp t n stk with
    | none => simp [hEv] at hStep
    | some stk' =>
      simp [hEv] at hStep
      rcases hStep with ⟨rfl, rfl⟩
      exact ⟨{ pc := pc + 1, stack := stk', halted := none },
        by simp [compileInstrToWasm, stepWasmInstr, hEv], rfl, rfl, rfl⟩
  | enumTag =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := .i64 (Int.ofNat t) :: rest, halted := none },
          rfl, rfl, rfl, rfl⟩
  | enumPayload i =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp only [stepUpqInstr] at hStep
        cases hGet : listGetD fields i with
        | none => simp [hGet] at hStep
        | some v =>
          simp [hGet] at hStep
          rcases hStep with ⟨rfl, rfl⟩
          exact ⟨{ pc := pc + 1, stack := v :: rest, halted := none },
            by simp [compileInstrToWasm, stepWasmInstr, hGet], rfl, rfl, rfl⟩
  | emitPrint =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 v =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := rest, halted := none }, rfl, rfl, rfl, rfl⟩
  | haltRet =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 v =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := .i64 v :: rest, halted := some v },
          rfl, rfl, rfl, rfl⟩

private theorem step_compile_rust0_exact
    (ins : UpqCoreInstr) (pc : Nat) (stk : List CoreVal)
    (ev : Option ObsEvent) (s₁' : CoreExecState UpqCoreInstr)
    (hStep : stepUpqInstr ins { pc := pc, stack := stk, halted := none } = some (ev, s₁')) :
    ∃ s₂', stepRust0Instr (compileInstrToRust0 ins)
        { pc := pc, stack := stk, halted := none } = some (ev, s₂') ∧
      stateRel UpqCoreInstr Rust0CoreInstr s₁' s₂' := by
  cases ins with
  | pushInt v =>
    simp [stepUpqInstr] at hStep
    rcases hStep with ⟨rfl, rfl⟩
    exact ⟨{ pc := pc + 1, stack := .i64 v :: stk, halted := none }, rfl, rfl, rfl, rfl⟩
  | add =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons b r =>
      cases b with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 vb =>
        cases r with
        | nil => simp [stepUpqInstr] at hStep
        | cons a rest =>
          cases a with
          | agg _ _ => simp [stepUpqInstr] at hStep
          | i64 va =>
            simp [stepUpqInstr] at hStep
            rcases hStep with ⟨rfl, rfl⟩
            exact ⟨{ pc := pc + 1, stack := .i64 (va + vb) :: rest, halted := none },
              rfl, rfl, rfl, rfl⟩
  | mul =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons b r =>
      cases b with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 vb =>
        cases r with
        | nil => simp [stepUpqInstr] at hStep
        | cons a rest =>
          cases a with
          | agg _ _ => simp [stepUpqInstr] at hStep
          | i64 va =>
            simp [stepUpqInstr] at hStep
            rcases hStep with ⟨rfl, rfl⟩
            exact ⟨{ pc := pc + 1, stack := .i64 (va * vb) :: rest, halted := none },
              rfl, rfl, rfl, rfl⟩
  | structNew n =>
    simp only [stepUpqInstr] at hStep
    cases hEv : evalAggOp 0 n stk with
    | none => simp [hEv] at hStep
    | some stk' =>
      simp [hEv] at hStep
      rcases hStep with ⟨rfl, rfl⟩
      exact ⟨{ pc := pc + 1, stack := stk', halted := none },
        by simp [compileInstrToRust0, stepRust0Instr, hEv], rfl, rfl, rfl⟩
  | structProj i =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp only [stepUpqInstr] at hStep
        cases hGet : listGetD fields i with
        | none => simp [hGet] at hStep
        | some v =>
          simp [hGet] at hStep
          rcases hStep with ⟨rfl, rfl⟩
          exact ⟨{ pc := pc + 1, stack := v :: rest, halted := none },
            by simp [compileInstrToRust0, stepRust0Instr, hGet], rfl, rfl, rfl⟩
  | enumNew t n =>
    simp only [stepUpqInstr] at hStep
    cases hEv : evalAggOp t n stk with
    | none => simp [hEv] at hStep
    | some stk' =>
      simp [hEv] at hStep
      rcases hStep with ⟨rfl, rfl⟩
      exact ⟨{ pc := pc + 1, stack := stk', halted := none },
        by simp [compileInstrToRust0, stepRust0Instr, hEv], rfl, rfl, rfl⟩
  | enumTag =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := .i64 (Int.ofNat t) :: rest, halted := none },
          rfl, rfl, rfl, rfl⟩
  | enumPayload i =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | i64 _ => simp [stepUpqInstr] at hStep
      | agg t fields =>
        simp only [stepUpqInstr] at hStep
        cases hGet : listGetD fields i with
        | none => simp [hGet] at hStep
        | some v =>
          simp [hGet] at hStep
          rcases hStep with ⟨rfl, rfl⟩
          exact ⟨{ pc := pc + 1, stack := v :: rest, halted := none },
            by simp [compileInstrToRust0, stepRust0Instr, hGet], rfl, rfl, rfl⟩
  | emitPrint =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 v =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := rest, halted := none }, rfl, rfl, rfl, rfl⟩
  | haltRet =>
    cases stk with
    | nil => simp [stepUpqInstr] at hStep
    | cons top rest =>
      cases top with
      | agg _ _ => simp [stepUpqInstr] at hStep
      | i64 v =>
        simp [stepUpqInstr] at hStep
        rcases hStep with ⟨rfl, rfl⟩
        exact ⟨{ pc := pc + 1, stack := .i64 v :: rest, halted := some v },
          rfl, rfl, rfl, rfl⟩

/-- T1 abstract stack-VM forward simulation from `UpqCoreProg` to `WasmCoreProg`. -/
def upqToWasmForwardSim (p : UpqCoreProg) :
    ForwardSim (upqCoreLts p) (wasmCoreLts (compileUpqToWasm p)) where
  rel := stateRel UpqCoreInstr WasmCoreInstr
  simInit := ⟨rfl, rfl, rfl⟩
  simFinal := by
    intro s₁ s₂ code ⟨_, _, hhalt⟩ hf
    simp only [upqCoreLts, wasmCoreLts] at hf ⊢
    rw [← hhalt]; exact hf
  simStep := by
    intro s₁ s₁' s₂ ev hRel ⟨ins, hGet, hStep⟩
    obtain ⟨hpc, hstk, hhalt⟩ := hRel
    cases s₁ with
    | mk pc₁ stk₁ halt₁ =>
      cases s₂ with
      | mk pc₂ stk₂ halt₂ =>
        simp only at hpc hstk hhalt
        subst hpc hstk hhalt
        cases halt₁ with
        | some _ => simp [stepUpqInstr] at hStep
        | none =>
          obtain ⟨s₂', hWasmStep, hRel'⟩ := step_compile_wasm_exact ins pc₁ stk₁ ev s₁' hStep
          have hGetW : progGet (compileUpqToWasm p) pc₁ = some (compileInstrToWasm ins) := by
            simp [compileUpqToWasm, progGet_map, hGet]
          refine ⟨s₂', ?_, hRel'⟩
          have hStepLts : (wasmCoreLts (compileUpqToWasm p)).step
              { pc := pc₁, stack := stk₁, halted := none } ev s₂' :=
            ⟨compileInstrToWasm ins, hGetW, hWasmStep⟩
          have hRefl : StarStep (wasmCoreLts (compileUpqToWasm p)) s₂' [] s₂' :=
            @StarStep.refl (wasmCoreLts (compileUpqToWasm p)) s₂'
          have hOne : StarStep (wasmCoreLts (compileUpqToWasm p))
              { pc := pc₁, stack := stk₁, halted := none } (emitObs ev ++ []) s₂' :=
            StarStep.step hStepLts hRefl
          simpa using hOne

/-- T1 abstract stack-VM forward simulation from `UpqCoreProg` to `Rust0CoreProg`. -/
def upqToRust0ForwardSim (p : UpqCoreProg) :
    ForwardSim (upqCoreLts p) (rust0CoreLts (compileUpqToRust0 p)) where
  rel := stateRel UpqCoreInstr Rust0CoreInstr
  simInit := ⟨rfl, rfl, rfl⟩
  simFinal := by
    intro s₁ s₂ code ⟨_, _, hhalt⟩ hf
    simp only [upqCoreLts, rust0CoreLts] at hf ⊢
    rw [← hhalt]; exact hf
  simStep := by
    intro s₁ s₁' s₂ ev hRel ⟨ins, hGet, hStep⟩
    obtain ⟨hpc, hstk, hhalt⟩ := hRel
    cases s₁ with
    | mk pc₁ stk₁ halt₁ =>
      cases s₂ with
      | mk pc₂ stk₂ halt₂ =>
        simp only at hpc hstk hhalt
        subst hpc hstk hhalt
        cases halt₁ with
        | some _ => simp [stepUpqInstr] at hStep
        | none =>
          obtain ⟨s₂', hRustStep, hRel'⟩ := step_compile_rust0_exact ins pc₁ stk₁ ev s₁' hStep
          have hGetR : progGet (compileUpqToRust0 p) pc₁ = some (compileInstrToRust0 ins) := by
            simp [compileUpqToRust0, progGet_map, hGet]
          refine ⟨s₂', ?_, hRel'⟩
          have hStepLts : (rust0CoreLts (compileUpqToRust0 p)).step
              { pc := pc₁, stack := stk₁, halted := none } ev s₂' :=
            ⟨compileInstrToRust0 ins, hGetR, hRustStep⟩
          have hRefl : StarStep (rust0CoreLts (compileUpqToRust0 p)) s₂' [] s₂' :=
            @StarStep.refl (rust0CoreLts (compileUpqToRust0 p)) s₂'
          have hOne : StarStep (rust0CoreLts (compileUpqToRust0 p))
              { pc := pc₁, stack := stk₁, halted := none } (emitObs ev ++ []) s₂' :=
            StarStep.step hStepLts hRefl
          simpa using hOne

/-- T1 toy stack-VM multi-target soundness: any terminating abstract `UpqCoreProg` compiles
to trace- and exit-code-equivalent `WasmCoreProg` and `Rust0CoreProg` (not real L3 codegen). -/
theorem concrete_multi_target_bisim (p : UpqCoreProg)
    {tr : List ObsEvent} {code : Int}
    (hUpq : Terminates (upqCoreLts p) tr code) :
    Terminates (wasmCoreLts (compileUpqToWasm p)) tr code ∧
    Terminates (rust0CoreLts (compileUpqToRust0 p)) tr code :=
  ⟨forward_sim_preserves_termination (upqToWasmForwardSim p) hUpq,
   forward_sim_preserves_termination (upqToRust0ForwardSim p) hUpq⟩

/-! ## 6. BitVec-64 Constant-Time Semantics & Non-Interference (`ct_taint_free_trace_equiv`) -/

inductive CtLeakWordEvent where
  | alu (pc : Nat) (opTag : Nat) (latency : Nat)
  | branch (pc : Nat) (taken : Bool)
  | memAccess (pc : Nat) (addr : Nat)
  deriving DecidableEq, Repr

inductive CtWordInstr where
  | ctSelect (dst condReg trueReg falseReg : RegId)
  | ctXor (dst lhs rhs : RegId)
  | ctOr (dst lhs rhs : RegId)
  | ctSub (dst lhs rhs : RegId)
  | pubBranch (condReg : RegId)
  | pubLoad (dst addrReg : RegId)
  deriving DecidableEq, Repr

abbrev WordRegFile := RegId → BitVec 64

def WordRegFile.set (rf : WordRegFile) (r : RegId) (v : BitVec 64) : WordRegFile :=
  fun q => if q == r then v else rf q

def CtWordInstr.taintFree (isSecret : RegId → Bool) : CtWordInstr → Bool
  | .ctSelect _ _ _ _ => true
  | .ctXor _ _ _ => true
  | .ctOr _ _ _ => true
  | .ctSub _ _ _ => true
  | .pubBranch c => !isSecret c
  | .pubLoad _ addr => !isSecret addr

def stepCtWordInstr (pc : Nat) (rf : WordRegFile) (ins : CtWordInstr) :
    WordRegFile × CtLeakWordEvent :=
  match ins with
  | .ctSelect dst c t f =>
    let v := if rf c != 0 then rf t else rf f
    (rf.set dst v, .alu pc 1 1)
  | .ctXor dst a b =>
    (rf.set dst (rf a ^^^ rf b), .alu pc 2 1)
  | .ctOr dst a b =>
    (rf.set dst (rf a ||| rf b), .alu pc 3 1)
  | .ctSub dst a b =>
    (rf.set dst (rf a - rf b), .alu pc 4 1)
  | .pubBranch c =>
    (rf, .branch pc (rf c != 0))
  | .pubLoad dst addr =>
    (rf.set dst (rf addr), .memAccess pc (rf addr).toNat)

def evalCtWordProgram (pc : Nat) (rf : WordRegFile) :
    List CtWordInstr → WordRegFile × List CtLeakWordEvent
  | [] => (rf, [])
  | ins :: rest =>
    let (rf₁, ev) := stepCtWordInstr pc rf ins
    let (rf₂, tr) := evalCtWordProgram (pc + 1) rf₁ rest
    (rf₂, ev :: tr)

def LowEquiv (isSecret : RegId → Bool) (rf₁ rf₂ : WordRegFile) : Prop :=
  ∀ r : RegId, isSecret r = false → rf₁ r = rf₂ r

private theorem wordRegFile_set_secret_preserves_low
    (isSecret : RegId → Bool) (rf₁ rf₂ : WordRegFile)
    (hLow : LowEquiv isSecret rf₁ rf₂) (dst : RegId) (hSec : isSecret dst = true)
    (v₁ v₂ : BitVec 64) :
    LowEquiv isSecret (rf₁.set dst v₁) (rf₂.set dst v₂) := by
  intro r hr
  have hne : (r == dst) = false := by
    cases hEq : (r == dst)
    · rfl
    · have : r = dst := beq_iff_eq.mp hEq
      subst this
      rw [hr] at hSec
      cases hSec
  simp [WordRegFile.set, hne, hLow r hr]

private theorem wordRegFile_set_same_preserves_low
    (isSecret : RegId → Bool) (rf₁ rf₂ : WordRegFile)
    (hLow : LowEquiv isSecret rf₁ rf₂) (dst : RegId) (v : BitVec 64) :
    LowEquiv isSecret (rf₁.set dst v) (rf₂.set dst v) := by
  intro r hr
  unfold WordRegFile.set
  by_cases hEq : (r == dst) = true
  · simp [hEq]
  · simp [hEq, hLow r hr]

/-- Static non-interference discipline: secret-tainted outputs stay in secret registers,
public outputs depend only on public inputs, and branches/loads use public operands. -/
def CtWordInstr.taintSafe (isSecret : RegId → Bool) : CtWordInstr → Prop
  | .ctSelect dst c t f =>
    isSecret dst = true ∨
      (isSecret c = false ∧ isSecret t = false ∧ isSecret f = false)
  | .ctXor dst a b =>
    isSecret dst = true ∨ (isSecret a = false ∧ isSecret b = false)
  | .ctOr dst a b =>
    isSecret dst = true ∨ (isSecret a = false ∧ isSecret b = false)
  | .ctSub dst a b =>
    isSecret dst = true ∨ (isSecret a = false ∧ isSecret b = false)
  | .pubBranch c => isSecret c = false
  | .pubLoad _ addr => isSecret addr = false

def CtProgramTaintSafe (isSecret : RegId → Bool) : List CtWordInstr → Prop
  | [] => True
  | ins :: rest => ins.taintSafe isSecret ∧ CtProgramTaintSafe isSecret rest

private theorem stepCtWordInstr_taintSafe_sound
    (isSecret : RegId → Bool) (pc : Nat) (ins : CtWordInstr)
    (hSafe : ins.taintSafe isSecret)
    (rf₁ rf₂ : WordRegFile) (hLow : LowEquiv isSecret rf₁ rf₂) :
    LowEquiv isSecret (stepCtWordInstr pc rf₁ ins).1 (stepCtWordInstr pc rf₂ ins).1 ∧
    (stepCtWordInstr pc rf₁ ins).2 = (stepCtWordInstr pc rf₂ ins).2 := by
  cases ins with
  | ctSelect dst c t f =>
    dsimp only [stepCtWordInstr]
    refine ⟨?_, rfl⟩
    cases hSafe with
    | inl hSec => exact wordRegFile_set_secret_preserves_low isSecret rf₁ rf₂ hLow dst hSec _ _
    | inr hPub =>
      obtain ⟨hc, ht, hf⟩ := hPub
      rw [hLow c hc, hLow t ht, hLow f hf]
      exact wordRegFile_set_same_preserves_low isSecret rf₁ rf₂ hLow dst _
  | ctXor dst a b =>
    dsimp only [stepCtWordInstr]
    refine ⟨?_, rfl⟩
    cases hSafe with
    | inl hSec => exact wordRegFile_set_secret_preserves_low isSecret rf₁ rf₂ hLow dst hSec _ _
    | inr hPub =>
      obtain ⟨ha, hb⟩ := hPub
      rw [hLow a ha, hLow b hb]
      exact wordRegFile_set_same_preserves_low isSecret rf₁ rf₂ hLow dst _
  | ctOr dst a b =>
    dsimp only [stepCtWordInstr]
    refine ⟨?_, rfl⟩
    cases hSafe with
    | inl hSec => exact wordRegFile_set_secret_preserves_low isSecret rf₁ rf₂ hLow dst hSec _ _
    | inr hPub =>
      obtain ⟨ha, hb⟩ := hPub
      rw [hLow a ha, hLow b hb]
      exact wordRegFile_set_same_preserves_low isSecret rf₁ rf₂ hLow dst _
  | ctSub dst a b =>
    dsimp only [stepCtWordInstr]
    refine ⟨?_, rfl⟩
    cases hSafe with
    | inl hSec => exact wordRegFile_set_secret_preserves_low isSecret rf₁ rf₂ hLow dst hSec _ _
    | inr hPub =>
      obtain ⟨ha, hb⟩ := hPub
      rw [hLow a ha, hLow b hb]
      exact wordRegFile_set_same_preserves_low isSecret rf₁ rf₂ hLow dst _
  | pubBranch c =>
    simp only [stepCtWordInstr]
    exact ⟨hLow, by rw [hLow c hSafe]⟩
  | pubLoad dst addr =>
    simp only [stepCtWordInstr]
    have hAddr : rf₁ addr = rf₂ addr := hLow addr hSafe
    rw [hAddr]
    exact ⟨wordRegFile_set_same_preserves_low isSecret rf₁ rf₂ hLow dst (rf₂ addr), rfl⟩

/-- **Constant-Time BitVec-64 Trace Non-Interference (`ct_taint_free_trace_equiv`)**:
derives both `LowEquiv` preservation and identical `CtLeakWordEvent` traces directly from
the static `CtProgramTaintSafe` discipline (zero assumed `LowEquiv`-preservation premise). -/
theorem ct_taint_free_trace_equiv
    (isSecret : RegId → Bool) (pc : Nat) (prog : List CtWordInstr)
    (hSafe : CtProgramTaintSafe isSecret prog)
    (rf₁ rf₂ : WordRegFile) (hLow : LowEquiv isSecret rf₁ rf₂) :
    (evalCtWordProgram pc rf₁ prog).2 = (evalCtWordProgram pc rf₂ prog).2 := by
  induction prog generalizing pc rf₁ rf₂ with
  | nil => rfl
  | cons ins rest ih =>
    obtain ⟨hIns, hRest⟩ := hSafe
    obtain ⟨hLow', hEv⟩ := stepCtWordInstr_taintSafe_sound isSecret pc ins hIns rf₁ rf₂ hLow
    have hTail := ih (pc + 1) hRest
      (stepCtWordInstr pc rf₁ ins).1
      (stepCtWordInstr pc rf₂ ins).1
      hLow'
    simp only [evalCtWordProgram]
    rw [hEv, hTail]

end Gift.Refinement.BackendBisimulation
