-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-CONST-00) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-!
# Gift15: Four Frontier Tracks Unified Pillar (Lean 4.36.0)

Self-contained, pure Lean 4 core (no Mathlib) mechanized formalization of Gift's
**Four Frontier Tracks Unified Pillar**:

1. **Pillar I — Verification Limit**:
   Untrusted Wall 1 prover (`P : Formula → Option Cert`, possibly AI / SMT / buggy / adversarial)
   paired with a sound Wall 2 checker (`check : Formula → Cert → Bool`), proving:
   - **Untrusted-Prover Immunity** (`strictCompile P check φ = true → Valid φ` for ANY `P`)
   - **Multi-Engine Portfolio Immunity** (Tier 1 / Z3 / cvc5 / AI CEGIS)
   - **Gradual Mode Soundness** (`--strict` accepted specs are always `Valid`; `dev` mode
     explicitly marks unverified obligations as `RuntimeGuarded`, never silently pretending `Proven`)
   - **Module-Level & Runtime-Guard Soundness** + concrete non-vacuous Wall 2 checker witness.

2. **Pillar II — Certified Compilation & 3-Way DDC Equivalence**:
   Three independent compiler backends (`llvm`, `cranelift`, `giftVm`) against reference semantics
   `SpecEval`, proving:
   - **DDC Soundness** (if ≥1 backend is faithful and all 3 agree on `o`, then `o = SpecEval prog`)
   - **Single-Backend Miscompilation Elimination** (silent single-backend miscompilation is impossible)
   - **2-of-3 Majority Soundness** (if ≥2 backends are faithful, majority vote always recovers `SpecEval prog`)
   - **Zero False Alarms** (when all 3 backends are faithful, DDC always agrees on `SpecEval prog`)
   - **Pass-Composition Faithfulness Bridge**.

3. **Pillar III — Zero-Cost Memory Safety Erasure (MVS-2A)**:
   Dynamically bounds-checked & borrow-checked VM (`evalChecked`) vs. erased zero-overhead native
   execution (`evalErased`) on statically verified MVS-2A programs (`SafeProg`), proving:
   - **Trap-Freedom & State-Invariant Preservation** (`SafeProg` never traps under `evalChecked`)
   - **Zero-Cost Erasure Equivalence** (`SafeProg → evalChecked` matches `evalErased` bit-for-bit)
   - **Zero Runtime Check Overhead** (`runtimeCheckCountErased p = 0`).

4. **Pillar IV — Zero-Cost Algebraic Effect Evidence-Passing Specialization**:
   Dynamic handler-stack lookup (`evalDynHandler`) vs. static evidence-passing (`evalStaticEvidence`)
   and full compile-time monomorphization (`monomorphize` / `evalPure`), proving:
   - **Evidence-Passing Equivalence** (`evalStaticEvidence (compileEvidence stk) env p = evalDynHandler stk env p`)
   - **Full Monomorphization Equivalence** (eliminating all effect frames and dynamic dispatch)
   - **Zero Dynamic Dispatch Overhead** (`pureDynamicDispatchCount (monomorphize ev p) = 0`).

5. **Unified Pillar Integration**:
   End-to-end theorem combining Tracks A, B, C, and D into a single unified certification guarantee.

Zero `sorry`, zero `admit`, zero custom `axiom`, zero `unsafe`.
-/

namespace Gift15_FourTracksUnifiedPillar

-- ============================================================================
-- PILLAR I: VERIFICATION LIMIT (Wall 1 Untrusted Prover + Wall 2 Sound Checker
--          + Gradual Mode Soundness)
-- ============================================================================

namespace TrackA_VerificationLimit

/-- Build mode for Gift's gradual verification workflow. -/
inductive BuildMode where
  | strict
  | dev
  deriving DecidableEq, Repr

/-- Explicit verification status of a single proof obligation. -/
inductive ObligationStatus where
  | Proven
  | RuntimeGuarded
  | Rejected
  deriving DecidableEq, Repr

/-- Wall 2 checker soundness: every accepted `(φ, c)` pair guarantees `Valid φ`. -/
def CheckerSound {Formula Cert : Type} (Valid : Formula → Prop)
    (check : Formula → Cert → Bool) : Prop :=
  ∀ φ c, check φ c = true → Valid φ

/-- Strict Wall 1 → Wall 2 compilation gate: runs untrusted prover `P` and verifies
    any returned certificate with the trusted Wall 2 `check`. -/
def strictCompile {Formula Cert : Type}
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (φ : Formula) : Bool :=
  match P φ with
  | some c => check φ c
  | none   => false

/-- **Theorem A1 (Untrusted-Prover Immunity)**:
    For ANY untrusted prover `P` (even buggy, heuristic, AI-generated, or adversarial),
    if `strictCompile P check φ = true`, then `Valid φ` holds. -/
theorem untrusted_prover_immunity
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check)
    (P : Formula → Option Cert)
    (φ : Formula)
    (hAcc : strictCompile P check φ = true) :
    Valid φ := by
  unfold strictCompile at hAcc
  cases hP : P φ with
  | none =>
      rw [hP] at hAcc
      contradiction
  | some c =>
      rw [hP] at hAcc
      exact hSound φ c hAcc

/-- Multi-engine untrusted Wall 1 portfolio (e.g., Tier 1 in-process + Z3 + cvc5 + AI CEGIS):
    returns the first certificate accepted by Wall 2 `check`. -/
def portfolioProve {Formula Cert : Type}
    (provers : List (Formula → Option Cert))
    (check : Formula → Cert → Bool)
    (φ : Formula) : Option Cert :=
  match provers with
  | [] => none
  | P :: rest =>
      match P φ with
      | some c =>
          if check φ c then some c else portfolioProve rest check φ
      | none => portfolioProve rest check φ

/-- Strict compilation backed by a multi-engine untrusted portfolio. -/
def portfolioCompile {Formula Cert : Type}
    (provers : List (Formula → Option Cert))
    (check : Formula → Cert → Bool)
    (φ : Formula) : Bool :=
  strictCompile (portfolioProve provers check) check φ

/-- **Theorem A2 (Portfolio Untrusted-Prover Immunity)**:
    Combining arbitrarily many untrusted provers into a portfolio preserves
    complete immunity to buggy or adversarial engines. -/
theorem portfolio_untrusted_immunity
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check)
    (provers : List (Formula → Option Cert))
    (φ : Formula)
    (hAcc : portfolioCompile provers check φ = true) :
    Valid φ :=
  untrusted_prover_immunity hSound (portfolioProve provers check) φ hAcc

/-- Gradual-mode obligation compiler:
    - If `strictCompile P check φ = true`, emits `.Proven`.
    - Otherwise, in `.strict` mode emits `.Rejected`, and in `.dev` mode explicitly
      emits `.RuntimeGuarded` (never silently pretending `.Proven`). -/
def compileObligation {Formula Cert : Type}
    (mode : BuildMode)
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (φ : Formula) : ObligationStatus :=
  if strictCompile P check φ then
    .Proven
  else
    match mode with
    | .strict => .Rejected
    | .dev    => .RuntimeGuarded

/-- **Theorem A3 (Proven Always Implies Valid in Both Modes)**:
    Whenever `compileObligation` marks an obligation `.Proven`, `Valid φ` holds
    regardless of `mode` and regardless of how untrusted `P` is. -/
theorem proven_implies_valid
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check)
    (mode : BuildMode)
    (P : Formula → Option Cert)
    (φ : Formula)
    (hProv : compileObligation mode P check φ = .Proven) :
    Valid φ := by
  unfold compileObligation at hProv
  cases hSC : strictCompile P check φ with
  | true =>
      exact untrusted_prover_immunity hSound P φ hSC
  | false =>
      rw [hSC] at hProv
      cases mode <;> simp at hProv

/-- **Theorem A4 (`--strict` Mode Never Emits `RuntimeGuarded`)**:
    Under `--strict`, every obligation is either `.Proven` or `.Rejected`. -/
