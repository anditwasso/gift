-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M5) @discipline(DataAndTooling) @axis(GrammarAndTooling)
/-! # Gift 18: Salsa 2022 Incremental Compilation & Content-Addressed Proof Cache Soundness -/

namespace Gift18

/-! ## Section 1: Salsa 2022 Acyclic Query Graph & From-Scratch Evaluation -/

abbrev QueryId := Nat
abbrev Inputs := QueryId → Int

structure QueryGraph where
  isInput       : QueryId → Bool
  rank          : QueryId → Nat
  deps          : QueryId → List QueryId
  compute       : QueryId → (QueryId → Int) → Int
  input_no_deps : ∀ q, isInput q = true → deps q = []
  acyclic       : ∀ q d, d ∈ deps q → rank d < rank q
  compute_ext   : ∀ q env₁ env₂,
    (∀ d, d ∈ deps q → env₁ d = env₂ d) → compute q env₁ = compute q env₂

def evalFreshAux (G : QueryGraph) (inputs : Inputs) : Nat → QueryId → Int
  | 0, q => if G.isInput q then inputs q else 0
  | fuel + 1, q =>
    if G.isInput q then inputs q else G.compute q (fun d => evalFreshAux G inputs fuel d)

def evalFresh (G : QueryGraph) (inputs : Inputs) (q : QueryId) : Int :=
  evalFreshAux G inputs (G.rank q + 1) q

theorem evalFreshAux_fuel_indep (G : QueryGraph) (inputs : Inputs) :
    ∀ n q f₁ f₂, G.rank q ≤ n → n + 1 ≤ f₁ → n + 1 ≤ f₂ →
      evalFreshAux G inputs f₁ q = evalFreshAux G inputs f₂ q := by
  intro n; induction n with
  | zero =>
    intro q f₁ f₂ hq hf₁ hf₂
    cases f₁ with
    | zero => omega
    | succ _ =>
      cases f₂ with
      | zero => omega
      | succ _ =>
        simp only [evalFreshAux]
        split
        · rfl
        · exact G.compute_ext _ _ _ fun d hd => by
            have := G.acyclic q d hd
            omega
  | succ n ih =>
    intro q f₁ f₂ hq hf₁ hf₂
    cases f₁ with
    | zero => omega
    | succ f₁' =>
      cases f₂ with
      | zero => omega
      | succ f₂' =>
        simp only [evalFreshAux]
        split
        · rfl
        · exact G.compute_ext _ _ _ fun d hd => by
            have := G.acyclic q d hd
            exact ih d f₁' f₂' (by omega) (by omega) (by omega)

theorem evalFresh_input (G : QueryGraph) (inputs : Inputs) (q : QueryId)
    (h : G.isInput q = true) : evalFresh G inputs q = inputs q := by
  simp [evalFresh, evalFreshAux, h]

theorem evalFresh_derived (G : QueryGraph) (inputs : Inputs) (q : QueryId)
    (h : G.isInput q = false) :
    evalFresh G inputs q = G.compute q (evalFresh G inputs) := by
  simp only [evalFresh, evalFreshAux, h, Bool.false_eq_true, ↓reduceIte]
  exact G.compute_ext _ _ _ fun d hd => by
    have := G.acyclic q d hd
    exact evalFreshAux_fuel_indep G inputs (G.rank d) d (G.rank q) (G.rank d + 1)
      (Nat.le_refl _) (by omega) (Nat.le_refl _)

/-- Early cutoff soundness: unchanged dependencies preserve derived query values. -/
theorem early_cutoff_sound (G : QueryGraph) (oldInputs newInputs : Inputs) (q : QueryId)
    (cachedVal : Int) (hDerived : G.isInput q = false)
    (hCached : cachedVal = evalFresh G oldInputs q)
    (hDepsEq : ∀ d, d ∈ G.deps q → evalFresh G newInputs d = evalFresh G oldInputs d) :
    cachedVal = evalFresh G newInputs q := by
  rw [hCached, evalFresh_derived G oldInputs q hDerived, evalFresh_derived G newInputs q hDerived]
  exact G.compute_ext q _ _ fun d hd => (hDepsEq d hd).symm

/-! ## Section 2: Salsa 2022 Memoized Incremental Database & Validation -/

structure MemoEntry where
  val        : Int
  verifiedAt : Nat
  changedAt  : Nat
  deriving DecidableEq, Repr

structure MemoDb (G : QueryGraph) where
  rev            : Nat
  inputs         : Inputs
  inputChangedAt : QueryId → Nat
  memo           : QueryId → Option MemoEntry

namespace MemoDb

def init (G : QueryGraph) (initInputs : Inputs) : MemoDb G :=
  { rev := 0, inputs := initInputs, inputChangedAt := fun _ => 0, memo := fun _ => none }

def setMemo {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) : MemoDb G :=
  { db with memo := fun x => if x = q then some e else db.memo x }

def setInput {G : QueryGraph} (db : MemoDb G) (q : QueryId) (newVal : Int) : MemoDb G :=
  let nextRev := db.rev + 1
  { rev := nextRev
    inputs := fun x => if x = q then newVal else db.inputs x
    inputChangedAt := fun x =>
      if x = q then (if newVal == db.inputs q then db.inputChangedAt q else nextRev)
      else db.inputChangedAt x
    memo := db.memo }

def readMemoVal {G : QueryGraph} (db : MemoDb G) (q : QueryId) : Int :=
  match db.memo q with
  | some e => e.val
  | none => 0

