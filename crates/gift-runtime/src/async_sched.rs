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

    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok(_))
    }

    pub const fn is_fail(&self) -> bool {
        matches!(self, Self::Fail(_))
    }

    pub const fn is_cancel(&self) -> bool {
        matches!(self, Self::Cancel(_))
    }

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
    Complete { outcome: TaskOutcome, fuel_used: u64, elapsed_ns: u64 },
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
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            priority: 0,
            fuel_budget: None,
            deadline_ns: None,
        }
    }

    pub const fn with_priority(mut self, priority: u8) -> Self {
        self.priority = priority;
        self
    }

    pub const fn with_fuel(mut self, fuel_budget: u64) -> Self {
        self.fuel_budget = Some(fuel_budget);
        self
    }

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
    QueueFull { max_tasks: usize, active_tasks: usize },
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

fn fold_u64(acc: u64, v: u64) -> u64 {
    (acc ^ v).wrapping_mul(FNV_PRIME)
}

fn fold_bytes(mut acc: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        acc = (acc ^ u64::from(b)).wrapping_mul(FNV_PRIME);
    }
    acc
}

fn fold_cancel_reason(acc: u64, reason: &CancelReason) -> u64 {
    match reason {
        CancelReason::Manual => fold_u64(acc, 1),
        CancelReason::NurseryCancelled(nid) => fold_u64(fold_u64(acc, 2), nid.0),
        CancelReason::SiblingFailed { nursery, source } => {
            fold_u64(fold_u64(fold_u64(acc, 3), nursery.0), source.0)
        }
        CancelReason::SiblingHalted { nursery, source } => {
            fold_u64(fold_u64(fold_u64(acc, 4), nursery.0), source.0)
        }
        CancelReason::DeadlineExceeded { deadline_ns, now_ns } => {
            fold_u64(fold_u64(fold_u64(acc, 5), *deadline_ns), *now_ns)
        }
        CancelReason::FuelExhausted { budget } => fold_u64(fold_u64(acc, 6), *budget),
    }
}

fn fold_outcome(acc: u64, outcome: &TaskOutcome) -> u64 {
    let acc = fold_u64(acc, u64::from(outcome.severity()));
    match outcome {
        TaskOutcome::Ok(v) | TaskOutcome::Fail(v) => fold_u64(acc, *v as u64),
        TaskOutcome::Cancel(r) => fold_cancel_reason(acc, r),
        TaskOutcome::Halt(msg) => fold_bytes(acc, msg.as_bytes()),
    }
}

fn fold_event_kind(acc: u64, kind: &SchedEventKind) -> u64 {
    match kind {
        SchedEventKind::NurseryOpened { nursery_id, parent, policy } => {
            let p = parent.map_or(u64::MAX, |n| n.0);
            let pol = match policy {
                NurseryPolicy::FailFast => 1,
                NurseryPolicy::CollectAll => 2,
            };
            fold_u64(fold_u64(fold_u64(fold_u64(acc, 10), nursery_id.0), p), pol)
        }
        SchedEventKind::NurseryCancelled { nursery_id, reason } => {
            fold_cancel_reason(fold_u64(fold_u64(acc, 11), nursery_id.0), reason)
        }
        SchedEventKind::NurseryClosed { nursery_id, outcome } => {
            fold_outcome(fold_u64(fold_u64(acc, 12), nursery_id.0), outcome)
        }
        SchedEventKind::TaskSpawned {
            task_id,
            nursery_id,
            priority,
            fuel_budget,
            deadline_ns,
        } => {
            let dl = deadline_ns.unwrap_or(u64::MAX);
            let acc = fold_u64(acc, 13);
            let acc = fold_u64(acc, task_id.0);
            let acc = fold_u64(acc, nursery_id.0);
            let acc = fold_u64(acc, u64::from(*priority));
            let acc = fold_u64(acc, *fuel_budget);
            fold_u64(acc, dl)
        }
        SchedEventKind::SpawnRejected { nursery_id, active_tasks, max_tasks } => fold_u64(
            fold_u64(fold_u64(fold_u64(acc, 14), nursery_id.0), *active_tasks as u64),
            *max_tasks as u64,
        ),
        SchedEventKind::TaskPolled { task_id, nursery_id, step_index } => fold_u64(
            fold_u64(fold_u64(fold_u64(acc, 15), task_id.0), nursery_id.0),
            *step_index,
        ),
        SchedEventKind::TaskYielded {
            task_id,
            fuel_used,
            fuel_remaining,
            elapsed_ns,
        } => fold_u64(
            fold_u64(
                fold_u64(fold_u64(fold_u64(acc, 16), task_id.0), *fuel_used),
                *fuel_remaining,
            ),
            *elapsed_ns,
        ),
        SchedEventKind::FuelPreempted { task_id, fuel_used, fuel_budget } => fold_u64(
            fold_u64(fold_u64(fold_u64(acc, 17), task_id.0), *fuel_used),
            *fuel_budget,
        ),
        SchedEventKind::DeadlineExpired { task_id, deadline_ns, now_ns } => fold_u64(
            fold_u64(fold_u64(fold_u64(acc, 18), task_id.0), *deadline_ns),
            *now_ns,
        ),
        SchedEventKind::TaskCancelled { task_id, reason } => {
            fold_cancel_reason(fold_u64(fold_u64(acc, 19), task_id.0), reason)
        }
        SchedEventKind::TaskCompleted { task_id, nursery_id, outcome } => {
            fold_outcome(fold_u64(fold_u64(fold_u64(acc, 20), task_id.0), nursery_id.0), outcome)
        }
    }
}

