-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift30: Pigeonhole Quorum Intersection, Raft Election Safety, and Log Matching -/

namespace Gift30.QuorumConsensusRaftSafety

/-! ## Section 1: Cluster, Quorum, and Pigeonhole Intersection -/

/-- Node identifier in a cluster of `N` nodes. -/
abbrev NodeId (N : Nat) := Fin N

/-- Election term number. -/
abbrev Term := Nat

/-- Candidate identifier. -/
abbrev CandidateId := Nat

/-- A quorum in a cluster of `N` nodes is a duplicate-free list of nodes -/
def Quorum {N : Nat} (Q : List (NodeId N)) : Prop :=
  Q.Nodup ∧ 2 * Q.length > N

/-- Every duplicate-free list whose elements all belong to `L₂` has length at most `L₂.length`. -/
theorem nodup_length_le_of_subset {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), L₁.Nodup → (∀ x ∈ L₁, x ∈ L₂) → L₁.length ≤ L₂.length
  | [], _, _, _ => Nat.zero_le _
  | a :: as, L₂, hnd, hsub => by
    rw [List.nodup_cons] at hnd
    obtain ⟨ha_not_mem, has_nd⟩ := hnd
    have ha_mem : a ∈ L₂ := hsub a (List.Mem.head _)
    have hsub' : ∀ x ∈ as, x ∈ L₂.erase a := by
      intro x hx
      have hne : x ≠ a := fun heq => ha_not_mem (heq ▸ hx)
      have hx2 : x ∈ L₂ := hsub x (List.Mem.tail _ hx)
      exact (List.mem_erase_of_ne hne).mpr hx2
    have hih : as.length ≤ (L₂.erase a).length :=
      nodup_length_le_of_subset as (L₂.erase a) has_nd hsub'
    have herase : (L₂.erase a).length = L₂.length - 1 := List.length_erase_of_mem ha_mem
    have hpos : 0 < L₂.length := List.length_pos_of_mem ha_mem
    simp only [List.length_cons]
    omega

/-- Any duplicate-free list of `Fin N` has length at most `N`. -/
theorem nodup_fin_length_le {N : Nat} (L : List (Fin N)) (h : L.Nodup) : L.length ≤ N := by
  have hle : L.length ≤ (List.finRange N).length :=
    nodup_length_le_of_subset L (List.finRange N) h (fun x _ => List.mem_finRange x)
  rw [List.length_finRange] at hle
  exact hle

/-- Constructive extraction of a common element from two non-disjoint lists. -/
theorem exists_mem_of_not_disjoint {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), ¬ (∀ x ∈ L₁, x ∉ L₂) → ∃ x, x ∈ L₁ ∧ x ∈ L₂
  | [], _, h => absurd (fun _ hx => nomatch hx) h
  | a :: as, L₂, h =>
    if ha : a ∈ L₂ then
      ⟨a, List.Mem.head _, ha⟩
    else
      have h' : ¬ (∀ x ∈ as, x ∉ L₂) := fun hall =>
        h (fun x hx => by
          cases hx with
          | head => exact ha
          | tail _ hmem => exact hall x hmem)
      let ⟨x, hx₁, hx₂⟩ := exists_mem_of_not_disjoint as L₂ h'
      ⟨x, List.Mem.tail _ hx₁, hx₂⟩

/-- **Pigeonhole Quorum Intersection Theorem**. -/
theorem quorum_intersection {N : Nat} {Q₁ Q₂ : List (NodeId N)}
    (hQ₁ : Quorum Q₁) (hQ₂ : Quorum Q₂) :
    ∃ n : NodeId N, n ∈ Q₁ ∧ n ∈ Q₂ := by
  apply exists_mem_of_not_disjoint Q₁ Q₂
  intro hdisj
  have hnd_app : (Q₁ ++ Q₂).Nodup := by
    rw [List.nodup_append]
    exact ⟨hQ₁.1, hQ₂.1, fun a ha b hb hab => hdisj a ha (hab ▸ hb)⟩
  have hle : (Q₁ ++ Q₂).length ≤ N := nodup_fin_length_le (Q₁ ++ Q₂) hnd_app
  rw [List.length_append] at hle
  have h1 := hQ₁.2
  have h2 := hQ₂.2
  omega

/-! ## Section 2: Voting Protocol & Raft/Paxos Election Safety -/

