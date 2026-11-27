// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-072, ADR-073)

//! Gift v1.0 65-Code Diagnostic Constitution.
//!
//! Standalone, pure `std` Rust 2024 module defining all 65 canonical Gift v1.0
//! diagnostic codes across the 8 standard prefixes (`E-SYN`, `E-TYP`, `E-EFF`,
//! `E-OWN`, `E-VER`, `E-COL`, `E-LIT`, `E-PKG`), enforcing the zero-jargon
//! explanation policy, and rendering deterministic human-readable and
//! SARIF 2.1.0 JSON diagnostics.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Expected exact size of the frozen Gift v1.0 diagnostic catalog.
pub const CATALOG_SIZE: usize = 65;

/// Academic jargon terms banned from all user-facing `plain_explanation` text.
pub const BANNED_JARGON_TERMS: &[&str] = &[
    "monad",
    "endofunctor",
    "bi-abduction",
    "homomorphism",
    "existential",
];

/// The 8 canonical Gift v1.0 diagnostic categories and prefixes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DiagnosticCategory {
    /// Syntax and lexical errors (`E-SYN`).
    Syn,
    /// Type checking and pattern-matching errors (`E-TYP`).
    Typ,
    /// Effect system and handler errors (`E-EFF`).
    Eff,
    /// Ownership, borrowing, lease, and stack-bound errors (`E-OWN`).
    Own,
    /// Formal verification, invariant, and information-flow errors (`E-VER`).
    Ver,
    /// Collection determinism and bounds errors (`E-COL`).
    Col,
    /// Numeric, decimal, duration, and physical unit literal errors (`E-LIT`).
    Lit,
    /// Module resolution, package manifest, and lockfile errors (`E-PKG`).
    Pkg,
}

impl DiagnosticCategory {
    /// All 8 canonical categories in deterministic declaration order.
    pub const ALL: [DiagnosticCategory; 8] = [
        Self::Syn,
        Self::Typ,
        Self::Eff,
        Self::Own,
        Self::Ver,
        Self::Col,
        Self::Lit,
        Self::Pkg,
    ];

    /// Canonical prefix string for this category.
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Syn => "E-SYN",
            Self::Typ => "E-TYP",
            Self::Eff => "E-EFF",
            Self::Own => "E-OWN",
            Self::Ver => "E-VER",
            Self::Col => "E-COL",
            Self::Lit => "E-LIT",
            Self::Pkg => "E-PKG",
        }
    }

    /// Plain-English display name for this category.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Syn => "Syntax",
            Self::Typ => "Types",
            Self::Eff => "Effects",
            Self::Own => "Ownership",
            Self::Ver => "Verification",
            Self::Col => "Collections",
            Self::Lit => "Literals",
            Self::Pkg => "Packages",
        }
    }
}

impl fmt::Display for DiagnosticCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.prefix())
    }
}

/// Static specification for a canonical Gift v1.0 diagnostic code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct DiagnosticSpec {
    pub code: &'static str,
    pub category: DiagnosticCategory,
    pub title: &'static str,
    pub plain_explanation: &'static str,
    pub fix_hint: &'static str,
}

