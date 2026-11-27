-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @spec(SPEC-M4) @discipline(DataAndTooling) @axis(DeterminismAndNumerics)
/-!
# Gift33: Bidirectional Schema Lenses (`@schema_lens`) for N-1 / N+1 Zero-Downtime Rolling Upgrades

Self-contained Lean 4.36.0 formalization (pure Lean 4 core, no Mathlib) of
bidirectional schema lenses based on the Very-Well-Behaved Lens Laws
(Foster, Greenwald, Moore, Pierce, Schmitt — POPL 2005).

This module formalizes:
1. `Lens S V` with `get : S → V` (project new schema `S` to old view `V`)
   and `put : V → S → S` (write old view update back into new schema `S`,
   preserving newly added fields).
2. The three Very-Well-Behaved Lens Laws (`GetPut`, `PutGet`, `PutPut`).
3. Identity lens `idLens` and multi-version lens composition `compLens`
   (supporting multi-hop rolling upgrade chains `v3 → v2 → v1`).
4. Functorial update lifting (`lensModify`), categorical lens laws, and
   generic additive field-extension / lossless isomorphism constructors.
5. Concrete Gift schema evolution (`SchemaV1`, `SchemaV2`, `SchemaV3`) with
   machine-checked proofs of:
   - `idLens_vwb`
   - `compLens_vwb`
   - `concrete_v2_to_v1_lens_vwb`
   - `concrete_v3_to_v1_lens_vwb`
   - `zero_downtime_no_new_field_loss`
   - `rolling_upgrade_noninterference` (N-1 / N+1 commutativity)
   - `rolling_v1_batch_preserves_extraField`
-/

/-! ## 1. Core Bidirectional Schema Lens & Very-Well-Behaved Laws -/

/-- A bidirectional schema lens (`@schema_lens`) projecting a newer source schema `S`
    to an older view schema `V` (`get`) and merging an updated view `V` back into an
    existing `S` record (`put`) without losing new-schema fields. -/
structure Lens (S V : Type) where
  get : S → V
  put : V → S → S

/-- Law 1 (`GetPut`): Reading a view and writing it back unchanged loses zero
    new-schema data. -/
def GetPut {S V : Type} (L : Lens S V) : Prop :=
  ∀ s : S, L.put (L.get s) s = s

/-- Law 2 (`PutGet`): An old-version node reads back the exact view it just wrote. -/
def PutGet {S V : Type} (L : Lens S V) : Prop :=
  ∀ (v : V) (s : S), L.get (L.put v s) = v

/-- Law 3 (`PutPut`): Consecutive writes from an old-version node are idempotent /
    last-write-wins without phantom drift in hidden fields. -/
def PutPut {S V : Type} (L : Lens S V) : Prop :=
  ∀ (v₁ v₂ : V) (s : S), L.put v₂ (L.put v₁ s) = L.put v₂ s

/-- A lens is Very-Well-Behaved (Foster et al., POPL 2005) iff it satisfies
    `GetPut`, `PutGet`, and `PutPut`. -/
structure VeryWellBehaved {S V : Type} (L : Lens S V) : Prop where
  getPut : GetPut L
  putGet : PutGet L
  putPut : PutPut L

/-! ## 2. Identity Lens & Multi-Version Migration Composition -/

/-- Identity lens for same-version (`N → N`) schema access. -/
def idLens (A : Type) : Lens A A where
  get := fun a => a
  put := fun a _ => a

/-- Multi-version lens composition (`A → B → C`), enabling transitive rolling
    upgrade chains such as `v3 → v2 → v1`. -/
def compLens {A B C : Type} (L₁ : Lens A B) (L₂ : Lens B C) : Lens A C where
  get := fun a => L₂.get (L₁.get a)
  put := fun c a => L₁.put (L₂.put c (L₁.get a)) a

/-- The identity lens is very-well-behaved. -/
theorem idLens_vwb (A : Type) : VeryWellBehaved (idLens A) := by
  refine ⟨?_, ?_, ?_⟩
  · intro s
    rfl
  · intro v s
    rfl
  · intro v₁ v₂ s
    rfl

