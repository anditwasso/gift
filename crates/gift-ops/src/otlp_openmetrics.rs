// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
//! OpenMetrics 1.0 text exposition parser/serializer with bounded label cardinality
//! guards, plus deterministic OTLP/JSON metric and trace export models.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};

use serde::{Deserialize, Serialize};

use crate::control_plane_rt::OtlpTraceBatch;
use crate::{OpsError, OpsResult};

/// Canonical diagnostic code for malformed OpenMetrics 1.0 text exposition.
pub const ERR_OPENMETRICS_SYNTAX: &str = "E-OPS-OPENMETRICS-SYNTAX";
/// Canonical diagnostic code for missing `# EOF` terminator in OpenMetrics 1.0.
pub const ERR_OPENMETRICS_MISSING_EOF: &str = "E-OPS-OPENMETRICS-MISSING-EOF";
/// Canonical diagnostic code for bounded label/series cardinality violations.
pub const ERR_OPENMETRICS_CARDINALITY: &str = "E-OPS-OPENMETRICS-CARDINALITY";
/// Canonical diagnostic code for invalid OpenMetrics metric or label identifiers.
pub const ERR_OPENMETRICS_INVALID_NAME: &str = "E-OPS-OPENMETRICS-INVALID-NAME";

/// Mandatory OpenMetrics 1.0 end-of-exposition marker.
pub const OPENMETRICS_EOF_LINE: &str = "# EOF";

/// Default maximum metric families per exposition payload.
pub const DEFAULT_MAX_FAMILIES: usize = 256;
/// Default maximum distinct label-set series per metric family.
pub const DEFAULT_MAX_SERIES_PER_FAMILY: usize = 1_024;
/// Default maximum labels permitted on a single series.
pub const DEFAULT_MAX_LABELS_PER_SERIES: usize = 16;
/// Default maximum byte length permitted for a single unescaped label value.
pub const DEFAULT_MAX_LABEL_VALUE_BYTES: usize = 256;

/// Bounded cardinality and size configuration for OpenMetrics 1.0 parsing and emission.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenMetricsLimits {
    /// Maximum number of metric families in a single exposition.
    pub max_families: usize,
    /// Maximum number of series allowed within any single metric family.
    pub max_series_per_family: usize,
    /// Maximum number of label pairs allowed on any single series.
    pub max_labels_per_series: usize,
    /// Maximum UTF-8 byte length of any single label value.
    pub max_label_value_bytes: usize,
}

impl Default for OpenMetricsLimits {
    fn default() -> Self {
        Self {
            max_families: DEFAULT_MAX_FAMILIES,
            max_series_per_family: DEFAULT_MAX_SERIES_PER_FAMILY,
            max_labels_per_series: DEFAULT_MAX_LABELS_PER_SERIES,
            max_label_value_bytes: DEFAULT_MAX_LABEL_VALUE_BYTES,
        }
    }
}

/// Errors produced by OpenMetrics 1.0 parsing, cardinality enforcement, or serialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenMetricsError {
    /// Line failed OpenMetrics 1.0 syntax or escape rules.
    Syntax { line: usize, reason: &'static str },
    /// Exposition terminated without the mandatory `# EOF` marker.
    MissingEof,
    /// Metric or label identifier violated OpenMetrics 1.0 naming rules.
    InvalidIdentifier { name: String },
    /// Cardinality or label-size guard was exceeded.
    CardinalityLimitExceeded {
        resource: &'static str,
        limit: usize,
        observed: usize,
    },
}

impl OpenMetricsError {
    /// Returns the canonical diagnostic code for this OpenMetrics error.
    #[must_use]
    pub const fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::Syntax { .. } => ERR_OPENMETRICS_SYNTAX,
            Self::MissingEof => ERR_OPENMETRICS_MISSING_EOF,
            Self::InvalidIdentifier { .. } => ERR_OPENMETRICS_INVALID_NAME,
            Self::CardinalityLimitExceeded { .. } => ERR_OPENMETRICS_CARDINALITY,
        }
    }
}

impl fmt::Display for OpenMetricsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Syntax { line, reason } => {
                write!(f, "[{ERR_OPENMETRICS_SYNTAX}] line {line}: {reason}")
            }
            Self::MissingEof => {
                write!(
                    f,
                    "[{ERR_OPENMETRICS_MISSING_EOF}] missing '# EOF' terminator"
                )
            }
            Self::InvalidIdentifier { name } => {
                write!(
                    f,
                    "[{ERR_OPENMETRICS_INVALID_NAME}] invalid identifier '{name}'"
                )
            }
            Self::CardinalityLimitExceeded {
                resource,
                limit,
                observed,
            } => write!(
                f,
                "[{ERR_OPENMETRICS_CARDINALITY}] {resource} cardinality {observed} exceeds limit {limit}"
            ),
        }
    }
}

impl Error for OpenMetricsError {}

