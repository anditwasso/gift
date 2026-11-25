//! Pure Rust Generic/Collection Helper Bridge via Existing `syn` v2 Wheel
//! (`src/rust_pure_bridge.rs`).
//!
//! Wheel-First / Anti-NIH architecture:
//! - `.gift` remains a thin intent & constraint layer.
//! - Generic/collection pure business computations (`filter`/`map`/`sum`/`all`/`any`,
//!   `BTreeMap`/`BTreeSet`/`Vec`/`Option`/`Result`) are written in standard Rust and
//!   mechanically whitelist-audited via `syn` v2 (`parsing` + `full` + `visit`).
//! - Physically intercepts `unsafe`, floating-point (`f32`/`f64`/float literals),
//!   non-deterministic hash collections (`HashMap`/`HashSet`), IO/OS side effects,
//!   global mutable statics, raw pointers, interior mutability, and `extern` blocks.
//!
//! Strictly uses `BTreeMap` / `BTreeSet` (zero `HashMap` / `HashSet`).

use std::collections::BTreeSet;
use serde::{Deserialize, Serialize};
use syn::visit::{self, Visit};

pub const PURE_RUST_AUDIT_SCHEMA: &str = "gift.rust-pure-bridge-audit/1";

/// A single safety/determinism violation found in a Rust pure helper module.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PureRustViolation {
    pub code: String,
    pub detail: String,
}

/// Result of auditing a Rust helper source file for pure deterministic subset compliance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PureRustAuditReport {
    pub schema: String,
    pub approved: bool,
    pub exported_functions: Vec<String>,
    pub violations: Vec<PureRustViolation>,
}

const FORBIDDEN_TYPES_OR_PATHS: &[(&str, &str)] = &[
    ("f32", "ForbiddenFloat"),
    ("f64", "ForbiddenFloat"),
    ("HashMap", "ForbiddenNonDeterministicCollection"),
    ("HashSet", "ForbiddenNonDeterministicCollection"),
    ("RandomState", "ForbiddenNonDeterministicCollection"),
    ("Cell", "ForbiddenInteriorMutability"),
    ("RefCell", "ForbiddenInteriorMutability"),
    ("UnsafeCell", "ForbiddenInteriorMutability"),
    ("Mutex", "ForbiddenInteriorMutability"),
    ("RwLock", "ForbiddenInteriorMutability"),
    ("OnceLock", "ForbiddenInteriorMutability"),
    ("AtomicBool", "ForbiddenInteriorMutability"),
    ("AtomicI64", "ForbiddenInteriorMutability"),
    ("AtomicU64", "ForbiddenInteriorMutability"),
    ("AtomicUsize", "ForbiddenInteriorMutability"),
    ("transmute", "ForbiddenUnsafeEscape"),
    ("leak", "ForbiddenMemoryLeak"),
    ("forget", "ForbiddenMemoryLeak"),
];

const FORBIDDEN_STD_MODULES: &[(&str, &str)] = &[
    ("fs", "ForbiddenIoSideEffect"),
    ("net", "ForbiddenIoSideEffect"),
    ("process", "ForbiddenIoSideEffect"),
    ("env", "ForbiddenIoSideEffect"),
    ("io", "ForbiddenIoSideEffect"),
    ("time", "ForbiddenNonDeterministicTime"),
    ("thread", "ForbiddenConcurrencySideEffect"),
    ("sync", "ForbiddenInteriorMutability"),
    ("ffi", "ForbiddenFfiEscape"),
    ("ptr", "ForbiddenRawPointer"),
    ("arch", "ForbiddenLowLevelEscape"),
];

const FORBIDDEN_MACROS: &[(&str, &str)] = &[
    ("println", "ForbiddenIoSideEffect"),
    ("eprintln", "ForbiddenIoSideEffect"),
    ("print", "ForbiddenIoSideEffect"),
    ("eprint", "ForbiddenIoSideEffect"),
    ("dbg", "ForbiddenIoSideEffect"),
    ("asm", "ForbiddenUnsafeEscape"),
    ("global_asm", "ForbiddenUnsafeEscape"),
    ("include_bytes", "ForbiddenIoSideEffect"),
    ("include_str", "ForbiddenIoSideEffect"),
    ("env", "ForbiddenIoSideEffect"),
    ("option_env", "ForbiddenIoSideEffect"),
    ("include", "ForbiddenIoSideEffect"),
    ("thread_local", "ForbiddenGlobalStatic"),
    ("macro_rules", "ForbiddenMacroDefinition"),
];

struct PureRustAuditor {
    violations: BTreeSet<PureRustViolation>,
    exported_functions: BTreeSet<String>,
}

