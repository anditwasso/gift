-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-!
# Gift 04: Algebraic Effect Row Algebra, Scoped Handler Containment,
# Capability Attenuation, and One-Shot Continuation Linearity

Formalization of Pure Unified Gift's effect system (Docs 92, 93, 32) in pure Lean 4.36.0 core
(zero Mathlib, zero `sorry`, zero custom `axiom`, zero `admit`).

Contents:
1. Effect labels (`Eff`), effect rows (`EffRow`), semantic membership (`MemEff`),
   subtyping (`RowSub`), equivalence (`RowEquiv`), and operations (`rowEmpty`, `rowUnion`, `rowDiff`).
2. Semilattice laws for effect rows (`rowSub_refl`, `rowSub_trans`,
   `rowUnion_comm_equiv`, `rowUnion_assoc_equiv`, `rowUnion_idem_equiv`).
3. Capability lattice (`Cap`) with attenuation partial order (`Attenuates`),
   anti-symmetry, non-escalation (`capability_no_escalation`), and effect-row monotonicity.
4. Freer-style effectful computation tree (`Comp`), effect containment (`UsesOnly`),
   monadic bind preservation, pure-computation isolation (`pure_comp_never_performs`),
   and scoped handler discharge (`handleEff`, `handle_discharges_effect`).
5. Explicit handler body AST (`HandlerBody`), path resume counting (`PathResumes`),
   static one-shot linearity (`OneShot`), linear invocation soundness (`oneshot_linear_use`),
   multi-shot rejection, and end-to-end handler soundness composition.
-/

namespace Gift.EffectRowHandlerSoundness

/-! ## 1. Effect Labels and Effect Row Algebra -/

/-- Built-in and user-defined algebraic effect labels in Gift. -/
inductive Eff : Type where
  | io
  | dbRead
  | dbTx
  | net
  | clock
  | rand
  | custom (id : Nat)
  deriving DecidableEq, Repr, BEq

/-- An effect row is represented as a list of effect labels, interpreted up to set semantics. -/
abbrev EffRow := List Eff

/-- Semantic membership of an effect label in an effect row. -/
def MemEff (e : Eff) (R : EffRow) : Prop :=
  e ∈ R

/-- Semantic subset (sub-row) relation on effect rows. -/
def RowSub (R₁ R₂ : EffRow) : Prop :=
  ∀ e, MemEff e R₁ → MemEff e R₂

/-- Semantic equivalence of effect rows (mutual sub-row inclusion). -/
def RowEquiv (R₁ R₂ : EffRow) : Prop :=
  RowSub R₁ R₂ ∧ RowSub R₂ R₁

/-- The empty (pure) effect row. -/
def rowEmpty : EffRow := []

/-- Semantic union of two effect rows. -/
def rowUnion (R₁ R₂ : EffRow) : EffRow :=
  R₁ ++ R₂

/-- Semantic removal of a handled effect `e` from an effect row `R`. -/
def rowDiff (R : EffRow) (e : Eff) : EffRow :=
  R.filter (fun x => decide (x ≠ e))

/-! ### Basic Membership Lemmas -/

theorem memEff_rowEmpty_iff (e : Eff) : MemEff e rowEmpty ↔ False := by
  simp [MemEff, rowEmpty]

theorem memEff_rowUnion_iff (e : Eff) (R₁ R₂ : EffRow) :
    MemEff e (rowUnion R₁ R₂) ↔ MemEff e R₁ ∨ MemEff e R₂ := by
  simp [MemEff, rowUnion]

theorem memEff_rowDiff_iff (x e : Eff) (R : EffRow) :
    MemEff x (rowDiff R e) ↔ MemEff x R ∧ x ≠ e := by
  simp [MemEff, rowDiff]

theorem not_memEff_rowDiff_self (R : EffRow) (e : Eff) :
    ¬ MemEff e (rowDiff R e) := by
  intro h
  have h' := (memEff_rowDiff_iff e e R).mp h
  exact h'.2 rfl

/-! ### Effect Row Algebraic Laws -/

theorem rowSub_refl (R : EffRow) : RowSub R R :=
  fun _ h => h

