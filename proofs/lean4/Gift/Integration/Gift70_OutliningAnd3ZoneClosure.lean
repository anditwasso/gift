-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @spec(SPEC-APEX-RUST0)
-- @discipline(SystemsAndMemory) @axis(SecurityAndIsolation)

/-!
# Gift Formal Verification Suite — Module 70
Outlining Correctness & 3-Zone Acyclic Trust Closure:
1. Semantic preservation of SEME outlining (`outline_preserves_eval`)
2. Deterministic, traversal-order-independent, injective naming (`naming_deterministic_and_injective`)
3. Zone A invariance under Zone C adapter swap (`zone_a_invariant_under_adapter_swap`)
4. Flat acyclic outlining stack bound preservation (`outline_stack_bound_preserved`)
5. GFTSPAN1/GFTSPAN2 origin trace roundtrip (`gftspan1_trace_roundtrip`)
-/

set_option autoImplicit false

namespace Gift.OutliningAnd3ZoneClosure

/-! ## 1. Layered Syntax & SEME Outlining Semantic Preservation -/

abbrev VarId := Nat
abbrev FnId := Nat
abbrev Env := VarId → Nat

def zeroEnv : Env := fun _ => 0

def envUpdate (env : Env) (x : VarId) (v : Nat) : Env :=
  fun y => if y = x then v else env y

inductive BaseExpr where
  | lit (v : Nat) : BaseExpr
  | var (x : VarId) : BaseExpr
  | add (a b : BaseExpr) : BaseExpr
  | ifPos (cond thn els : BaseExpr) : BaseExpr
  | letBind (x : VarId) (rhs body : BaseExpr) : BaseExpr
  deriving DecidableEq, Repr

def evalBase (env : Env) : BaseExpr → Nat
  | .lit v => v
  | .var x => env x
  | .add a b => evalBase env a + evalBase env b
  | .ifPos cond thn els =>
      if evalBase env cond = 0 then evalBase env els else evalBase env thn
  | .letBind x rhs body =>
      evalBase (envUpdate env x (evalBase env rhs)) body

def UsesOnly (allowed : List VarId) : BaseExpr → Prop
  | .lit _ => True
  | .var x => x ∈ allowed
  | .add a b => UsesOnly allowed a ∧ UsesOnly allowed b
  | .ifPos cond thn els =>
      UsesOnly allowed cond ∧ UsesOnly allowed thn ∧ UsesOnly allowed els
  | .letBind x rhs body =>
      UsesOnly allowed rhs ∧ UsesOnly (x :: allowed) body

theorem evalBase_env_agree (e : BaseExpr) :
    ∀ (allowed : List VarId) (env1 env2 : Env),
      UsesOnly allowed e →
      (∀ x, x ∈ allowed → env1 x = env2 x) →
      evalBase env1 e = evalBase env2 e := by
  induction e with
  | lit _ =>
    intro _ _ _ _ _
    rfl
  | var x =>
    intro allowed env1 env2 hUse hAgree
    exact hAgree x hUse
  | add _ _ ihA ihB =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hA, hB⟩
    simp only [evalBase]
    rw [ihA allowed env1 env2 hA hAgree, ihB allowed env1 env2 hB hAgree]
  | ifPos _ _ _ ihC ihT ihE =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hC, hT, hE⟩
    simp only [evalBase]
    rw [ihC allowed env1 env2 hC hAgree,
        ihT allowed env1 env2 hT hAgree,
        ihE allowed env1 env2 hE hAgree]
  | letBind x rhs _ ihR ihB =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hR, hB⟩
    simp only [evalBase]
    have hRhs : evalBase env1 rhs = evalBase env2 rhs :=
      ihR allowed env1 env2 hR hAgree
    rw [hRhs]
    apply ihB (x :: allowed) (envUpdate env1 x (evalBase env2 rhs))
      (envUpdate env2 x (evalBase env2 rhs)) hB
    intro y hy
    simp only [envUpdate]
    split
    · rfl
    · next hne =>
      rcases List.mem_cons.mp hy with hEq | hTail
      · exact absurd hEq hne
      · exact hAgree y hTail

inductive Expr where
  | base (e : BaseExpr) : Expr
  | seq (x : VarId) (rhs body : Expr) : Expr
  | add (a b : Expr) : Expr
  | ifPos (cond thn els : Expr) : Expr
  | call (fid : FnId) (args : List BaseExpr) : Expr
  deriving DecidableEq, Repr

structure FnDef where
  fid : FnId
  params : List VarId
  body : BaseExpr
  deriving DecidableEq, Repr

structure Program where
  fns : List FnDef
  main : Expr
  deriving DecidableEq, Repr

def lookupFn : List FnDef → FnId → Option FnDef
  | [], _ => none
  | d :: ds, fid => if d.fid = fid then some d else lookupFn ds fid

def bindParams : List VarId → List Nat → Env → Env
  | [], _, base => base
  | _ :: _, [], base => base
  | p :: ps, v :: vs, base => envUpdate (bindParams ps vs base) p v

def evalExpr (fns : List FnDef) (env : Env) : Expr → Nat
  | .base e => evalBase env e
  | .seq x rhs body =>
      let v := evalExpr fns env rhs
      evalExpr fns (envUpdate env x v) body
  | .add a b => evalExpr fns env a + evalExpr fns env b
  | .ifPos cond thn els =>
      if evalExpr fns env cond = 0 then evalExpr fns env els else evalExpr fns env thn
  | .call fid args =>
      match lookupFn fns fid with
      | none => 0
      | some d =>
          let argVals := args.map (evalBase env)
          evalBase (bindParams d.params argVals zeroEnv) d.body

theorem map_var_evalBase (params : List VarId) (env : Env) :
    (params.map BaseExpr.var).map (evalBase env) = params.map env := by
  induction params with
  | nil =>
    rfl
  | cons _ _ ih =>
    simp only [List.map_cons, evalBase]
    rw [ih]

theorem bindParams_agree (params : List VarId) (env base : Env) :
    ∀ x, x ∈ params → bindParams params (params.map env) base x = env x := by
  induction params with
  | nil =>
    intro _ hx
    cases hx
  | cons _ _ ih =>
    intro x hx
    simp only [List.map_cons, bindParams, envUpdate]
    split
    · next heq => rw [heq]
    · next hne =>
      rcases List.mem_cons.mp hx with hHead | hTail
      · exact absurd hHead hne
      · exact ih x hTail

inductive Ctx where
  | hole : Ctx
  | seqL (x : VarId) (rhs : Ctx) (body : Expr) : Ctx
  | seqR (x : VarId) (rhs : Expr) (body : Ctx) : Ctx
  | addL (a : Ctx) (b : Expr) : Ctx
  | addR (a : Expr) (b : Ctx) : Ctx
  | ifCond (cond : Ctx) (thn els : Expr) : Ctx
  | ifThn (cond : Expr) (thn : Ctx) (els : Expr) : Ctx
  | ifEls (cond thn : Expr) (els : Ctx) : Ctx
  deriving DecidableEq, Repr

def Ctx.plug : Ctx → Expr → Expr
  | .hole, e => e
  | .seqL x rhs body, e => .seq x (Ctx.plug rhs e) body
  | .seqR x rhs body, e => .seq x rhs (Ctx.plug body e)
  | .addL a b, e => .add (Ctx.plug a e) b
  | .addR a b, e => .add a (Ctx.plug b e)
  | .ifCond c t f, e => .ifPos (Ctx.plug c e) t f
  | .ifThn c t f, e => .ifPos c (Ctx.plug t e) f
  | .ifEls c t f, e => .ifPos c t (Ctx.plug f e)

def ExprCallsAgree (fns1 fns2 : List FnDef) : Expr → Prop
  | .base _ => True
  | .seq _ rhs body => ExprCallsAgree fns1 fns2 rhs ∧ ExprCallsAgree fns1 fns2 body
  | .add a b => ExprCallsAgree fns1 fns2 a ∧ ExprCallsAgree fns1 fns2 b
  | .ifPos c t f =>
      ExprCallsAgree fns1 fns2 c ∧ ExprCallsAgree fns1 fns2 t ∧ ExprCallsAgree fns1 fns2 f
  | .call fid _ => lookupFn fns1 fid = lookupFn fns2 fid

