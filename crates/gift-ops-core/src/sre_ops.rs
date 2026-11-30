//! Day-2 SRE operations: zero-dependency SPDX 2.3 and CycloneDX 1.5 SBOM generation,
//! ABI-keyed offline sysroot manifests, signed publish receipts, GDPR PITR scrub replay
//! with post-shred SHA-256 Merkle root, deterministic chaos summaries, Prometheus/OTLP
//! telemetry export, and latency calibration reports.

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

fn sanitize_spdx_id(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() || ch == '.' || ch == '-' {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    if out.is_empty() {
        out.push_str("unnamed");
    }
    out
}

fn gift_purl(name: &str, version: SemVer) -> String {
    format!("pkg:gift/{name}@{version}")
}

/// Generate a deterministic, zero-dependency SPDX 2.3 JSON SBOM containing SHA-256 checksums,
/// `pkg:gift/<name>@<ver>` PURLs, `gift:declared_effects`, and dependency relationships.
pub fn generate_spdx_json(root_name: &str, resolved: &BTreeMap<String, PackageSpec>) -> String {
    let mut ns_seed = Vec::new();
    ns_seed.extend_from_slice(b"GIFT-SPDX-2.3\0");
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

    let mut out = String::new();
    out.push_str("{\n");
    let _ = writeln!(out, "  \"spdxVersion\": \"SPDX-2.3\",");
    let _ = writeln!(out, "  \"dataLicense\": \"CC0-1.0\",");
    let _ = writeln!(out, "  \"SPDXID\": \"SPDXRef-DOCUMENT\",");
    let _ = writeln!(out, "  \"name\": {},", json_escape(root_name));
    let _ = writeln!(out, "  \"documentNamespace\": {},", json_escape(&namespace));
    out.push_str("  \"creationInfo\": {\n");
    out.push_str("    \"creators\": [\"Tool: gift-ops-core-0.2.0\"]\n");
    out.push_str("  },\n");
    out.push_str("  \"packages\": [");

    let pkg_count = resolved.len();
    for (idx, (name, pkg)) in resolved.iter().enumerate() {
        let spdx_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(name));
        let ver_str = pkg.version.to_string();
        let purl = gift_purl(&pkg.name, pkg.version);
        let sha_hex = hex_encode(&pkg.source_hash);

        out.push_str("\n    {\n");
        let _ = writeln!(out, "      \"SPDXID\": {},", json_escape(&spdx_id));
        let _ = writeln!(out, "      \"name\": {},", json_escape(&pkg.name));
        let _ = writeln!(out, "      \"versionInfo\": {},", json_escape(&ver_str));
        out.push_str("      \"downloadLocation\": \"NOASSERTION\",\n");
        out.push_str("      \"checksums\": [\n");
        out.push_str("        {\n");
        out.push_str("          \"algorithm\": \"SHA256\",\n");
        let _ = writeln!(out, "          \"checksumValue\": {}", json_escape(&sha_hex));
        out.push_str("        }\n");
        out.push_str("      ],\n");
        out.push_str("      \"externalRefs\": [\n");
        out.push_str("        {\n");
        out.push_str("          \"referenceCategory\": \"PACKAGE-MANAGER\",\n");
        out.push_str("          \"referenceType\": \"purl\",\n");
        let _ = writeln!(out, "          \"referenceLocator\": {}", json_escape(&purl));
        out.push_str("        }\n");
        out.push_str("      ],\n");

        out.push_str("      \"gift:declared_effects\": [");
        for (e_idx, eff) in pkg.declared_effects.iter().enumerate() {
            if e_idx > 0 {
                out.push_str(", ");
            }
            out.push_str(&json_escape(eff));
        }
        out.push_str("]\n");
        out.push_str("    }");
        if idx + 1 < pkg_count {
            out.push(',');
        }
    }

    if pkg_count > 0 {
        out.push_str("\n  ");
    }
    out.push_str("],\n");

    // Relationships: DESCRIBES + sorted DEPENDS_ON edges.
    let mut relationships: Vec<(String, &'static str, String)> = Vec::new();
    for (name, pkg) in resolved {
        let pkg_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(name));
        relationships.push(("SPDXRef-DOCUMENT".to_string(), "DESCRIBES", pkg_id.clone()));

        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        for (dep_name, _) in &sorted_deps {
            if resolved.contains_key(dep_name) {
                let dep_id = format!("SPDXRef-Package-{}", sanitize_spdx_id(dep_name));
                relationships.push((pkg_id.clone(), "DEPENDS_ON", dep_id));
            }
        }
    }

    out.push_str("  \"relationships\": [");
    let rel_count = relationships.len();
    for (idx, (elem, rel_type, related)) in relationships.iter().enumerate() {
        out.push_str("\n    {\n");
        let _ = writeln!(out, "      \"spdxElementId\": {},", json_escape(elem));
        let _ = writeln!(out, "      \"relationshipType\": {},", json_escape(rel_type));
        let _ = writeln!(out, "      \"relatedSpdxElement\": {}", json_escape(related));
        out.push_str("    }");
        if idx + 1 < rel_count {
            out.push(',');
        }
    }
    if rel_count > 0 {
        out.push_str("\n  ");
    }
    out.push_str("]\n}\n");
    out
}

