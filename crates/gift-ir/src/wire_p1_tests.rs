// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `wire` (part 1: helpers, Outcome4, PrefixVarint4, GFUPQ1, GFI2).

use super::*;
use WireError as E;

pub(super) fn patch(bytes: &[u8], off: usize, rep: &[u8]) -> Vec<u8> {
    let mut out = bytes.to_vec();
    out[off..off + rep.len()].copy_from_slice(rep);
    out
}
pub(super) fn rt_fixed<T: PartialEq + fmt::Debug, const N: usize>(
    v: &T,
    enc: fn(&T) -> [u8; N],
    dec: fn(&[u8]) -> Result<T, WireError>,
) -> [u8; N] {
    let b = enc(v);
    assert_eq!(dec(&b).as_ref(), Ok(v));
    b
}
pub(super) fn rt_vec<T: PartialEq + fmt::Debug>(
    v: &T,
    enc: fn(&T) -> Result<Vec<u8>, WireError>,
    dec: fn(&[u8]) -> Result<T, WireError>,
) -> Vec<u8> {
    let b = enc(v).expect("roundtrip encode");
    assert_eq!(dec(&b).as_ref(), Ok(v));
    b
}
macro_rules! rt_f {
    ($v:expr, $t:ty) => {
        rt_fixed(&$v, <$t>::to_le_bytes, <$t>::decode)
    };
}
macro_rules! rt_v {
    ($v:expr, $t:ty) => {
        rt_vec(&$v, <$t>::encode, <$t>::decode)
    };
}
macro_rules! assert_err {
    ($expr:expr, $pat:pat) => {
        assert!(matches!($expr, Err($pat)));
    };
}
macro_rules! assert_patches_err {
    ($dec:expr, $bytes:expr; $(($off:expr, $rep:expr) => $pat:pat),+ $(,)?) => { $(assert_err!($dec(&patch($bytes, $off, $rep)), $pat);)+ };
}

#[test]
fn outcome4_fail_closed_and_strict_decode() {
    let ok = Outcome4::ok(0xDEAD_BEEF);
    assert_eq!(
        (
            Outcome4::from_raw_fail_closed(ok),
            Outcome4::from_le_bytes_fail_closed(ok.to_le_bytes())
        ),
        (ok, ok)
    );
    let mut bad_pad = rt_fixed(&ok, |v| v.to_le_bytes(), Outcome4::decode_strict);
    for tag in 4u8..=10 {
        let m = Outcome4 {
            tag,
            pad0: [0; 7],
            code_or_meta: 123,
            payload_or_ptr: 456,
        };
        let c = Outcome4::from_raw_fail_closed(m);
        assert_eq!(
            (c.tag, c.code_or_meta),
            (Outcome4::TAG_HALT, Outcome4::HALT_CODE_MALFORMED_ABI)
        );
        assert_err!(
            Outcome4::decode_strict(&m.to_le_bytes()),
            E::InvalidEnum { .. }
        );
    }
    bad_pad[3] = 0x01;
    assert_eq!(
        Outcome4::from_le_bytes_fail_closed(bad_pad).tag,
        Outcome4::TAG_HALT
    );
    assert_err!(Outcome4::decode_strict(&bad_pad), E::NonZeroReserved { .. });
    assert_err!(Outcome4::decode_strict(&bad_pad[..23]), E::Truncated { .. });
}

