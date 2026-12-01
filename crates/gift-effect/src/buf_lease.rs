#![forbid(unsafe_code)]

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
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }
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
    #[must_use]
    pub const fn is_user_owned(self) -> bool {
        matches!(self, Self::UserOwned)
    }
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

    #[must_use]
    pub const fn id(&self) -> BufLeaseId {
        self.id
    }
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }
    #[must_use]
    pub const fn state(&self) -> LeaseState {
        self.state
    }
    #[must_use]
    pub const fn last_transferred(&self) -> usize {
        self.last_transferred
    }

    pub fn read_bytes(&self) -> Result<&[u8], DmaLeaseError> {
        self.state.require_user_owned(self.id, "read")?;
        Ok(&self.data)
    }

    pub fn write_bytes_mut(&mut self) -> Result<&mut [u8], DmaLeaseError> {
        self.state.require_user_owned(self.id, "write")?;
        Ok(&mut self.data)
    }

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
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn allocate_lease(&mut self, capacity: usize) -> Result<BufLease, DmaLeaseError> {
        let lease_id = BufLeaseId(Self::next_seq(&mut self.next_lease_id)?);
        self.lease_states.insert(lease_id, LeaseState::UserOwned);
        Ok(BufLease::new(lease_id, capacity))
    }

    #[must_use]
    pub fn acquire_from_pool(&mut self) -> Option<BufLease> {
        let mut lease = self.pool.pop()?;
        lease.last_transferred = 0;
        self.transition_lease(&mut lease, LeaseState::UserOwned);
        Some(lease)
    }

    pub fn submit_lease(&mut self, lease: BufLease) -> Result<IoSubmission, DmaLeaseError> {
        self.submit_lease_in_tier(lease, DmaUnwindTier::Adj)
    }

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

    pub fn complete_cqe(
        &mut self,
        sqe_id: u64,
        bytes_transferred: usize,
    ) -> Result<CqeOutcome, DmaLeaseError> {
        self.complete_cqe_with_flags(sqe_id, bytes_transferred, 0)
    }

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

    pub fn check_user_read(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "read")
    }
    pub fn check_user_write(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "write")
    }
    pub fn check_user_free(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "free")
    }

    pub fn release_user_lease(&mut self, lease: BufLease) -> Result<BufLeaseId, DmaLeaseError> {
        lease.state.require_user_owned(lease.id, "free")?;
        self.check_user_access(lease.id, "free")?;
        let id = lease.id;
        self.park_in_pool(lease);
        Ok(id)
    }

    #[must_use]
    pub fn lease_state(&self, lease_id: BufLeaseId) -> Option<LeaseState> {
        self.lease_states.get(&lease_id).copied()
    }
    #[must_use]
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }
    #[must_use]
    pub fn orphan_count(&self) -> usize {
        self.orphaned.len()
    }
    #[must_use]
    pub fn pool_len(&self) -> usize {
        self.pool.len()
    }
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
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }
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
    pub fn verify(
        buffer_len: usize,
        ranges: &[BufferRange],
    ) -> Result<Self, DisjointPartitionError> {
        Self::verify_with_cache_line(buffer_len, ranges, DEFAULT_CACHE_LINE_SIZE)
    }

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

    #[must_use]
    pub const fn buffer_len(&self) -> usize {
        self.buffer_len
    }
    #[must_use]
    pub fn ranges(&self) -> &[BufferRange] {
        &self.ranges
    }
    #[must_use]
    pub fn false_sharing_warnings(&self) -> &[FalseSharingWarning] {
        &self.false_sharing_warnings
    }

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
mod tests {
    use super::*;