def allDepsUnchanged {G : QueryGraph} (db : MemoDb G) : List QueryId → Nat → Bool
  | [], _ => true
  | d :: ds, v =>
    match db.memo d with
    | some e => (e.changedAt ≤ v) && allDepsUnchanged db ds v
    | none   => false

theorem allDepsUnchanged_true_iff {G : QueryGraph} (db : MemoDb G) (ds : List QueryId) (v : Nat) :
    allDepsUnchanged db ds v = true ↔
      ∀ d, d ∈ ds → ∃ e, db.memo d = some e ∧ e.changedAt ≤ v := by
  induction ds with
  | nil => simp [allDepsUnchanged]
  | cons d ds ih =>
    simp only [allDepsUnchanged, List.mem_cons]
    cases hmd : db.memo d with
    | none =>
      constructor
      · intro h; cases h
      · intro h; obtain ⟨_, he, _⟩ := h d (Or.inl rfl); rw [hmd] at he; cases he
    | some e =>
      simp only [Bool.and_eq_true, decide_eq_true_eq]
      refine ⟨?_, fun h => ⟨?_, ih.mpr fun x hx => h x (Or.inr hx)⟩⟩
      · rintro ⟨hle, hrest⟩ x (rfl | hx)
        · exact ⟨e, hmd, hle⟩
        · exact ih.mp hrest x hx
      · obtain ⟨_, he', hle⟩ := h d (Or.inl rfl); rw [hmd] at he'; cases he'; exact hle

def validateAux (G : QueryGraph) : Nat → MemoDb G → QueryId → MemoDb G
  | 0, db, _ => db
  | fuel + 1, db, q =>
    match db.memo q with
    | some e =>
      if e.verifiedAt == db.rev then db
      else if G.isInput q then
        db.setMemo q { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }
      else
        let db₁ := validateDeps G fuel db (G.deps q)
        if allDepsUnchanged db₁ (G.deps q) e.verifiedAt then
          db₁.setMemo q { val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt }
        else
          let newVal := G.compute q (readMemoVal db₁)
          let newChangedAt := if newVal == e.val then e.changedAt else db₁.rev
          db₁.setMemo q { val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt }
    | none =>
      if G.isInput q then
        db.setMemo q { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }
      else
        let db₁ := validateDeps G fuel db (G.deps q)
        let newVal := G.compute q (readMemoVal db₁)
        db₁.setMemo q { val := newVal, verifiedAt := db₁.rev, changedAt := db₁.rev }
where
  validateDeps (G : QueryGraph) (fuel : Nat) (db : MemoDb G) : List QueryId → MemoDb G
    | [] => db
    | d :: ds => validateDeps G fuel (validateAux G fuel db d) ds

def validate {G : QueryGraph} (db : MemoDb G) (q : QueryId) : MemoDb G :=
  validateAux G (G.rank q + 1) db q

inductive DbOp where
  | setInput (q : QueryId) (newVal : Int)
  | validate (q : QueryId)
  deriving DecidableEq, Repr

def stepOp {G : QueryGraph} (db : MemoDb G) : DbOp → MemoDb G
  | .setInput q v => if G.isInput q then db.setInput q v else db
  | .validate q   => db.validate q

def runOps {G : QueryGraph} (db : MemoDb G) : List DbOp → MemoDb G
  | [] => db
  | op :: ops => runOps (db.stepOp op) ops

/-! ## Section 3: Salsa 2022 Fundamental Invariant & Soundness Proofs -/

abbrev RevHistory := Nat → Inputs

structure DbValid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) : Prop where
  hist_curr : hist db.rev = db.inputs
  input_stable :
    ∀ q, G.isInput q = true →
      db.inputChangedAt q ≤ db.rev ∧
      (∀ t, db.inputChangedAt q ≤ t → t ≤ db.rev → hist t q = db.inputs q)
  memo_bounds :
    ∀ q e, db.memo q = some e → e.changedAt ≤ e.verifiedAt ∧ e.verifiedAt ≤ db.rev
  memo_sound :
    ∀ q e, db.memo q = some e → e.val = evalFresh G (hist e.verifiedAt) q
  memo_dep_verified :
    ∀ q e d, db.memo q = some e → d ∈ G.deps q →
      ∃ e_d, db.memo d = some e_d ∧ e.verifiedAt ≤ e_d.verifiedAt
  memo_backdate_stable :
    ∀ p e_p d e_d, db.memo p = some e_p → d ∈ G.deps p → db.memo d = some e_d →
      e_d.changedAt ≤ e_p.verifiedAt → evalFresh G (hist e_p.verifiedAt) d = e_d.val

theorem init_valid (G : QueryGraph) (initInputs : Inputs) :
    DbValid G (fun _ => initInputs) (MemoDb.init G initInputs) where
  hist_curr := rfl
  input_stable := fun _ _ => ⟨Nat.le_refl 0, fun _ _ _ => rfl⟩
  memo_bounds := by intro _ _ h; cases h
  memo_sound := by intro _ _ h; cases h
  memo_dep_verified := by intro _ _ _ h; cases h
  memo_backdate_stable := by intro _ _ _ _ h; cases h

