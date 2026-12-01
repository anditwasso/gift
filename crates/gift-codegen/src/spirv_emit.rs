//! Real, zero-dependency, deterministic SPIR-V 1.6 (`.spv`) binary compute
//! shader compiler and structural validator from [`gift_ir::module::UpqModule`].
//!
//! Emits standard SPIR-V 1.6 little-endian word streams in spec-mandated logical
//! layout order (header, capabilities, memory model, `GLCompute` entry point &
//! `LocalSize 1 1 1`, `OpName`, types & deduplicated `i64` constants, functions).

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena, UpqNode};

/// SPIR-V binary magic number (`0x07230203`).
pub const SPIRV_MAGIC: u32 = 0x0723_0203;
/// SPIR-V 1.6 binary version word (`(1 << 16) | (6 << 8)`).
pub const SPIRV_VERSION_1_6: u32 = 0x0001_0600;
/// Gift compiler generator magic word (`"GIFT"` in big-endian ASCII).
pub const SPIRV_GENERATOR_GIFT: u32 = 0x4749_4654;

macro_rules! consts {
    ($ty:ty; $($name:ident = $val:expr),* $(,)?) => { $(const $name: $ty = $val;)* };
}

consts!(u32;
    CAPABILITY_SHADER = 1, CAPABILITY_INT64 = 11, ADDRESSING_MODEL_LOGICAL = 0,
    MEMORY_MODEL_GLSL450 = 1, EXECUTION_MODEL_GL_COMPUTE = 5, EXECUTION_MODE_LOCAL_SIZE = 17,
    FUNCTION_CONTROL_NONE = 0,
);

consts!(u16;
    OP_NAME = 5, OP_MEMORY_MODEL = 14, OP_ENTRY_POINT = 15, OP_EXECUTION_MODE = 16,
    OP_CAPABILITY = 17, OP_TYPE_VOID = 19, OP_TYPE_BOOL = 20, OP_TYPE_INT = 21,
    OP_TYPE_FUNCTION = 33, OP_CONSTANT_TRUE = 41, OP_CONSTANT_FALSE = 42, OP_CONSTANT = 43,
    OP_FUNCTION = 54, OP_FUNCTION_PARAMETER = 55, OP_FUNCTION_END = 56, OP_FUNCTION_CALL = 57,
    OP_COPY_OBJECT = 83, OP_S_NEGATE = 126, OP_I_ADD = 128, OP_I_SUB = 130, OP_I_MUL = 132,
    OP_U_DIV = 134, OP_S_DIV = 135, OP_U_MOD = 137, OP_S_REM = 138, OP_SELECT = 169,
    OP_I_EQUAL = 170, OP_I_NOT_EQUAL = 171, OP_U_GREATER_THAN = 172, OP_S_GREATER_THAN = 173,
    OP_U_GREATER_THAN_EQUAL = 174, OP_S_GREATER_THAN_EQUAL = 175, OP_U_LESS_THAN = 176,
    OP_S_LESS_THAN = 177, OP_U_LESS_THAN_EQUAL = 178, OP_S_LESS_THAN_EQUAL = 179,
    OP_SHIFT_RIGHT_LOGICAL = 194, OP_SHIFT_RIGHT_ARITHMETIC = 195, OP_SHIFT_LEFT_LOGICAL = 196,
    OP_BITWISE_OR = 197, OP_BITWISE_XOR = 198, OP_BITWISE_AND = 199, OP_NOT = 200, OP_PHI = 245,
    OP_LABEL = 248, OP_BRANCH = 249, OP_BRANCH_CONDITIONAL = 250, OP_SWITCH = 251,
    OP_RETURN = 253, OP_RETURN_VALUE = 254, OP_UNREACHABLE = 255,
);

/// Errors produced during SPIR-V 1.6 compilation or structural validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum SpirvEmitError {
    EmptyModule,
    MissingEntryFunction {
        fn_def_id: u64,
    },
    InvalidArena {
        fn_def_id: u64,
    },
    InvalidOpCode {
        fn_def_id: u64,
        node_idx: usize,
        raw_op: u8,
    },
    UnsupportedOpCode {
        fn_def_id: u64,
        node_idx: usize,
        opcode: &'static str,
    },
    InvalidCmpPred {
        fn_def_id: u64,
        node_idx: usize,
        raw_pred: u32,
    },
    OperandOutOfBounds {
        fn_def_id: u64,
        node_idx: usize,
        operand: u32,
        node_count: usize,
    },
    BlockOutOfBounds {
        fn_def_id: u64,
        block_idx: usize,
        block_count: usize,
    },
    UnresolvedCallee {
        fn_def_id: u64,
        callee_id: u64,
    },
    CallArityMismatch {
        fn_def_id: u64,
        callee_id: u64,
        expected: usize,
        got: usize,
    },
    InvalidExtSlice {
        fn_def_id: u64,
        offset: u32,
        len: u32,
    },
    UnalignedBinary {
        byte_len: usize,
    },
    TruncatedHeader {
        byte_len: usize,
    },
    InvalidMagic {
        found: u32,
    },
    InvalidVersion {
        found: u32,
    },
    InvalidBound {
        bound: u32,
    },
    InvalidSchema {
        schema: u32,
    },
    ZeroWordCount {
        word_offset: usize,
    },
    TruncatedInstruction {
        word_offset: usize,
        expected_words: usize,
        remaining_words: usize,
    },
    IdOutOfBound {
        word_offset: usize,
        opcode: u16,
        id: u32,
        bound: u32,
    },
    UnbalancedFunction {
        word_offset: usize,
        detail: String,
    },
    MalformedInstruction {
        word_offset: usize,
        opcode: u16,
        word_count: usize,
    },
}

