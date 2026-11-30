/-
  Gift Core v1.0 L1 Formal Proofs — Multi-Hop Diamond Call-Graph Transitive Capability Attenuation,
  Unconditional `!Escape(C)` Closure Isolation, Transitive TestOnly / Whitebox Module-Graph Isolation,
  Operational Two-Stage Wheeler DDC Backdoor Detection, and Star-11 + TCB Island DAG Acyclicity.
  Proof Tier: Level 1 (Abstract Specification Model; aligns with 08 & 09).
  Strictly: autoImplicit = false, warningAsError = true, 0 sorry, 0 custom axioms.
  Machine-checked on Lean 4.36.0.
-/
set_option autoImplicit false

namespace Gift.V1.ToolchainCapsAndDDC

/-! ## 1. Bitwise Capability Subset Lattice & Multi-Hop Diamond Call-Graph Attenuation -/

abbrev EffSet := Nat

def effSubset (a b : EffSet) : Prop := (a &&& b) = a

theorem effSubset_refl (a : EffSet) : effSubset a a := Nat.and_self a

theorem effSubset_trans {a b c : EffSet} (hab : effSubset a b) (hbc : effSubset b c) :
    effSubset a c := by
  unfold effSubset at *
  calc a &&& c = (a &&& b) &&& c := by rw [hab]
    _ = a &&& (b &&& c) := Nat.and_assoc a b c
    _ = a &&& b := by rw [hbc]
    _ = a := hab

theorem effSubset_and_left (a b : EffSet) : effSubset (a &&& b) a := by
  unfold effSubset
  calc (a &&& b) &&& a = a &&& (b &&& a) := Nat.and_assoc a b a
    _ = a &&& (a &&& b) := by rw [Nat.and_comm b a]
    _ = (a &&& a) &&& b := (Nat.and_assoc a a b).symm
    _ = a &&& b := by rw [Nat.and_self]

theorem effSubset_and_right (a b : EffSet) : effSubset (a &&& b) b := by
  unfold effSubset
  rw [Nat.and_assoc, Nat.and_self]

structure PkgGraph (Pkg FnId : Type) where
  root       : Pkg
  rootBudget : EffSet
  edgeBudget : Pkg → Pkg → EffSet
  fnEffOwn   : Pkg → FnId → EffSet

/-- Inductively defined valid call paths enforcing `08` §4.3:
    1. `effOwn(c::f) ⊆ bP ∩ edgeBudget(p, c)`
    2. `effOwn(c::f) ∪ effArg ⊆ bP`
    3. Unconditional `!Escape(C)` for any non-pure capability closure (`effArg ≠ 0 → escapes = false`). -/
inductive CallPath {Pkg FnId : Type} (G : PkgGraph Pkg FnId) : Pkg → EffSet → Prop where
  | root : CallPath G G.root G.rootBudget
  | hop {p c : Pkg} {bP : EffSet} (f : FnId) (effArg : EffSet) (escapes : Bool) :
      CallPath G p bP →
      effSubset (G.fnEffOwn c f) (bP &&& G.edgeBudget p c) →
      effSubset (G.fnEffOwn c f ||| effArg) bP →
      (effArg ≠ 0 → escapes = false) →
      CallPath G c (bP &&& G.edgeBudget p c)

theorem callPath_bounded_by_root {Pkg FnId : Type} (G : PkgGraph Pkg FnId)
    {p : Pkg} {b : EffSet} (hp : CallPath G p b) :
    effSubset b G.rootBudget := by
  induction hp with
  | root => exact effSubset_refl _
  | hop _ _ _ _ _ _ _ ih => exact effSubset_trans (effSubset_and_left _ _) ih

/-- Diamond branch isolation: on `Root -> B -> C`, `C`'s path budget is strictly bounded by
    `rootBudget &&& edgeBudget Root B &&& edgeBudget B C`, independent of any high-privilege sibling `A`. -/
