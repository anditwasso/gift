-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(DeterminismAndNumerics)
/-!
# Gift22_NonlinearPolyConeIntervalCert.lean

Machine-checked Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib,
zero `sorry`, zero custom axioms) of Gift's **Nonlinear Arithmetic (`QF_NIA`)
Verification**:

1. **Fundamental Theorem of Interval Arithmetic (`IntervalCert`)**:
   - Closed integer intervals `Iv` with validity invariant `lo ≤ hi` and
     membership predicate `InIv`.
   - Exact interval arithmetic operations: `ivConst`, `ivAdd`, `ivSub`,
     `ivNeg`, `ivMul` (exact min/max over all 4 corner products), and
     decidable disjointness `ivDisjoint`.
   - Soundness theorems: `ivAdd_sound`, `ivSub_sound`, `ivNeg_sound`,
     `ivMul_sound`, `ivDisjoint_unsat`, and the full structural induction
     **Fundamental Theorem of Interval Arithmetic** (`ivEval_sound`) plus
     `IntervalCert` refutation soundness (`intervalCert_eq_unsat`).

2. **`PolyCone` Non-Negativity Certificate Soundness (Wall 2)**:
   - Nonlinear polynomial cone certificates (`List (Int × Int)` and structured
     `ConeBasis` terms covering squares `x * x ≥ 0`, products of non-negative
     linear forms, and non-negative constants).
   - Weighted cone evaluation `coneEval`.
   - Soundness theorems: `square_nonneg`, `mul_nonneg_int`, `polyCone_nonneg`,
     `coneBasis_nonneg`, and Wall 2 `PolyCone` refutation soundness
     (`polyCone_refute_lt_zero`).
-/

namespace Gift.NonlinearCert

/-! ## Section 1: Constructive Integer Multiplication Monotonicity Lemmas -/

/-- Product of two non-negative integers is non-negative. -/
theorem mul_nonneg_int {a b : Int} (ha : 0 ≤ a) (hb : 0 ≤ b) : 0 ≤ a * b :=
  Int.mul_nonneg ha hb

/-- Every integer square is non-negative: `∀ x : Int, 0 ≤ x * x`. -/
theorem square_nonneg (x : Int) : 0 ≤ x * x := by
  if hx : 0 ≤ x then
    exact Int.mul_nonneg hx hx
  else
    have hnx : 0 ≤ -x := by omega
    have h : 0 ≤ (-x) * (-x) := Int.mul_nonneg hnx hnx
    rw [Int.neg_mul, Int.mul_neg, Int.neg_neg] at h
    exact h

/-- Right-multiplication by a non-negative integer preserves `≤`. -/
theorem mul_le_mul_of_nonneg_right' {a b c : Int} (hab : a ≤ b) (hc : 0 ≤ c) :
    a * c ≤ b * c := by
  have hdiff : 0 ≤ b - a := by omega
  have hmul : 0 ≤ (b - a) * c := Int.mul_nonneg hdiff hc
  rw [Int.sub_mul] at hmul
  omega

/-- Right-multiplication by a non-positive integer reverses `≤`. -/
theorem mul_le_mul_of_nonpos_right' {a b c : Int} (hab : a ≤ b) (hc : c ≤ 0) :
    b * c ≤ a * c := by
  have hdiff : 0 ≤ b - a := by omega
  have hnc : 0 ≤ -c := by omega
  have hmul : 0 ≤ (b - a) * (-c) := Int.mul_nonneg hdiff hnc
  rw [Int.sub_mul, Int.mul_neg, Int.mul_neg] at hmul
  omega

/-- Left-multiplication by a non-negative integer preserves `≤`. -/
theorem mul_le_mul_of_nonneg_left' {a b c : Int} (hab : a ≤ b) (hc : 0 ≤ c) :
    c * a ≤ c * b := by
  rw [Int.mul_comm c a, Int.mul_comm c b]
  exact mul_le_mul_of_nonneg_right' hab hc

/-- Left-multiplication by a non-positive integer reverses `≤`. -/
theorem mul_le_mul_of_nonpos_left' {a b c : Int} (hab : a ≤ b) (hc : c ≤ 0) :
    c * b ≤ c * a := by
  rw [Int.mul_comm c b, Int.mul_comm c a]
  exact mul_le_mul_of_nonpos_right' hab hc

