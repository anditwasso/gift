// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//! SLSA v1.0 Domain-Separated SHA-256 Merkle Tree Inclusion Proofs
//! and Content-Addressed Artifact Binding (`GFCAS2`).
//!
//! 1:1 aligned with Lean 4 `Gift44_MerkleTreeBlake3AndSlsaBinding.lean`:
//! - Domain-separated leaf hashing: `SHA256(0x00 || data)`
//! - Domain-separated internal node hashing: `SHA256(0x01 || left || right)`
//! - Top-down inclusion proof paths (`PathStep::GoLeft`, `PathStep::GoRight`)
//! - SLSA v1.0 provenance envelope binding (`source_tree`, `recipe_tree`, `artifact_tree`)
//! - Content-addressed store backed strictly by `BTreeMap`
//!
//! Pure, deterministic, `#![forbid(unsafe_code)]`, zero floating-point operations.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Canonical named SLSA specification version bound by all provenance envelopes.
pub const SLSA_SPEC_VERSION: &str = "SLSA v1.0";

/// Canonical SLSA v1.0 provenance predicate URI (`in-toto` Statement v1).
pub const SLSA_PROVENANCE_PREDICATE_TYPE: &str = "https://slsa.dev/provenance/v1";

/// Domain separation prefix byte for Merkle leaves: `SHA256(0x00 || data)`.
pub const LEAF_DOMAIN_TAG: u8 = 0x00;

/// Domain separation prefix byte for Merkle internal nodes: `SHA256(0x01 || left || right)`.
pub const NODE_DOMAIN_TAG: u8 = 0x01;

/// Fixed-width 32-byte SHA-256 digest.
pub type Digest32 = [u8; 32];

/// Computes the domain-separated leaf digest `SHA256(0x00 || data)`.
#[inline]
pub fn hash_leaf(data: &[u8]) -> Digest32 {
    let mut hasher = Sha256::new();
    hasher.update([LEAF_DOMAIN_TAG]);
    hasher.update(data);
    hasher.finalize().into()
}

/// Computes the domain-separated internal node digest `SHA256(0x01 || left || right)`.
#[inline]
pub fn hash_node(left: &Digest32, right: &Digest32) -> Digest32 {
    let mut hasher = Sha256::new();
    hasher.update([NODE_DOMAIN_TAG]);
    hasher.update(left);
    hasher.update(right);
    hasher.finalize().into()
}

/// Formats a 32-byte digest as a lowercase 64-character hexadecimal string.
#[inline]
pub fn digest_to_hex(digest: &Digest32) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &byte in digest {
        if let Some(&hi) = HEX.get(usize::from(byte >> 4)) {
            out.push(char::from(hi));
        }
        if let Some(&lo) = HEX.get(usize::from(byte & 0x0f)) {
            out.push(char::from(lo));
        }
    }
    out
}

/// Constant-time equality comparison for 32-byte digests without unsafe code.
#[inline]
pub fn ct_eq_digest(a: &Digest32, b: &Digest32) -> bool {
    let mut diff: u8 = 0;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(*x) ^ core::hint::black_box(*y);
    }
    core::hint::black_box(diff) == 0
}

/// Single step along a top-down Merkle inclusion path (1:1 with Lean 4 `Gift44.PathStep`):
/// - `GoLeft(sibling)`: descend into the left child; `sibling` is the right child's hash.
/// - `GoRight(sibling)`: descend into the right child; `sibling` is the left child's hash.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PathStep {
    GoLeft(Digest32),
    GoRight(Digest32),
}

/// Merkle inclusion proof consisting of top-down `PathStep`s from root to leaf
/// (1:1 with Lean 4 `Gift44.MerkleProof`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MerkleProof {
    pub leaf_index: usize,
    pub steps: Vec<PathStep>,
}

impl MerkleProof {
    /// Extracts the boolean direction sequence (`false` = left, `true` = right),
    /// matching Lean 4 `Gift44.proofDirs`.
    #[inline]
    pub fn dirs(&self) -> Vec<bool> {
        self.steps
            .iter()
            .map(|step| match step {
                PathStep::GoLeft(_) => false,
                PathStep::GoRight(_) => true,
            })
            .collect()
    }
}

