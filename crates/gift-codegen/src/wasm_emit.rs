//! Real, zero-dependency, deterministic WebAssembly 1.0 (`.wasm`) binary compiler
//! from [`gift_ir::module::UpqModule`].
//!
//! Emits standard WebAssembly 1.0 binary modules (`\0asm` v1) containing:
//! - Section 1 (Type): deduplicated `(i64*) -> i64` function signatures.
//! - Section 3 (Function): per-function type indices.
//! - Section 7 (Export): exports `main` and all named module functions.
//! - Section 10 (Code): `i64` SSA locals, deterministic Relooper/block-dispatch
//!   state-machine control flow (`$pc` + `loop` + nested `block` + `br_table`/`br_if`)
//!   for arbitrary `Jump`/`Branch`/`Switch`/`Phi` CFGs, and native `i64` Wasm opcodes.
//!
//! Enforces the Gift `< 16 KiB` deterministic Wasm client budget
//! ([`WASM_CLIENT_BUDGET_BYTES`]) and provides a structural binary validator
//! ([`validate_wasm_binary`]).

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

// --- Section IDs ---
const SEC_CUSTOM: u8 = 0;
const SEC_TYPE: u8 = 1;
const SEC_FUNCTION: u8 = 3;
const SEC_EXPORT: u8 = 7;
const SEC_CODE: u8 = 10;

// --- Value & signature encoding tags ---
const FUNC_TYPE_TAG: u8 = 0x60;
const BLOCKTYPE_VOID: u8 = 0x40;
const VALTYPE_I32: u8 = 0x7F;
const VALTYPE_I64: u8 = 0x7E;
const VALTYPE_F32: u8 = 0x7D;
const VALTYPE_F64: u8 = 0x7C;
const EXPORT_KIND_FUNC: u8 = 0x00;

// --- Wasm 1.0 control & variable opcodes ---
const OP_UNREACHABLE: u8 = 0x00;
const OP_BLOCK: u8 = 0x02;
const OP_LOOP: u8 = 0x03;
const OP_IF: u8 = 0x04;
const OP_ELSE: u8 = 0x05;
const OP_END: u8 = 0x0B;
const OP_BR: u8 = 0x0C;
const OP_BR_IF: u8 = 0x0D;
const OP_BR_TABLE: u8 = 0x0E;
const OP_RETURN: u8 = 0x0F;
const OP_CALL: u8 = 0x10;
const OP_SELECT: u8 = 0x1B;
const OP_LOCAL_GET: u8 = 0x20;
const OP_LOCAL_SET: u8 = 0x21;

// --- Wasm 1.0 numeric opcodes ---
const OP_I32_CONST: u8 = 0x41;
const OP_I64_CONST: u8 = 0x42;

const OP_I64_EQ: u8 = 0x51;
const OP_I64_NE: u8 = 0x52;
const OP_I64_LT_S: u8 = 0x53;
const OP_I64_LT_U: u8 = 0x54;
const OP_I64_GT_S: u8 = 0x55;
const OP_I64_GT_U: u8 = 0x56;
const OP_I64_LE_S: u8 = 0x57;
const OP_I64_LE_U: u8 = 0x58;
const OP_I64_GE_S: u8 = 0x59;
const OP_I64_GE_U: u8 = 0x5A;

const OP_I64_ADD: u8 = 0x7C;
const OP_I64_SUB: u8 = 0x7D;
const OP_I64_MUL: u8 = 0x7E;
const OP_I64_DIV_S: u8 = 0x7F;
const OP_I64_DIV_U: u8 = 0x80;
const OP_I64_REM_S: u8 = 0x81;
const OP_I64_REM_U: u8 = 0x82;
const OP_I64_AND: u8 = 0x83;
const OP_I64_OR: u8 = 0x84;
const OP_I64_XOR: u8 = 0x85;
const OP_I64_SHL: u8 = 0x86;
const OP_I64_SHR_S: u8 = 0x87;
const OP_I64_SHR_U: u8 = 0x88;

const OP_I64_EXTEND_I32_U: u8 = 0xAD;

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
    /// Emitted `.wasm` binary meets or exceeds [`WASM_CLIENT_BUDGET_BYTES`].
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
            Self::InvalidArena { fn_def_id } => {
                write!(
                    f,
                    "UpqFunctionArena fn_def_id={fn_def_id} failed structural validation"
                )
            }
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
pub fn encode_sleb128_i32(mut val: i32, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let sign_bit = (byte & 0x40) != 0;
        let done = (val == 0 && !sign_bit) || (val == -1 && sign_bit);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

/// Encodes a signed 64-bit integer as canonical SLEB128 into `out`.
pub fn encode_sleb128_i64(mut val: i64, out: &mut Vec<u8>) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let sign_bit = (byte & 0x40) != 0;
        let done = (val == 0 && !sign_bit) || (val == -1 && sign_bit);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

fn push_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_uleb128(
        u32::try_from(payload.len()).expect("Wasm section payload exceeds u32"),
        out,
    );
    out.extend_from_slice(payload);
}

#[derive(Debug, Clone)]
struct CompiledFnMeta {
    func_idx: u32,
    param_count: u32,
    type_idx: u32,
    export_name: Option<String>,
}

