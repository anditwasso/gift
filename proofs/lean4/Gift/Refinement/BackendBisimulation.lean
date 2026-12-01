-- SPDX-License-Identifier: MPL-2.0
/-
  Gift Core v1.0 L2 IR/Backend Refinement — UPQ SSA Observable Trace Semantics,
  Forward Simulation across ELF64 / Wasm32 / Rust-0, Branchless `ct_select`
  Constant-Time Trace Independence, and Multi-Target Observable Equivalence.

  Proof Tier: Level 2 (Wire/IR Refinement model mirroring `crates/gift-ir/`,
  `crates/gift-codegen/src/{elf64,wasm_emit,rust0_masterpiece,ct_closure}.rs`,
  and `examples/v1_showcase/04_ct_mac.gift`).
  Strictly: autoImplicit = false, relaxedAutoImplicit = false, warningAsError = true,
  0 sorry, 0 custom axioms, 0 unsafe, 0 partial.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.Refinement.BackendBisimulation

/-! ## 1. UPQ SSA Observable Trace Semantics & Labeled Transition Systems -/

/-- Observable events emitted by a UPQ SSA or lowered backend execution. -/
inductive ObsEvent where
  | printI64 (value : Int)
  | portIo   (portId : Nat) (payload : Int)
  | trap     (code : Nat)
  deriving DecidableEq, Repr

/-- Target lanes covered by the live cross-target equivalence suite. -/
inductive BackendTarget where
  | elf64X86_64
  | wasm32
  | rust0
  deriving DecidableEq, Repr

/-- Deterministic-capable labeled transition system over `ObsEvent`. -/
structure UpqLts where
  State : Type
  init  : State
  step  : State → Option ObsEvent → State → Prop
  final : State → Int → Prop

def emitObs : Option ObsEvent → List ObsEvent
  | none   => []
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

/-- `Terminates L tr code` holds when `L` transitions from `L.init` along observable trace `tr`
    to a final state with exit code `code`. -/
def Terminates (L : UpqLts) (tr : List ObsEvent) (code : Int) : Prop :=
  ∃ sf : L.State, StarStep L L.init tr sf ∧ L.final sf code

/-- Determinism of a labeled transition system (each step is unique, final states cannot step,
    and each final state has a unique exit code). -/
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
      obtain ⟨hev, hs⟩ := hDet.stepUnique hstep₁ hstep₂
      subst hev
      subst hs
      obtain ⟨hc, htr⟩ := ih hf₁ hrest₂
      exact ⟨hc, congrArg (emitObs _ ++ ·) htr⟩

/-! ## 2. Forward Simulation & Preservation of Termination and Exit Code -/

