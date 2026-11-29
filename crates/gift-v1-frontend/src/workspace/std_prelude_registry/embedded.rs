// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(SPEC-M4)
// @spec(ADR-073:EB-3)

//! Compile-time embedded `std/*.gift` sources and deterministic top-level export scanner.

use serde::Serialize;
use std::collections::BTreeSet;

/// Compile-time embedded `.gift` source for all 42 canonical, helper, and core kernel
/// `std.*` standard-library modules.
pub fn embedded_std_source(module: &str) -> Option<&'static str> {
    match module {
        "std.ai" => Some(include_str!("../../../../../std/ai.gift")),
        "std.analytics" => Some(include_str!("../../../../../std/analytics.gift")),
        "std.auth" => Some(include_str!("../../../../../std/auth.gift")),
        "std.bytes" => Some(include_str!("../../../../../std/bytes.gift")),
        "std.cdc" => Some(include_str!("../../../../../std/cdc.gift")),
        "std.codec" => Some(include_str!("../../../../../std/codec.gift")),
        "std.collections" => Some(include_str!("../../../../../std/collections.gift")),
        "std.console" => Some(include_str!("../../../../../std/console.gift")),
        "std.core" => Some(include_str!("../../../../../std/core.gift")),
        "std.cps" => Some(include_str!("../../../../../std/cps.gift")),
        "std.cron" => Some(include_str!("../../../../../std/cron.gift")),
        "std.crypto" => Some(include_str!("../../../../../std/crypto.gift")),
        "std.db" => Some(include_str!("../../../../../std/db.gift")),
        "std.decimal" => Some(include_str!("../../../../../std/decimal.gift")),
        "std.env" => Some(include_str!("../../../../../std/env.gift")),
        "std.events" => Some(include_str!("../../../../../std/events.gift")),
        "std.ffi" => Some(include_str!("../../../../../std/ffi.gift")),
        "std.float" => Some(include_str!("../../../../../std/float.gift")),
        "std.fs" => Some(include_str!("../../../../../std/fs.gift")),
        "std.http" => Some(include_str!("../../../../../std/http.gift")),
        "std.json" => Some(include_str!("../../../../../std/json.gift")),
        "std.rational" => Some(include_str!("../../../../../std/rational.gift")),
        "std.interval" => Some(include_str!("../../../../../std/interval.gift")),
        "std.money" => Some(include_str!("../../../../../std/money.gift")),
        "std.uuid" => Some(include_str!("../../../../../std/uuid.gift")),
        "std.uri" => Some(include_str!("../../../../../std/uri.gift")),
        "std.encoding" => Some(include_str!("../../../../../std/encoding.gift")),
        "std.semver" => Some(include_str!("../../../../../std/semver.gift")),
        "std.problem" => Some(include_str!("../../../../../std/problem.gift")),
        "std.datetime" => Some(include_str!("../../../../../std/datetime.gift")),
        "std.ulid" => Some(include_str!("../../../../../std/ulid.gift")),
        "std.csv" => Some(include_str!("../../../../../std/csv.gift")),
        "std.json_patch" => Some(include_str!("../../../../../std/json_patch.gift")),
        "std.trace" => Some(include_str!("../../../../../std/trace.gift")),
        "std.cloudevents" => Some(include_str!("../../../../../std/cloudevents.gift")),
        "std.http_link" => Some(include_str!("../../../../../std/http_link.gift")),
        "std.unicode_guard" => Some(include_str!("../../../../../std/unicode_guard.gift")),
        "std.math" => Some(include_str!("../../../../../std/math.gift")),
        "std.mem" => Some(include_str!("../../../../../std/mem.gift")),
        "std.net" => Some(include_str!("../../../../../std/net.gift")),
        "std.observe" => Some(include_str!("../../../../../std/observe.gift")),
        "std.path" => Some(include_str!("../../../../../std/path.gift")),
        "std.process" => Some(include_str!("../../../../../std/process.gift")),
        "std.rand" => Some(include_str!("../../../../../std/rand.gift")),
        "std.reconcile" => Some(include_str!("../../../../../std/reconcile.gift")),
        "std.regex" => Some(include_str!("../../../../../std/regex.gift")),
        "std.saga" => Some(include_str!("../../../../../std/saga.gift")),
        "std.search" => Some(include_str!("../../../../../std/search.gift")),
        "std.security" => Some(include_str!("../../../../../std/security.gift")),
        "std.simd" => Some(include_str!("../../../../../std/simd.gift")),
        "std.stream" => Some(include_str!("../../../../../std/stream.gift")),
        "std.sync" => Some(include_str!("../../../../../std/sync.gift")),
        "std.task" => Some(include_str!("../../../../../std/task.gift")),
        "std.test" => Some(include_str!("../../../../../std/test.gift")),
        "std.text" => Some(include_str!("../../../../../std/text.gift")),
        "std.time" => Some(include_str!("../../../../../std/time.gift")),
        "std.ui" => Some(include_str!("../../../../../std/ui.gift")),
        "std.units" => Some(include_str!("../../../../../std/units.gift")),
        _ => None,
    }
}