/// Recomputes the Merkle root hash from `leaf_data` and a top-down `MerkleProof`,
/// matching Lean 4 `Gift44.computeRoot`.
#[inline]
pub fn compute_root(leaf_data: &[u8], proof: &MerkleProof) -> Digest32 {
    let mut acc = hash_leaf(leaf_data);
    for step in proof.steps.iter().rev() {
        acc = match step {
            PathStep::GoLeft(sibling) => hash_node(&acc, sibling),
            PathStep::GoRight(sibling) => hash_node(sibling, &acc),
        };
    }
    acc
}

/// Verifies a Merkle inclusion proof against `expected_root` using constant-time
/// digest comparison, matching Lean 4 `Gift44.verifyProof`.
#[inline]
pub fn verify_inclusion_proof(
    leaf_data: &[u8],
    proof: &MerkleProof,
    expected_root: &Digest32,
) -> bool {
    let computed = compute_root(leaf_data, proof);
    ct_eq_digest(&computed, expected_root)
}

/// Internal binary Merkle tree node (1:1 with Lean 4 `Gift44.MTree`).
#[derive(Clone, Debug, PartialEq, Eq)]
enum MerkleNode {
    Leaf {
        data: Vec<u8>,
        hash: Digest32,
    },
    Internal {
        left: Arc<MerkleNode>,
        right: Arc<MerkleNode>,
        hash: Digest32,
    },
}

impl MerkleNode {
    #[inline]
    fn hash(&self) -> Digest32 {
        match self {
            Self::Leaf { hash, .. } | Self::Internal { hash, .. } => *hash,
        }
    }

    #[inline]
    fn hash_ref(&self) -> &Digest32 {
        match self {
            Self::Leaf { hash, .. } | Self::Internal { hash, .. } => hash,
        }
    }

    fn lookup_path(&self, dirs: &[bool]) -> Option<&[u8]> {
        match (self, dirs) {
            (Self::Leaf { data, .. }, []) => Some(data.as_slice()),
            (Self::Internal { left, .. }, [false, rest @ ..]) => left.lookup_path(rest),
            (Self::Internal { right, .. }, [true, rest @ ..]) => right.lookup_path(rest),
            _ => None,
        }
    }

    fn generate_steps(&self, dirs: &[bool], out: &mut Vec<PathStep>) -> bool {
        match (self, dirs) {
            (Self::Leaf { .. }, []) => true,
            (Self::Internal { left, right, .. }, [false, rest @ ..]) => {
                out.push(PathStep::GoLeft(right.hash()));
                left.generate_steps(rest, out)
            }
            (Self::Internal { left, right, .. }, [true, rest @ ..]) => {
                out.push(PathStep::GoRight(left.hash()));
                right.generate_steps(rest, out)
            }
            _ => false,
        }
    }

    fn update_path(&self, dirs: &[bool], new_data: &[u8]) -> Option<Arc<Self>> {
        match (self, dirs) {
            (Self::Leaf { .. }, []) => Some(Arc::new(Self::Leaf {
                data: new_data.to_vec(),
                hash: hash_leaf(new_data),
            })),
            (Self::Internal { left, right, .. }, [false, rest @ ..]) => {
                let new_left = left.update_path(rest, new_data)?;
                let new_hash = hash_node(new_left.hash_ref(), right.hash_ref());
                Some(Arc::new(Self::Internal {
                    left: new_left,
                    right: Arc::clone(right),
                    hash: new_hash,
                }))
            }
            (Self::Internal { left, right, .. }, [true, rest @ ..]) => {
                let new_right = right.update_path(rest, new_data)?;
                let new_hash = hash_node(left.hash_ref(), new_right.hash_ref());
                Some(Arc::new(Self::Internal {
                    left: Arc::clone(left),
                    right: new_right,
                    hash: new_hash,
                }))
            }
            _ => None,
        }
    }
}

/// Deterministic, domain-separated binary SHA-256 Merkle tree with strictly
/// `BTreeMap`-indexed leaf paths (zero duplicated phantom leaves).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MerkleTree {
    root: Arc<MerkleNode>,
    leaf_paths: Arc<BTreeMap<usize, Vec<bool>>>,
}

