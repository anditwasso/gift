-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-
  Gift27_ZanzibarRebacAndZedToken.lean
  =============================================================================
  Formal Mechanization of Google Zanzibar ReBAC Graph Authorization,
  Monotone Reachability, and ZedToken Snapshot Consistency (USENIX ATC 2019).

  Pure Lean 4.36.0 Core (zero Mathlib, zero sorry, zero custom axioms).

  Core Theorems Verified:
    1. `default_deny_empty_graph`         : Empty ACL graph grants zero permissions.
    2. `rebac_monotone_grant`             : Adding tuples (`G₁ ⊆ G₂`) preserves permissions.
    3. `rebac_revoke_removes_direct`      : Removing all `(u, d)` tuples in an isolated graph revokes access.
    4. `zedtoken_prevents_new_enemy`      : Zanzibar New-Enemy Prevention Theorem.
    5. `stale_read_allows_new_enemy_witness` : Constructive counterexample showing stale reads without ZedToken violate safety.
  =============================================================================
-/

namespace Gift27.Zanzibar

-- ============================================================================
-- Section 1: Relation Tuples and ACL Graph Representation
-- ============================================================================

/-- Canonical relation identifiers modeled as natural numbers. -/
def REL_OWNER  : Nat := 1
def REL_EDITOR : Nat := 2
def REL_VIEWER : Nat := 3
def REL_MEMBER : Nat := 4
def REL_PARENT : Nat := 5

/-- A Zanzibar relation tuple `(object, relation, subject)` asserting that
    `subj` has relation `rel` to `obj` (e.g., `doc:1#viewer@user:42` or
    `doc:1#parent@folder:7` or `group:eng#member@user:42`). -/
structure RelTuple where
  obj  : Nat
  rel  : Nat
  subj : Nat
  deriving DecidableEq, Repr

/-- An ACL graph is represented as a finite list (tuple-set) of relation tuples. -/
abbrev AclGraph := List RelTuple

/-- Tuple-set inclusion `G₁ ⊆ G₂`: every tuple in `G₁` also appears in `G₂`. -/
def GraphSub (G₁ G₂ : AclGraph) : Prop :=
  ∀ t : RelTuple, t ∈ G₁ → t ∈ G₂

theorem graphSub_refl (G : AclGraph) : GraphSub G G :=
  fun _ ht => ht

theorem graphSub_trans {G₁ G₂ G₃ : AclGraph}
    (h12 : GraphSub G₁ G₂) (h23 : GraphSub G₂ G₃) : GraphSub G₁ G₃ :=
  fun t ht => h23 t (h12 t ht)

theorem graphSub_cons (t : RelTuple) (G : AclGraph) : GraphSub G (t :: G) :=
  fun _ hx => List.mem_cons_of_mem t hx

theorem graphSub_append_right (delta G : AclGraph) : GraphSub G (delta ++ G) :=
  fun _ hx => List.mem_append_right delta hx

theorem graphSub_append_left (G delta : AclGraph) : GraphSub G (G ++ delta) :=
  fun _ hx => List.mem_append_left delta hx

-- ============================================================================
-- Section 2: Inductive ReBAC Reachability (`HasPerm`)
-- ============================================================================

/-- Inductive Relation-Based Access Control (ReBAC) reachability in a Zanzibar
    tuple graph `G`:
    - `direct`: a direct tuple `⟨obj, rel, subj⟩ ∈ G` grants `subj` permission on `obj`.
    - `trans`: transitive reachability modeling both group membership
      (`subj` ∈ `group`, `group` has access to `obj`) and parent-folder inheritance
      (`subj` has access to `parent`, `obj` inherits from `parent`). -/
inductive HasPerm (G : AclGraph) : Nat → Nat → Prop where
  | direct (t : RelTuple) (hmem : t ∈ G) : HasPerm G t.subj t.obj
  | trans (subj mid obj : Nat)
      (h1 : HasPerm G subj mid)
      (h2 : HasPerm G mid obj) :
      HasPerm G subj obj

/-- Direct grant helper using explicit `(obj, rel, subj)` coordinates. -/
theorem hasPerm_of_tuple {G : AclGraph} {obj rel subj : Nat}
    (hmem : RelTuple.mk obj rel subj ∈ G) : HasPerm G subj obj :=
  HasPerm.direct ⟨obj, rel, subj⟩ hmem

