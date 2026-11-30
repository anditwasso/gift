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
use gift_ir::wire::{PREFIX_VARINT4_MAX, encode_prefix_varint4};

/// Fixed 48-byte little-endian `GFC3-v1 Raw` container header size.
pub const GFC3_HEADER_LEN: usize = 48;
/// Frozen 8-byte magic prefix (`GFC3RAW\0`).
pub const GFC3_MAGIC: [u8; 8] = *b"GFC3RAW\0";
/// Frozen `GFC3-v1 Raw` wire format version.
pub const GFC3_VERSION: u16 = 1;
/// Header flag bit 0: requires at least one valid `ANTI_TAUT` witness step.
pub const GFC3_FLAG_REQ_ANTI_TAUT: u16 = 0x0001;
/// Maximum allowed payload size (64 MiB).
pub const GFC3_MAX_PAYLOAD_LEN: u32 = 67_108_864;
/// Input clause flag bit 0: marks a clause as a premise checked by `ANTI_TAUT`.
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

/// Encodes a `GFC3-v1 Raw` literal `(term_id << 1) | polarity` (`0=pos`, `1=neg`).
#[must_use]
pub const fn encode_lit(term_id: u32, negated: bool) -> u32 {
    (term_id << 1) | (negated as u32)
}

/// Encodes a signed `i64` into a sign-extended 32-byte little-endian `I256`.
#[must_use]
pub fn i256_from_i64(value: i64) -> [u8; 32] {
    let fill = if value < 0 { 0xFFu8 } else { 0x00u8 };
    let mut out = [fill; 32];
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
    let mut hasher = Sha256::new();
    hasher.update(HashDomain::Gfc3V1.dst());
    hasher.update(artifact_sha256);
    hasher.update(vc_sha256);
    hasher.finalize()
}

/// Packs `(op << 5) | (sub5 & 0x1F)` for Section 3 proof steps.
#[must_use]
pub const fn step_tag(op: u8, sub5: u8) -> u8 {
    (op << 5) | (sub5 & 0x1F)
}

/// Errors produced while emitting a `GFC3-v1 Raw` certificate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EmitError {
    /// A `PrefixVarint-4` operand exceeded `PREFIX_VARINT4_MAX` (`2^28 - 1`).
    VarintOverflow(u32),
    /// Term DAG node referenced a child ID `>= node_id` (violating topological order).
    TermCycleOrOob { node_id: u32, child_id: u32 },
    /// Literal referenced a term ID outside the Term DAG.
    LiteralTermOob { term_id: u32, term_count: usize },
    /// Clause ID was 0 or exceeded the number of defined clauses at that step.
    InvalidClauseRef { clause_id: u32, max_clause_id: u32 },
    /// Header `REQ_ANTI_TAUT` flag was set but no `ANTI_TAUT` step was emitted.
    MissingAntiTaut,
    /// `FARKAS_I256` step had zero pairs or a non-positive coefficient.
    InvalidFarkasStep(&'static str),
    /// `EXT_CALL` slot ID exceeded the valid `0..=15` range.
    InvalidExtSlot(u8),
    /// `RES_CONS` bitmask must be in `1..=7`.
    InvalidResConsMask(u8),
    /// `ADT_RULE` inject mode requires `field_idx`; disjoint mode forbids it.
    InvalidAdtRule(&'static str),
    /// Total encoded payload exceeded `GFC3_MAX_PAYLOAD_LEN` or was empty.
    InvalidPayloadSize(usize),
    /// Proof stream never derived the empty clause (`[]`).
    EmptyClauseNotDerived,
}

impl fmt::Display for EmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::VarintOverflow(v) => write!(f, "PrefixVarint-4 overflow: {v}"),
            Self::TermCycleOrOob { node_id, child_id } => {
                write!(f, "term {node_id} references non-preceding child {child_id}")
            }
            Self::LiteralTermOob {
                term_id,
                term_count,
            } => write!(f, "literal term_id {term_id} >= term_count {term_count}"),
            Self::InvalidClauseRef {
                clause_id,
                max_clause_id,
            } => write!(f, "invalid clause_id {clause_id} (max {max_clause_id})"),
            Self::MissingAntiTaut => {
                write!(f, "REQ_ANTI_TAUT flag set without an ANTI_TAUT step")
            }
            Self::InvalidFarkasStep(msg) => write!(f, "invalid FARKAS_I256 step: {msg}"),
            Self::InvalidExtSlot(slot) => write!(f, "invalid EXT_CALL slot {slot} (must be < 16)"),
            Self::InvalidResConsMask(mask) => {
                write!(f, "invalid RES_CONS mask {mask:#x} (must be 1..=7)")
            }
            Self::InvalidAdtRule(msg) => write!(f, "invalid ADT_RULE step: {msg}"),
            Self::InvalidPayloadSize(n) => write!(f, "invalid GFC3 payload size: {n}"),
            Self::EmptyClauseNotDerived => {
                write!(f, "proof stream did not derive the empty clause")
            }
        }
    }
}

/// Sort tag for `TERM_VAR` and `ANTI_TAUT` assignments (matches `gift-tcb-core`).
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

/// Section 2 input clause (`[flags:u8][lit_count:PV4][lit:PV4; lit_count]`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputClause {
    pub is_premise: bool,
    pub lits: Vec<u32>,
}

