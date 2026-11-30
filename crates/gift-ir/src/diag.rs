//! Canonical Gift Core v1.0 diagnostic model (`DiagSeverity`, `DiagCode`, `Diagnostic`).
//!
//! Diagnostic code strings match `clean_spec_v1/machine/diagnostics_v1.json`.

use core::fmt;

use crate::span::DebugSpan;

/// Diagnostic severity level.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DiagSeverity {
    Error,
    Warning,
    Note,
}

impl DiagSeverity {
    /// Returns the canonical lowercase severity label.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        }
    }
}

impl fmt::Display for DiagSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Canonical Gift Core v1.0 diagnostic codes (`diagnostics_v1.json`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DiagCode {
    // 01_lexer / 01_syntax / 01_lint
    ELexBidi,
    ELexCr,
    ELexDoubleUnderscore,
    ELexNoAt,
    ELexNoBlockComment,
    ELexNoOptChain,
    ELexNoSemi,
    ELintInvalidDirective,
    ESynChainAssign,
    ESynLoopCtrlOutside,
    ESynNoMacro,
    ESynNoUnsafe,
    ESynWildcardImport,

    // 02_abi / 02_types / 02_zones / 02_effects / 02_visibility / 02_secret
    EAbiLinearZstForbidden,
    EAbiSecretExport,
    EApiAmbiguousStrLen,
    ECapNoCodec,
    ECapNotPersisted,
    ECapNotSend,
    ECohCycle,
    ECohOrphan,
    ECohOverlap,
    EConstCycle,
    EEffLinearMultishot,
    EEffNonterm,
    ELayInfSize,
    EModPkgCycle,
    EMonoLimitExceeded,
    EPortNotObjSafe,
    EResModValCollision,
    ESecExposeCps,
    ESecForbiddenImpl,
    ESecPcPersist,
    EStrRawSlice,
    ETypAmbiguous,
    ETypBreakMix,
    ETypPolyRecursion,
    EVisExportCollision,
    EVisFacadeNonExport,
    EVisLeak,
    EVisManifestDrift,
    EVisPrivateField,
    EVisPrivateItem,
    EZoneBoundary,
    EZoneCaptureViolation,
    EZonePtrintForbidden,

    // 03_memory / 03_concurrency
    EMemAtomicZone,
    EMemDisjointFail,
    EMemDmaTierViolation,
    EMemForkLinearUnrecoverable,
    EMemForkUninterruptibleFfi,
    EMemFrozenviewInteriormut,
    EMemLinearEarlyExit,
    EMemLinearSplitState,
    EMemLoanLimit,
    EMemLoopBorrowConflict,
    EMemMoveWhileBorrowed,
    EMemOrderingIllegal,
    EMemParLinearCapture,
    EMemPartialLoop,
    EMemPromoteForbidden,
    EMemPurefrozenViolation,
    EMemStackBound,
    EMemViewEscape,

    // 04_decide
    EDecideAmbiguous,
    EDecideFuelExhausted,
    EDecideUnsat,

    // 05_ct / 05_runtime
    ECtIndirectCall,
    ECtNoHwDit,
    EObsSecretLeak,
    ETimeWallInDeadline,
    EUpgIdempotencyEpoch,

    // 06_gfc3 / 06_tcb / 06_ddc
    EDdcHashMismatch,
    EGfc3BadHeader,
    EGfc3FarkasSign,
    EGfc3MissingAntiTaut,
    EGfc3OverlongVarint,
    EGfc3Quota,
    EGfc3ResCons,
    EGfc3VcMismatch,
    EMuxExtMask,
    ETcbOutDegree,
    ETcbSelfCert,
    ETcbUnsafe,
    EVerLaunder,
    EVerWallclockBanned,

    // 08_pkg / 08_testing / 09_star11
    ELicForbidden,
    EPkgCapEscape,
    EPkgCapExceeded,
    EPkgEffectMismatch,
    EPkgKeyCollision,
    ERegrOrphan,
    EStar11Coupling,
    ETestDomainLeak,
    ETestOrphanWhitebox,

    // Warnings
    WDecideAmbiguous,
    WMemFalseSharing,
    WSecTerminationChannel,
}

impl DiagCode {
    /// Returns the exact canonical string identifier (e.g. `"E-LEX-DOUBLE-UNDERSCORE"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ELexBidi => "E-LEX-BIDI",
            Self::ELexCr => "E-LEX-CR",
            Self::ELexDoubleUnderscore => "E-LEX-DOUBLE-UNDERSCORE",
            Self::ELexNoAt => "E-LEX-NO-AT",
            Self::ELexNoBlockComment => "E-LEX-NO-BLOCK-COMMENT",
            Self::ELexNoOptChain => "E-LEX-NO-OPT-CHAIN",
            Self::ELexNoSemi => "E-LEX-NO-SEMI",
            Self::ELintInvalidDirective => "E-LINT-INVALID-DIRECTIVE",
            Self::ESynChainAssign => "E-SYN-CHAIN-ASSIGN",
            Self::ESynLoopCtrlOutside => "E-SYN-LOOP-CTRL-OUTSIDE",
            Self::ESynNoMacro => "E-SYN-NO-MACRO",
            Self::ESynNoUnsafe => "E-SYN-NO-UNSAFE",
            Self::ESynWildcardImport => "E-SYN-WILDCARD-IMPORT",
            Self::EAbiLinearZstForbidden => "E-ABI-LINEAR-ZST-FORBIDDEN",
            Self::EAbiSecretExport => "E-ABI-SECRET-EXPORT",
            Self::EApiAmbiguousStrLen => "E-API-AMBIGUOUS-STR-LEN",
            Self::ECapNoCodec => "E-CAP-NO-CODEC",
            Self::ECapNotPersisted => "E-CAP-NOT-PERSISTED",
            Self::ECapNotSend => "E-CAP-NOT-SEND",
            Self::ECohCycle => "E-COH-CYCLE",
            Self::ECohOrphan => "E-COH-ORPHAN",
            Self::ECohOverlap => "E-COH-OVERLAP",
            Self::EConstCycle => "E-CONST-CYCLE",
            Self::EEffLinearMultishot => "E-EFF-LINEAR-MULTISHOT",
            Self::EEffNonterm => "E-EFF-NONTERM",
            Self::ELayInfSize => "E-LAY-INF-SIZE",
            Self::EModPkgCycle => "E-MOD-PKG-CYCLE",
            Self::EMonoLimitExceeded => "E-MONO-LIMIT-EXCEEDED",
            Self::EPortNotObjSafe => "E-PORT-NOT-OBJ-SAFE",
            Self::EResModValCollision => "E-RES-MOD-VAL-COLLISION",
            Self::ESecExposeCps => "E-SEC-EXPOSE-CPS",
            Self::ESecForbiddenImpl => "E-SEC-FORBIDDEN-IMPL",
            Self::ESecPcPersist => "E-SEC-PC-PERSIST",
            Self::EStrRawSlice => "E-STR-RAW-SLICE",
            Self::ETypAmbiguous => "E-TYP-AMBIGUOUS",
            Self::ETypBreakMix => "E-TYP-BREAK-MIX",
            Self::ETypPolyRecursion => "E-TYP-POLY-RECURSION",
            Self::EVisExportCollision => "E-VIS-EXPORT-COLLISION",
            Self::EVisFacadeNonExport => "E-VIS-FACADE-NON-EXPORT",
            Self::EVisLeak => "E-VIS-LEAK",
            Self::EVisManifestDrift => "E-VIS-MANIFEST-DRIFT",
            Self::EVisPrivateField => "E-VIS-PRIVATE-FIELD",
            Self::EVisPrivateItem => "E-VIS-PRIVATE-ITEM",
            Self::EZoneBoundary => "E-ZONE-BOUNDARY",
            Self::EZoneCaptureViolation => "E-ZONE-CAPTURE-VIOLATION",
            Self::EZonePtrintForbidden => "E-ZONE-PTRINT-FORBIDDEN",
            Self::EMemAtomicZone => "E-MEM-ATOMIC-ZONE",
            Self::EMemDisjointFail => "E-MEM-DISJOINT-FAIL",
            Self::EMemDmaTierViolation => "E-MEM-DMA-TIER-VIOLATION",
            Self::EMemForkLinearUnrecoverable => "E-MEM-FORK-LINEAR-UNRECOVERABLE",
            Self::EMemForkUninterruptibleFfi => "E-MEM-FORK-UNINTERRUPTIBLE-FFI",
            Self::EMemFrozenviewInteriormut => "E-MEM-FROZENVIEW-INTERIORMUT",
            Self::EMemLinearEarlyExit => "E-MEM-LINEAR-EARLY-EXIT",
            Self::EMemLinearSplitState => "E-MEM-LINEAR-SPLIT-STATE",
            Self::EMemLoanLimit => "E-MEM-LOAN-LIMIT",
            Self::EMemLoopBorrowConflict => "E-MEM-LOOP-BORROW-CONFLICT",
            Self::EMemMoveWhileBorrowed => "E-MEM-MOVE-WHILE-BORROWED",
            Self::EMemOrderingIllegal => "E-MEM-ORDERING-ILLEGAL",
            Self::EMemParLinearCapture => "E-MEM-PAR-LINEAR-CAPTURE",
            Self::EMemPartialLoop => "E-MEM-PARTIAL-LOOP",
            Self::EMemPromoteForbidden => "E-MEM-PROMOTE-FORBIDDEN",
            Self::EMemPurefrozenViolation => "E-MEM-PUREFROZEN-VIOLATION",
            Self::EMemStackBound => "E-MEM-STACK-BOUND",
            Self::EMemViewEscape => "E-MEM-VIEW-ESCAPE",
            Self::EDecideAmbiguous => "E-DECIDE-AMBIGUOUS",
            Self::EDecideFuelExhausted => "E-DECIDE-FUEL-EXHAUSTED",
            Self::EDecideUnsat => "E-DECIDE-UNSAT",
            Self::ECtIndirectCall => "E-CT-INDIRECT-CALL",
            Self::ECtNoHwDit => "E-CT-NO-HW-DIT",
            Self::EObsSecretLeak => "E-OBS-SECRET-LEAK",
            Self::ETimeWallInDeadline => "E-TIME-WALL-IN-DEADLINE",
            Self::EUpgIdempotencyEpoch => "E-UPG-IDEMPOTENCY-EPOCH",
            Self::EDdcHashMismatch => "E-DDC-HASH-MISMATCH",
            Self::EGfc3BadHeader => "E-GFC3-BAD-HEADER",
            Self::EGfc3FarkasSign => "E-GFC3-FARKAS-SIGN",
            Self::EGfc3MissingAntiTaut => "E-GFC3-MISSING-ANTI-TAUT",
            Self::EGfc3OverlongVarint => "E-GFC3-OVERLONG-VARINT",
            Self::EGfc3Quota => "E-GFC3-QUOTA",
            Self::EGfc3ResCons => "E-GFC3-RES-CONS",
            Self::EGfc3VcMismatch => "E-GFC3-VC-MISMATCH",
            Self::EMuxExtMask => "E-MUX-EXT-MASK",
            Self::ETcbOutDegree => "E-TCB-OUT-DEGREE",
            Self::ETcbSelfCert => "E-TCB-SELF-CERT",
            Self::ETcbUnsafe => "E-TCB-UNSAFE",
            Self::EVerLaunder => "E-VER-LAUNDER",
            Self::EVerWallclockBanned => "E-VER-WALLCLOCK-BANNED",
            Self::ELicForbidden => "E-LIC-FORBIDDEN",
            Self::EPkgCapEscape => "E-PKG-CAP-ESCAPE",
            Self::EPkgCapExceeded => "E-PKG-CAP-EXCEEDED",
            Self::EPkgEffectMismatch => "E-PKG-EFFECT-MISMATCH",
            Self::EPkgKeyCollision => "E-PKG-KEY-COLLISION",
            Self::ERegrOrphan => "E-REGR-ORPHAN",
            Self::EStar11Coupling => "E-STAR11-COUPLING",
            Self::ETestDomainLeak => "E-TEST-DOMAIN-LEAK",
            Self::ETestOrphanWhitebox => "E-TEST-ORPHAN-WHITEBOX",
            Self::WDecideAmbiguous => "W-DECIDE-AMBIGUOUS",
            Self::WMemFalseSharing => "W-MEM-FALSE-SHARING",
            Self::WSecTerminationChannel => "W-SEC-TERMINATION-CHANNEL",
        }
    }

    /// Returns the normative default severity for this diagnostic code.
    #[must_use]
    pub const fn default_severity(self) -> DiagSeverity {
        match self {
            Self::WDecideAmbiguous | Self::WMemFalseSharing | Self::WSecTerminationChannel => {
                DiagSeverity::Warning
            }
            _ => DiagSeverity::Error,
        }
    }
}

