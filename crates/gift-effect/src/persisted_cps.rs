//! Persisted continuation-passing-style (CPS) frame codec, fence-token
//! monotonicity, `IdempotencyKey` hygiene, and live-upgrade schema
//! compatibility classification (`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §3.5, §4).
//!
//! Zero external crates; `#![forbid(unsafe_code)]`.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::diag::DiagCode;
use gift_ir::hash::{HashDomain, Sha256};
use gift_ir::wire::{
    GSP2_HEADER_BYTES, GSP2_MAGIC, GSP2_VERSION, Gsp2Header, Gsp2Snapshot, WireError,
};

/// Maximum encoded payload length in bytes (`16 MiB`, matching `GFCBOR1` DoS ceiling).
pub const MAX_PERSISTED_PAYLOAD_BYTES: usize = 16 * 1024 * 1024;

/// Maximum number of tagged fields permitted in a single [`PersistedFrame`].
pub const MAX_PERSISTED_FIELDS: usize = 65_536;

/// Canonical diagnostic code string for `IdempotencyKey` epoch-leakage violations.
pub const E_UPG_IDEMPOTENCY_EPOCH: &str = "E-UPG-IDEMPOTENCY-EPOCH";

/// Forbidden identifier fragments that indicate build/code-epoch leakage into an
/// [`IdempotencyKey`] (`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §4.3).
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
    /// Underlying `GSP2` wire header or framing error.
    Wire(WireError),
    /// Duplicate permanent `#N` field tag detected in a frame.
    DuplicateFieldTag { tag: u32 },
    /// Field tags in an encoded payload were not strictly ascending (non-canonical).
    NonCanonicalFieldOrder { prev_tag: u32, tag: u32 },
    /// Encoded payload exceeds [`MAX_PERSISTED_PAYLOAD_BYTES`].
    PayloadTooLarge { actual: usize, max: usize },
    /// Field count exceeds [`MAX_PERSISTED_FIELDS`].
    TooManyFields { actual: usize, max: usize },
    /// Payload ended prematurely while decoding tagged fields.
    TruncatedPayload { expected_at_least: usize, actual: usize },
    /// Extra unconsumed bytes remained after decoding all tagged fields.
    TrailingPayloadBytes { remaining: usize },
    /// Non-monotonic fence token rejected during state advancement / CAS commit.
    StaleFenceToken { previous: u64, observed: u64 },
    /// Epoch regressed below a previously committed epoch.
    EpochRegression { previous: u64, observed: u64 },
    /// Optimistic CAS precondition mismatch on `(epoch_id, fence_token)`.
    CasMismatch {
        expected_epoch: u64,
        actual_epoch: u64,
        expected_fence: u64,
        actual_fence: u64,
    },
    /// `IdempotencyKey` schema contained no components.
    EmptyIdempotencySchema,
    /// Constitutional violation: `IdempotencyKey` embeds or depends on `code_epoch`
    /// or build version (`E-UPG-IDEMPOTENCY-EPOCH`).
    IdempotencyKeyEmbedsEpoch {
        component: String,
        reason: String,
    },
}

impl PersistedCpsError {
    /// Maps constitutional upgrade errors to their canonical `gift-ir` [`DiagCode`] when applicable.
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
                write!(
                    f,
                    "non-canonical field tag order: #{tag} after #{prev_tag}"
                )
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
            } => write!(
                f,
                "truncated persisted payload: expected at least {expected_at_least} bytes, got {actual}"
            ),
            Self::TrailingPayloadBytes { remaining } => {
                write!(f, "trailing {remaining} unconsumed bytes in persisted payload")
            }
            Self::StaleFenceToken { previous, observed } => write!(
                f,
                "non-monotonic fence_token: observed {observed}, must be strictly greater than {previous}"
            ),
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
            Self::EmptyIdempotencySchema => {
                write!(f, "IdempotencyKey schema must contain at least one component")
            }
            Self::IdempotencyKeyEmbedsEpoch { component, reason } => write!(
                f,
                "[{E_UPG_IDEMPOTENCY_EPOCH}] IdempotencyKey component `{component}` violates epoch hygiene: {reason}"
            ),
        }
    }
}

impl std::error::Error for PersistedCpsError {}

/// Durable persisted CPS suspension frame aligned with `GSP2` (`spec/07` §3.5).
///
/// The payload stores permanent `#N` wire-tagged fields `(tag, bytes)` encoded in
/// strictly ascending canonical tag order.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PersistedFrame {
    /// Monotonic deployment/code epoch identifier.
    pub epoch_id: u64,
    /// Strictly monotonic fencing token preventing split-brain or stale replays.
    pub fence_token: u64,
    /// 32-byte digest identifying the exact compiled state machine schema.
    pub state_machine_hash: [u8; 32],
    /// Active suspension point / state discriminator within the state machine.
    pub state_tag: u32,
    /// Tagged live-variable payload: `(permanent_tag, encoded_bytes)`.
    pub fields: Vec<(u32, Vec<u8>)>,
}

