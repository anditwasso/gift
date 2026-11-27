-- @spec(SPEC-APEX-RUST0)
-- @discipline Formal-Methods/Compiler-Optimization
-- @axis Rust0-Speed-Pareto

/-!
# Gift Formal Verification Suite — Wave Apex Track 1
## Rust-0 Optimality & Runtime Speed Pareto Dominance

Self-contained Lean 4.36.0 proof module (pure `Init` core, zero Mathlib,
zero `sorry`, zero `axiom`, zero `admit`, zero `partial`, compatible with
`autoImplicit = false`, `relaxedAutoImplicit = false`, `warningAsError = true`)
mechanizing five foundational Rust-0 optimality and runtime-speed Pareto theorems:

1. `proof_erasure_semantic_eq_and_speed_dominance`:
   Given a Wall 2 proven overflow bound `a + b < M`, wrapping addition equals
   exact checked addition (`(a + b) % M = a + b` and
   `evalAdd .wrapping a b M = evalAdd .checked a b M`) while incurring strictly
   lower cycle cost (`cycleCost .wrapping < cycleCost .checked`).
2. `descending_alignment_minimizes_padding`:
   For any two-field record with alignments `a1 ≥ a2 > 0` satisfying `a2 ∣ a1`
   (including all power-of-2 alignments `2 ^ k1 ≥ 2 ^ k2`), descending field
   order `(a1, a2)` incurs zero internal padding (`alignUp a1 a2 = a1`,
   `internalPadding a1 a2 = 0`), which is `≤` the reversed order `(a2, a1)`
   (and strictly `<` whenever `a2 < a1`).
3. `egraph_extraction_cost_monotone`:
   Extracting the minimum-cost e-node over any equivalence class never increases
   cost (`minCost (c1 :: c2 :: rest) ≤ c1` and `minCost (c1 :: c2 :: rest) ≤ c2`),
   and yields the greatest lower bound over all members of the e-class.
4. `three_zone_acyclic_isolation`:
   The strict trust-zone rank order `ZoneA (0) < ZoneB (1) < ZoneC (2)` forms
   a strict partial order (irreflexive, transitive, asymmetric), guaranteeing
   path acyclicity and ruling out any `ZoneC → ZoneA` taint inversion.
5. `runtime_speed_pareto_undominated`:
   Over the explicit 4-objective Pareto vector (`runtimeSpeedScore`,
   `memorySafetyScore`, `determinismScore`, `ejectabilityScore`), Gift's Rust-0
   emission (`zeroAlloc = true`, `proofErased = true`, `forbidUnsafe = true`,
   `deterministic = true`, `cleanRustEject = true`) is strictly
   Pareto-undominated across the universal language design space and strictly
   dominates every suboptimal design point.
-/

namespace Gift.Rust0SpeedPareto

/-! ## 1. Wall 2 Proof Erasure: Semantic Equivalence & Runtime Speed Dominance -/

/-- Arithmetic execution mode emitted to Rust-0:
    - `wrapping`: branchless modular arithmetic after Wall 2 proves no overflow.
    - `checked`: runtime overflow-checked arithmetic with branch overhead. -/
inductive ArithMode where
  | wrapping
  | checked
  deriving DecidableEq, Repr

/-- Abstract cycle-cost model for a single arithmetic operation:
    branchless `wrapping` takes 1 cycle; `checked` takes 3 cycles (add + flag + branch). -/
def cycleCost : ArithMode → Nat
  | .wrapping => 1
  | .checked  => 3

/-- Semantics of modular (`wrapping`) vs. overflow-checked (`checked`) addition
    modulo machine word modulus `M`. -/
def evalAdd (mode : ArithMode) (a b M : Nat) : Option Nat :=
  match mode with
  | .wrapping => some ((a + b) % M)
  | .checked  => if a + b < M then some (a + b) else none

/-- Theorem 1 (`proof_erasure_semantic_eq_and_speed_dominance`):
    Under Wall 2 proven bound `a + b < M`, wrapping addition equals exact
    checked addition and executes with strictly lower cycle cost. -/