/// Compiles an [`UpqModule`] into a deterministic, self-validated WebAssembly 1.0
/// (`.wasm`) binary enforcing the `< 16 KiB` client budget ([`WASM_CLIENT_BUDGET_BYTES`]).
pub fn compile_module_wasm32(module: &UpqModule) -> Result<Vec<u8>, WasmEmitError> {
    if module.functions.is_empty() {
        return Err(WasmEmitError::EmptyModule);
    }

    // 1. Validate arenas, deduplicate function signatures, and assign deterministic indices.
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
        let func_idx = u32::try_from(idx).map_err(|_| {
            WasmEmitError::ValidationFailed(String::from("function count exceeds u32"))
        })?;
        let param_count = resolve_param_count(module, arena);
        let type_idx = if let Some(&existing) = type_by_arity.get(&param_count) {
            existing
        } else {
            let new_idx = u32::try_from(type_arities.len()).map_err(|_| {
                WasmEmitError::ValidationFailed(String::from("type count exceeds u32"))
            })?;
            type_by_arity.insert(param_count, new_idx);
            type_arities.push(param_count);
            new_idx
        };

        let raw_name = module
            .find_sig_by_id(arena.fn_def_id)
            .map(|sig| sig.name.clone())
            .or_else(|| {
                if module.entry_fn_id == Some(arena.fn_def_id) {
                    Some(String::from("main"))
                } else {
                    None
                }
            });

        let export_name = raw_name.filter(|name| {
            !name.is_empty()
                && (!name.starts_with("__") || module.entry_fn_id == Some(arena.fn_def_id))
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

    // 2. Emit Wasm 1.0 header.
    let mut out = Vec::new();
    out.extend_from_slice(&WASM_MAGIC);
    out.extend_from_slice(&WASM_VERSION.to_le_bytes());

    // 3. Section 1: Type section — each signature is (param i64 * arity) -> (result i64).
    let mut type_sec = Vec::new();
    encode_uleb128(type_arities.len() as u32, &mut type_sec);
    for &arity in &type_arities {
        type_sec.push(FUNC_TYPE_TAG);
        encode_uleb128(arity, &mut type_sec);
        type_sec.extend(std::iter::repeat_n(VALTYPE_I64, arity as usize));
        type_sec.push(0x01); // 1 result
        type_sec.push(VALTYPE_I64);
    }
    push_section(SEC_TYPE, &type_sec, &mut out);

    // 4. Section 3: Function section — maps each function to its type index.
    let mut func_sec = Vec::new();
    encode_uleb128(fn_metas.len() as u32, &mut func_sec);
    for meta in &fn_metas {
        encode_uleb128(meta.type_idx, &mut func_sec);
    }
    push_section(SEC_FUNCTION, &func_sec, &mut out);

    // 5. Section 7: Export section — exports `main` and all named functions.
    let mut exports: Vec<(&str, u32)> = Vec::new();
    for meta in &fn_metas {
        if let Some(ref name) = meta.export_name {
            exports.push((name.as_str(), meta.func_idx));
        }
    }
    if !exports.is_empty() {
        let mut export_sec = Vec::new();
        encode_uleb128(exports.len() as u32, &mut export_sec);
        for (name, func_idx) in exports {
            encode_uleb128(name.len() as u32, &mut export_sec);
            export_sec.extend_from_slice(name.as_bytes());
            export_sec.push(EXPORT_KIND_FUNC);
            encode_uleb128(func_idx, &mut export_sec);
        }
        push_section(SEC_EXPORT, &export_sec, &mut out);
    }

    // 6. Section 10: Code section — compile each function body.
    let mut code_sec = Vec::new();
    encode_uleb128(module.functions.len() as u32, &mut code_sec);
    for (arena, meta) in module.functions.iter().zip(&fn_metas) {
        let body = compile_function_body(module, arena, meta.param_count, &fn_meta_by_id)?;
        encode_uleb128(body.len() as u32, &mut code_sec);
        code_sec.extend_from_slice(&body);
    }
    push_section(SEC_CODE, &code_sec, &mut out);

    // 7. Enforce the Gift < 16 KiB deterministic Wasm client budget.
    if out.len() >= WASM_CLIENT_BUDGET_BYTES {
        return Err(WasmEmitError::ClientBudgetExceeded {
            actual_bytes: out.len(),
            budget_bytes: WASM_CLIENT_BUDGET_BYTES,
        });
    }

    // 8. Self-validate emitted binary before returning.
    validate_wasm_binary(&out)?;
    Ok(out)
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

fn needs_cfg_dispatch(arena: &UpqFunctionArena) -> bool {
    if arena.block_spans.is_empty() {
        return false;
    }
    if arena.block_spans.len() > 1 {
        return true;
    }
    arena
        .nodes
        .iter()
        .any(|n| matches!(n.opcode(), Some(OpCode::Jump | OpCode::Branch | OpCode::Switch)))
}

struct FuncLoweringCtx<'a> {
    module: &'a UpqModule,
    arena: &'a UpqFunctionArena,
    param_count: u32,
    pc_local: Option<u32>,
    fn_meta_by_id: &'a BTreeMap<u64, CompiledFnMeta>,
    ops: Vec<u8>,
}

impl<'a> FuncLoweringCtx<'a> {
    fn new(
        module: &'a UpqModule,
        arena: &'a UpqFunctionArena,
        param_count: u32,
        pc_local: Option<u32>,
        fn_meta_by_id: &'a BTreeMap<u64, CompiledFnMeta>,
    ) -> Self {
        Self {
            module,
            arena,
            param_count,
            pc_local,
            fn_meta_by_id,
            ops: Vec::new(),
        }
    }

    fn node_local(&self, node_idx: usize) -> u32 {
        self.param_count + (node_idx as u32)
    }

    fn emit_local_get(&mut self, local_idx: u32) {
        self.ops.push(OP_LOCAL_GET);
        encode_uleb128(local_idx, &mut self.ops);
    }

    fn emit_local_set(&mut self, local_idx: u32) {
        self.ops.push(OP_LOCAL_SET);
        encode_uleb128(local_idx, &mut self.ops);
    }

    fn emit_i32_const(&mut self, val: i32) {
        self.ops.push(OP_I32_CONST);
        encode_sleb128_i32(val, &mut self.ops);
    }

    fn emit_i64_const(&mut self, val: i64) {
        self.ops.push(OP_I64_CONST);
        encode_sleb128_i64(val, &mut self.ops);
    }

    fn emit_br(&mut self, depth: u32) {
        self.ops.push(OP_BR);
        encode_uleb128(depth, &mut self.ops);
    }

    fn emit_br_if(&mut self, depth: u32) {
        self.ops.push(OP_BR_IF);
        encode_uleb128(depth, &mut self.ops);
    }

    fn emit_load_operand(&mut self, node_idx: usize, operand: u32) -> Result<(), WasmEmitError> {
        let idx = operand as usize;
        if idx >= self.arena.nodes.len() {
            return Err(WasmEmitError::OperandOutOfBounds {
                fn_def_id: self.arena.fn_def_id,
                node_idx,
                operand,
                node_count: self.arena.nodes.len(),
            });
        }
        self.emit_local_get(self.node_local(idx));
        Ok(())
    }

    /// Emits simultaneous parallel-copy phi assignments along edge `from_block -> target_block`
    /// using the Wasm operand stack (push all sources, pop all destinations in reverse).
    fn emit_phi_copies_for_edge(
        &mut self,
        from_block: u32,
        target_block: usize,
    ) -> Result<(), WasmEmitError> {
        let Some(span) = self.arena.block_spans.get(target_block) else {
            return Ok(());
        };
        let start = span.node_start as usize;
        let end = start + (span.node_len as usize);
        let mut copies: Vec<(u32, u32)> = Vec::new();

        for node_idx in start..end {
            let node = self.arena.nodes[node_idx];
            if node.opcode() != Some(OpCode::Phi) {
                break;
            }
            if matches!(node.meta_decoded().operand_enc(), OperandEnc::ExtSlice)
                && let Some(pairs) = self.arena.ext_slice(node.a, node.b)
            {
                for chunk in pairs.as_chunks::<2>().0 {
                    if chunk[0] == from_block {
                        let src_idx = chunk[1] as usize;
                        if src_idx >= self.arena.nodes.len() {
                            return Err(WasmEmitError::OperandOutOfBounds {
                                fn_def_id: self.arena.fn_def_id,
                                node_idx,
                                operand: chunk[1],
                                node_count: self.arena.nodes.len(),
                            });
                        }
                        copies.push((self.node_local(src_idx), self.node_local(node_idx)));
                    }
                }
            }
        }

        for &(src_local, _) in &copies {
            self.emit_local_get(src_local);
        }
        for &(_, dst_local) in copies.iter().rev() {
            self.emit_local_set(dst_local);
        }
        Ok(())
    }

    fn block_has_phi(&self, block_idx: usize) -> bool {
        let Some(span) = self.arena.block_spans.get(block_idx) else {
            return false;
        };
        if span.node_len == 0 {
            return false;
        }
        self.arena
            .nodes
            .get(span.node_start as usize)
            .is_some_and(|n| n.opcode() == Some(OpCode::Phi))
    }

    fn emit_transition(
        &mut self,
        from_block: u32,
        target_block: usize,
        loop_depth: u32,
    ) -> Result<(), WasmEmitError> {
        let block_count = self.arena.block_spans.len();
        if target_block >= block_count {
            return Err(WasmEmitError::BlockOutOfBounds {
                fn_def_id: self.arena.fn_def_id,
                block_idx: target_block,
                block_count,
            });
        }
        self.emit_phi_copies_for_edge(from_block, target_block)?;
        let pc_local = self.pc_local.expect("dispatch loop requires $pc local");
        self.emit_i32_const(target_block as i32);
        self.emit_local_set(pc_local);
        self.emit_br(loop_depth);
        Ok(())
    }

    fn lower_node(
        &mut self,
        node_idx: usize,
        cur_block: Option<u32>,
        loop_depth: u32,
    ) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let op = node.opcode().ok_or(WasmEmitError::InvalidOpCode {
            fn_def_id: self.arena.fn_def_id,
            node_idx,
            raw_op: node.op,
        })?;
        let dst_local = self.node_local(node_idx);

        match op {
            OpCode::Nop
            | OpCode::Phi
            | OpCode::Assume
            | OpCode::ProofWitness
            | OpCode::GhostEval
            | OpCode::CostTick
            | OpCode::PotentialShift
            | OpCode::EndLoan
            | OpCode::Drop
            | OpCode::Fence => {}

            OpCode::ConstUnit | OpCode::ZeroInit | OpCode::StackSlot => {
                self.emit_i64_const(0);
                self.emit_local_set(dst_local);
            }

            OpCode::Param => {
                self.emit_local_get(node.a);
                self.emit_local_set(dst_local);
            }

            OpCode::ConstInt => {
                let val = node.imm64().unwrap_or_else(|| u64::from(node.a)) as i64;
                self.emit_i64_const(val);
                self.emit_local_set(dst_local);
            }

            OpCode::ConstBool => {
                self.emit_i64_const(i64::from(node.a != 0));
                self.emit_local_set(dst_local);
            }

            OpCode::INeg => {
                self.emit_i64_const(0);
                self.emit_load_operand(node_idx, node.a)?;
                self.ops.push(OP_I64_SUB);
                self.emit_local_set(dst_local);
            }

            OpCode::BitNot => {
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_i64_const(-1);
                self.ops.push(OP_I64_XOR);
                self.emit_local_set(dst_local);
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
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_load_operand(node_idx, node.b)?;
                let wasm_op = match op {
                    OpCode::IAdd => OP_I64_ADD,
                    OpCode::ISub => OP_I64_SUB,
                    OpCode::IMul => OP_I64_MUL,
                    OpCode::IDivS => OP_I64_DIV_S,
                    OpCode::IDivU => OP_I64_DIV_U,
                    OpCode::IRemS => OP_I64_REM_S,
                    OpCode::IRemU => OP_I64_REM_U,
                    OpCode::BitAnd => OP_I64_AND,
                    OpCode::BitOr => OP_I64_OR,
                    OpCode::BitXor => OP_I64_XOR,
                    OpCode::Shl => OP_I64_SHL,
                    OpCode::ShrS => OP_I64_SHR_S,
                    OpCode::ShrU => OP_I64_SHR_U,
                    _ => unreachable!(),
                };
                self.ops.push(wasm_op);
                self.emit_local_set(dst_local);
            }

            OpCode::ICmp => {
                let pred = CmpPred::from_u32(node.c).ok_or(WasmEmitError::InvalidCmpPred {
                    fn_def_id: self.arena.fn_def_id,
                    node_idx,
                    raw_pred: node.c,
                })?;
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_load_operand(node_idx, node.b)?;
                let cmp_op = match pred {
                    CmpPred::Eq => OP_I64_EQ,
                    CmpPred::Ne => OP_I64_NE,
                    CmpPred::LtS => OP_I64_LT_S,
                    CmpPred::LeS => OP_I64_LE_S,
                    CmpPred::GtS => OP_I64_GT_S,
                    CmpPred::GeS => OP_I64_GE_S,
                    CmpPred::LtU => OP_I64_LT_U,
                    CmpPred::LeU => OP_I64_LE_U,
                    CmpPred::GtU => OP_I64_GT_U,
                    CmpPred::GeU => OP_I64_GE_U,
                };
                self.ops.push(cmp_op);
                self.ops.push(OP_I64_EXTEND_I32_U);
                self.emit_local_set(dst_local);
            }

            OpCode::Select | OpCode::CtSelect => {
                // UPQ Select: a = cond, b = true_val, c = false_val.
                // Wasm select pops [val1, val2, cond_i32] and yields val1 if cond_i32 != 0.
                self.emit_load_operand(node_idx, node.b)?;
                self.emit_load_operand(node_idx, node.c)?;
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_i64_const(0);
                self.ops.push(OP_I64_NE);
                self.ops.push(OP_SELECT);
                self.emit_local_set(dst_local);
            }

            OpCode::Load
            | OpCode::SExt
            | OpCode::ZExt
            | OpCode::Trunc
            | OpCode::BitCast
            | OpCode::Dup => {
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_local_set(dst_local);
            }

            OpCode::Store => {
                let target_idx = node.a as usize;
                if target_idx >= self.arena.nodes.len() {
                    return Err(WasmEmitError::OperandOutOfBounds {
                        fn_def_id: self.arena.fn_def_id,
                        node_idx,
                        operand: node.a,
                        node_count: self.arena.nodes.len(),
                    });
                }
                self.emit_load_operand(node_idx, node.b)?;
                self.emit_local_set(self.node_local(target_idx));
            }

            OpCode::Jump => {
                let from_block = cur_block.unwrap_or(0);
                let target_idx = node.a as usize;
                self.emit_transition(from_block, target_idx, loop_depth)?;
            }

            OpCode::Branch => {
                let from_block = cur_block.unwrap_or(0);
                let then_idx = node.b as usize;
                let else_idx = node.c as usize;
                let block_count = self.arena.block_spans.len();
                if then_idx >= block_count {
                    return Err(WasmEmitError::BlockOutOfBounds {
                        fn_def_id: self.arena.fn_def_id,
                        block_idx: then_idx,
                        block_count,
                    });
                }
                if else_idx >= block_count {
                    return Err(WasmEmitError::BlockOutOfBounds {
                        fn_def_id: self.arena.fn_def_id,
                        block_idx: else_idx,
                        block_count,
                    });
                }

                let pc_local = self.pc_local.expect("Branch requires dispatch loop");
                if !self.block_has_phi(then_idx) && !self.block_has_phi(else_idx) {
                    // Compact fast path using `br_if` directly to the dispatch loop.
                    self.emit_i32_const(then_idx as i32);
                    self.emit_local_set(pc_local);
                    self.emit_load_operand(node_idx, node.a)?;
                    self.emit_i64_const(0);
                    self.ops.push(OP_I64_NE);
                    self.emit_br_if(loop_depth);
                    self.emit_i32_const(else_idx as i32);
                    self.emit_local_set(pc_local);
                    self.emit_br(loop_depth);
                } else {
                    // Edge-specific parallel phi copy path using structured `if / else / end`.
                    self.emit_load_operand(node_idx, node.a)?;
                    self.emit_i64_const(0);
                    self.ops.push(OP_I64_NE);
                    self.ops.push(OP_IF);
                    self.ops.push(BLOCKTYPE_VOID);
                    self.emit_transition(from_block, then_idx, loop_depth + 1)?;
                    self.ops.push(OP_ELSE);
                    self.emit_transition(from_block, else_idx, loop_depth + 1)?;
                    self.ops.push(OP_END);
                }
            }

            OpCode::Switch => {
                let from_block = cur_block.unwrap_or(0);
                let slice = self
                    .arena
                    .ext_slice(node.b, node.c)
                    .ok_or(WasmEmitError::InvalidExtSlice {
                        fn_def_id: self.arena.fn_def_id,
                        offset: node.b,
                        len: node.c,
                    })?;
                if slice.is_empty() {
                    return Err(WasmEmitError::InvalidExtSlice {
                        fn_def_id: self.arena.fn_def_id,
                        offset: node.b,
                        len: node.c,
                    });
                }
                let default_blk = slice[0] as usize;
                for pair in slice[1..].as_chunks::<2>().0 {
                    let case_val = i64::from(pair[0]);
                    let case_blk = pair[1] as usize;
                    self.emit_load_operand(node_idx, node.a)?;
                    self.emit_i64_const(case_val);
                    self.ops.push(OP_I64_EQ);
                    self.ops.push(OP_IF);
                    self.ops.push(BLOCKTYPE_VOID);
                    self.emit_transition(from_block, case_blk, loop_depth + 1)?;
                    self.ops.push(OP_END);
                }
                self.emit_transition(from_block, default_blk, loop_depth)?;
            }

            OpCode::Call | OpCode::TailCall => {
                self.lower_call(node_idx, dst_local, op == OpCode::TailCall)?;
            }

            OpCode::Return => {
                if node.a == NodeId::NONE.raw() {
                    self.emit_i64_const(0);
                } else {
                    self.emit_load_operand(node_idx, node.a)?;
                }
                self.ops.push(OP_RETURN);
            }

            OpCode::Assert => {
                self.ops.push(OP_BLOCK);
                self.ops.push(BLOCKTYPE_VOID);
                self.emit_load_operand(node_idx, node.a)?;
                self.emit_i64_const(0);
                self.ops.push(OP_I64_NE);
                self.emit_br_if(0);
                self.ops.push(OP_UNREACHABLE);
                self.ops.push(OP_END);
            }

            OpCode::Trap | OpCode::Unreachable | OpCode::EffAbort => {
                self.ops.push(OP_UNREACHABLE);
            }

            other => {
                return Err(WasmEmitError::UnsupportedOpCode {
                    fn_def_id: self.arena.fn_def_id,
                    node_idx,
                    opcode: other.name(),
                });
            }
        }

        Ok(())
    }

    fn lower_call(
        &mut self,
        node_idx: usize,
        dst_local: u32,
        is_tail: bool,
    ) -> Result<(), WasmEmitError> {
        let node = self.arena.nodes[node_idx];
        let callee_id = u64::from(node.a);

        let Some(callee_meta) = self.fn_meta_by_id.get(&callee_id) else {
            if let Some(sig) = self.module.find_sig_by_id(callee_id) {
                if BuiltinIntrinsic::from_name(&sig.name) == Some(BuiltinIntrinsic::Trap) {
                    self.ops.push(OP_UNREACHABLE);
                    return Ok(());
                }
                // Declared host/intrinsic signature (e.g. `print_i64` / `println`): lower as zero-cost unit/0 result.
                self.emit_i64_const(0);
                self.emit_local_set(dst_local);
                return Ok(());
            }
            return Err(WasmEmitError::UnresolvedCallee {
                fn_def_id: self.arena.fn_def_id,
                callee_id,
            });
        };

        let expected = callee_meta.param_count as usize;
        let args: Vec<u32> = match node.meta_decoded().operand_enc() {
            OperandEnc::ExtSlice => self
                .arena
                .ext_slice(node.b, node.c)
                .ok_or(WasmEmitError::InvalidExtSlice {
                    fn_def_id: self.arena.fn_def_id,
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
            return Err(WasmEmitError::CallArityMismatch {
                fn_def_id: self.arena.fn_def_id,
                callee_id,
                expected,
                got: args.len(),
            });
        }

        for arg_id in args {
            self.emit_load_operand(node_idx, arg_id)?;
        }
        self.ops.push(OP_CALL);
        encode_uleb128(callee_meta.func_idx, &mut self.ops);
        self.emit_local_set(dst_local);

        if is_tail {
            self.emit_local_get(dst_local);
            self.ops.push(OP_RETURN);
        }
        Ok(())
    }
}

fn compile_function_body(
    module: &UpqModule,
    arena: &UpqFunctionArena,
    param_count: u32,
    fn_meta_by_id: &BTreeMap<u64, CompiledFnMeta>,
) -> Result<Vec<u8>, WasmEmitError> {
    let node_count = u32::try_from(arena.nodes.len()).map_err(|_| {
        WasmEmitError::ValidationFailed(String::from("node count exceeds u32"))
    })?;
    let use_dispatch = needs_cfg_dispatch(arena);
    let pc_local = if use_dispatch {
        Some(param_count + node_count)
    } else {
        None
    };

    let mut ctx = FuncLoweringCtx::new(module, arena, param_count, pc_local, fn_meta_by_id);

    if !use_dispatch {
        // Straight-line single-block (or blockless) emission.
        if arena.block_spans.is_empty() {
            for node_idx in 0..arena.nodes.len() {
                ctx.lower_node(node_idx, None, 0)?;
            }
        } else {
            let span = arena.block_spans[0];
            let start = span.node_start as usize;
            let end = start + (span.node_len as usize);
            for node_idx in start..end {
                ctx.lower_node(node_idx, Some(0), 0)?;
            }
        }
        // Defensive fallback return value for Wasm type soundness.
        ctx.emit_i64_const(0);
        ctx.ops.push(OP_END);
    } else {
        // Deterministic Relooper/block-dispatch state-machine loop:
        //   loop $dispatch
        //     block $b_{N-1}
        //       ...
        //         block $b_0
        //           local.get $pc
        //           br_table 0 1 ... (N-1) (N-1)
        //         end
        //         <block 0 body>
        //       ...
        //     end
        //     <block N-1 body>
        //   end
        //   i64.const 0
        //   end
        let block_count = arena.block_spans.len();
        ctx.ops.push(OP_LOOP);
        ctx.ops.push(BLOCKTYPE_VOID);

        for _ in 0..block_count {
            ctx.ops.push(OP_BLOCK);
            ctx.ops.push(BLOCKTYPE_VOID);
        }

        let pc = pc_local.expect("dispatch loop requires $pc local");
        ctx.emit_local_get(pc);
        ctx.ops.push(OP_BR_TABLE);
        encode_uleb128(block_count as u32, &mut ctx.ops);
        for blk_idx in 0..block_count {
            encode_uleb128(blk_idx as u32, &mut ctx.ops);
        }
        // Default branch target (last block).
        encode_uleb128((block_count - 1) as u32, &mut ctx.ops);

        for (blk_idx, span) in arena.block_spans.iter().enumerate() {
            ctx.ops.push(OP_END); // Close block `$b_{blk_idx}` — dispatch target lands here.
            let loop_depth = (block_count - 1 - blk_idx) as u32;
            let start = span.node_start as usize;
            let end = start + (span.node_len as usize);
            for node_idx in start..end {
                ctx.lower_node(node_idx, Some(blk_idx as u32), loop_depth)?;
            }
            let terminated = arena
                .nodes
                .get(end.saturating_sub(1))
                .filter(|_| span.node_len > 0)
                .and_then(|n| n.opcode())
                .is_some_and(OpCode::is_terminator);
            if !terminated {
                if blk_idx + 1 < block_count {
                    ctx.emit_transition(blk_idx as u32, blk_idx + 1, loop_depth)?;
                } else {
                    ctx.emit_i64_const(0);
                    ctx.ops.push(OP_RETURN);
                }
            }
        }

        ctx.ops.push(OP_END); // Close `loop $dispatch`.
        ctx.emit_i64_const(0); // Defensive fallback for Wasm validator.
        ctx.ops.push(OP_END); // Close function body.
    }

    // Encode local declarations header: `(node_count, i64)` + optional `(1, i32)` for `$pc`.
    let mut body = Vec::new();
    let mut local_groups: Vec<(u32, u8)> = Vec::new();
    if node_count > 0 {
        local_groups.push((node_count, VALTYPE_I64));
    }
    if pc_local.is_some() {
        local_groups.push((1, VALTYPE_I32));
    }
    encode_uleb128(local_groups.len() as u32, &mut body);
    for (count, valtype) in local_groups {
        encode_uleb128(count, &mut body);
        body.push(valtype);
    }
    body.extend_from_slice(&ctx.ops);
    Ok(body)
}

fn decode_uleb128(bytes: &[u8], pos: &mut usize) -> Result<u32, WasmEmitError> {
    let mut result: u32 = 0;
    let mut shift: u32 = 0;
    for i in 0..5 {
        let Some(&byte) = bytes.get(*pos) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated ULEB128 integer",
            )));
        };
        *pos += 1;
        if i == 4 && (byte & 0xF0) != 0 {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "ULEB128 overflows u32",
            )));
        }
        result |= u32::from(byte & 0x7F) << shift;
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
    Err(WasmEmitError::ValidationFailed(String::from(
        "overlong ULEB128 integer",
    )))
}