impl From<OpenMetricsError> for OpsError {
    fn from(err: OpenMetricsError) -> Self {
        Self::PolicyViolation(err.to_string())
    }
}

/// OpenMetrics 1.0 metric family types.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OpenMetricsType {
    Counter,
    Gauge,
    Histogram,
    Summary,
    Stateset,
    Info,
    GaugeHistogram,
    Unknown,
}

impl OpenMetricsType {
    /// Returns the canonical lowercase OpenMetrics `# TYPE` keyword.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::Gauge => "gauge",
            Self::Histogram => "histogram",
            Self::Summary => "summary",
            Self::Stateset => "stateset",
            Self::Info => "info",
            Self::GaugeHistogram => "gaugehistogram",
            Self::Unknown => "unknown",
        }
    }

    /// Parses an OpenMetrics `# TYPE` token.
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        match raw {
            "counter" => Ok(Self::Counter),
            "gauge" => Ok(Self::Gauge),
            "histogram" => Ok(Self::Histogram),
            "summary" => Ok(Self::Summary),
            "stateset" => Ok(Self::Stateset),
            "info" => Ok(Self::Info),
            "gaugehistogram" => Ok(Self::GaugeHistogram),
            "unknown" => Ok(Self::Unknown),
            _ => Err("unsupported OpenMetrics metric type"),
        }
    }
}

/// Numeric sample value in OpenMetrics 1.0.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum MetricValue {
    Int(i64),
    Float(f64),
}

impl MetricValue {
    fn format_openmetrics(self, out: &mut String) {
        match self {
            Self::Int(v) => {
                let _ = write!(out, "{v}");
            }
            Self::Float(v) => {
                if v.is_nan() {
                    out.push_str("NaN");
                } else if v.is_infinite() {
                    if v.is_sign_negative() {
                        out.push_str("-Inf");
                    } else {
                        out.push_str("+Inf");
                    }
                } else {
                    let _ = write!(out, "{v}");
                }
            }
        }
    }
}

/// Individual OpenMetrics sample series with deterministically sorted labels.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricSample {
    /// Sample metric name (e.g. `http_requests_total` for counter family `http_requests`).
    pub metric_name: String,
    /// Deterministic ordered label key/value map.
    pub labels: BTreeMap<String, String>,
    /// Numeric value.
    pub value: MetricValue,
    /// Optional Unix timestamp in seconds (fractional or whole).
    pub timestamp_s: Option<f64>,
}

/// OpenMetrics 1.0 metric family (`# TYPE`, `# UNIT`, `# HELP`, and series samples).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MetricFamily {
    pub name: String,
    pub metric_type: OpenMetricsType,
    pub unit: Option<String>,
    pub help: Option<String>,
    pub samples: Vec<MetricSample>,
}

impl MetricFamily {
    /// Creates an empty metric family with the given name and type.
    #[must_use]
    pub fn new(name: impl Into<String>, metric_type: OpenMetricsType) -> Self {
        Self {
            name: name.into(),
            metric_type,
            unit: None,
            help: None,
            samples: Vec::new(),
        }
    }
}

/// Complete OpenMetrics 1.0 exposition document.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OpenMetricsExposition {
    pub families: BTreeMap<String, MetricFamily>,
}

