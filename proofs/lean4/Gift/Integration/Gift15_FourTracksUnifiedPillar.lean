-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-CONST-00) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! Gift15: Four Frontier Tracks Unified Pillar combining:
    (I) Verification Limit (Wall 1 untrusted prover + Wall 2 sound checker + gradual mode),
    (II) Certified Compilation & 3-Way DDC (LLVM / Cranelift / gift-vm),
    (III) Zero-Cost MVS-2A Memory Safety Erasure, and
    (IV) Zero-Cost Algebraic Effect Evidence-Passing & Monomorphization. -/

namespace Gift15_FourTracksUnifiedPillar

/-! ## Pillar I: Verification Limit -/

namespace TrackA_VerificationLimit

inductive BuildMode where
  | strict | dev
  deriving DecidableEq, Repr

inductive ObligationStatus where
  | Proven | RuntimeGuarded | Rejected
  deriving DecidableEq, Repr

def CheckerSound {Formula Cert : Type} (Valid : Formula → Prop)
    (check : Formula → Cert → Bool) : Prop :=
  ∀ φ c, check φ c = true → Valid φ

def strictCompile {Formula Cert : Type}
    (P : Formula → Option Cert) (check : Formula → Cert → Bool) (φ : Formula) : Bool :=
  match P φ with
  | some c => check φ c
  | none   => false

/-- Untrusted-prover immunity: for any prover `P`, strict acceptance implies `Valid φ`. -/
theorem untrusted_prover_immunity
    {Formula Cert : Type} {Valid : Formula → Prop} {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check) (P : Formula → Option Cert) (φ : Formula)
    (hAcc : strictCompile P check φ = true) : Valid φ := by
  unfold strictCompile at hAcc
  cases hP : P φ with
  | none => rw [hP] at hAcc; contradiction
  | some c => rw [hP] at hAcc; exact hSound φ c hAcc

def compileObligation {Formula Cert : Type}
    (mode : BuildMode) (P : Formula → Option Cert) (check : Formula → Cert → Bool)
    (φ : Formula) : ObligationStatus :=
  if strictCompile P check φ then .Proven
  else match mode with | .strict => .Rejected | .dev => .RuntimeGuarded

theorem proven_implies_valid
    {Formula Cert : Type} {Valid : Formula → Prop} {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check) (mode : BuildMode)
    (P : Formula → Option Cert) (φ : Formula)
    (hProv : compileObligation mode P check φ = .Proven) : Valid φ := by
  unfold compileObligation at hProv
  cases hSC : strictCompile P check φ with
  | true => exact untrusted_prover_immunity hSound P φ hSC
  | false => rw [hSC] at hProv; cases mode <;> simp at hProv

theorem strict_accepted_implies_valid
    {Formula Cert : Type} {Valid : Formula → Prop} {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check) (P : Formula → Option Cert) (φ : Formula)
    (hNotRej : compileObligation .strict P check φ ≠ .Rejected) : Valid φ := by
  unfold compileObligation at hNotRej
  cases hSC : strictCompile P check φ with
  | true => exact untrusted_prover_immunity hSound P φ hSC
  | false => rw [hSC] at hNotRej; simp at hNotRej

def compileModule {Formula Cert : Type}
    (mode : BuildMode) (P : Formula → Option Cert) (check : Formula → Cert → Bool)
    (obs : List Formula) : List (Formula × ObligationStatus) :=
  obs.map (fun φ => (φ, compileObligation mode P check φ))

def strictModuleAccepted {Formula Cert : Type}
    (P : Formula → Option Cert) (check : Formula → Cert → Bool) (obs : List Formula) : Prop :=
  ∀ entry ∈ compileModule .strict P check obs, entry.2 ≠ .Rejected

/-- Module-level strict soundness: every obligation in an accepted `--strict` module is `Valid`. -/
theorem strict_module_all_valid
    {Formula Cert : Type} {Valid : Formula → Prop} {check : Formula → Cert → Bool}
    (hSound : CheckerSound Valid check) (P : Formula → Option Cert) (obs : List Formula)
    (hAcc : strictModuleAccepted P check obs) : ∀ φ ∈ obs, Valid φ := by
  intro φ hMem
  have hEntry : (φ, compileObligation .strict P check φ) ∈ compileModule .strict P check obs := by
    unfold compileModule; exact List.mem_map.mpr ⟨φ, hMem, rfl⟩
  exact strict_accepted_implies_valid hSound P φ (hAcc _ hEntry)

