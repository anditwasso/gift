//! Pure-Intent Representation Synthesizer.
//!
//! Synthesizes optimal machine layouts and stable wire tags directly from pure
//! intent constraints without requiring developers to hand-tune integer widths,
//! struct field ordering, or wire tag numbers:
//!
//! 1. **Sound Machine Bit-Width Synthesis** (`synthesize_int_repr`): narrows a
//!    proven closed integer interval `[lo, hi]` to the tightest sound machine
//!    integer representation (`u8`, `i8`, `u16`, `i16`, `u32`, `i32`, `u64`,
//!    `i64`, or `i128`).
//! 2. **Deterministic Auto Wire-Tag Synthesis** (`synthesize_wire_tags`):
//!    preserves explicit `#N` tags and prior schema lock tags, rejects
//!    duplicate or conflicting tags, and deterministically assigns the lowest
//!    unused positive tag (`1, 2, ...`) to untagged fields.
//! 3. **Zero-Padding Natural-Alignment Struct Synthesis**
//!    (`synthesize_struct_repr`): combines bit-width narrowing, wire-tag
//!    synthesis, and descending natural-alignment sorting (preserving
//!    declaration order on ties) to compute exact offsets, size, alignment,
//!    padding, and byte savings relative to a naive all-`i64` layout.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Synthesized machine integer representation for a proven closed interval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum IntRepr {
    /// Unsigned 8-bit integer (`0..=255`).
    U8,
    /// Signed 8-bit integer (`-128..=127`).
    I8,
    /// Unsigned 16-bit integer (`0..=65_535`).
    U16,
    /// Signed 16-bit integer (`-32_768..=32_767`).
    I16,
    /// Unsigned 32-bit integer (`0..=4_294_967_295`).
    U32,
    /// Signed 32-bit integer (`-2_147_483_648..=2_147_483_647`).
    I32,
    /// Unsigned 64-bit integer (`0..=18_446_744_073_709_551_615`).
    U64,
    /// Signed 64-bit integer (`-9_223_372_036_854_775_808..=9_223_372_036_854_775_807`).
    I64,
    /// Signed 128-bit integer (`i128::MIN..=i128::MAX`).
    I128,
}

impl IntRepr {
    /// Exact storage size in bytes.
    #[must_use]
    pub const fn size_bytes(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 => 4,
            Self::U64 | Self::I64 => 8,
            Self::I128 => 16,
        }
    }

    /// Exact natural alignment in bytes.
    #[must_use]
    pub const fn align_bytes(self) -> usize {
        match self {
            Self::U8 | Self::I8 => 1,
            Self::U16 | Self::I16 => 2,
            Self::U32 | Self::I32 => 4,
            Self::U64 | Self::I64 => 8,
            Self::I128 => 16,
        }
    }

    /// Canonical Rust primitive type name.
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        match self {
            Self::U8 => "u8",
            Self::I8 => "i8",
            Self::U16 => "u16",
            Self::I16 => "i16",
            Self::U32 => "u32",
            Self::I32 => "i32",
            Self::U64 => "u64",
            Self::I64 => "i64",
            Self::I128 => "i128",
        }
    }

    /// Minimum representable value as `i128`.
    #[must_use]
    pub const fn min_value(self) -> i128 {
        match self {
            Self::U8 | Self::U16 | Self::U32 | Self::U64 => 0,
            Self::I8 => i8::MIN as i128,
            Self::I16 => i16::MIN as i128,
            Self::I32 => i32::MIN as i128,
            Self::I64 => i64::MIN as i128,
            Self::I128 => i128::MIN,
        }
    }

    /// Maximum representable value as `i128`.
    #[must_use]
    pub const fn max_value(self) -> i128 {
        match self {
            Self::U8 => u8::MAX as i128,
            Self::I8 => i8::MAX as i128,
            Self::U16 => u16::MAX as i128,
            Self::I16 => i16::MAX as i128,
            Self::U32 => u32::MAX as i128,
            Self::I32 => i32::MAX as i128,
            Self::U64 => u64::MAX as i128,
            Self::I64 => i64::MAX as i128,
            Self::I128 => i128::MAX,
        }
    }

    /// Returns `true` if the closed interval `[lo, hi]` is completely contained
    /// in this representation's representable range.
    #[must_use]
    pub const fn contains_interval(self, lo: i128, hi: i128) -> bool {
        lo <= hi && lo >= self.min_value() && hi <= self.max_value()
    }

    /// Returns `true` if this representation is signed.
    #[must_use]
    pub const fn is_signed(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::I128
        )
    }
}