impl OpenMetricsExposition {
    /// Creates an empty OpenMetrics exposition.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or updates a metric family metadata header while enforcing `limits`.
    pub fn declare_family(
        &mut self,
        family: MetricFamily,
        limits: &OpenMetricsLimits,
    ) -> Result<(), OpenMetricsError> {
        validate_metric_name(&family.name)?;
        if !self.families.contains_key(&family.name) && self.families.len() >= limits.max_families {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "metric_families",
                limit: limits.max_families,
                observed: self.families.len().saturating_add(1),
            });
        }
        if family.samples.len() > limits.max_series_per_family {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "series_per_family",
                limit: limits.max_series_per_family,
                observed: family.samples.len(),
            });
        }
        for sample in &family.samples {
            validate_sample_cardinality(sample, limits)?;
        }
        self.families.insert(family.name.clone(), family);
        Ok(())
    }

    /// Records a sample into `family_name` while enforcing all cardinality guards.
    pub fn record_sample(
        &mut self,
        family_name: &str,
        sample: MetricSample,
        limits: &OpenMetricsLimits,
    ) -> Result<(), OpenMetricsError> {
        validate_metric_name(family_name)?;
        validate_sample_cardinality(&sample, limits)?;
        if !self.families.contains_key(family_name) && self.families.len() >= limits.max_families {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "metric_families",
                limit: limits.max_families,
                observed: self.families.len().saturating_add(1),
            });
        }
        let family = self
            .families
            .entry(family_name.to_owned())
            .or_insert_with(|| MetricFamily::new(family_name, OpenMetricsType::Unknown));
        if family.samples.len() >= limits.max_series_per_family {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "series_per_family",
                limit: limits.max_series_per_family,
                observed: family.samples.len().saturating_add(1),
            });
        }
        family.samples.push(sample);
        Ok(())
    }

    /// Serializes this exposition to deterministic OpenMetrics 1.0 text ending with `# EOF\n`.
    pub fn serialize(&self, limits: &OpenMetricsLimits) -> Result<String, OpenMetricsError> {
        if self.families.len() > limits.max_families {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "metric_families",
                limit: limits.max_families,
                observed: self.families.len(),
            });
        }
        let mut out = String::with_capacity(256);
        for (family_name, family) in &self.families {
            validate_metric_name(family_name)?;
            if family.samples.len() > limits.max_series_per_family {
                return Err(OpenMetricsError::CardinalityLimitExceeded {
                    resource: "series_per_family",
                    limit: limits.max_series_per_family,
                    observed: family.samples.len(),
                });
            }
            let _ = writeln!(out, "# TYPE {family_name} {}", family.metric_type.as_str());
            if let Some(ref unit) = family.unit {
                let _ = writeln!(out, "# UNIT {family_name} {}", escape_help_text(unit));
            }
            if let Some(ref help) = family.help {
                let _ = writeln!(out, "# HELP {family_name} {}", escape_help_text(help));
            }
            for sample in &family.samples {
                validate_sample_cardinality(sample, limits)?;
                out.push_str(&sample.metric_name);
                if !sample.labels.is_empty() {
                    out.push('{');
                    for (idx, (k, v)) in sample.labels.iter().enumerate() {
                        if idx > 0 {
                            out.push(',');
                        }
                        out.push_str(k);
                        out.push_str("=\"");
                        out.push_str(&escape_label_value(v));
                        out.push('"');
                    }
                    out.push('}');
                }
                out.push(' ');
                sample.value.format_openmetrics(&mut out);
                if let Some(ts) = sample.timestamp_s {
                    let _ = write!(out, " {ts}");
                }
                out.push('\n');
            }
        }
        out.push_str(OPENMETRICS_EOF_LINE);
        out.push('\n');
        Ok(out)
    }

    /// Parses an OpenMetrics 1.0 exposition document while enforcing `limits` and `# EOF`.
    pub fn parse(input: &str, limits: &OpenMetricsLimits) -> Result<Self, OpenMetricsError> {
        let mut expo = Self::new();
        let mut saw_eof = false;

        for (zero_idx, raw_line) in input.lines().enumerate() {
            let line_no = zero_idx.saturating_add(1);
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if saw_eof {
                return Err(OpenMetricsError::Syntax {
                    line: line_no,
                    reason: "unexpected trailing content after # EOF",
                });
            }
            if line == OPENMETRICS_EOF_LINE {
                saw_eof = true;
                continue;
            }
            if line.is_empty() {
                return Err(OpenMetricsError::Syntax {
                    line: line_no,
                    reason: "blank lines are forbidden in OpenMetrics 1.0 text exposition",
                });
            }
            if let Some(rest) = line.strip_prefix('#') {
                parse_metadata_line(&mut expo, rest, line_no, limits)?;
            } else {
                parse_sample_line(&mut expo, line, line_no, limits)?;
            }
        }

        if !saw_eof {
            return Err(OpenMetricsError::MissingEof);
        }
        Ok(expo)
    }
}

fn parse_metadata_line(
    expo: &mut OpenMetricsExposition,
    comment_body: &str,
    line_no: usize,
    limits: &OpenMetricsLimits,
) -> Result<(), OpenMetricsError> {
    let trimmed = comment_body.trim_start_matches(' ');
    if let Some(rest) = trimmed.strip_prefix("TYPE ") {
        let mut parts = rest.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let kind_raw = parts.next().unwrap_or("").trim();
        validate_metric_name(name)?;
        let metric_type =
            OpenMetricsType::parse(kind_raw).map_err(|reason| OpenMetricsError::Syntax {
                line: line_no,
                reason,
            })?;
        ensure_family_capacity(expo, name, limits)?;
        let fam = expo
            .families
            .entry(name.to_owned())
            .or_insert_with(|| MetricFamily::new(name, metric_type));
        fam.metric_type = metric_type;
    } else if let Some(rest) = trimmed.strip_prefix("HELP ") {
        let mut parts = rest.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let help_raw = parts.next().ok_or(OpenMetricsError::Syntax {
            line: line_no,
            reason: "# HELP requires metric name and description",
        })?;
        validate_metric_name(name)?;
        let help = unescape_help_text(help_raw, line_no)?;
        ensure_family_capacity(expo, name, limits)?;
        let fam = expo
            .families
            .entry(name.to_owned())
            .or_insert_with(|| MetricFamily::new(name, OpenMetricsType::Unknown));
        fam.help = Some(help);
    } else if let Some(rest) = trimmed.strip_prefix("UNIT ") {
        let mut parts = rest.splitn(2, ' ');
        let name = parts.next().unwrap_or("");
        let unit_raw = parts.next().ok_or(OpenMetricsError::Syntax {
            line: line_no,
            reason: "# UNIT requires metric name and unit",
        })?;
        validate_metric_name(name)?;
        let unit = unescape_help_text(unit_raw, line_no)?;
        ensure_family_capacity(expo, name, limits)?;
        let fam = expo
            .families
            .entry(name.to_owned())
            .or_insert_with(|| MetricFamily::new(name, OpenMetricsType::Unknown));
        fam.unit = Some(unit);
    }
    Ok(())
}