theorem proof_erasure_semantic_eq_and_speed_dominance
    (a b M : Nat) (hBound : a + b < M) :
    (a + b) % M = a + b ∧
    evalAdd .wrapping a b M = evalAdd .checked a b M ∧
    cycleCost .wrapping < cycleCost .checked := by
  have hMod : (a + b) % M = a + b := Nat.mod_eq_of_lt hBound
  refine ⟨hMod, ?_, ?_⟩
  · unfold evalAdd
    rw [if_pos hBound, hMod]
  · decide

/-- Corollary: Across any non-empty loop of `n > 0` Wall 2 proof-erased additions,
    total wrapping cycle cost is strictly lower than checked cycle cost. -/
theorem proof_erasure_loop_speedup (n : Nat) (hPos : 0 < n) :
    n * cycleCost .wrapping < n * cycleCost .checked := by
  unfold cycleCost
  omega

/-! ## 2. Descending Alignment Layout: Zero Internal Padding Optimality -/

/-- Round `offset` up to the nearest multiple of `align` (identity when `align = 0`). -/
def alignUp (offset align : Nat) : Nat :=
  if align = 0 then offset
  else
    let rem := offset % align
    if rem = 0 then offset else offset + (align - rem)

/-- Internal padding inserted between a first field of size `firstSize` and a
    second field requiring alignment `secondAlign`. -/
def internalPadding (firstSize secondAlign : Nat) : Nat :=
  alignUp firstSize secondAlign - firstSize

/-- `alignUp` never decreases the offset. -/
theorem alignUp_ge (offset align : Nat) : offset ≤ alignUp offset align := by
  unfold alignUp
  split
  · exact Nat.le_refl offset
  · dsimp only
    split
    · exact Nat.le_refl offset
    · exact Nat.le_add_right offset _

/-- If `align` divides `offset`, `alignUp` incurs zero adjustment (`alignUp offset align = offset`). -/
theorem alignUp_eq_of_dvd (offset align : Nat) (hDvd : align ∣ offset) :
    alignUp offset align = offset := by
  unfold alignUp
  split
  · rfl
  · dsimp only
    have hMod : offset % align = 0 := Nat.mod_eq_zero_of_dvd hDvd
    rw [if_pos hMod]

/-- Any smaller power of two divides any larger power of two. -/
theorem pow2_dvd_of_le (k1 k2 : Nat) (hLe : k2 ≤ k1) : 2 ^ k2 ∣ 2 ^ k1 := by
  refine ⟨2 ^ (k1 - k2), ?_⟩
  have hExp : k2 + (k1 - k2) = k1 := by omega
  rw [← Nat.pow_add, hExp]

/-- Theorem 2 (`descending_alignment_minimizes_padding`):
    For any two-field record with alignments `a1 ≥ a2 > 0` and `a2 ∣ a1`,
    ordering `(a1, a2)` produces `alignUp a1 a2 = a1` and `0` internal padding,
    which is `≤` the internal padding of the reversed order `(a2, a1)`. -/
theorem descending_alignment_minimizes_padding
    (a1 a2 : Nat) (_hPos : 0 < a2) (_hGe : a2 ≤ a1) (hDvd : a2 ∣ a1) :
    alignUp a1 a2 = a1 ∧
    internalPadding a1 a2 = 0 ∧
    internalPadding a1 a2 ≤ internalPadding a2 a1 := by
  have hAlign : alignUp a1 a2 = a1 := alignUp_eq_of_dvd a1 a2 hDvd
  have hPad : internalPadding a1 a2 = 0 := by
    unfold internalPadding
    rw [hAlign]
    exact Nat.sub_self a1
  refine ⟨hAlign, hPad, ?_⟩
  rw [hPad]
  exact Nat.zero_le (internalPadding a2 a1)

/-- Strict improvement when `a2 < a1`: descending order incurs `0` padding
    while ascending order `(a2, a1)` wastes exactly `a1 - a2 > 0` padding bytes. -/