theorem diamond_branch_isolation {Pkg FnId : Type} (G : PkgGraph Pkg FnId)
    (bPkg cPkg : Pkg) (fB fC : FnId) (effArgB effArgC : EffSet)
    (hOwnB : effSubset (G.fnEffOwn bPkg fB) (G.rootBudget &&& G.edgeBudget G.root bPkg))
    (hTotB : effSubset (G.fnEffOwn bPkg fB ||| effArgB) G.rootBudget)
    (hOwnC : effSubset (G.fnEffOwn cPkg fC) ((G.rootBudget &&& G.edgeBudget G.root bPkg) &&& G.edgeBudget bPkg cPkg))
    (hTotC : effSubset (G.fnEffOwn cPkg fC ||| effArgC) (G.rootBudget &&& G.edgeBudget G.root bPkg)) :
    CallPath G cPkg ((G.rootBudget &&& G.edgeBudget G.root bPkg) &&& G.edgeBudget bPkg cPkg) ∧
    effSubset ((G.rootBudget &&& G.edgeBudget G.root bPkg) &&& G.edgeBudget bPkg cPkg) (G.edgeBudget bPkg cPkg) := by
  have hB : CallPath G bPkg (G.rootBudget &&& G.edgeBudget G.root bPkg) :=
    CallPath.hop fB effArgB false CallPath.root hOwnB hTotB (fun _ => rfl)
  have hC : CallPath G cPkg ((G.rootBudget &&& G.edgeBudget G.root bPkg) &&& G.edgeBudget bPkg cPkg) :=
    CallPath.hop fC effArgC false hB hOwnC hTotC (fun _ => rfl)
  exact ⟨hC, effSubset_and_right _ _⟩

/-! ## 2. Transitive `TestOnly` & Whitebox `*_test.gift` Module-Graph Isolation -/

inductive CompileDomain where
  | prodZoneA | prodZoneB | prodZoneC | testBlackBox | testWhiteBox
  deriving DecidableEq, Repr

def isProdDomain : CompileDomain → Bool
  | .prodZoneA | .prodZoneB | .prodZoneC => true
  | _ => false

inductive Reach {α : Type} (R : α → α → Prop) : α → α → Prop where
  | refl (x : α) : Reach R x x
  | step {x y z : α} : R x y → Reach R y z → Reach R x z

theorem prod_build_never_reaches_test_only {Mod : Type}
    (domain : Mod → CompileDomain) (imports : Mod → Mod → Prop)
    (hEdge : ∀ m n, isProdDomain (domain m) = true → imports m n → isProdDomain (domain n) = true)
    {entry target : Mod} (hProd : isProdDomain (domain entry) = true)
    (hReach : Reach imports entry target) :
    isProdDomain (domain target) = true := by
  induction hReach with
  | refl _ => exact hProd
  | step hImp _ ih => exact ih (hEdge _ _ hProd hImp)

theorem whitebox_zero_indegree_never_imported {Mod : Type}
    (domain : Mod → CompileDomain) (imports : Mod → Mod → Prop)
    (hNoIn : ∀ m n, domain n = .testWhiteBox → ¬ imports m n)
    {caller wb : Mod} (hNe : caller ≠ wb) (hWb : domain wb = .testWhiteBox) :
    ¬ Reach imports caller wb := by
  intro hR
  induction hR with
  | refl _ => exact hNe rfl
  | @step x y z hImp hRest ih =>
    cases hRest with
    | refl _ => exact hNoIn x y hWb hImp
    | step hImp2 hRest2 =>
      by_cases hyz : y = z
      · subst hyz; exact hNoIn x y hWb hImp
      · exact ih hyz hWb

/-! ## 3. Operational Two-Stage Wheeler DDC & Ken Thompson Backdoor Detection -/

structure CompSystem (Src Bin In Out : Type) where
  execBin  : Bin → In → Out
  runComp  : Bin → Src → Bin
  specBin  : Src → In → Out
  specComp : Src → Src → Bin

def Faithful {Src Bin In Out : Type} (S : CompSystem Src Bin In Out) (b : Bin) (s : Src) : Prop :=
  ∀ x : In, S.execBin b x = S.specBin s x

def FaithfulComp {Src Bin In Out : Type} (S : CompSystem Src Bin In Out) (b : Bin) (s_c : Src) : Prop :=
  ∀ s : Src, S.runComp b s = S.specComp s_c s

