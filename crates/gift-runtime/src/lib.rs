#![no_std]
#![deny(unsafe_op_in_unsafe_fn)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Layer 3 `#![no_std]` runtime primitives for Gift.
//!
//! Provides:
//! - [`BoundedVec`]: a zero-heap, fixed-capacity collection backed by
//!   `[core::mem::MaybeUninit<T>; N]` with a minimal, explicitly audited
//!   `unsafe` boundary.
//! - [`ShutdownPhase`] and [`ShutdownController`]: deterministic graceful
//!   shutdown state machine (`Running -> Draining -> Quiescing -> ZeroizedAndExit`).
//!
//! # Minimal `unsafe` Boundary
//!
//! `unsafe` in this crate is strictly confined to four operations inside
//! [`BoundedVec`] that translate the type's core representation invariant into
//! initialized `T` access:
//!
//! - **Invariant**: `0 <= self.len <= N`, slots `0..self.len` are initialized
//!   instances of `T`, and slots `self.len..N` are uninitialized.
//! - **Boundary sites**:
//!   1. `pop`: reads slot `self.len - 1` via `MaybeUninit::assume_init_read`
//!      after decrementing `self.len` (unwind-safe, prevents double-drop).
//!   2. `as_slice`: views `0..self.len` via `core::slice::from_raw_parts`.
//!   3. `as_mut_slice`: views `0..self.len` via `core::slice::from_raw_parts_mut`.
//!   4. `clear` (invoked by `Drop`): sets `self.len = 0` before calling
//!      `core::ptr::drop_in_place` on the previously initialized prefix.
//!
//! All public APIs remain 100% safe and never allocate on the heap.

use core::mem::MaybeUninit;
use core::ptr;
use core::slice;

/// Error returned when pushing into a full [`BoundedVec`], yielding back the
/// uninserted value.
#[derive(Debug, PartialEq, Eq)]
pub struct CapacityError<T>(pub T);

/// Zero-heap, fixed-capacity vector prototype backed by `[MaybeUninit<T>; N]`.
///
/// Representation invariant:
/// - `self.len <= N`
/// - `self.buf[0..self.len]` are initialized `T` values
/// - `self.buf[self.len..N]` are uninitialized
pub struct BoundedVec<T, const N: usize> {
    buf: [MaybeUninit<T>; N],
    len: usize,
}

impl<T, const N: usize> BoundedVec<T, N> {
    /// Creates an empty `BoundedVec` without heap allocation.
    pub const fn new() -> Self {
        Self {
            buf: [const { MaybeUninit::uninit() }; N],
            len: 0,
        }
    }

    /// Returns the fixed maximum capacity `N`.
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of currently initialized elements.
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns true if the collection contains no elements.
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns true if the collection has reached its fixed capacity `N`.
    pub const fn is_full(&self) -> bool {
        self.len == N
    }

    /// Appends `value` to the end if capacity permits.
    pub fn push(&mut self, value: T) -> Result<(), CapacityError<T>> {
        if let Some(slot) = self.buf.get_mut(self.len) {
            slot.write(value);
            self.len += 1;
            Ok(())
        } else {
            Err(CapacityError(value))
        }
    }

    /// Removes and returns the last element, or `None` if empty.
    pub fn pop(&mut self) -> Option<T> {
        let new_len = self.len.checked_sub(1)?;
        let slot = self.buf.get(new_len)?;
        self.len = new_len;
        // SAFETY: `new_len` was strictly less than the previous `self.len`, so
        // `self.buf[new_len]` is initialized. `self.len` has already been
        // decremented, ensuring ownership transfers once and no double-drop occurs.
        Some(unsafe { slot.assume_init_read() })
    }

    /// Returns a shared slice of all initialized elements.
    pub fn as_slice(&self) -> &[T] {
        // SAFETY: By the `BoundedVec` invariant, `self.len <= N` and the first
        // `self.len` contiguous elements in `self.buf` are initialized `T` values.
        // `MaybeUninit<T>` has identical layout to `T`.
        unsafe { slice::from_raw_parts(self.buf.as_ptr().cast::<T>(), self.len) }
    }

    /// Returns a mutable slice of all initialized elements.
    pub fn as_mut_slice(&mut self) -> &mut [T] {
        // SAFETY: By the `BoundedVec` invariant, `self.len <= N` and the first
        // `self.len` contiguous elements in `self.buf` are initialized `T` values.
        // `&mut self` guarantees exclusive access for the lifetime of the slice.
        unsafe { slice::from_raw_parts_mut(self.buf.as_mut_ptr().cast::<T>(), self.len) }
    }

    /// Returns a shared reference to the element at `index`, if in bounds.
    pub fn get(&self, index: usize) -> Option<&T> {
        self.as_slice().get(index)
    }

    /// Returns a mutable reference to the element at `index`, if in bounds.
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.as_mut_slice().get_mut(index)
    }

    /// Drops all initialized elements in place and resets length to zero.
    pub fn clear(&mut self) {
        let init_len = self.len;
        self.len = 0;
        // SAFETY: The prefix `0..init_len` was initialized. Setting `self.len = 0`
        // before dropping guarantees elements cannot be observed or double-dropped
        // even if an element's `Drop` implementation unwinds.
        unsafe {
            ptr::drop_in_place(ptr::slice_from_raw_parts_mut(
                self.buf.as_mut_ptr().cast::<T>(),
                init_len,
            ));
        }
    }
}

impl<T, const N: usize> Default for BoundedVec<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T, const N: usize> Drop for BoundedVec<T, N> {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Deterministic graceful shutdown lifecycle phases.
///
/// Strictly monotonic transition chain:
/// `Running -> Draining -> Quiescing -> ZeroizedAndExit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShutdownPhase {
    Running,
    Draining,
    Quiescing,
    ZeroizedAndExit,
}

