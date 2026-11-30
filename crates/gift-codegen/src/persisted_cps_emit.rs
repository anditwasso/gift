//! Zero-Cost `PersistedCps` Resumable State-Machine & Axiom A2 Cross-Epoch
//! Checkpoint Emitter for `GPQ-SSA` (`gift-ir`).
//!
//! Analyzes suspension points (`OpCode::EffPerform`, `OpCode::EpochBarrier`,
//! and effectful/async `OpCode::Call` ports) in an [`UpqFunctionArena`],
//! computes the minimal live-across-yield variable frame using
//! [`gift_ir::liveness_layout::compute_liveness_and_last_uses`], and emits
//! zero-heap, `#![no_std]`-compatible Rust 2024 resumable state machines with
//! zero-padding `#[repr(C)]` state layout, `GFCPS1\0\0` + IEEE CRC-32 codec,
//! Axiom A2 `migrate_epoch_v1_to_v2`, and fail-closed `step` driver.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::liveness_layout::compute_liveness_and_last_uses;
use gift_ir::module::{TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT};
use gift_ir::upq::{
    BlockId, NodeFlags, NodeId, OpCode, TypeId, UpqFunctionArena, UpqNode,
};

/// Canonical 8-byte wire magic for `PersistedCps` checkpoints (`GFCPS1\0\0`).
pub const CPS_CHECKPOINT_MAGIC: [u8; 8] = *b"GFCPS1\0\0";
/// Fixed checkpoint wire header size in bytes (`8B magic + 8B schema + 8B epoch + 4B pc = 28B`).
pub const CPS_HEADER_BYTES: usize = 28;
/// Trailing IEEE CRC-32 integrity tag size in bytes.
pub const CPS_CHECKSUM_BYTES: usize = 4;
/// Initial `pc_state` representing function entry before the first suspension.
pub const CPS_STATE_ENTRY: u32 = 0;
/// Terminal `pc_state` representing a completed state machine.
pub const CPS_STATE_COMPLETED: u32 = u32::MAX;

const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

const SHARED_PRELUDE_SRC: &str = "\
/// Fail-closed error taxonomy for checkpoint codec and Axiom A2 migration.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum CpsCodecError {
    /// Output or input buffer was shorter than required.
    BufferTooSmall { required: usize, provided: usize },
    /// Checkpoint magic did not match `b\"GFCPS1\\0\\0\"`.
    InvalidMagic,
    /// Wire schema epoch tag did not match `CPS_SCHEMA_EPOCH`.
    SchemaEpochMismatch { expected: u64, found: u64 },
    /// Trailing IEEE CRC-32 integrity check failed.
    ChecksumMismatch { expected: u32, found: u32 },
    /// Boolean wire byte was outside `0..=1`.
    InvalidBoolEncoding { field_index: u32, raw: u8 },
    /// `pc_state` was not a valid entry, suspension, or terminal state.
    InvalidPcState { pc_state: u32 },
    /// Axiom A2 requires strictly monotonic `target_epoch > from_epoch`.
    InvalidEpochTransition { from_epoch: u64, target_epoch: u64 },
}

/// Deterministic outcome returned by `step`.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum CpsStepOutcome {
    /// Suspended at `state_id` with outgoing `payload`.
    Yielded { state_id: u32, payload: i64 },
    /// Completed cleanly with final return value.
    Completed(i64),
    /// Fail-closed fault code (1 = polled after completion, 2 = invalid state).
    Faulted(u8),
}

/// Deterministic IEEE 802.3 CRC-32 (`0xEDB8_8320`) with zero heap allocation.
#[must_use]
pub const fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut i: usize = 0;
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut bit: u8 = 0;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            bit += 1;
        }
        i += 1;
    }
    !crc
}

";

const ENCODE_HEADER_SRC: &str = "\
    /// Deterministically encodes this CPS state into `out` with `GFCPS1\\0\\0` magic,
    /// schema epoch tag, and trailing IEEE CRC-32 checksum.
    pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError> {
        if out.len() < CPS_CHECKPOINT_WIRE_SIZE {
            return Err(CpsCodecError::BufferTooSmall {
                required: CPS_CHECKPOINT_WIRE_SIZE,
                provided: out.len(),
            });
        }
        if !Self::is_valid_pc_state(self.pc_state) {
            return Err(CpsCodecError::InvalidPcState { pc_state: self.pc_state });
        }
        out[0..8].copy_from_slice(&CPS_CHECKPOINT_MAGIC);
        out[8..16].copy_from_slice(&CPS_SCHEMA_EPOCH.to_le_bytes());
        out[16..24].copy_from_slice(&self.epoch.to_le_bytes());
        out[24..28].copy_from_slice(&self.pc_state.to_le_bytes());
";

const MIGRATE_HEADER_SRC: &str = "\
    /// Axiom A2 deterministic cross-epoch migration lens (`v1 -> v2`).
    pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError> {
        if target_epoch <= old.epoch {
            return Err(CpsCodecError::InvalidEpochTransition {
                from_epoch: old.epoch,
                target_epoch,
            });
        }
        if !Self::is_valid_pc_state(old.pc_state) {
            return Err(CpsCodecError::InvalidPcState { pc_state: old.pc_state });
        }
";

/// Classification of a GPQ-SSA suspension point requiring a resumable CPS state.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SuspensionKind {
    /// Algebraic effect invocation (`OpCode::EffPerform`).
    EffectPerform,
    /// Cross-epoch synchronization / Axiom A2 checkpoint barrier (`OpCode::EpochBarrier`).
    EpochBarrier,
    /// Call (`OpCode::Call`) targeting an async or effectful port symbol.
    EffectfulCall {
        /// Target callee symbol identifier from `UpqNode::a`.
        target_sym: u32,
    },
}

impl SuspensionKind {
    /// Returns a concise static label for emitted state-machine comments.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EffectPerform => "EffPerform",
            Self::EpochBarrier => "EpochBarrier",
            Self::EffectfulCall { .. } => "EffectfulCall",
        }
    }
}

/// Zero-heap `#![no_std]` scalar field representation stored in `<FnName>CpsState`.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum CpsFieldType {
    /// Signed 64-bit integer (`i64`, size 8, align 8).
    I64,
    /// Unsigned 64-bit integer or interned symbol handle (`u64`, size 8, align 8).
    U64,
    /// IEEE-754 64-bit float (`f64`, size 8, align 8).
    F64,
    /// Unsigned 32-bit integer (`u32`, size 4, align 4).
    U32,
    /// Unsigned 16-bit integer (`u16`, size 2, align 2).
    U16,
    /// Boolean (`bool`, size 1, align 1, encoded as `0u8`/`1u8` on wire).
    Bool,
}

