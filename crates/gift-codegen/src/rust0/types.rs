// SPDX-License-Identifier: MPL-2.0
//! Rust-0 zero-heap domain type synthesis, layout classification, and scalar type mapping.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::module::{IrTypeInfo, TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT, UpqModule};
use gift_ir::types::IrCompoundLayout;
use gift_ir::upq::TypeId;

use super::{
    DERIVE_COPY_EQ, MUST_USE_ATTR, alloc_unique_name, sanitize_field_ident, sanitize_type_ident,
};

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
enum TypeLayoutKind {
    UnitNewtype,
    Record,
    DesignState,
}

fn is_discriminant_enum_type(module: &UpqModule, ty: TypeId) -> bool {
    if module.fields_of(ty).is_some_and(|f| !f.is_empty()) || module.functions.is_empty() {
        return false;
    }
    let used_in_sig = module
        .fn_sigs
        .iter()
        .any(|sig| sig.ret_type == ty || sig.param_types.contains(&ty));
    let used_in_field = module.types.iter().any(|other| {
        module
            .fields_of(other.id)
            .is_some_and(|flds| flds.iter().any(|(_, fty)| *fty == ty))
    });
    used_in_sig || used_in_field
}

pub(super) fn pass5_zero_heap_types(
    out: &mut String,
    module: &UpqModule,
    require_design: bool,
) -> (Option<String>, BTreeMap<u32, String>) {
    let (mut primary_design, mut used_types, mut type_names) = (
        None,
        BTreeSet::from([String::from("DomainError")]),
        BTreeMap::new(),
    );
    let mut builtin_scalar_ids = BTreeSet::new();
    let mut discriminant_aliases: BTreeMap<u32, String> = BTreeMap::new();
    let mut payload_enum_ids: BTreeMap<u32, String> = BTreeMap::new();
    let mut slice_array_elems: BTreeMap<u32, TypeId> = BTreeMap::new();
    for info in &module.types {
        if is_primitive_type(info) || module.is_port_type(info.id) {
            continue;
        }
        if let Some(scalar_ty) = map_named_scalar_rust_type(&info.name) {
            type_names.insert(info.id.raw(), String::from(scalar_ty));
            builtin_scalar_ids.insert(info.id.raw());
            continue;
        }
        if let Some(IrCompoundLayout::Array { elem, .. } | IrCompoundLayout::Slice { elem, .. }) =
            module.compound_layout_of(info.id)
        {
            slice_array_elems.insert(info.id.raw(), elem);
            continue;
        }
        let name = alloc_unique_name(&mut used_types, sanitize_type_ident(&info.name), |b, n| {
            if n == 0 {
                format!("{b}{}", info.id.raw())
            } else {
                format!("{b}{}_{n}", info.id.raw())
            }
        });
        if let Some(IrCompoundLayout::Enum { variants, .. }) = module.compound_layout_of(info.id) {
            let has_payload = variants.iter().any(|v| !v.payload_fields.is_empty());
            if has_payload {
                payload_enum_ids.insert(info.id.raw(), name.clone());
                type_names.insert(info.id.raw(), name);
                continue;
            }
        }
        let has_registered_variants = module
            .enum_variants_of(info.id)
            .is_some_and(|v| !v.is_empty());
        if has_registered_variants
            || (matches!(
                classify_type_layout(info),
                TypeLayoutKind::Record | TypeLayoutKind::DesignState
            ) && is_discriminant_enum_type(module, info.id))
        {
            discriminant_aliases.insert(info.id.raw(), name);
            type_names.insert(info.id.raw(), String::from("i64"));
            continue;
        }
        type_names.insert(info.id.raw(), name);
    }
    for (tid, elem) in &slice_array_elems {
        let elem_ty = map_rust_type_named(&type_names, *elem, false);
        type_names.insert(*tid, format!("GiftSlice<{elem_ty}>"));
    }
    let uses_array_op = module.functions.iter().any(|f| {
        f.nodes
            .iter()
            .any(|n| n.opcode() == Some(gift_ir::upq::OpCode::ArrayNew))
    });
    if !slice_array_elems.is_empty() || uses_array_op {
        emit_gift_slice_helper(out, module);
    }
    for info in &module.types {
        if builtin_scalar_ids.contains(&info.id.raw())
            || slice_array_elems.contains_key(&info.id.raw())
        {
            continue;
        }
        if let Some(enum_name) = payload_enum_ids.get(&info.id.raw())
            && let Some(IrCompoundLayout::Enum { variants, .. }) =
                module.compound_layout_of(info.id)
        {
            emit_payload_enum(out, enum_name, &variants, &type_names);
            continue;
        }
        if let Some(alias) = discriminant_aliases.get(&info.id.raw()) {
            if let Some(variants) = module.enum_variants_of(info.id)
                && !variants.is_empty()
            {
                emit_repr_i64_enum(out, alias, variants);
            } else {
                let _ = writeln!(
                    out,
                    "/// Discriminant-represented sum type `{alias}`.\npub type {alias} = i64;\n"
                );
            }
            continue;
        }
        let Some(name) = type_names.get(&info.id.raw()).cloned() else {
            continue;
        };
        match classify_type_layout(info) {
            TypeLayoutKind::UnitNewtype => emit_unit_newtype(out, &name),
            TypeLayoutKind::Record => match module.fields_of(info.id) {
                Some(fields) if !fields.is_empty() => {
                    let spec: Vec<_> = fields
                        .iter()
                        .enumerate()
                        .map(|(i, (raw, fty))| {
                            let (fname, rty) = (
                                sanitize_field_ident(raw, i),
                                map_rust_type_named(&type_names, *fty, false),
                            );
                            let init = default_value_for_rust_ty(&rty);
                            let fdoc = format!("Record field `{fname}`.");
                            (fname, rty, fdoc, init)
                        })
                        .collect();
                    emit_repr_c_record(
                        out,
                        &format!("Source-faithful `#[repr(C)]` value record `{name}`."),
                        &name,
                        &spec,
                    );
                }
                _ => emit_zero_pad_record(out, &name, info.field_count),
            },
            TypeLayoutKind::DesignState => {
                emit_design_state_struct(out, &name);
                primary_design.get_or_insert(name);
            }
        }
    }
    if primary_design.is_none() && require_design {
        let fallback = String::from("DomainDesignState");
        emit_design_state_struct(out, &fallback);
        primary_design = Some(fallback);
    }
    (primary_design, type_names)
}

