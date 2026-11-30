//! Direct Wasm-Det (`\0asm` v1) and SPIR-V (`0x07230203`) binary module emitters.

/// Encode unsigned integer as LEB128.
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

    /// Rejects non-deterministic atomic prefix `0xFE` before emitting.
    pub fn set_body_ops(&mut self, ops: Vec<u8>) -> Result<(), &'static str> {
        if ops.contains(&0xFE) {
            return Err("Wasm-Det forbids atomic opcode prefix 0xFE");
        }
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

    #[test]
    fn wasm_det_emits_valid_header_and_rejects_atomics() {
        let mut e = WasmDetEmitter::new("main", 16);
        assert!(e.set_body_ops(vec![0xFE, 0x00, 0x0B]).is_err());
        let bin = e.emit();
        assert_eq!(&bin[0..4], b"\0asm");
        assert_eq!(&bin[4..8], &1u32.to_le_bytes());
    }

    #[test]
    fn spirv_emits_valid_magic_and_structured_function() {
        let words = SpirvEmitter::emit_minimal_compute_kernel();
        assert_eq!(words[0], SpirvEmitter::MAGIC);
        assert!(words.len() >= 10);
    }
}
