// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M6)
//! SPEC-M6 Lifeline 1 (#9): Polyglot SDK Zero-Drift Bindgen。
//!
//! 从 Gift `GFI1` `SchemaWireManifest`（`port` / `Entity` / `@tag` / `@validate` / `Secret<T>`）
//! 确定性生成：
//!
//!   OpenAPI 3.1 YAML（含 `X-Gift-Schema-FP`、`Idempotency-Key`、`409 StaleConflict` 与 `Secret<T>` 静态剔除）
//!
//!   TypeScript 类型定义 + 强类型 `fetch` 客户端（`i64`/`u64`/`ScaledI64` 字符串防精度丢失）
//!
//!   WebAssembly Component Model WIT 接口（`package` / `interface types` / `port` / `world`）

use std::fmt::Write;

use sha2::{Digest, Sha256};

const SCHEMA_FP_DOMAIN: &[u8] = b"gift.sdk.schema_fp.v1:";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindgenWireType {
    Bool,
    I32,
    I64,
    U64,
    F64,
    String,
    Bytes,
    ScaledI64 {
        scale: u8,
    },
    TimestampMs,
    /// 仅允许出现在 Request DTO，Response DTO 中静态剔除
    Secret(Box<BindgenWireType>),
    Option(Box<BindgenWireType>),
    List(Box<BindgenWireType>),
    EntityRef(String),
}

impl BindgenWireType {
    pub fn is_secret(&self) -> bool {
        match self {
            BindgenWireType::Secret(_) => true,
            BindgenWireType::Option(inner) | BindgenWireType::List(inner) => inner.is_secret(),
            _ => false,
        }
    }

    pub fn is_optional(&self) -> bool {
        matches!(self, BindgenWireType::Option(_))
    }

