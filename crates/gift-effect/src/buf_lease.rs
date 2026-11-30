#![forbid(unsafe_code)]

//! Zero-`Pin` linear completion-based async I/O (`BufLease`, `OrphanDmaTable`) and
//! `Disjoint Fork-Join` partition verification (`DisjointPartition`).
//!
//! Implements the Layer-2 completion-I/O and disjoint-range contracts specified in
//! `spec/03_MEMORY_MVS2A_LINEAR_AND_CONCURRENCY.md` (§3 and §4.1):
//! - Linear ownership transfer to the kernel via [`OrphanDmaTable::submit_lease`], eliminating
//!   `Pin` and self-referential futures while forbidding user-space read/write/free while in-flight.
//! - Cancellation-safe DMA custody via [`OrphanDmaTable::cancel_in_flight`], parking cancelled
//!   in-flight buffers in [`LeaseState::OrphanedPendingCqe`] and emitting an
//!   [`IORING_OP_ASYNC_CANCEL`] submission rather than freeing prematurely.
//! - Terminal-CQE-only reclamation via [`OrphanDmaTable::complete_cqe`] and
//!   [`OrphanDmaTable::complete_cqe_with_flags`], guaranteeing zero use-after-free, zero `Pin`,
//!   and zero double-free.
//! - Static/runtime disjoint `[start, end)` partition verification via [`DisjointPartition`]
//!   with safe mutable slice splitting and cache-line false-sharing detection.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Linux `io_uring` opcode for asynchronous cancellation (`IORING_OP_ASYNC_CANCEL`).
pub const IORING_OP_ASYNC_CANCEL: u8 = 14;

/// Linux `io_uring` CQE flag indicating more completions will follow for the same SQE
/// (`IORING_CQE_F_MORE`). A CQE with this flag set is non-terminal and MUST NOT release DMA custody.
pub const IORING_CQE_F_MORE: u32 = 1 << 1;

/// Default hardware cache-line alignment in bytes for false-sharing detection (x86_64 / ARM64).
pub const DEFAULT_CACHE_LINE_SIZE: usize = 64;

/// Unique linear identifier for a DMA-capable [`BufLease`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufLeaseId(pub u64);

impl BufLeaseId {
    /// Constructs a new [`BufLeaseId`] from a raw `u64`.
    #[must_use]
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    /// Returns the underlying numeric identifier.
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
    /// Exclusively owned by user-space task code; reads, writes, and submission are permitted.
    UserOwned,
    /// Linearly transferred to the kernel for an in-flight I/O operation; user access is forbidden.
    SubmittedToKernel { sqe_id: u64 },
    /// Originating task was cancelled before CQE arrival; an `IORING_OP_ASYNC_CANCEL` SQE has been
    /// submitted and the buffer is parked in [`OrphanDmaTable`] until the terminal CQE arrives.
    OrphanedPendingCqe { sqe_id: u64, cancel_sqe_id: u64 },
    /// Terminal CQE arrived after task cancellation and the buffer was safely returned to the pool.
    ReturnedToPool,
}

impl LeaseState {
    /// Returns `true` iff user-space code currently holds exclusive ownership and may access data.
    #[must_use]
    pub const fn is_user_owned(self) -> bool {
        matches!(self, Self::UserOwned)
    }

    /// Returns `true` iff the kernel still holds DMA custody over the buffer.
    #[must_use]
    pub const fn is_kernel_custody(self) -> bool {
        matches!(
            self,
            Self::SubmittedToKernel { .. } | Self::OrphanedPendingCqe { .. }
        )
    }
}

/// Unwind tier classification for DMA submission checks (`spec/03` §2.1 & §3.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DmaUnwindTier {
    /// `Tier L-Strict` (`NoUnwind`): in-flight DMA is forbidden (`E-MEM-DMA-TIER-VIOLATION`).
    Strict,
    /// `Tier L-Iso` (`TypedErr`): synchronous cleanup only; in-flight async DMA is forbidden.
    Iso,
    /// `Tier L-Adj` (`BoundedAbort`): async/compensation tier required for in-flight DMA.
    Adj,
}

/// Zero-`Pin` linear buffer lease for completion-based async I/O.
///
/// Intentionally neither `Copy` nor `Clone`: ownership transfers linearly by value between
/// user-space code, [`OrphanDmaTable`], and the buffer pool.
#[derive(Debug, PartialEq, Eq)]
pub struct BufLease {
    id: BufLeaseId,
    capacity: usize,
    state: LeaseState,
    data: Vec<u8>,
    last_transferred: usize,
}

impl BufLease {
    /// Creates a new user-owned [`BufLease`] with fixed byte capacity.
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

    /// Returns the unique [`BufLeaseId`].
    #[must_use]
    pub const fn id(&self) -> BufLeaseId {
        self.id
    }

