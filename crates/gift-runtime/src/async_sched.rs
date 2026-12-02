// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Deterministic structured-concurrency cooperative async scheduler (`StructuredScheduler`).
//!
//! Aligns with Gift's 4-way `Outcome4` lattice (`Ok`, `Fail`, `Cancel`, `Halt`) and
//! `dst_runtime`'s virtual-time (`virtual_now_ns: u64`) and deterministic FNV-1a trace digest
//! conventions. Uses `BTreeMap`/`BTreeSet` exclusively so scheduling and replay are 100%
//! deterministic with zero hash-randomization nondeterminism.

use std::collections::{BTreeMap, BTreeSet};

/// Unique identifier for a scheduled cooperative task.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TaskId(pub u64);

/// Unique identifier for a structured-concurrency nursery scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NurseryId(pub u64);

/// Structured reason why a task or nursery was cancelled.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelReason {
    /// Explicitly cancelled by the caller.
    Manual,
    /// Cascaded from an enclosing nursery cancellation or scope close.
    NurseryCancelled(NurseryId),
    /// A sibling task returned `TaskOutcome::Fail` under `NurseryPolicy::FailFast`.
    SiblingFailed { nursery: NurseryId, source: TaskId },
    /// A sibling task returned `TaskOutcome::Halt`.
    SiblingHalted { nursery: NurseryId, source: TaskId },
    /// Logical deadline reached (`virtual_now_ns >= deadline_ns`).
    DeadlineExceeded { deadline_ns: u64, now_ns: u64 },
    /// Per-task cooperative fuel budget exhausted.
    FuelExhausted { budget: u64 },
}

/// 4-way task outcome matching Gift's `Outcome4` severity lattice (`Ok < Fail < Cancel < Halt`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TaskOutcome {
    /// Normal completion with an integer result payload.
    Ok(i64),
    /// Typed recoverable failure with an error code.
    Fail(i64),
    /// Structured cancellation with its causal reason.
    Cancel(CancelReason),
    /// Fatal halt / invariant violation.
    Halt(String),
}

impl TaskOutcome {
    /// Canonical `Outcome4` lattice severity rank (`0=Ok, 1=Fail, 2=Cancel, 3=Halt`).
    pub const fn severity(&self) -> u8 {
        match self {
            Self::Ok(_) => 0,
            Self::Fail(_) => 1,
            Self::Cancel(_) => 2,
            Self::Halt(_) => 3,
        }
    }

    /// Join two outcomes in the `Outcome4` lattice, preserving the higher-severity outcome
    /// (and keeping `self` on ties for deterministic first-event attribution).
    pub fn join(self, other: Self) -> Self {
        if other.severity() > self.severity() {
            other
        } else {
            self
        }
    }

    /// Returns `true` if the outcome is [`TaskOutcome::Ok`].
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    /// Returns `true` if the outcome is [`TaskOutcome::Fail`].
    pub const fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }

    /// Returns `true` if the outcome is [`TaskOutcome::Cancel`].
    pub const fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }

    /// Returns `true` if the outcome is [`TaskOutcome::Halt`].
    pub const fn is_halt(&self) -> bool {
        matches!(self, Self::Halt(_))
    }
}

/// Result returned by a single cooperative poll step of a task.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StepResult {
    /// Task voluntarily yielded after consuming `fuel_used` units and `elapsed_ns` virtual time.
    Yield { fuel_used: u64, elapsed_ns: u64 },
    /// Task finished with a 4-way `TaskOutcome`.
    Complete {
        outcome: TaskOutcome,
        fuel_used: u64,
        elapsed_ns: u64,
    },
    /// Task hit its fuel budget during the step and must be preempted.
    FuelExhausted { fuel_used: u64, elapsed_ns: u64 },
}

/// Cancellation policy for a [`NurseryScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NurseryPolicy {
    /// Any sibling `Fail` or `Halt` immediately cascades cancellation to all active children.
    FailFast,
    /// Sibling `Fail` is collected without cancelling siblings; `Halt` still cascades cancellation.
    CollectAll,
}

/// Lifecycle state of a [`NurseryScope`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NurseryState {
    /// Accepting new child tasks and child nurseries.
    Open,
    /// Cancellation has been initiated; draining active descendants to zero.
    Cancelling,
    /// All descendants have reached terminal state; no further spawns permitted.
    Closed,
}

/// Ready-queue polling discipline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SchedulingMode {
    /// Pure deterministic FIFO order.
    Fifo,
    /// Deterministic highest-priority first (`u8`, higher wins), FIFO tie-breaking.
    PriorityFifo,
}

