// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(AUTO-SYNTH-ZERO-BOILERPLATE)

//! Zero-Boilerplate Compiler Auto-Synthesizer for Gift `RecordSchema`.
//!
//! Eliminates mechanical cross-layer boilerplate by synthesizing every
//! downstream representation from a single canonical [`RecordSchema`]:
//!
//!   Rust 2024 struct with redacted `Debug` plus deterministic RFC 8949 CBOR
//!   and canonical JSON codecs that automatically redact `is_secret` fields;
//!
//!   PostgreSQL and SQLite SQL DDL (`CREATE TABLE ...`) with exact length,
//!   `NOT NULL`, and `PRIMARY KEY` constraints;
//!
//!   OpenAPI 3.1 JSON Schema response definitions that strictly omit
//!   `is_secret` fields;
//!
//!   Protobuf v3 message definitions with deterministic field numbering;
//!
//!   Deterministic `Arbitrary` property-test generator functions
//!   (`fn arbitrary_<name>(seed: u64) -> <Name>`);
//!
//!   Zero-downtime additive SQL migrations that emit safe `ALTER TABLE`
//!   statements and reject destructive drops or narrowings with
//!   `E-MIG-DESTRUCTIVE-SQL`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Diagnostic code emitted when a schema evolution violates zero-downtime SQL rules.
pub const ERR_MIG_DESTRUCTIVE_SQL: &str = "E-MIG-DESTRUCTIVE-SQL";

/// Canonical redaction sentinel emitted for `is_secret` fields in codecs and `Debug`.
pub const REDACTED_SENTINEL: &str = "[REDACTED]";

/// Canonical OpenAPI 3.1 / JSON Schema 2020-12 dialect URI.
pub const OPENAPI_31_SCHEMA_URI: &str = "https://json-schema.org/draft/2020-12/schema";

/// Start of the Protobuf v3 reserved internal field number range (inclusive).
const PROTO_RESERVED_START: u32 = 19_000;

/// End of the Protobuf v3 reserved internal field number range (inclusive).
const PROTO_RESERVED_END: u32 = 19_999;

/// Canonical SQL dialect supported by the DDL synthesizer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SqlDialect {
    /// PostgreSQL DDL (`VARCHAR(N)`, `BIGINT`, `TIMESTAMPTZ`, `UUID`, `JSONB`).
    Postgres,
    /// SQLite DDL (`TEXT`, `INTEGER`, `BLOB` with `CHECK (length(...) <= N)`).
    Sqlite,
}

/// Canonical Gift record field type used as the single source of truth across targets.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SchemaType {
    /// Signed 64-bit integer (`i64`).
    Int64,
    /// Unsigned 64-bit integer (`u64`).
    Uint64,
    /// Boolean (`bool`).
    Bool,
    /// UTF-8 text string (`String`).
    String,
    /// Raw byte buffer (`Vec<u8>`).
    Bytes,
    /// UTC timestamp encoded as signed microseconds since Unix epoch (`i64`).
    TimestampMicros,
    /// Canonical 128-bit UUID represented as hyphenated UTF-8 text (`String`).
    Uuid,
    /// Fixed-point decimal scaled by 10^6 (`i64`, zero floating-point representation).
    DecimalMicros,
    /// Homogeneous ordered list (`Vec<T>`).
    List(Box<SchemaType>),
    /// Reference to another named Gift record (`<RecordName>`).
    RecordRef(String),
}

impl SchemaType {
    /// Returns the Rust 2024 type expression for this schema type.
    #[must_use]
    pub fn rust_type(&self) -> String {
        match self {
            Self::Int64 | Self::TimestampMicros | Self::DecimalMicros => String::from("i64"),
            Self::Uint64 => String::from("u64"),
            Self::Bool => String::from("bool"),
            Self::String | Self::Uuid => String::from("String"),
            Self::Bytes => String::from("Vec<u8>"),
            Self::List(inner) => format!("Vec<{}>", inner.rust_type()),
            Self::RecordRef(name) => name.clone(),
        }
    }

    /// Returns the PostgreSQL column type expression, honoring `max_len` when present.
    #[must_use]
    pub fn postgres_type(&self, max_len: Option<usize>) -> String {
        match self {
            Self::Int64 | Self::Uint64 => String::from("BIGINT"),
            Self::Bool => String::from("BOOLEAN"),
            Self::String => match max_len {
                Some(limit) => format!("VARCHAR({limit})"),
                None => String::from("TEXT"),
            },
            Self::Bytes => String::from("BYTEA"),
            Self::TimestampMicros => String::from("TIMESTAMPTZ"),
            Self::Uuid => String::from("UUID"),
            Self::DecimalMicros => String::from("NUMERIC(20, 6)"),
            Self::List(_) | Self::RecordRef(_) => String::from("JSONB"),
        }
    }

    /// Returns the SQLite column affinity type expression.
    #[must_use]
    pub fn sqlite_type(&self) -> &'static str {
        match self {
            Self::Int64
            | Self::Uint64
            | Self::Bool
            | Self::TimestampMicros
            | Self::DecimalMicros => "INTEGER",
            Self::String | Self::Uuid | Self::List(_) | Self::RecordRef(_) => "TEXT",
            Self::Bytes => "BLOB",
        }
    }

    /// Returns the Protobuf v3 field type string (excluding `repeated`/`optional` prefix).
    #[must_use]
    pub fn proto_type(&self) -> String {
        match self {
            Self::Int64 | Self::TimestampMicros | Self::DecimalMicros => String::from("int64"),
            Self::Uint64 => String::from("uint64"),
            Self::Bool => String::from("bool"),
            Self::String | Self::Uuid => String::from("string"),
            Self::Bytes => String::from("bytes"),
            Self::List(inner) => inner.proto_type(),
            Self::RecordRef(name) => name.clone(),
        }
    }

    /// Returns a canonical zero-downtime SQL `DEFAULT` literal for additive `NOT NULL` columns.
    #[must_use]
    pub fn sql_zero_default(&self) -> &'static str {
        match self {
            Self::Int64 | Self::Uint64 | Self::DecimalMicros => "0",
            Self::Bool => "FALSE",
            Self::String => "''",
            Self::Bytes => "'\\x'",
            Self::TimestampMicros => "'1970-01-01T00:00:00Z'",
            Self::Uuid => "'00000000-0000-0000-0000-000000000000'",
            Self::List(_) => "'[]'::jsonb",
            Self::RecordRef(_) => "'{}'::jsonb",
        }
    }

    /// Returns a stable human-readable type label for diagnostics.
    #[must_use]
    pub fn label(&self) -> String {
        match self {
            Self::Int64 => String::from("Int64"),
            Self::Uint64 => String::from("Uint64"),
            Self::Bool => String::from("Bool"),
            Self::String => String::from("String"),
            Self::Bytes => String::from("Bytes"),
            Self::TimestampMicros => String::from("TimestampMicros"),
            Self::Uuid => String::from("Uuid"),
            Self::DecimalMicros => String::from("DecimalMicros"),
            Self::List(inner) => format!("List<{}>", inner.label()),
            Self::RecordRef(name) => format!("RecordRef<{name}>"),
        }
    }

    /// Returns `true` if `self` can be safely widened to `next` without data loss.
    #[must_use]
    pub fn is_safe_widening_to(&self, next: &Self) -> bool {
        if self == next {
            return true;
        }
        matches!((self, next), (Self::Uuid, Self::String))
    }
}