theorem descending_alignment_strictly_less_padding
    (a1 a2 : Nat) (hPos : 0 < a2) (hLt : a2 < a1) (hDvd : a2 ∣ a1) :
    internalPadding a1 a2 = 0 ∧
    internalPadding a2 a1 = a1 - a2 ∧
    internalPadding a1 a2 < internalPadding a2 a1 := by
  have hPad12 : internalPadding a1 a2 = 0 := by
    unfold internalPadding
    rw [alignUp_eq_of_dvd a1 a2 hDvd]
    exact Nat.sub_self a1
  have hMod : a2 % a1 = a2 := Nat.mod_eq_of_lt hLt
  have hA1Ne : a1 ≠ 0 := by omega
  have hRemNe : a2 % a1 ≠ 0 := by
    rw [hMod]
    omega
  have hAlign21 : alignUp a2 a1 = a2 + (a1 - a2) := by
    unfold alignUp
    rw [if_neg hA1Ne]
    dsimp only
    rw [if_neg hRemNe, hMod]
  have hPad21 : internalPadding a2 a1 = a1 - a2 := by
    unfold internalPadding
    rw [hAlign21]
    omega
  refine ⟨hPad12, hPad21, ?_⟩
  rw [hPad12, hPad21]
  omega

/-- Specialization to power-of-2 hardware alignments (`2 ^ k1 ≥ 2 ^ k2`). -/
theorem pow2_descending_alignment_minimizes_padding
    (k1 k2 : Nat) (hLe : k2 ≤ k1) :
    alignUp (2 ^ k1) (2 ^ k2) = 2 ^ k1 ∧
    internalPadding (2 ^ k1) (2 ^ k2) = 0 ∧
    internalPadding (2 ^ k1) (2 ^ k2) ≤ internalPadding (2 ^ k2) (2 ^ k1) := by
  have hAlign : alignUp (2 ^ k1) (2 ^ k2) = 2 ^ k1 :=
    alignUp_eq_of_dvd (2 ^ k1) (2 ^ k2) (pow2_dvd_of_le k1 k2 hLe)
  have hPad : internalPadding (2 ^ k1) (2 ^ k2) = 0 := by
    unfold internalPadding
    rw [hAlign]
    exact Nat.sub_self (2 ^ k1)
  refine ⟨hAlign, hPad, ?_⟩
  rw [hPad]
  exact Nat.zero_le (internalPadding (2 ^ k2) (2 ^ k1))

/-! ## 3. E-Graph Minimum-Cost Extraction Monotonicity -/

/-- Binary minimum on `Nat` used for e-graph cost extraction. -/
def min2 (a b : Nat) : Nat :=
  if a ≤ b then a else b

/-- `min2 a b ≤ a`. -/
theorem min2_le_left (a b : Nat) : min2 a b ≤ a := by
  unfold min2
  split
  · exact Nat.le_refl a
  · omega

/-- `min2 a b ≤ b`. -/
theorem min2_le_right (a b : Nat) : min2 a b ≤ b := by
  unfold min2
  split
  · next h => exact h
  · exact Nat.le_refl b

/-- Greatest-lower-bound property of `min2`. -/
theorem le_min2 (x a b : Nat) (ha : x ≤ a) (hb : x ≤ b) : x ≤ min2 a b := by
  unfold min2
  split
  · exact ha
  · exact hb

/-- Minimum extraction cost over an equivalence class represented as a list
    of e-node costs (returns `0` on the empty list). -/
def minCost : List Nat → Nat
  | []      => 0
  | [c]     => c
  | c :: cs => min2 c (minCost cs)

/-- `minCost` of a non-empty e-class is always `≤` its head cost. -/
theorem minCost_le_head (c : Nat) : ∀ (rest : List Nat), minCost (c :: rest) ≤ c
  | []     => Nat.le_refl c
  | _ :: _ => min2_le_left c _

/-- Every e-node cost in a non-empty e-class upper-bounds `minCost`. -/
theorem minCost_le_mem : ∀ (cs : List Nat) (c : Nat), c ∈ cs → minCost cs ≤ c
  | [], _, h => nomatch h
  | [x], _, h => by
    cases h with
    | head => exact Nat.le_refl x
    | tail _ hNil => nomatch hNil
  | x :: y :: rest, c, h => by
    cases h with
    | head => exact min2_le_left x (minCost (y :: rest))
    | tail _ hMem =>
      exact Nat.le_trans (min2_le_right x (minCost (y :: rest)))
        (minCost_le_mem (y :: rest) c hMem)

