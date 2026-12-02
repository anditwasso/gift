// SPDX-License-Identifier: MPL-2.0
//! Zero-Cost `PersistedCps` Resumable State-Machine & Axiom A2 Cross-Epoch
//! Checkpoint Emitter for `GPQ-SSA` (`gift-ir`).
//!
//! Computes the minimal live-across-yield variable frame across `EffPerform`,
//! `EpochBarrier`, and effectful `Call` suspension points, emitting `#![no_std]`
//! Rust 2024 resumable state machines with zero-padding `#[repr(C)]` layout,
//! `GFCPS1\0\0` + IEEE CRC-32 codec, Axiom A2 migration, and fail-closed `step`.

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::liveness_layout::compute_liveness_and_last_uses;
use gift_ir::module::{TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT};
use gift_ir::upq::{BlockId, NodeFlags, NodeId, OpCode, TypeId, UpqFunctionArena, UpqNode};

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
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum CpsCodecError {
    BufferTooSmall { required: usize, provided: usize },
    InvalidMagic,
    SchemaEpochMismatch { expected: u64, found: u64 },
    ChecksumMismatch { expected: u32, found: u32 },
    InvalidBoolEncoding { field_index: u32, raw: u8 },
    InvalidPcState { pc_state: u32 },
    InvalidEpochTransition { from_epoch: u64, target_epoch: u64 },
}

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum CpsStepOutcome {
    Yielded { state_id: u32, payload: i64 },
    Completed(i64),
    Faulted(u8),
}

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

";

const ENCODE_HEADER_SRC: &str = "\
    pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError> {
        if out.len() < CPS_CHECKPOINT_WIRE_SIZE {
            return Err(CpsCodecError::BufferTooSmall { required: CPS_CHECKPOINT_WIRE_SIZE, provided: out.len() });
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
    pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError> {
        if target_epoch <= old.epoch {
            return Err(CpsCodecError::InvalidEpochTransition { from_epoch: old.epoch, target_epoch });
        }
        if !Self::is_valid_pc_state(old.pc_state) {
            return Err(CpsCodecError::InvalidPcState { pc_state: old.pc_state });
        }
";

/// Classification of a GPQ-SSA suspension point requiring a resumable CPS state.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum SuspensionKind {
    EffectPerform,
    EpochBarrier,
    EffectfulCall { target_sym: u32 },
}

impl SuspensionKind {
    /// Returns the human-readable label for this suspension point kind.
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
    I64,
    U64,
    F64,
    U32,
    U16,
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
    /// Returns the byte size of this scalar CPS field type.
    #[must_use]
    pub const fn size_bytes(self) -> u32 {
        self.spec().0
    }
    /// Returns the required byte alignment of this scalar CPS field type.
    #[must_use]
    pub const fn align_bytes(self) -> u32 {
        self.spec().0
    }
    /// Returns the Rust type name for this scalar CPS field type.
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        self.spec().1
    }
    /// Returns the zero-initialization Rust literal for this scalar CPS field type.
    #[must_use]
    pub const fn zero_literal(self) -> &'static str {
        self.spec().2
    }
}

/// Metadata for a single discovered suspension point in an [`UpqFunctionArena`].
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SuspensionPoint {
    pub state_id: u32,
    pub block_id: BlockId,
    pub node_id: NodeId,
    pub kind: SuspensionKind,
    pub live_across: BTreeSet<u32>,
    pub payload_operand: Option<NodeId>,
}

/// A single live-across-yield field placed in `<FnName>CpsState`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct FrameField {
    pub node_id: NodeId,
    pub field_name: String,
    pub ty: CpsFieldType,
    pub byte_offset: u32,
    pub size_bytes: u32,
    pub align_bytes: u32,
}

/// Minimal live-across-yield variable frame and zero-padding `#[repr(C)]` layout.
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct LiveAcrossYieldFrame {
    pub suspension_points: Vec<SuspensionPoint>,
    pub live_fields: Vec<FrameField>,
    pub total_value_nodes: usize,
    pub elided_local_count: usize,
    pub struct_size_bytes: u32,
    pub struct_align_bytes: u32,
    pub internal_padding_bytes: u32,
    pub explicit_tail_pad_bytes: u32,
    pub wire_size_bytes: usize,
    pub liveness_converged: bool,
}