/// Error returned when attempting an illegal [`ShutdownPhase`] transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ShutdownTransitionError {
    pub from: ShutdownPhase,
    pub to: ShutdownPhase,
}

impl ShutdownPhase {
    /// Returns the next valid phase in the monotonic shutdown sequence, or
    /// `None` if already in the terminal `ZeroizedAndExit` phase.
    pub const fn next(self) -> Option<Self> {
        match self {
            Self::Running => Some(Self::Draining),
            Self::Draining => Some(Self::Quiescing),
            Self::Quiescing => Some(Self::ZeroizedAndExit),
            Self::ZeroizedAndExit => None,
        }
    }

    /// Returns true iff transitioning directly from `self` to `target` is valid.
    pub const fn can_transition_to(self, target: Self) -> bool {
        matches!(
            (self, target),
            (Self::Running, Self::Draining)
                | (Self::Draining, Self::Quiescing)
                | (Self::Quiescing, Self::ZeroizedAndExit)
        )
    }

    /// Attempts to transition directly to `target`, rejecting skipped or
    /// backward transitions.
    pub const fn transition_to(self, target: Self) -> Result<Self, ShutdownTransitionError> {
        if self.can_transition_to(target) {
            Ok(target)
        } else {
            Err(ShutdownTransitionError {
                from: self,
                to: target,
            })
        }
    }

    /// Returns true iff the runtime has reached `ZeroizedAndExit`.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::ZeroizedAndExit)
    }
}

/// Stateful controller managing monotonic [`ShutdownPhase`] progression.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShutdownController {
    phase: ShutdownPhase,
}

impl ShutdownController {
    /// Starts a new shutdown controller in [`ShutdownPhase::Running`].
    pub const fn new() -> Self {
        Self {
            phase: ShutdownPhase::Running,
        }
    }

    /// Returns the current shutdown phase.
    pub const fn phase(&self) -> ShutdownPhase {
        self.phase
    }

    /// Advances by exactly one phase if not already terminal.
    pub fn advance(&mut self) -> Option<ShutdownPhase> {
        let next = self.phase.next()?;
        self.phase = next;
        Some(next)
    }

    /// Transitions explicitly to `target` if permitted by the monotonic chain.
    pub fn transition_to(
        &mut self,
        target: ShutdownPhase,
    ) -> Result<ShutdownPhase, ShutdownTransitionError> {
        let next = self.phase.transition_to(target)?;
        self.phase = next;
        Ok(next)
    }
}

impl Default for ShutdownController {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use core::cell::Cell;

    use super::*;

    struct DropCounter<'a> {
        drops: &'a Cell<usize>,
    }

    impl Drop for DropCounter<'_> {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    #[test]
    fn bounded_vec_push_pop_and_capacity_bounds() {
        let mut v: BoundedVec<u32, 3> = BoundedVec::new();
        assert!(v.is_empty());
        assert_eq!(v.capacity(), 3);

        assert_eq!(v.push(10), Ok(()));
        assert_eq!(v.push(20), Ok(()));
        assert_eq!(v.push(30), Ok(()));
        assert!(v.is_full());
        assert_eq!(v.push(40), Err(CapacityError(40)));
        assert_eq!(v.as_slice(), &[10, 20, 30]);

        if let Some(slot) = v.get_mut(1) {
            *slot = 25;
        }
        assert_eq!(v.get(1), Some(&25));
        assert_eq!(v.pop(), Some(30));
        assert_eq!(v.pop(), Some(25));
        assert_eq!(v.pop(), Some(10));
        assert_eq!(v.pop(), None);
        assert!(v.is_empty());
    }

    #[test]
    fn bounded_vec_drops_initialized_elements_exactly_once() {
        let drops = Cell::new(0);
        {
            let mut v: BoundedVec<DropCounter<'_>, 4> = BoundedVec::new();
            assert!(v.push(DropCounter { drops: &drops }).is_ok());
            assert!(v.push(DropCounter { drops: &drops }).is_ok());
            assert!(v.push(DropCounter { drops: &drops }).is_ok());
            let _ = v.pop();
            assert_eq!(drops.get(), 1);
        }
        assert_eq!(drops.get(), 3);
    }

    #[test]
    fn bounded_vec_zero_capacity_never_inserts() {
        let mut v: BoundedVec<u8, 0> = BoundedVec::new();
        assert!(v.is_empty());
        assert!(v.is_full());
        assert_eq!(v.push(1), Err(CapacityError(1)));
        assert_eq!(v.pop(), None);
    }

    #[test]
    fn shutdown_phase_enforces_strict_monotonic_chain() {
        let mut ctrl = ShutdownController::new();
        assert_eq!(ctrl.phase(), ShutdownPhase::Running);
        assert!(!ctrl.phase().is_terminal());

        // Skipping phases is rejected.
        assert_eq!(
            ctrl.transition_to(ShutdownPhase::Quiescing),
            Err(ShutdownTransitionError {
                from: ShutdownPhase::Running,
                to: ShutdownPhase::Quiescing,
            })
        );

        assert_eq!(ctrl.advance(), Some(ShutdownPhase::Draining));
        // Backward transitions are rejected.
        assert_eq!(
            ctrl.transition_to(ShutdownPhase::Running),
            Err(ShutdownTransitionError {
                from: ShutdownPhase::Draining,
                to: ShutdownPhase::Running,
            })
        );

        assert_eq!(ctrl.advance(), Some(ShutdownPhase::Quiescing));
        assert_eq!(ctrl.advance(), Some(ShutdownPhase::ZeroizedAndExit));
        assert!(ctrl.phase().is_terminal());
        assert_eq!(ctrl.advance(), None);
    }
}
