//! 3-state Perceus RC / Drop / Reuse runtime & static pass model.
//!
//! Implements the MVS-2A Perceus ownership model from `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`:
//! - [`RcState`]: `Unique`, `Shared(u32)`, and `Frozen { active_views: u32, base_rc: u32 }`.
//! - Nested [`FrozenViewToken`] soundness via a saturating `active_views: u32` counter so exiting
//!   an inner `FrozenView` decrements `active_views` and ONLY releases write protection when
//!   `active_views == 0`.
//! - `forbid CowClone` (`never: CowClone` / `E-MEM-PROMOTE-FORBIDDEN`) runtime and static checker
//!   rejecting implicit copy-on-write clones on shared values with [`PerceusError::ForbiddenCowClone`].
//! - [`ReuseToken`] drop-specialization (`drop_reuse` returning `Some(ReuseToken)` if `Unique`,
//!   otherwise decrementing RC and returning `None`).

use core::fmt;
use gift_ir::diag::DiagCode;

/// 3-state Perceus reference-count and scoped-freeze model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RcState {
    /// Physically unique ownership (`rc == 1`, `active_views == 0`).
    /// Eligible for in-place mutation and [`ReuseToken`] drop-specialization.
    Unique,
    /// Shared reference count (`rc >= 2` when live; `0` denotes reclaimed/dropped).
    Shared(u32),
    /// Scoped read-only freeze active (`active_views >= 1`) over an object with `base_rc >= 1`.
    ///
    /// Uses a saturating `active_views: u32` counter (never a 1-bit flag) so nested `FrozenView`
    /// scopes decrement on inner exit and ONLY release write protection when `active_views == 0`.
    Frozen { active_views: u32, base_rc: u32 },
}

impl RcState {
    /// Returns the underlying reference count (`1` for `Unique`, `n` for `Shared(n)`,
    /// `base_rc` for `Frozen`).
    #[must_use]
    pub const fn ref_count(self) -> u32 {
        match self {
            Self::Unique => 1,
            Self::Shared(rc) => rc,
            Self::Frozen { base_rc, .. } => base_rc,
        }
    }

    /// Returns the number of active nested `FrozenView` scopes (`0` if not frozen).
    #[must_use]
    pub const fn active_views(self) -> u32 {
        match self {
            Self::Frozen { active_views, .. } => active_views,
            Self::Unique | Self::Shared(_) => 0,
        }
    }

    /// Returns `true` iff the object is uniquely owned and unfrozen, allowing in-place mutation
    /// and Perceus reuse.
    #[must_use]
    pub const fn is_unique_mutable(self) -> bool {
        matches!(self, Self::Unique)
    }

    /// Returns `true` iff at least one `FrozenView` is currently active.
    #[must_use]
    pub const fn is_frozen(self) -> bool {
        matches!(self, Self::Frozen { active_views, .. } if active_views > 0)
    }

    /// Returns `true` iff the object has been reclaimed (`Shared(0)`).
    #[must_use]
    pub const fn is_reclaimed(self) -> bool {
        matches!(self, Self::Shared(0))
    }

    /// Returns `true` iff more than one reference exists (`ref_count() > 1`).
    #[must_use]
    pub const fn is_shared(self) -> bool {
        self.ref_count() > 1
    }
}

/// Errors produced by Perceus runtime transitions and `forbid CowClone` checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerceusError {
    /// Implicit copy-on-write clone rejected under `forbid CowClone` (`E-MEM-PROMOTE-FORBIDDEN`).
    ForbiddenCowClone,
    /// Attempted in-place mutation while one or more `FrozenView` scopes remain active.
    MutateWhileFrozen { active_views: u32 },
    /// Attempted to drop or reuse the final reference while a `FrozenView` is still active.
    DropWhileFrozen { active_views: u32 },
    /// Attempted to exit a `FrozenView` when `active_views == 0`.
    FreezeUnderflow,
    /// Attempted to release a `FrozenViewToken` belonging to a different allocation.
    MismatchedViewToken { expected: u64, found: u64 },
    /// Attempted to use or clone an object that has already been reclaimed (`Shared(0)`).
    UseAfterDrop,
    /// Attempted to drop an object that has already been reclaimed (`Shared(0)`).
    DoubleDrop,
}

