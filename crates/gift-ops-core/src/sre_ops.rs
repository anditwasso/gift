//! Day-2 SRE operations: zero-dependency SPDX 2.3 and CycloneDX 1.5 SBOM generation,
//! ABI-keyed offline sysroot manifests, signed publish receipts, GDPR PITR scrub replay,
//! deterministic chaos summaries, Prometheus/OTLP telemetry export, and latency calibration.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use gift_ir::hash::sha256;

use crate::mvs_pkg::{PackageSpec, SemVer};

fn hex_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(out, "{b:02x}");
    }
    out
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_str_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    items
        .into_iter()
        .map(json_escape)
        .collect::<Vec<_>>()
        .join(", ")
}

fn sanitize_spdx_id(name: &str) -> String {
    let out: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-') {
                c
            } else {
                '-'
            }
        })
        .collect();
    if out.is_empty() {
        String::from("unnamed")
    } else {
        out
    }
}

fn gift_purl(name: &str, version: SemVer) -> String {
    format!("pkg:gift/{name}@{version}")
}

fn push_len_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
    buf.push(0);
}

/// Generate a deterministic, zero-dependency SPDX 2.3 JSON SBOM.
pub fn generate_spdx_json(root_name: &str, resolved: &BTreeMap<String, PackageSpec>) -> String {
    let mut ns_seed = b"GIFT-SPDX-2.3\0".to_vec();
    ns_seed.extend_from_slice(root_name.as_bytes());
    for (name, pkg) in resolved {
        ns_seed.push(0);
        ns_seed.extend_from_slice(name.as_bytes());
        ns_seed.extend_from_slice(&pkg.source_hash);
    }
    let ns_hash = hex_encode(&sha256(&ns_seed)[..8]);
    let namespace = format!(
        "https://gift-lang.org/spdx/{}-{ns_hash}",
        sanitize_spdx_id(root_name)
    );

    let mut out = format!(
        "{{\n  \"spdxVersion\": \"SPDX-2.3\",\n  \"dataLicense\": \"CC0-1.0\",\n  \"SPDXID\": \"SPDXRef-DOCUMENT\",\n  \"name\": {},\n  \"documentNamespace\": {},\n  \"creationInfo\": {{\n    \"creators\": [\"Tool: gift-ops-core-0.2.0\"]\n  }},\n  \"packages\": [",
        json_escape(root_name),
        json_escape(&namespace),
    );
    for (idx, (name, pkg)) in resolved.iter().enumerate() {
        let spdx_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(name));
        let comma = if idx + 1 < resolved.len() { "," } else { "" };
        let effects = json_str_list(pkg.declared_effects.iter().map(String::as_str));
        let _ = write!(
            out,
            "\n    {{\n      \"SPDXID\": {},\n      \"name\": {},\n      \"versionInfo\": {},\n      \"downloadLocation\": \"NOASSERTION\",\n      \"checksums\": [\n        {{\n          \"algorithm\": \"SHA256\",\n          \"checksumValue\": {}\n        }}\n      ],\n      \"externalRefs\": [\n        {{\n          \"referenceCategory\": \"PACKAGE-MANAGER\",\n          \"referenceType\": \"purl\",\n          \"referenceLocator\": {}\n        }}\n      ],\n      \"gift:declared_effects\": [{effects}]\n    }}{comma}",
            json_escape(&spdx_id),
            json_escape(&pkg.name),
            json_escape(&pkg.version.to_string()),
            json_escape(&hex_encode(&pkg.source_hash)),
            json_escape(&gift_purl(&pkg.name, pkg.version)),
        );
    }
    if !resolved.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("],\n  \"relationships\": [");

    let mut relationships: Vec<(String, &'static str, String)> = Vec::new();
    for (name, pkg) in resolved {
        let pkg_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(name));
        relationships.push(("SPDXRef-DOCUMENT".to_string(), "DESCRIBES", pkg_id.clone()));
        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        for (dep_name, _) in &sorted_deps {
            if resolved.contains_key(dep_name) {
                relationships.push((
                    pkg_id.clone(),
                    "DEPENDS_ON",
                    format!("SPDXRef-Package-{}", sanitize_spdx_id(dep_name)),
                ));
            }
        }
    }
    for (idx, (elem, rel_type, related)) in relationships.iter().enumerate() {
        let comma = if idx + 1 < relationships.len() {
            ","
        } else {
            ""
        };
        let _ = write!(
            out,
            "\n    {{\n      \"spdxElementId\": {},\n      \"relationshipType\": {},\n      \"relatedSpdxElement\": {}\n    }}{comma}",
            json_escape(elem),
            json_escape(rel_type),
            json_escape(related),
        );
    }
    if !relationships.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("]\n}\n");
    out
}

