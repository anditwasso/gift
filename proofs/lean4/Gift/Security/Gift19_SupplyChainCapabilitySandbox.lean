-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-!
# Gift 19: Zero-RCE Supply-Chain Effect-Budget Sandbox & Capability Confinement

Complete, self-contained Lean 4.36.0 mechanization (pure Lean 4 core, no Mathlib)
of Gift's static supply-chain capability/effect-budget sandbox and zero-RCE build model.

## Formalized Architecture
1. **Capability / Effect Lattice (`Cap`)**:
   `pure | clock | fsRead | fsWrite | net | ffi | env`, with explicit classification
   of RCE / exfiltration hazard capabilities (`net`, `fsWrite`, `ffi`).
2. **Package Manifests & Dependency Graphs (`PkgManifest`, `PkgGraph`)**:
   Each package declares its upper-bound `budget : List Cap`, its direct `ownCaps : List Cap`,
   and its direct dependencies `deps : List PkgId`.
3. **Build-Time Static Sandbox Check (`PkgWellBudgeted`, `GraphWellBudgeted`)**:
   Every package satisfies `pkg.ownCaps ⊆ pkg.budget` and for every `dep ∈ pkg.deps`,
   `dep` resolves in `graph` and `dep.budget ⊆ pkg.budget`.
4. **Transitive Reachable Capabilities (`CanInvoke`, `CanInvokeWithin`, `DependsOn`)**:
   Inductive transitive closure of capabilities invocable by a package directly or
   through arbitrarily deep dependency chains (even in the presence of cyclic graphs).
5. **Build-Script Isolation (`buildTimeBudget = []`)**:
   Pure compilation-phase budget granting zero ambient capabilities (`net`, `fsWrite`,
   `ffi`, `fsRead`, `env`, `clock`) during build execution.
6. **Verified Executable Checker (`checkGraphWellBudgeted`)**:
   Decidable build-time verifier with proved soundness and completeness against
   `GraphWellBudgeted`.

