-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M2) @discipline(TypeTheoryAndPL) @axis(GrammarAndTooling)
/-!
# Gift 16: Global Usability, Ergonomics Laws & Target-Language Pitfall Eliminations

Self-contained Lean 4.36.0 mechanization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom `axiom`, zero `admit`) proving that Gift's language-design laws eliminate
five major historical pitfall classes across C, C++, Rust, Go, TypeScript/JavaScript,
Java, and Python:

1. **Zero Function Coloring** (eliminates JS/Rust/Python `async`/`sync` red-blue split):
   Effect-polymorphic composition `composePoly` and `pure_universal_lift`.
2. **Checked-Propagation Arithmetic** (`+?`, `-?`, `*?`, `/?`) (eliminates C/C++ signed
   overflow UB, silent two's-complement wraparound, and division-by-zero / `INT64_MIN / -1` panics):
   Exact mathematical fidelity for `checkedAdd`, `checkedSub`, `checkedMul`, `checkedDiv`.
3. **Null-Free Option/Result & Exhaustive Pattern Matching** (eliminates Java/Go/C null
   pointer dereferences and missing match-arm bugs):
   `Exhaustive` predicate over finite ADT tag sets and **Total Match Guarantee**.
4. **Zero-Ceremony Error Sum Lifting (`| ..SubErr`)** (eliminates Go `if err != nil` and
   Rust manual `From` boilerplate):
   `liftErr` with **Lossless Injective Error Lifting** and functorial composition.
5. **No Implicit Coercion / Structural Equality Symmetry** (eliminates JS `==`
   non-transitivity and Python truthiness pitfalls):
   Strict reflexive/symmetric/transitive typed structural equality `eqv` and `dynEqv`.
-/

namespace Gift16

/-! ============================================================================
    SECTION 1: Zero Function Coloring (Effect-Polymorphic Composition)
    Eliminates JS/Rust/Python `async`/`sync` Red-Blue Split
============================================================================ -/

section ZeroFunctionColoring

/-- Effect capability tag (e.g., `Async`, `IO`, `Net`, `Clock`). -/
abbrev EffTag := Nat

/-- An effect row is a finite list of effect capabilities permitted in a context. -/
abbrev EffRow := List EffTag

/-- Row inclusion: every effect in `E₁` is permitted in `E₂`. -/
def SubRow (E₁ E₂ : EffRow) : Prop :=
  ∀ e : EffTag, e ∈ E₁ → e ∈ E₂

theorem SubRow.refl (E : EffRow) : SubRow E E :=
  fun _ h => h

theorem SubRow.trans {E₁ E₂ E₃ : EffRow} (h₁ : SubRow E₁ E₂) (h₂ : SubRow E₂ E₃) :
    SubRow E₁ E₃ :=
  fun e he => h₂ e (h₁ e he)

/-- The empty effect row `[]` (pure functions) is a sub-row of ANY effect/async context `E`. -/
theorem SubRow.nil_sub (E : EffRow) : SubRow [] E :=
  fun _ h => nomatch h

/-- Free effectful / async / CPS computation tree indexed by its permitted effect row `E`. -/
inductive Comp (E : EffRow) (α : Type) : Type where
  | pure : α → Comp E α
  | perform : (e : EffTag) → (h : e ∈ E) → (req : Nat) → (k : Nat → Comp E α) → Comp E α

/-- Sequential CPS bind within an effect row `E`. -/
def Comp.bind {E : EffRow} {α β : Type} : Comp E α → (α → Comp E β) → Comp E β
  | .pure a, f => f a
  | .perform e h req k, f => .perform e h req (fun resp => Comp.bind (k resp) f)

/-- Functorial map over a computation. -/
def Comp.map {E : EffRow} {α β : Type} (f : α → β) (c : Comp E α) : Comp E β :=
  Comp.bind c (fun a => .pure (f a))

/-- Zero-duplication row lifting: any computation in `E₁` embeds into any wider row `E₂`. -/
def Comp.liftRow {E₁ E₂ : EffRow} {α : Type} (h : SubRow E₁ E₂) : Comp E₁ α → Comp E₂ α
  | .pure a => .pure a
  | .perform e he req k => .perform e (h e he) req (fun resp => Comp.liftRow h (k resp))

/-- A Gift function from `α` to `β` operating in effect row `E`. -/
abbrev GiftFn (E : EffRow) (α β : Type) := α → Comp E β

/-- Lift a pure Gift function (`Eff = []`) into `GiftFn [] α β`. -/
def toPureFn {α β : Type} (f : α → β) : GiftFn [] α β :=
  fun x => .pure (f x)

/-- Lift any Gift function along a row inclusion `SubRow E₁ E₂`. -/
def liftFn {E₁ E₂ : EffRow} {α β : Type} (h : SubRow E₁ E₂) (f : GiftFn E₁ α β) :
    GiftFn E₂ α β :=
  fun x => Comp.liftRow h (f x)

/-- Effect-polymorphic composition: composes `f : α →[E₁] β` and `g : β →[E₂] γ`
    into any ambient context `E` containing both `E₁` and `E₂`. -/
def composePoly {E₁ E₂ E : EffRow} {α β γ : Type}
    (h₁ : SubRow E₁ E) (h₂ : SubRow E₂ E)
    (f : GiftFn E₁ α β) (g : GiftFn E₂ β γ) : GiftFn E α γ :=
  fun x => Comp.bind (Comp.liftRow h₁ (f x)) (fun y => Comp.liftRow h₂ (g y))

/-- Operational handler / scheduler interpreting every performed effect/async op. -/
def runWith {E : EffRow} {α : Type} (env : EffTag → Nat → Nat) : Comp E α → α
  | .pure a => a
  | .perform e _ req k => runWith env (k (env e req))

theorem Comp.bind_pure_left {E : EffRow} {α β : Type} (a : α) (f : α → Comp E β) :
    Comp.bind (.pure a) f = f a := rfl

theorem Comp.bind_pure_right {E : EffRow} {α : Type} (c : Comp E α) :
    Comp.bind c Comp.pure = c := by
  induction c with
  | pure a => rfl
  | perform e h req k ih =>
    simp only [Comp.bind]
    congr 1
    funext resp
    exact ih resp

theorem Comp.bind_assoc {E : EffRow} {α β γ : Type}
    (c : Comp E α) (f : α → Comp E β) (g : β → Comp E γ) :
    Comp.bind (Comp.bind c f) g = Comp.bind c (fun x => Comp.bind (f x) g) := by
  induction c with
  | pure a => rfl
  | perform e h req k ih =>
    simp only [Comp.bind]
    congr 1
    funext resp
    exact ih resp

theorem Comp.liftRow_id {E : EffRow} {α : Type} (c : Comp E α) :
    Comp.liftRow (SubRow.refl E) c = c := by
  induction c with
  | pure a => rfl
  | perform e h req k ih =>
    simp only [Comp.liftRow]
    congr 1
    funext resp
    exact ih resp

theorem Comp.liftRow_comp {E₁ E₂ E₃ : EffRow} {α : Type}
    (h₁ : SubRow E₁ E₂) (h₂ : SubRow E₂ E₃) (c : Comp E₁ α) :
    Comp.liftRow h₂ (Comp.liftRow h₁ c) = Comp.liftRow (SubRow.trans h₁ h₂) c := by
  induction c with
  | pure a => rfl
  | perform e h req k ih =>
    simp only [Comp.liftRow]
    congr 1
    funext resp
    exact ih resp

theorem Comp.liftRow_bind {E₁ E₂ : EffRow} {α β : Type}
    (h : SubRow E₁ E₂) (c : Comp E₁ α) (f : α → Comp E₁ β) :
    Comp.liftRow h (Comp.bind c f) = Comp.bind (Comp.liftRow h c) (fun x => Comp.liftRow h (f x)) := by
  induction c with
  | pure a => rfl
  | perform e he req k ih =>
    simp only [Comp.bind, Comp.liftRow]
    congr 1
    funext resp
    exact ih resp

/-- Lifting a computation into any wider effect/async row preserves its exact return value. -/
theorem liftRow_preserves_runWith {E₁ E₂ : EffRow} {α : Type}
    (env : EffTag → Nat → Nat) (h : SubRow E₁ E₂) (c : Comp E₁ α) :
    runWith env (Comp.liftRow h c) = runWith env c := by
  induction c with
  | pure a => rfl
  | perform e he req k ih =>
    simp only [Comp.liftRow, runWith]
    exact ih (env e req)

/-- **Zero Function Coloring — Universal Pure Lift (`pure_universal_lift`)**:
    Any pure function (`Eff = []`) lifts directly into ANY effectful/async/CPS context `E`
    with zero code duplication, producing `Comp.pure (f x)` and yielding the exact same
    return value `f x` under every possible effect/async handler `env`. -/
theorem pure_universal_lift {α β : Type} (f : α → β) (E : EffRow) (x : α)
    (env : EffTag → Nat → Nat) :
    liftFn (SubRow.nil_sub E) (toPureFn f) x = Comp.pure (f x) ∧
    runWith env (liftFn (SubRow.nil_sub E) (toPureFn f) x) = f x := by
  constructor <;> rfl

/-- Composing a pure function on the left with an arbitrary effectful/async function `g`
    via `composePoly` incurs zero coloring overhead and yields identical results. -/
theorem composePoly_pure_left {E : EffRow} {α β γ : Type}
    (f : α → β) (g : GiftFn E β γ) (x : α) (env : EffTag → Nat → Nat) :
    composePoly (SubRow.nil_sub E) (SubRow.refl E) (toPureFn f) g x = g (f x) ∧
    runWith env (composePoly (SubRow.nil_sub E) (SubRow.refl E) (toPureFn f) g x) =
      runWith env (g (f x)) := by
  have hEq : composePoly (SubRow.nil_sub E) (SubRow.refl E) (toPureFn f) g x = g (f x) := by
    simp only [composePoly, toPureFn, Comp.liftRow, Comp.bind]
    exact Comp.liftRow_id (g (f x))
  exact ⟨hEq, by rw [hEq]⟩

/-- Composing an arbitrary effectful/async function `f` on the left with a pure function `g`
    via `composePoly` yields `g (runWith env (f x))` under every handler `env`. -/
theorem runWith_bind {E : EffRow} {α β : Type}
    (env : EffTag → Nat → Nat) (c : Comp E α) (g : α → Comp E β) :
    runWith env (Comp.bind c g) = runWith env (g (runWith env c)) := by
  induction c with
  | pure a => rfl
  | perform e h req k ih =>
    simp only [Comp.bind, runWith]
    exact ih (env e req)

theorem composePoly_pure_right {E : EffRow} {α β γ : Type}
    (f : GiftFn E α β) (g : β → γ) (x : α) (env : EffTag → Nat → Nat) :
    runWith env (composePoly (SubRow.refl E) (SubRow.nil_sub E) f (toPureFn g) x) =
      g (runWith env (f x)) := by
  simp only [composePoly, toPureFn, Comp.liftRow]
  rw [runWith_bind, liftRow_preserves_runWith]
  rfl

/-- Associativity of effect-polymorphic composition across nested effect rows. -/
theorem composePoly_assoc {E₁ E₂ E₃ E₁₂ E₂₃ E : EffRow} {α β γ δ : Type}
    (h₁ : SubRow E₁ E₁₂) (h₂ : SubRow E₂ E₁₂) (h₁₂ : SubRow E₁₂ E)
    (h₂' : SubRow E₂ E₂₃) (h₃ : SubRow E₃ E₂₃) (h₂₃ : SubRow E₂₃ E)
    (h₁E : SubRow E₁ E) (h₃E : SubRow E₃ E)
    (f : GiftFn E₁ α β) (g : GiftFn E₂ β γ) (k : GiftFn E₃ γ δ) (x : α) :
    composePoly h₁₂ h₃E (composePoly h₁ h₂ f g) k x =
    composePoly h₁E h₂₃ f (composePoly h₂' h₃ g k) x := by
  simp only [composePoly]
  rw [Comp.liftRow_bind, Comp.bind_assoc]
  rw [Comp.liftRow_comp]
  have hSub1 : SubRow.trans h₁ h₁₂ = h₁E := funext (fun _ => funext (fun _ => rfl))
  rw [hSub1]
  congr 1
  funext y
  rw [Comp.liftRow_comp, Comp.liftRow_bind, Comp.liftRow_comp]
  have hSub2 : SubRow.trans h₂ h₁₂ = SubRow.trans h₂' h₂₃ :=
    funext (fun _ => funext (fun _ => rfl))
  rw [hSub2]
  congr 1
  funext z
  rw [Comp.liftRow_comp]

end ZeroFunctionColoring


/-! ============================================================================
    SECTION 2: Checked-Propagation Arithmetic (`+?`, `-?`, `*?`, `/?`)
    Eliminates C/C++ Signed Overflow UB & Silent Wraparound / Div-by-Zero Panic
============================================================================ -/

section CheckedPropagationArithmetic

/-- Exact 64-bit signed integer lower bound: `-2^63`. -/
def minI64 : Int := -(2 ^ 63 : Int)

/-- Exact 64-bit signed integer upper bound: `2^63 - 1`. -/
def maxI64 : Int := (2 ^ 63 : Int) - 1

/-- Mathematical representability predicate for 64-bit signed integers. -/
def inBoundsI64 (x : Int) : Prop :=
  minI64 ≤ x ∧ x ≤ maxI64

/-- Bounded 64-bit signed integer carrying its machine-checked range invariant. -/
structure I64 where
  val : Int
  ge_min : minI64 ≤ val
  le_max : val ≤ maxI64
  deriving DecidableEq

theorem I64.ext {a b : I64} (h : a.val = b.val) : a = b := by
  cases a; cases b; simp only at h; subst h; rfl

/-- Smart constructor returning `some` iff `x` is within `[minI64, maxI64]`. -/
def mkI64 (x : Int) : Option I64 :=
  if h : minI64 ≤ x ∧ x ≤ maxI64 then
    some ⟨x, h.1, h.2⟩
  else
    none

theorem mkI64_exact (x : Int) (c : I64) :
    mkI64 x = some c ↔ (minI64 ≤ x ∧ x ≤ maxI64 ∧ c.val = x) := by
  unfold mkI64
  split
  · rename_i h
    constructor
    · intro heq
      injection heq with hc
      subst hc
      exact ⟨h.1, h.2, rfl⟩
    · rintro ⟨_, _, hval⟩
      congr 1
      exact I64.ext hval.symm
  · rename_i h
    constructor
    · intro heq; cases heq
    · rintro ⟨hlo, hhi, _⟩
      exact absurd ⟨hlo, hhi⟩ h

theorem mkI64_none_iff (x : Int) :
    mkI64 x = none ↔ (x < minI64 ∨ maxI64 < x) := by
  unfold mkI64
  split
  · rename_i h
    constructor
    · intro heq; cases heq
    · intro hbad
      rcases hbad with hlt | hgt
      · omega
      · omega
  · rename_i h
    constructor
    · intro _
      by_cases h1 : minI64 ≤ x
      · right
        have h2 : ¬(x ≤ maxI64) := fun hle => h ⟨h1, hle⟩
        omega
      · left; omega
    · intro _; rfl

/-- Checked addition (`+?`): returns `none` on overflow/underflow, never wraps or causes UB. -/
def checkedAdd (a b : I64) : Option I64 :=
  mkI64 (a.val + b.val)

/-- Checked subtraction (`-?`): returns `none` on overflow/underflow. -/
def checkedSub (a b : I64) : Option I64 :=
  mkI64 (a.val - b.val)

/-- Checked multiplication (`*?`): returns `none` on overflow/underflow. -/
def checkedMul (a b : I64) : Option I64 :=
  mkI64 (a.val * b.val)

/-- Checked truncating division (`/?`): returns `none` on division by zero OR `minI64 / -1` overflow. -/
def checkedDiv (a b : I64) : Option I64 :=
  if b.val = 0 then none else mkI64 (Int.tdiv a.val b.val)

/-- Gift infix notations for checked-propagation arithmetic. -/
infixl:65 " +? " => checkedAdd
infixl:65 " -? " => checkedSub
infixl:70 " *? " => checkedMul
infixl:70 " /? " => checkedDiv

/-- **Exact Mathematical Fidelity for `checkedAdd` (`+?`)**. -/
theorem checkedAdd_exact (a b c : I64) :
    checkedAdd a b = some c ↔
      (minI64 ≤ a.val + b.val ∧ a.val + b.val ≤ maxI64 ∧ c.val = a.val + b.val) :=
  mkI64_exact (a.val + b.val) c

/-- **Exact Mathematical Fidelity for `checkedSub` (`-?`)**. -/
theorem checkedSub_exact (a b c : I64) :
    checkedSub a b = some c ↔
      (minI64 ≤ a.val - b.val ∧ a.val - b.val ≤ maxI64 ∧ c.val = a.val - b.val) :=
  mkI64_exact (a.val - b.val) c

/-- **Exact Mathematical Fidelity for `checkedMul` (`*?`)**. -/
theorem checkedMul_exact (a b c : I64) :
    checkedMul a b = some c ↔
      (minI64 ≤ a.val * b.val ∧ a.val * b.val ≤ maxI64 ∧ c.val = a.val * b.val) :=
  mkI64_exact (a.val * b.val) c

/-- **Exact Mathematical Fidelity for `checkedDiv` (`/?`)**. -/
theorem checkedDiv_exact (a b c : I64) :
    checkedDiv a b = some c ↔
      (b.val ≠ 0 ∧ minI64 ≤ Int.tdiv a.val b.val ∧
       Int.tdiv a.val b.val ≤ maxI64 ∧ c.val = Int.tdiv a.val b.val) := by
  unfold checkedDiv
  split
  · rename_i hzero
    constructor
    · intro h; cases h
    · rintro ⟨hne, _⟩; exact absurd hzero hne
  · rename_i hne
    rw [mkI64_exact]
    constructor
    · rintro ⟨h1, h2, h3⟩; exact ⟨hne, h1, h2, h3⟩
    · rintro ⟨_, h1, h2, h3⟩; exact ⟨h1, h2, h3⟩

/-- Zero silent wraparound: out-of-range addition ALWAYS returns `none`. -/
theorem checkedAdd_overflow_none (a b : I64)
    (h : a.val + b.val < minI64 ∨ maxI64 < a.val + b.val) :
    checkedAdd a b = none :=
  (mkI64_none_iff (a.val + b.val)).mpr h

/-- Zero silent wraparound: out-of-range subtraction ALWAYS returns `none`. -/
theorem checkedSub_overflow_none (a b : I64)
    (h : a.val - b.val < minI64 ∨ maxI64 < a.val - b.val) :
    checkedSub a b = none :=
  (mkI64_none_iff (a.val - b.val)).mpr h

/-- Zero silent wraparound: out-of-range multiplication ALWAYS returns `none`. -/
theorem checkedMul_overflow_none (a b : I64)
    (h : a.val * b.val < minI64 ∨ maxI64 < a.val * b.val) :
    checkedMul a b = none :=
  (mkI64_none_iff (a.val * b.val)).mpr h

/-- Zero division-by-zero panic: dividing by zero ALWAYS returns `none`. -/
theorem checkedDiv_zero_none (a b : I64) (h : b.val = 0) :
    checkedDiv a b = none := by
  unfold checkedDiv
  simp [h]

/-- Canonical boundary values `minI64Val`, `maxI64Val`, `negOneI64`, `oneI64`. -/
def minI64Val : I64 := ⟨minI64, by omega, by decide⟩
def maxI64Val : I64 := ⟨maxI64, by decide, by omega⟩
def negOneI64 : I64 := ⟨-1, by decide, by decide⟩
def oneI64 : I64 := ⟨1, by decide, by decide⟩

/-- Eliminates C/C++/Rust `INT64_MIN / -1` SIGFPE / panic: cleanly returns `none`. -/
theorem checkedDiv_minI64_neg_one_none :
    checkedDiv minI64Val negOneI64 = none := by
  decide

/-- Eliminates C/C++ `INT64_MAX + 1` signed overflow UB: cleanly returns `none`. -/
theorem checkedAdd_maxI64_one_none :
    checkedAdd maxI64Val oneI64 = none := by
  decide

end CheckedPropagationArithmetic


/-! ============================================================================
    SECTION 3: Null-Free Option/Result & Exhaustive Pattern Matching
    Eliminates Java/Go/C Null Pointer & Missing-Arm Bugs
============================================================================ -/

section NullFreeExhaustiveMatch

/-- A value of a closed ADT with finite constructor tag set `tags` and per-tag payload `Payload`. -/
structure AdtVal (tags : List Nat) (Payload : Nat → Type) where
  tag : Nat
  valid : tag ∈ tags
  payload : Payload tag

/-- A single match arm handling constructor tag `arm.1` with continuation `arm.2`. -/
abbrev MatchArm (Payload : Nat → Type) (R : Type) :=
  Σ t : Nat, (Payload t → R)

/-- Closed ADT exhaustiveness predicate: every declared constructor tag in `tags`
    is covered by at least one arm in `arms`. -/
def Exhaustive {Payload : Nat → Type} {R : Type}
    (tags : List Nat) (arms : List (MatchArm Payload R)) : Prop :=
  ∀ t : Nat, t ∈ tags → ∃ arm ∈ arms, arm.1 = t

/-- Operational match dispatch over a list of match arms. -/
def evalMatch {tags : List Nat} {Payload : Nat → Type} {R : Type}
    (arms : List (MatchArm Payload R)) (v : AdtVal tags Payload) : Option R :=
  match arms with
  | [] => none
  | ⟨t, handler⟩ :: rest =>
    if h : t = v.tag then
      some (handler (h ▸ v.payload))
    else
      evalMatch rest v

private theorem evalMatch_some_of_mem {tags : List Nat} {Payload : Nat → Type} {R : Type}
    (arms : List (MatchArm Payload R)) (v : AdtVal tags Payload)
    (hmem : ∃ arm ∈ arms, arm.1 = v.tag) :
    ∃ r : R, evalMatch arms v = some r := by
  induction arms with
  | nil =>
    rcases hmem with ⟨_, hcontra, _⟩
    cases hcontra
  | cons hd tl ih =>
    rcases hd with ⟨t, handler⟩
    simp only [evalMatch]
    split
    · rename_i h
      exact ⟨handler (h ▸ v.payload), rfl⟩
    · rename_i h
      apply ih
      rcases hmem with ⟨arm, hIn, hTag⟩
      cases hIn with
      | head => exact absurd hTag h
      | tail _ hTail => exact ⟨arm, hTail, hTag⟩

/-- **Total Match Guarantee**:
    An exhaustive pattern match over a closed ADT ALWAYS selects a valid branch
    for every constructor value — missing-arm runtime crashes are impossible. -/
theorem exhaustive_match_total {tags : List Nat} {Payload : Nat → Type} {R : Type}
    (arms : List (MatchArm Payload R)) (hExh : Exhaustive tags arms)
    (v : AdtVal tags Payload) :
    ∃ r : R, evalMatch arms v = some r :=
  evalMatch_some_of_mem arms v (hExh v.tag v.valid)

/-- Corollary: an exhaustive match NEVER fails with `none` (no `MatchError`). -/
theorem exhaustive_match_never_none {tags : List Nat} {Payload : Nat → Type} {R : Type}
    (arms : List (MatchArm Payload R)) (hExh : Exhaustive tags arms)
    (v : AdtVal tags Payload) :
    evalMatch arms v ≠ none := by
  rcases exhaustive_match_total arms hExh v with ⟨r, hr⟩
  rw [hr]
  intro hcontra
  cases hcontra

/-- Gift's null-free `GiftOption` ADT (no implicit `null` reference exists). -/
inductive GiftOption (α : Type) : Type where
  | none : GiftOption α
  | some : α → GiftOption α
  deriving DecidableEq

/-- Gift's null-free `GiftResult` ADT (`T ! E`). -/
inductive GiftResult (α ε : Type) : Type where
  | ok : α → GiftResult α ε
  | err : ε → GiftResult α ε
  deriving DecidableEq

/-- Total elimination of `GiftOption`: forces explicit handling of both `none` and `some`. -/
def GiftOption.matchTotal {α R : Type} (o : GiftOption α) (onNone : R) (onSome : α → R) : R :=
  match o with
  | .none => onNone
  | .some a => onSome a

/-- Total elimination of `GiftResult`: forces explicit handling of both `ok` and `err`. -/
def GiftResult.matchTotal {α ε R : Type} (res : GiftResult α ε)
    (onOk : α → R) (onErr : ε → R) : R :=
  match res with
  | .ok a => onOk a
  | .err e => onErr e

/-- Null-free option law: every `GiftOption α` is strictly `.none` or `.some a` with
    deterministic total elimination (zero null-pointer dereference possible). -/
theorem option_null_free {α R : Type} (o : GiftOption α) (onNone : R) (onSome : α → R) :
    (o = .none ∧ o.matchTotal onNone onSome = onNone) ∨
    (∃ a : α, o = .some a ∧ o.matchTotal onNone onSome = onSome a) := by
  cases o with
  | none => left; exact ⟨rfl, rfl⟩
  | some a => right; exact ⟨a, rfl, rfl⟩

/-- Null-free result law: every `GiftResult α ε` is strictly `.ok a` or `.err e`. -/
theorem result_null_free {α ε R : Type} (res : GiftResult α ε) (onOk : α → R) (onErr : ε → R) :
    (∃ a : α, res = .ok a ∧ res.matchTotal onOk onErr = onOk a) ∨
    (∃ e : ε, res = .err e ∧ res.matchTotal onOk onErr = onErr e) := by
  cases res with
  | ok a => left; exact ⟨a, rfl, rfl⟩
  | err e => right; exact ⟨e, rfl, rfl⟩

end NullFreeExhaustiveMatch


/-! ============================================================================
    SECTION 4: Zero-Ceremony Error Sum Lifting (`| ..SubErr`)
    Eliminates Go `if err != nil` & Rust Manual `From` Boilerplate
============================================================================ -/

section ZeroCeremonyErrorSumLifting

/-- An error sum value over a finite set of error variant tags `S` with typed payload `Payload`. -/
structure ErrVal (S : List Nat) (Payload : Nat → Type) where
  tag : Nat
  mem : tag ∈ S
  payload : Payload tag

theorem ErrVal.ext {S : List Nat} {Payload : Nat → Type}
    {e₁ e₂ : ErrVal S Payload}
    (htag : e₁.tag = e₂.tag)
    (hpay : htag ▸ e₁.payload = e₂.payload) :
    e₁ = e₂ := by
  cases e₁ with
  | mk t₁ m₁ p₁ =>
    cases e₂ with
    | mk t₂ m₂ p₂ =>
      simp only at htag
      subst htag
      simp only at hpay
      subst hpay
      rfl

/-- Subsumption of error sum tag sets (`SubErr ⊆ SuperErr`, written `| ..SubErr` in Gift). -/
def SubErrSet (S₁ S₂ : List Nat) : Prop :=
  ∀ t : Nat, t ∈ S₁ → t ∈ S₂

theorem SubErrSet.refl (S : List Nat) : SubErrSet S S :=
  fun _ h => h

theorem SubErrSet.trans {S₁ S₂ S₃ : List Nat}
    (h₁ : SubErrSet S₁ S₂) (h₂ : SubErrSet S₂ S₃) : SubErrSet S₁ S₃ :=
  fun t ht => h₂ t (h₁ t ht)

theorem SubErrSet.left_union (S₁ S₂ : List Nat) : SubErrSet S₁ (S₁ ++ S₂) :=
  fun _ h => List.mem_append_left S₂ h

theorem SubErrSet.right_union (S₁ S₂ : List Nat) : SubErrSet S₂ (S₁ ++ S₂) :=
  fun _ h => List.mem_append_right S₁ h

/-- Zero-ceremony structural error lifting `liftErr : SubErr → SuperErr`. -/
def liftErr {S₁ S₂ : List Nat} {Payload : Nat → Type}
    (h : SubErrSet S₁ S₂) (e : ErrVal S₁ Payload) : ErrVal S₂ Payload :=
  ⟨e.tag, h e.tag e.mem, e.payload⟩

/-- **Lossless Injective Error Lifting**:
    Lifting `SubErr` into `SuperErr` is strictly injective — distinct errors never collide,
    and no variant tag or payload information is ever lost. -/
theorem liftErr_injective {S₁ S₂ : List Nat} {Payload : Nat → Type}
    (h : SubErrSet S₁ S₂) {e₁ e₂ : ErrVal S₁ Payload}
    (heq : liftErr h e₁ = liftErr h e₂) : e₁ = e₂ := by
  cases e₁ with
  | mk t₁ m₁ p₁ =>
    cases e₂ with
    | mk t₂ m₂ p₂ =>
      unfold liftErr at heq
      injection heq with ht hp
      simp only at ht
      subst ht
      have hp' : p₁ = p₂ := eq_of_heq hp
      subst hp'
      rfl

/-- **Functorial Identity Law for Error Lifting**:
    Lifting an error sum into itself is the identity function. -/
theorem liftErr_id {S : List Nat} {Payload : Nat → Type} (e : ErrVal S Payload) :
    liftErr (SubErrSet.refl S) e = e := by
  cases e; rfl

/-- **Functorial Composition Law for Error Lifting**:
    Chained lifts `lift₂ (lift₁ e)` are definitionally equal to the direct composite lift `lift₁₂ e`. -/
theorem liftErr_comp {S₁ S₂ S₃ : List Nat} {Payload : Nat → Type}
    (h₁ : SubErrSet S₁ S₂) (h₂ : SubErrSet S₂ S₃) (e : ErrVal S₁ Payload) :
    liftErr h₂ (liftErr h₁ e) = liftErr (SubErrSet.trans h₁ h₂) e := by
  cases e; rfl

/-- Zero-ceremony `Result` error propagation (`?` operator lifting `SubErr` into `SuperErr`). -/
def liftResult {α : Type} {S₁ S₂ : List Nat} {Payload : Nat → Type}
    (h : SubErrSet S₁ S₂) : GiftResult α (ErrVal S₁ Payload) → GiftResult α (ErrVal S₂ Payload)
  | .ok a => .ok a
  | .err e => .err (liftErr h e)

theorem liftResult_injective {α : Type} {S₁ S₂ : List Nat} {Payload : Nat → Type}
    (h : SubErrSet S₁ S₂) {r₁ r₂ : GiftResult α (ErrVal S₁ Payload)}
    (heq : liftResult h r₁ = liftResult h r₂) : r₁ = r₂ := by
  cases r₁ with
  | ok a₁ =>
    cases r₂ with
    | ok a₂ =>
      simp only [liftResult] at heq
      injection heq with ha
      rw [ha]
    | err e₂ =>
      simp only [liftResult] at heq
      cases heq
  | err e₁ =>
    cases r₂ with
    | ok a₂ =>
      simp only [liftResult] at heq
      cases heq
    | err e₂ =>
      simp only [liftResult] at heq
      injection heq with he
      rw [liftErr_injective h he]

theorem liftResult_comp {α : Type} {S₁ S₂ S₃ : List Nat} {Payload : Nat → Type}
    (h₁ : SubErrSet S₁ S₂) (h₂ : SubErrSet S₂ S₃)
    (r : GiftResult α (ErrVal S₁ Payload)) :
    liftResult h₂ (liftResult h₁ r) = liftResult (SubErrSet.trans h₁ h₂) r := by
  cases r with
  | ok a => rfl
  | err e => simp only [liftResult, liftErr_comp]

end ZeroCeremonyErrorSumLifting


/-! ============================================================================
    SECTION 5: No Implicit Coercion / Structural Equality Symmetry
    Eliminates JS `==` & Python Truthiness Pitfalls
============================================================================ -/

section NoImplicitCoercionStructuralEq

/-- Gift static value types. -/
inductive GTy : Type where
  | int : GTy
  | bool : GTy
  | str : GTy
  | unit : GTy
  | pair : GTy → GTy → GTy
  | list : GTy → GTy
  deriving DecidableEq, Repr

/-- Strictly typed Gift runtime values indexed by their static type `GTy`. -/
inductive GVal : GTy → Type where
  | vInt : Int → GVal .int
  | vBool : Bool → GVal .bool
  | vStr : String → GVal .str
  | vUnit : GVal .unit
  | vPair : {t₁ t₂ : GTy} → GVal t₁ → GVal t₂ → GVal (.pair t₁ t₂)
  | vNil : {t : GTy} → GVal (.list t)
  | vCons : {t : GTy} → GVal t → GVal (.list t) → GVal (.list t)

/-- Strict typed structural equality `eqv` — cross-type comparison is statically unrepresentable. -/
def eqv : {t : GTy} → GVal t → GVal t → Bool
  | .int, .vInt x, .vInt y => decide (x = y)
  | .bool, .vBool x, .vBool y => decide (x = y)
  | .str, .vStr x, .vStr y => decide (x = y)
  | .unit, .vUnit, .vUnit => true
  | .pair _ _, .vPair a₁ a₂, .vPair b₁ b₂ => eqv a₁ b₁ && eqv a₂ b₂
  | .list _, .vNil, .vNil => true
  | .list _, .vCons x xs, .vCons y ys => eqv x y && eqv xs ys
  | .list _, .vNil, .vCons _ _ => false
  | .list _, .vCons _ _, .vNil => false

/-- Exact structural soundness & completeness: `eqv a b = true ↔ a = b`. -/
theorem eqv_iff_eq : {t : GTy} → (a b : GVal t) → (eqv a b = true ↔ a = b)
  | .int, .vInt x, .vInt y => by
    simp only [eqv, decide_eq_true_eq]
    exact ⟨fun h => by rw [h], fun h => by injection h⟩
  | .bool, .vBool x, .vBool y => by
    simp only [eqv, decide_eq_true_eq]
    exact ⟨fun h => by rw [h], fun h => by injection h⟩
  | .str, .vStr x, .vStr y => by
    simp only [eqv, decide_eq_true_eq]
    exact ⟨fun h => by rw [h], fun h => by injection h⟩
  | .unit, .vUnit, .vUnit => by
    simp [eqv]
  | .pair _ _, .vPair a₁ a₂, .vPair b₁ b₂ => by
    simp only [eqv, Bool.and_eq_true]
    rw [eqv_iff_eq a₁ b₁, eqv_iff_eq a₂ b₂]
    constructor
    · rintro ⟨h₁, h₂⟩; rw [h₁, h₂]
    · intro h; cases h; exact ⟨rfl, rfl⟩
  | .list _, .vNil, .vNil => by
    simp [eqv]
  | .list _, .vNil, .vCons _ _ => by
    simp [eqv]
  | .list _, .vCons _ _, .vNil => by
    simp [eqv]
  | .list _, .vCons x xs, .vCons y ys => by
    simp only [eqv, Bool.and_eq_true]
    rw [eqv_iff_eq x y, eqv_iff_eq xs ys]
    constructor
    · rintro ⟨hx, hxs⟩; rw [hx, hxs]
    · intro h; cases h; exact ⟨rfl, rfl⟩

/-- **Reflexivity of `eqv`**: `∀ a, eqv a a = true`. -/
theorem eqv_refl {t : GTy} (a : GVal t) : eqv a a = true :=
  (eqv_iff_eq a a).mpr rfl

/-- **Symmetry of `eqv`**: `eqv a b = true → eqv b a = true`. -/
theorem eqv_symm {t : GTy} {a b : GVal t} (h : eqv a b = true) : eqv b a = true :=
  (eqv_iff_eq b a).mpr ((eqv_iff_eq a b).mp h).symm

/-- **Transitivity of `eqv`**: `eqv a b = true → eqv b c = true → eqv a c = true`. -/
theorem eqv_trans {t : GTy} {a b c : GVal t}
    (h₁ : eqv a b = true) (h₂ : eqv b c = true) : eqv a c = true :=
  (eqv_iff_eq a c).mpr (((eqv_iff_eq a b).mp h₁).trans ((eqv_iff_eq b c).mp h₂))

/-- Tagged dynamic value (e.g., for FFI / JSON boundaries) proving zero implicit coercion. -/
abbrev DynVal := Σ t : GTy, GVal t

/-- Dynamic equality with ZERO implicit coercion: mismatched types ALWAYS yield `false`. -/
def dynEqv (x y : DynVal) : Bool :=
  if h : x.1 = y.1 then
    eqv (h ▸ x.2) y.2
  else
    false

theorem dynEqv_iff_eq (x y : DynVal) : dynEqv x y = true ↔ x = y := by
  rcases x with ⟨tx, vx⟩
  rcases y with ⟨ty, vy⟩
  unfold dynEqv
  split
  · rename_i h
    simp only at h
    subst h
    simp only [eqv_iff_eq]
    constructor
    · intro hv; rw [hv]
    · intro heq; cases heq; rfl
  · rename_i h
    constructor
    · intro hc; cases hc
    · intro heq
      cases heq
      exact absurd rfl h

theorem dynEqv_refl (x : DynVal) : dynEqv x x = true :=
  (dynEqv_iff_eq x x).mpr rfl

theorem dynEqv_symm {x y : DynVal} (h : dynEqv x y = true) : dynEqv y x = true :=
  (dynEqv_iff_eq y x).mpr ((dynEqv_iff_eq x y).mp h).symm

theorem dynEqv_trans {x y z : DynVal}
    (h₁ : dynEqv x y = true) (h₂ : dynEqv y z = true) : dynEqv x z = true :=
  (dynEqv_iff_eq x z).mpr (((dynEqv_iff_eq x y).mp h₁).trans ((dynEqv_iff_eq y z).mp h₂))

/-- Eliminates Python truthiness pitfall (`0 == False`, `1 == True`) and JS `"" == 0`, `"0" == 0`. -/
theorem no_implicit_coercion_pitfalls :
    dynEqv ⟨.int, .vInt 0⟩ ⟨.bool, .vBool false⟩ = false ∧
    dynEqv ⟨.int, .vInt 1⟩ ⟨.bool, .vBool true⟩ = false ∧
    dynEqv ⟨.str, .vStr ""⟩ ⟨.int, .vInt 0⟩ = false ∧
    dynEqv ⟨.str, .vStr "0"⟩ ⟨.int, .vInt 0⟩ = false ∧
    dynEqv ⟨.list .int, .vNil⟩ ⟨.bool, .vBool false⟩ = false := by
  decide

end NoImplicitCoercionStructuralEq

end Gift16

/-! ============================================================================
    AXIOM AUDIT: Verify ZERO `sorry`, ZERO custom axioms, ZERO `admit`
============================================================================ -/

#print axioms Gift16.pure_universal_lift
#print axioms Gift16.composePoly_pure_left
#print axioms Gift16.composePoly_pure_right
#print axioms Gift16.composePoly_assoc
#print axioms Gift16.checkedAdd_exact
#print axioms Gift16.checkedSub_exact
#print axioms Gift16.checkedMul_exact
#print axioms Gift16.checkedDiv_exact
#print axioms Gift16.checkedAdd_overflow_none
#print axioms Gift16.checkedDiv_zero_none
#print axioms Gift16.checkedDiv_minI64_neg_one_none
#print axioms Gift16.exhaustive_match_total
#print axioms Gift16.exhaustive_match_never_none
#print axioms Gift16.option_null_free
#print axioms Gift16.result_null_free
#print axioms Gift16.liftErr_injective
#print axioms Gift16.liftErr_id
#print axioms Gift16.liftErr_comp
#print axioms Gift16.liftResult_injective
#print axioms Gift16.liftResult_comp
#print axioms Gift16.eqv_iff_eq
#print axioms Gift16.eqv_refl
#print axioms Gift16.eqv_symm
#print axioms Gift16.eqv_trans
#print axioms Gift16.dynEqv_refl
#print axioms Gift16.dynEqv_symm
#print axioms Gift16.dynEqv_trans
#print axioms Gift16.no_implicit_coercion_pitfalls
