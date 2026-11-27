-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-!
# Gift45: SSA Form Dominance Tree Partial Order, Def-Before-Use Soundness,
# and Graph-Coloring Register Allocation Soundness

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, no Mathlib) covering
Compiler Middle-End (CFG, Dominance Tree Partial Order, SSA Def-Before-Use)
and Back-End (Liveness, Interference Graphs, Graph-Coloring Register Allocation,
Non-Clobbering Semantics, Move Coalescing, and Kempe Simplification).

All theorems are machine-checked with ZERO `sorry`, ZERO custom `axiom`,
and ZERO `admit`.
-/

namespace Gift45

universe u v w

/-! ## Section 1: List Helpers (Pure Core) -/

private theorem getLast?_snoc {α : Type u} (p : List α) (x : α) :
    (p ++ [x]).getLast? = some x := by
  induction p with
  | nil => rfl
  | cons a l ih =>
    cases l with
    | nil => rfl
    | cons b l' => exact ih

private theorem getLast?_append_cons {α : Type u} (p : List α) (s : α) (ss : List α) :
    (p ++ (s :: ss)).getLast? = (s :: ss).getLast? := by
  induction p with
  | nil => rfl
  | cons a l ih =>
    cases l with
    | nil => rfl
    | cons b l' => exact ih

private theorem mem_of_prefix {α : Type u} {q suf p : List α} {x : α}
    (hpref : q ++ suf = p) (hx : x ∈ q) : x ∈ p := by
  rw [← hpref]
  exact List.mem_append_left suf hx

