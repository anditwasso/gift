// SPDX-License-Identifier: MPL-2.0
//! Canonical multi-type algebra and ABI layout engine (`gift-ir`).
//!
//! Escapes the `I64`-only scalar universe by providing a zero-dependency,
//! `#![forbid(unsafe_code)]` representation of Gift Core v1.0 value types
//! (`I64`, `U8`, `Bool`, `F64Total`, `ByteSlice`, `StrUtf8`, `FixedArray`,
//! `Struct`, `Outcome4`, and generic parameters/instantiations) together with
//! deterministic `GFABI1`-compatible size, alignment, ABI class, and Zone A
//! legality predicates.

/// Target-independent ABI passing classification for [`GiftTy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AbiClass {
    /// 64-bit integer scalar passed in a single general-purpose register.
    ScalarI64,
    /// 8-bit unsigned/boolean scalar passed in a single general-purpose register.
    ScalarU8,
    /// 64-bit IEEE-754 total-order float scalar passed in a floating-point register.
    ScalarF64,
    /// 16-byte fat pointer (`{ ptr, len }`) passed across two 64-bit GPRs.
    FatPtr2x64,
    /// Composite or multi-word aggregate passed via stack / `sret` or multi-register ABI.
    Aggregate,
}

/// Concrete byte size, alignment, and ABI passing class for a [`GiftTy`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TypeLayout {
    /// Total size in bytes (padded to a multiple of `align_bytes`).
    pub size_bytes: u32,
    /// Minimum alignment requirement in bytes (always `>= 1`).
    pub align_bytes: u32,
    /// Target-independent ABI classification.
    pub abi_class: AbiClass,
}

impl TypeLayout {
    /// Stride between consecutive elements of this type in an array.
    #[must_use]
    pub const fn stride_bytes(self) -> u32 {
        align_up(self.size_bytes, self.align_bytes)
    }
}

/// Canonical Gift Core v1.0 type algebra.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum GiftTy {
    /// 64-bit signed integer (`I64`).
    I64,
    /// 8-bit unsigned integer (`U8`).
    U8,
    /// 1-byte boolean (`Bool`).
    Bool,
    /// 64-bit IEEE-754 binary64 with canonical quiet NaN and `totalOrder`.
    F64Total,
    /// 16-byte read-only borrowed byte slice (`&[u8]` -> `{ ptr, len }`).
    ByteSlice,
    /// 16-byte validated UTF-8 string slice (`Str` -> `{ ptr, len }`).
    StrUtf8,
    /// Inline fixed-length array (`[T; N]`).
    FixedArray {
        /// Element type.
        elem: Box<GiftTy>,
        /// Compile-time element count.
        len: u32,
    },
    /// Nominal product struct laid out in declaration order (`GFABI1` stable).
    Struct {
        /// Canonical type name.
        name: String,
        /// Ordered `(field_name, field_type)` pairs.
        fields: Vec<(String, GiftTy)>,
    },
    /// Four-way outcome semilattice (`OK | FAIL | CANCEL | HALT`).
    Outcome4 {
        /// Payload type for the `OK` variant.
        ok: Box<GiftTy>,
        /// Payload type for the `FAIL` variant.
        err: Box<GiftTy>,
    },
    /// Uninstantiated generic type parameter (e.g., `T`, `E`).
    GenericParam(String),
    /// Applied generic type constructor (e.g., `Vec<T>`, `Slice<T>`, `Option<T>`, `Result<T, E>`).
    GenericInst {
        /// Base generic constructor name.
        base: String,
        /// Concrete type arguments.
        args: Vec<GiftTy>,
    },
}

impl GiftTy {
    /// Computes the deterministic `GFABI1`-compatible [`TypeLayout`] for this type.
    #[must_use]
    pub fn layout(&self) -> TypeLayout {
        match self {
            Self::I64 => TypeLayout {
                size_bytes: 8,
                align_bytes: 8,
                abi_class: AbiClass::ScalarI64,
            },
            Self::U8 | Self::Bool => TypeLayout {
                size_bytes: 1,
                align_bytes: 1,
                abi_class: AbiClass::ScalarU8,
            },
            Self::F64Total => TypeLayout {
                size_bytes: 8,
                align_bytes: 8,
                abi_class: AbiClass::ScalarF64,
            },
            Self::ByteSlice | Self::StrUtf8 => TypeLayout {
                size_bytes: 16,
                align_bytes: 8,
                abi_class: AbiClass::FatPtr2x64,
            },
            Self::FixedArray { elem, len } => {
                let elem_layout = elem.layout();
                let align = normalize_align(elem_layout.align_bytes);
                let stride = elem_layout.stride_bytes();
                TypeLayout {
                    size_bytes: stride.saturating_mul(*len),
                    align_bytes: align,
                    abi_class: AbiClass::Aggregate,
                }
            }
            Self::Struct { fields, .. } => {
                let mut offset = 0u32;
                let mut max_align = 1u32;
                for (_, field_ty) in fields {
                    let fl = field_ty.layout();
                    let fa = normalize_align(fl.align_bytes);
                    offset = align_up(offset, fa).saturating_add(fl.size_bytes);
                    if fa > max_align {
                        max_align = fa;
                    }
                }
                TypeLayout {
                    size_bytes: align_up(offset, max_align),
                    align_bytes: max_align,
                    abi_class: AbiClass::Aggregate,
                }
            }
            Self::Outcome4 { ok, err } => outcome4_layout(ok, err),
            Self::GenericParam(_) => TypeLayout {
                size_bytes: 0,
                align_bytes: 1,
                abi_class: AbiClass::Aggregate,
            },
            Self::GenericInst { base, args } => generic_inst_layout(base, args),
        }
    }

