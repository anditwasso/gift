// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M4)
#![forbid(unsafe_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;

/// Positive-infinity timestamp sentinel (indicates currently valid / currently believed).
pub const TIME_INFINITY: i64 = i64::MAX;

/// Unique record identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordId(pub u64);

/// Half-open time interval `[start, end)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TimeInterval {
    pub start: i64,
    pub end: i64,
}

impl TimeInterval {
    pub fn new(start: i64, end: i64) -> Result<Self, LedgerError> {
        if start >= end {
            return Err(LedgerError::InvalidInterval { start, end });
        }
        Ok(Self { start, end })
    }

    pub fn from_open(start: i64) -> Result<Self, LedgerError> {
        Self::new(start, TIME_INFINITY)
    }

    #[inline]
    pub fn contains(&self, instant: i64) -> bool {
        instant >= self.start && instant < self.end
    }
}

/// Structured fact payload supported by the ledger.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactValue {
    Bool(bool),
    Int(i64),
    DecimalScaled { mantissa: i128, scale: u8 },
    Text(String),
}

/// Belnap four-valued logic (information order <=_k and truth order <=_t forming bilattice FOUR).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BelnapValue {
    /// Neither positive nor negative evidence (⊥).
    Unknown,
    /// Only positive evidence (t).
    True,
    /// Only negative evidence (f).
    False,
    /// Both positive and negative evidence, or incompatible payloads for a single-valued attribute (⊤).
    Conflict,
}

impl BelnapValue {
    /// Constructs a four-valued truth value from the presence of positive and negative evidence.
    #[inline]
    pub fn from_evidence(has_true: bool, has_false: bool) -> Self {
        match (has_true, has_false) {
            (false, false) => Self::Unknown,
            (true, false) => Self::True,
            (false, true) => Self::False,
            (true, true) => Self::Conflict,
        }
    }

    /// Information-order join (⊕_k): merges evidence from multiple sources.
    #[inline]
    pub fn k_join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unknown, x) | (x, Self::Unknown) => x,
            (Self::True, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Conflict,
        }
    }

    /// Information-order meet (⊗_k): extracts consensus across multiple sources.
    #[inline]
    pub fn k_meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Conflict, x) | (x, Self::Conflict) => x,
            (Self::True, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }

    /// Truth-order negation (¬).
    #[inline]
    pub fn t_not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
            Self::Conflict => Self::Conflict,
        }
    }

    /// Truth-order conjunction (∧; in bilattice FOUR, Unknown ∧ Conflict = False).
    #[inline]
    pub fn t_and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, x) | (x, Self::True) => x,
            (Self::Unknown, Self::Unknown) => Self::Unknown,
            (Self::Conflict, Self::Conflict) => Self::Conflict,
            (Self::Unknown, Self::Conflict) | (Self::Conflict, Self::Unknown) => Self::False,
        }
    }

    /// Truth-order disjunction (∨; in bilattice FOUR, Unknown ∨ Conflict = True).
    #[inline]
    pub fn t_or(self, other: Self) -> Self {
        match (self, other) {
            (Self::True, _) | (_, Self::True) => Self::True,
            (Self::False, x) | (x, Self::False) => x,
            (Self::Unknown, Self::Unknown) => Self::Unknown,
            (Self::Conflict, Self::Conflict) => Self::Conflict,
            (Self::Unknown, Self::Conflict) | (Self::Conflict, Self::Unknown) => Self::True,
        }
    }
}

/// Immutable bitemporal fact record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitemporalFact {
    pub record_id: RecordId,
    pub entity_id: String,
    pub attribute: String,
    pub payload: FactValue,
    /// `true` for a positive assertion; `false` for an explicit negative assertion (for Belnap logic).
    pub assertion: bool,
    pub valid_time: TimeInterval,
    pub tx_start: i64,
    pub supersedes: Option<RecordId>,
    pub reason: String,
}

/// Tamper-evident append-only log event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerPayload {
    Assert(BitemporalFact),
    /// Logically closes a prior record's transaction time (append-only; never mutates existing events).
    Supersede {
        target_id: RecordId,
        superseded_at_tt: i64,
        replaced_by: Option<RecordId>,
        reason: String,
    },
}