theorem rowSub_trans {R₁ R₂ R₃ : EffRow}
    (h₁₂ : RowSub R₁ R₂) (h₂₃ : RowSub R₂ R₃) : RowSub R₁ R₃ :=
  fun e he => h₂₃ e (h₁₂ e he)

theorem rowEmpty_sub (R : EffRow) : RowSub rowEmpty R := by
  intro e h
  exact False.elim ((memEff_rowEmpty_iff e).mp h)

theorem rowSub_union_left (R₁ R₂ : EffRow) : RowSub R₁ (rowUnion R₁ R₂) := by
  intro e h
  exact (memEff_rowUnion_iff e R₁ R₂).mpr (Or.inl h)

theorem rowSub_union_right (R₁ R₂ : EffRow) : RowSub R₂ (rowUnion R₁ R₂) := by
  intro e h
  exact (memEff_rowUnion_iff e R₁ R₂).mpr (Or.inr h)

theorem rowUnion_sub {R₁ R₂ R₃ : EffRow}
    (h₁ : RowSub R₁ R₃) (h₂ : RowSub R₂ R₃) : RowSub (rowUnion R₁ R₂) R₃ := by
  intro e h
  cases (memEff_rowUnion_iff e R₁ R₂).mp h with
  | inl h1 => exact h₁ e h1
  | inr h2 => exact h₂ e h2

theorem rowDiff_sub (R : EffRow) (e : Eff) : RowSub (rowDiff R e) R := by
  intro x hx
  exact ((memEff_rowDiff_iff x e R).mp hx).1

theorem rowEquiv_refl (R : EffRow) : RowEquiv R R :=
  ⟨rowSub_refl R, rowSub_refl R⟩

theorem rowEquiv_symm {R₁ R₂ : EffRow} (h : RowEquiv R₁ R₂) : RowEquiv R₂ R₁ :=
  ⟨h.2, h.1⟩

theorem rowEquiv_trans {R₁ R₂ R₃ : EffRow}
    (h₁₂ : RowEquiv R₁ R₂) (h₂₃ : RowEquiv R₂ R₃) : RowEquiv R₁ R₃ :=
  ⟨rowSub_trans h₁₂.1 h₂₃.1, rowSub_trans h₂₃.2 h₁₂.2⟩

theorem rowUnion_comm_equiv (R₁ R₂ : EffRow) :
    RowEquiv (rowUnion R₁ R₂) (rowUnion R₂ R₁) := by
  constructor
  · exact rowUnion_sub (rowSub_union_right R₂ R₁) (rowSub_union_left R₂ R₁)
  · exact rowUnion_sub (rowSub_union_right R₁ R₂) (rowSub_union_left R₁ R₂)

theorem rowUnion_assoc_equiv (R₁ R₂ R₃ : EffRow) :
    RowEquiv (rowUnion (rowUnion R₁ R₂) R₃) (rowUnion R₁ (rowUnion R₂ R₃)) := by
  constructor
  · intro e h
    rcases (memEff_rowUnion_iff e (rowUnion R₁ R₂) R₃).mp h with h12 | h3
    · rcases (memEff_rowUnion_iff e R₁ R₂).mp h12 with h1 | h2
      · exact (memEff_rowUnion_iff e R₁ (rowUnion R₂ R₃)).mpr (Or.inl h1)
      · exact (memEff_rowUnion_iff e R₁ (rowUnion R₂ R₃)).mpr
          (Or.inr ((memEff_rowUnion_iff e R₂ R₃).mpr (Or.inl h2)))
    · exact (memEff_rowUnion_iff e R₁ (rowUnion R₂ R₃)).mpr
        (Or.inr ((memEff_rowUnion_iff e R₂ R₃).mpr (Or.inr h3)))
  · intro e h
    rcases (memEff_rowUnion_iff e R₁ (rowUnion R₂ R₃)).mp h with h1 | h23
    · exact (memEff_rowUnion_iff e (rowUnion R₁ R₂) R₃).mpr
        (Or.inl ((memEff_rowUnion_iff e R₁ R₂).mpr (Or.inl h1)))
    · rcases (memEff_rowUnion_iff e R₂ R₃).mp h23 with h2 | h3
      · exact (memEff_rowUnion_iff e (rowUnion R₁ R₂) R₃).mpr
          (Or.inl ((memEff_rowUnion_iff e R₁ R₂).mpr (Or.inr h2)))
      · exact (memEff_rowUnion_iff e (rowUnion R₁ R₂) R₃).mpr (Or.inr h3)