/-- Group membership inheritance: if `subj` is a member of `grp` and `grp` has
    permission on `obj`, then `subj` has permission on `obj`. -/
theorem hasPerm_of_group_membership {G : AclGraph} {subj grp obj : Nat}
    (hmem : RelTuple.mk grp REL_MEMBER subj ∈ G)
    (hgrp : HasPerm G grp obj) :
    HasPerm G subj obj :=
  HasPerm.trans subj grp obj (hasPerm_of_tuple hmem) hgrp

/-- Parent-folder inheritance: if `subj` has permission on `parent` and `obj`
    declares `parent` as its parent folder, then `subj` has permission on `obj`. -/
theorem hasPerm_of_parent_folder {G : AclGraph} {subj parent obj : Nat}
    (hpar : HasPerm G subj parent)
    (hlink : RelTuple.mk obj REL_PARENT parent ∈ G) :
    HasPerm G subj obj :=
  HasPerm.trans subj parent obj hpar (hasPerm_of_tuple hlink)

-- ============================================================================
-- Section 3: Default-Deny, Monotonicity, and Revocation Theorems
-- ============================================================================

/-- **Theorem 1 (Default-Deny on Empty Graph)**:
    An empty `AclGraph` grants zero permissions to any `(u, d)` pair. -/
theorem default_deny_empty_graph : ∀ u d : Nat, ¬ HasPerm [] u d := by
  intro u d h
  induction h with
  | direct t hmem => cases hmem
  | trans _ _ _ _ _ ih1 _ => exact ih1

/-- **Theorem 2 (Monotone Grant / Reachability Monotonicity)**:
    Adding relation tuples (`G₁ ⊆ G₂`) monotonically preserves all existing
    permissions (`HasPerm G₁ u d → HasPerm G₂ u d`). -/
theorem rebac_monotone_grant {G₁ G₂ : AclGraph} {u d : Nat}
    (hsub : GraphSub G₁ G₂) (hperm : HasPerm G₁ u d) :
    HasPerm G₂ u d := by
  induction hperm with
  | direct t hmem => exact HasPerm.direct t (hsub t hmem)
  | trans s m o _ _ ih1 ih2 => exact HasPerm.trans s m o ih1 ih2

/-- Corollary: prepending a single tuple preserves all existing permissions. -/
theorem rebac_grant_tuple_preserves {G : AclGraph} {t : RelTuple} {u d : Nat}
    (hperm : HasPerm G u d) : HasPerm (t :: G) u d :=
  rebac_monotone_grant (graphSub_cons t G) hperm

/-- Corollary: batch-adding tuples preserves all existing permissions. -/
theorem rebac_grant_batch_preserves {G delta : AclGraph} {u d : Nat}
    (hperm : HasPerm G u d) : HasPerm (delta ++ G) u d :=
  rebac_monotone_grant (graphSub_append_right delta G) hperm

/-- Contrapositive (Antitonicity of Denial):
    If `u` is denied in a larger graph `G₂`, then `u` is also denied in any
    subgraph `G₁ ⊆ G₂`. -/
theorem rebac_denial_antitone {G₁ G₂ : AclGraph} {u d : Nat}
    (hsub : GraphSub G₁ G₂) (hdeny : ¬ HasPerm G₂ u d) :
    ¬ HasPerm G₁ u d :=
  fun h => hdeny (rebac_monotone_grant hsub h)

/-- If no tuple in `G` has `obj = d`, then no subject can reach `d`. -/
theorem no_incoming_tuples_denies {G : AclGraph} {d : Nat}
    (hno : ∀ t ∈ G, t.obj ≠ d) : ∀ s : Nat, ¬ HasPerm G s d := by
  intro s h
  induction h with
  | direct t hmem => exact hno t hmem rfl
  | trans _ _ _ _ _ _ ih2 => exact ih2 hno

/-- If no tuple in `G` has `subj = u`, then `u` has permission on no object. -/
theorem no_outgoing_tuples_denies {G : AclGraph} {u : Nat}
    (hno : ∀ t ∈ G, t.subj ≠ u) : ∀ o : Nat, ¬ HasPerm G u o := by
  intro o h
  induction h with
  | direct t hmem => exact hno t hmem rfl
  | trans _ _ _ _ _ ih1 _ => exact ih1 hno

/-- Remove all direct relation tuples between subject `u` and object `d`. -/
def revokeDirect (G : AclGraph) (u d : Nat) : AclGraph :=
  G.filter (fun t => !(t.subj == u && t.obj == d))

