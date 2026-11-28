// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
use sha2::{Digest, Sha256};

pub const GFC1_MAGIC: [u8; 4] = *b"GFC1";
pub const GFC1_VERSION_V2: u16 = 2;
pub const GFC1_HEADER_LEN: usize = 144;
pub const GFC1_SECTION_ENTRY_LEN: usize = 16;
pub const GFC1_TRAILER_LEN: usize = 32;

pub const MAX_GFC1_BYTES: usize = 16 * 1024 * 1024;
pub const MAX_SECTIONS: usize = 16;
pub const MAX_PROOF_STEPS: usize = 524_288;
pub const MAX_STR_LEN: usize = 4_096;

pub const FLAG_STRICT_NO_ASSUMED: u16 = 0x0001;
pub const FLAG_HAS_WITNESS: u16 = 0x0002;
pub const FLAGS_KNOWN_MASK: u16 = FLAG_STRICT_NO_ASSUMED | FLAG_HAS_WITNESS;

pub const SEC_META: u16 = 0x0001;
pub const SEC_PROOF_STEPS: u16 = 0x0002;
pub const SEC_WITNESS: u16 = 0x0003;

pub const OPCODE_EMPTY_CLAUSE: u8 = 0x00;
pub const OPCODE_RUP: u8 = 0x01;
pub const OPCODE_EQ_CHAIN: u8 = 0x02;
pub const OPCODE_FARKAS: u8 = 0x03;
pub const OPCODE_ASSUMED_TRUSTED: u8 = 0xFF;

