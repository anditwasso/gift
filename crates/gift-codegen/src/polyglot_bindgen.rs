//! Deterministic Polyglot SDK & Interface Bindgen for Gift `UpqModule` IR.
//!
//! Emits zero-drift bindings directly from [`gift_ir::module::UpqModule`] without external
//! dependencies across TypeScript (`.d.ts`), Python 3.11+ (`.py`), and WIT (`.wit`).
//!
//! # Security & Type Invariants
//! - **Fail-closed `Secret` redaction**: `Secret`-tainted types and `Secret`-typed struct/enum
//!   fields are NEVER emitted into public JSON/TypeScript/Python/WIT DTO serializers. Secret types
//!   lower to opaque redacted markers (`toJSON(): never`, `PermissionError`, `redacted-handle: u64`),
//!   and secret fields are omitted from public DTO projections.
//! - **Fixed-precision `Decimal`**: `Decimal` / `FixedDecimal` types lower to exact base-10
//!   representations (`value: string` + `scale`), never IEEE-754 binary floating-point.
//! - **Canonical `Outcome4`**: All fallible/unwinding functions wrap returns in the 4-state
//!   `GFABI1` `Outcome4` envelope (`ok` | `fail` | `cancel` | `halt`).

use core::fmt::Write as _;

use gift_ir::module::{
    BuiltinIntrinsic, ContractDef, IrFnSig, IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64,
    TY_UNIT, UpqModule,
};
use gift_ir::upq::{TypeId, UnwindTier, ZoneTag};

const PRIM_IDS: [TypeId; 6] = [TY_UNIT, TY_BOOL, TY_I64, TY_U64, TY_F64, TY_STR];
const VARIANT_PREFIX: &str = "variant:";
const SECRET_REDACTED_LITERAL: &str = "<REDACTED:SECRET>";

/// Security audit finding produced when inspecting a module's polyglot FFI/wire boundary.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SecretRedactionViolation {
    /// Machine-readable category (`"secret_return"`, `"secret_field_redacted"`, `"secret_variant_redacted"`).
    pub kind: &'static str,
    /// Enclosing function or type name.
    pub owner: String,
    /// Human-readable description of the redaction or fail-closed rejection.
    pub detail: String,
}

const TS_KEYWORDS: &[&str] = &[
    "abstract",
    "any",
    "as",
    "async",
    "await",
    "bigint",
    "boolean",
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "declare",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "from",
    "function",
    "if",
    "implements",
    "import",
    "in",
    "instanceof",
    "interface",
    "let",
    "module",
    "namespace",
    "never",
    "new",
    "null",
    "number",
    "object",
    "of",
    "package",
    "private",
    "protected",
    "public",
    "readonly",
    "return",
    "static",
    "string",
    "super",
    "switch",
    "symbol",
    "this",
    "throw",
    "true",
    "try",
    "type",
    "typeof",
    "undefined",
    "unknown",
    "var",
    "void",
    "while",
    "with",
    "yield",
];

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "case", "class",
    "continue", "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if",
    "import", "in", "is", "lambda", "match", "nonlocal", "not", "or", "pass", "raise", "return",
    "try", "type", "while", "with", "yield",
];

const WIT_KEYWORDS: &[&str] = &[
    "as",
    "async",
    "bool",
    "borrow",
    "char",
    "constructor",
    "enum",
    "error-context",
    "export",
    "f32",
    "f64",
    "flags",
    "from",
    "func",
    "future",
    "import",
    "include",
    "interface",
    "list",
    "option",
    "own",
    "package",
    "record",
    "resource",
    "result",
    "s8",
    "s16",
    "s32",
    "s64",
    "static",
    "stream",
    "string",
    "tuple",
    "type",
    "u8",
    "u16",
    "u32",
    "u64",
    "use",
    "variant",
    "with",
    "world",
];

#[derive(Clone, Copy)]
enum Target {
    Ts = 0,
    Py = 1,
    Wit = 2,
}

#[derive(Clone, Copy)]
enum IdentCase {
    UpperCamel,
    LowerCamel,
    Snake,
    WitKebab,
}

#[derive(Clone, Copy)]
struct IdentSpec {
    case: IdentCase,
    fallback: &'static str,
    digit_prefix: &'static str,
    keywords: &'static [&'static str],
    kw_suffix: &'static str,
}

#[derive(Clone, Copy)]
enum ReturnStyle {
    Wrap(&'static str, &'static str),
    WitClause,
}

