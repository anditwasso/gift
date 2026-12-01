#![forbid(unsafe_code)]

//! Layer 2 memory and ownership micro-kernel (`gift-mem`).
//!
//! Strictly orthogonal to `gift-effect` and `gift-verify`, depending only on `gift-ir`.
//! Provides [`InitState`], [`PerceusHeader`], [`RC_ATOMIC_SAT_LIMIT`], and [`drop_plan`].

pub mod bounded;
pub mod driver;
pub mod nll;
pub mod perceus;
pub mod place_trie;

pub use driver::{MemCheckReport, check_upq_function_mem};

/// Bit 0 (`0b01`): value may be initialized (`I_may`).
pub const INIT_MAY_BIT: u8 = 0b01;
/// Bit 1 (`0b10`): value may be uninitialized (`U_may`).
pub const UNINIT_MAY_BIT: u8 = 0b10;

/// 2-bit `(I_may, U_may)` initialization bitmap lattice (`BOTTOM`, `INIT`, `UNINIT`, `MAYBE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InitState(u8);

impl InitState {
    pub const BOTTOM: Self = Self(0b00);
    pub const INIT: Self = Self(INIT_MAY_BIT);
    pub const UNINIT: Self = Self(UNINIT_MAY_BIT);
    pub const MAYBE: Self = Self(INIT_MAY_BIT | UNINIT_MAY_BIT);

    /// Constructs an `InitState` from explicit `(i_may, u_may)` booleans.
    #[must_use]
    pub const fn from_flags(i_may: bool, u_may: bool) -> Self {
        Self((i_may as u8) | ((u_may as u8) << 1))
    }

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }
    #[must_use]
    pub const fn i_may(self) -> bool {
        (self.0 & INIT_MAY_BIT) != 0
    }
    #[must_use]
    pub const fn u_may(self) -> bool {
        (self.0 & UNINIT_MAY_BIT) != 0
    }
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        Self((self.0 | other.0) & (INIT_MAY_BIT | UNINIT_MAY_BIT))
    }
    #[must_use]
    pub const fn is_definitely_init(self) -> bool {
        self.0 == Self::INIT.0
    }
    #[must_use]
    pub const fn is_definitely_uninit(self) -> bool {
        self.0 == Self::UNINIT.0
    }
    #[must_use]
    pub const fn needs_drop_flag(self) -> bool {
        self.0 == Self::MAYBE.0
    }
}

/// Top 2 bits of `PerceusHeader::rc_word` encode the tri-state reference-count mode.
pub const RC_TAG_SHIFT: u32 = 30;
/// Mask for the 30-bit payload count inside `rc_word`.
pub const RC_COUNT_MASK: u32 = 0x3FFF_FFFF;
/// Tag `0b00`: thread-local (non-atomic) reference count.
pub const RC_TAG_LOCAL: u32 = 0b00 << RC_TAG_SHIFT;
/// Tag `0b01`: shared atomic reference count.
pub const RC_TAG_ATOMIC: u32 = 0b01 << RC_TAG_SHIFT;
/// Tag `0b10`: immortal / saturated reference count (never reclaimed).
pub const RC_TAG_IMMORTAL: u32 = 0b10 << RC_TAG_SHIFT;
/// Saturation threshold transitioning an object permanently into the immortal state.
pub const RC_ATOMIC_SAT_LIMIT: u32 = RC_COUNT_MASK;

/// Decoded tri-state view of [`PerceusHeader::rc_word`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RcState {
    Local(u32),
    Atomic(u32),
    Immortal,
}

/// Errors returned by memory header operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemError {
    FreezeCountOverflow,
    FreezeCountUnderflow,
}

/// Perceus object header with tri-state `rc_word` and `scoped_freeze_cnt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PerceusHeader {
    pub rc_word: u32,
    pub scoped_freeze_cnt: u16,
    pub flags: u16,
}

impl PerceusHeader {
    const fn with_word(rc_word: u32) -> Self {
        Self {
            rc_word,
            scoped_freeze_cnt: 0,
            flags: 0,
        }
    }

    /// Creates a uniquely owned, unfrozen local header (`Local(1)`).
    #[must_use]
    pub const fn new_unique() -> Self {
        Self::with_word(RC_TAG_LOCAL | 1)
    }

    /// Creates a shared atomic header initialized with `count` (saturating to `Immortal`).
    #[must_use]
    pub const fn new_atomic(count: u32) -> Self {
        if count >= RC_ATOMIC_SAT_LIMIT {
            Self::new_immortal()
        } else {
            Self::with_word(RC_TAG_ATOMIC | (count & RC_COUNT_MASK))
        }
    }

