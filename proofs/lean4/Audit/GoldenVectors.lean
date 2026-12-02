-- SPDX-License-Identifier: Apache-2.0
import Gift.Core.SharedKernelIr
import Gift.Semantics.Gift23_GiftVmBytecodeIsaAndFuel
import Gift.Wall2.Gift02_Wall2Gfc1Kernel
import Gift.Wall2.Gift54_Wall2Rust0AndEvidenceLattice
import Gift.V1

set_option autoImplicit false

/-!
# Lean 4 ↔ Rust Mechanized Golden Test Vector Bridge (`Audit.GoldenVectors`)

Resides in `proofs/lean4/Audit/` (outside the `Gift/` leaf library) so core
proof module cardinality and static import gates remain undisturbed.

Defines canonical deterministic golden test vectors aligned 1:1 with:
- `Gift23` (`gift-vm` register ISA, weighted fuel exhaustion, PC bounds,
  division/modulo-by-zero traps, signed remainder boundaries, fuel-before-trap precedence),
- `Gift.Core.SharedKernelIr` (exact bounded `i128` overflow boundaries,
  signed truncated division/remainder, division/modulo by zero),
- `GiftWall2Gfc1` (`Gift02` Wall 2 GFC1 valid and invalid deduction steps), and
- `Gift54_Wall2Rust0AndEvidenceLattice` (`Gift54` 4-tier `EvidenceLevel` lattice
  `Draft ⊑ Guarded ⊑ Dst ⊑ Proven` monotonicity and anti-proof-laundering gates),

together with a pure JSON serializer `renderGoldenVectorsJson : String` whose
output matches `tests/conformance/lean_rust_golden_vectors.json` field-for-field.

Zero `sorry`, zero custom `axiom`, zero `unsafe`, zero `partial`.
-/

namespace Gift.Audit.GoldenVectors

open Gift.Core.SharedKernelIr
open GiftWall2Gfc1

/-- Source Lean module tag for a golden test vector. -/
inductive LeanModuleTag where
  | gift23
  | sharedKernelIr
  | gift02
  | gift54
  deriving DecidableEq, Repr

def LeanModuleTag.asString : LeanModuleTag → String
  | .gift23 => "Gift23"
  | .sharedKernelIr => "SharedKernelIr"
  | .gift02 => "Gift02"
  | .gift54 => "Gift54"

/-- Expected terminal outcome tag shared between Lean and Rust `gift-vm`. -/
inductive ExpectedOutcome where
  | halted
  | outOfFuel
  | arithmeticOverflow
  | divisionByZero
  | pcOutOfBounds
  | wall2StepValid
  | wall2StepInvalid
  | evidenceAccepted
  | evidenceRejected
  deriving DecidableEq, Repr

def ExpectedOutcome.asString : ExpectedOutcome → String
  | .halted => "Halted"
  | .outOfFuel => "OutOfFuel"
  | .arithmeticOverflow => "ArithmeticOverflow"
  | .divisionByZero => "DivisionByZero"
  | .pcOutOfBounds => "PcOutOfBounds"
  | .wall2StepValid => "Wall2StepValid"
  | .wall2StepInvalid => "Wall2StepInvalid"
  | .evidenceAccepted => "EvidenceAccepted"
  | .evidenceRejected => "EvidenceRejected"

/-- Canonical VM bytecode instruction mirrored with `crates/gift-vm/src/lib.rs`. -/
inductive GoldenInstr where
  | loadImm (dst : Nat) (val : Int)
  | mov (dst src : Nat)
  | add (dst r1 r2 : Nat)
  | sub (dst r1 r2 : Nat)
  | mul (dst r1 r2 : Nat)
  | div (dst r1 r2 : Nat)
  | mod (dst r1 r2 : Nat)
  | cmpLt (dst r1 r2 : Nat)
  | cmpEq (dst r1 r2 : Nat)
  | jmp (target : Nat)
  | brZero (reg target : Nat)
  | ret (reg : Nat)
  deriving DecidableEq, Repr

/-- Weighted fuel cost matching `Gift23.fuelCost` and `gift_vm::fuel_cost`. -/
def goldenFuelCost : GoldenInstr → Nat
  | .loadImm _ _ => 1
  | .mov _ _ => 1
  | .add _ _ _ => 1
  | .sub _ _ _ => 1
  | .mul _ _ _ => 2
  | .div _ _ _ => 4
  | .mod _ _ _ => 4
  | .cmpLt _ _ _ => 1
  | .cmpEq _ _ _ => 1
  | .jmp _ => 1
  | .brZero _ _ => 1
  | .ret _ => 1