impl MerkleTree {
    /// Builds a balanced domain-separated binary Merkle tree from `leaves`.
    /// Returns `None` if `leaves` is empty.
    pub fn from_leaves<T: AsRef<[u8]>>(leaves: &[T]) -> Option<Self> {
        if leaves.is_empty() {
            return None;
        }
        let mut leaf_paths = BTreeMap::new();
        let max_depth = (usize::BITS - leaves.len().saturating_sub(1).leading_zeros()) as usize;
        let mut current_path = Vec::with_capacity(max_depth);
        let root = build_node(leaves, 0, &mut current_path, &mut leaf_paths)?;
        Some(Self {
            root,
            leaf_paths: Arc::new(leaf_paths),
        })
    }

    /// Returns the 32-byte domain-separated Merkle root hash.
    #[inline]
    pub fn root_hash(&self) -> Digest32 {
        self.root.hash()
    }

    /// Returns the lowercase hexadecimal encoding of the Merkle root hash.
    #[inline]
    pub fn root_hash_hex(&self) -> String {
        digest_to_hex(self.root.hash_ref())
    }

    /// Returns the number of leaves committed in this tree.
    #[inline]
    pub fn leaf_count(&self) -> usize {
        self.leaf_paths.len()
    }

    /// Returns the root-to-leaf boolean path for `index`, if in bounds.
    #[inline]
    pub fn leaf_path(&self, index: usize) -> Option<&[bool]> {
        self.leaf_paths.get(&index).map(Vec::as_slice)
    }

    /// Looks up the leaf payload at `index`, if in bounds.
    #[inline]
    pub fn leaf_data(&self, index: usize) -> Option<&[u8]> {
        let path = self.leaf_paths.get(&index)?;
        self.root.lookup_path(path)
    }

    /// Looks up the leaf payload at explicit boolean path directions `dirs`,
    /// matching Lean 4 `Gift44.lookupPath`.
    #[inline]
    pub fn lookup_path(&self, dirs: &[bool]) -> Option<&[u8]> {
        self.root.lookup_path(dirs)
    }

    /// Generates a top-down Merkle inclusion proof for the leaf at `index`.
    /// Returns `None` if `index >= self.leaf_count()`.
    pub fn generate_proof(&self, index: usize) -> Option<MerkleProof> {
        let path = self.leaf_paths.get(&index)?;
        let mut steps = Vec::with_capacity(path.len());
        if self.root.generate_steps(path, &mut steps) {
            Some(MerkleProof {
                leaf_index: index,
                steps,
            })
        } else {
            None
        }
    }

    /// Generates a top-down Merkle inclusion proof for the leaf at `dirs`,
    /// matching Lean 4 `Gift44.generateProof`.
    pub fn generate_proof_by_path(&self, dirs: &[bool]) -> Option<MerkleProof> {
        let mut steps = Vec::with_capacity(dirs.len());
        if !self.root.generate_steps(dirs, &mut steps) {
            return None;
        }
        let leaf_index = self.leaf_paths.iter().find_map(|(&idx, p)| {
            if p.as_slice() == dirs {
                Some(idx)
            } else {
                None
            }
        })?;
        Some(MerkleProof { leaf_index, steps })
    }

    /// Returns a new `MerkleTree` with the leaf at `index` replaced by `new_data`,
    /// matching Lean 4 `Gift44.updatePath`.
    pub fn update_leaf(&self, index: usize, new_data: &[u8]) -> Option<Self> {
        let path = self.leaf_paths.get(&index)?;
        let new_root = self.root.update_path(path, new_data)?;
        Some(Self {
            root: new_root,
            leaf_paths: Arc::clone(&self.leaf_paths),
        })
    }
}

fn build_node<T: AsRef<[u8]>>(
    leaves: &[T],
    base_index: usize,
    current_path: &mut Vec<bool>,
    leaf_paths: &mut BTreeMap<usize, Vec<bool>>,
) -> Option<Arc<MerkleNode>> {
    match leaves {
        [] => None,
        [single] => {
            let bytes = single.as_ref();
            leaf_paths.insert(base_index, current_path.clone());
            Some(Arc::new(MerkleNode::Leaf {
                data: bytes.to_vec(),
                hash: hash_leaf(bytes),
            }))
        }
        _ => {
            let mid = leaves.len().div_ceil(2);
            let left_leaves = leaves.get(..mid)?;
            let right_leaves = leaves.get(mid..)?;

            current_path.push(false);
            let left = build_node(left_leaves, base_index, current_path, leaf_paths)?;
            current_path.pop();

            current_path.push(true);
            let right = build_node(right_leaves, base_index + mid, current_path, leaf_paths)?;
            current_path.pop();

            let hash = hash_node(left.hash_ref(), right.hash_ref());
            Some(Arc::new(MerkleNode::Internal { left, right, hash }))
        }
    }
}

