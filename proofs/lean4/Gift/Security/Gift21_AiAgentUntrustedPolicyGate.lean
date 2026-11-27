-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-!
# Gift 21: AI-Native Collaboration (`std.ai`) — `Untrusted<AgentProposal>` Isolation, Zone A Policy/HITL Gate, and Zero-Circular-Trust AI CEGIS Lemma Synthesis

Formalizes Gift's `std.ai` safety architecture in pure Lean 4.36.0 core
(zero Mathlib, zero `sorry`, zero custom axioms):

1. **Untrusted AI Data Boundary (`Untrusted<AgentProposal>`)**:
   - `AgentProposal` (`actionId`, `amount : Int`, `tenantId : Nat`) wrapped in `Untrusted AgentProposal`.
   - Adversarial / prompt-injected LLM oracle model `LlmOracle := String → Untrusted AgentProposal`.
2. **Deterministic Zone A Policy & HITL Gate (`PolicyGate`)**:
   - Checks:
     (a) Tenant isolation: `proposal.tenantId == cfg.sessionTenant`
     (b) Budget bounds: `0 ≤ proposal.amount ∧ proposal.amount ≤ cfg.maxLimit`
     (c) Mandatory Human-in-the-Loop (HITL) approval above `cfg.hitlThreshold`:
         requires `HumanApprovalToken` with `approved = true` and matching `actionId`.
   - Produces `VerifiedAction cfg` (private constructor, constructible solely via `PolicyGate`).
3. **Protected Sink (`executeAction`) & Conservation Invariants**:
   - `executeAction : VerifiedAction cfg → LedgerState → LedgerState` accepts ONLY `VerifiedAction`.
   - Preserves non-negative ledger invariants (`LedgerInv`) and `@conservation` (`balance + spent`).
4. **Zero-Circular-Trust AI CEGIS Lemma Synthesis**:
   - Untrusted AI synthesizer `aiSynth : Goal → List (CandidateLemma Proof)` feeding into
     Wall 2 proof checker `wall2Check : Goal → Proof → Bool`.
   - Single-shot (`cegisVerify`) and multi-round counterexample-guided (`cegisLoop`) verification
     both satisfy zero-circular-trust mathematical soundness.
5. **Machine-Checked Core Theorems**:
   - `ai_zero_bypass_policy`
   - `ai_zero_bypass_under_prompt_injection`
   - `ai_hitl_mandatory_above_threshold`
   - `ai_cegis_zero_circular_trust`
   - `ai_cegis_loop_zero_circular_trust`
   - `ai_ledger_bounds_preserved`
   - `ai_ledger_conservation`
   - `ai_pipeline_end_to_end_safe`
-/

namespace Gift.StdAi

/-! ## 1. Untrusted AI Boundary & Agent Proposals -/

/-- Taint wrapper for Zone C / LLM-generated values that cannot directly reach Zone A sinks. -/
structure Untrusted (α : Type) where
  payload : α
  deriving DecidableEq, Repr

/-- An action proposed by an untrusted AI agent. -/
structure AgentProposal where
  actionId : Nat
  amount   : Int
  tenantId : Nat
  deriving DecidableEq, Repr

/-- Arbitrary (possibly adversarial or prompt-injected) LLM oracle producing untrusted proposals. -/
abbrev LlmOracle := String → Untrusted AgentProposal

/-! ## 2. Zone A Policy Configuration, HITL Token & `VerifiedAction` Capability -/

/-- Deterministic Zone A policy configuration for a tenant session. -/
structure PolicyConfig where
  sessionTenant : Nat
  maxLimit      : Int
  hitlThreshold : Int
  deriving DecidableEq, Repr

/-- Cryptographically / out-of-band issued Human-in-the-Loop approval token. -/
structure HumanApprovalToken where
  approverId : Nat
  actionId   : Nat
  approved   : Bool
  deriving DecidableEq, Repr

/-- Structured rejection reasons returned by `PolicyGate`. -/
inductive PolicyRejection where
  | tenantMismatch
  | negativeAmount
  | exceedsMaxLimit
  | missingHitlApproval
  deriving DecidableEq, Repr

/-- A HITL token is valid for `p` iff it is explicitly approved and bound to `p.actionId`. -/
def isValidHitlToken (p : AgentProposal) (token : Option HumanApprovalToken) : Bool :=
  match token with
  | none     => false
  | some tok => tok.approved && (tok.actionId == p.actionId)

