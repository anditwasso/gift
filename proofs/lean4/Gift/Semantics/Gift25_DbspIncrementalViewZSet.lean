-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DataAndTooling) @axis(DeterminismAndNumerics)
/-! # Gift25: DBSP Incremental View Maintenance over ℤ-Sets -/

namespace Gift25.Dbsp

/-! ## 1. ℤ-Sets and Algebraic Structure -/

abbrev ZSet (K : Type) : Type := K → Int

def zZero {K : Type} : ZSet K := fun _ => 0
def zAdd {K : Type} (a b : ZSet K) : ZSet K := fun k => a k + b k
def zNeg {K : Type} (a : ZSet K) : ZSet K := fun k => -(a k)
def zSub {K : Type} (a b : ZSet K) : ZSet K := fun k => a k - b k
def zScale {K : Type} (c : Int) (a : ZSet K) : ZSet K := fun k => c * a k

theorem zAdd_neg {K : Type} (a : ZSet K) : zAdd a (zNeg a) = zZero := by
  funext k; simp [zAdd, zNeg, zZero]; omega

theorem zSub_eq_add_neg {K : Type} (a b : ZSet K) : zSub a b = zAdd a (zNeg b) := by
  funext k; simp [zSub, zAdd, zNeg]; omega

theorem zSub_zero {K : Type} (a : ZSet K) : zSub a zZero = a := by
  funext k; simp [zSub, zZero]

theorem zAdd_sub_cancel {K : Type} (a b : ZSet K) : zAdd a (zSub b a) = b := by
  funext k; simp [zAdd, zSub]; omega

theorem zSub_add_cancel {K : Type} (a b : ZSet K) : zSub (zAdd a b) a = b := by
  funext k; simp [zSub, zAdd]; omega

/-- `(ZSet K, zAdd, zZero, zNeg)` forms an abelian group. -/
theorem zset_abelian_group (K : Type) :
    (∀ a b c : ZSet K, zAdd (zAdd a b) c = zAdd a (zAdd b c)) ∧
    (∀ a b : ZSet K, zAdd a b = zAdd b a) ∧
    (∀ a : ZSet K, zAdd zZero a = a) ∧
    (∀ a : ZSet K, zAdd a zZero = a) ∧
    (∀ a : ZSet K, zAdd (zNeg a) a = zZero) ∧
    (∀ a : ZSet K, zAdd a (zNeg a) = zZero) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, zAdd_neg⟩
  · intro a b c; funext k; simp [zAdd]; omega
  · intro a b; funext k; simp [zAdd]; omega
  · intro a; funext k; simp [zAdd, zZero]
  · intro a; funext k; simp [zAdd, zZero]
  · intro a; funext k; simp [zAdd, zNeg, zZero]; omega

/-! ## 2. Discrete-Time Streams & Fundamental Theorem of DBSP -/

abbrev Stream (α : Type) : Type := Nat → α

def delay {α : Type} (z : α) (s : Stream α) : Stream α
  | 0 => z
  | t + 1 => s t

def diff {K : Type} (s : Stream (ZSet K)) : Stream (ZSet K) :=
  fun t => zSub (s t) (delay zZero s t)

def integ {K : Type} (s : Stream (ZSet K)) : Stream (ZSet K)
  | 0 => s 0
  | t + 1 => zAdd (integ s t) (s (t + 1))

/-- Fundamental Theorem of DBSP (Part 1): `I(D(s))[t] = s[t]`. -/
theorem integ_diff_inverse {K : Type} (s : Stream (ZSet K)) (t : Nat) :
    integ (diff s) t = s t := by
  induction t with
  | zero => change zSub (s 0) zZero = s 0; exact zSub_zero (s 0)
  | succ t ih =>
    change zAdd (integ (diff s) t) (zSub (s (t + 1)) (s t)) = s (t + 1)
    rw [ih]; exact zAdd_sub_cancel (s t) (s (t + 1))