/// SLSA v1.0 build provenance envelope (1:1 with Lean 4 `Gift44.SlsaProvenance`):
/// commits simultaneously to the hermetically pinned source Merkle tree,
/// the build recipe / toolchain Merkle tree, and the output artifact Merkle tree
/// via the canonical 2-level envelope `node(node(source, recipe), artifact)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlsaProvenance {
    pub source_tree: MerkleTree,
    pub recipe_tree: MerkleTree,
    pub artifact_tree: MerkleTree,
}

impl SlsaProvenance {
    /// Constructs a new SLSA v1.0 provenance envelope.
    pub fn new(
        source_tree: MerkleTree,
        recipe_tree: MerkleTree,
        artifact_tree: MerkleTree,
    ) -> Self {
        Self {
            source_tree,
            recipe_tree,
            artifact_tree,
        }
    }

    /// Returns the named SLSA specification version bound to this provenance envelope.
    #[must_use]
    pub const fn spec_version(&self) -> &'static str {
        SLSA_SPEC_VERSION
    }

    /// Returns the canonical SLSA v1.0 provenance predicate URI.
    #[must_use]
    pub const fn predicate_type(&self) -> &'static str {
        SLSA_PROVENANCE_PREDICATE_TYPE
    }

    /// Computes the canonical envelope digest
    /// `hash_node(hash_node(source_root, recipe_root), artifact_root)`.
    #[inline]
    pub fn digest(&self) -> Digest32 {
        let inputs_root = hash_node(
            self.source_tree.root.hash_ref(),
            self.recipe_tree.root.hash_ref(),
        );
        hash_node(&inputs_root, self.artifact_tree.root.hash_ref())
    }

    /// Generates an inclusion proof binding the artifact at `artifact_index`
    /// directly to `self.digest()` (1:1 with Lean 4 `slsa_artifact_inclusion_sound`).
    pub fn generate_artifact_proof(&self, artifact_index: usize) -> Option<MerkleProof> {
        let inner = self.artifact_tree.generate_proof(artifact_index)?;
        let inputs_root = hash_node(
            self.source_tree.root.hash_ref(),
            self.recipe_tree.root.hash_ref(),
        );
        let mut steps = Vec::with_capacity(inner.steps.len() + 1);
        steps.push(PathStep::GoRight(inputs_root));
        steps.extend(inner.steps);
        Some(MerkleProof {
            leaf_index: artifact_index,
            steps,
        })
    }

    /// Generates an inclusion proof binding the source leaf at `source_index`
    /// directly to `self.digest()`.
    pub fn generate_source_proof(&self, source_index: usize) -> Option<MerkleProof> {
        let inner = self.source_tree.generate_proof(source_index)?;
        let mut steps = Vec::with_capacity(inner.steps.len() + 2);
        steps.push(PathStep::GoLeft(self.artifact_tree.root_hash()));
        steps.push(PathStep::GoLeft(self.recipe_tree.root_hash()));
        steps.extend(inner.steps);
        Some(MerkleProof {
            leaf_index: source_index,
            steps,
        })
    }

    /// Generates an inclusion proof binding the recipe leaf at `recipe_index`
    /// directly to `self.digest()`.
    pub fn generate_recipe_proof(&self, recipe_index: usize) -> Option<MerkleProof> {
        let inner = self.recipe_tree.generate_proof(recipe_index)?;
        let mut steps = Vec::with_capacity(inner.steps.len() + 2);
        steps.push(PathStep::GoLeft(self.artifact_tree.root_hash()));
        steps.push(PathStep::GoRight(self.source_tree.root_hash()));
        steps.extend(inner.steps);
        Some(MerkleProof {
            leaf_index: recipe_index,
            steps,
        })
    }
}

