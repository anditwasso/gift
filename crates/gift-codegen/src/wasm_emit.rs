//! Real, deterministic WebAssembly 1.0 (`.wasm`) binary compiler from
//! [`gift_ir::module::UpqModule`].
//!
//! Under the default `wasm-wheels` feature, every production Wasm32 binary is
//! emitted via the Bytecode Alliance `wasm-encoder` crate (`Module`,
//! `TypeSection`, `FunctionSection`, `MemorySection`, `GlobalSection`,
//! `ExportSection`, `CodeSection`, `Function`, `Instruction`) and validated by
//! `wasmparser::validate`. A zero-dependency hand-rolled fallback encoder is
//! retained under `#[cfg(not(feature = "wasm-wheels"))]`.
//!
//! Enforces the `< 16 KiB` client budget ([`WASM_CLIENT_BUDGET_BYTES`]) and
//! structural validation ([`validate_wasm_binary`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::module::{BuiltinIntrinsic, CmpPred, UpqModule};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, UpqFunctionArena};

/// Gift deterministic Wasm client binary size budget (`< 16 KiB`).
pub const WASM_CLIENT_BUDGET_BYTES: usize = 16_384;
/// WebAssembly 1.0 binary magic header (`\0asm`).
pub const WASM_MAGIC: [u8; 4] = *b"\0asm";
/// WebAssembly 1.0 binary format version (`1`).
pub const WASM_VERSION: u32 = 1;
/// Initial linear-memory bump-pointer offset for aggregate allocations (`$heap_ptr`).
const HEAP_PTR_INIT: i32 = 16;

// Section IDs & value/signature tags
const SEC_CUSTOM: u8 = 0;
const SEC_TYPE: u8 = 1;
const SEC_FUNCTION: u8 = 3;
#[cfg(not(feature = "wasm-wheels"))]
const SEC_MEMORY: u8 = 5;
#[cfg(not(feature = "wasm-wheels"))]
const SEC_GLOBAL: u8 = 6;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;
const FUNC_TYPE_TAG: u8 = 0x60;
#[cfg(not(feature = "wasm-wheels"))]
const BLOCKTYPE_VOID: u8 = 0x40;
const VALTYPE_I32: u8 = 0x7F;
const VALTYPE_I64: u8 = 0x7E;
const VALTYPE_F32: u8 = 0x7D;
const VALTYPE_F64: u8 = 0x7C;
#[cfg(not(feature = "wasm-wheels"))]
const EXPORT_KIND_FUNC: u8 = 0x00;

// Wasm 1.0 opcodes referenced directly in lowering, fallback encoding, or tests
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_UNREACHABLE: u8 = 0x00;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_BLOCK: u8 = 0x02;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_LOOP: u8 = 0x03;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_IF: u8 = 0x04;
#[cfg(not(feature = "wasm-wheels"))]
const OP_ELSE: u8 = 0x05;
const OP_END: u8 = 0x0B;
#[cfg(not(feature = "wasm-wheels"))]
const OP_BR: u8 = 0x0C;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_BR_IF: u8 = 0x0D;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_BR_TABLE: u8 = 0x0E;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_RETURN: u8 = 0x0F;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_CALL: u8 = 0x10;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_DROP: u8 = 0x1A;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_SELECT: u8 = 0x1B;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_LOCAL_GET: u8 = 0x20;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_LOCAL_SET: u8 = 0x21;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_LOCAL_TEE: u8 = 0x22;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_GLOBAL_GET: u8 = 0x23;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_GLOBAL_SET: u8 = 0x24;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_LOAD: u8 = 0x29;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_STORE: u8 = 0x37;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I32_CONST: u8 = 0x41;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_CONST: u8 = 0x42;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I32_EQZ: u8 = 0x45;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I64_EQ: u8 = 0x51;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I64_NE: u8 = 0x52;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_GE_S: u8 = 0x59;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I32_ADD: u8 = 0x6A;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_ADD: u8 = 0x7C;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I64_SUB: u8 = 0x7D;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_DIV_S: u8 = 0x7F;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_REM_S: u8 = 0x81;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I64_XOR: u8 = 0x85;
#[cfg(not(feature = "wasm-wheels"))]
const OP_I32_WRAP_I64: u8 = 0xA7;
#[cfg(any(test, not(feature = "wasm-wheels")))]
const OP_I64_EXTEND_I32_U: u8 = 0xAD;

/// Returns `true` if `op` maps directly to a binary `i64` Wasm instruction.
const fn is_i64_binop(op: OpCode) -> bool {
    matches!(
        op,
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
            | OpCode::ShrU
    )
}

#[cfg(not(feature = "wasm-wheels"))]
const fn binop_wasm_byte(op: OpCode) -> u8 {
    match op {
        OpCode::IAdd => OP_I64_ADD,
        OpCode::ISub => OP_I64_SUB,
        OpCode::IMul => 0x7E,
        OpCode::IDivS => OP_I64_DIV_S,
        OpCode::IDivU => 0x80,
        OpCode::IRemS => OP_I64_REM_S,
        OpCode::IRemU => 0x82,
        OpCode::BitAnd => 0x83,
        OpCode::BitOr => 0x84,
        OpCode::BitXor => OP_I64_XOR,
        OpCode::Shl => 0x86,
        OpCode::ShrS => 0x87,
        OpCode::ShrU => 0x88,
        _ => OP_UNREACHABLE,
    }
}

#[cfg(not(feature = "wasm-wheels"))]
const fn cmp_wasm_byte(pred: CmpPred) -> u8 {
    match pred {
        CmpPred::Eq => OP_I64_EQ,
        CmpPred::Ne => OP_I64_NE,
        CmpPred::LtS => 0x53,
        CmpPred::LtU => 0x54,
        CmpPred::GtS => 0x55,
        CmpPred::GtU => 0x56,
        CmpPred::LeS => 0x57,
        CmpPred::LeU => 0x58,
        CmpPred::GeS => OP_I64_GE_S,
        CmpPred::GeU => 0x5A,
    }
}

/// Errors produced during deterministic WebAssembly 1.0 compilation or validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum WasmEmitError {
    /// Input [`UpqModule`] contains no functions to compile.
    EmptyModule,
    /// A function arena failed structural [`UpqFunctionArena::validate`].
    InvalidArena { fn_def_id: u64 },
    /// A node carries a reserved or invalid UPQ opcode byte.
    InvalidOpCode { fn_def_id: u64, node_idx: usize, raw_op: u8 },
    /// A valid UPQ opcode is not supported by the deterministic Wasm32 emitter.
    UnsupportedOpCode { fn_def_id: u64, node_idx: usize, opcode: &'static str },
    /// An `ICmp` node carries an invalid [`CmpPred`] discriminant.
    InvalidCmpPred { fn_def_id: u64, node_idx: usize, raw_pred: u32 },
    /// A node operand references an out-of-bounds [`NodeId`].
    OperandOutOfBounds { fn_def_id: u64, node_idx: usize, operand: u32, node_count: usize },
    /// A control-flow target references an out-of-bounds [`gift_ir::upq::BlockId`].
    BlockOutOfBounds { fn_def_id: u64, block_idx: usize, block_count: usize },
    /// A `Call` or `TailCall` references an unknown `fn_def_id`.
    UnresolvedCallee { fn_def_id: u64, callee_id: u64 },
    /// A `Call` or `TailCall` argument count does not match the callee signature.
    CallArityMismatch { fn_def_id: u64, callee_id: u64, expected: usize, got: usize },
    /// An `ExtSlice` operand range is out of bounds of `ext_operands`.
    InvalidExtSlice { fn_def_id: u64, offset: u32, len: u32 },
    /// Emitted `.wasm` binary meets or exceeds [`WASM_CLIENT_BUDGET_BYTES`].
    ClientBudgetExceeded { actual_bytes: usize, budget_bytes: usize },
    /// Structural WebAssembly binary validation failed.
    ValidationFailed(String),
}

impl fmt::Display for WasmEmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyModule => write!(f, "UpqModule contains no functions"),
            Self::InvalidArena { fn_def_id } => {
                write!(f, "UpqFunctionArena fn_def_id={fn_def_id} failed structural validation")
            }
            Self::InvalidOpCode { fn_def_id, node_idx, raw_op } => {
                write!(f, "invalid UPQ opcode {raw_op:#04x} at fn_def_id={fn_def_id} node {node_idx}")
            }
            Self::UnsupportedOpCode { fn_def_id, node_idx, opcode } => {
                write!(f, "unsupported UPQ opcode {opcode} at fn_def_id={fn_def_id} node {node_idx}")
            }
            Self::InvalidCmpPred { fn_def_id, node_idx, raw_pred } => {
                write!(f, "invalid ICmp predicate {raw_pred} at fn_def_id={fn_def_id} node {node_idx}")
            }
            Self::OperandOutOfBounds { fn_def_id, node_idx, operand, node_count } => write!(
                f,
                "operand NodeId({operand}) out of bounds (node_count={node_count}) at fn_def_id={fn_def_id} node {node_idx}"
            ),
            Self::BlockOutOfBounds { fn_def_id, block_idx, block_count } => write!(
                f,
                "target BlockId({block_idx}) out of bounds (block_count={block_count}) in fn_def_id={fn_def_id}"
            ),
            Self::UnresolvedCallee { fn_def_id, callee_id } => {
                write!(f, "unresolved callee fn_def_id={callee_id} called from fn_def_id={fn_def_id}")
            }
            Self::CallArityMismatch { fn_def_id, callee_id, expected, got } => write!(
                f,
                "call arity mismatch in fn_def_id={fn_def_id} calling fn_def_id={callee_id}: expected {expected}, got {got}"
            ),
            Self::InvalidExtSlice { fn_def_id, offset, len } => {
                write!(f, "invalid ext_operands slice ({offset}, {len}) in fn_def_id={fn_def_id}")
            }
            Self::ClientBudgetExceeded { actual_bytes, budget_bytes } => write!(
                f,
                "Wasm client binary size {actual_bytes} bytes violates < {budget_bytes} byte budget"
            ),
            Self::ValidationFailed(msg) => write!(f, "Wasm binary validation failed: {msg}"),
        }
    }
}

impl std::error::Error for WasmEmitError {}

fn val_err(msg: impl Into<String>) -> WasmEmitError {
    WasmEmitError::ValidationFailed(msg.into())
}

/// Structural summary returned by [`validate_wasm_binary`] on a well-formed `.wasm` module.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct WasmModuleInfo {
    /// Binary format version (must be `1`).
    pub version: u32,
    /// Total byte length of the validated binary.
    pub total_bytes: usize,
    /// Whether `total_bytes < WASM_CLIENT_BUDGET_BYTES` (`16_384`).
    pub within_client_budget: bool,
    /// Ordered list of section IDs parsed from the module.
    pub section_ids: Vec<u8>,
    /// Number of function types declared in Section 1 (Type).
    pub type_count: u32,
    /// Number of functions declared in Section 3 (Function).
    pub function_count: u32,
    /// Exported symbol names declared in Section 7 (Export).
    pub exports: Vec<String>,
    /// Number of function bodies declared in Section 10 (Code).
    pub code_body_count: u32,
}

