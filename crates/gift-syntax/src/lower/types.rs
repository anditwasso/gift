#![forbid(unsafe_code)]
// SPDX-License-Identifier: MPL-2.0
#![allow(clippy::needless_lifetimes, clippy::collapsible_match)]
//! Type declaration, record layout (`synthesize_struct_repr`), wire-tag synthesis,
//! and enum variant registration (`UpqModule::register_enum_variants`) for CST lowering.

use gift_ir::repr_synth::{StructFieldSpec, synthesize_struct_repr};

use super::*;

#[allow(dead_code)]
pub(super) fn synthesize_record_wire_tags(
    record_body: &CstNode,
) -> Result<(usize, BTreeMap<String, u32>), gift_ir::repr_synth::ReprSynthError> {
    let mut field_specs = Vec::new();
    let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();
    for (idx, child) in record_body.child_nodes().enumerate() {
        match child.kind() {
            SyntaxKind::FieldDecl => {
                let name = first_lower_ident_token(child)
                    .map_or_else(|| format!("_f{idx}"), |t| t.text().to_string());
                field_specs.push(gift_ir::repr_synth::WireFieldSpec::new(
                    name,
                    extract_wire_tag(child),
                ));
            }
            SyntaxKind::FieldTombstone => {
                if let Some(tag) = extract_wire_tag(child) {
                    tombstones.insert(format!("__tombstone_{idx}"), tag);
                }
            }
            _ => {}
        }
    }
    let tags = gift_ir::repr_synth::synthesize_wire_tags(
        &field_specs,
        (!tombstones.is_empty()).then_some(&tombstones),
    )?;
    Ok((field_specs.len(), tags))
}

fn extract_wire_tag(node: &CstNode) -> Option<u32> {
    let lit = first_direct_token(
        child_of_kind(node, SyntaxKind::WireTag)?,
        SyntaxKind::IntLit,
    )?;
    u32::try_from(parse_int_literal(lit.text())?).ok()
}

pub(super) fn has_linear_type_marker(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("linear")
        || lower.contains("affine")
        || lower.contains("secret")
        || lower.contains("lease")
        || lower.contains("resource")
}