impl CpsFieldType {
    const fn spec(self) -> (u32, &'static str, &'static str) {
        match self {
            Self::I64 => (8, "i64", "0i64"),
            Self::U64 => (8, "u64", "0u64"),
            Self::F64 => (8, "f64", "0.0f64"),
            Self::U32 => (4, "u32", "0u32"),
            Self::U16 => (2, "u16", "0u16"),
            Self::Bool => (1, "bool", "false"),
        }
    }
    /// Returns the natural byte size of this scalar field.
    #[must_use] pub const fn size_bytes(self) -> u32 { self.spec().0 }
    /// Returns the natural alignment requirement in bytes.
    #[must_use] pub const fn align_bytes(self) -> u32 { self.spec().0 }
    /// Returns the Rust primitive type name emitted in the state struct.
    #[must_use] pub const fn rust_type_name(self) -> &'static str { self.spec().1 }
    /// Returns the zero/default literal for `const fn new`.
    #[must_use] pub const fn zero_literal(self) -> &'static str { self.spec().2 }
}

/// Metadata for a single discovered suspension point in an [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SuspensionPoint {
    /// Deterministic 1-based CPS state identifier (`1..=N`).
    pub state_id: u32,
    /// Owning basic block identifier.
    pub block_id: BlockId,
    /// Suspension instruction node identifier.
    pub node_id: NodeId,
    /// Kind of suspension point.
    pub kind: SuspensionKind,
    /// Exact set of SSA value node IDs live across this suspension point.
    pub live_across: BTreeSet<u32>,
    /// Primary operand node used as the yield payload, if present.
    pub payload_operand: Option<NodeId>,
}

/// A single live-across-yield field placed in `<FnName>CpsState`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FrameField {
    /// Originating SSA value node identifier.
    pub node_id: NodeId,
    /// Deterministic Rust struct field name (`v_<node_id>`).
    pub field_name: String,
    /// Emitted scalar type.
    pub ty: CpsFieldType,
    /// Exact byte offset inside the `#[repr(C)]` state struct.
    pub byte_offset: u32,
    /// Field size in bytes.
    pub size_bytes: u32,
    /// Field natural alignment in bytes.
    pub align_bytes: u32,
}

/// Minimal live-across-yield variable frame and zero-padding `#[repr(C)]` layout.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct LiveAcrossYieldFrame {
    /// Ordered suspension points discovered in the function arena.
    pub suspension_points: Vec<SuspensionPoint>,
    /// Minimal live-across-yield fields sorted natural-alignment descending, size descending, `node_id` ascending.
    pub live_fields: Vec<FrameField>,
    /// Total non-unit value-producing SSA nodes in the function.
    pub total_value_nodes: usize,
    /// Count of local value-producing SSA nodes elided because they never cross a yield.
    pub elided_local_count: usize,
    /// Total `#[repr(C)]` struct size in bytes.
    pub struct_size_bytes: u32,
    /// Overall `#[repr(C)]` struct alignment in bytes (always `8`).
    pub struct_align_bytes: u32,
    /// Internal padding bytes between consecutive fields (always `0`).
    pub internal_padding_bytes: u32,
    /// Explicit zeroed tail padding bytes (`0..=7`).
    pub explicit_tail_pad_bytes: u32,
    /// Exact serialized checkpoint wire size in bytes.
    pub wire_size_bytes: usize,
    /// Whether backward liveness fixed-point iteration converged.
    pub liveness_converged: bool,
}

/// Configuration for `PersistedCps` analysis and Rust 2024 code emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CpsEmitConfig {
    /// Logical function name (converted to PascalCase for `<FnName>CpsState`).
    pub fn_name: String,
    /// Schema epoch tag embedded in the checkpoint wire header (`GFCPS1\0\0`).
    pub schema_epoch: u64,
    /// Callee symbol IDs (`OpCode::Call`'s `node.a`) classified as async/effectful ports.
    pub effectful_call_targets: BTreeSet<u32>,
    /// Optional custom [`TypeId`] to [`CpsFieldType`] overrides.
    pub type_overrides: BTreeMap<TypeId, CpsFieldType>,
    /// Whether to emit `#![no_std]` at the top of the generated Rust module.
    pub emit_no_std_attr: bool,
}

impl CpsEmitConfig {
    /// Creates a default configuration for `fn_name` at `schema_epoch`.
    #[must_use]
    pub fn new(fn_name: impl Into<String>, schema_epoch: u64) -> Self {
        Self {
            fn_name: fn_name.into(),
            schema_epoch,
            effectful_call_targets: BTreeSet::new(),
            type_overrides: BTreeMap::new(),
            emit_no_std_attr: true,
        }
    }
}

/// Complete output of the `PersistedCps` emitter.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct PersistedCpsArtifact {
    /// Emitted `#[repr(C)]` state struct identifier (`<FnName>CpsState`).
    pub struct_name: String,
    /// Analyzed minimal live-across-yield frame and layout metrics.
    pub frame: LiveAcrossYieldFrame,
    /// Generated `#![no_std]`-compatible Rust 2024 source code.
    pub rust_source: String,
    /// Canonical integrity checksum specification string.
    pub wire_checksum_spec: &'static str,
}

/// Errors returned fail-closed by `PersistedCps` analysis or emission.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum PersistedCpsEmitError {
    /// Provided function name was empty or contained no identifier characters.
    EmptyFunctionName,
    /// Target [`UpqFunctionArena`] contained zero basic blocks or zero nodes.
    EmptyArena,
    /// Backward liveness analysis did not converge within its deterministic bound.
    LivenessDidNotConverge,
}

/// Computes standard IEEE 802.3 CRC-32 (reflected polynomial `0xEDB8_8320`).
#[must_use]
pub const fn crc32_ieee(bytes: &[u8]) -> u32 {
    let (mut crc, mut i) = (0xFFFF_FFFFu32, 0usize);
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut bit = 0u8;
        while bit < 8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
            bit += 1;
        }
        i += 1;
    }
    !crc
}