/// Generate a deterministic, zero-dependency CycloneDX 1.5 JSON SBOM containing SHA-256 hashes,
/// `pkg:gift/<name>@<ver>` PURLs, `gift:declared_effects` properties, and dependency graph.
pub fn generate_cyclonedx_json(root_name: &str, resolved: &BTreeMap<String, PackageSpec>) -> String {
    let root_ref = format!("pkg:gift/{root_name}");
    let mut out = String::new();
    out.push_str("{\n");
    out.push_str("  \"bomFormat\": \"CycloneDX\",\n");
    out.push_str("  \"specVersion\": \"1.5\",\n");
    out.push_str("  \"version\": 1,\n");
    out.push_str("  \"metadata\": {\n");
    out.push_str("    \"component\": {\n");
    out.push_str("      \"type\": \"application\",\n");
    let _ = writeln!(out, "      \"bom-ref\": {},", json_escape(&root_ref));
    let _ = writeln!(out, "      \"name\": {}", json_escape(root_name));
    out.push_str("    }\n");
    out.push_str("  },\n");
    out.push_str("  \"components\": [");

    let pkg_count = resolved.len();
    for (idx, pkg) in resolved.values().enumerate() {
        let ver_str = pkg.version.to_string();
        let purl = gift_purl(&pkg.name, pkg.version);
        let sha_hex = hex_encode(&pkg.source_hash);
        let effects_joined: String = pkg
            .declared_effects
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(",");

        out.push_str("\n    {\n");
        out.push_str("      \"type\": \"library\",\n");
        let _ = writeln!(out, "      \"bom-ref\": {},", json_escape(&purl));
        let _ = writeln!(out, "      \"name\": {},", json_escape(&pkg.name));
        let _ = writeln!(out, "      \"version\": {},", json_escape(&ver_str));
        let _ = writeln!(out, "      \"purl\": {},", json_escape(&purl));
        out.push_str("      \"hashes\": [\n");
        out.push_str("        {\n");
        out.push_str("          \"alg\": \"SHA-256\",\n");
        let _ = writeln!(out, "          \"content\": {}", json_escape(&sha_hex));
        out.push_str("        }\n");
        out.push_str("      ],\n");
        out.push_str("      \"properties\": [\n");
        out.push_str("        {\n");
        out.push_str("          \"name\": \"gift:declared_effects\",\n");
        let _ = writeln!(out, "          \"value\": {}", json_escape(&effects_joined));
        out.push_str("        }\n");
        out.push_str("      ]\n");
        out.push_str("    }");
        if idx + 1 < pkg_count {
            out.push(',');
        }
    }

    if pkg_count > 0 {
        out.push_str("\n  ");
    }
    out.push_str("],\n");

    out.push_str("  \"dependencies\": [");
    for (idx, pkg) in resolved.values().enumerate() {
        let purl = gift_purl(&pkg.name, pkg.version);
        let mut dep_purls: Vec<String> = Vec::new();
        let mut sorted_deps = pkg.deps.clone();
        sorted_deps.sort();
        for (dep_name, _) in &sorted_deps {
            if let Some(dep_pkg) = resolved.get(dep_name) {
                dep_purls.push(gift_purl(&dep_pkg.name, dep_pkg.version));
            }
        }
        dep_purls.sort();
        dep_purls.dedup();

        out.push_str("\n    {\n");
        let _ = writeln!(out, "      \"ref\": {},", json_escape(&purl));
        out.push_str("      \"dependsOn\": [");
        for (d_idx, dep_purl) in dep_purls.iter().enumerate() {
            if d_idx > 0 {
                out.push_str(", ");
            }
            out.push_str(&json_escape(dep_purl));
        }
        out.push_str("]\n");
        out.push_str("    }");
        if idx + 1 < pkg_count {
            out.push(',');
        }
    }
    if pkg_count > 0 {
        out.push_str("\n  ");
    }
    out.push_str("]\n}\n");
    out
}