/// Hash-chain-sealed ledger event envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedLedgerEvent {
    pub seq: u64,
    pub payload: LedgerPayload,
    pub prev_hash: u128,
    pub event_hash: u128,
}

/// Belnap evaluation and conflict diagnostic for a single attribute at `(vt, tt)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeEvaluation {
    pub value: BelnapValue,
    pub active_records: Vec<RecordId>,
    pub positive_payloads: BTreeSet<FactValue>,
    pub negative_payloads: BTreeSet<FactValue>,
}

/// Complete time-travel snapshot of an entity at `(vt, tt)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitySnapshot {
    pub entity_id: String,
    pub vt: i64,
    pub tt: i64,
    pub attributes: BTreeMap<String, AttributeEvaluation>,
}

impl EntitySnapshot {
    /// Returns whether any attribute in this entity snapshot has a Belnap conflict.
    pub fn conflicted_attributes(&self) -> Vec<&str> {
        self.attributes
            .iter()
            .filter_map(|(attr, eval)| {
                if eval.value == BelnapValue::Conflict {
                    Some(attr.as_str())
                } else {
                    None
                }
            })
            .collect()
    }
}

/// Ledger error type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    InvalidInterval {
        start: i64,
        end: i64,
    },
    NonMonotonicTransactionTime {
        last_tt: i64,
        provided_tt: i64,
    },
    RecordNotFound(RecordId),
    AlreadySuperseded {
        record_id: RecordId,
        superseded_at_tt: i64,
    },
    ChainTampered {
        seq: u64,
        expected: u128,
        actual: u128,
    },
    InvalidObligationDeadlines {
        primary_deadline_vt: i64,
        ctd_deadline_vt: i64,
    },
}

impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInterval { start, end } => {
                write!(
                    f,
                    "invalid time interval [{start}, {end}): start must be < end"
                )
            }
            Self::NonMonotonicTransactionTime {
                last_tt,
                provided_tt,
            } => {
                write!(
                    f,
                    "transaction time must be monotonic: last={last_tt}, provided={provided_tt}"
                )
            }
            Self::RecordNotFound(id) => write!(f, "record {:?} not found", id),
            Self::AlreadySuperseded {
                record_id,
                superseded_at_tt,
            } => {
                write!(
                    f,
                    "record {:?} was already superseded at tt={superseded_at_tt}",
                    record_id
                )
            }
            Self::ChainTampered {
                seq,
                expected,
                actual,
            } => {
                write!(
                    f,
                    "ledger hash chain tampered at seq={seq}: expected={expected:#034x}, actual={actual:#034x}"
                )
            }
            Self::InvalidObligationDeadlines {
                primary_deadline_vt,
                ctd_deadline_vt,
            } => {
                write!(
                    f,
                    "CTD deadline ({ctd_deadline_vt}) must be strictly greater than primary deadline ({primary_deadline_vt})"
                )
            }
        }
    }
}

impl Error for LedgerError {}

/// Deterministic 128-bit FNV-1a digest (zero-dependency, cross-platform; hosts may swap in SHA-256/BLAKE3).
const FNV_OFFSET_BASIS_128: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV_PRIME_128: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;

struct Hasher128(u128);

impl Hasher128 {
    #[inline]
    fn new() -> Self {
        Self(FNV_OFFSET_BASIS_128)
    }

    #[inline]
    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u128::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME_128);
        }
    }

    #[inline]
    fn write_str(&mut self, s: &str) {
        self.write_bytes(&(s.len() as u64).to_le_bytes());
        self.write_bytes(s.as_bytes());
    }

    #[inline]
    fn write_fact_value(&mut self, val: &FactValue) {
        match val {
            FactValue::Bool(b) => {
                self.write_bytes(&[1, u8::from(*b)]);
            }
            FactValue::Int(i) => {
                self.write_bytes(&[2]);
                self.write_bytes(&i.to_le_bytes());
            }
            FactValue::DecimalScaled { mantissa, scale } => {
                self.write_bytes(&[3, *scale]);
                self.write_bytes(&mantissa.to_le_bytes());
            }
            FactValue::Text(s) => {
                self.write_bytes(&[4]);
                self.write_str(s);
            }
        }
    }

    fn finish(self) -> u128 {
        self.0
    }
}

