-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M5) @discipline(DataAndTooling) @axis(GrammarAndTooling)
/-!
# Gift 18: Salsa 2022 Incremental Compilation From-Scratch Equivalence & Content-Addressed Proof Cache Soundness

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib, zero `sorry`,
zero custom `axiom`, zero `admit`) verifying two core soundness guarantees of the Gift
compiler and verification toolchain (`gift-lsp` / `gift-verify` / Wall 2):

1. **Salsa 2022 Incremental Compilation From-Scratch Equivalence**:
   - Acyclic query graph (`QueryId := Nat`, `rank : QueryId → Nat`, `deps q` strictly lower rank).
   - Pure from-scratch evaluator `evalFresh : QueryGraph → Inputs → QueryId → Int`.
   - Memoized incremental database `MemoDb` storing `(val, verifiedAt, changedAt)` per query
     at current revision `rev : Nat`, supporting:
     - **Dependency-timestamp early cutoff**: if every `d ∈ deps q` has `changedAt d ≤ verifiedAt q`,
       reuse cached `val` and `changedAt` without recomputing.
     - **Value-equality backdating**: if a dependency changed and recomputation yields the same
       value (`newVal = old.val`), preserve `old.changedAt` so downstream dependents can still
       early-cutoff.
     - **No-op input edit cutoff**: setting an input to its existing value does not advance
       its `changedAt` timestamp.
   - Main theorems: `early_cutoff_sound`, `salsa_validate_sound`, `salsa_from_scratch_equiv`.

2. **Content-Addressed Proof Cache Soundness**:
   - `CacheKey := (sourceHash, specHash, solverVersion)` with collision-free hash assumption
     `HashInjective h`.
   - Cache lookup `lookupProof` and Wall 2 verification soundness invariant `CacheSound`.
   - Main theorems: `proof_cache_no_stale_hit`, `proof_cache_edit_invalidates_source`,
     `proof_cache_edit_invalidates_spec`, `proof_cache_solver_upgrade_invalidates`.

3. **End-to-End Integration**:
   - `incremental_verified_build_sound`: combining Salsa 2022 incremental compilation with
     content-addressed Wall 2 proof caching.
-/

namespace Gift18

/-! ## Section 1: Salsa 2022 Acyclic Query Graph & From-Scratch Evaluation -/

abbrev QueryId := Nat
abbrev Inputs := QueryId → Int

/-- An acyclic Salsa 2022 query graph.
    - `isInput q = true` marks base input queries (e.g., source file slots).
    - `isInput q = false` marks derived queries computed from their dependencies `deps q`.
    - `acyclic` enforces strict rank decrease along every dependency edge.
    - `compute_ext` states that `compute q` depends only on the values of `deps q`. -/
structure QueryGraph where
  isInput       : QueryId → Bool
  rank          : QueryId → Nat
  deps          : QueryId → List QueryId
  compute       : QueryId → (QueryId → Int) → Int
  input_no_deps : ∀ q, isInput q = true → deps q = []
  acyclic       : ∀ q d, d ∈ deps q → rank d < rank q
  compute_ext   : ∀ q env₁ env₂,
    (∀ d, d ∈ deps q → env₁ d = env₂ d) →
    compute q env₁ = compute q env₂

/-- Fuel-indexed from-scratch evaluator. With `fuel ≥ G.rank q + 1`, this computes
    the exact mathematically pure value of query `q` under `inputs`. -/
def evalFreshAux (G : QueryGraph) (inputs : Inputs) : Nat → QueryId → Int
  | 0, q => if G.isInput q then inputs q else 0
  | fuel + 1, q =>
    if G.isInput q then
      inputs q
    else
      G.compute q (fun d => evalFreshAux G inputs fuel d)

/-- Pure from-scratch evaluation of query `q` under `inputs`. -/
def evalFresh (G : QueryGraph) (inputs : Inputs) (q : QueryId) : Int :=
  evalFreshAux G inputs (G.rank q + 1) q

/-- Fuel independence: any fuel `f ≥ G.rank q + 1` yields the exact same result. -/
theorem evalFreshAux_fuel_indep (G : QueryGraph) (inputs : Inputs) :
    ∀ n q f₁ f₂, G.rank q ≤ n → n + 1 ≤ f₁ → n + 1 ≤ f₂ →
      evalFreshAux G inputs f₁ q = evalFreshAux G inputs f₂ q := by
  intro n
  induction n with
  | zero =>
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
        · apply G.compute_ext
          intro d hd
          have hlt := G.acyclic q d hd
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
        · apply G.compute_ext
          intro d hd
          have hlt := G.acyclic q d hd
          exact ih d f₁' f₂' (by omega) (by omega) (by omega)

/-- Unfolding rule for input queries. -/
theorem evalFresh_input (G : QueryGraph) (inputs : Inputs) (q : QueryId)
    (h : G.isInput q = true) :
    evalFresh G inputs q = inputs q := by
  simp [evalFresh, evalFreshAux, h]

/-- Unfolding rule for derived queries. -/
theorem evalFresh_derived (G : QueryGraph) (inputs : Inputs) (q : QueryId)
    (h : G.isInput q = false) :
    evalFresh G inputs q = G.compute q (evalFresh G inputs) := by
  simp only [evalFresh, evalFreshAux, h, Bool.false_eq_true, ↓reduceIte]
  apply G.compute_ext
  intro d hd
  have hlt := G.acyclic q d hd
  exact evalFreshAux_fuel_indep G inputs (G.rank d) d (G.rank q) (G.rank d + 1)
    (Nat.le_refl _) (by omega) (Nat.le_refl _)

/-- **Theorem 1 (`early_cutoff_sound`)**:
    If `q` is a derived query whose cached value was computed under `oldInputs`, and every
    dependency `d ∈ G.deps q` evaluates to the same value under `newInputs` as under
    `oldInputs`, then `cachedVal = evalFresh G newInputs q`. -/
theorem early_cutoff_sound (G : QueryGraph) (oldInputs newInputs : Inputs) (q : QueryId)
    (cachedVal : Int)
    (hDerived : G.isInput q = false)
    (hCached : cachedVal = evalFresh G oldInputs q)
    (hDepsEq : ∀ d, d ∈ G.deps q → evalFresh G newInputs d = evalFresh G oldInputs d) :
    cachedVal = evalFresh G newInputs q := by
  rw [hCached, evalFresh_derived G oldInputs q hDerived, evalFresh_derived G newInputs q hDerived]
  apply G.compute_ext
  intro d hd
  exact (hDepsEq d hd).symm

/-! ## Section 2: Salsa 2022 Memoized Incremental Database & Validation -/

/-- A single memoized query entry storing `(val, verifiedAt, changedAt)`. -/
structure MemoEntry where
  val        : Int
  verifiedAt : Nat
  changedAt  : Nat
  deriving DecidableEq, Repr

/-- Salsa 2022 incremental database state. -/
structure MemoDb (G : QueryGraph) where
  rev            : Nat
  inputs         : Inputs
  inputChangedAt : QueryId → Nat
  memo           : QueryId → Option MemoEntry

namespace MemoDb

/-- Initial empty database at revision 0 with given initial inputs. -/
def init (G : QueryGraph) (initInputs : Inputs) : MemoDb G where
  rev            := 0
  inputs         := initInputs
  inputChangedAt := fun _ => 0
  memo           := fun _ => none