impl fmt::Display for IntRepr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.rust_type_name())
    }
}

/// Selects the tightest sound machine integer representation covering the
/// proven closed interval `[lo, hi]`.
///
/// For non-negative intervals (`lo >= 0`), unsigned types are preferred at each
/// bit width (`U8` for `[0, 255]`, `U16`, `U32`, `U64`, then `I128`).
/// For intervals containing negative values (`lo < 0`), signed types are
/// selected (`I8` for `[-128, 127]`, `I16`, `I32`, `I64`, then `I128`).
/// If `lo > hi` (inverted interval), conservatively returns `IntRepr::I128`.
#[must_use]
pub const fn synthesize_int_repr(lo: i128, hi: i128) -> IntRepr {
    if lo > hi {
        return IntRepr::I128;
    }

    if lo >= 0 {
        if hi <= u8::MAX as i128 {
            IntRepr::U8
        } else if hi <= u16::MAX as i128 {
            IntRepr::U16
        } else if hi <= u32::MAX as i128 {
            IntRepr::U32
        } else if hi <= u64::MAX as i128 {
            IntRepr::U64
        } else {
            IntRepr::I128
        }
    } else if lo >= i8::MIN as i128 && hi <= i8::MAX as i128 {
        IntRepr::I8
    } else if lo >= i16::MIN as i128 && hi <= i16::MAX as i128 {
        IntRepr::I16
    } else if lo >= i32::MIN as i128 && hi <= i32::MAX as i128 {
        IntRepr::I32
    } else if lo >= i64::MIN as i128 && hi <= i64::MAX as i128 {
        IntRepr::I64
    } else {
        IntRepr::I128
    }
}

/// Errors produced during representation or wire-tag synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReprSynthError {
    /// A wire tag of `0` was provided (wire tags must be strictly positive).
    ZeroWireTag {
        /// Name of the offending field.
        field: String,
    },
    /// Two fields in the same struct share the same name.
    DuplicateFieldName {
        /// Duplicated field name.
        field: String,
    },
    /// Two fields resolved to the same wire tag (from explicit `#N` annotations
    /// or prior schema lock entries).
    DuplicateWireTag {
        /// The conflicting wire tag.
        tag: u32,
        /// First field claiming `tag`.
        first_field: String,
        /// Second field claiming `tag`.
        second_field: String,
    },
    /// A field's explicit `#N` tag disagrees with its own locked tag in the
    /// prior schema lock.
    PriorLockConflict {
        /// Name of the field with conflicting tags.
        field: String,
        /// Tag recorded in the prior schema lock.
        prior_tag: u32,
        /// Explicit `#N` tag supplied in the current schema.
        explicit_tag: u32,
    },
    /// No unused positive `u32` wire tags remain (`1..=u32::MAX` exhausted).
    WireTagSpaceExhausted {
        /// Field that could not be assigned a tag.
        field: String,
    },
    /// A field declared an inverted integer interval (`lo > hi`).
    InvalidInterval {
        /// Name of the offending field.
        field: String,
        /// Declared lower bound.
        lo: i128,
        /// Declared upper bound.
        hi: i128,
    },
    /// A fixed-layout field declared an invalid alignment (zero or non-power-of-two).
    InvalidAlignment {
        /// Name of the offending field.
        field: String,
        /// Invalid alignment value.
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
            } => write!(
                f,
                "duplicate wire tag #{tag} claimed by both `{first_field}` and `{second_field}`"
            ),
            Self::PriorLockConflict {
                field,
                prior_tag,
                explicit_tag,
            } => write!(
                f,
                "field `{field}` has explicit wire tag #{explicit_tag}, conflicting with prior schema lock #{prior_tag}"
            ),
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
    /// Field identifier.
    pub name: String,
    /// Optional explicit `#N` wire tag pinned by the author.
    pub explicit_tag: Option<u32>,
}

