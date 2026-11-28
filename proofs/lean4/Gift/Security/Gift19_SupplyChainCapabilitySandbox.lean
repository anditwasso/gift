-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 19: Zero-RCE Supply-Chain Effect-Budget Sandbox & Capability Confinement.

namespace Gift.SupplyChainSandbox

inductive Cap where
  | pure
  | clock
  | fsRead
  | fsWrite
  | net
  | ffi
  | env
  deriving DecidableEq, Repr, BEq

instance : LawfulBEq Cap where
  eq_of_beq {a b} h := by cases a <;> cases b <;> first | rfl | cases h
  rfl {a} := by cases a <;> rfl

def IsRceCap (c : Cap) : Prop :=
  c = .net ∨ c = .fsWrite ∨ c = .ffi

def CapSubset (xs ys : List Cap) : Prop :=
  ∀ c, c ∈ xs → c ∈ ys

theorem capSubset_refl (xs : List Cap) : CapSubset xs xs := fun _ h => h

theorem capSubset_trans {xs ys zs : List Cap}
    (h1 : CapSubset xs ys) (h2 : CapSubset ys zs) : CapSubset xs zs :=
  fun c hc => h2 c (h1 c hc)

theorem capSubset_nil_right {xs : List Cap} (h : CapSubset xs []) : xs = [] := by
  cases xs with
  | nil => rfl
  | cons c cs => have hc : c ∈ ([] : List Cap) := h c (List.Mem.head cs); cases hc

def capSubsetBool (xs ys : List Cap) : Bool :=
  xs.all (fun c => ys.contains c)

theorem capSubsetBool_iff (xs ys : List Cap) :
    capSubsetBool xs ys = true ↔ CapSubset xs ys := by
  unfold capSubsetBool CapSubset
  rw [List.all_eq_true]
  constructor
  · intro h c hc; exact List.contains_iff_mem.mp (h c hc)
  · intro h c hc; exact List.contains_iff_mem.mpr (h c hc)

abbrev PkgId := String

structure PkgManifest where
  id      : PkgId
  budget  : List Cap
  ownCaps : List Cap
  deps    : List PkgId
  deriving DecidableEq, Repr

abbrev PkgGraph := PkgId → Option PkgManifest

def graphOfList (pkgs : List PkgManifest) : PkgGraph :=
  fun pid => pkgs.find? (fun m => m.id == pid)

def PkgWellBudgeted (graph : PkgGraph) (pkg : PkgManifest) : Prop :=
  CapSubset pkg.ownCaps pkg.budget ∧
  ∀ depId, depId ∈ pkg.deps →
    ∃ depM, graph depId = some depM ∧ CapSubset depM.budget pkg.budget

def GraphWellBudgeted (graph : PkgGraph) : Prop :=
  ∀ pid pkg, graph pid = some pkg → PkgWellBudgeted graph pkg

inductive CanInvoke (graph : PkgGraph) : PkgManifest → Cap → Prop where
  | direct (pkg : PkgManifest) (cap : Cap) (hOwn : cap ∈ pkg.ownCaps) :
      CanInvoke graph pkg cap
  | viaDep (pkg depM : PkgManifest) (depId : PkgId) (cap : Cap)
      (hDep : depId ∈ pkg.deps) (hLookup : graph depId = some depM)
      (hSub : CanInvoke graph depM cap) :
      CanInvoke graph pkg cap

inductive CanInvokeWithin (graph : PkgGraph) : Nat → PkgManifest → Cap → Prop where
  | direct (d : Nat) (pkg : PkgManifest) (cap : Cap) (hOwn : cap ∈ pkg.ownCaps) :
      CanInvokeWithin graph d pkg cap
  | viaDep (d : Nat) (pkg depM : PkgManifest) (depId : PkgId) (cap : Cap)
      (hDep : depId ∈ pkg.deps) (hLookup : graph depId = some depM)
      (hSub : CanInvokeWithin graph d depM cap) :
      CanInvokeWithin graph (d + 1) pkg cap