/// Top-level exported symbols extracted deterministically from an embedded `std/*.gift` module.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct StdModuleExports {
    /// Canonical module path (e.g. `"std.core"`, `"std.security"`, `"std.db"`).
    pub module: String,
    /// Top-level `type` declarations exported by the module.
    pub types: Vec<String>,
    /// Top-level `fn` declarations exported by the module.
    pub fns: Vec<String>,
    /// Top-level `port` declarations exported by the module.
    pub ports: Vec<String>,
    /// Top-level `unit` declarations exported by the module.
    pub units: Vec<String>,
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut in_str = false;
    let mut escaped = false;
    let mut idx = 0usize;
    while idx < bytes.len() {
        let b = bytes[idx];
        if in_str {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_str = false;
            }
        } else if b == b'"' {
            in_str = true;
        } else if b == b'/' && idx + 1 < bytes.len() && bytes[idx + 1] == b'/' {
            return &line[..idx];
        }
        idx += 1;
    }
    line
}

fn extract_decl_ident(after_keyword: &str) -> Option<&str> {
    let first = after_keyword.bytes().next()?;
    if !first.is_ascii_whitespace() {
        return None;
    }
    let trimmed = after_keyword.trim_start();
    let bytes = trimmed.as_bytes();
    let mut end = 0usize;
    while end < bytes.len() {
        let b = bytes[end];
        if b.is_ascii_alphanumeric() || b == b'_' {
            end += 1;
        } else {
            break;
        }
    }
    if end == 0 {
        None
    } else {
        Some(&trimmed[..end])
    }
}

fn update_brace_depth(code: &str, depth: &mut usize) {
    let mut in_str = false;
    let mut escaped = false;
    for ch in code.chars() {
        if in_str {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_str = false;
            }
        } else {
            match ch {
                '"' => in_str = true,
                '{' => *depth = depth.saturating_add(1),
                '}' => *depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
}

/// Deterministically scans the compile-time embedded `std/*.gift` source for top-level
/// `type`, `fn`, `port`, and `unit` declarations.
pub fn extract_std_exports(module: &str) -> Option<StdModuleExports> {
    let source = embedded_std_source(module)?;
    let mut types = Vec::new();
    let mut fns = Vec::new();
    let mut ports = Vec::new();
    let mut units = Vec::new();

    let mut seen_types: BTreeSet<String> = BTreeSet::new();
    let mut seen_fns: BTreeSet<String> = BTreeSet::new();
    let mut seen_ports: BTreeSet<String> = BTreeSet::new();
    let mut seen_units: BTreeSet<String> = BTreeSet::new();

    let mut brace_depth = 0usize;
    for raw_line in source.lines() {
        let code = strip_line_comment(raw_line);
        if brace_depth == 0 {
            let trimmed = code.trim();
            if let Some(rest) = trimmed.strip_prefix("type") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_types.insert(owned.clone()) {
                        types.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("fn") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_fns.insert(owned.clone()) {
                        fns.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("port") {
                if let Some(ident) = extract_decl_ident(rest) {
                    let owned = ident.to_string();
                    if seen_ports.insert(owned.clone()) {
                        ports.push(owned);
                    }
                }
            } else if let Some(rest) = trimmed.strip_prefix("unit")
                && let Some(ident) = extract_decl_ident(rest)
            {
                let owned = ident.to_string();
                if seen_units.insert(owned.clone()) {
                    units.push(owned);
                }
            }
        }
        update_brace_depth(code, &mut brace_depth);
    }

    Some(StdModuleExports {
        module: module.to_string(),
        types,
        fns,
        ports,
        units,
    })
}
