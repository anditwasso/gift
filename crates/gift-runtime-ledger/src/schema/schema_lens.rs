// @spec(SPEC-M4)
#![forbid(unsafe_code)]


use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::sync::Arc;


/// 线性递增 Schema 版本号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SchemaVersion(pub u32);


/// 通用序列化字段值。
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FieldValue {
    Null,
    Bool(bool),
    Int(i64),
    Text(String),
    Bytes(Vec<u8>),
}


/// 支持 N-1 / N+1 混合集群并存的记录信封。
///
/// `unknown_fields` 保留降级时当前节点不认识的新字段，
/// 防止 N-1 节点读改写（read-modify-write）时静默丢失 N+1 字段。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordEnvelope {
    pub row_id: u64,
    pub schema_version: SchemaVersion,
    pub fields: BTreeMap<String, FieldValue>,
    pub unknown_fields: BTreeMap<String, FieldValue>,
}


/// Lens 与 DDL 生成错误类型。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LensError {
    MissingLensStep { from: SchemaVersion, to: SchemaVersion },
    MissingField { field: String, version: SchemaVersion },
    TransformFailed { field: String, message: String },
    RoundtripViolation { expected: RecordEnvelope, actual: RecordEnvelope },
    CasRevisionConflict { row_id: u64, expected: u64, actual: u64 },
    RowNotFound(u64),
    InvalidPgIdentifier(String),
    UnsafeBlockingDdl { sql: String, reason: String },
}


impl fmt::Display for LensError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingLensStep { from, to } => {
                write!(f, "no schema_lens registered for transition v{} -> v{}", from.0, to.0)
            }
            Self::MissingField { field, version } => {
                write!(f, "required field '{field}' missing at schema v{}", version.0)
            }
            Self::TransformFailed { field, message } => {
                write!(f, "lens transform failed for field '{field}': {message}")
            }
            Self::RoundtripViolation { .. } => {
                write!(f, "schema_lens roundtrip compatibility check failed")
            }
            Self::CasRevisionConflict { row_id, expected, actual } => {
                write!(
                    f,
                    "CAS conflict on row {row_id}: expected rev={expected}, actual rev={actual}"
                )
            }
            Self::RowNotFound(id) => write!(f, "row {id} not found"),
            Self::InvalidPgIdentifier(ident) => {
                write!(f, "invalid PostgreSQL identifier: '{ident}'")
            }
            Self::UnsafeBlockingDdl { sql, reason } => {
                write!(f, "unsafe blocking DDL detected ({reason}): {sql}")
            }
        }
    }
}


impl Error for LensError {}


pub type FieldTransformFn = Arc<dyn Fn(&FieldValue) -> Result<FieldValue, LensError> + Send + Sync>;


/// 声明式双向 `@schema_lens` 原子变换原语。
#[derive(Clone)]
pub enum LensOp {
    /// 新增字段（升级时补默认值或恢复侧车值；降级时移入 `unknown_fields`）。
    AddColumn {
        name: String,
        default_value: FieldValue,
    },
    /// 无损重命名字段。
    RenameColumn {
        old_name: String,
        new_name: String,
    },
    /// 可逆值变换（如单位换算、格式归一化）。
    TransformColumn {
        name: String,
        forward: FieldTransformFn,
        backward: FieldTransformFn,
    },
    /// 软废弃字段（Contract 阶段前保持 N-1 可读）。
    DeprecateColumn {
        name: String,
        fallback_default: FieldValue,
    },
}


impl fmt::Debug for LensOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AddColumn { name, default_value } => f
                .debug_struct("AddColumn")
                .field("name", name)
                .field("default_value", default_value)
                .finish(),
            Self::RenameColumn { old_name, new_name } => f
                .debug_struct("RenameColumn")
                .field("old_name", old_name)
                .field("new_name", new_name)
                .finish(),
            Self::TransformColumn { name, .. } => f
                .debug_struct("TransformColumn")
                .field("name", name)
                .field("forward", &"<fn>")
                .field("backward", &"<fn>")
                .finish(),
            Self::DeprecateColumn { name, fallback_default } => f
                .debug_struct("DeprecateColumn")
                .field("name", name)
                .field("fallback_default", fallback_default)
                .finish(),
        }
    }
}


/// 单个相邻版本步进（`v -> v+1`）的双向 `@schema_lens`。
#[derive(Debug, Clone)]
pub struct VersionLens {
    pub from: SchemaVersion,
    pub to: SchemaVersion,
    pub ops: Vec<LensOp>,
}