/// Encodes an unsigned 32-bit integer as canonical ULEB128 into `out`.
pub fn encode_uleb128(mut val: u32, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

/// Encodes a signed 32-bit integer as canonical SLEB128 into `out`.
pub fn encode_sleb128_i32(val: i32, out: &mut Vec<u8>) {
    encode_sleb128_i64(i64::from(val), out);
}

/// Encodes a signed 64-bit integer as canonical SLEB128 into `out`.
pub fn encode_sleb128_i64(mut val: i64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let sign = (byte & 0x40) != 0;
        let done = (val == 0 && !sign) || (val == -1 && sign);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

#[cfg(any(test, not(feature = "wasm-wheels")))]
fn encode_len_prefixed(payload: &[u8], out: &mut Vec<u8>) {
    encode_uleb128(u32::try_from(payload.len()).expect("Wasm payload exceeds u32"), out);
    out.extend_from_slice(payload);
}

#[cfg(any(test, not(feature = "wasm-wheels")))]
fn push_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_len_prefixed(payload, out);
}

#[cfg(not(feature = "wasm-wheels"))]
fn emit_vec_section<E>(
    id: u8,
    count: usize,
    out: &mut Vec<u8>,
    build: impl FnOnce(&mut Vec<u8>) -> Result<(), E>,
) -> Result<(), E> {
    let mut sec = Vec::new();
    encode_uleb128(u32::try_from(count).expect("Wasm vector length exceeds u32"), &mut sec);
    build(&mut sec)?;
    push_section(id, &sec, out);
    Ok(())
}

/// Backend-independent lowered Wasm 1.0 instruction stream, peephole-optimized
/// and emitted via Bytecode Alliance `wasm-encoder` (production) or the
/// zero-dependency fallback encoder.
#[derive(Debug, Clone, PartialEq, Eq)]
enum WasmOp {
    Unreachable,
    BlockVoid,
    LoopVoid,
    IfVoid,
    Else,
    End,
    Br(u32),
    BrIf(u32),
    BrTable(Vec<u32>, u32),
    Return,
    Call(u32),
    Drop,
    Select,
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    GlobalGet(u32),
    GlobalSet(u32),
    I64Load { offset: u64, align: u32 },
    I64Store { offset: u64, align: u32 },
    I32Const(i32),
    I64Const(i64),
    I32Eqz,
    I32Add,
    I32WrapI64,
    I64ExtendI32U,
    I64Cmp(CmpPred),
    I64Binop(OpCode),
}

#[derive(Debug, Clone)]
struct LoweredBody {
    i64_locals: u32,
    i32_locals: u32,
    ops: Vec<WasmOp>,
}

#[derive(Debug, Clone)]
struct CompiledFnMeta {
    func_idx: u32,
    param_count: u32,
    type_idx: u32,
    export_name: Option<String>,
}

fn module_uses_linear_memory(module: &UpqModule) -> bool {
    module.functions.iter().any(|arena| {
        arena.nodes.iter().any(|n| {
            matches!(
                n.opcode(),
                Some(OpCode::StructNew | OpCode::StructProj | OpCode::TupleNew | OpCode::TupleProj)
            )
        })
    })
}

/// Compiles an [`UpqModule`] into a deterministic, self-validated WebAssembly 1.0
/// (`.wasm`) binary enforcing the `< 16 KiB` client budget ([`WASM_CLIENT_BUDGET_BYTES`]).
///
/// Under the default `wasm-wheels` feature, binary encoding is performed directly
/// by Bytecode Alliance `wasm-encoder` and validated by `wasmparser::validate`.
pub fn compile_module_wasm32(module: &UpqModule) -> Result<Vec<u8>, WasmEmitError> {
    if module.functions.is_empty() {
        return Err(WasmEmitError::EmptyModule);
    }

    let mut type_by_arity: BTreeMap<u32, u32> = BTreeMap::new();
    let mut type_arities: Vec<u32> = Vec::new();
    let mut fn_meta_by_id: BTreeMap<u64, CompiledFnMeta> = BTreeMap::new();
    let mut fn_metas: Vec<CompiledFnMeta> = Vec::with_capacity(module.functions.len());
    let mut seen_exports: BTreeSet<String> = BTreeSet::new();

    for (idx, arena) in module.functions.iter().enumerate() {
        if !arena.validate() {
            return Err(WasmEmitError::InvalidArena { fn_def_id: arena.fn_def_id });
        }
        let func_idx = u32::try_from(idx).map_err(|_| val_err("function count exceeds u32"))?;
        let param_count = resolve_param_count(module, arena);
        let type_idx = if let Some(&existing) = type_by_arity.get(&param_count) {
            existing
        } else {
            let new_idx = u32::try_from(type_arities.len())
                .map_err(|_| val_err("type count exceeds u32"))?;
            type_by_arity.insert(param_count, new_idx);
            type_arities.push(param_count);
            new_idx
        };

        let is_entry = module.entry_fn_id == Some(arena.fn_def_id);
        let raw_name = module
            .find_sig_by_id(arena.fn_def_id)
            .map(|sig| sig.name.clone())
            .or_else(|| is_entry.then(|| String::from("main")));
        let export_name = raw_name.filter(|name| {
            !name.is_empty() && (!name.starts_with("__") || is_entry) && seen_exports.insert(name.clone())
        });

        let meta = CompiledFnMeta { func_idx, param_count, type_idx, export_name };
        fn_meta_by_id.insert(arena.fn_def_id, meta.clone());
        fn_metas.push(meta);
    }

    let needs_memory = module_uses_linear_memory(module);
    let mut bodies = Vec::with_capacity(module.functions.len());
    for (arena, meta) in module.functions.iter().zip(&fn_metas) {
        bodies.push(lower_function_body(module, arena, meta.param_count, &fn_meta_by_id)?);
    }

    #[cfg(feature = "wasm-wheels")]
    let out = encode_module_with_wasm_encoder(&type_arities, &fn_metas, needs_memory, &bodies);
    #[cfg(not(feature = "wasm-wheels"))]
    let out = encode_module_fallback(&type_arities, &fn_metas, needs_memory, &bodies)?;

    if out.len() >= WASM_CLIENT_BUDGET_BYTES {
        return Err(WasmEmitError::ClientBudgetExceeded {
            actual_bytes: out.len(),
            budget_bytes: WASM_CLIENT_BUDGET_BYTES,
        });
    }
    validate_wasm_binary(&out)?;
    Ok(out)
}

#[cfg(feature = "wasm-wheels")]
fn encode_module_with_wasm_encoder(
    type_arities: &[u32],
    fn_metas: &[CompiledFnMeta],
    needs_memory: bool,
    bodies: &[LoweredBody],
) -> Vec<u8> {
    use std::borrow::Cow;
    use wasm_encoder::{
        BlockType, CodeSection, ConstExpr, ExportKind, ExportSection, Function, FunctionSection,
        GlobalSection, GlobalType, Instruction, MemArg, MemorySection, MemoryType, Module,
        TypeSection, ValType,
    };

    let mut types = TypeSection::new();
    for &arity in type_arities {
        types.ty().function(std::iter::repeat_n(ValType::I64, arity as usize), [ValType::I64]);
    }

    let mut functions = FunctionSection::new();
    for meta in fn_metas {
        functions.function(meta.type_idx);
    }

    let mut exports = ExportSection::new();
    let mut has_exports = false;
    for meta in fn_metas {
        if let Some(name) = meta.export_name.as_deref() {
            exports.export(name, ExportKind::Func, meta.func_idx);
            has_exports = true;
        }
    }

    let mut codes = CodeSection::new();
    for body in bodies {
        let mut local_groups: Vec<(u32, ValType)> = Vec::new();
        if body.i64_locals > 0 {
            local_groups.push((body.i64_locals, ValType::I64));
        }
        if body.i32_locals > 0 {
            local_groups.push((body.i32_locals, ValType::I32));
        }
        let mut func = Function::new(local_groups);
        for op in &body.ops {
            let instr = match op {
                WasmOp::Unreachable => Instruction::Unreachable,
                WasmOp::BlockVoid => Instruction::Block(BlockType::Empty),
                WasmOp::LoopVoid => Instruction::Loop(BlockType::Empty),
                WasmOp::IfVoid => Instruction::If(BlockType::Empty),
                WasmOp::Else => Instruction::Else,
                WasmOp::End => Instruction::End,
                WasmOp::Br(depth) => Instruction::Br(*depth),
                WasmOp::BrIf(depth) => Instruction::BrIf(*depth),
                WasmOp::BrTable(targets, default) => {
                    Instruction::BrTable(Cow::Borrowed(targets.as_slice()), *default)
                }
                WasmOp::Return => Instruction::Return,
                WasmOp::Call(idx) => Instruction::Call(*idx),
                WasmOp::Drop => Instruction::Drop,
                WasmOp::Select => Instruction::Select,
                WasmOp::LocalGet(idx) => Instruction::LocalGet(*idx),
                WasmOp::LocalSet(idx) => Instruction::LocalSet(*idx),
                WasmOp::LocalTee(idx) => Instruction::LocalTee(*idx),
                WasmOp::GlobalGet(idx) => Instruction::GlobalGet(*idx),
                WasmOp::GlobalSet(idx) => Instruction::GlobalSet(*idx),
                WasmOp::I64Load { offset, align } => {
                    Instruction::I64Load(MemArg { offset: *offset, align: *align, memory_index: 0 })
                }
                WasmOp::I64Store { offset, align } => {
                    Instruction::I64Store(MemArg { offset: *offset, align: *align, memory_index: 0 })
                }
                WasmOp::I32Const(val) => Instruction::I32Const(*val),
                WasmOp::I64Const(val) => Instruction::I64Const(*val),
                WasmOp::I32Eqz => Instruction::I32Eqz,
                WasmOp::I32Add => Instruction::I32Add,
                WasmOp::I32WrapI64 => Instruction::I32WrapI64,
                WasmOp::I64ExtendI32U => Instruction::I64ExtendI32U,
                WasmOp::I64Cmp(pred) => match pred {
                    CmpPred::Eq => Instruction::I64Eq,
                    CmpPred::Ne => Instruction::I64Ne,
                    CmpPred::LtS => Instruction::I64LtS,
                    CmpPred::LtU => Instruction::I64LtU,
                    CmpPred::GtS => Instruction::I64GtS,
                    CmpPred::GtU => Instruction::I64GtU,
                    CmpPred::LeS => Instruction::I64LeS,
                    CmpPred::LeU => Instruction::I64LeU,
                    CmpPred::GeS => Instruction::I64GeS,
                    CmpPred::GeU => Instruction::I64GeU,
                },
                WasmOp::I64Binop(binop) => match binop {
                    OpCode::IAdd => Instruction::I64Add,
                    OpCode::ISub => Instruction::I64Sub,
                    OpCode::IMul => Instruction::I64Mul,
                    OpCode::IDivS => Instruction::I64DivS,
                    OpCode::IDivU => Instruction::I64DivU,
                    OpCode::IRemS => Instruction::I64RemS,
                    OpCode::IRemU => Instruction::I64RemU,
                    OpCode::BitAnd => Instruction::I64And,
                    OpCode::BitOr => Instruction::I64Or,
                    OpCode::BitXor => Instruction::I64Xor,
                    OpCode::Shl => Instruction::I64Shl,
                    OpCode::ShrS => Instruction::I64ShrS,
                    OpCode::ShrU => Instruction::I64ShrU,
                    _ => Instruction::Unreachable,
                },
            };
            func.instruction(&instr);
        }
        codes.function(&func);
    }

    let mut wasm_mod = Module::new();
    wasm_mod.section(&types);
    wasm_mod.section(&functions);
    if needs_memory {
        let mut memories = MemorySection::new();
        memories.memory(MemoryType {
            minimum: 1,
            maximum: None,
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        wasm_mod.section(&memories);

        let mut globals = GlobalSection::new();
        globals.global(
            GlobalType { val_type: ValType::I32, mutable: true, shared: false },
            &ConstExpr::i32_const(HEAP_PTR_INIT),
        );
        wasm_mod.section(&globals);
    }
    if has_exports {
        wasm_mod.section(&exports);
    }
    wasm_mod.section(&codes);
    wasm_mod.finish()
}

#[cfg(not(feature = "wasm-wheels"))]
fn encode_module_fallback(
    type_arities: &[u32],
    fn_metas: &[CompiledFnMeta],
    needs_memory: bool,
    bodies: &[LoweredBody],
) -> Result<Vec<u8>, WasmEmitError> {
    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION.to_le_bytes());

    emit_vec_section::<WasmEmitError>(SEC_TYPE, type_arities.len(), &mut out, |s| {
        for &arity in type_arities {
            s.push(FUNC_TYPE_TAG);
            encode_uleb128(arity, s);
            s.extend(std::iter::repeat_n(VALTYPE_I64, arity as usize));
            s.extend_from_slice(&[0x01, VALTYPE_I64]);
        }
        Ok(())
    })?;
    emit_vec_section::<WasmEmitError>(SEC_FUNCTION, fn_metas.len(), &mut out, |s| {
        for meta in fn_metas {
            encode_uleb128(meta.type_idx, s);
        }
        Ok(())
    })?;
    if needs_memory {
        emit_vec_section::<WasmEmitError>(SEC_MEMORY, 1, &mut out, |s| {
            s.push(0x00);
            encode_uleb128(1, s);
            Ok(())
        })?;
        emit_vec_section::<WasmEmitError>(SEC_GLOBAL, 1, &mut out, |s| {
            s.push(VALTYPE_I32);
            s.push(0x01);
            s.push(OP_I32_CONST);
            encode_sleb128_i32(HEAP_PTR_INIT, s);
            s.push(OP_END);
            Ok(())
        })?;
    }

    let exports: Vec<(&str, u32)> = fn_metas
        .iter()
        .filter_map(|m| m.export_name.as_deref().map(|n| (n, m.func_idx)))
        .collect();
    if !exports.is_empty() {
        emit_vec_section::<WasmEmitError>(SEC_EXPORT, exports.len(), &mut out, |s| {
            for (name, func_idx) in exports {
                encode_len_prefixed(name.as_bytes(), s);
                s.push(EXPORT_KIND_FUNC);
                encode_uleb128(func_idx, s);
            }
            Ok(())
        })?;
    }

    emit_vec_section::<WasmEmitError>(SEC_CODE, bodies.len(), &mut out, |s| {
        for body in bodies {
            let encoded = encode_body_fallback(body);
            encode_len_prefixed(&encoded, s);
        }
        Ok(())
    })?;
    Ok(out)
}

#[cfg(not(feature = "wasm-wheels"))]
fn encode_body_fallback(body: &LoweredBody) -> Vec<u8> {
    let mut local_groups: Vec<(u32, u8)> = Vec::new();
    if body.i64_locals > 0 {
        local_groups.push((body.i64_locals, VALTYPE_I64));
    }
    if body.i32_locals > 0 {
        local_groups.push((body.i32_locals, VALTYPE_I32));
    }
    let mut out = Vec::new();
    encode_uleb128(local_groups.len() as u32, &mut out);
    for (count, vt) in local_groups {
        encode_uleb128(count, &mut out);
        out.push(vt);
    }
    for op in &body.ops {
        match op {
            WasmOp::Unreachable => out.push(OP_UNREACHABLE),
            WasmOp::BlockVoid => out.extend_from_slice(&[OP_BLOCK, BLOCKTYPE_VOID]),
            WasmOp::LoopVoid => out.extend_from_slice(&[OP_LOOP, BLOCKTYPE_VOID]),
            WasmOp::IfVoid => out.extend_from_slice(&[OP_IF, BLOCKTYPE_VOID]),
            WasmOp::Else => out.push(OP_ELSE),
            WasmOp::End => out.push(OP_END),
            WasmOp::Br(d) => { out.push(OP_BR); encode_uleb128(*d, &mut out); }
            WasmOp::BrIf(d) => { out.push(OP_BR_IF); encode_uleb128(*d, &mut out); }
            WasmOp::BrTable(targets, default) => {
                out.push(OP_BR_TABLE);
                encode_uleb128(targets.len() as u32, &mut out);
                for &t in targets { encode_uleb128(t, &mut out); }
                encode_uleb128(*default, &mut out);
            }
            WasmOp::Return => out.push(OP_RETURN),
            WasmOp::Call(idx) => { out.push(OP_CALL); encode_uleb128(*idx, &mut out); }
            WasmOp::Drop => out.push(OP_DROP),
            WasmOp::Select => out.push(OP_SELECT),
            WasmOp::LocalGet(idx) => { out.push(OP_LOCAL_GET); encode_uleb128(*idx, &mut out); }
            WasmOp::LocalSet(idx) => { out.push(OP_LOCAL_SET); encode_uleb128(*idx, &mut out); }
            WasmOp::LocalTee(idx) => { out.push(OP_LOCAL_TEE); encode_uleb128(*idx, &mut out); }
            WasmOp::GlobalGet(idx) => { out.push(OP_GLOBAL_GET); encode_uleb128(*idx, &mut out); }
            WasmOp::GlobalSet(idx) => { out.push(OP_GLOBAL_SET); encode_uleb128(*idx, &mut out); }
            WasmOp::I64Load { offset, align } => {
                out.push(OP_I64_LOAD);
                encode_uleb128(*align, &mut out);
                encode_uleb128(*offset as u32, &mut out);
            }
            WasmOp::I64Store { offset, align } => {
                out.push(OP_I64_STORE);
                encode_uleb128(*align, &mut out);
                encode_uleb128(*offset as u32, &mut out);
            }
            WasmOp::I32Const(val) => { out.push(OP_I32_CONST); encode_sleb128_i32(*val, &mut out); }
            WasmOp::I64Const(val) => { out.push(OP_I64_CONST); encode_sleb128_i64(*val, &mut out); }
            WasmOp::I32Eqz => out.push(OP_I32_EQZ),
            WasmOp::I32Add => out.push(OP_I32_ADD),
            WasmOp::I32WrapI64 => out.push(OP_I32_WRAP_I64),
            WasmOp::I64ExtendI32U => out.push(OP_I64_EXTEND_I32_U),
            WasmOp::I64Cmp(pred) => out.push(cmp_wasm_byte(*pred)),
            WasmOp::I64Binop(binop) => out.push(binop_wasm_byte(*binop)),
        }
    }
    out
}

fn resolve_param_count(module: &UpqModule, arena: &UpqFunctionArena) -> u32 {
    let sig_params = module.find_sig_by_id(arena.fn_def_id).map_or(0, |s| s.param_count);
    arena
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Param))
        .fold(sig_params, |acc, n| acc.max(n.a.saturating_add(1)))
}