/// Concrete witness value for `OP_ANTI_TAUT` (matches `gift-tcb-core` `kind == sort`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum WitnessValue {
    /// `kind = 0`: Boolean assignment (`0` or `1`).
    Bool(bool),
    /// `kind = 1`: 256-bit signed little-endian integer.
    Int([u8; 32]),
    /// `kind = 2`: ADT constructor tag (`PV4`).
    Adt(u32),
}

/// Single variable assignment in an `OP_ANTI_TAUT` step.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct WitnessAssign {
    pub var_term_id: u32,
    pub value: WitnessValue,
}

/// All 8 frozen `GFC3-v1 Raw` Section 3 proof step opcodes (`0b000..=0b111`).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ProofStep {
    /// `0b000` (`sub5 = 0`): Hinted-RUP LRAT clause derivation.
    RupAdd { lits: Vec<u32>, hints: Vec<u32> },
    /// `0b001` (`sub5 = 0` transitivity, `sub5 = 1` congruence).
    EqChain {
        is_congruence: bool,
        target_eq_term: u32,
        hops: Vec<u32>,
    },
    /// `0b010` (`sub5 = 0` disjointness, `sub5 = 1` injectivity).
    AdtRule {
        is_inject: bool,
        lhs_term: u32,
        rhs_term: u32,
        field_idx: Option<u32>,
    },
    /// `0b011` (`sub5 = 0` derive empty clause, `sub5 = 1` derive `out_le_term`).
    FarkasI256 {
        derive_le: bool,
        pairs: Vec<(u32, [u8; 32])>,
        out_le_term: Option<u32>,
    },
    /// `0b100` (`sub5 = 0`): Concrete witness proving premise satisfiability.
    AntiTaut { assigns: Vec<WitnessAssign> },
    /// `0b101` (`sub5 = 0`): Explicit clause deletion.
    Del { clause_ids: Vec<u32> },
    /// `0b110` (`sub5 = slot_id` in `0..16`): S3 extension checker call.
    ExtCall {
        slot_id: u8,
        args: Vec<u8>,
        out_lits: Vec<u32>,
    },
    /// `0b111` (`sub5 = mask_3b` in `1..=7`): Resource conservation proof step.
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
    /// Input assumption / clause (`assume`), recorded in Section 2.
    Assume { is_premise: bool, lits: Vec<u32> },
    /// Resolution / RUP derivation (`resolution` / `rup`).
    Resolution { lits: Vec<u32>, hints: Vec<u32> },
    /// Equality transitivity chain (`trans`).
    Trans { target_eq_term: u32, hops: Vec<u32> },
    /// Equality congruence step (`cong`).
    Cong { target_eq_term: u32, hops: Vec<u32> },
    /// ADT constructor disjointness (`adt_disjoint`).
    AdtDisjoint { lhs_term: u32, rhs_term: u32 },
    /// ADT constructor injectivity (`adt_inject`).
    AdtInject {
        lhs_term: u32,
        rhs_term: u32,
        field_idx: u32,
    },
    /// Linear arithmetic Farkas combination (`la_generic`).
    LaGeneric {
        pairs: Vec<(u32, [u8; 32])>,
        out_le_term: Option<u32>,
    },
    /// Premise anti-tautology concrete witness.
    AntiTautWitness { assigns: Vec<WitnessAssign> },
    /// Clause deletion (`del`).
    Delete { clause_ids: Vec<u32> },
    /// S3 extension checker step (`ext_call`).
    ExtCall {
        slot_id: u8,
        args: Vec<u8>,
        out_lits: Vec<u32>,
    },
    /// Resource conservation check (`res_cons`).
    ResCons {
        mask_3b: u8,
        in_terms: Vec<u32>,
        out_terms: Vec<u32>,
        budget_term: u32,
        proof_clause_id: u32,
    },
}