fn skip_leb128_64(bytes: &[u8], pos: &mut usize) -> Result<u64, WasmEmitError> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    for _ in 0..10 {
        let Some(&byte) = bytes.get(*pos) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated LEB128 immediate",
            )));
        };
        *pos += 1;
        if shift < 64 {
            result |= u64::from(byte & 0x7F) << shift;
        }
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
    Err(WasmEmitError::ValidationFailed(String::from(
        "overlong LEB128 immediate",
    )))
}

const fn is_valid_valtype(b: u8) -> bool {
    matches!(b, VALTYPE_I32 | VALTYPE_I64 | VALTYPE_F32 | VALTYPE_F64)
}

fn validate_code_expr(ops: &[u8]) -> Result<(), WasmEmitError> {
    if ops.last() != Some(&OP_END) {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "function body does not terminate with 0x0B (end)",
        )));
    }
    let mut pc = 0usize;
    let mut depth: i32 = 1; // Function body frame itself.

    while pc < ops.len() {
        let op = ops[pc];
        pc += 1;
        match op {
            0xFE => {
                return Err(WasmEmitError::ValidationFailed(String::from(
                    "forbidden non-deterministic atomic opcode prefix 0xFE",
                )));
            }
            0x00 | 0x01 | 0x05 | 0x0F | 0x1A | 0x1B => {}
            0x0B => {
                depth -= 1;
                if depth < 0 {
                    return Err(WasmEmitError::ValidationFailed(String::from(
                        "unmatched 0x0B (end) in function body",
                    )));
                }
            }
            0x02..=0x04 => {
                skip_leb128_64(ops, &mut pc)?;
                depth += 1;
            }
            0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x3F | 0x40 => {
                skip_leb128_64(ops, &mut pc)?;
            }
            0x0E => {
                let count = skip_leb128_64(ops, &mut pc)?;
                for _ in 0..=count {
                    skip_leb128_64(ops, &mut pc)?;
                }
            }
            0x11 => {
                skip_leb128_64(ops, &mut pc)?;
                skip_leb128_64(ops, &mut pc)?;
            }
            0x28..=0x3E => {
                skip_leb128_64(ops, &mut pc)?;
                skip_leb128_64(ops, &mut pc)?;
            }
            0x41 | 0x42 => {
                skip_leb128_64(ops, &mut pc)?;
            }
            0x43 => {
                if pc.checked_add(4).is_none_or(|end| end > ops.len()) {
                    return Err(WasmEmitError::ValidationFailed(String::from(
                        "truncated f32.const immediate",
                    )));
                }
                pc += 4;
            }
            0x44 => {
                if pc.checked_add(8).is_none_or(|end| end > ops.len()) {
                    return Err(WasmEmitError::ValidationFailed(String::from(
                        "truncated f64.const immediate",
                    )));
                }
                pc += 8;
            }
            0x45..=0xC4 => {}
            _ => {
                return Err(WasmEmitError::ValidationFailed(format!(
                    "unknown or unsupported Wasm opcode {op:#04x}"
                )));
            }
        }
    }

    if depth != 0 {
        return Err(WasmEmitError::ValidationFailed(format!(
            "unbalanced structured control flow (remaining depth={depth})"
        )));
    }
    Ok(())
}

