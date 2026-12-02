// SPDX-License-Identifier: MPL-2.0
//! Pure-Intent Representation Synthesizer: sound integer bit-width narrowing,
//! multi-width scalar (`U128`/`I128`/`F32`/`F64`) and tagged-enum layouts matching
//! `GFABI1` descending-alignment rules, deterministic wire-tag synthesis, and
//! zero-padding natural-alignment struct layouts.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::unified_kernel::ClosedInterval;

/// Synthesized machine integer representation for a proven closed interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntRepr {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    I128,
}

impl IntRepr {
    // `(size_and_align, rust_type_name, min_value, max_value, is_signed)` indexed by discriminant.
    const META: [(usize, &'static str, i128, i128, bool); 9] = [
        (1, "u8", 0, u8::MAX as i128, false),
        (1, "i8", i8::MIN as i128, i8::MAX as i128, true),
        (2, "u16", 0, u16::MAX as i128, false),
        (2, "i16", i16::MIN as i128, i16::MAX as i128, true),
        (4, "u32", 0, u32::MAX as i128, false),
        (4, "i32", i32::MIN as i128, i32::MAX as i128, true),
        (8, "u64", 0, u64::MAX as i128, false),
        (8, "i64", i64::MIN as i128, i64::MAX as i128, true),
        (16, "i128", i128::MIN, i128::MAX, true),
    ];

    /// Returns the size in bytes of this integer representation.
    #[must_use]
    pub const fn size_bytes(self) -> usize {
        Self::META[self as usize].0
    }

    /// Returns the natural alignment in bytes of this integer representation.
    #[must_use]
    pub const fn align_bytes(self) -> usize {
        self.size_bytes()
    }

    /// Returns the canonical Rust primitive type name (e.g. `"u8"`, `"i64"`, `"i128"`).
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        Self::META[self as usize].1
    }

    /// Returns the minimum representable value of this integer representation.
    #[must_use]
    pub const fn min_value(self) -> i128 {
        Self::META[self as usize].2
    }

    /// Returns the maximum representable value of this integer representation.
    #[must_use]
    pub const fn max_value(self) -> i128 {
        Self::META[self as usize].3
    }

    /// Returns `true` iff this integer representation is signed.
    #[must_use]
    pub const fn is_signed(self) -> bool {
        Self::META[self as usize].4
    }

    /// Returns `true` iff `[lo, hi]` is a non-empty interval fully contained within `[min_value, max_value]`.
    #[must_use]
    pub const fn contains_interval(self, lo: i128, hi: i128) -> bool {
        lo <= hi && lo >= self.min_value() && hi <= self.max_value()
    }
}

impl fmt::Display for IntRepr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rust_type_name())
    }
}

/// Multi-width scalar machine representation covering fixed-width integers (including
/// `U128`/`I128`) and IEEE 754-2019 floating-point types (`F32`/`F64`) under `GFABI1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScalarRepr {
    U8,
    I8,
    U16,
    I16,
    U32,
    I32,
    U64,
    I64,
    U128,
    I128,
    F32,
    F64,
}

impl ScalarRepr {
    const META: [(usize, usize, &'static str); 12] = [
        (1, 1, "u8"),
        (1, 1, "i8"),
        (2, 2, "u16"),
        (2, 2, "i16"),
        (4, 4, "u32"),
        (4, 4, "i32"),
        (8, 8, "u64"),
        (8, 8, "i64"),
        (16, 16, "u128"),
        (16, 16, "i128"),
        (4, 4, "f32"),
        (8, 8, "f64"),
    ];

    /// Returns the `GFABI1` size in bytes of this scalar representation.
    #[must_use]
    pub const fn size_bytes(self) -> usize {
        Self::META[self as usize].0
    }

    /// Returns the `GFABI1` natural alignment in bytes of this scalar representation.
    #[must_use]
    pub const fn align_bytes(self) -> usize {
        Self::META[self as usize].1
    }

    /// Returns the canonical Rust primitive type name for this scalar representation.
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        Self::META[self as usize].2
    }

    /// Converts this scalar representation into a fixed-layout [`StructFieldSpec`].
    #[must_use]
    pub fn to_field_spec(
        self,
        name: impl Into<String>,
        explicit_tag: Option<u32>,
    ) -> StructFieldSpec {
        StructFieldSpec::fixed(
            name,
            self.size_bytes(),
            self.align_bytes(),
            self.rust_type_name(),
            explicit_tag,
        )
    }
}

impl fmt::Display for ScalarRepr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rust_type_name())
    }
}

