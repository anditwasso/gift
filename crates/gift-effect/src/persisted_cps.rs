//! Persisted CPS frame codec (`GSP2`), fence-token monotonicity, `IdempotencyKey`
//! hygiene, live-upgrade schema compatibility (`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md`
//! §3.5, §4), and CALM 3-tier automatic RTT lower-bound synthesis.
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256};
use gift_ir::wire::{GSP2_HEADER_BYTES, Gsp2Header, Gsp2Snapshot, WireError};

/// Maximum encoded payload length in bytes (`16 MiB`, matching `GFCBOR1` DoS ceiling).
pub const MAX_PERSISTED_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;
/// Maximum number of tagged fields permitted in a single [`PersistedFrame`].
pub const MAX_PERSISTED_FIELDS: usize = 65_536;
/// Canonical diagnostic code string for `IdempotencyKey` epoch-leakage violations.
pub const E_UPG_IDEMPOTENCY_EPOCH: &str = "E-UPG-IDEMPOTENCY-EPOCH";

const FORBIDDEN_EPOCH_TOKENS: &[&str] = &[
    "code_epoch",
    "codeepoch",
    "epoch_id",
    "epochid",
    "abi_epoch",
    "abiepoch",
    "spine_epoch",
    "build_version",
    "buildversion",
    "build_id",
    "buildid",
    "build_hash",
    "buildhash",
    "binary_version",
    "code_version",
    "release_version",
    "state_machine_hash",
    "state_machine_blake3",
    "git_sha",
    "epoch",
];

/// Errors produced during persisted CPS frame encoding, decoding, fence validation,
/// or `IdempotencyKey` hygiene checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PersistedCpsError {
    Wire(WireError),
    DuplicateFieldTag {
        tag: u32,
    },
    NonCanonicalFieldOrder {
        prev_tag: u32,
        tag: u32,
    },
    PayloadTooLarge {
        actual: usize,
        max: usize,
    },
    TooManyFields {
        actual: usize,
        max: usize,
    },
    TruncatedPayload {
        expected_at_least: usize,
        actual: usize,
    },
    TrailingPayloadBytes {
        remaining: usize,
    },
    StaleFenceToken {
        previous: u64,
        observed: u64,
    },
    EpochRegression {
        previous: u64,
        observed: u64,
    },
    CasMismatch {
        expected_epoch: u64,
        actual_epoch: u64,
        expected_fence: u64,
        actual_fence: u64,
    },
    EmptyIdempotencySchema,
    IdempotencyKeyEmbedsEpoch {
        component: String,
        reason: String,
    },
}

impl PersistedCpsError {
    /// Maps constitutional upgrade errors to their canonical `gift-ir` [`DiagCode`].
    #[must_use]
    pub const fn diag_code(&self) -> Option<DiagCode> {
        match self {
            Self::IdempotencyKeyEmbedsEpoch { .. } => Some(DiagCode::EUpgIdempotencyEpoch),
            _ => None,
        }
    }
}

impl From<WireError> for PersistedCpsError {
    fn from(err: WireError) -> Self {
        Self::Wire(err)
    }
}

impl fmt::Display for PersistedCpsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Wire(e) => write!(f, "GSP2 wire error: {e:?}"),
            Self::DuplicateFieldTag { tag } => {
                write!(f, "duplicate persisted frame field tag #{tag}")
            }
            Self::NonCanonicalFieldOrder { prev_tag, tag } => {
                write!(f, "non-canonical field tag order: #{tag} after #{prev_tag}")
            }
            Self::PayloadTooLarge { actual, max } => {
                write!(f, "persisted payload size {actual} exceeds limit {max}")
            }
            Self::TooManyFields { actual, max } => {
                write!(f, "persisted field count {actual} exceeds limit {max}")
            }
            Self::TruncatedPayload {
                expected_at_least,
                actual,
            } => {
                write!(
                    f,
                    "truncated persisted payload: expected at least {expected_at_least} bytes, got {actual}"
                )
            }
            Self::TrailingPayloadBytes { remaining } => write!(
                f,
                "trailing {remaining} unconsumed bytes in persisted payload"
            ),
            Self::StaleFenceToken { previous, observed } => {
                write!(
                    f,
                    "non-monotonic fence_token: observed {observed}, must be strictly greater than {previous}"
                )
            }
            Self::EpochRegression { previous, observed } => write!(
                f,
                "epoch regression: observed {observed}, must be >= {previous}"
            ),
            Self::CasMismatch {
                expected_epoch,
                actual_epoch,
                expected_fence,
                actual_fence,
            } => write!(
                f,
                "CAS precondition mismatch: expected (epoch={expected_epoch}, fence={expected_fence}), got (epoch={actual_epoch}, fence={actual_fence})"
            ),
            Self::EmptyIdempotencySchema => write!(
                f,
                "IdempotencyKey schema must contain at least one component"
            ),
            Self::IdempotencyKeyEmbedsEpoch { component, reason } => {
                write!(
                    f,
                    "[{E_UPG_IDEMPOTENCY_EPOCH}] IdempotencyKey component `{component}` violates epoch hygiene: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for PersistedCpsError {}

fn checked_slice<'a>(
    buf: &'a [u8],
    offset: &mut usize,
    len: usize,
) -> Result<&'a [u8], PersistedCpsError> {
    let end = offset
        .checked_add(len)
        .ok_or(PersistedCpsError::TruncatedPayload {
            expected_at_least: usize::MAX,
            actual: buf.len(),
        })?;
    if end > buf.len() {
        return Err(PersistedCpsError::TruncatedPayload {
            expected_at_least: end,
            actual: buf.len(),
        });
    }
    let slice = &buf[*offset..end];
    *offset = end;
    Ok(slice)
}

fn read_u32_le(b: &[u8]) -> u32 {
    u32::from_le_bytes([b[0], b[1], b[2], b[3]])
}

const fn check_limits(actual: usize, max: usize, is_fields: bool) -> Result<(), PersistedCpsError> {
    if actual > max {
        Err(if is_fields {
            PersistedCpsError::TooManyFields { actual, max }
        } else {
            PersistedCpsError::PayloadTooLarge { actual, max }
        })
    } else {
        Ok(())
    }
}

