//! @spec(SPEC-M6)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

use super::{GiftManifest, OpsRuntimeLimits, PortBinding, PortZone, SIM_HOST_ADAPTER_TYPE};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub(super) fn adapter_timeout_ms(
    zone: PortZone,
    capability: &str,
    limits: &OpsRuntimeLimits,
) -> u64 {
    match zone {
        PortZone::ZoneA => limits.adapter_timeout_zone_a_ms,
        PortZone::ZoneB => limits.adapter_timeout_zone_b_ms,
        PortZone::ZoneC => match capability {
            "std.db" | "std.cdc" => limits.adapter_timeout_zone_c_db_ms,
            "std.http" | "std.net" | "std.ai" => limits.adapter_timeout_zone_c_net_ms,
            "std.env" | "std.observe" => limits.adapter_timeout_zone_c_fast_ms,
            _ => limits.adapter_timeout_zone_c_default_ms,
        },
    }
}

pub(super) fn adapter_max_retries(
    zone: PortZone,
    capability: &str,
    limits: &OpsRuntimeLimits,
) -> u8 {
    match zone {
        PortZone::ZoneA => limits.adapter_max_retries_zone_a,
        PortZone::ZoneB => limits.adapter_max_retries_zone_b,
        PortZone::ZoneC => match capability {
            "std.http" | "std.net" | "std.db" | "std.cdc" => limits.adapter_max_retries_zone_c_io,
            "std.ai" | "std.search" | "std.analytics" => limits.adapter_max_retries_zone_c_query,
            _ => limits.adapter_max_retries_zone_c_default,
        },
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PortTraitSpec {
    capability: &'static str,
    trait_name: &'static str,
    methods: &'static [&'static str],
}

/// Canonical `port` trait contracts mirrored 1:1 from `std/*.gift` port declarations.
const STD_PORT_TRAIT_SPECS: &[PortTraitSpec] = &[
    PortTraitSpec {
        capability: "std.ai",
        trait_name: "ModelGatewayPort",
        methods: &["propose"],
    },
    PortTraitSpec {
        capability: "std.ai",
        trait_name: "HitlReviewQueuePort",
        methods: &["enqueue"],
    },
    PortTraitSpec {
        capability: "std.analytics",
        trait_name: "AnalyticsStorePort",
        methods: &["emit_fact", "query_agg", "window_rollup"],
    },
    PortTraitSpec {
        capability: "std.auth",
        trait_name: "RelationStorePort",
        methods: &["check_relation"],
    },
    PortTraitSpec {
        capability: "std.cdc",
        trait_name: "WalSourcePort",
        methods: &["tail_wal", "checkpoint_lsn"],
    },
    PortTraitSpec {
        capability: "std.cdc",
        trait_name: "ProjectionSinkPort",
        methods: &["apply_change"],
    },
    PortTraitSpec {
        capability: "std.codec",
        trait_name: "CanonicalCodecPort",
        methods: &["encode_gfcbor1", "decode_gfcbor1"],
    },
    PortTraitSpec {
        capability: "std.cps",
        trait_name: "CpsStorePort",
        methods: &["save_snapshot", "load_snapshot", "commit_epoch_cutover"],
    },
    PortTraitSpec {
        capability: "std.cron",
        trait_name: "CronLeaseStorePort",
        methods: &["acquire_lease"],
    },
    PortTraitSpec {
        capability: "std.cron",
        trait_name: "CronClockPort",
        methods: &["now_epoch_ms"],
    },
    PortTraitSpec {
        capability: "std.crypto",
        trait_name: "CryptoEnginePort",
        methods: &["hash_domain", "ct_compare", "aead_seal", "aead_open"],
    },
    PortTraitSpec {
        capability: "std.db",
        trait_name: "DbPort",
        methods: &["begin", "read_version", "commit_idempotent", "rollback"],
    },
    PortTraitSpec {
        capability: "std.env",
        trait_name: "EnvPort",
        methods: &["read_text", "read_int", "read_secret"],
    },
    PortTraitSpec {
        capability: "std.events",
        trait_name: "OutboxPort",
        methods: &["append", "mark_dispatched"],
    },
    PortTraitSpec {
        capability: "std.events",
        trait_name: "InboxPort",
        methods: &["consume_next", "ack", "route_dead_letter"],
    },
    PortTraitSpec {
        capability: "std.ffi",
        trait_name: "ZoneCHostPort",
        methods: &["invoke_isolated"],
    },
    PortTraitSpec {
        capability: "std.http",
        trait_name: "HttpTransportPort",
        methods: &["send", "send_untrusted"],
    },
    PortTraitSpec {
        capability: "std.net",
        trait_name: "HttpClientPort",
        methods: &["send", "send_untrusted"],
    },
    PortTraitSpec {
        capability: "std.net",
        trait_name: "RpcClientPort",
        methods: &["call"],
    },
    PortTraitSpec {
        capability: "std.observe",
        trait_name: "AuditLogPort",
        methods: &["emit_span", "emit_log", "emit_counter"],
    },
    PortTraitSpec {
        capability: "std.reconcile",
        trait_name: "LedgerReconcilerPort",
        methods: &[
            "fetch_tri_snapshot",
            "emit_canary_alert",
            "raise_halt_ticket",
        ],
    },
    PortTraitSpec {
        capability: "std.saga",
        trait_name: "SagaCoordinatorPort",
        methods: &[
            "persist_voucher",
            "probe_remote_truth",
            "dispatch_compensation",
        ],
    },
    PortTraitSpec {
        capability: "std.search",
        trait_name: "SearchIndexPort",
        methods: &["execute_query"],
    },
    PortTraitSpec {
        capability: "std.stream",
        trait_name: "StreamBrokerPort",
        methods: &["pull_chunk", "commit_offset", "emit_dead_letter"],
    },
    PortTraitSpec {
        capability: "std.sync",
        trait_name: "LockServicePort",
        methods: &["acquire_fencing_token", "renew_lease", "release_lease"],
    },
    PortTraitSpec {
        capability: "std.task",
        trait_name: "TaskRuntimePort",
        methods: &["spawn", "await_task", "cancel_token", "drain_scope"],
    },
    PortTraitSpec {
        capability: "std.test",
        trait_name: "DstHarnessPort",
        methods: &["derive_next_seed", "schedule_fault"],
    },
    PortTraitSpec {
        capability: "std.time",
        trait_name: "MonotonicClockPort",
        methods: &["now"],
    },
    PortTraitSpec {
        capability: "std.ui",
        trait_name: "UiRendererPort",
        methods: &["commit_diff", "sync_viewport"],
    },
];

fn port_traits_for_capability(
    capability: &str,
) -> impl Iterator<Item = &'static PortTraitSpec> + '_ {
    STD_PORT_TRAIT_SPECS
        .iter()
        .filter(move |spec| spec.capability == capability)
}

pub(super) fn emit_host_port_adapter_trait(out: &mut String) {
    out.push_str(
        "/// Uniform runtime contract implemented by every generated host port adapter.
",
    );
    out.push_str(
        "pub trait HostPortAdapter {
",
    );
    out.push_str(
        "    fn port_name(&self) -> &'static str;
",
    );
    out.push_str(
        "    fn capability(&self) -> &'static str;
",
    );
    out.push_str(
        "    fn health_check(&self) -> Result<(), &'static str>;
",
    );
    out.push_str(
        "    fn timeout_ms(&self) -> u64;
",
    );
    out.push_str(
        "    fn max_retries(&self) -> u8;
",
    );
    out.push_str(
        "    fn begin_drain(&mut self);
",
    );
    out.push_str(
        "}

",
    );
}

pub(super) fn emit_port_trait_defs_and_impls(
    out: &mut String,
    manifest: &GiftManifest,
    active_bindings: &BTreeMap<&str, &PortBinding>,
) {
    let is_no_std = manifest.profile.is_no_std();
    let is_dst = manifest.profile.is_dst();
    let mut emitted_traits: BTreeSet<&'static str> = BTreeSet::new();
    let mut emitted_impls: BTreeSet<(&'static str, &str)> = BTreeSet::new();

    for binding in active_bindings.values() {
        for spec in port_traits_for_capability(&binding.capability) {
            if emitted_traits.insert(spec.trait_name) {
                let _ = writeln!(
                    out,
                    "/// Generated port trait skeleton aligned with `{}` in `std/*.gift`.",
                    spec.capability
                );
                let _ = writeln!(out, "pub trait {} {{", spec.trait_name);
                for method in spec.methods {
                    let _ = writeln!(
                        out,
                        "    fn {method}(&self, payload: &str) -> Result<&'static str, &'static str>;"
                    );
                }
                out.push_str("}\n\n");
            }

            let adapter_type = if is_dst {
                SIM_HOST_ADAPTER_TYPE
            } else {
                binding.adapter_type.as_str()
            };
            if emitted_impls.insert((spec.trait_name, adapter_type)) {
                let _ = writeln!(out, "impl {} for {} {{", spec.trait_name, adapter_type);
                for method in spec.methods {
                    let _ = writeln!(
                        out,
                        "    fn {method}(&self, payload: &str) -> Result<&'static str, &'static str> {{"
                    );
                    out.push_str("        self.health_check()?;\n");
                    if !is_no_std && !is_dst {
                        out.push_str("        if self.zone == \"ZoneC\" {\n");
                        out.push_str("            let _endpoint = self.resolve_endpoint()?;\n");
                        out.push_str("        }\n");
                    }
                    out.push_str("        if payload.is_empty() {\n");
                    out.push_str("            return Err(\"empty port invocation payload\");\n");
                    out.push_str("        }\n");
                    let _ = writeln!(out, "        Ok(\"{}::{}\")", spec.capability, method);
                    out.push_str("    }\n");
                }
                out.push_str("}\n\n");
            }
        }
    }
}

pub(super) fn emit_coordinator_report_types(out: &mut String) {
    out.push_str(
        "/// Aggregated health snapshot across all bound host port adapters.
",
    );
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
    );
    out.push_str(
        "pub struct HealthSummary {
",
    );
    out.push_str(
        "    pub total_ports: usize,
",
    );
    out.push_str(
        "    pub healthy_ports: usize,
",
    );
    out.push_str(
        "    pub draining_ports: usize,
",
    );
    out.push_str(
        "    pub unhealthy_ports: usize,
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "impl HealthSummary {
",
    );
    out.push_str(
        "    pub const fn is_healthy(&self) -> bool {
",
    );
    out.push_str(
        "        self.unhealthy_ports == 0 && self.draining_ports == 0
",
    );
    out.push_str(
        "    }
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "/// Aggregated drain report returned by graceful shutdown coordination.
",
    );
    out.push_str(
        "#[derive(Debug, Clone, Copy, PartialEq, Eq)]
",
    );
    out.push_str(
        "pub struct ShutdownReport {
",
    );
    out.push_str(
        "    pub total_ports: usize,
",
    );
    out.push_str(
        "    pub drained_ports: usize,
",
    );
    out.push_str(
        "}

",
    );

    out.push_str(
        "impl ShutdownReport {
",
    );
    out.push_str(
        "    pub const fn all_drained(&self) -> bool {
",
    );
    out.push_str(
        "        self.drained_ports == self.total_ports
",
    );
    out.push_str(
        "    }
",
    );
    out.push_str(
        "}

",
    );
}
