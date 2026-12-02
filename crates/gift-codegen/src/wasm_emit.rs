// SPDX-License-Identifier: MPL-2.0
//! Real, deterministic WebAssembly 1.0 (`.wasm`) binary compiler from
//! [`gift_ir::module::UpqModule`].
//!
//! Under the default `wasm-wheels` feature, every production Wasm32 binary is
//! emitted via the Bytecode Alliance `wasm-encoder` crate (`Module`,
//! `TypeSection`, `FunctionSection`, `MemorySection`, `GlobalSection`,
//! `ExportSection`, `CodeSection`, `Function`, `Instruction`) and validated by
//! `wasmparser::validate`. A compact zero-dependency fallback encoder is
//! retained under `#[cfg(not(feature = "wasm-wheels"))]`.
//!
//! Enforces the `< 16 KiB` client budget (`WASM_CLIENT_BUDGET_BYTES`) and
//! structural validation (`validate_wasm_binary`).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use gift_ir::module::{BuiltinIntrinsic, CmpPred, IrTypeInfo, UpqModule};
use gift_ir::upq::{NodeId, OpCode, OperandEnc, TypeId, UpqFunctionArena};

/// Gift deterministic Wasm client binary size budget (`< 16 KiB`).
pub const WASM_CLIENT_BUDGET_BYTES: usize = 16_384;
/// WebAssembly 1.0 binary magic header (`\0asm`).
pub const WASM_MAGIC: [u8; 4] = *b"\0asm";
/// WebAssembly 1.0 binary format version (`1`).
pub const WASM_VERSION: u32 = 1;
/// Initial linear-memory bump-pointer offset for aggregate allocations (`$heap_ptr`).
const HEAP_PTR_INIT: i32 = 16;
/// Deterministic linear-memory upper bound in 64 KiB Wasm pages (`16 MiB`),
/// strictly aligned with `gift-mk-mach-wasm::DEFAULT_MAX_PAGES`.
pub const WASM_DEFAULT_MAX_PAGES: u32 = 256;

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
const VALTYPE_I32: u8 = 0x7F;
const VALTYPE_I64: u8 = 0x7E;
const VALTYPE_F32: u8 = 0x7D;
const VALTYPE_F64: u8 = 0x7C;
const OP_END: u8 = 0x0B;

/// Errors produced during deterministic WebAssembly 1.0 compilation or validation.
#[derive(Debug, Clone, Eq, PartialEq)]
pub enum WasmEmitError {
    /// Input [`UpqModule`] contains no functions to compile.
    EmptyModule,
    /// A function arena failed structural [`UpqFunctionArena::validate`].
    InvalidArena { fn_def_id: u64 },
    /// A node carries a reserved or invalid UPQ opcode byte.
    InvalidOpCode {
        fn_def_id: u64,
        node_idx: usize,
        raw_op: u8,
    },
    /// A valid UPQ opcode is not supported by the deterministic Wasm32 emitter.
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
    /// A node operand references an out-of-bounds [`NodeId`].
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
    /// Emitted `.wasm` binary meets or exceeds `WASM_CLIENT_BUDGET_BYTES`.
    ClientBudgetExceeded {
        actual_bytes: usize,
        budget_bytes: usize,
    },
    /// Structural WebAssembly binary validation failed.
    ValidationFailed(String),
}