/-- **Multi-Version Migration Composition Theorem**:
    Composing two very-well-behaved lenses produces a very-well-behaved lens,
    guaranteeing that multi-hop rolling upgrades (`v3 → v2 → v1`) preserve
    `GetPut`, `PutGet`, and `PutPut`. -/
theorem compLens_vwb {A B C : Type}
    (L₁ : Lens A B) (L₂ : Lens B C)
    (h₁ : VeryWellBehaved L₁) (h₂ : VeryWellBehaved L₂) :
    VeryWellBehaved (compLens L₁ L₂) := by
  refine ⟨?_, ?_, ?_⟩
  · -- GetPut
    intro a
    change L₁.put (L₂.put (L₂.get (L₁.get a)) (L₁.get a)) a = a
    rw [h₂.getPut (L₁.get a)]
    exact h₁.getPut a
  · -- PutGet
    intro c a
    change L₂.get (L₁.get (L₁.put (L₂.put c (L₁.get a)) a)) = c
    rw [h₁.putGet (L₂.put c (L₁.get a)) a]
    exact h₂.putGet c (L₁.get a)
  · -- PutPut
    intro c₁ c₂ a
    change L₁.put (L₂.put c₂ (L₁.get (L₁.put (L₂.put c₁ (L₁.get a)) a)))
                  (L₁.put (L₂.put c₁ (L₁.get a)) a)
         = L₁.put (L₂.put c₂ (L₁.get a)) a
    rw [h₁.putGet (L₂.put c₁ (L₁.get a)) a]
    rw [h₂.putPut c₁ c₂ (L₁.get a)]
    exact h₁.putPut (L₂.put c₁ (L₁.get a)) (L₂.put c₂ (L₁.get a)) a

/-- Lens composition is associative (for arbitrary multi-version migration chains). -/
theorem compLens_assoc {A B C D : Type}
    (L₁ : Lens A B) (L₂ : Lens B C) (L₃ : Lens C D) :
    compLens (compLens L₁ L₂) L₃ = compLens L₁ (compLens L₂ L₃) := by
  rfl

/-- Left identity for lens composition. -/
theorem compLens_id_left {A B : Type} (L : Lens A B) :
    compLens (idLens A) L = L := by
  cases L
  rfl

/-- Right identity for lens composition. -/
theorem compLens_id_right {A B : Type} (L : Lens A B) :
    compLens L (idLens B) = L := by
  cases L
  rfl

/-! ## 3. View-Update Lifting (`lensModify`) & Functoriality -/

/-- Lift an old-version read-modify-write operation `f : V → V` through a lens
    onto a new-schema record `s : S`. -/
def lensModify {S V : Type} (L : Lens S V) (f : V → V) (s : S) : S :=
  L.put (f (L.get s)) s

/-- Lifting the identity update is a no-op on the full new-schema record. -/
theorem lensModify_id {S V : Type} (L : Lens S V) (h : VeryWellBehaved L) (s : S) :
    lensModify L (fun v => v) s = s := by
  exact h.getPut s

/-- Reading back after a lifted update returns the updated view. -/
theorem get_lensModify {S V : Type} (L : Lens S V) (h : VeryWellBehaved L)
    (f : V → V) (s : S) :
    L.get (lensModify L f s) = f (L.get s) := by
  exact h.putGet (f (L.get s)) s

/-- Sequential lifted updates fuse without phantom drift. -/
theorem lensModify_comp {S V : Type} (L : Lens S V) (h : VeryWellBehaved L)
    (f g : V → V) (s : S) :
    lensModify L g (lensModify L f s) = lensModify L (fun v => g (f v)) s := by
  unfold lensModify
  rw [h.putGet (f (L.get s)) s]
  exact h.putPut (f (L.get s)) (g (f (L.get s))) s

/-! ## 4. Generic Additive Extension & Isomorphism Lenses -/

/-- Generic additive schema evolution lens projecting `(V × Extra)` to `V`
    while preserving the `Extra` complement. -/
def extLens (V Extra : Type) : Lens (V × Extra) V where
  get := fun p => p.1
  put := fun v p => (v, p.2)