/// Converts an arbitrary function name into a deterministic PascalCase Rust
/// identifier safe under Rust 2024 keywords.
#[must_use]
pub fn sanitize_pascal_ident(raw: &str) -> String {
    let (mut out, mut cap) = (String::new(), true);
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() && ch.is_ascii_digit() { out.push('F'); }
            out.push(if cap { ch.to_ascii_uppercase() } else { ch });
            cap = false;
        } else {
            cap = true;
        }
    }
    if !out.is_empty() && RUST_2024_KEYWORDS.contains(&out.to_ascii_lowercase().as_str()) {
        out.push_str("Fn");
    }
    out
}

/// Verifies that all `()`, `[]`, and `{}` delimiters in `source` are strictly
/// balanced, skipping Rust strings, char literals, line comments, and nested block comments.
#[must_use]
pub fn check_balanced_delimiters(source: &str) -> bool {
    let bytes = source.as_bytes();
    let (len, mut i, mut block_depth) = (bytes.len(), 0usize, 0usize);
    let mut stack: Vec<u8> = Vec::new();
    while i < len {
        let next = bytes.get(i + 1).copied();
        if block_depth > 0 {
            match (bytes[i], next) {
                (b'/', Some(b'*')) => { block_depth += 1; i += 2; }
                (b'*', Some(b'/')) => { block_depth -= 1; i += 2; }
                _ => i += 1,
            }
            continue;
        }
        match (bytes[i], next) {
            (b'/', Some(b'/')) => {
                i += 2;
                while i < len && bytes[i] != b'\n' { i += 1; }
                continue;
            }
            (b'/', Some(b'*')) => { block_depth = 1; i += 2; continue; }
            (b'"', _) => {
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' { i += 2; continue; }
                    let done = bytes[i] == b'"';
                    i += 1;
                    if done { break; }
                }
                continue;
            }
            (b'\'', _) => {
                i += if next == Some(b'\\') && bytes.get(i + 3) == Some(&b'\'') { 4 }
                    else if next.is_some_and(|b| b != b'\'') && bytes.get(i + 2) == Some(&b'\'') { 3 }
                    else { 1 };
                continue;
            }
            _ => {}
        }
        match bytes[i] {
            b'(' | b'[' | b'{' => stack.push(bytes[i]),
            b')' | b']' | b'}' => {
                let open = match bytes[i] { b')' => b'(', b']' => b'[', _ => b'{' };
                if stack.pop() != Some(open) { return false; }
            }
            _ => {}
        }
        i += 1;
    }
    block_depth == 0 && stack.is_empty()
}

fn visit_non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    if node.opcode() == Some(OpCode::Phi) { return; }
    let mut ops = Vec::new();
    gift_ir::unified_kernel::node_operand_ids(arena, node, &mut ops);
    let num_nodes = arena.nodes.len();
    for nid in ops {
        if (nid as usize) < num_nodes { visit(nid); }
    }
}

#[must_use]
const fn op_produces_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop | OpCode::Jump | OpCode::Branch | OpCode::Switch | OpCode::Return
            | OpCode::TailCall | OpCode::Trap | OpCode::Unreachable | OpCode::ConstUnit
            | OpCode::Store | OpCode::EndLoan | OpCode::Drop | OpCode::MemCopy
            | OpCode::Fence | OpCode::EffAbort | OpCode::EvidencePush | OpCode::EvidencePop
            | OpCode::EpochBarrier | OpCode::Assert | OpCode::Assume | OpCode::CostTick
            | OpCode::PotentialShift | OpCode::VecStore
    )
}

#[must_use]
fn classify_suspension(node: &UpqNode, config: &CpsEmitConfig) -> Option<SuspensionKind> {
    match node.opcode()? {
        OpCode::EffPerform => Some(SuspensionKind::EffectPerform),
        OpCode::EpochBarrier => Some(SuspensionKind::EpochBarrier),
        OpCode::Call
            if (node.flags & NodeFlags::IS_PURE) == 0
                && config.effectful_call_targets.contains(&node.a) =>
        {
            Some(SuspensionKind::EffectfulCall { target_sym: node.a })
        }
        _ => None,
    }
}

#[must_use]
fn node_field_type(arena: &UpqFunctionArena, id: NodeId, config: &CpsEmitConfig) -> Option<CpsFieldType> {
    let ty = arena.node_type(id).unwrap_or(TY_I64);
    if let Some(&override_ty) = config.type_overrides.get(&ty) {
        return Some(override_ty);
    }
    match ty {
        t if t == TY_UNIT => None,
        t if t == TY_BOOL => Some(CpsFieldType::Bool),
        t if t == TY_I64 => Some(CpsFieldType::I64),
        t if t == TY_U64 || t == TY_STR => Some(CpsFieldType::U64),
        t if t == TY_F64 => Some(CpsFieldType::F64),
        _ => Some(CpsFieldType::I64),
    }
}

#[must_use]
fn primary_payload_operand(arena: &UpqFunctionArena, node: &UpqNode) -> Option<NodeId> {
    let mut first = None;
    visit_non_phi_operands(arena, node, |raw| {
        if first.is_none() { first = Some(NodeId(raw)); }
    });
    first
}

#[must_use]
const fn align_up(offset: u32, align: u32) -> u32 {
    let mask = align.saturating_sub(1);
    offset.saturating_add(mask) & !mask
}

