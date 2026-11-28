// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(OPS-ZERO-OPS-DEPLOY-GEN)

//! Wave Horizon Track 9: Zero-Ops Deployment Manifest, Distroless Container &
//! Bounded-Cardinality Alert Synthesizer (`@spec(OPS-ZERO-OPS-DEPLOY-GEN)`).
//!
//! Eliminates manual DevOps boilerplate by synthesizing production deployment
//! artifacts directly from a typed Gift [`ServiceDeploySpec`]:
//!
//!
//!   **Minimal Non-Root `Containerfile`**: Built on
//!    `gcr.io/distroless/static-debian12:nonroot`, read-only root filesystem,
//!    zero shell, explicit non-root UID/GID (`65532`), and exec-form
//!    `ENTRYPOINT`.
//!
//!   **Hardened Kubernetes `Deployment` YAML**: Enforces `/healthz` liveness
//!    and `/readyz` readiness probes, `terminationGracePeriodSeconds` aligned
//!    strictly to `drain_deadline_secs + 5`, `readOnlyRootFilesystem: true`,
//!    `runAsNonRoot: true`, `allowPrivilegeEscalation: false`, dropped `ALL`
//!    Linux capabilities, and exact Guaranteed-QoS CPU/memory limits.
//!
//!   **Bounded-Cardinality Prometheus Alert Rules YAML**: Statically validates
//!    every declared metric identifier, rejects high-cardinality label/metric
//!    tokens, and emits alert rules bound exclusively to the service's
//!    verified bounded-cardinality metric set.
//!
//! All synthesis is deterministic, integer-only, and uses ordered collections
//! (`BTreeMap` / `BTreeSet`) with canonical SHA-256 bundle hashing.

const BUF_CAP_2K: usize = 2_048;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Canonical distroless non-root static base image (zero shell, minimal TCB).
pub const DISTROLESS_BASE_IMAGE: &str = "gcr.io/distroless/static-debian12:nonroot";

/// Standard distroless `nonroot` user and group numeric identifier.
pub const NONROOT_UID_GID: u32 = 65_532;

/// Fixed safety buffer (in seconds) added to `drain_deadline_secs` for
/// Kubernetes `terminationGracePeriodSeconds`.
pub const GRACE_PERIOD_BUFFER_SECS: u32 = 5;

/// Canonical HTTP liveness probe path.
pub const LIVENESS_PATH: &str = "/healthz";

/// Canonical HTTP readiness probe path.
pub const READINESS_PATH: &str = "/readyz";

/// Minimum allowed non-root listening port (avoids `CAP_NET_BIND_SERVICE`).
pub const MIN_NONROOT_HTTP_PORT: u16 = 1_024;

/// Minimum allowed graceful drain deadline in seconds.
pub const MIN_DRAIN_DEADLINE_SECS: u32 = 1;

/// Maximum allowed graceful drain deadline in seconds (1 hour ceiling).
pub const MAX_DRAIN_DEADLINE_SECS: u32 = 3_600;

/// Minimum allowed container memory limit in MiB.
pub const MIN_MEMORY_MIB: u32 = 16;

/// Maximum allowed container memory limit in MiB (1 TiB sanity ceiling).
pub const MAX_MEMORY_MIB: u32 = 1_048_576;

/// Minimum allowed container CPU limit in millicores.
pub const MIN_CPU_MILLICORES: u32 = 50;

/// Maximum allowed container CPU limit in millicores (256 vCPUs ceiling).
pub const MAX_CPU_MILLICORES: u32 = 256_000;

/// Maximum number of bounded-cardinality metrics permitted per service spec.
pub const MAX_BOUNDED_METRICS_PER_SERVICE: usize = 64;

/// Domain-separation prefix for canonical SHA-256 digests of [`ZeroOpsBundle`].
pub const ZERO_OPS_BUNDLE_DOMAIN: &[u8] = b"gift.ops.zero_ops_deploy_gen.v1\0";

/// Substring tokens forbidden in bounded-cardinality metric names because they
/// indicate unbounded per-entity or per-request cardinality explosion.
pub const FORBIDDEN_HIGH_CARDINALITY_TOKENS: &[&str] = &[
    "user_id",
    "request_id",
    "trace_id",
    "span_id",
    "session_id",
    "account_id",
    "tenant_uuid",
    "uuid",
    "email",
    "client_ip",
    "pod_ip",
    "ip_address",
    "raw_path",
    "query_string",
];