/-- Remove all relation tuples where `u` is the subject. -/
def revokeSubject (G : AclGraph) (u : Nat) : AclGraph :=
  G.filter (fun t => !(t.subj == u))

/-- Remove all relation tuples targeting object `d`. -/
def revokeObject (G : AclGraph) (d : Nat) : AclGraph :=
  G.filter (fun t => !(t.obj == d))

theorem revokeDirect_sub (G : AclGraph) (u d : Nat) :
    GraphSub (revokeDirect G u d) G := by
  intro t ht
  exact (List.mem_filter.mp ht).1

/-- **Theorem 3 (Direct Revocation in an Isolated Object Graph)**:
    If object `d` is isolated in `G` (every tuple targeting `d` has subject `u`,
    i.e., no indirect group or parent-folder tuples target `d`), then removing
    all direct `(u, d)` tuples via `revokeDirect G u d` completely revokes `u`'s
    access to `d`. -/
theorem rebac_revoke_removes_direct (G : AclGraph) (u d : Nat)
    (h_isolated : ∀ t ∈ G, t.obj = d → t.subj = u) :
    ¬ HasPerm (revokeDirect G u d) u d := by
  apply no_incoming_tuples_denies (G := revokeDirect G u d) (d := d)
  intro t ht hobj
  have hfilt := List.mem_filter.mp ht
  have hmemG : t ∈ G := hfilt.1
  have hpred : (!(t.subj == u && t.obj == d)) = true := hfilt.2
  have hsubj : t.subj = u := h_isolated t hmemG hobj
  rw [hsubj, hobj] at hpred
  simp at hpred

/-- Symmetric Revocation Theorem (Isolated Subject Graph):
    If subject `u` is isolated in `G` (every tuple for `u` targets only `d`,
    i.e., `u` belongs to no groups or folders), then removing all direct `(u, d)`
    tuples revokes `u`'s access to `d`. -/
theorem rebac_revoke_removes_direct_isolated_subject (G : AclGraph) (u d : Nat)
    (h_isolated : ∀ t ∈ G, t.subj = u → t.obj = d) :
    ¬ HasPerm (revokeDirect G u d) u d := by
  apply no_outgoing_tuples_denies (G := revokeDirect G u d) (u := u)
  intro t ht hsubj
  have hfilt := List.mem_filter.mp ht
  have hmemG : t ∈ G := hfilt.1
  have hpred : (!(t.subj == u && t.obj == d)) = true := hfilt.2
  have hobj : t.obj = d := h_isolated t hmemG hsubj
  rw [hsubj, hobj] at hpred
  simp at hpred

/-- Revoking all tuples for subject `u` denies `u` access to every object `d`. -/
theorem rebac_revoke_subject_denies_all (G : AclGraph) (u d : Nat) :
    ¬ HasPerm (revokeSubject G u) u d := by
  apply no_outgoing_tuples_denies (G := revokeSubject G u) (u := u)
  intro t ht hsubj
  have hpred : (!(t.subj == u)) = true := (List.mem_filter.mp ht).2
  rw [hsubj] at hpred
  simp at hpred

-- ============================================================================
-- Section 4: Snapshot-Versioned Zanzibar Store and ZedToken Consistency
-- ============================================================================

/-- A Zanzibar `ZedToken` (called `Zookie` in the ATC 2019 paper) is an opaque
    consistency token encoding a snapshot revision timestamp. -/
abbrev ZedToken := Nat

/-- A snapshot-versioned Zanzibar tuple store maps each revision timestamp
    `rev : Nat` to the `AclGraph` active at that snapshot. -/
abbrev SnapshotStore := Nat → AclGraph

/-- Zanzibar `Check` with `at_least_as_fresh` consistency:
    evaluating at snapshot `evalRev` requires `evalRev ≥ minRev` (the caller's
    `ZedToken`) AND that `subj` has permission on `obj` in `store evalRev`. -/
def checkAtLeast (store : SnapshotStore) (minRev evalRev : Nat) (subj obj : Nat) : Prop :=
  evalRev ≥ minRev ∧ HasPerm (store evalRev) subj obj

/-- Extract the freshness guarantee from a successful `checkAtLeast`. -/
theorem checkAtLeast_freshness {store : SnapshotStore} {minRev evalRev u d : Nat}
    (h : checkAtLeast store minRev evalRev u d) : evalRev ≥ minRev :=
  h.1

