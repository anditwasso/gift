//! `GFABI1` stable memory layout engine (no reordering, no niche compression, `ZERO-PAD-INVARIANT`,
//! 24-byte `Outcome4`, 1-byte ZST sentinel, and `VWT_v1`/`PWT_v1` dynamic-boundary descriptors).

/// Field specification for `GFABI1` struct layout computation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiField {
    pub name: String,
    pub size: u32,
    pub align: u32,
    pub is_zst: bool,
}

/// Computed `GFABI1` layout preserving declaration order with explicit padding ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfabi1Layout {
    pub total_size: u32,
    pub align: u32,
    pub field_offsets: Vec<(String, u32)>,
    /// Byte ranges `[start, end)` that MUST be zero-initialized (`ZERO-PAD-INVARIANT`).
    pub zero_pad_ranges: Vec<(u32, u32)>,
    pub is_zst_sentinel: bool,
}

/// Value Witness Table descriptor (`VWT_v1`) for dynamic `.so`/`.dll` ABI boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VwtDescriptor {
    pub type_name: String,
    pub size: u32,
    pub align: u32,
    pub is_noop_zst: bool,
    pub drop_fn_sym: Option<String>,
    pub clone_fn_sym: Option<String>,
}

/// Protocol/Port Witness Table descriptor (`PWT_v1`) for evidence passing across dynamic boundaries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PwtDescriptor {
    pub port_name: String,
    pub impl_type: String,
    pub method_syms: Vec<String>,
}

/// Compute `GFABI1` layout strictly in declaration order (zero reordering, zero niche compression).
pub fn compute_struct_layout(fields: &[AbiField]) -> Gfabi1Layout {
    if fields.is_empty() || fields.iter().all(|f| f.is_zst || f.size == 0) {
        // ZST 1-byte sentinel rule in GFABI1
        return Gfabi1Layout {
            total_size: 1,
            align: 1,
            field_offsets: fields.iter().map(|f| (f.name.clone(), 0)).collect(),
            zero_pad_ranges: vec![(0, 1)],
            is_zst_sentinel: true,
        };
    }

    let mut offset = 0u32;
    let mut max_align = 1u32;
    let mut field_offsets = Vec::with_capacity(fields.len());
    let mut zero_pad_ranges = Vec::new();

    for f in fields {
        let align = f.align.max(1);
        max_align = max_align.max(align);
        let aligned = align_up(offset, align);
        if aligned > offset {
            zero_pad_ranges.push((offset, aligned));
        }
        field_offsets.push((f.name.clone(), aligned));
        let eff_size = if f.is_zst { 0 } else { f.size };
        offset = aligned + eff_size;
    }

    let total_size = align_up(offset, max_align);
    if total_size > offset {
        zero_pad_ranges.push((offset, total_size));
    }

    Gfabi1Layout {
        total_size,
        align: max_align,
        field_offsets,
        zero_pad_ranges,
        is_zst_sentinel: false,
    }
}

/// Canonical 24-byte `Outcome4` layout (`tag: u8` + 7B zero pad + 16B payload union).
pub fn outcome4_canonical_layout() -> Gfabi1Layout {
    compute_struct_layout(&[
        AbiField {
            name: "tag".to_string(),
            size: 1,
            align: 1,
            is_zst: false,
        },
        AbiField {
            name: "payload_lo".to_string(),
            size: 8,
            align: 8,
            is_zst: false,
        },
        AbiField {
            name: "payload_hi".to_string(),
            size: 8,
            align: 8,
            is_zst: false,
        },
    ])
}

/// Build a `VWT_v1` witness descriptor for a layout (emitting no-op ZST witness when applicable).
pub fn build_vwt(type_name: impl Into<String>, layout: &Gfabi1Layout) -> VwtDescriptor {
    let name = type_name.into();
    if layout.is_zst_sentinel {
        VwtDescriptor {
            type_name: name,
            size: 1,
            align: 1,
            is_noop_zst: true,
            drop_fn_sym: None,
            clone_fn_sym: None,
        }
    } else {
        VwtDescriptor {
            drop_fn_sym: Some(format!("__gift_vwt_drop_{name}")),
            clone_fn_sym: Some(format!("__gift_vwt_clone_{name}")),
            type_name: name,
            size: layout.total_size,
            align: layout.align,
            is_noop_zst: false,
        }
    }
}

#[inline]
const fn align_up(offset: u32, align: u32) -> u32 {
    let rem = offset % align;
    if rem == 0 {
        offset
    } else {
        offset + (align - rem)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome4_is_exact_24_bytes_with_zero_pad() {
        let layout = outcome4_canonical_layout();
        assert_eq!(layout.total_size, 24);
        assert_eq!(layout.align, 8);
        assert_eq!(layout.zero_pad_ranges, vec![(1, 8)]);
    }

    #[test]
    fn zst_gets_one_byte_sentinel_and_noop_vwt() {
        let layout = compute_struct_layout(&[]);
        assert_eq!(layout.total_size, 1);
        assert!(layout.is_zst_sentinel);
        let vwt = build_vwt("UnitToken", &layout);
        assert!(vwt.is_noop_zst);
        assert!(vwt.drop_fn_sym.is_none());
    }

    #[test]
    fn no_field_reordering_preserves_declaration_order() {
        let layout = compute_struct_layout(&[
            AbiField {
                name: "a".into(),
                size: 1,
                align: 1,
                is_zst: false,
            },
            AbiField {
                name: "b".into(),
                size: 8,
                align: 8,
                is_zst: false,
            },
            AbiField {
                name: "c".into(),
                size: 1,
                align: 1,
                is_zst: false,
            },
        ]);
        assert_eq!(
            layout.field_offsets,
            vec![("a".into(), 0), ("b".into(), 8), ("c".into(), 16)]
        );
        assert_eq!(layout.total_size, 24);
        assert_eq!(layout.zero_pad_ranges, vec![(1, 8), (17, 24)]);
    }
}