fn emit_gift_slice_helper(out: &mut String, module: &UpqModule) {
    let mut cap = 64usize;
    for info in &module.types {
        if let Some(IrCompoundLayout::Array { len: Some(n), .. }) =
            module.compound_layout_of(info.id)
        {
            cap = cap.max(n as usize);
        }
    }
    let _ = writeln!(
        out,
        "/// Fixed-capacity zero-heap `#![no_std]` array/slice value buffer.\n\
#[repr(C)]\n\
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]\n\
pub struct GiftSlice<T> {{\n\
    data: [Option<T>; {cap}],\n\
    len: usize,\n\
}}\n\n\
impl<T: Copy> GiftSlice<T> {{\n\
    /// Constructs an empty zero-heap slice.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub const fn new() -> Self {{\n\
        Self {{ data: [const {{ None }}; {cap}], len: 0 }}\n\
    }}\n\n\
    /// Constructs a slice from a fixed compile-time slice literal.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub const fn from_items(items: &[T]) -> Self {{\n\
        let mut data = [const {{ None }}; {cap}];\n\
        let n = if items.len() < {cap} {{ items.len() }} else {{ {cap} }};\n\
        let mut i = 0usize;\n\
        while i < n {{\n\
            data[i] = Some(items[i]);\n\
            i += 1;\n\
        }}\n\
        Self {{ data, len: n }}\n\
    }}\n\n\
    /// Returns the runtime element count as signed `i64`.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub const fn len_i64(&self) -> i64 {{\n\
        self.len as i64\n\
    }}\n\n\
    /// Returns a copy of the element at `idx`, or `None` if out of bounds.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub const fn get_copy(&self, idx: usize) -> Option<T> {{\n\
        if idx < self.len {{ self.data[idx] }} else {{ None }}\n\
    }}\n\n\
    /// Returns a bounded subslice `[offset .. offset + count]`.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub fn subslice(&self, offset: usize, count: usize) -> Option<Self> {{\n\
        let end = offset.checked_add(count)?;\n\
        if end > self.len || count > {cap} {{ return None; }}\n\
        let mut slice_out = Self::new();\n\
        let mut i = 0usize;\n\
        while i < count {{\n\
            slice_out.data[i] = self.data[offset + i];\n\
            i += 1;\n\
        }}\n\
        slice_out.len = count;\n\
        Some(slice_out)\n\
    }}\n\n\
    /// Returns the suffix slice starting at `offset`.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub fn tail_from(&self, offset: usize) -> Option<Self> {{\n\
        if offset > self.len {{ return None; }}\n\
        self.subslice(offset, self.len - offset)\n\
    }}\n\n\
    /// Updates element `idx` in place, returning `false` when out of bounds.\n\
    #[inline]\n\
    {MUST_USE_ATTR}\n\
    pub fn set_at(&mut self, idx: usize, val: T) -> bool {{\n\
        if idx < self.len {{\n\
            self.data[idx] = Some(val);\n\
            true\n\
        }} else {{\n\
            false\n\
        }}\n\
    }}\n\
}}\n\n\
impl<T: Copy> Default for GiftSlice<T> {{\n\
    #[inline]\n\
    fn default() -> Self {{\n\
        Self::new()\n\
    }}\n\
}}\n"
    );
}