theorem strict_mode_never_runtime_guarded
    {Formula Cert : Type}
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (φ : Formula) :
    compileObligation .strict P check φ ≠ .RuntimeGuarded := by
  unfold compileObligation
  cases strictCompile P check φ <;> simp

/-- **Theorem A5 (`--strict` Acceptance Soundness)**:
    Every obligation accepted (not `.Rejected`) under `--strict` is `Valid`. -/
theorem strict_accepted_implies_valid
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check)
    (P : Formula → Option Cert)
    (φ : Formula)
    (hNotRej : compileObligation .strict P check φ ≠ .Rejected) :
    Valid φ := by
  unfold compileObligation at hNotRej
  cases hSC : strictCompile P check φ with
  | true =>
      exact untrusted_prover_immunity hSound P φ hSC
  | false =>
      rw [hSC] at hNotRej
      simp at hNotRej

/-- **Theorem A6 (`dev` Mode Transparency — Never Silently Pretends `Proven`)**:
    Whenever Wall 1 + Wall 2 fails to certify `φ` (`strictCompile P check φ = false`),
    `dev` mode explicitly marks `φ` as `.RuntimeGuarded` and NEVER `.Proven`. -/
theorem dev_unverified_marked_runtime_guarded
    {Formula Cert : Type}
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (φ : Formula)
    (hFail : strictCompile P check φ = false) :
    compileObligation .dev P check φ = .RuntimeGuarded ∧
    compileObligation .dev P check φ ≠ .Proven := by
  unfold compileObligation
  rw [hFail]
  simp

/-- Module-level gradual compilation over a list of obligations. -/
def compileModule {Formula Cert : Type}
    (mode : BuildMode)
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (obs : List Formula) : List (Formula × ObligationStatus) :=
  obs.map (fun φ => (φ, compileObligation mode P check φ))

/-- A module passes `--strict` compilation iff no obligation is `.Rejected`. -/
def strictModuleAccepted {Formula Cert : Type}
    (P : Formula → Option Cert)
    (check : Formula → Cert → Bool)
    (obs : List Formula) : Prop :=
  ∀ entry ∈ compileModule .strict P check obs, entry.2 ≠ .Rejected

/-- **Theorem A7 (Module-Level Strict Soundness)**:
    If a module passes `--strict`, then every single obligation in the module is `Valid`. -/
theorem strict_module_all_valid
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check)
    (P : Formula → Option Cert)
    (obs : List Formula)
    (hAcc : strictModuleAccepted P check obs) :
    ∀ φ ∈ obs, Valid φ := by
  intro φ hMem
  have hEntry : (φ, compileObligation .strict P check φ) ∈ compileModule .strict P check obs := by
    unfold compileModule
    exact List.mem_map.mpr ⟨φ, hMem, rfl⟩
  have hNotRej := hAcc _ hEntry
  exact strict_accepted_implies_valid hSound P φ hNotRej

/-- Runtime guard execution semantics for `dev` mode:
    - `.Proven` executes with zero runtime guard needed (`Valid φ` already statically proven).
    - `.RuntimeGuarded` runs a sound dynamic assertion `guard φ : Bool`.
    - `.Rejected` cannot run (`false`). -/
def devRuntimeSafe {Formula : Type} (guard : Formula → Bool)
    (status : ObligationStatus) (φ : Formula) : Bool :=
  match status with
  | .Proven         => true
  | .RuntimeGuarded => guard φ
  | .Rejected       => false

/-- **Theorem A8 (Gradual Mode End-to-End Safety)**:
    If Wall 2 `check` is sound and the dynamic fallback `guard` is sound
    (`guard φ = true → Valid φ`), then any obligation that passes `devRuntimeSafe`
    satisfies `Valid φ` — statically when `.Proven` and dynamically when `.RuntimeGuarded`. -/
theorem gradual_mode_end_to_end_safety
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    {guard : Formula → Bool}
    (hSound : CheckerSound Valid check)
    (hGuard : ∀ φ, guard φ = true → Valid φ)
    (mode : BuildMode)
    (P : Formula → Option Cert)
    (φ : Formula)
    (hSafe : devRuntimeSafe guard (compileObligation mode P check φ) φ = true) :
    Valid φ := by
  cases hSt : compileObligation mode P check φ with
  | Proven =>
      exact proven_implies_valid hSound mode P φ hSt
  | RuntimeGuarded =>
      rw [hSt] at hSafe
      exact hGuard φ hSafe
  | Rejected =>
      rw [hSt] at hSafe
      simp [devRuntimeSafe] at hSafe

-- Concrete Non-Vacuity Witness for Pillar I (Small Executable Wall 2 Kernel)

/-- Minimal concrete arithmetic/propositional formula language. -/
inductive ArithFormula where
  | eqConst (a b : Int)
  | leConst (a b : Int)
  | conj (φ₁ φ₂ : ArithFormula)
  | imp (φ₁ φ₂ : ArithFormula)
  deriving DecidableEq, Repr

/-- Truth semantics of `ArithFormula`. -/
def ArithValid : ArithFormula → Prop
  | .eqConst a b => a = b
  | .leConst a b => a ≤ b
  | .conj φ₁ φ₂  => ArithValid φ₁ ∧ ArithValid φ₂
  | .imp φ₁ φ₂   => ArithValid φ₁ → ArithValid φ₂

/-- Concrete Wall 2 proof certificates. -/
inductive ArithCert where
  | refl
  | leEval
  | conjIntro (c₁ c₂ : ArithCert)
  | mp (prem : ArithFormula) (cPrem cImp : ArithCert)
  | impRefl
  deriving Repr

/-- Executable Wall 2 certificate checker for `ArithFormula`. -/
def arithCheck : ArithFormula → ArithCert → Bool
  | .eqConst a b, .refl => decide (a = b)
  | .leConst a b, .leEval => decide (a ≤ b)
  | .conj φ₁ φ₂, .conjIntro c₁ c₂ => arithCheck φ₁ c₁ && arithCheck φ₂ c₂
  | .imp φ₁ φ₂, .impRefl => decide (φ₁ = φ₂)
  | φ, .mp prem cPrem cImp => arithCheck prem cPrem && arithCheck (.imp prem φ) cImp
  | _, _ => false

/-- **Theorem A9 (Concrete Wall 2 Kernel Soundness)**:
    `arithCheck` is a sound Wall 2 checker for `ArithValid`, witnessing that
    Pillar I's hypotheses are constructively inhabited. -/
theorem arithCheck_sound : CheckerSound ArithValid arithCheck := by
  intro φ c
  induction c generalizing φ with
  | refl =>
      cases φ <;> simp [arithCheck, ArithValid]
  | leEval =>
      cases φ <;> simp [arithCheck, ArithValid]
  | conjIntro c₁ c₂ ih₁ ih₂ =>
      cases φ with
      | conj φ₁ φ₂ =>
          simp only [arithCheck, Bool.and_eq_true, ArithValid]
          intro ⟨h₁, h₂⟩
          exact ⟨ih₁ φ₁ h₁, ih₂ φ₂ h₂⟩
      | _ => simp [arithCheck]
  | mp prem cPrem cImp ihPrem ihImp =>
      cases φ with
      | eqConst a b =>
          simp only [arithCheck, Bool.and_eq_true]
          intro ⟨h₁, h₂⟩
          exact ihImp (.imp prem (.eqConst a b)) h₂ (ihPrem prem h₁)
      | leConst a b =>
          simp only [arithCheck, Bool.and_eq_true]
          intro ⟨h₁, h₂⟩
          exact ihImp (.imp prem (.leConst a b)) h₂ (ihPrem prem h₁)
      | conj φ₁ φ₂ =>
          simp only [arithCheck, Bool.and_eq_true]
          intro ⟨h₁, h₂⟩
          exact ihImp (.imp prem (.conj φ₁ φ₂)) h₂ (ihPrem prem h₁)
      | imp φ₁ φ₂ =>
          simp only [arithCheck, Bool.and_eq_true]
          intro ⟨h₁, h₂⟩
          exact ihImp (.imp prem (.imp φ₁ φ₂)) h₂ (ihPrem prem h₁)
  | impRefl =>
      cases φ with
      | imp φ₁ φ₂ =>
          simp only [arithCheck, decide_eq_true_eq, ArithValid]
          intro hEq h
          exact hEq ▸ h
      | _ => simp [arithCheck]

