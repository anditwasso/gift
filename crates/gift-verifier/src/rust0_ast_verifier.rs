// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
// @spec(SPEC-M7)
#![forbid(unsafe_code)]

use crate::error_codes::{
    ERR_LIMIT_STACK_LAW, ERR_W2_ASYNC, ERR_W2_ASYNC_FORBIDDEN, ERR_W2_DYN,
    ERR_W2_DYN_TRAIT_FORBIDDEN, ERR_W2_EXTERNAL_MOD, ERR_W2_HASH_COLL, ERR_W2_HEAP_ALLOC,
    ERR_W2_INDEX, ERR_W2_INDEXING_FORBIDDEN, ERR_W2_INDIRECT_CALL, ERR_W2_LIFETIME,
    ERR_W2_LIFETIME_FORBIDDEN, ERR_W2_MACRO, ERR_W2_MACRO_FORBIDDEN, ERR_W2_MODULE_TREE,
    ERR_W2_PANIC, ERR_W2_PANIC_CALL, ERR_W2_PANIC_CALL_FORBIDDEN, ERR_W2_PARSE,
    ERR_W2_STACK_OVERFLOW, ERR_W2_UNBOUNDED_LOOP, ERR_W2_UNKNOWN_TYPE_SIZE, ERR_W2_UNSAFE,
    ERR_W2_UNSAFE_FORBIDDEN,
};
use std::collections::{BTreeMap, BTreeSet};
use syn::visit::{self, Visit};
use syn::{
    Attribute, Expr, ExprAsync, ExprAwait, ExprBreak, ExprCall, ExprClosure, ExprContinue,
    ExprForLoop, ExprIndex, ExprLoop, ExprMethodCall, ExprUnsafe, ExprWhile, Fields, FnArg,
    ImplItemFn, Item, ItemEnum, ItemFn, ItemForeignMod, ItemImpl, ItemMacro, ItemStatic,
    ItemStruct, ItemTrait, ItemUnion, Lifetime, Macro, Pat, Path, ReceiverKind, ReturnType,
    Signature, StaticMutability, Stmt, TraitItemFn, Type, TypeFnPtr, TypeTraitObject, UseName,
    UseRename,
};

#[path = "rust0_ast_verifier/cross_crate.rs"]
mod cross_crate;
#[path = "rust0_ast_verifier/tree_stack.rs"]
mod tree_stack;

pub use cross_crate::{
    AbiMetrics, CallEdgeEvidence, CrateRootSpec, FunctionStackEvidence, ItemVisibility,
    StackBoundEvidence, TargetAbi, TypeLayout, align_up, verify_rust0_workspace,
};

/// Default embedded `core_m0` thread stack size (64 KiB), yielding a 16 KiB
/// derived step budget under the Class 1 relational law (`thread_stack / 4`).
pub const EMBEDDED_CORE_M0_THREAD_STACK_BYTES: usize = 64 * 1024;
/// Default derived step stack-frame budget for [`TargetStackPolicy::embedded_core_m0()`]
/// (`EMBEDDED_CORE_M0_THREAD_STACK_BYTES / 4` = 16 KiB).
pub const CORE_M0_MAX_STACK_BYTES: usize = EMBEDDED_CORE_M0_THREAD_STACK_BYTES / 4;
/// Conservative prologue and register-save overhead per call frame (bytes).
const FRAME_PROLOGUE_BYTES: usize = 64;
/// Maximum recursion depth for type expansion (prevents divergence on self-referential types).
const MAX_TYPE_DEPTH: usize = 16;

/// Allowlist of pure compile-time, panic-free macros permitted in Rust-0.
const ALLOWED_MACROS: &[&str] = &["matches", "cfg", "stringify"];
/// Output macros permitted only in an explicitly declared native binary root.
const HOST_MAIN_OUTPUT_MACROS: &[&str] = &["println", "eprintln"];

/// Panicking macro names explicitly flagged with `E-W2-PANIC` in addition to `E-W2-MACRO-FORBIDDEN`.
const PANIC_MACROS: &[&str] = &[
    "panic",
    "todo",
    "unimplemented",
    "unreachable",
    "assert",
    "assert_eq",
    "assert_ne",
];

/// Sole certified bounds-erased indexing primitive path in Wall 2 (`C-17` / `SH-3`).
pub const CERTIFIED_INDEX_PRIMITIVE: &str = "core_m0::verified_index";

/// Denylist of potentially panicking or unchecked method names forbidden in Rust-0.
const FORBIDDEN_METHODS: &[&str] = &[
    "unwrap",
    "expect",
    "unwrap_err",
    "expect_err",
    "unwrap_unchecked",
    "unwrap_err_unchecked",
    "index",
    "index_mut",
    "get_unchecked",
    "get_unchecked_mut",
];

/// Non-deterministic or heap-hashed collection identifiers forbidden in Rust-0.
const FORBIDDEN_COLLECTIONS: &[&str] = &["HashMap", "HashSet", "RandomState"];

/// Low-level unsafe or ABI-bypass attributes forbidden in Rust-0.
const FORBIDDEN_ATTRS: &[&str] = &[
    "path",
    "cfg_attr",
    "link",
    "link_name",
    "global_allocator",
    "naked",
    "unsafe",
    "no_mangle",
    "export_name",
    "link_section",
    "proc_macro",
    "proc_macro_derive",
    "proc_macro_attribute",
    "macro_export",
    "macro_use",
];

/// Target-derived stack policy obeying the Class 1 relational law:
/// `effective_max_step_stack_bytes <= target.thread_stack_bytes / 4`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TargetStackPolicy {
    pub target_thread_stack_bytes: usize,
    pub configured_max_step_stack_bytes: Option<usize>,
}

impl TargetStackPolicy {
    /// Default policy for embedded `core_m0` targets (`64 KiB` thread stack -> `16 KiB` step cap).
    #[inline]
    pub const fn embedded_core_m0() -> Self {
        Self {
            target_thread_stack_bytes: EMBEDDED_CORE_M0_THREAD_STACK_BYTES,
            configured_max_step_stack_bytes: None,
        }
    }

    /// Constructs a parameterized target stack policy from the target thread stack
    /// size and an optional explicit step stack budget.
    #[inline]
    pub const fn new(
        target_thread_stack_bytes: usize,
        configured_max_step_stack_bytes: Option<usize>,
    ) -> Self {
        Self {
            target_thread_stack_bytes,
            configured_max_step_stack_bytes,
        }
    }

    /// Returns a copy of this policy with an explicit configured step stack budget.
    #[inline]
    pub const fn with_max_step_stack_bytes(mut self, max_step_stack_bytes: usize) -> Self {
        self.configured_max_step_stack_bytes = Some(max_step_stack_bytes);
        self
    }

    /// Derives the effective step stack budget, rejecting any configured value
    /// exceeding `target_thread_stack_bytes / 4` or zero.
    pub fn effective_max_stack_bytes(&self) -> Result<usize, &'static str> {
        let quarter = self.target_thread_stack_bytes / 4;
        if self.target_thread_stack_bytes == 0 || quarter == 0 {
            return Err("E-LIMIT-STACK-LAW: target_thread_stack_bytes must be >= 4");
        }
        match self.configured_max_step_stack_bytes {
            Some(0) => Err("E-LIMIT-STACK-LAW: max_step_stack_bytes must be > 0"),
            Some(cfg) if cfg > quarter => {
                Err("E-LIMIT-STACK-LAW: max_step_stack_bytes exceeds target.thread_stack_bytes / 4")
            }
            Some(cfg) => Ok(cfg),
            None => Ok(quarter),
        }
    }
}

