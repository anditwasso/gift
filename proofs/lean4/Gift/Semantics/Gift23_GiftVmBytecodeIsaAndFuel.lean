-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-!
  Gift v1.0–v2.0 Formal Verification Suite — Module 23
  `gift-vm` Register-Based Typed Bytecode ISA, Weighted Fuel Termination,
  and Path-C DDC Compiler-to-VM Semantic Equivalence

  Verification Boundary:
  `Gift23` formalizes the unbounded-`Int` abstract ISA (`Nat`-indexed registers,
  mathematical `Int` arithmetic), weighted fuel termination, and straight-line
  expression compiler metatheory. It is an abstract semantic model rather than a
  bit-level mirror of the concrete Rust runtime: `crates/gift-vm` additionally
  enforces bounded `i128` overflow checking (`VmOutcome::ArithmeticOverflow`)
  and `u16` register-index bounds on top of this metatheory.
-/

namespace Gift23

/-- Register-based bytecode instructions for `gift-vm` (16-byte flat encoding model). -/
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

/-- Positive weighted fuel cost per instruction (static WCF model). -/
def fuelCost : Instr → Nat
  | .loadImm _ _ => 1
  | .mov _ _     => 1
  | .add _ _ _   => 1
  | .sub _ _ _   => 1
  | .mul _ _ _   => 2
  | .jmp _       => 1
  | .brZero _ _  => 1
  | .ret _       => 1

theorem fuelCost_pos (i : Instr) : fuelCost i ≥ 1 := by
  cases i <;> simp [fuelCost]

/-- Register file mapping register index to signed integer value. -/
abbrev RegFile := Nat → Int

def RegFile.set (regs : RegFile) (r : Nat) (v : Int) : RegFile :=
  fun k => if k == r then v else regs k

theorem RegFile.set_eq (regs : RegFile) (r : Nat) (v : Int) :
    (regs.set r v) r = v := by
  simp [RegFile.set]

theorem RegFile.set_ne (regs : RegFile) (r k : Nat) (v : Int) (h : k ≠ r) :
    (regs.set r v) k = regs k := by
  simp [RegFile.set, h]

/-- Machine state for `gift-vm`. -/
structure VmState where
  pc : Nat
  regs : RegFile
  fuel : Nat

/-- Outcome of running a bytecode program. -/
inductive VmOutcome where
  | halted (val : Int)
  | outOfFuel
  | pcOutOfBounds
  | running (st : VmState)