const fn check_epoch_and_fence(
    prev_e: u64,
    prev_f: u64,
    next_e: u64,
    next_f: u64,
) -> Result<(), PersistedCpsError> {
    if next_e < prev_e {
        return Err(PersistedCpsError::EpochRegression {
            previous: prev_e,
            observed: next_e,
        });
    }
    if next_f <= prev_f {
        return Err(PersistedCpsError::StaleFenceToken {
            previous: prev_f,
            observed: next_f,
        });
    }
    Ok(())
}

fn epoch_err(component: &str, reason: impl Into<String>) -> PersistedCpsError {
    PersistedCpsError::IdempotencyKeyEmbedsEpoch {
        component: component.to_owned(),
        reason: reason.into(),
    }
}

fn normalize_ident(ident: &str) -> String {
    ident
        .chars()
        .map(|c| {
            if matches!(c, '-' | '.' | '/' | ':' | ' ') {
                '_'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect()
}

/// Durable persisted CPS suspension frame aligned with `GSP2` (`spec/07` §3.5).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PersistedFrame {
    pub epoch_id: u64,
    pub fence_token: u64,
    pub state_machine_hash: [u8; 32],
    pub state_tag: u32,
    pub fields: Vec<(u32, Vec<u8>)>,
}

impl PersistedFrame {
    #[must_use]
    pub const fn new(
        epoch_id: u64,
        fence_token: u64,
        state_machine_hash: [u8; 32],
        state_tag: u32,
        fields: Vec<(u32, Vec<u8>)>,
    ) -> Self {
        Self {
            epoch_id,
            fence_token,
            state_machine_hash,
            state_tag,
            fields,
        }
    }

    const fn build_header(&self, payload_len: usize) -> Gsp2Header {
        Gsp2Header::new(
            self.epoch_id,
            self.fence_token,
            self.state_machine_hash,
            self.state_tag,
            payload_len as u32,
        )
    }

    const fn from_header(h: &Gsp2Header, fields: Vec<(u32, Vec<u8>)>) -> Self {
        Self {
            epoch_id: h.epoch_id,
            fence_token: h.fence_token,
            state_machine_hash: h.state_machine_blake3,
            state_tag: h.state_tag,
            fields,
        }
    }

    /// Encodes the tagged field payload deterministically in strictly ascending tag order:
    /// `field_count: u32` followed by `(tag: u32, value_len: u32, value_bytes)` entries.
    pub fn encode_payload(&self) -> Result<Vec<u8>, PersistedCpsError> {
        check_limits(self.fields.len(), MAX_PERSISTED_FIELDS, true)?;
        let mut canonical: Vec<(u32, &[u8])> = self
            .fields
            .iter()
            .map(|(t, b)| (*t, b.as_slice()))
            .collect();
        canonical.sort_by_key(|(t, _)| *t);

        let mut total_len: usize = 4;
        for (idx, &(tag, bytes)) in canonical.iter().enumerate() {
            if idx > 0 && canonical[idx - 1].0 == tag {
                return Err(PersistedCpsError::DuplicateFieldTag { tag });
            }
            total_len = total_len
                .checked_add(8)
                .and_then(|n| n.checked_add(bytes.len()))
                .ok_or(PersistedCpsError::PayloadTooLarge {
                    actual: usize::MAX,
                    max: MAX_PERSISTED_PAYLOAD_BYTES,
                })?;
            check_limits(total_len, MAX_PERSISTED_PAYLOAD_BYTES, false)?;
        }

        let mut payload = Vec::with_capacity(total_len);
        payload.extend_from_slice(&(canonical.len() as u32).to_le_bytes());
        for (tag, bytes) in canonical {
            payload.extend_from_slice(&tag.to_le_bytes());
            payload.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            payload.extend_from_slice(bytes);
        }
        Ok(payload)
    }

    /// Decodes a canonical tagged field payload, rejecting duplicates, unsorted tags,
    /// truncated buffers, and trailing bytes.
    pub fn decode_payload(payload: &[u8]) -> Result<Vec<(u32, Vec<u8>)>, PersistedCpsError> {
        check_limits(payload.len(), MAX_PERSISTED_PAYLOAD_BYTES, false)?;
        let mut offset = 0usize;
        let field_count = read_u32_le(checked_slice(payload, &mut offset, 4)?) as usize;
        check_limits(field_count, MAX_PERSISTED_FIELDS, true)?;

        let mut fields = Vec::with_capacity(field_count.min(256));
        let mut prev_tag: Option<u32> = None;
        for _ in 0..field_count {
            let hdr = checked_slice(payload, &mut offset, 8)?;
            let (tag, val_len) = (read_u32_le(&hdr[..4]), read_u32_le(&hdr[4..8]) as usize);
            if let Some(prev) = prev_tag {
                if tag == prev {
                    return Err(PersistedCpsError::DuplicateFieldTag { tag });
                }
                if tag < prev {
                    return Err(PersistedCpsError::NonCanonicalFieldOrder {
                        prev_tag: prev,
                        tag,
                    });
                }
            }
            prev_tag = Some(tag);
            fields.push((tag, checked_slice(payload, &mut offset, val_len)?.to_vec()));
        }
        if offset != payload.len() {
            return Err(PersistedCpsError::TrailingPayloadBytes {
                remaining: payload.len() - offset,
            });
        }
        Ok(fields)
    }

    /// Deterministically encodes this frame into `64B Gsp2Header || canonical_payload`.
    pub fn encode(&self) -> Result<Vec<u8>, PersistedCpsError> {
        let payload = self.encode_payload()?;
        let mut out = Vec::with_capacity(GSP2_HEADER_BYTES + payload.len());
        out.extend_from_slice(&self.build_header(payload.len()).to_le_bytes());
        out.extend_from_slice(&payload);
        Ok(out)
    }

    /// Deterministically decodes `64B Gsp2Header || canonical_payload` into a [`PersistedFrame`].
    pub fn decode(input: &[u8]) -> Result<Self, PersistedCpsError> {
        if input.len() < GSP2_HEADER_BYTES {
            return Err(PersistedCpsError::Wire(WireError::Truncated {
                expected: GSP2_HEADER_BYTES,
                actual: input.len(),
            }));
        }
        let header = Gsp2Header::decode(&input[..GSP2_HEADER_BYTES])?;
        let expected_len = GSP2_HEADER_BYTES
            .checked_add(header.payload_len as usize)
            .ok_or(PersistedCpsError::PayloadTooLarge {
                actual: usize::MAX,
                max: MAX_PERSISTED_PAYLOAD_BYTES,
            })?;
        if input.len() < expected_len {
            return Err(PersistedCpsError::Wire(WireError::Truncated {
                expected: expected_len,
                actual: input.len(),
            }));
        }
        if input.len() > expected_len {
            return Err(PersistedCpsError::Wire(WireError::TrailingBytes {
                extra: input.len() - expected_len,
            }));
        }
        Ok(Self::from_header(
            &header,
            Self::decode_payload(&input[GSP2_HEADER_BYTES..expected_len])?,
        ))
    }

    /// Wraps this frame into a [`Gsp2Snapshot`] using the caller-supplied 32-byte MAC.
    pub fn to_gsp2_snapshot(
        &self,
        mac_blake3: [u8; 32],
    ) -> Result<Gsp2Snapshot, PersistedCpsError> {
        let payload = self.encode_payload()?;
        Ok(Gsp2Snapshot {
            header: self.build_header(payload.len()),
            payload,
            mac_blake3,
        })
    }

    /// Reconstructs a [`PersistedFrame`] from a verified [`Gsp2Snapshot`].
    pub fn from_gsp2_snapshot(snapshot: &Gsp2Snapshot) -> Result<Self, PersistedCpsError> {
        Ok(Self::from_header(
            &snapshot.header,
            Self::decode_payload(&snapshot.payload)?,
        ))
    }

    /// Validates that `next` strictly advances `fence_token` and never regresses `epoch_id`.
    pub const fn validate_advance(&self, next: &Self) -> Result<(), PersistedCpsError> {
        check_epoch_and_fence(
            self.epoch_id,
            self.fence_token,
            next.epoch_id,
            next.fence_token,
        )
    }
}

/// Monotonic `(epoch_id, fence_token)` authority enforcing optimistic CAS commits (`spec/07` §4.2, §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FenceTokenAuthority {
    current_epoch: u64,
    current_fence: u64,
}

impl FenceTokenAuthority {
    #[must_use]
    pub const fn new(epoch_id: u64, fence_token: u64) -> Self {
        Self {
            current_epoch: epoch_id,
            current_fence: fence_token,
        }
    }
    #[must_use]
    pub const fn current_epoch(&self) -> u64 {
        self.current_epoch
    }
    #[must_use]
    pub const fn current_fence(&self) -> u64 {
        self.current_fence
    }

    /// Atomic CAS commit verifying `(expected_epoch, expected_fence)` and monotonic advance.
    pub fn commit_cas(
        &mut self,
        expected_epoch: u64,
        expected_fence: u64,
        next: &PersistedFrame,
    ) -> Result<(), PersistedCpsError> {
        if expected_epoch != self.current_epoch || expected_fence != self.current_fence {
            return Err(PersistedCpsError::CasMismatch {
                expected_epoch,
                actual_epoch: self.current_epoch,
                expected_fence,
                actual_fence: self.current_fence,
            });
        }
        check_epoch_and_fence(
            self.current_epoch,
            self.current_fence,
            next.epoch_id,
            next.fence_token,
        )?;
        self.current_epoch = next.epoch_id;
        self.current_fence = next.fence_token;
        Ok(())
    }
}

/// Semantic origin of a component inside an [`IdempotencyKeySchema`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IdempotencyComponentKind {
    DomainEntityId,
    OperationName,
    ClientNonce,
    TenantId,
    LogicalSequence,
    CodeEpoch,
    BuildVersion,
    Custom(String),
}

