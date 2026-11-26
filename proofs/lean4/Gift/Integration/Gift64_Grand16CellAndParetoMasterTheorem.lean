-- @spec(SPEC-M8)
-- @discipline Formal-Methods/Whole-Stack
-- @axis Grand-16Cell-Pareto-Master

import Gift.Integration.Gift59_ParetoOptimalityFoundations
import Gift.Frontend.Gift60_Hop1_SurfaceSyntaxParetoAndFullChain
import Gift.Semantics.Gift61_Hop2_StaticSemanticsParetoAndFullChain
import Gift.Distributed.Gift62_Hop3_LoweringDistributedParetoAndFullChain
import Gift.Wall2.Gift63_Hop4_MachineWall2ParetoAndFullChain

/-!
# Gift Formal Verification Suite — Module 64 (Grand Master Theorem)
## Grand 16-Cell Full-Chain & Pareto Optimality Master Theorem

Composes `Gift59`–`Gift63` into a single, zero-placeholder, machine-checked
whole-stack master theorem covering:

- **All 16 cells (`g01`..`g16`) of the 4×4 Proof Matrix (`Fin 4 × Fin 4`)**:
  - **Hop 1 (`Gift.Hop1`, Surface Syntax)**: `g01` LL(1) uniqueness, `g02` elaboration soundness,
    `g03` 6-construct basis completeness, `g04` Hop-1 Pareto optimality.
  - **Hop 2 (`Gift.Hop2`, Static Semantics)**: `g05` nominal uniqueness, `g06` static soundness,
    `g07` decidable verification boundary, `g08` Hop-2 Pareto optimality.
  - **Hop 3 (`Gift.Hop3`, Lowering & Distributed)**: `g09` canonical lowering uniqueness,
    `g10` `Outcome4` soundness, `g11` well-founded termination, `g12` Hop-3 Pareto optimality.
  - **Hop 4 (`Gift.Hop4`, Machine & Wall 2)**: `g13` bit-exact uniqueness, `g14` Wall 2 soundness,
    `g15` fuel/stack completeness, `g16` Hop-4 Pareto optimality.
- **Global Pareto Optimality (`Gift.Pareto`)**:
  - `giftV30_dominates_giftV24` (strict dominance over v2.4)
  - `giftV30_global_pareto_optimal` (global Pareto frontier optimality)

Zero `sorry`, zero custom `axiom`, zero `admit`, zero `partial`, `autoImplicit = false` compatible.
-/

namespace Gift.Grand16Cell

/-! ## 1. Exact Proposition Extractor (Zero `True` Placeholders) -/

/-- Extracts the exact proposition (`Prop`) proved by any Lean 4 theorem term,
    preserving its full universally-quantified statement without `True` placeholders. -/
abbrev TheoremStatement {P : Prop} (_ : P) : Prop := P

/-! ## 2. 16-Cell Proof Matrix Indexing (`Cell16 ≃ Fin 4 × Fin 4`) -/

/-- All 16 cells `g01`..`g16` of the Gift 4×4 Proof Matrix (`Fin 4 × Fin 4`):
    - Row 0 (Hop 1 — Surface Syntax): `g01`..`g04`
    - Row 1 (Hop 2 — Static Semantics): `g05`..`g08`
    - Row 2 (Hop 3 — Lowering & Distributed): `g09`..`g12`
    - Row 3 (Hop 4 — Machine & Wall 2): `g13`..`g16` -/
inductive Cell16 where
  | g01 | g02 | g03 | g04
  | g05 | g06 | g07 | g08
  | g09 | g10 | g11 | g12
  | g13 | g14 | g15 | g16
  deriving DecidableEq, Repr

/-- Exhaustive 4-way index isomorphic to `Fin 4` for total pattern matching. -/
inductive Idx4 where
  | i0 | i1 | i2 | i3
  deriving DecidableEq, Repr

