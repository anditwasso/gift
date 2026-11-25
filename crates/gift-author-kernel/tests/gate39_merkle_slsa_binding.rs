#![forbid(unsafe_code)]
//! Gate 39 Integration Tests: Stage 16 SLSA L4 Domain-Separated SHA-256 Merkle Tree
//! Inclusion Proofs & Content-Addressed Artifact Binding (`GFCAS2`).
//!
//! Verifies 1:1 alignment with Lean 4 `Gift44_MerkleTreeBlake3AndSlsaBinding.lean`:
//! - Domain separation: `SHA256(0x00 || data)` vs `SHA256(0x01 || left || right)`
//! - Valid inclusion proof PASS across single-leaf, odd, and power-of-two trees
//! - Single-bit leaf tampering FAIL
//! - Sibling hash tampering, direction-bit tampering, and truncated/extended proof FAIL
//! - SLSA L4 provenance envelope binding & artifact inclusion proof verification
//! - `GFCAS2` content-addressed store invariant

use gift_author_kernel::merkle_slsa::{
    ContentAddressedStore, LEAF_DOMAIN_TAG, MerkleTree, NODE_DOMAIN_TAG, PathStep, SlsaProvenance,
    digest_to_hex, hash_leaf, hash_node, verify_inclusion_proof,
};
use sha2::{Digest, Sha256};

#[test]
fn gate39_domain_separation_prevents_leaf_node_confusion() {
    let left_payload = b"gift-runtime-0.1.0.whl";
    let right_payload = b"gift-verifier-0.1.0.whl";

    let left_hash = hash_leaf(left_payload);
    let right_hash = hash_leaf(right_payload);
    let node_hash = hash_node(&left_hash, &right_hash);

    // Explicitly verify SHA256(0x00 || data) for leaves.
    let mut expected_leaf = Sha256::new();
    expected_leaf.update([LEAF_DOMAIN_TAG]);
    expected_leaf.update(left_payload);
    assert_eq!(left_hash.as_slice(), expected_leaf.finalize().as_slice());

    // Explicitly verify SHA256(0x01 || left || right) for internal nodes.
    let mut expected_node = Sha256::new();
    expected_node.update([NODE_DOMAIN_TAG]);
    expected_node.update(left_hash);
    expected_node.update(right_hash);
    assert_eq!(node_hash.as_slice(), expected_node.finalize().as_slice());

    // Second-preimage / leaf-vs-node confusion attack:
    // Treating `left_hash || right_hash` as a raw leaf MUST NOT collide with `hash_node(left, right)`.
    let mut concat = Vec::with_capacity(64);
    concat.extend_from_slice(&left_hash);
    concat.extend_from_slice(&right_hash);
    assert_ne!(hash_leaf(&concat), node_hash);
    assert_eq!(digest_to_hex(&node_hash).len(), 64);
}

#[test]
fn gate39_valid_inclusion_proofs_pass_for_all_tree_shapes() {
    let empty: &[&[u8]] = &[];
    assert!(MerkleTree::from_leaves(empty).is_none());

    // 1-leaf tree
    let single = MerkleTree::from_leaves(&[b"sole-artifact.tar.zst".as_slice()]).expect("1 leaf");
    let single_proof = single.generate_proof(0).expect("proof for index 0");
    assert!(single_proof.steps.is_empty());
    assert!(verify_inclusion_proof(
        b"sole-artifact.tar.zst",
        &single_proof,
        &single.root_hash()
    ));
    assert!(single.generate_proof(1).is_none());

    // 3-leaf tree (matches Gift44.sampleTree shape: node(node(0, 1), 2))
    let leaves_3: &[&[u8]] = &[
        b"gift-runtime-0.1.0.whl",
        b"gift-verifier-0.1.0.whl",
        b"slsa-provenance.intoto.jsonl",
    ];
    let tree_3 = MerkleTree::from_leaves(leaves_3).expect("3 leaves");
    assert_eq!(tree_3.leaf_count(), 3);
    assert_eq!(tree_3.leaf_path(1), Some([false, true].as_slice()));
    assert_eq!(
        tree_3.lookup_path(&[false, true]),
        Some(b"gift-verifier-0.1.0.whl".as_slice())
    );

    for (idx, leaf) in leaves_3.iter().enumerate() {
        let proof = tree_3.generate_proof(idx).expect("valid index");
        assert!(verify_inclusion_proof(leaf, &proof, &tree_3.root_hash()));
    }

    // 5-leaf tree (non-power-of-two)
    let leaves_5: &[&[u8]] = &[
        b"artifact-0",
        b"artifact-1",
        b"artifact-2",
        b"artifact-3",
        b"artifact-4",
    ];
    let tree_5 = MerkleTree::from_leaves(leaves_5).expect("5 leaves");
    for (idx, leaf) in leaves_5.iter().enumerate() {
        let proof = tree_5.generate_proof(idx).expect("valid index");
        assert!(verify_inclusion_proof(leaf, &proof, &tree_5.root_hash()));
    }
}

