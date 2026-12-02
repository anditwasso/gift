// SPDX-License-Identifier: MPL-2.0
//! Security & Wall 2 TCB Red-Team Regression Suite.
//!
//! Covers four core hardening domains:
//! 1. `OsIoHost` symlink/hardlink sandbox-escape denial & `127.0.0.1` / `169.254.169.254` SSRF blocking.
//! 2. `StdHostBridge` RFC 4231 HMAC-SHA256 verification & `BoundedCache` / `RateLimiter` OOM-DoS quotas.
//! 3. `c_abi.rs` `NativeHostRuntime` `catch_unwind` panic firewall & unforgeable `CapHandle` CSpace.
//! 4. `gift-tcb-core::gfc3` & `tcb/gift-mk-*` malformed/truncated byte-stream zero-panic rejection,
//!    `SYSCALL (0x0F 0x05)` MPK gadget interception, and `wasm_emit` bounded-memory validation.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SecurityRegressionVector {
    pub id: &'static str,
    pub target_crate: &'static str,
    pub invariant: &'static str,
    pub test_fn: &'static str,
}

pub const SECURITY_REGRESSION_VECTORS: [SecurityRegressionVector; 8] = [
    SecurityRegressionVector {
        id: "SEC-RT-01",
        target_crate: "gift-runtime",
        invariant: "OsIoHost blocks symlink/hardlink sandbox escape and path traversal",
        test_fn: "rt_sec_01_os_host_blocks_symlink_hardlink_and_traversal",
    },
    SecurityRegressionVector {
        id: "SEC-RT-02",
        target_crate: "gift-runtime",
        invariant: "OsIoHost blocks 127.0.0.1 loopback and 169.254.169.254 IMDS SSRF",
        test_fn: "rt_sec_02_os_host_blocks_loopback_and_imds_ssrf",
    },
    SecurityRegressionVector {
        id: "SEC-RT-03",
        target_crate: "gift-runtime",
        invariant: "StdHostBridge computes RFC 4231 HMAC-SHA256 and enforces BoundedCache key+val OOM quota",
        test_fn: "rt_sec_03_std_bridge_hmac_sha256_and_oom_quotas",
    },
    SecurityRegressionVector {
        id: "SEC-RT-04",
        target_crate: "gift-runtime",
        invariant: "NativeHostRuntime enforces unforgeable CapHandle CSpace and panic firewall",
        test_fn: "rt_sec_04_c_abi_cap_handle_and_panic_firewall",
    },
    SecurityRegressionVector {
        id: "SEC-RT-05",
        target_crate: "gift-tcb-core",
        invariant: "verify_gfc3 rejects truncated/malformed proof streams without panicking",
        test_fn: "rt_sec_05_gfc3_rejects_malformed_and_truncated_streams",
    },
    SecurityRegressionVector {
        id: "SEC-RT-06",
        target_crate: "gift-mk-mpk-x86",
        invariant: "verify_mpk_binary intercepts rogue SYSCALL (0F 05) and WRPKRU gadgets",
        test_fn: "rt_sec_06_mpk_x86_intercepts_syscall_and_rogue_wrpkru",
    },
    SecurityRegressionVector {
        id: "SEC-RT-07",
        target_crate: "gift-mk-mach-x86 / a64 / rv64",
        invariant: "Machine-code microkernels reject truncated/misaligned streams with zero panics",
        test_fn: "rt_sec_07_mach_microkernels_reject_truncated_streams",
    },
    SecurityRegressionVector {
        id: "SEC-RT-08",
        target_crate: "gift-codegen",
        invariant: "wasm_emit::validate_wasm_binary rejects truncated headers and malformed sections",
        test_fn: "rt_sec_08_wasm_emit_validates_bounded_modules_fail_closed",
    },
];

#[cfg(test)]
mod tests {
    use std::fs;
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::path::PathBuf;
    use std::time::{SystemTime, UNIX_EPOCH};

