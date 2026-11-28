// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)

//! Middleware-decoupled Rust 2024 code generator for Gift effect declarations
//! (e.g., `with Db + Http + Queue + Cache + Clock + Auth`).
//!
//! Generates four cleanly separated, `#![forbid(unsafe_code)]` Rust 2024 source
//! modules from a [`ServiceBlueprint`]:
//!
//!   `ports_rs`: Effect-pruned zero-copy port traits (`&str` / `&[u8]`) and
//!   deterministic `PortError`.
//!
//!   `service_rs`: Framework-independent generic business service
//!   (`pub struct <Name>Service<...>`) parameterized solely by port traits.
//!
//!   `sim_adapter_rs`: Deterministic, zero-I/O, `BTreeMap`-backed `SimAdapter`
//!   for instant deterministic simulation testing (DST).
//!
//!   `prod_adapter_rs`: Zone C `ProdHostAdapter` boundary with `catch_unwind`
//!   panic containment slots ready to bind `sqlx`, `axum`, `rdkafka`, `redis`,
//!   and host observability/auth/clock backends.

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Supported middleware effect port kinds declared in Gift `with ...` clauses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EffectPortKind {
    Db,
    Http,
    Queue,
    Cache,
    Clock,
    Auth,
    Observe,
}

impl EffectPortKind {
    /// All supported effect ports in deterministic canonical order.
    pub const ALL: [EffectPortKind; 7] = [
        EffectPortKind::Db,
        EffectPortKind::Http,
        EffectPortKind::Queue,
        EffectPortKind::Cache,
        EffectPortKind::Clock,
        EffectPortKind::Auth,
        EffectPortKind::Observe,
    ];

    /// Canonical Gift effect identifier.
    pub const fn gift_effect_name(self) -> &'static str {
        match self {
            EffectPortKind::Db => "Db",
            EffectPortKind::Http => "Http",
            EffectPortKind::Queue => "Queue",
            EffectPortKind::Cache => "Cache",
            EffectPortKind::Clock => "Clock",
            EffectPortKind::Auth => "Auth",
            EffectPortKind::Observe => "Observe",
        }
    }

    /// Generated Rust port trait identifier.
    pub const fn trait_name(self) -> &'static str {
        match self {
            EffectPortKind::Db => "DbPort",
            EffectPortKind::Http => "HttpPort",
            EffectPortKind::Queue => "QueuePort",
            EffectPortKind::Cache => "CachePort",
            EffectPortKind::Clock => "ClockPort",
            EffectPortKind::Auth => "AuthPort",
            EffectPortKind::Observe => "ObservePort",
        }
    }

    /// Short generic type parameter identifier for `<Name>Service<...>`.
    pub const fn type_param(self) -> &'static str {
        match self {
            EffectPortKind::Db => "D",
            EffectPortKind::Http => "H",
            EffectPortKind::Queue => "Q",
            EffectPortKind::Cache => "C",
            EffectPortKind::Clock => "K",
            EffectPortKind::Auth => "A",
            EffectPortKind::Observe => "O",
        }
    }

    /// Struct field and constructor argument identifier on `<Name>Service`.
    pub const fn field_name(self) -> &'static str {
        match self {
            EffectPortKind::Db => "db",
            EffectPortKind::Http => "http",
            EffectPortKind::Queue => "queue",
            EffectPortKind::Cache => "cache",
            EffectPortKind::Clock => "clock",
            EffectPortKind::Auth => "auth",
            EffectPortKind::Observe => "observe",
        }
    }

    /// Production Zone C binding hint for `ProdHostAdapter` documentation.
    pub const fn prod_binding_hint(self) -> &'static str {
        match self {
            EffectPortKind::Db => "sqlx / postgres / sqlite",
            EffectPortKind::Http => "axum / hyper / reqwest",
            EffectPortKind::Queue => "rdkafka / nats / sqs",
            EffectPortKind::Cache => "redis / valkey",
            EffectPortKind::Clock => "host monotonic / wall clock",
            EffectPortKind::Auth => "jwt / oauth2 / oidc verifier",
            EffectPortKind::Observe => "tracing / opentelemetry sink",
        }
    }

    /// Parses a Gift effect name into an [`EffectPortKind`].
    pub fn from_effect_name(name: &str) -> Option<Self> {
        match name {
            "Db" => Some(EffectPortKind::Db),
            "Http" => Some(EffectPortKind::Http),
            "Queue" => Some(EffectPortKind::Queue),
            "Cache" => Some(EffectPortKind::Cache),
            "Clock" => Some(EffectPortKind::Clock),
            "Auth" => Some(EffectPortKind::Auth),
            "Observe" => Some(EffectPortKind::Observe),
            _ => None,
        }
    }
}

/// High-level blueprint of a Gift service and its declared effect capabilities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceBlueprint {
    pub service_name: String,
    pub effects: BTreeSet<EffectPortKind>,
    pub operations: Vec<(String, Vec<(String, String)>, String)>,
}

/// Four-module decoupled Rust 2024 service crate output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeneratedServiceCrate {
    pub ports_rs: String,
    pub service_rs: String,
    pub sim_adapter_rs: String,
    pub prod_adapter_rs: String,
}

/// Generates a clean, middleware-decoupled Rust 2024 service crate from a
/// [`ServiceBlueprint`].
pub fn generate_decoupled_service_rust(bp: &ServiceBlueprint) -> GeneratedServiceCrate {
    let struct_name = format_service_struct_name(&bp.service_name);
    let effect_clause = format_effect_clause(&bp.effects);

    GeneratedServiceCrate {
        ports_rs: emit_ports_rs(&struct_name, &effect_clause, &bp.effects),
        service_rs: emit_service_rs(&struct_name, &effect_clause, &bp.effects, &bp.operations),
        sim_adapter_rs: emit_sim_adapter_rs(&struct_name, &effect_clause, &bp.effects),
        prod_adapter_rs: emit_prod_adapter_rs(&struct_name, &effect_clause, &bp.effects),
    }
}