impl PureRustAuditor {
    fn new() -> Self {
        Self {
            violations: BTreeSet::new(),
            exported_functions: BTreeSet::new(),
        }
    }

    fn deny(&mut self, code: &str, detail: impl Into<String>) {
        self.violations.insert(PureRustViolation {
            code: code.to_owned(),
            detail: detail.into(),
        });
    }

    fn check_path_segments(&mut self, segments: &[String]) {
        for seg in segments {
            for (bad, code) in FORBIDDEN_TYPES_OR_PATHS {
                if seg == bad {
                    self.deny(code, format!("纯计算桥接层禁止使用 `{seg}`"));
                }
            }
        }
        // Check `std::fs`, `core::ptr`, `alloc::sync`, etc.
        if segments.len() >= 2
            && matches!(segments[0].as_str(), "std" | "core" | "alloc")
        {
            for (bad_mod, code) in FORBIDDEN_STD_MODULES {
                if segments[1] == *bad_mod {
                    self.deny(
                        code,
                        format!("纯计算桥接层禁止访问系统/副作用模块 `{}::{}`", segments[0], segments[1]),
                    );
                }
            }
        }
    }

    fn check_use_tree(&mut self, prefix: &[String], tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(p) => {
                let mut next = prefix.to_vec();
                next.push(p.ident.to_string());
                self.check_path_segments(&next);
                self.check_use_tree(&next, &p.tree);
            }
            syn::UseTree::Name(n) => {
                let mut full = prefix.to_vec();
                full.push(n.ident.to_string());
                self.check_path_segments(&full);
            }
            syn::UseTree::Rename(r) => {
                let mut full = prefix.to_vec();
                full.push(r.ident.to_string());
                self.check_path_segments(&full);
            }
            syn::UseTree::Glob(_) => {
                self.check_path_segments(prefix);
            }
            syn::UseTree::Group(g) => {
                for item in &g.items {
                    self.check_use_tree(prefix, item);
                }
            }
        }
    }
}

impl<'ast> Visit<'ast> for PureRustAuditor {
    fn visit_item_fn(&mut self, node: &'ast syn::ItemFn) {
        if node.sig.unsafety.is_some() {
            self.deny("ForbiddenUnsafe", format!("禁止 unsafe 函数 `{}`", node.sig.ident));
        }
        if node.sig.abi.is_some() {
            self.deny("ForbiddenExternAbi", format!("禁止外部 ABI 函数 `{}`", node.sig.ident));
        }
        if node.sig.asyncness.is_some() {
            self.deny("ForbiddenAsync", format!("纯计算桥接函数 `{}` 不允许为 async", node.sig.ident));
        }
        if matches!(node.vis, syn::Visibility::Public(_)) {
            self.exported_functions.insert(node.sig.ident.to_string());
        }
        visit::visit_item_fn(self, node);
    }

    fn visit_item_static(&mut self, node: &'ast syn::ItemStatic) {
        self.deny(
            "ForbiddenGlobalStatic",
            format!("纯计算桥接层禁止全局静态状态 `{}`", node.ident),
        );
        visit::visit_item_static(self, node);
    }

    fn visit_item_foreign_mod(&mut self, node: &'ast syn::ItemForeignMod) {
        self.deny("ForbiddenExternBlock", "纯计算桥接层禁止 extern FFI 声明块");
        visit::visit_item_foreign_mod(self, node);
    }

    fn visit_item_impl(&mut self, node: &'ast syn::ItemImpl) {
        if node.unsafety.is_some() {
            self.deny("ForbiddenUnsafe", "纯计算桥接层禁止 unsafe impl");
        }
        visit::visit_item_impl(self, node);
    }

    fn visit_item_trait(&mut self, node: &'ast syn::ItemTrait) {
        if node.unsafety.is_some() {
            self.deny("ForbiddenUnsafe", "纯计算桥接层禁止 unsafe trait");
        }
        visit::visit_item_trait(self, node);
    }

    fn visit_item_use(&mut self, node: &'ast syn::ItemUse) {
        self.check_use_tree(&[], &node.tree);
        visit::visit_item_use(self, node);
    }

    fn visit_expr_unsafe(&mut self, node: &'ast syn::ExprUnsafe) {
        self.deny("ForbiddenUnsafe", "纯计算桥接层物理禁止 unsafe 代码块");
        visit::visit_expr_unsafe(self, node);
    }

    fn visit_type_ptr(&mut self, node: &'ast syn::TypePtr) {
        self.deny("ForbiddenRawPointer", "纯计算桥接层禁止裸指针类型");
        visit::visit_type_ptr(self, node);
    }

    fn visit_lit_float(&mut self, node: &'ast syn::LitFloat) {
        self.deny(
            "ForbiddenFloat",
            format!("纯计算桥接层严格遵守零浮点公理，禁止浮点字面量 `{}`", node.base10_digits()),
        );
    }