impl fmt::Display for SpirvEmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyModule => write!(f, "UpqModule contains no functions"),
            Self::MissingEntryFunction { fn_def_id } => {
                write!(f, "entry_fn_id={fn_def_id} not found in UpqModule")
            }
            Self::InvalidArena { fn_def_id } => write!(
                f,
                "UpqFunctionArena fn_def_id={fn_def_id} failed structural validation"
            ),
            Self::InvalidOpCode {
                fn_def_id,
                node_idx,
                raw_op,
            } => write!(
                f,
                "invalid UPQ opcode {raw_op:#04x} at fn_def_id={fn_def_id} node {node_idx}"
            ),
            Self::UnsupportedOpCode {
                fn_def_id,
                node_idx,
                opcode,
            } => write!(
                f,
                "unsupported UPQ opcode {opcode} at fn_def_id={fn_def_id} node {node_idx}"
            ),
            Self::InvalidCmpPred {
                fn_def_id,
                node_idx,
                raw_pred,
            } => write!(
                f,
                "invalid ICmp predicate {raw_pred} at fn_def_id={fn_def_id} node {node_idx}"
            ),
            Self::OperandOutOfBounds {
                fn_def_id,
                node_idx,
                operand,
                node_count,
            } => write!(
                f,
                "operand NodeId({operand}) out of bounds (node_count={node_count}) at fn_def_id={fn_def_id} node {node_idx}"
            ),
            Self::BlockOutOfBounds {
                fn_def_id,
                block_idx,
                block_count,
            } => write!(
                f,
                "target BlockId({block_idx}) out of bounds (block_count={block_count}) in fn_def_id={fn_def_id}"
            ),
            Self::UnresolvedCallee {
                fn_def_id,
                callee_id,
            } => write!(
                f,
                "unresolved callee fn_def_id={callee_id} called from fn_def_id={fn_def_id}"
            ),
            Self::CallArityMismatch {
                fn_def_id,
                callee_id,
                expected,
                got,
            } => write!(
                f,
                "call arity mismatch in fn_def_id={fn_def_id} calling fn_def_id={callee_id}: expected {expected}, got {got}"
            ),
            Self::InvalidExtSlice {
                fn_def_id,
                offset,
                len,
            } => write!(
                f,
                "invalid ext_operands slice ({offset}, {len}) in fn_def_id={fn_def_id}"
            ),
            Self::UnalignedBinary { byte_len } => {
                write!(f, "SPIR-V binary length {byte_len} is not 4-byte aligned")
            }
            Self::TruncatedHeader { byte_len } => write!(
                f,
                "SPIR-V binary length {byte_len} is shorter than 20-byte header"
            ),
            Self::InvalidMagic { found } => write!(
                f,
                "invalid SPIR-V magic {found:#010x} (expected {SPIRV_MAGIC:#010x})"
            ),
            Self::InvalidVersion { found } => {
                write!(f, "invalid SPIR-V version word {found:#010x}")
            }
            Self::InvalidBound { bound } => write!(f, "invalid SPIR-V ID bound {bound}"),
            Self::InvalidSchema { schema } => write!(f, "invalid non-zero SPIR-V schema {schema}"),
            Self::ZeroWordCount { word_offset } => write!(
                f,
                "SPIR-V instruction at word {word_offset} has word_count 0"
            ),
            Self::TruncatedInstruction {
                word_offset,
                expected_words,
                remaining_words,
            } => write!(
                f,
                "truncated SPIR-V instruction at word {word_offset}: needs {expected_words} words, only {remaining_words} remain"
            ),
            Self::IdOutOfBound {
                word_offset,
                opcode,
                id,
                bound,
            } => write!(
                f,
                "SPIR-V ID %{id} out of bound ({bound}) in opcode {opcode} at word {word_offset}"
            ),
            Self::UnbalancedFunction {
                word_offset,
                detail,
            } => write!(
                f,
                "unbalanced SPIR-V function at word {word_offset}: {detail}"
            ),
            Self::MalformedInstruction {
                word_offset,
                opcode,
                word_count,
            } => write!(
                f,
                "malformed SPIR-V opcode {opcode} with word_count={word_count} at word {word_offset}"
            ),
        }
    }
}

impl std::error::Error for SpirvEmitError {}

/// Structural metadata returned by [`validate_spirv_binary`] for a valid SPIR-V binary.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct SpirvModuleInfo {
    pub version: u32,
    pub generator_id: u32,
    pub bound: u32,
    pub word_count: usize,
    pub instruction_count: usize,
    pub function_count: usize,
    pub constant_count: usize,
    pub entry_point_count: usize,
    pub capabilities: Vec<u32>,
}

#[derive(Debug, Clone)]
struct CompiledFnMeta {
    spirv_id: u32,
    fn_type_id: u32,
    param_count: u32,
    debug_name: String,
}

// --- Table-Driven UPQ -> SPIR-V Opcode & Predicate Mappings ---

const BINARY_OP_MAP: &[(OpCode, u16)] = &[
    (OpCode::IAdd, OP_I_ADD),
    (OpCode::ISub, OP_I_SUB),
    (OpCode::IMul, OP_I_MUL),
    (OpCode::IDivS, OP_S_DIV),
    (OpCode::IDivU, OP_U_DIV),
    (OpCode::IRemS, OP_S_REM),
    (OpCode::IRemU, OP_U_MOD),
    (OpCode::BitAnd, OP_BITWISE_AND),
    (OpCode::BitOr, OP_BITWISE_OR),
    (OpCode::BitXor, OP_BITWISE_XOR),
    (OpCode::Shl, OP_SHIFT_LEFT_LOGICAL),
    (OpCode::ShrS, OP_SHIFT_RIGHT_ARITHMETIC),
    (OpCode::ShrU, OP_SHIFT_RIGHT_LOGICAL),
];

const CMP_PRED_MAP: &[(CmpPred, u16)] = &[
    (CmpPred::Eq, OP_I_EQUAL),
    (CmpPred::Ne, OP_I_NOT_EQUAL),
    (CmpPred::LtS, OP_S_LESS_THAN),
    (CmpPred::LeS, OP_S_LESS_THAN_EQUAL),
    (CmpPred::GtS, OP_S_GREATER_THAN),
    (CmpPred::GeS, OP_S_GREATER_THAN_EQUAL),
    (CmpPred::LtU, OP_U_LESS_THAN),
    (CmpPred::LeU, OP_U_LESS_THAN_EQUAL),
    (CmpPred::GtU, OP_U_GREATER_THAN),
    (CmpPred::GeU, OP_U_GREATER_THAN_EQUAL),
];

const IGNORED_OPS: &[OpCode] = &[
    OpCode::Nop,
    OpCode::Store,
    OpCode::Assert,
    OpCode::Assume,
    OpCode::ProofWitness,
    OpCode::GhostEval,
    OpCode::CostTick,
    OpCode::PotentialShift,
    OpCode::EndLoan,
    OpCode::Drop,
    OpCode::Fence,
];

const TERMINATOR_OPS: &[OpCode] = &[
    OpCode::Jump,
    OpCode::Branch,
    OpCode::Switch,
    OpCode::Return,
    OpCode::Trap,
    OpCode::Unreachable,
    OpCode::EffAbort,
];

fn unary_spirv_op(op: OpCode) -> Option<u16> {
    match op {
        OpCode::Load
        | OpCode::SExt
        | OpCode::ZExt
        | OpCode::Trunc
        | OpCode::BitCast
        | OpCode::Dup => Some(OP_COPY_OBJECT),
        OpCode::INeg => Some(OP_S_NEGATE),
        OpCode::BitNot => Some(OP_NOT),
        _ => None,
    }
}

fn binary_spirv_op(op: OpCode) -> Option<u16> {
    BINARY_OP_MAP
        .iter()
        .find_map(|&(k, v)| (k == op).then_some(v))
}

fn cmp_spirv_op(pred: CmpPred) -> u16 {
    CMP_PRED_MAP
        .iter()
        .find_map(|&(k, v)| (k == pred).then_some(v))
        .expect("exhaustive CmpPred table")
}

fn allocates_value_id(op: OpCode) -> bool {
    unary_spirv_op(op).is_some()
        || binary_spirv_op(op).is_some()
        || matches!(
            op,
            OpCode::Phi
                | OpCode::ICmp
                | OpCode::Select
                | OpCode::CtSelect
                | OpCode::Call
                | OpCode::TailCall
        )
}

fn decode_op(fn_def_id: u64, node_idx: usize, node: UpqNode) -> Result<OpCode, SpirvEmitError> {
    node.opcode().ok_or(SpirvEmitError::InvalidOpCode {
        fn_def_id,
        node_idx,
        raw_op: node.op,
    })
}

