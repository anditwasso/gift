// @spec(SPEC-M1)
// @adr(ADR-072, ADR-073)
#![forbid(unsafe_code)]

//! Legacy Frontend Compatibility & Retirement Isolation Layer (ADR-072 / ADR-073).
//!
//! Isolates the three historical Gift frontend generations (`omega_*`, `unified_*`,
//! and direct `v27_unified_*` consumers) behind an explicit retirement registry
//! (`LEGACY_FRONTEND_RETIREMENT_TABLE`) and `#[deprecated]` compatibility shims that
//! route all legacy invocations directly into the canonical P-1 frontend facade
//! (`frontend::p1_canonical`).

use crate::spine_driver::SpineP1FullReport;
use crate::v27_unified_cst::CstProgram;
use crate::v27_unified_lexer::LexOutput;

/// Historical frontend lineage consolidated under `frontend::p1_canonical`
/// (ADR-072 / ADR-073).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LegacyFrontendOrigin {
    /// Generation 1: Omega frontend (`omega_lexer`, `omega_elaborator`, `omega_fmt`).
    Omega,
    /// Generation 2: Pre-P-1 Unified frontend (`unified_lexer`, `unified_cst`,
    /// `unified_direct_lower`, `unified_check_pipeline::run_full_deep_check`).
    Unified,
    /// Generation 3: Direct `v27_unified_*` modules (`v27_unified_lexer`,
    /// `v27_unified_cst`, `v27_unified_direct_lower`), now encapsulated behind
    /// the canonical `frontend::p1_canonical` facade.
    V27Unified,
}

impl LegacyFrontendOrigin {
    /// Stable prefix tag identifying the historical frontend family.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Omega => "omega_*",
            Self::Unified => "unified_*",
            Self::V27Unified => "v27_unified_*",
        }
    }
}

/// Single retirement mapping record linking a legacy frontend module or entry point
/// to its authoritative P-1 replacement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegacyFrontendRetirementEntry {
    pub origin: LegacyFrontendOrigin,
    pub legacy_module: &'static str,
    pub canonical_replacement: &'static str,
    pub retirement_status: &'static str,
    pub adr_reference: &'static str,
}

/// Authoritative convergence table mapping all three historical frontend lineages
/// (`omega_*`, `unified_*`, `v27_unified_*`) onto `frontend::p1_canonical`.
pub const LEGACY_FRONTEND_RETIREMENT_TABLE: &[LegacyFrontendRetirementEntry] = &[
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Omega,
        legacy_module: "frontend::omega_lexer",
        canonical_replacement: "frontend::p1_canonical::P1CanonicalFrontend::lex_p1",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Omega,
        legacy_module: "frontend::omega_elaborator",
        canonical_replacement: "frontend::p1_canonical::P1CanonicalFrontend::lower_p1_program",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Omega,
        legacy_module: "frontend::omega_fmt",
        canonical_replacement: "frontend::formatter",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Unified,
        legacy_module: "frontend::unified_lexer",
        canonical_replacement: "frontend::p1_canonical::P1CanonicalFrontend::lex_p1",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Unified,
        legacy_module: "frontend::unified_cst",
        canonical_replacement: "frontend::p1_canonical::P1CanonicalFrontend::parse_p1_cst",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Unified,
        legacy_module: "frontend::unified_direct_lower",
        canonical_replacement: "frontend::p1_canonical::P1CanonicalFrontend::lower_p1_program",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::Unified,
        legacy_module: "frontend::unified_check_pipeline::run_full_deep_check",
        canonical_replacement: "frontend::unified_check_pipeline::check_p1_canonical_pipeline",
        retirement_status: "deprecated_compat_routed",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::V27Unified,
        legacy_module: "frontend::v27_unified_lexer",
        canonical_replacement: "frontend::p1_canonical::lex",
        retirement_status: "encapsulated_under_p1_canonical",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::V27Unified,
        legacy_module: "frontend::v27_unified_cst",
        canonical_replacement: "frontend::p1_canonical::parse",
        retirement_status: "encapsulated_under_p1_canonical",
        adr_reference: "ADR-072/ADR-073",
    },
    LegacyFrontendRetirementEntry {
        origin: LegacyFrontendOrigin::V27Unified,
        legacy_module: "frontend::v27_unified_direct_lower",
        canonical_replacement: "frontend::p1_canonical::lower_p1_source_direct",
        retirement_status: "encapsulated_under_p1_canonical",
        adr_reference: "ADR-072/ADR-073",
    },
];

/// Look up the retirement mapping record for a given legacy module path.
pub fn lookup_retirement_entry(legacy_module: &str) -> Option<&'static LegacyFrontendRetirementEntry> {
    LEGACY_FRONTEND_RETIREMENT_TABLE
        .iter()
        .find(|entry| entry.legacy_module == legacy_module)
}

