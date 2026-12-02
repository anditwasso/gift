-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M3) @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-! # Gift03: MVS-2A Ownership, NLL Borrow Disjointness, Perceus `rc == 1` Reuse Equivalence -/

namespace Gift03
/-! SECTION 1: Permission Algebra (`Perm`) & Compatibility -/

/-- Access permissions in Gift's MVS-2A ownership and borrow system. -/
inductive Perm where
  | none : Perm
  | shr  : Perm
  | mut  : Perm
  | own  : Perm
  deriving DecidableEq, Repr, BEq

def Compatible : Perm → Perm → Prop
  | Perm.none, _         => True
  | _,         Perm.none => True
  | Perm.shr,  Perm.shr  => True
  | _,         _         => False

instance (p q : Perm) : Decidable (Compatible p q) := by
  cases p <;> cases q <;> simp [Compatible] <;> exact inferInstance

theorem perm_compatible_symm : ∀ p q : Perm, Compatible p q → Compatible q p := by
  intro p q h; cases p <;> cases q <;> simp [Compatible] at h ⊢

theorem mut_exclusive : ∀ p : Perm, Compatible Perm.mut p → p = Perm.none := by
  intro p h; cases p <;> simp [Compatible] at h ⊢

theorem own_exclusive : ∀ p : Perm, Compatible Perm.own p → p = Perm.none := by
  intro p h; cases p <;> simp [Compatible] at h ⊢

theorem none_compatible_left (p : Perm) : Compatible Perm.none p := by cases p <;> trivial

theorem none_compatible_right (p : Perm) : Compatible p Perm.none := by cases p <;> trivial

/-! SECTION 2: MVS-2A Ownership & NLL Borrow State and Disjointness -/

abbrev Loc := Nat
abbrev Holder := Nat

/-- Per-location, per-holder permission map representing the MVS-2A borrow state. -/
structure BorrowState where
  perm : Loc → Holder → Perm

def BorrowState.empty : BorrowState := { perm := fun _ _ => Perm.none }

def NoDataRace (s : BorrowState) : Prop :=
  ∀ (l : Loc) (h₁ h₂ : Holder), h₁ ≠ h₂ → Compatible (s.perm l h₁) (s.perm l h₂)

