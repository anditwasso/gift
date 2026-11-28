//! @spec(SPEC-M3)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Rust 2024 Cargo manifest, module, design-state-machine, and function codegen.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::workspace_manifest::{DependencySpec, GiftManifest};

use super::util::{sanitize_rust_ident, strip_keyword, to_pascal_case};
use super::validation::{
    validate_diamond_dependencies, validate_package_name, validate_safe_rel_path,
};
use super::{
    DiscoveredModule, GiftDesign, GiftFunction, GiftTransition, PackageDepPin,
};

pub(super) fn collect_external_dependencies(
    root_manifest: &GiftManifest,
    member_manifests: &BTreeMap<String, GiftManifest>,
    internal_packages: &BTreeSet<String>,
) -> Result<BTreeMap<String, DependencySpec>, String> {
    let mut diamond_pins: Vec<PackageDepPin> = Vec::new();
    let root_requester = root_manifest
        .package
        .as_ref()
        .map(|p| p.name.clone())
        .unwrap_or_else(|| "<root>".to_string());
    for (dep_name, spec) in &root_manifest.dependencies {
        if !internal_packages.contains(dep_name) {
            diamond_pins.push(PackageDepPin {
                requester: root_requester.clone(),
                dep_name: dep_name.clone(),
                version: spec.version.clone(),
                checksum: None,
                path: spec.path.clone(),
            });
        }
    }
    for (member_rel, manifest) in member_manifests {
        let requester = manifest
            .package
            .as_ref()
            .map(|p| p.name.clone())
            .unwrap_or_else(|| member_rel.clone());
        for (dep_name, spec) in &manifest.dependencies {
            if !internal_packages.contains(dep_name) {
                diamond_pins.push(PackageDepPin {
                    requester: requester.clone(),
                    dep_name: dep_name.clone(),
                    version: spec.version.clone(),
                    checksum: None,
                    path: spec.path.clone(),
                });
            }
        }
    }
    validate_diamond_dependencies(&diamond_pins)?;

    let mut merged: BTreeMap<String, DependencySpec> = BTreeMap::new();

    let mut ingest = |deps: &BTreeMap<String, DependencySpec>| -> Result<(), String> {
        for (dep_name, spec) in deps {
            validate_package_name(dep_name)?;
            if internal_packages.contains(dep_name) {
                continue;
            }
            let safe_path = match &spec.path {
                Some(raw_path) => Some(validate_safe_rel_path(raw_path)?),
                None => None,
            };
            if let Some(existing) = merged.get_mut(dep_name) {
                if existing.version.is_none() && spec.version.is_some() {
                    existing.version = spec.version.clone();
                }
                if existing.path.is_none() && safe_path.is_some() {
                    existing.path = safe_path;
                }
                existing.optional = existing.optional && spec.optional;
                let mut combined_features: BTreeSet<String> =
                    existing.features.iter().cloned().collect();
                for feat in &spec.features {
                    combined_features.insert(feat.clone());
                }
                existing.features = combined_features.into_iter().collect();
            } else {
                let sorted_features: Vec<String> = spec
                    .features
                    .iter()
                    .cloned()
                    .collect::<BTreeSet<String>>()
                    .into_iter()
                    .collect();
                merged.insert(
                    dep_name.clone(),
                    DependencySpec {
                        name: spec.name.clone(),
                        version: spec.version.clone(),
                        path: safe_path,
                        optional: spec.optional,
                        features: sorted_features,
                    },
                );
            }
        }
        Ok(())
    };

    ingest(&root_manifest.dependencies)?;
    for manifest in member_manifests.values() {
        ingest(&manifest.dependencies)?;
    }

    Ok(merged)
}

fn escape_toml_string(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn format_toml_key(raw: &str) -> String {
    if !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        raw.to_string()
    } else {
        format!("\"{}\"", escape_toml_string(raw))
    }
}

