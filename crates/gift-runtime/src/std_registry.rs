//! Embedded 58-module `std.*` runtime registry and fail-closed Deno-style `CapabilityGate`.

use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CapFlag {
    None,
    AllowNet,
    AllowFs,
    AllowEnv,
    AllowClock,
    AllowFfi,
    AllowAi,
    AllowSubproc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StdModuleSpec {
    pub name: &'static str,
    pub path: &'static str,
    pub zone: StdZone,
    pub required_cap: CapFlag,
    pub deterministic_in_dst: bool,
}

/// Complete 58-module `std.*` catalog aligned with `std/MANIFEST.json`.
pub const STD_MODULES: [StdModuleSpec; 58] = [
    // Batch A: std/core/ (15)
    StdModuleSpec { name: "std.core", path: "std/core/core.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.option", path: "std/core/option.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.result", path: "std/core/result.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.outcome4", path: "std/core/outcome4.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.num", path: "std/core/num.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.math", path: "std/core/math.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.decimal", path: "std/core/decimal.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.unit", path: "std/core/unit.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.str", path: "std/core/str.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.bytes", path: "std/core/bytes.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.cmp", path: "std/core/cmp.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.hash", path: "std/core/hash.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.fmt", path: "std/core/fmt.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.slice", path: "std/core/slice.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.iter", path: "std/core/iter.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    // Batch A: std/data/ (14)
    StdModuleSpec { name: "std.vec", path: "std/data/vec.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.map", path: "std/data/map.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.set", path: "std/data/set.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.bounded", path: "std/data/bounded.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.queue", path: "std/data/queue.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.ring", path: "std/data/ring.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.json", path: "std/data/json.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.cbor", path: "std/data/cbor.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.csv", path: "std/data/csv.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.uuid", path: "std/data/uuid.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.time", path: "std/data/time.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowClock, deterministic_in_dst: true },
    StdModuleSpec { name: "std.duration", path: "std/data/duration.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.tz", path: "std/data/tz.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.semver", path: "std/data/semver.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    // Batch B: std/sys/ (15)
    StdModuleSpec { name: "std.io", path: "std/sys/io.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowFs, deterministic_in_dst: true },
    StdModuleSpec { name: "std.fs", path: "std/sys/fs.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowFs, deterministic_in_dst: true },
    StdModuleSpec { name: "std.path", path: "std/sys/path.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.env", path: "std/sys/env.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowEnv, deterministic_in_dst: true },
    StdModuleSpec { name: "std.net", path: "std/sys/net.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.http", path: "std/sys/http.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.tls", path: "std/sys/tls.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.crypto", path: "std/sys/crypto.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.secret", path: "std/sys/secret.gift", zone: StdZone::ZoneA, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.sync", path: "std/sys/sync.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.async_io", path: "std/sys/async_io.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowFs, deterministic_in_dst: true },
    StdModuleSpec { name: "std.signal", path: "std/sys/signal.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowEnv, deterministic_in_dst: true },
    StdModuleSpec { name: "std.process", path: "std/sys/process.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowSubproc, deterministic_in_dst: false },
    StdModuleSpec { name: "std.wasm", path: "std/sys/wasm.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.mmio", path: "std/sys/mmio.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowFfi, deterministic_in_dst: false },
    // Batch B: std/dist/ (14)
    StdModuleSpec { name: "std.sql", path: "std/dist/sql.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.tx", path: "std/dist/tx.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.events", path: "std/dist/events.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.outbox", path: "std/dist/outbox.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.auth", path: "std/dist/auth.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.cron", path: "std/dist/cron.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowClock, deterministic_in_dst: true },
    StdModuleSpec { name: "std.cache", path: "std/dist/cache.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowNet, deterministic_in_dst: true },
    StdModuleSpec { name: "std.ratelimit", path: "std/dist/ratelimit.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowClock, deterministic_in_dst: true },
    StdModuleSpec { name: "std.flags", path: "std/dist/flags.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowEnv, deterministic_in_dst: true },
    StdModuleSpec { name: "std.observe", path: "std/dist/observe.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.reconcile", path: "std/dist/reconcile.gift", zone: StdZone::ZoneB, required_cap: CapFlag::AllowFs, deterministic_in_dst: true },
    StdModuleSpec { name: "std.ai", path: "std/dist/ai.gift", zone: StdZone::ZoneC, required_cap: CapFlag::AllowAi, deterministic_in_dst: true },
    StdModuleSpec { name: "std.ui", path: "std/dist/ui.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
    StdModuleSpec { name: "std.test", path: "std/dist/test.gift", zone: StdZone::ZoneB, required_cap: CapFlag::None, deterministic_in_dst: true },
];

pub fn lookup_std_module(name: &str) -> Option<&'static StdModuleSpec> {
    STD_MODULES.iter().find(|m| m.name == name)
}

/// Fail-closed Deno-style runtime capability gate.
#[derive(Debug, Default, Clone)]
pub struct CapabilityGate {
    granted: BTreeSet<CapFlag>,
}

impl CapabilityGate {
    pub fn deny_all() -> Self {
        Self::default()
    }

    pub fn grant(&mut self, cap: CapFlag) {
        self.granted.insert(cap);
    }

    pub fn check_module_access(&self, module_name: &str) -> Result<&'static StdModuleSpec, String> {
        let spec = lookup_std_module(module_name)
            .ok_or_else(|| format!("unknown std module: {module_name}"))?;
        if spec.required_cap == CapFlag::None || self.granted.contains(&spec.required_cap) {
            Ok(spec)
        } else {
            Err(format!(
                "capability denied for `{module_name}`: requires {:?}",
                spec.required_cap
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_exact_58_unique_modules_and_pure_zone_a() {
        assert_eq!(STD_MODULES.len(), 58);
        let mut names = BTreeSet::new();
        for m in &STD_MODULES {
            assert!(names.insert(m.name), "duplicate std module {}", m.name);
            if m.zone == StdZone::ZoneA {
                assert_eq!(m.required_cap, CapFlag::None);
            }
        }
    }

    #[test]
    fn capability_gate_fails_closed_for_io_and_ai() {
        let mut gate = CapabilityGate::deny_all();
        assert!(gate.check_module_access("std.core").is_ok());
        assert!(gate.check_module_access("std.net").is_err());
        assert!(gate.check_module_access("std.ai").is_err());
        gate.grant(CapFlag::AllowNet);
        assert!(gate.check_module_access("std.net").is_ok());
        assert!(gate.check_module_access("std.ai").is_err());
    }
}
