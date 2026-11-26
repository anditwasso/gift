// @spec(SPEC-M4)
#![forbid(unsafe_code)]


use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt;


/// 正无穷时间戳哨兵（表示当前仍有效 / 当前仍被系统确信）。
pub const TIME_INFINITY: i64 = i64::MAX;


/// 唯一记录编号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RecordId(pub u64);


/// 半开时间区间 `[start, end)`。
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


/// 账本支持的结构化事实载荷。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactValue {
    Bool(bool),
    Int(i64),
    DecimalScaled { mantissa: i128, scale: u8 },
    Text(String),
}


/// Belnap 四值逻辑（信息序 <=_k 与 真值序 <=_t 构成双格 FOUR）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BelnapValue {
    /// 既无肯定证据也无否定证据（⊥）
    Unknown,
    /// 仅有肯定证据（t）
    True,
    /// 仅有否定证据（f）
    False,
    /// 同时存在肯定与否定证据，或同一单值属性存在不兼容载荷（⊤）
    Conflict,
}


impl BelnapValue {
    /// 由正/反证据存在性构造四值结果。
    pub fn from_evidence(has_true: bool, has_false: bool) -> Self {
        match (has_true, has_false) {
            (false, false) => Self::Unknown,
            (true, false) => Self::True,
            (false, true) => Self::False,
            (true, true) => Self::Conflict,
        }
    }


    /// 信息序并运算（⊕_k）：合并来自多个来源的证据。
    pub fn k_join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Unknown, x) | (x, Self::Unknown) => x,
            (Self::True, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Conflict,
        }
    }


    /// 信息序交运算（⊗_k）：提取多来源的共识。
    pub fn k_meet(self, other: Self) -> Self {
        match (self, other) {
            (Self::Conflict, x) | (x, Self::Conflict) => x,
            (Self::True, Self::True) => Self::True,
            (Self::False, Self::False) => Self::False,
            _ => Self::Unknown,
        }
    }


    /// 真值否定（¬）。
    pub fn t_not(self) -> Self {
        match self {
            Self::True => Self::False,
            Self::False => Self::True,
            Self::Unknown => Self::Unknown,
            Self::Conflict => Self::Conflict,
        }
    }


    /// 真值合取（∧，在双格 FOUR 中 Unknown ∧ Conflict = False）。
    pub fn t_and(self, other: Self) -> Self {
        match (self, other) {
            (Self::False, _) | (_, Self::False) => Self::False,
            (Self::True, x) | (x, Self::True) => x,
            (Self::Unknown, Self::Unknown) => Self::Unknown,
            (Self::Conflict, Self::Conflict) => Self::Conflict,
            (Self::Unknown, Self::Conflict) | (Self::Conflict, Self::Unknown) => Self::False,
        }
    }


    /// 真值析取（∨，在双格 FOUR 中 Unknown ∨ Conflict = True）。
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


/// 不可变双时态事实记录。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitemporalFact {
    pub record_id: RecordId,
    pub entity_id: String,
    pub attribute: String,
    pub payload: FactValue,
    /// `true` 表示肯定断言，`false` 表示显式否定断言（用于 Belnap 逻辑）。
    pub assertion: bool,
    pub valid_time: TimeInterval,
    pub tx_start: i64,
    pub supersedes: Option<RecordId>,
    pub reason: String,
}


/// 不可篡改追加日志事件。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerPayload {
    Assert(BitemporalFact),
    /// 逻辑终结旧记录的事务时间（仅写入新事件，永不修改旧事件）。
    Supersede {
        target_id: RecordId,
        superseded_at_tt: i64,
        replaced_by: Option<RecordId>,
        reason: String,
    },
}


/// 带哈希链密封的账本事件封装。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedLedgerEvent {
    pub seq: u64,
    pub payload: LedgerPayload,
    pub prev_hash: u128,
    pub event_hash: u128,
}


/// 单个属性在指定 `(vt, tt)` 下的 Belnap 求值与冲突诊断结果。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributeEvaluation {
    pub value: BelnapValue,
    pub active_records: Vec<RecordId>,
    pub positive_payloads: BTreeSet<FactValue>,
    pub negative_payloads: BTreeSet<FactValue>,
}


/// 实体在 `(vt, tt)` 时刻的完整时间旅行快照。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitySnapshot {
    pub entity_id: String,
    pub vt: i64,
    pub tt: i64,
    pub attributes: BTreeMap<String, AttributeEvaluation>,
}


