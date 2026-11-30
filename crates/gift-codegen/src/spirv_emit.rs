//! Real, zero-dependency, deterministic SPIR-V 1.6 (`.spv`) binary compute
//! shader compiler and structural validator from [`gift_ir::module::UpqModule`].
//!
//! Emits standard SPIR-V 1.6 little-endian word streams in spec-mandated
//! logical layout order:
//! 1. Header (`0x07230203` magic, `0x00010600` v1.6, `0x47494654` `"GIFT"`, `bound`, schema `0`)
//! 2. `OpCapability Shader` + `OpCapability Int64`
//! 3. `OpMemoryModel Logical GLSL450`
//! 4. `OpEntryPoint GLCompute %main_entry "main"`
//! 5. `OpExecutionMode %main_entry LocalSize 1 1 1`
//! 6. `OpName` debug names for entry point and compiled functions
//! 7. Types & deduplicated 64-bit integer constants
//! 8. Compiled functions and `GLCompute` entry-point wrapper

use std::collections::BTreeMap;
use std::fmt;

use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena};

/// SPIR-V binary magic number (`0x07230203`).
pub const SPIRV_MAGIC: u32 = 0x0723_0203;
/// SPIR-V 1.6 binary version word (`(1 << 16) | (6 << 8)`).
pub const SPIRV_VERSION_1_6: u32 = 0x0001_0600;
/// Gift compiler generator magic word (`"GIFT"` in big-endian ASCII).
pub const SPIRV_GENERATOR_GIFT: u32 = 0x4749_4654;

// --- SPIR-V 1.6 Capabilities, Addressing/Memory/Execution Models & Modes ---
const CAPABILITY_SHADER: u32 = 1;
const CAPABILITY_INT64: u32 = 11;
const ADDRESSING_MODEL_LOGICAL: u32 = 0;
const MEMORY_MODEL_GLSL450: u32 = 1;
const EXECUTION_MODEL_GL_COMPUTE: u32 = 5;
const EXECUTION_MODE_LOCAL_SIZE: u32 = 17;
const FUNCTION_CONTROL_NONE: u32 = 0;

// --- SPIR-V 1.6 Opcodes ---
const OP_NAME: u16 = 5;
const OP_MEMORY_MODEL: u16 = 14;
const OP_ENTRY_POINT: u16 = 15;
const OP_EXECUTION_MODE: u16 = 16;
const OP_CAPABILITY: u16 = 17;

const OP_TYPE_VOID: u16 = 19;
const OP_TYPE_BOOL: u16 = 20;
const OP_TYPE_INT: u16 = 21;
const OP_TYPE_FUNCTION: u16 = 33;

const OP_CONSTANT_TRUE: u16 = 41;
const OP_CONSTANT_FALSE: u16 = 42;
const OP_CONSTANT: u16 = 43;

const OP_FUNCTION: u16 = 54;
const OP_FUNCTION_PARAMETER: u16 = 55;
const OP_FUNCTION_END: u16 = 56;
const OP_FUNCTION_CALL: u16 = 57;

const OP_COPY_OBJECT: u16 = 83;

const OP_S_NEGATE: u16 = 126;
const OP_I_ADD: u16 = 128;
const OP_I_SUB: u16 = 130;
const OP_I_MUL: u16 = 132;
const OP_U_DIV: u16 = 134;
const OP_S_DIV: u16 = 135;
const OP_U_MOD: u16 = 137;
const OP_S_REM: u16 = 138;

const OP_SELECT: u16 = 169;
const OP_I_EQUAL: u16 = 170;
const OP_I_NOT_EQUAL: u16 = 171;
const OP_U_GREATER_THAN: u16 = 172;
const OP_S_GREATER_THAN: u16 = 173;
const OP_U_GREATER_THAN_EQUAL: u16 = 174;
const OP_S_GREATER_THAN_EQUAL: u16 = 175;
const OP_U_LESS_THAN: u16 = 176;
const OP_S_LESS_THAN: u16 = 177;
const OP_U_LESS_THAN_EQUAL: u16 = 178;
const OP_S_LESS_THAN_EQUAL: u16 = 179;

const OP_SHIFT_RIGHT_LOGICAL: u16 = 194;
const OP_SHIFT_RIGHT_ARITHMETIC: u16 = 195;
const OP_SHIFT_LEFT_LOGICAL: u16 = 196;
const OP_BITWISE_OR: u16 = 197;
const OP_BITWISE_XOR: u16 = 198;
const OP_BITWISE_AND: u16 = 199;
const OP_NOT: u16 = 200;

const OP_PHI: u16 = 245;
const OP_LABEL: u16 = 248;
const OP_BRANCH: u16 = 249;
const OP_BRANCH_CONDITIONAL: u16 = 250;
const OP_SWITCH: u16 = 251;
const OP_RETURN: u16 = 253;
const OP_RETURN_VALUE: u16 = 254;
const OP_UNREACHABLE: u16 = 255;

