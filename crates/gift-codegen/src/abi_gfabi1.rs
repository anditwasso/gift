// SPDX-License-Identifier: MPL-2.0
//! `GFABI1` stable memory layout engine (no reordering, no niche compression, `ZERO-PAD-INVARIANT`,
//! 24-byte `Outcome4`, 1-byte ZST sentinel, primitive scalars `U8..U128`/`I8..I128`/`F32`/`F64`,
//! fixed arrays `[T; N]`, borrowed slices `&[T]`, tagged payload enums, and `VWT_v1`/`PWT_v1`
//! dynamic-boundary descriptors).

/// Primitive scalar types supported directly by `GFABI1`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Gfabi1Scalar {
    /// Unsigned 8-bit integer (`1B`, align `1`).
    U8,
    /// Unsigned 16-bit integer (`2B`, align `2`).
    U16,
    /// Unsigned 32-bit integer (`4B`, align `4`).
    U32,
    /// Unsigned 64-bit integer (`8B`, align `8`).
    U64,
    /// Unsigned 128-bit integer (`16B`, align `16`).
    U128,
    /// Signed 8-bit integer (`1B`, align `1`).
    I8,
    /// Signed 16-bit integer (`2B`, align `2`).
    I16,
    /// Signed 32-bit integer (`4B`, align `4`).
    I32,
    /// Signed 64-bit integer (`8B`, align `8`).
    I64,
    /// Signed 128-bit integer (`16B`, align `16`).
    I128,
    /// IEEE 754-2019 binary32 float (`4B`, align `4`).
    F32,
    /// IEEE 754-2019 binary64 float (`8B`, align `8`).
    F64,
    /// Boolean scalar (`1B`, align `1`, values `0` or `1`).
    Bool,
    /// Unit zero-sized type (`1B` `0x00` sentinel across `GFABI1`).
    Unit,
}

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

/// Variant specification for a `GFABI1` tagged payload enum (no niche compression).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbiEnumVariant {
    pub tag: u32,
    pub name: String,
    pub payload: Option<Gfabi1Layout>,
}

/// Computed `GFABI1` layout for a tagged payload enum with per-variant zero-pad ranges.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfabi1EnumLayout {
    pub tag_size: u32,
    pub payload_offset: u32,
    pub total_size: u32,
    pub align: u32,
    /// Optional alignment gap `[tag_size, payload_offset)` between discriminant and payload.
    pub header_pad_range: Option<(u32, u32)>,
    /// Per-variant `(tag, zero_pad_ranges)` covering header, inner payload, and union tail gaps.
    pub variant_zero_pad_ranges: Vec<(u32, Vec<(u32, u32)>)>,
}

/// Fail-closed violation detected while checking or establishing `ZERO-PAD-INVARIANT`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZeroPadViolation {
    /// Provided byte buffer is shorter than `total_size`.
    BufferTooShort { expected: u32, actual: usize },
    /// A padding byte required to be `0x00` contained a non-zero value.
    NonZeroPadByte { offset: u32, value: u8 },
    /// Enum discriminant tag did not match any declared variant in the layout.
    UnknownVariantTag { tag: u32 },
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

/// Returns the canonical `GFABI1` layout for a primitive scalar (`U8..U128`, `I8..I128`,
/// `F32`, `F64`, `Bool`, or `Unit`).
#[must_use]
pub fn scalar_layout(scalar: Gfabi1Scalar) -> Gfabi1Layout {
    let (size, align, is_zst_sentinel) = match scalar {
        Gfabi1Scalar::U8 | Gfabi1Scalar::I8 | Gfabi1Scalar::Bool => (1, 1, false),
        Gfabi1Scalar::U16 | Gfabi1Scalar::I16 => (2, 2, false),
        Gfabi1Scalar::U32 | Gfabi1Scalar::I32 | Gfabi1Scalar::F32 => (4, 4, false),
        Gfabi1Scalar::U64 | Gfabi1Scalar::I64 | Gfabi1Scalar::F64 => (8, 8, false),
        Gfabi1Scalar::U128 | Gfabi1Scalar::I128 => (16, 16, false),
        Gfabi1Scalar::Unit => (1, 1, true),
    };
    Gfabi1Layout {
        total_size: size,
        align,
        field_offsets: Vec::new(),
        zero_pad_ranges: if is_zst_sentinel {
            vec![(0, 1)]
        } else {
            Vec::new()
        },
        is_zst_sentinel,
    }
}