/// Full 65-code Gift v1.0 Diagnostic Constitution across all 8 canonical prefixes.
pub const DIAGNOSTIC_CATALOG: &[DiagnosticSpec] = &[
    // =========================================================================
    // E-SYN: Syntax & Lexing (10 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-SYN-NO-AT-ATTR",
        category: DiagnosticCategory::Syn,
        title: "Forbidden `@` Attribute Syntax",
        plain_explanation: "Gift v1.0 forbids `@` attribute annotations so all compiler behavior stays visible in plain keywords and explicit declarations.",
        fix_hint: "Remove the `@` attribute and express the intent using standard Gift v1.0 keywords or declarations.",
    },
    DiagnosticSpec {
        code: "E-SYN-UNEXPECTED-TOKEN",
        category: DiagnosticCategory::Syn,
        title: "Unexpected Token",
        plain_explanation: "The parser encountered a token that cannot appear at this position in a Gift v1.0 grammar rule.",
        fix_hint: "Check for a missing delimiter, misplaced keyword, or stray punctuation near the highlighted token.",
    },
    DiagnosticSpec {
        code: "E-SYN-UNTERMINATED-STRING",
        category: DiagnosticCategory::Syn,
        title: "Unterminated String Literal",
        plain_explanation: "A double-quoted string literal reached the end of the source file without a closing quote.",
        fix_hint: "Add a matching closing `\"` quote or escape any inner quote as `\\\"`.",
    },
    DiagnosticSpec {
        code: "E-SYN-UNTERMINATED-COMMENT",
        category: DiagnosticCategory::Syn,
        title: "Unterminated Block Comment",
        plain_explanation: "A `/* ... */` block comment was opened without a matching closing `*/` before the end of the file.",
        fix_hint: "Close every opened `/*` block comment with a matching `*/`.",
    },
    DiagnosticSpec {
        code: "E-SYN-INVALID-ESCAPE",
        category: DiagnosticCategory::Syn,
        title: "Invalid String Escape Sequence",
        plain_explanation: "The backslash sequence inside this string literal is not one of the supported Gift v1.0 escape codes.",
        fix_hint: "Use a valid escape such as `\\n`, `\\r`, `\\t`, `\\0`, `\\\"`, or `\\\\`.",
    },
    DiagnosticSpec {
        code: "E-SYN-UNEXPECTED-CHAR",
        category: DiagnosticCategory::Syn,
        title: "Unexpected Source Character",
        plain_explanation: "The lexer encountered a character outside comments and strings that is not part of the Gift v1.0 token set.",
        fix_hint: "Remove the unrecognized character or move it inside a string literal or comment.",
    },
    DiagnosticSpec {
        code: "E-SYN-EXPECTED-EXPR",
        category: DiagnosticCategory::Syn,
        title: "Expected Expression",
        plain_explanation: "A value-producing expression is required here, but the parser found a statement boundary or invalid token.",
        fix_hint: "Supply a valid expression such as a literal, variable name, function call, or block.",
    },
    DiagnosticSpec {
        code: "E-SYN-EXPECTED-TYPE",
        category: DiagnosticCategory::Syn,
        title: "Expected Type Annotation",
        plain_explanation: "A concrete type name or generic type expression is required after `:` or `->` in this declaration.",
        fix_hint: "Write an explicit type such as `Int`, `Bool`, `Decimal<2>`, or a declared record or enum name.",
    },
    DiagnosticSpec {
        code: "E-SYN-EXPECTED-SEMI",
        category: DiagnosticCategory::Syn,
        title: "Missing Semicolon",
        plain_explanation: "Statements and top-level declarations in Gift v1.0 must end with a semicolon to keep statement boundaries unambiguous.",
        fix_hint: "Insert a `;` at the end of the statement or declaration.",
    },
    DiagnosticSpec {
        code: "E-SYN-RESERVED-KEYWORD",
        category: DiagnosticCategory::Syn,
        title: "Reserved Keyword Used as Identifier",
        plain_explanation: "One of the 30 frozen Gift v1.0 keywords was used where a user-defined variable, field, or function name is expected.",
        fix_hint: "Choose a descriptive identifier that is not one of the 30 reserved Gift v1.0 keywords.",
    },
    // =========================================================================
    // E-TYP: Type System & Pattern Matching (10 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-TYP-MISMATCH",
        category: DiagnosticCategory::Typ,
        title: "Type Mismatch",
        plain_explanation: "The type produced by this expression does not match the type expected by its surrounding binding, parameter, or return signature.",
        fix_hint: "Convert the value explicitly to the expected type or update the type annotation to match.",
    },
    DiagnosticSpec {
        code: "E-TYP-UNKNOWN-TYPE",
        category: DiagnosticCategory::Typ,
        title: "Unknown Type Name",
        plain_explanation: "The referenced type name is not a built-in Gift v1.0 type and was not declared or imported in this module.",
        fix_hint: "Declare the type with `type Name = ...;` or import it with a `use` statement.",
    },
    DiagnosticSpec {
        code: "E-TYP-UNKNOWN-IDENT",
        category: DiagnosticCategory::Typ,
        title: "Undefined Identifier",
        plain_explanation: "No local binding, parameter, or imported function with this name is in scope at this point.",
        fix_hint: "Check the spelling or introduce the binding with `let` or `var` before using it.",
    },
    DiagnosticSpec {
        code: "E-TYP-ARITY-MISMATCH",
        category: DiagnosticCategory::Typ,
        title: "Function Argument Count Mismatch",
        plain_explanation: "The number of arguments supplied at this call site differs from the number of parameters in the function signature.",
        fix_hint: "Pass the exact number of arguments declared by the target function.",
    },
    DiagnosticSpec {
        code: "E-TYP-MISSING-FIELD",
        category: DiagnosticCategory::Typ,
        title: "Missing Record Field",
        plain_explanation: "This record literal omits one or more fields required by the record type definition.",
        fix_hint: "Provide explicit values for every field declared on the record type.",
    },
    DiagnosticSpec {
        code: "E-TYP-UNKNOWN-FIELD",
        category: DiagnosticCategory::Typ,
        title: "Unknown Record Field",
        plain_explanation: "The accessed or initialized field name does not exist on this record type.",
        fix_hint: "Fix the field name to match one of the fields defined on the record type.",
    },
    DiagnosticSpec {
        code: "E-TYP-NON-EXHAUSTIVE-MATCH",
        category: DiagnosticCategory::Typ,
        title: "Non-Exhaustive Match Expression",
        plain_explanation: "This `match` expression does not cover every possible variant or value of the matched type.",
        fix_hint: "Add arms for the uncovered variants or include a final wildcard `_` arm.",
    },
    DiagnosticSpec {
        code: "E-TYP-UNREACHABLE-ARM",
        category: DiagnosticCategory::Typ,
        title: "Unreachable Match Arm",
        plain_explanation: "Earlier arms in this `match` expression already cover every value that this arm could match.",
        fix_hint: "Remove the redundant arm or move more specific patterns ahead of broader ones.",
    },
    DiagnosticSpec {
        code: "E-TYP-POLY-RECURSION",
        category: DiagnosticCategory::Typ,
        title: "Unbounded Polymorphic Recursion",
        plain_explanation: "A generic function calls itself with a growing type argument, which would prevent finite monomorphization at compile time.",
        fix_hint: "Keep recursive calls at the same type parameter or replace the recursion with an iterative loop.",
    },
    DiagnosticSpec {
        code: "E-TYP-NO-FLOAT",
        category: DiagnosticCategory::Typ,
        title: "Floating-Point Type Forbidden",
        plain_explanation: "Gift v1.0 forbids binary floating-point types (`f32`/`f64`) because rounding drift breaks deterministic ledger and state-machine execution.",
        fix_hint: "Use exact `Int` (`i128`) or fixed-scale `Decimal<S>` instead of floating-point numbers.",
    },
    // =========================================================================
    // E-EFF: Effect System & Handlers (9 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-EFF-PURE-IO",
        category: DiagnosticCategory::Eff,
        title: "I/O Effect in Pure Function",
        plain_explanation: "A function with no declared I/O effect attempted to perform input, output, network, or clock operations.",
        fix_hint: "Declare the required effect in the function's `with ...` clause or keep the function pure and pass data as arguments.",
    },
    DiagnosticSpec {
        code: "E-EFF-UNHANDLED",
        category: DiagnosticCategory::Eff,
        title: "Unhandled Effect Operation",
        plain_explanation: "This call performs an effect that is neither handled by an enclosing `handle` block nor listed in the caller's `with` clause.",
        fix_hint: "Wrap the call in a `handle` block for that effect or propagate it in the function's `with` clause.",
    },
    DiagnosticSpec {
        code: "E-EFF-CONTAINMENT",
        category: DiagnosticCategory::Eff,
        title: "Effect Containment Violation",
        plain_explanation: "An inner operation requires a broader effect set than the enclosing function or verified design zone permits.",
        fix_hint: "Move the effectful step outside the restricted zone or narrow the called operation to an allowed effect.",
    },
    DiagnosticSpec {
        code: "E-EFF-UNKNOWN-EFFECT",
        category: DiagnosticCategory::Eff,
        title: "Unknown Effect Declaration",
        plain_explanation: "The effect named in a `with` clause or `handle` block is not declared or imported in this module.",
        fix_hint: "Declare the effect with `effect Name { ... }` or import it from the defining module.",
    },
    DiagnosticSpec {
        code: "E-EFF-UNKNOWN-OP",
        category: DiagnosticCategory::Eff,
        title: "Unknown Effect Operation",
        plain_explanation: "The invoked operation name does not belong to the referenced effect interface.",
        fix_hint: "Check the effect declaration and call one of its defined operations.",
    },
    DiagnosticSpec {
        code: "E-EFF-DUPLICATE-HANDLER",
        category: DiagnosticCategory::Eff,
        title: "Duplicate Effect Handler",
        plain_explanation: "The same effect operation is handled more than once inside a single `handle` block.",
        fix_hint: "Remove the duplicate handler arm so each operation has exactly one implementation.",
    },
    DiagnosticSpec {
        code: "E-EFF-COHERENCE-ORPHAN",
        category: DiagnosticCategory::Eff,
        title: "Orphan Effect Implementation",
        plain_explanation: "A package cannot implement a foreign effect for a foreign type because another package could define a conflicting implementation.",
        fix_hint: "Define the implementation in the package that owns either the effect or the target type, or wrap the type locally.",
    },
    DiagnosticSpec {
        code: "E-EFF-COHERENCE-OVERLAP",
        category: DiagnosticCategory::Eff,
        title: "Overlapping Effect Implementations",
        plain_explanation: "Two effect implementations match the same concrete type, leaving dispatch ambiguous.",
        fix_hint: "Make the implementations cover disjoint types or remove the overlapping definition.",
    },
    DiagnosticSpec {
        code: "E-EFF-RESUME-TWICE",
        category: DiagnosticCategory::Eff,
        title: "Linear Continuation Resumed More Than Once",
        plain_explanation: "Gift v1.0 effect handlers are single-shot, so a handler continuation cannot be resumed twice.",
        fix_hint: "Resume the continuation at most once per handler invocation.",
    },
    // =========================================================================
    // E-OWN: Ownership, Borrowing & Stack Bounds (8 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-OWN-USE-AFTER-MOVE",
        category: DiagnosticCategory::Own,
        title: "Use of Moved Value",
        plain_explanation: "This variable's value was already transferred to another binding or call, so reading it again is invalid.",
        fix_hint: "Borrow the value instead of moving it, or make an explicit copy before the first move.",
    },
    DiagnosticSpec {
        code: "E-OWN-MUT-ALIAS",
        category: DiagnosticCategory::Own,
        title: "Conflicting Mutable Borrow",
        plain_explanation: "A value cannot be mutably borrowed while another active mutable or shared borrow of the same value exists.",
        fix_hint: "Finish using the first borrow before starting the second borrow, or split disjoint fields.",
    },
    DiagnosticSpec {
        code: "E-OWN-IMMUT-ASSIGN",
        category: DiagnosticCategory::Own,
        title: "Assignment to Immutable Binding",
        plain_explanation: "Bindings created with `let` are read-only and cannot be reassigned.",
        fix_hint: "Declare the binding with `var` if mutation is intended, or introduce a new `let` binding.",
    },
    DiagnosticSpec {
        code: "E-OWN-DANGLING-BORROW",
        category: DiagnosticCategory::Own,
        title: "Borrow Outlives Owner",
        plain_explanation: "A reference to a local value would remain alive after the scope that owns that value ends.",
        fix_hint: "Return an owned value instead of a borrow, or keep the owner alive in an outer scope.",
    },
    DiagnosticSpec {
        code: "E-OWN-MOVE-WHILE-BORROWED",
        category: DiagnosticCategory::Own,
        title: "Cannot Move Borrowed Value",
        plain_explanation: "Moving a value while an active reference still points to it would invalidate that reference.",
        fix_hint: "End the borrow before moving the value, or pass a borrow to the consumer instead.",
    },
    DiagnosticSpec {
        code: "E-OWN-PARTIAL-MOVE",
        category: DiagnosticCategory::Own,
        title: "Use of Partially Moved Record",
        plain_explanation: "One or more fields of this record were moved out, so the whole record can no longer be used as a unit.",
        fix_hint: "Borrow the needed fields instead of moving them, or reconstruct the record with fresh field values.",
    },
    DiagnosticSpec {
        code: "E-OWN-LEASE-EXPIRED",
        category: DiagnosticCategory::Own,
        title: "One-Shot Lease Already Consumed",
        plain_explanation: "A single-use resource lease was already settled or released and cannot be accessed again.",
        fix_hint: "Acquire a fresh lease for the next operation instead of reusing a settled lease.",
    },
    DiagnosticSpec {
        code: "E-OWN-STACK-OVERFLOW-BOUND",
        category: DiagnosticCategory::Own,
        title: "Static Stack Frame Bound Exceeded",
        plain_explanation: "The statically computed call-chain stack usage exceeds the safe stack budget for this target profile.",
        fix_hint: "Reduce large local allocations, break unbounded recursion, or store large buffers in a bounded collection.",
    },
    // =========================================================================
    // E-VER: Verification, Specs & Information Flow (8 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-VER-CONSERVATION-FAIL",
        category: DiagnosticCategory::Ver,
        title: "Conservation Invariant Failed",
        plain_explanation: "The state transition does not preserve the total quantity declared in the `conserves` specification.",
        fix_hint: "Ensure every debit from one balance is matched by an equal credit so the conserved sum remains unchanged.",
    },
    DiagnosticSpec {
        code: "E-VER-MUST-VIOLATION",
        category: DiagnosticCategory::Ver,
        title: "Required Invariant Failed",
        plain_explanation: "The verifier found an execution path where a `must` invariant or postcondition can evaluate to false.",
        fix_hint: "Strengthen the `when` guard or adjust the state update so the `must` condition holds on every reachable path.",
    },
    DiagnosticSpec {
        code: "E-VER-FORBID-VIOLATION",
        category: DiagnosticCategory::Ver,
        title: "Forbidden State Reachable",
        plain_explanation: "The verifier found a sequence of transitions that reaches a state explicitly disallowed by a `forbid` rule.",
        fix_hint: "Add or tighten transition guards to block the path leading into the forbidden state.",
    },
    DiagnosticSpec {
        code: "E-VER-PROOF-REJECTED",
        category: DiagnosticCategory::Ver,
        title: "Proof Certificate Rejected by Kernel Checker",
        plain_explanation: "The independent kernel checker rejected the generated proof certificate because a step did not justify its conclusion.",
        fix_hint: "Simplify the invariant expression or break complex arithmetic proofs into smaller intermediate assertions.",
    },
    DiagnosticSpec {
        code: "E-VER-CHECKED-OVERFLOW",
        category: DiagnosticCategory::Ver,
        title: "Unchecked Arithmetic Overflow Possible",
        plain_explanation: "The verifier could not prove that this integer operation stays within `i128` bounds for all valid inputs.",
        fix_hint: "Use checked operators (`+?`, `-?`, `*?`) or add explicit input bounds in a `when` guard.",
    },
    DiagnosticSpec {
        code: "E-VER-IFC-SECRET-LEAK",
        category: DiagnosticCategory::Ver,
        title: "Secret Information Flow Leak",
        plain_explanation: "A secret-labeled value flows directly or through control branching into a public output or log sink.",
        fix_hint: "Keep secret data isolated from public outputs or pass it through an explicit, audited declassification boundary.",
    },
    DiagnosticSpec {
        code: "E-VER-DESIGN-UNREACHABLE",
        category: DiagnosticCategory::Ver,
        title: "Unreachable Design State Transition",
        plain_explanation: "The `when` guard on this `on` transition can never be satisfied from any reachable state of the design.",
        fix_hint: "Relax the contradicting guard condition or verify the initial state values of the design.",
    },
    DiagnosticSpec {
        code: "E-VER-TERMINATION-UNPROVEN",
        category: DiagnosticCategory::Ver,
        title: "Loop Termination Bound Unproven",
        plain_explanation: "The verifier could not confirm that this loop terminates within a finite number of iterations.",
        fix_hint: "Use a bounded `for` range or ensure the loop variable strictly progresses toward the exit condition.",
    },
    // =========================================================================
    // E-COL: Collections & Determinism (6 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-COL-NONDETERMINISTIC",
        category: DiagnosticCategory::Col,
        title: "Nondeterministic Hash Collection Forbidden",
        plain_explanation: "Hash-based maps and sets iterate in unpredictable order, which breaks deterministic replay and verification in Gift v1.0.",
        fix_hint: "Replace `HashMap` or `HashSet` with ordered `BTreeMap` or `BTreeSet`.",
    },
    DiagnosticSpec {
        code: "E-COL-KEY-NOT-ORD",
        category: DiagnosticCategory::Col,
        title: "Collection Key Must Be Ordered",
        plain_explanation: "Ordered maps and sets require keys with a total comparison order so lookups and iteration remain deterministic.",
        fix_hint: "Use a key type that supports total ordering such as `Int`, `String`, or an ordered record.",
    },
    DiagnosticSpec {
        code: "E-COL-BOUND-EXCEEDED",
        category: DiagnosticCategory::Col,
        title: "Bounded Collection Capacity Exceeded",
        plain_explanation: "An insertion into a fixed-capacity collection can exceed its compile-time maximum length.",
        fix_hint: "Check the current length before inserting, handle the full-capacity error case, or raise the capacity bound.",
    },
    DiagnosticSpec {
        code: "E-COL-INDEX-UNCHECKED",
        category: DiagnosticCategory::Col,
        title: "Unchecked Collection Index Access",
        plain_explanation: "Indexing into a list without proving the index is in range can fail at runtime.",
        fix_hint: "Use checked `.get(index)` returning `Option<T>` or guard the access with `index < list.len()`.",
    },
    DiagnosticSpec {
        code: "E-COL-MUTATE-WHILE-ITER",
        category: DiagnosticCategory::Col,
        title: "Collection Mutated During Iteration",
        plain_explanation: "Modifying a collection while iterating over it invalidates iteration order and element references.",
        fix_hint: "Collect pending updates into a separate list and apply them after the loop finishes.",
    },
    DiagnosticSpec {
        code: "E-COL-EMPTY-REDUCE",
        category: DiagnosticCategory::Col,
        title: "Reduction Over Potentially Empty Collection",
        plain_explanation: "Reducing a collection without an initial seed value fails if the collection is empty.",
        fix_hint: "Supply an explicit initial accumulator value with `fold` or handle the empty `Option` result.",
    },
    // =========================================================================
    // E-LIT: Literals, Decimals & SI Units (7 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-LIT-DURATION-NO-DAYS",
        category: DiagnosticCategory::Lit,
        title: "Ambiguous Day Suffix (`d`) Forbidden in Duration Literal",
        plain_explanation: "The `d` suffix is reserved for fixed-scale decimals and calendar days vary in length across daylight-saving shifts.",
        fix_hint: "Write exact elapsed hours such as `24h` instead of `1d` for durations.",
    },
    DiagnosticSpec {
        code: "E-LIT-DURATION-INVALID",
        category: DiagnosticCategory::Lit,
        title: "Invalid Duration Literal Suffix",
        plain_explanation: "This duration literal uses an unrecognized or malformed time unit suffix.",
        fix_hint: "Use one of the supported SI duration suffixes: `ms`, `s`, `m`, or `h`.",
    },
    DiagnosticSpec {
        code: "E-LIT-DECIMAL-INVALID",
        category: DiagnosticCategory::Lit,
        title: "Invalid Fixed-Scale Decimal Literal",
        plain_explanation: "A decimal literal must contain integer digits, a decimal point, fractional digits, and a trailing `d` suffix.",
        fix_hint: "Format the literal like `10.50d` with digits on both sides of the dot and a trailing `d`.",
    },
    DiagnosticSpec {
        code: "E-LIT-DECIMAL-SCALE-MISMATCH",
        category: DiagnosticCategory::Lit,
        title: "Decimal Scale Mismatch",
        plain_explanation: "Combining two fixed-scale decimals with different fractional digit counts risks silent precision loss.",
        fix_hint: "Rescale one operand explicitly to a shared decimal scale before adding, subtracting, or comparing.",
    },
    DiagnosticSpec {
        code: "E-LIT-INT-OVERFLOW",
        category: DiagnosticCategory::Lit,
        title: "Integer Literal Out of `i128` Range",
        plain_explanation: "This numeric literal is larger than the maximum value that fits in a signed 128-bit integer.",
        fix_hint: "Reduce the literal so it fits within the signed `i128` range.",
    },
    DiagnosticSpec {
        code: "E-LIT-UNIT-MISMATCH",
        category: DiagnosticCategory::Lit,
        title: "Incompatible Physical Unit Operation",
        plain_explanation: "Values carrying different physical units or currencies cannot be added, subtracted, or directly compared.",
        fix_hint: "Convert both values to the same unit before combining them.",
    },
    DiagnosticSpec {
        code: "E-LIT-ZERO-DIVISOR",
        category: DiagnosticCategory::Lit,
        title: "Literal Division by Zero",
        plain_explanation: "This division or remainder expression has a constant divisor of zero, which is undefined.",
        fix_hint: "Use a non-zero divisor or guard runtime divisors against zero before dividing.",
    },
    // =========================================================================
    // E-PKG: Packages, Modules & Lockfile Integrity (7 codes)
    // =========================================================================
    DiagnosticSpec {
        code: "E-PKG-CYCLE",
        category: DiagnosticCategory::Pkg,
        title: "Circular Module or Package Dependency",
        plain_explanation: "Two or more modules or packages depend on each other in a cycle, preventing deterministic compilation order.",
        fix_hint: "Extract the shared types into a lower-level module so the dependency graph stays acyclic.",
    },
    DiagnosticSpec {
        code: "E-PKG-LOCK-DRIFT",
        category: DiagnosticCategory::Pkg,
        title: "Lockfile Hash Drift Detected",
        plain_explanation: "The SHA-256 digest of a resolved dependency does not match the pinned checksum recorded in `gift.lock`.",
        fix_hint: "Verify the dependency source and regenerate `gift.lock` deliberately if the update is authorized.",
    },
    DiagnosticSpec {
        code: "E-PKG-UNKNOWN-MODULE",
        category: DiagnosticCategory::Pkg,
        title: "Module Not Found",
        plain_explanation: "The module path referenced in a `use` declaration does not match any file in the workspace or offline sysroot.",
        fix_hint: "Check the module path spelling and verify the target file exists under the package source tree.",
    },
    DiagnosticSpec {
        code: "E-PKG-PRIVATE-ITEM",
        category: DiagnosticCategory::Pkg,
        title: "Access to Private Module Item",
        plain_explanation: "This item is private to its defining module and cannot be referenced from outside that module.",
        fix_hint: "Mark the item `pub` in its defining module if it is meant to be part of the public interface.",
    },
    DiagnosticSpec {
        code: "E-PKG-DUPLICATE-IMPORT",
        category: DiagnosticCategory::Pkg,
        title: "Duplicate or Conflicting Import Binding",
        plain_explanation: "Two `use` statements introduce the same local symbol name in this module.",
        fix_hint: "Remove the redundant import or qualify one of the references with its module path.",
    },
    DiagnosticSpec {
        code: "E-PKG-MANIFEST-INVALID",
        category: DiagnosticCategory::Pkg,
        title: "Invalid Package Manifest (`gift.toml`)",
        plain_explanation: "The package manifest is missing required fields or contains malformed version or dependency entries.",
        fix_hint: "Check `gift.toml` for valid package name, semver version, and well-formed dependency tables.",
    },
    DiagnosticSpec {
        code: "E-PKG-UNPINNED-DEP",
        category: DiagnosticCategory::Pkg,
        title: "Unpinned External Dependency",
        plain_explanation: "Gift v1.0 builds require every external dependency to have an exact version and SHA-256 pin in `gift.lock`.",
        fix_hint: "Pin the dependency to an exact version and record its SHA-256 digest in `gift.lock`.",
    },
];