/// Offline ABI-keyed sysroot manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysrootManifest {
    pub version: String,
    pub target: String,
    pub std_count: usize,
    pub abi_key: [u8; 32],
}

/// Compute a deterministic SHA-256 ABI key for an offline Gift sysroot.
pub fn compute_sysroot_key(version: &str, target: &str, std_count: usize) -> [u8; 32] {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GIFT-SYSROOT-V1\0");
    buf.extend_from_slice(&(version.len() as u64).to_le_bytes());
    buf.extend_from_slice(version.as_bytes());
    buf.push(0);
    buf.extend_from_slice(&(target.len() as u64).to_le_bytes());
    buf.extend_from_slice(target.as_bytes());
    buf.push(0);
    buf.extend_from_slice(&(std_count as u64).to_le_bytes());
    sha256(&buf)
}

impl SysrootManifest {
    pub fn new(version: impl Into<String>, target: impl Into<String>, std_count: usize) -> Self {
        let version = version.into();
        let target = target.into();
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

/// Content-addressed publish receipt binding package identity, lockfile digest, SBOM digest,
/// and 6-way DDC verification status.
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

/// Build a deterministic `PublishReceipt` with a domain-separated SHA-256 receipt digest.
pub fn build_publish_receipt(
    pkg_name: &str,
    version: SemVer,
    lock_digest: [u8; 32],
    sbom_digest: [u8; 32],
    ddc_ok: bool,
) -> PublishReceipt {
    let mut buf = Vec::new();
    buf.extend_from_slice(b"GIFT-PUBLISH-RECEIPT-V1\0");
    buf.extend_from_slice(&(pkg_name.len() as u64).to_le_bytes());
    buf.extend_from_slice(pkg_name.as_bytes());
    buf.push(0);
    buf.extend_from_slice(&version.major.to_le_bytes());
    buf.extend_from_slice(&version.minor.to_le_bytes());
    buf.extend_from_slice(&version.patch.to_le_bytes());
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

/// Result of a GDPR-compliant Point-In-Time Recovery (PITR) scrub replay.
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
        let mut i = 0;
        while i < level.len() {
            let left = level[i];
            let right = if i + 1 < level.len() {
                level[i + 1]
            } else {
                left
            };
            let mut buf = [0u8; 18 + 64];
            buf[..18].copy_from_slice(b"GIFT-PITR-NODE-V1\0");
            buf[18..50].copy_from_slice(&left);
            buf[50..82].copy_from_slice(&right);
            next.push(sha256(&buf));
            i += 2;
        }
        level = next;
    }

    level[0]
}

fn is_tombstoned(record: &str, tombstones: &BTreeSet<String>) -> bool {
    if tombstones.contains(record) {
        return true;
    }
    if let Some((subject_prefix, _)) = record.split_once(':') {
        return tombstones.contains(subject_prefix);
    }
    false
}

/// Replay PITR records against GDPR shred tombstones, returning sorted surviving records
/// and their post-shred SHA-256 Merkle root.
pub fn replay_pitr_scrub(
    records: &[String],
    tombstones: &BTreeSet<String>,
) -> (Vec<String>, [u8; 32]) {
    let mut scrubbed: Vec<String> = records
        .iter()
        .filter(|rec| !is_tombstoned(rec, tombstones))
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

/// Outcome of a single deterministic chaos fault-injection scenario.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChaosScenarioOutcome {
    pub scenario: String,
    pub seed: u64,
    pub injected_faults: u64,
    pub recovered: bool,
}

/// Aggregated deterministic chaos-testing summary.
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
        let mut passed = 0usize;
        let mut failed = 0usize;
        let mut total_faults = 0u64;
        let mut buf = Vec::new();
        buf.extend_from_slice(b"GIFT-CHAOS-SUMMARY-V1\0");

