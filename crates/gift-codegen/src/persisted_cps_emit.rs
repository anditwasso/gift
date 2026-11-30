//! Zero-Cost `PersistedCps` Resumable State-Machine & Axiom A2 Cross-Epoch
//! Checkpoint Emitter for `GPQ-SSA` (`gift-ir`).
//!
//! Analyzes suspension points (`OpCode::EffPerform`, `OpCode::EpochBarrier`,
//! and effectful/async `OpCode::Call` ports) in an [`UpqFunctionArena`],
//! computes the minimal live-across-yield variable frame using
//! [`gift_ir::liveness_layout::compute_liveness_and_last_uses`], and emits
//! zero-heap, `#![no_std]`-compatible Rust 2024 resumable state machines with:
//! - `#[repr(C)]` state struct `<FnName>CpsState` sorted natural-alignment
//!   descending with zero internal padding (and explicit zeroed tail padding
//!   when needed so there is zero implicit compiler padding).
//! - Deterministic `encode_checkpoint` / `decode_checkpoint` codec with
//!   `b"GFCPS1\0\0"` magic, schema epoch tag, and IEEE CRC-32 integrity check.
//! - Axiom A2 `migrate_epoch_v1_to_v2` deterministic cross-epoch migration lens.
//! - Fail-closed `step(&mut self, resume_input: i64) -> CpsStepOutcome`
//!   state transition driver.
//!
//! Zero external crate dependencies (`std` + `gift_ir` only), zero `unsafe`,
//! strictly deterministic (`BTreeMap`/`BTreeSet`/`Vec` only).

use core::fmt::Write as _;
use std::collections::{BTreeMap, BTreeSet};

use gift_ir::liveness_layout::compute_liveness_and_last_uses;
use gift_ir::module::{TY_BOOL, TY_F64, TY_I64, TY_STR, TY_U64, TY_UNIT};
use gift_ir::upq::{
    BlockId, NodeFlags, NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena, UpqNode,
};

/// Canonical 8-byte wire magic for `PersistedCps` checkpoints (`GFCPS1\0\0`).
pub const CPS_CHECKPOINT_MAGIC: [u8; 8] = *b"GFCPS1\0\0";

/// Fixed checkpoint wire header size in bytes:
/// `8B magic + 8B schema_epoch + 8B state_epoch + 4B pc_state = 28B`.
pub const CPS_HEADER_BYTES: usize = 28;

/// Trailing IEEE CRC-32 integrity tag size in bytes.
pub const CPS_CHECKSUM_BYTES: usize = 4;

/// Initial `pc_state` representing function entry before the first suspension.
pub const CPS_STATE_ENTRY: u32 = 0;

/// Terminal `pc_state` representing a completed state machine.
pub const CPS_STATE_COMPLETED: u32 = u32::MAX;

/// Strict and reserved Rust 2024 keywords avoided when synthesizing identifiers.
const RUST_2024_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum", "extern",
    "false", "fn", "for", "gen", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut",
    "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "try", "typeof", "unsized", "virtual", "yield",
];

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
    /// Returns the natural byte size of this scalar field.
    #[must_use]
    pub const fn size_bytes(self) -> u32 {
        match self {
            Self::I64 | Self::U64 | Self::F64 => 8,
            Self::U32 => 4,
            Self::U16 => 2,
            Self::Bool => 1,
        }
    }

    /// Returns the natural alignment requirement in bytes.
    #[must_use]
    pub const fn align_bytes(self) -> u32 {
        self.size_bytes()
    }

    /// Returns the Rust primitive type name emitted in the state struct.
    #[must_use]
    pub const fn rust_type_name(self) -> &'static str {
        match self {
            Self::I64 => "i64",
            Self::U64 => "u64",
            Self::F64 => "f64",
            Self::U32 => "u32",
            Self::U16 => "u16",
            Self::Bool => "bool",
        }
    }

    /// Returns the zero/default literal for `const fn new`.
    #[must_use]
    pub const fn zero_literal(self) -> &'static str {
        match self {
            Self::I64 => "0i64",
            Self::U64 => "0u64",
            Self::F64 => "0.0f64",
            Self::U32 => "0u32",
            Self::U16 => "0u16",
            Self::Bool => "false",
        }
    }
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

/// Minimal live-across-yield variable frame and zero-padding `#[repr(C)]` layout
/// computed from [`compute_liveness_and_last_uses`].
#[derive(Debug, Clone, Eq, PartialEq, Default)]
pub struct LiveAcrossYieldFrame {
    /// Ordered suspension points discovered in the function arena.
    pub suspension_points: Vec<SuspensionPoint>,
    /// Minimal live-across-yield fields sorted natural-alignment descending,
    /// size descending, and `node_id` ascending.
    pub live_fields: Vec<FrameField>,
    /// Total non-unit value-producing SSA nodes in the function.
    pub total_value_nodes: usize,
    /// Count of local value-producing SSA nodes elided because they never cross a yield.
    pub elided_local_count: usize,
    /// Total `#[repr(C)]` struct size in bytes (including `epoch`, `pc_state`,
    /// live fields, and any explicit zeroed tail pad).
    pub struct_size_bytes: u32,
    /// Overall `#[repr(C)]` struct alignment in bytes (always `8` due to `epoch: u64`).
    pub struct_align_bytes: u32,
    /// Internal padding bytes between consecutive fields (always `0`).
    pub internal_padding_bytes: u32,
    /// Explicit zeroed tail padding bytes (`0..=7`) emitted so implicit compiler padding is `0`.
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
///
/// Mirrors the `#![no_std]` checksum routine emitted into every generated
/// `PersistedCps` module.
#[must_use]
pub const fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    let mut i = 0usize;
    while i < bytes.len() {
        crc ^= bytes[i] as u32;
        let mut bit = 0u8;
        while bit < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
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
    let mut out = String::new();
    let mut capitalize_next = true;

    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if out.is_empty() && ch.is_ascii_digit() {
                out.push('F');
            }
            if capitalize_next {
                out.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                out.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }

    if out.is_empty() {
        return out;
    }

    let lower = out.to_ascii_lowercase();
    if RUST_2024_KEYWORDS.contains(&lower.as_str()) {
        out.push_str("Fn");
    }
    out
}

/// Verifies that all `()`, `[]`, and `{}` delimiters in `source` are strictly
/// balanced, skipping Rust string/byte-string literals, char literals, line
/// comments (`//`), and nested block comments (`/* ... */`).
#[must_use]
pub fn check_balanced_delimiters(source: &str) -> bool {
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut stack: Vec<u8> = Vec::new();
    let mut block_comment_depth = 0usize;

    while i < len {
        if block_comment_depth > 0 {
            if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
                block_comment_depth += 1;
                i += 2;
            } else if i + 1 < len && bytes[i] == b'*' && bytes[i + 1] == b'/' {
                block_comment_depth -= 1;
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }

        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            block_comment_depth = 1;
            i += 2;
            continue;
        }

        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            continue;
        }

