-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M4) @discipline(DataAndTooling) @axis(SecurityAndIsolation)
/-!
# Gift 09: `RelPlan` Relational Query Algebra, Optimizer Rewrite Soundness, and Compile-Time Multi-Tenant RLS Isolation

Formalizes Gift Doc 102 in pure Lean 4.36.0 core (zero Mathlib, zero `sorry`, zero custom axioms):
1. Multi-tenant `Row` data model (`tenantId : Nat`, `payload : Int`).
2. `RelPlan` relational algebra (`scan`, `filter`, `union`, `mapPayload`, `equiJoin`).
3. Executable bag semantics `eval : RelPlan → List Row`.
4. Mandatory compile-time Row-Level Security (RLS) rewrite `injectRls (t : Nat) : RelPlan → RelPlan`.
5. Sound algebraic optimizer rewrites:
   - Filter fusion (`filter_fusion_sound`)
   - Filter commutativity (`filter_comm_sound`)
   - Filter pushdown over `union` (`filter_pushdown_union_sound`)
   - Filter pushdown over `mapPayload` for tenant-only predicates (`filter_pushdown_mapPayload_sound`)
   - Composed recursive optimizer pass (`optimize_sound`)
6. Compile-Time Multi-Tenant RLS Isolation & Completeness Theorems:
   - `rls_tenant_isolation`: Every row returned by `eval (injectRls t q)` has `row.tenantId = t`
     (cross-tenant IDOR data leakage is mathematically impossible).
   - `rls_no_cross_tenant_leakage`: No row from any tenant `t' ≠ t` can appear in `eval (injectRls t q)`.
   - `rls_optimize_tenant_isolation`: Optimizer rewrites preserve multi-tenant RLS isolation.
   - `rls_idempotent`: Applying `injectRls t` twice yields the exact same result as once.
   - `rls_preserves_own_tenant_rows`: On a base `scan`, `injectRls t` retains every row belonging to tenant `t`.
-/

namespace Gift.RelPlan

/-! ## 1. Multi-Tenant Row Model & Relational Query Algebra -/

/-- A database row tagged with its owning tenant identifier and integer payload. -/
structure Row where
  tenantId : Nat
  payload  : Int
  deriving DecidableEq, Repr

/-- Core relational query plan AST for Gift's `RelPlan` IR. -/
inductive RelPlan where
  | scan       (table : List Row)
  | filter     (p : Row → Bool) (r : RelPlan)
  | union      (r₁ r₂ : RelPlan)
  | mapPayload (f : Int → Int) (r : RelPlan)
  | equiJoin   (r₁ r₂ : RelPlan)

/-! ## 2. Executable Bag Semantics -/

/-- Transform a row's payload while preserving its `tenantId`. -/
def Row.withMappedPayload (f : Int → Int) (row : Row) : Row :=
  { tenantId := row.tenantId, payload := f row.payload }

/-- Equi-join two row lists on matching `tenantId`, combining payloads. -/
def joinRows (xs ys : List Row) : List Row :=
  xs.flatMap fun a =>
    (ys.filter fun b => a.tenantId == b.tenantId).map fun b =>
      { tenantId := a.tenantId, payload := a.payload + b.payload }

/-- Executable bag semantics for `RelPlan`. -/
def eval : RelPlan → List Row
  | .scan table     => table
  | .filter p r     => (eval r).filter p
  | .union r₁ r₂    => eval r₁ ++ eval r₂
  | .mapPayload f r => (eval r).map (Row.withMappedPayload f)
  | .equiJoin r₁ r₂ => joinRows (eval r₁) (eval r₂)

/-- Semantic equivalence of two query plans under bag semantics. -/
def PlanEquiv (q₁ q₂ : RelPlan) : Prop :=
  eval q₁ = eval q₂

/-! ## 3. Mandatory Compile-Time RLS Injection -/

/-- Tenant isolation predicate: true iff `row.tenantId == t`. -/
def tenantPred (t : Nat) (row : Row) : Bool :=
  row.tenantId == t

/-- Mandatory compiler rewrite that injects `tenantPred t` at every base `scan`. -/
def injectRls (t : Nat) : RelPlan → RelPlan
  | .scan table     => .filter (tenantPred t) (.scan table)
  | .filter p r     => .filter p (injectRls t r)
  | .union r₁ r₂    => .union (injectRls t r₁) (injectRls t r₂)
  | .mapPayload f r => .mapPayload f (injectRls t r)
  | .equiJoin r₁ r₂ => .equiJoin (injectRls t r₁) (injectRls t r₂)

/-- Predicate that inspects only `row.tenantId` (invariant under payload changes). -/
def TenantOnlyPred (p : Row → Bool) : Prop :=
  ∀ r₁ r₂ : Row, r₁.tenantId = r₂.tenantId → p r₁ = p r₂

theorem tenantPred_is_tenant_only (t : Nat) : TenantOnlyPred (tenantPred t) := by
  intro r₁ r₂ h
  simp [tenantPred, h]

/-! ## 4. Pure Core List Lemmas -/