#[derive(Clone, Copy)]
struct TargetSpec {
    target: Target,
    prims: [&'static str; 7],
    type_ident: IdentSpec,
    fn_ident: IdentSpec,
    dedup_prefixes: [&'static str; 4], // [type, fn, field, variant]
    dedup_sep: &'static str,
    reserved_types: &'static [&'static str],
    escape_backslash: bool,
    doc_replace: Option<(&'static str, &'static str)>,
    return_style: ReturnStyle,
}

const TS_SPEC: TargetSpec = TargetSpec {
    target: Target::Ts,
    prims: [
        "void", "boolean", "bigint", "bigint", "number", "string", "bigint",
    ],
    type_ident: IdentSpec {
        case: IdentCase::UpperCamel,
        fallback: "GiftType",
        digit_prefix: "Gift",
        keywords: TS_KEYWORDS,
        kw_suffix: "Type",
    },
    fn_ident: IdentSpec {
        case: IdentCase::LowerCamel,
        fallback: "giftFn",
        digit_prefix: "fn",
        keywords: TS_KEYWORDS,
        kw_suffix: "Fn",
    },
    dedup_prefixes: ["T", "Fn", "F", "V"],
    dedup_sep: "_",
    reserved_types: &[
        "Outcome4Tag",
        "Outcome4Error",
        "Outcome4",
        "GIFT_SECRET_REDACTED",
    ],
    escape_backslash: false,
    doc_replace: Some(("*/", "* /")),
    return_style: ReturnStyle::Wrap("Outcome4<", ">"),
};

const PY_SPEC: TargetSpec = TargetSpec {
    target: Target::Py,
    prims: ["None", "bool", "int", "int", "float", "str", "int"],
    type_ident: IdentSpec {
        case: IdentCase::UpperCamel,
        fallback: "GiftType",
        digit_prefix: "Gift",
        keywords: PYTHON_KEYWORDS,
        kw_suffix: "Type",
    },
    fn_ident: IdentSpec {
        case: IdentCase::Snake,
        fallback: "gift_fn",
        digit_prefix: "fn_",
        keywords: PYTHON_KEYWORDS,
        kw_suffix: "_fn",
    },
    dedup_prefixes: ["T", "_", "_", "V"],
    dedup_sep: "_",
    reserved_types: &[
        "T",
        "E",
        "Outcome4Tag",
        "Outcome4Error",
        "OutcomeOk",
        "OutcomeFail",
        "OutcomeCancel",
        "OutcomeHalt",
        "Outcome4",
        "PyDecimal",
        "Enum",
        "NoReturn",
    ],
    escape_backslash: true,
    doc_replace: Some(("\"\"\"", "'''")),
    return_style: ReturnStyle::Wrap("Outcome4[", ", Outcome4Error]"),
};

const WIT_SPEC: TargetSpec = TargetSpec {
    target: Target::Wit,
    prims: ["u8", "bool", "s64", "u64", "f64", "string", "u64"],
    type_ident: IdentSpec {
        case: IdentCase::WitKebab,
        fallback: "gift-item",
        digit_prefix: "g",
        keywords: WIT_KEYWORDS,
        kw_suffix: "-item",
    },
    fn_ident: IdentSpec {
        case: IdentCase::WitKebab,
        fallback: "gift-item",
        digit_prefix: "g",
        keywords: WIT_KEYWORDS,
        kw_suffix: "-item",
    },
    dedup_prefixes: ["-t", "-f", "-f", "-v"],
    dedup_sep: "-n",
    reserved_types: &["outcome4-error", "outcome4"],
    escape_backslash: false,
    doc_replace: None,
    return_style: ReturnStyle::WitClause,
};

const TS_OUTCOME4: &str = "/** Canonical 4-state `GFABI1` outcome discriminant tag. */\n\
export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";\n\n\
/** Typed failure payload carried by `Outcome4` when `tag === \"fail\"`. */\n\
export interface Outcome4Error {\n  readonly code: number;\n  readonly message: string;\n  readonly payloadLo: bigint;\n  readonly payloadHi: bigint;\n}\n\n\
/** Canonical `GFABI1` 4-state discriminated outcome union. */\n\
export type Outcome4<T, E = Outcome4Error> =\n\
  | { readonly tag: \"ok\"; readonly value: T }\n\
  | { readonly tag: \"fail\"; readonly error: E }\n\
  | { readonly tag: \"cancel\"; readonly reason: string }\n\
  | { readonly tag: \"halt\"; readonly code: number; readonly message: string };\n\n";

const PY_OUTCOME4: &str = "T = TypeVar(\"T\")\nE = TypeVar(\"E\")\n\n\
Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]\n\n\n\
class Outcome4Error(TypedDict):\n    \"\"\"Typed failure payload carried by `OutcomeFail`.\"\"\"\n\n    code: int\n    message: str\n    payload_lo: int\n    payload_hi: int\n\n\n\
@dataclass(frozen=True)\nclass OutcomeOk(Generic[T]):\n    \"\"\"Normal successful completion.\"\"\"\n\n    tag: Literal[\"ok\"]\n    value: T\n\n\n\
@dataclass(frozen=True)\nclass OutcomeFail(Generic[E]):\n    \"\"\"Typed recoverable domain failure.\"\"\"\n\n    tag: Literal[\"fail\"]\n    error: E\n\n\n\
@dataclass(frozen=True)\nclass OutcomeCancel:\n    \"\"\"Cooperative cancellation.\"\"\"\n\n    tag: Literal[\"cancel\"]\n    reason: str\n\n\n\
@dataclass(frozen=True)\nclass OutcomeHalt:\n    \"\"\"Deterministic trap, bounded abort, or contained host panic.\"\"\"\n\n    tag: Literal[\"halt\"]\n    code: int\n    message: str\n\n\n\
Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt\n\n";

const WIT_TYPES_PREAMBLE: &str = "interface types {\n\
    /// Typed failure payload carried by `outcome4::fail`.\n\
    record outcome4-error {\n        code: u32,\n        message: string,\n        payload-lo: u64,\n        payload-hi: u64,\n    }\n\n\
    /// Canonical `GFABI1` 4-state outcome envelope (`ok`, `fail`, `cancel`, `halt`).\n\
    variant outcome4 {\n        ok(list<u8>),\n        fail(outcome4-error),\n        cancel(string),\n        halt(u32),\n    }\n";

const SECRET_OPAQUE_TPL: [&str; 3] = [
    "/**\n * `GFABI1` opaque secret handle for Gift type `$raw$` (`TypeId($id$)`).\n * FAIL-CLOSED REDACTION: raw secret bytes are forbidden from public TS/JSON DTOs.\n * Qualifiers: copy=$cp$, linear=$ln$, secret=true\n */\nexport interface $ident$ {\n  /** Opaque brand preventing accidental JSON/wire leakage. */\n  readonly [GIFT_SECRET_REDACTED]: true;\n  /** Explicit fail-closed redaction marker. */\n  readonly redacted: \"$red$\";\n  /** Fail-closed JSON serialization guard: secrets cannot be serialized to JSON. */\n  toJSON(): never;\n}\n\n",
    "\n@dataclass(frozen=True, repr=False, eq=False)\nclass $ident$:\n    \"\"\"GFABI1 opaque secret handle for Gift type `$raw$` (TypeId($id$)).\n    Fail-closed redaction: raw secret bytes are omitted from public Python/JSON DTOs.\n    Qualifiers: copy=$cp$, linear=$ln$, secret=true\n    \"\"\"\n\n    redacted: Literal[\"$red$\"] = \"$red$\"\n\n    def __repr__(self) -> str:\n        return \"$ident$($red$)\"\n\n    def to_public_dict(self) -> NoReturn:\n        raise PermissionError(\"Fail-closed: Secret type `$ident$` cannot be serialized to public JSON/DTO\")\n\n",
    "\n    /// `GFABI1` opaque secret handle for Gift type `$raw$` (`TypeId($id$)`).\n    /// FAIL-CLOSED REDACTION: raw secret bytes are forbidden across WIT/Wasm FFI boundaries.\n    record $ident$ {\n        redacted-handle: u64,\n    }\n",
];

const FIXED_DECIMAL_TPL: [&str; 3] = [
    "/**\n * `GFABI1` fixed-precision decimal for Gift type `$raw$` (`TypeId($id$)`).\n * Exact base-10 wire representation (never IEEE-754 floating-point `number`).\n */\nexport interface $ident$ {\n  /** Exact base-10 fixed-precision decimal string (e.g. `\"123.45\"`). */\n  readonly value: string;\n  /** Fixed decimal scale (fractional digits, `0..=28`). */\n  readonly scale: number;\n}\n\n",
    "\nclass $ident$Dto(TypedDict):\n    \"\"\"Public JSON-safe fixed-precision decimal DTO for `$raw$` (never float).\"\"\"\n\n    value: str\n    scale: int\n\n\n@dataclass(frozen=True)\nclass $ident$:\n    \"\"\"GFABI1 fixed-precision decimal for Gift type `$raw$` (TypeId($id$)).\n    Exact base-10 representation (never IEEE-754 float).\n    \"\"\"\n\n    value: str\n    scale: int\n\n    def to_decimal(self) -> PyDecimal:\n        return PyDecimal(self.value)\n\n    def to_public_dict(self) -> $ident$Dto:\n        return {\"value\": self.value, \"scale\": self.scale}\n\n",
    "\n    /// `GFABI1` fixed-precision decimal for Gift type `$raw$` (`TypeId($id$)`).\n    /// Exact base-10 wire representation (never f64).\n    record $ident$ {\n        value: string,\n        scale: u8,\n    }\n",
];

const ZST_SENTINEL_TPL: [&str; 3] = [
    "/**\n * `GFABI1` record view for Gift type `$raw$` (`TypeId($id$)`).\n * Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes\n * Qualifiers: copy=$cp$, linear=$ln$, secret=$sc$\n */\nexport interface $ident$ {\n  /** Mandatory 1-byte `GFABI1` ZST sentinel (`ZERO-PAD-INVARIANT`). */\n  readonly zstSentinel: 0;\n}\n\n",
    "\n@dataclass(frozen=True)\nclass $ident$:\n    \"\"\"GFABI1 record for Gift type `$raw$` (TypeId($id$)).\n    Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes\n    Qualifiers: copy=$cp$, linear=$ln$, secret=$sc$\n    \"\"\"\n\n    zst_sentinel: int = 0\n\n",
    "\n    /// `GFABI1` record for Gift type `$raw$` (`TypeId($id$)`).\n    /// Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes | copy=$cp$, linear=$ln$, secret=$sc$\n    record $ident$ {\n        zst-sentinel: u8,\n    }\n",
];

const RAW_LAYOUT_TPL: [&str; 3] = [
    "/**\n * `GFABI1` record view for Gift type `$raw$` (`TypeId($id$)`).\n * Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes\n * Qualifiers: copy=$cp$, linear=$ln$, secret=$sc$\n */\nexport interface $ident$ {\n  /** Declaration-order `GFABI1` payload bytes (`ZERO-PAD-INVARIANT`). */\n  readonly rawBytes: Readonly<Uint8Array>;\n  /** Canonical `GFABI1` byte size. */\n  readonly byteLength: $sz$;\n  /** Canonical `GFABI1` byte alignment. */\n  readonly byteAlign: $al$;\n}\n\n",
    "\n@dataclass(frozen=True)\nclass $ident$:\n    \"\"\"GFABI1 record for Gift type `$raw$` (TypeId($id$)).\n    Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes\n    Qualifiers: copy=$cp$, linear=$ln$, secret=$sc$\n    \"\"\"\n\n    raw_bytes: bytes\n    byte_length: int = $sz$\n    byte_align: int = $al$\n\n",
    "\n    /// `GFABI1` record for Gift type `$raw$` (`TypeId($id$)`).\n    /// Fields: $fc$ | Size: $sz$ bytes | Align: $al$ bytes | copy=$cp$, linear=$ln$, secret=$sc$\n    record $ident$ {\n        raw-bytes: list<u8>,\n        byte-length: u32,\n        byte-align: u32,\n    }\n",
];

enum TypeKind<'a> {
    SecretOpaque,
    FixedDecimal,
    SumEnum {
        variants: Vec<(&'a str, TypeId)>,
        is_unit_only: bool,
    },
    TypedRecord {
        fields: &'a [(String, TypeId)],
        has_secret_field: bool,
    },
    ZstSentinel,
    RawLayout,
}

struct TypeRecord<'a> {
    info: &'a IrTypeInfo,
    ident: String,
    kind: TypeKind<'a>,
}

struct PreparedBindings<'a> {
    mod_clean: String,
    records: Vec<TypeRecord<'a>>,
    type_name_map: Vec<(TypeId, String)>,
    non_builtin_sigs: Vec<&'a IrFnSig>,
    fn_names: Vec<String>,
    module_contracts: Vec<&'a ContractDef>,
    has_secret_opaque: bool,
    has_fixed_decimal: bool,
    has_unit_enum: bool,
}

enum RecordField {
    Public(String, String),
    Redacted(String),
}
enum VariantPayload {
    Unit,
    Secret,
    Typed(String),
}

/// Audits `module` for fail-closed `Secret` boundary violations and redactions.
///
/// - Functions returning a `Secret` type are flagged with `kind == "secret_return"`.
/// - Struct fields or enum variants carrying a `Secret` type are recorded as
///   `"secret_field_redacted"` / `"secret_variant_redacted"`.
#[must_use]
pub fn audit_polyglot_secret_boundary(module: &UpqModule) -> Vec<SecretRedactionViolation> {
    let mut findings = Vec::new();
    for info in &module.types {
        if PRIM_IDS.contains(&info.id) || is_secret_type_info(info) {
            continue;
        }
        let Some(fields) = module.type_fields.get(&info.id.raw()) else {
            continue;
        };
        let is_enum =
            !fields.is_empty() && fields.iter().all(|(n, _)| n.starts_with(VARIANT_PREFIX));
        for (fname, fty) in fields {
            if !is_secret_type_id(module, *fty) {
                continue;
            }
            let (kind, detail) = if is_enum {
                let vname = fname.strip_prefix(VARIANT_PREFIX).unwrap_or(fname);
                (
                    "secret_variant_redacted",
                    format!(
                        "enum variant `{vname}` carries Secret payload (TypeId({})) and is redacted from public DTOs",
                        fty.raw()
                    ),
                )
            } else {
                (
                    "secret_field_redacted",
                    format!(
                        "struct field `{fname}` carries Secret type (TypeId({})) and is redacted from public DTOs",
                        fty.raw()
                    ),
                )
            };
            findings.push(SecretRedactionViolation {
                kind,
                owner: info.name.clone(),
                detail,
            });
        }
    }
    for sig in module
        .fn_sigs
        .iter()
        .filter(|s| is_exported_sig(s) && is_secret_type_id(module, s.ret_type))
    {
        findings.push(SecretRedactionViolation {
            kind: "secret_return",
            owner: sig.name.clone(),
            detail: format!(
                "function `{}` returns Secret type (TypeId({})) across public FFI/wire boundary",
                sig.name,
                sig.ret_type.raw()
            ),
        });
    }
    findings
}

/// Fail-closed TypeScript `.d.ts` emission: rejects modules whose exported functions return
/// a `Secret` type directly across the FFI/wire boundary.
///
/// # Errors
/// Returns all `"secret_return"` [`SecretRedactionViolation`] entries if any exported function
/// attempts to return a `Secret`-tainted type.
pub fn emit_typescript_dts_checked(
    module: &UpqModule,
) -> Result<String, Vec<SecretRedactionViolation>> {
    emit_checked(module, emit_typescript_dts)
}