impl fmt::Display for WasmEmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyModule => write!(f, "UpqModule contains no functions"),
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
            Self::ClientBudgetExceeded {
                actual_bytes,
                budget_bytes,
            } => write!(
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

/// Structural summary returned by `validate_wasm_binary` on a well-formed `.wasm` module.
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

#[cfg(not(feature = "wasm-wheels"))]
fn push_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_uleb128(
        u32::try_from(payload.len()).expect("Wasm payload exceeds u32"),
        out,
    );
    out.extend_from_slice(payload);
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
    I64Extend8S,
    I64Extend16S,
    I64Extend32S,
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

fn type_width_bits(types: &[IrTypeInfo], ty: Option<TypeId>) -> Option<u8> {
    let tid = ty?;
    let info = types.iter().find(|t| t.id == tid)?;
    match info.name.as_str() {
        "Bool" | "bool" => Some(1),
        "I8" | "U8" | "i8" | "u8" => Some(8),
        "I16" | "U16" | "i16" | "u16" => Some(16),
        "I32" | "U32" | "i32" | "u32" => Some(32),
        "I64" | "U64" | "i64" | "u64" | "Int" => Some(64),
        _ => match info.size_bytes {
            1 => Some(8),
            2 => Some(16),
            4 => Some(32),
            _ => None,
        },
    }
}

fn resolve_cast_width_bits(
    types: &[IrTypeInfo],
    primary_ty: Option<TypeId>,
    secondary_ty: Option<TypeId>,
    hint_b: u32,
) -> u8 {
    if let Some(w) = type_width_bits(types, primary_ty)
        && w < 64
    {
        return w;
    }
    if let Some(w) = type_width_bits(types, secondary_ty)
        && w < 64
    {
        return w;
    }
    match hint_b {
        1 => 1,
        8 => 8,
        16 => 16,
        32 => 32,
        _ => 64,
    }
}

fn module_uses_linear_memory(module: &UpqModule) -> bool {
    module.functions.iter().any(|arena| {
        arena.nodes.iter().any(|n| {
            matches!(
                n.opcode(),
                Some(
                    OpCode::StructNew
                        | OpCode::StructProj
                        | OpCode::TupleNew
                        | OpCode::TupleProj
                        | OpCode::EnumNew
                        | OpCode::EnumTag
                        | OpCode::EnumPayload
                        | OpCode::ArrayNew
                        | OpCode::SliceNew
                        | OpCode::SliceLen
                        | OpCode::SliceGet
                        | OpCode::SliceSet
                        | OpCode::FieldAddr
                        | OpCode::IndexAddr
                        | OpCode::Alloc
                        | OpCode::ConstSym
                )
            )
        })
    })
}

/// Compiles an [`UpqModule`] into a deterministic, self-validated WebAssembly 1.0
/// (`.wasm`) binary enforcing the `< 16 KiB` client budget (`WASM_CLIENT_BUDGET_BYTES`).
///
/// Under the default `wasm-wheels` feature, binary encoding is performed directly
/// by Bytecode Alliance `wasm-encoder` and validated by `wasmparser::validate`.
///
/// # Errors
///
/// Returns [`WasmEmitError`] if the module is empty, an arena fails validation, an opcode
/// is unsupported, the `< 16 KiB` client budget is exceeded, or binary validation fails.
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
            return Err(WasmEmitError::InvalidArena {
                fn_def_id: arena.fn_def_id,
            });
        }
        let func_idx = u32::try_from(idx).map_err(|_| val_err("function count exceeds u32"))?;
        let param_count = resolve_param_count(module, arena);
        let type_idx = if let Some(&existing) = type_by_arity.get(&param_count) {
            existing
        } else {
            let new_idx =
                u32::try_from(type_arities.len()).map_err(|_| val_err("type count exceeds u32"))?;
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
            !name.is_empty()
                && (!name.starts_with("__") || is_entry)
                && seen_exports.insert(name.clone())
        });

        let meta = CompiledFnMeta {
            func_idx,
            param_count,
            type_idx,
            export_name,
        };
        fn_meta_by_id.insert(arena.fn_def_id, meta.clone());
        fn_metas.push(meta);
    }

    let needs_memory = module_uses_linear_memory(module);
    let mut bodies = Vec::with_capacity(module.functions.len());
    for (arena, meta) in module.functions.iter().zip(&fn_metas) {
        bodies.push(lower_function_body(
            module,
            arena,
            meta.param_count,
            &fn_meta_by_id,
        )?);
    }

    #[cfg(feature = "wasm-wheels")]
    let out = encode_module_with_wasm_encoder(&type_arities, &fn_metas, needs_memory, &bodies);
    #[cfg(not(feature = "wasm-wheels"))]
    let out = encode_module_fallback(&type_arities, &fn_metas, needs_memory, &bodies);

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
fn wasm_op_to_instruction(op: &WasmOp) -> wasm_encoder::Instruction<'_> {
    use std::borrow::Cow;
    use wasm_encoder::{BlockType, Instruction as I, MemArg};

    const CMP_TABLE: &[(CmpPred, I<'static>)] = &[
        (CmpPred::Eq, I::I64Eq),
        (CmpPred::Ne, I::I64Ne),
        (CmpPred::LtS, I::I64LtS),
        (CmpPred::LtU, I::I64LtU),
        (CmpPred::GtS, I::I64GtS),
        (CmpPred::GtU, I::I64GtU),
        (CmpPred::LeS, I::I64LeS),
        (CmpPred::LeU, I::I64LeU),
        (CmpPred::GeS, I::I64GeS),
        (CmpPred::GeU, I::I64GeU),
    ];
    const BINOP_TABLE: &[(OpCode, I<'static>)] = &[
        (OpCode::IAdd, I::I64Add),
        (OpCode::ISub, I::I64Sub),
        (OpCode::IMul, I::I64Mul),
        (OpCode::IDivS, I::I64DivS),
        (OpCode::IDivU, I::I64DivU),
        (OpCode::IRemS, I::I64RemS),
        (OpCode::IRemU, I::I64RemU),
        (OpCode::BitAnd, I::I64And),
        (OpCode::BitOr, I::I64Or),
        (OpCode::BitXor, I::I64Xor),
        (OpCode::Shl, I::I64Shl),
        (OpCode::ShrS, I::I64ShrS),
        (OpCode::ShrU, I::I64ShrU),
    ];

    match op {
        WasmOp::Unreachable => I::Unreachable,
        WasmOp::BlockVoid => I::Block(BlockType::Empty),
        WasmOp::LoopVoid => I::Loop(BlockType::Empty),
        WasmOp::IfVoid => I::If(BlockType::Empty),
        WasmOp::Else => I::Else,
        WasmOp::End => I::End,
        WasmOp::Br(d) => I::Br(*d),
        WasmOp::BrIf(d) => I::BrIf(*d),
        WasmOp::BrTable(t, d) => I::BrTable(Cow::Borrowed(t.as_slice()), *d),
        WasmOp::Return => I::Return,
        WasmOp::Call(idx) => I::Call(*idx),
        WasmOp::Drop => I::Drop,
        WasmOp::Select => I::Select,
        WasmOp::LocalGet(idx) => I::LocalGet(*idx),
        WasmOp::LocalSet(idx) => I::LocalSet(*idx),
        WasmOp::LocalTee(idx) => I::LocalTee(*idx),
        WasmOp::GlobalGet(idx) => I::GlobalGet(*idx),
        WasmOp::GlobalSet(idx) => I::GlobalSet(*idx),
        WasmOp::I64Load { offset, align } => I::I64Load(MemArg {
            offset: *offset,
            align: *align,
            memory_index: 0,
        }),
        WasmOp::I64Store { offset, align } => I::I64Store(MemArg {
            offset: *offset,
            align: *align,
            memory_index: 0,
        }),
        WasmOp::I32Const(val) => I::I32Const(*val),
        WasmOp::I64Const(val) => I::I64Const(*val),
        WasmOp::I32Eqz => I::I32Eqz,
        WasmOp::I32Add => I::I32Add,
        WasmOp::I32WrapI64 => I::I32WrapI64,
        WasmOp::I64ExtendI32U => I::I64ExtendI32U,
        WasmOp::I64Extend8S => I::I64Extend8S,
        WasmOp::I64Extend16S => I::I64Extend16S,
        WasmOp::I64Extend32S => I::I64Extend32S,
        WasmOp::I64Cmp(pred) => CMP_TABLE
            .iter()
            .find(|(p, _)| p == pred)
            .map_or(I::Unreachable, |(_, i)| i.clone()),
        WasmOp::I64Binop(op) => BINOP_TABLE
            .iter()
            .find(|(o, _)| o == op)
            .map_or(I::Unreachable, |(_, i)| i.clone()),
    }
}

#[cfg(feature = "wasm-wheels")]
fn encode_module_with_wasm_encoder(
    type_arities: &[u32],
    fn_metas: &[CompiledFnMeta],
    needs_memory: bool,
    bodies: &[LoweredBody],
) -> Vec<u8> {
    use wasm_encoder::{
        CodeSection, ConstExpr, ExportKind, ExportSection, Function, FunctionSection,
        GlobalSection, GlobalType, MemorySection, MemoryType, Module, TypeSection, ValType,
    };

    let mut types = TypeSection::new();
    for &arity in type_arities {
        types.ty().function(
            std::iter::repeat_n(ValType::I64, arity as usize),
            [ValType::I64],
        );
    }
    let mut functions = FunctionSection::new();
    let mut exports = ExportSection::new();
    for meta in fn_metas {
        functions.function(meta.type_idx);
        if let Some(name) = meta.export_name.as_deref() {
            exports.export(name, ExportKind::Func, meta.func_idx);
        }
    }

    let mut codes = CodeSection::new();
    for body in bodies {
        let locals: Vec<_> = [
            (body.i64_locals, ValType::I64),
            (body.i32_locals, ValType::I32),
        ]
        .into_iter()
        .filter(|&(n, _)| n > 0)
        .collect();
        let mut func = Function::new(locals);
        for op in &body.ops {
            func.instruction(&wasm_op_to_instruction(op));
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
            maximum: Some(u64::from(WASM_DEFAULT_MAX_PAGES)),
            memory64: false,
            shared: false,
            page_size_log2: None,
        });
        wasm_mod.section(&memories);

        let mut globals = GlobalSection::new();
        globals.global(
            GlobalType {
                val_type: ValType::I32,
                mutable: true,
                shared: false,
            },
            &ConstExpr::i32_const(HEAP_PTR_INIT),
        );
        wasm_mod.section(&globals);
    }
    if !exports.is_empty() {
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
) -> Vec<u8> {
    let emit_vec = |id: u8, count: usize, out: &mut Vec<u8>, build: &dyn Fn(&mut Vec<u8>)| {
        let mut sec = Vec::new();
        encode_uleb128(
            u32::try_from(count).expect("Wasm vector length exceeds u32"),
            &mut sec,
        );
        build(&mut sec);
        push_section(id, &sec, out);
    };

    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION.to_le_bytes());

    emit_vec(SEC_TYPE, type_arities.len(), &mut out, &|s| {
        for &arity in type_arities {
            s.push(FUNC_TYPE_TAG);
            encode_uleb128(arity, s);
            s.extend(std::iter::repeat_n(VALTYPE_I64, arity as usize));
            s.extend_from_slice(&[0x01, VALTYPE_I64]);
        }
    });
    emit_vec(SEC_FUNCTION, fn_metas.len(), &mut out, &|s| {
        for meta in fn_metas {
            encode_uleb128(meta.type_idx, s);
        }
    });
    if needs_memory {
        emit_vec(SEC_MEMORY, 1, &mut out, &|s| {
            s.push(0x01);
            encode_uleb128(1, s);
            encode_uleb128(WASM_DEFAULT_MAX_PAGES, s);
        });
        emit_vec(SEC_GLOBAL, 1, &mut out, &|s| {
            s.extend_from_slice(&[VALTYPE_I32, 0x01, 0x41]);
            encode_sleb128_i32(HEAP_PTR_INIT, s);
            s.push(OP_END);
        });
    }
    let exports: Vec<(&str, u32)> = fn_metas
        .iter()
        .filter_map(|m| m.export_name.as_deref().map(|n| (n, m.func_idx)))
        .collect();
    if !exports.is_empty() {
        emit_vec(SEC_EXPORT, exports.len(), &mut out, &|s| {
            for &(name, func_idx) in &exports {
                encode_uleb128(
                    u32::try_from(name.len()).expect("export name exceeds u32"),
                    s,
                );
                s.extend_from_slice(name.as_bytes());
                s.push(0x00);
                encode_uleb128(func_idx, s);
            }
        });
    }
    emit_vec(SEC_CODE, bodies.len(), &mut out, &|s| {
        for body in bodies {
            let encoded = encode_body_fallback(body);
            encode_uleb128(u32::try_from(encoded.len()).expect("body exceeds u32"), s);
            s.extend_from_slice(&encoded);
        }
    });
    out
}