/// Complete Alethe proof trace over a topological Term DAG.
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
    /// Creates an empty certificate emitter.
    #[must_use]
    pub fn new(require_anti_taut: bool) -> Self {
        Self {
            terms: Vec::new(),
            intern: BTreeMap::new(),
            clauses: Vec::new(),
            steps: Vec::new(),
            require_anti_taut,
        }
    }

    /// Interns a [`DagTerm`] in topological order, deduplicating identical nodes.
    pub fn intern_term(&mut self, term: DagTerm) -> Result<u32, EmitError> {
        if let Some(&id) = self.intern.get(&term) {
            return Ok(id);
        }
        let next_id = u32::try_from(self.terms.len()).map_err(|_| EmitError::VarintOverflow(u32::MAX))?;
        if next_id > PREFIX_VARINT4_MAX {
            return Err(EmitError::VarintOverflow(next_id));
        }
        validate_term_children(next_id, &term)?;
        self.terms.push(term.clone());
        self.intern.insert(term, next_id);
        Ok(next_id)
    }

    /// Adds a Section 2 input clause and returns its 1-based clause ID.
    pub fn add_input_clause(&mut self, is_premise: bool, lits: Vec<u32>) -> Result<u32, EmitError> {
        for &lit in &lits {
            let tid = (lit >> 1) as usize;
            if tid >= self.terms.len() {
                return Err(EmitError::LiteralTermOob {
                    term_id: lit >> 1,
                    term_count: self.terms.len(),
                });
            }
        }
        self.clauses.push(InputClause { is_premise, lits });
        u32::try_from(self.clauses.len()).map_err(|_| EmitError::VarintOverflow(u32::MAX))
    }

    /// Appends a Section 3 [`ProofStep`].
    pub fn push_step(&mut self, step: ProofStep) {
        self.steps.push(step);
    }

    /// Encodes all 3 sections, computes `vc_sha256` and `target_sha256`, and
    /// emits the complete 48B-header + payload `GFC3-v1 Raw` byte stream.
    pub fn finish(&self, artifact_sha256: &[u8; 32]) -> Result<Gfc3Certificate, EmitError> {
        let mut sec1 = Vec::new();
        encode_section1(&self.terms, &mut sec1)?;

        let mut sec2 = Vec::new();
        encode_section2(&self.clauses, self.terms.len(), &mut sec2)?;

        let mut sec3 = Vec::new();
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
            0u16
        };

        let vc_sha256 = compute_vc_sha256(&sec1, &sec2);
        let target_sha256 = compute_target_sha256(artifact_sha256, &vc_sha256);

        let mut bytes = Vec::with_capacity(GFC3_HEADER_LEN + payload_len_usize);
        bytes.extend_from_slice(&GFC3_MAGIC);
        bytes.extend_from_slice(&GFC3_VERSION.to_le_bytes());
        bytes.extend_from_slice(&flags.to_le_bytes());
        bytes.extend_from_slice(&payload_len.to_le_bytes());
        bytes.extend_from_slice(&target_sha256);
        bytes.extend_from_slice(&sec1);
        bytes.extend_from_slice(&sec2);
        bytes.extend_from_slice(&sec3);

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
        let node_id = u32::try_from(idx).map_err(|_| EmitError::VarintOverflow(u32::MAX))?;
        validate_term_children(node_id, term)?;
        emitter.terms.push(term.clone());
    }
    for step in &trace.steps {
        match step {
            AletheStep::Assume { is_premise, lits } => {
                emitter.add_input_clause(*is_premise, lits.clone())?;
            }
            AletheStep::Resolution { lits, hints } => {
                emitter.push_step(ProofStep::RupAdd {
                    lits: lits.clone(),
                    hints: hints.clone(),
                });
            }
            AletheStep::Trans {
                target_eq_term,
                hops,
            } => {
                emitter.push_step(ProofStep::EqChain {
                    is_congruence: false,
                    target_eq_term: *target_eq_term,
                    hops: hops.clone(),
                });
            }
            AletheStep::Cong {
                target_eq_term,
                hops,
            } => {
                emitter.push_step(ProofStep::EqChain {
                    is_congruence: true,
                    target_eq_term: *target_eq_term,
                    hops: hops.clone(),
                });
            }
            AletheStep::AdtDisjoint { lhs_term, rhs_term } => {
                emitter.push_step(ProofStep::AdtRule {
                    is_inject: false,
                    lhs_term: *lhs_term,
                    rhs_term: *rhs_term,
                    field_idx: None,
                });
            }
            AletheStep::AdtInject {
                lhs_term,
                rhs_term,
                field_idx,
            } => {
                emitter.push_step(ProofStep::AdtRule {
                    is_inject: true,
                    lhs_term: *lhs_term,
                    rhs_term: *rhs_term,
                    field_idx: Some(*field_idx),
                });
            }
            AletheStep::LaGeneric { pairs, out_le_term } => {
                emitter.push_step(ProofStep::FarkasI256 {
                    derive_le: out_le_term.is_some(),
                    pairs: pairs.clone(),
                    out_le_term: *out_le_term,
                });
            }
            AletheStep::AntiTautWitness { assigns } => {
                emitter.push_step(ProofStep::AntiTaut {
                    assigns: assigns.clone(),
                });
            }
            AletheStep::Delete { clause_ids } => {
                emitter.push_step(ProofStep::Del {
                    clause_ids: clause_ids.clone(),
                });
            }
            AletheStep::ExtCall {
                slot_id,
                args,
                out_lits,
            } => {
                emitter.push_step(ProofStep::ExtCall {
                    slot_id: *slot_id,
                    args: args.clone(),
                    out_lits: out_lits.clone(),
                });
            }
            AletheStep::ResCons {
                mask_3b,
                in_terms,
                out_terms,
                budget_term,
                proof_clause_id,
            } => {
                emitter.push_step(ProofStep::ResCons {
                    mask_3b: *mask_3b,
                    in_terms: in_terms.clone(),
                    out_terms: out_terms.clone(),
                    budget_term: *budget_term,
                    proof_clause_id: *proof_clause_id,
                });
            }
        }
    }
    emitter.finish(artifact_sha256)
}

fn push_pv4(out: &mut Vec<u8>, value: u32) -> Result<(), EmitError> {
    let (buf, len) = encode_prefix_varint4(value).map_err(|_| EmitError::VarintOverflow(value))?;
    out.extend_from_slice(&buf[..len]);
    Ok(())
}

fn validate_term_children(node_id: u32, term: &DagTerm) -> Result<(), EmitError> {
    let check = |child_id: u32| -> Result<(), EmitError> {
        if child_id >= node_id {
            Err(EmitError::TermCycleOrOob { node_id, child_id })
        } else {
            Ok(())
        }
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
        DagTerm::App { args, .. } => {
            for &arg in args {
                check(arg)?;
            }
            Ok(())
        }
        DagTerm::AdtCtor { fields, .. } => {
            for &field in fields {
                check(field)?;
            }
            Ok(())
        }
    }
}