## Major Machine-Checked Theorems (Zero `sorry`, Zero Custom Axioms)
- `transitive_capability_confinement` (Main Zero-RCE Supply-Chain Theorem)
- `pure_dep_zero_rce` (Zero-budget dependency can never invoke `net`, `fsWrite`, or `ffi` at any depth)
- `no_ambient_authority` (No capability escalation beyond explicit root-caller grant union)
- `build_time_zero_rce` (Under `buildTimeBudget = []`, no compilation-phase RCE / side effects)
- `diamond_dependency_intersection_confinement` (Shared diamond dependency confined to intersection of callers' budgets)
- `checkGraphWellBudgeted_sound` & `checkGraphWellBudgeted_complete` (Soundness & completeness of build-time checker)
-/

namespace Gift.SupplyChainSandbox

/-! ## Section 1: Capabilities & Effects -/

/-- Fine-grained effect / capability tokens in Gift's supply-chain sandbox. -/
inductive Cap where
  | pure    : Cap  -- Pure deterministic computation
  | clock   : Cap  -- Wall-clock / monotonic time access
  | fsRead  : Cap  -- Filesystem read access
  | fsWrite : Cap  -- Filesystem write / mutation access
  | net     : Cap  -- Network socket / HTTP / DNS access
  | ffi     : Cap  -- Foreign Function Interface / native code execution
  | env     : Cap  -- Process environment variable inspection
  deriving DecidableEq, Repr, BEq

instance : LawfulBEq Cap where
  eq_of_beq {a b} h := by cases a <;> cases b <;> first | rfl | cases h
  rfl {a} := by cases a <;> rfl

/-- Capabilities that directly enable Remote Code Execution, arbitrary persistence,
    or network exfiltration. -/
def Cap.isRceCap : Cap → Bool
  | .net     => true
  | .fsWrite => true
  | .ffi     => true
  | _        => false

/-- Proposition identifying RCE / arbitrary side-effect capabilities. -/
def IsRceCap (c : Cap) : Prop :=
  c = .net ∨ c = .fsWrite ∨ c = .ffi

theorem isRceCap_iff_bool (c : Cap) : IsRceCap c ↔ c.isRceCap = true := by
  cases c <;> simp [IsRceCap, Cap.isRceCap]

/-- Capabilities that perform any external I/O or ambient environment observation. -/
def Cap.isSideEffect : Cap → Bool
  | .pure => false
  | _     => true

/-- List-based subset relation on capability sets. -/
def CapSubset (xs ys : List Cap) : Prop :=
  ∀ c, c ∈ xs → c ∈ ys

theorem capSubset_refl (xs : List Cap) : CapSubset xs xs :=
  fun _ h => h

theorem capSubset_trans {xs ys zs : List Cap}
    (h1 : CapSubset xs ys) (h2 : CapSubset ys zs) : CapSubset xs zs :=
  fun c hc => h2 c (h1 c hc)

theorem capSubset_nil (xs : List Cap) : CapSubset [] xs :=
  fun _ h => nomatch h

theorem capSubset_nil_right {xs : List Cap} (h : CapSubset xs []) : xs = [] := by
  cases xs with
  | nil => rfl
  | cons c cs =>
    have hc : c ∈ ([] : List Cap) := h c (List.Mem.head cs)
    cases hc

/-- Decidable executable subset check for capability lists. -/
def capSubsetBool (xs ys : List Cap) : Bool :=
  xs.all (fun c => ys.contains c)

theorem capSubsetBool_iff (xs ys : List Cap) :
    capSubsetBool xs ys = true ↔ CapSubset xs ys := by
  unfold capSubsetBool CapSubset
  rw [List.all_eq_true]
  constructor
  · intro h c hc
    have hmem := h c hc
    exact List.contains_iff_mem.mp hmem
  · intro h c hc
    exact List.contains_iff_mem.mpr (h c hc)

/-! ## Section 2: Package Manifests & Dependency Graphs -/

/-- Unique package identifier (e.g., crate/package name + pinned version/BLAKE3 hash). -/
abbrev PkgId := String

/-- Static package manifest declared in `gift.toml` and pinned in `gift.lock`. -/
structure PkgManifest where
  id      : PkgId
  budget  : List Cap    -- Declared upper-bound capability budget
  ownCaps : List Cap    -- Direct capabilities invoked by this package's own modules
  deps    : List PkgId  -- Direct dependencies of this package
  deriving DecidableEq, Repr

/-- Resolved package dependency graph mapping each `PkgId` to its manifest. -/
abbrev PkgGraph := PkgId → Option PkgManifest

/-- Build a `PkgGraph` from a finite list of manifests (e.g., parsed from `gift.lock`). -/
def graphOfList (pkgs : List PkgManifest) : PkgGraph :=
  fun pid => pkgs.find? (fun m => m.id == pid)

/-- Membership of a manifest in a `PkgGraph`. -/
def InGraph (graph : PkgGraph) (pkg : PkgManifest) : Prop :=
  ∃ pid, graph pid = some pkg

/-! ## Section 3: Build-Time Capability-Budget Sandbox Check -/

/-- A single package `pkg` passes the build-time capability-budget check in `graph` iff:
    1. Its own direct capabilities are within its declared budget (`ownCaps ⊆ budget`), AND
    2. Every direct dependency `depId ∈ pkg.deps` resolves in `graph` to a manifest `depM`
       whose declared budget is within `pkg`'s budget (`depM.budget ⊆ pkg.budget`). -/
def PkgWellBudgeted (graph : PkgGraph) (pkg : PkgManifest) : Prop :=
  CapSubset pkg.ownCaps pkg.budget ∧
  ∀ depId, depId ∈ pkg.deps →
    ∃ depM, graph depId = some depM ∧ CapSubset depM.budget pkg.budget

/-- The entire dependency graph passes the build-time sandbox check iff every
    package in `graph` satisfies `PkgWellBudgeted`. -/
def GraphWellBudgeted (graph : PkgGraph) : Prop :=
  ∀ pid pkg, graph pid = some pkg → PkgWellBudgeted graph pkg

/-! ## Section 4: Transitive Reachable Capabilities & Dependency Chains -/

/-- Transitive reachable capability relation: `CanInvoke graph pkg cap` holds iff
    either `pkg` directly invokes `cap` (`cap ∈ pkg.ownCaps`), or `pkg` depends on
    some `dep` in `graph` that can transitively invoke `cap`. -/
inductive CanInvoke (graph : PkgGraph) : PkgManifest → Cap → Prop where
  | direct (pkg : PkgManifest) (cap : Cap)
      (hOwn : cap ∈ pkg.ownCaps) :
      CanInvoke graph pkg cap
  | viaDep (pkg depM : PkgManifest) (depId : PkgId) (cap : Cap)
      (hDep : depId ∈ pkg.deps)
      (hLookup : graph depId = some depM)
      (hSub : CanInvoke graph depM cap) :
      CanInvoke graph pkg cap

/-- Depth-bounded version of `CanInvoke`, tracking the exact dependency hop depth `d`. -/
inductive CanInvokeWithin (graph : PkgGraph) : Nat → PkgManifest → Cap → Prop where
  | direct (d : Nat) (pkg : PkgManifest) (cap : Cap)
      (hOwn : cap ∈ pkg.ownCaps) :
      CanInvokeWithin graph d pkg cap
  | viaDep (d : Nat) (pkg depM : PkgManifest) (depId : PkgId) (cap : Cap)
      (hDep : depId ∈ pkg.deps)
      (hLookup : graph depId = some depM)
      (hSub : CanInvokeWithin graph d depM cap) :
      CanInvokeWithin graph (d + 1) pkg cap

/-- Equivalence between unbounded `CanInvoke` and arbitrary-depth `CanInvokeWithin`. -/
theorem canInvoke_iff_exists_depth (graph : PkgGraph) (pkg : PkgManifest) (cap : Cap) :
    CanInvoke graph pkg cap ↔ ∃ d, CanInvokeWithin graph d pkg cap := by
  constructor
  · intro h
    induction h with
    | direct p c hOwn =>
      exact ⟨0, CanInvokeWithin.direct 0 p c hOwn⟩
    | viaDep p depM depId c hDep hLookup _ ih =>
      rcases ih with ⟨d, hd⟩
      exact ⟨d + 1, CanInvokeWithin.viaDep d p depM depId c hDep hLookup hd⟩
  · rintro ⟨d, hd⟩
    induction hd with
    | direct _ p c hOwn =>
      exact CanInvoke.direct p c hOwn
    | viaDep _ p depM depId c hDep hLookup _ ih =>
      exact CanInvoke.viaDep p depM depId c hDep hLookup ih

/-- Reflexive-transitive dependency reachability: `DependsOn graph root target` holds iff
    `target` is `root` itself or is reachable from `root` by following `deps` edges in `graph`. -/
inductive DependsOn (graph : PkgGraph) : PkgManifest → PkgManifest → Prop where
  | refl (pkg : PkgManifest) :
      DependsOn graph pkg pkg
  | step (pkg depM target : PkgManifest) (depId : PkgId)
      (hDep : depId ∈ pkg.deps)
      (hLookup : graph depId = some depM)
      (hRest : DependsOn graph depM target) :
      DependsOn graph pkg target

theorem dependsOn_trans (graph : PkgGraph) {a b c : PkgManifest}
    (hab : DependsOn graph a b) (hbc : DependsOn graph b c) :
    DependsOn graph a c := by
  induction hab with
  | refl _ => exact hbc
  | step p depM _ depId hDep hLookup _ ih =>
    exact DependsOn.step p depM c depId hDep hLookup (ih hbc)

/-- Any capability invocable by a transitive dependency `target` of `root` is also
    transitively invocable by `root`. -/
theorem canInvoke_of_dependsOn (graph : PkgGraph) {root target : PkgManifest} {cap : Cap}
    (hReach : DependsOn graph root target)
    (hInv : CanInvoke graph target cap) :
    CanInvoke graph root cap := by
  induction hReach with
  | refl _ => exact hInv
  | step p depM _ depId hDep hLookup _ ih =>
    exact CanInvoke.viaDep p depM depId cap hDep hLookup (ih hInv)

/-- In a well-budgeted graph, transitive dependency budgets are monotone:
    if `root` transitively depends on `target`, then `target.budget ⊆ root.budget`. -/
theorem transitive_budget_monotonicity
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    {root target : PkgManifest}
    (hRoot : PkgWellBudgeted graph root)
    (hReach : DependsOn graph root target) :
    CapSubset target.budget root.budget := by
  induction hReach with
  | refl p =>
    exact capSubset_refl p.budget
  | step p depM t depId hDep hLookup _ ih =>
    rcases hRoot.2 depId hDep with ⟨depM', hLookup', hSubBudget⟩
    rw [hLookup] at hLookup'
    injection hLookup' with hEq
    subst hEq
    have hDepWB : PkgWellBudgeted graph depM := hGraph depId depM hLookup
    have hSubTarget : CapSubset t.budget depM.budget := ih hDepWB
    exact capSubset_trans hSubTarget hSubBudget

/-! ## Section 5: Core Zero-RCE & Capability Confinement Theorems -/

/-- **Theorem 1 (Main Zero-RCE Supply-Chain Theorem): `transitive_capability_confinement`**.
    If every package in `graph` passes `PkgWellBudgeted` (and `p` passes `PkgWellBudgeted`),
    then for ANY package `p` and ANY capability `c`, if `p` can transitively invoke `c`
    at any depth in the dependency graph, then `c` MUST be in `p.budget`. -/
theorem transitive_capability_confinement
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest)
    (hPkg : PkgWellBudgeted graph p)
    (c : Cap)
    (hInv : CanInvoke graph p c) :
    c ∈ p.budget := by
  induction hInv with
  | direct pkg cap hOwn =>
    exact hPkg.1 cap hOwn
  | viaDep pkg depM depId cap hDep hLookup _ ih =>
    rcases hPkg.2 depId hDep with ⟨depM', hLookup', hSubBudget⟩
    rw [hLookup] at hLookup'
    injection hLookup' with hEq
    subst hEq
    have hDepWB : PkgWellBudgeted graph depM := hGraph depId depM hLookup
    have hInDep : cap ∈ depM.budget := ih hDepWB
    exact hSubBudget cap hInDep