/-- Structured Wall 2 GFC1 step payload for `Gift02` golden vectors. -/
structure Wall2StepPayload where
  rule : String
  envLen : Nat
  parentIdx : Nat
  lhs : Int
  rhs : Int
  tag1 : Nat
  tag2 : Nat
  expectedValid : Bool
  deriving DecidableEq, Repr

/-- Structured 4-tier Evidence Lattice payload for `Gift54` golden vectors. -/
structure EvidenceStepPayload where
  rule : String
  caller : String
  callee : String
  required : String
  expectedEffective : String
  expectedAccepted : Bool
  deriving DecidableEq, Repr

/-- Canonical Lean ↔ Rust golden test vector record. -/
structure GoldenVector where
  vectorId : String
  leanModule : LeanModuleTag
  description : String
  initFuel : Nat
  program : List GoldenInstr
  wall2Step : Option Wall2StepPayload
  evidenceStep : Option EvidenceStepPayload
  expectedOutcome : ExpectedOutcome
  expectedValue : Option Int
  expectedSteps : Nat
  deriving DecidableEq, Repr

/-! ## Concrete Machine-Checked Witnesses Against `SharedKernelIr`, `Gift02`, `Gift54` & `Gift23` -/

/-- Exact `i128` boundary arithmetic witnesses from `Gift.Core.SharedKernelIr`. -/
theorem gv07_shared_kernel_overflow :
    checkedAdd128 i128Max 1 = .arithmeticOverflow :=
  checkedAdd128_max_plus_one_overflows

theorem gv08_shared_kernel_overflow :
    checkedSub128 i128Min 1 = .arithmeticOverflow :=
  checkedSub128_min_minus_one_overflows

theorem gv09_shared_kernel_overflow :
    checkedMul128 i128Min (-1) = .arithmeticOverflow :=
  checkedMul128_min_neg_one_overflows

theorem gv10_shared_kernel_upper_identity :
    checkedAdd128 i128Max 0 = .ok i128Max := by
  decide

theorem gv11_shared_kernel_full_range_cancel :
    checkedAdd128 i128Min i128Max = .ok (-1) := by
  decide

/-- Exact Wall 2 GFC1 deduction step witnesses from `Gift02_Wall2Gfc1Kernel`. -/
def gv17Env : List Formula := [.le (.intLit 5) (.intLit 2)]
def gv17Step : Step := { rule := .farkasBot 0, conclusion := .bot }

theorem gv17_wall2_farkasBot_valid :
    verifyStep gv17Env gv17Step = true := by
  decide

def gv18Env : List Formula := [.le (.intLit 2) (.intLit 5)]
def gv18Step : Step := { rule := .farkasBot 0, conclusion := .bot }

theorem gv18_wall2_farkasBot_invalid :
    verifyStep gv18Env gv18Step = false := by
  decide

def gv19Step : Step :=
  { rule := .adtDisjoint 0 1 (.intLit 1) (.intLit 1)
    conclusion := .neq (.ctor 0 (.intLit 1)) (.ctor 1 (.intLit 1)) }

theorem gv19_wall2_adtDisjoint_valid :
    verifyStep [] gv19Step = true := by
  decide

def gv20Env : List Formula := [.top]
def gv20Step : Step := { rule := .assume 1, conclusion := .top }

theorem gv20_wall2_assume_oob_invalid :
    verifyStep gv20Env gv20Step = false := by
  decide

/-- Straight-line `Gift23` expression witness matching `GV-01`: `(42 + 58) - 30 = 70`. -/
def gv01Expr : Gift23.ArithExpr :=
  .sub (.add (.lit 42) (.lit 58)) (.lit 30)

theorem gv01_gift23_eval : Gift23.evalExpr gv01Expr = 70 := by
  decide

theorem gv01_gift23_wcf : Gift23.wcfUpper gv01Expr = 5 := by
  decide

/-- Straight-line `Gift23` expression witness matching `GV-02`: `(-7) * 9 = -63`. -/
def gv02Expr : Gift23.ArithExpr :=
  .mul (.lit (-7)) (.lit 9)

theorem gv02_gift23_eval : Gift23.evalExpr gv02Expr = -63 := by
  decide

theorem gv02_gift23_wcf : Gift23.wcfUpper gv02Expr = 4 := by
  decide

