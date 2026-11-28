-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-!
# Gift 04: Algebraic Effect Row Algebra, Scoped Handler Containment,
# Capability Attenuation, and One-Shot Continuation Linearity (Docs 92, 93, 32)
-/

namespace Gift.EffectRowHandlerSoundness

/-! ## 1. Effect Labels and Effect Row Algebra -/

inductive Eff : Type where
  | io | dbRead | dbTx | net | clock | rand | custom (id : Nat)
  deriving DecidableEq, Repr, BEq

abbrev EffRow := List Eff

def MemEff (e : Eff) (R : EffRow) : Prop := e ∈ R
def RowSub (R₁ R₂ : EffRow) : Prop := ∀ e, MemEff e R₁ → MemEff e R₂
def RowEquiv (R₁ R₂ : EffRow) : Prop := RowSub R₁ R₂ ∧ RowSub R₂ R₁
def rowEmpty : EffRow := []
def rowUnion (R₁ R₂ : EffRow) : EffRow := R₁ ++ R₂
def rowDiff (R : EffRow) (e : Eff) : EffRow := R.filter (fun x => decide (x ≠ e))

theorem memEff_rowEmpty_iff (e : Eff) : MemEff e rowEmpty ↔ False := by
  simp [MemEff, rowEmpty]

theorem memEff_rowUnion_iff (e : Eff) (R₁ R₂ : EffRow) :
    MemEff e (rowUnion R₁ R₂) ↔ MemEff e R₁ ∨ MemEff e R₂ := by
  simp [MemEff, rowUnion]

theorem memEff_rowDiff_iff (x e : Eff) (R : EffRow) :
    MemEff x (rowDiff R e) ↔ MemEff x R ∧ x ≠ e := by
  simp [MemEff, rowDiff]

theorem rowSub_refl (R : EffRow) : RowSub R R := fun _ h => h

theorem rowSub_trans {R₁ R₂ R₃ : EffRow}
    (h₁₂ : RowSub R₁ R₂) (h₂₃ : RowSub R₂ R₃) : RowSub R₁ R₃ :=
  fun e he => h₂₃ e (h₁₂ e he)

theorem rowSub_union_left (R₁ R₂ : EffRow) : RowSub R₁ (rowUnion R₁ R₂) :=
  fun e h => (memEff_rowUnion_iff e R₁ R₂).mpr (Or.inl h)

theorem rowSub_union_right (R₁ R₂ : EffRow) : RowSub R₂ (rowUnion R₁ R₂) :=
  fun e h => (memEff_rowUnion_iff e R₁ R₂).mpr (Or.inr h)

theorem rowUnion_sub {R₁ R₂ R₃ : EffRow}
    (h₁ : RowSub R₁ R₃) (h₂ : RowSub R₂ R₃) : RowSub (rowUnion R₁ R₂) R₃ := by
  intro e h
  cases (memEff_rowUnion_iff e R₁ R₂).mp h with
  | inl h1 => exact h₁ e h1
  | inr h2 => exact h₂ e h2

theorem rowUnion_comm_equiv (R₁ R₂ : EffRow) :
    RowEquiv (rowUnion R₁ R₂) (rowUnion R₂ R₁) :=
  ⟨rowUnion_sub (rowSub_union_right R₂ R₁) (rowSub_union_left R₂ R₁),
   rowUnion_sub (rowSub_union_right R₁ R₂) (rowSub_union_left R₁ R₂)⟩

theorem rowUnion_assoc_equiv (R₁ R₂ R₃ : EffRow) :
    RowEquiv (rowUnion (rowUnion R₁ R₂) R₃) (rowUnion R₁ (rowUnion R₂ R₃)) := by
  constructor
  · intro e h
    rcases (memEff_rowUnion_iff e _ R₃).mp h with h12 | h3
    · rcases (memEff_rowUnion_iff e R₁ R₂).mp h12 with h1 | h2
      · exact (memEff_rowUnion_iff e R₁ _).mpr (Or.inl h1)
      · exact (memEff_rowUnion_iff e R₁ _).mpr (Or.inr ((memEff_rowUnion_iff e R₂ R₃).mpr (Or.inl h2)))
    · exact (memEff_rowUnion_iff e R₁ _).mpr (Or.inr ((memEff_rowUnion_iff e R₂ R₃).mpr (Or.inr h3)))
  · intro e h
    rcases (memEff_rowUnion_iff e R₁ _).mp h with h1 | h23
    · exact (memEff_rowUnion_iff e _ R₃).mpr (Or.inl ((memEff_rowUnion_iff e R₁ R₂).mpr (Or.inl h1)))
    · rcases (memEff_rowUnion_iff e R₂ R₃).mp h23 with h2 | h3
      · exact (memEff_rowUnion_iff e _ R₃).mpr (Or.inl ((memEff_rowUnion_iff e R₁ R₂).mpr (Or.inr h2)))
      · exact (memEff_rowUnion_iff e _ R₃).mpr (Or.inr h3)