    /// Returns the fixed buffer capacity in bytes.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    /// Returns the current [`LeaseState`].
    #[must_use]
    pub const fn state(&self) -> LeaseState {
        self.state
    }

    /// Returns the number of bytes transferred by the most recent completed I/O operation.
    #[must_use]
    pub const fn last_transferred(&self) -> usize {
        self.last_transferred
    }

    /// Borrows the underlying bytes for reading if the lease is [`LeaseState::UserOwned`].
    pub fn read_bytes(&self) -> Result<&[u8], DmaLeaseError> {
        self.ensure_user_owned("read")?;
        Ok(&self.data)
    }

    /// Borrows the underlying bytes mutably if the lease is [`LeaseState::UserOwned`].
    pub fn write_bytes_mut(&mut self) -> Result<&mut [u8], DmaLeaseError> {
        self.ensure_user_owned("write")?;
        Ok(&mut self.data)
    }

    /// Writes `src` into the buffer at `offset` if the lease is [`LeaseState::UserOwned`].
    pub fn write_at(&mut self, offset: usize, src: &[u8]) -> Result<(), DmaLeaseError> {
        self.ensure_user_owned("write")?;
        let end = offset
            .checked_add(src.len())
            .ok_or(DmaLeaseError::OutOfBoundsWrite {
                lease_id: self.id,
                offset,
                write_len: src.len(),
                capacity: self.capacity,
            })?;
        if end > self.capacity {
            return Err(DmaLeaseError::OutOfBoundsWrite {
                lease_id: self.id,
                offset,
                write_len: src.len(),
                capacity: self.capacity,
            });
        }
        self.data[offset..end].copy_from_slice(src);
        Ok(())
    }

    fn ensure_user_owned(&self, op: &'static str) -> Result<(), DmaLeaseError> {
        match self.state {
            LeaseState::UserOwned => Ok(()),
            LeaseState::SubmittedToKernel { sqe_id } => Err(DmaLeaseError::UseAfterSubmit {
                lease_id: self.id,
                sqe_id,
                attempted_op: op,
            }),
            LeaseState::OrphanedPendingCqe {
                sqe_id,
                cancel_sqe_id,
            } => Err(DmaLeaseError::OrphanedInFlight {
                lease_id: self.id,
                sqe_id,
                cancel_sqe_id,
                attempted_op: op,
            }),
            LeaseState::ReturnedToPool => Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id: self.id,
                attempted_op: op,
            }),
        }
    }
}

/// Operation kind recorded in the deterministic SQE submission log.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SqeOp {
    /// Normal completion-based DMA I/O transfer on `lease_id`.
    DmaIo {
        lease_id: BufLeaseId,
        capacity: usize,
    },
    /// Kernel asynchronous cancellation (`IORING_OP_ASYNC_CANCEL`) targeting an in-flight SQE.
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
    /// Non-terminal CQE (`IORING_CQE_F_MORE` set); kernel still retains DMA custody.
    PartialProgress {
        lease_id: BufLeaseId,
        sqe_id: u64,
        bytes_transferred: usize,
    },
    /// Terminal CQE for a live user task; linear [`BufLease`] ownership returns to user-space.
    ReturnedToUser {
        lease: BufLease,
        sqe_id: u64,
        bytes_transferred: usize,
    },
    /// Terminal CQE for a cancelled/orphaned task; buffer was safely reclaimed into the pool.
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
    /// Attempted to submit DMA from a forbidden unwind tier (`E-MEM-DMA-TIER-VIOLATION`).
    DmaTierViolation {
        lease_id: BufLeaseId,
        tier: DmaUnwindTier,
    },
    /// Attempted user-space read, write, free, or resubmit while the kernel owns the buffer.
    UseAfterSubmit {
        lease_id: BufLeaseId,
        sqe_id: u64,
        attempted_op: &'static str,
    },
    /// Attempted user-space access or premature free while the buffer is orphaned pending CQE.
    OrphanedInFlight {
        lease_id: BufLeaseId,
        sqe_id: u64,
        cancel_sqe_id: u64,
        attempted_op: &'static str,
    },
    /// Attempted access, free, or resubmit on a buffer already returned to the pool (double-free).
    AlreadyReturnedToPool {
        lease_id: BufLeaseId,
        attempted_op: &'static str,
    },
    /// Attempted to submit a `BufLeaseId` that is already registered as in-flight or orphaned.
    DuplicateActiveLease {
        lease_id: BufLeaseId,
        state: LeaseState,
    },
    /// Referenced SQE does not exist in the active or orphaned tables.
    UnknownSqe { sqe_id: u64 },
    /// Attempted to cancel an SQE that is already parked in the orphan table.
    AlreadyOrphaned { sqe_id: u64, cancel_sqe_id: u64 },
    /// Duplicate terminal CQE arrived for an already-completed SQE (prevents double-free).
    DuplicateCqe { sqe_id: u64 },
    /// CQE reported more bytes transferred than the buffer's fixed capacity.
    TransferExceedsCapacity {
        lease_id: BufLeaseId,
        sqe_id: u64,
        bytes_transferred: usize,
        capacity: usize,
    },
    /// User-space write exceeded the buffer's fixed capacity.
    OutOfBoundsWrite {
        lease_id: BufLeaseId,
        offset: usize,
        write_len: usize,
        capacity: usize,
    },
    /// Monotonic SQE or lease ID counter overflowed `u64::MAX`.
    SequenceOverflow,
}

