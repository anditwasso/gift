//! Canonical Gift Core v1.0 diagnostic taxonomy (`DiagCode`, `DiagSeverity`,
//! `Diagnostic`, `DiagnosticBag`), legacy 231-to-98 crosswalk, and pure-Rust
//! OASIS SARIF 2.1.0 serializer.
//!
//! All 98 diagnostic codes, subsystems, severities, and summaries strictly match
//! `spec/machine/diagnostics_v1.json`, and the legacy crosswalk matches
//! `spec/machine/repo_fused/repo_diagnostics_crosswalk.json`.

use core::fmt;
use std::collections::BTreeSet;
use std::fmt::Write as _;

use crate::span::{LineIndex, Span};

/// Diagnostic severity level.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DiagSeverity {
    Error,
    Warning,
    Note,
}

impl DiagSeverity {
    /// Returns the canonical lowercase severity label (also matching SARIF 2.1.0 `level`).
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

/// Canonical Gift Core v1.0 diagnostic codes (exact 98 codes from `diagnostics_v1.json`).
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum DiagCode {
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
    ECtIndirectCall,
    ECtNoHwDit,
    EDdcHashMismatch,
    EDecideAmbiguous,
    EDecideFuelExhausted,
    EDecideUnsat,
    EEffLinearMultishot,
    EEffNonterm,
    EGfc3BadHeader,
    EGfc3FarkasSign,
    EGfc3MissingAntiTaut,
    EGfc3OverlongVarint,
    EGfc3Quota,
    EGfc3ResCons,
    EGfc3VcMismatch,
    ELayInfSize,
    ELexBidi,
    ELexCr,
    ELexDoubleUnderscore,
    ELexNoAt,
    ELexNoBlockComment,
    ELexNoOptChain,
    ELexNoSemi,
    ELicForbidden,
    ELintInvalidDirective,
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
    EModPkgCycle,
    EMonoLimitExceeded,
    EMuxExtMask,
    EObsSecretLeak,
    EPkgCapEscape,
    EPkgCapExceeded,
    EPkgEffectMismatch,
    EPkgKeyCollision,
    EPortNotObjSafe,
    ERegrOrphan,
    EResModValCollision,
    ESecExposeCps,
    ESecForbiddenImpl,
    ESecPcPersist,
    EStar11Coupling,
    EStrRawSlice,
    ESynChainAssign,
    ESynLoopCtrlOutside,
    ESynNoMacro,
    ESynNoUnsafe,
    ESynWildcardImport,
    ETcbOutDegree,
    ETcbSelfCert,
    ETcbUnsafe,
    ETestDomainLeak,
    ETestOrphanWhitebox,
    ETimeWallInDeadline,
    ETypAmbiguous,
    ETypBreakMix,
    ETypPolyRecursion,
    EUpgIdempotencyEpoch,
    EVerLaunder,
    EVerWallclockBanned,
    EVisExportCollision,
    EVisFacadeNonExport,
    EVisLeak,
    EVisManifestDrift,
    EVisPrivateField,
    EVisPrivateItem,
    EZoneBoundary,
    EZoneCaptureViolation,
    EZonePtrintForbidden,
    WDecideAmbiguous,
    WMemFalseSharing,
    WSecTerminationChannel,
}

impl DiagCode {
    /// All 98 canonical Gift Core v1.0 diagnostic codes in sorted order.
    pub const ALL: [Self; 98] = [
        Self::EAbiLinearZstForbidden,
        Self::EAbiSecretExport,
        Self::EApiAmbiguousStrLen,
        Self::ECapNoCodec,
        Self::ECapNotPersisted,
        Self::ECapNotSend,
        Self::ECohCycle,
        Self::ECohOrphan,
        Self::ECohOverlap,
        Self::EConstCycle,
        Self::ECtIndirectCall,
        Self::ECtNoHwDit,
        Self::EDdcHashMismatch,
        Self::EDecideAmbiguous,
        Self::EDecideFuelExhausted,
        Self::EDecideUnsat,
        Self::EEffLinearMultishot,
        Self::EEffNonterm,
        Self::EGfc3BadHeader,
        Self::EGfc3FarkasSign,
        Self::EGfc3MissingAntiTaut,
        Self::EGfc3OverlongVarint,
        Self::EGfc3Quota,
        Self::EGfc3ResCons,
        Self::EGfc3VcMismatch,
        Self::ELayInfSize,
        Self::ELexBidi,
        Self::ELexCr,
        Self::ELexDoubleUnderscore,
        Self::ELexNoAt,
        Self::ELexNoBlockComment,
        Self::ELexNoOptChain,
        Self::ELexNoSemi,
        Self::ELicForbidden,
        Self::ELintInvalidDirective,
        Self::EMemAtomicZone,
        Self::EMemDisjointFail,
        Self::EMemDmaTierViolation,
        Self::EMemForkLinearUnrecoverable,
        Self::EMemForkUninterruptibleFfi,
        Self::EMemFrozenviewInteriormut,
        Self::EMemLinearEarlyExit,
        Self::EMemLinearSplitState,
        Self::EMemLoanLimit,
        Self::EMemLoopBorrowConflict,
        Self::EMemMoveWhileBorrowed,
        Self::EMemOrderingIllegal,
        Self::EMemParLinearCapture,
        Self::EMemPartialLoop,
        Self::EMemPromoteForbidden,
        Self::EMemPurefrozenViolation,
        Self::EMemStackBound,
        Self::EMemViewEscape,
        Self::EModPkgCycle,
        Self::EMonoLimitExceeded,
        Self::EMuxExtMask,
        Self::EObsSecretLeak,
        Self::EPkgCapEscape,
        Self::EPkgCapExceeded,
        Self::EPkgEffectMismatch,
        Self::EPkgKeyCollision,
        Self::EPortNotObjSafe,
        Self::ERegrOrphan,
        Self::EResModValCollision,
        Self::ESecExposeCps,
        Self::ESecForbiddenImpl,
        Self::ESecPcPersist,
        Self::EStar11Coupling,
        Self::EStrRawSlice,
        Self::ESynChainAssign,
        Self::ESynLoopCtrlOutside,
        Self::ESynNoMacro,
        Self::ESynNoUnsafe,
        Self::ESynWildcardImport,
        Self::ETcbOutDegree,
        Self::ETcbSelfCert,
        Self::ETcbUnsafe,
        Self::ETestDomainLeak,
        Self::ETestOrphanWhitebox,
        Self::ETimeWallInDeadline,
        Self::ETypAmbiguous,
        Self::ETypBreakMix,
        Self::ETypPolyRecursion,
        Self::EUpgIdempotencyEpoch,
        Self::EVerLaunder,
        Self::EVerWallclockBanned,
        Self::EVisExportCollision,
        Self::EVisFacadeNonExport,
        Self::EVisLeak,
        Self::EVisManifestDrift,
        Self::EVisPrivateField,
        Self::EVisPrivateItem,
        Self::EZoneBoundary,
        Self::EZoneCaptureViolation,
        Self::EZonePtrintForbidden,
        Self::WDecideAmbiguous,
        Self::WMemFalseSharing,
        Self::WSecTerminationChannel,
    ];

