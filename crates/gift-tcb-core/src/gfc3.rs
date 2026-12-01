use crate::i256::I256;
use crate::sha256::Sha256;

pub const GFC3_HEADER_LEN: usize = 48;
pub const GFC3_MAGIC: [u8; 8] = *b"GFC3RAW\0";
pub const GFC3_VERSION: u16 = 1;
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
pub const GFC3_ALLOWED_FLAGS_MASK: u16 = GFC3_FLAG_REQ_ANTI_TAUT;
pub const GFC3_MAX_PAYLOAD_LEN: u32 = 67_108_864;
pub const PREFIX_VARINT4_MAX: u32 = (1u32 << 28) - 1;
pub const CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;

// Section 1 Term DAG tags (`0x00..=0x0B`).
pub const TERM_BOOL_CONST: u8 = 0x00;
pub const TERM_I256_CONST: u8 = 0x01;
pub const TERM_I64_CONST: u8 = 0x02;
pub const TERM_VAR: u8 = 0x03;
pub const TERM_NOT: u8 = 0x04;
pub const TERM_EQ: u8 = 0x05;
pub const TERM_LE: u8 = 0x06;
pub const TERM_ADD: u8 = 0x07;
pub const TERM_MUL_CONST: u8 = 0x08;
pub const TERM_APP: u8 = 0x09;
pub const TERM_ADT_CTOR: u8 = 0x0A;
pub const TERM_ADT_PROJ: u8 = 0x0B;

// Section 3 3-bit opcodes (`tag[7:5]`).
pub const OP_RUP_ADD: u8 = 0b000;
pub const OP_EQ_CHAIN: u8 = 0b001;
pub const OP_ADT_RULE: u8 = 0b010;
pub const OP_FARKAS_I256: u8 = 0b011;
pub const OP_ANTI_TAUT: u8 = 0b100;
pub const OP_DEL: u8 = 0b101;
pub const OP_EXT_CALL: u8 = 0b110;
pub const OP_RES_CONS: u8 = 0b111;

const CAP_TERMS: usize = 512;
const CAP_CONSTS: usize = 256;
const CAP_ARGS: usize = 1024;
const CAP_CLAUSES: usize = 512;
const CAP_LITS: usize = 4096;
const CAP_LIN_VARS: usize = 64;
const CAP_LIN_STACK: usize = 128;
const CAP_STEP_LITS: usize = 128;

#[must_use]
pub const fn step_tag(op: u8, sub5: u8) -> u8 {
    (op << 5) | (sub5 & 0x1F)
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Gfc3Error {
    TruncatedHeader,
    InvalidMagic,
    UnsupportedVersion(u16),
    ReservedFlagsSet(u16),
    PayloadTooLarge(u32),
    TruncatedVarint,
    InvalidVarintTag,
    OverlongVarint,
    VarintOverflow,
    EmptyPayload,
    TruncatedPayload,
    TrailingBytes,
    TargetDigestMismatch,
    QuotaExceeded,
    CapacityExceeded,
    InvalidTermTag(u8),
    InvalidBoolConst(u8),
    InvalidSort(u8),
    TermCycleOrOob,
    InvalidClauseFlags(u8),
    InvalidStepSub5(u8),
    InvalidClauseRef(u32),
    RupCheckFailed,
    EqChainFailed,
    AdtRuleFailed,
    FarkasNonPositiveCoeff,
    FarkasFailed,
    ArithmeticOverflow,
    AntiTautFailed,
    MissingAntiTaut,
    InvalidExtSlot(u8),
    ExtCheckerMissing(u8),
    ExtCheckFailed(u8),
    ResConsFailed,
    EmptyClauseNotDerived,
}

/// `GFC3-v1 Raw` 48-byte little-endian container header.
/// Layout: `magic[8] | version: u16 | flags: u16 | payload_len: u32 | payload_sha256[32]`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gfc3Header {
    pub version: u16,
    pub flags: u16,
    pub payload_len: u32,
    pub payload_sha256: [u8; 32],
}

impl Gfc3Header {
    pub fn parse(input: &[u8]) -> Result<Self, Gfc3Error> {
        if input.len() < GFC3_HEADER_LEN {
            return Err(Gfc3Error::TruncatedHeader);
        }
        if input[0..8] != GFC3_MAGIC {
            return Err(Gfc3Error::InvalidMagic);
        }
        let version = u16::from_le_bytes([input[8], input[9]]);
        if version != GFC3_VERSION {
            return Err(Gfc3Error::UnsupportedVersion(version));
        }
        let flags = u16::from_le_bytes([input[10], input[11]]);
        if flags & !GFC3_ALLOWED_FLAGS_MASK != 0 {
            return Err(Gfc3Error::ReservedFlagsSet(flags));
        }
        let payload_len = u32::from_le_bytes([input[12], input[13], input[14], input[15]]);
        if payload_len > GFC3_MAX_PAYLOAD_LEN {
            return Err(Gfc3Error::PayloadTooLarge(payload_len));
        }
        let mut payload_sha256 = [0u8; 32];
        payload_sha256.copy_from_slice(&input[16..48]);
        Ok(Self {
            version,
            flags,
            payload_len,
            payload_sha256,
        })
    }

    #[must_use]
    pub const fn quota(&self) -> u64 {
        16u64 * (GFC3_HEADER_LEN as u64 + self.payload_len as u64)
    }

    #[must_use]
    pub fn prefix_bytes(&self) -> [u8; 16] {
        let mut out = [0u8; 16];
        out[0..8].copy_from_slice(&GFC3_MAGIC);
        out[8..10].copy_from_slice(&self.version.to_le_bytes());
        out[10..12].copy_from_slice(&self.flags.to_le_bytes());
        out[12..16].copy_from_slice(&self.payload_len.to_le_bytes());
        out
    }

    #[must_use]
    pub fn to_bytes(&self) -> [u8; GFC3_HEADER_LEN] {
        let mut out = [0u8; GFC3_HEADER_LEN];
        out[0..16].copy_from_slice(&self.prefix_bytes());
        out[16..48].copy_from_slice(&self.payload_sha256);
        out
    }
}

/// Canonical `PrefixVarint-4` decoder returning `(value, bytes_consumed)`.
/// Rejects low 4 bits all zero (`b0 & 0x0F == 0`) and any overlong encoding.
pub fn decode_prefix_varint4(input: &[u8]) -> Result<(u32, usize), Gfc3Error> {
    let b0 = *input.first().ok_or(Gfc3Error::TruncatedVarint)?;
    if b0 & 0x0F == 0 {
        return Err(Gfc3Error::InvalidVarintTag);
    }
    let width = (b0.trailing_zeros() as usize) + 1;
    if input.len() < width {
        return Err(Gfc3Error::TruncatedVarint);
    }
    let (val, min_val) = match width {
        1 => (u32::from(b0 >> 1), 0u32),
        2 => (u32::from(b0 >> 2) | (u32::from(input[1]) << 6), 1u32 << 7),
        3 => (
            u32::from(b0 >> 3) | (u32::from(input[1]) << 5) | (u32::from(input[2]) << 13),
            1u32 << 14,
        ),
        4 => (
            u32::from(b0 >> 4)
                | (u32::from(input[1]) << 4)
                | (u32::from(input[2]) << 12)
                | (u32::from(input[3]) << 20),
            1u32 << 21,
        ),
        _ => return Err(Gfc3Error::InvalidVarintTag),
    };
    if val < min_val {
        return Err(Gfc3Error::OverlongVarint);
    }
    Ok((val, width))
}

/// Canonical `PrefixVarint-4` encoder writing into `out` and returning bytes written.
pub fn encode_prefix_varint4(value: u32, out: &mut [u8; 4]) -> Result<usize, Gfc3Error> {
    if value < (1 << 7) {
        out[0] = ((value as u8) << 1) | 0b1;
        Ok(1)
    } else if value < (1 << 14) {
        out[0] = (((value & 0x3F) as u8) << 2) | 0b10;
        out[1] = (value >> 6) as u8;
        Ok(2)
    } else if value < (1 << 21) {
        out[0] = (((value & 0x1F) as u8) << 3) | 0b100;
        out[1] = (value >> 5) as u8;
        out[2] = (value >> 13) as u8;
        Ok(3)
    } else if value <= PREFIX_VARINT4_MAX {
        out[0] = (((value & 0x0F) as u8) << 4) | 0b1000;
        out[1] = (value >> 4) as u8;
        out[2] = (value >> 12) as u8;
        out[3] = (value >> 20) as u8;
        Ok(4)
    } else {
        Err(Gfc3Error::VarintOverflow)
    }
}

/// Domain-separated `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`.
#[must_use]
pub fn compute_vc_sha256(sec1: &[u8], sec2: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-VC\0");
    h.update(&(sec1.len() as u64).to_le_bytes());
    h.update(sec1);
    h.update(&(sec2.len() as u64).to_le_bytes());
    h.update(sec2);
    h.finalize()
}

/// Domain-separated `target_sha256 = SHA-256("GFC3-v1\0" || artifact_sha256 || vc_sha256)`.
#[must_use]
pub fn compute_target_sha256(artifact_sha256: &[u8; 32], vc_sha256: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-v1\0");
    h.update(artifact_sha256);
    h.update(vc_sha256);
    h.finalize()
}

