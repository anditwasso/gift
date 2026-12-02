-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift30: Pigeonhole Quorum Intersection, Raft Election Safety, and Log Matching -/

namespace Gift30.QuorumConsensusRaftSafety

/-! ## Section 1: Cluster, Quorum, and Pigeonhole Intersection -/

abbrev NodeId (N : Nat) := Fin N
abbrev Term := Nat
abbrev CandidateId := Nat

def Quorum {N : Nat} (Q : List (NodeId N)) : Prop := Q.Nodup ∧ 2 * Q.length > N

theorem nodup_length_le_of_subset {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), L₁.Nodup → (∀ x ∈ L₁, x ∈ L₂) → L₁.length ≤ L₂.length
  | [], _, _, _ => Nat.zero_le _
  | a :: as, L₂, hnd, hsub => by
    obtain ⟨ha_not_mem, has_nd⟩ := List.nodup_cons.mp hnd
    have ha_mem : a ∈ L₂ := hsub a (List.Mem.head _)
    have hih := nodup_length_le_of_subset as (L₂.erase a) has_nd fun x hx =>
      (List.mem_erase_of_ne (fun (heq : x = a) => ha_not_mem (heq ▸ hx))).mpr
        (hsub x (List.Mem.tail _ hx))
    have := List.length_erase_of_mem ha_mem
    have := List.length_pos_of_mem ha_mem
    simp only [List.length_cons]; omega

theorem nodup_fin_length_le {N : Nat} (L : List (Fin N)) (h : L.Nodup) : L.length ≤ N := by
  simpa [List.length_finRange] using
    nodup_length_le_of_subset L (List.finRange N) h (fun x _ => List.mem_finRange x)

theorem exists_mem_of_not_disjoint {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), ¬ (∀ x ∈ L₁, x ∉ L₂) → ∃ x, x ∈ L₁ ∧ x ∈ L₂
  | [], _, h => absurd (fun _ hx => nomatch hx) h
  | a :: as, L₂, h =>
    if ha : a ∈ L₂ then ⟨a, List.Mem.head _, ha⟩
    else
      let ⟨x, hx₁, hx₂⟩ := exists_mem_of_not_disjoint as L₂ fun hall =>
        h fun x hx => by
          cases hx with
          | head => exact ha
          | tail _ hmem => exact hall x hmem
      ⟨x, List.Mem.tail _ hx₁, hx₂⟩

/-- **Pigeonhole Quorum Intersection Theorem**. -/
theorem quorum_intersection {N : Nat} {Q₁ Q₂ : List (NodeId N)}
    (hQ₁ : Quorum Q₁) (hQ₂ : Quorum Q₂) :
    ∃ n : NodeId N, n ∈ Q₁ ∧ n ∈ Q₂ :=
  exists_mem_of_not_disjoint Q₁ Q₂ fun hdisj => by
    have hle := nodup_fin_length_le (Q₁ ++ Q₂)
      (List.nodup_append.mpr ⟨hQ₁.1, hQ₂.1, fun a ha b hb hab => hdisj a ha (hab ▸ hb)⟩)
    rw [List.length_append] at hle
    have := hQ₁.2; have := hQ₂.2; omega

/-! ## Section 2: Voting Protocol & Raft/Paxos Election Safety -/

abbrev VoteRecord (N : Nat) := NodeId N → Term → Option CandidateId

def WonElection {N : Nat} (votes : VoteRecord N) (c : CandidateId) (t : Term)
    (Q : List (NodeId N)) : Prop :=
  Quorum Q ∧ ∀ n ∈ Q, votes n t = some c

/-- **Raft / Paxos Election Safety Theorem**. -/
theorem raft_election_safety {N : Nat} (votes : VoteRecord N) (t : Term)
    (c₁ c₂ : CandidateId) (Q₁ Q₂ : List (NodeId N))
    (h₁ : WonElection votes c₁ t Q₁)
    (h₂ : WonElection votes c₂ t Q₂) :
    c₁ = c₂ := by
  obtain ⟨n, hn₁, hn₂⟩ := quorum_intersection h₁.1 h₂.1
  exact Option.some.inj ((h₁.2 n hn₁).symm.trans (h₂.2 n hn₂))

