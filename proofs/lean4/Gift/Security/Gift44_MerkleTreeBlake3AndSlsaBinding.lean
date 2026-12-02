-- SPDX-License-Identifier: Apache-2.0
-- @spec(SPEC-M5) @discipline(SecurityAndCryptography) @axis(SecurityAndIsolation)
-- Module 44: Merkle Tree Cryptographic Inclusion Proof Soundness & SLSA L4 / GFCAS2 Binding.

namespace Gift44

structure CollisionResistant {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash) : Prop where
  leaf_inj   : ∀ {x y : Data}, hashLeaf x = hashLeaf y → x = y
  node_inj   : ∀ {a b c d : Hash}, hashNode a b = hashNode c d → a = c ∧ b = d
  domain_sep : ∀ (x : Data) (a b : Hash), hashLeaf x ≠ hashNode a b

theorem CollisionResistant.domain_sep_symm {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode) (a b : Hash) (x : Data) :
    hashNode a b ≠ hashLeaf x :=
  fun h => hCR.domain_sep x a b h.symm

inductive MTree (Data : Type) : Type where
  | leaf (d : Data) : MTree Data
  | node (l r : MTree Data) : MTree Data
  deriving Repr, DecidableEq

def rootHash {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash) : MTree Data → Hash
  | .leaf d   => hashLeaf d
  | .node l r => hashNode (rootHash hashLeaf hashNode l) (rootHash hashLeaf hashNode r)

theorem merkle_root_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode) {t₁ t₂ : MTree Data}
    (hEq : rootHash hashLeaf hashNode t₁ = rootHash hashLeaf hashNode t₂) : t₁ = t₂ := by
  induction t₁ generalizing t₂ with
  | leaf d₁ =>
    cases t₂ with
    | leaf _ => exact congrArg MTree.leaf (hCR.leaf_inj hEq)
    | node _ _ => exact absurd hEq (hCR.domain_sep d₁ _ _)
  | node _ _ ihl ihr =>
    cases t₂ with
    | leaf d₂ => exact absurd hEq (hCR.domain_sep_symm _ _ d₂)
    | node _ _ => have ⟨hl, hr⟩ := hCR.node_inj hEq; rw [ihl hl, ihr hr]

inductive PathStep (Hash : Type) : Type where
  | goLeft (sibling : Hash) : PathStep Hash
  | goRight (sibling : Hash) : PathStep Hash
  deriving Repr, DecidableEq

abbrev MerkleProof (Hash : Type) : Type := List (PathStep Hash)

def proofDirs {Hash : Type} : MerkleProof Hash → List Bool
  | []                 => []
  | .goLeft _ :: rest  => false :: proofDirs rest
  | .goRight _ :: rest => true :: proofDirs rest