end TrackA_VerificationLimit


-- ============================================================================
-- PILLAR II: CERTIFIED COMPILATION & 3-WAY DDC EQUIVALENCE
--          (LLVM / Cranelift / gift-vm)
-- ============================================================================

namespace TrackB_CertifiedCompilationDDC

/-- Identifier for Gift's three independent compiler/execution backends. -/
inductive BackendId where
  | llvm
  | cranelift
  | giftVm
  deriving DecidableEq, Repr

/-- Triple of independent compiler backends mapping programs to observable outputs. -/
structure TripleBackends (Prog Out : Type) where
  llvm      : Prog → Out
  cranelift : Prog → Out
  giftVm    : Prog → Out

/-- Dispatch a backend function by its identifier. -/
def TripleBackends.run {Prog Out : Type} (B : TripleBackends Prog Out)
    (id : BackendId) (prog : Prog) : Out :=
  match id with
  | .llvm      => B.llvm prog
  | .cranelift => B.cranelift prog
  | .giftVm    => B.giftVm prog

/-- A backend is faithful to `SpecEval` on `prog` iff its output equals `SpecEval prog`. -/
def BackendFaithfulOn {Prog Out : Type} (SpecEval : Prog → Out)
    (b : Prog → Out) (prog : Prog) : Prop :=
  b prog = SpecEval prog

/-- At least one of the three backends is faithful to `SpecEval` on `prog`. -/
def AtLeastOneFaithful {Prog Out : Type} (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out) (prog : Prog) : Prop :=
  B.llvm prog = SpecEval prog ∨
  B.cranelift prog = SpecEval prog ∨
  B.giftVm prog = SpecEval prog

/-- At least two of the three backends are faithful to `SpecEval` on `prog`. -/
def AtLeastTwoFaithful {Prog Out : Type} (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out) (prog : Prog) : Prop :=
  (B.llvm prog = SpecEval prog ∧ B.cranelift prog = SpecEval prog) ∨
  (B.llvm prog = SpecEval prog ∧ B.giftVm prog = SpecEval prog) ∨
  (B.cranelift prog = SpecEval prog ∧ B.giftVm prog = SpecEval prog)

/-- 3-Way Unanimous DDC (Diverse Double/Triple Compilation) check:
    returns `some o` iff all three backends produce the identical output `o`,
    and `none` if any divergence is detected. -/
def ddcAgree {Prog Out : Type} [BEq Out]
    (B : TripleBackends Prog Out) (prog : Prog) : Option Out :=
  if B.llvm prog == B.cranelift prog && B.cranelift prog == B.giftVm prog then
    some (B.llvm prog)
  else
    none

/-- **Theorem B1 (3-Way DDC Soundness)**:
    If at least one backend (`llvm`, `cranelift`, or `giftVm`) is faithful to `SpecEval`
    and all 3 backends agree on output `o`, then `o = SpecEval prog`. -/
theorem ddc_soundness
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out)
    (prog : Prog) (o : Out)
    (hFaithful : AtLeastOneFaithful SpecEval B prog)
    (hAgree : ddcAgree B prog = some o) :
    o = SpecEval prog := by
  unfold ddcAgree at hAgree
  split at hAgree
  · rename_i hCond
    simp only [Bool.and_eq_true, beq_iff_eq] at hCond
    obtain ⟨h12, h23⟩ := hCond
    injection hAgree with hEq
    subst hEq
    rcases hFaithful with hL | hC | hV
    · exact hL
    · exact h12.trans hC
    · exact (h12.trans h23).trans hV
  · contradiction

/-- **Theorem B2 (Silent Single-Backend Miscompilation Elimination)**:
    If at least one backend is faithful to `SpecEval`, then 3-way DDC NEVER
    silently accepts a wrong output: either it rejects (returns `none`, catching
    the miscompilation) or it returns `some (SpecEval prog)`. -/
theorem ddc_no_silent_miscompilation
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out)
    (prog : Prog)
    (hFaithful : AtLeastOneFaithful SpecEval B prog) :
    ddcAgree B prog = none ∨ ddcAgree B prog = some (SpecEval prog) := by
  cases h : ddcAgree B prog with
  | none => exact Or.inl rfl
  | some o =>
      have hEq := ddc_soundness SpecEval B prog o hFaithful h
      subst hEq
      exact Or.inr rfl

/-- **Theorem B3 (Single-Backend Miscompilation Detection)**:
    If at least one backend is faithful and some backend produces a miscompiled output
    `≠ SpecEval prog`, then `ddcAgree` strictly detects the fault and returns `none`. -/
theorem ddc_detects_single_backend_bug
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out)
    (prog : Prog)
    (hOneFaithful : AtLeastOneFaithful SpecEval B prog)
    (hOneBuggy : ∃ id : BackendId, B.run id prog ≠ SpecEval prog) :
    ddcAgree B prog = none := by
  cases h : ddcAgree B prog with
  | none => rfl
  | some o =>
      exfalso
      have hSpec := ddc_soundness SpecEval B prog o hOneFaithful h
      unfold ddcAgree at h
      split at h
      · rename_i hCond
        simp only [Bool.and_eq_true, beq_iff_eq] at hCond
        obtain ⟨h12, h23⟩ := hCond
        injection h with hEq
        subst hEq
        obtain ⟨id, hBug⟩ := hOneBuggy
        cases id with
        | llvm => exact hBug hSpec
        | cranelift => exact hBug (h12.symm.trans hSpec)
        | giftVm => exact hBug ((h12.trans h23).symm.trans hSpec)
      · contradiction

/-- **Theorem B4 (DDC Completeness / Zero False Alarms)**:
    If all 3 backends are faithful to `SpecEval`, `ddcAgree` always succeeds
    with `some (SpecEval prog)`. -/
theorem ddc_completeness_all_faithful
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out)
    (prog : Prog)
    (hL : B.llvm prog = SpecEval prog)
    (hC : B.cranelift prog = SpecEval prog)
    (hV : B.giftVm prog = SpecEval prog) :
    ddcAgree B prog = some (SpecEval prog) := by
  unfold ddcAgree
  rw [hL, hC, hV]
  simp

/-- 2-of-3 Majority Vote across `(llvm, cranelift, giftVm)`. -/
def ddcMajority {Prog Out : Type} [BEq Out]
    (B : TripleBackends Prog Out) (prog : Prog) : Option Out :=
  if B.llvm prog == B.cranelift prog then some (B.llvm prog)
  else if B.llvm prog == B.giftVm prog then some (B.llvm prog)
  else if B.cranelift prog == B.giftVm prog then some (B.cranelift prog)
  else none

/-- **Theorem B5 (2-of-3 Majority Vote Soundness & Availability)**:
    Whenever at least 2 of the 3 backends are faithful to `SpecEval` on `prog`,
    `ddcMajority` ALWAYS returns `some (SpecEval prog)`, tolerating an arbitrary
    Byzantine/miscompiled third backend. -/