    fn assert_user_ops_rejected(
        table: &OrphanDmaTable,
        lease_id: BufLeaseId,
        expected: impl Fn(&'static str) -> DmaLeaseError,
    ) {
        assert_eq!(table.check_user_read(lease_id), Err(expected("read")));
        assert_eq!(table.check_user_write(lease_id), Err(expected("write")));
        assert_eq!(table.check_user_free(lease_id), Err(expected("free")));
    }

    #[test]
    fn normal_submit_and_cqe_returns_linear_ownership() {
        let mut table = OrphanDmaTable::new();
        let mut lease = table.allocate_lease(128).expect("allocate lease");
        let lease_id = lease.id();
        assert_eq!(
            (lease.state(), table.lease_state(lease_id)),
            (LeaseState::UserOwned, Some(LeaseState::UserOwned))
        );

        lease.write_at(0, b"gift-io").expect("user-owned write");
        assert_eq!(
            &lease.read_bytes().expect("user-owned read")[..7],
            b"gift-io"
        );

        let sub = table.submit_lease(lease).expect("submit to kernel");
        assert_eq!(
            (
                sub.lease_id,
                sub.sqe_id,
                table.in_flight_count(),
                table.orphan_count()
            ),
            (lease_id, 1, 1, 0)
        );
        assert_eq!(
            table.lease_state(lease_id),
            Some(LeaseState::SubmittedToKernel { sqe_id: 1 })
        );

        let partial = table
            .complete_cqe_with_flags(sub.sqe_id, 32, IORING_CQE_F_MORE)
            .expect("partial CQE");
        assert_eq!(
            partial,
            CqeOutcome::PartialProgress {
                lease_id,
                sqe_id: 1,
                bytes_transferred: 32
            }
        );
        assert_eq!(table.in_flight_count(), 1);

        let CqeOutcome::ReturnedToUser {
            lease: returned,
            sqe_id,
            bytes_transferred,
        } = table.complete_cqe(sub.sqe_id, 64).expect("terminal CQE")
        else {
            panic!("expected ReturnedToUser");
        };
        assert_eq!(
            (
                sqe_id,
                bytes_transferred,
                returned.id(),
                returned.state(),
                returned.last_transferred()
            ),
            (1, 64, lease_id, LeaseState::UserOwned, 64)
        );
        assert_eq!(
            &returned.read_bytes().expect("readable after CQE")[..7],
            b"gift-io"
        );
        assert_eq!((table.in_flight_count(), table.pool_len()), (0, 0));
        assert_eq!(
            table.complete_cqe(sub.sqe_id, 64),
            Err(DmaLeaseError::DuplicateCqe { sqe_id: 1 })
        );
    }

    #[test]
    fn cancel_before_cqe_parks_orphan_and_reclaims_on_terminal_cqe() {
        let mut table = OrphanDmaTable::new();
        let lease = table.allocate_lease(256).expect("allocate lease");
        let lease_id = lease.id();
        let sub = table.submit_lease(lease).expect("submit");
        assert_eq!(table.in_flight_count(), 1);

        let cancel = table
            .cancel_in_flight(sub.sqe_id)
            .expect("cancel in-flight");
        assert_eq!(
            (cancel.lease_id, cancel.target_sqe_id, cancel.opcode),
            (lease_id, sub.sqe_id, IORING_OP_ASYNC_CANCEL)
        );
        assert_ne!(cancel.cancel_sqe_id, sub.sqe_id);
        assert_eq!(
            (
                table.in_flight_count(),
                table.orphan_count(),
                table.pool_len()
            ),
            (0, 1, 0)
        );
        assert_eq!(
            table.lease_state(lease_id),
            Some(LeaseState::OrphanedPendingCqe {
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id
            })
        );
        assert_eq!(
            table.sqe_log().last(),
            Some(&SqeRecord {
                sqe_id: cancel.cancel_sqe_id,
                op: SqeOp::AsyncCancel {
                    opcode: IORING_OP_ASYNC_CANCEL,
                    target_sqe_id: sub.sqe_id,
                    lease_id
                },
            })
        );
        assert_eq!(
            table.cancel_in_flight(sub.sqe_id),
            Err(DmaLeaseError::AlreadyOrphaned {
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id
            })
        );

        let outcome = table.complete_cqe(sub.sqe_id, 0).expect("orphan CQE");
        assert_eq!(
            outcome,
            CqeOutcome::ReclaimedOrphanToPool {
                lease_id,
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
                bytes_transferred: 0,
            }
        );
        assert_eq!(
            (
                table.orphan_count(),
                table.pool_len(),
                table.lease_state(lease_id)
            ),
            (0, 1, Some(LeaseState::ReturnedToPool))
        );

        let reused = table.acquire_from_pool().expect("buffer in pool");
        assert_eq!(
            (reused.id(), reused.state(), table.pool_len()),
            (lease_id, LeaseState::UserOwned, 0)
        );
    }

    #[test]
    fn uaf_and_double_free_rejected_while_in_flight_orphaned_or_pooled() {
        let mut table = OrphanDmaTable::new();
        let lease = table.allocate_lease(64).expect("allocate");
        let lease_id = lease.id();

        let strict_lease = table.allocate_lease(64).expect("allocate strict");
        let strict_id = strict_lease.id();
        assert_eq!(
            table.submit_lease_in_tier(strict_lease, DmaUnwindTier::Strict),
            Err(DmaLeaseError::DmaTierViolation {
                lease_id: strict_id,
                tier: DmaUnwindTier::Strict
            })
        );

        let sub = table.submit_lease(lease).expect("submit");
        assert_user_ops_rejected(&table, lease_id, |attempted_op| {
            DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id: sub.sqe_id,
                attempted_op,
            }
        });

        let cancel = table.cancel_in_flight(sub.sqe_id).expect("cancel");
        assert_user_ops_rejected(&table, lease_id, |attempted_op| {
            DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
                attempted_op,
            }
        });