/// Fail-closed Python 3.11+ emission: rejects modules whose exported functions return
/// a `Secret` type directly across the FFI/wire boundary.
///
/// # Errors
/// Returns all `"secret_return"` [`SecretRedactionViolation`] entries if any exported function
/// attempts to return a `Secret`-tainted type.
pub fn emit_python_typing_checked(
    module: &UpqModule,
) -> Result<String, Vec<SecretRedactionViolation>> {
    emit_checked(module, emit_python_typing)
}

/// Fail-closed WIT emission: rejects modules whose exported functions return
/// a `Secret` type directly across the FFI/wire boundary.
///
/// # Errors
/// Returns all `"secret_return"` [`SecretRedactionViolation`] entries if any exported function
/// attempts to return a `Secret`-tainted type.
pub fn emit_wit_interface_checked(
    module: &UpqModule,
) -> Result<String, Vec<SecretRedactionViolation>> {
    emit_checked(module, emit_wit_interface)
}

fn emit_checked(
    module: &UpqModule,
    emit: fn(&UpqModule) -> String,
) -> Result<String, Vec<SecretRedactionViolation>> {
    let blocking: Vec<_> = audit_polyglot_secret_boundary(module)
        .into_iter()
        .filter(|v| v.kind == "secret_return")
        .collect();
    if blocking.is_empty() {
        Ok(emit(module))
    } else {
        Err(blocking)
    }
}

/// Emits a deterministic TypeScript `.d.ts` declaration file for `module`.
#[must_use]
pub fn emit_typescript_dts(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let adapter = format!(
        "{}HostAdapter",
        sanitize_ts_type_ident(module_display_name(module))
    );
    let prep = prepare_bindings(module, &TS_SPEC, Some(&adapter));
    let _ = write!(
        out,
        "/**\n * Auto-generated Gift TypeScript bindings for `{}`.\n \
         * ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n \
         * Security: Fail-closed Secret redaction enforced (no secret bytes in public DTO/JSON).\n */\n\n{TS_OUTCOME4}",
        prep.mod_clean
    );
    if prep.has_secret_opaque {
        out.push_str("/** Unique brand preventing `Secret` handles from leaking into public JSON/DTOs. */\ndeclare const GIFT_SECRET_REDACTED: unique symbol;\n\n");
    }
    for rec in &prep.records {
        emit_type(&mut out, module, rec, &prep.type_name_map, &TS_SPEC);
    }
    let _ = write!(
        out,
        "/**\n * Typed Zone B/C TypeScript host adapter for Gift module `{}`.\n * Exposes {} non-builtin function binding(s) under `GFABI1`.\n",
        prep.mod_clean,
        prep.non_builtin_sigs.len()
    );
    emit_contracts(&mut out, " * - ", &prep.module_contracts, &TS_SPEC);
    let _ = writeln!(out, " */\nexport interface {adapter} {{");
    emit_fn_bindings(&mut out, module, &prep, &TS_SPEC, true);
    out.push_str("}\n\n");
    emit_fn_bindings(&mut out, module, &prep, &TS_SPEC, false);
    out
}

/// Emits a deterministic Python 3.11+ typed module for `module`.
#[must_use]
pub fn emit_python_typing(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let adapter = format!(
        "{}HostAdapter",
        sanitize_py_type_ident(module_display_name(module))
    );
    let prep = prepare_bindings(module, &PY_SPEC, Some(&adapter));
    let _ = write!(
        out,
        "\"\"\"Auto-generated Gift Python 3.11+ typed bindings for `{}`.\n\n\
         ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n\
         Security: Fail-closed Secret redaction enforced (no secret bytes in public DTO/JSON).\n\"\"\"\n\n\
         from __future__ import annotations\n\nfrom dataclasses import dataclass\n",
        prep.mod_clean
    );
    if prep.has_fixed_decimal {
        out.push_str("from decimal import Decimal as PyDecimal\n");
    }
    if prep.has_unit_enum {
        out.push_str("from enum import Enum\n");
    }
    out.push_str("from typing import Generic, Literal, NoReturn, Protocol, TypedDict, TypeVar, runtime_checkable\n\n");
    out.push_str(PY_OUTCOME4);
    for rec in &prep.records {
        emit_type(&mut out, module, rec, &prep.type_name_map, &PY_SPEC);
    }
    let _ = write!(
        out,
        "\n@runtime_checkable\nclass {adapter}(Protocol):\n    \"\"\"Typed Zone B/C Python host adapter for Gift module `{}`.\n    Exposes {} non-builtin function binding(s) under GFABI1.\n",
        prep.mod_clean,
        prep.non_builtin_sigs.len()
    );
    emit_contracts(&mut out, "    - ", &prep.module_contracts, &PY_SPEC);
    out.push_str("    \"\"\"\n");
    if prep.non_builtin_sigs.is_empty() {
        out.push_str("    ...\n\n");
    } else {
        emit_fn_bindings(&mut out, module, &prep, &PY_SPEC, true);
        out.push('\n');
    }
    emit_fn_bindings(&mut out, module, &prep, &PY_SPEC, false);
    out
}

/// Emits a deterministic WebAssembly Component Model WIT (`.wit`) package for `module`.
#[must_use]
pub fn emit_wit_interface(module: &UpqModule) -> String {
    let mut out = String::with_capacity(4096);
    let pkg_mod = sanitize_wit_kebab_ident(module_display_name(module));
    let prep = prepare_bindings(module, &WIT_SPEC, None);
    let _ = write!(
        out,
        "// Auto-generated Gift WebAssembly Component Model WIT interface for `{}`.\n\
         // ABI: GFABI1 | Invariant: ZERO-PAD-INVARIANT | Deterministic polyglot bindgen.\n\
         // Security: Fail-closed Secret redaction enforced (no raw secret bytes across WIT).\n\n\
         package gift:{pkg_mod}@0.2.0;\n\n{WIT_TYPES_PREAMBLE}",
        prep.mod_clean
    );
    for rec in &prep.records {
        emit_type(&mut out, module, rec, &prep.type_name_map, &WIT_SPEC);
    }
    let _ = writeln!(
        out,
        "}}\n\n/// WebAssembly Component Model world exporting `{pkg_mod}` functions."
    );
    emit_contracts(&mut out, "/// - ", &prep.module_contracts, &WIT_SPEC);
    let _ = writeln!(out, "world {pkg_mod}-world {{");
    let mut use_items = vec!["outcome4"];
    use_items.extend(prep.type_name_map.iter().map(|(_, ident)| ident.as_str()));
    let _ = writeln!(out, "    use types.{{{}}};", use_items.join(", "));
    emit_fn_bindings(&mut out, module, &prep, &WIT_SPEC, false);
    out.push_str("}\n");
    out
}

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` TypeScript type name.
#[must_use]
pub fn sanitize_ts_type_ident(raw: &str) -> String {
    sanitize_ident(raw, &TS_SPEC.type_ident)
}

/// Converts an arbitrary identifier into a valid ASCII `lowerCamelCase` TypeScript function name.
#[must_use]
pub fn sanitize_ts_camel_ident(raw: &str) -> String {
    sanitize_ident(raw, &TS_SPEC.fn_ident)
}

/// Converts an arbitrary identifier into a valid ASCII `UpperCamelCase` Python class name.
#[must_use]
pub fn sanitize_py_type_ident(raw: &str) -> String {
    sanitize_ident(raw, &PY_SPEC.type_ident)
}

/// Converts an arbitrary identifier into a valid ASCII `snake_case` Python identifier.
#[must_use]
pub fn sanitize_py_snake_ident(raw: &str) -> String {
    sanitize_ident(raw, &PY_SPEC.fn_ident)
}

/// Converts an arbitrary identifier into a valid WebAssembly Component Model WIT `kebab-case` identifier.
#[must_use]
pub fn sanitize_wit_kebab_ident(raw: &str) -> String {
    sanitize_ident(raw, &WIT_SPEC.type_ident)
}

/// Returns `true` if all `{}` / `()` / `[]` delimiters in `src` are balanced
/// outside string literals and comments (`//` + `/* */` or `#` + `"""..."""`).
#[must_use]
pub fn has_balanced_delimiters(src: &str, line_comment: &str) -> bool {
    let mut stack = Vec::new();
    let chars: Vec<char> = src.chars().collect();
    let (is_c, is_hash) = (line_comment == "//", line_comment == "#");
    let mut idx = 0usize;
    while idx < chars.len() {
        let rest = &chars[idx..];
        let ch = rest[0];
        if (is_c && rest.starts_with(&['/', '/'])) || (is_hash && ch == '#') {
            idx += if is_c { 2 } else { 1 };
            while idx < chars.len() && chars[idx] != '\n' {
                idx += 1;
            }
            continue;
        }
        if is_c && rest.starts_with(&['/', '*']) {
            let Some(rel) = chars[idx + 2..].windows(2).position(|w| w == ['*', '/']) else {
                return false;
            };
            idx += rel + 4;
            continue;
        }
        if is_hash && rest.starts_with(&['"', '"', '"']) {
            idx += 3;
            if !skip_escaped_delim(&chars, &mut idx, &['"', '"', '"']) {
                return false;
            }
            continue;
        }
        if ch == '"' || ch == '\'' {
            idx += 1;
            if !skip_escaped_delim(&chars, &mut idx, &[ch]) {
                return false;
            }
            continue;
        }
        match ch {
            '{' | '(' | '[' => stack.push(ch),
            '}' if stack.pop() != Some('{') => return false,
            ')' if stack.pop() != Some('(') => return false,
            ']' if stack.pop() != Some('[') => return false,
            _ => {}
        }
        idx += 1;
    }
    stack.is_empty()
}