/// Single component contributing to an [`IdempotencyKeySchema`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKeyComponent {
    pub name: String,
    pub kind: IdempotencyComponentKind,
    pub tainted_by_code_epoch: bool,
}

impl IdempotencyKeyComponent {
    #[must_use]
    pub fn new(name: impl Into<String>, kind: IdempotencyComponentKind) -> Self {
        Self {
            name: name.into(),
            kind,
            tainted_by_code_epoch: false,
        }
    }
    #[must_use]
    pub const fn with_epoch_taint(mut self, tainted: bool) -> Self {
        self.tainted_by_code_epoch = tainted;
        self
    }
}

/// Declared derivation schema of an `IdempotencyKey`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct IdempotencyKeySchema {
    pub components: Vec<IdempotencyKeyComponent>,
}

impl IdempotencyKeySchema {
    #[must_use]
    pub const fn new(components: Vec<IdempotencyKeyComponent>) -> Self {
        Self { components }
    }
}

/// Constitutional validator enforcing that `IdempotencyKey` NEVER embeds `code_epoch`
/// or build/release version (`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §4.3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKey {
    canonical_key: String,
}

impl IdempotencyKey {
    /// Validates an [`IdempotencyKeySchema`] against the constitutional epoch-hygiene rule.
    pub fn validate_schema(schema: &IdempotencyKeySchema) -> Result<(), PersistedCpsError> {
        if schema.components.is_empty() {
            return Err(PersistedCpsError::EmptyIdempotencySchema);
        }
        for comp in &schema.components {
            if comp.tainted_by_code_epoch {
                return Err(epoch_err(&comp.name, "dataflow tainted by code_epoch"));
            }
            match &comp.kind {
                IdempotencyComponentKind::CodeEpoch => {
                    return Err(epoch_err(&comp.name, "component kind is CodeEpoch"));
                }
                IdempotencyComponentKind::BuildVersion => {
                    return Err(epoch_err(&comp.name, "component kind is BuildVersion"));
                }
                IdempotencyComponentKind::Custom(k) => {
                    if let Some(tok) = find_forbidden_epoch_token(k) {
                        return Err(epoch_err(
                            &comp.name,
                            format!("custom kind `{k}` references forbidden token `{tok}`"),
                        ));
                    }
                }
                IdempotencyComponentKind::DomainEntityId
                | IdempotencyComponentKind::OperationName
                | IdempotencyComponentKind::ClientNonce
                | IdempotencyComponentKind::TenantId
                | IdempotencyComponentKind::LogicalSequence => {}
            }
            if let Some(tok) = find_forbidden_epoch_token(&comp.name) {
                return Err(epoch_err(
                    &comp.name,
                    format!("component name references forbidden token `{tok}`"),
                ));
            }
        }
        Ok(())
    }

