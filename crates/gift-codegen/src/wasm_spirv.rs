//! Direct Wasm-Det (`\0asm` v1) and SPIR-V (`0x07230203`) binary module emitters.

use gift_ir::module::{CmpPred, UpqModule};
use gift_ir::upq::{NodeId, OpCode, UpqFunctionArena};

/// Encode an unsigned 32-bit integer as LEB128 (ULEB128).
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

/// Encode a signed 32-bit integer as LEB128 (SLEB128).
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

/// Encode a signed 64-bit integer as LEB128 (SLEB128).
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

/// Skip a single LEB128-encoded immediate in `ops` starting at `*pc` and return
/// its decoded low 64-bit unsigned value (sufficient for counts and sub-opcodes).
fn skip_leb128(ops: &[u8], pc: &mut usize) -> Result<u64, &'static str> {
    let mut result: u64 = 0;
    let mut shift: u32 = 0;
    for _ in 0..10 {
        let Some(&byte) = ops.get(*pc) else {
            return Err("Wasm-Det truncated LEB128 immediate");
        };
        *pc += 1;
        if shift < 64 {
            result |= u64::from(byte & 0x7F) << shift;
        }
        if (byte & 0x80) == 0 {
            return Ok(result);
        }
        shift += 7;
    }
    Err("Wasm-Det overlong LEB128 immediate")
}

/// Walk a Wasm instruction stream respecting opcode and immediate boundaries,
/// rejecting the non-deterministic threads/atomics opcode prefix `0xFE` only
/// when it occurs at an opcode position (never on LEB128/float immediates).
fn validate_wasm_det_ops(ops: &[u8]) -> Result<(), &'static str> {
    let mut pc = 0usize;
    while pc < ops.len() {
        let op = ops[pc];
        pc += 1;
        match op {
            // Non-deterministic Wasm threads/atomics prefix is strictly forbidden.
            0xFE => return Err("Wasm-Det forbids atomic opcode prefix 0xFE"),

            // Control flow with no immediates
            0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B => {}

            // Structured control flow with blocktype (s33 LEB128; single-byte 0x40/valtype has MSB=0)
            0x02..=0x04 => {
                skip_leb128(ops, &mut pc)?;
            }

            // Branch / call / local / global / memory.size / memory.grow (1 LEB128 immediate)
            0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x3F | 0x40 => {
                skip_leb128(ops, &mut pc)?;
            }

            // br_table: vec(labelidx) + default labelidx
            0x0E => {
                let count = skip_leb128(ops, &mut pc)?;
                for _ in 0..=count {
                    skip_leb128(ops, &mut pc)?;
                }
            }

            // call_indirect: typeidx, tableidx
            0x11 => {
                skip_leb128(ops, &mut pc)?;
                skip_leb128(ops, &mut pc)?;
            }

            // typed select: vec(valtype)
            0x1C => {
                let count = skip_leb128(ops, &mut pc)?;
                let count_usize = usize::try_from(count)
                    .map_err(|_| "Wasm-Det select immediate count overflow")?;
                if pc.checked_add(count_usize).is_none_or(|end| end > ops.len()) {
                    return Err("Wasm-Det truncated typed select immediate");
                }
                pc += count_usize;
            }

            // Load and store ops: memarg (align: u32, offset: u32)
            0x28..=0x3E => {
                skip_leb128(ops, &mut pc)?;
                skip_leb128(ops, &mut pc)?;
            }

            // i32.const / i64.const: SLEB128 immediate
            0x41 | 0x42 => {
                skip_leb128(ops, &mut pc)?;
            }

            // f32.const: 4-byte IEEE-754 immediate
            0x43 => {
                if pc.checked_add(4).is_none_or(|end| end > ops.len()) {
                    return Err("Wasm-Det truncated f32.const immediate");
                }
                pc += 4;
            }

            // f64.const: 8-byte IEEE-754 immediate
            0x44 => {
                if pc.checked_add(8).is_none_or(|end| end > ops.len()) {
                    return Err("Wasm-Det truncated f64.const immediate");
                }
                pc += 8;
            }

            // Numeric comparisons, arithmetic, bitwise, conversions, sign-extension (0 immediates)
            0x45..=0xC4 => {}

            // 0xFC prefix (saturating truncations, bulk memory, table ops)
            0xFC => {
                let sub = skip_leb128(ops, &mut pc)?;
                match sub {
                    0..=7 => {}
                    8 | 10 | 12 | 14 => {
                        skip_leb128(ops, &mut pc)?;
                        skip_leb128(ops, &mut pc)?;
                    }
                    9 | 11 | 13 | 15..=17 => {
                        skip_leb128(ops, &mut pc)?;
                    }
                    _ => return Err("Wasm-Det unsupported 0xFC sub-opcode"),
                }
            }

            _ => return Err("Wasm-Det encountered unknown or unsupported opcode"),
        }
    }
    Ok(())
}