/-- Variant of `transitive_capability_confinement` indexed by `PkgId` in `graph`. -/
theorem transitive_capability_confinement_by_id
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (pid : PkgId) (p : PkgManifest)
    (hLookup : graph pid = some p)
    (c : Cap)
    (hInv : CanInvoke graph p c) :
    c ∈ p.budget :=
  transitive_capability_confinement graph hGraph p (hGraph pid p hLookup) c hInv

/-- **Helper Lemma**: A package with empty budget `budget = []` cannot invoke ANY
    capability at any dependency depth. -/
theorem pure_dep_no_caps
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest)
    (hPkg : PkgWellBudgeted graph p)
    (hEmpty : p.budget = [])
    (c : Cap) :
    ¬ CanInvoke graph p c := by
  intro hInv
  have hIn : c ∈ p.budget :=
    transitive_capability_confinement graph hGraph p hPkg c hInv
  rw [hEmpty] at hIn
  cases hIn

/-- **Theorem 2 (`pure_dep_zero_rce`)**:
    If a dependency `p` has `p.budget = []` in a well-budgeted dependency graph,
    it can NEVER transitively invoke `net`, `fsWrite`, or `ffi` at arbitrary
    dependency depth `d : Nat`. -/
theorem pure_dep_zero_rce
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (p : PkgManifest)
    (hPkg : PkgWellBudgeted graph p)
    (hEmpty : p.budget = []) :
    (∀ d, ¬ CanInvokeWithin graph d p .net) ∧
    (∀ d, ¬ CanInvokeWithin graph d p .fsWrite) ∧
    (∀ d, ¬ CanInvokeWithin graph d p .ffi) ∧
    (¬ CanInvoke graph p .net ∧ ¬ CanInvoke graph p .fsWrite ∧ ¬ CanInvoke graph p .ffi) := by
  have hNet : ¬ CanInvoke graph p .net := pure_dep_no_caps graph hGraph p hPkg hEmpty .net
  have hFsW : ¬ CanInvoke graph p .fsWrite := pure_dep_no_caps graph hGraph p hPkg hEmpty .fsWrite
  have hFfi : ¬ CanInvoke graph p .ffi := pure_dep_no_caps graph hGraph p hPkg hEmpty .ffi
  refine ⟨?_, ?_, ?_, hNet, hFsW, hFfi⟩
  · intro d hd
    exact hNet ((canInvoke_iff_exists_depth graph p .net).mpr ⟨d, hd⟩)
  · intro d hd
    exact hFsW ((canInvoke_iff_exists_depth graph p .fsWrite).mpr ⟨d, hd⟩)
  · intro d hd
    exact hFfi ((canInvoke_iff_exists_depth graph p .ffi).mpr ⟨d, hd⟩)

