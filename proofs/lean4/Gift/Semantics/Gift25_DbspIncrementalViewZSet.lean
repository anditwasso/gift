-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DataAndTooling) @axis(DeterminismAndNumerics)
/-!
# Gift25: DBSP Incremental View Maintenance over ℤ-Sets

A self-contained Lean 4.36.0 (pure core, zero Mathlib) formalization of
**DBSP: Automatic Incremental View Maintenance for Rich Query Languages**
(Budiu, Chajed, McSherry, Ryzhyk, Tannen, VLDB 2023).

## Contents
1. **ℤ-Sets** (`ZSet K := K → Int`): abelian group & ℤ-module structure
   (`zZero`, `zAdd`, `zNeg`, `zSub`, `zScale`), proven in `zset_abelian_group`.
2. **Discrete-Time Streams** (`Stream α := Nat → α`): delay (`delay`),
   differentiation (`diff`), and integration (`integ`).
3. **Fundamental Theorem of DBSP**:
   - Part 1 (`integ_diff_inverse`): `integ (diff s) t = s t`
   - Part 2 (`diff_integ_inverse`): `diff (integ s) t = s t`
4. **Linear Operators & Incrementalization**:
   - `IsLinear Q` (`map_add`, `map_zero`), closure under negation/subtraction/composition
   - **DBSP Linear Incrementalization Theorem** (`linear_operator_incremental_equiv`):
     `diff (fun t => Q (s t)) t = Q (diff s t)`
   - End-to-end IVM reconstruction (`linear_ivm_end_to_end`):
     `integ (fun t => Q (diff s t)) t = Q (s t)`
   - Concrete relational operators: `zFilter` (`zFilter_isLinear`), `zMap` (`zMap_isLinear`),
     and `zScale` (`zScale_isLinear`).
5. **Stream Linearity, Bilinear Incremental Join (`Δ(a ⋈ b)`), & Non-Linearity Counterexample**:
   - Stream additivity & scaling for `delay`, `diff`, and `integ`.
   - `IsBilinear`, 2-term & 3-term DBSP bilinear incremental join theorems, `zJoin_isBilinear`,
     and single-step incremental join maintenance (`bilinear_ivm_step`).
   - Non-linearity counterexample for `zDistinct` (`zDistinct_not_linear`).
-/

namespace Gift25.Dbsp

/-! ## 1. ℤ-Sets and Algebraic Structure -/

/-- A ℤ-set maps each key `k : K` to an integer multiplicity (weight). -/
abbrev ZSet (K : Type) : Type := K → Int

/-- The empty ℤ-set (additive identity). -/
def zZero {K : Type} : ZSet K := fun _ => 0

/-- Pointwise addition of ℤ-sets. -/
def zAdd {K : Type} (a b : ZSet K) : ZSet K := fun k => a k + b k

/-- Pointwise negation (additive inverse) of a ℤ-set. -/
def zNeg {K : Type} (a : ZSet K) : ZSet K := fun k => -(a k)

/-- Pointwise subtraction of ℤ-sets. -/
def zSub {K : Type} (a b : ZSet K) : ZSet K := fun k => a k - b k

/-- Scalar multiplication of a ℤ-set by an integer weight. -/
def zScale {K : Type} (c : Int) (a : ZSet K) : ZSet K := fun k => c * a k

@[simp] theorem zZero_apply {K : Type} (k : K) : zZero k = 0 := rfl
@[simp] theorem zAdd_apply {K : Type} (a b : ZSet K) (k : K) : zAdd a b k = a k + b k := rfl
@[simp] theorem zNeg_apply {K : Type} (a : ZSet K) (k : K) : zNeg a k = -(a k) := rfl
@[simp] theorem zSub_apply {K : Type} (a b : ZSet K) (k : K) : zSub a b k = a k - b k := rfl
@[simp] theorem zScale_apply {K : Type} (c : Int) (a : ZSet K) (k : K) : zScale c a k = c * a k := rfl

theorem zAdd_assoc {K : Type} (a b c : ZSet K) :
    zAdd (zAdd a b) c = zAdd a (zAdd b c) := by
  funext k; simp [zAdd]; omega

theorem zAdd_comm {K : Type} (a b : ZSet K) :
    zAdd a b = zAdd b a := by
  funext k; simp [zAdd]; omega

