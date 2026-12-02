-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(VerificationAndTCB)
/-! # Gift Wall 2 TCB: `GFC1 v2` Proof Kernel Formalization (Gift Doc 95) -/

namespace GiftWall2Gfc1

-- 1. Syntax: Ground Terms and Formulas
inductive Term where
  | var : Nat → Term
  | intLit : Int → Term
  | add : Term → Term → Term
  | app1 : Nat → Term → Term
  | ctor : Nat → Term → Term
  | mapSelect : Term → Term → Term
  | mapStore : Term → Term → Term → Term
  deriving DecidableEq, Repr

def constEval? : Term → Option Int
  | .intLit n => some n
  | .add t1 t2 =>
    match constEval? t1, constEval? t2 with
    | some n1, some n2 => some (n1 + n2)
    | _, _ => none
  | _ => none

inductive Formula where
  | bot : Formula
  | top : Formula
  | eq : Term → Term → Formula
  | neq : Term → Term → Formula
  | le : Term → Term → Formula
  | not : Formula → Formula
  | clause : List Formula → Formula
  deriving Repr

mutual
  def Formula.beq : Formula → Formula → Bool
    | .bot, .bot | .top, .top => true
    | .eq a1 b1, .eq a2 b2
    | .neq a1 b1, .neq a2 b2
    | .le a1 b1, .le a2 b2 =>
      decide (a1 = a2) && decide (b1 = b2)
    | .not f1, .not f2 => Formula.beq f1 f2
    | .clause l1, .clause l2 => Formula.listBeq l1 l2
    | _, _ => false

  def Formula.listBeq : List Formula → List Formula → Bool
    | [], [] => true
    | x :: xs, y :: ys => Formula.beq x y && Formula.listBeq xs ys
    | _, _ => false
end

mutual
  theorem Formula.beq_eq_true_iff : ∀ f1 f2 : Formula, Formula.beq f1 f2 = true ↔ f1 = f2
    | .bot, .bot | .top, .top | .eq _ _, .eq _ _ | .neq _ _, .neq _ _ | .le _ _, .le _ _ =>
      by simp [Formula.beq]
    | .not f1, .not f2 => by simp [Formula.beq, Formula.beq_eq_true_iff f1 f2]
    | .clause l1, .clause l2 => by simp [Formula.beq, Formula.listBeq_eq_true_iff l1 l2]
    | .bot, .top | .bot, .eq _ _ | .bot, .neq _ _ | .bot, .le _ _ | .bot, .not _
    | .bot, .clause _
    | .top, .bot | .top, .eq _ _ | .top, .neq _ _ | .top, .le _ _ | .top, .not _
    | .top, .clause _
    | .eq _ _, .bot | .eq _ _, .top | .eq _ _, .neq _ _ | .eq _ _, .le _ _ | .eq _ _, .not _
    | .eq _ _, .clause _
    | .neq _ _, .bot | .neq _ _, .top | .neq _ _, .eq _ _ | .neq _ _, .le _ _
    | .neq _ _, .not _ | .neq _ _, .clause _
    | .le _ _, .bot | .le _ _, .top | .le _ _, .eq _ _ | .le _ _, .neq _ _ | .le _ _, .not _
    | .le _ _, .clause _
    | .not _, .bot | .not _, .top | .not _, .eq _ _ | .not _, .neq _ _ | .not _, .le _ _
    | .not _, .clause _
    | .clause _, .bot | .clause _, .top | .clause _, .eq _ _ | .clause _, .neq _ _
    | .clause _, .le _ _ | .clause _, .not _ =>
      by simp [Formula.beq]

  theorem Formula.listBeq_eq_true_iff :
      ∀ l1 l2 : List Formula, Formula.listBeq l1 l2 = true ↔ l1 = l2
    | [], [] | [], _ :: _ | _ :: _, [] => by simp [Formula.listBeq]
    | x :: xs, y :: ys => by
      simp [Formula.listBeq, Formula.beq_eq_true_iff x y, Formula.listBeq_eq_true_iff xs ys]
end

instance : DecidableEq Formula := fun f1 f2 =>
  if h : Formula.beq f1 f2 = true then isTrue ((Formula.beq_eq_true_iff f1 f2).mp h)
  else isFalse (fun heq => h ((Formula.beq_eq_true_iff f1 f2).mpr heq))

