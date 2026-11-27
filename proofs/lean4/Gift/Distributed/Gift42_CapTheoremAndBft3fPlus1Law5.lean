-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-!
# Gift42_CapTheoremAndBft3fPlus1Law5.lean

Self-contained Lean 4.36.0 (pure core, zero Mathlib) formalization and machine-checked
proofs of **Gift's Fundamental Law #5 (Machine-Checked Distributed Limits)**:

1. **Gilbert-Lynch CAP Theorem (2002)** (`cap_theorem_impossibility`):
   In a two-node partitioned network (`NodeA`, `NodeB`) where no messages are delivered
   across the partition, `NodeA` receives `write(v₁)` (changing initial `v₀` to `v₁ ≠ v₀`)
   and `NodeB` receives `read()`. Under **Availability** (both nodes respond without
   waiting for cross-partition messages), `NodeB`'s local state and response are
   indistinguishable from the execution where `write(v₁)` never happened, forcing `NodeB`
   to return `v₀` and violating **Linearizability (Strong Consistency)**.
   We also exhibit constructive witnesses proving **CP** (dropping Availability) and
   **AP** (dropping Linearizability) are individually satisfiable.

2. **Byzantine Fault Tolerance ($N \ge 3f + 1$)**:
   - `bft_quorum_intersection_size`: For `N ≥ 3 * f + 1` and two duplicate-free BFT
     quorums `Q₁, Q₂ : List (Fin N)` with `|Q₁| ≥ N - f` and `|Q₂| ≥ N - f`, their
     intersection contains at least `f + 1` distinct nodes.
   - `bft_quorum_honest_intersection`: For any Byzantine set `B : List (Fin N)` with
     `|B| ≤ f`, there ALWAYS exists an **honest** node `h ∈ Q₁ ∩ Q₂` with `h ∉ B`.
   - `bft_safety_no_conflicting_commits`: If every honest node signs at most one value
     per view, NO two conflicting values (`v₁ ≠ v₂`) can both obtain BFT quorums in the
     same view.
   - `bft_liveness_honest_quorum_exists`: Even if all `f` Byzantine nodes are silent, the
     remaining honest nodes still form a valid BFT quorum of size `≥ N - f`.
   - `bft_3f_tightness_counterexample`: For `N = 3, f = 1` (`N = 3f`), two quorums of
     size `N - f = 2` can intersect solely at the single Byzantine node, showing
     `N ≥ 3f + 1` is tight.

Verification target:
  `lean Gift42_CapTheoremAndBft3fPlus1Law5.lean`
  (exit code 0, zero `sorry`, zero custom `axiom`, zero `admit`).
-/

namespace Gift42.CapTheoremAndBft3fPlus1Law5

/-! ============================================================================
    SECTION 1: GILBERT-LYNCH CAP THEOREM (TWO-NODE PARTITIONED REGISTER)
    ============================================================================ -/

/-- The two nodes separated by a network partition. -/
inductive CapNode where
  | NodeA
  | NodeB
  deriving DecidableEq, Repr

/-- Client operations on a distributed read/write register. -/
inductive RegOp (Val : Type) where
  | write (v : Val)
  | read
  deriving DecidableEq, Repr

/-- Responses returned by a distributed register node. -/
inductive RegResp (Val : Type) where
  | ack
  | val (v : Val)
  deriving DecidableEq, Repr

/-- A deterministic distributed register protocol over `{NodeA, NodeB}`.
    Each node maintains local state, handles local client operations (`stepOp`),
    and handles incoming peer messages (`stepRecv`). Returning `none` models
    blocking (refusing to answer until cross-partition communication succeeds). -/
structure RegisterProtocol (Val : Type) where
  State : Type
  Msg : Type
  init : CapNode → State
  stepOp : CapNode → State → RegOp Val → State × Option (RegResp Val) × List Msg
  stepRecv : CapNode → State → Msg → State × List Msg

/-- Global cluster configuration: local states of `NodeA` and `NodeB`,
    plus in-flight cross-partition message buffers in each direction. -/
structure ClusterState {Val : Type} (P : RegisterProtocol Val) where
  stateA : P.State
  stateB : P.State
  bufAtoB : List P.Msg
  bufBtoA : List P.Msg

/-- Initial cluster configuration before any operations or messages. -/
def initCluster {Val : Type} (P : RegisterProtocol Val) : ClusterState P :=
  { stateA := P.init CapNode.NodeA
    stateB := P.init CapNode.NodeB
    bufAtoB := []
    bufBtoA := [] }

/-- Execute a local client operation on `NodeA`. Any outgoing messages are placed
    into `bufAtoB` (never delivered while partitioned). `NodeB`'s local state is unchanged. -/