/// Look up a canonical Gift v1.0 diagnostic specification by its code.
pub fn lookup_code(code: &str) -> Option<&'static DiagnosticSpec> {
    DIAGNOSTIC_CATALOG.iter().find(|spec| spec.code == code)
}

/// Check whether a text string contains any banned academic jargon term
/// (case-insensitive). Returns the first matched banned term if found.
pub fn contains_banned_jargon(text: &str) -> Option<&'static str> {
    let lower = text.to_ascii_lowercase();
    BANNED_JARGON_TERMS
        .iter()
        .copied()
        .find(|term| lower.contains(term))
}

/// Verify that no `plain_explanation` in [`DIAGNOSTIC_CATALOG`] contains any
/// banned academic jargon (`monad`, `endofunctor`, `bi-abduction`,
/// `homomorphism`, `existential`).
///
/// Returns `Ok(count)` with the total number of validated catalog entries on
/// success, or `Err(message)` identifying the offending code and term.
pub fn validate_zero_jargon_catalog() -> Result<usize, String> {
    for spec in DIAGNOSTIC_CATALOG {
        if let Some(term) = contains_banned_jargon(spec.plain_explanation) {
            return Err(format!(
                "diagnostic `{}` contains banned jargon `{}` in plain_explanation",
                spec.code, term
            ));
        }
    }
    Ok(DIAGNOSTIC_CATALOG.len())
}

