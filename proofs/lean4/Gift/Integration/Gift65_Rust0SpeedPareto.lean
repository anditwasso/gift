-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-APEX-RUST0)
-- @discipline(SystemsAndMemory)
-- @axis(MemoryAndResourceSafety)

/-!
# Gift Formal Verification Suite — Module 65
Rust-0 optimality & universal infinite-space runtime-speed Pareto frontier:
1. Wall 2 proof erasure (`proof_erasure_semantic_eq_and_speed_dominance`)
2. Descending alignment layout (`descending_alignment_minimizes_padding`)
3. E-graph minimum-cost extraction (`egraph_extraction_cost_monotone`)
4. Three-zone acyclic trust isolation (`three_zone_acyclic_isolation`)
5. Multi-objective Boolean-model Pareto (`runtime_speed_pareto_undominated`)
6. Infinite-space universal `∀ L` Rust-0 Pareto frontier (`universal_rust0_speed_pareto_undominated`)
-/

namespace Gift.Rust0SpeedPareto

/-! ## 1. Wall 2 Proof Erasure: Semantic Equivalence & Speed Dominance -/

inductive ArithMode where | wrapping | checked
  deriving DecidableEq, Repr

def cycleCost : ArithMode → Nat
  | .wrapping => 1
  | .checked  => 3

def evalAdd (mode : ArithMode) (a b M : Nat) : Option Nat :=
  match mode with
  | .wrapping => some ((a + b) % M)
  | .checked  => if a + b < M then some (a + b) else none

theorem proof_erasure_semantic_eq_and_speed_dominance
    (a b M : Nat) (hBound : a + b < M) :
    (a + b) % M = a + b ∧
    evalAdd .wrapping a b M = evalAdd .checked a b M ∧
    cycleCost .wrapping < cycleCost .checked := by
  have hMod : (a + b) % M = a + b := Nat.mod_eq_of_lt hBound
  refine ⟨hMod, ?_, by decide⟩
  unfold evalAdd; simp [hBound, hMod]

/-! ## 2. Descending Alignment Layout: Zero Internal Padding -/

def alignUp (offset align : Nat) : Nat :=
  if align = 0 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

def internalPadding (firstSize secondAlign : Nat) : Nat :=
  alignUp firstSize secondAlign - firstSize

theorem alignUp_eq_of_dvd (offset align : Nat) (hDvd : align ∣ offset) :
    alignUp offset align = offset := by
  unfold alignUp
  split
  · rfl
  · dsimp only
    have hMod : offset % align = 0 := Nat.mod_eq_zero_of_dvd hDvd
    simp [hMod]

theorem descending_alignment_minimizes_padding
    (a1 a2 : Nat) (_hPos : 0 < a2) (_hGe : a2 ≤ a1) (hDvd : a2 ∣ a1) :
    alignUp a1 a2 = a1 ∧
    internalPadding a1 a2 = 0 ∧
    internalPadding a1 a2 ≤ internalPadding a2 a1 := by
  have hAlign : alignUp a1 a2 = a1 := alignUp_eq_of_dvd a1 a2 hDvd
  have hPad : internalPadding a1 a2 = 0 := by
    unfold internalPadding; rw [hAlign]; exact Nat.sub_self a1
  refine ⟨hAlign, hPad, ?_⟩
  rw [hPad]; exact Nat.zero_le (internalPadding a2 a1)

/-! ## 3. E-Graph Minimum-Cost Extraction Monotonicity -/

def min2 (a b : Nat) : Nat := if a ≤ b then a else b

theorem min2_le_left (a b : Nat) : min2 a b ≤ a := by
  unfold min2; split
  · exact Nat.le_refl a
  · omega

theorem min2_le_right (a b : Nat) : min2 a b ≤ b := by
  unfold min2; split
  · next h => exact h
  · exact Nat.le_refl b

def minCost : List Nat → Nat
  | []      => 0
  | [c]     => c
  | c :: cs => min2 c (minCost cs)

theorem minCost_le_head (c : Nat) : ∀ (rest : List Nat), minCost (c :: rest) ≤ c
  | []     => Nat.le_refl c
  | _ :: _ => min2_le_left c _