    /// Returns the exact canonical string identifier (e.g. `"E-LEX-DOUBLE-UNDERSCORE"`).
    #[must_use]
    pub const fn code_str(self) -> &'static str {
        match self {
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
            Self::ECtIndirectCall => "E-CT-INDIRECT-CALL",
            Self::ECtNoHwDit => "E-CT-NO-HW-DIT",
            Self::EDdcHashMismatch => "E-DDC-HASH-MISMATCH",
            Self::EDecideAmbiguous => "E-DECIDE-AMBIGUOUS",
            Self::EDecideFuelExhausted => "E-DECIDE-FUEL-EXHAUSTED",
            Self::EDecideUnsat => "E-DECIDE-UNSAT",
            Self::EEffLinearMultishot => "E-EFF-LINEAR-MULTISHOT",
            Self::EEffNonterm => "E-EFF-NONTERM",
            Self::EGfc3BadHeader => "E-GFC3-BAD-HEADER",
            Self::EGfc3FarkasSign => "E-GFC3-FARKAS-SIGN",
            Self::EGfc3MissingAntiTaut => "E-GFC3-MISSING-ANTI-TAUT",
            Self::EGfc3OverlongVarint => "E-GFC3-OVERLONG-VARINT",
            Self::EGfc3Quota => "E-GFC3-QUOTA",
            Self::EGfc3ResCons => "E-GFC3-RES-CONS",
            Self::EGfc3VcMismatch => "E-GFC3-VC-MISMATCH",
            Self::ELayInfSize => "E-LAY-INF-SIZE",
            Self::ELexBidi => "E-LEX-BIDI",
            Self::ELexCr => "E-LEX-CR",
            Self::ELexDoubleUnderscore => "E-LEX-DOUBLE-UNDERSCORE",
            Self::ELexNoAt => "E-LEX-NO-AT",
            Self::ELexNoBlockComment => "E-LEX-NO-BLOCK-COMMENT",
            Self::ELexNoOptChain => "E-LEX-NO-OPT-CHAIN",
            Self::ELexNoSemi => "E-LEX-NO-SEMI",
            Self::ELicForbidden => "E-LIC-FORBIDDEN",
            Self::ELintInvalidDirective => "E-LINT-INVALID-DIRECTIVE",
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
            Self::EModPkgCycle => "E-MOD-PKG-CYCLE",
            Self::EMonoLimitExceeded => "E-MONO-LIMIT-EXCEEDED",
            Self::EMuxExtMask => "E-MUX-EXT-MASK",
            Self::EObsSecretLeak => "E-OBS-SECRET-LEAK",
            Self::EPkgCapEscape => "E-PKG-CAP-ESCAPE",
            Self::EPkgCapExceeded => "E-PKG-CAP-EXCEEDED",
            Self::EPkgEffectMismatch => "E-PKG-EFFECT-MISMATCH",
            Self::EPkgKeyCollision => "E-PKG-KEY-COLLISION",
            Self::EPortNotObjSafe => "E-PORT-NOT-OBJ-SAFE",
            Self::ERegrOrphan => "E-REGR-ORPHAN",
            Self::EResModValCollision => "E-RES-MOD-VAL-COLLISION",
            Self::ESecExposeCps => "E-SEC-EXPOSE-CPS",
            Self::ESecForbiddenImpl => "E-SEC-FORBIDDEN-IMPL",
            Self::ESecPcPersist => "E-SEC-PC-PERSIST",
            Self::EStar11Coupling => "E-STAR11-COUPLING",
            Self::EStrRawSlice => "E-STR-RAW-SLICE",
            Self::ESynChainAssign => "E-SYN-CHAIN-ASSIGN",
            Self::ESynLoopCtrlOutside => "E-SYN-LOOP-CTRL-OUTSIDE",
            Self::ESynNoMacro => "E-SYN-NO-MACRO",
            Self::ESynNoUnsafe => "E-SYN-NO-UNSAFE",
            Self::ESynWildcardImport => "E-SYN-WILDCARD-IMPORT",
            Self::ETcbOutDegree => "E-TCB-OUT-DEGREE",
            Self::ETcbSelfCert => "E-TCB-SELF-CERT",
            Self::ETcbUnsafe => "E-TCB-UNSAFE",
            Self::ETestDomainLeak => "E-TEST-DOMAIN-LEAK",
            Self::ETestOrphanWhitebox => "E-TEST-ORPHAN-WHITEBOX",
            Self::ETimeWallInDeadline => "E-TIME-WALL-IN-DEADLINE",
            Self::ETypAmbiguous => "E-TYP-AMBIGUOUS",
            Self::ETypBreakMix => "E-TYP-BREAK-MIX",
            Self::ETypPolyRecursion => "E-TYP-POLY-RECURSION",
            Self::EUpgIdempotencyEpoch => "E-UPG-IDEMPOTENCY-EPOCH",
            Self::EVerLaunder => "E-VER-LAUNDER",
            Self::EVerWallclockBanned => "E-VER-WALLCLOCK-BANNED",
            Self::EVisExportCollision => "E-VIS-EXPORT-COLLISION",
            Self::EVisFacadeNonExport => "E-VIS-FACADE-NON-EXPORT",
            Self::EVisLeak => "E-VIS-LEAK",
            Self::EVisManifestDrift => "E-VIS-MANIFEST-DRIFT",
            Self::EVisPrivateField => "E-VIS-PRIVATE-FIELD",
            Self::EVisPrivateItem => "E-VIS-PRIVATE-ITEM",
            Self::EZoneBoundary => "E-ZONE-BOUNDARY",
            Self::EZoneCaptureViolation => "E-ZONE-CAPTURE-VIOLATION",
            Self::EZonePtrintForbidden => "E-ZONE-PTRINT-FORBIDDEN",
            Self::WDecideAmbiguous => "W-DECIDE-AMBIGUOUS",
            Self::WMemFalseSharing => "W-MEM-FALSE-SHARING",
            Self::WSecTerminationChannel => "W-SEC-TERMINATION-CHANNEL",
        }
    }