def emptyVotes (N : Nat) : VoteRecord N := fun _ _ => none

def castVote {N : Nat} (votes : VoteRecord N) (voter : NodeId N) (t : Term)
    (cand : CandidateId) : VoteRecord N :=
  fun n t' => if n = voter ∧ t' = t ∧ votes voter t = none then some cand else votes n t'

theorem castVote_monotone {N : Nat} (votes : VoteRecord N) (voter : NodeId N)
    (t_cast : Term) (cand : CandidateId) (n : NodeId N) (t : Term) (c : CandidateId)
    (h : votes n t = some c) :
    castVote votes voter t_cast cand n t = some c := by
  unfold castVote; split
  · next hcond => obtain ⟨rfl, rfl, hnone⟩ := hcond; rw [h] at hnone; cases hnone
  · exact h

/-! ## Section 3: Replicated Log & Log Matching Invariant -/

structure LogEntry where
  term : Term
  cmd  : Int
  deriving DecidableEq, Repr

abbrev Log := List LogEntry

theorem lt_length_of_getElem?_eq_some {α : Type} {L : List α} {i : Nat} {a : α}
    (h : L[i]? = some a) : i < L.length := by
  by_cases hlt : i < L.length
  · exact hlt
  · rw [List.getElem?_eq_none (Nat.le_of_not_lt hlt)] at h; cases h

def LogMatching (L₁ L₂ : Log) : Prop :=
  ∀ (idx : Nat) (e₁ e₂ : LogEntry),
    L₁[idx]? = some e₁ → L₂[idx]? = some e₂ → e₁.term = e₂.term → ∀ k ≤ idx, L₁[k]? = L₂[k]?

def ClusterLogMatching {N : Nat} (logs : NodeId N → Log) : Prop :=
  ∀ n₁ n₂ : NodeId N, LogMatching (logs n₁) (logs n₂)

theorem logMatching_refl (L : Log) : LogMatching L L := fun _ _ _ _ _ _ _ _ => rfl

theorem logMatching_symm {L₁ L₂ : Log} (h : LogMatching L₁ L₂) : LogMatching L₂ L₁ :=
  fun idx e₂ e₁ h₂ h₁ ht k hk => (h idx e₁ e₂ h₁ h₂ ht.symm k hk).symm

def IsLogPrefix (L_pre L_full : Log) : Prop :=
  L_pre.length ≤ L_full.length ∧ ∀ k < L_pre.length, L_pre[k]? = L_full[k]?

theorem logMatching_of_prefix_left {L_pre L_full L₂ : Log}
    (hpre : IsLogPrefix L_pre L_full) (hmatch : LogMatching L_full L₂) :
    LogMatching L_pre L₂ := by
  intro idx e₁ e₂ h₁ h₂ ht k hk
  have hidx := lt_length_of_getElem?_eq_some h₁
  rw [hpre.2 k (Nat.lt_of_le_of_lt hk hidx)]
  exact hmatch idx e₁ e₂ ((hpre.2 idx hidx).symm.trans h₁) h₂ ht k hk

def updateLog {N : Nat} (logs : NodeId N → Log) (target : NodeId N) (newLog : Log) :
    NodeId N → Log :=
  fun n => if n = target then newLog else logs n

structure AppendEntriesReq where
  prevLogIndex : Nat
  prevLogTerm  : Term
  entries      : List LogEntry
  deriving DecidableEq, Repr