def devRuntimeSafe {Formula : Type} (guard : Formula → Bool)
    (status : ObligationStatus) (φ : Formula) : Bool :=
  match status with
  | .Proven         => true
  | .RuntimeGuarded => guard φ
  | .Rejected       => false

/-- Gradual mode end-to-end safety across static Wall 2 proofs and dynamic `dev` guards. -/
theorem gradual_mode_end_to_end_safety
    {Formula Cert : Type} {Valid : Formula → Prop}
    {check : Formula → Cert → Bool} {guard : Formula → Bool}
    (hSound : CheckerSound Valid check) (hGuard : ∀ φ, guard φ = true → Valid φ)
    (mode : BuildMode) (P : Formula → Option Cert) (φ : Formula)
    (hSafe : devRuntimeSafe guard (compileObligation mode P check φ) φ = true) : Valid φ := by
  cases hSt : compileObligation mode P check φ with
  | Proven => exact proven_implies_valid hSound mode P φ hSt
  | RuntimeGuarded => rw [hSt] at hSafe; exact hGuard φ hSafe
  | Rejected => rw [hSt] at hSafe; simp [devRuntimeSafe] at hSafe

inductive ArithFormula where
  | eqConst (a b : Int)
  | leConst (a b : Int)
  | conj (φ₁ φ₂ : ArithFormula)
  | imp (φ₁ φ₂ : ArithFormula)
  deriving DecidableEq, Repr

def ArithValid : ArithFormula → Prop
  | .eqConst a b => a = b
  | .leConst a b => a ≤ b
  | .conj φ₁ φ₂  => ArithValid φ₁ ∧ ArithValid φ₂
  | .imp φ₁ φ₂   => ArithValid φ₁ → ArithValid φ₂

inductive ArithCert where
  | refl | leEval | conjIntro (c₁ c₂ : ArithCert)
  | mp (prem : ArithFormula) (cPrem cImp : ArithCert) | impRefl
  deriving Repr

def arithCheck : ArithFormula → ArithCert → Bool
  | .eqConst a b, .refl => decide (a = b)
  | .leConst a b, .leEval => decide (a ≤ b)
  | .conj φ₁ φ₂, .conjIntro c₁ c₂ => arithCheck φ₁ c₁ && arithCheck φ₂ c₂
  | .imp φ₁ φ₂, .impRefl => decide (φ₁ = φ₂)
  | φ, .mp prem cPrem cImp => arithCheck prem cPrem && arithCheck (.imp prem φ) cImp
  | _, _ => false

/-- Concrete Wall 2 kernel soundness witnessing Pillar I non-vacuity. -/
theorem arithCheck_sound : CheckerSound ArithValid arithCheck := by
  intro φ c
  induction c generalizing φ with
  | refl => cases φ <;> simp [arithCheck, ArithValid]
  | leEval => cases φ <;> simp [arithCheck, ArithValid]
  | conjIntro c₁ c₂ ih₁ ih₂ =>
      cases φ with
      | conj φ₁ φ₂ =>
          simp only [arithCheck, Bool.and_eq_true, ArithValid]
          intro ⟨h₁, h₂⟩; exact ⟨ih₁ φ₁ h₁, ih₂ φ₂ h₂⟩
      | _ => simp [arithCheck]
  | mp prem cPrem cImp ihPrem ihImp =>
      cases φ <;> (simp only [arithCheck, Bool.and_eq_true]; intro ⟨h₁, h₂⟩; exact ihImp _ h₂ (ihPrem prem h₁))
  | impRefl =>
      cases φ with
      | imp φ₁ φ₂ => simp only [arithCheck, decide_eq_true_eq, ArithValid]; intro hEq h; exact hEq ▸ h
      | _ => simp [arithCheck]

end TrackA_VerificationLimit

/-! ## Pillar II: Certified Compilation & 3-Way DDC -/

namespace TrackB_CertifiedCompilationDDC

inductive BackendId where
  | llvm | cranelift | giftVm
  deriving DecidableEq, Repr

structure TripleBackends (Prog Out : Type) where
  llvm      : Prog → Out
  cranelift : Prog → Out
  giftVm    : Prog → Out

def TripleBackends.run {Prog Out : Type} (B : TripleBackends Prog Out)
    (id : BackendId) (prog : Prog) : Out :=
  match id with
  | .llvm      => B.llvm prog
  | .cranelift => B.cranelift prog
  | .giftVm    => B.giftVm prog

def AtLeastOneFaithful {Prog Out : Type} (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out) (prog : Prog) : Prop :=
  B.llvm prog = SpecEval prog ∨ B.cranelift prog = SpecEval prog ∨ B.giftVm prog = SpecEval prog