/// Typed Gift service deployment manifest used to synthesize zero-ops
/// production artifacts without manual DevOps boilerplate.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ServiceDeploySpec {
    /// Kubernetes DNS-1123 service name (lowercase alphanumeric and `-`).
    pub service_name: String,
    /// Compiled static binary filename placed inside `/usr/local/bin/`.
    pub binary_name: String,
    /// Non-root HTTP listener port (`>= 1024`).
    pub http_port: u16,
    /// Application graceful drain deadline in seconds.
    pub drain_deadline_secs: u32,
    /// Exact container memory limit (and Guaranteed-QoS request) in MiB.
    pub max_memory_mib: u32,
    /// Exact container CPU limit (and Guaranteed-QoS request) in millicores.
    pub max_cpu_millicores: u32,
    /// Statically-verified bounded-cardinality Prometheus metric names.
    pub bounded_metrics: Vec<String>,
}

/// Deterministic alert classification derived from a verified bounded metric.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MetricAlertKind {
    /// Counter tracking errors or failures (`*_errors_total`, `*_failures_total`).
    ErrorCounter,
    /// Counter tracking drops, rejections, or backpressure (`*_dropped_total`, `*_rejected_total`).
    SaturationCounter,
    /// Histogram bucket series tracking latency or duration (`*_bucket`).
    LatencyHistogram,
    /// General bounded gauge or counter monitored for absence / liveness.
    ServiceGauge,
}

/// Structured representation of a single synthesized Prometheus alert rule.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct AlertRuleSpec {
    /// PascalCase Prometheus alert identifier.
    pub alert_name: String,
    /// Exact bounded-cardinality metric bound by this rule.
    pub metric_name: String,
    /// Classification used to synthesize the alert expression.
    pub kind: MetricAlertKind,
    /// Integer-only PromQL expression referencing only `metric_name`.
    pub expr: String,
    /// Alert pending duration (e.g. `"2m"` or `"5m"`).
    pub for_duration: String,
    /// Alert severity label (`"critical"` or `"warning"`).
    pub severity: String,
    /// Human-readable alert summary annotation.
    pub summary: String,
}

/// Complete synthesized Zero-Ops deployment artifact bundle for a Gift service.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ZeroOpsBundle {
    /// Validated service name.
    pub service_name: String,
    /// Computed Kubernetes `terminationGracePeriodSeconds` (`drain_deadline_secs + 5`).
    pub termination_grace_period_secs: u32,
    /// Minimal non-root distroless `Containerfile` with zero shell.
    pub containerfile: String,
    /// Hardened Kubernetes `Deployment` manifest YAML.
    pub k8s_deployment_yaml: String,
    /// Bounded-cardinality Prometheus alert rules YAML.
    pub prometheus_alerts_yaml: String,
    /// Deduplicated, sorted set of statically-verified bounded metrics.
    pub verified_metrics: BTreeSet<String>,
    /// Canonical lowercase hex SHA-256 digest of the entire bundle.
    pub bundle_sha256: String,
}

impl ZeroOpsBundle {
    /// Returns a deterministic relative-path-to-content map suitable for
    /// writing the synthesized zero-ops artifacts to a deployment directory.
    pub fn artifact_files(&self) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        files.insert("Containerfile".to_owned(), self.containerfile.clone());
        files.insert(
            format!("k8s/{}-deployment.yaml", self.service_name),
            self.k8s_deployment_yaml.clone(),
        );
        files.insert(
            format!("monitoring/{}-alerts.yaml", self.service_name),
            self.prometheus_alerts_yaml.clone(),
        );
        files
    }
}

/// Validates a Kubernetes DNS-1123 label (`1..=63` lowercase ASCII
/// alphanumeric chars or `-`, starting and ending with alphanumeric).
pub fn is_valid_dns_label(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 63 {
        return false;
    }
    let first = bytes[0];
    let last = bytes[bytes.len() - 1];
    if !(first.is_ascii_lowercase() || first.is_ascii_digit()) {
        return false;
    }
    if !(last.is_ascii_lowercase() || last.is_ascii_digit()) {
        return false;
    }
    for &b in bytes {
        if !(b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') {
            return false;
        }
    }
    true
}

/// Validates a safe static binary filename (`1..=64` ASCII alphanumeric, `-`,
/// or `_`, starting with ASCII alphanumeric, zero path separators).
pub fn is_valid_binary_name(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > 64 {
        return false;
    }
    if !bytes[0].is_ascii_alphanumeric() {
        return false;
    }
    for &b in bytes {
        if !(b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            return false;
        }
    }
    true
}