        table.complete_cqe(sub.sqe_id, 16).expect("reclaim orphan");
        assert_eq!(
            table.check_user_free(lease_id),
            Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op: "free"
            })
        );
        assert_eq!(
            table.check_user_read(lease_id),
            Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op: "read"
            })
        );
    }

    #[test]
    fn disjoint_partition_accepts_non_overlapping_and_splits_mutably() {
        let ranges = [
            BufferRange::new(128, 192),
            BufferRange::new(0, 64),
            BufferRange::new(64, 128),
        ];
        let part = DisjointPartition::verify(256, &ranges).expect("valid disjoint partition");
        assert_eq!(part.buffer_len(), 256);
        assert!(part.false_sharing_warnings().is_empty());

        let mut buf = vec![0u8; 256];
        {
            let mut slices = part.split_mut(&mut buf).expect("safe split_mut");
            assert_eq!(slices.len(), 3);
            for (slice, fill) in slices.iter_mut().zip([0xAA, 0xBB, 0xCC]) {
                slice.fill(fill);
            }
        }
        for (range, expected) in [
            (0..64, 0xBB),
            (64..128, 0xCC),
            (128..192, 0xAA),
            (192..256, 0x00),
        ] {
            assert!(buf[range].iter().all(|&b| b == expected));
        }

        let shared = [BufferRange::new(0, 16), BufferRange::new(16, 32)];
        let warn_part = DisjointPartition::verify(64, &shared).expect("disjoint");
        assert_eq!(
            warn_part.false_sharing_warnings(),
            &[FalseSharingWarning {
                left_branch: 0,
                right_branch: 1,
                cache_line: 0
            }]
        );
    }

    #[test]
    fn disjoint_partition_rejects_overlaps_bounds_and_inversions() {
        for (a, b) in [((0, 50), (40, 80)), ((10, 90), (20, 30))] {
            let (left, right) = (BufferRange::new(a.0, a.1), BufferRange::new(b.0, b.1));
            assert_eq!(
                DisjointPartition::verify(100, &[left, right]),
                Err(DisjointPartitionError::OverlappingRanges {
                    left_branch: 0,
                    left,
                    right_branch: 1,
                    right
                })
            );
        }
        assert_eq!(
            DisjointPartition::verify(64, &[BufferRange::new(32, 65)]),
            Err(DisjointPartitionError::OutOfBounds {
                branch_index: 0,
                range: BufferRange::new(32, 65),
                buffer_len: 64,
            })
        );
        assert_eq!(
            DisjointPartition::verify(64, &[BufferRange::new(20, 10)]),
            Err(DisjointPartitionError::InvertedRange {
                branch_index: 0,
                start: 20,
                end: 10
            })
        );
    }
}