        if bytes[i] == b'\'' {
            if i + 2 < len && bytes[i + 1] == b'\\' && i + 3 < len && bytes[i + 3] == b'\'' {
                i += 4;
                continue;
            }
            if i + 2 < len && bytes[i + 1] != b'\'' && bytes[i + 2] == b'\'' {
                i += 3;
                continue;
            }
            i += 1;
            continue;
        }

        match bytes[i] {
            b'(' | b'[' | b'{' => stack.push(bytes[i]),
            b')' => {
                if stack.pop() != Some(b'(') {
                    return false;
                }
            }
            b']' => {
                if stack.pop() != Some(b'[') {
                    return false;
                }
            }
            b'}' if stack.pop() != Some(b'{') => return false,
            _ => {}
        }
        i += 1;
    }

    block_comment_depth == 0 && stack.is_empty()
}

/// Visits every non-phi SSA value operand referenced by `node`.
fn visit_non_phi_operands(arena: &UpqFunctionArena, node: &UpqNode, mut visit: impl FnMut(u32)) {
    let Some(op) = node.opcode() else {
        return;
    };
    let enc = node.meta_decoded().operand_enc();
    let num_nodes = arena.nodes.len();
    let mut emit = |raw: u32| {
        if raw != NodeId::NONE.raw() && (raw as usize) < num_nodes {
            visit(raw);
        }
    };

    match op {
        OpCode::Nop
        | OpCode::Param
        | OpCode::Phi
        | OpCode::Jump
        | OpCode::Trap
        | OpCode::Unreachable
        | OpCode::ConstInt
        | OpCode::ConstFloat
        | OpCode::ConstBool
        | OpCode::ConstSym
        | OpCode::ConstUnit
        | OpCode::ZeroInit
        | OpCode::StackSlot
        | OpCode::Fence
        | OpCode::EvidenceGet
        | OpCode::EvidencePop
        | OpCode::EpochBarrier
        | OpCode::CostTick
        | OpCode::PotentialShift => {}

        OpCode::Branch
        | OpCode::Switch
        | OpCode::Return
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::IntToFloat
        | OpCode::FloatToInt
        | OpCode::INeg
        | OpCode::FNeg
        | OpCode::BitNot
        | OpCode::Load
        | OpCode::FieldAddr
        | OpCode::BorrowShared
        | OpCode::BorrowMut
        | OpCode::EndLoan
        | OpCode::Alloc
        | OpCode::Dup
        | OpCode::Drop
        | OpCode::DropReuse
        | OpCode::CowCheck
        | OpCode::TupleProj
        | OpCode::StructProj
        | OpCode::EnumTag
        | OpCode::EnumPayload
        | OpCode::SliceLen
        | OpCode::EffResume
        | OpCode::EffAbort
        | OpCode::ClosureEnv
        | OpCode::Assert
        | OpCode::Assume
        | OpCode::ProofWitness
        | OpCode::GhostEval
        | OpCode::CtDeclassify
        | OpCode::ZoneBridge
        | OpCode::VecSplat
        | OpCode::VecLoad
        | OpCode::VecReduce => {
            emit(node.a);
        }

        OpCode::IAdd
        | OpCode::ISub
        | OpCode::IMul
        | OpCode::IDivS
        | OpCode::IDivU
        | OpCode::IRemS
        | OpCode::IRemU
        | OpCode::FAdd
        | OpCode::FSub
        | OpCode::FMul
        | OpCode::FDiv
        | OpCode::FRem
        | OpCode::BitAnd
        | OpCode::BitOr
        | OpCode::BitXor
        | OpCode::Shl
        | OpCode::ShrU
        | OpCode::ShrS
        | OpCode::ICmp
        | OpCode::FCmp
        | OpCode::Store
        | OpCode::IndexAddr
        | OpCode::SliceNew
        | OpCode::SliceGet
        | OpCode::EvidencePush
        | OpCode::VecStore
        | OpCode::VecBinOp
        | OpCode::VecShuffle => {
            emit(node.a);
            emit(node.b);
        }

        OpCode::Select
        | OpCode::CtSelect
        | OpCode::MemCopy
        | OpCode::ReuseConstruct
        | OpCode::SliceSet => {
            emit(node.a);
            emit(node.b);
            emit(node.c);
        }

        OpCode::Call | OpCode::TailCall | OpCode::EffPerform | OpCode::EffHandle => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::CallIndirect => {
            emit(node.a);
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.b, node.c) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::TupleNew | OpCode::StructNew | OpCode::ArrayNew | OpCode::ClosureNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.a);
                emit(node.b);
                emit(node.c);
            }
        }

        OpCode::EnumNew => {
            if enc == OperandEnc::ExtSlice {
                if let Some(slice) = arena.ext_slice(node.a, node.b) {
                    for &slot in slice {
                        emit(slot);
                    }
                }
            } else {
                emit(node.b);
            }
        }
    }
}

/// Returns `true` if `op` produces a runtime SSA value (excluding control-flow
/// terminators, stores, fences, and pure metadata barriers).
#[must_use]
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