/// Validates a Prometheus metric identifier (`[a-zA-Z_:][a-zA-Z0-9_:]*`) and
/// rejects any high-cardinality token listed in
/// [`FORBIDDEN_HIGH_CARDINALITY_TOKENS`].
pub fn validate_bounded_metric_name(metric: &str) -> Result<(), String> {
    let bytes = metric.as_bytes();
    if bytes.is_empty() || bytes.len() > 128 {
        return Err(format!(
            "bounded metric name '{}' must be 1..=128 ASCII characters",
            metric
        ));
    }
    let first = bytes[0];
    if !(first.is_ascii_alphabetic() || first == b'_' || first == b':') {
        return Err(format!(
            "bounded metric '{}' must start with [a-zA-Z_:]",
            metric
        ));
    }
    for &b in bytes {
        if !(b.is_ascii_alphanumeric() || b == b'_' || b == b':') {
            return Err(format!(
                "bounded metric '{}' contains invalid character '{}'",
                metric, b as char
            ));
        }
    }
    let lower = metric.to_ascii_lowercase();
    for &forbidden in FORBIDDEN_HIGH_CARDINALITY_TOKENS {
        if lower.contains(forbidden) {
            return Err(format!(
                "bounded metric '{}' rejected: contains unbounded cardinality token '{}'",
                metric, forbidden
            ));
        }
    }
    Ok(())
}

/// Validates a [`ServiceDeploySpec`] and returns its deduplicated, sorted set
/// of verified bounded-cardinality metrics.
pub fn validate_deploy_spec(spec: &ServiceDeploySpec) -> Result<BTreeSet<String>, String> {
    if !is_valid_dns_label(&spec.service_name) {
        return Err(format!(
            "invalid service_name '{}': must be a DNS-1123 lowercase label (1..=63 chars)",
            spec.service_name
        ));
    }
    if !is_valid_binary_name(&spec.binary_name) {
        return Err(format!(
            "invalid binary_name '{}': must be 1..=64 safe filename chars [A-Za-z0-9_-]",
            spec.binary_name
        ));
    }
    if spec.http_port < MIN_NONROOT_HTTP_PORT {
        return Err(format!(
            "invalid http_port {}: non-root distroless containers require port >= {}",
            spec.http_port, MIN_NONROOT_HTTP_PORT
        ));
    }
    if spec.drain_deadline_secs < MIN_DRAIN_DEADLINE_SECS
        || spec.drain_deadline_secs > MAX_DRAIN_DEADLINE_SECS
    {
        return Err(format!(
            "invalid drain_deadline_secs {}: must be in {}..={}",
            spec.drain_deadline_secs, MIN_DRAIN_DEADLINE_SECS, MAX_DRAIN_DEADLINE_SECS
        ));
    }
    if spec
        .drain_deadline_secs
        .checked_add(GRACE_PERIOD_BUFFER_SECS)
        .is_none()
    {
        return Err("drain_deadline_secs overflow when adding grace buffer".to_owned());
    }
    if spec.max_memory_mib < MIN_MEMORY_MIB || spec.max_memory_mib > MAX_MEMORY_MIB {
        return Err(format!(
            "invalid max_memory_mib {}: must be in {}..={}",
            spec.max_memory_mib, MIN_MEMORY_MIB, MAX_MEMORY_MIB
        ));
    }
    if spec.max_cpu_millicores < MIN_CPU_MILLICORES || spec.max_cpu_millicores > MAX_CPU_MILLICORES
    {
        return Err(format!(
            "invalid max_cpu_millicores {}: must be in {}..={}",
            spec.max_cpu_millicores, MIN_CPU_MILLICORES, MAX_CPU_MILLICORES
        ));
    }
    if spec.bounded_metrics.is_empty() {
        return Err("bounded_metrics must contain at least one verified metric".to_owned());
    }
    let mut verified = BTreeSet::new();
    for metric in &spec.bounded_metrics {
        validate_bounded_metric_name(metric)?;
        verified.insert(metric.clone());
    }
    if verified.len() > MAX_BOUNDED_METRICS_PER_SERVICE {
        return Err(format!(
            "bounded_metrics count {} exceeds per-service ceiling {}",
            verified.len(),
            MAX_BOUNDED_METRICS_PER_SERVICE
        ));
    }
    Ok(verified)
}