/// Verify structural integrity of [`DIAGNOSTIC_CATALOG`]:
/// - exact count equals [`CATALOG_SIZE`] (65)
/// - all codes are unique
/// - every code starts with its category's canonical prefix plus `-`
/// - all 8 categories are represented
/// - zero-jargon policy passes
pub fn validate_catalog_integrity() -> Result<usize, String> {
    let mut seen_codes = BTreeSet::new();
    let mut seen_categories = BTreeSet::new();

    for spec in DIAGNOSTIC_CATALOG {
        if !seen_codes.insert(spec.code) {
            return Err(format!("duplicate diagnostic code `{}`", spec.code));
        }
        let expected_prefix = format!("{}-", spec.category.prefix());
        if !spec.code.starts_with(&expected_prefix) {
            return Err(format!(
                "diagnostic `{}` does not start with expected prefix `{}`",
                spec.code, expected_prefix
            ));
        }
        seen_categories.insert(spec.category);
    }

    if seen_codes.len() != CATALOG_SIZE {
        return Err(format!(
            "expected {} unique diagnostic codes, found {}",
            CATALOG_SIZE,
            seen_codes.len()
        ));
    }

    for category in DiagnosticCategory::ALL {
        if !seen_categories.contains(&category) {
            return Err(format!(
                "missing diagnostic category `{}`",
                category.prefix()
            ));
        }
    }

    validate_zero_jargon_catalog()
}