fn skip_escaped_delim(chars: &[char], idx: &mut usize, delim: &[char]) -> bool {
    let dlen = delim.len();
    while *idx + dlen <= chars.len() {
        if chars[*idx] == '\\' {
            *idx += 2;
        } else if &chars[*idx..*idx + dlen] == delim {
            *idx += dlen;
            return true;
        } else {
            *idx += 1;
        }
    }
    false
}

// ---------------------------------------------------------------------------
// Unified table-driven template, type & function emitters
// ---------------------------------------------------------------------------

fn emit_tpl(out: &mut String, tpl: &str, vars: &[(&str, &str)]) {
    let mut rest = tpl;
    while let Some(pos) = rest.find('$') {
        out.push_str(&rest[..pos]);
        rest = &rest[pos + 1..];
        if let Some(end) = rest.find('$')
            && let Some(&(_, val)) = vars.iter().find(|&&(k, _)| k == &rest[..end])
        {
            out.push_str(val);
            rest = &rest[end + 1..];
            continue;
        }
        out.push('$');
    }
    out.push_str(rest);
}

const fn bool_str(b: bool) -> &'static str {
    if b { "true" } else { "false" }
}

fn emit_type(
    out: &mut String,
    module: &UpqModule,
    rec: &TypeRecord<'_>,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) {
    let (info, ident, ti) = (rec.info, rec.ident.as_str(), spec.target as usize);
    let (eff_size, eff_align) = effective_layout(info);

    let simple_tpl = match &rec.kind {
        TypeKind::SecretOpaque => Some(SECRET_OPAQUE_TPL[ti]),
        TypeKind::FixedDecimal => Some(FIXED_DECIMAL_TPL[ti]),
        TypeKind::ZstSentinel => Some(ZST_SENTINEL_TPL[ti]),
        TypeKind::RawLayout => Some(RAW_LAYOUT_TPL[ti]),
        _ => None,
    };
    if let Some(tpl) = simple_tpl {
        let raw = sanitize_doc_inline(&info.name, spec);
        let (id, fc, sz, al) = (
            info.id.raw().to_string(),
            info.field_count.to_string(),
            eff_size.to_string(),
            eff_align.to_string(),
        );
        emit_tpl(
            out,
            tpl,
            &[
                ("raw", &raw),
                ("id", &id),
                ("ident", ident),
                ("fc", &fc),
                ("sz", &sz),
                ("al", &al),
                ("cp", bool_str(info.is_copy)),
                ("ln", bool_str(info.is_linear)),
                ("sc", bool_str(info.is_secret)),
                ("red", SECRET_REDACTED_LITERAL),
            ],
        );
        return;
    }

    match &rec.kind {
        TypeKind::SumEnum {
            variants,
            is_unit_only,
        } => {
            emit_sum_enum(
                out,
                module,
                rec,
                variants,
                *is_unit_only,
                type_name_map,
                spec,
            );
        }
        TypeKind::TypedRecord {
            fields,
            has_secret_field,
        } => {
            emit_typed_record(
                out,
                module,
                rec,
                fields,
                *has_secret_field,
                type_name_map,
                spec,
            );
        }
        _ => {}
    }
}

fn emit_sum_enum(
    out: &mut String,
    module: &UpqModule,
    rec: &TypeRecord<'_>,
    variants: &[(&str, TypeId)],
    is_unit_only: bool,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) {
    let (info, ident, id) = (rec.info, rec.ident.as_str(), rec.info.id.raw());
    let raw = sanitize_doc_inline(&info.name, spec);
    if matches!(spec.target, Target::Py) && is_unit_only {
        let _ = write!(
            out,
            "\nclass {ident}(str, Enum):\n    \"\"\"GFABI1 enum for Gift type `{raw}` (TypeId({id})).\n    Variants: {} | Qualifiers: copy={}, linear={}, secret={}\n    \"\"\"\n\n",
            variants.len(),
            info.is_copy,
            info.is_linear,
            info.is_secret,
        );
        let mut used = Vec::with_capacity(variants.len());
        for (idx, (vname, _)) in variants.iter().enumerate() {
            let member = dedup_ident(
                sanitize_py_snake_ident(vname).to_ascii_uppercase(),
                &format!("_{idx}"),
                "_",
                &mut used,
            );
            let _ = writeln!(out, "    {member} = \"{}\"", sanitize_py_type_ident(vname));
        }
        out.push('\n');
        return;
    }

    let items = collect_sum_variants(module, variants, type_name_map, spec);
    match spec.target {
        Target::Ts => {
            let _ = write!(
                out,
                "/**\n * `GFABI1` sum type for Gift enum `{raw}` (`TypeId({id})`).\n * Variants: {} | Qualifiers: copy={}, linear={}, secret={}\n */\n",
                variants.len(),
                info.is_copy,
                info.is_linear,
                info.is_secret,
            );
            if is_unit_only {
                let members: Vec<String> =
                    items.iter().map(|(tag, _)| format!("\"{tag}\"")).collect();
                let _ = writeln!(out, "export type {ident} = {};\n", members.join(" | "));
            } else {
                let _ = writeln!(out, "export type {ident} =");
                for (tag, payload) in &items {
                    match payload {
                        VariantPayload::Unit => {
                            let _ = writeln!(out, "  | {{ readonly tag: \"{tag}\" }}");
                        }
                        VariantPayload::Secret => {
                            let _ = writeln!(
                                out,
                                "  | {{ readonly tag: \"{tag}\"; readonly redacted: \"{SECRET_REDACTED_LITERAL}\" }}"
                            );
                        }
                        VariantPayload::Typed(ty) => {
                            let _ = writeln!(
                                out,
                                "  | {{ readonly tag: \"{tag}\"; readonly value: {ty} }}"
                            );
                        }
                    }
                }
                out.push_str(";\n\n");
            }
        }
        Target::Py => {
            let mut classes = Vec::with_capacity(items.len());
            for (tag, payload) in &items {
                let cls = format!("{ident}{tag}");
                match payload {
                    VariantPayload::Unit => {
                        let _ = write!(
                            out,
                            "\n@dataclass(frozen=True)\nclass {cls}:\n    \"\"\"Variant `{tag}` of Gift sum type `{raw}`.\"\"\"\n\n    tag: Literal[\"{tag}\"] = \"{tag}\"\n\n"
                        );
                    }
                    VariantPayload::Secret => {
                        let _ = write!(
                            out,
                            "\n@dataclass(frozen=True, repr=False, eq=False)\nclass {cls}:\n    \"\"\"Variant `{tag}` of Gift sum type `{raw}` (Secret payload redacted).\"\"\"\n\n    tag: Literal[\"{tag}\"] = \"{tag}\"\n    redacted: Literal[\"{SECRET_REDACTED_LITERAL}\"] = \"{SECRET_REDACTED_LITERAL}\"\n\n    def __repr__(self) -> str:\n        return \"{cls}({SECRET_REDACTED_LITERAL})\"\n\n"
                        );
                    }
                    VariantPayload::Typed(ty) => {
                        let _ = write!(
                            out,
                            "\n@dataclass(frozen=True)\nclass {cls}:\n    \"\"\"Variant `{tag}` of Gift sum type `{raw}`.\"\"\"\n\n    tag: Literal[\"{tag}\"]\n    value: {ty}\n\n"
                        );
                    }
                }
                classes.push(cls);
            }
            let _ = writeln!(out, "\n{ident} = {}\n", classes.join(" | "));
        }
        Target::Wit => {
            let (doc_kind, kw) = if is_unit_only {
                ("enum for Gift type", "enum")
            } else {
                ("sum type for Gift enum", "variant")
            };
            let _ = write!(
                out,
                "\n    /// `GFABI1` {doc_kind} `{raw}` (`TypeId({id})`).\n    {kw} {ident} {{\n"
            );
            for (case, payload) in &items {
                match payload {
                    VariantPayload::Unit => {
                        let _ = writeln!(out, "        {case},");
                    }
                    VariantPayload::Secret => {
                        let _ = writeln!(
                            out,
                            "        /// REDACTED: Secret payload replaced with opaque handle (fail-closed).\n        {case}(u64),"
                        );
                    }
                    VariantPayload::Typed(ty) => {
                        let _ = writeln!(out, "        {case}({ty}),");
                    }
                }
            }
            out.push_str("    }\n");
        }
    }
}