fn needs_cfg_dispatch(arena: &UpqFunctionArena) -> bool {
    !arena.block_spans.is_empty()
        && (arena.block_spans.len() > 1
            || arena
                .nodes
                .iter()
                .any(|n| matches!(n.opcode(), Some(OpCode::Jump | OpCode::Branch | OpCode::Switch))))
}

struct FuncLoweringCtx<'a> {
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    param_count: u32,
    pc_local: Option<u32>,
    alloc_local: Option<u32>,
    fn_meta_by_id: &'a BTreeMap<u64, CompiledFnMeta>,
    store_targets: Vec<bool>,
    ops: Vec<WasmOp>,
}

impl<'a> FuncLoweringCtx<'a> {
    fn node_local(&self, node_idx: usize) -> u32 {
        self.param_count + (node_idx as u32)
    }

    fn check_node(&self, node_idx: usize, operand: u32) -> Result<usize, WasmEmitError> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(WasmEmitError::OperandOutOfBounds {
                fn_def_id: self.arena.fn_def_id, node_idx, operand, node_count: self.arena.nodes.len(),
            });
        }
        Ok(idx)
    }

    fn check_block(&self, block_idx: usize) -> Result<(), WasmEmitError> {
        let block_count = self.arena.block_spans.len();
        if block_idx >= block_count {
            return Err(WasmEmitError::BlockOutOfBounds {
                fn_def_id: self.arena.fn_def_id, block_idx, block_count,
            });
        }
        Ok(())
    }

    fn inline_const_i64(&self, idx: usize) -> Option<i64> {
        if *self.store_targets.get(idx)? {
            return None;
        }
        let node = self.arena.nodes.get(idx)?;
        match node.opcode()? {
            OpCode::ConstInt => Some(node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64),
            OpCode::ConstBool => Some(i64::from(node.a != 0)),
            _ => None,
        }
    }

    fn inline_param_local(&self, idx: usize) -> Option<u32> {
        if *self.store_targets.get(idx)? {
            return None;
        }
        let node = self.arena.nodes.get(idx)?;
        (node.opcode() == Some(OpCode::Param)).then_some(node.a)
    }

    fn emit_value(&mut self, idx: usize) {
        if let Some(val) = self.inline_const_i64(idx) {
            self.ops.push(WasmOp::I64Const(val));
        } else if let Some(param_idx) = self.inline_param_local(idx) {
            self.ops.push(WasmOp::LocalGet(param_idx));
        } else {
            self.ops.push(WasmOp::LocalGet(self.node_local(idx)));
        }
    }

    fn load_op(&mut self, node_idx: usize, operand: u32) -> Result<(), WasmEmitError> {
        let idx = self.check_node(node_idx, operand)?;
        self.emit_value(idx);
        Ok(())
    }

    fn emit_nz_i64(&mut self, node_idx: usize, operand: u32) -> Result<(), WasmEmitError> {
        let idx = self.check_node(node_idx, operand)?;
        if let Some(val) = self.inline_const_i64(idx) {
            self.ops.push(WasmOp::I32Const(i32::from(val != 0)));
            return Ok(());
        }
        self.emit_value(idx);
        self.ops.push(WasmOp::I64Const(0));
        self.ops.push(WasmOp::I64Cmp(CmpPred::Ne));
        Ok(())
    }

    fn set_pc(&mut self, pc_local: u32, block_idx: usize) {
        self.ops.push(WasmOp::I32Const(block_idx as i32));
        self.ops.push(WasmOp::LocalSet(pc_local));
    }

    /// Simultaneous parallel-copy phi assignments along `from_block -> target_block`.
    fn emit_phi_copies(&mut self, from_block: u32, target_block: usize) -> Result<(), WasmEmitError> {
        let Some(span) = self.arena.block_spans.get(target_block) else {
            return Ok(());
        };
        let start = span.node_start as usize;
        let mut copies: Vec<(usize, u32)> = Vec::new();
        for node_idx in start..start + (span.node_len as usize) {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = self.arena.ext_slice(node.a, node.b)
            {
                for chunk in pairs.as_chunks::<2>().0 {
                    if chunk[0] == from_block {
                        let src_idx = self.check_node(node_idx, chunk[1])?;
                        copies.push((src_idx, self.node_local(node_idx)));
                    }
                }
            }
        }
        for &(src_idx, _) in &copies {
            self.emit_value(src_idx);
        }
        for &(_, dst) in copies.iter().rev() {
            self.ops.push(WasmOp::LocalSet(dst));
        }
        Ok(())
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        self.arena
            .block_spans
            .get(block_idx)
            .filter(|s| s.node_len > 0)
            .and_then(|s| self.arena.nodes.get(s.node_start as usize))
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
    }

    fn emit_transition(&mut self, from: u32, target: usize, depth: u32) -> Result<(), WasmEmitError> {
        self.check_block(target)?;
        self.emit_phi_copies(from, target)?;
        let pc_local = self.pc_local.expect("dispatch loop requires $pc local");
        self.set_pc(pc_local, target);
        self.ops.push(WasmOp::Br(depth));
        Ok(())
    }

    fn lower_node(&mut self, node_idx: usize, cur_block: Option<u32>, depth: u32) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let fn_def_id = self.arena.fn_def_id;
        let op = node
            .opcode()
            .ok_or(WasmEmitError::InvalidOpCode { fn_def_id, node_idx, raw_op: node.op })?;
        let dst = self.node_local(node_idx);

        let store_dst = if is_i64_binop(op) {
            self.load_op(node_idx, node.a)?;
            self.load_op(node_idx, node.b)?;
            self.ops.push(WasmOp::I64Binop(op));
            true
        } else {
            match op {
                OpCode::Nop | OpCode::Phi | OpCode::Assume | OpCode::ProofWitness
                | OpCode::GhostEval | OpCode::CostTick | OpCode::PotentialShift
                | OpCode::EndLoan | OpCode::Drop | OpCode::Fence => false,

                OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                    self.ops.push(WasmOp::I64Const(0));
                    true
                }
                OpCode::Param => {
                    if self.inline_param_local(node_idx).is_some() {
                        false
                    } else {
                        self.ops.push(WasmOp::LocalGet(node.a));
                        true
                    }
                }
                OpCode::ConstInt => {
                    if self.inline_const_i64(node_idx).is_some() {
                        false
                    } else {
                        self.ops.push(WasmOp::I64Const(node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64));
                        true
                    }
                }
                OpCode::ConstBool => {
                    if self.inline_const_i64(node_idx).is_some() {
                        false
                    } else {
                        self.ops.push(WasmOp::I64Const(i64::from(node.a != 0)));
                        true
                    }
                }
                OpCode::INeg => {
                    self.ops.push(WasmOp::I64Const(0));
                    self.load_op(node_idx, node.a)?;
                    self.ops.push(WasmOp::I64Binop(OpCode::ISub));
                    true
                }
                OpCode::BitNot => {
                    self.load_op(node_idx, node.a)?;
                    self.ops.push(WasmOp::I64Const(-1));
                    self.ops.push(WasmOp::I64Binop(OpCode::BitXor));
                    true
                }
                OpCode::ICmp => {
                    let pred = CmpPred::from_u32(node.c)
                        .ok_or(WasmEmitError::InvalidCmpPred { fn_def_id, node_idx, raw_pred: node.c })?;
                    self.load_op(node_idx, node.a)?;
                    self.load_op(node_idx, node.b)?;
                    self.ops.push(WasmOp::I64Cmp(pred));
                    self.ops.push(WasmOp::I64ExtendI32U);
                    true
                }
                OpCode::Select | OpCode::CtSelect => {
                    self.load_op(node_idx, node.b)?;
                    self.load_op(node_idx, node.c)?;
                    self.emit_nz_i64(node_idx, node.a)?;
                    self.ops.push(WasmOp::Select);
                    true
                }
                OpCode::StructNew | OpCode::TupleNew => {
                    let fields: Vec<u32> = match node.meta_decoded().operand_enc() {
                        OperandEnc::ExtSlice => self
                            .arena
                            .ext_slice(node.a, node.b)
                            .ok_or(WasmEmitError::InvalidExtSlice { fn_def_id, offset: node.a, len: node.b })?
                            .to_vec(),
                        _ => [node.a, node.b, node.c]
                            .into_iter()
                            .filter(|&id| id != NodeId::NONE.raw())
                            .collect(),
                    };
                    let alloc_local = self.alloc_local.expect("StructNew/TupleNew requires $alloc_ptr local");
                    let alloc_bytes = i32::try_from(fields.len().max(1).saturating_mul(8))
                        .map_err(|_| val_err("aggregate allocation size exceeds i32"))?;
                    self.ops.push(WasmOp::GlobalGet(0));
                    self.ops.push(WasmOp::LocalTee(alloc_local));
                    self.ops.push(WasmOp::I32Const(alloc_bytes));
                    self.ops.push(WasmOp::I32Add);
                    self.ops.push(WasmOp::GlobalSet(0));
                    for (field_idx, field_node) in fields.into_iter().enumerate() {
                        self.ops.push(WasmOp::LocalGet(alloc_local));
                        self.load_op(node_idx, field_node)?;
                        self.ops.push(WasmOp::I64Store { offset: (field_idx as u64) * 8, align: 3 });
                    }
                    self.ops.push(WasmOp::LocalGet(alloc_local));
                    self.ops.push(WasmOp::I64ExtendI32U);
                    true
                }
                OpCode::StructProj | OpCode::TupleProj => {
                    self.load_op(node_idx, node.a)?;
                    self.ops.push(WasmOp::I32WrapI64);
                    self.ops.push(WasmOp::I64Load { offset: u64::from(node.b) * 8, align: 3 });
                    true
                }
                OpCode::Load | OpCode::SExt | OpCode::ZExt | OpCode::Trunc | OpCode::BitCast | OpCode::Dup => {
                    self.load_op(node_idx, node.a)?;
                    true
                }
                OpCode::Store => {
                    let target_idx = self.check_node(node_idx, node.a)?;
                    self.load_op(node_idx, node.b)?;
                    self.ops.push(WasmOp::LocalSet(self.node_local(target_idx)));
                    false
                }
                OpCode::Jump => {
                    self.emit_transition(cur_block.unwrap_or(0), node.a as usize, depth)?;
                    false
                }
                OpCode::Branch => {
                    let from = cur_block.unwrap_or(0);
                    let (then_idx, else_idx) = (node.b as usize, node.c as usize);
                    self.check_block(then_idx)?;
                    self.check_block(else_idx)?;
                    let pc_local = self.pc_local.expect("Branch requires dispatch loop");
                    if !self.block_has_phi(then_idx) && !self.block_has_phi(else_idx) {
                        self.set_pc(pc_local, then_idx);
                        self.emit_nz_i64(node_idx, node.a)?;
                        self.ops.push(WasmOp::BrIf(depth));
                        self.set_pc(pc_local, else_idx);
                        self.ops.push(WasmOp::Br(depth));
                    } else {
                        self.emit_nz_i64(node_idx, node.a)?;
                        self.ops.push(WasmOp::IfVoid);
                        self.emit_transition(from, then_idx, depth + 1)?;
                        self.ops.push(WasmOp::Else);
                        self.emit_transition(from, else_idx, depth + 1)?;
                        self.ops.push(WasmOp::End);
                    }
                    false
                }
                OpCode::Switch => {
                    let from = cur_block.unwrap_or(0);
                    let slice = self
                        .arena
                        .ext_slice(node.b, node.c)
                        .filter(|s| !s.is_empty())
                        .ok_or(WasmEmitError::InvalidExtSlice { fn_def_id, offset: node.b, len: node.c })?;
                    for pair in slice[1..].as_chunks::<2>().0 {
                        self.load_op(node_idx, node.a)?;
                        self.ops.push(WasmOp::I64Const(i64::from(pair[0])));
                        self.ops.push(WasmOp::I64Cmp(CmpPred::Eq));
                        self.ops.push(WasmOp::IfVoid);
                        self.emit_transition(from, pair[1] as usize, depth + 1)?;
                        self.ops.push(WasmOp::End);
                    }
                    self.emit_transition(from, slice[0] as usize, depth)?;
                    false
                }
                OpCode::Call | OpCode::TailCall => {
                    self.lower_call(node_idx, dst, op == OpCode::TailCall)?;
                    false
                }
                OpCode::Return => {
                    if node.a == NodeId::NONE.raw() {
                        self.ops.push(WasmOp::I64Const(0));
                    } else {
                        self.load_op(node_idx, node.a)?;
                    }
                    self.ops.push(WasmOp::Return);
                    false
                }
                OpCode::Assert => {
                    self.emit_nz_i64(node_idx, node.a)?;
                    self.ops.push(WasmOp::I32Eqz);
                    self.ops.push(WasmOp::IfVoid);
                    self.ops.push(WasmOp::Unreachable);
                    self.ops.push(WasmOp::End);
                    false
                }
                OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                    self.ops.push(WasmOp::Unreachable);
                    false
                }
                other => {
                    return Err(WasmEmitError::UnsupportedOpCode { fn_def_id, node_idx, opcode: other.name() });
                }
            }
        };
        if store_dst {
            self.ops.push(WasmOp::LocalSet(dst));
        }
        Ok(())
    }

    fn lower_call(&mut self, node_idx: usize, dst: u32, is_tail: bool) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let fn_def_id = self.arena.fn_def_id;
        let callee_id = u64::from(node.a);

        let Some(callee_meta) = self.fn_meta_by_id.get(&callee_id) else {
            if let Some(sig) = self.module.find_sig_by_id(callee_id) {
                if BuiltinIntrinsic::from_name(&sig.name) == Some(BuiltinIntrinsic::Trap) {
                    self.ops.push(WasmOp::Unreachable);
                } else {
                    self.ops.push(WasmOp::I64Const(0));
                    self.ops.push(WasmOp::LocalSet(dst));
                }
                return Ok(());
            }
            return Err(WasmEmitError::UnresolvedCallee { fn_def_id, callee_id });
        };

        let expected = callee_meta.param_count as usize;
        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self
                .arena
                .ext_slice(node.b, node.c)
                .ok_or(WasmEmitError::InvalidExtSlice { fn_def_id, offset: node.b, len: node.c })?
                .to_vec(),
            _ => [node.b, node.c]
                .into_iter()
                .take(expected)
                .filter(|&id| id != NodeId::NONE.raw())
                .collect(),
        };
        if args.len() != expected {
            return Err(WasmEmitError::CallArityMismatch { fn_def_id, callee_id, expected, got: args.len() });
        }

        for arg_id in args {
            self.load_op(node_idx, arg_id)?;
        }
        self.ops.push(WasmOp::Call(callee_meta.func_idx));
        self.ops.push(WasmOp::LocalSet(dst));
        if is_tail {
            self.ops.push(WasmOp::LocalGet(dst));
            self.ops.push(WasmOp::Return);
        }
        Ok(())
    }
}

