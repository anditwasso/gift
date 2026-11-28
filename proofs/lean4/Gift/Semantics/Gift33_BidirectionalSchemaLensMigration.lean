-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @spec(SPEC-M4) @discipline(DataAndTooling) @axis(DeterminismAndNumerics)
/-! # Gift33: Bidirectional Schema Lenses for N-1 / N+1 Zero-Downtime Rolling Upgrades -/

namespace Gift33

/-! ## 1. Core Bidirectional Schema Lens & Very-Well-Behaved Laws -/

structure Lens (S V : Type) where
  get : S → V
  put : V → S → S

def GetPut {S V : Type} (L : Lens S V) : Prop := ∀ s : S, L.put (L.get s) s = s
def PutGet {S V : Type} (L : Lens S V) : Prop := ∀ (v : V) (s : S), L.get (L.put v s) = v
def PutPut {S V : Type} (L : Lens S V) : Prop := ∀ (v₁ v₂ : V) (s : S), L.put v₂ (L.put v₁ s) = L.put v₂ s

structure VeryWellBehaved {S V : Type} (L : Lens S V) : Prop where
  getPut : GetPut L
  putGet : PutGet L
  putPut : PutPut L

/-! ## 2. Identity, Composition, Lifting, & Generic Lens Constructors -/

def idLens (A : Type) : Lens A A where
  get := fun a => a
  put := fun a _ => a

def compLens {A B C : Type} (L₁ : Lens A B) (L₂ : Lens B C) : Lens A C where
  get := fun a => L₂.get (L₁.get a)
  put := fun c a => L₁.put (L₂.put c (L₁.get a)) a

theorem idLens_vwb (A : Type) : VeryWellBehaved (idLens A) :=
  ⟨fun _ => rfl, fun _ _ => rfl, fun _ _ _ => rfl⟩

/-- Multi-Version Migration Composition Theorem: composing VWB lenses yields a VWB lens. -/
theorem compLens_vwb {A B C : Type}
    (L₁ : Lens A B) (L₂ : Lens B C)
    (h₁ : VeryWellBehaved L₁) (h₂ : VeryWellBehaved L₂) :
    VeryWellBehaved (compLens L₁ L₂) := by
  refine ⟨?_, ?_, ?_⟩
  · intro a
    change L₁.put (L₂.put (L₂.get (L₁.get a)) (L₁.get a)) a = a
    rw [h₂.getPut (L₁.get a)]; exact h₁.getPut a
  · intro c a
    change L₂.get (L₁.get (L₁.put (L₂.put c (L₁.get a)) a)) = c
    rw [h₁.putGet (L₂.put c (L₁.get a)) a]; exact h₂.putGet c (L₁.get a)
  · intro c₁ c₂ a
    change L₁.put (L₂.put c₂ (L₁.get (L₁.put (L₂.put c₁ (L₁.get a)) a)))
                  (L₁.put (L₂.put c₁ (L₁.get a)) a)
         = L₁.put (L₂.put c₂ (L₁.get a)) a
    rw [h₁.putGet (L₂.put c₁ (L₁.get a)) a, h₂.putPut c₁ c₂ (L₁.get a)]
    exact h₁.putPut (L₂.put c₁ (L₁.get a)) (L₂.put c₂ (L₁.get a)) a

def lensModify {S V : Type} (L : Lens S V) (f : V → V) (s : S) : S :=
  L.put (f (L.get s)) s

/-- Sequential lifted updates fuse without phantom drift. -/
theorem lensModify_comp {S V : Type} (L : Lens S V) (h : VeryWellBehaved L)
    (f g : V → V) (s : S) :
    lensModify L g (lensModify L f s) = lensModify L (fun v => g (f v)) s := by
  unfold lensModify
  rw [h.putGet (f (L.get s)) s]
  exact h.putPut (f (L.get s)) (g (f (L.get s))) s

def extLens (V Extra : Type) : Lens (V × Extra) V where
  get := fun p => p.1
  put := fun v p => (v, p.2)

theorem extLens_vwb (V Extra : Type) : VeryWellBehaved (extLens V Extra) :=
  ⟨fun ⟨_, _⟩ => rfl, fun _ ⟨_, _⟩ => rfl, fun _ _ ⟨_, _⟩ => rfl⟩

def isoLens {S V : Type} (toView : S → V) (fromView : V → S) : Lens S V where
  get := toView
  put := fun v _ => fromView v

