-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 21: `std.ai` Untrusted AI Policy/HITL Gate, Ledger Conservation, and Zero-Circular-Trust CEGIS.

import Gift.Core.Gift57_PerceusAndZoneCSoundness

namespace Gift.StdAi

abbrev Untrusted (α : Type) := Gift57.Untrusted α
abbrev _root_.Gift57.Untrusted.payload {α : Type} (u : Gift57.Untrusted α) : α := u.raw

structure AgentProposal where
  actionId : Nat
  amount   : Int
  tenantId : Nat
  deriving DecidableEq, Repr

abbrev LlmOracle := String → Untrusted AgentProposal

structure PolicyConfig where
  sessionTenant : Nat
  maxLimit      : Int
  hitlThreshold : Int
  deriving DecidableEq, Repr

structure HumanApprovalToken where
  approverId : Nat
  actionId   : Nat
  approved   : Bool
  deriving DecidableEq, Repr

inductive PolicyRejection where
  | tenantMismatch
  | negativeAmount
  | exceedsMaxLimit
  | missingHitlApproval
  deriving DecidableEq, Repr

/-- Capability witness constructible solely via `PolicyGate`. -/
structure VerifiedAction (cfg : PolicyConfig) where
  private mk ::
  proposal : AgentProposal
  hTenant  : proposal.tenantId = cfg.sessionTenant
  hNonNeg  : 0 ≤ proposal.amount
  hMax     : proposal.amount ≤ cfg.maxLimit
  hHitl    : proposal.amount > cfg.hitlThreshold →
               ∃ tok : HumanApprovalToken,
                 tok.approved = true ∧ tok.actionId = proposal.actionId

def PolicyGate (cfg : PolicyConfig)
    (u : Untrusted AgentProposal) (token : Option HumanApprovalToken) :
    Except PolicyRejection (VerifiedAction cfg) :=
  let p := u.payload
  if hT : p.tenantId = cfg.sessionTenant then
    if h0 : (0 : Int) ≤ p.amount then
      if hM : p.amount ≤ cfg.maxLimit then
        if hH : p.amount > cfg.hitlThreshold then
          match token with
          | none => .error .missingHitlApproval
          | some tok =>
            if hApp : tok.approved = true then
              if hId : tok.actionId = p.actionId then
                .ok (VerifiedAction.mk p hT h0 hM (fun _ => ⟨tok, hApp, hId⟩))
              else .error .missingHitlApproval
            else .error .missingHitlApproval
        else .ok (VerifiedAction.mk p hT h0 hM (fun hGt => False.elim (hH hGt)))
      else .error .exceedsMaxLimit
    else .error .negativeAmount
  else .error .tenantMismatch

structure LedgerState where
  tenantId    : Nat
  balance     : Int
  spent       : Int
  actionCount : Nat
  deriving DecidableEq, Repr

def LedgerInv (cfg : PolicyConfig) (s : LedgerState) : Prop :=
  s.tenantId = cfg.sessionTenant ∧ 0 ≤ s.balance ∧ 0 ≤ s.spent

def executeAction {cfg : PolicyConfig} (va : VerifiedAction cfg) (s : LedgerState) : LedgerState :=
  if va.proposal.amount ≤ s.balance then
    { tenantId    := s.tenantId
      balance     := s.balance - va.proposal.amount
      spent       := s.spent + va.proposal.amount
      actionCount := s.actionCount + 1 }
  else s

def runAgentPipeline (cfg : PolicyConfig) (llm : LlmOracle) (prompt : String)
    (token : Option HumanApprovalToken) (s : LedgerState) : LedgerState :=
  match PolicyGate cfg (llm prompt) token with
  | .ok va   => executeAction va s
  | .error _ => s

/-- Every `VerifiedAction` reaching `executeAction` satisfies tenant isolation and budget bounds. -/
theorem ai_zero_bypass_policy (cfg : PolicyConfig) (va : VerifiedAction cfg) :
    va.proposal.tenantId = cfg.sessionTenant ∧
    0 ≤ va.proposal.amount ∧
    va.proposal.amount ≤ cfg.maxLimit :=
  ⟨va.hTenant, va.hNonNeg, va.hMax⟩