#[test]
fn gate39_single_bit_leaf_tampering_fails() {
    let leaves: &[&[u8]] = &[
        b"crate-a-sha256-payload",
        b"crate-b-sha256-payload",
        b"crate-c-sha256-payload",
        b"crate-d-sha256-payload",
    ];
    let tree = MerkleTree::from_leaves(leaves).expect("4 leaves");
    let root = tree.root_hash();

    for (idx, leaf) in leaves.iter().enumerate() {
        let proof = tree.generate_proof(idx).expect("proof");
        assert!(verify_inclusion_proof(leaf, &proof, &root));

        // Flip LSB of first byte.
        let mut flipped_first = leaf.to_vec();
        flipped_first[0] ^= 0x01;
        assert!(!verify_inclusion_proof(&flipped_first, &proof, &root));

        // Flip MSB of last byte.
        let mut flipped_last = leaf.to_vec();
        let last_pos = flipped_last.len() - 1;
        flipped_last[last_pos] ^= 0x80;
        assert!(!verify_inclusion_proof(&flipped_last, &proof, &root));

        // Updating the leaf by 1 bit in the tree strictly changes the root hash.
        let updated_tree = tree
            .update_leaf(idx, &flipped_first)
            .expect("update_leaf succeeds");
        assert_ne!(updated_tree.root_hash(), root);
        assert!(!verify_inclusion_proof(leaf, &proof, &updated_tree.root_hash()));
    }
}

#[test]
fn gate39_sibling_tampering_and_path_forgery_fail() {
    let leaves: &[&[u8]] = &[
        b"bin/gift-author-kernel",
        b"bin/gift-verifier",
        b"meta/cargo-vet.toml",
        b"meta/slsa-l4.intoto.jsonl",
    ];
    let tree = MerkleTree::from_leaves(leaves).expect("4 leaves");
    let root = tree.root_hash();

    let valid_proof = tree.generate_proof(1).expect("proof for leaf 1");
    assert!(verify_inclusion_proof(leaves[1], &valid_proof, &root));
    assert_eq!(valid_proof.steps.len(), 2);

    // 1. Single-bit tampering of every sibling digest along the proof path MUST fail.
    for step_idx in 0..valid_proof.steps.len() {
        let mut tampered_sibling = valid_proof.clone();
        tampered_sibling.steps[step_idx] = match tampered_sibling.steps[step_idx] {
            PathStep::GoLeft(mut sib) => {
                sib[0] ^= 0x01;
                PathStep::GoLeft(sib)
            }
            PathStep::GoRight(mut sib) => {
                sib[31] ^= 0x80;
                PathStep::GoRight(sib)
            }
        };
        assert!(!verify_inclusion_proof(leaves[1], &tampered_sibling, &root));
    }

    // 2. Flipping a step direction (GoLeft <-> GoRight) MUST fail.
    let mut flipped_dir = valid_proof.clone();
    flipped_dir.steps[0] = match flipped_dir.steps[0] {
        PathStep::GoLeft(sib) => PathStep::GoRight(sib),
        PathStep::GoRight(sib) => PathStep::GoLeft(sib),
    };
    assert!(!verify_inclusion_proof(leaves[1], &flipped_dir, &root));

    // 3. Truncated proof MUST fail.
    let mut truncated = valid_proof.clone();
    truncated.steps.pop();
    assert!(!verify_inclusion_proof(leaves[1], &truncated, &root));

    // 4. Forged extra step MUST fail.
    let mut extended = valid_proof.clone();
    extended.steps.push(PathStep::GoLeft([0u8; 32]));
    assert!(!verify_inclusion_proof(leaves[1], &extended, &root));
}

#[test]
fn gate39_slsa_l4_provenance_envelope_and_gfcas2_store_binding() {
    let source_tree = MerkleTree::from_leaves(&[
        b"src/lib.rs:rev1".as_slice(),
        b"src/merkle_slsa.rs:rev1".as_slice(),
    ])
    .expect("source tree");
    let recipe_tree = MerkleTree::from_leaves(&[
        b"rustc-1.85.0-hermetic".as_slice(),
        b"cargo-lock-sha256:pinned".as_slice(),
    ])
    .expect("recipe tree");
    let artifact_tree = MerkleTree::from_leaves(&[
        b"gift-runtime-0.1.0.whl".as_slice(),
        b"gift-verifier-0.1.0.whl".as_slice(),
    ])
    .expect("artifact tree");

    let prov = SlsaProvenance::new(source_tree, recipe_tree, artifact_tree);
    let prov_digest = prov.digest();

    // Artifact inclusion proof binds directly to the SLSA L4 provenance envelope digest.
    let art_proof = prov
        .generate_artifact_proof(1)
        .expect("artifact 1 proof");
    assert!(verify_inclusion_proof(
        b"gift-verifier-0.1.0.whl",
        &art_proof,
        &prov_digest
    ));

    // Single-bit tampering of artifact payload fails against SLSA L4 envelope digest.
    let mut tampered_art = b"gift-verifier-0.1.0.whl".to_vec();
    tampered_art[0] ^= 0x01;
    assert!(!verify_inclusion_proof(
        &tampered_art,
        &art_proof,
        &prov_digest
    ));

    // Source and recipe proofs also bind directly to `prov_digest`.
    let src_proof = prov.generate_source_proof(0).expect("source 0 proof");
    assert!(verify_inclusion_proof(
        b"src/lib.rs:rev1",
        &src_proof,
        &prov_digest
    ));
    let rec_proof = prov.generate_recipe_proof(1).expect("recipe 1 proof");
    assert!(verify_inclusion_proof(
        b"cargo-lock-sha256:pinned",
        &rec_proof,
        &prov_digest
    ));

    // GFCAS2 Content-Addressed Store invariant (`BTreeMap`-backed).
    let mut cas = ContentAddressedStore::new();
    let addr_a = cas.put(b"gift-verifier-0.1.0.whl".to_vec());
    let addr_b = cas.put(b"gift-verifier-0.1.0.whl".to_vec());
    assert_eq!(addr_a, addr_b);
    assert_eq!(cas.len(), 1);
    assert_eq!(cas.get(&addr_a), Some(b"gift-verifier-0.1.0.whl".as_slice()));
    assert!(cas.verify_integrity());
}