fn const_i64_val(node: UpqNode) -> i64 {
    node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64
}

/// Deterministic SPIR-V 1.6 word-stream builder with monotonic `<id>` allocation.
struct SpirvBuilder {
    next_id: u32,
    words: Vec<u32>,
    ty_void: u32,
    ty_bool: u32,
    ty_i64: u32,
    ty_fn_void: u32,
    fn_type_by_arity: BTreeMap<u32, u32>,
    const_true: u32,
    const_false: u32,
    const_i64_map: BTreeMap<i64, u32>,
}

impl SpirvBuilder {
    fn new() -> Self {
        let mut b = Self {
            next_id: 7,
            words: Vec::new(),
            ty_void: 1,
            ty_bool: 2,
            ty_i64: 3,
            ty_fn_void: 4,
            fn_type_by_arity: BTreeMap::new(),
            const_true: 5,
            const_false: 6,
            const_i64_map: BTreeMap::new(),
        };
        b.intern_const_i64(0);
        b.intern_const_i64(1);
        b
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("SPIR-V <id> space overflow");
        id
    }

    fn intern<K: Ord>(next_id: &mut u32, map: &mut BTreeMap<K, u32>, key: K) -> u32 {
        *map.entry(key).or_insert_with(|| {
            let id = *next_id;
            *next_id = next_id.checked_add(1).expect("SPIR-V <id> space overflow");
            id
        })
    }

    fn intern_fn_type(&mut self, param_count: u32) -> u32 {
        Self::intern(&mut self.next_id, &mut self.fn_type_by_arity, param_count)
    }

    fn intern_const_i64(&mut self, value: i64) -> u32 {
        Self::intern(&mut self.next_id, &mut self.const_i64_map, value)
    }

    fn const_i64_id(&self, value: i64) -> u32 {
        *self
            .const_i64_map
            .get(&value)
            .expect("i64 constant must be interned before function lowering")
    }

    fn push_words(buf: &mut Vec<u32>, opcode: u16, operands: &[u32]) {
        let wc = u32::try_from(1 + operands.len()).expect("SPIR-V instruction word overflow");
        buf.push((wc << 16) | u32::from(opcode));
        buf.extend_from_slice(operands);
    }

    fn emit_inst(&mut self, opcode: u16, operands: &[u32]) {
        Self::push_words(&mut self.words, opcode, operands);
    }

    fn emit_str_inst(&mut self, opcode: u16, prefix: &[u32], text: &str) {
        let mut bytes = text.as_bytes().to_vec();
        bytes.resize((bytes.len() + 4) & !3, 0);
        let mut ops = Vec::with_capacity(prefix.len() + bytes.len() / 4);
        ops.extend_from_slice(prefix);
        ops.extend(
            bytes
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| u32::from_le_bytes(*c)),
        );
        self.emit_inst(opcode, &ops);
    }

    fn emit_header_sections(&mut self, main_entry_id: u32, fn_metas: &[CompiledFnMeta]) {
        for &(op, ops) in &[
            (OP_CAPABILITY, &[CAPABILITY_SHADER][..]),
            (OP_CAPABILITY, &[CAPABILITY_INT64]),
            (
                OP_MEMORY_MODEL,
                &[ADDRESSING_MODEL_LOGICAL, MEMORY_MODEL_GLSL450],
            ),
        ] {
            self.emit_inst(op, ops);
        }
        self.emit_str_inst(
            OP_ENTRY_POINT,
            &[EXECUTION_MODEL_GL_COMPUTE, main_entry_id],
            "main",
        );
        self.emit_inst(
            OP_EXECUTION_MODE,
            &[main_entry_id, EXECUTION_MODE_LOCAL_SIZE, 1, 1, 1],
        );
        self.emit_str_inst(OP_NAME, &[main_entry_id], "main");
        for meta in fn_metas {
            self.emit_str_inst(OP_NAME, &[meta.spirv_id], &meta.debug_name);
        }
        for &(op, ops) in &[
            (OP_TYPE_VOID, &[self.ty_void][..]),
            (OP_TYPE_BOOL, &[self.ty_bool]),
            (OP_TYPE_INT, &[self.ty_i64, 64, 1]),
            (OP_TYPE_FUNCTION, &[self.ty_fn_void, self.ty_void]),
        ] {
            self.emit_inst(op, ops);
        }
        for (&arity, &fn_ty_id) in &self.fn_type_by_arity {
            let mut ops = vec![self.ty_i64; 2 + arity as usize];
            ops[0] = fn_ty_id;
            Self::push_words(&mut self.words, OP_TYPE_FUNCTION, &ops);
        }
        self.emit_inst(OP_CONSTANT_TRUE, &[self.ty_bool, self.const_true]);
        self.emit_inst(OP_CONSTANT_FALSE, &[self.ty_bool, self.const_false]);
        for (&val, &const_id) in &self.const_i64_map {
            let bits = val as u64;
            Self::push_words(
                &mut self.words,
                OP_CONSTANT,
                &[self.ty_i64, const_id, bits as u32, (bits >> 32) as u32],
            );
        }
    }

    fn finish_bytes(self) -> Vec<u8> {
        let header = [
            SPIRV_MAGIC,
            SPIRV_VERSION_1_6,
            SPIRV_GENERATOR_GIFT,
            self.next_id,
            0,
        ];
        let mut bytes = Vec::with_capacity((header.len() + self.words.len()) * 4);
        for word in header.into_iter().chain(self.words) {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        bytes
    }
}

/// Per-function lowering state shared across block/node lowering helpers.
struct FnLowerCtx<'a> {
    arena: &'a UpqFunctionArena,
    node_value_ids: Vec<u32>,
    block_labels: Vec<u32>,
    bool_id_by_node: BTreeMap<usize, u32>,
    zero_id: u32,
    one_id: u32,
}

impl<'a> FnLowerCtx<'a> {
    fn value_id(&self, node_idx: usize, operand: u32) -> Result<u32, SpirvEmitError> {
        match self
            .node_value_ids
            .get(operand as usize)
            .copied()
            .unwrap_or(0)
        {
            0 => Err(SpirvEmitError::OperandOutOfBounds {
                fn_def_id: self.arena.fn_def_id,
                node_idx,
                operand,
                node_count: self.arena.nodes.len(),
            }),
            id => Ok(id),
        }
    }

    fn block_label(&self, block_idx: usize) -> Result<u32, SpirvEmitError> {
        self.block_labels
            .get(block_idx)
            .copied()
            .ok_or(SpirvEmitError::BlockOutOfBounds {
                fn_def_id: self.arena.fn_def_id,
                block_idx,
                block_count: self.block_labels.len(),
            })
    }

    fn ext_slice(&self, offset: u32, len: u32) -> Result<&'a [u32], SpirvEmitError> {
        self.arena
            .ext_slice(offset, len)
            .ok_or(SpirvEmitError::InvalidExtSlice {
                fn_def_id: self.arena.fn_def_id,
                offset,
                len,
            })
    }

    fn ensure_bool(
        &self,
        builder: &mut SpirvBuilder,
        node_idx: usize,
        cond_operand: u32,
    ) -> Result<u32, SpirvEmitError> {
        if let Some(&bool_id) = self.bool_id_by_node.get(&(cond_operand as usize)) {
            return Ok(bool_id);
        }
        let val_id = self.value_id(node_idx, cond_operand)?;
        let bool_id = builder.alloc_id();
        builder.emit_inst(
            OP_I_NOT_EQUAL,
            &[builder.ty_bool, bool_id, val_id, self.zero_id],
        );
        Ok(bool_id)
    }
}

