//! @spec(SPEC-M4)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
#![deny(clippy::indexing_slicing)]

//! Byte-level wire codecs for Gift protocols (zero `unsafe`, DoS-hardened, 22-domain cryptographic separation).
//!
//! Covered formats:
//! - `GFC1 v2` (`FlexCert` proof certificate: 80B LE header + contiguous ascending section table + trailing SHA-256)
//! - `GFI1 v2` (`.gift_iface` module interface: 208B LE header + 5-section directory + trailing SHA-256)
//! - `GFTSPAN1` (`gift_spans.bin` source map: 52B LE header + 36B fixed entries + trailing BLAKE3)
//! - `GSP2` (`PersistedCps<S>` persisted snapshot: 64B LE header + `GFCBOR1` payload + trailing BLAKE3)
//! - `GFCBOR1` (strict RFC 8949 Section 4.2 CDE canonical CBOR, iterative parser, 5 hard DoS limits)

mod cursor;
mod digest;
mod domains;
mod gfc1;
mod gfcbor1;
mod gfi1;
mod gftspan1;
mod gsp2;
mod limits;

pub use cursor::{
    Cursor, WireError, decode_sleb128_canonical, decode_uleb128_canonical, encode_sleb128,
    encode_uleb128,
};
pub use digest::{blake3_bytes, sha256_bytes};
pub use domains::{
    DOMAIN_REGISTRY, DOMAIN_TAG_01, DOMAIN_TAG_02, DOMAIN_TAG_03, DOMAIN_TAG_04, DOMAIN_TAG_05,
    DOMAIN_TAG_06, DOMAIN_TAG_07, DOMAIN_TAG_08, DOMAIN_TAG_09, DOMAIN_TAG_10, DOMAIN_TAG_11,
    DOMAIN_TAG_12, DOMAIN_TAG_13, DOMAIN_TAG_14, DOMAIN_TAG_15, DOMAIN_TAG_16, DOMAIN_TAG_17,
    DOMAIN_TAG_18, DOMAIN_TAG_19, DOMAIN_TAG_20, DOMAIN_TAG_21, DOMAIN_TAG_22, DomainTagSpec,
    HashAlgorithm, ct_eq_bytes, domain_blake3, domain_sha256, frame_domain_fields,
};
pub use gfc1::{
    GFC1_FLAG_HAS_WITNESS, GFC1_HEADER_LEN, GFC1_MAGIC, GFC1_SEC_CLAUSES, GFC1_SEC_META,
    GFC1_SEC_STEPS, GFC1_SEC_TERMS, GFC1_SEC_WITNESS, GFC1_VERSION_V2, Gfc1Certificate, Gfc1Opcode,
    Gfc1Step, Gfc1Term,
};
pub use gfcbor1::{CborLimits, CborValue, decode_gfcbor1, encode_gfcbor1};
pub use gfi1::{
    GFI1_HEADER_LEN, GFI1_MAGIC, GFI1_SEC_EXPORTS, GFI1_SEC_M0_SURFACE, GFI1_SEC_PKG_META,
    GFI1_SEC_SCHEMA_WIRE_MANIFEST, GFI1_SEC_SPEC_SUMMARIES, GFI1_VERSION_V2, Gfi1Interface,
};
pub use gftspan1::{
    GFTSPAN1_FLAG_HAS_DEFSYM, GFTSPAN1_HEADER_LEN, GFTSPAN1_MAGIC, GFTSPAN1_VERSION, GftSpanTable,
    SpanFileEntry, SpanWireEntry,
};
pub use gsp2::{GSP2_HEADER_LEN, GSP2_MAGIC, GSP2_VERSION, Gsp2Snapshot};
pub use limits::{
    CBOR_PREALLOC_CAP, DOMAIN_TAG_GFTSPAN2, GFTSPAN2_MAGIC, GFTSPAN2_VERSION,
    MAX_CBOR_DEPTH_ZONE_A, MAX_CBOR_DEPTH_ZONE_C, MAX_CBOR_ITEMS, MAX_CLAUSES, MAX_GFC1_BYTES,
    MAX_GFI1_BYTES, MAX_GFTSPAN1_BYTES, MAX_GSP2_PAYLOAD_BYTES, MAX_LITS_PER_CLAUSE,
    MAX_PROOF_STEPS, MAX_SECTIONS, MAX_SYM_LEN, MAX_TERMS, PREALLOC_CAP, WireLimits,
};

#[cfg(test)]
mod tests;