theorem ddc_majority_soundness
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out)
    (prog : Prog)
    (hTwo : AtLeastTwoFaithful SpecEval B prog) :
    ddcMajority B prog = some (SpecEval prog) := by
  unfold ddcMajority
  rcases hTwo with ⟨hL, hC⟩ | ⟨hL, hV⟩ | ⟨hC, hV⟩
  · rw [hL, hC]
    simp
  · by_cases h12 : B.llvm prog = B.cranelift prog
    · have h12b : (B.llvm prog == B.cranelift prog) = true := beq_iff_eq.mpr h12
      rw [h12b]; simp [hL]
    · have h12b : (B.llvm prog == B.cranelift prog) = false := beq_false_of_ne h12
      have h13b : (B.llvm prog == B.giftVm prog) = true := beq_iff_eq.mpr (hL.trans hV.symm)
      rw [h12b, h13b]; simp [hL]
  · by_cases h12 : B.llvm prog = B.cranelift prog
    · have h12b : (B.llvm prog == B.cranelift prog) = true := beq_iff_eq.mpr h12
      rw [h12b]; simp [h12, hC]
    · have h12b : (B.llvm prog == B.cranelift prog) = false := beq_false_of_ne h12
      have h13 : B.llvm prog ≠ B.giftVm prog := by
        intro hEq
        exact h12 (hEq.trans (hV.trans hC.symm))
      have h13b : (B.llvm prog == B.giftVm prog) = false := beq_false_of_ne h13
      have h23b : (B.cranelift prog == B.giftVm prog) = true := beq_iff_eq.mpr (hC.trans hV.symm)
      rw [h12b, h13b, h23b]; simp [hC]

/-- **Theorem B6 (Pass-Composition Faithfulness)**:
    If a backend is built from a frontend lowering pass `lower : Prog → IR` and a
    backend emitter/executor `execIR : IR → Out` that each preserve `SpecEval`,
    then the composed backend is faithful to `SpecEval`. -/
theorem pass_composition_faithful
    {Prog IR Out : Type}
    (SpecEval : Prog → Out)
    (IREval : IR → Out)
    (lower : Prog → IR)
    (execIR : IR → Out)
    (hLower : ∀ p, IREval (lower p) = SpecEval p)
    (hExec : ∀ ir, execIR ir = IREval ir) :
    ∀ p, BackendFaithfulOn SpecEval (fun prog => execIR (lower prog)) p := by
  intro p
  unfold BackendFaithfulOn
  dsimp only
  rw [hExec, hLower]

end TrackB_CertifiedCompilationDDC


-- ============================================================================
-- PILLAR III: ZERO-COST MEMORY SAFETY ERASURE (MVS-2A)
--          (Dynamically Checked VM vs. Erased Zero-Overhead Native Execution)
-- ============================================================================

namespace TrackC_ZeroCostMemorySafetyErasure

/-- Runtime/static borrow state of a buffer under MVS-2A (Multiple-Reader / Single-Writer). -/
inductive BorrowMode where
  | Free
  | Shared (readers : Nat)
  | Exclusive
  deriving DecidableEq, Repr

/-- Register and buffer identifiers. -/
abbrev RegId := Nat
abbrev BufId := Nat

/-- Imperative MVS-2A program language with explicit borrow transitions and indexed buffer ops. -/
inductive MemProg where
  | skip
  | setConst (dst : RegId) (val : Int)
  | addReg (dst r₁ r₂ : RegId)
  | acquireShared (buf : BufId)
  | releaseShared (buf : BufId)
  | acquireExcl (buf : BufId)
  | releaseExcl (buf : BufId)
  | readIdx (dst : RegId) (buf : BufId) (idx : Nat)
  | writeIdx (buf : BufId) (idx : Nat) (src : RegId)
  | seq (p₁ p₂ : MemProg)
  | ifZero (cond : RegId) (pThen pElse : MemProg)
  deriving Repr

/-- Runtime trap categories raised by the dynamically checked VM. -/
inductive SafetyTrap where
  | BoundsViolation
  | BorrowViolation
  deriving DecidableEq, Repr

/-- Erased (zero-overhead native) machine state: ONLY registers and raw buffer data.
    Notice there is NO borrow-tracking table at all! -/
structure ErasedState where
  regs : RegId → Int
  heap : BufId → List Int

/-- Checked VM state: carries registers, heap, AND dynamic borrow-tracking metadata. -/
structure CheckedState where
  regs   : RegId → Int
  heap   : BufId → List Int
  borrow : BufId → BorrowMode

/-- Forget runtime borrow metadata to project a `CheckedState` to an `ErasedState`. -/
def CheckedState.toErased (st : CheckedState) : ErasedState :=
  { regs := st.regs, heap := st.heap }