/// Configuration for [`StructuredScheduler`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchedulerConfig {
    /// Maximum number of concurrently active (non-completed) tasks permitted.
    pub max_tasks: usize,
    /// Default per-task cooperative fuel budget when `TaskSpec::fuel_budget` is `None`.
    pub default_fuel_budget: u64,
    /// Deterministic ready-queue polling discipline.
    pub scheduling_mode: SchedulingMode,
}

impl Default for SchedulerConfig {
    fn default() -> Self {
        Self {
            max_tasks: 64,
            default_fuel_budget: 1_000,
            scheduling_mode: SchedulingMode::PriorityFifo,
        }
    }
}

/// Specification for spawning a task into a [`NurseryScope`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskSpec {
    pub name: String,
    pub priority: u8,
    pub fuel_budget: Option<u64>,
    pub deadline_ns: Option<u64>,
}

impl TaskSpec {
    /// Creates a new [`TaskSpec`] with default priority (`0`), fuel budget, and no deadline.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            priority: 0,
            fuel_budget: None,
            deadline_ns: None,
        }
    }

    /// Sets the deterministic polling priority (`0..=255`, higher values are polled first).
    pub const fn with_priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }

    /// Overrides the scheduler's default cooperative fuel budget for this task.
    pub const fn with_fuel(mut self, fuel_budget: u64) -> Self {
        self.fuel_budget = Some(fuel_budget);
        self
    }

    /// Sets an explicit virtual-time deadline in nanoseconds (`virtual_now_ns >= deadline_ns`).
    pub const fn with_deadline(mut self, deadline_ns: u64) -> Self {
        self.deadline_ns = Some(deadline_ns);
        self
    }
}

/// Read-only execution context passed to a task's cooperative step function.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TaskContext {
    pub task_id: TaskId,
    pub nursery_id: NurseryId,
    pub step_index: u64,
    pub virtual_now_ns: u64,
    pub fuel_remaining: u64,
    pub fuel_budget: u64,
    pub deadline_ns: Option<u64>,
    pub cancel_requested: bool,
}

/// Errors returned by [`StructuredScheduler`] operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedError {
    /// Bounded queue capacity reached; spawn rejected with backpressure.
    QueueFull {
        max_tasks: usize,
        active_tasks: usize,
    },
    /// Referenced nursery does not exist.
    UnknownNursery(NurseryId),
    /// Referenced nursery is already closed.
    NurseryClosed(NurseryId),
    /// Referenced nursery is cancelling and cannot accept new children.
    NurseryCancelled(NurseryId),
    /// Referenced task does not exist.
    UnknownTask(TaskId),
}

/// Structured-concurrency nursery scope tracking its parent-child tree and aggregate outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NurseryScope {
    pub id: NurseryId,
    pub parent: Option<NurseryId>,
    pub name: String,
    pub policy: NurseryPolicy,
    pub deadline_ns: Option<u64>,
    pub state: NurseryState,
    pub child_nurseries: BTreeSet<NurseryId>,
    pub child_tasks: BTreeSet<TaskId>,
    pub active_tasks: usize,
    pub cancel_reason: Option<CancelReason>,
    pub outcome: Option<TaskOutcome>,
}

/// Detailed event payload recorded in the scheduler's deterministic execution trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SchedEventKind {
    NurseryOpened {
        nursery_id: NurseryId,
        parent: Option<NurseryId>,
        policy: NurseryPolicy,
    },
    NurseryCancelled {
        nursery_id: NurseryId,
        reason: CancelReason,
    },
    NurseryClosed {
        nursery_id: NurseryId,
        outcome: TaskOutcome,
    },
    TaskSpawned {
        task_id: TaskId,
        nursery_id: NurseryId,
        priority: u8,
        fuel_budget: u64,
        deadline_ns: Option<u64>,
    },
    SpawnRejected {
        nursery_id: NurseryId,
        active_tasks: usize,
        max_tasks: usize,
    },
    TaskPolled {
        task_id: TaskId,
        nursery_id: NurseryId,
        step_index: u64,
    },
    TaskYielded {
        task_id: TaskId,
        fuel_used: u64,
        fuel_remaining: u64,
        elapsed_ns: u64,
    },
    FuelPreempted {
        task_id: TaskId,
        fuel_used: u64,
        fuel_budget: u64,
    },
    DeadlineExpired {
        task_id: TaskId,
        deadline_ns: u64,
        now_ns: u64,
    },
    TaskCancelled {
        task_id: TaskId,
        reason: CancelReason,
    },
    TaskCompleted {
        task_id: TaskId,
        nursery_id: NurseryId,
        outcome: TaskOutcome,
    },
}

