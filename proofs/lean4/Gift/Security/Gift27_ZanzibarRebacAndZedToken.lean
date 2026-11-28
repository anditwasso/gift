-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 27: Google Zanzibar ReBAC Graph Authorization & ZedToken Snapshot Consistency.

namespace Gift27.Zanzibar

def REL_OWNER  : Nat := 1
def REL_EDITOR : Nat := 2
def REL_VIEWER : Nat := 3
def REL_MEMBER : Nat := 4
def REL_PARENT : Nat := 5

structure RelTuple where
  obj  : Nat
  rel  : Nat
  subj : Nat
  deriving DecidableEq, Repr

abbrev AclGraph := List RelTuple

def GraphSub (G₁ G₂ : AclGraph) : Prop :=
  ∀ t : RelTuple, t ∈ G₁ → t ∈ G₂

/-- Inductive ReBAC reachability (direct tuples, group membership, parent-folder inheritance). -/
inductive HasPerm (G : AclGraph) : Nat → Nat → Prop where
  | direct (t : RelTuple) (hmem : t ∈ G) : HasPerm G t.subj t.obj
  | trans (subj mid obj : Nat)
      (h1 : HasPerm G subj mid) (h2 : HasPerm G mid obj) :
      HasPerm G subj obj

theorem hasPerm_of_tuple {G : AclGraph} {obj rel subj : Nat}
    (hmem : RelTuple.mk obj rel subj ∈ G) : HasPerm G subj obj :=
  HasPerm.direct ⟨obj, rel, subj⟩ hmem

theorem hasPerm_of_group_membership {G : AclGraph} {subj grp obj : Nat}
    (hmem : RelTuple.mk grp REL_MEMBER subj ∈ G) (hgrp : HasPerm G grp obj) :
    HasPerm G subj obj :=
  HasPerm.trans subj grp obj (hasPerm_of_tuple hmem) hgrp

theorem hasPerm_of_parent_folder {G : AclGraph} {subj parent obj : Nat}
    (hpar : HasPerm G subj parent) (hlink : RelTuple.mk obj REL_PARENT parent ∈ G) :
    HasPerm G subj obj :=
  HasPerm.trans subj parent obj hpar (hasPerm_of_tuple hlink)

/-- Empty ACL graph grants zero permissions. -/
theorem default_deny_empty_graph : ∀ u d : Nat, ¬ HasPerm [] u d := by
  intro u d h
  induction h with
  | direct t hmem => cases hmem
  | trans _ _ _ _ _ ih1 _ => exact ih1

/-- Adding relation tuples (`G₁ ⊆ G₂`) monotonically preserves permissions. -/
theorem rebac_monotone_grant {G₁ G₂ : AclGraph} {u d : Nat}
    (hsub : GraphSub G₁ G₂) (hperm : HasPerm G₁ u d) : HasPerm G₂ u d := by
  induction hperm with
  | direct t hmem => exact HasPerm.direct t (hsub t hmem)
  | trans s m o _ _ ih1 ih2 => exact HasPerm.trans s m o ih1 ih2

theorem no_incoming_tuples_denies {G : AclGraph} {d : Nat}
    (hno : ∀ t ∈ G, t.obj ≠ d) : ∀ s : Nat, ¬ HasPerm G s d := by
  intro s h
  induction h with
  | direct t hmem => exact hno t hmem rfl
  | trans _ _ _ _ _ _ ih2 => exact ih2 hno

theorem no_outgoing_tuples_denies {G : AclGraph} {u : Nat}
    (hno : ∀ t ∈ G, t.subj ≠ u) : ∀ o : Nat, ¬ HasPerm G u o := by
  intro o h
  induction h with
  | direct t hmem => exact hno t hmem rfl
  | trans _ _ _ _ _ ih1 _ => exact ih1 hno

def revokeDirect (G : AclGraph) (u d : Nat) : AclGraph :=
  G.filter (fun t => !(t.subj == u && t.obj == d))

def revokeSubject (G : AclGraph) (u : Nat) : AclGraph :=
  G.filter (fun t => !(t.subj == u))

/-- Removing all direct `(u, d)` tuples in an isolated object graph revokes `u`'s access to `d`. -/
theorem rebac_revoke_removes_direct (G : AclGraph) (u d : Nat)
    (h_isolated : ∀ t ∈ G, t.obj = d → t.subj = u) :
    ¬ HasPerm (revokeDirect G u d) u d := by
  apply no_incoming_tuples_denies (G := revokeDirect G u d) (d := d)
  intro t ht hobj
  have hfilt := List.mem_filter.mp ht
  have hpred : (!(t.subj == u && t.obj == d)) = true := hfilt.2
  have hsubj : t.subj = u := h_isolated t hfilt.1 hobj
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

abbrev ZedToken := Nat
abbrev SnapshotStore := Nat → AclGraph

def checkAtLeast (store : SnapshotStore) (minRev evalRev : Nat) (subj obj : Nat) : Prop :=
  evalRev ≥ minRev ∧ HasPerm (store evalRev) subj obj

/-- Zanzibar New-Enemy Prevention: any check honoring `zedToken ≥ r_rev` denies revoked user `u`. -/
theorem zedtoken_prevents_new_enemy
    (store : SnapshotStore) (r_rev : Nat) (zedToken : ZedToken) (evalRev u d : Nat)
    (h_revoked_at : ¬ HasPerm (store r_rev) u d)
    (h_stays_revoked : ∀ r : Nat, r ≥ r_rev → ¬ HasPerm (store r) u d)
    (h_token : zedToken ≥ r_rev) :
    ¬ checkAtLeast store zedToken evalRev u d := by
  have _ := h_revoked_at
  intro ⟨h_eval, h_perm⟩
  exact h_stays_revoked evalRev (Nat.le_trans h_token h_eval) h_perm

def newEnemyExampleStore : SnapshotStore
  | 1 => [⟨99, REL_VIEWER, 10⟩]
  | _ => []

/-- Constructive witness: stale read at rev 1 allows revoked user 10, while `zedToken = 3` denies. -/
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
        | succ _ => exact default_deny_empty_graph 10 99
    · exact Nat.le_succ 2

end Gift27.Zanzibar