theorem rowUnion_idem_equiv (R : EffRow) : RowEquiv (rowUnion R R) R :=
  ⟨rowUnion_sub (rowSub_refl R) (rowSub_refl R), rowSub_union_left R R⟩

/-! ## 2. Capability Lattice and Non-Escalating Attenuation (`Db.Tx <: Db`) -/

inductive Cap : Type where
  | none | dbRead | dbTx | allowlistNet | fullNet
  | clockRead | randDet | randSys | ioRead | ioFull | root
  deriving DecidableEq, Repr, BEq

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

inductive Attenuates : Cap → Cap → Prop where
  | refl (c : Cap) : Attenuates c c
  | step {c₁ c₂ c₃ : Cap} : AttenStep c₁ c₂ → Attenuates c₂ c₃ → Attenuates c₁ c₃

def capRank : Cap → Nat
  | .none => 0
  | .dbRead | .allowlistNet | .clockRead | .randDet | .ioRead => 1
  | .dbTx | .fullNet | .randSys | .ioFull => 2
  | .root => 3

theorem attenStep_rank_lt {c₁ c₂ : Cap} (h : AttenStep c₁ c₂) :
    capRank c₂ < capRank c₁ := by
  cases h <;> decide

theorem attenuates_rank_le {c₁ c₂ : Cap} (h : Attenuates c₁ c₂) :
    capRank c₂ ≤ capRank c₁ := by
  induction h with
  | refl _ => exact Nat.le_refl _
  | step hs _ ih => exact Nat.le_trans ih (Nat.le_of_lt (attenStep_rank_lt hs))

theorem attenuates_rank_lt_of_ne {c₁ c₂ : Cap}
    (h : Attenuates c₁ c₂) (hne : c₁ ≠ c₂) : capRank c₂ < capRank c₁ := by
  cases h with
  | refl _ => exact False.elim (hne rfl)
  | step hs hrest => exact Nat.lt_of_le_of_lt (attenuates_rank_le hrest) (attenStep_rank_lt hs)

theorem attenuates_trans {c₁ c₂ c₃ : Cap}
    (h₁₂ : Attenuates c₁ c₂) (h₂₃ : Attenuates c₂ c₃) : Attenuates c₁ c₃ := by
  induction h₁₂ with
  | refl _ => exact h₂₃
  | step hs _ ih => exact Attenuates.step hs (ih h₂₃)

theorem attenuates_antisymm {c₁ c₂ : Cap}
    (h₁₂ : Attenuates c₁ c₂) (h₂₁ : Attenuates c₂ c₁) : c₁ = c₂ := by
  by_cases hne : c₁ = c₂
  · exact hne
  · exact False.elim (Nat.not_lt.mpr (attenuates_rank_le h₂₁) (attenuates_rank_lt_of_ne h₁₂ hne))

/-- Master capability non-escalation theorem: `Attenuates` is a partial order,
    `dbTx <: dbRead`, `fullNet <: allowlistNet`, and escalation is impossible. -/
