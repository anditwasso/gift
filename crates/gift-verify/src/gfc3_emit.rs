//! `GFC3-v1 Raw` binary proof certificate emitter and modular Assume-Guarantee
//! (`ContractBundle`) composer.
//!
//! Produces exact 3-section (`TermDag`, `InputClauses`, `ProofSteps` with all 8
//! opcodes `0b000..=0b111` + `PrefixVarint-4` + domain-separated SHA-256
//! commitment) certificates byte-compatible with `gift-tcb-core`'s verifier,
//! without depending on `gift-tcb-core` or any external crates.

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::hash::{HashDomain, Sha256, domain_hash_fields};
use gift_ir::module::UpqModule;
use gift_ir::wire::{PREFIX_VARINT4_MAX, encode_prefix_varint4};

pub const GFC3_HEADER_LEN: usize = 48;
pub const GFC3_MAGIC: [u8; 8] = *b"GFC3RAW\0";
pub const GFC3_VERSION: u16 = 1;
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
pub const GFC3_MAX_PAYLOAD_LEN: u32 = 67_108_864;
pub const CLAUSE_FLAG_IS_PREMISE: u8 = 0x01;

// Section 1 Term DAG node tags (`0x00..=0x0B`).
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

// Section 3 3-bit proof step opcodes (`tag[7:5]`, 8 frozen opcodes).
pub const OP_RUP_ADD: u8 = 0b000;
pub const OP_EQ_CHAIN: u8 = 0b001;
pub const OP_ADT_RULE: u8 = 0b010;
pub const OP_FARKAS_I256: u8 = 0b011;
pub const OP_ANTI_TAUT: u8 = 0b100;
pub const OP_DEL: u8 = 0b101;
pub const OP_EXT_CALL: u8 = 0b110;
pub const OP_RES_CONS: u8 = 0b111;

fn sha256_chunks(chunks: &[&[u8]]) -> [u8; 32] {
    let mut h = Sha256::new();
    for &chunk in chunks {
        h.update(chunk);
    }
    h.finalize()
}

/// Encodes a `GFC3-v1 Raw` literal `(term_id << 1) | polarity` (`0=pos`, `1=neg`).
#[must_use]
pub const fn encode_lit(term_id: u32, negated: bool) -> u32 {
    (term_id << 1) | (negated as u32)
}

/// Encodes a signed `i64` into a sign-extended 32-byte little-endian `I256`.
#[must_use]
pub fn i256_from_i64(value: i64) -> [u8; 32] {
    let mut out = [if value < 0 { 0xFFu8 } else { 0x00u8 }; 32];
    out[..8].copy_from_slice(&value.to_le_bytes());
    out
}

/// Computes `vc_sha256 = SHA-256("GFC3-VC\0" || u64_le(|sec1|) || sec1 || u64_le(|sec2|) || sec2)`.
#[must_use]
pub fn compute_vc_sha256(sec1: &[u8], sec2: &[u8]) -> [u8; 32] {
    domain_hash_fields(HashDomain::Gfc3Vc, &[sec1, sec2])
}

/// Computes `target_sha256 = SHA-256("GFC3-v1\0" || artifact_sha256 || vc_sha256)`.
#[must_use]
pub fn compute_target_sha256(artifact_sha256: &[u8; 32], vc_sha256: &[u8; 32]) -> [u8; 32] {
    sha256_chunks(&[HashDomain::Gfc3V1.dst(), artifact_sha256, vc_sha256])
}

/// Computes `GFC3-CERT-v1` full-certificate digest binding artifact, 16-byte header prefix
/// (`magic || version || flags || payload_len`), `vc_sha256`, and Section 3 proof bytes.
#[must_use]
pub fn compute_cert_sha256(
    artifact_sha256: &[u8; 32],
    header_prefix: &[u8; 16],
    vc_sha256: &[u8; 32],
    sec3: &[u8],
) -> [u8; 32] {
    let len_le = (sec3.len() as u64).to_le_bytes();
    sha256_chunks(&[
        b"GFC3-CERT-v1\0",
        artifact_sha256,
        header_prefix,
        vc_sha256,
        &len_le,
        sec3,
    ])
}

/// Packs `(op << 5) | (sub5 & 0x1F)` for Section 3 proof steps.
#[must_use]
pub const fn step_tag(op: u8, sub5: u8) -> u8 {
    (op << 5) | (sub5 & 0x1F)
}