impl PersistedFrame {
    /// Constructs a new [`PersistedFrame`].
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

    /// Encodes the tagged field payload deterministically in strictly ascending tag order.
    ///
    /// Wire layout (all integers little-endian):
    /// `field_count: u32` followed by `field_count` entries of
    /// `(tag: u32, value_len: u32, value_bytes: [u8; value_len])`.
    pub fn encode_payload(&self) -> Result<Vec<u8>, PersistedCpsError> {
        if self.fields.len() > MAX_PERSISTED_FIELDS {
            return Err(PersistedCpsError::TooManyFields {
                actual: self.fields.len(),
                max: MAX_PERSISTED_FIELDS,
            });
        }

        let mut canonical: Vec<(u32, &[u8])> = self
            .fields
            .iter()
            .map(|(tag, bytes)| (*tag, bytes.as_slice()))
            .collect();
        canonical.sort_by_key(|(tag, _)| *tag);

        let mut total_len: usize = 4;
        for window in canonical.windows(2) {
            if window[0].0 == window[1].0 {
                return Err(PersistedCpsError::DuplicateFieldTag { tag: window[0].0 });
            }
        }
        for (_, bytes) in &canonical {
            total_len = total_len
                .checked_add(8)
                .and_then(|n| n.checked_add(bytes.len()))
                .ok_or(PersistedCpsError::PayloadTooLarge {
                    actual: usize::MAX,
                    max: MAX_PERSISTED_PAYLOAD_BYTES,
                })?;
            if total_len > MAX_PERSISTED_PAYLOAD_BYTES {
                return Err(PersistedCpsError::PayloadTooLarge {
                    actual: total_len,
                    max: MAX_PERSISTED_PAYLOAD_BYTES,
                });
            }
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
        if payload.len() > MAX_PERSISTED_PAYLOAD_BYTES {
            return Err(PersistedCpsError::PayloadTooLarge {
                actual: payload.len(),
                max: MAX_PERSISTED_PAYLOAD_BYTES,
            });
        }
        if payload.len() < 4 {
            return Err(PersistedCpsError::TruncatedPayload {
                expected_at_least: 4,
                actual: payload.len(),
            });
        }

        let field_count =
            u32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]) as usize;
        if field_count > MAX_PERSISTED_FIELDS {
            return Err(PersistedCpsError::TooManyFields {
                actual: field_count,
                max: MAX_PERSISTED_FIELDS,
            });
        }

        let mut offset = 4usize;
        let mut fields = Vec::with_capacity(field_count.min(256));
        let mut prev_tag: Option<u32> = None;

        for _ in 0..field_count {
            let entry_hdr_end =
                offset
                    .checked_add(8)
                    .ok_or(PersistedCpsError::TruncatedPayload {
                        expected_at_least: usize::MAX,
                        actual: payload.len(),
                    })?;
            if entry_hdr_end > payload.len() {
                return Err(PersistedCpsError::TruncatedPayload {
                    expected_at_least: entry_hdr_end,
                    actual: payload.len(),
                });
            }

            let tag = u32::from_le_bytes([
                payload[offset],
                payload[offset + 1],
                payload[offset + 2],
                payload[offset + 3],
            ]);
            let val_len = u32::from_le_bytes([
                payload[offset + 4],
                payload[offset + 5],
                payload[offset + 6],
                payload[offset + 7],
            ]) as usize;
            offset = entry_hdr_end;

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

            let val_end = offset
                .checked_add(val_len)
                .ok_or(PersistedCpsError::TruncatedPayload {
                    expected_at_least: usize::MAX,
                    actual: payload.len(),
                })?;
            if val_end > payload.len() {
                return Err(PersistedCpsError::TruncatedPayload {
                    expected_at_least: val_end,
                    actual: payload.len(),
                });
            }

            fields.push((tag, payload[offset..val_end].to_vec()));
            offset = val_end;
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
        let header = Gsp2Header {
            magic: GSP2_MAGIC,
            version: GSP2_VERSION,
            flags: 0,
            epoch_id: self.epoch_id,
            fence_token: self.fence_token,
            state_machine_blake3: self.state_machine_hash,
            state_tag: self.state_tag,
            payload_len: payload.len() as u32,
        };
        let mut out = Vec::with_capacity(GSP2_HEADER_BYTES + payload.len());
        out.extend_from_slice(&header.to_le_bytes());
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
        let fields = Self::decode_payload(&input[GSP2_HEADER_BYTES..expected_len])?;
        Ok(Self {
            epoch_id: header.epoch_id,
            fence_token: header.fence_token,
            state_machine_hash: header.state_machine_blake3,
            state_tag: header.state_tag,
            fields,
        })
    }