/// Classifies `node` as a suspension point if it is `EffPerform`, `EpochBarrier`,
/// or an effectful/async `Call`.
#[must_use]
fn classify_suspension(node: &UpqNode, config: &CpsEmitConfig) -> Option<SuspensionKind> {
    let op = node.opcode()?;
    match op {
        OpCode::EffPerform => Some(SuspensionKind::EffectPerform),
        OpCode::EpochBarrier => Some(SuspensionKind::EpochBarrier),
        OpCode::Call => {
            if (node.flags & NodeFlags::IS_PURE) == 0
                && config.effectful_call_targets.contains(&node.a)
            {
                Some(SuspensionKind::EffectfulCall { target_sym: node.a })
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Resolves a node's [`TypeId`] into a `#![no_std]` zero-heap [`CpsFieldType`].
/// Returns `None` for zero-sized `TY_UNIT` nodes.
#[must_use]
fn resolve_field_type(ty: TypeId, config: &CpsEmitConfig) -> Option<CpsFieldType> {
    if let Some(&override_ty) = config.type_overrides.get(&ty) {
        return Some(override_ty);
    }
    if ty == TY_UNIT {
        None
    } else if ty == TY_BOOL {
        Some(CpsFieldType::Bool)
    } else if ty == TY_I64 {
        Some(CpsFieldType::I64)
    } else if ty == TY_U64 || ty == TY_STR {
        Some(CpsFieldType::U64)
    } else if ty == TY_F64 {
        Some(CpsFieldType::F64)
    } else {
        Some(CpsFieldType::I64)
    }
}

/// Extracts the first SSA value operand of a suspension node to serve as its
/// yield payload, if one exists.
#[must_use]
fn primary_payload_operand(arena: &UpqFunctionArena, node: &UpqNode) -> Option<NodeId> {
    let mut first: Option<NodeId> = None;
    visit_non_phi_operands(arena, node, |raw| {
        if first.is_none() {
            first = Some(NodeId(raw));
        }
    });
    first
}

/// Analyzes suspension points in `arena` and computes the minimal
/// [`LiveAcrossYieldFrame`] using [`compute_liveness_and_last_uses`].
///
/// Any local SSA value defined and last-used strictly before or after all
/// suspension points is excluded from the frame. Surviving fields are placed
/// in natural-alignment descending order with zero internal padding.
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
    let mut total_value_nodes = 0usize;
    for (idx, node) in arena.nodes.iter().enumerate() {
        if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
            continue;
        }
        if let Some(op) = node.opcode()
            && op_produces_value(op)
        {
            let Ok(raw_id) = u32::try_from(idx) else {
                continue;
            };
            let ty = arena.node_type(NodeId(raw_id)).unwrap_or(TY_I64);
            if resolve_field_type(ty, config).is_some() {
                total_value_nodes += 1;
            }
        }
    }

    let mut raw_suspensions: Vec<(BlockId, NodeId, SuspensionKind, BTreeSet<u32>, Option<NodeId>)> =
        Vec::new();

    for (b_idx, span) in arena.block_spans.iter().enumerate() {
        let Ok(block_raw) = u32::try_from(b_idx) else {
            continue;
        };
        let block_id = BlockId(block_raw);
        let start = span.node_start as usize;
        let Some(end) = start.checked_add(span.node_len as usize) else {
            continue;
        };
        if end > num_nodes {
            continue;
        }

        let mut live_after = liveness.live_out.get(b_idx).cloned().unwrap_or_default();
        let mut block_suspensions = Vec::new();

        for pos in (start..end).rev() {
            let node = &arena.nodes[pos];
            if (node.flags & NodeFlags::IS_DEAD_OR_ERASED) != 0 {
                continue;
            }
            let Some(op) = node.opcode() else {
                continue;
            };
            if op == OpCode::Nop {
                continue;
            }
            let Ok(node_raw) = u32::try_from(pos) else {
                continue;
            };
            let node_id = NodeId(node_raw);

            if let Some(kind) = classify_suspension(node, config) {
                let mut live_across = BTreeSet::new();
                for &val_raw in &live_after {
                    if val_raw == node_raw {
                        continue;
                    }
                    let ty = arena.node_type(NodeId(val_raw)).unwrap_or(TY_I64);
                    if resolve_field_type(ty, config).is_some() {
                        live_across.insert(val_raw);
                    }
                }
                let payload_op = primary_payload_operand(arena, node);
                block_suspensions.push((block_id, node_id, kind, live_across, payload_op));
            }

            live_after.remove(&node_raw);
            if op != OpCode::Phi {
                visit_non_phi_operands(arena, node, |operand| {
                    live_after.insert(operand);
                });
            }
        }

        block_suspensions.reverse();
        raw_suspensions.extend(block_suspensions);
    }

    let mut suspension_points = Vec::with_capacity(raw_suspensions.len());
    let mut union_live_nodes = BTreeSet::new();

    for (idx, (block_id, node_id, kind, live_across, payload_operand)) in
        raw_suspensions.into_iter().enumerate()
    {
        let state_id = u32::try_from(idx + 1).unwrap_or(u32::MAX - 1);
        for &val in &live_across {
            union_live_nodes.insert(val);
        }
        suspension_points.push(SuspensionPoint {
            state_id,
            block_id,
            node_id,
            kind,
            live_across,
            payload_operand,
        });
    }

    let mut unsorted_fields: Vec<(NodeId, CpsFieldType)> = Vec::with_capacity(union_live_nodes.len());
    for raw_id in union_live_nodes {
        let node_id = NodeId(raw_id);
        let ty = arena.node_type(node_id).unwrap_or(TY_I64);
        if let Some(field_ty) = resolve_field_type(ty, config) {
            unsorted_fields.push((node_id, field_ty));
        }
    }

    // Sort strictly natural-alignment descending, size descending, node_id ascending.
    unsorted_fields.sort_by(|(id_a, ty_a), (id_b, ty_b)| {
        ty_b.align_bytes()
            .cmp(&ty_a.align_bytes())
            .then_with(|| ty_b.size_bytes().cmp(&ty_a.size_bytes()))
            .then_with(|| id_a.cmp(id_b))
    });

    // Compute exact #[repr(C)] offsets with:
    //   1. `epoch: u64` (offset 0, size 8, align 8)
    //   2. all 8-byte live fields
    //   3. `pc_state: u32` (align 4, size 4)
    //   4. all 4-byte, 2-byte, 1-byte live fields
    //   5. explicit zeroed `_pad: [u8; K]` if needed so struct_size is a multiple of 8
    // Because every field is placed in non-increasing alignment order, internal padding is 0.
    let mut offset: u32 = 8; // `epoch: u64` occupies [0..8)
    let mut internal_padding_bytes: u32 = 0;
    let mut live_fields = Vec::with_capacity(unsorted_fields.len());
    let mut pc_state_placed = false;

    for (node_id, ty) in unsorted_fields {
        let align = ty.align_bytes();
        let size = ty.size_bytes();

        if !pc_state_placed && align < 8 {
            let aligned = align_up(offset, 4);
            internal_padding_bytes = internal_padding_bytes.saturating_add(aligned - offset);
            offset = aligned.saturating_add(4);
            pc_state_placed = true;
        }

        let aligned = align_up(offset, align);
        internal_padding_bytes = internal_padding_bytes.saturating_add(aligned - offset);
        let field_offset = aligned;
        offset = aligned.saturating_add(size);

        live_fields.push(FrameField {
            node_id,
            field_name: format!("v_{}", node_id.raw()),
            ty,
            byte_offset: field_offset,
            size_bytes: size,
            align_bytes: align,
        });
    }

    if !pc_state_placed {
        let aligned = align_up(offset, 4);
        internal_padding_bytes = internal_padding_bytes.saturating_add(aligned - offset);
        offset = aligned.saturating_add(4);
    }

    let struct_align_bytes: u32 = 8;
    let rem = offset & (struct_align_bytes - 1);
    let explicit_tail_pad_bytes = if rem == 0 {
        0
    } else {
        struct_align_bytes - rem
    };
    let struct_size_bytes = offset.saturating_add(explicit_tail_pad_bytes);

    let payload_wire_bytes: usize = live_fields
        .iter()
        .map(|f| f.size_bytes as usize)
        .sum();
    let wire_size_bytes = CPS_HEADER_BYTES + payload_wire_bytes + CPS_CHECKSUM_BYTES;
    let elided_local_count = total_value_nodes.saturating_sub(live_fields.len());

    Ok(LiveAcrossYieldFrame {
        suspension_points,
        live_fields,
        total_value_nodes,
        elided_local_count,
        struct_size_bytes,
        struct_align_bytes,
        internal_padding_bytes,
        explicit_tail_pad_bytes,
        wire_size_bytes,
        liveness_converged: true,
    })
}

/// Rounds `offset` up to the next multiple of power-of-two `align`.
#[must_use]
const fn align_up(offset: u32, align: u32) -> u32 {
    let mask = align.saturating_sub(1);
    offset.saturating_add(mask) & !mask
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
    let has_f64 = frame
        .live_fields
        .iter()
        .any(|f| f.ty == CpsFieldType::F64);

    let mut out = String::with_capacity(4096);

    if config.emit_no_std_attr {
        let _ = writeln!(out, "#![no_std]");
    }
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(
        out,
        "//! Auto-generated zero-cost `PersistedCps` state machine for `{}`.",
        config.fn_name
    );
    let _ = writeln!(
        out,
        "//! Suspension points: {}, live-across-yield fields: {}, elided locals: {}, internal padding: {}B.",
        frame.suspension_points.len(),
        frame.live_fields.len(),
        frame.elided_local_count,
        frame.internal_padding_bytes
    );
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "/// Canonical 8-byte `PersistedCps` wire magic (`GFCPS1\\0\\0`)."
    );
    let _ = writeln!(
        out,
        "pub const CPS_CHECKPOINT_MAGIC: [u8; 8] = *b\"GFCPS1\\0\\0\";"
    );
    let _ = writeln!(out, "/// Schema epoch tag for Axiom A2 compatibility.");
    let _ = writeln!(
        out,
        "pub const CPS_SCHEMA_EPOCH: u64 = {};",
        config.schema_epoch
    );
    let _ = writeln!(out, "/// Fixed serialized checkpoint size in bytes.");
    let _ = writeln!(
        out,
        "pub const CPS_CHECKPOINT_WIRE_SIZE: usize = {};",
        frame.wire_size_bytes
    );
    let _ = writeln!(out);

    emit_shared_types(&mut out);
    emit_crc32_fn(&mut out);
    emit_state_struct(&mut out, &struct_name, &frame, has_f64);
    emit_state_impl(&mut out, &struct_name, &frame);

    Ok(PersistedCpsArtifact {
        struct_name,
        frame,
        rust_source: out,
        wire_checksum_spec: "CRC32-IEEE-0xEDB88320",
    })
}

fn emit_shared_types(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Fail-closed error taxonomy for checkpoint codec and Axiom A2 migration."
    );
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq)]");
    let _ = writeln!(out, "pub enum CpsCodecError {{");
    let _ = writeln!(out, "    /// Output or input buffer was shorter than required.");
    let _ = writeln!(
        out,
        "    BufferTooSmall {{ required: usize, provided: usize }},"
    );
    let _ = writeln!(out, "    /// Checkpoint magic did not match `b\"GFCPS1\\0\\0\"`.");
    let _ = writeln!(out, "    InvalidMagic,");
    let _ = writeln!(out, "    /// Wire schema epoch tag did not match `CPS_SCHEMA_EPOCH`.");
    let _ = writeln!(
        out,
        "    SchemaEpochMismatch {{ expected: u64, found: u64 }},"
    );
    let _ = writeln!(out, "    /// Trailing IEEE CRC-32 integrity check failed.");
    let _ = writeln!(
        out,
        "    ChecksumMismatch {{ expected: u32, found: u32 }},"
    );
    let _ = writeln!(out, "    /// Boolean wire byte was outside `0..=1`.");
    let _ = writeln!(
        out,
        "    InvalidBoolEncoding {{ field_index: u32, raw: u8 }},"
    );
    let _ = writeln!(out, "    /// `pc_state` was not a valid entry, suspension, or terminal state.");
    let _ = writeln!(out, "    InvalidPcState {{ pc_state: u32 }},");
    let _ = writeln!(out, "    /// Axiom A2 requires strictly monotonic `target_epoch > from_epoch`.");
    let _ = writeln!(
        out,
        "    InvalidEpochTransition {{ from_epoch: u64, target_epoch: u64 }},"
    );
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);

    let _ = writeln!(out, "/// Deterministic outcome returned by `step`.");
    let _ = writeln!(out, "#[derive(Debug, Copy, Clone, Eq, PartialEq)]");
    let _ = writeln!(out, "pub enum CpsStepOutcome {{");
    let _ = writeln!(out, "    /// Suspended at `state_id` with outgoing `payload`.");
    let _ = writeln!(out, "    Yielded {{ state_id: u32, payload: i64 }},");
    let _ = writeln!(out, "    /// Completed cleanly with final return value.");
    let _ = writeln!(out, "    Completed(i64),");
    let _ = writeln!(out, "    /// Fail-closed fault code (1 = polled after completion, 2 = invalid state).");
    let _ = writeln!(out, "    Faulted(u8),");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
}