/// Analyzes suspension points in `arena` and computes the minimal
/// [`LiveAcrossYieldFrame`] using [`compute_liveness_and_last_uses`].
///
/// # Errors
///
/// Returns [`PersistedCpsEmitError::EmptyArena`] if `arena` has no blocks or
/// nodes, or [`PersistedCpsEmitError::LivenessDidNotConverge`] if liveness
/// fixed-point iteration failed to converge.
pub fn analyze_live_across_yield(
    arena: &UpqFunctionArena,
    config: &CpsEmitConfig,
) -> Result<LiveAcrossYieldFrame, PersistedCpsEmitError> {
    if arena.block_count() == 0 || arena.nodes.is_empty() {
        return Err(PersistedCpsEmitError::EmptyArena);
    }
    let liveness = compute_liveness_and_last_uses(arena);
    if !liveness.converged {
        return Err(PersistedCpsEmitError::LivenessDidNotConverge);
    }

    let num_nodes = arena.nodes.len();
    let total_value_nodes = arena
        .nodes
        .iter()
        .enumerate()
        .filter(|&(idx, node)| {
            (node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0
                && node.opcode().is_some_and(op_produces_value)
                && u32::try_from(idx).ok().is_some_and(|raw| node_field_type(arena, NodeId(raw), config).is_some())
        })
        .count();

    let mut raw_suspensions = Vec::new();
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let (Ok(block_raw), start) = (u32::try_from(b_idx), span.node_start as usize) else { continue };
        let Some(end) = start.checked_add(span.node_len as usize).filter(|&e| e <= num_nodes) else { continue };

        let mut live_after = liveness.live_out.get(b_idx).cloned().unwrap_or_default();
        let mut block_susp = Vec::new();
        for pos in (start..end).rev() {
            let node = &arena.nodes[pos];
            let Some(op) = ((node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0)
                .then(|| node.opcode())
                .flatten()
                .filter(|&op| op != OpCode::Nop)
            else { continue };
            let Ok(node_raw) = u32::try_from(pos) else { continue };

            if let Some(kind) = classify_suspension(node, config) {
                let live_across: BTreeSet<u32> = live_after
                    .iter()
                    .copied()
                    .filter(|&v| v != node_raw && node_field_type(arena, NodeId(v), config).is_some())
                    .collect();
                block_susp.push((BlockId(block_raw), NodeId(node_raw), kind, live_across, primary_payload_operand(arena, node)));
            }
            live_after.remove(&node_raw);
            if op != OpCode::Phi {
                visit_non_phi_operands(arena, node, |operand| { live_after.insert(operand); });
            }
        }
        block_susp.reverse();
        raw_suspensions.extend(block_susp);
    }

    let mut suspension_points = Vec::with_capacity(raw_suspensions.len());
    let mut union_live = BTreeSet::new();
    for (idx, (block_id, node_id, kind, live_across, payload_operand)) in raw_suspensions.into_iter().enumerate() {
        union_live.extend(live_across.iter().copied());
        suspension_points.push(SuspensionPoint {
            state_id: u32::try_from(idx + 1).unwrap_or(u32::MAX - 1),
            block_id,
            node_id,
            kind,
            live_across,
            payload_operand,
        });
    }

    let mut unsorted: Vec<(NodeId, CpsFieldType)> = union_live
        .into_iter()
        .filter_map(|raw| node_field_type(arena, NodeId(raw), config).map(|ty| (NodeId(raw), ty)))
        .collect();
    unsorted.sort_by(|(id_a, ty_a), (id_b, ty_b)| {
        ty_b.align_bytes()
            .cmp(&ty_a.align_bytes())
            .then_with(|| ty_b.size_bytes().cmp(&ty_a.size_bytes()))
            .then_with(|| id_a.cmp(id_b))
    });

    // Place `epoch: u64` [0..8), 8B fields, `pc_state: u32`, <8B fields, and explicit zeroed `_pad`.
    let (mut offset, mut internal_padding_bytes) = (8u32, 0u32);
    let mut place = |align: u32, size: u32| -> u32 {
        let aligned = align_up(offset, align);
        internal_padding_bytes = internal_padding_bytes.saturating_add(aligned - offset);
        offset = aligned.saturating_add(size);
        aligned
    };
    let mut live_fields = Vec::with_capacity(unsorted.len());
    let mut pc_placed = false;
    for (node_id, ty) in unsorted {
        let (align, size) = (ty.align_bytes(), ty.size_bytes());
        if !pc_placed && align < 8 {
            place(4, 4);
            pc_placed = true;
        }
        let byte_offset = place(align, size);
        live_fields.push(FrameField {
            node_id,
            field_name: format!("v_{}", node_id.raw()),
            ty,
            byte_offset,
            size_bytes: size,
            align_bytes: align,
        });
    }
    if !pc_placed { place(4, 4); }

    let struct_align_bytes = 8u32;
    let rem = offset & (struct_align_bytes - 1);
    let explicit_tail_pad_bytes = if rem == 0 { 0 } else { struct_align_bytes - rem };
    let payload_wire_bytes: usize = live_fields.iter().map(|f| f.size_bytes as usize).sum();

    Ok(LiveAcrossYieldFrame {
        suspension_points,
        elided_local_count: total_value_nodes.saturating_sub(live_fields.len()),
        live_fields,
        total_value_nodes,
        struct_size_bytes: offset.saturating_add(explicit_tail_pad_bytes),
        struct_align_bytes,
        internal_padding_bytes,
        explicit_tail_pad_bytes,
        wire_size_bytes: CPS_HEADER_BYTES + payload_wire_bytes + CPS_CHECKSUM_BYTES,
        liveness_converged: true,
    })
}

/// Emits a complete, zero-heap, `#![no_std]`-compatible Rust 2024 `PersistedCps`
/// resumable state machine and Axiom A2 cross-epoch checkpoint module for `arena`.
///
/// # Errors
///
/// Returns [`PersistedCpsEmitError`] if `config.fn_name` produces an empty
/// identifier, `arena` is empty, or liveness analysis does not converge.
pub fn emit_persisted_cps_rust(
    arena: &UpqFunctionArena,
    config: &CpsEmitConfig,
) -> Result<PersistedCpsArtifact, PersistedCpsEmitError> {
    let pascal = sanitize_pascal_ident(&config.fn_name);
    if pascal.is_empty() {
        return Err(PersistedCpsEmitError::EmptyFunctionName);
    }
    let frame = analyze_live_across_yield(arena, config)?;
    let struct_name = format!("{pascal}CpsState");
    let has_f64 = frame.live_fields.iter().any(|f| f.ty == CpsFieldType::F64);

    let mut out = String::with_capacity(4096);
    if config.emit_no_std_attr {
        out.push_str("#![no_std]\n");
    }
    let _ = write!(
        out,
        "#![forbid(unsafe_code)]\n\
         //! Auto-generated zero-cost `PersistedCps` state machine for `{}`.\n\
         //! Suspension points: {}, live-across-yield fields: {}, elided locals: {}, internal padding: {}B.\n\n\
         /// Canonical 8-byte `PersistedCps` wire magic (`GFCPS1\\0\\0`).\n\
         pub const CPS_CHECKPOINT_MAGIC: [u8; 8] = *b\"GFCPS1\\0\\0\";\n\
         /// Schema epoch tag for Axiom A2 compatibility.\n\
         pub const CPS_SCHEMA_EPOCH: u64 = {};\n\
         /// Fixed serialized checkpoint size in bytes.\n\
         pub const CPS_CHECKPOINT_WIRE_SIZE: usize = {};\n\n",
        config.fn_name, frame.suspension_points.len(), frame.live_fields.len(),
        frame.elided_local_count, frame.internal_padding_bytes, config.schema_epoch,
        frame.wire_size_bytes,
    );
    out.push_str(SHARED_PRELUDE_SRC);
    emit_state_struct(&mut out, &struct_name, &frame, has_f64);
    emit_state_impl(&mut out, &struct_name, &frame);

    Ok(PersistedCpsArtifact {
        struct_name,
        frame,
        rust_source: out,
        wire_checksum_spec: "CRC32-IEEE-0xEDB88320",
    })
}

fn visit_frame_layout(
    out: &mut String,
    frame: &LiveAcrossYieldFrame,
    mut on_pc: impl FnMut(&mut String),
    mut on_field: impl FnMut(&mut String, &FrameField),
) {
    let mut pc_placed = false;
    for field in &frame.live_fields {
        if !pc_placed && field.align_bytes < 8 {
            on_pc(out);
            pc_placed = true;
        }
        on_field(out, field);
    }
    if !pc_placed { on_pc(out); }
}

#[derive(Copy, Clone)]
enum StructInitMode { Zero, Bind, CopyOld }

fn emit_struct_init(out: &mut String, frame: &LiveAcrossYieldFrame, mode: StructInitMode) {
    let (open, epoch_line, pc_line, close) = match mode {
        StructInitMode::Zero => ("Self {", "epoch,", "pc_state: Self::STATE_ENTRY,", "}"),
        StructInitMode::Bind => ("Ok(Self {", "epoch,", "pc_state,", "})"),
        StructInitMode::CopyOld => ("Ok(Self {", "epoch: target_epoch,", "pc_state: old.pc_state,", "})"),
    };
    let _ = write!(out, "        {open}\n            {epoch_line}\n");
    visit_frame_layout(
        out,
        frame,
        |o| { let _ = writeln!(o, "            {pc_line}"); },
        |o, f| {
            let n = &f.field_name;
            let _ = match mode {
                StructInitMode::Zero => writeln!(o, "            {n}: {},", f.ty.zero_literal()),
                StructInitMode::Bind => writeln!(o, "            {n},"),
                StructInitMode::CopyOld => writeln!(o, "            {n}: old.{n},"),
            };
        },
    );
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(out, "            _pad: [0u8; {}],", frame.explicit_tail_pad_bytes);
    }
    let _ = writeln!(out, "        {close}");
}

