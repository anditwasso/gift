-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-!
# Gift 23: `gift-vm` Register-Based Typed Bytecode ISA, Weighted Fuel Termination,
# and Path-C DDC Compiler-to-VM Semantic Equivalence

Abstract unbounded-`Int` ISA, weighted fuel termination, and straight-line expression
compiler metatheory (`crates/gift-vm` additionally enforces bounded `i128` overflow
checking and `u16` register-index bounds on top of this metatheory).
-/

namespace Gift23

inductive Instr where
  | loadImm (dst : Nat) (val : Int)
  | mov (dst src : Nat)
  | add (dst r1 r2 : Nat)
  | sub (dst r1 r2 : Nat)
  | mul (dst r1 r2 : Nat)
  | jmp (target : Nat)
  | brZero (reg target : Nat)
  | ret (reg : Nat)
  deriving Repr, DecidableEq

def fuelCost : Instr → Nat
  | .mul _ _ _ => 2
  | _          => 1

theorem fuelCost_pos (i : Instr) : fuelCost i ≥ 1 := by
  cases i <;> simp [fuelCost]

abbrev RegFile := Nat → Int

def RegFile.set (regs : RegFile) (r : Nat) (v : Int) : RegFile :=
  fun k => if k == r then v else regs k

theorem RegFile.set_eq (regs : RegFile) (r : Nat) (v : Int) : (regs.set r v) r = v := by
  simp [RegFile.set]

theorem RegFile.set_ne (regs : RegFile) (r k : Nat) (v : Int) (h : k ≠ r) :
    (regs.set r v) k = regs k := by
  simp [RegFile.set, h]

structure VmState where
  pc : Nat
  regs : RegFile
  fuel : Nat

inductive VmOutcome where
  | halted (val : Int)
  | outOfFuel
  | pcOutOfBounds
  | running (st : VmState)