def AtLeastTwoFaithful {Prog Out : Type} (SpecEval : Prog → Out)
    (B : TripleBackends Prog Out) (prog : Prog) : Prop :=
  (B.llvm prog = SpecEval prog ∧ B.cranelift prog = SpecEval prog) ∨
  (B.llvm prog = SpecEval prog ∧ B.giftVm prog = SpecEval prog) ∨
  (B.cranelift prog = SpecEval prog ∧ B.giftVm prog = SpecEval prog)

def ddcAgree {Prog Out : Type} [BEq Out] (B : TripleBackends Prog Out) (prog : Prog) : Option Out :=
  if B.llvm prog == B.cranelift prog && B.cranelift prog == B.giftVm prog then
    some (B.llvm prog)
  else
    none

/-- 3-Way DDC soundness: if ≥1 backend is faithful and all 3 agree on `o`, `o = SpecEval prog`. -/
theorem ddc_soundness
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out) (B : TripleBackends Prog Out) (prog : Prog) (o : Out)
    (hFaithful : AtLeastOneFaithful SpecEval B prog)
    (hAgree : ddcAgree B prog = some o) : o = SpecEval prog := by
  unfold ddcAgree at hAgree
  split at hAgree
  · rename_i hCond
    simp only [Bool.and_eq_true, beq_iff_eq] at hCond
    obtain ⟨h12, h23⟩ := hCond
    injection hAgree with hEq; subst hEq
    rcases hFaithful with hL | hC | hV
    · exact hL
    · exact h12.trans hC
    · exact (h12.trans h23).trans hV
  · contradiction

/-- Single-backend miscompilation detection: ≥1 faithful + ≥1 buggy backend implies `ddcAgree = none`. -/
theorem ddc_detects_single_backend_bug
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out) (B : TripleBackends Prog Out) (prog : Prog)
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
        injection h with hEq; subst hEq
        obtain ⟨id, hBug⟩ := hOneBuggy
        cases id with
        | llvm => exact hBug hSpec
        | cranelift => exact hBug (h12.symm.trans hSpec)
        | giftVm => exact hBug ((h12.trans h23).symm.trans hSpec)
      · contradiction

def ddcMajority {Prog Out : Type} [BEq Out] (B : TripleBackends Prog Out) (prog : Prog) : Option Out :=
  if B.llvm prog == B.cranelift prog then some (B.llvm prog)
  else if B.llvm prog == B.giftVm prog then some (B.llvm prog)
  else if B.cranelift prog == B.giftVm prog then some (B.cranelift prog)
  else none

/-- 2-of-3 majority vote soundness & availability against a Byzantine third backend. -/
theorem ddc_majority_soundness
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out) (B : TripleBackends Prog Out) (prog : Prog)
    (hTwo : AtLeastTwoFaithful SpecEval B prog) :
    ddcMajority B prog = some (SpecEval prog) := by
  unfold ddcMajority
  rcases hTwo with ⟨hL, hC⟩ | ⟨hL, hV⟩ | ⟨hC, hV⟩
  · rw [hL, hC]; simp
  · by_cases h12 : B.llvm prog = B.cranelift prog
    · rw [beq_iff_eq.mpr h12]; simp [hL]
    · rw [beq_false_of_ne h12, beq_iff_eq.mpr (hL.trans hV.symm)]; simp [hL]
  · by_cases h12 : B.llvm prog = B.cranelift prog
    · rw [beq_iff_eq.mpr h12]; simp [h12, hC]
    · have h13 : B.llvm prog ≠ B.giftVm prog := fun hEq => h12 (hEq.trans (hV.trans hC.symm))
      rw [beq_false_of_ne h12, beq_false_of_ne h13, beq_iff_eq.mpr (hC.trans hV.symm)]; simp [hC]

end TrackB_CertifiedCompilationDDC

/-! ## Pillar III: Zero-Cost Memory Safety Erasure (MVS-2A) -/

namespace TrackC_ZeroCostMemorySafetyErasure

inductive BorrowMode where
  | Free | Shared (readers : Nat) | Exclusive
  deriving DecidableEq, Repr

abbrev RegId := Nat
abbrev BufId := Nat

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

inductive SafetyTrap where
  | BoundsViolation | BorrowViolation
  deriving DecidableEq, Repr

structure ErasedState where
  regs : RegId → Int
  heap : BufId → List Int

structure CheckedState where
  regs   : RegId → Int
  heap   : BufId → List Int
  borrow : BufId → BorrowMode

