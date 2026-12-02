// SPDX-License-Identifier: MPL-2.0
//! Canonical Gift Core v1.0 diagnostic taxonomy (`DiagCode`, `DiagSeverity`,
//! `Diagnostic`, `DiagnosticBag`), legacy 231-to-98 crosswalk, and pure-Rust
//! OASIS SARIF 2.1.0 serializer.
//!
//! All 126 diagnostic codes, subsystems, severities, and summaries strictly match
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
    (
        core: [$(($variant:ident, $code:literal, $cat:literal, $summary:literal)),* $(,)?],
        extended: [$(($ext_variant:ident, $ext_code:literal, $ext_cat:literal, $ext_summary:literal)),* $(,)?] $(,)?
    ) => {
        /// Canonical Gift Core v1.0 diagnostic codes (126 core + 4 extended registry codes).
        #[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
        pub enum DiagCode {
            $($variant,)*
            $($ext_variant,)*
        }

        impl DiagCode {
            /// All 126 core canonical Gift Core v1.0 diagnostic codes in sorted order.
            pub const ALL: [Self; 126] = [$(Self::$variant,)*];

            /// All 130 canonical + extended diagnostic codes (bijective with `diagnostics_v1.json`).
            pub const ALL_EXTENDED: [Self; 130] = [$(Self::$variant,)* $(Self::$ext_variant,)*];

            const META: [DiagMeta; 130] = [
                $(DiagMeta { code: $code, category: $cat, summary: $summary },)*
                $(DiagMeta { code: $ext_code, category: $ext_cat, summary: $ext_summary },)*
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
                    Self::WDeadCode
                    | Self::WDecideAmbiguous
                    | Self::WLiftFloatToDecimal
                    | Self::WMemFalseSharing
                    | Self::WMonoQuota
                    | Self::WOwnLayoutWidened
                    | Self::WPatRedundant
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
                    $($ext_code => Some(Self::$ext_variant),)*
                    _ => None,
                }
            }
        }
    };
}