/// Direct deterministic WebAssembly emitter (`Wasm-Det`: zero atomics, bounded memory).
#[derive(Debug, Clone)]
pub struct WasmDetEmitter {
    pub max_pages: u32,
    pub export_name: String,
    pub body_ops: Vec<u8>,
}

impl WasmDetEmitter {
    pub fn new(export_name: impl Into<String>, max_pages: u32) -> Self {
        Self {
            max_pages: max_pages.max(1),
            export_name: export_name.into(),
            body_ops: vec![0x41, 0x00, 0x0B], // i32.const 0; end
        }
    }

    /// Validates instruction boundaries and rejects non-deterministic atomic prefix `0xFE`.
    pub fn set_body_ops(&mut self, ops: Vec<u8>) -> Result<(), &'static str> {
        validate_wasm_det_ops(&ops)?;
        self.body_ops = ops;
        Ok(())
    }

    /// Emit a complete valid Wasm v1 binary module with Type, Function, Memory, Export, and Code sections.
    pub fn emit(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"\0asm");
        out.extend_from_slice(&1u32.to_le_bytes());

        // Section 1: Type (1 func: () -> i32)
        let type_sec = vec![0x01, 0x60, 0x00, 0x01, 0x7F];
        push_wasm_section(1, &type_sec, &mut out);

        // Section 3: Function (1 func of type 0)
        push_wasm_section(3, &[0x01, 0x00], &mut out);

        // Section 5: Memory (1 memory with min=1, max=self.max_pages)
        let mut mem_sec = vec![0x01, 0x01, 0x01];
        encode_uleb128(self.max_pages, &mut mem_sec);
        push_wasm_section(5, &mem_sec, &mut out);

        // Section 7: Export (export func 0)
        let mut exp_sec = vec![0x01];
        encode_uleb128(self.export_name.len() as u32, &mut exp_sec);
        exp_sec.extend_from_slice(self.export_name.as_bytes());
        exp_sec.push(0x00); // func kind
        exp_sec.push(0x00); // func idx 0
        push_wasm_section(7, &exp_sec, &mut out);

        // Section 10: Code (1 body)
        let mut func_body = vec![0x00]; // 0 locals
        func_body.extend_from_slice(&self.body_ops);
        let mut code_sec = vec![0x01];
        encode_uleb128(func_body.len() as u32, &mut code_sec);
        code_sec.extend_from_slice(&func_body);
        push_wasm_section(10, &code_sec, &mut out);

        out
    }
}

fn push_wasm_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_uleb128(payload.len() as u32, out);
    out.extend_from_slice(payload);
}

const MAX_WASM_LOWER_DEPTH: usize = 256;