/-- Bounding `x * y` by the two endpoints of `x` for any fixed `y`. -/
theorem mul_between_left {lo hi x y : Int} (hlo : lo ≤ x) (hhi : x ≤ hi) :
    min (lo * y) (hi * y) ≤ x * y ∧ x * y ≤ max (lo * y) (hi * y) := by
  if hy : 0 ≤ y then
    have h1 : lo * y ≤ x * y := mul_le_mul_of_nonneg_right' hlo hy
    have h2 : x * y ≤ hi * y := mul_le_mul_of_nonneg_right' hhi hy
    omega
  else
    have hy' : y ≤ 0 := by omega
    have h1 : hi * y ≤ x * y := mul_le_mul_of_nonpos_right' hhi hy'
    have h2 : x * y ≤ lo * y := mul_le_mul_of_nonpos_right' hlo hy'
    omega

/-- Bounding `u * y` by the two endpoints of `y` for any fixed `u`. -/
theorem mul_between_right {u lo hi y : Int} (hlo : lo ≤ y) (hhi : y ≤ hi) :
    min (u * lo) (u * hi) ≤ u * y ∧ u * y ≤ max (u * lo) (u * hi) := by
  if hu : 0 ≤ u then
    have h1 : u * lo ≤ u * y := mul_le_mul_of_nonneg_left' hlo hu
    have h2 : u * y ≤ u * hi := mul_le_mul_of_nonneg_left' hhi hu
    omega
  else
    have hu' : u ≤ 0 := by omega
    have h1 : u * hi ≤ u * y := mul_le_mul_of_nonpos_left' hhi hu'
    have h2 : u * y ≤ u * lo := mul_le_mul_of_nonpos_left' hlo hu'
    omega

/-! ## Section 2: Closed Integer Intervals (`Iv`) & Exact Operations -/

/-- Closed non-empty integer interval `[lo, hi]`. -/
structure Iv where
  lo : Int
  hi : Int
  valid : lo ≤ hi
deriving Repr

/-- Interval membership: `x ∈ [I.lo, I.hi]`. -/
def InIv (x : Int) (I : Iv) : Prop :=
  I.lo ≤ x ∧ x ≤ I.hi

/-- Exact minimum of 4 integers. -/
def min4 (a b c d : Int) : Int :=
  min (min a b) (min c d)

/-- Exact maximum of 4 integers. -/
def max4 (a b c d : Int) : Int :=
  max (max a b) (max c d)

/-- Singleton interval `[c, c]`. -/
def ivConst (c : Int) : Iv :=
  ⟨c, c, Int.le_refl c⟩

/-- Interval addition: `[a, b] + [c, d] = [a + c, b + d]`. -/
def ivAdd (I₁ I₂ : Iv) : Iv :=
  ⟨I₁.lo + I₂.lo, I₁.hi + I₂.hi, by have := I₁.valid; have := I₂.valid; omega⟩

/-- Interval negation: `-[a, b] = [-b, -a]`. -/
def ivNeg (I : Iv) : Iv :=
  ⟨-I.hi, -I.lo, by have := I.valid; omega⟩

/-- Interval subtraction: `[a, b] - [c, d] = [a - d, b - c]`. -/
def ivSub (I₁ I₂ : Iv) : Iv :=
  ⟨I₁.lo - I₂.hi, I₁.hi - I₂.lo, by have := I₁.valid; have := I₂.valid; omega⟩

/-- Exact nonlinear interval multiplication over all 4 corner products:
    `lo₁*lo₂`, `lo₁*hi₂`, `hi₁*lo₂`, `hi₁*hi₂`. -/
def ivMul (I₁ I₂ : Iv) : Iv :=
  let p₁ := I₁.lo * I₂.lo
  let p₂ := I₁.lo * I₂.hi
  let p₃ := I₁.hi * I₂.lo
  let p₄ := I₁.hi * I₂.hi
  ⟨min4 p₁ p₂ p₃ p₄, max4 p₁ p₂ p₃ p₄, by
    dsimp only [min4, max4]
    omega⟩

/-- Decidable interval disjointness check: `I₁ ∩ I₂ = ∅`. -/
def ivDisjoint (I₁ I₂ : Iv) : Bool :=
  decide (I₁.hi < I₂.lo) || decide (I₂.hi < I₁.lo)

/-! ## Section 3: Interval Arithmetic Soundness Theorems -/

/-- Soundness of singleton constant interval. -/
theorem ivConst_sound (c : Int) : InIv c (ivConst c) := by
  exact ⟨Int.le_refl c, Int.le_refl c⟩

/-- Soundness of interval addition. -/
theorem ivAdd_sound {x y : Int} {I₁ I₂ : Iv}
    (hx : InIv x I₁) (hy : InIv y I₂) :
    InIv (x + y) (ivAdd I₁ I₂) := by
  rcases hx with ⟨hxlo, hxhi⟩
  rcases hy with ⟨hylo, hyhi⟩
  exact ⟨by dsimp [ivAdd]; omega, by dsimp [ivAdd]; omega⟩

