#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0

//! Zero-`Pin` linear completion-based async I/O (`BufLease`, `OrphanDmaTable`) and
//! `Disjoint Fork-Join` partition verification (`DisjointPartition`).
//! Implements `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` (§3 and §4.1).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Linux `io_uring` opcode for asynchronous cancellation (`IORING_OP_ASYNC_CANCEL`).
pub const IORING_OP_ASYNC_CANCEL: u8 = 14;
/// Linux `io_uring` CQE flag indicating more completions will follow (`IORING_CQE_F_MORE`).
pub const IORING_CQE_F_MORE: u32 = 1 << 1;
/// Default hardware cache-line alignment in bytes for false-sharing detection (x86_64 / ARM64).
pub const DEFAULT_CACHE_LINE_SIZE: usize = 64;

/// Unique linear identifier for a DMA-capable [`BufLease`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufLeaseId(pub u64);

impl BufLeaseId {
    /// Creates a new [`BufLeaseId`] wrapping the raw numeric identifier `id`.
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// Returns the underlying raw `u64` identifier.
    #[must_use]
    pub const fn raw(self) -> u64 {
        self.0
    }
}

impl fmt::Display for BufLeaseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BufLeaseId({})", self.0)
    }
}

/// Lifecycle state of a zero-`Pin` linear [`BufLease`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LeaseState {
    UserOwned,
    SubmittedToKernel { sqe_id: u64 },
    OrphanedPendingCqe { sqe_id: u64, cancel_sqe_id: u64 },
    ReturnedToPool,
}

impl LeaseState {
    /// Returns `true` if the lease is currently owned by user-space.
    #[must_use]
    pub const fn is_user_owned(self) -> bool {
        matches!(self, Self::UserOwned)
    }

    /// Returns `true` if the lease is currently held by the kernel ring.
    #[must_use]
    pub const fn is_kernel_custody(self) -> bool {
        matches!(
            self,
            Self::SubmittedToKernel { .. } | Self::OrphanedPendingCqe { .. }
        )
    }

    fn require_user_owned(
        self,
        lease_id: BufLeaseId,
        attempted_op: &'static str,
    ) -> Result<(), DmaLeaseError> {
        match self {
            Self::UserOwned => Ok(()),
            Self::SubmittedToKernel { sqe_id } => Err(DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id,
                attempted_op,
            }),
            Self::OrphanedPendingCqe {
                sqe_id,
                cancel_sqe_id,
            } => Err(DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id,
                cancel_sqe_id,
                attempted_op,
            }),
            Self::ReturnedToPool => Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op,
            }),
        }
    }
}

/// Unwind tier classification for DMA submission checks (`spec/03` §2.1 & §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DmaUnwindTier {
    Strict,
    Iso,
    Adj,
}

/// Zero-`Pin` linear buffer lease for completion-based async I/O (intentionally non-`Copy`/`Clone`).
#[derive(Debug, PartialEq, Eq)]
pub struct BufLease {
    id: BufLeaseId,
    capacity: usize,
    state: LeaseState,
    data: Vec<u8>,
    last_transferred: usize,
}

impl BufLease {
    /// Allocates a new user-owned [`BufLease`] zero-initialized to `capacity` bytes.
    #[must_use]
    pub fn new(id: BufLeaseId, capacity: usize) -> Self {
        Self {
            id,
            capacity,
            state: LeaseState::UserOwned,
            data: vec![0u8; capacity],
            last_transferred: 0,
        }
    }

    /// Returns the unique [`BufLeaseId`] of this buffer lease.
    #[must_use]
    pub const fn id(&self) -> BufLeaseId {
        self.id
    }

    /// Returns the fixed byte capacity of this buffer lease.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the current [`LeaseState`] of this buffer lease.
    #[must_use]
    pub const fn state(&self) -> LeaseState {
        self.state
    }

    /// Returns the byte count transferred by the most recent CQE completion.
    #[must_use]
    pub const fn last_transferred(&self) -> usize {
        self.last_transferred
    }