theorem isoLens_vwb {S V : Type} (toView : S → V) (fromView : V → S)
    (hLeft : ∀ s, fromView (toView s) = s)
    (hRight : ∀ v, toView (fromView v) = v) :
    VeryWellBehaved (isoLens toView fromView) :=
  ⟨fun s => hLeft s, fun v _ => hRight v, fun _ _ _ => rfl⟩

/-! ## 3. Concrete Gift Schema Evolution (`SchemaV1` ↔ `SchemaV2` ↔ `SchemaV3`) -/

structure SchemaV1 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  deriving Repr, DecidableEq

structure SchemaV2 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  extraField   : String
  deriving Repr, DecidableEq

structure SchemaV3 where
  userId       : Nat
  displayName  : String
  balanceCents : Int
  extraField   : String
  auditEpoch   : Nat
  deriving Repr, DecidableEq

def v2ToV1Lens : Lens SchemaV2 SchemaV1 where
  get := fun s => { userId := s.userId, displayName := s.displayName, balanceCents := s.balanceCents }
  put := fun v s => { userId := v.userId, displayName := v.displayName, balanceCents := v.balanceCents, extraField := s.extraField }

def v3ToV2Lens : Lens SchemaV3 SchemaV2 where
  get := fun s => { userId := s.userId, displayName := s.displayName, balanceCents := s.balanceCents, extraField := s.extraField }
  put := fun v s => { userId := v.userId, displayName := v.displayName, balanceCents := v.balanceCents, extraField := v.extraField, auditEpoch := s.auditEpoch }

def v3ToV1Lens : Lens SchemaV3 SchemaV1 := compLens v3ToV2Lens v2ToV1Lens

theorem concrete_v2_to_v1_lens_vwb : VeryWellBehaved v2ToV1Lens :=
  ⟨fun ⟨_, _, _, _⟩ => rfl, fun ⟨_, _, _⟩ ⟨_, _, _, _⟩ => rfl, fun ⟨_, _, _⟩ ⟨_, _, _⟩ ⟨_, _, _, _⟩ => rfl⟩

theorem concrete_v3_to_v2_lens_vwb : VeryWellBehaved v3ToV2Lens :=
  ⟨fun ⟨_, _, _, _, _⟩ => rfl, fun ⟨_, _, _, _⟩ ⟨_, _, _, _, _⟩ => rfl, fun ⟨_, _, _, _⟩ ⟨_, _, _, _⟩ ⟨_, _, _, _, _⟩ => rfl⟩

theorem concrete_v3_to_v1_lens_vwb : VeryWellBehaved v3ToV1Lens :=
  compLens_vwb v3ToV2Lens v2ToV1Lens concrete_v3_to_v2_lens_vwb concrete_v2_to_v1_lens_vwb

/-! ## 4. Zero-Downtime N-1 / N+1 Rolling Upgrade Safety -/

/-- Any `v1` update written through `v2ToV1Lens` preserves `extraField` untouched. -/
theorem zero_downtime_no_new_field_loss
    (f : SchemaV1 → SchemaV1) (s : SchemaV2) :
    (lensModify v2ToV1Lens f s).extraField = s.extraField := rfl

def v2UpdateExtra (g : String → String) (s : SchemaV2) : SchemaV2 :=
  { s with extraField := g s.extraField }

/-- N-1 / N+1 rolling upgrade commutativity between `v1` and `v2`-only updates. -/
theorem rolling_upgrade_noninterference
    (f : SchemaV1 → SchemaV1) (g : String → String) (s : SchemaV2) :
    lensModify v2ToV1Lens f (v2UpdateExtra g s) =
    v2UpdateExtra g (lensModify v2ToV1Lens f s) := rfl

def applyV1Batch (ops : List (SchemaV1 → SchemaV1)) (s : SchemaV2) : SchemaV2 :=
  ops.foldl (fun acc f => lensModify v2ToV1Lens f acc) s

/-- Any finite sequence of `v1` writes preserves `extraField` untouched. -/
theorem rolling_v1_batch_preserves_extraField
    (ops : List (SchemaV1 → SchemaV1)) (s : SchemaV2) :
    (applyV1Batch ops s).extraField = s.extraField := by
  induction ops generalizing s with
  | nil => rfl
  | cons f fs ih =>
    exact (ih (lensModify v2ToV1Lens f s)).trans (zero_downtime_no_new_field_loss f s)

end Gift33