fn emit_typed_record(
    out: &mut String,
    module: &UpqModule,
    rec: &TypeRecord<'_>,
    fields: &[(String, TypeId)],
    has_secret_field: bool,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) {
    let (info, ident, id) = (rec.info, rec.ident.as_str(), rec.info.id.raw());
    let (eff_size, eff_align) = effective_layout(info);
    let raw = sanitize_doc_inline(&info.name, spec);
    let entries = collect_record_fields(module, fields, type_name_map, spec);
    let has_public = entries.iter().any(|e| matches!(e, RecordField::Public(..)));

    match spec.target {
        Target::Ts | Target::Wit => {
            let is_ts = matches!(spec.target, Target::Ts);
            if is_ts {
                let _ = write!(
                    out,
                    "/**\n * `GFABI1` typed record DTO for Gift struct `{raw}` (`TypeId({id})`).\n * Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes\n * Qualifiers: copy={}, linear={}, secret={}\n */\nexport interface {ident} {{\n",
                    fields.len(),
                    info.is_copy,
                    info.is_linear,
                    info.is_secret,
                );
            } else {
                let _ = write!(
                    out,
                    "\n    /// `GFABI1` typed record for Gift struct `{raw}` (`TypeId({id})`).\n    /// Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes | copy={}, linear={}, secret={}\n    record {ident} {{\n",
                    fields.len(),
                    info.is_copy,
                    info.is_linear,
                    info.is_secret,
                );
            }
            for entry in &entries {
                match (is_ts, entry) {
                    (true, RecordField::Redacted(name)) => {
                        let _ = writeln!(
                            out,
                            "  /** REDACTED: Secret field `{name}` omitted from public TS/JSON DTO (fail-closed). */"
                        );
                    }
                    (true, RecordField::Public(prop, ty)) => {
                        let _ = writeln!(out, "  readonly {prop}: {ty};");
                    }
                    (false, RecordField::Redacted(name)) => {
                        let _ = writeln!(
                            out,
                            "        /// REDACTED: Secret field `{name}` omitted from WIT FFI boundary (fail-closed)."
                        );
                    }
                    (false, RecordField::Public(field, ty)) => {
                        let _ = writeln!(out, "        {field}: {ty},");
                    }
                }
            }
            if !has_public {
                if is_ts {
                    let _ = write!(
                        out,
                        "  readonly [GIFT_SECRET_REDACTED]: true;\n  readonly redacted: \"{SECRET_REDACTED_LITERAL}\";\n  toJSON(): never;\n"
                    );
                } else {
                    out.push_str("        redacted-handle: u64,\n");
                }
            }
            out.push_str(if is_ts { "}\n\n" } else { "    }\n" });
        }
        Target::Py => {
            let dto = format!("{ident}Dto");
            let _ = write!(
                out,
                "\nclass {dto}(TypedDict):\n    \"\"\"Public JSON-safe DTO for Gift struct `{raw}` (Secret fields excluded).\"\"\"\n\n"
            );
            emit_py_record_fields(out, &entries, "Python/JSON DTO", "    pass\n\n", true);
            let dc_attr = if has_secret_field {
                "@dataclass(frozen=True, repr=False)"
            } else {
                "@dataclass(frozen=True)"
            };
            let _ = write!(
                out,
                "\n{dc_attr}\nclass {ident}:\n    \"\"\"GFABI1 typed record for Gift struct `{raw}` (TypeId({id})).\n    Fields: {} | Size: {eff_size} bytes | Align: {eff_align} bytes\n    Qualifiers: copy={}, linear={}, secret={}\n    \"\"\"\n\n",
                fields.len(),
                info.is_copy,
                info.is_linear,
                info.is_secret,
            );
            let empty_cls = format!(
                "    redacted: Literal[\"{SECRET_REDACTED_LITERAL}\"] = \"{SECRET_REDACTED_LITERAL}\"\n"
            );
            emit_py_record_fields(out, &entries, "Python DTO", &empty_cls, false);
            if has_secret_field {
                let _ = write!(
                    out,
                    "\n    def __repr__(self) -> str:\n        return \"{ident}(secret_fields={SECRET_REDACTED_LITERAL})\"\n"
                );
            }
            let dict_items: Vec<String> = entries
                .iter()
                .filter_map(|e| match e {
                    RecordField::Public(fname, _) => Some(format!("\"{fname}\": self.{fname}")),
                    RecordField::Redacted(_) => None,
                })
                .collect();
            let _ = write!(
                out,
                "\n    def to_public_dict(self) -> {dto}:\n        return {{{}}}\n\n",
                dict_items.join(", ")
            );
        }
    }
}

fn emit_py_record_fields(
    out: &mut String,
    entries: &[RecordField],
    scope: &str,
    empty_body: &str,
    trailing_nl: bool,
) {
    let mut has_pub = false;
    for entry in entries {
        if let RecordField::Redacted(rname) = entry {
            let _ = writeln!(
                out,
                "    # REDACTED: Secret field `{rname}` omitted from public {scope} (fail-closed)."
            );
        }
    }
    for entry in entries {
        if let RecordField::Public(fname, fty) = entry {
            let _ = writeln!(out, "    {fname}: {fty}");
            has_pub = true;
        }
    }
    if !has_pub {
        out.push_str(empty_body);
    } else if trailing_nl {
        out.push('\n');
    }
}