const DOMAIN_CERT_V2: &[u8] = b"GIFT:GFC1:V2:CERT\0";
const DOMAIN_GIFT_SRC_V2: &[u8] = b"GIFT:SRC:V2\0";
const DOMAIN_RUST0_V2: &[u8] = b"GIFT:RUST0:V2\0";
const DOMAIN_VC_V2: &[u8] = b"GIFT:VC:V2\0";
const DOMAIN_BIN_V2: &[u8] = b"GIFT:BIN:V2\0";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CertError {
    TooShort,
    TooLarge,
    BadMagic,
    UnsupportedVersion(u16),
    NonZeroReservedBits,
    TotalLenMismatch { header: usize, actual: usize },
    InvalidSectionCount(usize),
    SectionNotAscending,
    SectionNotContiguous,
    MissingRequiredSection(u16),
    TrailingBytes,
    InvalidUtf8OrNul,
    BadCertDigest,
    AssumedStepRejectedInStrictMode,
    ProofMissingEmptyClause,
    HollowProofCertificate,
    TooManyProofSteps(usize),
    GiftSourceHashMismatch,
    Rust0ArtifactHashMismatch,
    VcHashMismatch,
    TargetBinaryHashMismatch,
    StackBudgetExceeded { claimed: usize, limit: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Header {
    pub version: u16,
    pub flags: u16,
    pub total_len: u32,
    pub section_count: u32,
    pub gift_src_blake3: [u8; 32],
    pub rust0_ast_sha256: [u8; 32],
    pub vc_sha256: [u8; 32],
    pub target_bin_blake3: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1Meta {
    pub module_name: String,
    pub fn_symbol: String,
    pub compiler_version: String,
    pub max_stack_bytes: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc1V2Cert {
    pub header: Gfc1Header,
    pub meta: Gfc1Meta,
    pub proof_opcodes: Vec<u8>,
    pub witness_bytes: Option<Vec<u8>>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct BindingInputs<'a> {
    pub gift_src: Option<&'a [u8]>,
    pub rust0_src: Option<&'a [u8]>,
    pub target_bin: Option<&'a [u8]>,
}

/// Domain-separated BLAKE3 digest for `.gift` source binding.
#[inline]
pub fn hash_gift_source_blake3(src: &[u8]) -> [u8; 32] {
    domain_blake3(DOMAIN_GIFT_SRC_V2, src)
}

/// Domain-separated SHA-256 digest for Rust-0 `.rs` artifact binding.
#[inline]
pub fn hash_rust0_artifact_sha256(rs: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_RUST0_V2, rs)
}

/// Domain-separated SHA-256 digest for verification condition (VC) binding.
#[inline]
pub fn hash_vc_sha256(vc: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_VC_V2, vc)
}

/// Domain-separated BLAKE3 digest for compiled binary artifact binding.
#[inline]
pub fn hash_binary_artifact_blake3(bin: &[u8]) -> [u8; 32] {
    domain_blake3(DOMAIN_BIN_V2, bin)
}

impl Gfc1V2Cert {
    /// Strictly parses and verifies byte-level `GFC1 v2` certificate integrity and proof rules.
    pub fn parse_and_verify(bytes: &[u8], strict: bool) -> Result<Self, CertError> {
        if bytes.len() < GFC1_HEADER_LEN + GFC1_TRAILER_LEN {
            return Err(CertError::TooShort);
        }
        if bytes.len() > MAX_GFC1_BYTES {
            return Err(CertError::TooLarge);
        }

        // 1. Verify trailing 32-byte domain-separated SHA-256 integrity digest (constant-time comparison).
        let body_end = bytes
            .len()
            .checked_sub(GFC1_TRAILER_LEN)
            .ok_or(CertError::TooShort)?;
        let body = bytes.get(..body_end).ok_or(CertError::TooShort)?;
        let trailer = bytes.get(body_end..).ok_or(CertError::TooShort)?;
        let expected_digest = domain_sha256(DOMAIN_CERT_V2, body);
        if !ct_eq_32(&expected_digest, trailer) {
            return Err(CertError::BadCertDigest);
        }

        // 2. Parse the fixed 144-byte little-endian header.
        let mut cur = Cursor::new(body);
        let magic = cur.read_bytes::<4>()?;
        if magic != GFC1_MAGIC {
            return Err(CertError::BadMagic);
        }
        let version = cur.read_u16()?;
        if version != GFC1_VERSION_V2 {
            return Err(CertError::UnsupportedVersion(version));
        }
        let flags = cur.read_u16()?;
        if (flags & !FLAGS_KNOWN_MASK) != 0 {
            return Err(CertError::NonZeroReservedBits);
        }
        let total_len = cur.read_u32()?;
        if total_len as usize != bytes.len() {
            return Err(CertError::TotalLenMismatch {
                header: total_len as usize,
                actual: bytes.len(),
            });
        }
        let section_count = cur.read_u32()?;
        let sec_n = section_count as usize;
        if sec_n == 0 || sec_n > MAX_SECTIONS {
            return Err(CertError::InvalidSectionCount(sec_n));
        }

        let header = Gfc1Header {
            version,
            flags,
            total_len,
            section_count,
            gift_src_blake3: cur.read_bytes::<32>()?,
            rust0_ast_sha256: cur.read_bytes::<32>()?,
            vc_sha256: cur.read_bytes::<32>()?,
            target_bin_blake3: cur.read_bytes::<32>()?,
        };

        // 3. Parse and validate the strictly ascending, contiguous, non-overlapping section directory.
        let dir_bytes = sec_n
            .checked_mul(GFC1_SECTION_ENTRY_LEN)
            .ok_or(CertError::TooLarge)?;
        let mut expected_off = GFC1_HEADER_LEN
            .checked_add(dir_bytes)
            .ok_or(CertError::TooLarge)?;

        let mut prev_tag: Option<u16> = None;
        let mut sec_slices: Vec<(u16, &[u8])> = Vec::with_capacity(sec_n);

        for _ in 0..sec_n {
            let tag = cur.read_u16()?;
            let reserved = cur.read_u16()?;
            let offset = cur.read_u32()? as usize;
            let len = cur.read_u32()? as usize;
            let reserved_flags = cur.read_u32()?;

            if reserved != 0 || reserved_flags != 0 {
                return Err(CertError::NonZeroReservedBits);
            }
            if let Some(pt) = prev_tag
                && tag <= pt
            {
                return Err(CertError::SectionNotAscending);
            }
            prev_tag = Some(tag);

            if offset != expected_off {
                return Err(CertError::SectionNotContiguous);
            }
            let end = offset
                .checked_add(len)
                .ok_or(CertError::SectionNotContiguous)?;
            let slice = body
                .get(offset..end)
                .ok_or(CertError::SectionNotContiguous)?;
            expected_off = end;
            sec_slices.push((tag, slice));
        }

        if expected_off != body.len() {
            return Err(CertError::TrailingBytes);
        }

        // 4. Decode each section.
        let mut meta: Option<Gfc1Meta> = None;
        let mut proof_opcodes: Option<Vec<u8>> = None;
        let mut witness_bytes: Option<Vec<u8>> = None;

        for (tag, payload) in sec_slices {
            match tag {
                SEC_META => meta = Some(decode_meta(payload)?),
                SEC_PROOF_STEPS => proof_opcodes = Some(decode_proof_steps(payload)?),
                SEC_WITNESS => witness_bytes = Some(payload.to_vec()),
                _ => return Err(CertError::NonZeroReservedBits),
            }
        }

        let meta = meta.ok_or(CertError::MissingRequiredSection(SEC_META))?;
        let proof_opcodes =
            proof_opcodes.ok_or(CertError::MissingRequiredSection(SEC_PROOF_STEPS))?;

        let enforce_strict = strict || (header.flags & FLAG_STRICT_NO_ASSUMED) != 0;
        let last_idx = proof_opcodes.len().saturating_sub(1);
        let mut has_assumed = false;
        let mut all_strict_real_prefix = true;
        let mut any_real_prefix = false;
        for (idx, &op) in proof_opcodes.iter().enumerate() {
            if op == OPCODE_ASSUMED_TRUSTED {
                has_assumed = true;
            }
            if idx < last_idx {
                match op {
                    OPCODE_RUP | OPCODE_EQ_CHAIN | OPCODE_FARKAS => {
                        any_real_prefix = true;
                    }
                    OPCODE_ASSUMED_TRUSTED => {
                        any_real_prefix = true;
                        all_strict_real_prefix = false;
                    }
                    _ => {
                        all_strict_real_prefix = false;
                    }
                }
            }
        }
        if enforce_strict && has_assumed {
            return Err(CertError::AssumedStepRejectedInStrictMode);
        }
        if proof_opcodes.last().copied() != Some(OPCODE_EMPTY_CLAUSE) {
            return Err(CertError::ProofMissingEmptyClause);
        }

        // Reject hollow certificates such as `[0x00]` that lack any real inference step before the terminal empty clause.
        let has_real_step = if enforce_strict {
            last_idx > 0 && all_strict_real_prefix
        } else {
            last_idx > 0 && any_real_prefix
        };
        if !has_real_step {
            return Err(CertError::HollowProofCertificate);
        }

        Ok(Self {
            header,
            meta,
            proof_opcodes,
            witness_bytes,
        })
    }

    /// Verifies bindings to `.gift` source (BLAKE3), Rust-0 source (SHA-256), non-zero VC digest (SHA-256), and optional compiled binary (BLAKE3).
    pub fn verify_bindings(&self, inputs: &BindingInputs<'_>) -> Result<(), CertError> {
        if ct_eq_32(&self.header.vc_sha256, &[0u8; 32]) {
            return Err(CertError::VcHashMismatch);
        }
        if let Some(src) = inputs.gift_src {
            let actual = hash_gift_source_blake3(src);
            if !ct_eq_32(&actual, &self.header.gift_src_blake3) {
                return Err(CertError::GiftSourceHashMismatch);
            }
        }
        if let Some(rs) = inputs.rust0_src {
            let actual = hash_rust0_artifact_sha256(rs);
            if !ct_eq_32(&actual, &self.header.rust0_ast_sha256) {
                return Err(CertError::Rust0ArtifactHashMismatch);
            }
        }
        if let Some(bin) = inputs.target_bin {
            let actual = hash_binary_artifact_blake3(bin);
            if !ct_eq_32(&actual, &self.header.target_bin_blake3) {
                return Err(CertError::TargetBinaryHashMismatch);
            }
        }
        Ok(())
    }

    /// Verifies the domain-separated SHA-256 binding against the concrete verification condition (VC) payload.
    pub fn verify_vc_binding(&self, vc_bytes: &[u8]) -> Result<(), CertError> {
        if ct_eq_32(&self.header.vc_sha256, &[0u8; 32]) {
            return Err(CertError::VcHashMismatch);
        }
        let actual = hash_vc_sha256(vc_bytes);
        if !ct_eq_32(&actual, &self.header.vc_sha256) {
            return Err(CertError::VcHashMismatch);
        }
        Ok(())
    }

    /// Verifies all artifact bindings including an optional verification condition (VC) payload.
    pub fn verify_bindings_with_vc(
        &self,
        inputs: &BindingInputs<'_>,
        vc_bytes: Option<&[u8]>,
    ) -> Result<(), CertError> {
        self.verify_bindings(inputs)?;
        if let Some(vc) = vc_bytes {
            self.verify_vc_binding(vc)?;
        }
        Ok(())
    }

    /// Canonical encoder used by `giftc` artifact generation and unit tests to construct byte-exact `GFC1 v2` certificates.
    pub fn encode(&self) -> Result<Vec<u8>, CertError> {
        // SEC_META
        let meta_cap = 10usize
            .saturating_add(self.meta.module_name.len())
            .saturating_add(self.meta.fn_symbol.len())
            .saturating_add(self.meta.compiler_version.len());
        let mut meta_buf = Vec::with_capacity(meta_cap);
        write_str(&mut meta_buf, &self.meta.module_name)?;
        write_str(&mut meta_buf, &self.meta.fn_symbol)?;
        write_str(&mut meta_buf, &self.meta.compiler_version)?;
        meta_buf.extend_from_slice(&self.meta.max_stack_bytes.to_le_bytes());

        // SEC_PROOF_STEPS
        if self.proof_opcodes.len() > MAX_PROOF_STEPS {
            return Err(CertError::TooManyProofSteps(self.proof_opcodes.len()));
        }
        let mut step_buf = Vec::with_capacity(4 + self.proof_opcodes.len());
        step_buf.extend_from_slice(&(self.proof_opcodes.len() as u32).to_le_bytes());
        step_buf.extend_from_slice(&self.proof_opcodes);

        let mut sections: Vec<(u16, &[u8])> = Vec::with_capacity(3);
        sections.push((SEC_META, &meta_buf));
        sections.push((SEC_PROOF_STEPS, &step_buf));
        if let Some(w) = &self.witness_bytes {
            sections.push((SEC_WITNESS, w.as_slice()));
        }

        let sec_count = sections.len() as u32;
        let dir_len = sections.len() * GFC1_SECTION_ENTRY_LEN;
        let payload_len: usize = sections.iter().map(|(_, p)| p.len()).sum();
        let total_len = GFC1_HEADER_LEN + dir_len + payload_len + GFC1_TRAILER_LEN;
        if total_len > MAX_GFC1_BYTES {
            return Err(CertError::TooLarge);
        }

        let mut flags = self.header.flags & FLAGS_KNOWN_MASK;
        if self.witness_bytes.is_some() {
            flags |= FLAG_HAS_WITNESS;
        }

        let mut out = Vec::with_capacity(total_len);
        out.extend_from_slice(&GFC1_MAGIC);
        out.extend_from_slice(&GFC1_VERSION_V2.to_le_bytes());
        out.extend_from_slice(&flags.to_le_bytes());
        out.extend_from_slice(&(total_len as u32).to_le_bytes());
        out.extend_from_slice(&sec_count.to_le_bytes());
        out.extend_from_slice(&self.header.gift_src_blake3);
        out.extend_from_slice(&self.header.rust0_ast_sha256);
        out.extend_from_slice(&self.header.vc_sha256);
        out.extend_from_slice(&self.header.target_bin_blake3);

        let mut offset = (GFC1_HEADER_LEN + dir_len) as u32;
        for (tag, payload) in &sections {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            offset = offset.saturating_add(payload.len() as u32);
        }
        for (_, payload) in &sections {
            out.extend_from_slice(payload);
        }

        let digest = domain_sha256(DOMAIN_CERT_V2, &out);
        out.extend_from_slice(&digest);
        Ok(out)
    }
}

fn decode_meta(payload: &[u8]) -> Result<Gfc1Meta, CertError> {
    let mut cur = Cursor::new(payload);
    let module_name = cur.read_str()?;
    let fn_symbol = cur.read_str()?;
    let compiler_version = cur.read_str()?;
    let max_stack_bytes = cur.read_u32()?;
    if cur.remaining() != 0 {
        return Err(CertError::TrailingBytes);
    }
    Ok(Gfc1Meta {
        module_name,
        fn_symbol,
        compiler_version,
        max_stack_bytes,
    })
}

fn decode_proof_steps(payload: &[u8]) -> Result<Vec<u8>, CertError> {
    let mut cur = Cursor::new(payload);
    let count = cur.read_u32()? as usize;
    if count > MAX_PROOF_STEPS {
        return Err(CertError::TooManyProofSteps(count));
    }
    let slice = cur.read_slice(count)?;
    if cur.remaining() != 0 {
        return Err(CertError::TrailingBytes);
    }
    for &op in slice {
        match op {
            OPCODE_EMPTY_CLAUSE
            | OPCODE_RUP
            | OPCODE_EQ_CHAIN
            | OPCODE_FARKAS
            | OPCODE_ASSUMED_TRUSTED => {}
            _ => return Err(CertError::NonZeroReservedBits),
        }
    }
    Ok(slice.to_vec())
}

#[inline]
fn write_str(out: &mut Vec<u8>, s: &str) -> Result<(), CertError> {
    if s.len() > MAX_STR_LEN || s.as_bytes().contains(&0) {
        return Err(CertError::InvalidUtf8OrNul);
    }
    out.extend_from_slice(&(s.len() as u16).to_le_bytes());
    out.extend_from_slice(s.as_bytes());
    Ok(())
}

fn domain_sha256(domain: &[u8], payload: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update((domain.len() as u16).to_le_bytes());
    h.update(domain);
    h.update((payload.len() as u64).to_le_bytes());
    h.update(payload);
    h.finalize().into()
}

fn domain_blake3(domain: &[u8], payload: &[u8]) -> [u8; 32] {
    let mut h = blake3::Hasher::new();
    h.update(&(domain.len() as u16).to_le_bytes());
    h.update(domain);
    h.update(&(payload.len() as u64).to_le_bytes());
    h.update(payload);
    *h.finalize().as_bytes()
}

#[inline]
fn ct_eq_32(a: &[u8; 32], b: &[u8]) -> bool {
    if b.len() != 32 {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= core::hint::black_box(*x) ^ core::hint::black_box(*y);
    }
    core::hint::black_box(diff) == 0
}

struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    #[inline]
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }

    #[inline]
    const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }

    #[inline]
    fn read_slice(&mut self, n: usize) -> Result<&'a [u8], CertError> {
        let end = self.pos.checked_add(n).ok_or(CertError::TooShort)?;
        let s = self.buf.get(self.pos..end).ok_or(CertError::TooShort)?;
        self.pos = end;
        Ok(s)
    }

    #[inline]
    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], CertError> {
        let s = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(s);
        Ok(arr)
    }

    #[inline]
    fn read_u16(&mut self) -> Result<u16, CertError> {
        Ok(u16::from_le_bytes(self.read_bytes::<2>()?))
    }

    #[inline]
    fn read_u32(&mut self) -> Result<u32, CertError> {
        Ok(u32::from_le_bytes(self.read_bytes::<4>()?))
    }

    #[inline]
    fn read_str(&mut self) -> Result<String, CertError> {
        let len = self.read_u16()? as usize;
        if len > MAX_STR_LEN {
            return Err(CertError::InvalidUtf8OrNul);
        }
        let raw = self.read_slice(len)?;
        if raw.contains(&0) {
            return Err(CertError::InvalidUtf8OrNul);
        }
        let s = std::str::from_utf8(raw).map_err(|_| CertError::InvalidUtf8OrNul)?;
        Ok(s.to_owned())
    }
}