def CanBorrow (s : BorrowState) (l : Loc) (h : Holder) (p : Perm) : Prop :=
  ∀ (h' : Holder), h' ≠ h → Compatible p (s.perm l h')

def borrow (s : BorrowState) (l : Loc) (h : Holder) (p : Perm) : BorrowState :=
  { perm := fun l' h' => if l' = l ∧ h' = h then p else s.perm l' h' }

def release (s : BorrowState) (l : Loc) (h : Holder) : BorrowState :=
  { perm := fun l' h' => if l' = l ∧ h' = h then Perm.none else s.perm l' h' }

/-- `NoDataRace` implies at most one holder has `mut` or `own` at any location `l`. -/
theorem no_data_race_exclusive_unique (s : BorrowState) (hSafe : NoDataRace s)
    (l : Loc) (h₁ h₂ : Holder)
    (hExcl : s.perm l h₁ = Perm.mut ∨ s.perm l h₁ = Perm.own)
    (hne : h₁ ≠ h₂) :
    s.perm l h₂ = Perm.none := by
  have hComp := hSafe l h₁ h₂ hne
  rcases hExcl with h | h <;> rw [h] at hComp
  · exact mut_exclusive _ hComp
  · exact own_exclusive _ hComp

/-- `NoDataRace` forbids `mut`/`own` from coexisting with `shr` at the same location. -/
theorem no_data_race_no_excl_shr (s : BorrowState) (hSafe : NoDataRace s)
    (l : Loc) (h₁ h₂ : Holder)
    (hExcl : s.perm l h₁ = Perm.mut ∨ s.perm l h₁ = Perm.own)
    (hShr : s.perm l h₂ = Perm.shr) : False := by
  by_cases hEq : h₁ = h₂
  · subst hEq; rcases hExcl with h | h <;> rw [h] at hShr <;> cases hShr
  · rw [no_data_race_exclusive_unique s hSafe l h₁ h₂ hExcl hEq] at hShr; cases hShr

/-- MVS-2A NLL borrow transition preserves `NoDataRace`. -/
theorem borrow_preserves_disjointness
    (s : BorrowState) (l : Loc) (h : Holder) (p : Perm)
    (hSafe : NoDataRace s)
    (hCan : CanBorrow s l h p) :
    NoDataRace (borrow s l h p) := by
  intro l' h₁ h₂ hne; simp only [borrow]
  by_cases hl : l' = l
  · subst hl
    by_cases hh₁ : h₁ = h
    · subst hh₁; simp [Ne.symm hne]; exact hCan h₂ (Ne.symm hne)
    · by_cases hh₂ : h₂ = h
      · subst hh₂; simp [hh₁]; exact perm_compatible_symm p _ (hCan h₁ hh₁)
      · simp [hh₁, hh₂]; exact hSafe l' h₁ h₂ hne
  · simp [hl]; exact hSafe l' h₁ h₂ hne

/-- MVS-2A NLL release transition preserves `NoDataRace`. -/
theorem release_preserves_disjointness
    (s : BorrowState) (l : Loc) (h : Holder)
    (hSafe : NoDataRace s) :
    NoDataRace (release s l h) :=
  borrow_preserves_disjointness s l h Perm.none hSafe fun h' _ => none_compatible_left (s.perm l h')

/-- Inductive single-step NLL transition relation. -/
inductive NllStep : BorrowState → BorrowState → Prop where
  | mkBorrow (s : BorrowState) (l : Loc) (h : Holder) (p : Perm) :
      CanBorrow s l h p → NllStep s (borrow s l h p)
  | mkRelease (s : BorrowState) (l : Loc) (h : Holder) :
      NllStep s (release s l h)

/-- Multi-step NLL trace relation (reflexive-transitive closure of `NllStep`). -/
inductive NllSteps : BorrowState → BorrowState → Prop where
  | refl (s : BorrowState) : NllSteps s s
  | tail {s₁ s₂ s₃ : BorrowState} : NllSteps s₁ s₂ → NllStep s₂ s₃ → NllSteps s₁ s₃

/-- Any multi-step NLL borrow/release trace preserves `NoDataRace`. -/
theorem nll_steps_preserves_disjointness {s₁ s₂ : BorrowState}
    (hTrace : NllSteps s₁ s₂) (hSafe : NoDataRace s₁) : NoDataRace s₂ := by
  induction hTrace with
  | refl => exact hSafe
  | tail _ hStep ih => cases hStep with
    | mkBorrow l h p hCan => exact borrow_preserves_disjointness _ l h p ih hCan
    | mkRelease l h => exact release_preserves_disjointness _ l h ih

/-! SECTION 3: Perceus Reference-Counted Heap & `rc == 1` In-Place Reuse -/

abbrev Val := Nat
abbrev Addr := Nat
abbrev RootId := Nat
abbrev Heap := Nat → Option (Nat × Val)
abbrev Env := RootId → Option Addr

def readRoot (h : Heap) (env : Env) (r : RootId) : Option Val :=
  match env r with
  | Option.none   => Option.none
  | Option.some a =>
    match h a with
    | Option.none        => Option.none
    | Option.some (_, v) => Option.some v

def heapSet (h : Heap) (a : Addr) (entry : Option (Nat × Val)) : Heap :=
  fun b => if b = a then entry else h b

def envSet (env : Env) (x : RootId) (addr : Option Addr) : Env :=
  fun r => if r = x then addr else env r

def stepFunctional (h : Heap) (env : Env) (x : RootId) (a fresh : Addr) (newVal : Val) :
    Heap × Env :=
  let hDropped : Heap :=
    match h a with
    | Option.none => h
    | Option.some (rc, oldVal) =>
      if rc ≤ 1 then heapSet h a Option.none else heapSet h a (Option.some (rc - 1, oldVal))
  (heapSet hDropped fresh (Option.some (1, newVal)), envSet env x (Option.some fresh))

def stepPerceusReuse (h : Heap) (env : Env) (a : Addr) (newVal : Val) : Heap × Env :=
  (heapSet h a (Option.some (1, newVal)), env)

/-- **Perceus `rc == 1` In-Place Reuse Equivalence**: in-place reuse is observationally equivalent
to functional drop + fresh alloc. -/
theorem perceus_reuse_equiv
    (h : Heap) (env : Env) (x : RootId) (a fresh : Addr) (oldVal newVal : Val)
    (hRootX : env x = Option.some a)
    (hRc1 : h a = Option.some (1, oldVal))
    (hUnique : ∀ r : RootId, r ≠ x → env r ≠ Option.some a)
    (_hFreshNe : fresh ≠ a)
    (hFreshUnref : ∀ r : RootId, env r ≠ Option.some fresh) :
    let (hFunc, envFunc) := stepFunctional h env x a fresh newVal
    let (hReuse, envReuse) := stepPerceusReuse h env a newVal
    ∀ r : RootId, readRoot hReuse envReuse r = readRoot hFunc envFunc r := by
  intro r
  simp only [hRc1, Nat.le_refl, ↓reduceIte]
  by_cases hrx : r = x
  · subst hrx; simp [readRoot, envSet, heapSet, hRootX]
  · simp only [readRoot, envSet, hrx, ↓reduceIte]
    cases hEnvR : env r with
    | none => rfl
    | some b =>
      have hba : b ≠ a := fun hEq => hUnique r hrx (hEq ▸ hEnvR)
      have hbf : b ≠ fresh := fun hEq => hFreshUnref r (hEq ▸ hEnvR)
      simp [heapSet, hba, hbf]

/-- Zero-leak property of `stepFunctional` at `rc == 1`: the old cell `a` is freed. -/
theorem functional_drop_frees_rc1
    (h : Heap) (env : Env) (x : RootId) (a fresh : Addr) (oldVal newVal : Val)
    (hRc1 : h a = Option.some (1, oldVal))
    (hFreshNe : fresh ≠ a) :
    (stepFunctional h env x a fresh newVal).1 a = Option.none := by
  simp [stepFunctional, hRc1, heapSet, Ne.symm hFreshNe]

/-- Zero-allocation / domain-preservation property of `stepPerceusReuse`. -/
theorem perceus_reuse_domain_preserved
    (h : Heap) (env : Env) (a : Addr) (oldVal newVal : Val)
    (hRc1 : h a = Option.some (1, oldVal)) :
    ∀ b : Addr, ((stepPerceusReuse h env a newVal).1 b).isSome = (h b).isSome := by
  intro b
  by_cases hba : b = a
  · subst hba; simp [stepPerceusReuse, heapSet, hRc1]
  · simp [stepPerceusReuse, heapSet, hba]

def ExactRc (roots : List Addr) (h : Heap) : Prop :=
  ∀ a : Addr,
    (roots.count a > 0 → ∃ v : Val, h a = Option.some (roots.count a, v)) ∧
    (roots.count a = 0 → h a = Option.none)

def Live (roots : List Addr) (a : Addr) : Prop := a ∈ roots

/-- Helper: membership in a `List Addr` implies `count > 0`. -/
theorem count_pos_of_mem {l : List Addr} {a : Addr} (hMem : a ∈ l) : l.count a > 0 := by
  induction l with
  | nil => cases hMem
  | cons _ _ ih =>
    simp only [List.count_cons, beq_iff_eq]
    cases hMem with
    | head => simp
    | tail _ hTail => have := ih hTail; split <;> omega

/-- **Perceus Liveness / No Use-After-Free (`perceus_rc_ge_1_live`)**: Under `ExactRc`, every live
ref has `rc ≥ 1`. -/
theorem perceus_rc_ge_1_live
    (roots : List Addr) (h : Heap) (a : Addr)
    (hInv : ExactRc roots h)
    (hLive : Live roots a) :
    ∃ rc v, h a = Option.some (rc, v) ∧ rc ≥ 1 := by
  have hPos := count_pos_of_mem hLive
  obtain ⟨v, hEntry⟩ := (hInv a).1 hPos
  exact ⟨roots.count a, v, hEntry, hPos⟩

private theorem exact_rc_count_eq {roots : List Addr} {h : Heap} {a : Addr} {rc : Nat} {v : Val}
    (hInv : ExactRc roots h) (hEntry : h a = Option.some (rc, v)) : roots.count a = rc := by
  cases hCnt : roots.count a with
  | zero => rw [(hInv a).2 hCnt] at hEntry; cases hEntry
  | succ _ =>
    obtain ⟨_, hEq⟩ := (hInv a).1 (by omega)
    rw [hEq] at hEntry; injection hEntry with hPair; injection hPair with h1 _; omega

private theorem exact_rc_cons {roots : List Addr} {h : Heap} {a : Addr} {k : Nat} {v : Val}
    (hInv : ExactRc roots h) (hCnt : roots.count a = k) :
    ExactRc (a :: roots) (heapSet h a (Option.some (k + 1, v))) := by
  intro b
  by_cases hEq : b = a
  · subst hEq
    have hCount : (b :: roots).count b = k + 1 := by simp [hCnt]
    exact ⟨fun _ => ⟨v, by simp [heapSet, hCount]⟩, fun hZero => by omega⟩
  · have hCount : (a :: roots).count b = roots.count b := by
      simp [List.count_cons, beq_false_of_ne (Ne.symm hEq)]
    constructor
    · intro hPos; rw [hCount] at hPos ⊢
      obtain ⟨v', hv'⟩ := (hInv b).1 hPos; exact ⟨v', by simp [heapSet, hEq, hv']⟩
    · intro hZero; rw [hCount] at hZero; simp [heapSet, hEq, (hInv b).2 hZero]