fn resolve_param_count(module: &UpqModule, arena: &UpqFunctionArena) -> u32 {
    let base = module
        .find_sig_by_id(arena.fn_def_id)
        .map_or(0, |s| s.param_count);
    arena
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Param))
        .fold(base, |m, n| m.max(n.a.saturating_add(1)))
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, SpirvEmitError> {
    if module.functions.is_empty() {
        return Err(SpirvEmitError::EmptyModule);
    }
    if let Some(entry_id) = module.entry_fn_id {
        return module.find_fn_by_id(entry_id).map(|_| entry_id).ok_or(
            SpirvEmitError::MissingEntryFunction {
                fn_def_id: entry_id,
            },
        );
    }
    Ok(module
        .find_fn_by_name("main")
        .map_or(module.functions[0].fn_def_id, |f| f.fn_def_id))
}

fn emit_call_inst(
    module: &UpqModule,
    ctx: &FnLowerCtx<'_>,
    fn_meta_by_id: &BTreeMap<u64, CompiledFnMeta>,
    builder: &mut SpirvBuilder,
    node_idx: usize,
    op: OpCode,
) -> Result<bool, SpirvEmitError> {
    let (node, dst_id) = (ctx.arena.nodes[node_idx], ctx.node_value_ids[node_idx]);
    let callee_id = u64::from(node.a);

    let Some(callee_meta) = fn_meta_by_id.get(&callee_id) else {
        let sig = module
            .find_sig_by_id(callee_id)
            .ok_or(SpirvEmitError::UnresolvedCallee {
                fn_def_id: ctx.arena.fn_def_id,
                callee_id,
            })?;
        if BuiltinIntrinsic::from_name(&sig.name) == Some(BuiltinIntrinsic::Trap) {
            builder.emit_inst(OP_UNREACHABLE, &[]);
            return Ok(true);
        }
        builder.emit_inst(OP_COPY_OBJECT, &[builder.ty_i64, dst_id, ctx.zero_id]);
        if op == OpCode::TailCall {
            builder.emit_inst(OP_RETURN_VALUE, &[dst_id]);
            return Ok(true);
        }
        return Ok(false);
    };

    let expected = callee_meta.param_count as usize;
    let args: Vec<u32> = match node.meta_decoded().operand_enc() {
        OperandEnc::ExtSlice => ctx.ext_slice(node.b, node.c)?.to_vec(),
        _ => [node.b, node.c]
            .into_iter()
            .take(expected)
            .filter(|&a| a != NodeId::NONE.raw())
            .collect(),
    };
    if args.len() != expected {
        return Err(SpirvEmitError::CallArityMismatch {
            fn_def_id: ctx.arena.fn_def_id,
            callee_id,
            expected,
            got: args.len(),
        });
    }

    let mut call_ops = Vec::with_capacity(3 + args.len());
    call_ops.extend_from_slice(&[builder.ty_i64, dst_id, callee_meta.spirv_id]);
    for arg_node in args {
        call_ops.push(ctx.value_id(node_idx, arg_node)?);
    }
    builder.emit_inst(OP_FUNCTION_CALL, &call_ops);
    if op == OpCode::TailCall {
        builder.emit_inst(OP_RETURN_VALUE, &[dst_id]);
        return Ok(true);
    }
    Ok(false)
}

