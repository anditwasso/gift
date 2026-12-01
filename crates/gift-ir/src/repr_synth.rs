//! Pure-Intent Representation Synthesizer: sound integer bit-width narrowing,
//! deterministic wire-tag synthesis, and zero-padding natural-alignment struct layouts.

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

    #[must_use]
    pub const fn size_bytes(self) -> usize {
        Self::META[self as usize].0
    }
    #[must_use]
    pub const fn align_bytes(self) -> usize {
        self.size_bytes()
    }
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        Self::META[self as usize].1
    }
    #[must_use]
    pub const fn min_value(self) -> i128 {
        Self::META[self as usize].2
    }
    #[must_use]
    pub const fn max_value(self) -> i128 {
        Self::META[self as usize].3
    }
    #[must_use]
    pub const fn is_signed(self) -> bool {
        Self::META[self as usize].4
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    fn wf(name: &str, tag: Option<u32>) -> WireFieldSpec {
        WireFieldSpec::new(name, tag)
    }

    #[test]
    fn int_repr_narrowing_unsigned_and_signed_boundaries() {
        let cases = [
            (0, 100, IntRepr::U8),
            (-50, 50, IntRepr::I8),
            (0, 0, IntRepr::U8),
            (0, 255, IntRepr::U8),
            (0, 256, IntRepr::U16),
            (0, i128::from(u16::MAX), IntRepr::U16),
            (0, i128::from(u16::MAX) + 1, IntRepr::U32),
            (0, i128::from(u32::MAX), IntRepr::U32),
            (0, i128::from(u32::MAX) + 1, IntRepr::U64),
            (0, i128::from(u64::MAX), IntRepr::U64),
            (0, i128::from(u64::MAX) + 1, IntRepr::I128),
            (-128, 127, IntRepr::I8),
            (-128, 128, IntRepr::I16),
            (-129, 0, IntRepr::I16),
            (-1, 255, IntRepr::I16),
            (i128::from(i16::MIN), i128::from(i16::MAX), IntRepr::I16),
            (i128::from(i16::MIN) - 1, 0, IntRepr::I32),
            (i128::from(i32::MIN), i128::from(i32::MAX), IntRepr::I32),
            (i128::from(i32::MIN) - 1, 0, IntRepr::I64),
            (i128::from(i64::MIN), i128::from(i64::MAX), IntRepr::I64),
            (i128::from(i64::MIN) - 1, 0, IntRepr::I128),
            (i128::MIN, i128::MAX, IntRepr::I128),
            (10, 5, IntRepr::I128),
        ];
        for (lo, hi, expected) in cases {
            assert_eq!(synthesize_int_repr(lo, hi), expected);
        }
    }

    #[test]
    fn int_repr_metadata_and_soundness() {
        for (repr, sz, name, signed) in [
            (IntRepr::U8, 1, "u8", false),
            (IntRepr::I8, 1, "i8", true),
            (IntRepr::U16, 2, "u16", false),
            (IntRepr::I16, 2, "i16", true),
            (IntRepr::U32, 4, "u32", false),
            (IntRepr::I32, 4, "i32", true),
            (IntRepr::U64, 8, "u64", false),
            (IntRepr::I64, 8, "i64", true),
            (IntRepr::I128, 16, "i128", true),
        ] {
            assert_eq!(
                (
                    repr.size_bytes(),
                    repr.align_bytes(),
                    repr.rust_type_name(),
                    repr.is_signed()
                ),
                (sz, sz, name, signed)
            );
            assert_eq!(repr.to_string(), name);
            assert!(repr.contains_interval(repr.min_value(), repr.max_value()));
            assert_eq!(
                synthesize_int_repr(repr.min_value(), repr.max_value()),
                repr
            );
        }
    }

    #[test]
    fn wire_tags_auto_assign_and_preserve_prior_locks() {
        let v1 = synthesize_wire_tags(
            &[wf("age", None), wf("score", None), wf("level", None)],
            None,
        )
        .expect("v1");
        assert_eq!(
            v1,
            BTreeMap::from([("age".into(), 1), ("score".into(), 2), ("level".into(), 3)])
        );
        let v2 = synthesize_wire_tags(
            &[
                wf("level", None),
                wf("years", Some(2)),
                wf("age", None),
                wf("bonus", None),
            ],
            Some(&v1),
        )
        .expect("v2");
        assert_eq!(
            v2,
            BTreeMap::from([
                ("age".into(), 1),
                ("years".into(), 2),
                ("level".into(), 3),
                ("bonus".into(), 4)
            ])
        );
    }

    #[test]
    fn wire_tags_skip_deleted_prior_lock_tags_for_untagged_fields() {
        let prior = BTreeMap::from([("removed_field".into(), 1), ("kept_field".into(), 2)]);
        let tags = synthesize_wire_tags(
            &[wf("kept_field", None), wf("new_untagged", None)],
            Some(&prior),
        )
        .expect("ok");
        assert_eq!(
            (tags.get("kept_field"), tags.get("new_untagged")),
            (Some(&2), Some(&3))
        );
    }

    #[test]
    fn wire_tags_fill_lowest_unused_gaps() {
        let tags = synthesize_wire_tags(
            &[
                wf("a", None),
                wf("b", Some(3)),
                wf("c", None),
                wf("d", None),
            ],
            None,
        )
        .expect("ok");
        assert_eq!(
            tags,
            BTreeMap::from([
                ("a".into(), 1),
                ("b".into(), 3),
                ("c".into(), 2),
                ("d".into(), 4)
            ])
        );
    }

    #[test]
    fn wire_tags_reject_duplicates_and_conflicts() {
        let prior = BTreeMap::from([("alpha".into(), 5)]);
        assert_eq!(
            synthesize_wire_tags(&[wf("x", Some(2)), wf("y", Some(2))], None),
            Err(ReprSynthError::DuplicateWireTag {
                tag: 2,
                first_field: "x".into(),
                second_field: "y".into()
            })
        );
        assert_eq!(
            synthesize_wire_tags(&[wf("alpha", None), wf("beta", Some(5))], Some(&prior)),
            Err(ReprSynthError::DuplicateWireTag {
                tag: 5,
                first_field: "alpha".into(),
                second_field: "beta".into()
            })
        );
        assert_eq!(
            synthesize_wire_tags(&[wf("alpha", Some(9))], Some(&prior)),
            Err(ReprSynthError::PriorLockConflict {
                field: "alpha".into(),
                prior_tag: 5,
                explicit_tag: 9
            })
        );
        assert_eq!(
            synthesize_wire_tags(&[wf("z", Some(0))], None),
            Err(ReprSynthError::ZeroWireTag { field: "z".into() })
        );
        assert_eq!(
            synthesize_wire_tags(&[wf("same", None), wf("same", None)], None),
            Err(ReprSynthError::DuplicateFieldName {
                field: "same".into()
            })
        );
    }

    #[test]
    fn struct_repr_zero_padding_and_byte_savings_vs_naive_i64() {
        let fields = [
            StructFieldSpec::int_interval("pct", 0, 100, None),
            StructFieldSpec::int_interval("delta", -50, 50, None),
            StructFieldSpec::int_interval("port", 0, 65_535, None),
            StructFieldSpec::int_interval("user_id", 0, 1_000_000, None),
            StructFieldSpec::int_interval("timestamp", 0, i128::from(u64::MAX), None),
        ];
        let layout = synthesize_struct_repr(&fields, None).expect("struct synthesis");
        let order: Vec<_> = layout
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
                ("delta", "i8", 15, 1)
            ]
        );
        assert_eq!(
            (
                layout.total_size,
                layout.total_align,
                layout.padding_bytes,
                layout.naive_i64_size,
                layout.saved_bytes_vs_i64_naive
            ),
            (16, 8, 0, 40, 24)
        );
        assert_eq!(
            layout.wire_tags,
            BTreeMap::from([
                ("pct".into(), 1),
                ("delta".into(), 2),
                ("port".into(), 3),
                ("user_id".into(), 4),
                ("timestamp".into(), 5)
            ])
        );
    }

    #[test]
    fn struct_repr_preserves_declaration_order_on_alignment_ties_and_handles_empty() {
        let empty = synthesize_struct_repr(&[], None).expect("empty");
        assert_eq!(
            (
                empty.total_size,
                empty.total_align,
                empty.padding_bytes,
                empty.saved_bytes_vs_i64_naive
            ),
            (0, 1, 0, 0)
        );
        assert!(empty.fields.is_empty());

        let tied = [
            StructFieldSpec::int_interval("a", 0, 10, None),
            StructFieldSpec::fixed("flag", 1, 1, "bool", None),
            StructFieldSpec::int_interval("b", -10, 10, None),
            StructFieldSpec::int_interval("c", 0, 500, None),
        ];
        let layout = synthesize_struct_repr(&tied, None).expect("tied");
        let names: Vec<_> = layout.fields.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["c", "a", "flag", "b"]);
        assert_eq!(
            (layout.total_size, layout.total_align, layout.padding_bytes),
            (6, 2, 1)
        );
    }

    #[test]
    fn struct_repr_rejects_invalid_interval_and_alignment() {
        assert_eq!(
            synthesize_struct_repr(
                &[StructFieldSpec::int_interval("broken", 50, 10, None)],
                None
            ),
            Err(ReprSynthError::InvalidInterval {
                field: "broken".into(),
                lo: 50,
                hi: 10
            })
        );
        assert_eq!(
            synthesize_struct_repr(
                &[StructFieldSpec::fixed("weird", 3, 3, "[u8; 3]", None)],
                None
            ),
            Err(ReprSynthError::InvalidAlignment {
                field: "weird".into(),
                align_bytes: 3
            })
        );
    }
}
