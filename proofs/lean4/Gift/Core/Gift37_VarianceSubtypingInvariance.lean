-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-
  Gift37_VarianceSubtypingInvariance.lean
  =============================================================================
  Gift — Formal Verification of Subtyping, Variance Soundness
  (Covariant Output/Pairs, Contravariant Function Input, Strictly Invariant
  Mutable References `Ref<T>`), and a Machine-Checked Counterexample Proving
  Why Covariant Mutable References Are Unsound.

  Pure Lean 4.36.0 core (no Mathlib, zero `sorry`, zero custom `axiom`,
  zero `admit`).
  =============================================================================
-/

namespace Gift37

/-! ## 1. Types (`STy`) -/

inductive STy : Type where
  | top    : STy
  | bot    : STy
  | int    : STy
  | posInt : STy
  | fn     : STy → STy → STy
  | pair   : STy → STy → STy
  | ref    : STy → STy
  deriving DecidableEq, Repr

/-! ## 2. Sound Subtyping Relation (`Sub`) with Strictly Invariant `Ref` -/

inductive Sub : STy → STy → Prop where
  | bot        : ∀ T, Sub .bot T
  | top        : ∀ T, Sub T .top
  | posInt_int : Sub .posInt .int
  | refl       : ∀ T, Sub T T
  | trans      : ∀ {A B C}, Sub A B → Sub B C → Sub A C
  | pair       : ∀ {A₁ A₂ B₁ B₂},
      Sub A₁ A₂ → Sub B₁ B₂ → Sub (.pair A₁ B₁) (.pair A₂ B₂)
  | fn         : ∀ {A₁ A₂ R₁ R₂},
      Sub A₂ A₁ → Sub R₁ R₂ → Sub (.fn A₁ R₁) (.fn A₂ R₂)
  | ref        : ∀ {A B}, A = B → Sub (.ref A) (.ref B)

/-! ### 2.1 Core Preorder & Variance Theorems -/

theorem sub_refl (T : STy) : Sub T T :=
  Sub.refl T

theorem sub_trans {A B C : STy} (h₁ : Sub A B) (h₂ : Sub B C) : Sub A C :=
  Sub.trans h₁ h₂

theorem pair_covariant {A₁ A₂ B₁ B₂ : STy}
    (hA : Sub A₁ A₂) (hB : Sub B₁ B₂) :
    Sub (.pair A₁ B₁) (.pair A₂ B₂) :=
  Sub.pair hA hB

theorem fn_contravariant_arg_covariant_ret {A₁ A₂ R₁ R₂ : STy}
    (hArg : Sub A₂ A₁) (hRet : Sub R₁ R₂) :
    Sub (.fn A₁ R₁) (.fn A₂ R₂) :=
  Sub.fn hArg hRet

/-! ### 2.2 Subtyping Inversion Lemmas -/

theorem sub_top_left_aux {X Y : STy} (h : Sub X Y) :
    X = .top → Y = .top := by
  induction h with
  | bot _ => intro hX; cases hX
  | top _ => intro _; rfl
  | posInt_int => intro hX; cases hX
  | refl _ => intro hX; exact hX
  | trans _ _ ih₁ ih₂ => intro hX; exact ih₂ (ih₁ hX)
  | pair _ _ => intro hX; cases hX
  | fn _ _ => intro hX; cases hX
  | ref _ => intro hX; cases hX

theorem sub_top_left {T : STy} (h : Sub .top T) : T = .top :=
  sub_top_left_aux h rfl

theorem sub_bot_right_aux {X Y : STy} (h : Sub X Y) :
    Y = .bot → X = .bot := by
  induction h with
  | bot _ => intro _; rfl
  | top _ => intro hY; cases hY
  | posInt_int => intro hY; cases hY
  | refl _ => intro hY; exact hY
  | trans _ _ ih₁ ih₂ => intro hY; exact ih₁ (ih₂ hY)
  | pair _ _ => intro hY; cases hY
  | fn _ _ => intro hY; cases hY
  | ref _ => intro hY; cases hY

theorem sub_bot_right {T : STy} (h : Sub T .bot) : T = .bot :=
  sub_bot_right_aux h rfl

theorem sub_ref_left_aux {X Y : STy} (h : Sub X Y) :
    ∀ A, X = .ref A → Y = .ref A ∨ Y = .top := by
  induction h with
  | bot _ => intro _ hX; cases hX
  | top _ => intro _ _; exact Or.inr rfl
  | posInt_int => intro _ hX; cases hX
  | refl _ => intro _ hX; exact Or.inl hX
  | trans _ h₂ ih₁ ih₂ =>
    intro A hX
    rcases ih₁ A hX with hB | hB
    · exact ih₂ A hB
    · exact Or.inr (sub_top_left_aux h₂ hB)
  | pair _ _ => intro _ hX; cases hX
  | fn _ _ => intro _ hX; cases hX
  | ref hEq =>
    intro A hX
    cases hX
    cases hEq
    exact Or.inl rfl

theorem ref_strictly_invariant {A B : STy} (h : Sub (.ref A) (.ref B)) : A = B := by
  rcases sub_ref_left_aux h A rfl with hEq | hTop
  · cases hEq; rfl
  · cases hTop

theorem ref_sub_iff (A B : STy) : Sub (.ref A) (.ref B) ↔ A = B := by
  constructor
  · exact ref_strictly_invariant
  · intro h; exact Sub.ref h

theorem sub_ref_posInt_int_false : ¬ Sub (.ref .posInt) (.ref .int) := by
  intro h
  have hEq := ref_strictly_invariant h
  cases hEq

theorem sub_ref_int_posInt_false : ¬ Sub (.ref .int) (.ref .posInt) := by
  intro h
  have hEq := ref_strictly_invariant h
  cases hEq