theorem zAdd_zero {K : Type} (a : ZSet K) :
    zAdd a zZero = a := by
  funext k; simp [zAdd, zZero]

theorem zZero_add {K : Type} (a : ZSet K) :
    zAdd zZero a = a := by
  funext k; simp [zAdd, zZero]

theorem zAdd_neg {K : Type} (a : ZSet K) :
    zAdd a (zNeg a) = zZero := by
  funext k; simp [zAdd, zNeg, zZero]; omega

theorem zNeg_add {K : Type} (a : ZSet K) :
    zAdd (zNeg a) a = zZero := by
  funext k; simp [zAdd, zNeg, zZero]; omega

theorem zSub_eq_add_neg {K : Type} (a b : ZSet K) :
    zSub a b = zAdd a (zNeg b) := by
  funext k; simp [zSub, zAdd, zNeg]; omega

theorem zSub_zero {K : Type} (a : ZSet K) :
    zSub a zZero = a := by
  funext k; simp [zSub, zZero]

theorem zAdd_sub_cancel {K : Type} (a b : ZSet K) :
    zAdd a (zSub b a) = b := by
  funext k; simp [zAdd, zSub]; omega

theorem zSub_add_cancel {K : Type} (a b : ZSet K) :
    zSub (zAdd a b) a = b := by
  funext k; simp [zSub, zAdd]; omega

/-- **Abelian Group Theorem for ℤ-Sets**:
    `(ZSet K, zAdd, zZero, zNeg)` satisfies associativity, commutativity,
    left/right identity, and left/right inverse laws. -/
theorem zset_abelian_group (K : Type) :
    (∀ a b c : ZSet K, zAdd (zAdd a b) c = zAdd a (zAdd b c)) ∧
    (∀ a b : ZSet K, zAdd a b = zAdd b a) ∧
    (∀ a : ZSet K, zAdd zZero a = a) ∧
    (∀ a : ZSet K, zAdd a zZero = a) ∧
    (∀ a : ZSet K, zAdd (zNeg a) a = zZero) ∧
    (∀ a : ZSet K, zAdd a (zNeg a) = zZero) :=
  ⟨zAdd_assoc, zAdd_comm, zZero_add, zAdd_zero, zNeg_add, zAdd_neg⟩

/-- ℤ-module laws for `zScale`. -/
theorem zset_module_laws (K : Type) :
    (∀ (c : Int) (a b : ZSet K), zScale c (zAdd a b) = zAdd (zScale c a) (zScale c b)) ∧
    (∀ (c₁ c₂ : Int) (a : ZSet K), zScale (c₁ + c₂) a = zAdd (zScale c₁ a) (zScale c₂ a)) ∧
    (∀ (c₁ c₂ : Int) (a : ZSet K), zScale (c₁ * c₂) a = zScale c₁ (zScale c₂ a)) ∧
    (∀ (a : ZSet K), zScale 1 a = a) ∧
    (∀ (a : ZSet K), zScale 0 a = zZero) := by
  refine ⟨?_, ?_, ?_, ?_, ?_⟩
  · intro c a b; funext k; simp [zScale, zAdd, Int.mul_add]
  · intro c₁ c₂ a; funext k; simp [zScale, zAdd, Int.add_mul]
  · intro c₁ c₂ a; funext k; simp [zScale, Int.mul_assoc]
  · intro a; funext k; simp [zScale]
  · intro a; funext k; simp [zScale, zZero]

/-! ## 2. Discrete-Time Streams, Delay, Differentiation, and Integration -/

/-- A discrete-time infinite stream of values of type `α`. -/
abbrev Stream (α : Type) : Type := Nat → α

/-- Unit delay operator `z⁻¹` initialized with `z` at time `0`. -/
def delay {α : Type} (z : α) (s : Stream α) : Stream α
  | 0 => z
  | t + 1 => s t

/-- Stream differentiation operator `D(s)[t] = s[t] - z⁻¹(s)[t]`. -/
def diff {K : Type} (s : Stream (ZSet K)) : Stream (ZSet K) :=
  fun t => zSub (s t) (delay zZero s t)

/-- Stream integration operator `I(s)[0] = s[0]`, `I(s)[t+1] = I(s)[t] + s[t+1]`. -/
def integ {K : Type} (s : Stream (ZSet K)) : Stream (ZSet K)
  | 0 => s 0
  | t + 1 => zAdd (integ s t) (s (t + 1))