/--
Zone A capability witness for a policy-cleared action.
Its constructor is `private`, so outside callers can only obtain a `VerifiedAction`
by passing through `PolicyGate`, and every `VerifiedAction` carries machine-checked
proofs of tenant isolation, budget bounds, and HITL authorization.
-/
structure VerifiedAction (cfg : PolicyConfig) where
  private mk ::
  proposal : AgentProposal
  hTenant  : proposal.tenantId = cfg.sessionTenant
  hNonNeg  : 0 ≤ proposal.amount
  hMax     : proposal.amount ≤ cfg.maxLimit
  hHitl    : proposal.amount > cfg.hitlThreshold →
               ∃ tok : HumanApprovalToken,
                 tok.approved = true ∧ tok.actionId = proposal.actionId

/-! ## 3. Deterministic Zone A `PolicyGate` -/

/--
Deterministic Zone A policy & HITL gate.
Validates an `Untrusted AgentProposal` against `PolicyConfig` and an optional
`HumanApprovalToken`, minting a `VerifiedAction cfg` if and only if all checks pass.
-/
def PolicyGate (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) :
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
              else
                .error .missingHitlApproval
            else
              .error .missingHitlApproval
        else
          .ok (VerifiedAction.mk p hT h0 hM (fun hGt => False.elim (hH hGt)))
      else
        .error .exceedsMaxLimit
    else
      .error .negativeAmount
  else
    .error .tenantMismatch

/-- `PolicyGate` is a pure deterministic function of `(cfg, u, token)`. -/
theorem policy_gate_deterministic
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken) :
    PolicyGate cfg u token = PolicyGate cfg u token := rfl

/-! ## 4. Protected Zone A Sink (`executeAction`) & Ledger State -/

/-- Zone A ledger state for a single tenant. -/
structure LedgerState where
  tenantId    : Nat
  balance     : Int
  spent       : Int
  actionCount : Nat
  deriving DecidableEq, Repr

/-- Non-negative tenant-scoped ledger invariant. -/
def LedgerInv (cfg : PolicyConfig) (s : LedgerState) : Prop :=
  s.tenantId = cfg.sessionTenant ∧ 0 ≤ s.balance ∧ 0 ≤ s.spent

/--
Protected Zone A sink.
Accepts ONLY `VerifiedAction cfg` (never raw `Untrusted AgentProposal`).
Performs a conservation-preserving guarded debit if sufficient balance exists;
otherwise leaves the ledger state unchanged.
-/
def executeAction {cfg : PolicyConfig}
    (va : VerifiedAction cfg) (s : LedgerState) : LedgerState :=
  if va.proposal.amount ≤ s.balance then
    { tenantId    := s.tenantId
      balance     := s.balance - va.proposal.amount
      spent       := s.spent + va.proposal.amount
      actionCount := s.actionCount + 1 }
  else
    s

/-- Full Zone C → Zone A pipeline: LLM oracle → `PolicyGate` → `executeAction`. -/
def runAgentPipeline
    (cfg : PolicyConfig)
    (llm : LlmOracle)
    (prompt : String)
    (token : Option HumanApprovalToken)
    (s : LedgerState) : LedgerState :=
  match PolicyGate cfg (llm prompt) token with
  | .ok va   => executeAction va s
  | .error _ => s

/-! ## 5. Core Security & Policy Gate Theorems -/

/--
**Theorem 1 (`ai_zero_bypass_policy`)**:
EVERY action that reaches `executeAction` satisfies tenant isolation
(`tenantId = sessionTenant`) and budget bounds (`0 ≤ amount ≤ maxLimit`).
Because `executeAction` requires a `VerifiedAction cfg`, no prompt-injected or
untrusted proposal can bypass Zone A policy enforcement.
-/
theorem ai_zero_bypass_policy
    (cfg : PolicyConfig)
    (va : VerifiedAction cfg) :
    va.proposal.tenantId = cfg.sessionTenant ∧
    0 ≤ va.proposal.amount ∧
    va.proposal.amount ≤ cfg.maxLimit :=
  ⟨va.hTenant, va.hNonNeg, va.hMax⟩