/-- When `ExactRc` holds and an object has `rc == 1`, it has exact root multiplicity `1`. -/
theorem exact_rc_1_unique_count
    (roots : List Addr) (h : Heap) (a : Addr) (v : Val)
    (hInv : ExactRc roots h)
    (hRc1 : h a = Option.some (1, v)) :
    roots.count a = 1 := exact_rc_count_eq hInv hRc1

/-- Perceus `alloc` preserves `ExactRc` when allocating at a fresh unreferenced address. -/
theorem perceus_alloc_preserves_exact_rc
    (roots : List Addr) (h : Heap) (fresh : Addr) (v : Val)
    (hInv : ExactRc roots h)
    (hFresh : roots.count fresh = 0) :
    ExactRc (fresh :: roots) (heapSet h fresh (Option.some (1, v))) :=
  exact_rc_cons hInv hFresh

/-- Perceus `dup` increments `rc` by 1 and adds `a` to `roots`, preserving `ExactRc`. -/
theorem perceus_dup_preserves_exact_rc
    (roots : List Addr) (h : Heap) (a : Addr) (rc : Nat) (v : Val)
    (hInv : ExactRc roots h)
    (hEntry : h a = Option.some (rc, v)) :
    ExactRc (a :: roots) (heapSet h a (Option.some (rc + 1, v))) :=
  exact_rc_cons hInv (exact_rc_count_eq hInv hEntry)