    fn hash_into(&self, hasher: &mut Sha256) {
        match self {
            BindgenWireType::Bool => hasher.update(b"bool"),
            BindgenWireType::I32 => hasher.update(b"i32"),
            BindgenWireType::I64 => hasher.update(b"i64"),
            BindgenWireType::U64 => hasher.update(b"u64"),
            BindgenWireType::F64 => hasher.update(b"f64"),
            BindgenWireType::String => hasher.update(b"string"),
            BindgenWireType::Bytes => hasher.update(b"bytes"),
            BindgenWireType::ScaledI64 { scale } => {
                hasher.update(b"scaled_i64:");
                hasher.update([*scale]);
            }
            BindgenWireType::TimestampMs => hasher.update(b"timestamp_ms"),
            BindgenWireType::Secret(inner) => {
                hasher.update(b"secret<");
                inner.hash_into(hasher);
            }
            BindgenWireType::Option(inner) => {
                hasher.update(b"option<");
                inner.hash_into(hasher);
            }
            BindgenWireType::List(inner) => {
                hasher.update(b"list<");
                inner.hash_into(hasher);
            }
            BindgenWireType::EntityRef(name) => {
                hasher.update(b"ref:");
                hasher.update(name.as_bytes());
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidationMeta {
    pub min_i64: Option<i64>,
    pub max_i64: Option<i64>,
    pub min_len: Option<usize>,
    pub max_len: Option<usize>,
    pub pattern: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityField {
    pub tag: u32,
    pub name: String,
    pub ty: BindgenWireType,
    pub validation: ValidationMeta,
    pub doc: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityDef {
    pub name: String,
    pub doc: String,
    pub fields: Vec<EntityField>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindgenHttpMethod {
    Get,
    Post,
    Put,
    Delete,
}

impl BindgenHttpMethod {
    fn as_lower(self) -> &'static str {
        match self {
            BindgenHttpMethod::Get => "get",
            BindgenHttpMethod::Post => "post",
            BindgenHttpMethod::Put => "put",
            BindgenHttpMethod::Delete => "delete",
        }
    }

    fn as_upper(self) -> &'static str {
        match self {
            BindgenHttpMethod::Get => "GET",
            BindgenHttpMethod::Post => "POST",
            BindgenHttpMethod::Put => "PUT",
            BindgenHttpMethod::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortOperation {
    pub name: String,
    pub method: BindgenHttpMethod,
    pub path: String,
    /// 为 true 时强制要求客户端携带 `Idempotency-Key`（与 StaleView<E> 对齐）
    pub idempotent: bool,
    pub input_entity: String,
    pub output_entity: String,
    pub doc: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortDef {
    pub name: String,
    pub doc: String,
    pub operations: Vec<PortOperation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaWireManifest {
    pub package: String,
    pub version: String,
    pub entities: Vec<EntityDef>,
    pub ports: Vec<PortDef>,
}

impl SchemaWireManifest {
    /// 计算确定性 64-bit 契约指纹 `schema_fp`（领域隔离 SHA-256 截断），任何结构/tag/路由变更均会改变指纹。
    pub fn schema_fp(&self) -> u64 {
        let mut hasher = Sha256::new();
        hasher.update(SCHEMA_FP_DOMAIN);
        hasher.update(self.package.as_bytes());
        hasher.update(b"@");
        hasher.update(self.version.as_bytes());
        for ent in &self.entities {
            hasher.update(b"|E:");
            hasher.update(ent.name.as_bytes());
            for f in &ent.fields {
                hasher.update(f.tag.to_le_bytes());
                hasher.update(f.name.as_bytes());
                f.ty.hash_into(&mut hasher);
            }
        }
        for port in &self.ports {
            hasher.update(b"|P:");
            hasher.update(port.name.as_bytes());
            for op in &port.operations {
                hasher.update(op.name.as_bytes());
                hasher.update(op.method.as_upper().as_bytes());
                hasher.update(op.path.as_bytes());
                hasher.update(op.input_entity.as_bytes());
                hasher.update(op.output_entity.as_bytes());
            }
        }
        let digest = hasher.finalize();
        u64::from_le_bytes([
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
        ])
    }

    pub fn schema_fp_hex(&self) -> String {
        format!("{:016x}", self.schema_fp())
    }

    /// 1) 生成 OpenAPI 3.1 YAML（零漂移 + `Secret<T>` 静态隔离）。
    pub fn emit_openapi_3_1_yaml(&self) -> String {
        let fp_hex = self.schema_fp_hex();
        let mut out = String::new();
        let _ = writeln!(out, "openapi: 3.1.0");
        let _ = writeln!(out, "info:");
        let _ = writeln!(out, "  title: {}", self.package);
        let _ = writeln!(out, "  version: {}", self.version);
        let _ = writeln!(out, "  x-gift-schema-fp: \"{}\"", fp_hex);
        let _ = writeln!(out, "paths:");

        for port in &self.ports {
            for op in &port.operations {
                let _ = writeln!(out, "  {}:", op.path);
                let _ = writeln!(out, "    {}:", op.method.as_lower());
                let _ = writeln!(out, "      operationId: {}_{}", port.name, op.name);
                let _ = writeln!(out, "      summary: {}", op.doc);
                let _ = writeln!(out, "      parameters:");
                let _ = writeln!(
                    out,
                    "        - $ref: '#/components/parameters/GiftSchemaFp'"
                );
                if op.idempotent {
                    let _ = writeln!(
                        out,
                        "        - $ref: '#/components/parameters/IdempotencyKey'"
                    );
                }
                if op.method != BindgenHttpMethod::Get {
                    let _ = writeln!(out, "      requestBody:");
                    let _ = writeln!(out, "        required: true");
                    let _ = writeln!(out, "        content:");
                    let _ = writeln!(out, "          application/json:");
                    let _ = writeln!(out, "            schema:");
                    let _ = writeln!(
                        out,
                        "              $ref: '#/components/schemas/{}Request'",
                        op.input_entity
                    );
                }
                let _ = writeln!(out, "      responses:");
                let _ = writeln!(out, "        '200':");
                let _ = writeln!(out, "          description: OK");
                let _ = writeln!(out, "          content:");
                let _ = writeln!(out, "            application/json:");
                let _ = writeln!(out, "              schema:");
                let _ = writeln!(
                    out,
                    "                $ref: '#/components/schemas/{}Response'",
                    op.output_entity
                );
                let _ = writeln!(out, "        '409':");
                let _ = writeln!(out, "          description: StaleConflict or SchemaDrift");
                let _ = writeln!(out, "          content:");
                let _ = writeln!(out, "            application/json:");
                let _ = writeln!(out, "              schema:");
                let _ = writeln!(
                    out,
                    "                $ref: '#/components/schemas/GiftConflictError'"
                );
            }
        }

        let _ = writeln!(out, "components:");
        let _ = writeln!(out, "  parameters:");
        let _ = writeln!(out, "    GiftSchemaFp:");
        let _ = writeln!(out, "      name: X-Gift-Schema-FP");
        let _ = writeln!(out, "      in: header");
        let _ = writeln!(out, "      required: true");
        let _ = writeln!(out, "      schema:");
        let _ = writeln!(out, "        type: string");
        let _ = writeln!(out, "        const: \"{}\"", fp_hex);
        let _ = writeln!(out, "    IdempotencyKey:");
        let _ = writeln!(out, "      name: Idempotency-Key");
        let _ = writeln!(out, "      in: header");
        let _ = writeln!(out, "      required: true");
        let _ = writeln!(out, "      schema:");
        let _ = writeln!(out, "        type: string");
        let _ = writeln!(out, "        pattern: \"^[0-9a-f]{{32}}$\"");
        let _ = writeln!(out, "  schemas:");
        let _ = writeln!(out, "    GiftConflictError:");
        let _ = writeln!(out, "      type: object");
        let _ = writeln!(out, "      required: [code, server_version]");
        let _ = writeln!(out, "      properties:");
        let _ = writeln!(out, "        code:");
        let _ = writeln!(out, "          type: string");
        let _ = writeln!(out, "        server_version:");
        let _ = writeln!(out, "          type: string");
        let _ = writeln!(out, "          format: uint64");

        for ent in &self.entities {
            emit_openapi_entity(&mut out, ent, false);
            emit_openapi_entity(&mut out, ent, true);
        }
        out
    }

    /// 2) 生成 TypeScript 类型定义与零漂移 `fetch` 客户端。
    pub fn emit_typescript(&self) -> String {
        let fp_hex = self.schema_fp_hex();
        let mut out = String::new();
        let _ = writeln!(
            out,
            "// AUTO-GENERATED BY gift-v1-frontend polyglot_sdk_bindgen (DO NOT EDIT)"
        );
        let _ = writeln!(
            out,
            "export const GIFT_SCHEMA_FP = \"{}\" as const;",
            fp_hex
        );
        let _ = writeln!(
            out,
            "export type GiftInt64String = string & {{ readonly __giftInt64: unique symbol }};"
        );
        let _ = writeln!(
            out,
            "export type GiftScaledDecimal = string & {{ readonly __giftScaled: unique symbol }};"
        );
        let _ = writeln!(
            out,
            "export type IdempotencyTokenHex = string & {{ readonly __giftIdemToken: unique symbol }};"
        );
        let _ = writeln!(
            out,
            "export type StaleViewPhase = 'Fresh' | 'Submitting' | 'StaleConflict' | 'Recovered';\n"
        );

        for ent in &self.entities {
            emit_ts_interface(&mut out, ent, false);
            emit_ts_interface(&mut out, ent, true);
        }

        for port in &self.ports {
            let _ = writeln!(out, "export interface {}Client {{", port.name);
            for op in &port.operations {
                let fn_name = to_camel_case(&op.name);
                if op.idempotent {
                    let _ = writeln!(
                        out,
                        "  {}(input: {}Request, idemKey: IdempotencyTokenHex): Promise<{}Response>;",
                        fn_name, op.input_entity, op.output_entity
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "  {}(input: {}Request): Promise<{}Response>;",
                        fn_name, op.input_entity, op.output_entity
                    );
                }
            }
            let _ = writeln!(out, "}}\n");

            let _ = writeln!(
                out,
                "export function create{}Client(baseUrl: string): {}Client {{",
                port.name, port.name
            );
            let _ = writeln!(out, "  return {{");
            for op in &port.operations {
                let fn_name = to_camel_case(&op.name);
                let sig = if op.idempotent {
                    format!("async {}(input, idemKey)", fn_name)
                } else {
                    format!("async {}(input)", fn_name)
                };
                let _ = writeln!(out, "    {} {{", sig);
                let _ = writeln!(out, "      const headers: Record<string, string> = {{");
                let _ = writeln!(out, "        'Content-Type': 'application/json',");
                let _ = writeln!(out, "        'X-Gift-Schema-FP': GIFT_SCHEMA_FP,");
                if op.idempotent {
                    let _ = writeln!(out, "        'Idempotency-Key': idemKey,");
                }
                let _ = writeln!(out, "      }};");
                let _ = writeln!(
                    out,
                    "      const res = await fetch(`${{baseUrl}}{}`, {{",
                    op.path
                );
                let _ = writeln!(out, "        method: '{}',", op.method.as_upper());
                let _ = writeln!(out, "        headers,");
                if op.method != BindgenHttpMethod::Get {
                    let _ = writeln!(out, "        body: JSON.stringify(input),");
                }
                let _ = writeln!(out, "      }});");
                let _ = writeln!(
                    out,
                    "      if (!res.ok) throw new Error(`Gift HTTP ${{res.status}} (fp=${{GIFT_SCHEMA_FP}})`);"
                );
                let _ = writeln!(
                    out,
                    "      return (await res.json()) as {}Response;",
                    op.output_entity
                );
                let _ = writeln!(out, "    }},");
            }
            let _ = writeln!(out, "  }};");
            let _ = writeln!(out, "}}\n");
        }
        out
    }

    /// 3) 生成 WebAssembly Component Model WIT 接口。
    pub fn emit_wit(&self) -> String {
        let fp_hex = self.schema_fp_hex();
        let pkg_kebab = to_kebab_case(&self.package);
        let mut out = String::new();
        let _ = writeln!(
            out,
            "// AUTO-GENERATED BY gift-v1-frontend polyglot_sdk_bindgen"
        );
        let _ = writeln!(out, "// schema-fp: {}", fp_hex);
        let _ = writeln!(out, "package gift:{}@{};\n", pkg_kebab, self.version);

        let _ = writeln!(out, "interface types {{");
        for ent in &self.entities {
            let rec_name = to_kebab_case(&ent.name);
            let _ = writeln!(out, "  /// {}", ent.doc);
            let _ = writeln!(out, "  record {}-request {{", rec_name);
            for f in &ent.fields {
                let _ = writeln!(out, "    // @tag({})", f.tag);
                let _ = writeln!(
                    out,
                    "    {}: {},",
                    to_kebab_case(&f.name),
                    wire_to_wit(&f.ty, false)
                );
            }
            let _ = writeln!(out, "  }}");

            let _ = writeln!(out, "  record {}-response {{", rec_name);
            for f in &ent.fields {
                if f.ty.is_secret() {
                    // Secret<T> 静态不生成到 Response record
                    continue;
                }
                let _ = writeln!(
                    out,
                    "    {}: {},",
                    to_kebab_case(&f.name),
                    wire_to_wit(&f.ty, true)
                );
            }
            let _ = writeln!(out, "  }}\n");
        }
        let _ = writeln!(out, "}}\n");

        for port in &self.ports {
            let port_kebab = to_kebab_case(&port.name);
            let _ = writeln!(out, "interface {} {{", port_kebab);
            let _ = writeln!(out, "  use types.{{");
            for ent in &self.entities {
                let k = to_kebab_case(&ent.name);
                let _ = writeln!(out, "    {}-request, {}-response,", k, k);
            }
            let _ = writeln!(out, "  }};");
            for op in &port.operations {
                let op_kebab = to_kebab_case(&op.name);
                let in_k = to_kebab_case(&op.input_entity);
                let out_k = to_kebab_case(&op.output_entity);
                if op.idempotent {
                    let _ = writeln!(
                        out,
                        "  {}: func(input: {}-request, idem-key: string) -> result<{}-response, string>;",
                        op_kebab, in_k, out_k
                    );
                } else {
                    let _ = writeln!(
                        out,
                        "  {}: func(input: {}-request) -> result<{}-response, string>;",
                        op_kebab, in_k, out_k
                    );
                }
            }
            let _ = writeln!(out, "}}\n");
        }

        let _ = writeln!(out, "world gift-client-boundary {{");
        for port in &self.ports {
            let _ = writeln!(out, "  import {};", to_kebab_case(&port.name));
        }
        let _ = writeln!(out, "}}");
        out
    }
}

fn emit_openapi_entity(out: &mut String, ent: &EntityDef, is_response: bool) {
    let suffix = if is_response { "Response" } else { "Request" };
    let _ = writeln!(out, "    {}{}:", ent.name, suffix);
    let _ = writeln!(out, "      type: object");
    let required: Vec<&str> = ent
        .fields
        .iter()
        .filter(|f| !(is_response && f.ty.is_secret()) && !f.ty.is_optional())
        .map(|f| f.name.as_str())
        .collect();
    if !required.is_empty() {
        let _ = writeln!(out, "      required: [{}]", required.join(", "));
    }
    let _ = writeln!(out, "      properties:");
    for f in &ent.fields {
        if is_response && f.ty.is_secret() {
            continue;
        }
        let _ = writeln!(out, "        {}:", f.name);
        let _ = writeln!(out, "          x-gift-tag: {}", f.tag);
        if f.ty.is_secret() {
            let _ = writeln!(out, "          writeOnly: true");
        }
        emit_openapi_type(out, &f.ty, is_response, "          ");
        if let Some(min) = f.validation.min_i64 {
            let _ = writeln!(out, "          minimum: {}", min);
        }
        if let Some(max) = f.validation.max_i64 {
            let _ = writeln!(out, "          maximum: {}", max);
        }
        if let Some(min_l) = f.validation.min_len {
            let _ = writeln!(out, "          minLength: {}", min_l);
        }
        if let Some(max_l) = f.validation.max_len {
            let _ = writeln!(out, "          maxLength: {}", max_l);
        }
        if let Some(ref pat) = f.validation.pattern {
            let _ = writeln!(out, "          pattern: \"{}\"", pat);
        }
    }
}

fn emit_openapi_type(out: &mut String, ty: &BindgenWireType, is_response: bool, indent: &str) {
    match ty {
        BindgenWireType::Bool => {
            let _ = writeln!(out, "{}type: boolean", indent);
        }
        BindgenWireType::I32 => {
            let _ = writeln!(out, "{}type: integer", indent);
            let _ = writeln!(out, "{}format: int32", indent);
        }
        BindgenWireType::I64 => {
            let _ = writeln!(out, "{}type: string", indent);
            let _ = writeln!(out, "{}format: int64", indent);
        }
        BindgenWireType::U64 => {
            let _ = writeln!(out, "{}type: string", indent);
            let _ = writeln!(out, "{}format: uint64", indent);
        }
        BindgenWireType::F64 => {
            let _ = writeln!(out, "{}type: number", indent);
            let _ = writeln!(out, "{}format: double", indent);
        }
        BindgenWireType::String => {
            let _ = writeln!(out, "{}type: string", indent);
        }
        BindgenWireType::Bytes => {
            let _ = writeln!(out, "{}type: string", indent);
            let _ = writeln!(out, "{}contentEncoding: base64", indent);
        }
        BindgenWireType::ScaledI64 { scale } => {
            let _ = writeln!(out, "{}type: string", indent);
            let _ = writeln!(out, "{}x-gift-scale: {}", indent, scale);
        }
        BindgenWireType::TimestampMs => {
            let _ = writeln!(out, "{}type: string", indent);
            let _ = writeln!(out, "{}format: int64", indent);
        }
        BindgenWireType::Secret(inner) | BindgenWireType::Option(inner) => {
            emit_openapi_type(out, inner, is_response, indent);
        }
        BindgenWireType::List(inner) => {
            let _ = writeln!(out, "{}type: array", indent);
            let _ = writeln!(out, "{}items:", indent);
            let next_indent = format!("{}  ", indent);
            emit_openapi_type(out, inner, is_response, &next_indent);
        }
        BindgenWireType::EntityRef(name) => {
            let suffix = if is_response { "Response" } else { "Request" };
            let _ = writeln!(
                out,
                "{}$ref: '#/components/schemas/{}{}'",
                indent, name, suffix
            );
        }
    }
}

fn emit_ts_interface(out: &mut String, ent: &EntityDef, is_response: bool) {
    let suffix = if is_response { "Response" } else { "Request" };
    let _ = writeln!(out, "export interface {}{} {{", ent.name, suffix);
    for f in &ent.fields {
        if is_response && f.ty.is_secret() {
            continue;
        }
        let opt = if f.ty.is_optional() { "?" } else { "" };
        let _ = writeln!(out, "  /** @tag({}) {} */", f.tag, f.doc);
        let _ = writeln!(
            out,
            "  readonly {}{}: {};",
            f.name,
            opt,
            wire_to_ts(&f.ty, is_response)
        );
    }
    let _ = writeln!(out, "}}\n");
}

fn wire_to_ts(ty: &BindgenWireType, is_response: bool) -> String {
    match ty {
        BindgenWireType::Bool => "boolean".into(),
        BindgenWireType::I32 | BindgenWireType::F64 => "number".into(),
        BindgenWireType::I64 | BindgenWireType::U64 | BindgenWireType::TimestampMs => {
            "GiftInt64String".into()
        }
        BindgenWireType::String | BindgenWireType::Bytes => "string".into(),
        BindgenWireType::ScaledI64 { .. } => "GiftScaledDecimal".into(),
        BindgenWireType::Secret(inner) => wire_to_ts(inner, is_response),
        BindgenWireType::Option(inner) => format!("{} | null", wire_to_ts(inner, is_response)),
        BindgenWireType::List(inner) => {
            format!("ReadonlyArray<{}>", wire_to_ts(inner, is_response))
        }
        BindgenWireType::EntityRef(name) => {
            let suffix = if is_response { "Response" } else { "Request" };
            format!("{}{}", name, suffix)
        }
    }
}

fn wire_to_wit(ty: &BindgenWireType, is_response: bool) -> String {
    match ty {
        BindgenWireType::Bool => "bool".into(),
        BindgenWireType::I32 => "s32".into(),
        BindgenWireType::I64 | BindgenWireType::ScaledI64 { .. } | BindgenWireType::TimestampMs => {
            "s64".into()
        }
        BindgenWireType::U64 => "u64".into(),
        BindgenWireType::F64 => "f64".into(),
        BindgenWireType::String => "string".into(),
        BindgenWireType::Bytes => "list<u8>".into(),
        BindgenWireType::Secret(inner) => wire_to_wit(inner, is_response),
        BindgenWireType::Option(inner) => format!("option<{}>", wire_to_wit(inner, is_response)),
        BindgenWireType::List(inner) => format!("list<{}>", wire_to_wit(inner, is_response)),
        BindgenWireType::EntityRef(name) => {
            let suffix = if is_response { "response" } else { "request" };
            format!("{}-{}", to_kebab_case(name), suffix)
        }
    }
}

fn to_kebab_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 4);
    for (i, ch) in input.chars().enumerate() {
        if ch == '_' || ch == ' ' {
            out.push('-');
        } else if ch.is_ascii_uppercase() {
            if i > 0 && !out.ends_with('-') {
                out.push('-');
            }
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push(ch);
        }
    }
    out
}

fn to_camel_case(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut upper_next = false;
    for ch in input.chars() {
        if ch == '_' || ch == '-' {
            upper_next = true;
        } else if upper_next {
            out.push(ch.to_ascii_uppercase());
            upper_next = false;
        } else {
            out.push(ch);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_manifest() -> SchemaWireManifest {
        SchemaWireManifest {
            package: "OrderCheckout".into(),
            version: "1.0.0".into(),
            entities: vec![EntityDef {
                name: "PaymentOrder".into(),
                doc: "Checkout payment entity".into(),
                fields: vec![
                    EntityField {
                        tag: 1,
                        name: "order_id".into(),
                        ty: BindgenWireType::U64,
                        validation: ValidationMeta::default(),
                        doc: "Unique order ID".into(),
                    },
                    EntityField {
                        tag: 2,
                        name: "amount".into(),
                        ty: BindgenWireType::ScaledI64 { scale: 2 },
                        validation: ValidationMeta {
                            min_i64: Some(1),
                            max_i64: Some(10_000_000),
                            ..Default::default()
                        },
                        doc: "Total amount".into(),
                    },
                    EntityField {
                        tag: 3,
                        name: "card_cvv".into(),
                        ty: BindgenWireType::Secret(Box::new(BindgenWireType::String)),
                        validation: ValidationMeta {
                            min_len: Some(3),
                            max_len: Some(4),
                            pattern: Some("^[0-9]{3,4}$".into()),
                            ..Default::default()
                        },
                        doc: "Write-only CVV".into(),
                    },
                ],
            }],
            ports: vec![PortDef {
                name: "CheckoutPort".into(),
                doc: "Order checkout RPC port".into(),
                operations: vec![PortOperation {
                    name: "submit_order".into(),
                    method: BindgenHttpMethod::Post,
                    path: "/v1/orders".into(),
                    idempotent: true,
                    input_entity: "PaymentOrder".into(),
                    output_entity: "PaymentOrder".into(),
                    doc: "Submit checkout order".into(),
                }],
            }],
        }
    }

    #[test]
    fn schema_fp_is_deterministic_and_sensitive_to_tag_changes() {
        let m1 = sample_manifest();
        let mut m2 = sample_manifest();
        assert_eq!(m1.schema_fp(), m2.schema_fp());

        m2.entities[0].fields[0].tag = 99;
        assert_ne!(m1.schema_fp(), m2.schema_fp());
    }

    #[test]
    fn secret_fields_are_write_only_and_stripped_from_all_responses() {
        let m = sample_manifest();
        let fp = m.schema_fp_hex();

        // 1. OpenAPI 3.1
        let yaml = m.emit_openapi_3_1_yaml();
        assert!(yaml.contains(&format!("x-gift-schema-fp: \"{}\"", fp)));
        assert!(yaml.contains("writeOnly: true"));
        let resp_section = yaml.split("PaymentOrderResponse:").nth(1).unwrap();
        assert!(!resp_section.contains("card_cvv"));

        // 2. TypeScript
        let ts = m.emit_typescript();
        assert!(ts.contains(&format!(
            "export const GIFT_SCHEMA_FP = \"{}\" as const;",
            fp
        )));
        assert!(ts.contains("readonly amount: GiftScaledDecimal;"));
        let ts_resp = ts
            .split("export interface PaymentOrderResponse")
            .nth(1)
            .unwrap();
        assert!(!ts_resp.contains("card_cvv"));

        // 3. WIT
        let wit = m.emit_wit();
        assert!(wit.contains(&format!("// schema-fp: {}", fp)));
        assert!(wit.contains("record payment-order-request"));
        let wit_resp = wit.split("record payment-order-response").nth(1).unwrap();
        assert!(!wit_resp.contains("card-cvv"));
    }
}