/-- Update the memo table at a single query `q`. -/
def setMemo {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) : MemoDb G :=
  { db with memo := fun x => if x = q then some e else db.memo x }

/-- Edit an input query `q` to `newVal`, incrementing `rev` by 1.
    If `newVal = db.inputs q`, `inputChangedAt q` is preserved (no-op input early cutoff). -/
def setInput {G : QueryGraph} (db : MemoDb G) (q : QueryId) (newVal : Int) : MemoDb G :=
  let nextRev := db.rev + 1
  { rev            := nextRev
    inputs         := fun x => if x = q then newVal else db.inputs x
    inputChangedAt := fun x =>
      if x = q then
        if newVal == db.inputs q then db.inputChangedAt q else nextRev
      else
        db.inputChangedAt x
    memo           := db.memo }

/-- Read the cached value of query `q` (defaults to 0 if uncached; only called after validation). -/
def readMemoVal {G : QueryGraph} (db : MemoDb G) (q : QueryId) : Int :=
  match db.memo q with
  | some e => e.val
  | none   => 0

/-- Check whether every dependency `d ∈ ds` has a memo entry with `changedAt ≤ verifiedAt`. -/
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
  | nil =>
    simp [allDepsUnchanged]
  | cons d ds ih =>
    simp only [allDepsUnchanged, List.mem_cons]
    cases hmd : db.memo d with
    | none =>
      constructor
      · intro h; cases h
      · intro h
        obtain ⟨e, he, _⟩ := h d (Or.inl rfl)
        rw [hmd] at he
        cases he
    | some e =>
      simp only [Bool.and_eq_true, decide_eq_true_eq]
      constructor
      · rintro ⟨hle, hrest⟩ x (rfl | hx)
        · exact ⟨e, hmd, hle⟩
        · exact ih.mp hrest x hx
      · intro h
        refine ⟨?_, ih.mpr (fun x hx => h x (Or.inr hx))⟩
        obtain ⟨e', he', hle⟩ := h d (Or.inl rfl)
        rw [hmd] at he'
        cases he'
        exact hle

/-- Fuel-indexed Salsa 2022 incremental validation with:
    1. Fast-path return when already verified at `db.rev`.
    2. Dependency-timestamp early cutoff (`allDepsUnchanged`).
    3. Value-equality backdating (`if newVal == e.val then e.changedAt else db₁.rev`). -/
def validateAux (G : QueryGraph) : Nat → MemoDb G → QueryId → MemoDb G
  | 0, db, _ => db
  | fuel + 1, db, q =>
    match db.memo q with
    | some e =>
      if e.verifiedAt == db.rev then
        db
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

/-- Top-level Salsa 2022 incremental query validation. -/
def validate {G : QueryGraph} (db : MemoDb G) (q : QueryId) : MemoDb G :=
  validateAux G (G.rank q + 1) db q

/-- Sequence of database operations: either an input edit or an incremental query validation. -/
inductive DbOp where
  | setInput (q : QueryId) (newVal : Int)
  | validate (q : QueryId)
  deriving DecidableEq, Repr

/-- Apply a single database operation (input edits only apply to input queries). -/
def stepOp {G : QueryGraph} (db : MemoDb G) : DbOp → MemoDb G
  | .setInput q v => if G.isInput q then db.setInput q v else db
  | .validate q   => db.validate q

/-- Apply a list of database operations in order. -/
def runOps {G : QueryGraph} (db : MemoDb G) : List DbOp → MemoDb G
  | [] => db
  | op :: ops => runOps (db.stepOp op) ops

/-! ## Section 3: Salsa 2022 Fundamental Invariant & Soundness Proofs -/

/-- Revision history tracking the input map at every past revision `0 .. db.rev`. -/
abbrev RevHistory := Nat → Inputs

/-- The Salsa 2022 Database Invariant relating a live `MemoDb` to its revision history `hist`.
    Crucially, `memo_backdate_stable` captures why BOTH dependency-timestamp early cutoff AND
    value-equality backdating remain sound across arbitrary revision gaps. -/
structure DbValid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) : Prop where
  hist_curr :
    hist db.rev = db.inputs
  input_stable :
    ∀ q, G.isInput q = true →
      db.inputChangedAt q ≤ db.rev ∧
      (∀ t, db.inputChangedAt q ≤ t → t ≤ db.rev → hist t q = db.inputs q)
  memo_bounds :
    ∀ q e, db.memo q = some e →
      e.changedAt ≤ e.verifiedAt ∧ e.verifiedAt ≤ db.rev
  memo_sound :
    ∀ q e, db.memo q = some e →
      e.val = evalFresh G (hist e.verifiedAt) q
  memo_dep_verified :
    ∀ q e d, db.memo q = some e → d ∈ G.deps q →
      ∃ e_d, db.memo d = some e_d ∧ e.verifiedAt ≤ e_d.verifiedAt
  memo_backdate_stable :
    ∀ p e_p d e_d,
      db.memo p = some e_p →
      d ∈ G.deps p →
      db.memo d = some e_d →
      e_d.changedAt ≤ e_p.verifiedAt →
      evalFresh G (hist e_p.verifiedAt) d = e_d.val

/-- Initial database satisfies `DbValid` with constant history `fun _ => initInputs`. -/
theorem init_valid (G : QueryGraph) (initInputs : Inputs) :
    DbValid G (fun _ => initInputs) (MemoDb.init G initInputs) where
  hist_curr := rfl
  input_stable := by
    intro q _
    exact ⟨Nat.le_refl 0, fun _ _ _ => rfl⟩
  memo_bounds := by intro q e h; cases h
  memo_sound := by intro q e h; cases h
  memo_dep_verified := by intro q e d h; cases h
  memo_backdate_stable := by intro p e_p d e_d h; cases h

