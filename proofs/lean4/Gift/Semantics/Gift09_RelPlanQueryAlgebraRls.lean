-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DataAndTooling) @axis(SecurityAndIsolation)
/-!
# Gift 09: `RelPlan` Relational Query Algebra, Optimizer Rewrite Soundness,
# and Compile-Time Multi-Tenant RLS Isolation (Doc 102)
-/

namespace Gift.RelPlan

/-! ## 1. Multi-Tenant Row Model, Query Algebra & Bag Semantics -/

structure Row where
  tenantId : Nat
  payload  : Int
  deriving DecidableEq, Repr

inductive RelPlan where
  | scan       (table : List Row)
  | filter     (p : Row → Bool) (r : RelPlan)
  | union      (r₁ r₂ : RelPlan)
  | mapPayload (f : Int → Int) (r : RelPlan)
  | equiJoin   (r₁ r₂ : RelPlan)

def Row.withMappedPayload (f : Int → Int) (row : Row) : Row :=
  { tenantId := row.tenantId, payload := f row.payload }

def joinRows (xs ys : List Row) : List Row :=
  xs.flatMap fun a =>
    (ys.filter fun b => a.tenantId == b.tenantId).map fun b =>
      { tenantId := a.tenantId, payload := a.payload + b.payload }

def eval : RelPlan → List Row
  | .scan table     => table
  | .filter p r     => (eval r).filter p
  | .union r₁ r₂    => eval r₁ ++ eval r₂
  | .mapPayload f r => (eval r).map (Row.withMappedPayload f)
  | .equiJoin r₁ r₂ => joinRows (eval r₁) (eval r₂)

def PlanEquiv (q₁ q₂ : RelPlan) : Prop := eval q₁ = eval q₂

/-! ## 2. Mandatory Compile-Time RLS Injection -/

def tenantPred (t : Nat) (row : Row) : Bool := row.tenantId == t

def injectRls (t : Nat) : RelPlan → RelPlan
  | .scan table     => .filter (tenantPred t) (.scan table)
  | .filter p r     => .filter p (injectRls t r)
  | .union r₁ r₂    => .union (injectRls t r₁) (injectRls t r₂)
  | .mapPayload f r => .mapPayload f (injectRls t r)
  | .equiJoin r₁ r₂ => .equiJoin (injectRls t r₁) (injectRls t r₂)

def TenantOnlyPred (p : Row → Bool) : Prop :=
  ∀ r₁ r₂ : Row, r₁.tenantId = r₂.tenantId → p r₁ = p r₂

/-! ## 3. Core List Lemmas & Optimizer Rewrite Soundness -/

private theorem list_filter_filter {α : Type} (p q : α → Bool) (xs : List α) :
    (xs.filter q).filter p = xs.filter (fun x => p x && q x) := by
  induction xs with
  | nil => rfl
  | cons x _ ih => cases hq : q x <;> cases hp : p x <;> simp [List.filter, hq, hp, ih]

private theorem list_filter_comm {α : Type} (p q : α → Bool) (xs : List α) :
    (xs.filter q).filter p = (xs.filter p).filter q := by
  induction xs with
  | nil => rfl
  | cons x _ ih => cases hq : q x <;> cases hp : p x <;> simp [List.filter, hq, hp, ih]

private theorem list_filter_idempotent {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).filter p = xs.filter p := by
  induction xs with
  | nil => rfl
  | cons x _ ih => cases hp : p x <;> simp [List.filter, hp, ih]

private theorem list_filter_append {α : Type} (p : α → Bool) (xs ys : List α) :
    (xs ++ ys).filter p = xs.filter p ++ ys.filter p := by
  induction xs with
  | nil => rfl
  | cons x _ ih => cases hp : p x <;> simp [List.filter, hp, ih]

private theorem list_filter_map_comm {α β : Type} (p : β → Bool) (q : α → Bool) (g : α → β)
    (hcomm : ∀ a, p (g a) = q a) (xs : List α) :
    (xs.map g).filter p = (xs.filter q).map g := by
  induction xs with
  | nil => rfl
  | cons x _ ih =>
    have hx := hcomm x
    cases hq : q x
    · have hp : p (g x) = false := hx.trans hq; simp [List.map, List.filter, hq, hp, ih]
    · have hp : p (g x) = true := hx.trans hq; simp [List.map, List.filter, hq, hp, ih]

theorem filter_fusion_sound (p q : Row → Bool) (r : RelPlan) :
    eval (.filter p (.filter q r)) = eval (.filter (fun x => p x && q x) r) := by
  simp only [eval]; exact list_filter_filter p q (eval r)

theorem filter_comm_sound (p q : Row → Bool) (r : RelPlan) :
    eval (.filter p (.filter q r)) = eval (.filter q (.filter p r)) := by
  simp only [eval]; exact list_filter_comm p q (eval r)

theorem filter_pushdown_union_sound (p : Row → Bool) (r₁ r₂ : RelPlan) :
    eval (.filter p (.union r₁ r₂)) = eval (.union (.filter p r₁) (.filter p r₂)) := by
  simp only [eval]; exact list_filter_append p (eval r₁) (eval r₂)