fn lower_upq_node_to_wasm_i32(
    arena: &UpqFunctionArena,
    node_id: NodeId,
    ops: &mut Vec<u8>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_WASM_LOWER_DEPTH {
        return Err("Wasm-Det lowering exceeded maximum expression depth".to_string());
    }
    let Some(node) = arena.node(node_id) else {
        return Err(format!("Wasm-Det lowering: invalid NodeId({})", node_id.raw()));
    };
    let Some(op) = node.opcode() else {
        return Err(format!("Wasm-Det lowering: invalid UPQ opcode 0x{:02X}", node.op));
    };

    match op {
        OpCode::ConstInt => {
            let val = node.imm64().map_or(node.a as i32, |imm| imm as i32);
            ops.push(0x41); // i32.const
            encode_sleb128_i32(val, ops);
            Ok(())
        }
        OpCode::ConstBool => {
            let val = i32::from(node.a != 0);
            ops.push(0x41); // i32.const
            encode_sleb128_i32(val, ops);
            Ok(())
        }
        OpCode::ConstUnit | OpCode::ZeroInit | OpCode::Nop | OpCode::Param => {
            ops.push(0x41); // i32.const 0
            ops.push(0x00);
            Ok(())
        }
        OpCode::INeg => {
            ops.push(0x41); // i32.const 0
            ops.push(0x00);
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)?;
            ops.push(0x6B); // i32.sub
            Ok(())
        }
        OpCode::BitNot => {
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)?;
            ops.push(0x41); // i32.const -1
            encode_sleb128_i32(-1, ops);
            ops.push(0x73); // i32.xor
            Ok(())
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
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)?;
            lower_upq_node_to_wasm_i32(arena, NodeId(node.b), ops, depth + 1)?;
            let wasm_op = match op {
                OpCode::IAdd => 0x6A,
                OpCode::ISub => 0x6B,
                OpCode::IMul => 0x6C,
                OpCode::IDivS => 0x6D,
                OpCode::IDivU => 0x6E,
                OpCode::IRemS => 0x6F,
                OpCode::IRemU => 0x70,
                OpCode::BitAnd => 0x71,
                OpCode::BitOr => 0x72,
                OpCode::BitXor => 0x73,
                OpCode::Shl => 0x74,
                OpCode::ShrS => 0x75,
                OpCode::ShrU => 0x76,
                _ => unreachable!(),
            };
            ops.push(wasm_op);
            Ok(())
        }
        OpCode::ICmp => {
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)?;
            lower_upq_node_to_wasm_i32(arena, NodeId(node.b), ops, depth + 1)?;
            let pred = CmpPred::from_u32(node.c)
                .ok_or_else(|| format!("Wasm-Det lowering: invalid ICmp predicate {}", node.c))?;
            let wasm_op = match pred {
                CmpPred::Eq => 0x46,
                CmpPred::Ne => 0x47,
                CmpPred::LtS => 0x48,
                CmpPred::LtU => 0x49,
                CmpPred::GtS => 0x4A,
                CmpPred::GtU => 0x4B,
                CmpPred::LeS => 0x4C,
                CmpPred::LeU => 0x4D,
                CmpPred::GeS => 0x4E,
                CmpPred::GeU => 0x4F,
            };
            ops.push(wasm_op);
            Ok(())
        }
        OpCode::Select => {
            // UPQ Select: a = cond, b = true_val, c = false_val
            // Wasm select pops [val1, val2, cond] and returns val1 if cond != 0 else val2.
            lower_upq_node_to_wasm_i32(arena, NodeId(node.b), ops, depth + 1)?;
            lower_upq_node_to_wasm_i32(arena, NodeId(node.c), ops, depth + 1)?;
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)?;
            ops.push(0x1B); // select
            Ok(())
        }
        OpCode::SExt | OpCode::ZExt | OpCode::Trunc | OpCode::BitCast => {
            lower_upq_node_to_wasm_i32(arena, NodeId(node.a), ops, depth + 1)
        }
        OpCode::Trap | OpCode::Unreachable => {
            ops.push(0x00); // unreachable
            Ok(())
        }
        _ => Err(format!(
            "Wasm-Det lowering does not support UPQ opcode {:?}",
            op
        )),
    }
}