#[cfg(not(feature = "wasm-wheels"))]
fn encode_body_fallback(body: &LoweredBody) -> Vec<u8> {
    const CMP_BYTES: &[(CmpPred, u8)] = &[
        (CmpPred::Eq, 0x51),
        (CmpPred::Ne, 0x52),
        (CmpPred::LtS, 0x53),
        (CmpPred::LtU, 0x54),
        (CmpPred::GtS, 0x55),
        (CmpPred::GtU, 0x56),
        (CmpPred::LeS, 0x57),
        (CmpPred::LeU, 0x58),
        (CmpPred::GeS, 0x59),
        (CmpPred::GeU, 0x5A),
    ];
    const BINOP_BYTES: &[(OpCode, u8)] = &[
        (OpCode::IAdd, 0x7C),
        (OpCode::ISub, 0x7D),
        (OpCode::IMul, 0x7E),
        (OpCode::IDivS, 0x7F),
        (OpCode::IDivU, 0x80),
        (OpCode::IRemS, 0x81),
        (OpCode::IRemU, 0x82),
        (OpCode::BitAnd, 0x83),
        (OpCode::BitOr, 0x84),
        (OpCode::BitXor, 0x85),
        (OpCode::Shl, 0x86),
        (OpCode::ShrS, 0x87),
        (OpCode::ShrU, 0x88),
    ];

    let locals: Vec<(u32, u8)> = [
        (body.i64_locals, VALTYPE_I64),
        (body.i32_locals, VALTYPE_I32),
    ]
    .into_iter()
    .filter(|&(n, _)| n > 0)
    .collect();
    let mut out = Vec::new();
    encode_uleb128(locals.len() as u32, &mut out);
    for (count, vt) in locals {
        encode_uleb128(count, &mut out);
        out.push(vt);
    }
    for op in &body.ops {
        match op {
            WasmOp::Unreachable => out.push(0x00),
            WasmOp::BlockVoid => out.extend_from_slice(&[0x02, 0x40]),
            WasmOp::LoopVoid => out.extend_from_slice(&[0x03, 0x40]),
            WasmOp::IfVoid => out.extend_from_slice(&[0x04, 0x40]),
            WasmOp::Else => out.push(0x05),
            WasmOp::End => out.push(OP_END),
            WasmOp::Return => out.push(0x0F),
            WasmOp::Drop => out.push(0x1A),
            WasmOp::Select => out.push(0x1B),
            WasmOp::I32Eqz => out.push(0x45),
            WasmOp::I32Add => out.push(0x6A),
            WasmOp::I32WrapI64 => out.push(0xA7),
            WasmOp::I64ExtendI32U => out.push(0xAD),
            WasmOp::I64Extend8S => out.push(0xC2),
            WasmOp::I64Extend16S => out.push(0xC3),
            WasmOp::I64Extend32S => out.push(0xC4),
            WasmOp::Br(v)
            | WasmOp::BrIf(v)
            | WasmOp::Call(v)
            | WasmOp::LocalGet(v)
            | WasmOp::LocalSet(v)
            | WasmOp::LocalTee(v)
            | WasmOp::GlobalGet(v)
            | WasmOp::GlobalSet(v) => {
                let code = match op {
                    WasmOp::Br(_) => 0x0C,
                    WasmOp::BrIf(_) => 0x0D,
                    WasmOp::Call(_) => 0x10,
                    WasmOp::LocalGet(_) => 0x20,
                    WasmOp::LocalSet(_) => 0x21,
                    WasmOp::LocalTee(_) => 0x22,
                    WasmOp::GlobalGet(_) => 0x23,
                    _ => 0x24,
                };
                out.push(code);
                encode_uleb128(*v, &mut out);
            }
            WasmOp::BrTable(targets, default) => {
                out.push(0x0E);
                encode_uleb128(targets.len() as u32, &mut out);
                for &t in targets {
                    encode_uleb128(t, &mut out);
                }
                encode_uleb128(*default, &mut out);
            }
            WasmOp::I64Load { offset, align } | WasmOp::I64Store { offset, align } => {
                out.push(if matches!(op, WasmOp::I64Load { .. }) {
                    0x29
                } else {
                    0x37
                });
                encode_uleb128(*align, &mut out);
                encode_uleb128(*offset as u32, &mut out);
            }
            WasmOp::I32Const(val) => {
                out.push(0x41);
                encode_sleb128_i32(*val, &mut out);
            }
            WasmOp::I64Const(val) => {
                out.push(0x42);
                encode_sleb128_i64(*val, &mut out);
            }
            WasmOp::I64Cmp(pred) => out.push(
                CMP_BYTES
                    .iter()
                    .find(|(p, _)| p == pred)
                    .map_or(0x00, |&(_, b)| b),
            ),
            WasmOp::I64Binop(bop) => out.push(
                BINOP_BYTES
                    .iter()
                    .find(|(o, _)| o == bop)
                    .map_or(0x00, |&(_, b)| b),
            ),
        }
    }
    out
}