    /// Alias for [`Self::code_str`].
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        self.code_str()
    }

    /// Returns the subsystem/category from `diagnostics_v1.json` (e.g. `"01_lexer"`).
    #[must_use]
    pub const fn category(self) -> &'static str {
        match self {
            Self::EAbiLinearZstForbidden => "02_abi",
            Self::EAbiSecretExport => "02_abi",
            Self::EApiAmbiguousStrLen => "02_types",
            Self::ECapNoCodec => "02_types",
            Self::ECapNotPersisted => "02_types",
            Self::ECapNotSend => "02_types",
            Self::ECohCycle => "02_coherence",
            Self::ECohOrphan => "02_coherence",
            Self::ECohOverlap => "02_coherence",
            Self::EConstCycle => "02_const",
            Self::ECtIndirectCall => "05_ct",
            Self::ECtNoHwDit => "05_ct",
            Self::EDdcHashMismatch => "06_ddc",
            Self::EDecideAmbiguous => "04_decide",
            Self::EDecideFuelExhausted => "04_decide",
            Self::EDecideUnsat => "04_decide",
            Self::EEffLinearMultishot => "02_effects",
            Self::EEffNonterm => "02_effects",
            Self::EGfc3BadHeader => "06_gfc3",
            Self::EGfc3FarkasSign => "06_gfc3",
            Self::EGfc3MissingAntiTaut => "06_gfc3",
            Self::EGfc3OverlongVarint => "06_gfc3",
            Self::EGfc3Quota => "06_gfc3",
            Self::EGfc3ResCons => "06_gfc3",
            Self::EGfc3VcMismatch => "06_gfc3",
            Self::ELayInfSize => "02_layout",
            Self::ELexBidi => "01_lexer",
            Self::ELexCr => "01_lexer",
            Self::ELexDoubleUnderscore => "01_lexer",
            Self::ELexNoAt => "01_lexer",
            Self::ELexNoBlockComment => "01_lexer",
            Self::ELexNoOptChain => "01_lexer",
            Self::ELexNoSemi => "01_lexer",
            Self::ELicForbidden => "08_pkg",
            Self::ELintInvalidDirective => "01_lint",
            Self::EMemAtomicZone => "03_memory",
            Self::EMemDisjointFail => "03_memory",
            Self::EMemDmaTierViolation => "03_memory",
            Self::EMemForkLinearUnrecoverable => "03_concurrency",
            Self::EMemForkUninterruptibleFfi => "03_concurrency",
            Self::EMemFrozenviewInteriormut => "03_memory",
            Self::EMemLinearEarlyExit => "03_memory",
            Self::EMemLinearSplitState => "03_memory",
            Self::EMemLoanLimit => "03_memory",
            Self::EMemLoopBorrowConflict => "03_memory",
            Self::EMemMoveWhileBorrowed => "03_memory",
            Self::EMemOrderingIllegal => "03_concurrency",
            Self::EMemParLinearCapture => "03_concurrency",
            Self::EMemPartialLoop => "03_memory",
            Self::EMemPromoteForbidden => "03_memory",
            Self::EMemPurefrozenViolation => "03_memory",
            Self::EMemStackBound => "03_memory",
            Self::EMemViewEscape => "03_memory",
            Self::EModPkgCycle => "02_modules",
            Self::EMonoLimitExceeded => "02_mono",
            Self::EMuxExtMask => "06_tcb",
            Self::EObsSecretLeak => "05_ct",
            Self::EPkgCapEscape => "08_pkg",
            Self::EPkgCapExceeded => "08_pkg",
            Self::EPkgEffectMismatch => "08_pkg",
            Self::EPkgKeyCollision => "08_pkg",
            Self::EPortNotObjSafe => "02_ports",
            Self::ERegrOrphan => "08_testing",
            Self::EResModValCollision => "02_modules",
            Self::ESecExposeCps => "02_secret",
            Self::ESecForbiddenImpl => "02_secret",
            Self::ESecPcPersist => "02_secret",
            Self::EStar11Coupling => "09_star11",
            Self::EStrRawSlice => "02_types",
            Self::ESynChainAssign => "01_syntax",
            Self::ESynLoopCtrlOutside => "01_syntax",
            Self::ESynNoMacro => "01_syntax",
            Self::ESynNoUnsafe => "01_syntax",
            Self::ESynWildcardImport => "01_syntax",
            Self::ETcbOutDegree => "06_tcb",
            Self::ETcbSelfCert => "06_tcb",
            Self::ETcbUnsafe => "06_tcb",
            Self::ETestDomainLeak => "08_testing",
            Self::ETestOrphanWhitebox => "08_testing",
            Self::ETimeWallInDeadline => "05_runtime",
            Self::ETypAmbiguous => "02_types",
            Self::ETypBreakMix => "02_types",
            Self::ETypPolyRecursion => "02_types",
            Self::EUpgIdempotencyEpoch => "05_runtime",
            Self::EVerLaunder => "06_tcb",
            Self::EVerWallclockBanned => "06_tcb",
            Self::EVisExportCollision => "02_visibility",
            Self::EVisFacadeNonExport => "02_visibility",
            Self::EVisLeak => "02_visibility",
            Self::EVisManifestDrift => "02_visibility",
            Self::EVisPrivateField => "02_visibility",
            Self::EVisPrivateItem => "02_visibility",
            Self::EZoneBoundary => "02_zones",
            Self::EZoneCaptureViolation => "02_zones",
            Self::EZonePtrintForbidden => "02_zones",
            Self::WDecideAmbiguous => "04_decide",
            Self::WMemFalseSharing => "03_memory",
            Self::WSecTerminationChannel => "05_ct",
        }
    }

    /// Returns the normative default severity for this diagnostic code.
    #[must_use]
    pub const fn default_severity(self) -> DiagSeverity {
        match self {
            Self::WDecideAmbiguous | Self::WMemFalseSharing | Self::WSecTerminationChannel => DiagSeverity::Warning,
            _ => DiagSeverity::Error,
        }
    }

    /// Returns the concise normative summary from `diagnostics_v1.json`.
    #[must_use]
    pub const fn summary(self) -> &'static str {
        match self {
            Self::EAbiLinearZstForbidden => "Zero-sized linear type (`Linear + Size==0`) forbidden across ABI.",
            Self::EAbiSecretExport => "`Secret<T>` cannot cross public/FFI ABI boundary.",
            Self::EApiAmbiguousStrLen => "Ambiguous `.len()` on string; must specify `.byte_len()` or `.char_count()`.",
            Self::ECapNoCodec => "Type requires `Codec` capability for wire/persistence boundary.",
            Self::ECapNotPersisted => "Type lacks persistence capability (`NotPersisted`).",
            Self::ECapNotSend => "Type lacks `Send` capability across concurrency boundary.",
            Self::ECohCycle => "Cyclic capability/trait coherence dependency.",
            Self::ECohOrphan => "Orphan `impl`/`give` outside defining package or capability.",
            Self::ECohOverlap => "Overlapping `give` implementations for the same target/capability.",
            Self::EConstCycle => "Cyclic compile-time constant evaluation.",
            Self::ECtIndirectCall => "Opaque indirect call or function pointer prohibited inside `Secret<T>` / `.text.gift_ct` unit.",
            Self::ECtNoHwDit => "Target CPU lacks hardware Data-Independent Timing (DIT/DOITM) support.",
            Self::EDdcHashMismatch => "Diverse Double-Compiling binary hash mismatch.",
            Self::EDecideAmbiguous => "Strict `decide` failed due to ambiguous witness.",
            Self::EDecideFuelExhausted => "`decide` solver exhausted deterministic fuel budget.",
            Self::EDecideUnsat => "`decide` obligation is unsatisfiable.",
            Self::EEffLinearMultishot => "Linear resource captured in multi-shot or resumable handler.",
            Self::EEffNonterm => "Zone A function failed structural termination check.",
            Self::EGfc3BadHeader => "Malformed GFC3-v1 Raw certificate header.",
            Self::EGfc3FarkasSign => "Invalid Farkas multiplier sign in GFC3 certificate.",
            Self::EGfc3MissingAntiTaut => "Missing required anti-tautology bit (`REQ_ANTI_TAUT`) in GFC3 header.",
            Self::EGfc3OverlongVarint => "Non-canonical/overlong LEB128 varint in GFC3 stream.",
            Self::EGfc3Quota => "GFC3 certificate size or step quota exceeded.",
            Self::EGfc3ResCons => "GFC3 resource conservation check failed.",
            Self::EGfc3VcMismatch => "GFC3 verification condition hash mismatch against UPQ/MIR.",
            Self::ELayInfSize => "Infinite recursive value type without indirection.",
            Self::ELexBidi => "Prohibited Unicode bidirectional control character in source.",
            Self::ELexCr => "Bare carriage return (CR) prohibited; LF-only line endings required.",
            Self::ELexDoubleUnderscore => "Double underscore (`__*`) identifiers reserved/prohibited in user code.",
            Self::ELexNoAt => "`@` attribute token prohibited in Gift Core v1.0.",
            Self::ELexNoBlockComment => "`/* ... */` block comments prohibited; use `//`.",
            Self::ELexNoOptChain => "`?.` optional chaining operator prohibited; use `?` or `match`.",
            Self::ELexNoSemi => "Explicit `;` statement separator prohibited; ASI via VS only.",
            Self::ELicForbidden => "Dependency license not in 100% commercial-free OSS whitelist.",
            Self::ELintInvalidDirective => "Unrecognized or malformed lint directive.",
            Self::EMemAtomicZone => "Disallowed atomic ordering or operation in current Zone.",
            Self::EMemDisjointFail => "Place Trie disjointness check failed for simultaneous borrows.",
            Self::EMemDmaTierViolation => "DMA buffer tier constraint violated.",
            Self::EMemForkLinearUnrecoverable => "Linear value cannot be recovered across Fork-Join branch.",
            Self::EMemForkUninterruptibleFfi => "Uninterruptible blocking FFI call disallowed inside Fork-Join task.",
            Self::EMemFrozenviewInteriormut => "`FrozenView` cannot wrap interior-mutable type.",
            Self::EMemLinearEarlyExit => "Linear value left unconsumed on early return/`?`/`break` path.",
            Self::EMemLinearSplitState => "Inconsistent linear consumption state across control-flow merge.",
            Self::EMemLoanLimit => "Active borrow/loan depth exceeded compiler limit.",
            Self::EMemLoopBorrowConflict => "Loop-carried borrow conflict across iterations.",
            Self::EMemMoveWhileBorrowed => "Cannot move or mutate value while active borrow exists.",
            Self::EMemOrderingIllegal => "Illegal memory ordering combination.",
            Self::EMemParLinearCapture => "Parallel/Fork-Join closure illegally captures shared linear/lease handle.",
            Self::EMemPartialLoop => "Partial move or drop inside loop without re-initialization.",
            Self::EMemPromoteForbidden => "Cannot promote short-lived view/lease to longer lifetime.",
            Self::EMemPurefrozenViolation => "Type fails `PureFrozen` structural immutability invariant.",
            Self::EMemStackBound => "Static stack frame bound exceeded.",
            Self::EMemViewEscape => "`FrozenView` or borrowed view escapes its owning scope.",
            Self::EModPkgCycle => "Cyclic package dependency graph.",
            Self::EMonoLimitExceeded => "Monomorphization depth/count budget exceeded.",
            Self::EMuxExtMask => "VerdictMux `invoked_ext_mask` bit set without verified extension or mismatched bit.",
            Self::EObsSecretLeak => "Secret value flows into observable timing, memory-access, or I/O sink.",
            Self::EPkgCapEscape => "Higher-order closure/callback attempts to escape package capability boundary.",
            Self::EPkgCapExceeded => "Package requests capability outside declared `gift.toml` manifest.",
            Self::EPkgEffectMismatch => "Package dependency effect signature mismatch.",
            Self::EPkgKeyCollision => "Package key or namespace collision.",
            Self::EPortNotObjSafe => "`port` interface is not object-safe.",
            Self::ERegrOrphan => "Regression `.gftr` trace not bound to any active `GFTREC01` test/spec target.",
            Self::EResModValCollision => "Module name collides with value/type binding in same scope.",
            Self::ESecExposeCps => "`Secret<T>` cannot escape via CPS/closure/effect suspension.",
            Self::ESecForbiddenImpl => "Forbidden trait/capability impl on `Secret<T>` (e.g., `PureFrozen`, `Display`, `Eq`).",
            Self::ESecPcPersist => "Secret-dependent program counter / branch cannot persist.",
            Self::EStar11Coupling => "Forbidden cross-crate dependency violating Star-11 DAG.",
            Self::EStrRawSlice => "Raw byte slicing on UTF-8 `Str` prohibited.",
            Self::ESynChainAssign => "Chained assignment (`a = b = c`) prohibited.",
            Self::ESynLoopCtrlOutside => "`break`/`continue` used outside enclosing `while` loop.",
            Self::ESynNoMacro => "Procedural/syntactic macros prohibited.",
            Self::ESynNoUnsafe => "`unsafe` keyword prohibited in Gift Core.",
            Self::ESynWildcardImport => "Wildcard `use ...::*` import prohibited.",
            Self::ETcbOutDegree => "Wall-2 TCB module exceeds allowed dependency out-degree.",
            Self::ETcbSelfCert => "Untrusted Zone B/C component attempted self-certification.",
            Self::ETcbUnsafe => "`unsafe` or forbidden primitive detected inside Wall-2 TCB.",
            Self::ETestDomainLeak => "`TestOnly` item or mock leaked into Zone A/B/C production build.",
            Self::ETestOrphanWhitebox => "Whitebox `*_test.gift` file has nonzero incoming dependency degree or missing target.",
            Self::ETimeWallInDeadline => "Wall-clock time used in deterministic deadline context.",
            Self::ETypAmbiguous => "Ambiguous type inference requires explicit annotation.",
            Self::ETypBreakMix => "Inconsistent `break` value types in loop.",
            Self::ETypPolyRecursion => "Polymorphic recursion without explicit rank annotation.",
            Self::EUpgIdempotencyEpoch => "Idempotency key epoch mismatch during replay/upgrade.",
            Self::EVerLaunder => "Attempted proof/verdict laundering across Zone boundary.",
            Self::EVerWallclockBanned => "Wall-clock syscall banned in Wall-2 verifier.",
            Self::EVisExportCollision => "Duplicate or colliding public export symbol in package facade.",
            Self::EVisFacadeNonExport => "`lib.gift`/`workspace.gift` facade re-exports non-public item.",
            Self::EVisLeak => "Private type leaked in public function/type signature.",
            Self::EVisManifestDrift => "Derived `ExportManifest` hash differs from facade AST.",
            Self::EVisPrivateField => "Access to private struct field outside defining module.",
            Self::EVisPrivateItem => "Access to private module item outside defining scope.",
            Self::EZoneBoundary => "Illegal cross-zone call or effect escalation (Zone A/B/C).",
            Self::EZoneCaptureViolation => "Zone A closure/region captures disallowed Zone B/C handle.",
            Self::EZonePtrintForbidden => "Pointer-to-integer cast (`ptr2int`) forbidden outside Zone C.",
            Self::WDecideAmbiguous => "Non-strict `decide` encountered ambiguous solution.",
            Self::WMemFalseSharing => "Adjacent atomic/mutable fields may suffer cache-line false sharing.",
            Self::WSecTerminationChannel => "Potential secret-dependent termination channel.",
        }
    }

    /// Parses a canonical diagnostic code string (exact match against `diagnostics_v1.json`).
    #[must_use]
    pub fn from_code_str(code: &str) -> Option<Self> {
        match code {
            "E-ABI-LINEAR-ZST-FORBIDDEN" => Some(Self::EAbiLinearZstForbidden),
            "E-ABI-SECRET-EXPORT" => Some(Self::EAbiSecretExport),
            "E-API-AMBIGUOUS-STR-LEN" => Some(Self::EApiAmbiguousStrLen),
            "E-CAP-NO-CODEC" => Some(Self::ECapNoCodec),
            "E-CAP-NOT-PERSISTED" => Some(Self::ECapNotPersisted),
            "E-CAP-NOT-SEND" => Some(Self::ECapNotSend),
            "E-COH-CYCLE" => Some(Self::ECohCycle),
            "E-COH-ORPHAN" => Some(Self::ECohOrphan),
            "E-COH-OVERLAP" => Some(Self::ECohOverlap),
            "E-CONST-CYCLE" => Some(Self::EConstCycle),
            "E-CT-INDIRECT-CALL" => Some(Self::ECtIndirectCall),
            "E-CT-NO-HW-DIT" => Some(Self::ECtNoHwDit),
            "E-DDC-HASH-MISMATCH" => Some(Self::EDdcHashMismatch),
            "E-DECIDE-AMBIGUOUS" => Some(Self::EDecideAmbiguous),
            "E-DECIDE-FUEL-EXHAUSTED" => Some(Self::EDecideFuelExhausted),
            "E-DECIDE-UNSAT" => Some(Self::EDecideUnsat),
            "E-EFF-LINEAR-MULTISHOT" => Some(Self::EEffLinearMultishot),
            "E-EFF-NONTERM" => Some(Self::EEffNonterm),
            "E-GFC3-BAD-HEADER" => Some(Self::EGfc3BadHeader),
            "E-GFC3-FARKAS-SIGN" => Some(Self::EGfc3FarkasSign),
            "E-GFC3-MISSING-ANTI-TAUT" => Some(Self::EGfc3MissingAntiTaut),
            "E-GFC3-OVERLONG-VARINT" => Some(Self::EGfc3OverlongVarint),
            "E-GFC3-QUOTA" => Some(Self::EGfc3Quota),
            "E-GFC3-RES-CONS" => Some(Self::EGfc3ResCons),
            "E-GFC3-VC-MISMATCH" => Some(Self::EGfc3VcMismatch),
            "E-LAY-INF-SIZE" => Some(Self::ELayInfSize),
            "E-LEX-BIDI" => Some(Self::ELexBidi),
            "E-LEX-CR" => Some(Self::ELexCr),
            "E-LEX-DOUBLE-UNDERSCORE" => Some(Self::ELexDoubleUnderscore),
            "E-LEX-NO-AT" => Some(Self::ELexNoAt),
            "E-LEX-NO-BLOCK-COMMENT" => Some(Self::ELexNoBlockComment),
            "E-LEX-NO-OPT-CHAIN" => Some(Self::ELexNoOptChain),
            "E-LEX-NO-SEMI" => Some(Self::ELexNoSemi),
            "E-LIC-FORBIDDEN" => Some(Self::ELicForbidden),
            "E-LINT-INVALID-DIRECTIVE" => Some(Self::ELintInvalidDirective),
            "E-MEM-ATOMIC-ZONE" => Some(Self::EMemAtomicZone),
            "E-MEM-DISJOINT-FAIL" => Some(Self::EMemDisjointFail),
            "E-MEM-DMA-TIER-VIOLATION" => Some(Self::EMemDmaTierViolation),
            "E-MEM-FORK-LINEAR-UNRECOVERABLE" => Some(Self::EMemForkLinearUnrecoverable),
            "E-MEM-FORK-UNINTERRUPTIBLE-FFI" => Some(Self::EMemForkUninterruptibleFfi),
            "E-MEM-FROZENVIEW-INTERIORMUT" => Some(Self::EMemFrozenviewInteriormut),
            "E-MEM-LINEAR-EARLY-EXIT" => Some(Self::EMemLinearEarlyExit),
            "E-MEM-LINEAR-SPLIT-STATE" => Some(Self::EMemLinearSplitState),
            "E-MEM-LOAN-LIMIT" => Some(Self::EMemLoanLimit),
            "E-MEM-LOOP-BORROW-CONFLICT" => Some(Self::EMemLoopBorrowConflict),
            "E-MEM-MOVE-WHILE-BORROWED" => Some(Self::EMemMoveWhileBorrowed),
            "E-MEM-ORDERING-ILLEGAL" => Some(Self::EMemOrderingIllegal),
            "E-MEM-PAR-LINEAR-CAPTURE" => Some(Self::EMemParLinearCapture),
            "E-MEM-PARTIAL-LOOP" => Some(Self::EMemPartialLoop),
            "E-MEM-PROMOTE-FORBIDDEN" => Some(Self::EMemPromoteForbidden),
            "E-MEM-PUREFROZEN-VIOLATION" => Some(Self::EMemPurefrozenViolation),
            "E-MEM-STACK-BOUND" => Some(Self::EMemStackBound),
            "E-MEM-VIEW-ESCAPE" => Some(Self::EMemViewEscape),
            "E-MOD-PKG-CYCLE" => Some(Self::EModPkgCycle),
            "E-MONO-LIMIT-EXCEEDED" => Some(Self::EMonoLimitExceeded),
            "E-MUX-EXT-MASK" => Some(Self::EMuxExtMask),
            "E-OBS-SECRET-LEAK" => Some(Self::EObsSecretLeak),
            "E-PKG-CAP-ESCAPE" => Some(Self::EPkgCapEscape),
            "E-PKG-CAP-EXCEEDED" => Some(Self::EPkgCapExceeded),
            "E-PKG-EFFECT-MISMATCH" => Some(Self::EPkgEffectMismatch),
            "E-PKG-KEY-COLLISION" => Some(Self::EPkgKeyCollision),
            "E-PORT-NOT-OBJ-SAFE" => Some(Self::EPortNotObjSafe),
            "E-REGR-ORPHAN" => Some(Self::ERegrOrphan),
            "E-RES-MOD-VAL-COLLISION" => Some(Self::EResModValCollision),
            "E-SEC-EXPOSE-CPS" => Some(Self::ESecExposeCps),
            "E-SEC-FORBIDDEN-IMPL" => Some(Self::ESecForbiddenImpl),
            "E-SEC-PC-PERSIST" => Some(Self::ESecPcPersist),
            "E-STAR11-COUPLING" => Some(Self::EStar11Coupling),
            "E-STR-RAW-SLICE" => Some(Self::EStrRawSlice),
            "E-SYN-CHAIN-ASSIGN" => Some(Self::ESynChainAssign),
            "E-SYN-LOOP-CTRL-OUTSIDE" => Some(Self::ESynLoopCtrlOutside),
            "E-SYN-NO-MACRO" => Some(Self::ESynNoMacro),
            "E-SYN-NO-UNSAFE" => Some(Self::ESynNoUnsafe),
            "E-SYN-WILDCARD-IMPORT" => Some(Self::ESynWildcardImport),
            "E-TCB-OUT-DEGREE" => Some(Self::ETcbOutDegree),
            "E-TCB-SELF-CERT" => Some(Self::ETcbSelfCert),
            "E-TCB-UNSAFE" => Some(Self::ETcbUnsafe),
            "E-TEST-DOMAIN-LEAK" => Some(Self::ETestDomainLeak),
            "E-TEST-ORPHAN-WHITEBOX" => Some(Self::ETestOrphanWhitebox),
            "E-TIME-WALL-IN-DEADLINE" => Some(Self::ETimeWallInDeadline),
            "E-TYP-AMBIGUOUS" => Some(Self::ETypAmbiguous),
            "E-TYP-BREAK-MIX" => Some(Self::ETypBreakMix),
            "E-TYP-POLY-RECURSION" => Some(Self::ETypPolyRecursion),
            "E-UPG-IDEMPOTENCY-EPOCH" => Some(Self::EUpgIdempotencyEpoch),
            "E-VER-LAUNDER" => Some(Self::EVerLaunder),
            "E-VER-WALLCLOCK-BANNED" => Some(Self::EVerWallclockBanned),
            "E-VIS-EXPORT-COLLISION" => Some(Self::EVisExportCollision),
            "E-VIS-FACADE-NON-EXPORT" => Some(Self::EVisFacadeNonExport),
            "E-VIS-LEAK" => Some(Self::EVisLeak),
            "E-VIS-MANIFEST-DRIFT" => Some(Self::EVisManifestDrift),
            "E-VIS-PRIVATE-FIELD" => Some(Self::EVisPrivateField),
            "E-VIS-PRIVATE-ITEM" => Some(Self::EVisPrivateItem),
            "E-ZONE-BOUNDARY" => Some(Self::EZoneBoundary),
            "E-ZONE-CAPTURE-VIOLATION" => Some(Self::EZoneCaptureViolation),
            "E-ZONE-PTRINT-FORBIDDEN" => Some(Self::EZonePtrintForbidden),
            "W-DECIDE-AMBIGUOUS" => Some(Self::WDecideAmbiguous),
            "W-MEM-FALSE-SHARING" => Some(Self::WMemFalseSharing),
            "W-SEC-TERMINATION-CHANNEL" => Some(Self::WSecTerminationChannel),
            _ => None,
        }
    }
}

