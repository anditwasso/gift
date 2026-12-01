//! Canonical Gift Core v1.0 diagnostic taxonomy (`DiagCode`, `DiagSeverity`,
//! `Diagnostic`, `DiagnosticBag`), legacy 231-to-98 crosswalk, and pure-Rust
//! OASIS SARIF 2.1.0 serializer.
//!
//! All 98 diagnostic codes, subsystems, severities, and summaries strictly match
//! `spec/machine/diagnostics_v1.json`, and the legacy crosswalk matches
//! `spec/machine/repo_fused/repo_diagnostics_crosswalk.json`.

use core::fmt;
use std::borrow::Cow;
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

struct DiagMeta {
    code: &'static str,
    category: &'static str,
    summary: &'static str,
}

macro_rules! define_diag_codes {
    ($(($variant:ident, $code:literal, $cat:literal, $summary:literal)),* $(,)?) => {
        /// Canonical Gift Core v1.0 diagnostic codes (exact 98 codes from `diagnostics_v1.json`).
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub enum DiagCode {
            $($variant,)*
        }

        impl DiagCode {
            /// All 98 canonical Gift Core v1.0 diagnostic codes in sorted order.
            pub const ALL: [Self; 98] = [$(Self::$variant,)*];

            const META: [DiagMeta; 98] = [
                $(DiagMeta { code: $code, category: $cat, summary: $summary },)*
            ];

            /// Returns the exact canonical string identifier (e.g. `"E-LEX-DOUBLE-UNDERSCORE"`).
            #[must_use]
            pub const fn code_str(self) -> &'static str {
                Self::META[self as usize].code
            }

            /// Alias for [`Self::code_str`].
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                self.code_str()
            }

            /// Returns the subsystem/category from `diagnostics_v1.json` (e.g. `"01_lexer"`).
            #[must_use]
            pub const fn category(self) -> &'static str {
                Self::META[self as usize].category
            }

            /// Returns the normative default severity for this diagnostic code.
            #[must_use]
            pub const fn default_severity(self) -> DiagSeverity {
                match self {
                    Self::WDecideAmbiguous
                    | Self::WMemFalseSharing
                    | Self::WSecTerminationChannel => DiagSeverity::Warning,
                    _ => DiagSeverity::Error,
                }
            }

            /// Returns the concise normative summary from `diagnostics_v1.json`.
            #[must_use]
            pub const fn summary(self) -> &'static str {
                Self::META[self as usize].summary
            }

            /// Parses a canonical diagnostic code string (exact match against `diagnostics_v1.json`).
            #[must_use]
            pub fn from_code_str(code: &str) -> Option<Self> {
                match code {
                    $($code => Some(Self::$variant),)*
                    _ => None,
                }
            }
        }
    };
}