def CheckedState.toErased (st : CheckedState) : ErasedState := { regs := st.regs, heap := st.heap }

def fnUpdate {α : Type} (f : Nat → α) (k : Nat) (v : α) : Nat → α :=
  fun x => if x == k then v else f x

def listSetUnchecked (xs : List Int) (i : Nat) (v : Int) : List Int :=
  match xs, i with
  | [], _          => []
  | _ :: tl, 0     => v :: tl
  | hd :: tl, n+1  => hd :: listSetUnchecked tl n v

theorem listSetUnchecked_length (xs : List Int) (i : Nat) (v : Int) :
    (listSetUnchecked xs i v).length = xs.length := by
  induction xs generalizing i with
  | nil => simp [listSetUnchecked]
  | cons hd tl ih => cases i with
    | zero => simp [listSetUnchecked]
    | succ n => simp [listSetUnchecked, ih]

def listGetChecked (xs : List Int) (i : Nat) : Option Int :=
  match xs, i with
  | [], _          => none
  | hd :: _, 0     => some hd
  | _ :: tl, n+1   => listGetChecked tl n

def listGetUnchecked (xs : List Int) (i : Nat) : Int :=
  match xs, i with
  | [], _          => 0
  | hd :: _, 0     => hd
  | _ :: tl, n+1   => listGetUnchecked tl n

theorem listGetChecked_eq_some_unchecked (xs : List Int) (i : Nat) (h : i < xs.length) :
    listGetChecked xs i = some (listGetUnchecked xs i) := by
  induction xs generalizing i with
  | nil => simp at h
  | cons hd tl ih =>
      cases i with
      | zero => rfl
      | succ n => simp only [List.length_cons, Nat.succ_lt_succ_iff] at h; exact ih n h

def acquireSharedMode : BorrowMode → Option BorrowMode
  | .Free      => some (.Shared 1)
  | .Shared n  => some (.Shared (n + 1))
  | .Exclusive => none

def releaseSharedMode : BorrowMode → Option BorrowMode
  | .Shared 1       => some .Free
  | .Shared (n + 2) => some (.Shared (n + 1))
  | _               => none

def evalChecked : MemProg → CheckedState → Except SafetyTrap CheckedState
  | .skip, st => .ok st
  | .setConst dst val, st => .ok { st with regs := fnUpdate st.regs dst val }
  | .addReg dst r₁ r₂, st => .ok { st with regs := fnUpdate st.regs dst (st.regs r₁ + st.regs r₂) }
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
            .ok { st with heap := fnUpdate st.heap b (listSetUnchecked (st.heap b) idx (st.regs src)) }
          else .error .BoundsViolation
      | _ => .error .BorrowViolation
  | .seq p₁ p₂, st =>
      match evalChecked p₁ st with
      | .ok st₁  => evalChecked p₂ st₁
      | .error e => .error e
  | .ifZero cond pThen pElse, st =>
      if st.regs cond == 0 then evalChecked pThen st else evalChecked pElse st

def evalErased : MemProg → ErasedState → ErasedState
  | .skip, st => st
  | .setConst dst val, st => { st with regs := fnUpdate st.regs dst val }
  | .addReg dst r₁ r₂, st => { st with regs := fnUpdate st.regs dst (st.regs r₁ + st.regs r₂) }
  | .acquireShared _, st | .releaseShared _, st | .acquireExcl _, st | .releaseExcl _, st => st
  | .readIdx dst b idx, st => { st with regs := fnUpdate st.regs dst (listGetUnchecked (st.heap b) idx) }
  | .writeIdx b idx src, st =>
      { st with heap := fnUpdate st.heap b (listSetUnchecked (st.heap b) idx (st.regs src)) }
  | .seq p₁ p₂, st => evalErased p₂ (evalErased p₁ st)
  | .ifZero cond pThen pElse, st =>
      if st.regs cond == 0 then evalErased pThen st else evalErased pElse st

structure StaticCtx where
  lenMap : BufId → Nat
  bMap   : BufId → BorrowMode

def StateMatches (Γ : StaticCtx) (st : CheckedState) : Prop :=
  (∀ b, (st.heap b).length = Γ.lenMap b) ∧ (∀ b, st.borrow b = Γ.bMap b)