    /// Validates a schema and materializes a canonical [`IdempotencyKey`] from ordered values.
    pub fn build(
        schema: &IdempotencyKeySchema,
        values: &[&str],
    ) -> Result<Self, PersistedCpsError> {
        Self::validate_schema(schema)?;
        if schema.components.len() != values.len() {
            return Err(epoch_err(
                "<arity>",
                format!(
                    "expected {} component values, got {}",
                    schema.components.len(),
                    values.len()
                ),
            ));
        }
        let parts: Vec<String> = schema
            .components
            .iter()
            .zip(values.iter())
            .map(|(c, v)| format!("{}={v}", c.name))
            .collect();
        Ok(Self {
            canonical_key: parts.join(":"),
        })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.canonical_key
    }
}

fn find_forbidden_epoch_token(ident: &str) -> Option<&'static str> {
    let normalized = normalize_ident(ident);
    FORBIDDEN_EPOCH_TOKENS
        .iter()
        .copied()
        .find(|&tok| normalized.contains(tok))
}

/// Schema description of a single tagged field inside a persisted CPS state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldSchema {
    pub tag: u32,
    pub name: String,
    pub type_fingerprint: String,
    pub default_bytes: Option<Vec<u8>>,
}

impl FieldSchema {
    #[must_use]
    pub fn required(
        tag: u32,
        name: impl Into<String>,
        type_fingerprint: impl Into<String>,
    ) -> Self {
        Self {
            tag,
            name: name.into(),
            type_fingerprint: type_fingerprint.into(),
            default_bytes: None,
        }
    }
    #[must_use]
    pub fn with_default(
        tag: u32,
        name: impl Into<String>,
        type_fingerprint: impl Into<String>,
        default_bytes: Vec<u8>,
    ) -> Self {
        Self {
            tag,
            name: name.into(),
            type_fingerprint: type_fingerprint.into(),
            default_bytes: Some(default_bytes),
        }
    }
}

/// Schema description of a single suspension state within a persisted CPS state machine.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StateSchema {
    pub state_tag: u32,
    pub name: String,
    pub fields: BTreeMap<u32, FieldSchema>,
    pub tombstoned_tags: BTreeSet<u32>,
}

impl StateSchema {
    #[must_use]
    pub fn new(state_tag: u32, name: impl Into<String>, fields: Vec<FieldSchema>) -> Self {
        Self {
            state_tag,
            name: name.into(),
            fields: fields.into_iter().map(|f| (f.tag, f)).collect(),
            tombstoned_tags: BTreeSet::new(),
        }
    }
    #[must_use]
    pub fn with_tombstone(mut self, tag: u32) -> Self {
        self.tombstoned_tags.insert(tag);
        self
    }
}

/// Complete schema of a persisted CPS state machine for a single deployment epoch.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct StateMachineSchema {
    pub name: String,
    pub epoch_id: u64,
    pub states: BTreeMap<u32, StateSchema>,
    pub tombstoned_states: BTreeSet<u32>,
}

fn hash_u32_set(hasher: &mut Sha256, set: &BTreeSet<u32>) {
    hasher.update(&(set.len() as u64).to_le_bytes());
    for &tag in set {
        hasher.update(&tag.to_le_bytes());
    }
}

impl StateMachineSchema {
    #[must_use]
    pub fn new(name: impl Into<String>, epoch_id: u64, states: Vec<StateSchema>) -> Self {
        Self {
            name: name.into(),
            epoch_id,
            states: states.into_iter().map(|s| (s.state_tag, s)).collect(),
            tombstoned_states: BTreeSet::new(),
        }
    }
    #[must_use]
    pub fn with_tombstoned_state(mut self, state_tag: u32) -> Self {
        self.tombstoned_states.insert(state_tag);
        self
    }

    /// Computes a deterministic 32-byte structural fingerprint using `GSP2-SM\0`.
    #[must_use]
    pub fn fingerprint(&self) -> [u8; 32] {
        let mut h = Sha256::new();
        h.update(HashDomain::Gsp2Sm.dst());
        h.update_len_prefixed(self.name.as_bytes());
        h.update(&(self.states.len() as u64).to_le_bytes());
        for (state_tag, state) in &self.states {
            h.update(&state_tag.to_le_bytes());
            h.update(&(state.fields.len() as u64).to_le_bytes());
            for (tag, field) in &state.fields {
                h.update(&tag.to_le_bytes());
                h.update_len_prefixed(field.type_fingerprint.as_bytes());
                match &field.default_bytes {
                    Some(def) => {
                        h.update(&[1u8]);
                        h.update_len_prefixed(def);
                    }
                    None => h.update(&[0u8]),
                }
            }
            hash_u32_set(&mut h, &state.tombstoned_tags);
        }
        hash_u32_set(&mut h, &self.tombstoned_states);
        h.finalize()
    }
}

/// Specific incompatibility forcing a verified `EpochLens<V1, V2>` or `Wasm-Det` blue-green drain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EpochIncompatReason {
    StateRemoved {
        state_tag: u32,
    },
    TombstonedStateReused {
        state_tag: u32,
    },
    FieldRemoved {
        state_tag: u32,
        field_tag: u32,
    },
    FieldTypeChanged {
        state_tag: u32,
        field_tag: u32,
        v1_type: String,
        v2_type: String,
    },
    AddedFieldMissingDefault {
        state_tag: u32,
        field_tag: u32,
    },
    TombstonedFieldTagReused {
        state_tag: u32,
        field_tag: u32,
    },
}

/// Classification of live-upgrade compatibility between `v1` and `v2` state machines.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EpochCompatClass {
    LayoutEquivalent,
    AdditiveDefault,
    RequiresEpochLens { reasons: Vec<EpochIncompatReason> },
}