define_diag_codes! {
    (EAbiLinearZstForbidden, "E-ABI-LINEAR-ZST-FORBIDDEN", "02_abi", "Zero-sized linear type (`Linear + Size==0`) forbidden across ABI."),
    (EAbiSecretExport, "E-ABI-SECRET-EXPORT", "02_abi", "`Secret<T>` cannot cross public/FFI ABI boundary."),
    (EApiAmbiguousStrLen, "E-API-AMBIGUOUS-STR-LEN", "02_types", "Ambiguous `.len()` on string; must specify `.byte_len()` or `.char_count()`."),
    (ECapNoCodec, "E-CAP-NO-CODEC", "02_types", "Type requires `Codec` capability for wire/persistence boundary."),
    (ECapNotPersisted, "E-CAP-NOT-PERSISTED", "02_types", "Type lacks persistence capability (`NotPersisted`)."),
    (ECapNotSend, "E-CAP-NOT-SEND", "02_types", "Type lacks `Send` capability across concurrency boundary."),
    (ECohCycle, "E-COH-CYCLE", "02_coherence", "Cyclic capability/trait coherence dependency."),
    (ECohOrphan, "E-COH-ORPHAN", "02_coherence", "Orphan `impl`/`give` outside defining package or capability."),
    (ECohOverlap, "E-COH-OVERLAP", "02_coherence", "Overlapping `give` implementations for the same target/capability."),
    (EConstCycle, "E-CONST-CYCLE", "02_const", "Cyclic compile-time constant evaluation."),
    (ECtIndirectCall, "E-CT-INDIRECT-CALL", "05_ct", "Opaque indirect call or function pointer prohibited inside `Secret<T>` / `.text.gift_ct` unit."),
    (ECtNoHwDit, "E-CT-NO-HW-DIT", "05_ct", "Target CPU lacks hardware Data-Independent Timing (DIT/DOITM) support."),
    (EDdcHashMismatch, "E-DDC-HASH-MISMATCH", "06_ddc", "Diverse Double-Compiling binary hash mismatch."),
    (EDecideAmbiguous, "E-DECIDE-AMBIGUOUS", "04_decide", "Strict `decide` failed due to ambiguous witness."),
    (EDecideFuelExhausted, "E-DECIDE-FUEL-EXHAUSTED", "04_decide", "`decide` solver exhausted deterministic fuel budget."),
    (EDecideUnsat, "E-DECIDE-UNSAT", "04_decide", "`decide` obligation is unsatisfiable."),
    (EEffLinearMultishot, "E-EFF-LINEAR-MULTISHOT", "02_effects", "Linear resource captured in multi-shot or resumable handler."),
    (EEffNonterm, "E-EFF-NONTERM", "02_effects", "Zone A function failed structural termination check."),
    (EGfc3BadHeader, "E-GFC3-BAD-HEADER", "06_gfc3", "Malformed GFC3-v1 Raw certificate header."),
    (EGfc3FarkasSign, "E-GFC3-FARKAS-SIGN", "06_gfc3", "Invalid Farkas multiplier sign in GFC3 certificate."),
    (EGfc3MissingAntiTaut, "E-GFC3-MISSING-ANTI-TAUT", "06_gfc3", "Missing required anti-tautology bit (`REQ_ANTI_TAUT`) in GFC3 header."),
    (EGfc3OverlongVarint, "E-GFC3-OVERLONG-VARINT", "06_gfc3", "Non-canonical/overlong LEB128 varint in GFC3 stream."),
    (EGfc3Quota, "E-GFC3-QUOTA", "06_gfc3", "GFC3 certificate size or step quota exceeded."),
    (EGfc3ResCons, "E-GFC3-RES-CONS", "06_gfc3", "GFC3 resource conservation check failed."),
    (EGfc3VcMismatch, "E-GFC3-VC-MISMATCH", "06_gfc3", "GFC3 verification condition hash mismatch against UPQ/MIR."),
    (ELayInfSize, "E-LAY-INF-SIZE", "02_layout", "Infinite recursive value type without indirection."),
    (ELexBidi, "E-LEX-BIDI", "01_lexer", "Prohibited Unicode bidirectional control character in source."),
    (ELexCr, "E-LEX-CR", "01_lexer", "Bare carriage return (CR) prohibited; LF-only line endings required."),
    (ELexDoubleUnderscore, "E-LEX-DOUBLE-UNDERSCORE", "01_lexer", "Double underscore (`__*`) identifiers reserved/prohibited in user code."),
    (ELexNoAt, "E-LEX-NO-AT", "01_lexer", "`@` attribute token prohibited in Gift Core v1.0."),
    (ELexNoBlockComment, "E-LEX-NO-BLOCK-COMMENT", "01_lexer", "`/* ... */` block comments prohibited; use `//`."),
    (ELexNoOptChain, "E-LEX-NO-OPT-CHAIN", "01_lexer", "`?.` optional chaining operator prohibited; use `?` or `match`."),
    (ELexNoSemi, "E-LEX-NO-SEMI", "01_lexer", "Explicit `;` statement separator prohibited; ASI via VS only."),
    (ELicForbidden, "E-LIC-FORBIDDEN", "08_pkg", "Dependency license not in 100% commercial-free OSS whitelist."),
    (ELintInvalidDirective, "E-LINT-INVALID-DIRECTIVE", "01_lint", "Unrecognized or malformed lint directive."),
    (EMemAtomicZone, "E-MEM-ATOMIC-ZONE", "03_memory", "Disallowed atomic ordering or operation in current Zone."),
    (EMemDisjointFail, "E-MEM-DISJOINT-FAIL", "03_memory", "Place Trie disjointness check failed for simultaneous borrows."),
    (EMemDmaTierViolation, "E-MEM-DMA-TIER-VIOLATION", "03_memory", "DMA buffer tier constraint violated."),
    (EMemForkLinearUnrecoverable, "E-MEM-FORK-LINEAR-UNRECOVERABLE", "03_concurrency", "Linear value cannot be recovered across Fork-Join branch."),
    (EMemForkUninterruptibleFfi, "E-MEM-FORK-UNINTERRUPTIBLE-FFI", "03_concurrency", "Uninterruptible blocking FFI call disallowed inside Fork-Join task."),
    (EMemFrozenviewInteriormut, "E-MEM-FROZENVIEW-INTERIORMUT", "03_memory", "`FrozenView` cannot wrap interior-mutable type."),
    (EMemLinearEarlyExit, "E-MEM-LINEAR-EARLY-EXIT", "03_memory", "Linear value left unconsumed on early return/`?`/`break` path."),
    (EMemLinearSplitState, "E-MEM-LINEAR-SPLIT-STATE", "03_memory", "Inconsistent linear consumption state across control-flow merge."),
    (EMemLoanLimit, "E-MEM-LOAN-LIMIT", "03_memory", "Active borrow/loan depth exceeded compiler limit."),
    (EMemLoopBorrowConflict, "E-MEM-LOOP-BORROW-CONFLICT", "03_memory", "Loop-carried borrow conflict across iterations."),
    (EMemMoveWhileBorrowed, "E-MEM-MOVE-WHILE-BORROWED", "03_memory", "Cannot move or mutate value while active borrow exists."),
    (EMemOrderingIllegal, "E-MEM-ORDERING-ILLEGAL", "03_concurrency", "Illegal memory ordering combination."),
    (EMemParLinearCapture, "E-MEM-PAR-LINEAR-CAPTURE", "03_concurrency", "Parallel/Fork-Join closure illegally captures shared linear/lease handle."),
    (EMemPartialLoop, "E-MEM-PARTIAL-LOOP", "03_memory", "Partial move or drop inside loop without re-initialization."),
    (EMemPromoteForbidden, "E-MEM-PROMOTE-FORBIDDEN", "03_memory", "Cannot promote short-lived view/lease to longer lifetime."),
    (EMemPurefrozenViolation, "E-MEM-PUREFROZEN-VIOLATION", "03_memory", "Type fails `PureFrozen` structural immutability invariant."),
    (EMemStackBound, "E-MEM-STACK-BOUND", "03_memory", "Static stack frame bound exceeded."),
    (EMemViewEscape, "E-MEM-VIEW-ESCAPE", "03_memory", "`FrozenView` or borrowed view escapes its owning scope."),
    (EModPkgCycle, "E-MOD-PKG-CYCLE", "02_modules", "Cyclic package dependency graph."),
    (EMonoLimitExceeded, "E-MONO-LIMIT-EXCEEDED", "02_mono", "Monomorphization depth/count budget exceeded."),
    (EMuxExtMask, "E-MUX-EXT-MASK", "06_tcb", "VerdictMux `invoked_ext_mask` bit set without verified extension or mismatched bit."),
    (EObsSecretLeak, "E-OBS-SECRET-LEAK", "05_ct", "Secret value flows into observable timing, memory-access, or I/O sink."),
    (EPkgCapEscape, "E-PKG-CAP-ESCAPE", "08_pkg", "Higher-order closure/callback attempts to escape package capability boundary."),
    (EPkgCapExceeded, "E-PKG-CAP-EXCEEDED", "08_pkg", "Package requests capability outside declared `gift.toml` manifest."),
    (EPkgEffectMismatch, "E-PKG-EFFECT-MISMATCH", "08_pkg", "Package dependency effect signature mismatch."),
    (EPkgKeyCollision, "E-PKG-KEY-COLLISION", "08_pkg", "Package key or namespace collision."),
    (EPortNotObjSafe, "E-PORT-NOT-OBJ-SAFE", "02_ports", "`port` interface is not object-safe."),
    (ERegrOrphan, "E-REGR-ORPHAN", "08_testing", "Regression `.gftr` trace not bound to any active `GFTREC01` test/spec target."),
    (EResModValCollision, "E-RES-MOD-VAL-COLLISION", "02_modules", "Module name collides with value/type binding in same scope."),
    (ESecExposeCps, "E-SEC-EXPOSE-CPS", "02_secret", "`Secret<T>` cannot escape via CPS/closure/effect suspension."),
    (ESecForbiddenImpl, "E-SEC-FORBIDDEN-IMPL", "02_secret", "Forbidden trait/capability impl on `Secret<T>` (e.g., `PureFrozen`, `Display`, `Eq`)."),
    (ESecPcPersist, "E-SEC-PC-PERSIST", "02_secret", "Secret-dependent program counter / branch cannot persist."),
    (EStar11Coupling, "E-STAR11-COUPLING", "09_star11", "Forbidden cross-crate dependency violating Star-11 DAG."),
    (EStrRawSlice, "E-STR-RAW-SLICE", "02_types", "Raw byte slicing on UTF-8 `Str` prohibited."),
    (ESynChainAssign, "E-SYN-CHAIN-ASSIGN", "01_syntax", "Chained assignment (`a = b = c`) prohibited."),
    (ESynLoopCtrlOutside, "E-SYN-LOOP-CTRL-OUTSIDE", "01_syntax", "`break`/`continue` used outside enclosing `while` loop."),
    (ESynNoMacro, "E-SYN-NO-MACRO", "01_syntax", "Procedural/syntactic macros prohibited."),
    (ESynNoUnsafe, "E-SYN-NO-UNSAFE", "01_syntax", "`unsafe` keyword prohibited in Gift Core."),
    (ESynWildcardImport, "E-SYN-WILDCARD-IMPORT", "01_syntax", "Wildcard `use ...::*` import prohibited."),
    (ETcbOutDegree, "E-TCB-OUT-DEGREE", "06_tcb", "Wall-2 TCB module exceeds allowed dependency out-degree."),
    (ETcbSelfCert, "E-TCB-SELF-CERT", "06_tcb", "Untrusted Zone B/C component attempted self-certification."),
    (ETcbUnsafe, "E-TCB-UNSAFE", "06_tcb", "`unsafe` or forbidden primitive detected inside Wall-2 TCB."),
    (ETestDomainLeak, "E-TEST-DOMAIN-LEAK", "08_testing", "`TestOnly` item or mock leaked into Zone A/B/C production build."),
    (ETestOrphanWhitebox, "E-TEST-ORPHAN-WHITEBOX", "08_testing", "Whitebox `*_test.gift` file has nonzero incoming dependency degree or missing target."),
    (ETimeWallInDeadline, "E-TIME-WALL-IN-DEADLINE", "05_runtime", "Wall-clock time used in deterministic deadline context."),
    (ETypAmbiguous, "E-TYP-AMBIGUOUS", "02_types", "Ambiguous type inference requires explicit annotation."),
    (ETypBreakMix, "E-TYP-BREAK-MIX", "02_types", "Inconsistent `break` value types in loop."),
    (ETypPolyRecursion, "E-TYP-POLY-RECURSION", "02_types", "Polymorphic recursion without explicit rank annotation."),
    (EUpgIdempotencyEpoch, "E-UPG-IDEMPOTENCY-EPOCH", "05_runtime", "Idempotency key epoch mismatch during replay/upgrade."),
    (EVerLaunder, "E-VER-LAUNDER", "06_tcb", "Attempted proof/verdict laundering across Zone boundary."),
    (EVerWallclockBanned, "E-VER-WALLCLOCK-BANNED", "06_tcb", "Wall-clock syscall banned in Wall-2 verifier."),
    (EVisExportCollision, "E-VIS-EXPORT-COLLISION", "02_visibility", "Duplicate or colliding public export symbol in package facade."),
    (EVisFacadeNonExport, "E-VIS-FACADE-NON-EXPORT", "02_visibility", "`lib.gift`/`workspace.gift` facade re-exports non-public item."),
    (EVisLeak, "E-VIS-LEAK", "02_visibility", "Private type leaked in public function/type signature."),
    (EVisManifestDrift, "E-VIS-MANIFEST-DRIFT", "02_visibility", "Derived `ExportManifest` hash differs from facade AST."),
    (EVisPrivateField, "E-VIS-PRIVATE-FIELD", "02_visibility", "Access to private struct field outside defining module."),
    (EVisPrivateItem, "E-VIS-PRIVATE-ITEM", "02_visibility", "Access to private module item outside defining scope."),
    (EZoneBoundary, "E-ZONE-BOUNDARY", "02_zones", "Illegal cross-zone call or effect escalation (Zone A/B/C)."),
    (EZoneCaptureViolation, "E-ZONE-CAPTURE-VIOLATION", "02_zones", "Zone A closure/region captures disallowed Zone B/C handle."),
    (EZonePtrintForbidden, "E-ZONE-PTRINT-FORBIDDEN", "02_zones", "Pointer-to-integer cast (`ptr2int`) forbidden outside Zone C."),
    (WDecideAmbiguous, "W-DECIDE-AMBIGUOUS", "04_decide", "Non-strict `decide` encountered ambiguous solution."),
    (WMemFalseSharing, "W-MEM-FALSE-SHARING", "03_memory", "Adjacent atomic/mutable fields may suffer cache-line false sharing."),
    (WSecTerminationChannel, "W-SEC-TERMINATION-CHANNEL", "05_ct", "Potential secret-dependent termination channel."),
}