    fn visit_path(&mut self, node: &'ast syn::Path) {
        let segs: Vec<String> = node.segments.iter().map(|s| s.ident.to_string()).collect();
        self.check_path_segments(&segs);
        visit::visit_path(self, node);
    }

    fn visit_item_macro(&mut self, node: &'ast syn::ItemMacro) {
        self.deny(
            "ForbiddenMacroDefinition",
            "纯计算桥接层禁止定义或展开顶层宏（macro_rules! / thread_local! / include!）",
        );
        visit::visit_item_macro(self, node);
    }

    fn visit_expr_loop(&mut self, node: &'ast syn::ExprLoop) {
        self.deny(
            "ForbiddenUnboundedLoop",
            "纯计算桥接层禁止无界 `loop {}`（违反 R6 确定性停机约束）",
        );
        visit::visit_expr_loop(self, node);
    }

    fn visit_attribute(&mut self, node: &'ast syn::Attribute) {
        let name = node
            .path()
            .segments
            .last()
            .map(|s| s.ident.to_string())
            .unwrap_or_default();
        const ALLOWED_ATTRS: &[&str] = &["derive", "allow", "doc", "inline", "must_use"];
        if !ALLOWED_ATTRS.contains(&name.as_str()) {
            self.deny(
                "ForbiddenAttribute",
                format!("纯计算桥接层白名单禁止属性 `#[{name}]`"),
            );
        }
        visit::visit_attribute(self, node);
    }

    fn visit_macro(&mut self, node: &'ast syn::Macro) {
        let segs: Vec<String> = node.path.segments.iter().map(|s| s.ident.to_string()).collect();
        self.check_path_segments(&segs);
        if let Some(last) = segs.last() {
            for (bad, code) in FORBIDDEN_MACROS {
                if last == bad {
                    self.deny(code, format!("纯计算桥接层禁止宏调用 `{last}!`"));
                }
            }
        }
        visit::visit_macro(self, node);
    }
}

/// Audits a standard Rust source string using `syn` v2 AST visitor for pure deterministic compliance.
pub fn audit_pure_rust_helpers(source: &str) -> PureRustAuditReport {
    let parsed = match syn::parse_file(source) {
        Ok(f) => f,
        Err(e) => {
            return PureRustAuditReport {
                schema: PURE_RUST_AUDIT_SCHEMA.to_owned(),
                approved: false,
                exported_functions: Vec::new(),
                violations: vec![PureRustViolation {
                    code: "RustParseError".to_owned(),
                    detail: format!("Rust 纯函数桥接源码解析失败: {e}"),
                }],
            };
        }
    };

    let mut auditor = PureRustAuditor::new();
    auditor.visit_file(&parsed);

    let violations: Vec<PureRustViolation> = auditor.violations.into_iter().collect();
    let exported_functions: Vec<String> = auditor.exported_functions.into_iter().collect();
    PureRustAuditReport {
        schema: PURE_RUST_AUDIT_SCHEMA.to_owned(),
        approved: violations.is_empty(),
        exported_functions,
        violations,
    }
}

/// Audits pure Rust helpers and links them into a single `#![forbid(unsafe_code)]` Rust crate
/// alongside `.gift`-generated kernel Rust code (`gift_lib_rs`).
pub fn link_gift_kernel_with_pure_rust(
    gift_lib_rs: &str,
    pure_rust_helpers: &str,
) -> Result<(String, PureRustAuditReport), PureRustAuditReport> {
    let audit = audit_pure_rust_helpers(pure_rust_helpers);
    if !audit.approved {
        return Err(audit);
    }
    let cleaned_kernel: String = gift_lib_rs
        .lines()
        .filter(|line| {
            let t = line.trim();
            !t.starts_with("#![crate_name")
                && !t.starts_with("#![crate_type")
                && !t.starts_with("#![forbid(unsafe_code)]")
        })
        .collect::<Vec<_>>()
        .join("\n");

    let mut combined = String::new();
    combined.push_str("// Linked by gift-author-kernel rust_pure_bridge (Zero-AI, Audited Pure Rust)\n");
    combined.push_str("#![forbid(unsafe_code)]\n\n");
    combined.push_str(&cleaned_kernel);
    combined.push_str("\n\n// === Audited Pure Rust Generic/Collection Helpers ===\n");
    combined.push_str("pub mod pure_helpers {\n");
    combined.push_str("    use super::*;\n");
    for line in pure_rust_helpers.lines() {
        combined.push_str("    ");
        combined.push_str(line);
        combined.push('\n');
    }
    combined.push_str("}\n");

    Ok((combined, audit))
}