fn ensure_family_capacity(
    expo: &OpenMetricsExposition,
    name: &str,
    limits: &OpenMetricsLimits,
) -> Result<(), OpenMetricsError> {
    if !expo.families.contains_key(name) && expo.families.len() >= limits.max_families {
        return Err(OpenMetricsError::CardinalityLimitExceeded {
            resource: "metric_families",
            limit: limits.max_families,
            observed: expo.families.len().saturating_add(1),
        });
    }
    Ok(())
}

fn parse_sample_line(
    expo: &mut OpenMetricsExposition,
    line: &str,
    line_no: usize,
    limits: &OpenMetricsLimits,
) -> Result<(), OpenMetricsError> {
    // Strip optional OpenMetrics exemplar (` # {...}`) before parsing value/timestamp.
    let metric_part = split_exemplar(line);
    let (metric_name, labels, after_labels) =
        parse_metric_and_labels(metric_part, line_no, limits)?;
    let mut rest_tokens = after_labels.split_ascii_whitespace();
    let val_tok = rest_tokens.next().ok_or(OpenMetricsError::Syntax {
        line: line_no,
        reason: "missing metric sample value",
    })?;
    let value = parse_metric_value(val_tok, line_no)?;
    let timestamp_s = match rest_tokens.next() {
        Some(ts_tok) => Some(parse_timestamp(ts_tok, line_no)?),
        None => None,
    };
    if rest_tokens.next().is_some() {
        return Err(OpenMetricsError::Syntax {
            line: line_no,
            reason: "unexpected extra tokens on sample line",
        });
    }

    let family_name = resolve_family_name(expo, &metric_name);
    let sample = MetricSample {
        metric_name,
        labels,
        value,
        timestamp_s,
    };
    expo.record_sample(&family_name, sample, limits)
}

fn split_exemplar(line: &str) -> &str {
    let mut in_quotes = false;
    let mut escaped = false;
    for (idx, ch) in line.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match ch {
            '\\' if in_quotes => escaped = true,
            '"' => in_quotes = !in_quotes,
            '#' if !in_quotes => {
                if let Some(prefix) = line.get(..idx) {
                    return prefix.trim_end();
                }
            }
            _ => {}
        }
    }
    line
}

fn parse_metric_and_labels<'a>(
    input: &'a str,
    line_no: usize,
    limits: &OpenMetricsLimits,
) -> Result<(String, BTreeMap<String, String>, &'a str), OpenMetricsError> {
    if let Some(brace_start) = input.find('{') {
        let name = input
            .get(..brace_start)
            .ok_or(OpenMetricsError::Syntax {
                line: line_no,
                reason: "invalid metric name slice",
            })?
            .trim_end();
        validate_metric_name(name)?;
        let after_open = input
            .get(brace_start + 1..)
            .ok_or(OpenMetricsError::Syntax {
                line: line_no,
                reason: "unterminated label block",
            })?;
        let (labels, remainder) = parse_label_block(after_open, line_no, limits)?;
        Ok((name.to_owned(), labels, remainder))
    } else {
        let mut split_idx = input.len();
        for (idx, ch) in input.char_indices() {
            if ch.is_ascii_whitespace() {
                split_idx = idx;
                break;
            }
        }
        let name = input.get(..split_idx).unwrap_or("");
        let rest = input.get(split_idx..).unwrap_or("");
        validate_metric_name(name)?;
        Ok((name.to_owned(), BTreeMap::new(), rest))
    }
}

