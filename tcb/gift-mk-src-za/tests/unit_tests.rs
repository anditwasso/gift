// SPDX-License-Identifier: MPL-2.0
use gift_mk_src_za::*;
use gift_tcb_core::EvidenceLevel;
use gift_tcb_core::mux_types::MuxFrameKind;

fn valid_transition() -> ZoneATransition<'static> {
    ZoneATransition {
        source_bytes: b"fn transfer(a: u64, b: u64) -> (u64, u64) { (a - 10, b + 10) }",
        purity: ZoneAPurityFlags::PURE_TOTAL,
        inputs: &[100, 50],
        outputs: &[90, 60],
        termination_steps: &[
            TerminationStep {
                site_id: 1,
                measure_before: 10,
                measure_after: 9,
            },
            TerminationStep {
                site_id: 2,
                measure_before: 1,
                measure_after: 0,
            },
        ],
    }
}

#[test]
fn valid_zone_a_transition_produces_proven_verdict() {
    let tx = valid_transition();
    let verdict = verify_zone_a(&tx).with_seq(7);
    assert!(verdict.is_accepted());
    assert_eq!(verdict.mk_id, MK_ID);
    assert_eq!(verdict.mk_id.get(), 1);
    assert_eq!(verdict.evidence, EvidenceLevel::Proven);
    assert_eq!(verdict.reject_reason, None);
    assert!(verdict.receipt.verify_payload(&verdict.witness_digest));
    assert_eq!(verdict.mux_header.channel, MUX_CHANNEL);
    assert_eq!(verdict.mux_header.kind, MuxFrameKind::Receipt);
    assert_eq!(verdict.mux_header.seq, 7);
    assert_eq!(verdict.mux_header.payload_len, 32);
    assert_eq!(verify_stub(b""), EvidenceLevel::Trust);
}

#[test]
fn rejects_conservation_violation() {
    let mut tx = valid_transition();
    tx.outputs = &[90, 61];
    let verdict = verify_zone_a(&tx);
    assert!(!verdict.is_accepted());
    assert_eq!(verdict.evidence, EvidenceLevel::Trust);
    assert_eq!(
        verdict.reject_reason,
        Some(ZoneARejectReason::ConservationViolation)
    );
    assert!(verdict.receipt.verify_payload(&verdict.witness_digest));
}

#[test]
fn rejects_non_decreasing_termination_measure() {
    let mut tx = valid_transition();
    tx.termination_steps = &[TerminationStep {
        site_id: 42,
        measure_before: 5,
        measure_after: 5,
    }];
    let verdict = verify_zone_a(&tx);
    assert!(!verdict.is_accepted());
    assert_eq!(verdict.evidence, EvidenceLevel::Trust);
    assert_eq!(
        verdict.reject_reason,
        Some(ZoneARejectReason::NonDecreasingMeasure { site_id: 42 })
    );
}

#[test]
fn rejects_forbidden_io_alloc_and_panicking_ops() {
    let mut tx_io = valid_transition();
    tx_io.purity.has_io_or_net_effects = true;
    assert_eq!(
        verify_zone_a(&tx_io).reject_reason,
        Some(ZoneARejectReason::ForbiddenIoOrNetEffect)
    );

    let mut tx_alloc = valid_transition();
    tx_alloc.purity.uses_heap_alloc = true;
    assert_eq!(
        verify_zone_a(&tx_alloc).reject_reason,
        Some(ZoneARejectReason::ForbiddenHeapAlloc)
    );

    let mut tx_div = valid_transition();
    tx_div.purity.has_panicking_or_unguarded_div = true;
    assert_eq!(
        verify_zone_a(&tx_div).reject_reason,
        Some(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv)
    );
}

#[test]
fn raw_bytes_accepts_valid_zone_a_rust_source() {
    let src = concat!(
        "#![no_std]\n",
        "#![forbid(unsafe_code)]\n",
        "// unsafe HashMap extern inside comment is ignored\n",
        "/* nested /* async await */ comment */\n",
        "pub fn transfer<'a>(bal: &'a i64, amt: i64) -> Option<i64> {\n",
        "    let _msg = \"unsafe HashMap #[allow(all)]\";\n",
        "    let _raw = r#\"extern dyn transmute\"#;\n",
        "    bal.checked_sub(amt)\n",
        "}\n",
    );
    assert_eq!(
        verify_zone_a_raw_bytes(src.as_bytes()),
        Ok(EvidenceLevel::Proven)
    );
}

#[test]
fn raw_bytes_rejects_empty_invalid_utf8_and_bidi() {
    assert_eq!(
        verify_zone_a_raw_bytes(b""),
        Err(ZoneARawError::EmptySource)
    );
    assert_eq!(
        verify_zone_a_raw_bytes(&[0xFF, 0xFE, 0x00]),
        Err(ZoneARawError::InvalidUtf8)
    );
    let bidi_src = "#![no_std]\n#![forbid(unsafe_code)]\n// \u{202E}hidden\npub fn f() {}\n";
    assert_eq!(
        verify_zone_a_raw_bytes(bidi_src.as_bytes()),
        Err(ZoneARawError::BidiControlChar)
    );
}

#[test]
fn raw_bytes_rejects_missing_headers() {
    let missing_no_std = "#![forbid(unsafe_code)]\n// #![no_std]\npub fn f() -> u64 { 1 }\n";
    assert_eq!(
        verify_zone_a_raw_bytes(missing_no_std.as_bytes()),
        Err(ZoneARawError::MissingNoStd)
    );

    let missing_forbid = "#![no_std]\n\"#![forbid(unsafe_code)]\"\npub fn f() -> u64 { 1 }\n";
    assert_eq!(
        verify_zone_a_raw_bytes(missing_forbid.as_bytes()),
        Err(ZoneARawError::MissingForbidUnsafe)
    );
}

#[test]
fn raw_bytes_rejects_unsafe_hashmap_attributes_and_non_ascii() {
    let unsafe_src = "#![no_std]\n#![forbid(unsafe_code)]\npub fn f() { unsafe {} }\n";
    assert_eq!(
        verify_zone_a_raw_bytes(unsafe_src.as_bytes()),
        Err(ZoneARawError::ForbiddenUnsafe)
    );

    let hashmap_src = "#![no_std]\n#![forbid(unsafe_code)]\ntype M = HashMap<u64, u64>;\n";
    assert_eq!(
        verify_zone_a_raw_bytes(hashmap_src.as_bytes()),
        Err(ZoneARawError::ForbiddenToken)
    );

    let allow_src = "#![no_std]\n#![forbid(unsafe_code)]\n#[allow(dead_code)]\nfn f() {}\n";
    assert_eq!(
        verify_zone_a_raw_bytes(allow_src.as_bytes()),
        Err(ZoneARawError::ForbiddenAttribute)
    );

    let expect_src = "#![no_std]\n#![forbid(unsafe_code)]\n#[expect(unused)]\nfn f() {}\n";
    assert_eq!(
        verify_zone_a_raw_bytes(expect_src.as_bytes()),
        Err(ZoneARawError::ForbiddenAttribute)
    );

    let non_ascii_src = "#![no_std]\n#![forbid(unsafe_code)]\npub fn caf\u{00E9}() {}\n";
    assert_eq!(
        verify_zone_a_raw_bytes(non_ascii_src.as_bytes()),
        Err(ZoneARawError::NonAsciiIdentifier)
    );
}