fn encode_section1(terms: &[DagTerm], out: &mut Vec<u8>) -> Result<(), EmitError> {
    let count = u32::try_from(terms.len()).map_err(|_| EmitError::VarintOverflow(u32::MAX))?;
    push_pv4(out, count)?;
    for (idx, term) in terms.iter().enumerate() {
        validate_term_children(idx as u32, term)?;
        match term {
            DagTerm::BoolConst(b) => {
                out.push(TERM_BOOL_CONST);
                out.push(u8::from(*b));
            }
            DagTerm::I256Const(bytes) => {
                out.push(TERM_I256_CONST);
                out.extend_from_slice(bytes);
            }
            DagTerm::I64Const(v) => {
                out.push(TERM_I64_CONST);
                out.extend_from_slice(&v.to_le_bytes());
            }
            DagTerm::Var { sort, sym_id } => {
                out.push(TERM_VAR);
                out.push(*sort as u8);
                push_pv4(out, *sym_id)?;
            }
            DagTerm::Not(a) => {
                out.push(TERM_NOT);
                push_pv4(out, *a)?;
            }
            DagTerm::Eq(a, b) => {
                out.push(TERM_EQ);
                push_pv4(out, *a)?;
                push_pv4(out, *b)?;
            }
            DagTerm::Le(a, b) => {
                out.push(TERM_LE);
                push_pv4(out, *a)?;
                push_pv4(out, *b)?;
            }
            DagTerm::Add(a, b) => {
                out.push(TERM_ADD);
                push_pv4(out, *a)?;
                push_pv4(out, *b)?;
            }
            DagTerm::MulConst { coeff_le, arg } => {
                out.push(TERM_MUL_CONST);
                out.extend_from_slice(coeff_le);
                push_pv4(out, *arg)?;
            }
            DagTerm::App { fn_id, args } => {
                out.push(TERM_APP);
                push_pv4(out, *fn_id)?;
                push_pv4(out, args.len() as u32)?;
                for &arg in args {
                    push_pv4(out, arg)?;
                }
            }
            DagTerm::AdtCtor {
                type_id,
                ctor_tag,
                fields,
            } => {
                out.push(TERM_ADT_CTOR);
                push_pv4(out, *type_id)?;
                push_pv4(out, *ctor_tag)?;
                push_pv4(out, fields.len() as u32)?;
                for &field in fields {
                    push_pv4(out, field)?;
                }
            }
            DagTerm::AdtProj {
                ctor_tag,
                field_idx,
                arg,
            } => {
                out.push(TERM_ADT_PROJ);
                push_pv4(out, *ctor_tag)?;
                push_pv4(out, *field_idx)?;
                push_pv4(out, *arg)?;
            }
        }
    }
    Ok(())
}

fn encode_section2(
    clauses: &[InputClause],
    term_count: usize,
    out: &mut Vec<u8>,
) -> Result<(), EmitError> {
    let count = u32::try_from(clauses.len()).map_err(|_| EmitError::VarintOverflow(u32::MAX))?;
    push_pv4(out, count)?;
    for cl in clauses {
        out.push(if cl.is_premise {
            CLAUSE_FLAG_IS_PREMISE
        } else {
            0u8
        });
        push_pv4(out, cl.lits.len() as u32)?;
        for &lit in &cl.lits {
            if ((lit >> 1) as usize) >= term_count {
                return Err(EmitError::LiteralTermOob {
                    term_id: lit >> 1,
                    term_count,
                });
            }
            push_pv4(out, lit)?;
        }
    }
    Ok(())
}

fn is_i256_positive(le_bytes: &[u8; 32]) -> bool {
    // Two's complement sign bit is bit 7 of byte 31.
    if (le_bytes[31] & 0x80) != 0 {
        return false;
    }
    le_bytes.iter().any(|&b| b != 0)
}