fn compute_event_hash(seq: u64, prev_hash: u128, payload: &LedgerPayload) -> u128 {
    let mut h = Hasher128::new();
    h.write_bytes(&seq.to_le_bytes());
    h.write_bytes(&prev_hash.to_le_bytes());
    match payload {
        LedgerPayload::Assert(fact) => {
            h.write_bytes(&[0xA1]);
            h.write_bytes(&fact.record_id.0.to_le_bytes());
            h.write_str(&fact.entity_id);
            h.write_str(&fact.attribute);
            h.write_fact_value(&fact.payload);
            h.write_bytes(&[u8::from(fact.assertion)]);
            h.write_bytes(&fact.valid_time.start.to_le_bytes());
            h.write_bytes(&fact.valid_time.end.to_le_bytes());
            h.write_bytes(&fact.tx_start.to_le_bytes());
            match fact.supersedes {
                Some(prev) => {
                    h.write_bytes(&[1]);
                    h.write_bytes(&prev.0.to_le_bytes());
                }
                None => h.write_bytes(&[0]),
            }
            h.write_str(&fact.reason);
        }
        LedgerPayload::Supersede {
            target_id,
            superseded_at_tt,
            replaced_by,
            reason,
        } => {
            h.write_bytes(&[0xB2]);
            h.write_bytes(&target_id.0.to_le_bytes());
            h.write_bytes(&superseded_at_tt.to_le_bytes());
            match replaced_by {
                Some(rep) => {
                    h.write_bytes(&[1]);
                    h.write_bytes(&rep.0.to_le_bytes());
                }
                None => h.write_bytes(&[0]),
            }
            h.write_str(reason);
        }
    }
    h.finish()
}

/// Input parameters for [`BitemporalLedger::assert_fact`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactAssertionInput {
    pub entity_id: String,
    pub attribute: String,
    pub payload: FactValue,
    pub assertion: bool,
    pub valid_time: TimeInterval,
    pub tx_time: i64,
    pub reason: String,
}

/// Input parameters for [`BitemporalLedger::correct_fact`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactCorrectionInput {
    pub target_id: RecordId,
    pub new_payload: FactValue,
    pub new_assertion: bool,
    pub new_valid_time: TimeInterval,
    pub correction_tt: i64,
    pub reason: String,
}

/// Production bitemporal (Valid-Time x Transaction-Time) ledger.
#[derive(Debug, Default)]
pub struct BitemporalLedger {
    events: Vec<SealedLedgerEvent>,
    facts: BTreeMap<RecordId, BitemporalFact>,
    /// Transaction timestamp at which a record was logically closed (without mutating the original BitemporalFact).
    superseded_at: BTreeMap<RecordId, i64>,
    /// Entity index mapping `entity_id -> record_ids`.
    entity_index: BTreeMap<String, Vec<RecordId>>,
    next_record_id: u64,
    last_tx_time: Option<i64>,
}

impl BitemporalLedger {
    pub fn new() -> Self {
        Self {
            events: Vec::new(),
            facts: BTreeMap::new(),
            superseded_at: BTreeMap::new(),
            entity_index: BTreeMap::new(),
            next_record_id: 1,
            last_tx_time: None,
        }
    }

    #[inline]
    fn ensure_monotonic_tt(&self, tt: i64) -> Result<(), LedgerError> {
        if let Some(last_tt) = self.last_tx_time
            && tt < last_tt
        {
            return Err(LedgerError::NonMonotonicTransactionTime {
                last_tt,
                provided_tt: tt,
            });
        }
        Ok(())
    }

    fn append_event(&mut self, payload: LedgerPayload) {
        let seq = self.events.len() as u64;
        let prev_hash = self.events.last().map_or(0, |e| e.event_hash);
        let event_hash = compute_event_hash(seq, prev_hash, &payload);
        self.events.push(SealedLedgerEvent {
            seq,
            payload,
            prev_hash,
            event_hash,
        });
    }