impl fmt::Display for DiagCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code_str())
    }
}

const PREFIX_REWRITES: &[(&str, &str)] = &[
    ("ERR-", "E-"),
    ("WARN-", "W-"),
    ("E-TYPE-", "E-TYP-"),
    ("E-ZONEA-", "E-ZONE-"),
    ("E-ZON-", "E-ZONE-"),
];

/// Normalizes a legacy or loosely formatted diagnostic code string:
/// trims whitespace, converts ASCII letters to uppercase, replaces `_` with `-`,
/// strips optional `GIFT-` prefix, and normalizes legacy severity/subsystem prefixes
/// (`ERR-` -> `E-`, `WARN-` -> `W-`, `E-TYPE-` -> `E-TYP-`, `E-ZONEA-` -> `E-ZONE-`,
/// `E-ZON-` -> `E-ZONE-`).
fn normalize_code_prefix(raw: &str) -> String {
    let upper: String = raw
        .trim()
        .chars()
        .map(|ch| {
            if ch == '_' {
                '-'
            } else {
                ch.to_ascii_uppercase()
            }
        })
        .collect();
    let mut norm = upper.strip_prefix("GIFT-").unwrap_or(&upper).to_owned();
    for &(from, to) in PREFIX_REWRITES {
        if let Some(rest) = norm.strip_prefix(from) {
            norm = format!("{to}{rest}");
        }
    }
    norm
}