fn emit_fn_bindings(
    out: &mut String,
    module: &UpqModule,
    prep: &PreparedBindings<'_>,
    spec: &TargetSpec,
    in_adapter: bool,
) {
    for (idx, (sig, name)) in prep.non_builtin_sigs.iter().zip(&prep.fn_names).enumerate() {
        let (raw, zone, unwind, effects) = fn_doc_meta(module, sig, spec);
        let params = format_params(
            module,
            sig,
            &prep.type_name_map,
            spec,
            matches!(spec.target, Target::Py) && in_adapter,
        );
        let ret = format_return(module, sig, &prep.type_name_map, spec);
        let contracts = collect_fn_contracts(module, sig);
        match spec.target {
            Target::Ts => {
                if idx > 0 {
                    out.push('\n');
                }
                let (ind, decl) = if in_adapter {
                    ("  ", "")
                } else {
                    ("", "export declare function ")
                };
                let _ = write!(
                    out,
                    "{ind}/**\n{ind} * Gift binding for `{raw}` (`fn_def_id = {}`).\n{ind} * Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}`\n{ind} * Effects: {effects}\n",
                    sig.fn_def_id, sig.forbid_cow_clone
                );
                emit_contracts(out, &format!("{ind} * - "), &contracts, spec);
                let _ = writeln!(out, "{ind} */\n{ind}{decl}{name}({params}): {ret};");
            }
            Target::Py => {
                let (def_i, doc_i, tail) = if in_adapter {
                    ("    ", "        ", "        ...\n")
                } else {
                    ("", "    ", "    ...\n\n")
                };
                let _ = write!(
                    out,
                    "\n{def_i}def {name}({params}) -> {ret}:\n{doc_i}\"\"\"Gift binding for `{raw}` (fn_def_id = {}).\n{doc_i}Zone: {zone} | Unwind: {unwind} | Forbid CoW Clone: {}\n{doc_i}Effects: {effects}\n",
                    sig.fn_def_id, sig.forbid_cow_clone
                );
                emit_contracts(out, &format!("{doc_i}- "), &contracts, spec);
                let _ = write!(out, "{doc_i}\"\"\"\n{tail}");
            }
            Target::Wit => {
                let _ = write!(
                    out,
                    "\n    /// Gift export for `{raw}` (`fn_def_id = {}`).\n    /// Zone: `{zone}` | Unwind: `{unwind}` | Forbid CoW Clone: `{}` | Effects: {effects}\n",
                    sig.fn_def_id, sig.forbid_cow_clone
                );
                emit_contracts(out, "    /// - ", &contracts, spec);
                let _ = writeln!(out, "    export {name}: func({params}){ret};");
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Shared classification, preparation, signature & identifier helpers
// ---------------------------------------------------------------------------

fn collect_record_fields(
    module: &UpqModule,
    fields: &[(String, TypeId)],
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> Vec<RecordField> {
    let mut used = Vec::with_capacity(fields.len());
    fields
        .iter()
        .enumerate()
        .map(|(idx, (fname, fty))| {
            if is_secret_type_id(module, *fty) {
                RecordField::Redacted(sanitize_doc_inline(fname, spec))
            } else {
                let name = dedup_ident(
                    sanitize_ident(fname, &spec.fn_ident),
                    &format!("{}{idx}", spec.dedup_prefixes[2]),
                    spec.dedup_sep,
                    &mut used,
                );
                RecordField::Public(name, type_for_id(module, *fty, type_name_map, spec))
            }
        })
        .collect()
}

fn collect_sum_variants(
    module: &UpqModule,
    variants: &[(&str, TypeId)],
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> Vec<(String, VariantPayload)> {
    let mut used = Vec::with_capacity(variants.len());
    variants
        .iter()
        .enumerate()
        .map(|(idx, (vname, payload_ty))| {
            let tag = dedup_ident(
                sanitize_ident(vname, &spec.type_ident),
                &format!("{}{idx}", spec.dedup_prefixes[3]),
                spec.dedup_sep,
                &mut used,
            );
            let payload = if *payload_ty == TY_UNIT {
                VariantPayload::Unit
            } else if is_secret_type_id(module, *payload_ty) {
                VariantPayload::Secret
            } else {
                VariantPayload::Typed(type_for_id(module, *payload_ty, type_name_map, spec))
            };
            (tag, payload)
        })
        .collect()
}

fn classify_type<'a>(module: &'a UpqModule, info: &'a IrTypeInfo) -> TypeKind<'a> {
    if is_secret_type_info(info) {
        return TypeKind::SecretOpaque;
    }
    if matches!(strip_type_base_name(&info.name), "Decimal" | "FixedDecimal") {
        return TypeKind::FixedDecimal;
    }
    if let Some(fields) = module.type_fields.get(&info.id.raw())
        && !fields.is_empty()
    {
        if fields
            .iter()
            .all(|(name, _)| name.starts_with(VARIANT_PREFIX))
        {
            let variants: Vec<_> = fields
                .iter()
                .map(|(n, ty)| (n.strip_prefix(VARIANT_PREFIX).unwrap_or(n.as_str()), *ty))
                .collect();
            let is_unit_only = variants.iter().all(|(_, ty)| *ty == TY_UNIT);
            return TypeKind::SumEnum {
                variants,
                is_unit_only,
            };
        }
        return TypeKind::TypedRecord {
            fields,
            has_secret_field: fields.iter().any(|(_, ty)| is_secret_type_id(module, *ty)),
        };
    }
    if info.size_bytes == 0 {
        TypeKind::ZstSentinel
    } else {
        TypeKind::RawLayout
    }
}

fn strip_type_base_name(raw: &str) -> &str {
    let trimmed = raw.trim();
    let base = trimmed.split('<').next().unwrap_or(trimmed).trim();
    base.rsplit("::").next().unwrap_or(base).trim()
}

fn is_secret_type_info(info: &IrTypeInfo) -> bool {
    info.is_secret || strip_type_base_name(&info.name) == "Secret"
}

fn is_secret_type_id(module: &UpqModule, ty_id: TypeId) -> bool {
    module.type_by_id(ty_id).is_some_and(is_secret_type_info)
}

fn is_exported_sig(sig: &IrFnSig) -> bool {
    BuiltinIntrinsic::from_name(&sig.name).is_none() && !sig.name.starts_with("__gift_")
}

fn prepare_bindings<'a>(
    module: &'a UpqModule,
    spec: &TargetSpec,
    extra_reserved: Option<&str>,
) -> PreparedBindings<'a> {
    let mod_clean = sanitize_doc_inline(module_display_name(module), spec);
    let mut used_types: Vec<String> = spec
        .reserved_types
        .iter()
        .map(|&s| String::from(s))
        .collect();
    if let Some(extra) = extra_reserved {
        used_types.push(String::from(extra));
    }

    let (mut records, mut type_name_map) = (Vec::new(), Vec::new());
    let (mut has_secret_opaque, mut has_fixed_decimal, mut has_unit_enum) = (false, false, false);
    for info in &module.types {
        if PRIM_IDS.contains(&info.id) {
            continue;
        }
        let ident = dedup_ident(
            sanitize_ident(&info.name, &spec.type_ident),
            &format!("{}{}", spec.dedup_prefixes[0], info.id.raw()),
            spec.dedup_sep,
            &mut used_types,
        );
        let kind = classify_type(module, info);
        match &kind {
            TypeKind::SecretOpaque => has_secret_opaque = true,
            TypeKind::FixedDecimal => has_fixed_decimal = true,
            TypeKind::SumEnum {
                is_unit_only: true, ..
            } => has_unit_enum = true,
            TypeKind::TypedRecord { fields, .. }
                if fields.iter().all(|(_, ty)| is_secret_type_id(module, *ty)) =>
            {
                has_secret_opaque = true;
            }
            _ => {}
        }
        type_name_map.push((info.id, ident.clone()));
        records.push(TypeRecord { info, ident, kind });
    }

    let non_builtin_sigs: Vec<&IrFnSig> = module
        .fn_sigs
        .iter()
        .filter(|s| is_exported_sig(s))
        .collect();
    let mut used_fn_names = Vec::with_capacity(non_builtin_sigs.len());
    let fn_names = non_builtin_sigs
        .iter()
        .map(|sig| {
            dedup_ident(
                sanitize_ident(&sig.name, &spec.fn_ident),
                &format!("{}{}", spec.dedup_prefixes[1], sig.fn_def_id),
                spec.dedup_sep,
                &mut used_fn_names,
            )
        })
        .collect();
    let module_contracts = module
        .contracts
        .iter()
        .filter(|c| {
            c.name
                .as_deref()
                .is_none_or(|t| !non_builtin_sigs.iter().any(|s| s.name == t))
        })
        .collect();

    PreparedBindings {
        mod_clean,
        records,
        type_name_map,
        non_builtin_sigs,
        fn_names,
        module_contracts,
        has_secret_opaque,
        has_fixed_decimal,
        has_unit_enum,
    }
}

fn type_for_id(
    module: &UpqModule,
    ty_id: TypeId,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> String {
    if let Some(idx) = PRIM_IDS.iter().position(|&id| id == ty_id) {
        return String::from(spec.prims[idx]);
    }
    if let Some((_, ident)) = type_name_map.iter().find(|(id, _)| *id == ty_id) {
        return ident.clone();
    }
    module.type_by_id(ty_id).map_or_else(
        || String::from(spec.prims[6]),
        |info| sanitize_ident(&info.name, &spec.type_ident),
    )
}

fn format_params(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
    include_self: bool,
) -> String {
    let mut parts = Vec::with_capacity(sig.param_types.len() + usize::from(include_self));
    if include_self {
        parts.push(String::from("self"));
    }
    for (p_idx, &param_ty) in sig.param_types.iter().enumerate() {
        parts.push(format!(
            "arg{p_idx}: {}",
            type_for_id(module, param_ty, type_name_map, spec)
        ));
    }
    parts.join(", ")
}

fn format_return(
    module: &UpqModule,
    sig: &IrFnSig,
    type_name_map: &[(TypeId, String)],
    spec: &TargetSpec,
) -> String {
    let no_unwind = matches!(sig.unwind_tier, UnwindTier::NoUnwind);
    match spec.return_style {
        ReturnStyle::Wrap(pre, suf) => {
            let base = type_for_id(module, sig.ret_type, type_name_map, spec);
            if no_unwind {
                base
            } else {
                format!("{pre}{base}{suf}")
            }
        }
        ReturnStyle::WitClause => match (no_unwind, sig.ret_type == TY_UNIT) {
            (true, true) => String::new(),
            (true, false) => format!(
                " -> {}",
                type_for_id(module, sig.ret_type, type_name_map, spec)
            ),
            (false, true) => String::from(" -> result<_, outcome4>"),
            (false, false) => format!(
                " -> result<{}, outcome4>",
                type_for_id(module, sig.ret_type, type_name_map, spec)
            ),
        },
    }
}

fn fn_doc_meta(
    module: &UpqModule,
    sig: &IrFnSig,
    spec: &TargetSpec,
) -> (String, &'static str, &'static str, String) {
    let effects = if sig.declared_effects.is_empty() {
        String::from("none (pure)")
    } else {
        sig.declared_effects
            .iter()
            .map(|&idx| {
                module
                    .effect_names
                    .get(idx as usize)
                    .map_or_else(|| format!("effect_{idx}"), |s| sanitize_doc_inline(s, spec))
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    (
        sanitize_doc_inline(&sig.name, spec),
        zone_tag_label(sig.zone),
        unwind_tier_label(sig.unwind_tier),
        effects,
    )
}

fn emit_contracts(out: &mut String, prefix: &str, contracts: &[&ContractDef], spec: &TargetSpec) {
    for c in contracts {
        let (kind, expr) = (
            sanitize_doc_inline(&c.kind, spec),
            sanitize_doc_inline(&c.expr_src, spec),
        );
        if let Some(target) = &c.name {
            let _ = writeln!(
                out,
                "{prefix}Contract (`{kind}` on `{}`): `{expr}`",
                sanitize_doc_inline(target, spec)
            );
        } else {
            let _ = writeln!(out, "{prefix}Contract (`{kind}`): `{expr}`");
        }
    }
}

fn collect_fn_contracts<'a>(module: &'a UpqModule, sig: &IrFnSig) -> Vec<&'a ContractDef> {
    module
        .contracts
        .iter()
        .filter(|c| c.name.as_deref() == Some(sig.name.as_str()))
        .collect()
}

fn module_display_name(module: &UpqModule) -> &str {
    let trimmed = module.name.trim();
    if trimmed.is_empty() {
        "gift_module"
    } else {
        trimmed
    }
}

const fn effective_layout(info: &IrTypeInfo) -> (u32, u32) {
    if info.size_bytes == 0 {
        return (1, 1);
    }
    let a = info.align_bytes;
    let align = if a <= 1 {
        1
    } else if a.is_power_of_two() {
        a
    } else if a > (1u32 << 30) {
        1u32 << 30
    } else {
        a.next_power_of_two()
    };
    let mask = align.saturating_sub(1);
    (info.size_bytes.saturating_add(mask) & !mask, align)
}

const fn zone_tag_label(zone: ZoneTag) -> &'static str {
    match zone {
        ZoneTag::ZoneA => "ZoneA",
        ZoneTag::ZoneB => "ZoneB",
        ZoneTag::ZoneC => "ZoneC",
        ZoneTag::PolyZone => "PolyZone",
    }
}

const fn unwind_tier_label(tier: UnwindTier) -> &'static str {
    match tier {
        UnwindTier::NoUnwind => "NoUnwind",
        UnwindTier::TypedErr => "TypedErr",
        UnwindTier::BoundedAbort => "BoundedAbort",
        UnwindTier::HostPanic => "HostPanic",
    }
}

fn sanitize_ident(raw: &str, spec: &IdentSpec) -> String {
    let words = split_ident_words(raw);
    if words.is_empty() {
        return String::from(spec.fallback);
    }
    let mut ident = match spec.case {
        IdentCase::UpperCamel => join_camel(&words, true),
        IdentCase::LowerCamel => join_camel(&words, false),
        IdentCase::Snake => words.join("_"),
        IdentCase::WitKebab => {
            let mut segments: Vec<String> = Vec::with_capacity(words.len());
            for word in words {
                if word.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                    if let Some(prev) = segments.last_mut() {
                        prev.push_str(&word);
                    } else {
                        segments.push(format!("{}{word}", spec.digit_prefix));
                    }
                } else {
                    segments.push(word);
                }
            }
            segments.join("-")
        }
    };
    if !matches!(spec.case, IdentCase::WitKebab)
        && ident.as_bytes().first().is_some_and(u8::is_ascii_digit)
    {
        ident.insert_str(0, spec.digit_prefix);
    }
    if spec.keywords.contains(&ident.as_str()) {
        ident.push_str(spec.kw_suffix);
    }
    ident
}

fn split_ident_words(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let (mut words, mut current) = (Vec::new(), String::new());
    for (idx, &ch) in chars.iter().enumerate() {
        if !ch.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(core::mem::take(&mut current));
            }
            continue;
        }
        if ch.is_ascii_uppercase() && !current.is_empty() {
            let prev = chars[idx - 1];
            let next_lower = chars.get(idx + 1).is_some_and(char::is_ascii_lowercase);
            if prev.is_ascii_lowercase()
                || prev.is_ascii_digit()
                || (prev.is_ascii_uppercase() && next_lower)
            {
                words.push(core::mem::take(&mut current));
            }
        }
        current.push(ch.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    words
}

fn join_camel(words: &[String], upper_first: bool) -> String {
    let mut out = String::new();
    for (idx, word) in words.iter().enumerate() {
        if idx == 0 && !upper_first {
            out.push_str(word);
        } else if let Some(first) = word.chars().next() {
            out.push(first.to_ascii_uppercase());
            out.push_str(&word[first.len_utf8()..]);
        }
    }
    out
}

fn dedup_ident(
    mut cand: String,
    primary_suffix: &str,
    counter_sep: &str,
    used: &mut Vec<String>,
) -> String {
    if used.contains(&cand) {
        cand.push_str(primary_suffix);
        if used.contains(&cand) {
            let stem = cand;
            let mut n = 1u32;
            loop {
                let next = format!("{stem}{counter_sep}{n}");
                if !used.contains(&next) {
                    cand = next;
                    break;
                }
                n += 1;
            }
        }
    }
    used.push(cand.clone());
    cand
}

fn sanitize_doc_inline(raw: &str, spec: &TargetSpec) -> String {
    let collapsed: String = raw
        .chars()
        .map(|ch| match ch {
            '\n' | '\r' | '\t' => ' ',
            '\\' if spec.escape_backslash => '/',
            _ => ch,
        })
        .collect();
    match spec.doc_replace {
        Some((from, to)) => collapsed.replace(from, to),
        None => collapsed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_ty(
        id: u32,
        name: &str,
        flags: (bool, bool, bool),
        layout: (u32, u32, u32),
    ) -> IrTypeInfo {
        IrTypeInfo {
            id: TypeId(id),
            name: String::from(name),
            is_copy: flags.0,
            is_linear: flags.1,
            is_secret: flags.2,
            field_count: layout.0,
            size_bytes: layout.1,
            align_bytes: layout.2,
        }
    }

    fn mk_fn(
        fn_def_id: u64,
        name: &str,
        params: &[TypeId],
        ret_type: TypeId,
        effects: &[u32],
        meta: (ZoneTag, bool, UnwindTier),
    ) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count: u32::try_from(params.len()).unwrap_or(0),
            param_types: params.to_vec(),
            ret_type,
            zone: meta.0,
            forbid_cow_clone: meta.1,
            declared_effects: effects.to_vec(),
            unwind_tier: meta.2,
        }
    }

    fn assert_contains_all(haystack: &str, needles: &[&str]) {
        for &needle in needles {
            assert!(
                haystack.contains(needle),
                "missing expected fragment: {needle}"
            );
        }
    }

    fn assert_contains_none(haystack: &str, forbidden: &[(&str, &str)]) {
        for &(needle, msg) in forbidden {
            assert!(!haystack.contains(needle), "{msg}");
        }
    }

    fn assert_sample_target(
        out: &str,
        comment: &str,
        expected: &[&str],
        secret_start: &str,
        secret_end: &str,
        forbidden_raw: &str,
    ) {
        assert!(has_balanced_delimiters(out, comment));
        assert_contains_all(out, expected);
        assert!(!out.contains("__gift_print_i64"));
        let secret_block = out
            .split(secret_start)
            .nth(1)
            .unwrap()
            .split(secret_end)
            .next()
            .unwrap();
        assert!(
            !secret_block.contains(forbidden_raw),
            "SecretToken leaked {forbidden_raw}"
        );
    }

    fn sample_module() -> UpqModule {
        let mut module = UpqModule::new("order_book-v2");
        module.intern_default_types();
        module
            .effect_names
            .extend([String::from("net.http"), String::from("clock.mono")]);
        module.types.extend([
            mk_ty(10, "OrderEntry", (true, false, false), (3, 24, 8)),
            mk_ty(11, "SecretToken", (false, true, true), (1, 32, 8)),
            mk_ty(12, "ZeroMarker", (true, false, false), (0, 0, 1)),
        ]);
        module.fn_sigs.extend([
            mk_fn(
                1,
                "submit_order",
                &[TypeId(10), TY_STR],
                TY_U64,
                &[0, 1],
                (ZoneTag::ZoneB, true, UnwindTier::TypedErr),
            ),
            mk_fn(
                2,
                "computeSpread",
                &[TY_F64, TY_F64],
                TY_F64,
                &[],
                (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
            ),
            mk_fn(
                3,
                "reset_book",
                &[],
                TY_UNIT,
                &[0],
                (ZoneTag::ZoneC, false, UnwindTier::HostPanic),
            ),
            mk_fn(
                99,
                "__gift_print_i64",
                &[TY_I64],
                TY_UNIT,
                &[],
                (ZoneTag::ZoneB, false, UnwindTier::NoUnwind),
            ),
        ]);
        module.contracts.extend([
            ContractDef {
                kind: String::from("invariant"),
                name: None,
                expr_src: String::from("bids.len() <= MAX_DEPTH"),
            },
            ContractDef {
                kind: String::from("requires"),
                name: Some(String::from("submit_order")),
                expr_src: String::from("arg0.byte_length == 24"),
            },
        ]);
        module
    }

    fn rich_schema_module() -> UpqModule {
        let mut m = UpqModule::new("payments_sdk");
        m.intern_default_types();
        m.effect_names
            .extend([String::from("ledger.write"), String::from("vault.sign")]);
        const TY_DECIMAL: TypeId = TypeId(20);
        const TY_API_SECRET: TypeId = TypeId(21);
        const TY_SIDE: TypeId = TypeId(22);
        const TY_EVENT: TypeId = TypeId(23);
        const TY_ACCOUNT: TypeId = TypeId(24);
        const TY_ALL_SECRET: TypeId = TypeId(25);
        m.types.extend([
            mk_ty(20, "Decimal", (true, false, false), (2, 16, 8)),
            mk_ty(21, "ApiSecret", (false, true, true), (1, 32, 8)),
            mk_ty(22, "OrderSide", (true, false, false), (2, 4, 4)),
            mk_ty(23, "PaymentEvent", (false, false, false), (4, 24, 8)),
            mk_ty(24, "MerchantAccount", (false, false, false), (4, 48, 8)),
            mk_ty(25, "VaultEnvelope", (false, false, false), (1, 32, 8)),
        ]);
        let field_defs: &[(TypeId, &[(&str, TypeId)])] = &[
            (
                TY_SIDE,
                &[("variant:Buy", TY_UNIT), ("variant:Sell", TY_UNIT)],
            ),
            (
                TY_EVENT,
                &[
                    ("variant:Pending", TY_UNIT),
                    ("variant:Settled", TY_DECIMAL),
                    ("variant:Rejected", TY_STR),
                    ("variant:RotatedKey", TY_API_SECRET),
                ],
            ),
            (
                TY_ACCOUNT,
                &[
                    ("account_id", TY_U64),
                    ("display_name", TY_STR),
                    ("balance", TY_DECIMAL),
                    ("signing_key", TY_API_SECRET),
                ],
            ),
            (TY_ALL_SECRET, &[("master_seed", TY_API_SECRET)]),
        ];
        for &(ty, entries) in field_defs {
            m.type_fields.insert(
                ty.raw(),
                entries.iter().map(|&(n, t)| (String::from(n), t)).collect(),
            );
        }
        m.fn_sigs.extend([
            mk_fn(
                10,
                "settle_payment",
                &[TY_ACCOUNT, TY_SIDE, TY_DECIMAL],
                TY_EVENT,
                &[0],
                (ZoneTag::ZoneB, true, UnwindTier::TypedErr),
            ),
            mk_fn(
                11,
                "quote_fee",
                &[TY_DECIMAL],
                TY_DECIMAL,
                &[],
                (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
            ),
        ]);
        m
    }

    #[test]
    fn deterministic_output_across_all_three_targets() {
        let emitters: [fn(&UpqModule) -> String; 3] =
            [emit_typescript_dts, emit_python_typing, emit_wit_interface];
        for module in [sample_module(), rich_schema_module()] {
            for emit in emitters {
                assert_eq!(emit(&module), emit(&module));
            }
        }
    }

    #[test]
    fn typescript_dts_contains_outcome4_records_adapter_and_exports() {
        assert_sample_target(
            &emit_typescript_dts(&sample_module()),
            "//",
            &[
                "export type Outcome4Tag = \"ok\" | \"fail\" | \"cancel\" | \"halt\";",
                "export type Outcome4<T, E = Outcome4Error> =",
                "declare const GIFT_SECRET_REDACTED: unique symbol;",
                "export interface OrderEntry {",
                "readonly rawBytes: Readonly<Uint8Array>;",
                "export interface SecretToken {",
                "readonly [GIFT_SECRET_REDACTED]: true;",
                "readonly redacted: \"<REDACTED:SECRET>\";",
                "toJSON(): never;",
                "export interface ZeroMarker {",
                "readonly zstSentinel: 0;",
                "export interface OrderBookV2HostAdapter {",
                "submitOrder(arg0: OrderEntry, arg1: string): Outcome4<bigint>;",
                "computeSpread(arg0: number, arg1: number): number;",
                "resetBook(): Outcome4<void>;",
                "export declare function submitOrder(",
                "export declare function computeSpread(",
            ],
            "export interface SecretToken {",
            "}",
            "rawBytes",
        );
    }

    #[test]
    fn python_typing_contains_outcome4_dataclasses_protocol_and_stubs() {
        assert_sample_target(
            &emit_python_typing(&sample_module()),
            "#",
            &[
                "from __future__ import annotations",
                "Outcome4Tag = Literal[\"ok\", \"fail\", \"cancel\", \"halt\"]",
                "class Outcome4Error(TypedDict):",
                "@dataclass(frozen=True)",
                "Outcome4 = OutcomeOk[T] | OutcomeFail[E] | OutcomeCancel | OutcomeHalt",
                "class OrderEntry:",
                "@dataclass(frozen=True, repr=False, eq=False)",
                "class SecretToken:",
                "def to_public_dict(self) -> NoReturn:",
                "raise PermissionError(",
                "class ZeroMarker:",
                "zst_sentinel: int = 0",
                "class OrderBookV2HostAdapter(Protocol):",
                "def submit_order(self, arg0: OrderEntry, arg1: str) -> Outcome4[int, Outcome4Error]:",
                "def compute_spread(arg0: float, arg1: float) -> float:",
                "def reset_book() -> Outcome4[None, Outcome4Error]:",
            ],
            "class SecretToken:",
            "class ZeroMarker:",
            "raw_bytes",
        );
    }

    #[test]
    fn wit_interface_contains_package_types_outcome4_records_and_world() {
        assert_sample_target(
            &emit_wit_interface(&sample_module()),
            "//",
            &[
                "package gift:order-book-v2@0.2.0;",
                "interface types {",
                "record outcome4-error {",
                "variant outcome4 {",
                "record order-entry {",
                "record secret-token {",
                "redacted-handle: u64,",
                "record zero-marker {",
                "zst-sentinel: u8,",
                "world order-book-v2-world {",
                "use types.{outcome4, order-entry, secret-token, zero-marker};",
                "export submit-order: func(arg0: order-entry, arg1: string) -> result<u64, outcome4>;",
                "export compute-spread: func(arg0: f64, arg1: f64) -> f64;",
                "export reset-book: func() -> result<_, outcome4>;",
            ],
            "record secret-token {",
            "}",
            "raw-bytes",
        );
    }

    #[test]
    fn multi_type_schema_maps_structs_enums_decimal_and_redacts_secrets_across_ts_py_wit() {
        let m = rich_schema_module();
        type CheckedFn = fn(&UpqModule) -> Result<String, Vec<SecretRedactionViolation>>;
        let cases: &[(CheckedFn, &str, &[&str], &[(&str, &str)])] = &[
            (
                emit_typescript_dts_checked,
                "//",
                &[
                    "export interface Decimal {",
                    "readonly value: string;",
                    "readonly scale: number;",
                    "export type OrderSide = \"Buy\" | \"Sell\";",
                    "export type PaymentEvent =",
                    "| { readonly tag: \"Pending\" }",
                    "| { readonly tag: \"Settled\"; readonly value: Decimal }",
                    "| { readonly tag: \"Rejected\"; readonly value: string }",
                    "| { readonly tag: \"RotatedKey\"; readonly redacted: \"<REDACTED:SECRET>\" }",
                    "export interface MerchantAccount {",
                    "readonly accountId: bigint;",
                    "readonly displayName: string;",
                    "readonly balance: Decimal;",
                    "REDACTED: Secret field `signing_key` omitted from public TS/JSON DTO (fail-closed).",
                    "export interface VaultEnvelope {",
                    "settlePayment(arg0: MerchantAccount, arg1: OrderSide, arg2: Decimal): Outcome4<PaymentEvent>;",
                    "quoteFee(arg0: Decimal): Decimal;",
                ],
                &[
                    (
                        "readonly signingKey:",
                        "Secret field leaked into TS interface",
                    ),
                    (
                        "readonly masterSeed:",
                        "All-secret struct leaked field in TS",
                    ),
                    (
                        "readonly value: ApiSecret",
                        "Secret variant payload leaked in TS",
                    ),
                ],
            ),
            (
                emit_python_typing_checked,
                "#",
                &[
                    "from decimal import Decimal as PyDecimal",
                    "from enum import Enum",
                    "class DecimalDto(TypedDict):",
                    "def to_decimal(self) -> PyDecimal:",
                    "class OrderSide(str, Enum):",
                    "BUY = \"Buy\"",
                    "SELL = \"Sell\"",
                    "class PaymentEventPending:",
                    "class PaymentEventSettled:",
                    "value: Decimal",
                    "class PaymentEventRotatedKey:",
                    "PaymentEvent = PaymentEventPending | PaymentEventSettled | PaymentEventRejected | PaymentEventRotatedKey",
                    "class MerchantAccountDto(TypedDict):",
                    "account_id: int",
                    "display_name: str",
                    "balance: Decimal",
                    "REDACTED: Secret field `signing_key` omitted from public Python/JSON DTO (fail-closed).",
                    "def to_public_dict(self) -> MerchantAccountDto:",
                    "def settle_payment(self, arg0: MerchantAccount, arg1: OrderSide, arg2: Decimal) -> Outcome4[PaymentEvent, Outcome4Error]:",
                    "def quote_fee(arg0: Decimal) -> Decimal:",
                ],
                &[
                    (
                        "signing_key: ApiSecret",
                        "Secret field leaked into Python DTO",
                    ),
                    (
                        "master_seed: ApiSecret",
                        "All-secret struct leaked into Python DTO",
                    ),
                    (
                        "value: ApiSecret",
                        "Secret variant payload leaked in Python",
                    ),
                ],
            ),
            (
                emit_wit_interface_checked,
                "//",
                &[
                    "record decimal {",
                    "value: string,",
                    "scale: u8,",
                    "enum order-side {",
                    "buy,",
                    "sell,",
                    "variant payment-event {",
                    "pending,",
                    "settled(decimal),",
                    "rejected(string),",
                    "rotated-key(u64),",
                    "record merchant-account {",
                    "account-id: u64,",
                    "display-name: string,",
                    "balance: decimal,",
                    "REDACTED: Secret field `signing_key` omitted from WIT FFI boundary (fail-closed).",
                    "record vault-envelope {",
                    "export settle-payment: func(arg0: merchant-account, arg1: order-side, arg2: decimal) -> result<payment-event, outcome4>;",
                    "export quote-fee: func(arg0: decimal) -> decimal;",
                ],
                &[
                    (
                        "signing-key: api-secret",
                        "Secret field leaked into WIT record",
                    ),
                    (
                        "master-seed: api-secret",
                        "All-secret struct leaked into WIT record",
                    ),
                    (
                        "rotated-key(api-secret)",
                        "Secret variant payload leaked into WIT",
                    ),
                ],
            ),
        ];
        for &(emit, comment, expected, forbidden) in cases {
            let out = emit(&m).expect("no secret return");
            assert!(has_balanced_delimiters(&out, comment));
            assert_contains_all(&out, expected);
            assert_contains_none(&out, forbidden);
        }
    }

    #[test]
    fn fail_closed_checked_emitters_reject_secret_returning_exports() {
        let mut m = rich_schema_module();
        m.fn_sigs.push(mk_fn(
            99,
            "export_raw_secret",
            &[],
            TypeId(21),
            &[1],
            (ZoneTag::ZoneC, false, UnwindTier::TypedErr),
        ));
        let audit = audit_polyglot_secret_boundary(&m);
        for (kind, owner) in [
            ("secret_return", "export_raw_secret"),
            ("secret_field_redacted", "MerchantAccount"),
            ("secret_variant_redacted", "PaymentEvent"),
        ] {
            assert!(audit.iter().any(|v| v.kind == kind && v.owner == owner));
        }
        assert!(emit_typescript_dts_checked(&m).is_err());
        assert!(emit_python_typing_checked(&m).is_err());
        assert!(emit_wit_interface_checked(&m).is_err());
    }

    #[test]
    fn identifier_sanitization_handles_casing_digits_and_keywords() {
        let cases: &[(fn(&str) -> String, &[(&str, &str)])] = &[
            (
                sanitize_ts_type_ident,
                &[
                    ("HTTPServer", "HttpServer"),
                    ("123_order", "Gift123Order"),
                    ("interface", "Interface"),
                    ("", "GiftType"),
                ],
            ),
            (
                sanitize_ts_camel_ident,
                &[
                    ("HTTPServer", "httpServer"),
                    ("submit_order", "submitOrder"),
                    ("class", "classFn"),
                    ("42_run", "fn42Run"),
                ],
            ),
            (
                sanitize_py_type_ident,
                &[("order-entry", "OrderEntry"), ("None", "NoneType")],
            ),
            (
                sanitize_py_snake_ident,
                &[
                    ("computeSpread", "compute_spread"),
                    ("async", "async_fn"),
                    ("9_lives", "fn_9_lives"),
                ],
            ),
            (
                sanitize_wit_kebab_ident,
                &[
                    ("HTTPServer", "http-server"),
                    ("order_2_book", "order2-book"),
                    ("123_start", "g123-start"),
                    ("record", "record-item"),
                    ("!!!", "gift-item"),
                ],
            ),
        ];
        for &(f, pairs) in cases {
            for &(raw, expected) in pairs {
                assert_eq!(f(raw), expected);
            }
        }
    }

    #[test]
    fn deduplicates_colliding_names_and_handles_empty_module() {
        let mut module = UpqModule::new("");
        module.intern_default_types();
        module.types.extend([
            mk_ty(20, "user_data", (true, false, false), (1, 8, 8)),
            mk_ty(21, "user-data", (true, false, false), (2, 16, 8)),
        ]);
        module.fn_sigs.extend([
            mk_fn(
                10,
                "run_step",
                &[],
                TY_BOOL,
                &[],
                (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
            ),
            mk_fn(
                11,
                "runStep",
                &[],
                TY_BOOL,
                &[],
                (ZoneTag::ZoneA, false, UnwindTier::NoUnwind),
            ),
        ]);
        let checks: &[(fn(&UpqModule) -> String, &str, &[&str])] = &[
            (
                emit_typescript_dts,
                "//",
                &[
                    "export interface GiftModuleHostAdapter {",
                    "export interface UserData {",
                    "export interface UserDataT21 {",
                    "runStep(): boolean;",
                    "runStepFn11(): boolean;",
                ],
            ),
            (
                emit_python_typing,
                "#",
                &[
                    "class GiftModuleHostAdapter(Protocol):",
                    "class UserData:",
                    "class UserDataT21:",
                    "def run_step() -> bool:",
                    "def run_step_11() -> bool:",
                ],
            ),
            (
                emit_wit_interface,
                "//",
                &[
                    "package gift:gift-module@0.2.0;",
                    "record user-data {",
                    "record user-data-t21 {",
                    "export run-step: func() -> bool;",
                    "export run-step-f11: func() -> bool;",
                ],
            ),
        ];
        for &(emit, comment, expected) in checks {
            let out = emit(&module);
            assert!(has_balanced_delimiters(&out, comment));
            assert_contains_all(&out, expected);
        }
    }

    #[test]
    fn delimiter_balance_checker_detects_mismatches() {
        assert!(has_balanced_delimiters(
            "export interface Foo { a: (number[]); }",
            "//"
        ));
        assert!(!has_balanced_delimiters(
            "export interface Foo { a: (number[]; }",
            "//"
        ));
        assert!(has_balanced_delimiters(
            "def f(x: int) -> None:\n    \"\"\"unclosed { ok\"\"\"\n    pass\n",
            "#"
        ));
        assert!(!has_balanced_delimiters(
            "def f(x: int -> None:\n    pass\n",
            "#"
        ));
    }
}