def CtxCallsAgree (fns1 fns2 : List FnDef) : Ctx → Prop
  | .hole => True
  | .seqL _ rhs body => CtxCallsAgree fns1 fns2 rhs ∧ ExprCallsAgree fns1 fns2 body
  | .seqR _ rhs body => ExprCallsAgree fns1 fns2 rhs ∧ CtxCallsAgree fns1 fns2 body
  | .addL a b => CtxCallsAgree fns1 fns2 a ∧ ExprCallsAgree fns1 fns2 b
  | .addR a b => ExprCallsAgree fns1 fns2 a ∧ CtxCallsAgree fns1 fns2 b
  | .ifCond c t f =>
      CtxCallsAgree fns1 fns2 c ∧ ExprCallsAgree fns1 fns2 t ∧ ExprCallsAgree fns1 fns2 f
  | .ifThn c t f =>
      ExprCallsAgree fns1 fns2 c ∧ CtxCallsAgree fns1 fns2 t ∧ ExprCallsAgree fns1 fns2 f
  | .ifEls c t f =>
      ExprCallsAgree fns1 fns2 c ∧ ExprCallsAgree fns1 fns2 t ∧ CtxCallsAgree fns1 fns2 f

def ExprCallsIn (fns : List FnDef) : Expr → Prop
  | .base _ => True
  | .seq _ rhs body => ExprCallsIn fns rhs ∧ ExprCallsIn fns body
  | .add a b => ExprCallsIn fns a ∧ ExprCallsIn fns b
  | .ifPos c t f => ExprCallsIn fns c ∧ ExprCallsIn fns t ∧ ExprCallsIn fns f
  | .call fid _ => ∃ d ∈ fns, d.fid = fid

def CtxCallsIn (fns : List FnDef) : Ctx → Prop
  | .hole => True
  | .seqL _ rhs body => CtxCallsIn fns rhs ∧ ExprCallsIn fns body
  | .seqR _ rhs body => ExprCallsIn fns rhs ∧ CtxCallsIn fns body
  | .addL a b => CtxCallsIn fns a ∧ ExprCallsIn fns b
  | .addR a b => ExprCallsIn fns a ∧ CtxCallsIn fns b
  | .ifCond c t f => CtxCallsIn fns c ∧ ExprCallsIn fns t ∧ ExprCallsIn fns f
  | .ifThn c t f => ExprCallsIn fns c ∧ CtxCallsIn fns t ∧ ExprCallsIn fns f
  | .ifEls c t f => ExprCallsIn fns c ∧ ExprCallsIn fns t ∧ CtxCallsIn fns f

theorem lookupFn_cons_ne (newFn : FnDef) (fns : List FnDef) (fid : FnId)
    (hne : newFn.fid ≠ fid) :
    lookupFn (newFn :: fns) fid = lookupFn fns fid := by
  simp only [lookupFn]
  split
  · next heq => exact absurd heq hne
  · rfl

theorem exprCallsIn_agree (newFn : FnDef) (fns : List FnDef)
    (hFresh : ∀ d ∈ fns, d.fid ≠ newFn.fid) (e : Expr) (hIn : ExprCallsIn fns e) :
    ExprCallsAgree (newFn :: fns) fns e := by
  induction e with
  | base _ => trivial
  | seq _ _ _ ihR ihB => exact ⟨ihR hIn.1, ihB hIn.2⟩
  | add _ _ ihA ihB => exact ⟨ihA hIn.1, ihB hIn.2⟩
  | ifPos _ _ _ ihC ihT ihF => exact ⟨ihC hIn.1, ihT hIn.2.1, ihF hIn.2.2⟩
  | call fid _ =>
    rcases hIn with ⟨d, hdMem, hdFid⟩
    have hNe : newFn.fid ≠ fid := by
      rw [← hdFid]
      exact fun heq => hFresh d hdMem heq.symm
    exact lookupFn_cons_ne newFn fns fid hNe

theorem ctxCallsIn_agree (newFn : FnDef) (fns : List FnDef)
    (hFresh : ∀ d ∈ fns, d.fid ≠ newFn.fid) (ctx : Ctx) (hIn : CtxCallsIn fns ctx) :
    CtxCallsAgree (newFn :: fns) fns ctx := by
  induction ctx with
  | hole => trivial
  | seqL _ _ body ih =>
    exact ⟨ih hIn.1, exprCallsIn_agree newFn fns hFresh body hIn.2⟩
  | seqR _ rhs _ ih =>
    exact ⟨exprCallsIn_agree newFn fns hFresh rhs hIn.1, ih hIn.2⟩
  | addL _ b ih =>
    exact ⟨ih hIn.1, exprCallsIn_agree newFn fns hFresh b hIn.2⟩
  | addR a _ ih =>
    exact ⟨exprCallsIn_agree newFn fns hFresh a hIn.1, ih hIn.2⟩
  | ifCond _ t f ih =>
    exact ⟨ih hIn.1, exprCallsIn_agree newFn fns hFresh t hIn.2.1,
      exprCallsIn_agree newFn fns hFresh f hIn.2.2⟩
  | ifThn c _ f ih =>
    exact ⟨exprCallsIn_agree newFn fns hFresh c hIn.1, ih hIn.2.1,
      exprCallsIn_agree newFn fns hFresh f hIn.2.2⟩
  | ifEls c t _ ih =>
    exact ⟨exprCallsIn_agree newFn fns hFresh c hIn.1,
      exprCallsIn_agree newFn fns hFresh t hIn.2.1, ih hIn.2.2⟩

theorem evalExpr_calls_agree (fns1 fns2 : List FnDef) (e : Expr)
    (hAgree : ExprCallsAgree fns1 fns2 e) :
    ∀ env : Env, evalExpr fns1 env e = evalExpr fns2 env e := by
  induction e with
  | base _ =>
    intro _
    rfl
  | seq _ _ _ ihR ihB =>
    intro env
    simp only [evalExpr]
    rw [ihR hAgree.1 env]
    exact ihB hAgree.2 _
  | add _ _ ihA ihB =>
    intro env
    simp only [evalExpr]
    rw [ihA hAgree.1 env, ihB hAgree.2 env]
  | ifPos _ _ _ ihC ihT ihF =>
    intro env
    simp only [evalExpr]
    rw [ihC hAgree.1 env, ihT hAgree.2.1 env, ihF hAgree.2.2 env]
  | call _ _ =>
    intro env
    simp only [evalExpr]
    rw [hAgree]

theorem ctx_plug_eval_congr (fns1 fns2 : List FnDef) (ctx : Ctx) (e1 e2 : Expr)
    (hCtx : CtxCallsAgree fns1 fns2 ctx)
    (hHole : ∀ env, evalExpr fns1 env e1 = evalExpr fns2 env e2) :
    ∀ env, evalExpr fns1 env (Ctx.plug ctx e1) = evalExpr fns2 env (Ctx.plug ctx e2) := by
  induction ctx with
  | hole =>
    intro env
    exact hHole env
  | seqL _ _ body ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [ih hCtx.1 env]
    exact evalExpr_calls_agree fns1 fns2 body hCtx.2 _
  | seqR _ rhs _ ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [evalExpr_calls_agree fns1 fns2 rhs hCtx.1 env]
    exact ih hCtx.2 _
  | addL _ b ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [ih hCtx.1 env, evalExpr_calls_agree fns1 fns2 b hCtx.2 env]
  | addR a _ ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [evalExpr_calls_agree fns1 fns2 a hCtx.1 env, ih hCtx.2 env]
  | ifCond _ t f ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [ih hCtx.1 env,
        evalExpr_calls_agree fns1 fns2 t hCtx.2.1 env,
        evalExpr_calls_agree fns1 fns2 f hCtx.2.2 env]
  | ifThn c _ f ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [evalExpr_calls_agree fns1 fns2 c hCtx.1 env,
        ih hCtx.2.1 env,
        evalExpr_calls_agree fns1 fns2 f hCtx.2.2 env]
  | ifEls c t _ ih =>
    intro env
    simp only [Ctx.plug, evalExpr]
    rw [evalExpr_calls_agree fns1 fns2 c hCtx.1 env,
        evalExpr_calls_agree fns1 fns2 t hCtx.2.1 env,
        ih hCtx.2.2 env]

structure SemeCutset where
  newFid : FnId
  params : List VarId
  region : BaseExpr
  deriving DecidableEq, Repr

def outlineFnDef (cut : SemeCutset) : FnDef :=
  { fid := cut.newFid, params := cut.params, body := cut.region }

def outline (P : Program) (ctx : Ctx) (cut : SemeCutset) : Program :=
  { fns := outlineFnDef cut :: P.fns
    main := Ctx.plug ctx (.call cut.newFid (cut.params.map BaseExpr.var)) }

def eval (P : Program) (env : Env) : Nat :=
  evalExpr P.fns env P.main