fn encode_section3(
    steps: &[ProofStep],
    term_count: usize,
    input_clause_count: usize,
    out: &mut Vec<u8>,
) -> Result<(bool, bool), EmitError> {
    let mut derived_empty = false;
    let mut seen_anti_taut = false;
    let mut clause_count = input_clause_count as u32;

    let check_lit = |lit: u32| -> Result<(), EmitError> {
        if ((lit >> 1) as usize) >= term_count {
            Err(EmitError::LiteralTermOob {
                term_id: lit >> 1,
                term_count,
            })
        } else {
            Ok(())
        }
    };

    for step in steps {
        match step {
            ProofStep::RupAdd { lits, hints } => {
                out.push(step_tag(OP_RUP_ADD, 0));
                push_pv4(out, lits.len() as u32)?;
                for &lit in lits {
                    check_lit(lit)?;
                    push_pv4(out, lit)?;
                }
                push_pv4(out, hints.len() as u32)?;
                for &cid in hints {
                    if cid == 0 || cid > clause_count {
                        return Err(EmitError::InvalidClauseRef {
                            clause_id: cid,
                            max_clause_id: clause_count,
                        });
                    }
                    push_pv4(out, cid)?;
                }
                if lits.is_empty() {
                    derived_empty = true;
                }
                clause_count = clause_count.saturating_add(1);
            }
            ProofStep::EqChain {
                is_congruence,
                target_eq_term,
                hops,
            } => {
                if (*target_eq_term as usize) >= term_count {
                    return Err(EmitError::LiteralTermOob {
                        term_id: *target_eq_term,
                        term_count,
                    });
                }
                out.push(step_tag(OP_EQ_CHAIN, u8::from(*is_congruence)));
                push_pv4(out, *target_eq_term)?;
                push_pv4(out, hops.len() as u32)?;
                for &cid in hops {
                    if !*is_congruence && (cid == 0 || cid > clause_count) {
                        return Err(EmitError::InvalidClauseRef {
                            clause_id: cid,
                            max_clause_id: clause_count,
                        });
                    }
                    if *is_congruence && cid > clause_count {
                        return Err(EmitError::InvalidClauseRef {
                            clause_id: cid,
                            max_clause_id: clause_count,
                        });
                    }
                    push_pv4(out, cid)?;
                }
                clause_count = clause_count.saturating_add(1);
            }
            ProofStep::AdtRule {
                is_inject,
                lhs_term,
                rhs_term,
                field_idx,
            } => {
                if (*lhs_term as usize) >= term_count {
                    return Err(EmitError::LiteralTermOob {
                        term_id: *lhs_term,
                        term_count,
                    });
                }
                if (*rhs_term as usize) >= term_count {
                    return Err(EmitError::LiteralTermOob {
                        term_id: *rhs_term,
                        term_count,
                    });
                }
                out.push(step_tag(OP_ADT_RULE, u8::from(*is_inject)));
                push_pv4(out, *lhs_term)?;
                push_pv4(out, *rhs_term)?;
                if *is_inject {
                    let fi = field_idx
                        .ok_or(EmitError::InvalidAdtRule("inject requires field_idx"))?;
                    push_pv4(out, fi)?;
                } else if field_idx.is_some() {
                    return Err(EmitError::InvalidAdtRule("disjoint forbids field_idx"));
                }
                clause_count = clause_count.saturating_add(1);
            }
            ProofStep::FarkasI256 {
                derive_le,
                pairs,
                out_le_term,
            } => {
                if pairs.is_empty() {
                    return Err(EmitError::InvalidFarkasStep("pairs must be non-empty"));
                }
                out.push(step_tag(OP_FARKAS_I256, u8::from(*derive_le)));
                push_pv4(out, pairs.len() as u32)?;
                for (cid, coeff) in pairs {
                    if *cid == 0 || *cid > clause_count {
                        return Err(EmitError::InvalidClauseRef {
                            clause_id: *cid,
                            max_clause_id: clause_count,
                        });
                    }
                    if !is_i256_positive(coeff) {
                        return Err(EmitError::InvalidFarkasStep(
                            "coefficient must be strictly positive",
                        ));
                    }
                    push_pv4(out, *cid)?;
                    out.extend_from_slice(coeff);
                }
                if *derive_le {
                    let tid = out_le_term
                        .ok_or(EmitError::InvalidFarkasStep("derive_le requires out_le_term"))?;
                    if (tid as usize) >= term_count {
                        return Err(EmitError::LiteralTermOob {
                            term_id: tid,
                            term_count,
                        });
                    }
                    push_pv4(out, tid)?;
                } else {
                    if out_le_term.is_some() {
                        return Err(EmitError::InvalidFarkasStep(
                            "derive_empty forbids out_le_term",
                        ));
                    }
                    derived_empty = true;
                }
                clause_count = clause_count.saturating_add(1);
            }
            ProofStep::AntiTaut { assigns } => {
                out.push(step_tag(OP_ANTI_TAUT, 0));
                push_pv4(out, assigns.len() as u32)?;
                for assign in assigns {
                    if (assign.var_term_id as usize) >= term_count {
                        return Err(EmitError::LiteralTermOob {
                            term_id: assign.var_term_id,
                            term_count,
                        });
                    }
                    push_pv4(out, assign.var_term_id)?;
                    match &assign.value {
                        WitnessValue::Bool(b) => {
                            out.push(TermSort::Bool as u8);
                            out.push(u8::from(*b));
                        }
                        WitnessValue::Int(bytes) => {
                            out.push(TermSort::Int as u8);
                            out.extend_from_slice(bytes);
                        }
                        WitnessValue::Adt(ctor_tag) => {
                            out.push(TermSort::Adt as u8);
                            push_pv4(out, *ctor_tag)?;
                        }
                    }
                }
                seen_anti_taut = true;
            }
            ProofStep::Del { clause_ids } => {
                out.push(step_tag(OP_DEL, 0));
                push_pv4(out, clause_ids.len() as u32)?;
                for &cid in clause_ids {
                    if cid == 0 || cid > clause_count {
                        return Err(EmitError::InvalidClauseRef {
                            clause_id: cid,
                            max_clause_id: clause_count,
                        });
                    }
                    push_pv4(out, cid)?;
                }
            }
            ProofStep::ExtCall {
                slot_id,
                args,
                out_lits,
            } => {
                if *slot_id >= 16 {
                    return Err(EmitError::InvalidExtSlot(*slot_id));
                }
                out.push(step_tag(OP_EXT_CALL, *slot_id));
                push_pv4(out, args.len() as u32)?;
                out.extend_from_slice(args);
                push_pv4(out, out_lits.len() as u32)?;
                for &lit in out_lits {
                    check_lit(lit)?;
                    push_pv4(out, lit)?;
                }
                if out_lits.is_empty() {
                    derived_empty = true;
                }
                clause_count = clause_count.saturating_add(1);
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
                if (*budget_term as usize) >= term_count {
                    return Err(EmitError::LiteralTermOob {
                        term_id: *budget_term,
                        term_count,
                    });
                }
                if *proof_clause_id == 0 || *proof_clause_id > clause_count {
                    return Err(EmitError::InvalidClauseRef {
                        clause_id: *proof_clause_id,
                        max_clause_id: clause_count,
                    });
                }
                out.push(step_tag(OP_RES_CONS, *mask_3b));
                push_pv4(out, in_terms.len() as u32)?;
                for &t in in_terms {
                    if (t as usize) >= term_count {
                        return Err(EmitError::LiteralTermOob {
                            term_id: t,
                            term_count,
                        });
                    }
                    push_pv4(out, t)?;
                }
                push_pv4(out, out_terms.len() as u32)?;
                for &t in out_terms {
                    if (t as usize) >= term_count {
                        return Err(EmitError::LiteralTermOob {
                            term_id: t,
                            term_count,
                        });
                    }
                    push_pv4(out, t)?;
                }
                push_pv4(out, *budget_term)?;
                push_pv4(out, *proof_clause_id)?;
                clause_count = clause_count.saturating_add(1);
            }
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
    /// Tautologically true predicate.
    True,
    /// Unsatisfiable predicate.
    False,
    /// Boolean proposition holds (`atom`).
    Atom(String),
    /// Negated boolean proposition (`!atom`).
    NotAtom(String),
    /// Lower bound (`var >= bound`).
    Ge { var: String, bound: i64 },
    /// Upper bound (`var <= bound`).
    Le { var: String, bound: i64 },
    /// Exact integer equality (`var == value`).
    Eq { var: String, value: i64 },
    /// Integer disequality (`var != value`).
    Neq { var: String, value: i64 },
}

impl ContractPredicate {
    /// Returns the logical negation of this predicate.
    #[must_use]
    pub fn negate(&self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Atom(s) => Self::NotAtom(s.clone()),
            Self::NotAtom(s) => Self::Atom(s.clone()),
            Self::Ge { var, bound } => match bound.checked_sub(1) {
                Some(upper) => Self::Le {
                    var: var.clone(),
                    bound: upper,
                },
                None => Self::False,
            },
            Self::Le { var, bound } => match bound.checked_add(1) {
                Some(lower) => Self::Ge {
                    var: var.clone(),
                    bound: lower,
                },
                None => Self::False,
            },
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

/// Named contract clause inside a [`ContractBundle`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContractClause {
    pub id: String,
    pub predicate: ContractPredicate,
}

impl ContractClause {
    /// Constructs a new contract clause.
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
    /// Invariants guaranteed to hold across module transitions.
    pub always: Vec<ContractClause>,
    /// Preconditions required at call entry.
    pub keep: Vec<ContractClause>,
    /// Forbidden states that must never be reachable.
    pub never: Vec<ContractClause>,
}

impl ContractBundle {
    /// Creates an empty contract bundle for `module_name`.
    #[must_use]
    pub fn new(module_name: impl Into<String>) -> Self {
        Self {
            module_name: module_name.into(),
            always: Vec::new(),
            keep: Vec::new(),
            never: Vec::new(),
        }
    }

    /// Adds an `always` invariant.
    pub fn add_always(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.always.push(ContractClause::new(id, predicate));
    }

    /// Adds a `keep` precondition.
    pub fn add_keep(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.keep.push(ContractClause::new(id, predicate));
    }

    /// Adds a `never` forbidden state.
    pub fn add_never(&mut self, id: impl Into<String>, predicate: ContractPredicate) {
        self.never.push(ContractClause::new(id, predicate));
    }
}

/// Classification of a single callee obligation checked against caller guarantees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ObligationKind {
    CalleeKeep,
    CalleeNever,
    InvariantCompatibility,
}

/// Result of checking one assume-guarantee obligation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObligationVerdict {
    /// Obligation is logically entailed by the caller's guarantees.
    Discharged,
    /// Caller guarantees directly contradict the obligation.
    Violated { reason: String },
    /// Caller guarantees are consistent with but do not entail the obligation.
    Unproven { reason: String },
}

/// Per-obligation diagnostic entry in a [`CompositionReport`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObligationCheck {
    pub clause_id: String,
    pub kind: ObligationKind,
    pub verdict: ObligationVerdict,
}