    /// Returns an immutable slice view of the buffer when user-owned.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] (`UseAfterSubmit`, `OrphanedInFlight`, or `AlreadyReturnedToPool`)
    /// if the lease is not currently in [`LeaseState::UserOwned`].
    pub fn read_bytes(&self) -> Result<&[u8], DmaLeaseError> {
        self.state.require_user_owned(self.id, "read")?;
        Ok(&self.data)
    }

    /// Returns a mutable slice view of the buffer when user-owned.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] (`UseAfterSubmit`, `OrphanedInFlight`, or `AlreadyReturnedToPool`)
    /// if the lease is not currently in [`LeaseState::UserOwned`].
    pub fn write_bytes_mut(&mut self) -> Result<&mut [u8], DmaLeaseError> {
        self.state.require_user_owned(self.id, "write")?;
        Ok(&mut self.data)
    }

    /// Copies `src` into the buffer starting at `offset` when user-owned and in bounds.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if the lease is not [`LeaseState::UserOwned`], or
    /// [`DmaLeaseError::OutOfBoundsWrite`] if `offset + src.len()` overflows or exceeds `capacity`.
    pub fn write_at(&mut self, offset: usize, src: &[u8]) -> Result<(), DmaLeaseError> {
        self.state.require_user_owned(self.id, "write")?;
        let end = offset
            .checked_add(src.len())
            .filter(|&e| e <= self.capacity)
            .ok_or(DmaLeaseError::OutOfBoundsWrite {
                lease_id: self.id,
                offset,
                write_len: src.len(),
                capacity: self.capacity,
            })?;
        self.data[offset..end].copy_from_slice(src);
        Ok(())
    }
}

/// Operation kind recorded in the deterministic SQE submission log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SqeOp {
    DmaIo {
        lease_id: BufLeaseId,
        capacity: usize,
    },
    AsyncCancel {
        opcode: u8,
        target_sqe_id: u64,
        lease_id: BufLeaseId,
    },
}

/// Deterministic audit entry for each SQE submitted to the kernel ring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SqeRecord {
    pub sqe_id: u64,
    pub op: SqeOp,
}

/// Non-owning receipt returned to user-space upon transferring a [`BufLease`] to the kernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct IoSubmission {
    pub lease_id: BufLeaseId,
    pub sqe_id: u64,
}

/// Receipt returned when an in-flight operation is cancelled and parked in [`OrphanDmaTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CancelSubmission {
    pub lease_id: BufLeaseId,
    pub target_sqe_id: u64,
    pub cancel_sqe_id: u64,
    pub opcode: u8,
}

/// Result of processing a CQE in [`OrphanDmaTable`].
#[derive(Debug, PartialEq, Eq)]
pub enum CqeOutcome {
    PartialProgress {
        lease_id: BufLeaseId,
        sqe_id: u64,
        bytes_transferred: usize,
    },
    ReturnedToUser {
        lease: BufLease,
        sqe_id: u64,
        bytes_transferred: usize,
    },
    ReclaimedOrphanToPool {
        lease_id: BufLeaseId,
        sqe_id: u64,
        cancel_sqe_id: u64,
        bytes_transferred: usize,
    },
}

/// Error returned by [`BufLease`] and [`OrphanDmaTable`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DmaLeaseError {
    DmaTierViolation {
        lease_id: BufLeaseId,
        tier: DmaUnwindTier,
    },
    UseAfterSubmit {
        lease_id: BufLeaseId,
        sqe_id: u64,
        attempted_op: &'static str,
    },
    OrphanedInFlight {
        lease_id: BufLeaseId,
        sqe_id: u64,
        cancel_sqe_id: u64,
        attempted_op: &'static str,
    },
    AlreadyReturnedToPool {
        lease_id: BufLeaseId,
        attempted_op: &'static str,
    },
    DuplicateActiveLease {
        lease_id: BufLeaseId,
        state: LeaseState,
    },
    UnknownSqe {
        sqe_id: u64,
    },
    AlreadyOrphaned {
        sqe_id: u64,
        cancel_sqe_id: u64,
    },
    DuplicateCqe {
        sqe_id: u64,
    },
    TransferExceedsCapacity {
        lease_id: BufLeaseId,
        sqe_id: u64,
        bytes_transferred: usize,
        capacity: usize,
    },
    OutOfBoundsWrite {
        lease_id: BufLeaseId,
        offset: usize,
        write_len: usize,
        capacity: usize,
    },
    SequenceOverflow,
}