    /// Appends a new bitemporal fact assertion.
    pub fn assert_fact(&mut self, input: FactAssertionInput) -> Result<RecordId, LedgerError> {
        self.ensure_monotonic_tt(input.tx_time)?;
        let record_id = RecordId(self.next_record_id);
        self.next_record_id = self.next_record_id.saturating_add(1);
        self.last_tx_time = Some(input.tx_time);

        let fact = BitemporalFact {
            record_id,
            entity_id: input.entity_id,
            attribute: input.attribute,
            payload: input.payload,
            assertion: input.assertion,
            valid_time: input.valid_time,
            tx_start: input.tx_time,
            supersedes: None,
            reason: input.reason,
        };

        if let Some(ids) = self.entity_index.get_mut(fact.entity_id.as_str()) {
            ids.push(record_id);
        } else {
            self.entity_index
                .insert(fact.entity_id.clone(), vec![record_id]);
        }
        self.facts.insert(record_id, fact.clone());
        self.append_event(LedgerPayload::Assert(fact));
        Ok(record_id)
    }

    /// Tamper-evident correction: logically closes `target_id` at `correction_tt` and appends a superseding record.
    pub fn correct_fact(&mut self, input: FactCorrectionInput) -> Result<RecordId, LedgerError> {
        let target_id = input.target_id;
        let correction_tt = input.correction_tt;
        self.ensure_monotonic_tt(correction_tt)?;
        let (old_entity_id, old_attribute) = {
            let old_fact = self
                .facts
                .get(&target_id)
                .ok_or(LedgerError::RecordNotFound(target_id))?;
            if let Some(&already_tt) = self.superseded_at.get(&target_id) {
                return Err(LedgerError::AlreadySuperseded {
                    record_id: target_id,
                    superseded_at_tt: already_tt,
                });
            }
            (old_fact.entity_id.clone(), old_fact.attribute.clone())
        };

        let new_id = RecordId(self.next_record_id);
        self.next_record_id = self.next_record_id.saturating_add(1);
        self.last_tx_time = Some(correction_tt);

        let reason_str = input.reason;
        self.superseded_at.insert(target_id, correction_tt);
        self.append_event(LedgerPayload::Supersede {
            target_id,
            superseded_at_tt: correction_tt,
            replaced_by: Some(new_id),
            reason: reason_str.clone(),
        });

        let replacement = BitemporalFact {
            record_id: new_id,
            entity_id: old_entity_id,
            attribute: old_attribute,
            payload: input.new_payload,
            assertion: input.new_assertion,
            valid_time: input.new_valid_time,
            tx_start: correction_tt,
            supersedes: Some(target_id),
            reason: reason_str,
        };

        if let Some(ids) = self.entity_index.get_mut(replacement.entity_id.as_str()) {
            ids.push(new_id);
        } else {
            self.entity_index
                .insert(replacement.entity_id.clone(), vec![new_id]);
        }
        self.facts.insert(new_id, replacement.clone());
        self.append_event(LedgerPayload::Assert(replacement));
        Ok(new_id)
    }

    /// Traces the full correction chain along `supersedes` pointers from the given record back to the initial assertion.
    pub fn correction_chain(
        &self,
        record_id: RecordId,
    ) -> Result<Vec<&BitemporalFact>, LedgerError> {
        let mut chain = Vec::new();
        let mut current = Some(record_id);
        while let Some(id) = current {
            let fact = self.facts.get(&id).ok_or(LedgerError::RecordNotFound(id))?;
            chain.push(fact);
            current = fact.supersedes;
        }
        Ok(chain)
    }

