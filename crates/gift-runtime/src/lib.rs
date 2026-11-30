#![forbid(unsafe_code)]
//! Gift production runtime: pooled `SecretArena`, `SIGTERM` coordinator, deterministic collections
//! (`GAP-P0-2` fix), Tier-2 `SimRuntime` (`GFTREC01`), and 58-module `std.*` capability gate.

pub mod det_collections;
pub mod dst_runtime;
pub mod secret_arena;
pub mod signal_coord;
pub mod std_registry;

pub use det_collections::{DetMap, DetRng, DetSet};
pub use dst_runtime::SimRuntime;
pub use secret_arena::SecretArena;
pub use signal_coord::{SignalCoordinator, ShutdownSignal};
pub use std_registry::{CapFlag, CapabilityGate, STD_MODULES};