-- 2. First-Order Interpretation (`Model`) and Satisfaction (`Sat`)
structure Model where
  Dom : Type
  evalVar : Nat → Dom
  evalInt : Int → Dom
  evalAdd : Dom → Dom → Dom
  evalFn1 : Nat → Dom → Dom
  evalCtor : Nat → Dom → Dom
  evalSelect : Dom → Dom → Dom
  evalStore : Dom → Dom → Dom → Dom
  leRel : Dom → Dom → Prop
  evalAdd_int : ∀ a b : Int, evalAdd (evalInt a) (evalInt b) = evalInt (a + b)
  le_int : ∀ a b : Int, leRel (evalInt a) (evalInt b) ↔ a ≤ b
  le_add_compat : ∀ a b c d : Dom, leRel a b → leRel c d → leRel (evalAdd a c) (evalAdd b d)
  ctor_disjoint : ∀ t1 t2 : Nat, ∀ a b : Dom, t1 ≠ t2 → evalCtor t1 a ≠ evalCtor t2 b
  select_store_same : ∀ m k v : Dom, evalSelect (evalStore m k v) k = v
  select_store_diff :
    ∀ m k1 k2 v : Dom, k1 ≠ k2 → evalSelect (evalStore m k1 v) k2 = evalSelect m k2

def evalTerm (M : Model) : Term → M.Dom
  | .var x => M.evalVar x
  | .intLit n => M.evalInt n
  | .add t1 t2 => M.evalAdd (evalTerm M t1) (evalTerm M t2)
  | .app1 fn arg => M.evalFn1 fn (evalTerm M arg)
  | .ctor tag arg => M.evalCtor tag (evalTerm M arg)
  | .mapSelect m k => M.evalSelect (evalTerm M m) (evalTerm M k)
  | .mapStore m k v => M.evalStore (evalTerm M m) (evalTerm M k) (evalTerm M v)

theorem evalTerm_constEval (M : Model) : ∀ (t : Term) (n : Int),
    constEval? t = some n → evalTerm M t = M.evalInt n
  | .intLit _, _, h => by simp [constEval?] at h; subst h; rfl
  | .add t1 t2, _, h => by
    simp [constEval?] at h
    cases h1 : constEval? t1 with
    | none => simp [h1] at h
    | some n1 =>
      cases h2 : constEval? t2 with
      | none => simp [h1, h2] at h
      | some n2 =>
        simp [h1, h2] at h; subst h
        simp [evalTerm, evalTerm_constEval M t1 n1 h1, evalTerm_constEval M t2 n2 h2, M.evalAdd_int]
  | .var _, _, h | .app1 _ _, _, h | .ctor _ _, _, h
  | .mapSelect _ _, _, h | .mapStore _ _ _, _, h => by
    simp [constEval?] at h

mutual
  def Sat (M : Model) : Formula → Prop
    | .bot => False
    | .top => True
    | .eq t1 t2 => evalTerm M t1 = evalTerm M t2
    | .neq t1 t2 => evalTerm M t1 ≠ evalTerm M t2
    | .le t1 t2 => M.leRel (evalTerm M t1) (evalTerm M t2)
    | .not f => ¬ Sat M f
    | .clause fs => SatClause M fs

  def SatClause (M : Model) : List Formula → Prop
    | [] => False
    | f :: fs => Sat M f ∨ SatClause M fs
end

theorem satClause_iff (M : Model) : ∀ fs : List Formula, SatClause M fs ↔ ∃ f ∈ fs, Sat M f
  | [] => by simp [SatClause]
  | f :: fs => by simp only [SatClause, List.mem_cons, exists_eq_or_imp, satClause_iff M fs]

-- Consistency of `Model`
inductive StdVal where
  | vInt : Int → StdVal
  | vCtor : Nat → StdVal → StdVal
  | vMap : List (StdVal × StdVal) → StdVal

mutual
  def StdVal.beq : StdVal → StdVal → Bool
    | .vInt a, .vInt b => decide (a = b)
    | .vCtor t1 a1, .vCtor t2 a2 => decide (t1 = t2) && StdVal.beq a1 a2
    | .vMap l1, .vMap l2 => StdVal.listPairBeq l1 l2
    | _, _ => false

  def StdVal.listPairBeq : List (StdVal × StdVal) → List (StdVal × StdVal) → Bool
    | [], [] => true
    | (k1, v1) :: xs, (k2, v2) :: ys =>
      StdVal.beq k1 k2 && StdVal.beq v1 v2 && StdVal.listPairBeq xs ys
    | _, _ => false