    /// Verifies that the entire append-only hash chain has not been tampered with.
    pub fn verify_chain_integrity(&self) -> Result<(), LedgerError> {
        let mut expected_prev = 0u128;
        for (idx, event) in self.events.iter().enumerate() {
            let seq = idx as u64;
            if event.seq != seq || event.prev_hash != expected_prev {
                return Err(LedgerError::ChainTampered {
                    seq,
                    expected: expected_prev,
                    actual: event.prev_hash,
                });
            }
            let recomputed = compute_event_hash(event.seq, event.prev_hash, &event.payload);
            if recomputed != event.event_hash {
                return Err(LedgerError::ChainTampered {
                    seq,
                    expected: recomputed,
                    actual: event.event_hash,
                });
            }
            expected_prev = event.event_hash;
        }
        Ok(())
    }

    /// Time-travel query at arbitrary `(vt, tt)`: evaluates a single entity attribute with Belnap conflict detection.
    pub fn evaluate_attribute(
        &self,
        entity_id: &str,
        attribute: &str,
        vt: i64,
        tt: i64,
    ) -> AttributeEvaluation {
        let mut active_records = Vec::new();
        let mut positive_payloads = BTreeSet::new();
        let mut negative_payloads = BTreeSet::new();
        let mut has_true = false;
        let mut has_false = false;

        if let Some(ids) = self.entity_index.get(entity_id) {
            for &id in ids {
                if let Some(fact) = self.facts.get(&id) {
                    if fact.attribute != attribute
                        || !fact.valid_time.contains(vt)
                        || tt < fact.tx_start
                    {
                        continue;
                    }
                    let tx_end = self
                        .superseded_at
                        .get(&id)
                        .copied()
                        .unwrap_or(TIME_INFINITY);
                    if tt < tx_end {
                        active_records.push(id);
                        if fact.assertion {
                            has_true = true;
                            positive_payloads.insert(fact.payload.clone());
                        } else {
                            has_false = true;
                            negative_payloads.insert(fact.payload.clone());
                        }
                    }
                }
            }
        }

        // 1) Both positive and negative assertions exist -> Belnap Conflict;
        // 2) Multiple distinct positive payloads for the same single-valued attribute -> Belnap Conflict.
        let value = if positive_payloads.len() > 1 {
            BelnapValue::Conflict
        } else {
            BelnapValue::from_evidence(has_true, has_false)
        };

        AttributeEvaluation {
            value,
            active_records,
            positive_payloads,
            negative_payloads,
        }
    }

    /// Time-travel query at arbitrary `(vt, tt)`: returns the full entity snapshot at that coordinate.
    pub fn query_snapshot(&self, entity_id: &str, vt: i64, tt: i64) -> EntitySnapshot {
        let mut attributes: BTreeMap<String, AttributeEvaluation> = BTreeMap::new();
        if let Some(ids) = self.entity_index.get(entity_id) {
            for &id in ids {
                let Some(fact) = self.facts.get(&id) else {
                    continue;
                };
                if !fact.valid_time.contains(vt) || tt < fact.tx_start {
                    continue;
                }
                let tx_end = self
                    .superseded_at
                    .get(&id)
                    .copied()
                    .unwrap_or(TIME_INFINITY);
                if tt >= tx_end {
                    continue;
                }
                if let Some(eval) = attributes.get_mut(fact.attribute.as_str()) {
                    eval.active_records.push(id);
                    if fact.assertion {
                        eval.positive_payloads.insert(fact.payload.clone());
                    } else {
                        eval.negative_payloads.insert(fact.payload.clone());
                    }
                } else {
                    let mut positive_payloads = BTreeSet::new();
                    let mut negative_payloads = BTreeSet::new();
                    if fact.assertion {
                        positive_payloads.insert(fact.payload.clone());
                    } else {
                        negative_payloads.insert(fact.payload.clone());
                    }
                    attributes.insert(
                        fact.attribute.clone(),
                        AttributeEvaluation {
                            value: BelnapValue::Unknown,
                            active_records: vec![id],
                            positive_payloads,
                            negative_payloads,
                        },
                    );
                }
            }
        }

        for eval in attributes.values_mut() {
            eval.value = if eval.positive_payloads.len() > 1 {
                BelnapValue::Conflict
            } else {
                BelnapValue::from_evidence(
                    !eval.positive_payloads.is_empty(),
                    !eval.negative_payloads.is_empty(),
                )
            };
        }

        EntitySnapshot {
            entity_id: entity_id.to_string(),
            vt,
            tt,
            attributes,
        }
    }