/-- Functional vote record: each node `n` votes for at most ONE candidate in any `term`. -/
abbrev VoteRecord (N : Nat) := NodeId N → Term → Option CandidateId

/-- Candidate `c` won the election in term `t` with quorum `Q` under vote record `votes`. -/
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
  have hv₁ : votes n t = some c₁ := h₁.2 n hn₁
  have hv₂ : votes n t = some c₂ := h₂.2 n hn₂
  rw [hv₁] at hv₂
  injection hv₂

/-- Initial vote record: no node has voted in any term. -/
def emptyVotes (N : Nat) : VoteRecord N :=
  fun _ _ => none

/-- Cast a vote by node `voter` for candidate `cand` in term `t`. -/
def castVote {N : Nat} (votes : VoteRecord N) (voter : NodeId N) (t : Term)
    (cand : CandidateId) : VoteRecord N :=
  fun n t' =>
    if n = voter ∧ t' = t ∧ votes voter t = none then
      some cand
    else
      votes n t'

/-- Monotonicity of voting: once a node has voted for `c` in term `t`, casting any -/
theorem castVote_monotone {N : Nat} (votes : VoteRecord N) (voter : NodeId N)
    (t_cast : Term) (cand : CandidateId) (n : NodeId N) (t : Term) (c : CandidateId)
    (h : votes n t = some c) :
    castVote votes voter t_cast cand n t = some c := by
  unfold castVote
  split
  · rename_i hcond
    obtain ⟨hn, ht, hnone⟩ := hcond
    subst hn
    subst ht
    rw [h] at hnone
    cases hnone
  · exact h

/-! ## Section 3: Replicated Log & Log Matching Invariant -/

/-- A replicated log entry pairing the leader's term with a state-machine command. -/
structure LogEntry where
  term : Term
  cmd  : Int
  deriving DecidableEq, Repr

/-- A node's replicated log is a list of `LogEntry` indexed from `0`. -/
abbrev Log := List LogEntry

/-- Helper: if `L[i]? = some a`, then `i < L.length`. -/
theorem lt_length_of_getElem?_eq_some {α : Type} {L : List α} {i : Nat} {a : α}
    (h : L[i]? = some a) : i < L.length := by
  by_cases hlt : i < L.length
  · exact hlt
  · have hnone : L[i]? = none := List.getElem?_eq_none (Nat.le_of_not_lt hlt)
    rw [hnone] at h
    cases h

/-- **Pairwise Log Matching Invariant** (Ongaro & Ousterhout, §5.3). -/
def LogMatching (L₁ L₂ : Log) : Prop :=
  ∀ (idx : Nat) (e₁ e₂ : LogEntry),
    L₁[idx]? = some e₁ →
    L₂[idx]? = some e₂ →
    e₁.term = e₂.term →
    ∀ k ≤ idx, L₁[k]? = L₂[k]?

/-- Cluster-wide Log Matching Invariant: every pair of nodes in the cluster -/
def ClusterLogMatching {N : Nat} (logs : NodeId N → Log) : Prop :=
  ∀ n₁ n₂ : NodeId N, LogMatching (logs n₁) (logs n₂)

/-- `LogMatching` is reflexive. -/
theorem logMatching_refl (L : Log) : LogMatching L L :=
  fun _ _ _ _ _ _ _ _ => rfl

/-- `LogMatching` is symmetric. -/
theorem logMatching_symm {L₁ L₂ : Log} (h : LogMatching L₁ L₂) : LogMatching L₂ L₁ :=
  fun idx e₂ e₁ h₂ h₁ ht k hk => (h idx e₁ e₂ h₁ h₂ ht.symm k hk).symm

/-- Predicate stating that `L_pre` is a prefix of `L_full` (indexed agreement on all valid indices). -/
def IsLogPrefix (L_pre L_full : Log) : Prop :=
  L_pre.length ≤ L_full.length ∧ ∀ k < L_pre.length, L_pre[k]? = L_full[k]?