const LEGACY_GROUPS: &[(DiagCode, &[&str])] = &[
    (DiagCode::ECapNoCodec, &["E-CAP-BUDGET-EXCEEDED"]),
    (
        DiagCode::EEffLinearMultishot,
        &[
            "E-EFF-CAPABILITY-MISSING",
            "E-EFF-CLOSURE-ESCAPE",
            "E-EFF-CORE-M0-IMPURE",
            "E-EFF-CPS-IN-NONCPS",
            "E-EFF-LEASE-ESCAPE",
            "E-EFF-ROW-MISMATCH",
            "E-EFF-UNDECLARED",
            "E-EFF-UNHANDLED-EFFECT",
        ],
    ),
    (
        DiagCode::ELexBidi,
        &[
            "E-LEX-BIDI-CONTROL",
            "E-LEX-DEDENT-UNDERFLOW",
            "E-LEX-FORBIDDEN-AT",
            "E-LEX-INPUT-TOO-LARGE",
            "E-LEX-INVALID-EXPONENT",
            "E-LEX-INVALID-IDENT",
            "E-LEX-INVALID-RADIX-LIT",
            "E-LEX-NO-FN-KW",
            "E-LEX-NO-MANUAL-BITWIDTH",
            "E-LEX-NO-MODULE-KW",
            "E-LEX-NON-ASCII-IDENT",
        ],
    ),
    (DiagCode::EMemAtomicZone, &["E-MEM-STACK-OVERFLOW"]),
    (
        DiagCode::EVisLeak,
        &["E-MOD-WILDCARD-IMPORT-FORBIDDEN", "E-VIS-ESCAPE"],
    ),
    (DiagCode::EObsSecretLeak, &["E-OBS-UNBOUNDED-CARDINALITY"]),
    (
        DiagCode::EPkgCapEscape,
        &["E-PKG-CYCLIC-DEPENDENCY", "E-PKG-DIAMOND-CONFLICT"],
    ),
    (
        DiagCode::ESecExposeCps,
        &[
            "E-SEC-FIREWALL-AUDIT-MISSING",
            "E-SEC-SECRET-IN-INTERP",
            "E-SEC-SECRET-LEAKAGE",
            "E-SEC-TAINT-UNVALIDATED-INGRESS",
            "E-SEC-ZONE-C-DEADLINE-EXCEEDED",
            "E-SEC-ZONE-C-FFI-IN-ZONE-A",
            "E-SEC-ZONE-C-FUEL-EXHAUSTED",
            "E-SEC-ZONE-C-PANIC-CONTAINED",
        ],
    ),
    (
        DiagCode::ESynChainAssign,
        &[
            "E-SYN-BIDI-TROJAN",
            "E-SYN-BLOCK-BRACE-ONLY",
            "E-SYN-BOM",
            "E-SYN-CHAINED-COMPARISON",
            "E-SYN-CTOR-REQUIRES-PARENS",
            "E-SYN-DUP-FIELD",
            "E-SYN-EXPECTED-EXPR",
            "E-SYN-EXPECTED-IDENT",
            "E-SYN-EXPECTED-ITEM",
            "E-SYN-EXPECTED-PATTERN",
            "E-SYN-EXPECTED-TYPE",
            "E-SYN-FOR-IN",
            "E-SYN-FORBIDDEN-BLOCK-COMMENT",
            "E-SYN-FORBIDDEN-OPT-CHAIN",
            "E-SYN-FORBIDDEN-SEMICOLON",
            "E-SYN-FORBIDDEN-TRAILING-CLOSURE",
            "E-SYN-INVALID-NAMED-ARG",
            "E-SYN-INVALID-UTF8",
            "E-SYN-LEX-INVALID-ESCAPE",
            "E-SYN-LEX-UNEXPECTED-CHAR",
            "E-SYN-LEX-UNTERMINATED-COMMENT",
            "E-SYN-LEX-UNTERMINATED-STRING",
            "E-SYN-LOOP-CTRL-OUTSIDE-LOOP",
            "E-SYN-MAX-DEPTH",
            "E-SYN-MIXED-BLOCK-MODE",
            "E-SYN-MULTI-PLACEHOLDER",
            "E-SYN-NO-SEMICOLON",
            "E-SYN-NON-NFC",
            "E-SYN-STREAM-SAFE-OVERFLOW",
            "E-SYN-TRAILING-CLOSURE-FORBIDDEN",
            "E-SYN-UNEXPECTED-TOKEN",
            "E-SYN-UNIT-BODY",
        ],
    ),
    (
        DiagCode::ETypAmbiguous,
        &[
            "E-TYP-AMBIGUOUS-DOT-VARIANT",
            "E-TYP-ARG-ARITY",
            "E-TYP-ARG-MISMATCH",
            "E-TYP-CHECK-ELSE-NOT-NEVER",
            "E-TYP-COND-NOT-BOOL",
            "E-TYP-GUARD-MUST-BE-NEVER",
            "E-TYP-GUARD-NOT-BOOL",
            "E-TYP-LET-MISMATCH",
            "E-TYP-MATCH-ARM-MISMATCH",
            "E-TYP-MISSING-FIELD",
            "E-TYP-MISSING-UNIT",
            "E-TYP-NO-RUNTIME-TYPE-INSPECT",
            "E-TYP-NON-EXHAUSTIVE",
            "E-TYP-NON-EXHAUSTIVE-MATCH",
            "E-TYP-OR-PAT-BINDING-MISMATCH",
            "E-TYP-REDUNDANT-ARM",
            "E-TYP-RET-MISMATCH",
            "E-TYP-SLOT-ASSIGN-MISMATCH",
            "E-TYP-SLOT-INIT-MISMATCH",
            "E-TYP-SLOT-NON-NUMERIC",
            "E-TYP-SLOT-OP-MISMATCH",
            "E-TYP-STALE-AFTER-SUSPEND",
            "E-TYP-UNKNOWN-IDENT",
            "E-TYP-UNKNOWN-METHOD",
            "E-TYP-UNSUPPORTED-DECL-FEATURE",
            "E-TYP-WHEN-BRANCH-MISMATCH",
            "E-TYP-WHEN-MISSING-ELSE",
            "E-TYP-ZONE-A-FLOAT",
        ],
    ),
    (
        DiagCode::EVerLaunder,
        &[
            "E-VER-COUNTEREXAMPLE-FOUND",
            "E-VER-INDEX-UNPROVED",
            "E-VER-INVARIANT-BROKEN-AT-CALL",
            "E-VER-LOOP-BOUND-EXCEEDED",
            "E-VER-LOOP-NON-TERMINATING",
            "E-VER-MEASURE-NOT-DECREASING",
            "E-VER-NONLINEAR-UNPROVED",
            "E-VER-PROOF-LAUNDERING",
            "E-VER-PROOF-TIMEOUT",
            "E-VER-UNBOUNDED-FOR",
            "E-VER-WALL2-REJECTED",
        ],
    ),
    (
        DiagCode::WDecideAmbiguous,
        &[
            "W-DEAD-CODE",
            "W-LIFT-FLOAT-TO-DECIMAL",
            "W-MONO-QUOTA-FN",
            "W-MONO-QUOTA-TOTAL",
            "W-OWN-LAYOUT-WIDENED",
            "W-PAT-REDUNDANT",
        ],
    ),
];