theorem capability_no_escalation :
    (∀ c, Attenuates c c) ∧
    (∀ c₁ c₂ c₃, Attenuates c₁ c₂ → Attenuates c₂ c₃ → Attenuates c₁ c₃) ∧
    (∀ c₁ c₂, Attenuates c₁ c₂ → Attenuates c₂ c₁ → c₁ = c₂) ∧
    Attenuates .dbTx .dbRead ∧
    Attenuates .fullNet .allowlistNet ∧
    ¬ Attenuates .dbRead .dbTx ∧
    ¬ Attenuates .allowlistNet .fullNet :=
  ⟨Attenuates.refl,
   fun _ _ _ h₁ h₂ => attenuates_trans h₁ h₂,
   fun _ _ h₁ h₂ => attenuates_antisymm h₁ h₂,
   Attenuates.step .dbTx_to_dbRead (.refl _),
   Attenuates.step .fullNet_to_allowlist (.refl _),
   fun h => by have hle := attenuates_rank_le h; simp [capRank] at hle,
   fun h => by have hle := attenuates_rank_le h; simp [capRank] at hle⟩

def capEffs : Cap → EffRow
  | .none => []
  | .dbRead => [.dbRead]
  | .dbTx => [.dbTx, .dbRead]
  | .allowlistNet | .fullNet => [.net]
  | .clockRead => [.clock]
  | .randDet | .randSys => [.rand]
  | .ioRead | .ioFull => [.io]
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

theorem attenuation_sound_effRow {c₁ c₂ : Cap} (h : Attenuates c₁ c₂) :
    RowSub (capEffs c₂) (capEffs c₁) := by
  induction h with
  | refl c => exact rowSub_refl (capEffs c)
  | step hs _ ih => exact rowSub_trans ih (attenStep_preserves_effs hs)

/-! ## 3. Effectful Computations, Effect Containment, and Scoped Handlers -/

inductive Val : Type where
  | unit | nat (n : Nat) | bool (b : Bool)
  deriving DecidableEq, Repr

inductive Comp (α : Type) : Type where
  | pure (a : α) : Comp α
  | op (e : Eff) (k : Val → Comp α) : Comp α

def Comp.bind {α β : Type} : Comp α → (α → Comp β) → Comp β
  | .pure a, f => f a
  | .op e k, f => .op e (fun v => Comp.bind (k v) f)

inductive UsesOnly {α : Type} : Comp α → EffRow → Prop where
  | pure (a : α) (R : EffRow) : UsesOnly (.pure a) R
  | op {e : Eff} {k : Val → Comp α} {R : EffRow} :
      MemEff e R → (∀ v, UsesOnly (k v) R) → UsesOnly (.op e k) R

theorem usesOnly_mono {α : Type} {c : Comp α} {R₁ R₂ : EffRow}
    (hsub : RowSub R₁ R₂) (hc : UsesOnly c R₁) : UsesOnly c R₂ := by
  induction hc with
  | pure a _ => exact UsesOnly.pure a R₂
  | op hmem _ ih => exact UsesOnly.op (hsub _ hmem) (fun v => ih v hsub)

theorem usesOnly_bind {α β : Type} {c : Comp α} {f : α → Comp β} {R : EffRow}
    (hc : UsesOnly c R) (hf : ∀ a, UsesOnly (f a) R) : UsesOnly (Comp.bind c f) R := by
  induction hc with
  | pure a _ => exact hf a
  | op hmem _ ih => exact UsesOnly.op hmem (fun v => ih v hf)

/-- Pure isolation: a computation with empty effect row is strictly `Comp.pure a`. -/
theorem pure_comp_never_performs {α : Type} {c : Comp α}
    (hc : UsesOnly c rowEmpty) : ∃ a : α, c = Comp.pure a := by
  cases hc with
  | pure a _ => exact ⟨a, rfl⟩
  | op hmem _ => exact False.elim ((memEff_rowEmpty_iff _).mp hmem)

def handleEff {α : Type} (e : Eff) (h : (Val → Comp α) → Comp α) : Comp α → Comp α
  | .pure a => .pure a
  | .op e' k =>
      if e' = e then h (fun v => handleEff e h (k v))
      else .op e' (fun v => handleEff e h (k v))

def HandlerUsesOnly {α : Type} (h : (Val → Comp α) → Comp α) (R_h : EffRow) : Prop :=
  ∀ (R_k : EffRow) (k : Val → Comp α),
    (∀ v, UsesOnly (k v) R_k) → UsesOnly (h k) (rowUnion R_k R_h)