    /// Wraps this frame into a [`Gsp2Snapshot`] using the caller-supplied 32-byte MAC.
    pub fn to_gsp2_snapshot(&self, mac_blake3: [u8; 32]) -> Result<Gsp2Snapshot, PersistedCpsError> {
        let payload = self.encode_payload()?;
        let header = Gsp2Header::new(
            self.epoch_id,
            self.fence_token,
            self.state_machine_hash,
            self.state_tag,
            payload.len() as u32,
        );
        Ok(Gsp2Snapshot {
            header,
            payload,
            mac_blake3,
        })
    }

    /// Reconstructs a [`PersistedFrame`] from a verified [`Gsp2Snapshot`].
    pub fn from_gsp2_snapshot(snapshot: &Gsp2Snapshot) -> Result<Self, PersistedCpsError> {
        let fields = Self::decode_payload(&snapshot.payload)?;
        Ok(Self {
            epoch_id: snapshot.header.epoch_id,
            fence_token: snapshot.header.fence_token,
            state_machine_hash: snapshot.header.state_machine_blake3,
            state_tag: snapshot.header.state_tag,
            fields,
        })
    }

    /// Validates that `next` strictly advances `fence_token` and never regresses `epoch_id`.
    pub const fn validate_advance(&self, next: &Self) -> Result<(), PersistedCpsError> {
        if next.epoch_id < self.epoch_id {
            return Err(PersistedCpsError::EpochRegression {
                previous: self.epoch_id,
                observed: next.epoch_id,
            });
        }
        if next.fence_token <= self.fence_token {
            return Err(PersistedCpsError::StaleFenceToken {
                previous: self.fence_token,
                observed: next.fence_token,
            });
        }
        Ok(())
    }
}

/// Monotonic `(epoch_id, fence_token)` authority enforcing optimistic CAS commits
/// across native `V2` and `Wasm-Det` `V1` drain paths (`spec/07` §4.2, §4.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FenceTokenAuthority {
    current_epoch: u64,
    current_fence: u64,
}

impl FenceTokenAuthority {
    /// Initializes an authority at `(epoch_id, fence_token)`.
    #[must_use]
    pub const fn new(epoch_id: u64, fence_token: u64) -> Self {
        Self {
            current_epoch: epoch_id,
            current_fence: fence_token,
        }
    }

    /// Returns the latest committed `epoch_id`.
    #[must_use]
    pub const fn current_epoch(&self) -> u64 {
        self.current_epoch
    }

    /// Returns the latest committed `fence_token`.
    #[must_use]
    pub const fn current_fence(&self) -> u64 {
        self.current_fence
    }

    /// Attempts an atomic CAS commit verifying `(expected_epoch, expected_fence)` and
    /// enforcing `next.fence_token > current_fence` and `next.epoch_id >= current_epoch`.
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
        if next.epoch_id < self.current_epoch {
            return Err(PersistedCpsError::EpochRegression {
                previous: self.current_epoch,
                observed: next.epoch_id,
            });
        }
        if next.fence_token <= self.current_fence {
            return Err(PersistedCpsError::StaleFenceToken {
                previous: self.current_fence,
                observed: next.fence_token,
            });
        }
        self.current_epoch = next.epoch_id;
        self.current_fence = next.fence_token;
        Ok(())
    }
}

/// Semantic origin of a component inside an [`IdempotencyKeySchema`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum IdempotencyComponentKind {
    /// Stable business domain entity identifier (e.g., `order_id`, `account_id`).
    DomainEntityId,
    /// Stable logical operation name (e.g., `charge_card`).
    OperationName,
    /// Client-supplied deduplication nonce.
    ClientNonce,
    /// Tenant or partition identifier.
    TenantId,
    /// Logical step or sequence counter independent of code deployment.
    LogicalSequence,
    /// Forbidden: deployment or compiler `code_epoch`.
    CodeEpoch,
    /// Forbidden: binary or release build version.
    BuildVersion,
    /// Arbitrary user-defined component kind.
    Custom(String),
}

/// Single component contributing to an [`IdempotencyKeySchema`].
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKeyComponent {
    /// Field or variable name participating in the key derivation.
    pub name: String,
    /// Semantic kind of this component.
    pub kind: IdempotencyComponentKind,
    /// True if dataflow analysis detected taint from `code_epoch` or build metadata.
    pub tainted_by_code_epoch: bool,
}