def execOpA {Val : Type} (P : RegisterProtocol Val) (c : ClusterState P) (op : RegOp Val) :
    ClusterState P × Option (RegResp Val) :=
  let (stA', resp, msgs) := P.stepOp CapNode.NodeA c.stateA op
  ({ stateA := stA'
     stateB := c.stateB
     bufAtoB := c.bufAtoB ++ msgs
     bufBtoA := c.bufBtoA }, resp)

/-- Execute a local client operation on `NodeB`. Any outgoing messages are placed
    into `bufBtoA` (never delivered while partitioned). `NodeA`'s local state is unchanged. -/
def execOpB {Val : Type} (P : RegisterProtocol Val) (c : ClusterState P) (op : RegOp Val) :
    ClusterState P × Option (RegResp Val) :=
  let (stB', resp, msgs) := P.stepOp CapNode.NodeB c.stateB op
  ({ stateA := c.stateA
     stateB := stB'
     bufAtoB := c.bufAtoB
     bufBtoA := c.bufBtoA ++ msgs }, resp)

/-- Partitioned execution relation: only local operations on `NodeA` or `NodeB`
    occur; NO cross-partition messages are ever delivered across the partition. -/
inductive PartitionedReach {Val : Type} (P : RegisterProtocol Val) :
    ClusterState P → ClusterState P → Prop where
  | refl (c : ClusterState P) : PartitionedReach P c c
  | stepA {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedReach P c₁ c₂ →
      PartitionedReach P c₁ (execOpA P c₂ op).1
  | stepB {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedReach P c₁ c₂ →
      PartitionedReach P c₁ (execOpB P c₂ op).1

/-- Any sequence of partitioned operations performed solely on `NodeA` leaves
    `NodeB`'s local state completely unchanged. -/
inductive PartitionedOnlyA {Val : Type} (P : RegisterProtocol Val) :
    ClusterState P → ClusterState P → Prop where
  | refl (c : ClusterState P) : PartitionedOnlyA P c c
  | stepA {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedOnlyA P c₁ c₂ →
      PartitionedOnlyA P c₁ (execOpA P c₂ op).1

/-- **Partition Indistinguishability Lemma**:
    Under a network partition where no messages cross from `NodeA` to `NodeB`,
    any sequence of operations on `NodeA` preserves `NodeB`'s local state identically. -/
theorem partition_nodeB_state_invariant {Val : Type} (P : RegisterProtocol Val)
    {c₁ c₂ : ClusterState P} (h : PartitionedOnlyA P c₁ c₂) :
    c₂.stateB = c₁.stateB := by
  induction h with
  | refl => rfl
  | stepA _ _ ih => exact ih

/-- Because `NodeB` is deterministic and its local state is unchanged by any
    partitioned activity on `NodeA`, `NodeB`'s response to `read()` is identical
    in both executions. -/
theorem partition_indistinguishability {Val : Type} (P : RegisterProtocol Val)
    {c₁ c₂ : ClusterState P} (h : PartitionedOnlyA P c₁ c₂) :
    (execOpB P c₂ RegOp.read).2 = (execOpB P c₁ RegOp.read).2 := by
  have hst : c₂.stateB = c₁.stateB := partition_nodeB_state_invariant P h
  unfold execOpB
  rw [hst]

/-- **Execution `E₀` (No-write partitioned execution)**:
    Starting from initial state (`v₀`), `NodeB` immediately serves `read()`. -/
def execE0_readResp {Val : Type} (P : RegisterProtocol Val) : Option (RegResp Val) :=
  (execOpB P (initCluster P) RegOp.read).2

/-- **Execution `E₁` (Write-then-read partitioned execution)**:
    Starting from initial state (`v₀`), `NodeA` serves `write(v₁)` under partition
    (messages to `NodeB` are undelivered), and then `NodeB` serves `read()`. -/
def execE1_afterWrite {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) :
    ClusterState P × Option (RegResp Val) :=
  execOpA P (initCluster P) (RegOp.write v₁)

def execE1_writeResp {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) : Option (RegResp Val) :=
  (execE1_afterWrite P v₁).2

def execE1_readResp {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) : Option (RegResp Val) :=
  (execOpB P (execE1_afterWrite P v₁).1 RegOp.read).2

/-- **Indistinguishability between `E₀` and `E₁` at `NodeB`**:
    `NodeB` produces the exact same response in `E₁` as in `E₀`. -/
theorem execE1_eq_execE0_at_nodeB {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) :
    execE1_readResp P v₁ = execE0_readResp P := by
  have hreach : PartitionedOnlyA P (initCluster P) (execE1_afterWrite P v₁).1 :=
    PartitionedOnlyA.stepA (RegOp.write v₁) (PartitionedOnlyA.refl (initCluster P))
  exact partition_indistinguishability P hreach

/-- **Availability (under Partition)**:
    Every non-failing node must return a valid response to every client operation
    without waiting for cross-partition messages. Specifically:
    - `NodeA` responds with `ack` to `write(v)` from the initial state;
    - `NodeB` responds with some value `val r` to `read()` in any partitioned state
      reachable from `initCluster` via operations on `NodeA`. -/
structure Available {Val : Type} (P : RegisterProtocol Val) : Prop where
  writeA_responds : ∀ v : Val, execE1_writeResp P v = some RegResp.ack
  readB_responds : ∀ {c : ClusterState P}, PartitionedOnlyA P (initCluster P) c →
    ∃ r : Val, (execOpB P c RegOp.read).2 = some (RegResp.val r)

/-- **Linearizability (Strong Consistency)** for a register initialized to `v₀`:
    1. In execution `E₀` (no writes have occurred), any completed `read()` on `NodeB`
       MUST return the initial value `v₀`.
    2. In execution `E₁` (where `write(v₁)` completed with `ack` on `NodeA` strictly
       before `read()` was invoked on `NodeB`), any completed `read()` on `NodeB`
       MUST return `v₁`. -/
structure Linearizable {Val : Type} (P : RegisterProtocol Val) (v₀ : Val) : Prop where
  initial_read_returns_v0 :
    ∀ r : Val, execE0_readResp P = some (RegResp.val r) → r = v₀
  read_after_write_returns_v1 :
    ∀ v₁ r : Val,
      execE1_writeResp P v₁ = some RegResp.ack →
      execE1_readResp P v₁ = some (RegResp.val r) →
      r = v₁

/-- **Gilbert-Lynch CAP Theorem (`cap_theorem_impossibility`)**:
    For any value domain with at least two distinct values `v₀ ≠ v₁`, NO deterministic
    distributed register protocol can simultaneously guarantee **Availability** AND
    **Linearizability** under a network partition! -/
theorem cap_theorem_impossibility {Val : Type} (v₀ v₁ : Val) (hne : v₁ ≠ v₀)
    (P : RegisterProtocol Val) :
    ¬ (Available P ∧ Linearizable P v₀) := by
  intro ⟨hAvail, hLin⟩
  -- 1. By Availability in E₀, NodeB must respond to read() with some value r₀.
  obtain ⟨r₀, hr₀⟩ := hAvail.readB_responds (PartitionedOnlyA.refl (initCluster P))
  -- 2. By Linearizability in E₀ (no write ever happened), r₀ must equal v₀.
  have hr₀_eq_v0 : r₀ = v₀ := hLin.initial_read_returns_v0 r₀ hr₀
  -- 3. By Availability in E₁, NodeA completes write(v₁) with ack.
  have hWriteAck : execE1_writeResp P v₁ = some RegResp.ack := hAvail.writeA_responds v₁
  -- 4. By Partition Indistinguishability, NodeB's response in E₁ equals its response in E₀.
  have hReadE1 : execE1_readResp P v₁ = some (RegResp.val r₀) := by
    rw [execE1_eq_execE0_at_nodeB P v₁]
    exact hr₀
  -- 5. By Linearizability in E₁ (read after completed write(v₁)), r₀ must equal v₁.
  have hr₀_eq_v1 : r₀ = v₁ := hLin.read_after_write_returns_v1 v₁ r₀ hWriteAck hReadE1
  -- 6. Contradiction: v₁ = r₀ = v₀, contradicting v₁ ≠ v₀.
  exact hne (hr₀_eq_v1.symm.trans hr₀_eq_v0)

/-! ### Tightness Witnesses: CP (Consistent, Not Available) and AP (Available, Not Linearizable) -/

/-- A **CP** protocol: refuses to acknowledge writes during a partition (returns `none`),
    preserving Linearizability vacuously for partitioned writes while sacrificing Availability. -/
def cpProtocol {Val : Type} (v₀ : Val) : RegisterProtocol Val where
  State := Val
  Msg := Val
  init := fun _ => v₀
  stepOp := fun _ st op =>
    match op with
    | RegOp.write _ => (st, none, [])
    | RegOp.read => (st, some (RegResp.val st), [])
  stepRecv := fun _ _ v => (v, [])

theorem cpProtocol_linearizable {Val : Type} (v₀ : Val) :
    Linearizable (cpProtocol v₀) v₀ where
  initial_read_returns_v0 := by
    intro r hr
    simp [execE0_readResp, execOpB, initCluster, cpProtocol] at hr
    exact hr.symm
  read_after_write_returns_v1 := by
    intro v₁ r hw _
    simp [execE1_writeResp, execE1_afterWrite, execOpA, initCluster, cpProtocol] at hw

/-- An **AP** protocol: both nodes always respond immediately from local state,
    achieving Availability while sacrificing Linearizability under a partition. -/
def apProtocol {Val : Type} (v₀ : Val) : RegisterProtocol Val where
  State := Val
  Msg := Val
  init := fun _ => v₀
  stepOp := fun _ st op =>
    match op with
    | RegOp.write v => (v, some RegResp.ack, [v])
    | RegOp.read => (st, some (RegResp.val st), [])
  stepRecv := fun _ _ v => (v, [])

theorem apProtocol_available {Val : Type} (v₀ : Val) :
    Available (apProtocol v₀) where
  writeA_responds := by
    intro v
    simp [execE1_writeResp, execE1_afterWrite, execOpA, initCluster, apProtocol]
  readB_responds := by
    intro c _
    exact ⟨c.stateB, rfl⟩


/-! ============================================================================
    SECTION 2: LIST & PIGEONHOLE COMBINATORICS ON `Fin N`
    ============================================================================ -/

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

/-- Partitioning a list by a boolean predicate preserves total length. -/
theorem length_filter_add_length_filter_not {α : Type} (p : α → Bool) :
    ∀ (L : List α), (L.filter p).length + (L.filter (fun x => !p x)).length = L.length
  | [] => rfl
  | a :: as => by
    have ih := length_filter_add_length_filter_not p as
    cases hpa : p a <;> simp [List.filter, hpa] <;> omega

/-- Filtering a duplicate-free list preserves `Nodup`. -/
theorem nodup_filter {α : Type} (p : α → Bool) :
    ∀ {L : List α}, L.Nodup → (L.filter p).Nodup
  | [], _ => List.nodup_nil
  | a :: as, hnd => by
    rw [List.nodup_cons] at hnd
    obtain ⟨ha, has⟩ := hnd
    have ih := nodup_filter p has
    cases hpa : p a with
    | false =>
      simp only [List.filter, hpa]
      exact ih
    | true =>
      simp only [List.filter, hpa]
      rw [List.nodup_cons]
      exact ⟨fun hmem => ha (List.mem_filter.mp hmem).1, ih⟩

/-- Constructive extraction: if `L₁` is NOT a subset of `L₂`, there exists `x ∈ L₁` with `x ∉ L₂`. -/
theorem exists_mem_not_mem {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), ¬ (∀ x ∈ L₁, x ∈ L₂) → ∃ x, x ∈ L₁ ∧ x ∉ L₂
  | [], _, h => absurd (fun _ hx => nomatch hx) h
  | a :: as, L₂, h =>
    if ha : a ∈ L₂ then
      have h' : ¬ (∀ x ∈ as, x ∈ L₂) := fun hall =>
        h (fun x hx => by
          cases hx with
          | head => exact ha
          | tail _ hmem => exact hall x hmem)
      let ⟨x, hx₁, hx₂⟩ := exists_mem_not_mem as L₂ h'
      ⟨x, List.Mem.tail _ hx₁, hx₂⟩
    else
      ⟨a, List.Mem.head _, ha⟩


/-! ============================================================================
    SECTION 3: BYZANTINE FAULT TOLERANCE (N ≥ 3f + 1 HONEST QUORUM INTERSECTION)
    ============================================================================ -/

/-- A BFT quorum in a cluster of `N` nodes tolerating up to `f` Byzantine faults:
    a duplicate-free list of at least `N - f` nodes. -/
def BftQuorum {N : Nat} (f : Nat) (Q : List (Fin N)) : Prop :=
  Q.Nodup ∧ Q.length ≥ N - f

/-- **BFT Quorum Intersection Cardinality Lemma**:
    When `N ≥ 3 * f + 1` and `Q₁, Q₂` are BFT quorums (`Nodup`, `|Q₁| ≥ N - f`, `|Q₂| ≥ N - f`),
    the intersection `Q₁ ∩ Q₂` contains at least `f + 1` distinct nodes. -/
theorem bft_quorum_intersection_size {N f : Nat}
    (hN : N ≥ 3 * f + 1)
    {Q₁ Q₂ : List (Fin N)}
    (hQ₁ : BftQuorum f Q₁) (hQ₂ : BftQuorum f Q₂) :
    (Q₁.filter (fun x => decide (x ∈ Q₂))).length ≥ f + 1 := by
  let p : Fin N → Bool := fun x => decide (x ∈ Q₂)
  let I := Q₁.filter p
  let Q₁_only := Q₁.filter (fun x => !p x)
  have hpart : I.length + Q₁_only.length = Q₁.length :=
    length_filter_add_length_filter_not p Q₁
  have hnd_only : Q₁_only.Nodup := nodup_filter (fun x => !p x) hQ₁.1
  have hnd_app : (Q₁_only ++ Q₂).Nodup := by
    rw [List.nodup_append]
    refine ⟨hnd_only, hQ₂.1, ?_⟩
    intro a ha b hb hab
    have ha_filt := (List.mem_filter.mp ha).2
    have ha_in_Q2 : a ∈ Q₂ := hab ▸ hb
    simp [p, ha_in_Q2] at ha_filt
  have hle : (Q₁_only ++ Q₂).length ≤ N := nodup_fin_length_le (Q₁_only ++ Q₂) hnd_app
  rw [List.length_append] at hle
  have h1 := hQ₁.2
  have h2 := hQ₂.2
  show I.length ≥ f + 1
  omega

/-- **PBFT / HotStuff $3f + 1$ Honest Quorum Intersection Theorem (`bft_quorum_honest_intersection`)**:
    When `N ≥ 3 * f + 1`, the Byzantine node set `B : List (Fin N)` satisfies `B.length ≤ f`,
    and `Q₁, Q₂ : List (Fin N)` are two BFT quorums (`Nodup`, `Q₁.length ≥ N - f`, `Q₂.length ≥ N - f`),
    there ALWAYS exists an **HONEST** node `h : Fin N` (`h ∉ B`) in `Q₁ ∩ Q₂`! -/
theorem bft_quorum_honest_intersection {N f : Nat}
    (hN : N ≥ 3 * f + 1)
    (B Q₁ Q₂ : List (Fin N))
    (hB : B.length ≤ f)
    (hQ₁_nd : Q₁.Nodup) (hQ₁_len : Q₁.length ≥ N - f)
    (hQ₂_nd : Q₂.Nodup) (hQ₂_len : Q₂.length ≥ N - f) :
    ∃ h : Fin N, h ∈ Q₁ ∧ h ∈ Q₂ ∧ h ∉ B := by
  let I := Q₁.filter (fun x => decide (x ∈ Q₂))
  have hI_len : I.length ≥ f + 1 :=
    bft_quorum_intersection_size hN ⟨hQ₁_nd, hQ₁_len⟩ ⟨hQ₂_nd, hQ₂_len⟩
  have hI_nd : I.Nodup := nodup_filter (fun x => decide (x ∈ Q₂)) hQ₁_nd
  have hnot_sub : ¬ (∀ x ∈ I, x ∈ B) := by
    intro hsub
    have hle : I.length ≤ B.length := nodup_length_le_of_subset I B hI_nd hsub
    omega
  obtain ⟨h, hhI, hhNotB⟩ := exists_mem_not_mem I B hnot_sub
  have hhFilt := List.mem_filter.mp hhI
  exact ⟨h, hhFilt.1, of_decide_eq_true hhFilt.2, hhNotB⟩


/-! ============================================================================
    SECTION 4: BFT SAFETY (NO CONFLICTING COMMITS IN THE SAME VIEW)
    ============================================================================ -/

/-- View / round number in a BFT consensus protocol (PBFT, Tendermint, HotStuff). -/
abbrev View := Nat

/-- Honest-node single-signing invariant: every honest node (`h ∉ B`) signs at most
    one value per view. Byzantine nodes (`b ∈ B`) are unconstrained and may equivocate
    arbitrarily (signing multiple conflicting values in the same view). -/
def HonestSingleSign {N : Nat} {Val : Type}
    (B : List (Fin N)) (Signed : Fin N → View → Val → Prop) : Prop :=
  ∀ h : Fin N, h ∉ B → ∀ (view : View) (v₁ v₂ : Val),
    Signed h view v₁ → Signed h view v₂ → v₁ = v₂

/-- A value `v` obtains a BFT quorum certificate in `view` if a BFT quorum `Q`
    (duplicate-free, `|Q| ≥ N - f`) of nodes all signed `(view, v)`. -/
def HasBftQuorumCert {N : Nat} {Val : Type}
    (f : Nat) (Signed : Fin N → View → Val → Prop)
    (view : View) (v : Val) (Q : List (Fin N)) : Prop :=
  BftQuorum f Q ∧ ∀ n ∈ Q, Signed n view v

/-- **BFT Safety — No Conflicting Commits (`bft_safety_no_conflicting_commits`)**:
    When `N ≥ 3 * f + 1`, `B.length ≤ f`, and every honest node signs at most one
    value per view, NO two conflicting values (`v₁ ≠ v₂`) can both obtain BFT quorum
    certificates in the same view! -/
theorem bft_safety_no_conflicting_commits {N f : Nat} {Val : Type}
    (hN : N ≥ 3 * f + 1)
    (B : List (Fin N)) (hB : B.length ≤ f)
    (Signed : Fin N → View → Val → Prop)
    (hHonest : HonestSingleSign B Signed)
    (view : View) (v₁ v₂ : Val)
    (Q₁ Q₂ : List (Fin N))
    (hCert₁ : HasBftQuorumCert f Signed view v₁ Q₁)
    (hCert₂ : HasBftQuorumCert f Signed view v₂ Q₂) :
    v₁ = v₂ := by
  obtain ⟨h, hh₁, hh₂, hhHonest⟩ :=
    bft_quorum_honest_intersection hN B Q₁ Q₂ hB
      hCert₁.1.1 hCert₁.1.2 hCert₂.1.1 hCert₂.1.2
  have hs₁ : Signed h view v₁ := hCert₁.2 h hh₁
  have hs₂ : Signed h view v₂ := hCert₂.2 h hh₂
  exact hHonest h hhHonest view v₁ v₂ hs₁ hs₂

/-- Negated form: conflicting values (`v₁ ≠ v₂`) cannot both obtain BFT quorums in the same view. -/
theorem bft_safety_not_both_conflicting {N f : Nat} {Val : Type}
    (hN : N ≥ 3 * f + 1)
    (B : List (Fin N)) (hB : B.length ≤ f)
    (Signed : Fin N → View → Val → Prop)
    (hHonest : HonestSingleSign B Signed)
    (view : View) {v₁ v₂ : Val} (hne : v₁ ≠ v₂) :
    ¬ (∃ Q₁ Q₂, HasBftQuorumCert f Signed view v₁ Q₁ ∧ HasBftQuorumCert f Signed view v₂ Q₂) := by
  intro ⟨Q₁, Q₂, hCert₁, hCert₂⟩
  exact hne (bft_safety_no_conflicting_commits hN B hB Signed hHonest view v₁ v₂ Q₁ Q₂ hCert₁ hCert₂)


/-! ============================================================================
    SECTION 5: BFT LIVENESS (HONEST QUORUM AVAILABILITY) & 3f TIGHTNESS
    ============================================================================ -/

/-- **BFT Liveness — Honest Quorum Availability**:
    When `B.length ≤ f`, the set of all honest nodes (`h ∉ B`) forms a valid BFT quorum
    of size `≥ N - f`. Hence consensus can still make progress even if all `f` Byzantine
    nodes crash or remain completely silent. -/
theorem bft_liveness_honest_quorum_exists {N f : Nat}
    (B : List (Fin N)) (hB : B.length ≤ f) :
    ∃ H : List (Fin N), BftQuorum f H ∧ ∀ h ∈ H, h ∉ B := by
  let allNodes := List.finRange N
  let p : Fin N → Bool := fun x => decide (x ∈ B)
  let inB := allNodes.filter p
  let H := allNodes.filter (fun x => !p x)
  have hnd_all : allNodes.Nodup := List.nodup_finRange N
  have hpart : inB.length + H.length = allNodes.length :=
    length_filter_add_length_filter_not p allNodes
  have hall_len : allNodes.length = N := List.length_finRange
  have hinB_nd : inB.Nodup := nodup_filter p hnd_all
  have hinB_sub : ∀ x ∈ inB, x ∈ B := fun x hx =>
    of_decide_eq_true (List.mem_filter.mp hx).2
  have hinB_le : inB.length ≤ B.length := nodup_length_le_of_subset inB B hinB_nd hinB_sub
  have hH_nd : H.Nodup := nodup_filter (fun x => !p x) hnd_all
  have hH_len : H.length ≥ N - f := by omega
  refine ⟨H, ⟨hH_nd, hH_len⟩, ?_⟩
  intro h hh
  have hfilt := (List.mem_filter.mp hh).2
  intro hmem
  simp [p, hmem] at hfilt

/-- **Tightness of `N ≥ 3f + 1`**:
    At `N = 3, f = 1` (`N = 3 * f`), two valid quorums of size `N - f = 2`
    (`Q₁ = [0, 1]`, `Q₂ = [1, 2]`) can intersect exclusively at the single Byzantine
    node `B = [1]`, enabling split-brain equivocation. -/
theorem bft_3f_tightness_counterexample :
    ∃ (B Q₁ Q₂ : List (Fin 3)),
      B.length ≤ 1 ∧
      BftQuorum 1 Q₁ ∧
      BftQuorum 1 Q₂ ∧
      ∀ h : Fin 3, h ∈ Q₁ → h ∈ Q₂ → h ∈ B := by
  refine ⟨[⟨1, by omega⟩], [⟨0, by omega⟩, ⟨1, by omega⟩], [⟨1, by omega⟩, ⟨2, by omega⟩], ?_⟩
  refine ⟨by decide, ⟨by decide, by decide⟩, ⟨by decide, by decide⟩, ?_⟩
  intro h h1 h2
  simp only [List.mem_cons, List.not_mem_nil, or_false] at h1 h2 ⊢
  rcases h1 with rfl | rfl
  · simp at h2
  · rfl

end Gift42.CapTheoremAndBft3fPlus1Law5

/-! ============================================================================
    SECTION 6: KERNEL AXIOM AUDIT
    ============================================================================ -/

#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.partition_nodeB_state_invariant
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.partition_indistinguishability
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.cap_theorem_impossibility
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.cpProtocol_linearizable
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.apProtocol_available
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_quorum_intersection_size
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_quorum_honest_intersection
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_safety_no_conflicting_commits
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_safety_not_both_conflicting
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_liveness_honest_quorum_exists
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.bft_3f_tightness_counterexample


/-! ============================================================================
    SECTION 7: FLP (1985) ASYNCHRONOUS DETERMINISTIC CRASH-FAULT CONSENSUS IMPOSSIBILITY
    ============================================================================ -/

namespace Gift42.CapTheoremAndBft3fPlus1Law5

/-- Deterministic asynchronous consensus protocol over `N` processes (`Fin N`)
    deciding binary values (`Bool`).
    Each process starts from `init p input`, exposes a local decision register
    `decision st : Option Bool`, and executes atomic deterministic transitions
    `deliver p st om` upon receiving either no message (`none`) or an in-flight
    message (`some m`), producing a new local state and outgoing `(dest, msg)` pairs. -/
structure AsyncProtocol (N : Nat) where
  LocalState : Type
  Msg : Type
  init : Fin N → Bool → LocalState
  decision : LocalState → Option Bool
  deliver : Fin N → LocalState → Option Msg → LocalState × List (Fin N × Msg)

/-- Global configuration of an asynchronous distributed system:
    local states of all `N` processes plus the unordered pool of in-flight messages. -/
structure AsyncConfig {N : Nat} (P : AsyncProtocol N) where
  procState : Fin N → P.LocalState
  msgPool : List (Fin N × P.Msg)

/-- Initial global configuration for a given binary input assignment `inputs : Fin N → Bool`
    and an empty message pool. -/
def initAsyncConfig {N : Nat} (P : AsyncProtocol N) (inputs : Fin N → Bool) : AsyncConfig P :=
  { procState := fun p => P.init p (inputs p)
    msgPool := [] }

/-- Pointwise state update for a single process `p : Fin N`. -/
def updateProc {N : Nat} {α : Type} (f : Fin N → α) (p : Fin N) (v : α) : Fin N → α :=
  fun q => if q = p then v else f q

/-- Nondeterministic removal of a single occurrence of `x` from a list (message pool),
    avoiding any decidable-equality requirement on `P.Msg`. -/
inductive RemoveOne {α : Type} : α → List α → List α → Prop where
  | head (x : α) (xs : List α) : RemoveOne x (x :: xs) xs
  | tail (x y : α) {xs ys : List α} : RemoveOne x xs ys → RemoveOne x (y :: xs) (y :: ys)

/-- Atomic scheduling event in the FLP asynchronous model:
    either a null-message step (`nullStep p`) or delivery of message `m` to process `p`. -/
inductive AsyncEvent {N : Nat} (P : AsyncProtocol N) where
  | nullStep (p : Fin N)
  | recvMsg (p : Fin N) (m : P.Msg)

/-- Apply a deterministic delivery transition at process `p` with incoming message `om`
    and remaining message pool `rest`. -/
def applyDeliver {N : Nat} (P : AsyncProtocol N)
    (c : AsyncConfig P) (p : Fin N) (om : Option P.Msg)
    (rest : List (Fin N × P.Msg)) : AsyncConfig P :=
  let res := P.deliver p (c.procState p) om
  { procState := updateProc c.procState p res.1
    msgPool := rest ++ res.2 }

/-- Single-step asynchronous transition relation `Step P c e c'`. -/
inductive Step {N : Nat} (P : AsyncProtocol N) :
    AsyncConfig P → AsyncEvent P → AsyncConfig P → Prop where
  | nullStep (c : AsyncConfig P) (p : Fin N) :
      Step P c (AsyncEvent.nullStep p) (applyDeliver P c p none c.msgPool)
  | recvMsg (c : AsyncConfig P) (p : Fin N) (m : P.Msg) (rest : List (Fin N × P.Msg)) :
      RemoveOne (p, m) c.msgPool rest →
      Step P c (AsyncEvent.recvMsg p m) (applyDeliver P c p (some m) rest)

/-- Reflexive-transitive multi-step reachability in the asynchronous model. -/
inductive Reach {N : Nat} (P : AsyncProtocol N) :
    AsyncConfig P → AsyncConfig P → Prop where
  | refl (c : AsyncConfig P) : Reach P c c
  | step {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P} :
      Step P c₁ e c₂ → Reach P c₂ c₃ → Reach P c₁ c₃

/-- Exact `k`-step reachability in the asynchronous model. -/
inductive ReachN {N : Nat} (P : AsyncProtocol N) :
    Nat → AsyncConfig P → AsyncConfig P → Prop where
  | zero (c : AsyncConfig P) : ReachN P 0 c c
  | succ {k : Nat} {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P} :
      Step P c₁ e c₂ → ReachN P k c₂ c₃ → ReachN P (k + 1) c₁ c₃

/-- Transitivity of multi-step asynchronous reachability. -/
theorem reach_trans {N : Nat} {P : AsyncProtocol N} :
    ∀ {c₁ c₂ c₃ : AsyncConfig P}, Reach P c₁ c₂ → Reach P c₂ c₃ → Reach P c₁ c₃
  | _, _, _, Reach.refl _, h23 => h23
  | _, _, _, Reach.step hs h12, h23 => Reach.step hs (reach_trans h12 h23)

/-- Any exact `k`-step execution induces a multi-step reachability witness. -/
theorem reachN_to_reach {N : Nat} {P : AsyncProtocol N} :
    ∀ {k : Nat} {c₁ c₂ : AsyncConfig P}, ReachN P k c₁ c₂ → Reach P c₁ c₂
  | _, _, _, ReachN.zero c => Reach.refl c
  | _, _, _, ReachN.succ hs hr => Reach.step hs (reachN_to_reach hr)

/-- Appending a single step to the end of a `k`-step execution yields a `(k + 1)`-step execution. -/
theorem reachN_snoc {N : Nat} {P : AsyncProtocol N} :
    ∀ {k : Nat} {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P},
      ReachN P k c₁ c₂ → Step P c₂ e c₃ → ReachN P (k + 1) c₁ c₃
  | _, _, _, _, _, ReachN.zero _, hs => ReachN.succ hs (ReachN.zero _)
  | _, _, _, _, _, ReachN.succ hs' hr', hs => ReachN.succ hs' (reachN_snoc hr' hs)

/-- Whenever `N > 0`, a `k`-step execution (via null steps on process `0`) always exists. -/
theorem exists_reachN_nullSteps {N : Nat} (P : AsyncProtocol N) (hN : 0 < N)
    (c₀ : AsyncConfig P) (k : Nat) :
    ∃ c : AsyncConfig P, ReachN P k c₀ c := by
  induction k with
  | zero => exact ⟨c₀, ReachN.zero c₀⟩
  | succ k ih =>
    obtain ⟨c_k, hReach⟩ := ih
    let p₀ : Fin N := ⟨0, hN⟩
    exact ⟨applyDeliver P c_k p₀ none c_k.msgPool,
      reachN_snoc hReach (Step.nullStep c_k p₀)⟩

/-! ### Decision and Valence Predicates -/

/-- Configuration `c` has decided value `v` if some process `p` holds `decision = some v`. -/
def Decided {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ∃ p : Fin N, P.decision (c.procState p) = some v

/-- Configuration `c` has reached some decision value. -/
def HasDecided {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ∃ v : Bool, Decided P c v

/-- Decision value `v` is reachable from configuration `c`. -/
def ReachableDecision {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ∃ c' : AsyncConfig P, Reach P c c' ∧ Decided P c' v

/-- Configuration `c` is `v`-univalent: `v` is reachable as a decision, while `!v` is not. -/
def Univalent {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ReachableDecision P c v ∧ ¬ ReachableDecision P c (!v)

/-- Configuration `c` is bivalent: both `false` (0) and `true` (1) remain reachable decisions. -/
def Bivalent {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ReachableDecision P c false ∧ ReachableDecision P c true

/-- Backward closure of `ReachableDecision` along reachable executions. -/
theorem reach_preserves_reachableDecision_backward {N : Nat} {P : AsyncProtocol N}
    {c₁ c₂ : AsyncConfig P} {v : Bool}
    (h12 : Reach P c₁ c₂) (hd : ReachableDecision P c₂ v) :
    ReachableDecision P c₁ v := by
  obtain ⟨c₃, h23, hdec⟩ := hd
  exact ⟨c₃, reach_trans h12 h23, hdec⟩

/-- No configuration can be simultaneously bivalent and univalent. -/
theorem bivalent_not_univalent {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P)
    (hBiv : Bivalent P c) (v : Bool) : ¬ Univalent P c v := by
  intro hUni
  cases v with
  | false => exact hUni.2 hBiv.2
  | true => exact hUni.2 hBiv.1

/-- Once a configuration is univalent, no reachable descendant can ever become bivalent. -/
theorem univalent_cannot_reach_bivalent {N : Nat} (P : AsyncProtocol N)
    {c₁ c₂ : AsyncConfig P} {v : Bool}
    (hUni : Univalent P c₁ v) (hReach : Reach P c₁ c₂) :
    ¬ Bivalent P c₂ := by
  intro hBiv
  cases v with
  | false => exact hUni.2 (reach_preserves_reachableDecision_backward hReach hBiv.2)
  | true => exact hUni.2 (reach_preserves_reachableDecision_backward hReach hBiv.1)

/-! ### Consensus Safety, Validity, Bounded-Step Termination, and Adversarial Delay -/

/-- **Decision Irrevocability**: once a process writes a decision value `v`,
    no subsequent asynchronous step may erase or overwrite that process's decision. -/
def DecisionIrrevocable {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ (c₁ c₂ : AsyncConfig P) (e : AsyncEvent P) (p : Fin N) (v : Bool),
    Step P c₁ e c₂ →
    P.decision (c₁.procState p) = some v →
    P.decision (c₂.procState p) = some v

/-- **Agreement** in a configuration `c`: no two processes in `c` decide conflicting values. -/
def ConfigAgreement {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ∀ (v w : Bool), Decided P c v → Decided P c w → v = w

/-- **Validity**: from a uniform initial assignment where every process starts with `v`,
    any reachable decision must equal `v`. -/
def ConsensusValidity {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ (v w : Bool) (c : AsyncConfig P),
    Reach P (initAsyncConfig P (fun _ => v)) c →
    Decided P c w →
    w = v

/-- **Bounded-Step Termination** from `c₀`: there exists a finite bound `B : Nat` such that
    every `B`-step execution starting from `c₀` has already reached a decision. -/
def BoundedTermination {N : Nat} (P : AsyncProtocol N) (c₀ : AsyncConfig P) : Prop :=
  ∃ B : Nat, ∀ c : AsyncConfig P, ReachN P B c₀ c → HasDecided P c

/-- **Universal Bounded-Step Termination** across all initial binary input assignments. -/
def AllInputsBoundedTermination {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ inputs : Fin N → Bool, BoundedTermination P (initAsyncConfig P inputs)

/-- Complete bounded-step binary consensus specification combining decision irrevocability,
    reachable agreement, validity, and bounded-step termination. -/
structure SolvesBoundedConsensus {N : Nat} (P : AsyncProtocol N) : Prop where
  irrevocable : DecisionIrrevocable P
  agreement : ∀ (inputs : Fin N → Bool) (c : AsyncConfig P),
    Reach P (initAsyncConfig P inputs) c → ConfigAgreement P c
  validity : ConsensusValidity P
  termination : AllInputsBoundedTermination P

/-- **Bivalence-Preserving Adversarial Delay (FLP Lemma 3 Step Condition)**:
    from any bivalent configuration `c`, the asynchronous scheduler can choose a valid
    step `e` (delaying messages or scheduling around a potentially crashed process)
    that transitions to a bivalent successor configuration `c'`. -/
def BivalencePreservingAdversary {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ c : AsyncConfig P, Bivalent P c →
    ∃ (e : AsyncEvent P) (c' : AsyncConfig P), Step P c e c' ∧ Bivalent P c'

/-- Decision irrevocability lifts from single steps to arbitrary multi-step executions. -/
theorem decision_irrevocable_reach {N : Nat} {P : AsyncProtocol N}
    (hIrr : DecisionIrrevocable P) :
    ∀ {c₁ c₂ : AsyncConfig P}, Reach P c₁ c₂ →
      ∀ (p : Fin N) (v : Bool),
        P.decision (c₁.procState p) = some v → P.decision (c₂.procState p) = some v
  | _, _, Reach.refl _, _, _, hd => hd
  | _, _, Reach.step hs hr, p, v, hd =>
      decision_irrevocable_reach hIrr hr p v (hIrr _ _ _ p v hs hd)

/-- Under decision irrevocability and reachable agreement, no bivalent configuration
    can have already decided any value. -/
theorem bivalent_not_hasDecided_from_init {N : Nat} (P : AsyncProtocol N)
    (c₀ c : AsyncConfig P)
    (hIrr : DecisionIrrevocable P)
    (hAgree : ∀ c' : AsyncConfig P, Reach P c₀ c' → ConfigAgreement P c')
    (hReach₀ : Reach P c₀ c)
    (hBiv : Bivalent P c) :
    ¬ HasDecided P c := by
  intro ⟨v, p, hp⟩
  have hOpp : ReachableDecision P c (!v) := by
    cases v with
    | false => exact hBiv.2
    | true => exact hBiv.1
  obtain ⟨c', hReach_cc', hDecOpp⟩ := hOpp
  have hReach₀' : Reach P c₀ c' := reach_trans hReach₀ hReach_cc'
  have hDecV' : Decided P c' v :=
    ⟨p, decision_irrevocable_reach hIrr hReach_cc' p v hp⟩
  have hEq : v = !v := hAgree c' hReach₀' v (!v) hDecV' hDecOpp
  cases v with
  | false => exact Bool.noConfusion hEq
  | true => exact Bool.noConfusion hEq

/-- Under validity and bounded-step termination (with `N > 0`), each uniform initial
    configuration `fun _ => v` is `v`-univalent. -/
theorem flp_uniform_init_univalent {N : Nat} (P : AsyncProtocol N) (hN : 0 < N)
    (hCons : SolvesBoundedConsensus P) (v : Bool) :
    Univalent P (initAsyncConfig P (fun _ => v)) v := by
  constructor
  · obtain ⟨B, hTerm⟩ := hCons.termination (fun _ => v)
    obtain ⟨cB, hReachB⟩ := exists_reachN_nullSteps P hN (initAsyncConfig P (fun _ => v)) B
    obtain ⟨w, hDecW⟩ := hTerm cB hReachB
    have hReach : Reach P (initAsyncConfig P (fun _ => v)) cB := reachN_to_reach hReachB
    have hw : w = v := hCons.validity v w cB hReach hDecW
    rw [hw] at hDecW
    exact ⟨cB, hReach, hDecW⟩
  · intro ⟨c', hReach', hDecOpp⟩
    have hEq : (!v) = v := hCons.validity v (!v) c' hReach' hDecOpp
    cases v with
    | false => exact Bool.noConfusion hEq
    | true => exact Bool.noConfusion hEq

/-- **FLP Bivalent Step Existence (`flp_bivalent_step_exists`)**:
    From any bivalent configuration `c` reachable from `c₀`, a bivalence-preserving
    asynchronous adversary can always advance by one valid step `e` to a successor
    configuration `c'` that remains bivalent and strictly undecided. -/
theorem flp_bivalent_step_exists {N : Nat} (P : AsyncProtocol N)
    (c₀ c : AsyncConfig P)
    (hAdv : BivalencePreservingAdversary P)
    (hIrr : DecisionIrrevocable P)
    (hAgree : ∀ c' : AsyncConfig P, Reach P c₀ c' → ConfigAgreement P c')
    (hReach₀ : Reach P c₀ c)
    (hBiv : Bivalent P c) :
    ∃ (e : AsyncEvent P) (c' : AsyncConfig P),
      Step P c e c' ∧ Bivalent P c' ∧ ¬ HasDecided P c' := by
  obtain ⟨e, c', hStep, hBiv'⟩ := hAdv c hBiv
  have hReach₀' : Reach P c₀ c' := reach_trans hReach₀ (Reach.step hStep (Reach.refl c'))
  refine ⟨e, c', hStep, hBiv', ?_⟩
  exact bivalent_not_hasDecided_from_init P c₀ c' hIrr hAgree hReach₀' hBiv'

/-- **Inductive Bivalent Execution Construction (`flp_bivalent_reachN_exists`)**:
    By induction on `k : Nat`, from any bivalent configuration `c₀`, a bivalence-preserving
    adversary can construct an execution of arbitrary finite length `k` ending in a
    bivalent configuration. -/
theorem flp_bivalent_reachN_exists {N : Nat} (P : AsyncProtocol N)
    (hAdv : BivalencePreservingAdversary P)
    (c₀ : AsyncConfig P) (hBiv₀ : Bivalent P c₀) (k : Nat) :
    ∃ c : AsyncConfig P, ReachN P k c₀ c ∧ Bivalent P c := by
  induction k with
  | zero => exact ⟨c₀, ReachN.zero c₀, hBiv₀⟩
  | succ k ih =>
    obtain ⟨c_k, hReach, hBiv_k⟩ := ih
    obtain ⟨e, c_next, hStep, hBiv_next⟩ := hAdv c_k hBiv_k
    exact ⟨c_next, reachN_snoc hReach hStep, hBiv_next⟩

/-- **FLP (1985) Asynchronous Deterministic Crash-Fault Consensus Impossibility
    (`flp_async_consensus_impossible`)**:
    No deterministic asynchronous protocol `P` with a bivalent initial configuration
    `initAsyncConfig P inputs₀` and a bivalence-preserving adversarial delay schedule
    can guarantee bounded-step termination together with agreement (with irrevocable
    decisions) and validity (`SolvesBoundedConsensus P`). -/
theorem flp_async_consensus_impossible {N : Nat} (P : AsyncProtocol N)
    (inputs₀ : Fin N → Bool)
    (hBiv₀ : Bivalent P (initAsyncConfig P inputs₀))
    (hAdv : BivalencePreservingAdversary P) :
    ¬ SolvesBoundedConsensus P := by
  intro hCons
  obtain ⟨B, hTerm⟩ := hCons.termination inputs₀
  obtain ⟨cB, hReachB, hBivB⟩ :=
    flp_bivalent_reachN_exists P hAdv (initAsyncConfig P inputs₀) hBiv₀ B
  have hDecB : HasDecided P cB := hTerm cB hReachB
  have hReach : Reach P (initAsyncConfig P inputs₀) cB := reachN_to_reach hReachB
  exact bivalent_not_hasDecided_from_init P (initAsyncConfig P inputs₀) cB
    hCons.irrevocable (hCons.agreement inputs₀) hReach hBivB hDecB

end Gift42.CapTheoremAndBft3fPlus1Law5

#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.flp_uniform_init_univalent
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.flp_bivalent_step_exists
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.flp_bivalent_reachN_exists
#print axioms Gift42.CapTheoremAndBft3fPlus1Law5.flp_async_consensus_impossible