impl WireFieldSpec {
    /// Creates a new wire-tag field specification.
    #[must_use]
    pub fn new(name: impl Into<String>, explicit_tag: Option<u32>) -> Self {
        Self {
            name: name.into(),
            explicit_tag,
        }
    }
}

/// Deterministically synthesizes wire tags for a list of struct fields.
///
/// Rules:
/// - Every explicit `#N` tag is preserved (and must be `>= 1`).
/// - Every field present in `prior_lock` preserves its locked tag (if the same
///   field also has an explicit `#N` tag that differs from the lock, returns
///   [`ReprSynthError::PriorLockConflict`]).
/// - If two active fields resolve to the same tag, returns
///   [`ReprSynthError::DuplicateWireTag`].
/// - Tags belonging to fields that existed in `prior_lock` but were removed are
///   kept reserved against auto-assignment (preventing silent wire-type reuse),
///   while still allowing a renamed field to explicitly pin that tag via `#N`.
/// - Remaining untagged fields are deterministically assigned the lowest unused
///   positive tag (`1, 2, ...`) in declaration order.
pub fn synthesize_wire_tags(
    fields: &[WireFieldSpec],
    prior_lock: Option<&BTreeMap<String, u32>>,
) -> Result<BTreeMap<String, u32>, ReprSynthError> {
    let mut seen_names: BTreeSet<&str> = BTreeSet::new();
    for field in fields {
        if !seen_names.insert(field.name.as_str()) {
            return Err(ReprSynthError::DuplicateFieldName {
                field: field.name.clone(),
            });
        }
    }

    let mut reserved_tags: BTreeSet<u32> = BTreeSet::new();
    if let Some(lock) = prior_lock {
        for &tag in lock.values() {
            if tag > 0 {
                reserved_tags.insert(tag);
            }
        }
    }

    let mut tag_owners: BTreeMap<u32, String> = BTreeMap::new();
    let mut assigned: BTreeMap<String, u32> = BTreeMap::new();

    // Pass 1: resolve all pinned tags (explicit `#N` and prior-lock entries).
    for field in fields {
        let prior_tag = prior_lock.and_then(|lock| lock.get(&field.name).copied());
        let pinned = match (field.explicit_tag, prior_tag) {
            (Some(0), _) | (None, Some(0)) => {
                return Err(ReprSynthError::ZeroWireTag {
                    field: field.name.clone(),
                });
            }
            (Some(explicit), Some(prior)) => {
                if explicit != prior {
                    return Err(ReprSynthError::PriorLockConflict {
                        field: field.name.clone(),
                        prior_tag: prior,
                        explicit_tag: explicit,
                    });
                }
                Some(explicit)
            }
            (Some(explicit), None) => Some(explicit),
            (None, Some(prior)) => Some(prior),
            (None, None) => None,
        };

        if let Some(tag) = pinned {
            if let Some(existing_owner) = tag_owners.get(&tag) {
                return Err(ReprSynthError::DuplicateWireTag {
                    tag,
                    first_field: existing_owner.clone(),
                    second_field: field.name.clone(),
                });
            }
            tag_owners.insert(tag, field.name.clone());
            assigned.insert(field.name.clone(), tag);
            reserved_tags.insert(tag);
        }
    }

    // Pass 2: deterministically assign lowest unused positive tags in declaration order.
    let mut next_tag: u32 = 1;
    for field in fields {
        if assigned.contains_key(&field.name) {
            continue;
        }
        while reserved_tags.contains(&next_tag) {
            next_tag = next_tag.checked_add(1).ok_or_else(|| {
                ReprSynthError::WireTagSpaceExhausted {
                    field: field.name.clone(),
                }
            })?;
        }
        assigned.insert(field.name.clone(), next_tag);
        reserved_tags.insert(next_tag);
        next_tag = next_tag.saturating_add(1);
    }

    Ok(assigned)
}