impl EntitySnapshot {
    /// 判断该实体快照中是否存在任何 Belnap 冲突属性。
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


/// 账本错误类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedgerError {
    InvalidInterval { start: i64, end: i64 },
    NonMonotonicTransactionTime { last_tt: i64, provided_tt: i64 },
    RecordNotFound(RecordId),
    AlreadySuperseded { record_id: RecordId, superseded_at_tt: i64 },
    ChainTampered { seq: u64, expected: u128, actual: u128 },
    InvalidObligationDeadlines { primary_deadline_vt: i64, ctd_deadline_vt: i64 },
}


impl fmt::Display for LedgerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidInterval { start, end } => {
                write!(f, "invalid time interval [{start}, {end}): start must be < end")
            }
            Self::NonMonotonicTransactionTime { last_tt, provided_tt } => {
                write!(
                    f,
                    "transaction time must be monotonic: last={last_tt}, provided={provided_tt}"
                )
            }
            Self::RecordNotFound(id) => write!(f, "record {:?} not found", id),
            Self::AlreadySuperseded { record_id, superseded_at_tt } => {
                write!(
                    f,
                    "record {:?} was already superseded at tt={superseded_at_tt}",
                    record_id
                )
            }
            Self::ChainTampered { seq, expected, actual } => {
                write!(
                    f,
                    "ledger hash chain tampered at seq={seq}: expected={expected:#034x}, actual={actual:#034x}"
                )
            }
            Self::InvalidObligationDeadlines { primary_deadline_vt, ctd_deadline_vt } => {
                write!(
                    f,
                    "CTD deadline ({ctd_deadline_vt}) must be strictly greater than primary deadline ({primary_deadline_vt})"
                )
            }
        }
    }
}


impl Error for LedgerError {}


/// 128-bit FNV-1a 确定性摘要（零依赖、跨平台一致；生产宿主可替换为 SHA-256/BLAKE3）。
const FNV_OFFSET_BASIS_128: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
const FNV_PRIME_128: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;


struct Hasher128(u128);


impl Hasher128 {
    fn new() -> Self {
        Self(FNV_OFFSET_BASIS_128)
    }


    fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.0 ^= u128::from(b);
            self.0 = self.0.wrapping_mul(FNV_PRIME_128);
        }
    }


    fn write_str(&mut self, s: &str) {
        self.write_bytes(&(s.len() as u64).to_le_bytes());
        self.write_bytes(s.as_bytes());
    }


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


/// 生产级双时态（Valid-Time × Transaction-Time）账本。
#[derive(Debug, Default)]
pub struct BitemporalLedger {
    events: Vec<SealedLedgerEvent>,
    facts: BTreeMap<RecordId, BitemporalFact>,
    /// 记录被逻辑终结的事务时间戳（不修改原始 BitemporalFact）。
    superseded_at: BTreeMap<RecordId, i64>,
    /// 实体索引：`entity_id -> record_ids`。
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


    /// 写入一条新的双时态事实断言。
    #[allow(clippy::too_many_arguments)]
    pub fn assert_fact(
        &mut self,
        entity_id: impl Into<String>,
        attribute: impl Into<String>,
        payload: FactValue,
        assertion: bool,
        valid_time: TimeInterval,
        tx_time: i64,
        reason: impl Into<String>,
    ) -> Result<RecordId, LedgerError> {
        self.ensure_monotonic_tt(tx_time)?;
        let record_id = RecordId(self.next_record_id);
        self.next_record_id = self.next_record_id.saturating_add(1);
        self.last_tx_time = Some(tx_time);


        let entity_id = entity_id.into();
        let fact = BitemporalFact {
            record_id,
            entity_id: entity_id.clone(),
            attribute: attribute.into(),
            payload,
            assertion,
            valid_time,
            tx_start: tx_time,
            supersedes: None,
            reason: reason.into(),
        };


        self.entity_index.entry(entity_id).or_default().push(record_id);
        self.facts.insert(record_id, fact.clone());
        self.append_event(LedgerPayload::Assert(fact));
        Ok(record_id)
    }


