-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(FormalVerificationAndLogic) @axis(DeterminismAndNumerics)
/-! # Gift49 — Gift Ω → Canonical Core IR Elaboration Soundness -/

namespace Gift49

/-- Closed integer interval `[lo, hi]` inferred by Flow-SMT analysis. -/
structure Interval where
  lo : Int
  hi : Int
  deriving DecidableEq, Repr

/-- Target fixed-width machine integer types synthesized by Gift Ω. -/
inductive OptimalWidth where
  | u8 | u16 | u32 | u64 | i8 | i16 | i32 | i64 | i128
  deriving DecidableEq, Repr

def widthBounds : OptimalWidth → Int × Int
  | .u8   => (0, 255)
  | .u16  => (0, 65535)
  | .u32  => (0, 4294967295)
  | .u64  => (0, 18446744073709551615)
  | .i8   => (-128, 127)
  | .i16  => (-32768, 32767)
  | .i32  => (-2147483648, 2147483647)
  | .i64  => (-9223372036854775808, 9223372036854775807)
  | .i128 => (-170141183460469231731687303715884105728,
               170141183460469231731687303715884105727)

def synthesizeWidth (iv : Interval) : OptimalWidth :=
  if (widthBounds .u8).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u8).2 then .u8
  else if (widthBounds .u16).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u16).2 then .u16
  else if (widthBounds .u32).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u32).2 then .u32
  else if (widthBounds .u64).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u64).2 then .u64
  else if (widthBounds .i8).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i8).2 then .i8
  else if (widthBounds .i16).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i16).2 then .i16
  else if (widthBounds .i32).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i32).2 then .i32
  else if (widthBounds .i64).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i64).2 then .i64
  else .i128

theorem synthesizeWidth_fits (iv : Interval)
    (h_fit : (widthBounds .i128).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i128).2) :
    (widthBounds (synthesizeWidth iv)).1 ≤ iv.lo ∧
      iv.hi ≤ (widthBounds (synthesizeWidth iv)).2 := by
  unfold synthesizeWidth
  by_cases h1 : (widthBounds .u8).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u8).2
  · simp [h1]
  · simp only [h1, ↓reduceIte]
    by_cases h2 : (widthBounds .u16).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u16).2
    · simp [h2]
    · simp only [h2, ↓reduceIte]
      by_cases h3 : (widthBounds .u32).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u32).2
      · simp [h3]
      · simp only [h3, ↓reduceIte]
        by_cases h4 : (widthBounds .u64).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .u64).2
        · simp [h4]
        · simp only [h4, ↓reduceIte]
          by_cases h5 : (widthBounds .i8).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i8).2
          · simp [h5]
          · simp only [h5, ↓reduceIte]
            by_cases h6 : (widthBounds .i16).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i16).2
            · simp [h6]
            · simp only [h6, ↓reduceIte]
              by_cases h7 : (widthBounds .i32).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i32).2
              · simp [h7]
              · simp only [h7, ↓reduceIte]
                by_cases h8 : (widthBounds .i64).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i64).2
                · simp [h8]
                · simp only [h8, ↓reduceIte]; exact h_fit

/-- **Theorem 1 (Optimal Bit-Width Narrowing Soundness)**. -/
theorem synthesizeWidth_sound (iv : Interval) (x : Int)
    (h_fit : (widthBounds .i128).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i128).2)
    (hx : iv.lo ≤ x ∧ x ≤ iv.hi) :
    (widthBounds (synthesizeWidth iv)).1 ≤ x ∧
      x ≤ (widthBounds (synthesizeWidth iv)).2 := by
  have h := synthesizeWidth_fits iv h_fit
  exact ⟨Int.le_trans h.1 hx.1, Int.le_trans hx.2 h.2⟩

def checkedAdd (a b lo hi : Int) : Option Int :=
  if lo ≤ a + b ∧ a + b ≤ hi then some (a + b) else none

def erasedAdd (a b : Int) : Int := a + b

theorem flow_smt_add_erasure_sound (a b lo hi : Int)
    (h : lo ≤ a + b ∧ a + b ≤ hi) :
    checkedAdd a b lo hi = some (erasedAdd a b) := by
  simp [checkedAdd, erasedAdd, h]

def checkedDiv (a b : Int) : Option Int :=
  if b = 0 then none else some (a / b)

theorem flow_smt_div_erasure_sound (a b : Int) (h : 1 ≤ b ∨ b ≤ -1) :
    checkedDiv a b = some (a / b) := by
  have hne : b ≠ 0 := by cases h <;> omega
  simp [checkedDiv, hne]

