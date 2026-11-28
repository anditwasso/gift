-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-! Gift37: Subtyping, Variance Soundness (Covariant Pairs, Contravariant Function Input,
    Strictly Invariant Mutable References `Ref<T>`), and Covariant-Ref Unsoundness Counterexample. -/

namespace Gift37

/-! ## 1. Types & Sound Subtyping Relation (`Sub`) -/

inductive STy : Type where
  | top    : STy
  | bot    : STy
  | int    : STy
  | posInt : STy
  | fn     : STy → STy → STy
  | pair   : STy → STy → STy
  | ref    : STy → STy
  deriving DecidableEq, Repr

inductive Sub : STy → STy → Prop where
  | bot        : ∀ T, Sub .bot T
  | top        : ∀ T, Sub T .top
  | posInt_int : Sub .posInt .int
  | refl       : ∀ T, Sub T T
  | trans      : ∀ {A B C}, Sub A B → Sub B C → Sub A C
  | pair       : ∀ {A₁ A₂ B₁ B₂}, Sub A₁ A₂ → Sub B₁ B₂ → Sub (.pair A₁ B₁) (.pair A₂ B₂)
  | fn         : ∀ {A₁ A₂ R₁ R₂}, Sub A₂ A₁ → Sub R₁ R₂ → Sub (.fn A₁ R₁) (.fn A₂ R₂)
  | ref        : ∀ {A B}, A = B → Sub (.ref A) (.ref B)

/-! ### 1.1 Subtyping Inversion Lemmas & Strict Ref Invariance -/

theorem sub_top_left_aux {X Y : STy} (h : Sub X Y) : X = .top → Y = .top := by
  induction h with
  | top _ => intro _; rfl
  | refl _ => intro hX; exact hX
  | trans _ _ ih₁ ih₂ => intro hX; exact ih₂ (ih₁ hX)
  | _ => intro hX; cases hX

theorem sub_bot_right_aux {X Y : STy} (h : Sub X Y) : Y = .bot → X = .bot := by
  induction h with
  | bot _ => intro _; rfl
  | refl _ => intro hY; exact hY
  | trans _ _ ih₁ ih₂ => intro hY; exact ih₁ (ih₂ hY)
  | _ => intro hY; cases hY

theorem sub_bot_right {T : STy} (h : Sub T .bot) : T = .bot := sub_bot_right_aux h rfl

theorem sub_ref_left_aux {X Y : STy} (h : Sub X Y) :
    ∀ A, X = .ref A → Y = .ref A ∨ Y = .top := by
  induction h with
  | top _ => intro _ _; exact .inr rfl
  | refl _ => intro _ hX; exact .inl hX
  | trans _ h₂ ih₁ ih₂ =>
    intro A hX
    rcases ih₁ A hX with hB | hB
    · exact ih₂ A hB
    · exact .inr (sub_top_left_aux h₂ hB)
  | ref hEq => intro _ hX; cases hX; cases hEq; exact .inl rfl
  | _ => intro _ hX; cases hX

/-- Mutable references `Ref<T>` are strictly invariant under `Sub`. -/
theorem ref_strictly_invariant {A B : STy} (h : Sub (.ref A) (.ref B)) : A = B := by
  rcases sub_ref_left_aux h A rfl with hEq | hTop
  · cases hEq; rfl
  · cases hTop

theorem sub_ref_posInt_int_false : ¬ Sub (.ref .posInt) (.ref .int) := by
  intro h; have hEq := ref_strictly_invariant h; cases hEq

theorem sub_ref_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ B, Y = .ref B → X = .ref B ∨ X = .bot := by
  induction h with
  | bot _ => intro _ _; exact .inr rfl
  | refl _ => intro _ hY; exact .inl hY
  | trans h₁ _ ih₁ ih₂ =>
    intro B hY
    rcases ih₂ B hY with hMid | hMid
    · exact ih₁ B hMid
    · exact .inr (sub_bot_right_aux h₁ hMid)
  | ref hEq => intro _ hY; cases hY; cases hEq; exact .inl rfl
  | _ => intro _ hY; cases hY

theorem sub_ref_right {T B : STy} (h : Sub T (.ref B)) : T = .ref B ∨ T = .bot :=
  sub_ref_right_aux h B rfl

theorem sub_posInt_right_aux {X Y : STy} (h : Sub X Y) :
    Y = .posInt → X = .posInt ∨ X = .bot := by
  induction h with
  | bot _ => intro _; exact .inr rfl
  | refl _ => intro hY; exact .inl hY
  | trans h₁ _ ih₁ ih₂ =>
    intro hY
    rcases ih₂ hY with hMid | hMid
    · exact ih₁ hMid
    · exact .inr (sub_bot_right_aux h₁ hMid)
  | _ => intro hY; cases hY