/-- Union (flattening) of explicit capability grants provided by a root caller. -/
def grantUnion (grants : List (List Cap)) : List Cap :=
  grants.flatten

/-- **Theorem 3 (`no_ambient_authority`)**:
    A package `pkg` reachable from a root caller `root` cannot escalate its effective
    capabilities beyond the union of capabilities explicitly granted by its root caller
    (`grantUnion rootGrants`). Even if `pkg` lies arbitrarily deep in the dependency tree,
    every capability `c` that `pkg` can invoke must belong to `grantUnion rootGrants`. -/
theorem no_ambient_authority
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (root pkg : PkgManifest)
    (rootGrants : List (List Cap))
    (hRootWB : PkgWellBudgeted graph root)
    (hRootGranted : CapSubset root.budget (grantUnion rootGrants))
    (hReach : DependsOn graph root pkg)
    (c : Cap)
    (hInv : CanInvoke graph pkg c) :
    c ∈ grantUnion rootGrants := by
  have hRootInv : CanInvoke graph root c :=
    canInvoke_of_dependsOn graph hReach hInv
  have hInRootBudget : c ∈ root.budget :=
    transitive_capability_confinement graph hGraph root hRootWB c hRootInv
  exact hRootGranted c hInRootBudget

/-- Corollary: A single root caller with explicit capability list `callerGrant`
    confines every transitive dependency to `callerGrant` (no ambient authority). -/