/-- Fundamental Theorem of DBSP (Part 2): `D(I(s))[t] = s[t]`. -/
theorem diff_integ_inverse {K : Type} (s : Stream (ZSet K)) (t : Nat) :
    diff (integ s) t = s t := by
  cases t with
  | zero => change zSub (s 0) zZero = s 0; exact zSub_zero (s 0)
  | succ t =>
    change zSub (zAdd (integ s t) (s (t + 1))) (integ s t) = s (t + 1)
    exact zSub_add_cancel (integ s t) (s (t + 1))

/-! ## 3. Linear Query Operators & DBSP Incrementalization -/

structure IsLinear {K V : Type} (Q : ZSet K → ZSet V) : Prop where
  map_add : ∀ a b : ZSet K, Q (zAdd a b) = zAdd (Q a) (Q b)
  map_zero : Q zZero = zZero

theorem linear_preserves_neg {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (a : ZSet K) : Q (zNeg a) = zNeg (Q a) := by
  have hSum : zAdd (Q a) (Q (zNeg a)) = zZero := by
    rw [← hQ.map_add, zAdd_neg, hQ.map_zero]
  funext v
  have hv : Q a v + Q (zNeg a) v = 0 := congrFun hSum v
  change Q (zNeg a) v = -(Q a v); omega

theorem linear_preserves_sub {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (a b : ZSet K) : Q (zSub a b) = zSub (Q a) (Q b) := by
  rw [zSub_eq_add_neg, hQ.map_add, linear_preserves_neg hQ, ← zSub_eq_add_neg]

theorem linear_comp {K V W : Type} {Q₁ : ZSet K → ZSet V} {Q₂ : ZSet V → ZSet W}
    (h₁ : IsLinear Q₁) (h₂ : IsLinear Q₂) : IsLinear (fun a => Q₂ (Q₁ a)) where
  map_add a b := by rw [h₁.map_add, h₂.map_add]
  map_zero := by rw [h₁.map_zero, h₂.map_zero]

/-- DBSP Linear Incrementalization Theorem: `D(↑Q(s))[t] = Q(D(s)[t])`. -/
theorem linear_operator_incremental_equiv {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (s : Stream (ZSet K)) (t : Nat) :
    diff (fun τ => Q (s τ)) t = Q (diff s t) := by
  cases t with
  | zero => change zSub (Q (s 0)) zZero = Q (zSub (s 0) zZero); rw [zSub_zero, zSub_zero]
  | succ t =>
    change zSub (Q (s (t + 1))) (Q (s t)) = Q (zSub (s (t + 1)) (s t))
    rw [linear_preserves_sub hQ]

/-- End-to-end IVM correctness for linear views: `I(Q ∘ D(s))[t] = Q(s[t])`. -/
theorem linear_ivm_end_to_end {K V : Type} {Q : ZSet K → ZSet V}
    (hQ : IsLinear Q) (s : Stream (ZSet K)) (t : Nat) :
    integ (fun τ => Q (diff s τ)) t = Q (s t) := by
  have hStream : (fun τ => Q (diff s τ)) = diff (fun τ => Q (s τ)) := by
    funext τ; exact (linear_operator_incremental_equiv hQ s τ).symm
  rw [hStream]; exact integ_diff_inverse (fun τ => Q (s τ)) t

/-! ## 4. Concrete Linear Relational Operators -/

def zFilter {K : Type} (p : K → Bool) (a : ZSet K) : ZSet K :=
  fun k => if p k then a k else 0

theorem zFilter_isLinear {K : Type} (p : K → Bool) : IsLinear (zFilter p) where
  map_add a b := by funext k; simp only [zFilter, zAdd]; cases p k <;> simp
  map_zero := by funext k; simp only [zFilter, zZero]; cases p k <;> simp

def zMap {K V : Type} [DecidableEq V] : List K → (K → V) → ZSet K → ZSet V
  | [], _, _, _ => 0
  | k :: ks, f, a, v => (if f k = v then a k else 0) + zMap ks f a v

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

/-! ## 5. Stream Additivity, Bilinear Incremental Joins, & Non-Linearity Counterexample -/

def sAdd {K : Type} (s₁ s₂ : Stream (ZSet K)) : Stream (ZSet K) :=
  fun t => zAdd (s₁ t) (s₂ t)

theorem diff_preserves_add {K : Type} (s₁ s₂ : Stream (ZSet K)) (t : Nat) :
    diff (sAdd s₁ s₂) t = zAdd (diff s₁ t) (diff s₂ t) := by
  funext k
  cases t with
  | zero => simp [diff, delay, sAdd, zSub, zAdd, zZero]
  | succ t => simp [diff, delay, sAdd, zSub, zAdd]; omega

theorem integ_preserves_add {K : Type} (s₁ s₂ : Stream (ZSet K)) (t : Nat) :
    integ (sAdd s₁ s₂) t = zAdd (integ s₁ t) (integ s₂ t) := by
  induction t with
  | zero => rfl
  | succ t ih =>
    change zAdd (integ (sAdd s₁ s₂) t) (zAdd (s₁ (t + 1)) (s₂ (t + 1))) =
      zAdd (zAdd (integ s₁ t) (s₁ (t + 1))) (zAdd (integ s₂ t) (s₂ (t + 1)))
    rw [ih]; funext k; simp [zAdd]; omega

structure IsBilinear {K₁ K₂ V : Type} (B : ZSet K₁ → ZSet K₂ → ZSet V) : Prop where
  map_add_left : ∀ a₁ a₂ b, B (zAdd a₁ a₂) b = zAdd (B a₁ b) (B a₂ b)
  map_add_right : ∀ a b₁ b₂, B a (zAdd b₁ b₂) = zAdd (B a b₁) (B a b₂)
  map_zero_left : ∀ b, B zZero b = zZero
  map_zero_right : ∀ a, B a zZero = zZero

theorem bilinear_left_linear {K₁ K₂ V : Type} {B : ZSet K₁ → ZSet K₂ → ZSet V}
    (hB : IsBilinear B) (b : ZSet K₂) : IsLinear (fun a => B a b) where
  map_add a₁ a₂ := hB.map_add_left a₁ a₂ b
  map_zero := hB.map_zero_left b

theorem bilinear_right_linear {K₁ K₂ V : Type} {B : ZSet K₁ → ZSet K₂ → ZSet V}
    (hB : IsBilinear B) (a : ZSet K₁) : IsLinear (fun b => B a b) where
  map_add b₁ b₂ := hB.map_add_right a b₁ b₂
  map_zero := hB.map_zero_right a

/-- DBSP Bilinear Incrementalization (2-Term Form). -/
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
  rw [hLeft, hRight]; funext v; simp [zAdd, zSub]; omega

/-- DBSP Bilinear Incrementalization (3-Term Expanded Join Formula). -/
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
  rw [hs₂, hB.map_add_right]; funext v; simp [zAdd]; omega

def zJoin {K : Type} (a b : ZSet K) : ZSet K := fun k => a k * b k

theorem zJoin_isBilinear (K : Type) : IsBilinear (@zJoin K) where
  map_add_left a₁ a₂ b := by funext k; simp [zJoin, zAdd, Int.add_mul]
  map_add_right a b₁ b₂ := by funext k; simp [zJoin, zAdd, Int.mul_add]
  map_zero_left b := by funext k; simp [zJoin, zZero]
  map_zero_right a := by funext k; simp [zJoin, zZero]

/-- Single-step incremental join maintenance reproduces `B(s₁[t+1], s₂[t+1])`. -/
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

def zDistinct {K : Type} (a : ZSet K) : ZSet K :=
  fun k => if a k > 0 then 1 else 0

/-- Counterexample: `zDistinct` is NOT linear. -/
theorem zDistinct_not_linear : ¬ IsLinear (@zDistinct Nat) := by
  intro hLin
  let unit : ZSet Nat := fun _ => 1
  have hAdd : zDistinct (zAdd unit unit) 0 = zAdd (zDistinct unit) (zDistinct unit) 0 :=
    congrFun (hLin.map_add unit unit) 0
  have hLhs : zDistinct (zAdd unit unit) 0 = 1 := by decide
  have hRhs : zAdd (zDistinct unit) (zDistinct unit) 0 = 2 := by decide
  rw [hLhs, hRhs] at hAdd; omega

end Gift25.Dbsp