def ValidAppendEntries (leaderLog : Log) (req : AppendEntriesReq) : Prop :=
  (∃ pe : LogEntry, leaderLog[req.prevLogIndex]? = some pe ∧ pe.term = req.prevLogTerm) ∧
  (req.prevLogIndex + 1 + req.entries.length ≤ leaderLog.length) ∧
  (∀ j < req.entries.length, leaderLog[req.prevLogIndex + 1 + j]? = req.entries[j]?)

def PrevLogMatches (followerLog : Log) (req : AppendEntriesReq) : Prop :=
  ∃ fe : LogEntry, followerLog[req.prevLogIndex]? = some fe ∧ fe.term = req.prevLogTerm

def applyAppendEntries (followerLog : Log) (req : AppendEntriesReq) : Log :=
  followerLog.take (req.prevLogIndex + 1) ++ req.entries

theorem applyAppendEntries_is_prefix {followerLog leaderLog : Log} {req : AppendEntriesReq}
    (hmatch : LogMatching followerLog leaderLog)
    (hvalid : ValidAppendEntries leaderLog req)
    (hprev : PrevLogMatches followerLog req) :
    IsLogPrefix (applyAppendEntries followerLog req) leaderLog := by
  obtain ⟨⟨pe, hpe_get, hpe_term⟩, hlen_bound, hentries⟩ := hvalid
  obtain ⟨fe, hfe_get, hfe_term⟩ := hprev
  have hprev_lt_f := lt_length_of_getElem?_eq_some hfe_get
  have htake_len : (followerLog.take (req.prevLogIndex + 1)).length = req.prevLogIndex + 1 := by
    rw [List.length_take]; omega
  have happ_len : (applyAppendEntries followerLog req).length =
      req.prevLogIndex + 1 + req.entries.length := by
    unfold applyAppendEntries; rw [List.length_append, htake_len]
  refine ⟨by rw [happ_len]; exact hlen_bound, fun k hk => ?_⟩
  rw [happ_len] at hk; unfold applyAppendEntries
  by_cases hkle : k ≤ req.prevLogIndex
  · rw [List.getElem?_append_left (by omega), List.getElem?_take_of_lt (by omega)]
    exact hmatch req.prevLogIndex fe pe hfe_get hpe_get (hfe_term.trans hpe_term.symm) k hkle
  · rw [List.getElem?_append_right (by omega), htake_len]
    simpa [show req.prevLogIndex + 1 + (k - (req.prevLogIndex + 1)) = k by omega] using
      (hentries (k - (req.prevLogIndex + 1)) (by omega)).symm

/-- **Log Matching Preservation Under `AppendEntries` RPC (`log_matching_preserved_append`)**. -/
theorem log_matching_preserved_append {N : Nat} (logs : NodeId N → Log)
    (leader follower : NodeId N) (req : AppendEntriesReq)
    (hcluster : ClusterLogMatching logs)
    (hvalid : ValidAppendEntries (logs leader) req)
    (hprev : PrevLogMatches (logs follower) req) :
    ClusterLogMatching (updateLog logs follower (applyAppendEntries (logs follower) req)) := by
  have hpre := applyAppendEntries_is_prefix (hcluster follower leader) hvalid hprev
  intro n₁ n₂; unfold updateLog; split <;> split
  · exact logMatching_refl _
  · exact logMatching_of_prefix_left hpre (hcluster leader n₂)
  · exact logMatching_symm (logMatching_of_prefix_left hpre (hcluster leader n₁))
  · exact hcluster n₁ n₂

