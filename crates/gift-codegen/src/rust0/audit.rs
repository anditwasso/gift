// SPDX-License-Identifier: MPL-2.0
//! 16-rule (`R01`–`R16`) + Zone A/B/C `10,000 bps` static quality auditor and panic/DAG verifiers.

use std::collections::BTreeSet;

use super::workspace::{DEFAULT_AUDITED_HOST_CRATES, PanicIsolationMode, RustZoneProfile};
use super::{EjectedWorkspace, MASTERPIECE_MAX_BPS, MASTERPIECE_RULE_COUNT};

/// A single hard-invariant violation detected by [`audit_rust0_masterpiece`] or [`audit_rust0_for_zone`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct AuditViolation {
    pub rule_id: &'static str,
    pub diag_code: &'static str,
    pub message: String,
}

/// Deterministic `10,000 bps` audit report across Rust-0 quality and zone rules.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct MasterpieceAuditReport {
    pub score_bps: u32,
    pub rules_passed: u32,
    pub total_rules: u32,
    pub violations: Vec<AuditViolation>,
}

impl MasterpieceAuditReport {
    /// Returns `true` iff all evaluated rules pass with a perfect `10_000 bps` score.
    #[must_use]
    pub const fn is_masterpiece(&self) -> bool {
        self.score_bps == MASTERPIECE_MAX_BPS && self.violations.is_empty()
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
enum LexToken {
    Ident(String),
    Lifetime(String),
    ColonColon,
    Arrow,
    Punct(char),
    Literal,
}

enum AuditCheck {
    Custom(fn(&str, &str, &[LexToken]) -> Option<String>),
}

struct AuditRule {
    id: &'static str,
    diag: &'static str,
    check: AuditCheck,
}

const AUDIT_RULES: &[AuditRule] = &[
    AuditRule {
        id: "R01",
        diag: "E-CGN-P1-UNSAFE",
        check: AuditCheck::Custom(check_r01_forbid_unsafe_header),
    },
    AuditRule {
        id: "R02",
        diag: "E-CGN-P1-UNSAFE-BLOCK",
        check: AuditCheck::Custom(check_r02_unsafe_or_raw_ptr),
    },
    AuditRule {
        id: "R03",
        diag: "E-CGN-P1-SUPPRESSED-WARNING",
        check: AuditCheck::Custom(check_r03_suppression_attrs),
    },
    AuditRule {
        id: "R04",
        diag: "E-CGN-P1-UNWRAP-PANIC",
        check: AuditCheck::Custom(check_r04_unwrap_expect),
    },
    AuditRule {
        id: "R05",
        diag: "E-CGN-P1-INCOMPLETE-STUB",
        check: AuditCheck::Custom(check_r05_panic_stub_macros),
    },
    AuditRule {
        id: "R06",
        diag: "E-CGN-P1-TRANSMUTE",
        check: AuditCheck::Custom(check_r06_transmute_dyn_forget),
    },
    AuditRule {
        id: "R07",
        diag: "E-CGN-P1-NONDET-HASH",
        check: AuditCheck::Custom(check_r07_nondet_hash),
    },
    AuditRule {
        id: "R08",
        diag: "E-CGN-P1-INTERMEDIATE-VEC",
        check: AuditCheck::Custom(check_r08_intermediate_vec),
    },
    AuditRule {
        id: "R09",
        diag: "E-CGN-P1-LINEAR-SCAN",
        check: AuditCheck::Custom(check_r09_linear_scan),
    },
    AuditRule {
        id: "R10",
        diag: "E-CGN-P1-REDUNDANT-CLONE",
        check: AuditCheck::Custom(check_r10_redundant_clone),
    },
    AuditRule {
        id: "R11",
        diag: "E-CGN-P1-ENUM-REPR",
        check: AuditCheck::Custom(check_r11_enum_repr),
    },
    AuditRule {
        id: "R12",
        diag: "E-CGN-P1-LAYOUT-CONTRACT",
        check: AuditCheck::Custom(check_r12_layout_contract),
    },
    AuditRule {
        id: "R13",
        diag: "E-CGN-P1-CONST-FN-MISSED",
        check: AuditCheck::Custom(check_r13_const_new),
    },
    AuditRule {
        id: "R14",
        diag: "E-CGN-P1-ERROR-NOSTD",
        check: AuditCheck::Custom(check_r14_error_nostd),
    },
    AuditRule {
        id: "R15",
        diag: "E-CGN-P1-PEDANTIC-ATTR",
        check: AuditCheck::Custom(check_r15_pedantic_attrs),
    },
    AuditRule {
        id: "R16",
        diag: "E-CGN-P1-UNBALANCED-RUST",
        check: AuditCheck::Custom(check_r16_delimiters_and_hygiene),
    },
];

const ZONE_A_RULES: &[AuditRule] = &[
    AuditRule {
        id: "ZA01",
        diag: "E-W2-NOSTD-REQUIRED",
        check: AuditCheck::Custom(check_za01_nostd_header),
    },
    AuditRule {
        id: "ZA02",
        diag: "E-W2-STD-FORBIDDEN",
        check: AuditCheck::Custom(check_za02_no_std_or_alloc),
    },
    AuditRule {
        id: "ZA03",
        diag: "E-W2-UNWIND-FORBIDDEN",
        check: AuditCheck::Custom(check_no_catch_unwind),
    },
];

const ZONE_B_RULES: &[AuditRule] = &[
    AuditRule {
        id: "ZB01",
        diag: "E-W2-UNWIND-FORBIDDEN",
        check: AuditCheck::Custom(check_no_catch_unwind),
    },
    AuditRule {
        id: "ZB02",
        diag: "E-W2-STD-IO-FORBIDDEN",
        check: AuditCheck::Custom(check_zb02_no_host_std_io),
    },
];

const ZONE_C_RULES: &[AuditRule] = &[
    AuditRule {
        id: "ZC01",
        diag: "E-CGN-ZONEC-UNWIND-POLICY",
        check: AuditCheck::Custom(check_zc01_unwind_firewall_policy),
    },
    AuditRule {
        id: "ZC02",
        diag: "E-CGN-ZONEC-TAINT-BOUNDARY",
        check: AuditCheck::Custom(check_zc02_taint_boundary),
    },
];

fn run_audit_rules(src: &str, extra_rules: &[AuditRule]) -> MasterpieceAuditReport {
    let stripped = strip_comments_and_literals(src);
    let tokens = tokenize_rust_code(src);
    let total_rules =
        MASTERPIECE_RULE_COUNT.saturating_add(u32::try_from(extra_rules.len()).unwrap_or(0));
    let violations: Vec<AuditViolation> = AUDIT_RULES
        .iter()
        .chain(extra_rules.iter())
        .filter_map(|rule| {
            let message = match rule.check {
                AuditCheck::Custom(f) => f(src, &stripped, &tokens),
            }?;
            Some(AuditViolation {
                rule_id: rule.id,
                diag_code: rule.diag,
                message,
            })
        })
        .collect();
    let passed = total_rules.saturating_sub(u32::try_from(violations.len()).unwrap_or(total_rules));
    MasterpieceAuditReport {
        score_bps: (passed * MASTERPIECE_MAX_BPS) / total_rules,
        rules_passed: passed,
        total_rules,
        violations,
    }
}

/// Audits generated Rust-0 source code against all 16 hard Clippy Pedantic and
/// Rust-0 quality invariants (`R01`–`R16`) using token- and identifier-boundary-aware
/// scanning, returning a deterministic score out of `10,000 bps`.
#[must_use]
pub fn audit_rust0_masterpiece(src: &str) -> MasterpieceAuditReport {
    run_audit_rules(src, &[])
}

/// Audits generated Rust-0 source code against all 16 base invariants plus
/// zone-specific rules for [`RustZoneProfile::ZoneA`], [`RustZoneProfile::ZoneB`],
/// or [`RustZoneProfile::ZoneC`].
#[must_use]
pub fn audit_rust0_for_zone(src: &str, zone: RustZoneProfile) -> MasterpieceAuditReport {
    let zone_rules = match zone {
        RustZoneProfile::ZoneA => ZONE_A_RULES,
        RustZoneProfile::ZoneB => ZONE_B_RULES,
        RustZoneProfile::ZoneC => ZONE_C_RULES,
    };
    run_audit_rules(src, zone_rules)
}

#[must_use]
fn toml_declares_panic_strategy(toml_src: &str, strategy: &str) -> bool {
    for raw in toml_src.lines() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if let Some((k, v)) = line.split_once('=')
            && k.trim() == "panic"
        {
            let val = v.trim().trim_matches('"');
            if val == strategy {
                return true;
            }
        }
    }
    false
}

/// Validates that `Cargo.toml` panic strategy and Zone C host source obey the
/// chosen [`PanicIsolationMode`], strictly rejecting `panic = \"abort\"` + `catch_unwind`
/// coexistence (`P0-1`).
///
/// # Errors
/// Returns an error if `panic = \"abort\"` coexists with `catch_unwind`, or if `cargo_toml`
/// and `host_src` violate the invariants of `mode`.
pub fn check_panic_isolation_contract(
    cargo_toml: &str,
    host_src: &str,
    mode: PanicIsolationMode,
) -> Result<(), String> {
    let has_abort = toml_declares_panic_strategy(cargo_toml, "abort");
    let has_unwind = toml_declares_panic_strategy(cargo_toml, "unwind");
    let tokens = tokenize_rust_code(host_src);
    let uses_catch_unwind = has_ident(&tokens, "catch_unwind");
    if has_abort && uses_catch_unwind {
        return Err(String::from(
            "Cargo `panic = \"abort\"` cannot coexist with Zone C `catch_unwind` (P0-1)",
        ));
    }
    match mode {
        PanicIsolationMode::InProcessUnwindFirewall => {
            if has_abort {
                return Err(String::from(
                    "`InProcessUnwindFirewall` forbids `panic = \"abort\"` (P0-1)",
                ));
            }
            if !uses_catch_unwind {
                return Err(String::from(
                    "`InProcessUnwindFirewall` requires a Zone C `catch_unwind` boundary (P0-1)",
                ));
            }
            if !has_unwind {
                return Err(String::from(
                    "`InProcessUnwindFirewall` requires explicit `panic = \"unwind\"` in Cargo.toml (P0-1)",
                ));
            }
        }
        PanicIsolationMode::OutOfProcessSandbox => {
            if uses_catch_unwind {
                return Err(String::from(
                    "`OutOfProcessSandbox` must not rely on in-process `catch_unwind` (P0-1)",
                ));
            }
        }
    }
    Ok(())
}

/// Validates [`PanicIsolationMode`] across an emitted [`EjectedWorkspace`] (`P0-1`).
///
/// # Errors
/// Returns an error if `Cargo.toml` or `host_runtime/src/main.rs` is missing from `workspace`,
/// or if [`check_panic_isolation_contract`] rejects the workspace.
pub fn verify_panic_isolation_mode(
    workspace: &EjectedWorkspace,
    mode: PanicIsolationMode,
) -> Result<(), String> {
    let cargo_toml = workspace
        .files
        .get("Cargo.toml")
        .ok_or_else(|| String::from("workspace missing root `Cargo.toml`"))?;
    let host_src = workspace
        .files
        .get("host_runtime/src/main.rs")
        .ok_or_else(|| String::from("workspace missing `host_runtime/src/main.rs`"))?;
    check_panic_isolation_contract(cargo_toml, host_src, mode)
}

/// Verifies the 3-Zone Acyclic Workspace dependency DAG using an explicit
/// allowlist of audited Tier 2 Zone C host crates (`P0-7`) and checks that
/// `panic = \"abort\"` never coexists with `catch_unwind` (`P0-1`).
#[must_use]
pub fn verify_three_zone_acyclic_deps_with_host_allowlist(
    workspace: &EjectedWorkspace,
    allowed_host_crates: &[&str],
) -> bool {
    let (Some(c), Some(a), Some(h)) = (
        workspace.files.get("core_domain/Cargo.toml"),
        workspace.files.get("app_workflow/Cargo.toml"),
        workspace.files.get("host_runtime/Cargo.toml"),
    ) else {
        return false;
    };
    let (core, app, host) = (
        parse_toml_dependency_keys(c),
        parse_toml_dependency_keys(a),
        parse_toml_dependency_keys(h),
    );
    let host_deps_ok = host.contains("core_domain")
        && host.contains("app_workflow")
        && !host.contains("host_runtime")
        && host.iter().all(|dep| {
            dep == "core_domain"
                || dep == "app_workflow"
                || allowed_host_crates.contains(&dep.as_str())
        });
    let panic_pair_ok = match (
        workspace.files.get("Cargo.toml"),
        workspace.files.get("host_runtime/src/main.rs"),
    ) {
        (Some(root_toml), Some(host_src)) => {
            let tokens = tokenize_rust_code(host_src);
            !(toml_declares_panic_strategy(root_toml, "abort")
                && has_ident(&tokens, "catch_unwind"))
        }
        _ => true,
    };
    core.is_empty()
        && app.len() == 1
        && app.contains("core_domain")
        && host_deps_ok
        && panic_pair_ok
}

/// Verifies the 3-Zone Acyclic Workspace dependency DAG (`P0-7`), permitting
/// audited Tier 2 Zone C host crates in [`DEFAULT_AUDITED_HOST_CRATES`].
#[must_use]
pub fn verify_three_zone_acyclic_deps(workspace: &EjectedWorkspace) -> bool {
    verify_three_zone_acyclic_deps_with_host_allowlist(workspace, DEFAULT_AUDITED_HOST_CRATES)
}

fn parse_toml_dependency_keys(toml_src: &str) -> BTreeSet<String> {
    let (mut deps, mut in_deps) = (BTreeSet::new(), false);
    for line in toml_src
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
    {
        if line.starts_with('[') {
            in_deps = line == "[dependencies]";
        } else if in_deps
            && let Some((k, _)) = line.split_once('=')
            && !k.trim().is_empty()
        {
            deps.insert(String::from(k.trim()));
        }
    }
    deps
}

fn has_prev_attr(lines: &[&str], idx: usize, lookback: usize, pred: impl Fn(&str) -> bool) -> bool {
    lines[idx.saturating_sub(lookback)..idx]
        .iter()
        .any(|p| pred(p.trim()))
}

fn find_line_violation(
    stripped: &str,
    check: impl Fn(&[&str], usize, &str) -> Option<String>,
) -> Option<String> {
    let lines: Vec<&str> = stripped.lines().collect();
    lines
        .iter()
        .enumerate()
        .find_map(|(i, l)| check(&lines, i, l.trim()))
}

fn is_ident(tok: &LexToken, name: &str) -> bool {
    matches!(tok, LexToken::Ident(s) if s == name)
}

fn has_ident(tokens: &[LexToken], name: &str) -> bool {
    tokens.iter().any(|t| is_ident(t, name))
}

fn has_path(tokens: &[LexToken], segments: &[&str]) -> bool {
    if segments.is_empty() {
        return false;
    }
    let width = segments.len() * 2 - 1;
    tokens.windows(width).any(|w| {
        for (idx, seg) in segments.iter().enumerate() {
            if !w.get(idx * 2).is_some_and(|t| is_ident(t, seg)) {
                return false;
            }
            if idx + 1 < segments.len() && w.get(idx * 2 + 1) != Some(&LexToken::ColonColon) {
                return false;
            }
        }
        true
    })
}

fn has_method_call(tokens: &[LexToken], method: &str) -> bool {
    tokens.windows(3).any(|w| {
        w.first() == Some(&LexToken::Punct('.'))
            && w.get(1).is_some_and(|t| is_ident(t, method))
            && w.get(2) == Some(&LexToken::Punct('('))
    })
}

fn has_macro_call(tokens: &[LexToken], macro_name: &str) -> bool {
    tokens.windows(2).any(|w| {
        w.first().is_some_and(|t| is_ident(t, macro_name))
            && w.get(1) == Some(&LexToken::Punct('!'))
    })
}

fn has_inner_attr_ident(tokens: &[LexToken], attr_name: &str) -> bool {
    tokens.windows(5).any(|w| {
        w.first() == Some(&LexToken::Punct('#'))
            && w.get(1) == Some(&LexToken::Punct('!'))
            && w.get(2) == Some(&LexToken::Punct('['))
            && w.get(3).is_some_and(|t| is_ident(t, attr_name))
            && w.get(4) == Some(&LexToken::Punct(']'))
    })
}

fn has_inner_attr_call(tokens: &[LexToken], attr_name: &str, arg_ident: &str) -> bool {
    tokens.windows(8).any(|w| {
        w.first() == Some(&LexToken::Punct('#'))
            && w.get(1) == Some(&LexToken::Punct('!'))
            && w.get(2) == Some(&LexToken::Punct('['))
            && w.get(3).is_some_and(|t| is_ident(t, attr_name))
            && w.get(4) == Some(&LexToken::Punct('('))
            && w.get(5).is_some_and(|t| is_ident(t, arg_ident))
            && w.get(6) == Some(&LexToken::Punct(')'))
            && w.get(7) == Some(&LexToken::Punct(']'))
    })
}

fn check_r01_forbid_unsafe_header(
    _raw: &str,
    _stripped: &str,
    tokens: &[LexToken],
) -> Option<String> {
    (!has_inner_attr_call(tokens, "forbid", "unsafe_code"))
        .then(|| String::from("missing crate-level `#![forbid(unsafe_code)]` header"))
}

fn check_r02_unsafe_or_raw_ptr(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    if has_ident(tokens, "unsafe") {
        return Some(String::from(
            "forbidden `unsafe` token found in generated Rust-0 code",
        ));
    }
    if has_path(tokens, &["std", "ptr"]) || has_path(tokens, &["core", "ptr"]) {
        return Some(String::from(
            "forbidden raw pointer module path (`std::ptr`/`core::ptr`) found",
        ));
    }
    None
}

fn check_r03_suppression_attrs(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    let mut i = 0usize;
    while i < tokens.len() {
        if tokens.get(i) == Some(&LexToken::Punct('#')) {
            let mut j = i + 1;
            if tokens.get(j) == Some(&LexToken::Punct('!')) {
                j += 1;
            }
            if tokens.get(j) == Some(&LexToken::Punct('[')) {
                let attr_start = j + 1;
                let mut depth = 1usize;
                let mut k = attr_start;
                while k < tokens.len() && depth > 0 {
                    match tokens.get(k) {
                        Some(LexToken::Punct('[')) => depth += 1,
                        Some(LexToken::Punct(']')) => depth -= 1,
                        _ => {}
                    }
                    k += 1;
                }
                let attr_end = k.saturating_sub(1);
                if let Some(body) = tokens.get(attr_start..attr_end)
                    && let Some(first) = body.first()
                {
                    if is_ident(first, "allow") || is_ident(first, "expect") {
                        return Some(String::from(
                            "forbidden `#[allow(...)]`/`#[expect(...)]` suppression attribute found",
                        ));
                    }
                    if is_ident(first, "cfg_attr")
                        && body.windows(2).any(|w| {
                            w.first()
                                .is_some_and(|t| is_ident(t, "allow") || is_ident(t, "expect"))
                                && w.get(1) == Some(&LexToken::Punct('('))
                        })
                    {
                        return Some(String::from(
                            "forbidden `#[cfg_attr(..., allow/expect(...))]` suppression attribute found",
                        ));
                    }
                }
                i = k;
                continue;
            }
        }
        i += 1;
    }
    None
}

fn check_r04_unwrap_expect(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    (has_method_call(tokens, "unwrap") || has_method_call(tokens, "expect"))
        .then(|| String::from("forbidden `.unwrap()` or `.expect()` call found"))
}

fn check_r05_panic_stub_macros(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    const MACROS: &[&str] = &["todo", "unimplemented", "panic", "unreachable"];
    MACROS.iter().any(|m| has_macro_call(tokens, m)).then(|| {
        String::from("forbidden `todo!`/`unimplemented!`/`panic!`/`unreachable!` macro found")
    })
}

fn check_r06_transmute_dyn_forget(
    _raw: &str,
    _stripped: &str,
    tokens: &[LexToken],
) -> Option<String> {
    if has_ident(tokens, "transmute") || has_ident(tokens, "dyn") {
        return Some(String::from(
            "forbidden `transmute` or `dyn` dynamic dispatch token found",
        ));
    }
    if has_path(tokens, &["mem", "forget"]) {
        return Some(String::from("forbidden `mem::forget` leak primitive found"));
    }
    None
}

fn check_r07_nondet_hash(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    const FORBIDDEN: &[&str] = &["HashMap", "HashSet", "RandomState", "DefaultHasher"];
    FORBIDDEN.iter().any(|w| has_ident(tokens, w)).then(|| {
        String::from(
            "forbidden non-deterministic `HashMap`/`HashSet`/`RandomState`/`DefaultHasher` found",
        )
    })
}

fn check_r08_intermediate_vec(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    tokens
        .windows(6)
        .any(|w| {
            w.first() == Some(&LexToken::Punct('.'))
                && w.get(1).is_some_and(|t| is_ident(t, "collect"))
                && w.get(2) == Some(&LexToken::ColonColon)
                && w.get(3) == Some(&LexToken::Punct('<'))
                && w.get(4).is_some_and(|t| is_ident(t, "Vec"))
                && w.get(5) == Some(&LexToken::Punct('<'))
        })
        .then(|| String::from("forbidden intermediate `.collect::<Vec<_>>` allocation found"))
}

fn check_r09_linear_scan(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    tokens
        .windows(7)
        .any(|w| {
            w.first() == Some(&LexToken::Punct('.'))
                && w.get(1).is_some_and(|t| is_ident(t, "iter"))
                && w.get(2) == Some(&LexToken::Punct('('))
                && w.get(3) == Some(&LexToken::Punct(')'))
                && w.get(4) == Some(&LexToken::Punct('.'))
                && w.get(5).is_some_and(|t| is_ident(t, "find"))
                && w.get(6) == Some(&LexToken::Punct('('))
        })
        .then(|| String::from("forbidden `.iter().find(` linear scan found"))
}

fn check_r10_redundant_clone(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    tokens
        .windows(8)
        .any(|w| {
            w.first() == Some(&LexToken::Punct('.'))
                && w.get(1).is_some_and(|t| is_ident(t, "iter"))
                && w.get(2) == Some(&LexToken::Punct('('))
                && w.get(3) == Some(&LexToken::Punct(')'))
                && w.get(4) == Some(&LexToken::Punct('.'))
                && w.get(5).is_some_and(|t| is_ident(t, "cloned"))
                && w.get(6) == Some(&LexToken::Punct('('))
                && w.get(7) == Some(&LexToken::Punct(')'))
        })
        .then(|| String::from("forbidden redundant `.iter().cloned()` found"))
}

fn check_r11_enum_repr(_raw: &str, stripped: &str, _tokens: &[LexToken]) -> Option<String> {
    find_line_violation(stripped, |lines, idx, t| {
        if !t.starts_with("pub enum ") {
            return None;
        }
        let fieldless = lines
            .get(idx + 1..)
            .unwrap_or(&[])
            .iter()
            .map(|l| l.trim())
            .take_while(|b| !b.starts_with('}'))
            .all(|b| !b.contains('(') && !b.contains('{'));
        (fieldless
            && !has_prev_attr(lines, idx, 4, |p| {
                p.contains("#[repr(u8)]") || p.contains("#[repr(i64)]")
            }))
        .then(|| format!("fieldless enum `{t}` is missing `#[repr(u8)]`"))
    })
}

fn check_r12_layout_contract(_raw: &str, stripped: &str, _tokens: &[LexToken]) -> Option<String> {
    find_line_violation(stripped, |lines, idx, t| {
        if !t.starts_with("pub struct ") {
            return None;
        }
        if t.contains('(')
            && t.ends_with(");")
            && !has_prev_attr(lines, idx, 5, |p| p.contains("#[repr(transparent)]"))
        {
            return Some(format!(
                "unit newtype `{t}` is missing `#[repr(transparent)]`"
            ));
        }
        (t.contains("Design")
            && !has_prev_attr(lines, idx, 5, |p| {
                p.contains("repr(C, align(64))")
                    || (p.contains("repr(C)") && p.contains("align(64)"))
            }))
        .then(|| format!("design struct `{t}` is missing `#[repr(C, align(64))]`"))
    })
}

fn check_r13_const_new(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    tokens
        .windows(4)
        .any(|w| {
            w.first().is_some_and(|t| is_ident(t, "pub"))
                && w.get(1).is_some_and(|t| is_ident(t, "fn"))
                && w.get(2).is_some_and(|t| is_ident(t, "new"))
                && w.get(3) == Some(&LexToken::Punct('('))
        })
        .then(|| {
            String::from("pure constructor `pub fn new(...)` should be `pub const fn new(...)`")
        })
}

fn check_r14_error_nostd(_raw: &str, stripped: &str, tokens: &[LexToken]) -> Option<String> {
    const CHECKS: &[(&str, bool, &str)] = &[
        (
            "impl core::error::Error for ",
            false,
            "error enum is missing `impl core::error::Error`",
        ),
        (
            "impl core::fmt::Display for ",
            false,
            "error enum is missing `impl core::fmt::Display`",
        ),
        (
            "#[cold]",
            false,
            "error constructors are missing `#[cold]` attribute",
        ),
    ];
    if !stripped
        .lines()
        .any(|l| l.trim().starts_with("pub enum ") && l.contains("Error"))
    {
        return None;
    }
    if has_path(tokens, &["std", "error", "Error"]) {
        return Some(String::from(
            "error enum must implement `core::error::Error`, not `std::error::Error`",
        ));
    }
    CHECKS
        .iter()
        .find(|&&(n, forbid, _)| stripped.contains(n) == forbid)
        .map(|&(_, _, m)| String::from(m))
}

fn check_r15_pedantic_attrs(_raw: &str, stripped: &str, _tokens: &[LexToken]) -> Option<String> {
    if let Some(v) = find_line_violation(stripped, |lines, idx, t| {
        ((t.starts_with("pub fn ") || t.starts_with("pub const fn "))
            && t.contains("->")
            && !has_prev_attr(lines, idx, 4, |p| p.contains("#[must_use")))
        .then(|| format!("value-returning `{t}` is missing `#[must_use]`"))
    }) {
        return Some(v);
    }
    (stripped.contains("pub const fn new()") && !stripped.contains("impl Default for "))
        .then(|| String::from("type with zero-arg `pub const fn new()` is missing `impl Default`"))
}

fn check_r16_delimiters_and_hygiene(
    raw: &str,
    _stripped: &str,
    tokens: &[LexToken],
) -> Option<String> {
    const PAIRS: [(char, char); 3] = [(')', '('), (']', '['), ('}', '{')];
    if let Some((no, _)) = raw
        .lines()
        .enumerate()
        .find(|(_, l)| l.ends_with(' ') || l.ends_with('\t'))
    {
        return Some(format!("trailing whitespace detected on line {}", no + 1));
    }
    let mut stack = Vec::new();
    for tok in tokens {
        if let LexToken::Punct(ch) = *tok {
            if matches!(ch, '(' | '[' | '{') {
                stack.push(ch);
            } else if let Some(&(_, open)) = PAIRS.iter().find(|&&(c, _)| c == ch)
                && stack.pop() != Some(open)
            {
                return Some(format!("unbalanced `{ch}` delimiter"));
            }
        }
    }
    stack.pop().map(|u| format!("unclosed `{u}` delimiter"))
}

fn check_za01_nostd_header(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    (!has_inner_attr_ident(tokens, "no_std"))
        .then(|| String::from("Zone A crate is missing mandatory `#![no_std]` header"))
}

fn check_za02_no_std_or_alloc(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    let has_std_prefix = tokens.windows(2).any(|w| {
        w.first().is_some_and(|t| is_ident(t, "std")) && w.get(1) == Some(&LexToken::ColonColon)
    });
    let has_extern_std_or_alloc = tokens.windows(3).any(|w| {
        w.first().is_some_and(|t| is_ident(t, "extern"))
            && w.get(1).is_some_and(|t| is_ident(t, "crate"))
            && w.get(2)
                .is_some_and(|t| is_ident(t, "std") || is_ident(t, "alloc"))
    });
    (has_std_prefix || has_extern_std_or_alloc).then(|| {
        String::from("Zone A crate must not reference `std::` or `extern crate std/alloc`")
    })
}

fn check_no_catch_unwind(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    (has_ident(tokens, "catch_unwind") || has_ident(tokens, "AssertUnwindSafe"))
        .then(|| String::from("`catch_unwind`/`AssertUnwindSafe` is forbidden outside Zone C"))
}

fn check_zb02_no_host_std_io(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    const HOST_MODS: &[&str] = &["process", "fs", "net", "env"];
    HOST_MODS
        .iter()
        .any(|m| has_path(tokens, &["std", m]))
        .then(|| String::from("Zone B crate must not invoke `std::{process,fs,net,env}` directly"))
}

fn check_zc01_unwind_firewall_policy(
    raw: &str,
    _stripped: &str,
    tokens: &[LexToken],
) -> Option<String> {
    if !has_ident(tokens, "catch_unwind") {
        return None;
    }
    if raw.contains("panic = \"abort\"") && !raw.contains("forbidden under `panic = \"abort\"`") {
        return Some(String::from(
            "Zone C `catch_unwind` cannot coexist with `panic = \"abort\"` (G16-05)",
        ));
    }
    if !has_ident(tokens, "run_panic_firewall") {
        return Some(String::from(
            "Zone C `catch_unwind` must be confined to `run_panic_firewall` (G16-05)",
        ));
    }
    if !raw.contains("InProcessUnwindFirewall") && !raw.contains("panic = \"unwind\"") {
        return Some(String::from(
            "Zone C `catch_unwind` must explicitly document `InProcessUnwindFirewall` / `panic = \"unwind\"` policy (G16-05)",
        ));
    }
    None
}

fn check_zc02_taint_boundary(_raw: &str, _stripped: &str, tokens: &[LexToken]) -> Option<String> {
    let has_main = tokens.windows(2).any(|w| {
        w.first().is_some_and(|t| is_ident(t, "fn"))
            && w.get(1).is_some_and(|t| is_ident(t, "main"))
    });
    (has_main && !has_ident(tokens, "Untrusted")).then(|| {
        String::from("Zone C host entrypoint must declare `Untrusted<T>` ingress boundary")
    })
}

fn is_ident_continue_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_ident_start_byte(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn try_scan_raw_string(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    let prev_ok = start == 0
        || !bytes
            .get(start - 1)
            .is_some_and(|&b| is_ident_continue_byte(b));
    if !prev_ok {
        return None;
    }
    let prefix_len = match (bytes.get(start).copied(), bytes.get(start + 1).copied()) {
        (Some(b'r'), _) => 1usize,
        (Some(b'b' | b'c'), Some(b'r')) => 2usize,
        _ => return None,
    };
    let mut j = start + prefix_len;
    let mut hashes = 0usize;
    while j < len && bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    j += 1;
    while j < len {
        if bytes.get(j) == Some(&b'"') {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(j + 1 + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(j + 1 + hashes);
            }
        }
        j += 1;
    }
    Some(len)
}

fn try_scan_char_literal(src: &str, start: usize) -> Option<usize> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let quote_pos = match (bytes.get(start).copied(), bytes.get(start + 1).copied()) {
        (Some(b'\''), _) => start,
        (Some(b'b'), Some(b'\''))
            if start == 0
                || !bytes
                    .get(start - 1)
                    .is_some_and(|&b| is_ident_continue_byte(b)) =>
        {
            start + 1
        }
        _ => return None,
    };
    let mut j = quote_pos + 1;
    if bytes.get(j) == Some(&b'\\') {
        j += 1;
        while j < len && bytes.get(j) != Some(&b'\'') && bytes.get(j) != Some(&b'\n') {
            if bytes.get(j) == Some(&b'\\') {
                j += 2;
            } else {
                j += 1;
            }
        }
        return (bytes.get(j) == Some(&b'\'')).then_some(j + 1);
    }
    let ch = src.get(j..)?.chars().next()?;
    if ch == '\n' || ch == '\'' {
        return None;
    }
    let after_ch = j + ch.len_utf8();
    (bytes.get(after_ch) == Some(&b'\'')).then_some(after_ch + 1)
}

#[must_use]
fn tokenize_rust_code(src: &str) -> Vec<LexToken> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut tokens = Vec::with_capacity(len / 4);
    let mut i = 0usize;