theorem sub_posInt_right {T : STy} (h : Sub T .posInt) : T = .posInt ∨ T = .bot :=
  sub_posInt_right_aux h rfl

theorem sub_pair_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ A B, Y = .pair A B →
      X = .bot ∨ ∃ A' B', X = .pair A' B' ∧ Sub A' A ∧ Sub B' B := by
  induction h with
  | bot _ => intro _ _ _; exact .inl rfl
  | refl _ => intro A B hY; exact .inr ⟨A, B, hY, .refl A, .refl B⟩
  | trans h₁ _ ih₁ ih₂ =>
    intro A B hY
    rcases ih₂ A B hY with hBot | ⟨A₁, B₁, hMid, hA₁, hB₁⟩
    · exact .inl (sub_bot_right_aux h₁ hBot)
    · rcases ih₁ A₁ B₁ hMid with hXBot | ⟨A₂, B₂, hX, hA₂, hB₂⟩
      · exact .inl hXBot
      · exact .inr ⟨A₂, B₂, hX, .trans hA₂ hA₁, .trans hB₂ hB₁⟩
  | pair hA hB => intro _ _ hY; cases hY; exact .inr ⟨_, _, rfl, hA, hB⟩
  | _ => intro _ _ hY; cases hY

theorem sub_pair_right {T A B : STy} (h : Sub T (.pair A B)) :
    T = .bot ∨ ∃ A' B', T = .pair A' B' ∧ Sub A' A ∧ Sub B' B :=
  sub_pair_right_aux h A B rfl

theorem sub_fn_right_aux {X Y : STy} (h : Sub X Y) :
    ∀ A R, Y = .fn A R →
      X = .bot ∨ ∃ A' R', X = .fn A' R' ∧ Sub A A' ∧ Sub R' R := by
  induction h with
  | bot _ => intro _ _ _; exact .inl rfl
  | refl _ => intro A R hY; exact .inr ⟨A, R, hY, .refl A, .refl R⟩
  | trans h₁ _ ih₁ ih₂ =>
    intro A R hY
    rcases ih₂ A R hY with hBot | ⟨A₁, R₁, hMid, hA₁, hR₁⟩
    · exact .inl (sub_bot_right_aux h₁ hBot)
    · rcases ih₁ A₁ R₁ hMid with hXBot | ⟨A₂, R₂, hX, hA₂, hR₂⟩
      · exact .inl hXBot
      · exact .inr ⟨A₂, R₂, hX, .trans hA₁ hA₂, .trans hR₂ hR₁⟩
  | fn hArg hRet => intro _ _ hY; cases hY; exact .inr ⟨_, _, rfl, hArg, hRet⟩
  | _ => intro _ _ hY; cases hY

theorem sub_fn_right {T A R : STy} (h : Sub T (.fn A R)) :
    T = .bot ∨ ∃ A' R', T = .fn A' R' ∧ Sub A A' ∧ Sub R' R :=
  sub_fn_right_aux h A R rfl

/-! ## 2. Store-Passing Expressions, Values, Semantics & Typing -/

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

inductive Eval : Env → Store → Expr → Val → Store → Prop where
  | var : ∀ {env μ} {x : Nat} {v}, env[x]? = some v → Eval env μ (.var x) v μ
  | litInt : ∀ {env μ n}, Eval env μ (.litInt n) (.vInt n) μ
  | lam : ∀ {env μ paramTy body}, Eval env μ (.lam paramTy body) (.vClosure env paramTy body) μ
  | app : ∀ {env μ e₁ e₂ env_c paramTy body μ₁ v₂ μ₂ v₃ μ₃},
      Eval env μ e₁ (.vClosure env_c paramTy body) μ₁ →
      Eval env μ₁ e₂ v₂ μ₂ → Eval (v₂ :: env_c) μ₂ body v₃ μ₃ → Eval env μ (.app e₁ e₂) v₃ μ₃
  | pair : ∀ {env μ e₁ e₂ v₁ μ₁ v₂ μ₂},
      Eval env μ e₁ v₁ μ₁ → Eval env μ₁ e₂ v₂ μ₂ → Eval env μ (.pair e₁ e₂) (.vPair v₁ v₂) μ₂
  | fst : ∀ {env μ e v₁ v₂ μ₁}, Eval env μ e (.vPair v₁ v₂) μ₁ → Eval env μ (.fst e) v₁ μ₁
  | snd : ∀ {env μ e v₁ v₂ μ₁}, Eval env μ e (.vPair v₁ v₂) μ₁ → Eval env μ (.snd e) v₂ μ₁
  | loc : ∀ {env μ l}, Eval env μ (.loc l) (.vLoc l) μ
  | mkRef : ∀ {env μ e v μ₁}, Eval env μ e v μ₁ → Eval env μ (.mkRef e) (.vLoc μ₁.length) (μ₁ ++ [v])
  | deref : ∀ {env μ e} {l : Nat} {μ₁ v}, Eval env μ e (.vLoc l) μ₁ → μ₁[l]? = some v → Eval env μ (.deref e) v μ₁
  | assign : ∀ {env μ e₁ e₂} {l : Nat} {μ₁ v₂ μ₂},
      Eval env μ e₁ (.vLoc l) μ₁ → Eval env μ₁ e₂ v₂ μ₂ → l < μ₂.length →
      Eval env μ (.assign e₁ e₂) v₂ (μ₂.set l v₂)