/// Aggregate result of checking caller guarantees against callee obligations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionReport {
    pub caller: String,
    pub callee: String,
    pub checks: Vec<ObligationCheck>,
}

impl CompositionReport {
    /// Returns `true` iff every obligation was discharged without violation or gap.
    #[must_use]
    pub fn is_sound(&self) -> bool {
        self.checks
            .iter()
            .all(|c| matches!(c.verdict, ObligationVerdict::Discharged))
    }

    /// Returns all obligations that were violated or left unproven.
    #[must_use]
    pub fn failed_checks(&self) -> Vec<&ObligationCheck> {
        self.checks
            .iter()
            .filter(|c| !matches!(c.verdict, ObligationVerdict::Discharged))
            .collect()
    }
}

/// Interval + boolean fact environment derived from caller guarantees.
#[derive(Debug, Default)]
struct GuaranteeEnv {
    contradictory: bool,
    bool_facts: BTreeMap<String, bool>,
    int_min: BTreeMap<String, i64>,
    int_max: BTreeMap<String, i64>,
    int_neq: BTreeMap<String, Vec<i64>>,
}

impl GuaranteeEnv {
    fn assume(&mut self, pred: &ContractPredicate) {
        match pred {
            ContractPredicate::True => {}
            ContractPredicate::False => self.contradictory = true,
            ContractPredicate::Atom(name) => {
                if let Some(&existing) = self.bool_facts.get(name) {
                    if !existing {
                        self.contradictory = true;
                    }
                } else {
                    self.bool_facts.insert(name.clone(), true);
                }
            }
            ContractPredicate::NotAtom(name) => {
                if let Some(&existing) = self.bool_facts.get(name) {
                    if existing {
                        self.contradictory = true;
                    }
                } else {
                    self.bool_facts.insert(name.clone(), false);
                }
            }
            ContractPredicate::Ge { var, bound } => {
                let entry = self.int_min.entry(var.clone()).or_insert(i64::MIN);
                if *bound > *entry {
                    *entry = *bound;
                }
                self.check_int_var(var);
            }
            ContractPredicate::Le { var, bound } => {
                let entry = self.int_max.entry(var.clone()).or_insert(i64::MAX);
                if *bound < *entry {
                    *entry = *bound;
                }
                self.check_int_var(var);
            }
            ContractPredicate::Eq { var, value } => {
                let min_e = self.int_min.entry(var.clone()).or_insert(i64::MIN);
                if *value > *min_e {
                    *min_e = *value;
                }
                let max_e = self.int_max.entry(var.clone()).or_insert(i64::MAX);
                if *value < *max_e {
                    *max_e = *value;
                }
                self.check_int_var(var);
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
        if lo > hi {
            self.contradictory = true;
            return;
        }
        if lo == hi
            && let Some(neqs) = self.int_neq.get(var)
            && neqs.contains(&lo)
        {
            self.contradictory = true;
        }
    }

    /// Returns `true` iff `self` logically entails `pred`.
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
                if self.int_min.get(var).is_some_and(|&lo| lo > *value)
                    || self.int_max.get(var).is_some_and(|&hi| hi < *value)
                {
                    return true;
                }
                self.int_neq
                    .get(var)
                    .is_some_and(|neqs| neqs.contains(value))
            }
        }
    }

    /// Returns `true` iff `self` directly contradicts `pred` (i.e. entails `!pred`).
    fn contradicts(&self, pred: &ContractPredicate) -> bool {
        self.entails(&pred.negate())
    }
}

