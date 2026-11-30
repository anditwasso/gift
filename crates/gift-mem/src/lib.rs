#![forbid(unsafe_code)]

//! Layer 2 memory and ownership micro-kernel (`gift-mem`).
//!
//! Strictly orthogonal to `gift-effect` and `gift-verify`, depending only on `gift-ir`.
//! Provides:
//! - [`InitState`]: 2-bit `(I_may, U_may)` definite-initialization bitmap lattice with [`InitState::join`].
//! - [`PerceusHeader`]: tri-state `rc_word` (Local / Atomic / Immortal), [`RC_ATOMIC_SAT_LIMIT`],
//!   and `scoped_freeze_cnt: u16`.
//! - [`drop_plan`]: deterministic LIFO drop-plan synthesis from initialization and freeze states.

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

/// 2-bit `(I_may, U_may)` initialization bitmap lattice.
///
/// - `BOTTOM` (`0b00`): unreachable / unvisited
/// - `INIT` (`0b01`): definitely initialized (`I_may = 1, U_may = 0`)
/// - `UNINIT` (`0b10`): definitely uninitialized (`I_may = 0, U_may = 1`)
/// - `MAYBE` (`0b11`): may be initialized or uninitialized (`I_may = 1, U_may = 1`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct InitState(u8);

impl InitState {
    /// Bottom element `(I_may = false, U_may = false)`: unreachable control-flow state.
    pub const BOTTOM: Self = Self(0b00);
    /// Definitely initialized `(I_may = true, U_may = false)`.
    pub const INIT: Self = Self(INIT_MAY_BIT);
    /// Definitely uninitialized `(I_may = false, U_may = true)`.
    pub const UNINIT: Self = Self(UNINIT_MAY_BIT);
    /// Top element `(I_may = true, U_may = true)`: dynamically initialized on some paths.
    pub const MAYBE: Self = Self(INIT_MAY_BIT | UNINIT_MAY_BIT);

    /// Constructs an `InitState` from explicit `(i_may, u_may)` booleans.
    #[must_use]
    pub const fn from_flags(i_may: bool, u_may: bool) -> Self {
        let mut bits = 0u8;
        if i_may {
            bits |= INIT_MAY_BIT;
        }
        if u_may {
            bits |= UNINIT_MAY_BIT;
        }
        Self(bits)
    }

    /// Returns the raw 2-bit representation (`0b00..=0b11`).
    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// Returns `true` if the value may be initialized along at least one path (`I_may`).
    #[must_use]
    pub const fn i_may(self) -> bool {
        (self.0 & INIT_MAY_BIT) != 0
    }

    /// Returns `true` if the value may be uninitialized along at least one path (`U_may`).
    #[must_use]
    pub const fn u_may(self) -> bool {
        (self.0 & UNINIT_MAY_BIT) != 0
    }

    /// Lattice join (least upper bound): bitwise OR over `(I_may, U_may)`.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        Self((self.0 | other.0) & (INIT_MAY_BIT | UNINIT_MAY_BIT))
    }

    /// Returns `true` iff the slot is definitely initialized.
    #[must_use]
    pub const fn is_definitely_init(self) -> bool {
        self.0 == Self::INIT.0
    }

    /// Returns `true` iff the slot is definitely uninitialized.
    #[must_use]
    pub const fn is_definitely_uninit(self) -> bool {
        self.0 == Self::UNINIT.0
    }

    /// Returns `true` iff dynamic drop-flag elaboration is required (`MAYBE`).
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

/// Saturation threshold for atomic (and local) reference counts.
///
/// Reaching `RC_ATOMIC_SAT_LIMIT` transitions the object permanently into the
/// immortal state so reference counts can never wrap around.
pub const RC_ATOMIC_SAT_LIMIT: u32 = RC_COUNT_MASK;

/// Decoded tri-state view of [`PerceusHeader::rc_word`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RcState {
    /// Non-atomic, thread-local reference count (`count == 1` denotes unique ownership).
    Local(u32),
    /// Shared atomic reference count (`1..=RC_ATOMIC_SAT_LIMIT`).
    Atomic(u32),
    /// Saturated or statically immortal object (RC updates are no-ops, never freed).
    Immortal,
}

/// Errors returned by memory header operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemError {
    /// `scoped_freeze_cnt` attempted to increment past `u16::MAX`.
    FreezeCountOverflow,
    /// `scoped_freeze_cnt` attempted to decrement below `0`.
    FreezeCountUnderflow,
}