/-- `setInput` preserves `DbValid` under the extended revision history. -/
theorem setInput_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G)
    (q : QueryId) (newVal : Int)
    (hValid : DbValid G hist db) :
    ∃ hist', DbValid G hist' (db.setInput q newVal) := by
  let inputs' : Inputs := fun x => if x = q then newVal else db.inputs x
  let hist' : RevHistory := fun t => if t ≤ db.rev then hist t else inputs'
  refine ⟨hist', ?_⟩
  constructor
  · simp only [setInput, hist']
    have hgt : ¬(db.rev + 1 ≤ db.rev) := by omega
    simp [hgt, inputs']
  · intro x hx
    simp only [setInput]
    obtain ⟨hle, hstab⟩ := hValid.input_stable x hx
    by_cases hxq : x = q
    · subst hxq
      simp only [↓reduceIte]
      by_cases hEq : newVal = db.inputs x
      · simp only [hEq, beq_self_eq_true, ↓reduceIte]
        refine ⟨by omega, ?_⟩
        intro t ht₁ ht₂
        simp only [hist', inputs']
        by_cases htr : t ≤ db.rev
        · simp only [htr, ↓reduceIte]
          exact hstab t ht₁ htr
        · simp [htr, hEq]
      · have hbeq : (newVal == db.inputs x) = false := beq_false_of_ne hEq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        refine ⟨Nat.le_refl _, ?_⟩
        intro t ht₁ ht₂
        have htEq : t = db.rev + 1 := by omega
        subst htEq
        have hgt : ¬(db.rev + 1 ≤ db.rev) := by omega
        simp [hist', hgt, inputs']
    · simp only [hxq, ↓reduceIte]
      refine ⟨by omega, ?_⟩
      intro t ht₁ ht₂
      simp only [hist', inputs']
      by_cases htr : t ≤ db.rev
      · simp only [htr, ↓reduceIte]
        exact hstab t ht₁ htr
      · simp [htr, hxq]
  · intro x e hm
    obtain ⟨h1, h2⟩ := hValid.memo_bounds x e hm
    exact ⟨h1, by simp only [setInput]; omega⟩
  · intro x e hm
    obtain ⟨_, h2⟩ := hValid.memo_bounds x e hm
    have hhist : hist' e.verifiedAt = hist e.verifiedAt := by
      simp [hist', h2]
    rw [hhist]
    exact hValid.memo_sound x e hm
  · intro x e d hm hd
    exact hValid.memo_dep_verified x e d hm hd
  · intro p e_p d e_d hmp hd hmd hle
    obtain ⟨_, h2⟩ := hValid.memo_bounds p e_p hmp
    have hhist : hist' e_p.verifiedAt = hist e_p.verifiedAt := by
      simp [hist', h2]
    rw [hhist]
    exact hValid.memo_backdate_stable p e_p d e_d hmp hd hmd hle

/-- Frame lemmas: `setMemo` preserves `rev`, `inputs`, and `inputChangedAt`. -/
@[simp] theorem setMemo_rev {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) :
    (db.setMemo q e).rev = db.rev := rfl

@[simp] theorem setMemo_inputs {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) :
    (db.setMemo q e).inputs = db.inputs := rfl

@[simp] theorem setMemo_inputChangedAt {G : QueryGraph} (db : MemoDb G) (q : QueryId) (e : MemoEntry) :
    (db.setMemo q e).inputChangedAt = db.inputChangedAt := rfl

/-- Updating `memo q` for an input query at `db.rev` preserves `DbValid`. -/
theorem setMemo_input_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G)
    (q : QueryId) (hValid : DbValid G hist db) (hIn : G.isInput q = true) :
    DbValid G hist
      (db.setMemo q { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }) := by
  let eNew : MemoEntry := { val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q }
  obtain ⟨hInLe, hInStab⟩ := hValid.input_stable q hIn
  constructor
  · exact hValid.hist_curr
  · exact hValid.input_stable
  · intro x e hm
    simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq
      simp only [↓reduceIte, Option.some.injEq] at hm
      subst hm
      exact ⟨hInLe, Nat.le_refl _⟩
    · simp only [hxq, ↓reduceIte] at hm
      exact hValid.memo_bounds x e hm
  · intro x e hm
    simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq
      simp only [↓reduceIte, Option.some.injEq] at hm
      subst hm
      rw [evalFresh_input G (hist db.rev) x hIn, hValid.hist_curr]
    · simp only [hxq, ↓reduceIte] at hm
      exact hValid.memo_sound x e hm
  · intro x e d hm hd
    simp only [setMemo] at hm
    by_cases hxq : x = q
    · subst hxq
      rw [G.input_no_deps x hIn] at hd
      cases hd
    · simp only [hxq, ↓reduceIte] at hm
      obtain ⟨e_d, hmd, hle⟩ := hValid.memo_dep_verified x e d hm hd
      by_cases hdq : d = q
      · subst hdq
        refine ⟨eNew, by simp [setMemo, eNew], ?_⟩
        exact (hValid.memo_bounds x e hm).2
      · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
  · intro p e_p d e_d hmp hd hmd hle
    simp only [setMemo] at hmp hmd
    by_cases hpq : p = q
    · subst hpq
      rw [G.input_no_deps p hIn] at hd
      cases hd
    · simp only [hpq, ↓reduceIte] at hmp
      by_cases hdq : d = q
      · subst hdq
        simp only [↓reduceIte, Option.some.injEq] at hmd
        subst hmd
        have hpLe := (hValid.memo_bounds p e_p hmp).2
        rw [evalFresh_input G (hist e_p.verifiedAt) d hIn]
        exact hInStab e_p.verifiedAt hle hpLe
      · simp only [hdq, ↓reduceIte] at hmd
        exact hValid.memo_backdate_stable p e_p d e_d hmp hd hmd hle

/-- Frame properties of `validateAux`:
    1. `rev`, `inputs`, `inputChangedAt` are never modified.
    2. Queries with strictly higher rank than `q` are never modified.
    3. Queries already verified at `db.rev` are never modified. -/
theorem validateAux_frame (G : QueryGraph) :
    ∀ fuel (db : MemoDb G) (q : QueryId),
      let db' := validateAux G fuel db q
      db'.rev = db.rev ∧
      db'.inputs = db.inputs ∧
      db'.inputChangedAt = db.inputChangedAt ∧
      (∀ x, G.rank q < G.rank x → db'.memo x = db.memo x) ∧
      (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
  intro fuel
  induction fuel with
  | zero =>
    intro db q
    simp [validateAux]; exact fun _ _ h _ => h
  | succ fuel ih =>
    have ihDeps : ∀ (db : MemoDb G) (ds : List QueryId) (bound : Nat),
        (∀ d, d ∈ ds → G.rank d < bound) →
        let db' := validateAux.validateDeps G fuel db ds
        db'.rev = db.rev ∧
        db'.inputs = db.inputs ∧
        db'.inputChangedAt = db.inputChangedAt ∧
        (∀ x, bound ≤ G.rank x → db'.memo x = db.memo x) ∧
        (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
      intro db ds bound hbound
      induction ds generalizing db with
      | nil =>
        simp [validateAux.validateDeps]; exact fun _ _ h _ => h
      | cons d ds ihds =>
        simp only [validateAux.validateDeps]
        obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ := ih db d
        obtain ⟨hr2, hi2, hc2, hrank2, hver2⟩ :=
          ihds (validateAux G fuel db d) (fun d' hd' => hbound d' (List.mem_cons_of_mem d hd'))
        refine ⟨by rw [hr2, hr1], by rw [hi2, hi1], by rw [hc2, hc1], ?_, ?_⟩
        · intro x hx
          have hlt : G.rank d < G.rank x := Nat.lt_of_lt_of_le (hbound d (List.mem_cons_self)) hx
          rw [hrank2 x hx, hrank1 x hlt]
        · intro x e hmx hve
          have hmx1 := hver1 x e hmx hve
          exact hver2 x e hmx1 (by rw [hr1]; exact hve)
    intro db q
    simp only [validateAux]
    cases hmq : db.memo q with
    | some e =>
      by_cases hveq : e.verifiedAt = db.rev
      · simp [hveq]; exact fun _ _ h _ => h
      · have hbeq : (e.verifiedAt == db.rev) = false := beq_false_of_ne hveq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        cases hIn : G.isInput q with
        | true =>
          simp only [↓reduceIte]
          refine ⟨rfl, rfl, rfl, ?_, ?_⟩
          · intro x hx
            have hne : x ≠ q := fun h => by subst h; omega
            simp [setMemo, hne]
          · intro x e' hmx hve'
            have hne : x ≠ q := by
              intro h; subst h; rw [hmq] at hmx; cases hmx; exact hveq hve'
            simp [setMemo, hne, hmx]
        | false =>
          simp only [Bool.false_eq_true, ↓reduceIte]
          obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ :=
            ihDeps db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
          split
          · refine ⟨hr1, hi1, hc1, ?_, ?_⟩
            · intro x hx
              have hne : x ≠ q := fun h => by subst h; omega
              simp only [setMemo, hne, ↓reduceIte]
              exact hrank1 x (Nat.le_of_lt hx)
            · intro x e' hmx hve'
              have hne : x ≠ q := by
                intro h; subst h; rw [hmq] at hmx; cases hmx; exact hveq hve'
              simp only [setMemo, hne, ↓reduceIte]
              exact hver1 x e' hmx hve'
          · refine ⟨hr1, hi1, hc1, ?_, ?_⟩
            · intro x hx
              have hne : x ≠ q := fun h => by subst h; omega
              simp only [setMemo, hne, ↓reduceIte]
              exact hrank1 x (Nat.le_of_lt hx)
            · intro x e' hmx hve'
              have hne : x ≠ q := by
                intro h; subst h; rw [hmq] at hmx; cases hmx; exact hveq hve'
              simp only [setMemo, hne, ↓reduceIte]
              exact hver1 x e' hmx hve'
    | none =>
      cases hIn : G.isInput q with
      | true =>
        simp only [↓reduceIte]
        refine ⟨rfl, rfl, rfl, ?_, ?_⟩
        · intro x hx
          have hne : x ≠ q := fun h => by subst h; omega
          simp [setMemo, hne]
        · intro x e' hmx _
          have hne : x ≠ q := by
            intro h; subst h; rw [hmq] at hmx; cases hmx
          simp [setMemo, hne, hmx]
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ :=
          ihDeps db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
        refine ⟨hr1, hi1, hc1, ?_, ?_⟩
        · intro x hx
          have hne : x ≠ q := fun h => by subst h; omega
          simp only [setMemo, hne, ↓reduceIte]
          exact hrank1 x (Nat.le_of_lt hx)
        · intro x e' hmx hve'
          have hne : x ≠ q := by
            intro h; subst h; rw [hmq] at hmx; cases hmx
          simp only [setMemo, hne, ↓reduceIte]
          exact hver1 x e' hmx hve'

/-- Frame properties of `validateDeps`. -/
theorem validateDeps_frame (G : QueryGraph) (fuel : Nat) (db : MemoDb G) (ds : List QueryId)
    (bound : Nat) (hbound : ∀ d, d ∈ ds → G.rank d < bound) :
    let db' := validateAux.validateDeps G fuel db ds
    db'.rev = db.rev ∧
    db'.inputs = db.inputs ∧
    db'.inputChangedAt = db.inputChangedAt ∧
    (∀ x, bound ≤ G.rank x → db'.memo x = db.memo x) ∧
    (∀ x e, db.memo x = some e → e.verifiedAt = db.rev → db'.memo x = some e) := by
  induction ds generalizing db with
  | nil =>
    simp [validateAux.validateDeps]; exact fun _ _ h _ => h
  | cons d ds ihds =>
    simp only [validateAux.validateDeps]
    obtain ⟨hr1, hi1, hc1, hrank1, hver1⟩ := validateAux_frame G fuel db d
    obtain ⟨hr2, hi2, hc2, hrank2, hver2⟩ :=
      ihds (validateAux G fuel db d) (fun d' hd' => hbound d' (List.mem_cons_of_mem d hd'))
    refine ⟨by rw [hr2, hr1], by rw [hi2, hi1], by rw [hc2, hc1], ?_, ?_⟩
    · intro x hx
      have hlt : G.rank d < G.rank x := Nat.lt_of_lt_of_le (hbound d (List.mem_cons_self)) hx
      rw [hrank2 x hx, hrank1 x hlt]
    · intro x e hmx hve
      have hmx1 := hver1 x e hmx hve
      exact hver2 x e hmx1 (by rw [hr1]; exact hve)

/-- Core inductive soundness theorem for `validateAux`:
    whenever `G.rank q + 1 ≤ fuel`, `validateAux G fuel db q`:
    1. Preserves `DbValid G hist`, and
    2. Leaves `q` cached with `verifiedAt = db.rev` and `val = evalFresh G db.inputs q`. -/
theorem validateAux_sound (G : QueryGraph) (hist : RevHistory) :
    ∀ fuel (db : MemoDb G) (q : QueryId),
      DbValid G hist db →
      G.rank q + 1 ≤ fuel →
      let db' := validateAux G fuel db q
      DbValid G hist db' ∧
      (∃ e', db'.memo q = some e' ∧ e'.verifiedAt = db'.rev ∧ e'.val = evalFresh G db'.inputs q) := by
  intro fuel
  induction fuel with
  | zero =>
    intro db q _ hfuel
    omega
  | succ fuel ih =>
    have ihDeps : ∀ (db : MemoDb G) (ds : List QueryId),
        DbValid G hist db →
        (∀ d, d ∈ ds → G.rank d + 1 ≤ fuel) →
        let db' := validateAux.validateDeps G fuel db ds
        DbValid G hist db' ∧
        (∀ d, d ∈ ds → ∃ e_d, db'.memo d = some e_d ∧ e_d.verifiedAt = db'.rev) := by
      intro db ds hValid hds
      induction ds generalizing db with
      | nil =>
        simp only [validateAux.validateDeps]
        exact ⟨hValid, fun _ h => by cases h⟩
      | cons d ds ihds =>
        simp only [validateAux.validateDeps]
        have hdFuel : G.rank d + 1 ≤ fuel := hds d (List.mem_cons_self)
        obtain ⟨hValid1, ⟨e_d, hmd1, hvd1, _⟩⟩ := ih db d hValid hdFuel
        have hdsFuel : ∀ d', d' ∈ ds → G.rank d' + 1 ≤ fuel :=
          fun d' hd' => hds d' (List.mem_cons_of_mem d hd')
        obtain ⟨hValid2, hAll2⟩ := ihds (validateAux G fuel db d) hValid1 hdsFuel
        obtain ⟨hr2, _, _, _, hver2⟩ :=
          validateDeps_frame G fuel (validateAux G fuel db d) ds fuel
            (fun d' hd' => by have := hdsFuel d' hd'; omega)
        refine ⟨hValid2, ?_⟩
        intro x hx
        cases List.mem_cons.mp hx with
        | inl hxd =>
          subst hxd
          refine ⟨e_d, hver2 x e_d hmd1 hvd1, by rw [hr2]; exact hvd1⟩
        | inr hxds =>
          exact hAll2 x hxds

    intro db q hValid hfuel
    simp only [validateAux]
    cases hmq : db.memo q with
    | some e =>
      by_cases hveq : e.verifiedAt = db.rev
      · -- Case A: already verified at current revision
        simp only [hveq, beq_self_eq_true, ↓reduceIte]
        refine ⟨hValid, ⟨e, hmq, hveq, ?_⟩⟩
        have hs := hValid.memo_sound q e hmq
        rw [hveq, hValid.hist_curr] at hs
        exact hs
      · have hbeq : (e.verifiedAt == db.rev) = false := beq_false_of_ne hveq
        simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
        cases hIn : G.isInput q with
        | true =>
          -- Input query refresh
          simp only [↓reduceIte]
          have hV' := setMemo_input_valid G hist db q hValid hIn
          refine ⟨hV', ⟨{ val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q },
            by simp [setMemo], rfl, ?_⟩⟩
          simp only [setMemo_inputs]
          rw [evalFresh_input G db.inputs q hIn]
        | false =>
          -- Derived query: validate all dependencies first
          simp only [Bool.false_eq_true, ↓reduceIte]
          have hdepsFuel : ∀ d, d ∈ G.deps q → G.rank d + 1 ≤ fuel := by
            intro d hd
            have hlt := G.acyclic q d hd
            omega
          obtain ⟨hValid1, hDepsVer⟩ := ihDeps db (G.deps q) hValid hdepsFuel
          obtain ⟨hr1, _, _, hrank1, _⟩ :=
            validateDeps_frame G fuel db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
          generalize hdb₁ : validateAux.validateDeps G fuel db (G.deps q) = db₁ at *
          have hmq1 : db₁.memo q = some e := by
            have := hrank1 q (Nat.le_refl _)
            rw [this, hmq]
          have heBounds := hValid1.memo_bounds q e hmq1
          have heLt : e.verifiedAt < db₁.rev := by
            have hne : e.verifiedAt ≠ db₁.rev := by rw [hr1]; exact hveq
            omega
          cases hCutoff : allDepsUnchanged db₁ (G.deps q) e.verifiedAt with
          | true =>
            -- Case B: Salsa 2022 Early-Cutoff Hit! Reuse `e.val` and `e.changedAt`!
            simp only [↓reduceIte]
            have hUnch := (allDepsUnchanged_true_iff db₁ (G.deps q) e.verifiedAt).mp hCutoff
            have hValCurr : e.val = evalFresh G (hist db₁.rev) q := by
              apply early_cutoff_sound G (hist e.verifiedAt) (hist db₁.rev) q e.val hIn
              · exact hValid1.memo_sound q e hmq1
              · intro d hd
                obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
                obtain ⟨e_d', hmd', hcd'⟩ := hUnch d hd
                rw [hmd] at hmd'; cases hmd'
                have hOld := hValid1.memo_backdate_stable q e d e_d hmq1 hd hmd hcd'
                have hNew := hValid1.memo_sound d e_d hmd
                rw [hvd] at hNew
                rw [hOld, hNew]
            have hV2 : DbValid G hist
                (db₁.setMemo q { val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt }) := by
              constructor
              · exact hValid1.hist_curr
              · exact hValid1.input_stable
              · intro x e' hm
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  exact ⟨Nat.le_trans heBounds.1 heBounds.2, Nat.le_refl _⟩
                · simp only [hxq, ↓reduceIte] at hm
                  exact hValid1.memo_bounds x e' hm
              · intro x e' hm
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  exact hValCurr
                · simp only [hxq, ↓reduceIte] at hm
                  exact hValid1.memo_sound x e' hm
              · intro x e' d hm hd
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
                  have hdneq : d ≠ x := fun h => by subst h; have := G.acyclic d d hd; omega
                  exact ⟨e_d, by simp [setMemo, hdneq, hmd], by dsimp; omega⟩
                · simp only [hxq, ↓reduceIte] at hm
                  obtain ⟨e_d, hmd, hle⟩ := hValid1.memo_dep_verified x e' d hm hd
                  by_cases hdq : d = q
                  · subst hdq
                    exact ⟨{ val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt },
                      by simp [setMemo], (hValid1.memo_bounds x e' hm).2⟩
                  · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
              · intro p e_p d e_d hmp hd hmd hle
                simp only [setMemo] at hmp hmd
                by_cases hpq : p = q
                · subst hpq; simp only [↓reduceIte, Option.some.injEq] at hmp; subst hmp
                  have hdneq : d ≠ p := fun h => by subst h; have := G.acyclic d d hd; omega
                  simp only [hdneq, ↓reduceIte] at hmd
                  obtain ⟨e_d', hmd', hvd'⟩ := hDepsVer d hd
                  rw [hmd'] at hmd; cases hmd
                  have hs := hValid1.memo_sound d e_d hmd'
                  rw [hvd'] at hs
                  exact hs.symm
                · simp only [hpq, ↓reduceIte] at hmp
                  by_cases hdq : d = q
                  · subst hdq; simp only [↓reduceIte, Option.some.injEq] at hmd; subst hmd
                    exact hValid1.memo_backdate_stable p e_p d e hmp hd hmq1 hle
                  · simp only [hdq, ↓reduceIte] at hmd
                    exact hValid1.memo_backdate_stable p e_p d e_d hmp hd hmd hle
            refine ⟨hV2, ⟨{ val := e.val, verifiedAt := db₁.rev, changedAt := e.changedAt },
              by simp [setMemo], rfl, ?_⟩⟩
            simp only [setMemo_inputs]
            rw [← hValid1.hist_curr]
            exact hValCurr
          | false =>
            -- Case C: Recompute (with Salsa 2022 value-equality backdating!)
            simp only [Bool.false_eq_true, ↓reduceIte]
            generalize hnv : G.compute q (readMemoVal db₁) = newVal at *
            generalize hnca : (if newVal == e.val then e.changedAt else db₁.rev) = newChangedAt at *
            have hNewValEq : newVal = evalFresh G (hist db₁.rev) q := by
              rw [← hnv, evalFresh_derived G (hist db₁.rev) q hIn]
              apply G.compute_ext
              intro d hd
              obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
              simp only [readMemoVal, hmd]
              have hs := hValid1.memo_sound d e_d hmd
              rw [hvd] at hs
              exact hs
            have hNewChangedLe : newChangedAt ≤ db₁.rev := by
              rw [← hnca]
              split
              · exact Nat.le_trans heBounds.1 heBounds.2
              · exact Nat.le_refl _
            have hV2 : DbValid G hist
                (db₁.setMemo q { val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt }) := by
              constructor
              · exact hValid1.hist_curr
              · exact hValid1.input_stable
              · intro x e' hm
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  exact ⟨hNewChangedLe, Nat.le_refl _⟩
                · simp only [hxq, ↓reduceIte] at hm
                  exact hValid1.memo_bounds x e' hm
              · intro x e' hm
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  exact hNewValEq
                · simp only [hxq, ↓reduceIte] at hm
                  exact hValid1.memo_sound x e' hm
              · intro x e' d hm hd
                simp only [setMemo] at hm
                by_cases hxq : x = q
                · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
                  obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
                  have hdneq : d ≠ x := fun h => by subst h; have := G.acyclic d d hd; omega
                  exact ⟨e_d, by simp [setMemo, hdneq, hmd], by dsimp; omega⟩
                · simp only [hxq, ↓reduceIte] at hm
                  obtain ⟨e_d, hmd, hle⟩ := hValid1.memo_dep_verified x e' d hm hd
                  by_cases hdq : d = q
                  · subst hdq
                    exact ⟨{ val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt },
                      by simp [setMemo], (hValid1.memo_bounds x e' hm).2⟩
                  · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
              · intro p e_p d e_d hmp hd hmd hle
                simp only [setMemo] at hmp hmd
                by_cases hpq : p = q
                · subst hpq; simp only [↓reduceIte, Option.some.injEq] at hmp; subst hmp
                  have hdneq : d ≠ p := fun h => by subst h; have := G.acyclic d d hd; omega
                  simp only [hdneq, ↓reduceIte] at hmd
                  obtain ⟨e_d', hmd', hvd'⟩ := hDepsVer d hd
                  rw [hmd'] at hmd; cases hmd
                  have hs := hValid1.memo_sound d e_d hmd'
                  rw [hvd'] at hs
                  exact hs.symm
                · simp only [hpq, ↓reduceIte] at hmp
                  by_cases hdq : d = q
                  · subst hdq; simp only [↓reduceIte, Option.some.injEq] at hmd; subst hmd
                    by_cases hEqVal : newVal = e.val
                    · -- Subcase C1: Backdated! `newVal = e.val`, `newChangedAt = e.changedAt`
                      have hca : newChangedAt = e.changedAt := by rw [← hnca]; simp [hEqVal]
                      rw [hca] at hle
                      rw [hEqVal]
                      exact hValid1.memo_backdate_stable p e_p d e hmp hd hmq1 hle
                    · -- Subcase C2: Value changed! `newChangedAt = db₁.rev > e.verifiedAt ≥ e_p.verifiedAt`
                      have hbeqV : (newVal == e.val) = false := beq_false_of_ne hEqVal
                      have hca : newChangedAt = db₁.rev := by rw [← hnca]; simp [hbeqV]
                      rw [hca] at hle
                      obtain ⟨e_q', hmq', hleP⟩ := hValid1.memo_dep_verified p e_p d hmp hd
                      rw [hmq1] at hmq'; cases hmq'
                      dsimp at hle
                      omega
                  · simp only [hdq, ↓reduceIte] at hmd
                    exact hValid1.memo_backdate_stable p e_p d e_d hmp hd hmd hle
            refine ⟨hV2, ⟨{ val := newVal, verifiedAt := db₁.rev, changedAt := newChangedAt },
              by simp [setMemo], rfl, ?_⟩⟩
            simp only [setMemo_inputs]
            rw [← hValid1.hist_curr]
            exact hNewValEq
    | none =>
      cases hIn : G.isInput q with
      | true =>
        -- Uncached input query
        simp only [↓reduceIte]
        have hV' := setMemo_input_valid G hist db q hValid hIn
        refine ⟨hV', ⟨{ val := db.inputs q, verifiedAt := db.rev, changedAt := db.inputChangedAt q },
          by simp [setMemo], rfl, ?_⟩⟩
        simp only [setMemo_inputs]
        rw [evalFresh_input G db.inputs q hIn]
      | false =>
        -- Case D: Uncached derived query
        simp only [Bool.false_eq_true, ↓reduceIte]
        have hdepsFuel : ∀ d, d ∈ G.deps q → G.rank d + 1 ≤ fuel := by
          intro d hd
          have hlt := G.acyclic q d hd
          omega
        obtain ⟨hValid1, hDepsVer⟩ := ihDeps db (G.deps q) hValid hdepsFuel
        obtain ⟨_, _, _, hrank1, _⟩ :=
          validateDeps_frame G fuel db (G.deps q) (G.rank q) (fun d hd => G.acyclic q d hd)
        generalize hdb₁ : validateAux.validateDeps G fuel db (G.deps q) = db₁ at *
        have hmq1 : db₁.memo q = none := by
          have := hrank1 q (Nat.le_refl _)
          rw [this, hmq]
        generalize hnv : G.compute q (readMemoVal db₁) = newVal at *
        have hNewValEq : newVal = evalFresh G (hist db₁.rev) q := by
          rw [← hnv, evalFresh_derived G (hist db₁.rev) q hIn]
          apply G.compute_ext
          intro d hd
          obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
          simp only [readMemoVal, hmd]
          have hs := hValid1.memo_sound d e_d hmd
          rw [hvd] at hs
          exact hs
        have hV2 : DbValid G hist
            (db₁.setMemo q { val := newVal, verifiedAt := db₁.rev, changedAt := db₁.rev }) := by
          constructor
          · exact hValid1.hist_curr
          · exact hValid1.input_stable
          · intro x e' hm
            simp only [setMemo] at hm
            by_cases hxq : x = q
            · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
              exact ⟨Nat.le_refl _, Nat.le_refl _⟩
            · simp only [hxq, ↓reduceIte] at hm
              exact hValid1.memo_bounds x e' hm
          · intro x e' hm
            simp only [setMemo] at hm
            by_cases hxq : x = q
            · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
              exact hNewValEq
            · simp only [hxq, ↓reduceIte] at hm
              exact hValid1.memo_sound x e' hm
          · intro x e' d hm hd
            simp only [setMemo] at hm
            by_cases hxq : x = q
            · subst hxq; simp only [↓reduceIte, Option.some.injEq] at hm; subst hm
              obtain ⟨e_d, hmd, hvd⟩ := hDepsVer d hd
              have hdneq : d ≠ x := fun h => by subst h; have := G.acyclic d d hd; omega
              exact ⟨e_d, by simp [setMemo, hdneq, hmd], by dsimp; omega⟩
            · simp only [hxq, ↓reduceIte] at hm
              obtain ⟨e_d, hmd, hle⟩ := hValid1.memo_dep_verified x e' d hm hd
              by_cases hdq : d = q
              · subst hdq; rw [hmq1] at hmd; cases hmd
              · exact ⟨e_d, by simp [setMemo, hdq, hmd], hle⟩
          · intro p e_p d e_d hmp hd hmd hle
            simp only [setMemo] at hmp hmd
            by_cases hpq : p = q
            · subst hpq; simp only [↓reduceIte, Option.some.injEq] at hmp; subst hmp
              have hdneq : d ≠ p := fun h => by subst h; have := G.acyclic d d hd; omega
              simp only [hdneq, ↓reduceIte] at hmd
              obtain ⟨e_d', hmd', hvd'⟩ := hDepsVer d hd
              rw [hmd'] at hmd; cases hmd
              have hs := hValid1.memo_sound d e_d hmd'
              rw [hvd'] at hs
              exact hs.symm
            · simp only [hpq, ↓reduceIte] at hmp
              by_cases hdq : d = q
              · subst hdq
                obtain ⟨e_q', hmq', _⟩ := hValid1.memo_dep_verified p e_p d hmp hd
                rw [hmq1] at hmq'; cases hmq'
              · simp only [hdq, ↓reduceIte] at hmd
                exact hValid1.memo_backdate_stable p e_p d e_d hmp hd hmd hle
        refine ⟨hV2, ⟨{ val := newVal, verifiedAt := db₁.rev, changedAt := db₁.rev },
          by simp [setMemo], rfl, ?_⟩⟩
        simp only [setMemo_inputs]
        rw [← hValid1.hist_curr]
        exact hNewValEq

/-- Single-step validation soundness: `db.validate q` preserves `DbValid` and sets `q`'s
    memoized value to `evalFresh G db.inputs q`. -/
theorem salsa_validate_sound (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) (q : QueryId)
    (hValid : DbValid G hist db) :
    let db' := db.validate q
    DbValid G hist db' ∧
    (∃ e', db'.memo q = some e' ∧ e'.verifiedAt = db'.rev ∧ e'.val = evalFresh G db'.inputs q) :=
  validateAux_sound G hist (G.rank q + 1) db q hValid (Nat.le_refl _)

/-- Arbitrary sequences of edits and validations preserve `DbValid`. -/
theorem runOps_valid (G : QueryGraph) (hist : RevHistory) (db : MemoDb G) (ops : List DbOp)
    (hValid : DbValid G hist db) :
    ∃ hist', DbValid G hist' (db.runOps ops) := by
  induction ops generalizing hist db with
  | nil =>
    exact ⟨hist, hValid⟩
  | cons op ops ih =>
    cases op with
    | setInput q v =>
      simp only [runOps, stepOp]
      cases hIn : G.isInput q with
      | true =>
        simp only [↓reduceIte]
        obtain ⟨hist₁, hValid₁⟩ := setInput_valid G hist db q v hValid
        exact ih hist₁ (db.setInput q v) hValid₁
      | false =>
        simp only [Bool.false_eq_true, ↓reduceIte]
        exact ih hist db hValid
    | validate q =>
      simp only [runOps, stepOp]
      obtain ⟨hValid₁, _⟩ := salsa_validate_sound G hist db q hValid
      exact ih hist (db.validate q) hValid₁

/-- **Theorem 2 (`salsa_from_scratch_equiv`) — Main Salsa 2022 Equivalence Theorem**:
    Starting from any initial inputs, after ANY sequence `ops` of input edits and incremental
    validations, EVERY query `q` that is validated at the current revision (`e.verifiedAt = db.rev`)
    has memoized value `e.val = evalFresh G db.inputs q`! -/
theorem salsa_from_scratch_equiv (G : QueryGraph) (initInputs : Inputs) (ops : List DbOp)
    (q : QueryId) (e : MemoEntry)
    (hMemo : ((MemoDb.init G initInputs).runOps ops).memo q = some e)
    (hCurr : e.verifiedAt = ((MemoDb.init G initInputs).runOps ops).rev) :
    e.val = evalFresh G ((MemoDb.init G initInputs).runOps ops).inputs q := by
  obtain ⟨hist, hValid⟩ := runOps_valid G (fun _ => initInputs) (MemoDb.init G initInputs) ops
    (init_valid G initInputs)
  have hs := hValid.memo_sound q e hMemo
  rw [hCurr, hValid.hist_curr] at hs
  exact hs

/-- Corollary: immediately validating any query `q` after any edit/validation sequence `ops`
    always yields a memoized entry equal to `evalFresh G currentInputs q`. -/
theorem salsa_query_after_ops_equiv (G : QueryGraph) (initInputs : Inputs) (ops : List DbOp)
    (q : QueryId) :
    let db := ((MemoDb.init G initInputs).runOps ops).validate q
    ∃ e, db.memo q = some e ∧ e.verifiedAt = db.rev ∧ e.val = evalFresh G db.inputs q := by
  obtain ⟨hist, hValid⟩ := runOps_valid G (fun _ => initInputs) (MemoDb.init G initInputs) ops
    (init_valid G initInputs)
  exact (salsa_validate_sound G hist ((MemoDb.init G initInputs).runOps ops) q hValid).2

end MemoDb

/-! ## Section 4: Content-Addressed Proof Cache Soundness -/

abbrev Hash := Nat
abbrev SolverVersion := Nat

/-- Canonical source artifact (e.g., normalized M0-ANF / module source). -/
structure SourceArtifact where
  moduleId : Nat
  content  : String
  deriving DecidableEq, Repr

/-- Canonical specification artifact (e.g., `verify(...)` contract / VC). -/
structure SpecArtifact where
  specId : Nat
  body   : String
  deriving DecidableEq, Repr

/-- Wall 2 GFC1 proof certificate stored in `.gift_cache/proofs.bin`. -/
structure ProofCert where
  certId    : Nat
  gfc1Bytes : List UInt8
  deriving DecidableEq, Repr

/-- Content-addressed cache key: `(sourceHash, specHash, solverVersion)`. -/
structure CacheKey where
  sourceHash    : Hash
  specHash      : Hash
  solverVersion : SolverVersion
  deriving DecidableEq, Repr

/-- Collision-resistance (injectivity) assumption on a cryptographic hash function. -/
def HashInjective {α : Type} (h : α → Hash) : Prop :=
  ∀ x y, h x = h y → x = y

/-- Compute the content-addressed cache key for `(src, spec, ver)`. -/
def mkCacheKey (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact) : CacheKey where
  sourceHash    := hSrc src
  specHash      := hSpec spec
  solverVersion := ver

/-- A cache entry recording the key, the original Wall 2 verified `(src, spec)` pair,
    and the verified GFC1 certificate. -/
structure CacheEntry where
  key      : CacheKey
  origSrc  : SourceArtifact
  origSpec : SpecArtifact
  cert     : ProofCert
  deriving DecidableEq, Repr

abbrev ProofCache := List CacheEntry

/-- Look up a proof certificate in the content-addressed cache by `CacheKey`. -/
def lookupProof (cache : ProofCache) (key : CacheKey) : Option CacheEntry :=
  cache.find? (fun e => e.key == key)

/-- Insert a newly verified entry into the proof cache. -/
def insertProof (cache : ProofCache) (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact) (cert : ProofCert) :
    ProofCache :=
  { key := mkCacheKey hSrc hSpec ver src spec
    origSrc := src
    origSpec := spec
    cert := cert } :: cache

/-- Helper lemma characterizing `List.find?` returning `some x`. -/
theorem list_find?_eq_some {α : Type} (p : α → Bool) :
    ∀ (xs : List α) (x : α), xs.find? p = some x → x ∈ xs ∧ p x = true := by
  intro xs
  induction xs with
  | nil =>
    intro x h; simp [List.find?] at h
  | cons hd tl ih =>
    intro x h
    simp only [List.find?] at h
    cases hp : p hd with
    | true =>
      rw [hp] at h
      cases h
      exact ⟨List.mem_cons_self, hp⟩
    | false =>
      rw [hp] at h
      obtain ⟨hmem, hpx⟩ := ih x h
      exact ⟨List.mem_cons_of_mem hd hmem, hpx⟩

/-- Soundness invariant on a `ProofCache` relative to Wall 2's verification predicate:
    every entry stored in the cache has a key matching `(origSrc, origSpec, solverVersion)`
    and was genuinely verified by Wall 2. -/
def CacheSound (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) : Prop :=
  ∀ e, e ∈ cache →
    e.key = mkCacheKey hSrc hSpec e.key.solverVersion e.origSrc e.origSpec ∧
    wall2Verified e.key.solverVersion e.origSrc e.origSpec e.cert

/-- The empty proof cache is trivially sound. -/
theorem empty_cache_sound (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop) :
    CacheSound hSrc hSpec wall2Verified [] := by
  intro e h
  cases h

/-- Inserting a Wall 2 verified proof preserves `CacheSound`. -/
theorem insertProof_sound (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion)
    (src : SourceArtifact) (spec : SpecArtifact) (cert : ProofCert)
    (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hVer : wall2Verified ver src spec cert) :
    CacheSound hSrc hSpec wall2Verified (insertProof cache hSrc hSpec ver src spec cert) := by
  intro e hmem
  cases List.mem_cons.mp hmem with
  | inl heq =>
    subst heq
    exact ⟨rfl, hVer⟩
  | inr htail =>
    exact hSound e htail

/-- **Theorem 3 (`proof_cache_no_stale_hit`)**:
    Under collision-resistant hashing (`HashInjective hSrc`, `HashInjective hSpec`),
    any cache hit for `(src, spec, ver)` in a sound proof cache ALWAYS matches the exact
    `(src, spec)` pair and `solverVersion` that was originally verified by Wall 2 —
    guaranteeing ZERO stale proof reuse after any source, spec, or solver edit! -/
theorem proof_cache_no_stale_hit
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion)
    (src : SourceArtifact) (spec : SpecArtifact) (entry : CacheEntry)
    (hInjSrc : HashInjective hSrc)
    (hInjSpec : HashInjective hSpec)
    (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hHit : lookupProof cache (mkCacheKey hSrc hSpec ver src spec) = some entry) :
    entry.origSrc = src ∧
    entry.origSpec = spec ∧
    entry.key.solverVersion = ver ∧
    wall2Verified ver src spec entry.cert := by
  unfold lookupProof at hHit
  obtain ⟨hMem, hBeq⟩ := list_find?_eq_some
    (fun (e : CacheEntry) => e.key == mkCacheKey hSrc hSpec ver src spec) cache entry hHit
  have hKeyEq : entry.key = mkCacheKey hSrc hSpec ver src spec := eq_of_beq hBeq
  obtain ⟨hEntryKey, hEntryVer⟩ := hSound entry hMem
  have hVerEq : entry.key.solverVersion = ver := congrArg CacheKey.solverVersion hKeyEq
  have hSrcHashEq : hSrc entry.origSrc = hSrc src := by
    have h1 := congrArg CacheKey.sourceHash hEntryKey
    have h2 := congrArg CacheKey.sourceHash hKeyEq
    exact h1.symm.trans h2
  have hSpecHashEq : hSpec entry.origSpec = hSpec spec := by
    have h1 := congrArg CacheKey.specHash hEntryKey
    have h2 := congrArg CacheKey.specHash hKeyEq
    exact h1.symm.trans h2
  have hSrcEq : entry.origSrc = src := hInjSrc entry.origSrc src hSrcHashEq
  have hSpecEq : entry.origSpec = spec := hInjSpec entry.origSpec spec hSpecHashEq
  refine ⟨hSrcEq, hSpecEq, hVerEq, ?_⟩
  rw [← hVerEq, ← hSrcEq, ← hSpecEq]
  exact hEntryVer

/-- Any source edit (`src' ≠ src`) strictly changes the `CacheKey`, preventing stale hits. -/
theorem proof_cache_edit_invalidates_source
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src src' : SourceArtifact) (spec : SpecArtifact)
    (hInjSrc : HashInjective hSrc)
    (hNe : src' ≠ src) :
    mkCacheKey hSrc hSpec ver src' spec ≠ mkCacheKey hSrc hSpec ver src spec := by
  intro hEq
  have hHash := congrArg CacheKey.sourceHash hEq
  exact hNe (hInjSrc src' src hHash)

/-- Any specification edit (`spec' ≠ spec`) strictly changes the `CacheKey`, preventing stale hits. -/
theorem proof_cache_edit_invalidates_spec
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver : SolverVersion) (src : SourceArtifact) (spec spec' : SpecArtifact)
    (hInjSpec : HashInjective hSpec)
    (hNe : spec' ≠ spec) :
    mkCacheKey hSrc hSpec ver src spec' ≠ mkCacheKey hSrc hSpec ver src spec := by
  intro hEq
  have hHash := congrArg CacheKey.specHash hEq
  exact hNe (hInjSpec spec' spec hHash)

/-- Any solver/verifier version upgrade (`ver' ≠ ver`) invalidates cached keys unconditionally. -/
theorem proof_cache_solver_upgrade_invalidates
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (ver ver' : SolverVersion) (src : SourceArtifact) (spec : SpecArtifact)
    (hNe : ver' ≠ ver) :
    mkCacheKey hSrc hSpec ver' src spec ≠ mkCacheKey hSrc hSpec ver src spec := by
  intro hEq
  have hVer := congrArg CacheKey.solverVersion hEq
  exact hNe hVer

/-! ## Section 5: End-to-End Incremental Build + Proof Cache Integration Theorem -/

/-- **Theorem 4 (`incremental_verified_build_sound`)**:
    End-to-end soundness of Gift's incremental compilation + proof caching pipeline:
    after any sequence of Salsa 2022 edits and validations `ops`, if a validated query `q`
    produces a memoized value `e.val` and a content-addressed proof cache lookup hits on
    `(src, spec, ver)`, then BOTH:
    1. `e.val` equals the pure from-scratch evaluation `evalFresh G currentInputs q`, AND
    2. the returned proof certificate is Wall 2 verified for the exact `(src, spec, ver)`. -/
theorem incremental_verified_build_sound
    (G : QueryGraph) (initInputs : Inputs) (ops : List MemoDb.DbOp)
    (q : QueryId) (e : MemoEntry)
    (hMemo : ((MemoDb.init G initInputs).runOps ops).memo q = some e)
    (hCurr : e.verifiedAt = ((MemoDb.init G initInputs).runOps ops).rev)
    (hSrc : SourceArtifact → Hash) (hSpec : SpecArtifact → Hash)
    (wall2Verified : SolverVersion → SourceArtifact → SpecArtifact → ProofCert → Prop)
    (cache : ProofCache) (ver : SolverVersion)
    (src : SourceArtifact) (spec : SpecArtifact) (entry : CacheEntry)
    (hInjSrc : HashInjective hSrc)
    (hInjSpec : HashInjective hSpec)
    (hSound : CacheSound hSrc hSpec wall2Verified cache)
    (hHit : lookupProof cache (mkCacheKey hSrc hSpec ver src spec) = some entry) :
    e.val = evalFresh G ((MemoDb.init G initInputs).runOps ops).inputs q ∧
    entry.origSrc = src ∧
    entry.origSpec = spec ∧
    wall2Verified ver src spec entry.cert := by
  have hSalsa := MemoDb.salsa_from_scratch_equiv G initInputs ops q e hMemo hCurr
  obtain ⟨hS, hSp, _, hW2⟩ :=
    proof_cache_no_stale_hit hSrc hSpec wall2Verified cache ver src spec entry
      hInjSrc hInjSpec hSound hHit
  exact ⟨hSalsa, hS, hSp, hW2⟩

end Gift18

/-! ## Section 6: Axiom Audit (`#print axioms`) -/

#print axioms Gift18.evalFresh_input
#print axioms Gift18.evalFresh_derived
#print axioms Gift18.early_cutoff_sound
#print axioms Gift18.MemoDb.salsa_validate_sound
#print axioms Gift18.MemoDb.salsa_from_scratch_equiv
#print axioms Gift18.MemoDb.salsa_query_after_ops_equiv
#print axioms Gift18.proof_cache_no_stale_hit
#print axioms Gift18.proof_cache_edit_invalidates_source
#print axioms Gift18.proof_cache_edit_invalidates_spec
#print axioms Gift18.proof_cache_solver_upgrade_invalidates
#print axioms Gift18.incremental_verified_build_sound