/// Deterministic completion-I/O scheduler table enforcing zero-`Pin`, zero-UAF, and zero
/// double-free DMA buffer ownership across live submissions and task cancellations.
#[derive(Debug, Default)]
pub struct OrphanDmaTable {
    next_lease_id: u64,
    next_sqe_id: u64,
    in_flight: BTreeMap<u64, BufLease>,
    orphaned: BTreeMap<u64, (BufLease, u64)>,
    lease_states: BTreeMap<BufLeaseId, LeaseState>,
    completed_sqes: BTreeSet<u64>,
    sqe_log: Vec<SqeRecord>,
    pool: Vec<BufLease>,
}

impl OrphanDmaTable {
    /// Creates an empty [`OrphanDmaTable`] with zero active submissions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a fresh [`BufLease`] of `capacity` bytes registered as [`LeaseState::UserOwned`].
    ///
    /// # Errors
    /// Returns [`DmaLeaseError::SequenceOverflow`] if the lease ID counter saturates `u64::MAX`.
    pub fn allocate_lease(&mut self, capacity: usize) -> Result<BufLease, DmaLeaseError> {
        let lease_id = BufLeaseId(Self::next_seq(&mut self.next_lease_id)?);
        self.lease_states.insert(lease_id, LeaseState::UserOwned);
        Ok(BufLease::new(lease_id, capacity))
    }

    /// Pops and resets a reclaimed [`BufLease`] from the internal buffer pool, if available.
    #[must_use]
    pub fn acquire_from_pool(&mut self) -> Option<BufLease> {
        let mut lease = self.pool.pop()?;
        lease.last_transferred = 0;
        self.transition_lease(&mut lease, LeaseState::UserOwned);
        Some(lease)
    }

    /// Submits `lease` to the kernel I/O ring under the default [`DmaUnwindTier::Adj`] tier.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if `lease` is not user-owned, is already tracked in non-user
    /// custody, or if the SQE sequence counter overflows.
    pub fn submit_lease(&mut self, lease: BufLease) -> Result<IoSubmission, DmaLeaseError> {
        self.submit_lease_in_tier(lease, DmaUnwindTier::Adj)
    }

    /// Submits `lease` to the kernel I/O ring after verifying `tier == DmaUnwindTier::Adj`.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError::DmaTierViolation`] if `tier != DmaUnwindTier::Adj`,
    /// [`DmaLeaseError::DuplicateActiveLease`] or a custody error if `lease` is not user-owned,
    /// or [`DmaLeaseError::SequenceOverflow`] if the SQE ID counter overflows.
    pub fn submit_lease_in_tier(
        &mut self,
        mut lease: BufLease,
        tier: DmaUnwindTier,
    ) -> Result<IoSubmission, DmaLeaseError> {
        if tier != DmaUnwindTier::Adj {
            return Err(DmaLeaseError::DmaTierViolation {
                lease_id: lease.id,
                tier,
            });
        }
        lease.state.require_user_owned(lease.id, "submit")?;
        if let Some(&state) = self.lease_states.get(&lease.id)
            && !state.is_user_owned()
        {
            return Err(DmaLeaseError::DuplicateActiveLease {
                lease_id: lease.id,
                state,
            });
        }

        let sqe_id = Self::next_seq(&mut self.next_sqe_id)?;
        let (lease_id, capacity) = (lease.id, lease.capacity);
        self.transition_lease(&mut lease, LeaseState::SubmittedToKernel { sqe_id });
        self.in_flight.insert(sqe_id, lease);
        self.sqe_log.push(SqeRecord {
            sqe_id,
            op: SqeOp::DmaIo { lease_id, capacity },
        });
        Ok(IoSubmission { lease_id, sqe_id })
    }