#[derive(Debug)]
struct InFlightEntry {
    lease: BufLease,
}

#[derive(Debug)]
struct OrphanEntry {
    lease: BufLease,
    cancel_sqe_id: u64,
}

/// Deterministic completion-I/O scheduler table enforcing zero-`Pin`, zero-UAF, and zero
/// double-free DMA buffer ownership across live submissions and task cancellations.
#[derive(Debug, Default)]
pub struct OrphanDmaTable {
    next_lease_id: u64,
    next_sqe_id: u64,
    in_flight: BTreeMap<u64, InFlightEntry>,
    orphaned: BTreeMap<u64, OrphanEntry>,
    lease_states: BTreeMap<BufLeaseId, LeaseState>,
    completed_sqes: BTreeSet<u64>,
    sqe_log: Vec<SqeRecord>,
    pool: Vec<BufLease>,
}

impl OrphanDmaTable {
    /// Creates an empty deterministic [`OrphanDmaTable`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Allocates a fresh [`BufLease`] with a monotonically increasing [`BufLeaseId`].
    pub fn allocate_lease(&mut self, capacity: usize) -> Result<BufLease, DmaLeaseError> {
        let raw_id = self
            .next_lease_id
            .checked_add(1)
            .ok_or(DmaLeaseError::SequenceOverflow)?;
        self.next_lease_id = raw_id;
        let lease_id = BufLeaseId(raw_id);
        self.lease_states.insert(lease_id, LeaseState::UserOwned);
        Ok(BufLease::new(lease_id, capacity))
    }

    /// Re-acquires a safely reclaimed buffer from the pool, transitioning it from
    /// [`LeaseState::ReturnedToPool`] back to [`LeaseState::UserOwned`].
    #[must_use]
    pub fn acquire_from_pool(&mut self) -> Option<BufLease> {
        let mut lease = self.pool.pop()?;
        lease.state = LeaseState::UserOwned;
        lease.last_transferred = 0;
        self.lease_states.insert(lease.id, LeaseState::UserOwned);
        Some(lease)
    }

    /// Transfers linear ownership of `lease` to the kernel (defaulting to [`DmaUnwindTier::Adj`]).
    ///
    /// While in-flight, user-space no longer owns the [`BufLease`], and any attempted read, write,
    /// or free on `lease.id()` is rejected.
    pub fn submit_lease(&mut self, lease: BufLease) -> Result<IoSubmission, DmaLeaseError> {
        self.submit_lease_in_tier(lease, DmaUnwindTier::Adj)
    }

    /// Transfers linear ownership of `lease` to the kernel after validating `tier`.
    ///
    /// Rejects [`DmaUnwindTier::Strict`] and [`DmaUnwindTier::Iso`] per `spec/03` §3.1.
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
        lease.ensure_user_owned("submit")?;

        if let Some(&tracked) = self.lease_states.get(&lease.id)
            && !tracked.is_user_owned()
        {
            return Err(DmaLeaseError::DuplicateActiveLease {
                lease_id: lease.id,
                state: tracked,
            });
        }

        let sqe_id = self.alloc_sqe_id()?;
        let lease_id = lease.id;
        let capacity = lease.capacity;

        lease.state = LeaseState::SubmittedToKernel { sqe_id };
        self.lease_states.insert(lease_id, lease.state);
        self.in_flight.insert(sqe_id, InFlightEntry { lease });
        self.sqe_log.push(SqeRecord {
            sqe_id,
            op: SqeOp::DmaIo { lease_id, capacity },
        });