impl VersionLens {
    pub fn new(from: u32, to: u32, ops: Vec<LensOp>) -> Self {
        Self {
            from: SchemaVersion(from),
            to: SchemaVersion(to),
            ops,
        }
    }


    /// 正向升级：`from -> to`（供 N+1 节点读取 N-1 数据）。
    pub fn upgrade(&self, input: &RecordEnvelope) -> Result<RecordEnvelope, LensError> {
        let mut out = input.clone();
        for op in &self.ops {
            match op {
                LensOp::AddColumn { name, default_value } => {
                    if let Some(preserved) = out.unknown_fields.remove(name) {
                        out.fields.insert(name.clone(), preserved);
                    } else {
                        out.fields
                            .entry(name.clone())
                            .or_insert_with(|| default_value.clone());
                    }
                }
                LensOp::RenameColumn { old_name, new_name } => {
                    let val = out.fields.remove(old_name).ok_or_else(|| {
                        LensError::MissingField {
                            field: old_name.clone(),
                            version: self.from,
                        }
                    })?;
                    out.fields.insert(new_name.clone(), val);
                }
                LensOp::TransformColumn { name, forward, .. } => {
                    let val = out.fields.get(name).ok_or_else(|| LensError::MissingField {
                        field: name.clone(),
                        version: self.from,
                    })?;
                    let next = forward(val)?;
                    out.fields.insert(name.clone(), next);
                }
                LensOp::DeprecateColumn { name, .. } => {
                    if let Some(old_val) = out.fields.remove(name) {
                        out.unknown_fields.insert(name.clone(), old_val);
                    }
                }
            }
        }
        out.schema_version = self.to;
        Ok(out)
    }


    /// 反向降级：`to -> from`（供 N-1 节点读取 N+1 数据，保留未知字段防丢失）。
    pub fn downgrade(&self, input: &RecordEnvelope) -> Result<RecordEnvelope, LensError> {
        let mut out = input.clone();
        for op in self.ops.iter().rev() {
            match op {
                LensOp::AddColumn { name, .. } => {
                    if let Some(val) = out.fields.remove(name) {
                        out.unknown_fields.insert(name.clone(), val);
                    }
                }
                LensOp::RenameColumn { old_name, new_name } => {
                    let val = out.fields.remove(new_name).ok_or_else(|| {
                        LensError::MissingField {
                            field: new_name.clone(),
                            version: self.to,
                        }
                    })?;
                    out.fields.insert(old_name.clone(), val);
                }
                LensOp::TransformColumn { name, backward, .. } => {
                    let val = out.fields.get(name).ok_or_else(|| LensError::MissingField {
                        field: name.clone(),
                        version: self.to,
                    })?;
                    let prev = backward(val)?;
                    out.fields.insert(name.clone(), prev);
                }
                LensOp::DeprecateColumn {
                    name,
                    fallback_default,
                } => {
                    let restored = out
                        .unknown_fields
                        .remove(name)
                        .unwrap_or_else(|| fallback_default.clone());
                    out.fields.insert(name.clone(), restored);
                }
            }
        }
        out.schema_version = self.from;
        Ok(out)
    }
}


/// 多版本 `@schema_lens` 注册表：支持多跳升降级与双向兼容性验证。
#[derive(Debug, Default)]
pub struct LensRegistry {
    /// 以 `from` 版本为键索引到 `v -> v+1` 的 Lens。
    steps: BTreeMap<SchemaVersion, VersionLens>,
}


impl LensRegistry {
    pub fn new() -> Self {
        Self {
            steps: BTreeMap::new(),
        }
    }


    pub fn register(&mut self, lens: VersionLens) {
        self.steps.insert(lens.from, lens);
    }


    /// 在任意两个版本之间双向翻译记录（支持 `N-1 <-> N <-> N+1` 集群并存）。
    pub fn translate(
        &self,
        record: &RecordEnvelope,
        target: SchemaVersion,
    ) -> Result<RecordEnvelope, LensError> {
        let mut current = record.clone();
        while current.schema_version < target {
            let next_v = SchemaVersion(current.schema_version.0 + 1);
            let lens = self
                .steps
                .get(&current.schema_version)
                .filter(|l| l.to == next_v)
                .ok_or(LensError::MissingLensStep {
                    from: current.schema_version,
                    to: next_v,
                })?;
            current = lens.upgrade(&current)?;
        }
        while current.schema_version > target {
            let prev_v = SchemaVersion(current.schema_version.0 - 1);
            let lens = self
                .steps
                .get(&prev_v)
                .filter(|l| l.to == current.schema_version)
                .ok_or(LensError::MissingLensStep {
                    from: current.schema_version,
                    to: prev_v,
                })?;
            current = lens.downgrade(&current)?;
        }
        Ok(current)
    }