theorem rowUnion_idem_equiv (R : EffRow) :
    RowEquiv (rowUnion R R) R := by
  constructor
  · exact rowUnion_sub (rowSub_refl R) (rowSub_refl R)
  · exact rowSub_union_left R R

theorem rowUnion_empty_left_equiv (R : EffRow) :
    RowEquiv (rowUnion rowEmpty R) R := by
  constructor
  · exact rowUnion_sub (rowEmpty_sub R) (rowSub_refl R)
  · exact rowSub_union_right rowEmpty R

theorem rowUnion_empty_right_equiv (R : EffRow) :
    RowEquiv (rowUnion R rowEmpty) R := by
  constructor
  · exact rowUnion_sub (rowSub_refl R) (rowEmpty_sub R)
  · exact rowSub_union_left R rowEmpty


/-! ## 2. Capability Lattice and Non-Escalating Attenuation (`Db.Tx <: Db`) -/

/-- Gift capability tokens forming a strict capability attenuation lattice. -/
inductive Cap : Type where
  | none          -- bottom: zero authority (pure)
  | dbRead        -- read-only database capability (`Db`)
  | dbTx          -- transactional read/write database capability (`Db.Tx`)
  | allowlistNet  -- allowlist-scoped network capability
  | fullNet       -- unrestricted network capability
  | clockRead     -- clock observation capability
  | randDet       -- deterministic/seeded PRNG capability (DST-safe)
  | randSys       -- system CSPRNG capability
  | ioRead        -- read-only IO capability
  | ioFull        -- full read/write IO capability
  | root          -- top: host root authority (only at entry point)
  deriving DecidableEq, Repr, BEq

/-- Single-step strict capability attenuation edges (`c₁` strictly attenuates to `c₂`). -/
inductive AttenStep : Cap → Cap → Prop where
  | dbTx_to_dbRead : AttenStep .dbTx .dbRead
  | dbRead_to_none : AttenStep .dbRead .none
  | fullNet_to_allowlist : AttenStep .fullNet .allowlistNet
  | allowlist_to_none : AttenStep .allowlistNet .none
  | clock_to_none : AttenStep .clockRead .none
  | randSys_to_randDet : AttenStep .randSys .randDet
  | randDet_to_none : AttenStep .randDet .none
  | ioFull_to_ioRead : AttenStep .ioFull .ioRead
  | ioRead_to_none : AttenStep .ioRead .none
  | root_to_dbTx : AttenStep .root .dbTx
  | root_to_fullNet : AttenStep .root .fullNet
  | root_to_clock : AttenStep .root .clockRead
  | root_to_randSys : AttenStep .root .randSys
  | root_to_ioFull : AttenStep .root .ioFull

/-- Reflexive-transitive capability attenuation relation: `Attenuates c₁ c₂` means
    holding authority `c₁` allows safely passing a weakened capability `c₂` (`c₁ <: c₂`). -/
inductive Attenuates : Cap → Cap → Prop where
  | refl (c : Cap) : Attenuates c c
  | step {c₁ c₂ c₃ : Cap} : AttenStep c₁ c₂ → Attenuates c₂ c₃ → Attenuates c₁ c₃

/-- Strict privilege rank used to prove anti-symmetry (no escalation cycles). -/
def capRank : Cap → Nat
  | .none => 0
  | .dbRead => 1
  | .allowlistNet => 1
  | .clockRead => 1
  | .randDet => 1
  | .ioRead => 1
  | .dbTx => 2
  | .fullNet => 2
  | .randSys => 2
  | .ioFull => 2
  | .root => 3

theorem attenStep_rank_lt {c₁ c₂ : Cap} (h : AttenStep c₁ c₂) :
    capRank c₂ < capRank c₁ := by
  cases h <;> decide

theorem attenuates_rank_le {c₁ c₂ : Cap} (h : Attenuates c₁ c₂) :
    capRank c₂ ≤ capRank c₁ := by
  induction h with
  | refl _ => exact Nat.le_refl _
  | step hs _ ih =>
    have hlt := attenStep_rank_lt hs
    exact Nat.le_trans ih (Nat.le_of_lt hlt)