end

mutual
  theorem StdVal.beq_eq_true_iff : ∀ a b : StdVal, StdVal.beq a b = true ↔ a = b
    | .vInt _, .vInt _ => by simp [StdVal.beq]
    | .vCtor _ a1, .vCtor _ a2 => by simp [StdVal.beq, StdVal.beq_eq_true_iff a1 a2]
    | .vMap l1, .vMap l2 => by simp [StdVal.beq, StdVal.listPairBeq_eq_true_iff l1 l2]
    | .vInt _, .vCtor _ _ | .vInt _, .vMap _ | .vCtor _ _, .vInt _ | .vCtor _ _, .vMap _
    | .vMap _, .vInt _ | .vMap _, .vCtor _ _ => by simp [StdVal.beq]

  theorem StdVal.listPairBeq_eq_true_iff :
      ∀ l1 l2 : List (StdVal × StdVal), StdVal.listPairBeq l1 l2 = true ↔ l1 = l2
    | [], [] | [], _ :: _ | _ :: _, [] => by simp [StdVal.listPairBeq]
    | (k1, v1) :: xs, (k2, v2) :: ys => by
      simp [StdVal.listPairBeq, StdVal.beq_eq_true_iff k1 k2, StdVal.beq_eq_true_iff v1 v2,
            StdVal.listPairBeq_eq_true_iff xs ys]
end

instance : DecidableEq StdVal := fun a b =>
  if h : StdVal.beq a b = true then isTrue ((StdVal.beq_eq_true_iff a b).mp h)
  else isFalse (fun heq => h ((StdVal.beq_eq_true_iff a b).mpr heq))

def StdVal.toInt : StdVal → Int
  | .vInt n => n
  | _ => 0

def StdVal.mapLookup (k : StdVal) : List (StdVal × StdVal) → StdVal
  | [] => .vInt 0
  | (k', v') :: rest => if k = k' then v' else StdVal.mapLookup k rest

def StdVal.select (m k : StdVal) : StdVal :=
  match m with
  | .vMap es => StdVal.mapLookup k es
  | _ => .vInt 0

def StdVal.store (m k v : StdVal) : StdVal :=
  match m with
  | .vMap es => .vMap ((k, v) :: es)
  | _ => .vMap [(k, v)]