fn min_deadline(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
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

    pub const fn virtual_now_ns(&self) -> u64 {
        self.virtual_now_ns
    }

    pub fn advance_time(&mut self, delta_ns: u64) {
        self.virtual_now_ns = self.virtual_now_ns.saturating_add(delta_ns);
    }

    pub const fn active_task_count(&self) -> usize {
        self.active_tasks
    }

    pub fn ready_queue_len(&self) -> usize {
        self.ready_queue.len()
    }

    pub fn nursery(&self, id: NurseryId) -> Option<&NurseryScope> {
        self.nurseries.get(&id)
    }

    pub fn task_outcome(&self, id: TaskId) -> Option<&TaskOutcome> {
        self.tasks.get(&id).and_then(|t| t.outcome.as_ref())
    }

    pub fn task_name(&self, id: TaskId) -> Option<&str> {
        self.tasks.get(&id).map(|t| t.name.as_str())
    }

    pub fn trace(&self) -> &[SchedEvent] {
        &self.trace
    }

    pub const fn trace_digest(&self) -> u64 {
        self.state_acc
    }

    /// Verify that a recorded execution trace matches this scheduler's trace bit-for-bit.
    pub fn verify_trace_parity(&self, recorded: &[SchedEvent]) -> Result<(), &'static str> {
        if self.trace == recorded {
            Ok(())
        } else {
            Err("structured scheduler trace replay divergence detected")
        }
    }

    /// Open a new [`NurseryScope`], optionally nested inside `parent`.
    /// Inherits the tighter of `parent.deadline_ns` and `deadline_ns`.
    pub fn open_nursery(
        &mut self,
        parent: Option<NurseryId>,
        name: impl Into<String>,
        policy: NurseryPolicy,
        deadline_ns: Option<u64>,
    ) -> Result<NurseryId, SchedError> {
        let effective_deadline = if let Some(pid) = parent {
            let p = self.nurseries.get(&pid).ok_or(SchedError::UnknownNursery(pid))?;
            match p.state {
                NurseryState::Closed => return Err(SchedError::NurseryClosed(pid)),
                NurseryState::Cancelling => return Err(SchedError::NurseryCancelled(pid)),
                NurseryState::Open => min_deadline(p.deadline_ns, deadline_ns),
            }
        } else {
            deadline_ns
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

    /// Spawn a cooperative task inside `nursery_id`.
    /// Enforces bounded queue capacity (`max_tasks`) and rejects spawns into closed/cancelling scopes.
    pub fn spawn_task<F>(
        &mut self,
        nursery_id: NurseryId,
        spec: TaskSpec,
        step_fn: F,
    ) -> Result<TaskId, SchedError>
    where
        F: FnMut(&TaskContext) -> StepResult + 'static,
    {
        let nursery_deadline = {
            let nursery = self
                .nurseries
                .get(&nursery_id)
                .ok_or(SchedError::UnknownNursery(nursery_id))?;
            match nursery.state {
                NurseryState::Closed => return Err(SchedError::NurseryClosed(nursery_id)),
                NurseryState::Cancelling => return Err(SchedError::NurseryCancelled(nursery_id)),
                NurseryState::Open => nursery.deadline_ns,
            }
        };

        if self.active_tasks >= self.config.max_tasks {
            self.record_event(SchedEventKind::SpawnRejected {
                nursery_id,
                active_tasks: self.active_tasks,
                max_tasks: self.config.max_tasks,
            });
            return Err(SchedError::QueueFull {
                max_tasks: self.config.max_tasks,
                active_tasks: self.active_tasks,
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

    /// Deterministically cascade cancellation to `nursery_id` and all active descendant
    /// nurseries and tasks. Returns the number of active tasks marked for cancellation.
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

    /// Poll a single ready task in deterministic FIFO/priority order.
    pub fn step(&mut self) -> Option<TaskId> {
        let (_, task_id) = self.ready_queue.pop_first()?;

        let (nursery_id, priority, fuel_budget, fuel_remaining, deadline_ns, step_index, pending_cancel) = {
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
        if let Some(dl) = deadline_ns
            && self.virtual_now_ns >= dl
        {
            let now = self.virtual_now_ns;
            self.record_event(SchedEventKind::DeadlineExpired {
                task_id,
                deadline_ns: dl,
                now_ns: now,
            });
            self.finish_task(
                task_id,
                nursery_id,
                TaskOutcome::Cancel(CancelReason::DeadlineExceeded {
                    deadline_ns: dl,
                    now_ns: now,
                }),
            );
            return Some(task_id);
        }

        // 3. Check remaining fuel before polling.
        if fuel_remaining == 0 {
            self.record_event(SchedEventKind::FuelPreempted {
                task_id,
                fuel_used: 0,
                fuel_budget,
            });
            self.finish_task(
                task_id,
                nursery_id,
                TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: fuel_budget }),
            );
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
            StepResult::Yield { fuel_used, elapsed_ns } => {
                self.virtual_now_ns = self.virtual_now_ns.saturating_add(elapsed_ns);
                if fuel_used >= fuel_remaining {
                    self.record_event(SchedEventKind::FuelPreempted {
                        task_id,
                        fuel_used,
                        fuel_budget,
                    });
                    self.finish_task(
                        task_id,
                        nursery_id,
                        TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: fuel_budget }),
                    );
                } else {
                    let new_remaining = fuel_remaining - fuel_used;
                    if let Some(t) = self.tasks.get_mut(&task_id) {
                        t.fuel_remaining = new_remaining;
                        t.step_index += 1;
                        t.step_fn = Some(step_fn);
                    }
                    self.record_event(SchedEventKind::TaskYielded {
                        task_id,
                        fuel_used,
                        fuel_remaining: new_remaining,
                        elapsed_ns,
                    });

                    if let Some(dl) = deadline_ns
                        && self.virtual_now_ns >= dl
                    {
                        let now = self.virtual_now_ns;
                        self.record_event(SchedEventKind::DeadlineExpired {
                            task_id,
                            deadline_ns: dl,
                            now_ns: now,
                        });
                        self.finish_task(
                            task_id,
                            nursery_id,
                            TaskOutcome::Cancel(CancelReason::DeadlineExceeded {
                                deadline_ns: dl,
                                now_ns: now,
                            }),
                        );
                    } else {
                        self.enqueue_ready(task_id, priority);
                    }
                }
            }
            StepResult::FuelExhausted { fuel_used, elapsed_ns } => {
                self.virtual_now_ns = self.virtual_now_ns.saturating_add(elapsed_ns);
                self.record_event(SchedEventKind::FuelPreempted {
                    task_id,
                    fuel_used,
                    fuel_budget,
                });
                self.finish_task(
                    task_id,
                    nursery_id,
                    TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: fuel_budget }),
                );
            }
            StepResult::Complete { outcome, fuel_used, elapsed_ns } => {
                self.virtual_now_ns = self.virtual_now_ns.saturating_add(elapsed_ns);
                if fuel_used > fuel_remaining {
                    self.record_event(SchedEventKind::FuelPreempted {
                        task_id,
                        fuel_used,
                        fuel_budget,
                    });
                    self.finish_task(
                        task_id,
                        nursery_id,
                        TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: fuel_budget }),
                    );
                } else if let Some(dl) = deadline_ns
                    && self.virtual_now_ns >= dl
                {
                    let now = self.virtual_now_ns;
                    self.record_event(SchedEventKind::DeadlineExpired {
                        task_id,
                        deadline_ns: dl,
                        now_ns: now,
                    });
                    self.finish_task(
                        task_id,
                        nursery_id,
                        TaskOutcome::Cancel(CancelReason::DeadlineExceeded {
                            deadline_ns: dl,
                            now_ns: now,
                        }),
                    );
                } else {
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
        let Some(scope) = self.nurseries.get(&nursery_id) else {
            return false;
        };
        if scope.active_tasks > 0 {
            return true;
        }
        scope
            .child_nurseries
            .iter()
            .any(|&child| self.has_active_descendants(child))
    }

    /// Run until `nursery_id` and all its descendant scopes have zero active tasks,
    /// then close `nursery_id` and its descendants (guaranteeing zero orphan tasks)
    /// and return its lattice-joined [`TaskOutcome`].
    pub fn join_nursery(&mut self, nursery_id: NurseryId) -> Result<TaskOutcome, SchedError> {
        if !self.nurseries.contains_key(&nursery_id) {
            return Err(SchedError::UnknownNursery(nursery_id));
        }
        while self.has_active_descendants(nursery_id) {
            if self.step().is_none() {
                break;
            }
        }
        self.seal_nursery_tree(nursery_id)
    }

    /// Structured scope exit: if any descendants of `nursery_id` are still active,
    /// deterministically cascades cancellation and drains them to terminal state before
    /// closing the nursery tree so zero orphan tasks can escape scope exit.
    pub fn close_nursery(&mut self, nursery_id: NurseryId) -> Result<TaskOutcome, SchedError> {
        if !self.nurseries.contains_key(&nursery_id) {
            return Err(SchedError::UnknownNursery(nursery_id));
        }
        if self.has_active_descendants(nursery_id) {
            self.cascade_cancel_nursery(
                nursery_id,
                CancelReason::NurseryCancelled(nursery_id),
                None,
            );
            while self.has_active_descendants(nursery_id) {
                if self.step().is_none() {
                    break;
                }
            }
        }
        self.seal_nursery_tree(nursery_id)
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
            nursery.outcome = Some(match nursery.outcome.take() {
                Some(prev) => prev.join(outcome.clone()),
                None => outcome.clone(),
            });
        }

        self.record_event(SchedEventKind::TaskCompleted {
            task_id,
            nursery_id,
            outcome: outcome.clone(),
        });

        match &outcome {
            TaskOutcome::Halt(_) => {
                self.propagate_failure_up(
                    nursery_id,
                    CancelReason::SiblingHalted { nursery: nursery_id, source: task_id },
                    task_id,
                    true,
                );
            }
            TaskOutcome::Fail(_) => {
                let is_fail_fast = self
                    .nurseries
                    .get(&nursery_id)
                    .is_some_and(|n| n.policy == NurseryPolicy::FailFast);
                if is_fail_fast {
                    self.propagate_failure_up(
                        nursery_id,
                        CancelReason::SiblingFailed { nursery: nursery_id, source: task_id },
                        task_id,
                        false,
                    );
                }
            }
            TaskOutcome::Ok(_) | TaskOutcome::Cancel(_) => {}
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
            let (parent, should_cascade) = match self.nurseries.get(&nid) {
                Some(n) => (n.parent, is_halt || n.policy == NurseryPolicy::FailFast),
                None => break,
            };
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
        let (child_tasks, child_nurseries, already_cancelling_or_closed) = {
            let Some(nursery) = self.nurseries.get_mut(&nursery_id) else {
                return 0;
            };
            let already = nursery.state != NurseryState::Open;
            if nursery.state == NurseryState::Open {
                nursery.state = NurseryState::Cancelling;
                nursery.cancel_reason = Some(reason.clone());
            }
            (
                nursery.child_tasks.clone(),
                nursery.child_nurseries.clone(),
                already,
            )
        };

        if !already_cancelling_or_closed {
            self.record_event(SchedEventKind::NurseryCancelled {
                nursery_id,
                reason: reason.clone(),
            });
        }

        let mut cancelled_count = 0;
        for tid in child_tasks {
            if Some(tid) == exclude_task {
                continue;
            }
            if let Some(t) = self.tasks.get_mut(&tid)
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
        let child_nurseries: Vec<NurseryId> = self
            .nurseries
            .get(&nursery_id)
            .ok_or(SchedError::UnknownNursery(nursery_id))?
            .child_nurseries
            .iter()
            .copied()
            .collect();

        let mut joined = self
            .nurseries
            .get(&nursery_id)
            .and_then(|n| n.outcome.clone());

        for child_nid in child_nurseries {
            let child_outcome = self.seal_nursery_tree(child_nid)?;
            joined = Some(match joined {
                Some(prev) => prev.join(child_outcome),
                None => child_outcome,
            });
        }

        let final_outcome = joined.unwrap_or(TaskOutcome::Ok(0));
        let should_emit = if let Some(nursery) = self.nurseries.get_mut(&nursery_id) {
            debug_assert_eq!(
                nursery.active_tasks, 0,
                "structured-concurrency invariant violated: orphan active tasks on nursery close"
            );
            let was_open = nursery.state != NurseryState::Closed;
            nursery.state = NurseryState::Closed;
            nursery.outcome = Some(final_outcome.clone());
            was_open
        } else {
            false
        };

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
        let mut acc = fold_u64(self.state_acc, seq);
        acc = fold_u64(acc, self.virtual_now_ns);
        acc = fold_event_kind(acc, &kind);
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
mod tests {
    use super::*;

    #[test]
    fn multi_task_cooperative_completion_fifo_and_priority() {
        // FIFO mode: tasks interleave strictly in spawn/re-enqueue order.
        let mut fifo = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 8,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::Fifo,
        });
        let root = fifo
            .open_nursery(None, "root", NurseryPolicy::FailFast, None)
            .unwrap();

        let t1 = fifo
            .spawn_task(root, TaskSpec::new("t1").with_priority(1), |ctx| {
                if ctx.step_index < 2 {
                    StepResult::Yield { fuel_used: 10, elapsed_ns: 5 }
                } else {
                    StepResult::Complete { outcome: TaskOutcome::Ok(11), fuel_used: 10, elapsed_ns: 5 }
                }
            })
            .unwrap();
        let t2 = fifo
            .spawn_task(root, TaskSpec::new("t2").with_priority(10), |ctx| {
                if ctx.step_index < 1 {
                    StepResult::Yield { fuel_used: 10, elapsed_ns: 5 }
                } else {
                    StepResult::Complete { outcome: TaskOutcome::Ok(22), fuel_used: 10, elapsed_ns: 5 }
                }
            })
            .unwrap();

        let outcome = fifo.join_nursery(root).unwrap();
        assert_eq!(outcome, TaskOutcome::Ok(22));
        assert_eq!(fifo.task_outcome(t1), Some(&TaskOutcome::Ok(11)));
        assert_eq!(fifo.task_outcome(t2), Some(&TaskOutcome::Ok(22)));
        assert_eq!(fifo.active_task_count(), 0);

        let polled_order: Vec<TaskId> = fifo
            .trace()
            .iter()
            .filter_map(|e| match e.kind {
                SchedEventKind::TaskPolled { task_id, .. } => Some(task_id),
                _ => None,
            })
            .collect();
        assert_eq!(polled_order, vec![t1, t2, t1, t2, t1]);

        // PriorityFifo mode: higher priority task completes before lower priority task runs.
        let mut prio = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 8,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::PriorityFifo,
        });
        let root_p = prio
            .open_nursery(None, "root_p", NurseryPolicy::FailFast, None)
            .unwrap();
        let low = prio
            .spawn_task(root_p, TaskSpec::new("low").with_priority(1), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(1), fuel_used: 5, elapsed_ns: 2 }
            })
            .unwrap();
        let high = prio
            .spawn_task(root_p, TaskSpec::new("high").with_priority(20), |ctx| {
                if ctx.step_index == 0 {
                    StepResult::Yield { fuel_used: 5, elapsed_ns: 2 }
                } else {
                    StepResult::Complete { outcome: TaskOutcome::Ok(2), fuel_used: 5, elapsed_ns: 2 }
                }
            })
            .unwrap();
        let outcome_p = prio.join_nursery(root_p).unwrap();
        assert!(outcome_p.is_ok());

        let prio_polled: Vec<TaskId> = prio
            .trace()
            .iter()
            .filter_map(|e| match e.kind {
                SchedEventKind::TaskPolled { task_id, .. } => Some(task_id),
                _ => None,
            })
            .collect();
        assert_eq!(prio_polled, vec![high, high, low]);
    }

    #[test]
    fn nested_nursery_cascading_cancellation_prevents_orphans() {
        let mut sched = StructuredScheduler::new(SchedulerConfig::default());
        let root = sched
            .open_nursery(None, "root", NurseryPolicy::FailFast, None)
            .unwrap();
        let child = sched
            .open_nursery(Some(root), "child", NurseryPolicy::FailFast, None)
            .unwrap();
        let grandchild = sched
            .open_nursery(Some(child), "grandchild", NurseryPolicy::FailFast, None)
            .unwrap();

        let t_root = sched
            .spawn_task(root, TaskSpec::new("root_worker"), |_| {
                StepResult::Yield { fuel_used: 1, elapsed_ns: 10 }
            })
            .unwrap();
        let t_child = sched
            .spawn_task(child, TaskSpec::new("child_worker"), |_| {
                StepResult::Yield { fuel_used: 1, elapsed_ns: 10 }
            })
            .unwrap();
        let t_grand = sched
            .spawn_task(grandchild, TaskSpec::new("grand_worker"), |_| {
                StepResult::Yield { fuel_used: 1, elapsed_ns: 10 }
            })
            .unwrap();

        // Step once, then close the root scope early.
        assert_eq!(sched.step(), Some(t_root));
        let outcome = sched.close_nursery(root).unwrap();
        assert_eq!(
            outcome,
            TaskOutcome::Cancel(CancelReason::NurseryCancelled(root))
        );
        assert_eq!(sched.active_task_count(), 0);
        assert!(!sched.has_active_descendants(root));

        for tid in [t_root, t_child, t_grand] {
            assert_eq!(
                sched.task_outcome(tid),
                Some(&TaskOutcome::Cancel(CancelReason::NurseryCancelled(root)))
            );
        }
        for nid in [root, child, grandchild] {
            assert_eq!(sched.nursery(nid).unwrap().state, NurseryState::Closed);
        }

        // Spawning into any closed nursery is rejected.
        assert_eq!(
            sched.spawn_task(grandchild, TaskSpec::new("orphan"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(0), fuel_used: 1, elapsed_ns: 1 }
            }),
            Err(SchedError::NurseryClosed(grandchild))
        );
    }

    #[test]
    fn fail_fast_sibling_abort_and_collect_all_isolation() {
        // FailFast: sibling Fail aborts sibling task immediately.
        let mut ff = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 16,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::Fifo,
        });
        let root = ff
            .open_nursery(None, "ff_root", NurseryPolicy::FailFast, None)
            .unwrap();
        let failing = ff
            .spawn_task(root, TaskSpec::new("failing"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Fail(404), fuel_used: 5, elapsed_ns: 10 }
            })
            .unwrap();
        let sibling = ff
            .spawn_task(root, TaskSpec::new("sibling"), |_| {
                StepResult::Yield { fuel_used: 5, elapsed_ns: 10 }
            })
            .unwrap();

        let nursery_outcome = ff.join_nursery(root).unwrap();
        assert_eq!(ff.task_outcome(failing), Some(&TaskOutcome::Fail(404)));
        assert_eq!(
            ff.task_outcome(sibling),
            Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
                nursery: root,
                source: failing,
            }))
        );
        // Outcome4 lattice: Cancel (2) > Fail (1).
        assert!(nursery_outcome.is_cancel());

        // Halt cascades even under CollectAll, while Fail does not.
        let mut ca = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 16,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::Fifo,
        });
        let ca_root = ca
            .open_nursery(None, "ca_root", NurseryPolicy::CollectAll, None)
            .unwrap();
        let ca_fail = ca
            .spawn_task(ca_root, TaskSpec::new("ca_fail"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Fail(7), fuel_used: 5, elapsed_ns: 10 }
            })
            .unwrap();
        let ca_ok = ca
            .spawn_task(ca_root, TaskSpec::new("ca_ok"), |ctx| {
                if ctx.step_index == 0 {
                    StepResult::Yield { fuel_used: 5, elapsed_ns: 10 }
                } else {
                    StepResult::Complete { outcome: TaskOutcome::Ok(99), fuel_used: 5, elapsed_ns: 10 }
                }
            })
            .unwrap();

        let ca_outcome = ca.join_nursery(ca_root).unwrap();
        assert_eq!(ca.task_outcome(ca_fail), Some(&TaskOutcome::Fail(7)));
        assert_eq!(ca.task_outcome(ca_ok), Some(&TaskOutcome::Ok(99)));
        assert_eq!(ca_outcome, TaskOutcome::Fail(7));

        // Halt always cascades cancellation to siblings and dominates Outcome4 lattice.
        let halt_nursery = ca
            .open_nursery(None, "halt_scope", NurseryPolicy::CollectAll, None)
            .unwrap();
        let halter = ca
            .spawn_task(halt_nursery, TaskSpec::new("halter"), |_| {
                StepResult::Complete {
                    outcome: TaskOutcome::Halt("invariant_violation".into()),
                    fuel_used: 2,
                    elapsed_ns: 1,
                }
            })
            .unwrap();
        let bystander = ca
            .spawn_task(halt_nursery, TaskSpec::new("bystander"), |_| {
                StepResult::Yield { fuel_used: 2, elapsed_ns: 1 }
            })
            .unwrap();

        let halt_outcome = ca.join_nursery(halt_nursery).unwrap();
        assert_eq!(
            halt_outcome,
            TaskOutcome::Halt("invariant_violation".into())
        );
        assert_eq!(
            ca.task_outcome(bystander),
            Some(&TaskOutcome::Cancel(CancelReason::SiblingHalted {
                nursery: halt_nursery,
                source: halter,
            }))
        );
    }

    #[test]
    fn fuel_budget_preemption_enforced() {
        let mut sched = StructuredScheduler::new(SchedulerConfig::default());
        let root = sched
            .open_nursery(None, "fuel_root", NurseryPolicy::CollectAll, None)
            .unwrap();

        // Task 1 exhausts fuel incrementally across yields (budget=25, 10 per yield).
        let t_yield_exhaust = sched
            .spawn_task(root, TaskSpec::new("spin").with_fuel(25), |_| {
                StepResult::Yield { fuel_used: 10, elapsed_ns: 1 }
            })
            .unwrap();

        // Task 2 explicitly signals StepResult::FuelExhausted.
        let t_explicit = sched
            .spawn_task(root, TaskSpec::new("explicit_fuel").with_fuel(50), |_| {
                StepResult::FuelExhausted { fuel_used: 50, elapsed_ns: 2 }
            })
            .unwrap();

        // Task 3 completes within budget.
        let t_ok = sched
            .spawn_task(root, TaskSpec::new("within_budget").with_fuel(20), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(42), fuel_used: 20, elapsed_ns: 1 }
            })
            .unwrap();

        sched.join_nursery(root).unwrap();
        assert_eq!(
            sched.task_outcome(t_yield_exhaust),
            Some(&TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: 25 }))
        );
        assert_eq!(
            sched.task_outcome(t_explicit),
            Some(&TaskOutcome::Cancel(CancelReason::FuelExhausted { budget: 50 }))
        );
        assert_eq!(sched.task_outcome(t_ok), Some(&TaskOutcome::Ok(42)));

        let preempt_count = sched
            .trace()
            .iter()
            .filter(|e| matches!(e.kind, SchedEventKind::FuelPreempted { .. }))
            .count();
        assert_eq!(preempt_count, 2);
    }

    #[test]
    fn logical_deadline_expiration_and_inheritance() {
        let mut sched = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 16,
            default_fuel_budget: 1_000,
            scheduling_mode: SchedulingMode::Fifo,
        });
        // Parent nursery enforces a 50ns deadline inherited by children.
        let parent = sched
            .open_nursery(None, "parent", NurseryPolicy::CollectAll, Some(50))
            .unwrap();
        let child = sched
            .open_nursery(Some(parent), "child", NurseryPolicy::CollectAll, Some(100))
            .unwrap();

        let fast = sched
            .spawn_task(child, TaskSpec::new("fast"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(1), fuel_used: 5, elapsed_ns: 20 }
            })
            .unwrap();
        let slow = sched
            .spawn_task(child, TaskSpec::new("slow"), |_| {
                StepResult::Yield { fuel_used: 5, elapsed_ns: 20 }
            })
            .unwrap();

        sched.join_nursery(parent).unwrap();
        assert_eq!(sched.task_outcome(fast), Some(&TaskOutcome::Ok(1)));
        assert!(matches!(
            sched.task_outcome(slow),
            Some(TaskOutcome::Cancel(CancelReason::DeadlineExceeded {
                deadline_ns: 50,
                now_ns,
            })) if *now_ns >= 50
        ));
        assert!(sched
            .trace()
            .iter()
            .any(|e| matches!(e.kind, SchedEventKind::DeadlineExpired { task_id, deadline_ns: 50, .. } if task_id == slow)));
    }

    #[test]
    fn bounded_queue_backpressure_rejection_and_reclamation() {
        let mut sched = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 2,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::Fifo,
        });
        let root = sched
            .open_nursery(None, "bounded", NurseryPolicy::FailFast, None)
            .unwrap();

        let t1 = sched
            .spawn_task(root, TaskSpec::new("t1"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(1), fuel_used: 1, elapsed_ns: 1 }
            })
            .unwrap();
        let _t2 = sched
            .spawn_task(root, TaskSpec::new("t2"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(2), fuel_used: 1, elapsed_ns: 1 }
            })
            .unwrap();

        // Third concurrent task must be rejected with QueueFull.
        let rejected = sched.spawn_task(root, TaskSpec::new("t3"), |_| {
            StepResult::Complete { outcome: TaskOutcome::Ok(3), fuel_used: 1, elapsed_ns: 1 }
        });
        assert_eq!(
            rejected,
            Err(SchedError::QueueFull { max_tasks: 2, active_tasks: 2 })
        );

        // Complete one task; slot is reclaimed and spawning succeeds again.
        assert_eq!(sched.step(), Some(t1));
        assert_eq!(sched.active_task_count(), 1);

        let t3 = sched
            .spawn_task(root, TaskSpec::new("t3_retry"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Ok(3), fuel_used: 1, elapsed_ns: 1 }
            })
            .unwrap();
        sched.join_nursery(root).unwrap();
        assert_eq!(sched.task_outcome(t3), Some(&TaskOutcome::Ok(3)));
        assert!(sched
            .trace()
            .iter()
            .any(|e| matches!(e.kind, SchedEventKind::SpawnRejected { max_tasks: 2, .. })));
    }

    #[test]
    fn deterministic_trace_replay_across_runs() {
        let run_scenario = |extra_elapsed: u64| {
            let mut sched = StructuredScheduler::new(SchedulerConfig {
                max_tasks: 8,
                default_fuel_budget: 50,
                scheduling_mode: SchedulingMode::PriorityFifo,
            });
            let root = sched
                .open_nursery(None, "replay_root", NurseryPolicy::CollectAll, Some(200))
                .unwrap();
            let sub = sched
                .open_nursery(Some(root), "replay_sub", NurseryPolicy::FailFast, None)
                .unwrap();

            sched
                .spawn_task(root, TaskSpec::new("a").with_priority(5), move |ctx| {
                    if ctx.step_index < 2 {
                        StepResult::Yield { fuel_used: 10, elapsed_ns: 15 + extra_elapsed }
                    } else {
                        StepResult::Complete {
                            outcome: TaskOutcome::Ok(100),
                            fuel_used: 10,
                            elapsed_ns: 10,
                        }
                    }
                })
                .unwrap();
            sched
                .spawn_task(sub, TaskSpec::new("b").with_priority(10).with_fuel(25), |_| {
                    StepResult::Yield { fuel_used: 15, elapsed_ns: 10 }
                })
                .unwrap();
            sched
                .spawn_task(sub, TaskSpec::new("c").with_priority(3), |_| {
                    StepResult::Complete { outcome: TaskOutcome::Fail(9), fuel_used: 5, elapsed_ns: 5 }
                })
                .unwrap();

            sched.join_nursery(root).unwrap();
            sched
        };

        let r1 = run_scenario(0);
        let r2 = run_scenario(0);
        let r3 = run_scenario(1);

        assert_eq!(r1.trace(), r2.trace());
        assert_eq!(r1.trace_digest(), r2.trace_digest());
        assert!(r2.verify_trace_parity(r1.trace()).is_ok());
        assert!(r3.verify_trace_parity(r1.trace()).is_err());
        assert_ne!(r1.trace_digest(), r3.trace_digest());
    }

    #[test]
    fn outcome4_lattice_join_monotonicity() {
        let ok = TaskOutcome::Ok(1);
        let fail = TaskOutcome::Fail(2);
        let cancel = TaskOutcome::Cancel(CancelReason::Manual);
        let halt = TaskOutcome::Halt("boom".into());

        assert_eq!(ok.clone().join(fail.clone()), fail);
        assert_eq!(fail.clone().join(cancel.clone()), cancel);
        assert_eq!(cancel.clone().join(halt.clone()), halt);
        assert_eq!(halt.clone().join(ok), halt);
    }

    #[test]
    fn nested_fail_fast_propagates_to_fail_fast_parent_but_stops_at_collect_all() {
        let mut sched = StructuredScheduler::new(SchedulerConfig {
            max_tasks: 16,
            default_fuel_budget: 100,
            scheduling_mode: SchedulingMode::Fifo,
        });
        let grand = sched
            .open_nursery(None, "grand_collect", NurseryPolicy::CollectAll, None)
            .unwrap();
        let parent = sched
            .open_nursery(Some(grand), "parent_ff", NurseryPolicy::FailFast, None)
            .unwrap();
        let child = sched
            .open_nursery(Some(parent), "child_ff", NurseryPolicy::FailFast, None)
            .unwrap();

        let grand_survivor = sched
            .spawn_task(grand, TaskSpec::new("grand_survivor"), |ctx| {
                if ctx.step_index == 0 {
                    StepResult::Yield { fuel_used: 5, elapsed_ns: 5 }
                } else {
                    StepResult::Complete { outcome: TaskOutcome::Ok(77), fuel_used: 5, elapsed_ns: 5 }
                }
            })
            .unwrap();
        let parent_sibling = sched
            .spawn_task(parent, TaskSpec::new("parent_sibling"), |_| {
                StepResult::Yield { fuel_used: 5, elapsed_ns: 5 }
            })
            .unwrap();
        let child_fail = sched
            .spawn_task(child, TaskSpec::new("child_fail"), |_| {
                StepResult::Complete { outcome: TaskOutcome::Fail(55), fuel_used: 5, elapsed_ns: 5 }
            })
            .unwrap();

        assert_eq!(sched.task_name(child_fail), Some("child_fail"));
        sched.join_nursery(grand).unwrap();
        assert_eq!(sched.task_outcome(child_fail), Some(&TaskOutcome::Fail(55)));
        assert_eq!(
            sched.task_outcome(parent_sibling),
            Some(&TaskOutcome::Cancel(CancelReason::SiblingFailed {
                nursery: child,
                source: child_fail,
            }))
        );
        assert_eq!(sched.task_outcome(grand_survivor), Some(&TaskOutcome::Ok(77)));
        assert_eq!(sched.active_task_count(), 0);
    }
}