impl fmt::Display for DiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code_str())
    }
}

/// Normalizes a legacy or loosely formatted diagnostic code string:
/// trims whitespace, converts ASCII letters to uppercase, replaces `_` with `-`,
/// strips optional `GIFT-` prefix, and normalizes legacy severity/subsystem prefixes
/// (`ERR-` -> `E-`, `WARN-` -> `W-`, `E-TYPE-` -> `E-TYP-`, `E-ZONEA-` -> `E-ZONE-`,
/// `E-ZON-` -> `E-ZONE-`).
fn normalize_code_prefix(raw: &str) -> String {
    let trimmed = raw.trim();
    let mut upper = String::with_capacity(trimmed.len());
    for ch in trimmed.chars() {
        if ch == '_' {
            upper.push('-');
        } else {
            upper.push(ch.to_ascii_uppercase());
        }
    }
    let stripped = upper.strip_prefix("GIFT-").unwrap_or(&upper);
    let sev_norm = if let Some(rest) = stripped.strip_prefix("ERR-") {
        format!("E-{rest}")
    } else if let Some(rest) = stripped.strip_prefix("WARN-") {
        format!("W-{rest}")
    } else {
        stripped.to_owned()
    };
    if let Some(rest) = sev_norm.strip_prefix("E-TYPE-") {
        format!("E-TYP-{rest}")
    } else if let Some(rest) = sev_norm.strip_prefix("E-ZONEA-") {
        format!("E-ZONE-{rest}")
    } else if let Some(rest) = sev_norm.strip_prefix("E-ZON-") {
        format!("E-ZONE-{rest}")
    } else {
        sev_norm
    }
}