/// Single deterministic execution trace entry with FNV-1a running `state_digest`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchedEvent {
    pub seq: u64,
    pub virtual_time_ns: u64,
    pub kind: SchedEventKind,
    pub state_digest: u64,
}

type StepFn = Box<dyn FnMut(&TaskContext) -> StepResult>;

struct TaskEntry {
    nursery_id: NurseryId,
    name: String,
    priority: u8,
    fuel_budget: u64,
    fuel_remaining: u64,
    deadline_ns: Option<u64>,
    step_index: u64,
    pending_cancel: Option<CancelReason>,
    outcome: Option<TaskOutcome>,
    step_fn: Option<StepFn>,
}

const FNV_OFFSET_BASIS: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME: u64 = 0x1000_0000_01B3;

fn fold_u64s(acc: u64, vals: &[u64]) -> u64 {
    vals.iter()
        .fold(acc, |a, &v| (a ^ v).wrapping_mul(FNV_PRIME))
}

fn fold_bytes(acc: u64, bytes: &[u8]) -> u64 {
    bytes
        .iter()
        .fold(acc, |a, &b| (a ^ u64::from(b)).wrapping_mul(FNV_PRIME))
}

fn fold_cancel_reason(acc: u64, reason: &CancelReason) -> u64 {
    match reason {
        CancelReason::Manual => fold_u64s(acc, &[1]),
        CancelReason::NurseryCancelled(nid) => fold_u64s(acc, &[2, nid.0]),
        CancelReason::SiblingFailed { nursery, source } => {
            fold_u64s(acc, &[3, nursery.0, source.0])
        }
        CancelReason::SiblingHalted { nursery, source } => {
            fold_u64s(acc, &[4, nursery.0, source.0])
        }
        CancelReason::DeadlineExceeded {
            deadline_ns,
            now_ns,
        } => fold_u64s(acc, &[5, *deadline_ns, *now_ns]),
        CancelReason::FuelExhausted { budget } => fold_u64s(acc, &[6, *budget]),
    }
}

fn fold_outcome(acc: u64, outcome: &TaskOutcome) -> u64 {
    let acc = fold_u64s(acc, &[u64::from(outcome.severity())]);
    match outcome {
        TaskOutcome::Ok(v) | TaskOutcome::Fail(v) => fold_u64s(acc, &[*v as u64]),
        TaskOutcome::Cancel(r) => fold_cancel_reason(acc, r),
        TaskOutcome::Halt(msg) => fold_bytes(acc, msg.as_bytes()),
    }
}

fn fold_event_kind(acc: u64, kind: &SchedEventKind) -> u64 {
    match kind {
        SchedEventKind::NurseryOpened {
            nursery_id,
            parent,
            policy,
        } => {
            let pol = match policy {
                NurseryPolicy::FailFast => 1,
                NurseryPolicy::CollectAll => 2,
            };
            fold_u64s(
                acc,
                &[10, nursery_id.0, parent.map_or(u64::MAX, |n| n.0), pol],
            )
        }
        SchedEventKind::NurseryCancelled { nursery_id, reason } => {
            fold_cancel_reason(fold_u64s(acc, &[11, nursery_id.0]), reason)
        }
        SchedEventKind::NurseryClosed {
            nursery_id,
            outcome,
        } => fold_outcome(fold_u64s(acc, &[12, nursery_id.0]), outcome),
        SchedEventKind::TaskSpawned {
            task_id,
            nursery_id,
            priority,
            fuel_budget,
            deadline_ns,
        } => fold_u64s(
            acc,
            &[
                13,
                task_id.0,
                nursery_id.0,
                u64::from(*priority),
                *fuel_budget,
                deadline_ns.unwrap_or(u64::MAX),
            ],
        ),
        SchedEventKind::SpawnRejected {
            nursery_id,
            active_tasks,
            max_tasks,
        } => fold_u64s(
            acc,
            &[14, nursery_id.0, *active_tasks as u64, *max_tasks as u64],
        ),
        SchedEventKind::TaskPolled {
            task_id,
            nursery_id,
            step_index,
        } => fold_u64s(acc, &[15, task_id.0, nursery_id.0, *step_index]),
        SchedEventKind::TaskYielded {
            task_id,
            fuel_used,
            fuel_remaining,
            elapsed_ns,
        } => fold_u64s(
            acc,
            &[16, task_id.0, *fuel_used, *fuel_remaining, *elapsed_ns],
        ),
        SchedEventKind::FuelPreempted {
            task_id,
            fuel_used,
            fuel_budget,
        } => fold_u64s(acc, &[17, task_id.0, *fuel_used, *fuel_budget]),
        SchedEventKind::DeadlineExpired {
            task_id,
            deadline_ns,
            now_ns,
        } => fold_u64s(acc, &[18, task_id.0, *deadline_ns, *now_ns]),
        SchedEventKind::TaskCancelled { task_id, reason } => {
            fold_cancel_reason(fold_u64s(acc, &[19, task_id.0]), reason)
        }
        SchedEventKind::TaskCompleted {
            task_id,
            nursery_id,
            outcome,
        } => fold_outcome(fold_u64s(acc, &[20, task_id.0, nursery_id.0]), outcome),
    }
}