pub(super) fn render_cargo_toml(
    crate_name: &str,
    lib_name: &str,
    version: &str,
    dependencies: &BTreeMap<String, DependencySpec>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "[package]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(crate_name));
    let _ = writeln!(out, "version = \"{}\"", escape_toml_string(version));
    let _ = writeln!(out, "edition = \"2024\"");
    out.push('\n');
    let _ = writeln!(out, "[lib]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(lib_name));
    let _ = writeln!(out, "path = \"src/lib.rs\"");
    out.push('\n');
    let _ = writeln!(out, "[[bin]]");
    let _ = writeln!(out, "name = \"{}\"", escape_toml_string(crate_name));
    let _ = writeln!(out, "path = \"src/main.rs\"");
    out.push('\n');
    let _ = writeln!(out, "[dependencies]");

    for (dep_name, spec) in dependencies {
        let key = format_toml_key(dep_name);
        let sorted_features: Vec<&str> = spec
            .features
            .iter()
            .map(String::as_str)
            .collect::<BTreeSet<&str>>()
            .into_iter()
            .collect();

        if let Some(ver) = &spec.version
            && spec.path.is_none()
            && !spec.optional
            && sorted_features.is_empty()
        {
            let _ = writeln!(out, "{key} = \"{}\"", escape_toml_string(ver));
            continue;
        }

        let mut parts: Vec<String> = Vec::new();
        if let Some(ver) = &spec.version {
            parts.push(format!("version = \"{}\"", escape_toml_string(ver)));
        }
        if let Some(path) = &spec.path {
            parts.push(format!("path = \"{}\"", escape_toml_string(path)));
        }
        if !sorted_features.is_empty() {
            let feats: Vec<String> = sorted_features
                .iter()
                .map(|f| format!("\"{}\"", escape_toml_string(f)))
                .collect();
            parts.push(format!("features = [{}]", feats.join(", ")));
        }
        if spec.optional {
            parts.push("optional = true".to_string());
        }
        let _ = writeln!(out, "{key} = {{ {} }}", parts.join(", "));
    }

    out
}

pub(super) fn render_lib_rs(build_order: &[String]) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    out.push_str("//! Auto-generated Gift v1.0 multi-file workspace library.\n\n");

    for mod_name in build_order {
        let _ = writeln!(out, "pub mod {mod_name};");
    }

    out.push_str("\n/// Runs deterministic verification across all modules in build order.\n");
    out.push_str("pub fn verify_workspace() -> Vec<String> {\n");
    out.push_str("    let mut report = Vec::new();\n");
    for mod_name in build_order {
        let _ = writeln!(out, "    report.push({mod_name}::verify_module());");
    }
    out.push_str("    report\n");
    out.push_str("}\n");
    out
}

pub(super) fn render_main_rs(
    package_name: &str,
    lib_name: &str,
    entry_mod: &str,
    build_order: &[String],
    lock_digest: &str,
) -> String {
    let mut out = String::new();
    out.push_str("#![forbid(unsafe_code)]\n\n");
    let _ = writeln!(out, "fn main() {{");
    let _ = writeln!(
        out,
        "    let entry_status = {lib_name}::{entry_mod}::verify_module();"
    );
    let _ = writeln!(out, "    let results = {lib_name}::verify_workspace();");
    let _ = writeln!(out, "    println!(\"package={package_name}\");");
    let _ = writeln!(out, "    println!(\"entry={entry_mod}\");");
    let _ = writeln!(
        out,
        "    println!(\"build_order={}\");",
        build_order.join(",")
    );
    let _ = writeln!(out, "    println!(\"lock_digest={lock_digest}\");");
    let _ = writeln!(out, "    println!(\"entry_status={{entry_status}}\");");
    let _ = writeln!(out, "    for line in &results {{");
    let _ = writeln!(out, "        println!(\"module={{line}}\");");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    out
}

