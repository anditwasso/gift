// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `flight_recorder` (lock-free diagnostic ring buffer and record serialization).

use super::*;

fn sample_frame() -> FlightRecordFrame {
    FlightRecordFrame {
        seq: 0,
        logical_tick: 42,
        fuel_remaining: 99_500,
        kind: FrameKind::Step,
        prev_frame_hash: [0u8; 32],
        payload: b"step:op=ADD,dst=r1".to_vec(),
    }
}

#[test]
fn gftrec01_single_frame_encode_decode_is_deterministic() {
    let frame = sample_frame();
    let (bytes1, hash1) = encode_frame(&frame).expect("encode succeeds");
    let (bytes2, hash2) = encode_frame(&frame).expect("encode is deterministic");
    assert_eq!(bytes1, bytes2);
    assert_eq!(hash1, hash2);
    assert_eq!(&bytes1[0..8], &GFTREC01_MAGIC);

    let decoded = decode_frame(&bytes1).expect("decode succeeds");
    assert_eq!(decoded.frame, frame);
    assert_eq!(decoded.checksum, hash1);
}

#[test]
fn gftrec01_rejects_corrupted_payload_header_checksum_and_truncation() {
    let (encoded, _) = encode_frame(&sample_frame()).expect("encode");

    // Flip 1 bit in payload
    let mut tampered_payload = encoded.clone();
    tampered_payload[GFTREC01_HEADER_LEN] ^= 0x01;
    assert!(matches!(
        decode_frame(&tampered_payload),
        Err(FlightRecordError::ChecksumMismatch { .. })
    ));

    // Flip 1 bit in fuel_remaining header field
    let mut tampered_header = encoded.clone();
    tampered_header[28] ^= 0x80;
    assert!(matches!(
        decode_frame(&tampered_header),
        Err(FlightRecordError::ChecksumMismatch { .. })
    ));

    // Flip 1 bit in trailing checksum
    let mut tampered_checksum = encoded.clone();
    let last = tampered_checksum.len() - 1;
    tampered_checksum[last] ^= 0xFF;
    assert!(matches!(
        decode_frame(&tampered_checksum),
        Err(FlightRecordError::ChecksumMismatch { .. })
    ));

    // Truncated header
    assert!(matches!(
        decode_frame(&encoded[..16]),
        Err(FlightRecordError::TruncatedHeader { .. })
    ));

    // Truncated payload/checksum
    assert!(matches!(
        decode_frame(&encoded[..encoded.len() - 5]),
        Err(FlightRecordError::TruncatedFrame { .. })
    ));

    // Trailing garbage bytes
    let mut with_trailing = encoded.clone();
    with_trailing.push(0xAA);
    assert!(matches!(
        decode_frame(&with_trailing),
        Err(FlightRecordError::TrailingBytes { .. })
    ));

    // Bad magic
    let mut bad_magic = encoded.clone();
    bad_magic[0] = b'X';
    assert!(matches!(
        decode_frame(&bad_magic),
        Err(FlightRecordError::InvalidMagic(_))
    ));

    // Unsupported version
    let mut bad_ver = encoded.clone();
    bad_ver[8] = 99;
    assert!(matches!(
        decode_frame(&bad_ver),
        Err(FlightRecordError::UnsupportedVersion(99))
    ));

    // Unknown frame kind
    let mut bad_kind = encoded;
    bad_kind[10] = 77;
    assert!(matches!(
        decode_frame(&bad_kind),
        Err(FlightRecordError::UnknownFrameKind(77))
    ));
}

#[test]
fn gftrec01_chained_stream_verifies_causal_links_and_rejects_reordering() {
    let mut builder = FlightRecorderBuilder::new();
    let h0 = builder
        .push(FrameKind::Step, 1, 1000, b"init".to_vec())
        .unwrap();
    let h1 = builder
        .push(FrameKind::Effect, 2, 950, b"db.query".to_vec())
        .unwrap();
    let h2 = builder
        .push(FrameKind::Checkpoint, 3, 900, b"snap".to_vec())
        .unwrap();
    assert_eq!(builder.tip_hash(), h2);

    let (stream, tip) = builder.finish().unwrap();
    assert_eq!(tip, h2);

    let decoded = decode_stream(&stream).expect("valid stream");
    assert_eq!(decoded.len(), 3);
    assert_eq!(decoded[0].checksum, h0);
    assert_eq!(decoded[1].frame.prev_frame_hash, h0);
    assert_eq!(decoded[1].checksum, h1);
    assert_eq!(decoded[2].frame.prev_frame_hash, h1);
    assert_eq!(decoded[2].checksum, h2);

    // Truncated stream tail fails closed
    assert!(matches!(
        decode_stream(&stream[..stream.len() - 1]),
        Err(FlightRecordError::TruncatedFrame { .. })
    ));

    // Broken causal chain fails closed
    let mut bad_frame1 = decoded[1].frame.clone();
    bad_frame1.prev_frame_hash = [0xEE; 32];
    let (f0_bytes, _) = encode_frame(&decoded[0].frame).unwrap();
    let (f1_bad_bytes, _) = encode_frame(&bad_frame1).unwrap();
    let mut bad_stream = f0_bytes;
    bad_stream.extend_from_slice(&f1_bad_bytes);
    assert!(matches!(
        decode_stream(&bad_stream),
        Err(FlightRecordError::ChainBroken { seq: 1, .. })
    ));
}