/-- Soundness of interval negation. -/
theorem ivNeg_sound {x : Int} {I : Iv} (hx : InIv x I) :
    InIv (-x) (ivNeg I) := by
  rcases hx with ⟨hxlo, hxhi⟩
  exact ⟨by dsimp [ivNeg]; omega, by dsimp [ivNeg]; omega⟩

/-- Soundness of interval subtraction. -/
theorem ivSub_sound {x y : Int} {I₁ I₂ : Iv}
    (hx : InIv x I₁) (hy : InIv y I₂) :
    InIv (x - y) (ivSub I₁ I₂) := by
  rcases hx with ⟨hxlo, hxhi⟩
  rcases hy with ⟨hylo, hyhi⟩
  exact ⟨by dsimp [ivSub]; omega, by dsimp [ivSub]; omega⟩

/-- **Fundamental Nonlinear Interval Multiplication Theorem**:
    If `x ∈ I₁` and `y ∈ I₂`, then `x * y ∈ ivMul I₁ I₂`. -/
theorem ivMul_sound {x y : Int} {I₁ I₂ : Iv}
    (hx : InIv x I₁) (hy : InIv y I₂) :
    InIv (x * y) (ivMul I₁ I₂) := by
  rcases hx with ⟨hxlo, hxhi⟩
  rcases hy with ⟨hylo, hyhi⟩
  have hxy := mul_between_left (y := y) hxlo hxhi
  have hlo := mul_between_right (u := I₁.lo) hylo hyhi
  have hhi := mul_between_right (u := I₁.hi) hylo hyhi
  constructor
  · dsimp only [ivMul, min4]
    omega
  · dsimp only [ivMul, max4]
    omega

/-- Soundness of interval disjointness: if `ivDisjoint I₁ I₂ = true`,
    then no integer belongs to both `I₁` and `I₂`. -/
theorem ivDisjoint_unsat {I₁ I₂ : Iv} (h : ivDisjoint I₁ I₂ = true) :
    ¬ ∃ x : Int, InIv x I₁ ∧ InIv x I₂ := by
  intro ⟨x, ⟨h1lo, h1hi⟩, ⟨h2lo, h2hi⟩⟩
  unfold ivDisjoint at h
  cases h1 : decide (I₁.hi < I₂.lo)
  · simp [h1] at h
    omega
  · have hlt : I₁.hi < I₂.lo := of_decide_eq_true h1
    omega

/-! ## Section 4: Fundamental Theorem of Interval Arithmetic (`IntervalCert`) -/

/-- Nonlinear integer arithmetic expression AST (`QF_NIA` term language). -/
inductive ArithExpr where
  | const (c : Int)
  | var   (id : Nat)
  | add   (e₁ e₂ : ArithExpr)
  | sub   (e₁ e₂ : ArithExpr)
  | neg   (e : ArithExpr)
  | mul   (e₁ e₂ : ArithExpr)
deriving Repr

/-- Exact integer semantics of `ArithExpr` under valuation `ρ`. -/
def evalExpr (ρ : Nat → Int) : ArithExpr → Int
  | .const c   => c
  | .var id    => ρ id
  | .add e₁ e₂ => evalExpr ρ e₁ + evalExpr ρ e₂
  | .sub e₁ e₂ => evalExpr ρ e₁ - evalExpr ρ e₂
  | .neg e     => -(evalExpr ρ e)
  | .mul e₁ e₂ => evalExpr ρ e₁ * evalExpr ρ e₂

/-- Abstract interval semantics of `ArithExpr` under interval environment `Γ`. -/
def ivEval (Γ : Nat → Iv) : ArithExpr → Iv
  | .const c   => ivConst c
  | .var id    => Γ id
  | .add e₁ e₂ => ivAdd (ivEval Γ e₁) (ivEval Γ e₂)
  | .sub e₁ e₂ => ivSub (ivEval Γ e₁) (ivEval Γ e₂)
  | .neg e     => ivNeg (ivEval Γ e)
  | .mul e₁ e₂ => ivMul (ivEval Γ e₁) (ivEval Γ e₂)

/-- **Fundamental Theorem of Interval Arithmetic (FTIA)**:
    For every valuation `ρ` satisfying interval bounds `Γ`, every nonlinear
    expression `e` evaluates inside its interval enclosure `ivEval Γ e`. -/