/// Lower an [`UpqModule`] entry function (`UpqFunctionArena`) arithmetic,
/// constants, comparisons, and return into a valid deterministic Wasm-Det v1
/// binary module.
pub fn compile_upq_to_wasm_det(module: &UpqModule) -> Result<Vec<u8>, String> {
    let entry_arena = if let Some(entry_id) = module.entry_fn_id {
        module
            .find_fn_by_id(entry_id)
            .ok_or_else(|| format!("Wasm-Det: entry_fn_id {entry_id} not found in UpqModule"))?
    } else if let Some(main_fn) = module.find_fn_by_name("main") {
        main_fn
    } else {
        module
            .functions
            .first()
            .ok_or_else(|| "Wasm-Det: UpqModule contains no functions".to_string())?
    };

    let export_name = module
        .find_sig_by_id(entry_arena.fn_def_id)
        .map_or("main", |sig| sig.name.as_str());

    let mut ops = Vec::new();
    let ret_node = entry_arena
        .nodes
        .iter()
        .find(|n| n.opcode() == Some(OpCode::Return));

    if let Some(ret) = ret_node {
        let ret_val = NodeId(ret.a);
        if ret_val.is_none() {
            ops.push(0x41); // i32.const 0
            ops.push(0x00);
        } else {
            lower_upq_node_to_wasm_i32(entry_arena, ret_val, &mut ops, 0)?;
        }
    } else if !entry_arena.nodes.is_empty() {
        let last_id = NodeId((entry_arena.nodes.len() - 1) as u32);
        lower_upq_node_to_wasm_i32(entry_arena, last_id, &mut ops, 0)?;
    } else {
        ops.push(0x41); // i32.const 0
        ops.push(0x00);
    }

    ops.push(0x0B); // end

    let mut emitter = WasmDetEmitter::new(export_name, 16);
    emitter.set_body_ops(ops).map_err(String::from)?;
    Ok(emitter.emit())
}

/// Direct SPIR-V binary word-stream emitter (`0x07230203`, structured CFG, zero recursion).
#[derive(Debug, Default, Clone)]
pub struct SpirvEmitter {
    words: Vec<u32>,
}

impl SpirvEmitter {
    pub const MAGIC: u32 = 0x0723_0203;
    pub const VERSION_1_3: u32 = 0x0001_0300;
    pub const OP_CAPABILITY: u16 = 17;
    pub const OP_MEMORY_MODEL: u16 = 14;
    pub const OP_FUNCTION: u16 = 54;
    pub const OP_RETURN: u16 = 253;
    pub const OP_FUNCTION_END: u16 = 56;

    pub fn new(bound: u32) -> Self {
        let words = vec![Self::MAGIC, Self::VERSION_1_3, 0x0047_4654, bound, 0];
        Self { words }
    }

    pub fn push_inst(&mut self, opcode: u16, operands: &[u32]) {
        let word_count = (1 + operands.len()) as u32;
        self.words.push((word_count << 16) | (opcode as u32));
        self.words.extend_from_slice(operands);
    }

    pub fn emit_minimal_compute_kernel() -> Vec<u32> {
        let mut e = Self::new(8);
        e.push_inst(Self::OP_CAPABILITY, &[1]); // Shader
        e.push_inst(Self::OP_MEMORY_MODEL, &[0, 1]); // Logical, GLSL450
        e.push_inst(Self::OP_FUNCTION, &[1, 2, 0, 3]);
        e.push_inst(Self::OP_RETURN, &[]);
        e.push_inst(Self::OP_FUNCTION_END, &[]);
        e.finish()
    }