/// Errors produced during SPIR-V 1.6 compilation or structural validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum SpirvEmitError {
    /// Input [`UpqModule`] contains no functions to compile.
    EmptyModule,
    /// Configured `entry_fn_id` was not found in `UpqModule::functions`.
    MissingEntryFunction { fn_def_id: u64 },
    /// A function arena failed structural [`UpqFunctionArena::validate`].
    InvalidArena { fn_def_id: u64 },
    /// A node carries a reserved or invalid UPQ opcode byte.
    InvalidOpCode {
        fn_def_id: u64,
        node_idx: usize,
        raw_op: u8,
    },
    /// A valid UPQ opcode is not supported by the SPIR-V compute emitter.
    UnsupportedOpCode {
        fn_def_id: u64,
        node_idx: usize,
        opcode: &'static str,
    },
    /// An `ICmp` node carries an invalid [`CmpPred`] discriminant.
    InvalidCmpPred {
        fn_def_id: u64,
        node_idx: usize,
        raw_pred: u32,
    },
    /// A node operand references an out-of-bounds or non-value [`NodeId`].
    OperandOutOfBounds {
        fn_def_id: u64,
        node_idx: usize,
        operand: u32,
        node_count: usize,
    },
    /// A control-flow target references an out-of-bounds [`gift_ir::upq::BlockId`].
    BlockOutOfBounds {
        fn_def_id: u64,
        block_idx: usize,
        block_count: usize,
    },
    /// A `Call` or `TailCall` references an unknown `fn_def_id`.
    UnresolvedCallee { fn_def_id: u64, callee_id: u64 },
    /// A `Call` or `TailCall` argument count does not match the callee signature.
    CallArityMismatch {
        fn_def_id: u64,
        callee_id: u64,
        expected: usize,
        got: usize,
    },
    /// An `ExtSlice` operand range is out of bounds of `ext_operands`.
    InvalidExtSlice {
        fn_def_id: u64,
        offset: u32,
        len: u32,
    },
    /// SPIR-V binary byte length is not a multiple of 4 bytes.
    UnalignedBinary { byte_len: usize },
    /// SPIR-V binary is shorter than the mandatory 20-byte (5-word) header.
    TruncatedHeader { byte_len: usize },
    /// SPIR-V binary header carries an invalid magic word.
    InvalidMagic { found: u32 },
    /// SPIR-V binary header carries an invalid version word.
    InvalidVersion { found: u32 },
    /// SPIR-V binary header carries a zero ID bound.
    InvalidBound { bound: u32 },
    /// SPIR-V binary header carries a non-zero reserved instruction schema.
    InvalidSchema { schema: u32 },
    /// An instruction header has a word count of `0`.
    ZeroWordCount { word_offset: usize },
    /// An instruction's declared word count overruns the binary stream.
    TruncatedInstruction {
        word_offset: usize,
        expected_words: usize,
        remaining_words: usize,
    },
    /// An instruction uses a SPIR-V `<id>` outside `1..bound`.
    IdOutOfBound {
        word_offset: usize,
        opcode: u16,
        id: u32,
        bound: u32,
    },
    /// `OpFunction` / `OpFunctionEnd` nesting is unbalanced or invalid.
    UnbalancedFunction { word_offset: usize, detail: String },
    /// Instruction operand count violates SPIR-V structural rules.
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
            Self::InvalidSchema { schema } => {
                write!(f, "invalid non-zero SPIR-V schema {schema}")
            }
            Self::ZeroWordCount { word_offset } => {
                write!(f, "SPIR-V instruction at word {word_offset} has word_count 0")
            }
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
    /// SPIR-V binary version word (e.g. `0x0001_0600` for SPIR-V 1.6).
    pub version: u32,
    /// Generator magic word (e.g. `0x4749_4654` for `"GIFT"`).
    pub generator_id: u32,
    /// Header ID bound (`max_id + 1`).
    pub bound: u32,
    /// Total number of 32-bit words in the module (including 5-word header).
    pub word_count: usize,
    /// Total number of instructions following the 5-word header.
    pub instruction_count: usize,
    /// Number of balanced `OpFunction`..`OpFunctionEnd` definitions.
    pub function_count: usize,
    /// Number of `OpConstant` / `OpConstantTrue` / `OpConstantFalse` definitions.
    pub constant_count: usize,
    /// Number of `OpEntryPoint` declarations.
    pub entry_point_count: usize,
    /// Capabilities declared via `OpCapability` in stream order.
    pub capabilities: Vec<u32>,
}

/// Metadata for a compiled UPQ function in the SPIR-V module.
#[derive(Debug, Clone)]
struct CompiledFnMeta {
    spirv_id: u32,
    fn_type_id: u32,
    param_count: u32,
    debug_name: String,
}

/// Deterministic SPIR-V 1.6 word-stream builder with monotonic `<id>` allocation.
struct SpirvBuilder {
    next_id: u32,
    cap_words: Vec<u32>,
    mem_model_words: Vec<u32>,
    entry_words: Vec<u32>,
    exec_mode_words: Vec<u32>,
    debug_words: Vec<u32>,
    type_const_words: Vec<u32>,
    fn_words: Vec<u32>,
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
        let mut builder = Self {
            next_id: 1,
            cap_words: Vec::new(),
            mem_model_words: Vec::new(),
            entry_words: Vec::new(),
            exec_mode_words: Vec::new(),
            debug_words: Vec::new(),
            type_const_words: Vec::new(),
            fn_words: Vec::new(),
            ty_void: 0,
            ty_bool: 0,
            ty_i64: 0,
            ty_fn_void: 0,
            fn_type_by_arity: BTreeMap::new(),
            const_true: 0,
            const_false: 0,
            const_i64_map: BTreeMap::new(),
        };

        // Allocate canonical scalar and void-entry types first.
        builder.ty_void = builder.alloc_id();
        builder.ty_bool = builder.alloc_id();
        builder.ty_i64 = builder.alloc_id();
        builder.ty_fn_void = builder.alloc_id();
        builder.const_true = builder.alloc_id();
        builder.const_false = builder.alloc_id();

        // Always intern 0 and 1 for boolean/unit/default conversions.
        builder.intern_const_i64(0);
        builder.intern_const_i64(1);

        builder
    }

    fn alloc_id(&mut self) -> u32 {
        let id = self.next_id;
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("SPIR-V <id> space overflow");
        id
    }

    fn intern_fn_type(&mut self, param_count: u32) -> u32 {
        if let Some(&existing) = self.fn_type_by_arity.get(&param_count) {
            return existing;
        }
        let id = self.alloc_id();
        self.fn_type_by_arity.insert(param_count, id);
        id
    }

    fn intern_const_i64(&mut self, value: i64) -> u32 {
        if let Some(&existing) = self.const_i64_map.get(&value) {
            return existing;
        }
        let id = self.alloc_id();
        self.const_i64_map.insert(value, id);
        id
    }

    fn const_i64_id(&self, value: i64) -> u32 {
        *self
            .const_i64_map
            .get(&value)
            .expect("i64 constant must be interned before function lowering")
    }

    fn push_inst(buf: &mut Vec<u32>, opcode: u16, operands: &[u32]) {
        let word_count = u32::try_from(1 + operands.len()).expect("SPIR-V instruction word overflow");
        buf.push((word_count << 16) | u32::from(opcode));
        buf.extend_from_slice(operands);
    }

    fn encode_string(s: &str, out: &mut Vec<u32>) {
        let mut bytes = s.as_bytes().to_vec();
        bytes.push(0);
        let rem = bytes.len() & 3;
        if rem != 0 {
            bytes.resize(bytes.len() + (4 - rem), 0);
        }
        for chunk in bytes.as_chunks::<4>().0 {
            out.push(u32::from_le_bytes(*chunk));
        }
    }

    fn emit_header_sections(&mut self, main_entry_id: u32, fn_metas: &[CompiledFnMeta]) {
        // 1. Capabilities
        Self::push_inst(&mut self.cap_words, OP_CAPABILITY, &[CAPABILITY_SHADER]);
        Self::push_inst(&mut self.cap_words, OP_CAPABILITY, &[CAPABILITY_INT64]);

        // 2. Memory model
        Self::push_inst(
            &mut self.mem_model_words,
            OP_MEMORY_MODEL,
            &[ADDRESSING_MODEL_LOGICAL, MEMORY_MODEL_GLSL450],
        );

        // 3. Entry point
        let mut ep_ops = vec![EXECUTION_MODEL_GL_COMPUTE, main_entry_id];
        Self::encode_string("main", &mut ep_ops);
        Self::push_inst(&mut self.entry_words, OP_ENTRY_POINT, &ep_ops);

        // 4. Execution mode: LocalSize 1 1 1
        Self::push_inst(
            &mut self.exec_mode_words,
            OP_EXECUTION_MODE,
            &[main_entry_id, EXECUTION_MODE_LOCAL_SIZE, 1, 1, 1],
        );

        // 5. Debug OpName entries
        let mut main_name_ops = vec![main_entry_id];
        Self::encode_string("main", &mut main_name_ops);
        Self::push_inst(&mut self.debug_words, OP_NAME, &main_name_ops);

        for meta in fn_metas {
            let mut ops = vec![meta.spirv_id];
            Self::encode_string(&meta.debug_name, &mut ops);
            Self::push_inst(&mut self.debug_words, OP_NAME, &ops);
        }

        // 6. Types & deduplicated constants
        Self::push_inst(&mut self.type_const_words, OP_TYPE_VOID, &[self.ty_void]);
        Self::push_inst(&mut self.type_const_words, OP_TYPE_BOOL, &[self.ty_bool]);
        Self::push_inst(
            &mut self.type_const_words,
            OP_TYPE_INT,
            &[self.ty_i64, 64, 1],
        );
        Self::push_inst(
            &mut self.type_const_words,
            OP_TYPE_FUNCTION,
            &[self.ty_fn_void, self.ty_void],
        );

        for (&arity, &fn_ty_id) in &self.fn_type_by_arity {
            let mut ops = Vec::with_capacity(2 + arity as usize);
            ops.push(fn_ty_id);
            ops.push(self.ty_i64);
            for _ in 0..arity {
                ops.push(self.ty_i64);
            }
            Self::push_inst(&mut self.type_const_words, OP_TYPE_FUNCTION, &ops);
        }

        Self::push_inst(
            &mut self.type_const_words,
            OP_CONSTANT_TRUE,
            &[self.ty_bool, self.const_true],
        );
        Self::push_inst(
            &mut self.type_const_words,
            OP_CONSTANT_FALSE,
            &[self.ty_bool, self.const_false],
        );

        for (&val, &const_id) in &self.const_i64_map {
            let bits = val as u64;
            let lo = bits as u32;
            let hi = (bits >> 32) as u32;
            Self::push_inst(
                &mut self.type_const_words,
                OP_CONSTANT,
                &[self.ty_i64, const_id, lo, hi],
            );
        }
    }

    fn finish_bytes(self) -> Vec<u8> {
        let total_words = 5
            + self.cap_words.len()
            + self.mem_model_words.len()
            + self.entry_words.len()
            + self.exec_mode_words.len()
            + self.debug_words.len()
            + self.type_const_words.len()
            + self.fn_words.len();

        let mut bytes = Vec::with_capacity(total_words * 4);
        let header = [
            SPIRV_MAGIC,
            SPIRV_VERSION_1_6,
            SPIRV_GENERATOR_GIFT,
            self.next_id,
            0,
        ];
        for word in header {
            bytes.extend_from_slice(&word.to_le_bytes());
        }
        for section in [
            &self.cap_words,
            &self.mem_model_words,
            &self.entry_words,
            &self.exec_mode_words,
            &self.debug_words,
            &self.type_const_words,
            &self.fn_words,
        ] {
            for &word in section {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
        }
        bytes
    }
}