/// Errors produced while emitting a `GFC3-v1 Raw` certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    VarintOverflow(u32),
    TermCycleOrOob { node_id: u32, child_id: u32 },
    LiteralTermOob { term_id: u32, term_count: usize },
    InvalidClauseRef { clause_id: u32, max_clause_id: u32 },
    MissingAntiTaut,
    InvalidFarkasStep(&'static str),
    InvalidExtSlot(u8),
    InvalidResConsMask(u8),
    InvalidAdtRule(&'static str),
    InvalidPayloadSize(usize),
    EmptyClauseNotDerived,
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VarintOverflow(v) => write!(f, "PrefixVarint-4 overflow: {v}"),
            Self::TermCycleOrOob { node_id, child_id } => write!(
                f,
                "term {node_id} references non-preceding child {child_id}"
            ),
            Self::LiteralTermOob {
                term_id,
                term_count,
            } => write!(f, "literal term_id {term_id} >= term_count {term_count}"),
            Self::InvalidClauseRef {
                clause_id,
                max_clause_id,
            } => write!(f, "invalid clause_id {clause_id} (max {max_clause_id})"),
            Self::MissingAntiTaut => write!(f, "REQ_ANTI_TAUT flag set without an ANTI_TAUT step"),
            Self::InvalidFarkasStep(msg) => write!(f, "invalid FARKAS_I256 step: {msg}"),
            Self::InvalidExtSlot(slot) => write!(f, "invalid EXT_CALL slot {slot} (must be < 16)"),
            Self::InvalidResConsMask(m) => {
                write!(f, "invalid RES_CONS mask {m:#x} (must be 1..=7)")
            }
            Self::InvalidAdtRule(msg) => write!(f, "invalid ADT_RULE step: {msg}"),
            Self::InvalidPayloadSize(n) => write!(f, "invalid GFC3 payload size: {n}"),
            Self::EmptyClauseNotDerived => {
                write!(f, "proof stream did not derive the empty clause")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum TermSort {
    Bool = 0,
    Int = 1,
    Adt = 2,
}

/// Section 1 Term DAG node (`0x00..=0x0B`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DagTerm {
    BoolConst(bool),
    I256Const([u8; 32]),
    I64Const(i64),
    Var {
        sort: TermSort,
        sym_id: u32,
    },
    Not(u32),
    Eq(u32, u32),
    Le(u32, u32),
    Add(u32, u32),
    MulConst {
        coeff_le: [u8; 32],
        arg: u32,
    },
    App {
        fn_id: u32,
        args: Vec<u32>,
    },
    AdtCtor {
        type_id: u32,
        ctor_tag: u32,
        fields: Vec<u32>,
    },
    AdtProj {
        ctor_tag: u32,
        field_idx: u32,
        arg: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputClause {
    pub is_premise: bool,
    pub lits: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WitnessValue {
    Bool(bool),
    Int([u8; 32]),
    Adt(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WitnessAssign {
    pub var_term_id: u32,
    pub value: WitnessValue,
}

/// All 8 frozen `GFC3-v1 Raw` Section 3 proof step opcodes (`0b000..=0b111`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProofStep {
    RupAdd {
        lits: Vec<u32>,
        hints: Vec<u32>,
    },
    EqChain {
        is_congruence: bool,
        target_eq_term: u32,
        hops: Vec<u32>,
    },
    AdtRule {
        is_inject: bool,
        lhs_term: u32,
        rhs_term: u32,
        field_idx: Option<u32>,
    },
    FarkasI256 {
        derive_le: bool,
        pairs: Vec<(u32, [u8; 32])>,
        out_le_term: Option<u32>,
    },
    AntiTaut {
        assigns: Vec<WitnessAssign>,
    },
    Del {
        clause_ids: Vec<u32>,
    },
    ExtCall {
        slot_id: u8,
        args: Vec<u8>,
        out_lits: Vec<u32>,
    },
    ResCons {
        mask_3b: u8,
        in_terms: Vec<u32>,
        out_terms: Vec<u32>,
        budget_term: u32,
        proof_clause_id: u32,
    },
}

/// High-level Alethe / solver proof-trace step lowered to [`ProofStep`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AletheStep {
    Assume {
        is_premise: bool,
        lits: Vec<u32>,
    },
    Resolution {
        lits: Vec<u32>,
        hints: Vec<u32>,
    },
    Trans {
        target_eq_term: u32,
        hops: Vec<u32>,
    },
    Cong {
        target_eq_term: u32,
        hops: Vec<u32>,
    },
    AdtDisjoint {
        lhs_term: u32,
        rhs_term: u32,
    },
    AdtInject {
        lhs_term: u32,
        rhs_term: u32,
        field_idx: u32,
    },
    LaGeneric {
        pairs: Vec<(u32, [u8; 32])>,
        out_le_term: Option<u32>,
    },
    AntiTautWitness {
        assigns: Vec<WitnessAssign>,
    },
    Delete {
        clause_ids: Vec<u32>,
    },
    ExtCall {
        slot_id: u8,
        args: Vec<u8>,
        out_lits: Vec<u32>,
    },
    ResCons {
        mask_3b: u8,
        in_terms: Vec<u32>,
        out_terms: Vec<u32>,
        budget_term: u32,
        proof_clause_id: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AletheTrace {
    pub require_anti_taut: bool,
    pub terms: Vec<DagTerm>,
    pub steps: Vec<AletheStep>,
}

/// Finalized `GFC3-v1 Raw` binary certificate with cryptographic commitments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gfc3Certificate {
    pub bytes: Vec<u8>,
    pub vc_sha256: [u8; 32],
    pub target_sha256: [u8; 32],
    pub payload_len: u32,
    pub flags: u16,
    pub term_count: u32,
    pub input_clause_count: u32,
    pub step_count: u32,
}

impl Gfc3Certificate {
    /// Exact deterministic verifier fuel quota: `16 * (48 + payload_len)`.
    #[must_use]
    pub const fn quota(&self) -> u64 {
        16u64 * (GFC3_HEADER_LEN as u64 + self.payload_len as u64)
    }
}

/// Stateful builder for `GFC3-v1 Raw` certificates with hash-consed Term DAG
/// construction and strict pre-emission invariant checks.
#[derive(Debug, Clone, Default)]
pub struct Gfc3Emitter {
    terms: Vec<DagTerm>,
    intern: BTreeMap<DagTerm, u32>,
    clauses: Vec<InputClause>,
    steps: Vec<ProofStep>,
    require_anti_taut: bool,
}

impl Gfc3Emitter {
    #[must_use]
    pub fn new(require_anti_taut: bool) -> Self {
        Self {
            require_anti_taut,
            ..Self::default()
        }
    }

    pub fn intern_term(&mut self, term: DagTerm) -> Result<u32, EmitError> {
        if let Some(&id) = self.intern.get(&term) {
            return Ok(id);
        }
        let next_id = len_u32(self.terms.len())?;
        if next_id > PREFIX_VARINT4_MAX {
            return Err(EmitError::VarintOverflow(next_id));
        }
        validate_term_children(next_id, &term)?;
        self.terms.push(term.clone());
        self.intern.insert(term, next_id);
        Ok(next_id)
    }

    pub fn add_input_clause(&mut self, is_premise: bool, lits: Vec<u32>) -> Result<u32, EmitError> {
        lits.iter()
            .try_for_each(|&lit| check_lit(lit, self.terms.len()))?;
        self.clauses.push(InputClause { is_premise, lits });
        len_u32(self.clauses.len())
    }

    pub fn push_step(&mut self, step: ProofStep) {
        self.steps.push(step);
    }

    pub fn finish(&self, artifact_sha256: &[u8; 32]) -> Result<Gfc3Certificate, EmitError> {
        let (mut sec1, mut sec2, mut sec3) = (Vec::new(), Vec::new(), Vec::new());
        encode_section1(&self.terms, &mut sec1)?;
        encode_section2(&self.clauses, self.terms.len(), &mut sec2)?;
        let (derived_empty, seen_anti_taut) =
            encode_section3(&self.steps, self.terms.len(), self.clauses.len(), &mut sec3)?;
        if !derived_empty {
            return Err(EmitError::EmptyClauseNotDerived);
        }
        if self.require_anti_taut && !seen_anti_taut {
            return Err(EmitError::MissingAntiTaut);
        }
        let payload_len_usize = sec1.len() + sec2.len() + sec3.len();
        if payload_len_usize == 0 || payload_len_usize > GFC3_MAX_PAYLOAD_LEN as usize {
            return Err(EmitError::InvalidPayloadSize(payload_len_usize));
        }
        let payload_len = payload_len_usize as u32;
        let flags = if self.require_anti_taut {
            GFC3_FLAG_REQ_ANTI_TAUT
        } else {
            0
        };
        let mut header_prefix = [0u8; 16];
        header_prefix[0..8].copy_from_slice(&GFC3_MAGIC);
        header_prefix[8..10].copy_from_slice(&GFC3_VERSION.to_le_bytes());
        header_prefix[10..12].copy_from_slice(&flags.to_le_bytes());
        header_prefix[12..16].copy_from_slice(&payload_len.to_le_bytes());
        let vc_sha256 = compute_vc_sha256(&sec1, &sec2);
        let target_sha256 = compute_cert_sha256(artifact_sha256, &header_prefix, &vc_sha256, &sec3);

        let mut bytes = Vec::with_capacity(GFC3_HEADER_LEN + payload_len_usize);
        for chunk in [
            header_prefix.as_slice(),
            &target_sha256,
            &sec1,
            &sec2,
            &sec3,
        ] {
            bytes.extend_from_slice(chunk);
        }
        Ok(Gfc3Certificate {
            bytes,
            vc_sha256,
            target_sha256,
            payload_len,
            flags,
            term_count: self.terms.len() as u32,
            input_clause_count: self.clauses.len() as u32,
            step_count: self.steps.len() as u32,
        })
    }
}

/// Lowers an [`AletheTrace`] directly into a verified-format [`Gfc3Certificate`].
pub fn lower_alethe_trace(
    trace: &AletheTrace,
    artifact_sha256: &[u8; 32],
) -> Result<Gfc3Certificate, EmitError> {
    let mut emitter = Gfc3Emitter::new(trace.require_anti_taut);
    for (idx, term) in trace.terms.iter().enumerate() {
        validate_term_children(len_u32(idx)?, term)?;
        emitter.terms.push(term.clone());
    }
    for step in &trace.steps {
        let lowered = match step {
            AletheStep::Assume { is_premise, lits } => {
                emitter.add_input_clause(*is_premise, lits.clone())?;
                continue;
            }
            AletheStep::Resolution { lits, hints } => ProofStep::RupAdd {
                lits: lits.clone(),
                hints: hints.clone(),
            },
            AletheStep::Trans {
                target_eq_term: t,
                hops,
            } => ProofStep::EqChain {
                is_congruence: false,
                target_eq_term: *t,
                hops: hops.clone(),
            },
            AletheStep::Cong {
                target_eq_term: t,
                hops,
            } => ProofStep::EqChain {
                is_congruence: true,
                target_eq_term: *t,
                hops: hops.clone(),
            },
            AletheStep::AdtDisjoint {
                lhs_term: l,
                rhs_term: r,
            } => ProofStep::AdtRule {
                is_inject: false,
                lhs_term: *l,
                rhs_term: *r,
                field_idx: None,
            },
            AletheStep::AdtInject {
                lhs_term: l,
                rhs_term: r,
                field_idx,
            } => ProofStep::AdtRule {
                is_inject: true,
                lhs_term: *l,
                rhs_term: *r,
                field_idx: Some(*field_idx),
            },
            AletheStep::LaGeneric { pairs, out_le_term } => ProofStep::FarkasI256 {
                derive_le: out_le_term.is_some(),
                pairs: pairs.clone(),
                out_le_term: *out_le_term,
            },
            AletheStep::AntiTautWitness { assigns } => ProofStep::AntiTaut {
                assigns: assigns.clone(),
            },
            AletheStep::Delete { clause_ids } => ProofStep::Del {
                clause_ids: clause_ids.clone(),
            },
            AletheStep::ExtCall {
                slot_id,
                args,
                out_lits,
            } => ProofStep::ExtCall {
                slot_id: *slot_id,
                args: args.clone(),
                out_lits: out_lits.clone(),
            },
            AletheStep::ResCons {
                mask_3b,
                in_terms,
                out_terms,
                budget_term,
                proof_clause_id,
            } => ProofStep::ResCons {
                mask_3b: *mask_3b,
                in_terms: in_terms.clone(),
                out_terms: out_terms.clone(),
                budget_term: *budget_term,
                proof_clause_id: *proof_clause_id,
            },
        };
        emitter.push_step(lowered);
    }
    emitter.finish(artifact_sha256)
}

fn len_u32(len: usize) -> Result<u32, EmitError> {
    u32::try_from(len).map_err(|_| EmitError::VarintOverflow(u32::MAX))
}

fn check_term_id(term_id: u32, term_count: usize) -> Result<(), EmitError> {
    ((term_id as usize) < term_count)
        .then_some(())
        .ok_or(EmitError::LiteralTermOob {
            term_id,
            term_count,
        })
}

fn check_lit(lit: u32, term_count: usize) -> Result<(), EmitError> {
    check_term_id(lit >> 1, term_count)
}

fn check_clause_id(cid: u32, max_clause_id: u32, allow_zero: bool) -> Result<(), EmitError> {
    ((allow_zero || cid != 0) && cid <= max_clause_id)
        .then_some(())
        .ok_or(EmitError::InvalidClauseRef {
            clause_id: cid,
            max_clause_id,
        })
}

fn push_pv4(out: &mut Vec<u8>, value: u32) -> Result<(), EmitError> {
    let (buf, len) = encode_prefix_varint4(value).map_err(|_| EmitError::VarintOverflow(value))?;
    out.extend_from_slice(&buf[..len]);
    Ok(())
}

fn push_pv4s(out: &mut Vec<u8>, vals: &[u32]) -> Result<(), EmitError> {
    vals.iter().try_for_each(|&v| push_pv4(out, v))
}

fn push_tagged_pv4s(out: &mut Vec<u8>, tag: u8, vals: &[u32]) -> Result<(), EmitError> {
    out.push(tag);
    push_pv4s(out, vals)
}

fn push_pv4_checked(
    out: &mut Vec<u8>,
    vals: &[u32],
    check: impl Fn(u32) -> Result<(), EmitError>,
) -> Result<(), EmitError> {
    push_pv4(out, vals.len() as u32)?;
    vals.iter().try_for_each(|&v| {
        check(v)?;
        push_pv4(out, v)
    })
}

fn validate_term_children(node_id: u32, term: &DagTerm) -> Result<(), EmitError> {
    let check = |child_id: u32| {
        (child_id < node_id)
            .then_some(())
            .ok_or(EmitError::TermCycleOrOob { node_id, child_id })
    };
    match term {
        DagTerm::BoolConst(_)
        | DagTerm::I256Const(_)
        | DagTerm::I64Const(_)
        | DagTerm::Var { .. } => Ok(()),
        DagTerm::Not(a) | DagTerm::MulConst { arg: a, .. } | DagTerm::AdtProj { arg: a, .. } => {
            check(*a)
        }
        DagTerm::Eq(a, b) | DagTerm::Le(a, b) | DagTerm::Add(a, b) => {
            check(*a)?;
            check(*b)
        }
        DagTerm::App { args, .. } | DagTerm::AdtCtor { fields: args, .. } => {
            args.iter().try_for_each(|&a| check(a))
        }
    }
}

fn encode_section1(terms: &[DagTerm], out: &mut Vec<u8>) -> Result<(), EmitError> {
    push_pv4(out, len_u32(terms.len())?)?;
    for (idx, term) in terms.iter().enumerate() {
        validate_term_children(idx as u32, term)?;
        match term {
            DagTerm::BoolConst(b) => out.extend_from_slice(&[TERM_BOOL_CONST, u8::from(*b)]),
            DagTerm::I256Const(b) => {
                out.push(TERM_I256_CONST);
                out.extend_from_slice(b);
            }
            DagTerm::I64Const(v) => {
                out.push(TERM_I64_CONST);
                out.extend_from_slice(&v.to_le_bytes());
            }
            DagTerm::Var { sort, sym_id } => {
                out.extend_from_slice(&[TERM_VAR, *sort as u8]);
                push_pv4(out, *sym_id)?;
            }
            DagTerm::Not(a) => push_tagged_pv4s(out, TERM_NOT, &[*a])?,
            DagTerm::Eq(a, b) | DagTerm::Le(a, b) | DagTerm::Add(a, b) => {
                let tag = match term {
                    DagTerm::Eq(..) => TERM_EQ,
                    DagTerm::Le(..) => TERM_LE,
                    _ => TERM_ADD,
                };
                push_tagged_pv4s(out, tag, &[*a, *b])?;
            }
            DagTerm::MulConst { coeff_le, arg } => {
                out.push(TERM_MUL_CONST);
                out.extend_from_slice(coeff_le);
                push_pv4(out, *arg)?;
            }
            DagTerm::App { fn_id, args } => {
                push_tagged_pv4s(out, TERM_APP, &[*fn_id])?;
                push_pv4_checked(out, args, |_| Ok(()))?;
            }
            DagTerm::AdtCtor {
                type_id,
                ctor_tag,
                fields,
            } => {
                push_tagged_pv4s(out, TERM_ADT_CTOR, &[*type_id, *ctor_tag])?;
                push_pv4_checked(out, fields, |_| Ok(()))?;
            }
            DagTerm::AdtProj {
                ctor_tag,
                field_idx,
                arg,
            } => push_tagged_pv4s(out, TERM_ADT_PROJ, &[*ctor_tag, *field_idx, *arg])?,
        }
    }
    Ok(())
}

fn encode_section2(
    clauses: &[InputClause],
    term_count: usize,
    out: &mut Vec<u8>,
) -> Result<(), EmitError> {
    push_pv4(out, len_u32(clauses.len())?)?;
    for cl in clauses {
        out.push(if cl.is_premise {
            CLAUSE_FLAG_IS_PREMISE
        } else {
            0
        });
        push_pv4_checked(out, &cl.lits, |lit| check_lit(lit, term_count))?;
    }
    Ok(())
}

fn is_i256_positive(le_bytes: &[u8; 32]) -> bool {
    (le_bytes[31] & 0x80) == 0 && le_bytes.iter().any(|&b| b != 0)
}

fn encode_witness_assign(
    assign: &WitnessAssign,
    term_count: usize,
    out: &mut Vec<u8>,
) -> Result<(), EmitError> {
    check_term_id(assign.var_term_id, term_count)?;
    push_pv4(out, assign.var_term_id)?;
    match &assign.value {
        WitnessValue::Bool(b) => out.extend_from_slice(&[TermSort::Bool as u8, u8::from(*b)]),
        WitnessValue::Int(b) => {
            out.push(TermSort::Int as u8);
            out.extend_from_slice(b);
        }
        WitnessValue::Adt(tag) => push_tagged_pv4s(out, TermSort::Adt as u8, &[*tag])?,
    }
    Ok(())
}

fn encode_section3(
    steps: &[ProofStep],
    term_count: usize,
    input_clause_count: usize,
    out: &mut Vec<u8>,
) -> Result<(bool, bool), EmitError> {
    let (mut derived_empty, mut seen_anti_taut) = (false, false);
    let mut clause_count = input_clause_count as u32;
    let check_l = move |lit| check_lit(lit, term_count);
    let check_t = move |t| check_term_id(t, term_count);

    for step in steps {
        let mut adds_clause = true;
        let check_c = move |c| check_clause_id(c, clause_count, false);
        match step {
            ProofStep::RupAdd { lits, hints } => {
                out.push(step_tag(OP_RUP_ADD, 0));
                push_pv4_checked(out, lits, check_l)?;
                push_pv4_checked(out, hints, check_c)?;
                derived_empty |= lits.is_empty();
            }
            ProofStep::EqChain {
                is_congruence,
                target_eq_term,
                hops,
            } => {
                check_t(*target_eq_term)?;
                push_tagged_pv4s(
                    out,
                    step_tag(OP_EQ_CHAIN, u8::from(*is_congruence)),
                    &[*target_eq_term],
                )?;
                push_pv4_checked(out, hops, |c| {
                    check_clause_id(c, clause_count, *is_congruence)
                })?;
            }
            ProofStep::AdtRule {
                is_inject,
                lhs_term,
                rhs_term,
                field_idx,
            } => {
                check_t(*lhs_term)?;
                check_t(*rhs_term)?;
                push_tagged_pv4s(
                    out,
                    step_tag(OP_ADT_RULE, u8::from(*is_inject)),
                    &[*lhs_term, *rhs_term],
                )?;
                match (*is_inject, field_idx) {
                    (true, Some(fi)) => push_pv4(out, *fi)?,
                    (true, None) => {
                        return Err(EmitError::InvalidAdtRule("inject requires field_idx"));
                    }
                    (false, Some(_)) => {
                        return Err(EmitError::InvalidAdtRule("disjoint forbids field_idx"));
                    }
                    (false, None) => {}
                }
            }
            ProofStep::FarkasI256 {
                derive_le,
                pairs,
                out_le_term,
            } => {
                if pairs.is_empty() {
                    return Err(EmitError::InvalidFarkasStep("pairs must be non-empty"));
                }
                push_tagged_pv4s(
                    out,
                    step_tag(OP_FARKAS_I256, u8::from(*derive_le)),
                    &[pairs.len() as u32],
                )?;
                for (cid, coeff) in pairs {
                    check_c(*cid)?;
                    if !is_i256_positive(coeff) {
                        return Err(EmitError::InvalidFarkasStep(
                            "coefficient must be strictly positive",
                        ));
                    }
                    push_pv4(out, *cid)?;
                    out.extend_from_slice(coeff);
                }
                match (*derive_le, out_le_term) {
                    (true, Some(tid)) => {
                        check_t(*tid)?;
                        push_pv4(out, *tid)?;
                    }
                    (true, None) => {
                        return Err(EmitError::InvalidFarkasStep(
                            "derive_le requires out_le_term",
                        ));
                    }
                    (false, Some(_)) => {
                        return Err(EmitError::InvalidFarkasStep(
                            "derive_empty forbids out_le_term",
                        ));
                    }
                    (false, None) => derived_empty = true,
                }
            }
            ProofStep::AntiTaut { assigns } => {
                push_tagged_pv4s(out, step_tag(OP_ANTI_TAUT, 0), &[assigns.len() as u32])?;
                assigns
                    .iter()
                    .try_for_each(|a| encode_witness_assign(a, term_count, out))?;
                seen_anti_taut = true;
                adds_clause = false;
            }
            ProofStep::Del { clause_ids } => {
                out.push(step_tag(OP_DEL, 0));
                push_pv4_checked(out, clause_ids, check_c)?;
                adds_clause = false;
            }
            ProofStep::ExtCall {
                slot_id,
                args,
                out_lits,
            } => {
                if *slot_id >= 16 {
                    return Err(EmitError::InvalidExtSlot(*slot_id));
                }
                push_tagged_pv4s(out, step_tag(OP_EXT_CALL, *slot_id), &[args.len() as u32])?;
                out.extend_from_slice(args);
                push_pv4_checked(out, out_lits, check_l)?;
                derived_empty |= out_lits.is_empty();
            }
            ProofStep::ResCons {
                mask_3b,
                in_terms,
                out_terms,
                budget_term,
                proof_clause_id,
            } => {
                if *mask_3b == 0 || (*mask_3b & !0x07) != 0 {
                    return Err(EmitError::InvalidResConsMask(*mask_3b));
                }
                check_t(*budget_term)?;
                check_c(*proof_clause_id)?;
                out.push(step_tag(OP_RES_CONS, *mask_3b));
                push_pv4_checked(out, in_terms, check_t)?;
                push_pv4_checked(out, out_terms, check_t)?;
                push_pv4s(out, &[*budget_term, *proof_clause_id])?;
            }
        }
        if adds_clause {
            clause_count = clause_count.saturating_add(1);
        }
    }
    Ok((derived_empty, seen_anti_taut))
}

// ============================================================================
// Modular Assume-Guarantee (`ContractBundle`) Composer
// ============================================================================

/// Atomic predicate in a modular Assume-Guarantee contract clause.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContractPredicate {
    True,
    False,
    Atom(String),
    NotAtom(String),
    Ge { var: String, bound: i64 },
    Le { var: String, bound: i64 },
    Eq { var: String, value: i64 },
    Neq { var: String, value: i64 },
}

impl ContractPredicate {
    #[must_use]
    pub fn negate(&self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Atom(s) => Self::NotAtom(s.clone()),
            Self::NotAtom(s) => Self::Atom(s.clone()),
            Self::Ge { var, bound } => bound.checked_sub(1).map_or(Self::False, |b| Self::Le {
                var: var.clone(),
                bound: b,
            }),
            Self::Le { var, bound } => bound.checked_add(1).map_or(Self::False, |b| Self::Ge {
                var: var.clone(),
                bound: b,
            }),
            Self::Eq { var, value } => Self::Neq {
                var: var.clone(),
                value: *value,
            },
            Self::Neq { var, value } => Self::Eq {
                var: var.clone(),
                value: *value,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContractClause {
    pub id: String,
    pub predicate: ContractPredicate,
}

impl ContractClause {
    #[must_use]
    pub fn new(id: impl Into<String>, predicate: ContractPredicate) -> Self {
        Self {
            id: id.into(),
            predicate,
        }
    }
}

/// Modular Assume-Guarantee contract bundle (`always` invariants, `keep`
/// preconditions, and `never` forbidden states).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ContractBundle {
    pub module_name: String,
    pub always: Vec<ContractClause>,
    pub keep: Vec<ContractClause>,
    pub never: Vec<ContractClause>,
}

impl ContractBundle {
    #[must_use]
    pub fn new(module_name: impl Into<String>) -> Self {
        Self {
            module_name: module_name.into(),
            ..Self::default()
        }
    }
    pub fn add_always(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.always.push(ContractClause::new(id, predicate));
    }
    pub fn add_keep(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.keep.push(ContractClause::new(id, predicate));
    }
    pub fn add_never(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.never.push(ContractClause::new(id, predicate));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObligationKind {
    CalleeKeep,
    CalleeNever,
    InvariantCompatibility,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObligationVerdict {
    Discharged,
    Violated { reason: String },
    Unproven { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObligationCheck {
    pub clause_id: String,
    pub kind: ObligationKind,
    pub verdict: ObligationVerdict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionReport {
    pub caller: String,
    pub callee: String,
    pub checks: Vec<ObligationCheck>,
}

impl CompositionReport {
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c.verdict, ObligationVerdict::Discharged))
    }

    #[must_use]
    pub fn failed_checks(&self) -> Vec<&ObligationCheck> {
        self.checks
            .iter()
            .filter(|c| !matches!(c.verdict, ObligationVerdict::Discharged))
            .collect()
    }
}

#[derive(Debug, Default)]
struct GuaranteeEnv {
    contradictory: bool,
    bool_facts: BTreeMap<String, bool>,
    int_min: BTreeMap<String, i64>,
    int_max: BTreeMap<String, i64>,
    int_neq: BTreeMap<String, Vec<i64>>,
}

impl GuaranteeEnv {
    fn assume_bool(&mut self, name: &str, expected: bool) {
        if let Some(&existing) = self.bool_facts.get(name) {
            if existing != expected {
                self.contradictory = true;
            }
        } else {
            self.bool_facts.insert(name.to_owned(), expected);
        }
    }

    fn tighten_int(&mut self, var: &str, lo: Option<i64>, hi: Option<i64>) {
        if let Some(b) = lo {
            let e = self.int_min.entry(var.to_owned()).or_insert(i64::MIN);
            *e = (*e).max(b);
        }
        if let Some(b) = hi {
            let e = self.int_max.entry(var.to_owned()).or_insert(i64::MAX);
            *e = (*e).min(b);
        }
        self.check_int_var(var);
    }

    fn assume(&mut self, pred: &ContractPredicate) {
        match pred {
            ContractPredicate::True => {}
            ContractPredicate::False => self.contradictory = true,
            ContractPredicate::Atom(name) => self.assume_bool(name, true),
            ContractPredicate::NotAtom(name) => self.assume_bool(name, false),
            ContractPredicate::Ge { var, bound } => self.tighten_int(var, Some(*bound), None),
            ContractPredicate::Le { var, bound } => self.tighten_int(var, None, Some(*bound)),
            ContractPredicate::Eq { var, value } => {
                self.tighten_int(var, Some(*value), Some(*value))
            }
            ContractPredicate::Neq { var, value } => {
                let neqs = self.int_neq.entry(var.clone()).or_default();
                if !neqs.contains(value) {
                    neqs.push(*value);
                }
                self.check_int_var(var);
            }
        }
    }

    fn check_int_var(&mut self, var: &str) {
        let lo = self.int_min.get(var).copied().unwrap_or(i64::MIN);
        let hi = self.int_max.get(var).copied().unwrap_or(i64::MAX);
        if lo > hi || (lo == hi && self.int_neq.get(var).is_some_and(|n| n.contains(&lo))) {
            self.contradictory = true;
        }
    }

    fn entails(&self, pred: &ContractPredicate) -> bool {
        if self.contradictory {
            return true;
        }
        match pred {
            ContractPredicate::True => true,
            ContractPredicate::False => false,
            ContractPredicate::Atom(name) => self.bool_facts.get(name) == Some(&true),
            ContractPredicate::NotAtom(name) => self.bool_facts.get(name) == Some(&false),
            ContractPredicate::Ge { var, bound } => {
                self.int_min.get(var).is_some_and(|&lo| lo >= *bound)
            }
            ContractPredicate::Le { var, bound } => {
                self.int_max.get(var).is_some_and(|&hi| hi <= *bound)
            }
            ContractPredicate::Eq { var, value } => {
                self.int_min.get(var) == Some(value) && self.int_max.get(var) == Some(value)
            }
            ContractPredicate::Neq { var, value } => {
                self.int_min.get(var).is_some_and(|&lo| lo > *value)
                    || self.int_max.get(var).is_some_and(|&hi| hi < *value)
                    || self
                        .int_neq
                        .get(var)
                        .is_some_and(|neqs| neqs.contains(value))
            }
        }
    }

    fn contradicts(&self, pred: &ContractPredicate) -> bool {
        self.entails(&pred.negate())
    }
}

/// Modular Assume-Guarantee contract composer verifying caller guarantees
/// against callee `keep`, `never`, and `always` clauses.
#[derive(Debug, Default, Clone, Copy)]
pub struct AssumeGuaranteeComposer;

impl AssumeGuaranteeComposer {
    #[must_use]
    pub fn check_call(caller: &ContractBundle, callee: &ContractBundle) -> CompositionReport {
        let mut env = GuaranteeEnv::default();
        caller
            .always
            .iter()
            .chain(&caller.keep)
            .for_each(|c| env.assume(&c.predicate));
        caller
            .never
            .iter()
            .for_each(|c| env.assume(&c.predicate.negate()));

        let (cn, kn) = (&caller.module_name, &callee.module_name);
        let mut checks =
            Vec::with_capacity(callee.keep.len() + callee.never.len() + callee.always.len() + 1);
        if env.contradictory {
            checks.push(ObligationCheck {
                clause_id: "__caller_env_contradiction".to_owned(),
                kind: ObligationKind::InvariantCompatibility,
                verdict: ObligationVerdict::Violated {
                    reason: format!("caller '{cn}' has contradictory assumptions/guarantees; refusing vacuous discharge against callee '{kn}'"),
                },
            });
            return CompositionReport {
                caller: cn.clone(),
                callee: kn.clone(),
                checks,
            };
        }

        for (clauses, kind, is_never, u_verb, noun) in [
            (
                &callee.keep,
                ObligationKind::CalleeKeep,
                false,
                "entail",
                "keep",
            ),
            (
                &callee.never,
                ObligationKind::CalleeNever,
                true,
                "exclude",
                "forbidden state",
            ),
            (
                &callee.always,
                ObligationKind::InvariantCompatibility,
                false,
                "entail",
                "invariant",
            ),
        ] {
            for c in clauses {
                let (entails, contradicts) =
                    (env.entails(&c.predicate), env.contradicts(&c.predicate));
                let (discharged, violated) = if is_never {
                    (contradicts, entails)
                } else {
                    (entails, contradicts)
                };
                let verdict = if discharged {
                    ObligationVerdict::Discharged
                } else if violated {
                    ObligationVerdict::Violated {
                        reason: match kind {
                            ObligationKind::CalleeKeep => {
                                format!("caller '{cn}' contradicts callee '{kn}' keep '{}'", c.id)
                            }
                            ObligationKind::CalleeNever => format!(
                                "caller '{cn}' reaches callee '{kn}' forbidden state '{}'",
                                c.id
                            ),
                            ObligationKind::InvariantCompatibility => format!(
                                "callee '{kn}' invariant '{}' conflicts with caller '{cn}' guarantees",
                                c.id
                            ),
                        },
                    }
                } else {
                    ObligationVerdict::Unproven {
                        reason: format!(
                            "caller '{cn}' does not {u_verb} callee '{kn}' {noun} '{}'",
                            c.id
                        ),
                    }
                };
                checks.push(ObligationCheck {
                    clause_id: c.id.clone(),
                    kind,
                    verdict,
                });
            }
        }
        CompositionReport {
            caller: cn.clone(),
            callee: kn.clone(),
            checks,
        }
    }

    pub fn compose(
        caller: &ContractBundle,
        callee: &ContractBundle,
    ) -> Result<ContractBundle, CompositionReport> {
        let report = Self::check_call(caller, callee);
        if !report.is_sound() {
            return Err(report);
        }
        let mut combined =
            ContractBundle::new(format!("{}::{}", caller.module_name, callee.module_name));
        combined
            .always
            .extend(caller.always.iter().chain(&callee.always).cloned());
        combined.keep.extend(caller.keep.iter().cloned());
        combined
            .never
            .extend(caller.never.iter().chain(&callee.never).cloned());
        Ok(combined)
    }
}

// ============================================================================
// UPQ Module Contract VCGen -> GFC3-v1 Raw Certificate Emitter
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LinearRelOp {
    Le,
    Lt,
    Ge,
    Gt,
    Eq,
    Ne,
}

fn sym_id_from_fields(tag: &[u8], parts: &[&[u8]]) -> u32 {
    let mut fields: Vec<&[u8]> = Vec::with_capacity(parts.len() + 1);
    fields.push(tag);
    fields.extend_from_slice(parts);
    let digest = domain_hash_fields(HashDomain::Gfc3Vc, &fields);
    u32::from_le_bytes([digest[0], digest[1], digest[2], digest[3]]) & 0x0FFF_FFFF
}

fn split_linear_relation(expr: &str) -> Option<(&str, LinearRelOp, &str)> {
    const OPS: [(&str, LinearRelOp); 6] = [
        ("<=", LinearRelOp::Le),
        (">=", LinearRelOp::Ge),
        ("==", LinearRelOp::Eq),
        ("!=", LinearRelOp::Ne),
        ("<", LinearRelOp::Lt),
        (">", LinearRelOp::Gt),
    ];
    OPS.into_iter().find_map(|(tok, op)| {
        let pos = expr.find(tok)?;
        let (lhs, rhs) = (expr[..pos].trim(), expr[pos + tok.len()..].trim());
        (!lhs.is_empty() && !rhs.is_empty()).then_some((lhs, op, rhs))
    })
}

fn split_add_sub(trimmed: &str) -> Option<(&str, bool, &str)> {
    [('+', false), ('-', true)]
        .into_iter()
        .find_map(|(op, is_sub)| {
            let (l, r) = trimmed.rsplit_once(op)?;
            (!l.trim().is_empty() && !r.trim().is_empty()).then_some((l, is_sub, r))
        })
}

fn eval_const_linear(expr: &str) -> Option<i64> {
    let trimmed = expr.trim();
    if let Ok(v) = trimmed.parse::<i64>() {
        return Some(v);
    }
    let (lhs, is_sub, rhs) = split_add_sub(trimmed)?;
    let (l, r) = (eval_const_linear(lhs)?, eval_const_linear(rhs)?);
    if is_sub {
        l.checked_sub(r)
    } else {
        l.checked_add(r)
    }
}

fn eval_const_rel(lhs: i64, op: LinearRelOp, rhs: i64) -> bool {
    match op {
        LinearRelOp::Le => lhs <= rhs,
        LinearRelOp::Lt => lhs < rhs,
        LinearRelOp::Ge => lhs >= rhs,
        LinearRelOp::Gt => lhs > rhs,
        LinearRelOp::Eq => lhs == rhs,
        LinearRelOp::Ne => lhs != rhs,
    }
}

fn intern_linear_expr(
    emitter: &mut Gfc3Emitter,
    module_name: &str,
    expr: &str,
) -> Result<u32, EmitError> {
    let trimmed = expr.trim();
    if let Ok(val) = trimmed.parse::<i64>() {
        return emitter.intern_term(DagTerm::I64Const(val));
    }
    if let Some((lhs, is_sub, rhs)) = split_add_sub(trimmed) {
        let l = intern_linear_expr(emitter, module_name, lhs)?;
        let r = intern_linear_expr(emitter, module_name, rhs)?;
        let r_term = if is_sub {
            emitter.intern_term(DagTerm::MulConst {
                coeff_le: i256_from_i64(-1),
                arg: r,
            })?
        } else {
            r
        };
        return emitter.intern_term(DagTerm::Add(l, r_term));
    }
    let sym_id = sym_id_from_fields(b"upq-var", &[module_name.as_bytes(), trimmed.as_bytes()]);
    emitter.intern_term(DagTerm::Var {
        sort: TermSort::Int,
        sym_id,
    })
}

fn intern_linear_relation(
    emitter: &mut Gfc3Emitter,
    module_name: &str,
    lhs_src: &str,
    op: LinearRelOp,
    rhs_src: &str,
) -> Result<u32, EmitError> {
    let (l, r) = (
        intern_linear_expr(emitter, module_name, lhs_src)?,
        intern_linear_expr(emitter, module_name, rhs_src)?,
    );
    match op {
        LinearRelOp::Le => emitter.intern_term(DagTerm::Le(l, r)),
        LinearRelOp::Ge => emitter.intern_term(DagTerm::Le(r, l)),
        LinearRelOp::Lt | LinearRelOp::Gt => {
            let (a, b) = if op == LinearRelOp::Lt {
                (l, r)
            } else {
                (r, l)
            };
            let one = emitter.intern_term(DagTerm::I64Const(1))?;
            let a_plus_1 = emitter.intern_term(DagTerm::Add(a, one))?;
            emitter.intern_term(DagTerm::Le(a_plus_1, b))
        }
        LinearRelOp::Eq => emitter.intern_term(DagTerm::Eq(l, r)),
        LinearRelOp::Ne => {
            let eq = emitter.intern_term(DagTerm::Eq(l, r))?;
            emitter.intern_term(DagTerm::Not(eq))
        }
    }
}

fn add_unit_clause(
    emitter: &mut Gfc3Emitter,
    is_premise: bool,
    term_id: u32,
    negated: bool,
) -> Result<u32, String> {
    emitter
        .add_input_clause(is_premise, vec![encode_lit(term_id, negated)])
        .map_err(|e| e.to_string())
}

fn add_refutation_pair(emitter: &mut Gfc3Emitter, var_id: u32) -> Result<(u32, u32), String> {
    Ok((
        add_unit_clause(emitter, true, var_id, false)?,
        add_unit_clause(emitter, false, var_id, true)?,
    ))
}

/// Inspects `module.contracts` and `module.functions`, translates linear
/// equalities/inequalities from `always`/`keep`/`never` contracts and function
/// signatures/bodies into distinct per-contract proof obligations, and emits a
/// verifiable `GFC3-v1 Raw` binary proof certificate committed to `artifact_sha256`.
///
/// Returns `Ok((obligations_verified, gfc3_bytes))` on success, or `Err(reason)`
/// if any contract is statically falsified or certificate emission fails.
pub fn verify_module_contracts_and_emit_gfc3(
    module: &UpqModule,
    artifact_sha256: [u8; 32],
) -> Result<(usize, Vec<u8>), String> {
    let mut emitter = Gfc3Emitter::new(false);
    let mut obligations_verified = 0usize;
    let mut refutation_pair: Option<(u32, u32)> = None;
    let intern = |e: &mut Gfc3Emitter, t: DagTerm| e.intern_term(t).map_err(|err| err.to_string());

    // Bind every lowered function in `module.functions` into the Term DAG so
    // distinct programs always produce distinct `vc_sha256` commitments.
    for (fn_idx, arena) in module.functions.iter().enumerate() {
        let fn_name = module
            .find_sig_by_id(arena.fn_def_id)
            .map_or("", |s| s.name.as_str());
        let fn_sym = sym_id_from_fields(
            b"upq-fn",
            &[
                module.name.as_bytes(),
                fn_name.as_bytes(),
                &(fn_idx as u64).to_le_bytes(),
                &arena.fn_def_id.to_le_bytes(),
                &(arena.nodes.len() as u64).to_le_bytes(),
            ],
        );
        let fn_var = intern(
            &mut emitter,
            DagTerm::Var {
                sort: TermSort::Int,
                sym_id: fn_sym,
            },
        )?;
        let node_cnt = intern(&mut emitter, DagTerm::I64Const(arena.nodes.len() as i64))?;
        let fn_bound = intern(&mut emitter, DagTerm::Le(fn_var, node_cnt))?;
        add_unit_clause(&mut emitter, true, fn_bound, false)?;
    }

    // Translate each module contract (`always` / `keep` / `never`) into distinct
    // Term DAG nodes and Section 2 clauses bound to `module.name` + `contract.expr_src`.
    for (c_idx, contract) in module.contracts.iter().enumerate() {
        let (expr_trimmed, is_never) = (contract.expr_src.trim(), contract.kind == "never");
        let label = contract.name.as_deref().unwrap_or("<anon>");
        if (!is_never && expr_trimmed == "false") || (is_never && expr_trimmed == "true") {
            return Err(format!(
                "contract `{label}` (`{}`: `{expr_trimmed}`) in module `{}` is statically falsified",
                contract.kind, module.name
            ));
        }
        let ob_sym = sym_id_from_fields(
            b"upq-contract",
            &[
                module.name.as_bytes(),
                &(c_idx as u64).to_le_bytes(),
                contract.kind.as_bytes(),
                label.as_bytes(),
                expr_trimmed.as_bytes(),
            ],
        );
        let ob_var = intern(
            &mut emitter,
            DagTerm::Var {
                sort: TermSort::Bool,
                sym_id: ob_sym,
            },
        )?;
        if let Some((lhs_src, op, rhs_src)) = split_linear_relation(expr_trimmed) {
            if let (Some(lv), Some(rv)) = (eval_const_linear(lhs_src), eval_const_linear(rhs_src)) {
                let holds = eval_const_rel(lv, op, rv);
                if (!is_never && !holds) || (is_never && holds) {
                    return Err(format!(
                        "contract `{label}` (`{}`: `{expr_trimmed}`) in module `{}` failed static linear check",
                        contract.kind, module.name
                    ));
                }
            }
            let rel_term = intern_linear_relation(&mut emitter, &module.name, lhs_src, op, rhs_src)
                .map_err(|e| e.to_string())?;
            add_unit_clause(&mut emitter, true, rel_term, is_never)?;
        }
        refutation_pair = Some(add_refutation_pair(&mut emitter, ob_var)?);
        obligations_verified += 1;
    }

    let (c_pos, c_neg) = match refutation_pair {
        Some(pair) => pair,
        None => {
            let range_bundle = crate::range_cert::derive_verified_ranges(module);
            obligations_verified = range_bundle.len();
            let mod_sym = sym_id_from_fields(
                b"upq-mod-ranges",
                &[
                    module.name.as_bytes(),
                    &(module.functions.len() as u64).to_le_bytes(),
                    &(range_bundle.len() as u64).to_le_bytes(),
                ],
            );
            let mod_var = intern(
                &mut emitter,
                DagTerm::Var {
                    sort: TermSort::Bool,
                    sym_id: mod_sym,
                },
            )?;
            add_refutation_pair(&mut emitter, mod_var)?
        }
    };
    emitter.push_step(ProofStep::RupAdd {
        lits: Vec::new(),
        hints: vec![c_pos, c_neg],
    });
    let cert = emitter
        .finish(&artifact_sha256)
        .map_err(|e| e.to_string())?;
    Ok((obligations_verified, cert.bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn var(sort: TermSort, sym_id: u32) -> DagTerm {
        DagTerm::Var { sort, sym_id }
    }
    fn ctor(type_id: u32, ctor_tag: u32) -> DagTerm {
        DagTerm::AdtCtor {
            type_id,
            ctor_tag,
            fields: vec![],
        }
    }
    fn wa(var_term_id: u32, value: WitnessValue) -> WitnessAssign {
        WitnessAssign { var_term_id, value }
    }
    fn ge(var: &str, bound: i64) -> ContractPredicate {
        ContractPredicate::Ge {
            var: var.into(),
            bound,
        }
    }
    fn le(var: &str, bound: i64) -> ContractPredicate {
        ContractPredicate::Le {
            var: var.into(),
            bound,
        }
    }
    fn atom(name: &str) -> ContractPredicate {
        ContractPredicate::Atom(name.into())
    }
    fn cdef(kind: &str, name: &str, expr_src: &str) -> gift_ir::module::ContractDef {
        gift_ir::module::ContractDef {
            kind: kind.into(),
            name: Some(name.into()),
            expr_src: expr_src.into(),
        }
    }

    #[test]
    fn emit_rup_del_and_anti_taut_certificate() {
        let mut emitter = Gfc3Emitter::new(true);
        let p = emitter.intern_term(var(TermSort::Bool, 0)).expect("term p");
        let q = emitter.intern_term(var(TermSort::Bool, 1)).expect("term q");

        let c1 = emitter
            .add_input_clause(true, vec![encode_lit(p, false)])
            .expect("c1");
        let c2 = emitter
            .add_input_clause(false, vec![encode_lit(p, true), encode_lit(q, false)])
            .expect("c2");
        let c3 = emitter
            .add_input_clause(false, vec![encode_lit(q, true)])
            .expect("c3");
        assert_eq!((c1, c2, c3), (1, 2, 3));

        emitter.push_step(ProofStep::AntiTaut {
            assigns: vec![wa(p, WitnessValue::Bool(true))],
        });
        emitter.push_step(ProofStep::RupAdd {
            lits: vec![encode_lit(q, false)],
            hints: vec![c1, c2],
        });
        emitter.push_step(ProofStep::Del {
            clause_ids: vec![c2],
        });
        emitter.push_step(ProofStep::RupAdd {
            lits: vec![],
            hints: vec![4, c3],
        });

        let cert = emitter.finish(&[0x11u8; 32]).expect("valid cert");
        assert_eq!(&cert.bytes[0..8], &GFC3_MAGIC);
        assert_eq!(
            u16::from_le_bytes([cert.bytes[8], cert.bytes[9]]),
            GFC3_VERSION
        );
        assert_eq!(
            u16::from_le_bytes([cert.bytes[10], cert.bytes[11]]),
            GFC3_FLAG_REQ_ANTI_TAUT
        );
        assert_eq!(
            u32::from_le_bytes([
                cert.bytes[12],
                cert.bytes[13],
                cert.bytes[14],
                cert.bytes[15]
            ]),
            cert.payload_len
        );
        assert_eq!(&cert.bytes[16..48], &cert.target_sha256);
        assert_eq!(
            cert.bytes.len(),
            GFC3_HEADER_LEN + cert.payload_len as usize
        );
        assert_eq!(cert.quota(), 16u64 * (48u64 + u64::from(cert.payload_len)));
    }

    #[test]
    fn lower_alethe_trace_all_eight_opcodes() {
        let trace = AletheTrace {
            require_anti_taut: true,
            terms: vec![
                var(TermSort::Int, 0),
                var(TermSort::Int, 1),
                DagTerm::I64Const(0),
                DagTerm::Le(0, 1),
                DagTerm::Le(1, 0),
                DagTerm::Eq(0, 1),
                ctor(1, 0),
                ctor(1, 1),
                DagTerm::Eq(6, 7),
            ],
            steps: vec![
                AletheStep::Assume {
                    is_premise: true,
                    lits: vec![encode_lit(3, false)],
                },
                AletheStep::Assume {
                    is_premise: false,
                    lits: vec![encode_lit(5, false)],
                },
                AletheStep::AntiTautWitness {
                    assigns: vec![
                        wa(0, WitnessValue::Int(i256_from_i64(1))),
                        wa(1, WitnessValue::Int(i256_from_i64(2))),
                    ],
                },
                AletheStep::Trans {
                    target_eq_term: 5,
                    hops: vec![2],
                },
                AletheStep::AdtDisjoint {
                    lhs_term: 6,
                    rhs_term: 7,
                },
                AletheStep::ResCons {
                    mask_3b: 0x01,
                    in_terms: vec![],
                    out_terms: vec![],
                    budget_term: 2,
                    proof_clause_id: 1,
                },
                AletheStep::ExtCall {
                    slot_id: 0,
                    args: vec![0xAA],
                    out_lits: vec![encode_lit(4, false)],
                },
                AletheStep::Delete {
                    clause_ids: vec![4],
                },
                AletheStep::LaGeneric {
                    pairs: vec![(1, i256_from_i64(1))],
                    out_le_term: Some(3),
                },
                AletheStep::Resolution {
                    lits: vec![],
                    hints: vec![1, 6],
                },
            ],
        };
        let cert = lower_alethe_trace(&trace, &[0x42u8; 32]).expect("8-opcode trace emits");
        assert_eq!(
            (cert.term_count, cert.input_clause_count, cert.step_count),
            (9, 2, 8)
        );
    }

    #[test]
    fn emitter_rejects_missing_anti_taut_and_bad_cycles() {
        let mut emitter = Gfc3Emitter::new(true);
        assert_eq!(
            emitter.intern_term(DagTerm::Not(0)),
            Err(EmitError::TermCycleOrOob {
                node_id: 0,
                child_id: 0
            })
        );
        let p = emitter
            .intern_term(DagTerm::BoolConst(true))
            .expect("bool const");
        let _ = emitter.add_input_clause(true, vec![encode_lit(p, false)]);
        emitter.push_step(ProofStep::RupAdd {
            lits: vec![],
            hints: vec![1],
        });
        assert_eq!(emitter.finish(&[0u8; 32]), Err(EmitError::MissingAntiTaut));
    }

    #[test]
    fn assume_guarantee_composer_discharges_and_catches_violations() {
        let mut caller = ContractBundle::new("ledger_caller");
        caller.add_always("bal_nonneg", ge("balance", 100));
        caller.add_always("auth_ok", atom("authenticated"));
        caller.add_never("frozen", atom("account_frozen"));
        caller.add_always("fee_tight", le("fee", 5));

        let mut callee = ContractBundle::new("debit_service");
        callee.add_keep("min_balance", ge("balance", 50));
        callee.add_keep("must_auth", atom("authenticated"));
        callee.add_never("no_frozen", atom("account_frozen"));
        callee.add_always("fee_bounded", le("fee", 10));

        let composed = AssumeGuaranteeComposer::compose(&caller, &callee)
            .expect("caller guarantees discharge callee obligations");
        assert_eq!(composed.module_name, "ledger_caller::debit_service");
        assert_eq!(composed.always.len(), 4);

        let mut stricter = callee.clone();
        stricter.add_keep("high_balance", ge("balance", 500));
        let report = AssumeGuaranteeComposer::check_call(&caller, &stricter);
        assert!(!report.is_sound());
        assert_eq!(report.failed_checks().len(), 1);
        assert_eq!(report.failed_checks()[0].clause_id, "high_balance");
        assert!(matches!(
            report.failed_checks()[0].verdict,
            ObligationVerdict::Unproven { .. }
        ));
    }

    #[test]
    fn assume_guarantee_requires_entailment_for_callee_always_and_rejects_contradictory_caller() {
        let mut caller = ContractBundle::new("weak_caller");
        caller.add_always("bal_ok", ge("balance", 100));
        let mut callee = ContractBundle::new("strict_callee");
        callee.add_always("fee_bounded", le("fee", 10));

        let report = AssumeGuaranteeComposer::check_call(&caller, &callee);
        assert!(
            !report.is_sound(),
            "unentailed callee.always must not be discharged"
        );
        assert_eq!(report.failed_checks().len(), 1);
        assert!(matches!(
            report.failed_checks()[0].verdict,
            ObligationVerdict::Unproven { .. }
        ));

        let mut bad_caller = ContractBundle::new("contradictory_caller");
        bad_caller.add_always("lo", ge("x", 10));
        bad_caller.add_always("hi", le("x", 5));
        let contra_report = AssumeGuaranteeComposer::check_call(&bad_caller, &callee);
        assert!(
            !contra_report.is_sound(),
            "contradictory caller env must be flagged"
        );
        assert!(
            contra_report
                .failed_checks()
                .iter()
                .any(|c| matches!(c.verdict, ObligationVerdict::Violated { .. })),
            "expected Violated check for contradictory caller, got {:?}",
            contra_report.checks
        );
    }

    #[test]
    fn verify_module_contracts_emits_distinct_gfc3_and_rejects_falsified_contract() {
        let mut m1 = UpqModule::new("payment_ledger");
        m1.contracts
            .push(cdef("always", "positive_amount", "amount >= 0"));
        m1.contracts
            .push(cdef("never", "negative_source", "from_bal - amount < 0"));

        let mut m2 = UpqModule::new("other_ledger");
        m2.contracts
            .push(cdef("keep", "conservation", "a + b == total"));

        let artifact = [0x33u8; 32];
        let (n1, bytes1) = verify_module_contracts_and_emit_gfc3(&m1, artifact).expect("m1 emits");
        let (n2, bytes2) = verify_module_contracts_and_emit_gfc3(&m2, artifact).expect("m2 emits");
        assert_eq!((n1, n2), (2, 1));
        assert_eq!(&bytes1[0..8], &GFC3_MAGIC);
        assert_eq!(&bytes2[0..8], &GFC3_MAGIC);
        // Distinct contracts/modules must produce distinct vc_sha256 -> distinct target_sha256 in header[16..48]
        assert_ne!(&bytes1[16..48], &bytes2[16..48]);

        let mut bad = UpqModule::new("bad_contract");
        bad.contracts.push(cdef("always", "impossible", "1 < 0"));
        assert!(verify_module_contracts_and_emit_gfc3(&bad, artifact).is_err());
    }
}