theorem canInvoke_iff_exists_depth (graph : PkgGraph) (pkg : PkgManifest) (cap : Cap) :
    CanInvoke graph pkg cap ↔ ∃ d, CanInvokeWithin graph d pkg cap := by
  constructor
  · intro h
    induction h with
    | direct p c hOwn => exact ⟨0, CanInvokeWithin.direct 0 p c hOwn⟩
    | viaDep p depM depId c hDep hLookup _ ih =>
      rcases ih with ⟨d, hd⟩
      exact ⟨d + 1, CanInvokeWithin.viaDep d p depM depId c hDep hLookup hd⟩
  · rintro ⟨d, hd⟩
    induction hd with
    | direct _ p c hOwn => exact CanInvoke.direct p c hOwn
    | viaDep _ p depM depId c hDep hLookup _ ih => exact CanInvoke.viaDep p depM depId c hDep hLookup ih

inductive DependsOn (graph : PkgGraph) : PkgManifest → PkgManifest → Prop where
  | refl (pkg : PkgManifest) : DependsOn graph pkg pkg
  | step (pkg depM target : PkgManifest) (depId : PkgId)
      (hDep : depId ∈ pkg.deps) (hLookup : graph depId = some depM)
      (hRest : DependsOn graph depM target) :
      DependsOn graph pkg target

theorem canInvoke_of_dependsOn (graph : PkgGraph) {root target : PkgManifest} {cap : Cap}
    (hReach : DependsOn graph root target) (hInv : CanInvoke graph target cap) :
    CanInvoke graph root cap := by
  induction hReach with
  | refl _ => exact hInv
  | step p depM _ depId hDep hLookup _ ih => exact CanInvoke.viaDep p depM depId cap hDep hLookup (ih hInv)

theorem transitive_budget_monotonicity (graph : PkgGraph) (hGraph : GraphWellBudgeted graph)
    {root target : PkgManifest} (hRoot : PkgWellBudgeted graph root)
    (hReach : DependsOn graph root target) : CapSubset target.budget root.budget := by
  induction hReach with
  | refl p => exact capSubset_refl p.budget
  | step p depM t depId hDep hLookup _ ih =>
    rcases hRoot.2 depId hDep with ⟨depM', hLookup', hSubBudget⟩
    rw [hLookup] at hLookup'
    injection hLookup' with hEq; subst hEq
    exact capSubset_trans (ih (hGraph depId depM hLookup)) hSubBudget

/-- Main Zero-RCE Supply-Chain Theorem: any transitively invocable capability lies in `p.budget`. -/
theorem transitive_capability_confinement (graph : PkgGraph) (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest) (hPkg : PkgWellBudgeted graph p) (c : Cap) (hInv : CanInvoke graph p c) :
    c ∈ p.budget := by
  induction hInv with
  | direct pkg cap hOwn => exact hPkg.1 cap hOwn
  | viaDep pkg depM depId cap hDep hLookup _ ih =>
    rcases hPkg.2 depId hDep with ⟨depM', hLookup', hSubBudget⟩
    rw [hLookup] at hLookup'
    injection hLookup' with hEq; subst hEq
    exact hSubBudget cap (ih (hGraph depId depM hLookup))

theorem pure_dep_no_caps (graph : PkgGraph) (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest) (hPkg : PkgWellBudgeted graph p) (hEmpty : p.budget = []) (c : Cap) :
    ¬ CanInvoke graph p c := by
  intro hInv
  have hIn := transitive_capability_confinement graph hGraph p hPkg c hInv
  rw [hEmpty] at hIn; cases hIn