/// Classifies a verified bounded-cardinality metric name into an alert pattern.
pub fn classify_bounded_metric(metric_name: &str) -> MetricAlertKind {
    let lower = metric_name.to_ascii_lowercase();
    if lower.ends_with("_errors_total")
        || lower.ends_with("_error_total")
        || lower.ends_with("_failures_total")
        || lower.ends_with("_failed_total")
    {
        MetricAlertKind::ErrorCounter
    } else if lower.ends_with("_dropped_total")
        || lower.ends_with("_rejected_total")
        || lower.ends_with("_throttled_total")
    {
        MetricAlertKind::SaturationCounter
    } else if lower.ends_with("_bucket") {
        MetricAlertKind::LatencyHistogram
    } else {
        MetricAlertKind::ServiceGauge
    }
}

/// Converts an ASCII snake/kebab identifier into a PascalCase alert name suffix.
fn to_pascal_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut capitalize_next = true;
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch.to_ascii_lowercase());
            }
        } else {
            capitalize_next = true;
        }
    }
    out
}

/// Renders the minimal non-root distroless `Containerfile` (read-only rootfs,
/// zero shell, exec-form entrypoint).
pub fn render_containerfile(spec: &ServiceDeploySpec) -> Result<String, String> {
    let _ = validate_deploy_spec(spec)?;
    let mut out = String::with_capacity(640);
    let _ = writeln!(
        out,
        "# Synthesized by Gift Zero-Ops Deployer (@spec(OPS-ZERO-OPS-DEPLOY-GEN))"
    );
    let _ = writeln!(
        out,
        "# Invariants: distroless static non-root, read-only rootfs, zero shell"
    );
    let _ = writeln!(out, "FROM {}", DISTROLESS_BASE_IMAGE);
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "LABEL org.opencontainers.image.title=\"{}\"",
        spec.service_name
    );
    let _ = writeln!(out, "LABEL org.gift.zero_ops.rootfs=\"read-only\"");
    let _ = writeln!(out, "LABEL org.gift.zero_ops.shell=\"none\"");
    let _ = writeln!(
        out,
        "LABEL org.gift.zero_ops.drain_deadline_secs=\"{}\"",
        spec.drain_deadline_secs
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "WORKDIR /");
    let _ = writeln!(
        out,
        "COPY --chown={uid}:{gid} --chmod=0555 {bin} /usr/local/bin/{bin}",
        uid = NONROOT_UID_GID,
        gid = NONROOT_UID_GID,
        bin = spec.binary_name
    );
    let _ = writeln!(out, "USER {}:{}", NONROOT_UID_GID, NONROOT_UID_GID);
    let _ = writeln!(out, "EXPOSE {}", spec.http_port);
    let _ = writeln!(out, "ENTRYPOINT [\"/usr/local/bin/{}\"]", spec.binary_name);
    Ok(out)
}

