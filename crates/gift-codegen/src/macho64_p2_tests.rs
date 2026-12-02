// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `macho64` (part 2).

use super::p1_tests::sample_module;
use super::*;

#[test]
fn verify_macho64_adhoc_code_signature() {
    // Verify FIPS 180-4 SHA-256 test vectors first.
    assert_eq!(
        sha256_digest(b""),
        [
            0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f,
            0xb9, 0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b,
            0x78, 0x52, 0xb8, 0x55,
        ]
    );
    assert_eq!(
        sha256_digest(b"abc"),
        [
            0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
            0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
            0xf2, 0x00, 0x15, 0xad,
        ]
    );

    let macho = emit_macho64_aarch64(&sample_module()).expect("Mach-O 64 emission must succeed");

    // Parse Mach-O header and walk load commands directly to locate LC_CODE_SIGNATURE.
    let ncmds = u32::from_le_bytes(macho[16..20].try_into().unwrap());
    let sizeofcmds = u32::from_le_bytes(macho[20..24].try_into().unwrap()) as usize;
    let mut cursor = MACHO_HEADER64_SIZE;
    let cmds_end = MACHO_HEADER64_SIZE + sizeofcmds;
    let mut sig_cmd = None;
    let mut text_seg_filesize = None;
    let mut linkedit_seg = None;

    for _ in 0..ncmds {
        let cmd = u32::from_le_bytes(macho[cursor..cursor + 4].try_into().unwrap());
        let cmdsize =
            u32::from_le_bytes(macho[cursor + 4..cursor + 8].try_into().unwrap()) as usize;
        if cmd == LC_SEGMENT_64 {
            let segname = parse_fixed_cstr(&macho[cursor + 8..cursor + 24]);
            let fileoff = u64::from_le_bytes(macho[cursor + 40..cursor + 48].try_into().unwrap());
            let filesize = u64::from_le_bytes(macho[cursor + 48..cursor + 56].try_into().unwrap());
            if segname == "__TEXT" {
                text_seg_filesize = Some(filesize);
            } else if segname == "__LINKEDIT" {
                linkedit_seg = Some((fileoff, filesize));
            }
        } else if cmd == LC_CODE_SIGNATURE {
            assert_eq!(cmdsize, MACHO_LINKEDIT_DATA_CMD_SIZE);
            let dataoff = u32::from_le_bytes(macho[cursor + 8..cursor + 12].try_into().unwrap());
            let datasize = u32::from_le_bytes(macho[cursor + 12..cursor + 16].try_into().unwrap());
            sig_cmd = Some((dataoff, datasize));
        }
        cursor += cmdsize;
    }
    assert_eq!(cursor, cmds_end);

    let (dataoff, datasize) = sig_cmd.expect("LC_CODE_SIGNATURE must be present");
    let text_seg_filesize = text_seg_filesize.expect("__TEXT segment must be present");
    let (linkedit_off, linkedit_size) = linkedit_seg.expect("__LINKEDIT segment must be present");
    assert_eq!(dataoff % 16, 0, "signature offset must be 16-byte aligned");
    assert!(u64::from(dataoff) >= linkedit_off);
    assert!(u64::from(dataoff) + u64::from(datasize) <= linkedit_off + linkedit_size);

    // Decode big-endian CS_SuperBlob.
    let sb = &macho[dataoff as usize..(dataoff + datasize) as usize];
    assert_eq!(
        u32::from_be_bytes(sb[0..4].try_into().unwrap()),
        0xFADE_0CC0
    );
    assert_eq!(u32::from_be_bytes(sb[4..8].try_into().unwrap()), datasize);
    assert_eq!(u32::from_be_bytes(sb[8..12].try_into().unwrap()), 1);
    assert_eq!(u32::from_be_bytes(sb[12..16].try_into().unwrap()), 0); // CSSLOT_CODEDIRECTORY
    assert_eq!(u32::from_be_bytes(sb[16..20].try_into().unwrap()), 20);

    // Decode big-endian CS_CodeDirectory (version 0x20400).
    let cd = &sb[20..];
    assert_eq!(
        u32::from_be_bytes(cd[0..4].try_into().unwrap()),
        0xFADE_0C02
    );
    let cd_len = u32::from_be_bytes(cd[4..8].try_into().unwrap()) as usize;
    assert_eq!(cd_len, cd.len());
    assert_eq!(
        u32::from_be_bytes(cd[8..12].try_into().unwrap()),
        0x0002_0400
    );
    assert_eq!(
        u32::from_be_bytes(cd[12..16].try_into().unwrap()),
        0x0002_0002
    );
    let hash_offset = u32::from_be_bytes(cd[16..20].try_into().unwrap()) as usize;
    let ident_offset = u32::from_be_bytes(cd[20..24].try_into().unwrap()) as usize;
    let n_special_slots = u32::from_be_bytes(cd[24..28].try_into().unwrap());
    let n_code_slots = u32::from_be_bytes(cd[28..32].try_into().unwrap()) as usize;
    let code_limit = u32::from_be_bytes(cd[32..36].try_into().unwrap());
    assert_eq!(ident_offset, 88);
    assert_eq!(n_special_slots, 0);
    assert_eq!(code_limit, dataoff);
    assert_eq!(cd[36], 32); // hashSize = SHA-256
    assert_eq!(cd[37], 2); // hashType = SHA-256
    assert_eq!(cd[39], 12); // pageSize = log2(4096)
    assert_eq!(u64::from_be_bytes(cd[64..72].try_into().unwrap()), 0); // execSegBase
    assert_eq!(
        u64::from_be_bytes(cd[72..80].try_into().unwrap()),
        text_seg_filesize
    ); // execSegLimit
    assert_eq!(u64::from_be_bytes(cd[80..88].try_into().unwrap()), 0x1); // CS_EXECSEG_MAIN_BINARY
    assert_eq!(
        parse_fixed_cstr(&cd[ident_offset..hash_offset]),
        CS_DEFAULT_IDENT
    );

    // Recompute every 4KB page's SHA-256 from scratch over [0..codeLimit] and assert 100% match.
    let expected_pages = (code_limit as usize).div_ceil(4096);
    assert_eq!(n_code_slots, expected_pages);
    assert!(
        n_code_slots >= 8,
        "expected at least 8 4KB pages for a 32KB+ __TEXT"
    );
    for page_idx in 0..n_code_slots {
        let start = page_idx * 4096;
        let end = (start + 4096).min(code_limit as usize);
        let recomputed = sha256_digest(&macho[start..end]);
        let stored = &cd[hash_offset + page_idx * 32..hash_offset + (page_idx + 1) * 32];
        assert_eq!(
            recomputed.as_slice(),
            stored,
            "SHA-256 mismatch on 4KB page {page_idx}"
        );
    }

    // Flip 1 bit in __TEXT and verify that both the affected page hash and validate_macho64 reject it.
    let mut tampered = macho.clone();
    let tamper_offset = MACHO_TEXT_FILE_OFFSET as usize;
    tampered[tamper_offset] ^= 0x01;
    let affected_page = tamper_offset / 4096;
    let p_start = affected_page * 4096;
    let p_end = (p_start + 4096).min(code_limit as usize);
    let tampered_hash = sha256_digest(&tampered[p_start..p_end]);
    let stored_hash = &cd[hash_offset + affected_page * 32..hash_offset + (affected_page + 1) * 32];
    assert_ne!(
        tampered_hash.as_slice(),
        stored_hash,
        "flipping 1 bit in __TEXT must invalidate the 4KB page SHA-256 hash"
    );
    assert!(matches!(
        validate_macho64(&tampered),
        Err(MachoError::InvalidCodeSignature(_))
    ));
}