impl Default for TargetStackPolicy {
    #[inline]
    fn default() -> Self {
        Self::embedded_core_m0()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rust0Config {
    pub stack_policy: TargetStackPolicy,
    pub max_stack_bytes: usize,
    pub forbid_heap_alloc: bool,
    pub target_abi: TargetAbi,
}

impl Rust0Config {
    #[inline]
    pub fn strict_core_m0() -> Self {
        Self::with_stack_policy(TargetStackPolicy::embedded_core_m0(), true)
    }

    /// Constructs a `Rust0Config` bound to a target-derived [`TargetStackPolicy`].
    #[inline]
    pub fn with_stack_policy(stack_policy: TargetStackPolicy, forbid_heap_alloc: bool) -> Self {
        let max_stack_bytes = stack_policy.effective_max_stack_bytes().unwrap_or(0);
        Self {
            stack_policy,
            max_stack_bytes,
            forbid_heap_alloc,
            target_abi: TargetAbi::Lp64,
        }
    }

    /// Returns a copy of this configuration bound to a specific [`TargetAbi`].
    #[inline]
    pub const fn with_target_abi(mut self, target_abi: TargetAbi) -> Self {
        self.target_abi = target_abi;
        self
    }

    /// Resolves the effective step stack budget under the Class 1 relational law.
    pub fn effective_max_stack_bytes(&self) -> Result<usize, &'static str> {
        let policy = if self.stack_policy.configured_max_step_stack_bytes.is_none()
            && self.max_stack_bytes != self.stack_policy.target_thread_stack_bytes / 4
        {
            TargetStackPolicy {
                target_thread_stack_bytes: self.stack_policy.target_thread_stack_bytes,
                configured_max_step_stack_bytes: Some(self.max_stack_bytes),
            }
        } else {
            self.stack_policy
        };
        policy.effective_max_stack_bytes()
    }
}

impl Default for Rust0Config {
    fn default() -> Self {
        Self::with_stack_policy(TargetStackPolicy::embedded_core_m0(), false)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstViolation {
    pub code: &'static str,
    pub context: String,
    pub detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstAuditReport {
    pub function_count: usize,
    pub local_frame_bytes: BTreeMap<String, usize>,
    pub max_call_chain_stack_bytes: usize,
    pub verified_index_calls: usize,
}

#[derive(Debug, Clone)]
enum TypeDef {
    Struct(Vec<Type>),
    Enum(Vec<Vec<Type>>),
    Alias(Type),
}

pub fn verify_rust0_source(
    source: &str,
    cfg: Rust0Config,
) -> Result<AstAuditReport, Vec<AstViolation>> {
    let file = syn::parse_file(source).map_err(|err| {
        vec![AstViolation {
            code: ERR_W2_PARSE,
            context: "<file>".to_owned(),
            detail: format!("syn::parse_file failed: {err}"),
        }]
    })?;

    verify_rust0_file(&file, cfg, false, false, None)
}

/// Verifies every Rust source in a generated crate or workspace projection.
///
/// The source map is the complete virtual Rust source tree. Every `.rs` file
/// must be reachable from one of `crate_roots` through normal Rust module
/// resolution (`name.rs` or `name/mod.rs`). AST rules cover each resolved file,
/// and one crate-wide model composes the local function frames and call edges.
/// Frame identities include their module and inherent implementation owner.
/// Method dispatch conservatively includes matching crate-local methods. The
/// resulting bound covers this AST frame model, not native ABI stack usage or
/// external dependency frames. Path overrides are
/// rejected; conditional modules are still fully verified regardless of the
/// active cfg. Native `main.rs` crate roots receive only the `println!` and
/// `eprintln!` allowances needed for the generated host entrypoint.
/// The single-source [`verify_rust0_source`] API remains closed to external
/// modules because it has no source tree to resolve against.
pub fn verify_rust0_crate_tree(
    sources: &BTreeMap<String, String>,
    crate_roots: &[String],
    cfg: Rust0Config,
) -> Result<Vec<AstAuditReport>, Vec<AstViolation>> {
    let rust_sources = sources
        .iter()
        .filter(|(path, _)| path.ends_with(".rs"))
        .map(|(path, source)| (path.clone(), source.as_str()))
        .collect::<BTreeMap<_, _>>();

    let mut parsed_sources = BTreeMap::new();
    for (path, source) in &rust_sources {
        validate_virtual_rust_path(path)?;
        let file = syn::parse_file(source).map_err(|err| {
            vec![AstViolation {
                code: ERR_W2_PARSE,
                context: path.clone(),
                detail: format!("syn::parse_file failed: {err}"),
            }]
        })?;
        parsed_sources.insert(path.clone(), file);
    }

    if crate_roots.is_empty() {
        return Err(vec![module_tree_violation(
            "<roots>",
            "the generated source tree has no declared Rust crate roots",
        )]);
    }

    let mut seen_roots = BTreeSet::new();
    let mut reachable_files = BTreeSet::new();
    let mut reports = Vec::with_capacity(crate_roots.len());
    for root in crate_roots {
        validate_virtual_rust_path(root)?;
        if !seen_roots.insert(root.as_str()) {
            return Err(vec![module_tree_violation(
                root,
                "the crate root was declared more than once",
            )]);
        }
        let root_file = parsed_sources.get(root).ok_or_else(|| {
            vec![module_tree_violation(
                root,
                "the declared crate root is missing from the generated source tree",
            )]
        })?;
        let mut visited_for_root = BTreeSet::new();
        visited_for_root.insert(root.clone());
        let module_dir = parent_virtual_path(root);
        resolve_external_modules(
            &root_file.items,
            &module_dir,
            root,
            &parsed_sources,
            &mut visited_for_root,
        )?;

        let mut aggregate = tree_stack::audit_crate(root, &parsed_sources, cfg)?;
        for source_path in &visited_for_root {
            let file = parsed_sources.get(source_path).ok_or_else(|| {
                vec![module_tree_violation(
                    source_path,
                    "resolved Rust source disappeared from the parsed tree",
                )]
            })?;
            let is_host_main =
                source_path == root && source_path.rsplit('/').next() == Some("main.rs");
            let mut visitor = tree_stack::rule_visitor(cfg, is_host_main)?;
            visitor.visit_file(file);
            if !visitor.violations.is_empty() {
                for violation in &mut visitor.violations {
                    violation.context = format!("{source_path}: {}", violation.context);
                }
                return Err(visitor.violations);
            }
            aggregate.verified_index_calls = aggregate
                .verified_index_calls
                .saturating_add(visitor.verified_index_calls);
        }
        reachable_files.extend(visited_for_root);
        reports.push(aggregate);
    }

    let orphan_paths = rust_sources
        .keys()
        .filter(|path| !reachable_files.contains(*path))
        .map(|path| path.as_str())
        .collect::<Vec<_>>();
    if !orphan_paths.is_empty() {
        return Err(vec![module_tree_violation(
            "<source-tree>",
            format!(
                "Rust source files are not reachable from any crate root: {}",
                orphan_paths.join(", ")
            ),
        )]);
    }

    if crate_roots.len() > 1
        && let Some(specs) = cross_crate::infer_crate_specs(crate_roots)
    {
        cross_crate::verify_rust0_workspace_parsed(&parsed_sources, &specs, cfg)?;
    }

    Ok(reports)
}

fn verify_rust0_file(
    file: &syn::File,
    cfg: Rust0Config,
    resolved_external_modules: bool,
    allow_host_output_macros: bool,
    shared_type_defs: Option<&BTreeMap<String, TypeDef>>,
) -> Result<AstAuditReport, Vec<AstViolation>> {
    let effective_max_stack = cfg.effective_max_stack_bytes().map_err(|msg| {
        vec![AstViolation {
            code: ERR_LIMIT_STACK_LAW,
            context: "<policy>".to_owned(),
            detail: msg.to_owned(),
        }]
    })?;

    let mut visitor = Rust0Visitor {
        forbid_heap_alloc: cfg.forbid_heap_alloc,
        target_abi: cfg.target_abi,
        resolved_external_modules,
        allow_host_output_macros,
        max_stack_limit: effective_max_stack,
        violations: Vec::new(),
        current_fn: "<module>".to_owned(),
        current_self_ty: None,
        type_defs: shared_type_defs.cloned().unwrap_or_default(),
        fn_local_frames: BTreeMap::new(),
        call_graph: BTreeMap::new(),
        verified_index_calls: 0,
        bounded_for_depth: 0,
    };

    // Pass 1: Collect source-local definitions for standalone checks. Tree checks
    // pass a duplicate-aware crate symbol set derived from every resolved file.
    if shared_type_defs.is_none() {
        visitor.collect_type_defs(&file.items);
    }

    // Pass 2: Full AST rule check (`unsafe` / `union` / macros / lifetimes / `dyn` / `HashMap` / `async` / indexing / loops / `unwrap`).
    visitor.visit_file(file);

    // Pass 3: Per-function static stack-frame estimation (recursing into `mod`, `const`, and `static`) plus local call-graph recursion and transitive stack-depth check.
    visitor.audit_items_pass3(&file.items, effective_max_stack);

    let max_chain = visitor.check_call_chain_bounds(effective_max_stack);

    if visitor.violations.is_empty() {
        Ok(AstAuditReport {
            function_count: visitor.fn_local_frames.len(),
            local_frame_bytes: visitor.fn_local_frames,
            max_call_chain_stack_bytes: max_chain,
            verified_index_calls: visitor.verified_index_calls,
        })
    } else {
        Err(visitor.violations)
    }
}

fn validate_virtual_rust_path(path: &str) -> Result<(), Vec<AstViolation>> {
    let components = path.split('/').collect::<Vec<_>>();
    if path.is_empty()
        || path.contains('\\')
        || path.contains(':')
        || components
            .iter()
            .any(|component| component.is_empty() || *component == "." || *component == "..")
        || !path.ends_with(".rs")
    {
        return Err(vec![module_tree_violation(
            path,
            "Rust source paths must be normalized relative `.rs` paths using `/` separators",
        )]);
    }
    Ok(())
}

fn parent_virtual_path(path: &str) -> String {
    path.rsplit_once('/')
        .map_or_else(String::new, |(parent, _)| parent.to_owned())
}

fn join_virtual_path(parent: &str, child: &str) -> String {
    if parent.is_empty() {
        child.to_owned()
    } else {
        format!("{parent}/{child}")
    }
}

fn module_file_candidates(module_dir: &str, ident: &syn::Ident) -> (String, String, String) {
    let module_name = ident.to_string();
    let module_name = module_name.strip_prefix("r#").unwrap_or(&module_name);
    let child_dir = join_virtual_path(module_dir, module_name);
    (
        format!("{child_dir}.rs"),
        join_virtual_path(&child_dir, "mod.rs"),
        child_dir,
    )
}

fn resolve_external_modules(
    items: &[Item],
    module_dir: &str,
    current_file: &str,
    sources: &BTreeMap<String, syn::File>,
    visited: &mut BTreeSet<String>,
) -> Result<(), Vec<AstViolation>> {
    for item in items {
        let Item::Mod(module) = item else {
            continue;
        };
        let (file_candidate, mod_candidate, child_dir) =
            module_file_candidates(module_dir, &module.ident);
        if let Some((_, child_items)) = &module.content {
            resolve_external_modules(child_items, &child_dir, current_file, sources, visited)?;
            continue;
        }

        if module.attrs.iter().any(|attribute| {
            attribute.path().is_ident("path") || attribute.path().is_ident("cfg_attr")
        }) {
            return Err(vec![module_tree_violation(
                current_file,
                format!(
                    "external module `{}` uses a `path` or `cfg_attr` override that the verified source tree does not interpret",
                    module.ident
                ),
            )]);
        }

        let has_file = sources.contains_key(&file_candidate);
        let has_mod = sources.contains_key(&mod_candidate);
        let child_path = match (has_file, has_mod) {
            (true, false) => file_candidate,
            (false, true) => mod_candidate,
            (false, false) => {
                return Err(vec![module_tree_violation(
                    current_file,
                    format!(
                        "external module `{}` has no source file; expected `{file_candidate}` or `{mod_candidate}`",
                        module.ident
                    ),
                )]);
            }
            (true, true) => {
                return Err(vec![module_tree_violation(
                    current_file,
                    format!(
                        "external module `{}` is ambiguous because both `{file_candidate}` and `{mod_candidate}` exist",
                        module.ident
                    ),
                )]);
            }
        };

        if !visited.insert(child_path.clone()) {
            return Err(vec![module_tree_violation(
                current_file,
                format!(
                    "external module `{}` resolves to `{child_path}`, which was already included by this crate root",
                    module.ident
                ),
            )]);
        }

        let child_file = sources.get(&child_path).ok_or_else(|| {
            vec![module_tree_violation(
                current_file,
                format!("resolved module source `{child_path}` disappeared from the source tree"),
            )]
        })?;
        if child_file.shebang.is_some() {
            return Err(vec![module_tree_violation(
                &child_path,
                "a module source file cannot contribute a shebang to an inline module",
            )]);
        }
        resolve_external_modules(&child_file.items, &child_dir, &child_path, sources, visited)?;
    }
    Ok(())
}

fn module_tree_violation(context: &str, detail: impl Into<String>) -> AstViolation {
    AstViolation {
        code: ERR_W2_MODULE_TREE,
        context: context.to_owned(),
        detail: detail.into(),
    }
}

fn path_key(path: &Path) -> String {
    path.segments
        .iter()
        .map(|segment| segment.ident.to_string())
        .collect::<Vec<_>>()
        .join("::")
}

fn collect_unique_type_defs(
    items: &[Item],
    type_defs: &mut BTreeMap<String, TypeDef>,
    ambiguous_names: &mut BTreeSet<String>,
) {
    for item in items {
        let definition = match item {
            Item::Struct(ItemStruct { ident, fields, .. }) => Some((
                ident.to_string(),
                TypeDef::Struct(extract_field_types(fields)),
            )),
            Item::Enum(ItemEnum {
                ident, variants, ..
            }) => Some((
                ident.to_string(),
                TypeDef::Enum(
                    variants
                        .iter()
                        .map(|variant| extract_field_types(&variant.fields))
                        .collect(),
                ),
            )),
            Item::Type(ty_alias) => Some((
                ty_alias.ident.to_string(),
                TypeDef::Alias((*ty_alias.ty).clone()),
            )),
            _ => None,
        };

        if let Some((name, definition)) = definition {
            if !ambiguous_names.contains(&name) {
                if type_defs.remove(&name).is_some() {
                    ambiguous_names.insert(name);
                } else {
                    type_defs.insert(name, definition);
                }
            }
        }

        if let Item::Mod(module) = item
            && let Some((_, nested_items)) = &module.content
        {
            collect_unique_type_defs(nested_items, type_defs, ambiguous_names);
        }
    }
}

struct Rust0Visitor {
    forbid_heap_alloc: bool,
    target_abi: TargetAbi,
    resolved_external_modules: bool,
    allow_host_output_macros: bool,
    max_stack_limit: usize,
    violations: Vec<AstViolation>,
    current_fn: String,
    current_self_ty: Option<Type>,
    type_defs: BTreeMap<String, TypeDef>,
    fn_local_frames: BTreeMap<String, usize>,
    call_graph: BTreeMap<String, BTreeSet<String>>,
    verified_index_calls: usize,
    bounded_for_depth: usize,
}

impl Rust0Visitor {
    #[inline]
    fn push(&mut self, code: &'static str, detail: impl Into<String>) {
        push_violation(&mut self.violations, &self.current_fn, code, detail);
    }

    fn collect_type_defs(&mut self, items: &[Item]) {
        for item in items {
            match item {
                Item::Struct(ItemStruct { ident, fields, .. }) => {
                    self.type_defs.insert(
                        ident.to_string(),
                        TypeDef::Struct(extract_field_types(fields)),
                    );
                }
                Item::Enum(ItemEnum {
                    ident, variants, ..
                }) => {
                    let vtypes = variants
                        .iter()
                        .map(|v| extract_field_types(&v.fields))
                        .collect();
                    self.type_defs
                        .insert(ident.to_string(), TypeDef::Enum(vtypes));
                }
                Item::Type(ty_alias) => {
                    self.type_defs.insert(
                        ty_alias.ident.to_string(),
                        TypeDef::Alias((*ty_alias.ty).clone()),
                    );
                }
                Item::Mod(m) => {
                    if let Some((_, sub_items)) = &m.content {
                        self.collect_type_defs(sub_items);
                    }
                }
                _ => {}
            }
        }
    }

    fn audit_items_pass3(&mut self, items: &[Item], max_stack_limit: usize) {
        for item in items {
            match item {
                Item::Fn(func) => {
                    let name = func.sig.ident.to_string();
                    self.current_self_ty = None;
                    self.audit_function_stack(&name, &func.sig, &func.block.stmts, max_stack_limit);
                }
                Item::Impl(imp) => {
                    self.current_self_ty = Some((*imp.self_ty).clone());
                    for impl_item in &imp.items {
                        if let syn::ImplItem::Fn(method) = impl_item {
                            let name = format!("impl::{}", method.sig.ident);
                            self.audit_function_stack(
                                &name,
                                &method.sig,
                                &method.block.stmts,
                                max_stack_limit,
                            );
                        }
                    }
                    self.current_self_ty = None;
                }
                Item::Mod(m) => {
                    if let Some((_, sub_items)) = &m.content {
                        self.audit_items_pass3(sub_items, max_stack_limit);
                    }
                }
                Item::Const(c) => {
                    let prev =
                        std::mem::replace(&mut self.current_fn, format!("const::{}", c.ident));
                    let ty_sz = self.estimate_type_size(&c.ty, 0);
                    let mut callees = BTreeSet::new();
                    let expr_sz = self.scan_expr_calls_and_temps(&c.expr, &mut callees);
                    let total = align8(ty_sz.max(expr_sz));
                    if total > max_stack_limit {
                        self.push(
                            ERR_W2_STACK_OVERFLOW,
                            format!(
                                "const `{}` estimated size {total} B exceeds target stack policy limit {max_stack_limit} B",
                                c.ident
                            ),
                        );
                    }
                    self.current_fn = prev;
                }
                Item::Static(s) => {
                    let prev =
                        std::mem::replace(&mut self.current_fn, format!("static::{}", s.ident));
                    let ty_sz = self.estimate_type_size(&s.ty, 0);
                    let mut callees = BTreeSet::new();
                    let expr_sz = self.scan_expr_calls_and_temps(&s.expr, &mut callees);
                    let total = align8(ty_sz.max(expr_sz));
                    if total > max_stack_limit {
                        self.push(
                            ERR_W2_STACK_OVERFLOW,
                            format!(
                                "static `{}` estimated size {total} B exceeds target stack policy limit {max_stack_limit} B",
                                s.ident
                            ),
                        );
                    }
                    self.current_fn = prev;
                }
                _ => {}
            }
        }
    }

    #[inline]
    fn check_sig(&mut self, sig: &Signature) {
        if matches!(sig.safety, syn::Safety::Unsafe(_)) {
            let detail = format!("unsafe fn `{}` is forbidden", sig.ident);
            self.push(ERR_W2_UNSAFE, detail.clone());
            self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        }
        if sig.asyncness.is_some() {
            let detail = format!("async fn `{}` is forbidden", sig.ident);
            self.push(ERR_W2_ASYNC, detail.clone());
            self.push(ERR_W2_ASYNC_FORBIDDEN, detail);
        }
        if sig.abi.is_some() {
            let detail = format!("extern ABI on fn `{}` is forbidden", sig.ident);
            self.push(ERR_W2_UNSAFE, detail.clone());
            self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        }
    }

    fn audit_function_stack(
        &mut self,
        fn_name: &str,
        sig: &Signature,
        stmts: &[Stmt],
        max_stack_limit: usize,
    ) {
        let prev = std::mem::replace(&mut self.current_fn, fn_name.to_owned());
        let mut total = FRAME_PROLOGUE_BYTES;

        // Parameter slot sizes.
        for arg in &sig.inputs {
            let sz = match arg {
                FnArg::Receiver(r) => {
                    if matches!(r.kind, ReceiverKind::Reference(..)) {
                        self.target_abi.metrics().pointer_bytes
                    } else if let Some(self_ty) = self.current_self_ty.as_ref() {
                        estimate_type_layout_inner(
                            LayoutCtx {
                                type_defs: &self.type_defs,
                                current_self_ty: self.current_self_ty.as_ref(),
                                current_fn: &self.current_fn,
                                max_stack_limit: self.max_stack_limit,
                                abi: self.target_abi,
                            },
                            &mut self.violations,
                            self_ty,
                            0,
                        )
                        .size
                    } else {
                        self.push(
                            ERR_W2_UNKNOWN_TYPE_SIZE,
                            "by-value `self` receiver has unknown stack size in Rust-0 (Wall 2 C-16 fail-closed)",
                        );
                        0
                    }
                }
                FnArg::Typed(pt) => self.estimate_type_size(&pt.ty, 0),
            };
            total = total.saturating_add(align8(sz));
        }

        // Return-value slot size.
        if let ReturnType::Type(_, ret_ty) = &sig.output {
            total = total.saturating_add(align8(self.estimate_type_size(ret_ty, 0)));
        }

        // Local bindings, temporary large-array expression estimates, and call-graph edge collection.
        let mut callees = BTreeSet::new();
        let mut body_bytes = 0usize;
        self.estimate_stmts_stack(stmts, &mut body_bytes, &mut callees);
        total = total.saturating_add(body_bytes);

        if total > max_stack_limit {
            self.push(
                ERR_W2_STACK_OVERFLOW,
                format!(
                    "function `{fn_name}` estimated frame {total} B exceeds target stack policy limit {max_stack_limit} B"
                ),
            );
        }

        self.fn_local_frames.insert(fn_name.to_owned(), total);
        self.call_graph.insert(fn_name.to_owned(), callees);
        self.current_fn = prev;
    }

    fn estimate_stmts_stack(
        &mut self,
        stmts: &[Stmt],
        acc: &mut usize,
        callees: &mut BTreeSet<String>,
    ) {
        for stmt in stmts {
            match stmt {
                Stmt::Local(local) => {
                    let annotated = match &local.pat {
                        Pat::Type(pt) => Some(self.estimate_type_size(&pt.ty, 0)),
                        _ => None,
                    };
                    let init_sz = local
                        .init
                        .as_ref()
                        .map(|init| self.scan_expr_calls_and_temps(&init.expr, callees));
                    let slot = match (annotated, init_sz) {
                        (Some(a), Some(b)) => a.max(b),
                        (Some(a), None) => a,
                        (None, Some(b)) => b,
                        (None, None) => 16,
                    };
                    *acc = acc.saturating_add(align8(slot));
                }
                Stmt::Expr(expr, _) => {
                    let temp = self.scan_expr_calls_and_temps(expr, callees);
                    if temp > 64 {
                        *acc = acc.saturating_add(align8(temp));
                    }
                }
                Stmt::Item(_) | Stmt::Macro(_) => {}
            }
        }
    }

    fn scan_expr_calls_and_temps(&mut self, expr: &Expr, callees: &mut BTreeSet<String>) -> usize {
        match expr {
            Expr::Repeat(rep) => {
                let elem_sz = self.scan_expr_calls_and_temps(&rep.expr, callees).max(1);
                match parse_usize_const(&rep.len) {
                    Some(n) => elem_sz.saturating_mul(n),
                    None => {
                        self.push(
                            ERR_W2_STACK_OVERFLOW,
                            "non-literal array repeat length cannot be statically bounded",
                        );
                        self.max_stack_limit.saturating_add(1)
                    }
                }
            }
            Expr::Array(arr) => {
                let mut sum = 0usize;
                for elem in &arr.elems {
                    sum = sum.saturating_add(self.scan_expr_calls_and_temps(elem, callees).max(1));
                }
                sum
            }
            Expr::Tuple(t) => {
                let mut sum = 0usize;
                for elem in &t.elems {
                    sum = sum.saturating_add(align8(self.scan_expr_calls_and_temps(elem, callees)));
                }
                sum
            }
            Expr::Struct(st) => {
                let mut sum = 0usize;
                for f in &st.fields {
                    sum = sum
                        .saturating_add(align8(self.scan_expr_calls_and_temps(&f.expr, callees)));
                }
                if !st.path.segments.is_empty() {
                    let named = self.estimate_named_type(&path_key(&st.path), 0);
                    sum.max(named)
                } else {
                    sum
                }
            }
            Expr::Call(ExprCall { func, args, .. }) => {
                if let Expr::Path(ep) = func.as_ref()
                    && let Some(last) = ep.path.segments.last()
                {
                    let ident = last.ident.to_string();
                    if ep.path.segments.len() == 1 {
                        callees.insert(ident);
                    } else if ep
                        .path
                        .segments
                        .first()
                        .is_some_and(|first| first.ident == "Self")
                    {
                        callees.insert(format!("impl::{ident}"));
                    } else {
                        callees.insert(path_key(&ep.path));
                    }
                }
                for a in args {
                    self.scan_expr_calls_and_temps(a, callees);
                }
                16
            }
            Expr::MethodCall(mc) => {
                let method_name = mc.method.to_string();
                callees.insert(format!("impl::{method_name}"));
                callees.insert(method_name);
                self.scan_expr_calls_and_temps(&mc.receiver, callees);
                for a in &mc.args {
                    self.scan_expr_calls_and_temps(a, callees);
                }
                16
            }
            Expr::Block(b) => {
                let mut sub = 0usize;
                self.estimate_stmts_stack(&b.block.stmts, &mut sub, callees);
                sub
            }
            Expr::ForLoop(fl) => {
                self.scan_expr_calls_and_temps(&fl.expr, callees);
                let mut body = 0usize;
                self.estimate_stmts_stack(&fl.body.stmts, &mut body, callees);
                body
            }
            Expr::If(ei) => {
                self.scan_expr_calls_and_temps(&ei.cond, callees);
                let mut then_b = 0usize;
                self.estimate_stmts_stack(&ei.then_branch.stmts, &mut then_b, callees);
                let else_b = ei
                    .else_branch
                    .as_ref()
                    .map(|(_, e)| self.scan_expr_calls_and_temps(e, callees))
                    .unwrap_or(0);
                then_b.max(else_b)
            }
            Expr::Match(em) => {
                self.scan_expr_calls_and_temps(&em.expr, callees);
                let mut max_arm = 0usize;
                for arm in &em.arms {
                    let arm_sz = self.scan_expr_calls_and_temps(&arm.body, callees);
                    max_arm = max_arm.max(arm_sz);
                }
                max_arm
            }
            Expr::Binary(b) => {
                self.scan_expr_calls_and_temps(&b.left, callees);
                self.scan_expr_calls_and_temps(&b.right, callees);
                16
            }
            Expr::Assign(a) => {
                self.scan_expr_calls_and_temps(&a.left, callees);
                self.scan_expr_calls_and_temps(&a.right, callees)
            }
            Expr::Unary(u) => self.scan_expr_calls_and_temps(&u.expr, callees),
            Expr::Reference(r) => self.scan_expr_calls_and_temps(&r.expr, callees),
            Expr::Paren(p) => self.scan_expr_calls_and_temps(&p.expr, callees),
            Expr::Group(g) => self.scan_expr_calls_and_temps(&g.expr, callees),
            Expr::Try(t) => self.scan_expr_calls_and_temps(&t.expr, callees),
            Expr::Cast(c) => self.scan_expr_calls_and_temps(&c.expr, callees),
            Expr::Field(f) => self.scan_expr_calls_and_temps(&f.base, callees),
            Expr::Return(r) => r
                .expr
                .as_ref()
                .map(|e| self.scan_expr_calls_and_temps(e, callees))
                .unwrap_or(0),
            Expr::Lit(l) => match &l.lit {
                syn::Lit::Bool(_) | syn::Lit::Byte(_) => 1,
                syn::Lit::Char(_) => 4,
                syn::Lit::Int(li) => match li.suffix() {
                    "u8" | "i8" => 1,
                    "u16" | "i16" => 2,
                    "u32" | "i32" => 4,
                    "u128" | "i128" => 16,
                    _ => 8,
                },
                syn::Lit::Float(_) => 8,
                syn::Lit::Str(_) => 16,
                syn::Lit::ByteStr(bs) => bs.value().len(),
                _ => 8,
            },
            _ => 8,
        }
    }

    #[inline]
    fn estimate_type_size(&mut self, ty: &Type, depth: usize) -> usize {
        estimate_type_layout_inner(
            LayoutCtx {
                type_defs: &self.type_defs,
                current_self_ty: self.current_self_ty.as_ref(),
                current_fn: &self.current_fn,
                max_stack_limit: self.max_stack_limit,
                abi: self.target_abi,
            },
            &mut self.violations,
            ty,
            depth,
        )
        .size
    }

    #[inline]
    fn estimate_named_type(&mut self, ident: &str, depth: usize) -> usize {
        estimate_named_type_layout_inner(
            LayoutCtx {
                type_defs: &self.type_defs,
                current_self_ty: self.current_self_ty.as_ref(),
                current_fn: &self.current_fn,
                max_stack_limit: self.max_stack_limit,
                abi: self.target_abi,
            },
            &mut self.violations,
            ident,
            depth,
        )
        .size
    }

    fn check_call_chain_bounds(&mut self, limit: usize) -> usize {
        let nodes: Vec<String> = self.fn_local_frames.keys().cloned().collect();
        let node_index: BTreeMap<String, usize> = nodes
            .iter()
            .enumerate()
            .map(|(i, name)| (name.clone(), i))
            .collect();
        let mut adj: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
        for (u, caller) in nodes.iter().enumerate() {
            if let Some(callees) = self.call_graph.get(caller) {
                let mut edges = Vec::new();
                for callee in callees {
                    if let Some(&v) = node_index.get(callee) {
                        edges.push(v);
                    }
                }
                if let Some(slot) = adj.get_mut(u) {
                    *slot = edges;
                }
            }
        }

        let Some((_scc_count, rev_topo)) =
            cross_crate::verify_acyclic_tarjan(&nodes, &adj, &mut self.violations)
        else {
            return limit.saturating_add(1);
        };

        let mut cumulative: Vec<usize> = vec![0; nodes.len()];
        let mut global_max = 0usize;
        for &u in &rev_topo {
            let name = nodes.get(u).map(String::as_str).unwrap_or("");
            let own = self.fn_local_frames.get(name).copied().unwrap_or(0);
            let max_child = adj
                .get(u)
                .map(|edges| {
                    edges
                        .iter()
                        .filter_map(|&v| cumulative.get(v).copied())
                        .max()
                        .unwrap_or(0)
                })
                .unwrap_or(0);
            let total = own.saturating_add(max_child);
            if let Some(slot) = cumulative.get_mut(u) {
                *slot = total;
            }
            if total > limit {
                push_violation(
                    &mut self.violations,
                    name,
                    ERR_W2_STACK_OVERFLOW,
                    format!(
                        "transitive call-chain stack {total} B exceeds target stack policy limit {limit} B"
                    ),
                );
            }
            global_max = global_max.max(total);
        }
        global_max
    }
}

impl<'ast> Visit<'ast> for Rust0Visitor {
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        if i.content.is_none() && !self.resolved_external_modules {
            self.violations.push(AstViolation {
                code: ERR_W2_EXTERNAL_MOD,
                context: format!("mod {}", i.ident),
                detail: "out-of-line external module is forbidden in Wall 2 Rust-0".to_owned(),
            });
        }
        syn::visit::visit_item_mod(self, i);
    }

    fn visit_item_fn(&mut self, i: &'ast ItemFn) {
        let prev = std::mem::replace(&mut self.current_fn, i.sig.ident.to_string());
        self.check_sig(&i.sig);
        visit::visit_item_fn(self, i);
        self.current_fn = prev;
    }

    fn visit_impl_item_fn(&mut self, i: &'ast ImplItemFn) {
        let prev = std::mem::replace(&mut self.current_fn, format!("impl::{}", i.sig.ident));
        self.check_sig(&i.sig);
        visit::visit_impl_item_fn(self, i);
        self.current_fn = prev;
    }

    fn visit_trait_item_fn(&mut self, i: &'ast TraitItemFn) {
        let prev = std::mem::replace(&mut self.current_fn, format!("trait::{}", i.sig.ident));
        self.check_sig(&i.sig);
        visit::visit_trait_item_fn(self, i);
        self.current_fn = prev;
    }

    fn visit_item_trait(&mut self, i: &'ast ItemTrait) {
        if i.unsafety.is_some() {
            let detail = format!("unsafe trait `{}` is forbidden", i.ident);
            self.push(ERR_W2_UNSAFE, detail.clone());
            self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        }
        visit::visit_item_trait(self, i);
    }

    fn visit_item_impl(&mut self, i: &'ast ItemImpl) {
        if i.unsafety.is_some() {
            self.push(ERR_W2_UNSAFE, "unsafe impl block is forbidden");
            self.push(ERR_W2_UNSAFE_FORBIDDEN, "unsafe impl block is forbidden");
        }
        visit::visit_item_impl(self, i);
    }

    fn visit_item_union(&mut self, i: &'ast ItemUnion) {
        let detail = format!("union `{}` is forbidden in Rust-0", i.ident);
        self.push(ERR_W2_UNSAFE, detail.clone());
        self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        visit::visit_item_union(self, i);
    }

    fn visit_item_foreign_mod(&mut self, i: &'ast ItemForeignMod) {
        self.push(ERR_W2_UNSAFE, "extern foreign block is forbidden in Rust-0");
        self.push(
            ERR_W2_UNSAFE_FORBIDDEN,
            "extern foreign block is forbidden in Rust-0",
        );
        visit::visit_item_foreign_mod(self, i);
    }

    fn visit_item_static(&mut self, i: &'ast ItemStatic) {
        if matches!(i.mutability, StaticMutability::Mut(_)) {
            let detail = format!("static mut `{}` is forbidden", i.ident);
            self.push(ERR_W2_UNSAFE, detail.clone());
            self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        }
        visit::visit_item_static(self, i);
    }

    fn visit_expr_unsafe(&mut self, i: &'ast ExprUnsafe) {
        self.push(ERR_W2_UNSAFE, "unsafe { ... } block is forbidden in Rust-0");
        self.push(
            ERR_W2_UNSAFE_FORBIDDEN,
            "unsafe { ... } block is forbidden in Rust-0",
        );
        visit::visit_expr_unsafe(self, i);
    }

    fn visit_attribute(&mut self, i: &'ast Attribute) {
        if let Some(first) = i.path().segments.first()
            && FORBIDDEN_ATTRS.iter().any(|&a| first.ident == a)
        {
            let detail = format!("forbidden attribute `#[{}(...)]` in Rust-0", first.ident);
            self.push(ERR_W2_UNSAFE, detail.clone());
            self.push(ERR_W2_UNSAFE_FORBIDDEN, detail);
        }
        visit::visit_attribute(self, i);
    }

    fn visit_item_macro(&mut self, i: &'ast ItemMacro) {
        if i.ident.is_some() || i.mac.path.is_ident("macro_rules") {
            let detail = "custom macro_rules! definition is forbidden in Rust-0";
            self.push(ERR_W2_MACRO, detail);
            self.push(ERR_W2_MACRO_FORBIDDEN, detail);
            return;
        }
        visit::visit_item_macro(self, i);
    }

    fn visit_macro(&mut self, i: &'ast Macro) {
        let is_allowed = i.path.segments.last().is_some_and(|s| {
            ALLOWED_MACROS.iter().any(|&m| s.ident == m)
                || (self.allow_host_output_macros
                    && HOST_MAIN_OUTPUT_MACROS.iter().any(|&m| s.ident == m))
        });
        if !is_allowed {
            let name = i
                .path
                .segments
                .last()
                .map(|s| s.ident.to_string())
                .unwrap_or_default();
            let detail = format!("macro invocation `{name}!` is not in Rust-0 whitelist");
            self.push(ERR_W2_MACRO, detail.clone());
            self.push(ERR_W2_MACRO_FORBIDDEN, detail);
            if PANIC_MACROS.iter().any(|&p| name == p) {
                self.push(
                    ERR_W2_PANIC,
                    format!("panicking macro `{name}!` is forbidden in Rust-0"),
                );
            }
        }
        visit::visit_macro(self, i);
    }

    fn visit_lifetime(&mut self, i: &'ast Lifetime) {
        let detail = format!("explicit lifetime `'{}` is forbidden in Rust-0", i.ident);
        self.push(ERR_W2_LIFETIME, detail.clone());
        self.push(ERR_W2_LIFETIME_FORBIDDEN, detail);
        visit::visit_lifetime(self, i);
    }

    fn visit_type_trait_object(&mut self, i: &'ast TypeTraitObject) {
        let detail = "dynamic dispatch `dyn Trait` is forbidden in Rust-0";
        self.push(ERR_W2_DYN, detail);
        self.push(ERR_W2_DYN_TRAIT_FORBIDDEN, detail);
        visit::visit_type_trait_object(self, i);
    }

    fn visit_type_fn_ptr(&mut self, i: &'ast TypeFnPtr) {
        self.push(
            ERR_W2_INDIRECT_CALL,
            "function pointer type `fn(...)` is forbidden in Rust-0 (static call-graph bound)",
        );
        visit::visit_type_fn_ptr(self, i);
    }

    fn visit_expr_closure(&mut self, i: &'ast ExprClosure) {
        self.push(
            ERR_W2_INDIRECT_CALL,
            "closure expression is forbidden in Rust-0 (static call-graph bound)",
        );
        visit::visit_expr_closure(self, i);
    }

    fn visit_path(&mut self, i: &'ast Path) {
        for seg in &i.segments {
            if FORBIDDEN_COLLECTIONS.iter().any(|&c| seg.ident == c) {
                self.push(
                    ERR_W2_HASH_COLL,
                    format!(
                        "non-deterministic collection `{}` is forbidden in Rust-0",
                        seg.ident
                    ),
                );
            }
        }
        visit::visit_path(self, i);
    }

    fn visit_use_name(&mut self, i: &'ast UseName) {
        if FORBIDDEN_COLLECTIONS.iter().any(|&c| i.ident == c) {
            self.push(
                ERR_W2_HASH_COLL,
                format!("importing `{}` is forbidden in Rust-0", i.ident),
            );
        }
        visit::visit_use_name(self, i);
    }

    fn visit_use_rename(&mut self, i: &'ast UseRename) {
        if FORBIDDEN_COLLECTIONS.iter().any(|&c| i.ident == c) {
            self.push(
                ERR_W2_HASH_COLL,
                format!("importing `{}` is forbidden in Rust-0", i.ident),
            );
        }
        visit::visit_use_rename(self, i);
    }

    fn visit_expr_async(&mut self, i: &'ast ExprAsync) {
        let detail = "async block is forbidden in Rust-0";
        self.push(ERR_W2_ASYNC, detail);
        self.push(ERR_W2_ASYNC_FORBIDDEN, detail);
        visit::visit_expr_async(self, i);
    }

    fn visit_expr_await(&mut self, i: &'ast ExprAwait) {
        let detail = "`.await` expression is forbidden in Rust-0";
        self.push(ERR_W2_ASYNC, detail);
        self.push(ERR_W2_ASYNC_FORBIDDEN, detail);
        visit::visit_expr_await(self, i);
    }

    fn visit_expr_index(&mut self, i: &'ast ExprIndex) {
        let detail = "raw slice/array indexing `x[i]` is forbidden in Rust-0; use `core_m0::verified_index(&x, i)` or `.get(i)` (Wall 2 C-17)";
        self.push(ERR_W2_INDEX, detail);
        self.push(ERR_W2_INDEXING_FORBIDDEN, detail);
        visit::visit_expr_index(self, i);
    }

    fn visit_expr_call(&mut self, i: &'ast ExprCall) {
        if let Expr::Path(ep) = i.func.as_ref() {
            if is_certified_verified_index_path(&ep.path) {
                if i.args.len() < 2 || i.args.len() > 3 {
                    let detail = format!(
                        "`{CERTIFIED_INDEX_PRIMITIVE}` requires 2 or 3 arguments (`(&buf, idx)` or `(&buf, idx, proof_witness)`), got {} (Wall 2 C-17)",
                        i.args.len()
                    );
                    self.push(ERR_W2_INDEX, detail.clone());
                    self.push(ERR_W2_INDEXING_FORBIDDEN, detail);
                } else {
                    self.verified_index_calls = self.verified_index_calls.saturating_add(1);
                }
            } else if let Some(last) = ep.path.segments.last() {
                if last.ident == "verified_index" {
                    let detail = format!(
                        "unqualified or non-`core_m0` call to `verified_index` is forbidden; only `{CERTIFIED_INDEX_PRIMITIVE}` is certified in Wall 2 (C-17)"
                    );
                    self.push(ERR_W2_INDEX, detail.clone());
                    self.push(ERR_W2_INDEXING_FORBIDDEN, detail);
                } else if last.ident == "get_unchecked" || last.ident == "get_unchecked_mut" {
                    let detail = format!(
                        "unchecked indexing call `{}` is forbidden in Rust-0; use `{CERTIFIED_INDEX_PRIMITIVE}` (Wall 2 C-17)",
                        last.ident
                    );
                    self.push(ERR_W2_INDEX, detail.clone());
                    self.push(ERR_W2_INDEXING_FORBIDDEN, detail);
                } else if last.ident == "panic_any"
                    || last.ident == "begin_panic"
                    || ep.path.segments.iter().any(|seg| seg.ident == "panicking")
                {
                    let detail = format!(
                        "panicking function call `{}` is forbidden in Rust-0",
                        last.ident
                    );
                    self.push(ERR_W2_PANIC, detail.clone());
                    self.push(ERR_W2_PANIC_CALL, detail.clone());
                    self.push(ERR_W2_PANIC_CALL_FORBIDDEN, detail);
                }
            }
        } else {
            self.push(
                ERR_W2_INDIRECT_CALL,
                "indirect function pointer or closure call expression is forbidden in Rust-0",
            );
        }
        visit::visit_expr_call(self, i);
    }

    fn visit_expr_path(&mut self, i: &'ast syn::ExprPath) {
        if self.forbid_heap_alloc {
            let len = i.path.segments.len();
            if len >= 2
                && let (Some(owner_seg), Some(func_seg)) =
                    (i.path.segments.iter().nth(len - 2), i.path.segments.last())
            {
                let is_heap = (owner_seg.ident == "Vec"
                    && (func_seg.ident == "new"
                        || func_seg.ident == "with_capacity"
                        || func_seg.ident == "from"
                        || func_seg.ident == "default"))
                    || (owner_seg.ident == "Box"
                        && (func_seg.ident == "new"
                            || func_seg.ident == "default"
                            || func_seg.ident == "from"))
                    || (owner_seg.ident == "BTreeMap"
                        && (func_seg.ident == "new"
                            || func_seg.ident == "default"
                            || func_seg.ident == "from"))
                    || (owner_seg.ident == "BTreeSet"
                        && (func_seg.ident == "new"
                            || func_seg.ident == "default"
                            || func_seg.ident == "from"))
                    || (owner_seg.ident == "String"
                        && (func_seg.ident == "from"
                            || func_seg.ident == "new"
                            || func_seg.ident == "with_capacity"
                            || func_seg.ident == "default"))
                    || (owner_seg.ident == "ToString" && func_seg.ident == "to_string")
                    || (owner_seg.ident == "ToOwned" && func_seg.ident == "to_owned");
                if is_heap {
                    self.push(
                        ERR_W2_HEAP_ALLOC,
                        format!(
                            "heap-allocating call `{}::{}` is forbidden in core_m0",
                            owner_seg.ident, func_seg.ident
                        ),
                    );
                }
            }
        }
        visit::visit_expr_path(self, i);
    }

    fn visit_expr_method_call(&mut self, i: &'ast ExprMethodCall) {
        if self.forbid_heap_alloc && (i.method == "to_string" || i.method == "to_owned") {
            self.push(
                ERR_W2_HEAP_ALLOC,
                format!(
                    "heap-allocating method `.{}()` is forbidden in core_m0",
                    i.method
                ),
            );
        }
        if FORBIDDEN_METHODS.iter().any(|&m| i.method == m) {
            let detail = format!(
                "potentially panicking method `.{}()` is forbidden in Rust-0",
                i.method
            );
            self.push(ERR_W2_PANIC_CALL, detail.clone());
            self.push(ERR_W2_PANIC_CALL_FORBIDDEN, detail.clone());
            self.push(ERR_W2_PANIC, detail);
        }
        visit::visit_expr_method_call(self, i);
    }

    fn visit_expr_for_loop(&mut self, i: &'ast ExprForLoop) {
        let is_bounded = is_bounded_literal_range(&i.expr);
        if !is_bounded {
            self.push(
                ERR_W2_UNBOUNDED_LOOP,
                "`for` loop iterator must be a statically bounded integer literal range `start..end` or `start..=end` in Rust-0 (Wall 2 C-15)",
            );
        }
        if is_bounded {
            self.bounded_for_depth = self.bounded_for_depth.saturating_add(1);
        }
        visit::visit_expr_for_loop(self, i);
        if is_bounded {
            self.bounded_for_depth = self.bounded_for_depth.saturating_sub(1);
        }
    }

    fn visit_expr_break(&mut self, i: &'ast ExprBreak) {
        if self.bounded_for_depth == 0 || i.expr.is_some() {
            self.push(
                ERR_W2_UNBOUNDED_LOOP,
                "`break` is permitted only without a value inside a statically bounded literal-range `for` loop in Rust-0 (Wall 2 C-15)",
            );
        }
        visit::visit_expr_break(self, i);
    }

    fn visit_expr_continue(&mut self, i: &'ast ExprContinue) {
        if self.bounded_for_depth == 0 {
            self.push(
                ERR_W2_UNBOUNDED_LOOP,
                "`continue` is permitted only inside a statically bounded literal-range `for` loop in Rust-0 (Wall 2 C-15)",
            );
        }
        visit::visit_expr_continue(self, i);
    }

    fn visit_expr_while(&mut self, i: &'ast ExprWhile) {
        self.push(
            ERR_W2_UNBOUNDED_LOOP,
            "unbounded `while` loop is forbidden in Rust-0 (Wall 2 C-15)",
        );
        visit::visit_expr_while(self, i);
    }

    fn visit_expr_loop(&mut self, i: &'ast ExprLoop) {
        self.push(
            ERR_W2_UNBOUNDED_LOOP,
            "unbounded `loop` expression is forbidden in Rust-0 (Wall 2 C-15)",
        );
        visit::visit_expr_loop(self, i);
    }
}

#[inline]
fn push_violation(
    violations: &mut Vec<AstViolation>,
    context: &str,
    code: &'static str,
    detail: impl Into<String>,
) {
    violations.push(AstViolation {
        code,
        context: context.to_owned(),
        detail: detail.into(),
    });
}

#[derive(Clone, Copy)]
pub(super) struct LayoutCtx<'a> {
    pub(super) type_defs: &'a BTreeMap<String, TypeDef>,
    pub(super) current_self_ty: Option<&'a Type>,
    pub(super) current_fn: &'a str,
    pub(super) max_stack_limit: usize,
    pub(super) abi: TargetAbi,
}

pub(super) fn estimate_type_layout_inner(
    ctx: LayoutCtx<'_>,
    violations: &mut Vec<AstViolation>,
    ty: &Type,
    depth: usize,
) -> TypeLayout {
    if depth > MAX_TYPE_DEPTH {
        push_violation(
            violations,
            ctx.current_fn,
            ERR_W2_STACK_OVERFLOW,
            "type nesting depth exceeds MAX_TYPE_DEPTH (possible recursive type)",
        );
        return TypeLayout {
            size: ctx.max_stack_limit.saturating_add(1),
            align: ctx.abi.metrics().pointer_align,
        };
    }
    let metrics = ctx.abi.metrics();
    match ty {
        Type::Path(tp) => {
            if let Some(seg) = tp.path.segments.last() {
                if seg.ident == "Option" {
                    if let Some(inner) = first_generic_type(&seg.arguments) {
                        let inner_layout =
                            estimate_type_layout_inner(ctx, violations, inner, depth + 1);
                        cross_crate::enum_tagged_layout(&[
                            inner_layout,
                            TypeLayout { size: 0, align: 1 },
                        ])
                    } else {
                        TypeLayout {
                            size: metrics.pointer_bytes.saturating_mul(2),
                            align: metrics.pointer_align,
                        }
                    }
                } else if seg.ident == "GiftFailure" {
                    // GiftFailure<E> = Domain(E) | Numeric(GiftFault)
                    if let Some(err_ty) = first_generic_type(&seg.arguments) {
                        let domain_layout =
                            estimate_type_layout_inner(ctx, violations, err_ty, depth + 1);
                        let fault_layout = TypeLayout { size: 1, align: 1 };
                        cross_crate::enum_tagged_layout(&[domain_layout, fault_layout])
                    } else {
                        push_violation(
                            violations,
                            ctx.current_fn,
                            ERR_W2_UNKNOWN_TYPE_SIZE,
                            "generic `GiftFailure<E>` requires an explicit error type argument `E` (Wall 2 C-16 fail-closed)",
                        );
                        TypeLayout { size: 0, align: 1 }
                    }
                } else if seg.ident == "Result" {
                    let (ok_arg, err_arg) = two_generic_types(&seg.arguments);
                    match (ok_arg, err_arg) {
                        (Some(ok_ty), Some(err_ty)) => {
                            let ok_layout =
                                estimate_type_layout_inner(ctx, violations, ok_ty, depth + 1);
                            let err_layout =
                                estimate_type_layout_inner(ctx, violations, err_ty, depth + 1);
                            cross_crate::enum_tagged_layout(&[ok_layout, err_layout])
                        }
                        _ => {
                            let ident = path_key(&tp.path);
                            if ctx.type_defs.contains_key(&ident) {
                                estimate_named_type_layout_inner(ctx, violations, &ident, depth)
                            } else {
                                push_violation(
                                    violations,
                                    ctx.current_fn,
                                    ERR_W2_UNKNOWN_TYPE_SIZE,
                                    "`Result<T, E>` requires both `T` and `E` type arguments for bounded layout (Wall 2 C-16 fail-closed)",
                                );
                                TypeLayout { size: 0, align: 1 }
                            }
                        }
                    }
                } else {
                    let ident = path_key(&tp.path);
                    estimate_named_type_layout_inner(ctx, violations, &ident, depth)
                }
            } else {
                push_violation(
                    violations,
                    ctx.current_fn,
                    ERR_W2_UNKNOWN_TYPE_SIZE,
                    "empty type path has unknown stack size in Rust-0 (Wall 2 C-16 fail-closed)",
                );
                TypeLayout { size: 0, align: 1 }
            }
        }
        Type::Array(arr) => {
            let elem = estimate_type_layout_inner(ctx, violations, &arr.elem, depth + 1);
            match parse_usize_const(&arr.len) {
                Some(n) => {
                    let stride = align_up(elem.size, elem.align);
                    TypeLayout {
                        size: stride.saturating_mul(n),
                        align: elem.align,
                    }
                }
                None => {
                    push_violation(
                        violations,
                        ctx.current_fn,
                        ERR_W2_STACK_OVERFLOW,
                        "non-literal [T; N] array length cannot be statically bounded",
                    );
                    TypeLayout {
                        size: ctx.max_stack_limit.saturating_add(1),
                        align: elem.align,
                    }
                }
            }
        }
        Type::Tuple(tup) => {
            let elem_layouts = tup
                .elems
                .iter()
                .map(|e| estimate_type_layout_inner(ctx, violations, e, depth + 1))
                .collect::<Vec<_>>();
            cross_crate::fields_layout(&elem_layouts)
        }
        Type::Reference(r) => match r.elem.as_ref() {
            Type::Slice(_) => TypeLayout {
                size: metrics.pointer_bytes.saturating_mul(2),
                align: metrics.pointer_align,
            },
            Type::Path(p) if p.path.is_ident("str") => TypeLayout {
                size: metrics.pointer_bytes.saturating_mul(2),
                align: metrics.pointer_align,
            },
            _ => TypeLayout {
                size: metrics.pointer_bytes,
                align: metrics.pointer_align,
            },
        },
        Type::Never(_) => TypeLayout { size: 0, align: 1 },
        Type::Ptr(_) => TypeLayout {
            size: metrics.pointer_bytes,
            align: metrics.pointer_align,
        },
        Type::Group(g) => estimate_type_layout_inner(ctx, violations, &g.elem, depth + 1),
        Type::Paren(p) => estimate_type_layout_inner(ctx, violations, &p.elem, depth + 1),
        _ => {
            push_violation(
                violations,
                ctx.current_fn,
                ERR_W2_UNKNOWN_TYPE_SIZE,
                "unrecognized Rust type form has unknown stack size in Rust-0 (Wall 2 C-16 fail-closed)",
            );
            TypeLayout { size: 0, align: 1 }
        }
    }
}

pub(super) fn estimate_named_type_layout_inner(
    ctx: LayoutCtx<'_>,
    violations: &mut Vec<AstViolation>,
    ident: &str,
    depth: usize,
) -> TypeLayout {
    let metrics = ctx.abi.metrics();
    match ident {
        "bool" | "u8" | "i8" | "NonZeroU8" | "NonZeroI8" | "Ordering" => {
            TypeLayout { size: 1, align: 1 }
        }
        "u16" | "i16" | "NonZeroU16" | "NonZeroI16" => TypeLayout { size: 2, align: 2 },
        "u32" | "i32" | "f32" | "char" | "NonZeroU32" | "NonZeroI32" => {
            TypeLayout { size: 4, align: 4 }
        }
        "u64" | "i64" | "f64" | "NonZeroU64" | "NonZeroI64" => TypeLayout { size: 8, align: 8 },
        "usize" | "isize" | "NonZeroUsize" | "NonZeroIsize" | "Box" => TypeLayout {
            size: metrics.pointer_bytes,
            align: metrics.pointer_align,
        },
        "u128" | "i128" | "NonZeroU128" | "NonZeroI128" => TypeLayout {
            size: 16,
            align: metrics.i128_align,
        },
        "String"
        | "Vec"
        | "BTreeMap"
        | "BTreeSet"
        | "std::string::String"
        | "alloc::string::String"
        | "std::vec::Vec"
        | "alloc::vec::Vec"
        | "std::collections::BTreeMap"
        | "alloc::collections::BTreeMap"
        | "std::collections::BTreeSet"
        | "alloc::collections::BTreeSet" => TypeLayout {
            size: metrics.pointer_bytes.saturating_mul(3),
            align: metrics.pointer_align,
        },
        "PhantomData" | "core::marker::PhantomData" | "std::marker::PhantomData" => {
            TypeLayout { size: 0, align: 1 }
        }
        "Self" => {
            if let Some(self_ty) = ctx.current_self_ty {
                estimate_type_layout_inner(ctx, violations, self_ty, depth + 1)
            } else {
                push_violation(
                    violations,
                    ctx.current_fn,
                    ERR_W2_UNKNOWN_TYPE_SIZE,
                    "`Self` outside impl context has unknown stack size (Wall 2 C-16 fail-closed)",
                );
                TypeLayout { size: 0, align: 1 }
            }
        }
        other => match ctx.type_defs.get(other) {
            Some(TypeDef::Struct(fields)) => {
                let layouts = fields
                    .iter()
                    .map(|f| estimate_type_layout_inner(ctx, violations, f, depth + 1))
                    .collect::<Vec<_>>();
                cross_crate::fields_layout(&layouts)
            }
            Some(TypeDef::Enum(variants)) => {
                let variant_layouts = variants
                    .iter()
                    .map(|v| {
                        let fl = v
                            .iter()
                            .map(|f| estimate_type_layout_inner(ctx, violations, f, depth + 1))
                            .collect::<Vec<_>>();
                        cross_crate::fields_layout(&fl)
                    })
                    .collect::<Vec<_>>();
                cross_crate::enum_tagged_layout(&variant_layouts)
            }
            Some(TypeDef::Alias(aliased)) => {
                estimate_type_layout_inner(ctx, violations, aliased, depth + 1)
            }
            None => {
                if other == "GiftFault" || other.ends_with("::GiftFault") {
                    TypeLayout { size: 1, align: 1 }
                } else {
                    push_violation(
                        violations,
                        ctx.current_fn,
                        ERR_W2_UNKNOWN_TYPE_SIZE,
                        format!(
                            "unknown external type `{other}` has unprovable stack size in Rust-0 (Wall 2 C-16 fail-closed)"
                        ),
                    );
                    TypeLayout { size: 0, align: 1 }
                }
            }
        },
    }
}

#[inline]
fn is_int_literal_expr(expr: &Expr) -> bool {
    match expr {
        Expr::Lit(el) => matches!(el.lit, syn::Lit::Int(_)),
        Expr::Paren(p) => is_int_literal_expr(&p.expr),
        Expr::Group(g) => is_int_literal_expr(&g.expr),
        Expr::Unary(u) if matches!(u.op, syn::UnOp::Neg(_)) => is_int_literal_expr(&u.expr),
        _ => false,
    }
}

#[inline]
fn is_bounded_literal_range(expr: &Expr) -> bool {
    match expr {
        Expr::Paren(p) => is_bounded_literal_range(&p.expr),
        Expr::Group(g) => is_bounded_literal_range(&g.expr),
        Expr::Range(r) => {
            r.start.as_deref().is_some_and(is_int_literal_expr)
                && r.end.as_deref().is_some_and(is_int_literal_expr)
        }
        _ => false,
    }
}

#[inline]
fn is_certified_verified_index_path(path: &Path) -> bool {
    let mut iter = path.segments.iter();
    match path.segments.len() {
        2 => matches!(
            (iter.next(), iter.next()),
            (Some(module), Some(func))
                if module.ident == "core_m0" && func.ident == "verified_index"
        ),
        3 => matches!(
            (iter.next(), iter.next(), iter.next()),
            (Some(root), Some(module), Some(func))
                if root.ident == "crate"
                    && module.ident == "core_m0"
                    && func.ident == "verified_index"
        ),
        _ => false,
    }
}

fn extract_field_types(fields: &Fields) -> Vec<Type> {
    match fields {
        Fields::Named(f) => f.named.iter().map(|x| x.ty.clone()).collect(),
        Fields::Unnamed(f) => f.unnamed.iter().map(|x| x.ty.clone()).collect(),
        Fields::Unit => Vec::new(),
    }
}

#[inline]
fn first_generic_type(args: &syn::PathArguments) -> Option<&Type> {
    if let syn::PathArguments::AngleBracketed(ab) = args {
        for arg in &ab.args {
            if let syn::GenericArgument::Type(t) = arg {
                return Some(t);
            }
        }
    }
    None
}

#[inline]
fn two_generic_types(args: &syn::PathArguments) -> (Option<&Type>, Option<&Type>) {
    let mut first = None;
    let mut second = None;
    if let syn::PathArguments::AngleBracketed(ab) = args {
        for arg in &ab.args {
            if let syn::GenericArgument::Type(t) = arg {
                if first.is_none() {
                    first = Some(t);
                } else {
                    second = Some(t);
                    break;
                }
            }
        }
    }
    (first, second)
}

#[inline]
fn parse_usize_const(expr: &Expr) -> Option<usize> {
    if let Expr::Lit(el) = expr
        && let syn::Lit::Int(li) = &el.lit
    {
        return li.base10_parse::<usize>().ok();
    }
    None
}

#[inline]
const fn align8(sz: usize) -> usize {
    if sz == 0 {
        0
    } else {
        (sz.saturating_add(7)) & !7
    }
}

#[cfg(test)]
mod wall2_ast_verifier_tests {
    use super::{CORE_M0_MAX_STACK_BYTES, Rust0Config, TargetStackPolicy, verify_rust0_source};
    use crate::error_codes::*;

