-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M3) @spec(SPEC-M4) @discipline(TypeTheoryAndPL) @axis(TypeAndEffectSoundness)
/-
  Gift11_CoherenceOrphanRuleAndWire.lean
  --------------------------------------
  Complete, self-contained Lean 4.36.0 formalization (pure Lean 4 core, zero Mathlib,
  zero `sorry`, zero custom `axiom`, zero `admit`) covering:

  Part 1: Ordered Covered-Type Coherence & Orphan Rule (Zero Overlapping Impls)
          (Gift Doc 74 / RFC-2451 ordered covered-type scan + acyclic module DAG)
  Part 2: GFCBOR1 Canonical Serialization & Injectivity
          (Gift Doc 82 — deterministic length-prefixed canonical framing)
  Part 3: Wire-Tag Schema Evolution Soundness
          (Gift Doc 85 — monotonic tags, permanent tombstones, backward/forward compat)
-/

namespace Gift11

-- ============================================================================
-- PART 1: ORDERED COVERED-TYPE COHERENCE & ORPHAN RULE (ZERO OVERLAPPING IMPLS)
-- ============================================================================

section Coherence

/-- Module identifier (crate / compilation unit). -/
abbrev ModId := Nat

/-- Trait identifier. -/
abbrev TraitId := Nat

/-- Type constructor identifier. -/
abbrev TypeId := Nat

/--
  Module ownership & dependency environment across separately compiled modules.
  - `traitOwner t` is the unique module that defines trait `t`.
  - `typeOwner ty` is the unique module that defines type constructor `ty`.
  - `dep m₁ m₂` means module `m₁` can see / depends on module `m₂` (reflexive,
    transitive, and antisymmetric because the module dependency graph is a DAG).
-/
structure ModuleGraph where
  traitOwner   : TraitId → ModId
  typeOwner    : TypeId → ModId
  dep          : ModId → ModId → Prop
  dep_refl     : ∀ m, dep m m
  dep_trans    : ∀ a b c, dep a b → dep b c → dep a c
  dep_antisymm : ∀ a b, dep a b → dep b a → a = b

/--
  An `impl Trait for Type` declaration residing in module `declMod`.
  `implBodyId` represents the concrete implementation body/dispatch table.
-/
structure ImplDecl where
  declMod      : ModId
  traitId      : TraitId
  targetTypeId : TypeId
  implBodyId   : Nat
  deriving DecidableEq, Repr

/--
  Orphan rule for single-target impls:
  An impl of `(traitId, targetTypeId)` in `declMod` is permitted only if:
  1. Visibility: `declMod` depends on (can name) both `traitOwner traitId`
     and `typeOwner targetTypeId`.
  2. Orphan condition: `declMod` owns either the trait OR the target type
     (i.e. a foreign trait may only be implemented for a local type).
-/
def OrphanValid (G : ModuleGraph) (d : ImplDecl) : Prop :=
  G.dep d.declMod (G.traitOwner d.traitId) ∧
  G.dep d.declMod (G.typeOwner d.targetTypeId) ∧
  (d.declMod = G.traitOwner d.traitId ∨ d.declMod = G.typeOwner d.targetTypeId)

/--
  Local coherence (per-module uniqueness checked during separate compilation):
  Within any single module, at most one impl may be declared for a given
  `(traitId, targetTypeId)` pair.
-/
def LocalCoherent (impls : List ImplDecl) : Prop :=
  ∀ d₁ ∈ impls, ∀ d₂ ∈ impls,
    d₁.declMod = d₂.declMod →
    d₁.traitId = d₂.traitId →
    d₁.targetTypeId = d₂.targetTypeId →
    d₁ = d₂

/--
  **Theorem (Global Coherence via Orphan Rule)**:
  Across the entire universe of separately compiled modules in an acyclic
  module graph `G`, any two orphan-valid impls for the same `(traitId, targetTypeId)`
  MUST originate from the exact same defining module (`d₁.declMod = d₂.declMod`).
  Zero cross-crate overlap is possible.