fn lower_function_body(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    param_count: u32,
    fn_meta_by_id: &BTreeMap<u64, CompiledFnMeta>,
) -> Result<LoweredBody, WasmEmitError> {
    let node_count = u32::try_from(arena.nodes.len()).map_err(|_| val_err("node count exceeds u32"))?;
    let use_dispatch = needs_cfg_dispatch(arena);
    let uses_alloc = arena
        .nodes
        .iter()
        .any(|n| matches!(n.opcode(), Some(OpCode::StructNew | OpCode::TupleNew)));
    let pc_local = use_dispatch.then_some(param_count + node_count);
    let alloc_local = uses_alloc.then_some(param_count + node_count + u32::from(use_dispatch));

    let mut store_targets = vec![false; arena.nodes.len()];
    for node in &arena.nodes {
        if node.opcode() == Some(OpCode::Store) {
            let target = node.a as usize;
            if target < store_targets.len() {
                store_targets[target] = true;
            }
        }
    }
    let mut ctx = FuncLoweringCtx {
        module,
        arena,
        param_count,
        pc_local,
        alloc_local,
        fn_meta_by_id,
        store_targets,
        ops: Vec::new(),
    };

    if !use_dispatch {
        let (range, cur_blk) = match arena.block_spans.first() {
            None => (0..arena.nodes.len(), None),
            Some(span) => (span.node_start as usize..(span.node_start + span.node_len) as usize, Some(0)),
        };
        for node_idx in range {
            ctx.lower_node(node_idx, cur_blk, 0)?;
        }
    } else {
        let block_count = arena.block_spans.len();
        ctx.ops.push(WasmOp::LoopVoid);
        for _ in 0..block_count {
            ctx.ops.push(WasmOp::BlockVoid);
        }
        ctx.ops.push(WasmOp::LocalGet(pc_local.expect("dispatch loop requires $pc local")));
        let targets: Vec<u32> = (0..block_count as u32).collect();
        ctx.ops.push(WasmOp::BrTable(targets, (block_count - 1) as u32));

        for (blk_idx, span) in arena.block_spans.iter().enumerate() {
            ctx.ops.push(WasmOp::End);
            let depth = (block_count - 1 - blk_idx) as u32;
            let (start, end) = (span.node_start as usize, (span.node_start + span.node_len) as usize);
            for node_idx in start..end {
                ctx.lower_node(node_idx, Some(blk_idx as u32), depth)?;
            }
            let terminated = arena
                .nodes
                .get(end.saturating_sub(1))
                .filter(|_| span.node_len > 0)
                .and_then(|n| n.opcode())
                .is_some_and(OpCode::is_terminator);
            if !terminated {
                if blk_idx + 1 < block_count {
                    ctx.emit_transition(blk_idx as u32, blk_idx + 1, depth)?;
                } else {
                    ctx.ops.push(WasmOp::I64Const(0));
                    ctx.ops.push(WasmOp::Return);
                }
            }
        }
        ctx.ops.push(WasmOp::End);
    }

    ctx.ops.push(WasmOp::I64Const(0));
    ctx.ops.push(WasmOp::End);

    peephole_optimize_wasm_ops(&mut ctx.ops);
    Ok(LoweredBody {
        i64_locals: node_count,
        i32_locals: u32::from(use_dispatch) + u32::from(uses_alloc),
        ops: ctx.ops,
    })
}