fn parse_label_block<'a>(
    input: &'a str,
    line_no: usize,
    limits: &OpenMetricsLimits,
) -> Result<(BTreeMap<String, String>, &'a str), OpenMetricsError> {
    let mut labels = BTreeMap::new();
    let mut rest = input.trim_start_matches(' ');
    if let Some(after_close) = rest.strip_prefix('}') {
        return Ok((labels, after_close));
    }

    loop {
        let eq_pos = rest.find('=').ok_or(OpenMetricsError::Syntax {
            line: line_no,
            reason: "expected '=' in OpenMetrics label pair",
        })?;
        let label_name = rest
            .get(..eq_pos)
            .ok_or(OpenMetricsError::Syntax {
                line: line_no,
                reason: "invalid label name slice",
            })?
            .trim();
        validate_label_name(label_name)?;

        let after_eq = rest
            .get(eq_pos + 1..)
            .ok_or(OpenMetricsError::Syntax {
                line: line_no,
                reason: "missing quoted label value",
            })?
            .trim_start_matches(' ');
        let quoted_body = after_eq.strip_prefix('"').ok_or(OpenMetricsError::Syntax {
            line: line_no,
            reason: "OpenMetrics label value must start with '\"'",
        })?;

        let (label_val, after_quote) = parse_quoted_label_value(quoted_body, line_no)?;
        if label_val.len() > limits.max_label_value_bytes {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "label_value_bytes",
                limit: limits.max_label_value_bytes,
                observed: label_val.len(),
            });
        }
        if labels.len() >= limits.max_labels_per_series && !labels.contains_key(label_name) {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "labels_per_series",
                limit: limits.max_labels_per_series,
                observed: labels.len().saturating_add(1),
            });
        }
        labels.insert(label_name.to_owned(), label_val);

        let next = after_quote.trim_start_matches(' ');
        if let Some(after_comma) = next.strip_prefix(',') {
            let trimmed_comma = after_comma.trim_start_matches(' ');
            if let Some(after_close) = trimmed_comma.strip_prefix('}') {
                return Ok((labels, after_close));
            }
            rest = trimmed_comma;
        } else if let Some(after_close) = next.strip_prefix('}') {
            return Ok((labels, after_close));
        } else {
            return Err(OpenMetricsError::Syntax {
                line: line_no,
                reason: "expected ',' or '}' after OpenMetrics label value",
            });
        }
    }
}

fn parse_quoted_label_value<'a>(
    input: &'a str,
    line_no: usize,
) -> Result<(String, &'a str), OpenMetricsError> {
    let mut out = String::new();
    let mut escaped = false;
    for (idx, ch) in input.char_indices() {
        if escaped {
            match ch {
                'n' => out.push('\n'),
                '"' => out.push('"'),
                '\\' => out.push('\\'),
                _ => {
                    return Err(OpenMetricsError::Syntax {
                        line: line_no,
                        reason: "invalid escape sequence in OpenMetrics label value",
                    });
                }
            }
            escaped = false;
            continue;
        }
        match ch {
            '\\' => escaped = true,
            '"' => {
                let tail = input.get(idx + 1..).unwrap_or("");
                return Ok((out, tail));
            }
            '\n' | '\r' => {
                return Err(OpenMetricsError::Syntax {
                    line: line_no,
                    reason: "unescaped newline inside OpenMetrics label value",
                });
            }
            other => out.push(other),
        }
    }
    Err(OpenMetricsError::Syntax {
        line: line_no,
        reason: "unterminated OpenMetrics label value quote",
    })
}

fn parse_metric_value(tok: &str, line_no: usize) -> Result<MetricValue, OpenMetricsError> {
    match tok {
        "NaN" | "nan" => return Ok(MetricValue::Float(f64::NAN)),
        "+Inf" | "Inf" | "+inf" | "inf" => return Ok(MetricValue::Float(f64::INFINITY)),
        "-Inf" | "-inf" => return Ok(MetricValue::Float(f64::NEG_INFINITY)),
        _ => {}
    }
    if !tok.contains(['.', 'e', 'E'])
        && let Ok(i) = tok.parse::<i64>()
    {
        return Ok(MetricValue::Int(i));
    }
    let f = tok.parse::<f64>().map_err(|_| OpenMetricsError::Syntax {
        line: line_no,
        reason: "invalid OpenMetrics numeric value",
    })?;
    Ok(MetricValue::Float(f))
}

fn parse_timestamp(tok: &str, line_no: usize) -> Result<f64, OpenMetricsError> {
    let ts = tok.parse::<f64>().map_err(|_| OpenMetricsError::Syntax {
        line: line_no,
        reason: "invalid OpenMetrics sample timestamp",
    })?;
    if !ts.is_finite() {
        return Err(OpenMetricsError::Syntax {
            line: line_no,
            reason: "OpenMetrics timestamp must be finite",
        });
    }
    Ok(ts)
}

fn resolve_family_name(expo: &OpenMetricsExposition, sample_name: &str) -> String {
    if expo.families.contains_key(sample_name) {
        return sample_name.to_owned();
    }
    const SUFFIXES: [&str; 6] = ["_total", "_bucket", "_count", "_sum", "_created", "_info"];
    for suffix in SUFFIXES {
        if let Some(stem) = sample_name.strip_suffix(suffix)
            && expo.families.contains_key(stem)
        {
            return stem.to_owned();
        }
    }
    sample_name.to_owned()
}