-/
theorem orphan_rule_global_coherence
    (G : ModuleGraph)
    (d₁ d₂ : ImplDecl)
    (h₁ : OrphanValid G d₁)
    (h₂ : OrphanValid G d₂)
    (htrait : d₁.traitId = d₂.traitId)
    (htype  : d₁.targetTypeId = d₂.targetTypeId) :
    d₁.declMod = d₂.declMod := by
  rcases h₁ with ⟨h1_dep_tr, h1_dep_ty, h1_own⟩
  rcases h₂ with ⟨h2_dep_tr, h2_dep_ty, h2_own⟩
  rw [← htrait] at h2_dep_tr h2_own
  rw [← htype]  at h2_dep_ty h2_own
  rcases h1_own with h1_tr | h1_ty
  · rcases h2_own with h2_tr | h2_ty
    · rw [h1_tr, h2_tr]
    · have h12 : G.dep d₁.declMod d₂.declMod := by
        rw [h2_ty]; exact h1_dep_ty
      have h21 : G.dep d₂.declMod d₁.declMod := by
        rw [h1_tr]; exact h2_dep_tr
      exact G.dep_antisymm d₁.declMod d₂.declMod h12 h21
  · rcases h2_own with h2_tr | h2_ty
    · have h12 : G.dep d₁.declMod d₂.declMod := by
        rw [h2_tr]; exact h1_dep_tr
      have h21 : G.dep d₂.declMod d₁.declMod := by
        rw [h1_ty]; exact h2_dep_ty
      exact G.dep_antisymm d₁.declMod d₂.declMod h12 h21
    · rw [h1_ty, h2_ty]

/--
  **Corollary (Global Impl Uniqueness / Zero Overlapping Impls)**:
  Combining `orphan_rule_global_coherence` with per-module `LocalCoherent`
  guarantees that any two valid impls in the global program targeting the
  same `(traitId, targetTypeId)` are identical (`d₁ = d₂`).
-/
theorem global_impl_uniqueness
    (G : ModuleGraph)
    (impls : List ImplDecl)
    (hValid : ∀ d ∈ impls, OrphanValid G d)
    (hLocal : LocalCoherent impls)
    (d₁ d₂ : ImplDecl)
    (hm₁ : d₁ ∈ impls)
    (hm₂ : d₂ ∈ impls)
    (htrait : d₁.traitId = d₂.traitId)
    (htype  : d₁.targetTypeId = d₂.targetTypeId) :
    d₁ = d₂ := by
  have hMod : d₁.declMod = d₂.declMod :=
    orphan_rule_global_coherence G d₁ d₂ (hValid d₁ hm₁) (hValid d₂ hm₂) htrait htype
  exact hLocal d₁ hm₁ d₂ hm₂ hMod htrait htype

/--
  Generalized multi-parameter impl declaration for RFC-2451 Ordered Covered-Type
  coherence: `impl Trait<T₀, T₁, ..., Tₙ>` declared in `declMod`.
-/
structure MultiImplDecl where
  declMod    : ModId
  traitId    : TraitId
  typeArgs   : List TypeId
  implBodyId : Nat
  deriving DecidableEq, Repr

/--
  Ordered covered-type scan predicate (RFC-2451):
  Either `declMod` owns the trait, or there is a covered local type in `typeArgs`
  owned by `declMod`, while `declMod` can see the trait and every type argument.
-/
def OrderedCoveredValid (G : ModuleGraph) (d : MultiImplDecl) : Prop :=
  G.dep d.declMod (G.traitOwner d.traitId) ∧
  (∀ ty ∈ d.typeArgs, G.dep d.declMod (G.typeOwner ty)) ∧
  (d.declMod = G.traitOwner d.traitId ∨ ∃ ty ∈ d.typeArgs, d.declMod = G.typeOwner ty)

/--
  **Theorem (Ordered Covered-Type Global Coherence for Multi-Parameter Traits)**:
  Any two `OrderedCoveredValid` multi-parameter impls for the same
  `(traitId, typeArgs)` across separately compiled modules MUST originate
  from the same defining module.
-/
theorem ordered_covered_type_coherence
    (G : ModuleGraph)
    (d₁ d₂ : MultiImplDecl)
    (h₁ : OrderedCoveredValid G d₁)
    (h₂ : OrderedCoveredValid G d₂)
    (htrait : d₁.traitId = d₂.traitId)
    (hargs  : d₁.typeArgs = d₂.typeArgs) :
    d₁.declMod = d₂.declMod := by
  rcases h₁ with ⟨h1_tr, h1_args, h1_own⟩
  rcases h₂ with ⟨h2_tr, h2_args, h2_own⟩
  rw [← htrait] at h2_tr h2_own
  rw [← hargs]  at h2_args h2_own
  have h12 : G.dep d₁.declMod d₂.declMod := by
    rcases h2_own with h2_eq | ⟨ty, hty, h2_eq⟩
    · rw [h2_eq]; exact h1_tr
    · rw [h2_eq]; exact h1_args ty hty
  have h21 : G.dep d₂.declMod d₁.declMod := by
    rcases h1_own with h1_eq | ⟨ty, hty, h1_eq⟩
    · rw [h1_eq]; exact h2_tr
    · rw [h1_eq]; exact h2_args ty hty
  exact G.dep_antisymm d₁.declMod d₂.declMod h12 h21