/-- Non-tautological Wheeler 2-Stage DDC Soundness:
    Allows heterogeneous `stage1A ≠ stage1B` (`rustc+LLVM` vs `rustc_codegen_cranelift`).
    If Path A is trusted (`FaithfulComp stage1A s_c`), `s_c` specifies a clean self-compiler,
    and Stage-2 outputs match bit-for-bit (`stage2A = stage2B`), then `stage2B` is guaranteed clean! -/
theorem wheeler_ddc_soundness {Src Bin In Out : Type} (S : CompSystem Src Bin In Out)
    (cTrusted cUntrusted : Bin) (s_c : Src)
    (hTrusted : FaithfulComp S (S.runComp cTrusted s_c) s_c)
    (hCleanSelf : Faithful S (S.specComp s_c s_c) s_c)
    (hStage2Eq : S.runComp (S.runComp cTrusted s_c) s_c = S.runComp (S.runComp cUntrusted s_c) s_c) :
    Faithful S (S.runComp (S.runComp cUntrusted s_c) s_c) s_c := by
  rw [← hStage2Eq, hTrusted s_c]
  exact hCleanSelf

/-- Ken Thompson Trusting-Trust Backdoor Detection (Contrapositive):
    Any observable semantic backdoor in `stage2B` MUST break Stage-2 SHA-256 equality! -/
theorem ken_thompson_backdoor_detected {Src Bin In Out Hash : Type}
    (S : CompSystem Src Bin In Out) (sha256 : Bin → Hash)
    (cTrusted cUntrusted : Bin) (s_c : Src)
    (hTrusted : FaithfulComp S (S.runComp cTrusted s_c) s_c)
    (hCleanSelf : Faithful S (S.specComp s_c s_c) s_c)
    (hBackdoor : ∃ x : In, S.execBin (S.runComp (S.runComp cUntrusted s_c) s_c) x ≠ S.specBin s_c x)
    (hCR : ∀ b1 b2, sha256 b1 = sha256 b2 → b1 = b2) :
    sha256 (S.runComp (S.runComp cTrusted s_c) s_c) ≠
    sha256 (S.runComp (S.runComp cUntrusted s_c) s_c) := by
  intro hHashEq
  have hBinEq := hCR _ _ hHashEq
  have hFaith := wheeler_ddc_soundness S cTrusted cUntrusted s_c hTrusted hCleanSelf hBinEq
  rcases hBackdoor with ⟨x, hx⟩
  exact hx (hFaith x)

/-- Six-way (2 paths × 3 heterogeneous hosts) DDC soundness from ONE trusted anchor `(h0, false)`. -/
theorem six_way_host_ddc_soundness {Src Bin In Out Hash : Type}
    (S : CompSystem Src Bin In Out) (sha256 : Bin → Hash)
    (stage2 : Fin 3 → Bool → Bin) (anchor : Bin) (s_c : Src)
    (hAnchorClean : Faithful S anchor s_c)
    (hAllMatch : ∀ (h : Fin 3) (isPathB : Bool), sha256 (stage2 h isPathB) = sha256 anchor)
    (hCR : ∀ b1 b2, sha256 b1 = sha256 b2 → b1 = b2) :
    ∀ (h : Fin 3) (isPathB : Bool), Faithful S (stage2 h isPathB) s_c := by
  intro h isPathB
  have hEq : stage2 h isPathB = anchor := hCR _ _ (hAllMatch h isPathB)
  rw [hEq]
  exact hAnchorClean

/-! ## 4. `Star-11` + 12 Microkernels + 3 Binaries DAG Acyclicity & TCB Isolation (`09` §2) -/

inductive WorkspaceUnit where
  | tcbCore | ir | syntax | typeck | mem | effect | verify
  | codegen | runtime | lsp | opsCore
  | mkDomain (i : Fin 12) | verdictMux
  | binGiftc | binGiftVerifier | binGiftOps
  deriving DecidableEq, Repr