theorem attenuates_rank_lt_of_ne {c₁ c₂ : Cap}
    (h : Attenuates c₁ c₂) (hne : c₁ ≠ c₂) :
    capRank c₂ < capRank c₁ := by
  cases h with
  | refl _ => exact False.elim (hne rfl)
  | step hs hrest =>
    have hlt := attenStep_rank_lt hs
    have hle := attenuates_rank_le hrest
    exact Nat.lt_of_le_of_lt hle hlt

theorem attenuates_refl (c : Cap) : Attenuates c c :=
  Attenuates.refl c

theorem attenuates_trans {c₁ c₂ c₃ : Cap}
    (h₁₂ : Attenuates c₁ c₂) (h₂₃ : Attenuates c₂ c₃) :
    Attenuates c₁ c₃ := by
  induction h₁₂ with
  | refl _ => exact h₂₃
  | step hs _ ih => exact Attenuates.step hs (ih h₂₃)

theorem attenuates_antisymm {c₁ c₂ : Cap}
    (h₁₂ : Attenuates c₁ c₂) (h₂₁ : Attenuates c₂ c₁) :
    c₁ = c₂ := by
  by_cases hne : c₁ = c₂
  · exact hne
  · have hlt₁ := attenuates_rank_lt_of_ne h₁₂ hne
    have hle₂ := attenuates_rank_le h₂₁
    exact False.elim (Nat.not_lt.mpr hle₂ hlt₁)

theorem dbTx_attenuates_dbRead : Attenuates .dbTx .dbRead :=
  Attenuates.step AttenStep.dbTx_to_dbRead (Attenuates.refl .dbRead)

theorem fullNet_attenuates_allowlistNet : Attenuates .fullNet .allowlistNet :=
  Attenuates.step AttenStep.fullNet_to_allowlist (Attenuates.refl .allowlistNet)

theorem not_attenuates_dbRead_dbTx : ¬ Attenuates .dbRead .dbTx := by
  intro h
  have hle := attenuates_rank_le h
  simp [capRank] at hle

theorem not_attenuates_allowlistNet_fullNet : ¬ Attenuates .allowlistNet .fullNet := by
  intro h
  have hle := attenuates_rank_le h
  simp [capRank] at hle

theorem not_attenuates_none_dbRead : ¬ Attenuates .none .dbRead := by
  intro h
  have hle := attenuates_rank_le h
  simp [capRank] at hle

/-- Master capability non-escalation theorem: `Attenuates` is a partial order
    (reflexive, transitive, anti-symmetric), `dbTx` attenuates to `dbRead`,
    `fullNet` attenuates to `allowlistNet`, and escalation (`dbRead → dbTx`,
    `allowlistNet → fullNet`) is strictly impossible. -/
theorem capability_no_escalation :
    (∀ c, Attenuates c c) ∧
    (∀ c₁ c₂ c₃, Attenuates c₁ c₂ → Attenuates c₂ c₃ → Attenuates c₁ c₃) ∧
    (∀ c₁ c₂, Attenuates c₁ c₂ → Attenuates c₂ c₁ → c₁ = c₂) ∧
    Attenuates .dbTx .dbRead ∧
    Attenuates .fullNet .allowlistNet ∧
    ¬ Attenuates .dbRead .dbTx ∧
    ¬ Attenuates .allowlistNet .fullNet :=
  ⟨attenuates_refl,
   fun _ _ _ h₁ h₂ => attenuates_trans h₁ h₂,
   fun _ _ h₁ h₂ => attenuates_antisymm h₁ h₂,
   dbTx_attenuates_dbRead,
   fullNet_attenuates_allowlistNet,
   not_attenuates_dbRead_dbTx,
   not_attenuates_allowlistNet_fullNet⟩

/-- Effects granted by each capability token. -/
def capEffs : Cap → EffRow
  | .none => []
  | .dbRead => [.dbRead]
  | .dbTx => [.dbTx, .dbRead]
  | .allowlistNet => [.net]
  | .fullNet => [.net]
  | .clockRead => [.clock]
  | .randDet => [.rand]
  | .randSys => [.rand]
  | .ioRead => [.io]
  | .ioFull => [.io]
  | .root => [.io, .dbRead, .dbTx, .net, .clock, .rand]