fn emit_state_struct(out: &mut String, struct_name: &str, frame: &LiveAcrossYieldFrame, has_f64: bool) {
    let derive_line = if has_f64 {
        "#[derive(Debug, Copy, Clone, PartialEq)]"
    } else {
        "#[derive(Debug, Copy, Clone, Eq, PartialEq)]"
    };
    let _ = write!(
        out,
        "/// Zero-padding `#[repr(C)]` resumable CPS state frame (natural-alignment descending).\n\
         #[repr(C)]\n\
         {derive_line}\n\
         pub struct {struct_name} {{\n\
         \x20   /// Active execution epoch (Axiom A2 monotonic tag).\n\
         \x20   pub epoch: u64,\n"
    );
    visit_frame_layout(
        out,
        frame,
        |o| o.push_str("    /// Current resumable program-counter state.\n    pub pc_state: u32,\n"),
        |o, f| {
            let _ = write!(
                o,
                "    /// Live-across-yield SSA node `n{}` (offset {}B, align {}B).\n    pub {}: {},\n",
                f.node_id.raw(), f.byte_offset, f.align_bytes, f.field_name, f.ty.rust_type_name()
            );
        },
    );
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = write!(
            out,
            "    /// Explicit zero-initialized tail padding eliminating implicit compiler padding.\n\
             \x20   pub _pad: [u8; {}],\n",
            frame.explicit_tail_pad_bytes
        );
    }
    let _ = write!(
        out,
        "}}\n\n\
         const _: () = assert!(core::mem::size_of::<{struct_name}>() == {});\n\
         const _: () = assert!(core::mem::align_of::<{struct_name}>() == {});\n\n",
        frame.struct_size_bytes, frame.struct_align_bytes
    );
}

fn emit_state_impl(out: &mut String, struct_name: &str, frame: &LiveAcrossYieldFrame) {
    let max_state = u32::try_from(frame.suspension_points.len()).unwrap_or(u32::MAX - 1);
    let _ = write!(
        out,
        "impl {struct_name} {{\n\
         \x20   /// Entry state before the first suspension point.\n\
         \x20   pub const STATE_ENTRY: u32 = {CPS_STATE_ENTRY};\n\
         \x20   /// Terminal state after final completion.\n\
         \x20   pub const STATE_COMPLETED: u32 = u32::MAX;\n\
         \x20   /// Highest valid resumable suspension state identifier.\n\
         \x20   pub const MAX_SUSPENSION_STATE: u32 = {max_state};\n\n\
         \x20   /// Constructs a fresh entry state at `epoch` with zeroed live fields.\n\
         \x20   #[must_use]\n\
         \x20   pub const fn new(epoch: u64) -> Self {{\n"
    );
    emit_struct_init(out, frame, StructInitMode::Zero);
    out.push_str(
        "    }\n\n\
         \x20   #[must_use]\n\
         \x20   const fn is_valid_pc_state(pc_state: u32) -> bool {\n\
         \x20       pc_state <= Self::MAX_SUSPENSION_STATE || pc_state == Self::STATE_COMPLETED\n\
         \x20   }\n\n",
    );
    emit_encode_checkpoint(out, frame);
    emit_decode_checkpoint(out, frame);
    out.push_str(MIGRATE_HEADER_SRC);
    emit_struct_init(out, frame, StructInitMode::CopyOld);
    out.push_str("    }\n\n");
    emit_step_fn(out, frame);
    out.push_str("}\n");
}

fn emit_encode_checkpoint(out: &mut String, frame: &LiveAcrossYieldFrame) {
    out.push_str(ENCODE_HEADER_SRC);
    let mut cursor = CPS_HEADER_BYTES;
    for field in &frame.live_fields {
        let next = cursor + field.size_bytes as usize;
        let fname = &field.field_name;
        let _ = match field.ty {
            CpsFieldType::I64 | CpsFieldType::U64 | CpsFieldType::U32 | CpsFieldType::U16 => {
                writeln!(out, "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_le_bytes());")
            }
            CpsFieldType::F64 => {
                writeln!(out, "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_bits().to_le_bytes());")
            }
            CpsFieldType::Bool => writeln!(out, "        out[{cursor}] = u8::from(self.{fname});"),
        };
        cursor = next;
    }
    let crc_end = cursor + CPS_CHECKSUM_BYTES;
    let _ = write!(
        out,
        "        let checksum = crc32_ieee(&out[0..{cursor}]);\n\
         \x20       out[{cursor}..{crc_end}].copy_from_slice(&checksum.to_le_bytes());\n\
         \x20       Ok(CPS_CHECKPOINT_WIRE_SIZE)\n\
         \x20   }}\n\n"
    );
}