    while i < len {
        let Some(&b) = bytes.get(i) else {
            break;
        };
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        // Line comment
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i += 2;
            while i < len && bytes.get(i) != Some(&b'\n') {
                i += 1;
            }
            continue;
        }
        // Nested block comment
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            let mut depth = 1usize;
            i += 2;
            while i < len && depth > 0 {
                match (bytes.get(i).copied(), bytes.get(i + 1).copied()) {
                    (Some(b'/'), Some(b'*')) => {
                        depth += 1;
                        i += 2;
                    }
                    (Some(b'*'), Some(b'/')) => {
                        depth -= 1;
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            continue;
        }
        // Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        if let Some(end) = try_scan_raw_string(bytes, i) {
            tokens.push(LexToken::Literal);
            i = end;
            continue;
        }
        // Normal / byte / C string literal
        let str_start = match (b, bytes.get(i + 1).copied()) {
            (b'"', _) => Some(i + 1),
            (b'b' | b'c', Some(b'"'))
                if i == 0
                    || !bytes
                        .get(i - 1)
                        .is_some_and(|&prev| is_ident_continue_byte(prev)) =>
            {
                Some(i + 2)
            }
            _ => None,
        };
        if let Some(mut j) = str_start {
            while j < len {
                if bytes.get(j) == Some(&b'\\') && j + 1 < len {
                    j += 2;
                    continue;
                }
                if bytes.get(j) == Some(&b'"') {
                    j += 1;
                    break;
                }
                j += 1;
            }
            tokens.push(LexToken::Literal);
            i = j;
            continue;
        }
        // Char or byte-char literal
        if let Some(end) = try_scan_char_literal(src, i) {
            tokens.push(LexToken::Literal);
            i = end;
            continue;
        }
        // Lifetime: 'a, 'static, '_
        if b == b'\'' && bytes.get(i + 1).is_some_and(|&c| is_ident_start_byte(c)) {
            let start = i + 1;
            let mut j = start;
            while j < len && bytes.get(j).is_some_and(|&c| is_ident_continue_byte(c)) {
                j += 1;
            }
            if let Some(name) = src.get(start..j) {
                tokens.push(LexToken::Lifetime(String::from(name)));
            }
            i = j;
            continue;
        }
        // Raw identifier: r#ident
        if b == b'r'
            && bytes.get(i + 1) == Some(&b'#')
            && bytes.get(i + 2).is_some_and(|&c| is_ident_start_byte(c))
        {
            let mut j = i + 2;
            while j < len && bytes.get(j).is_some_and(|&c| is_ident_continue_byte(c)) {
                j += 1;
            }
            if let Some(raw_id) = src.get(i..j) {
                tokens.push(LexToken::Ident(String::from(raw_id)));
            }
            i = j;
            continue;
        }
        // Identifier or keyword
        if is_ident_start_byte(b) {
            let start = i;
            let mut j = i + 1;
            while j < len && bytes.get(j).is_some_and(|&c| is_ident_continue_byte(c)) {
                j += 1;
            }
            if let Some(ident) = src.get(start..j) {
                tokens.push(LexToken::Ident(String::from(ident)));
            }
            i = j;
            continue;
        }
        // Numeric literal
        if b.is_ascii_digit() {
            let mut j = i + 1;
            while j < len && bytes.get(j).is_some_and(|&c| is_ident_continue_byte(c)) {
                j += 1;
            }
            tokens.push(LexToken::Literal);
            i = j;
            continue;
        }
        // Multi-char punctuation
        if b == b':' && bytes.get(i + 1) == Some(&b':') {
            tokens.push(LexToken::ColonColon);
            i += 2;
            continue;
        }
        if b == b'-' && bytes.get(i + 1) == Some(&b'>') {
            tokens.push(LexToken::Arrow);
            i += 2;
            continue;
        }
        if b.is_ascii_punctuation() {
            tokens.push(LexToken::Punct(char::from(b)));
            i += 1;
            continue;
        }
        let step = src
            .get(i..)
            .and_then(|s| s.chars().next())
            .map_or(1, char::len_utf8);
        i += step;
    }