        for o in outcomes {
            if o.recovered {
                passed += 1;
            } else {
                failed += 1;
            }
            total_faults = total_faults.saturating_add(o.injected_faults);
            buf.extend_from_slice(&(o.scenario.len() as u64).to_le_bytes());
            buf.extend_from_slice(o.scenario.as_bytes());
            buf.push(0);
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

/// Single structured observability metric sample.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TelemetryMetric {
    pub name: String,
    pub help: String,
    pub value: u64,
    pub labels: BTreeMap<String, String>,
}

/// Structured telemetry export in both Prometheus text exposition format and OTLP JSON.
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
            let _ = writeln!(out, "# HELP {} {}", m.name, m.help);
            let _ = writeln!(out, "# TYPE {} gauge", m.name);
            out.push_str(&m.name);
            if !m.labels.is_empty() {
                out.push('{');
                for (idx, (k, v)) in m.labels.iter().enumerate() {
                    if idx > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{k}=\"{}\"", prom_escape_label(v));
                }
                out.push('}');
            }
            let _ = writeln!(out, " {}", m.value);
        }
        out
    }

    pub fn render_otlp_json(service_name: &str, metrics: &[TelemetryMetric]) -> String {
        let mut out = String::new();
        out.push_str("{\n");
        out.push_str("  \"resourceMetrics\": [\n");
        out.push_str("    {\n");
        out.push_str("      \"resource\": {\n");
        out.push_str("        \"attributes\": [\n");
        out.push_str("          {\n");
        out.push_str("            \"key\": \"service.name\",\n");
        let _ = writeln!(
            out,
            "            \"value\": {{ \"stringValue\": {} }}",
            json_escape(service_name)
        );
        out.push_str("          }\n");
        out.push_str("        ]\n");
        out.push_str("      },\n");
        out.push_str("      \"scopeMetrics\": [\n");
        out.push_str("        {\n");
        out.push_str("          \"scope\": { \"name\": \"gift-ops-core\" },\n");
        out.push_str("          \"metrics\": [");

        let count = metrics.len();
        for (idx, m) in metrics.iter().enumerate() {
            out.push_str("\n            {\n");
            let _ = writeln!(out, "              \"name\": {},", json_escape(&m.name));
            let _ = writeln!(
                out,
                "              \"description\": {},",
                json_escape(&m.help)
            );
            out.push_str("              \"gauge\": {\n");
            out.push_str("                \"dataPoints\": [\n");
            out.push_str("                  {\n");
            let _ = writeln!(
                out,
                "                    \"asInt\": {},",
                json_escape(&m.value.to_string())
            );
            out.push_str("                    \"attributes\": [");
            for (l_idx, (k, v)) in m.labels.iter().enumerate() {
                if l_idx > 0 {
                    out.push(',');
                }
                let _ = write!(
                    out,
                    "{{ \"key\": {}, \"value\": {{ \"stringValue\": {} }} }}",
                    json_escape(k),
                    json_escape(v)
                );
            }
            out.push_str("]\n");
            out.push_str("                  }\n");
            out.push_str("                ]\n");
            out.push_str("              }\n");
            out.push_str("            }");
            if idx + 1 < count {
                out.push(',');
            }
        }

        if count > 0 {
            out.push_str("\n          ");
        }
        out.push_str("]\n");
        out.push_str("        }\n");
        out.push_str("      ]\n");
        out.push_str("    }\n");
        out.push_str("  ]\n");
        out.push_str("}\n");
        out
    }
}

