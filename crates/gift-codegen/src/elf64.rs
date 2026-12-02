// SPDX-License-Identifier: MPL-2.0
//! Linux x86-64 ELF64 executable emitter (`PT_LOAD` RX at `0x401000` + `PT_GNU_STACK` RW).
//! Zero external crates; `#![forbid(unsafe_code)]` inherited from crate root.

use gift_ir::module::UpqModule;

use crate::backend_common::{align_up_u64, align_up_usize};
use crate::x86_64::{CompiledX86Image, X86Abi, compile_upq_module_x86_64};

pub const ELF64_EHDR_SIZE: u16 = 64;
pub const ELF64_PHDR_SIZE: u16 = 56;
pub const ELF64_TEXT_VADDR: u64 = 0x0040_1000;
pub const ELF64_TEXT_FILE_OFFSET: u64 = 0x1000;
pub const ELF64_PAGE_ALIGN: u64 = 0x1000;

const PT_LOAD: u32 = 1;
const PT_GNU_STACK: u32 = 0x6474_E551;
const PF_X: u32 = 1;
const PF_W: u32 = 2;
const PF_R: u32 = 4;
const ET_EXEC: u16 = 2;
const EM_X86_64: u16 = 62;
const EV_CURRENT: u32 = 1;
const ELF64_BSS_ARENA_SIZE: u64 = 0x1_0000;

trait LeBytes: Copy {
    fn push_le(self, out: &mut Vec<u8>);
}
impl LeBytes for u16 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u32 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}
impl LeBytes for u64 {
    fn push_le(self, out: &mut Vec<u8>) {
        out.extend_from_slice(&self.to_le_bytes());
    }
}

fn push_le<T: LeBytes>(out: &mut Vec<u8>, vals: &[T]) {
    for &v in vals {
        v.push_le(out);
    }
}

/// Emits a complete, directly runnable Linux x86-64 ELF64 executable from `image`.
#[must_use]
pub fn emit_elf64_from_image(image: &CompiledX86Image) -> Vec<u8> {
    let mut code = image.code.clone();
    let code_len = code.len() as u64;
    let has_bss = !image.bss_fixups.is_empty();
    let bss_vaddr = align_up_u64(ELF64_TEXT_VADDR + code_len.max(1), ELF64_PAGE_ALIGN);
    for &patch_offset in &image.bss_fixups {
        if let Some(slot) = code.get_mut(patch_offset..patch_offset + 4) {
            let next_rip = ELF64_TEXT_VADDR + (patch_offset as u64) + 4;
            let disp32 = (bss_vaddr as i64 - next_rip as i64) as i32;
            slot.copy_from_slice(&disp32.to_le_bytes());
        }
    }

    let phdrs: [(bool, u32, u32, [u64; 6]); 3] = [
        (
            true,
            PT_LOAD,
            PF_R | PF_X,
            [
                ELF64_TEXT_FILE_OFFSET,
                ELF64_TEXT_VADDR,
                ELF64_TEXT_VADDR,
                code_len,
                code_len,
                ELF64_PAGE_ALIGN,
            ],
        ),
        (
            has_bss,
            PT_LOAD,
            PF_R | PF_W,
            [
                0,
                bss_vaddr,
                bss_vaddr,
                0,
                ELF64_BSS_ARENA_SIZE,
                ELF64_PAGE_ALIGN,
            ],
        ),
        (true, PT_GNU_STACK, PF_R | PF_W, [0, 0, 0, 0, 0, 16]),
    ];
    let phnum = phdrs.iter().filter(|p| p.0).count() as u16;
    let entry_vaddr = ELF64_TEXT_VADDR + (image.entry_offset as u64);
    let mut out = Vec::with_capacity((ELF64_TEXT_FILE_OFFSET as usize) + code.len());

    // ELF64 Header (64B)
    out.extend_from_slice(&[0x7F, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    push_le(&mut out, &[ET_EXEC, EM_X86_64]);
    push_le(&mut out, &[EV_CURRENT]);
    push_le(&mut out, &[entry_vaddr, u64::from(ELF64_EHDR_SIZE), 0]);
    push_le(&mut out, &[0u32]);
    push_le(
        &mut out,
        &[ELF64_EHDR_SIZE, ELF64_PHDR_SIZE, phnum, 0, 0, 0],
    );

    // Program Headers: PT_LOAD (RX) + optional PT_LOAD (RW BSS) + PT_GNU_STACK (RW)
    for (emit, p_type, p_flags, fields) in phdrs {
        if emit {
            push_le(&mut out, &[p_type, p_flags]);
            push_le(&mut out, &fields);
        }
    }

    out.resize(align_up_usize(out.len(), ELF64_PAGE_ALIGN as usize), 0);
    debug_assert_eq!(out.len(), ELF64_TEXT_FILE_OFFSET as usize);
    out.extend_from_slice(&code);
    out
}

/// Convenience wrapper compiling `module` under System V AMD64 ABI into a Linux ELF64 executable.
///
/// # Errors
///
/// Propagates any compilation error string from [`compile_upq_module_x86_64`].
pub fn compile_upq_to_linux_elf64(module: &UpqModule) -> Result<Vec<u8>, String> {
    Ok(emit_elf64_from_image(&compile_upq_module_x86_64(
        module,
        X86Abi::SysV,
    )?))
}

#[cfg(test)]
#[path = "elf64_tests.rs"]
mod tests;