/// Selects the tightest sound machine integer representation covering `[lo, hi]`.
#[must_use]
pub const fn synthesize_int_repr(lo: i128, hi: i128) -> IntRepr {
    if lo > hi {
        return IntRepr::I128;
    }
    const UNSIGNED: [IntRepr; 4] = [IntRepr::U8, IntRepr::U16, IntRepr::U32, IntRepr::U64];
    const SIGNED: [IntRepr; 4] = [IntRepr::I8, IntRepr::I16, IntRepr::I32, IntRepr::I64];
    let table = if lo >= 0 { &UNSIGNED } else { &SIGNED };
    let mut i = 0;
    while i < table.len() {
        if table[i].contains_interval(lo, hi) {
            return table[i];
        }
        i += 1;
    }
    IntRepr::I128
}

/// Narrows proven integer bounds `[min, max]` to the minimal exact signed or unsigned
/// [`IntRepr`] bitwidth (`U8`/`U16`/`U32`/`U64` when `min >= 0`, `I8`/`I16`/`I32`/`I64`
/// when `min < 0`, falling back to [`IntRepr::I128`] for wider intervals or when `min > max`).
#[must_use]
pub const fn narrow_int_bounds_to_repr(min: i128, max: i128) -> IntRepr {
    synthesize_int_repr(min, max)
}

/// Errors produced during representation or wire-tag synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReprSynthError {
    ZeroWireTag {
        field: String,
    },
    DuplicateFieldName {
        field: String,
    },
    DuplicateWireTag {
        tag: u32,
        first_field: String,
        second_field: String,
    },
    PriorLockConflict {
        field: String,
        prior_tag: u32,
        explicit_tag: u32,
    },
    WireTagSpaceExhausted {
        field: String,
    },
    InvalidInterval {
        field: String,
        lo: i128,
        hi: i128,
    },
    InvalidAlignment {
        field: String,
        align_bytes: usize,
    },
}

impl fmt::Display for ReprSynthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroWireTag { field } => {
                write!(f, "field `{field}` has invalid wire tag 0 (must be >= 1)")
            }
            Self::DuplicateFieldName { field } => {
                write!(f, "duplicate struct field name `{field}`")
            }
            Self::DuplicateWireTag {
                tag,
                first_field,
                second_field,
            } => {
                write!(
                    f,
                    "duplicate wire tag #{tag} claimed by both `{first_field}` and `{second_field}`"
                )
            }
            Self::PriorLockConflict {
                field,
                prior_tag,
                explicit_tag,
            } => {
                write!(
                    f,
                    "field `{field}` has explicit wire tag #{explicit_tag}, conflicting with prior schema lock #{prior_tag}"
                )
            }
            Self::WireTagSpaceExhausted { field } => {
                write!(f, "exhausted u32 wire tag space while tagging `{field}`")
            }
            Self::InvalidInterval { field, lo, hi } => {
                write!(
                    f,
                    "field `{field}` has invalid integer interval [{lo}, {hi}] (lo > hi)"
                )
            }
            Self::InvalidAlignment { field, align_bytes } => {
                write!(
                    f,
                    "field `{field}` has invalid alignment {align_bytes} (must be a non-zero power of two)"
                )
            }
        }
    }
}

impl std::error::Error for ReprSynthError {}

/// Input field descriptor for deterministic wire-tag synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WireFieldSpec {
    pub name: String,
    pub explicit_tag: Option<u32>,
}

impl WireFieldSpec {
    /// Creates a new wire field descriptor with an optional explicit `#N` wire tag.
    #[must_use]
    pub fn new(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        Self {
            name: name.into(),
            explicit_tag,
        }
    }
}

