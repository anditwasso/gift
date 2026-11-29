// SPDX-License-Identifier: MPL-2.0
//! @spec(SPEC-M4)
//!
//! International protocol & interchange codec standards unified under `gift-codec`:
//! - RFC 9636 TZif + TAI/UTC leap-second converter (`tzif_tai`)
//! - JSON Schema Draft 2020-12 structural validator (`json_schema_2020_12`)
//! - Protocol Buffers v3 deterministic wire codec (`protobuf_v3_wire`)
//! - RFC 8742 CBOR Sequence + RFC 8610 CDDL subset validator (`cbor_seq_cddl`)
//! - Safe YAML 1.2 Core Schema deterministic parser/emitter (`yaml_1_2`)
//! - RFC 9110 HTTP semantics & RFC 9111 caching (`http_rfc9110_9111`)
//! - WHATWG Server-Sent Events parser/serializer (`sse_whatwg`)
//! - RFC 6455 WebSocket frame codec (`websocket_rfc6455`)
//! - RFC 8152 `COSE_Sign1` envelope & `Sig_structure` codec (`cose_sign1_rfc8152`)

pub mod cbor_seq_cddl;
pub mod cose_sign1_rfc8152;
pub mod http_rfc9110_9111;
pub mod json_schema_2020_12;
pub mod protobuf_v3_wire;
pub mod sse_whatwg;
pub mod tzif_tai;
pub mod websocket_rfc6455;
pub mod yaml_1_2;