/// Structurally validates a WebAssembly 1.0 binary module, checking magic, version,
/// section ordering and boundaries, type/function/export/code payloads, control-flow
/// nesting balance, and absence of non-deterministic atomic opcodes.
pub fn validate_wasm_binary(bytes: &[u8]) -> Result<WasmModuleInfo, WasmEmitError> {
    if bytes.len() < 8 {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "binary shorter than 8-byte Wasm header",
        )));
    }
    if bytes[0..4] != WASM_MAGIC {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "invalid Wasm magic header (expected \\0asm)",
        )));
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    if version != WASM_VERSION {
        return Err(WasmEmitError::ValidationFailed(format!(
            "unsupported Wasm version {version} (expected {WASM_VERSION})"
        )));
    }

    let mut pos = 8usize;
    let mut last_known_sec_id: u8 = 0;
    let mut section_ids = Vec::new();
    let mut type_count = 0u32;
    let mut function_count = 0u32;
    let mut exports = Vec::new();
    let mut code_body_count = 0u32;

    while pos < bytes.len() {
        let sec_id = bytes[pos];
        pos += 1;
        if sec_id > 12 {
            return Err(WasmEmitError::ValidationFailed(format!(
                "invalid Wasm section id {sec_id}"
            )));
        }
        if sec_id != SEC_CUSTOM {
            if sec_id <= last_known_sec_id {
                return Err(WasmEmitError::ValidationFailed(format!(
                    "section id {sec_id} out of ascending order after {last_known_sec_id}"
                )));
            }
            last_known_sec_id = sec_id;
        }
        section_ids.push(sec_id);

        let sec_len = decode_uleb128(bytes, &mut pos)? as usize;
        let Some(sec_end) = pos.checked_add(sec_len) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "section length overflow",
            )));
        };
        if sec_end > bytes.len() {
            return Err(WasmEmitError::ValidationFailed(format!(
                "section {sec_id} truncated: needs {sec_len} bytes, only {} remain",
                bytes.len() - pos
            )));
        }
        let payload = &bytes[pos..sec_end];
        pos = sec_end;

        match sec_id {
            SEC_TYPE => {
                type_count = validate_type_section(payload)?;
            }
            SEC_FUNCTION => {
                function_count = validate_function_section(payload, type_count)?;
            }
            SEC_EXPORT => {
                exports = validate_export_section(payload)?;
            }
            SEC_CODE => {
                code_body_count = validate_code_section(payload)?;
            }
            _ => {}
        }
    }

    if function_count != code_body_count {
        return Err(WasmEmitError::ValidationFailed(format!(
            "function section count ({function_count}) != code section count ({code_body_count})"
        )));
    }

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
    let mut p = 0usize;
    let count = decode_uleb128(payload, &mut p)?;
    for _ in 0..count {
        let Some(&tag) = payload.get(p) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated type entry",
            )));
        };
        if tag != FUNC_TYPE_TAG {
            return Err(WasmEmitError::ValidationFailed(format!(
                "expected functype tag 0x60, got {tag:#04x}"
            )));
        }
        p += 1;
        let param_len = decode_uleb128(payload, &mut p)? as usize;
        for _ in 0..param_len {
            let Some(&vt) = payload.get(p) else {
                return Err(WasmEmitError::ValidationFailed(String::from(
                    "truncated param valtype",
                )));
            };
            if !is_valid_valtype(vt) {
                return Err(WasmEmitError::ValidationFailed(format!(
                    "invalid param valtype {vt:#04x}"
                )));
            }
            p += 1;
        }
        let result_len = decode_uleb128(payload, &mut p)? as usize;
        for _ in 0..result_len {
            let Some(&vt) = payload.get(p) else {
                return Err(WasmEmitError::ValidationFailed(String::from(
                    "truncated result valtype",
                )));
            };
            if !is_valid_valtype(vt) {
                return Err(WasmEmitError::ValidationFailed(format!(
                    "invalid result valtype {vt:#04x}"
                )));
            }
            p += 1;
        }
    }
    if p != payload.len() {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "trailing bytes in type section",
        )));
    }
    Ok(count)
}