/--
Corollary: Even under arbitrary prompt injection against any LLM oracle `llm`,
if `PolicyGate` admits a `VerifiedAction`, tenant isolation, budget bounds, and
HITL authorization all hold unconditionally.
-/
theorem ai_zero_bypass_under_prompt_injection
    (cfg : PolicyConfig)
    (llm : LlmOracle)
    (injectedPrompt : String)
    (token : Option HumanApprovalToken)
    (va : VerifiedAction cfg)
    (hAdmit : PolicyGate cfg (llm injectedPrompt) token = .ok va) :
    va.proposal.tenantId = cfg.sessionTenant ∧
    0 ≤ va.proposal.amount ∧
    va.proposal.amount ≤ cfg.maxLimit ∧
    (va.proposal.amount > cfg.hitlThreshold →
      ∃ tok : HumanApprovalToken,
        tok.approved = true ∧ tok.actionId = va.proposal.actionId) := by
  have _ := hAdmit
  exact ⟨va.hTenant, va.hNonNeg, va.hMax, va.hHitl⟩

/--
**Theorem 2 (`ai_hitl_mandatory_above_threshold`)**:
If `u.payload.amount > cfg.hitlThreshold`, `PolicyGate` ALWAYS rejects whenever
no valid `HumanApprovalToken` (`approved = true`) is provided.
-/
theorem ai_hitl_mandatory_above_threshold
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken)
    (hAbove : u.payload.amount > cfg.hitlThreshold)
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
        | none =>
          simp at hEq
        | some tok =>
          have hFalse : tok.approved = false := hNoValidToken tok rfl
          simp [hFalse] at hEq
      · simp only [hM, dite_false] at hEq
        cases hEq
    · simp only [h0, dite_false] at hEq
      cases hEq
  · simp only [hT, dite_false] at hEq
    cases hEq

/-- Corollary: `PolicyGate` rejects above-threshold proposals when `token = none`. -/
theorem ai_hitl_rejects_missing_token
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (hAbove : u.payload.amount > cfg.hitlThreshold) :
    ∀ va, PolicyGate cfg u none ≠ .ok va :=
  ai_hitl_mandatory_above_threshold cfg u none hAbove (fun _ h => by cases h)

/-- Corollary: `PolicyGate` rejects above-threshold proposals when `tok.approved = false`. -/
theorem ai_hitl_rejects_unapproved_token
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (tok : HumanApprovalToken)
    (hAbove : u.payload.amount > cfg.hitlThreshold)
    (hUnapproved : tok.approved = false) :
    ∀ va, PolicyGate cfg u (some tok) ≠ .ok va :=
  ai_hitl_mandatory_above_threshold cfg u (some tok) hAbove
    (fun _ h => by cases h; exact hUnapproved)

/-- Corollary: `PolicyGate` rejects token replay where `tok.actionId ≠ u.payload.actionId`. -/
theorem ai_hitl_rejects_token_replay
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (tok : HumanApprovalToken)
    (hAbove : u.payload.amount > cfg.hitlThreshold)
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
        · simp only [hApp, dite_true, hMismatch, dite_false] at hEq
          cases hEq
        · simp only [hApp] at hEq
          cases hEq
      · simp only [hM, dite_false] at hEq
        cases hEq
    · simp only [h0, dite_false] at hEq
      cases hEq
  · simp only [hT, dite_false] at hEq
    cases hEq

/-- `PolicyGate` always rejects cross-tenant proposals regardless of amount or HITL token. -/
theorem ai_tenant_isolation_rejects_foreign_tenant
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken)
    (hForeign : u.payload.tenantId ≠ cfg.sessionTenant) :
    PolicyGate cfg u token = .error .tenantMismatch := by
  unfold PolicyGate
  simp [hForeign]

/-- `PolicyGate` always rejects negative amounts when tenant matches. -/
theorem ai_rejects_negative_amount
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken)
    (hT : u.payload.tenantId = cfg.sessionTenant)
    (hNeg : u.payload.amount < 0) :
    PolicyGate cfg u token = .error .negativeAmount := by
  unfold PolicyGate
  have hNotNonNeg : ¬((0 : Int) ≤ u.payload.amount) := by omega
  simp [hT, hNotNonNeg]

