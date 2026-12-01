//! 3-state Perceus RC / Drop / Reuse runtime & static pass model
//! (`spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md`).

use core::fmt;
use gift_ir::diag::DiagCode;

/// 3-state Perceus reference-count and scoped-freeze model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RcState {
    Unique,
    Shared(u32),
    Frozen { active_views: u32, base_rc: u32 },
}

impl RcState {
    #[must_use]
    pub const fn ref_count(self) -> u32 {
        match self {
            Self::Unique => 1,
            Self::Shared(rc) => rc,
            Self::Frozen { base_rc, .. } => base_rc,
        }
    }
    #[must_use]
    pub const fn active_views(self) -> u32 {
        match self {
            Self::Frozen { active_views, .. } => active_views,
            Self::Unique | Self::Shared(_) => 0,
        }
    }
    #[must_use]
    pub const fn is_unique_mutable(self) -> bool {
        matches!(self, Self::Unique)
    }
    #[must_use]
    pub const fn is_frozen(self) -> bool {
        matches!(self, Self::Frozen { active_views, .. } if active_views > 0)
    }
    #[must_use]
    pub const fn is_reclaimed(self) -> bool {
        matches!(self, Self::Shared(0))
    }
    #[must_use]
    pub const fn is_shared(self) -> bool {
        self.ref_count() > 1
    }
}

/// Errors produced by Perceus runtime transitions and `forbid CowClone` checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PerceusError {
    ForbiddenCowClone,
    MutateWhileFrozen { active_views: u32 },
    DropWhileFrozen { active_views: u32 },
    FreezeUnderflow,
    MismatchedViewToken { expected: u64, found: u64 },
    UseAfterDrop,
    DoubleDrop,
}

impl PerceusError {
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
            Self::ForbiddenCowClone => write!(
                f,
                "implicit CowClone forbidden on shared value (E-MEM-PROMOTE-FORBIDDEN)"
            ),
            Self::MutateWhileFrozen { active_views } => {
                write!(
                    f,
                    "cannot mutate value while {active_views} FrozenView(s) remain active"
                )
            }
            Self::DropWhileFrozen { active_views } => {
                write!(
                    f,
                    "cannot drop last reference while {active_views} FrozenView(s) remain active"
                )
            }
            Self::FreezeUnderflow => write!(f, "FrozenView exit underflow: no active views"),
            Self::MismatchedViewToken { expected, found } => {
                write!(
                    f,
                    "FrozenView token mismatch: expected alloc {expected}, found {found}"
                )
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
    Decremented,
    Deallocate,
    SaturatedNoOp,
}

/// Strategy selected when preparing a Perceus-managed value for mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MutationStrategy {
    InPlace,
    CowClone,
}

/// Token representing an active lexical `FrozenView` borrow on a [`PerceusObject`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrozenViewToken {
    pub alloc_id: u64,
}

/// Drop-specialization reuse token yielded when `drop_reuse` observes [`RcState::Unique`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReuseToken {
    pub alloc_id: u64,
    pub size_bytes: usize,
    pub align_bytes: usize,
}

impl ReuseToken {
    #[must_use]
    pub const fn try_reuse(
        self,
        new_size_bytes: usize,
        new_align_bytes: usize,
    ) -> Option<PerceusObject> {
        if new_size_bytes <= self.size_bytes && new_align_bytes <= self.align_bytes {
            Some(PerceusObject::new_unique(
                self.alloc_id,
                self.size_bytes,
                self.align_bytes,
            ))
        } else {
            None
        }
    }
}

/// Perceus-managed heap object descriptor tracking [`RcState`] and layout metadata.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PerceusObject {
    pub alloc_id: u64,
    pub size_bytes: usize,
    pub align_bytes: usize,
    pub state: RcState,
}

impl PerceusObject {
    #[must_use]
    pub const fn new_unique(alloc_id: u64, size_bytes: usize, align_bytes: usize) -> Self {
        Self {
            alloc_id,
            size_bytes,
            align_bytes,
            state: RcState::Unique,
        }
    }
    #[must_use]
    pub const fn state(&self) -> RcState {
        self.state
    }

    /// Duplicates a reference (`inc_rc`), saturating at `u32::MAX`.
    pub fn dup(&mut self) -> Result<RcState, PerceusError> {
        self.state = match self.state {
            RcState::Shared(0) => return Err(PerceusError::UseAfterDrop),
            RcState::Unique => RcState::Shared(2),
            RcState::Shared(rc) => RcState::Shared(rc.saturating_add(1)),
            RcState::Frozen {
                active_views,
                base_rc,
            } => RcState::Frozen {
                active_views,
                base_rc: base_rc.saturating_add(1),
            },
        };
        Ok(self.state)
    }