/-- Every additive extension lens is very-well-behaved. -/
theorem extLens_vwb (V Extra : Type) : VeryWellBehaved (extLens V Extra) := by
  refine ⟨?_, ?_, ?_⟩
  · intro ⟨v, e⟩; rfl
  · intro v ⟨_, _⟩; rfl
  · intro v₁ v₂ ⟨_, _⟩; rfl

/-- Lossless schema isomorphism lens (e.g., field rename or bijective re-encoding). -/
def isoLens {S V : Type} (toView : S → V) (fromView : V → S) : Lens S V where
  get := toView
  put := fun v _ => fromView v

/-- Any bijective schema isomorphism yields a very-well-behaved lens. -/
theorem isoLens_vwb {S V : Type} (toView : S → V) (fromView : V → S)
    (hLeft : ∀ s, fromView (toView s) = s)
    (hRight : ∀ v, toView (fromView v) = v) :
    VeryWellBehaved (isoLens toView fromView) := by
  refine ⟨?_, ?_, ?_⟩
  · intro s; exact hLeft s
  · intro v _; exact hRight v
  · intro _ _ _; rfl

/-! ## 5. Concrete Gift Schema Evolution (`SchemaV1` ↔ `SchemaV2` ↔ `SchemaV3`) -/

/-- Legacy Gift v1 record schema. -/
structure SchemaV1 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  deriving Repr, DecidableEq

/-- Upgraded Gift v2 record schema adding `extraField` (e.g. account tier / metadata). -/
structure SchemaV2 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  extraField   : String
  deriving Repr, DecidableEq

/-- Next-generation Gift v3 record schema adding `auditEpoch` on top of `SchemaV2`. -/
structure SchemaV3 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  extraField   : String
  auditEpoch   : Nat
  deriving Repr, DecidableEq

/-- Concrete `@schema_lens` migrating `SchemaV2` records to/from `SchemaV1` views. -/
def v2ToV1Lens : Lens SchemaV2 SchemaV1 where
  get := fun s =>
    { userId := s.userId
      displayName := s.displayName
      balanceCents := s.balanceCents }
  put := fun v s =>
    { userId := v.userId
      displayName := v.displayName
      balanceCents := v.balanceCents
      extraField := s.extraField }

/-- Concrete `@schema_lens` migrating `SchemaV3` records to/from `SchemaV2` views. -/
def v3ToV2Lens : Lens SchemaV3 SchemaV2 where
  get := fun s =>
    { userId := s.userId
      displayName := s.displayName
      balanceCents := s.balanceCents
      extraField := s.extraField }
  put := fun v s =>
    { userId := v.userId
      displayName := v.displayName
      balanceCents := v.balanceCents
      extraField := v.extraField
      auditEpoch := s.auditEpoch }

/-- Composed multi-version migration lens (`v3 → v2 → v1`). -/
def v3ToV1Lens : Lens SchemaV3 SchemaV1 :=
  compLens v3ToV2Lens v2ToV1Lens

/-- Concrete `SchemaV2 ↔ SchemaV1` lens satisfies `GetPut`, `PutGet`, and `PutPut`. -/
theorem concrete_v2_to_v1_lens_vwb : VeryWellBehaved v2ToV1Lens := by
  refine ⟨?_, ?_, ?_⟩
  · intro ⟨uid, name, bal, extra⟩
    rfl
  · intro ⟨uid, name, bal⟩ ⟨_, _, _, _⟩
    rfl
  · intro ⟨_, _, _⟩ ⟨_, _, _⟩ ⟨_, _, _, _⟩
    rfl

/-- Concrete `SchemaV3 ↔ SchemaV2` lens satisfies `GetPut`, `PutGet`, and `PutPut`. -/
theorem concrete_v3_to_v2_lens_vwb : VeryWellBehaved v3ToV2Lens := by
  refine ⟨?_, ?_, ?_⟩
  · intro ⟨uid, name, bal, extra, epoch⟩
    rfl
  · intro ⟨uid, name, bal, extra⟩ ⟨_, _, _, _, _⟩
    rfl
  · intro ⟨_, _, _, _⟩ ⟨_, _, _, _⟩ ⟨_, _, _, _, _⟩
    rfl

/-- Multi-version `SchemaV3 ↔ SchemaV1` lens is automatically very-well-behaved
    by the Multi-Version Migration Composition Theorem. -/