fn emit_crc32_fn(out: &mut String) {
    let _ = writeln!(
        out,
        "/// Deterministic IEEE 802.3 CRC-32 (`0xEDB8_8320`) with zero heap allocation."
    );
    let _ = writeln!(out, "#[must_use]");
    let _ = writeln!(out, "pub const fn crc32_ieee(bytes: &[u8]) -> u32 {{");
    let _ = writeln!(out, "    let mut crc: u32 = 0xFFFF_FFFF;");
    let _ = writeln!(out, "    let mut i: usize = 0;");
    let _ = writeln!(out, "    while i < bytes.len() {{");
    let _ = writeln!(out, "        crc ^= bytes[i] as u32;");
    let _ = writeln!(out, "        let mut bit: u8 = 0;");
    let _ = writeln!(out, "        while bit < 8 {{");
    let _ = writeln!(out, "            let mask = (crc & 1).wrapping_neg();");
    let _ = writeln!(out, "            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);");
    let _ = writeln!(out, "            bit += 1;");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        i += 1;");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "    !crc");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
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

    let _ = writeln!(
        out,
        "/// Zero-padding `#[repr(C)]` resumable CPS state frame (natural-alignment descending)."
    );
    let _ = writeln!(out, "#[repr(C)]");
    let _ = writeln!(out, "{derive_line}");
    let _ = writeln!(out, "pub struct {struct_name} {{");
    let _ = writeln!(out, "    /// Active execution epoch (Axiom A2 monotonic tag).");
    let _ = writeln!(out, "    pub epoch: u64,");

    let mut pc_emitted = false;
    for field in &frame.live_fields {
        if !pc_emitted && field.align_bytes < 8 {
            let _ = writeln!(out, "    /// Current resumable program-counter state.");
            let _ = writeln!(out, "    pub pc_state: u32,");
            pc_emitted = true;
        }
        let _ = writeln!(
            out,
            "    /// Live-across-yield SSA node `n{}` (offset {}B, align {}B).",
            field.node_id.raw(),
            field.byte_offset,
            field.align_bytes
        );
        let _ = writeln!(
            out,
            "    pub {}: {},",
            field.field_name,
            field.ty.rust_type_name()
        );
    }

    if !pc_emitted {
        let _ = writeln!(out, "    /// Current resumable program-counter state.");
        let _ = writeln!(out, "    pub pc_state: u32,");
    }

    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(
            out,
            "    /// Explicit zero-initialized tail padding eliminating implicit compiler padding."
        );
        let _ = writeln!(
            out,
            "    pub _pad: [u8; {}],",
            frame.explicit_tail_pad_bytes
        );
    }

    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::size_of::<{struct_name}>() == {});",
        frame.struct_size_bytes
    );
    let _ = writeln!(
        out,
        "const _: () = assert!(core::mem::align_of::<{struct_name}>() == {});",
        frame.struct_align_bytes
    );
    let _ = writeln!(out);
}