/// Return all retirement records belonging to a specific historical frontend lineage.
pub fn retirement_entries_for_origin(
    origin: LegacyFrontendOrigin,
) -> Vec<&'static LegacyFrontendRetirementEntry> {
    LEGACY_FRONTEND_RETIREMENT_TABLE
        .iter()
        .filter(|entry| entry.origin == origin)
        .collect()
}

// ============================================================================
// Deprecated Compatibility Shims -> Canonical P-1 Frontend
// ============================================================================

/// Route a legacy lexer call to the canonical P-1 lexer.
#[deprecated(note = "Superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compat_lex_to_p1(origin: LegacyFrontendOrigin, source: &str) -> LexOutput {
    let _ = origin;
    super::p1_canonical::P1CanonicalFrontend::new().lex_p1(source)
}

/// Route a legacy CST parse call to the canonical P-1 LL(1) CST parser.
#[deprecated(note = "Superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compat_parse_cst_to_p1(
    origin: LegacyFrontendOrigin,
    source: &str,
) -> Result<CstProgram, Vec<String>> {
    let _ = origin;
    super::p1_canonical::P1CanonicalFrontend::new().parse_p1_cst(source)
}

/// Route a legacy direct-lowering call to the canonical P-1 direct lowerer.
#[deprecated(note = "Superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compat_lower_to_p1_program(
    origin: LegacyFrontendOrigin,
    source: &str,
) -> Result<crate::Program, Vec<String>> {
    let _ = origin;
    super::p1_canonical::P1CanonicalFrontend::new().lower_p1_program(source)
}

/// Route a legacy check call to the canonical P-1 Single-Spine checker (Stages 1–5).
#[deprecated(note = "Superseded by frontend::p1_canonical (ADR-072/ADR-073)")]
pub fn compat_check_to_p1_spine(
    origin: LegacyFrontendOrigin,
    module_name: &str,
    source: &str,
) -> Result<SpineP1FullReport, Vec<String>> {
    let _ = origin;
    super::p1_canonical::P1CanonicalFrontend::new().check_p1_end_to_end(module_name, source)
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
#[allow(deprecated)]
mod tests {
    use super::*;

    const COMPAT_P1_SAMPLE: &str = "\
type Account { balance: Int }
unit Vault { total: Int }
fn deposit(a: Int, amt: Int) -> Int {
    bind next = a + amt
    next
}
";

    #[test]
    fn retirement_table_covers_all_three_legacy_frontends() {
        assert!(!retirement_entries_for_origin(LegacyFrontendOrigin::Omega).is_empty());
        assert!(!retirement_entries_for_origin(LegacyFrontendOrigin::Unified).is_empty());
        assert!(!retirement_entries_for_origin(LegacyFrontendOrigin::V27Unified).is_empty());

        assert_eq!(LegacyFrontendOrigin::Omega.prefix(), "omega_*");
        assert_eq!(LegacyFrontendOrigin::Unified.prefix(), "unified_*");
        assert_eq!(LegacyFrontendOrigin::V27Unified.prefix(), "v27_unified_*");

        let entry = lookup_retirement_entry("frontend::omega_lexer")
            .expect("omega_lexer must be listed in LEGACY_FRONTEND_RETIREMENT_TABLE");
        assert_eq!(entry.origin, LegacyFrontendOrigin::Omega);
        assert!(entry.canonical_replacement.contains("p1_canonical"));
    }

    #[test]
    fn compat_shims_delegate_cleanly_to_p1_canonical_frontend() {
        let lex_out = compat_lex_to_p1(LegacyFrontendOrigin::Omega, COMPAT_P1_SAMPLE);
        assert!(lex_out.diagnostics.is_empty());

        let cst = compat_parse_cst_to_p1(LegacyFrontendOrigin::Unified, COMPAT_P1_SAMPLE)
            .expect("compat CST shim must parse canonical P-1 source");
        assert_eq!(cst.items.len(), 3);

        let prog = compat_lower_to_p1_program(LegacyFrontendOrigin::V27Unified, COMPAT_P1_SAMPLE)
            .expect("compat lowering shim must produce core Program IR");
        assert_eq!(prog.records.len(), 2);
        assert_eq!(prog.functions.len(), 1);

        let report = compat_check_to_p1_spine(
            LegacyFrontendOrigin::Unified,
            "legacy_compat_demo",
            COMPAT_P1_SAMPLE,
        )
        .expect("compat spine check shim must pass Stages 1–5");
        assert_eq!(report.hir_types, 1);
        assert_eq!(report.hir_units, 1);
        assert_eq!(report.hir_fns, 1);
        assert!(report.wall2_tag.starts_with("GFC1-V2-P1:"));
    }
}