def WorkspaceUnit.rank : WorkspaceUnit → Nat
  | .tcbCore | .ir => 0
  | .syntax | .mkDomain _ | .verdictMux => 1
  | .typeck | .mem | .effect | .verify => 2
  | .codegen | .runtime | .lsp | .opsCore => 3
  | .binGiftc | .binGiftVerifier | .binGiftOps => 4

def isTcbIsland : WorkspaceUnit → Bool
  | .tcbCore | .mkDomain _ | .verdictMux | .binGiftVerifier => true
  | _ => false

def wsDep : WorkspaceUnit → WorkspaceUnit → Bool
  | .syntax, .ir => true
  | .typeck, .ir | .typeck, .syntax => true
  | .mem, .ir | .mem, .syntax => true
  | .effect, .ir | .effect, .syntax => true
  | .verify, .ir | .verify, .syntax => true
  | .codegen, .ir | .codegen, .typeck | .codegen, .mem | .codegen, .effect | .codegen, .verify => true
  | .runtime, .ir => true
  | .lsp, .ir | .lsp, .syntax | .lsp, .typeck | .lsp, .mem | .lsp, .effect | .lsp, .verify => true
  | .opsCore, .ir | .opsCore, .syntax | .opsCore, .typeck => true
  | .mkDomain _, .tcbCore => true
  | .verdictMux, .tcbCore => true
  | .binGiftc, .ir | .binGiftc, .syntax | .binGiftc, .typeck | .binGiftc, .mem
  | .binGiftc, .effect | .binGiftc, .verify | .binGiftc, .codegen | .binGiftc, .runtime | .binGiftc, .lsp => true
  | .binGiftVerifier, .tcbCore | .binGiftVerifier, .mkDomain _ | .binGiftVerifier, .verdictMux => true
  | .binGiftOps, .opsCore | .binGiftOps, .ir | .binGiftOps, .syntax | .binGiftOps, .typeck => true
  | _, _ => false

theorem wsDep_strictly_decreases_rank (u v : WorkspaceUnit) (h : wsDep u v = true) :
    v.rank < u.rank := by
  cases u <;> cases v <;> simp [wsDep, WorkspaceUnit.rank] at h ⊢

inductive WsReach : WorkspaceUnit → WorkspaceUnit → Prop where
  | single {u v} : wsDep u v = true → WsReach u v
  | step {u v w} : wsDep u v = true → WsReach v w → WsReach u w

theorem wsReach_strictly_decreases_rank {u v : WorkspaceUnit} (h : WsReach u v) :
    v.rank < u.rank := by
  induction h with
  | single h1 => exact wsDep_strictly_decreases_rank _ _ h1
  | step h1 _ ih => exact Nat.lt_trans ih (wsDep_strictly_decreases_rank _ _ h1)

theorem star11_dag_acyclic (u : WorkspaceUnit) : ¬ WsReach u u := fun h =>
  Nat.lt_irrefl u.rank (wsReach_strictly_decreases_rank h)

theorem tcb_core_zero_out_degree (v : WorkspaceUnit) : wsDep .tcbCore v = false := by
  cases v <;> rfl

theorem non_tcb_never_reaches_tcb_island {u v : WorkspaceUnit}
    (hNonTcb : isTcbIsland u = false) (hR : WsReach u v) :
    isTcbIsland v = false := by
  have hStep : ∀ a b, isTcbIsland a = false → wsDep a b = true → isTcbIsland b = false := by
    intro a b ha hd; cases a <;> cases b <;> simp [isTcbIsland, wsDep] at ha hd ⊢
  induction hR with
  | single hd => exact hStep _ _ hNonTcb hd
  | step hd _ ih => exact ih (hStep _ _ hNonTcb hd)

theorem giftc_and_giftops_cannot_depend_on_tcb_core :
    ¬ WsReach .binGiftc .tcbCore ∧ ¬ WsReach .binGiftOps .tcbCore := by
  refine ⟨fun h => ?_, fun h => ?_⟩
  · have := non_tcb_never_reaches_tcb_island rfl h; cases this
  · have := non_tcb_never_reaches_tcb_island rfl h; cases this

end Gift.V1.ToolchainCapsAndDDC