/// Concrete runtime upgrade execution strategy derived from [`EpochCompatClass`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeStrategy {
    DirectNative,
    AdditiveDefaultLoad,
    VerifiedEpochLens,
    WasmDetBlueGreenDrain,
}

/// Stateless classifier comparing `v1` and `v2` persisted CPS state machine schemas (`spec/07` §4).
#[derive(Debug, Clone, Copy, Default)]
pub struct EpochCompatClassifier;

impl EpochCompatClassifier {
    /// Classifies compatibility from `v1` to `v2`.
    #[must_use]
    pub fn classify(v1: &StateMachineSchema, v2: &StateMachineSchema) -> EpochCompatClass {
        let mut reasons = Vec::new();
        let mut has_additive = false;

        for &state_tag in &v1.tombstoned_states {
            if v2.states.contains_key(&state_tag) {
                reasons.push(EpochIncompatReason::TombstonedStateReused { state_tag });
            }
        }
        for (&state_tag, s1) in &v1.states {
            let Some(s2) = v2.states.get(&state_tag) else {
                reasons.push(EpochIncompatReason::StateRemoved { state_tag });
                continue;
            };
            for &field_tag in &s1.tombstoned_tags {
                if s2.fields.contains_key(&field_tag) {
                    reasons.push(EpochIncompatReason::TombstonedFieldTagReused {
                        state_tag,
                        field_tag,
                    });
                }
            }
            for (&field_tag, f1) in &s1.fields {
                match s2.fields.get(&field_tag) {
                    None => reasons.push(EpochIncompatReason::FieldRemoved {
                        state_tag,
                        field_tag,
                    }),
                    Some(f2) if f1.type_fingerprint != f2.type_fingerprint => {
                        reasons.push(EpochIncompatReason::FieldTypeChanged {
                            state_tag,
                            field_tag,
                            v1_type: f1.type_fingerprint.clone(),
                            v2_type: f2.type_fingerprint.clone(),
                        });
                    }
                    Some(_) => {}
                }
            }
            for (&field_tag, f2) in &s2.fields {
                if s1.fields.contains_key(&field_tag) {
                    continue;
                }
                if f2.default_bytes.is_some() {
                    has_additive = true;
                } else {
                    reasons.push(EpochIncompatReason::AddedFieldMissingDefault {
                        state_tag,
                        field_tag,
                    });
                }
            }
        }
        if v2
            .states
            .keys()
            .any(|t| !v1.states.contains_key(t) && !v1.tombstoned_states.contains(t))
        {
            has_additive = true;
        }
        if !reasons.is_empty() {
            EpochCompatClass::RequiresEpochLens { reasons }
        } else if has_additive {
            EpochCompatClass::AdditiveDefault
        } else {
            EpochCompatClass::LayoutEquivalent
        }
    }

    #[must_use]
    pub const fn select_strategy(
        class: &EpochCompatClass,
        has_verified_lens: bool,
    ) -> UpgradeStrategy {
        match class {
            EpochCompatClass::LayoutEquivalent => UpgradeStrategy::DirectNative,
            EpochCompatClass::AdditiveDefault => UpgradeStrategy::AdditiveDefaultLoad,
            EpochCompatClass::RequiresEpochLens { .. } if has_verified_lens => {
                UpgradeStrategy::VerifiedEpochLens
            }
            EpochCompatClass::RequiresEpochLens { .. } => UpgradeStrategy::WasmDetBlueGreenDrain,
        }
    }
}

// ============================================================================
// CALM 3-Tier Automatic RTT Lower-Bound Synthesis (λ_GUA Optimal Algorithm)
// ============================================================================

/// Exact information-theoretic RTT lower-bound tier under CALM + bounded escrow:
/// `ZeroRttMonotone < ZeroRttEscrow < CoordinationBarrier`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum CalmRttTier {
    /// `0 RTT`: strictly monotone / join-semilattice / CRDT operation.
    ZeroRttMonotone = 0,
    /// `0 RTT` (steady-state): bounded quota / conservation-invariant escrow operation.
    ZeroRttEscrow = 1,
    /// `>= 1 RTT`: non-monotone global read, lock, linearizable CAS/fence, or opaque/open tail.
    CoordinationBarrier = 2,
}

impl CalmRttTier {
    #[must_use]
    pub const fn min_rtt(self) -> u8 {
        match self {
            Self::ZeroRttMonotone | Self::ZeroRttEscrow => 0,
            Self::CoordinationBarrier => 1,
        }
    }
    #[must_use]
    pub const fn requires_coordination(self) -> bool {
        matches!(self, Self::CoordinationBarrier)
    }
    #[must_use]
    pub const fn uses_escrow(self) -> bool {
        matches!(self, Self::ZeroRttEscrow)
    }
    /// Monotone join-semilattice supremum (`max`) for operation composition.
    #[must_use]
    pub const fn join(self, other: Self) -> Self {
        if (self as u8) >= (other as u8) {
            self
        } else {
            other
        }
    }
}

/// Static semantic classification of a distributed operation or effect-row entry.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DistributedOpKind {
    MonotoneCrdt,
    EscrowQuota { local_budget: u64, debit: u64 },
    NonMonotoneBarrier,
    EffectRowLabel(String),
}

/// Single distributed operation / effect-row entry submitted for CALM RTT synthesis.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct DistributedOp {
    pub name: String,
    pub kind: DistributedOpKind,
}

impl DistributedOp {
    #[must_use]
    pub fn monotone(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: DistributedOpKind::MonotoneCrdt,
        }
    }
    #[must_use]
    pub fn escrow(name: impl Into<String>, local_budget: u64, debit: u64) -> Self {
        Self {
            name: name.into(),
            kind: DistributedOpKind::EscrowQuota {
                local_budget,
                debit,
            },
        }
    }
    #[must_use]
    pub fn barrier(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            kind: DistributedOpKind::NonMonotoneBarrier,
        }
    }
    #[must_use]
    pub fn from_effect_label(label: impl Into<String>) -> Self {
        let s = label.into();
        Self {
            name: s.clone(),
            kind: DistributedOpKind::EffectRowLabel(s),
        }
    }

    #[must_use]
    pub fn classify(&self) -> CalmRttTier {
        match &self.kind {
            DistributedOpKind::MonotoneCrdt => CalmRttTier::ZeroRttMonotone,
            DistributedOpKind::EscrowQuota {
                local_budget,
                debit,
            } if debit <= local_budget => CalmRttTier::ZeroRttEscrow,
            DistributedOpKind::EscrowQuota { .. } | DistributedOpKind::NonMonotoneBarrier => {
                CalmRttTier::CoordinationBarrier
            }
            DistributedOpKind::EffectRowLabel(label) => classify_effect_label_tier(label),
        }
    }
}