#[test]
fn prefix_varint4_boundaries_and_rejections() {
    for (val, exp) in [
        (0u32, 1usize),
        (1, 1),
        (0x7F, 1),
        (0x80, 2),
        (0x3FFF, 2),
        (0x4000, 3),
        (0x1F_FFFF, 3),
        (0x20_0000, 4),
        (PREFIX_VARINT4_MAX, 4),
    ] {
        let (buf, len) = encode_prefix_varint4(val).expect("in-range value");
        assert_eq!(
            (len, decode_prefix_varint4(&buf[..len])),
            (exp, Ok((val, exp)))
        );
    }
    assert_eq!(
        encode_prefix_varint4(PREFIX_VARINT4_MAX + 1),
        Err(PrefixVarintError::ValueOutOfRange)
    );
    for (raw, err) in [
        (&[][..], PrefixVarintError::UnexpectedEof),
        (&[0x00], PrefixVarintError::InvalidLowNibbleZero),
        (&[0x02, 0x00], PrefixVarintError::Overlong),
        (&[0x04, 0x00, 0x00], PrefixVarintError::Overlong),
        (&[0x08, 0x00, 0x00, 0x00], PrefixVarintError::Overlong),
    ] {
        assert_eq!(decode_prefix_varint4(raw), Err(err));
    }
}

#[test]
fn gfupq1_roundtrip_and_rejections() {
    let sections = core::array::from_fn(|i| Gfupq1SectionEntry {
        section_kind: i as u16,
        elem_align: if i == 0 { 16 } else { 8 },
        elem_count: 1,
        byte_offset: Gfupq1File::PAYLOAD_BASE_OFFSET as u32,
        byte_len: 16,
    });
    let bytes = rt_v!(
        Gfupq1File {
            header: Gfupq1Header::new(7, 42, [0x33; 32]),
            sections,
            payload: vec![0xAA; 16]
        },
        Gfupq1File
    );
    assert_patches_err!(Gfupq1File::decode, &bytes;
        (0, b"Z") => E::BadMagic, (8, &2u16.to_le_bytes()) => E::UnsupportedVersion { expected: 1, actual: 2 },
        (GFUPQ1_HEADER_BYTES + 2, &8u16.to_le_bytes()) => E::InvariantViolation(_));
}

#[test]
fn gfi2_gua_and_priv_roundtrip_and_rejections() {
    let slot = Gfi2SlotEntry {
        slot_kind: Gfi2SlotKind::Fn as u16,
        visibility: Gfi2Visibility::Public as u16,
        flags: 0,
        wire_tag_or_zero: 99,
        slot_key_sha256: [1; 32],
        nominal_sig_sha256: [2; 32],
        abi_layout_sha256: [3; 32],
        proof_contract_sha256: [4; 32],
    };
    let file = Gfi2GuaFile {
        header: Gfi2GuaHeader {
            magic: GFI2_GUA_MAGIC,
            format_version: GFI2_GUA_VERSION,
            abi_epoch: GFI2_GUA_ABI_EPOCH,
            flags: GFI2_FLAG_HAS_GFABI1_EXPORTS | GFI2_FLAG_HAS_EPOCH_LENS,
            code_epoch: 12,
            export_slot_count: 1,
            import_dep_count: 1,
            module_id_sha256: [7; 32],
            nominal_slot_root_sha256: [8; 32],
            abi_layout_root_sha256: [9; 32],
            proof_contract_root_sha256: [10; 32],
            dep_closure_sha256: [11; 32],
            reserved_zero: [0; 32],
            export_digest_sha256: [12; 32],
        },
        slots: vec![slot],
        imports: vec![Gfi2ImportEntry {
            dep_module_id_sha256: [5; 32],
            dep_export_digest_sha256: [6; 32],
        }],
    };
    let bytes = rt_v!(file, Gfi2GuaFile);
    assert_patches_err!(Gfi2GuaFile::decode, &bytes; (200, &[1]) => E::NonZeroReserved { .. });
    assert_patches_err!(Gfi2SlotEntry::decode, &slot.to_le_bytes(); (0, &99u16.to_le_bytes()) => E::InvalidEnum { .. });
    let pb = rt_f!(Gfi2PrivHeader::new(3, [0xEE; 32]), Gfi2PrivHeader);
    assert_patches_err!(Gfi2PrivHeader::decode, &pb; (12, &[1]) => E::NonZeroReserved { .. });
}