    /// 校验双向 Lens 往返无损性：`translate(translate(r, target), r.schema_version) == r`。
    pub fn verify_roundtrip(
        &self,
        sample: &RecordEnvelope,
        target: SchemaVersion,
    ) -> Result<(), LensError> {
        let migrated = self.translate(sample, target)?;
        let restored = self.translate(&migrated, sample.schema_version)?;
        if restored != *sample {
            return Err(LensError::RoundtripViolation {
                expected: sample.clone(),
                actual: restored,
            });
        }
        Ok(())
    }
}


/// 带乐观并发版本号的存储行。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredRow {
    pub envelope: RecordEnvelope,
    pub revision: u64,
}


/// 支持惰性读取迁移与 CAS 写回的版本化存储。
#[derive(Debug, Default)]
pub struct VersionedStore {
    rows: BTreeMap<u64, StoredRow>,
}


impl VersionedStore {
    pub fn new() -> Self {
        Self {
            rows: BTreeMap::new(),
        }
    }


    pub fn insert(&mut self, envelope: RecordEnvelope) {
        self.rows.insert(
            envelope.row_id,
            StoredRow {
                envelope,
                revision: 1,
            },
        );
    }


    pub fn get_raw(&self, row_id: u64) -> Option<&StoredRow> {
        self.rows.get(&row_id)
    }


    /// 乐观 CAS 更新：防止后台回填或惰性写回覆盖并发业务写入。
    pub fn compare_and_swap(
        &mut self,
        row_id: u64,
        expected_revision: u64,
        new_envelope: RecordEnvelope,
    ) -> Result<u64, LensError> {
        let entry = self
            .rows
            .get_mut(&row_id)
            .ok_or(LensError::RowNotFound(row_id))?;
        if entry.revision != expected_revision {
            return Err(LensError::CasRevisionConflict {
                row_id,
                expected: expected_revision,
                actual: entry.revision,
            });
        }
        entry.envelope = new_envelope;
        entry.revision = entry.revision.saturating_add(1);
        Ok(entry.revision)
    }


    /// 惰性读取迁移：读取目标版本视图；若 `write_back` 为 true 且底层为旧版本，则以 CAS 写回升级结果。
    pub fn read_lazy(
        &mut self,
        row_id: u64,
        local_node_version: SchemaVersion,
        registry: &LensRegistry,
        write_back: bool,
    ) -> Result<RecordEnvelope, LensError> {
        let raw = self
            .rows
            .get(&row_id)
            .cloned()
            .ok_or(LensError::RowNotFound(row_id))?;


        let translated = registry.translate(&raw.envelope, local_node_version)?;
        if write_back && raw.envelope.schema_version < local_node_version {
            // 若发生 CAS 冲突，说明并发写入已更新该行，仍安全返回当前视图。
            let _ = self.compare_and_swap(row_id, raw.revision, translated.clone());
        }
        Ok(translated)
    }


    /// 按主键游标顺序扫描大于 `after_row_id` 的至多 `limit` 行。
    pub fn scan_after(&self, after_row_id: u64, limit: usize) -> Vec<StoredRow> {
        self.rows
            .range((std::ops::Bound::Excluded(after_row_id), std::ops::Bound::Unbounded))
            .take(limit)
            .map(|(_, row)| row.clone())
            .collect()
    }
}


/// 确定性令牌桶限流器（基于外部逻辑时钟 `now_ms`，免除真实 sleep，便于确定性单测）。
#[derive(Debug, Clone)]
pub struct TokenBucketLimiter {
    rate_per_sec: u64,
    capacity: u64,
    available_millitokens: u64,
    last_refill_ms: u64,
}


impl TokenBucketLimiter {
    pub fn new(rate_per_sec: u64, burst_capacity: u64, start_ms: u64) -> Self {
        Self {
            rate_per_sec,
            capacity: burst_capacity,
            available_millitokens: burst_capacity.saturating_mul(1000),
            last_refill_ms: start_ms,
        }
    }


    fn refill(&mut self, now_ms: u64) {
        if now_ms > self.last_refill_ms {
            let elapsed_ms = now_ms - self.last_refill_ms;
            let added = elapsed_ms.saturating_mul(self.rate_per_sec);
            let max_mt = self.capacity.saturating_mul(1000);
            self.available_millitokens = self.available_millitokens.saturating_add(added).min(max_mt);
            self.last_refill_ms = now_ms;
        }
    }