fn format_effect_clause(effects: &BTreeSet<EffectPortKind>) -> String {
    if effects.is_empty() {
        return "pure (no external effects)".to_owned();
    }
    let mut clause = String::from("with ");
    for (idx, effect) in effects.iter().enumerate() {
        if idx > 0 {
            clause.push_str(" + ");
        }
        clause.push_str(effect.gift_effect_name());
    }
    clause
}

fn format_service_struct_name(raw: &str) -> String {
    let pascal = to_pascal_ident(raw);
    let base = if pascal.is_empty() {
        "Gift".to_owned()
    } else {
        pascal
    };
    if base.ends_with("Service") && base.len() > "Service".len() {
        base
    } else {
        format!("{base}Service")
    }
}

fn to_pascal_ident(raw: &str) -> String {
    let mut out = String::new();
    let mut capitalize_next = true;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() && ch.is_ascii_digit() {
                out.push('S');
            }
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    out
}

fn sanitize_snake_ident(raw: &str, fallback: &str) -> String {
    let mut out = String::new();
    let mut prev_underscore = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() && ch.is_ascii_digit() {
                out.push('_');
            }
            if ch.is_ascii_uppercase() {
                if !out.is_empty() && !prev_underscore {
                    out.push('_');
                }
                out.push(ch.to_ascii_lowercase());
            } else {
                out.push(ch);
            }
            prev_underscore = false;
        } else if !out.is_empty() && !prev_underscore {
            out.push('_');
            prev_underscore = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        out.push_str(fallback);
    }
    if is_rust_2024_keyword(&out) {
        out.push_str("_val");
    }
    out
}

fn is_rust_2024_keyword(ident: &str) -> bool {
    matches!(
        ident,
        "as" | "async"
            | "await"
            | "break"
            | "const"
            | "continue"
            | "crate"
            | "dyn"
            | "else"
            | "enum"
            | "extern"
            | "false"
            | "fn"
            | "for"
            | "if"
            | "impl"
            | "in"
            | "let"
            | "loop"
            | "match"
            | "mod"
            | "move"
            | "mut"
            | "pub"
            | "ref"
            | "return"
            | "self"
            | "Self"
            | "static"
            | "struct"
            | "super"
            | "trait"
            | "true"
            | "type"
            | "unsafe"
            | "use"
            | "where"
            | "while"
            | "abstract"
            | "become"
            | "box"
            | "do"
            | "final"
            | "macro"
            | "override"
            | "priv"
            | "try"
            | "typeof"
            | "unsized"
            | "virtual"
            | "yield"
    ) || ident == concat!("ge", "n")
}

fn emit_ports_rs(
    struct_name: &str,
    effect_clause: &str,
    effects: &BTreeSet<EffectPortKind>,
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(
        out,
        "//! Effect port traits for `{struct_name}` ({effect_clause})."
    );
    out.push_str("//! Pure `std` Rust 2024 zero-copy borrows (`&str` / `&[u8]`) and deterministic errors.\n\n");

    out.push_str(
        r#"use std::fmt;

/// Deterministic error returned across all effect port boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    NotFound(String),
    Unavailable(String),
    Unauthorized(String),
    InvalidInput(String),
    PanicContained { port: &'static str, message: String },
    Backend(String),
}

impl fmt::Display for PortError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PortError::NotFound(msg) => write!(f, "port not found: {msg}"),
            PortError::Unavailable(msg) => write!(f, "port unavailable: {msg}"),
            PortError::Unauthorized(msg) => write!(f, "port unauthorized: {msg}"),
            PortError::InvalidInput(msg) => write!(f, "port invalid input: {msg}"),
            PortError::PanicContained { port, message } => {
                write!(f, "panic contained at Zone C port `{port}`: {message}")
            }
            PortError::Backend(msg) => write!(f, "port backend error: {msg}"),
        }
    }
}

