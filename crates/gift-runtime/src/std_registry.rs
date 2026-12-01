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

macro_rules! std_catalog {
    ($(($dir:ident, $name:ident, $zone:ident, $cap:ident $(, $det:expr)?)),* $(,)?) => {
        [$(StdModuleSpec {
            name: concat!("std.", stringify!($name)),
            path: concat!("std/", stringify!($dir), "/", stringify!($name), ".gift"),
            zone: StdZone::$zone,
            required_cap: CapFlag::$cap,
            deterministic_in_dst: std_catalog!(@det $($det)?),
        }),*]
    };
    (@det) => { true };
    (@det $det:expr) => { $det };
}

/// Complete 58-module `std.*` catalog aligned with `std/MANIFEST.json`.
pub const STD_MODULES: [StdModuleSpec; 58] = std_catalog![
    // std/core/ (15)
    (core, core, ZoneA, None),
    (core, option, ZoneA, None),
    (core, result, ZoneA, None),
    (core, outcome4, ZoneA, None),
    (core, num, ZoneA, None),
    (core, math, ZoneA, None),
    (core, decimal, ZoneA, None),
    (core, unit, ZoneA, None),
    (core, str, ZoneA, None),
    (core, bytes, ZoneA, None),
    (core, cmp, ZoneA, None),
    (core, hash, ZoneA, None),
    (core, fmt, ZoneA, None),
    (core, slice, ZoneA, None),
    (core, iter, ZoneA, None),
    // std/data/ (14)
    (data, vec, ZoneB, None),
    (data, map, ZoneB, None),
    (data, set, ZoneB, None),
    (data, bounded, ZoneA, None),
    (data, queue, ZoneB, None),
    (data, ring, ZoneA, None),
    (data, json, ZoneB, None),
    (data, cbor, ZoneA, None),
    (data, csv, ZoneB, None),
    (data, uuid, ZoneB, None),
    (data, time, ZoneB, AllowClock),
    (data, duration, ZoneA, None),
    (data, tz, ZoneB, None),
    (data, semver, ZoneA, None),
    // std/sys/ (15)
    (sys, io, ZoneB, AllowFs),
    (sys, fs, ZoneC, AllowFs),
    (sys, path, ZoneB, None),
    (sys, env, ZoneC, AllowEnv),
    (sys, net, ZoneC, AllowNet),
    (sys, http, ZoneC, AllowNet),
    (sys, tls, ZoneC, AllowNet),
    (sys, crypto, ZoneA, None),
    (sys, secret, ZoneA, None),
    (sys, sync, ZoneB, None),
    (sys, async_io, ZoneB, AllowFs),
    (sys, signal, ZoneC, AllowEnv),
    (sys, process, ZoneC, AllowSubproc, false),
    (sys, wasm, ZoneB, None),
    (sys, mmio, ZoneC, AllowFfi, false),
    // std/dist/ (14)
    (dist, sql, ZoneC, AllowNet),
    (dist, tx, ZoneB, AllowNet),
    (dist, events, ZoneB, AllowNet),
    (dist, outbox, ZoneB, AllowNet),
    (dist, auth, ZoneB, AllowNet),
    (dist, cron, ZoneB, AllowClock),
    (dist, cache, ZoneB, AllowNet),
    (dist, ratelimit, ZoneB, AllowClock),
    (dist, flags, ZoneB, AllowEnv),
    (dist, observe, ZoneB, None),
    (dist, reconcile, ZoneB, AllowFs),
    (dist, ai, ZoneC, AllowAi),
    (dist, ui, ZoneB, None),
    (dist, test, ZoneB, None),
];

pub fn lookup_std_module(name: &str) -> Option<&'static StdModuleSpec> {
    STD_MODULES.iter().find(|m| m.name == name)
}

/// Fail-closed Deno-style runtime capability gate.
#[derive(Debug, Default, Clone)]
pub struct CapabilityGate {
    granted: BTreeSet<CapFlag>,
    allow_all: bool,
}

impl CapabilityGate {
    pub fn deny_all() -> Self {
        Self::default()
    }
    pub fn allow_all() -> Self {
        Self {
            granted: BTreeSet::new(),
            allow_all: true,
        }
    }
    pub const fn is_allow_all(&self) -> bool {
        self.allow_all
    }
    pub fn grant(&mut self, cap: CapFlag) {
        self.granted.insert(cap);
    }

    pub fn check_module_access(&self, module_name: &str) -> Result<&'static StdModuleSpec, String> {
        let spec = lookup_std_module(module_name)
            .ok_or_else(|| format!("unknown std module: {module_name}"))?;
        if self.allow_all
            || spec.required_cap == CapFlag::None
            || self.granted.contains(&spec.required_cap)
        {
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
        assert!(!gate.is_allow_all());
        assert!(gate.check_module_access("std.core").is_ok());
        assert!(gate.check_module_access("std.net").is_err());
        assert!(gate.check_module_access("std.ai").is_err());
        gate.grant(CapFlag::AllowNet);
        assert!(gate.check_module_access("std.net").is_ok());
        assert!(gate.check_module_access("std.ai").is_err());
        let open = CapabilityGate::allow_all();
        assert!(open.is_allow_all());
        assert!(open.check_module_access("std.net").is_ok());
        assert!(open.check_module_access("std.ai").is_ok());
    }
}
