-- SPDX-License-Identifier: Apache-2.0
import Lean
import Gift

/-!
# Gift Kernel Axiom Whitelist Audit

Verifies that every declaration defined across Gift01..Gift70 + Gift.Core.SharedKernelIr + Gift.V1.* (82 leaf Gift modules + Audit.GoldenVectors):
1. introduces no custom `axiom` declarations,
2. contains no `unsafe` definitions,
3. depends transitively ONLY on the three standard Lean 4 TCB axioms:
   `propext`, `Classical.choice`, and `Quot.sound`, and
4. meets the deterministic cardinality floor (`minCheckedDeclarations`) so
   accidentally dropping barrel imports cannot silently pass.
-/

namespace Gift.Audit

open Lean

def allowedAxioms : List Name :=
  [``propext, ``Classical.choice, ``Quot.sound]

def minCheckedDeclarations : Nat := 24500
def minGiftModules : Nat := 83

inductive AuditViolation where
  | customAxiom (modName declName : Name)
  | unsafeDecl (modName declName : Name)
  | disallowedTransitiveAxiom (modName declName : Name) (badAxioms : List Name)
  deriving Repr

def requiredV1Modules : List Name :=
  [ `Gift.V1.AdjointEffectCalculus
  , `Gift.V1.EpochMigrationL1
  , `Gift.V1.GaloisMBSEReflection
  , `Gift.V1.Grammar21WordLL1
  , `Gift.V1.LambdaGuaPurifiedCore
  , `Gift.V1.MemoryPerceusAndForkJoin
  , `Gift.V1.Round15CoreTheorems
  , `Gift.V1.SpacetimeAdjoint
  , `Gift.V1.ToolchainCapsAndDDC
  , `Gift.V1.UpqSpineAndWireABI
  , `Gift.V1.Wall2TCBAndCTSignal ]

def isGiftModule (modName : Name) : Bool :=
  modName.getRoot == `Gift || modName == `Audit.GoldenVectors

def collectTransitiveAxioms (env : Environment) (declName : Name) : Array Name :=
  let inst : MonadEnv (ReaderM Environment) := {
    getEnv := read
    modifyEnv := fun _ => pure ()
  }
  @Lean.collectAxioms (ReaderM Environment) _ inst declName env

def isCompilerCtorIdxImpl (declName : Name) : Bool :=
  match declName with
  | .str (.str _ "ctorIdx") "_impl" => true
  | _ => false

def auditEnvironment (env : Environment) : Nat × List Name × Array AuditViolation :=
  let (checked, mods, violations) :=
    env.constants.fold (init := (0, ([] : List Name), #[])) fun (checked, mods, violations) declName cinfo =>
      match env.getModuleIdxFor? declName with
      | none => (checked, mods, violations)
      | some modIdx =>
        let modName := env.allImportedModuleNames.getD modIdx.toNat .anonymous
        if !isGiftModule modName || isCompilerCtorIdxImpl declName then
          (checked, mods, violations)
        else
          let checked' := checked + 1
          let mods' := if mods.contains modName then mods else modName :: mods
          let violations :=
            match cinfo with
            | .axiomInfo _ => violations.push (.customAxiom modName declName)
            | _ => violations
          let violations :=
            if cinfo.isUnsafe then
              violations.push (.unsafeDecl modName declName)
            else
              violations
          let badAxioms :=
            (collectTransitiveAxioms env declName).toList.filter fun ax =>
              !allowedAxioms.contains ax
          let violations :=
            if badAxioms.isEmpty then
              violations
            else
              violations.push (.disallowedTransitiveAxiom modName declName badAxioms)
          (checked', mods', violations)
  (checked, mods, violations)

def formatViolation : AuditViolation → String
  | .customAxiom m d => s!"[FAIL] Custom axiom declared in {m}: {d}"
  | .unsafeDecl m d => s!"[FAIL] Unsafe declaration in {m}: {d}"
  | .disallowedTransitiveAxiom m d axs =>
      let axList := String.intercalate ", " (axs.map toString)
      s!"[FAIL] Disallowed transitive axiom(s) in {m}.{d}: {axList}"

def main : IO UInt32 := do
  initSearchPath (← findSysroot)
  let env ← importModules #[{ module := `Gift }, { module := `Audit.GoldenVectors }] {}
  let (checked, mods, violations) := auditEnvironment env
  let moduleCount := mods.length
  let missingV1 := requiredV1Modules.filter (fun m => !mods.contains m)
  if !violations.isEmpty then
    IO.eprintln s!"[FAIL] Found {violations.size} axiom/safety violation(s) across {checked} declarations ({moduleCount} Gift modules):"
    for v in violations do
      IO.eprintln (formatViolation v)
    if checked < minCheckedDeclarations then
      IO.eprintln s!"[FAIL] Cardinality floor not met: audited {checked} declarations (< {minCheckedDeclarations}) across {moduleCount} Gift module(s)."
    if moduleCount < minGiftModules then
      IO.eprintln s!"[FAIL] Module count floor not met: audited {moduleCount} Gift module(s) (< {minGiftModules})."
    return 1
  else if checked < minCheckedDeclarations then
    IO.eprintln s!"[FAIL] Cardinality floor not met: audited {checked} declarations across {moduleCount} Gift module(s); expected at least {minCheckedDeclarations} (possible dropped barrel import)."
    return 1
  else if !missingV1.isEmpty then
    IO.eprintln s!"[FAIL] Missing required Gift.V1 module(s): {missingV1}"
    return 1
  else if moduleCount < minGiftModules then
    IO.eprintln s!"[FAIL] Module count floor not met: audited {moduleCount} Gift module(s); expected at least {minGiftModules} (possible dropped barrel import)."
    return 1
  else
    IO.println s!"[PASS] Audited {checked} declarations ({moduleCount} Gift modules checked, min {minGiftModules})."
    IO.println s!"[PASS] Allowed TCB axioms: {allowedAxioms}"
    return 0

end Gift.Audit

#print axioms Gift48.gift_whole_stack_end_to_end_theorem
#print axioms Gift48.concrete_stack_end_to_end_safe
#print axioms Gift58_UnifiedV3ClosureAndSoundness.outcome4_auto_retry_iff
#print axioms Gift58_UnifiedV3ClosureAndSoundness.outcome4_cancel_and_halt_never_retry
#print axioms Gift58_UnifiedV3ClosureAndSoundness.outcomeJoin_monotone
#print axioms Gift58_UnifiedV3ClosureAndSoundness.with_lease_exact_once_cleanup
#print axioms Gift58_UnifiedV3ClosureAndSoundness.with_lease_normal_exit_linear
#print axioms Gift58_UnifiedV3ClosureAndSoundness.with_lease_early_exit_linear
#print axioms Gift58_UnifiedV3ClosureAndSoundness.qualJoin_comm
#print axioms Gift58_UnifiedV3ClosureAndSoundness.qualMeet_comm
#print axioms Gift58_UnifiedV3ClosureAndSoundness.qual_secret_no_downgrade
#print axioms Gift58_UnifiedV3ClosureAndSoundness.qual_untrusted_no_upgrade
#print axioms Gift58_UnifiedV3ClosureAndSoundness.currency_usd_ne_eur
#print axioms Gift58_UnifiedV3ClosureAndSoundness.unit_minute_ne_meter
#print axioms Gift58_UnifiedV3ClosureAndSoundness.while_decreases_totality
#print axioms Gift58_UnifiedV3ClosureAndSoundness.while_decreases_postcondition
#print axioms Gift.Pareto.giftOptimal_universal_pareto_optimal
#print axioms Gift.Pareto.giftOptimal_no_feasible_dominator
#print axioms Gift.Pareto.core_ground_is_lexicographic_pareto_special_case
#print axioms Gift.Pareto.amortized_kl_tax_dominated_by_permanent_structural_gain
#print axioms Gift.Hop1.hop1_g04_pareto_optimal
#print axioms Gift.Hop2.hop2_g08_pareto_optimal
#print axioms Gift.Hop3.hop3_g12_pareto_optimal
#print axioms Gift.Hop4.hop4_g16_pareto_optimal
#print axioms Gift.Grand16Cell.grand_16cell_full_chain_and_pareto_master
#print axioms Gift.Grand16Cell.grand_lexicographic_and_edge_boundary_closure
#print axioms Gift.Pareto.intent_boundary_decomposition_unique_frontier
#print axioms Gift.Pareto.four_phase_reduces_to_two_part_lexicographic_pareto
#print axioms Gift.Hop4.eb2_hybrid_three_zone_self_hosting_optimal
#print axioms Gift.Hop4.eb3_vertical_spine_monotonic_soundness
#print axioms Gift.Grand16Cell.grand_full_boundary_and_self_hosting_closure
#print axioms Gift.Rust0SpeedPareto.rust0_speed_pareto_master
#print axioms Gift.Rust0SpeedPareto.universal_rust0_speed_pareto_undominated
#print axioms Gift.OptimizerAndLspSoundness.optimizer_and_lsp_master
#print axioms Gift.Wall2.Gift67.semantic_lifting_and_sourcemap_master
#print axioms Gift.Core.SharedKernelIr.checkedAdd128_sound
#print axioms Gift.Core.SharedKernelIr.shared_kernel_ir_master
#print axioms Gift.TargetQuotient.no_universal_silent_mechanization
#print axioms Gift.TargetQuotient.mechanization_tier_and_red_line_master
#print axioms Gift.OutliningAnd3ZoneClosure.outline_preserves_eval
#print axioms Gift.OutliningAnd3ZoneClosure.naming_deterministic_and_injective
#print axioms Gift.OutliningAnd3ZoneClosure.zone_a_invariant_under_adapter_swap
#print axioms Gift.OutliningAnd3ZoneClosure.outline_stack_bound_preserved
#print axioms Gift.OutliningAnd3ZoneClosure.gftspan1_trace_roundtrip

#print axioms Gift.V1.LambdaGuaCore.persisted_implies_codec_and_send
#print axioms Gift.V1.LambdaGuaCore.secret_forbids_codec_persisted_and_pure_frozen
#print axioms Gift.V1.LambdaGuaCore.evis_leak_soundness
#print axioms Gift.V1.LambdaGuaCore.usd_eur_isolated
#print axioms Gift.V1.LambdaGuaCore.Decimal.checkedAdd_sound
#print axioms Gift.V1.LambdaGuaCore.core_type_preservation
#print axioms Gift.V1.Grammar21Word.lexicon_partition_sum
#print axioms Gift.V1.Grammar21Word.allKeywords21_nodup
#print axioms Gift.V1.Grammar21Word.pratt18_exact_count_and_strictly_monotone
#print axioms Gift.V1.Grammar21Word.double_underscore_always_rejected
#print axioms Gift.V1.Grammar21Word.giftV1_universal_pareto_optimal
#print axioms Gift.V1.Grammar21Word.pareto_frontier_nontrivial_incomparable
#print axioms Gift.V1.MemoryPerceus.atomic_shared_never_reused
#print axioms Gift.V1.MemoryPerceus.atomicDrop_saturated_never_freed
#print axioms Gift.V1.MemoryPerceus.enter_exit_non_lifo_no_premature_unfreeze
#print axioms Gift.V1.MemoryPerceus.initJoinAll_splits_if_live_and_moved
#print axioms Gift.V1.MemoryPerceus.mergeOutcomes_halt_dominates
#print axioms Gift.V1.UpqSpineAndWire.flags_15_plus_1_partition
#print axioms Gift.V1.UpqSpineAndWire.meta_pack_unpack_left_inv
#print axioms Gift.V1.UpqSpineAndWire.vec_desc_roundtrip
#print axioms Gift.V1.UpqSpineAndWire.all_17_wire_struct_sizes_exact
#print axioms Gift.V1.UpqSpineAndWire.vwt_has_linear_rejected
#print axioms Gift.V1.UpqSpineAndWire.budget_hard_and_soft_mutually_exclusive
#print axioms Gift.V1.UpqSpineAndWire.section2_flat_stream_injective
#print axioms Gift.V1.UpqSpineAndWire.causal_frame_tamper_changes_chain_hash
#print axioms Gift.V1.Wall2AndCT.verdictMuxAccept_iff
#print axioms Gift.V1.Wall2AndCT.verdictMuxAccept_monotone_mkMask
#print axioms Gift.V1.Wall2AndCT.no_evidence_laundering
#print axioms Gift.V1.Wall2AndCT.epilogue_pop_requires_all_zeroized
#print axioms Gift.V1.Wall2AndCT.reachable_zeroize_invariant
#print axioms Gift.V1.Wall2AndCT.validFatalTrace_forbids_munlock
#print axioms Gift.V1.ToolchainCapsAndDDC.callPath_bounded_by_root
#print axioms Gift.V1.ToolchainCapsAndDDC.diamond_branch_isolation
#print axioms Gift.V1.ToolchainCapsAndDDC.wheeler_ddc_soundness
#print axioms Gift.V1.ToolchainCapsAndDDC.ken_thompson_backdoor_detected
#print axioms Gift.V1.ToolchainCapsAndDDC.six_way_host_ddc_soundness
#print axioms Gift.V1.ToolchainCapsAndDDC.star11_dag_acyclic
#print axioms Gift.V1.ToolchainCapsAndDDC.giftc_and_giftops_cannot_depend_on_tcb_core
#print axioms Gift.Round15Core.polycone_unsat_sound
#print axioms Gift.AdjointEffectCalculus.non_bypassable_adjoint_conservation
#print axioms Gift.SpacetimeAdjoint.spacetime_adjoint_conservation
#print axioms Gift.MBSE.Galois.multi_view_safety_reflection
#print axioms Gift.EpochMigrationL1.axiom_a2_trace_forward
#print axioms Gift.EpochMigrationL1.axiom_a2_trace_backward
#print axioms Gift.Refinement.Gfc3L3Refinement.i256_checked_add_sound
#print axioms Gift.Refinement.Gfc3L3Refinement.i256_checked_mul_sound
#print axioms Gift.Refinement.Gfc3L3Refinement.decode_encode_roundtrip
#print axioms Gift.Refinement.Gfc3L3Refinement.exec_rup_l3_sound
#print axioms Gift.Refinement.Gfc3L3Refinement.exec_farkas_l3_sound
#print axioms Gift.Refinement.Gfc3L3Refinement.exec_anti_taut_dual_l3_sound
#print axioms Gift.Refinement.Gfc3L3Refinement.rust_verify_gfc3_l3_sound
#print axioms Gift.Refinement.BackendBisimulation.concrete_multi_target_bisim
#print axioms Gift.Refinement.BackendBisimulation.ct_taint_free_trace_equiv

def main : IO UInt32 := Gift.Audit.main