    pub fn try_acquire(&mut self, now_ms: u64, permits: u64) -> bool {
        self.refill(now_ms);
        let needed = permits.saturating_mul(1000);
        if self.available_millitokens >= needed {
            self.available_millitokens -= needed;
            true
        } else {
            false
        }
    }
}


/// 后台冷行回填的幂等检查点（可持久化，重启后安全续传）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillCheckpoint {
    pub cursor_row_id: u64,
    pub target_version: SchemaVersion,
    pub migrated_rows: u64,
    pub skipped_rows: u64,
    pub cas_retries: u64,
    pub completed: bool,
}


impl BackfillCheckpoint {
    pub fn new(target_version: SchemaVersion) -> Self {
        Self {
            cursor_row_id: 0,
            target_version,
            migrated_rows: 0,
            skipped_rows: 0,
            cas_retries: 0,
            completed: false,
        }
    }
}


/// 单批次冷行回填执行报告。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackfillBatchReport {
    pub batch_migrated: u64,
    pub batch_skipped: u64,
    pub rate_limited: bool,
    pub completed: bool,
    pub checkpoint: BackfillCheckpoint,
}


/// 带限流与幂等检查点的后台冷行回填调度器。
#[derive(Debug)]
pub struct BackfillScheduler {
    batch_size: usize,
    limiter: TokenBucketLimiter,
    checkpoint: BackfillCheckpoint,
}


impl BackfillScheduler {
    pub fn new(
        target_version: SchemaVersion,
        batch_size: usize,
        rate_rows_per_sec: u64,
        burst_capacity: u64,
        start_ms: u64,
    ) -> Self {
        Self {
            batch_size: batch_size.max(1),
            limiter: TokenBucketLimiter::new(rate_rows_per_sec, burst_capacity, start_ms),
            checkpoint: BackfillCheckpoint::new(target_version),
        }
    }


    /// 从持久化检查点恢复调度器（严格幂等）。
    pub fn from_checkpoint(
        checkpoint: BackfillCheckpoint,
        batch_size: usize,
        rate_rows_per_sec: u64,
        burst_capacity: u64,
        now_ms: u64,
    ) -> Self {
        Self {
            batch_size: batch_size.max(1),
            limiter: TokenBucketLimiter::new(rate_rows_per_sec, burst_capacity, now_ms),
            checkpoint,
        }
    }


    pub fn checkpoint(&self) -> &BackfillCheckpoint {
        &self.checkpoint
    }


    /// 推进一个限流受控的回填批次。
    pub fn step_batch(
        &mut self,
        now_ms: u64,
        store: &mut VersionedStore,
        registry: &LensRegistry,
    ) -> Result<BackfillBatchReport, LensError> {
        if self.checkpoint.completed {
            return Ok(BackfillBatchReport {
                batch_migrated: 0,
                batch_skipped: 0,
                rate_limited: false,
                completed: true,
                checkpoint: self.checkpoint.clone(),
            });
        }


        let candidates = store.scan_after(self.checkpoint.cursor_row_id, self.batch_size);
        if candidates.is_empty() {
            self.checkpoint.completed = true;
            return Ok(BackfillBatchReport {
                batch_migrated: 0,
                batch_skipped: 0,
                rate_limited: false,
                completed: true,
                checkpoint: self.checkpoint.clone(),
            });
        }


        let mut batch_migrated = 0u64;
        let mut batch_skipped = 0u64;
        let mut rate_limited = false;


        for row in candidates {
            let row_id = row.envelope.row_id;
            // 已升级至目标版本或更高版本（例如已被热读惰性迁移）：幂等跳过，不消耗写配额。
            if row.envelope.schema_version >= self.checkpoint.target_version {
                batch_skipped += 1;
                self.checkpoint.skipped_rows += 1;
                self.checkpoint.cursor_row_id = row_id;
                continue;
            }


            if !self.limiter.try_acquire(now_ms, 1) {
                rate_limited = true;
                break;
            }


            let upgraded = registry.translate(&row.envelope, self.checkpoint.target_version)?;
            match store.compare_and_swap(row_id, row.revision, upgraded) {
                Ok(_) => {
                    batch_migrated += 1;
                    self.checkpoint.migrated_rows += 1;
                    self.checkpoint.cursor_row_id = row_id;
                }
                Err(LensError::CasRevisionConflict { .. }) => {
                    // 并发写入修改了该行：不推进游标，下一轮重新读取并安全重试。
                    self.checkpoint.cas_retries += 1;
                    break;
                }
                Err(other) => return Err(other),
            }
        }


        Ok(BackfillBatchReport {
            batch_migrated,
            batch_skipped,
            rate_limited,
            completed: self.checkpoint.completed,
            checkpoint: self.checkpoint.clone(),
        })
    }
}