/-- **Log Matching Preservation Under Leader Local Append**. -/
theorem log_matching_preserved_leader_append {N : Nat} (logs : NodeId N → Log)
    (leader : NodeId N) (e : LogEntry)
    (hcluster : ClusterLogMatching logs)
    (hfresh : ∀ m : NodeId N, ∀ e₂ : LogEntry,
      (logs m)[(logs leader).length]? = some e₂ → e₂.term ≠ e.term) :
    ClusterLogMatching (updateLog logs leader (logs leader ++ [e])) := by
  have hsingle : ∀ m : NodeId N, LogMatching (logs leader ++ [e]) (logs m) := by
    intro m idx e₁ e₂ h₁ h₂ ht k hk
    by_cases hlt : idx < (logs leader).length
    · rw [List.getElem?_append_left hlt] at h₁
      rw [List.getElem?_append_left (Nat.lt_of_le_of_lt hk hlt)]
      exact hcluster leader m idx e₁ e₂ h₁ h₂ ht k hk
    · by_cases heq : idx = (logs leader).length
      · subst heq
        rw [List.getElem?_append_right (Nat.le_refl _), Nat.sub_self] at h₁
        simp only [List.getElem?_cons_zero, Option.some.injEq] at h₁
        subst h₁; exact absurd ht.symm (hfresh m e₂ h₂)
      · have hgt : (logs leader ++ [e]).length ≤ idx := by
          simp only [List.length_append, List.length_singleton]; omega
        rw [List.getElem?_eq_none hgt] at h₁; cases h₁
  intro n₁ n₂; unfold updateLog; split <;> split
  · exact logMatching_refl _
  · exact hsingle n₂
  · exact logMatching_symm (hsingle n₁)
  · exact hcluster n₁ n₂

theorem log_matching_empty (N : Nat) :
    ClusterLogMatching (fun (_ : NodeId N) => ([] : Log)) := by
  intro _ _ _ _ _ h₁; simp at h₁

/-! ## Section 4: Unified Raft Cluster State & Reachability Safety -/

structure RaftState (N : Nat) where
  votes : VoteRecord N
  logs  : NodeId N → Log

def RaftState.init (N : Nat) : RaftState N := { votes := emptyVotes N, logs := fun _ => [] }

inductive RaftStep {N : Nat} : RaftState N → RaftState N → Prop where
  | castVote (s : RaftState N) (voter : NodeId N) (t : Term) (cand : CandidateId) :
      RaftStep s { s with votes := castVote s.votes voter t cand }
  | leaderAppend (s : RaftState N) (leader : NodeId N) (e : LogEntry)
      (hfresh : ∀ m : NodeId N, ∀ e₂ : LogEntry,
        (s.logs m)[(s.logs leader).length]? = some e₂ → e₂.term ≠ e.term) :
      RaftStep s { s with logs := updateLog s.logs leader (s.logs leader ++ [e]) }
  | followerAppendEntries (s : RaftState N) (leader follower : NodeId N)
      (req : AppendEntriesReq)
      (hvalid : ValidAppendEntries (s.logs leader) req)
      (hprev : PrevLogMatches (s.logs follower) req) :
      RaftStep s
        { s with logs := updateLog s.logs follower (applyAppendEntries (s.logs follower) req) }

inductive RaftReachable {N : Nat} : RaftState N → Prop where
  | init : RaftReachable (RaftState.init N)
  | step {s s' : RaftState N} : RaftReachable s → RaftStep s s' → RaftReachable s'

/-- **Unified Raft Safety Theorem**. -/
theorem raft_reachable_safety {N : Nat} {s : RaftState N} (hreach : RaftReachable s) :
    (∀ t c₁ c₂ Q₁ Q₂,
      WonElection s.votes c₁ t Q₁ → WonElection s.votes c₂ t Q₂ → c₁ = c₂) ∧
    ClusterLogMatching s.logs := by
  refine ⟨fun t c₁ c₂ Q₁ Q₂ => raft_election_safety s.votes t c₁ c₂ Q₁ Q₂, ?_⟩
  induction hreach with
  | init => exact log_matching_empty N
  | step _ hstep ih =>
    cases hstep with
    | castVote => exact ih
    | leaderAppend leader e hfresh =>
        exact log_matching_preserved_leader_append _ leader e ih hfresh
    | followerAppendEntries leader follower req hvalid hprev =>
      exact log_matching_preserved_append _ leader follower req ih hvalid hprev

end Gift30.QuorumConsensusRaftSafety