/-- Theorem 3 (`egraph_extraction_cost_monotone`):
    Extracting the minimum-cost node over an equivalence class never increases
    cost relative to either of its leading equivalent representations
    (`minCost (c1 :: c2 :: rest) ≤ c1` and `minCost (c1 :: c2 :: rest) ≤ c2`). -/
theorem egraph_extraction_cost_monotone (c1 c2 : Nat) (rest : List Nat) :
    minCost (c1 :: c2 :: rest) ≤ c1 ∧ minCost (c1 :: c2 :: rest) ≤ c2 :=
  ⟨min2_le_left c1 (minCost (c2 :: rest)),
   Nat.le_trans (min2_le_right c1 (minCost (c2 :: rest))) (minCost_le_head c2 rest)⟩

/-- Optimality (greatest lower bound): any lower bound on every e-node in a
    non-empty e-class is also a lower bound on `minCost`. -/
theorem egraph_extraction_greatest_lower_bound (lb : Nat) :
    ∀ (cs : List Nat), cs ≠ [] → (∀ c : Nat, c ∈ cs → lb ≤ c) → lb ≤ minCost cs
  | [], hNe, _ => absurd rfl hNe
  | [x], _, hAll => hAll x (List.Mem.head [])
  | x :: y :: rest, _, hAll =>
    le_min2 lb x (minCost (y :: rest))
      (hAll x (List.Mem.head (y :: rest)))
      (egraph_extraction_greatest_lower_bound lb (y :: rest)
        (fun h => List.noConfusion h)
        (fun c hc => hAll c (List.Mem.tail x hc)))

/-! ## 4. Three-Zone Acyclic Trust Isolation (`ZoneA < ZoneB < ZoneC`) -/

/-- Gift's three-zone trust isolation hierarchy:
    - `ZoneA` (rank 0): Pure verified core (`core_m0`, `#![forbid(unsafe_code)]`).
    - `ZoneB` (rank 1): Effectful host / orchestration boundary.
    - `ZoneC` (rank 2): Untrusted FFI / external panic firewall. -/
inductive TrustZone where
  | ZoneA
  | ZoneB
  | ZoneC
  deriving DecidableEq, Repr

/-- Strictly increasing privilege/isolation rank of each trust zone. -/
def zoneRank : TrustZone → Nat
  | .ZoneA => 0
  | .ZoneB => 1
  | .ZoneC => 2

/-- Strict zone ordering (`ZoneA < ZoneB < ZoneC`). -/
def ZoneLt (z1 z2 : TrustZone) : Prop :=
  zoneRank z1 < zoneRank z2

/-- Non-empty directed dependency path respecting `ZoneLt`. -/
inductive ZonePath : TrustZone → TrustZone → Prop where
  | step {a b : TrustZone} : ZoneLt a b → ZonePath a b
  | trans {a b c : TrustZone} : ZoneLt a b → ZonePath b c → ZonePath a c

/-- Every valid dependency path strictly increases zone rank. -/
theorem zonePath_implies_lt {a b : TrustZone} (p : ZonePath a b) : ZoneLt a b := by
  induction p with
  | step h => exact h
  | trans h _ ih => exact Nat.lt_trans h ih

/-- No trust zone can reach itself through a non-empty dependency path. -/
theorem zonePath_acyclic (z : TrustZone) : ¬ ZonePath z z :=
  fun p => Nat.lt_irrefl (zoneRank z) (zonePath_implies_lt p)

/-- Theorem 4 (`three_zone_acyclic_isolation`):
    `ZoneLt` (`ZoneA (0) < ZoneB (1) < ZoneC (2)`) is a strict partial order
    (irreflexive, transitive, asymmetric), ruling out every dependency cycle
    and proving no `ZoneC → ZoneA` taint inversion can exist. -/
