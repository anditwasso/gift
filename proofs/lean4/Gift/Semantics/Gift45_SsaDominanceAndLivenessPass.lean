-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M4) @discipline(SystemsAndMemory) @axis(MemoryAndResourceSafety)
/-! # Gift45: SSA Dominance Tree Partial Order, Def-Before-Use,
& Graph-Coloring Register Allocation -/

namespace Gift45

universe u v w

/-! ## Section 1: List Helpers -/

private theorem getLast?_snoc {α : Type u} (p : List α) (x : α) :
    (p ++ [x]).getLast? = some x := by
  induction p with
  | nil => rfl
  | cons _ l ih =>
    cases l with
    | nil => rfl
    | cons _ _ => exact ih

private theorem getLast?_append_cons {α : Type u} (p : List α) (s : α) (ss : List α) :
    (p ++ (s :: ss)).getLast? = (s :: ss).getLast? := by
  induction p with
  | nil => rfl
  | cons _ l ih =>
    cases l with
    | nil => rfl
    | cons _ _ => exact ih

private theorem mem_of_prefix {α : Type u} {q suf p : List α} {x : α}
    (hpref : q ++ suf = p) (hx : x ∈ q) : x ∈ p :=
  hpref ▸ List.mem_append_left suf hx

private theorem length_lt_of_not_nodup_or_sub {α : Type u} [DecidableEq α] :
    ∀ (cand used : List α), cand.Nodup → used.length < cand.length → ∃ c ∈ cand, c ∉ used := by
  intro cand
  induction cand with
  | nil =>
    intro _ _ hlt
    exact absurd hlt (Nat.not_lt_zero _)
  | cons a rest ih =>
    intro used hnd hlt
    by_cases ha : a ∈ used
    · obtain ⟨ha_notin_rest, hnd_rest⟩ := List.nodup_cons.mp hnd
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
            exact Nat.succ_lt_succ (ihu (match List.mem_cons.mp ha with
              | .inl h => absurd h.symm hua
              | .inr h => h))
      have hlt' : used'.length < rest.length := by
        simp only [List.length_cons] at hlt
        omega
      obtain ⟨c, hc_rest, hc_not_used'⟩ := ih used' hnd_rest hlt'
      exact ⟨c, List.mem_cons_of_mem a hc_rest, fun hc_used =>
        hc_not_used' (List.mem_filter.mpr
          ⟨hc_used, decide_eq_true fun h => ha_notin_rest (h ▸ hc_rest)⟩)⟩
    · exact ⟨a, List.mem_cons_self, ha⟩

/-! ## Section 2: Control-Flow Graphs, Execution Paths, and Reachability -/

structure CFG (Node : Type u) where
  entry : Node
  Edge  : Node → Node → Prop

inductive Path {Node : Type u} (G : CFG Node) : List Node → Prop where
  | single : Path G [G.entry]
  | snoc {p : List Node} {u v : Node} :
      Path G p → p.getLast? = some u → G.Edge u v → Path G (p ++ [v])

def Reachable {Node : Type u} (G : CFG Node) (u : Node) : Prop := ∃ p, Path G p ∧ u ∈ p

theorem path_entry_mem {Node : Type u} {G : CFG Node} {p : List Node}
    (hp : Path G p) : G.entry ∈ p := by
  induction hp with
  | single => exact List.mem_cons_self
  | snoc _ _ _ ih => exact List.mem_append_left _ ih

theorem path_prefix_ending_at {Node : Type u} {G : CFG Node} {p : List Node} {u : Node}
    (hp : Path G p) (hu : u ∈ p) :
    ∃ q suf, Path G q ∧ q.getLast? = some u ∧ q ++ suf = p := by
  induction hp with
  | single =>
    have hEq := List.mem_singleton.mp hu
    subst hEq
    exact ⟨[G.entry], [], Path.single, rfl, rfl⟩
  | @snoc p' _ y hp' hlast hedge ih =>
    cases List.mem_append.mp hu with
    | inl hup' =>
      obtain ⟨q, suf, hq, hqlast, hpref⟩ := ih hup'
      exact ⟨q, suf ++ [y], hq, hqlast, by rw [← List.append_assoc, hpref]⟩
    | inr huy =>
      have hEq := List.mem_singleton.mp huy
      subst hEq
      exact ⟨p' ++ [u], [], Path.snoc hp' hlast hedge, getLast?_snoc p' u, List.append_nil _⟩