/// Escapes OpenMetrics `# HELP` / `# UNIT` text (`\` -> `\\`, `\n` -> `\n`).
#[must_use]
pub fn escape_help_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn unescape_help_text(raw: &str, line_no: usize) -> Result<String, OpenMetricsError> {
    let mut out = String::with_capacity(raw.len());
    let mut escaped = false;
    for ch in raw.chars() {
        if escaped {
            match ch {
                '\\' => out.push('\\'),
                'n' => out.push('\n'),
                _ => {
                    return Err(OpenMetricsError::Syntax {
                        line: line_no,
                        reason: "invalid escape sequence in OpenMetrics metadata text",
                    });
                }
            }
            escaped = false;
        } else if ch == '\\' {
            escaped = true;
        } else {
            out.push(ch);
        }
    }
    if escaped {
        return Err(OpenMetricsError::Syntax {
            line: line_no,
            reason: "dangling backslash in OpenMetrics metadata text",
        });
    }
    Ok(out)
}

/// Escapes OpenMetrics label values (`\` -> `\\`, `"` -> `\"`, `\n` -> `\n`).
#[must_use]
pub fn escape_label_value(val: &str) -> String {
    let mut out = String::with_capacity(val.len());
    for ch in val.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn validate_metric_name(name: &str) -> Result<(), OpenMetricsError> {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return Err(OpenMetricsError::InvalidIdentifier {
            name: name.to_owned(),
        });
    };
    let first_ok = first.is_ascii_alphabetic() || first == b'_' || first == b':';
    let rest_ok = bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b':');
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(OpenMetricsError::InvalidIdentifier {
            name: name.to_owned(),
        })
    }
}

fn validate_label_name(name: &str) -> Result<(), OpenMetricsError> {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return Err(OpenMetricsError::InvalidIdentifier {
            name: name.to_owned(),
        });
    };
    let first_ok = first.is_ascii_alphabetic() || first == b'_';
    let rest_ok = bytes.all(|b| b.is_ascii_alphanumeric() || b == b'_');
    if first_ok && rest_ok {
        Ok(())
    } else {
        Err(OpenMetricsError::InvalidIdentifier {
            name: name.to_owned(),
        })
    }
}

fn validate_sample_cardinality(
    sample: &MetricSample,
    limits: &OpenMetricsLimits,
) -> Result<(), OpenMetricsError> {
    validate_metric_name(&sample.metric_name)?;
    if sample.labels.len() > limits.max_labels_per_series {
        return Err(OpenMetricsError::CardinalityLimitExceeded {
            resource: "labels_per_series",
            limit: limits.max_labels_per_series,
            observed: sample.labels.len(),
        });
    }
    for (k, v) in &sample.labels {
        validate_label_name(k)?;
        if v.len() > limits.max_label_value_bytes {
            return Err(OpenMetricsError::CardinalityLimitExceeded {
                resource: "label_value_bytes",
                limit: limits.max_label_value_bytes,
                observed: v.len(),
            });
        }
    }
    Ok(())
}

// ============================================================================
// Deterministic OTLP/JSON Metric & Span Export Model
// ============================================================================

/// OTLP/JSON `AnyValue` wrapper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpAnyValue {
    pub string_value: String,
}

/// OTLP/JSON `KeyValue` attribute entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpKeyValue {
    pub key: String,
    pub value: OtlpAnyValue,
}

/// OTLP/JSON `Resource` descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpResource {
    pub attributes: Vec<OtlpKeyValue>,
}

/// OTLP/JSON `InstrumentationScope` descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpInstrumentationScope {
    pub name: String,
    pub version: String,
}

/// OTLP/JSON `NumberDataPoint` (deterministic string-encoded timestamps & sorted attributes).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpNumberDataPoint {
    pub attributes: Vec<OtlpKeyValue>,
    pub time_unix_nano: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_int: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub as_double: Option<f64>,
}

/// OTLP/JSON `Gauge` metric payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpGauge {
    pub data_points: Vec<OtlpNumberDataPoint>,
}

/// OTLP/JSON `Sum` metric payload.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpSum {
    pub data_points: Vec<OtlpNumberDataPoint>,
    pub aggregation_temporality: u8,
    pub is_monotonic: bool,
}

/// OTLP/JSON `Metric` record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OtlpMetric {
    pub name: String,
    pub description: String,
    pub unit: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gauge: Option<OtlpGauge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sum: Option<OtlpSum>,
}

/// OTLP/JSON `ScopeMetrics` container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OtlpScopeMetrics {
    pub scope: OtlpInstrumentationScope,
    pub metrics: Vec<OtlpMetric>,
}

/// OTLP/JSON `ResourceMetrics` container.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpResourceMetrics {
    pub resource: OtlpResource,
    pub scope_metrics: Vec<OtlpScopeMetrics>,
}

/// OTLP/JSON `ExportMetricsServiceRequest` envelope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpMetricsExport {
    pub resource_metrics: Vec<OtlpResourceMetrics>,
}

/// OTLP/JSON span status object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpExportStatus {
    pub code: u8,
}