const CALM_BARRIER_TOKENS: &[&str] = &[
    "barrier",
    "lock",
    "mutex",
    "cas",
    "fence",
    "global_read",
    "linearizable",
    "consensus",
    "raft",
    "paxos",
    "quorum",
    "strong_read",
    "non_monotone",
    "nonmonotone",
    "global_check",
    "delete_all",
    "reset",
    "epoch_cutover",
];
const CALM_ESCROW_TOKENS: &[&str] = &[
    "escrow",
    "quota",
    "budget",
    "conservation",
    "bounded_counter",
    "rate_limit",
    "debit",
    "reserve",
    "allowance",
    "credit_cap",
];
const CALM_MONOTONE_TOKENS: &[&str] = &[
    "crdt",
    "monotone",
    "g_counter",
    "gcounter",
    "pn_counter",
    "or_set",
    "orset",
    "g_set",
    "gset",
    "lww",
    "semilattice",
    "lattice_join",
    "append",
    "emit_event",
    "log_append",
    "outbox_enqueue",
    "idempotent_put",
];

/// Statically classifies an effect-row label into its exact [`CalmRttTier`].
/// Open polymorphic row tails (`..r`, `*`) and unrecognized labels fail closed to `CoordinationBarrier`.
#[must_use]
pub fn classify_effect_label_tier(label: &str) -> CalmRttTier {
    let trimmed = label.trim();
    if trimmed.is_empty() || trimmed.starts_with("..") || trimmed == "*" {
        return CalmRttTier::CoordinationBarrier;
    }
    let norm = normalize_ident(trimmed);
    if CALM_BARRIER_TOKENS.iter().any(|&tok| norm.contains(tok)) {
        CalmRttTier::CoordinationBarrier
    } else if CALM_ESCROW_TOKENS.iter().any(|&tok| norm.contains(tok)) {
        CalmRttTier::ZeroRttEscrow
    } else if CALM_MONOTONE_TOKENS.iter().any(|&tok| norm.contains(tok)) {
        CalmRttTier::ZeroRttMonotone
    } else {
        CalmRttTier::CoordinationBarrier
    }
}

/// Static synthesis verdict pairing the exact [`CalmRttTier`] lower bound with witness operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalmSynthesisVerdict {
    pub tier: CalmRttTier,
    pub min_rtt: u8,
    pub monotone_ops: Vec<String>,
    pub escrow_ops: Vec<String>,
    pub barrier_ops: Vec<String>,
}

impl CalmSynthesisVerdict {
    /// Monotone lattice composition: `compose(a, b).tier == a.tier.join(b.tier)`.
    #[must_use]
    pub fn compose(&self, other: &Self) -> Self {
        let tier = self.tier.join(other.tier);
        let merge = |a: &[String], b: &[String]| [a, b].concat();
        Self {
            tier,
            min_rtt: tier.min_rtt(),
            monotone_ops: merge(&self.monotone_ops, &other.monotone_ops),
            escrow_ops: merge(&self.escrow_ops, &other.escrow_ops),
            barrier_ops: merge(&self.barrier_ops, &other.barrier_ops),
        }
    }
}