impl PerceusError {
    /// Maps this error to its canonical `gift-ir` diagnostic code when one applies.
    #[must_use]
    pub const fn diag_code(self) -> Option<DiagCode> {
        match self {
            Self::ForbiddenCowClone => Some(DiagCode::EMemPromoteForbidden),
            Self::MutateWhileFrozen { .. } | Self::DropWhileFrozen { .. } => {
                Some(DiagCode::EMemMoveWhileBorrowed)
            }
            Self::FreezeUnderflow
            | Self::MismatchedViewToken { .. }
            | Self::UseAfterDrop
            | Self::DoubleDrop => None,
        }
    }
}

impl fmt::Display for PerceusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::ForbiddenCowClone => {
                write!(f, "implicit CowClone forbidden on shared value (E-MEM-PROMOTE-FORBIDDEN)")
            }
            Self::MutateWhileFrozen { active_views } => {
                write!(f, "cannot mutate value while {active_views} FrozenView(s) remain active")
            }
            Self::DropWhileFrozen { active_views } => {
                write!(f, "cannot drop last reference while {active_views} FrozenView(s) remain active")
            }
            Self::FreezeUnderflow => write!(f, "FrozenView exit underflow: no active views"),
            Self::MismatchedViewToken { expected, found } => {
                write!(f, "FrozenView token mismatch: expected alloc {expected}, found {found}")
            }
            Self::UseAfterDrop => write!(f, "Perceus use-after-drop on reclaimed allocation"),
            Self::DoubleDrop => write!(f, "Perceus double-drop on reclaimed allocation"),
        }
    }
}

impl core::error::Error for PerceusError {}

/// Outcome of a Perceus `dec_rc` / `drop` operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropOutcome {
    /// Reference count was decremented; allocation remains live.
    Decremented,
    /// Reference count reached `0`; allocation is reclaimed.
    Deallocate,
    /// Reference count is saturated at `u32::MAX`; decrement is a sticky no-op.
    SaturatedNoOp,
}

/// Strategy selected when preparing a Perceus-managed value for mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MutationStrategy {
    /// Value is `Unique` (`rc == 1 && active_views == 0`); mutate directly in place.
    InPlace,
    /// Value is shared and `forbid_cow_clone == false`; clone into a fresh unique allocation.
    CowClone,
}

/// Token representing an active lexical `FrozenView` borrow on a [`PerceusObject`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrozenViewToken {
    /// Identifier of the allocation frozen by this view.
    pub alloc_id: u64,
}

/// Drop-specialization reuse token yielded when `drop_reuse` observes [`RcState::Unique`].
///
/// The memory block described by `ReuseToken` may be immediately reused in-place for a
/// subsequent constructor of compatible layout without hitting the allocator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReuseToken {
    /// Unique identifier of the reclaimed allocation slot.
    pub alloc_id: u64,
    /// Allocation size in bytes.
    pub size_bytes: usize,
    /// Allocation alignment in bytes.
    pub align_bytes: usize,
}

impl ReuseToken {
    /// Reuses this token to construct a fresh [`RcState::Unique`] [`PerceusObject`] if the
    /// requested layout fits within the reclaimed slot's size and alignment.
    #[must_use]
    pub const fn try_reuse(self, new_size_bytes: usize, new_align_bytes: usize) -> Option<PerceusObject> {
        if new_size_bytes <= self.size_bytes && new_align_bytes <= self.align_bytes {
            Some(PerceusObject {
                alloc_id: self.alloc_id,
                size_bytes: self.size_bytes,
                align_bytes: self.align_bytes,
                state: RcState::Unique,
            })
        } else {
            None
        }
    }
}

/// Perceus-managed heap object descriptor tracking [`RcState`] and layout metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PerceusObject {
    /// Unique allocation identifier.
    pub alloc_id: u64,
    /// Allocation size in bytes.
    pub size_bytes: usize,
    /// Allocation alignment in bytes.
    pub align_bytes: usize,
    /// Current 3-state Perceus RC / freeze state.
    pub state: RcState,
}

impl PerceusObject {
    /// Allocates a new uniquely owned object (`RcState::Unique`).
    #[must_use]
    pub const fn new_unique(alloc_id: u64, size_bytes: usize, align_bytes: usize) -> Self {
        Self {
            alloc_id,
            size_bytes,
            align_bytes,
            state: RcState::Unique,
        }
    }

    /// Returns the current [`RcState`].
    #[must_use]
    pub const fn state(&self) -> RcState {
        self.state
    }