def stdModel : Model where
  Dom := StdVal
  evalVar := fun _ => .vInt 0
  evalInt := StdVal.vInt
  evalAdd := fun a b => .vInt (a.toInt + b.toInt)
  evalFn1 := fun _ x => x
  evalCtor := StdVal.vCtor
  evalSelect := StdVal.select
  evalStore := StdVal.store
  leRel := fun a b => a.toInt ≤ b.toInt
  evalAdd_int := fun _ _ => rfl
  le_int := fun _ _ => Iff.rfl
  le_add_compat := fun _ _ _ _ h1 h2 => Int.add_le_add h1 h2
  ctor_disjoint := fun _ _ _ _ hne heq => hne (StdVal.vCtor.inj heq).1
  select_store_same := by
    intro m k v
    cases m <;> simp [StdVal.select, StdVal.store, StdVal.mapLookup]
  select_store_diff := by
    intro m k1 k2 v hne
    have hne' : k2 ≠ k1 := fun h => hne h.symm
    cases m <;> simp [StdVal.select, StdVal.store, StdVal.mapLookup, hne']

theorem model_consistent : Nonempty Model := ⟨stdModel⟩

-- 3. `GFC1 v2` Proof Rules and Proof Steps
inductive Rule where
  | assume : Nat → Rule
  | topIntro : Rule
  | refl : Term → Rule
  | symm : Nat → Rule
  | trans : Nat → Nat → Rule
  | cong1 : Nat → Nat → Rule
  | adtDisjoint : Nat → Nat → Term → Term → Rule
  | mapSelectSame : Term → Term → Term → Rule
  | mapSelectDiff : Nat → Term → Term → Rule
  | farkasAdd : Nat → Nat → Rule
  | farkasBot : Nat → Rule
  | leSubst : Nat → Nat → Nat → Rule
  | resolution : Nat → Nat → Formula → Rule
  | contradiction : Nat → Nat → Rule
  | eqNeqContra : Nat → Nat → Rule
  | neqToNotEq : Nat → Rule
  | unitClause : Nat → Rule
  | unitElim : Nat → Rule
  deriving DecidableEq, Repr

structure Step where
  rule : Rule
  conclusion : Formula
  deriving DecidableEq, Repr

-- 4. Individual Proof Rule Soundness Theorems
theorem rule_top_sound (M : Model) : Sat M Formula.top := trivial
theorem rule_refl_sound (M : Model) (t : Term) : Sat M (.eq t t) := rfl
theorem rule_symm_sound (M : Model) {t1 t2 : Term} (h : Sat M (.eq t1 t2)) :
    Sat M (.eq t2 t1) := h.symm
theorem rule_trans_sound (M : Model) {t1 t2 t3 : Term}
    (h1 : Sat M (.eq t1 t2)) (h2 : Sat M (.eq t2 t3)) :
    Sat M (.eq t1 t3) := h1.trans h2

theorem rule_cong1_sound (M : Model) (fn : Nat) {a b : Term} (h : Sat M (.eq a b)) :
    Sat M (.eq (.app1 fn a) (.app1 fn b)) := by simp only [Sat, evalTerm] at h ⊢; rw [h]

theorem rule_adtDisjoint_sound (M : Model) {tag1 tag2 : Nat} (a b : Term) (hne : tag1 ≠ tag2) :
    Sat M (.neq (.ctor tag1 a) (.ctor tag2 b)) :=
  M.ctor_disjoint tag1 tag2 (evalTerm M a) (evalTerm M b) hne

theorem rule_mapSelectSame_sound (M : Model) (m k v : Term) :
    Sat M (.eq (.mapSelect (.mapStore m k v) k) v) :=
  M.select_store_same (evalTerm M m) (evalTerm M k) (evalTerm M v)

theorem rule_mapSelectDiff_sound (M : Model) (m v : Term) {k1 k2 : Term}
    (hne : Sat M (.neq k1 k2)) :
    Sat M (.eq (.mapSelect (.mapStore m k1 v) k2) (.mapSelect m k2)) :=
  M.select_store_diff (evalTerm M m) (evalTerm M k1) (evalTerm M k2) (evalTerm M v) hne

theorem rule_farkasAdd_sound (M : Model) {a b c d : Term}
    (h1 : Sat M (.le a b)) (h2 : Sat M (.le c d)) :
    Sat M (.le (.add a c) (.add b d)) :=
  M.le_add_compat (evalTerm M a) (evalTerm M b) (evalTerm M c) (evalTerm M d) h1 h2

theorem rule_farkasBot_sound (M : Model) {t1 t2 : Term} {n1 n2 : Int} (hle : Sat M (.le t1 t2))
    (hc1 : constEval? t1 = some n1) (hc2 : constEval? t2 = some n2) (hgt : n1 > n2) :
    Sat M Formula.bot := by
  simp only [Sat] at hle ⊢
  rw [evalTerm_constEval M t1 n1 hc1, evalTerm_constEval M t2 n2 hc2] at hle
  have := (M.le_int n1 n2).mp hle; omega

theorem rule_leSubst_sound (M : Model) {a a' b b' : Term}
    (hL : Sat M (.eq a a')) (hR : Sat M (.eq b b')) (hle : Sat M (.le a b)) :
    Sat M (.le a' b') := by
  simp only [Sat] at hL hR hle ⊢; rw [← hL, ← hR]; exact hle

def resolveLiterals (c1 c2 : List Formula) (pivot : Formula) : List Formula :=
  (c1.filter (fun l => decide (l ≠ pivot))) ++ (c2.filter (fun l => decide (l ≠ Formula.not pivot)))

def resolveFormula (c1 c2 : List Formula) (pivot : Formula) : Formula :=
  let res := resolveLiterals c1 c2 pivot
  if res.isEmpty then Formula.bot else Formula.clause res

theorem rule_resolution_sound (M : Model) (c1 c2 : List Formula) (pivot : Formula)
    (h1 : Sat M (.clause c1)) (h2 : Sat M (.clause c2)) : Sat M (resolveFormula c1 c2 pivot) := by
  have hRes : ∃ f ∈ resolveLiterals c1 c2 pivot, Sat M f := by
    by_cases hp : Sat M pivot
    · rcases (satClause_iff M c2).mp h2 with ⟨l, hlMem, hlSat⟩
      refine ⟨l, ?_, hlSat⟩
      simp only [resolveLiterals, List.mem_append, List.mem_filter, decide_eq_true_eq]
      exact Or.inr ⟨hlMem, fun heq => (heq ▸ hlSat) hp⟩
    · rcases (satClause_iff M c1).mp h1 with ⟨l, hlMem, hlSat⟩
      refine ⟨l, ?_, hlSat⟩
      simp only [resolveLiterals, List.mem_append, List.mem_filter, decide_eq_true_eq]
      exact Or.inl ⟨hlMem, fun heq => hp (heq ▸ hlSat)⟩
  unfold resolveFormula; dsimp only; split
  · rename_i hEmpty
    rcases hRes with ⟨_, hfMem, _⟩
    cases hEq : resolveLiterals c1 c2 pivot with
    | nil => rw [hEq] at hfMem; cases hfMem
    | cons _ _ => rw [hEq] at hEmpty; simp at hEmpty
  · exact (satClause_iff M (resolveLiterals c1 c2 pivot)).mpr hRes

theorem rule_contradiction_sound (M : Model) {p : Formula} (hp : Sat M p) (hnp : Sat M (.not p)) :
    Sat M Formula.bot := hnp hp
theorem rule_eqNeqContra_sound (M : Model) {t1 t2 : Term} (heq : Sat M (.eq t1 t2))
    (hneq : Sat M (.neq t1 t2)) : Sat M Formula.bot := hneq heq
theorem rule_neqToNotEq_sound (M : Model) {t1 t2 : Term} (h : Sat M (.neq t1 t2)) :
    Sat M (.not (.eq t1 t2)) := h
theorem rule_unitClause_sound (M : Model) {f : Formula} (h : Sat M f) :
    Sat M (.clause [f]) := Or.inl h
theorem rule_unitElim_sound (M : Model) {f : Formula} (h : Sat M (.clause [f])) : Sat M f :=
  h.elim id False.elim

-- 5. Executable Decidable Topological-DAG Verifier
def lookupFormula (env : List Formula) (idx : Nat) : Option Formula :=
  if h : idx < env.length then some env[idx] else none

theorem lookupFormula_mem {env : List Formula} {idx : Nat} {f : Formula}
    (h : lookupFormula env idx = some f) : f ∈ env := by
  unfold lookupFormula at h; split at h
  · rename_i hlt; injection h with heq; subst heq; exact List.getElem_mem hlt
  · cases h

def verifyStep (env : List Formula) (step : Step) : Bool :=
  match step.rule with
  | .assume idx =>
    match lookupFormula env idx with
    | some f => decide (step.conclusion = f)
    | none => false
  | .topIntro => decide (step.conclusion = .top)
  | .refl t => decide (step.conclusion = .eq t t)
  | .symm i =>
    match lookupFormula env i with
    | some (.eq t1 t2) => decide (step.conclusion = .eq t2 t1)
    | _ => false
  | .trans i j =>
    match lookupFormula env i, lookupFormula env j with
    | some (.eq t1 t2), some (.eq t2' t3) =>
      decide (t2 = t2') && decide (step.conclusion = .eq t1 t3)
    | _, _ => false
  | .cong1 fn i =>
    match lookupFormula env i with
    | some (.eq a b) => decide (step.conclusion = .eq (.app1 fn a) (.app1 fn b))
    | _ => false
  | .adtDisjoint tag1 tag2 a b =>
    decide (tag1 ≠ tag2) && decide (step.conclusion = .neq (.ctor tag1 a) (.ctor tag2 b))
  | .mapSelectSame m k v => decide (step.conclusion = .eq (.mapSelect (.mapStore m k v) k) v)
  | .mapSelectDiff i m v =>
    match lookupFormula env i with
    | some (.neq k1 k2) =>
      decide (step.conclusion = .eq (.mapSelect (.mapStore m k1 v) k2) (.mapSelect m k2))
    | _ => false
  | .farkasAdd i j =>
    match lookupFormula env i, lookupFormula env j with
    | some (.le a b), some (.le c d) => decide (step.conclusion = .le (.add a c) (.add b d))
    | _, _ => false
  | .farkasBot i =>
    match lookupFormula env i with
    | some (.le t1 t2) =>
      match constEval? t1, constEval? t2 with
      | some n1, some n2 => decide (n1 > n2) && decide (step.conclusion = .bot)
      | _, _ => false
    | _ => false
  | .leSubst eqL eqR leIdx =>
    match lookupFormula env eqL, lookupFormula env eqR, lookupFormula env leIdx with
    | some (.eq a a'), some (.eq b b'), some (.le a2 b2) =>
      decide (a = a2) && decide (b = b2) && decide (step.conclusion = .le a' b')
    | _, _, _ => false
  | .resolution i j pivot =>
    match lookupFormula env i, lookupFormula env j with
    | some (.clause c1), some (.clause c2) => decide (step.conclusion = resolveFormula c1 c2 pivot)
    | _, _ => false
  | .contradiction i j =>
    match lookupFormula env i, lookupFormula env j with
    | some p, some (.not p') => decide (p = p') && decide (step.conclusion = .bot)
    | _, _ => false
  | .eqNeqContra i j =>
    match lookupFormula env i, lookupFormula env j with
    | some (.eq t1 t2), some (.neq t1' t2') =>
      decide (t1 = t1') && decide (t2 = t2') && decide (step.conclusion = .bot)
    | _, _ => false
  | .neqToNotEq i =>
    match lookupFormula env i with
    | some (.neq t1 t2) => decide (step.conclusion = .not (.eq t1 t2))
    | _ => false
  | .unitClause i =>
    match lookupFormula env i with
    | some f => decide (step.conclusion = .clause [f])
    | _ => false
  | .unitElim i =>
    match lookupFormula env i with
    | some (.clause [f]) => decide (step.conclusion = f)
    | _ => false

def verifySteps (env : List Formula) : List Step → Option (List Formula)
  | [] => some env
  | s :: rest => if verifyStep env s then verifySteps (env ++ [s.conclusion]) rest else none

def verifyProof (premises : List Formula) (steps : List Step) (target : Formula) : Bool :=
  match verifySteps premises steps with
  | none => false
  | some _ =>
    match steps.getLast? with
    | none => false
    | some lastStep => decide (lastStep.conclusion = target)

-- 6. Main Soundness & Linear-Time Verification Theorems
theorem verifyStep_sound (M : Model) (env : List Formula) (step : Step)
    (hEnv : ∀ f ∈ env, Sat M f) (hVer : verifyStep env step = true) :
    Sat M step.conclusion := by
  rcases step with ⟨rule, conc⟩
  unfold verifyStep at hVer; dsimp only at hVer ⊢
  cases rule with
  | assume idx =>
    cases hL : lookupFormula env idx with
    | none => simp [hL] at hVer
    | some f => simp [hL] at hVer; rw [hVer]; exact hEnv f (lookupFormula_mem hL)
  | topIntro => simp at hVer; rw [hVer]; exact rule_top_sound M
  | refl t => simp at hVer; rw [hVer]; exact rule_refl_sound M t
  | symm i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f <;> simp [hL] at hVer
      rw [hVer]
      exact rule_symm_sound M (hEnv _ (lookupFormula_mem hL))
  | trans i j =>
    cases h1 : lookupFormula env i with
    | none => simp [h1] at hVer
    | some f1 =>
      cases f1 <;> simp [h1] at hVer
      cases h2 : lookupFormula env j with
      | none => simp [h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h2] at hVer
        rcases hVer with ⟨ht2, hConc⟩; subst ht2; rw [hConc]
        exact rule_trans_sound M (hEnv _ (lookupFormula_mem h1)) (hEnv _ (lookupFormula_mem h2))
  | cong1 fn i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f <;> simp [hL] at hVer
      rw [hVer]
      exact rule_cong1_sound M fn (hEnv _ (lookupFormula_mem hL))
  | adtDisjoint _ _ a b =>
    simp at hVer; rcases hVer with ⟨hne, hConc⟩; rw [hConc]; exact rule_adtDisjoint_sound M a b hne
  | mapSelectSame m k v => simp at hVer; rw [hVer]; exact rule_mapSelectSame_sound M m k v
  | mapSelectDiff i m v =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f <;> simp [hL] at hVer
      rw [hVer]
      exact rule_mapSelectDiff_sound M m v (hEnv _ (lookupFormula_mem hL))
  | farkasAdd i j =>
    cases h1 : lookupFormula env i with
    | none => simp [h1] at hVer
    | some f1 =>
      cases f1 <;> simp [h1] at hVer
      cases h2 : lookupFormula env j with
      | none => simp [h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h2] at hVer
        rw [hVer]
        exact rule_farkasAdd_sound M
          (hEnv _ (lookupFormula_mem h1)) (hEnv _ (lookupFormula_mem h2))
  | farkasBot i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f with
      | le t1 t2 =>
        simp [hL] at hVer
        cases hc1 : constEval? t1 with
        | none => simp [hc1] at hVer
        | some _ =>
          cases hc2 : constEval? t2 with
          | none => simp [hc1, hc2] at hVer
          | some _ =>
            simp [hc1, hc2] at hVer; rcases hVer with ⟨hgt, hConc⟩; rw [hConc]
            exact rule_farkasBot_sound M (hEnv _ (lookupFormula_mem hL)) hc1 hc2 hgt
      | _ => simp [hL] at hVer
  | leSubst eqL eqR leIdx =>
    cases h1 : lookupFormula env eqL with
    | none => simp [h1] at hVer
    | some f1 =>
      cases f1 <;> simp [h1] at hVer
      cases h2 : lookupFormula env eqR with
      | none => simp [h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h2] at hVer
        cases h3 : lookupFormula env leIdx with
        | none => simp [h3] at hVer
        | some f3 =>
          cases f3 <;> simp [h3] at hVer
          rcases hVer with ⟨⟨ha, hb⟩, hConc⟩; subst ha; subst hb; rw [hConc]
          exact rule_leSubst_sound M (hEnv _ (lookupFormula_mem h1))
            (hEnv _ (lookupFormula_mem h2)) (hEnv _ (lookupFormula_mem h3))
  | resolution i j pivot =>
    cases h1 : lookupFormula env i with
    | none => simp [h1] at hVer
    | some f1 =>
      cases f1 <;> simp [h1] at hVer
      cases h2 : lookupFormula env j with
      | none => simp [h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h2] at hVer
        rw [hVer]
        exact rule_resolution_sound M _ _ pivot
          (hEnv _ (lookupFormula_mem h1)) (hEnv _ (lookupFormula_mem h2))
  | contradiction i j =>
    cases h1 : lookupFormula env i with
    | none => simp [h1] at hVer
    | some _ =>
      cases h2 : lookupFormula env j with
      | none => simp [h1, h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h1, h2] at hVer
        rcases hVer with ⟨hp, hConc⟩; subst hp; rw [hConc]
        exact rule_contradiction_sound M
          (hEnv _ (lookupFormula_mem h1)) (hEnv _ (lookupFormula_mem h2))
  | eqNeqContra i j =>
    cases h1 : lookupFormula env i with
    | none => simp [h1] at hVer
    | some f1 =>
      cases f1 <;> simp [h1] at hVer
      cases h2 : lookupFormula env j with
      | none => simp [h2] at hVer
      | some f2 =>
        cases f2 <;> simp [h2] at hVer
        rcases hVer with ⟨⟨ht1, ht2⟩, hConc⟩; subst ht1; subst ht2; rw [hConc]
        exact rule_eqNeqContra_sound M
          (hEnv _ (lookupFormula_mem h1)) (hEnv _ (lookupFormula_mem h2))
  | neqToNotEq i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f <;> simp [hL] at hVer
      rw [hVer]
      exact rule_neqToNotEq_sound M (hEnv _ (lookupFormula_mem hL))
  | unitClause i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some _ =>
      simp [hL] at hVer
      rw [hVer]
      exact rule_unitClause_sound M (hEnv _ (lookupFormula_mem hL))
  | unitElim i =>
    cases hL : lookupFormula env i with
    | none => simp [hL] at hVer
    | some f =>
      cases f with
      | clause ls =>
        cases ls with
        | cons _ rest =>
          cases rest <;> simp [hL] at hVer
          rw [hVer]
          exact rule_unitElim_sound M (hEnv _ (lookupFormula_mem hL))
        | nil => simp [hL] at hVer
      | _ => simp [hL] at hVer

theorem verifySteps_sound (M : Model) :
    ∀ (steps : List Step) (env finalEnv : List Formula),
      (∀ f ∈ env, Sat M f) → verifySteps env steps = some finalEnv → ∀ f ∈ finalEnv, Sat M f
  | [], _, _, hEnv, hVer => by simp [verifySteps] at hVer; subst hVer; exact hEnv
  | s :: rest, env, finalEnv, hEnv, hVer => by
    unfold verifySteps at hVer; split at hVer
    · rename_i hStep
      refine verifySteps_sound M rest (env ++ [s.conclusion]) finalEnv (fun f hf => ?_) hVer
      simp only [List.mem_append, List.mem_singleton] at hf
      rcases hf with hf | rfl
      · exact hEnv f hf
      · exact verifyStep_sound M env s hEnv hStep
    · cases hVer

theorem verifySteps_last_mem :
    ∀ (steps : List Step) (env finalEnv : List Formula) (lastStep : Step),
      verifySteps env steps = some finalEnv → steps.getLast? = some lastStep →
      lastStep.conclusion ∈ finalEnv
  | [], _, _, _, _, hLast => by simp at hLast
  | s :: rest, env, finalEnv, lastStep, hVer, hLast => by
    unfold verifySteps at hVer; split at hVer
    · cases rest with
      | nil => simp [verifySteps] at hVer; simp at hLast; subst hLast; subst hVer; simp
      | cons s2 rest2 =>
        exact verifySteps_last_mem (s2 :: rest2) (env ++ [s.conclusion]) finalEnv lastStep hVer
          (by simpa using hLast)
    · cases hVer

theorem verifyProof_sound (premises : List Formula) (steps : List Step) (target : Formula)
    (hVer : verifyProof premises steps target = true) :
    ∀ M : Model, (∀ p ∈ premises, Sat M p) → Sat M target := by
  intro M hPrem; unfold verifyProof at hVer
  cases hSteps : verifySteps premises steps with
  | none => simp [hSteps] at hVer
  | some finalEnv =>
    simp [hSteps] at hVer
    cases hLast : steps.getLast? with
    | none => simp [hLast] at hVer
    | some lastStep =>
      simp [hLast] at hVer; rw [← hVer]
      exact verifySteps_sound M steps premises finalEnv hPrem hSteps lastStep.conclusion
        (verifySteps_last_mem steps premises finalEnv lastStep hSteps hLast)

theorem verifyProof_unsat_sound (premises : List Formula) (steps : List Step)
    (hVer : verifyProof premises steps Formula.bot = true) :
    ¬ ∃ M : Model, ∀ p ∈ premises, Sat M p := by
  rintro ⟨M, hM⟩; exact verifyProof_sound premises steps Formula.bot hVer M hM

def verifyStepsCount (env : List Formula) : List Step → Nat
  | [] => 0
  | s :: rest => if verifyStep env s then 1 + verifyStepsCount (env ++ [s.conclusion]) rest else 1

theorem verifyStepsCount_eq_length_of_some :
    ∀ (steps : List Step) (env finalEnv : List Formula),
      verifySteps env steps = some finalEnv → verifyStepsCount env steps = steps.length
  | [], _, _, _ => rfl
  | s :: rest, env, finalEnv, hVer => by
    unfold verifySteps at hVer; unfold verifyStepsCount; split at hVer
    · rename_i hStep
      simp [hStep,
        verifyStepsCount_eq_length_of_some rest (env ++ [s.conclusion]) finalEnv hVer,
        Nat.add_comm]
    · cases hVer

theorem verifyProof_linear_steps (premises : List Formula) (steps : List Step) (target : Formula)
    (hVer : verifyProof premises steps target = true) :
    verifyStepsCount premises steps = steps.length := by
  unfold verifyProof at hVer
  cases hSteps : verifySteps premises steps with
  | none => simp [hSteps] at hVer
  | some finalEnv => exact verifyStepsCount_eq_length_of_some steps premises finalEnv hSteps

end GiftWall2Gfc1