    #[inline]
    pub fn event_count(&self) -> usize {
        self.events.len()
    }
}

/// Chisholm Contrary-to-Duty (CTD) obligation specification.
///
/// Classical deontic logic structure:
/// - Primary obligation `O(primary)`: `primary_fact_attr` must be satisfied before `primary_deadline_vt`
/// - Contrary-to-duty `¬primary -> O(ctd)`: if primary is violated, `ctd_fact_attr` activates until `ctd_deadline_vt`
/// - Secondary escalation `¬ctd -> Escalate`: if CTD also fails, transitions deterministically to escalation without deontic explosion
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChisholmObligationSpec {
    pub obligation_id: String,
    pub entity_id: String,
    pub primary_fact_attr: String,
    pub primary_deadline_vt: i64,
    pub ctd_fact_attr: String,
    pub ctd_deadline_vt: i64,
    pub ctd_description: String,
    pub escalation_action: String,
}

/// Input parameters for [`ChisholmObligationSpec::new`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChisholmObligationParams {
    pub obligation_id: String,
    pub entity_id: String,
    pub primary_fact_attr: String,
    pub primary_deadline_vt: i64,
    pub ctd_fact_attr: String,
    pub ctd_deadline_vt: i64,
    pub ctd_description: String,
    pub escalation_action: String,
}

impl ChisholmObligationSpec {
    pub fn new(params: ChisholmObligationParams) -> Result<Self, LedgerError> {
        if params.ctd_deadline_vt <= params.primary_deadline_vt {
            return Err(LedgerError::InvalidObligationDeadlines {
                primary_deadline_vt: params.primary_deadline_vt,
                ctd_deadline_vt: params.ctd_deadline_vt,
            });
        }
        Ok(Self {
            obligation_id: params.obligation_id,
            entity_id: params.entity_id,
            primary_fact_attr: params.primary_fact_attr,
            primary_deadline_vt: params.primary_deadline_vt,
            ctd_fact_attr: params.ctd_fact_attr,
            ctd_deadline_vt: params.ctd_deadline_vt,
            ctd_description: params.ctd_description,
            escalation_action: params.escalation_action,
        })
    }
}

/// Evaluation state of the Chisholm CTD obligation state machine at `(vt, tt)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChisholmState {
    /// Primary obligation is not yet due and not yet fulfilled.
    Pending { primary_deadline_vt: i64 },
    /// Primary obligation fulfilled on time.
    FulfilledPrimary { evidence_records: Vec<RecordId> },
    /// Primary obligation violated; CTD obligation is active within its grace window.
    ViolatedPrimaryCtdActive {
        ctd_description: String,
        ctd_deadline_vt: i64,
    },
    /// Primary obligation violated, but remediated by fulfilling the CTD obligation within the grace window.
    FulfilledCtd { ctd_evidence_records: Vec<RecordId> },
    /// Both primary and CTD obligations failed; escalation triggered.
    ViolatedCtdEscalated { escalation_action: String },
    /// Conflicting Belnap evidence exists in the ledger; pause automated adjudication and escalate for arbitration.
    Conflicted {
        attribute: String,
        conflicting_records: Vec<RecordId>,
    },
}