/// Compact Wasm 1.0 stack-machine peephole pass on structured [`WasmOp`] streams:
/// - Single-use `local.set $x; local.get $x` (no other reads of `$x`) -> elided (forwarded on stack).
/// - Multi-use `local.set $x; local.get $x` -> fused into `local.tee $x`.
/// - Dead `local.set $x` (0 reads of `$x`) -> `drop` (or elided together with a preceding pure push).
/// - Dead `local.tee $x` (0 reads of `$x`) -> elided.
fn peephole_optimize_wasm_ops(instrs: &mut Vec<WasmOp>) {
    loop {
        let mut get_counts: BTreeMap<u32, usize> = BTreeMap::new();
        for ins in instrs.iter() {
            if let WasmOp::LocalGet(idx) = *ins {
                *get_counts.entry(idx).or_insert(0) += 1;
            }
        }

        let mut next: Vec<WasmOp> = Vec::with_capacity(instrs.len());
        let mut changed = false;
        let mut i = 0;
        while i < instrs.len() {
            match instrs[i] {
                WasmOp::LocalSet(idx) => {
                    let reads = get_counts.get(&idx).copied().unwrap_or(0);
                    if let Some(&WasmOp::LocalGet(next_idx)) = instrs.get(i + 1)
                        && next_idx == idx
                    {
                        if reads <= 1 {
                            changed = true;
                            i += 2;
                            continue;
                        }
                        next.push(WasmOp::LocalTee(idx));
                        changed = true;
                        i += 2;
                        continue;
                    }
                    if reads == 0 {
                        if matches!(
                            next.last(),
                            Some(WasmOp::LocalGet(_) | WasmOp::I32Const(_) | WasmOp::I64Const(_))
                        ) {
                            next.pop();
                        } else {
                            next.push(WasmOp::Drop);
                        }
                        changed = true;
                        i += 1;
                        continue;
                    }
                    next.push(WasmOp::LocalSet(idx));
                    i += 1;
                }
                WasmOp::LocalTee(idx) => {
                    let reads = get_counts.get(&idx).copied().unwrap_or(0);
                    if reads == 0 {
                        changed = true;
                        i += 1;
                        continue;
                    }
                    next.push(WasmOp::LocalTee(idx));
                    i += 1;
                }
                _ => {
                    next.push(instrs[i].clone());
                    i += 1;
                }
            }
        }

        *instrs = next;
        if !changed {
            break;
        }
    }
}

#[cfg(test)]
#[derive(Debug, Clone, Copy)]
enum WasmInstr {
    LocalGet(u32),
    LocalSet(u32),
    LocalTee(u32),
    Drop,
    PurePush { start: usize, end: usize },
    Raw { start: usize, end: usize },
}

#[cfg(test)]
fn decode_wasm_instrs(ops: &[u8]) -> Option<Vec<WasmInstr>> {
    let mut c = WasmCursor::new(ops);
    let mut instrs = Vec::new();
    while c.remaining() > 0 {
        let start = c.pos;
        let op = c.byte("opcode").ok()?;
        match op {
            OP_LOCAL_GET => instrs.push(WasmInstr::LocalGet(c.uleb32().ok()?)),
            OP_LOCAL_SET => instrs.push(WasmInstr::LocalSet(c.uleb32().ok()?)),
            OP_LOCAL_TEE => instrs.push(WasmInstr::LocalTee(c.uleb32().ok()?)),
            OP_I32_CONST | OP_I64_CONST => {
                c.leb64().ok()?;
                instrs.push(WasmInstr::PurePush { start, end: c.pos });
            }
            0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 => {
                instrs.push(WasmInstr::Raw { start, end: c.pos });
            }
            0x02..=0x04 | 0x0C | 0x0D | 0x10 | 0x23..=0x24 | 0x3F..=0x40 => {
                c.leb64().ok()?;
                instrs.push(WasmInstr::Raw { start, end: c.pos });
            }
            0x0E => {
                let count = c.leb64().ok()?;
                for _ in 0..=count {
                    c.leb64().ok()?;
                }
                instrs.push(WasmInstr::Raw { start, end: c.pos });
            }
            0x11 | 0x28..=0x3E => {
                c.leb64().ok()?;
                c.leb64().ok()?;
                instrs.push(WasmInstr::Raw { start, end: c.pos });
            }
            0x43 => {
                c.take(4, "f32.const immediate").ok()?;
                instrs.push(WasmInstr::PurePush { start, end: c.pos });
            }
            0x44 => {
                c.take(8, "f64.const immediate").ok()?;
                instrs.push(WasmInstr::PurePush { start, end: c.pos });
            }
            _ => return None,
        }
    }
    Some(instrs)
}

#[cfg(test)]
fn peephole_optimize_ops(ops: &[u8]) -> Vec<u8> {
    let Some(mut instrs) = decode_wasm_instrs(ops) else {
        return ops.to_vec();
    };

    loop {
        let mut get_counts: BTreeMap<u32, usize> = BTreeMap::new();
        for &ins in &instrs {
            if let WasmInstr::LocalGet(idx) = ins {
                *get_counts.entry(idx).or_insert(0) += 1;
            }
        }

        let mut next: Vec<WasmInstr> = Vec::with_capacity(instrs.len());
        let mut changed = false;
        let mut i = 0;
        while i < instrs.len() {
            match instrs[i] {
                WasmInstr::LocalSet(idx) => {
                    let reads = get_counts.get(&idx).copied().unwrap_or(0);
                    if let Some(WasmInstr::LocalGet(next_idx)) = instrs.get(i + 1).copied()
                        && next_idx == idx
                    {
                        if reads <= 1 {
                            changed = true;
                            i += 2;
                            continue;
                        }
                        next.push(WasmInstr::LocalTee(idx));
                        changed = true;
                        i += 2;
                        continue;
                    }
                    if reads == 0 {
                        if matches!(next.last(), Some(WasmInstr::LocalGet(_) | WasmInstr::PurePush { .. })) {
                            next.pop();
                        } else {
                            next.push(WasmInstr::Drop);
                        }
                        changed = true;
                        i += 1;
                        continue;
                    }
                    next.push(WasmInstr::LocalSet(idx));
                    i += 1;
                }
                WasmInstr::LocalTee(idx) => {
                    let reads = get_counts.get(&idx).copied().unwrap_or(0);
                    if reads == 0 {
                        changed = true;
                        i += 1;
                        continue;
                    }
                    next.push(WasmInstr::LocalTee(idx));
                    i += 1;
                }
                other => {
                    next.push(other);
                    i += 1;
                }
            }
        }

        instrs = next;
        if !changed {
            break;
        }
    }

    let mut out = Vec::with_capacity(ops.len());
    for ins in instrs {
        match ins {
            WasmInstr::LocalGet(idx) => {
                out.push(OP_LOCAL_GET);
                encode_uleb128(idx, &mut out);
            }
            WasmInstr::LocalSet(idx) => {
                out.push(OP_LOCAL_SET);
                encode_uleb128(idx, &mut out);
            }
            WasmInstr::LocalTee(idx) => {
                out.push(OP_LOCAL_TEE);
                encode_uleb128(idx, &mut out);
            }
            WasmInstr::Drop => out.push(OP_DROP),
            WasmInstr::PurePush { start, end } | WasmInstr::Raw { start, end } => {
                out.extend_from_slice(&ops[start..end]);
            }
        }
    }
    out
}

const fn is_valid_valtype(b: u8) -> bool {
    matches!(b, VALTYPE_I32 | VALTYPE_I64 | VALTYPE_F32 | VALTYPE_F64)
}

struct WasmCursor<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> WasmCursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    const fn remaining(&self) -> usize {
        self.bytes.len() - self.pos
    }

    fn byte(&mut self, what: &str) -> Result<u8, WasmEmitError> {
        let &b = self.bytes.get(self.pos).ok_or_else(|| val_err(format!("truncated {what}")))?;
        self.pos += 1;
        Ok(b)
    }

    fn take(&mut self, len: usize, what: &str) -> Result<&'a [u8], WasmEmitError> {
        let end = self.pos.checked_add(len).ok_or_else(|| val_err(format!("{what} length overflow")))?;
        let slice = self.bytes.get(self.pos..end).ok_or_else(|| val_err(format!("truncated {what}")))?;
        self.pos = end;
        Ok(slice)
    }

    fn leb(&mut self, max_bytes: usize, check_u32: bool, what: &str) -> Result<u64, WasmEmitError> {
        let (mut res, mut shift) = (0u64, 0u32);
        for i in 0..max_bytes {
            let b = self.byte(what)?;
            if check_u32 && i == 4 && (b & 0xF0) != 0 {
                return Err(val_err("ULEB128 overflows u32"));
            }
            if shift < 64 {
                res |= u64::from(b & 0x7F) << shift;
            }
            if (b & 0x80) == 0 {
                return Ok(res);
            }
            shift += 7;
        }
        Err(val_err(format!("overlong {what}")))
    }

    fn uleb32(&mut self) -> Result<u32, WasmEmitError> {
        Ok(self.leb(5, true, "ULEB128 integer")? as u32)
    }

    fn leb64(&mut self) -> Result<u64, WasmEmitError> {
        self.leb(10, false, "LEB128 immediate")
    }

    fn valtype(&mut self, what: &str) -> Result<u8, WasmEmitError> {
        let vt = self.byte(what)?;
        if !is_valid_valtype(vt) {
            return Err(val_err(format!("invalid {what} {vt:#04x}")));
        }
        Ok(vt)
    }

    fn expect_eof(&self, sec: &str) -> Result<(), WasmEmitError> {
        if self.pos != self.bytes.len() {
            return Err(val_err(format!("trailing bytes in {sec} section")));
        }
        Ok(())
    }
}