/-- Forward simulation from source UPQ LTS `src` to lowered backend LTS `tgt`. -/
structure ForwardSim (src tgt : UpqLts) where
  rel      : src.State → tgt.State → Prop
  simInit  : rel src.init tgt.init
  simFinal : ∀ {s₁ s₂ code}, rel s₁ s₂ → src.final s₁ code → tgt.final s₂ code
  simStep  : ∀ {s₁ s₁' s₂ ev},
               rel s₁ s₂ → src.step s₁ ev s₁' →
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

/-- Forward simulation preserves termination together with its exact observable trace and exit code. -/
theorem forward_sim_preserves_termination {src tgt : UpqLts}
    (sim : ForwardSim src tgt) {tr : List ObsEvent} {code : Int}
    (hTerm : Terminates src tr code) :
    Terminates tgt tr code := by
  obtain ⟨sf₁, hStar₁, hFin₁⟩ := hTerm
  obtain ⟨sf₂, hStar₂, hRel⟩ := forward_sim_preserves_star sim hStar₁ sim.simInit
  exact ⟨sf₂, hStar₂, sim.simFinal hRel hFin₁⟩

/-- Under target determinism, any terminating target run agrees with the simulated source run
    on both exit code and observable event trace. -/
theorem forward_sim_preserves_exit_code {src tgt : UpqLts}
    (sim : ForwardSim src tgt) (hDetTgt : DeterministicLts tgt)
    {trSrc trTgt : List ObsEvent} {codeSrc codeTgt : Int}
    (hSrc : Terminates src trSrc codeSrc)
    (hTgt : Terminates tgt trTgt codeTgt) :
    codeSrc = codeTgt ∧ trSrc = trTgt := by
  have hSimTgt : Terminates tgt trSrc codeSrc :=
    forward_sim_preserves_termination sim hSrc
  obtain ⟨sf₁, hStar₁, hFin₁⟩ := hSimTgt
  obtain ⟨sf₂, hStar₂, hFin₂⟩ := hTgt
  exact deterministic_terminates_unique hDetTgt hStar₁ hFin₁ hStar₂ hFin₂

/-! ## 3. Branchless `ct_select` Constant-Time Trace Independence -/

/-- Side-channel leakage event visible to an attacker observing control flow (PC)
    and memory addresses (never register data values). -/
inductive CtLeakEvent where
  | aluStep (pc : Nat) (opTag : Nat)
  deriving DecidableEq, Repr

/-- Register identifier in the constant-time straight-line IR. -/
abbrev RegId := Nat

/-- Straight-line branchless CT instruction set (zero secret-dependent branches or loads). -/
inductive CtInstr where
  | ctSelect (dst condReg trueReg falseReg : RegId)
  | ctXor    (dst lhs rhs : RegId)
  | ctOr     (dst lhs rhs : RegId)
  | ctSub    (dst lhs rhs : RegId)
  deriving DecidableEq, Repr

def CtInstr.opTag : CtInstr → Nat
  | .ctSelect _ _ _ _ => 1
  | .ctXor _ _ _      => 2
  | .ctOr _ _ _       => 3
  | .ctSub _ _ _      => 4

/-- Register file mapping `RegId` to `Int`. -/
abbrev RegFile := RegId → Int

def RegFile.set (rf : RegFile) (r : RegId) (v : Int) : RegFile :=
  fun q => if q == r then v else rf q

/-- Branchless constant-time select semantics: returns `a` when `cond ≠ 0`, else `b`. -/
def ctSelectVal (cond a b : Int) : Int :=
  if cond != 0 then a else b

/-- Single-step execution of a branchless CT instruction returning `(nextRegFile, leakEvent)`. -/
def stepCtInstr (pc : Nat) (rf : RegFile) (ins : CtInstr) : RegFile × CtLeakEvent :=
  let rf' := match ins with
    | .ctSelect dst c t f => rf.set dst (ctSelectVal (rf c) (rf t) (rf f))
    | .ctXor dst a b      => rf.set dst (Int.ofNat (rf a).natAbs - Int.ofNat (rf b).natAbs)
    | .ctOr dst a b       => rf.set dst (rf a + rf b)
    | .ctSub dst a b      => rf.set dst (rf a - rf b)
  (rf', .aluStep pc ins.opTag)

/-- Multi-step execution of a straight-line CT program returning `(finalRegFile, leakTrace)`. -/
def evalCtProgram (pc : Nat) (rf : RegFile) : List CtInstr → RegFile × List CtLeakEvent
  | [] => (rf, [])
  | ins :: rest =>
    let (rf₁, ev) := stepCtInstr pc rf ins
    let (rf₂, tr) := evalCtProgram (pc + 1) rf₁ rest
    (rf₂, ev :: tr)

theorem stepCtInstr_leak_independent (pc : Nat) (rf₁ rf₂ : RegFile) (ins : CtInstr) :
    (stepCtInstr pc rf₁ ins).2 = (stepCtInstr pc rf₂ ins).2 := rfl

/-- Executing a branchless `ct_select` (and any straight-line program built from branchless CT ops)
    produces the exact same side-channel leakage trace regardless of secret register values. -/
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

/-- Coordinated compilation bundle from one UPQ SSA source LTS to ELF64, Wasm32, and Rust-0. -/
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

/-- Given a terminating UPQ SSA source program, ELF64, Wasm32, and Rust-0 all terminate with
    the identical observable trace and exit code, and any terminating executions across the
    three targets must agree pairwise on both exit code and trace. -/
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
  have hTElf  := forward_sim_preserves_termination B.simElf hSrc
  have hTWasm := forward_sim_preserves_termination B.simWasm hSrc
  have hTRust := forward_sim_preserves_termination B.simRust hSrc
  have ⟨hCElf, hTrElf⟩   := forward_sim_preserves_exit_code B.simElf B.detElf hSrc hElf
  have ⟨hCWasm, hTrWasm⟩ := forward_sim_preserves_exit_code B.simWasm B.detWasm hSrc hWasm
  have ⟨hCRust, hTrRust⟩ := forward_sim_preserves_exit_code B.simRust B.detRust hSrc hRust
  refine ⟨⟨hTElf, hTWasm, hTRust⟩, ?_, ?_⟩
  · exact ⟨hCElf.symm.trans hCWasm, hCWasm.symm.trans hCRust, hCElf.symm⟩
  · exact ⟨hTrElf.symm.trans hTrWasm, hTrWasm.symm.trans hTrRust, hTrElf.symm⟩

end Gift.Refinement.BackendBisimulation