        Ok(IoSubmission { lease_id, sqe_id })
    }

    /// Cancels an in-flight operation on task cancellation.
    ///
    /// NEVER frees or returns the buffer prematurely: transitions the lease to
    /// [`LeaseState::OrphanedPendingCqe`], logs an [`IORING_OP_ASYNC_CANCEL`] submission,
    /// and parks the buffer in the orphan table until its terminal CQE arrives.
    pub fn cancel_in_flight(&mut self, sqe_id: u64) -> Result<CancelSubmission, DmaLeaseError> {
        if let Some(orphan) = self.orphaned.get(&sqe_id) {
            return Err(DmaLeaseError::AlreadyOrphaned {
                sqe_id,
                cancel_sqe_id: orphan.cancel_sqe_id,
            });
        }

        let mut entry = self
            .in_flight
            .remove(&sqe_id)
            .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;

        let cancel_sqe_id = self.alloc_sqe_id()?;
        let lease_id = entry.lease.id;

        entry.lease.state = LeaseState::OrphanedPendingCqe {
            sqe_id,
            cancel_sqe_id,
        };
        self.lease_states.insert(lease_id, entry.lease.state);
        self.orphaned.insert(
            sqe_id,
            OrphanEntry {
                lease: entry.lease,
                cancel_sqe_id,
            },
        );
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

    /// Processes a terminal CQE (`cqe_flags = 0`) for `sqe_id`.
    ///
    /// - If the originating task is still live, returns [`CqeOutcome::ReturnedToUser`] with linear
    ///   ownership of the [`BufLease`] restored to [`LeaseState::UserOwned`].
    /// - If the originating task was cancelled, removes the buffer from the orphan table,
    ///   transitions it to [`LeaseState::ReturnedToPool`], and parks it in the pool.
    pub fn complete_cqe(
        &mut self,
        sqe_id: u64,
        bytes_transferred: usize,
    ) -> Result<CqeOutcome, DmaLeaseError> {
        self.complete_cqe_with_flags(sqe_id, bytes_transferred, 0)
    }

    /// Processes a CQE with explicit `cqe_flags` (e.g., [`IORING_CQE_F_MORE`]).
    ///
    /// Non-terminal CQEs with [`IORING_CQE_F_MORE`] set leave DMA custody intact.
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

        if let Some(entry) = self.in_flight.get_mut(&sqe_id) {
            if bytes_transferred > entry.lease.capacity {
                return Err(DmaLeaseError::TransferExceedsCapacity {
                    lease_id: entry.lease.id,
                    sqe_id,
                    bytes_transferred,
                    capacity: entry.lease.capacity,
                });
            }
            if is_more {
                entry.lease.last_transferred = bytes_transferred;
                return Ok(CqeOutcome::PartialProgress {
                    lease_id: entry.lease.id,
                    sqe_id,
                    bytes_transferred,
                });
            }
            let mut entry = self
                .in_flight
                .remove(&sqe_id)
                .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;
            entry.lease.state = LeaseState::UserOwned;
            entry.lease.last_transferred = bytes_transferred;
            self.lease_states
                .insert(entry.lease.id, LeaseState::UserOwned);
            self.completed_sqes.insert(sqe_id);
            return Ok(CqeOutcome::ReturnedToUser {
                lease: entry.lease,
                sqe_id,
                bytes_transferred,
            });
        }

        if let Some(entry) = self.orphaned.get_mut(&sqe_id) {
            if bytes_transferred > entry.lease.capacity {
                return Err(DmaLeaseError::TransferExceedsCapacity {
                    lease_id: entry.lease.id,
                    sqe_id,
                    bytes_transferred,
                    capacity: entry.lease.capacity,
                });
            }
            if is_more {
                entry.lease.last_transferred = bytes_transferred;
                return Ok(CqeOutcome::PartialProgress {
                    lease_id: entry.lease.id,
                    sqe_id,
                    bytes_transferred,
                });
            }
            let mut entry = self
                .orphaned
                .remove(&sqe_id)
                .ok_or(DmaLeaseError::UnknownSqe { sqe_id })?;
            let lease_id = entry.lease.id;
            let cancel_sqe_id = entry.cancel_sqe_id;
            entry.lease.state = LeaseState::ReturnedToPool;
            entry.lease.last_transferred = bytes_transferred;
            self.lease_states.insert(lease_id, LeaseState::ReturnedToPool);
            self.completed_sqes.insert(sqe_id);
            self.pool.push(entry.lease);
            return Ok(CqeOutcome::ReclaimedOrphanToPool {
                lease_id,
                sqe_id,
                cancel_sqe_id,
                bytes_transferred,
            });
        }

        Err(DmaLeaseError::UnknownSqe { sqe_id })
    }

    /// Checks whether user-space may read `lease_id`, rejecting in-flight, orphaned, or pooled
    /// leases to enforce zero UAF.
    pub fn check_user_read(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "read")
    }

    /// Checks whether user-space may write `lease_id`, rejecting in-flight, orphaned, or pooled
    /// leases to enforce zero UAF.
    pub fn check_user_write(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "write")
    }

    /// Checks whether user-space may free `lease_id`, rejecting in-flight, orphaned, or already
    /// pooled leases to enforce zero UAF and zero double-free.
    pub fn check_user_free(&self, lease_id: BufLeaseId) -> Result<(), DmaLeaseError> {
        self.check_user_access(lease_id, "free")
    }

    /// Returns a user-owned [`BufLease`] directly to the pool (normal user-initiated release).
    ///
    /// Rejects any lease not currently in [`LeaseState::UserOwned`].
    pub fn release_user_lease(&mut self, mut lease: BufLease) -> Result<BufLeaseId, DmaLeaseError> {
        lease.ensure_user_owned("free")?;
        if let Some(&tracked) = self.lease_states.get(&lease.id)
            && !tracked.is_user_owned()
        {
            return self.check_user_access(lease.id, "free").map(|()| lease.id);
        }
        let id = lease.id;
        lease.state = LeaseState::ReturnedToPool;
        self.lease_states.insert(id, LeaseState::ReturnedToPool);
        self.pool.push(lease);
        Ok(id)
    }

    /// Returns the tracked [`LeaseState`] for `lease_id`, if known.
    #[must_use]
    pub fn lease_state(&self, lease_id: BufLeaseId) -> Option<LeaseState> {
        self.lease_states.get(&lease_id).copied()
    }

    /// Returns the number of live (non-cancelled) in-flight SQEs.
    #[must_use]
    pub fn in_flight_count(&self) -> usize {
        self.in_flight.len()
    }

    /// Returns the number of cancelled operations currently parked awaiting terminal CQEs.
    #[must_use]
    pub fn orphan_count(&self) -> usize {
        self.orphaned.len()
    }

    /// Returns the number of buffers safely reclaimed and sitting in the pool.
    #[must_use]
    pub fn pool_len(&self) -> usize {
        self.pool.len()
    }

    /// Returns the deterministic log of all SQE submissions (both DMA I/O and async cancels).
    #[must_use]
    pub fn sqe_log(&self) -> &[SqeRecord] {
        &self.sqe_log
    }

    fn alloc_sqe_id(&mut self) -> Result<u64, DmaLeaseError> {
        let next = self
            .next_sqe_id
            .checked_add(1)
            .ok_or(DmaLeaseError::SequenceOverflow)?;
        self.next_sqe_id = next;
        Ok(next)
    }

    fn check_user_access(
        &self,
        lease_id: BufLeaseId,
        op: &'static str,
    ) -> Result<(), DmaLeaseError> {
        match self.lease_states.get(&lease_id).copied() {
            Some(LeaseState::UserOwned) | None => Ok(()),
            Some(LeaseState::SubmittedToKernel { sqe_id }) => Err(DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id,
                attempted_op: op,
            }),
            Some(LeaseState::OrphanedPendingCqe {
                sqe_id,
                cancel_sqe_id,
            }) => Err(DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id,
                cancel_sqe_id,
                attempted_op: op,
            }),
            Some(LeaseState::ReturnedToPool) => Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op: op,
            }),
        }
    }
}