fn validate_code_expr(ops: &[u8]) -> Result<(), WasmEmitError> {
    if ops.last() != Some(&OP_END) {
        return Err(val_err("function body does not terminate with 0x0B (end)"));
    }
    let mut c = WasmCursor::new(ops);
    let mut depth: i32 = 1;
    while c.remaining() > 0 {
        match c.byte("opcode")? {
            0xFE => return Err(val_err("forbidden non-deterministic atomic opcode prefix 0xFE")),
            0x00 | 0x01 | 0x05 | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 => {}
            0x0B => {
                depth -= 1;
                if depth < 0 {
                    return Err(val_err("unmatched 0x0B (end) in function body"));
                }
            }
            0x02..=0x04 => { c.leb64()?; depth += 1; }
            0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x3F..=0x42 => { c.leb64()?; }
            0x0E => {
                let count = c.leb64()?;
                for _ in 0..=count {
                    c.leb64()?;
                }
            }
            0x11 | 0x28..=0x3E => { c.leb64()?; c.leb64()?; }
            0x43 => { c.take(4, "f32.const immediate")?; }
            0x44 => { c.take(8, "f64.const immediate")?; }
            op => return Err(val_err(format!("unknown or unsupported Wasm opcode {op:#04x}"))),
        }
    }
    if depth != 0 {
        return Err(val_err(format!("unbalanced structured control flow (remaining depth={depth})")));
    }
    Ok(())
}