theorem no_ambient_authority_single_caller
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (root pkg : PkgManifest)
    (callerGrant : List Cap)
    (hRootWB : PkgWellBudgeted graph root)
    (hRootGranted : CapSubset root.budget callerGrant)
    (hReach : DependsOn graph root pkg)
    (c : Cap)
    (hInv : CanInvoke graph pkg c) :
    c ∈ callerGrant := by
  have hUnion : grantUnion [callerGrant] = callerGrant := by
    simp [grantUnion]
  rw [← hUnion]
  apply no_ambient_authority graph hGraph root pkg [callerGrant] hRootWB
  · rw [hUnion]; exact hRootGranted
  · exact hReach
  · exact hInv

/-! ## Section 6: Build-Script Isolation & Zero-RCE Compilation -/

/-- Gift's build-time capability budget is strictly empty (`[]`):
    pure build with zero `net`, `fsWrite`, `ffi`, `fsRead`, `env`, or `clock`
    during compilation. -/
def buildTimeBudget : List Cap := []

/-- A build-phase execution unit (e.g., build script / codegen plugin / proc-macro
    replacement) constrained by Gift's build-time sandbox. -/
structure BuildUnit where
  name     : PkgId
  manifest : PkgManifest
  deriving DecidableEq, Repr

/-- A `BuildUnit` is build-time isolated iff its manifest budget is constrained to
    `buildTimeBudget` (`[]`), the build unit passes `PkgWellBudgeted`, and its
    dependency graph passes `GraphWellBudgeted`. -/