/// Half-open byte sub-range `[start, end)` of a buffer for `Disjoint Fork-Join`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BufferRange {
    pub start: usize,
    pub end: usize,
}

impl BufferRange {
    /// Creates a half-open range `[start, end)`.
    #[must_use]
    pub const fn new(start: usize, end: usize) -> Self {
        Self { start, end }
    }

    /// Returns the byte length `end - start` (or `0` if inverted).
    #[must_use]
    pub const fn len(self) -> usize {
        self.end.saturating_sub(self.start)
    }

    /// Returns `true` iff `start >= end`.
    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.start >= self.end
    }

    /// Returns `true` iff the Octagon disjointness predicate `(r_i <= l_j) || (r_j <= l_i)` holds.
    #[must_use]
    pub const fn is_disjoint_from(self, other: Self) -> bool {
        self.end <= other.start || other.end <= self.start
    }
}

/// Advisory warning emitted when two disjoint non-empty parallel write ranges share a cache line
/// (`W-MEM-FALSE-SHARING`, `spec/03` §4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FalseSharingWarning {
    pub left_branch: usize,
    pub right_branch: usize,
    pub cache_line: usize,
}

/// Error returned when a `Disjoint Fork-Join` partition proof fails (`E-MEM-DISJOINT-FAIL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisjointPartitionError {
    /// Range has `start > end`.
    InvertedRange {
        branch_index: usize,
        start: usize,
        end: usize,
    },
    /// Range extends beyond the buffer length (`end > buffer_len`).
    OutOfBounds {
        branch_index: usize,
        range: BufferRange,
        buffer_len: usize,
    },
    /// Two parallel branches overlap (`!(r_i <= l_j || r_j <= l_i)`).
    OverlappingRanges {
        left_branch: usize,
        left: BufferRange,
        right_branch: usize,
        right: BufferRange,
    },
    /// Attempted to partition a [`BufLease`] that is not [`LeaseState::UserOwned`]
    /// (`E-MEM-PAR-LINEAR-CAPTURE`).
    LeaseNotUserOwned {
        lease_id: BufLeaseId,
        state: LeaseState,
    },
    /// Slice passed to [`DisjointPartition::split_mut`] did not match the verified `buffer_len`.
    BufferLengthMismatch { expected: usize, actual: usize },
    /// Cache line size must be non-zero.
    InvalidCacheLineSize { cache_line_size: usize },
}