    fn assert_rejected_with(src: &str, cfg: Rust0Config, expected_code: &str) {
        match verify_rust0_source(src, cfg) {
            Err(errs) => {
                assert!(
                    errs.iter().any(|v| v.code == expected_code),
                    "expected {expected_code} for `{src}`, got: {errs:?}"
                );
            }
            Ok(report) => {
                panic!("expected {expected_code} for `{src}`, but passed with {report:?}");
            }
        }
    }

    #[test]
    fn rejects_while_loop_with_unbounded_loop_violation() {
        assert_rejected_with(
            "fn spin() { while true {} }",
            Rust0Config::strict_core_m0(),
            ERR_W2_UNBOUNDED_LOOP,
        );
    }

    #[test]
    fn rejects_infinite_loop_with_unbounded_loop_violation() {
        assert_rejected_with(
            "fn forever() { loop {} }",
            Rust0Config::strict_core_m0(),
            ERR_W2_UNBOUNDED_LOOP,
        );
    }

    #[test]
    fn rejects_unbounded_for_loops_and_accepts_bounded_literal_ranges() {
        for src in [
            "pub fn f(n: usize) -> usize { let mut s = 0usize; for i in 0..n { s = s.saturating_add(i); } s }",
            "pub fn f() -> usize { let mut s = 0usize; for i in 0.. { s = s.saturating_add(i); } s }",
            "pub fn f(xs: &[u64]) -> u64 { let mut s = 0u64; for x in xs.iter() { s = s.saturating_add(*x); } s }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_UNBOUNDED_LOOP);
        }

        let bounded =
            "pub fn f() -> u64 { let mut s = 0u64; for i in 0..=8 { s = s.saturating_add(i); } s }";
        assert!(verify_rust0_source(bounded, Rust0Config::strict_core_m0()).is_ok());
    }