inductive SafeProg : StaticCtx → MemProg → StaticCtx → Prop where
  | skip {Γ} : SafeProg Γ .skip Γ
  | setConst {Γ dst val} : SafeProg Γ (.setConst dst val) Γ
  | addReg {Γ dst r₁ r₂} : SafeProg Γ (.addReg dst r₁ r₂) Γ
  | acquireShared {Γ b m'} :
      acquireSharedMode (Γ.bMap b) = some m' →
      SafeProg Γ (.acquireShared b) { Γ with bMap := fnUpdate Γ.bMap b m' }
  | releaseShared {Γ b m'} :
      releaseSharedMode (Γ.bMap b) = some m' →
      SafeProg Γ (.releaseShared b) { Γ with bMap := fnUpdate Γ.bMap b m' }
  | acquireExcl {Γ b} :
      Γ.bMap b = .Free → SafeProg Γ (.acquireExcl b) { Γ with bMap := fnUpdate Γ.bMap b .Exclusive }
  | releaseExcl {Γ b} :
      Γ.bMap b = .Exclusive → SafeProg Γ (.releaseExcl b) { Γ with bMap := fnUpdate Γ.bMap b .Free }
  | readIdx {Γ dst b idx} : Γ.bMap b ≠ .Exclusive → idx < Γ.lenMap b → SafeProg Γ (.readIdx dst b idx) Γ
  | writeIdx {Γ b idx src} : Γ.bMap b = .Exclusive → idx < Γ.lenMap b → SafeProg Γ (.writeIdx b idx src) Γ
  | seq {Γ₀ Γ₁ Γ₂ p₁ p₂} : SafeProg Γ₀ p₁ Γ₁ → SafeProg Γ₁ p₂ Γ₂ → SafeProg Γ₀ (.seq p₁ p₂) Γ₂
  | ifZero {Γ Γ' cond pThen pElse} :
      SafeProg Γ pThen Γ' → SafeProg Γ pElse Γ' → SafeProg Γ (.ifZero cond pThen pElse) Γ'

theorem fnUpdate_congr {α : Type} {f g : Nat → α} (h : ∀ x, f x = g x) (k : Nat) (v : α) :
    ∀ x, fnUpdate f k v x = fnUpdate g k v x := by
  intro x; unfold fnUpdate; split
  · rfl
  · exact h x

/-- Trap-freedom, state-invariant preservation, and bit-exact erasure simulation. -/
theorem safe_prog_checked_eq_erased {Γ Γ' : StaticCtx} {p : MemProg} (hSafe : SafeProg Γ p Γ') :
    ∀ st : CheckedState, StateMatches Γ st →
      ∃ st' : CheckedState,
        evalChecked p st = .ok st' ∧ StateMatches Γ' st' ∧ st'.toErased = evalErased p st.toErased := by
  induction hSafe with
  | skip => intro st hM; exact ⟨st, rfl, hM, rfl⟩
  | setConst => intro st hM; exact ⟨{ st with regs := fnUpdate st.regs _ _ }, rfl, hM, rfl⟩
  | addReg => intro st hM; exact ⟨{ st with regs := fnUpdate st.regs _ _ }, rfl, hM, rfl⟩
  | @acquireShared Γ b m' hAcq =>
      intro st ⟨hLen, hBor⟩
      have hStAcq : acquireSharedMode (st.borrow b) = some m' := by rw [hBor b]; exact hAcq
      exact ⟨{ st with borrow := fnUpdate st.borrow b m' }, by simp [evalChecked, hStAcq],
        ⟨hLen, fnUpdate_congr hBor b m'⟩, rfl⟩
  | @releaseShared Γ b m' hRel =>
      intro st ⟨hLen, hBor⟩
      have hStRel : releaseSharedMode (st.borrow b) = some m' := by rw [hBor b]; exact hRel
      exact ⟨{ st with borrow := fnUpdate st.borrow b m' }, by simp [evalChecked, hStRel],
        ⟨hLen, fnUpdate_congr hBor b m'⟩, rfl⟩
  | @acquireExcl Γ b hFree =>
      intro st ⟨hLen, hBor⟩
      have hStFree : st.borrow b = .Free := (hBor b).trans hFree
      exact ⟨{ st with borrow := fnUpdate st.borrow b .Exclusive }, by simp [evalChecked, hStFree],
        ⟨hLen, fnUpdate_congr hBor b .Exclusive⟩, rfl⟩
  | @releaseExcl Γ b hExcl =>
      intro st ⟨hLen, hBor⟩
      have hStExcl : st.borrow b = .Exclusive := (hBor b).trans hExcl
      exact ⟨{ st with borrow := fnUpdate st.borrow b .Free }, by simp [evalChecked, hStExcl],
        ⟨hLen, fnUpdate_congr hBor b .Free⟩, rfl⟩
  | @readIdx Γ dst b idx hNotExcl hLt =>
      intro st ⟨hLen, hBor⟩
      have hStNotExcl : st.borrow b ≠ .Exclusive := by rw [hBor b]; exact hNotExcl
      have hStLt : idx < (st.heap b).length := by rw [hLen b]; exact hLt
      have hGet := listGetChecked_eq_some_unchecked (st.heap b) idx hStLt
      refine ⟨{ st with regs := fnUpdate st.regs dst (listGetUnchecked (st.heap b) idx) }, ?_, ⟨hLen, hBor⟩, rfl⟩
      unfold evalChecked
      cases hB : st.borrow b with
      | Exclusive => exact absurd hB hStNotExcl
      | Free => simp [hGet]
      | Shared _ => simp [hGet]
  | @writeIdx Γ b idx src hExcl hLt =>
      intro st ⟨hLen, hBor⟩
      have hStExcl : st.borrow b = .Exclusive := (hBor b).trans hExcl
      have hStLt : idx < (st.heap b).length := by rw [hLen b]; exact hLt
      let arr' := listSetUnchecked (st.heap b) idx (st.regs src)
      refine ⟨{ st with heap := fnUpdate st.heap b arr' }, by simp [evalChecked, hStExcl, hStLt, arr'], ?_, rfl⟩
      refine ⟨fun b' => ?_, hBor⟩
      dsimp only [fnUpdate]; split
      · rename_i hEq; have hEq' : b' = b := eq_of_beq hEq; subst hEq'
        rw [listSetUnchecked_length, hLen b']
      · exact hLen b'
  | seq _ _ ih₁ ih₂ =>
      intro st hM
      obtain ⟨st₁, hEv₁, hM₁, hEr₁⟩ := ih₁ st hM
      obtain ⟨st₂, hEv₂, hM₂, hEr₂⟩ := ih₂ st₁ hM₁
      exact ⟨st₂, by simp [evalChecked, hEv₁, hEv₂], hM₂, by simp [evalErased, hEr₂, hEr₁]⟩
  | @ifZero Γ Γ' cond pThen pElse _ _ ihT ihE =>
      intro st hM
      by_cases hCond : st.regs cond == 0
      · obtain ⟨st', hEv, hM', hEr⟩ := ihT st hM
        refine ⟨st', by simp [evalChecked, hCond, hEv], hM', ?_⟩
        unfold evalErased
        change st'.toErased = if (st.regs cond == 0) = true then evalErased pThen st.toErased else evalErased pElse st.toErased
        simp [hCond, hEr]
      · obtain ⟨st', hEv, hM', hEr⟩ := ihE st hM
        refine ⟨st', by simp [evalChecked, hCond, hEv], hM', ?_⟩
        unfold evalErased
        change st'.toErased = if (st.regs cond == 0) = true then evalErased pThen st.toErased else evalErased pElse st.toErased
        simp [hCond, hEr]

def evalCheckedObservable (p : MemProg) (st : CheckedState) : Except SafetyTrap ErasedState :=
  (evalChecked p st).map CheckedState.toErased

/-- Zero-cost memory safety erasure equivalence. -/
theorem zero_cost_erasure_equivalence
    {Γ Γ' : StaticCtx} {p : MemProg} (hSafe : SafeProg Γ p Γ')
    (st : CheckedState) (hMatch : StateMatches Γ st) :
    evalCheckedObservable p st = .ok (evalErased p st.toErased) := by
  obtain ⟨st', hEv, _, hEr⟩ := safe_prog_checked_eq_erased hSafe st hMatch
  unfold evalCheckedObservable; rw [hEv]; simp [Except.map, hEr]

def runtimeCheckCountErased : MemProg → Nat
  | .seq p₁ p₂ | .ifZero _ p₁ p₂ => runtimeCheckCountErased p₁ + runtimeCheckCountErased p₂
  | _ => 0

/-- Erased native execution performs zero runtime bounds or borrow checks. -/
theorem erased_zero_runtime_checks (p : MemProg) : runtimeCheckCountErased p = 0 := by
  induction p with
  | seq _ _ ih₁ ih₂ => simp [runtimeCheckCountErased, ih₁, ih₂]
  | ifZero _ _ _ ih₁ ih₂ => simp [runtimeCheckCountErased, ih₁, ih₂]
  | _ => rfl

end TrackC_ZeroCostMemorySafetyErasure

/-! ## Pillar IV: Zero-Cost Algebraic Effect Evidence-Passing Specialization -/

namespace TrackD_ZeroCostEffectEvidencePassing

abbrev EffTag := Nat
abbrev VarId := Nat

structure HandlerFrame where
  tag  : EffTag
  impl : Int → Int

abbrev HandlerStack := List HandlerFrame
abbrev StaticEvidence := EffTag → Option (Int → Int)

inductive EffExpr where
  | lit (n : Int)
  | var (x : VarId)
  | add (e₁ e₂ : EffExpr)
  | letIn (x : VarId) (e₁ e₂ : EffExpr)
  | perform (tag : EffTag) (arg : EffExpr)
  | withHandler (tag : EffTag) (f : Int → Int) (body : EffExpr)

def envUpdate (env : VarId → Int) (x : VarId) (v : Int) : VarId → Int :=
  fun y => if y == x then v else env y

def lookupDyn : HandlerStack → EffTag → Option (Int → Int)
  | [], _ => none
  | frame :: rest, tag => if frame.tag == tag then some frame.impl else lookupDyn rest tag

def compileEvidence (stk : HandlerStack) : StaticEvidence := fun tag => lookupDyn stk tag

def updateEvidence (ev : StaticEvidence) (tag : EffTag) (f : Int → Int) : StaticEvidence :=
  fun t => if tag == t then some f else ev t

theorem compileEvidence_cons (frame : HandlerFrame) (stk : HandlerStack) :
    compileEvidence (frame :: stk) = updateEvidence (compileEvidence stk) frame.tag frame.impl := by
  funext t; simp [compileEvidence, updateEvidence, lookupDyn]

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
  | .withHandler tag f body => evalDynHandler ({ tag := tag, impl := f } :: stk) env body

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
  | .withHandler tag f body => evalStaticEvidence (updateEvidence ev tag f) env body

/-- Static evidence-passing evaluation equals dynamic handler-stack evaluation. -/
theorem evidence_passing_equivalence (stk : HandlerStack) (env : VarId → Int) (p : EffExpr) :
    evalStaticEvidence (compileEvidence stk) env p = evalDynHandler stk env p := by
  induction p generalizing stk env with
  | lit _ | var _ => rfl
  | add e₁ e₂ ih₁ ih₂ => simp only [evalStaticEvidence, evalDynHandler]; rw [ih₁ stk env, ih₂ stk env]
  | letIn x e₁ e₂ ih₁ ih₂ =>
      simp only [evalStaticEvidence, evalDynHandler]; rw [ih₁ stk env]
      cases evalDynHandler stk env e₁ with
      | none => rfl
      | some v₁ => exact ih₂ stk (envUpdate env x v₁)
  | perform tag arg ih =>
      simp only [evalStaticEvidence, evalDynHandler, compileEvidence]; rw [ih stk env]
  | withHandler tag f body ih =>
      simp only [evalStaticEvidence, evalDynHandler]
      rw [← compileEvidence_cons { tag := tag, impl := f } stk]
      exact ih ({ tag := tag, impl := f } :: stk) env

inductive PureExpr where
  | lit (n : Int)
  | var (x : VarId)
  | add (e₁ e₂ : PureExpr)
  | letIn (x : VarId) (e₁ e₂ : PureExpr)
  | directCall (f : Int → Int) (arg : PureExpr)
  | unhandledTrap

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

def monomorphize (ev : StaticEvidence) : EffExpr → PureExpr
  | .lit n => .lit n
  | .var x => .var x
  | .add e₁ e₂ => .add (monomorphize ev e₁) (monomorphize ev e₂)
  | .letIn x e₁ e₂ => .letIn x (monomorphize ev e₁) (monomorphize ev e₂)
  | .perform tag arg =>
      match ev tag with
      | some f => .directCall f (monomorphize ev arg)
      | none   => .unhandledTrap
  | .withHandler tag f body => monomorphize (updateEvidence ev tag f) body

theorem monomorphize_eq_static_evidence (ev : StaticEvidence) (env : VarId → Int) (p : EffExpr) :
    evalPure env (monomorphize ev p) = evalStaticEvidence ev env p := by
  induction p generalizing ev env with
  | lit _ | var _ => rfl
  | add e₁ e₂ ih₁ ih₂ => simp only [monomorphize, evalPure, evalStaticEvidence]; rw [ih₁ ev env, ih₂ ev env]
  | letIn x e₁ e₂ ih₁ ih₂ =>
      simp only [monomorphize, evalPure, evalStaticEvidence]; rw [ih₁ ev env]
      cases evalStaticEvidence ev env e₁ with
      | none => rfl
      | some v₁ => exact ih₂ ev (envUpdate env x v₁)
  | perform tag arg ih =>
      simp only [monomorphize, evalStaticEvidence]
      cases hEv : ev tag with
      | none => simp [evalPure]
      | some f => simp only [evalPure]; rw [ih ev env]; cases evalStaticEvidence ev env arg <;> rfl
  | withHandler tag f body ih =>
      simp only [monomorphize, evalStaticEvidence]; exact ih (updateEvidence ev tag f) env

/-- End-to-end zero-cost monomorphization equivalence with dynamic handler stacks. -/
theorem monomorphize_zero_dispatch_equivalence (stk : HandlerStack) (env : VarId → Int) (p : EffExpr) :
    evalPure env (monomorphize (compileEvidence stk) p) = evalDynHandler stk env p := by
  rw [monomorphize_eq_static_evidence, evidence_passing_equivalence]

def pureDynamicDispatchCount : PureExpr → Nat
  | .add e₁ e₂ | .letIn _ e₁ e₂ => pureDynamicDispatchCount e₁ + pureDynamicDispatchCount e₂
  | .directCall _ a => pureDynamicDispatchCount a
  | _ => 0

/-- Every monomorphized `PureExpr` performs zero dynamic handler lookups. -/
theorem monomorphize_zero_dynamic_dispatch (ev : StaticEvidence) (p : EffExpr) :
    pureDynamicDispatchCount (monomorphize ev p) = 0 := by
  induction p generalizing ev with
  | lit _ | var _ => rfl
  | add _ _ ih₁ ih₂ => simp [monomorphize, pureDynamicDispatchCount, ih₁, ih₂]
  | letIn _ _ _ ih₁ ih₂ => simp [monomorphize, pureDynamicDispatchCount, ih₁, ih₂]
  | perform tag _ ih => simp only [monomorphize]; cases ev tag <;> simp [pureDynamicDispatchCount, ih]
  | withHandler tag f _ ih => simp only [monomorphize]; exact ih (updateEvidence ev tag f)

end TrackD_ZeroCostEffectEvidencePassing

/-! ## Unified Pillar: End-to-End Four-Track Integration Theorem -/

namespace UnifiedPillar

open TrackA_VerificationLimit
open TrackB_CertifiedCompilationDDC
open TrackC_ZeroCostMemorySafetyErasure
open TrackD_ZeroCostEffectEvidencePassing

/-- Grand unified theorem simultaneously certifying Pillars I–IV. -/
theorem gift_four_tracks_unified_pillar
    {Formula Cert : Type} {Valid : Formula → Prop} {check : Formula → Cert → Bool}
    (hWall2Sound : CheckerSound Valid check) (P : Formula → Option Cert) (φ : Formula)
    (hStrictAcc : strictCompile P check φ = true)
    {Prog Out : Type} [BEq Out] [LawfulBEq Out]
    (SpecEval : Prog → Out) (B : TripleBackends Prog Out) (prog : Prog) (compiledOut : Out)
    (hOneFaithful : AtLeastOneFaithful SpecEval B prog) (hDdcAgree : ddcAgree B prog = some compiledOut)
    {Γ Γ' : StaticCtx} (memP : MemProg) (hSafeMem : SafeProg Γ memP Γ')
    (st : CheckedState) (hStateMatch : StateMatches Γ st)
    (stk : HandlerStack) (env : VarId → Int) (effP : EffExpr) :
    Valid φ ∧
    compiledOut = SpecEval prog ∧
    (evalCheckedObservable memP st = .ok (evalErased memP st.toErased) ∧
      runtimeCheckCountErased memP = 0) ∧
    (evalStaticEvidence (compileEvidence stk) env effP = evalDynHandler stk env effP ∧
      evalPure env (monomorphize (compileEvidence stk) effP) = evalDynHandler stk env effP ∧
      pureDynamicDispatchCount (monomorphize (compileEvidence stk) effP) = 0) :=
  ⟨untrusted_prover_immunity hWall2Sound P φ hStrictAcc,
   ddc_soundness SpecEval B prog compiledOut hOneFaithful hDdcAgree,
   ⟨zero_cost_erasure_equivalence hSafeMem st hStateMatch, erased_zero_runtime_checks memP⟩,
   ⟨evidence_passing_equivalence stk env effP,
    monomorphize_zero_dispatch_equivalence stk env effP,
    monomorphize_zero_dynamic_dispatch (compileEvidence stk) effP⟩⟩

end UnifiedPillar

end Gift15_FourTracksUnifiedPillar