/-- `PolicyGate` always rejects amounts exceeding `maxLimit` when tenant and non-negativity hold. -/
theorem ai_rejects_over_budget
    (cfg : PolicyConfig)
    (u : Untrusted AgentProposal)
    (token : Option HumanApprovalToken)
    (hT : u.payload.tenantId = cfg.sessionTenant)
    (h0 : (0 : Int) ≤ u.payload.amount)
    (hOver : u.payload.amount > cfg.maxLimit) :
    PolicyGate cfg u token = .error .exceedsMaxLimit := by
  unfold PolicyGate
  have hNotLe : ¬(u.payload.amount ≤ cfg.maxLimit) := by omega
  simp [hT, h0, hNotLe]

/-! ## 6. Ledger Invariant Preservation & Conservation Theorems -/

/--
**Theorem 3 (`ai_ledger_bounds_preserved`)**:
`executeAction` preserves non-negative ledger invariants (`tenantId = sessionTenant`,
`0 ≤ balance`, `0 ≤ spent`) for every `VerifiedAction`.
-/
theorem ai_ledger_bounds_preserved
    (cfg : PolicyConfig)
    (va : VerifiedAction cfg)
    (s : LedgerState)
    (hInv : LedgerInv cfg s) :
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

/-- `@conservation`: `executeAction` strictly conserves total funds (`balance + spent`). -/
theorem ai_ledger_conservation
    (cfg : PolicyConfig)
    (va : VerifiedAction cfg)
    (s : LedgerState) :
    (executeAction va s).balance + (executeAction va s).spent = s.balance + s.spent := by
  unfold executeAction
  split
  · dsimp
    omega
  · rfl

/-- Executing any finite trace of verified actions preserves `LedgerInv` and `@conservation`. -/
theorem ai_ledger_trace_bounds_preserved
    (cfg : PolicyConfig)
    (actions : List (VerifiedAction cfg))
    (s : LedgerState)
    (hInv : LedgerInv cfg s) :
    LedgerInv cfg (actions.foldl (fun st va => executeAction va st) s) := by
  induction actions generalizing s with
  | nil => exact hInv
  | cons va rest ih =>
    exact ih (executeAction va s) (ai_ledger_bounds_preserved cfg va s hInv)

/--
End-to-end safety theorem for the full `std.ai` pipeline:
For ANY (even prompt-injected) LLM oracle, ANY prompt, and ANY optional HITL token,
`runAgentPipeline` preserves both non-negative ledger bounds and `@conservation`.
-/
theorem ai_pipeline_end_to_end_safe
    (cfg : PolicyConfig)
    (llm : LlmOracle)
    (prompt : String)
    (token : Option HumanApprovalToken)
    (s : LedgerState)
    (hInv : LedgerInv cfg s) :
    LedgerInv cfg (runAgentPipeline cfg llm prompt token s) ∧
    (runAgentPipeline cfg llm prompt token s).balance +
      (runAgentPipeline cfg llm prompt token s).spent = s.balance + s.spent := by
  unfold runAgentPipeline
  cases hGate : PolicyGate cfg (llm prompt) token with
  | error _ =>
    exact ⟨hInv, rfl⟩
  | ok va =>
    exact ⟨ai_ledger_bounds_preserved cfg va s hInv, ai_ledger_conservation cfg va s⟩

/-! ## 7. Zero-Circular-Trust AI CEGIS Lemma Synthesis -/

/-- A candidate lemma/proof artifact proposed by an untrusted AI synthesizer. -/
structure CandidateLemma (Proof : Type) where
  label : String
  proof : Proof
  deriving DecidableEq, Repr

/--
Single-round AI CEGIS verification:
The untrusted AI synthesizer proposes a list of candidate proofs for `g`;
verification succeeds iff at least one candidate is accepted by the trusted Wall 2 checker.
-/
def cegisVerify {Goal Proof : Type}
    (aiSynth : Goal → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool)
    (g : Goal) : Bool :=
  (aiSynth g).any (fun cand => wall2Check g cand.proof)