pub(super) fn emit_rust_module(module: &DiscoveredModule) -> Result<String, String> {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "// Lowered from Gift v1.0 module `{}` ({}).",
        module.mod_name, module.rel_path
    );
    let uses_btreemap = module.parsed.designs.iter().any(|d| {
        d.fields.iter().any(|f| f.ty.contains("BTreeMap"))
            || d.transitions
                .iter()
                .any(|t| t.params.iter().any(|p| p.ty.contains("BTreeMap")))
    }) || module.parsed.functions.iter().any(|f| {
        f.ret_type.contains("BTreeMap") || f.params.iter().any(|p| p.ty.contains("BTreeMap"))
    });
    if uses_btreemap {
        out.push_str("use std::collections::BTreeMap;\n\n");
    } else {
        out.push('\n');
    }

    let mut emitted_designs: Vec<String> = Vec::new();
    for design in &module.parsed.designs {
        let struct_name = to_pascal_case(&design.name);
        emit_design_struct(&mut out, design, &struct_name);
        emitted_designs.push(struct_name);
    }

    let mut emitted_fns: Vec<String> = Vec::new();
    for func in &module.parsed.functions {
        let fn_name = sanitize_rust_ident(&func.name);
        emit_rust_function(&mut out, func, &fn_name)?;
        emitted_fns.push(fn_name);
    }

    // Deterministic module-level verification entry point.
    out.push_str("/// Runs deterministic conservation and health verification for this module.\n");
    out.push_str("pub fn verify_module() -> String {\n");
    for struct_name in &emitted_designs {
        let var_name = format!("state_{}", sanitize_rust_ident(struct_name));
        let _ = writeln!(out, "    let mut {var_name} = {struct_name}::new();");
        let _ = writeln!(
            out,
            "    if let Err(err) = {var_name}.step({struct_name}Event::NoOp) {{"
        );
        let _ = writeln!(
            out,
            "        return format!(\"{}:err:{{err}}\");",
            module.mod_name
        );
        out.push_str("    }\n");
    }
    let _ = writeln!(
        out,
        "    String::from(\"{}:ok:designs={}:fns={}\")",
        module.mod_name,
        emitted_designs.len(),
        emitted_fns.len(),
    );
    out.push_str("}\n");
    Ok(out)
}