end Coherence

-- ============================================================================
-- PART 2: GFCBOR1 CANONICAL SERIALIZATION & INJECTIVITY
-- ============================================================================

section GFCBOR1

/-- Structured wire values in GFCBOR1. -/
inductive WireVal where
  | wInt   : Int → WireVal
  | wBool  : Bool → WireVal
  | wBytes : List UInt8 → WireVal
  | wSeq   : List WireVal → WireVal
  deriving Repr

/--
  Canonical unsigned LEB128 encoding for arbitrary-precision `Nat`.
  Produces minimal-length byte sequences (no overlong trailing zero bytes).
-/
def encodeNat (n : Nat) : List UInt8 :=
  if _h : n < 128 then
    [UInt8.ofNat n]
  else
    UInt8.ofNat (128 + n % 128) :: encodeNat (n / 128)
termination_by n
decreasing_by omega

/--
  Canonical unsigned LEB128 decoder.
  Rejects non-canonical overlong encodings (`hi = 0` after a continuation byte).
-/
def decodeNat : List UInt8 → Option (Nat × List UInt8)
  | [] => none
  | b :: rest =>
    let v := b.toNat
    if v < 128 then
      some (v, rest)
    else
      match decodeNat rest with
      | none => none
      | some (hi, rem) =>
        if hi == 0 then none
        else some ((v - 128) + 128 * hi, rem)

private theorem uint8_ofNat_toNat_lt256 (n : Nat) (h : n < 256) :
    (UInt8.ofNat n).toNat = n :=
  UInt8.toNat_ofNat_of_lt h

theorem encodeNat_length_pos (n : Nat) : 1 ≤ (encodeNat n).length := by
  unfold encodeNat
  split
  · simp
  · simp

theorem decodeNat_encodeNat (n : Nat) (rest : List UInt8) :
    decodeNat (encodeNat n ++ rest) = some (n, rest) := by
  unfold encodeNat
  split
  · rename_i hlt
    simp only [List.singleton_append, decodeNat]
    have hto : (UInt8.ofNat n).toNat = n := uint8_ofNat_toNat_lt256 n (by omega)
    rw [hto]
    simp [hlt]
  · rename_i hge
    simp only [List.cons_append, decodeNat]
    have hlt256 : 128 + n % 128 < 256 := by omega
    have hto : (UInt8.ofNat (128 + n % 128)).toNat = 128 + n % 128 :=
      uint8_ofNat_toNat_lt256 (128 + n % 128) hlt256
    rw [hto]
    have hnotlt : ¬ (128 + n % 128 < 128) := by omega
    simp only [hnotlt, ↓reduceIte]
    have ih := decodeNat_encodeNat (n / 128) rest
    rw [ih]
    have hdiv_pos : n / 128 ≠ 0 := by omega
    have hbeq : (n / 128 == 0) = false := beq_false_of_ne hdiv_pos
    simp only [hbeq, Bool.false_eq_true, ↓reduceIte]
    have hmath : 128 + n % 128 - 128 + 128 * (n / 128) = n := by omega
    rw [hmath]
termination_by n
decreasing_by omega

/-- Major type tags for GFCBOR1 canonical framing. -/
def tagBoolFalse : UInt8 := 0
def tagBoolTrue  : UInt8 := 1
def tagIntPos    : UInt8 := 2
def tagIntNeg    : UInt8 := 3
def tagBytes     : UInt8 := 4
def tagSeq       : UInt8 := 5

-- Deterministic, length-prefixed canonical GFCBOR1 encoder.
mutual
  /-- Encode a `WireVal` into canonical length-prefixed GFCBOR1 bytes. -/
  def encode : WireVal → List UInt8
    | .wBool false        => [tagBoolFalse]
    | .wBool true         => [tagBoolTrue]
    | .wInt (.ofNat n)    => tagIntPos :: encodeNat n
    | .wInt (.negSucc n)  => tagIntNeg :: encodeNat n
    | .wBytes bs          => tagBytes :: (encodeNat bs.length ++ bs)
    | .wSeq vs            => tagSeq :: (encodeNat vs.length ++ encodeList vs)

  /-- Concatenate canonical encodings of a sequence of `WireVal` elements. -/
  def encodeList : List WireVal → List UInt8
    | []      => []
    | v :: vs => encode v ++ encodeList vs
end

-- Nesting depth of a `WireVal` (strictly bounded by `(encode v).length`).
mutual
  /-- Nesting depth of a `WireVal`. -/
  def wireDepth : WireVal → Nat
    | .wBool _  => 1
    | .wInt _   => 1
    | .wBytes _ => 1
    | .wSeq vs  => 1 + listMaxDepth vs

  /-- Maximum nesting depth across a list of `WireVal`. -/
  def listMaxDepth : List WireVal → Nat
    | []      => 0
    | v :: vs => max (wireDepth v) (listMaxDepth vs)