inductive HasType : Ctx → StoreTy → Expr → STy → Prop where
  | var : ∀ {Γ S} {x : Nat} {T}, Γ[x]? = some T → HasType Γ S (.var x) T
  | litInt : ∀ {Γ S n}, HasType Γ S (.litInt n) .int
  | litPosInt : ∀ {Γ S n}, n > 0 → HasType Γ S (.litInt n) .posInt
  | lam : ∀ {Γ S A body R}, HasType (A :: Γ) S body R → HasType Γ S (.lam A body) (.fn A R)
  | app : ∀ {Γ S e₁ e₂ A R}, HasType Γ S e₁ (.fn A R) → HasType Γ S e₂ A → HasType Γ S (.app e₁ e₂) R
  | pair : ∀ {Γ S e₁ e₂ A B}, HasType Γ S e₁ A → HasType Γ S e₂ B → HasType Γ S (.pair e₁ e₂) (.pair A B)
  | fst : ∀ {Γ S e A B}, HasType Γ S e (.pair A B) → HasType Γ S (.fst e) A
  | snd : ∀ {Γ S e A B}, HasType Γ S e (.pair A B) → HasType Γ S (.snd e) B
  | loc : ∀ {Γ S} {l : Nat} {T}, S[l]? = some T → HasType Γ S (.loc l) (.ref T)
  | mkRef : ∀ {Γ S e T}, HasType Γ S e T → HasType Γ S (.mkRef e) (.ref T)
  | deref : ∀ {Γ S e T}, HasType Γ S e (.ref T) → HasType Γ S (.deref e) T
  | assign : ∀ {Γ S e₁ e₂ T}, HasType Γ S e₁ (.ref T) → HasType Γ S e₂ T → HasType Γ S (.assign e₁ e₂) T
  | sub : ∀ {Γ S e T U}, HasType Γ S e T → Sub T U → HasType Γ S e U

mutual
  inductive ValHasType (S : StoreTy) : Val → STy → Prop where
    | vInt : ∀ n, ValHasType S (.vInt n) .int
    | vPosInt : ∀ n, n > 0 → ValHasType S (.vInt n) .posInt
    | vPair : ∀ {v₁ v₂ A B}, ValHasType S v₁ A → ValHasType S v₂ B → ValHasType S (.vPair v₁ v₂) (.pair A B)
    | vLoc : ∀ {l : Nat} {T}, S[l]? = some T → ValHasType S (.vLoc l) (.ref T)
    | vClosure : ∀ {env Γ paramTy body R},
        EnvWellTyped S Γ env → HasType (paramTy :: Γ) S body R →
        ValHasType S (.vClosure env paramTy body) (.fn paramTy R)
    | sub : ∀ {v T U}, ValHasType S v T → Sub T U → ValHasType S v U

  inductive EnvWellTyped (S : StoreTy) : Ctx → Env → Prop where
    | nil  : EnvWellTyped S [] []
    | cons : ∀ {T Γ v env}, ValHasType S v T → EnvWellTyped S Γ env → EnvWellTyped S (T :: Γ) (v :: env)
end

def StoreTyExt (S₁ S₂ : StoreTy) : Prop := ∀ (l : Nat) (T : STy), S₁[l]? = some T → S₂[l]? = some T
theorem storeTyExt_refl (S : StoreTy) : StoreTyExt S S := fun _ _ h => h
theorem storeTyExt_trans {S₁ S₂ S₃ : StoreTy} (h₁ : StoreTyExt S₁ S₂) (h₂ : StoreTyExt S₂ S₃) :
    StoreTyExt S₁ S₃ := fun l T h => h₂ l T (h₁ l T h)