/// Verified non-overlapping `[start, end)` partition of a buffer for `Disjoint Fork-Join`.
///
/// Guarantees:
/// 1. Every branch range satisfies `0 <= start <= end <= buffer_len`.
/// 2. Every pair of distinct branches `(i, j)` satisfies `(r_i <= l_j) || (r_j <= l_i)`.
/// 3. Optional cache-line false-sharing diagnostics are computed deterministically.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisjointPartition {
    buffer_len: usize,
    ranges: Vec<BufferRange>,
    false_sharing_warnings: Vec<FalseSharingWarning>,
}

impl DisjointPartition {
    /// Verifies that `ranges` are pairwise disjoint within `[0, buffer_len)` using
    /// [`DEFAULT_CACHE_LINE_SIZE`].
    pub fn verify(
        buffer_len: usize,
        ranges: &[BufferRange],
    ) -> Result<Self, DisjointPartitionError> {
        Self::verify_with_cache_line(buffer_len, ranges, DEFAULT_CACHE_LINE_SIZE)
    }

    /// Verifies that `ranges` are pairwise disjoint within `[0, buffer_len)` and checks for
    /// cross-branch false sharing at `cache_line_size`-byte granularity.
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

        let mut indexed: Vec<(usize, BufferRange)> = ranges.iter().copied().enumerate().collect();
        indexed.sort_by_key(|&(idx, r)| (r.start, r.end, idx));

        let mut false_sharing_warnings = Vec::new();
        let mut prev_non_empty: Option<(usize, BufferRange)> = None;

        for pair in indexed.windows(2) {
            let (left_branch, left) = pair[0];
            let (right_branch, right) = pair[1];
            if !left.is_disjoint_from(right) {
                return Err(DisjointPartitionError::OverlappingRanges {
                    left_branch,
                    left,
                    right_branch,
                    right,
                });
            }
        }