/// Renders the hardened Kubernetes `Deployment` manifest YAML for `spec`.
pub fn render_k8s_deployment_yaml(spec: &ServiceDeploySpec) -> Result<String, String> {
    let _ = validate_deploy_spec(spec)?;
    let grace_secs = spec
        .drain_deadline_secs
        .checked_add(GRACE_PERIOD_BUFFER_SECS)
        .ok_or_else(|| "terminationGracePeriodSeconds overflow".to_owned())?;

    let mut out = String::with_capacity(BUF_CAP_2K);
    let _ = writeln!(
        out,
        "# Synthesized by Gift Zero-Ops Deployer (@spec(OPS-ZERO-OPS-DEPLOY-GEN))"
    );
    let _ = writeln!(out, "apiVersion: apps/v1");
    let _ = writeln!(out, "kind: Deployment");
    let _ = writeln!(out, "metadata:");
    let _ = writeln!(out, "  name: {}", spec.service_name);
    let _ = writeln!(out, "  labels:");
    let _ = writeln!(out, "    app.kubernetes.io/name: {}", spec.service_name);
    let _ = writeln!(out, "    app.kubernetes.io/managed-by: gift-zero-ops");
    let _ = writeln!(out, "spec:");
    let _ = writeln!(out, "  replicas: 2");
    let _ = writeln!(out, "  revisionHistoryLimit: 5");
    let _ = writeln!(out, "  selector:");
    let _ = writeln!(out, "    matchLabels:");
    let _ = writeln!(out, "      app.kubernetes.io/name: {}", spec.service_name);
    let _ = writeln!(out, "  template:");
    let _ = writeln!(out, "    metadata:");
    let _ = writeln!(out, "      labels:");
    let _ = writeln!(out, "        app.kubernetes.io/name: {}", spec.service_name);
    let _ = writeln!(out, "        app.kubernetes.io/managed-by: gift-zero-ops");
    let _ = writeln!(out, "    spec:");
    let _ = writeln!(out, "      automountServiceAccountToken: false");
    let _ = writeln!(out, "      terminationGracePeriodSeconds: {}", grace_secs);
    let _ = writeln!(out, "      securityContext:");
    let _ = writeln!(out, "        runAsNonRoot: true");
    let _ = writeln!(out, "        runAsUser: {}", NONROOT_UID_GID);
    let _ = writeln!(out, "        runAsGroup: {}", NONROOT_UID_GID);
    let _ = writeln!(out, "        fsGroup: {}", NONROOT_UID_GID);
    let _ = writeln!(out, "        seccompProfile:");
    let _ = writeln!(out, "          type: RuntimeDefault");
    let _ = writeln!(out, "      containers:");
    let _ = writeln!(out, "        - name: {}", spec.service_name);
    let _ = writeln!(out, "          image: {}:distroless", spec.service_name);
    let _ = writeln!(out, "          imagePullPolicy: IfNotPresent");
    let _ = writeln!(out, "          command:");
    let _ = writeln!(out, "            - \"/usr/local/bin/{}\"", spec.binary_name);
    let _ = writeln!(out, "          env:");
    let _ = writeln!(out, "            - name: GIFT_HTTP_PORT");
    let _ = writeln!(out, "              value: \"{}\"", spec.http_port);
    let _ = writeln!(out, "            - name: GIFT_DRAIN_DEADLINE_SECS");
    let _ = writeln!(out, "              value: \"{}\"", spec.drain_deadline_secs);
    let _ = writeln!(out, "          ports:");
    let _ = writeln!(out, "            - name: http");
    let _ = writeln!(out, "              containerPort: {}", spec.http_port);
    let _ = writeln!(out, "              protocol: TCP");
    let _ = writeln!(out, "          livenessProbe:");
    let _ = writeln!(out, "            httpGet:");
    let _ = writeln!(out, "              path: {}", LIVENESS_PATH);
    let _ = writeln!(out, "              port: http");
    let _ = writeln!(out, "            initialDelaySeconds: 5");
    let _ = writeln!(out, "            periodSeconds: 10");
    let _ = writeln!(out, "            timeoutSeconds: 2");
    let _ = writeln!(out, "            failureThreshold: 3");
    let _ = writeln!(out, "          readinessProbe:");
    let _ = writeln!(out, "            httpGet:");
    let _ = writeln!(out, "              path: {}", READINESS_PATH);
    let _ = writeln!(out, "              port: http");
    let _ = writeln!(out, "            initialDelaySeconds: 2");
    let _ = writeln!(out, "            periodSeconds: 5");
    let _ = writeln!(out, "            timeoutSeconds: 2");
    let _ = writeln!(out, "            failureThreshold: 3");
    let _ = writeln!(out, "          securityContext:");
    let _ = writeln!(out, "            readOnlyRootFilesystem: true");
    let _ = writeln!(out, "            runAsNonRoot: true");
    let _ = writeln!(out, "            runAsUser: {}", NONROOT_UID_GID);
    let _ = writeln!(out, "            runAsGroup: {}", NONROOT_UID_GID);
    let _ = writeln!(out, "            allowPrivilegeEscalation: false");
    let _ = writeln!(out, "            capabilities:");
    let _ = writeln!(out, "              drop:");
    let _ = writeln!(out, "                - ALL");
    let _ = writeln!(out, "          resources:");
    let _ = writeln!(out, "            requests:");
    let _ = writeln!(out, "              cpu: \"{}m\"", spec.max_cpu_millicores);
    let _ = writeln!(out, "              memory: \"{}Mi\"", spec.max_memory_mib);
    let _ = writeln!(out, "            limits:");
    let _ = writeln!(out, "              cpu: \"{}m\"", spec.max_cpu_millicores);
    let _ = writeln!(out, "              memory: \"{}Mi\"", spec.max_memory_mib);
    Ok(out)
}