    /// Duplicates a reference (`inc_rc`), saturating at `u32::MAX` to prevent wrap-around.
    pub fn dup(&mut self) -> Result<RcState, PerceusError> {
        match self.state {
            RcState::Unique => {
                self.state = RcState::Shared(2);
                Ok(self.state)
            }
            RcState::Shared(0) => Err(PerceusError::UseAfterDrop),
            RcState::Shared(rc) => {
                let next = rc.saturating_add(1);
                self.state = RcState::Shared(next);
                Ok(self.state)
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                let next_rc = base_rc.saturating_add(1);
                self.state = RcState::Frozen {
                    active_views,
                    base_rc: next_rc,
                };
                Ok(self.state)
            }
        }
    }

    /// Decrements the reference count without attempting reuse.
    pub fn dec_rc(&mut self) -> Result<DropOutcome, PerceusError> {
        match self.state {
            RcState::Unique => {
                self.state = RcState::Shared(0);
                Ok(DropOutcome::Deallocate)
            }
            RcState::Shared(0) => Err(PerceusError::DoubleDrop),
            RcState::Shared(1) => {
                self.state = RcState::Shared(0);
                Ok(DropOutcome::Deallocate)
            }
            RcState::Shared(2) => {
                self.state = RcState::Unique;
                Ok(DropOutcome::Decremented)
            }
            RcState::Shared(u32::MAX) => Ok(DropOutcome::SaturatedNoOp),
            RcState::Shared(rc) => {
                self.state = RcState::Shared(rc - 1);
                Ok(DropOutcome::Decremented)
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                if base_rc <= 1 {
                    return Err(PerceusError::DropWhileFrozen { active_views });
                }
                if base_rc == u32::MAX {
                    return Ok(DropOutcome::SaturatedNoOp);
                }
                self.state = RcState::Frozen {
                    active_views,
                    base_rc: base_rc - 1,
                };
                Ok(DropOutcome::Decremented)
            }
        }
    }

    /// Enters a nested `FrozenView` scope using a saturating `active_views: u32` counter.
    ///
    /// While `active_views > 0`, in-place writes and [`ReuseToken`] acquisition are forbidden.
    pub fn enter_frozen_view(&mut self) -> Result<FrozenViewToken, PerceusError> {
        match self.state {
            RcState::Unique => {
                self.state = RcState::Frozen {
                    active_views: 1,
                    base_rc: 1,
                };
                Ok(FrozenViewToken {
                    alloc_id: self.alloc_id,
                })
            }
            RcState::Shared(0) => Err(PerceusError::UseAfterDrop),
            RcState::Shared(rc) => {
                self.state = RcState::Frozen {
                    active_views: 1,
                    base_rc: rc,
                };
                Ok(FrozenViewToken {
                    alloc_id: self.alloc_id,
                })
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                self.state = RcState::Frozen {
                    active_views: active_views.saturating_add(1),
                    base_rc,
                };
                Ok(FrozenViewToken {
                    alloc_id: self.alloc_id,
                })
            }
        }
    }

