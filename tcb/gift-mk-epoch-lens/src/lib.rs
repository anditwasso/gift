// SPDX-License-Identifier: MPL-2.0
//! Tier 2 Profile: epoch migration and bidirectional Lens conservation audit micro-kernel.

#![no_std]
#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(clippy::indexing_slicing, clippy::unwrap_used, clippy::expect_used)
)]

use core::marker::PhantomData;
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 7 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(7) {
    Some(id) => id,
    None => loop {},
};

const LENS_DOMAIN_TAG: &[u8] = b"GIFT-MK-EPOCH-LENS-V1\0";

/// Stable wire field tag (`#N`) carried across schema epochs.
pub type WireTag = u32;

/// Explicit migration rule for a single non-tombstone `V1` wire tag.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum TagTransition {
    /// Migrate active `V1` wire tag `#from` to active `V2` wire tag `#to`.
    Map { from: WireTag, to: WireTag },
    /// Permanently retire `V1` wire tag `#tag` (`#k: _`).
    Tombstone { tag: WireTag },
}

/// Typed schema migration descriptor audited by [`verify_epoch_lens`].
#[derive(Debug, PartialEq, Eq)]
pub struct EpochLens<'a, V1, V2> {
    pub v1_epoch: u64,
    pub v2_epoch: u64,
    pub v1_tags: &'a [WireTag],
    pub v1_tombstones: &'a [WireTag],
    pub v2_tags: &'a [WireTag],
    pub v2_tombstones: &'a [WireTag],
    pub transitions: &'a [TagTransition],
    pub v1_conservation_hash: [u8; 32],
    pub v2_conservation_hash: [u8; 32],
    _versions: PhantomData<fn() -> (V1, V2)>,
}

impl<V1, V2> Copy for EpochLens<'_, V1, V2> {}
impl<V1, V2> Clone for EpochLens<'_, V1, V2> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, V1, V2> EpochLens<'a, V1, V2> {
    /// Constructs an [`EpochLens`] schema migration descriptor between `V1` and `V2`.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub const fn new(
        v1_epoch: u64,
        v2_epoch: u64,
        v1_tags: &'a [WireTag],
        v1_tombstones: &'a [WireTag],
        v2_tags: &'a [WireTag],
        v2_tombstones: &'a [WireTag],
        transitions: &'a [TagTransition],
        v1_conservation_hash: [u8; 32],
        v2_conservation_hash: [u8; 32],
    ) -> Self {
        Self {
            v1_epoch,
            v2_epoch,
            v1_tags,
            v1_tombstones,
            v2_tags,
            v2_tombstones,
            transitions,
            v1_conservation_hash,
            v2_conservation_hash,
            _versions: PhantomData,
        }
    }

    /// Audits this epoch migration lens and returns an attested `gift_tcb_core` verdict.
    ///
    /// # Errors
    /// Propagates any [`EpochLensError`] returned by [`verify_epoch_lens`].
    pub fn verify(&self) -> Result<EpochLensVerdict, EpochLensError> {
        verify_epoch_lens(self)
    }
}

/// Fail-closed rejection reasons for `EpochLens<V1, V2>` verification.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EpochLensError {
    NonMonotonicEpoch { v1: u64, v2: u64 },
    EmptyConservationHash,
    ConservationHashMismatch,
    DuplicateV1Tag(WireTag),
    DuplicateV2Tag(WireTag),
    TombstoneReused(WireTag),
    TombstoneDropped(WireTag),
    UnmappedV1Tag(WireTag),
    DuplicateTransition(WireTag),
    UnknownV1SourceTag(WireTag),
    UnknownV2TargetTag(WireTag),
    DuplicateV2TargetTag(WireTag),
    MissingV2Tombstone(WireTag),
}

/// Attested verification verdict sealed with a `gift_tcb_core::CoreReceipt`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct EpochLensVerdict {
    pub receipt: CoreReceipt,
    pub v1_epoch: u64,
    pub v2_epoch: u64,
    pub mapped_count: usize,
    pub tombstoned_count: usize,
}

impl EpochLensVerdict {
    /// Returns the attested [`EvidenceLevel`] carried by this verdict.
    #[must_use]
    pub const fn evidence(&self) -> EvidenceLevel {
        self.receipt.evidence()
    }
}

fn find_duplicate(slice: &[WireTag]) -> Option<WireTag> {
    for (i, &tag) in slice.iter().enumerate() {
        if let Some(rest) = i.checked_add(1).and_then(|next| slice.get(next..))
            && rest.contains(&tag)
        {
            return Some(tag);
        }
    }
    None
}

fn hash_tag_slice(h: &mut Sha256, tags: &[WireTag]) {
    h.update(&(tags.len() as u64).to_le_bytes());
    for &tag in tags {
        h.update(&tag.to_le_bytes());
    }
}

fn compute_lens_commitment<V1, V2>(lens: &EpochLens<'_, V1, V2>) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(LENS_DOMAIN_TAG);
    h.update(&lens.v1_epoch.to_le_bytes());
    h.update(&lens.v2_epoch.to_le_bytes());
    hash_tag_slice(&mut h, lens.v1_tags);
    hash_tag_slice(&mut h, lens.v1_tombstones);
    hash_tag_slice(&mut h, lens.v2_tags);
    hash_tag_slice(&mut h, lens.v2_tombstones);
    h.update(&(lens.transitions.len() as u64).to_le_bytes());
    for &tr in lens.transitions {
        match tr {
            TagTransition::Map { from, to } => {
                h.update(&[0u8]);
                h.update(&from.to_le_bytes());
                h.update(&to.to_le_bytes());
            }
            TagTransition::Tombstone { tag } => {
                h.update(&[1u8]);
                h.update(&tag.to_le_bytes());
            }
        }
    }
    h.update(&lens.v1_conservation_hash);
    h.update(&lens.v2_conservation_hash);
    h.finalize()
}