    #[test]
    fn rejects_unsafe_constructs_and_unions() {
        for src in [
            "pub fn f() { unsafe { let _x: u64 = 1; } }",
            "pub unsafe fn f() -> u64 { 1 }",
            r#"extern "C" { fn abort(); }"#,
            "static mut COUNTER: u64 = 0;",
            "pub union RawBits { a: u64, b: f64 } pub fn f() {}",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_UNSAFE);
        }
    }

    #[test]
    fn rejects_non_whitelisted_macros_and_macro_rules() {
        for src in [
            "macro_rules! hidden { () => {}; } pub fn f() {}",
            r#"pub fn f() { panic!("boom"); }"#,
            r#"pub fn f() { println!("hi"); }"#,
            "pub fn f() { let _v = vec![1u64, 2u64]; }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_MACRO);
        }
    }

    #[test]
    fn rejects_non_deterministic_hashmap_and_hashset() {
        for src in [
            "use std::collections::HashMap; pub fn f() {}",
            "use std::collections::HashSet as BadSet; pub fn f() {}",
            "pub fn f() { let _s: std::collections::HashMap<u64, u64>; }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_HASH_COLL);
        }
    }

    #[test]
    fn rejects_direct_mutual_and_method_call_recursion() {
        let direct =
            "pub fn countdown(n: u64) -> u64 { if n == 0 { 0 } else { countdown(n - 1) } }";
        assert_rejected_with(direct, Rust0Config::strict_core_m0(), ERR_W2_RECURSION);

        let mutual = r#"
            pub fn ping(n: u64) -> u64 { if n == 0 { 0 } else { pong(n - 1) } }
            pub fn pong(n: u64) -> u64 { if n == 0 { 0 } else { ping(n - 1) } }
        "#;
        assert_rejected_with(mutual, Rust0Config::strict_core_m0(), ERR_W2_RECURSION);

        let method_rec = r#"
            pub struct Counter { pub n: u64 }
            impl Counter {
                pub fn recurse(&self, k: u64) -> u64 {
                    if k == 0 { self.n } else { self.recurse(k - 1) }
                }
            }
        "#;
        assert_rejected_with(method_rec, Rust0Config::strict_core_m0(), ERR_W2_RECURSION);
    }