impl IdempotencyKeyComponent {
    /// Creates an untainted component with the given name and kind.
    #[must_use]
    pub fn new(name: impl Into<String>, kind: IdempotencyComponentKind) -> Self {
        Self {
            name: name.into(),
            kind,
            tainted_by_code_epoch: false,
        }
    }

    /// Marks this component as tainted by `code_epoch` dataflow.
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
    /// Creates a schema from a list of components.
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
                return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                    component: comp.name.clone(),
                    reason: "dataflow tainted by code_epoch".to_owned(),
                });
            }
            match &comp.kind {
                IdempotencyComponentKind::CodeEpoch => {
                    return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                        component: comp.name.clone(),
                        reason: "component kind is CodeEpoch".to_owned(),
                    });
                }
                IdempotencyComponentKind::BuildVersion => {
                    return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                        component: comp.name.clone(),
                        reason: "component kind is BuildVersion".to_owned(),
                    });
                }
                IdempotencyComponentKind::Custom(custom_kind) => {
                    if let Some(tok) = find_forbidden_epoch_token(custom_kind) {
                        return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                            component: comp.name.clone(),
                            reason: format!(
                                "custom kind `{custom_kind}` references forbidden token `{tok}`"
                            ),
                        });
                    }
                }
                IdempotencyComponentKind::DomainEntityId
                | IdempotencyComponentKind::OperationName
                | IdempotencyComponentKind::ClientNonce
                | IdempotencyComponentKind::TenantId
                | IdempotencyComponentKind::LogicalSequence => {}
            }

            if let Some(tok) = find_forbidden_epoch_token(&comp.name) {
                return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                    component: comp.name.clone(),
                    reason: format!("component name references forbidden token `{tok}`"),
                });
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
            return Err(PersistedCpsError::IdempotencyKeyEmbedsEpoch {
                component: "<arity>".to_owned(),
                reason: format!(
                    "expected {} component values, got {}",
                    schema.components.len(),
                    values.len()
                ),
            });
        }
        let mut parts = Vec::with_capacity(values.len());
        for (comp, val) in schema.components.iter().zip(values.iter()) {
            parts.push(format!("{}={}", comp.name, val));
        }
        Ok(Self {
            canonical_key: parts.join(":"),
        })
    }

    /// Returns the validated canonical key string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.canonical_key
    }
}

fn find_forbidden_epoch_token(ident: &str) -> Option<&'static str> {
    let normalized: String = ident
        .chars()
        .map(|c| {
            if c == '-' || c == '.' || c == '/' || c == ':' || c == ' ' {
                '_'
            } else {
                c.to_ascii_lowercase()
            }
        })
        .collect();

    FORBIDDEN_EPOCH_TOKENS
        .iter()
        .copied()
        .find(|&forbidden| normalized.contains(forbidden))
}

/// Schema description of a single tagged field inside a persisted CPS state.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FieldSchema {
    /// Permanent `#N` wire tag (`spec/07` §3.4).
    pub tag: u32,
    /// Human-readable field name (informational; wire identity is `tag`).
    pub name: String,
    /// Canonical type fingerprint (e.g. `"U64"`, `"Decimal<2>"`, `"Bytes"`).
    pub type_fingerprint: String,
    /// Optional deterministic default payload used for `AdditiveDefault` upgrades.
    pub default_bytes: Option<Vec<u8>>,
}

impl FieldSchema {
    /// Creates a required field with no default value.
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

    /// Creates an additive field carrying a deterministic default encoding.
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
    /// Permanent state discriminator tag.
    pub state_tag: u32,
    /// Human-readable state name.
    pub name: String,
    /// Active fields keyed by permanent `#N` wire tag.
    pub fields: BTreeMap<u32, FieldSchema>,
    /// Permanently tombstoned `#k: _` field tags that MUST NEVER be reused.
    pub tombstoned_tags: BTreeSet<u32>,
}

impl StateSchema {
    /// Creates a new [`StateSchema`] with no tombstones.
    #[must_use]
    pub fn new(state_tag: u32, name: impl Into<String>, fields: Vec<FieldSchema>) -> Self {
        let mut map = BTreeMap::new();
        for f in fields {
            map.insert(f.tag, f);
        }
        Self {
            state_tag,
            name: name.into(),
            fields: map,
            tombstoned_tags: BTreeSet::new(),
        }
    }

    /// Adds a permanently tombstoned field tag `#k: _`.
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

impl StateMachineSchema {
    /// Creates a new [`StateMachineSchema`].
    #[must_use]
    pub fn new(name: impl Into<String>, epoch_id: u64, states: Vec<StateSchema>) -> Self {
        let mut map = BTreeMap::new();
        for s in states {
            map.insert(s.state_tag, s);
        }
        Self {
            name: name.into(),
            epoch_id,
            states: map,
            tombstoned_states: BTreeSet::new(),
        }
    }

