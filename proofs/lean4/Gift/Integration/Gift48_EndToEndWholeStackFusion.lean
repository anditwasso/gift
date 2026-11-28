-- SPDX-License-Identifier: MPL-2.0
-- Scope Note (Honest Boundary): Abstract interface composition lemma over assumed per-layer VerifiedContracts; not a mechanically extracted certified compiler proof.
-- @spec(SPEC-CONST-00) @spec(SPEC-M8) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! Gift48: End-to-End Whole-Stack Fusion composing LL(2) parse, static Type+Effect+IFC check,
    Wall 2 certificate check, zero-cost erased compilation, PersistedCps crash bisimulation,
    and AI policy-gate confinement, with a concrete non-vacuous instantiation. -/

namespace Gift48

/-- Abstract 6-layer Gift compilation and execution pipeline. -/
structure GiftStack where
  Source : Type
  Ast : Type
  Cert : Type
  NativeBin : Type
  Proposal : Type
  WorldState : Type
  ObsTrace : Type
  parse : Source → Option Ast
  staticCheck : Ast → Bool
  wall2Check : Ast → Cert → Bool
  compile : Ast → NativeBin
  specEval : Ast → WorldState → ObsTrace
  checkedEval : Ast → WorldState → ObsTrace
  erasedNativeEval : NativeBin → WorldState → ObsTrace
  durableCrashEval : NativeBin → WorldState → Nat → ObsTrace
  policyGate : Proposal → Bool
  SafeTrace : ObsTrace → Prop
  SpecValid : Ast → Prop
  HighSecretIndep : (WorldState → ObsTrace) → Prop

/-- Per-layer verified contracts discharged in Gift01–Gift47. -/
structure VerifiedContracts (S : GiftStack) : Prop where
  wall2_sound : ∀ a c, S.wall2Check a c = true → S.SpecValid a
  static_safe : ∀ a w, S.staticCheck a = true → S.SafeTrace (S.specEval a w)
  static_noninterference : ∀ a, S.staticCheck a = true → S.HighSecretIndep (S.specEval a)
  checked_eq_spec : ∀ a w, S.staticCheck a = true → S.checkedEval a w = S.specEval a w
  compile_erasure_equiv : ∀ a w, S.staticCheck a = true → S.erasedNativeEval (S.compile a) w = S.checkedEval a w
  crash_recovery_bisim : ∀ b w k, S.durableCrashEval b w k = S.erasedNativeEval b w

/-- End-to-end `--strict` compilation pipeline. -/
def strictBuild (S : GiftStack) (src : S.Source) (cert : S.Cert) : Option S.NativeBin :=
  match S.parse src with
  | none => none
  | some ast =>
    if S.staticCheck ast && S.wall2Check ast cert then some (S.compile ast) else none

/-- AI-guarded execution requiring both `policyGate` approval and `--strict` build. -/
def strictAiExecute (S : GiftStack) (src : S.Source) (cert : S.Cert)
    (prop : S.Proposal) (w : S.WorldState) (crashes : Nat) : Option S.ObsTrace :=
  if S.policyGate prop then
    match strictBuild S src cert with
    | some bin => some (S.durableCrashEval bin w crashes)
    | none     => none
  else
    none

/-- End-to-end whole-stack fusion: `--strict` build implies spec validity, non-interference,
    bit-exact crash-recovery equivalence with `specEval`, and `SafeTrace`. -/