/// Maps a legacy (231-code) or prefix-normalized diagnostic code to its canonical
/// Gift Core v1.0 [`DiagCode`] per `repo_diagnostics_crosswalk.json`.
///
/// - Canonical v1 codes (including the 3 `DIRECT_MATCH` codes) resolve directly.
/// - All 111 `MAPPED_TO_V1` legacy codes resolve to their target v1 [`DiagCode`].
/// - Retired legacy codes (`RETIRED_LEGACY`) and unknown codes return `None`.
#[must_use]
pub fn legacy_crosswalk(legacy_code: &str) -> Option<DiagCode> {
    if let Some(direct) = DiagCode::from_code_str(legacy_code) {
        return Some(direct);
    }
    if let Some(mapped) = lookup_mapped_legacy(legacy_code) {
        return Some(mapped);
    }
    let normalized = normalize_code_prefix(legacy_code);
    if let Some(direct) = DiagCode::from_code_str(&normalized) {
        return Some(direct);
    }
    lookup_mapped_legacy(&normalized)
}

fn lookup_mapped_legacy(code: &str) -> Option<DiagCode> {
    match code {
        "E-CAP-BUDGET-EXCEEDED" => Some(DiagCode::ECapNoCodec),
        "E-EFF-CAPABILITY-MISSING" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-CLOSURE-ESCAPE" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-CORE-M0-IMPURE" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-CPS-IN-NONCPS" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-LEASE-ESCAPE" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-ROW-MISMATCH" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-UNDECLARED" => Some(DiagCode::EEffLinearMultishot),
        "E-EFF-UNHANDLED-EFFECT" => Some(DiagCode::EEffLinearMultishot),
        "E-LEX-BIDI-CONTROL" => Some(DiagCode::ELexBidi),
        "E-LEX-DEDENT-UNDERFLOW" => Some(DiagCode::ELexBidi),
        "E-LEX-FORBIDDEN-AT" => Some(DiagCode::ELexBidi),
        "E-LEX-INPUT-TOO-LARGE" => Some(DiagCode::ELexBidi),
        "E-LEX-INVALID-EXPONENT" => Some(DiagCode::ELexBidi),
        "E-LEX-INVALID-IDENT" => Some(DiagCode::ELexBidi),
        "E-LEX-INVALID-RADIX-LIT" => Some(DiagCode::ELexBidi),
        "E-LEX-NO-FN-KW" => Some(DiagCode::ELexBidi),
        "E-LEX-NO-MANUAL-BITWIDTH" => Some(DiagCode::ELexBidi),
        "E-LEX-NO-MODULE-KW" => Some(DiagCode::ELexBidi),
        "E-LEX-NON-ASCII-IDENT" => Some(DiagCode::ELexBidi),
        "E-MEM-STACK-OVERFLOW" => Some(DiagCode::EMemAtomicZone),
        "E-MOD-WILDCARD-IMPORT-FORBIDDEN" => Some(DiagCode::EVisLeak),
        "E-OBS-UNBOUNDED-CARDINALITY" => Some(DiagCode::EObsSecretLeak),
        "E-PKG-CYCLIC-DEPENDENCY" => Some(DiagCode::EPkgCapEscape),
        "E-PKG-DIAMOND-CONFLICT" => Some(DiagCode::EPkgCapEscape),
        "E-SEC-FIREWALL-AUDIT-MISSING" => Some(DiagCode::ESecExposeCps),
        "E-SEC-SECRET-IN-INTERP" => Some(DiagCode::ESecExposeCps),
        "E-SEC-SECRET-LEAKAGE" => Some(DiagCode::ESecExposeCps),
        "E-SEC-TAINT-UNVALIDATED-INGRESS" => Some(DiagCode::ESecExposeCps),
        "E-SEC-ZONE-C-DEADLINE-EXCEEDED" => Some(DiagCode::ESecExposeCps),
        "E-SEC-ZONE-C-FFI-IN-ZONE-A" => Some(DiagCode::ESecExposeCps),
        "E-SEC-ZONE-C-FUEL-EXHAUSTED" => Some(DiagCode::ESecExposeCps),
        "E-SEC-ZONE-C-PANIC-CONTAINED" => Some(DiagCode::ESecExposeCps),
        "E-SYN-BIDI-TROJAN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-BLOCK-BRACE-ONLY" => Some(DiagCode::ESynChainAssign),
        "E-SYN-BOM" => Some(DiagCode::ESynChainAssign),
        "E-SYN-CHAINED-COMPARISON" => Some(DiagCode::ESynChainAssign),
        "E-SYN-CTOR-REQUIRES-PARENS" => Some(DiagCode::ESynChainAssign),
        "E-SYN-DUP-FIELD" => Some(DiagCode::ESynChainAssign),
        "E-SYN-EXPECTED-EXPR" => Some(DiagCode::ESynChainAssign),
        "E-SYN-EXPECTED-IDENT" => Some(DiagCode::ESynChainAssign),
        "E-SYN-EXPECTED-ITEM" => Some(DiagCode::ESynChainAssign),
        "E-SYN-EXPECTED-PATTERN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-EXPECTED-TYPE" => Some(DiagCode::ESynChainAssign),
        "E-SYN-FOR-IN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-FORBIDDEN-BLOCK-COMMENT" => Some(DiagCode::ESynChainAssign),
        "E-SYN-FORBIDDEN-OPT-CHAIN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-FORBIDDEN-SEMICOLON" => Some(DiagCode::ESynChainAssign),
        "E-SYN-FORBIDDEN-TRAILING-CLOSURE" => Some(DiagCode::ESynChainAssign),
        "E-SYN-INVALID-NAMED-ARG" => Some(DiagCode::ESynChainAssign),
        "E-SYN-INVALID-UTF8" => Some(DiagCode::ESynChainAssign),
        "E-SYN-LEX-INVALID-ESCAPE" => Some(DiagCode::ESynChainAssign),
        "E-SYN-LEX-UNEXPECTED-CHAR" => Some(DiagCode::ESynChainAssign),
        "E-SYN-LEX-UNTERMINATED-COMMENT" => Some(DiagCode::ESynChainAssign),
        "E-SYN-LEX-UNTERMINATED-STRING" => Some(DiagCode::ESynChainAssign),
        "E-SYN-LOOP-CTRL-OUTSIDE-LOOP" => Some(DiagCode::ESynChainAssign),
        "E-SYN-MAX-DEPTH" => Some(DiagCode::ESynChainAssign),
        "E-SYN-MIXED-BLOCK-MODE" => Some(DiagCode::ESynChainAssign),
        "E-SYN-MULTI-PLACEHOLDER" => Some(DiagCode::ESynChainAssign),
        "E-SYN-NO-SEMICOLON" => Some(DiagCode::ESynChainAssign),
        "E-SYN-NON-NFC" => Some(DiagCode::ESynChainAssign),
        "E-SYN-STREAM-SAFE-OVERFLOW" => Some(DiagCode::ESynChainAssign),
        "E-SYN-TRAILING-CLOSURE-FORBIDDEN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-UNEXPECTED-TOKEN" => Some(DiagCode::ESynChainAssign),
        "E-SYN-UNIT-BODY" => Some(DiagCode::ESynChainAssign),
        "E-TYP-AMBIGUOUS-DOT-VARIANT" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-ARG-ARITY" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-ARG-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-CHECK-ELSE-NOT-NEVER" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-COND-NOT-BOOL" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-GUARD-MUST-BE-NEVER" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-GUARD-NOT-BOOL" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-LET-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-MATCH-ARM-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-MISSING-FIELD" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-MISSING-UNIT" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-NO-RUNTIME-TYPE-INSPECT" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-NON-EXHAUSTIVE" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-NON-EXHAUSTIVE-MATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-OR-PAT-BINDING-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-REDUNDANT-ARM" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-RET-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-SLOT-ASSIGN-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-SLOT-INIT-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-SLOT-NON-NUMERIC" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-SLOT-OP-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-STALE-AFTER-SUSPEND" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-UNKNOWN-IDENT" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-UNKNOWN-METHOD" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-UNSUPPORTED-DECL-FEATURE" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-WHEN-BRANCH-MISMATCH" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-WHEN-MISSING-ELSE" => Some(DiagCode::ETypAmbiguous),
        "E-TYP-ZONE-A-FLOAT" => Some(DiagCode::ETypAmbiguous),
        "E-VER-COUNTEREXAMPLE-FOUND" => Some(DiagCode::EVerLaunder),
        "E-VER-INDEX-UNPROVED" => Some(DiagCode::EVerLaunder),
        "E-VER-INVARIANT-BROKEN-AT-CALL" => Some(DiagCode::EVerLaunder),
        "E-VER-LOOP-BOUND-EXCEEDED" => Some(DiagCode::EVerLaunder),
        "E-VER-LOOP-NON-TERMINATING" => Some(DiagCode::EVerLaunder),
        "E-VER-MEASURE-NOT-DECREASING" => Some(DiagCode::EVerLaunder),
        "E-VER-NONLINEAR-UNPROVED" => Some(DiagCode::EVerLaunder),
        "E-VER-PROOF-LAUNDERING" => Some(DiagCode::EVerLaunder),
        "E-VER-PROOF-TIMEOUT" => Some(DiagCode::EVerLaunder),
        "E-VER-UNBOUNDED-FOR" => Some(DiagCode::EVerLaunder),
        "E-VER-WALL2-REJECTED" => Some(DiagCode::EVerLaunder),
        "E-VIS-ESCAPE" => Some(DiagCode::EVisLeak),
        "W-DEAD-CODE" => Some(DiagCode::WDecideAmbiguous),
        "W-LIFT-FLOAT-TO-DECIMAL" => Some(DiagCode::WDecideAmbiguous),
        "W-MONO-QUOTA-FN" => Some(DiagCode::WDecideAmbiguous),
        "W-MONO-QUOTA-TOTAL" => Some(DiagCode::WDecideAmbiguous),
        "W-OWN-LAYOUT-WIDENED" => Some(DiagCode::WDecideAmbiguous),
        "W-PAT-REDUNDANT" => Some(DiagCode::WDecideAmbiguous),
        _ => None,
    }
}