theorem path_first_visit_prefix {Node : Type u} [DecidableEq Node]
    {G : CFG Node} {p : List Node} {u : Node}
    (hp : Path G p) (hu : u ∈ p) :
    ∃ q_init suf,
      Path G (q_init ++ [u]) ∧ u ∉ q_init ∧
      (q_init = [] ∨ Path G q_init) ∧ (q_init ++ [u]) ++ suf = p := by
  induction hp with
  | single =>
    have hEq := List.mem_singleton.mp hu
    subst hEq
    exact ⟨[], [], Path.single, List.not_mem_nil, Or.inl rfl, rfl⟩
  | @snoc p' _ y hp' hlast hedge ih =>
    by_cases hup' : u ∈ p'
    · obtain ⟨q_init, suf, hq, hnot, hinit, hpref⟩ := ih hup'
      exact ⟨q_init, suf ++ [y], hq, hnot, hinit, by rw [← List.append_assoc, hpref]⟩
    · have hEq := List.mem_singleton.mp (match List.mem_append.mp hu with
        | .inl h => absurd h hup'
        | .inr h => h)
      subst hEq
      exact ⟨p', [], Path.snoc hp' hlast hedge, hup', Or.inr hp', List.append_nil _⟩

inductive Walk {Node : Type u} (G : CFG Node) : Node → List Node → Prop where
  | nil (x : Node) : Walk G x []
  | cons {x y : Node} {rest : List Node} : G.Edge x y → Walk G y rest → Walk G x (y :: rest)

theorem path_append_walk {Node : Type u} {G : CFG Node} {q suf : List Node} {x : Node}
    (hq : Path G q) (hlast : q.getLast? = some x) (hw : Walk G x suf) :
    Path G (q ++ suf) := by
  induction hw generalizing q with
  | nil _ => simpa using hq
  | @cons _ y _ hedge _ ih =>
    simpa [List.append_assoc] using ih (Path.snoc hq hlast hedge) (getLast?_snoc q y)

theorem walk_snoc {Node : Type u} {G : CFG Node} {x y z : Node} {suf : List Node}
    (hw : Walk G x suf) (hlast : (x :: suf).getLast? = some y) (hedge : G.Edge y z) :
    Walk G x (suf ++ [z]) := by
  induction hw with
  | nil x =>
    have hEq := Option.some.inj hlast
    subst hEq
    exact Walk.cons hedge (Walk.nil z)
  | @cons _ _ _ h_ab _ ih =>
    simp only [List.cons_append]
    exact Walk.cons h_ab (ih (by simpa using hlast))