/-- Even under arbitrary prompt injection, admitted actions satisfy tenant, budget, and HITL invariants. -/
theorem ai_zero_bypass_under_prompt_injection (cfg : PolicyConfig) (llm : LlmOracle)
    (injectedPrompt : String) (token : Option HumanApprovalToken) (va : VerifiedAction cfg)
    (hAdmit : PolicyGate cfg (llm injectedPrompt) token = .ok va) :
    va.proposal.tenantId = cfg.sessionTenant ∧
    0 ≤ va.proposal.amount ∧
    va.proposal.amount ≤ cfg.maxLimit ∧
    (va.proposal.amount > cfg.hitlThreshold →
      ∃ tok : HumanApprovalToken, tok.approved = true ∧ tok.actionId = va.proposal.actionId) := by
  have _ := hAdmit
  exact ⟨va.hTenant, va.hNonNeg, va.hMax, va.hHitl⟩

/-- Above `hitlThreshold`, `PolicyGate` rejects whenever no approved `HumanApprovalToken` is provided. -/
theorem ai_hitl_mandatory_above_threshold (cfg : PolicyConfig) (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) (hAbove : u.payload.amount > cfg.hitlThreshold)
    (hNoValidToken : ∀ tok, token = some tok → tok.approved = false) :
    ∀ va, PolicyGate cfg u token ≠ .ok va := by
  intro va hEq
  unfold PolicyGate at hEq
  by_cases hT : u.payload.tenantId = cfg.sessionTenant
  · simp only [hT, dite_true] at hEq
    by_cases h0 : (0 : Int) ≤ u.payload.amount
    · simp only [h0, dite_true] at hEq
      by_cases hM : u.payload.amount ≤ cfg.maxLimit
      · simp only [hM, dite_true, hAbove] at hEq
        cases token with
        | none => simp at hEq
        | some tok =>
          have hFalse : tok.approved = false := hNoValidToken tok rfl
          simp [hFalse] at hEq
      · simp only [hM, dite_false] at hEq; cases hEq
    · simp only [h0, dite_false] at hEq; cases hEq
  · simp only [hT, dite_false] at hEq; cases hEq

/-- `PolicyGate` rejects token replay where `tok.actionId ≠ u.payload.actionId`. -/
theorem ai_hitl_rejects_token_replay (cfg : PolicyConfig) (u : Untrusted AgentProposal)
    (tok : HumanApprovalToken) (hAbove : u.payload.amount > cfg.hitlThreshold)
    (hMismatch : tok.actionId ≠ u.payload.actionId) :
    ∀ va, PolicyGate cfg u (some tok) ≠ .ok va := by
  intro va hEq
  unfold PolicyGate at hEq
  by_cases hT : u.payload.tenantId = cfg.sessionTenant
  · simp only [hT, dite_true] at hEq
    by_cases h0 : (0 : Int) ≤ u.payload.amount
    · simp only [h0, dite_true] at hEq
      by_cases hM : u.payload.amount ≤ cfg.maxLimit
      · simp only [hM, dite_true, hAbove] at hEq
        by_cases hApp : tok.approved = true
        · simp only [hApp, dite_true, hMismatch, dite_false] at hEq; cases hEq
        · simp only [hApp] at hEq; cases hEq
      · simp only [hM, dite_false] at hEq; cases hEq
    · simp only [h0, dite_false] at hEq; cases hEq
  · simp only [hT, dite_false] at hEq; cases hEq

theorem ai_tenant_isolation_rejects_foreign_tenant (cfg : PolicyConfig) (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) (hForeign : u.payload.tenantId ≠ cfg.sessionTenant) :
    PolicyGate cfg u token = .error .tenantMismatch := by
  unfold PolicyGate; simp [hForeign]

theorem ai_rejects_negative_amount (cfg : PolicyConfig) (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) (hT : u.payload.tenantId = cfg.sessionTenant)
    (hNeg : u.payload.amount < 0) :
    PolicyGate cfg u token = .error .negativeAmount := by
  unfold PolicyGate
  have hNotNonNeg : ¬((0 : Int) ≤ u.payload.amount) := by omega
  simp [hT, hNotNonNeg]

theorem ai_rejects_over_budget (cfg : PolicyConfig) (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) (hT : u.payload.tenantId = cfg.sessionTenant)
    (h0 : (0 : Int) ≤ u.payload.amount) (hOver : u.payload.amount > cfg.maxLimit) :
    PolicyGate cfg u token = .error .exceedsMaxLimit := by
  unfold PolicyGate
  have hNotLe : ¬(u.payload.amount ≤ cfg.maxLimit) := by omega
  simp [hT, h0, hNotLe]