private theorem handleEff_usesOnly {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α} {R R_h : EffRow}
    (hc : UsesOnly c R) (hh : HandlerUsesOnly h R_h) :
    UsesOnly (handleEff e h c) (rowUnion (rowDiff R e) R_h) := by
  induction hc with
  | @pure a R' => simp only [handleEff]; exact UsesOnly.pure a _
  | @op e' k R' hmem _ ih =>
    simp only [handleEff]
    by_cases heq : e' = e
    · simp only [heq, ↓reduceIte]
      exact usesOnly_mono (rowUnion_sub (rowSub_refl _) (rowSub_union_right (rowDiff R' e) R_h))
        (hh _ (fun v => handleEff e h (k v)) ih)
    · simp only [heq, ↓reduceIte]
      exact UsesOnly.op (rowSub_union_left (rowDiff R' e) R_h e' ((memEff_rowDiff_iff e' e R').mpr ⟨hmem, heq⟩)) ih

/-- Core scoped handler discharge theorem: `handleEff e h c` uses only `(R \ {e}) ∪ R_h`
    and completely eliminates `e` when `e ∉ R_h`. -/
theorem handle_discharges_effect {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α} {R R_h : EffRow}
    (hc : UsesOnly c R) (hh : HandlerUsesOnly h R_h) (hne : ¬ MemEff e R_h) :
    UsesOnly (handleEff e h c) (rowUnion (rowDiff R e) R_h) ∧
    ¬ MemEff e (rowUnion (rowDiff R e) R_h) := by
  refine ⟨handleEff_usesOnly hc hh, fun hmem => ?_⟩
  rcases (memEff_rowUnion_iff e (rowDiff R e) R_h).mp hmem with hdiff | hrh
  · exact ((memEff_rowDiff_iff e e R).mp hdiff).2 rfl
  · exact hne hrh

theorem handle_sole_effect_pure {α : Type} {c : Comp α} {e : Eff}
    {h : (Val → Comp α) → Comp α}
    (hc : UsesOnly c [e]) (hh : HandlerUsesOnly h rowEmpty) :
    ∃ a : α, handleEff e h c = Comp.pure a := by
  have hdis : UsesOnly (handleEff e h c) (rowUnion (rowDiff [e] e) rowEmpty) :=
    (handle_discharges_effect hc hh (by simp [MemEff, rowEmpty])).1
  have hsub : RowSub (rowUnion (rowDiff [e] e) rowEmpty) rowEmpty := by
    intro x hx
    rcases (memEff_rowUnion_iff x (rowDiff [e] e) rowEmpty).mp hx with hdiff | hemp
    · rcases (memEff_rowDiff_iff x e [e]).mp hdiff with ⟨hx1, hxne⟩
      exact False.elim (hxne (by simpa [MemEff] using hx1))
    · exact hemp
  exact pure_comp_never_performs (usesOnly_mono hsub hdis)

/-! ## 4. One-Shot Continuation Linearity (Doc 32 & Doc 92) -/

inductive HandlerBody (α : Type) : Type where
  | ret (a : α) : HandlerBody α
  | resume (v : Val) : HandlerBody α
  | perform (e : Eff) (next : Val → HandlerBody α) : HandlerBody α
  | seq (first : HandlerBody α) (second : α → HandlerBody α) : HandlerBody α

def evalHandlerBody {α : Type} : HandlerBody α → (Val → Comp α) → Comp α
  | .ret a, _ => .pure a
  | .resume v, k => k v
  | .perform e next, k => .op e (fun w => evalHandlerBody (next w) k)
  | .seq b₁ b₂, k => Comp.bind (evalHandlerBody b₁ k) (fun a => evalHandlerBody (b₂ a) k)

inductive BodyUsesOnly {α : Type} : HandlerBody α → EffRow → Prop where
  | ret (a : α) (R : EffRow) : BodyUsesOnly (.ret a) R
  | resume (v : Val) (R : EffRow) : BodyUsesOnly (.resume v) R
  | perform {e : Eff} {next : Val → HandlerBody α} {R : EffRow} :
      MemEff e R → (∀ w, BodyUsesOnly (next w) R) → BodyUsesOnly (.perform e next) R
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} {R : EffRow} :
      BodyUsesOnly b₁ R → (∀ a, BodyUsesOnly (b₂ a) R) → BodyUsesOnly (.seq b₁ b₂) R

theorem evalHandlerBody_usesOnly {α : Type} {b : HandlerBody α} {R_h : EffRow}
    (hb : BodyUsesOnly b R_h) : HandlerUsesOnly (evalHandlerBody b) R_h := by
  intro R_k k hk
  induction hb with
  | @ret a R' => exact UsesOnly.pure a (rowUnion R_k R')
  | @resume v R' => exact usesOnly_mono (rowSub_union_left R_k R') (hk v)
  | @perform e _ R' hmem _ ih => exact UsesOnly.op (rowSub_union_right R_k R' e hmem) ih
  | seq _ _ ih₁ ih₂ => exact usesOnly_bind ih₁ ih₂