theorem concrete_v3_to_v1_lens_vwb : VeryWellBehaved v3ToV1Lens :=
  compLens_vwb v3ToV2Lens v2ToV1Lens concrete_v3_to_v2_lens_vwb concrete_v2_to_v1_lens_vwb

/-! ## 6. Zero-Downtime N-1 / N+1 Rolling Upgrade Safety Theorems -/

/-- **Zero-Downtime No-New-Field-Loss Theorem**:
    An old `v1` node reading a `v2` record, applying any `v1` update `f`, and
    writing back through `v2ToV1Lens` preserves the `v2`-only `extraField` untouched. -/
theorem zero_downtime_no_new_field_loss
    (f : SchemaV1 → SchemaV1) (s : SchemaV2) :
    (lensModify v2ToV1Lens f s).extraField = s.extraField := by
  rfl

/-- Direct `put` form: any `v1` write onto a `v2` record leaves `extraField` untouched. -/
theorem zero_downtime_put_preserves_extraField
    (v : SchemaV1) (s : SchemaV2) :
    (v2ToV1Lens.put v s).extraField = s.extraField := by
  rfl

/-- Multi-hop `v1` node updating a `v3` record via `v3ToV1Lens` preserves both
    `extraField` (v2) and `auditEpoch` (v3) untouched. -/
theorem zero_downtime_v3_no_new_field_loss
    (f : SchemaV1 → SchemaV1) (s : SchemaV3) :
    (lensModify v3ToV1Lens f s).extraField = s.extraField ∧
    (lensModify v3ToV1Lens f s).auditEpoch = s.auditEpoch := by
  exact ⟨rfl, rfl⟩

/-- A `v2`-native node updating only the new `extraField`. -/
def v2UpdateExtra (g : String → String) (s : SchemaV2) : SchemaV2 :=
  { s with extraField := g s.extraField }

/-- **N-1 / N+1 Rolling Upgrade Non-Interference (Commutativity)**:
    During a rolling upgrade where `v1` (N-1) and `v2` (N) nodes concurrently
    serve traffic, a `v1` update and a `v2`-only `extraField` update commute. -/
theorem rolling_upgrade_noninterference
    (f : SchemaV1 → SchemaV1) (g : String → String) (s : SchemaV2) :
    lensModify v2ToV1Lens f (v2UpdateExtra g s) =
    v2UpdateExtra g (lensModify v2ToV1Lens f s) := by
  rfl

/-- Apply a batch of sequential `v1`-node updates to a `v2` record. -/
def applyV1Batch (ops : List (SchemaV1 → SchemaV1)) (s : SchemaV2) : SchemaV2 :=
  ops.foldl (fun acc f => lensModify v2ToV1Lens f acc) s

/-- Any finite sequence of `v1`-node writes during an N-1/N+1 rolling upgrade
    preserves the `v2`-only `extraField` untouched. -/
theorem rolling_v1_batch_preserves_extraField
    (ops : List (SchemaV1 → SchemaV1)) (s : SchemaV2) :
    (applyV1Batch ops s).extraField = s.extraField := by
  induction ops generalizing s with
  | nil =>
    rfl
  | cons f fs ih =>
    exact (ih (lensModify v2ToV1Lens f s)).trans (zero_downtime_no_new_field_loss f s)

/-! ## 7. Axiom Audit -/

#print axioms idLens_vwb
#print axioms compLens_vwb
#print axioms compLens_assoc
#print axioms compLens_id_left
#print axioms compLens_id_right
#print axioms lensModify_id
#print axioms get_lensModify
#print axioms lensModify_comp
#print axioms extLens_vwb
#print axioms isoLens_vwb
#print axioms concrete_v2_to_v1_lens_vwb
#print axioms concrete_v3_to_v2_lens_vwb
#print axioms concrete_v3_to_v1_lens_vwb
#print axioms zero_downtime_no_new_field_loss
#print axioms zero_downtime_put_preserves_extraField
#print axioms zero_downtime_v3_no_new_field_loss
#print axioms rolling_upgrade_noninterference
#print axioms rolling_v1_batch_preserves_extraField
