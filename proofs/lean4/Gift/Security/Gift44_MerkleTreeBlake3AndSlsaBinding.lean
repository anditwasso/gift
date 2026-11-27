-- SPDX-License-Identifier: MPL-2.0
-- @spec(SPEC-M5) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
/-
  Gift44_MerkleTreeBlake3AndSlsaBinding.lean
  ==============================================================================
  Pure Unified Gift — Mechanized Formal Verification
  Module 44: Merkle Tree Cryptographic Inclusion Proof Soundness &
             SLSA L4 / GFCAS2 Content-Addressed Binding

  Pure Lean 4.36.0 core (no Mathlib, zero sorry, zero custom axioms, zero admit).

  Contents:
    1. Domain-Separated Cryptographic Hash Model (BLAKE3 leaf/node separation)
       and explicit `CollisionResistant` hypothesis.
    2. Binary Merkle Tree (`MTree`), `rootHash`, and `merkle_root_binding`.
    3. Inclusion Proofs (`PathStep`, `MerkleProof`, `proofDirs`, `computeRoot`,
       `verifyProof`, `lookupPath`, `generateProof`).
    4. Completeness (`merkle_proof_complete`, `merkle_proof_verify_complete`),
       Path-Soundness (`merkle_proof_sound`, `merkle_proof_verify_sound`,
       `merkle_proof_sound_and_unique`), and Full Tree-Membership Soundness
       (`merkle_proof_sound_against_tree`).
    5. Tamper Detection (`merkle_tamper_rejected`, `merkle_update_changes_root`).
    6. SLSA L4 Provenance & GFCAS2 Content-Addressed Binding
       (`SlsaProvenance`, `slsa_provenance_binding`, `slsa_artifact_inclusion_sound`,
       `gfcas2_cas_binding`).
    7. Concrete kernel-checked witness test & `#print axioms` audit.
-/

namespace Gift44

/-! ## Section 1: Domain-Separated Cryptographic Hash Model (BLAKE3 / GFCAS2) -/

/--
  Explicit cryptographic collision-resistance and domain-separation hypothesis
  modeling BLAKE3 / GFCAS2 hashing (`0x00 || leaf` vs `0x01 || left || right`):
  * `leaf_inj`: leaf hash is injective (no two distinct leaves collide).
  * `node_inj`: internal node hash is injective in both children.
  * `domain_sep`: leaf hashes and internal node hashes occupy disjoint ranges,
    preventing second-preimage / leaf-node confusion attacks.
-/
structure CollisionResistant {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash) : Prop where
  leaf_inj : ∀ {x y : Data}, hashLeaf x = hashLeaf y → x = y
  node_inj : ∀ {a b c d : Hash}, hashNode a b = hashNode c d → a = c ∧ b = d
  domain_sep : ∀ (x : Data) (a b : Hash), hashLeaf x ≠ hashNode a b

theorem CollisionResistant.domain_sep_symm {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    (a b : Hash) (x : Data) :
    hashNode a b ≠ hashLeaf x :=
  fun h => hCR.domain_sep x a b h.symm

/-! ## Section 2: Binary Merkle Tree & Root Hash Binding -/

/-- Binary Merkle tree parameterized over arbitrary leaf payload type `Data`. -/
inductive MTree (Data : Type) : Type where
  | leaf (d : Data) : MTree Data
  | node (l r : MTree Data) : MTree Data
  deriving Repr, DecidableEq

/-- Domain-separated Merkle root hash computation. -/
def rootHash {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash) :
    MTree Data → Hash
  | .leaf d   => hashLeaf d
  | .node l r => hashNode (rootHash hashLeaf hashNode l) (rootHash hashLeaf hashNode r)

/--
  **Merkle Root Binding Theorem (`merkle_root_binding`)**:
  Under `CollisionResistant hashLeaf hashNode`, two Merkle trees with the same
  root hash are structurally identical (both shape and all leaf payloads).
-/
theorem merkle_root_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t₁ t₂ : MTree Data}
    (hEq : rootHash hashLeaf hashNode t₁ = rootHash hashLeaf hashNode t₂) :
    t₁ = t₂ := by
  induction t₁ generalizing t₂ with
  | leaf d₁ =>
    cases t₂ with
    | leaf d₂ =>
      exact congrArg MTree.leaf (hCR.leaf_inj hEq)
    | node l₂ r₂ =>
      exact absurd hEq (hCR.domain_sep d₁ _ _)
  | node l₁ r₁ ihl ihr =>
    cases t₂ with
    | leaf d₂ =>
      exact absurd hEq (hCR.domain_sep_symm _ _ d₂)
    | node l₂ r₂ =>
      have ⟨hl, hr⟩ := hCR.node_inj hEq
      have htl := ihl hl
      have htr := ihr hr
      subst htl
      subst htr
      rfl