/-! ## 3. Fundamental Theorem of DBSP -/

/-- **Fundamental Theorem of DBSP (Part 1)**:
    Integration is a left inverse of differentiation: `I(D(s))[t] = s[t]` for all `t`. -/
theorem integ_diff_inverse {K : Type} (s : Stream (ZSet K)) (t : Nat) :
    integ (diff s) t = s t := by
  induction t with
  | zero =>
    change zSub (s 0) zZero = s 0
    exact zSub_zero (s 0)
  | succ t ih =>
    change zAdd (integ (diff s) t) (zSub (s (t + 1)) (s t)) = s (t + 1)
    rw [ih]
    exact zAdd_sub_cancel (s t) (s (t + 1))

/-- **Fundamental Theorem of DBSP (Part 2)**:
    Differentiation is a left inverse of integration: `D(I(s))[t] = s[t]` for all `t`. -/
theorem diff_integ_inverse {K : Type} (s : Stream (ZSet K)) (t : Nat) :
    diff (integ s) t = s t := by
  cases t with
  | zero =>
    change zSub (s 0) zZero = s 0
    exact zSub_zero (s 0)
  | succ t =>
    change zSub (zAdd (integ s t) (s (t + 1))) (integ s t) = s (t + 1)
    exact zSub_add_cancel (integ s t) (s (t + 1))

/-! ## 4. Linear Query Operators and DBSP Incrementalization -/

/-- A query operator `Q : ZSet K → ZSet V` is linear if it preserves addition and zero. -/
structure IsLinear {K V : Type} (Q : ZSet K → ZSet V) : Prop where
  map_add : ∀ a b : ZSet K, Q (zAdd a b) = zAdd (Q a) (Q b)
  map_zero : Q zZero = zZero