#[must_use]
fn fmt_byte_array(start: usize, len: usize) -> String {
    let mut s = String::from("[");
    for i in 0..len {
        if i > 0 { s.push_str(", "); }
        let _ = write!(s, "bytes[{}]", start + i);
    }
    s.push(']');
    s
}

fn emit_decode_checkpoint(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let crc_offset = frame.wire_size_bytes - CPS_CHECKSUM_BYTES;
    let crc_bytes = fmt_byte_array(crc_offset, CPS_CHECKSUM_BYTES);
    let _ = write!(
        out,
        "    /// Decodes and verifies a `GFCPS1\\0\\0` checkpoint buffer fail-closed.\n\
         \x20   pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError> {{\n\
         \x20       if bytes.len() < CPS_CHECKPOINT_WIRE_SIZE {{\n\
         \x20           return Err(CpsCodecError::BufferTooSmall {{\n\
         \x20               required: CPS_CHECKPOINT_WIRE_SIZE,\n\
         \x20               provided: bytes.len(),\n\
         \x20           }});\n\
         \x20       }}\n\
         \x20       if bytes[0..8] != CPS_CHECKPOINT_MAGIC {{\n\
         \x20           return Err(CpsCodecError::InvalidMagic);\n\
         \x20       }}\n\
         \x20       let expected_crc = crc32_ieee(&bytes[0..{crc_offset}]);\n\
         \x20       let found_crc = u32::from_le_bytes({crc_bytes});\n\
         \x20       if expected_crc != found_crc {{\n\
         \x20           return Err(CpsCodecError::ChecksumMismatch {{\n\
         \x20               expected: expected_crc,\n\
         \x20               found: found_crc,\n\
         \x20           }});\n\
         \x20       }}\n\
         \x20       let schema_epoch = u64::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]]);\n\
         \x20       if schema_epoch != CPS_SCHEMA_EPOCH {{\n\
         \x20           return Err(CpsCodecError::SchemaEpochMismatch {{\n\
         \x20               expected: CPS_SCHEMA_EPOCH,\n\
         \x20               found: schema_epoch,\n\
         \x20           }});\n\
         \x20       }}\n\
         \x20       let epoch = u64::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23]]);\n\
         \x20       let pc_state = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);\n\
         \x20       if !Self::is_valid_pc_state(pc_state) {{\n\
         \x20           return Err(CpsCodecError::InvalidPcState {{ pc_state }});\n\
         \x20       }}\n"
    );
    let mut cursor = CPS_HEADER_BYTES;
    for (idx, field) in frame.live_fields.iter().enumerate() {
        let fname = &field.field_name;
        match field.ty {
            CpsFieldType::I64 | CpsFieldType::U64 | CpsFieldType::U32 | CpsFieldType::U16 => {
                let arr = fmt_byte_array(cursor, field.size_bytes as usize);
                let _ = writeln!(out, "        let {fname} = {}::from_le_bytes({arr});", field.ty.rust_type_name());
            }
            CpsFieldType::F64 => {
                let arr = fmt_byte_array(cursor, 8);
                let _ = writeln!(out, "        let {fname} = f64::from_bits(u64::from_le_bytes({arr}));");
            }
            CpsFieldType::Bool => {
                let field_idx = u32::try_from(idx).unwrap_or(u32::MAX);
                let _ = write!(
                    out,
                    "        let {fname} = match bytes[{cursor}] {{\n\
                     \x20           0 => false,\n\
                     \x20           1 => true,\n\
                     \x20           raw => return Err(CpsCodecError::InvalidBoolEncoding {{ field_index: {field_idx}, raw }}),\n\
                     \x20       }};\n"
                );
            }
        }
        cursor += field.size_bytes as usize;
    }
    emit_struct_init(out, frame, StructInitMode::Bind);
    out.push_str("    }\n\n");
}

fn emit_step_fn(out: &mut String, frame: &LiveAcrossYieldFrame) {
    out.push_str(
        "    /// Advances the resumable CPS state machine by one deterministic step.\n\
         \x20   pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome {\n\
         \x20       match self.pc_state {\n",
    );
    if let Some(first_susp) = frame.suspension_points.first() {
        out.push_str("            Self::STATE_ENTRY => {\n");
        if let Some(first_i64) = frame.live_fields.iter().find(|f| f.ty == CpsFieldType::I64) {
            let fname = &first_i64.field_name;
            let _ = writeln!(out, "                self.{fname} = self.{fname}.wrapping_add(resume_input);");
        }
        let first_payload = suspension_payload_expr(first_susp, frame);
        let _ = write!(
            out,
            "                // Suspend at {} (block {}, node {}).\n\
             \x20               self.pc_state = {};\n\
             \x20               CpsStepOutcome::Yielded {{ state_id: {}, payload: {first_payload} }}\n\
             \x20           }}\n",
            first_susp.kind.label(), first_susp.block_id.raw(), first_susp.node_id.raw(),
            first_susp.state_id, first_susp.state_id
        );
        for (idx, susp) in frame.suspension_points.iter().enumerate() {
            let _ = writeln!(out, "            {} => {{", susp.state_id);
            if let Some(next_susp) = frame.suspension_points.get(idx + 1) {
                let next_payload = suspension_payload_expr(next_susp, frame);
                let _ = write!(
                    out,
                    "                // Resume from {} and suspend at {} (block {}, node {}).\n\
                     \x20               self.pc_state = {};\n\
                     \x20               CpsStepOutcome::Yielded {{ state_id: {}, payload: ({next_payload}).wrapping_add(resume_input) }}\n",
                    susp.kind.label(), next_susp.kind.label(), next_susp.block_id.raw(),
                    next_susp.node_id.raw(), next_susp.state_id, next_susp.state_id
                );
            } else {
                let final_expr = final_result_expr(frame);
                let _ = write!(
                    out,
                    "                // Final resume from {} (block {}, node {}).\n\
                     \x20               self.pc_state = Self::STATE_COMPLETED;\n\
                     \x20               CpsStepOutcome::Completed({final_expr})\n",
                    susp.kind.label(), susp.block_id.raw(), susp.node_id.raw()
                );
            }
            out.push_str("            }\n");
        }
    } else {
        out.push_str(
            "            Self::STATE_ENTRY => {\n\
             \x20               self.pc_state = Self::STATE_COMPLETED;\n\
             \x20               CpsStepOutcome::Completed(resume_input)\n\
             \x20           }\n",
        );
    }
    out.push_str(
        "            Self::STATE_COMPLETED => CpsStepOutcome::Faulted(1),\n\
         \x20           _ => CpsStepOutcome::Faulted(2),\n\
         \x20       }\n\
         \x20   }\n",
    );
}