    tokens
}

#[must_use]
fn strip_comments_and_literals(src: &str) -> String {
    let (bytes, len, mut out, mut i) = (
        src.as_bytes(),
        src.len(),
        String::with_capacity(src.len()),
        0usize,
    );
    while i < len {
        if let Some(end) = try_scan_raw_string(bytes, i) {
            out.push(' ');
            for &b in bytes.get(i..end).unwrap_or(&[]) {
                if b == b'\n' {
                    out.push('\n');
                }
            }
            i = end;
            continue;
        }
        if let Some(end) = try_scan_char_literal(src, i) {
            out.push(' ');
            i = end;
            continue;
        }
        match (bytes.get(i).copied(), bytes.get(i + 1).copied()) {
            (Some(b'/'), Some(b'/')) => {
                i += 2;
                while i < len && bytes.get(i) != Some(&b'\n') {
                    i += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                let (mut depth, mut p) = (1usize, i + 2);
                while p < len && depth > 0 {
                    match (bytes.get(p).copied(), bytes.get(p + 1).copied()) {
                        (Some(b'/'), Some(b'*')) => {
                            depth += 1;
                            p += 2;
                        }
                        (Some(b'*'), Some(b'/')) => {
                            depth -= 1;
                            p += 2;
                        }
                        (Some(b'\n'), _) => {
                            out.push('\n');
                            p += 1;
                        }
                        _ => p += 1,
                    }
                }
                i = p;
            }
            (Some(b'"'), _) => {
                out.push(' ');
                i += 1;
                while i < len {
                    if bytes.get(i) == Some(&b'\\') && i + 1 < len {
                        i += 2;
                        continue;
                    }
                    if bytes.get(i) == Some(&b'"') {
                        i += 1;
                        break;
                    }
                    if bytes.get(i) == Some(&b'\n') {
                        out.push('\n');
                    }
                    i += 1;
                }
            }
            _ => {
                let ch = src.get(i..).and_then(|s| s.chars().next()).unwrap_or(' ');
                out.push(ch);
                i += ch.len_utf8();
            }
        }
    }
    out
}