fn compile_upq_function(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    meta: &CompiledFnMeta,
    fn_meta_by_id: &BTreeMap<u64, CompiledFnMeta>,
    builder: &mut SpirvBuilder,
) -> Result<(), SpirvEmitError> {
    builder.emit_inst(
        OP_FUNCTION,
        &[
            builder.ty_i64,
            meta.spirv_id,
            FUNCTION_CONTROL_NONE,
            meta.fn_type_id,
        ],
    );
    let param_ids: Vec<u32> = (0..meta.param_count)
        .map(|_| {
            let pid = builder.alloc_id();
            builder.emit_inst(OP_FUNCTION_PARAMETER, &[builder.ty_i64, pid]);
            pid
        })
        .collect();
    let block_labels: Vec<u32> = (0..arena.block_spans.len().max(1))
        .map(|_| builder.alloc_id())
        .collect();
    let (zero_id, one_id) = (builder.const_i64_id(0), builder.const_i64_id(1));

    // Pre-allocate SPIR-V value IDs for every node so OpPhi can reference back-edges.
    let mut node_value_ids = vec![0u32; arena.nodes.len()];
    for (node_idx, &node) in arena.nodes.iter().enumerate() {
        let op = decode_op(arena.fn_def_id, node_idx, node)?;
        match op {
            OpCode::ConstInt => {
                node_value_ids[node_idx] = builder.const_i64_id(const_i64_val(node))
            }
            OpCode::ConstBool => {
                node_value_ids[node_idx] = if node.a != 0 { one_id } else { zero_id }
            }
            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                node_value_ids[node_idx] = zero_id
            }
            OpCode::Param => {
                node_value_ids[node_idx] =
                    param_ids.get(node.a as usize).copied().unwrap_or(zero_id)
            }
            _ if allocates_value_id(op) => node_value_ids[node_idx] = builder.alloc_id(),
            _ if IGNORED_OPS.contains(&op) || TERMINATOR_OPS.contains(&op) => {}
            other => {
                return Err(SpirvEmitError::UnsupportedOpCode {
                    fn_def_id: arena.fn_def_id,
                    node_idx,
                    opcode: other.name(),
                });
            }
        }
    }

    let mut ctx = FnLowerCtx {
        arena,
        node_value_ids,
        block_labels,
        bool_id_by_node: BTreeMap::new(),
        zero_id,
        one_id,
    };
    let block_ranges: Vec<(usize, usize)> = if arena.block_spans.is_empty() {
        vec![(0, arena.nodes.len())]
    } else {
        arena
            .block_spans
            .iter()
            .map(|s| (s.node_start as usize, (s.node_start + s.node_len) as usize))
            .collect()
    };

    for (blk_idx, &(start, end)) in block_ranges.iter().enumerate() {
        builder.emit_inst(OP_LABEL, &[ctx.block_labels[blk_idx]]);

        // Pass 1: Emit all OpPhi instructions immediately after OpLabel (SPIR-V rule).
        for node_idx in start..end {
            let node = arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                continue;
            }
            let mut phi_ops = vec![builder.ty_i64, ctx.node_value_ids[node_idx]];
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
                for chunk in ctx.ext_slice(node.a, node.b)?.as_chunks::<2>().0 {
                    let pred_label = ctx.block_label(chunk[0] as usize)?;
                    phi_ops.extend_from_slice(&[ctx.value_id(node_idx, chunk[1])?, pred_label]);
                }
            }
            builder.emit_inst(OP_PHI, &phi_ops);
        }

        // Pass 2: Emit all non-Phi instructions and stop at the block terminator.
        let mut terminated = false;
        for node_idx in start..end {
            if terminated {
                break;
            }
            let node = arena.nodes[node_idx];
            let op = decode_op(arena.fn_def_id, node_idx, node)?;
            let dst_id = ctx.node_value_ids[node_idx];

            if let Some(spv_op) = unary_spirv_op(op) {
                let src_id = ctx.value_id(node_idx, node.a)?;
                builder.emit_inst(spv_op, &[builder.ty_i64, dst_id, src_id]);
                continue;
            }
            if let Some(spv_op) = binary_spirv_op(op) {
                let (lhs, rhs) = (
                    ctx.value_id(node_idx, node.a)?,
                    ctx.value_id(node_idx, node.b)?,
                );
                builder.emit_inst(spv_op, &[builder.ty_i64, dst_id, lhs, rhs]);
                continue;
            }

            match op {
                op if IGNORED_OPS.contains(&op)
                    || matches!(
                        op,
                        OpCode::Phi
                            | OpCode::ConstInt
                            | OpCode::ConstBool
                            | OpCode::ConstUnit
                            | OpCode::ZeroInit
                            | OpCode::StackSlot
                            | OpCode::Param
                    ) => {}
                OpCode::ICmp => {
                    let pred = CmpPred::from_u32(node.c).ok_or(SpirvEmitError::InvalidCmpPred {
                        fn_def_id: arena.fn_def_id,
                        node_idx,
                        raw_pred: node.c,
                    })?;
                    let (lhs, rhs) = (
                        ctx.value_id(node_idx, node.a)?,
                        ctx.value_id(node_idx, node.b)?,
                    );
                    let cmp_bool = builder.alloc_id();
                    builder.emit_inst(cmp_spirv_op(pred), &[builder.ty_bool, cmp_bool, lhs, rhs]);
                    ctx.bool_id_by_node.insert(node_idx, cmp_bool);
                    builder.emit_inst(
                        OP_SELECT,
                        &[builder.ty_i64, dst_id, cmp_bool, ctx.one_id, ctx.zero_id],
                    );
                }
                OpCode::Select | OpCode::CtSelect => {
                    let cond = ctx.ensure_bool(builder, node_idx, node.a)?;
                    let (t_val, f_val) = (
                        ctx.value_id(node_idx, node.b)?,
                        ctx.value_id(node_idx, node.c)?,
                    );
                    builder.emit_inst(OP_SELECT, &[builder.ty_i64, dst_id, cond, t_val, f_val]);
                }
                OpCode::Call | OpCode::TailCall => {
                    terminated =
                        emit_call_inst(module, &ctx, fn_meta_by_id, builder, node_idx, op)?;
                }
                OpCode::Jump => {
                    builder.emit_inst(OP_BRANCH, &[ctx.block_label(node.a as usize)?]);
                    terminated = true;
                }
                OpCode::Branch => {
                    let (then_l, else_l) = (
                        ctx.block_label(node.b as usize)?,
                        ctx.block_label(node.c as usize)?,
                    );
                    let cond = ctx.ensure_bool(builder, node_idx, node.a)?;
                    builder.emit_inst(OP_BRANCH_CONDITIONAL, &[cond, then_l, else_l]);
                    terminated = true;
                }
                OpCode::Switch => {
                    let slice = ctx.ext_slice(node.b, node.c)?;
                    if slice.is_empty() {
                        return Err(SpirvEmitError::InvalidExtSlice {
                            fn_def_id: arena.fn_def_id,
                            offset: node.b,
                            len: node.c,
                        });
                    }
                    let mut ops = vec![
                        ctx.value_id(node_idx, node.a)?,
                        ctx.block_label(slice[0] as usize)?,
                    ];
                    for pair in slice[1..].as_chunks::<2>().0 {
                        let case_val = u64::from(pair[0]);
                        ops.extend_from_slice(&[
                            case_val as u32,
                            (case_val >> 32) as u32,
                            ctx.block_label(pair[1] as usize)?,
                        ]);
                    }
                    builder.emit_inst(OP_SWITCH, &ops);
                    terminated = true;
                }
                OpCode::Return => {
                    let ret_id = if node.a == NodeId::NONE.raw() {
                        ctx.zero_id
                    } else {
                        ctx.value_id(node_idx, node.a)?
                    };
                    builder.emit_inst(OP_RETURN_VALUE, &[ret_id]);
                    terminated = true;
                }
                OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                    builder.emit_inst(OP_UNREACHABLE, &[]);
                    terminated = true;
                }
                other => {
                    return Err(SpirvEmitError::UnsupportedOpCode {
                        fn_def_id: arena.fn_def_id,
                        node_idx,
                        opcode: other.name(),
                    });
                }
            }
        }
        if !terminated {
            builder.emit_inst(OP_RETURN_VALUE, &[ctx.zero_id]);
        }
    }

    builder.emit_inst(OP_FUNCTION_END, &[]);
    Ok(())
}

/// Compiles a complete [`UpqModule`] into a validated SPIR-V 1.6 (`.spv`) binary compute shader.
pub fn compile_module_spirv(module: &UpqModule) -> Result<Vec<u8>, SpirvEmitError> {
    let entry_fn_def_id = resolve_entry_fn_id(module)?;
    for arena in &module.functions {
        if !arena.validate() {
            return Err(SpirvEmitError::InvalidArena {
                fn_def_id: arena.fn_def_id,
            });
        }
    }

    let mut builder = SpirvBuilder::new();
    let main_entry_id = builder.alloc_id();
    let mut fn_metas = Vec::with_capacity(module.functions.len());
    let mut fn_meta_by_id = BTreeMap::new();

    for arena in &module.functions {
        let param_count = resolve_param_count(module, arena);
        let (fn_type_id, spirv_id) = (builder.intern_fn_type(param_count), builder.alloc_id());
        let raw_name = module
            .find_sig_by_id(arena.fn_def_id)
            .map_or_else(|| format!("fn_{}", arena.fn_def_id), |s| s.name.clone());
        let debug_name = if raw_name == "main" {
            String::from("gift_main")
        } else {
            raw_name
        };
        for node in &arena.nodes {
            if node.opcode() == Some(OpCode::ConstInt) {
                builder.intern_const_i64(const_i64_val(*node));
            }
        }
        let meta = CompiledFnMeta {
            spirv_id,
            fn_type_id,
            param_count,
            debug_name,
        };
        fn_meta_by_id.insert(arena.fn_def_id, meta.clone());
        fn_metas.push(meta);
    }

    builder.emit_header_sections(main_entry_id, &fn_metas);
    for (arena, meta) in module.functions.iter().zip(fn_metas.iter()) {
        compile_upq_function(module, arena, meta, &fn_meta_by_id, &mut builder)?;
    }

    // Emit GLCompute entry-point wrapper `%main_entry () -> void` calling the UPQ entry function.
    let entry_meta =
        fn_meta_by_id
            .get(&entry_fn_def_id)
            .ok_or(SpirvEmitError::MissingEntryFunction {
                fn_def_id: entry_fn_def_id,
            })?;
    let (entry_label, entry_call_res) = (builder.alloc_id(), builder.alloc_id());
    let zero_id = builder.const_i64_id(0);

    builder.emit_inst(
        OP_FUNCTION,
        &[
            builder.ty_void,
            main_entry_id,
            FUNCTION_CONTROL_NONE,
            builder.ty_fn_void,
        ],
    );
    builder.emit_inst(OP_LABEL, &[entry_label]);
    let mut call_ops = vec![zero_id; 3 + entry_meta.param_count as usize];
    call_ops[..3].copy_from_slice(&[builder.ty_i64, entry_call_res, entry_meta.spirv_id]);
    builder.emit_inst(OP_FUNCTION_CALL, &call_ops);
    builder.emit_inst(OP_RETURN, &[]);
    builder.emit_inst(OP_FUNCTION_END, &[]);

    let bytes = builder.finish_bytes();
    validate_spirv_binary(&bytes)?;
    Ok(bytes)
}