/-- Perceus in-place reuse preserves `ExactRc` (keeping `rc == 1` and `roots` unchanged). -/
theorem perceus_reuse_preserves_exact_rc
    (roots : List Addr) (h : Heap) (a : Addr) (oldVal newVal : Val)
    (hInv : ExactRc roots h)
    (hRc1 : h a = Option.some (1, oldVal)) :
    ExactRc roots (heapSet h a (Option.some (1, newVal))) := by
  have hCountA := exact_rc_1_unique_count roots h a oldVal hInv hRc1
  intro b
  by_cases hEq : b = a
  · subst hEq; exact ⟨fun _ => ⟨newVal, by simp [heapSet, hCountA]⟩, fun hZero => by omega⟩
  · exact
      ⟨fun hPos => by
          obtain ⟨v', hv'⟩ := (hInv b).1 hPos
          exact ⟨v', by simp [heapSet, hEq, hv']⟩,
        fun hZero => by simp [heapSet, hEq, (hInv b).2 hZero]⟩

/-! SECTION 4: Acyclic Call-Graph 16 KB Stack Frame Upper Bound -/

def STACK_LIMIT : Nat := 16384

/-- Acyclic call graph with per-function `frameBytes`, direct `callees`, and strictly decreasing
topological `rank`. -/
structure CallGraph where
  frameBytes : Nat → Nat
  callees    : Nat → List Nat
  rank       : Nat → Nat
  acyclic    : ∀ f g, g ∈ callees f → rank g < rank f

def maxList : List Nat → Nat
  | []      => 0
  | x :: xs => max x (maxList xs)

theorem le_maxList_of_mem {x : Nat} {xs : List Nat} (hMem : x ∈ xs) :
    x ≤ maxList xs := by
  induction xs with
  | nil => cases hMem
  | cons y ys ih =>
    simp only [maxList]
    cases hMem with
    | head => exact Nat.le_max_left x (maxList ys)
    | tail _ hTail => exact Nat.le_trans (ih hTail) (Nat.le_max_right y (maxList ys))