    /// Marks a state tag as permanently tombstoned.
    #[must_use]
    pub fn with_tombstoned_state(mut self, state_tag: u32) -> Self {
        self.tombstoned_states.insert(state_tag);
        self
    }

    /// Computes a deterministic 32-byte structural fingerprint of this state machine schema
    /// using the `GSP2-SM\0` domain-separation tag.
    #[must_use]
    pub fn fingerprint(&self) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(HashDomain::Gsp2Sm.dst());
        hasher.update_len_prefixed(self.name.as_bytes());
        hasher.update(&(self.states.len() as u64).to_le_bytes());
        for (state_tag, state) in &self.states {
            hasher.update(&state_tag.to_le_bytes());
            hasher.update(&(state.fields.len() as u64).to_le_bytes());
            for (tag, field) in &state.fields {
                hasher.update(&tag.to_le_bytes());
                hasher.update_len_prefixed(field.type_fingerprint.as_bytes());
                match &field.default_bytes {
                    Some(def) => {
                        hasher.update(&[1u8]);
                        hasher.update_len_prefixed(def);
                    }
                    None => hasher.update(&[0u8]),
                }
            }
            hasher.update(&(state.tombstoned_tags.len() as u64).to_le_bytes());
            for tomb in &state.tombstoned_tags {
                hasher.update(&tomb.to_le_bytes());
            }
        }
        hasher.update(&(self.tombstoned_states.len() as u64).to_le_bytes());
        for tomb_state in &self.tombstoned_states {
            hasher.update(&tomb_state.to_le_bytes());
        }
        hasher.finalize()
    }
}

/// Specific incompatibility forcing a verified `EpochLens<V1, V2>` or `Wasm-Det` blue-green drain.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EpochIncompatReason {
    /// A state present in v1 was removed in v2.
    StateRemoved { state_tag: u32 },
    /// A tombstoned state tag from v1 was illegally reused in v2.
    TombstonedStateReused { state_tag: u32 },
    /// An active field in v1 was removed in v2.
    FieldRemoved { state_tag: u32, field_tag: u32 },
    /// An active field changed its type fingerprint across epochs.
    FieldTypeChanged {
        state_tag: u32,
        field_tag: u32,
        v1_type: String,
        v2_type: String,
    },
    /// A new field was added to an existing v1 state without a deterministic default.
    AddedFieldMissingDefault { state_tag: u32, field_tag: u32 },
    /// A tombstoned `#k: _` field tag from v1 was illegally reused in v2.
    TombstonedFieldTagReused { state_tag: u32, field_tag: u32 },
}

/// Classification of live-upgrade compatibility between `v1` and `v2` state machines.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EpochCompatClass {
    /// Identical state and wire-field layout; zero-cost native resume.
    LayoutEquivalent,
    /// Backward-compatible additive evolution (new states or new fields with defaults).
    AdditiveDefault,
    /// Structural incompatibility requiring a verified `EpochLens<V1, V2>` or `Wasm-Det` blue-green drain.
    RequiresEpochLens { reasons: Vec<EpochIncompatReason> },
}

/// Concrete runtime upgrade execution strategy derived from [`EpochCompatClass`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum UpgradeStrategy {
    /// Resume existing `GSP2` frames directly on native `V2`.
    DirectNative,
    /// Resume existing `GSP2` frames on native `V2`, populating additive defaults.
    AdditiveDefaultLoad,
    /// Migrate `V1 -> V2` atomically via a verified `EpochLens<V1, V2>` CAS commit.
    VerifiedEpochLens,
    /// Cold-load `V1` `Wasm-Det` module to drain existing instances to terminal state while new instances run `V2`.
    WasmDetBlueGreenDrain,
}

/// Stateless classifier comparing `v1` and `v2` persisted CPS state machine schemas
/// (`spec/07_WIRE_PROTOCOLS_AND_ABI_SEAMS.md` §4).
#[derive(Debug, Clone, Copy, Default)]
pub struct EpochCompatClassifier;

