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
    TooManyProofSteps(usize),
    GiftSourceHashMismatch,
    Rust0ArtifactHashMismatch,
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
pub fn hash_gift_source_blake3(src: &[u8]) -> [u8; 32] {
    domain_blake3(DOMAIN_GIFT_SRC_V2, src)
}


/// Domain-separated SHA-256 digest for Rust-0 `.rs` artifact binding.
pub fn hash_rust0_artifact_sha256(rs: &[u8]) -> [u8; 32] {
    domain_sha256(DOMAIN_RUST0_V2, rs)
}


/// Domain-separated BLAKE3 digest for compiled binary artifact binding.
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
        let body_end = bytes.len().checked_sub(GFC1_TRAILER_LEN).ok_or(CertError::TooShort)?;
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
            let end = offset.checked_add(len).ok_or(CertError::SectionNotContiguous)?;
            let slice = body.get(offset..end).ok_or(CertError::SectionNotContiguous)?;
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
        if enforce_strict && proof_opcodes.contains(&OPCODE_ASSUMED_TRUSTED) {
            return Err(CertError::AssumedStepRejectedInStrictMode);
        }
        if proof_opcodes.last().copied() != Some(OPCODE_EMPTY_CLAUSE) {
            return Err(CertError::ProofMissingEmptyClause);
        }


        Ok(Self {
            header,
            meta,
            proof_opcodes,
            witness_bytes,
        })
    }


    /// Verifies bindings to `.gift` source (BLAKE3), Rust-0 source (SHA-256), and optional compiled binary (BLAKE3).
    pub fn verify_bindings(&self, inputs: &BindingInputs<'_>) -> Result<(), CertError> {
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


    /// Canonical encoder used by `giftc` artifact generation and unit tests to construct byte-exact `GFC1 v2` certificates.
    pub fn encode(&self) -> Result<Vec<u8>, CertError> {
        let mut sections: Vec<(u16, Vec<u8>)> = Vec::with_capacity(3);


        // SEC_META
        let mut meta_buf = Vec::new();
        write_str(&mut meta_buf, &self.meta.module_name)?;
        write_str(&mut meta_buf, &self.meta.fn_symbol)?;
        write_str(&mut meta_buf, &self.meta.compiler_version)?;
        meta_buf.extend_from_slice(&self.meta.max_stack_bytes.to_le_bytes());
        sections.push((SEC_META, meta_buf));


        // SEC_PROOF_STEPS
        if self.proof_opcodes.len() > MAX_PROOF_STEPS {
            return Err(CertError::TooManyProofSteps(self.proof_opcodes.len()));
        }
        let mut step_buf = Vec::with_capacity(4 + self.proof_opcodes.len());
        step_buf.extend_from_slice(&(self.proof_opcodes.len() as u32).to_le_bytes());
        step_buf.extend_from_slice(&self.proof_opcodes);
        sections.push((SEC_PROOF_STEPS, step_buf));


        if let Some(w) = &self.witness_bytes {
            sections.push((SEC_WITNESS, w.clone()));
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


fn ct_eq_32(a: &[u8; 32], b: &[u8]) -> bool {
    if b.len() != 32 {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}


struct Cursor<'a> {
    buf: &'a [u8],
    pos: usize,
}


impl<'a> Cursor<'a> {
    const fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }


    const fn remaining(&self) -> usize {
        self.buf.len().saturating_sub(self.pos)
    }


    fn read_slice(&mut self, n: usize) -> Result<&'a [u8], CertError> {
        let end = self.pos.checked_add(n).ok_or(CertError::TooShort)?;
        let s = self.buf.get(self.pos..end).ok_or(CertError::TooShort)?;
        self.pos = end;
        Ok(s)
    }


    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], CertError> {
        let s = self.read_slice(N)?;
        let mut arr = [0u8; N];
        arr.copy_from_slice(s);
        Ok(arr)
    }


    fn read_u16(&mut self) -> Result<u16, CertError> {
        Ok(u16::from_le_bytes(self.read_bytes::<2>()?))
    }


    fn read_u32(&mut self) -> Result<u32, CertError> {
        Ok(u32::from_le_bytes(self.read_bytes::<4>()?))
    }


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