// --- Table-Driven SPIR-V 1.6 Structural Validator ---

#[derive(Copy, Clone)]
enum FnScope {
    Any,
    Inside(&'static str),
    Enter,
    Exit,
}
#[derive(Copy, Clone)]
enum WordRule {
    Exact(usize),
    Min(usize),
    MinEvenTail(usize),
}
#[derive(Copy, Clone)]
enum IdRule {
    None,
    First(usize),
    At1,
    FnHeader,
    All,
}
#[derive(Copy, Clone)]
enum InstEffect {
    None,
    Capability,
    EntryPoint,
    Constant,
}

type RuleSpec = (FnScope, WordRule, IdRule, InstEffect);

const VALIDATION_RULES: &[(&[u16], RuleSpec)] = {
    use FnScope::{Any, Enter, Exit, Inside};
    use IdRule::{All, At1, First, FnHeader, None as NoId};
    use InstEffect::{Capability, Constant, EntryPoint, None as NoEff};
    use WordRule::{Exact, Min, MinEvenTail};
    &[
        (&[OP_CAPABILITY], (Any, Exact(2), NoId, Capability)),
        (&[OP_MEMORY_MODEL], (Any, Exact(3), NoId, NoEff)),
        (&[OP_ENTRY_POINT], (Any, Min(4), At1, EntryPoint)),
        (
            &[OP_EXECUTION_MODE, OP_NAME],
            (Any, Min(3), First(1), NoEff),
        ),
        (
            &[OP_TYPE_VOID, OP_TYPE_BOOL],
            (Any, Exact(2), First(1), NoEff),
        ),
        (&[OP_TYPE_INT], (Any, Exact(4), First(1), NoEff)),
        (&[OP_TYPE_FUNCTION], (Any, Min(3), All, NoEff)),
        (
            &[OP_CONSTANT_TRUE, OP_CONSTANT_FALSE],
            (Any, Exact(3), First(2), Constant),
        ),
        (&[OP_CONSTANT], (Any, Min(4), First(2), Constant)),
        (&[OP_FUNCTION], (Enter, Exact(5), FnHeader, NoEff)),
        (
            &[OP_FUNCTION_PARAMETER],
            (
                Inside("OpFunctionParameter outside OpFunction"),
                Exact(3),
                First(2),
                NoEff,
            ),
        ),
        (&[OP_FUNCTION_END], (Exit, Exact(1), NoId, NoEff)),
        (
            &[OP_LABEL, OP_BRANCH, OP_RETURN_VALUE],
            (
                Inside("control-flow instruction outside OpFunction"),
                Exact(2),
                First(1),
                NoEff,
            ),
        ),
        (
            &[OP_RETURN, OP_UNREACHABLE],
            (
                Inside("terminator outside OpFunction"),
                Exact(1),
                NoId,
                NoEff,
            ),
        ),
        (
            &[OP_BRANCH_CONDITIONAL],
            (
                Inside("OpBranchConditional outside OpFunction"),
                Min(4),
                First(3),
                NoEff,
            ),
        ),
        (
            &[OP_FUNCTION_CALL],
            (
                Inside("OpFunctionCall outside OpFunction"),
                Min(4),
                All,
                NoEff,
            ),
        ),
        (
            &[OP_PHI],
            (
                Inside("OpPhi outside OpFunction"),
                MinEvenTail(3),
                All,
                NoEff,
            ),
        ),
        (
            &[OP_SELECT],
            (Inside("OpSelect outside OpFunction"), Exact(6), All, NoEff),
        ),
        (
            &[OP_COPY_OBJECT, OP_S_NEGATE, OP_NOT],
            (
                Inside("unary instruction outside OpFunction"),
                Exact(4),
                All,
                NoEff,
            ),
        ),
        (
            &[OP_SWITCH],
            (
                Inside("OpSwitch outside OpFunction"),
                Min(3),
                First(2),
                NoEff,
            ),
        ),
    ]
};

fn lookup_validation_rule(opcode: u16) -> Option<RuleSpec> {
    if let Some(&(_, spec)) = VALIDATION_RULES
        .iter()
        .find(|(ops, _)| ops.contains(&opcode))
    {
        return Some(spec);
    }
    let is_bin = BINARY_OP_MAP.iter().any(|&(_, o)| o == opcode)
        || CMP_PRED_MAP.iter().any(|&(_, o)| o == opcode);
    is_bin.then_some((
        FnScope::Inside("binary instruction outside OpFunction"),
        WordRule::Exact(5),
        IdRule::All,
        InstEffect::None,
    ))
}

fn check_id_in_bound(
    id: u32,
    bound: u32,
    word_offset: usize,
    opcode: u16,
) -> Result<(), SpirvEmitError> {
    if id == 0 || id >= bound {
        return Err(SpirvEmitError::IdOutOfBound {
            word_offset,
            opcode,
            id,
            bound,
        });
    }
    Ok(())
}

/// Structurally validates a raw SPIR-V binary byte slice, checking 4-byte
/// alignment, header magic/version/bound/schema, instruction word boundaries,
/// ID bounds, and balanced `OpFunction`/`OpFunctionEnd` nesting.
pub fn validate_spirv_binary(bytes: &[u8]) -> Result<SpirvModuleInfo, SpirvEmitError> {
    let (chunks, remainder) = bytes.as_chunks::<4>();
    if !remainder.is_empty() {
        return Err(SpirvEmitError::UnalignedBinary {
            byte_len: bytes.len(),
        });
    }
    if chunks.len() < 5 {
        return Err(SpirvEmitError::TruncatedHeader {
            byte_len: bytes.len(),
        });
    }

    let words: Vec<u32> = chunks.iter().map(|c| u32::from_le_bytes(*c)).collect();
    let [magic, version, generator_id, bound, schema] =
        [words[0], words[1], words[2], words[3], words[4]];
    if magic != SPIRV_MAGIC {
        return Err(SpirvEmitError::InvalidMagic { found: magic });
    }
    if (version & 0xFF00_00FF) != 0 || (version >> 16) == 0 {
        return Err(SpirvEmitError::InvalidVersion { found: version });
    }
    if bound == 0 {
        return Err(SpirvEmitError::InvalidBound { bound });
    }
    if schema != 0 {
        return Err(SpirvEmitError::InvalidSchema { schema });
    }

    let (
        mut pc,
        mut instruction_count,
        mut function_count,
        mut constant_count,
        mut entry_point_count,
    ) = (5usize, 0, 0, 0, 0);
    let (mut capabilities, mut in_function) = (Vec::new(), false);

    while pc < words.len() {
        let head = words[pc];
        let (word_count, opcode) = ((head >> 16) as usize, (head & 0xFFFF) as u16);
        if word_count == 0 {
            return Err(SpirvEmitError::ZeroWordCount { word_offset: pc });
        }
        let remaining = words.len() - pc;
        if word_count > remaining {
            return Err(SpirvEmitError::TruncatedInstruction {
                word_offset: pc,
                expected_words: word_count,
                remaining_words: remaining,
            });
        }

        let operands = &words[pc + 1..pc + word_count];
        if let Some((scope, w_rule, id_rule, effect)) = lookup_validation_rule(opcode) {
            let scope_err = match scope {
                FnScope::Inside(detail) if !in_function => Some(detail),
                FnScope::Enter if in_function => Some("nested OpFunction before OpFunctionEnd"),
                FnScope::Exit if !in_function => Some("OpFunctionEnd without matching OpFunction"),
                _ => None,
            };
            if let Some(detail) = scope_err {
                return Err(SpirvEmitError::UnbalancedFunction {
                    word_offset: pc,
                    detail: String::from(detail),
                });
            }
            let bad_wc = match w_rule {
                WordRule::Exact(n) => word_count != n,
                WordRule::Min(n) => word_count < n,
                WordRule::MinEvenTail(n) => word_count < n || ((word_count - n) & 1) != 0,
            };
            if bad_wc {
                return Err(SpirvEmitError::MalformedInstruction {
                    word_offset: pc,
                    opcode,
                    word_count,
                });
            }
            let check = |id| check_id_in_bound(id, bound, pc, opcode);
            match id_rule {
                IdRule::None => {}
                IdRule::First(n) => operands[..n].iter().copied().try_for_each(check)?,
                IdRule::At1 => check(operands[1])?,
                IdRule::FnHeader => [0, 1, 3].into_iter().try_for_each(|i| check(operands[i]))?,
                IdRule::All => operands.iter().copied().try_for_each(check)?,
            }
            match scope {
                FnScope::Enter => {
                    in_function = true;
                    function_count += 1;
                }
                FnScope::Exit => in_function = false,
                FnScope::Any | FnScope::Inside(_) => {}
            }
            match effect {
                InstEffect::None => {}
                InstEffect::Capability => capabilities.push(operands[0]),
                InstEffect::EntryPoint => entry_point_count += 1,
                InstEffect::Constant => constant_count += 1,
            }
        }
        instruction_count += 1;
        pc += word_count;
    }

    if in_function {
        return Err(SpirvEmitError::UnbalancedFunction {
            word_offset: words.len(),
            detail: String::from("unterminated OpFunction missing OpFunctionEnd"),
        });
    }
    Ok(SpirvModuleInfo {
        version,
        generator_id,
        bound,
        word_count: words.len(),
        instruction_count,
        function_count,
        constant_count,
        entry_point_count,
        capabilities,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, TypeId, UnwindTier, UpqNode, ZoneTag};

    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            enc,
        )
    }