    #[test]
    fn audits_nested_mod_const_and_static_in_pass3() {
        let nested_mod_overflow = r#"
            mod inner {
                pub fn huge() -> u8 { let _buf: [u8; 16385] = [0u8; 16385]; 0 }
            }
        "#;
        assert_rejected_with(
            nested_mod_overflow,
            Rust0Config::strict_core_m0(),
            ERR_W2_STACK_OVERFLOW,
        );

        let huge_const = "pub const BIG: [u8; 16385] = [0u8; 16385];";
        assert_rejected_with(
            huge_const,
            Rust0Config::strict_core_m0(),
            ERR_W2_STACK_OVERFLOW,
        );

        let huge_static = "pub static BIG_S: [u8; 16385] = [0u8; 16385];";
        assert_rejected_with(
            huge_static,
            Rust0Config::strict_core_m0(),
            ERR_W2_STACK_OVERFLOW,
        );
    }

    #[test]
    fn rejects_expanded_heap_allocations_in_strict_core_m0() {
        for src in [
            "pub fn f() { let _v = Vec::from([1u8, 2u8]); }",
            "pub fn f() { let _b: Box<u64> = Box::default(); }",
            "pub fn f() { let _m: BTreeMap<u64, u64> = BTreeMap::new(); }",
            "pub fn f() { let _s: BTreeSet<u64> = BTreeSet::new(); }",
            "pub fn f() { let _t = String::new(); }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_HEAP_ALLOC);
        }
    }