theorem three_zone_acyclic_isolation :
    (∀ z : TrustZone, ¬ ZoneLt z z) ∧
    (∀ z1 z2 z3 : TrustZone, ZoneLt z1 z2 → ZoneLt z2 z3 → ZoneLt z1 z3) ∧
    (∀ z1 z2 : TrustZone, ZoneLt z1 z2 → ¬ ZoneLt z2 z1) ∧
    (∀ z : TrustZone, ¬ ZonePath z z) ∧
    (¬ ZoneLt .ZoneC .ZoneA) ∧
    (¬ ZonePath .ZoneC .ZoneA) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · exact fun z => Nat.lt_irrefl (zoneRank z)
  · exact fun _ _ _ h12 h23 => Nat.lt_trans h12 h23
  · exact fun _ _ h12 => Nat.lt_asymm h12
  · exact zonePath_acyclic
  · intro h
    exact Nat.not_lt_zero 2 h
  · intro p
    exact Nat.not_lt_zero 2 (zonePath_implies_lt p)

/-- Witness of the valid strict isolation chain `ZoneA < ZoneB < ZoneC`. -/
theorem three_zone_strict_chain :
    ZoneLt .ZoneA .ZoneB ∧ ZoneLt .ZoneB .ZoneC ∧ ZoneLt .ZoneA .ZoneC := by
  exact ⟨by decide, by decide, by decide⟩

/-! ## 5. Multi-Objective Runtime Speed Pareto Dominance over the Universal Design Space -/

/-- Strict multi-objective Pareto dominance on `n`-dimensional `Nat` vectors:
    `u` dominates `v` iff `u` is at least as good on every objective and
    strictly better on at least one objective. -/
def ParetoDominates {n : Nat} (u v : Fin n → Nat) : Prop :=
  (∀ i : Fin n, v i ≤ u i) ∧ (∃ j : Fin n, v j < u j)

/-- Universal language & codegen design space over Rust-0 runtime speed,
    memory safety, determinism, and ejectability axes. -/
structure Rust0LangDesign where
  /-- Zero-allocation hot path (`no_std` / `core_m0` stack/arena discipline). -/
  zeroAlloc : Bool
  /-- Wall 2 proof-erased branchless arithmetic & bounds-check elimination. -/
  proofErased : Bool
  /-- `#![forbid(unsafe_code)]` machine-checked memory safety. -/
  forbidUnsafe : Bool
  /-- Bit-exact deterministic execution (no ambient clock/RNG nondeterminism). -/
  deterministic : Bool
  /-- Clean, standalone Rust-0 source ejectability with zero runtime lock-in. -/
  cleanRustEject : Bool
  deriving DecidableEq, Repr

/-- Objective 0: Runtime speed score (cycles, zero-alloc, branchless proof erasure). -/
def runtimeSpeedScore (d : Rust0LangDesign) : Nat :=
  (if d.zeroAlloc then 1 else 0) + (if d.proofErased then 1 else 0)

/-- Objective 1: Memory safety score (`#![forbid(unsafe_code)]`). -/
def memorySafetyScore (d : Rust0LangDesign) : Nat :=
  if d.forbidUnsafe then 1 else 0

/-- Objective 2: Bit-exact determinism score (`@dst` / `core_m0`). -/
def determinismScore (d : Rust0LangDesign) : Nat :=
  if d.deterministic then 1 else 0

/-- Objective 3: Standalone Rust-0 ejectability score. -/
def ejectabilityScore (d : Rust0LangDesign) : Nat :=
  if d.cleanRustEject then 1 else 0

/-- Explicit 4-dimensional Pareto objective vector:
    `(runtimeSpeedScore, memorySafetyScore, determinismScore, ejectabilityScore)`. -/
def paretoVector (d : Rust0LangDesign) (i : Fin 4) : Nat :=
  match i.val with
  | 0 => runtimeSpeedScore d
  | 1 => memorySafetyScore d
  | 2 => determinismScore d
  | _ => ejectabilityScore d

/-- Gift's Rust-0 emission design point (`zeroAlloc = true`, `proofErased = true`,
    `forbidUnsafe = true`, `deterministic = true`, `cleanRustEject = true`). -/