/// Deterministic count of catalog entries grouped by [`DiagnosticCategory`].
pub fn catalog_counts_by_category() -> BTreeMap<DiagnosticCategory, usize> {
    let mut counts = BTreeMap::new();
    for category in DiagnosticCategory::ALL {
        counts.insert(category, 0);
    }
    for spec in DIAGNOSTIC_CATALOG {
        *counts.entry(spec.category).or_insert(0) += 1;
    }
    counts
}

/// A rendered Gift v1.0 diagnostic carrying both human-readable and SARIF 2.1.0
/// JSON representations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedDiagnostic {
    pub file: String,
    pub line: usize,
    pub col: usize,
    pub code: String,
    pub detail: String,
    pub spec: Option<&'static DiagnosticSpec>,
    pub human: String,
    pub sarif_json: String,
}

impl RenderedDiagnostic {
    /// Construct a fully rendered diagnostic with both human and SARIF outputs.
    pub fn new(
        file: &str,
        src: &str,
        line: usize,
        col: usize,
        code: &str,
        detail: &str,
    ) -> Self {
        let safe_line = line.max(1);
        let safe_col = col.max(1);
        let spec = lookup_code(code);
        let human = Self::render_human(file, src, safe_line, safe_col, code, detail);
        let sarif_json = Self::render_sarif_json(file, src, safe_line, safe_col, code, detail);
        Self {
            file: file.to_string(),
            line: safe_line,
            col: safe_col,
            code: code.to_string(),
            detail: detail.to_string(),
            spec,
            human,
            sarif_json,
        }
    }