/-- Strict 4-tier `EvidenceLevel` lattice order witness: `Draft ⊑ Guarded ⊑ Dst ⊑ Proven`. -/
theorem gv_evidence_lattice_order :
    Gift54_Wall2Rust0AndEvidenceLattice.evRank .draft <
      Gift54_Wall2Rust0AndEvidenceLattice.evRank .guarded ∧
    Gift54_Wall2Rust0AndEvidenceLattice.evRank .guarded <
      Gift54_Wall2Rust0AndEvidenceLattice.evRank .dst ∧
    Gift54_Wall2Rust0AndEvidenceLattice.evRank .dst <
      Gift54_Wall2Rust0AndEvidenceLattice.evRank .proven := by
  decide

/-- Anti-proof-laundering witness (`GV-21`): `Proven ⊓ Draft = Draft`. -/
theorem gv21_evidence_anti_laundering :
    Gift54_Wall2Rust0AndEvidenceLattice.evMeet .proven .draft = .draft :=
  Gift54_Wall2Rust0AndEvidenceLattice.decide_hole_blocks_proven_laundering .proven

/-- Monotonicity acceptance witness (`GV-22`): `Proven ⊓ Dst = Dst` and `Guarded ⊑ Dst`. -/
theorem gv22_evidence_proven_dst_meets_guarded :
    Gift54_Wall2Rust0AndEvidenceLattice.evMeet .proven .dst = .dst ∧
    Gift54_Wall2Rust0AndEvidenceLattice.evRank .guarded ≤
      Gift54_Wall2Rust0AndEvidenceLattice.evRank .dst := by
  decide

/-- Anti-escalation witness (`GV-23`): `Guarded ⊓ Dst = Guarded` and `¬ (Dst ⊑ Guarded)`. -/
theorem gv23_evidence_guarded_dst_rejects_dst :
    Gift54_Wall2Rust0AndEvidenceLattice.evMeet .guarded .dst = .guarded ∧
    ¬ (Gift54_Wall2Rust0AndEvidenceLattice.evRank .dst ≤
      Gift54_Wall2Rust0AndEvidenceLattice.evRank .guarded) := by
  decide

/-- Top-element identity witness (`GV-24`): `Proven ⊓ Proven = Proven`. -/
theorem gv24_evidence_proven_identity :
    Gift54_Wall2Rust0AndEvidenceLattice.evMeet .proven .proven = .proven :=
  Gift54_Wall2Rust0AndEvidenceLattice.evMeet_proven_identity .proven

/-- Weighted fuel and boundary arithmetic witnesses for `Gift23` `Div`/`Mod` (`GV-25`..`GV-30`). -/
theorem gv25_div_fuel_cost : goldenFuelCost (.div 2 0 1) = 4 := rfl

theorem gv26_mod_fuel_cost : goldenFuelCost (.mod 2 0 1) = 4 := rfl

theorem gv27_i128_min_mod_neg_one_overflow_boundary :
    ¬ inI128Range (-i128Min) := by
  unfold inI128Range i128Min i128Max
  omega

theorem gv28_div_fuel_precedence_boundary :
    goldenFuelCost (.loadImm 0 42) + goldenFuelCost (.loadImm 1 0) +
      goldenFuelCost (.div 2 0 1) = 6 := rfl

theorem gv29_trunc_rem_pos_neg :
    Int.tdiv 17 (-5) = -3 ∧ 17 - (-5) * Int.tdiv 17 (-5) = 2 := by
  decide

theorem gv30_mod_fuel_precedence_boundary :
    goldenFuelCost (.loadImm 0 42) + goldenFuelCost (.loadImm 1 0) +
      goldenFuelCost (.mod 2 0 1) = 6 := rfl

/-! ## Canonical 30-Vector Golden Suite -/