/// Modular Assume-Guarantee contract composer verifying caller guarantees
/// against callee `keep` preconditions, `never` forbidden states, and `always`
/// invariant compatibility.
#[derive(Debug, Default, Clone, Copy)]
pub struct AssumeGuaranteeComposer;

impl AssumeGuaranteeComposer {
    /// Checks all obligations of `callee` against the guarantees of `caller`.
    #[must_use]
    pub fn check_call(caller: &ContractBundle, callee: &ContractBundle) -> CompositionReport {
        let mut env = GuaranteeEnv::default();
        for c in &caller.always {
            env.assume(&c.predicate);
        }
        for c in &caller.keep {
            env.assume(&c.predicate);
        }
        for c in &caller.never {
            env.assume(&c.predicate.negate());
        }

        let mut checks = Vec::with_capacity(
            callee.keep.len() + callee.never.len() + callee.always.len(),
        );

        for req in &callee.keep {
            let verdict = if env.entails(&req.predicate) {
                ObligationVerdict::Discharged
            } else if env.contradicts(&req.predicate) {
                ObligationVerdict::Violated {
                    reason: format!(
                        "caller '{}' contradicts callee '{}' keep '{}'",
                        caller.module_name, callee.module_name, req.id
                    ),
                }
            } else {
                ObligationVerdict::Unproven {
                    reason: format!(
                        "caller '{}' does not entail callee '{}' keep '{}'",
                        caller.module_name, callee.module_name, req.id
                    ),
                }
            };
            checks.push(ObligationCheck {
                clause_id: req.id.clone(),
                kind: ObligationKind::CalleeKeep,
                verdict,
            });
        }

        for forbidden in &callee.never {
            let safe_pred = forbidden.predicate.negate();
            let verdict = if env.entails(&safe_pred) {
                ObligationVerdict::Discharged
            } else if env.entails(&forbidden.predicate) {
                ObligationVerdict::Violated {
                    reason: format!(
                        "caller '{}' reaches callee '{}' forbidden state '{}'",
                        caller.module_name, callee.module_name, forbidden.id
                    ),
                }
            } else {
                ObligationVerdict::Unproven {
                    reason: format!(
                        "caller '{}' does not exclude callee '{}' forbidden state '{}'",
                        caller.module_name, callee.module_name, forbidden.id
                    ),
                }
            };
            checks.push(ObligationCheck {
                clause_id: forbidden.id.clone(),
                kind: ObligationKind::CalleeNever,
                verdict,
            });
        }

        for inv in &callee.always {
            let verdict = if env.contradicts(&inv.predicate) {
                ObligationVerdict::Violated {
                    reason: format!(
                        "callee '{}' invariant '{}' conflicts with caller '{}' guarantees",
                        callee.module_name, inv.id, caller.module_name
                    ),
                }
            } else {
                ObligationVerdict::Discharged
            };
            checks.push(ObligationCheck {
                clause_id: inv.id.clone(),
                kind: ObligationKind::InvariantCompatibility,
                verdict,
            });
        }

        CompositionReport {
            caller: caller.module_name.clone(),
            callee: callee.module_name.clone(),
            checks,
        }
    }