theorem sub_ref_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ B, Y = .ref B → X = .ref B ∨ X = .bot := by
  induction h with
  | bot _ => intro _ _; exact Or.inr rfl
  | top _ => intro _ hY; cases hY
  | posInt_int => intro _ hY; cases hY
  | refl _ => intro _ hY; exact Or.inl hY
  | trans h₁ _ ih₁ ih₂ =>
    intro B hY
    rcases ih₂ B hY with hMid | hMid
    · exact ih₁ B hMid
    · exact Or.inr (sub_bot_right_aux h₁ hMid)
  | pair _ _ => intro _ hY; cases hY
  | fn _ _ => intro _ hY; cases hY
  | ref hEq =>
    intro B hY
    cases hY
    cases hEq
    exact Or.inl rfl

theorem sub_ref_right {T B : STy} (h : Sub T (.ref B)) : T = .ref B ∨ T = .bot :=
  sub_ref_right_aux h B rfl

theorem sub_posInt_right_aux {X Y : STy} (h : Sub X Y) :
    Y = .posInt → X = .posInt ∨ X = .bot := by
  induction h with
  | bot _ => intro _; exact Or.inr rfl
  | top _ => intro hY; cases hY
  | posInt_int => intro hY; cases hY
  | refl _ => intro hY; exact Or.inl hY
  | trans h₁ _ ih₁ ih₂ =>
    intro hY
    rcases ih₂ hY with hMid | hMid
    · exact ih₁ hMid
    · exact Or.inr (sub_bot_right_aux h₁ hMid)
  | pair _ _ => intro hY; cases hY
  | fn _ _ => intro hY; cases hY
  | ref _ => intro hY; cases hY

theorem sub_posInt_right {T : STy} (h : Sub T .posInt) : T = .posInt ∨ T = .bot :=
  sub_posInt_right_aux h rfl

theorem sub_int_right_aux {X Y : STy} (h : Sub X Y) :
    Y = .int → X = .int ∨ X = .posInt ∨ X = .bot := by
  induction h with
  | bot _ => intro _; exact Or.inr (Or.inr rfl)
  | top _ => intro hY; cases hY
  | posInt_int => intro _; exact Or.inr (Or.inl rfl)
  | refl _ => intro hY; exact Or.inl hY
  | trans h₁ _ ih₁ ih₂ =>
    intro hY
    rcases ih₂ hY with hMid | hMid | hMid
    · exact ih₁ hMid
    · rcases sub_posInt_right_aux h₁ hMid with hX | hX
      · exact Or.inr (Or.inl hX)
      · exact Or.inr (Or.inr hX)
    · exact Or.inr (Or.inr (sub_bot_right_aux h₁ hMid))
  | pair _ _ => intro hY; cases hY
  | fn _ _ => intro hY; cases hY
  | ref _ => intro hY; cases hY

theorem sub_int_right {T : STy} (h : Sub T .int) :
    T = .int ∨ T = .posInt ∨ T = .bot :=
  sub_int_right_aux h rfl

theorem sub_pair_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ A B, Y = .pair A B →
      X = .bot ∨ ∃ A' B', X = .pair A' B' ∧ Sub A' A ∧ Sub B' B := by
  induction h with
  | bot _ => intro _ _ _; exact Or.inl rfl
  | top _ => intro _ _ hY; cases hY
  | posInt_int => intro _ _ hY; cases hY
  | refl _ =>
    intro A B hY
    exact Or.inr ⟨A, B, hY, Sub.refl A, Sub.refl B⟩
  | trans h₁ _ ih₁ ih₂ =>
    intro A B hY
    rcases ih₂ A B hY with hBot | ⟨A₁, B₁, hMid, hA₁, hB₁⟩
    · exact Or.inl (sub_bot_right_aux h₁ hBot)
    · rcases ih₁ A₁ B₁ hMid with hXBot | ⟨A₂, B₂, hX, hA₂, hB₂⟩
      · exact Or.inl hXBot
      · exact Or.inr ⟨A₂, B₂, hX, Sub.trans hA₂ hA₁, Sub.trans hB₂ hB₁⟩
  | pair hA hB =>
    intro A B hY
    cases hY
    exact Or.inr ⟨_, _, rfl, hA, hB⟩
  | fn _ _ => intro _ _ hY; cases hY
  | ref _ => intro _ _ hY; cases hY

theorem sub_pair_right {T A B : STy} (h : Sub T (.pair A B)) :
    T = .bot ∨ ∃ A' B', T = .pair A' B' ∧ Sub A' A ∧ Sub B' B :=
  sub_pair_right_aux h A B rfl

theorem sub_fn_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ A R, Y = .fn A R →
      X = .bot ∨ ∃ A' R', X = .fn A' R' ∧ Sub A A' ∧ Sub R' R := by
  induction h with
  | bot _ => intro _ _ _; exact Or.inl rfl
  | top _ => intro _ _ hY; cases hY
  | posInt_int => intro _ _ hY; cases hY
  | refl _ =>
    intro A R hY
    exact Or.inr ⟨A, R, hY, Sub.refl A, Sub.refl R⟩
  | trans h₁ _ ih₁ ih₂ =>
    intro A R hY
    rcases ih₂ A R hY with hBot | ⟨A₁, R₁, hMid, hA₁, hR₁⟩
    · exact Or.inl (sub_bot_right_aux h₁ hBot)
    · rcases ih₁ A₁ R₁ hMid with hXBot | ⟨A₂, R₂, hX, hA₂, hR₂⟩
      · exact Or.inl hXBot
      · exact Or.inr ⟨A₂, R₂, hX, Sub.trans hA₁ hA₂, Sub.trans hR₂ hR₁⟩
  | pair _ _ => intro _ _ hY; cases hY
  | fn hArg hRet =>
    intro A R hY
    cases hY
    exact Or.inr ⟨_, _, rfl, hArg, hRet⟩
  | ref _ => intro _ _ hY; cases hY