#[cfg(test)]
mod gfc1_cert_unit_tests {
    use super::{
        BindingInputs, CertError, DOMAIN_CERT_V2, FLAG_STRICT_NO_ASSUMED, GFC1_HEADER_LEN,
        GFC1_TRAILER_LEN, GFC1_VERSION_V2, Gfc1Header, Gfc1Meta, Gfc1V2Cert, MAX_PROOF_STEPS,
        MAX_STR_LEN, OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE, OPCODE_EQ_CHAIN, OPCODE_FARKAS,
        OPCODE_RUP, decode_proof_steps, domain_sha256, hash_binary_artifact_blake3,
        hash_gift_source_blake3, hash_rust0_artifact_sha256, hash_vc_sha256,
    };

    const SAMPLE_GIFT: &[u8] = b"fn f() -> Int { 1 }";
    const SAMPLE_RUST0: &[u8] = b"pub fn f() -> i64 { 1 }";
    const SAMPLE_VC: &[u8] = b"(assert (not (= (f) 1)))";
    const SAMPLE_BIN: &[u8] = b"GIFT_BIN_M0";

    fn minimal_cert(opcodes: Vec<u8>, flags: u16) -> Gfc1V2Cert {
        Gfc1V2Cert {
            header: Gfc1Header {
                version: GFC1_VERSION_V2,
                flags,
                total_len: 0,
                section_count: 0,
                gift_src_blake3: hash_gift_source_blake3(SAMPLE_GIFT),
                rust0_ast_sha256: hash_rust0_artifact_sha256(SAMPLE_RUST0),
                vc_sha256: hash_vc_sha256(SAMPLE_VC),
                target_bin_blake3: hash_binary_artifact_blake3(SAMPLE_BIN),
            },
            meta: Gfc1Meta {
                module_name: "core_m0".to_owned(),
                fn_symbol: "f".to_owned(),
                compiler_version: "giftc-0.1.0".to_owned(),
                max_stack_bytes: 256,
            },
            proof_opcodes: opcodes,
            witness_bytes: None,
        }
    }