impl EpochCompatClassifier {
    /// Classifies compatibility from `v1` to `v2`.
    #[must_use]
    pub fn classify(v1: &StateMachineSchema, v2: &StateMachineSchema) -> EpochCompatClass {
        let mut reasons = Vec::new();
        let mut has_additive_change = false;

        // Check tombstoned states from v1 are never resurrected in v2.
        for &tomb_state in &v1.tombstoned_states {
            if v2.states.contains_key(&tomb_state) {
                reasons.push(EpochIncompatReason::TombstonedStateReused {
                    state_tag: tomb_state,
                });
            }
        }

        // Check every state in v1 is preserved in v2.
        for (&state_tag, s1) in &v1.states {
            let Some(s2) = v2.states.get(&state_tag) else {
                reasons.push(EpochIncompatReason::StateRemoved { state_tag });
                continue;
            };

            // Check tombstoned field tags from v1 are never resurrected in v2.
            for &tomb_tag in &s1.tombstoned_tags {
                if s2.fields.contains_key(&tomb_tag) {
                    reasons.push(EpochIncompatReason::TombstonedFieldTagReused {
                        state_tag,
                        field_tag: tomb_tag,
                    });
                }
            }

            // Check every v1 field is preserved with matching type fingerprint.
            for (&field_tag, f1) in &s1.fields {
                let Some(f2) = s2.fields.get(&field_tag) else {
                    reasons.push(EpochIncompatReason::FieldRemoved {
                        state_tag,
                        field_tag,
                    });
                    continue;
                };
                if f1.type_fingerprint != f2.type_fingerprint {
                    reasons.push(EpochIncompatReason::FieldTypeChanged {
                        state_tag,
                        field_tag,
                        v1_type: f1.type_fingerprint.clone(),
                        v2_type: f2.type_fingerprint.clone(),
                    });
                }
            }

            // Check newly added fields in v2 for existing v1 states.
            for (&field_tag, f2) in &s2.fields {
                if !s1.fields.contains_key(&field_tag) {
                    if f2.default_bytes.is_some() {
                        has_additive_change = true;
                    } else {
                        reasons.push(EpochIncompatReason::AddedFieldMissingDefault {
                            state_tag,
                            field_tag,
                        });
                    }
                }
            }
        }

        // Check newly added states in v2.
        for &state_tag in v2.states.keys() {
            if !v1.states.contains_key(&state_tag) && !v1.tombstoned_states.contains(&state_tag) {
                has_additive_change = true;
            }
        }

        if !reasons.is_empty() {
            EpochCompatClass::RequiresEpochLens { reasons }
        } else if has_additive_change {
            EpochCompatClass::AdditiveDefault
        } else {
            EpochCompatClass::LayoutEquivalent
        }
    }

