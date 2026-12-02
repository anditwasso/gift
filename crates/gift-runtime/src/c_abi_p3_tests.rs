// SPDX-License-Identifier: Apache-2.0 WITH LLVM-exception
//! Unit tests for `c_abi` (part 3).

use super::tests_p1::TempSandbox;
use super::*;
use crate::async_sched::{NurseryPolicy, StepResult, TaskOutcome, TaskSpec};
use std::io::{Read, Write};
use std::thread;

#[test]
fn tcp_loopback_echo_and_non_loopback_rejection() {
    let sandbox = TempSandbox::new("tcp_echo");
    let caps = OsCapabilities::deny_all().with_net_loopback(true);
    let mut rt =
        NativeHostRuntime::with_sandbox(64, sandbox.path(), SchedulerConfig::default(), caps);
    let net_cap = rt
        .issue_capability(ABI_CAP_NET_LOOPBACK)
        .expect("issue loopback net capability");

    let listener = rt.os_host.tcp_bind_loopback(0).expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();

    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept client");
        let mut req = Vec::new();
        stream.read_to_end(&mut req).expect("read request");
        stream.write_all(&req).expect("write echo");
        stream.flush().expect("flush echo");
    });

    let msg = b"ping-via-c-abi";
    let (res, echoed) =
        rt.call_with_handle(net_cap, HostCallFrame::tcp_loopback_echo(0, port), msg);
    server.join().expect("server thread joined");

    assert_eq!(res.status, HostStatus::Ok.code());
    assert_eq!(res.value, msg.len() as i64);
    assert_eq!(res.bytes_len, msg.len() as u32);
    assert_eq!(echoed, msg);

    // Non-loopback IPv4 (8.8.8.8) passed in arg1 must be rejected.
    let non_loopback_ip = u32::from(Ipv4Addr::new(8, 8, 8, 8));
    let bad_frame = HostCallFrame::new(
        HostOpCode::TcpLoopbackEcho,
        0,
        port as u64,
        non_loopback_ip as u64,
        0,
    );
    let (bad_res, bad_out) = rt.call_with_handle(net_cap, bad_frame, b"blocked");
    assert_eq!(bad_res.status, HostStatus::NonLoopbackAddress.code());
    assert!(bad_out.is_empty());
}

#[test]
fn scheduler_step_and_unknown_opcode_via_trait() {
    let sandbox = TempSandbox::new("sched_abi");
    let mut rt = NativeHostRuntime::with_sandbox(
        64,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );

    let nursery = rt
        .scheduler_mut()
        .open_nursery(None, "abi-root", NurseryPolicy::FailFast, None)
        .expect("open nursery");
    let task_id = rt
        .scheduler_mut()
        .spawn_task(nursery, TaskSpec::new("worker"), |_ctx| {
            StepResult::Complete {
                outcome: TaskOutcome::Ok(42),
                fuel_used: 1,
                elapsed_ns: 10,
            }
        })
        .expect("spawn task");

    let abi: &mut dyn NativeHostAbi = &mut rt;
    let sched_cap = abi
        .issue_capability(ABI_CAP_SCHED | ABI_CAP_ARENA)
        .expect("issue sched+arena cap via trait");

    // First step polls the spawned task and returns its TaskId.
    let (step1, _) = abi.call_with_handle(sched_cap, HostCallFrame::sched_step(0), &[]);
    assert_eq!(step1.status, HostStatus::Ok.code());
    assert_eq!(step1.value, task_id.0 as i64);

    // Second step observes an empty ready queue and returns 0.
    let (step2, _) = abi.call_with_handle(sched_cap, HostCallFrame::sched_step(0), &[]);
    assert_eq!(step2.status, HostStatus::Ok.code());
    assert_eq!(step2.value, 0);

    // Unknown opcode returns UnknownOpcode.
    let unknown = HostCallFrame {
        opcode: 999,
        cap_mask: 0,
        arg0: 0,
        arg1: 0,
        arg2: 0,
    };
    let (unk_res, _) = abi.call_with_handle(sched_cap, unknown, &[]);
    assert_eq!(unk_res.status, HostStatus::UnknownOpcode.code());

    // Invalid AllocKind returns InvalidArg.
    let bad_kind = HostCallFrame::new(HostOpCode::ArenaAlloc, 0, 8, 99, 0);
    let (bad_res, _) = abi.call_with_handle(sched_cap, bad_kind, &[]);
    assert_eq!(bad_res.status, HostStatus::InvalidArg.code());

    assert_eq!(
        rt.scheduler().task_outcome(task_id),
        Some(&TaskOutcome::Ok(42))
    );
}

#[test]
fn panic_firewall_catches_internal_panic_and_poisons_runtime() {
    let sandbox = TempSandbox::new("panic_firewall");
    let mut rt = NativeHostRuntime::with_sandbox(
        64,
        sandbox.path(),
        SchedulerConfig::default(),
        OsCapabilities::deny_all(),
    );
    let sched_cap = rt
        .issue_capability(ABI_CAP_SCHED)
        .expect("issue sched capability");

    let nursery = rt
        .scheduler_mut()
        .open_nursery(None, "panic-root", NurseryPolicy::FailFast, None)
        .expect("open nursery");
    rt.scheduler_mut()
        .spawn_task(nursery, TaskSpec::new("panicker"), |_ctx| -> StepResult {
            panic!("simulated host callback panic")
        })
        .expect("spawn panicking task");

    // Internal panic must not unwind; it converts deterministically to InternalPanic.
    let (res, out) = rt.call_with_handle(sched_cap, HostCallFrame::sched_step(0), &[]);
    assert!(out.is_empty());
    assert_eq!(res.status, AbiStatus::InternalPanic.code());
    assert!(rt.is_poisoned());

    // Subsequent boundary calls fail closed with RuntimePoisoned.
    let (after_res, _) = rt.call_with_handle(sched_cap, HostCallFrame::sched_step(0), &[]);
    assert_eq!(after_res.status, AbiStatus::RuntimePoisoned.code());
    assert_eq!(
        rt.issue_capability(ABI_CAP_ARENA),
        Err(AbiStatus::RuntimePoisoned)
    );
    assert_eq!(
        rt.revoke_capability(sched_cap),
        Err(AbiStatus::RuntimePoisoned)
    );
}