end

mutual
  theorem wireDepth_le_encode_length (v : WireVal) :
      wireDepth v ≤ (encode v).length := by
    match v with
    | .wBool false => simp [wireDepth, encode]
    | .wBool true  => simp [wireDepth, encode]
    | .wInt (.ofNat n) =>
      simp [wireDepth, encode]
    | .wInt (.negSucc n) =>
      simp [wireDepth, encode]
    | .wBytes bs =>
      simp [wireDepth, encode]
    | .wSeq vs =>
      simp only [wireDepth, encode, List.length_cons, List.length_append]
      have h1 := listMaxDepth_le_encodeList_length vs
      have h2 := encodeNat_length_pos vs.length
      omega

  theorem listMaxDepth_le_encodeList_length (vs : List WireVal) :
      listMaxDepth vs ≤ (encodeList vs).length := by
    match vs with
    | [] => simp [listMaxDepth, encodeList]
    | v :: rest =>
      simp only [listMaxDepth, encodeList, List.length_append]
      have h1 := wireDepth_le_encode_length v
      have h2 := listMaxDepth_le_encodeList_length rest
      omega
end

-- Fuel-bounded canonical GFCBOR1 decoder (fuel bounds nesting depth).
mutual
  /-- Decode a single `WireVal` and return remaining unconsumed bytes. -/
  def decodeWireFuel : Nat → List UInt8 → Option (WireVal × List UInt8)
    | 0, _ => none
    | fuel + 1, bytes =>
      match bytes with
      | [] => none
      | tag :: rest =>
        if tag == tagBoolFalse then
          some (.wBool false, rest)
        else if tag == tagBoolTrue then
          some (.wBool true, rest)
        else if tag == tagIntPos then
          match decodeNat rest with
          | some (n, rem) => some (.wInt (.ofNat n), rem)
          | none => none
        else if tag == tagIntNeg then
          match decodeNat rest with
          | some (n, rem) => some (.wInt (.negSucc n), rem)
          | none => none
        else if tag == tagBytes then
          match decodeNat rest with
          | some (len, rem) =>
            if rem.length < len then none
            else some (.wBytes (rem.take len), rem.drop len)
          | none => none
        else if tag == tagSeq then
          match decodeNat rest with
          | some (count, rem) =>
            match decodeSeqFuel fuel count rem with
            | some (vs, rem') => some (.wSeq vs, rem')
            | none => none
          | none => none
        else
          none

  /-- Decode exactly `count` consecutive `WireVal` elements. -/
  def decodeSeqFuel : Nat → Nat → List UInt8 → Option (List WireVal × List UInt8)
    | _, 0, bytes => some ([], bytes)
    | fuel, count + 1, bytes =>
      match decodeWireFuel fuel bytes with
      | none => none
      | some (v, rem) =>
        match decodeSeqFuel fuel count rem with
        | none => none
        | some (vs, rem') => some (v :: vs, rem')
end

/-- Top-level GFCBOR1 canonical decoder: requires exact consumption of all bytes. -/
def decode (bytes : List UInt8) : Option WireVal :=
  match decodeWireFuel bytes.length bytes with
  | some (v, []) => some v
  | _ => none