/// Deterministic `GFCAS2` Content-Addressed Store (1:1 with Lean 4 `Gift44.Gfcas2Store`):
/// every stored object at address `h` satisfies `hash_leaf(data) == h`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContentAddressedStore {
    objects: BTreeMap<Digest32, Vec<u8>>,
}

impl ContentAddressedStore {
    /// Creates an empty content-addressed store.
    pub fn new() -> Self {
        Self {
            objects: BTreeMap::new(),
        }
    }

    /// Stores `data` under its domain-separated leaf digest `hash_leaf(&data)`
    /// and returns that content address.
    pub fn put(&mut self, data: Vec<u8>) -> Digest32 {
        let digest = hash_leaf(&data);
        self.objects.insert(digest, data);
        digest
    }

    /// Retrieves the object bound to `digest`, if present.
    #[inline]
    pub fn get(&self, digest: &Digest32) -> Option<&[u8]> {
        self.objects.get(digest).map(Vec::as_slice)
    }

    /// Verifies the `Gfcas2Store.addressed` invariant for every stored object:
    /// `forall (h, d), hash_leaf(d) == h`.
    pub fn verify_integrity(&self) -> bool {
        self.objects
            .iter()
            .all(|(addr, payload)| ct_eq_digest(addr, &hash_leaf(payload)))
    }

    /// Returns the number of distinct content-addressed objects stored.
    #[inline]
    pub fn len(&self) -> usize {
        self.objects.len()
    }

    /// Returns `true` if no objects are stored.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.objects.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ct_eq_digest_rejects_every_single_bit_flip() {
        let base = hash_leaf(b"gift-merkle-ct-audit");
        assert!(ct_eq_digest(&base, &base));

        for byte_idx in 0..base.len() {
            for bit in 0..8_u8 {
                let mut mutated = base;
                mutated[byte_idx] ^= 1_u8 << bit;
                assert!(!ct_eq_digest(&base, &mutated));
                assert!(!ct_eq_digest(&mutated, &base));
            }
        }
    }

    #[test]
    fn slsa_v1_provenance_binds_spec_version_and_verifies_inclusion_proofs() {
        let source_tree =
            MerkleTree::from_leaves(&[b"src/main.gift".as_slice(), b"Cargo.lock".as_slice()])
                .expect("non-empty source tree");
        let recipe_tree = MerkleTree::from_leaves(&[b"rustc-1.100.0".as_slice()])
            .expect("non-empty recipe tree");
        let artifact_tree = MerkleTree::from_leaves(&[
            b"target/release/giftc".as_slice(),
            b"PUBLISH_MANIFEST.json".as_slice(),
        ])
        .expect("non-empty artifact tree");

        let provenance = SlsaProvenance::new(source_tree, recipe_tree, artifact_tree);
        assert_eq!(provenance.spec_version(), SLSA_SPEC_VERSION);
        assert_eq!(provenance.predicate_type(), SLSA_PROVENANCE_PREDICATE_TYPE);

        let root = provenance.digest();
        let art_proof = provenance
            .generate_artifact_proof(0)
            .expect("artifact proof");
        assert!(verify_inclusion_proof(
            b"target/release/giftc",
            &art_proof,
            &root
        ));
        assert!(!verify_inclusion_proof(
            b"target/release/giftc-tampered",
            &art_proof,
            &root
        ));

        let src_proof = provenance.generate_source_proof(1).expect("source proof");
        assert!(verify_inclusion_proof(b"Cargo.lock", &src_proof, &root));

        let rec_proof = provenance.generate_recipe_proof(0).expect("recipe proof");
        assert!(verify_inclusion_proof(b"rustc-1.100.0", &rec_proof, &root));
    }

    #[test]
    fn content_addressed_store_verifies_domain_separated_integrity() {
        let mut store = ContentAddressedStore::new();
        let h1 = store.put(b"artifact-alpha".to_vec());
        let h2 = store.put(b"artifact-beta".to_vec());
        assert_eq!(store.len(), 2);
        assert_eq!(store.get(&h1), Some(b"artifact-alpha".as_slice()));
        assert_eq!(store.get(&h2), Some(b"artifact-beta".as_slice()));
        assert!(store.verify_integrity());
    }
}
