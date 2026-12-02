-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(DistributedSystems) @axis(ConcurrencyAndDistribution)
/-! # Gift42: Fundamental Law #5 — Gilbert-Lynch CAP, BFT 3f+1 Quorum Safety/Liveness,
    and FLP Impossibility -/

namespace Gift42.CapTheoremAndBft3fPlus1Law5

/-! ## SECTION 1: GILBERT-LYNCH CAP THEOREM (TWO-NODE PARTITIONED REGISTER) -/

inductive CapNode where
  | NodeA | NodeB
  deriving DecidableEq, Repr

inductive RegOp (Val : Type) where
  | write (v : Val)
  | read
  deriving DecidableEq, Repr

inductive RegResp (Val : Type) where
  | ack
  | val (v : Val)
  deriving DecidableEq, Repr

structure RegisterProtocol (Val : Type) where
  State : Type
  Msg : Type
  init : CapNode → State
  stepOp : CapNode → State → RegOp Val → State × Option (RegResp Val) × List Msg
  stepRecv : CapNode → State → Msg → State × List Msg

structure ClusterState {Val : Type} (P : RegisterProtocol Val) where
  stateA : P.State
  stateB : P.State
  bufAtoB : List P.Msg
  bufBtoA : List P.Msg

def initCluster {Val : Type} (P : RegisterProtocol Val) : ClusterState P :=
  { stateA := P.init .NodeA, stateB := P.init .NodeB, bufAtoB := [], bufBtoA := [] }