/-- Total projection from `Fin 4` to `Idx4`. -/
def fin4ToIdx4 : Fin 4 → Idx4
  | ⟨0, _⟩ => .i0
  | ⟨1, _⟩ => .i1
  | ⟨2, _⟩ => .i2
  | ⟨3, _⟩ => .i3
  | ⟨n + 4, h⟩ => False.elim (Nat.not_lt.mpr (Nat.le_add_left 4 n) h)

/-- Canonical embedding from `Idx4` to `Fin 4`. -/
def idx4ToFin4 : Idx4 → Fin 4
  | .i0 => ⟨0, by decide⟩
  | .i1 => ⟨1, by decide⟩
  | .i2 => ⟨2, by decide⟩
  | .i3 => ⟨3, by decide⟩

theorem idx4_to_fin4_to_idx4 (i : Idx4) :
    fin4ToIdx4 (idx4ToFin4 i) = i := by
  cases i <;> rfl

theorem fin4_to_idx4_to_fin4 (x : Fin 4) :
    idx4ToFin4 (fin4ToIdx4 x) = x := by
  match x with
  | ⟨0, _⟩ => rfl
  | ⟨1, _⟩ => rfl
  | ⟨2, _⟩ => rfl
  | ⟨3, _⟩ => rfl
  | ⟨n + 4, h⟩ => exact False.elim (Nat.not_lt.mpr (Nat.le_add_left 4 n) h)

/-- Maps each `Cell16` constructor to its `(hopRow, propertyCol)` coordinate in `Fin 4 × Fin 4`. -/
def cell16ToCoord : Cell16 → Fin 4 × Fin 4
  | .g01 => (⟨0, by decide⟩, ⟨0, by decide⟩)
  | .g02 => (⟨0, by decide⟩, ⟨1, by decide⟩)
  | .g03 => (⟨0, by decide⟩, ⟨2, by decide⟩)
  | .g04 => (⟨0, by decide⟩, ⟨3, by decide⟩)
  | .g05 => (⟨1, by decide⟩, ⟨0, by decide⟩)
  | .g06 => (⟨1, by decide⟩, ⟨1, by decide⟩)
  | .g07 => (⟨1, by decide⟩, ⟨2, by decide⟩)
  | .g08 => (⟨1, by decide⟩, ⟨3, by decide⟩)
  | .g09 => (⟨2, by decide⟩, ⟨0, by decide⟩)
  | .g10 => (⟨2, by decide⟩, ⟨1, by decide⟩)
  | .g11 => (⟨2, by decide⟩, ⟨2, by decide⟩)
  | .g12 => (⟨2, by decide⟩, ⟨3, by decide⟩)
  | .g13 => (⟨3, by decide⟩, ⟨0, by decide⟩)
  | .g14 => (⟨3, by decide⟩, ⟨1, by decide⟩)
  | .g15 => (⟨3, by decide⟩, ⟨2, by decide⟩)
  | .g16 => (⟨3, by decide⟩, ⟨3, by decide⟩)

/-- Maps each `(hopRow, propertyCol)` coordinate in `Fin 4 × Fin 4` back to its `Cell16`. -/
def coordToCell16 (rc : Fin 4 × Fin 4) : Cell16 :=
  match fin4ToIdx4 rc.1, fin4ToIdx4 rc.2 with
  | .i0, .i0 => .g01
  | .i0, .i1 => .g02
  | .i0, .i2 => .g03
  | .i0, .i3 => .g04
  | .i1, .i0 => .g05
  | .i1, .i1 => .g06
  | .i1, .i2 => .g07
  | .i1, .i3 => .g08
  | .i2, .i0 => .g09
  | .i2, .i1 => .g10
  | .i2, .i2 => .g11
  | .i2, .i3 => .g12
  | .i3, .i0 => .g13
  | .i3, .i1 => .g14
  | .i3, .i2 => .g15
  | .i3, .i3 => .g16

theorem coordToCell16_left_inv (c : Cell16) :
    coordToCell16 (cell16ToCoord c) = c := by
  cases c <;> rfl