    fn encode_ok(cert: &Gfc1V2Cert) -> Vec<u8> {
        match cert.encode() {
            Ok(bytes) => bytes,
            Err(err) => panic!("expected cert encode to succeed, got {err:?}"),
        }
    }

    fn resign_body(body: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(body.len() + GFC1_TRAILER_LEN);
        out.extend_from_slice(body);
        let digest = domain_sha256(DOMAIN_CERT_V2, body);
        out.extend_from_slice(&digest);
        out
    }

    #[test]
    fn accepts_valid_minimal_proof_and_bindings() {
        let cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        let raw = encode_ok(&cert);
        let parsed = match Gfc1V2Cert::parse_and_verify(&raw, true) {
            Ok(c) => c,
            Err(err) => panic!("valid minimal proof must verify, got {err:?}"),
        };
        assert_eq!(parsed.header.version, GFC1_VERSION_V2);
        assert_eq!(parsed.meta.fn_symbol, "f");
        assert_eq!(parsed.proof_opcodes, vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE]);
        let bindings = BindingInputs {
            gift_src: Some(SAMPLE_GIFT),
            rust0_src: Some(SAMPLE_RUST0),
            target_bin: Some(SAMPLE_BIN),
        };
        assert_eq!(parsed.verify_bindings(&bindings), Ok(()));
        assert_eq!(
            parsed.verify_bindings_with_vc(&bindings, Some(SAMPLE_VC)),
            Ok(())
        );
    }

    #[test]
    fn rejects_hollow_single_empty_clause_certificate() {
        let hollow_strict = encode_ok(&minimal_cert(
            vec![OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_strict, true),
            Err(CertError::HollowProofCertificate)
        );
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_strict, false),
            Err(CertError::HollowProofCertificate)
        );

        let hollow_unflagged = encode_ok(&minimal_cert(vec![OPCODE_EMPTY_CLAUSE], 0));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_unflagged, true),
            Err(CertError::HollowProofCertificate)
        );
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&hollow_unflagged, false),
            Err(CertError::HollowProofCertificate)
        );

        let double_empty = encode_ok(&minimal_cert(
            vec![OPCODE_EMPTY_CLAUSE, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&double_empty, true),
            Err(CertError::HollowProofCertificate)
        );
    }

    #[test]
    fn rejects_zero_or_mismatched_vc_sha256_binding() {
        let mut zero_vc_cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        zero_vc_cert.header.vc_sha256 = [0u8; 32];
        let raw_zero = encode_ok(&zero_vc_cert);
        let parsed_zero = match Gfc1V2Cert::parse_and_verify(&raw_zero, true) {
            Ok(c) => c,
            Err(err) => panic!("parse should succeed before binding check, got {err:?}"),
        };
        let bindings = BindingInputs {
            gift_src: Some(SAMPLE_GIFT),
            rust0_src: Some(SAMPLE_RUST0),
            target_bin: Some(SAMPLE_BIN),
        };
        assert_eq!(
            parsed_zero.verify_bindings(&bindings),
            Err(CertError::VcHashMismatch)
        );

        let valid_raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let parsed_valid = match Gfc1V2Cert::parse_and_verify(&valid_raw, true) {
            Ok(c) => c,
            Err(err) => panic!("expected valid cert, got {err:?}"),
        };
        assert_eq!(
            parsed_valid.verify_vc_binding(b"(assert (not (= (f) 2)))"),
            Err(CertError::VcHashMismatch)
        );
    }

    #[test]
    fn rejects_invalid_magic_even_with_recomputed_digest() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let body_len = raw.len().saturating_sub(GFC1_TRAILER_LEN);
        let mut body = raw.get(..body_len).unwrap_or_default().to_vec();
        if let Some(prefix) = body.get_mut(..4) {
            prefix.copy_from_slice(b"BAD!");
        }
        let forged = resign_body(&body);
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&forged, true),
            Err(CertError::BadMagic)
        );
    }

    #[test]
    fn rejects_truncated_header_and_empty_input() {
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&[], true),
            Err(CertError::TooShort)
        );
        let just_below_min = vec![0u8; GFC1_HEADER_LEN + GFC1_TRAILER_LEN - 1];
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&just_below_min, true),
            Err(CertError::TooShort)
        );
    }

    #[test]
    fn rejects_assumed_trusted_opcode_in_strict_mode_and_via_header_flag() {
        let unflagged = encode_ok(&minimal_cert(
            vec![OPCODE_FARKAS, OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE],
            0,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&unflagged, true),
            Err(CertError::AssumedStepRejectedInStrictMode)
        );
        assert!(Gfc1V2Cert::parse_and_verify(&unflagged, false).is_ok());

        let flagged = encode_ok(&minimal_cert(
            vec![OPCODE_ASSUMED_TRUSTED, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&flagged, false),
            Err(CertError::AssumedStepRejectedInStrictMode)
        );
    }

    #[test]
    fn rejects_tampered_sha256_body_or_trailer_digest() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EQ_CHAIN, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));

        let mut body_flip = raw.clone();
        if let Some(b) = body_flip.get_mut(24) {
            *b ^= 0x01;
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&body_flip, true),
            Err(CertError::BadCertDigest)
        );

        let mut trailer_flip = raw;
        if let Some(b) = trailer_flip.last_mut() {
            *b ^= 0x80;
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&trailer_flip, true),
            Err(CertError::BadCertDigest)
        );
    }

    #[test]
    fn rejects_proof_missing_empty_clause_termination() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EQ_CHAIN],
            FLAG_STRICT_NO_ASSUMED,
        ));
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&raw, true),
            Err(CertError::ProofMissingEmptyClause)
        );
    }

    #[test]
    fn enforces_max_proof_steps_and_string_length_bounds() {
        let over_steps = MAX_PROOF_STEPS + 1;
        let cert_over = minimal_cert(vec![OPCODE_RUP; over_steps], FLAG_STRICT_NO_ASSUMED);
        assert_eq!(
            cert_over.encode(),
            Err(CertError::TooManyProofSteps(over_steps))
        );

        let forged_step_hdr = (over_steps as u32).to_le_bytes();
        assert_eq!(
            decode_proof_steps(&forged_step_hdr),
            Err(CertError::TooManyProofSteps(over_steps))
        );

        let mut cert_long_str = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        cert_long_str.meta.module_name = "a".repeat(MAX_STR_LEN + 1);
        assert_eq!(cert_long_str.encode(), Err(CertError::InvalidUtf8OrNul));
    }

    #[test]
    fn rejects_unsupported_version_and_nonzero_reserved_flags() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let body_len = raw.len().saturating_sub(GFC1_TRAILER_LEN);
        let base_body = raw.get(..body_len).unwrap_or_default();

        let mut bad_ver = base_body.to_vec();
        if let Some(ver_slice) = bad_ver.get_mut(4..6) {
            ver_slice.copy_from_slice(&99u16.to_le_bytes());
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&resign_body(&bad_ver), true),
            Err(CertError::UnsupportedVersion(99))
        );

        let mut bad_flags = base_body.to_vec();
        if let Some(flag_slice) = bad_flags.get_mut(6..8) {
            flag_slice.copy_from_slice(&0x8000u16.to_le_bytes());
        }
        assert_eq!(
            Gfc1V2Cert::parse_and_verify(&resign_body(&bad_flags), true),
            Err(CertError::NonZeroReservedBits)
        );
    }

    #[test]
    fn rejects_unknown_opcode_and_embedded_nul_in_meta() {
        let mut bad_step_payload = Vec::new();
        bad_step_payload.extend_from_slice(&1u32.to_le_bytes());
        bad_step_payload.push(0x42);
        assert_eq!(
            decode_proof_steps(&bad_step_payload),
            Err(CertError::NonZeroReservedBits)
        );

        let mut nul_cert = minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        );
        nul_cert.meta.fn_symbol = "bad\0sym".to_owned();
        assert_eq!(nul_cert.encode(), Err(CertError::InvalidUtf8OrNul));
    }

    #[test]
    fn rejects_mismatched_source_rust0_and_binary_hash_bindings() {
        let raw = encode_ok(&minimal_cert(
            vec![OPCODE_RUP, OPCODE_EMPTY_CLAUSE],
            FLAG_STRICT_NO_ASSUMED,
        ));
        let parsed = match Gfc1V2Cert::parse_and_verify(&raw, true) {
            Ok(c) => c,
            Err(err) => panic!("expected valid cert, got {err:?}"),
        };

        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(b"fn f() -> Int { 2 }"),
                rust0_src: Some(SAMPLE_RUST0),
                target_bin: Some(SAMPLE_BIN),
            }),
            Err(CertError::GiftSourceHashMismatch)
        );
        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(SAMPLE_GIFT),
                rust0_src: Some(b"pub fn f() -> i64 { 2 }"),
                target_bin: Some(SAMPLE_BIN),
            }),
            Err(CertError::Rust0ArtifactHashMismatch)
        );
        assert_eq!(
            parsed.verify_bindings(&BindingInputs {
                gift_src: Some(SAMPLE_GIFT),
                rust0_src: Some(SAMPLE_RUST0),
                target_bin: Some(b"TAMPERED_BIN"),
            }),
            Err(CertError::TargetBinaryHashMismatch)
        );
    }
}