    /// Render a deterministic human-readable diagnostic containing:
    /// - error header with code and title
    /// - source file, 1-based line, and 1-based column
    /// - offending source line with a caret (`^`) underline at `col`
    /// - plain-English explanation and actionable fix hint
    pub fn render_human(
        file: &str,
        src: &str,
        line: usize,
        col: usize,
        code: &str,
        detail: &str,
    ) -> String {
        let safe_line = line.max(1);
        let safe_col = col.max(1);
        let (title, explanation, fix_hint) = match lookup_code(code) {
            Some(spec) => (spec.title, spec.plain_explanation, spec.fix_hint),
            None => (
                "Unknown Diagnostic",
                "No catalog entry exists for this diagnostic code.",
                "Check the diagnostic code against the Gift v1.0 catalog.",
            ),
        };

        let source_line = extract_source_line(src, safe_line);
        let line_num_str = safe_line.to_string();
        let gutter_pad = " ".repeat(line_num_str.len());
        let caret_pad = " ".repeat(safe_col.saturating_sub(1));

        let mut out = String::new();
        out.push_str(&format!("error[{code}]: {title}\n"));
        out.push_str(&format!("{gutter_pad} --> {file}:{safe_line}:{safe_col}\n"));
        out.push_str(&format!("{gutter_pad} |\n"));
        out.push_str(&format!("{line_num_str} | {source_line}\n"));
        if detail.is_empty() {
            out.push_str(&format!("{gutter_pad} | {caret_pad}^\n"));
        } else {
            out.push_str(&format!("{gutter_pad} | {caret_pad}^ {detail}\n"));
        }
        out.push_str(&format!("{gutter_pad} |\n"));
        out.push_str(&format!("{gutter_pad} = why: {explanation}\n"));
        out.push_str(&format!("{gutter_pad} = fix: {fix_hint}\n"));
        out
    }