theorem setInput_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G)
    (q : QueryId) (newVal : Int) (hValid : DbValid G hist db) :
    ∃ hist', DbValid G hist' (db.setInput q newVal) := by
  let inputs' : Inputs := fun x => if x = q then newVal else db.inputs x
  let hist' : RevHistory := fun t => if t ≤ db.rev then hist t else inputs'
  refine ⟨hist', ⟨?_, ?_, ?_, ?_, hValid.memo_dep_verified, ?_⟩⟩
  · simp only [setInput, hist']; have hgt : ¬(db.rev + 1 ≤ db.rev) := by omega
    simp [hgt, inputs']
  · intro x hx; simp only [setInput]
    obtain ⟨hle, hstab⟩ := hValid.input_stable x hx
    by_cases hxq : x = q
    · subst hxq; simp only [↓reduceIte]
      by_cases hEq : newVal = db.inputs x
      · simp only [hEq, beq_self_eq_true, ↓reduceIte]
        refine ⟨by omega, fun t ht₁ _ => ?_⟩
        simp only [hist', inputs']; by_cases htr : t ≤ db.rev
        · simp only [htr, ↓reduceIte]; exact hstab t ht₁ htr
        · simp [htr, hEq]
      · have hbeq : (newVal == db.inputs x) = false := beq_false_of_ne hEq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        refine ⟨Nat.le_refl _, fun t ht₁ ht₂ => ?_⟩
        have htEq : t = db.rev + 1 := by omega
        subst htEq; have hgt : ¬(db.rev + 1 ≤ db.rev) := by omega
        simp [hist', hgt, inputs']
    · simp only [hxq, ↓reduceIte]
      refine ⟨by omega, fun t ht₁ _ => ?_⟩
      simp only [hist', inputs']; by_cases htr : t ≤ db.rev
      · simp only [htr, ↓reduceIte]; exact hstab t ht₁ htr
      · simp [htr, hxq]
  · intro x e hm; obtain ⟨h1, h2⟩ := hValid.memo_bounds x e hm
    exact ⟨h1, by simp only [setInput]; omega⟩
  · intro x e hm; obtain ⟨_, h2⟩ := hValid.memo_bounds x e hm
    have hhist : hist' e.verifiedAt = hist e.verifiedAt := by simp [hist', h2]
    rw [hhist]; exact hValid.memo_sound x e hm
  · intro p e_p d e_d hmp hd hmd hle; obtain ⟨_, h2⟩ := hValid.memo_bounds p e_p hmp
    have hhist : hist' e_p.verifiedAt = hist e_p.verifiedAt := by simp [hist', h2]
    rw [hhist]; exact hValid.memo_backdate_stable p e_p d e_d hmp hd hmd hle

@[simp] theorem setMemo_inputs {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) :
    (db.setMemo q e).inputs = db.inputs := rfl

theorem setMemo_input_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G)
    (q : QueryId) (hValid : DbValid G hist db) (hIn : G.isInput q = true) :
    DbValid G hist
      (db.setMemo q
        { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }) := by
  let eNew : MemoEntry :=
    { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }
  obtain ⟨hInLe, hInStab⟩ := hValid.input_stable q hIn
  refine ⟨hValid.hist_curr, hValid.input_stable, ?_, ?_, ?_, ?_⟩
  · intro x e hm; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq
      simp only [↓reduceIte, Option.some.injEq] at hm
      subst hm
      exact ⟨hInLe, Nat.le_refl _⟩
    · simp only [hxq, ↓reduceIte] at hm; exact hValid.memo_bounds x e hm
  · intro x e hm; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
      rw [evalFresh_input G (hist db.rev) x hIn, hValid.hist_curr]
    · simp only [hxq, ↓reduceIte] at hm; exact hValid.memo_sound x e hm
  · intro x e d hm hd; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq; rw [G.input_no_deps x hIn] at hd; cases hd
    · simp only [hxq, ↓reduceIte] at hm
      obtain ⟨e_d, hmd, hle⟩ := hValid.memo_dep_verified x e d hm hd
      by_cases hdq : d = q
      · subst hdq; exact ⟨eNew, by simp [setMemo, eNew], (hValid.memo_bounds x e hm).2⟩
      · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
  · intro p e_p d e_d hmp hd hmd hle; simp only [setMemo] at hmp hmd
    by_cases hpq : p = q
    · subst hpq; rw [G.input_no_deps p hIn] at hd; cases hd
    · simp only [hpq, ↓reduceIte] at hmp
      by_cases hdq : d = q
      · subst hdq; simp only [↓reduceIte, Option.some.injEq] at hmd; subst hmd
        rw [evalFresh_input G (hist e_p.verifiedAt) d hIn]
        exact hInStab e_p.verifiedAt hle (hValid.memo_bounds p e_p hmp).2
      · simp only [hdq, ↓reduceIte] at hmd
        exact hValid.memo_backdate_stable p e_p d e_d hmp hd hmd hle