fn resolve_param_count(module: &UpqModule, arena: &UpqFunctionArena) -> u32 {
    let sig_params = module
        .find_sig_by_id(arena.fn_def_id)
        .map_or(0, |s| s.param_count);
    arena
        .nodes
        .iter()
        .filter(|n| n.opcode() == Some(OpCode::Param))
        .fold(sig_params, |acc, n| acc.max(n.a.saturating_add(1)))
}

fn needs_cfg_dispatch(arena: &UpqFunctionArena) -> bool {
    !arena.block_spans.is_empty()
        && (arena.block_spans.len() > 1
            || arena.nodes.iter().any(|n| {
                matches!(
                    n.opcode(),
                    Some(OpCode::Jump | OpCode::Branch | OpCode::Switch)
                )
            }))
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
                fn_def_id: self.arena.fn_def_id,
                node_idx,
                operand,
                node_count: self.arena.nodes.len(),
            });
        }
        Ok(idx)
    }

    fn check_block(&self, block_idx: usize) -> Result<(), WasmEmitError> {
        let block_count = self.arena.block_spans.len();
        if block_idx >= block_count {
            return Err(WasmEmitError::BlockOutOfBounds {
                fn_def_id: self.arena.fn_def_id,
                block_idx,
                block_count,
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
        let op = if let Some(val) = self.inline_const_i64(idx) {
            WasmOp::I64Const(val)
        } else if let Some(param_idx) = self.inline_param_local(idx) {
            WasmOp::LocalGet(param_idx)
        } else {
            WasmOp::LocalGet(self.node_local(idx))
        };
        self.ops.push(op);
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
        self.ops
            .extend([WasmOp::I64Const(0), WasmOp::I64Cmp(CmpPred::Ne)]);
        Ok(())
    }

    fn set_pc(&mut self, pc_local: u32, block_idx: usize) {
        self.ops.extend([
            WasmOp::I32Const(block_idx as i32),
            WasmOp::LocalSet(pc_local),
        ]);
    }

    /// Simultaneous parallel-copy phi assignments along `from_block -> target_block`.
    fn emit_phi_copies(
        &mut self,
        from_block: u32,
        target_block: usize,
    ) -> Result<(), WasmEmitError> {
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
                        copies.push((
                            self.check_node(node_idx, chunk[1])?,
                            self.node_local(node_idx),
                        ));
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

    fn emit_transition(
        &mut self,
        from: u32,
        target: usize,
        depth: u32,
    ) -> Result<(), WasmEmitError> {
        self.check_block(target)?;
        self.emit_phi_copies(from, target)?;
        let pc_local = self.pc_local.expect("dispatch loop requires $pc local");
        self.set_pc(pc_local, target);
        self.ops.push(WasmOp::Br(depth));
        Ok(())
    }

    fn lower_node(
        &mut self,
        node_idx: usize,
        cur_block: Option<u32>,
        depth: u32,
    ) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let fn_def_id = self.arena.fn_def_id;
        let op = node.opcode().ok_or(WasmEmitError::InvalidOpCode {
            fn_def_id,
            node_idx,
            raw_op: node.op,
        })?;
        let dst = self.node_local(node_idx);

        let store_dst = match op {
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
                self.load_op(node_idx, node.a)?;
                self.load_op(node_idx, node.b)?;
                self.ops.push(WasmOp::I64Binop(op));
                true
            }

            OpCode::Nop
            | OpCode::Phi
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::EndLoan
            | OpCode::Drop => false,

            // Single-threaded deterministic Wasm 1.0 memory-order boundary
            // (`0xFE` atomic prefix is forbidden by `validate_code_expr`).
            OpCode::Fence => false,

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot | OpCode::ZoneBridge => {
                self.ops.push(WasmOp::I64Const(0));
                true
            }
            OpCode::Param if self.inline_param_local(node_idx).is_some() => false,
            OpCode::Param => {
                self.ops.push(WasmOp::LocalGet(node.a));
                true
            }
            OpCode::ConstInt | OpCode::ConstBool if self.inline_const_i64(node_idx).is_some() => {
                false
            }
            OpCode::ConstInt => {
                self.ops.push(WasmOp::I64Const(
                    node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64,
                ));
                true
            }
            OpCode::ConstBool => {
                self.ops.push(WasmOp::I64Const(i64::from(node.a != 0)));
                true
            }
            OpCode::INeg => {
                self.ops.push(WasmOp::I64Const(0));
                self.load_op(node_idx, node.a)?;
                self.ops.push(WasmOp::I64Binop(OpCode::ISub));
                true
            }
            OpCode::BitNot => {
                self.load_op(node_idx, node.a)?;
                self.ops
                    .extend([WasmOp::I64Const(-1), WasmOp::I64Binop(OpCode::BitXor)]);
                true
            }
            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or(WasmEmitError::InvalidCmpPred {
                    fn_def_id,
                    node_idx,
                    raw_pred: node.c,
                })?;
                self.load_op(node_idx, node.a)?;
                self.load_op(node_idx, node.b)?;
                self.ops
                    .extend([WasmOp::I64Cmp(pred), WasmOp::I64ExtendI32U]);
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
                        .ok_or(WasmEmitError::InvalidExtSlice {
                            fn_def_id,
                            offset: node.a,
                            len: node.b,
                        })?
                        .to_vec(),
                    _ => [node.a, node.b, node.c]
                        .into_iter()
                        .filter(|&id| id != NodeId::NONE.raw())
                        .collect(),
                };
                let alloc_local = self
                    .alloc_local
                    .expect("StructNew/TupleNew requires $alloc_ptr local");
                let alloc_bytes = i32::try_from(fields.len().max(1).saturating_mul(8))
                    .map_err(|_| val_err("aggregate allocation size exceeds i32"))?;
                self.ops.extend([
                    WasmOp::GlobalGet(0),
                    WasmOp::LocalTee(alloc_local),
                    WasmOp::I32Const(alloc_bytes),
                    WasmOp::I32Add,
                    WasmOp::GlobalSet(0),
                ]);
                for (field_idx, field_node) in fields.into_iter().enumerate() {
                    self.ops.push(WasmOp::LocalGet(alloc_local));
                    self.load_op(node_idx, field_node)?;
                    self.ops.push(WasmOp::I64Store {
                        offset: (field_idx as u64) * 8,
                        align: 3,
                    });
                }
                self.ops
                    .extend([WasmOp::LocalGet(alloc_local), WasmOp::I64ExtendI32U]);
                true
            }
            OpCode::StructProj | OpCode::TupleProj => {
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: u64::from(node.b) * 8,
                        align: 3,
                    },
                ]);
                true
            }
            OpCode::EnumNew => {
                let payload: Vec<u32> = match node.meta_decoded().operand_enc() {
                    OperandEnc::ExtSlice => self
                        .arena
                        .ext_slice(node.b, node.c)
                        .ok_or(WasmEmitError::InvalidExtSlice {
                            fn_def_id,
                            offset: node.b,
                            len: node.c,
                        })?
                        .to_vec(),
                    _ => [node.b, node.c]
                        .into_iter()
                        .filter(|&id| id != NodeId::NONE.raw())
                        .collect(),
                };
                let alloc_local = self.alloc_local.expect("EnumNew requires $alloc_ptr local");
                let alloc_bytes = i32::try_from((1 + payload.len()).saturating_mul(8))
                    .map_err(|_| val_err("enum allocation size exceeds i32"))?;
                self.ops.extend([
                    WasmOp::GlobalGet(0),
                    WasmOp::LocalTee(alloc_local),
                    WasmOp::I32Const(alloc_bytes),
                    WasmOp::I32Add,
                    WasmOp::GlobalSet(0),
                    WasmOp::LocalGet(alloc_local),
                    WasmOp::I64Const(i64::from(node.a)),
                    WasmOp::I64Store {
                        offset: 0,
                        align: 3,
                    },
                ]);
                for (slot_idx, field_node) in payload.into_iter().enumerate() {
                    self.ops.push(WasmOp::LocalGet(alloc_local));
                    self.load_op(node_idx, field_node)?;
                    self.ops.push(WasmOp::I64Store {
                        offset: ((1 + slot_idx) as u64) * 8,
                        align: 3,
                    });
                }
                self.ops
                    .extend([WasmOp::LocalGet(alloc_local), WasmOp::I64ExtendI32U]);
                true
            }
            OpCode::EnumTag => {
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 0,
                        align: 3,
                    },
                ]);
                true
            }
            OpCode::EnumPayload => {
                self.load_op(node_idx, node.a)?;
                let offset = u64::from(node.b)
                    .checked_add(1)
                    .and_then(|slot| slot.checked_mul(8))
                    .ok_or_else(|| val_err("EnumPayload field offset overflow"))?;
                self.ops
                    .extend([WasmOp::I32WrapI64, WasmOp::I64Load { offset, align: 3 }]);
                true
            }
            OpCode::FieldAddr => {
                self.load_op(node_idx, node.a)?;
                let byte_off = i64::from(node.b).saturating_mul(8);
                self.ops
                    .extend([WasmOp::I64Const(byte_off), WasmOp::I64Binop(OpCode::IAdd)]);
                true
            }
            OpCode::Alloc => {
                let alloc_local = self.alloc_local.expect("Alloc requires $alloc_ptr local");
                let alloc_bytes = i32::try_from(u64::from(node.a.max(1)).saturating_mul(8))
                    .map_err(|_| val_err("Alloc size exceeds i32"))?;
                self.ops.extend([
                    WasmOp::GlobalGet(0),
                    WasmOp::LocalTee(alloc_local),
                    WasmOp::I32Const(alloc_bytes),
                    WasmOp::I32Add,
                    WasmOp::GlobalSet(0),
                    WasmOp::LocalGet(alloc_local),
                    WasmOp::I64ExtendI32U,
                ]);
                true
            }
            OpCode::ArrayNew => {
                let elems = crate::backend_common::decode_agg_or_enum_operands(
                    self.arena,
                    node,
                    OpCode::ArrayNew,
                )
                .map_err(|_| WasmEmitError::InvalidExtSlice {
                    fn_def_id,
                    offset: node.a,
                    len: node.b,
                })?;
                let alloc_local = self
                    .alloc_local
                    .expect("ArrayNew requires $alloc_ptr local");
                let len_i64 =
                    i64::try_from(elems.len()).map_err(|_| val_err("array length exceeds i64"))?;
                let alloc_bytes = i32::try_from((2 + elems.len()).saturating_mul(8))
                    .map_err(|_| val_err("array allocation size exceeds i32"))?;
                self.ops.extend([
                    WasmOp::GlobalGet(0),
                    WasmOp::LocalTee(alloc_local),
                    WasmOp::I32Const(alloc_bytes),
                    WasmOp::I32Add,
                    WasmOp::GlobalSet(0),
                    // [ptr + 0] = (ptr + 16) as i64
                    WasmOp::LocalGet(alloc_local),
                    WasmOp::LocalGet(alloc_local),
                    WasmOp::I32Const(16),
                    WasmOp::I32Add,
                    WasmOp::I64ExtendI32U,
                    WasmOp::I64Store {
                        offset: 0,
                        align: 3,
                    },
                    // [ptr + 8] = len
                    WasmOp::LocalGet(alloc_local),
                    WasmOp::I64Const(len_i64),
                    WasmOp::I64Store {
                        offset: 8,
                        align: 3,
                    },
                ]);
                for (elem_idx, elem_node) in elems.into_iter().enumerate() {
                    self.ops.push(WasmOp::LocalGet(alloc_local));
                    self.load_op(node_idx, elem_node)?;
                    self.ops.push(WasmOp::I64Store {
                        offset: ((2 + elem_idx) as u64) * 8,
                        align: 3,
                    });
                }
                self.ops
                    .extend([WasmOp::LocalGet(alloc_local), WasmOp::I64ExtendI32U]);
                true
            }
            OpCode::IndexAddr => {
                // Bounds check: if idx > slice.len -> trap
                self.load_op(node_idx, node.b)?;
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 8,
                        align: 3,
                    },
                    WasmOp::I64Cmp(CmpPred::GtU),
                    WasmOp::IfVoid,
                    WasmOp::Unreachable,
                    WasmOp::End,
                ]);
                // data_ptr + idx * 8
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 0,
                        align: 3,
                    },
                ]);
                self.load_op(node_idx, node.b)?;
                self.ops.extend([
                    WasmOp::I64Const(3),
                    WasmOp::I64Binop(OpCode::Shl),
                    WasmOp::I64Binop(OpCode::IAdd),
                ]);
                true
            }
            OpCode::SliceNew => {
                let alloc_local = self
                    .alloc_local
                    .expect("SliceNew requires $alloc_ptr local");
                let base_node = self.arena.nodes.get(node.a as usize).copied();
                let is_slice_of_slice = match base_node.and_then(|n| n.opcode()) {
                    Some(OpCode::IndexAddr) => {
                        let idx_node = base_node.expect("checked Some");
                        // Bounds check: if new_len > (parent_len - offset) -> trap (unsigned rejects negative new_len)
                        self.load_op(node_idx, node.b)?;
                        self.load_op(node_idx, idx_node.a)?;
                        self.ops.extend([
                            WasmOp::I32WrapI64,
                            WasmOp::I64Load {
                                offset: 8,
                                align: 3,
                            },
                        ]);
                        self.load_op(node_idx, idx_node.b)?;
                        self.ops.extend([
                            WasmOp::I64Binop(OpCode::ISub),
                            WasmOp::I64Cmp(CmpPred::GtU),
                            WasmOp::IfVoid,
                            WasmOp::Unreachable,
                            WasmOp::End,
                        ]);
                        false
                    }
                    Some(OpCode::FieldAddr | OpCode::Alloc) => {
                        // Reject negative slice length
                        self.load_op(node_idx, node.b)?;
                        self.ops.extend([
                            WasmOp::I64Const(0),
                            WasmOp::I64Cmp(CmpPred::LtS),
                            WasmOp::IfVoid,
                            WasmOp::Unreachable,
                            WasmOp::End,
                        ]);
                        false
                    }
                    _ => {
                        // Slice-of-slice: if new_len > parent_len -> trap (unsigned rejects negative new_len)
                        self.load_op(node_idx, node.b)?;
                        self.load_op(node_idx, node.a)?;
                        self.ops.extend([
                            WasmOp::I32WrapI64,
                            WasmOp::I64Load {
                                offset: 8,
                                align: 3,
                            },
                            WasmOp::I64Cmp(CmpPred::GtU),
                            WasmOp::IfVoid,
                            WasmOp::Unreachable,
                            WasmOp::End,
                        ]);
                        true
                    }
                };
                self.ops.extend([
                    WasmOp::GlobalGet(0),
                    WasmOp::LocalTee(alloc_local),
                    WasmOp::I32Const(16),
                    WasmOp::I32Add,
                    WasmOp::GlobalSet(0),
                    WasmOp::LocalGet(alloc_local),
                ]);
                self.load_op(node_idx, node.a)?;
                if is_slice_of_slice {
                    self.ops.extend([
                        WasmOp::I32WrapI64,
                        WasmOp::I64Load {
                            offset: 0,
                            align: 3,
                        },
                    ]);
                }
                self.ops.push(WasmOp::I64Store {
                    offset: 0,
                    align: 3,
                });
                self.ops.push(WasmOp::LocalGet(alloc_local));
                self.load_op(node_idx, node.b)?;
                self.ops.push(WasmOp::I64Store {
                    offset: 8,
                    align: 3,
                });
                self.ops
                    .extend([WasmOp::LocalGet(alloc_local), WasmOp::I64ExtendI32U]);
                true
            }
            OpCode::SliceLen => {
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 8,
                        align: 3,
                    },
                ]);
                true
            }
            OpCode::SliceGet => {
                // Bounds check: if idx >= slice.len -> trap
                self.load_op(node_idx, node.b)?;
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 8,
                        align: 3,
                    },
                    WasmOp::I64Cmp(CmpPred::GeU),
                    WasmOp::IfVoid,
                    WasmOp::Unreachable,
                    WasmOp::End,
                ]);
                // Load [data_ptr + idx * 8]
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 0,
                        align: 3,
                    },
                ]);
                self.load_op(node_idx, node.b)?;
                self.ops.extend([
                    WasmOp::I64Const(3),
                    WasmOp::I64Binop(OpCode::Shl),
                    WasmOp::I64Binop(OpCode::IAdd),
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 0,
                        align: 3,
                    },
                ]);
                true
            }
            OpCode::SliceSet => {
                // Bounds check: if idx >= slice.len -> trap
                self.load_op(node_idx, node.b)?;
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 8,
                        align: 3,
                    },
                    WasmOp::I64Cmp(CmpPred::GeU),
                    WasmOp::IfVoid,
                    WasmOp::Unreachable,
                    WasmOp::End,
                ]);
                // addr = data_ptr + idx * 8
                self.load_op(node_idx, node.a)?;
                self.ops.extend([
                    WasmOp::I32WrapI64,
                    WasmOp::I64Load {
                        offset: 0,
                        align: 3,
                    },
                ]);
                self.load_op(node_idx, node.b)?;
                self.ops.extend([
                    WasmOp::I64Const(3),
                    WasmOp::I64Binop(OpCode::Shl),
                    WasmOp::I64Binop(OpCode::IAdd),
                    WasmOp::I32WrapI64,
                ]);
                self.load_op(node_idx, node.c)?;
                self.ops.extend([
                    WasmOp::I64Store {
                        offset: 0,
                        align: 3,
                    },
                    WasmOp::I64Const(0),
                ]);
                true
            }
            OpCode::ConstSym => {
                if let Some(s) = (node.b == 0)
                    .then(|| self.module.resolve_str_lit(node.a))
                    .flatten()
                {
                    let bytes = s.as_bytes();
                    let alloc_local = self
                        .alloc_local
                        .expect("ConstSym string requires $alloc_ptr local");
                    let len_i64 = i64::try_from(bytes.len()).unwrap_or(0);
                    let alloc_bytes = i32::try_from((2 + bytes.len()).saturating_mul(8))
                        .map_err(|_| val_err("string allocation size exceeds i32"))?;
                    self.ops.extend([
                        WasmOp::GlobalGet(0),
                        WasmOp::LocalTee(alloc_local),
                        WasmOp::I32Const(alloc_bytes),
                        WasmOp::I32Add,
                        WasmOp::GlobalSet(0),
                        WasmOp::LocalGet(alloc_local),
                        WasmOp::LocalGet(alloc_local),
                        WasmOp::I32Const(16),
                        WasmOp::I32Add,
                        WasmOp::I64ExtendI32U,
                        WasmOp::I64Store {
                            offset: 0,
                            align: 3,
                        },
                        WasmOp::LocalGet(alloc_local),
                        WasmOp::I64Const(len_i64),
                        WasmOp::I64Store {
                            offset: 8,
                            align: 3,
                        },
                    ]);
                    for (i, &b) in bytes.iter().enumerate() {
                        self.ops.extend([
                            WasmOp::LocalGet(alloc_local),
                            WasmOp::I64Const(i64::from(b)),
                            WasmOp::I64Store {
                                offset: ((2 + i) as u64) * 8,
                                align: 3,
                            },
                        ]);
                    }
                    self.ops
                        .extend([WasmOp::LocalGet(alloc_local), WasmOp::I64ExtendI32U]);
                } else {
                    let val = if node.b == 0 {
                        i64::from(node.a)
                    } else {
                        ((u64::from(node.b) << 32) | u64::from(node.a)) as i64
                    };
                    self.ops.push(WasmOp::I64Const(val));
                }
                true
            }
            OpCode::Load | OpCode::BitCast | OpCode::Dup => {
                let is_stack_slot = op != OpCode::Load
                    || self
                        .arena
                        .nodes
                        .get(node.a as usize)
                        .and_then(|n| n.opcode())
                        == Some(OpCode::StackSlot);
                self.load_op(node_idx, node.a)?;
                if !is_stack_slot {
                    self.ops.extend([
                        WasmOp::I32WrapI64,
                        WasmOp::I64Load {
                            offset: 0,
                            align: 3,
                        },
                    ]);
                }
                true
            }
            OpCode::SExt => {
                self.load_op(node_idx, node.a)?;
                let src_ty = self.arena.types.get(node.a as usize).copied();
                let dst_ty = self.arena.types.get(node_idx).copied();
                let width = resolve_cast_width_bits(&self.module.types, src_ty, dst_ty, node.b);
                match width {
                    1 => self.ops.extend([
                        WasmOp::I64Const(63),
                        WasmOp::I64Binop(OpCode::Shl),
                        WasmOp::I64Const(63),
                        WasmOp::I64Binop(OpCode::ShrS),
                    ]),
                    8 => self.ops.push(WasmOp::I64Extend8S),
                    16 => self.ops.push(WasmOp::I64Extend16S),
                    32 => self.ops.push(WasmOp::I64Extend32S),
                    _ => {}
                }
                true
            }
            OpCode::ZExt | OpCode::Trunc => {
                self.load_op(node_idx, node.a)?;
                let dst_ty = self.arena.types.get(node_idx).copied();
                let src_ty = if op == OpCode::ZExt {
                    self.arena.types.get(node.a as usize).copied()
                } else {
                    None
                };
                let width = resolve_cast_width_bits(&self.module.types, dst_ty, src_ty, node.b);
                match width {
                    1 => self
                        .ops
                        .extend([WasmOp::I64Const(0x1), WasmOp::I64Binop(OpCode::BitAnd)]),
                    8 => self
                        .ops
                        .extend([WasmOp::I64Const(0xFF), WasmOp::I64Binop(OpCode::BitAnd)]),
                    16 => self
                        .ops
                        .extend([WasmOp::I64Const(0xFFFF), WasmOp::I64Binop(OpCode::BitAnd)]),
                    32 => self.ops.extend([
                        WasmOp::I64Const(0xFFFF_FFFF),
                        WasmOp::I64Binop(OpCode::BitAnd),
                    ]),
                    _ => {}
                }
                true
            }
            OpCode::Store => {
                let target_idx = self.check_node(node_idx, node.a)?;
                let is_stack_slot = self.arena.nodes.get(target_idx).and_then(|n| n.opcode())
                    == Some(OpCode::StackSlot);
                if is_stack_slot {
                    self.load_op(node_idx, node.b)?;
                    self.ops.push(WasmOp::LocalSet(self.node_local(target_idx)));
                } else {
                    self.load_op(node_idx, node.a)?;
                    self.ops.push(WasmOp::I32WrapI64);
                    self.load_op(node_idx, node.b)?;
                    self.ops.push(WasmOp::I64Store {
                        offset: 0,
                        align: 3,
                    });
                }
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
                    .ok_or(WasmEmitError::InvalidExtSlice {
                        fn_def_id,
                        offset: node.b,
                        len: node.c,
                    })?;
                for pair in slice[1..].as_chunks::<2>().0 {
                    self.load_op(node_idx, node.a)?;
                    self.ops.extend([
                        WasmOp::I64Const(i64::from(pair[0])),
                        WasmOp::I64Cmp(CmpPred::Eq),
                        WasmOp::IfVoid,
                    ]);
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
                self.ops.extend([
                    WasmOp::I32Eqz,
                    WasmOp::IfVoid,
                    WasmOp::Unreachable,
                    WasmOp::End,
                ]);
                false
            }
            OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                self.ops.push(WasmOp::Unreachable);
                false
            }
            // Explicitly rejected opcodes (exhaustive 101/101 MECE — zero catchall):
            OpCode::ConstFloat
            | OpCode::FAdd
            | OpCode::FSub
            | OpCode::FMul
            | OpCode::FDiv
            | OpCode::FNeg
            | OpCode::FRem
            | OpCode::FCmp
            | OpCode::IntToFloat
            | OpCode::FloatToInt
            | OpCode::CallIndirect
            | OpCode::BorrowShared
            | OpCode::BorrowMut
            | OpCode::DropReuse
            | OpCode::ReuseConstruct
            | OpCode::CowCheck
            | OpCode::MemCopy
            | OpCode::EffPerform
            | OpCode::EffHandle
            | OpCode::EffResume
            | OpCode::EvidenceGet
            | OpCode::EvidencePush
            | OpCode::EvidencePop
            | OpCode::ClosureNew
            | OpCode::ClosureEnv
            | OpCode::EpochBarrier
            | OpCode::CtDeclassify
            | OpCode::VecSplat
            | OpCode::VecLoad
            | OpCode::VecStore
            | OpCode::VecBinOp
            | OpCode::VecReduce
            | OpCode::VecShuffle => {
                return Err(WasmEmitError::UnsupportedOpCode {
                    fn_def_id,
                    node_idx,
                    opcode: op.name(),
                });
            }
        };
        if store_dst {
            self.ops.push(WasmOp::LocalSet(dst));
        }
        Ok(())
    }

    fn lower_call(
        &mut self,
        node_idx: usize,
        dst: u32,
        is_tail: bool,
    ) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let fn_def_id = self.arena.fn_def_id;
        let callee_id = u64::from(node.a);

        let Some(callee_meta) = self.fn_meta_by_id.get(&callee_id) else {
            if let Some(sig) = self.module.find_sig_by_id(callee_id) {
                if BuiltinIntrinsic::from_name(&sig.name) == Some(BuiltinIntrinsic::Trap) {
                    self.ops.push(WasmOp::Unreachable);
                } else {
                    self.ops
                        .extend([WasmOp::I64Const(0), WasmOp::LocalSet(dst)]);
                }
                return Ok(());
            }
            return Err(WasmEmitError::UnresolvedCallee {
                fn_def_id,
                callee_id,
            });
        };

        let expected = callee_meta.param_count as usize;
        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self
                .arena
                .ext_slice(node.b, node.c)
                .ok_or(WasmEmitError::InvalidExtSlice {
                    fn_def_id,
                    offset: node.b,
                    len: node.c,
                })?
                .to_vec(),
            _ => [node.b, node.c]
                .into_iter()
                .take(expected)
                .filter(|&id| id != NodeId::NONE.raw())
                .collect(),
        };
        if args.len() != expected {
            return Err(WasmEmitError::CallArityMismatch {
                fn_def_id,
                callee_id,
                expected,
                got: args.len(),
            });
        }

        for arg_id in args {
            self.load_op(node_idx, arg_id)?;
        }
        self.ops
            .extend([WasmOp::Call(callee_meta.func_idx), WasmOp::LocalSet(dst)]);
        if is_tail {
            self.ops.extend([WasmOp::LocalGet(dst), WasmOp::Return]);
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
    let node_count =
        u32::try_from(arena.nodes.len()).map_err(|_| val_err("node count exceeds u32"))?;
    let use_dispatch = needs_cfg_dispatch(arena);
    let uses_alloc = arena.nodes.iter().any(|n| {
        matches!(
            n.opcode(),
            Some(
                OpCode::StructNew
                    | OpCode::TupleNew
                    | OpCode::EnumNew
                    | OpCode::ArrayNew
                    | OpCode::SliceNew
                    | OpCode::Alloc
                    | OpCode::ConstSym
            )
        )
    });
    let pc_local = use_dispatch.then_some(param_count + node_count);
    let alloc_local = uses_alloc.then_some(param_count + node_count + u32::from(use_dispatch));

    let mut store_targets = vec![false; arena.nodes.len()];
    for node in &arena.nodes {
        if node.opcode() == Some(OpCode::Store)
            && arena.nodes.get(node.a as usize).and_then(|n| n.opcode()) == Some(OpCode::StackSlot)
            && let Some(slot) = store_targets.get_mut(node.a as usize)
        {
            *slot = true;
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
            Some(span) => (
                span.node_start as usize..(span.node_start + span.node_len) as usize,
                Some(0),
            ),
        };
        for node_idx in range {
            ctx.lower_node(node_idx, cur_blk, 0)?;
        }
    } else {
        let block_count = arena.block_spans.len();
        ctx.ops.push(WasmOp::LoopVoid);
        ctx.ops
            .extend(std::iter::repeat_n(WasmOp::BlockVoid, block_count));
        ctx.ops.push(WasmOp::LocalGet(
            pc_local.expect("dispatch loop requires $pc local"),
        ));
        ctx.ops.push(WasmOp::BrTable(
            (0..block_count as u32).collect(),
            (block_count - 1) as u32,
        ));

        for (blk_idx, span) in arena.block_spans.iter().enumerate() {
            ctx.ops.push(WasmOp::End);
            let depth = (block_count - 1 - blk_idx) as u32;
            let (start, end) = (
                span.node_start as usize,
                (span.node_start + span.node_len) as usize,
            );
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
                    ctx.ops.extend([WasmOp::I64Const(0), WasmOp::Return]);
                }
            }
        }
        ctx.ops.push(WasmOp::End);
    }

    ctx.ops.extend([WasmOp::I64Const(0), WasmOp::End]);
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
                    if instrs.get(i + 1) == Some(&WasmOp::LocalGet(idx)) {
                        if reads > 1 {
                            next.push(WasmOp::LocalTee(idx));
                        }
                        changed = true;
                        i += 2;
                    } else if reads == 0 {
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
                    } else {
                        next.push(WasmOp::LocalSet(idx));
                        i += 1;
                    }
                }
                WasmOp::LocalTee(idx) if get_counts.get(&idx).copied().unwrap_or(0) == 0 => {
                    changed = true;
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
        let &b = self
            .bytes
            .get(self.pos)
            .ok_or_else(|| val_err(format!("truncated {what}")))?;
        self.pos += 1;
        Ok(b)
    }

    fn take(&mut self, len: usize, what: &str) -> Result<&'a [u8], WasmEmitError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| val_err(format!("{what} length overflow")))?;
        let slice = self
            .bytes
            .get(self.pos..end)
            .ok_or_else(|| val_err(format!("truncated {what}")))?;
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
        if !matches!(vt, VALTYPE_I32 | VALTYPE_I64 | VALTYPE_F32 | VALTYPE_F64) {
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
            0xFE => {
                return Err(val_err(
                    "forbidden non-deterministic atomic opcode prefix 0xFE",
                ));
            }
            0x00 | 0x01 | 0x05 | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 => {}
            OP_END => {
                depth -= 1;
                if depth < 0 {
                    return Err(val_err("unmatched 0x0B (end) in function body"));
                }
            }
            0x02..=0x04 => {
                c.leb64()?;
                depth += 1;
            }
            0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x3F..=0x42 => {
                c.leb64()?;
            }
            0x0E => {
                let count = c.leb64()?;
                for _ in 0..=count {
                    c.leb64()?;
                }
            }
            0x11 | 0x28..=0x3E => {
                c.leb64()?;
                c.leb64()?;
            }
            0x43 => {
                c.take(4, "f32.const immediate")?;
            }
            0x44 => {
                c.take(8, "f64.const immediate")?;
            }
            op => {
                return Err(val_err(format!(
                    "unknown or unsupported Wasm opcode {op:#04x}"
                )));
            }
        }
    }
    if depth != 0 {
        return Err(val_err(format!(
            "unbalanced structured control flow (remaining depth={depth})"
        )));
    }
    Ok(())
}