def maxStackAux (cg : CallGraph) : Nat → Nat → Nat
  | 0, f        => cg.frameBytes f
  | fuel + 1, f => cg.frameBytes f + maxList ((cg.callees f).map (maxStackAux cg fuel))

def maxStack (cg : CallGraph) (f : Nat) : Nat := maxStackAux cg (cg.rank f) f

private theorem callees_nil_of_rank_zero (cg : CallGraph) (f : Nat) (h0 : cg.rank f = 0) :
    cg.callees f = [] := by
  cases hC : cg.callees f with
  | nil => rfl
  | cons g gs => have := cg.acyclic f g (hC.symm ▸ List.Mem.head gs); omega

/-- `maxStackAux` is independent of fuel whenever `cg.rank f ≤ fuel`. -/
theorem maxStackAux_fuel_irrel (cg : CallGraph) :
    ∀ (n m : Nat) (f : Nat), cg.rank f ≤ n → cg.rank f ≤ m →
      maxStackAux cg n f = maxStackAux cg m f := by
  intro n; induction n with
  | zero =>
    intro m f hN _; cases m with
    | zero => rfl
    | succ _ => simp [maxStackAux, callees_nil_of_rank_zero cg f (by omega), maxList]
  | succ _ ih =>
    intro m f hN hM; cases m with
    | zero => simp [maxStackAux, callees_nil_of_rank_zero cg f (by omega), maxList]
    | succ m' =>
      simp only [maxStackAux]; congr 1; congr 1
      apply List.map_congr_left; intro g hMem
      have := cg.acyclic f g hMem; exact ih m' g (by omega) (by omega)

/-- Unfolding equation for `maxStack`. -/
theorem maxStack_unfold (cg : CallGraph) (f : Nat) :
    maxStack cg f = cg.frameBytes f + maxList ((cg.callees f).map (maxStack cg)) := by
  unfold maxStack
  rw [maxStackAux_fuel_irrel cg (cg.rank f) (cg.rank f + 1) f (Nat.le_refl _) (Nat.le_succ _)]
  simp only [maxStackAux]; congr 1; congr 1
  apply List.map_congr_left; intro g hMem
  have := cg.acyclic f g hMem
  exact maxStackAux_fuel_irrel cg (cg.rank f) (cg.rank g) g (by omega) (Nat.le_refl _)

/-- Valid call trace (call stack from caller to deepest active callee) in `cg`. -/
inductive ValidTrace (cg : CallGraph) : List Nat → Prop where
  | single (f : Nat) : ValidTrace cg [f]
  | call (f g : Nat) (rest : List Nat) :
      g ∈ cg.callees f → ValidTrace cg (g :: rest) → ValidTrace cg (f :: g :: rest)

def traceStackBytes (cg : CallGraph) : List Nat → Nat
  | []        => 0
  | f :: rest => cg.frameBytes f + traceStackBytes cg rest

/-- Every valid call trace starting at `f` uses at most `maxStack cg f` bytes. -/
theorem trace_le_maxStack (cg : CallGraph) :
    ∀ (f : Nat) (rest : List Nat),
      ValidTrace cg (f :: rest) →
      traceStackBytes cg (f :: rest) ≤ maxStack cg f := by
  intro f rest hTrace
  generalize hEq : (f :: rest) = t at hTrace
  induction hTrace generalizing f rest with
  | single _ =>
    injection hEq with hf hrest; subst hf; subst hrest
    rw [maxStack_unfold]; simp [traceStackBytes]
  | call _ g₀ rest₀ hMem _ ih =>
    injection hEq with hf hrest; subst hf; subst hrest
    have hSubLe := ih g₀ rest₀ rfl
    have hLeMax : maxStack cg g₀ ≤ maxList ((cg.callees f).map (maxStack cg)) :=
      le_maxList_of_mem (List.mem_map_of_mem hMem)
    rw [maxStack_unfold]; simp only [traceStackBytes] at hSubLe ⊢; omega

/-- **16 KB Stack Frame Upper Bound Soundness (`stack_bound_sound`)**. -/
theorem stack_bound_sound
    (cg : CallGraph) (main : Nat) (rest : List Nat)
    (hBound : ∀ f : Nat, cg.frameBytes f + maxList ((cg.callees f).map (maxStack cg)) ≤ 16384)
    (hTrace : ValidTrace cg (main :: rest)) :
    traceStackBytes cg (main :: rest) ≤ 16384 :=
  Nat.le_trans (trace_le_maxStack cg main rest hTrace) (by rw [maxStack_unfold]; exact hBound main)