/// Structurally validates a WebAssembly 1.0 binary module, checking magic, version,
/// section ordering and boundaries, type/function/export/code payloads, control-flow
/// nesting balance, and absence of non-deterministic atomic opcodes.
pub fn validate_wasm_binary(bytes: &[u8]) -> Result<WasmModuleInfo, WasmEmitError> {
    if bytes.len() < 8 {
        return Err(val_err("binary shorter than 8-byte Wasm header"));
    }
    if bytes[0..4] != WASM_MAGIC {
        return Err(val_err("invalid Wasm magic header (expected \\0asm)"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != WASM_VERSION {
        return Err(val_err(format!("unsupported Wasm version {version} (expected {WASM_VERSION})")));
    }

    let mut c = WasmCursor { bytes, pos: 8 };
    let (mut last_sec, mut section_ids, mut exports) = (0u8, Vec::new(), Vec::new());
    let (mut type_count, mut function_count, mut code_body_count) = (0u32, 0u32, 0u32);

    while c.remaining() > 0 {
        let sec_id = c.byte("section id")?;
        if sec_id > 12 {
            return Err(val_err(format!("invalid Wasm section id {sec_id}")));
        }
        if sec_id != SEC_CUSTOM {
            if sec_id <= last_sec {
                return Err(val_err(format!("section id {sec_id} out of ascending order after {last_sec}")));
            }
            last_sec = sec_id;
        }
        section_ids.push(sec_id);

        let sec_len = c.uleb32()? as usize;
        let payload = c.take(sec_len, "section")?;
        match sec_id {
            SEC_TYPE => type_count = validate_type_section(payload)?,
            SEC_FUNCTION => function_count = validate_function_section(payload, type_count)?,
            SEC_EXPORT => exports = validate_export_section(payload)?,
            SEC_CODE => code_body_count = validate_code_section(payload)?,
            _ => {}
        }
    }

    if function_count != code_body_count {
        return Err(val_err(format!(
            "function section count ({function_count}) != code section count ({code_body_count})"
        )));
    }
    #[cfg(feature = "wasm-wheels")]
    validate_wasm_with_wasmparser(bytes).map_err(val_err)?;
    Ok(WasmModuleInfo {
        version,
        total_bytes: bytes.len(),
        within_client_budget: bytes.len() < WASM_CLIENT_BUDGET_BYTES,
        section_ids,
        type_count,
        function_count,
        exports,
        code_body_count,
    })
}

fn validate_type_section(payload: &[u8]) -> Result<u32, WasmEmitError> {
    let mut c = WasmCursor::new(payload);
    let count = c.uleb32()?;
    for _ in 0..count {
        let tag = c.byte("type entry")?;
        if tag != FUNC_TYPE_TAG {
            return Err(val_err(format!("expected functype tag 0x60, got {tag:#04x}")));
        }
        for what in ["param valtype", "result valtype"] {
            for _ in 0..c.uleb32()? {
                c.valtype(what)?;
            }
        }
    }
    c.expect_eof("type")?;
    Ok(count)
}

fn validate_function_section(payload: &[u8], type_count: u32) -> Result<u32, WasmEmitError> {
    let mut c = WasmCursor::new(payload);
    let count = c.uleb32()?;
    for _ in 0..count {
        let idx = c.uleb32()?;
        if idx >= type_count {
            return Err(val_err(format!("function type index {idx} out of bounds (type_count={type_count})")));
        }
    }
    c.expect_eof("function")?;
    Ok(count)
}

fn validate_export_section(payload: &[u8]) -> Result<Vec<String>, WasmEmitError> {
    let mut c = WasmCursor::new(payload);
    let count = c.uleb32()?;
    let mut names = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name_len = c.uleb32()? as usize;
        let name = std::str::from_utf8(c.take(name_len, "export name")?)
            .map_err(|_| val_err("non-UTF8 export name"))?
            .to_owned();
        let kind = c.byte("export kind")?;
        if kind > 3 {
            return Err(val_err(format!("invalid export kind {kind:#04x}")));
        }
        let _idx = c.uleb32()?;
        names.push(name);
    }
    c.expect_eof("export")?;
    Ok(names)
}

fn validate_code_section(payload: &[u8]) -> Result<u32, WasmEmitError> {
    let mut c = WasmCursor::new(payload);
    let count = c.uleb32()?;
    for _ in 0..count {
        let body_len = c.uleb32()? as usize;
        let mut bc = WasmCursor::new(c.take(body_len, "code body")?);
        for _ in 0..bc.uleb32()? {
            let _n = bc.uleb32()?;
            bc.valtype("local declaration valtype")?;
        }
        validate_code_expr(&bc.bytes[bc.pos..])?;
    }
    c.expect_eof("code")?;
    Ok(count)
}

/// Validates a WebAssembly binary using the Bytecode Alliance `wasmparser` crate.
#[cfg(feature = "wasm-wheels")]
pub fn validate_wasm_with_wasmparser(bytes: &[u8]) -> Result<(), String> {
    wasmparser::validate(bytes)
        .map(|_| ())
        .map_err(|err| format!("wasmparser validation failed: {err}"))
}

/// Emits a minimal WebAssembly 1.0 `i64 -> i64` identity module using the Bytecode Alliance
/// `wasm-encoder` crate and validates it with `wasmparser::validate`.
#[cfg(feature = "wasm-wheels")]
pub fn emit_i64_identity_module_with_wasm_encoder() -> Vec<u8> {
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction, Module,
        TypeSection, ValType,
    };

    let mut types = TypeSection::new();
    types.ty().function([ValType::I64], [ValType::I64]);

    let mut functions = FunctionSection::new();
    functions.function(0);

    let mut exports = ExportSection::new();
    exports.export("identity", ExportKind::Func, 0);

    let mut func = Function::new(std::iter::empty::<(u32, ValType)>());
    func.instruction(&Instruction::LocalGet(0));
    func.instruction(&Instruction::End);

    let mut codes = CodeSection::new();
    codes.function(&func);

    let mut module = Module::new();
    module.section(&types);
    module.section(&functions);
    module.section(&exports);
    module.section(&codes);

    let bytes = module.finish();
    wasmparser::validate(&bytes)
        .expect("wasm_encoder i64 identity module must pass wasmparser::validate");
    bytes
}

/// Emits a minimal WebAssembly 1.0 `() -> i64` constant-returning module using the Bytecode
/// Alliance `wasm-encoder` crate and validates it with `wasmparser::validate`.
#[cfg(feature = "wasm-wheels")]
pub fn encode_minimal_wasm_module(export_name: &str, const_ret: i64) -> Vec<u8> {
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction, Module,
        TypeSection, ValType,
    };

    let mut types = TypeSection::new();
    types.ty().function(std::iter::empty::<ValType>(), [ValType::I64]);

    let mut functions = FunctionSection::new();
    functions.function(0);

    let mut exports = ExportSection::new();
    exports.export(export_name, ExportKind::Func, 0);

    let mut func = Function::new(std::iter::empty::<(u32, ValType)>());
    func.instruction(&Instruction::I64Const(const_ret));
    func.instruction(&Instruction::End);

    let mut codes = CodeSection::new();
    codes.function(&func);

    let mut module = Module::new();
    module.section(&types);
    module.section(&functions);
    module.section(&exports);
    module.section(&codes);

    let bytes = module.finish();
    wasmparser::validate(&bytes)
        .expect("wasm_encoder minimal module must pass wasmparser::validate");
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_BOOL, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{BlockId, MultGrade, NodeFlags, NodeMeta, UnwindTier, UpqNode, ZoneTag};

    fn meta(enc: OperandEnc) -> NodeMeta {
        NodeMeta::pack(ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted, enc)
    }

    fn emit_pure(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32, ty: gift_ir::upq::TypeId) -> NodeId {
        let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        cfg.emit(UpqNode::new(op, meta(OperandEnc::Inline3), f, a, b, c), ty, DebugSpan::DUMMY)
    }

    fn emit_term(cfg: &mut CfgBuilder, op: OpCode, a: u32, b: u32, c: u32) {
        let f = NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED);
        cfg.emit(UpqNode::new(op, meta(OperandEnc::Inline3), f, a, b, c), TY_UNIT, DebugSpan::DUMMY);
    }

    fn emit_param(cfg: &mut CfgBuilder, idx: u32) -> NodeId { emit_pure(cfg, OpCode::Param, idx, 0, 0, TY_I64) }
    fn emit_ret(cfg: &mut CfgBuilder, val: NodeId) { emit_term(cfg, OpCode::Return, val.raw(), 0, 0); }
    fn emit_jmp(cfg: &mut CfgBuilder, blk: BlockId) { emit_term(cfg, OpCode::Jump, blk.raw(), 0, 0); }

    fn emit_c64(cfg: &mut CfgBuilder, val: i64) -> NodeId {
        let node = UpqNode::with_imm64(
            OpCode::ConstInt, ZoneTag::ZoneA, UnwindTier::NoUnwind, MultGrade::Unrestricted,
            NodeFlags::EMPTY.with(NodeFlags::IS_PURE), val as u64, 0,
        );
        cfg.emit(node, TY_I64, DebugSpan::DUMMY)
    }

    fn emit_phi(cfg: &mut CfgBuilder, pairs: &[u32]) -> NodeId {
        let (off, len) = cfg.push_ext_operands(pairs);
        let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        cfg.emit(UpqNode::new(OpCode::Phi, meta(OperandEnc::ExtSlice), f, off, len, 0), TY_I64, DebugSpan::DUMMY)
    }

    fn emit_call(cfg: &mut CfgBuilder, enc: OperandEnc, callee: u32, b: u32, c: u32) -> NodeId {
        cfg.emit(UpqNode::new(OpCode::Call, meta(enc), NodeFlags::EMPTY, callee, b, c), TY_I64, DebugSpan::DUMMY)
    }

    fn emit_agg(cfg: &mut CfgBuilder, op: OpCode, fields: &[u32]) -> NodeId {
        let (off, len) = cfg.push_ext_operands(fields);
        let f = NodeFlags::EMPTY.with(NodeFlags::IS_PURE);
        cfg.emit(UpqNode::new(op, meta(OperandEnc::ExtSlice), f, off, len, 0), TY_I64, DebugSpan::DUMMY)
    }

    fn make_module(name: &str, sigs: &[(u64, &str, u32)], entry_id: u64) -> UpqModule {
        let mut module = UpqModule::new(name);
        module.intern_default_types();
        for &(fn_def_id, fn_name, param_count) in sigs {
            module.fn_sigs.push(IrFnSig {
                fn_def_id, name: String::from(fn_name), param_count,
                param_types: vec![TY_I64; param_count as usize], ret_type: TY_I64,
                zone: ZoneTag::ZoneA, forbid_cow_clone: true,
                declared_effects: Vec::new(), unwind_tier: UnwindTier::NoUnwind,
            });
        }
        module.entry_fn_id = Some(entry_id);
        module
    }

    #[test]
    fn leb128_unsigned_and_signed_edge_cases() {
        let uleb: &[(u32, &[u8])] = &[
            (0, &[0x00]), (127, &[0x7F]), (128, &[0x80, 0x01]),
            (16_384, &[0x80, 0x80, 0x01]), (u32::MAX, &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]),
        ];
        let sleb: &[(i64, &[u8])] = &[
            (0, &[0x00]), (-1, &[0x7F]), (63, &[0x3F]), (64, &[0xC0, 0x00]), (-64, &[0x40]), (-65, &[0xBF, 0x7F]),
            (i64::MAX, &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]),
            (i64::MIN, &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x7F]),
        ];
        let mut buf = Vec::new();
        for &(v, exp) in uleb { buf.clear(); encode_uleb128(v, &mut buf); assert_eq!(buf.as_slice(), exp); }
        for &(v, exp) in sleb { buf.clear(); encode_sleb128_i64(v, &mut buf); assert_eq!(buf.as_slice(), exp); }
        for &(v, exp) in &[(0i32, &[0x00][..]), (-1, &[0x7F]), (64, &[0xC0, 0x00])] {
            buf.clear(); encode_sleb128_i32(v, &mut buf); assert_eq!(buf.as_slice(), exp);
        }
    }

    #[test]
    fn compile_arithmetic_bitwise_and_cmp() {
        let mut module = make_module("arith_suite", &[(1, "main", 2)], 1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let (p0, p1) = (emit_param(&mut cfg, 0), emit_param(&mut cfg, 1));
        let mut acc = p0;
        for (op, rhs) in [
            (OpCode::IAdd, p1), (OpCode::ISub, p1), (OpCode::IMul, p0), (OpCode::IDivS, p1),
            (OpCode::IRemS, p0), (OpCode::BitAnd, p1), (OpCode::BitOr, p0), (OpCode::BitXor, p1),
            (OpCode::Shl, p1), (OpCode::ShrS, p1), (OpCode::ShrU, p1),
        ] {
            acc = emit_pure(&mut cfg, op, acc.raw(), rhs.raw(), 0, TY_I64);
        }
        let cmp = emit_pure(&mut cfg, OpCode::ICmp, acc.raw(), p0.raw(), CmpPred::GeS.as_u32(), TY_BOOL);
        let sel = emit_pure(&mut cfg, OpCode::Select, cmp.raw(), acc.raw(), p1.raw(), TY_I64);
        emit_ret(&mut cfg, sel);
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("arith compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("validator round-trip should pass");
        assert_eq!((info.version, info.type_count, info.function_count, info.code_body_count), (1, 1, 1, 1));
        assert_eq!(info.exports, ["main"]);
        assert!(info.within_client_budget);
        for op in [OP_I64_ADD, OP_I64_DIV_S, OP_I64_REM_S, OP_I64_GE_S, OP_I64_EXTEND_I32_U, OP_SELECT] {
            assert!(wasm.contains(&op));
        }
    }

    #[test]
    fn compile_diamond_branch_with_phi() {
        let mut module = make_module("branch_phi", &[(1, "main", 1)], 1);
        let mut cfg = CfgBuilder::new();
        let (b_entry, b_then, b_else, b_merge) =
            (cfg.new_block(), cfg.new_block(), cfg.new_block(), cfg.new_block());

        cfg.switch_to_block(b_entry);
        let (p0, zero) = (emit_param(&mut cfg, 0), emit_c64(&mut cfg, 0));
        let cond = emit_pure(&mut cfg, OpCode::ICmp, p0.raw(), zero.raw(), CmpPred::GtS.as_u32(), TY_BOOL);
        emit_term(&mut cfg, OpCode::Branch, cond.raw(), b_then.raw(), b_else.raw());

        cfg.switch_to_block(b_then);
        let v_then = emit_c64(&mut cfg, 100);
        emit_jmp(&mut cfg, b_merge);

        cfg.switch_to_block(b_else);
        let v_else = emit_c64(&mut cfg, -100);
        emit_jmp(&mut cfg, b_merge);

        cfg.switch_to_block(b_merge);
        let merged = emit_phi(&mut cfg, &[b_then.raw(), v_then.raw(), b_else.raw(), v_else.raw()]);
        emit_ret(&mut cfg, merged);
        for (src, dst) in [(b_entry, b_then), (b_entry, b_else), (b_then, b_merge), (b_else, b_merge)] {
            cfg.add_edge(src, dst);
        }
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("branch/phi compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("branch/phi binary should validate");
        assert!(info.within_client_budget);
        for op in [OP_LOOP, OP_BLOCK, OP_BR_TABLE, OP_BR_IF] {
            assert!(wasm.contains(&op));
        }
    }

    #[test]
    fn compile_counting_loop_with_phi_accumulator() {
        let mut module = make_module("loop_sum", &[(1, "sum_to", 1)], 1);
        let mut cfg = CfgBuilder::new();
        let (b_entry, b_header, b_body, b_exit) =
            (cfg.new_block(), cfg.new_block(), cfg.new_block(), cfg.new_block());

        cfg.switch_to_block(b_entry);
        let (n, zero, one) = (emit_param(&mut cfg, 0), emit_c64(&mut cfg, 0), emit_c64(&mut cfg, 1));
        emit_jmp(&mut cfg, b_header);

        cfg.switch_to_block(b_header);
        let i_phi = emit_phi(&mut cfg, &[b_entry.raw(), zero.raw(), b_body.raw(), 9]);
        let acc_phi = emit_phi(&mut cfg, &[b_entry.raw(), zero.raw(), b_body.raw(), 8]);
        let cond = emit_pure(&mut cfg, OpCode::ICmp, i_phi.raw(), n.raw(), CmpPred::LtS.as_u32(), TY_BOOL);
        emit_term(&mut cfg, OpCode::Branch, cond.raw(), b_body.raw(), b_exit.raw());

        cfg.switch_to_block(b_body);
        let acc_next = emit_pure(&mut cfg, OpCode::IAdd, acc_phi.raw(), i_phi.raw(), 0, TY_I64);
        let i_next = emit_pure(&mut cfg, OpCode::IAdd, i_phi.raw(), one.raw(), 0, TY_I64);
        assert_eq!((acc_next.raw(), i_next.raw()), (8, 9));
        emit_jmp(&mut cfg, b_header);

        cfg.switch_to_block(b_exit);
        emit_ret(&mut cfg, acc_phi);
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("loop compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("loop binary should validate");
        assert_eq!(info.exports, ["sum_to"]);
        assert!(info.within_client_budget);
    }

    #[test]
    fn compile_multi_function_calls_and_exports() {
        let mut module = make_module("multi_fn", &[(1, "add2", 2), (2, "sum3", 3), (3, "main", 0)], 3);

        let mut cfg1 = CfgBuilder::new();
        let b1 = cfg1.new_block();
        cfg1.switch_to_block(b1);
        let (a, b) = (emit_param(&mut cfg1, 0), emit_param(&mut cfg1, 1));
        let s = emit_pure(&mut cfg1, OpCode::IAdd, a.raw(), b.raw(), 0, TY_I64);
        emit_ret(&mut cfg1, s);
        module.functions.push(cfg1.finish(1, 1));

        let mut cfg2 = CfgBuilder::new();
        let b2 = cfg2.new_block();
        cfg2.switch_to_block(b2);
        let (x, y, z) = (emit_param(&mut cfg2, 0), emit_param(&mut cfg2, 1), emit_param(&mut cfg2, 2));
        let xy = emit_call(&mut cfg2, OperandEnc::Inline3, 1, x.raw(), y.raw());
        let xyz = emit_pure(&mut cfg2, OpCode::IAdd, xy.raw(), z.raw(), 0, TY_I64);
        emit_ret(&mut cfg2, xyz);
        module.functions.push(cfg2.finish(2, 1));

        let mut cfg3 = CfgBuilder::new();
        let b3 = cfg3.new_block();
        cfg3.switch_to_block(b3);
        let (c10, c20, c12) = (emit_c64(&mut cfg3, 10), emit_c64(&mut cfg3, 20), emit_c64(&mut cfg3, 12));
        let (off, len) = cfg3.push_ext_operands(&[c10.raw(), c20.raw(), c12.raw()]);
        let res = emit_call(&mut cfg3, OperandEnc::ExtSlice, 2, off, len);
        emit_ret(&mut cfg3, res);
        module.functions.push(cfg3.finish(3, 1));

        let wasm = compile_module_wasm32(&module).expect("multi-fn compile should succeed");
        let info = validate_wasm_binary(&wasm).expect("multi-fn binary should validate");
        assert_eq!((info.type_count, info.function_count, info.code_body_count), (3, 3, 3));
        assert_eq!(info.exports, ["add2", "sum3", "main"]);
        assert!(wasm.contains(&OP_CALL));
        assert!(info.within_client_budget);
    }

    #[test]
    fn compile_struct_tuple_and_assert_in_linear_memory() {
        let mut module = make_module("agg_assert", &[(1, "transfer", 2), (2, "main", 0)], 2);

        // transfer(ledger, amount) -> StructNew(ledger.0 - amount, ledger.1 + amount, ledger.2)
        let mut tr = CfgBuilder::new();
        let b_tr = tr.new_block();
        tr.switch_to_block(b_tr);
        let (p_ledger, p_amount) = (emit_param(&mut tr, 0), emit_param(&mut tr, 1));
        let zero = emit_c64(&mut tr, 0);
        let pos_cond = emit_pure(&mut tr, OpCode::ICmp, p_amount.raw(), zero.raw(), CmpPred::GeS.as_u32(), TY_BOOL);
        tr.emit(UpqNode::new(OpCode::Assert, meta(OperandEnc::Inline3), NodeFlags::EMPTY, pos_cond.raw(), 0, 0), TY_UNIT, DebugSpan::DUMMY);
        let f0 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 0, 0, TY_I64);
        let f1 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 1, 0, TY_I64);
        let f2 = emit_pure(&mut tr, OpCode::StructProj, p_ledger.raw(), 2, 0, TY_I64);
        let nf0 = emit_pure(&mut tr, OpCode::ISub, f0.raw(), p_amount.raw(), 0, TY_I64);
        let nf1 = emit_pure(&mut tr, OpCode::IAdd, f1.raw(), p_amount.raw(), 0, TY_I64);
        let next = emit_agg(&mut tr, OpCode::StructNew, &[nf0.raw(), nf1.raw(), f2.raw()]);
        emit_ret(&mut tr, next);
        module.functions.push(tr.finish(1, 1));

        // main() -> TupleNew/TupleProj + StructNew/StructProj
        let mut m = CfgBuilder::new();
        let b_m = m.new_block();
        m.switch_to_block(b_m);
        let (c1000, c250, c1250, c150) = (emit_c64(&mut m, 1000), emit_c64(&mut m, 250), emit_c64(&mut m, 1250), emit_c64(&mut m, 150));
        let init = emit_agg(&mut m, OpCode::StructNew, &[c1000.raw(), c250.raw(), c1250.raw()]);
        let settled = emit_call(&mut m, OperandEnc::Inline3, 1, init.raw(), c150.raw());
        let s_from = emit_pure(&mut m, OpCode::StructProj, settled.raw(), 0, 0, TY_I64);
        let s_to = emit_pure(&mut m, OpCode::StructProj, settled.raw(), 1, 0, TY_I64);
        let pair = emit_agg(&mut m, OpCode::TupleNew, &[s_from.raw(), s_to.raw()]);
        let res = emit_pure(&mut m, OpCode::TupleProj, pair.raw(), 1, 0, TY_I64);
        emit_ret(&mut m, res);
        module.functions.push(m.finish(2, 1));

        let wasm = compile_module_wasm32(&module).expect("struct/tuple/assert compile should succeed");
        let info = validate_wasm_binary(&wasm).expect("struct/tuple/assert binary should validate");
        assert!(info.within_client_budget);
        assert_eq!(info.exports, ["transfer", "main"]);
        assert!(info.section_ids.contains(&5), "must emit MemorySection (5)");
        assert!(info.section_ids.contains(&6), "must emit GlobalSection (6)");
        for op in [OP_GLOBAL_GET, OP_GLOBAL_SET, OP_I64_STORE, OP_I64_LOAD, OP_I32_EQZ, OP_IF, OP_UNREACHABLE] {
            assert!(wasm.contains(&op), "expected opcode {op:#04x} in emitted wasm");
        }
        #[cfg(feature = "wasm-wheels")]
        assert!(wasmparser::validate(&wasm).is_ok());
    }

    #[test]
    fn validator_rejects_malformed_and_atomic_binaries() {
        for bad in [
            &[0x00, 0x61][..],
            b"BAD!\x01\x00\x00\x00",
            b"\0asm\x02\x00\x00\x00",
            &[0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x01, 0x10],
        ] {
            assert!(validate_wasm_binary(bad).is_err());
        }
        let mut atomic = Vec::new();
        atomic.extend_from_slice(&WASM_MAGIC);
        atomic.extend_from_slice(&WASM_VERSION.to_le_bytes());
        push_section(SEC_TYPE, &[0x01, 0x60, 0x00, 0x01, VALTYPE_I64], &mut atomic);
        push_section(SEC_FUNCTION, &[0x01, 0x00], &mut atomic);
        push_section(SEC_CODE, &[0x01, 0x03, 0x00, 0xFE, OP_END], &mut atomic);
        assert!(validate_wasm_binary(&atomic).is_err());
    }

    #[test]
    fn enforces_16kib_client_budget() {
        let mut module = make_module("oversized", &[(1, "main", 0)], 1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let mut prev = emit_c64(&mut cfg, 1);
        for i in 0..1_500i64 {
            let c = emit_c64(&mut cfg, i64::MAX - i);
            prev = emit_pure(&mut cfg, OpCode::IAdd, prev.raw(), c.raw(), 0, TY_I64);
        }
        emit_ret(&mut cfg, prev);
        module.functions.push(cfg.finish(1, 1));

        let err = compile_module_wasm32(&module).expect_err("oversized module must fail budget");
        assert!(matches!(
            err,
            WasmEmitError::ClientBudgetExceeded { actual_bytes, budget_bytes: WASM_CLIENT_BUDGET_BYTES }
                if actual_bytes >= WASM_CLIENT_BUDGET_BYTES
        ));
    }

    #[test]
    fn constant_folding_inlines_int_and_bool_and_shrinks_wasm() {
        let mut module = make_module("const_fold", &[(1, "main", 0)], 1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let a = emit_c64(&mut cfg, 40);
        let b = emit_c64(&mut cfg, 2);
        let flag = emit_pure(&mut cfg, OpCode::ConstBool, 1, 0, 0, TY_BOOL);
        let sum = emit_pure(&mut cfg, OpCode::IAdd, a.raw(), b.raw(), 0, TY_I64);
        let sel = emit_pure(&mut cfg, OpCode::Select, flag.raw(), sum.raw(), b.raw(), TY_I64);
        emit_ret(&mut cfg, sel);
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("const fold compile should succeed");
        let info = validate_wasm_binary(&wasm).expect("const fold binary should validate");
        assert!(info.within_client_budget);
        assert!(wasm.contains(&OP_I64_CONST));
        assert!(wasm.contains(&OP_I32_CONST));
        assert!(wasm.contains(&OP_SELECT));
        assert!(
            wasm.len() < 64,
            "folded constant-only module should be compact (< 64 bytes), got {} bytes",
            wasm.len()
        );
    }

    #[test]
    fn peephole_fuses_local_tee_forwards_single_use_and_drops_dead_sets() {
        // Direct peephole bytecode assertions
        let single_use = [OP_I64_CONST, 7, OP_LOCAL_SET, 2, OP_LOCAL_GET, 2, OP_RETURN, OP_END];
        let opt_single = peephole_optimize_ops(&single_use);
        assert_eq!(opt_single, [OP_I64_CONST, 7, OP_RETURN, OP_END]);
        assert!(opt_single.len() < single_use.len());

        let multi_use = [
            OP_I64_CONST, 7, OP_LOCAL_SET, 2, OP_LOCAL_GET, 2, OP_LOCAL_GET, 2, OP_I64_ADD, OP_RETURN, OP_END,
        ];
        let opt_multi = peephole_optimize_ops(&multi_use);
        assert_eq!(
            opt_multi,
            [OP_I64_CONST, 7, OP_LOCAL_TEE, 2, OP_LOCAL_GET, 2, OP_I64_ADD, OP_RETURN, OP_END]
        );
        assert!(opt_multi.contains(&OP_LOCAL_TEE));
        assert!(opt_multi.len() < multi_use.len());

        let dead_set = [
            OP_LOCAL_GET, 0, OP_LOCAL_GET, 1, OP_I64_ADD, OP_LOCAL_SET, 3, OP_I64_CONST, 0, OP_END,
        ];
        let opt_dead = peephole_optimize_ops(&dead_set);
        assert_eq!(opt_dead, [OP_LOCAL_GET, 0, OP_LOCAL_GET, 1, OP_I64_ADD, OP_DROP, OP_I64_CONST, 0, OP_END]);
        assert!(opt_dead.contains(&OP_DROP));
        assert!(opt_dead.len() < dead_set.len());

        let dead_push = [OP_I64_CONST, 9, OP_LOCAL_SET, 4, OP_I64_CONST, 0, OP_END];
        let opt_dead_push = peephole_optimize_ops(&dead_push);
        assert_eq!(opt_dead_push, [OP_I64_CONST, 0, OP_END]);
        assert!(opt_dead_push.len() < dead_push.len());

        // End-to-end module verifying local.tee + drop + < 16 KiB valid Wasm 1.0
        let mut module = make_module("peephole_e2e", &[(1, "main", 2)], 1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let (p0, p1) = (emit_param(&mut cfg, 0), emit_param(&mut cfg, 1));
        let s = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), p1.raw(), 0, TY_I64);
        let sq = emit_pure(&mut cfg, OpCode::IMul, s.raw(), s.raw(), 0, TY_I64);
        let c5 = emit_c64(&mut cfg, 5);
        let res = emit_pure(&mut cfg, OpCode::IAdd, sq.raw(), c5.raw(), 0, TY_I64);
        let _dead = emit_pure(&mut cfg, OpCode::ISub, p0.raw(), p1.raw(), 0, TY_I64);
        emit_ret(&mut cfg, res);
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("peephole e2e compile should succeed");
        let info = validate_wasm_binary(&wasm).expect("peephole e2e binary should validate");
        assert!(info.within_client_budget);
        assert!(wasm.contains(&OP_LOCAL_TEE));
        assert!(wasm.contains(&OP_DROP));
    }

    #[cfg(feature = "wasm-wheels")]
    #[test]
    fn wasm_wheels_compile_module_wasm32_passes_wasmparser() {
        let mut module = make_module("wasmparser_check", &[(1, "add_one", 1)], 1);
        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let p0 = emit_param(&mut cfg, 0);
        let one = emit_c64(&mut cfg, 1);
        let sum = emit_pure(&mut cfg, OpCode::IAdd, p0.raw(), one.raw(), 0, TY_I64);
        emit_ret(&mut cfg, sum);
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("compile_module_wasm32 should succeed");
        assert!(validate_wasm_with_wasmparser(&wasm).is_ok());
        assert!(wasmparser::validate(&wasm).is_ok());
        assert!(validate_wasm_with_wasmparser(b"not-valid-wasm").is_err());
    }

    #[cfg(feature = "wasm-wheels")]
    #[test]
    fn wasm_wheels_encoder_outputs_pass_wasmparser_and_validator() {
        let id_wasm = emit_i64_identity_module_with_wasm_encoder();
        assert!(wasmparser::validate(&id_wasm).is_ok());
        assert!(validate_wasm_with_wasmparser(&id_wasm).is_ok());
        let id_info = validate_wasm_binary(&id_wasm).expect("identity module should validate");
        assert_eq!(
            (id_info.version, id_info.type_count, id_info.function_count, id_info.code_body_count),
            (1, 1, 1, 1)
        );
        assert_eq!(id_info.exports, ["identity"]);
        assert!(id_info.within_client_budget);

        let min_wasm = encode_minimal_wasm_module("answer", 42);
        assert!(wasmparser::validate(&min_wasm).is_ok());
        assert!(validate_wasm_with_wasmparser(&min_wasm).is_ok());
        let min_info = validate_wasm_binary(&min_wasm).expect("minimal module should validate");
        assert_eq!(
            (min_info.version, min_info.type_count, min_info.function_count, min_info.code_body_count),
            (1, 1, 1, 1)
        );
        assert_eq!(min_info.exports, ["answer"]);
        assert!(min_info.within_client_budget);
    }
}