theorem sub_fn_right {T A R : STy} (h : Sub T (.fn A R)) :
    T = .bot ∨ ∃ A' R', T = .fn A' R' ∧ Sub A A' ∧ Sub R' R :=
  sub_fn_right_aux h A R rfl

/-! ## 3. Store-Passing Expressions, Values, and Operational Semantics -/

inductive Expr : Type where
  | var    : Nat → Expr
  | litInt : Int → Expr
  | lam    : STy → Expr → Expr
  | app    : Expr → Expr → Expr
  | pair   : Expr → Expr → Expr
  | fst    : Expr → Expr
  | snd    : Expr → Expr
  | loc    : Nat → Expr
  | mkRef  : Expr → Expr
  | deref  : Expr → Expr
  | assign : Expr → Expr → Expr
  deriving Repr

inductive Val : Type where
  | vInt     : Int → Val
  | vPair    : Val → Val → Val
  | vLoc     : Nat → Val
  | vClosure : List Val → STy → Expr → Val
  deriving Repr

abbrev Ctx     := List STy
abbrev StoreTy := List STy
abbrev Env     := List Val
abbrev Store   := List Val

/-! ### 3.1 Big-Step Store-Passing Evaluation Semantics -/

inductive Eval : Env → Store → Expr → Val → Store → Prop where
  | var : ∀ {env μ} {x : Nat} {v},
      env[x]? = some v →
      Eval env μ (.var x) v μ
  | litInt : ∀ {env μ n},
      Eval env μ (.litInt n) (.vInt n) μ
  | lam : ∀ {env μ paramTy body},
      Eval env μ (.lam paramTy body) (.vClosure env paramTy body) μ
  | app : ∀ {env μ e₁ e₂ env_c paramTy body μ₁ v₂ μ₂ v₃ μ₃},
      Eval env μ e₁ (.vClosure env_c paramTy body) μ₁ →
      Eval env μ₁ e₂ v₂ μ₂ →
      Eval (v₂ :: env_c) μ₂ body v₃ μ₃ →
      Eval env μ (.app e₁ e₂) v₃ μ₃
  | pair : ∀ {env μ e₁ e₂ v₁ μ₁ v₂ μ₂},
      Eval env μ e₁ v₁ μ₁ →
      Eval env μ₁ e₂ v₂ μ₂ →
      Eval env μ (.pair e₁ e₂) (.vPair v₁ v₂) μ₂
  | fst : ∀ {env μ e v₁ v₂ μ₁},
      Eval env μ e (.vPair v₁ v₂) μ₁ →
      Eval env μ (.fst e) v₁ μ₁
  | snd : ∀ {env μ e v₁ v₂ μ₁},
      Eval env μ e (.vPair v₁ v₂) μ₁ →
      Eval env μ (.snd e) v₂ μ₁
  | loc : ∀ {env μ l},
      Eval env μ (.loc l) (.vLoc l) μ
  | mkRef : ∀ {env μ e v μ₁},
      Eval env μ e v μ₁ →
      Eval env μ (.mkRef e) (.vLoc μ₁.length) (μ₁ ++ [v])
  | deref : ∀ {env μ e} {l : Nat} {μ₁ v},
      Eval env μ e (.vLoc l) μ₁ →
      μ₁[l]? = some v →
      Eval env μ (.deref e) v μ₁
  | assign : ∀ {env μ e₁ e₂} {l : Nat} {μ₁ v₂ μ₂},
      Eval env μ e₁ (.vLoc l) μ₁ →
      Eval env μ₁ e₂ v₂ μ₂ →
      l < μ₂.length →
      Eval env μ (.assign e₁ e₂) v₂ (μ₂.set l v₂)

/-! ## 4. Sound Typing System with Subsumption (`HasType`) -/

inductive HasType : Ctx → StoreTy → Expr → STy → Prop where
  | var : ∀ {Γ S} {x : Nat} {T},
      Γ[x]? = some T →
      HasType Γ S (.var x) T
  | litInt : ∀ {Γ S n},
      HasType Γ S (.litInt n) .int
  | litPosInt : ∀ {Γ S n},
      n > 0 →
      HasType Γ S (.litInt n) .posInt
  | lam : ∀ {Γ S A body R},
      HasType (A :: Γ) S body R →
      HasType Γ S (.lam A body) (.fn A R)
  | app : ∀ {Γ S e₁ e₂ A R},
      HasType Γ S e₁ (.fn A R) →
      HasType Γ S e₂ A →
      HasType Γ S (.app e₁ e₂) R
  | pair : ∀ {Γ S e₁ e₂ A B},
      HasType Γ S e₁ A →
      HasType Γ S e₂ B →
      HasType Γ S (.pair e₁ e₂) (.pair A B)
  | fst : ∀ {Γ S e A B},
      HasType Γ S e (.pair A B) →
      HasType Γ S (.fst e) A
  | snd : ∀ {Γ S e A B},
      HasType Γ S e (.pair A B) →
      HasType Γ S (.snd e) B
  | loc : ∀ {Γ S} {l : Nat} {T},
      S[l]? = some T →
      HasType Γ S (.loc l) (.ref T)
  | mkRef : ∀ {Γ S e T},
      HasType Γ S e T →
      HasType Γ S (.mkRef e) (.ref T)
  | deref : ∀ {Γ S e T},
      HasType Γ S e (.ref T) →
      HasType Γ S (.deref e) T
  | assign : ∀ {Γ S e₁ e₂ T},
      HasType Γ S e₁ (.ref T) →
      HasType Γ S e₂ T →
      HasType Γ S (.assign e₁ e₂) T
  | sub : ∀ {Γ S e T U},
      HasType Γ S e T →
      Sub T U →
      HasType Γ S e U

/-! ## 5. Value Typing, Environment Typing, and Store Typing Invariant -/

