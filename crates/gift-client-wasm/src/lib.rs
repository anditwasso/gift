// @spec(SPEC-M6)
#![cfg_attr(all(target_arch = "wasm32", not(test)), no_std)]


pub mod stale_view;
pub mod validator;
pub mod wasm_abi;


/// 确定性 64-bit FNV-1a 哈希（前后端同源，用于 schema_fp 与幂等令牌派生）。
pub const FNV1A64_OFFSET: u64 = 0xcbf29ce484222325;
pub const FNV1A64_PRIME: u64 = 0x00000100000001b3;


#[inline]
pub const fn fnv1a64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    let mut i = 0;
    while i < bytes.len() {
        hash ^= bytes[i] as u64;
        hash = hash.wrapping_mul(FNV1A64_PRIME);
        i += 1;
    }
    hash
}


#[inline]
pub const fn fnv1a64_u64(hash: u64, val: u64) -> u64 {
    fnv1a64_update(hash, &val.to_le_bytes())
}


#[cfg(all(target_arch = "wasm32", not(test)))]
#[panic_handler]
fn wasm_panic(_info: &core::panic::PanicInfo<'_>) -> ! {
    // panic = "abort" 下直接映射为 Wasm unreachable 指令，零格式化字符串膨胀
    core::arch::wasm32::unreachable()
}