/-- **Target-Derived Stack Bound Law (`traceStackBytes_le_target_bound`)**. -/
theorem traceStackBytes_le_target_bound
    (cg : CallGraph) (main : Nat) (rest : List Nat)
    (threadStackBytes maxStepStackBytes : Nat)
    (hLaw : maxStepStackBytes ≤ threadStackBytes / 4)
    (hBound : ∀ f : Nat,
      cg.frameBytes f + maxList ((cg.callees f).map (maxStack cg)) ≤ maxStepStackBytes)
    (hTrace : ValidTrace cg (main :: rest)) :
    traceStackBytes cg (main :: rest) ≤ maxStepStackBytes ∧
    traceStackBytes cg (main :: rest) ≤ threadStackBytes / 4 :=
  let h3 :=
    Nat.le_trans (trace_le_maxStack cg main rest hTrace)
      (by
        rw [maxStack_unfold]
        exact hBound main)
  ⟨h3, Nat.le_trans h3 hLaw⟩
/-! SECTION 5: Calf Step-Counted Cost Semantics & Perceus Zero-Extra-Allocation -/

/-- Calf-style step-counted cost pair separating computation `steps` from `allocs`. -/
structure CalfCost where
  steps  : Nat
  allocs : Nat
  deriving DecidableEq, Repr

/-- Monoidal addition of `CalfCost` across sequential execution steps. -/
def CalfCost.add (c₁ c₂ : CalfCost) : CalfCost :=
  { steps := c₁.steps + c₂.steps, allocs := c₁.allocs + c₂.allocs }

/-- Componentwise partial order on `CalfCost` (`c₁ ≤ c₂`). -/
def CalfCost.le (c₁ c₂ : CalfCost) : Prop :=
  c₁.steps ≤ c₂.steps ∧ c₁.allocs ≤ c₂.allocs

/-- Calf cost-aware outcome pairing a semantic state `α` with a `CalfCost`. -/
structure CalfOutcome (α : Type) where
  state : α
  cost  : CalfCost

/-- Value-equivalence coupled with a Calf cost upper bound (`o₁.cost ≤ o₂.cost`). -/
def CalfCostRefines {α : Type} (Equiv : α → α → Prop)
    (o₁ o₂ : CalfOutcome α) : Prop :=
  Equiv o₁.state o₂.state ∧ CalfCost.le o₁.cost o₂.cost

/-- Costed Perceus in-place reuse step: 1 computation step and 0 heap allocations. -/
def stepPerceusReuseCosted (h : Heap) (env : Env) (a : Addr) (newVal : Val) :
    CalfOutcome (Heap × Env) :=
  { state := stepPerceusReuse h env a newVal
    cost  := { steps := 1, allocs := 0 } }

/-- Costed functional drop + fresh allocation step: 1 computation step and 1 heap allocation. -/
def stepFunctionalCosted (h : Heap) (env : Env) (x : RootId) (a fresh : Addr) (newVal : Val) :
    CalfOutcome (Heap × Env) :=
  { state := stepFunctional h env x a fresh newVal
    cost  := { steps := 1, allocs := 1 } }

/-- Calf `CalfCost.le` is preserved under `CalfCost.add`. -/
theorem calf_cost_add_mono {a₁ a₂ b₁ b₂ : CalfCost}
    (h₁ : CalfCost.le a₁ b₁) (h₂ : CalfCost.le a₂ b₂) :
    CalfCost.le (CalfCost.add a₁ a₂) (CalfCost.add b₁ b₂) :=
  ⟨Nat.add_le_add h₁.1 h₂.1, Nat.add_le_add h₁.2 h₂.2⟩