mutual
  inductive ValHasType (S : StoreTy) : Val → STy → Prop where
    | vInt : ∀ n, ValHasType S (.vInt n) .int
    | vPosInt : ∀ n, n > 0 → ValHasType S (.vInt n) .posInt
    | vPair : ∀ {v₁ v₂ A B},
        ValHasType S v₁ A →
        ValHasType S v₂ B →
        ValHasType S (.vPair v₁ v₂) (.pair A B)
    | vLoc : ∀ {l : Nat} {T},
        S[l]? = some T →
        ValHasType S (.vLoc l) (.ref T)
    | vClosure : ∀ {env Γ paramTy body R},
        EnvWellTyped S Γ env →
        HasType (paramTy :: Γ) S body R →
        ValHasType S (.vClosure env paramTy body) (.fn paramTy R)
    | sub : ∀ {v T U},
        ValHasType S v T →
        Sub T U →
        ValHasType S v U

  inductive EnvWellTyped (S : StoreTy) : Ctx → Env → Prop where
    | nil  : EnvWellTyped S [] []
    | cons : ∀ {T Γ v env},
        ValHasType S v T →
        EnvWellTyped S Γ env →
        EnvWellTyped S (T :: Γ) (v :: env)
end

/-- Store typing monotonicity (store only grows via allocation). -/
def StoreTyExt (S₁ S₂ : StoreTy) : Prop :=
  ∀ (l : Nat) (T : STy), S₁[l]? = some T → S₂[l]? = some T

theorem storeTyExt_refl (S : StoreTy) : StoreTyExt S S :=
  fun _ _ h => h

theorem storeTyExt_trans {S₁ S₂ S₃ : StoreTy}
    (h₁ : StoreTyExt S₁ S₂) (h₂ : StoreTyExt S₂ S₃) : StoreTyExt S₁ S₃ :=
  fun l T h => h₂ l T (h₁ l T h)

theorem storeTyExt_append (S : StoreTy) (T : STy) :
    StoreTyExt S (S ++ [T]) := by
  intro l U h
  have hlt : l < S.length := by
    cases hget : S[l]? with
    | none => rw [hget] at h; cases h
    | some _ =>
      by_cases hlt' : l < S.length
      · exact hlt'
      · have hge : S.length ≤ l := Nat.le_of_not_lt hlt'
        rw [List.getElem?_eq_none hge] at hget
        cases hget
  rw [List.getElem?_append_left hlt]
  exact h

/-- Store-typing invariant: every allocated location `l` with type `T` holds a
    value of type `T` (in particular, every `posInt` cell holds an integer `> 0`). -/
def StoreWellTyped (S : StoreTy) (μ : Store) : Prop :=
  μ.length = S.length ∧
  ∀ (l : Nat) (T : STy), S[l]? = some T → ∃ v, μ[l]? = some v ∧ ValHasType S v T

/-! ### 5.1 Store-Extension Monotonicity Lemmas -/

theorem hasType_mono {Γ S₁ S₂ e T}
    (hExt : StoreTyExt S₁ S₂) (hTy : HasType Γ S₁ e T) :
    HasType Γ S₂ e T := by
  induction hTy with
  | var h => exact HasType.var h
  | litInt => exact HasType.litInt
  | litPosInt hpos => exact HasType.litPosInt hpos
  | lam _ ih => exact HasType.lam (ih hExt)
  | app _ _ ih₁ ih₂ => exact HasType.app (ih₁ hExt) (ih₂ hExt)
  | pair _ _ ih₁ ih₂ => exact HasType.pair (ih₁ hExt) (ih₂ hExt)
  | fst _ ih => exact HasType.fst (ih hExt)
  | snd _ ih => exact HasType.snd (ih hExt)
  | loc h => exact HasType.loc (hExt _ _ h)
  | mkRef _ ih => exact HasType.mkRef (ih hExt)
  | deref _ ih => exact HasType.deref (ih hExt)
  | assign _ _ ih₁ ih₂ => exact HasType.assign (ih₁ hExt) (ih₂ hExt)
  | sub _ hsub ih => exact HasType.sub (ih hExt) hsub

mutual
  theorem valHasType_mono {S₁ S₂ : StoreTy} (hExt : StoreTyExt S₁ S₂)
      {v : Val} {T : STy} (h : ValHasType S₁ v T) : ValHasType S₂ v T :=
    match h with
    | .vInt n => .vInt n
    | .vPosInt n hpos => .vPosInt n hpos
    | .vPair h₁ h₂ => .vPair (valHasType_mono hExt h₁) (valHasType_mono hExt h₂)
    | .vLoc hl => .vLoc (hExt _ _ hl)
    | .vClosure henv hbody =>
        .vClosure (envWellTyped_mono hExt henv) (hasType_mono hExt hbody)
    | .sub h₁ hsub => .sub (valHasType_mono hExt h₁) hsub

  theorem envWellTyped_mono {S₁ S₂ : StoreTy} (hExt : StoreTyExt S₁ S₂)
      {Γ : Ctx} {env : Env} (h : EnvWellTyped S₁ Γ env) : EnvWellTyped S₂ Γ env :=
    match h with
    | .nil => .nil
    | .cons hv henv => .cons (valHasType_mono hExt hv) (envWellTyped_mono hExt henv)
end

theorem env_lookup_wellTyped {S : StoreTy} {Γ : Ctx} {env : Env} {x : Nat} {T : STy} {v : Val}
    (hEnv : EnvWellTyped S Γ env)
    (hΓ : Γ[x]? = some T)
    (hE : env[x]? = some v) :
    ValHasType S v T :=
  match hEnv, x with
  | .nil, _ => by simp at hΓ
  | .cons hv _, 0 => by
      simp at hΓ hE
      cases hΓ; cases hE
      exact hv
  | .cons _ henv, x' + 1 => by
      simp at hΓ hE
      exact env_lookup_wellTyped henv hΓ hE

/-! ### 5.2 Canonical Forms Lemmas -/