    /// 不可篡改更正：在 `correction_tt` 逻辑终结 `target_id` 并追加指向它的新更正记录。
    #[allow(clippy::too_many_arguments)]
    pub fn correct_fact(
        &mut self,
        target_id: RecordId,
        new_payload: FactValue,
        new_assertion: bool,
        new_valid_time: TimeInterval,
        correction_tt: i64,
        reason: impl Into<String>,
    ) -> Result<RecordId, LedgerError> {
        self.ensure_monotonic_tt(correction_tt)?;
        let old_fact = self
            .facts
            .get(&target_id)
            .cloned()
            .ok_or(LedgerError::RecordNotFound(target_id))?;


        if let Some(&already_tt) = self.superseded_at.get(&target_id) {
            return Err(LedgerError::AlreadySuperseded {
                record_id: target_id,
                superseded_at_tt: already_tt,
            });
        }


        let new_id = RecordId(self.next_record_id);
        self.next_record_id = self.next_record_id.saturating_add(1);
        self.last_tx_time = Some(correction_tt);


        let reason_str = reason.into();
        self.superseded_at.insert(target_id, correction_tt);
        self.append_event(LedgerPayload::Supersede {
            target_id,
            superseded_at_tt: correction_tt,
            replaced_by: Some(new_id),
            reason: reason_str.clone(),
        });


        let replacement = BitemporalFact {
            record_id: new_id,
            entity_id: old_fact.entity_id.clone(),
            attribute: old_fact.attribute,
            payload: new_payload,
            assertion: new_assertion,
            valid_time: new_valid_time,
            tx_start: correction_tt,
            supersedes: Some(target_id),
            reason: reason_str,
        };


        self.entity_index
            .entry(old_fact.entity_id)
            .or_default()
            .push(new_id);
        self.facts.insert(new_id, replacement.clone());
        self.append_event(LedgerPayload::Assert(replacement));
        Ok(new_id)
    }


    /// 沿 `supersedes` 指针追溯完整更正链（从当前记录回溯到最初断言）。
    pub fn correction_chain(&self, record_id: RecordId) -> Result<Vec<&BitemporalFact>, LedgerError> {
        let mut chain = Vec::new();
        let mut current = Some(record_id);
        while let Some(id) = current {
            let fact = self.facts.get(&id).ok_or(LedgerError::RecordNotFound(id))?;
            chain.push(fact);
            current = fact.supersedes;
        }
        Ok(chain)
    }


    /// 校验整条追加日志哈希链是否未被篡改。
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