/// Domain-separated certificate digest binding artifact, 16-byte header prefix
/// (`magic || version || flags || payload_len`), `vc_sha256`, and Section 3 proof bytes.
#[must_use]
pub fn compute_cert_sha256(
    artifact_sha256: &[u8; 32],
    header_prefix: &[u8; 16],
    vc_sha256: &[u8; 32],
    sec3: &[u8],
) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-CERT-v1\0");
    h.update(artifact_sha256);
    h.update(header_prefix);
    h.update(vc_sha256);
    h.update(&(sec3.len() as u64).to_le_bytes());
    h.update(sec3);
    h.finalize()
}

/// Domain-separated witness digest for `S3 EXT_CALL` verification.
#[must_use]
pub fn compute_ext_witness_digest(slot_id: u8, args: &[u8], out_lits: &[u32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(b"GFC3-EXT\0");
    h.update(&[slot_id]);
    h.update(&(args.len() as u64).to_le_bytes());
    h.update(args);
    h.update(&(out_lits.len() as u64).to_le_bytes());
    for &lit in out_lits {
        h.update(&lit.to_le_bytes());
    }
    h.finalize()
}

/// S3 dependency-injected extension checker callback (zero reverse Cargo dependencies).
pub type ExtCheckerFn = fn(
    fuel: &mut u64,
    slot_id: u8,
    witness_digest: &[u8; 32],
    args: &[u8],
    out_lits: &[u32],
) -> bool;

#[derive(Copy, Clone)]
pub struct ExtChecker {
    pub slot_id: u8,
    pub checker: ExtCheckerFn,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Gfc3Verdict {
    pub vc_sha256: [u8; 32],
    pub invoked_ext_mask: u16,
    pub res_cons_mask: u8,
    pub steps_executed: u32,
    pub fuel_remaining: u64,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
enum TermNode {
    BoolConst(bool),
    IntConst(u16),
    Var {
        sort: u8,
        sym_id: u32,
    },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst {
        coeff_idx: u16,
        a: u32,
    },
    App {
        fn_id: u32,
        start: u16,
        len: u16,
    },
    AdtCtor {
        type_id: u32,
        ctor_tag: u32,
        start: u16,
        len: u16,
    },
    AdtProj {
        ctor_tag: u32,
        field_idx: u32,
        arg: u32,
    },
}

#[derive(Copy, Clone, Debug, Default)]
struct ClauseMeta {
    start: u16,
    len: u16,
    flags: u8,
    alive: bool,
}

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }
    const fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    fn read_u8(&mut self) -> Result<u8, Gfc3Error> {
        let b = *self.data.get(self.pos).ok_or(Gfc3Error::TruncatedPayload)?;
        self.pos += 1;
        Ok(b)
    }

    fn read_pv4(&mut self) -> Result<u32, Gfc3Error> {
        let (v, n) = decode_prefix_varint4(&self.data[self.pos..])?;
        self.pos += n;
        Ok(v)
    }

    fn read_bytes<const N: usize>(&mut self) -> Result<[u8; N], Gfc3Error> {
        if self.remaining() < N {
            return Err(Gfc3Error::TruncatedPayload);
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.pos..self.pos + N]);
        self.pos += N;
        Ok(out)
    }

    fn read_slice(&mut self, len: usize) -> Result<&'a [u8], Gfc3Error> {
        if self.remaining() < len {
            return Err(Gfc3Error::TruncatedPayload);
        }
        let s = &self.data[self.pos..self.pos + len];
        self.pos += len;
        Ok(s)
    }
}

fn charge(fuel: &mut u64, cost: u64) -> Result<(), Gfc3Error> {
    if *fuel < cost {
        return Err(Gfc3Error::QuotaExceeded);
    }
    *fuel -= cost;
    Ok(())
}

struct LinearForm {
    constant: I256,
    vars: [(u32, I256); CAP_LIN_VARS],
    len: usize,
}

impl LinearForm {
    const fn new() -> Self {
        Self {
            constant: I256::ZERO,
            vars: [(0, I256::ZERO); CAP_LIN_VARS],
            len: 0,
        }
    }

    fn add_const(&mut self, delta: I256) -> Result<(), Gfc3Error> {
        self.constant = self
            .constant
            .checked_add(delta)
            .ok_or(Gfc3Error::ArithmeticOverflow)?;
        Ok(())
    }

    fn add_var(&mut self, tid: u32, delta: I256) -> Result<(), Gfc3Error> {
        if delta.is_zero() {
            return Ok(());
        }
        for i in 0..self.len {
            if self.vars[i].0 == tid {
                self.vars[i].1 = self.vars[i]
                    .1
                    .checked_add(delta)
                    .ok_or(Gfc3Error::ArithmeticOverflow)?;
                return Ok(());
            }
        }
        if self.len >= CAP_LIN_VARS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        self.vars[self.len] = (tid, delta);
        self.len += 1;
        Ok(())
    }

    fn all_vars_zero(&self) -> bool {
        self.vars[..self.len].iter().all(|(_, c)| c.is_zero())
    }
}

struct State {
    terms: [TermNode; CAP_TERMS],
    term_count: usize,
    consts: [I256; CAP_CONSTS],
    const_count: usize,
    term_args: [u32; CAP_ARGS],
    arg_count: usize,
    clauses: [ClauseMeta; CAP_CLAUSES],
    clause_count: usize,
    input_clause_count: usize,
    clause_lits: [u32; CAP_LITS],
    lit_count: usize,
}

impl State {
    const fn new() -> Self {
        Self {
            terms: [TermNode::BoolConst(false); CAP_TERMS],
            term_count: 0,
            consts: [I256::ZERO; CAP_CONSTS],
            const_count: 0,
            term_args: [0; CAP_ARGS],
            arg_count: 0,
            clauses: [ClauseMeta {
                start: 0,
                len: 0,
                flags: 0,
                alive: false,
            }; CAP_CLAUSES],
            clause_count: 0,
            input_clause_count: 0,
            clause_lits: [0; CAP_LITS],
            lit_count: 0,
        }
    }

    fn push_const(&mut self, v: I256) -> Result<u16, Gfc3Error> {
        if self.const_count >= CAP_CONSTS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let idx = self.const_count as u16;
        self.consts[self.const_count] = v;
        self.const_count += 1;
        Ok(idx)
    }

    fn push_clause(&mut self, lits: &[u32], flags: u8) -> Result<(), Gfc3Error> {
        if self.clause_count >= CAP_CLAUSES || self.lit_count + lits.len() > CAP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let start = self.lit_count as u16;
        self.clause_lits[self.lit_count..self.lit_count + lits.len()].copy_from_slice(lits);
        self.lit_count += lits.len();
        self.clauses[self.clause_count] = ClauseMeta {
            start,
            len: lits.len() as u16,
            flags,
            alive: true,
        };
        self.clause_count += 1;
        Ok(())
    }

    fn get_clause(&self, cid: u32) -> Result<&[u32], Gfc3Error> {
        if cid == 0 || (cid as usize) > self.clause_count {
            return Err(Gfc3Error::InvalidClauseRef(cid));
        }
        let meta = self.clauses[(cid - 1) as usize];
        if !meta.alive {
            return Err(Gfc3Error::InvalidClauseRef(cid));
        }
        let s = meta.start as usize;
        Ok(&self.clause_lits[s..s + meta.len as usize])
    }