/-- If `L_pre` is a prefix of `L_full`, and `LogMatching L_full L₂` holds, -/
theorem logMatching_of_prefix_left {L_pre L_full L₂ : Log}
    (hpre : IsLogPrefix L_pre L_full) (hmatch : LogMatching L_full L₂) :
    LogMatching L_pre L₂ := by
  intro idx e₁ e₂ h₁ h₂ ht k hk
  have hidx_lt : idx < L_pre.length := lt_length_of_getElem?_eq_some h₁
  have h₁_full : L_full[idx]? = some e₁ := by
    rw [← hpre.2 idx hidx_lt]
    exact h₁
  have hk_lt : k < L_pre.length := Nat.lt_of_le_of_lt hk hidx_lt
  rw [hpre.2 k hk_lt]
  exact hmatch idx e₁ e₂ h₁_full h₂ ht k hk

/-- Update a single node's log in a cluster log map. -/
def updateLog {N : Nat} (logs : NodeId N → Log) (target : NodeId N) (newLog : Log) :
    NodeId N → Log :=
  fun n => if n = target then newLog else logs n

/-- Raft `AppendEntries` RPC payload sent by a leader to a follower. -/
structure AppendEntriesReq where
  prevLogIndex : Nat
  prevLogTerm  : Term
  entries      : List LogEntry
  deriving DecidableEq, Repr

/-- Validity of an `AppendEntriesReq` with respect to the sender (leader) log `leaderLog`. -/
def ValidAppendEntries (leaderLog : Log) (req : AppendEntriesReq) : Prop :=
  (∃ pe : LogEntry, leaderLog[req.prevLogIndex]? = some pe ∧ pe.term = req.prevLogTerm) ∧
  (req.prevLogIndex + 1 + req.entries.length ≤ leaderLog.length) ∧
  (∀ j < req.entries.length, leaderLog[req.prevLogIndex + 1 + j]? = req.entries[j]?)

/-- Follower's `prevLogIndex`/`prevLogTerm` consistency check passes. -/
def PrevLogMatches (followerLog : Log) (req : AppendEntriesReq) : Prop :=
  ∃ fe : LogEntry, followerLog[req.prevLogIndex]? = some fe ∧ fe.term = req.prevLogTerm

/-- Result of applying an accepted `AppendEntries` RPC to `followerLog`. -/
def applyAppendEntries (followerLog : Log) (req : AppendEntriesReq) : Log :=
  followerLog.take (req.prevLogIndex + 1) ++ req.entries

/-- Core lemma: when `LogMatching followerLog leaderLog` holds, `req` is valid for -/
theorem applyAppendEntries_is_prefix {followerLog leaderLog : Log} {req : AppendEntriesReq}
    (hmatch : LogMatching followerLog leaderLog)
    (hvalid : ValidAppendEntries leaderLog req)
    (hprev : PrevLogMatches followerLog req) :
    IsLogPrefix (applyAppendEntries followerLog req) leaderLog := by
  obtain ⟨⟨pe, hpe_get, hpe_term⟩, hlen_bound, hentries⟩ := hvalid
  obtain ⟨fe, hfe_get, hfe_term⟩ := hprev
  have hprev_lt_f : req.prevLogIndex < followerLog.length :=
    lt_length_of_getElem?_eq_some hfe_get
  have htake_len : (followerLog.take (req.prevLogIndex + 1)).length = req.prevLogIndex + 1 := by
    rw [List.length_take]
    omega
  have happ_len : (applyAppendEntries followerLog req).length =
      req.prevLogIndex + 1 + req.entries.length := by
    unfold applyAppendEntries
    rw [List.length_append, htake_len]
  constructor
  · rw [happ_len]
    exact hlen_bound
  · intro k hk
    rw [happ_len] at hk
    unfold applyAppendEntries
    by_cases hkle : k ≤ req.prevLogIndex
    · have hk_lt_take : k < (followerLog.take (req.prevLogIndex + 1)).length := by
        rw [htake_len]; omega
      rw [List.getElem?_append_left hk_lt_take]
      rw [List.getElem?_take_of_lt (by omega)]
      exact hmatch req.prevLogIndex fe pe hfe_get hpe_get (hfe_term.trans hpe_term.symm) k hkle
    · have hk_ge_take : (followerLog.take (req.prevLogIndex + 1)).length ≤ k := by
        rw [htake_len]; omega
      rw [List.getElem?_append_right hk_ge_take]
      rw [htake_len]
      have hj_lt : k - (req.prevLogIndex + 1) < req.entries.length := by omega
      have hidx_eq : req.prevLogIndex + 1 + (k - (req.prevLogIndex + 1)) = k := by omega
      have hsync := hentries (k - (req.prevLogIndex + 1)) hj_lt
      rw [hidx_eq] at hsync
      exact hsync.symm