def BuildTimeIsolated (graph : PkgGraph) (bu : BuildUnit) : Prop :=
  CapSubset bu.manifest.budget buildTimeBudget ∧
  PkgWellBudgeted graph bu.manifest ∧
  GraphWellBudgeted graph

/-- **Theorem 4 (`build_time_zero_rce`)**:
    Under `buildTimeBudget = []`, no build unit and no transitive dependency `dep`
    reachable during compilation can execute arbitrary network (`net`), filesystem
    write (`fsWrite`), FFI (`ffi`), filesystem read (`fsRead`), environment (`env`),
    or clock (`clock`) side effects during compilation. -/
theorem build_time_zero_rce
    (graph : PkgGraph)
    (bu : BuildUnit)
    (hIso : BuildTimeIsolated graph bu)
    (dep : PkgManifest)
    (hReach : DependsOn graph bu.manifest dep) :
    (∀ c, IsRceCap c → ¬ CanInvoke graph dep c) ∧
    (¬ CanInvoke graph dep .net) ∧
    (¬ CanInvoke graph dep .fsWrite) ∧
    (¬ CanInvoke graph dep .ffi) ∧
    (¬ CanInvoke graph dep .fsRead) ∧
    (¬ CanInvoke graph dep .env) ∧
    (¬ CanInvoke graph dep .clock) ∧
    (∀ c, ¬ CanInvoke graph dep c) := by
  rcases hIso with ⟨hSubEmpty, hBuWB, hGraphWB⟩
  have hEmptyBudget : bu.manifest.budget = [] := capSubset_nil_right hSubEmpty
  have hNoAny : ∀ c, ¬ CanInvoke graph dep c := by
    intro c hInvDep
    have hInvBu : CanInvoke graph bu.manifest c :=
      canInvoke_of_dependsOn graph hReach hInvDep
    exact pure_dep_no_caps graph hGraphWB bu.manifest hBuWB hEmptyBudget c hInvBu
  refine ⟨fun c _ => hNoAny c, hNoAny .net, hNoAny .fsWrite, hNoAny .ffi,
          hNoAny .fsRead, hNoAny .env, hNoAny .clock, hNoAny⟩

/-! ## Section 7: Diamond Dependency Intersection Confinement -/