    /// Cancels an in-flight SQE and moves its [`BufLease`] into orphan custody until CQE.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError::AlreadyOrphaned`] if `sqe_id` was already cancelled,
    /// [`DmaLeaseError::UnknownSqe`] if `sqe_id` is not in flight, or
    /// [`DmaLeaseError::SequenceOverflow`] if the SQE ID counter overflows.
    pub fn cancel_in_flight(&mut self, sqe_id: u64) -> Result<CancelSubmission, DmaLeaseError> {
        if let Some(&(_, cancel_sqe_id)) = self.orphaned.get(&sqe_id) {
            return Err(DmaLeaseError::AlreadyOrphaned {
                sqe_id,
                cancel_sqe_id,
            });
        }
        let mut lease = self
            .in_flight
            .remove(&sqe_id)
            .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;
        let cancel_sqe_id = Self::next_seq(&mut self.next_sqe_id)?;
        let lease_id = lease.id;

        self.transition_lease(
            &mut lease,
            LeaseState::OrphanedPendingCqe {
                sqe_id,
                cancel_sqe_id,
            },
        );
        self.orphaned.insert(sqe_id, (lease, cancel_sqe_id));
        self.sqe_log.push(SqeRecord {
            sqe_id: cancel_sqe_id,
            op: SqeOp::AsyncCancel {
                opcode: IORING_OP_ASYNC_CANCEL,
                target_sqe_id: sqe_id,
                lease_id,
            },
        });
        Ok(CancelSubmission {
            lease_id,
            target_sqe_id: sqe_id,
            cancel_sqe_id,
            opcode: IORING_OP_ASYNC_CANCEL,
        })
    }

    /// Completes a terminal CQE for `sqe_id` with zero flags.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError::DuplicateCqe`], [`DmaLeaseError::UnknownSqe`], or
    /// [`DmaLeaseError::TransferExceedsCapacity`] if validation fails.
    pub fn complete_cqe(
        &mut self,
        sqe_id: u64,
        bytes_transferred: usize,
    ) -> Result<CqeOutcome, DmaLeaseError> {
        self.complete_cqe_with_flags(sqe_id, bytes_transferred, 0)
    }

    /// Processes a kernel CQE for `sqe_id` with raw `cqe_flags` (handling `IORING_CQE_F_MORE`).
    ///
    /// # Errors
    /// Returns [`DmaLeaseError::DuplicateCqe`] if `sqe_id` already completed,
    /// [`DmaLeaseError::UnknownSqe`] if `sqe_id` is not active or orphaned, or
    /// [`DmaLeaseError::TransferExceedsCapacity`] if `bytes_transferred` exceeds lease capacity.
    pub fn complete_cqe_with_flags(
        &mut self,
        sqe_id: u64,
        bytes_transferred: usize,
        cqe_flags: u32,
    ) -> Result<CqeOutcome, DmaLeaseError> {
        if self.completed_sqes.contains(&sqe_id) {
            return Err(DmaLeaseError::DuplicateCqe { sqe_id });
        }
        let is_more = (cqe_flags & IORING_CQE_F_MORE) != 0;

        if let Some(lease) = self.in_flight.get_mut(&sqe_id) {
            if let Some(partial) =
                Self::record_cqe_progress(lease, sqe_id, bytes_transferred, is_more)?
            {
                return Ok(partial);
            }
            let mut lease = self
                .in_flight
                .remove(&sqe_id)
                .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;
            self.transition_lease(&mut lease, LeaseState::UserOwned);
            self.completed_sqes.insert(sqe_id);
            return Ok(CqeOutcome::ReturnedToUser {
                lease,
                sqe_id,
                bytes_transferred,
            });
        }

        if let Some((lease, _)) = self.orphaned.get_mut(&sqe_id) {
            if let Some(partial) =
                Self::record_cqe_progress(lease, sqe_id, bytes_transferred, is_more)?
            {
                return Ok(partial);
            }
            let (lease, cancel_sqe_id) = self
                .orphaned
                .remove(&sqe_id)
                .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;
            let lease_id = lease.id;
            self.completed_sqes.insert(sqe_id);
            self.park_in_pool(lease);
            return Ok(CqeOutcome::ReclaimedOrphanToPool {
                lease_id,
                sqe_id,
                cancel_sqe_id,
                bytes_transferred,
            });
        }

        Err(DmaLeaseError::UnknownSqe { sqe_id })
    }