/-- Extract graph reachability from a successful `checkAtLeast`. -/
theorem checkAtLeast_hasPerm {store : SnapshotStore} {minRev evalRev u d : Nat}
    (h : checkAtLeast store minRev evalRev u d) : HasPerm (store evalRev) u d :=
  h.2

/-- Tightening a ZedToken (`minRev₁ ≤ minRev₂`) can only narrow allowed checks. -/
theorem checkAtLeast_monotone_token {store : SnapshotStore}
    {minRev₁ minRev₂ evalRev u d : Nat}
    (hle : minRev₁ ≤ minRev₂)
    (h : checkAtLeast store minRev₂ evalRev u d) :
    checkAtLeast store minRev₁ evalRev u d :=
  ⟨Nat.le_trans hle h.1, h.2⟩

/-- In an append-only (monotone) snapshot store, permissions granted at `r₁`
    persist at every later snapshot `evalRev ≥ r₁`. -/
theorem monotone_store_preserves_perm
    (store : SnapshotStore)
    (hmono : ∀ r₁ r₂, r₁ ≤ r₂ → GraphSub (store r₁) (store r₂))
    {r₁ evalRev u d : Nat}
    (hle : r₁ ≤ evalRev)
    (hperm : HasPerm (store r₁) u d) :
    checkAtLeast store r₁ evalRev u d :=
  ⟨hle, rebac_monotone_grant (hmono r₁ evalRev hle) hperm⟩

-- ============================================================================
-- Section 5: The New-Enemy Problem & Zanzibar Prevention Theorem
-- ============================================================================

/-- Formal model of a Zanzibar New-Enemy scenario (ATC 2019, Section 2.2):
    1. User `u` is revoked from document `d` at revision `r_rev` (`¬ HasPerm (store r_rev) u d`).
    2. User `u` remains revoked for all subsequent revisions `r ≥ r_rev`.
    3. A subsequent document edit (adding sensitive content) occurs at or after
       `r_rev`, minting a `zedToken ≥ r_rev` stored alongside the new document version. -/
structure NewEnemyScenario where
  store               : SnapshotStore
  u                   : Nat
  d                   : Nat
  r_rev               : Nat
  zedToken            : ZedToken
  h_revoked_at        : ¬ HasPerm (store r_rev) u d
  h_stays_revoked     : ∀ r : Nat, r ≥ r_rev → ¬ HasPerm (store r) u d
  h_edit_after_revoke : zedToken ≥ r_rev

/-- **Theorem 4 (Zanzibar New-Enemy Prevention Theorem)**:
    If user `u` is revoked from document `d` at revision `r_rev` and remains
    revoked for all `r ≥ r_rev`, then ANY authorization check honoring a
    `ZedToken ≥ r_rev` (`evalRev ≥ zedToken ≥ r_rev`) ALWAYS denies `u`! -/
theorem zedtoken_prevents_new_enemy
    (store : SnapshotStore) (r_rev : Nat) (zedToken : ZedToken) (evalRev u d : Nat)
    (h_revoked_at : ¬ HasPerm (store r_rev) u d)
    (h_stays_revoked : ∀ r : Nat, r ≥ r_rev → ¬ HasPerm (store r) u d)
    (h_token : zedToken ≥ r_rev) :
    ¬ checkAtLeast store zedToken evalRev u d := by
  have _ := h_revoked_at
  intro ⟨h_eval, h_perm⟩
  have h_ge : evalRev ≥ r_rev := Nat.le_trans h_token h_eval
  exact h_stays_revoked evalRev h_ge h_perm

/-- Corollary: `NewEnemyScenario` always denies any `checkAtLeast` honoring its `zedToken`. -/
theorem new_enemy_scenario_always_denies (sc : NewEnemyScenario) (evalRev : Nat) :
    ¬ checkAtLeast sc.store sc.zedToken evalRev sc.u sc.d :=
  zedtoken_prevents_new_enemy sc.store sc.r_rev sc.zedToken evalRev sc.u sc.d
    sc.h_revoked_at sc.h_stays_revoked sc.h_edit_after_revoke

/-- Causal chain composition: if multiple subsequent edits advance the document's
    `ZedToken` (`r_rev ≤ zedToken₁ ≤ zedToken₂`), honoring the newer token still
    prevents the new-enemy problem. -/