theorem cell16ToCoord_right_inv (rc : Fin 4 × Fin 4) :
    cell16ToCoord (coordToCell16 rc) = rc := by
  cases rc with
  | mk r c =>
    have hr : idx4ToFin4 (fin4ToIdx4 r) = r := fin4_to_idx4_to_fin4 r
    have hc : idx4ToFin4 (fin4ToIdx4 c) = c := fin4_to_idx4_to_fin4 c
    rw [← hr, ← hc]
    cases fin4ToIdx4 r <;> cases fin4ToIdx4 c <;> rfl

/-- Exhaustive ordered list of all 16 cells `g01`..`g16`. -/
def allCell16 : List Cell16 :=
  [ .g01, .g02, .g03, .g04,
    .g05, .g06, .g07, .g08,
    .g09, .g10, .g11, .g12,
    .g13, .g14, .g15, .g16 ]

theorem allCell16_length : allCell16.length = 16 := rfl

theorem cell16_mem_allCell16 (c : Cell16) : c ∈ allCell16 := by
  cases c <;> simp [allCell16]

/-! ## 3. Exact 16-Cell Formal Propositions (`cellProp : Cell16 → Prop`) -/

/-- Maps every cell `g01..g16` to the exact formal theorem statement proved in
    `Gift.Hop1`, `Gift.Hop2`, `Gift.Hop3`, and `Gift.Hop4` (no `True` placeholders). -/
abbrev cellProp : Cell16 → Prop
  | .g01 => TheoremStatement (@Gift.Hop1.hop1_g01_ll1_unique)
  | .g02 => TheoremStatement (@Gift.Hop1.hop1_g02_elab_sound)
  | .g03 => TheoremStatement (@Gift.Hop1.hop1_g03_six_construct_basis_complete)
  | .g04 => TheoremStatement (@Gift.Hop1.hop1_g04_pareto_optimal)
  | .g05 => TheoremStatement (@Gift.Hop2.hop2_g05_nominal_unique)
  | .g06 => TheoremStatement (@Gift.Hop2.hop2_g06_soundness)
  | .g07 => TheoremStatement (@Gift.Hop2.hop2_g07_decidable_boundary)
  | .g08 => TheoremStatement (@Gift.Hop2.hop2_g08_pareto_optimal)
  | .g09 => TheoremStatement (@Gift.Hop3.hop3_g09_canonical_unique)
  | .g10 => TheoremStatement (@Gift.Hop3.hop3_g10_outcome4_sound)
  | .g11 => TheoremStatement (@Gift.Hop3.hop3_g11_wf_termination)
  | .g12 => TheoremStatement (@Gift.Hop3.hop3_g12_pareto_optimal)
  | .g13 => TheoremStatement (@Gift.Hop4.hop4_g13_bit_exact_unique)
  | .g14 => TheoremStatement (@Gift.Hop4.hop4_g14_wall2_sound)
  | .g15 => TheoremStatement (@Gift.Hop4.hop4_g15_fuel_stack_complete)
  | .g16 => TheoremStatement (@Gift.Hop4.hop4_g16_pareto_optimal)

/-- Per-hop row closure: Hop 1 (Surface Syntax) cells `g01`–`g04`. -/
theorem hop1_row_complete :
    cellProp .g01 ∧ cellProp .g02 ∧ cellProp .g03 ∧ cellProp .g04 :=
  ⟨@Gift.Hop1.hop1_g01_ll1_unique,
   @Gift.Hop1.hop1_g02_elab_sound,
   @Gift.Hop1.hop1_g03_six_construct_basis_complete,
   @Gift.Hop1.hop1_g04_pareto_optimal⟩

/-- Per-hop row closure: Hop 2 (Static Semantics) cells `g05`–`g08`. -/
theorem hop2_row_complete :
    cellProp .g05 ∧ cellProp .g06 ∧ cellProp .g07 ∧ cellProp .g08 :=
  ⟨@Gift.Hop2.hop2_g05_nominal_unique,
   @Gift.Hop2.hop2_g06_soundness,
   @Gift.Hop2.hop2_g07_decidable_boundary,
   @Gift.Hop2.hop2_g08_pareto_optimal⟩