/-! ## Section 3: Inclusion Proofs, Verification, Generation & Path Lookup -/

/--
  Single step along a top-down Merkle inclusion path:
  * `goLeft sibling`: descend into the left child; `sibling` is the right child's hash.
  * `goRight sibling`: descend into the right child; `sibling` is the left child's hash.
-/
inductive PathStep (Hash : Type) : Type where
  | goLeft (sibling : Hash) : PathStep Hash
  | goRight (sibling : Hash) : PathStep Hash
  deriving Repr, DecidableEq

/-- A Merkle inclusion proof is a list of path steps from root to leaf. -/
abbrev MerkleProof (Hash : Type) : Type := List (PathStep Hash)

/-- Extract the boolean direction sequence (`false` = left, `true` = right) from a proof. -/
def proofDirs {Hash : Type} : MerkleProof Hash → List Bool
  | []                  => []
  | .goLeft _ :: rest   => false :: proofDirs rest
  | .goRight _ :: rest  => true :: proofDirs rest

/-- Recompute the Merkle root hash from a leaf payload `d` and its inclusion proof. -/
def computeRoot {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (d : Data) : MerkleProof Hash → Hash
  | []                    => hashLeaf d
  | .goLeft sib :: rest   => hashNode (computeRoot hashLeaf hashNode d rest) sib
  | .goRight sib :: rest  => hashNode sib (computeRoot hashLeaf hashNode d rest)

/-- Boolean inclusion-proof verifier against an expected Merkle root hash. -/
def verifyProof {Data Hash : Type} [DecidableEq Hash]
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (d : Data) (proof : MerkleProof Hash) (expectedRoot : Hash) : Bool :=
  decide (computeRoot hashLeaf hashNode d proof = expectedRoot)

theorem verifyProof_eq_true_iff {Data Hash : Type} [DecidableEq Hash]
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    {d : Data} {proof : MerkleProof Hash} {expectedRoot : Hash} :
    verifyProof hashLeaf hashNode d proof expectedRoot = true ↔
      computeRoot hashLeaf hashNode d proof = expectedRoot := by
  unfold verifyProof
  exact decide_eq_true_iff

/-- Look up the leaf data at path directions `dirs` (`false` = left, `true` = right). -/
def lookupPath {Data : Type} : MTree Data → List Bool → Option Data
  | .leaf d, []              => some d
  | .node l _, false :: rest => lookupPath l rest
  | .node _ r, true :: rest  => lookupPath r rest
  | _, _                     => none

/-- Generate a Merkle inclusion proof for the leaf at path directions `dirs`. -/
def generateProof {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash) :
    MTree Data → List Bool → Option (MerkleProof Hash)
  | .leaf _, []              => some []
  | .node l r, false :: rest =>
      (generateProof hashLeaf hashNode l rest).map
        (fun p => .goLeft (rootHash hashLeaf hashNode r) :: p)
  | .node l r, true :: rest  =>
      (generateProof hashLeaf hashNode r rest).map
        (fun p => .goRight (rootHash hashLeaf hashNode l) :: p)
  | _, _                     => none

/-! ## Section 4: Completeness & Soundness of Merkle Inclusion Proofs -/

/--
  **Merkle Proof Completeness Theorem (`merkle_proof_complete`)**:
  For any leaf `d` reached by directions `dirs` in tree `t`, `generateProof`
  succeeds with a proof `p` whose directions match `dirs` and whose recomputed
  root equals `rootHash hashLeaf hashNode t`.
-/
theorem merkle_proof_complete {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (t : MTree Data) (dirs : List Bool) (d : Data)
    (hLookup : lookupPath t dirs = some d) :
    ∃ p : MerkleProof Hash,
      generateProof hashLeaf hashNode t dirs = some p ∧
      proofDirs p = dirs ∧
      computeRoot hashLeaf hashNode d p = rootHash hashLeaf hashNode t := by
  induction t generalizing dirs with
  | leaf x =>
    cases dirs with
    | nil =>
      simp only [lookupPath, Option.some.injEq] at hLookup
      subst hLookup
      exact ⟨[], rfl, rfl, rfl⟩
    | cons b bs =>
      simp [lookupPath] at hLookup
  | node l r ihl ihr =>
    cases dirs with
    | nil =>
      simp [lookupPath] at hLookup
    | cons b bs =>
      cases b with
      | false =>
        simp only [lookupPath] at hLookup
        obtain ⟨p, hGen, hDirs, hComp⟩ := ihl bs hLookup
        refine ⟨.goLeft (rootHash hashLeaf hashNode r) :: p, ?_, ?_, ?_⟩
        · simp [generateProof, hGen]
        · simp [proofDirs, hDirs]
        · simp [computeRoot, rootHash, hComp]
      | true =>
        simp only [lookupPath] at hLookup
        obtain ⟨p, hGen, hDirs, hComp⟩ := ihr bs hLookup
        refine ⟨.goRight (rootHash hashLeaf hashNode l) :: p, ?_, ?_, ?_⟩
        · simp [generateProof, hGen]
        · simp [proofDirs, hDirs]
        · simp [computeRoot, rootHash, hComp]

/-- Boolean-verifier corollary of `merkle_proof_complete`. -/
theorem merkle_proof_verify_complete {Data Hash : Type} [DecidableEq Hash]
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (t : MTree Data) (dirs : List Bool) (d : Data)
    (hLookup : lookupPath t dirs = some d) :
    ∃ p : MerkleProof Hash,
      generateProof hashLeaf hashNode t dirs = some p ∧
      proofDirs p = dirs ∧
      verifyProof hashLeaf hashNode d p (rootHash hashLeaf hashNode t) = true := by
  obtain ⟨p, hGen, hDirs, hComp⟩ := merkle_proof_complete hashLeaf hashNode t dirs d hLookup
  exact ⟨p, hGen, hDirs, (verifyProof_eq_true_iff).mpr hComp⟩

/--
  **Strong Path-Soundness & Proof Uniqueness**:
  Under `CollisionResistant`, if two inclusion proofs `p₁` and `p₂` follow the
  same path directions `dirs` and recompute the same root hash `root`, then both
  the leaf data AND the entire sibling-hash proof paths are identical
  (`d₁ = d₂ ∧ p₁ = p₂`).
-/
theorem merkle_proof_sound_and_unique {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {dirs : List Bool} {d₁ d₂ : Data}
    {p₁ p₂ : MerkleProof Hash} {root : Hash}
    (hDirs₁ : proofDirs p₁ = dirs)
    (hDirs₂ : proofDirs p₂ = dirs)
    (hRoot₁ : computeRoot hashLeaf hashNode d₁ p₁ = root)
    (hRoot₂ : computeRoot hashLeaf hashNode d₂ p₂ = root) :
    d₁ = d₂ ∧ p₁ = p₂ := by
  have hEq : computeRoot hashLeaf hashNode d₁ p₁ = computeRoot hashLeaf hashNode d₂ p₂ :=
    hRoot₁.trans hRoot₂.symm
  clear hRoot₁ hRoot₂ root
  induction dirs generalizing p₁ p₂ with
  | nil =>
    cases p₁ with
    | nil =>
      cases p₂ with
      | nil =>
        exact ⟨hCR.leaf_inj hEq, rfl⟩
      | cons s₂ r₂ =>
        cases s₂ <;> simp [proofDirs] at hDirs₂
    | cons s₁ r₁ =>
      cases s₁ <;> simp [proofDirs] at hDirs₁
  | cons b rest ih =>
    cases p₁ with
    | nil => simp [proofDirs] at hDirs₁
    | cons s₁ r₁ =>
      cases p₂ with
      | nil => simp [proofDirs] at hDirs₂
      | cons s₂ r₂ =>
        cases b with
        | false =>
          cases s₁ with
          | goRight _ => simp [proofDirs] at hDirs₁
          | goLeft sib₁ =>
            cases s₂ with
            | goRight _ => simp [proofDirs] at hDirs₂
            | goLeft sib₂ =>
              simp only [proofDirs, List.cons.injEq, true_and] at hDirs₁ hDirs₂
              simp only [computeRoot] at hEq
              have ⟨hSub, hSib⟩ := hCR.node_inj hEq
              have ⟨hData, hRest⟩ := ih hDirs₁ hDirs₂ hSub
              subst hSib
              subst hRest
              exact ⟨hData, rfl⟩
        | true =>
          cases s₁ with
          | goLeft _ => simp [proofDirs] at hDirs₁
          | goRight sib₁ =>
            cases s₂ with
            | goLeft _ => simp [proofDirs] at hDirs₂
            | goRight sib₂ =>
              simp only [proofDirs, List.cons.injEq, true_and] at hDirs₁ hDirs₂
              simp only [computeRoot] at hEq
              have ⟨hSib, hSub⟩ := hCR.node_inj hEq
              have ⟨hData, hRest⟩ := ih hDirs₁ hDirs₂ hSub
              subst hSib
              subst hRest
              exact ⟨hData, rfl⟩

/--
  **Merkle Inclusion Soundness Theorem (`merkle_proof_sound`)**:
  Under `CollisionResistant`, if two inclusion proofs for the SAME path
  directions `dirs` both verify against the same `root`, they MUST bind the
  EXACT SAME leaf data `d₁ = d₂` (zero silent artifact tampering in SLSA L4 /
  `GFCAS2`).
-/
theorem merkle_proof_sound {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {dirs : List Bool} {d₁ d₂ : Data}
    {p₁ p₂ : MerkleProof Hash} {root : Hash}
    (hDirs₁ : proofDirs p₁ = dirs)
    (hDirs₂ : proofDirs p₂ = dirs)
    (hRoot₁ : computeRoot hashLeaf hashNode d₁ p₁ = root)
    (hRoot₂ : computeRoot hashLeaf hashNode d₂ p₂ = root) :
    d₁ = d₂ :=
  (merkle_proof_sound_and_unique hCR hDirs₁ hDirs₂ hRoot₁ hRoot₂).1

/-- Boolean-verifier version of `merkle_proof_sound`. -/
theorem merkle_proof_verify_sound {Data Hash : Type} [DecidableEq Hash]
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {dirs : List Bool} {d₁ d₂ : Data}
    {p₁ p₂ : MerkleProof Hash} {root : Hash}
    (hDirs₁ : proofDirs p₁ = dirs)
    (hDirs₂ : proofDirs p₂ = dirs)
    (hVer₁ : verifyProof hashLeaf hashNode d₁ p₁ root = true)
    (hVer₂ : verifyProof hashLeaf hashNode d₂ p₂ root = true) :
    d₁ = d₂ :=
  merkle_proof_sound hCR hDirs₁ hDirs₂
    (verifyProof_eq_true_iff.mp hVer₁)
    (verifyProof_eq_true_iff.mp hVer₂)

/--
  **Tree-Membership Soundness Theorem (`merkle_proof_sound_against_tree`)**:
  Under `CollisionResistant` (crucially using domain separation `hashLeaf ≠ hashNode`),
  if ANY inclusion proof `p` for leaf payload `d` recomputes `rootHash t`, then
  `d` is genuinely the leaf stored in `t` at path `proofDirs p`.
  No internal node hash can ever be forged as a leaf payload.
-/
theorem merkle_proof_sound_against_tree {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t : MTree Data} {d : Data} {p : MerkleProof Hash}
    (hComp : computeRoot hashLeaf hashNode d p = rootHash hashLeaf hashNode t) :
    lookupPath t (proofDirs p) = some d := by
  induction p generalizing t with
  | nil =>
    cases t with
    | leaf x =>
      simp only [computeRoot, rootHash] at hComp
      have hEq : d = x := hCR.leaf_inj hComp
      subst hEq
      rfl
    | node l r =>
      simp only [computeRoot, rootHash] at hComp
      exact absurd hComp (hCR.domain_sep d _ _)
  | cons step rest ih =>
    cases t with
    | leaf x =>
      cases step <;>
        (simp only [computeRoot, rootHash] at hComp;
         exact absurd hComp (hCR.domain_sep_symm _ _ x))
    | node l r =>
      cases step with
      | goLeft sib =>
        simp only [computeRoot, rootHash] at hComp
        have ⟨hl, _⟩ := hCR.node_inj hComp
        simp only [proofDirs, lookupPath]
        exact ih hl
      | goRight sib =>
        simp only [computeRoot, rootHash] at hComp
        have ⟨_, hr⟩ := hCR.node_inj hComp
        simp only [proofDirs, lookupPath]
        exact ih hr

/-! ## Section 5: Tamper Detection & Leaf-Update Sensitivity -/

/--
  **Tamper Rejection Theorem (`merkle_tamper_rejected`)**:
  If `d` is the authentic leaf at `dirs` in `t`, then for ANY tampered payload
  `d' ≠ d` and ANY forged proof `p'` along `dirs`, `verifyProof` MUST return
  `false`.
-/
theorem merkle_tamper_rejected {Data Hash : Type} [DecidableEq Hash]
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t : MTree Data} {dirs : List Bool} {d d' : Data}
    {p' : MerkleProof Hash}
    (hLookup : lookupPath t dirs = some d)
    (hDirs' : proofDirs p' = dirs)
    (hNe : d' ≠ d) :
    verifyProof hashLeaf hashNode d' p' (rootHash hashLeaf hashNode t) = false := by
  cases hV : verifyProof hashLeaf hashNode d' p' (rootHash hashLeaf hashNode t) with
  | false => rfl
  | true =>
    have hComp' := verifyProof_eq_true_iff.mp hV
    have hLookup' := merkle_proof_sound_against_tree hCR hComp'
    rw [hDirs'] at hLookup'
    rw [hLookup] at hLookup'
    injection hLookup' with hEq
    exact absurd hEq.symm hNe

/-- Update the leaf at path `dirs` with a new payload `d'`, returning `none` if out of bounds. -/
def updatePath {Data : Type} : MTree Data → List Bool → Data → Option (MTree Data)
  | .leaf _, [], d'             => some (.leaf d')
  | .node l r, false :: rest, d' => (updatePath l rest d').map (fun l' => .node l' r)
  | .node l r, true :: rest, d'  => (updatePath r rest d').map (fun r' => .node l r')
  | _, _, _                      => none

theorem lookupPath_updatePath_eq {Data : Type}
    {t t' : MTree Data} {dirs : List Bool} {d' : Data}
    (hUpd : updatePath t dirs d' = some t') :
    lookupPath t' dirs = some d' := by
  induction t generalizing dirs t' with
  | leaf x =>
    cases dirs with
    | nil =>
      simp only [updatePath, Option.some.injEq] at hUpd
      subst hUpd
      rfl
    | cons b bs =>
      simp [updatePath] at hUpd
  | node l r ihl ihr =>
    cases dirs with
    | nil => simp [updatePath] at hUpd
    | cons b bs =>
      cases b with
      | false =>
        simp only [updatePath, Option.map_eq_some_iff] at hUpd
        obtain ⟨l', hUpdL, rfl⟩ := hUpd
        simp only [lookupPath]
        exact ihl hUpdL
      | true =>
        simp only [updatePath, Option.map_eq_some_iff] at hUpd
        obtain ⟨r', hUpdR, rfl⟩ := hUpd
        simp only [lookupPath]
        exact ihr hUpdR

/--
  **Root Sensitivity Theorem (`merkle_update_changes_root`)**:
  Under `CollisionResistant`, modifying any leaf at `dirs` from `d` to `d' ≠ d`
  strictly changes the Merkle root hash.
-/
theorem merkle_update_changes_root {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t t' : MTree Data} {dirs : List Bool} {d d' : Data}
    (hLookup : lookupPath t dirs = some d)
    (hUpd : updatePath t dirs d' = some t')
    (hNe : d' ≠ d) :
    rootHash hashLeaf hashNode t' ≠ rootHash hashLeaf hashNode t := by
  intro hEq
  have hTreeEq : t' = t := merkle_root_binding hCR hEq
  subst hTreeEq
  have hNew := lookupPath_updatePath_eq hUpd
  rw [hLookup] at hNew
  injection hNew with hDEq
  exact hNe hDEq.symm

/-! ## Section 6: SLSA L4 Provenance & GFCAS2 Content-Addressed Binding -/

/--
  SLSA Level 4 build provenance envelope in `GFCAS2`:
  commits simultaneously to the hermetically pinned source Merkle tree,
  the build recipe / toolchain digest tree, and the output artifact Merkle tree.
-/
structure SlsaProvenance (Data : Type) : Type where
  sourceTree   : MTree Data
  recipeTree   : MTree Data
  artifactTree : MTree Data
  deriving Repr, DecidableEq

/-- Pack a `SlsaProvenance` envelope into a canonical 2-level Merkle tree. -/
def SlsaProvenance.toMTree {Data : Type} (prov : SlsaProvenance Data) : MTree Data :=
  .node (.node prov.sourceTree prov.recipeTree) prov.artifactTree

/-- Compute the `GFCAS2` BLAKE3 envelope digest of a SLSA L4 provenance record. -/
def SlsaProvenance.digest {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (prov : SlsaProvenance Data) : Hash :=
  rootHash hashLeaf hashNode prov.toMTree

/--
  **SLSA L4 Provenance Binding Theorem (`slsa_provenance_binding`)**:
  Under `CollisionResistant`, two SLSA L4 provenance envelopes with the same
  `GFCAS2` digest must have identical source trees, identical build recipes,
  and identical output artifact trees.
-/
theorem slsa_provenance_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {p₁ p₂ : SlsaProvenance Data}
    (hEq : p₁.digest hashLeaf hashNode = p₂.digest hashLeaf hashNode) :
    p₁ = p₂ := by
  have hTree : p₁.toMTree = p₂.toMTree := merkle_root_binding hCR hEq
  cases p₁
  cases p₂
  simp only [SlsaProvenance.toMTree, MTree.node.injEq] at hTree
  obtain ⟨⟨hSrc, hRec⟩, hArt⟩ := hTree
  subst hSrc
  subst hRec
  subst hArt
  rfl

/--
  **SLSA L4 Artifact Inclusion Soundness (`slsa_artifact_inclusion_sound`)**:
  If a verified inclusion proof against the attested `GFCAS2` provenance digest
  descends into the artifact subtree (`true :: dirs`), then the bound payload
  `d` is guaranteed to be the exact artifact at `dirs` in `prov.artifactTree`.
-/
theorem slsa_artifact_inclusion_sound {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {prov : SlsaProvenance Data} {d : Data}
    {sib : Hash} {rest : MerkleProof Hash}
    (hComp : computeRoot hashLeaf hashNode d (.goRight sib :: rest) =
             prov.digest hashLeaf hashNode) :
    lookupPath prov.artifactTree (proofDirs rest) = some d := by
  have hMem := merkle_proof_sound_against_tree hCR hComp
  simp only [SlsaProvenance.toMTree, proofDirs, lookupPath] at hMem
  exact hMem

/--
  `GFCAS2` Content-Addressed Store (CAS) invariant:
  every stored object at address `h` hashes under `hashLeaf` to `h`.
-/
structure Gfcas2Store (Data Hash : Type) (hashLeaf : Data → Hash) where
  get : Hash → Option Data
  addressed : ∀ (h : Hash) (d : Data), get h = some d → hashLeaf d = h

/--
  **GFCAS2 Content-Addressed Uniqueness (`gfcas2_cas_binding`)**:
  Under `CollisionResistant`, any two `GFCAS2` stores (e.g., local cache vs.
  remote artifact mirror) that return objects for the same BLAKE3 digest `h`
  must return the exact same payload `d₁ = d₂`.
-/
theorem gfcas2_cas_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    (s₁ s₂ : Gfcas2Store Data Hash hashLeaf)
    {h : Hash} {d₁ d₂ : Data}
    (h₁ : s₁.get h = some d₁)
    (h₂ : s₂.get h = some d₂) :
    d₁ = d₂ := by
  have hh₁ := s₁.addressed h d₁ h₁
  have hh₂ := s₂.addressed h d₂ h₂
  exact hCR.leaf_inj (hh₁.trans hh₂.symm)

/-! ## Section 7: Concrete Instantiation & Kernel-Checked Witness -/

/-- Free/symbolic domain-separated hash algebra witnessing satisfiability of `CollisionResistant`. -/
inductive SymbolicHash (Data : Type) : Type where
  | leafTag (d : Data) : SymbolicHash Data
  | nodeTag (l r : SymbolicHash Data) : SymbolicHash Data
  deriving Repr, DecidableEq

theorem symbolicHash_collisionResistant (Data : Type) :
    CollisionResistant (@SymbolicHash.leafTag Data) (@SymbolicHash.nodeTag Data) where
  leaf_inj   := fun h => by injection h
  node_inj   := fun h => by injection h with hl hr; exact ⟨hl, hr⟩
  domain_sep := fun _ _ _ h => by cases h

private def sampleTree : MTree String :=
  .node
    (.node (.leaf "gift-runtime-0.1.0.whl") (.leaf "gift-verifier-0.1.0.whl"))
    (.leaf "slsa-provenance.intoto.jsonl")

private def sampleRoot : SymbolicHash String :=
  rootHash SymbolicHash.leafTag SymbolicHash.nodeTag sampleTree

example :
    ∃ p, generateProof SymbolicHash.leafTag SymbolicHash.nodeTag sampleTree [false, true] = some p ∧
         verifyProof SymbolicHash.leafTag SymbolicHash.nodeTag "gift-verifier-0.1.0.whl" p sampleRoot = true := by
  exact ⟨[ .goLeft (SymbolicHash.leafTag "slsa-provenance.intoto.jsonl"),
           .goRight (SymbolicHash.leafTag "gift-runtime-0.1.0.whl") ], rfl, rfl⟩

end Gift44

/-! ## Section 8: Kernel Axiom Audit -/

#print axioms Gift44.merkle_root_binding
#print axioms Gift44.merkle_proof_complete
#print axioms Gift44.merkle_proof_verify_complete
#print axioms Gift44.merkle_proof_sound_and_unique
#print axioms Gift44.merkle_proof_sound
#print axioms Gift44.merkle_proof_verify_sound
#print axioms Gift44.merkle_proof_sound_against_tree
#print axioms Gift44.merkle_tamper_rejected
#print axioms Gift44.merkle_update_changes_root
#print axioms Gift44.slsa_provenance_binding
#print axioms Gift44.slsa_artifact_inclusion_sound
#print axioms Gift44.gfcas2_cas_binding
#print axioms Gift44.symbolicHash_collisionResistant