/// Structured compiler/verifier diagnostic anchored to a file-qualified [`Span`].
#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub struct Diagnostic {
    pub code: DiagCode,
    pub severity: DiagSeverity,
    pub span: Span,
    pub message: String,
    pub notes: Vec<String>,
    pub fix_hint: Option<String>,
}

impl Diagnostic {
    /// Creates a diagnostic using the code's default severity.
    #[must_use]
    pub fn new(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: code.default_severity(),
            span: span.into(),
            message: message.into(),
            notes: Vec::new(),
            fix_hint: None,
        }
    }

    /// Creates an error diagnostic explicitly.
    #[must_use]
    pub fn error(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: DiagSeverity::Error,
            span: span.into(),
            message: message.into(),
            notes: Vec::new(),
            fix_hint: None,
        }
    }

    /// Creates a warning diagnostic explicitly.
    #[must_use]
    pub fn warning(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: DiagSeverity::Warning,
            span: span.into(),
            message: message.into(),
            notes: Vec::new(),
            fix_hint: None,
        }
    }

    /// Creates a note diagnostic explicitly.
    #[must_use]
    pub fn note(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: DiagSeverity::Note,
            span: span.into(),
            message: message.into(),
            notes: Vec::new(),
            fix_hint: None,
        }
    }

    /// Appends a supplementary note.
    #[must_use]
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// Appends multiple supplementary notes.
    #[must_use]
    pub fn with_notes(mut self, notes: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.notes.extend(notes.into_iter().map(Into::into));
        self
    }

    /// Attaches an optional single-step repair hint.
    #[must_use]
    pub fn with_fix_hint(mut self, hint: impl Into<String>) -> Self {
        self.fix_hint = Some(hint.into());
        self
    }
}