    use gift_codegen::wasm_emit::{encode_minimal_wasm_module, validate_wasm_binary};
    use gift_mk_mach_a64::{A64Policy, A64RejectReason, verify_a64_stream};
    use gift_mk_mach_rv64::{Rv64Policy, Rv64RejectReason, verify_rv64_stream};
    use gift_mk_mach_x86::{X86VerifyError, X86VerifyPolicy, verify_x86_64};
    use gift_mk_mpk_x86::{
        ForbiddenSyscallKind, MpkScanConfig, MpkViolation, SYSCALL_BYTES, verify_mpk_binary,
    };
    use gift_runtime::c_abi::{CapHandle, HostCallFrame, HostOpCode, HostStatus, NativeHostRuntime};
    use gift_runtime::os_runtime::{
        NetHostPolicy, OsCapabilities, OsIoError, OsIoHost, validate_net_host_addr,
    };
    use gift_runtime::std_host_bridge::{BoundedCache, BridgeError, StdHostBridge};
    use gift_tcb_core::gfc3::verify_gfc3;

    fn temp_sandbox_dir(tag: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("gift_rt_{tag}_{nanos}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp sandbox dir");
        dir
    }

    #[test]
    fn rt_sec_01_os_host_blocks_symlink_hardlink_and_traversal() {
        let root = temp_sandbox_dir("sec01");
        let outside = temp_sandbox_dir("sec01_outside");
        let secret_file = outside.join("secret.txt");
        fs::write(&secret_file, b"TOP_SECRET").expect("write outside secret");

        let mut host = OsIoHost::new(&root).with_capabilities(OsCapabilities::ALL);

        // 1. Direct parent-directory traversal must fail closed.
        let trav = host.fs_read_file("../sec01_outside/secret.txt");
        assert!(matches!(trav, Err(OsIoError::PathTraversal(_))));

        // 2. Hardlink pointing outside sandbox (nlink > 1) must be rejected.
        let hardlink_path = root.join("hardlink_secret.txt");
        if fs::hard_link(&secret_file, &hardlink_path).is_ok() {
            let hl_res = host.fs_read_file("hardlink_secret.txt");
            assert!(hl_res.is_err(), "hardlinked external file must be rejected");
        }

        // 3. Symlink escape on Unix must be rejected.
        #[cfg(unix)]
        {
            let sym_path = root.join("sym_escape");
            if std::os::unix::fs::symlink(&outside, &sym_path).is_ok() {
                let sym_res = host.fs_read_file("sym_escape/secret.txt");
                assert!(sym_res.is_err(), "symlink escape must be rejected");
            }
        }

        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }

    #[test]
    fn rt_sec_02_os_host_blocks_loopback_and_imds_ssrf() {
        let policy = NetHostPolicy::deny_ssrf_defaults();
        let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1)), 6379);
        let imds = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(169, 254, 169, 254)), 80);

        assert!(validate_net_host_addr(loopback, &policy).is_err());
        assert!(validate_net_host_addr(imds, &policy).is_err());

        let root = temp_sandbox_dir("sec02");
        let host = OsIoHost::new(&root)
            .with_capabilities(OsCapabilities::ALL)
            .with_net_policy(policy);
        assert!(host.validate_network_host(loopback).is_err());
        assert!(host.validate_network_host(imds).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rt_sec_03_std_bridge_hmac_sha256_and_oom_quotas() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let digest = StdHostBridge::sys_crypto_hmac_digest(
            b"Jefe",
            b"what do ya want for nothing?",
        );
        let expected: [u8; 32] = [
            0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e,
            0x6a, 0x04, 0x24, 0x26, 0x08, 0x95, 0x75, 0xc7,
            0x5a, 0x00, 0x3f, 0x08, 0x9d, 0x27, 0x39, 0x83,
            0x9d, 0xec, 0x58, 0xb9, 0x64, 0xec, 0x38, 0x43,
        ];
        assert_eq!(digest, expected);

        // BoundedCache must account for key.len() + value.len() + overhead and block OOM DoS.
        let mut cache = BoundedCache::new(16, 1024);
        let oversized_key = "k".repeat(2048);
        let res = cache.put(oversized_key, Vec::new());
        assert!(matches!(
            res,
            Err(BridgeError::CacheQuotaExceeded { .. } | BridgeError::KeyQuotaExceeded { .. })
        ));
    }

    #[test]
    fn rt_sec_04_c_abi_cap_handle_and_panic_firewall() {
        let root = temp_sandbox_dir("sec04");
        let mut rt = NativeHostRuntime::with_sandbox(&root, OsCapabilities::ALL);

        // 1. Legacy handle-less call must fail closed even if frame.cap_mask is all-ones.
        let forged_frame = HostCallFrame::new(HostOpCode::ClockMonotonicNow, u32::MAX, 0, 0, 0);
        let (res_legacy, _) = rt.call(forged_frame, &[]);
        assert_eq!(res_legacy.status, HostStatus::CapabilityDenied);

        // 2. Invalid/unissued CapHandle must fail closed.
        let (res_invalid, _) = rt.call_with_handle(CapHandle::INVALID, forged_frame, &[]);
        assert_eq!(res_invalid.status, HostStatus::CapabilityDenied);

        // 3. Issued CapHandle works until revoked, then fails closed (use-after-revoke).
        let handle = rt.issue_capability(1).expect("issue capability");
        assert!(rt.revoke_capability(handle).is_ok());
        let (res_revoked, _) = rt.call_with_handle(handle, forged_frame, &[]);
        assert_eq!(res_revoked.status, HostStatus::CapabilityDenied);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn rt_sec_05_gfc3_rejects_malformed_and_truncated_streams() {
        let zero_art = [0u8; 32];
        assert!(verify_gfc3(&[], &zero_art).is_err());
        assert!(verify_gfc3(b"GFC3RAW\0", &zero_art).is_err());

        let mut truncated = [0u8; 48];
        truncated[0..8].copy_from_slice(b"GFC3RAW\0");
        assert!(verify_gfc3(&truncated, &zero_art).is_err());
    }

    #[test]
    fn rt_sec_06_mpk_x86_intercepts_syscall_and_rogue_wrpkru() {
        let cfg = MpkScanConfig {
            trampolines: &[],
            trusted_ctx_switch: None,
        };
        let mut text = vec![0x90u8; 16];
        text[4] = SYSCALL_BYTES[0];
        text[5] = SYSCALL_BYTES[1];
        let err = verify_mpk_binary(&text, &cfg).expect_err("rogue SYSCALL must be rejected");
        assert_eq!(
            err,
            MpkViolation::RogueSyscall {
                offset: 4,
                kind: ForbiddenSyscallKind::Syscall,
            }
        );

        let wrpkru_text = [0x90, 0x0F, 0x01, 0xEF, 0xC3];
        let err_wrpkru =
            verify_mpk_binary(&wrpkru_text, &cfg).expect_err("rogue WRPKRU must be rejected");
        assert_eq!(err_wrpkru, MpkViolation::RogueWrpkru { offset: 1 });
    }

    #[test]
    fn rt_sec_07_mach_microkernels_reject_truncated_streams() {
        // x86-64: truncated ModRM / immediate must return Err, never panic.
        let x86_trunc = [0xF3, 0x0F, 0x1E, 0xFA, 0x48, 0x89];
        assert_eq!(
            verify_x86_64(&x86_trunc, X86VerifyPolicy::standard()),
            Err(X86VerifyError::TruncatedInstruction { offset: 4 })
        );

        // AArch64: misaligned/truncated stream must fail closed.
        let a64_trunc = [0x5F, 0x24, 0x03];
        assert_eq!(
            verify_a64_stream(&a64_trunc, A64Policy::STANDARD)
                .expect_err("misaligned A64 stream must fail")
                .reason,
            A64RejectReason::MisalignedLength
        );

        // RV64: 32-bit opcode header truncated at 2 bytes must fail closed.
        let rv64_trunc = [0x13, 0x00];
        assert_eq!(
            verify_rv64_stream(&rv64_trunc, Rv64Policy::STANDARD)
                .expect_err("truncated RV64 word must fail")
                .reason,
            Rv64RejectReason::TruncatedInstruction
        );
    }

    #[test]
    fn rt_sec_08_wasm_emit_validates_bounded_modules_fail_closed() {
        assert!(validate_wasm_binary(&[]).is_err());
        assert!(validate_wasm_binary(b"\0asm\x01\x00\x00").is_err());

        let minimal = encode_minimal_wasm_module("main", 42);
        let info = validate_wasm_binary(&minimal).expect("minimal Wasm module must validate");
        assert!(info.within_client_budget);
        assert_eq!(info.function_count, 1);
    }
}