theorem path_last_visit_pair {Node : Type u} [DecidableEq Node]
    {G : CFG Node} {p : List Node} {a b : Node}
    (hp : Path G p) (hab : a ∈ p ∨ b ∈ p) :
    ∃ pref w suf,
      Path G pref ∧ pref.getLast? = some w ∧ (w = a ∨ w = b) ∧
      Walk G w suf ∧ a ∉ suf ∧ b ∉ suf ∧ pref ++ suf = p := by
  induction hp with
  | single =>
    refine ⟨[G.entry], G.entry, [], Path.single, rfl, ?_, Walk.nil _,
      List.not_mem_nil, List.not_mem_nil, rfl⟩
    exact match hab with
      | .inl h => .inl (List.mem_singleton.mp h).symm
      | .inr h => .inr (List.mem_singleton.mp h).symm
  | @snoc p' x y hp' hlast hedge ih =>
    by_cases hy : y = a ∨ y = b
    · exact ⟨p' ++ [y], y, [], Path.snoc hp' hlast hedge, getLast?_snoc p' y, hy,
        Walk.nil y, List.not_mem_nil, List.not_mem_nil, List.append_nil _⟩
    · have hya : y ≠ a := fun h => hy (.inl h)
      have hyb : y ≠ b := fun h => hy (.inr h)
      have hab' : a ∈ p' ∨ b ∈ p' := match hab with
        | .inl ha =>
          .inl (match List.mem_append.mp ha with
            | .inl h => h
            | .inr h => absurd (List.mem_singleton.mp h).symm hya)
        | .inr hb =>
          .inr (match List.mem_append.mp hb with
            | .inl h => h
            | .inr h => absurd (List.mem_singleton.mp h).symm hyb)
      obtain ⟨pref, w, suf, hpref, hpref_last, hw_ab, hwalk, ha_nsuf, hb_nsuf, hsplit⟩ := ih hab'
      have hwsuf_last : (w :: suf).getLast? = some x := by
        cases suf with
        | nil =>
          simp only [List.append_nil] at hsplit
          rw [hsplit] at hpref_last
          rw [hpref_last] at hlast
          simpa using hlast
        | cons s ss =>
          have h1 := getLast?_append_cons pref s ss
          rw [hsplit, hlast] at h1
          simpa using h1.symm
      exact ⟨pref, w, suf ++ [y], hpref, hpref_last, hw_ab, walk_snoc hwalk hwsuf_last hedge,
        fun h => match List.mem_append.mp h with
          | .inl h => ha_nsuf h
          | .inr h => hya (List.mem_singleton.mp h).symm,
        fun h => match List.mem_append.mp h with
          | .inl h => hb_nsuf h
          | .inr h => hyb (List.mem_singleton.mp h).symm,
        by rw [← List.append_assoc, hsplit]⟩

/-! ## Section 3: Dominance Relation & Dominance Tree Partial Order -/

def Dom {Node : Type u} (G : CFG Node) (d u : Node) : Prop := ∀ p, Path G p → u ∈ p → d ∈ p

theorem dom_refl {Node : Type u} (G : CFG Node) (u : Node) : Dom G u u := fun _ _ hu => hu

theorem dom_trans {Node : Type u} (G : CFG Node) {a b c : Node}
    (hab : Dom G a b) (hbc : Dom G b c) : Dom G a c := fun p hp hc => hab p hp (hbc p hp hc)

theorem dom_entry {Node : Type u} (G : CFG Node) (u : Node) : Dom G G.entry u :=
  fun _ hp _ => path_entry_mem hp

/-- Dominance antisymmetry on reachable nodes: `(Reachable G, Dom G)` is a partial order. -/
theorem dom_antisym {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b : Node}
    (hreach : Reachable G a) (hab : Dom G a b) (hba : Dom G b a) : a = b := by
  obtain ⟨p, hp, ha⟩ := hreach
  obtain ⟨q_init, _, hq, ha_notin, hinit, _⟩ := path_first_visit_prefix hp ha
  cases List.mem_append.mp (hba _ hq (List.mem_append_right _ List.mem_cons_self)) with
  | inr hba_mem => exact (List.mem_singleton.mp hba_mem).symm
  | inl hb_init =>
    cases hinit with
    | inl hnil =>
      subst hnil
      exact absurd hb_init List.not_mem_nil
    | inr hpath_init => exact absurd (hab q_init hpath_init hb_init) ha_notin