fn validate_function_section(payload: &[u8], type_count: u32) -> Result<u32, WasmEmitError> {
    let mut p = 0usize;
    let count = decode_uleb128(payload, &mut p)?;
    for _ in 0..count {
        let type_idx = decode_uleb128(payload, &mut p)?;
        if type_idx >= type_count {
            return Err(WasmEmitError::ValidationFailed(format!(
                "function type index {type_idx} out of bounds (type_count={type_count})"
            )));
        }
    }
    if p != payload.len() {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "trailing bytes in function section",
        )));
    }
    Ok(count)
}

fn validate_export_section(payload: &[u8]) -> Result<Vec<String>, WasmEmitError> {
    let mut p = 0usize;
    let count = decode_uleb128(payload, &mut p)?;
    let mut names = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let name_len = decode_uleb128(payload, &mut p)? as usize;
        let Some(name_end) = p.checked_add(name_len) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "export name length overflow",
            )));
        };
        let Some(name_bytes) = payload.get(p..name_end) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated export name",
            )));
        };
        let name = std::str::from_utf8(name_bytes)
            .map_err(|_| WasmEmitError::ValidationFailed(String::from("non-UTF8 export name")))?
            .to_owned();
        p = name_end;
        let Some(&kind) = payload.get(p) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated export kind",
            )));
        };
        if kind > 3 {
            return Err(WasmEmitError::ValidationFailed(format!(
                "invalid export kind {kind:#04x}"
            )));
        }
        p += 1;
        let _idx = decode_uleb128(payload, &mut p)?;
        names.push(name);
    }
    if p != payload.len() {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "trailing bytes in export section",
        )));
    }
    Ok(names)
}