    /// Decrements the reference count without attempting reuse.
    pub fn dec_rc(&mut self) -> Result<DropOutcome, PerceusError> {
        match self.state {
            RcState::Shared(0) => Err(PerceusError::DoubleDrop),
            RcState::Unique | RcState::Shared(1) => {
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
    pub fn enter_frozen_view(&mut self) -> Result<FrozenViewToken, PerceusError> {
        self.state = match self.state {
            RcState::Shared(0) => return Err(PerceusError::UseAfterDrop),
            RcState::Unique => RcState::Frozen {
                active_views: 1,
                base_rc: 1,
            },
            RcState::Shared(base_rc) => RcState::Frozen {
                active_views: 1,
                base_rc,
            },
            RcState::Frozen {
                active_views,
                base_rc,
            } => RcState::Frozen {
                active_views: active_views.saturating_add(1),
                base_rc,
            },
        };
        Ok(FrozenViewToken {
            alloc_id: self.alloc_id,
        })
    }

    /// Exits a `FrozenView` scope, releasing write protection only when `active_views == 0`.
    pub fn exit_frozen_view(&mut self, token: FrozenViewToken) -> Result<RcState, PerceusError> {
        if token.alloc_id != self.alloc_id {
            return Err(PerceusError::MismatchedViewToken {
                expected: self.alloc_id,
                found: token.alloc_id,
            });
        }
        let RcState::Frozen {
            active_views,
            base_rc,
        } = self.state
        else {
            return Err(PerceusError::FreezeUnderflow);
        };
        if active_views == 0 {
            return Err(PerceusError::FreezeUnderflow);
        }
        if active_views != u32::MAX {
            self.state = match active_views - 1 {
                0 if base_rc <= 1 => RcState::Unique,
                0 => RcState::Shared(base_rc),
                remaining => RcState::Frozen {
                    active_views: remaining,
                    base_rc,
                },
            };
        }
        Ok(self.state)
    }

    /// Perceus drop-specialization: returns `Ok(Some(ReuseToken))` iff uniquely owned.
    pub fn drop_reuse(&mut self) -> Result<Option<ReuseToken>, PerceusError> {
        match self.dec_rc()? {
            DropOutcome::Deallocate => Ok(Some(ReuseToken {
                alloc_id: self.alloc_id,
                size_bytes: self.size_bytes,
                align_bytes: self.align_bytes,
            })),
            DropOutcome::Decremented | DropOutcome::SaturatedNoOp => Ok(None),
        }
    }

    /// Checks whether this object can be mutated directly or requires a Copy-on-Write clone.
    pub fn prepare_mutation(
        &mut self,
        forbid_cow_clone: bool,
    ) -> Result<MutationStrategy, PerceusError> {
        let strategy = CowClonePolicy { forbid_cow_clone }.check_runtime_state(self.state)?;
        match (strategy, self.state) {
            (MutationStrategy::InPlace, RcState::Shared(1)) => self.state = RcState::Unique,
            (MutationStrategy::CowClone, _) => {
                let _ = self.dec_rc()?;
            }
            _ => {}
        }
        Ok(strategy)
    }
}

/// Static uniqueness abstract lattice `U = {Bottom, Unique, Shared}` (`Bottom <= Unique <= Shared`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Uniqueness {
    #[default]
    Bottom,
    Unique,
    Shared,
}

impl Uniqueness {
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Shared, _) | (_, Self::Shared) => Self::Shared,
            (Self::Unique, _) | (_, Self::Unique) => Self::Unique,
            (Self::Bottom, Self::Bottom) => Self::Bottom,
        }
    }
    #[must_use]
    pub fn effective_path(prefix_uniqueness: &[Self]) -> Self {
        prefix_uniqueness
            .iter()
            .copied()
            .fold(Self::Bottom, Self::join)
    }
}

/// Static `forbid CowClone` (`never: CowClone`) checker for Perceus lowering passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CowClonePolicy {
    pub forbid_cow_clone: bool,
}

impl CowClonePolicy {
    pub const FORBID: Self = Self {
        forbid_cow_clone: true,
    };
    pub const ALLOW: Self = Self {
        forbid_cow_clone: false,
    };

    pub const fn check_static_mutation(
        self,
        uniqueness: Uniqueness,
    ) -> Result<MutationStrategy, PerceusError> {
        match uniqueness {
            Uniqueness::Bottom | Uniqueness::Unique => Ok(MutationStrategy::InPlace),
            Uniqueness::Shared if self.forbid_cow_clone => Err(PerceusError::ForbiddenCowClone),
            Uniqueness::Shared => Ok(MutationStrategy::CowClone),
        }
    }

    pub fn check_path_mutation(
        self,
        prefix_uniqueness: &[Uniqueness],
    ) -> Result<MutationStrategy, PerceusError> {
        self.check_static_mutation(Uniqueness::effective_path(prefix_uniqueness))
    }