    /// Render a deterministic SARIF 2.1.0 JSON document for a single diagnostic.
    pub fn render_sarif_json(
        file: &str,
        src: &str,
        line: usize,
        col: usize,
        code: &str,
        detail: &str,
    ) -> String {
        let safe_line = line.max(1);
        let safe_col = col.max(1);
        let (title, explanation, fix_hint) = match lookup_code(code) {
            Some(spec) => (spec.title, spec.plain_explanation, spec.fix_hint),
            None => (
                "Unknown Diagnostic",
                "No catalog entry exists for this diagnostic code.",
                "Check the diagnostic code against the Gift v1.0 catalog.",
            ),
        };

        let source_line = extract_source_line(src, safe_line);
        let combined_message = if detail.is_empty() {
            explanation.to_string()
        } else {
            format!("{detail} — {explanation}")
        };

        let esc_code = escape_json_str(code);
        let esc_title = escape_json_str(title);
        let esc_explanation = escape_json_str(explanation);
        let esc_fix = escape_json_str(fix_hint);
        let esc_message = escape_json_str(&combined_message);
        let esc_file = escape_json_str(file);
        let esc_snippet = escape_json_str(source_line);

        format!(
            concat!(
                "{{\n",
                "  \"$schema\": \"https://json.schemastore.org/sarif-2.1.0.json\",\n",
                "  \"version\": \"2.1.0\",\n",
                "  \"runs\": [\n",
                "    {{\n",
                "      \"tool\": {{\n",
                "        \"driver\": {{\n",
                "          \"name\": \"giftc\",\n",
                "          \"version\": \"1.0.0\",\n",
                "          \"rules\": [\n",
                "            {{\n",
                "              \"id\": \"{esc_code}\",\n",
                "              \"name\": \"{esc_title}\",\n",
                "              \"shortDescription\": {{ \"text\": \"{esc_title}\" }},\n",
                "              \"fullDescription\": {{ \"text\": \"{esc_explanation}\" }},\n",
                "              \"help\": {{ \"text\": \"{esc_fix}\" }}\n",
                "            }}\n",
                "          ]\n",
                "        }}\n",
                "      }},\n",
                "      \"results\": [\n",
                "        {{\n",
                "          \"ruleId\": \"{esc_code}\",\n",
                "          \"level\": \"error\",\n",
                "          \"message\": {{ \"text\": \"{esc_message}\" }},\n",
                "          \"locations\": [\n",
                "            {{\n",
                "              \"physicalLocation\": {{\n",
                "                \"artifactLocation\": {{ \"uri\": \"{esc_file}\" }},\n",
                "                \"region\": {{\n",
                "                  \"startLine\": {safe_line},\n",
                "                  \"startColumn\": {safe_col},\n",
                "                  \"snippet\": {{ \"text\": \"{esc_snippet}\" }}\n",
                "                }}\n",
                "              }}\n",
                "            }}\n",
                "          ]\n",
                "        }}\n",
                "      ]\n",
                "    }}\n",
                "  ]\n",
                "}}\n"
            ),
            esc_code = esc_code,
            esc_title = esc_title,
            esc_explanation = esc_explanation,
            esc_fix = esc_fix,
            esc_message = esc_message,
            esc_file = esc_file,
            safe_line = safe_line,
            safe_col = safe_col,
            esc_snippet = esc_snippet,
        )
    }
}

fn extract_source_line(src: &str, one_based_line: usize) -> &str {
    src.lines()
        .nth(one_based_line.saturating_sub(1))
        .unwrap_or("")
}