/// Deterministically synthesizes positive wire tags (`>= 1`) for struct fields,
/// preserving explicit `#N` and `prior_lock` tags and reserving deleted prior tags.
///
/// # Errors
///
/// Returns [`ReprSynthError::DuplicateFieldName`] if two fields share a name,
/// [`ReprSynthError::ZeroWireTag`] if an explicit or locked tag is `0`,
/// [`ReprSynthError::PriorLockConflict`] if an explicit tag conflicts with `prior_lock`,
/// [`ReprSynthError::DuplicateWireTag`] if two fields claim the same wire tag, or
/// [`ReprSynthError::WireTagSpaceExhausted`] if `u32` wire tags are exhausted.
pub fn synthesize_wire_tags(
    fields: &[WireFieldSpec],
    prior_lock: Option<&BTreeMap<String, u32>>,
) -> Result<BTreeMap<String, u32>, ReprSynthError> {
    let mut seen = BTreeSet::new();
    for field in fields {
        if !seen.insert(field.name.as_str()) {
            return Err(ReprSynthError::DuplicateFieldName {
                field: field.name.clone(),
            });
        }
    }

    let mut reserved: BTreeSet<u32> = prior_lock
        .into_iter()
        .flat_map(|lock| lock.values().copied())
        .filter(|&tag| tag > 0)
        .collect();
    let mut tag_owners: BTreeMap<u32, String> = BTreeMap::new();
    let mut assigned: BTreeMap<String, u32> = BTreeMap::new();

    for field in fields {
        let prior_tag = prior_lock.and_then(|lock| lock.get(&field.name).copied());
        let pinned = match (field.explicit_tag, prior_tag) {
            (Some(0), _) | (None, Some(0)) => {
                return Err(ReprSynthError::ZeroWireTag {
                    field: field.name.clone(),
                });
            }
            (Some(explicit), Some(prior)) if explicit != prior => {
                return Err(ReprSynthError::PriorLockConflict {
                    field: field.name.clone(),
                    prior_tag: prior,
                    explicit_tag: explicit,
                });
            }
            (Some(tag), _) | (None, Some(tag)) => Some(tag),
            (None, None) => None,
        };
        if let Some(tag) = pinned {
            if let Some(first_field) = tag_owners.insert(tag, field.name.clone()) {
                return Err(ReprSynthError::DuplicateWireTag {
                    tag,
                    first_field,
                    second_field: field.name.clone(),
                });
            }
            assigned.insert(field.name.clone(), tag);
            reserved.insert(tag);
        }
    }

    let mut next_tag = 1u32;
    for field in fields {
        if assigned.contains_key(&field.name) {
            continue;
        }
        while reserved.contains(&next_tag) {
            next_tag =
                next_tag
                    .checked_add(1)
                    .ok_or_else(|| ReprSynthError::WireTagSpaceExhausted {
                        field: field.name.clone(),
                    })?;
        }
        assigned.insert(field.name.clone(), next_tag);
        reserved.insert(next_tag);
        next_tag = next_tag.saturating_add(1);
    }
    Ok(assigned)
}

/// Representation source for a struct field prior to layout synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    IntInterval {
        lo: i128,
        hi: i128,
    },
    Fixed {
        size_bytes: usize,
        align_bytes: usize,
        rust_type_name: String,
    },
}

/// Input specification for a struct field in layout synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructFieldSpec {
    pub name: String,
    pub kind: FieldKind,
    pub explicit_tag: Option<u32>,
}

impl StructFieldSpec {
    /// Creates a field specification narrowed from the proven closed integer interval `[lo, hi]`.
    #[must_use]
    pub fn int_interval(
        name: impl Into<String>,
        lo: i128,
        hi: i128,
        explicit_tag: Option<u32>,
    ) -> Self {
        Self {
            name: name.into(),
            kind: FieldKind::IntInterval { lo, hi },
            explicit_tag,
        }
    }

    /// Creates a field specification with explicit `size_bytes`, `align_bytes`, and Rust type name.
    #[must_use]
    pub fn fixed(
        name: impl Into<String>,
        size_bytes: usize,
        align_bytes: usize,
        rust_type_name: impl Into<String>,
        explicit_tag: Option<u32>,
    ) -> Self {
        Self {
            name: name.into(),
            kind: FieldKind::Fixed {
                size_bytes,
                align_bytes,
                rust_type_name: rust_type_name.into(),
            },
            explicit_tag,
        }
    }

    /// Creates a `GFABI1` 16-byte aligned `U128` field specification.
    #[must_use]
    pub fn u128_field(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        ScalarRepr::U128.to_field_spec(name, explicit_tag)
    }

    /// Creates a `GFABI1` 16-byte aligned `I128` field specification.
    #[must_use]
    pub fn i128_field(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        ScalarRepr::I128.to_field_spec(name, explicit_tag)
    }

    /// Creates a `GFABI1` 4-byte aligned IEEE 754-2019 `F32` field specification.
    #[must_use]
    pub fn f32_field(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        ScalarRepr::F32.to_field_spec(name, explicit_tag)
    }

    /// Creates a `GFABI1` 8-byte aligned IEEE 754-2019 `F64` field specification.
    #[must_use]
    pub fn f64_field(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        ScalarRepr::F64.to_field_spec(name, explicit_tag)
    }
}

/// Synthesized layout metadata for a single struct field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizedField {
    pub name: String,
    pub declaration_index: usize,
    pub wire_tag: u32,
    pub int_repr: Option<IntRepr>,
    pub rust_type_name: String,
    pub offset_bytes: usize,
    pub size_bytes: usize,
    pub align_bytes: usize,
}