    pub const fn check_runtime_state(
        self,
        state: RcState,
    ) -> Result<MutationStrategy, PerceusError> {
        match state {
            RcState::Unique | RcState::Shared(1) => Ok(MutationStrategy::InPlace),
            RcState::Shared(0) => Err(PerceusError::UseAfterDrop),
            RcState::Shared(_) if self.forbid_cow_clone => Err(PerceusError::ForbiddenCowClone),
            RcState::Shared(_) => Ok(MutationStrategy::CowClone),
            RcState::Frozen { base_rc, .. } if base_rc > 1 && self.forbid_cow_clone => {
                Err(PerceusError::ForbiddenCowClone)
            }
            RcState::Frozen { active_views, .. } => {
                Err(PerceusError::MutateWhileFrozen { active_views })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn frozen(active_views: u32, base_rc: u32) -> RcState {
        RcState::Frozen {
            active_views,
            base_rc,
        }
    }

    #[test]
    fn nested_frozen_view_soundness_requires_zero_active_views() {
        let mut obj = PerceusObject::new_unique(42, 64, 8);
        assert!(obj.state().is_unique_mutable());
        let outer = obj.enter_frozen_view().expect("outer view succeeds");
        assert_eq!(obj.state(), frozen(1, 1));
        assert!(!obj.state().is_unique_mutable());
        assert_eq!(
            obj.prepare_mutation(false),
            Err(PerceusError::MutateWhileFrozen { active_views: 1 })
        );

        let inner = obj.enter_frozen_view().expect("inner view succeeds");
        assert_eq!(obj.state(), frozen(2, 1));
        assert_eq!(
            obj.exit_frozen_view(inner).expect("inner exit succeeds"),
            frozen(1, 1)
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

        assert_eq!(
            obj.exit_frozen_view(outer).expect("outer exit succeeds"),
            RcState::Unique
        );
        assert!(obj.state().is_unique_mutable());
        assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));
    }

    #[test]
    fn nested_frozen_view_saturates_without_wrapping() {
        let mut obj = PerceusObject {
            alloc_id: 7,
            size_bytes: 32,
            align_bytes: 8,
            state: frozen(u32::MAX, 1),
        };
        let tok = obj.enter_frozen_view().expect("saturating enter succeeds");
        assert_eq!(obj.state().active_views(), u32::MAX);
        assert_eq!(
            obj.exit_frozen_view(tok)
                .expect("exit on saturated succeeds"),
            frozen(u32::MAX, 1)
        );
        assert!(obj.state().is_frozen());
    }

    #[test]
    fn unique_in_place_reuse_and_shared_drop_reuse() {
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
                align_bytes: 16
            }
        );
        assert!(unique_obj.state().is_reclaimed());
        assert_eq!(unique_obj.drop_reuse(), Err(PerceusError::DoubleDrop));

        assert!(token.try_reuse(256, 16).is_none());
        let reused = token.try_reuse(64, 8).expect("compatible layout reuses");
        assert_eq!((reused.alloc_id, reused.state()), (100, RcState::Unique));

        let mut shared_obj = PerceusObject::new_unique(200, 64, 8);
        shared_obj.dup().expect("dup to rc=2");
        shared_obj.dup().expect("dup to rc=3");
        assert_eq!(shared_obj.state(), RcState::Shared(3));
        assert_eq!(
            (shared_obj.drop_reuse(), shared_obj.state()),
            (Ok(None), RcState::Shared(2))
        );
        assert_eq!(
            (shared_obj.drop_reuse(), shared_obj.state()),
            (Ok(None), RcState::Unique)
        );
        let final_tok = shared_obj
            .drop_reuse()
            .expect("final drop_reuse succeeds")
            .expect("last owner gets ReuseToken");
        assert_eq!(final_tok.alloc_id, 200);
    }

    #[test]
    fn forbid_cow_clone_rejects_shared_and_allows_unique() {
        let mut obj = PerceusObject::new_unique(9, 48, 8);
        assert_eq!(obj.prepare_mutation(true), Ok(MutationStrategy::InPlace));
        obj.dup().expect("dup to Shared(2)");
        assert_eq!(obj.state(), RcState::Shared(2));
        let err = obj
            .prepare_mutation(true)
            .expect_err("forbid_cow_clone must reject shared mutation");
        assert_eq!(
            (err, err.diag_code()),
            (
                PerceusError::ForbiddenCowClone,
                Some(DiagCode::EMemPromoteForbidden)
            )
        );
        assert_eq!(obj.state(), RcState::Shared(2));

        assert_eq!(obj.prepare_mutation(false), Ok(MutationStrategy::CowClone));
        assert_eq!(obj.state(), RcState::Unique);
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
        assert_eq!(obj.state(), frozen(1, 2));
        assert_eq!(
            obj.prepare_mutation(true),
            Err(PerceusError::ForbiddenCowClone)
        );
        assert_eq!(obj.exit_frozen_view(tok), Ok(RcState::Shared(2)));
    }
}