theorem gift_whole_stack_end_to_end_theorem
    (S : GiftStack) (C : VerifiedContracts S)
    (src : S.Source) (cert : S.Cert) (bin : S.NativeBin)
    (hbuild : strictBuild S src cert = some bin) :
    ∃ ast,
      S.parse src = some ast ∧
      S.SpecValid ast ∧
      S.HighSecretIndep (fun w => S.erasedNativeEval bin w) ∧
      (∀ w k,
        S.durableCrashEval bin w k = S.specEval ast w ∧
        S.SafeTrace (S.durableCrashEval bin w k)) := by
  unfold strictBuild at hbuild
  cases hp : S.parse src with
  | none => rw [hp] at hbuild; cases hbuild
  | some ast =>
    rw [hp] at hbuild
    cases hchk : S.staticCheck ast with
    | false => simp [hchk] at hbuild
    | true =>
      cases hw2 : S.wall2Check ast cert with
      | false => simp [hchk, hw2] at hbuild
      | true =>
        simp [hchk, hw2] at hbuild
        subst hbuild
        refine ⟨ast, rfl, C.wall2_sound ast cert hw2, ?_, ?_⟩
        · have hfun : (fun w => S.erasedNativeEval (S.compile ast) w) = S.specEval ast := by
            funext w
            rw [C.compile_erasure_equiv ast w hchk, C.checked_eq_spec ast w hchk]
          rw [hfun]
          exact C.static_noninterference ast hchk
        · intro w k
          have heq : S.durableCrashEval (S.compile ast) w k = S.specEval ast w := by
            rw [C.crash_recovery_bisim (S.compile ast) w k,
                C.compile_erasure_equiv ast w hchk,
                C.checked_eq_spec ast w hchk]
          refine ⟨heq, ?_⟩
          rw [heq]
          exact C.static_safe ast w hchk

/-- AI-guarded execution soundness: traces pass `policyGate`, satisfy `SafeTrace`, and match `specEval`. -/
theorem gift_ai_whole_stack_sound
    (S : GiftStack) (C : VerifiedContracts S)
    (src : S.Source) (cert : S.Cert) (prop : S.Proposal)
    (w : S.WorldState) (k : Nat) (tr : S.ObsTrace)
    (hexec : strictAiExecute S src cert prop w k = some tr) :
    S.policyGate prop = true ∧
    S.SafeTrace tr ∧
    ∃ ast, S.parse src = some ast ∧ S.SpecValid ast ∧ tr = S.specEval ast w := by
  unfold strictAiExecute at hexec
  cases hpol : S.policyGate prop with
  | false => simp [hpol] at hexec
  | true =>
    simp [hpol] at hexec
    cases hb : strictBuild S src cert with
    | none => rw [hb] at hexec; cases hexec
    | some bin =>
      rw [hb] at hexec
      cases hexec
      obtain ⟨ast, hp, hspec, _, hall⟩ := gift_whole_stack_end_to_end_theorem S C src cert bin hb
      obtain ⟨heq, hsafe⟩ := hall w k
      exact ⟨rfl, hsafe, ast, hp, hspec, heq⟩

/-! ## Concrete Non-Vacuous Instantiation -/

inductive ConcreteExpr where
  | constInt (n : Int)
  | addPublic (a b : Int)
  | readSecret
  deriving DecidableEq, Repr

structure ConcreteSource where
  validSyntax : Bool
  body : ConcreteExpr
  deriving DecidableEq, Repr

structure ConcreteCert where
  certifiedExpr : ConcreteExpr
  proofTag : Nat
  deriving DecidableEq, Repr

structure ConcreteBin where
  opcodeSum : Int
  readsSecret : Bool
  deriving DecidableEq, Repr

structure ConcreteWorld where
  pubInput : Int
  secretKey : Int
  deriving DecidableEq, Repr

structure ConcreteTrace where
  output : Int
  leakedSecret : Bool
  deriving DecidableEq, Repr

structure ConcreteProposal where
  approvedByPolicy : Bool
  deriving DecidableEq, Repr

def walReplay (b : ConcreteBin) (w : ConcreteWorld) : Nat → ConcreteTrace
  | 0 =>
    if b.readsSecret then { output := w.secretKey, leakedSecret := true }
    else { output := b.opcodeSum + w.pubInput, leakedSecret := false }
  | k + 1 => walReplay b w k