theorem ivEval_sound (ρ : Nat → Int) (Γ : Nat → Iv)
    (henv : ∀ v : Nat, InIv (ρ v) (Γ v)) :
    ∀ e : ArithExpr, InIv (evalExpr ρ e) (ivEval Γ e)
  | .const c   => ivConst_sound c
  | .var id    => henv id
  | .add e₁ e₂ => ivAdd_sound (ivEval_sound ρ Γ henv e₁) (ivEval_sound ρ Γ henv e₂)
  | .sub e₁ e₂ => ivSub_sound (ivEval_sound ρ Γ henv e₁) (ivEval_sound ρ Γ henv e₂)
  | .neg e     => ivNeg_sound (ivEval_sound ρ Γ henv e)
  | .mul e₁ e₂ => ivMul_sound (ivEval_sound ρ Γ henv e₁) (ivEval_sound ρ Γ henv e₂)

/-- **`IntervalCert` Equality Refutation Soundness**:
    If `ivEval Γ e₁` and `ivEval Γ e₂` are disjoint, then `e₁ = e₂` has no
    solution within the box `Γ`. -/
theorem intervalCert_eq_unsat (Γ : Nat → Iv) (e₁ e₂ : ArithExpr)
    (hdisj : ivDisjoint (ivEval Γ e₁) (ivEval Γ e₂) = true) :
    ¬ ∃ ρ : Nat → Int, (∀ v, InIv (ρ v) (Γ v)) ∧ evalExpr ρ e₁ = evalExpr ρ e₂ := by
  intro ⟨ρ, henv, heq⟩
  have h1 : InIv (evalExpr ρ e₁) (ivEval Γ e₁) := ivEval_sound ρ Γ henv e₁
  have h2 : InIv (evalExpr ρ e₂) (ivEval Γ e₂) := ivEval_sound ρ Γ henv e₂
  rw [← heq] at h2
  exact ivDisjoint_unsat hdisj ⟨evalExpr ρ e₁, h1, h2⟩

/-! ## Section 5: `PolyCone` Non-Negativity Certificate Soundness (Wall 2) -/

/-- Weighted sum of a `PolyCone` certificate: `∑ (coeff_i * term_i)`. -/
def coneEval : List (Int × Int) → Int
  | [] => 0
  | (c, t) :: rest => c * t + coneEval rest

/-- Pointwise non-negativity invariant for a `PolyCone` certificate list:
    every coefficient `c ≥ 0` and every basis term `t ≥ 0`. -/
def ConeValid : List (Int × Int) → Prop
  | [] => True
  | (c, t) :: rest => (0 ≤ c ∧ 0 ≤ t) ∧ ConeValid rest

/-- Equivalence between `ConeValid` and universal quantification over list
    elements. -/
theorem coneValid_of_forall {terms : List (Int × Int)}
    (h : ∀ p ∈ terms, 0 ≤ p.1 ∧ 0 ≤ p.2) : ConeValid terms := by
  induction terms with
  | nil => trivial
  | cons hd tl ih =>
    rcases hd with ⟨c, t⟩
    refine ⟨h (c, t) (List.mem_cons_self ..), ?_⟩
    exact ih (fun p hp => h p (List.mem_cons_of_mem _ hp))

/-- **`PolyCone` Non-Negativity Certificate Soundness (Wall 2)**:
    If every `(coeff, term)` pair in a `PolyCone` certificate satisfies
    `coeff ≥ 0` and `term ≥ 0`, then `coneEval terms ≥ 0`. -/
theorem polyCone_nonneg (terms : List (Int × Int))
    (h : ∀ p ∈ terms, 0 ≤ p.1 ∧ 0 ≤ p.2) :
    0 ≤ coneEval terms := by
  induction terms with
  | nil =>
    exact Int.le_refl 0
  | cons hd tl ih =>
    rcases hd with ⟨c, t⟩
    have hhd : 0 ≤ c ∧ 0 ≤ t := h (c, t) (List.mem_cons_self ..)
    have hprod : 0 ≤ c * t := Int.mul_nonneg hhd.1 hhd.2
    have htl : 0 ≤ coneEval tl := ih (fun p hp => h p (List.mem_cons_of_mem _ hp))
    dsimp only [coneEval]
    omega

/-- Structured Wall 2 `PolyCone` basis generators:
    - `constNonneg c`: non-negative constant `c ≥ 0`
    - `square e`: sum-of-squares generator `e * e ≥ 0`
    - `linNonneg e`: assumed non-negative linear/polynomial form `e ≥ 0`
    - `prod b₁ b₂`: product of two non-negative basis generators `b₁ * b₂ ≥ 0` -/