fn emit_design_struct(out: &mut String, design: &GiftDesign, struct_name: &str) {
    let mut fields: Vec<(String, String, String, bool)> = Vec::new();
    for f in &design.fields {
        let field_ident = sanitize_rust_ident(&f.name);
        let rust_ty = map_gift_type(&f.ty);
        let is_numeric = matches!(rust_ty.as_str(), "i64" | "u64" | "i32" | "u32");
        let default_expr = lower_default_expr(&rust_ty, f.default_val.as_deref());
        fields.push((field_ident, rust_ty, default_expr, is_numeric));
    }

    if fields.is_empty() {
        fields.push((
            "balance".to_string(),
            "i64".to_string(),
            "0_i64".to_string(),
            true,
        ));
    }

    let field_names: BTreeSet<String> = fields.iter().map(|(n, _, _, _)| n.clone()).collect();

    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub struct {struct_name} {{");
    for (ident, rust_ty, _, _) in &fields {
        let _ = writeln!(out, "    pub {ident}: {rust_ty},");
    }
    out.push_str("    pub initial_total: i64,\n");
    out.push_str("    pub step_count: u64,\n");
    out.push_str("}\n\n");

    let event_enum = format!("{struct_name}Event");
    out.push_str("#[derive(Debug, Clone, PartialEq, Eq)]\n");
    let _ = writeln!(out, "pub enum {event_enum} {{");
    let mut used_variants: BTreeSet<String> = BTreeSet::new();
    let mut lowered_transitions: Vec<(String, &GiftTransition)> = Vec::new();
    for trans in &design.transitions {
        let mut variant = to_pascal_case(&trans.name);
        if variant == "NoOp" || !used_variants.insert(variant.clone()) {
            variant = format!("{variant}Action");
            used_variants.insert(variant.clone());
        }
        if trans.params.is_empty() {
            let _ = writeln!(out, "    {variant},");
        } else {
            let _ = writeln!(out, "    {variant} {{");
            for p in &trans.params {
                let p_ident = sanitize_rust_ident(&p.name);
                let p_ty = map_gift_type(&p.ty);
                let _ = writeln!(out, "        {p_ident}: {p_ty},");
            }
            out.push_str("    },\n");
        }
        lowered_transitions.push((variant, trans));
    }
    out.push_str("    NoOp,\n");
    out.push_str("}\n\n");

    let _ = writeln!(out, "impl Default for {struct_name} {{");
    out.push_str("    fn default() -> Self {\n");
    out.push_str("        Self::new()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");

    let _ = writeln!(out, "impl {struct_name} {{");
    out.push_str("    pub fn new() -> Self {\n");
    out.push_str("        let mut instance = Self {\n");
    for (ident, _, default_expr, _) in &fields {
        let _ = writeln!(out, "            {ident}: {default_expr},");
    }
    out.push_str("            initial_total: 0,\n");
    out.push_str("            step_count: 0,\n");
    out.push_str("        };\n");
    out.push_str("        instance.initial_total = instance.total_conserved();\n");
    out.push_str("        instance\n");
    out.push_str("    }\n\n");

    out.push_str("    pub fn total_conserved(&self) -> i64 {\n");
    out.push_str("        let mut total: i64 = 0;\n");
    for (ident, rust_ty, _, is_numeric) in &fields {
        if *is_numeric {
            if rust_ty == "i64" {
                let _ = writeln!(out, "        total = total.saturating_add(self.{ident});");
            } else {
                let _ = writeln!(
                    out,
                    "        total = total.saturating_add(self.{ident} as i64);"
                );
            }
        }
    }
    out.push_str("        total\n");
    out.push_str("    }\n\n");

    out.push_str("    pub fn check_conservation(&self) -> Result<(), String> {\n");
    out.push_str("        let current = self.total_conserved();\n");
    out.push_str("        if current != self.initial_total {\n");
    let _ = writeln!(
        out,
        "            return Err(format!(\"conservation invariant violated in {struct_name}: expected {{}}, got {{}}\", self.initial_total, current));"
    );
    out.push_str("        }\n");
    out.push_str("        Ok(())\n");
    out.push_str("    }\n\n");

    let _ = writeln!(
        out,
        "    pub fn step(&mut self, event: {event_enum}) -> Result<(), String> {{"
    );
    out.push_str("        match event {\n");
    for (variant, trans) in &lowered_transitions {
        if trans.params.is_empty() {
            let _ = writeln!(out, "            {event_enum}::{variant} => {{");
        } else {
            let bind_list = trans
                .params
                .iter()
                .map(|p| sanitize_rust_ident(&p.name))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(
                out,
                "            {event_enum}::{variant} {{ {bind_list} }} => {{"
            );
        }
        let param_names: BTreeSet<String> = trans
            .params
            .iter()
            .map(|p| sanitize_rust_ident(&p.name))
            .collect();
        lower_transition_body(out, &trans.body, &field_names, &param_names);
        out.push_str("            }\n");
    }
    let _ = writeln!(out, "            {event_enum}::NoOp => {{}}");
    out.push_str("        }\n");
    out.push_str("        self.step_count = self.step_count.saturating_add(1);\n");
    let _ = writeln!(
        out,
        "        assert_eq!(self.total_conserved(), self.initial_total, \"conservation assertion failed in {struct_name}::step\");"
    );
    out.push_str("        self.check_conservation()\n");
    out.push_str("    }\n");
    out.push_str("}\n\n");
}

fn lower_transition_body(
    out: &mut String,
    body: &str,
    field_names: &BTreeSet<String>,
    param_names: &BTreeSet<String>,
) {
    let mut emitted_any = false;
    for raw_line in body.lines() {
        let line = raw_line
            .split("//")
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(';');
        if line.is_empty() {
            continue;
        }
        if let Some(eq_idx) = line.find('=') {
            if line[..eq_idx].ends_with('!')
                || line[..eq_idx].ends_with('<')
                || line[..eq_idx].ends_with('>')
                || line[eq_idx + 1..].starts_with('=')
            {
                continue;
            }
            let lhs = sanitize_rust_ident(line[..eq_idx].trim());
            let rhs = line[eq_idx + 1..].trim();
            if field_names.contains(&lhs) {
                if let Some((a, op, b)) = parse_simple_binop(rhs) {
                    let a_expr = resolve_state_operand(a, field_names, param_names);
                    let b_expr = resolve_state_operand(b, field_names, param_names);
                    if let (Some(ae), Some(be)) = (a_expr, b_expr) {
                        match op {
                            '+' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_add({be}).ok_or_else(|| \"overflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            '-' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_sub({be}).ok_or_else(|| \"underflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            '*' => {
                                let _ = writeln!(
                                    out,
                                    "                self.{lhs} = {ae}.checked_mul({be}).ok_or_else(|| \"overflow in {lhs}\".to_string())?;"
                                );
                                emitted_any = true;
                            }
                            _ => {}
                        }
                    }
                } else if let Some(val_expr) = resolve_state_operand(rhs, field_names, param_names)
                {
                    let _ = writeln!(out, "                self.{lhs} = {val_expr};");
                    emitted_any = true;
                }
            }
        }
    }
    if !emitted_any {
        out.push_str("                let _ = self.step_count;\n");
    }
}

fn resolve_state_operand(
    token: &str,
    field_names: &BTreeSet<String>,
    param_names: &BTreeSet<String>,
) -> Option<String> {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.parse::<i64>().is_ok() {
        return Some(trimmed.to_string());
    }
    let clean = sanitize_rust_ident(trimmed.trim_start_matches("self."));
    if field_names.contains(&clean) {
        return Some(format!("self.{clean}"));
    }
    if param_names.contains(&clean) {
        return Some(clean);
    }
    None
}

fn parse_simple_binop(expr: &str) -> Option<(&str, char, &str)> {
    for op in ['+', '-', '*'] {
        if let Some(idx) = expr.find(op) {
            let lhs = expr[..idx].trim();
            let rhs = expr[idx + 1..].trim();
            if !lhs.is_empty() && !rhs.is_empty() {
                return Some((lhs, op, rhs));
            }
        }
    }
    None
}

fn emit_rust_function(out: &mut String, func: &GiftFunction, fn_name: &str) -> Result<(), String> {
    let rust_ret = map_gift_type(&func.ret_type);
    let params_rendered = func
        .params
        .iter()
        .map(|p| format!("{}: {}", sanitize_rust_ident(&p.name), map_gift_type(&p.ty)))
        .collect::<Vec<_>>()
        .join(", ");

    let mut known_vars: BTreeSet<String> = func
        .params
        .iter()
        .map(|p| sanitize_rust_ident(&p.name))
        .collect();

    if rust_ret == "()" {
        let _ = writeln!(out, "pub fn {fn_name}({params_rendered}) {{");
    } else {
        let _ = writeln!(out, "pub fn {fn_name}({params_rendered}) -> {rust_ret} {{");
    }

    let mut has_return = false;
    for raw_line in func.body.lines() {
        let line = raw_line
            .split("//")
            .next()
            .unwrap_or("")
            .trim()
            .trim_end_matches(';');
        if line.is_empty() {
            continue;
        }
        if let Some(after_let) = strip_keyword(line, "let").or_else(|| strip_keyword(line, "var")) {
            let is_mut = strip_keyword(line, "var").is_some();
            if let Some(eq_idx) = after_let.find('=') {
                let lhs_raw = after_let[..eq_idx].split(':').next().unwrap_or("").trim();
                let rhs_raw = after_let[eq_idx + 1..].trim();
                if !lhs_raw.is_empty() {
                    let var_ident = sanitize_rust_ident(lhs_raw);
                    if let Some(expr) = lower_safe_expr(rhs_raw, &known_vars) {
                        if is_mut {
                            let _ = writeln!(out, "    let mut {var_ident} = {expr};");
                        } else {
                            let _ = writeln!(out, "    let {var_ident} = {expr};");
                        }
                        known_vars.insert(var_ident);
                    }
                }
            }
            continue;
        }
        if let Some(after_ret) = strip_keyword(line, "return") {
            let expr_raw = after_ret.trim();
            if rust_ret == "()" {
                out.push_str("    return;\n");
                has_return = true;
            } else if let Some(expr) = lower_safe_expr(expr_raw, &known_vars) {
                let _ = writeln!(out, "    return {expr};");
                has_return = true;
            } else {
                return Err(format!(
                    "E-SEM-INVALID-RETURN: function `{}` has unsupported return expression `{expr_raw}`",
                    func.name
                ));
            }
            continue;
        }
    }

    if !has_return && rust_ret != "()" {
        return Err(format!(
            "E-SEM-MISSING-RETURN: function `{}` declares return type `{}` but has no `return` statement",
            func.name, func.ret_type
        ));
    }

    out.push_str("}\n\n");
    Ok(())
}

fn lower_safe_expr(raw: &str, known_vars: &BTreeSet<String>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "true" || trimmed == "false" || trimmed.parse::<i64>().is_ok() {
        return Some(trimmed.to_string());
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        return Some(format!("String::from({trimmed})"));
    }
    if let Some((a, op, b)) = parse_simple_binop(trimmed) {
        let la = lower_safe_atom(a, known_vars)?;
        let lb = lower_safe_atom(b, known_vars)?;
        return Some(format!("({la} {op} {lb})"));
    }
    lower_safe_atom(trimmed, known_vars)
}

fn lower_safe_atom(raw: &str, known_vars: &BTreeSet<String>) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.parse::<i64>().is_ok() || trimmed == "true" || trimmed == "false" {
        return Some(trimmed.to_string());
    }
    let clean = sanitize_rust_ident(trimmed);
    if known_vars.contains(&clean) {
        return Some(clean);
    }
    None
}

fn map_gift_type(raw: &str) -> String {
    let trimmed = raw.trim();
    match trimmed {
        "i64" | "Int" | "int" | "Decimal" => "i64".to_string(),
        "u64" | "Uint" | "uint" | "Duration" => "u64".to_string(),
        "i32" => "i32".to_string(),
        "u32" => "u32".to_string(),
        "bool" | "Bool" => "bool".to_string(),
        "String" | "str" | "Text" => "String".to_string(),
        "()" | "Unit" | "Void" | "" => "()".to_string(),
        other if other.starts_with("Option<") && other.ends_with('>') => {
            let inner = &other["Option<".len()..other.len() - 1];
            format!("Option<{}>", map_gift_type(inner))
        }
        other if other.starts_with("Vec<") && other.ends_with('>') => {
            let inner = &other["Vec<".len()..other.len() - 1];
            format!("Vec<{}>", map_gift_type(inner))
        }
        other if other.starts_with("BTreeMap<") && other.ends_with('>') => {
            let inner = &other["BTreeMap<".len()..other.len() - 1];
            if let Some(comma) = inner.find(',') {
                let k = map_gift_type(&inner[..comma]);
                let v = map_gift_type(&inner[comma + 1..]);
                format!("BTreeMap<{k}, {v}>")
            } else {
                "BTreeMap<String, i64>".to_string()
            }
        }
        _ => "i64".to_string(),
    }
}

fn lower_default_expr(rust_ty: &str, raw_default: Option<&str>) -> String {
    if let Some(val) = raw_default {
        let trimmed = val.trim().trim_end_matches('d');
        match rust_ty {
            "i64" | "i32" => {
                if trimmed.parse::<i64>().is_ok() {
                    return format!("{trimmed}_{rust_ty}");
                }
            }
            "u64" | "u32" => {
                if trimmed.parse::<u64>().is_ok() {
                    return format!("{trimmed}_{rust_ty}");
                }
            }
            "bool" => {
                if trimmed == "true" || trimmed == "false" {
                    return trimmed.to_string();
                }
            }
            "String"
                if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 =>
            {
                return format!("String::from({trimmed})");
            }
            _ => {}
        }
    }

    match rust_ty {
        "i64" => "0_i64".to_string(),
        "u64" => "0_u64".to_string(),
        "i32" => "0_i32".to_string(),
        "u32" => "0_u32".to_string(),
        "bool" => "false".to_string(),
        "String" => "String::new()".to_string(),
        "()" => "()".to_string(),
        other if other.starts_with("Option<") => "None".to_string(),
        other if other.starts_with("Vec<") => "Vec::new()".to_string(),
        other if other.starts_with("BTreeMap<") => "BTreeMap::new()".to_string(),
        _ => "0_i64".to_string(),
    }
}