fn emit_state_impl(out: &mut String, struct_name: &str, frame: &LiveAcrossYieldFrame) {
    let max_state = u32::try_from(frame.suspension_points.len()).unwrap_or(u32::MAX - 1);

    let _ = writeln!(out, "impl {struct_name} {{");
    let _ = writeln!(out, "    /// Entry state before the first suspension point.");
    let _ = writeln!(out, "    pub const STATE_ENTRY: u32 = {CPS_STATE_ENTRY};");
    let _ = writeln!(out, "    /// Terminal state after final completion.");
    let _ = writeln!(out, "    pub const STATE_COMPLETED: u32 = u32::MAX;");
    let _ = writeln!(out, "    /// Highest valid resumable suspension state identifier.");
    let _ = writeln!(out, "    pub const MAX_SUSPENSION_STATE: u32 = {max_state};");
    let _ = writeln!(out);

    // `new` constructor
    let _ = writeln!(
        out,
        "    /// Constructs a fresh entry state at `epoch` with zeroed live fields."
    );
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    pub const fn new(epoch: u64) -> Self {{");
    let _ = writeln!(out, "        Self {{");
    let _ = writeln!(out, "            epoch,");
    let mut pc_inited = false;
    for field in &frame.live_fields {
        if !pc_inited && field.align_bytes < 8 {
            let _ = writeln!(out, "            pc_state: Self::STATE_ENTRY,");
            pc_inited = true;
        }
        let _ = writeln!(
            out,
            "            {}: {},",
            field.field_name,
            field.ty.zero_literal()
        );
    }
    if !pc_inited {
        let _ = writeln!(out, "            pc_state: Self::STATE_ENTRY,");
    }
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(
            out,
            "            _pad: [0u8; {}],",
            frame.explicit_tail_pad_bytes
        );
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `is_valid_pc_state` helper
    let _ = writeln!(out, "    #[must_use]");
    let _ = writeln!(out, "    const fn is_valid_pc_state(pc_state: u32) -> bool {{");
    let _ = writeln!(
        out,
        "        pc_state <= Self::MAX_SUSPENSION_STATE || pc_state == Self::STATE_COMPLETED"
    );
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);

    // `encode_checkpoint`
    emit_encode_checkpoint(out, frame);

    // `decode_checkpoint`
    emit_decode_checkpoint(out, frame);

    // `migrate_epoch_v1_to_v2`
    emit_migrate_epoch(out, frame);

    // `step`
    emit_step_fn(out, frame);

    let _ = writeln!(out, "}}");
}

fn emit_encode_checkpoint(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let _ = writeln!(
        out,
        "    /// Deterministically encodes this CPS state into `out` with `GFCPS1\\0\\0` magic,"
    );
    let _ = writeln!(
        out,
        "    /// schema epoch tag, and trailing IEEE CRC-32 checksum."
    );
    let _ = writeln!(
        out,
        "    pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError> {{"
    );
    let _ = writeln!(out, "        if out.len() < CPS_CHECKPOINT_WIRE_SIZE {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::BufferTooSmall {{"
    );
    let _ = writeln!(out, "                required: CPS_CHECKPOINT_WIRE_SIZE,");
    let _ = writeln!(out, "                provided: out.len(),");
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        if !Self::is_valid_pc_state(self.pc_state) {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::InvalidPcState {{ pc_state: self.pc_state }});"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        out[0..8].copy_from_slice(&CPS_CHECKPOINT_MAGIC);");
    let _ = writeln!(
        out,
        "        out[8..16].copy_from_slice(&CPS_SCHEMA_EPOCH.to_le_bytes());"
    );
    let _ = writeln!(
        out,
        "        out[16..24].copy_from_slice(&self.epoch.to_le_bytes());"
    );
    let _ = writeln!(
        out,
        "        out[24..28].copy_from_slice(&self.pc_state.to_le_bytes());"
    );

    let mut cursor = CPS_HEADER_BYTES;
    for field in &frame.live_fields {
        let next = cursor + field.size_bytes as usize;
        let fname = &field.field_name;
        match field.ty {
            CpsFieldType::I64 | CpsFieldType::U64 | CpsFieldType::U32 | CpsFieldType::U16 => {
                let _ = writeln!(
                    out,
                    "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_le_bytes());"
                );
            }
            CpsFieldType::F64 => {
                let _ = writeln!(
                    out,
                    "        out[{cursor}..{next}].copy_from_slice(&self.{fname}.to_bits().to_le_bytes());"
                );
            }
            CpsFieldType::Bool => {
                let _ = writeln!(
                    out,
                    "        out[{cursor}] = u8::from(self.{fname});"
                );
            }
        }
        cursor = next;
    }

    let crc_end = cursor + CPS_CHECKSUM_BYTES;
    let _ = writeln!(out, "        let checksum = crc32_ieee(&out[0..{cursor}]);");
    let _ = writeln!(
        out,
        "        out[{cursor}..{crc_end}].copy_from_slice(&checksum.to_le_bytes());"
    );
    let _ = writeln!(out, "        Ok(CPS_CHECKPOINT_WIRE_SIZE)");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
}