theorem attenStep_preserves_effs {c₁ c₂ : Cap} (h : AttenStep c₁ c₂) :
    RowSub (capEffs c₂) (capEffs c₁) := by
  cases h <;> intro e he <;> simp [MemEff, capEffs] at he ⊢
  · exact Or.inr he
  · exact he
  · exact he
  · exact he
  · rcases he with rfl | rfl <;> simp
  · simp [he]
  · simp [he]
  · simp [he]
  · simp [he]

/-- Capability attenuation is sound with respect to effect rows:
    if `c₁` attenuates to `c₂`, every effect permitted by `c₂` is permitted by `c₁`. -/
theorem attenuation_sound_effRow {c₁ c₂ : Cap} (h : Attenuates c₁ c₂) :
    RowSub (capEffs c₂) (capEffs c₁) := by
  induction h with
  | refl c => exact rowSub_refl (capEffs c)
  | step hs _ ih => exact rowSub_trans ih (attenStep_preserves_effs hs)


/-! ## 3. Effectful Computations, Effect Containment, and Scoped Handlers -/

/-- Runtime values exchanged across algebraic effect operations. -/
inductive Val : Type where
  | unit
  | nat (n : Nat)
  | bool (b : Bool)
  deriving DecidableEq, Repr

/-- Freer/Free-monad style effectful computation tree. -/
inductive Comp (α : Type) : Type where
  | pure (a : α) : Comp α
  | op (e : Eff) (k : Val → Comp α) : Comp α

/-- Monadic bind for sequencing effectful computations. -/
def Comp.bind {α β : Type} : Comp α → (α → Comp β) → Comp β
  | .pure a, f => f a
  | .op e k, f => .op e (fun v => Comp.bind (k v) f)

/-- `UsesOnly c R` certifies that every effect performed anywhere in `c`
    belongs to the effect row `R`. -/
inductive UsesOnly {α : Type} : Comp α → EffRow → Prop where
  | pure (a : α) (R : EffRow) : UsesOnly (.pure a) R
  | op {e : Eff} {k : Val → Comp α} {R : EffRow} :
      MemEff e R →
      (∀ v, UsesOnly (k v) R) →
      UsesOnly (.op e k) R

/-- Effect-row weakening (sub-effecting): if `R₁ ⊆ R₂` and `UsesOnly c R₁`,
    then `UsesOnly c R₂`. -/
theorem usesOnly_mono {α : Type} {c : Comp α} {R₁ R₂ : EffRow}
    (hsub : RowSub R₁ R₂) (hc : UsesOnly c R₁) :
    UsesOnly c R₂ := by
  induction hc with
  | pure a _ => exact UsesOnly.pure a R₂
  | op hmem _ ih => exact UsesOnly.op (hsub _ hmem) (fun v => ih v hsub)

/-- Effect containment is preserved by monadic sequencing (`Comp.bind`). -/
theorem usesOnly_bind {α β : Type} {c : Comp α} {f : α → Comp β} {R : EffRow}
    (hc : UsesOnly c R) (hf : ∀ a, UsesOnly (f a) R) :
    UsesOnly (Comp.bind c f) R := by
  induction hc with
  | pure a _ => exact hf a
  | op hmem _ ih => exact UsesOnly.op hmem (fun v => ih v hf)

/-- Pure isolation theorem: a computation certified to use only the empty effect row `[]`
    is strictly a `Comp.pure a` value and can never perform any IO, DB, Net, or other effect. -/
theorem pure_comp_never_performs {α : Type} {c : Comp α}
    (hc : UsesOnly c rowEmpty) :
    ∃ a : α, c = Comp.pure a := by
  cases hc with
  | pure a _ => exact ⟨a, rfl⟩
  | op hmem _ => exact False.elim ((memEff_rowEmpty_iff _).mp hmem)

/-- Deep scoped algebraic effect handler: intercepts every occurrence of `e` in `c`,
    passing the already-handled continuation to `h`, while forwarding all other effects. -/
def handleEff {α : Type} (e : Eff) (h : (Val → Comp α) → Comp α) : Comp α → Comp α
  | .pure a => .pure a
  | .op e' k =>
      if e' = e then
        h (fun v => handleEff e h (k v))
      else
        .op e' (fun v => handleEff e h (k v))