/// Representation source for a struct field prior to layout synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldKind {
    /// Pure-intent integer field constrained to the proven closed interval `[lo, hi]`.
    IntInterval {
        /// Inclusive lower bound.
        lo: i128,
        /// Inclusive upper bound.
        hi: i128,
    },
    /// Field with an already-known fixed layout (e.g., `bool`, `f64`, or nested struct).
    Fixed {
        /// Exact storage size in bytes.
        size_bytes: usize,
        /// Natural alignment in bytes (must be a non-zero power of two).
        align_bytes: usize,
        /// Canonical Rust type name.
        rust_type_name: String,
    },
}

/// Input specification for a struct field in layout synthesis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructFieldSpec {
    /// Field identifier.
    pub name: String,
    /// Value/layout kind for this field.
    pub kind: FieldKind,
    /// Optional explicit `#N` wire tag.
    pub explicit_tag: Option<u32>,
}

impl StructFieldSpec {
    /// Creates an integer-interval field specification.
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

    /// Creates a fixed-layout field specification.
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
}

/// Synthesized layout metadata for a single struct field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesizedField {
    /// Field identifier.
    pub name: String,
    /// Zero-based index in the original declaration order.
    pub declaration_index: usize,
    /// Assigned deterministic wire tag (`>= 1`).
    pub wire_tag: u32,
    /// Synthesized integer representation, if this was an integer-interval field.
    pub int_repr: Option<IntRepr>,
    /// Canonical Rust type name for code generation.
    pub rust_type_name: String,
    /// Byte offset from the start of the struct.
    pub offset_bytes: usize,
    /// Storage size of the field in bytes.
    pub size_bytes: usize,
    /// Natural alignment of the field in bytes.
    pub align_bytes: usize,
}

/// Complete synthesized struct representation, including zero-padding layout
/// metrics and deterministic wire-tag map.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StructRepr {
    /// Fields in synthesized memory order (natural alignment descending,
    /// declaration order ascending on ties).
    pub fields: Vec<SynthesizedField>,
    /// Deterministic wire-tag assignment keyed by field name.
    pub wire_tags: BTreeMap<String, u32>,
    /// Final struct size in bytes (rounded up to a multiple of `total_align`).
    pub total_size: usize,
    /// Overall struct alignment in bytes.
    pub total_align: usize,
    /// Total internal + tail padding bytes in the synthesized layout.
    pub padding_bytes: usize,
    /// Size of the naive declaration-order all-`i64` layout in bytes.
    pub naive_i64_size: usize,
    /// Bytes saved compared to the naive all-`i64` layout.
    pub saved_bytes_vs_i64_naive: usize,
}

/// Rounds `value` up to the next multiple of `align` (`align >= 1`).
const fn align_up(value: usize, align: usize) -> usize {
    let rem = value % align;
    if rem == 0 {
        value
    } else {
        value.saturating_add(align - rem)
    }
}

/// Computes the naive declaration-order struct size where every integer field
/// that fits in 64 bits is stored as `i64` (8 bytes, align 8), 128-bit integers
/// are stored as `i128` (16 bytes, align 16), and fixed fields keep their
/// declared `(size_bytes, align_bytes)`.
fn compute_naive_i64_size(specs: &[(usize, usize)]) -> usize {
    if specs.is_empty() {
        return 0;
    }
    let mut offset: usize = 0;
    let mut max_align: usize = 1;
    for &(size, align) in specs {
        max_align = max_align.max(align);
        let aligned = align_up(offset, align);
        offset = aligned.saturating_add(size);
    }
    align_up(offset, max_align)
}