    /// Resolves the runtime upgrade strategy given a classification and whether a
    /// verified `EpochLens<V1, V2>` artifact is available.
    #[must_use]
    pub const fn select_strategy(
        class: &EpochCompatClass,
        has_verified_lens: bool,
    ) -> UpgradeStrategy {
        match class {
            EpochCompatClass::LayoutEquivalent => UpgradeStrategy::DirectNative,
            EpochCompatClass::AdditiveDefault => UpgradeStrategy::AdditiveDefaultLoad,
            EpochCompatClass::RequiresEpochLens { .. } => {
                if has_verified_lens {
                    UpgradeStrategy::VerifiedEpochLens
                } else {
                    UpgradeStrategy::WasmDetBlueGreenDrain
                }
            }
        }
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

    #[test]
    fn persisted_frame_deterministic_roundtrip_and_canonical_order() {
        let hash = sample_v1_schema().fingerprint();
        // Deliberately pass unsorted fields; encode must canonicalize to ascending tag order.
        let frame_unsorted = PersistedFrame::new(
            1,
            10,
            hash,
            0,
            vec![(20, vec![0xAA, 0xBB]), (2, vec![1, 2, 3, 4]), (7, vec![])],
        );
        let frame_sorted = PersistedFrame::new(
            1,
            10,
            hash,
            0,
            vec![(2, vec![1, 2, 3, 4]), (7, vec![]), (20, vec![0xAA, 0xBB])],
        );

        let enc_a = frame_unsorted.encode().expect("encode unsorted");
        let enc_b = frame_sorted.encode().expect("encode sorted");
        assert_eq!(enc_a, enc_b, "encoding must be bit-for-bit deterministic");

        let decoded = PersistedFrame::decode(&enc_a).expect("decode roundtrip");
        assert_eq!(decoded, frame_sorted);

        // Snapshot roundtrip.
        let snap = frame_sorted
            .to_gsp2_snapshot([0x42; 32])
            .expect("to gsp2 snapshot");
        let from_snap = PersistedFrame::from_gsp2_snapshot(&snap).expect("from gsp2 snapshot");
        assert_eq!(from_snap, frame_sorted);
    }

    #[test]
    fn persisted_frame_rejects_duplicate_tags_noncanonical_order_and_trailing_bytes() {
        let hash = [0x11; 32];
        let dup = PersistedFrame::new(1, 1, hash, 0, vec![(3, vec![1]), (3, vec![2])]);
        assert_eq!(
            dup.encode(),
            Err(PersistedCpsError::DuplicateFieldTag { tag: 3 })
        );

        // Craft non-canonical payload with tag 5 followed by tag 2.
        let mut raw_payload = Vec::new();
        raw_payload.extend_from_slice(&2u32.to_le_bytes());
        raw_payload.extend_from_slice(&5u32.to_le_bytes());
        raw_payload.extend_from_slice(&1u32.to_le_bytes());
        raw_payload.push(0xFF);
        raw_payload.extend_from_slice(&2u32.to_le_bytes());
        raw_payload.extend_from_slice(&1u32.to_le_bytes());
        raw_payload.push(0x00);
        assert_eq!(
            PersistedFrame::decode_payload(&raw_payload),
            Err(PersistedCpsError::NonCanonicalFieldOrder {
                prev_tag: 5,
                tag: 2,
            })
        );

        // Trailing bytes rejected.
        let valid = PersistedFrame::new(1, 1, hash, 0, vec![(1, vec![9])]);
        let mut bytes = valid.encode().expect("encode");
        bytes.push(0x00);
        assert!(matches!(
            PersistedFrame::decode(&bytes),
            Err(PersistedCpsError::Wire(WireError::TrailingBytes { .. }))
        ));
    }

    #[test]
    fn fence_token_monotonicity_and_cas_commits() {
        let hash = [0x22; 32];
        let f1 = PersistedFrame::new(1, 100, hash, 0, vec![]);
        let f2 = PersistedFrame::new(1, 101, hash, 1, vec![]);
        let f_stale = PersistedFrame::new(1, 100, hash, 1, vec![]);
        let f_older = PersistedFrame::new(1, 99, hash, 1, vec![]);
        let f_epoch_regress = PersistedFrame::new(0, 102, hash, 1, vec![]);

        assert!(f1.validate_advance(&f2).is_ok());
        assert_eq!(
            f1.validate_advance(&f_stale),
            Err(PersistedCpsError::StaleFenceToken {
                previous: 100,
                observed: 100,
            })
        );
        assert_eq!(
            f1.validate_advance(&f_older),
            Err(PersistedCpsError::StaleFenceToken {
                previous: 100,
                observed: 99,
            })
        );
        assert_eq!(
            f1.validate_advance(&f_epoch_regress),
            Err(PersistedCpsError::EpochRegression {
                previous: 1,
                observed: 0,
            })
        );

        let mut auth = FenceTokenAuthority::new(1, 100);
        assert!(auth.commit_cas(1, 100, &f2).is_ok());
        assert_eq!(auth.current_fence(), 101);

        // Replaying old CAS precondition fails closed.
        let f3 = PersistedFrame::new(2, 102, hash, 1, vec![]);
        assert!(matches!(
            auth.commit_cas(1, 100, &f3),
            Err(PersistedCpsError::CasMismatch { .. })
        ));
        // Valid epoch bump + strictly greater fence succeeds.
        assert!(auth.commit_cas(1, 101, &f3).is_ok());
        assert_eq!(auth.current_epoch(), 2);
        assert_eq!(auth.current_fence(), 102);
    }

    #[test]
    fn idempotency_key_hygiene_rejects_code_epoch_and_build_version() {
        let valid_schema = IdempotencyKeySchema::new(vec![
            IdempotencyKeyComponent::new("tenant_id", IdempotencyComponentKind::TenantId),
            IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
            IdempotencyKeyComponent::new("client_nonce", IdempotencyComponentKind::ClientNonce),
        ]);
        let key = IdempotencyKey::build(&valid_schema, &["t1", "ord-42", "n-99"])
            .expect("valid idempotency key");
        assert_eq!(key.as_str(), "tenant_id=t1:order_id=ord-42:client_nonce=n-99");

        // Reject explicit CodeEpoch kind.
        let bad_kind = IdempotencyKeySchema::new(vec![
            IdempotencyKeyComponent::new("order_id", IdempotencyComponentKind::DomainEntityId),
            IdempotencyKeyComponent::new("v", IdempotencyComponentKind::CodeEpoch),
        ]);
        let err = IdempotencyKey::validate_schema(&bad_kind).unwrap_err();
        assert_eq!(err.diag_code(), Some(DiagCode::EUpgIdempotencyEpoch));

        // Reject BuildVersion kind.
        let bad_build = IdempotencyKeySchema::new(vec![IdempotencyKeyComponent::new(
            "ver",
            IdempotencyComponentKind::BuildVersion,
        )]);
        assert_eq!(
            IdempotencyKey::validate_schema(&bad_build)
                .unwrap_err()
                .diag_code(),
            Some(DiagCode::EUpgIdempotencyEpoch)
        );

        // Reject dataflow taint even with benign name/kind.
        let tainted = IdempotencyKeySchema::new(vec![IdempotencyKeyComponent::new(
            "order_id",
            IdempotencyComponentKind::DomainEntityId,
        )
        .with_epoch_taint(true)]);
        assert_eq!(
            IdempotencyKey::validate_schema(&tainted)
                .unwrap_err()
                .diag_code(),
            Some(DiagCode::EUpgIdempotencyEpoch)
        );

        // Reject forbidden naming patterns referencing epoch/build version.
        for bad_name in ["code_epoch", "build-version", "release_version", "git_sha"] {
            let schema = IdempotencyKeySchema::new(vec![IdempotencyKeyComponent::new(
                bad_name,
                IdempotencyComponentKind::Custom("tag".to_owned()),
            )]);
            assert_eq!(
                IdempotencyKey::validate_schema(&schema)
                    .unwrap_err()
                    .diag_code(),
                Some(DiagCode::EUpgIdempotencyEpoch),
                "expected rejection for `{bad_name}`"
            );
        }
    }

    #[test]
    fn epoch_compat_classifier_all_three_classes() {
        let v1 = sample_v1_schema();

        // 1. LayoutEquivalent (identical states & wire fields, even if epoch_id bumps).
        let mut v2_equiv = v1.clone();
        v2_equiv.epoch_id = 2;
        let class_equiv = EpochCompatClassifier::classify(&v1, &v2_equiv);
        assert_eq!(class_equiv, EpochCompatClass::LayoutEquivalent);
        assert_eq!(
            EpochCompatClassifier::select_strategy(&class_equiv, false),
            UpgradeStrategy::DirectNative
        );

        // 2. AdditiveDefault (new field with default + new state).
        let mut v2_add = v1.clone();
        v2_add.epoch_id = 2;
        v2_add
            .states
            .get_mut(&0)
            .expect("state 0")
            .fields
            .insert(3, FieldSchema::with_default(3, "currency", "Str", b"USD".to_vec()));
        v2_add
            .states
            .insert(2, StateSchema::new(2, "Refunded", vec![]));
        let class_add = EpochCompatClassifier::classify(&v1, &v2_add);
        assert_eq!(class_add, EpochCompatClass::AdditiveDefault);
        assert_eq!(
            EpochCompatClassifier::select_strategy(&class_add, false),
            UpgradeStrategy::AdditiveDefaultLoad
        );

        // 3a. RequiresEpochLens: field type change + missing default on added field + tombstone reuse.
        let mut v2_break = v1.clone();
        v2_break.epoch_id = 2;
        let s0 = v2_break.states.get_mut(&0).expect("state 0");
        s0.fields.get_mut(&2).expect("field 2").type_fingerprint = "Decimal<2>".to_owned();
        s0.fields
            .insert(4, FieldSchema::required(4, "risk_score", "U32"));
        s0.fields
            .insert(99, FieldSchema::with_default(99, "reused", "U8", vec![0]));
        let class_break = EpochCompatClassifier::classify(&v1, &v2_break);
        match &class_break {
            EpochCompatClass::RequiresEpochLens { reasons } => {
                assert!(reasons.contains(&EpochIncompatReason::FieldTypeChanged {
                    state_tag: 0,
                    field_tag: 2,
                    v1_type: "U64".to_owned(),
                    v2_type: "Decimal<2>".to_owned(),
                }));
                assert!(reasons.contains(&EpochIncompatReason::AddedFieldMissingDefault {
                    state_tag: 0,
                    field_tag: 4,
                }));
                assert!(reasons.contains(&EpochIncompatReason::TombstonedFieldTagReused {
                    state_tag: 0,
                    field_tag: 99,
                }));
            }
            other => panic!("expected RequiresEpochLens, got {other:?}"),
        }
        assert_eq!(
            EpochCompatClassifier::select_strategy(&class_break, true),
            UpgradeStrategy::VerifiedEpochLens
        );
        assert_eq!(
            EpochCompatClassifier::select_strategy(&class_break, false),
            UpgradeStrategy::WasmDetBlueGreenDrain
        );

        // 3b. RequiresEpochLens: removed state or resurrected tombstoned state.
        let mut v2_removed = v1.clone();
        v2_removed.states.remove(&1);
        v2_removed
            .states
            .insert(9, StateSchema::new(9, "Resurrected", vec![]));
        let class_removed = EpochCompatClassifier::classify(&v1, &v2_removed);
        match class_removed {
            EpochCompatClass::RequiresEpochLens { reasons } => {
                assert!(reasons.contains(&EpochIncompatReason::StateRemoved { state_tag: 1 }));
                assert!(
                    reasons.contains(&EpochIncompatReason::TombstonedStateReused { state_tag: 9 })
                );
            }
            other => panic!("expected RequiresEpochLens, got {other:?}"),
        }
    }
}
