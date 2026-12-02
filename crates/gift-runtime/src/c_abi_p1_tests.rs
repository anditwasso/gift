// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `c_abi` (part 1).

use super::*;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TEST_SANDBOX_COUNTER: AtomicU64 = AtomicU64::new(1);

pub(super) struct TempSandbox {
    dir: PathBuf,
}

impl TempSandbox {
    pub(super) fn new(label: &str) -> Self {
        let seq = TEST_SANDBOX_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "gift_c_abi_{}_{}_{}",
            label,
            std::process::id(),
            seq
        ));
        fs::create_dir_all(&dir).expect("create temp sandbox dir");
        Self { dir }
    }

    pub(super) fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for TempSandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

pub(super) fn encode_write_payload(rel_path: &str, data: &[u8]) -> (u64, Vec<u8>) {
    let mut buf = Vec::with_capacity(rel_path.len() + data.len());
    buf.extend_from_slice(rel_path.as_bytes());
    buf.extend_from_slice(data);
    (rel_path.len() as u64, buf)
}

#[test]
fn deterministic_c_abi_layout_sizes_and_offsets() {
    assert_eq!(core::mem::size_of::<HostOpCode>(), 4);
    assert_eq!(core::mem::size_of::<HostStatus>(), 4);
    assert_eq!(core::mem::size_of::<CapHandle>(), 8);
    assert_eq!(core::mem::size_of::<HostCallFrame>(), 32);
    assert_eq!(core::mem::size_of::<HostCallResult>(), 24);

    assert_eq!(core::mem::offset_of!(CapHandle, slot_idx), 0);
    assert_eq!(core::mem::offset_of!(CapHandle, generation), 4);
    assert_eq!(core::mem::offset_of!(HostCallFrame, opcode), 0);
    assert_eq!(core::mem::offset_of!(HostCallFrame, cap_mask), 4);
    assert_eq!(core::mem::offset_of!(HostCallFrame, arg0), 8);
    assert_eq!(core::mem::offset_of!(HostCallFrame, arg1), 16);
    assert_eq!(core::mem::offset_of!(HostCallFrame, arg2), 24);

    assert_eq!(core::mem::offset_of!(HostCallResult, status), 0);
    assert_eq!(core::mem::offset_of!(HostCallResult, _pad), 4);
    assert_eq!(core::mem::offset_of!(HostCallResult, value), 8);
    assert_eq!(core::mem::offset_of!(HostCallResult, bytes_len), 16);
    assert_eq!(core::mem::offset_of!(HostCallResult, _pad2), 20);

    assert_eq!(HostOpCode::ArenaAlloc as u32, 1);
    assert_eq!(HostOpCode::ArenaFree as u32, 2);
    assert_eq!(HostOpCode::ArenaWriteI64 as u32, 3);
    assert_eq!(HostOpCode::ArenaReadI64 as u32, 4);
    assert_eq!(HostOpCode::ClockMonoNs as u32, 10);
    assert_eq!(HostOpCode::ClockWallNs as u32, 11);
    assert_eq!(HostOpCode::FsWriteAtomic as u32, 20);
    assert_eq!(HostOpCode::FsRead as u32, 21);
    assert_eq!(HostOpCode::TcpLoopbackEcho as u32, 30);
    assert_eq!(HostOpCode::SchedStep as u32, 40);
}

#[test]
fn arena_alloc_write_read_free_and_uaf_via_abi_frames() {
    let sandbox = TempSandbox::new("arena_abi");
    let mut rt = NativeHostRuntime::with_sandbox(
        256,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );
    let arena_cap = rt
        .issue_capability(ABI_CAP_ARENA)
        .expect("issue arena capability");

    // Allocate 16 bytes (Normal).
    let (alloc_res, out) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_alloc(0, 16, AllocKind::Normal),
        &[],
    );
    assert!(out.is_empty());
    assert_eq!(alloc_res.status, HostStatus::Ok.code());
    assert_eq!(alloc_res.bytes_len, 16);
    let handle = alloc_res.as_arena_handle().expect("valid arena handle");
    assert_eq!(handle.slot, 0);
    assert_eq!(handle.generation, 1);
    assert_eq!(handle.len, 16);

    // Write negative i64 at offset 8 and read it back.
    let sentinel: i64 = -0x0123_4567_89ab_cdef;
    let (w_res, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_write_i64(0, handle, 8, sentinel),
        &[],
    );
    assert_eq!(w_res.status, HostStatus::Ok.code());

    let (r_res, _) =
        rt.call_with_handle(arena_cap, HostCallFrame::arena_read_i64(0, handle, 8), &[]);
    assert_eq!(r_res.status, HostStatus::Ok.code());
    assert_eq!(r_res.value, sentinel);

    // Out-of-bounds write is rejected cleanly.
    let (oob_res, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_write_i64(0, handle, 12, 7),
        &[],
    );
    assert_eq!(oob_res.status, HostStatus::ArenaOutOfBounds.code());

    // Free the handle.
    let (free_res, _) = rt.call_with_handle(arena_cap, HostCallFrame::arena_free(0, handle), &[]);
    assert_eq!(free_res.status, HostStatus::Ok.code());

    // Subsequent read, write, and double-free fail with ArenaUseAfterFree.
    let (uaf_read, _) =
        rt.call_with_handle(arena_cap, HostCallFrame::arena_read_i64(0, handle, 0), &[]);
    assert_eq!(uaf_read.status, HostStatus::ArenaUseAfterFree.code());

    let (uaf_write, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_write_i64(0, handle, 0, 99),
        &[],
    );
    assert_eq!(uaf_write.status, HostStatus::ArenaUseAfterFree.code());

    let (uaf_free, _) = rt.call_with_handle(arena_cap, HostCallFrame::arena_free(0, handle), &[]);
    assert_eq!(uaf_free.status, HostStatus::ArenaUseAfterFree.code());

    // Secret allocation blocks raw ABI reads and zeroizes on free.
    let (sec_res, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_alloc(0, 16, AllocKind::Secret),
        &[],
    );
    let sec_handle = sec_res.as_arena_handle().expect("valid secret handle");
    assert_eq!(sec_handle.slot, 0);
    assert_eq!(sec_handle.generation, 2);

    let (sec_read, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_read_i64(0, sec_handle, 0),
        &[],
    );
    assert_eq!(sec_read.status, HostStatus::SecretBoundaryViolation.code());

    let (sec_free, _) =
        rt.call_with_handle(arena_cap, HostCallFrame::arena_free(0, sec_handle), &[]);
    assert_eq!(sec_free.status, HostStatus::Ok.code());
    assert_eq!(rt.arena().stats().secret_zeroizations, 1);

    // Zero-size and quota-exceeded errors surface with exact status codes.
    let (zero_res, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_alloc(0, 0, AllocKind::Normal),
        &[],
    );
    assert_eq!(zero_res.status, HostStatus::ArenaZeroSize.code());

    let (quota_res, _) = rt.call_with_handle(
        arena_cap,
        HostCallFrame::arena_alloc(0, 1024, AllocKind::Normal),
        &[],
    );
    assert_eq!(quota_res.status, HostStatus::ArenaQuotaExceeded.code());
}