theorem val_bot_absurd_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) : T = .bot → False :=
  match h with
  | .vInt _ => fun hT => by cases hT
  | .vPosInt _ _ => fun hT => by cases hT
  | .vPair _ _ => fun hT => by cases hT
  | .vLoc _ => fun hT => by cases hT
  | .vClosure _ _ => fun hT => by cases hT
  | .sub h₁ hsub => fun hT => by
      cases hT
      exact val_bot_absurd_aux h₁ (sub_bot_right hsub)

theorem val_bot_absurd {S : StoreTy} {v : Val} (h : ValHasType S v .bot) : False :=
  val_bot_absurd_aux h rfl

theorem val_posInt_canonical_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) : T = .posInt → ∃ n : Int, v = .vInt n ∧ n > 0 :=
  match h with
  | .vInt _ => fun hT => by cases hT
  | .vPosInt n hpos => fun _ => ⟨n, rfl, hpos⟩
  | .vPair _ _ => fun hT => by cases hT
  | .vLoc _ => fun hT => by cases hT
  | .vClosure _ _ => fun hT => by cases hT
  | .sub h₁ hsub => fun hT => by
      cases hT
      rcases sub_posInt_right hsub with hPos | hBot
      · exact val_posInt_canonical_aux h₁ hPos
      · cases hBot; exact False.elim (val_bot_absurd h₁)

theorem val_posInt_canonical {S : StoreTy} {v : Val} (h : ValHasType S v .posInt) :
    ∃ n : Int, v = .vInt n ∧ n > 0 :=
  val_posInt_canonical_aux h rfl

theorem val_ref_canonical_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) :
    ∀ A, T = .ref A → ∃ l : Nat, v = .vLoc l ∧ S[l]? = some A :=
  match h with
  | .vInt _ => fun _ hT => by cases hT
  | .vPosInt _ _ => fun _ hT => by cases hT
  | .vPair _ _ => fun _ hT => by cases hT
  | .vLoc hl => fun _ hT => by cases hT; exact ⟨_, rfl, hl⟩
  | .vClosure _ _ => fun _ hT => by cases hT
  | .sub h₁ hsub => fun A hT => by
      cases hT
      rcases sub_ref_right hsub with hRef | hBot
      · exact val_ref_canonical_aux h₁ A hRef
      · cases hBot; exact False.elim (val_bot_absurd h₁)

theorem val_ref_canonical {S : StoreTy} {v : Val} {A : STy} (h : ValHasType S v (.ref A)) :
    ∃ l : Nat, v = .vLoc l ∧ S[l]? = some A :=
  val_ref_canonical_aux h A rfl

theorem val_pair_canonical_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) :
    ∀ A B, T = .pair A B →
      ∃ v₁ v₂, v = .vPair v₁ v₂ ∧ ValHasType S v₁ A ∧ ValHasType S v₂ B :=
  match h with
  | .vInt _ => fun _ _ hT => by cases hT
  | .vPosInt _ _ => fun _ _ hT => by cases hT
  | .vPair hv₁ hv₂ => fun _ _ hT => by cases hT; exact ⟨_, _, rfl, hv₁, hv₂⟩
  | .vLoc _ => fun _ _ hT => by cases hT
  | .vClosure _ _ => fun _ _ hT => by cases hT
  | .sub h₁ hsub => fun A B hT => by
      cases hT
      rcases sub_pair_right hsub with hBot | ⟨A', B', hEq, hA, hB⟩
      · cases hBot; exact False.elim (val_bot_absurd h₁)
      · rcases val_pair_canonical_aux h₁ A' B' hEq with ⟨v₁, v₂, hv, hv₁, hv₂⟩
        exact ⟨v₁, v₂, hv, ValHasType.sub hv₁ hA, ValHasType.sub hv₂ hB⟩

theorem val_pair_canonical {S : StoreTy} {v : Val} {A B : STy}
    (h : ValHasType S v (.pair A B)) :
    ∃ v₁ v₂, v = .vPair v₁ v₂ ∧ ValHasType S v₁ A ∧ ValHasType S v₂ B :=
  val_pair_canonical_aux h A B rfl

theorem val_fn_canonical_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) :
    ∀ A R, T = .fn A R →
      ∃ env Γ paramTy body R',
        v = .vClosure env paramTy body ∧
        EnvWellTyped S Γ env ∧
        HasType (paramTy :: Γ) S body R' ∧
        Sub A paramTy ∧
        Sub R' R :=
  match h with
  | .vInt _ => fun _ _ hT => by cases hT
  | .vPosInt _ _ => fun _ _ hT => by cases hT
  | .vPair _ _ => fun _ _ hT => by cases hT
  | .vLoc _ => fun _ _ hT => by cases hT
  | .vClosure henv hbody => fun _ _ hT => by
      cases hT
      exact ⟨_, _, _, _, _, rfl, henv, hbody, Sub.refl _, Sub.refl _⟩
  | .sub h₁ hsub => fun A R hT => by
      cases hT
      rcases sub_fn_right hsub with hBot | ⟨A', R', hEq, hA, hR⟩
      · cases hBot; exact False.elim (val_bot_absurd h₁)
      · rcases val_fn_canonical_aux h₁ A' R' hEq with
          ⟨env, Γ, paramTy, body, R'', hv, henv, hbody, hA', hR'⟩
        exact ⟨env, Γ, paramTy, body, R'', hv, henv, hbody,
          Sub.trans hA hA', Sub.trans hR' hR⟩

theorem val_fn_canonical {S : StoreTy} {v : Val} {A R : STy}
    (h : ValHasType S v (.fn A R)) :
    ∃ env Γ paramTy body R',
      v = .vClosure env paramTy body ∧
      EnvWellTyped S Γ env ∧
      HasType (paramTy :: Γ) S body R' ∧
      Sub A paramTy ∧
      Sub R' R :=
  val_fn_canonical_aux h A R rfl