inductive PathResumes {α : Type} : HandlerBody α → Nat → Prop where
  | ret (a : α) : PathResumes (.ret a) 0
  | resume (v : Val) : PathResumes (.resume v) 1
  | perform {e : Eff} {next : Val → HandlerBody α} (w : Val) {n : Nat} :
      PathResumes (next w) n → PathResumes (.perform e next) n
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} (a : α) {n₁ n₂ : Nat} :
      PathResumes b₁ n₁ → PathResumes (b₂ a) n₂ → PathResumes (.seq b₁ b₂) (n₁ + n₂)

inductive NoResume {α : Type} : HandlerBody α → Prop where
  | ret (a : α) : NoResume (.ret a)
  | perform {e : Eff} {next : Val → HandlerBody α} :
      (∀ w, NoResume (next w)) → NoResume (.perform e next)
  | seq {b₁ : HandlerBody α} {b₂ : α → HandlerBody α} :
      NoResume b₁ → (∀ a, NoResume (b₂ a)) → NoResume (.seq b₁ b₂)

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
  | perform w _ ih => cases hnr with | perform hnext => exact ih (hnext w)
  | seq a _ _ ih₁ ih₂ =>
    cases hnr with
    | seq h₁ h₂ => have := ih₁ h₁; have := ih₂ (h₂ a); omega

/-- One-shot linearity soundness: every `OneShot` handler invokes `k` at most once per path. -/
theorem oneshot_linear_use {α : Type} {b : HandlerBody α} {n : Nat}
    (hos : OneShot b) (hp : PathResumes b n) : n ≤ 1 := by
  induction hp with
  | ret _ => exact Nat.zero_le 1
  | resume _ => exact Nat.le_refl 1
  | perform w _ ih => cases hos with | perform hnext => exact ih (hnext w)
  | seq a hp₁ hp₂ ih₁ ih₂ =>
    cases hos with
    | seqLeft h₁ h₂ => have := ih₁ h₁; have := noResume_zero_uses (h₂ a) hp₂; omega
    | seqRight h₁ h₂ => have := noResume_zero_uses h₁ hp₁; have := ih₂ (h₂ a); omega

theorem multishot_rejected :
    ¬ OneShot (HandlerBody.seq (HandlerBody.resume .unit) (fun (_ : Unit) => HandlerBody.resume .unit)) := by
  intro hos
  have hp : PathResumes
      (HandlerBody.seq (HandlerBody.resume .unit) (fun (_ : Unit) => HandlerBody.resume .unit)) (1 + 1) :=
    PathResumes.seq () (PathResumes.resume .unit) (PathResumes.resume .unit)
  have hle := oneshot_linear_use hos hp
  omega

/-- End-to-end combined soundness for a one-shot structured handler. -/
theorem oneshot_handler_full_soundness {α : Type} {c : Comp α} {e : Eff}
    {b : HandlerBody α} {R R_h : EffRow}
    (hc : UsesOnly c R) (hb : BodyUsesOnly b R_h) (hos : OneShot b) (hne : ¬ MemEff e R_h) :
    UsesOnly (handleEff e (evalHandlerBody b) c) (rowUnion (rowDiff R e) R_h) ∧
    ¬ MemEff e (rowUnion (rowDiff R e) R_h) ∧
    (∀ n, PathResumes b n → n ≤ 1) := by
  have hdis := handle_discharges_effect hc (evalHandlerBody_usesOnly hb) hne
  exact ⟨hdis.1, hdis.2, fun _ hp => oneshot_linear_use hos hp⟩

end Gift.EffectRowHandlerSoundness