/-- Functional map update helper. -/
def fnUpdate {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α :=
  fun x => if x == k then v else f x

/-- Unchecked list element write at index `i`. -/
def listSetUnchecked (xs : List Int) (i : Nat) (v : Int) : List Int :=
  match xs, i with
  | [], _          => []
  | _ :: tl, 0     => v :: tl
  | hd :: tl, n+1  => hd :: listSetUnchecked tl n v

/-- Unchecked list write preserves list length. -/
theorem listSetUnchecked_length (xs : List Int) (i : Nat) (v : Int) :
    (listSetUnchecked xs i v).length = xs.length := by
  induction xs generalizing i with
  | nil => simp [listSetUnchecked]
  | cons hd tl ih =>
      cases i with
      | zero => simp [listSetUnchecked]
      | succ n => simp [listSetUnchecked, ih]

/-- Checked list read: returns `none` if out-of-bounds. -/
def listGetChecked (xs : List Int) (i : Nat) : Option Int :=
  match xs, i with
  | [], _          => none
  | hd :: _, 0     => some hd
  | _ :: tl, n+1   => listGetChecked tl n

/-- Unchecked list read (defaulting to 0 if OOB, never performing a bounds check when safe). -/
def listGetUnchecked (xs : List Int) (i : Nat) : Int :=
  match xs, i with
  | [], _          => 0
  | hd :: _, 0     => hd
  | _ :: tl, n+1   => listGetUnchecked tl n

/-- When `i < xs.length`, checked read returns `some (listGetUnchecked xs i)`. -/
theorem listGetChecked_eq_some_unchecked (xs : List Int) (i : Nat) (h : i < xs.length) :
    listGetChecked xs i = some (listGetUnchecked xs i) := by
  induction xs generalizing i with
  | nil => simp at h
  | cons hd tl ih =>
      cases i with
      | zero => rfl
      | succ n =>
          simp only [List.length_cons, Nat.succ_lt_succ_iff] at h
          exact ih n h

/-- Borrow transition for acquiring a shared read borrow. -/
def acquireSharedMode : BorrowMode → Option BorrowMode
  | .Free     => some (.Shared 1)
  | .Shared n => some (.Shared (n + 1))
  | .Exclusive => none

/-- Borrow transition for releasing a shared read borrow. -/
def releaseSharedMode : BorrowMode → Option BorrowMode
  | .Shared 1       => some .Free
  | .Shared (n + 2) => some (.Shared (n + 1))
  | _               => none

/-- Dynamically bounds-checked & borrow-checked VM evaluator (`evalChecked`). -/
def evalChecked : MemProg → CheckedState → Except SafetyTrap CheckedState
  | .skip, st => .ok st
  | .setConst dst val, st =>
      .ok { st with regs := fnUpdate st.regs dst val }
  | .addReg dst r₁ r₂, st =>
      .ok { st with regs := fnUpdate st.regs dst (st.regs r₁ + st.regs r₂) }
  | .acquireShared b, st =>
      match acquireSharedMode (st.borrow b) with
      | some m' => .ok { st with borrow := fnUpdate st.borrow b m' }
      | none    => .error .BorrowViolation
  | .releaseShared b, st =>
      match releaseSharedMode (st.borrow b) with
      | some m' => .ok { st with borrow := fnUpdate st.borrow b m' }
      | none    => .error .BorrowViolation
  | .acquireExcl b, st =>
      match st.borrow b with
      | .Free => .ok { st with borrow := fnUpdate st.borrow b .Exclusive }
      | _     => .error .BorrowViolation
  | .releaseExcl b, st =>
      match st.borrow b with
      | .Exclusive => .ok { st with borrow := fnUpdate st.borrow b .Free }
      | _          => .error .BorrowViolation
  | .readIdx dst b idx, st =>
      match st.borrow b with
      | .Exclusive => .error .BorrowViolation
      | _ =>
          match listGetChecked (st.heap b) idx with
          | some v => .ok { st with regs := fnUpdate st.regs dst v }
          | none   => .error .BoundsViolation
  | .writeIdx b idx src, st =>
      match st.borrow b with
      | .Exclusive =>
          if idx < (st.heap b).length then
            let arr' := listSetUnchecked (st.heap b) idx (st.regs src)
            .ok { st with heap := fnUpdate st.heap b arr' }
          else
            .error .BoundsViolation
      | _ => .error .BorrowViolation
  | .seq p₁ p₂, st =>
      match evalChecked p₁ st with
      | .ok st₁   => evalChecked p₂ st₁
      | .error e  => .error e
  | .ifZero cond pThen pElse, st =>
      if st.regs cond == 0 then evalChecked pThen st else evalChecked pElse st

/-- Erased zero-overhead native evaluator (`evalErased`):
    100% of borrow-tracking operations and bounds checks are completely erased! -/
def evalErased : MemProg → ErasedState → ErasedState
  | .skip, st => st
  | .setConst dst val, st =>
      { st with regs := fnUpdate st.regs dst val }
  | .addReg dst r₁ r₂, st =>
      { st with regs := fnUpdate st.regs dst (st.regs r₁ + st.regs r₂) }
  | .acquireShared _, st => st  -- completely erased (0 instructions)
  | .releaseShared _, st => st  -- completely erased (0 instructions)
  | .acquireExcl _, st   => st  -- completely erased (0 instructions)
  | .releaseExcl _, st   => st  -- completely erased (0 instructions)
  | .readIdx dst b idx, st =>
      { st with regs := fnUpdate st.regs dst (listGetUnchecked (st.heap b) idx) }
  | .writeIdx b idx src, st =>
      let arr' := listSetUnchecked (st.heap b) idx (st.regs src)
      { st with heap := fnUpdate st.heap b arr' }
  | .seq p₁ p₂, st =>
      evalErased p₂ (evalErased p₁ st)
  | .ifZero cond pThen pElse, st =>
      if st.regs cond == 0 then evalErased pThen st else evalErased pElse st

/-- Static MVS-2A verification context: tracks statically known buffer lengths
    and static borrow discipline at each program point. -/
structure StaticCtx where
  lenMap : BufId → Nat
  bMap   : BufId → BorrowMode

/-- Agreement between static MVS-2A context `Γ` and concrete checked VM state `st`. -/
def StateMatches (Γ : StaticCtx) (st : CheckedState) : Prop :=
  (∀ b, (st.heap b).length = Γ.lenMap b) ∧
  (∀ b, st.borrow b = Γ.bMap b)

/-- Statically verified MVS-2A program judgment `SafeProg Γ p Γ'`:
    every read/write is statically within bounds and respects MVS-2A borrow rules. -/
inductive SafeProg : StaticCtx → MemProg → StaticCtx → Prop where
  | skip {Γ} :
      SafeProg Γ .skip Γ
  | setConst {Γ dst val} :
      SafeProg Γ (.setConst dst val) Γ
  | addReg {Γ dst r₁ r₂} :
      SafeProg Γ (.addReg dst r₁ r₂) Γ
  | acquireShared {Γ b m'} :
      acquireSharedMode (Γ.bMap b) = some m' →
      SafeProg Γ (.acquireShared b) { Γ with bMap := fnUpdate Γ.bMap b m' }
  | releaseShared {Γ b m'} :
      releaseSharedMode (Γ.bMap b) = some m' →
      SafeProg Γ (.releaseShared b) { Γ with bMap := fnUpdate Γ.bMap b m' }
  | acquireExcl {Γ b} :
      Γ.bMap b = .Free →
      SafeProg Γ (.acquireExcl b) { Γ with bMap := fnUpdate Γ.bMap b .Exclusive }
  | releaseExcl {Γ b} :
      Γ.bMap b = .Exclusive →
      SafeProg Γ (.releaseExcl b) { Γ with bMap := fnUpdate Γ.bMap b .Free }
  | readIdx {Γ dst b idx} :
      Γ.bMap b ≠ .Exclusive →
      idx < Γ.lenMap b →
      SafeProg Γ (.readIdx dst b idx) Γ
  | writeIdx {Γ b idx src} :
      Γ.bMap b = .Exclusive →
      idx < Γ.lenMap b →
      SafeProg Γ (.writeIdx b idx src) Γ
  | seq {Γ₀ Γ₁ Γ₂ p₁ p₂} :
      SafeProg Γ₀ p₁ Γ₁ →
      SafeProg Γ₁ p₂ Γ₂ →
      SafeProg Γ₀ (.seq p₁ p₂) Γ₂
  | ifZero {Γ Γ' cond pThen pElse} :
      SafeProg Γ pThen Γ' →
      SafeProg Γ pElse Γ' →
      SafeProg Γ (.ifZero cond pThen pElse) Γ'

/-- Helper: updating a single key in `fnUpdate` preserves pointwise equality. -/
theorem fnUpdate_congr {α : Type} {f g : Nat → α} (h : ∀ x, f x = g x) (k : Nat) (v : α) :
    ∀ x, fnUpdate f k v x = fnUpdate g k v x := by
  intro x
  unfold fnUpdate
  split
  · rfl
  · exact h x

/-- **Theorem C1 (Trap-Freedom, State Preservation & Exact Erasure Simulation)**:
    For every statically verified MVS-2A program `SafeProg Γ p Γ'` and matching
    initial state `StateMatches Γ st`:
    1. `evalChecked p st` NEVER traps (always returns `.ok st'`),
    2. `st'` satisfies `StateMatches Γ' st'`, AND
    3. `st'.toErased = evalErased p st.toErased` (bit-exact semantic equivalence!). -/
theorem safe_prog_checked_eq_erased
    {Γ Γ' : StaticCtx} {p : MemProg}
    (hSafe : SafeProg Γ p Γ') :
    ∀ st : CheckedState, StateMatches Γ st →
      ∃ st' : CheckedState,
        evalChecked p st = .ok st' ∧
        StateMatches Γ' st' ∧
        st'.toErased = evalErased p st.toErased := by
  induction hSafe with
  | skip =>
      intro st hM
      exact ⟨st, rfl, hM, rfl⟩
  | setConst =>
      intro st hM
      exact ⟨{ st with regs := fnUpdate st.regs _ _ }, rfl, hM, rfl⟩
  | addReg =>
      intro st hM
      exact ⟨{ st with regs := fnUpdate st.regs _ _ }, rfl, hM, rfl⟩
  | @acquireShared Γ b m' hAcq =>
      intro st ⟨hLen, hBor⟩
      have hStAcq : acquireSharedMode (st.borrow b) = some m' := by
        rw [hBor b]; exact hAcq
      refine ⟨{ st with borrow := fnUpdate st.borrow b m' }, ?_, ?_, rfl⟩
      · simp [evalChecked, hStAcq]
      · exact ⟨hLen, fnUpdate_congr hBor b m'⟩
  | @releaseShared Γ b m' hRel =>
      intro st ⟨hLen, hBor⟩
      have hStRel : releaseSharedMode (st.borrow b) = some m' := by
        rw [hBor b]; exact hRel
      refine ⟨{ st with borrow := fnUpdate st.borrow b m' }, ?_, ?_, rfl⟩
      · simp [evalChecked, hStRel]
      · exact ⟨hLen, fnUpdate_congr hBor b m'⟩
  | @acquireExcl Γ b hFree =>
      intro st ⟨hLen, hBor⟩
      have hStFree : st.borrow b = .Free := (hBor b).trans hFree
      refine ⟨{ st with borrow := fnUpdate st.borrow b .Exclusive }, ?_, ?_, rfl⟩
      · simp [evalChecked, hStFree]
      · exact ⟨hLen, fnUpdate_congr hBor b .Exclusive⟩
  | @releaseExcl Γ b hExcl =>
      intro st ⟨hLen, hBor⟩
      have hStExcl : st.borrow b = .Exclusive := (hBor b).trans hExcl
      refine ⟨{ st with borrow := fnUpdate st.borrow b .Free }, ?_, ?_, rfl⟩
      · simp [evalChecked, hStExcl]
      · exact ⟨hLen, fnUpdate_congr hBor b .Free⟩
  | @readIdx Γ dst b idx hNotExcl hLt =>
      intro st ⟨hLen, hBor⟩
      have hStNotExcl : st.borrow b ≠ .Exclusive := by
        rw [hBor b]; exact hNotExcl
      have hStLt : idx < (st.heap b).length := by
        rw [hLen b]; exact hLt
      have hGet := listGetChecked_eq_some_unchecked (st.heap b) idx hStLt
      refine ⟨{ st with regs := fnUpdate st.regs dst (listGetUnchecked (st.heap b) idx) }, ?_, ⟨hLen, hBor⟩, rfl⟩
      unfold evalChecked
      cases hB : st.borrow b with
      | Exclusive => exact absurd hB hStNotExcl
      | Free => simp [hGet]
      | Shared n => simp [hGet]
  | @writeIdx Γ b idx src hExcl hLt =>
      intro st ⟨hLen, hBor⟩
      have hStExcl : st.borrow b = .Exclusive := (hBor b).trans hExcl
      have hStLt : idx < (st.heap b).length := by
        rw [hLen b]; exact hLt
      let arr' := listSetUnchecked (st.heap b) idx (st.regs src)
      refine ⟨{ st with heap := fnUpdate st.heap b arr' }, ?_, ?_, rfl⟩
      · simp [evalChecked, hStExcl, hStLt, arr']
      · constructor
        · intro b'
          dsimp only [fnUpdate]
          split
          · rename_i hEq
            have hEq' : b' = b := eq_of_beq hEq
            subst hEq'
            rw [listSetUnchecked_length, hLen b']
          · exact hLen b'
        · exact hBor
  | seq h₁ h₂ ih₁ ih₂ =>
      intro st hM
      obtain ⟨st₁, hEv₁, hM₁, hEr₁⟩ := ih₁ st hM
      obtain ⟨st₂, hEv₂, hM₂, hEr₂⟩ := ih₂ st₁ hM₁
      refine ⟨st₂, ?_, hM₂, ?_⟩
      · simp [evalChecked, hEv₁, hEv₂]
      · simp [evalErased, hEr₂, hEr₁]
  | @ifZero Γ Γ' cond pThen pElse hT hE ihT ihE =>
      intro st hM
      by_cases hCond : st.regs cond == 0
      · obtain ⟨st', hEv, hM', hEr⟩ := ihT st hM
        refine ⟨st', ?_, hM', ?_⟩
        · simp [evalChecked, hCond, hEv]
        · unfold evalErased
          change st'.toErased = if (st.regs cond == 0) = true then evalErased pThen st.toErased else evalErased pElse st.toErased
          simp [hCond, hEr]
      · obtain ⟨st', hEv, hM', hEr⟩ := ihE st hM
        refine ⟨st', ?_, hM', ?_⟩
        · simp [evalChecked, hCond, hEv]
        · unfold evalErased
          change st'.toErased = if (st.regs cond == 0) = true then evalErased pThen st.toErased else evalErased pElse st.toErased
          simp [hCond, hEr]

/-- Observable result of `evalChecked` projected onto the erased machine state. -/
def evalCheckedObservable (p : MemProg) (st : CheckedState) : Except SafetyTrap ErasedState :=
  (evalChecked p st).map CheckedState.toErased

/-- **Theorem C2 (Zero-Cost Memory Safety Erasure Equivalence)**:
    For every statically verified MVS-2A program `SafeProg Γ p Γ'` starting from a
    matching state, the checked VM produces the EXACT same observable state as
    the zero-overhead erased evaluator:
    `evalCheckedObservable p st = .ok (evalErased p st.toErased)`. -/
theorem zero_cost_erasure_equivalence
    {Γ Γ' : StaticCtx} {p : MemProg}
    (hSafe : SafeProg Γ p Γ')
    (st : CheckedState)
    (hMatch : StateMatches Γ st) :
    evalCheckedObservable p st = .ok (evalErased p st.toErased) := by
  obtain ⟨st', hEv, _, hEr⟩ := safe_prog_checked_eq_erased hSafe st hMatch
  unfold evalCheckedObservable
  rw [hEv]
  simp [Except.map, hEr]

/-- Dynamic safety-check counter for the checked VM. -/
def runtimeCheckCountChecked : MemProg → Nat
  | .skip              => 0
  | .setConst _ _      => 0
  | .addReg _ _ _      => 0
  | .acquireShared _   => 1
  | .releaseShared _   => 1
  | .acquireExcl _     => 1
  | .releaseExcl _     => 1
  | .readIdx _ _ _     => 2 -- 1 borrow check + 1 bounds check
  | .writeIdx _ _ _    => 2 -- 1 borrow check + 1 bounds check
  | .seq p₁ p₂         => runtimeCheckCountChecked p₁ + runtimeCheckCountChecked p₂
  | .ifZero _ p₁ p₂    => runtimeCheckCountChecked p₁ + runtimeCheckCountChecked p₂

/-- Dynamic safety-check counter for the erased native executor. -/
def runtimeCheckCountErased : MemProg → Nat
  | .skip              => 0
  | .setConst _ _      => 0
  | .addReg _ _ _      => 0
  | .acquireShared _   => 0
  | .releaseShared _   => 0
  | .acquireExcl _     => 0
  | .releaseExcl _     => 0
  | .readIdx _ _ _     => 0
  | .writeIdx _ _ _    => 0
  | .seq p₁ p₂         => runtimeCheckCountErased p₁ + runtimeCheckCountErased p₂
  | .ifZero _ p₁ p₂    => runtimeCheckCountErased p₁ + runtimeCheckCountErased p₂

/-- **Theorem C3 (Zero Runtime Check Overhead)**:
    The erased native executor performs strictly ZERO runtime bounds or borrow checks
    for every program `p`. -/
theorem erased_zero_runtime_checks (p : MemProg) :
    runtimeCheckCountErased p = 0 := by
  induction p with
  | seq p₁ p₂ ih₁ ih₂ => simp [runtimeCheckCountErased, ih₁, ih₂]
  | ifZero _ p₁ p₂ ih₁ ih₂ => simp [runtimeCheckCountErased, ih₁, ih₂]
  | _ => rfl

end TrackC_ZeroCostMemorySafetyErasure


-- ============================================================================
-- PILLAR IV: ZERO-COST ALGEBRAIC EFFECT EVIDENCE-PASSING SPECIALIZATION
--          (Dynamic Handler Stack Lookup vs. Static Evidence Passing &
--           Full Compile-Time Monomorphization)
-- ============================================================================

namespace TrackD_ZeroCostEffectEvidencePassing

/-- Identifier for an algebraic effect operation. -/
abbrev EffTag := Nat

/-- Variable identifier in the effect expression language. -/
abbrev VarId := Nat

/-- A single dynamic handler frame binding an effect operation `tag` to its
    operation implementation `impl`. -/
structure HandlerFrame where
  tag  : EffTag
  impl : Int → Int

/-- Dynamic handler stack (innermost handler at the head of the list). -/
abbrev HandlerStack := List HandlerFrame

/-- Monomorphized static evidence vector mapping each effect tag directly
    to its resolved handler implementation (O(1) direct function pointer). -/
abbrev StaticEvidence := EffTag → Option (Int → Int)

/-- Effectful expression language with algebraic `perform` and scoped `withHandler`. -/
inductive EffExpr where
  | lit (n : Int)
  | var (x : VarId)
  | add (e₁ e₂ : EffExpr)
  | letIn (x : VarId) (e₁ e₂ : EffExpr)
  | perform (tag : EffTag) (arg : EffExpr)
  | withHandler (tag : EffTag) (f : Int → Int) (body : EffExpr)

/-- Update a variable environment. -/
def envUpdate (env : VarId → Int) (x : VarId) (v : Int) : VarId → Int :=
  fun y => if y == x then v else env y

/-- Dynamic handler-stack lookup: linearly scans the handler stack from top to bottom. -/
def lookupDyn : HandlerStack → EffTag → Option (Int → Int)
  | [], _ => none
  | frame :: rest, tag =>
      if frame.tag == tag then some frame.impl else lookupDyn rest tag

/-- Compile a dynamic handler stack into a static evidence vector. -/
def compileEvidence (stk : HandlerStack) : StaticEvidence :=
  fun tag => lookupDyn stk tag

/-- Static evidence specialization when entering a `withHandler` scope. -/
def updateEvidence (ev : StaticEvidence) (tag : EffTag) (f : Int → Int) : StaticEvidence :=
  fun t => if tag == t then some f else ev t

/-- **Lemma D1**: Pushing a frame onto the dynamic handler stack commutes with
    updating the static evidence vector. -/
theorem compileEvidence_cons (frame : HandlerFrame) (stk : HandlerStack) :
    compileEvidence (frame :: stk) =
      updateEvidence (compileEvidence stk) frame.tag frame.impl := by
  funext t
  simp [compileEvidence, updateEvidence, lookupDyn]

/-- Dynamic handler-stack evaluator (`evalDynHandler`):
    performs dynamic stack lookup on every `perform` operation. -/
def evalDynHandler (stk : HandlerStack) (env : VarId → Int) : EffExpr → Option Int
  | .lit n => some n
  | .var x => some (env x)
  | .add e₁ e₂ =>
      match evalDynHandler stk env e₁, evalDynHandler stk env e₂ with
      | some v₁, some v₂ => some (v₁ + v₂)
      | _, _ => none
  | .letIn x e₁ e₂ =>
      match evalDynHandler stk env e₁ with
      | some v₁ => evalDynHandler stk (envUpdate env x v₁) e₂
      | none => none
  | .perform tag arg =>
      match evalDynHandler stk env arg, lookupDyn stk tag with
      | some v, some f => some (f v)
      | _, _ => none
  | .withHandler tag f body =>
      evalDynHandler ({ tag := tag, impl := f } :: stk) env body

/-- Static evidence-passing evaluator (`evalStaticEvidence`):
    dispatches directly through the monomorphized static evidence vector `ev`
    with zero handler-stack traversal! -/
def evalStaticEvidence (ev : StaticEvidence) (env : VarId → Int) : EffExpr → Option Int
  | .lit n => some n
  | .var x => some (env x)
  | .add e₁ e₂ =>
      match evalStaticEvidence ev env e₁, evalStaticEvidence ev env e₂ with
      | some v₁, some v₂ => some (v₁ + v₂)
      | _, _ => none
  | .letIn x e₁ e₂ =>
      match evalStaticEvidence ev env e₁ with
      | some v₁ => evalStaticEvidence ev (envUpdate env x v₁) e₂
      | none => none
  | .perform tag arg =>
      match evalStaticEvidence ev env arg, ev tag with
      | some v, some f => some (f v)
      | _, _ => none
  | .withHandler tag f body =>
      evalStaticEvidence (updateEvidence ev tag f) env body

/-- **Theorem D2 (Evidence-Passing Equivalence)**:
    For ANY handler stack `stk`, variable environment `env`, and effectful program `p`,
    static evidence-passing evaluation produces the EXACT same result as dynamic
    handler-stack evaluation:
    `evalStaticEvidence (compileEvidence stk) env p = evalDynHandler stk env p`. -/
theorem evidence_passing_equivalence
    (stk : HandlerStack) (env : VarId → Int) (p : EffExpr) :
    evalStaticEvidence (compileEvidence stk) env p = evalDynHandler stk env p := by
  induction p generalizing stk env with
  | lit n => rfl
  | var x => rfl
  | add e₁ e₂ ih₁ ih₂ =>
      simp only [evalStaticEvidence, evalDynHandler]
      rw [ih₁ stk env, ih₂ stk env]
  | letIn x e₁ e₂ ih₁ ih₂ =>
      simp only [evalStaticEvidence, evalDynHandler]
      rw [ih₁ stk env]
      cases evalDynHandler stk env e₁ with
      | none => rfl
      | some v₁ => exact ih₂ stk (envUpdate env x v₁)
  | perform tag arg ih =>
      simp only [evalStaticEvidence, evalDynHandler, compileEvidence]
      rw [ih stk env]
  | withHandler tag f body ih =>
      simp only [evalStaticEvidence, evalDynHandler]
      rw [← compileEvidence_cons { tag := tag, impl := f } stk]
      exact ih ({ tag := tag, impl := f } :: stk) env

-- Full Compile-Time Monomorphization (Erasing ALL Effect Syntax & Handler Stacks)

/-- Pure, effect-free target IR: has NO `perform`, NO `withHandler`, and NO handler stack!
    Every effect call is monomorphized into a direct static function call `directCall`. -/
inductive PureExpr where
  | lit (n : Int)
  | var (x : VarId)
  | add (e₁ e₂ : PureExpr)
  | letIn (x : VarId) (e₁ e₂ : PureExpr)
  | directCall (f : Int → Int) (arg : PureExpr)
  | unhandledTrap

/-- Evaluator for monomorphized pure target IR (zero handler stack, zero lookup). -/
def evalPure (env : VarId → Int) : PureExpr → Option Int
  | .lit n => some n
  | .var x => some (env x)
  | .add e₁ e₂ =>
      match evalPure env e₁, evalPure env e₂ with
      | some v₁, some v₂ => some (v₁ + v₂)
      | _, _ => none
  | .letIn x e₁ e₂ =>
      match evalPure env e₁ with
      | some v₁ => evalPure (envUpdate env x v₁) e₂
      | none => none
  | .directCall f arg =>
      match evalPure env arg with
      | some v => some (f v)
      | none => none
  | .unhandledTrap => none

/-- Compile-time monomorphization pass: lowers `EffExpr` to `PureExpr` by resolving
    every `perform` against compile-time `StaticEvidence` and completely erasing
    every `withHandler` frame. -/
def monomorphize (ev : StaticEvidence) : EffExpr → PureExpr
  | .lit n => .lit n
  | .var x => .var x
  | .add e₁ e₂ => .add (monomorphize ev e₁) (monomorphize ev e₂)
  | .letIn x e₁ e₂ => .letIn x (monomorphize ev e₁) (monomorphize ev e₂)
  | .perform tag arg =>
      match ev tag with
      | some f => .directCall f (monomorphize ev arg)
      | none   => .unhandledTrap
  | .withHandler tag f body =>
      monomorphize (updateEvidence ev tag f) body

/-- **Theorem D3 (Monomorphization Equivalence with Static Evidence)**:
    Evaluating the monomorphized pure IR (which has NO handler stack at all)
    is bit-for-bit identical to `evalStaticEvidence`. -/
theorem monomorphize_eq_static_evidence
    (ev : StaticEvidence) (env : VarId → Int) (p : EffExpr) :
    evalPure env (monomorphize ev p) = evalStaticEvidence ev env p := by
  induction p generalizing ev env with
  | lit n => rfl
  | var x => rfl
  | add e₁ e₂ ih₁ ih₂ =>
      simp only [monomorphize, evalPure, evalStaticEvidence]
      rw [ih₁ ev env, ih₂ ev env]
  | letIn x e₁ e₂ ih₁ ih₂ =>
      simp only [monomorphize, evalPure, evalStaticEvidence]
      rw [ih₁ ev env]
      cases evalStaticEvidence ev env e₁ with
      | none => rfl
      | some v₁ => exact ih₂ ev (envUpdate env x v₁)
  | perform tag arg ih =>
      simp only [monomorphize, evalStaticEvidence]
      cases hEv : ev tag with
      | none =>
          simp [evalPure]
      | some f =>
          simp only [evalPure]
          rw [ih ev env]
          cases evalStaticEvidence ev env arg <;> rfl
  | withHandler tag f body ih =>
      simp only [monomorphize, evalStaticEvidence]
      exact ih (updateEvidence ev tag f) env

/-- **Theorem D4 (End-to-End Zero-Cost Monomorphization Equivalence)**:
    Compiling an effectful program `p` with `monomorphize (compileEvidence stk) p`
    into pure direct-call IR preserves exact dynamic handler-stack semantics
    with ZERO handler frames and ZERO dynamic dispatch! -/
theorem monomorphize_zero_dispatch_equivalence
    (stk : HandlerStack) (env : VarId → Int) (p : EffExpr) :
    evalPure env (monomorphize (compileEvidence stk) p) = evalDynHandler stk env p := by
  rw [monomorphize_eq_static_evidence, evidence_passing_equivalence]

/-- Count of dynamic handler-stack lookups performed by a monomorphized `PureExpr`. -/
def pureDynamicDispatchCount : PureExpr → Nat
  | .lit _           => 0
  | .var _           => 0
  | .add e₁ e₂       => pureDynamicDispatchCount e₁ + pureDynamicDispatchCount e₂
  | .letIn _ e₁ e₂   => pureDynamicDispatchCount e₁ + pureDynamicDispatchCount e₂
  | .directCall _ a  => pureDynamicDispatchCount a
  | .unhandledTrap   => 0

/-- **Theorem D5 (Zero Dynamic Dispatch Overhead)**:
    Every monomorphized `PureExpr` performs strictly ZERO dynamic handler lookups. -/
theorem monomorphize_zero_dynamic_dispatch (ev : StaticEvidence) (p : EffExpr) :
    pureDynamicDispatchCount (monomorphize ev p) = 0 := by
  induction p generalizing ev with
  | lit _ => rfl
  | var _ => rfl
  | add e₁ e₂ ih₁ ih₂ => simp [monomorphize, pureDynamicDispatchCount, ih₁, ih₂]
  | letIn _ e₁ e₂ ih₁ ih₂ => simp [monomorphize, pureDynamicDispatchCount, ih₁, ih₂]
  | perform tag arg ih =>
      simp only [monomorphize]
      cases ev tag <;> simp [pureDynamicDispatchCount, ih]
  | withHandler tag f body ih =>
      simp only [monomorphize]
      exact ih (updateEvidence ev tag f)

end TrackD_ZeroCostEffectEvidencePassing


-- ============================================================================
-- UNIFIED PILLAR: END-TO-END FOUR-TRACK INTEGRATION THEOREM
-- ============================================================================

namespace UnifiedPillar

open TrackA_VerificationLimit
open TrackB_CertifiedCompilationDDC
open TrackC_ZeroCostMemorySafetyErasure
open TrackD_ZeroCostEffectEvidencePassing

/-- **Grand Theorem (Gift Four Frontier Tracks Unified Pillar)**:
    Simultaneously combines all four frontier tracks for a certified Gift artifact:
    1. **Pillar I (Verification Limit)**: Strict Wall 1 → Wall 2 acceptance guarantees
       `Valid φ` for ANY untrusted prover `P`, and `dev` mode never silently marks
       unverified obligations as `Proven`.
    2. **Pillar II (3-Way DDC)**: Unanimous agreement across `(llvm, cranelift, giftVm)`
       with ≥1 faithful backend guarantees `compiledOut = SpecEval prog`.
    3. **Pillar III (Zero-Cost Memory Safety Erasure)**: Statically verified MVS-2A
       programs execute with 0 runtime checks and exact semantic equivalence to
       the bounds- and borrow-checked VM.
    4. **Pillar IV (Zero-Cost Algebraic Effect Evidence-Passing)**: Static evidence-passing
       and full compile-time monomorphization execute with 0 dynamic handler lookups
       and exact semantic equivalence to dynamic handler-stack execution. -/
theorem gift_four_tracks_unified_pillar
    -- Pillar I inputs
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool}
    (hWall2Sound : CheckerSound Valid check)
    (P : Formula → Option Cert) (φ : Formula)
    (hStrictAcc : strictCompile P check φ = true)
    -- Pillar II inputs
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out) (prog : Prog) (compiledOut : Out)
    (hOneFaithful : AtLeastOneFaithful SpecEval B prog)
    (hDdcAgree : ddcAgree B prog = some compiledOut)
    -- Pillar III inputs
    {Γ Γ' : StaticCtx} (memP : MemProg)
    (hSafeMem : SafeProg Γ memP Γ')
    (st : CheckedState) (hStateMatch : StateMatches Γ st)
    -- Pillar IV inputs
    (stk : HandlerStack) (env : VarId → Int) (effP : EffExpr) :
    -- Unified Four-Pillar Conclusions
    Valid φ ∧
    compiledOut = SpecEval prog ∧
    (evalCheckedObservable memP st = .ok (evalErased memP st.toErased) ∧
      runtimeCheckCountErased memP = 0) ∧
    (evalStaticEvidence (compileEvidence stk) env effP = evalDynHandler stk env effP ∧
      evalPure env (monomorphize (compileEvidence stk) effP) = evalDynHandler stk env effP ∧
      pureDynamicDispatchCount (monomorphize (compileEvidence stk) effP) = 0) := by
  refine ⟨?_, ?_, ⟨?_, ?_⟩, ⟨?_, ?_, ?_⟩⟩
  · exact untrusted_prover_immunity hWall2Sound P φ hStrictAcc
  · exact ddc_soundness SpecEval B prog compiledOut hOneFaithful hDdcAgree
  · exact zero_cost_erasure_equivalence hSafeMem st hStateMatch
  · exact erased_zero_runtime_checks memP
  · exact evidence_passing_equivalence stk env effP
  · exact monomorphize_zero_dispatch_equivalence stk env effP
  · exact monomorphize_zero_dynamic_dispatch (compileEvidence stk) effP

end UnifiedPillar

end Gift15_FourTracksUnifiedPillar

-- ============================================================================
-- AXIOM AUDIT (#print axioms for every major theorem)
-- ============================================================================

-- Pillar I: Verification Limit
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.untrusted_prover_immunity
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.portfolio_untrusted_immunity
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.proven_implies_valid
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.strict_mode_never_runtime_guarded
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.strict_accepted_implies_valid
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.dev_unverified_marked_runtime_guarded
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.strict_module_all_valid
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.gradual_mode_end_to_end_safety
#print axioms Gift15_FourTracksUnifiedPillar.TrackA_VerificationLimit.arithCheck_sound

-- Pillar II: Certified Compilation & 3-Way DDC
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.ddc_soundness
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.ddc_no_silent_miscompilation
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.ddc_detects_single_backend_bug
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.ddc_completeness_all_faithful
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.ddc_majority_soundness
#print axioms Gift15_FourTracksUnifiedPillar.TrackB_CertifiedCompilationDDC.pass_composition_faithful

-- Pillar III: Zero-Cost Memory Safety Erasure
#print axioms Gift15_FourTracksUnifiedPillar.TrackC_ZeroCostMemorySafetyErasure.safe_prog_checked_eq_erased
#print axioms Gift15_FourTracksUnifiedPillar.TrackC_ZeroCostMemorySafetyErasure.zero_cost_erasure_equivalence
#print axioms Gift15_FourTracksUnifiedPillar.TrackC_ZeroCostMemorySafetyErasure.erased_zero_runtime_checks

-- Pillar IV: Zero-Cost Algebraic Effect Evidence-Passing Specialization
#print axioms Gift15_FourTracksUnifiedPillar.TrackD_ZeroCostEffectEvidencePassing.evidence_passing_equivalence
#print axioms Gift15_FourTracksUnifiedPillar.TrackD_ZeroCostEffectEvidencePassing.monomorphize_eq_static_evidence
#print axioms Gift15_FourTracksUnifiedPillar.TrackD_ZeroCostEffectEvidencePassing.monomorphize_zero_dispatch_equivalence
#print axioms Gift15_FourTracksUnifiedPillar.TrackD_ZeroCostEffectEvidencePassing.monomorphize_zero_dynamic_dispatch

-- Unified Pillar
#print axioms Gift15_FourTracksUnifiedPillar.UnifiedPillar.gift_four_tracks_unified_pillar