    /// Composes `caller` and `callee` into a combined [`ContractBundle`] when
    /// all call obligations are soundly discharged; returns the failing
    /// [`CompositionReport`] otherwise.
    pub fn compose(
        caller: &ContractBundle,
        callee: &ContractBundle,
    ) -> Result<ContractBundle, CompositionReport> {
        let report = Self::check_call(caller, callee);
        if !report.is_sound() {
            return Err(report);
        }
        let mut combined = ContractBundle::new(format!(
            "{}::{}",
            caller.module_name, callee.module_name
        ));
        combined.always.extend(caller.always.iter().cloned());
        combined.always.extend(callee.always.iter().cloned());
        combined.keep.extend(caller.keep.iter().cloned());
        combined.never.extend(caller.never.iter().cloned());
        combined.never.extend(callee.never.iter().cloned());
        Ok(combined)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emit_rup_del_and_anti_taut_certificate() {
        let artifact = [0x11u8; 32];
        let mut emitter = Gfc3Emitter::new(true);
        let p = emitter
            .intern_term(DagTerm::Var {
                sort: TermSort::Bool,
                sym_id: 0,
            })
            .expect("term p");
        let q = emitter
            .intern_term(DagTerm::Var {
                sort: TermSort::Bool,
                sym_id: 1,
            })
            .expect("term q");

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
            assigns: vec![WitnessAssign {
                var_term_id: p,
                value: WitnessValue::Bool(true),
            }],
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

        let cert = emitter.finish(&artifact).expect("valid cert");
        assert_eq!(&cert.bytes[0..8], &GFC3_MAGIC);
        assert_eq!(u16::from_le_bytes([cert.bytes[8], cert.bytes[9]]), GFC3_VERSION);
        assert_eq!(
            u16::from_le_bytes([cert.bytes[10], cert.bytes[11]]),
            GFC3_FLAG_REQ_ANTI_TAUT
        );
        assert_eq!(
            u32::from_le_bytes([cert.bytes[12], cert.bytes[13], cert.bytes[14], cert.bytes[15]]),
            cert.payload_len
        );
        assert_eq!(&cert.bytes[16..48], &cert.target_sha256);
        assert_eq!(cert.bytes.len(), GFC3_HEADER_LEN + cert.payload_len as usize);
        assert_eq!(cert.quota(), 16u64 * (48u64 + u64::from(cert.payload_len)));
    }

    #[test]
    fn lower_alethe_trace_all_eight_opcodes() {
        let artifact = [0x42u8; 32];
        // Terms:
        // 0: x (Int), 1: y (Int), 2: 0 (I64), 3: x <= y, 4: y <= x, 5: x == y,
        // 6: CtorA(), 7: CtorB(), 8: CtorA == CtorB
        let terms = vec![
            DagTerm::Var {
                sort: TermSort::Int,
                sym_id: 0,
            },
            DagTerm::Var {
                sort: TermSort::Int,
                sym_id: 1,
            },
            DagTerm::I64Const(0),
            DagTerm::Le(0, 1),
            DagTerm::Le(1, 0),
            DagTerm::Eq(0, 1),
            DagTerm::AdtCtor {
                type_id: 1,
                ctor_tag: 0,
                fields: vec![],
            },
            DagTerm::AdtCtor {
                type_id: 1,
                ctor_tag: 1,
                fields: vec![],
            },
            DagTerm::Eq(6, 7),
        ];
        let trace = AletheTrace {
            require_anti_taut: true,
            terms,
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
                        WitnessAssign {
                            var_term_id: 0,
                            value: WitnessValue::Int(i256_from_i64(1)),
                        },
                        WitnessAssign {
                            var_term_id: 1,
                            value: WitnessValue::Int(i256_from_i64(2)),
                        },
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

        let cert = lower_alethe_trace(&trace, &artifact).expect("8-opcode trace emits");
        assert_eq!(cert.term_count, 9);
        assert_eq!(cert.input_clause_count, 2);
        assert_eq!(cert.step_count, 8);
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
        caller.add_always(
            "bal_nonneg",
            ContractPredicate::Ge {
                var: "balance".into(),
                bound: 100,
            },
        );
        caller.add_always("auth_ok", ContractPredicate::Atom("authenticated".into()));
        caller.add_never("frozen", ContractPredicate::Atom("account_frozen".into()));

        let mut callee = ContractBundle::new("debit_service");
        callee.add_keep(
            "min_balance",
            ContractPredicate::Ge {
                var: "balance".into(),
                bound: 50,
            },
        );
        callee.add_keep("must_auth", ContractPredicate::Atom("authenticated".into()));
        callee.add_never("no_frozen", ContractPredicate::Atom("account_frozen".into()));
        callee.add_always(
            "fee_bounded",
            ContractPredicate::Le {
                var: "fee".into(),
                bound: 10,
            },
        );

        let composed = AssumeGuaranteeComposer::compose(&caller, &callee)
            .expect("caller guarantees discharge callee obligations");
        assert_eq!(composed.module_name, "ledger_caller::debit_service");
        assert_eq!(composed.always.len(), 3);

        let mut stricter_callee = callee.clone();
        stricter_callee.add_keep(
            "high_balance",
            ContractPredicate::Ge {
                var: "balance".into(),
                bound: 500,
            },
        );
        let report = AssumeGuaranteeComposer::check_call(&caller, &stricter_callee);
        assert!(!report.is_sound());
        assert_eq!(report.failed_checks().len(), 1);
        assert_eq!(report.failed_checks()[0].clause_id, "high_balance");
        assert!(matches!(
            report.failed_checks()[0].verdict,
            ObligationVerdict::Unproven { .. }
        ));
    }
}
