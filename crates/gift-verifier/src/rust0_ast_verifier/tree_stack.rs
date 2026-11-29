// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)

//! Crate-wide model stack analysis. Module identities and imports are resolved
//! independently from the producer. Bounds describe the AST frame model.

use super::*;

struct Module {
    items: Vec<Item>,
    imports: BTreeMap<String, String>,
}

pub(super) fn rule_visitor(
    cfg: Rust0Config,
    allow_host_output_macros: bool,
) -> Result<Rust0Visitor, Vec<AstViolation>> {
    let limit = cfg.effective_max_stack_bytes().map_err(|message| {
        vec![AstViolation {
            code: ERR_LIMIT_STACK_LAW,
            context: "<policy>".to_owned(),
            detail: message.to_owned(),
        }]
    })?;
    Ok(Rust0Visitor {
        forbid_heap_alloc: cfg.forbid_heap_alloc,
        target_abi: cfg.target_abi,
        resolved_external_modules: true,
        allow_host_output_macros,
        max_stack_limit: limit,
        violations: Vec::new(),
        current_fn: "<module>".to_owned(),
        current_self_ty: None,
        type_defs: BTreeMap::new(),
        fn_local_frames: BTreeMap::new(),
        call_graph: BTreeMap::new(),
        verified_index_calls: 0,
        bounded_for_depth: 0,
    })
}

pub(super) fn audit_crate(
    root: &str,
    sources: &BTreeMap<String, syn::File>,
    cfg: Rust0Config,
) -> Result<AstAuditReport, Vec<AstViolation>> {
    let mut modules = BTreeMap::new();
    let file = sources
        .get(root)
        .ok_or_else(|| vec![module_tree_violation(root, "missing parsed crate root")])?;
    collect_modules(
        &file.items,
        "crate",
        &parent_virtual_path(root),
        sources,
        &mut modules,
    )?;
    let mut definitions = BTreeMap::new();
    for (scope, module) in &modules {
        let mut local = BTreeMap::new();
        let mut ambiguous = BTreeSet::new();
        for item in &module.items {
            if !matches!(item, Item::Mod(_)) {
                collect_unique_type_defs(std::slice::from_ref(item), &mut local, &mut ambiguous);
            }
        }
        if !ambiguous.is_empty() {
            return Err(vec![module_tree_violation(
                scope,
                "duplicate type declarations",
            )]);
        }
        for (name, definition) in local {
            definitions.insert(format!("{scope}::{name}"), (scope.clone(), definition));
        }
    }
    let mut types = BTreeMap::new();
    for (name, (scope, definition)) in &definitions {
        let mut definition = definition.clone();
        qualify_definition(&mut definition, scope, &modules, &definitions)?;
        types.insert(name.clone(), definition);
    }
    let mut visitor = rule_visitor(cfg, false)?;
    let limit = visitor.max_stack_limit;
    let mut owner_scopes = BTreeMap::new();
    let mut method_targets: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (scope, module) in &modules {
        visitor.type_defs = types.clone();
        for name in definitions.keys() {
            if let Some(local) = name.strip_prefix(&format!("{scope}::"))
                && !local.contains("::")
                && let Some(definition) = types.get(name)
            {
                visitor
                    .type_defs
                    .insert(local.to_owned(), definition.clone());
            }
        }
        for alias in module.imports.keys() {
            if let Some(target) = resolve(
                scope,
                alias,
                &modules,
                &definitions.keys().cloned().collect(),
            ) && let Some(definition) = types.get(&target)
            {
                visitor.type_defs.insert(alias.clone(), definition.clone());
            }
        }
        // Fully qualified paths retain their lexical crate/self/super spelling
        // in signatures and local annotations. Bind each to the canonical key.
        bind_type_paths(
            &module.items,
            scope,
            &modules,
            &types,
            &mut visitor.type_defs,
        );
        for item in &module.items {
            match item {
                Item::Fn(function) => {
                    let name = format!("{scope}::{}", function.sig.ident);
                    if owner_scopes.contains_key(&name) {
                        return Err(vec![module_tree_violation(
                            &name,
                            "duplicate function identity",
                        )]);
                    }
                    visitor.current_self_ty = None;
                    visitor.audit_function_stack(
                        &name,
                        &function.sig,
                        &function.block.stmts,
                        limit,
                    );
                    owner_scopes.insert(name, scope.clone());
                }
                Item::Impl(implementation) => {
                    let Type::Path(owner) = implementation.self_ty.as_ref() else {
                        return Err(vec![module_tree_violation(
                            scope,
                            "unsupported impl owner type",
                        )]);
                    };
                    let owner_key = resolve(
                        scope,
                        &path_key(&owner.path),
                        &modules,
                        &definitions.keys().cloned().collect(),
                    )
                    .ok_or_else(|| {
                        vec![module_tree_violation(scope, "unresolved impl owner type")]
                    })?;
                    visitor.current_self_ty = Some((*implementation.self_ty).clone());
                    for entry in &implementation.items {
                        if let syn::ImplItem::Fn(method) = entry {
                            let name = format!("{owner_key}::{}", method.sig.ident);
                            if owner_scopes.contains_key(&name) {
                                return Err(vec![module_tree_violation(
                                    &name,
                                    "ambiguous impl method identity",
                                )]);
                            }
                            visitor.audit_function_stack(
                                &name,
                                &method.sig,
                                &method.block.stmts,
                                limit,
                            );
                            owner_scopes.insert(name.clone(), scope.clone());
                            method_targets
                                .entry(method.sig.ident.to_string())
                                .or_default()
                                .insert(name);
                        }
                    }
                    visitor.current_self_ty = None;
                }
                Item::Const(_) | Item::Static(_) => {
                    visitor.audit_items_pass3(std::slice::from_ref(item), limit)
                }
                _ => {}
            }
        }
    }
    let function_names = visitor
        .fn_local_frames
        .keys()
        .cloned()
        .collect::<BTreeSet<_>>();
    let mut graph = BTreeMap::new();
    for (caller, callees) in &visitor.call_graph {
        let scope = owner_scopes.get(caller).map_or("crate", String::as_str);
        let mut resolved = BTreeSet::new();
        for callee in callees {
            if let Some(method) = callee.strip_prefix("impl::") {
                // Receiver type inference is outside this AST model. Including
                // every local candidate is conservative, including self calls.
                if let Some(targets) = method_targets.get(method) {
                    resolved.extend(targets.iter().cloned());
                }
            } else if let Some(target) = resolve(scope, callee, &modules, &function_names) {
                resolved.insert(target);
            }
        }
        graph.insert(caller.clone(), resolved);
    }
    visitor.call_graph = graph;
    let max_chain = visitor.check_call_chain_bounds(limit);
    if !visitor.violations.is_empty() {
        return Err(visitor.violations);
    }
    Ok(AstAuditReport {
        function_count: visitor.fn_local_frames.len(),
        local_frame_bytes: visitor.fn_local_frames,
        max_call_chain_stack_bytes: max_chain,
        verified_index_calls: 0,
    })
}