/// Expand -> Backfill -> Contract 三阶段演进阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MigrationPhase {
    Expand,
    Backfill,
    Contract,
}


/// PostgreSQL 预期锁级别。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PgLockMode {
    ShareUpdateExclusive,
    RowExclusive,
    BriefAccessExclusiveMetadataOnly,
}


/// 单条零锁 DDL / 回填 SQL 语句。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DdlStep {
    pub phase: MigrationPhase,
    pub sql: String,
    pub lock_mode: PgLockMode,
    /// `CREATE INDEX CONCURRENTLY` 等语句禁止在显式事务块内执行。
    pub requires_outside_tx: bool,
    pub rationale: String,
}


/// 自动拆解的三阶段在线迁移计划。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZeroLockMigrationPlan {
    pub expand: Vec<DdlStep>,
    pub backfill: Vec<DdlStep>,
    pub contract: Vec<DdlStep>,
}


/// 支持自动安全拆分的 PostgreSQL Schema 变更描述。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PgSchemaChange {
    AddNotNullColumn {
        table: String,
        column: String,
        pg_type: String,
        backfill_expr_sql: String,
        batch_size: u64,
    },
    RenameColumnSafe {
        table: String,
        old_column: String,
        new_column: String,
        pg_type: String,
        batch_size: u64,
    },
    AddIndexConcurrently {
        table: String,
        index_name: String,
        columns: Vec<String>,
        unique: bool,
    },
    DropColumnSafe {
        table: String,
        column: String,
    },
}


fn validate_pg_ident(ident: &str) -> Result<(), LensError> {
    let valid = !ident.is_empty()
        && ident.len() <= 63
        && ident
            .bytes()
            .enumerate()
            .all(|(idx, b)| {
                let is_alpha = b.is_ascii_alphabetic() || b == b'_';
                let is_digit = b.is_ascii_digit();
                if idx == 0 { is_alpha } else { is_alpha || is_digit }
            });
    if !valid {
        return Err(LensError::InvalidPgIdentifier(ident.to_string()));
    }
    Ok(())
}


/// 零锁在线 PostgreSQL DDL 生成器（自动拆分为 Expand -> Backfill -> Contract）。
#[derive(Debug, Clone)]
pub struct ZeroLockPgDdlGenerator {
    pub lock_timeout_ms: u64,
    pub statement_timeout_ms: u64,
}


impl ZeroLockPgDdlGenerator {
    pub fn new(lock_timeout_ms: u64, statement_timeout_ms: u64) -> Self {
        Self {
            lock_timeout_ms,
            statement_timeout_ms,
        }
    }


    fn with_timeouts(&self, body: &str) -> String {
        format!(
            "SET LOCAL lock_timeout = '{}ms'; SET LOCAL statement_timeout = '{}ms'; {}",
            self.lock_timeout_ms, self.statement_timeout_ms, body
        )
    }