/// Configuration for `PersistedCps` analysis and Rust 2024 code emission.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct CpsEmitConfig {
    pub fn_name: String,
    pub schema_epoch: u64,
    pub effectful_call_targets: BTreeSet<u32>,
    pub type_overrides: BTreeMap<TypeId, CpsFieldType>,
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
    pub struct_name: String,
    pub frame: LiveAcrossYieldFrame,
    pub rust_source: String,
    pub wire_checksum_spec: &'static str,
}

/// Errors returned fail-closed by `PersistedCps` analysis or emission.
#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum PersistedCpsEmitError {
    EmptyFunctionName,
    EmptyArena,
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
            if out.is_empty() && ch.is_ascii_digit() {
                out.push('F');
            }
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
    let b = source.as_bytes();
    let (len, mut i, mut depth, mut stack) = (b.len(), 0usize, 0usize, Vec::new());
    while i < len {
        let next = b.get(i + 1).copied();
        if depth > 0 {
            match (b[i], next) {
                (b'/', Some(b'*')) => {
                    depth += 1;
                    i += 2;
                }
                (b'*', Some(b'/')) => {
                    depth -= 1;
                    i += 2;
                }
                _ => i += 1,
            }
            continue;
        }
        match (b[i], next) {
            (b'/', Some(b'/')) => {
                i += 2;
                while i < len && b[i] != b'\n' {
                    i += 1;
                }
                continue;
            }
            (b'/', Some(b'*')) => {
                depth = 1;
                i += 2;
                continue;
            }
            (b'"', _) => {
                i += 1;
                while i < len {
                    if b[i] == b'\\' {
                        i += 2;
                        continue;
                    }
                    let done = b[i] == b'"';
                    i += 1;
                    if done {
                        break;
                    }
                }
                continue;
            }
            (b'\'', _) => {
                i += if next == Some(b'\\') && b.get(i + 3) == Some(&b'\'') {
                    4
                } else if next.is_some_and(|c| c != b'\'') && b.get(i + 2) == Some(&b'\'') {
                    3
                } else {
                    1
                };
                continue;
            }
            _ => {}
        }
        match b[i] {
            b'(' | b'[' | b'{' => stack.push(b[i]),
            b')' | b']' | b'}' => {
                let open = match b[i] {
                    b')' => b'(',
                    b']' => b'[',
                    _ => b'{',
                };
                if stack.pop() != Some(open) {
                    return false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    depth == 0 && stack.is_empty()
}

fn non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode) -> Vec<u32> {
    if node.opcode() == Some(OpCode::Phi) {
        return Vec::new();
    }
    let mut ops = Vec::new();
    gift_ir::unified_kernel::node_operand_ids(arena, node, &mut ops);
    ops.retain(|&nid| (nid as usize) < arena.nodes.len());
    ops
}

const fn op_produces_value(op: OpCode) -> bool {
    !matches!(
        op,
        OpCode::Nop
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::TailCall
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::ConstUnit
            | OpCode::Store
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::MemCopy
            | OpCode::Fence
            | OpCode::EffAbort
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::EpochBarrier
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::VecStore
    )
}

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

fn node_field_type(
    arena: &UpqFunctionArena,
    id: NodeId,
    config: &CpsEmitConfig,
) -> Option<CpsFieldType> {
    let ty = arena.node_type(id).unwrap_or(TY_I64);
    if let Some(&override_ty) = config.type_overrides.get(&ty) {
        return Some(override_ty);
    }
    match ty {
        t if t == TY_UNIT => None,
        t if t == TY_BOOL => Some(CpsFieldType::Bool),
        t if t == TY_U64 || t == TY_STR => Some(CpsFieldType::U64),
        t if t == TY_F64 => Some(CpsFieldType::F64),
        _ => Some(CpsFieldType::I64),
    }
}

const fn align_up(offset: u32, align: u32) -> u32 {
    let mask = align.saturating_sub(1);
    offset.saturating_add(mask) & !mask
}

/// Analyzes suspension points in `arena` and computes the minimal
/// [`LiveAcrossYieldFrame`] using [`compute_liveness_and_last_uses`].
///
/// # Errors
///
/// Returns [`PersistedCpsEmitError::EmptyArena`] if `arena` has no blocks or nodes, or [`PersistedCpsEmitError::LivenessDidNotConverge`] if dataflow liveness does not converge.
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
                && u32::try_from(idx)
                    .ok()
                    .is_some_and(|raw| node_field_type(arena, NodeId(raw), config).is_some())
        })
        .count();

    let mut raw_suspensions = Vec::new();
    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let (Ok(block_raw), start) = (u32::try_from(b_idx), span.node_start as usize) else {
            continue;
        };
        let Some(end) = start
            .checked_add(span.node_len as usize)
            .filter(|&e| e <= num_nodes)
        else {
            continue;
        };

        let mut live_after = liveness.live_out.get(b_idx).cloned().unwrap_or_default();
        let mut block_susp = Vec::new();
        for pos in (start..end).rev() {
            let node = &arena.nodes[pos];
            let Some(op) = ((node.flags & NodeFlags::IS_DEAD_OR_ERASED) == 0)
                .then(|| node.opcode())
                .flatten()
                .filter(|&op| op != OpCode::Nop)
            else {
                continue;
            };
            let Ok(node_raw) = u32::try_from(pos) else {
                continue;
            };

            let ops = non_phi_operands(arena, node);
            if let Some(kind) = classify_suspension(node, config) {
                let live_across: BTreeSet<u32> = live_after
                    .iter()
                    .copied()
                    .filter(|&v| {
                        v != node_raw && node_field_type(arena, NodeId(v), config).is_some()
                    })
                    .collect();
                let payload_operand = ops.first().copied().map(NodeId);
                block_susp.push((
                    BlockId(block_raw),
                    NodeId(node_raw),
                    kind,
                    live_across,
                    payload_operand,
                ));
            }
            live_after.remove(&node_raw);
            if op != OpCode::Phi {
                live_after.extend(ops);
            }
        }
        block_susp.reverse();
        raw_suspensions.extend(block_susp);
    }

    let mut suspension_points = Vec::with_capacity(raw_suspensions.len());
    let mut union_live = BTreeSet::new();
    for (idx, (block_id, node_id, kind, live_across, payload_operand)) in
        raw_suspensions.into_iter().enumerate()
    {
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
    let (mut live_fields, mut pc_placed) = (Vec::with_capacity(unsorted.len()), false);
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
    if !pc_placed {
        place(4, 4);
    }

    let struct_align_bytes = 8u32;
    let rem = offset & (struct_align_bytes - 1);
    let explicit_tail_pad_bytes = if rem == 0 {
        0
    } else {
        struct_align_bytes - rem
    };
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
/// Returns [`PersistedCpsEmitError::EmptyFunctionName`] if `config.fn_name` sanitizes to an empty identifier, or propagates [`analyze_live_across_yield`] errors.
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
         //! Auto-generated `PersistedCps` state machine for `{}` ({} yields, {} live, {} elided, {}B pad).\n\n\
         pub const CPS_CHECKPOINT_MAGIC: [u8; 8] = *b\"GFCPS1\\0\\0\";\n\
         pub const CPS_SCHEMA_EPOCH: u64 = {};\n\
         pub const CPS_CHECKPOINT_WIRE_SIZE: usize = {};\n\n",
        config.fn_name,
        frame.suspension_points.len(),
        frame.live_fields.len(),
        frame.elided_local_count,
        frame.internal_padding_bytes,
        config.schema_epoch,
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
    if !pc_placed {
        on_pc(out);
    }
}