/-- Single fuel-metered bytecode execution step. -/
def vmStep (prog : List Instr) (st : VmState) : VmOutcome :=
  match prog[st.pc]? with
  | none => .pcOutOfBounds
  | some instr =>
    let cost := fuelCost instr
    if st.fuel < cost then
      .outOfFuel
    else
      let fuel' := st.fuel - cost
      match instr with
      | .loadImm dst val =>
        .running { pc := st.pc + 1, regs := st.regs.set dst val, fuel := fuel' }
      | .mov dst src =>
        .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs src), fuel := fuel' }
      | .add dst r1 r2 =>
        .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 + st.regs r2), fuel := fuel' }
      | .sub dst r1 r2 =>
        .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 - st.regs r2), fuel := fuel' }
      | .mul dst r1 r2 =>
        .running { pc := st.pc + 1, regs := st.regs.set dst (st.regs r1 * st.regs r2), fuel := fuel' }
      | .jmp target =>
        .running { pc := target, regs := st.regs, fuel := fuel' }
      | .brZero reg target =>
        if st.regs reg == 0 then
          .running { pc := target, regs := st.regs, fuel := fuel' }
        else
          .running { pc := st.pc + 1, regs := st.regs, fuel := fuel' }
      | .ret reg =>
        .halted (st.regs reg)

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
      | loadImm dst val =>
        cases h; dsimp; omega
      | mov dst src =>
        cases h; dsimp; omega
      | add dst r1 r2 =>
        cases h; dsimp; omega
      | sub dst r1 r2 =>
        cases h; dsimp; omega
      | mul dst r1 r2 =>
        cases h; dsimp; omega
      | jmp target =>
        cases h; dsimp; omega
      | brZero reg target =>
        dsimp at h
        split at h <;> (cases h; dsimp; omega)
      | ret reg =>
        cases h

theorem vmStep_zero_fuel_never_running (prog : List Instr) (st st' : VmState)
    (h0 : st.fuel = 0) : vmStep prog st ≠ .running st' := by
  intro hstep
  have hlt := vmStep_fuel_decreases prog st st' hstep
  omega

theorem vmStep_fuel_exact_drop (prog : List Instr) (st st' : VmState) (instr : Instr)
    (hget : prog[st.pc]? = some instr) (hstep : vmStep prog st = .running st') :
    st'.fuel + fuelCost instr = st.fuel ∧ fuelCost instr ≤ st.fuel := by
  unfold vmStep at hstep
  rw [hget] at hstep
  by_cases hlt : st.fuel < fuelCost instr
  · simp [hlt] at hstep
  · simp [hlt] at hstep
    cases instr with
    | loadImm dst val =>
      cases hstep; dsimp; omega
    | mov dst src =>
      cases hstep; dsimp; omega
    | add dst r1 r2 =>
      cases hstep; dsimp; omega
    | sub dst r1 r2 =>
      cases hstep; dsimp; omega
    | mul dst r1 r2 =>
      cases hstep; dsimp; omega
    | jmp target =>
      cases hstep; dsimp; omega
    | brZero reg target =>
      dsimp at hstep
      split at hstep <;> (cases hstep; dsimp; omega)
    | ret reg =>
      cases hstep

/-- Fuel-bounded multi-step interpreter returning final outcome and exact steps taken. -/
def vmRunAux (prog : List Instr) (st : VmState) : (VmOutcome × Nat) :=
  match hstep : vmStep prog st with
  | .running st' =>
    have _ : st'.fuel < st.fuel := vmStep_fuel_decreases prog st st' hstep
    let (out, steps) := vmRunAux prog st'
    (out, steps + 1)
  | out => (out, 1)
termination_by st.fuel

def vmRun (prog : List Instr) (st : VmState) : VmOutcome :=
  (vmRunAux prog st).1

def vmSteps (prog : List Instr) (st : VmState) : Nat :=
  (vmRunAux prog st).2

/-- Theorem 1: Fuel-Bounded Guaranteed Termination (step count ≤ initFuel + 1). -/
theorem vmRun_terminates_within_fuel (prog : List Instr) (st : VmState) :
    (vmRunAux prog st).2 ≤ st.fuel + 1 := by
  induction hf : st.fuel using Nat.strongRecOn generalizing st with
  | ind n ih =>
    unfold vmRunAux
    split
    · next st' hstep =>
      have hlt : st'.fuel < st.fuel := vmStep_fuel_decreases prog st st' hstep
      have hlt_n : st'.fuel < n := hf ▸ hlt
      have hrec := ih st'.fuel hlt_n st' rfl
      simp only []
      omega
    · next out =>
      simp only []
      omega

theorem vmRun_steps_pos (prog : List Instr) (st : VmState) :
    1 ≤ vmSteps prog st := by
  unfold vmSteps vmRunAux
  split
  · next st' hstep =>
    simp only []
    omega
  · next out =>
    simp only []
    omega

/-- Theorem 2: VM Execution Determinism (same program and state yield identical outcome). -/
theorem vmStep_deterministic (prog : List Instr) (st : VmState) (o₁ o₂ : VmOutcome)
    (h₁ : vmStep prog st = o₁) (h₂ : vmStep prog st = o₂) : o₁ = o₂ := by
  rw [← h₁, ← h₂]

theorem vmRun_deterministic (prog : List Instr) (st : VmState) (o₁ o₂ : VmOutcome)
    (h₁ : vmRun prog st = o₁) (h₂ : vmRun prog st = o₂) : o₁ = o₂ := by
  rw [← h₁, ← h₂]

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

/-- Compile expression to straight-line register bytecode placing result in `dst`,
    using only registers `≥ dst`. -/
def compileExpr : ArithExpr → Nat → List Instr
  | .lit v, dst => [.loadImm dst v]
  | .add e₁ e₂, dst =>
    compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.add dst dst (dst + 1)]
  | .sub e₁ e₂, dst =>
    compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.sub dst dst (dst + 1)]
  | .mul e₁ e₂, dst =>
    compileExpr e₁ dst ++ compileExpr e₂ (dst + 1) ++ [.mul dst dst (dst + 1)]

/-- Static worst-case fuel upper bound `WCF_upper` for straight-line expression code. -/
def wcfUpper : ArithExpr → Nat
  | .lit _     => 1
  | .add e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 1
  | .sub e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 1
  | .mul e₁ e₂ => wcfUpper e₁ + wcfUpper e₂ + 2

/-- Cumulative static fuel cost of a straight-line instruction block. -/
def blockFuelCost : List Instr → Nat
  | []            => 0
  | instr :: rest => fuelCost instr + blockFuelCost rest

theorem blockFuelCost_append (c₁ c₂ : List Instr) :
    blockFuelCost (c₁ ++ c₂) = blockFuelCost c₁ + blockFuelCost c₂ := by
  induction c₁ with
  | nil =>
    simp [blockFuelCost]
  | cons instr rest ih =>
    simp only [List.cons_append, blockFuelCost, ih]
    omega

theorem wcfUpper_pos (e : ArithExpr) : 1 ≤ wcfUpper e := by
  induction e with
  | lit _ =>
    simp [wcfUpper]
  | add _ _ ih₁ ih₂ =>
    simp only [wcfUpper]
    omega
  | sub _ _ ih₁ ih₂ =>
    simp only [wcfUpper]
    omega
  | mul _ _ ih₁ ih₂ =>
    simp only [wcfUpper]
    omega

theorem compileExpr_fuel_eq_wcfUpper (e : ArithExpr) (dst : Nat) :
    blockFuelCost (compileExpr e dst) = wcfUpper e := by
  induction e generalizing dst with
  | lit v =>
    simp [compileExpr, blockFuelCost, fuelCost, wcfUpper]
  | add e₁ e₂ ih₁ ih₂ =>
    simp only [compileExpr, blockFuelCost_append, blockFuelCost, fuelCost, wcfUpper, ih₁, ih₂]
    omega
  | sub e₁ e₂ ih₁ ih₂ =>
    simp only [compileExpr, blockFuelCost_append, blockFuelCost, fuelCost, wcfUpper, ih₁, ih₂]
    omega
  | mul e₁ e₂ ih₁ ih₂ =>
    simp only [compileExpr, blockFuelCost_append, blockFuelCost, fuelCost, wcfUpper, ih₁, ih₂]
    omega

theorem compileExpr_nonempty (e : ArithExpr) (dst : Nat) :
    compileExpr e dst ≠ [] := by
  intro hnil
  have hcost := compileExpr_fuel_eq_wcfUpper e dst
  simp only [hnil, blockFuelCost] at hcost
  have hpos := wcfUpper_pos e
  omega

/-- Sequential straight-line execution of a code block over a register file with fuel. -/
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
  | nil =>
    simp [execBlock] at h₁
    rcases h₁ with ⟨rfl, rfl⟩
    rfl
  | cons instr rest ih =>
    simp only [List.cons_append, execBlock] at h₁ ⊢
    by_cases hlt : f < fuelCost instr
    · simp [hlt] at h₁
    · simp [hlt] at h₁ ⊢
      cases instr <;> simp at h₁ ⊢
      · exact ih _ _ h₁
      · exact ih _ _ h₁
      · exact ih _ _ h₁
      · exact ih _ _ h₁
      · exact ih _ _ h₁

theorem execBlock_fuel_conservation (c : List Instr) (regs regs' : RegFile) (f f' : Nat)
    (h : execBlock c regs f = some (regs', f')) :
    f' + blockFuelCost c = f ∧ blockFuelCost c ≤ f := by
  induction c generalizing regs f with
  | nil =>
    simp [execBlock] at h
    rcases h with ⟨_, rfl⟩
    simp [blockFuelCost]
  | cons instr rest ih =>
    simp only [execBlock] at h
    by_cases hlt : f < fuelCost instr
    · simp [hlt] at h
    · simp [hlt] at h
      cases instr with
      | loadImm dst val =>
        have ⟨hsum, hle⟩ := ih _ _ h
        simp only [blockFuelCost]
        omega
      | mov dst src =>
        have ⟨hsum, hle⟩ := ih _ _ h
        simp only [blockFuelCost]
        omega
      | add dst r1 r2 =>
        have ⟨hsum, hle⟩ := ih _ _ h
        simp only [blockFuelCost]
        omega
      | sub dst r1 r2 =>
        have ⟨hsum, hle⟩ := ih _ _ h
        simp only [blockFuelCost]
        omega
      | mul dst r1 r2 =>
        have ⟨hsum, hle⟩ := ih _ _ h
        simp only [blockFuelCost]
        omega
      | jmp target => cases h
      | brZero reg target => cases h
      | ret reg => cases h

theorem execBlock_insufficient_fuel_none (c : List Instr) (regs : RegFile) (f : Nat)
    (hlt : f < blockFuelCost c) :
    execBlock c regs f = none := by
  cases hexec : execBlock c regs f with
  | none => rfl
  | some res =>
    rcases res with ⟨regs', f'⟩
    have ⟨_, hle⟩ := execBlock_fuel_conservation c regs regs' f f' hexec
    omega

/-- Theorem 3: Path-C DDC Compiler-to-VM Semantic Equivalence & Register Frame Preservation. -/
theorem compileExpr_sound (e : ArithExpr) (dst : Nat) (regs : RegFile) (fuel : Nat)
    (hfuel : fuel ≥ wcfUpper e) :
    ∃ regs', execBlock (compileExpr e dst) regs fuel = some (regs', fuel - wcfUpper e) ∧
      regs' dst = evalExpr e ∧
      (∀ r, r < dst → regs' r = regs r) := by
  induction e generalizing dst regs fuel with
  | lit v =>
    refine ⟨regs.set dst v, ?_, ?_, ?_⟩
    · simp [compileExpr, execBlock, fuelCost, wcfUpper] at hfuel ⊢
      omega
    · simp [evalExpr, RegFile.set]
    · intro r hr
      exact RegFile.set_ne regs dst r v (Nat.ne_of_lt hr)
  | add e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    have h₁ : fuel ≥ wcfUpper e₁ := by omega
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel h₁
    have h₂ : fuel - wcfUpper e₁ ≥ wcfUpper e₂ := by omega
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) h₂
    refine ⟨regs₂.set dst (regs₂ dst + regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge1 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 1) := by omega
      simp [hge1, wcfUpper]
      omega
    · rw [RegFile.set_eq]
      have hpres : regs₂ dst = regs₁ dst := hframe₂ dst (Nat.lt_succ_self dst)
      rw [hpres, hval₁, hval₂]
      rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr)]
      rw [hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr
  | sub e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    have h₁ : fuel ≥ wcfUpper e₁ := by omega
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel h₁
    have h₂ : fuel - wcfUpper e₁ ≥ wcfUpper e₂ := by omega
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) h₂
    refine ⟨regs₂.set dst (regs₂ dst - regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge1 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 1) := by omega
      simp [hge1, wcfUpper]
      omega
    · rw [RegFile.set_eq]
      have hpres : regs₂ dst = regs₁ dst := hframe₂ dst (Nat.lt_succ_self dst)
      rw [hpres, hval₁, hval₂]
      rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr)]
      rw [hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr
  | mul e₁ e₂ ih₁ ih₂ =>
    simp only [wcfUpper] at hfuel
    have h₁ : fuel ≥ wcfUpper e₁ := by omega
    obtain ⟨regs₁, hexec₁, hval₁, hframe₁⟩ := ih₁ dst regs fuel h₁
    have h₂ : fuel - wcfUpper e₁ ≥ wcfUpper e₂ := by omega
    obtain ⟨regs₂, hexec₂, hval₂, hframe₂⟩ := ih₂ (dst + 1) regs₁ (fuel - wcfUpper e₁) h₂
    refine ⟨regs₂.set dst (regs₂ dst * regs₂ (dst + 1)), ?_, ?_, ?_⟩
    · simp only [compileExpr]
      rw [execBlock_append _ _ _ _ _ _ (execBlock_append _ _ _ _ _ _ hexec₁ ▸ hexec₂)]
      simp only [execBlock, fuelCost]
      have hge2 : ¬ (fuel - wcfUpper e₁ - wcfUpper e₂ < 2) := by omega
      simp [hge2, wcfUpper]
      omega
    · rw [RegFile.set_eq]
      have hpres : regs₂ dst = regs₁ dst := hframe₂ dst (Nat.lt_succ_self dst)
      rw [hpres, hval₁, hval₂]
      rfl
    · intro r hr
      rw [RegFile.set_ne _ _ _ _ (Nat.ne_of_lt hr)]
      rw [hframe₂ r (Nat.lt_trans hr (Nat.lt_succ_self dst))]
      exact hframe₁ r hr

theorem compileExpr_fuel_monotone (e : ArithExpr) (dst : Nat) (regs : RegFile) (f extra : Nat)
    (hfuel : f ≥ wcfUpper e) :
    ∃ regs', execBlock (compileExpr e dst) regs (f + extra) =
      some (regs', (f - wcfUpper e) + extra) ∧
      regs' dst = evalExpr e := by
  have hge : f + extra ≥ wcfUpper e := by omega
  obtain ⟨regs', hexec, hval, _⟩ := compileExpr_sound e dst regs (f + extra) hge
  refine ⟨regs', ?_, hval⟩
  have hsub : f + extra - wcfUpper e = (f - wcfUpper e) + extra := by omega
  rw [← hsub]
  exact hexec

theorem compileExpr_eval_independent_of_init_regs (e : ArithExpr) (dst : Nat)
    (regs₁ regs₂ : RegFile) (f₁ f₂ : Nat)
    (hf₁ : f₁ ≥ wcfUpper e) (hf₂ : f₂ ≥ wcfUpper e) :
    ∃ r₁ r₂, execBlock (compileExpr e dst) regs₁ f₁ = some (r₁, f₁ - wcfUpper e) ∧
      execBlock (compileExpr e dst) regs₂ f₂ = some (r₂, f₂ - wcfUpper e) ∧
      r₁ dst = r₂ dst := by
  obtain ⟨r₁, hex₁, hval₁, _⟩ := compileExpr_sound e dst regs₁ f₁ hf₁
  obtain ⟨r₂, hex₂, hval₂, _⟩ := compileExpr_sound e dst regs₂ f₂ hf₂
  refine ⟨r₁, r₂, hex₁, hex₂, ?_⟩
  rw [hval₁, hval₂]

end Gift23