theorem outline_preserves_eval
    (P : Program) (ctx : Ctx) (cut : SemeCutset) (env : Env)
    (hMain : P.main = Ctx.plug ctx (.base cut.region))
    (hWfCtx : CtxCallsIn P.fns ctx)
    (hFresh : ∀ d ∈ P.fns, d.fid ≠ cut.newFid)
    (hClosed : UsesOnly cut.params cut.region) :
    eval (outline P ctx cut) env = eval P env := by
  unfold eval outline
  rw [hMain]
  dsimp only
  have hCtxAgree : CtxCallsAgree (outlineFnDef cut :: P.fns) P.fns ctx :=
    ctxCallsIn_agree (outlineFnDef cut) P.fns hFresh ctx hWfCtx
  refine ctx_plug_eval_congr (outlineFnDef cut :: P.fns) P.fns ctx
    (.call cut.newFid (cut.params.map BaseExpr.var)) (.base cut.region) hCtxAgree ?_ env
  intro env'
  simp only [evalExpr, lookupFn, outlineFnDef]
  rw [map_var_evalBase]
  exact evalBase_env_agree cut.region cut.params
    (bindParams cut.params (cut.params.map env') zeroEnv) env'
    hClosed (fun x hx => bindParams_agree cut.params env' zeroEnv x hx)

/-! ## 2. Deterministic, Traversal-Order-Independent, Injective Naming -/

def outlinePrefixChars : List Char :=
  ['_', '_', 'g', 'i', 'f', 't', '_', 'o']

def digitChar (d : Nat) : Char :=
  match d with
  | 0 => '0'
  | 1 => '1'
  | 2 => '2'
  | 3 => '3'
  | 4 => '4'
  | 5 => '5'
  | 6 => '6'
  | 7 => '7'
  | 8 => '8'
  | _ => '9'

def charToDigit : Char → Option Nat
  | '0' => some 0
  | '1' => some 1
  | '2' => some 2
  | '3' => some 3
  | '4' => some 4
  | '5' => some 5
  | '6' => some 6
  | '7' => some 7
  | '8' => some 8
  | '9' => some 9
  | _ => none

theorem charToDigit_digitChar (d : Nat) (h : d < 10) :
    charToDigit (digitChar d) = some d := by
  match d with
  | 0 => rfl
  | 1 => rfl
  | 2 => rfl
  | 3 => rfl
  | 4 => rfl
  | 5 => rfl
  | 6 => rfl
  | 7 => rfl
  | 8 => rfl
  | 9 => rfl
  | _ + 10 => omega

def natToDecChars (n : Nat) : List Char :=
  if _h : n < 10 then [digitChar n]
  else natToDecChars (n / 10) ++ [digitChar (n % 10)]
termination_by n
decreasing_by omega

def AllDigits : List Char → Prop
  | [] => True
  | c :: cs => (∃ d, charToDigit c = some d) ∧ AllDigits cs

theorem allDigits_append (xs ys : List Char)
    (hx : AllDigits xs) (hy : AllDigits ys) : AllDigits (xs ++ ys) := by
  induction xs with
  | nil => exact hy
  | cons _ _ ih => exact ⟨hx.1, ih hx.2⟩

theorem natToDecChars_length_pos (n : Nat) : 1 ≤ (natToDecChars n).length := by
  unfold natToDecChars
  split
  · simp only [List.length_singleton]
    exact Nat.le_refl 1
  · simp only [List.length_append, List.length_singleton]
    omega

theorem natToDecChars_allDigits (n : Nat) : AllDigits (natToDecChars n) := by
  unfold natToDecChars
  split
  · next hlt =>
    exact ⟨⟨n, charToDigit_digitChar n hlt⟩, trivial⟩
  · apply allDigits_append
    · exact natToDecChars_allDigits (n / 10)
    · exact ⟨⟨n % 10, charToDigit_digitChar (n % 10) (Nat.mod_lt n (by decide))⟩, trivial⟩
termination_by n
decreasing_by omega

def decodeDecCharsAux (acc : Nat) : List Char → Option Nat
  | [] => some acc
  | c :: cs =>
    match charToDigit c with
    | some d => decodeDecCharsAux (acc * 10 + d) cs
    | none => none

theorem decodeDecCharsAux_append (acc : Nat) (xs ys : List Char) :
    decodeDecCharsAux acc (xs ++ ys) =
      match decodeDecCharsAux acc xs with
      | some v => decodeDecCharsAux v ys
      | none => none := by
  induction xs generalizing acc with
  | nil => rfl
  | cons c _ ih =>
    simp only [List.cons_append, decodeDecCharsAux]
    cases charToDigit c with
    | none => rfl
    | some d => exact ih (acc * 10 + d)

theorem decodeDecCharsAux_natToDecChars (n : Nat) :
    decodeDecCharsAux 0 (natToDecChars n) = some n := by
  unfold natToDecChars
  split
  · next hlt =>
    have hZero : 0 * 10 + n = n := by omega
    simp only [decodeDecCharsAux, charToDigit_digitChar n hlt, hZero]
  · rw [decodeDecCharsAux_append]
    rw [decodeDecCharsAux_natToDecChars (n / 10)]
    simp only [decodeDecCharsAux, charToDigit_digitChar (n % 10) (Nat.mod_lt n (by decide))]
    have hEq : (n / 10) * 10 + n % 10 = n := by omega
    rw [hEq]
termination_by n
decreasing_by omega

def parseDecUntilUnderscoreAux (acc : Nat) (hasDigit : Bool) :
    List Char → Option (Nat × List Char)
  | [] => none
  | c :: cs =>
    if c = '_' then
      if hasDigit then some (acc, cs) else none
    else
      match charToDigit c with
      | some d => parseDecUntilUnderscoreAux (acc * 10 + d) true cs
      | none => none

theorem parseDecUntilUnderscoreAux_allDigits
    (xs : List Char) (hDigits : AllDigits xs) (rest : List Char) :
    ∀ (acc : Nat) (hasDigit : Bool),
      (hasDigit = true ∨ xs ≠ []) →
      parseDecUntilUnderscoreAux acc hasDigit (xs ++ '_' :: rest) =
        match decodeDecCharsAux acc xs with
        | some v => some (v, rest)
        | none => none := by
  induction xs with
  | nil =>
    intro acc hasDigit hNonEmpty
    rcases hNonEmpty with hDigit | hNe
    · simp [parseDecUntilUnderscoreAux, decodeDecCharsAux, hDigit]
    · exact absurd rfl hNe
  | cons c _ ih =>
    intro acc _ _
    rcases hDigits with ⟨⟨d, hd⟩, hCs⟩
    have hNe : c ≠ '_' := by
      intro hEq
      rw [hEq] at hd
      cases hd
    simp only [List.cons_append, parseDecUntilUnderscoreAux, hNe, hd, decodeDecCharsAux]
    exact ih hCs (acc * 10 + d) true (Or.inl rfl)

def stripOutlinePrefix : List Char → Option (List Char)
  | '_' :: '_' :: 'g' :: 'i' :: 'f' :: 't' :: '_' :: 'o' :: rest => some rest
  | _ => none

def decodeOutlineChars (cs : List Char) : Option (Nat × Nat) :=
  match stripOutlinePrefix cs with
  | none => none
  | some body =>
    match parseDecUntilUnderscoreAux 0 false body with
    | none => none
    | some (epoch, rest) =>
      match decodeDecCharsAux 0 rest with
      | none => none
      | some entityId => some (epoch, entityId)

def outlineIdent (epoch entityId : Nat) : List Char :=
  outlinePrefixChars ++ natToDecChars epoch ++ ['_'] ++ natToDecChars entityId

theorem decodeOutlineChars_outlineIdent (epoch entityId : Nat) :
    decodeOutlineChars (outlineIdent epoch entityId) = some (epoch, entityId) := by
  unfold decodeOutlineChars outlineIdent
  rw [List.append_assoc, List.append_assoc]
  have hPrefix :
      stripOutlinePrefix (outlinePrefixChars ++ (natToDecChars epoch ++ (['_'] ++ natToDecChars entityId))) =
        some (natToDecChars epoch ++ '_' :: natToDecChars entityId) := rfl
  simp only [hPrefix]
  have hNe : natToDecChars epoch ≠ [] := by
    intro hEmpty
    have hPos := natToDecChars_length_pos epoch
    rw [hEmpty] at hPos
    simp only [List.length_nil] at hPos
    omega
  have hParse := parseDecUntilUnderscoreAux_allDigits
    (natToDecChars epoch) (natToDecChars_allDigits epoch)
    (natToDecChars entityId) 0 false (Or.inr hNe)
  simp only [hParse, decodeDecCharsAux_natToDecChars]

theorem outlineIdent_injective (e1 id1 e2 id2 : Nat)
    (hEq : outlineIdent e1 id1 = outlineIdent e2 id2) :
    e1 = e2 ∧ id1 = id2 := by
  have hDec : decodeOutlineChars (outlineIdent e1 id1) =
      decodeOutlineChars (outlineIdent e2 id2) := congrArg decodeOutlineChars hEq
  rw [decodeOutlineChars_outlineIdent e1 id1, decodeOutlineChars_outlineIdent e2 id2] at hDec
  injection hDec with hPair
  exact ⟨congrArg Prod.fst hPair, congrArg Prod.snd hPair⟩

def startsWithChars : List Char → List Char → Bool
  | [], _ => true
  | _ :: _, [] => false
  | p :: ps, c :: cs => if p = c then startsWithChars ps cs else false

theorem startsWithChars_append (pfx rest : List Char) :
    startsWithChars pfx (pfx ++ rest) = true := by
  induction pfx with
  | nil => rfl
  | cons p ps ih =>
    simp only [List.cons_append, startsWithChars]
    exact ih

def rustKeywords : List (List Char) :=
  [ ['_']
  , ['a', 's']
  , ['a', 's', 'y', 'n', 'c']
  , ['a', 'w', 'a', 'i', 't']
  , ['b', 'r', 'e', 'a', 'k']
  , ['c', 'o', 'n', 's', 't']
  , ['c', 'o', 'n', 't', 'i', 'n', 'u', 'e']
  , ['c', 'r', 'a', 't', 'e']
  , ['d', 'y', 'n']
  , ['e', 'l', 's', 'e']
  , ['e', 'n', 'u', 'm']
  , ['e', 'x', 't', 'e', 'r', 'n']
  , ['f', 'a', 'l', 's', 'e']
  , ['f', 'n']
  , ['f', 'o', 'r']
  , ['i', 'f']
  , ['i', 'm', 'p', 'l']
  , ['i', 'n']
  , ['l', 'e', 't']
  , ['l', 'o', 'o', 'p']
  , ['m', 'a', 't', 'c', 'h']
  , ['m', 'o', 'd']
  , ['m', 'o', 'v', 'e']
  , ['m', 'u', 't']
  , ['p', 'u', 'b']
  , ['r', 'e', 'f']
  , ['r', 'e', 't', 'u', 'r', 'n']
  , ['s', 'e', 'l', 'f']
  , ['S', 'e', 'l', 'f']
  , ['s', 't', 'a', 't', 'i', 'c']
  , ['s', 't', 'r', 'u', 'c', 't']
  , ['s', 'u', 'p', 'e', 'r']
  , ['t', 'r', 'a', 'i', 't']
  , ['t', 'r', 'u', 'e']
  , ['t', 'y', 'p', 'e']
  , ['u', 'n', 's', 'a', 'f', 'e']
  , ['u', 's', 'e']
  , ['w', 'h', 'e', 'r', 'e']
  , ['w', 'h', 'i', 'l', 'e']
  , ['a', 'b', 's', 't', 'r', 'a', 'c', 't']
  , ['b', 'e', 'c', 'o', 'm', 'e']
  , ['b', 'o', 'x']
  , ['d', 'o']
  , ['f', 'i', 'n', 'a', 'l']
  , ['m', 'a', 'c', 'r', 'o']
  , ['o', 'v', 'e', 'r', 'r', 'i', 'd', 'e']
  , ['p', 'r', 'i', 'v']
  , ['t', 'r', 'y']
  , ['t', 'y', 'p', 'e', 'o', 'f']
  , ['u', 'n', 's', 'i', 'z', 'e', 'd']
  , ['v', 'i', 'r', 't', 'u', 'a', 'l']
  , ['y', 'i', 'e', 'l', 'd']
  , ['g', 'e', 'n']
  ]

theorem rustKeywords_no_outlinePrefix :
    rustKeywords.all (fun kw => !startsWithChars outlinePrefixChars kw) = true := by
  decide

def isIdentChar (c : Char) : Bool :=
  (c == '_') ||
  (Nat.ble 97 c.toNat && Nat.ble c.toNat 122) ||
  (Nat.ble 65 c.toNat && Nat.ble c.toNat 90) ||
  match charToDigit c with
  | some _ => true
  | none => false

theorem allDigits_isIdentChar (xs : List Char) (h : AllDigits xs) :
    xs.all isIdentChar = true := by
  induction xs with
  | nil => rfl
  | cons c _ ih =>
    rcases h with ⟨⟨d, hd⟩, hCs⟩
    simp only [List.all_cons, isIdentChar, hd, Bool.or_true, Bool.true_and]
    exact ih hCs

theorem list_all_append {α : Type} (p : α → Bool) (xs ys : List α) :
    (xs ++ ys).all p = (xs.all p && ys.all p) := by
  induction xs with
  | nil =>
    simp only [List.nil_append, List.all_nil, Bool.true_and]
  | cons _ _ ih =>
    simp only [List.cons_append, List.all_cons, ih, Bool.and_assoc]

def isValidRustIdent (cs : List Char) : Bool :=
  match cs with
  | [] => false
  | [c] => (c != '_') && isIdentChar c && rustKeywords.all (fun kw => decide (kw ≠ [c]))
  | c :: c2 :: rest =>
    ((c == '_') ||
     (Nat.ble 97 c.toNat && Nat.ble c.toNat 122) ||
     (Nat.ble 65 c.toNat && Nat.ble c.toNat 90)) &&
    (c2 :: rest).all isIdentChar &&
    rustKeywords.all (fun kw => decide (kw ≠ c :: c2 :: rest))

theorem outlineIdent_ne_keyword (epoch entityId : Nat) :
    ∀ kw ∈ rustKeywords, outlineIdent epoch entityId ≠ kw := by
  intro kw hMem hEq
  have hHasPrefix : startsWithChars outlinePrefixChars (outlineIdent epoch entityId) = true := by
    unfold outlineIdent
    rw [List.append_assoc, List.append_assoc]
    exact startsWithChars_append outlinePrefixChars _
  rw [hEq] at hHasPrefix
  have hAll := List.all_eq_true.mp rustKeywords_no_outlinePrefix kw hMem
  simp only [hHasPrefix, Bool.not_true] at hAll
  cases hAll

theorem outlineIdent_isValidRustIdent (epoch entityId : Nat) :
    isValidRustIdent (outlineIdent epoch entityId) = true := by
  have hNotKw :
      rustKeywords.all (fun kw => decide (kw ≠ outlineIdent epoch entityId)) = true := by
    rw [List.all_eq_true]
    intro kw hMem
    exact decide_eq_true (fun hEq => outlineIdent_ne_keyword epoch entityId kw hMem hEq.symm)
  have hTailIdent :
      (['_', 'g', 'i', 'f', 't', '_', 'o'] ++
        (natToDecChars epoch ++ ('_' :: natToDecChars entityId))).all isIdentChar = true := by
    rw [list_all_append, list_all_append]
    have hPfxTail : (['_', 'g', 'i', 'f', 't', '_', 'o'] : List Char).all isIdentChar = true := by
      decide
    have hEpochDigits := allDigits_isIdentChar (natToDecChars epoch) (natToDecChars_allDigits epoch)
    have hIdDigits := allDigits_isIdentChar (natToDecChars entityId) (natToDecChars_allDigits entityId)
    have hUnder : isIdentChar '_' = true := by decide
    simp only [List.all_cons, hPfxTail, hEpochDigits, hUnder, hIdDigits, Bool.and_self]
  unfold outlineIdent at hNotKw ⊢
  rw [List.append_assoc, List.append_assoc] at hNotKw ⊢
  change isValidRustIdent
    ('_' :: ('_' :: 'g' :: 'i' :: 'f' :: 't' :: '_' :: 'o' ::
      (natToDecChars epoch ++ ('_' :: natToDecChars entityId)))) = true
  unfold isValidRustIdent
  simp only [beq_self_eq_true, Bool.true_or, Bool.true_and]
  have hTailIdent' :
      ('_' :: 'g' :: 'i' :: 'f' :: 't' :: '_' :: 'o' ::
        (natToDecChars epoch ++ ('_' :: natToDecChars entityId))).all isIdentChar = true := by
    simpa only [List.cons_append, List.nil_append] using hTailIdent
  change
    (('_' :: 'g' :: 'i' :: 'f' :: 't' :: '_' :: 'o' ::
        (natToDecChars epoch ++ ('_' :: natToDecChars entityId))).all isIdentChar &&
      rustKeywords.all (fun kw => decide
        (kw ≠ outlinePrefixChars ++ (natToDecChars epoch ++ (['_'] ++ natToDecChars entityId))))) = true
  rw [hTailIdent', hNotKw]
  rfl

def collisionFreeEpoch (epoch : Nat) (existingIdents : List (List Char)) : Prop :=
  ∀ ident ∈ existingIdents,
    startsWithChars (outlinePrefixChars ++ natToDecChars epoch ++ ['_']) ident = false

theorem outlineIdent_disjoint_from_existing
    (epoch entityId : Nat) (existingIdents : List (List Char))
    (hEpoch : collisionFreeEpoch epoch existingIdents) :
    ∀ ident ∈ existingIdents, outlineIdent epoch entityId ≠ ident := by
  intro ident hMem hEq
  have hPfx :
      startsWithChars (outlinePrefixChars ++ natToDecChars epoch ++ ['_'])
        (outlineIdent epoch entityId) = true :=
    startsWithChars_append (outlinePrefixChars ++ natToDecChars epoch ++ ['_'])
      (natToDecChars entityId)
  rw [hEq] at hPfx
  have hFalse := hEpoch ident hMem
  rw [hPfx] at hFalse
  cases hFalse

theorem naming_deterministic_and_injective
    (epoch : Nat) (existingIdents : List (List Char))
    (hEpoch : collisionFreeEpoch epoch existingIdents) :
    (∀ id1 id2 : Nat, id1 ≠ id2 → outlineIdent epoch id1 ≠ outlineIdent epoch id2) ∧
    (∀ id : Nat, decodeOutlineChars (outlineIdent epoch id) = some (epoch, id)) ∧
    (∀ id : Nat, isValidRustIdent (outlineIdent epoch id) = true) ∧
    (∀ id : Nat, ∀ kw ∈ rustKeywords, outlineIdent epoch id ≠ kw) ∧
    (∀ id : Nat, ∀ ident ∈ existingIdents, outlineIdent epoch id ≠ ident) ∧
    (∀ (order1 order2 : List Nat),
      (∀ x, x ∈ order1 ↔ x ∈ order2) →
      ∀ name, name ∈ order1.map (outlineIdent epoch) ↔ name ∈ order2.map (outlineIdent epoch)) := by
  refine ⟨?_, ?_, ?_, ?_, ?_, ?_⟩
  · intro id1 id2 hNe hEq
    exact hNe (outlineIdent_injective epoch id1 epoch id2 hEq).2
  · intro id
    exact decodeOutlineChars_outlineIdent epoch id
  · intro id
    exact outlineIdent_isValidRustIdent epoch id
  · intro id kw hMem
    exact outlineIdent_ne_keyword epoch id kw hMem
  · intro id ident hMem
    exact outlineIdent_disjoint_from_existing epoch id existingIdents hEpoch ident hMem
  · intro order1 order2 hPerm name
    constructor
    · intro hMem1
      rcases List.mem_map.mp hMem1 with ⟨x, hx1, rfl⟩
      exact List.mem_map.mpr ⟨x, (hPerm x).mp hx1, rfl⟩
    · intro hMem2
      rcases List.mem_map.mp hMem2 with ⟨x, hx2, rfl⟩
      exact List.mem_map.mpr ⟨x, (hPerm x).mpr hx2, rfl⟩

/-! ## 3. Three-Zone Acyclic Isolation & Zone A Adapter-Swap Invariance -/

inductive Zone where
  | zoneA
  | zoneB
  | zoneC
  deriving DecidableEq, Repr

def zoneRank : Zone → Nat
  | .zoneA => 0
  | .zoneB => 1
  | .zoneC => 2

structure DepGraph where
  zoneOf : Nat → Zone
  topoRank : Nat → Nat
  edges : List (Nat × Nat)

def WellLayeredGraph (g : DepGraph) : Prop :=
  ∀ u v, (u, v) ∈ g.edges →
    zoneRank (g.zoneOf v) ≤ zoneRank (g.zoneOf u) ∧
    g.topoRank v < g.topoRank u

inductive Reachable (g : DepGraph) : Nat → Nat → Prop where
  | step {u v : Nat} : (u, v) ∈ g.edges → Reachable g u v
  | trans {u v w : Nat} : (u, v) ∈ g.edges → Reachable g v w → Reachable g u w

theorem reachable_ranks {g : DepGraph} (hLayered : WellLayeredGraph g)
    {u v : Nat} (hReach : Reachable g u v) :
    zoneRank (g.zoneOf v) ≤ zoneRank (g.zoneOf u) ∧ g.topoRank v < g.topoRank u := by
  induction hReach with
  | step hEdge => exact hLayered _ _ hEdge
  | trans hEdge _ ih =>
    have hStep := hLayered _ _ hEdge
    exact ⟨Nat.le_trans ih.1 hStep.1, Nat.lt_trans ih.2 hStep.2⟩

theorem dep_graph_strictly_acyclic (g : DepGraph) (hLayered : WellLayeredGraph g) :
    ∀ u : Nat, ¬ Reachable g u u := by
  intro u hCycle
  have hR := reachable_ranks hLayered hCycle
  exact Nat.lt_irrefl (g.topoRank u) hR.2

theorem zone_a_empty_external_closure (g : DepGraph) (hLayered : WellLayeredGraph g) :
    ∀ u v : Nat, g.zoneOf u = .zoneA → Reachable g u v → g.zoneOf v = .zoneA := by
  intro u v hU hReach
  have hLe := (reachable_ranks hLayered hReach).1
  rw [hU] at hLe
  cases hz : g.zoneOf v with
  | zoneA => rfl
  | zoneB =>
    rw [hz] at hLe
    dsimp [zoneRank] at hLe
    omega
  | zoneC =>
    rw [hz] at hLe
    dsimp [zoneRank] at hLe
    omega

structure SysState (StateA StateB StateC : Type) where
  zoneA : StateA
  zoneB : StateB
  zoneC : StateC

structure SystemImpl (StateA StateB StateC InputA : Type) where
  stepA : StateA → InputA → StateA
  stepB : StateA → StateB → StateB
  stepC : StateA → StateB → StateC → StateC

def stepSystem {StateA StateB StateC InputA : Type}
    (impl : SystemImpl StateA StateB StateC InputA)
    (st : SysState StateA StateB StateC) (inp : InputA) :
    SysState StateA StateB StateC :=
  let a' := impl.stepA st.zoneA inp
  let b' := impl.stepB a' st.zoneB
  let c' := impl.stepC a' b' st.zoneC
  { zoneA := a', zoneB := b', zoneC := c' }

def runSystem {StateA StateB StateC InputA : Type}
    (impl : SystemImpl StateA StateB StateC InputA)
    (st : SysState StateA StateB StateC) : List InputA → List StateA
  | [] => [st.zoneA]
  | inp :: rest => st.zoneA :: runSystem impl (stepSystem impl st inp) rest

theorem runSystem_adapter_swap_trace
    {StateA StateB1 StateB2 StateC1 StateC2 InputA : Type}
    (impl1 : SystemImpl StateA StateB1 StateC1 InputA)
    (impl2 : SystemImpl StateA StateB2 StateC2 InputA)
    (hSameA : impl1.stepA = impl2.stepA)
    (inputs : List InputA) :
    ∀ (s1 : SysState StateA StateB1 StateC1)
      (s2 : SysState StateA StateB2 StateC2),
      s1.zoneA = s2.zoneA →
      runSystem impl1 s1 inputs = runSystem impl2 s2 inputs := by
  induction inputs with
  | nil =>
    intro s1 s2 hInitA
    simp only [runSystem, hInitA]
  | cons inp _ ih =>
    intro s1 s2 hInitA
    simp only [runSystem, hInitA]
    congr 1
    apply ih (stepSystem impl1 s1 inp) (stepSystem impl2 s2 inp)
    simp only [stepSystem, hSameA, hInitA]

theorem zone_a_invariant_under_adapter_swap
    {StateA StateB1 StateB2 StateC1 StateC2 InputA : Type}
    (g : DepGraph) (hLayered : WellLayeredGraph g)
    (impl1 : SystemImpl StateA StateB1 StateC1 InputA)
    (impl2 : SystemImpl StateA StateB2 StateC2 InputA)
    (hSameA : impl1.stepA = impl2.stepA)
    (s1 : SysState StateA StateB1 StateC1)
    (s2 : SysState StateA StateB2 StateC2)
    (hInitA : s1.zoneA = s2.zoneA)
    (inputs : List InputA) :
    (∀ u : Nat, ¬ Reachable g u u) ∧
    (∀ u v : Nat, g.zoneOf u = .zoneA → Reachable g u v → g.zoneOf v = .zoneA) ∧
    runSystem impl1 s1 inputs = runSystem impl2 s2 inputs := by
  refine ⟨dep_graph_strictly_acyclic g hLayered,
    zone_a_empty_external_closure g hLayered, ?_⟩
  exact runSystem_adapter_swap_trace impl1 impl2 hSameA inputs s1 s2 hInitA

/-! ## 4. Flat Acyclic Outlining Stack Bound Preservation -/

inductive StackNode where
  | localWork : StackNode
  | seq (a b : StackNode) : StackNode
  | branch (a b : StackNode) : StackNode
  | callLeaf : StackNode
  | callSub (callee : StackNode) : StackNode
  deriving DecidableEq, Repr

def stack_depth : StackNode → Nat
  | .localWork => 1
  | .seq a b => max (stack_depth a) (stack_depth b)
  | .branch a b => max (stack_depth a) (stack_depth b)
  | .callLeaf => 1
  | .callSub callee => 1 + stack_depth callee

inductive StackCtx where
  | hole : StackCtx
  | seqL (a : StackCtx) (b : StackNode) : StackCtx
  | seqR (a : StackNode) (b : StackCtx) : StackCtx
  | branchL (a : StackCtx) (b : StackNode) : StackCtx
  | branchR (a : StackNode) (b : StackCtx) : StackCtx
  | callSub (callee : StackCtx) : StackCtx
  deriving DecidableEq, Repr

def StackCtx.plug : StackCtx → StackNode → StackNode
  | .hole, n => n
  | .seqL a b, n => .seq (StackCtx.plug a n) b
  | .seqR a b, n => .seq a (StackCtx.plug b n)
  | .branchL a b, n => .branch (StackCtx.plug a n) b
  | .branchR a b, n => .branch a (StackCtx.plug b n)
  | .callSub c, n => .callSub (StackCtx.plug c n)

def outlineStackNode (ctx : StackCtx) (region : StackNode) : StackNode :=
  StackCtx.plug ctx (.callSub region)

theorem stackCtx_plug_depth_le_succ (ctx : StackCtx) (n1 n2 : StackNode)
    (hHole : stack_depth n1 ≤ stack_depth n2 + 1) :
    stack_depth (StackCtx.plug ctx n1) ≤ stack_depth (StackCtx.plug ctx n2) + 1 := by
  have hMaxL : ∀ x y z : Nat, x ≤ y + 1 → max x z ≤ max y z + 1 := fun _ y z hxy =>
    Nat.max_le.mpr ⟨Nat.le_trans hxy (Nat.add_le_add_right (Nat.le_max_left y z) 1),
      Nat.le_trans (Nat.le_max_right y z) (Nat.le_succ (max y z))⟩
  have hMaxR : ∀ x y z : Nat, x ≤ y + 1 → max z x ≤ max z y + 1 := fun _ y z hxy =>
    Nat.max_le.mpr ⟨Nat.le_trans (Nat.le_max_left z y) (Nat.le_succ (max z y)),
      Nat.le_trans hxy (Nat.add_le_add_right (Nat.le_max_right z y) 1)⟩
  induction ctx with
  | hole => exact hHole
  | seqL _ b ih =>
    simp only [StackCtx.plug, stack_depth]
    exact hMaxL _ _ (stack_depth b) ih
  | seqR a _ ih =>
    simp only [StackCtx.plug, stack_depth]
    exact hMaxR _ _ (stack_depth a) ih
  | branchL _ b ih =>
    simp only [StackCtx.plug, stack_depth]
    exact hMaxL _ _ (stack_depth b) ih
  | branchR a _ ih =>
    simp only [StackCtx.plug, stack_depth]
    exact hMaxR _ _ (stack_depth a) ih
  | callSub _ ih =>
    simp only [StackCtx.plug, stack_depth]
    omega

theorem outline_stack_bound_preserved
    (ctx : StackCtx) (region : StackNode) (bound : Nat)
    (hHeadroom : 1 ≤ bound - stack_depth (StackCtx.plug ctx region))
    (hWithin : stack_depth (StackCtx.plug ctx region) ≤ bound) :
    stack_depth (outlineStackNode ctx region) ≤ stack_depth (StackCtx.plug ctx region) + 1 ∧
    stack_depth (StackCtx.plug ctx region) + 1 ≤ bound ∧
    stack_depth (outlineStackNode ctx region) ≤ bound := by
  have hHole : stack_depth (.callSub region) ≤ stack_depth region + 1 := by
    simp only [stack_depth]
    omega
  have hStep : stack_depth (outlineStackNode ctx region) ≤
      stack_depth (StackCtx.plug ctx region) + 1 :=
    stackCtx_plug_depth_le_succ ctx (.callSub region) region hHole
  have hBound : stack_depth (StackCtx.plug ctx region) + 1 ≤ bound := by omega
  exact ⟨hStep, hBound, Nat.le_trans hStep hBound⟩

/-! ## 5. GFTSPAN1/GFTSPAN2 Origin Trace Roundtrip -/

structure SourceSpan where
  fileId : Nat
  startByte : Nat
  endByte : Nat
  deriving DecidableEq, Repr

structure OutlineSpanRecord where
  epoch : Nat
  entity_id : Nat
  origin_span : SourceSpan
  deriving DecidableEq, Repr

structure SpanEntry where
  frameIdent : List Char
  origin_span : SourceSpan
  deriving DecidableEq, Repr

def emitSpanEntry (rec : OutlineSpanRecord) : SpanEntry :=
  { frameIdent := outlineIdent rec.epoch rec.entity_id
    origin_span := rec.origin_span }

def emit_span (recs : List OutlineSpanRecord) : List SpanEntry :=
  recs.map emitSpanEntry

def lookup_origin : List SpanEntry → List Char → Option SourceSpan
  | [], _ => none
  | entry :: rest, frame =>
    if entry.frameIdent = frame then some entry.origin_span
    else lookup_origin rest frame

def UniqueFrames : List OutlineSpanRecord → Prop
  | [] => True
  | r :: rs =>
    (∀ r' ∈ rs, (r'.epoch, r'.entity_id) ≠ (r.epoch, r.entity_id)) ∧ UniqueFrames rs

theorem gftspan1_trace_roundtrip
    (recs : List OutlineSpanRecord) (rec : OutlineSpanRecord)
    (hUnique : UniqueFrames recs) (hMem : rec ∈ recs) :
    lookup_origin (emit_span recs) (outlineIdent rec.epoch rec.entity_id) =
      some rec.origin_span := by
  induction recs with
  | nil =>
    cases hMem
  | cons hd _ ih =>
    rcases hUnique with ⟨hHeadNe, hTlUnique⟩
    simp only [emit_span, List.map_cons, lookup_origin, emitSpanEntry]
    split
    · next hEq =>
      have hInj := outlineIdent_injective hd.epoch hd.entity_id rec.epoch rec.entity_id hEq
      have hPair : (rec.epoch, rec.entity_id) = (hd.epoch, hd.entity_id) :=
        Prod.ext hInj.1.symm hInj.2.symm
      rcases List.mem_cons.mp hMem with rfl | hInTl
      · rfl
      · exact absurd hPair (hHeadNe rec hInTl)
    · next hNe =>
      rcases List.mem_cons.mp hMem with rfl | hInTl
      · exact absurd rfl hNe
      · exact ih hTlUnique hInTl


/-! ## 6. Implementation Alignment: Real Outlined Consumption, GiftFailure<E>, Wall 2 Cross-Crate DAG & GFTSPAN2 Roundtrip -/

/-- Real three-zone emitter consumption of `outlining.outlined_program` rather than
    discarding the outlined program and emitting the pre-outlining input. -/
def threeZoneEmitOutlined (P : Program) (ctx : Ctx) (cut : SemeCutset) : Program :=
  outline P ctx cut

theorem three_zone_consumes_outlined_program_preserves_eval
    (P : Program) (ctx : Ctx) (cut : SemeCutset) (env : Env)
    (hMain : P.main = Ctx.plug ctx (.base cut.region))
    (hWfCtx : CtxCallsIn P.fns ctx)
    (hFresh : ∀ d ∈ P.fns, d.fid ≠ cut.newFid)
    (hClosed : UsesOnly cut.params cut.region) :
    eval (threeZoneEmitOutlined P ctx cut) env = eval P env :=
  outline_preserves_eval P ctx cut env hMain hWfCtx hFresh hClosed

/-- Checked arithmetic faults emitted by both Rust-0 backends in Phase A. -/
inductive GiftFault where
  | overflow
  | divisionByZero
  deriving DecidableEq, Repr

/-- Unified Rust-0 failure channel (`Result<T, GiftFailure<E>>`) separating domain
    errors from checked numeric faults without silent-zero fallback or panics. -/
inductive GiftFailure (E : Type) where
  | domain (err : E)
  | numeric (fault : GiftFault)
  deriving DecidableEq, Repr

/-- Outcome value carried across the unified `GiftFailure<E>` channel. -/
inductive Outcome (V E : Type) where
  | ok (val : V)
  | err (failure : GiftFailure E)
  deriving DecidableEq, Repr

def Outcome.bind {A B E : Type} (x : Outcome A E) (f : A → Outcome B E) : Outcome B E :=
  match x with
  | .ok v => f v
  | .err e => .err e

def checkedAdd {E : Type} (maxVal a b : Nat) : Outcome Nat E :=
  if a + b ≤ maxVal then .ok (a + b) else .err (.numeric .overflow)

def checkedDiv {E : Type} (a b : Nat) : Outcome Nat E :=
  if b = 0 then .err (.numeric .divisionByZero) else .ok (a / b)

theorem checkedAdd_overflow_never_silent_zero {E : Type} (maxVal a b : Nat)
    (hOverflow : maxVal < a + b) :
    checkedAdd (E := E) maxVal a b = .err (.numeric .overflow) ∧
    checkedAdd (E := E) maxVal a b ≠ .ok 0 := by
  unfold checkedAdd
  split
  · omega
  · exact ⟨rfl, fun h => by cases h⟩

theorem checkedDiv_zero_never_silent_zero {E : Type} (a : Nat) :
    checkedDiv (E := E) a 0 = .err (.numeric .divisionByZero) ∧
    checkedDiv (E := E) a 0 ≠ .ok 0 := by
  unfold checkedDiv
  split
  · exact ⟨rfl, fun h => by cases h⟩
  · next hne => exact absurd rfl hne

inductive FailBaseExpr (E : Type) where
  | lit (v : Nat) : FailBaseExpr E
  | var (x : VarId) : FailBaseExpr E
  | checkedAdd (a b : FailBaseExpr E) : FailBaseExpr E
  | checkedDiv (a b : FailBaseExpr E) : FailBaseExpr E
  | failDomain (e : E) : FailBaseExpr E
  | letBind (x : VarId) (rhs body : FailBaseExpr E) : FailBaseExpr E
  deriving DecidableEq, Repr

def evalFailBase {E : Type} (maxVal : Nat) (env : Env) : FailBaseExpr E → Outcome Nat E
  | .lit v => .ok v
  | .var x => .ok (env x)
  | .checkedAdd a b =>
      Outcome.bind (evalFailBase maxVal env a) fun va =>
      Outcome.bind (evalFailBase maxVal env b) fun vb =>
        checkedAdd maxVal va vb
  | .checkedDiv a b =>
      Outcome.bind (evalFailBase maxVal env a) fun va =>
      Outcome.bind (evalFailBase maxVal env b) fun vb =>
        checkedDiv va vb
  | .failDomain e => .err (.domain e)
  | .letBind x rhs body =>
      Outcome.bind (evalFailBase maxVal env rhs) fun vr =>
        evalFailBase maxVal (envUpdate env x vr) body

def FailUsesOnly {E : Type} (allowed : List VarId) : FailBaseExpr E → Prop
  | .lit _ => True
  | .var x => x ∈ allowed
  | .checkedAdd a b => FailUsesOnly allowed a ∧ FailUsesOnly allowed b
  | .checkedDiv a b => FailUsesOnly allowed a ∧ FailUsesOnly allowed b
  | .failDomain _ => True
  | .letBind x rhs body => FailUsesOnly allowed rhs ∧ FailUsesOnly (x :: allowed) body

theorem evalFailBase_env_agree {E : Type} (maxVal : Nat) (e : FailBaseExpr E) :
    ∀ (allowed : List VarId) (env1 env2 : Env),
      FailUsesOnly allowed e →
      (∀ x, x ∈ allowed → env1 x = env2 x) →
      evalFailBase maxVal env1 e = evalFailBase maxVal env2 e := by
  induction e with
  | lit _ =>
    intro _ _ _ _ _
    rfl
  | var x =>
    intro allowed env1 env2 hUse hAgree
    simp only [evalFailBase, hAgree x hUse]
  | checkedAdd a _ ihA ihB =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hA, hB⟩
    simp only [evalFailBase]
    rw [ihA allowed env1 env2 hA hAgree]
    cases evalFailBase maxVal env2 a with
    | err _ => rfl
    | ok _ =>
      simp only [Outcome.bind]
      rw [ihB allowed env1 env2 hB hAgree]
  | checkedDiv a _ ihA ihB =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hA, hB⟩
    simp only [evalFailBase]
    rw [ihA allowed env1 env2 hA hAgree]
    cases evalFailBase maxVal env2 a with
    | err _ => rfl
    | ok _ =>
      simp only [Outcome.bind]
      rw [ihB allowed env1 env2 hB hAgree]
  | failDomain _ =>
    intro _ _ _ _ _
    rfl
  | letBind x rhs _ ihR ihB =>
    intro allowed env1 env2 hUse hAgree
    rcases hUse with ⟨hR, hB⟩
    simp only [evalFailBase]
    rw [ihR allowed env1 env2 hR hAgree]
    cases evalFailBase maxVal env2 rhs with
    | err _ => rfl
    | ok vr =>
      simp only [Outcome.bind]
      apply ihB (x :: allowed) (envUpdate env1 x vr) (envUpdate env2 x vr) hB
      intro y hy
      simp only [envUpdate]
      split
      · rfl
      · next hne =>
        rcases List.mem_cons.mp hy with hEq | hTail
        · exact absurd hEq hne
        · exact hAgree y hTail

structure SemeFailCutset (E : Type) where
  newFid : FnId
  params : List VarId
  region : FailBaseExpr E
  deriving DecidableEq, Repr

def evalOutlinedFailCall {E : Type} (maxVal : Nat) (env : Env)
    (cut : SemeFailCutset E) : Outcome Nat E :=
  evalFailBase maxVal (bindParams cut.params (cut.params.map env) zeroEnv) cut.region

theorem outline_preserves_gift_failure_channel {E : Type}
    (maxVal : Nat) (env : Env) (cut : SemeFailCutset E)
    (hClosed : FailUsesOnly cut.params cut.region) :
    evalOutlinedFailCall maxVal env cut = evalFailBase maxVal env cut.region := by
  unfold evalOutlinedFailCall
  exact evalFailBase_env_agree maxVal cut.region cut.params
    (bindParams cut.params (cut.params.map env) zeroEnv) env
    hClosed (fun x hx => bindParams_agree cut.params env zeroEnv x hx)

theorem outline_fail_seq_preserves_outcome {E : Type}
    (maxVal : Nat) (env : Env) (cut : SemeFailCutset E)
    (cont : Nat → Outcome Nat E)
    (hClosed : FailUsesOnly cut.params cut.region) :
    Outcome.bind (evalOutlinedFailCall maxVal env cut) cont =
      Outcome.bind (evalFailBase maxVal env cut.region) cont := by
  rw [outline_preserves_gift_failure_channel maxVal env cut hClosed]

/-- Wall 2 cross-crate call graph capturing both crate-level and intra-crate
    topological ordering together with three-zone monotonicity. -/
structure CrossCrateCallGraph where
  crateOf : Nat → Nat
  zoneOf : Nat → Zone
  crateTopoRank : Nat → Nat
  fnTopoRank : Nat → Nat
  edges : List (Nat × Nat)

def LexRankLt (g : CrossCrateCallGraph) (v u : Nat) : Prop :=
  g.crateTopoRank (g.crateOf v) < g.crateTopoRank (g.crateOf u) ∨
  (g.crateTopoRank (g.crateOf v) = g.crateTopoRank (g.crateOf u) ∧
    g.fnTopoRank v < g.fnTopoRank u)

theorem lexRankLt_trans {g : CrossCrateCallGraph} {a b c : Nat}
    (hab : LexRankLt g a b) (hbc : LexRankLt g b c) :
    LexRankLt g a c := by
  rcases hab with hC1 | ⟨hEq1, hF1⟩
  · rcases hbc with hC2 | ⟨hEq2, _⟩
    · exact Or.inl (Nat.lt_trans hC1 hC2)
    · unfold LexRankLt; rw [← hEq2]
      exact Or.inl hC1
  · rcases hbc with hC2 | ⟨hEq2, hF2⟩
    · unfold LexRankLt; rw [hEq1]
      exact Or.inl hC2
    · exact Or.inr ⟨Eq.trans hEq1 hEq2, Nat.lt_trans hF1 hF2⟩

theorem lexRankLt_irrefl (g : CrossCrateCallGraph) (u : Nat) :
    ¬ LexRankLt g u u := by
  intro h
  rcases h with hC | ⟨_, hF⟩
  · exact Nat.lt_irrefl _ hC
  · exact Nat.lt_irrefl _ hF

def Wall2CrossCrateDag (g : CrossCrateCallGraph) : Prop :=
  ∀ u v, (u, v) ∈ g.edges →
    zoneRank (g.zoneOf v) ≤ zoneRank (g.zoneOf u) ∧
    LexRankLt g v u

inductive CrossCrateReachable (g : CrossCrateCallGraph) : Nat → Nat → Prop where
  | step {u v : Nat} : (u, v) ∈ g.edges → CrossCrateReachable g u v
  | trans {u v w : Nat} : (u, v) ∈ g.edges → CrossCrateReachable g v w → CrossCrateReachable g u w

theorem cross_crate_reachable_ranks {g : CrossCrateCallGraph}
    (hDag : Wall2CrossCrateDag g) {u v : Nat}
    (hReach : CrossCrateReachable g u v) :
    zoneRank (g.zoneOf v) ≤ zoneRank (g.zoneOf u) ∧ LexRankLt g v u := by
  induction hReach with
  | step hEdge => exact hDag _ _ hEdge
  | trans hEdge _ ih =>
    have hStep := hDag _ _ hEdge
    exact ⟨Nat.le_trans ih.1 hStep.1, lexRankLt_trans ih.2 hStep.2⟩

theorem wall2_cross_crate_dag_strictly_acyclic
    (g : CrossCrateCallGraph) (hDag : Wall2CrossCrateDag g) :
    ∀ u : Nat, ¬ CrossCrateReachable g u u := by
  intro u hCycle
  have hR := cross_crate_reachable_ranks hDag hCycle
  exact lexRankLt_irrefl g u hR.2

theorem wall2_cross_crate_zone_a_closed
    (g : CrossCrateCallGraph) (hDag : Wall2CrossCrateDag g) :
    ∀ u v : Nat, g.zoneOf u = .zoneA → CrossCrateReachable g u v → g.zoneOf v = .zoneA := by
  intro u v hU hReach
  have hLe := (cross_crate_reachable_ranks hDag hReach).1
  rw [hU] at hLe
  cases hz : g.zoneOf v with
  | zoneA => rfl
  | zoneB =>
    rw [hz] at hLe
    dsimp [zoneRank] at hLe
    omega
  | zoneC =>
    rw [hz] at hLe
    dsimp [zoneRank] at hLe
    omega

/-- Canonical GFTSPAN2 wire entry aligned with `gift-kernel-checker::wire_codecs::gftspan`. -/
structure GftSpan2WireEntry where
  irNodeId : Nat
  fileId : Nat
  byteStart : Nat
  byteEnd : Nat
  sugarOrigin : Nat
  passOrigin : Nat
  zone : Zone
  kind : Nat
  defSymId : Nat
  deriving DecidableEq, Repr

/-- Canonical GFTSPAN2 table pairing wire entries with their `def_syms` frame table. -/
structure GftSpan2Table where
  entries : List GftSpan2WireEntry
  defSyms : List (List Char)
  deriving DecidableEq, Repr

def emitGftSpan2Entry (zone : Zone) (defSymId : Nat)
    (rec : OutlineSpanRecord) : GftSpan2WireEntry :=
  { irNodeId := rec.entity_id
    fileId := rec.origin_span.fileId
    byteStart := rec.origin_span.startByte
    byteEnd := rec.origin_span.endByte
    sugarOrigin := rec.epoch
    passOrigin := rec.entity_id
    zone := zone
    kind := 0
    defSymId := defSymId }

def emitGftSpan2Aux (zone : Zone) (nextSymId : Nat) :
    List OutlineSpanRecord → List GftSpan2WireEntry × List (List Char)
  | [] => ([], [])
  | r :: rs =>
    let (es, syms) := emitGftSpan2Aux zone (nextSymId + 1) rs
    (emitGftSpan2Entry zone nextSymId r :: es,
     outlineIdent r.epoch r.entity_id :: syms)

def emitGftSpan2 (zone : Zone) (recs : List OutlineSpanRecord) : GftSpan2Table :=
  let (es, syms) := emitGftSpan2Aux zone 0 recs
  { entries := es, defSyms := syms }

def restoreGftSpan2OriginAux :
    List GftSpan2WireEntry → List (List Char) → List Char → Option SourceSpan
  | [], _, _ => none
  | _, [], _ => none
  | e :: es, sym :: syms, frame =>
    if sym = frame then
      some { fileId := e.fileId, startByte := e.byteStart, endByte := e.byteEnd }
    else
      restoreGftSpan2OriginAux es syms frame

def restoreGftSpan2Origin (tbl : GftSpan2Table) (frame : List Char) : Option SourceSpan :=
  restoreGftSpan2OriginAux tbl.entries tbl.defSyms frame

def locateGftSpan2FrameAux :
    List GftSpan2WireEntry → List (List Char) → Nat → Nat → Option (List Char)
  | [], _, _, _ => none
  | _, [], _, _ => none
  | e :: es, sym :: syms, epoch, entityId =>
    if e.sugarOrigin = epoch ∧ e.passOrigin = entityId then
      some sym
    else
      locateGftSpan2FrameAux es syms epoch entityId

def locateGftSpan2Frame (tbl : GftSpan2Table) (epoch entityId : Nat) : Option (List Char) :=
  locateGftSpan2FrameAux tbl.entries tbl.defSyms epoch entityId

theorem restoreGftSpan2OriginAux_emit_eq (zone : Zone) (recs : List OutlineSpanRecord)
    (frame : List Char) :
    ∀ nextSymId : Nat,
      let p := emitGftSpan2Aux zone nextSymId recs
      restoreGftSpan2OriginAux p.1 p.2 frame = lookup_origin (emit_span recs) frame := by
  induction recs with
  | nil =>
    intro _
    rfl
  | cons hd _ ih =>
    intro nextSymId
    simp only [emitGftSpan2Aux, emitGftSpan2Entry, restoreGftSpan2OriginAux,
      emit_span, List.map_cons, lookup_origin, emitSpanEntry]
    split
    · rfl
    · exact ih (nextSymId + 1)

theorem locateGftSpan2FrameAux_emit (zone : Zone) (recs : List OutlineSpanRecord)
    (rec : OutlineSpanRecord) (hUnique : UniqueFrames recs) (hMem : rec ∈ recs) :
    ∀ nextSymId : Nat,
      let p := emitGftSpan2Aux zone nextSymId recs
      locateGftSpan2FrameAux p.1 p.2 rec.epoch rec.entity_id =
        some (outlineIdent rec.epoch rec.entity_id) := by
  induction recs with
  | nil =>
    cases hMem
  | cons hd _ ih =>
    intro nextSymId
    rcases hUnique with ⟨hHeadNe, hTlUnique⟩
    simp only [emitGftSpan2Aux, emitGftSpan2Entry, locateGftSpan2FrameAux]
    split
    · next hEq =>
      rcases hEq with ⟨hE, hI⟩
      rw [hE, hI]
    · next hNe =>
      rcases List.mem_cons.mp hMem with rfl | hInTl
      · exact absurd ⟨rfl, rfl⟩ hNe
      · exact ih hTlUnique hInTl (nextSymId + 1)

theorem gftspan2_bidirectional_roundtrip
    (zone : Zone) (recs : List OutlineSpanRecord) (rec : OutlineSpanRecord)
    (hUnique : UniqueFrames recs) (hMem : rec ∈ recs) :
    let tbl := emitGftSpan2 zone recs
    let frame := outlineIdent rec.epoch rec.entity_id
    locateGftSpan2Frame tbl rec.epoch rec.entity_id = some frame ∧
    restoreGftSpan2Origin tbl frame = some rec.origin_span ∧
    decodeOutlineChars frame = some (rec.epoch, rec.entity_id) := by
  refine ⟨?_, ?_, decodeOutlineChars_outlineIdent rec.epoch rec.entity_id⟩
  · exact locateGftSpan2FrameAux_emit zone recs rec hUnique hMem 0
  · unfold restoreGftSpan2Origin emitGftSpan2
    rw [restoreGftSpan2OriginAux_emit_eq zone recs (outlineIdent rec.epoch rec.entity_id) 0]
    exact gftspan1_trace_roundtrip recs rec hUnique hMem

end Gift.OutliningAnd3ZoneClosure