/// Verifies an `EpochLens<V1, V2>` migration and returns a `CoreReceipt`-attested verdict.
///
/// # Errors
/// Returns [`EpochLensError`] if epochs are non-monotonic, conservation hashes are
/// zero or mismatched, tags/targets duplicate or reuse tombstones, or any `V1` tag
/// lacks a unique transition.
pub fn verify_epoch_lens<V1, V2>(
    lens: &EpochLens<'_, V1, V2>,
) -> Result<EpochLensVerdict, EpochLensError> {
    // (c) Strict epoch monotonicity: v2_epoch > v1_epoch.
    if lens.v2_epoch <= lens.v1_epoch {
        return Err(EpochLensError::NonMonotonicEpoch {
            v1: lens.v1_epoch,
            v2: lens.v2_epoch,
        });
    }
    // (d) Conservation invariant hash must be non-zero and preserved across migration.
    if lens.v1_conservation_hash == [0u8; 32] {
        return Err(EpochLensError::EmptyConservationHash);
    }
    if lens.v1_conservation_hash != lens.v2_conservation_hash {
        return Err(EpochLensError::ConservationHashMismatch);
    }
    if let Some(dup) = find_duplicate(lens.v1_tags) {
        return Err(EpochLensError::DuplicateV1Tag(dup));
    }
    if let Some(dup) = find_duplicate(lens.v2_tags) {
        return Err(EpochLensError::DuplicateV2Tag(dup));
    }
    // (b) Zero wire tag reuse across tombstones, and tombstones are monotonic.
    for &tomb in lens.v1_tombstones {
        if lens.v1_tags.contains(&tomb) || lens.v2_tags.contains(&tomb) {
            return Err(EpochLensError::TombstoneReused(tomb));
        }
        if !lens.v2_tombstones.contains(&tomb) {
            return Err(EpochLensError::TombstoneDropped(tomb));
        }
    }
    for &tomb in lens.v2_tombstones {
        if lens.v2_tags.contains(&tomb) {
            return Err(EpochLensError::TombstoneReused(tomb));
        }
    }
    // Validate transition sources, targets, tombstone non-reuse, and injectivity.
    for (idx, &tr) in lens.transitions.iter().enumerate() {
        match tr {
            TagTransition::Map { from, to } => {
                if !lens.v1_tags.contains(&from) {
                    return Err(EpochLensError::UnknownV1SourceTag(from));
                }
                if lens.v1_tombstones.contains(&to) || lens.v2_tombstones.contains(&to) {
                    return Err(EpochLensError::TombstoneReused(to));
                }
                if !lens.v2_tags.contains(&to) {
                    return Err(EpochLensError::UnknownV2TargetTag(to));
                }
                if let Some(rest) = idx
                    .checked_add(1)
                    .and_then(|next| lens.transitions.get(next..))
                {
                    for &other in rest {
                        if let TagTransition::Map { to: other_to, .. } = other
                            && other_to == to
                        {
                            return Err(EpochLensError::DuplicateV2TargetTag(to));
                        }
                    }
                }
            }
            TagTransition::Tombstone { tag } => {
                if !lens.v1_tags.contains(&tag) {
                    return Err(EpochLensError::UnknownV1SourceTag(tag));
                }
                if lens.v2_tags.contains(&tag) {
                    return Err(EpochLensError::TombstoneReused(tag));
                }
                if !lens.v2_tombstones.contains(&tag) {
                    return Err(EpochLensError::MissingV2Tombstone(tag));
                }
            }
        }
    }
    // (a) Every non-tombstone V1 wire tag is either mapped to V2 or explicitly tombstoned.
    let mut mapped_count = 0usize;
    let mut tombstoned_count = 0usize;
    for &v1_tag in lens.v1_tags {
        let mut matches = 0usize;
        for &tr in lens.transitions {
            match tr {
                TagTransition::Map { from, .. } if from == v1_tag => {
                    matches = matches
                        .checked_add(1)
                        .ok_or(EpochLensError::DuplicateTransition(v1_tag))?;
                    mapped_count = mapped_count
                        .checked_add(1)
                        .ok_or(EpochLensError::DuplicateTransition(v1_tag))?;
                }
                TagTransition::Tombstone { tag } if tag == v1_tag => {
                    matches = matches
                        .checked_add(1)
                        .ok_or(EpochLensError::DuplicateTransition(v1_tag))?;
                    tombstoned_count = tombstoned_count
                        .checked_add(1)
                        .ok_or(EpochLensError::DuplicateTransition(v1_tag))?;
                }
                _ => {}
            }
        }
        if matches == 0 {
            return Err(EpochLensError::UnmappedV1Tag(v1_tag));
        }
        if matches > 1 {
            return Err(EpochLensError::DuplicateTransition(v1_tag));
        }
    }
    let commitment = compute_lens_commitment(lens);
    let receipt = CoreReceipt::seal(MK_ID, EvidenceLevel::Proven, &commitment);
    Ok(EpochLensVerdict {
        receipt,
        v1_epoch: lens.v1_epoch,
        v2_epoch: lens.v2_epoch,
        mapped_count,
        tombstoned_count,
    })
}

/// Legacy Baseline fail-closed stub retained for compatibility.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}
