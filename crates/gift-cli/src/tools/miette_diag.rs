// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M5)
#![forbid(unsafe_code)]

//! `miette` structured diagnostic renderer for `giftc` (`#[cfg(feature = "sota-wheels")]`).
//!
//! Uses `miette::Diagnostic`, `miette::NamedSource`, `miette::MietteDiagnostic`,
//! `miette::NarratableReportHandler`, and `miette::JSONReportHandler` to emit
//! deterministic ANSI-free source-snippet diagnostics and structured JSON reports.

use miette::{
    Diagnostic, JSONReportHandler, LabeledSpan, MietteDiagnostic, NamedSource,
    NarratableReportHandler, Report, ReportHandler as _, Severity, SourceSpan,
};
use std::error::Error;
use std::fmt;

/// Structured `miette::Diagnostic` carrying source name, source text, span, and remediation hint.
#[derive(Debug, Clone)]
pub struct GiftCliMietteDiagnostic {
    code: String,
    severity: Severity,
    message: String,
    help: Option<String>,
    source_code: NamedSource<String>,
    span: SourceSpan,
    label: String,
}

impl GiftCliMietteDiagnostic {
    /// Builds a new `GiftCliMietteDiagnostic` with clamped source span bounds.
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        source_name: impl Into<String>,
        source_text: impl Into<String>,
    ) -> Self {
        let src = source_text.into();
        let src_len = src.len();
        let span = SourceSpan::new(0usize.into(), src_len.min(1));
        Self {
            code: code.into(),
            severity: Severity::Error,
            message: message.into(),
            help: None,
            source_code: NamedSource::new(source_name, src),
            span,
            label: "here".to_string(),
        }
    }

    /// Attaches a byte-offset span and label clamped to the source buffer length.
    pub fn with_span(mut self, offset: usize, len: usize, label: impl Into<String>) -> Self {
        let src_len = self.source_code.inner().len();
        let clamped_start = offset.min(src_len);
        let clamped_len = len.min(src_len.saturating_sub(clamped_start));
        self.span = SourceSpan::new(clamped_start.into(), clamped_len);
        self.label = label.into();
        self
    }

    /// Attaches a remediation help hint.
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }
}

impl fmt::Display for GiftCliMietteDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl Error for GiftCliMietteDiagnostic {}

impl Diagnostic for GiftCliMietteDiagnostic {
    fn code<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        Some(Box::new(&self.code))
    }

    fn severity(&self) -> Option<Severity> {
        Some(self.severity)
    }

    fn help<'a>(&'a self) -> Option<Box<dyn fmt::Display + 'a>> {
        self.help
            .as_ref()
            .map(|h| Box::new(h) as Box<dyn fmt::Display + 'a>)
    }

    fn source_code(&self) -> Option<&dyn miette::SourceCode> {
        Some(&self.source_code)
    }

    fn labels(&self) -> Option<Box<dyn Iterator<Item = LabeledSpan> + '_>> {
        let label = if self.label.is_empty() {
            None
        } else {
            Some(self.label.clone())
        };
        Some(Box::new(std::iter::once(
            LabeledSpan::new_primary_with_span(label, self.span),
        )))
    }
}

/// Renders any `miette::Diagnostic` with `miette::NarratableReportHandler`.
pub fn render_narratable_report(diag: &GiftCliMietteDiagnostic) -> String {
    let mut rendered = String::new();
    let handler = NarratableReportHandler::new();
    let _ = handler.debug(diag, &mut rendered);
    rendered
}

/// Renders a `GiftCliMietteDiagnostic` as a `miette::JSONReportHandler` JSON string.
pub fn render_json_report(diag: &GiftCliMietteDiagnostic) -> String {
    let mut rendered = String::new();
    let handler = JSONReportHandler::new();
    let _ = handler.debug(diag, &mut rendered);
    rendered
}

/// Renders a diagnostic snippet from components via `MietteDiagnostic`, `NamedSource`, and `Report`.
pub fn render_diagnostic_snippet(
    code: &str,
    message: &str,
    source_name: &str,
    source_text: &str,
) -> String {
    let src_len = source_text.len();
    let span = SourceSpan::new(0usize.into(), src_len.min(1));
    let miette_diag = MietteDiagnostic::new(message.to_string())
        .with_code(code.to_string())
        .with_severity(Severity::Error)
        .with_labels(vec![LabeledSpan::new_primary_with_span(
            Some("diagnostic site".to_string()),
            span,
        )]);
    let named = NamedSource::new(source_name.to_string(), source_text.to_string());
    let report = Report::new(miette_diag).with_source_code(named);

    let mut out = String::new();
    let handler = NarratableReportHandler::new();
    let _ = handler.render_report(&mut out, report.as_ref());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ERR_CLI_MIETTE_TEST: &str = "E-SYN-TEST";

    #[test]
    fn renders_narratable_and_json_miette_reports() {
        let diag = GiftCliMietteDiagnostic::new(
            ERR_CLI_MIETTE_TEST,
            "unexpected legacy token",
            "sample.gift",
            "fn main() -> Int { 42 }\n",
        )
        .with_span(3, 4, "function identifier")
        .with_help("Use canonical P-1 22-keyword syntax.");

        let narratable = render_narratable_report(&diag);
        assert!(narratable.contains(ERR_CLI_MIETTE_TEST));
        assert!(narratable.contains("sample.gift"));
        assert!(narratable.contains("function identifier"));
        assert!(narratable.contains("Use canonical P-1 22-keyword syntax."));

        let json = render_json_report(&diag);
        assert!(json.contains(ERR_CLI_MIETTE_TEST));
        assert!(json.contains("unexpected legacy token"));

        let snippet = render_diagnostic_snippet(
            ERR_CLI_MIETTE_TEST,
            "parse check failed",
            "demo.gift",
            "@bad\nfn main() -> Int { 1 }\n",
        );
        assert!(snippet.contains(ERR_CLI_MIETTE_TEST));
        assert!(snippet.contains("demo.gift"));
    }
}
