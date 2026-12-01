#![forbid(unsafe_code)]
//! Gift production runtime: pooled `SecretArena`, `SIGTERM` coordinator, deterministic collections
//! (`GAP-P0-2` fix), Tier-2 `SimRuntime` (`GFTREC01`), 58-module `std.*` capability gate,
//! and in-process deterministic `UpqVm`.

pub mod det_collections;
pub mod diff_oracle;
pub mod dst_runtime;
pub mod jepsen_linearizability;
pub mod secret_arena;
pub mod signal_coord;
pub mod std_registry;
pub mod vm;

pub use det_collections::{DetMap, DetRng, DetSet};
pub use dst_runtime::SimRuntime;
pub use secret_arena::SecretArena;
pub use signal_coord::{ShutdownSignal, SignalCoordinator};
pub use std_registry::{CapFlag, CapabilityGate, STD_MODULES};
pub use vm::{UpqVm, VmError, VmRunResult};

pub mod arena;
pub mod os_runtime;
pub mod async_sched;