fn collect_modules(
    items: &[Item],
    scope: &str,
    directory: &str,
    sources: &BTreeMap<String, syn::File>,
    modules: &mut BTreeMap<String, Module>,
) -> Result<(), Vec<AstViolation>> {
    let mut imports = BTreeMap::new();
    for item in items {
        if let Item::Use(import) = item {
            collect_imports(&import.tree, "", &mut imports)?;
        }
        if let Item::Mod(module) = item {
            let (flat, nested, child_dir) = module_file_candidates(directory, &module.ident);
            let child_items = match &module.content {
                Some((_, items)) => items,
                None => {
                    &sources
                        .get(&flat)
                        .or_else(|| sources.get(&nested))
                        .ok_or_else(|| {
                            vec![module_tree_violation(scope, "unresolved external module")]
                        })?
                        .items
                }
            };
            collect_modules(
                child_items,
                &format!("{scope}::{}", module.ident),
                &child_dir,
                sources,
                modules,
            )?;
        }
    }
    if modules
        .insert(
            scope.to_owned(),
            Module {
                items: items.to_vec(),
                imports,
            },
        )
        .is_some()
    {
        return Err(vec![module_tree_violation(
            scope,
            "duplicate module identity",
        )]);
    }
    Ok(())
}

fn collect_imports(
    tree: &syn::UseTree,
    prefix: &str,
    imports: &mut BTreeMap<String, String>,
) -> Result<(), Vec<AstViolation>> {
    let (alias, target) = match tree {
        syn::UseTree::Path(path) => {
            let prefix = if prefix.is_empty() {
                path.ident.to_string()
            } else {
                format!("{prefix}::{}", path.ident)
            };
            return collect_imports(&path.tree, &prefix, imports);
        }
        syn::UseTree::Group(group) => {
            for entry in &group.items {
                collect_imports(entry, prefix, imports)?;
            }
            return Ok(());
        }
        syn::UseTree::Name(name) if name.ident == "self" => (
            prefix.rsplit("::").next().unwrap_or(prefix).to_owned(),
            prefix.to_owned(),
        ),
        syn::UseTree::Name(name) => (
            name.ident.to_string(),
            if prefix.is_empty() {
                name.ident.to_string()
            } else {
                format!("{prefix}::{}", name.ident)
            },
        ),
        syn::UseTree::Rename(rename) => (
            rename.rename.to_string(),
            if prefix.is_empty() {
                rename.ident.to_string()
            } else {
                format!("{prefix}::{}", rename.ident)
            },
        ),
        syn::UseTree::Glob(_) => {
            return Err(vec![module_tree_violation(
                prefix,
                "wildcard imports have no closed binding set",
            )]);
        }
    };
    if imports.insert(alias.clone(), target).is_some() {
        return Err(vec![module_tree_violation(
            &alias,
            "ambiguous imported binding",
        )]);
    }
    Ok(())
}

fn resolve(
    scope: &str,
    path: &str,
    modules: &BTreeMap<String, Module>,
    definitions: &BTreeSet<String>,
) -> Option<String> {
    resolve_inner(scope, path, modules, definitions, &mut BTreeSet::new())
}