fn type_decl_capability_flags(node: &CstNode, name: &str) -> (bool, bool) {
    let mut is_secret = name == "Secret" || name.eq_ignore_ascii_case("secret");
    let mut is_linear = is_secret || has_linear_type_marker(name);
    let mut after_by = false;
    for elem in node.children() {
        match elem {
            crate::cst::CstElement::Token(tok) if tok.kind() == SyntaxKind::KwBy => {
                after_by = true;
            }
            crate::cst::CstElement::Token(tok)
                if after_by && tok.kind() == SyntaxKind::UpperIdent =>
            {
                let cap = tok.text();
                if cap == "Secret" {
                    is_secret = true;
                    is_linear = true;
                } else if matches!(cap, "Linear" | "Affine" | "Lease" | "Resource") {
                    is_linear = true;
                }
            }
            crate::cst::CstElement::Node(child) if after_by => {
                for tok in direct_tokens(child) {
                    if tok.kind() == SyntaxKind::UpperIdent {
                        let cap = tok.text();
                        if cap == "Secret" {
                            is_secret = true;
                            is_linear = true;
                        } else if matches!(cap, "Linear" | "Affine" | "Lease" | "Resource") {
                            is_linear = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }
    (is_linear, is_secret)
}

// ---------------------------------------------------------------------------
// Module-Level Lowerer
// ---------------------------------------------------------------------------

impl<'a> ModuleLowerer<'a> {
    pub(super) fn intern_named_type(
        &mut self,
        name: &str,
        is_copy: bool,
        is_linear: bool,
        is_secret: bool,
        field_count: u32,
        size_bytes: u32,
        align_bytes: u32,
    ) -> TypeId {
        if let Some(&existing) = self.type_by_name.get(name) {
            return existing;
        }
        let effective_linear = is_linear || is_secret;
        let effective_copy = is_copy && !effective_linear;
        let effective_size = if effective_linear && size_bytes == 0 {
            8
        } else {
            size_bytes
        };
        let id = TypeId(self.next_type_id);
        self.next_type_id = self.next_type_id.saturating_add(1);
        self.module.types.push(IrTypeInfo {
            id,
            name: name.to_string(),
            is_copy: effective_copy,
            is_linear: effective_linear,
            is_secret,
            field_count,
            size_bytes: effective_size,
            align_bytes,
        });
        self.type_by_name.insert(name.to_string(), id);
        id
    }

    pub(super) fn resolve_type_name(&mut self, name: &str) -> TypeId {
        if name.is_empty() {
            return TY_UNIT;
        }
        if let Some(&id) = self.type_by_name.get(name) {
            return id;
        }
        if let Some(&(canon, lower, size, align)) = SCALAR_EXT_SPECS
            .iter()
            .find(|&&(c, l, _, _)| name == c || name == l)
        {
            let id = self.intern_named_type(canon, true, false, false, 0, size, align);
            self.type_by_name.insert(lower.to_string(), id);
            return id;
        }
        let is_secret = name == "Secret";
        let is_linear = is_secret || has_linear_type_marker(name);
        self.intern_named_type(name, false, is_linear, is_secret, 0, 8, 8)
    }

    pub(super) fn resolve_type_node(&mut self, node: &CstNode) -> TypeId {
        let name = extract_type_name(node, self.src);
        self.resolve_type_name(&name)
    }

    pub(super) fn is_float_type(&self, ty: TypeId) -> bool {
        ty == TY_F64
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && t.name == "F32")
    }

    pub(super) fn is_unsigned_int_type(&self, ty: TypeId) -> bool {
        ty == TY_U64
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && matches!(t.name.as_str(), "U8" | "U16" | "U32" | "U128"))
    }

    pub(super) fn is_copy_scalar_type(&self, ty: TypeId) -> bool {
        matches!(ty, TY_I64 | TY_U64 | TY_F64 | TY_BOOL | TY_UNIT)
            || self
                .module
                .types
                .iter()
                .any(|t| t.id == ty && t.is_copy && t.field_count == 0)
    }

    pub(super) fn resolve_type_opt(&mut self, node: &CstNode, default: TypeId) -> TypeId {
        first_type_child(node).map_or(default, |t| self.resolve_type_node(t))
    }

    pub(super) fn is_linear_type(&self, ty: TypeId) -> bool {
        if self.module.port_type_ids.contains(&ty.raw()) {
            return true;
        }
        self.module
            .types
            .iter()
            .any(|t| t.id == ty && (t.is_linear || t.is_secret || has_linear_keyword(&t.name)))
    }

    pub(super) fn infer_binding_mult(
        &self,
        name: &str,
        ty: TypeId,
        is_mutable_slot: bool,
    ) -> MultGrade {
        let is_copy_scalar = self.is_copy_scalar_type(ty);
        if self.is_linear_type(ty) || (!is_copy_scalar && has_linear_keyword(name)) {
            MultGrade::Linear
        } else if is_mutable_slot && !is_copy_scalar {
            MultGrade::Affine
        } else {
            MultGrade::Unrestricted
        }
    }

    pub(super) fn register_type_decl(&mut self, node: &CstNode) {
        let Some(name) = first_direct_token(node, SyntaxKind::UpperIdent).map(CstToken::text)
        else {
            return;
        };
        let (is_linear, is_secret) = type_decl_capability_flags(node, name);
        if let Some(record_body) = child_of_kind(node, SyntaxKind::RecordBody) {
            let mut fields: Vec<(String, TypeId)> = Vec::new();
            let mut field_specs: Vec<StructFieldSpec> = Vec::new();
            let mut tombstones: BTreeMap<String, u32> = BTreeMap::new();
            for (idx, child) in record_body.child_nodes().enumerate() {
                match child.kind() {
                    SyntaxKind::FieldDecl => {
                        let fname = first_lower_ident_token(child)
                            .map_or_else(|| format!("field_{idx}"), |t| t.text().to_string());
                        let fty = self.resolve_type_opt(child, TY_I64);
                        let (fsz, fal, ftype_name) =
                            self.module.types.iter().find(|t| t.id == fty).map_or(
                                (8usize, 8usize, String::from("i64")),
                                |info| {
                                    let al = usize::try_from(info.align_bytes).unwrap_or(8);
                                    let valid_al = if al > 0 && al.is_power_of_two() {
                                        al
                                    } else {
                                        8
                                    };
                                    (
                                        usize::try_from(info.size_bytes).unwrap_or(8),
                                        valid_al,
                                        info.name.clone(),
                                    )
                                },
                            );
                        field_specs.push(StructFieldSpec::fixed(
                            fname.clone(),
                            fsz,
                            fal,
                            ftype_name,
                            extract_wire_tag(child),
                        ));
                        fields.push((fname, fty));
                    }
                    SyntaxKind::FieldTombstone => {
                        if let Some(tag) = extract_wire_tag(child) {
                            tombstones.insert(format!("__tombstone_{idx}"), tag);
                        }
                    }
                    _ => {}
                }
            }
            let fc = u32::try_from(fields.len()).unwrap_or(u32::MAX);
            let (size_bytes, align_bytes) = if field_specs.is_empty() {
                (0, 1)
            } else {
                match synthesize_struct_repr(
                    &field_specs,
                    (!tombstones.is_empty()).then_some(&tombstones),
                ) {
                    Ok(repr) => (
                        u32::try_from(repr.total_size).unwrap_or(u32::MAX),
                        u32::try_from(repr.total_align).unwrap_or(8),
                    ),
                    Err(err) => {
                        self.push_diag(
                            to_debug_span(record_body.text_range()),
                            format!("record `{name}` wire-tag synthesis failed: {err}"),
                        );
                        (fc.saturating_mul(8), 8)
                    }
                }
            };
            let ty_id = self.intern_named_type(
                name,
                !is_linear,
                is_linear,
                is_secret,
                fc,
                size_bytes,
                align_bytes,
            );
            if !fields.is_empty() {
                self.module.type_fields.insert(ty_id.raw(), fields);
            }
        } else if let Some(sum_body) = child_of_kind(node, SyntaxKind::SumBody) {
            let variants: Vec<&CstNode> =
                children_of_kind(sum_body, SyntaxKind::VariantDecl).collect();
            let vc = u32::try_from(variants.len()).unwrap_or(u32::MAX);
            let has_payload = variants.iter().any(|v| {
                v.child_nodes()
                    .any(|c| c.kind().is_type() || c.kind() == SyntaxKind::RecordBody)
            });
            let (sz, al) = if has_payload { (16, 8) } else { (4, 4) };
            let sum_ty = self.intern_named_type(
                name,
                !has_payload && !is_linear,
                is_linear,
                is_secret,
                vc,
                sz,
                al,
            );
            let mut variant_names = Vec::with_capacity(variants.len());
            for (idx, vdecl) in variants.iter().enumerate() {
                if let Some(vtok) = first_direct_token(vdecl, SyntaxKind::UpperIdent) {
                    let tag = u32::try_from(idx).unwrap_or(u32::MAX);
                    let vname = vtok.text().to_string();
                    variant_names.push(vname.clone());
                    self.qualified_variant_tags
                        .insert((sum_ty, vname.clone()), tag);
                    self.variant_tags.insert(vname, (tag, sum_ty));
                }
            }
            if !variant_names.is_empty() {
                self.module.register_enum_variants(sum_ty, variant_names);
            }
        } else if let Some(alias_ty) = first_type_child(node) {
            let target_id = self.resolve_type_node(alias_ty);
            self.type_by_name.insert(name.to_string(), target_id);
        } else {
            self.intern_named_type(name, false, is_linear, is_secret, 0, 8, 8);
        }
    }
}