#[must_use]
fn suspension_payload_expr(susp: &SuspensionPoint, frame: &LiveAcrossYieldFrame) -> String {
    let find_field = |raw: u32| frame.live_fields.iter().find(|f| f.node_id.raw() == raw);
    susp.payload_operand
        .and_then(|id| find_field(id.raw()))
        .or_else(|| susp.live_across.first().and_then(|&raw| find_field(raw)))
        .map_or_else(|| String::from("resume_input"), field_as_i64_expr)
}

#[must_use]
fn final_result_expr(frame: &LiveAcrossYieldFrame) -> String {
    frame.live_fields.first().map_or_else(
        || String::from("resume_input"),
        |first| format!("({}).wrapping_add(resume_input)", field_as_i64_expr(first)),
    )
}

#[must_use]
fn field_as_i64_expr(field: &FrameField) -> String {
    let fname = &field.field_name;
    match field.ty {
        CpsFieldType::I64 => format!("self.{fname}"),
        CpsFieldType::U64 => format!("self.{fname}.cast_signed()"),
        CpsFieldType::F64 => format!("self.{fname}.to_bits().cast_signed()"),
        CpsFieldType::U32 | CpsFieldType::U16 | CpsFieldType::Bool => format!("i64::from(self.{fname})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::upq::OperandEnc;
    use gift_ir::module::CfgBuilder;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn emit_raw(b: &mut CfgBuilder, op: OpCode, enc: OperandEnc, flags: NodeFlags, args: [u32; 3], ty: TypeId) -> NodeId {
        let meta = NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc);
        b.emit(UpqNode::new(op, meta, flags, args[0], args[1], args[2]), ty, DebugSpan::DUMMY)
    }

    fn emit_n(b: &mut CfgBuilder, op: OpCode, args: [u32; 3], ty: TypeId) -> NodeId {
        emit_raw(b, op, OperandEnc::Inline3, NodeFlags::EMPTY, args, ty)
    }

    fn emit_imm(b: &mut CfgBuilder, op: OpCode, a: u32, ty: TypeId) -> NodeId {
        emit_raw(b, op, OperandEnc::Imm64, NodeFlags::EMPTY, [a, 0, 0], ty)
    }

    fn new_entry_builder() -> CfgBuilder {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        b
    }

    fn build_minimization_arena() -> (UpqFunctionArena, NodeId, NodeId, NodeId, NodeId) {
        let mut b = new_entry_builder();
        let p0 = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_I64);
        let flag = emit_n(&mut b, OpCode::ConstBool, [1, 0, 0], TY_BOOL);
        let c10 = emit_imm(&mut b, OpCode::ConstInt, 10, TY_I64);
        let pre_sum = emit_n(&mut b, OpCode::IAdd, [p0.raw(), c10.raw(), 0], TY_I64);
        let eff = emit_n(&mut b, OpCode::EffPerform, [7, pre_sum.raw(), NodeId::NONE.raw()], TY_I64);
        let after_add = emit_n(&mut b, OpCode::IAdd, [p0.raw(), eff.raw(), 0], TY_I64);
        let sel = emit_n(&mut b, OpCode::Select, [flag.raw(), after_add.raw(), p0.raw()], TY_I64);
        let _ = emit_n(&mut b, OpCode::Return, [sel.raw(), 0, 0], TY_UNIT);
        (b.finish(100, 1), p0, flag, pre_sum, after_add)
    }

    #[test]
    fn live_across_yield_minimizes_frame_and_elides_dead_temporaries() {
        let (arena, p0, flag, pre_sum, after_add) = build_minimization_arena();
        let frame = analyze_live_across_yield(&arena, &CpsEmitConfig::new("order_workflow", 1))
            .expect("analysis should succeed");
        assert!(frame.liveness_converged);
        assert_eq!(frame.suspension_points.len(), 1);
        assert_eq!(frame.suspension_points[0].kind, SuspensionKind::EffectPerform);

        let live_ids: BTreeSet<NodeId> = frame.live_fields.iter().map(|f| f.node_id).collect();
        assert!(live_ids.contains(&p0), "p0 must be live across EffPerform");
        assert!(live_ids.contains(&flag), "flag must be live across EffPerform");
        assert!(!live_ids.contains(&pre_sum), "pre_sum dies at EffPerform and must be elided from frame");
        assert!(!live_ids.contains(&after_add), "after_add is defined after EffPerform and must be elided");
        assert_eq!(frame.live_fields.len(), 2);
        assert!(frame.elided_local_count >= 3);
        assert_eq!(frame.internal_padding_bytes, 0);
        assert_eq!(frame.struct_size_bytes & 7, 0);
    }

    #[test]
    fn natural_alignment_descending_zero_internal_padding_layout() {
        let (ty_u16, ty_u32) = (TypeId(100), TypeId(101));
        let mut b = new_entry_builder();
        let v_bool = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_BOOL);
        let v_u16 = emit_n(&mut b, OpCode::Param, [1, 0, 0], ty_u16);
        let v_u32 = emit_n(&mut b, OpCode::Param, [2, 0, 0], ty_u32);
        let v_i64 = emit_n(&mut b, OpCode::Param, [3, 0, 0], TY_I64);
        let _ = emit_n(&mut b, OpCode::EpochBarrier, [0, 0, 0], TY_UNIT);
        let u1 = emit_n(&mut b, OpCode::Select, [v_bool.raw(), v_u16.raw(), v_u32.raw()], TY_I64);
        let u2 = emit_n(&mut b, OpCode::IAdd, [u1.raw(), v_i64.raw(), 0], TY_I64);
        let _ = emit_n(&mut b, OpCode::Return, [u2.raw(), 0, 0], TY_UNIT);

        let mut cfg = CpsEmitConfig::new("align_check", 2);
        cfg.type_overrides.insert(ty_u16, CpsFieldType::U16);
        cfg.type_overrides.insert(ty_u32, CpsFieldType::U32);

        let artifact = emit_persisted_cps_rust(&b.finish(200, 1), &cfg).expect("emit should succeed");
        let aligns: Vec<u32> = artifact.frame.live_fields.iter().map(|f| f.align_bytes).collect();
        assert_eq!(aligns, vec![8, 4, 2, 1]);
        assert_eq!(artifact.frame.internal_padding_bytes, 0);
        assert_eq!(artifact.frame.struct_size_bytes, 32);
        assert_eq!(artifact.frame.explicit_tail_pad_bytes, 5);
        assert!(artifact.rust_source.contains("pub _pad: [u8; 5],"));
        assert!(artifact.rust_source.contains("assert!(core::mem::size_of::<AlignCheckCpsState>() == 32);"));
    }

    #[test]
    fn detects_all_three_suspension_kinds_and_ignores_pure_calls() {
        let mut b = new_entry_builder();
        let p0 = emit_n(&mut b, OpCode::Param, [0, 0, 0], TY_I64);
        let sync_call = emit_raw(&mut b, OpCode::Call, OperandEnc::Inline3, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), [10, p0.raw(), NodeId::NONE.raw()], TY_I64);
        let eff = emit_n(&mut b, OpCode::EffPerform, [1, sync_call.raw(), NodeId::NONE.raw()], TY_I64);
        let _ = emit_n(&mut b, OpCode::EpochBarrier, [0, 0, 0], TY_UNIT);
        let async_call = emit_n(&mut b, OpCode::Call, [42, eff.raw(), NodeId::NONE.raw()], TY_I64);
        let out = emit_n(&mut b, OpCode::IAdd, [p0.raw(), async_call.raw(), 0], TY_I64);
        let _ = emit_n(&mut b, OpCode::Return, [out.raw(), 0, 0], TY_UNIT);

        let mut cfg = CpsEmitConfig::new("multi_yield_port", 3);
        cfg.effectful_call_targets.insert(42);
        let frame = analyze_live_across_yield(&b.finish(300, 1), &cfg).expect("analysis should succeed");
        assert_eq!(frame.suspension_points.len(), 3);
        assert_eq!(frame.suspension_points[0].kind, SuspensionKind::EffectPerform);
        assert_eq!(frame.suspension_points[1].kind, SuspensionKind::EpochBarrier);
        assert_eq!(frame.suspension_points[2].kind, SuspensionKind::EffectfulCall { target_sym: 42 });
    }

    #[test]
    fn emitted_rust_is_no_std_safe_balanced_and_free_of_forbidden_tokens() {
        let (arena, _, _, _, _) = build_minimization_arena();
        let artifact = emit_persisted_cps_rust(&arena, &CpsEmitConfig::new("payment_saga", 7))
            .expect("emit should succeed");
        let src = &artifact.rust_source;

        assert_eq!(artifact.struct_name, "PaymentSagaCpsState");
        assert!(src.starts_with("#![no_std]\n#![forbid(unsafe_code)]\n"));
        for needle in [
            "#[repr(C)]",
            "pub struct PaymentSagaCpsState",
            "b\"GFCPS1\\0\\0\"",
            "pub const CPS_SCHEMA_EPOCH: u64 = 7;",
            "pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError>",
            "pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError>",
            "pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError>",
            "pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome",
            "CpsStepOutcome::Yielded",
            "CpsStepOutcome::Completed",
            "CpsStepOutcome::Faulted",
        ] {
            assert!(src.contains(needle), "missing expected token: {needle}");
        }
        assert!(check_balanced_delimiters(src), "emitted Rust source must have strictly balanced delimiters");

        let body = src.replace("#![forbid(unsafe_code)]", "");
        for forbidden in ["unsafe", "HashMap", "HashSet", "RandomState", concat!("#[", "allow("), concat!("#![", "allow(")] {
            assert!(!body.contains(forbidden), "forbidden token: {forbidden}");
        }
    }

    #[test]
    fn emitted_checkpoint_format_is_strictly_deterministic() {
        let (arena, _, _, _, _) = build_minimization_arena();
        let cfg = CpsEmitConfig::new("deterministic_actor", 11);
        let a1 = emit_persisted_cps_rust(&arena, &cfg).expect("first emit should succeed");
        let a2 = emit_persisted_cps_rust(&arena, &cfg).expect("second emit should succeed");
        assert_eq!(a1.frame, a2.frame);
        assert_eq!(a1.rust_source, a2.rust_source);
        assert_eq!(a1.wire_checksum_spec, "CRC32-IEEE-0xEDB88320");
    }

    #[test]
    fn crc32_ieee_matches_standard_check_vector() {
        assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32_ieee(b""), 0x0000_0000);
    }

    #[test]
    fn zero_suspension_and_fail_closed_error_paths() {
        let empty = UpqFunctionArena::new(1, 1);
        assert_eq!(emit_persisted_cps_rust(&empty, &CpsEmitConfig::new("valid_fn", 1)), Err(PersistedCpsEmitError::EmptyArena));

        let mut b = new_entry_builder();
        let c = emit_imm(&mut b, OpCode::ConstInt, 5, TY_I64);
        let _ = emit_n(&mut b, OpCode::Return, [c.raw(), 0, 0], TY_UNIT);
        let pure_arena = b.finish(400, 1);

        assert_eq!(emit_persisted_cps_rust(&pure_arena, &CpsEmitConfig::new("___", 1)), Err(PersistedCpsEmitError::EmptyFunctionName));

        let artifact = emit_persisted_cps_rust(&pure_arena, &CpsEmitConfig::new("gen", 1)).expect("emit should succeed");
        assert_eq!(artifact.struct_name, "GenFnCpsState");
        assert!(artifact.frame.suspension_points.is_empty());
        assert!(artifact.frame.live_fields.is_empty());
        assert_eq!(artifact.frame.struct_size_bytes, 16);
        assert_eq!(artifact.frame.wire_size_bytes, CPS_HEADER_BYTES + CPS_CHECKSUM_BYTES);
        assert!(check_balanced_delimiters(&artifact.rust_source));
    }
}