    /// Returns `true` if this type is concrete and legal in Zone A (core decision logic).
    ///
    /// Uninstantiated [`GiftTy::GenericParam`] values and Zone B/C-only host/FFI
    /// capability handles (`Ptr`, `PtrInt`, `Atomic`, `Untrusted`, etc.) return `false`.
    #[must_use]
    pub fn is_zone_a_legal(&self) -> bool {
        match self {
            Self::I64
            | Self::U8
            | Self::Bool
            | Self::F64Total
            | Self::ByteSlice
            | Self::StrUtf8 => true,
            Self::FixedArray { elem, .. } => elem.is_zone_a_legal(),
            Self::Struct { fields, .. } => fields.iter().all(|(_, ty)| ty.is_zone_a_legal()),
            Self::Outcome4 { ok, err } => ok.is_zone_a_legal() && err.is_zone_a_legal(),
            Self::GenericParam(_) => false,
            Self::GenericInst { base, args } => {
                if is_zone_bc_only_constructor(base) {
                    return false;
                }
                args.iter().all(Self::is_zone_a_legal)
            }
        }
    }
}

const fn normalize_align(align: u32) -> u32 {
    if align == 0 { 1 } else { align }
}

const fn align_up(value: u32, align: u32) -> u32 {
    let a = normalize_align(align);
    let rem = value % a;
    if rem == 0 {
        value
    } else {
        value.saturating_add(a - rem)
    }
}

fn outcome4_layout(ok: &GiftTy, err: &GiftTy) -> TypeLayout {
    let ok_l = ok.layout();
    let err_l = err.layout();
    let max_payload = ok_l.size_bytes.max(err_l.size_bytes).max(16);
    let max_align = 8u32
        .max(normalize_align(ok_l.align_bytes))
        .max(normalize_align(err_l.align_bytes));
    // Canonical GFABI1 Outcome4 header: { tag: u8, pad: [u8; 7], payload: [u8; >=16] }
    let size_bytes = align_up(8u32.saturating_add(max_payload), max_align);
    TypeLayout {
        size_bytes,
        align_bytes: max_align,
        abi_class: AbiClass::Aggregate,
    }
}

fn generic_inst_layout(base: &str, args: &[GiftTy]) -> TypeLayout {
    match (base, args) {
        ("Vec", [_elem]) => TypeLayout {
            // { ptr: *mut T (0..8), len: U64 (8..16), cap: U64 (16..24) }
            size_bytes: 24,
            align_bytes: 8,
            abi_class: AbiClass::Aggregate,
        },
        ("Slice", [_elem]) => TypeLayout {
            // { ptr: *const T (0..8), len: U64 (8..16) }
            size_bytes: 16,
            align_bytes: 8,
            abi_class: AbiClass::FatPtr2x64,
        },
        ("Option", [inner]) => {
            let il = inner.layout();
            let align = normalize_align(il.align_bytes);
            let payload_off = align_up(1, align);
            TypeLayout {
                size_bytes: align_up(payload_off.saturating_add(il.size_bytes), align),
                align_bytes: align,
                abi_class: AbiClass::Aggregate,
            }
        }
        ("Result", [ok, err]) => {
            let ok_l = ok.layout();
            let err_l = err.layout();
            let align = normalize_align(ok_l.align_bytes.max(err_l.align_bytes));
            let payload_off = align_up(1, align);
            let max_payload = ok_l.size_bytes.max(err_l.size_bytes);
            TypeLayout {
                size_bytes: align_up(payload_off.saturating_add(max_payload), align),
                align_bytes: align,
                abi_class: AbiClass::Aggregate,
            }
        }
        ("Outcome4", [ok, err]) => outcome4_layout(ok, err),
        _ => {
            let mut offset = 0u32;
            let mut max_align = 1u32;
            for arg in args {
                let al = arg.layout();
                let aa = normalize_align(al.align_bytes);
                offset = align_up(offset, aa).saturating_add(al.size_bytes);
                if aa > max_align {
                    max_align = aa;
                }
            }
            TypeLayout {
                size_bytes: align_up(offset, max_align),
                align_bytes: max_align,
                abi_class: AbiClass::Aggregate,
            }
        }
    }
}

fn is_zone_bc_only_constructor(base: &str) -> bool {
    matches!(
        base,
        "Ptr" | "RawPtr" | "PtrInt" | "Atomic" | "Untrusted" | "IoHost" | "TestOnly"
    )
}

#[cfg(test)]
#[path = "types_tests.rs"]
mod tests;