structure VaultState where
  buyer  : Int
  seller : Int
  deriving DecidableEq, Repr

def vaultInvariant (s : VaultState) : Prop := s.buyer ≥ 0 ∧ s.seller ≥ 0
def vaultGuard (s : VaultState) (amt : Int) : Prop := 0 < amt ∧ amt ≤ s.buyer

def omegaVaultTransfer (s : VaultState) (amt : Int) : Option VaultState :=
  if 0 < amt ∧ amt ≤ s.buyer then some { buyer := s.buyer - amt, seller := s.seller + amt }
  else none

def coreVaultTransfer (s : VaultState) (amt : Int) : Option VaultState :=
  if 0 < amt ∧ amt ≤ s.buyer then
    some { buyer := erasedAdd s.buyer (-amt), seller := erasedAdd s.seller amt }
  else none

theorem omega_vault_elaboration_eq (s : VaultState) (amt : Int) :
    omegaVaultTransfer s amt = coreVaultTransfer s amt := by
  unfold omegaVaultTransfer coreVaultTransfer erasedAdd
  by_cases hg : 0 < amt ∧ amt ≤ s.buyer
  · simp only [hg, and_self, ↓reduceIte]
    have hsub : s.buyer - amt = s.buyer + -amt := by omega
    rw [hsub]
  · simp only [hg, ↓reduceIte]

theorem omega_vault_preserves_invariants (buyer seller amt : Int)
    (h : buyer ≥ 0 ∧ seller ≥ 0 ∧ 0 < amt ∧ amt ≤ buyer) :
    (buyer - amt) ≥ 0 ∧ (seller + amt) ≥ 0 ∧
      (buyer - amt) + (seller + amt) = buyer + seller :=
  ⟨by omega, by omega, by omega⟩

theorem omega_vault_transfer_sound (s : VaultState) (amt : Int)
    (hinv : vaultInvariant s) (hguard : vaultGuard s amt) :
    ∃ s', omegaVaultTransfer s amt = some s' ∧
          coreVaultTransfer s amt = some s' ∧
          vaultInvariant s' ∧
          s'.buyer + s'.seller = s.buyer + s.seller := by
  have hpres := omega_vault_preserves_invariants s.buyer s.seller amt
    ⟨hinv.1, hinv.2, hguard.1, hguard.2⟩
  have hg : 0 < amt ∧ amt ≤ s.buyer := hguard
  refine ⟨{ buyer := s.buyer - amt, seller := s.seller + amt }, ?_, ?_, ?_, ?_⟩
  · simp [omegaVaultTransfer, hg]
  · rw [← omega_vault_elaboration_eq]; simp [omegaVaultTransfer, hg]
  · exact ⟨hpres.1, hpres.2.1⟩
  · exact hpres.2.2

abbrev EffectSet := List String
def canonicalEffect (eff : String) : String := "core.eff." ++ eff
def elaborateEffects (effs : EffectSet) : EffectSet := effs.map canonicalEffect

theorem mem_elaborateEffects_iff (eff : String) (effs : EffectSet) :
    eff ∈ elaborateEffects effs ↔ ∃ raw, raw ∈ effs ∧ canonicalEffect raw = eff := by
  induction effs with
  | nil => simp [elaborateEffects]
  | cons hd tl ih =>
    simp only [elaborateEffects, List.map_cons, List.mem_cons]
    constructor
    · intro h
      cases h with
      | inl heq => exact ⟨hd, Or.inl rfl, heq.symm⟩
      | inr htl =>
        match ih.mp htl with
        | ⟨raw, hmem, heq⟩ => exact ⟨raw, Or.inr hmem, heq⟩
    · intro h
      match h with
      | ⟨raw, hmem, heq⟩ =>
        cases hmem with
        | inl hraw => subst hraw; exact Or.inl heq.symm
        | inr htl => exact Or.inr (ih.mpr ⟨raw, htl, heq⟩)

theorem pure_rule_has_empty_effects : elaborateEffects ([] : EffectSet) = [] := rfl

theorem effect_closure_monotone (calleeEffs callerEffs : EffectSet)
    (hsub : calleeEffs ⊆ callerEffs) :
    elaborateEffects calleeEffs ⊆ elaborateEffects callerEffs := by
  intro eff heff
  match (mem_elaborateEffects_iff eff calleeEffs).mp heff with
  | ⟨raw, hmem, heq⟩ =>
    exact (mem_elaborateEffects_iff eff callerEffs).mpr ⟨raw, hsub hmem, heq⟩

/-- **Master Bridge Theorem**: combines bit-width narrowing, Flow-SMT erasure, vault conservation,
    and effect closure monotonicity into a single Core IR soundness guarantee. -/
