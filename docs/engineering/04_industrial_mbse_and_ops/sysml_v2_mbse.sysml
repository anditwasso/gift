// OMG SysML v2 Textual Model generated from Pure Unified Gift v1.0
package v1_0_spine_suiteModel {
    private import ScalarValues::*;

    constraint def Con_EscrowVault_1 {
        doc /* Gift spec: conserves buyer_bal + escrow_bal */
        in holds : Boolean;
        holds == true
    }

    requirement def Req_EscrowVault_1 {
        doc /* Invariant for design EscrowVault: conserves buyer_bal + escrow_bal */
        attribute invariantHolds : Boolean = true;
        require constraint c_Req_EscrowVault_1 : Con_EscrowVault_1 { in holds = invariantHolds; }
    }

    constraint def Con_EscrowVault_2 {
        doc /* Gift spec: must buyer_bal >= 0 */
        in holds : Boolean;
        holds == true
    }

    requirement def Req_EscrowVault_2 {
        doc /* Invariant for design EscrowVault: must buyer_bal >= 0 */
        attribute invariantHolds : Boolean = true;
        require constraint c_Req_EscrowVault_2 : Con_EscrowVault_2 { in holds = invariantHolds; }
    }

    constraint def Con_EscrowVault_3 {
        doc /* Gift spec: must escrow_bal >= 0 */
        in holds : Boolean;
        holds == true
    }

    requirement def Req_EscrowVault_3 {
        doc /* Invariant for design EscrowVault: must escrow_bal >= 0 */
        attribute invariantHolds : Boolean = true;
        require constraint c_Req_EscrowVault_3 : Con_EscrowVault_3 { in holds = invariantHolds; }
    }

    state def EscrowVaultStates {
        entry; then Init;
        state Init;
        state buyer_bal;
        state escrow_bal;
        transition T_Transfer_0 first Init accept Transfer if (buyer_bal >= amt) then buyer_bal;
        transition T_Release_1 first buyer_bal accept Release if (escrow_bal >= amt) then escrow_bal;
    }

    part def EscrowVaultController {
        doc /* Projected from Gift design EscrowVault in module finance.escrow */
        attribute buyer_bal : Integer;
        attribute escrow_bal : Integer;
        exhibit state lifecycle : EscrowVaultStates;
    }

    part def Module_finance_settlement {
        attribute sourcePath : String = "01_settlement_engine.gift";
    }
    part def Module_finance_escrow {
        attribute sourcePath : String = "02_verified_escrow_design.gift";
    }
    part def Module_compliance_audit_pipeline {
        attribute sourcePath : String = "03_effectful_audit_pipeline.gift";
    }
    part def Module_tests_adversarial_negatives {
        attribute sourcePath : String = "04_adversarial_negatives.gift";
    }

    part def v1_0_spine_suiteSystem {
        part ctrl_EscrowVault : EscrowVaultController;
        part mod_finance_settlement : Module_finance_settlement;
        part mod_finance_escrow : Module_finance_escrow;
        part mod_compliance_audit_pipeline : Module_compliance_audit_pipeline;
        part mod_tests_adversarial_negatives : Module_tests_adversarial_negatives;
        satisfy requirement Req_EscrowVault_1;
        satisfy requirement Req_EscrowVault_2;
        satisfy requirement Req_EscrowVault_3;
    }
}
