// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![allow(clippy::needless_lifetimes, clippy::collapsible_match)]
//! Type declaration, record layout (`synthesize_struct_repr`), wire-tag synthesis,
//! and enum variant registration (`UpqModule::register_enum_variants`) for CST lowering.

use gift_ir::repr_synth::{StructFieldSpec, synthesize_struct_repr};
use gift_ir::types::{IrCompoundLayout, IrEnumVariantLayout, IrFieldLayout};

use super::*;

#[derive(Debug, Clone)]
pub(super) enum MonoTypeArg {
    Ty(TypeId),
    ConstInt(u32),
}

pub(super) const fn align_up_u32(offset: u32, align: u32) -> u32 {
    let a = if align == 0 { 1 } else { align };
    let rem = offset % a;
    if rem == 0 {
        offset
    } else {
        offset.saturating_add(a - rem)
    }
}

pub(super) fn extract_type_param_names(node: &CstNode) -> Vec<String> {
    let Some(list) = child_of_kind(node, SyntaxKind::TypeParamList) else {
        return Vec::new();
    };
    children_of_kind(list, SyntaxKind::TypeParam)
        .filter_map(|tp| {
            first_direct_token(tp, SyntaxKind::UpperIdent).map(|t| t.text().to_string())
        })
        .collect()
}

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

    pub(super) fn type_display_name(&self, ty: TypeId) -> String {
        self.module
            .type_by_id(ty)
            .map_or_else(|| format!("T{}", ty.raw()), |info| info.name.clone())
    }

    pub(super) fn type_size_and_align(&self, ty: TypeId) -> (u32, u32) {
        self.module.type_by_id(ty).map_or((8, 8), |info| {
            let align = if info.align_bytes > 0 && info.align_bytes.is_power_of_two() {
                info.align_bytes
            } else {
                8
            };
            (info.size_bytes, align)
        })
    }

    pub(super) fn elem_stride_bytes(&self, elem: TypeId) -> u32 {
        let (sz, al) = self.type_size_and_align(elem);
        align_up_u32(sz, al).max(1)
    }

    pub(super) fn intern_tuple_type(&mut self, elems: &[TypeId]) -> TypeId {
        if elems.is_empty() {
            return TY_UNIT;
        }
        let tname = format!(
            "Tuple<{}>",
            elems
                .iter()
                .map(|&t| self.type_display_name(t))
                .collect::<Vec<_>>()
                .join(", ")
        );
        if let Some(&id) = self.type_by_name.get(&tname) {
            return id;
        }
        let mut offset = 0u32;
        let mut max_align = 1u32;
        let mut field_pairs = Vec::with_capacity(elems.len());
        let mut field_layouts = Vec::with_capacity(elems.len());
        for (i, &fty) in elems.iter().enumerate() {
            let fname = format!("_{i}");
            let (fsz, fal) = self.type_size_and_align(fty);
            offset = align_up_u32(offset, fal);
            field_pairs.push((fname.clone(), fty));
            field_layouts.push(IrFieldLayout {
                name: fname,
                ty: fty,
                byte_offset: offset,
                byte_size: fsz,
                align_bytes: fal,
            });
            offset = offset.saturating_add(fsz);
            max_align = max_align.max(fal);
        }
        let total_size = align_up_u32(offset, max_align);
        let ty_id = self.intern_named_type(
            &tname,
            true,
            false,
            false,
            u32::try_from(elems.len()).unwrap_or(u32::MAX),
            total_size,
            max_align,
        );
        self.module.type_fields.insert(ty_id.raw(), field_pairs);
        self.module.register_compound_layout(
            ty_id,
            &IrCompoundLayout::Struct {
                fields: field_layouts,
                size_bytes: total_size,
                align_bytes: max_align,
            },
        );
        ty_id
    }

    pub(super) fn resolve_type_node_with_subst(
        &mut self,
        node: &CstNode,
        subst: &BTreeMap<String, TypeId>,
    ) -> TypeId {
        let span = to_debug_span(node.text_range());
        match node.kind() {
            SyntaxKind::SliceType => {
                let elem = first_type_child(node).map_or(TY_I64, |inner| {
                    self.resolve_type_node_with_subst(inner, subst)
                });
                let sname = format!("Slice<{}>", self.type_display_name(elem));
                if let Some(&id) = self.type_by_name.get(&sname) {
                    return id;
                }
                let elem_size_bytes = self.elem_stride_bytes(elem);
                let id = self.intern_named_type(&sname, false, false, false, 2, 16, 8);
                self.module.register_compound_layout(
                    id,
                    &IrCompoundLayout::Slice {
                        elem,
                        elem_size_bytes,
                    },
                );
                id
            }
            SyntaxKind::OptionalType => {
                let inner = first_type_child(node)
                    .map_or(TY_I64, |c| self.resolve_type_node_with_subst(c, subst));
                self.instantiate_option_like(inner, span)
            }
            SyntaxKind::TupleType => {
                let elems: Vec<TypeId> = node
                    .child_nodes()
                    .filter(|c| c.kind().is_type())
                    .map(|c| self.resolve_type_node_with_subst(c, subst))
                    .collect();
                self.intern_tuple_type(&elems)
            }
            SyntaxKind::TypeExpr => {
                let base_name = child_of_kind(node, SyntaxKind::TypePath).map_or_else(
                    || extract_type_name(node, self.src),
                    |tp| extract_type_name(tp, self.src),
                );
                if let Some(arg_list) = child_of_kind(node, SyntaxKind::TypeArgList) {
                    let args = self.parse_mono_type_args(arg_list, subst);
                    return self.resolve_generic_type_app(&base_name, &args, span);
                }
                if let Some(&id) = subst.get(&base_name) {
                    return id;
                }
                self.resolve_type_name(&base_name)
            }
            _ => {
                let name = extract_type_name(node, self.src);
                if let Some(&id) = subst.get(&name) {
                    return id;
                }
                self.resolve_type_name(&name)
            }
        }
    }

    pub(super) fn parse_mono_type_args(
        &mut self,
        arg_list: &CstNode,
        subst: &BTreeMap<String, TypeId>,
    ) -> Vec<MonoTypeArg> {
        let mut args = Vec::new();
        for elem in arg_list.children() {
            match elem {
                crate::cst::CstElement::Node(child) if child.kind().is_type() => {
                    let ty = self.resolve_type_node_with_subst(child, subst);
                    args.push(MonoTypeArg::Ty(ty));
                }
                crate::cst::CstElement::Token(tok) if tok.kind() == SyntaxKind::IntLit => {
                    if let Some(v) =
                        parse_int_literal(tok.text()).and_then(|n| u32::try_from(n).ok())
                    {
                        args.push(MonoTypeArg::ConstInt(v));
                    }
                }
                _ => {}
            }
        }
        args
    }

    pub(super) fn resolve_generic_type_app(
        &mut self,
        base_name: &str,
        args: &[MonoTypeArg],
        span: DebugSpan,
    ) -> TypeId {
        if base_name == "Array" {
            let elem = match args.first() {
                Some(MonoTypeArg::Ty(t)) => *t,
                _ => TY_I64,
            };
            let len = match args.get(1) {
                Some(MonoTypeArg::ConstInt(n)) => Some(*n),
                _ => None,
            };
            let aname = match len {
                Some(n) => format!("Array<{}, {n}>", self.type_display_name(elem)),
                None => format!("Array<{}>", self.type_display_name(elem)),
            };
            if let Some(&id) = self.type_by_name.get(&aname) {
                return id;
            }
            let elem_size_bytes = self.elem_stride_bytes(elem);
            let id = self.intern_named_type(&aname, false, false, false, 2, 16, 8);
            self.module.register_compound_layout(
                id,
                &IrCompoundLayout::Array {
                    elem,
                    elem_size_bytes,
                    len,
                },
            );
            return id;
        }
        if matches!(base_name, "Slice" | "Vec") {
            let elem = match args.first() {
                Some(MonoTypeArg::Ty(t)) => *t,
                _ => TY_I64,
            };
            let sname = format!("{base_name}<{}>", self.type_display_name(elem));
            if let Some(&id) = self.type_by_name.get(&sname) {
                return id;
            }
            let elem_size_bytes = self.elem_stride_bytes(elem);
            let id = self.intern_named_type(&sname, false, false, false, 2, 16, 8);
            self.module.register_compound_layout(
                id,
                &IrCompoundLayout::Slice {
                    elem,
                    elem_size_bytes,
                },
            );
            return id;
        }
        if self.generic_type_decls.contains_key(base_name) {
            return self.instantiate_generic_type(base_name, args, span);
        }
        if base_name == "Option"
            && let Some(MonoTypeArg::Ty(inner)) = args.first()
        {
            return self.instantiate_option_like(*inner, span);
        }
        let mangled = self.mangle_generic_name(base_name, args);
        if let Some(&id) = self.type_by_name.get(&mangled) {
            return id;
        }
        let is_secret = base_name == "Secret";
        let is_linear = is_secret || has_linear_type_marker(base_name);
        self.intern_named_type(&mangled, !is_linear, is_linear, is_secret, 1, 8, 8)
    }

    pub(super) fn mangle_generic_name(&self, base: &str, args: &[MonoTypeArg]) -> String {
        if args.is_empty() {
            return base.to_string();
        }
        let arg_strs: Vec<String> = args
            .iter()
            .map(|a| match a {
                MonoTypeArg::Ty(t) => self.type_display_name(*t),
                MonoTypeArg::ConstInt(n) => n.to_string(),
            })
            .collect();
        format!("{base}<{}>", arg_strs.join(", "))
    }

    pub(super) fn instantiate_option_like(&mut self, inner: TypeId, span: DebugSpan) -> TypeId {
        if self.generic_type_decls.contains_key("Option") {
            return self.instantiate_generic_type("Option", &[MonoTypeArg::Ty(inner)], span);
        }
        let mangled = format!("Option<{}>", self.type_display_name(inner));
        if let Some(&id) = self.mono_type_cache.get(&mangled) {
            return id;
        }
        let (inner_sz, inner_al) = self.type_size_and_align(inner);
        let enum_align = 8u32.max(inner_al);
        let payload_off = align_up_u32(8, inner_al);
        let enum_size = align_up_u32(payload_off.saturating_add(inner_sz), enum_align).max(16);
        let ty_id = self.intern_named_type(&mangled, false, false, false, 2, enum_size, enum_align);
        self.mono_type_cache.insert(mangled, ty_id);
        self.payload_enum_types.insert(ty_id);
        self.qualified_variant_tags
            .insert((ty_id, String::from("Some")), 0);
        self.qualified_variant_tags
            .insert((ty_id, String::from("None")), 1);
        self.variant_tags.insert(String::from("Some"), (0, ty_id));
        self.variant_tags.insert(String::from("None"), (1, ty_id));
        self.variant_payloads
            .insert((ty_id, String::from("Some")), (0, vec![(None, inner)]));
        self.variant_payloads
            .insert((ty_id, String::from("None")), (1, Vec::new()));
        self.module
            .register_enum_variants(ty_id, vec![String::from("Some"), String::from("None")]);
        self.module.register_compound_layout(
            ty_id,
            &IrCompoundLayout::Enum {
                variants: vec![
                    IrEnumVariantLayout {
                        tag: 0,
                        name: String::from("Some"),
                        payload_fields: vec![IrFieldLayout {
                            name: String::from("_0"),
                            ty: inner,
                            byte_offset: payload_off,
                            byte_size: inner_sz,
                            align_bytes: inner_al,
                        }],
                        payload_size_bytes: payload_off.saturating_add(inner_sz).saturating_sub(8),
                    },
                    IrEnumVariantLayout {
                        tag: 1,
                        name: String::from("None"),
                        payload_fields: Vec::new(),
                        payload_size_bytes: 0,
                    },
                ],
                size_bytes: enum_size,
                align_bytes: enum_align,
            },
        );
        ty_id
    }

    pub(super) fn instantiate_generic_type(
        &mut self,
        base: &str,
        args: &[MonoTypeArg],
        span: DebugSpan,
    ) -> TypeId {
        let mangled = self.mangle_generic_name(base, args);
        if let Some(&cached) = self.mono_type_cache.get(&mangled) {
            return cached;
        }
        if self.mono_depth >= MAX_MONO_DEPTH {
            self.push_code_diag(
                DiagCode::ETypPolyRecursion,
                span,
                format!("monomorphization recursion limit exceeded for `{mangled}`"),
            );
            return self.intern_named_type(&mangled, true, false, false, 0, 8, 8);
        }
        let Some(&(decl_node, ref param_names)) = self.generic_type_decls.get(base) else {
            return self.resolve_type_name(base);
        };
        let pnames = param_names.clone();
        let mut subst = BTreeMap::new();
        for (pname, arg) in pnames.iter().zip(args.iter()) {
            match arg {
                MonoTypeArg::Ty(t) => {
                    subst.insert(pname.clone(), *t);
                }
                MonoTypeArg::ConstInt(n) => {
                    let cty = self.intern_named_type(&format!("{n}"), true, false, false, 0, 8, 8);
                    subst.insert(pname.clone(), cty);
                }
            }
        }
        // Pre-reserve TypeId so recursive references within fields/variants terminate cleanly.
        let placeholder = self.intern_named_type(&mangled, false, false, false, 0, 8, 8);
        self.mono_type_cache.insert(mangled.clone(), placeholder);
        self.mono_depth += 1;
        let ty_id = self.register_concrete_type_decl(&mangled, decl_node, &subst);
        self.mono_depth -= 1;
        self.mono_type_cache.insert(mangled, ty_id);
        ty_id
    }

    pub(super) fn resolve_type_node(&mut self, node: &CstNode) -> TypeId {
        self.resolve_type_node_with_subst(node, &BTreeMap::new())
    }

    pub(super) fn resolve_type_opt_with_subst(
        &mut self,
        node: &CstNode,
        default: TypeId,
        subst: &BTreeMap<String, TypeId>,
    ) -> TypeId {
        first_type_child(node).map_or(default, |t| self.resolve_type_node_with_subst(t, subst))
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

    pub(super) fn register_type_decl(&mut self, node: &'a CstNode) {
        let Some(name) = first_direct_token(node, SyntaxKind::UpperIdent).map(CstToken::text)
        else {
            return;
        };
        let type_params = extract_type_param_names(node);
        if !type_params.is_empty() {
            if let Some(sum_body) = child_of_kind(node, SyntaxKind::SumBody) {
                for vdecl in children_of_kind(sum_body, SyntaxKind::VariantDecl) {
                    if let Some(vtok) = first_direct_token(vdecl, SyntaxKind::UpperIdent) {
                        self.generic_variant_owners
                            .entry(vtok.text().to_string())
                            .or_default()
                            .push(name.to_string());
                    }
                }
            }
            self.generic_type_decls
                .insert(name.to_string(), (node, type_params));
            return;
        }
        let _ = self.register_concrete_type_decl(name, node, &BTreeMap::new());
    }

    pub(super) fn register_concrete_type_decl(
        &mut self,
        name: &str,
        node: &CstNode,
        subst: &BTreeMap<String, TypeId>,
    ) -> TypeId {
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
                        let fty = self.resolve_type_opt_with_subst(child, TY_I64, subst);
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
            let (size_bytes, align_bytes, layout_fields) = if field_specs.is_empty() {
                (0, 1, Vec::new())
            } else {
                match synthesize_struct_repr(
                    &field_specs,
                    (!tombstones.is_empty()).then_some(&tombstones),
                ) {
                    Ok(repr) => {
                        let lf = fields
                            .iter()
                            .enumerate()
                            .map(|(i, (fname, fty))| {
                                let offset = repr
                                    .fields
                                    .iter()
                                    .find(|rf| rf.name == *fname)
                                    .map_or(i * 8, |rf| rf.offset_bytes);
                                let fsz = repr
                                    .fields
                                    .iter()
                                    .find(|rf| rf.name == *fname)
                                    .map_or(8, |rf| rf.size_bytes);
                                let fal = repr
                                    .fields
                                    .iter()
                                    .find(|rf| rf.name == *fname)
                                    .map_or(8, |rf| rf.align_bytes);
                                IrFieldLayout {
                                    name: fname.clone(),
                                    ty: *fty,
                                    byte_offset: u32::try_from(offset).unwrap_or(u32::MAX),
                                    byte_size: u32::try_from(fsz).unwrap_or(8),
                                    align_bytes: u32::try_from(fal).unwrap_or(8),
                                }
                            })
                            .collect();
                        (
                            u32::try_from(repr.total_size).unwrap_or(u32::MAX),
                            u32::try_from(repr.total_align).unwrap_or(8),
                            lf,
                        )
                    }
                    Err(err) => {
                        self.push_diag(
                            to_debug_span(record_body.text_range()),
                            format!("record `{name}` wire-tag synthesis failed: {err}"),
                        );
                        let lf = fields
                            .iter()
                            .enumerate()
                            .map(|(i, (fname, fty))| IrFieldLayout {
                                name: fname.clone(),
                                ty: *fty,
                                byte_offset: u32::try_from(i * 8).unwrap_or(u32::MAX),
                                byte_size: 8,
                                align_bytes: 8,
                            })
                            .collect();
                        (fc.saturating_mul(8), 8, lf)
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
            if let Some(info) = self.module.types.iter_mut().find(|t| t.id == ty_id) {
                info.is_copy = !is_linear;
                info.is_linear = is_linear;
                info.is_secret = is_secret;
                info.field_count = fc;
                info.size_bytes = size_bytes;
                info.align_bytes = align_bytes;
            }
            if !fields.is_empty() {
                self.module.type_fields.insert(ty_id.raw(), fields);
                self.module.register_compound_layout(
                    ty_id,
                    &IrCompoundLayout::Struct {
                        fields: layout_fields,
                        size_bytes,
                        align_bytes,
                    },
                );
            }
            ty_id
        } else if let Some(sum_body) = child_of_kind(node, SyntaxKind::SumBody) {
            let variants: Vec<&CstNode> =
                children_of_kind(sum_body, SyntaxKind::VariantDecl).collect();
            let vc = u32::try_from(variants.len()).unwrap_or(u32::MAX);
            let mut max_payload_len = 0usize;
            let mut parsed_variants: Vec<(String, u32, Vec<(Option<String>, TypeId)>)> =
                Vec::with_capacity(variants.len());
            for (idx, vdecl) in variants.iter().enumerate() {
                if let Some(vtok) = first_direct_token(vdecl, SyntaxKind::UpperIdent) {
                    let tag = u32::try_from(idx).unwrap_or(u32::MAX);
                    let vname = vtok.text().to_string();
                    let mut pfields = Vec::new();
                    if let Some(rb) = child_of_kind(vdecl, SyntaxKind::RecordBody) {
                        for fchild in children_of_kind(rb, SyntaxKind::FieldDecl) {
                            let fname =
                                first_lower_ident_token(fchild).map(|t| t.text().to_string());
                            let fty = self.resolve_type_opt_with_subst(fchild, TY_I64, subst);
                            pfields.push((fname, fty));
                        }
                    } else {
                        for child in vdecl.child_nodes().filter(|c| c.kind().is_type()) {
                            let fty = self.resolve_type_node_with_subst(child, subst);
                            pfields.push((None, fty));
                        }
                    }
                    max_payload_len = max_payload_len.max(pfields.len());
                    parsed_variants.push((vname, tag, pfields));
                }
            }
            let has_payload = max_payload_len > 0;
            let mut max_enum_end = 8u32;
            let mut max_enum_align = 8u32;
            let mut computed_variants: Vec<(
                String,
                u32,
                Vec<(Option<String>, TypeId)>,
                Vec<IrFieldLayout>,
                u32,
            )> = Vec::with_capacity(parsed_variants.len());
            for (vname, tag, pfields) in parsed_variants {
                let mut var_off = 8u32;
                let mut var_align = 8u32;
                let mut payload_fields = Vec::with_capacity(pfields.len());
                for (i, (fname, fty)) in pfields.iter().enumerate() {
                    let (fsz, fal) = self.type_size_and_align(*fty);
                    var_off = align_up_u32(var_off, fal);
                    payload_fields.push(IrFieldLayout {
                        name: fname.clone().unwrap_or_else(|| format!("_{i}")),
                        ty: *fty,
                        byte_offset: var_off,
                        byte_size: fsz,
                        align_bytes: fal,
                    });
                    var_off = var_off.saturating_add(fsz);
                    var_align = var_align.max(fal);
                }
                let payload_size_bytes = var_off.saturating_sub(8);
                max_enum_end = max_enum_end.max(var_off);
                max_enum_align = max_enum_align.max(var_align);
                computed_variants.push((vname, tag, pfields, payload_fields, payload_size_bytes));
            }
            let (sz, al) = if has_payload {
                (
                    align_up_u32(max_enum_end, max_enum_align).max(16),
                    max_enum_align,
                )
            } else {
                (4, 4)
            };
            let sum_ty = self.intern_named_type(
                name,
                !has_payload && !is_linear,
                is_linear,
                is_secret,
                vc,
                sz,
                al,
            );
            if let Some(info) = self.module.types.iter_mut().find(|t| t.id == sum_ty) {
                info.is_copy = !has_payload && !is_linear;
                info.is_linear = is_linear;
                info.is_secret = is_secret;
                info.field_count = vc;
                info.size_bytes = sz;
                info.align_bytes = al;
            }
            if has_payload {
                self.payload_enum_types.insert(sum_ty);
            }
            let mut variant_names = Vec::with_capacity(computed_variants.len());
            let mut variant_layouts = Vec::with_capacity(computed_variants.len());
            for (vname, tag, pfields, payload_fields, payload_size_bytes) in computed_variants {
                variant_names.push(vname.clone());
                self.qualified_variant_tags
                    .insert((sum_ty, vname.clone()), tag);
                self.variant_tags.insert(vname.clone(), (tag, sum_ty));
                self.variant_payloads
                    .insert((sum_ty, vname.clone()), (tag, pfields));
                variant_layouts.push(IrEnumVariantLayout {
                    tag,
                    name: vname,
                    payload_fields,
                    payload_size_bytes,
                });
            }
            if !variant_names.is_empty() {
                self.module.register_enum_variants(sum_ty, variant_names);
                self.module.register_compound_layout(
                    sum_ty,
                    &IrCompoundLayout::Enum {
                        variants: variant_layouts,
                        size_bytes: sz,
                        align_bytes: al,
                    },
                );
            }
            sum_ty
        } else if let Some(alias_ty) = first_type_child(node) {
            let target_id = self.resolve_type_node_with_subst(alias_ty, subst);
            self.type_by_name.insert(name.to_string(), target_id);
            if let Some(layout) = self.module.compound_layout_of(target_id) {
                self.module.register_compound_layout(target_id, &layout);
            }
            target_id
        } else {
            self.intern_named_type(name, false, is_linear, is_secret, 0, 8, 8)
        }
    }
}