fn lookup_mapped_legacy(code: &str) -> Option<DiagCode> {
    LEGACY_GROUPS
        .iter()
        .find_map(|&(target, codes)| codes.contains(&code).then_some(target))
}

/// Maps a legacy (231-code) or prefix-normalized diagnostic code to its canonical
/// Gift Core v1.0 [`DiagCode`] per `repo_diagnostics_crosswalk.json`.
///
/// - Canonical v1 codes (including the 3 `DIRECT_MATCH` codes) resolve directly.
/// - All 111 `MAPPED_TO_V1` legacy codes resolve to their target v1 [`DiagCode`].
/// - Retired legacy codes (`RETIRED_LEGACY`) and unknown codes return `None`.
#[must_use]
pub fn legacy_crosswalk(legacy_code: &str) -> Option<DiagCode> {
    DiagCode::from_code_str(legacy_code)
        .or_else(|| lookup_mapped_legacy(legacy_code))
        .or_else(|| {
            let normalized = normalize_code_prefix(legacy_code);
            DiagCode::from_code_str(&normalized).or_else(|| lookup_mapped_legacy(&normalized))
        })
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
    fn with_severity(
        code: DiagCode,
        severity: DiagSeverity,
        span: impl Into<Span>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code,
            severity,
            span: span.into(),
            message: message.into(),
            notes: Vec::new(),
            fix_hint: None,
        }
    }

    /// Creates a diagnostic using the code's default severity.
    #[must_use]
    pub fn new(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self::with_severity(code, code.default_severity(), span, message)
    }

    /// Creates an error diagnostic explicitly.
    #[must_use]
    pub fn error(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self::with_severity(code, DiagSeverity::Error, span, message)
    }

    /// Creates a warning diagnostic explicitly.
    #[must_use]
    pub fn warning(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self::with_severity(code, DiagSeverity::Warning, span, message)
    }

    /// Creates a note diagnostic explicitly.
    #[must_use]
    pub fn note(code: DiagCode, span: impl Into<Span>, message: impl Into<String>) -> Self {
        Self::with_severity(code, DiagSeverity::Note, span, message)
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

    fn count_severity(&self, severity: DiagSeverity) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.severity == severity)
            .count()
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
        self.count_severity(DiagSeverity::Error)
    }

    /// Returns the number of warning diagnostics.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.count_severity(DiagSeverity::Warning)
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