define_diag_codes! {
    core: [
    (EAbiLinearZstForbidden, "E-ABI-LINEAR-ZST-FORBIDDEN", "02_abi", "Zero-sized linear type (`Linear + Size==0`) forbidden across ABI."),
    (EAbiSecretExport, "E-ABI-SECRET-EXPORT", "02_abi", "`Secret<T>` cannot cross public/FFI ABI boundary."),
    (EApiAmbiguousStrLen, "E-API-AMBIGUOUS-STR-LEN", "02_types", "Ambiguous `.len()` on string; must specify `.byte_len()` or `.char_count()`."),
    (ECapBudgetExceeded, "E-CAP-BUDGET-EXCEEDED", "02_types", "Type or operation exceeded declared capability budget."),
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
    (EDistCalmViolation, "E-DIST-CALM-VIOLATION", "07_distributed", "Non-monotonic operation violates CALM distributed consistency barrier."),
    (EEffCpsInNoncps, "E-EFF-CPS-IN-NONCPS", "02_effects", "CPS/resumable effect invoked outside CPS-capable context."),
    (EEffLinearMultishot, "E-EFF-LINEAR-MULTISHOT", "02_effects", "Linear resource captured in multi-shot or resumable handler."),
    (EEffNonterm, "E-EFF-NONTERM", "02_effects", "Zone A function failed structural termination check."),
    (EEffRowMismatch, "E-EFF-ROW-MISMATCH", "02_effects", "Function or handler effect row does not match declared effect signature."),
    (EEffUndeclared, "E-EFF-UNDECLARED", "02_effects", "Effect performed without declaration in function signature or enclosing handler."),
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
    (ELexInvalidIdent, "E-LEX-INVALID-IDENT", "01_lexer", "Identifier violates ASCII/NFC lexical rules or reserved bitwidth syntax."),
    (ELexInvalidLiteral, "E-LEX-INVALID-LITERAL", "01_lexer", "Malformed numeric, radix, exponent, or string literal."),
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
    (EObsUnboundedCardinality, "E-OBS-UNBOUNDED-CARDINALITY", "05_obs", "Observability metric/label has unbounded cardinality."),
    (EPkgCapEscape, "E-PKG-CAP-ESCAPE", "08_pkg", "Higher-order closure/callback attempts to escape package capability boundary."),
    (EPkgCapExceeded, "E-PKG-CAP-EXCEEDED", "08_pkg", "Package requests capability outside declared `gift.toml` manifest."),
    (EPkgDiamondConflict, "E-PKG-DIAMOND-CONFLICT", "08_pkg", "Incompatible diamond dependency versions in package graph."),
    (EPkgEffectMismatch, "E-PKG-EFFECT-MISMATCH", "08_pkg", "Package dependency effect signature mismatch."),
    (EPkgKeyCollision, "E-PKG-KEY-COLLISION", "08_pkg", "Package key or namespace collision."),
    (EPortNotObjSafe, "E-PORT-NOT-OBJ-SAFE", "02_ports", "`port` interface is not object-safe."),
    (ERegrOrphan, "E-REGR-ORPHAN", "08_testing", "Regression `.gftr` trace not bound to any active `GFTREC01` test/spec target."),
    (EResModValCollision, "E-RES-MOD-VAL-COLLISION", "02_modules", "Module name collides with value/type binding in same scope."),
    (ESecExposeCps, "E-SEC-EXPOSE-CPS", "02_secret", "`Secret<T>` cannot escape via CPS/closure/effect suspension."),
    (ESecForbiddenImpl, "E-SEC-FORBIDDEN-IMPL", "02_secret", "Forbidden trait/capability impl on `Secret<T>` (e.g., `PureFrozen`, `Display`, `Eq`)."),
    (ESecPcPersist, "E-SEC-PC-PERSIST", "02_secret", "Secret-dependent program counter / branch cannot persist."),
    (ESecSecretLeakage, "E-SEC-SECRET-LEAKAGE", "02_secret", "Secret value leaked into non-secret sink, interpolation, or log."),
    (ESecTaintUnvalidatedIngress, "E-SEC-TAINT-UNVALIDATED-INGRESS", "02_secret", "Unvalidated external ingress data reached privileged sink."),
    (EStar11Coupling, "E-STAR11-COUPLING", "09_star11", "Forbidden cross-crate dependency violating the dual-wall workspace DAG."), // lint-ignore: PROF-JARGON
    (EStrRawSlice, "E-STR-RAW-SLICE", "02_types", "Raw byte slicing on UTF-8 `Str` prohibited."),
    (ESynChainAssign, "E-SYN-CHAIN-ASSIGN", "01_syntax", "Chained assignment (`a = b = c`) prohibited."),
    (ESynExpectedItem, "E-SYN-EXPECTED-ITEM", "01_syntax", "Expected top-level declaration or structural syntax item."),
    (ESynLoopCtrlOutside, "E-SYN-LOOP-CTRL-OUTSIDE", "01_syntax", "`break`/`continue` used outside enclosing `while` loop."),
    (ESynMaxDepth, "E-SYN-MAX-DEPTH", "01_syntax", "Parser AST/expression nesting exceeded deterministic recursion limit."),
    (ESynNoMacro, "E-SYN-NO-MACRO", "01_syntax", "Procedural/syntactic macros prohibited."),
    (ESynNoUnsafe, "E-SYN-NO-UNSAFE", "01_syntax", "`unsafe` keyword prohibited in Gift Core."),
    (ESynUnexpectedToken, "E-SYN-UNEXPECTED-TOKEN", "01_syntax", "Unexpected token encountered during LL(1) parsing."),
    (ESynWildcardImport, "E-SYN-WILDCARD-IMPORT", "01_syntax", "Wildcard `use ...::*` import prohibited."),
    (ETcbOutDegree, "E-TCB-OUT-DEGREE", "06_tcb", "Wall-2 TCB module exceeds allowed dependency out-degree."),
    (ETcbSelfCert, "E-TCB-SELF-CERT", "06_tcb", "Untrusted Zone B/C component attempted self-certification."),
    (ETcbUnsafe, "E-TCB-UNSAFE", "06_tcb", "`unsafe` or forbidden primitive detected inside Wall-2 TCB."),
    (ETestDomainLeak, "E-TEST-DOMAIN-LEAK", "08_testing", "`TestOnly` item or mock leaked into Zone A/B/C production build."),
    (ETestOrphanWhitebox, "E-TEST-ORPHAN-WHITEBOX", "08_testing", "Whitebox `*_test.gift` file has nonzero incoming dependency degree or missing target."),
    (ETimeWallInDeadline, "E-TIME-WALL-IN-DEADLINE", "05_runtime", "Wall-clock time used in deterministic deadline context."),
    (ETypAmbiguous, "E-TYP-AMBIGUOUS", "02_types", "Ambiguous type inference requires explicit annotation."),
    (ETypArityMismatch, "E-TYP-ARITY-MISMATCH", "02_types", "Call or type constructor argument count does not match declaration."),
    (ETypBreakMix, "E-TYP-BREAK-MIX", "02_types", "Inconsistent `break` value types in loop."),
    (ETypMismatch, "E-TYP-MISMATCH", "02_types", "Expression type does not match expected type."),
    (ETypMissingField, "E-TYP-MISSING-FIELD", "02_types", "Required record/struct field missing in initializer or pattern."),
    (ETypNonExhaustive, "E-TYP-NON-EXHAUSTIVE", "02_types", "Pattern match does not cover all reachable variants."),
    (ETypPolyRecursion, "E-TYP-POLY-RECURSION", "02_types", "Polymorphic recursion without explicit rank annotation."),
    (ETypUnknownIdent, "E-TYP-UNKNOWN-IDENT", "02_types", "Unresolved identifier, method, or type name in scope."),
    (EUpgIdempotencyEpoch, "E-UPG-IDEMPOTENCY-EPOCH", "05_runtime", "Idempotency key epoch mismatch during replay/upgrade."),
    (EVerCounterexample, "E-VER-COUNTEREXAMPLE", "06_tcb", "Verifier produced a concrete counterexample refuting obligation."),
    (EVerIndexUnproved, "E-VER-INDEX-UNPROVED", "06_tcb", "Slice/array index or nonlinear invariant could not be proved in bounds."),
    (EVerLaunder, "E-VER-LAUNDER", "06_tcb", "Attempted proof/verdict laundering across Zone boundary."),
    (EVerLoopBound, "E-VER-LOOP-BOUND", "06_tcb", "Loop termination measure or iteration bound could not be proved."),
    (EVerTimeout, "E-VER-TIMEOUT", "06_tcb", "Verification solver exceeded deterministic time/fuel budget."),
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
    (WDeadCode, "W-DEAD-CODE", "02_types", "Unreachable or dead code detected after control-flow termination."),
    (WDecideAmbiguous, "W-DECIDE-AMBIGUOUS", "04_decide", "Non-strict `decide` encountered ambiguous solution."),
    (WLiftFloatToDecimal, "W-LIFT-FLOAT-TO-DECIMAL", "02_types", "Floating-point literal implicitly lifted to exact Decimal representation."),
    (WMemFalseSharing, "W-MEM-FALSE-SHARING", "03_memory", "Adjacent atomic/mutable fields may suffer cache-line false sharing."),
    (WMonoQuota, "W-MONO-QUOTA", "02_mono", "Monomorphization specialization count approaching configured quota."),
    (WOwnLayoutWidened, "W-OWN-LAYOUT-WIDENED", "03_memory", "Struct or enum memory layout widened due to alignment or ownership padding."),
    (WPatRedundant, "W-PAT-REDUNDANT", "02_types", "Match arm or pattern is unreachable/redundant."),
    (WSecTerminationChannel, "W-SEC-TERMINATION-CHANNEL", "05_ct", "Potential secret-dependent termination channel."),
    ],
    extended: [
    (EEffNonReentrant, "E-EFF-NON-REENTRANT", "02_effects", "Effect handler re-entrancy violation; handler cannot re-enter while active."),
    (ETypBudgetExceeded, "E-TYP-BUDGET-EXCEEDED", "02_types", "Type-checker inference or constraint solver exceeded deterministic budget."),
    (EVerEvidenceLaundering, "E-VER-EVIDENCE-LAUNDERING", "06_verify", "Attempted to launder unverified or lower-tier evidence into a higher proof tier."),
    (EVerContradiction, "E-VER-CONTRADICTION", "06_verify", "Contract premises or assertions are mutually contradictory (vacuous truth)."),
    ],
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
    // 01_lexer: exact lexical error routing (0 collapse into syntax)
    (
        DiagCode::ELexBidi,
        &["E-LEX-BIDI-CONTROL", "E-SYN-BIDI-TROJAN"],
    ),
    (DiagCode::ELexNoAt, &["E-LEX-FORBIDDEN-AT"]),
    (
        DiagCode::ELexNoBlockComment,
        &["E-SYN-FORBIDDEN-BLOCK-COMMENT"],
    ),
    (DiagCode::ELexNoOptChain, &["E-SYN-FORBIDDEN-OPT-CHAIN"]),
    (
        DiagCode::ELexNoSemi,
        &["E-SYN-FORBIDDEN-SEMICOLON", "E-SYN-NO-SEMICOLON"],
    ),
    (
        DiagCode::ELexInvalidIdent,
        &[
            "E-LEX-INVALID-IDENT",
            "E-LEX-NO-FN-KW",
            "E-LEX-NO-MANUAL-BITWIDTH",
            "E-LEX-NO-MODULE-KW",
            "E-LEX-NON-ASCII-IDENT",
        ],
    ),
    (
        DiagCode::ELexInvalidLiteral,
        &[
            "E-LEX-DEDENT-UNDERFLOW",
            "E-LEX-INPUT-TOO-LARGE",
            "E-LEX-INVALID-EXPONENT",
            "E-LEX-INVALID-RADIX-LIT",
            "E-SYN-LEX-INVALID-ESCAPE",
            "E-SYN-LEX-UNEXPECTED-CHAR",
            "E-SYN-LEX-UNTERMINATED-COMMENT",
            "E-SYN-LEX-UNTERMINATED-STRING",
        ],
    ),
    // 01_syntax: orthogonal parser/syntax categories
    (
        DiagCode::ESynLoopCtrlOutside,
        &["E-SYN-LOOP-CTRL-OUTSIDE-LOOP"],
    ),
    (
        DiagCode::ESynWildcardImport,
        &["E-MOD-WILDCARD-IMPORT-FORBIDDEN"],
    ),
    (
        DiagCode::ESynMaxDepth,
        &["E-SYN-MAX-DEPTH", "E-SYN-STREAM-SAFE-OVERFLOW"],
    ),
    (
        DiagCode::ESynExpectedItem,
        &[
            "E-SYN-BLOCK-BRACE-ONLY",
            "E-SYN-CTOR-REQUIRES-PARENS",
            "E-SYN-DUP-FIELD",
            "E-SYN-EXPECTED-EXPR",
            "E-SYN-EXPECTED-IDENT",
            "E-SYN-EXPECTED-ITEM",
            "E-SYN-EXPECTED-PATTERN",
            "E-SYN-EXPECTED-TYPE",
            "E-SYN-FOR-IN",
            "E-SYN-INVALID-NAMED-ARG",
            "E-SYN-MIXED-BLOCK-MODE",
            "E-SYN-UNIT-BODY",
        ],
    ),
    (
        DiagCode::ESynUnexpectedToken,
        &[
            "E-SYN-BOM",
            "E-SYN-CHAINED-COMPARISON",
            "E-SYN-FORBIDDEN-TRAILING-CLOSURE",
            "E-SYN-INVALID-UTF8",
            "E-SYN-MULTI-PLACEHOLDER",
            "E-SYN-NON-NFC",
            "E-SYN-TRAILING-CLOSURE-FORBIDDEN",
            "E-SYN-UNEXPECTED-TOKEN",
        ],
    ),
    // 02_types / 02_visibility / 02_zones
    (DiagCode::ECapBudgetExceeded, &["E-CAP-BUDGET-EXCEEDED"]),
    (
        DiagCode::ETypAmbiguous,
        &[
            "E-TYP-AMBIGUOUS-DOT-VARIANT",
            "E-TYP-NO-RUNTIME-TYPE-INSPECT",
            "E-TYP-UNSUPPORTED-DECL-FEATURE",
        ],
    ),
    (
        DiagCode::ETypArityMismatch,
        &["E-TYP-ARG-ARITY", "E-TYP-MISSING-UNIT"],
    ),
    (
        DiagCode::ETypMismatch,
        &[
            "E-TYP-ARG-MISMATCH",
            "E-TYP-CHECK-ELSE-NOT-NEVER",
            "E-TYP-COND-NOT-BOOL",
            "E-TYP-GUARD-MUST-BE-NEVER",
            "E-TYP-GUARD-NOT-BOOL",
            "E-TYP-LET-MISMATCH",
            "E-TYP-MATCH-ARM-MISMATCH",
            "E-TYP-OR-PAT-BINDING-MISMATCH",
            "E-TYP-RET-MISMATCH",
            "E-TYP-SLOT-ASSIGN-MISMATCH",
            "E-TYP-SLOT-INIT-MISMATCH",
            "E-TYP-SLOT-NON-NUMERIC",
            "E-TYP-SLOT-OP-MISMATCH",
            "E-TYP-STALE-AFTER-SUSPEND",
            "E-TYP-WHEN-BRANCH-MISMATCH",
            "E-TYP-WHEN-MISSING-ELSE",
        ],
    ),
    (DiagCode::ETypMissingField, &["E-TYP-MISSING-FIELD"]),
    (
        DiagCode::ETypNonExhaustive,
        &["E-TYP-NON-EXHAUSTIVE", "E-TYP-NON-EXHAUSTIVE-MATCH"],
    ),
    (
        DiagCode::ETypUnknownIdent,
        &["E-TYP-UNKNOWN-IDENT", "E-TYP-UNKNOWN-METHOD"],
    ),
    (
        DiagCode::WPatRedundant,
        &["E-TYP-REDUNDANT-ARM", "W-PAT-REDUNDANT"],
    ),
    (
        DiagCode::EZoneBoundary,
        &[
            "E-TYP-ZONE-A-FLOAT",
            "E-SEC-ZONE-C-FFI-IN-ZONE-A",
            "E-SEC-ZONE-C-PANIC-CONTAINED",
        ],
    ),
    (
        DiagCode::ETimeWallInDeadline,
        &["E-SEC-ZONE-C-DEADLINE-EXCEEDED"],
    ),
    (DiagCode::EVisLeak, &["E-VIS-ESCAPE"]),
    // 02_effects
    (
        DiagCode::EEffUndeclared,
        &[
            "E-EFF-CAPABILITY-MISSING",
            "E-EFF-UNDECLARED",
            "E-EFF-UNHANDLED-EFFECT",
        ],
    ),
    (
        DiagCode::EEffCpsInNoncps,
        &[
            "E-EFF-CLOSURE-ESCAPE",
            "E-EFF-CPS-IN-NONCPS",
            "E-EFF-LEASE-ESCAPE",
        ],
    ),
    (
        DiagCode::EEffRowMismatch,
        &["E-EFF-CORE-M0-IMPURE", "E-EFF-ROW-MISMATCH"],
    ),
    // 02_secret / 05_obs
    (
        DiagCode::EObsUnboundedCardinality,
        &["E-OBS-UNBOUNDED-CARDINALITY"],
    ),
    (
        DiagCode::ESecSecretLeakage,
        &[
            "E-SEC-FIREWALL-AUDIT-MISSING",
            "E-SEC-SECRET-IN-INTERP",
            "E-SEC-SECRET-LEAKAGE",
        ],
    ),
    (
        DiagCode::ESecTaintUnvalidatedIngress,
        &["E-SEC-TAINT-UNVALIDATED-INGRESS"],
    ),
    // 03_memory
    (DiagCode::EMemStackBound, &["E-MEM-STACK-OVERFLOW"]),
    (DiagCode::WOwnLayoutWidened, &["W-OWN-LAYOUT-WIDENED"]),
    // 06_tcb (verification)
    (
        DiagCode::EDecideFuelExhausted,
        &["E-SEC-ZONE-C-FUEL-EXHAUSTED"],
    ),
    (
        DiagCode::EVerCounterexample,
        &["E-VER-COUNTEREXAMPLE-FOUND"],
    ),
    (
        DiagCode::EVerIndexUnproved,
        &[
            "E-VER-INDEX-UNPROVED",
            "E-VER-INVARIANT-BROKEN-AT-CALL",
            "E-VER-NONLINEAR-UNPROVED",
        ],
    ),
    (
        DiagCode::EVerLoopBound,
        &[
            "E-VER-LOOP-BOUND-EXCEEDED",
            "E-VER-LOOP-NON-TERMINATING",
            "E-VER-MEASURE-NOT-DECREASING",
            "E-VER-UNBOUNDED-FOR",
        ],
    ),
    (DiagCode::EVerTimeout, &["E-VER-PROOF-TIMEOUT"]),
    (
        DiagCode::EVerLaunder,
        &["E-VER-PROOF-LAUNDERING", "E-VER-WALL2-REJECTED"],
    ),
    // 08_pkg / 02_modules
    (DiagCode::EModPkgCycle, &["E-PKG-CYCLIC-DEPENDENCY"]),
    (DiagCode::EPkgDiamondConflict, &["E-PKG-DIAMOND-CONFLICT"]),
    // Warnings
    (DiagCode::WDeadCode, &["W-DEAD-CODE"]),
    (DiagCode::WLiftFloatToDecimal, &["W-LIFT-FLOAT-TO-DECIMAL"]),
    (
        DiagCode::WMonoQuota,
        &["W-MONO-QUOTA-FN", "W-MONO-QUOTA-TOTAL"],
    ),
];