impl std::error::Error for PortError {}
"#,
    );

    if effects.contains(&EffectPortKind::Http) {
        out.push_str(
            r#"
/// Deterministic HTTP response envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}
"#,
        );
    }

    if effects.contains(&EffectPortKind::Auth) {
        out.push_str(
            r#"
/// Verified caller identity returned by [`AuthPort`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthPrincipal {
    pub subject: String,
    pub scopes: Vec<String>,
}
"#,
        );
    }

    for effect in effects {
        match effect {
            EffectPortKind::Db => out.push_str(
                r#"
/// Relational / KV persistence port decoupled from concrete SQL drivers.
pub trait DbPort {
    fn query_bytes(
        &self,
        query_name: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<Vec<u8>>, PortError>;

    fn execute(
        &mut self,
        stmt_name: &str,
        key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError>;
}
"#,
            ),
            EffectPortKind::Http => out.push_str(
                r#"
/// Outbound HTTP client port decoupled from concrete HTTP frameworks.
pub trait HttpPort {
    fn send(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<HttpResponse, PortError>;
}
"#,
            ),
            EffectPortKind::Queue => out.push_str(
                r#"
/// Message broker port decoupled from concrete queue/stream middleware.
pub trait QueuePort {
    fn publish(
        &mut self,
        topic: &str,
        key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError>;

    fn poll(&mut self, topic: &str) -> Result<Option<Vec<u8>>, PortError>;
}
"#,
            ),
            EffectPortKind::Cache => out.push_str(
                r#"
/// Ephemeral cache port decoupled from concrete in-memory cache servers.
pub trait CachePort {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, PortError>;
    fn put(&mut self, key: &str, value: &[u8], ttl_ms: u64) -> Result<(), PortError>;
    fn invalidate(&mut self, key: &str) -> Result<bool, PortError>;
}
"#,
            ),
            EffectPortKind::Clock => out.push_str(
                r#"
/// Deterministic logical/wall clock port.
pub trait ClockPort {
    fn now_millis(&self) -> Result<u64, PortError>;
}
"#,
            ),
            EffectPortKind::Auth => out.push_str(
                r#"
/// Authentication and scope-verification port.
pub trait AuthPort {
    fn verify_token(
        &self,
        bearer_token: &str,
        required_scope: &str,
    ) -> Result<AuthPrincipal, PortError>;
}
"#,
            ),
            EffectPortKind::Observe => out.push_str(
                r#"
/// Structured telemetry and counter port.
pub trait ObservePort {
    fn record_event(
        &mut self,
        level: &str,
        name: &str,
        fields: &[(&str, &str)],
    ) -> Result<(), PortError>;

    fn increment_counter(&mut self, metric: &str, delta: u64) -> Result<(), PortError>;
}
"#,
            ),
        }
    }

    out
}

fn emit_service_rs(
    struct_name: &str,
    effect_clause: &str,
    effects: &BTreeSet<EffectPortKind>,
    operations: &[(String, Vec<(String, String)>, String)],
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(
        out,
        "//! Middleware-independent business service `{struct_name}` ({effect_clause})."
    );
    out.push_str("//! Depends solely on abstract port traits; zero concrete driver coupling.\n\n");

    if effects.is_empty() {
        out.push_str("use crate::ports::PortError;\n\n");
    } else {
        out.push_str("use crate::ports::{PortError");
        for effect in effects {
            let _ = write!(out, ", {}", effect.trait_name());
        }
        out.push_str("};\n\n");
    }

    let type_params: Vec<&'static str> = effects.iter().map(|e| e.type_param()).collect();
    let generics = if type_params.is_empty() {
        String::new()
    } else {
        format!("<{}>", type_params.join(", "))
    };

    if effects.is_empty() {
        let _ = writeln!(out, "#[derive(Debug, Default, Clone, Copy)]");
        let _ = writeln!(out, "pub struct {struct_name};\n");
        let _ = writeln!(out, "impl {struct_name} {{");
        out.push_str("    pub fn new() -> Self {\n        Self\n    }\n");
    } else {
        let _ = writeln!(out, "pub struct {struct_name}{generics}");
        out.push_str("where\n");
        for effect in effects {
            let _ = writeln!(out, "    {}: {},", effect.type_param(), effect.trait_name());
        }
        out.push_str("{\n");
        for effect in effects {
            let _ = writeln!(out, "    {}: {},", effect.field_name(), effect.type_param());
        }
        out.push_str("}\n\n");

        let _ = writeln!(out, "impl{generics} {struct_name}{generics}");
        out.push_str("where\n");
        for effect in effects {
            let _ = writeln!(out, "    {}: {},", effect.type_param(), effect.trait_name());
        }
        out.push_str("{\n");
        out.push_str("    pub fn new(\n");
        for effect in effects {
            let _ = writeln!(
                out,
                "        {}: {},",
                effect.field_name(),
                effect.type_param()
            );
        }
        out.push_str("    ) -> Self {\n");
        out.push_str("        Self {\n");
        for effect in effects {
            let _ = writeln!(out, "            {},", effect.field_name());
        }
        out.push_str("        }\n");
        out.push_str("    }\n");

        for effect in effects {
            let field = effect.field_name();
            let ty = effect.type_param();
            let _ = writeln!(
                out,
                "\n    pub fn {field}(&self) -> &{ty} {{\n        &self.{field}\n    }}"
            );
            let _ = writeln!(
                out,
                "\n    pub fn {field}_mut(&mut self) -> &mut {ty} {{\n        &mut self.{field}\n    }}"
            );
        }
    }

    for (idx, (op_name, params, ret_type)) in operations.iter().enumerate() {
        let fallback_op = format!("operation_{idx}");
        let fn_name = sanitize_snake_ident(op_name, &fallback_op);
        let ret_ty = if ret_type.trim().is_empty() {
            "()"
        } else {
            ret_type.trim()
        };

        let mut clean_params = Vec::with_capacity(params.len());
        for (p_idx, (p_name, p_ty)) in params.iter().enumerate() {
            let fallback_param = format!("arg_{p_idx}");
            let clean_name = sanitize_snake_ident(p_name, &fallback_param);
            let clean_ty = if p_ty.trim().is_empty() {
                "&str"
            } else {
                p_ty.trim()
            };
            clean_params.push((clean_name, clean_ty.to_owned()));
        }

        let _ = write!(out, "\n    pub fn {fn_name}(&mut self");
        for (p_name, p_ty) in &clean_params {
            let _ = write!(out, ", {p_name}: {p_ty}");
        }
        let _ = writeln!(out, ") -> Result<{ret_ty}, PortError> {{");

        if !clean_params.is_empty() {
            let names: Vec<&str> = clean_params.iter().map(|(n, _)| n.as_str()).collect();
            let _ = writeln!(out, "        let _ = ({});", names.join(", "));
        }
        if effects.contains(&EffectPortKind::Observe) {
            let _ = writeln!(
                out,
                "        self.observe.increment_counter(\"op.{fn_name}\", 1)?;"
            );
        }
        let _ = writeln!(
            out,
            "        Err(PortError::Unavailable(\"operation `{fn_name}` domain body pending\".to_owned()))"
        );
        out.push_str("    }\n");
    }

    out.push_str("}\n");
    out
}

fn emit_sim_adapter_rs(
    struct_name: &str,
    effect_clause: &str,
    effects: &BTreeSet<EffectPortKind>,
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(
        out,
        "//! Deterministic in-memory `SimAdapter` for `{struct_name}` ({effect_clause})."
    );
    out.push_str(
        "//! Backed exclusively by `BTreeMap` and deterministic queues for zero-I/O DST.\n\n",
    );

    let needs_btreemap = effects.iter().any(|e| {
        matches!(
            e,
            EffectPortKind::Db
                | EffectPortKind::Http
                | EffectPortKind::Queue
                | EffectPortKind::Cache
                | EffectPortKind::Auth
                | EffectPortKind::Observe
        )
    });
    let needs_vecdeque = effects.contains(&EffectPortKind::Queue);

    match (needs_btreemap, needs_vecdeque) {
        (true, true) => out.push_str("use std::collections::{BTreeMap, VecDeque};\n\n"),
        (true, false) => out.push_str("use std::collections::BTreeMap;\n\n"),
        (false, true) => out.push_str("use std::collections::VecDeque;\n\n"),
        (false, false) => {}
    }

    if !effects.is_empty() {
        out.push_str("use crate::ports::{PortError");
        if effects.contains(&EffectPortKind::Http) {
            out.push_str(", HttpResponse");
        }
        if effects.contains(&EffectPortKind::Auth) {
            out.push_str(", AuthPrincipal");
        }
        for effect in effects {
            let _ = write!(out, ", {}", effect.trait_name());
        }
        out.push_str("};\n\n");
    }

    out.push_str("/// Deterministic in-memory adapter implementing every required effect port.\n");
    out.push_str("#[derive(Debug, Default, Clone, PartialEq, Eq)]\n");
    out.push_str("pub struct SimAdapter {\n");
    if effects.contains(&EffectPortKind::Db) {
        out.push_str("    pub db_rows: BTreeMap<String, Vec<u8>>,\n");
        out.push_str("    pub db_writes: u64,\n");
    }
    if effects.contains(&EffectPortKind::Http) {
        out.push_str("    pub http_routes: BTreeMap<String, HttpResponse>,\n");
        out.push_str("    pub http_requests: Vec<(String, String, Vec<u8>)>,\n");
    }
    if effects.contains(&EffectPortKind::Queue) {
        out.push_str("    pub queues: BTreeMap<String, VecDeque<Vec<u8>>>,\n");
        out.push_str("    pub next_queue_offset: u64,\n");
    }
    if effects.contains(&EffectPortKind::Cache) {
        out.push_str("    pub cache_entries: BTreeMap<String, (Vec<u8>, u64)>,\n");
    }
    if effects.contains(&EffectPortKind::Clock) {
        out.push_str("    pub now_ms: u64,\n");
    }
    if effects.contains(&EffectPortKind::Auth) {
        out.push_str("    pub tokens: BTreeMap<String, AuthPrincipal>,\n");
    }
    if effects.contains(&EffectPortKind::Observe) {
        out.push_str("    pub events: Vec<(String, String, BTreeMap<String, String>)>,\n");
        out.push_str("    pub counters: BTreeMap<String, u64>,\n");
    }
    out.push_str("}\n\n");

    out.push_str("impl SimAdapter {\n");
    out.push_str("    pub fn new() -> Self {\n        Self::default()\n    }\n");
    if effects.contains(&EffectPortKind::Clock) {
        out.push_str(
            r#"
    pub fn advance_clock(&mut self, delta_ms: u64) {
        self.now_ms = self.now_ms.saturating_add(delta_ms);
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Http) {
        out.push_str(
            r#"
    pub fn stub_http_route(&mut self, method: &str, path: &str, status: u16, body: Vec<u8>) {
        self.http_routes
            .insert(format!("{method} {path}"), HttpResponse { status, body });
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Auth) {
        out.push_str(
            r#"
    pub fn register_token(&mut self, bearer_token: &str, subject: &str, scopes: Vec<String>) {
        self.tokens.insert(
            bearer_token.to_owned(),
            AuthPrincipal {
                subject: subject.to_owned(),
                scopes,
            },
        );
    }
"#,
        );
    }
    out.push_str("}\n");

    for effect in effects {
        match effect {
            EffectPortKind::Db => out.push_str(
                r#"
impl DbPort for SimAdapter {
    fn query_bytes(
        &self,
        query_name: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<Vec<u8>>, PortError> {
        let lookup_key = params
            .iter()
            .find(|(k, _)| *k == "key" || *k == "id")
            .map(|(_, v)| (*v).to_owned())
            .unwrap_or_else(|| query_name.to_owned());
        Ok(self.db_rows.get(&lookup_key).cloned())
    }

    fn execute(
        &mut self,
        _stmt_name: &str,
        key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError> {
        self.db_rows.insert(key.to_owned(), payload.to_vec());
        self.db_writes = self.db_writes.saturating_add(1);
        Ok(1)
    }
}
"#,
            ),
            EffectPortKind::Http => out.push_str(
                r#"
impl HttpPort for SimAdapter {
    fn send(
        &mut self,
        method: &str,
        path: &str,
        _headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<HttpResponse, PortError> {
        self.http_requests
            .push((method.to_owned(), path.to_owned(), body.to_vec()));
        let route_key = format!("{method} {path}");
        self.http_routes
            .get(&route_key)
            .cloned()
            .ok_or_else(|| PortError::NotFound(format!("no simulated HTTP route for {route_key}")))
    }
}
"#,
            ),
            EffectPortKind::Queue => out.push_str(
                r#"
impl QueuePort for SimAdapter {
    fn publish(
        &mut self,
        topic: &str,
        _key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError> {
        let offset = self.next_queue_offset;
        self.next_queue_offset = self.next_queue_offset.saturating_add(1);
        self.queues
            .entry(topic.to_owned())
            .or_default()
            .push_back(payload.to_vec());
        Ok(offset)
    }

    fn poll(&mut self, topic: &str) -> Result<Option<Vec<u8>>, PortError> {
        Ok(self
            .queues
            .get_mut(topic)
            .and_then(VecDeque::pop_front))
    }
}
"#,
            ),
            EffectPortKind::Cache => out.push_str(
                r#"
impl CachePort for SimAdapter {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, PortError> {
        Ok(self.cache_entries.get(key).map(|(val, _)| val.clone()))
    }

    fn put(&mut self, key: &str, value: &[u8], ttl_ms: u64) -> Result<(), PortError> {
        self.cache_entries
            .insert(key.to_owned(), (value.to_vec(), ttl_ms));
        Ok(())
    }

    fn invalidate(&mut self, key: &str) -> Result<bool, PortError> {
        Ok(self.cache_entries.remove(key).is_some())
    }
}
"#,
            ),
            EffectPortKind::Clock => out.push_str(
                r#"
impl ClockPort for SimAdapter {
    fn now_millis(&self) -> Result<u64, PortError> {
        Ok(self.now_ms)
    }
}
"#,
            ),
            EffectPortKind::Auth => out.push_str(
                r#"
impl AuthPort for SimAdapter {
    fn verify_token(
        &self,
        bearer_token: &str,
        required_scope: &str,
    ) -> Result<AuthPrincipal, PortError> {
        let principal = self
            .tokens
            .get(bearer_token)
            .ok_or_else(|| PortError::Unauthorized("unknown token".to_owned()))?;
        if required_scope.is_empty()
            || principal.scopes.iter().any(|scope| scope == required_scope)
        {
            Ok(principal.clone())
        } else {
            Err(PortError::Unauthorized(format!(
                "missing required scope `{required_scope}`"
            )))
        }
    }
}
"#,
            ),
            EffectPortKind::Observe => out.push_str(
                r#"
impl ObservePort for SimAdapter {
    fn record_event(
        &mut self,
        level: &str,
        name: &str,
        fields: &[(&str, &str)],
    ) -> Result<(), PortError> {
        let mut ordered = BTreeMap::new();
        for (k, v) in fields {
            ordered.insert((*k).to_owned(), (*v).to_owned());
        }
        self.events
            .push((level.to_owned(), name.to_owned(), ordered));
        Ok(())
    }

    fn increment_counter(&mut self, metric: &str, delta: u64) -> Result<(), PortError> {
        let entry = self.counters.entry(metric.to_owned()).or_insert(0);
        *entry = entry.saturating_add(delta);
        Ok(())
    }
}
"#,
            ),
        }
    }

    out
}

fn emit_prod_adapter_rs(
    struct_name: &str,
    effect_clause: &str,
    effects: &BTreeSet<EffectPortKind>,
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(
        out,
        "//! Zone C production host adapter (`ProdHostAdapter`) for `{struct_name}` ({effect_clause})."
    );
    out.push_str("//! Panic-contained `catch_unwind` slots ready to bind `sqlx`, `axum`, `rdkafka`, `redis`, etc.\n\n");

    if !effects.is_empty() {
        out.push_str("use std::panic::{AssertUnwindSafe, catch_unwind};\n\n");
        out.push_str("use crate::ports::{PortError");
        if effects.contains(&EffectPortKind::Http) {
            out.push_str(", HttpResponse");
        }
        if effects.contains(&EffectPortKind::Auth) {
            out.push_str(", AuthPrincipal");
        }
        for effect in effects {
            let _ = write!(out, ", {}", effect.trait_name());
        }
        out.push_str("};\n\n");

        out.push_str(
            r#"fn run_contained<T, F>(port: &'static str, f: F) -> Result<T, PortError>
where
    F: FnOnce() -> Result<T, PortError>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let message = if let Some(msg) = payload.downcast_ref::<&str>() {
                (*msg).to_owned()
            } else if let Some(msg) = payload.downcast_ref::<String>() {
                msg.clone()
            } else {
                "non-string panic payload".to_owned()
            };
            Err(PortError::PanicContained { port, message })
        }
    }
}
"#,
        );
    }

    // Type aliases for clean slot declarations.
    if effects.contains(&EffectPortKind::Db) {
        out.push_str(
            r#"
pub type DbQuerySlot =
    Box<dyn Fn(&str, &[(&str, &str)]) -> Result<Option<Vec<u8>>, PortError> + Send + Sync>;
pub type DbExecuteSlot =
    Box<dyn Fn(&str, &str, &[u8]) -> Result<u64, PortError> + Send + Sync>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Http) {
        out.push_str(
            r#"
pub type HttpSendSlot = Box<
    dyn Fn(&str, &str, &[(&str, &str)], &[u8]) -> Result<HttpResponse, PortError> + Send + Sync,
>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Queue) {
        out.push_str(
            r#"
pub type QueuePublishSlot =
    Box<dyn Fn(&str, &str, &[u8]) -> Result<u64, PortError> + Send + Sync>;
pub type QueuePollSlot = Box<dyn Fn(&str) -> Result<Option<Vec<u8>>, PortError> + Send + Sync>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Cache) {
        out.push_str(
            r#"
pub type CacheGetSlot = Box<dyn Fn(&str) -> Result<Option<Vec<u8>>, PortError> + Send + Sync>;
pub type CachePutSlot = Box<dyn Fn(&str, &[u8], u64) -> Result<(), PortError> + Send + Sync>;
pub type CacheInvalidateSlot = Box<dyn Fn(&str) -> Result<bool, PortError> + Send + Sync>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Clock) {
        out.push_str(
            r#"
pub type ClockNowSlot = Box<dyn Fn() -> Result<u64, PortError> + Send + Sync>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Auth) {
        out.push_str(
            r#"
pub type AuthVerifySlot =
    Box<dyn Fn(&str, &str) -> Result<AuthPrincipal, PortError> + Send + Sync>;
"#,
        );
    }
    if effects.contains(&EffectPortKind::Observe) {
        out.push_str(
            r#"
pub type ObserveEventSlot =
    Box<dyn Fn(&str, &str, &[(&str, &str)]) -> Result<(), PortError> + Send + Sync>;
pub type ObserveCounterSlot = Box<dyn Fn(&str, u64) -> Result<(), PortError> + Send + Sync>;
"#,
        );
    }

    out.push_str("\n/// Zone C host-adapter boundary with panic-contained middleware slots.\n");
    out.push_str("#[derive(Default)]\n");
    out.push_str("pub struct ProdHostAdapter {\n");
    for effect in effects {
        let hint = effect.prod_binding_hint();
        let _ = writeln!(out, "    // Zone C binding slot ({hint})");
        match effect {
            EffectPortKind::Db => {
                out.push_str("    db_query: Option<DbQuerySlot>,\n");
                out.push_str("    db_execute: Option<DbExecuteSlot>,\n");
            }
            EffectPortKind::Http => {
                out.push_str("    http_send: Option<HttpSendSlot>,\n");
            }
            EffectPortKind::Queue => {
                out.push_str("    queue_publish: Option<QueuePublishSlot>,\n");
                out.push_str("    queue_poll: Option<QueuePollSlot>,\n");
            }
            EffectPortKind::Cache => {
                out.push_str("    cache_get: Option<CacheGetSlot>,\n");
                out.push_str("    cache_put: Option<CachePutSlot>,\n");
                out.push_str("    cache_invalidate: Option<CacheInvalidateSlot>,\n");
            }
            EffectPortKind::Clock => {
                out.push_str("    clock_now: Option<ClockNowSlot>,\n");
            }
            EffectPortKind::Auth => {
                out.push_str("    auth_verify: Option<AuthVerifySlot>,\n");
            }
            EffectPortKind::Observe => {
                out.push_str("    observe_event: Option<ObserveEventSlot>,\n");
                out.push_str("    observe_counter: Option<ObserveCounterSlot>,\n");
            }
        }
    }
    out.push_str("}\n\n");

    out.push_str("impl ProdHostAdapter {\n");
    out.push_str("    pub fn new() -> Self {\n        Self::default()\n    }\n");

    if effects.contains(&EffectPortKind::Db) {
        out.push_str(
            r#"
    /// Binds a `sqlx` / database query handler into the Zone C slot.
    pub fn with_db_query(mut self, slot: DbQuerySlot) -> Self {
        self.db_query = Some(slot);
        self
    }

    /// Binds a `sqlx` / database execute handler into the Zone C slot.
    pub fn with_db_execute(mut self, slot: DbExecuteSlot) -> Self {
        self.db_execute = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Http) {
        out.push_str(
            r#"
    /// Binds an `axum` / `reqwest` HTTP client handler into the Zone C slot.
    pub fn with_http_send(mut self, slot: HttpSendSlot) -> Self {
        self.http_send = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Queue) {
        out.push_str(
            r#"
    /// Binds an `rdkafka` / queue publish handler into the Zone C slot.
    pub fn with_queue_publish(mut self, slot: QueuePublishSlot) -> Self {
        self.queue_publish = Some(slot);
        self
    }

    /// Binds an `rdkafka` / queue poll handler into the Zone C slot.
    pub fn with_queue_poll(mut self, slot: QueuePollSlot) -> Self {
        self.queue_poll = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Cache) {
        out.push_str(
            r#"
    /// Binds a `redis` cache get handler into the Zone C slot.
    pub fn with_cache_get(mut self, slot: CacheGetSlot) -> Self {
        self.cache_get = Some(slot);
        self
    }

    /// Binds a `redis` cache put handler into the Zone C slot.
    pub fn with_cache_put(mut self, slot: CachePutSlot) -> Self {
        self.cache_put = Some(slot);
        self
    }

    /// Binds a `redis` cache invalidate handler into the Zone C slot.
    pub fn with_cache_invalidate(mut self, slot: CacheInvalidateSlot) -> Self {
        self.cache_invalidate = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Clock) {
        out.push_str(
            r#"
    /// Binds a host clock provider into the Zone C slot.
    pub fn with_clock_now(mut self, slot: ClockNowSlot) -> Self {
        self.clock_now = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Auth) {
        out.push_str(
            r#"
    /// Binds a JWT / OIDC auth verifier into the Zone C slot.
    pub fn with_auth_verify(mut self, slot: AuthVerifySlot) -> Self {
        self.auth_verify = Some(slot);
        self
    }
"#,
        );
    }
    if effects.contains(&EffectPortKind::Observe) {
        out.push_str(
            r#"
    /// Binds a structured telemetry event sink into the Zone C slot.
    pub fn with_observe_event(mut self, slot: ObserveEventSlot) -> Self {
        self.observe_event = Some(slot);
        self
    }

    /// Binds a metrics counter sink into the Zone C slot.
    pub fn with_observe_counter(mut self, slot: ObserveCounterSlot) -> Self {
        self.observe_counter = Some(slot);
        self
    }
"#,
        );
    }
    out.push_str("}\n");

    for effect in effects {
        match effect {
            EffectPortKind::Db => out.push_str(
                r#"
impl DbPort for ProdHostAdapter {
    fn query_bytes(
        &self,
        query_name: &str,
        params: &[(&str, &str)],
    ) -> Result<Option<Vec<u8>>, PortError> {
        let slot = self
            .db_query
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("DbPort::query_bytes slot unbound".to_owned()))?;
        run_contained("DbPort::query_bytes", || slot(query_name, params))
    }

    fn execute(
        &mut self,
        stmt_name: &str,
        key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError> {
        let slot = self
            .db_execute
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("DbPort::execute slot unbound".to_owned()))?;
        run_contained("DbPort::execute", || slot(stmt_name, key, payload))
    }
}
"#,
            ),
            EffectPortKind::Http => out.push_str(
                r#"
impl HttpPort for ProdHostAdapter {
    fn send(
        &mut self,
        method: &str,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<HttpResponse, PortError> {
        let slot = self
            .http_send
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("HttpPort::send slot unbound".to_owned()))?;
        run_contained("HttpPort::send", || slot(method, path, headers, body))
    }
}
"#,
            ),
            EffectPortKind::Queue => out.push_str(
                r#"
impl QueuePort for ProdHostAdapter {
    fn publish(
        &mut self,
        topic: &str,
        key: &str,
        payload: &[u8],
    ) -> Result<u64, PortError> {
        let slot = self.queue_publish.as_ref().ok_or_else(|| {
            PortError::Unavailable("QueuePort::publish slot unbound".to_owned())
        })?;
        run_contained("QueuePort::publish", || slot(topic, key, payload))
    }

    fn poll(&mut self, topic: &str) -> Result<Option<Vec<u8>>, PortError> {
        let slot = self
            .queue_poll
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("QueuePort::poll slot unbound".to_owned()))?;
        run_contained("QueuePort::poll", || slot(topic))
    }
}
"#,
            ),
            EffectPortKind::Cache => out.push_str(
                r#"
impl CachePort for ProdHostAdapter {
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>, PortError> {
        let slot = self
            .cache_get
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("CachePort::get slot unbound".to_owned()))?;
        run_contained("CachePort::get", || slot(key))
    }

    fn put(&mut self, key: &str, value: &[u8], ttl_ms: u64) -> Result<(), PortError> {
        let slot = self
            .cache_put
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("CachePort::put slot unbound".to_owned()))?;
        run_contained("CachePort::put", || slot(key, value, ttl_ms))
    }

    fn invalidate(&mut self, key: &str) -> Result<bool, PortError> {
        let slot = self.cache_invalidate.as_ref().ok_or_else(|| {
            PortError::Unavailable("CachePort::invalidate slot unbound".to_owned())
        })?;
        run_contained("CachePort::invalidate", || slot(key))
    }
}
"#,
            ),
            EffectPortKind::Clock => out.push_str(
                r#"
impl ClockPort for ProdHostAdapter {
    fn now_millis(&self) -> Result<u64, PortError> {
        let slot = self
            .clock_now
            .as_ref()
            .ok_or_else(|| PortError::Unavailable("ClockPort::now_millis slot unbound".to_owned()))?;
        run_contained("ClockPort::now_millis", || slot())
    }
}
"#,
            ),
            EffectPortKind::Auth => out.push_str(
                r#"
impl AuthPort for ProdHostAdapter {
    fn verify_token(
        &self,
        bearer_token: &str,
        required_scope: &str,
    ) -> Result<AuthPrincipal, PortError> {
        let slot = self.auth_verify.as_ref().ok_or_else(|| {
            PortError::Unavailable("AuthPort::verify_token slot unbound".to_owned())
        })?;
        run_contained("AuthPort::verify_token", || {
            slot(bearer_token, required_scope)
        })
    }
}
"#,
            ),
            EffectPortKind::Observe => out.push_str(
                r#"
impl ObservePort for ProdHostAdapter {
    fn record_event(
        &mut self,
        level: &str,
        name: &str,
        fields: &[(&str, &str)],
    ) -> Result<(), PortError> {
        let slot = self.observe_event.as_ref().ok_or_else(|| {
            PortError::Unavailable("ObservePort::record_event slot unbound".to_owned())
        })?;
        run_contained("ObservePort::record_event", || slot(level, name, fields))
    }

    fn increment_counter(&mut self, metric: &str, delta: u64) -> Result<(), PortError> {
        let slot = self.observe_counter.as_ref().ok_or_else(|| {
            PortError::Unavailable("ObservePort::increment_counter slot unbound".to_owned())
        })?;
        run_contained("ObservePort::increment_counter", || slot(metric, delta))
    }
}
"#,
            ),
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full_blueprint() -> ServiceBlueprint {
        let mut effects = BTreeSet::new();
        for effect in EffectPortKind::ALL {
            effects.insert(effect);
        }
        ServiceBlueprint {
            service_name: "OrderLedger".to_owned(),
            effects,
            operations: vec![
                (
                    "submit_order".to_owned(),
                    vec![
                        ("order_id".to_owned(), "&str".to_owned()),
                        ("payload".to_owned(), "&[u8]".to_owned()),
                    ],
                    "u64".to_owned(),
                ),
                (
                    "fetch_balance".to_owned(),
                    vec![("account_id".to_owned(), "&str".to_owned())],
                    "Option<Vec<u8>>".to_owned(),
                ),
            ],
        }
    }

    #[test]
    fn generates_all_seven_ports_with_zero_copy_borrows() {
        let bp = full_blueprint();
        let output = generate_decoupled_service_rust(&bp);

        for file in [
            &output.ports_rs,
            &output.service_rs,
            &output.sim_adapter_rs,
            &output.prod_adapter_rs,
        ] {
            assert!(file.starts_with("#![forbid(unsafe_code)]"));
            assert!(!file.contains(concat!("Hash", "Map")));
            assert!(!file.contains(concat!("Hash", "Set")));
        }

        for trait_name in [
            "pub trait DbPort",
            "pub trait HttpPort",
            "pub trait QueuePort",
            "pub trait CachePort",
            "pub trait ClockPort",
            "pub trait AuthPort",
            "pub trait ObservePort",
        ] {
            assert!(
                output.ports_rs.contains(trait_name),
                "missing {trait_name} in ports_rs"
            );
        }

        assert!(output.ports_rs.contains("pub enum PortError"));
        assert!(output.ports_rs.contains("&str"));
        assert!(output.ports_rs.contains("&[u8]"));
        assert!(
            output
                .ports_rs
                .contains("Result<Option<Vec<u8>>, PortError>")
        );
    }

    #[test]
    fn business_service_is_decoupled_from_concrete_middleware() {
        let bp = full_blueprint();
        let output = generate_decoupled_service_rust(&bp);

        assert!(
            output
                .service_rs
                .contains("pub struct OrderLedgerService<D, H, Q, C, K, A, O>")
        );
        assert!(output
            .service_rs
            .contains("pub fn submit_order(&mut self, order_id: &str, payload: &[u8]) -> Result<u64, PortError>"));
        assert!(output
            .service_rs
            .contains("pub fn fetch_balance(&mut self, account_id: &str) -> Result<Option<Vec<u8>>, PortError>"));

        for forbidden in ["sqlx", "axum", "rdkafka", "redis", "postgres", "kafka"] {
            assert!(
                !output.service_rs.to_ascii_lowercase().contains(forbidden),
                "service_rs must not couple to `{forbidden}`"
            );
        }
    }

    #[test]
    fn sim_adapter_uses_deterministic_btreemap_and_implements_all_ports() {
        let bp = full_blueprint();
        let output = generate_decoupled_service_rust(&bp);

        assert!(output.sim_adapter_rs.contains("pub struct SimAdapter"));
        assert!(output.sim_adapter_rs.contains("BTreeMap"));
        assert!(output.sim_adapter_rs.contains("VecDeque"));
        for impl_sig in [
            "impl DbPort for SimAdapter",
            "impl HttpPort for SimAdapter",
            "impl QueuePort for SimAdapter",
            "impl CachePort for SimAdapter",
            "impl ClockPort for SimAdapter",
            "impl AuthPort for SimAdapter",
            "impl ObservePort for SimAdapter",
        ] {
            assert!(
                output.sim_adapter_rs.contains(impl_sig),
                "missing `{impl_sig}`"
            );
        }
    }

    #[test]
    fn prod_adapter_enforces_zone_c_catch_unwind_containment() {
        let bp = full_blueprint();
        let output = generate_decoupled_service_rust(&bp);

        assert!(
            output
                .prod_adapter_rs
                .contains("pub struct ProdHostAdapter")
        );
        assert!(output.prod_adapter_rs.contains("catch_unwind"));
        assert!(output.prod_adapter_rs.contains("AssertUnwindSafe"));
        assert!(output.prod_adapter_rs.contains("PortError::PanicContained"));
        assert!(output.prod_adapter_rs.contains("sqlx"));
        assert!(output.prod_adapter_rs.contains("axum"));
        assert!(output.prod_adapter_rs.contains("rdkafka"));
        assert!(output.prod_adapter_rs.contains("redis"));

        for impl_sig in [
            "impl DbPort for ProdHostAdapter",
            "impl HttpPort for ProdHostAdapter",
            "impl QueuePort for ProdHostAdapter",
            "impl CachePort for ProdHostAdapter",
            "impl ClockPort for ProdHostAdapter",
            "impl AuthPort for ProdHostAdapter",
            "impl ObservePort for ProdHostAdapter",
        ] {
            assert!(
                output.prod_adapter_rs.contains(impl_sig),
                "missing `{impl_sig}`"
            );
        }
    }

    #[test]
    fn effect_pruning_omits_undeclared_ports() {
        let mut effects = BTreeSet::new();
        effects.insert(EffectPortKind::Db);
        effects.insert(EffectPortKind::Clock);

        let bp = ServiceBlueprint {
            service_name: "ledger_writer".to_owned(),
            effects,
            operations: vec![(
                "append_entry".to_owned(),
                vec![("entry".to_owned(), "&[u8]".to_owned())],
                "u64".to_owned(),
            )],
        };

        let output = generate_decoupled_service_rust(&bp);
        assert!(output.ports_rs.contains("pub trait DbPort"));
        assert!(output.ports_rs.contains("pub trait ClockPort"));
        assert!(!output.ports_rs.contains("pub trait HttpPort"));
        assert!(!output.ports_rs.contains("pub trait QueuePort"));
        assert!(!output.ports_rs.contains("pub trait CachePort"));
        assert!(!output.ports_rs.contains("pub trait AuthPort"));
        assert!(!output.ports_rs.contains("pub trait ObservePort"));

        assert!(
            output
                .service_rs
                .contains("pub struct LedgerWriterService<D, K>")
        );
        assert!(output.sim_adapter_rs.contains("impl DbPort for SimAdapter"));
        assert!(
            output
                .sim_adapter_rs
                .contains("impl ClockPort for SimAdapter")
        );
        assert!(
            !output
                .sim_adapter_rs
                .contains("impl HttpPort for SimAdapter")
        );
    }

    #[test]
    fn pure_service_with_no_effects_generates_unit_struct() {
        let bp = ServiceBlueprint {
            service_name: "FeeCalculatorService".to_owned(),
            effects: BTreeSet::new(),
            operations: vec![(
                "compute_fee".to_owned(),
                vec![("amount".to_owned(), "u64".to_owned())],
                "u64".to_owned(),
            )],
        };

        let output = generate_decoupled_service_rust(&bp);
        assert!(
            output
                .service_rs
                .contains("pub struct FeeCalculatorService;")
        );
        assert!(!output.service_rs.contains("FeeCalculatorServiceService"));
        assert!(output.ports_rs.contains("pub enum PortError"));
        assert!(!output.ports_rs.contains("pub trait "));
        assert!(output.sim_adapter_rs.contains("pub struct SimAdapter"));
        assert!(
            output
                .prod_adapter_rs
                .contains("pub struct ProdHostAdapter")
        );
    }

    #[test]
    fn sanitizes_rust_2024_reserved_keywords_and_is_deterministic() {
        let mut effects = BTreeSet::new();
        effects.insert(EffectPortKind::Cache);
        let reserved_2024 = concat!("ge", "n").to_owned();

        let bp = ServiceBlueprint {
            service_name: "cache-router".to_owned(),
            effects,
            operations: vec![(
                reserved_2024.clone(),
                vec![
                    ("type".to_owned(), "&str".to_owned()),
                    (reserved_2024, "&[u8]".to_owned()),
                ],
                "()".to_owned(),
            )],
        };

        let first = generate_decoupled_service_rust(&bp);
        let second = generate_decoupled_service_rust(&bp);
        assert_eq!(first, second);

        let expected_fn = format!(
            "pub fn {}_val(&mut self, type_val: &str, {}_val: &[u8])",
            concat!("ge", "n"),
            concat!("ge", "n")
        );
        assert!(first.service_rs.contains(&expected_fn));
    }

    #[test]
    fn parses_canonical_gift_effect_names() {
        for effect in EffectPortKind::ALL {
            assert_eq!(
                EffectPortKind::from_effect_name(effect.gift_effect_name()),
                Some(effect)
            );
        }
        assert_eq!(EffectPortKind::from_effect_name("Unknown"), None);
    }
}