/-- A handler `h` uses only effects in `R_h` if, given any continuation `k`
    whose effects lie in `R_k`, the handled computation `h k` uses only effects
    in `rowUnion R_k R_h`. -/
def HandlerUsesOnly {α : Type} (h : (Val → Comp α) → Comp α) (R_h : EffRow) : Prop :=
  ∀ (R_k : EffRow) (k : Val → Comp α),
    (∀ v, UsesOnly (k v) R_k) →
    UsesOnly (h k) (rowUnion R_k R_h)

private theorem handleEff_usesOnly {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α} {R R_h : EffRow}
    (hc : UsesOnly c R)
    (hh : HandlerUsesOnly h R_h) :
    UsesOnly (handleEff e h c) (rowUnion (rowDiff R e) R_h) := by
  induction hc with
  | @pure a R' =>
    simp only [handleEff]
    exact UsesOnly.pure a (rowUnion (rowDiff R' e) R_h)
  | @op e' k R' hmem _ ih =>
    simp only [handleEff]
    by_cases heq : e' = e
    · simp only [heq, ↓reduceIte]
      have hres := hh (rowUnion (rowDiff R' e) R_h) (fun v => handleEff e h (k v)) ih
      have hsub : RowSub (rowUnion (rowUnion (rowDiff R' e) R_h) R_h)
                         (rowUnion (rowDiff R' e) R_h) :=
        rowUnion_sub (rowSub_refl _) (rowSub_union_right (rowDiff R' e) R_h)
      exact usesOnly_mono hsub hres
    · simp only [heq, ↓reduceIte]
      have hmemDiff : MemEff e' (rowDiff R' e) :=
        (memEff_rowDiff_iff e' e R').mpr ⟨hmem, heq⟩
      have hmemUnion : MemEff e' (rowUnion (rowDiff R' e) R_h) :=
        rowSub_union_left (rowDiff R' e) R_h e' hmemDiff
      exact UsesOnly.op hmemUnion ih

/-- Core scoped handler discharge theorem:
    If `c` uses only effects in `R`, and handler `h` uses only effects in `R_h`
    with `e ∉ R_h`, then `handleEff e h c` uses only effects in `(rowDiff R e) ∪ R_h`,
    and the handled effect `e` is completely eliminated from the resulting row. -/
theorem handle_discharges_effect {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α} {R R_h : EffRow}
    (hc : UsesOnly c R)
    (hh : HandlerUsesOnly h R_h)
    (hne : ¬ MemEff e R_h) :
    UsesOnly (handleEff e h c) (rowUnion (rowDiff R e) R_h) ∧
    ¬ MemEff e (rowUnion (rowDiff R e) R_h) := by
  refine ⟨handleEff_usesOnly hc hh, ?_⟩
  intro hmem
  rcases (memEff_rowUnion_iff e (rowDiff R e) R_h).mp hmem with hdiff | hrh
  · exact not_memEff_rowDiff_self R e hdiff
  · exact hne hrh

/-- Corollary: handling the sole effect `[e]` with a pure handler (`R_h = []`)
    yields a strictly pure computation `Comp.pure a`. -/
theorem handle_sole_effect_pure {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α}
    (hc : UsesOnly c [e])
    (hh : HandlerUsesOnly h rowEmpty) :
    ∃ a : α, handleEff e h c = Comp.pure a := by
  have hne : ¬ MemEff e rowEmpty := by
    simp [MemEff, rowEmpty]
  have hdis := (handle_discharges_effect hc hh hne).1
  have hsub : RowSub (rowUnion (rowDiff [e] e) rowEmpty) rowEmpty := by
    intro x hx
    rcases (memEff_rowUnion_iff x (rowDiff [e] e) rowEmpty).mp hx with hdiff | hemp
    · rcases (memEff_rowDiff_iff x e [e]).mp hdiff with ⟨hx1, hxne⟩
      have hxe : x = e := by simpa [MemEff] using hx1
      exact False.elim (hxne hxe)
    · exact hemp
  exact pure_comp_never_performs (usesOnly_mono hsub hdis)


/-! ## 4. One-Shot Continuation Linearity (Doc 32 & Doc 92) -/

/-- Explicit structured handler body AST where `resume v` invokes the captured
    continuation `k v`, `perform e next` performs an ambient handler effect,
    and `seq first second` sequences two sub-bodies on the same execution path. -/
inductive HandlerBody (α : Type) : Type where
  | ret (a : α) : HandlerBody α
  | resume (v : Val) : HandlerBody α
  | perform (e : Eff) (next : Val → HandlerBody α) : HandlerBody α
  | seq (first : HandlerBody α) (second : α → HandlerBody α) : HandlerBody α

/-- Semantic interpretation of a `HandlerBody` into a continuation transformer. -/
def evalHandlerBody {α : Type} : HandlerBody α → (Val → Comp α) → Comp α
  | .ret a, _ => .pure a
  | .resume v, k => k v
  | .perform e next, k => .op e (fun w => evalHandlerBody (next w) k)
  | .seq b₁ b₂, k => Comp.bind (evalHandlerBody b₁ k) (fun a => evalHandlerBody (b₂ a) k)

/-- Effect containment predicate for structured handler bodies. -/
inductive BodyUsesOnly {α : Type} : HandlerBody α → EffRow → Prop where
  | ret (a : α) (R : EffRow) : BodyUsesOnly (.ret a) R
  | resume (v : Val) (R : EffRow) : BodyUsesOnly (.resume v) R
  | perform {e : Eff} {next : Val → HandlerBody α} {R : EffRow} :
      MemEff e R →
      (∀ w, BodyUsesOnly (next w) R) →
      BodyUsesOnly (.perform e next) R
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} {R : EffRow} :
      BodyUsesOnly b₁ R →
      (∀ a, BodyUsesOnly (b₂ a) R) →
      BodyUsesOnly (.seq b₁ b₂) R

/-- Any `HandlerBody` satisfying `BodyUsesOnly b R_h` compiles to a sound
    `HandlerUsesOnly (evalHandlerBody b) R_h`. -/
theorem evalHandlerBody_usesOnly {α : Type} {b : HandlerBody α} {R_h : EffRow}
    (hb : BodyUsesOnly b R_h) :
    HandlerUsesOnly (evalHandlerBody b) R_h := by
  intro R_k k hk
  induction hb with
  | @ret a R' =>
    exact UsesOnly.pure a (rowUnion R_k R')
  | @resume v R' =>
    exact usesOnly_mono (rowSub_union_left R_k R') (hk v)
  | @perform e next R' hmem _ ih =>
    exact UsesOnly.op (rowSub_union_right R_k R' e hmem) ih
  | seq _ _ ih₁ ih₂ =>
    exact usesOnly_bind ih₁ ih₂

/-- `PathResumes b n` holds iff there is an execution path through handler body `b`
    that invokes the captured continuation `k` exactly `n` times. -/
inductive PathResumes {α : Type} : HandlerBody α → Nat → Prop where
  | ret (a : α) : PathResumes (.ret a) 0
  | resume (v : Val) : PathResumes (.resume v) 1
  | perform {e : Eff} {next : Val → HandlerBody α} (w : Val) {n : Nat} :
      PathResumes (next w) n → PathResumes (.perform e next) n
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} (a : α) {n₁ n₂ : Nat} :
      PathResumes b₁ n₁ → PathResumes (b₂ a) n₂ → PathResumes (.seq b₁ b₂) (n₁ + n₂)

/-- `NoResume b` statically certifies that `b` never invokes the captured continuation. -/
inductive NoResume {α : Type} : HandlerBody α → Prop where
  | ret (a : α) : NoResume (.ret a)
  | perform {e : Eff} {next : Val → HandlerBody α} :
      (∀ w, NoResume (next w)) → NoResume (.perform e next)
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} :
      NoResume b₁ → (∀ a, NoResume (b₂ a)) → NoResume (.seq b₁ b₂)

/-- `OneShot b` is Gift's static affine/linear one-shot continuation discipline:
    along every branch, the continuation is invoked at most once (0 times on abort,
    1 time on linear resume; never twice in sequence). -/
inductive OneShot {α : Type} : HandlerBody α → Prop where
  | ret (a : α) : OneShot (.ret a)
  | resume (v : Val) : OneShot (.resume v)
  | perform {e : Eff} {next : Val → HandlerBody α} :
      (∀ w, OneShot (next w)) → OneShot (.perform e next)
  | seqLeft {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} :
      OneShot b₁ → (∀ a, NoResume (b₂ a)) → OneShot (.seq b₁ b₂)
  | seqRight {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} :
      NoResume b₁ → (∀ a, OneShot (b₂ a)) → OneShot (.seq b₁ b₂)

theorem noResume_zero_uses {α : Type} {b : HandlerBody α} {n : Nat}
    (hnr : NoResume b) (hp : PathResumes b n) : n = 0 := by
  induction hp with
  | ret _ => rfl
  | resume _ => cases hnr
  | perform w _ ih =>
    cases hnr with
    | perform hnext => exact ih (hnext w)
  | seq a _ _ ih₁ ih₂ =>
    cases hnr with
    | seq h₁ h₂ =>
      have hn1 := ih₁ h₁
      have hn2 := ih₂ (h₂ a)
      omega

/-- One-shot linearity soundness theorem: every `OneShot` handler body invokes
    its captured continuation at most once (`n ≤ 1`) along every execution path. -/
theorem oneshot_linear_use {α : Type} {b : HandlerBody α} {n : Nat}
    (hos : OneShot b) (hp : PathResumes b n) : n ≤ 1 := by
  induction hp with
  | ret _ => exact Nat.zero_le 1
  | resume _ => exact Nat.le_refl 1
  | perform w _ ih =>
    cases hos with
    | perform hnext => exact ih (hnext w)
  | seq a hp₁ hp₂ ih₁ ih₂ =>
    cases hos with
    | seqLeft h₁ h₂ =>
      have hn1 := ih₁ h₁
      have hn2 := noResume_zero_uses (h₂ a) hp₂
      omega
    | seqRight h₁ h₂ =>
      have hn1 := noResume_zero_uses h₁ hp₁
      have hn2 := ih₂ (h₂ a)
      omega

/-- Sanity check: a multi-shot handler body that resumes twice on the same path
    is statically rejected by `OneShot`. -/
theorem multishot_rejected :
    ¬ OneShot (HandlerBody.seq (HandlerBody.resume .unit) (fun (_ : Unit) => HandlerBody.resume .unit)) := by
  intro hos
  have hp : PathResumes
      (HandlerBody.seq (HandlerBody.resume .unit) (fun (_ : Unit) => HandlerBody.resume .unit))
      (1 + 1) :=
    PathResumes.seq () (PathResumes.resume .unit) (PathResumes.resume .unit)
  have hle := oneshot_linear_use hos hp
  omega

/-- End-to-end combined soundness for a one-shot structured handler:
    discharges effect `e` from `c`, eliminates `e` from the residual row,
    and guarantees at-most-once continuation invocation along every path. -/
theorem oneshot_handler_full_soundness {α : Type} {c : Comp α} {e : Eff}
    {b : HandlerBody α} {R R_h : EffRow}
    (hc : UsesOnly c R)
    (hb : BodyUsesOnly b R_h)
    (hos : OneShot b)
    (hne : ¬ MemEff e R_h) :
    UsesOnly (handleEff e (evalHandlerBody b) c) (rowUnion (rowDiff R e) R_h) ∧
    ¬ MemEff e (rowUnion (rowDiff R e) R_h) ∧
    (∀ n, PathResumes b n → n ≤ 1) := by
  have hdis := handle_discharges_effect hc (evalHandlerBody_usesOnly hb) hne
  exact ⟨hdis.1, hdis.2, fun _ hp => oneshot_linear_use hos hp⟩

end Gift.EffectRowHandlerSoundness

/-! ## 5. Axiom Audit (Zero `sorry`, Zero Custom Axioms) -/

open Gift.EffectRowHandlerSoundness

#print axioms rowSub_refl
#print axioms rowSub_trans
#print axioms rowUnion_comm_equiv
#print axioms rowUnion_assoc_equiv
#print axioms rowUnion_idem_equiv
#print axioms handle_discharges_effect
#print axioms handle_sole_effect_pure
#print axioms pure_comp_never_performs
#print axioms capability_no_escalation
#print axioms attenuation_sound_effRow
#print axioms oneshot_linear_use
#print axioms multishot_rejected
#print axioms oneshot_handler_full_soundness