theorem storeTyExt_append (S : StoreTy) (T : STy) : StoreTyExt S (S ++ [T]) := by
  intro l U h
  have hlt : l < S.length := by
    cases hget : S[l]? with
    | none => rw [hget] at h; cases h
    | some _ =>
      by_cases hlt' : l < S.length
      · exact hlt'
      · rw [List.getElem?_eq_none (Nat.le_of_not_lt hlt')] at hget; cases hget
  rw [List.getElem?_append_left hlt]; exact h

def StoreWellTyped (S : StoreTy) (μ : Store) : Prop :=
  μ.length = S.length ∧ ∀ (l : Nat) (T : STy), S[l]? = some T → ∃ v, μ[l]? = some v ∧ ValHasType S v T

/-! ## 3. Monotonicity & Canonical Forms -/

theorem hasType_mono {Γ S₁ S₂ e T} (hExt : StoreTyExt S₁ S₂) (hTy : HasType Γ S₁ e T) :
    HasType Γ S₂ e T := by
  induction hTy with
  | var h => exact .var h
  | litInt => exact .litInt
  | litPosInt hpos => exact .litPosInt hpos
  | lam _ ih => exact .lam (ih hExt)
  | app _ _ ih₁ ih₂ => exact .app (ih₁ hExt) (ih₂ hExt)
  | pair _ _ ih₁ ih₂ => exact .pair (ih₁ hExt) (ih₂ hExt)
  | fst _ ih => exact .fst (ih hExt)
  | snd _ ih => exact .snd (ih hExt)
  | loc h => exact .loc (hExt _ _ h)
  | mkRef _ ih => exact .mkRef (ih hExt)
  | deref _ ih => exact .deref (ih hExt)
  | assign _ _ ih₁ ih₂ => exact .assign (ih₁ hExt) (ih₂ hExt)
  | sub _ hsub ih => exact .sub (ih hExt) hsub

mutual
  theorem valHasType_mono {S₁ S₂ : StoreTy} (hExt : StoreTyExt S₁ S₂)
      {v : Val} {T : STy} (h : ValHasType S₁ v T) : ValHasType S₂ v T :=
    match h with
    | .vInt n => .vInt n
    | .vPosInt n hpos => .vPosInt n hpos
    | .vPair h₁ h₂ => .vPair (valHasType_mono hExt h₁) (valHasType_mono hExt h₂)
    | .vLoc hl => .vLoc (hExt _ _ hl)
    | .vClosure henv hbody => .vClosure (envWellTyped_mono hExt henv) (hasType_mono hExt hbody)
    | .sub h₁ hsub => .sub (valHasType_mono hExt h₁) hsub

  theorem envWellTyped_mono {S₁ S₂ : StoreTy} (hExt : StoreTyExt S₁ S₂)
      {Γ : Ctx} {env : Env} (h : EnvWellTyped S₁ Γ env) : EnvWellTyped S₂ Γ env :=
    match h with
    | .nil => .nil
    | .cons hv henv => .cons (valHasType_mono hExt hv) (envWellTyped_mono hExt henv)
end

theorem env_lookup_wellTyped {S : StoreTy} {Γ : Ctx} {env : Env} {x : Nat} {T : STy} {v : Val}
    (hEnv : EnvWellTyped S Γ env) (hΓ : Γ[x]? = some T) (hE : env[x]? = some v) :
    ValHasType S v T :=
  match hEnv, x with
  | .nil, _ => by simp at hΓ
  | .cons hv _, 0 => by simp at hΓ hE; cases hΓ; cases hE; exact hv
  | .cons _ henv, _ + 1 => by simp at hΓ hE; exact env_lookup_wellTyped henv hΓ hE

theorem val_bot_absurd_aux {S : StoreTy} {v : Val} {T : STy} (h : ValHasType S v T) : T = .bot → False :=
  match h with
  | .sub h₁ hsub => fun hT => by cases hT; exact val_bot_absurd_aux h₁ (sub_bot_right hsub)
  | .vInt _ => fun hT => nomatch hT
  | .vPosInt _ _ => fun hT => nomatch hT
  | .vPair _ _ => fun hT => nomatch hT
  | .vLoc _ => fun hT => nomatch hT
  | .vClosure _ _ => fun hT => nomatch hT

theorem val_bot_absurd {S : StoreTy} {v : Val} (h : ValHasType S v .bot) : False := val_bot_absurd_aux h rfl

theorem val_posInt_canonical_aux {S : StoreTy} {v : Val} {T : STy}
    (h : ValHasType S v T) : T = .posInt → ∃ n : Int, v = .vInt n ∧ n > 0 :=
  match h with
  | .vPosInt n hpos => fun _ => ⟨n, rfl, hpos⟩
  | .sub h₁ hsub => fun hT => by
      cases hT
      rcases sub_posInt_right hsub with hPos | hBot
      · exact val_posInt_canonical_aux h₁ hPos
      · cases hBot; exact False.elim (val_bot_absurd h₁)
  | .vInt _ => fun hT => nomatch hT
  | .vPair _ _ => fun hT => nomatch hT
  | .vLoc _ => fun hT => nomatch hT
  | .vClosure _ _ => fun hT => nomatch hT

theorem val_posInt_canonical {S : StoreTy} {v : Val} (h : ValHasType S v .posInt) :
    ∃ n : Int, v = .vInt n ∧ n > 0 := val_posInt_canonical_aux h rfl

theorem val_ref_canonical_aux {S : StoreTy} {v : Val} {T : STy} (h : ValHasType S v T) :
    ∀ A, T = .ref A → ∃ l : Nat, v = .vLoc l ∧ S[l]? = some A :=
  match h with
  | .vLoc hl => fun _ hT => by cases hT; exact ⟨_, rfl, hl⟩
  | .sub h₁ hsub => fun A hT => by
      cases hT
      rcases sub_ref_right hsub with hRef | hBot
      · exact val_ref_canonical_aux h₁ A hRef
      · cases hBot; exact False.elim (val_bot_absurd h₁)
  | .vInt _ => fun _ hT => nomatch hT
  | .vPosInt _ _ => fun _ hT => nomatch hT
  | .vPair _ _ => fun _ hT => nomatch hT
  | .vClosure _ _ => fun _ hT => nomatch hT

theorem val_ref_canonical {S : StoreTy} {v : Val} {A : STy} (h : ValHasType S v (.ref A)) :
    ∃ l : Nat, v = .vLoc l ∧ S[l]? = some A := val_ref_canonical_aux h A rfl

theorem val_pair_canonical_aux {S : StoreTy} {v : Val} {T : STy} (h : ValHasType S v T) :
    ∀ A B, T = .pair A B → ∃ v₁ v₂, v = .vPair v₁ v₂ ∧ ValHasType S v₁ A ∧ ValHasType S v₂ B :=
  match h with
  | .vPair hv₁ hv₂ => fun _ _ hT => by cases hT; exact ⟨_, _, rfl, hv₁, hv₂⟩
  | .sub h₁ hsub => fun A B hT => by
      cases hT
      rcases sub_pair_right hsub with hBot | ⟨A', B', hEq, hA, hB⟩
      · cases hBot; exact False.elim (val_bot_absurd h₁)
      · rcases val_pair_canonical_aux h₁ A' B' hEq with ⟨v₁, v₂, hv, hv₁, hv₂⟩
        exact ⟨v₁, v₂, hv, .sub hv₁ hA, .sub hv₂ hB⟩
  | .vInt _ => fun _ _ hT => nomatch hT
  | .vPosInt _ _ => fun _ _ hT => nomatch hT
  | .vLoc _ => fun _ _ hT => nomatch hT
  | .vClosure _ _ => fun _ _ hT => nomatch hT

theorem val_pair_canonical {S : StoreTy} {v : Val} {A B : STy} (h : ValHasType S v (.pair A B)) :
    ∃ v₁ v₂, v = .vPair v₁ v₂ ∧ ValHasType S v₁ A ∧ ValHasType S v₂ B :=
  val_pair_canonical_aux h A B rfl

theorem val_fn_canonical_aux {S : StoreTy} {v : Val} {T : STy} (h : ValHasType S v T) :
    ∀ A R, T = .fn A R →
      ∃ env Γ paramTy body R',
        v = .vClosure env paramTy body ∧ EnvWellTyped S Γ env ∧
        HasType (paramTy :: Γ) S body R' ∧ Sub A paramTy ∧ Sub R' R :=
  match h with
  | .vClosure henv hbody => fun _ _ hT => by
      cases hT; exact ⟨_, _, _, _, _, rfl, henv, hbody, .refl _, .refl _⟩
  | .sub h₁ hsub => fun A R hT => by
      cases hT
      rcases sub_fn_right hsub with hBot | ⟨A', R', hEq, hA, hR⟩
      · cases hBot; exact False.elim (val_bot_absurd h₁)
      · rcases val_fn_canonical_aux h₁ A' R' hEq with ⟨env, Γ, paramTy, body, R'', hv, henv, hbody, hA', hR'⟩
        exact ⟨env, Γ, paramTy, body, R'', hv, henv, hbody, .trans hA hA', .trans hR' hR⟩
  | .vInt _ => fun _ _ hT => nomatch hT
  | .vPosInt _ _ => fun _ _ hT => nomatch hT
  | .vPair _ _ => fun _ _ hT => nomatch hT
  | .vLoc _ => fun _ _ hT => nomatch hT

theorem val_fn_canonical {S : StoreTy} {v : Val} {A R : STy} (h : ValHasType S v (.fn A R)) :
    ∃ env Γ paramTy body R',
      v = .vClosure env paramTy body ∧ EnvWellTyped S Γ env ∧
      HasType (paramTy :: Γ) S body R' ∧ Sub A paramTy ∧ Sub R' R :=
  val_fn_canonical_aux h A R rfl

/-! ## 4. Main Soundness Theorem: `subsumption_preserves_safety` -/

/-- Evaluation of any well-typed expression (including subsumption) preserves store typing. -/
theorem subsumption_preserves_safety
    {env : Env} {μ μ' : Store} {e : Expr} {v : Val} (hEval : Eval env μ e v μ') :
    ∀ {Γ S T}, HasType Γ S e T → EnvWellTyped S Γ env → StoreWellTyped S μ →
      ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' μ' ∧ ValHasType S' v T := by
  induction hEval with
  | var hLookup =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .var _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | var hΓ => intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq; exact ⟨_, storeTyExt_refl _, hStore, env_lookup_wellTyped hEnv hΓ hLookup⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | litInt =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .litInt _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | litInt => intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq; exact ⟨_, storeTyExt_refl _, hStore, .vInt _⟩
    | litPosInt hpos => intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq; exact ⟨_, storeTyExt_refl _, hStore, .vPosInt _ hpos⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | lam =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .lam _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | lam hbody => intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq; exact ⟨_, storeTyExt_refl _, hStore, .vClosure hEnv hbody⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | app _ _ _ ih₁ ih₂ ihBody =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .app _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | app hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      rcases ih₂ (hasType_mono hExt₁ hTy₂) (envWellTyped_mono hExt₁ hEnv) hStore₁ with ⟨S₂, hExt₂, hStore₂, hv₂⟩
      rcases val_fn_canonical (valHasType_mono hExt₂ hv₁) with ⟨_, _, _, _, _, hClosEq, hEnvC, hBodyTy, hSubArg, hSubRet⟩
      cases hClosEq
      rcases ihBody hBodyTy (.cons (.sub hv₂ hSubArg) hEnvC) hStore₂ with ⟨S₃, hExt₃, hStore₃, hv₃⟩
      exact ⟨S₃, storeTyExt_trans hExt₁ (storeTyExt_trans hExt₂ hExt₃), hStore₃, .sub hv₃ hSubRet⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | pair _ _ ih₁ ih₂ =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .pair _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | pair hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      rcases ih₂ (hasType_mono hExt₁ hTy₂) (envWellTyped_mono hExt₁ hEnv) hStore₁ with ⟨S₂, hExt₂, hStore₂, hv₂⟩
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂, .vPair (valHasType_mono hExt₂ hv₁) hv₂⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | fst _ ihP =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .fst _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | fst hTyP =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ihP hTyP hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvP⟩
      rcases val_pair_canonical hvP with ⟨_, _, hEq, hv₁, _⟩
      cases hEq; exact ⟨S₁, hExt₁, hStore₁, hv₁⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | snd _ ihP =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .snd _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | snd hTyP =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ihP hTyP hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvP⟩
      rcases val_pair_canonical hvP with ⟨_, _, hEq, _, hv₂⟩
      cases hEq; exact ⟨S₁, hExt₁, hStore₁, hv₂⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | loc =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .loc _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | loc hLoc => intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq; exact ⟨_, storeTyExt_refl _, hStore, .vLoc hLoc⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | @mkRef _ _ _ v_alloc μ₁ _ ihE =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .mkRef _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | @mkRef _ _ _ Tcell hTyE =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ihE hTyE hEnv hStore with ⟨S₁, hExt₁, ⟨hLen₁, hCells₁⟩, hv⟩
      let S₂ : StoreTy := S₁ ++ [Tcell]
      have hExt₂ : StoreTyExt S₁ S₂ := storeTyExt_append S₁ Tcell
      have hStore₂ : StoreWellTyped S₂ (μ₁ ++ [v_alloc]) := by
        refine ⟨by simp [S₂, hLen₁], fun l' T' hS₂ => ?_⟩
        by_cases hlt : l' < S₁.length
        · rw [List.getElem?_append_left hlt] at hS₂
          rcases hCells₁ l' T' hS₂ with ⟨val, hμ₁, hval⟩
          have hltμ : l' < μ₁.length := by omega
          exact ⟨val, by rw [List.getElem?_append_left hltμ]; exact hμ₁, valHasType_mono hExt₂ hval⟩
        · rw [List.getElem?_append_right (Nat.le_of_not_lt hlt)] at hS₂
          cases hdiff : l' - S₁.length with
          | zero =>
            have hlEq : l' = S₁.length := by omega
            subst hlEq; simp at hS₂; cases hS₂
            exact ⟨v_alloc, by rw [← hLen₁, List.getElem?_append_right (Nat.le_refl _)]; simp, valHasType_mono hExt₂ hv⟩
          | succ _ => rw [hdiff] at hS₂; simp at hS₂
      have hNewLoc : S₂[μ₁.length]? = some Tcell := by rw [hLen₁, List.getElem?_append_right (Nat.le_refl _)]; simp
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂, .vLoc hNewLoc⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | @deref _ _ _ l _ _ _ hRead ihE =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .deref _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | deref hTyE =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ihE hTyE hEnv hStore with ⟨S₁, hExt₁, hStore₁, hvLoc⟩
      rcases val_ref_canonical hvLoc with ⟨_, hLocEq, hSl⟩; cases hLocEq
      rcases hStore₁.2 l _ hSl with ⟨_, hμl, hval⟩
      rw [hRead] at hμl; cases hμl; exact ⟨S₁, hExt₁, hStore₁, hval⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq
  | @assign _ _ _ _ l _ v₂ μ₂ _ _ hLt ih₁ ih₂ =>
    intro Γ S T hTy hEnv hStore
    suffices ∀ {Γ₀ S₀ e₀ T₀}, HasType Γ₀ S₀ e₀ T₀ → Γ₀ = Γ → S₀ = S → e₀ = .assign _ _ →
        ∃ S', StoreTyExt S S' ∧ StoreWellTyped S' _ ∧ ValHasType S' _ T₀ from this hTy rfl rfl rfl
    intro Γ₀ S₀ e₀ T₀ hTy'
    induction hTy' with
    | assign hTy₁ hTy₂ =>
      intro hΓEq hSEq heEq; subst hΓEq; subst hSEq; cases heEq
      rcases ih₁ hTy₁ hEnv hStore with ⟨S₁, hExt₁, hStore₁, hv₁⟩
      rcases ih₂ (hasType_mono hExt₁ hTy₂) (envWellTyped_mono hExt₁ hEnv) hStore₁ with ⟨S₂, hExt₂, ⟨hLen₂, hCells₂⟩, hv₂⟩
      rcases val_ref_canonical (valHasType_mono hExt₂ hv₁) with ⟨_, hLocEq, hSl⟩; cases hLocEq
      have hStore₂' : StoreWellTyped S₂ (μ₂.set l v₂) := by
        refine ⟨by simp [hLen₂], fun k Tk hSk => ?_⟩
        by_cases hk : k = l
        · subst hk; rw [hSl] at hSk; cases hSk; exact ⟨_, by rw [List.getElem?_set_self hLt], hv₂⟩
        · rcases hCells₂ k Tk hSk with ⟨val, hμk, hval⟩
          exact ⟨val, by rw [List.getElem?_set_ne (Ne.symm hk)]; exact hμk, hval⟩
      exact ⟨S₂, storeTyExt_trans hExt₁ hExt₂, hStore₂', hv₂⟩
    | sub _ hsub ih => intro hΓEq hSEq heEq; rcases ih hΓEq hSEq heEq with ⟨S', hExt, hS', hv⟩; exact ⟨S', hExt, hS', .sub hv hsub⟩
    | _ => intro _ _ heEq; cases heEq

/-- Any well-typed `posInt` expression evaluates to `> 0` and preserves all `posInt` store cells. -/
theorem posInt_eval_positive
    {env : Env} {μ μ' : Store} {e : Expr} {v : Val} {Γ : Ctx} {S : StoreTy}
    (hTy : HasType Γ S e .posInt) (hEnv : EnvWellTyped S Γ env)
    (hStore : StoreWellTyped S μ) (hEval : Eval env μ e v μ') :
    (∃ n : Int, v = .vInt n ∧ n > 0) ∧
    (∀ (l : Nat), S[l]? = some .posInt → ∃ m : Int, μ'[l]? = some (.vInt m) ∧ m > 0) := by
  rcases subsumption_preserves_safety hEval hTy hEnv hStore with ⟨S', hExt, hStore', hv⟩
  refine ⟨val_posInt_canonical hv, fun l hl => ?_⟩
  rcases hStore'.2 l .posInt (hExt l .posInt hl) with ⟨_, hμ', hval⟩
  rcases val_posInt_canonical hval with ⟨m, rfl, hm⟩
  exact ⟨m, hμ', hm⟩

/-! ## 5. Machine-Checked Counterexample: Why Covariant `Ref` is Unsound -/

inductive SubUnsound : STy → STy → Prop where
  | bot        : ∀ T, SubUnsound .bot T
  | top        : ∀ T, SubUnsound T .top
  | posInt_int : SubUnsound .posInt .int
  | refl       : ∀ T, SubUnsound T T
  | trans      : ∀ {A B C}, SubUnsound A B → SubUnsound B C → SubUnsound A C
  | pair       : ∀ {A₁ A₂ B₁ B₂}, SubUnsound A₁ A₂ → SubUnsound B₁ B₂ → SubUnsound (.pair A₁ B₁) (.pair A₂ B₂)
  | fn         : ∀ {A₁ A₂ R₁ R₂}, SubUnsound A₂ A₁ → SubUnsound R₁ R₂ → SubUnsound (.fn A₁ R₁) (.fn A₂ R₂)
  | ref_cov    : ∀ {A B}, SubUnsound A B → SubUnsound (.ref A) (.ref B)

inductive HasTypeUnsound : Ctx → StoreTy → Expr → STy → Prop where
  | var : ∀ {Γ S} {x : Nat} {T}, Γ[x]? = some T → HasTypeUnsound Γ S (.var x) T
  | litInt : ∀ {Γ S n}, HasTypeUnsound Γ S (.litInt n) .int
  | litPosInt : ∀ {Γ S n}, n > 0 → HasTypeUnsound Γ S (.litInt n) .posInt
  | lam : ∀ {Γ S A body R}, HasTypeUnsound (A :: Γ) S body R → HasTypeUnsound Γ S (.lam A body) (.fn A R)
  | app : ∀ {Γ S e₁ e₂ A R}, HasTypeUnsound Γ S e₁ (.fn A R) → HasTypeUnsound Γ S e₂ A → HasTypeUnsound Γ S (.app e₁ e₂) R
  | pair : ∀ {Γ S e₁ e₂ A B}, HasTypeUnsound Γ S e₁ A → HasTypeUnsound Γ S e₂ B → HasTypeUnsound Γ S (.pair e₁ e₂) (.pair A B)
  | fst : ∀ {Γ S e A B}, HasTypeUnsound Γ S e (.pair A B) → HasTypeUnsound Γ S (.fst e) A
  | snd : ∀ {Γ S e A B}, HasTypeUnsound Γ S e (.pair A B) → HasTypeUnsound Γ S (.snd e) B
  | loc : ∀ {Γ S} {l : Nat} {T}, S[l]? = some T → HasTypeUnsound Γ S (.loc l) (.ref T)
  | mkRef : ∀ {Γ S e T}, HasTypeUnsound Γ S e T → HasTypeUnsound Γ S (.mkRef e) (.ref T)
  | deref : ∀ {Γ S e T}, HasTypeUnsound Γ S e (.ref T) → HasTypeUnsound Γ S (.deref e) T
  | assign : ∀ {Γ S e₁ e₂ T}, HasTypeUnsound Γ S e₁ (.ref T) → HasTypeUnsound Γ S e₂ T → HasTypeUnsound Γ S (.assign e₁ e₂) T
  | sub : ∀ {Γ S e T U}, HasTypeUnsound Γ S e T → SubUnsound T U → HasTypeUnsound Γ S e U

/-- Under sound typing (`HasType`), aliasing a `ref posInt` location as `ref int` is rejected. -/
theorem bad_alias_rejected_by_sound_typing : ¬ HasType [] [.posInt] (.loc 0) (.ref .int) := by
  intro h
  suffices ∀ {Γ S e T}, HasType Γ S e T → Γ = [] → S = [.posInt] → e = .loc 0 → Sub (.ref .posInt) T from
    sub_ref_posInt_int_false (this h rfl rfl rfl)
  intro Γ S e T hTy
  induction hTy with
  | loc hl => intro _ hSEq heEq; subst hSEq; cases heEq; simp at hl; cases hl; exact .refl _
  | sub _ hsub ih => intro hΓEq hSEq heEq; exact .trans (ih hΓEq hSEq heEq) hsub
  | _ => intro _ _ heEq; cases heEq

/-- Covariant `Ref` counterexample: `(λ (r : Ref<Int>). r := -1) (loc 0)` breaks `posInt` store safety. -/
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
  refine ⟨.ref_cov .posInt_int, ?_, ?_, ?_, ?_, ?_⟩
  · refine ⟨rfl, fun l T hS => ?_⟩
    cases l with
    | zero => simp at hS; cases hS; exact ⟨.vInt 1, rfl, .vPosInt 1 (by omega)⟩
    | succ _ => simp at hS
  · exact .app (A := .ref .int) (R := .int)
      (.lam (.assign (T := .int) (.var rfl) .litInt))
      (.sub (T := .ref .posInt) (.loc rfl) (.ref_cov .posInt_int))
  · exact .app .lam .loc (.assign (μ₂ := [.vInt 1]) (l := 0) (v₂ := .vInt (-1)) (.var rfl) .litInt (by decide))
  · intro hBad
    rcases hBad.2 0 .posInt rfl with ⟨_, hμ₁, hv⟩; simp at hμ₁; cases hμ₁
    rcases val_posInt_canonical hv with ⟨_, hnEq, hpos⟩; cases hnEq; omega
  · rintro ⟨_, hμ₁, hpos⟩; simp at hμ₁; cases hμ₁; omega

end Gift37