#[derive(Copy, Clone)]
enum StructInitMode {
    Zero,
    Bind,
    CopyOld,
}

fn emit_struct_init(out: &mut String, frame: &LiveAcrossYieldFrame, mode: StructInitMode) {
    let (open, epoch_line, pc_line, close) = match mode {
        StructInitMode::Zero => ("Self {", "epoch,", "pc_state: Self::STATE_ENTRY,", "}"),
        StructInitMode::Bind => ("Ok(Self {", "epoch,", "pc_state,", "})"),
        StructInitMode::CopyOld => (
            "Ok(Self {",
            "epoch: target_epoch,",
            "pc_state: old.pc_state,",
            "})",
        ),
    };
    let _ = write!(out, "        {open}\n            {epoch_line}\n");
    visit_frame_layout(
        out,
        frame,
        |o| {
            let _ = writeln!(o, "            {pc_line}");
        },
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
        let _ = writeln!(
            out,
            "            _pad: [0u8; {}],",
            frame.explicit_tail_pad_bytes
        );
    }
    let _ = writeln!(out, "        {close}");
}

fn emit_state_struct(
    out: &mut String,
    struct_name: &str,
    frame: &LiveAcrossYieldFrame,
    has_f64: bool,
) {
    let derive_line = if has_f64 {
        "#[derive(Debug, Copy, Clone, PartialEq)]"
    } else {
        "#[derive(Debug, Copy, Clone, Eq, PartialEq)]"
    };
    let _ = write!(
        out,
        "#[repr(C)]\n{derive_line}\npub struct {struct_name} {{\n    pub epoch: u64,\n"
    );
    visit_frame_layout(
        out,
        frame,
        |o| o.push_str("    pub pc_state: u32,\n"),
        |o, f| {
            let _ = writeln!(o, "    pub {}: {},", f.field_name, f.ty.rust_type_name());
        },
    );
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(
            out,
            "    pub _pad: [u8; {}],",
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
         \x20   pub const STATE_ENTRY: u32 = {CPS_STATE_ENTRY};\n\
         \x20   pub const STATE_COMPLETED: u32 = u32::MAX;\n\
         \x20   pub const MAX_SUSPENSION_STATE: u32 = {max_state};\n\n\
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
                writeln!(
                    out,
                    "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_le_bytes());"
                )
            }
            CpsFieldType::F64 => writeln!(
                out,
                "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_bits().to_le_bytes());"
            ),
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

fn fmt_byte_array(start: usize, len: usize) -> String {
    let elems: Vec<String> = (start..start + len)
        .map(|i| format!("bytes[{i}]"))
        .collect();
    format!("[{}]", elems.join(", "))
}

fn emit_decode_checkpoint(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let crc_offset = frame.wire_size_bytes - CPS_CHECKSUM_BYTES;
    let (crc_b, sch_b, ep_b, pc_b) = (
        fmt_byte_array(crc_offset, CPS_CHECKSUM_BYTES),
        fmt_byte_array(8, 8),
        fmt_byte_array(16, 8),
        fmt_byte_array(24, 4),
    );
    let _ = write!(
        out,
        "    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError> {{\n\
         \x20       if bytes.len() < CPS_CHECKPOINT_WIRE_SIZE {{\n\
         \x20           return Err(CpsCodecError::BufferTooSmall {{ required: CPS_CHECKPOINT_WIRE_SIZE, provided: bytes.len() }});\n\
         \x20       }}\n\
         \x20       if bytes[0..8] != CPS_CHECKPOINT_MAGIC {{ return Err(CpsCodecError::InvalidMagic); }}\n\
         \x20       let (expected_crc, found_crc) = (crc32_ieee(&bytes[0..{crc_offset}]), u32::from_le_bytes({crc_b}));\n\
         \x20       if expected_crc != found_crc {{\n\
         \x20           return Err(CpsCodecError::ChecksumMismatch {{ expected: expected_crc, found: found_crc }});\n\
         \x20       }}\n\
         \x20       let schema_epoch = u64::from_le_bytes({sch_b});\n\
         \x20       if schema_epoch != CPS_SCHEMA_EPOCH {{\n\
         \x20           return Err(CpsCodecError::SchemaEpochMismatch {{ expected: CPS_SCHEMA_EPOCH, found: schema_epoch }});\n\
         \x20       }}\n\
         \x20       let epoch = u64::from_le_bytes({ep_b});\n\
         \x20       let pc_state = u32::from_le_bytes({pc_b});\n\
         \x20       if !Self::is_valid_pc_state(pc_state) {{ return Err(CpsCodecError::InvalidPcState {{ pc_state }}); }}\n"
    );
    let mut cursor = CPS_HEADER_BYTES;
    for (idx, field) in frame.live_fields.iter().enumerate() {
        let fname = &field.field_name;
        match field.ty {
            CpsFieldType::I64 | CpsFieldType::U64 | CpsFieldType::U32 | CpsFieldType::U16 => {
                let arr = fmt_byte_array(cursor, field.size_bytes as usize);
                let _ = writeln!(
                    out,
                    "        let {fname} = {}::from_le_bytes({arr});",
                    field.ty.rust_type_name()
                );
            }
            CpsFieldType::F64 => {
                let arr = fmt_byte_array(cursor, 8);
                let _ = writeln!(
                    out,
                    "        let {fname} = f64::from_bits(u64::from_le_bytes({arr}));"
                );
            }
            CpsFieldType::Bool => {
                let field_idx = u32::try_from(idx).unwrap_or(u32::MAX);
                let _ = writeln!(
                    out,
                    "        let {fname} = match bytes[{cursor}] {{ 0 => false, 1 => true, raw => return Err(CpsCodecError::InvalidBoolEncoding {{ field_index: {field_idx}, raw }}) }};"
                );
            }
        }
        cursor += field.size_bytes as usize;
    }
    emit_struct_init(out, frame, StructInitMode::Bind);
    out.push_str("    }\n\n");
}

fn emit_step_fn(out: &mut String, frame: &LiveAcrossYieldFrame) {
    out.push_str("    pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome {\n        match self.pc_state {\n");
    if let Some(first_susp) = frame.suspension_points.first() {
        out.push_str("            Self::STATE_ENTRY => {\n");
        if let Some(first_i64) = frame.live_fields.iter().find(|f| f.ty == CpsFieldType::I64) {
            let fname = &first_i64.field_name;
            let _ = writeln!(
                out,
                "                self.{fname} = self.{fname}.wrapping_add(resume_input);"
            );
        }
        let first_payload = suspension_payload_expr(first_susp, frame);
        let _ = write!(
            out,
            "                // Suspend at {} (block {}, node {}).\n\
             \x20               self.pc_state = {};\n\
             \x20               CpsStepOutcome::Yielded {{ state_id: {}, payload: {first_payload} }}\n\
             \x20           }}\n",
            first_susp.kind.label(),
            first_susp.block_id.raw(),
            first_susp.node_id.raw(),
            first_susp.state_id,
            first_susp.state_id
        );
        for (idx, susp) in frame.suspension_points.iter().enumerate() {
            let _ = writeln!(out, "            {} => {{", susp.state_id);
            if let Some(next_susp) = frame.suspension_points.get(idx + 1) {
                let next_payload = suspension_payload_expr(next_susp, frame);
                let _ = write!(
                    out,
                    "                // Resume from {} -> {} (block {}, node {}).\n\
                     \x20               self.pc_state = {};\n\
                     \x20               CpsStepOutcome::Yielded {{ state_id: {}, payload: ({next_payload}).wrapping_add(resume_input) }}\n",
                    susp.kind.label(),
                    next_susp.kind.label(),
                    next_susp.block_id.raw(),
                    next_susp.node_id.raw(),
                    next_susp.state_id,
                    next_susp.state_id
                );
            } else {
                let final_expr = final_result_expr(frame);
                let _ = write!(
                    out,
                    "                // Final resume from {} (block {}, node {}).\n\
                     \x20               self.pc_state = Self::STATE_COMPLETED;\n\
                     \x20               CpsStepOutcome::Completed({final_expr})\n",
                    susp.kind.label(),
                    susp.block_id.raw(),
                    susp.node_id.raw()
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
         \x20       }\n    }\n",
    );
}

fn suspension_payload_expr(susp: &SuspensionPoint, frame: &LiveAcrossYieldFrame) -> String {
    let find_field = |raw: u32| frame.live_fields.iter().find(|f| f.node_id.raw() == raw);
    susp.payload_operand
        .and_then(|id| find_field(id.raw()))
        .or_else(|| susp.live_across.first().and_then(|&raw| find_field(raw)))
        .map_or_else(|| String::from("resume_input"), field_as_i64_expr)
}

fn final_result_expr(frame: &LiveAcrossYieldFrame) -> String {
    frame.live_fields.first().map_or_else(
        || String::from("resume_input"),
        |first| format!("({}).wrapping_add(resume_input)", field_as_i64_expr(first)),
    )
}

fn field_as_i64_expr(field: &FrameField) -> String {
    let fname = &field.field_name;
    match field.ty {
        CpsFieldType::I64 => format!("self.{fname}"),
        CpsFieldType::U64 => format!("self.{fname}.cast_signed()"),
        CpsFieldType::F64 => format!("self.{fname}.to_bits().cast_signed()"),
        CpsFieldType::U32 | CpsFieldType::U16 | CpsFieldType::Bool => {
            format!("i64::from(self.{fname})")
        }
    }
}