inductive ConeBasis where
  | constNonneg (c : Int) (hc : 0 ≤ c)
  | square      (e : ArithExpr)
  | linNonneg   (e : ArithExpr)
  | prod        (b₁ b₂ : ConeBasis)

/-- Evaluates a `ConeBasis` generator under valuation `ρ`. -/
def evalBasis (ρ : Nat → Int) : ConeBasis → Int
  | .constNonneg c _ => c
  | .square e        => evalExpr ρ e * evalExpr ρ e
  | .linNonneg e     => evalExpr ρ e
  | .prod b₁ b₂      => evalBasis ρ b₁ * evalBasis ρ b₂

/-- Hypothesis that all assumed `linNonneg` forms hold under valuation `ρ`. -/
def BasisAssumptions (ρ : Nat → Int) : ConeBasis → Prop
  | .constNonneg _ _ => True
  | .square _        => True
  | .linNonneg e     => 0 ≤ evalExpr ρ e
  | .prod b₁ b₂      => BasisAssumptions ρ b₁ ∧ BasisAssumptions ρ b₂

/-- Every valid `ConeBasis` generator evaluates to a non-negative integer. -/
theorem coneBasis_nonneg (ρ : Nat → Int) :
    ∀ (b : ConeBasis), BasisAssumptions ρ b → 0 ≤ evalBasis ρ b
  | .constNonneg _ hc, _         => hc
  | .square e,         _         => square_nonneg (evalExpr ρ e)
  | .linNonneg _,      he        => he
  | .prod b₁ b₂,       ⟨h₁, h₂⟩  =>
      Int.mul_nonneg (coneBasis_nonneg ρ b₁ h₁) (coneBasis_nonneg ρ b₂ h₂)

/-- Structured `PolyCone` certificate: list of `(coeff, basis)` pairs with
    non-negative integer coefficients. -/
structure PolyConeCert where
  entries : List (Int × ConeBasis)
  coeffs_nonneg : ∀ p ∈ entries, 0 ≤ p.1

/-- Materializes a structured `PolyConeCert` into `(coeff, term)` pairs under `ρ`. -/
def materializeCone (ρ : Nat → Int) (cert : PolyConeCert) : List (Int × Int) :=
  cert.entries.map (fun p => (p.1, evalBasis ρ p.2))

/-- Soundness of structured `PolyConeCert` (combining squares and products of
    non-negative linear forms). -/
theorem polyConeCert_nonneg (ρ : Nat → Int) (cert : PolyConeCert)
    (hassum : ∀ p ∈ cert.entries, BasisAssumptions ρ p.2) :
    0 ≤ coneEval (materializeCone ρ cert) := by
  apply polyCone_nonneg
  intro q hq
  unfold materializeCone at hq
  rcases List.mem_map.mp hq with ⟨p, hp, rfl⟩
  exact ⟨cert.coeffs_nonneg p hp, coneBasis_nonneg ρ p.2 (hassum p hp)⟩

/-- **Wall 2 `PolyCone` Refutation Soundness (Positivstellensatz Core)**:
    If a valid `PolyCone` certificate evaluates to a strictly negative value
    (e.g., witnessing `coneEval = -k < 0` from contradictory constraints),
    then `False` follows immediately. -/
theorem polyCone_refute_lt_zero (terms : List (Int × Int))
    (hvalid : ∀ p ∈ terms, 0 ≤ p.1 ∧ 0 ≤ p.2)
    (hlt : coneEval terms < 0) : False := by
  have hge : 0 ≤ coneEval terms := polyCone_nonneg terms hvalid
  omega

end Gift.NonlinearCert

/-! ## Section 6: Axiom Audit (`#print axioms`) -/

#print axioms Gift.NonlinearCert.ivAdd_sound
#print axioms Gift.NonlinearCert.ivSub_sound
#print axioms Gift.NonlinearCert.ivNeg_sound
#print axioms Gift.NonlinearCert.ivMul_sound
#print axioms Gift.NonlinearCert.ivDisjoint_unsat
#print axioms Gift.NonlinearCert.ivEval_sound
#print axioms Gift.NonlinearCert.intervalCert_eq_unsat
#print axioms Gift.NonlinearCert.square_nonneg
#print axioms Gift.NonlinearCert.polyCone_nonneg
#print axioms Gift.NonlinearCert.coneBasis_nonneg
#print axioms Gift.NonlinearCert.polyConeCert_nonneg
#print axioms Gift.NonlinearCert.polyCone_refute_lt_zero