/// Lossless result of mapping a legacy or canonical diagnostic code string.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
pub struct CrosswalkMapping {
    /// Target canonical Gift Core v1.0 [`DiagCode`].
    pub canonical: DiagCode,
    /// Original normalized code string preserved for SARIF `properties.legacySubcode`.
    pub legacy_subcode: &'static str,
    /// `true` when `legacy_subcode` is an exact canonical match (1:1).
    pub exact: bool,
}

fn lookup_mapped_legacy_entry(code: &str) -> Option<(DiagCode, &'static str)> {
    LEGACY_GROUPS.iter().find_map(|&(target, codes)| {
        codes
            .iter()
            .find(|&&entry| entry == code)
            .map(|&entry| (target, entry))
    })
}

/// Lossless legacy diagnostic crosswalk returning both the canonical [`DiagCode`] and
/// the preserved legacy subcode for SARIF / `--llm-compact` reporting.
#[must_use]
pub fn legacy_crosswalk_detailed(legacy_code: &str) -> Option<CrosswalkMapping> {
    if let Some(canonical) = DiagCode::from_code_str(legacy_code) {
        return Some(CrosswalkMapping {
            canonical,
            legacy_subcode: canonical.code_str(),
            exact: true,
        });
    }
    if let Some((canonical, sub)) = lookup_mapped_legacy_entry(legacy_code) {
        return Some(CrosswalkMapping {
            canonical,
            legacy_subcode: sub,
            exact: canonical.code_str() == sub,
        });
    }
    let normalized = normalize_code_prefix(legacy_code);
    if let Some(canonical) = DiagCode::from_code_str(&normalized) {
        return Some(CrosswalkMapping {
            canonical,
            legacy_subcode: canonical.code_str(),
            exact: true,
        });
    }
    lookup_mapped_legacy_entry(&normalized).map(|(canonical, sub)| CrosswalkMapping {
        canonical,
        legacy_subcode: sub,
        exact: canonical.code_str() == sub,
    })
}

/// Maps a legacy (231-code) or prefix-normalized diagnostic code to its canonical
/// Gift Core v1.0 [`DiagCode`] per `repo_diagnostics_crosswalk.json`.
///
/// - Canonical v1 codes resolve directly (`1:1`).
/// - All `MAPPED_TO_V1` legacy codes resolve to their orthogonal v1 [`DiagCode`].
/// - Retired legacy codes (`RETIRED_LEGACY`) and unknown codes return `None`.
#[must_use]
pub fn legacy_crosswalk(legacy_code: &str) -> Option<DiagCode> {
    legacy_crosswalk_detailed(legacy_code).map(|m| m.canonical)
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
#[path = "diag_tests.rs"]
mod tests;