def computeRoot {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (d : Data) : MerkleProof Hash → Hash
  | []                   => hashLeaf d
  | .goLeft sib :: rest  => hashNode (computeRoot hashLeaf hashNode d rest) sib
  | .goRight sib :: rest => hashNode sib (computeRoot hashLeaf hashNode d rest)

def verifyProof {Data Hash : Type} [DecidableEq Hash]
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (d : Data) (proof : MerkleProof Hash) (expectedRoot : Hash) : Bool :=
  decide (computeRoot hashLeaf hashNode d proof = expectedRoot)

theorem verifyProof_eq_true_iff {Data Hash : Type} [DecidableEq Hash]
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    {d : Data} {proof : MerkleProof Hash} {expectedRoot : Hash} :
    verifyProof hashLeaf hashNode d proof expectedRoot = true ↔
      computeRoot hashLeaf hashNode d proof = expectedRoot :=
  decide_eq_true_iff

def lookupPath {Data : Type} : MTree Data → List Bool → Option Data
  | .leaf d, []              => some d
  | .node l _, false :: rest => lookupPath l rest
  | .node _ r, true :: rest  => lookupPath r rest
  | _, _                     => none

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

theorem merkle_proof_complete {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (t : MTree Data) (dirs : List Bool) (d : Data)
    (hLookup : lookupPath t dirs = some d) :
    ∃ p : MerkleProof Hash,
      generateProof hashLeaf hashNode t dirs = some p ∧
      proofDirs p = dirs ∧
      computeRoot hashLeaf hashNode d p = rootHash hashLeaf hashNode t := by
  induction t generalizing dirs with
  | leaf _ =>
    cases dirs with
    | nil =>
      simp only [lookupPath, Option.some.injEq] at hLookup
      subst hLookup
      exact ⟨[], rfl, rfl, rfl⟩
    | cons _ _ => simp [lookupPath] at hLookup
  | node l r ihl ihr =>
    cases dirs with
    | nil => simp [lookupPath] at hLookup
    | cons b bs =>
      cases b with
      | false =>
        obtain ⟨p, hGen, hDirs, hComp⟩ := ihl bs hLookup
        exact ⟨.goLeft (rootHash hashLeaf hashNode r) :: p, by simp [generateProof, hGen],
               by simp [proofDirs, hDirs], by simp [computeRoot, rootHash, hComp]⟩
      | true =>
        obtain ⟨p, hGen, hDirs, hComp⟩ := ihr bs hLookup
        exact ⟨.goRight (rootHash hashLeaf hashNode l) :: p, by simp [generateProof, hGen],
               by simp [proofDirs, hDirs], by simp [computeRoot, rootHash, hComp]⟩

theorem merkle_proof_sound_and_unique {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {dirs : List Bool} {d₁ d₂ : Data} {p₁ p₂ : MerkleProof Hash} {root : Hash}
    (hDirs₁ : proofDirs p₁ = dirs) (hDirs₂ : proofDirs p₂ = dirs)
    (hRoot₁ : computeRoot hashLeaf hashNode d₁ p₁ = root)
    (hRoot₂ : computeRoot hashLeaf hashNode d₂ p₂ = root) :
    d₁ = d₂ ∧ p₁ = p₂ := by
  have hEq := hRoot₁.trans hRoot₂.symm
  clear hRoot₁ hRoot₂ root
  induction dirs generalizing p₁ p₂ with
  | nil =>
    cases p₁ with
    | nil =>
      cases p₂ with
      | nil => exact ⟨hCR.leaf_inj hEq, rfl⟩
      | cons s₂ _ => cases s₂ <;> simp [proofDirs] at hDirs₂
    | cons s₁ _ => cases s₁ <;> simp [proofDirs] at hDirs₁
  | cons b _ ih =>
    cases p₁ with
    | nil => simp [proofDirs] at hDirs₁
    | cons s₁ _ =>
      cases p₂ with
      | nil => simp [proofDirs] at hDirs₂
      | cons s₂ _ =>
        cases b with
        | false =>
          cases s₁ <;> cases s₂ <;> simp [proofDirs] at hDirs₁ hDirs₂
          have ⟨hSub, hSib⟩ := hCR.node_inj hEq
          have ⟨hData, hRest⟩ := ih hDirs₁ hDirs₂ hSub
          subst hSib; subst hRest; exact ⟨hData, rfl⟩
        | true =>
          cases s₁ <;> cases s₂ <;> simp [proofDirs] at hDirs₁ hDirs₂
          have ⟨hSib, hSub⟩ := hCR.node_inj hEq
          have ⟨hData, hRest⟩ := ih hDirs₁ hDirs₂ hSub
          subst hSib; subst hRest; exact ⟨hData, rfl⟩

theorem merkle_proof_sound {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {dirs : List Bool} {d₁ d₂ : Data} {p₁ p₂ : MerkleProof Hash} {root : Hash}
    (hDirs₁ : proofDirs p₁ = dirs) (hDirs₂ : proofDirs p₂ = dirs)
    (hRoot₁ : computeRoot hashLeaf hashNode d₁ p₁ = root)
    (hRoot₂ : computeRoot hashLeaf hashNode d₂ p₂ = root) : d₁ = d₂ :=
  (merkle_proof_sound_and_unique hCR hDirs₁ hDirs₂ hRoot₁ hRoot₂).1

theorem merkle_proof_sound_against_tree {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t : MTree Data} {d : Data} {p : MerkleProof Hash}
    (hComp : computeRoot hashLeaf hashNode d p = rootHash hashLeaf hashNode t) :
    lookupPath t (proofDirs p) = some d := by
  induction p generalizing t with
  | nil =>
    cases t with
    | leaf _ => exact congrArg some (hCR.leaf_inj hComp).symm
    | node _ _ => exact absurd hComp (hCR.domain_sep d _ _)
  | cons step _ ih =>
    cases t with
    | leaf x => cases step <;> exact absurd hComp (hCR.domain_sep_symm _ _ x)
    | node _ _ =>
      cases step with
      | goLeft _ => exact ih (hCR.node_inj hComp).1
      | goRight _ => exact ih (hCR.node_inj hComp).2

theorem merkle_tamper_rejected {Data Hash : Type} [DecidableEq Hash]
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t : MTree Data} {dirs : List Bool} {d d' : Data} {p' : MerkleProof Hash}
    (hLookup : lookupPath t dirs = some d) (hDirs' : proofDirs p' = dirs) (hNe : d' ≠ d) :
    verifyProof hashLeaf hashNode d' p' (rootHash hashLeaf hashNode t) = false := by
  cases hV : verifyProof hashLeaf hashNode d' p' (rootHash hashLeaf hashNode t) with
  | false => rfl
  | true =>
    have hLookup' := merkle_proof_sound_against_tree hCR (verifyProof_eq_true_iff.mp hV)
    rw [hDirs', hLookup] at hLookup'; exact absurd (Option.some.inj hLookup').symm hNe

def updatePath {Data : Type} : MTree Data → List Bool → Data → Option (MTree Data)
  | .leaf _, [], d'              => some (.leaf d')
  | .node l r, false :: rest, d' => (updatePath l rest d').map (fun l' => .node l' r)
  | .node l r, true :: rest, d'  => (updatePath r rest d').map (fun r' => .node l r')
  | _, _, _                      => none

theorem lookupPath_updatePath_eq {Data : Type}
    {t t' : MTree Data} {dirs : List Bool} {d' : Data}
    (hUpd : updatePath t dirs d' = some t') : lookupPath t' dirs = some d' := by
  induction t generalizing dirs t' with
  | leaf _ =>
    cases dirs with
    | nil => simp only [updatePath, Option.some.injEq] at hUpd; subst hUpd; rfl
    | cons _ _ => simp [updatePath] at hUpd
  | node _ _ ihl ihr =>
    cases dirs with
    | nil => simp [updatePath] at hUpd
    | cons b _ =>
      cases b with
      | false =>
        simp only [updatePath, Option.map_eq_some_iff] at hUpd
        obtain ⟨_, hUpdL, rfl⟩ := hUpd
        simp only [lookupPath]
        exact ihl hUpdL
      | true =>
        simp only [updatePath, Option.map_eq_some_iff] at hUpd
        obtain ⟨_, hUpdR, rfl⟩ := hUpd
        simp only [lookupPath]
        exact ihr hUpdR

theorem merkle_update_changes_root {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {t t' : MTree Data} {dirs : List Bool} {d d' : Data}
    (hLookup : lookupPath t dirs = some d)
    (hUpd : updatePath t dirs d' = some t') (hNe : d' ≠ d) :
    rootHash hashLeaf hashNode t' ≠ rootHash hashLeaf hashNode t := by
  intro hEq; cases merkle_root_binding hCR hEq
  have hNew := lookupPath_updatePath_eq hUpd; rw [hLookup] at hNew
  exact hNe (Option.some.inj hNew).symm

structure SlsaProvenance (Data : Type) : Type where
  sourceTree   : MTree Data
  recipeTree   : MTree Data
  artifactTree : MTree Data
  deriving Repr, DecidableEq

def SlsaProvenance.toMTree {Data : Type} (prov : SlsaProvenance Data) : MTree Data :=
  .node (.node prov.sourceTree prov.recipeTree) prov.artifactTree

def SlsaProvenance.digest {Data Hash : Type}
    (hashLeaf : Data → Hash) (hashNode : Hash → Hash → Hash)
    (prov : SlsaProvenance Data) : Hash :=
  rootHash hashLeaf hashNode prov.toMTree

theorem slsa_provenance_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode) {p₁ p₂ : SlsaProvenance Data}
    (hEq : p₁.digest hashLeaf hashNode = p₂.digest hashLeaf hashNode) : p₁ = p₂ := by
  have hTree := merkle_root_binding hCR hEq
  cases p₁; cases p₂; simp only [SlsaProvenance.toMTree, MTree.node.injEq] at hTree
  obtain ⟨⟨rfl, rfl⟩, rfl⟩ := hTree; rfl

theorem slsa_artifact_inclusion_sound {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    {prov : SlsaProvenance Data} {d : Data} {sib : Hash} {rest : MerkleProof Hash}
    (hComp : computeRoot hashLeaf hashNode d (.goRight sib :: rest) =
             prov.digest hashLeaf hashNode) :
    lookupPath prov.artifactTree (proofDirs rest) = some d := by
  have hMem := merkle_proof_sound_against_tree hCR hComp
  simp only [SlsaProvenance.toMTree, proofDirs, lookupPath] at hMem
  exact hMem

structure Gfcas2Store (Data Hash : Type) (hashLeaf : Data → Hash) where
  get : Hash → Option Data
  addressed : ∀ (h : Hash) (d : Data), get h = some d → hashLeaf d = h

theorem gfcas2_cas_binding {Data Hash : Type}
    {hashLeaf : Data → Hash} {hashNode : Hash → Hash → Hash}
    (hCR : CollisionResistant hashLeaf hashNode)
    (s₁ s₂ : Gfcas2Store Data Hash hashLeaf) {h : Hash} {d₁ d₂ : Data}
    (h₁ : s₁.get h = some d₁) (h₂ : s₂.get h = some d₂) : d₁ = d₂ :=
  hCR.leaf_inj ((s₁.addressed h d₁ h₁).trans (s₂.addressed h d₂ h₂).symm)

inductive SymbolicHash (Data : Type) : Type where
  | leafTag (d : Data) : SymbolicHash Data
  | nodeTag (l r : SymbolicHash Data) : SymbolicHash Data
  deriving Repr, DecidableEq

theorem symbolicHash_collisionResistant (Data : Type) :
    CollisionResistant (@SymbolicHash.leafTag Data) (@SymbolicHash.nodeTag Data) where
  leaf_inj   := fun h => by injection h
  node_inj   := fun h => by injection h with hl hr; exact ⟨hl, hr⟩
  domain_sep := fun _ _ _ h => by cases h

end Gift44