/// Ordered collection of [`Diagnostic`]s emitted during compilation or verification.
#[derive(Debug, Clone, Default, Eq, PartialEq)]
pub struct DiagnosticBag {
    diagnostics: Vec<Diagnostic>,
}

impl DiagnosticBag {
    /// Creates an empty diagnostic bag.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            diagnostics: Vec::new(),
        }
    }

    /// Appends a [`Diagnostic`] to the bag.
    pub fn push(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
    }

    /// Emits a [`Diagnostic`] using the code's default severity.
    pub fn emit(&mut self, code: DiagCode, span: impl Into<Span>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(code, span, message));
    }

    /// Appends all diagnostics from an iterator.
    pub fn extend(&mut self, iter: impl IntoIterator<Item = Diagnostic>) {
        self.diagnostics.extend(iter);
    }

    /// Returns `true` if any diagnostic in the bag has [`DiagSeverity::Error`].
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == DiagSeverity::Error)
    }

    /// Returns the number of error diagnostics.
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == DiagSeverity::Error)
            .count()
    }

    /// Returns the number of warning diagnostics.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == DiagSeverity::Warning)
            .count()
    }

    /// Returns the total number of diagnostics in the bag.
    #[must_use]
    pub fn len(&self) -> usize {
        self.diagnostics.len()
    }

    /// Returns `true` if the bag contains no diagnostics.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.diagnostics.is_empty()
    }

    /// Returns a slice of all collected diagnostics.
    #[must_use]
    pub fn as_slice(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// Consumes the bag and returns the underlying `Vec<Diagnostic>`.
    #[must_use]
    pub fn into_vec(self) -> Vec<Diagnostic> {
        self.diagnostics
    }

    /// Removes all diagnostics from the bag.
    pub fn clear(&mut self) {
        self.diagnostics.clear();
    }

    /// Sorts diagnostics into a canonical deterministic order by
    /// `(file, start, end, severity, code_str, message)`.
    pub fn sort_deterministic(&mut self) {
        self.diagnostics.sort_by(|a, b| {
            (
                a.span.file,
                a.span.start,
                a.span.end,
                a.severity,
                a.code.code_str(),
                a.message.as_str(),
            )
                .cmp(&(
                    b.span.file,
                    b.span.start,
                    b.span.end,
                    b.severity,
                    b.code.code_str(),
                    b.message.as_str(),
                ))
        });
    }

    /// Serializes all diagnostics in this bag to OASIS SARIF 2.1.0 JSON.
    #[must_use]
    pub fn to_sarif_json(&self, line_index: &LineIndex) -> String {
        to_sarif_json(&self.diagnostics, line_index)
    }
}

/// Appends a JSON-escaped string literal (including surrounding quotes) to `out`.
fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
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
}