theorem egraph_extraction_cost_monotone (c1 c2 : Nat) (rest : List Nat) :
    minCost (c1 :: c2 :: rest) ≤ c1 ∧ minCost (c1 :: c2 :: rest) ≤ c2 :=
  ⟨min2_le_left c1 (minCost (c2 :: rest)),
   Nat.le_trans (min2_le_right c1 (minCost (c2 :: rest))) (minCost_le_head c2 rest)⟩

/-! ## 4. Three-Zone Acyclic Trust Isolation (`ZoneA < ZoneB < ZoneC`) -/

inductive TrustZone where | ZoneA | ZoneB | ZoneC
  deriving DecidableEq, Repr

def zoneRank : TrustZone → Nat
  | .ZoneA => 0
  | .ZoneB => 1
  | .ZoneC => 2

abbrev ZoneLt (z1 z2 : TrustZone) : Prop := zoneRank z1 < zoneRank z2

inductive ZonePath : TrustZone → TrustZone → Prop where
  | step {a b : TrustZone} : ZoneLt a b → ZonePath a b
  | trans {a b c : TrustZone} : ZoneLt a b → ZonePath b c → ZonePath a c

theorem zonePath_implies_lt {a b : TrustZone} (p : ZonePath a b) : ZoneLt a b := by
  induction p with
  | step h => exact h
  | trans h _ ih => exact Nat.lt_trans h ih

theorem zonePath_acyclic (z : TrustZone) : ¬ ZonePath z z :=
  fun p => Nat.lt_irrefl (zoneRank z) (zonePath_implies_lt p)

theorem three_zone_acyclic_isolation :
    (∀ z : TrustZone, ¬ ZoneLt z z) ∧
    (∀ z1 z2 z3 : TrustZone, ZoneLt z1 z2 → ZoneLt z2 z3 → ZoneLt z1 z3) ∧
    (∀ z1 z2 : TrustZone, ZoneLt z1 z2 → ¬ ZoneLt z2 z1) ∧
    (∀ z : TrustZone, ¬ ZonePath z z) ∧
    (¬ ZoneLt .ZoneC .ZoneA) ∧
    (¬ ZonePath .ZoneC .ZoneA) :=
  ⟨fun z => Nat.lt_irrefl (zoneRank z),
   fun _ _ _ h12 h23 => Nat.lt_trans h12 h23,
   fun _ _ h12 => Nat.lt_asymm h12,
   zonePath_acyclic,
   fun h => Nat.not_lt_zero 2 h,
   fun p => Nat.not_lt_zero 2 (zonePath_implies_lt p)⟩

/-! ## 5. Multi-Objective Runtime Speed Pareto Dominance (Boolean Model) -/

def ParetoDominates {n : Nat} (u v : Fin n → Nat) : Prop :=
  (∀ i : Fin n, v i ≤ u i) ∧ (∃ j : Fin n, v j < u j)

structure Rust0LangDesign where
  zeroAlloc : Bool
  proofErased : Bool
  forbidUnsafe : Bool
  deterministic : Bool
  cleanRustEject : Bool
  deriving DecidableEq, Repr

def runtimeSpeedScore (d : Rust0LangDesign) : Nat :=
  (if d.zeroAlloc then 1 else 0) + (if d.proofErased then 1 else 0)

def memorySafetyScore (d : Rust0LangDesign) : Nat := if d.forbidUnsafe then 1 else 0
def determinismScore (d : Rust0LangDesign) : Nat := if d.deterministic then 1 else 0
def ejectabilityScore (d : Rust0LangDesign) : Nat := if d.cleanRustEject then 1 else 0

def paretoVector (d : Rust0LangDesign) (i : Fin 4) : Nat :=
  match i.val with
  | 0 => runtimeSpeedScore d
  | 1 => memorySafetyScore d
  | 2 => determinismScore d
  | _ => ejectabilityScore d

def giftRust0Design : Rust0LangDesign :=
  { zeroAlloc := true, proofErased := true, forbidUnsafe := true,
    deterministic := true, cleanRustEject := true }

theorem paretoVector_le_gift (other : Rust0LangDesign) (i : Fin 4) :
    paretoVector other i ≤ paretoVector giftRust0Design i := by
  rcases i with ⟨val, _⟩
  unfold paretoVector
  cases val with
  | zero => dsimp [runtimeSpeedScore, giftRust0Design]; cases other.zeroAlloc <;> cases other.proofErased <;> decide
  | succ v1 =>
    cases v1 with
    | zero => dsimp [memorySafetyScore, giftRust0Design]; cases other.forbidUnsafe <;> decide
    | succ v2 =>
      cases v2 with
      | zero => dsimp [determinismScore, giftRust0Design]; cases other.deterministic <;> decide
      | succ _ => dsimp [ejectabilityScore, giftRust0Design]; cases other.cleanRustEject <;> decide