    fn check_lit(&self, lit: u32) -> Result<(), Gfc3Error> {
        if ((lit >> 1) as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        Ok(())
    }

    fn term_sort(&self, tid: u32) -> Option<u8> {
        match self.terms[tid as usize] {
            TermNode::BoolConst(_) | TermNode::Not(_) | TermNode::Eq(_, _) | TermNode::Le(_, _) => {
                Some(0)
            }
            TermNode::IntConst(_) | TermNode::Add(_, _) | TermNode::MulConst { .. } => Some(1),
            TermNode::AdtCtor { .. } => Some(2),
            TermNode::Var { sort, .. } => Some(sort),
            TermNode::App { .. } | TermNode::AdtProj { .. } => None,
        }
    }

    fn require_sort(&self, tid: u32, expected: u8) -> Result<(), Gfc3Error> {
        match self.term_sort(tid) {
            Some(s) if s != expected => Err(Gfc3Error::InvalidSort(s)),
            _ => Ok(()),
        }
    }

    fn unit_eq(&self, cid: u32) -> Result<(u32, u32), Gfc3Error> {
        let lits = self.get_clause(cid)?;
        if lits.len() != 1 || (lits[0] & 1) != 0 {
            return Err(Gfc3Error::EqChainFailed);
        }
        match self.terms[(lits[0] >> 1) as usize] {
            TermNode::Eq(a, b) => Ok((a, b)),
            _ => Err(Gfc3Error::EqChainFailed),
        }
    }

    fn find_eq_term(&self, a: u32, b: u32) -> Option<u32> {
        for (i, &node) in self.terms.iter().enumerate().take(self.term_count) {
            if let TermNode::Eq(x, y) = node
                && ((x == a && y == b) || (x == b && y == a))
            {
                return Some(i as u32);
            }
        }
        None
    }

    fn accumulate_linear(
        &self,
        root: u32,
        scale: I256,
        lf: &mut LinearForm,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        let mut stack = [(0u32, I256::ZERO); CAP_LIN_STACK];
        stack[0] = (root, scale);
        let mut sp = 1usize;
        while sp > 0 {
            sp -= 1;
            let (tid, sc) = stack[sp];
            charge(fuel, 1)?;
            if sc.is_zero() {
                continue;
            }
            match self.terms[tid as usize] {
                TermNode::IntConst(ci) => {
                    let prod = self.consts[ci as usize]
                        .checked_mul(sc)
                        .ok_or(Gfc3Error::ArithmeticOverflow)?;
                    lf.add_const(prod)?;
                }
                TermNode::Add(a, b) => {
                    if sp + 2 > CAP_LIN_STACK {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    stack[sp] = (a, sc);
                    stack[sp + 1] = (b, sc);
                    sp += 2;
                }
                TermNode::MulConst { coeff_idx, a } => {
                    let nsc = self.consts[coeff_idx as usize]
                        .checked_mul(sc)
                        .ok_or(Gfc3Error::ArithmeticOverflow)?;
                    if sp + 1 > CAP_LIN_STACK {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    stack[sp] = (a, nsc);
                    sp += 1;
                }
                _ => lf.add_var(tid, sc)?,
            }
        }
        Ok(())
    }

    fn parse_section1(&mut self, cur: &mut Cursor<'_>, fuel: &mut u64) -> Result<(), Gfc3Error> {
        let n = cur.read_pv4()? as usize;
        if n > CAP_TERMS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        for tid in 0..n {
            charge(fuel, 1)?;
            let tag = cur.read_u8()?;
            let tid_u32 = tid as u32;
            let read_child = |c: &mut Cursor<'_>| -> Result<u32, Gfc3Error> {
                let ch = c.read_pv4()?;
                if ch >= tid_u32 {
                    return Err(Gfc3Error::TermCycleOrOob);
                }
                Ok(ch)
            };
            self.terms[tid] = match tag {
                TERM_BOOL_CONST => match cur.read_u8()? {
                    0 => TermNode::BoolConst(false),
                    1 => TermNode::BoolConst(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                TERM_I256_CONST => {
                    let idx = self.push_const(I256::from_le_bytes(cur.read_bytes::<32>()?))?;
                    TermNode::IntConst(idx)
                }
                TERM_I64_CONST => {
                    let v = i64::from_le_bytes(cur.read_bytes::<8>()?);
                    let idx = self.push_const(I256::from_i64(v))?;
                    TermNode::IntConst(idx)
                }
                TERM_VAR => {
                    let sort = cur.read_u8()?;
                    if sort > 2 {
                        return Err(Gfc3Error::InvalidSort(sort));
                    }
                    let sym_id = cur.read_pv4()?;
                    TermNode::Var { sort, sym_id }
                }
                TERM_NOT => {
                    let a = read_child(cur)?;
                    self.require_sort(a, 0)?;
                    TermNode::Not(a)
                }
                TERM_EQ => TermNode::Eq(read_child(cur)?, read_child(cur)?),
                TERM_LE => {
                    let (a, b) = (read_child(cur)?, read_child(cur)?);
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    TermNode::Le(a, b)
                }
                TERM_ADD => {
                    let (a, b) = (read_child(cur)?, read_child(cur)?);
                    self.require_sort(a, 1)?;
                    self.require_sort(b, 1)?;
                    TermNode::Add(a, b)
                }
                TERM_MUL_CONST => {
                    let coeff_idx =
                        self.push_const(I256::from_le_bytes(cur.read_bytes::<32>()?))?;
                    let a = read_child(cur)?;
                    self.require_sort(a, 1)?;
                    TermNode::MulConst { coeff_idx, a }
                }
                TERM_APP => {
                    let fn_id = cur.read_pv4()?;
                    let arity = cur.read_pv4()? as usize;
                    if self.arg_count + arity > CAP_ARGS {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    let start = self.arg_count as u16;
                    for _ in 0..arity {
                        charge(fuel, 1)?;
                        self.term_args[self.arg_count] = read_child(cur)?;
                        self.arg_count += 1;
                    }
                    TermNode::App {
                        fn_id,
                        start,
                        len: arity as u16,
                    }
                }
                TERM_ADT_CTOR => {
                    let type_id = cur.read_pv4()?;
                    let ctor_tag = cur.read_pv4()?;
                    let arity = cur.read_pv4()? as usize;
                    if self.arg_count + arity > CAP_ARGS {
                        return Err(Gfc3Error::CapacityExceeded);
                    }
                    let start = self.arg_count as u16;
                    for _ in 0..arity {
                        charge(fuel, 1)?;
                        self.term_args[self.arg_count] = read_child(cur)?;
                        self.arg_count += 1;
                    }
                    TermNode::AdtCtor {
                        type_id,
                        ctor_tag,
                        start,
                        len: arity as u16,
                    }
                }
                TERM_ADT_PROJ => {
                    let ctor_tag = cur.read_pv4()?;
                    let field_idx = cur.read_pv4()?;
                    TermNode::AdtProj {
                        ctor_tag,
                        field_idx,
                        arg: read_child(cur)?,
                    }
                }
                t => return Err(Gfc3Error::InvalidTermTag(t)),
            };
        }
        self.term_count = n;
        Ok(())
    }

    fn parse_section2(&mut self, cur: &mut Cursor<'_>, fuel: &mut u64) -> Result<(), Gfc3Error> {
        let n = cur.read_pv4()? as usize;
        if n > CAP_CLAUSES {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut buf = [0u32; CAP_STEP_LITS];
        for _ in 0..n {
            charge(fuel, 1)?;
            let flags = cur.read_u8()?;
            if flags & !CLAUSE_FLAG_IS_PREMISE != 0 {
                return Err(Gfc3Error::InvalidClauseFlags(flags));
            }
            let lc = cur.read_pv4()? as usize;
            if lc > CAP_STEP_LITS {
                return Err(Gfc3Error::CapacityExceeded);
            }
            for slot in buf.iter_mut().take(lc) {
                charge(fuel, 1)?;
                let lit = cur.read_pv4()?;
                self.check_lit(lit)?;
                *slot = lit;
            }
            self.push_clause(&buf[..lc], flags)?;
        }
        self.input_clause_count = n;
        Ok(())
    }

    fn exec_rup(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lc = cur.read_pv4()? as usize;
        if lc > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut lits = [0u32; CAP_STEP_LITS];
        let mut assign = [0u8; CAP_TERMS]; // 0=unset, 1=pos true, 2=neg true
        let mut conflict = false;
        for slot in lits.iter_mut().take(lc) {
            charge(fuel, 1)?;
            let lit = cur.read_pv4()?;
            self.check_lit(lit)?;
            *slot = lit;
            let tid = (lit >> 1) as usize;
            let want_false = if (lit & 1) == 0 { 2u8 } else { 1u8 };
            if assign[tid] == 0 {
                assign[tid] = want_false;
            } else if assign[tid] != want_false {
                conflict = true;
            }
        }
        let hc = cur.read_pv4()? as usize;
        for h_idx in 0..hc {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            if conflict {
                return Err(Gfc3Error::RupCheckFailed);
            }
            let cl = self.get_clause(cid)?;
            let mut unit_lit: Option<u32> = None;
            let mut unassigned = 0u32;
            for &lit in cl {
                charge(fuel, 1)?;
                let tid = (lit >> 1) as usize;
                let true_val = if (lit & 1) == 0 { 1u8 } else { 2u8 };
                if assign[tid] == true_val {
                    return Err(Gfc3Error::RupCheckFailed);
                } else if assign[tid] == 0 {
                    unit_lit = Some(lit);
                    unassigned += 1;
                    if unassigned > 1 {
                        return Err(Gfc3Error::RupCheckFailed);
                    }
                }
            }
            match unit_lit {
                None => {
                    if h_idx + 1 != hc {
                        return Err(Gfc3Error::RupCheckFailed);
                    }
                    conflict = true;
                }
                Some(u) => {
                    assign[(u >> 1) as usize] = if (u & 1) == 0 { 1 } else { 2 };
                }
            }
        }
        if !conflict {
            return Err(Gfc3Error::RupCheckFailed);
        }
        self.push_clause(&lits[..lc], 0)?;
        Ok(lc == 0)
    }

    fn exec_eq_chain(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let target_tid = cur.read_pv4()?;
        if (target_tid as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        let TermNode::Eq(lhs, rhs) = self.terms[target_tid as usize] else {
            return Err(Gfc3Error::EqChainFailed);
        };
        let hops = cur.read_pv4()? as usize;
        if sub5 == 0 {
            let mut cur_t = lhs;
            for _ in 0..hops {
                charge(fuel, 1)?;
                let (a, b) = self.unit_eq(cur.read_pv4()?)?;
                if cur_t == a {
                    cur_t = b;
                } else if cur_t == b {
                    cur_t = a;
                } else {
                    return Err(Gfc3Error::EqChainFailed);
                }
            }
            if cur_t != rhs {
                return Err(Gfc3Error::EqChainFailed);
            }
        } else {
            let mut pairs = [(0u32, 0u32); CAP_STEP_LITS];
            let pair_len = match (self.terms[lhs as usize], self.terms[rhs as usize]) {
                (TermNode::Not(a), TermNode::Not(b)) => {
                    pairs[0] = (a, b);
                    1
                }
                (TermNode::Eq(a1, a2), TermNode::Eq(b1, b2))
                | (TermNode::Le(a1, a2), TermNode::Le(b1, b2))
                | (TermNode::Add(a1, a2), TermNode::Add(b1, b2)) => {
                    pairs[0] = (a1, b1);
                    pairs[1] = (a2, b2);
                    2
                }
                (
                    TermNode::MulConst {
                        coeff_idx: c1,
                        a: a1,
                    },
                    TermNode::MulConst {
                        coeff_idx: c2,
                        a: a2,
                    },
                ) if self.consts[c1 as usize] == self.consts[c2 as usize] => {
                    pairs[0] = (a1, a2);
                    1
                }
                (
                    TermNode::AdtProj {
                        ctor_tag: t1,
                        field_idx: f1,
                        arg: a1,
                    },
                    TermNode::AdtProj {
                        ctor_tag: t2,
                        field_idx: f2,
                        arg: a2,
                    },
                ) if t1 == t2 && f1 == f2 => {
                    pairs[0] = (a1, a2);
                    1
                }
                (
                    TermNode::App {
                        fn_id: f1,
                        start: s1,
                        len: l1,
                    },
                    TermNode::App {
                        fn_id: f2,
                        start: s2,
                        len: l2,
                    },
                ) if f1 == f2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    for i in 0..l1 as usize {
                        pairs[i] = (
                            self.term_args[s1 as usize + i],
                            self.term_args[s2 as usize + i],
                        );
                    }
                    l1 as usize
                }
                (
                    TermNode::AdtCtor {
                        type_id: ty1,
                        ctor_tag: c1,
                        start: s1,
                        len: l1,
                    },
                    TermNode::AdtCtor {
                        type_id: ty2,
                        ctor_tag: c2,
                        start: s2,
                        len: l2,
                    },
                ) if ty1 == ty2 && c1 == c2 && l1 == l2 && (l1 as usize) <= CAP_STEP_LITS => {
                    for i in 0..l1 as usize {
                        pairs[i] = (
                            self.term_args[s1 as usize + i],
                            self.term_args[s2 as usize + i],
                        );
                    }
                    l1 as usize
                }
                _ => return Err(Gfc3Error::EqChainFailed),
            };
            if hops != pair_len {
                return Err(Gfc3Error::EqChainFailed);
            }
            for &(al, ar) in &pairs[..pair_len] {
                charge(fuel, 1)?;
                let cid = cur.read_pv4()?;
                if cid == 0 {
                    if al != ar {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                } else {
                    let (a, b) = self.unit_eq(cid)?;
                    if !((a == al && b == ar) || (a == ar && b == al)) {
                        return Err(Gfc3Error::EqChainFailed);
                    }
                }
            }
        }
        self.push_clause(&[target_tid << 1], 0)
    }

    fn exec_adt_rule(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let lhs = cur.read_pv4()?;
        let rhs = cur.read_pv4()?;
        if (lhs as usize) >= self.term_count || (rhs as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        charge(fuel, 1)?;
        let (
            TermNode::AdtCtor {
                type_id: ty1,
                ctor_tag: c1,
                start: s1,
                len: l1,
            },
            TermNode::AdtCtor {
                type_id: ty2,
                ctor_tag: c2,
                start: s2,
                len: l2,
            },
        ) = (self.terms[lhs as usize], self.terms[rhs as usize])
        else {
            return Err(Gfc3Error::AdtRuleFailed);
        };
        if ty1 != ty2 {
            return Err(Gfc3Error::AdtRuleFailed);
        }
        let eq_parent = self
            .find_eq_term(lhs, rhs)
            .ok_or(Gfc3Error::AdtRuleFailed)?;
        if sub5 == 0 {
            if c1 == c2 {
                return Err(Gfc3Error::AdtRuleFailed);
            }
            self.push_clause(&[(eq_parent << 1) | 1], 0)
        } else {
            let field_idx = cur.read_pv4()? as usize;
            if c1 != c2 || l1 != l2 || field_idx >= l1 as usize {
                return Err(Gfc3Error::AdtRuleFailed);
            }
            let fl = self.term_args[s1 as usize + field_idx];
            let fr = self.term_args[s2 as usize + field_idx];
            let eq_field = self.find_eq_term(fl, fr).ok_or(Gfc3Error::AdtRuleFailed)?;
            self.push_clause(&[(eq_parent << 1) | 1, eq_field << 1], 0)
        }
    }

    fn exec_farkas(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<bool, Gfc3Error> {
        if sub5 > 1 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let pair_count = cur.read_pv4()? as usize;
        if pair_count == 0 {
            return Err(Gfc3Error::FarkasFailed);
        }
        let mut lf = LinearForm::new();
        for _ in 0..pair_count {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            let coeff = I256::from_le_bytes(cur.read_bytes::<32>()?);
            if !coeff.is_pos() {
                return Err(Gfc3Error::FarkasNonPositiveCoeff);
            }
            let neg_coeff = coeff.checked_neg().ok_or(Gfc3Error::ArithmeticOverflow)?;
            let cl = self.get_clause(cid)?;
            if cl.len() != 1 {
                return Err(Gfc3Error::FarkasFailed);
            }
            let lit = cl[0];
            let neg = (lit & 1) == 1;
            match self.terms[(lit >> 1) as usize] {
                TermNode::Le(a, b) if !neg => {
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                TermNode::Le(a, b) => {
                    self.accumulate_linear(b, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(a, neg_coeff, &mut lf, fuel)?;
                    lf.add_const(coeff)?;
                }
                TermNode::Eq(a, b) if !neg => {
                    self.accumulate_linear(a, coeff, &mut lf, fuel)?;
                    self.accumulate_linear(b, neg_coeff, &mut lf, fuel)?;
                }
                _ => return Err(Gfc3Error::FarkasFailed),
            }
        }
        if sub5 == 0 {
            if !lf.all_vars_zero() || !lf.constant.is_pos() {
                return Err(Gfc3Error::FarkasFailed);
            }
            self.push_clause(&[], 0)?;
            Ok(true)
        } else {
            let out_tid = cur.read_pv4()?;
            if (out_tid as usize) >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            let TermNode::Le(oa, ob) = self.terms[out_tid as usize] else {
                return Err(Gfc3Error::FarkasFailed);
            };
            self.accumulate_linear(oa, I256::NEG_ONE, &mut lf, fuel)?;
            self.accumulate_linear(ob, I256::ONE, &mut lf, fuel)?;
            if !lf.all_vars_zero() || lf.constant.is_neg() {
                return Err(Gfc3Error::FarkasFailed);
            }
            self.push_clause(&[out_tid << 1], 0)?;
            Ok(false)
        }
    }

    fn exec_anti_taut(
        &self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        #[derive(Copy, Clone, PartialEq, Eq)]
        enum Val {
            Unset,
            Bool(bool),
            Int(I256),
            AdtVar(u32),
            AdtCtor(u32),
        }
        let mut vals = [Val::Unset; CAP_TERMS];
        let assign_count = cur.read_pv4()? as usize;
        for _ in 0..assign_count {
            charge(fuel, 1)?;
            let var_tid = cur.read_pv4()? as usize;
            if var_tid >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            let TermNode::Var { sort, .. } = self.terms[var_tid] else {
                return Err(Gfc3Error::AntiTautFailed);
            };
            let kind = cur.read_u8()?;
            if kind != sort || vals[var_tid] != Val::Unset {
                return Err(Gfc3Error::AntiTautFailed);
            }
            vals[var_tid] = match kind {
                0 => match cur.read_u8()? {
                    0 => Val::Bool(false),
                    1 => Val::Bool(true),
                    v => return Err(Gfc3Error::InvalidBoolConst(v)),
                },
                1 => Val::Int(I256::from_le_bytes(cur.read_bytes::<32>()?)),
                2 => Val::AdtVar(cur.read_pv4()?),
                k => return Err(Gfc3Error::InvalidSort(k)),
            };
        }
        for i in 0..self.term_count {
            charge(fuel, 1)?;
            vals[i] = match self.terms[i] {
                TermNode::BoolConst(b) => Val::Bool(b),
                TermNode::IntConst(ci) => Val::Int(self.consts[ci as usize]),
                TermNode::Var { .. } => vals[i],
                TermNode::Not(a) => match vals[a as usize] {
                    Val::Bool(b) => Val::Bool(!b),
                    _ => Val::Unset,
                },
                TermNode::Eq(a, b) => {
                    let mut stack = [(vals[a as usize], vals[b as usize]); CAP_LIN_STACK];
                    let mut sp = 1usize;
                    let mut res = Some(true);
                    while sp > 0 {
                        sp -= 1;
                        charge(fuel, 1)?;
                        match stack[sp] {
                            (Val::Unset, _)
                            | (_, Val::Unset)
                            | (Val::AdtVar(_), Val::AdtCtor(_))
                            | (Val::AdtCtor(_), Val::AdtVar(_)) => {
                                res = None;
                                break;
                            }
                            (Val::Bool(x), Val::Bool(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::Int(x), Val::Int(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::AdtVar(x), Val::AdtVar(y)) => {
                                if x != y {
                                    res = Some(false);
                                    break;
                                }
                            }
                            (Val::AdtCtor(t1), Val::AdtCtor(t2)) if t1 == t2 => {}
                            (Val::AdtCtor(t1), Val::AdtCtor(t2)) => {
                                let (
                                    TermNode::AdtCtor {
                                        type_id: ty1,
                                        ctor_tag: c1,
                                        start: s1,
                                        len: l1,
                                    },
                                    TermNode::AdtCtor {
                                        type_id: ty2,
                                        ctor_tag: c2,
                                        start: s2,
                                        len: l2,
                                    },
                                ) = (self.terms[t1 as usize], self.terms[t2 as usize])
                                else {
                                    res = None;
                                    break;
                                };
                                if ty1 != ty2 || c1 != c2 || l1 != l2 {
                                    res = Some(false);
                                    break;
                                }
                                for j in 0..l1 as usize {
                                    if sp >= CAP_LIN_STACK {
                                        return Err(Gfc3Error::CapacityExceeded);
                                    }
                                    stack[sp] = (
                                        vals[self.term_args[s1 as usize + j] as usize],
                                        vals[self.term_args[s2 as usize + j] as usize],
                                    );
                                    sp += 1;
                                }
                            }
                            _ => {
                                res = Some(false);
                                break;
                            }
                        }
                    }
                    res.map_or(Val::Unset, Val::Bool)
                }
                TermNode::Le(a, b) => match (vals[a as usize], vals[b as usize]) {
                    (Val::Int(x), Val::Int(y)) => Val::Bool(x <= y),
                    _ => Val::Unset,
                },
                TermNode::Add(a, b) => match (vals[a as usize], vals[b as usize]) {
                    (Val::Int(x), Val::Int(y)) => {
                        Val::Int(x.checked_add(y).ok_or(Gfc3Error::ArithmeticOverflow)?)
                    }
                    _ => Val::Unset,
                },
                TermNode::MulConst { coeff_idx, a } => match vals[a as usize] {
                    Val::Int(x) => Val::Int(
                        self.consts[coeff_idx as usize]
                            .checked_mul(x)
                            .ok_or(Gfc3Error::ArithmeticOverflow)?,
                    ),
                    _ => Val::Unset,
                },
                TermNode::AdtCtor { start, len, .. } => {
                    let args = &self.term_args[start as usize..start as usize + len as usize];
                    if args.iter().all(|&a| vals[a as usize] != Val::Unset) {
                        Val::AdtCtor(i as u32)
                    } else {
                        Val::Unset
                    }
                }
                TermNode::App { .. } | TermNode::AdtProj { .. } => Val::Unset,
            };
        }
        for c in 0..self.input_clause_count {
            let meta = self.clauses[c];
            if (meta.flags & CLAUSE_FLAG_IS_PREMISE) == 0 {
                continue;
            }
            let s = meta.start as usize;
            let lits = &self.clause_lits[s..s + meta.len as usize];
            let sat = lits.iter().any(|&lit| {
                let want = (lit & 1) == 0;
                vals[(lit >> 1) as usize] == Val::Bool(want)
            });
            if !sat {
                return Err(Gfc3Error::AntiTautFailed);
            }
        }
        Ok(())
    }

    fn exec_del(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
    ) -> Result<(), Gfc3Error> {
        if sub5 != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let n = cur.read_pv4()? as usize;
        for _ in 0..n {
            charge(fuel, 1)?;
            let cid = cur.read_pv4()?;
            if cid == 0 || (cid as usize) > self.clause_count {
                return Err(Gfc3Error::InvalidClauseRef(cid));
            }
            let meta = &mut self.clauses[(cid - 1) as usize];
            if !meta.alive {
                return Err(Gfc3Error::InvalidClauseRef(cid));
            }
            meta.alive = false;
        }
        Ok(())
    }

    fn exec_ext_call(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
        exts: &[ExtChecker],
        invoked_ext_mask: &mut u16,
    ) -> Result<bool, Gfc3Error> {
        if sub5 >= 16 {
            return Err(Gfc3Error::InvalidExtSlot(sub5));
        }
        let arg_len = cur.read_pv4()? as usize;
        let args = cur.read_slice(arg_len)?;
        let out_lc = cur.read_pv4()? as usize;
        if out_lc > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        let mut out_lits = [0u32; CAP_STEP_LITS];
        for slot in out_lits.iter_mut().take(out_lc) {
            charge(fuel, 1)?;
            let lit = cur.read_pv4()?;
            self.check_lit(lit)?;
            *slot = lit;
        }
        let ext = exts
            .iter()
            .find(|e| e.slot_id == sub5)
            .ok_or(Gfc3Error::ExtCheckerMissing(sub5))?;
        let digest = compute_ext_witness_digest(sub5, args, &out_lits[..out_lc]);
        charge(fuel, 1)?;
        if !(ext.checker)(fuel, sub5, &digest, args, &out_lits[..out_lc]) {
            return Err(Gfc3Error::ExtCheckFailed(sub5));
        }
        *invoked_ext_mask |= 1u16 << sub5;
        self.push_clause(&out_lits[..out_lc], 0)?;
        Ok(out_lc == 0)
    }

    fn exec_res_cons(
        &mut self,
        cur: &mut Cursor<'_>,
        sub5: u8,
        fuel: &mut u64,
        res_cons_mask: &mut u8,
    ) -> Result<(), Gfc3Error> {
        if sub5 == 0 || (sub5 & !0x07) != 0 {
            return Err(Gfc3Error::InvalidStepSub5(sub5));
        }
        let in_count = cur.read_pv4()? as usize;
        let mut in_terms = [0u32; CAP_STEP_LITS];
        if in_count > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        for slot in in_terms.iter_mut().take(in_count) {
            let t = cur.read_pv4()?;
            if (t as usize) >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            *slot = t;
        }
        let out_count = cur.read_pv4()? as usize;
        let mut out_terms = [0u32; CAP_STEP_LITS];
        if out_count > CAP_STEP_LITS {
            return Err(Gfc3Error::CapacityExceeded);
        }
        for slot in out_terms.iter_mut().take(out_count) {
            let t = cur.read_pv4()?;
            if (t as usize) >= self.term_count {
                return Err(Gfc3Error::TermCycleOrOob);
            }
            *slot = t;
        }
        let budget_term = cur.read_pv4()?;
        if (budget_term as usize) >= self.term_count {
            return Err(Gfc3Error::TermCycleOrOob);
        }
        let proof_cid = cur.read_pv4()?;
        let cl = self.get_clause(proof_cid)?;
        if cl.len() != 1 || (cl[0] & 1) != 0 {
            return Err(Gfc3Error::ResConsFailed);
        }
        let lit = cl[0];
        let (lhs, rhs) = match self.terms[(lit >> 1) as usize] {
            TermNode::Le(a, b) | TermNode::Eq(a, b) => (a, b),
            _ => return Err(Gfc3Error::ResConsFailed),
        };
        let mut lf = LinearForm::new();
        self.accumulate_linear(lhs, I256::ONE, &mut lf, fuel)?;
        self.accumulate_linear(rhs, I256::NEG_ONE, &mut lf, fuel)?;
        // Subtract expected obligation so `lf - target == const >= 0` proves `target <= lf <= 0`.
        if sub5 == 0x01 {
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        } else if (sub5 & 0x02) != 0 {
            for &t in &out_terms[..out_count] {
                self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
            }
            for &t in &in_terms[..in_count] {
                self.accumulate_linear(t, I256::ONE, &mut lf, fuel)?;
            }
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        } else {
            for &t in &out_terms[..out_count] {
                self.accumulate_linear(t, I256::NEG_ONE, &mut lf, fuel)?;
            }
            self.accumulate_linear(budget_term, I256::ONE, &mut lf, fuel)?;
        }
        if !lf.all_vars_zero() || lf.constant.is_neg() {
            return Err(Gfc3Error::ResConsFailed);
        }
        *res_cons_mask |= sub5;
        self.push_clause(&[lit], 0)
    }
}

/// Verify a `GFC3-v1 Raw` proof with zero extensions registered (fail-closed on `EXT_CALL`).
pub fn verify_gfc3(input: &[u8], artifact_sha256: &[u8; 32]) -> Result<Gfc3Verdict, Gfc3Error> {
    verify_gfc3_with_ext(input, artifact_sha256, &[])
}

/// Verify a `GFC3-v1 Raw` proof with optional S3 extension checkers injected.
pub fn verify_gfc3_with_ext(
    input: &[u8],
    artifact_sha256: &[u8; 32],
    exts: &[ExtChecker],
) -> Result<Gfc3Verdict, Gfc3Error> {
    let hdr = Gfc3Header::parse(input)?;
    if hdr.payload_len == 0 {
        return Err(Gfc3Error::EmptyPayload);
    }
    let expected_len = GFC3_HEADER_LEN + hdr.payload_len as usize;
    if input.len() < expected_len {
        return Err(Gfc3Error::TruncatedPayload);
    }
    if input.len() > expected_len {
        return Err(Gfc3Error::TrailingBytes);
    }

    let payload = &input[GFC3_HEADER_LEN..];
    let mut fuel = hdr.quota();
    let mut cur = Cursor::new(payload);
    let mut st = State::new();

    st.parse_section1(&mut cur, &mut fuel)?;
    let sec1_end = cur.pos;
    st.parse_section2(&mut cur, &mut fuel)?;
    let sec2_end = cur.pos;

    let vc_sha256 = compute_vc_sha256(&payload[..sec1_end], &payload[sec1_end..sec2_end]);
    let header_prefix = hdr.prefix_bytes();
    if compute_cert_sha256(
        artifact_sha256,
        &header_prefix,
        &vc_sha256,
        &payload[sec2_end..],
    ) != hdr.payload_sha256
    {
        return Err(Gfc3Error::TargetDigestMismatch);
    }

    let mut derived_empty = false;
    let mut seen_anti_taut = false;
    let mut invoked_ext_mask = 0u16;
    let mut res_cons_mask = 0u8;
    let mut steps_executed = 0u32;

    while cur.remaining() > 0 {
        charge(&mut fuel, 1)?;
        steps_executed = steps_executed.saturating_add(1);
        let tag = cur.read_u8()?;
        let op = tag >> 5;
        let sub5 = tag & 0x1F;
        match op {
            OP_RUP_ADD => {
                if st.exec_rup(&mut cur, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_EQ_CHAIN => st.exec_eq_chain(&mut cur, sub5, &mut fuel)?,
            OP_ADT_RULE => st.exec_adt_rule(&mut cur, sub5, &mut fuel)?,
            OP_FARKAS_I256 => {
                if st.exec_farkas(&mut cur, sub5, &mut fuel)? {
                    derived_empty = true;
                }
            }
            OP_ANTI_TAUT => {
                st.exec_anti_taut(&mut cur, sub5, &mut fuel)?;
                seen_anti_taut = true;
            }
            OP_DEL => st.exec_del(&mut cur, sub5, &mut fuel)?,
            OP_EXT_CALL => {
                if st.exec_ext_call(&mut cur, sub5, &mut fuel, exts, &mut invoked_ext_mask)? {
                    derived_empty = true;
                }
            }
            OP_RES_CONS => st.exec_res_cons(&mut cur, sub5, &mut fuel, &mut res_cons_mask)?,
            _ => unreachable!(),
        }
    }

    if !derived_empty {
        return Err(Gfc3Error::EmptyClauseNotDerived);
    }
    if (hdr.flags & GFC3_FLAG_REQ_ANTI_TAUT) != 0 && !seen_anti_taut {
        return Err(Gfc3Error::MissingAntiTaut);
    }

    Ok(Gfc3Verdict {
        vc_sha256,
        invoked_ext_mask,
        res_cons_mask,
        steps_executed,
        fuel_remaining: fuel,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Buf {
        data: [u8; 4096],
        len: usize,
    }
    impl Buf {
        fn new() -> Self {
            Self {
                data: [0; 4096],
                len: 0,
            }
        }
        fn u8(&mut self, v: u8) {
            self.data[self.len] = v;
            self.len += 1;
        }
        fn bytes(&mut self, s: &[u8]) {
            self.data[self.len..self.len + s.len()].copy_from_slice(s);
            self.len += s.len();
        }
        fn pv4(&mut self, v: u32) {
            let mut b = [0u8; 4];
            let n = encode_prefix_varint4(v, &mut b).unwrap();
            self.bytes(&b[..n]);
        }
        fn slice(&self) -> &[u8] {
            &self.data[..self.len]
        }
    }

    fn build_proof(flags: u16, artifact: &[u8; 32], sec1: &[u8], sec2: &[u8], sec3: &[u8]) -> Buf {
        let mut out = Buf::new();
        let vc = compute_vc_sha256(sec1, sec2);
        let mut hdr = Gfc3Header {
            version: GFC3_VERSION,
            flags,
            payload_len: (sec1.len() + sec2.len() + sec3.len()) as u32,
            payload_sha256: [0u8; 32],
        };
        hdr.payload_sha256 = compute_cert_sha256(artifact, &hdr.prefix_bytes(), &vc, sec3);
        out.bytes(&hdr.to_bytes());
        out.bytes(sec1);
        out.bytes(sec2);
        out.bytes(sec3);
        out
    }

    fn lit(tid: u32, neg: bool) -> u32 {
        (tid << 1) | u32::from(neg)
    }

    #[test]
    fn header_parse_quota_and_rejections() {
        let hdr = Gfc3Header {
            version: GFC3_VERSION,
            flags: 1,
            payload_len: 1024,
            payload_sha256: [0xAB; 32],
        };
        let mut raw = hdr.to_bytes();
        let parsed = Gfc3Header::parse(&raw).expect("valid header");
        assert_eq!(parsed, hdr);
        assert_eq!(parsed.quota(), 16 * (48 + 1024));

        raw[0] = b'X';
        assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::InvalidMagic));
        raw[0] = b'G';
        raw[10..12].copy_from_slice(&0x0002u16.to_le_bytes());
        assert_eq!(Gfc3Header::parse(&raw), Err(Gfc3Error::ReservedFlagsSet(2)));
        raw[10..12].copy_from_slice(&0u16.to_le_bytes());
        raw[12..16].copy_from_slice(&(GFC3_MAX_PAYLOAD_LEN + 1).to_le_bytes());
        assert_eq!(
            Gfc3Header::parse(&raw),
            Err(Gfc3Error::PayloadTooLarge(GFC3_MAX_PAYLOAD_LEN + 1))
        );
    }

    #[test]
    fn prefix_varint4_canonical_and_rejections() {
        for &v in &[
            0u32,
            127,
            128,
            16_383,
            16_384,
            2_097_151,
            2_097_152,
            PREFIX_VARINT4_MAX,
        ] {
            let mut buf = [0u8; 4];
            let n = encode_prefix_varint4(v, &mut buf).expect("encode");
            assert_eq!(decode_prefix_varint4(&buf[..n]), Ok((v, n)));
        }
        assert_eq!(
            decode_prefix_varint4(&[0x00, 0x01, 0x02, 0x03]),
            Err(Gfc3Error::InvalidVarintTag)
        );
        assert_eq!(
            decode_prefix_varint4(&[0x02, 0x00]),
            Err(Gfc3Error::OverlongVarint)
        );
        assert_eq!(
            decode_prefix_varint4(&[0xFC, 0xFF, 0x00]),
            Err(Gfc3Error::OverlongVarint)
        );
    }

    #[test]
    fn op_rup_add_del_and_anti_taut() {
        let art = [0x11; 32];
        // Terms: 0=BoolVar(p), 1=BoolVar(q)
        let mut s1 = Buf::new();
        s1.pv4(2);
        s1.u8(TERM_VAR);
        s1.u8(0);
        s1.pv4(0);
        s1.u8(TERM_VAR);
        s1.u8(0);
        s1.pv4(1);
        // Clauses: c1=[p] (premise), c2=[!p, q], c3=[!q]
        let mut s2 = Buf::new();
        s2.pv4(3);
        s2.u8(CLAUSE_FLAG_IS_PREMISE);
        s2.pv4(1);
        s2.pv4(lit(0, false));
        s2.u8(0);
        s2.pv4(2);
        s2.pv4(lit(0, true));
        s2.pv4(lit(1, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(1, true));
        // Steps: ANTI_TAUT(p=true), RUP_ADD [q] hints=[1,2], DEL [2], RUP_ADD [] hints=[4,3]
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_ANTI_TAUT, 0));
        s3.pv4(1);
        s3.pv4(0);
        s3.u8(0);
        s3.u8(1);
        s3.u8(step_tag(OP_RUP_ADD, 0));
        s3.pv4(1);
        s3.pv4(lit(1, false));
        s3.pv4(2);
        s3.pv4(1);
        s3.pv4(2);
        s3.u8(step_tag(OP_DEL, 0));
        s3.pv4(1);
        s3.pv4(2);
        s3.u8(step_tag(OP_RUP_ADD, 0));
        s3.pv4(0);
        s3.pv4(2);
        s3.pv4(4);
        s3.pv4(3);

        let proof = build_proof(
            GFC3_FLAG_REQ_ANTI_TAUT,
            &art,
            s1.slice(),
            s2.slice(),
            s3.slice(),
        );
        let v = verify_gfc3(proof.slice(), &art).expect("valid rup+del+anti_taut");
        assert_eq!(v.steps_executed, 4);

        // Reject missing ANTI_TAUT when flag is set
        let mut s3_no_at = Buf::new();
        s3_no_at.u8(step_tag(OP_RUP_ADD, 0));
        s3_no_at.pv4(0);
        s3_no_at.pv4(3);
        s3_no_at.pv4(1);
        s3_no_at.pv4(2);
        s3_no_at.pv4(3);
        let p_no_at = build_proof(
            GFC3_FLAG_REQ_ANTI_TAUT,
            &art,
            s1.slice(),
            s2.slice(),
            s3_no_at.slice(),
        );
        assert_eq!(
            verify_gfc3(p_no_at.slice(), &art),
            Err(Gfc3Error::MissingAntiTaut)
        );

        // Reject double DEL
        let mut s3_dbl = Buf::new();
        s3_dbl.u8(step_tag(OP_DEL, 0));
        s3_dbl.pv4(2);
        s3_dbl.pv4(2);
        s3_dbl.pv4(2);
        let p_dbl = build_proof(0, &art, s1.slice(), s2.slice(), s3_dbl.slice());
        assert_eq!(
            verify_gfc3(p_dbl.slice(), &art),
            Err(Gfc3Error::InvalidClauseRef(2))
        );

        // Reject dangling reference after DEL
        let mut s3_dang = Buf::new();
        s3_dang.u8(step_tag(OP_DEL, 0));
        s3_dang.pv4(1);
        s3_dang.pv4(2);
        s3_dang.u8(step_tag(OP_RUP_ADD, 0));
        s3_dang.pv4(0);
        s3_dang.pv4(3);
        s3_dang.pv4(1);
        s3_dang.pv4(2);
        s3_dang.pv4(3);
        let p_dang = build_proof(0, &art, s1.slice(), s2.slice(), s3_dang.slice());
        assert_eq!(
            verify_gfc3(p_dang.slice(), &art),
            Err(Gfc3Error::InvalidClauseRef(2))
        );

        // Reject forged ANTI_TAUT (p=false fails premise [p])
        let mut s3_bad_at = Buf::new();
        s3_bad_at.u8(step_tag(OP_ANTI_TAUT, 0));
        s3_bad_at.pv4(1);
        s3_bad_at.pv4(0);
        s3_bad_at.u8(0);
        s3_bad_at.u8(0);
        let p_bad_at = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad_at.slice());
        assert_eq!(
            verify_gfc3(p_bad_at.slice(), &art),
            Err(Gfc3Error::AntiTautFailed)
        );
    }

    #[test]
    fn op_eq_chain_trans_sym_refl_cong() {
        let art = [0x22; 32];
        // Terms: 0=x, 1=y, 2=z, 3=Eq(x,y), 4=Eq(z,y), 5=Eq(x,z), 6=f(x), 7=f(z), 8=Eq(f(x),f(z)), 9=Eq(x,x)
        let mut s1 = Buf::new();
        s1.pv4(10);
        for sym in 0..3 {
            s1.u8(TERM_VAR);
            s1.u8(1);
            s1.pv4(sym);
        }
        s1.u8(TERM_EQ);
        s1.pv4(0);
        s1.pv4(1);
        s1.u8(TERM_EQ);
        s1.pv4(2);
        s1.pv4(1);
        s1.u8(TERM_EQ);
        s1.pv4(0);
        s1.pv4(2);
        s1.u8(TERM_APP);
        s1.pv4(7);
        s1.pv4(1);
        s1.pv4(0);
        s1.u8(TERM_APP);
        s1.pv4(7);
        s1.pv4(1);
        s1.pv4(2);
        s1.u8(TERM_EQ);
        s1.pv4(6);
        s1.pv4(7);
        s1.u8(TERM_EQ);
        s1.pv4(0);
        s1.pv4(0);
        // Clauses: c1=[x=y], c2=[z=y], c3=[!(f(x)=f(z))]
        let mut s2 = Buf::new();
        s2.pv4(3);
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(3, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(4, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(8, true));
        // Steps: c4=REFL(x=x), c5=TRANS+SYM(x=z via c1,c2), c6=CONG(f(x)=f(z) via c5), c7=RUP [] via c6,c3
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_EQ_CHAIN, 0));
        s3.pv4(9);
        s3.pv4(0);
        s3.u8(step_tag(OP_EQ_CHAIN, 0));
        s3.pv4(5);
        s3.pv4(2);
        s3.pv4(1);
        s3.pv4(2);
        s3.u8(step_tag(OP_EQ_CHAIN, 1));
        s3.pv4(8);
        s3.pv4(1);
        s3.pv4(5);
        s3.u8(step_tag(OP_RUP_ADD, 0));
        s3.pv4(0);
        s3.pv4(2);
        s3.pv4(6);
        s3.pv4(3);

        let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
        assert!(verify_gfc3(proof.slice(), &art).is_ok());

        // Reject broken transitivity chain
        let mut s3_bad = Buf::new();
        s3_bad.u8(step_tag(OP_EQ_CHAIN, 0));
        s3_bad.pv4(5);
        s3_bad.pv4(1);
        s3_bad.pv4(1);
        let p_bad = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad.slice());
        assert_eq!(
            verify_gfc3(p_bad.slice(), &art),
            Err(Gfc3Error::EqChainFailed)
        );
    }

    #[test]
    fn op_adt_disjoint_and_inject() {
        let art = [0x33; 32];
        // Terms: 0=x, 1=y, 2=Some(x), 3=Some(y), 4=None, 5=Eq(Some(x),Some(y)), 6=Eq(x,y), 7=Eq(Some(x),None)
        let mut s1 = Buf::new();
        s1.pv4(8);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(0);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(1);
        s1.u8(TERM_ADT_CTOR);
        s1.pv4(1);
        s1.pv4(1);
        s1.pv4(1);
        s1.pv4(0);
        s1.u8(TERM_ADT_CTOR);
        s1.pv4(1);
        s1.pv4(1);
        s1.pv4(1);
        s1.pv4(1);
        s1.u8(TERM_ADT_CTOR);
        s1.pv4(1);
        s1.pv4(0);
        s1.pv4(0);
        s1.u8(TERM_EQ);
        s1.pv4(2);
        s1.pv4(3);
        s1.u8(TERM_EQ);
        s1.pv4(0);
        s1.pv4(1);
        s1.u8(TERM_EQ);
        s1.pv4(2);
        s1.pv4(4);
        // Clauses: c1=[Some(x)=Some(y)], c2=[!(x=y)]
        let mut s2 = Buf::new();
        s2.pv4(2);
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(5, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(6, true));
        // Steps: c3=ADT_DISJOINT(Some(x),None), c4=ADT_INJECT(Some(x),Some(y),0), c5=RUP [] hints=[1,4,2]
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_ADT_RULE, 0));
        s3.pv4(2);
        s3.pv4(4);
        s3.u8(step_tag(OP_ADT_RULE, 1));
        s3.pv4(2);
        s3.pv4(3);
        s3.pv4(0);
        s3.u8(step_tag(OP_RUP_ADD, 0));
        s3.pv4(0);
        s3.pv4(3);
        s3.pv4(1);
        s3.pv4(4);
        s3.pv4(2);

        let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
        assert!(verify_gfc3(proof.slice(), &art).is_ok());

        // Reject DISJOINT on identical constructor tags
        let mut s3_bad = Buf::new();
        s3_bad.u8(step_tag(OP_ADT_RULE, 0));
        s3_bad.pv4(2);
        s3_bad.pv4(3);
        let p_bad = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad.slice());
        assert_eq!(
            verify_gfc3(p_bad.slice(), &art),
            Err(Gfc3Error::AdtRuleFailed)
        );
    }

    #[test]
    fn op_farkas_i256_and_res_cons() {
        let art = [0x44; 32];
        // Prove: x <= 5, 6 <= x => UNSAT via Farkas; also derive (out <= in + budget) + RES_CONS
        // Terms: 0=x, 1=5, 2=6, 3=LE(x,5), 4=LE(6,x), 5=in, 6=out, 7=budget, 8=ADD(in,budget), 9=LE(out,in+budget)
        let mut s1 = Buf::new();
        s1.pv4(10);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(0);
        s1.u8(TERM_I64_CONST);
        s1.bytes(&5i64.to_le_bytes());
        s1.u8(TERM_I64_CONST);
        s1.bytes(&6i64.to_le_bytes());
        s1.u8(TERM_LE);
        s1.pv4(0);
        s1.pv4(1);
        s1.u8(TERM_LE);
        s1.pv4(2);
        s1.pv4(0);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(1);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(2);
        s1.u8(TERM_VAR);
        s1.u8(1);
        s1.pv4(3);
        s1.u8(TERM_ADD);
        s1.pv4(5);
        s1.pv4(7);
        s1.u8(TERM_LE);
        s1.pv4(6);
        s1.pv4(8);
        // Clauses: c1=[x<=5], c2=[6<=x], c3=[out <= in + budget]
        let mut s2 = Buf::new();
        s2.pv4(3);
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(3, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(4, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(9, false));
        // Steps: RES_CONS(mask=0b010, in=[5], out=[6], budget=7, proof=c3), FARKAS_I256(DERIVE_EMPTY, (c1,1)+(c2,1))
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_RES_CONS, 0b010));
        s3.pv4(1);
        s3.pv4(5);
        s3.pv4(1);
        s3.pv4(6);
        s3.pv4(7);
        s3.pv4(3);
        s3.u8(step_tag(OP_FARKAS_I256, 0));
        s3.pv4(2);
        s3.pv4(1);
        s3.bytes(&I256::ONE.to_le_bytes());
        s3.pv4(2);
        s3.bytes(&I256::ONE.to_le_bytes());

        let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
        let v = verify_gfc3(proof.slice(), &art).expect("valid farkas + res_cons");
        assert_eq!(v.res_cons_mask, 0b010);

        // Reject non-positive Farkas coefficient (0 or -1)
        let mut s3_neg = Buf::new();
        s3_neg.u8(step_tag(OP_FARKAS_I256, 0));
        s3_neg.pv4(1);
        s3_neg.pv4(1);
        s3_neg.bytes(&I256::ZERO.to_le_bytes());
        let p_neg = build_proof(0, &art, s1.slice(), s2.slice(), s3_neg.slice());
        assert_eq!(
            verify_gfc3(p_neg.slice(), &art),
            Err(Gfc3Error::FarkasNonPositiveCoeff)
        );

        // Reject Farkas arithmetic overflow (MAX * 5 + MAX * 5)
        let mut s3_ovf = Buf::new();
        s3_ovf.u8(step_tag(OP_FARKAS_I256, 0));
        s3_ovf.pv4(2);
        s3_ovf.pv4(1);
        s3_ovf.bytes(&I256::MAX.to_le_bytes());
        s3_ovf.pv4(2);
        s3_ovf.bytes(&I256::MAX.to_le_bytes());
        let p_ovf = build_proof(0, &art, s1.slice(), s2.slice(), s3_ovf.slice());
        assert_eq!(
            verify_gfc3(p_ovf.slice(), &art),
            Err(Gfc3Error::ArithmeticOverflow)
        );

        // Reject forged RES_CONS (wrong conservation terms)
        let mut s3_bad_rc = Buf::new();
        s3_bad_rc.u8(step_tag(OP_RES_CONS, 0b010));
        s3_bad_rc.pv4(1);
        s3_bad_rc.pv4(6);
        s3_bad_rc.pv4(1);
        s3_bad_rc.pv4(5);
        s3_bad_rc.pv4(7);
        s3_bad_rc.pv4(3);
        let p_bad_rc = build_proof(0, &art, s1.slice(), s2.slice(), s3_bad_rc.slice());
        assert_eq!(
            verify_gfc3(p_bad_rc.slice(), &art),
            Err(Gfc3Error::ResConsFailed)
        );
    }

    #[test]
    fn op_ext_call_and_malformed_rejections() {
        let art = [0x55; 32];
        let mut s1 = Buf::new();
        s1.pv4(1);
        s1.u8(TERM_BOOL_CONST);
        s1.u8(0);
        let mut s2 = Buf::new();
        s2.pv4(0);
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_EXT_CALL, 2));
        s3.pv4(3);
        s3.bytes(b"ok!");
        s3.pv4(0);

        let proof = build_proof(0, &art, s1.slice(), s2.slice(), s3.slice());
        // Fail-closed when no extension registered
        assert_eq!(
            verify_gfc3(proof.slice(), &art),
            Err(Gfc3Error::ExtCheckerMissing(2))
        );

        fn ok_ext(
            fuel: &mut u64,
            slot: u8,
            digest: &[u8; 32],
            args: &[u8],
            out_lits: &[u32],
        ) -> bool {
            if *fuel < 2 {
                return false;
            }
            *fuel -= 2;
            *digest == compute_ext_witness_digest(slot, args, out_lits) && args == b"ok!"
        }
        let exts = [ExtChecker {
            slot_id: 2,
            checker: ok_ext,
        }];
        let v = verify_gfc3_with_ext(proof.slice(), &art, &exts).expect("ext_call accepted");
        assert_eq!(v.invoked_ext_mask, 1u16 << 2);

        // Malformed rejections: empty, truncated, bad digest, trailing bytes, DAG cycle, unproven empty clause
        assert_eq!(verify_gfc3(&[], &art), Err(Gfc3Error::TruncatedHeader));
        assert_eq!(
            verify_gfc3(&proof.slice()[..proof.len - 1], &art),
            Err(Gfc3Error::TruncatedPayload)
        );
        assert_eq!(
            verify_gfc3(proof.slice(), &[0x99; 32]),
            Err(Gfc3Error::TargetDigestMismatch)
        );

        let mut trailing = Buf::new();
        trailing.bytes(proof.slice());
        trailing.u8(0xFF);
        assert_eq!(
            verify_gfc3(trailing.slice(), &art),
            Err(Gfc3Error::TrailingBytes)
        );

        // DAG cycle / self-reference (node 0 references node 0)
        let mut s1_cyc = Buf::new();
        s1_cyc.pv4(1);
        s1_cyc.u8(TERM_NOT);
        s1_cyc.pv4(0);
        let p_cyc = build_proof(0, &art, s1_cyc.slice(), s2.slice(), &[]);
        assert_eq!(
            verify_gfc3(p_cyc.slice(), &art),
            Err(Gfc3Error::TermCycleOrOob)
        );

        // Unproven empty clause (empty section 3)
        let p_no_empty = build_proof(0, &art, s1.slice(), s2.slice(), &[]);
        assert_eq!(
            verify_gfc3(p_no_empty.slice(), &art),
            Err(Gfc3Error::EmptyClauseNotDerived)
        );
    }

    #[test]
    fn rejects_flags_downgrade_adt_arg_spoof_and_bad_sorts() {
        let art = [0x66; 32];
        // 1. Flags 1-bit downgrade (byte 10 bit 0: 1 -> 0) must be rejected.
        let mut s1 = Buf::new();
        s1.pv4(1);
        s1.u8(TERM_VAR);
        s1.u8(0);
        s1.pv4(0);
        let mut s2 = Buf::new();
        s2.pv4(2);
        s2.u8(CLAUSE_FLAG_IS_PREMISE);
        s2.pv4(1);
        s2.pv4(lit(0, false));
        s2.u8(0);
        s2.pv4(1);
        s2.pv4(lit(0, true));
        let mut s3 = Buf::new();
        s3.u8(step_tag(OP_ANTI_TAUT, 0));
        s3.pv4(1);
        s3.pv4(0);
        s3.u8(0);
        s3.u8(1);
        s3.u8(step_tag(OP_RUP_ADD, 0));
        s3.pv4(0);
        s3.pv4(2);
        s3.pv4(1);
        s3.pv4(2);
        let mut proof = build_proof(
            GFC3_FLAG_REQ_ANTI_TAUT,
            &art,
            s1.slice(),
            s2.slice(),
            s3.slice(),
        );
        assert!(verify_gfc3(proof.slice(), &art).is_ok());
        proof.data[10] ^= 0x01;
        assert_eq!(
            verify_gfc3(proof.slice(), &art),
            Err(Gfc3Error::TargetDigestMismatch)
        );

        // 2. OP_ANTI_TAUT must compare AdtCtor type_id and arguments (Some(1) != Some(2)).
        let mut a1 = Buf::new();
        a1.pv4(5);
        a1.u8(TERM_I64_CONST);
        a1.bytes(&1i64.to_le_bytes());
        a1.u8(TERM_I64_CONST);
        a1.bytes(&2i64.to_le_bytes());
        a1.u8(TERM_ADT_CTOR);
        a1.pv4(1);
        a1.pv4(1);
        a1.pv4(1);
        a1.pv4(0);
        a1.u8(TERM_ADT_CTOR);
        a1.pv4(1);
        a1.pv4(1);
        a1.pv4(1);
        a1.pv4(1);
        a1.u8(TERM_EQ);
        a1.pv4(2);
        a1.pv4(3);
        let mut a2 = Buf::new();
        a2.pv4(1);
        a2.u8(CLAUSE_FLAG_IS_PREMISE);
        a2.pv4(1);
        a2.pv4(lit(4, false));
        let mut a3 = Buf::new();
        a3.u8(step_tag(OP_ANTI_TAUT, 0));
        a3.pv4(0);
        let p_adt = build_proof(0, &art, a1.slice(), a2.slice(), a3.slice());
        assert_eq!(
            verify_gfc3(p_adt.slice(), &art),
            Err(Gfc3Error::AntiTautFailed)
        );

        // 3. Section 1 sort checks: NOT(Int) and LE(Bool, Bool) rejected.
        let mut b1 = Buf::new();
        b1.pv4(2);
        b1.u8(TERM_I64_CONST);
        b1.bytes(&0i64.to_le_bytes());
        b1.u8(TERM_NOT);
        b1.pv4(0);
        let mut e2 = Buf::new();
        e2.pv4(0);
        assert_eq!(
            verify_gfc3(
                build_proof(0, &art, b1.slice(), e2.slice(), &[]).slice(),
                &art
            ),
            Err(Gfc3Error::InvalidSort(1))
        );
        let mut b2 = Buf::new();
        b2.pv4(2);
        b2.u8(TERM_BOOL_CONST);
        b2.u8(1);
        b2.u8(TERM_LE);
        b2.pv4(0);
        b2.pv4(0);
        assert_eq!(
            verify_gfc3(
                build_proof(0, &art, b2.slice(), e2.slice(), &[]).slice(),
                &art
            ),
            Err(Gfc3Error::InvalidSort(0))
        );
    }
}