/// Canonical field specification inside a Gift [`RecordSchema`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SchemaField {
    /// Field identifier (snake_case recommended).
    pub name: String,
    /// Canonical Gift field type.
    pub ty: SchemaType,
    /// Whether the field may hold `None` / SQL `NULL`.
    pub nullable: bool,
    /// Whether the field contains sensitive material redacted from codecs and omitted from OpenAPI.
    pub is_secret: bool,
    /// Whether the field participates in the table's `PRIMARY KEY`.
    pub is_primary_key: bool,
    /// Optional upper bound on character or byte length.
    pub max_len: Option<usize>,
}

/// Single canonical Gift record definition driving all synthesized artifacts.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RecordSchema {
    /// PascalCase record name (e.g., `"UserAccount"`).
    pub name: String,
    /// Monotonically increasing schema version (`>= 1`).
    pub version: u32,
    /// Ordered list of fields comprising the record.
    pub fields: Vec<SchemaField>,
}

/// Complete bundle of compiler-synthesized artifacts derived from one [`RecordSchema`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SynthesizedArtifactBundle {
    /// Canonical record name.
    pub schema_name: String,
    /// Canonical schema version.
    pub schema_version: u32,
    /// Rust 2024 struct, redacted `Debug`, and deterministic CBOR + JSON codec implementations.
    pub rust_struct_and_codecs: String,
    /// PostgreSQL `CREATE TABLE` DDL with exact length, `NOT NULL`, and `PRIMARY KEY` constraints.
    pub postgres_ddl: String,
    /// SQLite `CREATE TABLE` DDL with exact length `CHECK`, `NOT NULL`, and `PRIMARY KEY` constraints.
    pub sqlite_ddl: String,
    /// OpenAPI 3.1 JSON Schema response definition (all `is_secret` fields strictly omitted).
    pub openapi_json_schema: String,
    /// Protobuf v3 message definition with deterministic field numbering.
    pub protobuf_v3_definition: String,
    /// Deterministic `Arbitrary` property-test generator (`fn arbitrary_<name>(seed: u64) -> <Name>`).
    pub arbitrary_generator_rust: String,
    /// Names of `is_secret` fields automatically redacted in codecs and omitted from OpenAPI.
    pub redacted_secret_fields: Vec<String>,
    /// Deterministic Protobuf v3 field number assignment keyed by field name.
    pub proto_field_numbers: BTreeMap<String, u32>,
}