mutual
  theorem decodeWireFuel_encode (v : WireVal) (rest : List UInt8) (fuel : Nat)
      (hfuel : wireDepth v ≤ fuel) :
      decodeWireFuel fuel (encode v ++ rest) = some (v, rest) := by
    match fuel with
    | 0 =>
      cases v <;> simp [wireDepth] at hfuel
    | fuel' + 1 =>
      match v with
      | .wBool false =>
        simp [encode, decodeWireFuel, tagBoolFalse]
      | .wBool true =>
        simp [encode, decodeWireFuel, tagBoolFalse, tagBoolTrue]
      | .wInt (.ofNat n) =>
        simp only [encode, List.cons_append, decodeWireFuel,
          tagBoolFalse, tagBoolTrue, tagIntPos,
          beq_self_eq_true, ↓reduceIte]
        simp [decodeNat_encodeNat]
      | .wInt (.negSucc n) =>
        simp only [encode, List.cons_append, decodeWireFuel,
          tagBoolFalse, tagBoolTrue, tagIntPos, tagIntNeg,
          beq_self_eq_true, ↓reduceIte]
        simp [decodeNat_encodeNat]
      | .wBytes bs =>
        simp only [encode, List.cons_append, List.append_assoc, decodeWireFuel,
          tagBoolFalse, tagBoolTrue, tagIntPos, tagIntNeg, tagBytes,
          beq_self_eq_true, ↓reduceIte]
        have h0 : ((4 : UInt8) == 0) = false := by decide
        have h1 : ((4 : UInt8) == 1) = false := by decide
        have h2 : ((4 : UInt8) == 2) = false := by decide
        have h3 : ((4 : UInt8) == 3) = false := by decide
        simp only [h0, h1, h2, h3, Bool.false_eq_true, ↓reduceIte, decodeNat_encodeNat]
        simp
      | .wSeq vs =>
        simp only [wireDepth] at hfuel
        have hfuel' : listMaxDepth vs ≤ fuel' := by omega
        simp only [encode, List.cons_append, List.append_assoc, decodeWireFuel,
          tagBoolFalse, tagBoolTrue, tagIntPos, tagIntNeg, tagBytes, tagSeq,
          beq_self_eq_true, ↓reduceIte]
        have h0 : ((5 : UInt8) == 0) = false := by decide
        have h1 : ((5 : UInt8) == 1) = false := by decide
        have h2 : ((5 : UInt8) == 2) = false := by decide
        have h3 : ((5 : UInt8) == 3) = false := by decide
        have h4 : ((5 : UInt8) == 4) = false := by decide
        simp only [h0, h1, h2, h3, h4, Bool.false_eq_true, ↓reduceIte, decodeNat_encodeNat]
        rw [decodeSeqFuel_encode vs rest fuel' hfuel']

  theorem decodeSeqFuel_encode (vs : List WireVal) (rest : List UInt8) (fuel : Nat)
      (hfuel : listMaxDepth vs ≤ fuel) :
      decodeSeqFuel fuel vs.length (encodeList vs ++ rest) = some (vs, rest) := by
    match vs with
    | [] =>
      simp [encodeList, decodeSeqFuel]
    | v :: tail =>
      simp only [listMaxDepth] at hfuel
      have hv : wireDepth v ≤ fuel := by omega
      have ht : listMaxDepth tail ≤ fuel := by omega
      simp only [List.length_cons, encodeList, List.append_assoc, decodeSeqFuel]
      rw [decodeWireFuel_encode v (encodeList tail ++ rest) fuel hv]
      dsimp only
      rw [decodeSeqFuel_encode tail rest fuel ht]
end

/--
  **Theorem (GFCBOR1 Roundtrip)**:
  Decoding the canonical encoding of any `WireVal` recovers `v` exactly.
-/
theorem gfcbor1_roundtrip (v : WireVal) : decode (encode v) = some v := by
  unfold decode
  have h := decodeWireFuel_encode v [] (encode v).length (wireDepth_le_encode_length v)
  rw [List.append_nil] at h
  rw [h]

/--
  **Theorem (GFCBOR1 Canonical Injectivity)**:
  Canonical representation uniqueness: equal GFCBOR1 encodings imply equal values.
-/
theorem gfcbor1_injective (v₁ v₂ : WireVal) (h : encode v₁ = encode v₂) : v₁ = v₂ := by
  have h1 := gfcbor1_roundtrip v₁
  have h2 := gfcbor1_roundtrip v₂
  rw [h] at h1
  rw [h1] at h2
  injection h2

/--
  **Theorem (GFCBOR1 Prefix-Free Self-Delimiting Framing)**:
  Concatenated canonical encodings are uniquely parseable without external delimiters.
-/
theorem gfcbor1_prefix_free (v₁ v₂ : WireVal) (r₁ r₂ : List UInt8)
    (h : encode v₁ ++ r₁ = encode v₂ ++ r₂) : v₁ = v₂ ∧ r₁ = r₂ := by
  let fuel := max (wireDepth v₁) (wireDepth v₂)
  have h1 := decodeWireFuel_encode v₁ r₁ fuel (Nat.le_max_left _ _)
  have h2 := decodeWireFuel_encode v₂ r₂ fuel (Nat.le_max_right _ _)
  rw [h] at h1
  rw [h1] at h2
  injection h2 with hpair
  exact Prod.mk.inj hpair

end GFCBOR1

-- ============================================================================
-- PART 3: WIRE-TAG SCHEMA EVOLUTION SOUNDNESS
-- ============================================================================

section SchemaEvolution

/-- A field definition in a versioned Gift wire-tag record schema. -/
structure FieldDef where
  tag        : Nat
  name       : String
  isOptional : Bool
  deriving DecidableEq, Repr