fn escape_json_str(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// P-1 zero-overload surface and Zone C boundary diagnostic codes aligned with
/// `ADR-072` (P-1 16+4+2 surface, Class A lexical removals) and `ADR-073` (`EB-1`/`EB-2`).
pub const P1_AND_BOUNDARY_DIAG_CODES: [(&str, &str); 4] = [
    (
        "E-LEX-RETIRED-SEMICOLON",
        "Semicolons `;` are retired in the ADR-072 P-1 surface; terminate statements with newlines under deterministic FE-02 continuation rules.",
    ),
    (
        "E-LEX-RETIRED-AT-ATTR",
        "At-sign `@` attributes are retired in the ADR-072 P-1 surface; declare behavior explicitly with canonical Gift keywords.",
    ),
    (
        "E-LEX-RETIRED-KEYWORD",
        "Retired Class B mechanical keywords (such as `let`, `var`, `pub`, `use`, `entity`, `if`, `while`) are rejected under ADR-072/ADR-073 EB-1; use the 22-keyword P-1 surface.",
    ),
    (
        "E-ZONE-C-FFI-CONTAMINATION",
        "Zone C FFI or host-boundary values must stay isolated behind an explicit `port` and `Untrusted<T>` wrapper without leaking into Zone A/B pure code.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_exactly_65_unique_codes() {
        assert_eq!(DIAGNOSTIC_CATALOG.len(), 65);
        let mut unique = BTreeSet::new();
        for spec in DIAGNOSTIC_CATALOG {
            assert!(
                unique.insert(spec.code),
                "duplicate diagnostic code found: {}",
                spec.code
            );
            assert!(!spec.title.is_empty());
            assert!(!spec.plain_explanation.is_empty());
            assert!(!spec.fix_hint.is_empty());
        }
        assert_eq!(unique.len(), 65);
        assert_eq!(validate_catalog_integrity(), Ok(65));
    }

    #[test]
    fn catalog_covers_all_8_canonical_prefixes() {
        let counts = catalog_counts_by_category();
        assert_eq!(counts.len(), 8);
        let expected_prefixes = [
            (DiagnosticCategory::Syn, "E-SYN"),
            (DiagnosticCategory::Typ, "E-TYP"),
            (DiagnosticCategory::Eff, "E-EFF"),
            (DiagnosticCategory::Own, "E-OWN"),
            (DiagnosticCategory::Ver, "E-VER"),
            (DiagnosticCategory::Col, "E-COL"),
            (DiagnosticCategory::Lit, "E-LIT"),
            (DiagnosticCategory::Pkg, "E-PKG"),
        ];

        let mut total = 0usize;
        for (cat, prefix) in expected_prefixes {
            assert_eq!(cat.prefix(), prefix);
            let count = *counts.get(&cat).unwrap_or(&0);
            assert!(count > 0, "category {prefix} must have at least one code");
            total += count;
        }
        assert_eq!(total, 65);

        for spec in DIAGNOSTIC_CATALOG {
            let want_prefix = format!("{}-", spec.category.prefix());
            assert!(
                spec.code.starts_with(&want_prefix),
                "code {} does not match category prefix {}",
                spec.code,
                want_prefix
            );
        }
    }

    #[test]
    fn required_canonical_codes_are_present_and_lookupable() {
        let required = [
            ("E-SYN-NO-AT-ATTR", DiagnosticCategory::Syn),
            ("E-LIT-DURATION-NO-DAYS", DiagnosticCategory::Lit),
            ("E-COL-NONDETERMINISTIC", DiagnosticCategory::Col),
            ("E-PKG-CYCLE", DiagnosticCategory::Pkg),
            ("E-PKG-LOCK-DRIFT", DiagnosticCategory::Pkg),
            ("E-EFF-PURE-IO", DiagnosticCategory::Eff),
            ("E-OWN-USE-AFTER-MOVE", DiagnosticCategory::Own),
            ("E-VER-CONSERVATION-FAIL", DiagnosticCategory::Ver),
            ("E-TYP-MISMATCH", DiagnosticCategory::Typ),
        ];
        for (code, expected_cat) in required {
            let spec = lookup_code(code).unwrap_or_else(|| panic!("missing code {code}"));
            assert_eq!(spec.code, code);
            assert_eq!(spec.category, expected_cat);
        }
        assert!(lookup_code("E-SYN-DOES-NOT-EXIST").is_none());
    }

    #[test]
    fn zero_jargon_policy_validates_catalog_and_detects_banned_terms() {
        assert_eq!(validate_zero_jargon_catalog(), Ok(65));

        for spec in DIAGNOSTIC_CATALOG {
            assert!(contains_banned_jargon(spec.title).is_none());
            assert!(contains_banned_jargon(spec.plain_explanation).is_none());
            assert!(contains_banned_jargon(spec.fix_hint).is_none());
        }

        assert_eq!(
            contains_banned_jargon("This requires an IO Monad wrapper."),
            Some("monad")
        );
        assert_eq!(
            contains_banned_jargon("Endofunctor composition failed."),
            Some("endofunctor")
        );
        assert_eq!(
            contains_banned_jargon("Bi-abduction frame inference failed."),
            Some("bi-abduction")
        );
        assert_eq!(
            contains_banned_jargon("Expected a ring homomorphism."),
            Some("homomorphism")
        );
        assert_eq!(
            contains_banned_jargon("Unpacked existential witness escaped."),
            Some("existential")
        );
    }

    #[test]
    fn render_human_includes_source_caret_explanation_and_fix_hint() {
        let src = "module demo;\n@inline fn transfer(a: Int) -> Int { a }\n";
        let rendered = RenderedDiagnostic::render_human(
            "ledger.gift",
            src,
            2,
            1,
            "E-SYN-NO-AT-ATTR",
            "at-sign attributes are forbidden",
        );

        let spec = lookup_code("E-SYN-NO-AT-ATTR").expect("spec exists");
        assert!(rendered.contains("error[E-SYN-NO-AT-ATTR]: Forbidden `@` Attribute Syntax"));
        assert!(rendered.contains("--> ledger.gift:2:1"));
        assert!(rendered.contains("2 | @inline fn transfer(a: Int) -> Int { a }"));
        assert!(rendered.contains(" | ^ at-sign attributes are forbidden"));
        assert!(rendered.contains(spec.plain_explanation));
        assert!(rendered.contains(spec.fix_hint));

        // Verify column indentation of caret for col > 1
        let indented = RenderedDiagnostic::render_human(
            "timer.gift",
            "let timeout = 1d;",
            1,
            15,
            "E-LIT-DURATION-NO-DAYS",
            "day suffix `d` is forbidden",
        );
        let expected_caret = format!(" | {}^ day suffix `d` is forbidden", " ".repeat(14));
        assert!(indented.contains(&expected_caret));
    }

    #[test]
    fn render_sarif_json_emits_valid_sarif_2_1_0_payload() {
        let src = "let m = HashMap::new();\n";
        let diag = RenderedDiagnostic::new(
            "state.gift",
            src,
            1,
            9,
            "E-COL-NONDETERMINISTIC",
            "HashMap is forbidden in Gift v1.0",
        );

        assert_eq!(diag.code, "E-COL-NONDETERMINISTIC");
        assert!(diag.spec.is_some());

        let sarif = &diag.sarif_json;
        assert!(sarif.contains("\"version\": \"2.1.0\""));
        assert!(sarif.contains("\"name\": \"giftc\""));
        assert!(sarif.contains("\"id\": \"E-COL-NONDETERMINISTIC\""));
        assert!(sarif.contains("\"ruleId\": \"E-COL-NONDETERMINISTIC\""));
        assert!(sarif.contains("\"level\": \"error\""));
        assert!(sarif.contains("\"uri\": \"state.gift\""));
        assert!(sarif.contains("\"startLine\": 1"));
        assert!(sarif.contains("\"startColumn\": 9"));
        assert!(sarif.contains("HashMap is forbidden in Gift v1.0"));
        assert!(sarif.contains("Replace `HashMap` or `HashSet` with ordered `BTreeMap` or `BTreeSet`."));
    }

    #[test]
    fn render_sarif_json_escapes_special_characters() {
        let src = "let s = \"quote\\slash\";\n";
        let sarif = RenderedDiagnostic::render_sarif_json(
            "dir\\file.gift",
            src,
            1,
            9,
            "E-SYN-INVALID-ESCAPE",
            "bad escape \"\\q\"\nnext line",
        );
        assert!(sarif.contains("\"uri\": \"dir\\\\file.gift\""));
        assert!(sarif.contains("bad escape \\\"\\\\q\\\"\\nnext line"));
        assert!(sarif.contains("let s = \\\"quote\\\\slash\\\";"));
    }

    #[test]
    fn p1_and_boundary_diag_codes_cover_adr072_adr073_contracts() {
        assert_eq!(P1_AND_BOUNDARY_DIAG_CODES.len(), 4);
        let expected = [
            "E-LEX-RETIRED-SEMICOLON",
            "E-LEX-RETIRED-AT-ATTR",
            "E-LEX-RETIRED-KEYWORD",
            "E-ZONE-C-FFI-CONTAMINATION",
        ];
        let mut seen = BTreeSet::new();
        for (code, desc) in P1_AND_BOUNDARY_DIAG_CODES {
            assert!(seen.insert(code), "duplicate P-1/boundary code: {code}");
            assert!(!desc.is_empty(), "empty description for {code}");
            assert!(
                contains_banned_jargon(desc).is_none(),
                "banned jargon in {code}: {desc}"
            );
        }
        for code in expected {
            assert!(seen.contains(code), "missing P-1/boundary code: {code}");
        }
    }
}