fn resolve_param_count(module: &UpqModule, arena: &UpqFunctionArena) -> u32 {
    let sig_params = module
        .find_sig_by_id(arena.fn_def_id)
        .map_or(0, |sig| sig.param_count);
    let mut max_param = sig_params;
    for node in &arena.nodes {
        if node.opcode() == Some(OpCode::Param) {
            max_param = max_param.max(node.a.saturating_add(1));
        }
    }
    max_param
}

fn resolve_entry_fn_id(module: &UpqModule) -> Result<u64, SpirvEmitError> {
    if module.functions.is_empty() {
        return Err(SpirvEmitError::EmptyModule);
    }
    if let Some(entry_id) = module.entry_fn_id {
        if module.find_fn_by_id(entry_id).is_some() {
            return Ok(entry_id);
        }
        return Err(SpirvEmitError::MissingEntryFunction {
            fn_def_id: entry_id,
        });
    }
    if let Some(main_fn) = module.find_fn_by_name("main") {
        return Ok(main_fn.fn_def_id);
    }
    Ok(module.functions[0].fn_def_id)
}

fn lookup_value_id(
    arena: &UpqFunctionArena,
    node_value_ids: &[u32],
    node_idx: usize,
    operand: u32,
) -> Result<u32, SpirvEmitError> {
    let idx = operand as usize;
    let Some(&id) = node_value_ids.get(idx) else {
        return Err(SpirvEmitError::OperandOutOfBounds {
            fn_def_id: arena.fn_def_id,
            node_idx,
            operand,
            node_count: arena.nodes.len(),
        });
    };
    if id == 0 {
        return Err(SpirvEmitError::OperandOutOfBounds {
            fn_def_id: arena.fn_def_id,
            node_idx,
            operand,
            node_count: arena.nodes.len(),
        });
    }
    Ok(id)
}

fn ensure_bool_cond(
    builder: &mut SpirvBuilder,
    arena: &UpqFunctionArena,
    node_value_ids: &[u32],
    bool_id_by_node: &BTreeMap<usize, u32>,
    node_idx: usize,
    cond_operand: u32,
) -> Result<u32, SpirvEmitError> {
    let cond_idx = cond_operand as usize;
    if let Some(&bool_id) = bool_id_by_node.get(&cond_idx) {
        return Ok(bool_id);
    }
    let val_id = lookup_value_id(arena, node_value_ids, node_idx, cond_operand)?;
    let zero_id = builder.const_i64_id(0);
    let bool_id = builder.alloc_id();
    SpirvBuilder::push_inst(
        &mut builder.fn_words,
        OP_I_NOT_EQUAL,
        &[builder.ty_bool, bool_id, val_id, zero_id],
    );
    Ok(bool_id)
}