private theorem setMemo_derived_valid (G : QueryGraph) (hist : RevHistory) (db₁ : MemoDb G)
    (q : QueryId) (eNew : MemoEntry) (hValid1 : DbValid G hist db₁)
    (hDepsVer : ∀ d, d ∈ G.deps q → ∃ e_d, db₁.memo d = some e_d ∧ e_d.verifiedAt = db₁.rev)
    (hVer : eNew.verifiedAt = db₁.rev) (hChg : eNew.changedAt ≤ db₁.rev)
    (hVal : eNew.val = evalFresh G (hist db₁.rev) q)
    (hBack : ∀ p e_p, p ≠ q → db₁.memo p = some e_p → q ∈ G.deps p →
      eNew.changedAt ≤ e_p.verifiedAt → evalFresh G (hist e_p.verifiedAt) q = eNew.val) :
    DbValid G hist (db₁.setMemo q eNew) := by
  refine ⟨hValid1.hist_curr, hValid1.input_stable, ?_, ?_, ?_, ?_⟩
  · intro x e' hm; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq
      simp only [↓reduceIte, Option.some.injEq] at hm
      subst hm
      rw [hVer]
      exact ⟨hChg, Nat.le_refl _⟩
    · simp only [hxq, ↓reduceIte] at hm; exact hValid1.memo_bounds x e' hm
  · intro x e' hm; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm; rw [hVer]; exact hVal
    · simp only [hxq, ↓reduceIte] at hm; exact hValid1.memo_sound x e' hm
  · intro x e' d hm hd; simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
      obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
      have hdneq : d ≠ x := fun h => by subst h; have := G.acyclic d d hd; omega
      exact ⟨e_d, by simp [setMemo, hdneq, hmd], by rw [hVer, hvd]; exact Nat.le_refl _⟩
    · simp only [hxq, ↓reduceIte] at hm
      obtain ⟨e_d, hmd, hle⟩ := hValid1.memo_dep_verified x e' d hm hd
      by_cases hdq : d = q
      · subst hdq
        exact ⟨eNew, by simp [setMemo], by rw [hVer]; exact (hValid1.memo_bounds x e' hm).2⟩
      · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
  · intro p e_p d e_d hmp hd hmd hle; simp only [setMemo] at hmp hmd
    by_cases hpq : p = q
    · subst hpq; simp only [↓reduceIte, Option.some.injEq] at hmp; subst hmp
      have hdneq : d ≠ p := fun h => by subst h; have := G.acyclic d d hd; omega
      simp only [hdneq, ↓reduceIte] at hmd
      obtain ⟨_, hmd', hvd'⟩ := hDepsVer d hd; rw [hmd'] at hmd; cases hmd
      have hs := hValid1.memo_sound d e_d hmd'; rw [hvd'] at hs; rw [hVer]; exact hs.symm
    · simp only [hpq, ↓reduceIte] at hmp
      by_cases hdq : d = q
      · subst hdq; simp only [↓reduceIte, Option.some.injEq] at hmd; subst hmd
        exact hBack p e_p hpq hmp hd hle
      · simp only [hdq, ↓reduceIte] at hmd
        exact hValid1.memo_backdate_stable p e_p d e_d hmp hd hmd hle

private theorem setMemo_frame {G : QueryGraph} (db db₁ : MemoDb G) (q : QueryId) (eNew : MemoEntry)
    (hr : db₁.rev = db.rev) (hi : db₁.inputs = db.inputs)
    (hc : db₁.inputChangedAt = db.inputChangedAt)
    (hrank : ∀ x, G.rank q < G.rank x → db₁.memo x = db.memo x)
    (hver : ∀ x e', db.memo x = some e' → e'.verifiedAt = db.rev → db₁.memo x = some e')
    (hneVer : ∀ e', db.memo q = some e' → e'.verifiedAt ≠ db.rev) :
    let db' := db₁.setMemo q eNew
    db'.rev = db.rev ∧ db'.inputs = db.inputs ∧ db'.inputChangedAt = db.inputChangedAt ∧
    (∀ x, G.rank q < G.rank x → db'.memo x = db.memo x) ∧
    (∀ x e', db.memo x = some e' → e'.verifiedAt = db.rev → db'.memo x = some e') :=
  ⟨hr, hi, hc,
   fun x hx => by
     have hne : x ≠ q := fun h => by subst h; omega
     simp only [setMemo, hne, ↓reduceIte]; exact hrank x hx,
   fun x e' hmx hve' => by
     have hne : x ≠ q := fun h => by subst h; exact hneVer e' hmx hve'
     simp only [setMemo, hne, ↓reduceIte]; exact hver x e' hmx hve'⟩

theorem validateAux_frame (G : QueryGraph) :
    ∀ fuel (db : MemoDb G) (q : QueryId),
      let db' := validateAux G fuel db q
      db'.rev = db.rev ∧ db'.inputs = db.inputs ∧ db'.inputChangedAt = db.inputChangedAt ∧
      (∀ x, G.rank q < G.rank x → db'.memo x = db.memo x) ∧
      (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
  intro fuel; induction fuel with
  | zero => intro db q; simp [validateAux]; exact fun _ _ h _ => h
  | succ fuel ih =>
    have ihDeps : ∀ (db : MemoDb G) (ds : List QueryId) (bound : Nat),
        (∀ d, d ∈ ds → G.rank d < bound) →
        let db' := validateAux.validateDeps G fuel db ds
        db'.rev = db.rev ∧ db'.inputs = db.inputs ∧ db'.inputChangedAt = db.inputChangedAt ∧
        (∀ x, bound ≤ G.rank x → db'.memo x = db.memo x) ∧
        (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
      intro db ds bound hbound; induction ds generalizing db with
      | nil => simp [validateAux.validateDeps]; exact fun _ _ h _ => h
      | cons d ds ihds =>
        simp only [validateAux.validateDeps]
        obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ := ih db d
        obtain ⟨hr2, hi2, hc2, hrank2, hver2⟩ :=
          ihds (validateAux G fuel db d) (fun d' hd' => hbound d' (List.mem_cons_of_mem d hd'))
        exact ⟨by rw [hr2, hr1], by rw [hi2, hi1], by rw [hc2, hc1],
          fun x hx => by
            rw [hrank2 x hx, hrank1 x (Nat.lt_of_lt_of_le (hbound d List.mem_cons_self) hx)],
          fun x e hmx hve => hver2 x e (hver1 x e hmx hve) (by rw [hr1]; exact hve)⟩
    intro db q; simp only [validateAux]
    cases hmq : db.memo q with
    | some e =>
      by_cases hveq : e.verifiedAt = db.rev
      · simp [hveq]; exact fun _ _ h _ => h
      · have hbeq : (e.verifiedAt == db.rev) = false := beq_false_of_ne hveq
        have hneVer : ∀ e', db.memo q = some e' → e'.verifiedAt ≠ db.rev := fun _ h => by
          rw [hmq] at h
          cases h
          exact hveq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        cases G.isInput q with
        | true =>
          simp only [↓reduceIte]
          exact setMemo_frame db db q _ rfl rfl rfl (fun _ _ => rfl) (fun _ _ h _ => h) hneVer
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ :=
            ihDeps db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
          split <;>
            exact setMemo_frame db _ q _ hr1 hi1 hc1
              (fun x hx => hrank1 x (Nat.le_of_lt hx)) hver1 hneVer
    | none =>
      have hneVer : ∀ e', db.memo q = some e' → e'.verifiedAt ≠ db.rev := fun _ h => by
        rw [hmq] at h
        cases h
      cases G.isInput q with
      | true =>
        simp only [↓reduceIte]
        exact setMemo_frame db db q _ rfl rfl rfl (fun _ _ => rfl) (fun _ _ h _ => h) hneVer
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ :=
          ihDeps db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
        exact setMemo_frame db _ q _ hr1 hi1 hc1
          (fun x hx => hrank1 x (Nat.le_of_lt hx)) hver1 hneVer

theorem validateDeps_frame (G : QueryGraph) (fuel : Nat) (db : MemoDb G) (ds : List QueryId)
    (bound : Nat) (hbound : ∀ d, d ∈ ds → G.rank d < bound) :
    let db' := validateAux.validateDeps G fuel db ds
    db'.rev = db.rev ∧ db'.inputs = db.inputs ∧ db'.inputChangedAt = db.inputChangedAt ∧
    (∀ x, bound ≤ G.rank x → db'.memo x = db.memo x) ∧
    (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
  induction ds generalizing db with
  | nil => simp [validateAux.validateDeps]; exact fun _ _ h _ => h
  | cons d ds ihds =>
    simp only [validateAux.validateDeps]
    obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ := validateAux_frame G fuel db d
    obtain ⟨hr2, hi2, hc2, hrank2, hver2⟩ :=
      ihds (validateAux G fuel db d) (fun d' hd' => hbound d' (List.mem_cons_of_mem d hd'))
    exact ⟨by rw [hr2, hr1], by rw [hi2, hi1], by rw [hc2, hc1],
      fun x hx => by
        rw [hrank2 x hx, hrank1 x (Nat.lt_of_lt_of_le (hbound d List.mem_cons_self) hx)],
      fun x e hmx hve => hver2 x e (hver1 x e hmx hve) (by rw [hr1]; exact hve)⟩

private theorem setMemo_input_post (G : QueryGraph) (hist : RevHistory) (db : MemoDb G)
    (q : QueryId) (hValid : DbValid G hist db) (hIn : G.isInput q = true) :
    let db' := db.setMemo q
      { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }
    DbValid G hist db' ∧
    (∃ e', db'.memo q = some e' ∧ e'.verifiedAt = db'.rev ∧ e'.val = evalFresh G db'.inputs q) :=
  ⟨setMemo_input_valid G hist db q hValid hIn,
   ⟨{ val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q },
    by simp [setMemo], rfl, by simp only [setMemo_inputs]; rw [evalFresh_input G db.inputs q hIn]⟩⟩

private theorem compute_readMemoVal_eq (G : QueryGraph) (hist : RevHistory) (db₁ : MemoDb G)
    (q : QueryId) (hIn : G.isInput q = false) (hValid1 : DbValid G hist db₁)
    (hDepsVer : ∀ d, d ∈ G.deps q → ∃ e_d, db₁.memo d = some e_d ∧ e_d.verifiedAt = db₁.rev) :
    G.compute q (readMemoVal db₁) = evalFresh G (hist db₁.rev) q := by
  rw [evalFresh_derived G (hist db₁.rev) q hIn]
  apply G.compute_ext; intro d hd
  obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
  simp only [readMemoVal, hmd]
  have hs := hValid1.memo_sound d e_d hmd; rw [hvd] at hs; exact hs

theorem validateAux_sound (G : QueryGraph) (hist : RevHistory) :
    ∀ fuel (db : MemoDb G) (q : QueryId),
      DbValid G hist db → G.rank q + 1 ≤ fuel →
      let db' := validateAux G fuel db q
      DbValid G hist db' ∧
      (∃ e', db'.memo q = some e' ∧ e'.verifiedAt = db'.rev ∧
        e'.val = evalFresh G db'.inputs q) := by
  intro fuel; induction fuel with
  | zero => intro _ _ _ hfuel; omega
  | succ fuel ih =>
    have ihDeps : ∀ (db : MemoDb G) (ds : List QueryId),
        DbValid G hist db → (∀ d, d ∈ ds → G.rank d + 1 ≤ fuel) →
        let db' := validateAux.validateDeps G fuel db ds
        DbValid G hist db' ∧
        (∀ d, d ∈ ds → ∃ e_d, db'.memo d = some e_d ∧ e_d.verifiedAt = db'.rev) := by
      intro db ds hValid hds; induction ds generalizing db with
      | nil => simp only [validateAux.validateDeps]; exact ⟨hValid, fun _ h => by cases h⟩
      | cons d ds ihds =>
        simp only [validateAux.validateDeps]
        obtain ⟨hValid1, ⟨e_d, hmd1, hvd1, _⟩⟩ := ih db d hValid (hds d List.mem_cons_self)
        have hdsFuel : ∀ d', d' ∈ ds → G.rank d' + 1 ≤ fuel :=
          fun d' hd' => hds d' (List.mem_cons_of_mem d hd')
        obtain ⟨hValid2, hAll2⟩ := ihds (validateAux G fuel db d) hValid1 hdsFuel
        obtain ⟨hr2, _, _, _, hver2⟩ :=
          validateDeps_frame G fuel (validateAux G fuel db d) ds fuel
            (fun d' hd' => by have := hdsFuel d' hd'; omega)
        refine ⟨hValid2, fun x hx => ?_⟩
        cases List.mem_cons.mp hx with
        | inl hxd => subst hxd; exact ⟨e_d, hver2 x e_d hmd1 hvd1, by rw [hr2]; exact hvd1⟩
        | inr hxds => exact hAll2 x hxds
    intro db q hValid hfuel; simp only [validateAux]
    cases hmq : db.memo q with
    | some e =>
      by_cases hveq : e.verifiedAt = db.rev
      · simp only [hveq, beq_self_eq_true, ↓reduceIte]
        have hs := hValid.memo_sound q e hmq; rw [hveq, hValid.hist_curr] at hs
        exact ⟨hValid, ⟨e, hmq, hveq, hs⟩⟩
      · have hbeq : (e.verifiedAt == db.rev) = false := beq_false_of_ne hveq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        cases hIn : G.isInput q with
        | true => simp only [↓reduceIte]; exact setMemo_input_post G hist db q hValid hIn
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          have hdepsFuel : ∀ d, d ∈ G.deps q → G.rank d + 1 ≤ fuel := fun d hd => by
            have := G.acyclic q d hd
            omega
          obtain ⟨hValid1, hDepsVer⟩ := ihDeps db (G.deps q) hValid hdepsFuel
          obtain ⟨hr1, _, _, hrank1, _⟩ :=
            validateDeps_frame G fuel db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
          generalize hdb₁ : validateAux.validateDeps G fuel db (G.deps q) = db₁ at *
          have hmq1 : db₁.memo q = some e := by rw [hrank1 q (Nat.le_refl _), hmq]
          have heBounds := hValid1.memo_bounds q e hmq1
          have heLt : e.verifiedAt < db₁.rev := by
            have hne : e.verifiedAt ≠ db₁.rev := by rw [hr1]; exact hveq
            omega
          cases hCutoff : allDepsUnchanged db₁ (G.deps q) e.verifiedAt with
          | true =>
            simp only [↓reduceIte]
            have hUnch := (allDepsUnchanged_true_iff db₁ (G.deps q) e.verifiedAt).mp hCutoff
            have hValCurr : e.val = evalFresh G (hist db₁.rev) q := by
              apply early_cutoff_sound G (hist e.verifiedAt) (hist db₁.rev) q e.val hIn
                (hValid1.memo_sound q e hmq1)
              intro d hd
              obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
              obtain ⟨_, hmd', hcd'⟩ := hUnch d hd; rw [hmd] at hmd'; cases hmd'
              have hOld := hValid1.memo_backdate_stable q e d e_d hmq1 hd hmd hcd'
              have hNew := hValid1.memo_sound d e_d hmd; rw [hvd] at hNew; rw [hOld, hNew]
            have hV2 := setMemo_derived_valid G hist db₁ q
              { val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt }
              hValid1 hDepsVer rfl (Nat.le_trans heBounds.1 heBounds.2) hValCurr
              (fun p e_p _ hmp hd hle => hValid1.memo_backdate_stable p e_p q e hmp hd hmq1 hle)
            exact ⟨hV2, ⟨{ val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt },
              by simp [setMemo], rfl,
              by simp only [setMemo_inputs]; rw [← hValid1.hist_curr]; exact hValCurr⟩⟩
          | false =>
            simp only [Bool.false_eq_true, ↓reduceIte]
            generalize hnv : G.compute q (readMemoVal db₁) = newVal at *
            generalize hnca : (if newVal == e.val then e.changedAt else db₁.rev) = newChangedAt at *
            have hNewValEq : newVal = evalFresh G (hist db₁.rev) q := by
              rw [← hnv]; exact compute_readMemoVal_eq G hist db₁ q hIn hValid1 hDepsVer
            have hNewChangedLe : newChangedAt ≤ db₁.rev := by
              rw [← hnca]; split
              · exact Nat.le_trans heBounds.1 heBounds.2
              · exact Nat.le_refl _
            have hV2 := setMemo_derived_valid G hist db₁ q
              { val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt }
              hValid1 hDepsVer rfl hNewChangedLe hNewValEq (by
                intro p e_p _ hmp hd hle
                by_cases hEqVal : newVal = e.val
                · have hca : newChangedAt = e.changedAt := by rw [← hnca]; simp [hEqVal]
                  rw [hca] at hle; rw [hEqVal]
                  exact hValid1.memo_backdate_stable p e_p q e hmp hd hmq1 hle
                · have hbeqV : (newVal == e.val) = false := beq_false_of_ne hEqVal
                  have hca : newChangedAt = db₁.rev := by rw [← hnca]; simp [hbeqV]
                  rw [hca] at hle
                  obtain ⟨_, hmq', hleP⟩ := hValid1.memo_dep_verified p e_p q hmp hd
                  rw [hmq1] at hmq'; cases hmq'; dsimp at hle; omega)
            exact ⟨hV2, ⟨{ val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt },
              by simp [setMemo], rfl,
              by simp only [setMemo_inputs]; rw [← hValid1.hist_curr]; exact hNewValEq⟩⟩
    | none =>
      cases hIn : G.isInput q with
      | true => simp only [↓reduceIte]; exact setMemo_input_post G hist db q hValid hIn
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        have hdepsFuel : ∀ d, d ∈ G.deps q → G.rank d + 1 ≤ fuel := fun d hd => by
          have := G.acyclic q d hd
          omega
        obtain ⟨hValid1, hDepsVer⟩ := ihDeps db (G.deps q) hValid hdepsFuel
        obtain ⟨_, _, _, hrank1, _⟩ :=
          validateDeps_frame G fuel db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
        generalize hdb₁ : validateAux.validateDeps G fuel db (G.deps q) = db₁ at *
        have hmq1 : db₁.memo q = none := by rw [hrank1 q (Nat.le_refl _), hmq]
        generalize hnv : G.compute q (readMemoVal db₁) = newVal at *
        have hNewValEq : newVal = evalFresh G (hist db₁.rev) q := by
          rw [← hnv]; exact compute_readMemoVal_eq G hist db₁ q hIn hValid1 hDepsVer
        have hV2 := setMemo_derived_valid G hist db₁ q
          { val := newVal, verifiedAt := db₁.rev, changedAt := db₁.rev }
          hValid1 hDepsVer rfl (Nat.le_refl _) hNewValEq (fun p e_p _ hmp hd _ => by
            obtain ⟨_, hmq', _⟩ := hValid1.memo_dep_verified p e_p q hmp hd
            rw [hmq1] at hmq'; cases hmq')
        exact ⟨hV2, ⟨{ val := newVal, verifiedAt := db₁.rev, changedAt := db₁.rev },
          by simp [setMemo], rfl,
          by simp only [setMemo_inputs]; rw [← hValid1.hist_curr]; exact hNewValEq⟩⟩

theorem salsa_validate_sound (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) (q : QueryId)
    (hValid : DbValid G hist db) :
    let db' := db.validate q
    DbValid G hist db' ∧
    (∃ e', db'.memo q = some e' ∧ e'.verifiedAt = db'.rev ∧ e'.val = evalFresh G db'.inputs q) :=
  validateAux_sound G hist (G.rank q + 1) db q hValid (Nat.le_refl _)

theorem runOps_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) (ops : List DbOp)
    (hValid : DbValid G hist db) : ∃ hist', DbValid G hist' (db.runOps ops) := by
  induction ops generalizing hist db with
  | nil => exact ⟨hist, hValid⟩
  | cons op ops ih =>
    cases op with
    | setInput q v =>
      simp only [runOps, stepOp]
      cases G.isInput q with
      | true =>
        simp only [↓reduceIte]
        obtain ⟨hist₁, hValid₁⟩ := setInput_valid G hist db q v hValid
        exact ih hist₁ (db.setInput q v) hValid₁
      | false => simp only [Bool.false_eq_true, ↓reduceIte]; exact ih hist db hValid
    | validate q =>
      simp only [runOps, stepOp]
      exact ih hist (db.validate q) (salsa_validate_sound G hist db q hValid).1

/-- Main Salsa 2022 Equivalence Theorem: any current-revision memo entry matches `evalFresh`. -/
theorem salsa_from_scratch_equiv (G : QueryGraph) (initInputs : Inputs) (ops : List DbOp)
    (q : QueryId) (e : MemoEntry)
    (hMemo : ((MemoDb.init G initInputs).runOps ops).memo q = some e)
    (hCurr : e.verifiedAt = ((MemoDb.init G initInputs).runOps ops).rev) :
    e.val = evalFresh G ((MemoDb.init G initInputs).runOps ops).inputs q := by
  obtain ⟨_, hValid⟩ :=
    runOps_valid G (fun _ => initInputs) (MemoDb.init G initInputs) ops (init_valid G initInputs)
  have hs := hValid.memo_sound q e hMemo; rw [hCurr, hValid.hist_curr] at hs; exact hs

theorem salsa_query_after_ops_equiv (G : QueryGraph) (initInputs : Inputs) (ops : List DbOp)
    (q : QueryId) :
    let db := ((MemoDb.init G initInputs).runOps ops).validate q
    ∃ e, db.memo q = some e ∧ e.verifiedAt = db.rev ∧ e.val = evalFresh G db.inputs q := by
  obtain ⟨hist, hValid⟩ :=
    runOps_valid G (fun _ => initInputs) (MemoDb.init G initInputs) ops (init_valid G initInputs)
  exact (salsa_validate_sound G hist ((MemoDb.init G initInputs).runOps ops) q hValid).2

end MemoDb

/-! ## Section 4: Content-Addressed Proof Cache Soundness -/

abbrev Hash := Nat
abbrev SolverVersion := Nat

structure SourceArtifact where
  moduleId : Nat
  content  : String
  deriving DecidableEq, Repr

structure SpecArtifact where
  specId : Nat
  body   : String
  deriving DecidableEq, Repr

structure ProofCert where
  certId    : Nat
  gfc1Bytes : List UInt8
  deriving DecidableEq, Repr

structure CacheKey where
  sourceHash    : Hash
  specHash      : Hash
  solverVersion : SolverVersion
  deriving DecidableEq, Repr

def HashInjective {α : Type} (h : α → Hash) : Prop := ∀ x y, h x = h y → x = y

def mkCacheKey (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact) : CacheKey :=
  { sourceHash := hSrc src, specHash := hSpec spec, solverVersion := ver }

structure CacheEntry where
  key      : CacheKey
  origSrc  : SourceArtifact
  origSpec : SpecArtifact
  cert     : ProofCert
  deriving DecidableEq, Repr

abbrev ProofCache := List CacheEntry

def lookupProof (cache : ProofCache) (key : CacheKey) : Option CacheEntry :=
  cache.find? (fun e => e.key == key)

def insertProof (cache : ProofCache) (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact) (cert : ProofCert) :
    ProofCache :=
  { key := mkCacheKey hSrc hSpec ver src spec
    origSrc := src
    origSpec := spec
    cert := cert } :: cache

theorem list_find?_eq_some {α : Type} (p : α → Bool) :
    ∀ (xs : List α) (x : α), xs.find? p = some x → x ∈ xs ∧ p x = true := by
  intro xs; induction xs with
  | nil => intro _ h; simp [List.find?] at h
  | cons hd _ ih =>
    intro x h; simp only [List.find?] at h
    cases hp : p hd with
    | true => rw [hp] at h; cases h; exact ⟨List.mem_cons_self, hp⟩
    | false => rw [hp] at h; obtain ⟨hmem, hpx⟩ := ih x h; exact ⟨List.mem_cons_of_mem hd hmem, hpx⟩

def CacheSound (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) : Prop :=
  ∀ e, e ∈ cache →
    e.key = mkCacheKey hSrc hSpec e.key.solverVersion e.origSrc e.origSpec ∧
    wall2Verified e.key.solverVersion e.origSrc e.origSpec e.cert

theorem insertProof_sound (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact)
    (cert : ProofCert) (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hVer : wall2Verified ver src spec cert) :
    CacheSound hSrc hSpec wall2Verified (insertProof cache hSrc hSpec ver src spec cert) := by
  intro e hmem; cases List.mem_cons.mp hmem with
  | inl heq => subst heq; exact ⟨rfl, hVer⟩
  | inr htail => exact hSound e htail

/-- Under collision-resistant hashing, any proof cache hit matches the exact verified
    `(src, spec, ver)`. -/
theorem proof_cache_no_stale_hit
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact)
    (entry : CacheEntry) (hInjSrc : HashInjective hSrc) (hInjSpec : HashInjective hSpec)
    (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hHit : lookupProof cache (mkCacheKey hSrc hSpec ver src spec) = some entry) :
    entry.origSrc = src ∧ entry.origSpec = spec ∧
    entry.key.solverVersion = ver ∧ wall2Verified ver src spec entry.cert := by
  obtain ⟨hMem, hBeq⟩ := list_find?_eq_some
    (fun (e : CacheEntry) => e.key == mkCacheKey hSrc hSpec ver src spec) cache entry hHit
  have hKeyEq : entry.key = mkCacheKey hSrc hSpec ver src spec := eq_of_beq hBeq
  obtain ⟨hEntryKey, hEntryVer⟩ := hSound entry hMem
  have hVerEq : entry.key.solverVersion = ver := congrArg CacheKey.solverVersion hKeyEq
  have hSrcEq : entry.origSrc = src :=
    hInjSrc _ _
      ((congrArg CacheKey.sourceHash hEntryKey).symm.trans (congrArg CacheKey.sourceHash hKeyEq))
  have hSpecEq : entry.origSpec = spec :=
    hInjSpec _ _
      ((congrArg CacheKey.specHash hEntryKey).symm.trans (congrArg CacheKey.specHash hKeyEq))
  exact ⟨hSrcEq, hSpecEq, hVerEq, by rw [← hVerEq, ← hSrcEq, ← hSpecEq]; exact hEntryVer⟩

theorem proof_cache_edit_invalidates_source
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src src' : SourceArtifact) (spec : SpecArtifact)
    (hInjSrc : HashInjective hSrc) (hNe : src' ≠ src) :
    mkCacheKey hSrc hSpec ver src' spec ≠ mkCacheKey hSrc hSpec ver src spec :=
  fun hEq => hNe (hInjSrc src' src (congrArg CacheKey.sourceHash hEq))

theorem proof_cache_edit_invalidates_spec
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec spec' : SpecArtifact)
    (hInjSpec : HashInjective hSpec) (hNe : spec' ≠ spec) :
    mkCacheKey hSrc hSpec ver src spec' ≠ mkCacheKey hSrc hSpec ver src spec :=
  fun hEq => hNe (hInjSpec spec' spec (congrArg CacheKey.specHash hEq))

theorem proof_cache_solver_upgrade_invalidates
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver ver' : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact) (hNe : ver' ≠ ver) :
    mkCacheKey hSrc hSpec ver' src spec ≠ mkCacheKey hSrc hSpec ver src spec :=
  fun hEq => hNe (congrArg CacheKey.solverVersion hEq)

/-! ## Section 5: End-to-End Incremental Build + Proof Cache Integration Theorem -/

theorem incremental_verified_build_sound
    (G : QueryGraph) (initInputs : Inputs) (ops : List MemoDb.DbOp)
    (q : QueryId) (e : MemoEntry)
    (hMemo : ((MemoDb.init G initInputs).runOps ops).memo q = some e)
    (hCurr : e.verifiedAt = ((MemoDb.init G initInputs).runOps ops).rev)
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion)
    (src : SourceArtifact) (spec : SpecArtifact) (entry : CacheEntry)
    (hInjSrc : HashInjective hSrc) (hInjSpec : HashInjective hSpec)
    (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hHit : lookupProof cache (mkCacheKey hSrc hSpec ver src spec) = some entry) :
    e.val = evalFresh G ((MemoDb.init G initInputs).runOps ops).inputs q ∧
    entry.origSrc = src ∧ entry.origSpec = spec ∧ wall2Verified ver src spec entry.cert := by
  obtain ⟨hS, hSp, _, hW2⟩ :=
    proof_cache_no_stale_hit hSrc hSpec wall2Verified cache ver src spec entry
      hInjSrc hInjSpec hSound hHit
  exact ⟨MemoDb.salsa_from_scratch_equiv G initInputs ops q e hMemo hCurr, hS, hSp, hW2⟩

end Gift18