impl fmt::Display for DiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured compiler/verifier diagnostic anchored to a [`DebugSpan`].
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Diagnostic {
    pub code: DiagCode,
    pub severity: DiagSeverity,
    pub span: DebugSpan,
    pub message: String,
    pub fix_hint: Option<String>,
}

impl Diagnostic {
    /// Creates a diagnostic using the code's default severity.
    #[must_use]
    pub fn new(code: DiagCode, span: DebugSpan, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: code.default_severity(),
            span,
            message: message.into(),
            fix_hint: None,
        }
    }

    /// Creates an error diagnostic explicitly.
    #[must_use]
    pub fn error(code: DiagCode, span: DebugSpan, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: DiagSeverity::Error,
            span,
            message: message.into(),
            fix_hint: None,
        }
    }

    /// Creates a warning diagnostic explicitly.
    #[must_use]
    pub fn warning(code: DiagCode, span: DebugSpan, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: DiagSeverity::Warning,
            span,
            message: message.into(),
            fix_hint: None,
        }
    }

    /// Attaches an optional single-step repair hint.
    #[must_use]
    pub fn with_fix_hint(mut self, hint: impl Into<String>) -> Self {
        self.fix_hint = Some(hint.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn core_diagnostic_codes_and_severities() {
        assert_eq!(DiagCode::ELexDoubleUnderscore.as_str(), "E-LEX-DOUBLE-UNDERSCORE");
        assert_eq!(DiagCode::ELexBidi.as_str(), "E-LEX-BIDI");
        assert_eq!(DiagCode::EGfc3MissingAntiTaut.as_str(), "E-GFC3-MISSING-ANTI-TAUT");
        assert_eq!(DiagCode::EZoneBoundary.as_str(), "E-ZONE-BOUNDARY");
        assert_eq!(DiagCode::EPkgCapEscape.as_str(), "E-PKG-CAP-ESCAPE");

        assert_eq!(DiagCode::EZoneBoundary.default_severity(), DiagSeverity::Error);
        assert_eq!(DiagCode::WMemFalseSharing.default_severity(), DiagSeverity::Warning);

        let span = DebugSpan::new(0, 8).expect("valid span");
        let diag = Diagnostic::new(
            DiagCode::ELexDoubleUnderscore,
            span,
            "double underscore identifier is reserved",
        )
        .with_fix_hint("rename identifier without leading `__`");
        assert_eq!(diag.severity, DiagSeverity::Error);
        assert_eq!(diag.code.to_string(), "E-LEX-DOUBLE-UNDERSCORE");
        assert!(diag.fix_hint.is_some());
    }
}