fn compile_upq_function(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    meta: &CompiledFnMeta,
    fn_meta_by_id: &BTreeMap<u64, CompiledFnMeta>,
    builder: &mut SpirvBuilder,
) -> Result<(), SpirvEmitError> {
    // Emit OpFunction header.
    SpirvBuilder::push_inst(
        &mut builder.fn_words,
        OP_FUNCTION,
        &[
            builder.ty_i64,
            meta.spirv_id,
            FUNCTION_CONTROL_NONE,
            meta.fn_type_id,
        ],
    );

    // Emit OpFunctionParameter instructions.
    let mut param_ids = Vec::with_capacity(meta.param_count as usize);
    for _ in 0..meta.param_count {
        let pid = builder.alloc_id();
        SpirvBuilder::push_inst(&mut builder.fn_words, OP_FUNCTION_PARAMETER, &[builder.ty_i64, pid]);
        param_ids.push(pid);
    }

    // Pre-allocate block label IDs (at least one entry block even for blockless arenas).
    let block_count = arena.block_spans.len();
    let label_count = block_count.max(1);
    let mut block_labels = Vec::with_capacity(label_count);
    for _ in 0..label_count {
        block_labels.push(builder.alloc_id());
    }

    // Pre-allocate SPIR-V value IDs for every node so OpPhi can reference back-edges.
    let zero_id = builder.const_i64_id(0);
    let one_id = builder.const_i64_id(1);
    let mut node_value_ids = vec![0u32; arena.nodes.len()];

    for (node_idx, node) in arena.nodes.iter().enumerate() {
        let op = node.opcode().ok_or(SpirvEmitError::InvalidOpCode {
            fn_def_id: arena.fn_def_id,
            node_idx,
            raw_op: node.op,
        })?;
        match op {
            OpCode::ConstInt => {
                let val = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
                node_value_ids[node_idx] = builder.const_i64_id(val);
            }
            OpCode::ConstBool => {
                node_value_ids[node_idx] = if node.a != 0 { one_id } else { zero_id };
            }
            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                node_value_ids[node_idx] = zero_id;
            }
            OpCode::Param => {
                let p_idx = node.a as usize;
                let pid = param_ids.get(p_idx).copied().unwrap_or(zero_id);
                node_value_ids[node_idx] = pid;
            }
            OpCode::Phi
            | OpCode::IAdd
            | OpCode::ISub
            | OpCode::IMul
            | OpCode::IDivS
            | OpCode::IDivU
            | OpCode::IRemS
            | OpCode::IRemU
            | OpCode::INeg
            | OpCode::BitAnd
            | OpCode::BitOr
            | OpCode::BitXor
            | OpCode::BitNot
            | OpCode::Shl
            | OpCode::ShrS
            | OpCode::ShrU
            | OpCode::ICmp
            | OpCode::Select
            | OpCode::CtSelect
            | OpCode::Call
            | OpCode::TailCall
            | OpCode::Load
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::Dup => {
                node_value_ids[node_idx] = builder.alloc_id();
            }
            OpCode::Nop
            | OpCode::Jump
            | OpCode::Branch
            | OpCode::Switch
            | OpCode::Return
            | OpCode::Trap
            | OpCode::Unreachable
            | OpCode::EffAbort
            | OpCode::Store
            | OpCode::Assert
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::Fence => {}
            other => {
                return Err(SpirvEmitError::UnsupportedOpCode {
                    fn_def_id: arena.fn_def_id,
                    node_idx,
                    opcode: other.name(),
                });
            }
        }
    }

    let mut bool_id_by_node: BTreeMap<usize, u32> = BTreeMap::new();

    // Build block node ranges: either explicit BlockSpans or one implicit block over all nodes.
    let block_ranges: Vec<(usize, usize)> = if arena.block_spans.is_empty() {
        vec![(0, arena.nodes.len())]
    } else {
        arena
            .block_spans
            .iter()
            .map(|span| {
                let start = span.node_start as usize;
                let end = start + (span.node_len as usize);
                (start, end)
            })
            .collect()
    };

    for (blk_idx, &(start, end)) in block_ranges.iter().enumerate() {
        SpirvBuilder::push_inst(&mut builder.fn_words, OP_LABEL, &[block_labels[blk_idx]]);

        // Pass 1: Emit all OpPhi instructions immediately after OpLabel (SPIR-V rule).
        for node_idx in start..end {
            let node = arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                continue;
            }
            let phi_id = node_value_ids[node_idx];
            let mut phi_ops = vec![builder.ty_i64, phi_id];
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice) {
                let pairs = arena
                    .ext_slice(node.a, node.b)
                    .ok_or(SpirvEmitError::InvalidExtSlice {
                        fn_def_id: arena.fn_def_id,
                        offset: node.a,
                        len: node.b,
                    })?;
                for chunk in pairs.as_chunks::<2>().0 {
                    let pred_blk = chunk[0] as usize;
                    if pred_blk >= block_labels.len() {
                        return Err(SpirvEmitError::BlockOutOfBounds {
                            fn_def_id: arena.fn_def_id,
                            block_idx: pred_blk,
                            block_count: block_labels.len(),
                        });
                    }
                    let incoming_val = lookup_value_id(arena, &node_value_ids, node_idx, chunk[1])?;
                    phi_ops.push(incoming_val);
                    phi_ops.push(block_labels[pred_blk]);
                }
            }
            SpirvBuilder::push_inst(&mut builder.fn_words, OP_PHI, &phi_ops);
        }

        // Pass 2: Emit all non-Phi instructions and stop at the block terminator.
        let mut terminated = false;
        for node_idx in start..end {
            if terminated {
                break;
            }
            let node = arena.nodes[node_idx];
            let op = node.opcode().ok_or(SpirvEmitError::InvalidOpCode {
                fn_def_id: arena.fn_def_id,
                node_idx,
                raw_op: node.op,
            })?;
            let dst_id = node_value_ids[node_idx];

            match op {
                OpCode::Phi
                | OpCode::ConstInt
                | OpCode::ConstBool
                | OpCode::ConstUnit
                | OpCode::ZeroInit
                | OpCode::StackSlot
                | OpCode::Param
                | OpCode::Nop
                | OpCode::Store
                | OpCode::Assert
                | OpCode::Assume
                | OpCode::ProofWitness
                | OpCode::GhostEval
                | OpCode::CostTick
                | OpCode::PotentialShift
                | OpCode::EndLoan
                | OpCode::Drop
                | OpCode::Fence => {}

                OpCode::Load
                | OpCode::SExt
                | OpCode::ZExt
                | OpCode::Trunc
                | OpCode::BitCast
                | OpCode::Dup => {
                    let src_id = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_COPY_OBJECT,
                        &[builder.ty_i64, dst_id, src_id],
                    );
                }

                OpCode::INeg => {
                    let src_id = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_S_NEGATE,
                        &[builder.ty_i64, dst_id, src_id],
                    );
                }

                OpCode::BitNot => {
                    let src_id = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_NOT,
                        &[builder.ty_i64, dst_id, src_id],
                    );
                }

                OpCode::IAdd
                | OpCode::ISub
                | OpCode::IMul
                | OpCode::IDivS
                | OpCode::IDivU
                | OpCode::IRemS
                | OpCode::IRemU
                | OpCode::BitAnd
                | OpCode::BitOr
                | OpCode::BitXor
                | OpCode::Shl
                | OpCode::ShrS
                | OpCode::ShrU => {
                    let lhs = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    let rhs = lookup_value_id(arena, &node_value_ids, node_idx, node.b)?;
                    let spirv_op = match op {
                        OpCode::IAdd => OP_I_ADD,
                        OpCode::ISub => OP_I_SUB,
                        OpCode::IMul => OP_I_MUL,
                        OpCode::IDivS => OP_S_DIV,
                        OpCode::IDivU => OP_U_DIV,
                        OpCode::IRemS => OP_S_REM,
                        OpCode::IRemU => OP_U_MOD,
                        OpCode::BitAnd => OP_BITWISE_AND,
                        OpCode::BitOr => OP_BITWISE_OR,
                        OpCode::BitXor => OP_BITWISE_XOR,
                        OpCode::Shl => OP_SHIFT_LEFT_LOGICAL,
                        OpCode::ShrS => OP_SHIFT_RIGHT_ARITHMETIC,
                        OpCode::ShrU => OP_SHIFT_RIGHT_LOGICAL,
                        _ => unreachable!(),
                    };
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        spirv_op,
                        &[builder.ty_i64, dst_id, lhs, rhs],
                    );
                }

                OpCode::ICmp => {
                    let pred = CmpPred::from_u32(node.c).ok_or(SpirvEmitError::InvalidCmpPred {
                        fn_def_id: arena.fn_def_id,
                        node_idx,
                        raw_pred: node.c,
                    })?;
                    let lhs = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    let rhs = lookup_value_id(arena, &node_value_ids, node_idx, node.b)?;
                    let cmp_op = match pred {
                        CmpPred::Eq => OP_I_EQUAL,
                        CmpPred::Ne => OP_I_NOT_EQUAL,
                        CmpPred::LtS => OP_S_LESS_THAN,
                        CmpPred::LeS => OP_S_LESS_THAN_EQUAL,
                        CmpPred::GtS => OP_S_GREATER_THAN,
                        CmpPred::GeS => OP_S_GREATER_THAN_EQUAL,
                        CmpPred::LtU => OP_U_LESS_THAN,
                        CmpPred::LeU => OP_U_LESS_THAN_EQUAL,
                        CmpPred::GtU => OP_U_GREATER_THAN,
                        CmpPred::GeU => OP_U_GREATER_THAN_EQUAL,
                    };
                    let cmp_bool = builder.alloc_id();
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        cmp_op,
                        &[builder.ty_bool, cmp_bool, lhs, rhs],
                    );
                    bool_id_by_node.insert(node_idx, cmp_bool);
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_SELECT,
                        &[builder.ty_i64, dst_id, cmp_bool, one_id, zero_id],
                    );
                }

                OpCode::Select | OpCode::CtSelect => {
                    let cond_bool = ensure_bool_cond(
                        builder,
                        arena,
                        &node_value_ids,
                        &bool_id_by_node,
                        node_idx,
                        node.a,
                    )?;
                    let true_val = lookup_value_id(arena, &node_value_ids, node_idx, node.b)?;
                    let false_val = lookup_value_id(arena, &node_value_ids, node_idx, node.c)?;
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_SELECT,
                        &[builder.ty_i64, dst_id, cond_bool, true_val, false_val],
                    );
                }

                OpCode::Call | OpCode::TailCall => {
                    let callee_id = u64::from(node.a);
                    let Some(callee_meta) = fn_meta_by_id.get(&callee_id) else {
                        if let Some(sig) = module.find_sig_by_id(callee_id) {
                            if BuiltinIntrinsic::from_name(&sig.name)
                                == Some(BuiltinIntrinsic::Trap)
                            {
                                SpirvBuilder::push_inst(&mut builder.fn_words, OP_UNREACHABLE, &[]);
                                terminated = true;
                                continue;
                            }
                            SpirvBuilder::push_inst(
                                &mut builder.fn_words,
                                OP_COPY_OBJECT,
                                &[builder.ty_i64, dst_id, zero_id],
                            );
                            if op == OpCode::TailCall {
                                SpirvBuilder::push_inst(
                                    &mut builder.fn_words,
                                    OP_RETURN_VALUE,
                                    &[dst_id],
                                );
                                terminated = true;
                            }
                            continue;
                        }
                        return Err(SpirvEmitError::UnresolvedCallee {
                            fn_def_id: arena.fn_def_id,
                            callee_id,
                        });
                    };

                    let expected = callee_meta.param_count as usize;
                    let args: Vec<u32> = match node.meta_decoded().operand_enc() {
                        OperandEnc::ExtSlice => arena
                            .ext_slice(node.b, node.c)
                            .ok_or(SpirvEmitError::InvalidExtSlice {
                                fn_def_id: arena.fn_def_id,
                                offset: node.b,
                                len: node.c,
                            })?
                            .to_vec(),
                        _ => {
                            let mut inline = Vec::with_capacity(expected.min(2));
                            if expected >= 1 && node.b != NodeId::NONE.raw() {
                                inline.push(node.b);
                            }
                            if expected >= 2 && node.c != NodeId::NONE.raw() {
                                inline.push(node.c);
                            }
                            inline
                        }
                    };

                    if args.len() != expected {
                        return Err(SpirvEmitError::CallArityMismatch {
                            fn_def_id: arena.fn_def_id,
                            callee_id,
                            expected,
                            got: args.len(),
                        });
                    }

                    let mut call_ops = Vec::with_capacity(3 + args.len());
                    call_ops.push(builder.ty_i64);
                    call_ops.push(dst_id);
                    call_ops.push(callee_meta.spirv_id);
                    for arg_node in args {
                        let arg_id = lookup_value_id(arena, &node_value_ids, node_idx, arg_node)?;
                        call_ops.push(arg_id);
                    }
                    SpirvBuilder::push_inst(&mut builder.fn_words, OP_FUNCTION_CALL, &call_ops);

                    if op == OpCode::TailCall {
                        SpirvBuilder::push_inst(&mut builder.fn_words, OP_RETURN_VALUE, &[dst_id]);
                        terminated = true;
                    }
                }

                OpCode::Jump => {
                    let target_blk = node.a as usize;
                    let Some(&target_label) = block_labels.get(target_blk) else {
                        return Err(SpirvEmitError::BlockOutOfBounds {
                            fn_def_id: arena.fn_def_id,
                            block_idx: target_blk,
                            block_count: block_labels.len(),
                        });
                    };
                    SpirvBuilder::push_inst(&mut builder.fn_words, OP_BRANCH, &[target_label]);
                    terminated = true;
                }

                OpCode::Branch => {
                    let then_blk = node.b as usize;
                    let else_blk = node.c as usize;
                    let Some(&then_label) = block_labels.get(then_blk) else {
                        return Err(SpirvEmitError::BlockOutOfBounds {
                            fn_def_id: arena.fn_def_id,
                            block_idx: then_blk,
                            block_count: block_labels.len(),
                        });
                    };
                    let Some(&else_label) = block_labels.get(else_blk) else {
                        return Err(SpirvEmitError::BlockOutOfBounds {
                            fn_def_id: arena.fn_def_id,
                            block_idx: else_blk,
                            block_count: block_labels.len(),
                        });
                    };
                    let cond_bool = ensure_bool_cond(
                        builder,
                        arena,
                        &node_value_ids,
                        &bool_id_by_node,
                        node_idx,
                        node.a,
                    )?;
                    SpirvBuilder::push_inst(
                        &mut builder.fn_words,
                        OP_BRANCH_CONDITIONAL,
                        &[cond_bool, then_label, else_label],
                    );
                    terminated = true;
                }

                OpCode::Switch => {
                    let slice = arena
                        .ext_slice(node.b, node.c)
                        .ok_or(SpirvEmitError::InvalidExtSlice {
                            fn_def_id: arena.fn_def_id,
                            offset: node.b,
                            len: node.c,
                        })?;
                    if slice.is_empty() {
                        return Err(SpirvEmitError::InvalidExtSlice {
                            fn_def_id: arena.fn_def_id,
                            offset: node.b,
                            len: node.c,
                        });
                    }
                    let sel_id = lookup_value_id(arena, &node_value_ids, node_idx, node.a)?;
                    let default_blk = slice[0] as usize;
                    let Some(&default_label) = block_labels.get(default_blk) else {
                        return Err(SpirvEmitError::BlockOutOfBounds {
                            fn_def_id: arena.fn_def_id,
                            block_idx: default_blk,
                            block_count: block_labels.len(),
                        });
                    };
                    let mut switch_ops = vec![sel_id, default_label];
                    for pair in slice[1..].as_chunks::<2>().0 {
                        let case_val = u64::from(pair[0]);
                        let case_blk = pair[1] as usize;
                        let Some(&case_label) = block_labels.get(case_blk) else {
                            return Err(SpirvEmitError::BlockOutOfBounds {
                                fn_def_id: arena.fn_def_id,
                                block_idx: case_blk,
                                block_count: block_labels.len(),
                            });
                        };
                        switch_ops.push(case_val as u32);
                        switch_ops.push((case_val >> 32) as u32);
                        switch_ops.push(case_label);
                    }
                    SpirvBuilder::push_inst(&mut builder.fn_words, OP_SWITCH, &switch_ops);
                    terminated = true;
                }

                OpCode::Return => {
                    let ret_id = if node.a == NodeId::NONE.raw() {
                        zero_id
                    } else {
                        lookup_value_id(arena, &node_value_ids, node_idx, node.a)?
                    };
                    SpirvBuilder::push_inst(&mut builder.fn_words, OP_RETURN_VALUE, &[ret_id]);
                    terminated = true;
                }

                OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                    SpirvBuilder::push_inst(&mut builder.fn_words, OP_UNREACHABLE, &[]);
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
            SpirvBuilder::push_inst(&mut builder.fn_words, OP_RETURN_VALUE, &[zero_id]);
        }
    }

    SpirvBuilder::push_inst(&mut builder.fn_words, OP_FUNCTION_END, &[]);
    Ok(())
}