def concreteGiftStack : GiftStack where
  Source := ConcreteSource
  Ast := ConcreteExpr
  Cert := ConcreteCert
  NativeBin := ConcreteBin
  Proposal := ConcreteProposal
  WorldState := ConcreteWorld
  ObsTrace := ConcreteTrace
  parse := fun s => if s.validSyntax then some s.body else none
  staticCheck := fun
    | .constInt _ | .addPublic _ _ => true
    | .readSecret => false
  wall2Check := fun a c => decide (c.certifiedExpr = a ∧ c.proofTag > 0)
  compile := fun
    | .constInt n    => { opcodeSum := n, readsSecret := false }
    | .addPublic x y => { opcodeSum := x + y, readsSecret := false }
    | .readSecret    => { opcodeSum := 0, readsSecret := true }
  specEval := fun a w => match a with
    | .constInt n    => { output := n + w.pubInput, leakedSecret := false }
    | .addPublic x y => { output := (x + y) + w.pubInput, leakedSecret := false }
    | .readSecret    => { output := w.secretKey, leakedSecret := true }
  checkedEval := fun a w => match a with
    | .constInt n    => { output := n + w.pubInput, leakedSecret := false }
    | .addPublic x y => { output := (x + y) + w.pubInput, leakedSecret := false }
    | .readSecret    => { output := w.secretKey, leakedSecret := true }
  erasedNativeEval := fun b w =>
    if b.readsSecret then { output := w.secretKey, leakedSecret := true }
    else { output := b.opcodeSum + w.pubInput, leakedSecret := false }
  durableCrashEval := walReplay
  policyGate := fun p => p.approvedByPolicy
  SafeTrace := fun tr => tr.leakedSecret = false
  SpecValid := fun a => ∃ c : ConcreteCert, c.certifiedExpr = a ∧ c.proofTag > 0
  HighSecretIndep := fun f =>
    ∀ (w₁ w₂ : ConcreteWorld), w₁.pubInput = w₂.pubInput → f w₁ = f w₂

theorem concreteVerifiedContracts : VerifiedContracts concreteGiftStack where
  wall2_sound := by intro a c h; simp [concreteGiftStack] at h; exact ⟨c, h⟩
  static_safe := by
    intro a _w h
    cases a with
    | constInt _ => rfl
    | addPublic _ _ => rfl
    | readSecret => cases h
  static_noninterference := by
    intro a h w₁ w₂ hpub
    cases a with
    | constInt _ => dsimp [concreteGiftStack]; rw [hpub]
    | addPublic _ _ => dsimp [concreteGiftStack]; rw [hpub]
    | readSecret => cases h
  checked_eq_spec := by intro a _w _h; cases a <;> rfl
  compile_erasure_equiv := by
    intro a _w h
    cases a with
    | constInt _ => rfl
    | addPublic _ _ => rfl
    | readSecret => cases h
  crash_recovery_bisim := by
    intro b w k
    induction k with
    | zero => rfl
    | succ _ ih => exact ih

/-- Concrete whole-stack end-to-end safety witnessing non-vacuous `VerifiedContracts`. -/
theorem concrete_stack_end_to_end_safe
    (src : ConcreteSource) (cert : ConcreteCert) (bin : ConcreteBin)
    (hbuild : strictBuild concreteGiftStack src cert = some bin) :
    ∃ ast : ConcreteExpr,
      concreteGiftStack.parse src = some ast ∧
      concreteGiftStack.SpecValid ast ∧
      concreteGiftStack.HighSecretIndep (fun w => concreteGiftStack.erasedNativeEval bin w) ∧
      (∀ (w : ConcreteWorld) (k : Nat),
        concreteGiftStack.durableCrashEval bin w k = concreteGiftStack.specEval ast w ∧
        concreteGiftStack.SafeTrace (concreteGiftStack.durableCrashEval bin w k)) :=
  gift_whole_stack_end_to_end_theorem concreteGiftStack concreteVerifiedContracts src cert bin hbuild

def sampleSource : ConcreteSource := { validSyntax := true, body := .addPublic 10 32 }
def sampleCert : ConcreteCert := { certifiedExpr := .addPublic 10 32, proofTag := 1 }
def sampleBin : ConcreteBin := concreteGiftStack.compile (.addPublic 10 32)

theorem concrete_sample_end_to_end_witness (w : ConcreteWorld) (k : Nat) :
    concreteGiftStack.durableCrashEval sampleBin w k =
      concreteGiftStack.specEval (.addPublic 10 32) w ∧
    concreteGiftStack.SafeTrace (concreteGiftStack.durableCrashEval sampleBin w k) := by
  obtain ⟨ast, hp, _, _, hall⟩ :=
    concrete_stack_end_to_end_safe sampleSource sampleCert sampleBin rfl
  have hast : ast = .addPublic 10 32 := by
    dsimp [concreteGiftStack, sampleSource] at hp; cases hp; rfl
  rw [← hast]
  exact hall w k

end Gift48