    /// Verifies that `lease_id` is in [`LeaseState::UserOwned`] before a user-space read.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if `lease_id` is currently in kernel custody or returned to pool.
    pub fn check_user_read(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "read")
    }

    /// Verifies that `lease_id` is in [`LeaseState::UserOwned`] before a user-space write.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if `lease_id` is currently in kernel custody or returned to pool.
    pub fn check_user_write(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "write")
    }

    /// Verifies that `lease_id` is in [`LeaseState::UserOwned`] before releasing or freeing.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if `lease_id` is currently in kernel custody or already freed.
    pub fn check_user_free(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "free")
    }

    /// Releases a user-owned [`BufLease`] back into the internal buffer pool.
    ///
    /// # Errors
    /// Returns [`DmaLeaseError`] if `lease` is not currently in [`LeaseState::UserOwned`].
    pub fn release_user_lease(&mut self, lease: BufLease) -> Result<BufLeaseId, DmaLeaseError> {
        lease.state.require_user_owned(lease.id, "free")?;
        self.check_user_access(lease.id, "free")?;
        let id = lease.id;
        self.park_in_pool(lease);
        Ok(id)
    }

    /// Returns the tracked [`LeaseState`] for `lease_id`, if known.
    #[must_use]
    pub fn lease_state(&self, lease_id: BufLeaseId) -> Option<LeaseState> {
        self.lease_states.get(&lease_id).copied()
    }

    /// Returns the number of active in-flight SQE submissions.
    #[must_use]
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    /// Returns the number of cancelled submissions awaiting terminal CQE in orphan custody.
    #[must_use]
    pub fn orphan_count(&self) -> usize {
        self.orphaned.len()
    }

    /// Returns the number of reclaimed leases currently parked in the buffer pool.
    #[must_use]
    pub fn pool_len(&self) -> usize {
        self.pool.len()
    }

    /// Returns the ordered audit log of submitted SQE records.
    #[must_use]
    pub fn sqe_log(&self) -> &[SqeRecord] {
        &self.sqe_log
    }

    fn next_seq(counter: &mut u64) -> Result<u64, DmaLeaseError> {
        let next = counter
            .checked_add(1)
            .ok_or(DmaLeaseError::SequenceOverflow)?;
        *counter = next;
        Ok(next)
    }

    fn transition_lease(&mut self, lease: &mut BufLease, state: LeaseState) {
        lease.state = state;
        self.lease_states.insert(lease.id, state);
    }

    fn park_in_pool(&mut self, mut lease: BufLease) {
        self.transition_lease(&mut lease, LeaseState::ReturnedToPool);
        self.pool.push(lease);
    }

    fn record_cqe_progress(
        lease: &mut BufLease,
        sqe_id: u64,
        bytes_transferred: usize,
        is_more: bool,
    ) -> Result<Option<CqeOutcome>, DmaLeaseError> {
        if bytes_transferred > lease.capacity {
            return Err(DmaLeaseError::TransferExceedsCapacity {
                lease_id: lease.id,
                sqe_id,
                bytes_transferred,
                capacity: lease.capacity,
            });
        }
        lease.last_transferred = bytes_transferred;
        Ok(is_more.then_some(CqeOutcome::PartialProgress {
            lease_id: lease.id,
            sqe_id,
            bytes_transferred,
        }))
    }

    fn check_user_access(
        &self,
        lease_id: BufLeaseId,
        op: &'static str,
    ) -> Result<(), DmaLeaseError> {
        self.lease_states
            .get(&lease_id)
            .copied()
            .unwrap_or(LeaseState::UserOwned)
            .require_user_owned(lease_id, op)
    }
}