    #[test]
    fn rejects_stack_frame_exceeding_embedded_policy_and_allows_larger_target_policy() {
        let single = "pub fn huge() -> u8 { let _buf: [u8; 16385] = [0u8; 16385]; 0 }";
        assert_rejected_with(single, Rust0Config::strict_core_m0(), ERR_W2_STACK_OVERFLOW);

        let large_target_cfg =
            Rust0Config::with_stack_policy(TargetStackPolicy::new(128 * 1024, None), true);
        assert!(verify_rust0_source(single, large_target_cfg).is_ok());

        let chain = r#"
            pub fn leaf() -> u8 { let _a: [u8; 9000] = [0u8; 9000]; 0 }
            pub fn root() -> u8 { let _b: [u8; 9000] = [0u8; 9000]; leaf() }
        "#;
        assert_rejected_with(chain, Rust0Config::strict_core_m0(), ERR_W2_STACK_OVERFLOW);
    }

    #[test]
    fn rejects_unknown_external_type_fail_closed_c16() {
        for src in [
            "pub fn f(x: ExternalOpaque) -> u64 { 0 }",
            "pub fn f() -> UnknownExternalReturn { loop_free() } pub fn loop_free() -> u64 { 0 }",
            "pub fn f() -> u64 { let _x: MysteryExternalType; 0 }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_UNKNOWN_TYPE_SIZE);
            assert_rejected_with(src, Rust0Config::default(), ERR_W2_UNKNOWN_TYPE_SIZE);
        }
    }