/-- Every linear operator preserves additive inverses (`zNeg`). -/
theorem linear_preserves_neg {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (a : ZSet K) :
    Q (zNeg a) = zNeg (Q a) := by
  have hSum : zAdd (Q a) (Q (zNeg a)) = zZero := by
    rw [← hQ.map_add, zAdd_neg, hQ.map_zero]
  funext v
  have hv : Q a v + Q (zNeg a) v = 0 := congrFun hSum v
  change Q (zNeg a) v = -(Q a v)
  omega

/-- Every linear operator preserves subtraction (`zSub`). -/
theorem linear_preserves_sub {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (a b : ZSet K) :
    Q (zSub a b) = zSub (Q a) (Q b) := by
  rw [zSub_eq_add_neg, hQ.map_add, linear_preserves_neg hQ, ← zSub_eq_add_neg]

/-- Composition of linear operators is linear. -/
theorem linear_comp {K V W : Type} {Q₁ : ZSet K → ZSet V} {Q₂ : ZSet V → ZSet W}
    (h₁ : IsLinear Q₁) (h₂ : IsLinear Q₂) :
    IsLinear (fun a => Q₂ (Q₁ a)) where
  map_add a b := by rw [h₁.map_add, h₂.map_add]
  map_zero := by rw [h₁.map_zero, h₂.map_zero]

/-- **DBSP Linear Incrementalization Theorem**:
    For any linear operator `Q`, the incrementalized operator `Q^Δ = D ∘ ↑Q ∘ I`
    simplifies to `↑Q` itself: applying `Q` directly to input deltas produces the
    exact output view deltas: `D(↑Q(s))[t] = Q(D(s)[t])`. -/
theorem linear_operator_incremental_equiv {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (s : Stream (ZSet K)) (t : Nat) :
    diff (fun τ => Q (s τ)) t = Q (diff s t) := by
  cases t with
  | zero =>
    change zSub (Q (s 0)) zZero = Q (zSub (s 0) zZero)
    rw [zSub_zero, zSub_zero]
  | succ t =>
    change zSub (Q (s (t + 1))) (Q (s t)) = Q (zSub (s (t + 1)) (s t))
    rw [linear_preserves_sub hQ]

/-- End-to-end IVM correctness for linear views:
    integrating the incremental delta stream `t ↦ Q (diff s t)` reproduces the
    exact full recomputed view `Q (s t)` at every discrete timestamp `t`. -/
theorem linear_ivm_end_to_end {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (s : Stream (ZSet K)) (t : Nat) :
    integ (fun τ => Q (diff s τ)) t = Q (s t) := by
  have hStream : (fun τ => Q (diff s τ)) = diff (fun τ => Q (s τ)) := by
    funext τ
    exact (linear_operator_incremental_equiv hQ s τ).symm
  rw [hStream]
  exact integ_diff_inverse (fun τ => Q (s τ)) t

/-- Chain rule for pipelines of linear operators (`Q₂ ∘ Q₁`). -/
theorem linear_pipeline_incremental_equiv {K V W : Type}
    {Q₁ : ZSet K → ZSet V} {Q₂ : ZSet V → ZSet W}
    (h₁ : IsLinear Q₁) (h₂ : IsLinear Q₂) (s : Stream (ZSet K)) (t : Nat) :
    diff (fun τ => Q₂ (Q₁ (s τ))) t = Q₂ (Q₁ (diff s t)) :=
  linear_operator_incremental_equiv (linear_comp h₁ h₂) s t

/-! ## 5. Concrete Linear Relational Operators: Filter, Map, and Scale -/

/-- Relational selection (`σ_p`): retains keys satisfying predicate `p`, zeroing others. -/
def zFilter {K : Type} (p : K → Bool) (a : ZSet K) : ZSet K :=
  fun k => if p k then a k else 0

/-- `zFilter p` is a linear operator on ℤ-sets. -/
theorem zFilter_isLinear {K : Type} (p : K → Bool) : IsLinear (zFilter p) where
  map_add a b := by
    funext k
    simp only [zFilter, zAdd]
    cases p k <;> simp
  map_zero := by
    funext k
    simp only [zFilter, zZero]
    cases p k <;> simp

/-- Relational projection / map (`π_f`) over a finite support list `keys : List K`:
    sums multiplicities of all keys in `keys` mapping to each output value `v`. -/
def zMap {K V : Type} [DecidableEq V] : List K → (K → V) → ZSet K → ZSet V
  | [], _, _, _ => 0
  | k :: ks, f, a, v => (if f k = v then a k else 0) + zMap ks f a v

/-- `zMap keys f` is a linear operator on ℤ-sets. -/
theorem zMap_isLinear {K V : Type} [DecidableEq V] (keys : List K) (f : K → V) :
    IsLinear (zMap keys f) where
  map_add a b := by
    funext v
    induction keys with
    | nil => simp [zMap, zAdd]
    | cons k ks ih =>
      simp only [zMap, zAdd] at ih ⊢
      by_cases h : f k = v
      · simp [h, ih]; omega
      · simp [h, ih]
  map_zero := by
    funext v
    induction keys with
    | nil => simp [zMap, zZero]
    | cons k ks ih =>
      simp only [zMap, zZero] at ih ⊢
      by_cases h : f k = v <;> simp [h, ih]

/-- Scalar multiplication `zScale c` is a linear operator on ℤ-sets. -/
theorem zScale_isLinear (K : Type) (c : Int) : IsLinear (@zScale K c) where
  map_add a b := by
    funext k
    simp [zScale, zAdd, Int.mul_add]
  map_zero := by
    funext k
    simp [zScale, zZero]

/-! ## 6. Stream Linearity, Bilinear Incremental Joins, and Non-Linearity Counterexample -/

/-- Pointwise zero stream. -/
def sZero {K : Type} : Stream (ZSet K) := fun _ => zZero

/-- Pointwise addition of two ℤ-set streams. -/
def sAdd {K : Type} (s₁ s₂ : Stream (ZSet K)) : Stream (ZSet K) :=
  fun t => zAdd (s₁ t) (s₂ t)

/-- `delay` distributes over pointwise stream addition. -/
theorem delay_preserves_add {K : Type} (s₁ s₂ : Stream (ZSet K)) (t : Nat) :
    delay zZero (sAdd s₁ s₂) t = zAdd (delay zZero s₁ t) (delay zZero s₂ t) := by
  cases t with
  | zero =>
    change zZero = zAdd zZero zZero
    exact (zAdd_zero zZero).symm
  | succ _ =>
    rfl

/-- Stream differentiation `D` maps the zero stream to the zero stream. -/
theorem diff_zero {K : Type} (t : Nat) :
    diff (@sZero K) t = zZero := by
  cases t with
  | zero =>
    change zSub zZero zZero = zZero
    exact zSub_zero zZero
  | succ _ =>
    change zSub zZero zZero = zZero
    exact zSub_zero zZero

/-- Stream differentiation `D` is additive: `D(s₁ + s₂)[t] = D(s₁)[t] + D(s₂)[t]`. -/
theorem diff_preserves_add {K : Type} (s₁ s₂ : Stream (ZSet K)) (t : Nat) :
    diff (sAdd s₁ s₂) t = zAdd (diff s₁ t) (diff s₂ t) := by
  funext k
  cases t with
  | zero =>
    simp [diff, delay, sAdd, zSub, zAdd, zZero]
  | succ t =>
    simp [diff, delay, sAdd, zSub, zAdd]
    omega

/-- Stream integration `I` maps the zero stream to the zero stream. -/
theorem integ_zero {K : Type} (t : Nat) :
    integ (@sZero K) t = zZero := by
  induction t with
  | zero =>
    rfl
  | succ t ih =>
    change zAdd (integ sZero t) zZero = zZero
    rw [ih]
    exact zAdd_zero zZero

/-- Stream integration `I` is additive: `I(s₁ + s₂)[t] = I(s₁)[t] + I(s₂)[t]`. -/
theorem integ_preserves_add {K : Type} (s₁ s₂ : Stream (ZSet K)) (t : Nat) :
    integ (sAdd s₁ s₂) t = zAdd (integ s₁ t) (integ s₂ t) := by
  induction t with
  | zero =>
    rfl
  | succ t ih =>
    change zAdd (integ (sAdd s₁ s₂) t) (zAdd (s₁ (t + 1)) (s₂ (t + 1))) =
      zAdd (zAdd (integ s₁ t) (s₁ (t + 1))) (zAdd (integ s₂ t) (s₂ (t + 1)))
    rw [ih]
    funext k
    simp [zAdd]
    omega

/-- Stream integration `I` commutes with scalar multiplication `zScale c`. -/
theorem integ_preserves_scale {K : Type} (c : Int) (s : Stream (ZSet K)) (t : Nat) :
    integ (fun τ => zScale c (s τ)) t = zScale c (integ s t) := by
  induction t with
  | zero =>
    rfl
  | succ t ih =>
    change zAdd (integ (fun τ => zScale c (s τ)) t) (zScale c (s (t + 1))) =
      zScale c (zAdd (integ s t) (s (t + 1)))
    rw [ih]
    funext k
    simp [zScale, zAdd, Int.mul_add]

/-- Stream differentiation `D` commutes with scalar multiplication `zScale c`. -/
theorem diff_preserves_scale {K : Type} (c : Int) (s : Stream (ZSet K)) (t : Nat) :
    diff (fun τ => zScale c (s τ)) t = zScale c (diff s t) := by
  have hLin : IsLinear (@zScale K c) := zScale_isLinear K c
  exact linear_operator_incremental_equiv hLin s t

/-- A binary operator `B : ZSet K₁ → ZSet K₂ → ZSet V` is bilinear if it is linear
    in each argument independently (e.g. relational equi-join and Cartesian product). -/
structure IsBilinear {K₁ K₂ V : Type} (B : ZSet K₁ → ZSet K₂ → ZSet V) : Prop where
  map_add_left : ∀ a₁ a₂ b, B (zAdd a₁ a₂) b = zAdd (B a₁ b) (B a₂ b)
  map_add_right : ∀ a b₁ b₂, B a (zAdd b₁ b₂) = zAdd (B a b₁) (B a b₂)
  map_zero_left : ∀ b, B zZero b = zZero
  map_zero_right : ∀ a, B a zZero = zZero

/-- Fixing the right argument of a bilinear operator yields a linear operator. -/
theorem bilinear_left_linear {K₁ K₂ V : Type} {B : ZSet K₁ → ZSet K₂ → ZSet V}
    (hB : IsBilinear B) (b : ZSet K₂) :
    IsLinear (fun a => B a b) where
  map_add a₁ a₂ := hB.map_add_left a₁ a₂ b
  map_zero := hB.map_zero_left b

/-- Fixing the left argument of a bilinear operator yields a linear operator. -/
theorem bilinear_right_linear {K₁ K₂ V : Type} {B : ZSet K₁ → ZSet K₂ → ZSet V}
    (hB : IsBilinear B) (a : ZSet K₁) :
    IsLinear (fun b => B a b) where
  map_add b₁ b₂ := hB.map_add_right a b₁ b₂
  map_zero := hB.map_zero_right a

/-- **DBSP Bilinear Incrementalization (2-Term Form)**:
    `D(B(s₁, s₂))[t+1] = B(D(s₁)[t+1], s₂[t+1]) + B(s₁[t], D(s₂)[t+1])`. -/
theorem bilinear_incremental_two_term {K₁ K₂ V : Type}
    {B : ZSet K₁ → ZSet K₂ → ZSet V} (hB : IsBilinear B)
    (s₁ : Stream (ZSet K₁)) (s₂ : Stream (ZSet K₂)) (t : Nat) :
    diff (fun τ => B (s₁ τ) (s₂ τ)) (t + 1) =
      zAdd (B (diff s₁ (t + 1)) (s₂ (t + 1))) (B (s₁ t) (diff s₂ (t + 1))) := by
  have hLeft : B (zSub (s₁ (t + 1)) (s₁ t)) (s₂ (t + 1)) =
      zSub (B (s₁ (t + 1)) (s₂ (t + 1))) (B (s₁ t) (s₂ (t + 1))) :=
    linear_preserves_sub (bilinear_left_linear hB (s₂ (t + 1))) (s₁ (t + 1)) (s₁ t)
  have hRight : B (s₁ t) (zSub (s₂ (t + 1)) (s₂ t)) =
      zSub (B (s₁ t) (s₂ (t + 1))) (B (s₁ t) (s₂ t)) :=
    linear_preserves_sub (bilinear_right_linear hB (s₁ t)) (s₂ (t + 1)) (s₂ t)
  change zSub (B (s₁ (t + 1)) (s₂ (t + 1))) (B (s₁ t) (s₂ t)) =
    zAdd (B (zSub (s₁ (t + 1)) (s₁ t)) (s₂ (t + 1))) (B (s₁ t) (zSub (s₂ (t + 1)) (s₂ t)))
  rw [hLeft, hRight]
  funext v
  simp [zAdd, zSub]
  omega

/-- **DBSP Bilinear Incrementalization (3-Term Expanded Join Formula)**:
    `Δ(a ⋈ b) = Δa ⋈ z⁻¹(b) + z⁻¹(a) ⋈ Δb + Δa ⋈ Δb`. -/
theorem bilinear_incremental_three_term {K₁ K₂ V : Type}
    {B : ZSet K₁ → ZSet K₂ → ZSet V} (hB : IsBilinear B)
    (s₁ : Stream (ZSet K₁)) (s₂ : Stream (ZSet K₂)) (t : Nat) :
    diff (fun τ => B (s₁ τ) (s₂ τ)) (t + 1) =
      zAdd (zAdd (B (diff s₁ (t + 1)) (s₂ t)) (B (s₁ t) (diff s₂ (t + 1))))
           (B (diff s₁ (t + 1)) (diff s₂ (t + 1))) := by
  rw [bilinear_incremental_two_term hB s₁ s₂ t]
  have hs₂ : s₂ (t + 1) = zAdd (s₂ t) (diff s₂ (t + 1)) := by
    change s₂ (t + 1) = zAdd (s₂ t) (zSub (s₂ (t + 1)) (s₂ t))
    exact (zAdd_sub_cancel (s₂ t) (s₂ (t + 1))).symm
  rw [hs₂, hB.map_add_right]
  funext v
  simp [zAdd]
  omega

/-- Pointwise natural/equi-join of two ℤ-sets on shared key space `K`. -/
def zJoin {K : Type} (a b : ZSet K) : ZSet K := fun k => a k * b k

/-- Pointwise ℤ-set join `zJoin` is bilinear. -/
theorem zJoin_isBilinear (K : Type) : IsBilinear (@zJoin K) where
  map_add_left a₁ a₂ b := by
    funext k
    simp [zJoin, zAdd, Int.add_mul]
  map_add_right a b₁ b₂ := by
    funext k
    simp [zJoin, zAdd, Int.mul_add]
  map_zero_left b := by
    funext k
    simp [zJoin, zZero]
  map_zero_right a := by
    funext k
    simp [zJoin, zZero]

/-- Single-step incremental join maintenance: adding the 3-term DBSP bilinear delta
    to the previous materialized join `B(s₁[t], s₂[t])` reproduces `B(s₁[t+1], s₂[t+1])`. -/
theorem bilinear_ivm_step {K₁ K₂ V : Type}
    {B : ZSet K₁ → ZSet K₂ → ZSet V} (hB : IsBilinear B)
    (s₁ : Stream (ZSet K₁)) (s₂ : Stream (ZSet K₂)) (t : Nat) :
    zAdd (B (s₁ t) (s₂ t))
      (zAdd (zAdd (B (diff s₁ (t + 1)) (s₂ t)) (B (s₁ t) (diff s₂ (t + 1))))
            (B (diff s₁ (t + 1)) (diff s₂ (t + 1)))) =
      B (s₁ (t + 1)) (s₂ (t + 1)) := by
  rw [← bilinear_incremental_three_term hB s₁ s₂ t]
  change zAdd (B (s₁ t) (s₂ t)) (zSub (B (s₁ (t + 1)) (s₂ (t + 1))) (B (s₁ t) (s₂ t))) =
    B (s₁ (t + 1)) (s₂ (t + 1))
  exact zAdd_sub_cancel (B (s₁ t) (s₂ t)) (B (s₁ (t + 1)) (s₂ (t + 1)))

/-- Distinct (set-threshold) operator: clamps positive multiplicities to `1`, else `0`. -/
def zDistinct {K : Type} (a : ZSet K) : ZSet K :=
  fun k => if a k > 0 then 1 else 0

/-- Counterexample: `zDistinct` is NOT linear, so DBSP must wrap it with `I` and `D`
    rather than applying it directly to raw input deltas. -/
theorem zDistinct_not_linear : ¬ IsLinear (@zDistinct Nat) := by
  intro hLin
  let unit : ZSet Nat := fun _ => 1
  have hAdd : zDistinct (zAdd unit unit) 0 = zAdd (zDistinct unit) (zDistinct unit) 0 :=
    congrFun (hLin.map_add unit unit) 0
  have hLhs : zDistinct (zAdd unit unit) 0 = 1 := by decide
  have hRhs : zAdd (zDistinct unit) (zDistinct unit) 0 = 2 := by decide
  rw [hLhs, hRhs] at hAdd
  omega

/-- Consecutive selections fuse into a single conjunctive selection. -/
theorem zFilter_conj {K : Type} (p₁ p₂ : K → Bool) (a : ZSet K) :
    zFilter p₁ (zFilter p₂ a) = zFilter (fun k => p₁ k && p₂ k) a := by
  funext k
  simp only [zFilter]
  by_cases hp₁ : p₁ k = true <;> by_cases hp₂ : p₂ k = true <;> simp [hp₁, hp₂]

/-- `zMap` decomposes additively across appended finite support lists. -/
theorem zMap_append {K V : Type} [DecidableEq V]
    (ks₁ ks₂ : List K) (f : K → V) (a : ZSet K) (v : V) :
    zMap (ks₁ ++ ks₂) f a v = zMap ks₁ f a v + zMap ks₂ f a v := by
  induction ks₁ with
  | nil =>
    simp [zMap]
  | cons k ks ih =>
    simp only [List.cons_append, zMap, ih]
    omega

/-- End-to-end incremental view maintenance for relational selection `zFilter p`. -/
theorem zFilter_ivm_end_to_end {K : Type} (p : K → Bool)
    (s : Stream (ZSet K)) (t : Nat) :
    integ (fun τ => zFilter p (diff s τ)) t = zFilter p (s t) := by
  have hLin : IsLinear (zFilter p) := zFilter_isLinear p
  exact linear_ivm_end_to_end hLin s t

/-- End-to-end incremental view maintenance for relational projection `zMap keys f`. -/
theorem zMap_ivm_end_to_end {K V : Type} [DecidableEq V]
    (keys : List K) (f : K → V) (s : Stream (ZSet K)) (t : Nat) :
    integ (fun τ => zMap keys f (diff s τ)) t = zMap keys f (s t) := by
  have hLin : IsLinear (zMap keys f) := zMap_isLinear keys f
  exact linear_ivm_end_to_end hLin s t

end Gift25.Dbsp

/-! ## 7. Kernel Axiom Verification -/