/-- `executeAction` preserves non-negative tenant-scoped ledger invariants. -/
theorem ai_ledger_bounds_preserved (cfg : PolicyConfig) (va : VerifiedAction cfg)
    (s : LedgerState) (hInv : LedgerInv cfg s) :
    LedgerInv cfg (executeAction va s) := by
  rcases hInv with ⟨hTen, hBal, hSpent⟩
  have hAmt : 0 ≤ va.proposal.amount := va.hNonNeg
  unfold executeAction
  split
  · rename_i hLe
    refine ⟨hTen, ?_, ?_⟩
    · dsimp; omega
    · dsimp; omega
  · exact ⟨hTen, hBal, hSpent⟩

/-- `@conservation`: `executeAction` strictly conserves `balance + spent`. -/
theorem ai_ledger_conservation (cfg : PolicyConfig) (va : VerifiedAction cfg) (s : LedgerState) :
    (executeAction va s).balance + (executeAction va s).spent = s.balance + s.spent := by
  unfold executeAction
  split
  · dsimp; omega
  · rfl

theorem ai_ledger_trace_bounds_preserved (cfg : PolicyConfig)
    (actions : List (VerifiedAction cfg)) (s : LedgerState) (hInv : LedgerInv cfg s) :
    LedgerInv cfg (actions.foldl (fun st va => executeAction va st) s) := by
  induction actions generalizing s with
  | nil => exact hInv
  | cons va rest ih => exact ih (executeAction va s) (ai_ledger_bounds_preserved cfg va s hInv)

/-- End-to-end safety: `runAgentPipeline` preserves `LedgerInv` and `@conservation`. -/
theorem ai_pipeline_end_to_end_safe (cfg : PolicyConfig) (llm : LlmOracle) (prompt : String)
    (token : Option HumanApprovalToken) (s : LedgerState) (hInv : LedgerInv cfg s) :
    LedgerInv cfg (runAgentPipeline cfg llm prompt token s) ∧
    (runAgentPipeline cfg llm prompt token s).balance +
      (runAgentPipeline cfg llm prompt token s).spent = s.balance + s.spent := by
  unfold runAgentPipeline
  cases hGate : PolicyGate cfg (llm prompt) token with
  | error _ => exact ⟨hInv, rfl⟩
  | ok va => exact ⟨ai_ledger_bounds_preserved cfg va s hInv, ai_ledger_conservation cfg va s⟩

structure CandidateLemma (Proof : Type) where
  label : String
  proof : Proof
  deriving DecidableEq, Repr

def cegisVerify {Goal Proof : Type}
    (aiSynth : Goal → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool) (g : Goal) : Bool :=
  (aiSynth g).any (fun cand => wall2Check g cand.proof)

def cegisLoop {Goal Proof Cex : Type}
    (aiSynthRound : Goal → List Cex → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool) (cexOracle : Goal → List Cex → Cex) :
    Nat → Goal → List Cex → Bool
  | 0, _, _ => false
  | fuel + 1, g, cexs =>
    if (aiSynthRound g cexs).any (fun cand => wall2Check g cand.proof) then true
    else cegisLoop aiSynthRound wall2Check cexOracle fuel g (cexOracle g cexs :: cexs)

/-- Single-round AI CEGIS zero-circular-trust soundness. -/
theorem ai_cegis_zero_circular_trust {Goal Proof : Type} (Holds : Goal → Prop)
    (aiSynth : Goal → List (CandidateLemma Proof)) (wall2Check : Goal → Proof → Bool)
    (hSound : ∀ g p, wall2Check g p = true → Holds g) (g : Goal)
    (hOk : cegisVerify aiSynth wall2Check g = true) : Holds g := by
  unfold cegisVerify at hOk
  rw [List.any_eq_true] at hOk
  rcases hOk with ⟨cand, _, hCheck⟩
  exact hSound g cand.proof hCheck

/-- Multi-round AI CEGIS loop zero-circular-trust soundness. -/
theorem ai_cegis_loop_zero_circular_trust {Goal Proof Cex : Type} (Holds : Goal → Prop)
    (aiSynthRound : Goal → List Cex → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool) (cexOracle : Goal → List Cex → Cex)
    (hSound : ∀ g p, wall2Check g p = true → Holds g)
    (fuel : Nat) (g : Goal) (cexs : List Cex)
    (hOk : cegisLoop aiSynthRound wall2Check cexOracle fuel g cexs = true) : Holds g := by
  induction fuel generalizing cexs with
  | zero => simp [cegisLoop] at hOk
  | succ n ih =>
    unfold cegisLoop at hOk
    split at hOk
    · rename_i hAny
      rw [List.any_eq_true] at hAny
      rcases hAny with ⟨cand, _, hCheck⟩
      exact hSound g cand.proof hCheck
    · exact ih (cexOracle g cexs :: cexs) hOk

end Gift.StdAi