private theorem length_lt_of_not_nodup_or_sub {α : Type u} [DecidableEq α] :
    ∀ (cand used : List α), cand.Nodup → used.length < cand.length →
      ∃ c ∈ cand, c ∉ used := by
  intro cand
  induction cand with
  | nil =>
    intro used _ hlt
    exact absurd hlt (Nat.not_lt_zero _)
  | cons a rest ih =>
    intro used hnd hlt
    by_cases ha : a ∈ used
    · have hnd_rest : rest.Nodup := (List.nodup_cons.mp hnd).2
      have ha_notin_rest : a ∉ rest := (List.nodup_cons.mp hnd).1
      -- Remove all occurrences of `a` from `used` (at least one exists since `a ∈ used`)
      let used' := used.filter (fun x => decide (x ≠ a))
      have hlen_lt : used'.length < used.length := by
        clear ih hnd hlt hnd_rest ha_notin_rest
        induction used with
        | nil => cases ha
        | cons u us ihu =>
          simp only [used', List.filter_cons]
          by_cases hua : u = a
          · subst hua
            simp only [ne_eq, not_true_eq_false, decide_false, List.length_cons]
            exact Nat.lt_succ_of_le (List.length_filter_le _ _)
          · have hdec : decide (u ≠ a) = true := decide_eq_true hua
            simp only [hdec, List.length_cons]
            have ha_us : a ∈ us := by
              cases List.mem_cons.mp ha with
              | inl h => exact absurd h.symm hua
              | inr h => exact h
            exact Nat.succ_lt_succ (ihu ha_us)
      have hlt' : used'.length < rest.length := by
        simp only [List.length_cons] at hlt
        omega
      obtain ⟨c, hc_rest, hc_not_used'⟩ := ih used' hnd_rest hlt'
      have hc_ne_a : c ≠ a := fun h => ha_notin_rest (h ▸ hc_rest)
      have hc_not_used : c ∉ used := by
        intro hc_used
        apply hc_not_used'
        exact List.mem_filter.mpr ⟨hc_used, decide_eq_true hc_ne_a⟩
      exact ⟨c, List.mem_cons_of_mem a hc_rest, hc_not_used⟩
    · exact ⟨a, List.mem_cons_self, ha⟩

/-! ## Section 2: Control-Flow Graphs, Execution Paths, and Reachability -/

/-- A Control-Flow Graph (CFG) with a distinguished `entry` block and directed `Edge` relation. -/
structure CFG (Node : Type u) where
  entry : Node
  Edge  : Node → Node → Prop

/-- An execution path starting at `G.entry`, built by extending along valid CFG edges. -/
inductive Path {Node : Type u} (G : CFG Node) : List Node → Prop where
  | single : Path G [G.entry]
  | snoc {p : List Node} {u v : Node} :
      Path G p → p.getLast? = some u → G.Edge u v → Path G (p ++ [v])

/-- A node `u` is reachable in `G` iff there exists an execution path from `G.entry` visiting `u`. -/
def Reachable {Node : Type u} (G : CFG Node) (u : Node) : Prop :=
  ∃ p, Path G p ∧ u ∈ p

/-- Every execution path contains `G.entry`. -/
theorem path_entry_mem {Node : Type u} {G : CFG Node} {p : List Node}
    (hp : Path G p) : G.entry ∈ p := by
  induction hp with
  | single => exact List.mem_cons_self
  | snoc _ _ _ ih => exact List.mem_append_left _ ih

/-- `G.entry` is always reachable. -/
theorem reachable_entry {Node : Type u} (G : CFG Node) : Reachable G G.entry :=
  ⟨[G.entry], Path.single, List.mem_cons_self⟩

/-- Any execution path visiting `u` has a valid prefix ending at `u`. -/
theorem path_prefix_ending_at {Node : Type u} {G : CFG Node} {p : List Node} {u : Node}
    (hp : Path G p) (hu : u ∈ p) :
    ∃ q suf, Path G q ∧ q.getLast? = some u ∧ q ++ suf = p := by
  induction hp with
  | single =>
    have hEq : u = G.entry := List.mem_singleton.mp hu
    subst hEq
    exact ⟨[G.entry], [], Path.single, rfl, rfl⟩
  | @snoc p' x y hp' hlast hedge ih =>
    cases List.mem_append.mp hu with
    | inl hup' =>
      obtain ⟨q, suf, hq, hqlast, hpref⟩ := ih hup'
      refine ⟨q, suf ++ [y], hq, hqlast, ?_⟩
      rw [← List.append_assoc, hpref]
    | inr huy =>
      have hEq : u = y := List.mem_singleton.mp huy
      subst hEq
      exact ⟨p' ++ [u], [], Path.snoc hp' hlast hedge, getLast?_snoc p' u, List.append_nil _⟩

/-- First-visit prefix decomposition: any execution path visiting `u` has a prefix
`q_init ++ [u]` where `u` does not appear in `q_init`, and either `q_init = []`
(when `u = G.entry`) or `Path G q_init`. -/
theorem path_first_visit_prefix {Node : Type u} [DecidableEq Node]
    {G : CFG Node} {p : List Node} {u : Node}
    (hp : Path G p) (hu : u ∈ p) :
    ∃ q_init suf,
      Path G (q_init ++ [u]) ∧
      u ∉ q_init ∧
      (q_init = [] ∨ Path G q_init) ∧
      (q_init ++ [u]) ++ suf = p := by
  induction hp with
  | single =>
    have hEq : u = G.entry := List.mem_singleton.mp hu
    subst hEq
    exact ⟨[], [], Path.single, List.not_mem_nil, Or.inl rfl, rfl⟩
  | @snoc p' x y hp' hlast hedge ih =>
    by_cases hup' : u ∈ p'
    · obtain ⟨q_init, suf, hq, hnot, hinit, hpref⟩ := ih hup'
      refine ⟨q_init, suf ++ [y], hq, hnot, hinit, ?_⟩
      rw [← List.append_assoc, hpref]
    · have huy : u ∈ [y] := by
        cases List.mem_append.mp hu with
        | inl h => exact absurd h hup'
        | inr h => exact h
      have hEq : u = y := List.mem_singleton.mp huy
      subst hEq
      exact ⟨p', [], Path.snoc hp' hlast hedge, hup', Or.inr hp', List.append_nil _⟩

/-- Walk relation for splicing suffixes onto prefixes in a CFG. -/
inductive Walk {Node : Type u} (G : CFG Node) : Node → List Node → Prop where
  | nil (x : Node) : Walk G x []
  | cons {x y : Node} {rest : List Node} :
      G.Edge x y → Walk G y rest → Walk G x (y :: rest)

/-- Splicing a valid `Path` ending at `x` with a `Walk` starting from `x` yields a valid `Path`. -/
theorem path_append_walk {Node : Type u} {G : CFG Node} {q suf : List Node} {x : Node}
    (hq : Path G q) (hlast : q.getLast? = some x) (hw : Walk G x suf) :
    Path G (q ++ suf) := by
  induction hw generalizing q with
  | nil _ =>
    simpa using hq
  | @cons x y rest hedge hw' ih =>
    have hq' : Path G (q ++ [y]) := Path.snoc hq hlast hedge
    have hlast' : (q ++ [y]).getLast? = some y := getLast?_snoc q y
    have hres := ih hq' hlast'
    simpa [List.append_assoc] using hres

/-- A walk extended on the right by a single edge remains a valid walk. -/
theorem walk_snoc {Node : Type u} {G : CFG Node} {x y z : Node} {suf : List Node}
    (hw : Walk G x suf) (hlast : (x :: suf).getLast? = some y) (hedge : G.Edge y z) :
    Walk G x (suf ++ [z]) := by
  induction hw with
  | nil x =>
    have hEq : x = y := Option.some.inj hlast
    subst hEq
    exact Walk.cons hedge (Walk.nil z)
  | @cons a b rest h_ab hw_b ih =>
    simp only [List.cons_append]
    have hlast' : (b :: rest).getLast? = some y := by
      simpa using hlast
    exact Walk.cons h_ab (ih hlast')

/-- Splitting a path at the *last* occurrence of either `a` or `b`:
yields a decomposition `p = pref ++ suf` where `pref` ends at `w ∈ {a, b}`,
`a ∉ suf`, `b ∉ suf`, and `Walk G w suf`. -/
theorem path_last_visit_pair {Node : Type u} [DecidableEq Node]
    {G : CFG Node} {p : List Node} {a b : Node}
    (hp : Path G p) (hab : a ∈ p ∨ b ∈ p) :
    ∃ pref w suf,
      Path G pref ∧
      pref.getLast? = some w ∧
      (w = a ∨ w = b) ∧
      Walk G w suf ∧
      a ∉ suf ∧
      b ∉ suf ∧
      pref ++ suf = p := by
  induction hp with
  | single =>
    have hEq : a = G.entry ∨ b = G.entry := by
      cases hab with
      | inl h => exact Or.inl (List.mem_singleton.mp h)
      | inr h => exact Or.inr (List.mem_singleton.mp h)
    refine ⟨[G.entry], G.entry, [], Path.single, rfl, ?_, Walk.nil _, List.not_mem_nil, List.not_mem_nil, rfl⟩
    cases hEq with
    | inl h => exact Or.inl h.symm
    | inr h => exact Or.inr h.symm
  | @snoc p' x y hp' hlast hedge ih =>
    by_cases hy : y = a ∨ y = b
    · exact ⟨p' ++ [y], y, [], Path.snoc hp' hlast hedge, getLast?_snoc p' y, hy,
             Walk.nil y, List.not_mem_nil, List.not_mem_nil, List.append_nil _⟩
    · have hya : y ≠ a := fun h => hy (Or.inl h)
      have hyb : y ≠ b := fun h => hy (Or.inr h)
      have hab' : a ∈ p' ∨ b ∈ p' := by
        cases hab with
        | inl ha =>
          cases List.mem_append.mp ha with
          | inl h => exact Or.inl h
          | inr h => exact absurd (List.mem_singleton.mp h).symm hya
        | inr hb =>
          cases List.mem_append.mp hb with
          | inl h => exact Or.inr h
          | inr h => exact absurd (List.mem_singleton.mp h).symm hyb
      obtain ⟨pref, w, suf, hpref, hpref_last, hw_ab, hwalk, ha_nsuf, hb_nsuf, hsplit⟩ := ih hab'
      -- Determine the last node of `w :: suf` is `x`
      have hwsuf_last : (w :: suf).getLast? = some x := by
        cases suf with
        | nil =>
          simp only [List.append_nil] at hsplit
          rw [hsplit] at hpref_last
          rw [hpref_last] at hlast
          simpa using hlast
        | cons s ss =>
          have h1 : (pref ++ (s :: ss)).getLast? = (s :: ss).getLast? :=
            getLast?_append_cons pref s ss
          rw [hsplit] at h1
          rw [hlast] at h1
          simpa using h1.symm
      refine ⟨pref, w, suf ++ [y], hpref, hpref_last, hw_ab,
              walk_snoc hwalk hwsuf_last hedge, ?_, ?_, ?_⟩
      · intro ha_in
        cases List.mem_append.mp ha_in with
        | inl h => exact ha_nsuf h
        | inr h => exact hya (List.mem_singleton.mp h).symm
      · intro hb_in
        cases List.mem_append.mp hb_in with
        | inl h => exact hb_nsuf h
        | inr h => exact hyb (List.mem_singleton.mp h).symm
      · rw [← List.append_assoc, hsplit]

/-! ## Section 3: Dominance Relation & Dominance Tree Partial Order -/

/-- Node `d` dominates node `u` in `G` iff every execution path from `G.entry`
visiting `u` must also pass through `d`. -/
def Dom {Node : Type u} (G : CFG Node) (d u : Node) : Prop :=
  ∀ p, Path G p → u ∈ p → d ∈ p

/-- Strict dominance: `d` dominates `u` and `d ≠ u`. -/
def SDom {Node : Type u} (G : CFG Node) (d u : Node) : Prop :=
  Dom G d u ∧ d ≠ u

/-- **Theorem 1 (`dom_refl`)**: Dominance is reflexive — every node dominates itself. -/
theorem dom_refl {Node : Type u} (G : CFG Node) (u : Node) :
    Dom G u u :=
  fun _ _ hu => hu

/-- **Theorem 2 (`dom_trans`)**: Dominance is transitive. -/
theorem dom_trans {Node : Type u} (G : CFG Node) {a b c : Node}
    (hab : Dom G a b) (hbc : Dom G b c) :
    Dom G a c :=
  fun p hp hc => hab p hp (hbc p hp hc)

/-- **Theorem 3 (`dom_entry`)**: `G.entry` dominates every node (and in particular every reachable node). -/
theorem dom_entry {Node : Type u} (G : CFG Node) (u : Node) :
    Dom G G.entry u :=
  fun _ hp _ => path_entry_mem hp

/-- Explicit reachable specialization of `dom_entry`. -/
theorem dom_entry_reachable {Node : Type u} (G : CFG Node) {u : Node}
    (_hreach : Reachable G u) : Dom G G.entry u :=
  dom_entry G u

/-- **Dominance Antisymmetry (`dom_antisym`)**: On reachable nodes, dominance is antisymmetric,
making `(Reachable G, Dom G)` a partial order. -/
theorem dom_antisym {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b : Node}
    (hreach : Reachable G a) (hab : Dom G a b) (hba : Dom G b a) :
    a = b := by
  obtain ⟨p, hp, ha⟩ := hreach
  obtain ⟨q_init, _suf, hq, ha_notin, hinit, _hpref⟩ := path_first_visit_prefix hp ha
  have hb_in_q : b ∈ q_init ++ [a] := hba (q_init ++ [a]) hq (List.mem_append_right _ List.mem_cons_self)
  cases List.mem_append.mp hb_in_q with
  | inr hba_mem =>
    exact (List.mem_singleton.mp hba_mem).symm
  | inl hb_init =>
    cases hinit with
    | inl hnil =>
      subst hnil
      exact absurd hb_init List.not_mem_nil
    | inr hpath_init =>
      have ha_init : a ∈ q_init := hab q_init hpath_init hb_init
      exact absurd ha_init ha_notin

/-- Strict dominance is irreflexive. -/
theorem sdom_irrefl {Node : Type u} (G : CFG Node) (u : Node) :
    ¬ SDom G u u :=
  fun ⟨_, hne⟩ => hne rfl

/-- Strict dominance is asymmetric on reachable nodes. -/
theorem sdom_asymm {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b : Node}
    (hreach : Reachable G a) (hab : SDom G a b) : ¬ SDom G b a :=
  fun hba => hab.2 (dom_antisym G hreach hab.1 hba.1)

/-- Strict dominance is transitive on reachable nodes. -/
theorem sdom_trans {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b c : Node}
    (hreach : Reachable G a) (hab : SDom G a b) (hbc : SDom G b c) :
    SDom G a c := by
  refine ⟨dom_trans G hab.1 hbc.1, ?_⟩
  intro hac
  subst hac
  exact hab.2 (dom_antisym G hreach hab.1 hbc.1)

/-- **Dominance Tree Theorem (`dom_tree_total`)**: The dominators of any reachable node `c`
are linearly ordered by `Dom G` — establishing that dominance forms a tree rooted at `G.entry`. -/
theorem dom_tree_total {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b c : Node}
    (hreach : Reachable G c) (hac : Dom G a c) (hbc : Dom G b c) :
    Dom G a b ∨ Dom G b a := by
  obtain ⟨p, hp, hc⟩ := hreach
  obtain ⟨q, _suf0, hq, hqlast, _⟩ := path_prefix_ending_at hp hc
  have hc_q : c ∈ q := by
    cases hq with
    | single =>
      have hEq : G.entry = c := Option.some.inj hqlast
      subst hEq
      exact List.mem_cons_self
    | @snoc p' x y _ _ _ =>
      have hEq : y = c := Option.some.inj (by rw [getLast?_snoc] at hqlast; exact hqlast)
      subst hEq
      exact List.mem_append_right _ List.mem_cons_self
  have ha_q : a ∈ q := hac q hq hc_q
  obtain ⟨pref, w, suf, _hpref, _hpref_last, hw_ab, hwalk, ha_nsuf, hb_nsuf, hsplit⟩ :=
    path_last_visit_pair hq (Or.inl ha_q)
  -- `c` is the last element of `q = pref ++ suf`, so either `suf = []` (hence `c = w`) or `c ∈ suf`.
  have hc_wsuf : c = w ∨ c ∈ suf := by
    cases suf with
    | nil =>
      simp only [List.append_nil] at hsplit
      rw [hsplit] at _hpref_last
      rw [_hpref_last] at hqlast
      exact Or.inl (Option.some.inj hqlast).symm
    | cons s ss =>
      have h1 : (pref ++ (s :: ss)).getLast? = (s :: ss).getLast? :=
        getLast?_append_cons pref s ss
      rw [hsplit, hqlast] at h1
      exact Or.inr (List.mem_of_getLast? h1.symm)
  cases hw_ab with
  | inl hwa =>
    -- Last occurrence of `{a, b}` in `q` is `a`, so `b` dominates `a`.
    subst hwa
    refine Or.inr (fun r hr ha_r => ?_)
    obtain ⟨r', suf_r, hr', hr'_last, hr_split⟩ := path_prefix_ending_at hr ha_r
    have hspliced : Path G (r' ++ suf) := path_append_walk hr' hr'_last hwalk
    have hc_spliced : c ∈ r' ++ suf := by
      cases hc_wsuf with
      | inl hcw =>
        subst hcw
        exact List.mem_append_left suf (List.mem_of_getLast? hr'_last)
      | inr hcsuf =>
        exact List.mem_append_right r' hcsuf
    have hb_spliced : b ∈ r' ++ suf := hbc (r' ++ suf) hspliced hc_spliced
    cases List.mem_append.mp hb_spliced with
    | inl hb_r' => exact mem_of_prefix hr_split hb_r'
    | inr hb_suf => exact absurd hb_suf hb_nsuf
  | inr hwb =>
    -- Last occurrence of `{a, b}` in `q` is `b`, so `a` dominates `b`.
    subst hwb
    refine Or.inl (fun r hr hb_r => ?_)
    obtain ⟨r', suf_r, hr', hr'_last, hr_split⟩ := path_prefix_ending_at hr hb_r
    have hspliced : Path G (r' ++ suf) := path_append_walk hr' hr'_last hwalk
    have hc_spliced : c ∈ r' ++ suf := by
      cases hc_wsuf with
      | inl hcw =>
        subst hcw
        exact List.mem_append_left suf (List.mem_of_getLast? hr'_last)
      | inr hcsuf =>
        exact List.mem_append_right r' hcsuf
    have ha_spliced : a ∈ r' ++ suf := hac (r' ++ suf) hspliced hc_spliced
    cases List.mem_append.mp ha_spliced with
    | inl ha_r' => exact mem_of_prefix hr_split ha_r'
    | inr ha_suf => exact absurd ha_suf ha_nsuf

/-! ## Section 4: SSA Program & Def-Before-Use Soundness -/

/-- A Static Single Assignment (SSA) program over a CFG:
every variable `v` has a unique defining block `defBlock v`, `Uses u v` records
that block `u` uses variable `v`, and `ssaDom` enforces the SSA dominance invariant
that `defBlock v` dominates every block `u` that uses `v`. -/
structure SSAProgram (Node : Type u) (Var : Type v) where
  cfg      : CFG Node
  defBlock : Var → Node
  Uses     : Node → Var → Prop
  ssaDom   : ∀ v u, Uses u v → Dom cfg (defBlock v) u

/-- Along execution path `p`, block `d` has already executed by the time control reaches `u`:
there exists a valid prefix `q` of `p` ending at `u` such that `d ∈ q`. -/
def AlreadyExecuted {Node : Type u} (G : CFG Node) (p : List Node) (d u : Node) : Prop :=
  ∃ q suf, Path G q ∧ q.getLast? = some u ∧ q ++ suf = p ∧ d ∈ q

/-- **Theorem 4 (`ssa_def_before_use`) — SSA Def-Before-Use Soundness**:
In a valid SSA program, on EVERY execution path `p` from `entry` reaching a block `u`
that uses variable `v`, `defBlock v` has ALWAYS already executed (both `defBlock v ∈ p`
and `AlreadyExecuted P.cfg p (P.defBlock v) u`). -/
theorem ssa_def_before_use {Node : Type u} {Var : Type v}
    (P : SSAProgram Node Var) {v : Var} {u : Node} {p : List Node}
    (huse : P.Uses u v) (hp : Path P.cfg p) (hu : u ∈ p) :
    P.defBlock v ∈ p ∧ AlreadyExecuted P.cfg p (P.defBlock v) u := by
  have hdom : Dom P.cfg (P.defBlock v) u := P.ssaDom v u huse
  obtain ⟨q, suf, hq, hqlast, hpref⟩ := path_prefix_ending_at hp hu
  have hu_q : u ∈ q := List.mem_of_getLast? hqlast
  have hdef_q : P.defBlock v ∈ q := hdom q hq hu_q
  exact ⟨mem_of_prefix hpref hdef_q, ⟨q, suf, hq, hqlast, hpref, hdef_q⟩⟩

/-- Strict Def-Before-Use Soundness: when a use of `v` occurs in a block `u` distinct
from `defBlock v`, `defBlock v` has executed *strictly* prior to the first arrival at `u`. -/
theorem ssa_strict_def_before_use {Node : Type u} [DecidableEq Node] {Var : Type v}
    (P : SSAProgram Node Var) {v : Var} {u : Node} {p : List Node}
    (huse : P.Uses u v) (hne : P.defBlock v ≠ u) (hp : Path P.cfg p) (hu : u ∈ p) :
    ∃ q_init suf,
      Path P.cfg (q_init ++ [u]) ∧
      u ∉ q_init ∧
      (q_init ++ [u]) ++ suf = p ∧
      P.defBlock v ∈ q_init := by
  have hdom : Dom P.cfg (P.defBlock v) u := P.ssaDom v u huse
  obtain ⟨q_init, suf, hq, hu_notin, _hinit, hpref⟩ := path_first_visit_prefix hp hu
  have hdef_in : P.defBlock v ∈ q_init ++ [u] :=
    hdom (q_init ++ [u]) hq (List.mem_append_right _ List.mem_cons_self)
  cases List.mem_append.mp hdef_in with
  | inl hdef_init =>
    exact ⟨q_init, suf, hq, hu_notin, hpref, hdef_init⟩
  | inr hdef_u =>
    exact absurd (List.mem_singleton.mp hdef_u) hne

/-! ## Section 5: Liveness, Interference Graph & Graph-Coloring Register Allocation -/

/-- A Register Interference Graph over variables `Var` with a symmetric `Interfere` relation
and a liveness predicate `LiveAt` linking simultaneous liveness of distinct variables to interference. -/
structure InterferenceGraph (Node : Type u) (Var : Type v) where
  Interfere      : Var → Var → Prop
  interfere_sym  : ∀ u v, Interfere u v → Interfere v u
  LiveAt         : Node → Var → Prop
  live_interfere : ∀ n u v, u ≠ v → LiveAt n u → LiveAt n v → Interfere u v

/-- A register coloring `color : Var → Reg` is valid iff no two interfering variables
are assigned the same physical register. -/
def ValidColoring {Var : Type v} {Reg : Type w}
    (Interfere : Var → Var → Prop) (color : Var → Reg) : Prop :=
  ∀ u v, Interfere u v → color u ≠ color v

/-- **Theorem 5 (`register_coloring_no_clobber`) — Register Allocation No-Clobber Soundness**:
Under a `ValidColoring`, two simultaneously live interfering variables NEVER map to the
same physical register. -/
theorem register_coloring_no_clobber {Node : Type u} {Var : Type v} {Reg : Type w}
    (IG : InterferenceGraph Node Var) (color : Var → Reg)
    (hvalid : ValidColoring IG.Interfere color)
    {n : Node} {u v : Var}
    (_hlu : IG.LiveAt n u) (_hlv : IG.LiveAt n v)
    (hinterf : IG.Interfere u v) :
    color u ≠ color v :=
  hvalid u v hinterf

/-- Corollary: any two distinct simultaneously live variables at program point `n`
receive distinct physical registers under a `ValidColoring`. -/
theorem register_coloring_live_distinct {Node : Type u} {Var : Type v} {Reg : Type w}
    (IG : InterferenceGraph Node Var) (color : Var → Reg)
    (hvalid : ValidColoring IG.Interfere color)
    {n : Node} {u v : Var}
    (hne : u ≠ v) (hlu : IG.LiveAt n u) (hlv : IG.LiveAt n v) :
    color u ≠ color v :=
  register_coloring_no_clobber IG color hvalid hlu hlv (IG.live_interfere n u v hne hlu hlv)

/-- Functional register file update: writing `val` to physical register `r`. -/
def writeReg {Reg : Type w} [DecidableEq Reg] {Val : Type u}
    (rf : Reg → Val) (r : Reg) (val : Val) : Reg → Val :=
  fun r' => if r' = r then val else rf r'

/-- **Zero-Clobber Store Preservation**: Under a `ValidColoring`, writing a new value to the
physical register assigned to `u` leaves the physical register of any simultaneously live
interfering variable `v` completely untouched. -/
theorem register_write_preserves_live_var {Node : Type u} {Var : Type v}
    {Reg : Type w} [DecidableEq Reg] {Val : Type u}
    (IG : InterferenceGraph Node Var) (color : Var → Reg)
    (hvalid : ValidColoring IG.Interfere color)
    (rf : Reg → Val) (val : Val)
    {n : Node} {u v : Var}
    (hlu : IG.LiveAt n u) (hlv : IG.LiveAt n v)
    (hinterf : IG.Interfere u v) :
    writeReg rf (color u) val (color v) = rf (color v) := by
  have hne : color u ≠ color v := register_coloring_no_clobber IG color hvalid hlu hlv hinterf
  unfold writeReg
  simp only [hne.symm, ↓reduceIte]

/-- Any colorable interference graph must be irreflexive. -/
theorem interfere_irrefl_of_valid_coloring {Var : Type v} {Reg : Type w}
    {Interfere : Var → Var → Prop} {color : Var → Reg}
    (hvalid : ValidColoring Interfere color) (v : Var) :
    ¬ Interfere v v :=
  fun h => hvalid v v h rfl

/-- **Move Coalescing Soundness**: Given a valid coloring, reassigning variable `u` to match
a non-interfering variable `v`'s register (`color v`) preserves `ValidColoring` provided
none of `u`'s interfering neighbors already use `color v`. -/
theorem coalesce_preserves_valid_coloring {Var : Type v} [DecidableEq Var] {Reg : Type w}
    {Interfere : Var → Var → Prop}
    (hsym : ∀ x y, Interfere x y → Interfere y x)
    (color : Var → Reg) (hvalid : ValidColoring Interfere color)
    (u v : Var)
    (hno_conflict : ∀ w, Interfere u w → color w ≠ color v) :
    ValidColoring Interfere (fun x => if x = u then color v else color x) := by
  intro x y hxy
  by_cases hxu : x = u
  · subst hxu
    by_cases hyx : y = x
    · subst hyx
      exact absurd hxy (interfere_irrefl_of_valid_coloring hvalid y)
    · simp only [↓reduceIte, hyx]
      exact (hno_conflict y hxy).symm
  · by_cases hyu : y = u
    · subst hyu
      simp only [hxu, ↓reduceIte]
      exact hno_conflict x (hsym x y hxy)
    · simp only [hxu, hyu, ↓reduceIte]
      exact hvalid x y hxy

/-- **Chaitin-Briggs Kempe Simplification Extension Soundness**:
If variable `v` has a finite list `neighbors` containing all of its interfering neighbors
with `neighbors.length < k`, and `color` is a valid `Fin k` coloring on all variables
other than `v`, then there exists a register `c : Fin k` such that updating `v ↦ c`
yields a globally valid `Fin k` coloring (assuming `¬ Interfere v v`). -/
theorem kempe_simplification_extend {Var : Type v} [DecidableEq Var] {k : Nat}
    {Interfere : Var → Var → Prop}
    (hsym : ∀ x y, Interfere x y → Interfere y x)
    (hirrefl : ∀ x, ¬ Interfere x x)
    (v : Var) (neighbors : List Var)
    (hcov : ∀ w, Interfere v w → w ∈ neighbors)
    (hdeg : neighbors.length < k)
    (color : Var → Fin k)
    (hvalid_rest : ∀ x y, x ≠ v → y ≠ v → Interfere x y → color x ≠ color y) :
    ∃ c : Fin k, ValidColoring Interfere (fun x => if x = v then c else color x) := by
  let usedColors : List (Fin k) := neighbors.map color
  have hlen_used : usedColors.length < (List.finRange k).length := by
    simp only [usedColors, List.length_map, List.length_finRange]
    exact hdeg
  obtain ⟨c, _hc_in, hc_notin⟩ :=
    length_lt_of_not_nodup_or_sub (List.finRange k) usedColors (List.nodup_finRange k) hlen_used
  refine ⟨c, ?_⟩
  intro x y hxy
  by_cases hxv : x = v
  · subst hxv
    by_cases hyx : y = x
    · subst hyx
      exact absurd hxy (hirrefl y)
    · simp only [↓reduceIte, hyx]
      intro hEq
      apply hc_notin
      exact List.mem_map.mpr ⟨y, hcov y hxy, hEq.symm⟩
  · by_cases hyv : y = v
    · subst hyv
      simp only [hxv, ↓reduceIte]
      intro hEq
      apply hc_notin
      exact List.mem_map.mpr ⟨x, hcov x (hsym x y hxy), hEq⟩
    · simp only [hxv, hyv, ↓reduceIte]
      exact hvalid_rest x y hxv hyv hxy

/-! ## Section 6: Concrete Verified Example (Diamond CFG + SSA + 2-Coloring) -/

inductive DiamondBlock where
  | entry | thenBB | elseBB | mergeBB
  deriving DecidableEq, Repr

def diamondCFG : CFG DiamondBlock where
  entry := .entry
  Edge
    | .entry,  .thenBB  => True
    | .entry,  .elseBB  => True
    | .thenBB, .mergeBB => True
    | .elseBB, .mergeBB => True
    | _,       _        => False

theorem diamond_dom_entry_merge : Dom diamondCFG .entry .mergeBB :=
  dom_entry diamondCFG .mergeBB

theorem diamond_not_dom_then_merge : ¬ Dom diamondCFG .thenBB .mergeBB := by
  intro hdom
  have hp1 : Path diamondCFG [.entry, .elseBB] :=
    Path.snoc Path.single rfl trivial
  have hp2 : Path diamondCFG [.entry, .elseBB, .mergeBB] :=
    Path.snoc hp1 rfl trivial
  have hmem : DiamondBlock.thenBB ∈ ([.entry, .elseBB, .mergeBB] : List DiamondBlock) :=
    hdom _ hp2 (by decide)
  revert hmem
  decide

/-! ## Section 7: Axiom Audit (`#print axioms`) -/

#print axioms dom_refl
#print axioms dom_trans
#print axioms dom_entry
#print axioms dom_antisym
#print axioms sdom_irrefl
#print axioms sdom_asymm
#print axioms sdom_trans
#print axioms dom_tree_total
#print axioms ssa_def_before_use
#print axioms ssa_strict_def_before_use
#print axioms register_coloring_no_clobber
#print axioms register_coloring_live_distinct
#print axioms register_write_preserves_live_var
#print axioms coalesce_preserves_valid_coloring
#print axioms kempe_simplification_extend
#print axioms diamond_dom_entry_merge
#print axioms diamond_not_dom_then_merge

end Gift45