theorem runtime_speed_pareto_undominated :
    ∀ (other : Rust0LangDesign),
      ¬ ParetoDominates (paretoVector other) (paretoVector giftRust0Design) := by
  intro other ⟨_, j, hj⟩
  exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le hj (paretoVector_le_gift other j))

/-! ## 6. Infinite-Space Universal `∀ L` Rust-0 Pareto Frontier -/

structure UniversalRust0Design where
  arithCycles : Nat
  allocBytes : Nat
  paddingBytes : Nat
  unsafeBlocks : Nat
  wall2TcbSize : Nat
  ejectOverhead : Nat
  deriving DecidableEq, Repr

structure Rust0Bounds where
  wrappingCycles : Nat
  checkedCycles : Nat
  wrapping_lt_checked : wrappingCycles < checkedCycles
  minAlloc : Nat
  minPadding : Nat
  minWall2Tcb : Nat
  minWall2Tcb_pos : 1 ≤ minWall2Tcb
  minEjectOverhead : Nat

def FeasibleRust0Universe (B : Rust0Bounds) (L : UniversalRust0Design) : Prop :=
  B.wrappingCycles ≤ L.arithCycles ∧
  (L.unsafeBlocks = 0 → L.wall2TcbSize = 0 → B.checkedCycles ≤ L.arithCycles) ∧
  (0 < L.wall2TcbSize → B.minWall2Tcb ≤ L.wall2TcbSize) ∧
  B.minAlloc ≤ L.allocBytes ∧
  B.minPadding ≤ L.paddingBytes ∧
  B.minEjectOverhead ≤ L.ejectOverhead

def WeaklyDominatesUniversal (L1 L2 : UniversalRust0Design) : Prop :=
  L1.arithCycles ≤ L2.arithCycles ∧
  L1.allocBytes ≤ L2.allocBytes ∧
  L1.paddingBytes ≤ L2.paddingBytes ∧
  L1.unsafeBlocks ≤ L2.unsafeBlocks ∧
  L1.wall2TcbSize ≤ L2.wall2TcbSize ∧
  L1.ejectOverhead ≤ L2.ejectOverhead

def StrictlyDominatesUniversal (L1 L2 : UniversalRust0Design) : Prop :=
  WeaklyDominatesUniversal L1 L2 ∧
  (L1.arithCycles < L2.arithCycles ∨
   L1.allocBytes < L2.allocBytes ∨
   L1.paddingBytes < L2.paddingBytes ∨
   L1.unsafeBlocks < L2.unsafeBlocks ∨
   L1.wall2TcbSize < L2.wall2TcbSize ∨
   L1.ejectOverhead < L2.ejectOverhead)

def giftRust0Optimal (B : Rust0Bounds) : UniversalRust0Design :=
  { arithCycles := B.wrappingCycles, allocBytes := B.minAlloc,
    paddingBytes := B.minPadding, unsafeBlocks := 0,
    wall2TcbSize := B.minWall2Tcb, ejectOverhead := B.minEjectOverhead }

theorem giftRust0Optimal_feasible (B : Rust0Bounds) :
    FeasibleRust0Universe B (giftRust0Optimal B) := by
  have hTcbPos : 1 ≤ B.minWall2Tcb := B.minWall2Tcb_pos
  unfold FeasibleRust0Universe giftRust0Optimal; dsimp only
  exact ⟨Nat.le_refl _, fun _ hZero => by omega, fun _ => Nat.le_refl _,
    Nat.le_refl _, Nat.le_refl _, Nat.le_refl _⟩