/// Perceus object header with tri-state `rc_word` and `scoped_freeze_cnt`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PerceusHeader {
    /// Tri-state reference-count word:
    /// - bits `31..=30`: `00` = Local, `01` = Atomic, `10`/`11` = Immortal
    /// - bits `29..=0`: reference count (`0..=RC_ATOMIC_SAT_LIMIT`)
    pub rc_word: u32,
    /// Active scoped-freeze borrow depth. While `> 0`, in-place reuse and drop are forbidden.
    pub scoped_freeze_cnt: u16,
    /// Reserved header flags for future layout metadata.
    pub flags: u16,
}

impl PerceusHeader {
    /// Creates a uniquely owned, unfrozen local header (`Local(1)`).
    #[must_use]
    pub const fn new_unique() -> Self {
        Self {
            rc_word: RC_TAG_LOCAL | 1,
            scoped_freeze_cnt: 0,
            flags: 0,
        }
    }

    /// Creates a shared atomic header initialized with `count` (saturating to `Immortal` if
    /// `count >= RC_ATOMIC_SAT_LIMIT`).
    #[must_use]
    pub const fn new_atomic(count: u32) -> Self {
        if count >= RC_ATOMIC_SAT_LIMIT {
            Self::new_immortal()
        } else {
            Self {
                rc_word: RC_TAG_ATOMIC | (count & RC_COUNT_MASK),
                scoped_freeze_cnt: 0,
                flags: 0,
            }
        }
    }

    /// Creates an immortal / saturated header.
    #[must_use]
    pub const fn new_immortal() -> Self {
        Self {
            rc_word: RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT,
            scoped_freeze_cnt: 0,
            flags: 0,
        }
    }

    /// Decodes `rc_word` into its tri-state [`RcState`].
    #[must_use]
    pub const fn state(self) -> RcState {
        let tag = self.rc_word & !RC_COUNT_MASK;
        let count = self.rc_word & RC_COUNT_MASK;
        match tag {
            RC_TAG_LOCAL => RcState::Local(count),
            RC_TAG_ATOMIC => RcState::Atomic(count),
            _ => RcState::Immortal,
        }
    }

    /// Returns `true` iff any scoped freeze is active.
    #[must_use]
    pub const fn is_frozen(self) -> bool {
        self.scoped_freeze_cnt > 0
    }

    /// Returns `true` iff the object is uniquely owned (`Local(1)`) and not frozen,
    /// permitting Perceus in-place reuse/mutation.
    #[must_use]
    pub const fn is_unique_mutable(self) -> bool {
        matches!(self.state(), RcState::Local(1)) && !self.is_frozen()
    }

    /// Promotes a `Local` header to `Atomic`, preserving its count.
    /// `Atomic` and `Immortal` headers remain unchanged.
    pub fn promote_to_atomic(&mut self) {
        if let RcState::Local(count) = self.state() {
            if count >= RC_ATOMIC_SAT_LIMIT {
                self.rc_word = RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT;
            } else {
                self.rc_word = RC_TAG_ATOMIC | count;
            }
        }
    }

    /// Increments the reference count, saturating to [`RcState::Immortal`] at
    /// [`RC_ATOMIC_SAT_LIMIT`].
    pub fn inc_rc(&mut self) {
        match self.state() {
            RcState::Local(count) => {
                if count >= RC_ATOMIC_SAT_LIMIT {
                    self.rc_word = RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT;
                } else {
                    let next = count + 1;
                    if next >= RC_ATOMIC_SAT_LIMIT {
                        self.rc_word = RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT;
                    } else {
                        self.rc_word = RC_TAG_LOCAL | next;
                    }
                }
            }
            RcState::Atomic(count) => {
                if count >= RC_ATOMIC_SAT_LIMIT {
                    self.rc_word = RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT;
                } else {
                    let next = count + 1;
                    if next >= RC_ATOMIC_SAT_LIMIT {
                        self.rc_word = RC_TAG_IMMORTAL | RC_ATOMIC_SAT_LIMIT;
                    } else {
                        self.rc_word = RC_TAG_ATOMIC | next;
                    }
                }
            }
            RcState::Immortal => {}
        }
    }