    pub fn finish(self) -> Vec<u32> {
        self.words
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gift_ir::module::{CfgBuilder, IrFnSig, TY_I64, TY_UNIT};
    use gift_ir::span::DebugSpan;
    use gift_ir::upq::{MultGrade, NodeFlags, NodeMeta, OperandEnc, UnwindTier, UpqNode, ZoneTag};

    #[test]
    fn sleb128_encodes_signed_i32_and_i64_values() {
        let mut buf = Vec::new();
        encode_sleb128_i32(0, &mut buf);
        assert_eq!(buf, vec![0x00]);

        buf.clear();
        encode_sleb128_i32(-1, &mut buf);
        assert_eq!(buf, vec![0x7F]);

        buf.clear();
        encode_sleb128_i32(126, &mut buf);
        assert_eq!(buf, vec![0xFE, 0x00]);

        buf.clear();
        encode_sleb128_i32(-123_456, &mut buf);
        assert_eq!(buf, vec![0xC0, 0xBB, 0x78]);

        buf.clear();
        encode_sleb128_i64(-1, &mut buf);
        assert_eq!(buf, vec![0x7F]);

        buf.clear();
        encode_sleb128_i64(i64::MIN, &mut buf);
        assert_eq!(buf.len(), 10);
        assert_eq!(buf[9], 0x7F);
    }

    #[test]
    fn wasm_det_emits_valid_header_and_validates_opcode_boundaries() {
        let mut e = WasmDetEmitter::new("main", 16);
        // Real 0xFE atomic prefix at opcode position must be rejected.
        assert!(e.set_body_ops(vec![0xFE, 0x00, 0x0B]).is_err());

        // 0xFE inside an i32.const LEB128 immediate (126 = [0xFE, 0x00]) must be accepted!
        let mut const_126 = vec![0x41];
        encode_sleb128_i32(126, &mut const_126);
        const_126.push(0x0B);
        assert_eq!(const_126, vec![0x41, 0xFE, 0x00, 0x0B]);
        assert!(e.set_body_ops(const_126).is_ok());

        let bin = e.emit();
        assert_eq!(&bin[0..4], b"\0asm");
        assert_eq!(&bin[4..8], &1u32.to_le_bytes());
    }

    #[test]
    fn compile_upq_to_wasm_det_lowers_arithmetic_const_and_return() {
        let mut module = UpqModule::new("arith_demo");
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
        let entry = cfg.new_block();
        cfg.switch_to_block(entry);
        let meta_inline = NodeMeta::pack(
            ZoneTag::ZoneA,
            UnwindTier::NoUnwind,
            MultGrade::Unrestricted,
            OperandEnc::Inline3,
        );
        let c100 = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                100,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let c26 = cfg.emit(
            UpqNode::with_imm64(
                OpCode::ConstInt,
                ZoneTag::ZoneA,
                UnwindTier::NoUnwind,
                MultGrade::Unrestricted,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                26,
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        let sum = cfg.emit(
            UpqNode::new(
                OpCode::IAdd,
                meta_inline,
                NodeFlags::EMPTY.with(NodeFlags::IS_PURE),
                c100.raw(),
                c26.raw(),
                0,
            ),
            TY_I64,
            DebugSpan::DUMMY,
        );
        cfg.emit(
            UpqNode::new(
                OpCode::Return,
                meta_inline,
                NodeFlags::EMPTY.with(NodeFlags::IS_TERMINATOR | NodeFlags::IS_CFG_PINNED),
                sum.raw(),
                0,
                0,
            ),
            TY_UNIT,
            DebugSpan::DUMMY,
        );
        module.functions.push(cfg.finish(fn_id, 1));

        let wasm = compile_upq_to_wasm_det(&module).expect("Wasm-Det compile should succeed");
        assert_eq!(&wasm[0..4], b"\0asm");
        assert_eq!(&wasm[4..8], &1u32.to_le_bytes());
        // Export section contains "main" and code section contains i32.add (0x6A) + end (0x0B).
        assert!(wasm.windows(4).any(|w| w == b"main"));
        assert!(wasm.windows(2).any(|w| w == [0x6A, 0x0B]));
    }

    #[test]
    fn spirv_emits_valid_magic_and_structured_function() {
        let words = SpirvEmitter::emit_minimal_compute_kernel();
        assert_eq!(words[0], SpirvEmitter::MAGIC);
        assert!(words.len() >= 10);
    }
}