def execOpA {Val : Type} (P : RegisterProtocol Val) (c : ClusterState P) (op : RegOp Val) :
    ClusterState P × Option (RegResp Val) :=
  let (stA', resp, msgs) := P.stepOp .NodeA c.stateA op
  ({ stateA := stA', stateB := c.stateB, bufAtoB := c.bufAtoB ++ msgs, bufBtoA := c.bufBtoA }, resp)

def execOpB {Val : Type} (P : RegisterProtocol Val) (c : ClusterState P) (op : RegOp Val) :
    ClusterState P × Option (RegResp Val) :=
  let (stB', resp, msgs) := P.stepOp .NodeB c.stateB op
  ({ stateA := c.stateA, stateB := stB', bufAtoB := c.bufAtoB, bufBtoA := c.bufBtoA ++ msgs }, resp)

inductive PartitionedReach {Val : Type} (P : RegisterProtocol Val) :
    ClusterState P → ClusterState P → Prop where
  | refl (c : ClusterState P) : PartitionedReach P c c
  | stepA {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedReach P c₁ c₂ → PartitionedReach P c₁ (execOpA P c₂ op).1
  | stepB {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedReach P c₁ c₂ → PartitionedReach P c₁ (execOpB P c₂ op).1

inductive PartitionedOnlyA {Val : Type} (P : RegisterProtocol Val) :
    ClusterState P → ClusterState P → Prop where
  | refl (c : ClusterState P) : PartitionedOnlyA P c c
  | stepA {c₁ c₂ : ClusterState P} (op : RegOp Val) :
      PartitionedOnlyA P c₁ c₂ → PartitionedOnlyA P c₁ (execOpA P c₂ op).1

/-- **Partition Indistinguishability Lemma**. -/
theorem partition_nodeB_state_invariant {Val : Type} (P : RegisterProtocol Val)
    {c₁ c₂ : ClusterState P} (h : PartitionedOnlyA P c₁ c₂) :
    c₂.stateB = c₁.stateB := by
  induction h with
  | refl => rfl
  | stepA _ _ ih => exact ih

theorem partition_indistinguishability {Val : Type} (P : RegisterProtocol Val)
    {c₁ c₂ : ClusterState P} (h : PartitionedOnlyA P c₁ c₂) :
    (execOpB P c₂ RegOp.read).2 = (execOpB P c₁ RegOp.read).2 := by
  unfold execOpB; rw [partition_nodeB_state_invariant P h]

def execE0_readResp {Val : Type} (P : RegisterProtocol Val) : Option (RegResp Val) :=
  (execOpB P (initCluster P) RegOp.read).2

def execE1_afterWrite {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) :
    ClusterState P × Option (RegResp Val) :=
  execOpA P (initCluster P) (RegOp.write v₁)

def execE1_writeResp {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) : Option (RegResp Val) :=
  (execE1_afterWrite P v₁).2

def execE1_readResp {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) : Option (RegResp Val) :=
  (execOpB P (execE1_afterWrite P v₁).1 RegOp.read).2

theorem execE1_eq_execE0_at_nodeB {Val : Type} (P : RegisterProtocol Val) (v₁ : Val) :
    execE1_readResp P v₁ = execE0_readResp P :=
  partition_indistinguishability P (.stepA (.write v₁) (.refl _))

structure Available {Val : Type} (P : RegisterProtocol Val) : Prop where
  writeA_responds : ∀ v : Val, execE1_writeResp P v = some RegResp.ack
  readB_responds : ∀ {c : ClusterState P}, PartitionedOnlyA P (initCluster P) c →
    ∃ r : Val, (execOpB P c RegOp.read).2 = some (RegResp.val r)

structure Linearizable {Val : Type} (P : RegisterProtocol Val) (v₀ : Val) : Prop where
  initial_read_returns_v0 :
    ∀ r : Val, execE0_readResp P = some (RegResp.val r) → r = v₀
  read_after_write_returns_v1 :
    ∀ v₁ r : Val,
      execE1_writeResp P v₁ = some RegResp.ack →
      execE1_readResp P v₁ = some (RegResp.val r) →
      r = v₁

/-- **Gilbert-Lynch CAP Theorem (`cap_theorem_impossibility`)**. -/
theorem cap_theorem_impossibility {Val : Type} (v₀ v₁ : Val) (hne : v₁ ≠ v₀)
    (P : RegisterProtocol Val) :
    ¬ (Available P ∧ Linearizable P v₀) := by
  intro ⟨hAvail, hLin⟩
  obtain ⟨r₀, hr₀⟩ := hAvail.readB_responds (.refl _)
  have h1 : r₀ = v₁ := hLin.read_after_write_returns_v1 v₁ r₀
    (hAvail.writeA_responds v₁) ((execE1_eq_execE0_at_nodeB P v₁).trans hr₀)
  exact hne (h1.symm.trans (hLin.initial_read_returns_v0 r₀ hr₀))

/-! ### Tightness Witnesses: CP (Consistent, Not Available) and AP (Available, Not Linearizable) -/

def cpProtocol {Val : Type} (v₀ : Val) : RegisterProtocol Val where
  State := Val
  Msg := Val
  init := fun _ => v₀
  stepOp := fun _ st op =>
    match op with
    | .write _ => (st, none, [])
    | .read => (st, some (.val st), [])
  stepRecv := fun _ _ v => (v, [])

theorem cpProtocol_linearizable {Val : Type} (v₀ : Val) :
    Linearizable (cpProtocol v₀) v₀ where
  initial_read_returns_v0 r hr := by
    simp [execE0_readResp, execOpB, initCluster, cpProtocol] at hr; exact hr.symm
  read_after_write_returns_v1 _ _ hw _ := by
    simp [execE1_writeResp, execE1_afterWrite, execOpA, initCluster, cpProtocol] at hw

def apProtocol {Val : Type} (v₀ : Val) : RegisterProtocol Val where
  State := Val
  Msg := Val
  init := fun _ => v₀
  stepOp := fun _ st op =>
    match op with
    | .write v => (v, some .ack, [v])
    | .read => (st, some (.val st), [])
  stepRecv := fun _ _ v => (v, [])

theorem apProtocol_available {Val : Type} (v₀ : Val) :
    Available (apProtocol v₀) where
  writeA_responds _ := rfl
  readB_responds := fun {c} _ => ⟨c.stateB, rfl⟩

/-! ## SECTION 2: LIST & PIGEONHOLE COMBINATORICS ON `Fin N` -/

theorem nodup_length_le_of_subset {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), L₁.Nodup → (∀ x ∈ L₁, x ∈ L₂) → L₁.length ≤ L₂.length
  | [], _, _, _ => Nat.zero_le _
  | a :: as, L₂, hnd, hsub => by
    obtain ⟨ha_not, has_nd⟩ := List.nodup_cons.mp hnd
    have ha_mem : a ∈ L₂ := hsub a (List.Mem.head _)
    have hih := nodup_length_le_of_subset as (L₂.erase a) has_nd fun x hx =>
      (List.mem_erase_of_ne (fun (heq : x = a) => ha_not (heq ▸ hx))).mpr
        (hsub x (List.Mem.tail _ hx))
    have := List.length_erase_of_mem ha_mem
    have := List.length_pos_of_mem ha_mem
    simp only [List.length_cons]; omega

theorem nodup_fin_length_le {N : Nat} (L : List (Fin N)) (h : L.Nodup) : L.length ≤ N := by
  simpa [List.length_finRange] using
    nodup_length_le_of_subset L (List.finRange N) h (fun x _ => List.mem_finRange x)

theorem length_filter_add_length_filter_not {α : Type} (p : α → Bool) :
    ∀ (L : List α), (L.filter p).length + (L.filter (fun x => !p x)).length = L.length
  | [] => rfl
  | a :: as => by
    have ih := length_filter_add_length_filter_not p as
    cases hpa : p a <;> simp [List.filter, hpa] <;> omega

theorem nodup_filter {α : Type} (p : α → Bool) :
    ∀ {L : List α}, L.Nodup → (L.filter p).Nodup
  | [], _ => List.nodup_nil
  | a :: as, hnd => by
    obtain ⟨ha, has⟩ := List.nodup_cons.mp hnd
    have ih := nodup_filter p has
    cases hpa : p a <;> simp only [List.filter, hpa]
    · exact ih
    · exact List.nodup_cons.mpr ⟨fun hmem => ha (List.mem_filter.mp hmem).1, ih⟩

theorem exists_mem_not_mem {α : Type} [DecidableEq α] :
    ∀ (L₁ L₂ : List α), ¬ (∀ x ∈ L₁, x ∈ L₂) → ∃ x, x ∈ L₁ ∧ x ∉ L₂
  | [], _, h => absurd (fun _ hx => nomatch hx) h
  | a :: as, L₂, h =>
    if ha : a ∈ L₂ then
      let ⟨x, hx₁, hx₂⟩ := exists_mem_not_mem as L₂ fun hall =>
        h fun x hx => by
          cases hx with
          | head => exact ha
          | tail _ hm => exact hall x hm
      ⟨x, List.Mem.tail _ hx₁, hx₂⟩
    else ⟨a, List.Mem.head _, ha⟩

/-! ## SECTION 3: BYZANTINE FAULT TOLERANCE (N ≥ 3f + 1 HONEST QUORUM INTERSECTION) -/

def BftQuorum {N : Nat} (f : Nat) (Q : List (Fin N)) : Prop :=
  Q.Nodup ∧ Q.length ≥ N - f

/-- **BFT Quorum Intersection Cardinality Lemma**. -/
theorem bft_quorum_intersection_size {N f : Nat}
    (hN : N ≥ 3 * f + 1)
    {Q₁ Q₂ : List (Fin N)}
    (hQ₁ : BftQuorum f Q₁) (hQ₂ : BftQuorum f Q₂) :
    (Q₁.filter (fun x => decide (x ∈ Q₂))).length ≥ f + 1 := by
  let p : Fin N → Bool := fun x => decide (x ∈ Q₂)
  let I := Q₁.filter p
  let Q₁_only := Q₁.filter (fun x => !p x)
  have hpart : I.length + Q₁_only.length = Q₁.length := length_filter_add_length_filter_not p Q₁
  have hnd_app : (Q₁_only ++ Q₂).Nodup := List.nodup_append.mpr
    ⟨nodup_filter _ hQ₁.1, hQ₂.1, fun a ha b hb hab => by
      have hf := (List.mem_filter.mp ha).2; simp [p, hab ▸ hb] at hf⟩
  have hle := nodup_fin_length_le _ hnd_app
  rw [List.length_append] at hle
  have := hQ₁.2; have := hQ₂.2
  show I.length ≥ f + 1; omega

/-- **PBFT / HotStuff $3f + 1$ Honest Quorum Intersection Theorem
    (`bft_quorum_honest_intersection`)**. -/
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
  have hnot_sub : ¬ (∀ x ∈ I, x ∈ B) := fun hsub => by
    have := nodup_length_le_of_subset I B (nodup_filter _ hQ₁_nd) hsub; omega
  obtain ⟨h, hhI, hhNotB⟩ := exists_mem_not_mem I B hnot_sub
  have hhFilt := List.mem_filter.mp hhI
  exact ⟨h, hhFilt.1, of_decide_eq_true hhFilt.2, hhNotB⟩

/-! ## SECTION 4: BFT SAFETY (NO CONFLICTING COMMITS IN THE SAME VIEW) -/

abbrev View := Nat

def HonestSingleSign {N : Nat} {Val : Type}
    (B : List (Fin N)) (Signed : Fin N → View → Val → Prop) : Prop :=
  ∀ h : Fin N, h ∉ B → ∀ (view : View) (v₁ v₂ : Val),
    Signed h view v₁ → Signed h view v₂ → v₁ = v₂

def HasBftQuorumCert {N : Nat} {Val : Type}
    (f : Nat) (Signed : Fin N → View → Val → Prop)
    (view : View) (v : Val) (Q : List (Fin N)) : Prop :=
  BftQuorum f Q ∧ ∀ n ∈ Q, Signed n view v

/-- **BFT Safety — No Conflicting Commits (`bft_safety_no_conflicting_commits`)**. -/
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
  obtain ⟨h, hh₁, hh₂, hhH⟩ := bft_quorum_honest_intersection hN B Q₁ Q₂ hB
    hCert₁.1.1 hCert₁.1.2 hCert₂.1.1 hCert₂.1.2
  exact hHonest h hhH view v₁ v₂ (hCert₁.2 h hh₁) (hCert₂.2 h hh₂)

/-! ## SECTION 5: BFT LIVENESS (HONEST QUORUM AVAILABILITY) & 3f TIGHTNESS -/

/-- **BFT Liveness — Honest Quorum Availability**. -/
theorem bft_liveness_honest_quorum_exists {N f : Nat}
    (B : List (Fin N)) (hB : B.length ≤ f) :
    ∃ H : List (Fin N), BftQuorum f H ∧ ∀ h ∈ H, h ∉ B := by
  let allNodes := List.finRange N
  let p : Fin N → Bool := fun x => decide (x ∈ B)
  have hpart := length_filter_add_length_filter_not p allNodes
  have hall_len : allNodes.length = N := List.length_finRange
  have hinB_le := nodup_length_le_of_subset (allNodes.filter p) B
    (nodup_filter p (List.nodup_finRange N))
    (fun _ hx => of_decide_eq_true (List.mem_filter.mp hx).2)
  refine ⟨allNodes.filter (fun x => !p x), ⟨nodup_filter _ (List.nodup_finRange N), by omega⟩, ?_⟩
  intro h hh hmem
  have hfilt := (List.mem_filter.mp hh).2; simp [p, hmem] at hfilt

/-- **Tightness of `N ≥ 3f + 1`**. -/
theorem bft_3f_tightness_counterexample :
    ∃ (B Q₁ Q₂ : List (Fin 3)),
      B.length ≤ 1 ∧
      BftQuorum 1 Q₁ ∧
      BftQuorum 1 Q₂ ∧
      ∀ h : Fin 3, h ∈ Q₁ → h ∈ Q₂ → h ∈ B := by
  refine ⟨[⟨1, by omega⟩], [⟨0, by omega⟩, ⟨1, by omega⟩], [⟨1, by omega⟩, ⟨2, by omega⟩],
          by decide, ⟨by decide, by decide⟩, ⟨by decide, by decide⟩, fun h h1 h2 => ?_⟩
  simp only [List.mem_cons, List.not_mem_nil, or_false] at h1 h2 ⊢
  rcases h1 with rfl | rfl
  · simp at h2
  · rfl

/-! ## FLP (1985) Asynchronous Deterministic Crash-Fault Consensus Impossibility -/

structure AsyncProtocol (N : Nat) where
  LocalState : Type
  Msg : Type
  init : Fin N → Bool → LocalState
  decision : LocalState → Option Bool
  deliver : Fin N → LocalState → Option Msg → LocalState × List (Fin N × Msg)

structure AsyncConfig {N : Nat} (P : AsyncProtocol N) where
  procState : Fin N → P.LocalState
  msgPool : List (Fin N × P.Msg)

def initAsyncConfig {N : Nat} (P : AsyncProtocol N) (inputs : Fin N → Bool) : AsyncConfig P :=
  { procState := fun p => P.init p (inputs p), msgPool := [] }

def updateProc {N : Nat} {α : Type} (f : Fin N → α) (p : Fin N) (v : α) : Fin N → α :=
  fun q => if q = p then v else f q

inductive RemoveOne {α : Type} : α → List α → List α → Prop where
  | head (x : α) (xs : List α) : RemoveOne x (x :: xs) xs
  | tail (x y : α) {xs ys : List α} : RemoveOne x xs ys → RemoveOne x (y :: xs) (y :: ys)

inductive AsyncEvent {N : Nat} (P : AsyncProtocol N) where
  | nullStep (p : Fin N)
  | recvMsg (p : Fin N) (m : P.Msg)

def applyDeliver {N : Nat} (P : AsyncProtocol N)
    (c : AsyncConfig P) (p : Fin N) (om : Option P.Msg)
    (rest : List (Fin N × P.Msg)) : AsyncConfig P :=
  let res := P.deliver p (c.procState p) om
  { procState := updateProc c.procState p res.1, msgPool := rest ++ res.2 }

inductive Step {N : Nat} (P : AsyncProtocol N) :
    AsyncConfig P → AsyncEvent P → AsyncConfig P → Prop where
  | nullStep (c : AsyncConfig P) (p : Fin N) :
      Step P c (AsyncEvent.nullStep p) (applyDeliver P c p none c.msgPool)
  | recvMsg (c : AsyncConfig P) (p : Fin N) (m : P.Msg) (rest : List (Fin N × P.Msg)) :
      RemoveOne (p, m) c.msgPool rest →
      Step P c (AsyncEvent.recvMsg p m) (applyDeliver P c p (some m) rest)

inductive Reach {N : Nat} (P : AsyncProtocol N) :
    AsyncConfig P → AsyncConfig P → Prop where
  | refl (c : AsyncConfig P) : Reach P c c
  | step {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P} :
      Step P c₁ e c₂ → Reach P c₂ c₃ → Reach P c₁ c₃

inductive ReachN {N : Nat} (P : AsyncProtocol N) :
    Nat → AsyncConfig P → AsyncConfig P → Prop where
  | zero (c : AsyncConfig P) : ReachN P 0 c c
  | succ {k : Nat} {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P} :
      Step P c₁ e c₂ → ReachN P k c₂ c₃ → ReachN P (k + 1) c₁ c₃

theorem reach_trans {N : Nat} {P : AsyncProtocol N} :
    ∀ {c₁ c₂ c₃ : AsyncConfig P}, Reach P c₁ c₂ → Reach P c₂ c₃ → Reach P c₁ c₃
  | _, _, _, .refl _, h23 => h23
  | _, _, _, .step hs h12, h23 => .step hs (reach_trans h12 h23)

theorem reachN_to_reach {N : Nat} {P : AsyncProtocol N} :
    ∀ {k : Nat} {c₁ c₂ : AsyncConfig P}, ReachN P k c₁ c₂ → Reach P c₁ c₂
  | _, _, _, .zero c => .refl c
  | _, _, _, .succ hs hr => .step hs (reachN_to_reach hr)

theorem reachN_snoc {N : Nat} {P : AsyncProtocol N} :
    ∀ {k : Nat} {c₁ c₂ c₃ : AsyncConfig P} {e : AsyncEvent P},
      ReachN P k c₁ c₂ → Step P c₂ e c₃ → ReachN P (k + 1) c₁ c₃
  | _, _, _, _, _, .zero _, hs => .succ hs (.zero _)
  | _, _, _, _, _, .succ hs' hr', hs => .succ hs' (reachN_snoc hr' hs)

theorem exists_reachN_nullSteps {N : Nat} (P : AsyncProtocol N) (hN : 0 < N)
    (c₀ : AsyncConfig P) (k : Nat) :
    ∃ c : AsyncConfig P, ReachN P k c₀ c := by
  induction k with
  | zero => exact ⟨c₀, .zero c₀⟩
  | succ _ ih =>
    obtain ⟨c_k, hReach⟩ := ih
    exact ⟨applyDeliver P c_k ⟨0, hN⟩ none c_k.msgPool, reachN_snoc hReach (.nullStep c_k ⟨0, hN⟩)⟩

/-! ### Decision and Valence Predicates -/

def Decided {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ∃ p : Fin N, P.decision (c.procState p) = some v

def HasDecided {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ∃ v : Bool, Decided P c v

def ReachableDecision {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ∃ c' : AsyncConfig P, Reach P c c' ∧ Decided P c' v

def Univalent {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) (v : Bool) : Prop :=
  ReachableDecision P c v ∧ ¬ ReachableDecision P c (!v)

def Bivalent {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ReachableDecision P c false ∧ ReachableDecision P c true

/-! ### Consensus Safety, Validity, Bounded-Step Termination, and Adversarial Delay -/

def DecisionIrrevocable {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ (c₁ c₂ : AsyncConfig P) (e : AsyncEvent P) (p : Fin N) (v : Bool),
    Step P c₁ e c₂ → P.decision (c₁.procState p) = some v → P.decision (c₂.procState p) = some v

def ConfigAgreement {N : Nat} (P : AsyncProtocol N) (c : AsyncConfig P) : Prop :=
  ∀ (v w : Bool), Decided P c v → Decided P c w → v = w

def ConsensusValidity {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ (v w : Bool) (c : AsyncConfig P),
    Reach P (initAsyncConfig P (fun _ => v)) c → Decided P c w → w = v

def BoundedTermination {N : Nat} (P : AsyncProtocol N) (c₀ : AsyncConfig P) : Prop :=
  ∃ B : Nat, ∀ c : AsyncConfig P, ReachN P B c₀ c → HasDecided P c

def AllInputsBoundedTermination {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ inputs : Fin N → Bool, BoundedTermination P (initAsyncConfig P inputs)

structure SolvesBoundedConsensus {N : Nat} (P : AsyncProtocol N) : Prop where
  irrevocable : DecisionIrrevocable P
  agreement : ∀ (inputs : Fin N → Bool) (c : AsyncConfig P),
    Reach P (initAsyncConfig P inputs) c → ConfigAgreement P c
  validity : ConsensusValidity P
  termination : AllInputsBoundedTermination P

def BivalencePreservingAdversary {N : Nat} (P : AsyncProtocol N) : Prop :=
  ∀ c : AsyncConfig P, Bivalent P c →
    ∃ (e : AsyncEvent P) (c' : AsyncConfig P), Step P c e c' ∧ Bivalent P c'

theorem decision_irrevocable_reach {N : Nat} {P : AsyncProtocol N}
    (hIrr : DecisionIrrevocable P) :
    ∀ {c₁ c₂ : AsyncConfig P}, Reach P c₁ c₂ →
      ∀ (p : Fin N) (v : Bool),
        P.decision (c₁.procState p) = some v → P.decision (c₂.procState p) = some v
  | _, _, .refl _, _, _, hd => hd
  | _, _, .step hs hr, p, v, hd => decision_irrevocable_reach hIrr hr p v (hIrr _ _ _ p v hs hd)

theorem bivalent_not_hasDecided_from_init {N : Nat} (P : AsyncProtocol N)
    (c₀ c : AsyncConfig P)
    (hIrr : DecisionIrrevocable P)
    (hAgree : ∀ c' : AsyncConfig P, Reach P c₀ c' → ConfigAgreement P c')
    (hReach₀ : Reach P c₀ c)
    (hBiv : Bivalent P c) :
    ¬ HasDecided P c := by
  intro ⟨v, p, hp⟩
  obtain ⟨c', hReach_cc', hDecOpp⟩ : ReachableDecision P c (!v) := by
    cases v with
    | false => exact hBiv.2
    | true => exact hBiv.1
  have hEq := hAgree c' (reach_trans hReach₀ hReach_cc') v (!v)
    ⟨p, decision_irrevocable_reach hIrr hReach_cc' p v hp⟩ hDecOpp
  cases v <;> exact Bool.noConfusion hEq

theorem flp_uniform_init_univalent {N : Nat} (P : AsyncProtocol N) (hN : 0 < N)
    (hCons : SolvesBoundedConsensus P) (v : Bool) :
    Univalent P (initAsyncConfig P (fun _ => v)) v := by
  refine ⟨?_, fun ⟨c', hReach', hDecOpp⟩ => by
    have hEq := hCons.validity v (!v) c' hReach' hDecOpp
    cases v <;> exact Bool.noConfusion hEq⟩
  obtain ⟨B, hTerm⟩ := hCons.termination (fun _ => v)
  obtain ⟨cB, hReachB⟩ := exists_reachN_nullSteps P hN (initAsyncConfig P (fun _ => v)) B
  obtain ⟨w, hDecW⟩ := hTerm cB hReachB
  have hReach := reachN_to_reach hReachB
  exact ⟨cB, hReach, hCons.validity v w cB hReach hDecW ▸ hDecW⟩

/-- **FLP Bivalent Step Existence (`flp_bivalent_step_exists`)**. -/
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
  exact ⟨e, c', hStep, hBiv', bivalent_not_hasDecided_from_init P c₀ c' hIrr hAgree
    (reach_trans hReach₀ (.step hStep (.refl c'))) hBiv'⟩

/-- **Inductive Bivalent Execution Construction (`flp_bivalent_reachN_exists`)**. -/
theorem flp_bivalent_reachN_exists {N : Nat} (P : AsyncProtocol N)
    (hAdv : BivalencePreservingAdversary P)
    (c₀ : AsyncConfig P) (hBiv₀ : Bivalent P c₀) (k : Nat) :
    ∃ c : AsyncConfig P, ReachN P k c₀ c ∧ Bivalent P c := by
  induction k with
  | zero => exact ⟨c₀, .zero c₀, hBiv₀⟩
  | succ _ ih =>
    obtain ⟨c_k, hReach, hBiv_k⟩ := ih
    obtain ⟨_, c_next, hStep, hBiv_next⟩ := hAdv c_k hBiv_k
    exact ⟨c_next, reachN_snoc hReach hStep, hBiv_next⟩

/-- **FLP (1985) Asynchronous Deterministic Crash-Fault Consensus Impossibility**. -/
theorem flp_async_consensus_impossible {N : Nat} (P : AsyncProtocol N)
    (inputs₀ : Fin N → Bool)
    (hBiv₀ : Bivalent P (initAsyncConfig P inputs₀))
    (hAdv : BivalencePreservingAdversary P) :
    ¬ SolvesBoundedConsensus P := by
  intro hCons
  obtain ⟨B, hTerm⟩ := hCons.termination inputs₀
  obtain ⟨cB, hReachB, hBivB⟩ := flp_bivalent_reachN_exists P hAdv _ hBiv₀ B
  exact bivalent_not_hasDecided_from_init P _ cB hCons.irrevocable
    (hCons.agreement inputs₀) (reachN_to_reach hReachB) hBivB (hTerm cB hReachB)

end Gift42.CapTheoremAndBft3fPlus1Law5