/-- Per-hop row closure: Hop 3 (Lowering & Distributed) cells `g09`–`g12`. -/
theorem hop3_row_complete :
    cellProp .g09 ∧ cellProp .g10 ∧ cellProp .g11 ∧ cellProp .g12 :=
  ⟨@Gift.Hop3.hop3_g09_canonical_unique,
   @Gift.Hop3.hop3_g10_outcome4_sound,
   @Gift.Hop3.hop3_g11_wf_termination,
   @Gift.Hop3.hop3_g12_pareto_optimal⟩

/-- Per-hop row closure: Hop 4 (Machine & Wall 2) cells `g13`–`g16`. -/
theorem hop4_row_complete :
    cellProp .g13 ∧ cellProp .g14 ∧ cellProp .g15 ∧ cellProp .g16 :=
  ⟨@Gift.Hop4.hop4_g13_bit_exact_unique,
   @Gift.Hop4.hop4_g14_wall2_sound,
   @Gift.Hop4.hop4_g15_fuel_stack_complete,
   @Gift.Hop4.hop4_g16_pareto_optimal⟩

/-- Universal cell discharge: every cell `c : Cell16` satisfies its exact theorem statement. -/
theorem cell_holds (c : Cell16) : cellProp c := by
  cases c with
  | g01 => exact @Gift.Hop1.hop1_g01_ll1_unique
  | g02 => exact @Gift.Hop1.hop1_g02_elab_sound
  | g03 => exact @Gift.Hop1.hop1_g03_six_construct_basis_complete
  | g04 => exact @Gift.Hop1.hop1_g04_pareto_optimal
  | g05 => exact @Gift.Hop2.hop2_g05_nominal_unique
  | g06 => exact @Gift.Hop2.hop2_g06_soundness
  | g07 => exact @Gift.Hop2.hop2_g07_decidable_boundary
  | g08 => exact @Gift.Hop2.hop2_g08_pareto_optimal
  | g09 => exact @Gift.Hop3.hop3_g09_canonical_unique
  | g10 => exact @Gift.Hop3.hop3_g10_outcome4_sound
  | g11 => exact @Gift.Hop3.hop3_g11_wf_termination
  | g12 => exact @Gift.Hop3.hop3_g12_pareto_optimal
  | g13 => exact @Gift.Hop4.hop4_g13_bit_exact_unique
  | g14 => exact @Gift.Hop4.hop4_g14_wall2_sound
  | g15 => exact @Gift.Hop4.hop4_g15_fuel_stack_complete
  | g16 => exact @Gift.Hop4.hop4_g16_pareto_optimal

/-- Universal matrix coordinate discharge: every `(row, col) : Fin 4 × Fin 4` holds. -/
theorem coord_holds (rc : Fin 4 × Fin 4) : cellProp (coordToCell16 rc) :=
  cell_holds (coordToCell16 rc)

/-! ## 4. Crown-Jewel Master Theorems -/

/-- **Master Theorem 1 (`all_16_cells_formally_proved`)**:
    Explicit 16-way conjunction proving every single cell `g01..g16` of the 4×4 Proof Matrix
    by directly invoking the exact theorems from `Gift.Hop1`, `Gift.Hop2`, `Gift.Hop3`,
    and `Gift.Hop4` (zero `True` placeholders). -/