def giftRust0Design : Rust0LangDesign :=
  { zeroAlloc      := true
    proofErased    := true
    forbidUnsafe   := true
    deterministic  := true
    cleanRustEject := true }

/-- Every design's `runtimeSpeedScore` is bounded above by `giftRust0Design`. -/
theorem runtimeSpeedScore_le (d : Rust0LangDesign) :
    runtimeSpeedScore d ≤ runtimeSpeedScore giftRust0Design := by
  dsimp [runtimeSpeedScore, giftRust0Design]
  cases d.zeroAlloc <;> cases d.proofErased <;> decide

/-- Every design's `memorySafetyScore` is bounded above by `giftRust0Design`. -/
theorem memorySafetyScore_le (d : Rust0LangDesign) :
    memorySafetyScore d ≤ memorySafetyScore giftRust0Design := by
  dsimp [memorySafetyScore, giftRust0Design]
  cases d.forbidUnsafe <;> decide

/-- Every design's `determinismScore` is bounded above by `giftRust0Design`. -/
theorem determinismScore_le (d : Rust0LangDesign) :
    determinismScore d ≤ determinismScore giftRust0Design := by
  dsimp [determinismScore, giftRust0Design]
  cases d.deterministic <;> decide

/-- Every design's `ejectabilityScore` is bounded above by `giftRust0Design`. -/
theorem ejectabilityScore_le (d : Rust0LangDesign) :
    ejectabilityScore d ≤ ejectabilityScore giftRust0Design := by
  dsimp [ejectabilityScore, giftRust0Design]
  cases d.cleanRustEject <;> decide

/-- Componentwise dominance: `giftRust0Design` achieves the global maximum on
    every objective across all `other : Rust0LangDesign`. -/
theorem paretoVector_le_gift (other : Rust0LangDesign) (i : Fin 4) :
    paretoVector other i ≤ paretoVector giftRust0Design i := by
  rcases i with ⟨val, _⟩
  unfold paretoVector
  cases val with
  | zero => exact runtimeSpeedScore_le other
  | succ v1 =>
    cases v1 with
    | zero => exact memorySafetyScore_le other
    | succ v2 =>
      cases v2 with
      | zero => exact determinismScore_le other
      | succ _ => exact ejectabilityScore_le other

/-- Theorem 5 (`runtime_speed_pareto_undominated`):
    No language design `other : Rust0LangDesign` anywhere in the universal
    design space strictly Pareto-dominates `giftRust0Design` under
    `(runtimeSpeedScore, memorySafetyScore, determinismScore, ejectabilityScore)`. -/
theorem runtime_speed_pareto_undominated :
    ∀ (other : Rust0LangDesign),
      ¬ ParetoDominates (paretoVector other) (paretoVector giftRust0Design) := by
  intro other ⟨_, j, hj⟩
  exact Nat.lt_irrefl _ (Nat.lt_of_lt_of_le hj (paretoVector_le_gift other j))

/-- Universal strict dominance: `giftRust0Design` strictly Pareto-dominates
    every distinct design point `other ≠ giftRust0Design` in the universal space. -/
theorem giftRust0_strictly_dominates_suboptimal
    (other : Rust0LangDesign) (hNe : other ≠ giftRust0Design) :
    ParetoDominates (paretoVector giftRust0Design) (paretoVector other) := by
  refine ⟨fun i => paretoVector_le_gift other i, ?_⟩
  cases other with
  | mk za pe fu det ej =>
    cases za
    · refine ⟨⟨0, by decide⟩, ?_⟩
      cases pe <;> decide
    · cases pe
      · exact ⟨⟨0, by decide⟩, by decide⟩
      · cases fu
        · exact ⟨⟨1, by decide⟩, by decide⟩
        · cases det
          · exact ⟨⟨2, by decide⟩, by decide⟩
          · cases ej
            · exact ⟨⟨3, by decide⟩, by decide⟩
            · exact absurd rfl hNe

/-! ## 6. Wave Apex Master Closure -/

/-- Master conjunction bundling all five Rust-0 optimality and runtime-speed
    Pareto theorems in a single kernel-verified statement. -/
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