    /// Exits a `FrozenView` scope, decrementing `active_views` and ONLY releasing write
    /// protection when `active_views == 0`.
    ///
    /// If `active_views` saturated at `u32::MAX`, the freeze remains permanently active to
    /// guarantee write protection can never be prematurely released.
    pub fn exit_frozen_view(&mut self, token: FrozenViewToken) -> Result<RcState, PerceusError> {
        if token.alloc_id != self.alloc_id {
            return Err(PerceusError::MismatchedViewToken {
                expected: self.alloc_id,
                found: token.alloc_id,
            });
        }
        match self.state {
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                if active_views == 0 {
                    return Err(PerceusError::FreezeUnderflow);
                }
                if active_views == u32::MAX {
                    // Saturated counter stays permanently frozen for soundness.
                    return Ok(self.state);
                }
                let remaining = active_views - 1;
                if remaining == 0 {
                    self.state = if base_rc <= 1 {
                        RcState::Unique
                    } else {
                        RcState::Shared(base_rc)
                    };
                } else {
                    self.state = RcState::Frozen {
                        active_views: remaining,
                        base_rc,
                    };
                }
                Ok(self.state)
            }
            RcState::Unique | RcState::Shared(_) => Err(PerceusError::FreezeUnderflow),
        }
    }

    /// Perceus drop-specialization:
    /// - If [`RcState::Unique`], consumes ownership and returns `Ok(Some(ReuseToken))`.
    /// - If shared (`Shared(n >= 2)` or `Frozen { base_rc > 1, .. }`), decrements RC and returns
    ///   `Ok(None)`.
    /// - If `Frozen` with `base_rc <= 1`, rejects with [`PerceusError::DropWhileFrozen`].
    /// - If already reclaimed (`Shared(0)`), rejects with [`PerceusError::DoubleDrop`].
    pub fn drop_reuse(&mut self) -> Result<Option<ReuseToken>, PerceusError> {
        match self.state {
            RcState::Unique => {
                self.state = RcState::Shared(0);
                Ok(Some(ReuseToken {
                    alloc_id: self.alloc_id,
                    size_bytes: self.size_bytes,
                    align_bytes: self.align_bytes,
                }))
            }
            RcState::Shared(0) => Err(PerceusError::DoubleDrop),
            RcState::Shared(1) => {
                // Defensive normalization: a single live reference behaves as Unique.
                self.state = RcState::Shared(0);
                Ok(Some(ReuseToken {
                    alloc_id: self.alloc_id,
                    size_bytes: self.size_bytes,
                    align_bytes: self.align_bytes,
                }))
            }
            RcState::Shared(2) => {
                self.state = RcState::Unique;
                Ok(None)
            }
            RcState::Shared(u32::MAX) => Ok(None),
            RcState::Shared(rc) => {
                self.state = RcState::Shared(rc - 1);
                Ok(None)
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                if base_rc <= 1 {
                    return Err(PerceusError::DropWhileFrozen { active_views });
                }
                if base_rc != u32::MAX {
                    self.state = RcState::Frozen {
                        active_views,
                        base_rc: base_rc - 1,
                    };
                }
                Ok(None)
            }
        }
    }

    /// Checks whether this object can be mutated directly or requires a Copy-on-Write clone.
    ///
    /// When `forbid_cow_clone` is `true` (e.g., Zone A / `never: CowClone`), any mutation on a
    /// shared value returns [`PerceusError::ForbiddenCowClone`].
    pub fn prepare_mutation(
        &mut self,
        forbid_cow_clone: bool,
    ) -> Result<MutationStrategy, PerceusError> {
        match self.state {
            RcState::Unique => Ok(MutationStrategy::InPlace),
            RcState::Shared(0) => Err(PerceusError::UseAfterDrop),
            RcState::Shared(1) => {
                self.state = RcState::Unique;
                Ok(MutationStrategy::InPlace)
            }
            RcState::Shared(_) => {
                if forbid_cow_clone {
                    Err(PerceusError::ForbiddenCowClone)
                } else {
                    // Detach one reference from the shared allocation; caller owns the fresh clone.
                    let _ = self.dec_rc()?;
                    Ok(MutationStrategy::CowClone)
                }
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                if base_rc > 1 && forbid_cow_clone {
                    Err(PerceusError::ForbiddenCowClone)
                } else {
                    Err(PerceusError::MutateWhileFrozen { active_views })
                }
            }
        }
    }
}

/// Static uniqueness abstract lattice `U = {Bottom, Unique, Shared}` from Spec 03 §1.4.
///
/// Ordered `Bottom <= Unique <= Shared`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Uniqueness {
    /// Unreachable / bottom element.
    #[default]
    Bottom,
    /// Statically proven unique (`Unique_1`).
    Unique,
    /// Statically shared or unknown (`Shared_omega`).
    Shared,
}

impl Uniqueness {
    /// Lattice join (least upper bound).
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Shared, _) | (_, Self::Shared) => Self::Shared,
            (Self::Unique, _) | (_, Self::Unique) => Self::Unique,
            (Self::Bottom, Self::Bottom) => Self::Bottom,
        }
    }

    /// Deep-uniqueness zero-promotion law: computes effective uniqueness along a projection
    /// path `x.f_1...f_k` as the join over all prefixes.
    #[must_use]
    pub fn effective_path(prefix_uniqueness: &[Self]) -> Self {
        let mut acc = Self::Bottom;
        for &u in prefix_uniqueness {
            acc = acc.join(u);
        }
        acc
    }
}

/// Static `forbid CowClone` (`never: CowClone`) checker for Perceus lowering passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CowClonePolicy {
    /// When `true` (mandatory in Zone A / `never: CowClone`), implicit CoW clones are rejected.
    pub forbid_cow_clone: bool,
}

impl CowClonePolicy {
    /// Strict policy rejecting all implicit `CowClone` insertions (Zone A default).
    pub const FORBID: Self = Self {
        forbid_cow_clone: true,
    };