/// Compiles a complete [`UpqModule`] into a validated SPIR-V 1.6 (`.spv`) binary
/// compute shader.
pub fn compile_module_spirv(module: &UpqModule) -> Result<Vec<u8>, SpirvEmitError> {
    let entry_fn_def_id = resolve_entry_fn_id(module)?;

    // Validate all arenas up front.
    for arena in &module.functions {
        if !arena.validate() {
            return Err(SpirvEmitError::InvalidArena {
                fn_def_id: arena.fn_def_id,
            });
        }
    }

    let mut builder = SpirvBuilder::new();
    let main_entry_id = builder.alloc_id();

    // Pre-scan all functions to allocate function IDs, deduplicated function types,
    // and deduplicated 64-bit integer constants.
    let mut fn_metas = Vec::with_capacity(module.functions.len());
    let mut fn_meta_by_id: BTreeMap<u64, CompiledFnMeta> = BTreeMap::new();

    for arena in &module.functions {
        let param_count = resolve_param_count(module, arena);
        let fn_type_id = builder.intern_fn_type(param_count);
        let spirv_id = builder.alloc_id();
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
                let val = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
                builder.intern_const_i64(val);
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

    // Emit logical layout sections 1..=6 (capabilities, memory model, entry point,
    // execution mode, debug names, types & deduplicated constants).
    builder.emit_header_sections(main_entry_id, &fn_metas);

    // Emit section 7: compiled UPQ functions.
    for (arena, meta) in module.functions.iter().zip(fn_metas.iter()) {
        compile_upq_function(module, arena, meta, &fn_meta_by_id, &mut builder)?;
    }

    // Emit GLCompute entry-point wrapper `%main_entry () -> void` calling the UPQ entry function.
    let entry_meta = fn_meta_by_id
        .get(&entry_fn_def_id)
        .ok_or(SpirvEmitError::MissingEntryFunction {
            fn_def_id: entry_fn_def_id,
        })?;
    let entry_label = builder.alloc_id();
    let entry_call_res = builder.alloc_id();
    let zero_id = builder.const_i64_id(0);

    SpirvBuilder::push_inst(
        &mut builder.fn_words,
        OP_FUNCTION,
        &[
            builder.ty_void,
            main_entry_id,
            FUNCTION_CONTROL_NONE,
            builder.ty_fn_void,
        ],
    );
    SpirvBuilder::push_inst(&mut builder.fn_words, OP_LABEL, &[entry_label]);

    let mut entry_call_ops = Vec::with_capacity(3 + entry_meta.param_count as usize);
    entry_call_ops.push(builder.ty_i64);
    entry_call_ops.push(entry_call_res);
    entry_call_ops.push(entry_meta.spirv_id);
    for _ in 0..entry_meta.param_count {
        entry_call_ops.push(zero_id);
    }
    SpirvBuilder::push_inst(&mut builder.fn_words, OP_FUNCTION_CALL, &entry_call_ops);
    SpirvBuilder::push_inst(&mut builder.fn_words, OP_RETURN, &[]);
    SpirvBuilder::push_inst(&mut builder.fn_words, OP_FUNCTION_END, &[]);

    let bytes = builder.finish_bytes();
    validate_spirv_binary(&bytes)?;
    Ok(bytes)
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
    let magic = words[0];
    if magic != SPIRV_MAGIC {
        return Err(SpirvEmitError::InvalidMagic { found: magic });
    }
    let version = words[1];
    if (version & 0xFF00_00FF) != 0 || (version >> 16) == 0 {
        return Err(SpirvEmitError::InvalidVersion { found: version });
    }
    let generator_id = words[2];
    let bound = words[3];
    if bound == 0 {
        return Err(SpirvEmitError::InvalidBound { bound });
    }
    let schema = words[4];
    if schema != 0 {
        return Err(SpirvEmitError::InvalidSchema { schema });
    }

    let mut pc = 5usize;
    let mut instruction_count = 0usize;
    let mut function_count = 0usize;
    let mut constant_count = 0usize;
    let mut entry_point_count = 0usize;
    let mut capabilities = Vec::new();
    let mut in_function = false;

    while pc < words.len() {
        let head = words[pc];
        let word_count = (head >> 16) as usize;
        let opcode = (head & 0xFFFF) as u16;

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
        match opcode {
            OP_CAPABILITY => {
                if word_count != 2 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                capabilities.push(operands[0]);
            }
            OP_MEMORY_MODEL => {
                if word_count != 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
            }
            OP_ENTRY_POINT => {
                if word_count < 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[1], bound, pc, opcode)?;
                entry_point_count += 1;
            }
            OP_EXECUTION_MODE | OP_NAME => {
                if word_count < 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
            }
            OP_TYPE_VOID | OP_TYPE_BOOL => {
                if word_count != 2 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
            }
            OP_TYPE_INT => {
                if word_count != 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
            }
            OP_TYPE_FUNCTION => {
                if word_count < 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_CONSTANT_TRUE | OP_CONSTANT_FALSE => {
                if word_count != 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
                constant_count += 1;
            }
            OP_CONSTANT => {
                if word_count < 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
                constant_count += 1;
            }
            OP_FUNCTION => {
                if in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("nested OpFunction before OpFunctionEnd"),
                    });
                }
                if word_count != 5 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
                check_id_in_bound(operands[3], bound, pc, opcode)?;
                in_function = true;
                function_count += 1;
            }
            OP_FUNCTION_PARAMETER => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpFunctionParameter outside OpFunction"),
                    });
                }
                if word_count != 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
            }
            OP_FUNCTION_END => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpFunctionEnd without matching OpFunction"),
                    });
                }
                if word_count != 1 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                in_function = false;
            }
            OP_LABEL | OP_BRANCH | OP_RETURN_VALUE => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("control-flow instruction outside OpFunction"),
                    });
                }
                if word_count != 2 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
            }
            OP_RETURN | OP_UNREACHABLE => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("terminator outside OpFunction"),
                    });
                }
                if word_count != 1 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
            }
            OP_BRANCH_CONDITIONAL => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpBranchConditional outside OpFunction"),
                    });
                }
                if word_count < 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
                check_id_in_bound(operands[2], bound, pc, opcode)?;
            }
            OP_FUNCTION_CALL => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpFunctionCall outside OpFunction"),
                    });
                }
                if word_count < 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_PHI => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpPhi outside OpFunction"),
                    });
                }
                if word_count < 3 || ((word_count - 3) & 1) != 0 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_SELECT => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpSelect outside OpFunction"),
                    });
                }
                if word_count != 6 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_COPY_OBJECT | OP_S_NEGATE | OP_NOT => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("unary instruction outside OpFunction"),
                    });
                }
                if word_count != 4 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_I_ADD
            | OP_I_SUB
            | OP_I_MUL
            | OP_U_DIV
            | OP_S_DIV
            | OP_U_MOD
            | OP_S_REM
            | OP_I_EQUAL
            | OP_I_NOT_EQUAL
            | OP_U_GREATER_THAN
            | OP_S_GREATER_THAN
            | OP_U_GREATER_THAN_EQUAL
            | OP_S_GREATER_THAN_EQUAL
            | OP_U_LESS_THAN
            | OP_S_LESS_THAN
            | OP_U_LESS_THAN_EQUAL
            | OP_S_LESS_THAN_EQUAL
            | OP_SHIFT_RIGHT_LOGICAL
            | OP_SHIFT_RIGHT_ARITHMETIC
            | OP_SHIFT_LEFT_LOGICAL
            | OP_BITWISE_OR
            | OP_BITWISE_XOR
            | OP_BITWISE_AND => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("binary instruction outside OpFunction"),
                    });
                }
                if word_count != 5 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                for &id in operands {
                    check_id_in_bound(id, bound, pc, opcode)?;
                }
            }
            OP_SWITCH => {
                if !in_function {
                    return Err(SpirvEmitError::UnbalancedFunction {
                        word_offset: pc,
                        detail: String::from("OpSwitch outside OpFunction"),
                    });
                }
                if word_count < 3 {
                    return Err(SpirvEmitError::MalformedInstruction {
                        word_offset: pc,
                        opcode,
                        word_count,
                    });
                }
                check_id_in_bound(operands[0], bound, pc, opcode)?;
                check_id_in_bound(operands[1], bound, pc, opcode)?;
            }
            _ => {}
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
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn meta_inline() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        )
    }

    fn meta_ext() -> NodeMeta {
        NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::ExtSlice,
        )
    }

    fn const_int_node(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
            val as u64,
            0,
        )
    }

    fn decode_words(bytes: &[u8]) -> Vec<u32> {
        let (chunks, rem) = bytes.as_chunks::<4>();
        assert!(rem.is_empty());
        chunks.iter().map(|c| u32::from_le_bytes(*c)).collect()
    }

    fn collect_opcodes(words: &[u32]) -> Vec<u16> {
        let mut ops = Vec::new();
        let mut pc = 5usize;
        while pc < words.len() {
            let head = words[pc];
            let wc = (head >> 16) as usize;
            let op = (head & 0xFFFF) as u16;
            ops.push(op);
            pc += wc;
        }
        ops
    }

    #[test]
    fn compiles_arithmetic_bitwise_and_validates_roundtrip() {
        let mut module = UpqModule::new("arith_spirv");
        module.intern_default_types();
        let fn_id = 1u64;
        module.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(fn_id);

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);

        let c10 = cfg.emit(const_int_node(10), TY_I64, DebugSpan::DUMMY);
        let c3 = cfg.emit(const_int_node(3), TY_I64, DebugSpan::DUMMY);
        let add = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                c10.raw(),
                c3.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let mul = cfg.emit(
            UpqNode::new(
                OpCode::IMul,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                add.raw(),
                c3.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let shl = cfg.emit(
            UpqNode::new(
                OpCode::Shl,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                mul.raw(),
                c3.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sdiv = cfg.emit(
            UpqNode::new(
                OpCode::IDivS,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                shl.raw(),
                c10.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let srem = cfg.emit(
            UpqNode::new(
                OpCode::IRemS,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                sdiv.raw(),
                c3.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let xor_val = cfg.emit(
            UpqNode::new(
                OpCode::BitXor,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                srem.raw(),
                c10.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                xor_val.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(fn_id, 1));

        let spv = compile_module_spirv(&module).expect("SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("SPIR-V validation should succeed");

        assert_eq!(info.version, SPIRV_VERSION_1_6);
        assert_eq!(info.generator_id, SPIRV_GENERATOR_GIFT);
        assert_eq!(info.entry_point_count, 1);
        assert_eq!(info.function_count, 2); // gift_main + GLCompute main wrapper
        assert_eq!(info.capabilities, vec![CAPABILITY_SHADER, CAPABILITY_INT64]);

        let words = decode_words(&spv);
        assert_eq!(words[0], SPIRV_MAGIC);
        assert_eq!(words[1], SPIRV_VERSION_1_6);
        assert_eq!(words[2], SPIRV_GENERATOR_GIFT);
        assert_eq!(words[3], info.bound);
        assert_eq!(words[4], 0);

        let ops = collect_opcodes(&words);
        assert!(ops.contains(&OP_I_ADD));
        assert!(ops.contains(&OP_I_MUL));
        assert!(ops.contains(&OP_SHIFT_LEFT_LOGICAL));
        assert!(ops.contains(&OP_S_DIV));
        assert!(ops.contains(&OP_S_REM));
        assert!(ops.contains(&OP_BITWISE_XOR));
        assert!(ops.contains(&OP_RETURN_VALUE));
        assert!(ops.contains(&OP_RETURN));
    }

    #[test]
    fn compiles_branching_icmp_select_and_phi_cfg() {
        let mut module = UpqModule::new("branch_phi");
        module.intern_default_types();
        let fn_id = 10u64;
        module.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from("choose"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(fn_id);

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        let b1 = cfg.new_block();
        let b2 = cfg.new_block();
        let b3 = cfg.new_block();

        cfg.switch_to_block(b0);
        let p0 = cfg.emit(
            UpqNode::new(
                OpCode::Param,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c5 = cfg.emit(const_int_node(5), TY_I64, DebugSpan::DUMMY);
        let cmp = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                p0.raw(),
                c5.raw(),
                CmpPred::LtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                cmp.raw(),
                b1.raw(),
                b2.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b1);
        let v_then = cfg.emit(const_int_node(100), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(
                OpCode::Jump,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                b3.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b2);
        let v_else = cfg.emit(const_int_node(200), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(
                OpCode::Jump,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                b3.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b3);
        let (phi_off, phi_len) = cfg.push_ext_operands(&[
            b1.raw(),
            v_then.raw(),
            b2.raw(),
            v_else.raw(),
        ]);
        let phi = cfg.emit(
            UpqNode::new(
                OpCode::Phi,
                meta_ext(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                phi_off,
                phi_len,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sel = cfg.emit(
            UpqNode::new(
                OpCode::Select,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                cmp.raw(),
                phi.raw(),
                c5.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                sel.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.add_edge(b0, b1);
        cfg.add_edge(b0, b2);
        cfg.add_edge(b1, b3);
        cfg.add_edge(b2, b3);
        module.functions.push(cfg.finish(fn_id, 1));

        let spv = compile_module_spirv(&module).expect("branch/phi SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("branch/phi SPIR-V should validate");
        assert_eq!(info.function_count, 2);

        let ops = collect_opcodes(&decode_words(&spv));
        assert!(ops.contains(&OP_S_LESS_THAN));
        assert!(ops.contains(&OP_BRANCH_CONDITIONAL));
        assert!(ops.contains(&OP_BRANCH));
        assert!(ops.contains(&OP_PHI));
        assert!(ops.contains(&OP_SELECT));
        assert!(ops.contains(&OP_FUNCTION_PARAMETER));
    }

    #[test]
    fn compiles_function_calls_and_deduplicates_constants() {
        let mut module = UpqModule::new("call_dedup");
        module.intern_default_types();
        let helper_id = 1u64;
        let main_id = 2u64;

        module.fn_sigs.push(IrFnSig {
            fn_def_id: helper_id,
            name: String::from("add_forty_two"),
            param_count: 1,
            param_types: vec![TY_I64],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.fn_sigs.push(IrFnSig {
            fn_def_id: main_id,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(main_id);

        // Helper function: param0 + 42
        let mut helper_cfg = CfgBuilder::new();
        let hb0 = helper_cfg.new_block();
        helper_cfg.switch_to_block(hb0);
        let hp0 = helper_cfg.emit(
            UpqNode::new(
                OpCode::Param,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                0,
                0,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let h42 = helper_cfg.emit(const_int_node(42), TY_I64, DebugSpan::DUMMY);
        let hsum = helper_cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                hp0.raw(),
                h42.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        helper_cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                hsum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(helper_cfg.finish(helper_id, 1));

        // Main function: uses 42 twice and calls add_forty_two(42)
        let mut main_cfg = CfgBuilder::new();
        let mb0 = main_cfg.new_block();
        main_cfg.switch_to_block(mb0);
        let m42_a = main_cfg.emit(const_int_node(42), TY_I64, DebugSpan::DUMMY);
        let m42_b = main_cfg.emit(const_int_node(42), TY_I64, DebugSpan::DUMMY);
        let call_res = main_cfg.emit(
            UpqNode::new(
                OpCode::Call,
                meta_inline(),
                NodeFlags::EMPTY,
                helper_id as u32,
                m42_a.raw(),
                NodeId::NONE.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let total = main_cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                call_res.raw(),
                m42_b.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        main_cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                total.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(main_cfg.finish(main_id, 1));

        let spv = compile_module_spirv(&module).expect("call/dedup SPIR-V compile should succeed");
        let info = validate_spirv_binary(&spv).expect("call/dedup SPIR-V should validate");

        // 2 UPQ functions + 1 GLCompute entry wrapper = 3 functions.
        assert_eq!(info.function_count, 3);
        // Constants: OpConstantTrue, OpConstantFalse, and deduplicated i64 {0, 1, 42} = 5 total.
        assert_eq!(info.constant_count, 5);

        let words = decode_words(&spv);
        let mut const_42_count = 0usize;
        let mut call_count = 0usize;
        let mut pc = 5usize;
        while pc < words.len() {
            let head = words[pc];
            let wc = (head >> 16) as usize;
            let op = (head & 0xFFFF) as u16;
            if op == OP_CONSTANT && wc == 5 && words[pc + 3] == 42 && words[pc + 4] == 0 {
                const_42_count += 1;
            }
            if op == OP_FUNCTION_CALL {
                call_count += 1;
            }
            pc += wc;
        }
        assert_eq!(const_42_count, 1, "constant 42 must be deduplicated");
        assert_eq!(call_count, 2, "main calls helper and GLCompute wrapper calls main");
    }

    #[test]
    fn validator_detects_tampered_magic_alignment_truncation_and_unbalanced_fn() {
        let mut module = UpqModule::new("tamper_test");
        module.intern_default_types();
        let fn_id = 1u64;
        module.fn_sigs.push(IrFnSig {
            fn_def_id: fn_id,
            name: String::from("main"),
            param_count: 0,
            param_types: Vec::new(),
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        });
        module.entry_fn_id = Some(fn_id);

        let mut cfg = CfgBuilder::new();
        let b0 = cfg.new_block();
        cfg.switch_to_block(b0);
        let c7 = cfg.emit(const_int_node(7), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline(),
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                c7.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(fn_id, 1));

        let valid = compile_module_spirv(&module).expect("baseline compile should succeed");
        assert!(validate_spirv_binary(&valid).is_ok());

        // 1. Invalid magic
        let mut bad_magic = valid.clone();
        bad_magic[0] ^= 0xFF;
        assert!(matches!(
            validate_spirv_binary(&bad_magic),
            Err(SpirvEmitError::InvalidMagic { .. })
        ));

        // 2. Unaligned byte length
        let unaligned = &valid[..valid.len() - 1];
        assert!(matches!(
            validate_spirv_binary(unaligned),
            Err(SpirvEmitError::UnalignedBinary { .. })
        ));

        // 3. Truncated header
        assert!(matches!(
            validate_spirv_binary(&valid[..12]),
            Err(SpirvEmitError::TruncatedHeader { .. })
        ));

        // 4. Truncated instruction word stream (drop final OpFunctionEnd + 1 word inside body)
        let truncated = &valid[..valid.len() - 8];
        assert!(matches!(
            validate_spirv_binary(truncated),
            Err(
                SpirvEmitError::TruncatedInstruction { .. }
                    | SpirvEmitError::UnbalancedFunction { .. }
            )
        ));

        // 5. Explicitly unbalanced OpFunction (drop only the final OpFunctionEnd word)
        let missing_end = &valid[..valid.len() - 4];
        assert!(matches!(
            validate_spirv_binary(missing_end),
            Err(SpirvEmitError::UnbalancedFunction { .. })
        ));

        // 6. Inflated instruction word count past end of stream
        let mut inflated = valid.clone();
        let last_word_start = inflated.len() - 4;
        let bogus_head = (99u32 << 16) | u32::from(OP_FUNCTION_END);
        inflated[last_word_start..].copy_from_slice(&bogus_head.to_le_bytes());
        assert!(matches!(
            validate_spirv_binary(&inflated),
            Err(SpirvEmitError::TruncatedInstruction { .. })
        ));
    }
}