const JSON_ESCAPES: &[(char, &str)] = &[
    ('"', "\\\""),
    ('\\', "\\\\"),
    ('\u{08}', "\\b"),
    ('\u{0C}', "\\f"),
    ('\n', "\\n"),
    ('\r', "\\r"),
    ('\t', "\\t"),
];

/// Appends a JSON-escaped string literal (including surrounding quotes) to `out`.
fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        if let Some(&(_, esc)) = JSON_ESCAPES.iter().find(|&&(c, _)| c == ch) {
            out.push_str(esc);
        } else if (ch as u32) < 0x20 {
            let _ = write!(out, "\\u{:04x}", ch as u32);
        } else {
            out.push(ch);
        }
    }
    out.push('"');
}

fn write_json_fields(out: &mut String, fields: &[(&str, &str)]) {
    for &(prefix, val) in fields {
        out.push_str(prefix);
        write_json_string(out, val);
    }
}

const SARIF_HEADER: &str = "{\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\",\"version\":\"2.1.0\",\"runs\":[{\"tool\":{\"driver\":{\"name\":\"giftc\",\"version\":\"1.0.0\",\"rules\":[";

/// Deterministically serializes `diagnostics` to an OASIS SARIF 2.1.0 JSON document
/// using pure Rust `std` with zero external crates.
///
/// Line and column numbers in SARIF regions are 1-based (UTF-16 columns per LSP/SARIF
/// convention), accompanied by exact `byteOffset` and `byteLength`.
#[must_use]
pub fn to_sarif_json(diagnostics: &[Diagnostic], line_index: &LineIndex) -> String {
    let rules_set: BTreeSet<DiagCode> = diagnostics.iter().map(|d| d.code).collect();
    let mut out = String::with_capacity(512 + diagnostics.len() * 256);
    out.push_str(SARIF_HEADER);

    for (idx, &code) in rules_set.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        write_json_fields(
            &mut out,
            &[
                ("{\"id\":", code.code_str()),
                (",\"shortDescription\":{\"text\":", code.summary()),
                (
                    "},\"defaultConfiguration\":{\"level\":",
                    code.default_severity().as_str(),
                ),
                ("},\"properties\":{\"category\":", code.category()),
            ],
        );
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
        let uri = line_index.uri().map_or_else(
            || Cow::Owned(format!("file_{}.gift", diag.span.file.0)),
            Cow::Borrowed,
        );

        write_json_fields(
            &mut out,
            &[
                ("{\"ruleId\":", diag.code.code_str()),
                (",\"level\":", diag.severity.as_str()),
                (",\"message\":{\"text\":", diag.message.as_str()),
                (
                    "},\"locations\":[{\"physicalLocation\":{\"artifactLocation\":{\"uri\":",
                    uri.as_ref(),
                ),
            ],
        );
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
            if let Some(hint) = &diag.fix_hint {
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
        const CASES: &[(&str, Option<DiagCode>)] = &[
            // Direct matches (3)
            ("E-LEX-BIDI", Some(DiagCode::ELexBidi)),
            ("E-LEX-NO-BLOCK-COMMENT", Some(DiagCode::ELexNoBlockComment)),
            ("E-TYP-POLY-RECURSION", Some(DiagCode::ETypPolyRecursion)),
            // MAPPED_TO_V1 spot checks across subsystems
            ("E-CAP-BUDGET-EXCEEDED", Some(DiagCode::ECapNoCodec)),
            ("E-EFF-ROW-MISMATCH", Some(DiagCode::EEffLinearMultishot)),
            ("E-MEM-STACK-OVERFLOW", Some(DiagCode::EMemAtomicZone)),
            ("E-MOD-WILDCARD-IMPORT-FORBIDDEN", Some(DiagCode::EVisLeak)),
            ("E-PKG-DIAMOND-CONFLICT", Some(DiagCode::EPkgCapEscape)),
            ("E-SEC-ZONE-C-FFI-IN-ZONE-A", Some(DiagCode::ESecExposeCps)),
            ("E-SYN-FORBIDDEN-SEMICOLON", Some(DiagCode::ESynChainAssign)),
            ("E-TYP-NON-EXHAUSTIVE-MATCH", Some(DiagCode::ETypAmbiguous)),
            ("E-VER-PROOF-LAUNDERING", Some(DiagCode::EVerLaunder)),
            ("E-VIS-ESCAPE", Some(DiagCode::EVisLeak)),
            ("W-DEAD-CODE", Some(DiagCode::WDecideAmbiguous)),
            // Prefix & case/underscore normalization
            ("  gift-e_lex_bidi  ", Some(DiagCode::ELexBidi)),
            ("ERR-ZONE-BOUNDARY", Some(DiagCode::EZoneBoundary)),
            ("WARN-MEM-FALSE-SHARING", Some(DiagCode::WMemFalseSharing)),
            ("E-TYPE-AMBIGUOUS", Some(DiagCode::ETypAmbiguous)),
            ("E-ZON-BOUNDARY", Some(DiagCode::EZoneBoundary)),
            ("GIFT-E-CAP-BUDGET-EXCEEDED", Some(DiagCode::ECapNoCodec)),
            // Retired legacy codes return None
            ("E-CHK-TYPE-MISMATCH", None),
            ("E-SSOT-LEAN-001", None),
            ("E-UNKNOWN-CODE", None),
        ];
        for &(input, expected) in CASES {
            assert_eq!(legacy_crosswalk(input), expected, "input: {input}");
        }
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

        assert_eq!(sarif_a, sarif_b);

        const EXPECTED_SUBSTRINGS: &[&str] = &[
            "\"version\":\"2.1.0\"",
            "\"$schema\":\"https://json.schemastore.org/sarif-2.1.0.json\"",
            "\"uri\":\"src/example.gift\"",
            "reserved \\\"__bad\\\" path\\\\name\\nwith\\ttab\\u0007bell",
            // 1-based line 2, UTF-16 column: "let " (4) + "😀" (2) + " = " (3) = 9 -> 1-based col 10
            "\"startLine\":2,\"startColumn\":10,\"endLine\":2,\"endColumn\":15",
            "\"notes\":[\"note 1: avoid `__*`\"]",
            "\"fixHint\":\"rename to `bad`\"",
        ];
        for &needle in EXPECTED_SUBSTRINGS {
            assert!(
                sarif_a.contains(needle),
                "missing SARIF substring: {needle}"
            );
        }

        // Deduplicated rules: E-LEX-DOUBLE-UNDERSCORE appears once in rules (id field)
        assert_eq!(
            sarif_a
                .matches("\"id\":\"E-LEX-DOUBLE-UNDERSCORE\"")
                .count(),
            1
        );
        assert_eq!(sarif_a.matches("\"id\":\"W-MEM-FALSE-SHARING\"").count(), 1);
        assert_eq!(
            sarif_a
                .matches("\"ruleId\":\"E-LEX-DOUBLE-UNDERSCORE\"")
                .count(),
            2
        );

        let empty = to_sarif_json(&[], &line_index);
        assert!(empty.contains("\"rules\":[]"));
        assert!(empty.contains("\"results\":[]"));
    }
}
