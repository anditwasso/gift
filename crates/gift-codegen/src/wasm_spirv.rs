//! Compatibility facade over [`crate::wasm_emit`] plus minimal `WasmDetEmitter`
//! and `SpirvEmitter` helpers retained for Wave 4 red-team tests.

use gift_ir::module::UpqModule;

pub use crate::wasm_emit::{encode_sleb128_i32, encode_sleb128_i64, encode_uleb128};

/// Delegate `UpqModule` Wasm-Det compilation to [`crate::wasm_emit::compile_module_wasm32`].
pub fn compile_upq_to_wasm_det(module: &UpqModule) -> Result<Vec<u8>, String> {
    crate::wasm_emit::compile_module_wasm32(module).map_err(|e| e.to_string())
}

fn skip_leb128(ops: &[u8], pc: &mut usize) -> Result<u64, &'static str> {
    let (mut val, mut shift) = (0u64, 0u32);
    for _ in 0..10 {
        let &b = ops.get(*pc).ok_or("Wasm-Det truncated LEB128 immediate")?;
        *pc += 1;
        if shift < 64 {
            val |= u64::from(b & 0x7F) << shift;
        }
        if (b & 0x80) == 0 {
            return Ok(val);
        }
        shift += 7;
    }
    Err("Wasm-Det overlong LEB128 immediate")
}

fn validate_wasm_det_ops(ops: &[u8]) -> Result<(), &'static str> {
    let mut pc = 0usize;
    while pc < ops.len() {
        let op = ops[pc];
        pc += 1;
        match op {
            0xFE => return Err("Wasm-Det forbids atomic opcode prefix 0xFE"),
            0x00 | 0x01 | 0x05 | 0x0B | 0x0F | 0x1A | 0x1B | 0x45..=0xC4 => {}
            0x02..=0x04 | 0x0C | 0x0D | 0x10 | 0x20..=0x24 | 0x3F..=0x42 => {
                skip_leb128(ops, &mut pc)?;
            }
            0x0E => {
                for _ in 0..=skip_leb128(ops, &mut pc)? {
                    skip_leb128(ops, &mut pc)?;
                }
            }
            0x11 | 0x28..=0x3E => {
                skip_leb128(ops, &mut pc)?;
                skip_leb128(ops, &mut pc)?;
            }
            0x1C | 0x43 | 0x44 => {
                let n = match op {
                    0x43 => 4,
                    0x44 => 8,
                    _ => usize::try_from(skip_leb128(ops, &mut pc)?)
                        .map_err(|_| "Wasm-Det select immediate count overflow")?,
                };
                if pc.checked_add(n).is_none_or(|end| end > ops.len()) {
                    return Err("Wasm-Det truncated immediate");
                }
                pc += n;
            }
            0xFC => match skip_leb128(ops, &mut pc)? {
                0..=7 => {}
                8 | 10 | 12 | 14 => {
                    skip_leb128(ops, &mut pc)?;
                    skip_leb128(ops, &mut pc)?;
                }
                9 | 11 | 13 | 15..=17 => {
                    skip_leb128(ops, &mut pc)?;
                }
                _ => return Err("Wasm-Det unsupported 0xFC sub-opcode"),
            },
            _ => return Err("Wasm-Det encountered unknown or unsupported opcode"),
        }
    }
    Ok(())
}

/// Minimal deterministic WebAssembly emitter (`Wasm-Det`: zero atomics, bounded memory).
#[derive(Debug, Clone)]
pub struct WasmDetEmitter {
    pub max_pages: u32,
    pub export_name: String,
    pub body_ops: Vec<u8>,
}

impl WasmDetEmitter {
    pub fn new(export_name: impl Into<String>, max_pages: u32) -> Self {
        Self { max_pages: max_pages.max(1), export_name: export_name.into(), body_ops: vec![0x41, 0x00, 0x0B] }
    }

    pub fn set_body_ops(&mut self, ops: Vec<u8>) -> Result<(), &'static str> {
        validate_wasm_det_ops(&ops)?;
        self.body_ops = ops;
        Ok(())
    }

    pub fn emit(&self) -> Vec<u8> {
        let mut out = Vec::from(*b"\0asm\x01\x00\x00\x00");
        push_section(1, &[0x01, 0x60, 0x00, 0x01, 0x7F], &mut out);
        push_section(3, &[0x01, 0x00], &mut out);
        let mut mem = vec![0x01, 0x01, 0x01];
        encode_uleb128(self.max_pages, &mut mem);
        push_section(5, &mem, &mut out);
        let mut exp = vec![0x01];
        encode_uleb128(self.export_name.len() as u32, &mut exp);
        exp.extend_from_slice(self.export_name.as_bytes());
        exp.extend_from_slice(&[0x00, 0x00]);
        push_section(7, &exp, &mut out);
        let mut code = vec![0x01];
        encode_uleb128((1 + self.body_ops.len()) as u32, &mut code);
        code.push(0x00);
        code.extend_from_slice(&self.body_ops);
        push_section(10, &code, &mut out);
        out
    }
}

fn push_section(id: u8, payload: &[u8], out: &mut Vec<u8>) {
    out.push(id);
    encode_uleb128(payload.len() as u32, out);
    out.extend_from_slice(payload);
}

/// Minimal SPIR-V binary word-stream emitter (`0x07230203`).
#[derive(Debug, Default, Clone)]
pub struct SpirvEmitter;

impl SpirvEmitter {
    pub const MAGIC: u32 = 0x0723_0203;
    pub const VERSION_1_3: u32 = 0x0001_0300;

    pub fn emit_minimal_compute_kernel() -> Vec<u32> {
        vec![
            Self::MAGIC, Self::VERSION_1_3, 0x0047_4654, 8, 0,
            (2 << 16) | 17, 1,
            (3 << 16) | 14, 0, 1,
            (5 << 16) | 54, 1, 2, 0, 3,
            (1 << 16) | 253,
            (1 << 16) | 56,
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_det_and_spirv_thin_wrappers_work() {
        let mut e = WasmDetEmitter::new("main", 16);
        assert!(e.set_body_ops(vec![0xFE, 0x00, 0x0B]).is_err());
        let mut c126 = vec![0x41];
        encode_sleb128_i32(126, &mut c126);
        c126.push(0x0B);
        assert!(e.set_body_ops(c126).is_ok());
        assert_eq!(&e.emit()[0..8], b"\0asm\x01\x00\x00\x00");
        assert_eq!(SpirvEmitter::emit_minimal_compute_kernel()[0], SpirvEmitter::MAGIC);
    }
}