theorem zedtoken_chain_prevents_new_enemy
    (store : SnapshotStore) (r_rev zedToken₁ zedToken₂ evalRev u d : Nat)
    (h_revoked_at : ¬ HasPerm (store r_rev) u d)
    (h_stays_revoked : ∀ r : Nat, r ≥ r_rev → ¬ HasPerm (store r) u d)
    (h1 : zedToken₁ ≥ r_rev)
    (h2 : zedToken₂ ≥ zedToken₁) :
    ¬ checkAtLeast store zedToken₂ evalRev u d :=
  zedtoken_prevents_new_enemy store r_rev zedToken₂ evalRev u d
    h_revoked_at h_stays_revoked (Nat.le_trans h1 h2)

-- ============================================================================
-- Section 6: Constructive Counterexample — Why Stale Reads Fail Without ZedToken
-- ============================================================================

/-- Concrete store illustrating the New-Enemy vulnerability when ZedToken is ignored:
    - Revision 1: user `10` is granted viewer access on doc `99`.
    - Revision 2 (`r_rev`): user `10` is revoked (`[]`).
    - Revision 3 (`zedToken`): sensitive edit occurs, user `10` remains revoked (`[]`). -/
def newEnemyExampleStore : SnapshotStore
  | 1 => [⟨99, REL_VIEWER, 10⟩]
  | _ => []

/-- Constructive witness showing that a stale check at `evalRev = 1` (ignoring
    `zedToken = 3`) erroneously ALLOWS the revoked user `10` to access doc `99`,
    whereas ANY `checkAtLeast` honoring `zedToken = 3` ALWAYS denies! -/
theorem stale_read_allows_new_enemy_witness :
    HasPerm (newEnemyExampleStore 1) 10 99 ∧
    (∀ evalRev : Nat, ¬ checkAtLeast newEnemyExampleStore 3 evalRev 10 99) := by
  constructor
  · exact HasPerm.direct ⟨99, REL_VIEWER, 10⟩ (by simp [newEnemyExampleStore])
  · intro evalRev
    apply zedtoken_prevents_new_enemy newEnemyExampleStore 2 3 evalRev 10 99
    · exact default_deny_empty_graph 10 99
    · intro r hr
      cases r with
      | zero => omega
      | succ n =>
        cases n with
        | zero => omega
        | succ m => exact default_deny_empty_graph 10 99
    · exact Nat.le_succ 2

-- ============================================================================
-- Section 7: Concrete Multi-Hop ReBAC Example (Group + Folder Inheritance)
-- ============================================================================

/-- Concrete graph: user `1` is a member of group `10`, group `10` can view
    folder `20`, and doc `30` has parent folder `20`. -/
def exampleHierarchyGraph : AclGraph :=
  [ ⟨10, REL_MEMBER, 1⟩,
    ⟨20, REL_VIEWER, 10⟩,
    ⟨30, REL_PARENT, 20⟩ ]

/-- User `1` transitively inherits permission on doc `30` through group `10`
    and parent folder `20`. -/
theorem example_multihop_inheritance : HasPerm exampleHierarchyGraph 1 30 := by
  apply hasPerm_of_group_membership (grp := 10)
  · simp [exampleHierarchyGraph]
  · apply hasPerm_of_parent_folder (parent := 20)
    · exact hasPerm_of_tuple (rel := REL_VIEWER) (by simp [exampleHierarchyGraph])
    · simp [exampleHierarchyGraph]

end Gift27.Zanzibar

-- ============================================================================
-- Section 8: Kernel Axiom Audit (Must show only Lean core axioms or empty)
-- ============================================================================

#print axioms Gift27.Zanzibar.default_deny_empty_graph
#print axioms Gift27.Zanzibar.rebac_monotone_grant
#print axioms Gift27.Zanzibar.rebac_revoke_removes_direct
#print axioms Gift27.Zanzibar.rebac_revoke_removes_direct_isolated_subject
#print axioms Gift27.Zanzibar.rebac_revoke_subject_denies_all
#print axioms Gift27.Zanzibar.zedtoken_prevents_new_enemy
#print axioms Gift27.Zanzibar.new_enemy_scenario_always_denies
#print axioms Gift27.Zanzibar.zedtoken_chain_prevents_new_enemy
#print axioms Gift27.Zanzibar.monotone_store_preserves_perm
#print axioms Gift27.Zanzibar.stale_read_allows_new_enemy_witness
#print axioms Gift27.Zanzibar.example_multihop_inheritance