theorem gift_omega_elaboration_preserves_core_soundness
    (iv : Interval) (x : Int)
    (h_fit : (widthBounds .i128).1 ≤ iv.lo ∧ iv.hi ≤ (widthBounds .i128).2)
    (hx : iv.lo ≤ x ∧ x ≤ iv.hi)
    (a b lo hi : Int) (h_add : lo ≤ a + b ∧ a + b ≤ hi)
    (num den : Int) (h_div : 1 ≤ den ∨ den ≤ -1)
    (buyer seller amt : Int) (h_vault : buyer ≥ 0 ∧ seller ≥ 0 ∧ 0 < amt ∧ amt ≤ buyer)
    (calleeEffs callerEffs : EffectSet) (h_eff : calleeEffs ⊆ callerEffs) :
    ((widthBounds (synthesizeWidth iv)).1 ≤ x ∧
      x ≤ (widthBounds (synthesizeWidth iv)).2) ∧
    (checkedAdd a b lo hi = some (erasedAdd a b) ∧
      checkedDiv num den = some (num / den)) ∧
    ((buyer - amt) ≥ 0 ∧ (seller + amt) ≥ 0 ∧
      (buyer - amt) + (seller + amt) = buyer + seller ∧
      omegaVaultTransfer ⟨buyer, seller⟩ amt = coreVaultTransfer ⟨buyer, seller⟩ amt) ∧
    (elaborateEffects ([] : EffectSet) = [] ∧
      elaborateEffects calleeEffs ⊆ elaborateEffects callerEffs) := by
  have hv := omega_vault_preserves_invariants buyer seller amt h_vault
  exact ⟨
    synthesizeWidth_sound iv x h_fit hx,
    ⟨flow_smt_add_erasure_sound a b lo hi h_add, flow_smt_div_erasure_sound num den h_div⟩,
    ⟨hv.1, hv.2.1, hv.2.2, omega_vault_elaboration_eq ⟨buyer, seller⟩ amt⟩,
    ⟨pure_rule_has_empty_effects, effect_closure_monotone calleeEffs callerEffs h_eff⟩
  ⟩

def intListSum : List Int → Int
  | [] => 0
  | x :: xs => x + intListSum xs

theorem intListSum_nonneg :
    ∀ xs : List Int, (∀ x ∈ xs, 0 ≤ x) → 0 ≤ intListSum xs := by
  intro xs hnonneg
  induction xs with
  | nil => exact Int.le_refl 0
  | cons hd tl ih =>
    have hhd : 0 ≤ hd := hnonneg hd (.head _)
    have htl : 0 ≤ intListSum tl := ih (fun y hy => hnonneg y (.tail _ hy))
    dsimp [intListSum]; omega

theorem mem_le_intListSum_of_nonneg :
    ∀ xs : List Int, (∀ x ∈ xs, 0 ≤ x) → ∀ x ∈ xs, x ≤ intListSum xs := by
  intro xs hnonneg x hx
  induction xs with
  | nil => cases hx
  | cons hd tl ih =>
    dsimp [intListSum]
    have htl_nonneg : 0 ≤ intListSum tl :=
      intListSum_nonneg tl (fun y hy => hnonneg y (.tail _ hy))
    cases hx with
    | head => omega
    | tail _ hmem =>
      have hhd : 0 ≤ hd := hnonneg hd (.head _)
      have hle : x ≤ intListSum tl := ih (fun y hy => hnonneg y (.tail _ hy)) hmem
      omega

/-- **FE-05 N-ary Karr Affine x Template-Polyhedron Conservation Bitwidth Contraction Soundness**. -/
theorem nary_karr_polyhedra_narrowing_sound
    (xs : List Int) (M : Int) (_hlen : xs.length ≥ 3)
    (hnonneg : ∀ x ∈ xs, 0 ≤ x) (hcons : intListSum xs ≤ M)
    (hfit : (widthBounds .i128).1 ≤ 0 ∧ M ≤ (widthBounds .i128).2) :
    ∀ x ∈ xs,
      (widthBounds (synthesizeWidth ⟨0, M⟩)).1 ≤ x ∧
        x ≤ (widthBounds (synthesizeWidth ⟨0, M⟩)).2 := by
  intro x hx
  have h0 : 0 ≤ x := hnonneg x hx
  have hsum : x ≤ intListSum xs := mem_le_intListSum_of_nonneg xs hnonneg x hx
  exact synthesizeWidth_sound ⟨0, M⟩ x hfit ⟨h0, Int.le_trans hsum hcons⟩

end Gift49