/// Complete synthesized struct representation with zero-padding layout metrics and wire tags.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructRepr {
    pub fields: Vec<SynthesizedField>,
    pub wire_tags: BTreeMap<String, u32>,
    pub total_size: usize,
    pub total_align: usize,
    pub padding_bytes: usize,
    pub naive_i64_size: usize,
    pub saved_bytes_vs_i64_naive: usize,
}

/// Input specification for a single variant in a `GFABI1` tagged payload enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnumVariantSpec {
    pub name: String,
    pub fields: Vec<StructFieldSpec>,
    pub explicit_tag: Option<u32>,
}

impl EnumVariantSpec {
    /// Creates a tagged enum variant specification with its payload fields and optional `#N` wire tag.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        fields: Vec<StructFieldSpec>,
        explicit_tag: Option<u32>,
    ) -> Self {
        Self {
            name: name.into(),
            fields,
            explicit_tag,
        }
    }
}

/// Synthesized layout and wire tag for a single variant of a tagged payload enum.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizedVariant {
    pub name: String,
    pub wire_tag: u32,
    pub payload: StructRepr,
}

/// Complete `GFABI1` layout for a tagged payload enum with descending-alignment variant payloads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaggedEnumRepr {
    pub variants: Vec<SynthesizedVariant>,
    pub wire_tags: BTreeMap<String, u32>,
    pub tag_size_bytes: usize,
    pub tag_align_bytes: usize,
    pub payload_offset_bytes: usize,
    pub payload_size_bytes: usize,
    pub payload_align_bytes: usize,
    pub total_size: usize,
    pub total_align: usize,
    pub padding_bytes: usize,
}