/// Validates structural invariants of a [`RecordSchema`] prior to synthesis or migration.
///
/// # Errors
/// Returns a non-empty list of diagnostic strings when the schema name is empty,
/// `version == 0`, no fields are declared, duplicate field names exist, a primary
/// key field is nullable, or `max_len == Some(0)`.
pub fn validate_schema(schema: &RecordSchema) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    if schema.name.trim().is_empty() {
        errors.push(String::from(
            "E-SCHEMA-EMPTY-NAME: RecordSchema.name must not be empty",
        ));
    }
    if schema.version == 0 {
        errors.push(format!(
            "E-SCHEMA-INVALID-VERSION: RecordSchema '{}' version must be >= 1",
            schema.name
        ));
    }
    if schema.fields.is_empty() {
        errors.push(format!(
            "E-SCHEMA-EMPTY-FIELDS: RecordSchema '{}' must declare at least one field",
            schema.name
        ));
    }
    let mut seen = BTreeSet::new();
    for field in &schema.fields {
        if field.name.trim().is_empty() {
            errors.push(format!(
                "E-SCHEMA-EMPTY-FIELD-NAME: RecordSchema '{}' contains an empty field name",
                schema.name
            ));
        }
        if !seen.insert(field.name.as_str()) {
            errors.push(format!(
                "E-SCHEMA-DUPLICATE-FIELD: RecordSchema '{}' declares duplicate field '{}'",
                schema.name, field.name
            ));
        }
        if field.is_primary_key && field.nullable {
            errors.push(format!(
                "E-SCHEMA-NULLABLE-PK: primary key field '{}' on '{}' cannot be nullable",
                field.name, schema.name
            ));
        }
        if field.max_len == Some(0) {
            errors.push(format!(
                "E-SCHEMA-ZERO-MAX-LEN: field '{}' on '{}' has max_len == Some(0)",
                field.name, schema.name
            ));
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Converts a PascalCase or camelCase identifier into deterministic `snake_case`.
#[must_use]
pub fn to_snake_case(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len() + 4);
    for (idx, &ch) in chars.iter().enumerate() {
        if ch.is_ascii_uppercase() {
            if idx > 0 {
                let prev = chars[idx - 1];
                let next_is_lower = chars
                    .get(idx + 1)
                    .is_some_and(|next| next.is_ascii_lowercase());
                if prev != '_'
                    && (prev.is_ascii_lowercase() || prev.is_ascii_digit() || next_is_lower)
                {
                    out.push('_');
                }
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

/// Computes deterministic Protobuf v3 field numbers for all fields in `schema`.
///
/// Numbers start at `1` in canonical field declaration order and automatically
/// skip the Protobuf reserved internal range `19000..=19999`.
#[must_use]
pub fn assign_proto_field_numbers(schema: &RecordSchema) -> BTreeMap<String, u32> {
    let mut map = BTreeMap::new();
    let mut next_num: u32 = 1;
    for field in &schema.fields {
        if (PROTO_RESERVED_START..=PROTO_RESERVED_END).contains(&next_num) {
            next_num = PROTO_RESERVED_END + 1;
        }
        map.insert(field.name.clone(), next_num);
        next_num = next_num.saturating_add(1);
    }
    map
}

/// Synthesizes all compiler-managed artifacts from one canonical [`RecordSchema`].
#[must_use]
pub fn synthesize_all_artifacts(schema: &RecordSchema) -> SynthesizedArtifactBundle {
    let proto_field_numbers = assign_proto_field_numbers(schema);
    let redacted_secret_fields: Vec<String> = schema
        .fields
        .iter()
        .filter(|field| field.is_secret)
        .map(|field| field.name.clone())
        .collect();

    let rust_struct_and_codecs = synthesize_rust_struct_and_codecs(schema);
    let postgres_ddl = synthesize_sql_ddl(schema, SqlDialect::Postgres);
    let sqlite_ddl = synthesize_sql_ddl(schema, SqlDialect::Sqlite);
    let openapi_json_schema = synthesize_openapi_31_schema(schema);
    let protobuf_v3_definition = synthesize_protobuf_v3(schema, &proto_field_numbers);
    let arbitrary_generator_rust = synthesize_arbitrary_generator(schema);

    SynthesizedArtifactBundle {
        schema_name: schema.name.clone(),
        schema_version: schema.version,
        rust_struct_and_codecs,
        postgres_ddl,
        sqlite_ddl,
        openapi_json_schema,
        protobuf_v3_definition,
        arbitrary_generator_rust,
        redacted_secret_fields,
        proto_field_numbers,
    }
}

/// Synthesizes a Rust 2024 struct with redacted `Debug` and deterministic CBOR/JSON codecs.
#[must_use]
pub fn synthesize_rust_struct_and_codecs(schema: &RecordSchema) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// @generated by gift-v1-frontend auto-synthesizer");
    let _ = writeln!(out, "// Source schema: {} v{}", schema.name, schema.version);
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out);
    let _ = writeln!(out, "use std::fmt;");
    let _ = writeln!(out, "use std::fmt::Write as _;");
    let _ = writeln!(out);
    let _ = writeln!(out, "#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]");
    let _ = writeln!(out, "pub struct {} {{", schema.name);
    for field in &schema.fields {
        let base_ty = field.ty.rust_type();
        let full_ty = if field.nullable {
            format!("Option<{base_ty}>")
        } else {
            base_ty
        };
        if field.is_secret {
            let _ = writeln!(
                out,
                "    /// Secret field: automatically redacted in Debug, JSON, and CBOR."
            );
        }
        let _ = writeln!(out, "    pub {}: {},", field.name, full_ty);
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Redacted Debug implementation so secret fields never leak to logs.
    let _ = writeln!(out, "impl fmt::Debug for {} {{", schema.name);
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {{"
    );
    let _ = writeln!(out, "        f.debug_struct(\"{}\")", schema.name);
    for field in &schema.fields {
        if field.is_secret {
            let _ = writeln!(
                out,
                "            .field(\"{}\", &\"{}\")",
                field.name, REDACTED_SENTINEL
            );
        } else {
            let _ = writeln!(
                out,
                "            .field(\"{}\", &self.{})",
                field.name, field.name
            );
        }
    }
    let _ = writeln!(out, "            .finish()");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    // Deterministic codecs (RFC 8949 canonical CBOR + sorted-key JSON, redacting is_secret).
    let mut sorted_by_name: BTreeMap<&str, &SchemaField> = BTreeMap::new();
    for field in &schema.fields {
        sorted_by_name.insert(field.name.as_str(), field);
    }

    // RFC 8949 Section 4.2.1 canonical map key order: byte length ascending, then lexicographic.
    let mut cbor_order: Vec<&SchemaField> = schema.fields.iter().collect();
    cbor_order.sort_by(|a, b| {
        a.name
            .len()
            .cmp(&b.name.len())
            .then_with(|| a.name.cmp(&b.name))
    });

    let _ = writeln!(out, "impl {} {{", schema.name);
    let _ = writeln!(
        out,
        "    /// Canonical schema version stamped by the compiler."
    );
    let _ = writeln!(
        out,
        "    pub const SCHEMA_VERSION: u32 = {};",
        schema.version
    );
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "    /// Encodes this record as canonical sorted-key JSON, redacting `is_secret` fields."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub fn to_json_deterministic(&self) -> String {{");
    let _ = writeln!(out, "        let mut out = String::from(\"{{\");");
    for (idx, (field_name, field)) in sorted_by_name.iter().enumerate() {
        if idx > 0 {
            let _ = writeln!(out, "        out.push(',');");
        }
        let _ = writeln!(out, "        out.push_str(\"\\\"{}\\\":\");", field_name);
        if field.is_secret {
            let _ = writeln!(
                out,
                "        out.push_str(\"\\\"{}\\\"\");",
                REDACTED_SENTINEL
            );
        } else {
            emit_rust_json_field_encoder(&mut out, field);
        }
    }
    let _ = writeln!(out, "        out.push('}}');");
    let _ = writeln!(out, "        out");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "    /// Encodes this record as deterministic RFC 8949 CBOR, redacting `is_secret` fields."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(
        out,
        "    pub fn encode_cbor_deterministic(&self) -> Vec<u8> {{"
    );
    let _ = writeln!(out, "        let mut buf = Vec::new();");
    let _ = writeln!(
        out,
        "        cbor_write_major_len(&mut buf, 5, {});",
        cbor_order.len()
    );
    for field in &cbor_order {
        let _ = writeln!(
            out,
            "        cbor_write_text(&mut buf, \"{}\");",
            field.name
        );
        if field.is_secret {
            let _ = writeln!(
                out,
                "        cbor_write_text(&mut buf, \"{}\");",
                REDACTED_SENTINEL
            );
        } else {
            emit_rust_cbor_field_encoder(&mut out, field);
        }
    }
    let _ = writeln!(out, "        buf");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    emit_rust_codec_helpers(&mut out);
    out
}

/// Synthesizes PostgreSQL or SQLite `CREATE TABLE` DDL from `schema`.
#[must_use]
pub fn synthesize_sql_ddl(schema: &RecordSchema, dialect: SqlDialect) -> String {
    let table_name = to_snake_case(&schema.name);
    let dialect_label = match dialect {
        SqlDialect::Postgres => "PostgreSQL",
        SqlDialect::Sqlite => "SQLite",
    };

    let mut out = String::new();
    let _ = writeln!(
        out,
        "-- gift-schema: {} v{} ({dialect_label})",
        schema.name, schema.version
    );
    let _ = writeln!(out, "CREATE TABLE {table_name} (");

    let mut column_lines: Vec<String> = Vec::with_capacity(schema.fields.len() + 1);
    let mut pk_cols: Vec<&str> = Vec::new();

    for field in &schema.fields {
        if field.is_primary_key {
            pk_cols.push(field.name.as_str());
        }
        let col_type = match dialect {
            SqlDialect::Postgres => field.ty.postgres_type(field.max_len),
            SqlDialect::Sqlite => String::from(field.ty.sqlite_type()),
        };

        let mut line = format!("    {} {}", field.name, col_type);
        if !field.nullable {
            line.push_str(" NOT NULL");
        }
        if let Some(limit) = field.max_len {
            match (dialect, &field.ty) {
                (SqlDialect::Postgres, SchemaType::Bytes) => {
                    let _ = write!(line, " CHECK (octet_length({}) <= {limit})", field.name);
                }
                (SqlDialect::Postgres, SchemaType::String) => {
                    // Already enforced by VARCHAR(limit); add explicit char_length check for clarity.
                    let _ = write!(line, " CHECK (char_length({}) <= {limit})", field.name);
                }
                (SqlDialect::Sqlite, SchemaType::String | SchemaType::Bytes | SchemaType::Uuid) => {
                    let _ = write!(line, " CHECK (length({}) <= {limit})", field.name);
                }
                _ => {}
            }
        }
        column_lines.push(line);
    }

    if !pk_cols.is_empty() {
        column_lines.push(format!("    PRIMARY KEY ({})", pk_cols.join(", ")));
    }

    for (idx, line) in column_lines.iter().enumerate() {
        if idx + 1 < column_lines.len() {
            let _ = writeln!(out, "{line},");
        } else {
            let _ = writeln!(out, "{line}");
        }
    }
    let _ = writeln!(out, ");");
    out
}

/// Synthesizes an OpenAPI 3.1 JSON Schema response object, omitting all `is_secret` fields.
#[must_use]
pub fn synthesize_openapi_31_schema(schema: &RecordSchema) -> String {
    let mut public_props: BTreeMap<&str, &SchemaField> = BTreeMap::new();
    let mut required_fields: BTreeSet<&str> = BTreeSet::new();
    let mut omitted_secret_count: usize = 0;

    for field in &schema.fields {
        if field.is_secret {
            omitted_secret_count += 1;
            continue;
        }
        public_props.insert(field.name.as_str(), field);
        if !field.nullable {
            required_fields.insert(field.name.as_str());
        }
    }

    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(
        out,
        "  \"$schema\": \"{}\",",
        escape_json_string(OPENAPI_31_SCHEMA_URI)
    );
    let _ = writeln!(
        out,
        "  \"title\": \"{}\",",
        escape_json_string(&schema.name)
    );
    let _ = writeln!(out, "  \"type\": \"object\",");
    let _ = writeln!(out, "  \"x-gift-version\": {},", schema.version);
    let _ = writeln!(
        out,
        "  \"x-gift-omitted-secret-fields\": {omitted_secret_count},"
    );
    let _ = writeln!(out, "  \"additionalProperties\": false,");

    // Properties
    let _ = writeln!(out, "  \"properties\": {{");
    let prop_total = public_props.len();
    for (idx, (name, field)) in public_props.iter().enumerate() {
        let comma = if idx + 1 < prop_total { "," } else { "" };
        let prop_json = format_openapi_property(&field.ty, field.nullable, field.max_len);
        let _ = writeln!(
            out,
            "    \"{}\": {prop_json}{comma}",
            escape_json_string(name)
        );
    }
    let _ = writeln!(out, "  }},");

    // Required array
    let req_items: Vec<String> = required_fields
        .iter()
        .map(|name| format!("\"{}\"", escape_json_string(name)))
        .collect();
    let _ = writeln!(out, "  \"required\": [{}]", req_items.join(", "));
    let _ = writeln!(out, "}}");
    out
}

/// Synthesizes a Protobuf v3 message definition with deterministic field numbering.
#[must_use]
pub fn synthesize_protobuf_v3(
    schema: &RecordSchema,
    field_numbers: &BTreeMap<String, u32>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "syntax = \"proto3\";");
    let _ = writeln!(out);
    let _ = writeln!(out, "package gift.schema.v{};", schema.version);
    let _ = writeln!(out);
    let _ = writeln!(out, "message {} {{", schema.name);
    for field in &schema.fields {
        let num = field_numbers.get(field.name.as_str()).copied().unwrap_or(1);
        let proto_ty = field.ty.proto_type();
        let qualifier = match &field.ty {
            SchemaType::List(_) => "repeated ",
            _ if field.nullable => "optional ",
            _ => "",
        };
        let secret_note = if field.is_secret {
            " // [gift:secret]"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "  {qualifier}{proto_ty} {} = {num};{secret_note}",
            field.name
        );
    }
    let _ = writeln!(out, "}}");
    out
}

/// Synthesizes a deterministic `Arbitrary` property-test generator function for `schema`.
#[must_use]
pub fn synthesize_arbitrary_generator(schema: &RecordSchema) -> String {
    let fn_suffix = to_snake_case(&schema.name);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "/// Deterministic property-test generator for `{}` v{}.",
        schema.name, schema.version
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(
        out,
        "pub fn arbitrary_{fn_suffix}(seed: u64) -> {} {{",
        schema.name
    );
    let _ = writeln!(out, "    let mut state = seed ^ 0x9E37_79B9_7F4A_7C15_u64;");
    let _ = writeln!(out, "    {} {{", schema.name);
    for field in &schema.fields {
        let expr = emit_arbitrary_value_expr(&field.ty, field.max_len);
        if field.nullable {
            let _ = writeln!(
                out,
                "        {}: if (splitmix64_next(&mut state) & 1) == 0 {{ None }} else {{ Some({expr}) }},",
                field.name
            );
        } else {
            let _ = writeln!(out, "        {}: {expr},", field.name);
        }
    }
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn splitmix64_next(state: &mut u64) -> u64 {{");
    let _ = writeln!(
        out,
        "    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15_u64);"
    );
    let _ = writeln!(out, "    let mut z = *state;");
    let _ = writeln!(
        out,
        "    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9_u64);"
    );
    let _ = writeln!(
        out,
        "    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB_u64);"
    );
    let _ = writeln!(out, "    z ^ (z >> 31)");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "fn arb_ascii_string(state: &mut u64, max_len: usize) -> String {{"
    );
    let _ = writeln!(out, "    let cap = max_len.max(1);");
    let _ = writeln!(
        out,
        "    let len = (usize::try_from(splitmix64_next(state)).unwrap_or(0) % cap) + 1;"
    );
    let _ = writeln!(out, "    let mut s = String::with_capacity(len);");
    let _ = writeln!(out, "    for _ in 0..len {{");
    let _ = writeln!(
        out,
        "        let offset = u8::try_from(splitmix64_next(state) % 26).unwrap_or(0);"
    );
    let _ = writeln!(out, "        s.push(char::from(b'a' + offset));");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    s");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "fn arb_bytes(state: &mut u64, max_len: usize) -> Vec<u8> {{"
    );
    let _ = writeln!(out, "    let cap = max_len.max(1);");
    let _ = writeln!(
        out,
        "    let len = (usize::try_from(splitmix64_next(state)).unwrap_or(0) % cap) + 1;"
    );
    let _ = writeln!(out, "    let mut buf = Vec::with_capacity(len);");
    let _ = writeln!(out, "    for _ in 0..len {{");
    let _ = writeln!(
        out,
        "        buf.push((splitmix64_next(state) & 0xFF) as u8);"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    buf");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn arb_uuid(state: &mut u64) -> String {{");
    let _ = writeln!(out, "    let hi = splitmix64_next(state);");
    let _ = writeln!(out, "    let lo = splitmix64_next(state);");
    let _ = writeln!(
        out,
        "    format!(\"{{:08x}}-{{:04x}}-4{{:03x}}-8{{:03x}}-{{:012x}}\", (hi >> 32) as u32, ((hi >> 16) & 0xFFFF) as u16, (hi & 0x0FFF) as u16, ((lo >> 48) & 0x0FFF) as u16, lo & 0xFFFF_FFFF_FFFF_u64)"
    );
    let _ = writeln!(out, "}}");
    out
}

/// Synthesizes a zero-downtime additive SQL migration from `prev` to `next`.
///
/// Emits safe additive `ALTER TABLE` statements (new columns, nullability
/// relaxation, and length/type widening). Rejects destructive column drops,
/// primary key mutations, type narrowing/incompatible changes, nullability
/// tightening (`NULL -> NOT NULL`), `max_len` narrowing, table renames, and
/// non-monotonic version transitions with [`ERR_MIG_DESTRUCTIVE_SQL`].
///
/// # Errors
/// Returns `Err(Vec<String>)` containing every `E-MIG-DESTRUCTIVE-SQL`
/// diagnostic detected between `prev` and `next`.
pub fn synthesize_zero_downtime_sql_migration(
    prev: &RecordSchema,
    next: &RecordSchema,
) -> Result<String, Vec<String>> {
    let mut errors = Vec::new();
    let table_name = to_snake_case(&prev.name);

    if prev.name != next.name {
        errors.push(format!(
            "{ERR_MIG_DESTRUCTIVE_SQL}: destructive table rename from '{}' to '{}'",
            prev.name, next.name
        ));
    }
    if next.version <= prev.version {
        errors.push(format!(
            "{ERR_MIG_DESTRUCTIVE_SQL}: schema version must strictly increase on '{}' (prev v{} -> next v{})",
            prev.name, prev.version, next.version
        ));
    }

    let mut prev_map: BTreeMap<&str, &SchemaField> = BTreeMap::new();
    for field in &prev.fields {
        prev_map.insert(field.name.as_str(), field);
    }

    let mut next_map: BTreeMap<&str, &SchemaField> = BTreeMap::new();
    for field in &next.fields {
        next_map.insert(field.name.as_str(), field);
    }

    let mut statements: Vec<String> = Vec::new();

    // 1. Verify every existing column in `prev` is preserved without narrowing.
    for (col_name, prev_field) in &prev_map {
        let Some(next_field) = next_map.get(col_name) else {
            errors.push(format!(
                "{ERR_MIG_DESTRUCTIVE_SQL}: destructive column drop '{col_name}' on table '{table_name}'"
            ));
            continue;
        };

        if prev_field.is_primary_key != next_field.is_primary_key {
            errors.push(format!(
                "{ERR_MIG_DESTRUCTIVE_SQL}: destructive primary key mutation on column '{col_name}' of table '{table_name}'"
            ));
        }

        if !prev_field.ty.is_safe_widening_to(&next_field.ty) {
            errors.push(format!(
                "{ERR_MIG_DESTRUCTIVE_SQL}: destructive type change on column '{col_name}' of table '{table_name}' ({} -> {})",
                prev_field.ty.label(),
                next_field.ty.label()
            ));
        } else if prev_field.ty != next_field.ty {
            let widened_ty = next_field.ty.postgres_type(next_field.max_len);
            statements.push(format!(
                "ALTER TABLE {table_name} ALTER COLUMN {col_name} TYPE {widened_ty};"
            ));
        }

        // Nullability check: NULL -> NOT NULL is destructive; NOT NULL -> NULL is safe widening.
        if prev_field.nullable && !next_field.nullable {
            errors.push(format!(
                "{ERR_MIG_DESTRUCTIVE_SQL}: destructive nullability narrowing (NULL -> NOT NULL) on column '{col_name}' of table '{table_name}'"
            ));
        } else if !prev_field.nullable && next_field.nullable {
            statements.push(format!(
                "ALTER TABLE {table_name} ALTER COLUMN {col_name} DROP NOT NULL;"
            ));
        }

        // Length check: unbounded -> bounded or larger -> smaller is destructive.
        match (prev_field.max_len, next_field.max_len) {
            (None, Some(new_limit)) => {
                errors.push(format!(
                    "{ERR_MIG_DESTRUCTIVE_SQL}: destructive max_len narrowing (unbounded -> {new_limit}) on column '{col_name}' of table '{table_name}'"
                ));
            }
            (Some(old_limit), Some(new_limit)) if new_limit < old_limit => {
                errors.push(format!(
                    "{ERR_MIG_DESTRUCTIVE_SQL}: destructive max_len narrowing ({old_limit} -> {new_limit}) on column '{col_name}' of table '{table_name}'"
                ));
            }
            (Some(old_limit), Some(new_limit))
                if new_limit > old_limit && prev_field.ty == next_field.ty =>
            {
                if matches!(next_field.ty, SchemaType::String) {
                    statements.push(format!(
                        "ALTER TABLE {table_name} ALTER COLUMN {col_name} TYPE VARCHAR({new_limit});"
                    ));
                }
            }
            (Some(_), None) if prev_field.ty == next_field.ty => {
                if matches!(next_field.ty, SchemaType::String) {
                    statements.push(format!(
                        "ALTER TABLE {table_name} ALTER COLUMN {col_name} TYPE TEXT;"
                    ));
                }
            }
            _ => {}
        }
    }

    // 2. Emit additive ALTER TABLE statements for newly added columns in `next`.
    for field in &next.fields {
        if prev_map.contains_key(field.name.as_str()) {
            continue;
        }
        if field.is_primary_key {
            errors.push(format!(
                "{ERR_MIG_DESTRUCTIVE_SQL}: cannot add new primary key column '{}' in zero-downtime migration on table '{table_name}'",
                field.name
            ));
            continue;
        }
        let col_type = field.ty.postgres_type(field.max_len);
        if field.nullable {
            statements.push(format!(
                "ALTER TABLE {table_name} ADD COLUMN {} {col_type};",
                field.name
            ));
        } else {
            let default_lit = field.ty.sql_zero_default();
            statements.push(format!(
                "ALTER TABLE {table_name} ADD COLUMN {} {col_type} NOT NULL DEFAULT {default_lit};",
                field.name
            ));
        }
    }

    if !errors.is_empty() {
        return Err(errors);
    }

    let mut sql = String::new();
    let _ = writeln!(
        sql,
        "-- Zero-downtime additive SQL migration: {} v{} -> v{}",
        prev.name, prev.version, next.version
    );
    let _ = writeln!(sql, "BEGIN;");
    if statements.is_empty() {
        let _ = writeln!(
            sql,
            "-- No DDL changes required for metadata-only version bump."
        );
    } else {
        for stmt in &statements {
            let _ = writeln!(sql, "{stmt}");
        }
    }
    let _ = writeln!(sql, "COMMIT;");
    Ok(sql)
}

fn emit_rust_json_field_encoder(out: &mut String, field: &SchemaField) {
    let access = format!("self.{}", field.name);
    if field.nullable {
        let _ = writeln!(out, "        match &{access} {{");
        let _ = writeln!(out, "            None => out.push_str(\"null\"),");
        let _ = writeln!(out, "            Some(v) => {{");
        emit_rust_json_value_expr(out, &field.ty, "v", "                ");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
    } else {
        let _ = writeln!(out, "        let v = &{access};");
        emit_rust_json_value_expr(out, &field.ty, "v", "        ");
    }
}

fn emit_rust_json_value_expr(out: &mut String, ty: &SchemaType, var: &str, indent: &str) {
    match ty {
        SchemaType::Int64
        | SchemaType::Uint64
        | SchemaType::TimestampMicros
        | SchemaType::DecimalMicros => {
            let _ = writeln!(out, "{indent}let _ = write!(out, \"{{}}\", {var});");
        }
        SchemaType::Bool => {
            let _ = writeln!(
                out,
                "{indent}out.push_str(if *{var} {{ \"true\" }} else {{ \"false\" }});"
            );
        }
        SchemaType::String | SchemaType::Uuid => {
            let _ = writeln!(out, "{indent}json_write_escaped(&mut out, {var});");
        }
        SchemaType::Bytes => {
            let _ = writeln!(out, "{indent}json_write_hex_bytes(&mut out, {var});");
        }
        SchemaType::List(inner) => {
            let _ = writeln!(out, "{indent}out.push('[');");
            let _ = writeln!(out, "{indent}for (i, item) in {var}.iter().enumerate() {{");
            let _ = writeln!(out, "{indent}    if i > 0 {{ out.push(','); }}");
            let inner_indent = format!("{indent}    ");
            emit_rust_json_value_expr(out, inner, "item", &inner_indent);
            let _ = writeln!(out, "{indent}}}");
            let _ = writeln!(out, "{indent}out.push(']');");
        }
        SchemaType::RecordRef(_) => {
            let _ = writeln!(out, "{indent}out.push_str(&{var}.to_json_deterministic());");
        }
    }
}

fn emit_rust_cbor_field_encoder(out: &mut String, field: &SchemaField) {
    let access = format!("self.{}", field.name);
    if field.nullable {
        let _ = writeln!(out, "        match &{access} {{");
        let _ = writeln!(out, "            None => buf.push(0xF6_u8),");
        let _ = writeln!(out, "            Some(v) => {{");
        emit_rust_cbor_value_expr(out, &field.ty, "v", "                ");
        let _ = writeln!(out, "            }}");
        let _ = writeln!(out, "        }}");
    } else {
        let _ = writeln!(out, "        let v = &{access};");
        emit_rust_cbor_value_expr(out, &field.ty, "v", "        ");
    }
}

fn emit_rust_cbor_value_expr(out: &mut String, ty: &SchemaType, var: &str, indent: &str) {
    match ty {
        SchemaType::Int64 | SchemaType::TimestampMicros | SchemaType::DecimalMicros => {
            let _ = writeln!(out, "{indent}cbor_write_i64(&mut buf, *{var});");
        }
        SchemaType::Uint64 => {
            let _ = writeln!(out, "{indent}cbor_write_major_len(&mut buf, 0, *{var});");
        }
        SchemaType::Bool => {
            let _ = writeln!(
                out,
                "{indent}buf.push(if *{var} {{ 0xF5_u8 }} else {{ 0xF4_u8 }});"
            );
        }
        SchemaType::String | SchemaType::Uuid => {
            let _ = writeln!(out, "{indent}cbor_write_text(&mut buf, {var});");
        }
        SchemaType::Bytes => {
            let _ = writeln!(out, "{indent}cbor_write_bytes(&mut buf, {var});");
        }
        SchemaType::List(inner) => {
            let _ = writeln!(
                out,
                "{indent}cbor_write_major_len(&mut buf, 4, {var}.len() as u64);"
            );
            let _ = writeln!(out, "{indent}for item in {var} {{");
            let inner_indent = format!("{indent}    ");
            emit_rust_cbor_value_expr(out, inner, "item", &inner_indent);
            let _ = writeln!(out, "{indent}}}");
        }
        SchemaType::RecordRef(_) => {
            let _ = writeln!(
                out,
                "{indent}buf.extend_from_slice(&{var}.encode_cbor_deterministic());"
            );
        }
    }
}

fn emit_rust_codec_helpers(out: &mut String) {
    let _ = writeln!(
        out,
        "fn json_write_escaped(out: &mut String, value: &str) {{"
    );
    let _ = writeln!(out, "    out.push('\"');");
    let _ = writeln!(out, "    for ch in value.chars() {{");
    let _ = writeln!(out, "        match ch {{");
    let _ = writeln!(out, "            '\"' => out.push_str(\"\\\\\\\"\"),");
    let _ = writeln!(out, "            '\\\\' => out.push_str(\"\\\\\\\\\"),");
    let _ = writeln!(out, "            '\\n' => out.push_str(\"\\\\n\"),");
    let _ = writeln!(out, "            '\\r' => out.push_str(\"\\\\r\"),");
    let _ = writeln!(out, "            '\\t' => out.push_str(\"\\\\t\"),");
    let _ = writeln!(out, "            c => out.push(c),");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    out.push('\"');");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "fn json_write_hex_bytes(out: &mut String, bytes: &[u8]) {{"
    );
    let _ = writeln!(out, "    out.push('\"');");
    let _ = writeln!(out, "    for byte in bytes {{");
    let _ = writeln!(out, "        let _ = write!(out, \"{{byte:02x}}\");");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    out.push('\"');");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "fn cbor_write_major_len(buf: &mut Vec<u8>, major: u8, val: u64) {{"
    );
    let _ = writeln!(out, "    let prefix = major << 5;");
    let _ = writeln!(out, "    if val < 24 {{");
    let _ = writeln!(out, "        buf.push(prefix | (val as u8));");
    let _ = writeln!(out, "    }} else if val <= u64::from(u8::MAX) {{");
    let _ = writeln!(out, "        buf.push(prefix | 24);");
    let _ = writeln!(out, "        buf.push(val as u8);");
    let _ = writeln!(out, "    }} else if val <= u64::from(u16::MAX) {{");
    let _ = writeln!(out, "        buf.push(prefix | 25);");
    let _ = writeln!(
        out,
        "        buf.extend_from_slice(&(val as u16).to_be_bytes());"
    );
    let _ = writeln!(out, "    }} else if val <= u64::from(u32::MAX) {{");
    let _ = writeln!(out, "        buf.push(prefix | 26);");
    let _ = writeln!(
        out,
        "        buf.extend_from_slice(&(val as u32).to_be_bytes());"
    );
    let _ = writeln!(out, "    }} else {{");
    let _ = writeln!(out, "        buf.push(prefix | 27);");
    let _ = writeln!(out, "        buf.extend_from_slice(&val.to_be_bytes());");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn cbor_write_i64(buf: &mut Vec<u8>, val: i64) {{");
    let _ = writeln!(out, "    if val >= 0 {{");
    let _ = writeln!(out, "        cbor_write_major_len(buf, 0, val as u64);");
    let _ = writeln!(out, "    }} else {{");
    let _ = writeln!(
        out,
        "        cbor_write_major_len(buf, 1, (-1_i64 - val) as u64);"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "fn cbor_write_text(buf: &mut Vec<u8>, text: &str) {{");
    let _ = writeln!(out, "    cbor_write_major_len(buf, 3, text.len() as u64);");
    let _ = writeln!(out, "    buf.extend_from_slice(text.as_bytes());");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "fn cbor_write_bytes(buf: &mut Vec<u8>, bytes: &[u8]) {{"
    );
    let _ = writeln!(out, "    cbor_write_major_len(buf, 2, bytes.len() as u64);");
    let _ = writeln!(out, "    buf.extend_from_slice(bytes);");
    let _ = writeln!(out, "}}");
}

fn format_openapi_property(ty: &SchemaType, nullable: bool, max_len: Option<usize>) -> String {
    let type_token = |base: &str| -> String {
        if nullable {
            format!("[\"{base}\", \"null\"]")
        } else {
            format!("\"{base}\"")
        }
    };

    match ty {
        SchemaType::Int64 | SchemaType::TimestampMicros | SchemaType::DecimalMicros => {
            let mut parts = vec![format!("\"type\": {}", type_token("integer"))];
            parts.push(String::from("\"format\": \"int64\""));
            format!("{{ {} }}", parts.join(", "))
        }
        SchemaType::Uint64 => {
            let mut parts = vec![format!("\"type\": {}", type_token("integer"))];
            parts.push(String::from("\"minimum\": 0"));
            format!("{{ {} }}", parts.join(", "))
        }
        SchemaType::Bool => format!("{{ \"type\": {} }}", type_token("boolean")),
        SchemaType::String => {
            let mut parts = vec![format!("\"type\": {}", type_token("string"))];
            if let Some(limit) = max_len {
                parts.push(format!("\"maxLength\": {limit}"));
            }
            format!("{{ {} }}", parts.join(", "))
        }
        SchemaType::Bytes => {
            let mut parts = vec![
                format!("\"type\": {}", type_token("string")),
                String::from("\"contentEncoding\": \"hex\""),
            ];
            if let Some(limit) = max_len {
                parts.push(format!("\"maxLength\": {}", limit.saturating_mul(2)));
            }
            format!("{{ {} }}", parts.join(", "))
        }
        SchemaType::Uuid => format!(
            "{{ \"type\": {}, \"format\": \"uuid\" }}",
            type_token("string")
        ),
        SchemaType::List(inner) => {
            let item_schema = format_openapi_property(inner, false, None);
            format!(
                "{{ \"type\": {}, \"items\": {item_schema} }}",
                type_token("array")
            )
        }
        SchemaType::RecordRef(name) => {
            let ref_str = format!("#/components/schemas/{}", escape_json_string(name));
            if nullable {
                format!(
                    "{{ \"anyOf\": [{{ \"$ref\": \"{ref_str}\" }}, {{ \"type\": \"null\" }}] }}"
                )
            } else {
                format!("{{ \"$ref\": \"{ref_str}\" }}")
            }
        }
    }
}

fn emit_arbitrary_value_expr(ty: &SchemaType, max_len: Option<usize>) -> String {
    match ty {
        SchemaType::Int64 | SchemaType::TimestampMicros | SchemaType::DecimalMicros => {
            String::from("splitmix64_next(&mut state) as i64")
        }
        SchemaType::Uint64 => String::from("splitmix64_next(&mut state)"),
        SchemaType::Bool => String::from("(splitmix64_next(&mut state) & 1) == 1"),
        SchemaType::String => {
            let cap = max_len.unwrap_or(24).min(64);
            format!("arb_ascii_string(&mut state, {cap})")
        }
        SchemaType::Bytes => {
            let cap = max_len.unwrap_or(16).min(64);
            format!("arb_bytes(&mut state, {cap})")
        }
        SchemaType::Uuid => String::from("arb_uuid(&mut state)"),
        SchemaType::List(inner) => {
            let elem_expr = emit_arbitrary_value_expr(inner, None);
            format!("vec![{elem_expr}]")
        }
        SchemaType::RecordRef(name) => {
            format!(
                "arbitrary_{}(splitmix64_next(&mut state))",
                to_snake_case(name)
            )
        }
    }
}

fn escape_json_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_user_schema_v1() -> RecordSchema {
        RecordSchema {
            name: String::from("UserAccount"),
            version: 1,
            fields: vec![
                SchemaField {
                    name: String::from("id"),
                    ty: SchemaType::Uuid,
                    nullable: false,
                    is_secret: false,
                    is_primary_key: true,
                    max_len: None,
                },
                SchemaField {
                    name: String::from("email"),
                    ty: SchemaType::String,
                    nullable: false,
                    is_secret: false,
                    is_primary_key: false,
                    max_len: Some(255),
                },
                SchemaField {
                    name: String::from("display_name"),
                    ty: SchemaType::String,
                    nullable: true,
                    is_secret: false,
                    is_primary_key: false,
                    max_len: Some(64),
                },
                SchemaField {
                    name: String::from("password_hash"),
                    ty: SchemaType::Bytes,
                    nullable: false,
                    is_secret: true,
                    is_primary_key: false,
                    max_len: Some(64),
                },
                SchemaField {
                    name: String::from("api_token"),
                    ty: SchemaType::String,
                    nullable: true,
                    is_secret: true,
                    is_primary_key: false,
                    max_len: Some(128),
                },
                SchemaField {
                    name: String::from("is_active"),
                    ty: SchemaType::Bool,
                    nullable: false,
                    is_secret: false,
                    is_primary_key: false,
                    max_len: None,
                },
                SchemaField {
                    name: String::from("roles"),
                    ty: SchemaType::List(Box::new(SchemaType::String)),
                    nullable: false,
                    is_secret: false,
                    is_primary_key: false,
                    max_len: None,
                },
            ],
        }
    }

    #[test]
    fn test_synthesize_all_artifacts_canonical_user_record() {
        let schema = sample_user_schema_v1();
        assert!(validate_schema(&schema).is_ok());

        let bundle = synthesize_all_artifacts(&schema);
        assert_eq!(bundle.schema_name, "UserAccount");
        assert_eq!(bundle.schema_version, 1);
        assert_eq!(
            bundle.redacted_secret_fields,
            vec![String::from("password_hash"), String::from("api_token")]
        );

        // Rust 2024 struct + deterministic CBOR & JSON codecs
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains("#![forbid(unsafe_code)]")
        );
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains("pub struct UserAccount")
        );
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains("pub fn to_json_deterministic")
        );
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains("pub fn encode_cbor_deterministic")
        );
        assert!(bundle.rust_struct_and_codecs.contains(REDACTED_SENTINEL));

        // PostgreSQL DDL
        assert!(bundle.postgres_ddl.contains("CREATE TABLE user_account"));
        assert!(bundle.postgres_ddl.contains("email VARCHAR(255) NOT NULL"));
        assert!(
            bundle
                .postgres_ddl
                .contains("CHECK (octet_length(password_hash) <= 64)")
        );
        assert!(bundle.postgres_ddl.contains("PRIMARY KEY (id)"));

        // SQLite DDL
        assert!(bundle.sqlite_ddl.contains("CREATE TABLE user_account"));
        assert!(bundle.sqlite_ddl.contains("CHECK (length(email) <= 255)"));
        assert!(bundle.sqlite_ddl.contains("PRIMARY KEY (id)"));

        // OpenAPI 3.1 JSON Schema
        assert!(bundle.openapi_json_schema.contains(OPENAPI_31_SCHEMA_URI));
        assert!(bundle.openapi_json_schema.contains("\"maxLength\": 255"));
        assert!(
            bundle
                .openapi_json_schema
                .contains("[\"string\", \"null\"]")
        );
        assert!(
            bundle
                .openapi_json_schema
                .contains("\"x-gift-omitted-secret-fields\": 2")
        );

        // Protobuf v3
        assert!(
            bundle
                .protobuf_v3_definition
                .contains("syntax = \"proto3\";")
        );
        assert!(
            bundle
                .protobuf_v3_definition
                .contains("package gift.schema.v1;")
        );
        assert!(
            bundle
                .protobuf_v3_definition
                .contains("message UserAccount")
        );
        assert!(
            bundle
                .protobuf_v3_definition
                .contains("optional string display_name = 3;")
        );
        assert!(
            bundle
                .protobuf_v3_definition
                .contains("repeated string roles = 7;")
        );

        // Arbitrary property-test generator
        assert!(
            bundle
                .arbitrary_generator_rust
                .contains("pub fn arbitrary_user_account(seed: u64) -> UserAccount")
        );
        assert!(bundle.arbitrary_generator_rust.contains("splitmix64_next"));
    }

    #[test]
    fn test_secret_fields_strictly_omitted_from_openapi_and_redacted_in_codecs() {
        let schema = sample_user_schema_v1();
        let bundle = synthesize_all_artifacts(&schema);

        // Secret field names must never appear anywhere in the OpenAPI 3.1 response schema.
        assert!(!bundle.openapi_json_schema.contains("password_hash"));
        assert!(!bundle.openapi_json_schema.contains("api_token"));

        // Non-secret fields remain present.
        assert!(bundle.openapi_json_schema.contains("\"email\""));
        assert!(bundle.openapi_json_schema.contains("\"display_name\""));

        // Rust Debug + JSON + CBOR codecs must redact secret fields instead of encoding raw values.
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains(".field(\"password_hash\", &\"[REDACTED]\")")
        );
        assert!(
            bundle
                .rust_struct_and_codecs
                .contains(".field(\"api_token\", &\"[REDACTED]\")")
        );
        assert!(
            !bundle
                .rust_struct_and_codecs
                .contains("&self.password_hash")
        );
        assert!(!bundle.rust_struct_and_codecs.contains("&self.api_token"));
    }

    #[test]
    fn test_deterministic_synthesis_identical_across_repeated_calls() {
        let schema = sample_user_schema_v1();
        let first = synthesize_all_artifacts(&schema);
        let second = synthesize_all_artifacts(&schema);
        assert_eq!(first, second);
        assert_eq!(first.proto_field_numbers.get("id"), Some(&1));
        assert_eq!(first.proto_field_numbers.get("roles"), Some(&7));
    }

    #[test]
    fn test_zero_downtime_migration_safe_additive_and_widening() {
        let prev = sample_user_schema_v1();
        let mut next = prev.clone();
        next.version = 2;

        // Widen display_name max_len: 64 -> 128
        next.fields[2].max_len = Some(128);
        // Relax is_active from NOT NULL -> NULL
        next.fields[5].nullable = true;
        // Add a new nullable column and a new NOT NULL column
        next.fields.push(SchemaField {
            name: String::from("locale"),
            ty: SchemaType::String,
            nullable: true,
            is_secret: false,
            is_primary_key: false,
            max_len: Some(16),
        });
        next.fields.push(SchemaField {
            name: String::from("login_count"),
            ty: SchemaType::Uint64,
            nullable: false,
            is_secret: false,
            is_primary_key: false,
            max_len: None,
        });

        let sql = synthesize_zero_downtime_sql_migration(&prev, &next)
            .expect("safe additive + widening migration must succeed");
        assert!(sql.contains("BEGIN;"));
        assert!(sql.contains("COMMIT;"));
        assert!(
            sql.contains("ALTER TABLE user_account ALTER COLUMN display_name TYPE VARCHAR(128);")
        );
        assert!(sql.contains("ALTER TABLE user_account ALTER COLUMN is_active DROP NOT NULL;"));
        assert!(sql.contains("ALTER TABLE user_account ADD COLUMN locale VARCHAR(16);"));
        assert!(sql.contains(
            "ALTER TABLE user_account ADD COLUMN login_count BIGINT NOT NULL DEFAULT 0;"
        ));
    }

    #[test]
    fn test_zero_downtime_migration_rejects_column_drop() {
        let prev = sample_user_schema_v1();
        let mut next = prev.clone();
        next.version = 2;
        next.fields.retain(|field| field.name != "display_name");

        let err = synthesize_zero_downtime_sql_migration(&prev, &next)
            .expect_err("dropping a column must be rejected");
        assert_eq!(err.len(), 1);
        assert!(err[0].contains(ERR_MIG_DESTRUCTIVE_SQL));
        assert!(err[0].contains("display_name"));
    }

    #[test]
    fn test_zero_downtime_migration_rejects_narrowing_max_len_and_nullability() {
        let prev = sample_user_schema_v1();
        let mut next = prev.clone();
        next.version = 2;

        // Narrow email max_len: 255 -> 100
        next.fields[1].max_len = Some(100);
        // Tighten display_name: nullable -> NOT NULL
        next.fields[2].nullable = false;
        // Narrow unbounded id -> bounded
        next.fields[0].max_len = Some(36);

        let errs = synthesize_zero_downtime_sql_migration(&prev, &next)
            .expect_err("narrowing constraints must be rejected");
        assert_eq!(errs.len(), 3);
        for msg in &errs {
            assert!(msg.contains(ERR_MIG_DESTRUCTIVE_SQL));
        }
    }

    #[test]
    fn test_zero_downtime_migration_rejects_type_change_pk_change_and_version_regression() {
        let prev = sample_user_schema_v1();
        let mut next = prev.clone();
        // Version regression (same version)
        next.version = 1;
        // Incompatible type change on email
        next.fields[1].ty = SchemaType::Int64;
        // Primary key mutation on id
        next.fields[0].is_primary_key = false;

        let errs = synthesize_zero_downtime_sql_migration(&prev, &next)
            .expect_err("type change, PK mutation, and version regression must fail");
        assert_eq!(errs.len(), 3);
        for msg in &errs {
            assert!(msg.contains(ERR_MIG_DESTRUCTIVE_SQL));
        }
    }

    #[test]
    fn test_validate_schema_catches_duplicates_empty_and_zero_max_len() {
        let invalid = RecordSchema {
            name: String::from("Broken"),
            version: 0,
            fields: vec![
                SchemaField {
                    name: String::from("dup"),
                    ty: SchemaType::String,
                    nullable: true,
                    is_secret: false,
                    is_primary_key: true,
                    max_len: Some(0),
                },
                SchemaField {
                    name: String::from("dup"),
                    ty: SchemaType::Int64,
                    nullable: false,
                    is_secret: false,
                    is_primary_key: false,
                    max_len: None,
                },
            ],
        };

        let errs = validate_schema(&invalid).expect_err("invalid schema must fail validation");
        assert!(errs.len() >= 4);
    }

    #[test]
    fn test_snake_case_and_proto_field_numbering() {
        assert_eq!(to_snake_case("UserAccount"), "user_account");
        assert_eq!(to_snake_case("HTTPServerConfig"), "http_server_config");
        assert_eq!(to_snake_case("UserID"), "user_id");
        assert_eq!(to_snake_case("already_snake"), "already_snake");

        let schema = sample_user_schema_v1();
        let nums = assign_proto_field_numbers(&schema);
        assert_eq!(nums.len(), schema.fields.len());
        assert_eq!(nums.get("id"), Some(&1));
        assert_eq!(nums.get("email"), Some(&2));
        assert_eq!(nums.get("password_hash"), Some(&4));
    }
}
