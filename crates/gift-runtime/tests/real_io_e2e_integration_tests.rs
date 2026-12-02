// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! End-to-end integration tests for real OS filesystem I/O, loopback TCP (`127.0.0.1:0`),
//! C-ABI capability/secret isolation (`HostCallResult` + `verify_zero_pad_result`), and
//! deterministic `GFTREC01` flight-recorder export and bit-exact replay parity.

#![forbid(unsafe_code)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::thread;

use gift_runtime::arena::AllocKind;
use gift_runtime::async_sched::SchedulerConfig;
use gift_runtime::c_abi::{
    ABI_CAP_ARENA, ABI_CAP_FS_READ, ABI_CAP_FS_WRITE, ABI_CAP_NET_LOOPBACK, HostCallFrame,
    HostStatus, NativeHostRuntime, verify_zero_pad_result,
};
use gift_runtime::dst_runtime::{GFTREC01_MAGIC, SimFault, SimRuntime};
use gift_runtime::os_runtime::OsCapabilities;

/// RAII temporary directory under `std::env::temp_dir()` cleaned up on drop.
struct TempSandboxDir {
    path: PathBuf,
}

impl TempSandboxDir {
    fn create(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("gift_w5_t07_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp sandbox dir");
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempSandboxDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

#[test]
fn real_os_fs_write_read_roundtrip_and_capability_gate_via_c_abi() {
    let sandbox = TempSandboxDir::create("fs_e2e");
    let rel_path = "ledger_snapshot.txt";
    let body = b"tx=42;amount=150;conserved=true";

    let mut write_payload = Vec::with_capacity(rel_path.len() + body.len());
    write_payload.extend_from_slice(rel_path.as_bytes());
    write_payload.extend_from_slice(body);

    // 1. Deny-by-default runtime without FS capabilities must reject write and read.
    let mut denied_rt = NativeHostRuntime::with_sandbox(
        1024,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );
    let (denied_write, _) = denied_rt.call(
        HostCallFrame::fs_write_atomic(ABI_CAP_FS_WRITE, rel_path.len() as u64),
        &write_payload,
    );
    assert_eq!(denied_write.status, HostStatus::CapabilityDenied.code());
    assert!(verify_zero_pad_result(&denied_write));

    let (denied_read, denied_bytes) =
        denied_rt.call(HostCallFrame::fs_read(ABI_CAP_FS_READ), rel_path.as_bytes());
    assert_eq!(denied_read.status, HostStatus::CapabilityDenied.code());
    assert!(denied_bytes.is_empty());
    assert!(verify_zero_pad_result(&denied_read));

    // 2. Authorized runtime with AllowFs (read + write) succeeds and preserves bytes exactly.
    let fs_caps = OsCapabilities::deny_all()
        .with_fs_write(true)
        .with_fs_read(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(1024, sandbox.path(), SchedulerConfig::default(), fs_caps);
    let cap = rt
        .issue_capability(ABI_CAP_FS_WRITE | ABI_CAP_FS_READ)
        .expect("issue fs capability handle");

    let (write_res, _) = rt.call_with_handle(
        cap,
        HostCallFrame::fs_write_atomic(0, rel_path.len() as u64),
        &write_payload,
    );
    assert!(write_res.is_ok(), "atomic fs write failed: {write_res:?}");
    assert_eq!(write_res.value, body.len() as i64);
    assert!(verify_zero_pad_result(&write_res));

    let (read_res, read_bytes) =
        rt.call_with_handle(cap, HostCallFrame::fs_read(0), rel_path.as_bytes());
    assert!(read_res.is_ok(), "fs read failed: {read_res:?}");
    assert_eq!(read_res.bytes_len as usize, body.len());
    assert_eq!(read_bytes.as_slice(), body);
    assert!(verify_zero_pad_result(&read_res));

    // 3. Path traversal must fail closed even with FS capabilities granted.
    let (trav_res, trav_bytes) =
        rt.call_with_handle(cap, HostCallFrame::fs_read(0), b"../outside.txt");
    assert_eq!(trav_res.status, HostStatus::PathTraversal.code());
    assert!(trav_bytes.is_empty());
    assert!(verify_zero_pad_result(&trav_res));

    // 4. Revoking the capability handle immediately blocks subsequent reads.
    rt.revoke_capability(cap).expect("revoke fs capability");
    let (revoked_res, _) = rt.call_with_handle(cap, HostCallFrame::fs_read(0), rel_path.as_bytes());
    assert_eq!(revoked_res.status, HostStatus::CapabilityDenied.code());
    assert!(verify_zero_pad_result(&revoked_res));
}

#[test]
fn real_os_loopback_tcp_roundtrip_gated_by_allow_net_and_secret_isolation() {
    let sandbox = TempSandboxDir::create("tcp_e2e");
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback ephemeral port");
    let port = listener.local_addr().expect("local_addr").port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept loopback client");
        let mut req = Vec::new();
        stream.read_to_end(&mut req).expect("read request bytes");
        let mut resp = b"ECHO:".to_vec();
        resp.extend_from_slice(&req);
        stream.write_all(&resp).expect("write echo response");
        stream.flush().expect("flush echo response");
    });

    // 1. Denied without AllowNet capability.
    let mut denied_rt = NativeHostRuntime::with_sandbox(
        1024,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );
    let (denied_net, denied_out) = denied_rt.call(
        HostCallFrame::tcp_loopback_echo(ABI_CAP_NET_LOOPBACK, port),
        b"blocked",
    );
    assert_eq!(denied_net.status, HostStatus::CapabilityDenied.code());
    assert!(denied_out.is_empty());
    assert!(verify_zero_pad_result(&denied_net));

    // 2. Authorized loopback TCP round-trip with AllowNet.
    let net_caps = OsCapabilities::deny_all().with_net_loopback(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(1024, sandbox.path(), SchedulerConfig::default(), net_caps);
    let cap = rt
        .issue_capability(ABI_CAP_NET_LOOPBACK | ABI_CAP_ARENA)
        .expect("issue net+arena cap");

    let ping = b"gift-loopback-ping";
    let (tcp_res, tcp_resp) =
        rt.call_with_handle(cap, HostCallFrame::tcp_loopback_echo(0, port), ping);
    assert!(tcp_res.is_ok(), "loopback tcp echo failed: {tcp_res:?}");
    assert_eq!(tcp_resp.as_slice(), b"ECHO:gift-loopback-ping");
    assert_eq!(tcp_res.bytes_len as usize, tcp_resp.len());
    assert!(verify_zero_pad_result(&tcp_res));

    server.join().expect("join loopback server thread");

    // 3. SecretBoundaryViolation isolation: secret arena slot cannot be read across C-ABI.
    let (alloc_res, _) = rt.call_with_handle(
        cap,
        HostCallFrame::arena_alloc(0, 16, AllocKind::Secret),
        &[],
    );
    assert!(alloc_res.is_ok());
    assert!(verify_zero_pad_result(&alloc_res));
    let secret_handle = alloc_res.as_arena_handle().expect("secret arena handle");
    assert!(rt.arena().is_secret(secret_handle));

    let (write_sec, _) = rt.call_with_handle(
        cap,
        HostCallFrame::arena_write_i64(0, secret_handle, 0, 0x5E_C0_DE),
        &[],
    );
    assert!(write_sec.is_ok());
    assert!(verify_zero_pad_result(&write_sec));

    let (read_sec, _) =
        rt.call_with_handle(cap, HostCallFrame::arena_read_i64(0, secret_handle, 0), &[]);
    assert_eq!(read_sec.status, HostStatus::SecretBoundaryViolation.code());
    assert!(verify_zero_pad_result(&read_sec));
}

#[test]
fn gftrec01_flight_recorder_export_decode_and_bit_exact_replay_parity() {
    let run_scenario = |seed: u64| {
        let mut sim = SimRuntime::new(seed);
        sim.schedule_with_fault(10, "ledger_node", 101, SimFault::None);
        sim.schedule_with_fault(25, "clearing_node", 202, SimFault::NetworkDrop);
        sim.schedule_with_fault(40, "audit_node", 303, SimFault::DiskTimeout);
        sim.schedule(60, "ledger_node", 404);
        let steps = sim.drain_all();
        assert!(steps >= 4);
        sim
    };

    let seed = 0x5EED_CAFE_0001u64;
    let sim_a = run_scenario(seed);
    let sim_b = run_scenario(seed);

    // 1. Deterministic bit-exact export parity across independent runs.
    let bytes_a = sim_a.try_export_gftrec01().expect("export GFTREC01 A");
    let bytes_b = sim_b.try_export_gftrec01().expect("export GFTREC01 B");
    assert_eq!(bytes_a, bytes_b, "GFTREC01 exports must be bit-identical");

    // 2. Decode GFTREC01 binary header: [magic: 8B][seed: u64 LE][trace_len: u32 LE].
    assert!(bytes_a.len() >= 20);
    assert_eq!(&bytes_a[..8], &GFTREC01_MAGIC);
    let decoded_seed = u64::from_le_bytes(bytes_a[8..16].try_into().expect("8B seed"));
    let decoded_len = u32::from_le_bytes(bytes_a[16..20].try_into().expect("4B len")) as usize;
    assert_eq!(decoded_seed, seed);
    assert_eq!(decoded_len, sim_a.trace().len());

    // 3. Verify frame export consistency and bit-exact replay parity.
    let frames = sim_a.export_gftrec01_frames();
    assert_eq!(frames.len(), decoded_len);
    for (idx, (seq, ts_ns, payload)) in frames.iter().enumerate() {
        assert_eq!(*seq as usize, idx);
        assert!(*ts_ns > 0);
        assert!(!payload.is_empty());
    }
    assert!(sim_b.verify_replay_parity(&bytes_a).is_ok());

    // 4. Fail-closed detection on tampered recording or corrupted magic header.
    let mut tampered_body = bytes_a.clone();
    let last = tampered_body.len() - 1;
    tampered_body[last] ^= 0xFF;
    assert!(sim_b.verify_replay_parity(&tampered_body).is_err());

    let mut bad_magic = bytes_a;
    bad_magic[0] ^= 0xFF;
    assert!(sim_b.verify_replay_parity(&bad_magic).is_err());
}