/-- A zero-budget dependency can never transitively invoke `net`, `fsWrite`, or `ffi` at any depth. -/
theorem pure_dep_zero_rce (graph : PkgGraph) (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest) (hPkg : PkgWellBudgeted graph p) (hEmpty : p.budget = []) :
    (∀ d, ¬ CanInvokeWithin graph d p .net) ∧
    (∀ d, ¬ CanInvokeWithin graph d p .fsWrite) ∧
    (∀ d, ¬ CanInvokeWithin graph d p .ffi) ∧
    (¬ CanInvoke graph p .net ∧ ¬ CanInvoke graph p .fsWrite ∧ ¬ CanInvoke graph p .ffi) := by
  have hNet := pure_dep_no_caps graph hGraph p hPkg hEmpty .net
  have hFsW := pure_dep_no_caps graph hGraph p hPkg hEmpty .fsWrite
  have hFfi := pure_dep_no_caps graph hGraph p hPkg hEmpty .ffi
  refine ⟨?_, ?_, ?_, hNet, hFsW, hFfi⟩
  · intro d hd; exact hNet ((canInvoke_iff_exists_depth graph p .net).mpr ⟨d, hd⟩)
  · intro d hd; exact hFsW ((canInvoke_iff_exists_depth graph p .fsWrite).mpr ⟨d, hd⟩)
  · intro d hd; exact hFfi ((canInvoke_iff_exists_depth graph p .ffi).mpr ⟨d, hd⟩)

def grantUnion (grants : List (List Cap)) : List Cap := grants.flatten

/-- No ambient authority: transitive dependencies cannot escalate beyond `grantUnion rootGrants`. -/
theorem no_ambient_authority (graph : PkgGraph) (hGraph : GraphWellBudgeted graph)
    (root pkg : PkgManifest) (rootGrants : List (List Cap))
    (hRootWB : PkgWellBudgeted graph root)
    (hRootGranted : CapSubset root.budget (grantUnion rootGrants))
    (hReach : DependsOn graph root pkg) (c : Cap) (hInv : CanInvoke graph pkg c) :
    c ∈ grantUnion rootGrants :=
  hRootGranted c (transitive_capability_confinement graph hGraph root hRootWB c
    (canInvoke_of_dependsOn graph hReach hInv))

def buildTimeBudget : List Cap := []

structure BuildUnit where
  name     : PkgId
  manifest : PkgManifest
  deriving DecidableEq, Repr

def BuildTimeIsolated (graph : PkgGraph) (bu : BuildUnit) : Prop :=
  CapSubset bu.manifest.budget buildTimeBudget ∧
  PkgWellBudgeted graph bu.manifest ∧
  GraphWellBudgeted graph

/-- Under `buildTimeBudget = []`, no build unit or transitive dependency can invoke any capability. -/
theorem build_time_zero_rce (graph : PkgGraph) (bu : BuildUnit) (hIso : BuildTimeIsolated graph bu)
    (dep : PkgManifest) (hReach : DependsOn graph bu.manifest dep) :
    (∀ c, IsRceCap c → ¬ CanInvoke graph dep c) ∧
    (¬ CanInvoke graph dep .net) ∧ (¬ CanInvoke graph dep .fsWrite) ∧
    (¬ CanInvoke graph dep .ffi) ∧ (¬ CanInvoke graph dep .fsRead) ∧
    (¬ CanInvoke graph dep .env) ∧ (¬ CanInvoke graph dep .clock) ∧
    (∀ c, ¬ CanInvoke graph dep c) := by
  rcases hIso with ⟨hSubEmpty, hBuWB, hGraphWB⟩
  have hEmptyBudget : bu.manifest.budget = [] := capSubset_nil_right hSubEmpty
  have hNoAny : ∀ c, ¬ CanInvoke graph dep c := fun c hInvDep =>
    pure_dep_no_caps graph hGraphWB bu.manifest hBuWB hEmptyBudget c
      (canInvoke_of_dependsOn graph hReach hInvDep)
  exact ⟨fun c _ => hNoAny c, hNoAny .net, hNoAny .fsWrite, hNoAny .ffi,
         hNoAny .fsRead, hNoAny .env, hNoAny .clock, hNoAny⟩