/--
  A versioned wire-tag record schema with:
  - `fields`: active fields with monotonically assigned numeric tags
  - `tombstones`: permanently retired tags that may never be reused
  - `maxTag`: high-water mark of all tags ever allocated (active or tombstoned)
-/
structure RecordSchema where
  fields     : List FieldDef
  tombstones : List Nat
  maxTag     : Nat
  deriving DecidableEq, Repr

/-- Active field tags of a record schema. -/
def RecordSchema.activeTags (s : RecordSchema) : List Nat :=
  s.fields.map (·.tag)

/--
  Well-formedness invariant for a versioned wire-tag schema:
  1. `tombstoneDisjoint`: every tombstoned tag is disjoint from active tags.
  2. `activeBounded`: every active tag is `≤ maxTag`.
  3. `tombstonesBounded`: every tombstoned tag is `≤ maxTag`.
  4. `activeNodup`: active tags are pairwise distinct.
-/
structure RecordSchema.WellFormed (s : RecordSchema) : Prop where
  tombstoneDisjoint : ∀ t ∈ s.tombstones, t ∉ s.activeTags
  activeBounded     : ∀ t ∈ s.activeTags, t ≤ s.maxTag
  tombstonesBounded : ∀ t ∈ s.tombstones, t ≤ s.maxTag
  activeNodup       : s.activeTags.Nodup

/-- A wire-encoded record: tagged list of GFCBOR1 wire values. -/
abbrev WireRecord := List (Nat × WireVal)

/-- Encode a `WireRecord` as a canonical `WireVal` for GFCBOR1 transport. -/
def encodeWireRecord (rec : WireRecord) : WireVal :=
  .wSeq (rec.map fun (t, v) => .wSeq [.wInt (.ofNat t), v])

/-- Look up the value associated with wire tag `tag` in a `WireRecord`. -/
def lookupTag : WireRecord → Nat → Option WireVal
  | [], _ => none
  | (t, v) :: rest, tag =>
    if t == tag then some v else lookupTag rest tag

/-- Decode a single schema field from a `WireRecord`. -/
def decodeField (rec : WireRecord) (f : FieldDef) : Option (Option WireVal) :=
  match lookupTag rec f.tag with
  | some v => some (some v)
  | none   => if f.isOptional then some none else none

/-- Decode a list of schema fields from a `WireRecord`. -/
def decodeFields : List FieldDef → WireRecord → Option (List (Nat × Option WireVal))
  | [], _ => some []
  | f :: fs, rec =>
    match decodeField rec f with
    | none => none
    | some ov =>
      match decodeFields fs rec with
      | none => none
      | some rest => some ((f.tag, ov) :: rest)

/-- Decode a `WireRecord` according to a `RecordSchema`. -/
def decodeRecord (s : RecordSchema) (rec : WireRecord) : Option (List (Nat × Option WireVal)) :=
  decodeFields s.fields rec

/-- Schema evolution step: append a new optional field with a fresh tag. -/
def RecordSchema.addOptionalField (s : RecordSchema) (newTag : Nat) (name : String) : RecordSchema :=
  { fields     := s.fields ++ [{ tag := newTag, name := name, isOptional := true }]
    tombstones := s.tombstones
    maxTag     := newTag }

/-- Schema evolution step: retire an active tag into permanent tombstones. -/
def RecordSchema.retireTag (s : RecordSchema) (oldTag : Nat) : RecordSchema :=
  { fields     := s.fields.filter (fun f => f.tag != oldTag)
    tombstones := oldTag :: s.tombstones
    maxTag     := s.maxTag }

/-- Helper: `lookupTag` returns `none` if `tag` does not occur in `rec`. -/
theorem lookupTag_none_of_gt (rec : WireRecord) (tag bound : Nat)
    (hrec : ∀ p ∈ rec, p.1 ≤ bound) (hgt : bound < tag) :
    lookupTag rec tag = none := by
  induction rec with
  | nil => rfl
  | cons p rest ih =>
    rcases p with ⟨t, v⟩
    have ht : t ≤ bound := hrec (t, v) (List.mem_cons_self ..)
    have hne : t ≠ tag := by omega
    have hbeq : (t == tag) = false := beq_false_of_ne hne
    simp only [lookupTag, hbeq, Bool.false_eq_true, ↓reduceIte]
    exact ih (fun q hq => hrec q (List.mem_cons_of_mem _ hq))

/-- Helper: appending a pair with a different tag does not alter `lookupTag`. -/
theorem lookupTag_append_ne (rec : WireRecord) (t tag : Nat) (v : WireVal) (hne : t ≠ tag) :
    lookupTag (rec ++ [(t, v)]) tag = lookupTag rec tag := by
  induction rec with
  | nil =>
    have hbeq : (t == tag) = false := beq_false_of_ne hne
    simp [lookupTag, hbeq]
  | cons p rest ih =>
    rcases p with ⟨t', v'⟩
    simp only [List.cons_append, lookupTag]
    split
    · rfl
    · exact ih

