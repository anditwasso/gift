#![forbid(unsafe_code)]
//! Gift production runtime: generational heap arena (`GenerationalArena`), capability-gated
//! OS I/O host (`OsIoHost`), deterministic structured-concurrency scheduler
//! (`StructuredScheduler`), pooled `SecretArena`, `SIGTERM` coordinator, deterministic collections
//! (`GAP-P0-2` fix), Tier-2 `SimRuntime` (`GFTREC01`), 58-module `std.*` capability gate,
//! and in-process deterministic `UpqVm` with unified `RuntimeHost` facade.

pub mod arena;
pub mod async_sched;
pub mod det_collections;
pub mod diff_oracle;
pub mod dst_runtime;
pub mod jepsen_linearizability;
pub mod os_runtime;
pub mod secret_arena;
pub mod signal_coord;
pub mod std_registry;
pub mod vm;

pub use arena::{AllocKind, ArenaError, ArenaHandle, ArenaStats, GenerationalArena};
pub use async_sched::{
    CancelReason, NurseryId, NurseryPolicy, SchedError, SchedulerConfig, SchedulingMode,
    StepResult, StructuredScheduler, TaskContext, TaskId, TaskOutcome, TaskSpec,
};
pub use det_collections::{DetMap, DetRng, DetSet};
pub use dst_runtime::SimRuntime;
pub use os_runtime::{
    AuditDecision, AuditEntry, OsCapabilities, OsEffectKind, OsIoError, OsIoHost, OsIoLimits,
};
pub use secret_arena::SecretArena;
pub use signal_coord::{ShutdownSignal, SignalCoordinator};
pub use std_registry::{CapFlag, CapabilityGate, STD_MODULES};
pub use vm::{RuntimeHost, UpqVm, VmError, VmRunResult};

pub mod c_abi;

pub mod std_host_bridge;