theorem filter_pushdown_mapPayload_sound (p : Row → Bool) (f : Int → Int) (r : RelPlan)
    (hTenantOnly : TenantOnlyPred p) :
    eval (.filter p (.mapPayload f r)) = eval (.mapPayload f (.filter p r)) := by
  simp only [eval]
  exact list_filter_map_comm p p (Row.withMappedPayload f)
    (fun row => hTenantOnly (Row.withMappedPayload f row) row rfl) (eval r)

def optimize : RelPlan → RelPlan
  | .scan table => .scan table
  | .union r₁ r₂ => .union (optimize r₁) (optimize r₂)
  | .mapPayload f r => .mapPayload f (optimize r)
  | .equiJoin r₁ r₂ => .equiJoin (optimize r₁) (optimize r₂)
  | .filter p r =>
    match optimize r with
    | .filter q r' => .filter (fun x => p x && q x) r'
    | .union r₁ r₂ => .union (.filter p r₁) (.filter p r₂)
    | r'           => .filter p r'

theorem optimize_sound (q : RelPlan) : eval (optimize q) = eval q := by
  induction q with
  | scan _ => rfl
  | union _ _ ih₁ ih₂ | equiJoin _ _ ih₁ ih₂ => simp [optimize, eval, ih₁, ih₂]
  | mapPayload _ _ ih => simp [optimize, eval, ih]
  | filter p r ih =>
    simp only [optimize]
    cases hopt : optimize r with
    | scan table =>
      have h : eval (.scan table) = eval r := hopt ▸ ih; simp only [eval] at h ⊢; rw [h]
    | filter q r' =>
      have h : eval (.filter q r') = eval r := hopt ▸ ih
      rw [← filter_fusion_sound p q r']; simp only [eval] at h ⊢; rw [h]
    | union r₁ r₂ =>
      have h : eval (.union r₁ r₂) = eval r := hopt ▸ ih
      rw [← filter_pushdown_union_sound p r₁ r₂]; simp only [eval] at h ⊢; rw [h]
    | mapPayload f r' =>
      have h : eval (.mapPayload f r') = eval r := hopt ▸ ih; simp only [eval] at h ⊢; rw [h]
    | equiJoin r₁ r₂ =>
      have h : eval (.equiJoin r₁ r₂) = eval r := hopt ▸ ih; simp only [eval] at h ⊢; rw [h]

/-! ## 4. Compile-Time Multi-Tenant RLS Isolation & Completeness -/

/-- Every row returned by `eval (injectRls t q)` belongs strictly to tenant `t`. -/
theorem rls_tenant_isolation (t : Nat) (q : RelPlan) :
    ∀ row ∈ eval (injectRls t q), row.tenantId = t := by
  induction q with
  | scan _ =>
    intro row hmem
    simp only [injectRls, eval, List.mem_filter, tenantPred, beq_iff_eq] at hmem
    exact hmem.2
  | filter _ _ ih =>
    intro row hmem
    simp only [injectRls, eval, List.mem_filter] at hmem
    exact ih row hmem.1
  | union _ _ ih₁ ih₂ =>
    intro row hmem
    simp only [injectRls, eval, List.mem_append] at hmem
    cases hmem with
    | inl h₁ => exact ih₁ row h₁
    | inr h₂ => exact ih₂ row h₂
  | mapPayload _ _ ih =>
    intro row hmem
    simp only [injectRls, eval, List.mem_map] at hmem
    rcases hmem with ⟨orig, horig, rfl⟩
    exact ih orig horig
  | equiJoin _ _ ih₁ _ =>
    intro row hmem
    simp only [injectRls, eval, joinRows, List.mem_flatMap, List.mem_map, List.mem_filter] at hmem
    rcases hmem with ⟨a, ha, _, _, rfl⟩
    exact ih₁ a ha

theorem rls_no_cross_tenant_leakage (t : Nat) (q : RelPlan) (row : Row)
    (hne : row.tenantId ≠ t) : row ∉ eval (injectRls t q) :=
  fun hmem => hne (rls_tenant_isolation t q row hmem)

theorem rls_optimize_tenant_isolation (t : Nat) (q : RelPlan) :
    ∀ row ∈ eval (optimize (injectRls t q)), row.tenantId = t := by
  intro row hmem; rw [optimize_sound] at hmem; exact rls_tenant_isolation t q row hmem

theorem rls_idempotent (t : Nat) (q : RelPlan) :
    eval (injectRls t (injectRls t q)) = eval (injectRls t q) := by
  induction q with
  | scan table => simp only [injectRls, eval]; exact list_filter_idempotent (tenantPred t) table
  | filter _ _ ih | mapPayload _ _ ih => simp only [injectRls, eval, ih]
  | union _ _ ih₁ ih₂ | equiJoin _ _ ih₁ ih₂ => simp only [injectRls, eval, ih₁, ih₂]

theorem rls_preserves_own_tenant_rows (t : Nat) (table : List Row) (row : Row)
    (hmem : row ∈ table) (hown : row.tenantId = t) :
    row ∈ eval (injectRls t (.scan table)) := by
  simp only [injectRls, eval, List.mem_filter, tenantPred, beq_iff_eq]
  exact ⟨hmem, hown⟩

end Gift.RelPlan