/// Deterministically serializes `diagnostics` to an OASIS SARIF 2.1.0 JSON document
/// using pure Rust `std` with zero external crates.
///
/// Line and column numbers in SARIF regions are 1-based (UTF-16 columns per LSP/SARIF
/// convention), accompanied by exact `byteOffset` and `byteLength`.
#[must_use]
pub fn to_sarif_json(diagnostics: &[Diagnostic], line_index: &LineIndex) -> String {
    let mut rules_set: BTreeSet<DiagCode> = BTreeSet::new();
    for diag in diagnostics {
        rules_set.insert(diag.code);
    }

    let mut out = String::with_capacity(512 + diagnostics.len() * 256);
    out.push_str("{\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\",\"version\":\"2.1.0\",\"runs\":[{\"tool\":{\"driver\":{\"name\":\"giftc\",\"version\":\"1.0.0\",\"rules\":[");

    for (idx, &code) in rules_set.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        write_json_string(&mut out, code.code_str());
        out.push_str(",\"shortDescription\":{\"text\":");
        write_json_string(&mut out, code.summary());
        out.push_str("},\"defaultConfiguration\":{\"level\":");
        write_json_string(&mut out, code.default_severity().as_str());
        out.push_str("},\"properties\":{\"category\":");
        write_json_string(&mut out, code.category());
        out.push_str("}}");
    }

    out.push_str("]}},\"results\":[");

    for (idx, diag) in diagnostics.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        let start_lc = line_index.line_col(diag.span.start);
        let end_lc = line_index.line_col(diag.span.end);
        let start_line = start_lc.line.saturating_add(1);
        let start_col = start_lc.col_utf16.saturating_add(1);
        let end_line = end_lc.line.saturating_add(1);
        let end_col = end_lc.col_utf16.saturating_add(1);
        let byte_offset = diag.span.start;
        let byte_length = diag.span.len();

        out.push_str("{\"ruleId\":");
        write_json_string(&mut out, diag.code.code_str());
        out.push_str(",\"level\":");
        write_json_string(&mut out, diag.severity.as_str());
        out.push_str(",\"message\":{\"text\":");
        write_json_string(&mut out, &diag.message);
        out.push_str("},\"locations\":[{\"physicalLocation\":{\"artifactLocation\":{\"uri\":");
        if let Some(uri) = line_index.uri() {
            write_json_string(&mut out, uri);
        } else {
            let fallback = format!("file_{}.gift", diag.span.file.0);
            write_json_string(&mut out, &fallback);
        }
        let _ = write!(
            out,
            "}},\"region\":{{\"startLine\":{start_line},\"startColumn\":{start_col},\"endLine\":{end_line},\"endColumn\":{end_col},\"byteOffset\":{byte_offset},\"byteLength\":{byte_length}}}}}}}]"
        );

        if !diag.notes.is_empty() || diag.fix_hint.is_some() {
            out.push_str(",\"properties\":{");
            let mut need_comma = false;
            if !diag.notes.is_empty() {
                out.push_str("\"notes\":[");
                for (n_idx, note) in diag.notes.iter().enumerate() {
                    if n_idx > 0 {
                        out.push(',');
                    }
                    write_json_string(&mut out, note);
                }
                out.push(']');
                need_comma = true;
            }
            if let Some(ref hint) = diag.fix_hint {
                if need_comma {
                    out.push(',');
                }
                out.push_str("\"fixHint\":");
                write_json_string(&mut out, hint);
            }
            out.push('}');
        }

        out.push('}');
    }

    out.push_str("]}]}");
    out
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;
    use crate::span::{DebugSpan, FileId};

    #[test]
    fn exact_98_codes_unique_and_roundtrip() {
        assert_eq!(DiagCode::ALL.len(), 98);

        let mut seen = HashSet::new();
        let mut errors = 0usize;
        let mut warnings = 0usize;

        for &code in &DiagCode::ALL {
            let s = code.code_str();
            assert!(!s.is_empty());
            assert_eq!(code.as_str(), s);
            assert!(seen.insert(s), "duplicate code string: {s}");
            assert_eq!(DiagCode::from_code_str(s), Some(code));
            assert!(!code.category().is_empty());
            assert!(!code.summary().is_empty());
            match code.default_severity() {
                DiagSeverity::Error => errors += 1,
                DiagSeverity::Warning => warnings += 1,
                DiagSeverity::Note => panic!("unexpected Note default severity"),
            }
        }

        assert_eq!(seen.len(), 98);
        assert_eq!(errors, 95);
        assert_eq!(warnings, 3);
        assert_eq!(DiagCode::from_code_str("E-DOES-NOT-EXIST"), None);
    }

    #[test]
    fn legacy_crosswalk_and_prefix_normalization() {
        // Direct matches (3)
        assert_eq!(legacy_crosswalk("E-LEX-BIDI"), Some(DiagCode::ELexBidi));
        assert_eq!(
            legacy_crosswalk("E-LEX-NO-BLOCK-COMMENT"),
            Some(DiagCode::ELexNoBlockComment)
        );
        assert_eq!(
            legacy_crosswalk("E-TYP-POLY-RECURSION"),
            Some(DiagCode::ETypPolyRecursion)
        );

        // MAPPED_TO_V1 spot checks across subsystems
        assert_eq!(
            legacy_crosswalk("E-CAP-BUDGET-EXCEEDED"),
            Some(DiagCode::ECapNoCodec)
        );
        assert_eq!(
            legacy_crosswalk("E-EFF-ROW-MISMATCH"),
            Some(DiagCode::EEffLinearMultishot)
        );
        assert_eq!(
            legacy_crosswalk("E-MEM-STACK-OVERFLOW"),
            Some(DiagCode::EMemAtomicZone)
        );
        assert_eq!(
            legacy_crosswalk("E-MOD-WILDCARD-IMPORT-FORBIDDEN"),
            Some(DiagCode::EVisLeak)
        );
        assert_eq!(
            legacy_crosswalk("E-PKG-DIAMOND-CONFLICT"),
            Some(DiagCode::EPkgCapEscape)
        );
        assert_eq!(
            legacy_crosswalk("E-SEC-ZONE-C-FFI-IN-ZONE-A"),
            Some(DiagCode::ESecExposeCps)
        );
        assert_eq!(
            legacy_crosswalk("E-SYN-FORBIDDEN-SEMICOLON"),
            Some(DiagCode::ESynChainAssign)
        );
        assert_eq!(
            legacy_crosswalk("E-TYP-NON-EXHAUSTIVE-MATCH"),
            Some(DiagCode::ETypAmbiguous)
        );
        assert_eq!(
            legacy_crosswalk("E-VER-PROOF-LAUNDERING"),
            Some(DiagCode::EVerLaunder)
        );
        assert_eq!(legacy_crosswalk("E-VIS-ESCAPE"), Some(DiagCode::EVisLeak));
        assert_eq!(
            legacy_crosswalk("W-DEAD-CODE"),
            Some(DiagCode::WDecideAmbiguous)
        );

        // Prefix & case/underscore normalization
        assert_eq!(
            legacy_crosswalk("  gift-e_lex_bidi  "),
            Some(DiagCode::ELexBidi)
        );
        assert_eq!(
            legacy_crosswalk("ERR-ZONE-BOUNDARY"),
            Some(DiagCode::EZoneBoundary)
        );
        assert_eq!(
            legacy_crosswalk("WARN-MEM-FALSE-SHARING"),
            Some(DiagCode::WMemFalseSharing)
        );
        assert_eq!(
            legacy_crosswalk("E-TYPE-AMBIGUOUS"),
            Some(DiagCode::ETypAmbiguous)
        );
        assert_eq!(
            legacy_crosswalk("E-ZON-BOUNDARY"),
            Some(DiagCode::EZoneBoundary)
        );
        assert_eq!(
            legacy_crosswalk("GIFT-E-CAP-BUDGET-EXCEEDED"),
            Some(DiagCode::ECapNoCodec)
        );

        // Retired legacy codes return None
        assert_eq!(legacy_crosswalk("E-CHK-TYPE-MISMATCH"), None);
        assert_eq!(legacy_crosswalk("E-SSOT-LEAN-001"), None);
        assert_eq!(legacy_crosswalk("E-UNKNOWN-CODE"), None);
    }

    #[test]
    fn diagnostic_bag_operations_and_sorting() {
        let mut bag = DiagnosticBag::new();
        assert!(bag.is_empty());
        assert!(!bag.has_errors());

        let s1 = Span::new(FileId(1), 20, 25).expect("valid span");
        let s0 = DebugSpan::new(0, 8).expect("valid span");

        bag.push(
            Diagnostic::new(DiagCode::WMemFalseSharing, s1, "possible false sharing")
                .with_note("align fields to 64B cache line")
                .with_fix_hint("insert padding field"),
        );
        assert!(!bag.has_errors());
        assert_eq!(bag.warning_count(), 1);
        assert_eq!(bag.error_count(), 0);

        bag.emit(
            DiagCode::ELexDoubleUnderscore,
            s0,
            "double underscore identifier is reserved",
        );
        assert!(bag.has_errors());
        assert_eq!(bag.len(), 2);
        assert_eq!(bag.error_count(), 1);
        assert_eq!(bag.warning_count(), 1);

        bag.sort_deterministic();
        assert_eq!(bag.as_slice()[0].code, DiagCode::ELexDoubleUnderscore);
        assert_eq!(bag.as_slice()[1].code, DiagCode::WMemFalseSharing);
    }

    #[test]
    fn sarif_2_1_0_serialization_escaping_and_determinism() {
        let src = "let a = \"hi\"\nlet 😀 = __bad\n";
        let line_index = LineIndex::with_uri(src, "src/example.gift");

        // "__bad" on line 1 starts after "let 😀 = " (4 + 4 + 3 = 11 bytes from line 1 start 13 => 24..29)
        let bad_start = src.find("__bad").expect("found __bad") as u32;
        let bad_end = bad_start + 5;
        let span1 = Span::new(FileId(0), bad_start, bad_end).expect("valid span");
        let span2 = Span::new(FileId(0), 0, 3).expect("valid span");

        let d1 = Diagnostic::new(
            DiagCode::ELexDoubleUnderscore,
            span1,
            "reserved \"__bad\" path\\name\nwith\ttab\u{07}bell",
        )
        .with_note("note 1: avoid `__*`")
        .with_fix_hint("rename to `bad`");
        let d2 = Diagnostic::warning(DiagCode::WMemFalseSharing, span2, "cache-line sharing");
        let d3 = Diagnostic::new(DiagCode::ELexDoubleUnderscore, span1, "duplicate rule id");

        let sarif_a = to_sarif_json(&[d1.clone(), d2.clone(), d3.clone()], &line_index);
        let sarif_b = to_sarif_json(&[d1, d2, d3], &line_index);

        // Deterministic output
        assert_eq!(sarif_a, sarif_b);

        // Schema and version
        assert!(sarif_a.contains("\"version\":\"2.1.0\""));
        assert!(sarif_a.contains("\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\""));
        assert!(sarif_a.contains("\"uri\":\"src/example.gift\""));

        // Escaping checks
        assert!(sarif_a.contains("reserved \\\"__bad\\\" path\\\\name\\nwith\\ttab\\u0007bell"));

        // 1-based line 2, UTF-16 column: "let " (4) + "😀" (2) + " = " (3) = 9 -> 1-based col 10
        assert!(sarif_a.contains("\"startLine\":2,\"startColumn\":10,\"endLine\":2,\"endColumn\":15"));

        // Deduplicated rules: E-LEX-DOUBLE-UNDERSCORE appears once in rules (id field)
        assert_eq!(sarif_a.matches("\"id\":\"E-LEX-DOUBLE-UNDERSCORE\"").count(), 1);
        assert_eq!(sarif_a.matches("\"id\":\"W-MEM-FALSE-SHARING\"").count(), 1);
        assert_eq!(sarif_a.matches("\"ruleId\":\"E-LEX-DOUBLE-UNDERSCORE\"").count(), 2);

        // Properties (notes & fixHint)
        assert!(sarif_a.contains("\"notes\":[\"note 1: avoid `__*`\"]"));
        assert!(sarif_a.contains("\"fixHint\":\"rename to `bad`\""));

        // Empty diagnostics still produces valid SARIF 2.1.0 skeleton
        let empty = to_sarif_json(&[], &line_index);
        assert!(empty.contains("\"rules\":[]"));
        assert!(empty.contains("\"results\":[]"));
    }
}