theorem universal_rust0_speed_pareto_undominated :
    ∀ (B : Rust0Bounds) (L : UniversalRust0Design),
      FeasibleRust0Universe B L →
      ¬ StrictlyDominatesUniversal L (giftRust0Optimal B) := by
  intro B L hFeas hDom
  have hWrapLt : B.wrappingCycles < B.checkedCycles := B.wrapping_lt_checked
  unfold FeasibleRust0Universe at hFeas
  rcases hFeas with ⟨hArithGe, hTradeoff, hTcbGe, hAllocGe, hPadGe, hEjectGe⟩
  unfold StrictlyDominatesUniversal WeaklyDominatesUniversal at hDom
  rcases hDom with ⟨⟨hArithLe, _, _, hUnsafeLe, _, _⟩, hStrict⟩
  dsimp only [giftRust0Optimal] at hArithLe hUnsafeLe hStrict
  rcases hStrict with hCyc | hAlloc | hPad | hUnsafe | hTcb | hEject
  · omega
  · omega
  · omega
  · omega
  · have hUnsafeZero : L.unsafeBlocks = 0 := by omega
    have hTcbZero : L.wall2TcbSize = 0 := by
      if hPos : 0 < L.wall2TcbSize then
        have hGe : B.minWall2Tcb ≤ L.wall2TcbSize := hTcbGe hPos
        omega
      else omega
    have hChecked : B.checkedCycles ≤ L.arithCycles := hTradeoff hUnsafeZero hTcbZero
    omega
  · omega

def checkedSafeNoWall2 (B : Rust0Bounds) : UniversalRust0Design :=
  { arithCycles := B.checkedCycles, allocBytes := B.minAlloc,
    paddingBytes := B.minPadding, unsafeBlocks := 0,
    wall2TcbSize := 0, ejectOverhead := B.minEjectOverhead }

theorem checkedSafeNoWall2_on_nontrivial_frontier (B : Rust0Bounds) :
    FeasibleRust0Universe B (checkedSafeNoWall2 B) ∧
    ¬ StrictlyDominatesUniversal (giftRust0Optimal B) (checkedSafeNoWall2 B) := by
  have hWrapLt : B.wrappingCycles < B.checkedCycles := B.wrapping_lt_checked
  have hTcbPos : 1 ≤ B.minWall2Tcb := B.minWall2Tcb_pos
  constructor
  · unfold FeasibleRust0Universe checkedSafeNoWall2; dsimp only
    exact ⟨by omega, fun _ _ => Nat.le_refl _, fun hPos => by omega,
      Nat.le_refl _, Nat.le_refl _, Nat.le_refl _⟩
  · intro hDom
    unfold StrictlyDominatesUniversal WeaklyDominatesUniversal giftRust0Optimal checkedSafeNoWall2 at hDom
    rcases hDom with ⟨⟨_, _, _, _, hTcbLe, _⟩, _⟩
    dsimp only at hTcbLe; omega

/-! ## 7. Rust-0 Speed Pareto Master Closure -/

theorem rust0_speed_pareto_master :
    (∀ a b M : Nat, a + b < M →
      (a + b) % M = a + b ∧
      evalAdd .wrapping a b M = evalAdd .checked a b M ∧
      cycleCost .wrapping < cycleCost .checked) ∧
    (∀ a1 a2 : Nat, 0 < a2 → a2 ≤ a1 → a2 ∣ a1 →
      alignUp a1 a2 = a1 ∧
      internalPadding a1 a2 = 0 ∧
      internalPadding a1 a2 ≤ internalPadding a2 a1) ∧
    (∀ c1 c2 : Nat, ∀ rest : List Nat,
      minCost (c1 :: c2 :: rest) ≤ c1 ∧ minCost (c1 :: c2 :: rest) ≤ c2) ∧
    ((∀ z : TrustZone, ¬ ZoneLt z z) ∧
     (∀ z1 z2 z3 : TrustZone, ZoneLt z1 z2 → ZoneLt z2 z3 → ZoneLt z1 z3) ∧
     (∀ z1 z2 : TrustZone, ZoneLt z1 z2 → ¬ ZoneLt z2 z1) ∧
     (∀ z : TrustZone, ¬ ZonePath z z) ∧
     (¬ ZoneLt .ZoneC .ZoneA) ∧
     (¬ ZonePath .ZoneC .ZoneA)) ∧
    (∀ other : Rust0LangDesign,
      ¬ ParetoDominates (paretoVector other) (paretoVector giftRust0Design)) :=
  ⟨proof_erasure_semantic_eq_and_speed_dominance,
   descending_alignment_minimizes_padding,
   egraph_extraction_cost_monotone,
   three_zone_acyclic_isolation,
   runtime_speed_pareto_undominated⟩

end Gift.Rust0SpeedPareto