theorem all_16_cells_formally_proved :
    cellProp .g01 ∧ cellProp .g02 ∧ cellProp .g03 ∧ cellProp .g04 ∧
    cellProp .g05 ∧ cellProp .g06 ∧ cellProp .g07 ∧ cellProp .g08 ∧
    cellProp .g09 ∧ cellProp .g10 ∧ cellProp .g11 ∧ cellProp .g12 ∧
    cellProp .g13 ∧ cellProp .g14 ∧ cellProp .g15 ∧ cellProp .g16 :=
  ⟨@Gift.Hop1.hop1_g01_ll1_unique,
   @Gift.Hop1.hop1_g02_elab_sound,
   @Gift.Hop1.hop1_g03_six_construct_basis_complete,
   @Gift.Hop1.hop1_g04_pareto_optimal,
   @Gift.Hop2.hop2_g05_nominal_unique,
   @Gift.Hop2.hop2_g06_soundness,
   @Gift.Hop2.hop2_g07_decidable_boundary,
   @Gift.Hop2.hop2_g08_pareto_optimal,
   @Gift.Hop3.hop3_g09_canonical_unique,
   @Gift.Hop3.hop3_g10_outcome4_sound,
   @Gift.Hop3.hop3_g11_wf_termination,
   @Gift.Hop3.hop3_g12_pareto_optimal,
   @Gift.Hop4.hop4_g13_bit_exact_unique,
   @Gift.Hop4.hop4_g14_wall2_sound,
   @Gift.Hop4.hop4_g15_fuel_stack_complete,
   @Gift.Hop4.hop4_g16_pareto_optimal⟩

/-- **Master Theorem 2 (`all_4_hops_and_global_pareto_optimal`)**:
    Directly combines per-hop Pareto optimality across all 4 compiler/runtime hops
    (`hop1_g04_pareto_optimal`, `hop2_g08_pareto_optimal`, `hop3_g12_pareto_optimal`,
    `hop4_g16_pareto_optimal`) together with Gift v3.0 strict dominance over v2.4
    (`giftV30_dominates_giftV24`) and global Pareto optimality (`giftV30_global_pareto_optimal`). -/
theorem all_4_hops_and_global_pareto_optimal :
    cellProp .g04 ∧
    cellProp .g08 ∧
    cellProp .g12 ∧
    cellProp .g16 ∧
    TheoremStatement (@Gift.Pareto.giftV30_dominates_giftV24) ∧
    TheoremStatement (@Gift.Pareto.giftV30_global_pareto_optimal) :=
  ⟨@Gift.Hop1.hop1_g04_pareto_optimal,
   @Gift.Hop2.hop2_g08_pareto_optimal,
   @Gift.Hop3.hop3_g12_pareto_optimal,
   @Gift.Hop4.hop4_g16_pareto_optimal,
   @Gift.Pareto.giftV30_dominates_giftV24,
   @Gift.Pareto.giftV30_global_pareto_optimal⟩

/-- **Crown-Jewel Top-Level Theorem (`grand_16cell_full_chain_and_pareto_master`)**:
    Unifies `all_16_cells_formally_proved`, `all_4_hops_and_global_pareto_optimal`,
    and universal `Fin 4 × Fin 4` coordinate discharge into one whole-stack theorem. -/
theorem grand_16cell_full_chain_and_pareto_master :
    (cellProp .g01 ∧ cellProp .g02 ∧ cellProp .g03 ∧ cellProp .g04 ∧
     cellProp .g05 ∧ cellProp .g06 ∧ cellProp .g07 ∧ cellProp .g08 ∧
     cellProp .g09 ∧ cellProp .g10 ∧ cellProp .g11 ∧ cellProp .g12 ∧
     cellProp .g13 ∧ cellProp .g14 ∧ cellProp .g15 ∧ cellProp .g16) ∧
    (cellProp .g04 ∧ cellProp .g08 ∧ cellProp .g12 ∧ cellProp .g16 ∧
     TheoremStatement (@Gift.Pareto.giftV30_dominates_giftV24) ∧
     TheoremStatement (@Gift.Pareto.giftV30_global_pareto_optimal)) ∧
    (∀ rc : Fin 4 × Fin 4, cellProp (coordToCell16 rc)) :=
  ⟨all_16_cells_formally_proved, all_4_hops_and_global_pareto_optimal, coord_holds⟩

end Gift.Grand16Cell