/-- **Log Matching Preservation Under `AppendEntries` RPC (`log_matching_preserved_append`)**. -/
theorem log_matching_preserved_append {N : Nat} (logs : NodeId N → Log)
    (leader follower : NodeId N) (req : AppendEntriesReq)
    (hcluster : ClusterLogMatching logs)
    (hvalid : ValidAppendEntries (logs leader) req)
    (hprev : PrevLogMatches (logs follower) req) :
    ClusterLogMatching (updateLog logs follower (applyAppendEntries (logs follower) req)) := by
  have hpre : IsLogPrefix (applyAppendEntries (logs follower) req) (logs leader) :=
    applyAppendEntries_is_prefix (hcluster follower leader) hvalid hprev
  intro n₁ n₂
  unfold updateLog
  split <;> split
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
      have hk_lt : k < (logs leader).length := Nat.lt_of_le_of_lt hk hlt
      rw [List.getElem?_append_left hk_lt]
      exact hcluster leader m idx e₁ e₂ h₁ h₂ ht k hk
    · by_cases heq : idx = (logs leader).length
      · subst heq
        have hge : (logs leader).length ≤ (logs leader).length := Nat.le_refl _
        rw [List.getElem?_append_right hge, Nat.sub_self] at h₁
        simp only [List.getElem?_cons_zero] at h₁
        injection h₁ with he₁
        subst he₁
        exact absurd ht.symm (hfresh m e₂ h₂)
      · have hgt : (logs leader ++ [e]).length ≤ idx := by
          simp only [List.length_append, List.length_singleton]
          omega
        rw [List.getElem?_eq_none hgt] at h₁
        cases h₁
  intro n₁ n₂
  unfold updateLog
  split <;> split
  · exact logMatching_refl _
  · exact hsingle n₂
  · exact logMatching_symm (hsingle n₁)
  · exact hcluster n₁ n₂

/-- Initial cluster with all empty logs trivially satisfies `ClusterLogMatching`. -/
theorem log_matching_empty (N : Nat) :
    ClusterLogMatching (fun (_ : NodeId N) => ([] : Log)) := by
  intro _ _ idx _ _ h₁
  simp at h₁

/-! ## Section 4: Unified Raft Cluster State & Reachability Safety -/

/-- Unified Raft cluster state combining per-node vote records and replicated logs. -/
structure RaftState (N : Nat) where
  votes : VoteRecord N
  logs  : NodeId N → Log

/-- Initial Raft cluster state: no votes cast, all logs empty. -/
def RaftState.init (N : Nat) : RaftState N :=
  { votes := emptyVotes N, logs := fun _ => [] }

/-- Single-step Raft protocol transitions (voting, leader append, follower `AppendEntries`). -/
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
      RaftStep s { s with logs := updateLog s.logs follower (applyAppendEntries (s.logs follower) req) }

/-- Reflexive-transitive reachability from `RaftState.init N`. -/
inductive RaftReachable {N : Nat} : RaftState N → Prop where
  | init : RaftReachable (RaftState.init N)
  | step {s s' : RaftState N} : RaftReachable s → RaftStep s s' → RaftReachable s'

/-- **Unified Raft Safety Theorem**. -/
theorem raft_reachable_safety {N : Nat} {s : RaftState N} (hreach : RaftReachable s) :
    (∀ t c₁ c₂ Q₁ Q₂,
      WonElection s.votes c₁ t Q₁ → WonElection s.votes c₂ t Q₂ → c₁ = c₂) ∧
    ClusterLogMatching s.logs := by
  constructor
  · intro t c₁ c₂ Q₁ Q₂ h₁ h₂
    exact raft_election_safety s.votes t c₁ c₂ Q₁ Q₂ h₁ h₂
  · induction hreach with
    | init => exact log_matching_empty N
    | step _ hstep ih =>
      cases hstep with
      | castVote => exact ih
      | leaderAppend leader e hfresh =>
        exact log_matching_preserved_leader_append _ leader e ih hfresh
      | followerAppendEntries leader follower req hvalid hprev =>
        exact log_matching_preserved_append _ leader follower req ih hvalid hprev

end Gift30.QuorumConsensusRaftSafety