    #[test]
    fn accepts_known_primitives_local_types_and_impl_self_within_default_policy() {
        let src = r#"
            pub type Amount = i64;
            pub struct Account { pub balance: Amount, pub nonce: u64 }
            pub enum Status { Ok, Denied }
            impl Account {
                pub fn peek(&self) -> Amount { self.balance }
                pub fn consume(self) -> u64 { self.nonce }
            }
            pub fn check(a: Account, flag: Status) -> Option<Amount> {
                if matches!(flag, Status::Ok) {
                    Some(a.balance)
                } else {
                    None
                }
            }
        "#;
        match verify_rust0_source(src, Rust0Config::strict_core_m0()) {
            Ok(report) => {
                assert_eq!(report.function_count, 3);
                assert!(report.max_call_chain_stack_bytes <= CORE_M0_MAX_STACK_BYTES);
            }
            Err(errs) => panic!("valid Rust-0 with known types must pass, got: {errs:?}"),
        }
    }

    #[test]
    fn accepts_certified_core_m0_verified_index_c17() {
        let src_two_arg = r#"
            pub fn read_slot(buf: &[u64], idx: usize) -> u64 {
                core_m0::verified_index(&buf, idx)
            }
        "#;
        match verify_rust0_source(src_two_arg, Rust0Config::strict_core_m0()) {
            Ok(report) => {
                assert_eq!(report.function_count, 1);
                assert_eq!(report.verified_index_calls, 1);
                assert!(report.max_call_chain_stack_bytes <= CORE_M0_MAX_STACK_BYTES);
            }
            Err(errs) => {
                panic!("core_m0::verified_index(&buf, idx) must pass Wall 2, got: {errs:?}")
            }
        }

        let src_three_arg = r#"
            pub fn read_slot_with_witness(buf: &[u64], idx: usize, proof_witness: u64) -> u64 {
                core_m0::verified_index(&buf, idx, proof_witness)
            }
        "#;
        match verify_rust0_source(src_three_arg, Rust0Config::strict_core_m0()) {
            Ok(report) => {
                assert_eq!(report.function_count, 1);
                assert_eq!(report.verified_index_calls, 1);
            }
            Err(errs) => {
                panic!(
                    "core_m0::verified_index(&buf, idx, proof_witness) must pass Wall 2, got: {errs:?}"
                )
            }
        }
    }