/-- Helper: `decodeFields` distributes over list append. -/
theorem decodeFields_append (fs₁ fs₂ : List FieldDef) (rec : WireRecord)
    (out₁ out₂ : List (Nat × Option WireVal))
    (h₁ : decodeFields fs₁ rec = some out₁)
    (h₂ : decodeFields fs₂ rec = some out₂) :
    decodeFields (fs₁ ++ fs₂) rec = some (out₁ ++ out₂) := by
  induction fs₁ generalizing out₁ with
  | nil =>
    simp only [decodeFields, Option.some.injEq] at h₁
    subst h₁
    simpa using h₂
  | cons f rest ih =>
    simp only [decodeFields] at h₁
    cases hdf : decodeField rec f with
    | none => rw [hdf] at h₁; cases h₁
    | some ov =>
      rw [hdf] at h₁
      cases hdr : decodeFields rest rec with
      | none => rw [hdr] at h₁; cases h₁
      | some tailOut =>
        rw [hdr] at h₁
        injection h₁ with hEq
        subst hEq
        simp only [List.cons_append, decodeFields, hdf]
        rw [ih tailOut hdr]

/--
  **Theorem (Tombstone Non-Reuse)**:
  In any well-formed schema `s`, no tombstoned tag can ever be `> s.maxTag`.
  Hence monotonic allocation (`newTag > s.maxTag`) structurally guarantees
  permanent tombstone non-reuse.
-/
theorem tombstone_non_reuse (s : RecordSchema) (hwf : s.WellFormed)
    (newTag : Nat) (hgt : s.maxTag < newTag) :
    newTag ∉ s.tombstones := by
  intro hmem
  have hle := hwf.tombstonesBounded newTag hmem
  omega

/--
  **Theorem (Retiring a Field Preserves Schema Well-Formedness)**:
  Retiring any tag `≤ s.maxTag` into `tombstones` removes it from `activeTags`
  and preserves tombstone disjointness, bounds, and active-tag uniqueness.
-/
theorem schema_retire_preserves_wellformed (s : RecordSchema) (hwf : s.WellFormed)
    (oldTag : Nat) (hle : oldTag ≤ s.maxTag) :
    (s.retireTag oldTag).WellFormed := by
  refine ⟨?_, ?_, ?_, ?_⟩
  · intro t ht hact
    simp only [RecordSchema.retireTag, RecordSchema.activeTags, List.mem_map, List.mem_filter,
      bne_iff_ne, ne_eq] at hact
    rcases hact with ⟨f, ⟨hf_mem, hf_ne⟩, rfl⟩
    simp only [RecordSchema.retireTag, List.mem_cons] at ht
    rcases ht with rfl | ht_old
    · exact hf_ne rfl
    · exact hwf.tombstoneDisjoint f.tag ht_old (List.mem_map_of_mem hf_mem)
  · intro t ht
    simp only [RecordSchema.retireTag, RecordSchema.activeTags, List.mem_map, List.mem_filter] at ht
    rcases ht with ⟨f, ⟨hf_mem, _⟩, rfl⟩
    exact hwf.activeBounded f.tag (List.mem_map_of_mem hf_mem)
  · intro t ht
    simp only [RecordSchema.retireTag, List.mem_cons] at ht
    rcases ht with rfl | ht_old
    · exact hle
    · exact hwf.tombstonesBounded t ht_old
  · simp only [RecordSchema.retireTag, RecordSchema.activeTags]
    have hsub : ((s.fields.filter (fun f => f.tag != oldTag)).map FieldDef.tag).Sublist
        (s.fields.map FieldDef.tag) :=
      List.filter_sublist.map FieldDef.tag
    exact hwf.activeNodup.sublist hsub

/--
  **Theorem (Schema Tombstone Disjointness & Backward-Compatible Decoding Preserved)**:
  Appending a fresh optional field with `newTag > s.maxTag` to a well-formed schema `s`:
  1. Preserves full schema well-formedness (in particular, tombstone disjointness:
     `∀ t ∈ s'.tombstones, t ∉ s'.activeTags`, plus uniqueness and `maxTag` bounds).
  2. Preserves backward-compatible decoding of every old wire record `rec`
     whose tags are `≤ s.maxTag`: every existing field decodes identically and
     the new optional field decodes to `none`.
