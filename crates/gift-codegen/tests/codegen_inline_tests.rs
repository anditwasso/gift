// SPDX-License-Identifier: MPL-2.0
//! Integration unit tests extracted from `lanes`, `native_isa`, and `wasm_emit`.

mod lanes_tests {
    use gift_codegen::lanes::*;

    #[test]
    fn all_six_lanes_zero_rustc() {
        assert_eq!(BackendLane::ALL.len(), 6);
        for lane in BackendLane::ALL {
            assert!(!lane.capabilities().uses_rustc);
            assert!(lane.capabilities().deterministic_fp);
        }
    }

    #[test]
    fn r02_nan_canonicalization_collapses_payloads() {
        let snan = 0x7FF0_0000_0000_0001u64;
        let neg_qnan = 0xFFF8_1234_5678_9ABCu64;
        let pos_inf = 0x7FF0_0000_0000_0000u64;
        assert_eq!(canonicalize_f64_bits(snan), CANONICAL_F64_NAN_BITS);
        assert_eq!(canonicalize_f64_bits(neg_qnan), CANONICAL_F64_NAN_BITS);
        assert_eq!(canonicalize_f64_bits(pos_inf), pos_inf);
    }

    #[test]
    fn r03_trap_codes_cover_bounds_fault() {
        for code in 0x0010u16..=0x0015u16 {
            assert!(TrapCode::from_u16(code).is_some());
        }
        assert_eq!(TrapCode::BoundsFault.as_u16(), 0x0015);
        assert!(TrapCode::from_u16(0x0016).is_none());
    }
}

mod native_isa_tests {
    use gift_codegen::native_isa::*;

    #[test]
    fn rv64_encoder_emits_aligned_ct_safe_stream() {
        let mut enc = Rv64Encoder::new();
        enc.add(10, 10, 11);
        enc.xor(10, 10, 12);
        enc.ret();
        let bytes = enc.finish();
        assert_eq!(bytes.len(), 12);
        assert_eq!(&bytes[8..12], &0x0000_8067u32.to_le_bytes());
    }

    #[test]
    fn a64_encoder_emits_bti_prologue_and_csel() {
        let mut enc = A64Encoder::new();
        enc.bti_c();
        enc.csel_x(0, 1, 2, 0x1);
        enc.ret();
        let bytes = enc.finish();
        assert_eq!(bytes.len(), 12);
        assert_eq!(&bytes[0..4], &A64Encoder::BTI_C.to_le_bytes());
    }

    #[test]
    fn x86_encoder_emits_cet_endbr64_and_cmov() {
        let mut enc = X86Encoder::new();
        enc.endbr64();
        enc.mov_rax_rdi();
        enc.cmovne_rax_rsi();
        enc.ret();
        let bytes = enc.finish();
        assert_eq!(&bytes[0..4], &X86Encoder::ENDBR64);
        assert_eq!(*bytes.last().unwrap(), 0xC3);
    }
}