/// Evaluates the Chisholm CTD obligation state machine at bitemporal coordinate `(vt, tt)`.
pub fn evaluate_chisholm_obligation(
    ledger: &BitemporalLedger,
    spec: &ChisholmObligationSpec,
    vt: i64,
    tt: i64,
) -> ChisholmState {
    // Primary obligation must hold before primary_deadline_vt (inclusive of the instant prior);
    // check at `vt` if before the deadline, otherwise at `primary_deadline_vt - 1` (half-open boundary).
    let primary_probe_vt = if vt < spec.primary_deadline_vt {
        vt
    } else {
        spec.primary_deadline_vt.saturating_sub(1)
    };
    let primary_eval = ledger.evaluate_attribute(
        &spec.entity_id,
        &spec.primary_fact_attr,
        primary_probe_vt,
        tt,
    );

    match primary_eval.value {
        BelnapValue::Conflict => {
            return ChisholmState::Conflicted {
                attribute: spec.primary_fact_attr.clone(),
                conflicting_records: primary_eval.active_records,
            };
        }
        BelnapValue::True => {
            return ChisholmState::FulfilledPrimary {
                evidence_records: primary_eval.active_records,
            };
        }
        BelnapValue::Unknown | BelnapValue::False => {
            if vt < spec.primary_deadline_vt {
                return ChisholmState::Pending {
                    primary_deadline_vt: spec.primary_deadline_vt,
                };
            }
        }
    }

    // Primary obligation violated: evaluate Contrary-to-Duty (CTD) state.
    let ctd_probe_vt = if vt < spec.ctd_deadline_vt {
        vt
    } else {
        spec.ctd_deadline_vt.saturating_sub(1)
    };
    let ctd_eval =
        ledger.evaluate_attribute(&spec.entity_id, &spec.ctd_fact_attr, ctd_probe_vt, tt);

    match ctd_eval.value {
        BelnapValue::Conflict => ChisholmState::Conflicted {
            attribute: spec.ctd_fact_attr.clone(),
            conflicting_records: ctd_eval.active_records,
        },
        BelnapValue::True => ChisholmState::FulfilledCtd {
            ctd_evidence_records: ctd_eval.active_records,
        },
        BelnapValue::Unknown | BelnapValue::False => {
            if vt < spec.ctd_deadline_vt {
                ChisholmState::ViolatedPrimaryCtdActive {
                    ctd_description: spec.ctd_description.clone(),
                    ctd_deadline_vt: spec.ctd_deadline_vt,
                }
            } else {
                ChisholmState::ViolatedCtdEscalated {
                    escalation_action: spec.escalation_action.clone(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn belnap_bilattice_laws_hold() {
        assert_eq!(
            BelnapValue::Unknown.k_join(BelnapValue::True),
            BelnapValue::True
        );
        assert_eq!(
            BelnapValue::True.k_join(BelnapValue::False),
            BelnapValue::Conflict
        );
        assert_eq!(
            BelnapValue::Unknown.t_and(BelnapValue::Conflict),
            BelnapValue::False
        );
        assert_eq!(
            BelnapValue::Unknown.t_or(BelnapValue::Conflict),
            BelnapValue::True
        );
        assert_eq!(BelnapValue::Conflict.t_not(), BelnapValue::Conflict);
    }

    #[test]
    fn bitemporal_time_travel_and_immutable_correction_chain() {
        let mut ledger = BitemporalLedger::new();

        // tt=100: record invoice amount 1000 with valid time [10, +inf).
        let r1 = ledger
            .assert_fact(FactAssertionInput {
                entity_id: "inv-001".to_string(),
                attribute: "amount".to_string(),
                payload: FactValue::Int(1000),
                assertion: true,
                valid_time: TimeInterval::from_open(10).unwrap(),
                tx_time: 100,
                reason: "initial booking".to_string(),
            })
            .unwrap();

        // tt=200: correct entry error to 1200 via tamper-evident append-only supersession.
        let r2 = ledger
            .correct_fact(FactCorrectionInput {
                target_id: r1,
                new_payload: FactValue::Int(1200),
                new_assertion: true,
                new_valid_time: TimeInterval::from_open(10).unwrap(),
                correction_tt: 200,
                reason: "audit adjustment".to_string(),
            })
            .unwrap();

        // Historical audit view (vt=50, tt=150) still observes 1000.
        let snap_past = ledger.query_snapshot("inv-001", 50, 150);
        assert_eq!(
            snap_past.attributes["amount"]
                .positive_payloads
                .iter()
                .next(),
            Some(&FactValue::Int(1000))
        );

        // Current view (vt=50, tt=250) observes the corrected 1200.
        let snap_now = ledger.query_snapshot("inv-001", 50, 250);
        assert_eq!(
            snap_now.attributes["amount"]
                .positive_payloads
                .iter()
                .next(),
            Some(&FactValue::Int(1200))
        );

        // Verify correction chain and hash chain integrity.
        let chain = ledger.correction_chain(r2).unwrap();
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].record_id, r2);
        assert_eq!(chain[1].record_id, r1);
        assert!(ledger.verify_chain_integrity().is_ok());
    }

    #[test]
    fn belnap_conflict_detection_for_contradictory_facts() {
        let mut ledger = BitemporalLedger::new();

        // Two upstream replicas write contradictory positive/negative assertions over overlapping (vt, tt).
        let _r1 = ledger
            .assert_fact(FactAssertionInput {
                entity_id: "acct-7".to_string(),
                attribute: "kyc_verified".to_string(),
                payload: FactValue::Bool(true),
                assertion: true,
                valid_time: TimeInterval::from_open(0).unwrap(),
                tx_time: 10,
                reason: "provider A approved".to_string(),
            })
            .unwrap();
        let _r2 = ledger
            .assert_fact(FactAssertionInput {
                entity_id: "acct-7".to_string(),
                attribute: "kyc_verified".to_string(),
                payload: FactValue::Bool(true),
                assertion: false,
                valid_time: TimeInterval::from_open(0).unwrap(),
                tx_time: 12,
                reason: "provider B rejected".to_string(),
            })
            .unwrap();

        let snap = ledger.query_snapshot("acct-7", 5, 20);
        assert_eq!(snap.attributes["kyc_verified"].value, BelnapValue::Conflict);
        assert_eq!(snap.conflicted_attributes(), vec!["kyc_verified"]);
    }

    #[test]
    fn chisholm_ctd_state_machine_and_retroactive_bitemporal_cure() {
        let mut ledger = BitemporalLedger::new();
        let spec = ChisholmObligationSpec::new(ChisholmObligationParams {
            obligation_id: "ob-inv-42".to_string(),
            entity_id: "inv-42".to_string(),
            primary_fact_attr: "invoice_paid".to_string(),
            primary_deadline_vt: 50, // Primary deadline vt=50
            ctd_fact_attr: "late_fee_paid".to_string(),
            ctd_deadline_vt: 80, // CTD grace deadline vt=80
            ctd_description: "Pay 5% late fee".to_string(),
            escalation_action: "Freeze account and escalate to arbitration".to_string(),
        })
        .unwrap();

        // vt=30, tt=30: not yet due -> Pending.
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 30, 30),
            ChisholmState::Pending {
                primary_deadline_vt: 50
            }
        );

        // vt=60, tt=60: past primary deadline with no payment -> triggers CTD.
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 60),
            ChisholmState::ViolatedPrimaryCtdActive {
                ctd_description: "Pay 5% late fee".to_string(),
                ctd_deadline_vt: 80,
            }
        );

        // vt=90, tt=90: past CTD deadline with no late fee -> escalates.
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 90, 90),
            ChisholmState::ViolatedCtdEscalated {
                escalation_action: "Freeze account and escalate to arbitration".to_string(),
            }
        );

        // tt=100: delayed bank reconciliation records that the user actually paid on time at vt=45.
        let r_pay = ledger
            .assert_fact(FactAssertionInput {
                entity_id: "inv-42".to_string(),
                attribute: "invoice_paid".to_string(),
                payload: FactValue::Bool(true),
                assertion: true,
                valid_time: TimeInterval::from_open(45).unwrap(),
                tx_time: 100,
                reason: "delayed bank settlement confirmation".to_string(),
            })
            .unwrap();

        // Re-evaluating vt=60 at latest transaction time tt=100: primary obligation fulfilled on time.
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 100),
            ChisholmState::FulfilledPrimary {
                evidence_records: vec![r_pay],
            }
        );

        // Historical audit view at tt=60 for vt=60 faithfully reproduces the CTD state observed at that time.
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 60),
            ChisholmState::ViolatedPrimaryCtdActive {
                ctd_description: "Pay 5% late fee".to_string(),
                ctd_deadline_vt: 80,
            }
        );
    }
}