    fn single_block_cfg() -> CfgBuilder {
        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        cfg
    }

    fn emit_i64(cfg: &mut CfgBuilder, val: i64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        );
        cfg.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_op(
        cfg: &mut CfgBuilder,
        op: OpCode,
        ty: TypeId,
        flags: NodeFlags,
        ops: [u32; 3],
    ) -> NodeId {
        cfg.emit(
            UpqNode::new(op, meta(OperandEnc::Inline3), flags, ops[0], ops[1], ops[2]),
            ty,
            DebugSpan::DUMMY,
        )
    }

    fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, ty: TypeId, ops: [u32; 3]) -> NodeId {
        emit_op(cfg, op, ty, NodeFlags::EMPTY.with(NodeFlags::IS_PURE), ops)
    }

    fn emit_term(cfg: &mut CfgBuilder, op: OpCode, ops: [u32; 3]) -> NodeId {
        emit_op(
            cfg,
            op,
            TY_UNIT,
            NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
            ops,
        )
    }

    fn module_with_sigs(name: &str, entry_id: u64, sigs: &[(u64, &str, u32)]) -> UpqModule {
        let mut module = UpqModule::new(name);
        module.intern_default_types();
        for &(fn_def_id, fn_name, param_count) in sigs {
            module.fn_sigs.push(IrFnSig {
                fn_def_id,
                name: String::from(fn_name),
                param_count,
                param_types: vec![TY_I64; param_count as usize],
                ret_type: TY_I64,
                zone: ZoneTag::ZoneA,
                forbid_cow_clone: true,
                declared_effects: Vec::new(),
                unwind_tier: UnwindTier::NoUnwind,
            });
        }
        module.entry_fn_id = Some(entry_id);
        module
    }

    fn decode_words(bytes: &[u8]) -> Vec<u32> {
        let (chunks, rem) = bytes.as_chunks::<4>();
        assert!(rem.is_empty());
        chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
    }

    fn collect_opcodes(words: &[u32]) -> Vec<u16> {
        let (mut ops, mut pc) = (Vec::new(), 5usize);
        while pc < words.len() {
            ops.push((words[pc] & 0xFFFF) as u16);
            pc += (words[pc] >> 16) as usize;
        }
        ops
    }

    #[test]
    fn compiles_arithmetic_bitwise_and_validates_roundtrip() {
        let fn_id = 1u64;
        let mut module = module_with_sigs("arith_spirv", fn_id, &[(fn_id, "main", 0)]);
        let mut cfg = single_block_cfg();
        let (c10, c3) = (emit_i64(&mut cfg, 10), emit_i64(&mut cfg, 3));
        let mut acc = c10;
        for (op, rhs) in [
            (OpCode::IAdd, c3),
            (OpCode::IMul, c3),
            (OpCode::Shl, c3),
            (OpCode::IDivS, c10),
            (OpCode::IRemS, c3),
            (OpCode::BitXor, c10),
        ] {
            acc = emit_pure(&mut cfg, op, TY_I64, [acc.raw(), rhs.raw(), 0]);
        }
        emit_term(&mut cfg, OpCode::Return, [acc.raw(), 0, 0]);
        module.functions.push(cfg.finish(fn_id, 1));

        let spv = compile_module_spirv(&module).expect("SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("SPIR-V validation should succeed");
        assert_eq!(info.version, SPIRV_VERSION_1_6);
        assert_eq!(info.generator_id, SPIRV_GENERATOR_GIFT);
        assert_eq!(info.entry_point_count, 1);
        assert_eq!(info.function_count, 2);
        assert_eq!(info.capabilities, vec![CAPABILITY_SHADER, CAPABILITY_INT64]);

        let words = decode_words(&spv);
        assert_eq!(
            words[..5],
            [
                SPIRV_MAGIC,
                SPIRV_VERSION_1_6,
                SPIRV_GENERATOR_GIFT,
                info.bound,
                0
            ]
        );
        let ops = collect_opcodes(&words);
        for expected in [
            OP_I_ADD,
            OP_I_MUL,
            OP_SHIFT_LEFT_LOGICAL,
            OP_S_DIV,
            OP_S_REM,
            OP_BITWISE_XOR,
            OP_RETURN_VALUE,
            OP_RETURN,
        ] {
            assert!(ops.contains(&expected));
        }
    }

    #[test]
    fn compiles_branching_icmp_select_and_phi_cfg() {
        let fn_id = 10u64;
        let mut module = module_with_sigs("branch_phi", fn_id, &[(fn_id, "choose", 1)]);
        let mut cfg = CfgBuilder::new();
        let [b0, b1, b2, b3] = [
            cfg.new_block(),
            cfg.new_block(),
            cfg.new_block(),
            cfg.new_block(),
        ];

        cfg.switch_to_block(b0);
        let p0 = emit_pure(&mut cfg, OpCode::Param, TY_I64, [0, 0, 0]);
        let c5 = emit_i64(&mut cfg, 5);
        let cmp = emit_pure(
            &mut cfg,
            OpCode::ICmp,
            TY_BOOL,
            [p0.raw(), c5.raw(), CmpPred::LtS.as_u32()],
        );
        emit_term(&mut cfg, OpCode::Branch, [cmp.raw(), b1.raw(), b2.raw()]);

        cfg.switch_to_block(b1);
        let v_then = emit_i64(&mut cfg, 100);
        emit_term(&mut cfg, OpCode::Jump, [b3.raw(), 0, 0]);

        cfg.switch_to_block(b2);
        let v_else = emit_i64(&mut cfg, 200);
        emit_term(&mut cfg, OpCode::Jump, [b3.raw(), 0, 0]);

        cfg.switch_to_block(b3);
        let (phi_off, phi_len) =
            cfg.push_ext_operands(&[b1.raw(), v_then.raw(), b2.raw(), v_else.raw()]);
        let phi = cfg.emit(
            UpqNode::new(
                OpCode::Phi,
                meta(OperandEnc::ExtSlice),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                phi_off,
                phi_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sel = emit_pure(
            &mut cfg,
            OpCode::Select,
            TY_I64,
            [cmp.raw(), phi.raw(), c5.raw()],
        );
        emit_term(&mut cfg, OpCode::Return, [sel.raw(), 0, 0]);

        for (src, dst) in [(b0, b1), (b0, b2), (b1, b3), (b2, b3)] {
            cfg.add_edge(src, dst);
        }
        module.functions.push(cfg.finish(fn_id, 1));

        let spv = compile_module_spirv(&module).expect("branch/phi SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("branch/phi SPIR-V should validate");
        assert_eq!(info.function_count, 2);
        let ops = collect_opcodes(&decode_words(&spv));
        for expected in [
            OP_S_LESS_THAN,
            OP_BRANCH_CONDITIONAL,
            OP_BRANCH,
            OP_PHI,
            OP_SELECT,
            OP_FUNCTION_PARAMETER,
        ] {
            assert!(ops.contains(&expected));
        }
    }

    #[test]
    fn compiles_function_calls_and_deduplicates_constants() {
        let (helper_id, main_id) = (1u64, 2u64);
        let mut module = module_with_sigs(
            "call_dedup",
            main_id,
            &[(helper_id, "add_forty_two", 1), (main_id, "main", 0)],
        );

        let mut helper_cfg = single_block_cfg();
        let hp0 = emit_pure(&mut helper_cfg, OpCode::Param, TY_I64, [0, 0, 0]);
        let h42 = emit_i64(&mut helper_cfg, 42);
        let hsum = emit_pure(
            &mut helper_cfg,
            OpCode::IAdd,
            TY_I64,
            [hp0.raw(), h42.raw(), 0],
        );
        emit_term(&mut helper_cfg, OpCode::Return, [hsum.raw(), 0, 0]);
        module.functions.push(helper_cfg.finish(helper_id, 1));

        let mut main_cfg = single_block_cfg();
        let (m42_a, m42_b) = (emit_i64(&mut main_cfg, 42), emit_i64(&mut main_cfg, 42));
        let call_res = emit_op(
            &mut main_cfg,
            OpCode::Call,
            TY_I64,
            NodeFlags::EMPTY,
            [helper_id as u32, m42_a.raw(), NodeId::NONE.raw()],
        );
        let total = emit_pure(
            &mut main_cfg,
            OpCode::IAdd,
            TY_I64,
            [call_res.raw(), m42_b.raw(), 0],
        );
        emit_term(&mut main_cfg, OpCode::Return, [total.raw(), 0, 0]);
        module.functions.push(main_cfg.finish(main_id, 1));

        let spv = compile_module_spirv(&module).expect("call/dedup SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("call/dedup SPIR-V should validate");
        assert_eq!(info.function_count, 3);
        assert_eq!(info.constant_count, 5);

        let words = decode_words(&spv);
        let (mut const_42_count, mut call_count, mut pc) = (0usize, 0usize, 5usize);
        while pc < words.len() {
            let (wc, op) = ((words[pc] >> 16) as usize, (words[pc] & 0xFFFF) as u16);
            if op == OP_CONSTANT && wc == 5 && words[pc + 3] == 42 && words[pc + 4] == 0 {
                const_42_count += 1;
            }
            if op == OP_FUNCTION_CALL {
                call_count += 1;
            }
            pc += wc;
        }
        assert_eq!(const_42_count, 1, "constant 42 must be deduplicated");
        assert_eq!(
            call_count, 2,
            "main calls helper and GLCompute wrapper calls main"
        );
    }

    #[test]
    fn validator_detects_tampered_magic_alignment_truncation_and_unbalanced_fn() {
        let fn_id = 1u64;
        let mut module = module_with_sigs("tamper_test", fn_id, &[(fn_id, "main", 0)]);
        let mut cfg = single_block_cfg();
        let c7 = emit_i64(&mut cfg, 7);
        emit_term(&mut cfg, OpCode::Return, [c7.raw(), 0, 0]);
        module.functions.push(cfg.finish(fn_id, 1));

        let valid = compile_module_spirv(&module).expect("baseline compile should succeed");
        assert!(validate_spirv_binary(&valid).is_ok());

        let mut bad_magic = valid.clone();
        bad_magic[0] ^= 0xFF;
        assert!(matches!(
            validate_spirv_binary(&bad_magic),
            Err(SpirvEmitError::InvalidMagic { .. })
        ));
        assert!(matches!(
            validate_spirv_binary(&valid[..valid.len() - 1]),
            Err(SpirvEmitError::UnalignedBinary { .. })
        ));
        assert!(matches!(
            validate_spirv_binary(&valid[..12]),
            Err(SpirvEmitError::TruncatedHeader { .. })
        ));
        assert!(matches!(
            validate_spirv_binary(&valid[..valid.len() - 8]),
            Err(SpirvEmitError::TruncatedInstruction { .. }
                | SpirvEmitError::UnbalancedFunction { .. })
        ));
        assert!(matches!(
            validate_spirv_binary(&valid[..valid.len() - 4]),
            Err(SpirvEmitError::UnbalancedFunction { .. })
        ));

        let mut inflated = valid.clone();
        let last_word_start = inflated.len() - 4;
        inflated[last_word_start..]
            .copy_from_slice(&((99u32 << 16) | u32::from(OP_FUNCTION_END)).to_le_bytes());
        assert!(matches!(
            validate_spirv_binary(&inflated),
            Err(SpirvEmitError::TruncatedInstruction { .. })
        ));
    }
}