def vmStep (prog : List Instr) (st : VmState) : VmOutcome :=
  match prog[st.pc]? with
  | none => .pcOutOfBounds
  | some instr =>
    let cost := fuelCost instr
    if st.fuel < cost then .outOfFuel
    else
      let fuel' := st.fuel - cost
      match instr with
      | .loadImm dst val => .running { pc := st.pc + 1, regs := st.regs.set dst val, fuel := fuel' }
      | .mov dst src     => .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs src), fuel := fuel' }
      | .add dst r1 r2   => .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 + st.regs r2), fuel := fuel' }
      | .sub dst r1 r2   => .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 - st.regs r2), fuel := fuel' }
      | .mul dst r1 r2   => .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 * st.regs r2), fuel := fuel' }
      | .jmp target      => .running { pc := target, regs := st.regs, fuel := fuel' }
      | .brZero reg target =>
        if st.regs reg == 0 then .running { pc := target, regs := st.regs, fuel := fuel' }
        else .running { pc := st.pc + 1, regs := st.regs, fuel := fuel' }
      | .ret reg => .halted (st.regs reg)

theorem vmStep_fuel_decreases (prog : List Instr) (st st' : VmState)
    (h : vmStep prog st = .running st') : st'.fuel < st.fuel := by
  unfold vmStep at h
  cases hget : prog[st.pc]? with
  | none => rw [hget] at h; cases h
  | some instr =>
    rw [hget] at h
    have hpos : fuelCost instr ≥ 1 := fuelCost_pos instr
    by_cases hlt : st.fuel < fuelCost instr
    · simp [hlt] at h
    · simp [hlt] at h
      cases instr with
      | loadImm _ _ | mov _ _ | add _ _ _ | sub _ _ _ | mul _ _ _ | jmp _ =>
        cases h; dsimp; omega
      | brZero _ _ => dsimp at h; split at h <;> (cases h; dsimp; omega)
      | ret _ => cases h

theorem vmStep_fuel_exact_drop (prog : List Instr) (st st' : VmState) (instr : Instr)
    (hget : prog[st.pc]? = some instr) (hstep : vmStep prog st = .running st') :
    st'.fuel + fuelCost instr = st.fuel ∧ fuelCost instr ≤ st.fuel := by
  unfold vmStep at hstep
  rw [hget] at hstep
  by_cases hlt : st.fuel < fuelCost instr
  · simp [hlt] at hstep
  · simp [hlt] at hstep
    cases instr with
    | loadImm _ _ | mov _ _ | add _ _ _ | sub _ _ _ | mul _ _ _ | jmp _ =>
      cases hstep; dsimp; omega
    | brZero _ _ => dsimp at hstep; split at hstep <;> (cases hstep; dsimp; omega)
    | ret _ => cases hstep

def vmRunAux (prog : List Instr) (st : VmState) : (VmOutcome × Nat) :=
  match hstep : vmStep prog st with
  | .running st' =>
    have _ : st'.fuel < st.fuel := vmStep_fuel_decreases prog st st' hstep
    let (out, steps) := vmRunAux prog st'
    (out, steps + 1)
  | out => (out, 1)
termination_by st.fuel

def vmRun (prog : List Instr) (st : VmState) : VmOutcome := (vmRunAux prog st).1
def vmSteps (prog : List Instr) (st : VmState) : Nat := (vmRunAux prog st).2

/-- Fuel-bounded guaranteed termination: step count ≤ `initFuel + 1`. -/
theorem vmRun_terminates_within_fuel (prog : List Instr) (st : VmState) :
    (vmRunAux prog st).2 ≤ st.fuel + 1 := by
  induction hf : st.fuel using Nat.strongRecOn generalizing st with
  | ind n ih =>
    unfold vmRunAux
    split
    · next st' hstep =>
      have hlt : st'.fuel < st.fuel := vmStep_fuel_decreases prog st st' hstep
      have hrec := ih st'.fuel (hf ▸ hlt) st' rfl
      simp only []; omega
    · simp only []; omega

/-! ### Path-C DDC: Expression Compiler & Semantic Equivalence -/

inductive ArithExpr where
  | lit (v : Int)
  | add (e₁ e₂ : ArithExpr)
  | sub (e₁ e₂ : ArithExpr)
  | mul (e₁ e₂ : ArithExpr)
  deriving Repr, DecidableEq

def evalExpr : ArithExpr → Int
  | .lit v     => v
  | .add e₁ e₂ => evalExpr e₁ + evalExpr e₂
  | .sub e₁ e₂ => evalExpr e₁ - evalExpr e₂
  | .mul e₁ e₂ => evalExpr e₁ * evalExpr e₂

def compileExpr : ArithExpr → Nat → List Instr
  | .lit v, dst     => [.loadImm dst v]
  | .add e₁ e₂, dst => compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.add dst dst (dst + 1)]
  | .sub e₁ e₂, dst => compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.sub dst dst (dst + 1)]
  | .mul e₁ e₂, dst => compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.mul dst dst (dst + 1)]

def wcfUpper : ArithExpr → Nat
  | .lit _     => 1
  | .add e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 1
  | .sub e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 1
  | .mul e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 2

def blockFuelCost : List Instr → Nat
  | []            => 0
  | instr :: rest => fuelCost instr + blockFuelCost rest

theorem blockFuelCost_append (c₁ c₂ : List Instr) :
    blockFuelCost (c₁ ++ c₂) = blockFuelCost c₁ + blockFuelCost c₂ := by
  induction c₁ with
  | nil => simp [blockFuelCost]
  | cons _ _ ih => simp only [List.cons_append, blockFuelCost, ih]; omega

theorem compileExpr_fuel_eq_wcfUpper (e : ArithExpr) (dst : Nat) :
    blockFuelCost (compileExpr e dst) = wcfUpper e := by
  induction e generalizing dst with
  | lit _ => simp [compileExpr, blockFuelCost, fuelCost, wcfUpper]
  | add _ _ ih₁ ih₂ | sub _ _ ih₁ ih₂ | mul _ _ ih₁ ih₂ =>
    simp only [compileExpr, blockFuelCost_append, blockFuelCost, fuelCost, wcfUpper, ih₁, ih₂]

def execBlock : List Instr → RegFile → Nat → Option (RegFile × Nat)
  | [], regs, fuel => some (regs, fuel)
  | instr :: rest, regs, fuel =>
    let cost := fuelCost instr
    if fuel < cost then none
    else
      let fuel' := fuel - cost
      match instr with
      | .loadImm dst val => execBlock rest (regs.set dst val) fuel'
      | .mov dst src     => execBlock rest (regs.set dst (regs src)) fuel'
      | .add dst r1 r2   => execBlock rest (regs.set dst (regs r1 + regs r2)) fuel'
      | .sub dst r1 r2   => execBlock rest (regs.set dst (regs r1 - regs r2)) fuel'
      | .mul dst r1 r2   => execBlock rest (regs.set dst (regs r1 * regs r2)) fuel'
      | _                => none

theorem execBlock_append (c₁ c₂ : List Instr) (regs regs₁ : RegFile) (f f₁ : Nat)
    (h₁ : execBlock c₁ regs f = some (regs₁, f₁)) :
    execBlock (c₁ ++ c₂) regs f = execBlock c₂ regs₁ f₁ := by
  induction c₁ generalizing regs f with
  | nil => simp [execBlock] at h₁; rcases h₁ with ⟨rfl, rfl⟩; rfl
  | cons instr _ ih =>
    simp only [List.cons_append, execBlock] at h₁ ⊢
    by_cases hlt : f < fuelCost instr
    · simp [hlt] at h₁
    · simp [hlt] at h₁ ⊢
      cases instr <;> simp at h₁ ⊢ <;> exact ih _ _ h₁

theorem execBlock_fuel_conservation (c : List Instr) (regs regs' : RegFile) (f f' : Nat)
    (h : execBlock c regs f = some (regs', f')) :
    f' + blockFuelCost c = f ∧ blockFuelCost c ≤ f := by
  induction c generalizing regs f with
  | nil => simp [execBlock] at h; rcases h with ⟨_, rfl⟩; simp [blockFuelCost]
  | cons instr _ ih =>
    simp only [execBlock] at h
    by_cases hlt : f < fuelCost instr
    · simp [hlt] at h
    · simp [hlt] at h
      cases instr with
      | loadImm _ _ | mov _ _ | add _ _ _ | sub _ _ _ | mul _ _ _ =>
        have ⟨hsum, hle⟩ := ih _ _ h; simp only [blockFuelCost]; omega
      | jmp _ | brZero _ _ | ret _ => cases h

theorem execBlock_insufficient_fuel_none (c : List Instr) (regs : RegFile) (f : Nat)
    (hlt : f < blockFuelCost c) : execBlock c regs f = none := by
  cases hexec : execBlock c regs f with
  | none => rfl
  | some res =>
    rcases res with ⟨regs', f'⟩
    have ⟨_, hle⟩ := execBlock_fuel_conservation c regs regs' f f' hexec
    omega

/-- Path-C DDC Compiler-to-VM Semantic Equivalence & Register Frame Preservation. -/
theorem compileExpr_sound (e : ArithExpr) (dst : Nat) (regs : RegFile) (fuel : Nat)
    (hfuel : fuel ≥ wcfUpper e) :
    ∃ regs', execBlock (compileExpr e dst) regs fuel = some (regs', fuel - wcfUpper e) ∧
      regs' dst = evalExpr e ∧ (∀ r, r < dst → regs' r = regs r) := by
  induction e generalizing dst regs fuel with
  | lit v =>
    refine ⟨regs.set dst v, ?_, by simp [evalExpr, RegFile.set],
      fun r hr => RegFile.set_ne regs dst r v (Nat.ne_of_lt hr)⟩
    simp [compileExpr, execBlock, fuelCost, wcfUpper] at hfuel ⊢; omega
  | add e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel (by omega)
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) (by omega)
    refine ⟨regs₂.set dst (regs₂ dst + regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge1 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 1) := by omega
      simp [hge1, wcfUpper]; omega
    · rw [RegFile.set_eq, hframe₂ dst (Nat.lt_succ_self dst), hval₁, hval₂]; rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr),
        hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr
  | sub e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel (by omega)
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) (by omega)
    refine ⟨regs₂.set dst (regs₂ dst - regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge1 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 1) := by omega
      simp [hge1, wcfUpper]; omega
    · rw [RegFile.set_eq, hframe₂ dst (Nat.lt_succ_self dst), hval₁, hval₂]; rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr),
        hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr
  | mul e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel (by omega)
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) (by omega)
    refine ⟨regs₂.set dst (regs₂ dst * regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge2 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 2) := by omega
      simp [hge2, wcfUpper]; omega
    · rw [RegFile.set_eq, hframe₂ dst (Nat.lt_succ_self dst), hval₁, hval₂]; rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr),
        hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr

end Gift23