private theorem list_filter_filter {α : Type} (p q : α → Bool) (xs : List α) :
    (xs.filter q).filter p = xs.filter (fun x => p x && q x) := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    cases hq : q x <;> cases hp : p x <;> simp [List.filter, hq, hp, ih]

private theorem list_filter_comm {α : Type} (p q : α → Bool) (xs : List α) :
    (xs.filter q).filter p = (xs.filter p).filter q := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    cases hq : q x <;> cases hp : p x <;> simp [List.filter, hq, hp, ih]

private theorem list_filter_idempotent {α : Type} (p : α → Bool) (xs : List α) :
    (xs.filter p).filter p = xs.filter p := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    cases hp : p x <;> simp [List.filter, hp, ih]

private theorem list_filter_append {α : Type} (p : α → Bool) (xs ys : List α) :
    (xs ++ ys).filter p = xs.filter p ++ ys.filter p := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    cases hp : p x <;> simp [List.filter, hp, ih]

private theorem list_filter_map_comm {α β : Type} (p : β → Bool) (q : α → Bool) (g : α → β)
    (hcomm : ∀ a, p (g a) = q a) (xs : List α) :
    (xs.map g).filter p = (xs.filter q).map g := by
  induction xs with
  | nil => rfl
  | cons x xs ih =>
    have hx := hcomm x
    cases hq : q x
    · have hp : p (g x) = false := hx.trans hq
      simp [List.map, List.filter, hq, hp, ih]
    · have hp : p (g x) = true := hx.trans hq
      simp [List.map, List.filter, hq, hp, ih]

/-! ## 5. Optimizer Rewrite Soundness Theorems -/

/-- Filter fusion: `filter p (filter q r) ≡ filter (fun x => p x && q x) r`. -/
theorem filter_fusion_sound (p q : Row → Bool) (r : RelPlan) :
    eval (.filter p (.filter q r)) = eval (.filter (fun x => p x && q x) r) := by
  simp only [eval]
  exact list_filter_filter p q (eval r)

/-- Filter commutativity: `filter p (filter q r) ≡ filter q (filter p r)`. -/
theorem filter_comm_sound (p q : Row → Bool) (r : RelPlan) :
    eval (.filter p (.filter q r)) = eval (.filter q (.filter p r)) := by
  simp only [eval]
  exact list_filter_comm p q (eval r)

/-- Filter pushdown over `union`: `filter p (union r₁ r₂) ≡ union (filter p r₁) (filter p r₂)`. -/
theorem filter_pushdown_union_sound (p : Row → Bool) (r₁ r₂ : RelPlan) :
    eval (.filter p (.union r₁ r₂)) = eval (.union (.filter p r₁) (.filter p r₂)) := by
  simp only [eval]
  exact list_filter_append p (eval r₁) (eval r₂)

/-- Filter pushdown over `mapPayload` when `p` only inspects `tenantId`. -/
theorem filter_pushdown_mapPayload_sound (p : Row → Bool) (f : Int → Int) (r : RelPlan)
    (hTenantOnly : TenantOnlyPred p) :
    eval (.filter p (.mapPayload f r)) = eval (.mapPayload f (.filter p r)) := by
  simp only [eval]
  apply list_filter_map_comm p p (Row.withMappedPayload f)
  intro row
  exact hTenantOnly (Row.withMappedPayload f row) row rfl

/-- Recursive algebraic optimizer pass applying filter fusion and filter pushdown over `union`. -/
def optimize : RelPlan → RelPlan
  | .scan table => .scan table
  | .union r₁ r₂ => .union (optimize r₁) (optimize r₂)
  | .mapPayload f r => .mapPayload f (optimize r)
  | .equiJoin r₁ r₂ => .equiJoin (optimize r₁) (optimize r₂)
  | .filter p r =>
    match optimize r with
    | .filter q r'  => .filter (fun x => p x && q x) r'
    | .union r₁ r₂  => .union (.filter p r₁) (.filter p r₂)
    | r'            => .filter p r'