/// Constructs an [`AbiField`] from a named [`Gfabi1Scalar`].
#[must_use]
pub fn scalar_field(name: impl Into<String>, scalar: Gfabi1Scalar) -> AbiField {
    let layout = scalar_layout(scalar);
    AbiField {
        name: name.into(),
        size: if layout.is_zst_sentinel {
            0
        } else {
            layout.total_size
        },
        align: layout.align,
        is_zst: layout.is_zst_sentinel,
    }
}

/// Computes `GFABI1` struct layout strictly in declaration order (zero reordering,
/// zero niche compression, explicit `ZERO-PAD-INVARIANT` padding ranges).
#[must_use]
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

/// Computes the canonical `GFABI1` layout for a fixed-size array `[T; len]`.
///
/// Returns `None` if stride alignment or `stride * len` overflows `u32`. Zero-length arrays
/// or arrays of ZST sentinels lower to the 1-byte `0x00` sentinel.
#[must_use]
pub fn compute_array_layout(elem: &Gfabi1Layout, len: u32) -> Option<Gfabi1Layout> {
    if len == 0 || elem.is_zst_sentinel || elem.total_size == 0 {
        return Some(Gfabi1Layout {
            total_size: 1,
            align: 1,
            field_offsets: Vec::new(),
            zero_pad_ranges: vec![(0, 1)],
            is_zst_sentinel: true,
        });
    }

    let align = elem.align.max(1);
    let stride = align_up_checked(elem.total_size, align)?;
    let total_size = stride.checked_mul(len)?;
    let mut zero_pad_ranges = Vec::new();

    for idx in 0..len {
        let base = idx.checked_mul(stride)?;
        for &(pad_start, pad_end) in &elem.zero_pad_ranges {
            zero_pad_ranges.push((base.checked_add(pad_start)?, base.checked_add(pad_end)?));
        }
        if stride > elem.total_size {
            zero_pad_ranges.push((
                base.checked_add(elem.total_size)?,
                base.checked_add(stride)?,
            ));
        }
    }

    Some(Gfabi1Layout {
        total_size,
        align,
        field_offsets: Vec::new(),
        zero_pad_ranges,
        is_zst_sentinel: false,
    })
}

/// Returns the canonical 16-byte `GFABI1` fat-pointer layout for borrowed slices `&[T]`
/// (`ptr: u64` at offset `0`, `len: u64` at offset `8`, zero padding).
#[must_use]
pub fn slice_fat_ptr_layout() -> Gfabi1Layout {
    compute_struct_layout(&[
        scalar_field("ptr", Gfabi1Scalar::U64),
        scalar_field("len", Gfabi1Scalar::U64),
    ])
}

/// Computes the canonical `GFABI1` layout for a tagged payload enum without niche compression.
///
/// `tag_size` MUST be `1`, `2`, `4`, or `8` bytes and `variants` MUST be non-empty with unique
/// discriminant tags. Returns `None` on invalid `tag_size`, empty/duplicate tags, or overflow.
#[must_use]
pub fn compute_enum_layout(tag_size: u32, variants: &[AbiEnumVariant]) -> Option<Gfabi1EnumLayout> {
    if !matches!(tag_size, 1 | 2 | 4 | 8) || variants.is_empty() {
        return None;
    }
    for (i, v) in variants.iter().enumerate() {
        if variants.iter().skip(i + 1).any(|o| o.tag == v.tag) {
            return None;
        }
    }

    let mut max_payload_align = 1u32;
    let mut max_payload_size = 0u32;
    for v in variants {
        if let Some(ref payload) = v.payload {
            let eff_size = if payload.is_zst_sentinel {
                0
            } else {
                payload.total_size
            };
            max_payload_align = max_payload_align.max(payload.align.max(1));
            max_payload_size = max_payload_size.max(eff_size);
        }
    }

    let align = tag_size.max(max_payload_align);
    let payload_offset = align_up_checked(tag_size, max_payload_align)?;
    let header_pad_range = (payload_offset > tag_size).then_some((tag_size, payload_offset));
    let raw_end = payload_offset.checked_add(max_payload_size)?;
    let total_size = align_up_checked(raw_end, align)?;

    let mut variant_zero_pad_ranges = Vec::with_capacity(variants.len());
    for v in variants {
        let mut pads = Vec::new();
        if let Some(hdr_pad) = header_pad_range {
            pads.push(hdr_pad);
        }
        match &v.payload {
            Some(payload) if !payload.is_zst_sentinel && payload.total_size > 0 => {
                for &(ps, pe) in &payload.zero_pad_ranges {
                    pads.push((
                        payload_offset.checked_add(ps)?,
                        payload_offset.checked_add(pe)?,
                    ));
                }
                let payload_end = payload_offset.checked_add(payload.total_size)?;
                if total_size > payload_end {
                    pads.push((payload_end, total_size));
                }
            }
            _ => {
                if total_size > payload_offset {
                    pads.push((payload_offset, total_size));
                }
            }
        }
        variant_zero_pad_ranges.push((v.tag, pads));
    }

    Some(Gfabi1EnumLayout {
        tag_size,
        payload_offset,
        total_size,
        align,
        header_pad_range,
        variant_zero_pad_ranges,
    })
}