/// Generate a deterministic, zero-dependency CycloneDX 1.5 JSON SBOM.
pub fn generate_cyclonedx_json(
    root_name: &str,
    resolved: &BTreeMap<String, PackageSpec>,
) -> String {
    let root_ref = format!("pkg:gift/{root_name}");
    let mut out = format!(
        "{{\n  \"bomFormat\": \"CycloneDX\",\n  \"specVersion\": \"1.5\",\n  \"version\": 1,\n  \"metadata\": {{\n    \"component\": {{\n      \"type\": \"application\",\n      \"bom-ref\": {},\n      \"name\": {}\n    }}\n  }},\n  \"components\": [",
        json_escape(&root_ref),
        json_escape(root_name),
    );
    for (idx, pkg) in resolved.values().enumerate() {
        let purl = gift_purl(&pkg.name, pkg.version);
        let effects = pkg
            .declared_effects
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(",");
        let comma = if idx + 1 < resolved.len() { "," } else { "" };
        let _ = write!(
            out,
            "\n    {{\n      \"type\": \"library\",\n      \"bom-ref\": {},\n      \"name\": {},\n      \"version\": {},\n      \"purl\": {},\n      \"hashes\": [\n        {{\n          \"alg\": \"SHA-256\",\n          \"content\": {}\n        }}\n      ],\n      \"properties\": [\n        {{\n          \"name\": \"gift:declared_effects\",\n          \"value\": {}\n        }}\n      ]\n    }}{comma}",
            json_escape(&purl),
            json_escape(&pkg.name),
            json_escape(&pkg.version.to_string()),
            json_escape(&purl),
            json_escape(&hex_encode(&pkg.source_hash)),
            json_escape(&effects),
        );
    }
    if !resolved.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("],\n  \"dependencies\": [");
    for (idx, pkg) in resolved.values().enumerate() {
        let purl = gift_purl(&pkg.name, pkg.version);
        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        let mut dep_purls: Vec<String> = sorted_deps
            .iter()
            .filter_map(|(d, _)| resolved.get(d).map(|p| gift_purl(&p.name, p.version)))
            .collect();
        dep_purls.sort();
        dep_purls.dedup();
        let deps_json = json_str_list(dep_purls.iter().map(String::as_str));
        let comma = if idx + 1 < resolved.len() { "," } else { "" };
        let _ = write!(
            out,
            "\n    {{\n      \"ref\": {},\n      \"dependsOn\": [{deps_json}]\n    }}{comma}",
            json_escape(&purl)
        );
    }
    if !resolved.is_empty() {
        out.push_str("\n  ");
    }
    out.push_str("]\n}\n");
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysrootManifest {
    pub version: String,
    pub target: String,
    pub std_count: usize,
    pub abi_key: [u8; 32],
}

pub fn compute_sysroot_key(version: &str, target: &str, std_count: usize) -> [u8; 32] {
    let mut buf = b"GIFT-SYSROOT-V1\0".to_vec();
    push_len_str(&mut buf, version);
    push_len_str(&mut buf, target);
    buf.extend_from_slice(&(std_count as u64).to_le_bytes());
    sha256(&buf)
}

impl SysrootManifest {
    pub fn new(version: impl Into<String>, target: impl Into<String>, std_count: usize) -> Self {
        let (version, target) = (version.into(), target.into());
        let abi_key = compute_sysroot_key(&version, &target, std_count);
        Self {
            version,
            target,
            std_count,
            abi_key,
        }
    }
    pub fn verify_key(&self) -> bool {
        self.abi_key == compute_sysroot_key(&self.version, &self.target, self.std_count)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishReceipt {
    pub pkg_name: String,
    pub version: SemVer,
    pub lock_digest: [u8; 32],
    pub sbom_digest: [u8; 32],
    pub ddc_ok: bool,
    pub receipt_digest: [u8; 32],
}

impl PublishReceipt {
    pub const fn is_publishable(&self) -> bool {
        self.ddc_ok
    }
}

pub fn build_publish_receipt(
    pkg_name: &str,
    version: SemVer,
    lock_digest: [u8; 32],
    sbom_digest: [u8; 32],
    ddc_ok: bool,
) -> PublishReceipt {
    let mut buf = b"GIFT-PUBLISH-RECEIPT-V1\0".to_vec();
    push_len_str(&mut buf, pkg_name);
    for v in [version.major, version.minor, version.patch] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    buf.extend_from_slice(&lock_digest);
    buf.extend_from_slice(&sbom_digest);
    buf.push(u8::from(ddc_ok));
    PublishReceipt {
        pkg_name: pkg_name.to_string(),
        version,
        lock_digest,
        sbom_digest,
        ddc_ok,
        receipt_digest: sha256(&buf),
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PitrReplayResult {
    pub scrubbed_records: Vec<String>,
    pub post_shred_merkle_root: [u8; 32],
    pub purged_count: usize,
}

fn compute_merkle_root(sorted_records: &[String]) -> [u8; 32] {
    if sorted_records.is_empty() {
        return sha256(b"GIFT-PITR-MERKLE-EMPTY-V1");
    }
    let mut level: Vec<[u8; 32]> = sorted_records
        .iter()
        .map(|rec| {
            let mut buf = Vec::with_capacity(24 + rec.len());
            buf.extend_from_slice(b"GIFT-PITR-LEAF-V1\0");
            buf.extend_from_slice(&(rec.len() as u64).to_le_bytes());
            buf.extend_from_slice(rec.as_bytes());
            sha256(&buf)
        })
        .collect();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        for pair in level.chunks(2) {
            let left = pair[0];
            let right = *pair.get(1).unwrap_or(&left);
            let mut buf = [0u8; 82];
            buf[..18].copy_from_slice(b"GIFT-PITR-NODE-V1\0");
            buf[18..50].copy_from_slice(&left);
            buf[50..82].copy_from_slice(&right);
            next.push(sha256(&buf));
        }
        level = next;
    }
    level[0]
}

fn is_tombstoned(record: &str, tombstones: &BTreeSet<String>) -> bool {
    tombstones.contains(record)
        || record
            .split_once(':')
            .is_some_and(|(prefix, _)| tombstones.contains(prefix))
}

pub fn replay_pitr_scrub(
    records: &[String],
    tombstones: &BTreeSet<String>,
) -> (Vec<String>, [u8; 32]) {
    let mut scrubbed: Vec<String> = records
        .iter()
        .filter(|r| !is_tombstoned(r, tombstones))
        .cloned()
        .collect();
    scrubbed.sort();
    let root = compute_merkle_root(&scrubbed);
    (scrubbed, root)
}

impl PitrReplayResult {
    pub fn from_replay(records: &[String], tombstones: &BTreeSet<String>) -> Self {
        let (scrubbed_records, post_shred_merkle_root) = replay_pitr_scrub(records, tombstones);
        let purged_count = records.len().saturating_sub(scrubbed_records.len());
        Self {
            scrubbed_records,
            post_shred_merkle_root,
            purged_count,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosScenarioOutcome {
    pub scenario: String,
    pub seed: u64,
    pub injected_faults: u64,
    pub recovered: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosSummary {
    pub total_scenarios: usize,
    pub passed_scenarios: usize,
    pub failed_scenarios: usize,
    pub total_injected_faults: u64,
    pub all_recovered: bool,
    pub digest: [u8; 32],
}

impl ChaosSummary {
    pub fn from_outcomes(outcomes: &[ChaosScenarioOutcome]) -> Self {
        let (mut passed, mut failed, mut total_faults) = (0usize, 0usize, 0u64);
        let mut buf = b"GIFT-CHAOS-SUMMARY-V1\0".to_vec();
        for o in outcomes {
            if o.recovered {
                passed += 1;
            } else {
                failed += 1;
            }
            total_faults = total_faults.saturating_add(o.injected_faults);
            push_len_str(&mut buf, &o.scenario);
            buf.extend_from_slice(&o.seed.to_le_bytes());
            buf.extend_from_slice(&o.injected_faults.to_le_bytes());
            buf.push(u8::from(o.recovered));
        }
        Self {
            total_scenarios: outcomes.len(),
            passed_scenarios: passed,
            failed_scenarios: failed,
            total_injected_faults: total_faults,
            all_recovered: failed == 0,
            digest: sha256(&buf),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryMetric {
    pub name: String,
    pub help: String,
    pub value: u64,
    pub labels: BTreeMap<String, String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryExport {
    pub service_name: String,
    pub prometheus_text: String,
    pub otlp_json: String,
}

fn prom_escape_label(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            c => out.push(c),
        }
    }
    out
}

impl TelemetryExport {
    pub fn from_metrics(service_name: &str, metrics: &[TelemetryMetric]) -> Self {
        Self {
            service_name: service_name.to_string(),
            prometheus_text: Self::render_prometheus_text(metrics),
            otlp_json: Self::render_otlp_json(service_name, metrics),
        }
    }

    pub fn render_prometheus_text(metrics: &[TelemetryMetric]) -> String {
        let mut out = String::new();
        for m in metrics {
            let _ = writeln!(out, "# HELP {} {}\n# TYPE {} gauge", m.name, m.help, m.name);
            out.push_str(&m.name);
            if !m.labels.is_empty() {
                let labels: Vec<String> = m
                    .labels
                    .iter()
                    .map(|(k, v)| format!("{k}=\"{}\"", prom_escape_label(v)))
                    .collect();
                let _ = write!(out, "{{{}}}", labels.join(","));
            }
            let _ = writeln!(out, " {}", m.value);
        }
        out
    }

    pub fn render_otlp_json(service_name: &str, metrics: &[TelemetryMetric]) -> String {
        let mut out = format!(
            "{{\n  \"resourceMetrics\": [\n    {{\n      \"resource\": {{\n        \"attributes\": [\n          {{\n            \"key\": \"service.name\",\n            \"value\": {{ \"stringValue\": {} }}\n          }}\n        ]\n      }},\n      \"scopeMetrics\": [\n        {{\n          \"scope\": {{ \"name\": \"gift-ops-core\" }},\n          \"metrics\": [",
            json_escape(service_name),
        );
        for (idx, m) in metrics.iter().enumerate() {
            let attrs: Vec<String> = m
                .labels
                .iter()
                .map(|(k, v)| {
                    format!(
                        "{{ \"key\": {}, \"value\": {{ \"stringValue\": {} }} }}",
                        json_escape(k),
                        json_escape(v)
                    )
                })
                .collect();
            let comma = if idx + 1 < metrics.len() { "," } else { "" };
            let _ = write!(
                out,
                "\n            {{\n              \"name\": {},\n              \"description\": {},\n              \"gauge\": {{\n                \"dataPoints\": [\n                  {{\n                    \"asInt\": {},\n                    \"attributes\": [{}]\n                  }}\n                ]\n              }}\n            }}{comma}",
                json_escape(&m.name),
                json_escape(&m.help),
                json_escape(&m.value.to_string()),
                attrs.join(","),
            );
        }
        if !metrics.is_empty() {
            out.push_str("\n          ");
        }
        out.push_str("]\n        }\n      ]\n    }\n  ]\n}\n");
        out
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalibrationReport {
    pub benchmark_name: String,
    pub sample_count: usize,
    pub min_ns: u64,
    pub p50_ns: u64,
    pub p95_ns: u64,
    pub p99_ns: u64,
    pub max_ns: u64,
    pub mean_ns: u64,
}

fn nearest_rank_percentile(sorted: &[u64], pct: usize) -> u64 {
    let n = sorted.len();
    sorted[n
        .saturating_mul(pct)
        .div_ceil(100)
        .saturating_sub(1)
        .min(n - 1)]
}

impl CalibrationReport {
    pub fn from_samples(benchmark_name: &str, samples_ns: &[u64]) -> Option<Self> {
        if samples_ns.is_empty() {
            return None;
        }
        let mut sorted = samples_ns.to_vec();
        sorted.sort_unstable();
        let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
        Some(Self {
            benchmark_name: benchmark_name.to_string(),
            sample_count: sorted.len(),
            min_ns: sorted[0],
            p50_ns: nearest_rank_percentile(&sorted, 50),
            p95_ns: nearest_rank_percentile(&sorted, 95),
            p99_ns: nearest_rank_percentile(&sorted, 99),
            max_ns: sorted[sorted.len() - 1],
            mean_ns: (sum / (sorted.len() as u128)) as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_resolved() -> BTreeMap<String, PackageSpec> {
        BTreeMap::from([
            (
                "http".to_string(),
                PackageSpec {
                    name: "http".into(),
                    version: SemVer::new(1, 2, 3),
                    source_hash: [0xab; 32],
                    deps: vec![("json".into(), SemVer::new(1, 0, 0))],
                    declared_effects: BTreeSet::from(["port Clock".into(), "port Net".into()]),
                },
            ),
            (
                "json".to_string(),
                PackageSpec {
                    name: "json".into(),
                    version: SemVer::new(1, 0, 0),
                    source_hash: [0xcd; 32],
                    deps: vec![],
                    declared_effects: BTreeSet::new(),
                },
            ),
        ])
    }

    #[test]
    fn spdx_2_3_json_contains_hashes_purls_effects_and_edges() {
        let resolved = sample_resolved();
        let spdx = generate_spdx_json("demo-app", &resolved);
        for s in [
            "\"spdxVersion\": \"SPDX-2.3\"",
            "\"name\": \"demo-app\"",
            "pkg:gift/http@1.2.3",
            "pkg:gift/json@1.0.0",
            "\"gift:declared_effects\": [\"port Clock\", \"port Net\"]",
            "\"relationshipType\": \"DEPENDS_ON\"",
        ] {
            assert!(spdx.contains(s));
        }
        assert!(spdx.contains(&"ab".repeat(32)) && spdx.contains(&"cd".repeat(32)));
        assert_eq!(spdx, generate_spdx_json("demo-app", &resolved));
    }

    #[test]
    fn cyclonedx_1_5_json_contains_hashes_purls_effects_and_dependencies() {
        let resolved = sample_resolved();
        let cdx = generate_cyclonedx_json("demo-app", &resolved);
        for s in [
            "\"bomFormat\": \"CycloneDX\"",
            "\"specVersion\": \"1.5\"",
            "\"purl\": \"pkg:gift/http@1.2.3\"",
            "\"purl\": \"pkg:gift/json@1.0.0\"",
            "\"alg\": \"SHA-256\"",
            "\"name\": \"gift:declared_effects\"",
            "\"value\": \"port Clock,port Net\"",
            "\"dependsOn\": [\"pkg:gift/json@1.0.0\"]",
        ] {
            assert!(cdx.contains(s));
        }
        assert!(cdx.contains(&"ab".repeat(32)));
        assert_eq!(cdx, generate_cyclonedx_json("demo-app", &resolved));
    }

    #[test]
    fn sysroot_manifest_key_is_deterministic_and_sensitive_to_inputs() {
        let m1 = SysrootManifest::new("0.2.0", "x86_64-unknown-linux-gnu", 58);
        assert!(m1.verify_key());
        assert_eq!(
            m1.abi_key,
            compute_sysroot_key("0.2.0", "x86_64-unknown-linux-gnu", 58)
        );
        assert_ne!(
            m1.abi_key,
            compute_sysroot_key("0.2.0", "aarch64-unknown-linux-gnu", 58)
        );
        assert_ne!(
            m1.abi_key,
            compute_sysroot_key("0.2.0", "x86_64-unknown-linux-gnu", 59)
        );
    }

    #[test]
    fn publish_receipt_binds_all_fields_and_gates_on_ddc() {
        let (lock, sbom) = (sha256(b"lock"), sha256(b"sbom"));
        let ok = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, true);
        let bad = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, false);
        assert!(ok.is_publishable() && !bad.is_publishable());
        assert_ne!(ok.receipt_digest, bad.receipt_digest);
    }

    #[test]
    fn pitr_scrub_replay_purges_tombstones_sorts_and_computes_merkle_root() {
        let records = ["u3:order-9", "u1:order-1", "u2:order-5", "u2"].map(String::from);
        let tombstones = BTreeSet::from(["u2".to_string()]);
        let (scrubbed, root) = replay_pitr_scrub(&records, &tombstones);
        assert_eq!(
            scrubbed,
            vec!["u1:order-1".to_string(), "u3:order-9".to_string()]
        );
        let res = PitrReplayResult::from_replay(&records, &tombstones);
        assert_eq!(
            (
                res.scrubbed_records,
                res.post_shred_merkle_root,
                res.purged_count
            ),
            (scrubbed, root, 2)
        );
        let (empty, empty_root) = replay_pitr_scrub(&["u2".to_string()], &tombstones);
        assert!(empty.is_empty() && empty_root != root);
    }

    #[test]
    fn chaos_summary_aggregates_outcomes_and_faults() {
        let outcomes = [
            ChaosScenarioOutcome {
                scenario: "disk-full".into(),
                seed: 42,
                injected_faults: 3,
                recovered: true,
            },
            ChaosScenarioOutcome {
                scenario: "net-partition".into(),
                seed: 99,
                injected_faults: 5,
                recovered: false,
            },
        ];
        let s = ChaosSummary::from_outcomes(&outcomes);
        assert_eq!(
            (
                s.total_scenarios,
                s.passed_scenarios,
                s.failed_scenarios,
                s.total_injected_faults,
                s.all_recovered
            ),
            (2, 1, 1, 8, false)
        );
    }

    #[test]
    fn telemetry_export_renders_prometheus_and_otlp_json() {
        let metrics = [TelemetryMetric {
            name: "gift_vm_steps_total".into(),
            help: "Total VM steps executed".into(),
            value: 1024,
            labels: BTreeMap::from([("lane".into(), "reference-vm".into())]),
        }];
        let e = TelemetryExport::from_metrics("gift-ops", &metrics);
        assert!(e.prometheus_text.contains("# HELP gift_vm_steps_total"));
        assert!(
            e.prometheus_text
                .contains("# TYPE gift_vm_steps_total gauge")
        );
        assert!(
            e.prometheus_text
                .contains("gift_vm_steps_total{lane=\"reference-vm\"} 1024")
        );
        assert!(
            e.otlp_json.contains("\"resourceMetrics\"")
                && e.otlp_json.contains("\"stringValue\": \"gift-ops\"")
                && e.otlp_json.contains("\"asInt\": \"1024\"")
        );
    }

    #[test]
    fn calibration_report_computes_p50_p95_p99_ns() {
        assert!(CalibrationReport::from_samples("empty", &[]).is_none());
        let samples: Vec<u64> = (1..=100).rev().collect();
        let r = CalibrationReport::from_samples("verify_step", &samples).unwrap();
        assert_eq!(r.benchmark_name, "verify_step");
        assert_eq!(
            (
                r.sample_count,
                r.min_ns,
                r.p50_ns,
                r.p95_ns,
                r.p99_ns,
                r.max_ns,
                r.mean_ns
            ),
            (100, 1, 50, 95, 99, 100, 50)
        );
    }
}