        for &(branch, range) in &indexed {
            if range.is_empty() {
                continue;
            }
            if let Some((prev_branch, prev_range)) = prev_non_empty {
                let prev_last_line = (prev_range.end - 1) / cache_line_size;
                let curr_first_line = range.start / cache_line_size;
                if prev_last_line == curr_first_line {
                    false_sharing_warnings.push(FalseSharingWarning {
                        left_branch: prev_branch,
                        right_branch: branch,
                        cache_line: curr_first_line,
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

    /// Verifies a [`DisjointPartition`] against a [`BufLease`], rejecting leases that are not
    /// currently [`LeaseState::UserOwned`].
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

    /// Returns the verified total buffer length in bytes.
    #[must_use]
    pub const fn buffer_len(&self) -> usize {
        self.buffer_len
    }

    /// Returns the verified ranges in original branch order `0..m`.
    #[must_use]
    pub fn ranges(&self) -> &[BufferRange] {
        &self.ranges
    }

    /// Returns any deterministic cache-line false-sharing warnings detected during verification.
    #[must_use]
    pub fn false_sharing_warnings(&self) -> &[FalseSharingWarning] {
        &self.false_sharing_warnings
    }

    /// Safely splits `buf` into disjoint mutable sub-slices in original branch order `0..m`
    /// without any `unsafe` code.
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

        let mut indexed: Vec<(usize, BufferRange)> =
            self.ranges.iter().copied().enumerate().collect();
        indexed.sort_by_key(|&(idx, r)| (r.start, r.end, idx));

        let mut slots: Vec<Option<&'a mut [u8]>> = Vec::with_capacity(self.ranges.len());
        slots.resize_with(self.ranges.len(), || None);

        let mut cursor = 0usize;
        let mut rest = buf;

        for (branch_idx, range) in indexed {
            let skip = range.start - cursor;
            let (_gap, tail) = rest.split_at_mut(skip);
            let len = range.end - range.start;
            let (slice, next_rest) = tail.split_at_mut(len);
            slots[branch_idx] = Some(slice);
            cursor = range.end;
            rest = next_rest;
        }

        Ok(slots
            .into_iter()
            .map(|opt| opt.unwrap_or(&mut []))
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_submit_and_cqe_returns_linear_ownership() {
        let mut table = OrphanDmaTable::new();
        let mut lease = table.allocate_lease(128).expect("allocate lease");
        let lease_id = lease.id();
        assert_eq!(lease.state(), LeaseState::UserOwned);
        assert_eq!(table.lease_state(lease_id), Some(LeaseState::UserOwned));

        lease.write_at(0, b"gift-io").expect("user-owned write");
        assert_eq!(&lease.read_bytes().expect("user-owned read")[..7], b"gift-io");

        let sub = table.submit_lease(lease).expect("submit to kernel");
        assert_eq!(sub.lease_id, lease_id);
        assert_eq!(sub.sqe_id, 1);
        assert_eq!(table.in_flight_count(), 1);
        assert_eq!(table.orphan_count(), 0);
        assert_eq!(
            table.lease_state(lease_id),
            Some(LeaseState::SubmittedToKernel { sqe_id: 1 })
        );

        // Non-terminal CQE with IORING_CQE_F_MORE keeps kernel custody intact.
        let partial = table
            .complete_cqe_with_flags(sub.sqe_id, 32, IORING_CQE_F_MORE)
            .expect("partial CQE");
        assert_eq!(
            partial,
            CqeOutcome::PartialProgress {
                lease_id,
                sqe_id: 1,
                bytes_transferred: 32,
            }
        );
        assert_eq!(table.in_flight_count(), 1);

        // Terminal CQE restores linear ownership to user-space.
        let outcome = table.complete_cqe(sub.sqe_id, 64).expect("terminal CQE");
        let returned_lease = match outcome {
            CqeOutcome::ReturnedToUser {
                lease,
                sqe_id,
                bytes_transferred,
            } => {
                assert_eq!(sqe_id, 1);
                assert_eq!(bytes_transferred, 64);
                lease
            }
            other => panic!("expected ReturnedToUser, got {other:?}"),
        };

        assert_eq!(returned_lease.id(), lease_id);
        assert_eq!(returned_lease.state(), LeaseState::UserOwned);
        assert_eq!(returned_lease.last_transferred(), 64);
        assert_eq!(
            &returned_lease.read_bytes().expect("readable after CQE")[..7],
            b"gift-io"
        );
        assert_eq!(table.in_flight_count(), 0);
        assert_eq!(table.pool_len(), 0);

        // Duplicate CQE is rejected (zero double-free).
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

        // Task cancels before CQE arrives: buffer MUST NOT be freed or pooled yet.
        let cancel = table
            .cancel_in_flight(sub.sqe_id)
            .expect("cancel in-flight");
        assert_eq!(cancel.lease_id, lease_id);
        assert_eq!(cancel.target_sqe_id, sub.sqe_id);
        assert_eq!(cancel.opcode, IORING_OP_ASYNC_CANCEL);
        assert_ne!(cancel.cancel_sqe_id, sub.sqe_id);

        assert_eq!(table.in_flight_count(), 0);
        assert_eq!(table.orphan_count(), 1);
        assert_eq!(table.pool_len(), 0);
        assert_eq!(
            table.lease_state(lease_id),
            Some(LeaseState::OrphanedPendingCqe {
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
            })
        );

        // Verify IORING_OP_ASYNC_CANCEL was recorded in the SQE log.
        assert_eq!(
            table.sqe_log().last(),
            Some(&SqeRecord {
                sqe_id: cancel.cancel_sqe_id,
                op: SqeOp::AsyncCancel {
                    opcode: IORING_OP_ASYNC_CANCEL,
                    target_sqe_id: sub.sqe_id,
                    lease_id,
                },
            })
        );

        // Duplicate cancellation of the same SQE is rejected.
        assert_eq!(
            table.cancel_in_flight(sub.sqe_id),
            Err(DmaLeaseError::AlreadyOrphaned {
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
            })
        );

        // Terminal CQE finally arrives: orphan is safely reclaimed back to the pool.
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
        assert_eq!(table.orphan_count(), 0);
        assert_eq!(table.pool_len(), 1);
        assert_eq!(
            table.lease_state(lease_id),
            Some(LeaseState::ReturnedToPool)
        );

        // Buffer can now be safely re-acquired from the pool for future use.
        let reused = table.acquire_from_pool().expect("buffer in pool");
        assert_eq!(reused.id(), lease_id);
        assert_eq!(reused.state(), LeaseState::UserOwned);
        assert_eq!(table.pool_len(), 0);
    }

    #[test]
    fn uaf_and_double_free_rejected_while_in_flight_orphaned_or_pooled() {
        let mut table = OrphanDmaTable::new();
        let lease = table.allocate_lease(64).expect("allocate");
        let lease_id = lease.id();

        // Tier L-Strict submission is rejected without losing ownership.
        let strict_lease = table.allocate_lease(64).expect("allocate strict");
        let strict_id = strict_lease.id();
        assert_eq!(
            table.submit_lease_in_tier(strict_lease, DmaUnwindTier::Strict),
            Err(DmaLeaseError::DmaTierViolation {
                lease_id: strict_id,
                tier: DmaUnwindTier::Strict,
            })
        );

        // Submit live lease.
        let sub = table.submit_lease(lease).expect("submit");
        assert_eq!(
            table.check_user_read(lease_id),
            Err(DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id: sub.sqe_id,
                attempted_op: "read",
            })
        );
        assert_eq!(
            table.check_user_write(lease_id),
            Err(DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id: sub.sqe_id,
                attempted_op: "write",
            })
        );
        assert_eq!(
            table.check_user_free(lease_id),
            Err(DmaLeaseError::UseAfterSubmit {
                lease_id,
                sqe_id: sub.sqe_id,
                attempted_op: "free",
            })
        );

        // Cancel into orphan state: user read/write/free MUST STILL be rejected.
        let cancel = table.cancel_in_flight(sub.sqe_id).expect("cancel");
        assert_eq!(
            table.check_user_read(lease_id),
            Err(DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
                attempted_op: "read",
            })
        );
        assert_eq!(
            table.check_user_write(lease_id),
            Err(DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
                attempted_op: "write",
            })
        );
        assert_eq!(
            table.check_user_free(lease_id),
            Err(DmaLeaseError::OrphanedInFlight {
                lease_id,
                sqe_id: sub.sqe_id,
                cancel_sqe_id: cancel.cancel_sqe_id,
                attempted_op: "free",
            })
        );

        // After terminal CQE returns it to pool, user access / second free is rejected.
        table.complete_cqe(sub.sqe_id, 16).expect("reclaim orphan");
        assert_eq!(
            table.check_user_free(lease_id),
            Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op: "free",
            })
        );
        assert_eq!(
            table.check_user_read(lease_id),
            Err(DmaLeaseError::AlreadyReturnedToPool {
                lease_id,
                attempted_op: "read",
            })
        );
    }