/// Latency calibration report with nearest-rank p50 / p95 / p99 nanosecond summaries.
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
    let rank = (n.saturating_mul(pct)).div_ceil(100);
    let idx = rank.saturating_sub(1).min(n - 1);
    sorted[idx]
}

impl CalibrationReport {
    /// Compute p50 / p95 / p99 nanosecond summary from latency samples.
    /// Returns `None` if `samples_ns` is empty.
    pub fn from_samples(benchmark_name: &str, samples_ns: &[u64]) -> Option<Self> {
        if samples_ns.is_empty() {
            return None;
        }
        let mut sorted = samples_ns.to_vec();
        sorted.sort_unstable();
        let sum: u128 = sorted.iter().map(|&v| u128::from(v)).sum();
        let mean_ns = (sum / (sorted.len() as u128)) as u64;

        Some(Self {
            benchmark_name: benchmark_name.to_string(),
            sample_count: sorted.len(),
            min_ns: sorted[0],
            p50_ns: nearest_rank_percentile(&sorted, 50),
            p95_ns: nearest_rank_percentile(&sorted, 95),
            p99_ns: nearest_rank_percentile(&sorted, 99),
            max_ns: sorted[sorted.len() - 1],
            mean_ns,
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
                    name: "http".to_string(),
                    version: SemVer::new(1, 2, 3),
                    source_hash: [0xab; 32],
                    deps: vec![("json".to_string(), SemVer::new(1, 0, 0))],
                    declared_effects: BTreeSet::from([
                        "port Clock".to_string(),
                        "port Net".to_string(),
                    ]),
                },
            ),
            (
                "json".to_string(),
                PackageSpec {
                    name: "json".to_string(),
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
        assert!(spdx.contains("\"spdxVersion\": \"SPDX-2.3\""));
        assert!(spdx.contains("\"name\": \"demo-app\""));
        assert!(spdx.contains("pkg:gift/http@1.2.3"));
        assert!(spdx.contains("pkg:gift/json@1.0.0"));
        assert!(spdx.contains(&"ab".repeat(32)));
        assert!(spdx.contains(&"cd".repeat(32)));
        assert!(spdx.contains("\"gift:declared_effects\": [\"port Clock\", \"port Net\"]"));
        assert!(spdx.contains("\"relationshipType\": \"DEPENDS_ON\""));
        assert_eq!(spdx, generate_spdx_json("demo-app", &resolved));
    }

    #[test]
    fn cyclonedx_1_5_json_contains_hashes_purls_effects_and_dependencies() {
        let resolved = sample_resolved();
        let cdx = generate_cyclonedx_json("demo-app", &resolved);
        assert!(cdx.contains("\"bomFormat\": \"CycloneDX\""));
        assert!(cdx.contains("\"specVersion\": \"1.5\""));
        assert!(cdx.contains("\"purl\": \"pkg:gift/http@1.2.3\""));
        assert!(cdx.contains("\"purl\": \"pkg:gift/json@1.0.0\""));
        assert!(cdx.contains("\"alg\": \"SHA-256\""));
        assert!(cdx.contains(&"ab".repeat(32)));
        assert!(cdx.contains("\"name\": \"gift:declared_effects\""));
        assert!(cdx.contains("\"value\": \"port Clock,port Net\""));
        assert!(cdx.contains("\"dependsOn\": [\"pkg:gift/json@1.0.0\"]"));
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
        let lock = sha256(b"lock");
        let sbom = sha256(b"sbom");
        let ok_receipt = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, true);
        let bad_receipt = build_publish_receipt("http", SemVer::new(1, 2, 3), lock, sbom, false);
        assert!(ok_receipt.is_publishable());
        assert!(!bad_receipt.is_publishable());
        assert_ne!(ok_receipt.receipt_digest, bad_receipt.receipt_digest);
    }

    #[test]
    fn pitr_scrub_replay_purges_tombstones_sorts_and_computes_merkle_root() {
        let records = vec![
            "u3:order-9".to_string(),
            "u1:order-1".to_string(),
            "u2:order-5".to_string(),
            "u2".to_string(),
        ];
        let tombstones = BTreeSet::from(["u2".to_string()]);
        let (scrubbed, root) = replay_pitr_scrub(&records, &tombstones);
        assert_eq!(
            scrubbed,
            vec!["u1:order-1".to_string(), "u3:order-9".to_string()]
        );

        let res = PitrReplayResult::from_replay(&records, &tombstones);
        assert_eq!(res.scrubbed_records, scrubbed);
        assert_eq!(res.post_shred_merkle_root, root);
        assert_eq!(res.purged_count, 2);

        // Empty post-shred set still yields a deterministic non-zero Merkle root.
        let (empty, empty_root) = replay_pitr_scrub(
            &["u2".to_string()],
            &BTreeSet::from(["u2".to_string()]),
        );
        assert!(empty.is_empty());
        assert_ne!(empty_root, root);
    }

    #[test]
    fn chaos_summary_aggregates_outcomes_and_faults() {
        let outcomes = vec![
            ChaosScenarioOutcome {
                scenario: "disk-full".to_string(),
                seed: 42,
                injected_faults: 3,
                recovered: true,
            },
            ChaosScenarioOutcome {
                scenario: "net-partition".to_string(),
                seed: 99,
                injected_faults: 5,
                recovered: false,
            },
        ];
        let summary = ChaosSummary::from_outcomes(&outcomes);
        assert_eq!(summary.total_scenarios, 2);
        assert_eq!(summary.passed_scenarios, 1);
        assert_eq!(summary.failed_scenarios, 1);
        assert_eq!(summary.total_injected_faults, 8);
        assert!(!summary.all_recovered);
    }

    #[test]
    fn telemetry_export_renders_prometheus_and_otlp_json() {
        let metrics = vec![TelemetryMetric {
            name: "gift_vm_steps_total".to_string(),
            help: "Total VM steps executed".to_string(),
            value: 1024,
            labels: BTreeMap::from([("lane".to_string(), "reference-vm".to_string())]),
        }];
        let export = TelemetryExport::from_metrics("gift-ops", &metrics);
        assert!(export.prometheus_text.contains("# HELP gift_vm_steps_total"));
        assert!(export.prometheus_text.contains("# TYPE gift_vm_steps_total gauge"));
        assert!(
            export
                .prometheus_text
                .contains("gift_vm_steps_total{lane=\"reference-vm\"} 1024")
        );
        assert!(export.otlp_json.contains("\"resourceMetrics\""));
        assert!(export.otlp_json.contains("\"stringValue\": \"gift-ops\""));
        assert!(export.otlp_json.contains("\"asInt\": \"1024\""));
    }

    #[test]
    fn calibration_report_computes_p50_p95_p99_ns() {
        assert!(CalibrationReport::from_samples("empty", &[]).is_none());

        let samples: Vec<u64> = (1..=100).rev().collect();
        let report = CalibrationReport::from_samples("verify_step", &samples).unwrap();
        assert_eq!(report.benchmark_name, "verify_step");
        assert_eq!(report.sample_count, 100);
        assert_eq!(report.min_ns, 1);
        assert_eq!(report.p50_ns, 50);
        assert_eq!(report.p95_ns, 95);
        assert_eq!(report.p99_ns, 99);
        assert_eq!(report.max_ns, 100);
        assert_eq!(report.mean_ns, 50);
    }
}