/-- End-to-end soundness of the recursive optimizer pass `optimize`. -/
theorem optimize_sound (q : RelPlan) : eval (optimize q) = eval q := by
  induction q with
  | scan table => rfl
  | union r₁ r₂ ih₁ ih₂ =>
    simp [optimize, eval, ih₁, ih₂]
  | mapPayload f r ih =>
    simp [optimize, eval, ih]
  | equiJoin r₁ r₂ ih₁ ih₂ =>
    simp [optimize, eval, ih₁, ih₂]
  | filter p r ih =>
    simp only [optimize]
    cases hopt : optimize r with
    | scan table =>
      have h : eval (.scan table) = eval r := hopt ▸ ih
      simp only [eval] at h ⊢
      rw [h]
    | filter q r' =>
      have h : eval (.filter q r') = eval r := hopt ▸ ih
      rw [← filter_fusion_sound p q r']
      simp only [eval] at h ⊢
      rw [h]
    | union r₁ r₂ =>
      have h : eval (.union r₁ r₂) = eval r := hopt ▸ ih
      rw [← filter_pushdown_union_sound p r₁ r₂]
      simp only [eval] at h ⊢
      rw [h]
    | mapPayload f r' =>
      have h : eval (.mapPayload f r') = eval r := hopt ▸ ih
      simp only [eval] at h ⊢
      rw [h]
    | equiJoin r₁ r₂ =>
      have h : eval (.equiJoin r₁ r₂) = eval r := hopt ▸ ih
      simp only [eval] at h ⊢
      rw [h]

/-! ## 6. Compile-Time Multi-Tenant RLS Isolation & Completeness Theorems -/

/--
**Main Multi-Tenant RLS Isolation Theorem**:
For ANY query plan `q`, ANY tenant `t`, and ANY row `row ∈ eval (injectRls t q)`,
`row.tenantId = t`. Cross-tenant IDOR data leakage is mathematically impossible.
-/
theorem rls_tenant_isolation (t : Nat) (q : RelPlan) :
    ∀ row ∈ eval (injectRls t q), row.tenantId = t := by
  induction q with
  | scan table =>
    intro row hmem
    simp only [injectRls, eval, List.mem_filter, tenantPred, beq_iff_eq] at hmem
    exact hmem.2
  | filter p r ih =>
    intro row hmem
    simp only [injectRls, eval, List.mem_filter] at hmem
    exact ih row hmem.1
  | union r₁ r₂ ih₁ ih₂ =>
    intro row hmem
    simp only [injectRls, eval, List.mem_append] at hmem
    cases hmem with
    | inl h₁ => exact ih₁ row h₁
    | inr h₂ => exact ih₂ row h₂
  | mapPayload f r ih =>
    intro row hmem
    simp only [injectRls, eval, List.mem_map] at hmem
    rcases hmem with ⟨orig, horig, rfl⟩
    exact ih orig horig
  | equiJoin r₁ r₂ ih₁ _ =>
    intro row hmem
    simp only [injectRls, eval, joinRows, List.mem_flatMap, List.mem_map, List.mem_filter] at hmem
    rcases hmem with ⟨a, ha, b, _, rfl⟩
    exact ih₁ a ha

/-- Direct corollary: no row belonging to any other tenant `t' ≠ t` can leak. -/
theorem rls_no_cross_tenant_leakage (t : Nat) (q : RelPlan) (row : Row)
    (hne : row.tenantId ≠ t) : row ∉ eval (injectRls t q) := by
  intro hmem
  exact hne (rls_tenant_isolation t q row hmem)

/-- Running the algebraic optimizer after `injectRls` preserves multi-tenant isolation. -/
theorem rls_optimize_tenant_isolation (t : Nat) (q : RelPlan) :
    ∀ row ∈ eval (optimize (injectRls t q)), row.tenantId = t := by
  intro row hmem
  rw [optimize_sound] at hmem
  exact rls_tenant_isolation t q row hmem

/-- Idempotence of compile-time RLS injection: injecting `t` twice equals injecting once. -/
theorem rls_idempotent (t : Nat) (q : RelPlan) :
    eval (injectRls t (injectRls t q)) = eval (injectRls t q) := by
  induction q with
  | scan table =>
    simp only [injectRls, eval]
    exact list_filter_idempotent (tenantPred t) table
  | filter p r ih =>
    simp only [injectRls, eval, ih]
  | union r₁ r₂ ih₁ ih₂ =>
    simp only [injectRls, eval, ih₁, ih₂]
  | mapPayload f r ih =>
    simp only [injectRls, eval, ih]
  | equiJoin r₁ r₂ ih₁ ih₂ =>
    simp only [injectRls, eval, ih₁, ih₂]

/-- Completeness on base scans: `injectRls t` retains every row belonging to tenant `t`. -/
theorem rls_preserves_own_tenant_rows (t : Nat) (table : List Row) (row : Row)
    (hmem : row ∈ table) (hown : row.tenantId = t) :
    row ∈ eval (injectRls t (.scan table)) := by
  simp only [injectRls, eval, List.mem_filter, tenantPred, beq_iff_eq]
  exact ⟨hmem, hown⟩

/-- Exact characterization of base scan membership under `injectRls t`. -/
theorem rls_scan_mem_iff (t : Nat) (table : List Row) (row : Row) :
    row ∈ eval (injectRls t (.scan table)) ↔ row ∈ table ∧ row.tenantId = t := by
  simp only [injectRls, eval, List.mem_filter, tenantPred, beq_iff_eq]

/-! ## 7. Axiom Audit -/

#print axioms filter_fusion_sound
#print axioms filter_comm_sound
#print axioms filter_pushdown_union_sound
#print axioms filter_pushdown_mapPayload_sound
#print axioms optimize_sound
#print axioms rls_tenant_isolation
#print axioms rls_no_cross_tenant_leakage
#print axioms rls_optimize_tenant_isolation
#print axioms rls_idempotent
#print axioms rls_preserves_own_tenant_rows
#print axioms rls_scan_mem_iff

end Gift.RelPlan