    #[test]
    fn rejects_raw_indexing_and_uncertified_verified_index_c17() {
        for src in [
            "pub fn bad_raw(buf: &[u64], idx: usize) -> u64 { buf[idx] }",
            "pub fn bad_unqualified(buf: &[u64], idx: usize) -> u64 { verified_index(&buf, idx) }",
            "pub fn bad_spoofed(buf: &[u64], idx: usize) -> u64 { evil::verified_index(&buf, idx) }",
            "pub fn bad_arity(buf: &[u64]) -> u64 { core_m0::verified_index(&buf) }",
            "pub fn bad_nested_raw(buf: &[u64], idxs: &[usize]) -> u64 { core_m0::verified_index(&buf, idxs[0]) }",
        ] {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), ERR_W2_INDEX);
        }
    }
    #[test]
    fn rejects_all_canonical_wall2_ast_codes_and_accepts_valid_rust0() {
        let canonical_cases: &[(&str, &str)] = &[
            ("pub async fn f() -> u64 { 1 }", ERR_W2_ASYNC_FORBIDDEN),
            (
                "pub fn f() { let _fut = async { 1u64 }; }",
                ERR_W2_ASYNC_FORBIDDEN,
            ),
            (
                "pub fn rec(n: u64) -> u64 { if n == 0 { 0 } else { rec(n - 1) } }",
               
            ),
            (
                "pub fn f(x: &dyn core::fmt::Debug) { let _ = x; }",
                ERR_W2_DYN_TRAIT_FORBIDDEN,
            ),
            (
                "pub fn f(xs: &[u64], i: usize) -> u64 { xs[i] }",
                ERR_W2_INDEXING_FORBIDDEN,
            ),
            (
                "pub fn f(cb: fn(u64) -> u64, x: u64) -> u64 { cb(x) }",
                ERR_W2_INDIRECT_CALL,
            ),
            (
                "pub fn f(x: u64) -> u64 { (|v: u64| v.saturating_add(1))(x) }",
                ERR_W2_INDIRECT_CALL,
            ),
            (
                "pub fn f<'a>(x: &'a u64) -> &'a u64 { x }",
                ERR_W2_LIFETIME_FORBIDDEN,
            ),
            (
                "macro_rules! m { () => {}; } pub fn f() {}",
                ERR_W2_MACRO_FORBIDDEN,
            ),
            (r#"pub fn f() { panic!("boom"); }"#, ERR_W2_PANIC),
            (
                "pub fn f(x: Option<u64>) -> u64 { x.unwrap() }",
                ERR_W2_PANIC_CALL_FORBIDDEN,
            ),
            (
                "pub fn f() { unsafe { let _x: u64 = 1; } }",
                ERR_W2_UNSAFE_FORBIDDEN,
            ),
        ];

        for &(src, expected_code) in canonical_cases {
            assert_rejected_with(src, Rust0Config::strict_core_m0(), expected_code);
        }

        let valid = r#"
            pub struct Balance { pub units: u64 }
            pub fn add_bounded(b: Balance, delta: u64) -> Balance {
                let mut acc = b.units;
                for _i in 0..4 {
                    acc = acc.saturating_add(delta);
                }
                Balance { units: acc }
            }
        "#;
        match verify_rust0_source(valid, Rust0Config::strict_core_m0()) {
            Ok(report) => {
                assert_eq!(report.function_count, 1);
                assert!(report.max_call_chain_stack_bytes <= CORE_M0_MAX_STACK_BYTES);
            }
            Err(errs) => panic!("valid Rust-0 must pass Wall 2, got: {errs:?}"),
        }
    }

    #[test]
    fn accepts_inline_core_m0_verified_index_and_bounded_break_continue_c15_c17() {
        let src = r#"
            mod core_m0 {
                #[inline]
                pub fn verified_index(buf: &[i128], idx: i128) -> i128 {
                    match usize::try_from(idx) {
                        Ok(i) => buf.get(i).copied().unwrap_or_default(),
                        Err(_) => 0_i128,
                    }
                }
            }

            pub fn scan_bounded(buf: &[i128]) -> i128 {
                let mut acc: i128 = 0;
                for i in 0..8 {
                    if i == 2 {
                        continue;
                    }
                    if i == 6 {
                        break;
                    }
                    acc = acc.saturating_add(core_m0::verified_index(buf, i));
                }
                acc
            }
        "#;
        match verify_rust0_source(src, Rust0Config::strict_core_m0()) {
            Ok(report) => {
                assert_eq!(report.verified_index_calls, 1);
            }
            Err(errs) => {
                assert!(
                    errs.is_empty(),
                    "inline core_m0::verified_index + bounded break/continue must pass Wall 2, got: {errs:?}"
                );
            }
        }
    }

    #[test]
    fn computes_bounded_layout_for_result_gift_failure_and_gift_fault_with_zero_panic() {
        let valid_failure_channel = r#"
            pub enum GiftFault {
                AddOverflow,
                SubOverflow,
                MulOverflow,
                DivByZero,
            }
            pub enum GiftFailure<E> {
                Domain(E),
                Numeric(GiftFault),
            }
            pub struct DomainErr { pub code: u32 }

            pub fn checked_step(a: i128, b: i128) -> Result<i128, GiftFailure<DomainErr>> {
                match a.checked_add(b) {
                    Some(sum) => Ok(sum),
                    None => Err(GiftFailure::Numeric(GiftFault::AddOverflow)),
                }
            }

            pub fn caller(x: i128, y: i128) -> Result<i128, GiftFailure<DomainErr>> {
                let first = checked_step(x, y)?;
                checked_step(first, 1)
            }
        "#;
        let report = verify_rust0_source(valid_failure_channel, Rust0Config::strict_core_m0())
            .expect("Result<T, GiftFailure<E>> with `?` propagation must pass Wall 2");
        assert_eq!(report.function_count, 2);
        assert!(report.max_call_chain_stack_bytes <= CORE_M0_MAX_STACK_BYTES);
        let checked_frame = report.local_frame_bytes["checked_step"];
        let caller_frame = report.local_frame_bytes["caller"];
        assert_eq!(
            report.max_call_chain_stack_bytes,
            checked_frame + caller_frame,
            "`?` call edge must be tracked in call graph"
        );

        // Zero-panic rule remains strictly enforced on Result<T, GiftFailure<E>>.
        let panicking_unwrap = r#"
            pub fn bad(r: Result<i128, GiftFailure<u64>>) -> i128 {
                r.unwrap()
            }
        "#;
        assert_rejected_with(
            panicking_unwrap,
            Rust0Config::strict_core_m0(),
            ERR_W2_PANIC_CALL,
        );

        // Oversized domain error payload E inside GiftFailure<E> must be rejected.
        let oversized_err = r#"
            pub fn huge_err() -> Result<u64, GiftFailure<[u8; 20000]>> {
                Ok(0)
            }
        "#;
        assert_rejected_with(
            oversized_err,
            Rust0Config::strict_core_m0(),
            ERR_W2_STACK_OVERFLOW,
        );

        // Unknown external error type E inside GiftFailure<E> must fail closed.
        let unknown_err = r#"
            pub fn unknown_err() -> Result<u64, GiftFailure<OpaqueExternalErr>> {
                Ok(0)
            }
        "#;
        assert_rejected_with(
            unknown_err,
            Rust0Config::strict_core_m0(),
            ERR_W2_UNKNOWN_TYPE_SIZE,
        );

        // Built-in prelude GiftFault without local declaration also has bounded layout.
        let prelude_fault = r#"
            pub fn only_fault(f: GiftFault) -> Result<u64, GiftFailure<()>> {
                Err(GiftFailure::Numeric(f))
            }
        "#;
        assert!(verify_rust0_source(prelude_fault, Rust0Config::strict_core_m0()).is_ok());
    }
}