    /// Decrements the reference count.
    ///
    /// Returns `true` iff the count dropped to `0` and the object is eligible for reclamation
    /// (not `Immortal` and not frozen).
    pub fn dec_rc(&mut self) -> bool {
        match self.state() {
            RcState::Local(count) => {
                let next = count.saturating_sub(1);
                self.rc_word = RC_TAG_LOCAL | next;
                next == 0 && !self.is_frozen()
            }
            RcState::Atomic(count) => {
                let next = count.saturating_sub(1);
                self.rc_word = RC_TAG_ATOMIC | next;
                next == 0 && !self.is_frozen()
            }
            RcState::Immortal => false,
        }
    }

    /// Increments `scoped_freeze_cnt`, returning the new depth or [`MemError::FreezeCountOverflow`].
    pub fn acquire_scoped_freeze(&mut self) -> Result<u16, MemError> {
        let next = self
            .scoped_freeze_cnt
            .checked_add(1)
            .ok_or(MemError::FreezeCountOverflow)?;
        self.scoped_freeze_cnt = next;
        Ok(next)
    }

    /// Decrements `scoped_freeze_cnt`, returning the new depth or [`MemError::FreezeCountUnderflow`].
    pub fn release_scoped_freeze(&mut self) -> Result<u16, MemError> {
        let next = self
            .scoped_freeze_cnt
            .checked_sub(1)
            .ok_or(MemError::FreezeCountUnderflow)?;
        self.scoped_freeze_cnt = next;
        Ok(next)
    }
}

/// Deterministic drop action emitted for a local slot on scope exit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropAction {
    /// Slot is definitely uninitialized or unreachable; emit no drop.
    NoOp,
    /// Slot is definitely initialized and unfrozen; emit unconditional static drop.
    StaticDrop,
    /// Slot is in `InitState::MAYBE` and unfrozen; guard drop with a runtime drop flag.
    ConditionalDropFlag,
    /// Slot may be initialized while a scoped freeze is still active; compile-time / verifier error.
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
        return DropAction::NoOp;
    }
    if scoped_freeze_cnt > 0 {
        return DropAction::RejectFrozen;
    }
    if init_state.needs_drop_flag() {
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
        .map(|slot| DropStep {
            local_id: slot.local_id,
            action: classify_drop(slot.init_state, slot.scoped_freeze_cnt),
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
            // Idempotence, identity (BOTTOM), absorbing top (MAYBE).
            assert_eq!(a.join(a), a);
            assert_eq!(a.join(InitState::BOTTOM), a);
            assert_eq!(InitState::BOTTOM.join(a), a);
            assert_eq!(a.join(InitState::MAYBE), InitState::MAYBE);
            assert_eq!(InitState::MAYBE.join(a), InitState::MAYBE);

            for &b in &all {
                // Commutativity.
                assert_eq!(a.join(b), b.join(a));
                for &c in &all {
                    // Associativity.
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

        // Saturation at RC_ATOMIC_SAT_LIMIT transitions to Immortal.
        let mut near_sat = PerceusHeader::new_atomic(RC_ATOMIC_SAT_LIMIT - 1);
        assert_eq!(near_sat.state(), RcState::Atomic(RC_ATOMIC_SAT_LIMIT - 1));
        near_sat.inc_rc();
        assert_eq!(near_sat.state(), RcState::Immortal);
        // Immortal is sticky and never reclaims.
        assert!(!near_sat.dec_rc());
        assert_eq!(near_sat.state(), RcState::Immortal);
    }

    #[test]
    fn scoped_freeze_blocks_mutation_and_checks_bounds() {
        let mut hdr = PerceusHeader::new_unique();
        assert!(hdr.is_unique_mutable());

        assert_eq!(hdr.acquire_scoped_freeze(), Ok(1));
        assert!(hdr.is_frozen());
        assert!(!hdr.is_unique_mutable());

        assert_eq!(hdr.release_scoped_freeze(), Ok(0));
        assert!(!hdr.is_frozen());
        assert!(hdr.is_unique_mutable());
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

        let plan = drop_plan(&slots);
        assert_eq!(
            plan,
            vec![
                DropStep {
                    local_id: 4,
                    action: DropAction::RejectFrozen,
                },
                DropStep {
                    local_id: 3,
                    action: DropAction::ConditionalDropFlag,
                },
                DropStep {
                    local_id: 2,
                    action: DropAction::NoOp,
                },
                DropStep {
                    local_id: 1,
                    action: DropAction::StaticDrop,
                },
            ]
        );
    }
}