/-- **Perceus Reuse Zero-Extra-Allocation Cost Theorem (`perceus_reuse_zero_extra_alloc_cost`)**:
Under `rc == 1` uniqueness, in-place reuse is observationally equivalent to functional drop +
fresh allocation while incurring strictly zero heap allocations (`allocs = 0 ≤ 1`). -/
theorem perceus_reuse_zero_extra_alloc_cost
    (h : Heap) (env : Env) (x : RootId) (a fresh : Addr) (oldVal newVal : Val)
    (hRootX : env x = Option.some a)
    (hRc1 : h a = Option.some (1, oldVal))
    (hUnique : ∀ r : RootId, r ≠ x → env r ≠ Option.some a)
    (hFreshNe : fresh ≠ a)
    (hFreshUnref : ∀ r : RootId, env r ≠ Option.some fresh) :
    let oReuse := stepPerceusReuseCosted h env a newVal
    let oFunc := stepFunctionalCosted h env x a fresh newVal
    CalfCostRefines
      (fun s₁ s₂ => ∀ r : RootId, readRoot s₁.1 s₁.2 r = readRoot s₂.1 s₂.2 r)
      oReuse oFunc ∧ oReuse.cost.allocs = 0 := by
  exact ⟨⟨perceus_reuse_equiv h env x a fresh oldVal newVal
    hRootX hRc1 hUnique hFreshNe hFreshUnref,
    ⟨Nat.le_refl 1, Nat.zero_le 1⟩⟩, rfl⟩

/-- Calf step-counted NLL trace judgment tracking `steps` and `allocs` for MVS-2A
borrow/release sequences. -/
inductive CostedNllSteps : BorrowState → BorrowState → CalfCost → Prop where
  | refl (s : BorrowState) :
      CostedNllSteps s s { steps := 0, allocs := 0 }
  | step {s₁ s₂ s₃ : BorrowState} {c : CalfCost} :
      CostedNllSteps s₁ s₂ c →
      NllStep s₂ s₃ →
      CostedNllSteps s₁ s₃ (CalfCost.add c { steps := 1, allocs := 0 })

/-- Costed NLL traces preserve `NoDataRace` disjointness. -/
theorem costed_nll_preserves_disjointness {s₁ s₂ : BorrowState} {c : CalfCost}
    (hTrace : CostedNllSteps s₁ s₂ c) (hSafe : NoDataRace s₁) : NoDataRace s₂ := by
  induction hTrace with
  | refl => exact hSafe
  | step _ hStep ih =>
    cases hStep with
    | mkBorrow l h p hCan => exact borrow_preserves_disjointness _ l h p ih hCan
    | mkRelease l h => exact release_preserves_disjointness _ l h ih

/-- **MVS-2A Cost Monotonicity & Zero-Allocation Bound (`mvs2a_cost_monotone_bound`)**:
Every MVS-2A NLL borrow/release step monotonically increases `steps` while incurring
strictly zero heap allocations (`allocs = 0`). -/
theorem mvs2a_cost_monotone_bound {s₁ s₂ s₃ : BorrowState} {c : CalfCost}
    (hTrace : CostedNllSteps s₁ s₂ c) (_hStep : NllStep s₂ s₃) :
    c.allocs = 0 ∧
    CalfCost.le c (CalfCost.add c { steps := 1, allocs := 0 }) := by
  clear _hStep
  have hZero : c.allocs = 0 := by
    induction hTrace with
    | refl => rfl
    | step _ _ ih => simp [CalfCost.add, ih]
  exact ⟨hZero, ⟨Nat.le_succ c.steps, Nat.le_refl c.allocs⟩⟩
/-- Single-step Calf-style cost record separating heap allocation delta from time steps. -/
structure CostStep where
  allocDelta : Nat
  timeSteps  : Nat
  deriving DecidableEq, Repr

/-- Perceus reuse step cost: `allocDelta = 0` when `rc = 1` (in-place reuse), else `1`. -/
def perceusReuseCost (rc : Nat) : CostStep :=
  if rc = 1 then { allocDelta := 0, timeSteps := 1 }
  else { allocDelta := 1, timeSteps := 1 }

/-- **Perceus Unique-Ref Zero-Alloc Theorem (`perceus_reuse_zero_alloc_when_unique`)**:
When `rc = 1`, `perceusReuseCost rc` incurs strictly zero heap allocation delta. -/
theorem perceus_reuse_zero_alloc_when_unique (rc : Nat) (h : rc = 1) :
    (perceusReuseCost rc).allocDelta = 0 := by
  simp [perceusReuseCost, h]

/-- **Perceus Fallback Allocation Upper Bound (`perceus_reuse_cost_le_fallback`)**:
For every reference count `rc`, `perceusReuseCost rc` allocates at most 1 cell. -/
theorem perceus_reuse_cost_le_fallback (rc : Nat) :
    (perceusReuseCost rc).allocDelta ≤ 1 := by
  by_cases h : rc = 1
  · simp [perceusReuseCost, h]
  · simp [perceusReuseCost, h]
end Gift03