fn resolve_inner(
    scope: &str,
    path: &str,
    modules: &BTreeMap<String, Module>,
    definitions: &BTreeSet<String>,
    active: &mut BTreeSet<String>,
) -> Option<String> {
    let key = format!("{scope}|{path}");
    if !active.insert(key.clone()) {
        return None;
    }
    let (first, rest) = path.split_once("::").unwrap_or((path, ""));
    let candidate = match first {
        "crate" => path.to_owned(),
        "self" => {
            if rest.is_empty() {
                scope.to_owned()
            } else {
                format!("{scope}::{rest}")
            }
        }
        "super" => {
            let parent = scope.rsplit_once("::")?.0;
            let result = resolve_inner(parent, rest, modules, definitions, active);
            active.remove(&key);
            return result;
        }
        _ => {
            if let Some(import) = modules
                .get(scope)
                .and_then(|module| module.imports.get(first))
            {
                let import_path = if rest.is_empty() {
                    import.clone()
                } else {
                    format!("{import}::{rest}")
                };
                let result = resolve_inner(scope, &import_path, modules, definitions, active);
                active.remove(&key);
                return result;
            }
            format!("{scope}::{path}")
        }
    };
    let result = if definitions.contains(&candidate) {
        Some(candidate)
    } else {
        // A path can enter a module whose final segment is a re-export.
        candidate.rsplit_once("::").and_then(|(owner, tail)| {
            modules.get(owner)?.imports.get(tail)?;
            resolve_inner(owner, tail, modules, definitions, active)
        })
    };
    active.remove(&key);
    result
}

fn qualify_definition(
    definition: &mut TypeDef,
    scope: &str,
    modules: &BTreeMap<String, Module>,
    definitions: &BTreeMap<String, (String, TypeDef)>,
) -> Result<(), Vec<AstViolation>> {
    let names = definitions.keys().cloned().collect();
    match definition {
        TypeDef::Struct(fields) => {
            for field in fields {
                qualify_type(field, scope, modules, &names)?;
            }
        }
        TypeDef::Enum(variants) => {
            for fields in variants {
                for field in fields {
                    qualify_type(field, scope, modules, &names)?;
                }
            }
        }
        TypeDef::Alias(ty) => qualify_type(ty, scope, modules, &names)?,
    }
    Ok(())
}

fn qualify_type(
    ty: &mut Type,
    scope: &str,
    modules: &BTreeMap<String, Module>,
    names: &BTreeSet<String>,
) -> Result<(), Vec<AstViolation>> {
    match ty {
        Type::Path(path) => {
            if let Some(last) = path.path.segments.last_mut()
                && let syn::PathArguments::AngleBracketed(arguments) = &mut last.arguments
            {
                for argument in &mut arguments.args {
                    if let syn::GenericArgument::Type(inner) = argument {
                        qualify_type(inner, scope, modules, names)?;
                    }
                }
            }
            if let Some(name) = resolve(scope, &path_key(&path.path), modules, names) {
                let arguments = path
                    .path
                    .segments
                    .last()
                    .map(|segment| segment.arguments.clone());
                let mut replacement = syn::parse_str::<Path>(&name)
                    .map_err(|error| vec![module_tree_violation(scope, error.to_string())])?;
                if let Some(segment) = replacement.segments.last_mut()
                    && let Some(arguments) = arguments
                {
                    segment.arguments = arguments;
                }
                path.path = replacement;
            }
        }
        Type::Array(array) => qualify_type(&mut array.elem, scope, modules, names)?,
        Type::Tuple(tuple) => {
            for inner in &mut tuple.elems {
                qualify_type(inner, scope, modules, names)?;
            }
        }
        Type::Reference(reference) => qualify_type(&mut reference.elem, scope, modules, names)?,
        Type::Paren(paren) => qualify_type(&mut paren.elem, scope, modules, names)?,
        Type::Group(group) => qualify_type(&mut group.elem, scope, modules, names)?,
        _ => {}
    }
    Ok(())
}

fn bind_type_paths(
    items: &[Item],
    scope: &str,
    modules: &BTreeMap<String, Module>,
    types: &BTreeMap<String, TypeDef>,
    bindings: &mut BTreeMap<String, TypeDef>,
) {
    struct Paths<'a> {
        scope: &'a str,
        modules: &'a BTreeMap<String, Module>,
        names: BTreeSet<String>,
        types: &'a BTreeMap<String, TypeDef>,
        bindings: &'a mut BTreeMap<String, TypeDef>,
    }
    impl<'ast> Visit<'ast> for Paths<'_> {
        fn visit_item_mod(&mut self, _: &'ast syn::ItemMod) {}
        fn visit_path(&mut self, path: &'ast Path) {
            let spelling = path_key(path);
            if let Some(name) = resolve(self.scope, &spelling, self.modules, &self.names)
                && let Some(definition) = self.types.get(&name)
            {
                self.bindings.insert(spelling, definition.clone());
            }
            visit::visit_path(self, path);
        }
    }
    let mut paths = Paths {
        scope,
        modules,
        names: types.keys().cloned().collect(),
        types,
        bindings,
    };
    for item in items {
        paths.visit_item(item);
    }
}
