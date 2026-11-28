-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2) @spec(SPEC-M3) @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-! # Gift50 — FE-03 Zero-Shadowing Locality, FE-04 Boundary Firewall, & Dual-Mode Formatting -/

namespace Gift50

/-- Boolean membership test for `Nat` lists. -/
def memNat (x : Nat) : List Nat → Bool
  | [] => false
  | y :: ys => if x = y then true else memNat x ys

/-- Static zero-shadowing guard: local binders are strictly disjoint from entity fields. -/
def noFieldShadow (fields : List Nat) : List Nat → Bool
  | [] => true
  | l :: ls => (!memNat l fields) && noFieldShadow fields ls

theorem noFieldShadow_disjoint_elem (fields locals : List Nat) (x : Nat)
    (hno : noFieldShadow fields locals = true) (hx : memNat x locals = true) :
    memNat x fields = false := by
  induction locals with
  | nil => cases hx
  | cons hd tl ih =>
    dsimp [noFieldShadow] at hno
    dsimp [memNat] at hx
    by_cases hxeq : x = hd
    · subst hxeq
      cases hm : memNat x fields
      · rfl
      · rw [hm] at hno; cases hno
    · simp only [hxeq, ↓reduceIte] at hx
      cases hm : memNat hd fields <;> rw [hm] at hno <;> simp at hno
      exact ih hno hx

/-- **FE-03 Zero-Shadowing Unique Resolution**: no identifier matches both a local and a field. -/
theorem fe03_zero_shadowing_disjoint (fields locals : List Nat) (x : Nat)
    (hno : noFieldShadow fields locals = true) :
    ¬ (memNat x locals = true ∧ memNat x fields = true) := by
  intro hboth
  have hf := noFieldShadow_disjoint_elem fields locals x hno hboth.1
  rw [hf] at hboth
  cases hboth.2

inductive MutTarget where
  | ownEntityField | externalParam | pureRuleLocal
  deriving DecidableEq, Repr

def legalMutation (inEntity : Bool) (tgt : MutTarget) : Bool :=
  inEntity && match tgt with
  | .ownEntityField => true
  | .externalParam | .pureRuleLocal => false

/-- **FE-03 Pure Value Locality**: mutation is legal iff inside an entity targeting its own field. -/
theorem fe03_only_own_field_in_entity_mutable (inEntity : Bool) (tgt : MutTarget) :
    legalMutation inEntity tgt = true ↔ (inEntity = true ∧ tgt = .ownEntityField) := by
  cases inEntity <;> cases tgt <;> simp [legalMutation]

structure FnUnit where
  fnId : Nat
  isBoundaryOrExported : Bool
  explicitSig : Option Nat
  inferredBodyTy : Nat
  deriving DecidableEq, Repr

def fe04BoundaryCheck (u : FnUnit) : Bool :=
  if u.isBoundaryOrExported then
    match u.explicitSig with
    | some sig => sig == u.inferredBodyTy
    | none     => false
  else true

def publicContractView (u : FnUnit) : Option Nat :=
  if u.isBoundaryOrExported then u.explicitSig else some u.inferredBodyTy

/-- **FE-04 Boundary Contract Firewall**: changing an exported body never alters its public contract view. -/
theorem fe04_boundary_firewall_isolates_error_radius (id sig bodyTy₁ bodyTy₂ : Nat) :
    publicContractView ⟨id, true, some sig, bodyTy₁⟩ =
      publicContractView ⟨id, true, some sig, bodyTy₂⟩ := rfl

inductive CstStmt where
  | assign (lhs rhs : String)
  | expr   (body : String)
  | law    (kw body : String)
  deriving DecidableEq, Repr

structure DualBlockCST where
  isBracePrimary : Bool
  stmts : List CstStmt
  deriving DecidableEq, Repr

def lowerBlockToCoreIR (cst : DualBlockCST) : List CstStmt := cst.stmts
def formatCanonicalBrace (cst : DualBlockCST) : DualBlockCST := { isBracePrimary := true, stmts := cst.stmts }
def formatCompatIndent (cst : DualBlockCST) : DualBlockCST := { isBracePrimary := false, stmts := cst.stmts }

/-- **Dual-Mode Formatting Preservation**: canonical brace and indent formatting preserve Core IR. -/
theorem fmt_dual_mode_preserves_core_ir (cst : DualBlockCST) :
    lowerBlockToCoreIR (formatCanonicalBrace cst) = lowerBlockToCoreIR cst ∧
    lowerBlockToCoreIR (formatCompatIndent cst) = lowerBlockToCoreIR cst :=
  ⟨rfl, rfl⟩

end Gift50