/-- Dominance Tree Theorem: dominators of any reachable node `c` are linearly ordered by `Dom G`. -/
theorem dom_tree_total {Node : Type u} [DecidableEq Node] (G : CFG Node) {a b c : Node}
    (hreach : Reachable G c) (hac : Dom G a c) (hbc : Dom G b c) :
    Dom G a b ∨ Dom G b a := by
  obtain ⟨p, hp, hc⟩ := hreach
  obtain ⟨q, _, hq, hqlast, _⟩ := path_prefix_ending_at hp hc
  obtain ⟨pref, w, suf, _, hpref_last, hw_ab, hwalk, ha_nsuf, hb_nsuf, hsplit⟩ :=
    path_last_visit_pair hq (Or.inl (hac q hq (List.mem_of_getLast? hqlast)))
  have hc_wsuf : c = w ∨ c ∈ suf := by
    cases suf with
    | nil =>
      simp only [List.append_nil] at hsplit
      rw [hsplit] at hpref_last
      rw [hpref_last] at hqlast
      exact Or.inl (Option.some.inj hqlast).symm
    | cons s ss =>
      have h1 := getLast?_append_cons pref s ss
      rw [hsplit, hqlast] at h1
      exact Or.inr (List.mem_of_getLast? h1.symm)
  have splice : ∀ {x y : Node}, w = x → Dom G y c → y ∉ suf → Dom G y x := by
    intro x y hwx hyc hy_nsuf r hr hx_r
    subst hwx
    obtain ⟨r', _, hr', hr'_last, hr_split⟩ := path_prefix_ending_at hr hx_r
    have hc_spliced : c ∈ r' ++ suf := by
      cases hc_wsuf with
      | inl hcw =>
        subst hcw
        exact List.mem_append_left suf (List.mem_of_getLast? hr'_last)
      | inr hcsuf => exact List.mem_append_right r' hcsuf
    cases List.mem_append.mp (hyc (r' ++ suf) (path_append_walk hr' hr'_last hwalk) hc_spliced) with
    | inl hy_r' => exact mem_of_prefix hr_split hy_r'
    | inr hy_suf => exact absurd hy_suf hy_nsuf
  exact match hw_ab with
    | .inl hwa => .inr (splice hwa hbc hb_nsuf)
    | .inr hwb => .inl (splice hwb hac ha_nsuf)

/-! ## Section 4: SSA Program & Def-Before-Use Soundness -/

structure SSAProgram (Node : Type u) (Var : Type v) where
  cfg      : CFG Node
  defBlock : Var → Node
  Uses     : Node → Var → Prop
  ssaDom   : ∀ v u, Uses u v → Dom cfg (defBlock v) u

def AlreadyExecuted {Node : Type u} (G : CFG Node) (p : List Node) (d u : Node) : Prop :=
  ∃ q suf, Path G q ∧ q.getLast? = some u ∧ q ++ suf = p ∧ d ∈ q

/-- SSA Def-Before-Use Soundness: on every path reaching a use of `v`, `defBlock v` has already
executed. -/
theorem ssa_def_before_use {Node : Type u} {Var : Type v}
    (P : SSAProgram Node Var) {v : Var} {u : Node} {p : List Node}
    (huse : P.Uses u v) (hp : Path P.cfg p) (hu : u ∈ p) :
    P.defBlock v ∈ p ∧ AlreadyExecuted P.cfg p (P.defBlock v) u := by
  obtain ⟨q, suf, hq, hqlast, hpref⟩ := path_prefix_ending_at hp hu
  have hdef_q : P.defBlock v ∈ q := P.ssaDom v u huse q hq (List.mem_of_getLast? hqlast)
  exact ⟨mem_of_prefix hpref hdef_q, ⟨q, suf, hq, hqlast, hpref, hdef_q⟩⟩

/-- Strict Def-Before-Use Soundness: when `defBlock v ≠ u`, `defBlock v` executes strictly before
first arrival at `u`. -/
theorem ssa_strict_def_before_use {Node : Type u} [DecidableEq Node] {Var : Type v}
    (P : SSAProgram Node Var) {v : Var} {u : Node} {p : List Node}
    (huse : P.Uses u v) (hne : P.defBlock v ≠ u) (hp : Path P.cfg p) (hu : u ∈ p) :
    ∃ q_init suf,
      Path P.cfg (q_init ++ [u]) ∧ u ∉ q_init ∧
      (q_init ++ [u]) ++ suf = p ∧ P.defBlock v ∈ q_init := by
  obtain ⟨q_init, suf, hq, hu_notin, _, hpref⟩ := path_first_visit_prefix hp hu
  cases List.mem_append.mp
    (P.ssaDom v u huse _ hq (List.mem_append_right _ List.mem_cons_self)) with
  | inl hdef_init => exact ⟨q_init, suf, hq, hu_notin, hpref, hdef_init⟩
  | inr hdef_u => exact absurd (List.mem_singleton.mp hdef_u) hne

/-! ## Section 5: Liveness, Interference Graph & Graph-Coloring Register Allocation -/

structure InterferenceGraph (Node : Type u) (Var : Type v) where
  Interfere      : Var → Var → Prop
  interfere_sym  : ∀ u v, Interfere u v → Interfere v u
  LiveAt         : Node → Var → Prop
  live_interfere : ∀ n u v, u ≠ v → LiveAt n u → LiveAt n v → Interfere u v

def ValidColoring {Var : Type v} {Reg : Type w}
    (Interfere : Var → Var → Prop) (color : Var → Reg) : Prop :=
  ∀ u v, Interfere u v → color u ≠ color v

/-- Register Allocation No-Clobber Soundness. -/
theorem register_coloring_no_clobber {Node : Type u} {Var : Type v} {Reg : Type w}
    (IG : InterferenceGraph Node Var) (color : Var → Reg)
    (hvalid : ValidColoring IG.Interfere color)
    {n : Node} {u v : Var}
    (_hlu : IG.LiveAt n u) (_hlv : IG.LiveAt n v) (hinterf : IG.Interfere u v) :
    color u ≠ color v := hvalid u v hinterf

def writeReg {Reg : Type w} [DecidableEq Reg] {Val : Type u}
    (rf : Reg → Val) (r : Reg) (val : Val) : Reg → Val :=
  fun r' => if r' = r then val else rf r'

/-- Zero-Clobber Store Preservation: writing `u`'s register leaves any interfering live `v`'s
register untouched. -/
theorem register_write_preserves_live_var {Node : Type u} {Var : Type v}
    {Reg : Type w} [DecidableEq Reg] {Val : Type u}
    (IG : InterferenceGraph Node Var) (color : Var → Reg)
    (hvalid : ValidColoring IG.Interfere color)
    (rf : Reg → Val) (val : Val)
    {n : Node} {u v : Var}
    (hlu : IG.LiveAt n u) (hlv : IG.LiveAt n v) (hinterf : IG.Interfere u v) :
    writeReg rf (color u) val (color v) = rf (color v) := by
  have hne := register_coloring_no_clobber IG color hvalid hlu hlv hinterf
  simp only [writeReg, hne.symm, ↓reduceIte]

theorem interfere_irrefl_of_valid_coloring {Var : Type v} {Reg : Type w}
    {Interfere : Var → Var → Prop} {color : Var → Reg}
    (hvalid : ValidColoring Interfere color) (v : Var) : ¬ Interfere v v :=
  fun h => hvalid v v h rfl

/-- Move Coalescing Soundness: reassigning `u ↦ color v` preserves `ValidColoring` when
conflict-free. -/
theorem coalesce_preserves_valid_coloring {Var : Type v} [DecidableEq Var] {Reg : Type w}
    {Interfere : Var → Var → Prop}
    (hsym : ∀ x y, Interfere x y → Interfere y x)
    (color : Var → Reg) (hvalid : ValidColoring Interfere color)
    (u v : Var) (hno_conflict : ∀ w, Interfere u w → color w ≠ color v) :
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

/-- Chaitin-Briggs Kempe Simplification Extension Soundness. -/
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
  obtain ⟨c, _, hc_notin⟩ := length_lt_of_not_nodup_or_sub (List.finRange k) (neighbors.map color)
    (List.nodup_finRange k) (by simp only [List.length_map, List.length_finRange]; exact hdeg)
  refine ⟨c, fun x y hxy => ?_⟩
  by_cases hxv : x = v
  · subst hxv
    by_cases hyx : y = x
    · subst hyx
      exact absurd hxy (hirrefl y)
    · simp only [↓reduceIte, hyx]
      exact fun hEq => hc_notin (List.mem_map.mpr ⟨y, hcov y hxy, hEq.symm⟩)
  · by_cases hyv : y = v
    · subst hyv
      simp only [hxv, ↓reduceIte]
      exact fun hEq => hc_notin (List.mem_map.mpr ⟨x, hcov x (hsym x y hxy), hEq⟩)
    · simp only [hxv, hyv, ↓reduceIte]
      exact hvalid_rest x y hxv hyv hxy

end Gift45