def goldenVectors : List GoldenVector :=
  [ { vectorId := "GV-01"
      leanModule := .gift23
      description := "Normal signed addition and subtraction: (42 + 58) - 30 = 70"
      initFuel := 6
      program :=
        [ .loadImm 0 42
        , .loadImm 1 58
        , .add 2 0 1
        , .loadImm 3 30
        , .sub 4 2 3
        , .ret 4 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some 70
      expectedSteps := 6 }
  , { vectorId := "GV-02"
      leanModule := .gift23
      description := "Normal signed multiplication and register move: (-7) * 9 = -63"
      initFuel := 6
      program :=
        [ .loadImm 0 (-7)
        , .loadImm 1 9
        , .mul 2 0 1
        , .mov 3 2
        , .ret 3 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some (-63)
      expectedSteps := 5 }
  , { vectorId := "GV-03"
      leanModule := .gift23
      description := "Weighted fuel exhaustion immediately before Mul (cost 2, fuel remaining 1)"
      initFuel := 3
      program :=
        [ .loadImm 0 6
        , .loadImm 1 7
        , .mul 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .outOfFuel
      expectedValue := none
      expectedSteps := 2 }
  , { vectorId := "GV-04"
      leanModule := .gift23
      description := "Infinite jump loop halts deterministically with OutOfFuel at exact budget 5"
      initFuel := 5
      program := [.jmp 0]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .outOfFuel
      expectedValue := none
      expectedSteps := 5 }
  , { vectorId := "GV-05"
      leanModule := .gift23
      description := "Bounded BrZero/Jmp loop summing 1..=4 = 10"
      initFuel := 30
      program :=
        [ .loadImm 0 4
        , .loadImm 1 0
        , .loadImm 2 1
        , .brZero 0 7
        , .add 1 1 0
        , .sub 0 0 2
        , .jmp 3
        , .ret 1 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some 10
      expectedSteps := 21 }
  , { vectorId := "GV-06"
      leanModule := .gift23
      description := "Falling off program end without Ret traps with PcOutOfBounds"
      initFuel := 10
      program := [.loadImm 0 99]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .pcOutOfBounds
      expectedValue := none
      expectedSteps := 1 }
  , { vectorId := "GV-07"
      leanModule := .sharedKernelIr
      description := "Bounded i128::MAX + 1 traps with ArithmeticOverflow"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Max
        , .loadImm 1 1
        , .add 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .arithmeticOverflow
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-08"
      leanModule := .sharedKernelIr
      description := "Bounded i128::MIN - 1 traps with ArithmeticOverflow"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Min
        , .loadImm 1 1
        , .sub 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .arithmeticOverflow
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-09"
      leanModule := .sharedKernelIr
      description := "Bounded i128::MIN * (-1) traps with ArithmeticOverflow"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Min
        , .loadImm 1 (-1)
        , .mul 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .arithmeticOverflow
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-10"
      leanModule := .sharedKernelIr
      description := "Upper boundary identity i128::MAX + 0 = i128::MAX"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Max
        , .loadImm 1 0
        , .add 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some i128Max
      expectedSteps := 4 }
  , { vectorId := "GV-11"
      leanModule := .sharedKernelIr
      description := "Full-range cancellation i128::MIN + i128::MAX = -1"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Min
        , .loadImm 1 i128Max
        , .add 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some (-1)
      expectedSteps := 4 }
  , { vectorId := "GV-12"
      leanModule := .sharedKernelIr
      description := "Signed truncated division (-17) / 5 = -3 under tight Div fuel cost 4"
      initFuel := 7
      program :=
        [ .loadImm 0 (-17)
        , .loadImm 1 5
        , .div 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some (-3)
      expectedSteps := 4 }
  , { vectorId := "GV-13"
      leanModule := .sharedKernelIr
      description := "Signed truncated remainder (-17) % 5 = -2 under tight Mod fuel cost 4"
      initFuel := 7
      program :=
        [ .loadImm 0 (-17)
        , .loadImm 1 5
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some (-2)
      expectedSteps := 4 }
  , { vectorId := "GV-14"
      leanModule := .sharedKernelIr
      description := "Division by zero 42 / 0 traps with DivisionByZero"
      initFuel := 10
      program :=
        [ .loadImm 0 42
        , .loadImm 1 0
        , .div 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .divisionByZero
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-15"
      leanModule := .sharedKernelIr
      description := "Division overflow i128::MIN / (-1) traps with ArithmeticOverflow"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Min
        , .loadImm 1 (-1)
        , .div 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .arithmeticOverflow
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-16"
      leanModule := .sharedKernelIr
      description := "Modulo by zero 42 % 0 traps with DivisionByZero"
      initFuel := 10
      program :=
        [ .loadImm 0 42
        , .loadImm 1 0
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .divisionByZero
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-17"
      leanModule := .gift02
      description := "Wall 2 GFC1 valid farkasBot step: 5 <= 2 derives bot"
      initFuel := 10
      program :=
        [ .loadImm 0 5
        , .loadImm 1 2
        , .cmpLt 2 1 0
        , .ret 2 ]
      wall2Step := some
        { rule := "farkasBot"
          envLen := 1
          parentIdx := 0
          lhs := 5
          rhs := 2
          tag1 := 0
          tag2 := 0
          expectedValid := true }
      evidenceStep := none
      expectedOutcome := .wall2StepValid
      expectedValue := some 1
      expectedSteps := 4 }
  , { vectorId := "GV-18"
      leanModule := .gift02
      description := "Wall 2 GFC1 invalid farkasBot step: 2 <= 5 cannot derive bot"
      initFuel := 10
      program :=
        [ .loadImm 0 2
        , .loadImm 1 5
        , .cmpLt 2 1 0
        , .ret 2 ]
      wall2Step := some
        { rule := "farkasBot"
          envLen := 1
          parentIdx := 0
          lhs := 2
          rhs := 5
          tag1 := 0
          tag2 := 0
          expectedValid := false }
      evidenceStep := none
      expectedOutcome := .wall2StepInvalid
      expectedValue := some 0
      expectedSteps := 4 }
  , { vectorId := "GV-19"
      leanModule := .gift02
      description := "Wall 2 GFC1 valid adtDisjoint step: constructor tags 0 and 1 are distinct"
      initFuel := 10
      program :=
        [ .loadImm 0 0
        , .loadImm 1 1
        , .cmpEq 2 0 1
        , .loadImm 3 1
        , .sub 4 3 2
        , .ret 4 ]
      wall2Step := some
        { rule := "adtDisjoint"
          envLen := 0
          parentIdx := 0
          lhs := 0
          rhs := 0
          tag1 := 0
          tag2 := 1
          expectedValid := true }
      evidenceStep := none
      expectedOutcome := .wall2StepValid
      expectedValue := some 1
      expectedSteps := 6 }
  , { vectorId := "GV-20"
      leanModule := .gift02
      description := "Wall 2 GFC1 invalid assume step: out-of-bounds parent index 1 with env_len 1"
      initFuel := 10
      program :=
        [ .loadImm 0 1
        , .loadImm 1 1
        , .cmpLt 2 0 1
        , .ret 2 ]
      wall2Step := some
        { rule := "assume"
          envLen := 1
          parentIdx := 1
          lhs := 0
          rhs := 0
          tag1 := 0
          tag2 := 0
          expectedValid := false }
      evidenceStep := none
      expectedOutcome := .wall2StepInvalid
      expectedValue := some 0
      expectedSteps := 4 }
  , { vectorId := "GV-21"
      leanModule := .gift54
      description := "EvidenceLevel anti-laundering: Proven caller with Draft callee degrades to Draft and fails Proven gate"
      initFuel := 16
      program :=
        [ .loadImm 0 3
        , .loadImm 1 0
        , .loadImm 2 3
        , .cmpLt 3 0 1
        , .brZero 3 7
        , .mov 4 0
        , .jmp 8
        , .mov 4 1
        , .cmpLt 5 4 2
        , .loadImm 6 1
        , .sub 7 6 5
        , .ret 7 ]
      wall2Step := none
      evidenceStep := some
        { rule := "antiLaundering"
          caller := "Proven"
          callee := "Draft"
          required := "Proven"
          expectedEffective := "Draft"
          expectedAccepted := false }
      expectedOutcome := .evidenceRejected
      expectedValue := some 0
      expectedSteps := 10 }
  , { vectorId := "GV-22"
      leanModule := .gift54
      description := "EvidenceLevel monotonicity: Proven caller with Dst callee yields Dst and satisfies Guarded gate"
      initFuel := 16
      program :=
        [ .loadImm 0 3
        , .loadImm 1 2
        , .loadImm 2 1
        , .cmpLt 3 0 1
        , .brZero 3 7
        , .mov 4 0
        , .jmp 8
        , .mov 4 1
        , .cmpLt 5 4 2
        , .loadImm 6 1
        , .sub 7 6 5
        , .ret 7 ]
      wall2Step := none
      evidenceStep := some
        { rule := "meetMonotone"
          caller := "Proven"
          callee := "Dst"
          required := "Guarded"
          expectedEffective := "Dst"
          expectedAccepted := true }
      expectedOutcome := .evidenceAccepted
      expectedValue := some 1
      expectedSteps := 10 }
  , { vectorId := "GV-23"
      leanModule := .gift54
      description := "EvidenceLevel anti-escalation: Guarded caller with Dst callee stays Guarded and fails Dst gate"
      initFuel := 16
      program :=
        [ .loadImm 0 1
        , .loadImm 1 2
        , .loadImm 2 2
        , .cmpLt 3 0 1
        , .brZero 3 7
        , .mov 4 0
        , .jmp 8
        , .mov 4 1
        , .cmpLt 5 4 2
        , .loadImm 6 1
        , .sub 7 6 5
        , .ret 7 ]
      wall2Step := none
      evidenceStep := some
        { rule := "antiEscalation"
          caller := "Guarded"
          callee := "Dst"
          required := "Dst"
          expectedEffective := "Guarded"
          expectedAccepted := false }
      expectedOutcome := .evidenceRejected
      expectedValue := some 0
      expectedSteps := 11 }
  , { vectorId := "GV-24"
      leanModule := .gift54
      description := "EvidenceLevel top identity: Proven caller with Proven callee preserves Proven and passes strict Proven gate"
      initFuel := 16
      program :=
        [ .loadImm 0 3
        , .loadImm 1 3
        , .loadImm 2 3
        , .cmpLt 3 0 1
        , .brZero 3 7
        , .mov 4 0
        , .jmp 8
        , .mov 4 1
        , .cmpLt 5 4 2
        , .loadImm 6 1
        , .sub 7 6 5
        , .ret 7 ]
      wall2Step := none
      evidenceStep := some
        { rule := "topIdentity"
          caller := "Proven"
          callee := "Proven"
          required := "Proven"
          expectedEffective := "Proven"
          expectedAccepted := true }
      expectedOutcome := .evidenceAccepted
      expectedValue := some 1
      expectedSteps := 10 }
  , { vectorId := "GV-25"
      leanModule := .gift23
      description := "Gift23 division-by-zero boundary: 0 / 0 traps with DivisionByZero"
      initFuel := 10
      program :=
        [ .loadImm 0 0
        , .loadImm 1 0
        , .div 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .divisionByZero
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-26"
      leanModule := .gift23
      description := "Gift23 modulo-by-zero boundary: 0 % 0 traps with DivisionByZero"
      initFuel := 10
      program :=
        [ .loadImm 0 0
        , .loadImm 1 0
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .divisionByZero
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-27"
      leanModule := .gift23
      description := "Gift23 modulo overflow boundary: i128::MIN % (-1) traps with ArithmeticOverflow"
      initFuel := 10
      program :=
        [ .loadImm 0 i128Min
        , .loadImm 1 (-1)
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .arithmeticOverflow
      expectedValue := none
      expectedSteps := 3 }
  , { vectorId := "GV-28"
      leanModule := .gift23
      description := "Gift23 fuel-before-trap precedence on Div by zero (cost 4, fuel remaining 3)"
      initFuel := 5
      program :=
        [ .loadImm 0 42
        , .loadImm 1 0
        , .div 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .outOfFuel
      expectedValue := none
      expectedSteps := 2 }
  , { vectorId := "GV-29"
      leanModule := .gift23
      description := "Gift23 signed truncated remainder with negative divisor: 17 % (-5) = 2 under exact Mod fuel 7"
      initFuel := 7
      program :=
        [ .loadImm 0 17
        , .loadImm 1 (-5)
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .halted
      expectedValue := some 2
      expectedSteps := 4 }
  , { vectorId := "GV-30"
      leanModule := .gift23
      description := "Gift23 fuel-before-trap precedence on Mod by zero (cost 4, fuel remaining 3)"
      initFuel := 5
      program :=
        [ .loadImm 0 42
        , .loadImm 1 0
        , .mod 2 0 1
        , .ret 2 ]
      wall2Step := none
      evidenceStep := none
      expectedOutcome := .outOfFuel
      expectedValue := none
      expectedSteps := 2 } ]

theorem goldenVectors_count : goldenVectors.length = 30 := by
  decide

/-! ## Deterministic JSON Serializer (`renderGoldenVectorsJson`) -/

private def jsonStr (s : String) : String :=
  "\"" ++ s ++ "\""

private def jsonOptIntStr : Option Int → String
  | none => "null"
  | some n => jsonStr (toString n)

private def renderInstrJson : GoldenInstr → String
  | .loadImm dst val =>
      s!"\{\"op\":\"LoadImm\",\"dst\":{dst},\"val\":{jsonStr (toString val)}}"
  | .mov dst src =>
      s!"\{\"op\":\"Mov\",\"dst\":{dst},\"src\":{src}}"
  | .add dst r1 r2 =>
      s!"\{\"op\":\"Add\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .sub dst r1 r2 =>
      s!"\{\"op\":\"Sub\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .mul dst r1 r2 =>
      s!"\{\"op\":\"Mul\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .div dst r1 r2 =>
      s!"\{\"op\":\"Div\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .mod dst r1 r2 =>
      s!"\{\"op\":\"Mod\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .cmpLt dst r1 r2 =>
      s!"\{\"op\":\"CmpLt\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .cmpEq dst r1 r2 =>
      s!"\{\"op\":\"CmpEq\",\"dst\":{dst},\"r1\":{r1},\"r2\":{r2}}"
  | .jmp target =>
      s!"\{\"op\":\"Jmp\",\"target\":{target}}"
  | .brZero reg target =>
      s!"\{\"op\":\"BrZero\",\"reg\":{reg},\"target\":{target}}"
  | .ret reg =>
      s!"\{\"op\":\"Ret\",\"reg\":{reg}}"

private def renderWall2StepJson : Option Wall2StepPayload → String
  | none => "null"
  | some w =>
      s!"\{\"rule\":{jsonStr w.rule},\"env_len\":{w.envLen},\"parent_idx\":{w.parentIdx},\"lhs\":{jsonStr (toString w.lhs)},\"rhs\":{jsonStr (toString w.rhs)},\"tag1\":{w.tag1},\"tag2\":{w.tag2},\"expected_valid\":{w.expectedValid}}"

private def renderEvidenceStepJson : Option EvidenceStepPayload → String
  | none => "null"
  | some e =>
      s!"\{\"rule\":{jsonStr e.rule},\"caller\":{jsonStr e.caller},\"callee\":{jsonStr e.callee},\"required\":{jsonStr e.required},\"expected_effective\":{jsonStr e.expectedEffective},\"expected_accepted\":{e.expectedAccepted}}"

private def renderVectorJson (v : GoldenVector) : String :=
  let progItems := String.intercalate "," (v.program.map renderInstrJson)
  s!"\{\"vector_id\":{jsonStr v.vectorId},\"lean_module\":{jsonStr v.leanModule.asString},\"description\":{jsonStr v.description},\"init_fuel\":{v.initFuel},\"program\":[{progItems}],\"wall2_step\":{renderWall2StepJson v.wall2Step},\"evidence_step\":{renderEvidenceStepJson v.evidenceStep},\"expected_outcome\":{jsonStr v.expectedOutcome.asString},\"expected_value\":{jsonOptIntStr v.expectedValue},\"expected_steps\":{v.expectedSteps}}"

/-- Renders the complete deterministic Lean ↔ Rust golden vector suite as JSON. -/
def renderGoldenVectorsJson : String :=
  let body := String.intercalate ",\n" (goldenVectors.map renderVectorJson)
  s!"\{\"schema_version\":\"gift-lean-rust-golden-v1\",\"lean_source\":\"proofs/lean4/Audit/GoldenVectors.lean\",\"vector_count\":{goldenVectors.length},\"vectors\":[\n{body}\n]}"

/-! ## Clean Spec v1.0 Golden Vectors (GV-31..GV-38) -/

theorem gv31_lexicon_21_partition :
    Gift.V1.Grammar21Word.allKeywords21.length = 21 ∧
    Gift.V1.Grammar21Word.classifyIdent ['_', '_', 'x'] = .doubleUnderscoreError :=
  ⟨Gift.V1.Grammar21Word.lexicon_total_is_21,
   Gift.V1.Grammar21Word.double_underscore_always_rejected ['x'] (by decide)⟩

theorem gv32_usd_eur_nominal_isolation :
    Gift.V1.LambdaGuaCore.UnitTag.addCompatible
      Gift.V1.LambdaGuaCore.usdTag Gift.V1.LambdaGuaCore.eurTag = false :=
  Gift.V1.LambdaGuaCore.usd_eur_isolated

theorem gv33_atomic_drop_neg1_terminal :
    Gift.V1.MemoryPerceus.atomicDrop ⟨-1, 0, -100, by decide⟩ = .freeWithAcq :=
  Gift.V1.MemoryPerceus.atomicDrop_neg1_is_terminal_free ⟨-1, 0, -100, by decide⟩ rfl

theorem gv34_gfc3_section2_lit_zero_preserved :
    let c : Gift.V1.UpqSpineAndWire.Section2Clause := ⟨0x01, [0, 3]⟩
    Gift.V1.UpqSpineAndWire.decodeClauseFlat (Gift.V1.UpqSpineAndWire.encodeClauseFlat c) = some (c, []) :=
  Gift.V1.UpqSpineAndWire.section2_preserves_lit_zero

theorem gv35_vwt_rejects_has_linear :
    ((0x0010 : UInt16) ||| 0xFF00) = Gift.V1.UpqSpineAndWire.vwtRejectMask :=
  Gift.V1.UpqSpineAndWire.vwt_reject_mask_covers_linear_and_reserved.1

theorem gv36_wall2_verdict_mux_rejects_missing_bit0 :
    Gift.V1.Wall2AndCT.verdictMuxAccept ⟨0x0002, 0x0000, 0x0002, 0x0000⟩ = false := by decide

theorem gv37_wall2_no_evidence_laundering :
    Gift.V1.Wall2AndCT.aggregateVerdict [.proven, .dst, .proven] ≠ .proven :=
  Gift.V1.Wall2AndCT.no_evidence_laundering [.proven, .dst, .proven] (Or.inl (by decide))

theorem gv38_star11_tcb_isolation :
    ¬ Gift.V1.ToolchainCapsAndDDC.WsReach .binGiftc .tcbCore ∧
    ¬ Gift.V1.ToolchainCapsAndDDC.WsReach .binGiftOps .tcbCore :=
  Gift.V1.ToolchainCapsAndDDC.giftc_and_giftops_cannot_depend_on_tcb_core


/-- Clean Spec v1.0 Golden Vector descriptor exported to Rust conformance suites. -/
structure V1GoldenVector where
  vectorId    : String
  v1Module    : String
  theoremName : String
  description : String
  expectedOk  : Bool
  deriving DecidableEq, Repr

def v1GoldenVectors : List V1GoldenVector :=
  [ ⟨"GV-31", "Gift.V1.Grammar21WordLL1", "gv31_lexicon_21_partition",
      "21-word lexicon partition and __* double-underscore rejection", true⟩
  , ⟨"GV-32", "Gift.V1.LambdaGuaPurifiedCore", "gv32_usd_eur_nominal_isolation",
      "Nominal currency isolation (USD vs EUR incompatible)", true⟩
  , ⟨"GV-33", "Gift.V1.MemoryPerceusAndForkJoin", "gv33_atomic_drop_neg1_terminal",
      "AtomicShared rc_word = -1 terminal free with Acquire fence", true⟩
  , ⟨"GV-34", "Gift.V1.UpqSpineAndWireABI", "gv34_gfc3_section2_lit_zero_preserved",
      "GFC3-v1 Raw Section 2 length-prefixed encoding preserves lit == 0", true⟩
  , ⟨"GV-35", "Gift.V1.UpqSpineAndWireABI", "gv35_vwt_rejects_has_linear",
      "VWT_v1 cross-ABI reject mask 0xFF10 covers HAS_LINEAR + reserved bits", true⟩
  , ⟨"GV-36", "Gift.V1.Wall2TCBAndCTSignal", "gv36_wall2_verdict_mux_rejects_missing_bit0",
      "Wall 2 VerdictMux rejects missing mandatory Bit 0 (gift-tcb-core)", true⟩
  , ⟨"GV-37", "Gift.V1.Wall2TCBAndCTSignal", "gv37_wall2_no_evidence_laundering",
      "3-level EvidenceLevel infimum prevents Dst/Trust laundering into Proven", true⟩
  , ⟨"GV-38", "Gift.V1.ToolchainCapsAndDDC", "gv38_star11_tcb_isolation",
      "Dual-Wall DAG isolates gift-tcb-core from giftc and gift-ops", true⟩ ]

theorem v1GoldenVectors_count : v1GoldenVectors.length = 8 := by decide

theorem total_golden_vectors_count : goldenVectors.length + v1GoldenVectors.length = 38 := by decide

private def renderV1VectorJson (v : V1GoldenVector) : String :=
  s!"\{\"vector_id\":{jsonStr v.vectorId},\"v1_module\":{jsonStr v.v1Module},\"theorem\":{jsonStr v.theoremName},\"description\":{jsonStr v.description},\"expected_ok\":{v.expectedOk}}"

/-- Renders Clean Spec v1.0 Golden Vectors (GV-31..GV-38) as deterministic JSON. -/
def renderV1GoldenVectorsJson : String :=
  let body := String.intercalate ",\n" (v1GoldenVectors.map renderV1VectorJson)
  s!"\{\"schema_version\":\"gift-clean-spec-v1-golden-v1\",\"lean_source\":\"proofs/lean4/Audit/GoldenVectors.lean\",\"vector_count\":{v1GoldenVectors.length},\"vectors\":[\n{body}\n]}"

end Gift.Audit.GoldenVectors
