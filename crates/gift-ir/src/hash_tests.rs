// SPDX-License-Identifier: MPL-2.0
//! Unit tests for `hash`.

use core::fmt::Write as _;

use super::*;

fn to_hex(bytes: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in bytes {
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

#[test]
fn nist_sha256_empty_and_abc() {
    for (input, expected) in [
        (
            &b""[..],
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
        ),
        (
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        ),
        (
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1",
        ),
    ] {
        assert_eq!(to_hex(&sha256(input)), expected);
    }
}

#[test]
fn streaming_matches_oneshot_across_block_boundaries() {
    let msg: Vec<u8> = (0u8..=255).cycle().take(317).collect();
    let expected = sha256(&msg);
    let mut h = Sha256::new();
    for chunk in msg.chunks(7) {
        h.update(chunk);
    }
    assert_eq!(h.finalize(), expected);
    assert!(ct_eq_digest(&expected, &sha256(&msg)));
    let mut altered = expected;
    altered[31] ^= 1;
    assert!(!ct_eq_digest(&expected, &altered));
}

#[test]
fn all_12_domains_exact_dst_and_non_collision() {
    assert_eq!(HashDomain::ALL.len(), 12);
    let expected_dsts: [&[u8]; 12] = [
        b"GFC3-v1\0",
        b"GFC3-VC\0",
        b"GFUPQ1\0",
        b"GFI2-GUA-SLOT\0",
        b"GFI2-GUA-MOD\0",
        b"GFI2-PRIV\0",
        b"CAUSAL-M64\0",
        b"GSP2-SM\0",
        b"GSP2-MAC\0",
        b"GFTREC01\0",
        b"GFCAS2-PKG\0",
        b"GFCAS2-BLD\0",
    ];
    for (dom, expected) in HashDomain::ALL.iter().zip(expected_dsts) {
        assert_eq!(dom.dst(), expected);
    }

    let payload = b"gift-v1-domain-separation-test";
    let raw = sha256(payload);
    let digests: Vec<[u8; 32]> = HashDomain::ALL
        .iter()
        .map(|&d| domain_hash(d, payload))
        .collect();
    for (i, d) in digests.iter().enumerate() {
        assert_ne!(*d, raw);
        for (j, other) in digests.iter().enumerate().skip(i + 1) {
            assert_ne!(
                d,
                other,
                "domains {:?} and {:?} collided",
                HashDomain::ALL[i],
                HashDomain::ALL[j]
            );
        }
    }
}

#[test]
fn domain_hash_fields_prevents_concatenation_ambiguity() {
    assert_ne!(
        domain_hash_fields(HashDomain::Gfc3Vc, &[b"ab", b"c"]),
        domain_hash_fields(HashDomain::Gfc3Vc, &[b"a", b"bc"])
    );
    assert_ne!(
        domain_hash_fields(HashDomain::CausalM64, &[b"ab", b"c"]),
        domain_hash_fields(HashDomain::CausalM64, &[b"a", b"bc"])
    );
}

#[test]
fn blake3_domains_dispatch_to_blake3_distinct_from_sha256() {
    let payload = b"gift-v1-blake3-dispatch-check";
    let fields: &[&[u8]] = &[b"alpha", b"beta"];
    for domain in HashDomain::ALL {
        let mut sha_direct = Sha256::new();
        sha_direct.update(domain.dst());
        sha_direct.update(payload);
        let sha_digest = sha_direct.finalize();

        let mut sha_fields = Sha256::new();
        sha_fields.update(domain.dst());
        for f in fields {
            sha_fields.update_len_prefixed(f);
        }
        let sha_fields_digest = sha_fields.finalize();

        match domain.primitive() {
            HashPrimitive::Sha256 => {
                assert_eq!(domain_hash(domain, payload), sha_digest);
                assert_eq!(domain_hash_fields(domain, fields), sha_fields_digest);
            }
            HashPrimitive::Blake3 => {
                let b3_digest = domain_hash(domain, payload);
                assert_eq!(b3_digest, blake3_domain_hash(domain.dst_str(), payload));
                assert_ne!(
                    b3_digest, sha_digest,
                    "BLAKE3 domain {domain:?} must not use SHA-256"
                );

                let b3_fields = domain_hash_fields(domain, fields);
                assert_ne!(
                    b3_fields, sha_fields_digest,
                    "BLAKE3 domain_hash_fields {domain:?} must not use SHA-256"
                );
            }
        }
    }
}

#[cfg(feature = "industrial-wheels")]
#[test]
fn blake3_domains_match_live_blake3_derive_key() {
    let payload = b"live-blake3-derive-key-check";
    let domain = HashDomain::Gfcas2Pkg;
    let expected = *blake3::Hasher::new_derive_key(domain.dst_str())
        .update(payload)
        .finalize()
        .as_bytes();
    assert_eq!(domain_hash(domain, payload), expected);
}

#[cfg(feature = "industrial-wheels")]
#[test]
fn blake3_empty_vector_matches_official_spec() {
    assert_eq!(
        to_hex(&blake3_256(b"")),
        "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
    );
}

#[test]
fn blake3_domain_hash_separates_domains() {
    let payload = b"gift-v1-blake3-domain-separation";
    let d1 = blake3_domain_hash("gift-ir.v1.domain-a", payload);
    let d2 = blake3_domain_hash("gift-ir.v1.domain-b", payload);
    let raw = blake3_256(payload);

    assert_eq!(d1, blake3_domain_hash("gift-ir.v1.domain-a", payload));
    assert_ne!(d1, d2);
    assert_ne!(d1, raw);
    assert_ne!(d2, raw);
    assert_ne!(
        blake3_domain_hash("ab", b"c"),
        blake3_domain_hash("a", b"bc")
    );
}