/// Synthesizes an optimal, zero-padding natural-alignment struct representation
/// and deterministic wire-tag mapping from pure-intent field specifications.
///
/// Combines:
/// 1. [`synthesize_int_repr`] for each integer-interval field.
/// 2. [`synthesize_wire_tags`] preserving explicit `#N` and `prior_lock` tags.
/// 3. Descending natural-alignment field ordering (preserving declaration order
///    on ties) to minimize internal padding.
/// 4. Exact computation of `total_size`, `total_align`, `padding_bytes`, and
///    `saved_bytes_vs_i64_naive`.
pub fn synthesize_struct_repr(
    fields: &[StructFieldSpec],
    prior_lock: Option<&BTreeMap<String, u32>>,
) -> Result<StructRepr, ReprSynthError> {
    let wire_specs: Vec<WireFieldSpec> = fields
        .iter()
        .map(|f| WireFieldSpec {
            name: f.name.clone(),
            explicit_tag: f.explicit_tag,
        })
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

    let mut naive_dims: Vec<(usize, usize)> = Vec::with_capacity(fields.len());
    let mut synthesized: Vec<SynthesizedField> = Vec::with_capacity(fields.len());

    for (declaration_index, field) in fields.iter().enumerate() {
        let wire_tag = wire_tags.get(&field.name).copied().unwrap_or(0);
        match &field.kind {
            FieldKind::IntInterval { lo, hi } => {
                if lo > hi {
                    return Err(ReprSynthError::InvalidInterval {
                        field: field.name.clone(),
                        lo: *lo,
                        hi: *hi,
                    });
                }
                let repr = synthesize_int_repr(*lo, *hi);
                let naive_repr = if repr == IntRepr::I128 {
                    IntRepr::I128
                } else {
                    IntRepr::I64
                };
                naive_dims.push((naive_repr.size_bytes(), naive_repr.align_bytes()));
                synthesized.push(SynthesizedField {
                    name: field.name.clone(),
                    declaration_index,
                    wire_tag,
                    int_repr: Some(repr),
                    rust_type_name: repr.rust_type_name().to_owned(),
                    offset_bytes: 0,
                    size_bytes: repr.size_bytes(),
                    align_bytes: repr.align_bytes(),
                });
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
                naive_dims.push((*size_bytes, *align_bytes));
                synthesized.push(SynthesizedField {
                    name: field.name.clone(),
                    declaration_index,
                    wire_tag,
                    int_repr: None,
                    rust_type_name: rust_type_name.clone(),
                    offset_bytes: 0,
                    size_bytes: *size_bytes,
                    align_bytes: *align_bytes,
                });
            }
        }
    }

    // Sort by natural alignment descending, preserving declaration order on ties.
    synthesized.sort_by(|a, b| {
        b.align_bytes
            .cmp(&a.align_bytes)
            .then_with(|| a.declaration_index.cmp(&b.declaration_index))
    });

    let mut offset: usize = 0;
    let mut total_align: usize = 1;
    let mut internal_padding: usize = 0;

    for field in &mut synthesized {
        total_align = total_align.max(field.align_bytes);
        let aligned_offset = align_up(offset, field.align_bytes);
        internal_padding = internal_padding.saturating_add(aligned_offset - offset);
        field.offset_bytes = aligned_offset;
        offset = aligned_offset.saturating_add(field.size_bytes);
    }

    let total_size = align_up(offset, total_align);
    let tail_padding = total_size - offset;
    let padding_bytes = internal_padding.saturating_add(tail_padding);
    let naive_i64_size = compute_naive_i64_size(&naive_dims);
    let saved_bytes_vs_i64_naive = naive_i64_size.saturating_sub(total_size);

    Ok(StructRepr {
        fields: synthesized,
        wire_tags,
        total_size,
        total_align,
        padding_bytes,
        naive_i64_size,
        saved_bytes_vs_i64_naive,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn int_repr_narrowing_unsigned_and_signed_boundaries() {
        // Core pure-intent examples
        assert_eq!(synthesize_int_repr(0, 100), IntRepr::U8);
        assert_eq!(synthesize_int_repr(-50, 50), IntRepr::I8);

        // Exact unsigned boundaries
        assert_eq!(synthesize_int_repr(0, 0), IntRepr::U8);
        assert_eq!(synthesize_int_repr(0, 255), IntRepr::U8);
        assert_eq!(synthesize_int_repr(0, 256), IntRepr::U16);
        assert_eq!(synthesize_int_repr(0, i128::from(u16::MAX)), IntRepr::U16);
        assert_eq!(
            synthesize_int_repr(0, i128::from(u16::MAX) + 1),
            IntRepr::U32
        );
        assert_eq!(synthesize_int_repr(0, i128::from(u32::MAX)), IntRepr::U32);
        assert_eq!(
            synthesize_int_repr(0, i128::from(u32::MAX) + 1),
            IntRepr::U64
        );
        assert_eq!(synthesize_int_repr(0, i128::from(u64::MAX)), IntRepr::U64);
        assert_eq!(
            synthesize_int_repr(0, i128::from(u64::MAX) + 1),
            IntRepr::I128
        );

        // Exact signed boundaries
        assert_eq!(synthesize_int_repr(-128, 127), IntRepr::I8);
        assert_eq!(synthesize_int_repr(-128, 128), IntRepr::I16);
        assert_eq!(synthesize_int_repr(-129, 0), IntRepr::I16);
        assert_eq!(synthesize_int_repr(-1, 255), IntRepr::I16);
        assert_eq!(
            synthesize_int_repr(i128::from(i16::MIN), i128::from(i16::MAX)),
            IntRepr::I16
        );
        assert_eq!(
            synthesize_int_repr(i128::from(i16::MIN) - 1, 0),
            IntRepr::I32
        );
        assert_eq!(
            synthesize_int_repr(i128::from(i32::MIN), i128::from(i32::MAX)),
            IntRepr::I32
        );
        assert_eq!(
            synthesize_int_repr(i128::from(i32::MIN) - 1, 0),
            IntRepr::I64
        );
        assert_eq!(
            synthesize_int_repr(i128::from(i64::MIN), i128::from(i64::MAX)),
            IntRepr::I64
        );
        assert_eq!(
            synthesize_int_repr(i128::from(i64::MIN) - 1, 0),
            IntRepr::I128
        );
        assert_eq!(synthesize_int_repr(i128::MIN, i128::MAX), IntRepr::I128);

        // Inverted interval falls back conservatively to I128
        assert_eq!(synthesize_int_repr(10, 5), IntRepr::I128);
    }

    #[test]
    fn int_repr_metadata_and_soundness() {
        let cases = [
            (IntRepr::U8, 1, 1, "u8", false),
            (IntRepr::I8, 1, 1, "i8", true),
            (IntRepr::U16, 2, 2, "u16", false),
            (IntRepr::I16, 2, 2, "i16", true),
            (IntRepr::U32, 4, 4, "u32", false),
            (IntRepr::I32, 4, 4, "i32", true),
            (IntRepr::U64, 8, 8, "u64", false),
            (IntRepr::I64, 8, 8, "i64", true),
            (IntRepr::I128, 16, 16, "i128", true),
        ];

        for (repr, size, align, name, signed) in cases {
            assert_eq!(repr.size_bytes(), size);
            assert_eq!(repr.align_bytes(), align);
            assert_eq!(repr.rust_type_name(), name);
            assert_eq!(repr.to_string(), name);
            assert_eq!(repr.is_signed(), signed);
            assert!(repr.contains_interval(repr.min_value(), repr.max_value()));
            assert_eq!(synthesize_int_repr(repr.min_value(), repr.max_value()), repr);
        }
    }

    #[test]
    fn wire_tags_auto_assign_and_preserve_prior_locks() {
        // Fresh schema with no prior lock: assigns 1, 2, 3 in declaration order.
        let v1_fields = [
            WireFieldSpec::new("age", None),
            WireFieldSpec::new("score", None),
            WireFieldSpec::new("level", None),
        ];
        let v1_tags = synthesize_wire_tags(&v1_fields, None).expect("v1 tags should succeed");
        assert_eq!(v1_tags.get("age"), Some(&1));
        assert_eq!(v1_tags.get("score"), Some(&2));
        assert_eq!(v1_tags.get("level"), Some(&3));

        // Evolved schema: reordered, `score` removed, `rank` added, `years` pinned to #2
        // (manual rename of `score`), plus new untagged `bonus`.
        let v2_fields = [
            WireFieldSpec::new("level", None),
            WireFieldSpec::new("years", Some(2)),
            WireFieldSpec::new("age", None),
            WireFieldSpec::new("bonus", None),
        ];
        let v2_tags =
            synthesize_wire_tags(&v2_fields, Some(&v1_tags)).expect("v2 tags should succeed");
        assert_eq!(v2_tags.get("age"), Some(&1));
        assert_eq!(v2_tags.get("years"), Some(&2));
        assert_eq!(v2_tags.get("level"), Some(&3));
        assert_eq!(v2_tags.get("bonus"), Some(&4));
    }

    #[test]
    fn wire_tags_skip_deleted_prior_lock_tags_for_untagged_fields() {
        let mut prior = BTreeMap::new();
        prior.insert("removed_field".to_owned(), 1);
        prior.insert("kept_field".to_owned(), 2);

        let fields = [
            WireFieldSpec::new("kept_field", None),
            WireFieldSpec::new("new_untagged", None),
        ];
        let tags = synthesize_wire_tags(&fields, Some(&prior)).expect("should succeed");
        assert_eq!(tags.get("kept_field"), Some(&2));
        // Tag #1 remains reserved from the prior lock so wire decoding never confuses types.
        assert_eq!(tags.get("new_untagged"), Some(&3));
    }

    #[test]
    fn wire_tags_fill_lowest_unused_gaps() {
        let fields = [
            WireFieldSpec::new("a", None),
            WireFieldSpec::new("b", Some(3)),
            WireFieldSpec::new("c", None),
            WireFieldSpec::new("d", None),
        ];
        let tags = synthesize_wire_tags(&fields, None).expect("should succeed");
        assert_eq!(tags.get("a"), Some(&1));
        assert_eq!(tags.get("b"), Some(&3));
        assert_eq!(tags.get("c"), Some(&2));
        assert_eq!(tags.get("d"), Some(&4));
    }

    #[test]
    fn wire_tags_reject_duplicates_and_conflicts() {
        // Explicit duplicate
        let dup_explicit = [
            WireFieldSpec::new("x", Some(2)),
            WireFieldSpec::new("y", Some(2)),
        ];
        assert_eq!(
            synthesize_wire_tags(&dup_explicit, None),
            Err(ReprSynthError::DuplicateWireTag {
                tag: 2,
                first_field: "x".to_owned(),
                second_field: "y".to_owned(),
            })
        );

        // Explicit tag collides with another field's prior-lock tag
        let mut prior = BTreeMap::new();
        prior.insert("alpha".to_owned(), 5);
        let dup_with_prior = [
            WireFieldSpec::new("alpha", None),
            WireFieldSpec::new("beta", Some(5)),
        ];
        assert_eq!(
            synthesize_wire_tags(&dup_with_prior, Some(&prior)),
            Err(ReprSynthError::DuplicateWireTag {
                tag: 5,
                first_field: "alpha".to_owned(),
                second_field: "beta".to_owned(),
            })
        );

        // Same field explicit tag conflicts with its own prior-lock tag
        let conflict_self = [WireFieldSpec::new("alpha", Some(9))];
        assert_eq!(
            synthesize_wire_tags(&conflict_self, Some(&prior)),
            Err(ReprSynthError::PriorLockConflict {
                field: "alpha".to_owned(),
                prior_tag: 5,
                explicit_tag: 9,
            })
        );

        // Zero tag rejected
        let zero_tag = [WireFieldSpec::new("z", Some(0))];
        assert_eq!(
            synthesize_wire_tags(&zero_tag, None),
            Err(ReprSynthError::ZeroWireTag {
                field: "z".to_owned(),
            })
        );

        // Duplicate field name rejected
        let dup_name = [
            WireFieldSpec::new("same", None),
            WireFieldSpec::new("same", None),
        ];
        assert_eq!(
            synthesize_wire_tags(&dup_name, None),
            Err(ReprSynthError::DuplicateFieldName {
                field: "same".to_owned(),
            })
        );
    }

    #[test]
    fn struct_repr_zero_padding_and_byte_savings_vs_naive_i64() {
        // Declared in worst-case ascending alignment order:
        // pct (0..=100 -> U8, 1B), delta (-50..=50 -> I8, 1B),
        // port (0..=65535 -> U16, 2B), user_id (0..=1_000_000 -> U32, 4B),
        // timestamp (0..=u64::MAX -> U64, 8B).
        let fields = [
            StructFieldSpec::int_interval("pct", 0, 100, None),
            StructFieldSpec::int_interval("delta", -50, 50, None),
            StructFieldSpec::int_interval("port", 0, 65_535, None),
            StructFieldSpec::int_interval("user_id", 0, 1_000_000, None),
            StructFieldSpec::int_interval("timestamp", 0, i128::from(u64::MAX), None),
        ];

        let layout = synthesize_struct_repr(&fields, None).expect("struct synthesis should succeed");

        // Sorted by alignment descending, preserving declaration order on ties (`pct` before `delta`).
        let order: Vec<(&str, &str, usize, usize)> = layout
            .fields
            .iter()
            .map(|f| {
                (
                    f.name.as_str(),
                    f.rust_type_name.as_str(),
                    f.offset_bytes,
                    f.size_bytes,
                )
            })
            .collect();

        assert_eq!(
            order,
            [
                ("timestamp", "u64", 0, 8),
                ("user_id", "u32", 8, 4),
                ("port", "u16", 12, 2),
                ("pct", "u8", 14, 1),
                ("delta", "i8", 15, 1),
            ]
        );

        assert_eq!(layout.total_size, 16);
        assert_eq!(layout.total_align, 8);
        assert_eq!(layout.padding_bytes, 0);
        // Naive all-I64 layout: 5 fields * 8 bytes = 40 bytes.
        assert_eq!(layout.naive_i64_size, 40);
        assert_eq!(layout.saved_bytes_vs_i64_naive, 24);

        // Wire tags follow original declaration order (1..=5).
        assert_eq!(layout.wire_tags.get("pct"), Some(&1));
        assert_eq!(layout.wire_tags.get("delta"), Some(&2));
        assert_eq!(layout.wire_tags.get("port"), Some(&3));
        assert_eq!(layout.wire_tags.get("user_id"), Some(&4));
        assert_eq!(layout.wire_tags.get("timestamp"), Some(&5));
    }

    #[test]
    fn struct_repr_preserves_declaration_order_on_alignment_ties_and_handles_empty() {
        let empty = synthesize_struct_repr(&[], None).expect("empty struct should succeed");
        assert_eq!(empty.total_size, 0);
        assert_eq!(empty.total_align, 1);
        assert_eq!(empty.padding_bytes, 0);
        assert_eq!(empty.saved_bytes_vs_i64_naive, 0);
        assert!(empty.fields.is_empty());

        let tied = [
            StructFieldSpec::int_interval("a", 0, 10, None),
            StructFieldSpec::fixed("flag", 1, 1, "bool", None),
            StructFieldSpec::int_interval("b", -10, 10, None),
            StructFieldSpec::int_interval("c", 0, 500, None),
        ];
        let layout = synthesize_struct_repr(&tied, None).expect("tied struct should succeed");
        let names: Vec<&str> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        // `c` (align 2) first, then `a`, `flag`, `b` (all align 1) in declaration order.
        assert_eq!(names, ["c", "a", "flag", "b"]);
        // Sizes: 2 + 1 + 1 + 1 = 5, rounded up to align 2 -> 6 bytes (1 byte tail padding).
        assert_eq!(layout.total_size, 6);
        assert_eq!(layout.total_align, 2);
        assert_eq!(layout.padding_bytes, 1);
    }

    #[test]
    fn struct_repr_rejects_invalid_interval_and_alignment() {
        let bad_interval = [StructFieldSpec::int_interval("broken", 50, 10, None)];
        assert_eq!(
            synthesize_struct_repr(&bad_interval, None),
            Err(ReprSynthError::InvalidInterval {
                field: "broken".to_owned(),
                lo: 50,
                hi: 10,
            })
        );

        let bad_align = [StructFieldSpec::fixed("weird", 3, 3, "[u8; 3]", None)];
        assert_eq!(
            synthesize_struct_repr(&bad_align, None),
            Err(ReprSynthError::InvalidAlignment {
                field: "weird".to_owned(),
                align_bytes: 3,
            })
        );
    }
}