    #[test]
    fn disjoint_partition_accepts_non_overlapping_and_splits_mutably() {
        // Unsorted branches with a gap and cache-line-aligned boundaries (64B).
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
            slices[0].fill(0xAA); // [128, 192)
            slices[1].fill(0xBB); // [0, 64)
            slices[2].fill(0xCC); // [64, 128)
        }
        assert!(buf[0..64].iter().all(|&b| b == 0xBB));
        assert!(buf[64..128].iter().all(|&b| b == 0xCC));
        assert!(buf[128..192].iter().all(|&b| b == 0xAA));
        assert!(buf[192..256].iter().all(|&b| b == 0x00));

        // Disjoint ranges sharing the same 64B cache line produce a false-sharing warning.
        let shared_line = [BufferRange::new(0, 16), BufferRange::new(16, 32)];
        let warn_part = DisjointPartition::verify(64, &shared_line).expect("disjoint");
        assert_eq!(
            warn_part.false_sharing_warnings(),
            &[FalseSharingWarning {
                left_branch: 0,
                right_branch: 1,
                cache_line: 0,
            }]
        );
    }

    #[test]
    fn disjoint_partition_rejects_overlaps_bounds_and_inversions() {
        // Overlapping sub-ranges [0, 50) and [40, 80) must be rejected.
        let overlap = [BufferRange::new(0, 50), BufferRange::new(40, 80)];
        assert_eq!(
            DisjointPartition::verify(100, &overlap),
            Err(DisjointPartitionError::OverlappingRanges {
                left_branch: 0,
                left: BufferRange::new(0, 50),
                right_branch: 1,
                right: BufferRange::new(40, 80),
            })
        );

        // Nested sub-ranges [10, 90) and [20, 30) must be rejected.
        let nested = [BufferRange::new(10, 90), BufferRange::new(20, 30)];
        assert_eq!(
            DisjointPartition::verify(100, &nested),
            Err(DisjointPartitionError::OverlappingRanges {
                left_branch: 0,
                left: BufferRange::new(10, 90),
                right_branch: 1,
                right: BufferRange::new(20, 30),
            })
        );

        // Out-of-bounds range must be rejected.
        assert_eq!(
            DisjointPartition::verify(64, &[BufferRange::new(32, 65)]),
            Err(DisjointPartitionError::OutOfBounds {
                branch_index: 0,
                range: BufferRange::new(32, 65),
                buffer_len: 64,
            })
        );

        // Inverted range [20, 10) must be rejected.
        assert_eq!(
            DisjointPartition::verify(64, &[BufferRange::new(20, 10)]),
            Err(DisjointPartitionError::InvertedRange {
                branch_index: 0,
                start: 20,
                end: 10,
            })
        );
    }
}