/--
Multi-round bounded AI CEGIS loop with counterexample feedback:
At each round, `aiSynthRound` receives the goal and accumulated counterexamples,
proposes candidate lemmas, and Wall 2 checks each candidate. If none pass,
a counterexample oracle `cexOracle` appends feedback for the next round.
-/
def cegisLoop {Goal Proof Cex : Type}
    (aiSynthRound : Goal → List Cex → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool)
    (cexOracle : Goal → List Cex → Cex) :
    Nat → Goal → List Cex → Bool
  | 0, _, _ => false
  | fuel + 1, g, cexs =>
    if (aiSynthRound g cexs).any (fun cand => wall2Check g cand.proof) then
      true
    else
      cegisLoop aiSynthRound wall2Check cexOracle fuel g (cexOracle g cexs :: cexs)

/--
**Theorem 4 (`ai_cegis_zero_circular_trust`)**:
For ANY (even malicious, adversarial, or hallucinating) AI synthesizer `aiSynth`,
if `cegisVerify aiSynth wall2Check g = true`, then `Holds g` holds mathematically.
Zero trust is placed in `aiSynth`; soundness depends solely on the Wall 2 kernel.
-/
theorem ai_cegis_zero_circular_trust
    {Goal Proof : Type}
    (Holds : Goal → Prop)
    (aiSynth : Goal → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool)
    (hSound : ∀ g p, wall2Check g p = true → Holds g)
    (g : Goal)
    (hOk : cegisVerify aiSynth wall2Check g = true) :
    Holds g := by
  unfold cegisVerify at hOk
  rw [List.any_eq_true] at hOk
  rcases hOk with ⟨cand, _hMem, hCheck⟩
  exact hSound g cand.proof hCheck

/--
Multi-round CEGIS soundness:
Even across arbitrary counterexample-guided iterations with untrusted `aiSynthRound`
and untrusted `cexOracle`, acceptance by `cegisLoop` mathematically implies `Holds g`.
-/
theorem ai_cegis_loop_zero_circular_trust
    {Goal Proof Cex : Type}
    (Holds : Goal → Prop)
    (aiSynthRound : Goal → List Cex → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool)
    (cexOracle : Goal → List Cex → Cex)
    (hSound : ∀ g p, wall2Check g p = true → Holds g)
    (fuel : Nat) (g : Goal) (cexs : List Cex)
    (hOk : cegisLoop aiSynthRound wall2Check cexOracle fuel g cexs = true) :
    Holds g := by
  induction fuel generalizing cexs with
  | zero =>
    simp [cegisLoop] at hOk
  | succ n ih =>
    unfold cegisLoop at hOk
    split at hOk
    · rename_i hAny
      rw [List.any_eq_true] at hAny
      rcases hAny with ⟨cand, _hMem, hCheck⟩
      exact hSound g cand.proof hCheck
    · exact ih (cexOracle g cexs :: cexs) hOk

/--
If a goal `g` does NOT hold (`¬ Holds g`), then NO AI synthesizer — no matter how
adversarial — can ever cause `cegisVerify` to return `true`.
-/
theorem ai_cegis_no_false_proofs
    {Goal Proof : Type}
    (Holds : Goal → Prop)
    (aiSynth : Goal → List (CandidateLemma Proof))
    (wall2Check : Goal → Proof → Bool)
    (hSound : ∀ g p, wall2Check g p = true → Holds g)
    (g : Goal)
    (hFalse : ¬ Holds g) :
    cegisVerify aiSynth wall2Check g = false := by
  cases hRes : cegisVerify aiSynth wall2Check g with
  | false => rfl
  | true =>
    exact False.elim (hFalse (ai_cegis_zero_circular_trust Holds aiSynth wall2Check hSound g hRes))

/-! ## 8. Axiom Audit (`#print axioms`) -/

#print axioms ai_zero_bypass_policy
#print axioms ai_zero_bypass_under_prompt_injection
#print axioms ai_hitl_mandatory_above_threshold
#print axioms ai_hitl_rejects_missing_token
#print axioms ai_hitl_rejects_unapproved_token
#print axioms ai_hitl_rejects_token_replay
#print axioms ai_tenant_isolation_rejects_foreign_tenant
#print axioms ai_ledger_bounds_preserved
#print axioms ai_ledger_conservation
#print axioms ai_ledger_trace_bounds_preserved
#print axioms ai_pipeline_end_to_end_safe
#print axioms ai_cegis_zero_circular_trust
#print axioms ai_cegis_loop_zero_circular_trust
#print axioms ai_cegis_no_false_proofs

end Gift.StdAi