/-! ## 6. Main Soundness Theorem: `subsumption_preserves_safety` -/

/-- Under Gift's invariant `ref` rule, evaluation of any well-typed expression
    (including arbitrary uses of the subsumption rule `HasType.sub`) preserves
    the store-typing invariant and produces a value of the expected type. -/
theorem subsumption_preserves_safety
    {env : Env} {μ μ' : Store} {e : Expr} {v : Val}
    (hEval : Eval env μ e v μ') :
    ∀ {Γ S T},
      HasType Γ S e T →
      EnvWellTyped S Γ env →
      StoreWellTyped S μ →
      ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' μ' ∧ ValHasType S' v T := by
  induction hEval with
  | var hLookup =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .var _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | var hΓ =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      exact ⟨_, storeTyExt_refl _, hStore, env_lookup_wellTyped hEnv hΓ hLookup⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | litInt =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .litInt _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | litInt =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      exact ⟨_, storeTyExt_refl _, hStore, ValHasType.vInt _⟩
    | litPosInt hpos =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      exact ⟨_, storeTyExt_refl _, hStore, ValHasType.vPosInt _ hpos⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | lam =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .lam _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | lam hbody =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      exact ⟨_, storeTyExt_refl _, hStore, ValHasType.vClosure hEnv hbody⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | app hEval₁ hEval₂ hEvalBody ih₁ ih₂ ihBody =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .app _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | app hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      have hTy₂' := hasType_mono hExt₁ hTy₂
      have hEnv₁ := envWellTyped_mono hExt₁ hEnv
      rcases ih₂ hTy₂' hEnv₁ hStore₁ with ⟨S₂, hExt₂, hStore₂, hv₂⟩
      have hv₁' := valHasType_mono hExt₂ hv₁
      rcases val_fn_canonical hv₁' with
        ⟨env_c', Γ_c, paramTy', body', R', hClosEq, hEnvC, hBodyTy, hSubArg, hSubRet⟩
      cases hClosEq
      have hv₂' := ValHasType.sub hv₂ hSubArg
      have hEnvBody := EnvWellTyped.cons hv₂' hEnvC
      rcases ihBody hBodyTy hEnvBody hStore₂ with ⟨S₃, hExt₃, hStore₃, hv₃⟩
      exact ⟨S₃, storeTyExt_trans hExt₁ (storeTyExt_trans hExt₂ hExt₃),
        hStore₃, ValHasType.sub hv₃ hSubRet⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | pair hEval₁ hEval₂ ih₁ ih₂ =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .pair _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | pair hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      have hTy₂' := hasType_mono hExt₁ hTy₂
      have hEnv₁ := envWellTyped_mono hExt₁ hEnv
      rcases ih₂ hTy₂' hEnv₁ hStore₁ with ⟨S₂, hExt₂, hStore₂, hv₂⟩
      have hv₁' := valHasType_mono hExt₂ hv₁
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂, ValHasType.vPair hv₁' hv₂⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | fst hEvalP ihP =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .fst _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | fst hTyP =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ihP hTyP hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvP⟩
      rcases val_pair_canonical hvP with ⟨v₁', v₂', hEq, hv₁, _⟩
      cases hEq
      exact ⟨S₁, hExt₁, hStore₁, hv₁⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | snd hEvalP ihP =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .snd _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | snd hTyP =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ihP hTyP hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvP⟩
      rcases val_pair_canonical hvP with ⟨v₁', v₂', hEq, _, hv₂⟩
      cases hEq
      exact ⟨S₁, hExt₁, hStore₁, hv₂⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | loc =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .loc _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | loc hLoc =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      exact ⟨_, storeTyExt_refl _, hStore, ValHasType.vLoc hLoc⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | @mkRef _ _ _ v_alloc μ₁ hEvalE ihE =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .mkRef _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | @mkRef _ _ _ Tcell hTyE =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ihE hTyE hEnv hStore with ⟨S₁, hExt₁, ⟨hLen₁, hCells₁⟩, hv⟩
      let S₂ : StoreTy := S₁ ++ [Tcell]
      have hExt₂ : StoreTyExt S₁ S₂ := storeTyExt_append S₁ Tcell
      have hStore₂ : StoreWellTyped S₂ (μ₁ ++ [v_alloc]) := by
        constructor
        · simp [S₂, hLen₁]
        · intro l' T' hS₂
          by_cases hlt : l' < S₁.length
          · rw [List.getElem?_append_left hlt] at hS₂
            rcases hCells₁ l' T' hS₂ with ⟨val, hμ₁, hval⟩
            have hltμ : l' < μ₁.length := by omega
            refine ⟨val, ?_, valHasType_mono hExt₂ hval⟩
            rw [List.getElem?_append_left hltμ]
            exact hμ₁
          · have hge : S₁.length ≤ l' := Nat.le_of_not_lt hlt
            rw [List.getElem?_append_right hge] at hS₂
            cases hdiff : l' - S₁.length with
            | zero =>
              have hlEq : l' = S₁.length := by omega
              subst hlEq
              simp at hS₂
              cases hS₂
              refine ⟨v_alloc, ?_, valHasType_mono hExt₂ hv⟩
              rw [← hLen₁, List.getElem?_append_right (Nat.le_refl _)]
              simp
            | succ k =>
              rw [hdiff] at hS₂
              simp at hS₂
      have hNewLoc : S₂[μ₁.length]? = some Tcell := by
        rw [hLen₁, List.getElem?_append_right (Nat.le_refl _)]
        simp
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂, ValHasType.vLoc hNewLoc⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | @deref _ _ _ l _ _ hEvalE hRead ihE =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .deref _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | deref hTyE =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ihE hTyE hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvLoc⟩
      rcases val_ref_canonical hvLoc with ⟨l', hLocEq, hSl⟩
      cases hLocEq
      rcases hStore₁.2 l _ hSl with ⟨val, hμl, hval⟩
      rw [hRead] at hμl
      cases hμl
      exact ⟨S₁, hExt₁, hStore₁, hval⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

  | @assign _ _ _ _ l _ v₂ μ₂ hEval₁ hEval₂ hLt ih₁ ih₂ =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ →
        Γ₀ = Γ → S₀ = S → e₀ = .assign _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from
      this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | @assign _ _ _ _ Tcell hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq
      subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      have hTy₂' := hasType_mono hExt₁ hTy₂
      have hEnv₁ := envWellTyped_mono hExt₁ hEnv
      rcases ih₂ hTy₂' hEnv₁ hStore₁ with ⟨S₂, hExt₂, ⟨hLen₂, hCells₂⟩, hv₂⟩
      have hv₁' := valHasType_mono hExt₂ hv₁
      rcases val_ref_canonical hv₁' with ⟨l', hLocEq, hSl⟩
      cases hLocEq
      have hStore₂' : StoreWellTyped S₂ (μ₂.set l v₂) := by
        constructor
        · simp [hLen₂]
        · intro k Tk hSk
          by_cases hk : k = l
          · subst hk
            rw [hSl] at hSk
            cases hSk
            refine ⟨_, ?_, hv₂⟩
            rw [List.getElem?_set_self hLt]
          · rcases hCells₂ k Tk hSk with ⟨val, hμk, hval⟩
            refine ⟨val, ?_, hval⟩
            rw [List.getElem?_set_ne (Ne.symm hk)]
            exact hμk
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂', hv₂⟩
    | sub _ hsub ih =>
      intro hΓEq hSEq heEq
      rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩
      exact ⟨S', hExt, hS', ValHasType.sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

/-- Direct safety corollary: any well-typed `posInt` expression evaluates to a
    strictly positive integer (`> 0`), and every `posInt` cell in the resulting
    store remains strictly positive. -/
theorem posInt_eval_positive
    {env : Env} {μ μ' : Store} {e : Expr} {v : Val} {Γ : Ctx} {S : StoreTy}
    (hTy : HasType Γ S e .posInt)
    (hEnv : EnvWellTyped S Γ env)
    (hStore : StoreWellTyped S μ)
    (hEval : Eval env μ e v μ') :
    (∃ n : Int, v = .vInt n ∧ n > 0) ∧
    (∀ (l : Nat), S[l]? = some .posInt → ∃ m : Int, μ'[l]? = some (.vInt m) ∧ m > 0) := by
  rcases subsumption_preserves_safety hEval hTy hEnv hStore with
    ⟨S', hExt, hStore', hv⟩
  constructor
  · exact val_posInt_canonical hv
  · intro l hl
    rcases hStore'.2 l .posInt (hExt l .posInt hl) with ⟨val, hμ', hval⟩
    rcases val_posInt_canonical hval with ⟨m, rfl, hm⟩
    exact ⟨m, hμ', hm⟩

/-! ## 7. Machine-Checked Counterexample: Why Covariant `Ref` is Unsound -/

/-- Hypothetical *broken* subtyping relation identical to `Sub`, except that
    `ref` is made covariant (`SubUnsound A B → SubUnsound (.ref A) (.ref B)`). -/
inductive SubUnsound : STy → STy → Prop where
  | bot        : ∀ T, SubUnsound .bot T
  | top        : ∀ T, SubUnsound T .top
  | posInt_int : SubUnsound .posInt .int
  | refl       : ∀ T, SubUnsound T T
  | trans      : ∀ {A B C}, SubUnsound A B → SubUnsound B C → SubUnsound A C
  | pair       : ∀ {A₁ A₂ B₁ B₂},
      SubUnsound A₁ A₂ → SubUnsound B₁ B₂ → SubUnsound (.pair A₁ B₁) (.pair A₂ B₂)
  | fn         : ∀ {A₁ A₂ R₁ R₂},
      SubUnsound A₂ A₁ → SubUnsound R₁ R₂ → SubUnsound (.fn A₁ R₁) (.fn A₂ R₂)
  | ref_cov    : ∀ {A B}, SubUnsound A B → SubUnsound (.ref A) (.ref B)

/-- Typing system using the broken `SubUnsound` relation in subsumption. -/
inductive HasTypeUnsound : Ctx → StoreTy → Expr → STy → Prop where
  | var : ∀ {Γ S} {x : Nat} {T},
      Γ[x]? = some T →
      HasTypeUnsound Γ S (.var x) T
  | litInt : ∀ {Γ S n},
      HasTypeUnsound Γ S (.litInt n) .int
  | litPosInt : ∀ {Γ S n},
      n > 0 →
      HasTypeUnsound Γ S (.litInt n) .posInt
  | lam : ∀ {Γ S A body R},
      HasTypeUnsound (A :: Γ) S body R →
      HasTypeUnsound Γ S (.lam A body) (.fn A R)
  | app : ∀ {Γ S e₁ e₂ A R},
      HasTypeUnsound Γ S e₁ (.fn A R) →
      HasTypeUnsound Γ S e₂ A →
      HasTypeUnsound Γ S (.app e₁ e₂) R
  | pair : ∀ {Γ S e₁ e₂ A B},
      HasTypeUnsound Γ S e₁ A →
      HasTypeUnsound Γ S e₂ B →
      HasTypeUnsound Γ S (.pair e₁ e₂) (.pair A B)
  | fst : ∀ {Γ S e A B},
      HasTypeUnsound Γ S e (.pair A B) →
      HasTypeUnsound Γ S (.fst e) A
  | snd : ∀ {Γ S e A B},
      HasTypeUnsound Γ S e (.pair A B) →
      HasTypeUnsound Γ S (.snd e) B
  | loc : ∀ {Γ S} {l : Nat} {T},
      S[l]? = some T →
      HasTypeUnsound Γ S (.loc l) (.ref T)
  | mkRef : ∀ {Γ S e T},
      HasTypeUnsound Γ S e T →
      HasTypeUnsound Γ S (.mkRef e) (.ref T)
  | deref : ∀ {Γ S e T},
      HasTypeUnsound Γ S e (.ref T) →
      HasTypeUnsound Γ S (.deref e) T
  | assign : ∀ {Γ S e₁ e₂ T},
      HasTypeUnsound Γ S e₁ (.ref T) →
      HasTypeUnsound Γ S e₂ T →
      HasTypeUnsound Γ S (.assign e₁ e₂) T
  | sub : ∀ {Γ S e T U},
      HasTypeUnsound Γ S e T →
      SubUnsound T U →
      HasTypeUnsound Γ S e U

/-- Under Gift's sound typing (`HasType`), aliasing a `ref posInt` location as
    `ref int` is strictly rejected. -/
theorem bad_alias_rejected_by_sound_typing :
    ¬ HasType [] [.posInt] (.loc 0) (.ref .int) := by
  intro h
  suffices ∀ {Γ S e T}, HasType Γ S e T →
      Γ = [] → S = [.posInt] → e = .loc 0 → Sub (.ref .posInt) T from
    sub_ref_posInt_int_false (this h rfl rfl rfl)
  intro Γ S e T hTy
  induction hTy with
  | loc hl =>
    intro _ hSEq heEq
    subst hSEq; cases heEq
    simp at hl
    cases hl
    exact Sub.refl (.ref .posInt)
  | sub _ hsub ih =>
    intro hΓEq hSEq heEq
    exact Sub.trans (ih hΓEq hSEq heEq) hsub
  | _ => intro _ _ heEq; cases heEq

/-- **Explicit Counterexample Theorem**:
    If `ref` were covariant (`SubUnsound (.ref .posInt) (.ref .int)`), then:
    1. Starting from a well-typed store `μ₀ = [1]` matching `S₀ = [.posInt]`,
    2. The aliasing attack `(λ (r : Ref<Int>). r := -1) (loc 0)` type-checks
       under `HasTypeUnsound`,
    3. Evaluates to `μ₁ = [-1]` (writing `-1 : Int` through the `Ref<Int>` alias
       of the `Ref<PosInt>` cell at location 0),
    4. Violates `StoreWellTyped S₀ μ₁` and specifically violates the `posInt`
       (`> 0`) store invariant at location 0! -/
theorem covariant_ref_unsound_counterexample :
    let S₀ : StoreTy := [.posInt]
    let μ₀ : Store   := [.vInt 1]
    let e  : Expr    := .app (.lam (.ref .int) (.assign (.var 0) (.litInt (-1)))) (.loc 0)
    let μ₁ : Store   := [.vInt (-1)]
    SubUnsound (.ref .posInt) (.ref .int) ∧
    StoreWellTyped S₀ μ₀ ∧
    HasTypeUnsound [] S₀ e .int ∧
    Eval [] μ₀ e (.vInt (-1)) μ₁ ∧
    ¬ StoreWellTyped S₀ μ₁ ∧
    ¬ (∃ n : Int, μ₁[0]? = some (.vInt n) ∧ n > 0) := by
  dsimp only
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · -- 1. Covariant ref gives `Ref<PosInt> <: Ref<Int>`
    exact SubUnsound.ref_cov SubUnsound.posInt_int
  · -- 2. Initial store `[1]` satisfies `StoreWellTyped [.posInt] [.vInt 1]`
    constructor
    · rfl
    · intro l T hS
      cases l with
      | zero =>
        simp at hS
        cases hS
        exact ⟨.vInt 1, rfl, ValHasType.vPosInt 1 (by omega)⟩
      | succ l' =>
        simp at hS
  · -- 3. Aliasing attack type-checks under `HasTypeUnsound`
    apply HasTypeUnsound.app (A := .ref .int) (R := .int)
    · apply HasTypeUnsound.lam
      apply HasTypeUnsound.assign (T := .int)
      · exact HasTypeUnsound.var rfl
      · exact HasTypeUnsound.litInt
    · apply HasTypeUnsound.sub (T := .ref .posInt)
      · exact HasTypeUnsound.loc rfl
      · exact SubUnsound.ref_cov SubUnsound.posInt_int
  · -- 4. Program evaluates and overwrites cell 0 with `-1`
    apply Eval.app
    · exact Eval.lam
    · exact Eval.loc
    · exact Eval.assign (μ₂ := [.vInt 1]) (l := 0) (v₂ := .vInt (-1))
        (Eval.var rfl) Eval.litInt (by decide)
  · -- 5. Resulting store `[-1]` violates `StoreWellTyped [.posInt] [.vInt (-1)]`
    intro hBad
    rcases hBad.2 0 .posInt rfl with ⟨v, hμ₁, hv⟩
    simp at hμ₁
    cases hμ₁
    rcases val_posInt_canonical hv with ⟨n, hnEq, hpos⟩
    cases hnEq
    omega
  · -- 6. Explicitly violates the `posInt` (`> 0`) store invariant at location 0
    rintro ⟨n, hμ₁, hpos⟩
    simp at hμ₁
    cases hμ₁
    omega

end Gift37

/-! ## 8. Axiom Audit (`#print axioms`) -/

#print axioms Gift37.sub_refl
#print axioms Gift37.sub_trans
#print axioms Gift37.pair_covariant
#print axioms Gift37.fn_contravariant_arg_covariant_ret
#print axioms Gift37.ref_strictly_invariant
#print axioms Gift37.ref_sub_iff
#print axioms Gift37.sub_ref_posInt_int_false
#print axioms Gift37.sub_ref_int_posInt_false
#print axioms Gift37.bad_alias_rejected_by_sound_typing
#print axioms Gift37.covariant_ref_unsound_counterexample
#print axioms Gift37.subsumption_preserves_safety
#print axioms Gift37.posInt_eval_positive