    /// Creates an immortal / saturated header.
    #[must_use]
    pub const fn new_immortal() -> Self {
        Self::with_word(RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT)
    }

    /// Decodes `rc_word` into its tri-state [`RcState`].
    #[must_use]
    pub const fn state(self) -> RcState {
        let count = self.rc_word & RC_COUNT_MASK;
        match self.rc_word & !RC_COUNT_MASK {
            RC_TAG_LOCAL => RcState::Local(count),
            RC_TAG_ATOMIC => RcState::Atomic(count),
            _ => RcState::Immortal,
        }
    }

    #[must_use]
    pub const fn is_frozen(self) -> bool {
        self.scoped_freeze_cnt > 0
    }

    /// Returns `true` iff uniquely owned (`Local(1)`) and not frozen.
    #[must_use]
    pub const fn is_unique_mutable(self) -> bool {
        matches!(self.state(), RcState::Local(1)) && !self.is_frozen()
    }

    /// Promotes a `Local` header to `Atomic` (or `Immortal` if saturated).
    pub fn promote_to_atomic(&mut self) {
        if let RcState::Local(count) = self.state() {
            self.rc_word = if count >= RC_ATOMIC_SAT_LIMIT {
                RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT
            } else {
                RC_TAG_ATOMIC | count
            };
        }
    }

    /// Increments the reference count, saturating to [`RcState::Immortal`] at [`RC_ATOMIC_SAT_LIMIT`].
    pub fn inc_rc(&mut self) {
        let (tag, count) = match self.state() {
            RcState::Local(c) => (RC_TAG_LOCAL, c),
            RcState::Atomic(c) => (RC_TAG_ATOMIC, c),
            RcState::Immortal => return,
        };
        let next = count.saturating_add(1);
        self.rc_word = if next >= RC_ATOMIC_SAT_LIMIT {
            RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT
        } else {
            tag | next
        };
    }

    /// Decrements the reference count, returning `true` iff eligible for reclamation.
    pub fn dec_rc(&mut self) -> bool {
        let (tag, count) = match self.state() {
            RcState::Local(c) => (RC_TAG_LOCAL, c),
            RcState::Atomic(c) => (RC_TAG_ATOMIC, c),
            RcState::Immortal => return false,
        };
        let next = count.saturating_sub(1);
        self.rc_word = tag | next;
        next == 0 && !self.is_frozen()
    }

    /// Increments `scoped_freeze_cnt`, returning the new depth or [`MemError::FreezeCountOverflow`].
    pub fn acquire_scoped_freeze(&mut self) -> Result<u16, MemError> {
        self.scoped_freeze_cnt = self
            .scoped_freeze_cnt
            .checked_add(1)
            .ok_or(MemError::FreezeCountOverflow)?;
        Ok(self.scoped_freeze_cnt)
    }

    /// Decrements `scoped_freeze_cnt`, returning the new depth or [`MemError::FreezeCountUnderflow`].
    pub fn release_scoped_freeze(&mut self) -> Result<u16, MemError> {
        self.scoped_freeze_cnt = self
            .scoped_freeze_cnt
            .checked_sub(1)
            .ok_or(MemError::FreezeCountUnderflow)?;
        Ok(self.scoped_freeze_cnt)
    }
}

/// Deterministic drop action emitted for a local slot on scope exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropAction {
    NoOp,
    StaticDrop,
    ConditionalDropFlag,
    RejectFrozen,
}

/// Input descriptor for a single local slot when synthesizing a scope-exit drop plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DropSlot {
    pub local_id: u32,
    pub init_state: InitState,
    pub scoped_freeze_cnt: u16,
}

/// Single step in a synthesized scope-exit drop plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DropStep {
    pub local_id: u32,
    pub action: DropAction,
}

/// Classifies the drop action for one slot given its [`InitState`] and active freeze count.
#[must_use]
pub const fn classify_drop(init_state: InitState, scoped_freeze_cnt: u16) -> DropAction {
    if !init_state.i_may() {
        DropAction::NoOp
    } else if scoped_freeze_cnt > 0 {
        DropAction::RejectFrozen
    } else if init_state.needs_drop_flag() {
        DropAction::ConditionalDropFlag
    } else {
        DropAction::StaticDrop
    }
}