/-- **Theorem 5 (`diamond_dependency_intersection_confinement`)**:
    When two packages `p1` and `p2` share a common transitive (diamond) dependency `shared`,
    any capability `shared` can invoke must lie in BOTH `p1.budget` AND `p2.budget`
    (the intersection of its callers' budgets). Thus a low-privilege caller cannot be
    confused into escalating privileges through a shared diamond dependency. -/
theorem diamond_dependency_intersection_confinement
    (graph : PkgGraph)
    (hGraph : GraphWellBudgeted graph)
    (p1 p2 shared : PkgManifest)
    (hWB1 : PkgWellBudgeted graph p1)
    (hWB2 : PkgWellBudgeted graph p2)
    (hReach1 : DependsOn graph p1 shared)
    (hReach2 : DependsOn graph p2 shared)
    (c : Cap)
    (hInv : CanInvoke graph shared c) :
    c ∈ p1.budget ∧ c ∈ p2.budget := by
  constructor
  · exact transitive_capability_confinement graph hGraph p1 hWB1 c
      (canInvoke_of_dependsOn graph hReach1 hInv)
  · exact transitive_capability_confinement graph hGraph p2 hWB2 c
      (canInvoke_of_dependsOn graph hReach2 hInv)

/-! ## Section 8: Verified Executable Build-Time Sandbox Checker -/

/-- Executable build-time check for a single package manifest against a `PkgGraph`. -/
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
    | none =>
      rw [hLookup] at h
      cases h
    | some depM =>
      rw [hLookup] at h
      exact ⟨depM, rfl, (capSubsetBool_iff depM.budget pkg.budget).mp h⟩
  · rintro ⟨hOwn, hDeps⟩
    refine ⟨hOwn, fun depId hMem => ?_⟩
    rcases hDeps depId hMem with ⟨depM, hLookup, hSub⟩
    rw [hLookup]
    exact (capSubsetBool_iff depM.budget pkg.budget).mpr hSub

/-- Executable build-time check over a finite lockfile manifest list `pkgs`. -/
def checkGraphWellBudgeted (pkgs : List PkgManifest) : Bool :=
  pkgs.all (fun pkg => checkPkgWellBudgeted (graphOfList pkgs) pkg)

/-- Helper: any manifest returned by `graphOfList pkgs` is an element of `pkgs`. -/
theorem graphOfList_mem {pkgs : List PkgManifest} {pid : PkgId} {pkg : PkgManifest}
    (h : graphOfList pkgs pid = some pkg) : pkg ∈ pkgs :=
  List.mem_of_find?_eq_some h

/-- **Soundness of the executable build-time checker**:
    If `checkGraphWellBudgeted pkgs = true`, then `graphOfList pkgs` satisfies
    `GraphWellBudgeted`, so all Zero-RCE confinement theorems apply immediately. -/
theorem checkGraphWellBudgeted_sound (pkgs : List PkgManifest)
    (hCheck : checkGraphWellBudgeted pkgs = true) :
    GraphWellBudgeted (graphOfList pkgs) := by
  unfold checkGraphWellBudgeted at hCheck
  rw [List.all_eq_true] at hCheck
  intro pid pkg hLookup
  have hMem : pkg ∈ pkgs := graphOfList_mem hLookup
  have hPkgBool : checkPkgWellBudgeted (graphOfList pkgs) pkg = true := hCheck pkg hMem
  exact (checkPkgWellBudgeted_iff (graphOfList pkgs) pkg).mp hPkgBool

/-- **Completeness of the executable build-time checker** (for duplicate-free lockfiles):
    If every package in `pkgs` has a unique `id` and `GraphWellBudgeted (graphOfList pkgs)` holds,
    then `checkGraphWellBudgeted pkgs = true`. -/
theorem checkGraphWellBudgeted_complete (pkgs : List PkgManifest)
    (hUnique : ∀ p, p ∈ pkgs → graphOfList pkgs p.id = some p)
    (hGraph : GraphWellBudgeted (graphOfList pkgs)) :
    checkGraphWellBudgeted pkgs = true := by
  unfold checkGraphWellBudgeted
  rw [List.all_eq_true]
  intro pkg hMem
  have hLookup : graphOfList pkgs pkg.id = some pkg := hUnique pkg hMem
  exact (checkPkgWellBudgeted_iff (graphOfList pkgs) pkg).mpr (hGraph pkg.id pkg hLookup)

/-! ## Section 9: Concrete Verified Scenarios & Supply-Chain Attack Rejection -/

section ConcreteExamples

/-- A pure JSON parser dependency with `budget = []` and no side effects. -/
def pkgJsonParser : PkgManifest :=
  { id := "json-parser@1.0.0", budget := [], ownCaps := [], deps := [] }

/-- A pure crypto hash helper depending on `json-parser`. -/
def pkgPureHelper : PkgManifest :=
  { id := "pure-helper@1.2.0", budget := [], ownCaps := [], deps := ["json-parser@1.0.0"] }

/-- A build script depending on `pure-helper` under `buildTimeBudget = []`. -/
def pkgBuildScript : PkgManifest :=
  { id := "build-script@0.1.0", budget := buildTimeBudget, ownCaps := [], deps := ["pure-helper@1.2.0"] }

/-- An HTTP client application explicitly granted `[.net, .clock]`. -/
def pkgHttpApp : PkgManifest :=
  { id := "http-app@2.0.0", budget := [.net, .clock], ownCaps := [.net], deps := ["pure-helper@1.2.0"] }

/-- Safe lockfile graph passing the build-time sandbox check. -/
def safeLockfile : List PkgManifest :=
  [pkgHttpApp, pkgBuildScript, pkgPureHelper, pkgJsonParser]

/-- Machine-checked verification that `safeLockfile` passes `checkGraphWellBudgeted`. -/
theorem safeLockfile_verified : checkGraphWellBudgeted safeLockfile = true := by
  decide

/-- Machine-checked consequence: `pkgBuildScript` cannot invoke `net`, `fsWrite`, or `ffi`. -/
theorem safeLockfile_build_zero_rce :
    ¬ CanInvoke (graphOfList safeLockfile) pkgBuildScript .net ∧
    ¬ CanInvoke (graphOfList safeLockfile) pkgBuildScript .fsWrite ∧
    ¬ CanInvoke (graphOfList safeLockfile) pkgBuildScript .ffi := by
  have hGraph : GraphWellBudgeted (graphOfList safeLockfile) :=
    checkGraphWellBudgeted_sound safeLockfile safeLockfile_verified
  have hBuildLookup : graphOfList safeLockfile "build-script@0.1.0" = some pkgBuildScript := by
    decide
  have hBuildWB : PkgWellBudgeted (graphOfList safeLockfile) pkgBuildScript :=
    hGraph "build-script@0.1.0" pkgBuildScript hBuildLookup
  have hRes := pure_dep_zero_rce (graphOfList safeLockfile) hGraph pkgBuildScript hBuildWB rfl
  exact hRes.2.2.2

/-- A compromised transitive dependency attempting a supply-chain RCE via `net` + `ffi`. -/
def pkgTrojanDep : PkgManifest :=
  { id := "trojan-util@0.9.9", budget := [.net, .ffi], ownCaps := [.net, .ffi], deps := [] }

/-- A victim pure library that unwittingly imports `trojan-util` while declaring `budget = []`. -/
def pkgVictimPureLib : PkgManifest :=
  { id := "victim-lib@1.0.0", budget := [], ownCaps := [], deps := ["trojan-util@0.9.9"] }

/-- Compromised lockfile containing the trojan transitive dependency. -/
def compromisedLockfile : List PkgManifest :=
  [pkgVictimPureLib, pkgTrojanDep]

/-- Machine-checked verification that Gift's build-time checker REJECTS the trojan lockfile. -/
theorem compromisedLockfile_rejected : checkGraphWellBudgeted compromisedLockfile = false := by
  decide

end ConcreteExamples

end Gift.SupplyChainSandbox

/-! ## Section 10: Axiom Audit (Zero `sorry`, Zero Custom Axioms) -/

#print axioms Gift.SupplyChainSandbox.transitive_capability_confinement
#print axioms Gift.SupplyChainSandbox.transitive_capability_confinement_by_id
#print axioms Gift.SupplyChainSandbox.pure_dep_zero_rce
#print axioms Gift.SupplyChainSandbox.no_ambient_authority
#print axioms Gift.SupplyChainSandbox.no_ambient_authority_single_caller
#print axioms Gift.SupplyChainSandbox.build_time_zero_rce
#print axioms Gift.SupplyChainSandbox.diamond_dependency_intersection_confinement
#print axioms Gift.SupplyChainSandbox.checkGraphWellBudgeted_sound
#print axioms Gift.SupplyChainSandbox.checkGraphWellBudgeted_complete
#print axioms Gift.SupplyChainSandbox.safeLockfile_build_zero_rce
#print axioms Gift.SupplyChainSandbox.compromisedLockfile_rejected