/// Half-open byte sub-range `[start, end)` of a buffer for `Disjoint Fork-Join`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufferRange {
    pub start: usize,
    pub end: usize,
}

impl BufferRange {
    /// Constructs a half-open byte range `[start, end)`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Returns the byte length of the range (`0` if `start >= end`).
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` if the range contains zero bytes (`start >= end`).
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` if `self` and `other` do not overlap.
    #[must_use]
    pub const fn is_disjoint_from(self, other: Self) -> bool {
        self.end <= other.start || other.end <= self.start
    }
}

/// Advisory warning emitted when two disjoint non-empty parallel write ranges share a cache line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FalseSharingWarning {
    pub left_branch: usize,
    pub right_branch: usize,
    pub cache_line: usize,
}

/// Error returned when a `Disjoint Fork-Join` partition proof fails (`E-MEM-DISJOINT-FAIL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisjointPartitionError {
    InvertedRange {
        branch_index: usize,
        start: usize,
        end: usize,
    },
    OutOfBounds {
        branch_index: usize,
        range: BufferRange,
        buffer_len: usize,
    },
    OverlappingRanges {
        left_branch: usize,
        left: BufferRange,
        right_branch: usize,
        right: BufferRange,
    },
    LeaseNotUserOwned {
        lease_id: BufLeaseId,
        state: LeaseState,
    },
    BufferLengthMismatch {
        expected: usize,
        actual: usize,
    },
    InvalidCacheLineSize {
        cache_line_size: usize,
    },
}

/// Verified non-overlapping `[start, end)` partition of a buffer for `Disjoint Fork-Join`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisjointPartition {
    buffer_len: usize,
    ranges: Vec<BufferRange>,
    false_sharing_warnings: Vec<FalseSharingWarning>,
}

impl DisjointPartition {
    /// Verifies that `ranges` are valid, in-bounds, and pairwise disjoint over `buffer_len`
    /// using [`DEFAULT_CACHE_LINE_SIZE`] for false-sharing detection.
    ///
    /// # Errors
    /// Returns [`DisjointPartitionError`] (`InvertedRange`, `OutOfBounds`, or `OverlappingRanges`)
    /// if any range is invalid or overlaps another range.
    pub fn verify(
        buffer_len: usize,
        ranges: &[BufferRange],
    ) -> Result<Self, DisjointPartitionError> {
        Self::verify_with_cache_line(buffer_len, ranges, DEFAULT_CACHE_LINE_SIZE)
    }

    /// Verifies `ranges` over `buffer_len` using an explicit `cache_line_size` in bytes.
    ///
    /// # Errors
    /// Returns [`DisjointPartitionError::InvalidCacheLineSize`] if `cache_line_size == 0`, or
    /// `InvertedRange`, `OutOfBounds`, or `OverlappingRanges` if any range fails validation.
    pub fn verify_with_cache_line(
        buffer_len: usize,
        ranges: &[BufferRange],
        cache_line_size: usize,
    ) -> Result<Self, DisjointPartitionError> {
        if cache_line_size == 0 {
            return Err(DisjointPartitionError::InvalidCacheLineSize { cache_line_size });
        }
        for (branch_index, &range) in ranges.iter().enumerate() {
            if range.start > range.end {
                return Err(DisjointPartitionError::InvertedRange {
                    branch_index,
                    start: range.start,
                    end: range.end,
                });
            }
            if range.end > buffer_len {
                return Err(DisjointPartitionError::OutOfBounds {
                    branch_index,
                    range,
                    buffer_len,
                });
            }
        }

        let indexed = Self::sorted_indexed(ranges);
        for pair in indexed.windows(2) {
            let ((left_branch, left), (right_branch, right)) = (pair[0], pair[1]);
            if !left.is_disjoint_from(right) {
                return Err(DisjointPartitionError::OverlappingRanges {
                    left_branch,
                    left,
                    right_branch,
                    right,
                });
            }
        }

        let mut false_sharing_warnings = Vec::new();
        let mut prev_non_empty: Option<(usize, BufferRange)> = None;
        for &(branch, range) in &indexed {
            if range.is_empty() {
                continue;
            }
            if let Some((left_branch, prev)) = prev_non_empty {
                let cache_line = range.start / cache_line_size;
                if (prev.end - 1) / cache_line_size == cache_line {
                    false_sharing_warnings.push(FalseSharingWarning {
                        left_branch,
                        right_branch: branch,
                        cache_line,
                    });
                }
            }
            prev_non_empty = Some((branch, range));
        }

        Ok(Self {
            buffer_len,
            ranges: ranges.to_vec(),
            false_sharing_warnings,
        })
    }