fn emit_payload_enum(
    out: &mut String,
    name: &str,
    variants: &[gift_ir::types::IrEnumVariantLayout],
    type_names: &BTreeMap<u32, String>,
) {
    let mut used_variants = BTreeSet::new();
    let mut sanitized_variants = Vec::with_capacity(variants.len());
    for (idx, var) in variants.iter().enumerate() {
        let base = sanitize_type_ident(&var.name);
        let vname = if used_variants.insert(base.clone()) {
            base
        } else {
            let unique = format!("{base}_{idx}");
            used_variants.insert(unique.clone());
            unique
        };
        let ptypes: Vec<String> = var
            .payload_fields
            .iter()
            .map(|f| map_rust_type_named(type_names, f.ty, false))
            .collect();
        sanitized_variants.push((vname, var.tag, ptypes));
    }
    let all_copy = sanitized_variants
        .iter()
        .all(|(_, _, pts)| pts.iter().all(|ty| !ty.contains("String") && ty != "f64"));
    let derive_attr = if all_copy {
        DERIVE_COPY_EQ
    } else {
        "#[derive(Debug, Clone, PartialEq)]"
    };
    let _ = writeln!(
        out,
        "/// Payload-carrying discriminated sum type `{name}`.\n{derive_attr}\npub enum {name} {{"
    );
    for (vname, tag, ptypes) in &sanitized_variants {
        if ptypes.is_empty() {
            let _ = writeln!(
                out,
                "    /// Variant `{vname}` (tag `{tag}`).\n    {vname},"
            );
        } else {
            let _ = writeln!(
                out,
                "    /// Variant `{vname}` (tag `{tag}`).\n    {vname}({}),",
                ptypes.join(", ")
            );
        }
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl {name} {{\n    /// Constructs the default `{name}` variant.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new() -> Self {{"
    );
    if let Some((first_name, _, first_ptypes)) = sanitized_variants.first() {
        if first_ptypes.is_empty() {
            let _ = writeln!(out, "        Self::{first_name}");
        } else {
            let inits: Vec<String> = first_ptypes
                .iter()
                .map(|ty| default_value_for_rust_ty(ty))
                .collect();
            let _ = writeln!(out, "        Self::{first_name}({})", inits.join(", "));
        }
    }
    let _ = writeln!(
        out,
        "    }}\n\n    /// Returns the canonical `i64` discriminant tag for this `{name}` value.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub fn discriminant_i64(&self) -> i64 {{\n        match self {{"
    );
    for (vname, tag, ptypes) in &sanitized_variants {
        if ptypes.is_empty() {
            let _ = writeln!(out, "            Self::{vname} => {tag},");
        } else {
            let _ = writeln!(out, "            Self::{vname}(..) => {tag},");
        }
    }
    let _ = writeln!(out, "        }}\n    }}\n}}\n");
    if !sanitized_variants.is_empty() {
        emit_default_impl(out, name, "Self::new()");
    }
}

fn emit_repr_i64_enum(out: &mut String, name: &str, variants: &[String]) {
    let mut used_variants = BTreeSet::new();
    let sanitized: Vec<String> = variants
        .iter()
        .enumerate()
        .map(|(idx, raw)| {
            let base = sanitize_type_ident(raw);
            alloc_unique_name(&mut used_variants, base, |b, n| {
                if n == 0 {
                    format!("{b}{idx}")
                } else {
                    format!("{b}{idx}_{n}")
                }
            })
        })
        .collect();
    let _ = writeln!(
        out,
        "/// Source-faithful `#[repr(i64)]` discriminant enum `{name}`.\n#[repr(i64)]\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]\npub enum {name} {{"
    );
    for (idx, var) in sanitized.iter().enumerate() {
        let _ = writeln!(
            out,
            "    /// Variant `{var}` (discriminant `{idx}`).\n    {var} = {idx},"
        );
    }
    let _ = writeln!(out, "}}\n\nimpl {name} {{");
    if let Some(first) = sanitized.first() {
        let _ = writeln!(
            out,
            "    /// Constructs the default `{name}` variant (`{first}`).\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new() -> Self {{\n        Self::{first}\n    }}\n"
        );
    }
    let _ = writeln!(
        out,
        "    /// Converts a canonical `i64` discriminant tag into `{name}`, returning `None` if out of range.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn from_discriminant(tag: i64) -> Option<Self> {{\n        match tag {{"
    );
    for (idx, var) in sanitized.iter().enumerate() {
        let _ = writeln!(out, "            {idx} => Some(Self::{var}),");
    }
    let _ = writeln!(
        out,
        "            _ => None,\n        }}\n    }}\n\n    /// Returns the canonical `i64` discriminant tag for this `{name}` variant.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn as_i64(self) -> i64 {{\n        self as i64\n    }}\n}}\n"
    );
    if !sanitized.is_empty() {
        emit_default_impl(out, name, "Self::new()");
    }
}

fn emit_repr_c_record(
    out: &mut String,
    doc: &str,
    name: &str,
    fields: &[(String, String, String, String)],
) {
    let all_copy = fields
        .iter()
        .all(|(_, ty, _, _)| !ty.contains("String") && ty != "f64");
    let derive_attr = if all_copy {
        DERIVE_COPY_EQ
    } else {
        "#[derive(Debug, Clone, PartialEq)]"
    };
    let const_kw = "const ";
    let _ = writeln!(
        out,
        "/// {doc}\n#[repr(C)]\n{derive_attr}\npub struct {name} {{"
    );
    for (fname, fty, fdoc, _) in fields {
        let _ = writeln!(out, "    /// {fdoc}\n    pub {fname}: {fty},");
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl {name} {{\n    /// Constructs a zero-initialized `{name}`.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub {const_kw}fn new() -> Self {{\n        Self {{"
    );
    for (fname, _, _, init) in fields {
        let _ = writeln!(out, "            {fname}: {init},");
    }
    out.push_str("        }\n    }\n}\n\n");
    emit_default_impl(out, name, "Self::new()");
}

#[must_use]
fn classify_type_layout(info: &IrTypeInfo) -> TypeLayoutKind {
    let lower = info.name.to_ascii_lowercase();
    if lower.contains("design") || lower.contains("state") || info.align_bytes >= 64 {
        TypeLayoutKind::DesignState
    } else if info.field_count <= 1 && info.size_bytes <= 8 {
        TypeLayoutKind::UnitNewtype
    } else {
        TypeLayoutKind::Record
    }
}

fn emit_default_impl(out: &mut String, name: &str, init_expr: &str) {
    let _ = write!(
        out,
        "impl Default for {name} {{\n    #[inline]\n    fn default() -> Self {{ {init_expr} }}\n}}\n\n"
    );
}

fn emit_unit_newtype(out: &mut String, name: &str) {
    let _ = write!(
        out,
        "/// Zero-overhead `#[repr(transparent)]` dimensional unit newtype.\n#[repr(transparent)]\n#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]\npub struct {name}(pub i64);\n\nimpl {name} {{\n    /// Constructs a new `{name}` in constant time.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new(raw: i64) -> Self {{ Self(raw) }}\n\n    /// Returns the underlying `i64` scalar.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn raw(self) -> i64 {{ self.0 }}\n}}\n\n"
    );
    emit_default_impl(out, name, "Self::new(0)");
}

fn emit_zero_pad_record(out: &mut String, name: &str, field_count: u32) {
    const SPECS: [(&str, &str, u32); 4] = [
        ("field_i64", "i64", 8),
        ("field_u32", "u32", 4),
        ("field_u16", "u16", 2),
        ("field_u8", "u8", 1),
    ];
    let mut raw: Vec<_> = (0..field_count.clamp(2, 6))
        .map(|i| {
            let (p, ty, al) = SPECS[(i % 4) as usize];
            (format!("{p}_{i}"), ty, al)
        })
        .collect();
    raw.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
    let fields: Vec<_> = raw
        .into_iter()
        .map(|(f, ty, al)| {
            (
                f,
                String::from(ty),
                format!("Alignment: {al} bytes."),
                String::from("0"),
            )
        })
        .collect();
    emit_repr_c_record(
        out,
        "Zero-padding `#[repr(C)]` value record with natural-alignment descending fields.",
        name,
        &fields,
    );
}

fn emit_design_state_struct(out: &mut String, name: &str) {
    let _ = write!(
        out,
        "/// Cache-line-aligned `#[repr(C, align(64))]` Zone A `design` state root.\n#[repr(C, align(64))]\n{DERIVE_COPY_EQ}\npub struct {name} {{\n    /// Monotonic state epoch counter.\n    pub epoch: u64,\n    /// Primary signed accumulator.\n    pub accumulator: i64,\n}}\n\nimpl {name} {{\n    /// Creates a fresh zero-initialized `{name}`.\n    #[inline]\n    {MUST_USE_ATTR}\n    pub const fn new() -> Self {{ Self {{ epoch: 0, accumulator: 0 }} }}\n\n    /// Advances the state in place without heap allocation.\n    #[inline(always)]\n    {MUST_USE_ATTR}\n    pub fn step_in_place(&mut self, delta: i64) -> Result<i64, DomainError> {{\n        let next = self.accumulator.checked_add(delta).ok_or(DomainError::ArithmeticOverflow)?;\n        self.accumulator = next;\n        self.epoch = self.epoch.wrapping_add(1);\n        Ok(next)\n    }}\n}}\n\n"
    );
    emit_default_impl(out, name, "Self::new()");
}

/// Shared `#![no_std]` `#[repr(u8)]` error enum template used by Zone A and Zone C.
pub(super) fn emit_repr_u8_error_enum(
    out: &mut String,
    doc: &str,
    name: &str,
    variants: &[(&str, u8, &str, &str, &str)],
) {
    let _ = writeln!(
        out,
        "/// {doc}\n#[repr(u8)]\n{DERIVE_COPY_EQ}\npub enum {name} {{"
    );
    for &(v, d, _, vdoc, _) in variants {
        let _ = writeln!(out, "    /// {vdoc}\n    {v} = {d},");
    }
    let _ = writeln!(out, "}}\n\nimpl {name} {{");
    for &(v, _, ctor, _, msg) in variants {
        let _ = writeln!(
            out,
            "    /// Cold constructor for {msg}.\n    #[cold]\n    {MUST_USE_ATTR}\n    pub const fn {ctor}() -> Self {{ Self::{v} }}"
        );
    }
    let _ = writeln!(
        out,
        "}}\n\nimpl core::fmt::Display for {name} {{\n    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{\n        match self {{"
    );
    for &(v, _, _, _, msg) in variants {
        let _ = writeln!(out, "            Self::{v} => f.write_str(\"{msg}\"),");
    }
    let _ = writeln!(
        out,
        "        }}\n    }}\n}}\n\nimpl core::error::Error for {name} {{}}\n"
    );
}

pub(super) fn pass7_error_ergonomics(out: &mut String) {
    const VARIANTS: &[(&str, u8, &str, &str, &str)] = &[
        (
            "ArithmeticOverflow",
            0,
            "overflow",
            "Checked signed integer arithmetic overflow.",
            "arithmetic overflow",
        ),
        (
            "DivisionByZero",
            1,
            "division_by_zero",
            "Checked integer division or remainder by zero.",
            "division by zero",
        ),
        (
            "InvalidInput",
            2,
            "invalid_input",
            "Ingress validation or domain precondition failure.",
            "invalid domain input",
        ),
        (
            "ContractViolation",
            3,
            "contract_violation",
            "Runtime contract or trap boundary violation.",
            "contract violation",
        ),
    ];
    emit_repr_u8_error_enum(
        out,
        "Compact `#![no_std]` domain error enum (`#[repr(u8)]`).",
        "DomainError",
        VARIANTS,
    );
}

#[must_use]
fn map_named_scalar_rust_type(name: &str) -> Option<&'static str> {
    match name {
        "Bool" | "bool" => Some("bool"),
        "U8" | "u8" => Some("u8"),
        "U16" | "u16" => Some("u16"),
        "U32" | "u32" => Some("u32"),
        "U64" | "u64" => Some("u64"),
        "U128" | "u128" => Some("u128"),
        "I8" | "i8" => Some("i8"),
        "I16" | "i16" => Some("i16"),
        "I32" | "i32" => Some("i32"),
        "I64" | "i64" => Some("i64"),
        "I128" | "i128" => Some("i128"),
        "F32" | "f32" => Some("f32"),
        "F64" | "f64" => Some("f64"),
        _ => None,
    }
}

#[must_use]
pub(super) const fn map_rust_type(ty: TypeId, is_ret: bool) -> &'static str {
    match ty {
        TY_UNIT => "()",
        TY_BOOL => "bool",
        TY_U64 => "u64",
        TY_F64 => "f64",
        TY_STR => {
            if is_ret {
                "&'static str"
            } else {
                "&str"
            }
        }
        _ => "i64",
    }
}

#[must_use]
pub(super) fn map_rust_type_named(
    type_names: &BTreeMap<u32, String>,
    ty: TypeId,
    is_ret: bool,
) -> String {
    type_names
        .get(&ty.raw())
        .cloned()
        .unwrap_or_else(|| String::from(map_rust_type(ty, is_ret)))
}

#[must_use]
pub(super) fn default_value_for_rust_ty(rust_ty: &str) -> String {
    if rust_ty.starts_with("GiftSlice<") {
        return String::from("GiftSlice::new()");
    }
    const DEFAULTS: &[(&str, &str)] = &[
        ("()", "()"),
        ("bool", "false"),
        ("i8", "0i8"),
        ("i16", "0i16"),
        ("i32", "0i32"),
        ("i64", "0"),
        ("i128", "0i128"),
        ("u8", "0u8"),
        ("u16", "0u16"),
        ("u32", "0u32"),
        ("u64", "0u64"),
        ("u128", "0u128"),
        ("f32", "0.0f32"),
        ("f64", "0.0f64"),
        ("&'static str", "\"\""),
        ("&str", "\"\""),
    ];
    DEFAULTS
        .iter()
        .find(|&&(k, _)| k == rust_ty)
        .map_or_else(|| format!("{rust_ty}::new()"), |&(_, v)| String::from(v))
}

#[must_use]
const fn is_primitive_type(info: &IrTypeInfo) -> bool {
    matches!(
        info.id,
        TY_UNIT | TY_BOOL | TY_I64 | TY_U64 | TY_F64 | TY_STR
    )
}