fn min_deadline(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

fn join_opt(prev: Option<TaskOutcome>, next: TaskOutcome) -> TaskOutcome {
    match prev {
        Some(p) => p.join(next),
        None => next,
    }
}

/// Deterministic structured-concurrency cooperative async scheduler.
pub struct StructuredScheduler {
    config: SchedulerConfig,
    virtual_now_ns: u64,
    next_nursery_id: u64,
    next_task_id: u64,
    next_enqueue_seq: u64,
    next_event_seq: u64,
    active_tasks: usize,
    nurseries: BTreeMap<NurseryId, NurseryScope>,
    tasks: BTreeMap<TaskId, TaskEntry>,
    /// Key is `(inverted_priority, enqueue_seq)` for deterministic priority + FIFO ordering.
    ready_queue: BTreeMap<(u8, u64), TaskId>,
    trace: Vec<SchedEvent>,
    state_acc: u64,
}

impl StructuredScheduler {
    /// Create a new deterministic scheduler with the given configuration.
    pub fn new(config: SchedulerConfig) -> Self {
        Self {
            config,
            virtual_now_ns: 0,
            next_nursery_id: 1,
            next_task_id: 1,
            next_enqueue_seq: 0,
            next_event_seq: 0,
            active_tasks: 0,
            nurseries: BTreeMap::new(),
            tasks: BTreeMap::new(),
            ready_queue: BTreeMap::new(),
            trace: Vec::new(),
            state_acc: FNV_OFFSET_BASIS,
        }
    }

    /// Returns the current deterministic virtual clock timestamp in nanoseconds.
    pub const fn virtual_now_ns(&self) -> u64 {
        self.virtual_now_ns
    }

    /// Advances the deterministic virtual clock by `delta_ns` (saturating on overflow).
    pub fn advance_time(&mut self, delta_ns: u64) {
        self.virtual_now_ns = self.virtual_now_ns.saturating_add(delta_ns);
    }

    /// Returns the number of currently active (non-completed) tasks across all nurseries.
    pub const fn active_task_count(&self) -> usize {
        self.active_tasks
    }

    /// Returns the number of tasks currently queued for polling.
    pub fn ready_queue_len(&self) -> usize {
        self.ready_queue.len()
    }

    /// Returns the [`NurseryScope`] metadata for `id`, or `None` if unknown.
    pub fn nursery(&self, id: NurseryId) -> Option<&NurseryScope> {
        self.nurseries.get(&id)
    }

    /// Returns the terminal [`TaskOutcome`] for `id`, or `None` if unknown or still active.
    pub fn task_outcome(&self, id: TaskId) -> Option<&TaskOutcome> {
        self.tasks.get(&id).and_then(|t| t.outcome.as_ref())
    }

    /// Returns the registered name of task `id`, or `None` if unknown.
    pub fn task_name(&self, id: TaskId) -> Option<&str> {
        self.tasks.get(&id).map(|t| t.name.as_str())
    }

    /// Returns the ordered deterministic execution trace recorded by this scheduler.
    pub fn trace(&self) -> &[SchedEvent] {
        &self.trace
    }

    /// Returns the running FNV-1a digest over the deterministic execution trace.
    pub const fn trace_digest(&self) -> u64 {
        self.state_acc
    }

    /// Verifies that a recorded execution trace matches this scheduler's trace bit-for-bit.
    ///
    /// # Errors
    ///
    /// Returns `Err("structured scheduler trace replay divergence detected")` if `recorded`
    /// differs from [`Self::trace`].
    pub fn verify_trace_parity(&self, recorded: &[SchedEvent]) -> Result<(), &'static str> {
        if self.trace == recorded {
            Ok(())
        } else {
            Err("structured scheduler trace replay divergence detected")
        }
    }

    fn open_nursery_deadline(&self, id: NurseryId) -> Result<Option<u64>, SchedError> {
        let n = self
            .nurseries
            .get(&id)
            .ok_or(SchedError::UnknownNursery(id))?;
        match n.state {
            NurseryState::Open => Ok(n.deadline_ns),
            NurseryState::Closed => Err(SchedError::NurseryClosed(id)),
            NurseryState::Cancelling => Err(SchedError::NurseryCancelled(id)),
        }
    }

    /// Opens a new [`NurseryScope`], optionally nested inside `parent`.
    ///
    /// Inherits the tighter of `parent.deadline_ns` and `deadline_ns`.
    ///
    /// # Errors
    ///
    /// Returns [`SchedError::UnknownNursery`], [`SchedError::NurseryClosed`], or
    /// [`SchedError::NurseryCancelled`] if `parent` does not exist or is not open.
    pub fn open_nursery(
        &mut self,
        parent: Option<NurseryId>,
        name: impl Into<String>,
        policy: NurseryPolicy,
        deadline_ns: Option<u64>,
    ) -> Result<NurseryId, SchedError> {
        let effective_deadline = match parent {
            Some(pid) => min_deadline(self.open_nursery_deadline(pid)?, deadline_ns),
            None => deadline_ns,
        };

        let id = NurseryId(self.next_nursery_id);
        self.next_nursery_id += 1;

        self.nurseries.insert(
            id,
            NurseryScope {
                id,
                parent,
                name: name.into(),
                policy,
                deadline_ns: effective_deadline,
                state: NurseryState::Open,
                child_nurseries: BTreeSet::new(),
                child_tasks: BTreeSet::new(),
                active_tasks: 0,
                cancel_reason: None,
                outcome: None,
            },
        );

        if let Some(pid) = parent
            && let Some(p) = self.nurseries.get_mut(&pid)
        {
            p.child_nurseries.insert(id);
        }

        self.record_event(SchedEventKind::NurseryOpened {
            nursery_id: id,
            parent,
            policy,
        });
        Ok(id)
    }

    /// Spawns a cooperative task inside `nursery_id`.
    ///
    /// Enforces bounded queue capacity (`max_tasks`) and rejects spawns into closed or
    /// cancelling scopes.
    ///
    /// # Errors
    ///
    /// Returns:
    /// - [`SchedError::UnknownNursery`], [`SchedError::NurseryClosed`], or
    ///   [`SchedError::NurseryCancelled`] if `nursery_id` does not exist or is not open;
    /// - [`SchedError::QueueFull`] if `active_tasks >= config.max_tasks`.
    pub fn spawn_task<F>(
        &mut self,
        nursery_id: NurseryId,
        spec: TaskSpec,
        step_fn: F,
    ) -> Result<TaskId, SchedError>
    where
        F: FnMut(&TaskContext) -> StepResult + 'static,
    {
        let nursery_deadline = self.open_nursery_deadline(nursery_id)?;

        if self.active_tasks >= self.config.max_tasks {
            let (active_tasks, max_tasks) = (self.active_tasks, self.config.max_tasks);
            self.record_event(SchedEventKind::SpawnRejected {
                nursery_id,
                active_tasks,
                max_tasks,
            });
            return Err(SchedError::QueueFull {
                max_tasks,
                active_tasks,
            });
        }

        let task_id = TaskId(self.next_task_id);
        self.next_task_id += 1;

        let fuel_budget = spec.fuel_budget.unwrap_or(self.config.default_fuel_budget);
        let deadline_ns = min_deadline(nursery_deadline, spec.deadline_ns);

        self.tasks.insert(
            task_id,
            TaskEntry {
                nursery_id,
                name: spec.name,
                priority: spec.priority,
                fuel_budget,
                fuel_remaining: fuel_budget,
                deadline_ns,
                step_index: 0,
                pending_cancel: None,
                outcome: None,
                step_fn: Some(Box::new(step_fn)),
            },
        );

        if let Some(nursery) = self.nurseries.get_mut(&nursery_id) {
            nursery.child_tasks.insert(task_id);
            nursery.active_tasks += 1;
        }
        self.active_tasks += 1;
        self.enqueue_ready(task_id, spec.priority);

        self.record_event(SchedEventKind::TaskSpawned {
            task_id,
            nursery_id,
            priority: spec.priority,
            fuel_budget,
            deadline_ns,
        });

        Ok(task_id)
    }

    /// Deterministically cascades cancellation to `nursery_id` and all active descendant
    /// nurseries and tasks, returning the number of active tasks marked for cancellation.
    ///
    /// # Errors
    ///
    /// Returns [`SchedError::UnknownNursery`] if `nursery_id` does not exist.
    pub fn cancel_nursery(
        &mut self,
        nursery_id: NurseryId,
        reason: CancelReason,
    ) -> Result<usize, SchedError> {
        if !self.nurseries.contains_key(&nursery_id) {
            return Err(SchedError::UnknownNursery(nursery_id));
        }
        Ok(self.cascade_cancel_nursery(nursery_id, reason, None))
    }

    fn preempt_fuel(
        &mut self,
        task_id: TaskId,
        nursery_id: NurseryId,
        fuel_used: u64,
        fuel_budget: u64,
    ) {
        self.record_event(SchedEventKind::FuelPreempted {
            task_id,
            fuel_used,
            fuel_budget,
        });
        self.finish_task(
            task_id,
            nursery_id,
            TaskOutcome::Cancel(CancelReason::FuelExhausted {
                budget: fuel_budget,
            }),
        );
    }

    fn expire_if_past_deadline(
        &mut self,
        task_id: TaskId,
        nursery_id: NurseryId,
        deadline_ns: Option<u64>,
    ) -> bool {
        let Some(dl) = deadline_ns else {
            return false;
        };
        if self.virtual_now_ns < dl {
            return false;
        }
        let now_ns = self.virtual_now_ns;
        self.record_event(SchedEventKind::DeadlineExpired {
            task_id,
            deadline_ns: dl,
            now_ns,
        });
        self.finish_task(
            task_id,
            nursery_id,
            TaskOutcome::Cancel(CancelReason::DeadlineExceeded {
                deadline_ns: dl,
                now_ns,
            }),
        );
        true
    }

    /// Poll a single ready task in deterministic FIFO/priority order.
    pub fn step(&mut self) -> Option<TaskId> {
        let (_, task_id) = self.ready_queue.pop_first()?;

        let (
            nursery_id,
            priority,
            fuel_budget,
            fuel_remaining,
            deadline_ns,
            step_index,
            pending_cancel,
        ) = {
            let t = self.tasks.get(&task_id)?;
            if t.outcome.is_some() {
                return Some(task_id);
            }
            (
                t.nursery_id,
                t.priority,
                t.fuel_budget,
                t.fuel_remaining,
                t.deadline_ns,
                t.step_index,
                t.pending_cancel.clone(),
            )
        };

        // 1. Honor pending structured cancellation before running task logic.
        if let Some(reason) = pending_cancel {
            self.record_event(SchedEventKind::TaskCancelled {
                task_id,
                reason: reason.clone(),
            });
            self.finish_task(task_id, nursery_id, TaskOutcome::Cancel(reason));
            return Some(task_id);
        }

        // 2. Check logical deadline expiration before polling (`virtual_now_ns >= deadline_ns`).
        if self.expire_if_past_deadline(task_id, nursery_id, deadline_ns) {
            return Some(task_id);
        }

        // 3. Check remaining fuel before polling.
        if fuel_remaining == 0 {
            self.preempt_fuel(task_id, nursery_id, 0, fuel_budget);
            return Some(task_id);
        }

        self.record_event(SchedEventKind::TaskPolled {
            task_id,
            nursery_id,
            step_index,
        });

        let ctx = TaskContext {
            task_id,
            nursery_id,
            step_index,
            virtual_now_ns: self.virtual_now_ns,
            fuel_remaining,
            fuel_budget,
            deadline_ns,
            cancel_requested: false,
        };

        let mut step_fn = self.tasks.get_mut(&task_id)?.step_fn.take()?;
        let step_result = step_fn(&ctx);

        match step_result {
            StepResult::Yield {
                fuel_used,
                elapsed_ns,
            } => {
                self.advance_time(elapsed_ns);
                if fuel_used >= fuel_remaining {
                    self.preempt_fuel(task_id, nursery_id, fuel_used, fuel_budget);
                } else {
                    let fuel_remaining = fuel_remaining - fuel_used;
                    if let Some(t) = self.tasks.get_mut(&task_id) {
                        t.fuel_remaining = fuel_remaining;
                        t.step_index += 1;
                        t.step_fn = Some(step_fn);
                    }
                    self.record_event(SchedEventKind::TaskYielded {
                        task_id,
                        fuel_used,
                        fuel_remaining,
                        elapsed_ns,
                    });
                    if !self.expire_if_past_deadline(task_id, nursery_id, deadline_ns) {
                        self.enqueue_ready(task_id, priority);
                    }
                }
            }
            StepResult::FuelExhausted {
                fuel_used,
                elapsed_ns,
            } => {
                self.advance_time(elapsed_ns);
                self.preempt_fuel(task_id, nursery_id, fuel_used, fuel_budget);
            }
            StepResult::Complete {
                outcome,
                fuel_used,
                elapsed_ns,
            } => {
                self.advance_time(elapsed_ns);
                if fuel_used > fuel_remaining {
                    self.preempt_fuel(task_id, nursery_id, fuel_used, fuel_budget);
                } else if !self.expire_if_past_deadline(task_id, nursery_id, deadline_ns) {
                    if let Some(t) = self.tasks.get_mut(&task_id) {
                        t.fuel_remaining = fuel_remaining - fuel_used;
                        t.step_index += 1;
                    }
                    self.finish_task(task_id, nursery_id, outcome);
                }
            }
        }

        Some(task_id)
    }

    /// Run all ready tasks until the ready queue is completely drained.
    pub fn run_to_completion(&mut self) -> usize {
        let mut steps = 0;
        while self.step().is_some() {
            steps += 1;
        }
        steps
    }

    /// Returns `true` if `nursery_id` or any descendant nursery still has active tasks.
    pub fn has_active_descendants(&self, nursery_id: NurseryId) -> bool {
        self.nurseries.get(&nursery_id).is_some_and(|scope| {
            scope.active_tasks > 0
                || scope
                    .child_nurseries
                    .iter()
                    .any(|&c| self.has_active_descendants(c))
        })
    }

    fn drain_and_seal(
        &mut self,
        nursery_id: NurseryId,
        cancel_first: bool,
    ) -> Result<TaskOutcome, SchedError> {
        if !self.nurseries.contains_key(&nursery_id) {
            return Err(SchedError::UnknownNursery(nursery_id));
        }
        if cancel_first && self.has_active_descendants(nursery_id) {
            self.cascade_cancel_nursery(
                nursery_id,
                CancelReason::NurseryCancelled(nursery_id),
                None,
            );
        }
        while self.has_active_descendants(nursery_id) && self.step().is_some() {}
        self.seal_nursery_tree(nursery_id)
    }

    /// Runs until `nursery_id` and all its descendant scopes have zero active tasks,
    /// then closes `nursery_id` and its descendants (guaranteeing zero orphan tasks)
    /// and returns its lattice-joined [`TaskOutcome`].
    ///
    /// # Errors
    ///
    /// Returns [`SchedError::UnknownNursery`] if `nursery_id` does not exist.
    pub fn join_nursery(&mut self, nursery_id: NurseryId) -> Result<TaskOutcome, SchedError> {
        self.drain_and_seal(nursery_id, false)
    }

    /// Closes `nursery_id` as a structured scope exit: if any descendants are still active,
    /// deterministically cascades cancellation and drains them to terminal state before
    /// closing the nursery tree so zero orphan tasks can escape scope exit.
    ///
    /// # Errors
    ///
    /// Returns [`SchedError::UnknownNursery`] if `nursery_id` does not exist.
    pub fn close_nursery(&mut self, nursery_id: NurseryId) -> Result<TaskOutcome, SchedError> {
        self.drain_and_seal(nursery_id, true)
    }

    fn enqueue_ready(&mut self, task_id: TaskId, priority: u8) {
        let prio_key = match self.config.scheduling_mode {
            SchedulingMode::Fifo => 0,
            SchedulingMode::PriorityFifo => u8::MAX - priority,
        };
        let seq = self.next_enqueue_seq;
        self.next_enqueue_seq += 1;
        self.ready_queue.insert((prio_key, seq), task_id);
    }

    fn finish_task(&mut self, task_id: TaskId, nursery_id: NurseryId, outcome: TaskOutcome) {
        if let Some(t) = self.tasks.get_mut(&task_id) {
            t.outcome = Some(outcome.clone());
            t.step_fn = None;
        }
        self.active_tasks = self.active_tasks.saturating_sub(1);

        if let Some(nursery) = self.nurseries.get_mut(&nursery_id) {
            nursery.active_tasks = nursery.active_tasks.saturating_sub(1);
            nursery.outcome = Some(join_opt(nursery.outcome.take(), outcome.clone()));
        }

        self.record_event(SchedEventKind::TaskCompleted {
            task_id,
            nursery_id,
            outcome: outcome.clone(),
        });

        match &outcome {
            TaskOutcome::Halt(_) => self.propagate_failure_up(
                nursery_id,
                CancelReason::SiblingHalted {
                    nursery: nursery_id,
                    source: task_id,
                },
                task_id,
                true,
            ),
            TaskOutcome::Fail(_)
                if self
                    .nurseries
                    .get(&nursery_id)
                    .is_some_and(|n| n.policy == NurseryPolicy::FailFast) =>
            {
                self.propagate_failure_up(
                    nursery_id,
                    CancelReason::SiblingFailed {
                        nursery: nursery_id,
                        source: task_id,
                    },
                    task_id,
                    false,
                );
            }
            TaskOutcome::Ok(_) | TaskOutcome::Fail(_) | TaskOutcome::Cancel(_) => {}
        }
    }

    fn propagate_failure_up(
        &mut self,
        start_nursery: NurseryId,
        reason: CancelReason,
        source_task: TaskId,
        is_halt: bool,
    ) {
        let mut current = Some(start_nursery);
        while let Some(nid) = current {
            let Some(n) = self.nurseries.get(&nid) else {
                break;
            };
            let (parent, should_cascade) =
                (n.parent, is_halt || n.policy == NurseryPolicy::FailFast);
            if !should_cascade {
                break;
            }
            self.cascade_cancel_nursery(nid, reason.clone(), Some(source_task));
            current = parent;
        }
    }

    fn cascade_cancel_nursery(
        &mut self,
        nursery_id: NurseryId,
        reason: CancelReason,
        exclude_task: Option<TaskId>,
    ) -> usize {
        let (child_tasks, child_nurseries, was_open) = {
            let Some(nursery) = self.nurseries.get_mut(&nursery_id) else {
                return 0;
            };
            let was_open = nursery.state == NurseryState::Open;
            if was_open {
                nursery.state = NurseryState::Cancelling;
                nursery.cancel_reason = Some(reason.clone());
            }
            (
                nursery.child_tasks.clone(),
                nursery.child_nurseries.clone(),
                was_open,
            )
        };

        if was_open {
            self.record_event(SchedEventKind::NurseryCancelled {
                nursery_id,
                reason: reason.clone(),
            });
        }

        let mut cancelled_count = 0;
        for tid in child_tasks {
            if Some(tid) != exclude_task
                && let Some(t) = self.tasks.get_mut(&tid)
                && t.outcome.is_none()
                && t.pending_cancel.is_none()
            {
                t.pending_cancel = Some(reason.clone());
                cancelled_count += 1;
            }
        }

        for child_nid in child_nurseries {
            cancelled_count += self.cascade_cancel_nursery(child_nid, reason.clone(), exclude_task);
        }

        cancelled_count
    }

    fn seal_nursery_tree(&mut self, nursery_id: NurseryId) -> Result<TaskOutcome, SchedError> {
        let (child_nurseries, mut joined) = {
            let n = self
                .nurseries
                .get(&nursery_id)
                .ok_or(SchedError::UnknownNursery(nursery_id))?;
            (
                n.child_nurseries.iter().copied().collect::<Vec<_>>(),
                n.outcome.clone(),
            )
        };

        for child_nid in child_nurseries {
            let child_outcome = self.seal_nursery_tree(child_nid)?;
            joined = Some(join_opt(joined, child_outcome));
        }

        let final_outcome = joined.unwrap_or(TaskOutcome::Ok(0));
        let should_emit = self.nurseries.get_mut(&nursery_id).is_some_and(|nursery| {
            debug_assert_eq!(
                nursery.active_tasks, 0,
                "structured-concurrency invariant violated: orphan active tasks on nursery close"
            );
            let was_open = nursery.state != NurseryState::Closed;
            nursery.state = NurseryState::Closed;
            nursery.outcome = Some(final_outcome.clone());
            was_open
        });

        if should_emit {
            self.record_event(SchedEventKind::NurseryClosed {
                nursery_id,
                outcome: final_outcome.clone(),
            });
        }

        Ok(final_outcome)
    }

    fn record_event(&mut self, kind: SchedEventKind) {
        let seq = self.next_event_seq;
        self.next_event_seq += 1;
        let acc = fold_event_kind(
            fold_u64s(self.state_acc, &[seq, self.virtual_now_ns]),
            &kind,
        );
        self.state_acc = acc;
        self.trace.push(SchedEvent {
            seq,
            virtual_time_ns: self.virtual_now_ns,
            kind,
            state_digest: acc,
        });
    }
}

#[cfg(test)]
#[path = "async_sched_p1_tests.rs"]
mod tests_p1;
#[cfg(test)]
#[path = "async_sched_p2_tests.rs"]
mod tests_p2;
#[cfg(test)]
#[path = "async_sched_p3_tests.rs"]
mod tests_p3;