    /// Verifies a disjoint partition over a user-owned [`BufLease`].
    ///
    /// # Errors
    /// Returns [`DisjointPartitionError::LeaseNotUserOwned`] if `lease` is not user-owned,
    /// or [`DisjointPartitionError`] if `ranges` fail bounds or disjointness checks.
    pub fn verify_lease(
        lease: &BufLease,
        ranges: &[BufferRange],
    ) -> Result<Self, DisjointPartitionError> {
        if !lease.state().is_user_owned() {
            return Err(DisjointPartitionError::LeaseNotUserOwned {
                lease_id: lease.id(),
                state: lease.state(),
            });
        }
        Self::verify(lease.capacity(), ranges)
    }

    /// Returns the total buffer length in bytes covered by this partition.
    #[must_use]
    pub const fn buffer_len(&self) -> usize {
        self.buffer_len
    }

    /// Returns the ordered slice of verified [`BufferRange`] partitions.
    #[must_use]
    pub fn ranges(&self) -> &[BufferRange] {
        &self.ranges
    }

    /// Returns any advisory [`FalseSharingWarning`] diagnostics detected across cache lines.
    #[must_use]
    pub fn false_sharing_warnings(&self) -> &[FalseSharingWarning] {
        &self.false_sharing_warnings
    }

    /// Splits `buf` into non-overlapping mutable sub-slices matching `self.ranges()` order.
    ///
    /// # Errors
    /// Returns [`DisjointPartitionError::BufferLengthMismatch`] if `buf.len() != self.buffer_len()`.
    pub fn split_mut<'a>(
        &self,
        buf: &'a mut [u8],
    ) -> Result<Vec<&'a mut [u8]>, DisjointPartitionError> {
        if buf.len() != self.buffer_len {
            return Err(DisjointPartitionError::BufferLengthMismatch {
                expected: self.buffer_len,
                actual: buf.len(),
            });
        }
        let mut slots: Vec<Option<&'a mut [u8]>> = (0..self.ranges.len()).map(|_| None).collect();
        let (mut cursor, mut rest) = (0usize, buf);
        for (branch_idx, range) in Self::sorted_indexed(&self.ranges) {
            let (_, tail) = rest.split_at_mut(range.start - cursor);
            let (slice, next_rest) = tail.split_at_mut(range.end - range.start);
            slots[branch_idx] = Some(slice);
            cursor = range.end;
            rest = next_rest;
        }
        Ok(slots.into_iter().map(Option::unwrap_or_default).collect())
    }

    fn sorted_indexed(ranges: &[BufferRange]) -> Vec<(usize, BufferRange)> {
        let mut indexed: Vec<_> = ranges.iter().copied().enumerate().collect();
        indexed.sort_by_key(|&(idx, r)| (r.start, r.end, idx));
        indexed
    }
}

#[cfg(test)]
#[path = "buf_lease_p1_tests.rs"]
mod buf_lease_p1_tests;
#[cfg(test)]
#[path = "buf_lease_p2_tests.rs"]
mod buf_lease_p2_tests;