/// Synthesizes a deterministic LIFO drop plan for a scope's slots (reverse declaration order).
#[must_use]
pub fn drop_plan(slots: &[DropSlot]) -> Vec<DropStep> {
    slots
        .iter()
        .rev()
        .map(|s| DropStep {
            local_id: s.local_id,
            action: classify_drop(s.init_state, s.scoped_freeze_cnt),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn init_state_lattice_laws() {
        let all = [
            InitState::BOTTOM,
            InitState::INIT,
            InitState::UNINIT,
            InitState::MAYBE,
        ];
        for &a in &all {
            assert_eq!(a.join(a), a);
            assert_eq!(a.join(InitState::BOTTOM), a);
            assert_eq!(InitState::BOTTOM.join(a), a);
            assert_eq!(a.join(InitState::MAYBE), InitState::MAYBE);
            assert_eq!(InitState::MAYBE.join(a), InitState::MAYBE);
            for &b in &all {
                assert_eq!(a.join(b), b.join(a));
                for &c in &all {
                    assert_eq!(a.join(b).join(c), a.join(b.join(c)));
                }
            }
        }
        assert_eq!(InitState::INIT.join(InitState::UNINIT), InitState::MAYBE);
        assert_eq!(InitState::from_flags(true, false), InitState::INIT);
        assert_eq!(InitState::from_flags(false, true), InitState::UNINIT);
        assert!(InitState::MAYBE.needs_drop_flag());
        assert!(!InitState::INIT.needs_drop_flag());
    }

    #[test]
    fn perceus_header_tri_state_and_saturation() {
        let mut hdr = PerceusHeader::new_unique();
        assert_eq!(hdr.state(), RcState::Local(1));
        assert!(hdr.is_unique_mutable());

        hdr.inc_rc();
        assert_eq!(hdr.state(), RcState::Local(2));
        assert!(!hdr.is_unique_mutable());

        hdr.promote_to_atomic();
        assert_eq!(hdr.state(), RcState::Atomic(2));
        assert!(!hdr.dec_rc());
        assert_eq!(hdr.state(), RcState::Atomic(1));
        assert!(hdr.dec_rc());
        assert_eq!(hdr.state(), RcState::Atomic(0));

        let mut near_sat = PerceusHeader::new_atomic(RC_ATOMIC_SAT_LIMIT - 1);
        assert_eq!(near_sat.state(), RcState::Atomic(RC_ATOMIC_SAT_LIMIT - 1));
        near_sat.inc_rc();
        assert_eq!(near_sat.state(), RcState::Immortal);
        assert!(!near_sat.dec_rc());
        assert_eq!(near_sat.state(), RcState::Immortal);
    }

    #[test]
    fn scoped_freeze_blocks_mutation_and_checks_bounds() {
        let mut hdr = PerceusHeader::new_unique();
        assert!(hdr.is_unique_mutable());
        assert_eq!(hdr.acquire_scoped_freeze(), Ok(1));
        assert!(hdr.is_frozen() && !hdr.is_unique_mutable());
        assert_eq!(hdr.release_scoped_freeze(), Ok(0));
        assert!(!hdr.is_frozen() && hdr.is_unique_mutable());
        assert_eq!(
            hdr.release_scoped_freeze(),
            Err(MemError::FreezeCountUnderflow)
        );
        hdr.scoped_freeze_cnt = u16::MAX;
        assert_eq!(
            hdr.acquire_scoped_freeze(),
            Err(MemError::FreezeCountOverflow)
        );
    }

    #[test]
    fn drop_plan_emits_lifo_actions() {
        let slots = [
            DropSlot {
                local_id: 1,
                init_state: InitState::INIT,
                scoped_freeze_cnt: 0,
            },
            DropSlot {
                local_id: 2,
                init_state: InitState::UNINIT,
                scoped_freeze_cnt: 0,
            },
            DropSlot {
                local_id: 3,
                init_state: InitState::MAYBE,
                scoped_freeze_cnt: 0,
            },
            DropSlot {
                local_id: 4,
                init_state: InitState::INIT,
                scoped_freeze_cnt: 1,
            },
        ];
        assert_eq!(
            drop_plan(&slots),
            vec![
                DropStep {
                    local_id: 4,
                    action: DropAction::RejectFrozen
                },
                DropStep {
                    local_id: 3,
                    action: DropAction::ConditionalDropFlag
                },
                DropStep {
                    local_id: 2,
                    action: DropAction::NoOp
                },
                DropStep {
                    local_id: 1,
                    action: DropAction::StaticDrop
                },
            ]
        );
    }
}