    pub fn generate_plan(
        &self,
        changes: &[PgSchemaChange],
    ) -> Result<ZeroLockMigrationPlan, LensError> {
        let mut expand = Vec::new();
        let mut backfill = Vec::new();
        let mut contract = Vec::new();


        for change in changes {
            match change {
                PgSchemaChange::AddNotNullColumn {
                    table,
                    column,
                    pg_type,
                    backfill_expr_sql,
                    batch_size,
                } => {
                    validate_pg_ident(table)?;
                    validate_pg_ident(column)?;
                    let check_name = format!("chk_{table}_{column}_not_null");
                    validate_pg_ident(&check_name)?;


                    // Expand: 仅元数据加可空列 + NOT VALID CHECK（不扫描全表，不阻塞读写）
                    expand.push(DdlStep {
                        phase: MigrationPhase::Expand,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" ADD COLUMN IF NOT EXISTS \"{column}\" {pg_type} NULL;"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Add nullable column (metadata-only, zero table rewrite)".into(),
                    });
                    expand.push(DdlStep {
                        phase: MigrationPhase::Expand,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" ADD CONSTRAINT \"{check_name}\" CHECK (\"{column}\" IS NOT NULL) NOT VALID;"
                        )),
                        lock_mode: PgLockMode::ShareUpdateExclusive,
                        requires_outside_tx: false,
                        rationale: "Enforce NOT NULL for new writes without scanning existing rows".into(),
                    });


                    // Backfill: 按主键游标分批回填冷行
                    backfill.push(DdlStep {
                        phase: MigrationPhase::Backfill,
                        sql: format!(
                            "UPDATE \"{table}\" SET \"{column}\" = ({backfill_expr_sql}) \
                             WHERE id > $1 AND id <= $1 + {batch_size} AND \"{column}\" IS NULL;"
                        ),
                        lock_mode: PgLockMode::RowExclusive,
                        requires_outside_tx: false,
                        rationale: "Batched idempotent cold-row backfill with cursor pagination".into(),
                    });


                    // Contract: 无阻塞 VALIDATE CONSTRAINT -> PG12+ 秒级 SET NOT NULL -> 清理临时 CHECK
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: format!(
                            "ALTER TABLE \"{table}\" VALIDATE CONSTRAINT \"{check_name}\";"
                        ),
                        lock_mode: PgLockMode::ShareUpdateExclusive,
                        requires_outside_tx: true,
                        rationale: "Validate CHECK concurrently without blocking reads/writes".into(),
                    });
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" ALTER COLUMN \"{column}\" SET NOT NULL;"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "PG12+ reuses validated CHECK constraint without full-table scan".into(),
                    });
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" DROP CONSTRAINT IF EXISTS \"{check_name}\";"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Drop redundant temporary CHECK constraint".into(),
                    });
                }
                PgSchemaChange::RenameColumnSafe {
                    table,
                    old_column,
                    new_column,
                    pg_type,
                    batch_size,
                } => {
                    validate_pg_ident(table)?;
                    validate_pg_ident(old_column)?;
                    validate_pg_ident(new_column)?;
                    let fn_name = format!("fn_sync_{table}_{old_column}_{new_column}");
                    let trg_name = format!("trg_sync_{table}_{old_column}_{new_column}");
                    validate_pg_ident(&fn_name)?;
                    validate_pg_ident(&trg_name)?;


                    // Expand: 新增目标列 + 双写同步触发器（保障 N-1 与 N+1 节点并存）
                    expand.push(DdlStep {
                        phase: MigrationPhase::Expand,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" ADD COLUMN IF NOT EXISTS \"{new_column}\" {pg_type} NULL;"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Expand target column while preserving old column for N-1 nodes".into(),
                    });
                    expand.push(DdlStep {
                        phase: MigrationPhase::Expand,
                        sql: self.with_timeouts(&format!(
                            "CREATE OR REPLACE FUNCTION \"{fn_name}\"() RETURNS trigger AS $$ \
                             BEGIN \
                               IF NEW.\"{new_column}\" IS NULL AND NEW.\"{old_column}\" IS NOT NULL THEN NEW.\"{new_column}\" := NEW.\"{old_column}\"; END IF; \
                               IF NEW.\"{old_column}\" IS NULL AND NEW.\"{new_column}\" IS NOT NULL THEN NEW.\"{old_column}\" := NEW.\"{new_column}\"; END IF; \
                               RETURN NEW; \
                             END; $$ LANGUAGE plpgsql; \
                             CREATE TRIGGER \"{trg_name}\" BEFORE INSERT OR UPDATE ON \"{table}\" \
                             FOR EACH ROW EXECUTE FUNCTION \"{fn_name}\"();"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Dual-write trigger keeps old and new columns synchronized across N-1/N+1".into(),
                    });


                    // Backfill: 分批拷贝历史数据
                    backfill.push(DdlStep {
                        phase: MigrationPhase::Backfill,
                        sql: format!(
                            "UPDATE \"{table}\" SET \"{new_column}\" = \"{old_column}\" \
                             WHERE id > $1 AND id <= $1 + {batch_size} AND \"{new_column}\" IS NULL;"
                        ),
                        lock_mode: PgLockMode::RowExclusive,
                        requires_outside_tx: false,
                        rationale: "Batched copy from old column to new column".into(),
                    });


                    // Contract: 全部节点升级到 N+1 后清理触发器与旧列
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: self.with_timeouts(&format!(
                            "DROP TRIGGER IF EXISTS \"{trg_name}\" ON \"{table}\"; \
                             DROP FUNCTION IF EXISTS \"{fn_name}\"();"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Remove dual-write trigger after N-1 nodes are drained".into(),
                    });
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" DROP COLUMN IF EXISTS \"{old_column}\";"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Drop retired column in Contract phase".into(),
                    });
                }
                PgSchemaChange::AddIndexConcurrently {
                    table,
                    index_name,
                    columns,
                    unique,
                } => {
                    validate_pg_ident(table)?;
                    validate_pg_ident(index_name)?;
                    for c in columns {
                        validate_pg_ident(c)?;
                    }
                    let unique_kw = if *unique { "UNIQUE " } else { "" };
                    let cols = columns
                        .iter()
                        .map(|c| format!("\"{c}\""))
                        .collect::<Vec<_>>()
                        .join(", ");
                    expand.push(DdlStep {
                        phase: MigrationPhase::Expand,
                        sql: format!(
                            "CREATE {unique_kw}INDEX CONCURRENTLY IF NOT EXISTS \"{index_name}\" ON \"{table}\" ({cols});"
                        ),
                        lock_mode: PgLockMode::ShareUpdateExclusive,
                        requires_outside_tx: true,
                        rationale: "Concurrent index build avoids blocking concurrent DML".into(),
                    });
                }
                PgSchemaChange::DropColumnSafe { table, column } => {
                    validate_pg_ident(table)?;
                    validate_pg_ident(column)?;
                    contract.push(DdlStep {
                        phase: MigrationPhase::Contract,
                        sql: self.with_timeouts(&format!(
                            "ALTER TABLE \"{table}\" DROP COLUMN IF EXISTS \"{column}\";"
                        )),
                        lock_mode: PgLockMode::BriefAccessExclusiveMetadataOnly,
                        requires_outside_tx: false,
                        rationale: "Deferred column drop only in Contract phase".into(),
                    });
                }
            }
        }


        let plan = ZeroLockMigrationPlan {
            expand,
            backfill,
            contract,
        };
        Self::validate_zero_lock_safety(&plan)?;
        Ok(plan)
    }


    /// 静态零锁安全门禁：阻断任何会导致全表阻塞锁的危险 SQL。
    pub fn validate_zero_lock_safety(plan: &ZeroLockMigrationPlan) -> Result<(), LensError> {
        let all_steps = plan
            .expand
            .iter()
            .chain(plan.backfill.iter())
            .chain(plan.contract.iter());


        for step in all_steps {
            let upper = step.sql.to_ascii_uppercase();
            if upper.contains("CREATE INDEX ") && !upper.contains("CONCURRENTLY") {
                return Err(LensError::UnsafeBlockingDdl {
                    sql: step.sql.clone(),
                    reason: "CREATE INDEX without CONCURRENTLY blocks writes".into(),
                });
            }
            if upper.contains("ADD COLUMN") && upper.contains("NOT NULL") && !upper.contains("NOT VALID") {
                return Err(LensError::UnsafeBlockingDdl {
                    sql: step.sql.clone(),
                    reason: "ADD COLUMN ... NOT NULL without NOT VALID CHECK may block table".into(),
                });
            }
            if upper.contains("CONCURRENTLY") && !step.requires_outside_tx {
                return Err(LensError::UnsafeBlockingDdl {
                    sql: step.sql.clone(),
                    reason: "CONCURRENTLY DDL must run outside a transaction block".into(),
                });
            }
        }
        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;


    fn sample_registry() -> LensRegistry {
        let mut reg = LensRegistry::new();
        // v1 -> v2: rename `amt` -> `amount_cents` 并乘以 100（元 -> 分），新增 `currency = "USD"`
        let forward: FieldTransformFn = Arc::new(|v| match v {
            FieldValue::Int(dollars) => Ok(FieldValue::Int(dollars * 100)),
            _ => Err(LensError::TransformFailed {
                field: "amount_cents".into(),
                message: "expected Int".into(),
            }),
        });
        let backward: FieldTransformFn = Arc::new(|v| match v {
            FieldValue::Int(cents) => Ok(FieldValue::Int(cents / 100)),
            _ => Err(LensError::TransformFailed {
                field: "amount_cents".into(),
                message: "expected Int".into(),
            }),
        });
        reg.register(VersionLens::new(
            1,
            2,
            vec![
                LensOp::RenameColumn {
                    old_name: "amt".into(),
                    new_name: "amount_cents".into(),
                },
                LensOp::TransformColumn {
                    name: "amount_cents".into(),
                    forward,
                    backward,
                },
                LensOp::AddColumn {
                    name: "currency".into(),
                    default_value: FieldValue::Text("USD".into()),
                },
            ],
        ));
        reg
    }


    #[test]
    fn bidirectional_lens_preserves_n_minus_1_and_n_plus_1_coexistence() {
        let reg = sample_registry();
        let mut v2_fields = BTreeMap::new();
        v2_fields.insert("amount_cents".into(), FieldValue::Int(2500));
        v2_fields.insert("currency".into(), FieldValue::Text("SGD".into()));


        let v2_rec = RecordEnvelope {
            row_id: 1,
            schema_version: SchemaVersion(2),
            fields: v2_fields,
            unknown_fields: BTreeMap::new(),
        };


        // N-1 节点读取 v2 记录：得到 amt=25，且 SGD 被侧车保留在 unknown_fields
        let v1_view = reg.translate(&v2_rec, SchemaVersion(1)).unwrap();
        assert_eq!(v1_view.fields.get("amt"), Some(&FieldValue::Int(25)));
        assert_eq!(
            v1_view.unknown_fields.get("currency"),
            Some(&FieldValue::Text("SGD".into()))
        );


        // N+1 节点再读回该记录时，货币 "SGD" 无损还原，不被默认值 "USD" 覆盖
        reg.verify_roundtrip(&v2_rec, SchemaVersion(1)).unwrap();
    }


    #[test]
    fn lazy_read_and_rate_limited_idempotent_backfill() {
        let reg = sample_registry();
        let mut store = VersionedStore::new();


        for id in 1..=5u64 {
            let mut fields = BTreeMap::new();
            fields.insert("amt".into(), FieldValue::Int((id as i64) * 10));
            store.insert(RecordEnvelope {
                row_id: id,
                schema_version: SchemaVersion(1),
                fields,
                unknown_fields: BTreeMap::new(),
            });
        }


        // 热行 row_id=2 先被 N+1 节点惰性读取并 CAS 写回至 v2
        let hot = store
            .read_lazy(2, SchemaVersion(2), &reg, true)
            .unwrap();
        assert_eq!(hot.schema_version, SchemaVersion(2));
        assert_eq!(hot.fields.get("amount_cents"), Some(&FieldValue::Int(2000)));


        // 后台冷行回填：限流 2 rows/sec，突发容量 2
        let mut sched = BackfillScheduler::new(SchemaVersion(2), 5, 2, 2, 0);


        // t=0ms: 消耗 2 个令牌迁移 row 1 & row 3，同时幂等跳过已升级的 row 2，在 row 4 触发限流
        let r1 = sched.step_batch(0, &mut store, &reg).unwrap();
        assert_eq!(r1.batch_migrated, 2);
        assert_eq!(r1.batch_skipped, 1);
        assert!(r1.rate_limited);
        assert_eq!(r1.checkpoint.cursor_row_id, 3);


        // 模拟进程重启：从 checkpoint 恢复并在 t=1000ms 补充 2 个令牌，完成 row 4 & row 5
        let mut resumed =
            BackfillScheduler::from_checkpoint(r1.checkpoint, 5, 2, 2, 1000);
        let r2 = resumed.step_batch(1000, &mut store, &reg).unwrap();
        assert_eq!(r2.batch_migrated, 2);
        assert!(!r2.rate_limited);


        // 下一轮确认扫描完毕
        let r3 = resumed.step_batch(2000, &mut store, &reg).unwrap();
        assert!(r3.completed);
        for id in 1..=5u64 {
            assert_eq!(store.get_raw(id).unwrap().envelope.schema_version, SchemaVersion(2));
        }
    }


    #[test]
    fn zero_lock_pg_ddl_generates_expand_backfill_contract_plan() {
        let ddl_generator = ZeroLockPgDdlGenerator::new(2000, 15000);
        let plan = ddl_generator
            .generate_plan(&[
                PgSchemaChange::AddNotNullColumn {
                    table: "ledger_entries".into(),
                    column: "tenant_id".into(),
                    pg_type: "TEXT".into(),
                    backfill_expr_sql: "'default_tenant'".into(),
                    batch_size: 5000,
                },
                PgSchemaChange::AddIndexConcurrently {
                    table: "ledger_entries".into(),
                    index_name: "idx_ledger_tenant_id".into(),
                    columns: vec!["tenant_id".into()],
                    unique: false,
                },
            ])
            .unwrap();


        assert_eq!(plan.expand.len(), 3);
        assert_eq!(plan.backfill.len(), 1);
        assert_eq!(plan.contract.len(), 3);
        assert!(plan.expand[1].sql.contains("NOT VALID"));
        assert!(plan.expand[2].sql.contains("CREATE INDEX CONCURRENTLY"));
        assert!(plan.expand[2].requires_outside_tx);
        assert!(plan.contract[0].sql.contains("VALIDATE CONSTRAINT"));
        assert!(ZeroLockPgDdlGenerator::validate_zero_lock_safety(&plan).is_ok());
    }
}