    /// Permissive policy allowing implicit `CowClone` fallback (Zone B / C).
    pub const ALLOW: Self = Self {
        forbid_cow_clone: false,
    };

    /// Validates a mutation site against the static [`Uniqueness`] of the target place.
    pub const fn check_static_mutation(
        self,
        uniqueness: Uniqueness,
    ) -> Result<MutationStrategy, PerceusError> {
        match uniqueness {
            Uniqueness::Bottom | Uniqueness::Unique => Ok(MutationStrategy::InPlace),
            Uniqueness::Shared => {
                if self.forbid_cow_clone {
                    Err(PerceusError::ForbiddenCowClone)
                } else {
                    Ok(MutationStrategy::CowClone)
                }
            }
        }
    }

    /// Validates a deep projection path `x.f_1...f_k` against the zero-promotion law.
    pub fn check_path_mutation(
        self,
        prefix_uniqueness: &[Uniqueness],
    ) -> Result<MutationStrategy, PerceusError> {
        let eff = Uniqueness::effective_path(prefix_uniqueness);
        self.check_static_mutation(eff)
    }

    /// Validates a runtime [`RcState`] mutation under this policy.
    pub const fn check_runtime_state(
        self,
        state: RcState,
    ) -> Result<MutationStrategy, PerceusError> {
        match state {
            RcState::Unique => Ok(MutationStrategy::InPlace),
            RcState::Shared(0) => Err(PerceusError::UseAfterDrop),
            RcState::Shared(1) => Ok(MutationStrategy::InPlace),
            RcState::Shared(_) => {
                if self.forbid_cow_clone {
                    Err(PerceusError::ForbiddenCowClone)
                } else {
                    Ok(MutationStrategy::CowClone)
                }
            }
            RcState::Frozen {
                active_views,
                base_rc,
            } => {
                if base_rc > 1 && self.forbid_cow_clone {
                    Err(PerceusError::ForbiddenCowClone)
                } else {
                    Err(PerceusError::MutateWhileFrozen { active_views })
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_frozen_view_soundness_requires_zero_active_views() {
        let mut obj = PerceusObject::new_unique(42, 64, 8);
        assert!(obj.state().is_unique_mutable());

        // Enter outer FrozenView -> active_views = 1.
        let outer = obj.enter_frozen_view().expect("outer view succeeds");
        assert_eq!(
            obj.state(),
            RcState::Frozen {
                active_views: 1,
                base_rc: 1
            }
        );
        assert!(!obj.state().is_unique_mutable());
        assert_eq!(
            obj.prepare_mutation(false),
            Err(PerceusError::MutateWhileFrozen { active_views: 1 })
        );

        // Enter inner FrozenView -> active_views = 2.
        let inner = obj.enter_frozen_view().expect("inner view succeeds");
        assert_eq!(
            obj.state(),
            RcState::Frozen {
                active_views: 2,
                base_rc: 1
            }
        );

        // Exiting inner view MUST NOT release write protection!
        let after_inner = obj.exit_frozen_view(inner).expect("inner exit succeeds");
        assert_eq!(
            after_inner,
            RcState::Frozen {
                active_views: 1,
                base_rc: 1
            }
        );
        assert!(obj.state().is_frozen());
        assert!(!obj.state().is_unique_mutable());
        assert_eq!(
            obj.prepare_mutation(false),
            Err(PerceusError::MutateWhileFrozen { active_views: 1 })
        );
        assert_eq!(
            obj.drop_reuse(),
            Err(PerceusError::DropWhileFrozen { active_views: 1 })
        );

        // Exiting outer view brings active_views to 0 -> restores Unique write access.
        let after_outer = obj.exit_frozen_view(outer).expect("outer exit succeeds");
        assert_eq!(after_outer, RcState::Unique);
        assert!(obj.state().is_unique_mutable());
        assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));
    }

    #[test]
    fn nested_frozen_view_saturates_without_wrapping() {
        let mut obj = PerceusObject {
            alloc_id: 7,
            size_bytes: 32,
            align_bytes: 8,
            state: RcState::Frozen {
                active_views: u32::MAX,
                base_rc: 1,
            },
        };
        let tok = obj.enter_frozen_view().expect("saturating enter succeeds");
        assert_eq!(obj.state().active_views(), u32::MAX);

        // Saturated freeze stays permanently frozen rather than wrapping or unlocking early.
        let after = obj.exit_frozen_view(tok).expect("exit on saturated succeeds");
        assert_eq!(
            after,
            RcState::Frozen {
                active_views: u32::MAX,
                base_rc: 1
            }
        );
        assert!(obj.state().is_frozen());
    }

    #[test]
    fn unique_in_place_reuse_and_shared_drop_reuse() {
        // Unique object yields Some(ReuseToken) and can be reused in-place.
        let mut unique_obj = PerceusObject::new_unique(100, 128, 16);
        let token = unique_obj
            .drop_reuse()
            .expect("drop_reuse on Unique succeeds")
            .expect("Unique yields Some(ReuseToken)");
        assert_eq!(
            token,
            ReuseToken {
                alloc_id: 100,
                size_bytes: 128,
                align_bytes: 16,
            }
        );
        assert!(unique_obj.state().is_reclaimed());
        assert_eq!(unique_obj.drop_reuse(), Err(PerceusError::DoubleDrop));

        // Reuse succeeds for compatible layout and fails for oversized layout.
        assert!(token.try_reuse(256, 16).is_none());
        let reused = token.try_reuse(64, 8).expect("compatible layout reuses");
        assert_eq!(reused.alloc_id, 100);
        assert_eq!(reused.state(), RcState::Unique);

        // Shared object decrements RC and returns None until Unique.
        let mut shared_obj = PerceusObject::new_unique(200, 64, 8);
        shared_obj.dup().expect("dup to rc=2");
        shared_obj.dup().expect("dup to rc=3");
        assert_eq!(shared_obj.state(), RcState::Shared(3));

        assert_eq!(shared_obj.drop_reuse(), Ok(None));
        assert_eq!(shared_obj.state(), RcState::Shared(2));

        assert_eq!(shared_obj.drop_reuse(), Ok(None));
        assert_eq!(shared_obj.state(), RcState::Unique);

        let final_tok = shared_obj
            .drop_reuse()
            .expect("final drop_reuse succeeds")
            .expect("last owner gets ReuseToken");
        assert_eq!(final_tok.alloc_id, 200);
    }

    #[test]
    fn forbid_cow_clone_rejects_shared_and_allows_unique() {
        let mut obj = PerceusObject::new_unique(9, 48, 8);

        // Unique value succeeds even with forbid_cow_clone = true.
        assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));

        // Sharing the value makes implicit CoW clone illegal under forbid_cow_clone = true.
        obj.dup().expect("dup to Shared(2)");
        assert_eq!(obj.state(), RcState::Shared(2));
        let err = obj
            .prepare_mutation(true)
            .expect_err("forbid_cow_clone must reject shared mutation");
        assert_eq!(err, PerceusError::ForbiddenCowClone);
        assert_eq!(err.diag_code(), Some(DiagCode::EMemPromoteForbidden));
        // RC must remain unchanged after rejected mutation.
        assert_eq!(obj.state(), RcState::Shared(2));

        // Permissive policy allows CoW clone and decrements the shared handle.
        assert_eq!(obj.prepare_mutation(false), Ok(MutationStrategy::CowClone));
        assert_eq!(obj.state(), RcState::Unique);

        // Static deep-uniqueness zero-promotion check.
        assert_eq!(
            CowClonePolicy::FORBID.check_path_mutation(&[Uniqueness::Unique, Uniqueness::Unique]),
            Ok(MutationStrategy::InPlace)
        );
        assert_eq!(
            CowClonePolicy::FORBID.check_path_mutation(&[Uniqueness::Shared, Uniqueness::Unique]),
            Err(PerceusError::ForbiddenCowClone)
        );
        assert_eq!(
            CowClonePolicy::ALLOW.check_path_mutation(&[Uniqueness::Shared, Uniqueness::Unique]),
            Ok(MutationStrategy::CowClone)
        );
    }

    #[test]
    fn frozen_shared_restores_shared_after_views_exit() {
        let mut obj = PerceusObject::new_unique(55, 32, 8);
        let tok = obj.enter_frozen_view().expect("freeze unique");
        obj.dup().expect("dup while frozen");
        assert_eq!(
            obj.state(),
            RcState::Frozen {
                active_views: 1,
                base_rc: 2
            }
        );

        // Under forbid_cow_clone, mutating a frozen shared object reports ForbiddenCowClone.
        assert_eq!(
            obj.prepare_mutation(true),
            Err(PerceusError::ForbiddenCowClone)
        );

        // Exiting the view restores Shared(2), NOT Unique.
        assert_eq!(obj.exit_frozen_view(tok), Ok(RcState::Shared(2)));
    }
}