/// Builds deterministic [`AlertRuleSpec`] entries bound strictly to the
/// service's statically-verified bounded-cardinality metric set.
pub fn build_alert_rules(
    spec: &ServiceDeploySpec,
    verified_metrics: &BTreeSet<String>,
) -> Vec<AlertRuleSpec> {
    let service_prefix = to_pascal_case(&spec.service_name);
    let mut rules = Vec::with_capacity(verified_metrics.len());
    for metric in verified_metrics {
        let kind = classify_bounded_metric(metric);
        let metric_suffix = to_pascal_case(metric);
        let (alert_name, expr, for_duration, severity, summary) = match kind {
            MetricAlertKind::ErrorCounter => (
                format!("{}{}Elevated", service_prefix, metric_suffix),
                format!(
                    "sum(increase({}{{service=\"{}\"}}[5m])) > 0",
                    metric, spec.service_name
                ),
                "2m".to_owned(),
                "critical".to_owned(),
                format!(
                    "Service {} reported errors on bounded metric {}",
                    spec.service_name, metric
                ),
            ),
            MetricAlertKind::SaturationCounter => (
                format!("{}{}Saturation", service_prefix, metric_suffix),
                format!(
                    "sum(increase({}{{service=\"{}\"}}[5m])) > 10",
                    metric, spec.service_name
                ),
                "3m".to_owned(),
                "warning".to_owned(),
                format!(
                    "Service {} observed saturation on bounded metric {}",
                    spec.service_name, metric
                ),
            ),
            MetricAlertKind::LatencyHistogram => (
                format!("{}{}TailSpike", service_prefix, metric_suffix),
                format!(
                    "sum(increase({}{{service=\"{}\",le=\"+Inf\"}}[5m])) > 0 and sum(increase({}{{service=\"{}\",le=\"250\"}}[5m])) * 100 < sum(increase({}{{service=\"{}\",le=\"+Inf\"}}[5m])) * 95",
                    metric, spec.service_name, metric, spec.service_name, metric, spec.service_name
                ),
                "5m".to_owned(),
                "warning".to_owned(),
                format!(
                    "Service {} breached integer latency SLO on bounded metric {}",
                    spec.service_name, metric
                ),
            ),
            MetricAlertKind::ServiceGauge => (
                format!("{}{}Absent", service_prefix, metric_suffix),
                format!(
                    "absent({}{{service=\"{}\"}}) == 1",
                    metric, spec.service_name
                ),
                "5m".to_owned(),
                "warning".to_owned(),
                format!(
                    "Service {} bounded metric {} is absent from telemetry",
                    spec.service_name, metric
                ),
            ),
        };
        rules.push(AlertRuleSpec {
            alert_name,
            metric_name: metric.clone(),
            kind,
            expr,
            for_duration,
            severity,
            summary,
        });
    }
    rules
}

/// Renders Prometheus alert rules YAML bound strictly to `verified_metrics`.
pub fn render_prometheus_alerts_yaml(
    spec: &ServiceDeploySpec,
    verified_metrics: &BTreeSet<String>,
) -> String {
    let rules = build_alert_rules(spec, verified_metrics);
    let mut out = String::with_capacity(1_024);
    let _ = writeln!(
        out,
        "# Synthesized by Gift Zero-Ops Deployer (@spec(OPS-ZERO-OPS-DEPLOY-GEN))"
    );
    let _ = writeln!(
        out,
        "# Bounded-cardinality metrics count: {}",
        verified_metrics.len()
    );
    let _ = writeln!(out, "groups:");
    let _ = writeln!(
        out,
        "  - name: {}.bounded_cardinality_alerts",
        spec.service_name
    );
    let _ = writeln!(out, "    interval: 30s");
    let _ = writeln!(out, "    rules:");
    for rule in &rules {
        let _ = writeln!(out, "      - alert: {}", rule.alert_name);
        let _ = writeln!(out, "        expr: {}", rule.expr);
        let _ = writeln!(out, "        for: {}", rule.for_duration);
        let _ = writeln!(out, "        labels:");
        let _ = writeln!(out, "          service: {}", spec.service_name);
        let _ = writeln!(out, "          severity: {}", rule.severity);
        let _ = writeln!(out, "          bounded_metric: {}", rule.metric_name);
        let _ = writeln!(out, "        annotations:");
        let _ = writeln!(out, "          summary: \"{}\"", rule.summary);
    }
    out
}

/// Computes the canonical lowercase hex SHA-256 digest of a synthesized bundle.
pub fn compute_bundle_sha256(
    service_name: &str,
    containerfile: &str,
    k8s_deployment_yaml: &str,
    prometheus_alerts_yaml: &str,
    verified_metrics: &BTreeSet<String>,
) -> String {
    let mut hasher = Sha256::new();
    hasher.update(ZERO_OPS_BUNDLE_DOMAIN);
    hasher.update(service_name.as_bytes());
    hasher.update(b"\0");
    hasher.update(containerfile.as_bytes());
    hasher.update(b"\0");
    hasher.update(k8s_deployment_yaml.as_bytes());
    hasher.update(b"\0");
    hasher.update(prometheus_alerts_yaml.as_bytes());
    hasher.update(b"\0");
    for metric in verified_metrics {
        hasher.update(metric.as_bytes());
        hasher.update(b"\0");
    }
    let digest = hasher.finalize();
    let mut hex = String::with_capacity(64);
    for byte in digest {
        let _ = write!(hex, "{:02x}", byte);
    }
    hex
}