/// Verifies `ZERO-PAD-INVARIANT` for a `GFABI1` struct, scalar, array, or slice byte buffer.
///
/// # Errors
///
/// Returns [`ZeroPadViolation::BufferTooShort`] if `bytes.len() < layout.total_size`, or
/// [`ZeroPadViolation::NonZeroPadByte`] if any byte inside `layout.zero_pad_ranges` is non-zero.
pub fn verify_zero_pad_invariant(
    layout: &Gfabi1Layout,
    bytes: &[u8],
) -> Result<(), ZeroPadViolation> {
    verify_pad_ranges(layout.total_size, &layout.zero_pad_ranges, bytes)
}

/// Verifies `ZERO-PAD-INVARIANT` for a tagged payload enum byte buffer under active `tag`.
///
/// # Errors
///
/// Returns [`ZeroPadViolation::BufferTooShort`] if `bytes.len() < layout.total_size`,
/// [`ZeroPadViolation::UnknownVariantTag`] if `tag` is not declared in `layout`, or
/// [`ZeroPadViolation::NonZeroPadByte`] if any required padding byte is non-zero.
pub fn verify_enum_zero_pad_invariant(
    layout: &Gfabi1EnumLayout,
    tag: u32,
    bytes: &[u8],
) -> Result<(), ZeroPadViolation> {
    let Some((_, pads)) = layout
        .variant_zero_pad_ranges
        .iter()
        .find(|(t, _)| *t == tag)
    else {
        return Err(ZeroPadViolation::UnknownVariantTag { tag });
    };
    verify_pad_ranges(layout.total_size, pads, bytes)
}

/// Zero-fills every padding byte declared in `layout.zero_pad_ranges` to establish
/// `ZERO-PAD-INVARIANT` prior to crossing a `GFABI1` boundary.
///
/// # Errors
///
/// Returns [`ZeroPadViolation::BufferTooShort`] if `bytes.len() < layout.total_size`.
pub fn zero_fill_pad_bytes(
    layout: &Gfabi1Layout,
    bytes: &mut [u8],
) -> Result<(), ZeroPadViolation> {
    let expected = layout.total_size as usize;
    if bytes.len() < expected {
        return Err(ZeroPadViolation::BufferTooShort {
            expected: layout.total_size,
            actual: bytes.len(),
        });
    }
    for &(start, end) in &layout.zero_pad_ranges {
        if let Some(slice) = bytes.get_mut(start as usize..end as usize) {
            slice.fill(0);
        }
    }
    Ok(())
}

/// Returns the canonical 24-byte `Outcome4` layout (`tag: u8` + 7B zero pad + 16B payload union).
#[must_use]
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

/// Builds a `VWT_v1` witness descriptor for a layout (emitting a no-op ZST witness when applicable).
#[must_use]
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

fn verify_pad_ranges(
    total_size: u32,
    pad_ranges: &[(u32, u32)],
    bytes: &[u8],
) -> Result<(), ZeroPadViolation> {
    if bytes.len() < total_size as usize {
        return Err(ZeroPadViolation::BufferTooShort {
            expected: total_size,
            actual: bytes.len(),
        });
    }
    for &(start, end) in pad_ranges {
        for offset in start..end {
            if let Some(&value) = bytes.get(offset as usize)
                && value != 0
            {
                return Err(ZeroPadViolation::NonZeroPadByte { offset, value });
            }
        }
    }
    Ok(())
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

#[inline]
const fn align_up_checked(offset: u32, align: u32) -> Option<u32> {
    let rem = offset % align;
    if rem == 0 {
        Some(offset)
    } else {
        offset.checked_add(align - rem)
    }
}

#[cfg(test)]
#[path = "abi_gfabi1_tests.rs"]
mod tests;