-/
theorem schema_tombstone_disjoint_preserved
    (s : RecordSchema) (hwf : s.WellFormed)
    (newTag : Nat) (name : String) (hgt : s.maxTag < newTag) :
    let s' := s.addOptionalField newTag name
    s'.WellFormed ∧
    (∀ t ∈ s'.tombstones, t ∉ s'.activeTags) ∧
    (∀ (rec : WireRecord) (oldOut : List (Nat × Option WireVal)),
      (∀ p ∈ rec, p.1 ≤ s.maxTag) →
      decodeRecord s rec = some oldOut →
      decodeRecord s' rec = some (oldOut ++ [(newTag, none)])) := by
  have hwf' : (s.addOptionalField newTag name).WellFormed := by
    refine ⟨?_, ?_, ?_, ?_⟩
    · intro t ht hact
      simp only [RecordSchema.addOptionalField, RecordSchema.activeTags, List.map_append,
        List.map_cons, List.map_nil, List.mem_append, List.mem_singleton] at hact
      rcases hact with h_old | h_eq
      · exact hwf.tombstoneDisjoint t ht h_old
      · have hle := hwf.tombstonesBounded t ht
        omega
    · intro t ht
      simp only [RecordSchema.addOptionalField, RecordSchema.activeTags, List.map_append,
        List.map_cons, List.map_nil, List.mem_append, List.mem_singleton] at ht
      simp only [RecordSchema.addOptionalField]
      rcases ht with h_old | h_eq
      · have hle := hwf.activeBounded t h_old
        omega
      · omega
    · intro t ht
      simp only [RecordSchema.addOptionalField] at ht ⊢
      have hle := hwf.tombstonesBounded t ht
      omega
    · simp only [RecordSchema.addOptionalField, RecordSchema.activeTags, List.map_append,
        List.map_cons, List.map_nil]
      rw [List.nodup_append]
      refine ⟨hwf.activeNodup, by simp, ?_⟩
      intro a ha b hb
      simp only [List.mem_singleton] at hb
      have hle := hwf.activeBounded a ha
      omega
  refine ⟨hwf', hwf'.tombstoneDisjoint, ?_⟩
  intro rec oldOut hrec hdec
  unfold decodeRecord RecordSchema.addOptionalField
  have hnew : decodeFields [{ tag := newTag, name := name, isOptional := true }] rec =
      some [(newTag, none)] := by
    simp only [decodeFields, decodeField]
    rw [lookupTag_none_of_gt rec newTag s.maxTag hrec hgt]
    rfl
  exact decodeFields_append s.fields [{ tag := newTag, name := name, isOptional := true }]
    rec oldOut [(newTag, none)] hdec hnew

/--
  **Theorem (Forward-Compatible Decoding of Newly Added Tags)**:
  An older reader running schema `s` (where all active tags are `≤ s.maxTag`)
  silently ignores a newly added trailing field with `newTag > s.maxTag` and
  decodes every existing field identically.
-/
theorem schema_forward_compat_decode
    (s : RecordSchema) (hwf : s.WellFormed)
    (newTag : Nat) (hgt : s.maxTag < newTag)
    (rec : WireRecord) (v : WireVal) :
    decodeRecord s (rec ++ [(newTag, v)]) = decodeRecord s rec := by
  unfold decodeRecord
  have haux : ∀ fs : List FieldDef,
      (∀ f ∈ fs, f.tag ≤ s.maxTag) →
      decodeFields fs (rec ++ [(newTag, v)]) = decodeFields fs rec := by
    intro fs hfs
    induction fs with
    | nil => rfl
    | cons f rest ih =>
      have hf : f.tag ≤ s.maxTag := hfs f (List.mem_cons_self ..)
      have hne : newTag ≠ f.tag := by omega
      simp only [decodeFields, decodeField, lookupTag_append_ne rec newTag f.tag v hne]
      rw [ih (fun g hg => hfs g (List.mem_cons_of_mem _ hg))]
  exact haux s.fields (fun f hf => hwf.activeBounded f.tag (List.mem_map_of_mem hf))

end SchemaEvolution

end Gift11

-- ============================================================================
-- AXIOM AUDIT FOR ALL MAJOR THEOREMS
-- ============================================================================

#print axioms Gift11.orphan_rule_global_coherence
#print axioms Gift11.global_impl_uniqueness
#print axioms Gift11.ordered_covered_type_coherence
#print axioms Gift11.gfcbor1_roundtrip
#print axioms Gift11.gfcbor1_injective
#print axioms Gift11.gfcbor1_prefix_free
#print axioms Gift11.tombstone_non_reuse
#print axioms Gift11.schema_retire_preserves_wellformed
#print axioms Gift11.schema_tombstone_disjoint_preserved
#print axioms Gift11.schema_forward_compat_decode