    /// 任意 `(vt, tt)` 时间旅行查询：评估指定实体的单个属性（带 Belnap 四值冲突检测）。
    pub fn evaluate_attribute(&self, entity_id: &str, attribute: &str, vt: i64, tt: i64) -> AttributeEvaluation {
        let mut active_records = Vec::new();
        let mut positive_payloads = BTreeSet::new();
        let mut negative_payloads = BTreeSet::new();
        let mut has_true = false;
        let mut has_false = false;


        if let Some(ids) = self.entity_index.get(entity_id) {
            for &id in ids {
                if let Some(fact) = self.facts.get(&id) {
                    if fact.attribute != attribute {
                        continue;
                    }
                    let tx_end = self.superseded_at.get(&id).copied().unwrap_or(TIME_INFINITY);
                    let active_in_tt = tt >= fact.tx_start && tt < tx_end;
                    let active_in_vt = fact.valid_time.contains(vt);


                    if active_in_tt && active_in_vt {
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


        // 1) 正反断言同时存在 -> Belnap Conflict；
        // 2) 同一单值属性存在多个互不相等的肯定载荷 -> 同样视为 Belnap Conflict。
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


    /// 任意 `(vt, tt)` 时间旅行查询：返回实体在该双时态坐标下的完整快照。
    pub fn query_snapshot(&self, entity_id: &str, vt: i64, tt: i64) -> EntitySnapshot {
        let mut attr_names = BTreeSet::new();
        if let Some(ids) = self.entity_index.get(entity_id) {
            for &id in ids {
                if let Some(fact) = self.facts.get(&id) {
                    attr_names.insert(fact.attribute.clone());
                }
            }
        }


        let mut attributes = BTreeMap::new();
        for attr in attr_names {
            let eval = self.evaluate_attribute(entity_id, &attr, vt, tt);
            if !eval.active_records.is_empty() {
                attributes.insert(attr, eval);
            }
        }


        EntitySnapshot {
            entity_id: entity_id.to_string(),
            vt,
            tt,
            attributes,
        }
    }


    pub fn event_count(&self) -> usize {
        self.events.len()
    }
}


/// Chisholm 违约义务（Contrary-to-Duty Obligation, CTD）规约。
///
/// 经典道义逻辑结构：
/// - 主义务 `O(primary)`：需在 `primary_deadline_vt` 之前满足 `primary_fact_attr`
/// - 违约义务 `¬primary -> O(ctd)`：若主义务违约，则激活 `ctd_fact_attr`，需在 `ctd_deadline_vt` 前履约
/// - 二次升级 `¬ctd -> Escalate`：若 CTD 仍未履约，进入确定性升级动作（无道义逻辑爆炸）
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


impl ChisholmObligationSpec {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        obligation_id: impl Into<String>,
        entity_id: impl Into<String>,
        primary_fact_attr: impl Into<String>,
        primary_deadline_vt: i64,
        ctd_fact_attr: impl Into<String>,
        ctd_deadline_vt: i64,
        ctd_description: impl Into<String>,
        escalation_action: impl Into<String>,
    ) -> Result<Self, LedgerError> {
        if ctd_deadline_vt <= primary_deadline_vt {
            return Err(LedgerError::InvalidObligationDeadlines {
                primary_deadline_vt,
                ctd_deadline_vt,
            });
        }
        Ok(Self {
            obligation_id: obligation_id.into(),
            entity_id: entity_id.into(),
            primary_fact_attr: primary_fact_attr.into(),
            primary_deadline_vt,
            ctd_fact_attr: ctd_fact_attr.into(),
            ctd_deadline_vt,
            ctd_description: ctd_description.into(),
            escalation_action: escalation_action.into(),
        })
    }
}


/// Chisholm 违约义务状态机在 `(vt, tt)` 下的求值状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChisholmState {
    /// 主义务尚未到期且尚未履约。
    Pending { primary_deadline_vt: i64 },
    /// 主义务按期履约。
    FulfilledPrimary { evidence_records: Vec<RecordId> },
    /// 主义务已违约，违约义务（CTD）处于激活待履约窗口。
    ViolatedPrimaryCtdActive {
        ctd_description: String,
        ctd_deadline_vt: i64,
    },
    /// 主义务违约，但已在宽限期内完成 CTD 违约义务补救。
    FulfilledCtd { ctd_evidence_records: Vec<RecordId> },
    /// 主义务与 CTD 违约义务均未履约，触发升级处置。
    ViolatedCtdEscalated { escalation_action: String },
    /// 双时态账本中存在 Belnap 冲突证据，暂停自动裁决并上报人工/仲裁。
    Conflicted {
        attribute: String,
        conflicting_records: Vec<RecordId>,
    },
}


/// 在给定双时态坐标 `(vt, tt)` 上求值 Chisholm 违约义务状态机。
pub fn evaluate_chisholm_obligation(
    ledger: &BitemporalLedger,
    spec: &ChisholmObligationSpec,
    vt: i64,
    tt: i64,
) -> ChisholmState {
    // 主义务必须在 primary_deadline_vt 之前（含截止点前一瞬）生效；
    // 若当前 vt 早于截止点则检查 vt，否则检查 primary_deadline_vt - 1（半开区间边界）。
    let primary_probe_vt = if vt < spec.primary_deadline_vt {
        vt
    } else {
        spec.primary_deadline_vt.saturating_sub(1)
    };
    let primary_eval = ledger.evaluate_attribute(&spec.entity_id, &spec.primary_fact_attr, primary_probe_vt, tt);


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


    // 主义务已违约：进入 Contrary-to-Duty (CTD) 状态求值。
    let ctd_probe_vt = if vt < spec.ctd_deadline_vt {
        vt
    } else {
        spec.ctd_deadline_vt.saturating_sub(1)
    };
    let ctd_eval = ledger.evaluate_attribute(&spec.entity_id, &spec.ctd_fact_attr, ctd_probe_vt, tt);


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
        assert_eq!(BelnapValue::Unknown.k_join(BelnapValue::True), BelnapValue::True);
        assert_eq!(BelnapValue::True.k_join(BelnapValue::False), BelnapValue::Conflict);
        assert_eq!(BelnapValue::Unknown.t_and(BelnapValue::Conflict), BelnapValue::False);
        assert_eq!(BelnapValue::Unknown.t_or(BelnapValue::Conflict), BelnapValue::True);
        assert_eq!(BelnapValue::Conflict.t_not(), BelnapValue::Conflict);
    }


    #[test]
    fn bitemporal_time_travel_and_immutable_correction_chain() {
        let mut ledger = BitemporalLedger::new();


        // tt=100: 录入发票金额 1000，有效时间 [10, ∞)
        let r1 = ledger
            .assert_fact(
                "inv-001",
                "amount",
                FactValue::Int(1000),
                true,
                TimeInterval::from_open(10).unwrap(),
                100,
                "initial booking",
            )
            .unwrap();


        // tt=200: 发现录入错误，更正为 1200（不可篡改追加更正链）
        let r2 = ledger
            .correct_fact(
                r1,
                FactValue::Int(1200),
                true,
                TimeInterval::from_open(10).unwrap(),
                200,
                "audit adjustment",
            )
            .unwrap();


        // 历史审计视角 (vt=50, tt=150) 仍看到 1000
        let snap_past = ledger.query_snapshot("inv-001", 50, 150);
        assert_eq!(
            snap_past.attributes["amount"].positive_payloads.iter().next(),
            Some(&FactValue::Int(1000))
        );


        // 当前视角 (vt=50, tt=250) 看到更正后的 1200
        let snap_now = ledger.query_snapshot("inv-001", 50, 250);
        assert_eq!(
            snap_now.attributes["amount"].positive_payloads.iter().next(),
            Some(&FactValue::Int(1200))
        );


        // 校验更正链与哈希链完整性
        let chain = ledger.correction_chain(r2).unwrap();
        assert_eq!(chain.len(), 2);
        assert_eq!(chain[0].record_id, r2);
        assert_eq!(chain[1].record_id, r1);
        assert!(ledger.verify_chain_integrity().is_ok());
    }


    #[test]
    fn belnap_conflict_detection_for_contradictory_facts() {
        let mut ledger = BitemporalLedger::new();


        // 两个上游副本在重叠 (vt, tt) 写入互相矛盾的肯定/否定断言
        let _r1 = ledger
            .assert_fact(
                "acct-7",
                "kyc_verified",
                FactValue::Bool(true),
                true,
                TimeInterval::from_open(0).unwrap(),
                10,
                "provider A approved",
            )
            .unwrap();
        let _r2 = ledger
            .assert_fact(
                "acct-7",
                "kyc_verified",
                FactValue::Bool(true),
                false,
                TimeInterval::from_open(0).unwrap(),
                12,
                "provider B rejected",
            )
            .unwrap();


        let snap = ledger.query_snapshot("acct-7", 5, 20);
        assert_eq!(snap.attributes["kyc_verified"].value, BelnapValue::Conflict);
        assert_eq!(snap.conflicted_attributes(), vec!["kyc_verified"]);
    }


    #[test]
    fn chisholm_ctd_state_machine_and_retroactive_bitemporal_cure() {
        let mut ledger = BitemporalLedger::new();
        let spec = ChisholmObligationSpec::new(
            "ob-inv-42",
            "inv-42",
            "invoice_paid",
            50,  // 主义务截止 vt=50
            "late_fee_paid",
            80,  // CTD 宽限期截止 vt=80
            "Pay 5% late fee",
            "Freeze account and escalate to arbitration",
        )
        .unwrap();


        // vt=30, tt=30: 尚未到期 -> Pending
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 30, 30),
            ChisholmState::Pending { primary_deadline_vt: 50 }
        );


        // vt=60, tt=60: 超过主义务截止且无付款记录 -> 触发 CTD
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 60),
            ChisholmState::ViolatedPrimaryCtdActive {
                ctd_description: "Pay 5% late fee".to_string(),
                ctd_deadline_vt: 80,
            }
        );


        // vt=90, tt=90: 超过 CTD 截止仍未付滞纳金 -> 升级处置
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 90, 90),
            ChisholmState::ViolatedCtdEscalated {
                escalation_action: "Freeze account and escalate to arbitration".to_string(),
            }
        );


        // tt=100: 银行对账迟到，补录“用户实际在 vt=45 就已按期付款”
        let r_pay = ledger
            .assert_fact(
                "inv-42",
                "invoice_paid",
                FactValue::Bool(true),
                true,
                TimeInterval::from_open(45).unwrap(),
                100,
                "delayed bank settlement confirmation",
            )
            .unwrap();


        // 在最新事务视角 tt=100 重新评估 vt=60：主义务按期履约！
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 100),
            ChisholmState::FulfilledPrimary {
                evidence_records: vec![r_pay],
            }
        );


        // 但在历史审计视角 tt=60 回看 vt=60：依然忠实复现当时触发 CTD 的客观历史！
        assert_eq!(
            evaluate_chisholm_obligation(&ledger, &spec, 60, 60),
            ChisholmState::ViolatedPrimaryCtdActive {
                ctd_description: "Pay 5% late fee".to_string(),
                ctd_deadline_vt: 80,
            }
        );
    }
}