const fn align_up(value: usize, align: usize) -> usize {
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Synthesizes an optimal, zero-padding natural-alignment struct representation
/// and deterministic wire-tag mapping from pure-intent field specifications.
///
/// # Errors
///
/// Returns any wire-tag validation error from [`synthesize_wire_tags`],
/// [`ReprSynthError::InvalidInterval`] if an integer field has `lo > hi`, or
/// [`ReprSynthError::InvalidAlignment`] if a fixed field has zero or non-power-of-two alignment.
pub fn synthesize_struct_repr(
    fields: &[StructFieldSpec],
    prior_lock: Option<&BTreeMap<String, u32>>,
) -> Result<StructRepr, ReprSynthError> {
    let wire_specs: Vec<_> = fields
        .iter()
        .map(|f| WireFieldSpec::new(f.name.clone(), f.explicit_tag))
        .collect();
    let wire_tags = synthesize_wire_tags(&wire_specs, prior_lock)?;
    if fields.is_empty() {
        return Ok(StructRepr {
            fields: Vec::new(),
            wire_tags,
            total_size: 0,
            total_align: 1,
            padding_bytes: 0,
            naive_i64_size: 0,
            saved_bytes_vs_i64_naive: 0,
        });
    }

    let (mut naive_offset, mut naive_align) = (0usize, 1usize);
    let mut synthesized = Vec::with_capacity(fields.len());

    for (declaration_index, field) in fields.iter().enumerate() {
        let (int_repr, rust_type_name, size_bytes, align_bytes, naive_sz, naive_al) =
            match &field.kind {
                FieldKind::IntInterval { lo, hi } => {
                    let interval = ClosedInterval::range(*lo, *hi);
                    if interval == ClosedInterval::Bottom {
                        return Err(ReprSynthError::InvalidInterval {
                            field: field.name.clone(),
                            lo: *lo,
                            hi: *hi,
                        });
                    }
                    let repr = interval.narrow_to_int_repr();
                    let naive = if repr == IntRepr::I128 {
                        IntRepr::I128
                    } else {
                        IntRepr::I64
                    };
                    (
                        Some(repr),
                        repr.rust_type_name().to_owned(),
                        repr.size_bytes(),
                        repr.align_bytes(),
                        naive.size_bytes(),
                        naive.align_bytes(),
                    )
                }
                FieldKind::Fixed {
                    size_bytes,
                    align_bytes,
                    rust_type_name,
                } => {
                    if *align_bytes == 0 || !align_bytes.is_power_of_two() {
                        return Err(ReprSynthError::InvalidAlignment {
                            field: field.name.clone(),
                            align_bytes: *align_bytes,
                        });
                    }
                    (
                        None,
                        rust_type_name.clone(),
                        *size_bytes,
                        *align_bytes,
                        *size_bytes,
                        *align_bytes,
                    )
                }
            };
        naive_align = naive_align.max(naive_al);
        naive_offset = align_up(naive_offset, naive_al).saturating_add(naive_sz);
        synthesized.push(SynthesizedField {
            name: field.name.clone(),
            declaration_index,
            wire_tag: wire_tags.get(&field.name).copied().unwrap_or(0),
            int_repr,
            rust_type_name,
            offset_bytes: 0,
            size_bytes,
            align_bytes,
        });
    }

    synthesized.sort_by(|a, b| {
        b.align_bytes
            .cmp(&a.align_bytes)
            .then_with(|| a.declaration_index.cmp(&b.declaration_index))
    });

    let (mut offset, mut total_align, mut internal_padding) = (0usize, 1usize, 0usize);
    for field in &mut synthesized {
        total_align = total_align.max(field.align_bytes);
        let aligned = align_up(offset, field.align_bytes);
        internal_padding = internal_padding.saturating_add(aligned - offset);
        field.offset_bytes = aligned;
        offset = aligned.saturating_add(field.size_bytes);
    }

    let total_size = align_up(offset, total_align);
    let padding_bytes = internal_padding.saturating_add(total_size - offset);
    let naive_i64_size = align_up(naive_offset, naive_align);
    Ok(StructRepr {
        fields: synthesized,
        wire_tags,
        total_size,
        total_align,
        padding_bytes,
        naive_i64_size,
        saved_bytes_vs_i64_naive: naive_i64_size.saturating_sub(total_size),
    })
}

/// Synthesizes a `GFABI1`-compliant tagged payload enum layout.
///
/// Each variant's payload fields are laid out in descending-alignment order via
/// [`synthesize_struct_repr`]. The discriminant tag occupies offset `0` using the
/// smallest unsigned width (`u8` / `u16` / `u32`) covering all assigned variant tags,
/// followed by the maximally aligned payload union.
///
/// # Errors
///
/// Returns any variant wire-tag error from [`synthesize_wire_tags`] or any payload
/// field validation error from [`synthesize_struct_repr`].
pub fn synthesize_tagged_enum_repr(
    variants: &[EnumVariantSpec],
    prior_lock: Option<&BTreeMap<String, u32>>,
) -> Result<TaggedEnumRepr, ReprSynthError> {
    let wire_specs: Vec<_> = variants
        .iter()
        .map(|v| WireFieldSpec::new(v.name.clone(), v.explicit_tag))
        .collect();
    let wire_tags = synthesize_wire_tags(&wire_specs, prior_lock)?;
    if variants.is_empty() {
        return Ok(TaggedEnumRepr {
            variants: Vec::new(),
            wire_tags,
            tag_size_bytes: 0,
            tag_align_bytes: 1,
            payload_offset_bytes: 0,
            payload_size_bytes: 0,
            payload_align_bytes: 1,
            total_size: 0,
            total_align: 1,
            padding_bytes: 0,
        });
    }

    let max_tag = wire_tags.values().copied().max().unwrap_or(0);
    let tag_size_bytes = if max_tag <= u8::MAX as u32 {
        1
    } else if max_tag <= u16::MAX as u32 {
        2
    } else {
        4
    };
    let tag_align_bytes = tag_size_bytes;

    let mut synthesized_variants = Vec::with_capacity(variants.len());
    let mut payload_size_bytes = 0usize;
    let mut payload_align_bytes = 1usize;

    for variant in variants {
        let payload = synthesize_struct_repr(&variant.fields, None)?;
        payload_size_bytes = payload_size_bytes.max(payload.total_size);
        payload_align_bytes = payload_align_bytes.max(payload.total_align);
        synthesized_variants.push(SynthesizedVariant {
            name: variant.name.clone(),
            wire_tag: wire_tags.get(&variant.name).copied().unwrap_or(0),
            payload,
        });
    }

    let payload_offset_bytes = if payload_size_bytes == 0 {
        tag_size_bytes
    } else {
        align_up(tag_size_bytes, payload_align_bytes)
    };
    let total_align = tag_align_bytes.max(payload_align_bytes);
    let raw_end = payload_offset_bytes.saturating_add(payload_size_bytes);
    let total_size = align_up(raw_end, total_align);
    let padding_bytes =
        total_size.saturating_sub(tag_size_bytes.saturating_add(payload_size_bytes));

    Ok(TaggedEnumRepr {
        variants: synthesized_variants,
        wire_tags,
        tag_size_bytes,
        tag_align_bytes,
        payload_offset_bytes,
        payload_size_bytes,
        payload_align_bytes,
        total_size,
        total_align,
        padding_bytes,
    })
}

#[cfg(test)]
#[path = "repr_synth_p1_tests.rs"]
mod p1_tests;

#[cfg(test)]
#[path = "repr_synth_p2_tests.rs"]
mod p2_tests;