/// OTLP/JSON span record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpExportSpan {
    pub trace_id: String,
    pub span_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent_span_id: Option<String>,
    pub name: String,
    pub start_time_unix_nano: String,
    pub end_time_unix_nano: String,
    pub attributes: Vec<OtlpKeyValue>,
    pub status: OtlpExportStatus,
}

/// OTLP/JSON `ScopeSpans` container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OtlpScopeSpans {
    pub scope: OtlpInstrumentationScope,
    pub spans: Vec<OtlpExportSpan>,
}

/// OTLP/JSON `ResourceSpans` container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpResourceSpans {
    pub resource: OtlpResource,
    pub scope_spans: Vec<OtlpScopeSpans>,
}

/// OTLP/JSON `ExportTraceServiceRequest` envelope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OtlpTracesExport {
    pub resource_spans: Vec<OtlpResourceSpans>,
}

/// Converts an [`OpenMetricsExposition`] into a deterministic OTLP/JSON metrics export envelope.
#[must_use]
pub fn openmetrics_to_otlp_json_model(
    expo: &OpenMetricsExposition,
    service_name: &str,
    service_version: &str,
    default_time_unix_nano: u128,
) -> OtlpMetricsExport {
    let mut metrics = Vec::with_capacity(expo.families.len());
    for family in expo.families.values() {
        let mut points = Vec::with_capacity(family.samples.len());
        for sample in &family.samples {
            let attrs = btree_to_otlp_attrs(&sample.labels);
            let ts_nano = sample
                .timestamp_s
                .map(|s| {
                    if s.is_finite() && s >= 0.0 {
                        (s * 1_000_000_000.0) as u128
                    } else {
                        default_time_unix_nano
                    }
                })
                .unwrap_or(default_time_unix_nano);
            let (as_int, as_double) = match sample.value {
                MetricValue::Int(i) => (Some(i.to_string()), None),
                MetricValue::Float(f) => {
                    if f.is_finite() {
                        (None, Some(f))
                    } else {
                        (None, None)
                    }
                }
            };
            points.push(OtlpNumberDataPoint {
                attributes: attrs,
                time_unix_nano: ts_nano.to_string(),
                as_int,
                as_double,
            });
        }

        let (gauge, sum) = match family.metric_type {
            OpenMetricsType::Counter => (
                None,
                Some(OtlpSum {
                    data_points: points,
                    aggregation_temporality: 2, // AGGREGATION_TEMPORALITY_CUMULATIVE
                    is_monotonic: true,
                }),
            ),
            _ => (
                Some(OtlpGauge {
                    data_points: points,
                }),
                None,
            ),
        };

        metrics.push(OtlpMetric {
            name: family.name.clone(),
            description: family.help.clone().unwrap_or_default(),
            unit: family.unit.clone().unwrap_or_default(),
            gauge,
            sum,
        });
    }

    OtlpMetricsExport {
        resource_metrics: vec![OtlpResourceMetrics {
            resource: service_resource(service_name, service_version),
            scope_metrics: vec![OtlpScopeMetrics {
                scope: OtlpInstrumentationScope {
                    name: "gift-ops".to_owned(),
                    version: service_version.to_owned(),
                },
                metrics,
            }],
        }],
    }
}

/// Converts a [`OtlpTraceBatch`] into a deterministic OTLP/JSON trace export envelope.
#[must_use]
pub fn trace_batch_to_otlp_json_model(batch: &OtlpTraceBatch) -> OtlpTracesExport {
    let spans = batch
        .spans
        .iter()
        .map(|s| OtlpExportSpan {
            trace_id: s.trace_id.clone(),
            span_id: s.span_id.clone(),
            parent_span_id: s.parent_span_id.clone(),
            name: s.name.clone(),
            start_time_unix_nano: s.start_time_unix_nano.to_string(),
            end_time_unix_nano: s.end_time_unix_nano.to_string(),
            attributes: btree_to_otlp_attrs(&s.attributes),
            status: OtlpExportStatus {
                code: s.status as u8,
            },
        })
        .collect();

    OtlpTracesExport {
        resource_spans: vec![OtlpResourceSpans {
            resource: service_resource(&batch.service_name, &batch.service_version),
            scope_spans: vec![OtlpScopeSpans {
                scope: OtlpInstrumentationScope {
                    name: "gift-ops".to_owned(),
                    version: batch.service_version.clone(),
                },
                spans,
            }],
        }],
    }
}

/// Serializes any OTLP export model to deterministic canonical JSON.
pub fn to_deterministic_otlp_json<T: Serialize>(payload: &T) -> OpsResult<String> {
    serde_json::to_string(payload).map_err(OpsError::from)
}

fn service_resource(service_name: &str, service_version: &str) -> OtlpResource {
    let mut map = BTreeMap::new();
    map.insert("service.name".to_owned(), service_name.to_owned());
    map.insert("service.version".to_owned(), service_version.to_owned());
    OtlpResource {
        attributes: btree_to_otlp_attrs(&map),
    }
}