/-- Diamond dependency confinement: shared dependency capabilities lie in both callers' budgets. -/
theorem diamond_dependency_intersection_confinement (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph) (p1 p2 shared : PkgManifest)
    (hWB1 : PkgWellBudgeted graph p1) (hWB2 : PkgWellBudgeted graph p2)
    (hReach1 : DependsOn graph p1 shared) (hReach2 : DependsOn graph p2 shared)
    (c : Cap) (hInv : CanInvoke graph shared c) :
    c ∈ p1.budget ∧ c ∈ p2.budget :=
  ⟨transitive_capability_confinement graph hGraph p1 hWB1 c (canInvoke_of_dependsOn graph hReach1 hInv),
   transitive_capability_confinement graph hGraph p2 hWB2 c (canInvoke_of_dependsOn graph hReach2 hInv)⟩

def checkPkgWellBudgeted (graph : PkgGraph) (pkg : PkgManifest) : Bool :=
  capSubsetBool pkg.ownCaps pkg.budget &&
  pkg.deps.all (fun depId =>
    match graph depId with
    | none      => false
    | some depM => capSubsetBool depM.budget pkg.budget)

theorem checkPkgWellBudgeted_iff (graph : PkgGraph) (pkg : PkgManifest) :
    checkPkgWellBudgeted graph pkg = true ↔ PkgWellBudgeted graph pkg := by
  unfold checkPkgWellBudgeted PkgWellBudgeted
  rw [Bool.and_eq_true, capSubsetBool_iff, List.all_eq_true]
  constructor
  · rintro ⟨hOwn, hDeps⟩
    refine ⟨hOwn, fun depId hMem => ?_⟩
    have h := hDeps depId hMem
    cases hLookup : graph depId with
    | none => rw [hLookup] at h; cases h
    | some depM => rw [hLookup] at h; exact ⟨depM, rfl, (capSubsetBool_iff depM.budget pkg.budget).mp h⟩
  · rintro ⟨hOwn, hDeps⟩
    refine ⟨hOwn, fun depId hMem => ?_⟩
    rcases hDeps depId hMem with ⟨depM, hLookup, hSub⟩
    rw [hLookup]; exact (capSubsetBool_iff depM.budget pkg.budget).mpr hSub

def checkGraphWellBudgeted (pkgs : List PkgManifest) : Bool :=
  pkgs.all (fun pkg => checkPkgWellBudgeted (graphOfList pkgs) pkg)

theorem graphOfList_mem {pkgs : List PkgManifest} {pid : PkgId} {pkg : PkgManifest}
    (h : graphOfList pkgs pid = some pkg) : pkg ∈ pkgs :=
  List.mem_of_find?_eq_some h

/-- Soundness of executable build-time sandbox checker. -/
theorem checkGraphWellBudgeted_sound (pkgs : List PkgManifest)
    (hCheck : checkGraphWellBudgeted pkgs = true) : GraphWellBudgeted (graphOfList pkgs) := by
  unfold checkGraphWellBudgeted at hCheck
  rw [List.all_eq_true] at hCheck
  intro pid pkg hLookup
  exact (checkPkgWellBudgeted_iff (graphOfList pkgs) pkg).mp (hCheck pkg (graphOfList_mem hLookup))

/-- Completeness of executable build-time sandbox checker for duplicate-free lockfiles. -/
theorem checkGraphWellBudgeted_complete (pkgs : List PkgManifest)
    (hUnique : ∀ p, p ∈ pkgs → graphOfList pkgs p.id = some p)
    (hGraph : GraphWellBudgeted (graphOfList pkgs)) :
    checkGraphWellBudgeted pkgs = true := by
  unfold checkGraphWellBudgeted
  rw [List.all_eq_true]
  intro pkg hMem
  exact (checkPkgWellBudgeted_iff (graphOfList pkgs) pkg).mpr (hGraph pkg.id pkg (hUnique pkg hMem))

end Gift.SupplyChainSandbox