/// Synthesizes the exact CALM 3-tier RTT lower bound for distributed operations / effect rows in `O(n)`.
#[must_use]
pub fn synthesize_calm_rtt_tier(ops: &[DistributedOp]) -> CalmSynthesisVerdict {
    let mut tier = CalmRttTier::ZeroRttMonotone;
    let (mut monotone_ops, mut escrow_ops, mut barrier_ops) = (Vec::new(), Vec::new(), Vec::new());
    for op in ops {
        let op_tier = op.classify();
        tier = tier.join(op_tier);
        match op_tier {
            CalmRttTier::ZeroRttMonotone => monotone_ops.push(op.name.clone()),
            CalmRttTier::ZeroRttEscrow => escrow_ops.push(op.name.clone()),
            CalmRttTier::CoordinationBarrier => barrier_ops.push(op.name.clone()),
        }
    }
    CalmSynthesisVerdict {
        tier,
        min_rtt: tier.min_rtt(),
        monotone_ops,
        escrow_ops,
        barrier_ops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_v1_schema() -> StateMachineSchema {
        let s0 = StateSchema::new(
            0,
            "AwaitPayment",
            vec![
                FieldSchema::required(1, "order_id", "U64"),
                FieldSchema::required(2, "amount_cents", "U64"),
            ],
        )
        .with_tombstone(99);
        let s1 = StateSchema::new(
            1,
            "Settled",
            vec![FieldSchema::required(1, "receipt_id", "Bytes")],
        );
        StateMachineSchema::new("PaymentFlow", 1, vec![s0, s1]).with_tombstoned_state(9)
    }

    fn frame(e: u64, f: u64, h: [u8; 32], t: u32, fields: Vec<(u32, Vec<u8>)>) -> PersistedFrame {
        PersistedFrame::new(e, f, h, t, fields)
    }

    fn assert_epoch_err(schema: &IdempotencyKeySchema, label: &str) {
        assert_eq!(
            IdempotencyKey::validate_schema(schema)
                .unwrap_err()
                .diag_code(),
            Some(DiagCode::EUpgIdempotencyEpoch),
            "expected rejection for `{label}`"
        );
    }

    #[test]
    fn persisted_frame_roundtrip_and_validation() {
        let hash = sample_v1_schema().fingerprint();
        let unsorted = frame(
            1,
            10,
            hash,
            0,
            vec![(20, vec![0xAA, 0xBB]), (2, vec![1, 2, 3, 4]), (7, vec![])],
        );
        let sorted = frame(
            1,
            10,
            hash,
            0,
            vec![(2, vec![1, 2, 3, 4]), (7, vec![]), (20, vec![0xAA, 0xBB])],
        );
        let enc = unsorted.encode().expect("encode unsorted");
        assert_eq!(enc, sorted.encode().expect("encode sorted"));
        assert_eq!(PersistedFrame::decode(&enc).expect("decode"), sorted);
        let snap = sorted.to_gsp2_snapshot([0x42; 32]).expect("to snapshot");
        assert_eq!(
            PersistedFrame::from_gsp2_snapshot(&snap).expect("from snapshot"),
            sorted
        );

        assert_eq!(
            frame(1, 1, [0x11; 32], 0, vec![(3, vec![1]), (3, vec![2])]).encode(),
            Err(PersistedCpsError::DuplicateFieldTag { tag: 3 })
        );
        let mut raw = Vec::new();
        for w in [2u32, 5, 1] {
            raw.extend_from_slice(&w.to_le_bytes());
        }
        raw.push(0xFF);
        for w in [2u32, 1] {
            raw.extend_from_slice(&w.to_le_bytes());
        }
        raw.push(0x00);
        assert_eq!(
            PersistedFrame::decode_payload(&raw),
            Err(PersistedCpsError::NonCanonicalFieldOrder {
                prev_tag: 5,
                tag: 2
            })
        );

        let mut trailing = frame(1, 1, [0x11; 32], 0, vec![(1, vec![9])])
            .encode()
            .expect("encode");
        trailing.push(0x00);
        assert!(matches!(
            PersistedFrame::decode(&trailing),
            Err(PersistedCpsError::Wire(WireError::TrailingBytes { .. }))
        ));
    }

    #[test]
    fn fence_token_monotonicity_and_cas_commits() {
        let hash = [0x22; 32];
        let (f1, f2, f3) = (
            frame(1, 100, hash, 0, vec![]),
            frame(1, 101, hash, 1, vec![]),
            frame(2, 102, hash, 1, vec![]),
        );
        assert!(f1.validate_advance(&f2).is_ok());
        assert_eq!(
            f1.validate_advance(&frame(1, 100, hash, 1, vec![])),
            Err(PersistedCpsError::StaleFenceToken {
                previous: 100,
                observed: 100
            })
        );
        assert_eq!(
            f1.validate_advance(&frame(1, 99, hash, 1, vec![])),
            Err(PersistedCpsError::StaleFenceToken {
                previous: 100,
                observed: 99
            })
        );
        assert_eq!(
            f1.validate_advance(&frame(0, 102, hash, 1, vec![])),
            Err(PersistedCpsError::EpochRegression {
                previous: 1,
                observed: 0
            })
        );

        let mut auth = FenceTokenAuthority::new(1, 100);
        assert!(auth.commit_cas(1, 100, &f2).is_ok());
        assert!(matches!(
            auth.commit_cas(1, 100, &f3),
            Err(PersistedCpsError::CasMismatch { .. })
        ));
        assert!(auth.commit_cas(1, 101, &f3).is_ok());
        assert_eq!((auth.current_epoch(), auth.current_fence()), (2, 102));
    }

    #[test]
    fn idempotency_key_hygiene_rejects_epoch_and_build_version() {
        let valid = IdempotencyKeySchema::new(vec![
            IdempotencyKeyComponent::new("tenant_id", IdempotencyComponentKind::TenantId),
            IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
            IdempotencyKeyComponent::new("client_nonce", IdempotencyComponentKind::ClientNonce),
        ]);
        assert_eq!(
            IdempotencyKey::build(&valid, &["t1", "ord-42", "n-99"])
                .expect("valid")
                .as_str(),
            "tenant_id=t1:order_id=ord-42:client_nonce=n-99"
        );
        for (label, comp) in [
            (
                "CodeEpoch",
                IdempotencyKeyComponent::new("v", IdempotencyComponentKind::CodeEpoch),
            ),
            (
                "BuildVersion",
                IdempotencyKeyComponent::new("ver", IdempotencyComponentKind::BuildVersion),
            ),
            (
                "tainted",
                IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId)
                    .with_epoch_taint(true),
            ),
        ] {
            assert_epoch_err(&IdempotencyKeySchema::new(vec![comp]), label);
        }
        for bad in ["code_epoch", "build-version", "release_version", "git_sha"] {
            assert_epoch_err(
                &IdempotencyKeySchema::new(vec![IdempotencyKeyComponent::new(
                    bad,
                    IdempotencyComponentKind::Custom("tag".to_owned()),
                )]),
                bad,
            );
        }
    }

    #[test]
    fn epoch_compat_classifier_all_three_classes() {
        let v1 = sample_v1_schema();
        let mut v2_eq = v1.clone();
        v2_eq.epoch_id = 2;
        let c_eq = EpochCompatClassifier::classify(&v1, &v2_eq);
        assert_eq!(
            (&c_eq, EpochCompatClassifier::select_strategy(&c_eq, false)),
            (
                &EpochCompatClass::LayoutEquivalent,
                UpgradeStrategy::DirectNative
            )
        );

        let mut v2_add = v1.clone();
        v2_add.epoch_id = 2;
        v2_add.states.get_mut(&0).expect("s0").fields.insert(
            3,
            FieldSchema::with_default(3, "currency", "Str", b"USD".to_vec()),
        );
        v2_add
            .states
            .insert(2, StateSchema::new(2, "Refunded", vec![]));
        let c_add = EpochCompatClassifier::classify(&v1, &v2_add);
        assert_eq!(
            (
                &c_add,
                EpochCompatClassifier::select_strategy(&c_add, false)
            ),
            (
                &EpochCompatClass::AdditiveDefault,
                UpgradeStrategy::AdditiveDefaultLoad
            )
        );

        let mut v2_brk = v1.clone();
        let s0 = v2_brk.states.get_mut(&0).expect("s0");
        s0.fields.get_mut(&2).expect("f2").type_fingerprint = "Decimal<2>".to_owned();
        s0.fields
            .insert(4, FieldSchema::required(4, "risk_score", "U32"));
        s0.fields
            .insert(99, FieldSchema::with_default(99, "reused", "U8", vec![0]));
        let c_brk = EpochCompatClassifier::classify(&v1, &v2_brk);
        match &c_brk {
            EpochCompatClass::RequiresEpochLens { reasons } => {
                assert!(reasons.contains(&EpochIncompatReason::FieldTypeChanged {
                    state_tag: 0,
                    field_tag: 2,
                    v1_type: "U64".to_owned(),
                    v2_type: "Decimal<2>".to_owned()
                }));
                assert!(
                    reasons.contains(&EpochIncompatReason::AddedFieldMissingDefault {
                        state_tag: 0,
                        field_tag: 4
                    })
                );
                assert!(
                    reasons.contains(&EpochIncompatReason::TombstonedFieldTagReused {
                        state_tag: 0,
                        field_tag: 99
                    })
                );
            }
            other => panic!("expected RequiresEpochLens, got {other:?}"),
        }
        assert_eq!(
            EpochCompatClassifier::select_strategy(&c_brk, true),
            UpgradeStrategy::VerifiedEpochLens
        );
        assert_eq!(
            EpochCompatClassifier::select_strategy(&c_brk, false),
            UpgradeStrategy::WasmDetBlueGreenDrain
        );

        let mut v2_rm = v1.clone();
        v2_rm.states.remove(&1);
        v2_rm
            .states
            .insert(9, StateSchema::new(9, "Resurrected", vec![]));
        match EpochCompatClassifier::classify(&v1, &v2_rm) {
            EpochCompatClass::RequiresEpochLens { reasons } => {
                assert!(reasons.contains(&EpochIncompatReason::StateRemoved { state_tag: 1 }));
                assert!(
                    reasons.contains(&EpochIncompatReason::TombstonedStateReused { state_tag: 9 })
                );
            }
            other => panic!("expected RequiresEpochLens, got {other:?}"),
        }
    }

    #[test]
    fn calm_3tier_rtt_synthesis_all_three_tiers() {
        let empty = synthesize_calm_rtt_tier(&[]);
        assert_eq!(
            (empty.tier, empty.min_rtt),
            (CalmRttTier::ZeroRttMonotone, 0)
        );

        let t0 = synthesize_calm_rtt_tier(&[
            DistributedOp::monotone("g_counter_inc"),
            DistributedOp::from_effect_label("or-set.add"),
            DistributedOp::from_effect_label("outbox_enqueue"),
        ]);
        assert_eq!(
            (t0.tier, t0.min_rtt, t0.monotone_ops.len()),
            (CalmRttTier::ZeroRttMonotone, 0, 3)
        );
        assert!(!t0.tier.requires_coordination() && !t0.tier.uses_escrow());

        let t1 = synthesize_calm_rtt_tier(&[
            DistributedOp::monotone("append_audit"),
            DistributedOp::escrow("inventory_reserve", 100, 25),
            DistributedOp::from_effect_label("rate_limit_debit"),
        ]);
        assert_eq!((t1.tier, t1.min_rtt), (CalmRttTier::ZeroRttEscrow, 0));
        assert!(t1.tier.uses_escrow() && !t1.tier.requires_coordination());
        assert_eq!(t1.escrow_ops, vec!["inventory_reserve", "rate_limit_debit"]);

        let t2_exhausted =
            synthesize_calm_rtt_tier(&[DistributedOp::escrow("inventory_reserve", 10, 25)]);
        assert_eq!(
            (t2_exhausted.tier, t2_exhausted.min_rtt),
            (CalmRttTier::CoordinationBarrier, 1)
        );
        assert!(t2_exhausted.tier.requires_coordination());

        let t2 = synthesize_calm_rtt_tier(&[
            DistributedOp::barrier("dist_mutex"),
            DistributedOp::from_effect_label("global_read"),
            DistributedOp::from_effect_label("..r"),
            DistributedOp::from_effect_label("unknown_opaque_effect"),
        ]);
        assert_eq!(
            (t2.tier, t2.min_rtt, t2.barrier_ops.len()),
            (CalmRttTier::CoordinationBarrier, 1, 4)
        );
    }

    #[test]
    fn calm_3tier_composition_monotonicity_and_lattice_laws() {
        let tiers = [
            CalmRttTier::ZeroRttMonotone,
            CalmRttTier::ZeroRttEscrow,
            CalmRttTier::CoordinationBarrier,
        ];
        for &a in &tiers {
            assert_eq!(a.join(a), a);
            assert_eq!(a.join(CalmRttTier::ZeroRttMonotone), a);
            assert_eq!(
                a.join(CalmRttTier::CoordinationBarrier),
                CalmRttTier::CoordinationBarrier
            );
            for &b in &tiers {
                assert_eq!(a.join(b), b.join(a));
                assert!(a.join(b) >= a && a.join(b) >= b);
                for &c in &tiers {
                    assert_eq!(a.join(b).join(c), a.join(b.join(c)));
                }
            }
        }
        let ops_a = vec![DistributedOp::monotone("crdt_put")];
        let ops_b = vec![DistributedOp::escrow("quota_debit", 50, 10)];
        let ops_c = vec![DistributedOp::barrier("linearizable_cas")];
        let (va, vb, vc) = (
            synthesize_calm_rtt_tier(&ops_a),
            synthesize_calm_rtt_tier(&ops_b),
            synthesize_calm_rtt_tier(&ops_c),
        );
        let v_ab = va.compose(&vb);
        assert_eq!(v_ab.tier, CalmRttTier::ZeroRttEscrow);
        assert!(v_ab.tier >= va.tier && v_ab.tier >= vb.tier);

        let v_abc = v_ab.compose(&vc);
        assert_eq!(
            (v_abc.tier, v_abc.min_rtt),
            (CalmRttTier::CoordinationBarrier, 1)
        );
        assert!(v_abc.tier >= v_ab.tier && v_abc.min_rtt >= v_ab.min_rtt);

        let concat = [ops_a, ops_b, ops_c].concat();
        assert_eq!(v_abc, synthesize_calm_rtt_tier(&concat));
    }
}