fn validate_code_section(payload: &[u8]) -> Result<u32, WasmEmitError> {
    let mut p = 0usize;
    let count = decode_uleb128(payload, &mut p)?;
    for _ in 0..count {
        let body_len = decode_uleb128(payload, &mut p)? as usize;
        let Some(body_end) = p.checked_add(body_len) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "code body length overflow",
            )));
        };
        let Some(body) = payload.get(p..body_end) else {
            return Err(WasmEmitError::ValidationFailed(String::from(
                "truncated code body",
            )));
        };
        p = body_end;

        let mut bp = 0usize;
        let local_decl_count = decode_uleb128(body, &mut bp)?;
        for _ in 0..local_decl_count {
            let _n = decode_uleb128(body, &mut bp)?;
            let Some(&vt) = body.get(bp) else {
                return Err(WasmEmitError::ValidationFailed(String::from(
                    "truncated local declaration valtype",
                )));
            };
            if !is_valid_valtype(vt) {
                return Err(WasmEmitError::ValidationFailed(format!(
                    "invalid local valtype {vt:#04x}"
                )));
            }
            bp += 1;
        }
        validate_code_expr(&body[bp..])?;
    }
    if p != payload.len() {
        return Err(WasmEmitError::ValidationFailed(String::from(
            "trailing bytes in code section",
        )));
    }
    Ok(count)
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

    fn pure_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_PURE)
    }

    fn term_flags() -> NodeFlags {
        NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED)
    }

    fn const_i64(val: i64) -> UpqNode {
        UpqNode::with_imm64(
            OpCode::ConstInt,
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            pure_flags(),
            val as u64,
            0,
        )
    }

    fn make_sig(fn_def_id: u64, name: &str, param_count: u32) -> IrFnSig {
        IrFnSig {
            fn_def_id,
            name: String::from(name),
            param_count,
            param_types: vec![TY_I64; param_count as usize],
            ret_type: TY_I64,
            zone: ZoneTag::ZoneA,
            forbid_cow_clone: true,
            declared_effects: Vec::new(),
            unwind_tier: UnwindTier::NoUnwind,
        }
    }

    #[test]
    fn leb128_unsigned_and_signed_edge_cases() {
        let mut buf = Vec::new();
        encode_uleb128(0, &mut buf);
        assert_eq!(buf.as_slice(), &[0x00]);

        buf.clear();
        encode_uleb128(127, &mut buf);
        assert_eq!(buf.as_slice(), &[0x7F]);

        buf.clear();
        encode_uleb128(128, &mut buf);
        assert_eq!(buf.as_slice(), &[0x80, 0x01]);

        buf.clear();
        encode_uleb128(16_384, &mut buf);
        assert_eq!(buf.as_slice(), &[0x80, 0x80, 0x01]);

        buf.clear();
        encode_uleb128(u32::MAX, &mut buf);
        assert_eq!(buf.as_slice(), &[0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);

        buf.clear();
        encode_sleb128_i64(0, &mut buf);
        assert_eq!(buf.as_slice(), &[0x00]);

        buf.clear();
        encode_sleb128_i64(-1, &mut buf);
        assert_eq!(buf.as_slice(), &[0x7F]);

        buf.clear();
        encode_sleb128_i64(63, &mut buf);
        assert_eq!(buf.as_slice(), &[0x3F]);

        buf.clear();
        encode_sleb128_i64(64, &mut buf);
        assert_eq!(buf.as_slice(), &[0xC0, 0x00]);

        buf.clear();
        encode_sleb128_i64(-64, &mut buf);
        assert_eq!(buf.as_slice(), &[0x40]);

        buf.clear();
        encode_sleb128_i64(-65, &mut buf);
        assert_eq!(buf.as_slice(), &[0xBF, 0x7F]);

        buf.clear();
        encode_sleb128_i64(i64::MAX, &mut buf);
        assert_eq!(
            buf.as_slice(),
            &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]
        );

        buf.clear();
        encode_sleb128_i64(i64::MIN, &mut buf);
        assert_eq!(
            buf.as_slice(),
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x7F]
        );
    }

    #[test]
    fn compile_arithmetic_bitwise_and_cmp() {
        let mut module = UpqModule::new("arith_suite");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "main", 2));
        module.entry_fn_id = Some(1);

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let p0 = cfg.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let p1 = cfg.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let add = cfg.emit(
            UpqNode::new(OpCode::IAdd, meta_inline(), pure_flags(), p0.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sub = cfg.emit(
            UpqNode::new(OpCode::ISub, meta_inline(), pure_flags(), add.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let mul = cfg.emit(
            UpqNode::new(OpCode::IMul, meta_inline(), pure_flags(), sub.raw(), p0.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let div = cfg.emit(
            UpqNode::new(OpCode::IDivS, meta_inline(), pure_flags(), mul.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let rem = cfg.emit(
            UpqNode::new(OpCode::IRemS, meta_inline(), pure_flags(), div.raw(), p0.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let band = cfg.emit(
            UpqNode::new(OpCode::BitAnd, meta_inline(), pure_flags(), rem.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let bor = cfg.emit(
            UpqNode::new(OpCode::BitOr, meta_inline(), pure_flags(), band.raw(), p0.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let bxor = cfg.emit(
            UpqNode::new(OpCode::BitXor, meta_inline(), pure_flags(), bor.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let shl = cfg.emit(
            UpqNode::new(OpCode::Shl, meta_inline(), pure_flags(), bxor.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let shrs = cfg.emit(
            UpqNode::new(OpCode::ShrS, meta_inline(), pure_flags(), shl.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let shru = cfg.emit(
            UpqNode::new(OpCode::ShrU, meta_inline(), pure_flags(), shrs.raw(), p1.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cmp = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                meta_inline(),
                pure_flags(),
                shru.raw(),
                p0.raw(),
                CmpPred::GeS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        let sel = cfg.emit(
            UpqNode::new(
                OpCode::Select,
                meta_inline(),
                pure_flags(),
                cmp.raw(),
                shru.raw(),
                p1.raw(),
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), sel.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("arith compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("validator round-trip should pass");
        assert_eq!(info.version, 1);
        assert_eq!(info.type_count, 1);
        assert_eq!(info.function_count, 1);
        assert_eq!(info.code_body_count, 1);
        assert_eq!(info.exports, ["main"]);
        assert!(info.within_client_budget);
        assert!(wasm.contains(&OP_I64_ADD));
        assert!(wasm.contains(&OP_I64_DIV_S));
        assert!(wasm.contains(&OP_I64_REM_S));
        assert!(wasm.contains(&OP_I64_GE_S));
        assert!(wasm.contains(&OP_I64_EXTEND_I32_U));
        assert!(wasm.contains(&OP_SELECT));
    }

    #[test]
    fn compile_diamond_branch_with_phi() {
        let mut module = UpqModule::new("branch_phi");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "main", 1));
        module.entry_fn_id = Some(1);

        let mut cfg = CfgBuilder::new();
        let b_entry = cfg.new_block();
        let b_then = cfg.new_block();
        let b_else = cfg.new_block();
        let b_merge = cfg.new_block();

        cfg.switch_to_block(b_entry);
        let p0 = cfg.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = cfg.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let cond = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                meta_inline(),
                pure_flags(),
                p0.raw(),
                zero.raw(),
                CmpPred::GtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                meta_inline(),
                term_flags(),
                cond.raw(),
                b_then.raw(),
                b_else.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_then);
        let v_then = cfg.emit(const_i64(100), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(OpCode::Jump, meta_inline(), term_flags(), b_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_else);
        let v_else = cfg.emit(const_i64(-100), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(OpCode::Jump, meta_inline(), term_flags(), b_merge.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_merge);
        let (phi_off, phi_len) = cfg.push_ext_operands(&[
            b_then.raw(),
            v_then.raw(),
            b_else.raw(),
            v_else.raw(),
        ]);
        let merged = cfg.emit(
            UpqNode::new(OpCode::Phi, meta_ext(), pure_flags(), phi_off, phi_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), merged.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.add_edge(b_entry, b_then);
        cfg.add_edge(b_entry, b_else);
        cfg.add_edge(b_then, b_merge);
        cfg.add_edge(b_else, b_merge);

        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("branch/phi compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("branch/phi binary should validate");
        assert!(info.within_client_budget);
        assert!(wasm.contains(&OP_LOOP));
        assert!(wasm.contains(&OP_BLOCK));
        assert!(wasm.contains(&OP_BR_TABLE));
        assert!(wasm.contains(&OP_BR_IF));
    }

    #[test]
    fn compile_counting_loop_with_phi_accumulator() {
        let mut module = UpqModule::new("loop_sum");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "sum_to", 1));
        module.entry_fn_id = Some(1);

        let mut cfg = CfgBuilder::new();
        let b_entry = cfg.new_block();
        let b_header = cfg.new_block();
        let b_body = cfg.new_block();
        let b_exit = cfg.new_block();

        cfg.switch_to_block(b_entry);
        let n = cfg.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let zero = cfg.emit(const_i64(0), TY_I64, DebugSpan::DUMMY);
        let one = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        cfg.emit(
            UpqNode::new(OpCode::Jump, meta_inline(), term_flags(), b_header.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        // Provisional node IDs are sequential because we emit blocks in order.
        // Header nodes will be: 4 (i_phi), 5 (acc_phi), 6 (cmp), 7 (branch).
        // Body nodes will be:   8 (acc_next), 9 (i_next), 10 (jump).
        cfg.switch_to_block(b_header);
        let (i_off, i_len) = cfg.push_ext_operands(&[b_entry.raw(), zero.raw(), b_body.raw(), 9]);
        let i_phi = cfg.emit(
            UpqNode::new(OpCode::Phi, meta_ext(), pure_flags(), i_off, i_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let (acc_off, acc_len) =
            cfg.push_ext_operands(&[b_entry.raw(), zero.raw(), b_body.raw(), 8]);
        let acc_phi = cfg.emit(
            UpqNode::new(OpCode::Phi, meta_ext(), pure_flags(), acc_off, acc_len, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let cond = cfg.emit(
            UpqNode::new(
                OpCode::ICmp,
                meta_inline(),
                pure_flags(),
                i_phi.raw(),
                n.raw(),
                CmpPred::LtS.as_u32(),
            ),
            TY_BOOL,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Branch,
                meta_inline(),
                term_flags(),
                cond.raw(),
                b_body.raw(),
                b_exit.raw(),
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_body);
        let acc_next = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                pure_flags(),
                acc_phi.raw(),
                i_phi.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(acc_next.raw(), 8);
        let i_next = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline(),
                pure_flags(),
                i_phi.raw(),
                one.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        assert_eq!(i_next.raw(), 9);
        cfg.emit(
            UpqNode::new(OpCode::Jump, meta_inline(), term_flags(), b_header.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        cfg.switch_to_block(b_exit);
        cfg.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), acc_phi.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );

        module.functions.push(cfg.finish(1, 1));

        let wasm = compile_module_wasm32(&module).expect("loop compilation should succeed");
        let info = validate_wasm_binary(&wasm).expect("loop binary should validate");
        assert_eq!(info.exports, ["sum_to"]);
        assert!(info.within_client_budget);
    }

    #[test]
    fn compile_multi_function_calls_and_exports() {
        let mut module = UpqModule::new("multi_fn");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "add2", 2));
        module.fn_sigs.push(make_sig(2, "sum3", 3));
        module.fn_sigs.push(make_sig(3, "main", 0));
        module.entry_fn_id = Some(3);

        // fn add2(a, b) = a + b
        let mut cfg1 = CfgBuilder::new();
        let b1 = cfg1.new_block();
        cfg1.switch_to_block(b1);
        let a = cfg1.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let b = cfg1.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let s = cfg1.emit(
            UpqNode::new(OpCode::IAdd, meta_inline(), pure_flags(), a.raw(), b.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg1.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), s.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg1.finish(1, 1));

        // fn sum3(x, y, z) = add2(x, y) + z
        let mut cfg2 = CfgBuilder::new();
        let b2 = cfg2.new_block();
        cfg2.switch_to_block(b2);
        let x = cfg2.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 0, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let y = cfg2.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 1, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let z = cfg2.emit(
            UpqNode::new(OpCode::Param, meta_inline(), pure_flags(), 2, 0, 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let xy = cfg2.emit(
            UpqNode::new(OpCode::Call, meta_inline(), NodeFlags::EMPTY, 1, x.raw(), y.raw()),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let xyz = cfg2.emit(
            UpqNode::new(OpCode::IAdd, meta_inline(), pure_flags(), xy.raw(), z.raw(), 0),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg2.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), xyz.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg2.finish(2, 1));

        // fn main() = sum3(10, 20, 12)
        let mut cfg3 = CfgBuilder::new();
        let b3 = cfg3.new_block();
        cfg3.switch_to_block(b3);
        let c10 = cfg3.emit(const_i64(10), TY_I64, DebugSpan::DUMMY);
        let c20 = cfg3.emit(const_i64(20), TY_I64, DebugSpan::DUMMY);
        let c12 = cfg3.emit(const_i64(12), TY_I64, DebugSpan::DUMMY);
        let (off, len) = cfg3.push_ext_operands(&[c10.raw(), c20.raw(), c12.raw()]);
        let res = cfg3.emit(
            UpqNode::new(OpCode::Call, meta_ext(), NodeFlags::EMPTY, 2, off, len),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg3.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), res.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg3.finish(3, 1));

        let wasm = compile_module_wasm32(&module).expect("multi-fn compile should succeed");
        let info = validate_wasm_binary(&wasm).expect("multi-fn binary should validate");
        assert_eq!(info.type_count, 3);
        assert_eq!(info.function_count, 3);
        assert_eq!(info.code_body_count, 3);
        assert_eq!(info.exports, ["add2", "sum3", "main"]);
        assert!(wasm.contains(&OP_CALL));
        assert!(info.within_client_budget);
    }

    #[test]
    fn validator_rejects_malformed_and_atomic_binaries() {
        assert!(validate_wasm_binary(&[0x00, 0x61]).is_err());
        assert!(validate_wasm_binary(b"BAD!\x01\x00\x00\x00").is_err());
        assert!(validate_wasm_binary(b"\0asm\x02\x00\x00\x00").is_err());

        // Truncated section payload.
        let truncated = [0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00, 0x01, 0x10];
        assert!(validate_wasm_binary(&truncated).is_err());

        // Forbidden atomic prefix 0xFE inside code body.
        let mut atomic_wasm = Vec::new();
        atomic_wasm.extend_from_slice(&WASM_MAGIC);
        atomic_wasm.extend_from_slice(&WASM_VERSION.to_le_bytes());
        push_section(SEC_TYPE, &[0x01, 0x60, 0x00, 0x01, VALTYPE_I64], &mut atomic_wasm);
        push_section(SEC_FUNCTION, &[0x01, 0x00], &mut atomic_wasm);
        push_section(SEC_CODE, &[0x01, 0x03, 0x00, 0xFE, OP_END], &mut atomic_wasm);
        assert!(validate_wasm_binary(&atomic_wasm).is_err());
    }

    #[test]
    fn enforces_16kib_client_budget() {
        let mut module = UpqModule::new("oversized");
        module.intern_default_types();
        module.fn_sigs.push(make_sig(1, "main", 0));
        module.entry_fn_id = Some(1);

        let mut cfg = CfgBuilder::new();
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let mut prev = cfg.emit(const_i64(1), TY_I64, DebugSpan::DUMMY);
        // Emit enough 64-bit constants and additions to exceed 16 KiB.
        for i in 0..1_200i64 {
            let c = cfg.emit(const_i64(i64::MAX - i), TY_I64, DebugSpan::DUMMY);
            prev = cfg.emit(
                UpqNode::new(OpCode::IAdd, meta_inline(), pure_flags(), prev.raw(), c.raw(), 0),
                TY_I64,
                DebugSpan::DUMMY,
            );
        }
        cfg.emit(
            UpqNode::new(OpCode::Return, meta_inline(), term_flags(), prev.raw(), 0, 0),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(1, 1));

        let err = compile_module_wasm32(&module).expect_err("oversized module must fail budget");
        assert!(matches!(
            err,
            WasmEmitError::ClientBudgetExceeded {
                actual_bytes,
                budget_bytes: WASM_CLIENT_BUDGET_BYTES,
            } if actual_bytes >= WASM_CLIENT_BUDGET_BYTES
        ));
    }
}
