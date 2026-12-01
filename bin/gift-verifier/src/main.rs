#![forbid(unsafe_code)]

use std::{env, fmt::Debug, fs, process::ExitCode};

use gift_tcb_core::gfc3::{
    GFC3_VERSION, Gfc3Header, OP_RUP_ADD, TERM_VAR, compute_cert_sha256, compute_vc_sha256,
    step_tag, verify_gfc3,
};
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId, sha256::Sha256};
use gift_verdict_mux::{
    CORE_BIT, EXT_VALID_MASK, GateId,
    GateId::{Gate1Gfc3, Gate2SrcMem as G2, Gate3MachSec as G3, Gate4Domain as G4},
    GateReport, GateVerdict, MK_VALID_MASK, OverallVerdict, VerdictMux,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

type MkEntry = (GateId, MkId, &'static str, &'static [u8]);

fn acc(ok: bool, r: CoreReceipt, msg: &str) -> Result<CoreReceipt, String> {
    ok.then_some(r).ok_or_else(|| msg.to_owned())
}

fn err_tag<E: Debug>(tag: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{tag}: {e:?}")
}

macro_rules! mks {
    ($(($g:expr, $c:ident, $n:expr, $t:expr, $probe:expr)),* $(,)?) => {
        /// All 12 Tier-1 TCB micro-kernels wired into the 4-Gate dispatcher.
        const MICROKERNELS: [MkEntry; 12] = [$(($g, $c::MK_ID, $n, $t)),*];
        fn invoke_all_microkernels() -> Result<[CoreReceipt; 12], String> {
            Ok([$($probe?),*])
        }
    };
}

mks! {
    (G2, gift_mk_src_za, "gift-mk-src-za", b"MK01-SRC-ZA", {
        use gift_mk_src_za::*;
        let r = verify_zone_a(&ZoneATransition {
            source_bytes: b"fn f()->u64{0}", purity: ZoneAPurityFlags::PURE_TOTAL,
            inputs: &[1], outputs: &[1], termination_steps: &[],
        });
        acc(r.is_accepted(), r.receipt, "mk01 src-za rejected")
    }),
    (G2, gift_mk_memir, "gift-mk-memir", b"MK02-MEMIR", {
        use gift_mk_memir::*;
        let r = verify_memir(&MemIrCertificate {
            box1_resources: &[1], cfg_paths: &[CfgPath { path_id: 0, box1_uses: &[1] }],
            active_borrows: &[], stack_frame_bytes: 64, reuse_tokens: &[], cow_fallback_count: 0,
        });
        acc(r.is_accepted(), r.receipt, "mk02 memir rejected")
    }),
    (G3, gift_mk_mach_rv64, "gift-mk-mach-rv64", b"MK03-MACH-RV64",
        gift_mk_mach_rv64::verify_rv64_stream(&0x0000_8067u32.to_le_bytes(), gift_mk_mach_rv64::Rv64Policy::CONSTANT_TIME)
            .map(|r| r.receipt).map_err(err_tag("mk03 rv64"))),
    (G3, gift_mk_mach_a64, "gift-mk-mach-a64", b"MK04-MACH-A64", {
        use gift_mk_mach_a64::*;
        let code = [INSN_BTI_C.to_le_bytes(), 0xD65F_03C0u32.to_le_bytes()].concat();
        verify_a64_stream(&code, A64Policy::CONSTANT_TIME).map(|r| r.receipt).map_err(err_tag("mk04 a64"))
    }),
    (G3, gift_mk_mach_x86, "gift-mk-mach-x86", b"MK05-MACH-X86",
        gift_mk_mach_x86::verify_x86_64(&[0xF3, 0x0F, 0x1E, 0xFA, 0xC3], gift_mk_mach_x86::X86VerifyPolicy::constant_time())
            .map(|r| r.receipt).map_err(err_tag("mk05 x86"))),
    (G3, gift_mk_mach_wasm, "gift-mk-mach-wasm", b"MK06-MACH-WASM",
        gift_mk_mach_wasm::verify_wasm_det(
            &[0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 5, 4, 1, 1, 1, 4, 10, 5, 1, 3, 0, 1, 0x0B],
            gift_mk_mach_wasm::WasmDetPolicy::standard(),
        ).map(|r| r.receipt).map_err(err_tag("mk06 wasm"))),
    (G4, gift_mk_epoch_lens, "gift-mk-epoch-lens", b"MK07-EPOCH-LENS", {
        use gift_mk_epoch_lens::*;
        let lens = EpochLens::<(), ()>::new(1, 2, &[1], &[], &[1], &[], &[TagTransition::Map { from: 1, to: 1 }], [1; 32], [1; 32]);
        verify_epoch_lens(&lens).map(|r| r.receipt).map_err(err_tag("mk07 epoch"))
    }),
    (G4, gift_mk_gpu_spirv, "gift-mk-gpu-spirv", b"MK08-GPU-SPIRV", {
        use gift_mk_gpu_spirv::*;
        let words = [SPIRV_MAGIC, 0x0001_0500, 0, 8, 0, (5 << 16) | 54, 1, 2, 0, 1, (2 << 16) | 248, 3, (1 << 16) | 253, (1 << 16) | 56];
        verify_spirv(&words, SpirvLimits::DEFAULT).map(|r| r.receipt).map_err(err_tag("mk08 spirv"))
    }),
    (G4, gift_mk_mmio_svd, "gift-mk-mmio-svd", b"MK09-MMIO-SVD", {
        use gift_mk_mmio_svd::*;
        verify_mmio(
            &[SvdRegister { base: 0x4000_0000, offset: 0, width: 4, access: RegAccess::ReadOnly }],
            &[MmioAccess { addr: 0x4000_0000, width: 4, kind: AccessKind::Read }],
        ).map(|r| r.receipt).map_err(err_tag("mk09 mmio"))
    }),
    (G4, gift_mk_rtic_srp, "gift-mk-rtic-srp", b"MK10-RTIC-SRP", {
        use gift_mk_rtic_srp::*;
        verify_srp(&SrpSystem {
            tasks: &[SrpTask { id: 0, priority: 1, wcet: 1, period: 10, deadline: 10, accesses: &[] }],
            resources: &[], lock_edges: &[],
        }).map(|r| r.receipt).map_err(err_tag("mk10 srp"))
    }),
    (G3, gift_mk_mpk_x86, "gift-mk-mpk-x86", b"MK11-MPK-X86", {
        use gift_mk_mpk_x86::*;
        verify_mpk_binary(&[0x90; 16], &MpkScanConfig { trampolines: &[], trusted_ctx_switch: None })
            .map(|r| r.receipt).map_err(err_tag("mk11 mpk"))
    }),
    (G3, gift_mk_crypto_ct, "gift-mk-crypto-ct", b"MK12-CRYPTO-CT", {
        use gift_mk_crypto_ct::*;
        use gift_mk_crypto_ct::EpilogueOp as EO;
        verify_ct_module(&CtModule {
            functions: &[CtFunction {
                id: 1, in_gift_ct_section: true, secret_param_mask: 0,
                instrs: &[CtInstr::LoadImm { dst: Reg(0) }],
                epilogue: &[EO::ZeroSimdAndFlags, EO::ZeroCallerSaved, EO::ZeroLocalSlots, EO::RestoreCalleeSaved, EO::ZeroCalleeSaveSlots, EO::PopStackFrame, EO::RetInstr],
            }],
            ct_abi_taint_sha256: [1; 32],
        }).map(|r| r.receipt).map_err(err_tag("mk12 ct"))
    }),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Action {
    Help,
    Version,
    Gates,
    SelfTest,
    VerifyGfc3 {
        path: String,
        artifact_sha256: [u8; 32],
        artifact_path: Option<String>,
    },
}

fn parse_hex32(raw: &str) -> Result<[u8; 32], String> {
    if raw.len() != 64 {
        return Err(format!(
            "expected 64 hex chars for sha256, got {}",
            raw.len()
        ));
    }
    let mut out = [0u8; 32];
    for (i, chunk) in raw.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(chunk).map_err(|_| "invalid utf-8 in hex")?;
        out[i] = u8::from_str_radix(s, 16).map_err(|_| format!("invalid hex byte: {s}"))?;
    }
    Ok(out)
}

fn to_hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn parse_args<I: IntoIterator<Item = S>, S: Into<String>>(args: I) -> Result<Action, String> {
    let mut iter = args.into_iter().map(Into::into);
    let (mut gfc3_path, mut sha, mut art_path) = (None, None, None);
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--version" | "-V" => return Ok(Action::Version),
            "--gates" => return Ok(Action::Gates),
            "--self-test" => return Ok(Action::SelfTest),
            "--verify-gfc3" => {
                gfc3_path = Some(iter.next().ok_or("missing path for --verify-gfc3")?)
            }
            "--artifact" => art_path = Some(iter.next().ok_or("missing path for --artifact")?),
            "--artifact-sha256" => {
                let h = iter.next().ok_or("missing hex for --artifact-sha256")?;
                sha = Some(parse_hex32(&h)?);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if art_path.is_some() && sha.is_some() {
        return Err("cannot specify both --artifact and --artifact-sha256".to_owned());
    }
    match gfc3_path {
        Some(_path) if art_path.is_none() && sha.is_none() => {
            Err("--verify-gfc3 requires --artifact <path> or --artifact-sha256 <hex64>".to_owned())
        }
        Some(path) => Ok(Action::VerifyGfc3 {
            path,
            artifact_sha256: sha.unwrap_or([0u8; 32]),
            artifact_path: art_path,
        }),
        None => Ok(Action::Help),
    }
}

fn format_gates() -> String {
    std::iter::once("Gate1 (GFC3-v1):        bit=0  gift-tcb-core (GATE1-GFC3-V1)".to_owned())
        .chain(MICROKERNELS.iter().map(|&(gate, mk_id, name, tag)| {
            let tag = std::str::from_utf8(tag).unwrap_or("UNKNOWN");
            format!("{gate:?}: bit={:<2} {name} ({tag})", mk_id.get())
        }))
        .collect::<Vec<_>>()
        .join("\n")
}

fn build_selftest_gfc3(artifact: &[u8; 32]) -> Vec<u8> {
    let (s1, s2, s3): (&[u8], &[u8], &[u8]) = (
        &[0x03, TERM_VAR, 0, 0x01],
        &[0x05, 0, 0x03, 0x01, 0, 0x03, 0x03],
        &[step_tag(OP_RUP_ADD, 0), 0x01, 0x05, 0x03, 0x05],
    );
    let vc = compute_vc_sha256(s1, s2);
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: (s1.len() + s2.len() + s3.len()) as u32,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 = compute_cert_sha256(artifact, &hdr.prefix_bytes(), &vc, s3);
    [&hdr.to_bytes(), s1, s2, s3].concat()
}

fn gfc3_report(v: GateVerdict, e: EvidenceLevel, d: [u8; 32], ext: u16) -> GateReport {
    GateReport {
        gate: Gate1Gfc3,
        domain_tag: Gate1Gfc3.domain_tag(),
        verdict: v,
        evidence: e,
        witness_digest: d,
        mk_mask: CORE_BIT,
        invoked_ext_mask: ext,
    }
}

fn run_self_test() -> Result<String, String> {
    let artifact = Sha256::digest(b"gift-verifier-self-test-v1");
    let proof = build_selftest_gfc3(&artifact);
    let gfc3 = verify_gfc3(&proof, &artifact).map_err(|e| format!("gate1 gfc3 failed: {e:?}"))?;

    let mut mux = VerdictMux::strict_all_gates(MK_VALID_MASK, 0);
    mux.record(gfc3_report(
        GateVerdict::Proven,
        EvidenceLevel::Proven,
        gfc3.vc_sha256,
        gfc3.invoked_ext_mask,
    ));
    for (&(gate, mk_id, name, domain_tag), receipt) in
        MICROKERNELS.iter().zip(invoke_all_microkernels()?)
    {
        if receipt.mk_id() != mk_id || receipt.evidence() != EvidenceLevel::Proven {
            return Err(format!("receipt self-check failed for {name}"));
        }
        mux.record(GateReport {
            gate,
            domain_tag,
            verdict: GateVerdict::Proven,
            evidence: receipt.evidence(),
            witness_digest: *receipt.digest(),
            mk_mask: 1u16 << mk_id.get(),
            invoked_ext_mask: 0,
        });
    }
    let att = mux.finalize();
    if att.overall != OverallVerdict::Accepted || att.mk_mask != MK_VALID_MASK {
        return Err(format!("mux self-test rejected: {att:?}"));
    }
    let mut neg = VerdictMux::strict_all_gates(MK_VALID_MASK, 0);
    neg.record(gfc3_report(
        GateVerdict::Refuted,
        EvidenceLevel::Trust,
        gfc3.vc_sha256,
        0,
    ));
    if neg.finalize().overall != OverallVerdict::Rejected {
        return Err("fail-closed negative check failed".to_owned());
    }
    Ok(format!(
        "self-test: PASS gates=4 microkernels={} mk_mask=0x{:04x} attestation={}",
        MICROKERNELS.len(),
        att.mk_mask,
        to_hex(&att.attestation_sha256)
    ))
}

fn run_verify_gfc3(path: &str, artifact_sha256: &[u8; 32]) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let mut mux = VerdictMux::new(Gate1Gfc3.bit(), CORE_BIT, EXT_VALID_MASK);
    match verify_gfc3(&bytes, artifact_sha256) {
        Ok(v) => {
            mux.record(gfc3_report(
                GateVerdict::Proven,
                EvidenceLevel::Proven,
                v.vc_sha256,
                v.invoked_ext_mask,
            ));
            let att = mux.finalize();
            if att.overall != OverallVerdict::Accepted {
                return Err(format!("gfc3 mux rejected: {att:?}"));
            }
            Ok(format!(
                "gfc3: ACCEPTED steps={} vc_sha256={} attestation={}",
                v.steps_executed,
                to_hex(&v.vc_sha256),
                to_hex(&att.attestation_sha256)
            ))
        }
        Err(err) => {
            mux.record(gfc3_report(
                GateVerdict::Malformed,
                EvidenceLevel::Trust,
                Sha256::digest(&bytes),
                0,
            ));
            let att = mux.finalize();
            Err(format!(
                "gfc3: REJECTED ({err:?}) attestation={}",
                to_hex(&att.attestation_sha256)
            ))
        }
    }
}

fn dispatch(action: Action) -> Result<String, String> {
    match action {
        Action::Help => Ok(
            "gift-verifier [--version] [--help] [--gates] [--self-test] [--verify-gfc3 <path> [--artifact <path> | --artifact-sha256 <hex64>]]"
                .to_owned(),
        ),
        Action::Version => Ok(format!("gift-verifier {VERSION}")),
        Action::Gates => Ok(format_gates()),
        Action::SelfTest => run_self_test(),
        Action::VerifyGfc3 { path, artifact_sha256, artifact_path } => {
            let digest = match artifact_path {
                Some(ap) => Sha256::digest(&fs::read(&ap).map_err(|e| format!("failed to read artifact {ap}: {e}"))?),
                None => artifact_sha256,
            };
            run_verify_gfc3(&path, &digest)
        }
    }
}

fn main() -> ExitCode {
    match parse_args(env::args().skip(1)).and_then(dispatch) {
        Ok(out) => {
            println!("{out}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_flags_and_selftest_pass() {
        assert_eq!(parse_args(Vec::<String>::new()), Ok(Action::Help));
        for (f, a) in [
            ("--version", Action::Version),
            ("--gates", Action::Gates),
            ("--self-test", Action::SelfTest),
        ] {
            assert_eq!(parse_args([f]), Ok(a));
        }
        assert!(parse_args(["--verify-gfc3", "p.gfc3"]).is_err());
        assert_eq!(
            parse_args(["--verify-gfc3", "out.gfc3", "--artifact", "foo.gift"]),
            Ok(Action::VerifyGfc3 {
                path: "out.gfc3".into(),
                artifact_sha256: [0; 32],
                artifact_path: Some("foo.gift".into())
            })
        );
        assert!(
            parse_args([
                "--verify-gfc3",
                "p.gfc3",
                "--artifact",
                "a.gift",
                "--artifact-sha256",
                &"00".repeat(32)
            ])
            .is_err()
        );
        assert!(parse_args(["--bogus"]).is_err());
        let out = run_self_test().expect("self-test passes");
        assert!(out.contains("PASS") && out.contains("mk_mask=0x1fff"));
        assert!(format_gates().contains("gift-mk-crypto-ct"));
    }

    #[test]
    fn verify_gfc3_with_artifact_file_pass() {
        let (dir, pid) = (env::temp_dir(), std::process::id());
        let (art_path, gfc_path) = (
            dir.join(format!("gift_verifier_test_{pid}.gift")),
            dir.join(format!("gift_verifier_test_{pid}.gfc3")),
        );
        let art_bytes = b"fn main() -> Int { 0 }\n";
        fs::write(&art_path, art_bytes).expect("write artifact");
        fs::write(&gfc_path, build_selftest_gfc3(&Sha256::digest(art_bytes))).expect("write gfc3");
        let act = parse_args([
            "--verify-gfc3",
            gfc_path.to_str().unwrap(),
            "--artifact",
            art_path.to_str().unwrap(),
        ])
        .unwrap();
        let res = dispatch(act);
        let _ = (fs::remove_file(&art_path), fs::remove_file(&gfc_path));
        assert!(res.expect("verify passes").starts_with("gfc3: ACCEPTED"));
    }
}