fn btree_to_otlp_attrs(map: &BTreeMap<String, String>) -> Vec<OtlpKeyValue> {
    map.iter()
        .map(|(k, v)| OtlpKeyValue {
            key: k.clone(),
            value: OtlpAnyValue {
                string_value: v.clone(),
            },
        })
        .collect()
}

#[cfg(test)]
mod otlp_openmetrics_tests {
    use super::*;
    use crate::control_plane_rt::{OtlpSpan, OtlpStatusCode};

    #[test]
    fn openmetrics_roundtrip_escaping_and_eof_enforcement() {
        let mut expo = OpenMetricsExposition::new();
        let limits = OpenMetricsLimits::default();

        let mut fam = MetricFamily::new("http_requests", OpenMetricsType::Counter);
        fam.help = Some("Requests with\nnewline and \\backslash".to_owned());
        fam.unit = Some("requests".to_owned());
        let mut labels = BTreeMap::new();
        labels.insert("path".to_owned(), "/a\"b\\c\nd".to_owned());
        labels.insert("method".to_owned(), "GET".to_owned());
        fam.samples.push(MetricSample {
            metric_name: "http_requests_total".to_owned(),
            labels,
            value: MetricValue::Int(42),
            timestamp_s: Some(1_700_000_000.5),
        });
        expo.declare_family(fam, &limits).expect("declare");

        let rendered = expo.serialize(&limits).expect("serialize");
        assert!(rendered.ends_with("# EOF\n"));
        assert!(rendered.contains("# TYPE http_requests counter\n"));
        assert!(
            rendered.contains("# HELP http_requests Requests with\\nnewline and \\\\backslash\n")
        );
        assert!(rendered.contains(
            "http_requests_total{method=\"GET\",path=\"/a\\\"b\\\\c\\nd\"} 42 1700000000.5\n"
        ));

        let parsed = OpenMetricsExposition::parse(&rendered, &limits).expect("parse");
        assert_eq!(parsed, expo);

        // Missing # EOF rejected
        let without_eof = rendered.strip_suffix("# EOF\n").expect("strip eof");
        let eof_err = OpenMetricsExposition::parse(without_eof, &limits).unwrap_err();
        assert_eq!(eof_err.diagnostic_code(), ERR_OPENMETRICS_MISSING_EOF);
    }

    #[test]
    fn openmetrics_cardinality_guard_enforced() {
        let tight = OpenMetricsLimits {
            max_families: 1,
            max_series_per_family: 1,
            max_labels_per_series: 1,
            max_label_value_bytes: 8,
        };
        let text = concat!(
            "# TYPE req counter\n",
            "req_total{a=\"ok\"} 1\n",
            "req_total{a=\"ok2\"} 2\n",
            "# EOF\n"
        );
        let err = OpenMetricsExposition::parse(text, &tight).unwrap_err();
        assert_eq!(err.diagnostic_code(), ERR_OPENMETRICS_CARDINALITY);
    }

    #[test]
    fn deterministic_otlp_json_metrics_and_spans() {
        let mut expo = OpenMetricsExposition::new();
        let limits = OpenMetricsLimits::default();
        let mut labels = BTreeMap::new();
        labels.insert("zone".to_owned(), "a".to_owned());
        expo.record_sample(
            "gift_jobs",
            MetricSample {
                metric_name: "gift_jobs".to_owned(),
                labels,
                value: MetricValue::Int(7),
                timestamp_s: None,
            },
            &limits,
        )
        .expect("record");

        let metrics_model = openmetrics_to_otlp_json_model(&expo, "giftd", "0.1.0", 123_456);
        let metrics_json_a = to_deterministic_otlp_json(&metrics_model).expect("json");
        let metrics_json_b = to_deterministic_otlp_json(&metrics_model).expect("json");
        assert_eq!(metrics_json_a, metrics_json_b);
        assert!(metrics_json_a.contains("\"resourceMetrics\""));
        assert!(metrics_json_a.contains("\"gift_jobs\""));

        let mut span_attrs = BTreeMap::new();
        span_attrs.insert("op".to_owned(), "publish".to_owned());
        let batch = OtlpTraceBatch {
            service_name: "giftd".to_owned(),
            service_version: "0.1.0".to_owned(),
            spans: vec![OtlpSpan {
                trace_id: "0123456789abcdef0123456789abcdef".to_owned(),
                span_id: "0123456789abcdef".to_owned(),
                parent_span_id: None,
                name: "atomic_publish".to_owned(),
                start_time_unix_nano: 100,
                end_time_unix_nano: 250,
                status: OtlpStatusCode::Ok,
                attributes: span_attrs,
            }],
        };
        let trace_model = trace_batch_to_otlp_json_model(&batch);
        let trace_json = to_deterministic_otlp_json(&trace_model).expect("trace json");
        assert!(trace_json.contains("\"resourceSpans\""));
        assert!(trace_json.contains("\"atomic_publish\""));
    }
}