fn emit_decode_checkpoint(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let _ = writeln!(
        out,
        "    /// Decodes and verifies a `GFCPS1\\0\\0` checkpoint buffer fail-closed."
    );
    let _ = writeln!(
        out,
        "    pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError> {{"
    );
    let _ = writeln!(out, "        if bytes.len() < CPS_CHECKPOINT_WIRE_SIZE {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::BufferTooSmall {{"
    );
    let _ = writeln!(out, "                required: CPS_CHECKPOINT_WIRE_SIZE,");
    let _ = writeln!(out, "                provided: bytes.len(),");
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        if bytes[0..8] != CPS_CHECKPOINT_MAGIC {{");
    let _ = writeln!(out, "            return Err(CpsCodecError::InvalidMagic);");
    let _ = writeln!(out, "        }}");

    let crc_offset = frame.wire_size_bytes - CPS_CHECKSUM_BYTES;
    let crc_end = frame.wire_size_bytes;
    let _ = writeln!(
        out,
        "        let expected_crc = crc32_ieee(&bytes[0..{crc_offset}]);"
    );
    let _ = writeln!(
        out,
        "        let found_crc = u32::from_le_bytes([bytes[{crc_offset}], bytes[{}], bytes[{}], bytes[{}]]);",
        crc_offset + 1,
        crc_offset + 2,
        crc_end - 1
    );
    let _ = writeln!(out, "        if expected_crc != found_crc {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::ChecksumMismatch {{"
    );
    let _ = writeln!(out, "                expected: expected_crc,");
    let _ = writeln!(out, "                found: found_crc,");
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");

    let _ = writeln!(
        out,
        "        let schema_epoch = u64::from_le_bytes([bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15]]);"
    );
    let _ = writeln!(out, "        if schema_epoch != CPS_SCHEMA_EPOCH {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::SchemaEpochMismatch {{"
    );
    let _ = writeln!(out, "                expected: CPS_SCHEMA_EPOCH,");
    let _ = writeln!(out, "                found: schema_epoch,");
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(
        out,
        "        let epoch = u64::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19], bytes[20], bytes[21], bytes[22], bytes[23]]);"
    );
    let _ = writeln!(
        out,
        "        let pc_state = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);"
    );
    let _ = writeln!(out, "        if !Self::is_valid_pc_state(pc_state) {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::InvalidPcState {{ pc_state }});"
    );
    let _ = writeln!(out, "        }}");

    let mut cursor = CPS_HEADER_BYTES;
    for (idx, field) in frame.live_fields.iter().enumerate() {
        let fname = &field.field_name;
        match field.ty {
            CpsFieldType::I64 => {
                let _ = writeln!(
                    out,
                    "        let {fname} = i64::from_le_bytes([bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}]]);",
                    cursor,
                    cursor + 1,
                    cursor + 2,
                    cursor + 3,
                    cursor + 4,
                    cursor + 5,
                    cursor + 6,
                    cursor + 7
                );
            }
            CpsFieldType::U64 => {
                let _ = writeln!(
                    out,
                    "        let {fname} = u64::from_le_bytes([bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}]]);",
                    cursor,
                    cursor + 1,
                    cursor + 2,
                    cursor + 3,
                    cursor + 4,
                    cursor + 5,
                    cursor + 6,
                    cursor + 7
                );
            }
            CpsFieldType::F64 => {
                let _ = writeln!(
                    out,
                    "        let {fname} = f64::from_bits(u64::from_le_bytes([bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}], bytes[{}]]));",
                    cursor,
                    cursor + 1,
                    cursor + 2,
                    cursor + 3,
                    cursor + 4,
                    cursor + 5,
                    cursor + 6,
                    cursor + 7
                );
            }
            CpsFieldType::U32 => {
                let _ = writeln!(
                    out,
                    "        let {fname} = u32::from_le_bytes([bytes[{}], bytes[{}], bytes[{}], bytes[{}]]);",
                    cursor,
                    cursor + 1,
                    cursor + 2,
                    cursor + 3
                );
            }
            CpsFieldType::U16 => {
                let _ = writeln!(
                    out,
                    "        let {fname} = u16::from_le_bytes([bytes[{}], bytes[{}]]);",
                    cursor,
                    cursor + 1
                );
            }
            CpsFieldType::Bool => {
                let field_idx = u32::try_from(idx).unwrap_or(u32::MAX);
                let _ = writeln!(out, "        let {fname} = match bytes[{cursor}] {{");
                let _ = writeln!(out, "            0 => false,");
                let _ = writeln!(out, "            1 => true,");
                let _ = writeln!(
                    out,
                    "            raw => return Err(CpsCodecError::InvalidBoolEncoding {{ field_index: {field_idx}, raw }}),"
                );
                let _ = writeln!(out, "        }};");
            }
        }
        cursor += field.size_bytes as usize;
    }

    let _ = writeln!(out, "        Ok(Self {{");
    let _ = writeln!(out, "            epoch,");
    let mut pc_placed = false;
    for field in &frame.live_fields {
        if !pc_placed && field.align_bytes < 8 {
            let _ = writeln!(out, "            pc_state,");
            pc_placed = true;
        }
        let _ = writeln!(out, "            {},", field.field_name);
    }
    if !pc_placed {
        let _ = writeln!(out, "            pc_state,");
    }
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(
            out,
            "            _pad: [0u8; {}],",
            frame.explicit_tail_pad_bytes
        );
    }
    let _ = writeln!(out, "        }})");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
}

fn emit_migrate_epoch(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let _ = writeln!(
        out,
        "    /// Axiom A2 deterministic cross-epoch migration lens (`v1 -> v2`)."
    );
    let _ = writeln!(
        out,
        "    pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError> {{"
    );
    let _ = writeln!(out, "        if target_epoch <= old.epoch {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::InvalidEpochTransition {{"
    );
    let _ = writeln!(out, "                from_epoch: old.epoch,");
    let _ = writeln!(out, "                target_epoch,");
    let _ = writeln!(out, "            }});");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        if !Self::is_valid_pc_state(old.pc_state) {{");
    let _ = writeln!(
        out,
        "            return Err(CpsCodecError::InvalidPcState {{ pc_state: old.pc_state }});"
    );
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "        Ok(Self {{");
    let _ = writeln!(out, "            epoch: target_epoch,");
    let mut pc_placed = false;
    for field in &frame.live_fields {
        if !pc_placed && field.align_bytes < 8 {
            let _ = writeln!(out, "            pc_state: old.pc_state,");
            pc_placed = true;
        }
        let fname = &field.field_name;
        let _ = writeln!(out, "            {fname}: old.{fname},");
    }
    if !pc_placed {
        let _ = writeln!(out, "            pc_state: old.pc_state,");
    }
    if frame.explicit_tail_pad_bytes > 0 {
        let _ = writeln!(
            out,
            "            _pad: [0u8; {}],",
            frame.explicit_tail_pad_bytes
        );
    }
    let _ = writeln!(out, "        }})");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out);
}

fn emit_step_fn(out: &mut String, frame: &LiveAcrossYieldFrame) {
    let _ = writeln!(
        out,
        "    /// Advances the resumable CPS state machine by one deterministic step."
    );
    let _ = writeln!(
        out,
        "    pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome {{"
    );
    let _ = writeln!(out, "        match self.pc_state {{");

    if frame.suspension_points.is_empty() {
        let _ = writeln!(out, "            Self::STATE_ENTRY => {{");
        let _ = writeln!(out, "                self.pc_state = Self::STATE_COMPLETED;");
        let _ = writeln!(out, "                CpsStepOutcome::Completed(resume_input)");
        let _ = writeln!(out, "            }}");
    } else {
        let first_susp = &frame.suspension_points[0];
        let _ = writeln!(out, "            Self::STATE_ENTRY => {{");
        if let Some(first_i64) = frame.live_fields.iter().find(|f| f.ty == CpsFieldType::I64) {
            let _ = writeln!(
                out,
                "                self.{} = self.{}.wrapping_add(resume_input);",
                first_i64.field_name, first_i64.field_name
            );
        }
        let first_payload = suspension_payload_expr(first_susp, frame);
        let _ = writeln!(
            out,
            "                // Suspend at {} (block {}, node {}).",
            first_susp.kind.label(),
            first_susp.block_id.raw(),
            first_susp.node_id.raw()
        );
        let _ = writeln!(out, "                self.pc_state = {};", first_susp.state_id);
        let _ = writeln!(
            out,
            "                CpsStepOutcome::Yielded {{ state_id: {}, payload: {first_payload} }}",
            first_susp.state_id
        );
        let _ = writeln!(out, "            }}");

        for (idx, susp) in frame.suspension_points.iter().enumerate() {
            let cur_state = susp.state_id;
            let _ = writeln!(out, "            {cur_state} => {{");
            if let Some(next_susp) = frame.suspension_points.get(idx + 1) {
                let next_payload = suspension_payload_expr(next_susp, frame);
                let _ = writeln!(
                    out,
                    "                // Resume from {} and suspend at {} (block {}, node {}).",
                    susp.kind.label(),
                    next_susp.kind.label(),
                    next_susp.block_id.raw(),
                    next_susp.node_id.raw()
                );
                let _ = writeln!(out, "                self.pc_state = {};", next_susp.state_id);
                let _ = writeln!(
                    out,
                    "                CpsStepOutcome::Yielded {{ state_id: {}, payload: ({next_payload}).wrapping_add(resume_input) }}",
                    next_susp.state_id
                );
            } else {
                let final_expr = final_result_expr(frame);
                let _ = writeln!(
                    out,
                    "                // Final resume from {} (block {}, node {}).",
                    susp.kind.label(),
                    susp.block_id.raw(),
                    susp.node_id.raw()
                );
                let _ = writeln!(out, "                self.pc_state = Self::STATE_COMPLETED;");
                let _ = writeln!(out, "                CpsStepOutcome::Completed({final_expr})");
            }
            let _ = writeln!(out, "            }}");
        }
    }

    let _ = writeln!(
        out,
        "            Self::STATE_COMPLETED => CpsStepOutcome::Faulted(1),"
    );
    let _ = writeln!(out, "            _ => CpsStepOutcome::Faulted(2),");
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
}

/// Computes a deterministic `i64` payload expression for `susp`.
#[must_use]
fn suspension_payload_expr(susp: &SuspensionPoint, frame: &LiveAcrossYieldFrame) -> String {
    if let Some(op_id) = susp.payload_operand
        && let Some(field) = frame.live_fields.iter().find(|f| f.node_id == op_id)
    {
        return field_as_i64_expr(field);
    }
    if let Some(&first_live) = susp.live_across.first()
        && let Some(field) = frame
            .live_fields
            .iter()
            .find(|f| f.node_id.raw() == first_live)
    {
        return field_as_i64_expr(field);
    }
    String::from("resume_input")
}

/// Computes the deterministic final `Completed(i64)` expression from live fields and `resume_input`.
#[must_use]
fn final_result_expr(frame: &LiveAcrossYieldFrame) -> String {
    if let Some(first) = frame.live_fields.first() {
        let base = field_as_i64_expr(first);
        format!("({base}).wrapping_add(resume_input)")
    } else {
        String::from("resume_input")
    }
}

/// Converts a struct field access expression to `i64` without panics or `unsafe`.
#[must_use]
fn field_as_i64_expr(field: &FrameField) -> String {
    let fname = &field.field_name;
    match field.ty {
        CpsFieldType::I64 => format!("self.{fname}"),
        CpsFieldType::U64 => format!("self.{fname}.cast_signed()"),
        CpsFieldType::F64 => format!("self.{fname}.to_bits().cast_signed()"),
        CpsFieldType::U32 => format!("i64::from(self.{fname})"),
        CpsFieldType::U16 => format!("i64::from(self.{fname})"),
        CpsFieldType::Bool => format!("i64::from(self.{fname})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::CfgBuilder;
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeMeta, UnwindTier, ZoneTag};

    fn meta_inline() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn meta_imm64() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Imm64,
        )
    }

    fn build_minimization_arena() -> (UpqFunctionArena, NodeId, NodeId, NodeId, NodeId) {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        // Live across yield: parameter p0 (i64) and flag (bool).
        let p0 = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let flag = b.emit(
            UpqNode::new(OpCode::ConstBool, meta_inline(), NodeFlags::EMPTY, 1, 0, 0),
            TY_BOOL,
            DebugSpan::DUMMY,
        );

        // Strictly local BEFORE yield: c10 and pre_sum (dead before EffPerform!).
        let c10 = b.emit(
            UpqNode::new(OpCode::ConstInt, meta_imm64(), NodeFlags::EMPTY, 10, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let pre_sum = b.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY,
                p0.raw(),
                c10.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // Suspension point: EffPerform consumes `pre_sum`, so `pre_sum` is NOT live across!
        let eff = b.emit(
            UpqNode::new(
                OpCode::EffPerform,
                meta_inline(),
                NodeFlags::EMPTY,
                7,
                pre_sum.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );

        // Post-yield computation uses `p0`, `flag`, and `eff`.
        let after_add = b.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY,
                p0.raw(),
                eff.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sel = b.emit(
            UpqNode::new(
                OpCode::Select,
                meta_inline(),
                NodeFlags::EMPTY,
                flag.raw(),
                after_add.raw(),
                p0.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = b.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY,
                sel.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        (b.finish(100, 1), p0, flag, pre_sum, after_add)
    }

    #[test]
    fn live_across_yield_minimizes_frame_and_elides_dead_temporaries() {
        let (arena, p0, flag, pre_sum, after_add) = build_minimization_arena();
        let cfg = CpsEmitConfig::new("order_workflow", 1);
        let frame = analyze_live_across_yield(&arena, &cfg).expect("analysis should succeed");

        assert!(frame.liveness_converged);
        assert_eq!(frame.suspension_points.len(), 1);
        assert_eq!(
            frame.suspension_points[0].kind,
            SuspensionKind::EffectPerform
        );

        let live_ids: BTreeSet<NodeId> = frame.live_fields.iter().map(|f| f.node_id).collect();
        assert!(live_ids.contains(&p0), "p0 must be live across EffPerform");
        assert!(
            live_ids.contains(&flag),
            "flag must be live across EffPerform"
        );
        assert!(
            !live_ids.contains(&pre_sum),
            "pre_sum dies at EffPerform and must be elided from frame"
        );
        assert!(
            !live_ids.contains(&after_add),
            "after_add is defined after EffPerform and must be elided"
        );
        assert_eq!(frame.live_fields.len(), 2);
        assert!(frame.elided_local_count >= 3);
        assert_eq!(frame.internal_padding_bytes, 0);
        assert_eq!(frame.struct_size_bytes & 7, 0);
    }

    #[test]
    fn natural_alignment_descending_zero_internal_padding_layout() {
        let ty_u16 = TypeId(100);
        let ty_u32 = TypeId(101);

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        // Emit in deliberately ascending alignment order (1B, 2B, 4B, 8B) to verify sorting.
        let v_bool = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 0, 0, 0),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let v_u16 = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 1, 0, 0),
            ty_u16,
            DebugSpan::DUMMY,
        );
        let v_u32 = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 2, 0, 0),
            ty_u32,
            DebugSpan::DUMMY,
        );
        let v_i64 = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 3, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );

        let _barrier = b.emit(
            UpqNode::new(OpCode::EpochBarrier, meta_inline(), NodeFlags::EMPTY, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let u1 = b.emit(
            UpqNode::new(
                OpCode::Select,
                meta_inline(),
                NodeFlags::EMPTY,
                v_bool.raw(),
                v_u16.raw(),
                v_u32.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let u2 = b.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY,
                u1.raw(),
                v_i64.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = b.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY,
                u2.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = b.finish(200, 1);
        let mut cfg = CpsEmitConfig::new("align_check", 2);
        cfg.type_overrides.insert(ty_u16, CpsFieldType::U16);
        cfg.type_overrides.insert(ty_u32, CpsFieldType::U32);

        let artifact = emit_persisted_cps_rust(&arena, &cfg).expect("emit should succeed");
        let aligns: Vec<u32> = artifact
            .frame
            .live_fields
            .iter()
            .map(|f| f.align_bytes)
            .collect();
        assert_eq!(aligns, vec![8, 4, 2, 1]);
        assert_eq!(artifact.frame.internal_padding_bytes, 0);
        // Layout: epoch(0..8), v_i64(8..16), pc_state(16..20), v_u32(20..24),
        //         v_u16(24..26), v_bool(26..27), _pad(27..32) => 32B total.
        assert_eq!(artifact.frame.struct_size_bytes, 32);
        assert_eq!(artifact.frame.explicit_tail_pad_bytes, 5);
        assert!(artifact.rust_source.contains("pub _pad: [u8; 5],"));
        assert!(
            artifact
                .rust_source
                .contains("assert!(core::mem::size_of::<AlignCheckCpsState>() == 32);")
        );
    }

    #[test]
    fn detects_all_three_suspension_kinds_and_ignores_pure_calls() {
        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);

        let p0 = b.emit(
            UpqNode::new(OpCode::Param, meta_inline(), NodeFlags::EMPTY, 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        // Sync/pure call to sym 10: NOT in effectful_call_targets.
        let sync_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                10,
                p0.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let eff = b.emit(
            UpqNode::new(
                OpCode::EffPerform,
                meta_inline(),
                NodeFlags::EMPTY,
                1,
                sync_call.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _barrier = b.emit(
            UpqNode::new(OpCode::EpochBarrier, meta_inline(), NodeFlags::EMPTY, 0, 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let async_call = b.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY,
                42,
                eff.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let out = b.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY,
                p0.raw(),
                async_call.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = b.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY,
                out.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        let arena = b.finish(300, 1);
        let mut cfg = CpsEmitConfig::new("multi_yield_port", 3);
        cfg.effectful_call_targets.insert(42);

        let frame = analyze_live_across_yield(&arena, &cfg).expect("analysis should succeed");
        assert_eq!(frame.suspension_points.len(), 3);
        assert_eq!(
            frame.suspension_points[0].kind,
            SuspensionKind::EffectPerform
        );
        assert_eq!(
            frame.suspension_points[1].kind,
            SuspensionKind::EpochBarrier
        );
        assert_eq!(
            frame.suspension_points[2].kind,
            SuspensionKind::EffectfulCall { target_sym: 42 }
        );
    }

    #[test]
    fn emitted_rust_is_no_std_safe_balanced_and_free_of_forbidden_tokens() {
        let (arena, _, _, _, _) = build_minimization_arena();
        let cfg = CpsEmitConfig::new("payment_saga", 7);
        let artifact = emit_persisted_cps_rust(&arena, &cfg).expect("emit should succeed");
        let src = &artifact.rust_source;

        assert_eq!(artifact.struct_name, "PaymentSagaCpsState");
        assert!(src.starts_with("#![no_std]\n#![forbid(unsafe_code)]\n"));
        assert!(src.contains("#[repr(C)]"));
        assert!(src.contains("pub struct PaymentSagaCpsState"));
        assert!(src.contains("b\"GFCPS1\\0\\0\""));
        assert!(src.contains("pub const CPS_SCHEMA_EPOCH: u64 = 7;"));
        assert!(src.contains("pub fn encode_checkpoint(&self, out: &mut [u8]) -> Result<usize, CpsCodecError>"));
        assert!(src.contains("pub fn decode_checkpoint(bytes: &[u8]) -> Result<Self, CpsCodecError>"));
        assert!(src.contains("pub fn migrate_epoch_v1_to_v2(old: &Self, target_epoch: u64) -> Result<Self, CpsCodecError>"));
        assert!(src.contains("pub fn step(&mut self, resume_input: i64) -> CpsStepOutcome"));
        assert!(src.contains("CpsStepOutcome::Yielded"));
        assert!(src.contains("CpsStepOutcome::Completed"));
        assert!(src.contains("CpsStepOutcome::Faulted"));

        assert!(
            check_balanced_delimiters(src),
            "emitted Rust source must have strictly balanced delimiters"
        );

        // Verify zero forbidden tokens (strip the `#![forbid(unsafe_code)]` header first).
        let body = src.replace("#![forbid(unsafe_code)]", "");
        assert!(!body.contains("unsafe"));
        assert!(!body.contains("HashMap"));
        assert!(!body.contains("HashSet"));
        assert!(!body.contains("RandomState"));
        assert!(!body.contains(concat!("#[", "allow(")));
        assert!(!body.contains(concat!("#![", "allow(")));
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
        let cfg = CpsEmitConfig::new("valid_fn", 1);
        assert_eq!(
            emit_persisted_cps_rust(&empty, &cfg),
            Err(PersistedCpsEmitError::EmptyArena)
        );

        let mut b = CfgBuilder::new();
        let entry = b.new_block();
        b.switch_to_block(entry);
        let c = b.emit(
            UpqNode::new(OpCode::ConstInt, meta_imm64(), NodeFlags::EMPTY, 5, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let _ret = b.emit(
            UpqNode::new(OpCode::Return, meta_inline(), NodeFlags::EMPTY, c.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        let pure_arena = b.finish(400, 1);

        let bad_cfg = CpsEmitConfig::new("___", 1);
        assert_eq!(
            emit_persisted_cps_rust(&pure_arena, &bad_cfg),
            Err(PersistedCpsEmitError::EmptyFunctionName)
        );

        let ok_cfg = CpsEmitConfig::new("gen", 1);
        let artifact = emit_persisted_cps_rust(&pure_arena, &ok_cfg).expect("emit should succeed");
        assert_eq!(artifact.struct_name, "GenFnCpsState");
        assert!(artifact.frame.suspension_points.is_empty());
        assert!(artifact.frame.live_fields.is_empty());
        assert_eq!(artifact.frame.struct_size_bytes, 16);
        assert_eq!(artifact.frame.wire_size_bytes, CPS_HEADER_BYTES + CPS_CHECKSUM_BYTES);
        assert!(check_balanced_delimiters(&artifact.rust_source));
    }
}