/// Synthesizes the complete zero-ops production deployment bundle
/// (`Containerfile`, Kubernetes `Deployment` YAML, and bounded-cardinality
/// Prometheus alert rules YAML) from a typed [`ServiceDeploySpec`].
pub fn synthesize_zero_ops_bundle(spec: &ServiceDeploySpec) -> Result<ZeroOpsBundle, String> {
    let verified_metrics = validate_deploy_spec(spec)?;
    let termination_grace_period_secs = spec
        .drain_deadline_secs
        .checked_add(GRACE_PERIOD_BUFFER_SECS)
        .ok_or_else(|| "terminationGracePeriodSeconds overflow".to_owned())?;
    let containerfile = render_containerfile(spec)?;
    let k8s_deployment_yaml = render_k8s_deployment_yaml(spec)?;
    let prometheus_alerts_yaml = render_prometheus_alerts_yaml(spec, &verified_metrics);
    let bundle_sha256 = compute_bundle_sha256(
        &spec.service_name,
        &containerfile,
        &k8s_deployment_yaml,
        &prometheus_alerts_yaml,
        &verified_metrics,
    );
    Ok(ZeroOpsBundle {
        service_name: spec.service_name.clone(),
        termination_grace_period_secs,
        containerfile,
        k8s_deployment_yaml,
        prometheus_alerts_yaml,
        verified_metrics,
        bundle_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_spec() -> ServiceDeploySpec {
        ServiceDeploySpec {
            service_name: "checkout-pay".to_owned(),
            binary_name: "checkout_pay_srv".to_owned(),
            http_port: 8080,
            drain_deadline_secs: 25,
            max_memory_mib: 512,
            max_cpu_millicores: 1000,
            bounded_metrics: vec![
                "gift_checkout_errors_total".to_owned(),
                "gift_checkout_latency_ms_bucket".to_owned(),
                "gift_checkout_queue_dropped_total".to_owned(),
                "gift_checkout_inflight_requests".to_owned(),
            ],
        }
    }

    #[test]
    fn test_synthesize_distroless_containerfile_invariants() {
        let spec = sample_spec();
        let bundle = synthesize_zero_ops_bundle(&spec).expect("valid spec must synthesize");
        assert!(
            bundle
                .containerfile
                .contains("FROM gcr.io/distroless/static-debian12:nonroot")
        );
        assert!(bundle.containerfile.contains("USER 65532:65532"));
        assert!(bundle.containerfile.contains("EXPOSE 8080"));
        assert!(
            bundle
                .containerfile
                .contains("ENTRYPOINT [\"/usr/local/bin/checkout_pay_srv\"]")
        );
        assert!(
            bundle
                .containerfile
                .contains("org.gift.zero_ops.rootfs=\"read-only\"")
        );
        assert!(
            bundle
                .containerfile
                .contains("org.gift.zero_ops.shell=\"none\"")
        );
        assert!(!bundle.containerfile.contains("/bin/sh"));
        assert!(!bundle.containerfile.contains("RUN "));
    }

    #[test]
    fn test_synthesize_k8s_deployment_security_probes_and_limits() {
        let spec = sample_spec();
        let bundle = synthesize_zero_ops_bundle(&spec).expect("valid spec must synthesize");
        assert_eq!(bundle.termination_grace_period_secs, 30);
        let yaml = &bundle.k8s_deployment_yaml;
        assert!(yaml.contains("kind: Deployment"));
        assert!(yaml.contains("path: /healthz"));
        assert!(yaml.contains("path: /readyz"));
        assert!(yaml.contains("terminationGracePeriodSeconds: 30"));
        assert!(yaml.contains("readOnlyRootFilesystem: true"));
        assert!(yaml.contains("runAsNonRoot: true"));
        assert!(yaml.contains("allowPrivilegeEscalation: false"));
        assert!(yaml.contains("cpu: \"1000m\""));
        assert!(yaml.contains("memory: \"512Mi\""));
        assert!(yaml.contains("automountServiceAccountToken: false"));
    }

    #[test]
    fn test_prometheus_alerts_strictly_bound_to_verified_metrics() {
        let spec = sample_spec();
        let bundle = synthesize_zero_ops_bundle(&spec).expect("valid spec must synthesize");
        let rules_yaml = &bundle.prometheus_alerts_yaml;
        assert!(rules_yaml.contains("name: checkout-pay.bounded_cardinality_alerts"));
        assert_eq!(bundle.verified_metrics.len(), 4);
        for metric in &bundle.verified_metrics {
            assert!(
                rules_yaml.contains(&format!("bounded_metric: {}", metric)),
                "missing bounded_metric label for {}",
                metric
            );
            assert!(
                rules_yaml.contains(&format!("{}{{service=\"checkout-pay\"", metric)),
                "missing PromQL expression bound to {}",
                metric
            );
        }
        let rules = build_alert_rules(&spec, &bundle.verified_metrics);
        assert_eq!(rules.len(), 4);
        assert_eq!(
            classify_bounded_metric("gift_checkout_errors_total"),
            MetricAlertKind::ErrorCounter
        );
        assert_eq!(
            classify_bounded_metric("gift_checkout_queue_dropped_total"),
            MetricAlertKind::SaturationCounter
        );
        assert_eq!(
            classify_bounded_metric("gift_checkout_latency_ms_bucket"),
            MetricAlertKind::LatencyHistogram
        );
        assert_eq!(
            classify_bounded_metric("gift_checkout_inflight_requests"),
            MetricAlertKind::ServiceGauge
        );
    }

    #[test]
    fn test_rejects_unbounded_cardinality_metrics() {
        let mut spec = sample_spec();
        spec.bounded_metrics
            .push("gift_checkout_user_id_requests_total".to_owned());
        let err = synthesize_zero_ops_bundle(&spec).expect_err("must reject user_id metric");
        assert!(err.contains("user_id"));

        let mut spec_ip = sample_spec();
        spec_ip.bounded_metrics = vec!["gift_http_client_ip_bytes".to_owned()];
        let err_ip = synthesize_zero_ops_bundle(&spec_ip).expect_err("must reject client_ip");
        assert!(err_ip.contains("client_ip"));
    }

    #[test]
    fn test_rejects_privileged_port_and_invalid_names() {
        let mut privileged = sample_spec();
        privileged.http_port = 80;
        let err_port =
            synthesize_zero_ops_bundle(&privileged).expect_err("privileged port must fail");
        assert!(err_port.contains("http_port"));

        let mut bad_service = sample_spec();
        bad_service.service_name = "Checkout_Pay".to_owned();
        assert!(synthesize_zero_ops_bundle(&bad_service).is_err());

        let mut bad_binary = sample_spec();
        bad_binary.binary_name = "../evil/bin".to_owned();
        assert!(synthesize_zero_ops_bundle(&bad_binary).is_err());
    }

    #[test]
    fn test_rejects_empty_metrics_and_out_of_range_resources() {
        let mut empty_metrics = sample_spec();
        empty_metrics.bounded_metrics.clear();
        assert!(synthesize_zero_ops_bundle(&empty_metrics).is_err());

        let mut tiny_mem = sample_spec();
        tiny_mem.max_memory_mib = 8;
        assert!(synthesize_zero_ops_bundle(&tiny_mem).is_err());

        let mut zero_drain = sample_spec();
        zero_drain.drain_deadline_secs = 0;
        assert!(synthesize_zero_ops_bundle(&zero_drain).is_err());
    }

    #[test]
    fn test_deterministic_dedup_ordering_and_sha256_stability() {
        let spec_a = sample_spec();
        let mut spec_b = sample_spec();
        spec_b.bounded_metrics.reverse();
        spec_b
            .bounded_metrics
            .push("gift_checkout_errors_total".to_owned());

        let bundle_a = synthesize_zero_ops_bundle(&spec_a).expect("spec_a valid");
        let bundle_b = synthesize_zero_ops_bundle(&spec_b).expect("spec_b valid");

        assert_eq!(bundle_a, bundle_b);
        assert_eq!(bundle_a.bundle_sha256.len(), 64);
        assert_eq!(bundle_a.artifact_files().len(), 3);
        assert!(bundle_a.artifact_files().contains_key("Containerfile"));
        assert!(
            bundle_a
                .artifact_files()
                .contains_key("k8s/checkout-pay-deployment.yaml")
        );
        assert!(
            bundle_a
                .artifact_files()
                .contains_key("monitoring/checkout-pay-alerts.yaml")
        );
    }
}