/// Structurally validates a WebAssembly 1.0 binary module, checking magic, version,
/// section ordering and boundaries, type/function/export/code payloads, control-flow
/// nesting balance, and absence of non-deterministic atomic opcodes.
///
/// # Errors
///
/// Returns [`WasmEmitError::ValidationFailed`] if the binary header, sections, payloads,
/// or structured control-flow invariants are violated.
pub fn validate_wasm_binary(bytes: &[u8]) -> Result<WasmModuleInfo, WasmEmitError> {
    if bytes.len() < 8 {
        return Err(val_err("binary shorter than 8-byte Wasm header"));
    }
    if bytes[0..4] != WASM_MAGIC {
        return Err(val_err("invalid Wasm magic header (expected \\0asm)"));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != WASM_VERSION {
        return Err(val_err(format!(
            "unsupported Wasm version {version} (expected {WASM_VERSION})"
        )));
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
                return Err(val_err(format!(
                    "section id {sec_id} out of ascending order after {last_sec}"
                )));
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
            return Err(val_err(format!(
                "expected functype tag 0x60, got {tag:#04x}"
            )));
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
            return Err(val_err(format!(
                "function type index {idx} out of bounds (type_count={type_count})"
            )));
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
///
/// # Errors
///
/// Returns an error string if `wasmparser::validate` rejects `bytes`.
#[cfg(feature = "wasm-wheels")]
pub fn validate_wasm_with_wasmparser(bytes: &[u8]) -> Result<(), String> {
    wasmparser::validate(bytes)
        .map(|_| ())
        .map_err(|err| format!("wasmparser validation failed: {err}"))
}

#[cfg(feature = "wasm-wheels")]
fn encode_single_fn_wasm_module(
    params: &[wasm_encoder::ValType],
    export_name: &str,
    instr: &wasm_encoder::Instruction<'_>,
    label: &str,
) -> Vec<u8> {
    use wasm_encoder::{
        CodeSection, ExportKind, ExportSection, Function, FunctionSection, Instruction, Module,
        TypeSection, ValType,
    };

    let mut types = TypeSection::new();
    types.ty().function(params.iter().copied(), [ValType::I64]);
    let mut functions = FunctionSection::new();
    functions.function(0);
    let mut exports = ExportSection::new();
    exports.export(export_name, ExportKind::Func, 0);
    let mut func = Function::new(std::iter::empty::<(u32, ValType)>());
    func.instruction(instr).instruction(&Instruction::End);
    let mut codes = CodeSection::new();
    codes.function(&func);

    let mut module = Module::new();
    module
        .section(&types)
        .section(&functions)
        .section(&exports)
        .section(&codes);
    let bytes = module.finish();
    wasmparser::validate(&bytes)
        .unwrap_or_else(|e| panic!("wasm_encoder {label} must pass wasmparser::validate: {e}"));
    bytes
}

/// Emits a minimal WebAssembly 1.0 `i64 -> i64` identity module using the Bytecode Alliance
/// `wasm-encoder` crate and validates it with `wasmparser::validate`.
#[cfg(feature = "wasm-wheels")]
pub fn emit_i64_identity_module_with_wasm_encoder() -> Vec<u8> {
    encode_single_fn_wasm_module(
        &[wasm_encoder::ValType::I64],
        "identity",
        &wasm_encoder::Instruction::LocalGet(0),
        "i64 identity module",
    )
}

/// Emits a minimal WebAssembly 1.0 `() -> i64` constant-returning module using the Bytecode
/// Alliance `wasm-encoder` crate and validates it with `wasmparser::validate`.
#[cfg(feature = "wasm-wheels")]
pub fn encode_minimal_wasm_module(export_name: &str, const_ret: i64) -> Vec<u8> {
    encode_single_fn_wasm_module(
        &[],
        export_name,
        &wasm_encoder::Instruction::I64Const(const_ret),
        "minimal module",
    )
}

#[cfg(test)]
#[path = "wasm_emit_inline_tests.rs"]
mod inline_tests;
