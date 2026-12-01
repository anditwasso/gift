#![forbid(unsafe_code)]

use std::env;
use std::fs;
use std::process::ExitCode;

use gift_tcb_core::gfc3::{
    GFC3_VERSION, Gfc3Header, OP_RUP_ADD, TERM_VAR, compute_cert_sha256, compute_vc_sha256,
    step_tag, verify_gfc3,
};
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};
use gift_verdict_mux::{
    CORE_BIT, EXT_VALID_MASK, GateId, GateReport, GateVerdict, MK_VALID_MASK, OverallVerdict,
    VerdictMux,
};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Copy, Clone, Debug)]
struct MkDescriptor {
    gate: GateId,
    mk_id: MkId,
    name: &'static str,
    domain_tag: &'static [u8],
}

/// All 12 Tier-1 TCB micro-kernels wired into the 4-Gate dispatcher.
const MICROKERNELS: [MkDescriptor; 12] = [
    MkDescriptor { gate: GateId::Gate2SrcMem, mk_id: gift_mk_src_za::MK_ID, name: "gift-mk-src-za", domain_tag: b"MK01-SRC-ZA" },
    MkDescriptor { gate: GateId::Gate2SrcMem, mk_id: gift_mk_memir::MK_ID, name: "gift-mk-memir", domain_tag: b"MK02-MEMIR" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_mach_rv64::MK_ID, name: "gift-mk-mach-rv64", domain_tag: b"MK03-MACH-RV64" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_mach_a64::MK_ID, name: "gift-mk-mach-a64", domain_tag: b"MK04-MACH-A64" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_mach_x86::MK_ID, name: "gift-mk-mach-x86", domain_tag: b"MK05-MACH-X86" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_mach_wasm::MK_ID, name: "gift-mk-mach-wasm", domain_tag: b"MK06-MACH-WASM" },
    MkDescriptor { gate: GateId::Gate4Domain, mk_id: gift_mk_epoch_lens::MK_ID, name: "gift-mk-epoch-lens", domain_tag: b"MK07-EPOCH-LENS" },
    MkDescriptor { gate: GateId::Gate4Domain, mk_id: gift_mk_gpu_spirv::MK_ID, name: "gift-mk-gpu-spirv", domain_tag: b"MK08-GPU-SPIRV" },
    MkDescriptor { gate: GateId::Gate4Domain, mk_id: gift_mk_mmio_svd::MK_ID, name: "gift-mk-mmio-svd", domain_tag: b"MK09-MMIO-SVD" },
    MkDescriptor { gate: GateId::Gate4Domain, mk_id: gift_mk_rtic_srp::MK_ID, name: "gift-mk-rtic-srp", domain_tag: b"MK10-RTIC-SRP" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_mpk_x86::MK_ID, name: "gift-mk-mpk-x86", domain_tag: b"MK11-MPK-X86" },
    MkDescriptor { gate: GateId::Gate3MachSec, mk_id: gift_mk_crypto_ct::MK_ID, name: "gift-mk-crypto-ct", domain_tag: b"MK12-CRYPTO-CT" },
];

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
        return Err(format!("expected 64 hex chars for sha256, got {}", raw.len()));
    }
    let mut out = [0u8; 32];
    for (i, chunk) in raw.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        let s = std::str::from_utf8(chunk).map_err(|_| "invalid utf-8 in hex".to_owned())?;
        out[i] = u8::from_str_radix(s, 16).map_err(|_| format!("invalid hex byte: {s}"))?;
    }
    Ok(out)
}

fn to_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0F) as usize] as char);
    }
    out
}

fn parse_args<I, S>(args: I) -> Result<Action, String>
where
    I: IntoIterator<Item = S>,
    S: Into<String>,
{
    let mut iter = args.into_iter().map(Into::into);
    let mut gfc3_path: Option<String> = None;
    let mut artifact_sha256: Option<[u8; 32]> = None;
    let mut artifact_path: Option<String> = None;
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(Action::Help),
            "--version" | "-V" => return Ok(Action::Version),
            "--gates" => return Ok(Action::Gates),
            "--self-test" => return Ok(Action::SelfTest),
            "--verify-gfc3" => {
                let p = iter.next().ok_or_else(|| "missing path for --verify-gfc3".to_owned())?;
                gfc3_path = Some(p);
            }
            "--artifact" => {
                let p = iter.next().ok_or_else(|| "missing path for --artifact".to_owned())?;
                artifact_path = Some(p);
            }
            "--artifact-sha256" => {
                let h = iter.next().ok_or_else(|| "missing hex for --artifact-sha256".to_owned())?;
                artifact_sha256 = Some(parse_hex32(&h)?);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    if artifact_path.is_some() && artifact_sha256.is_some() {
        return Err("cannot specify both --artifact and --artifact-sha256".to_owned());
    }
    match gfc3_path {
        Some(path) => match (artifact_path, artifact_sha256) {
            (None, None) => Err("--verify-gfc3 requires --artifact <path> or --artifact-sha256 <hex64>".to_owned()),
            (artifact_path, sha) => Ok(Action::VerifyGfc3 {
                path,
                artifact_sha256: sha.unwrap_or([0u8; 32]),
                artifact_path,
            }),
        },
        None => Ok(Action::Help),
    }
}

fn format_gates() -> String {
    let mut lines = vec![
        "Gate1 (GFC3-v1):        bit=0  gift-tcb-core (GATE1-GFC3-V1)".to_owned(),
    ];
    for mk in MICROKERNELS {
        let tag = std::str::from_utf8(mk.domain_tag).unwrap_or("UNKNOWN");
        lines.push(format!("{:?}: bit={:<2} {} ({tag})", mk.gate, mk.mk_id.get(), mk.name));
    }
    lines.join("\n")
}

fn build_selftest_gfc3(artifact: &[u8; 32]) -> Vec<u8> {
    // 1 Bool var p; clauses c1=[p], c2=[!p]; step RUP_ADD [] hints=[1,2].
    let sec1: &[u8] = &[0x03, TERM_VAR, 0, 0x01];
    let sec2: &[u8] = &[0x05, 0, 0x03, 0x01, 0, 0x03, 0x03];
    let sec3: &[u8] = &[step_tag(OP_RUP_ADD, 0), 0x01, 0x05, 0x03, 0x05];
    let vc = compute_vc_sha256(sec1, sec2);
    let mut hdr = Gfc3Header {
        version: GFC3_VERSION,
        flags: 0,
        payload_len: (sec1.len() + sec2.len() + sec3.len()) as u32,
        payload_sha256: [0u8; 32],
    };
    hdr.payload_sha256 = compute_cert_sha256(artifact, &hdr.prefix_bytes(), &vc, sec3);
    let mut out = Vec::with_capacity(48 + hdr.payload_len as usize);
    out.extend_from_slice(&hdr.to_bytes());
    out.extend_from_slice(sec1);
    out.extend_from_slice(sec2);
    out.extend_from_slice(sec3);
    out
}

fn run_self_test() -> Result<String, String> {
    let artifact = Sha256::digest(b"gift-verifier-self-test-v1");
    let proof = build_selftest_gfc3(&artifact);
    let gfc3 = verify_gfc3(&proof, &artifact).map_err(|e| format!("gate1 gfc3 failed: {e:?}"))?;

    let mut mux = VerdictMux::strict_all_gates(MK_VALID_MASK, 0);
    mux.record(GateReport {
        gate: GateId::Gate1Gfc3,
        domain_tag: GateId::Gate1Gfc3.domain_tag(),
        verdict: GateVerdict::Proven,
        evidence: EvidenceLevel::Proven,
        witness_digest: gfc3.vc_sha256,
        mk_mask: CORE_BIT,
        invoked_ext_mask: gfc3.invoked_ext_mask,
    });
    let receipts = invoke_all_microkernels()?;
    for (mk, receipt) in MICROKERNELS.iter().zip(receipts) {
        if receipt.mk_id() != mk.mk_id || receipt.evidence() != EvidenceLevel::Proven {
            return Err(format!("receipt self-check failed for {}", mk.name));
        }
        mux.record(GateReport {
            gate: mk.gate,
            domain_tag: mk.domain_tag,
            verdict: GateVerdict::Proven,
            evidence: receipt.evidence(),
            witness_digest: *receipt.digest(),
            mk_mask: 1u16 << mk.mk_id.get(),
            invoked_ext_mask: 0,
        });
    }
    let att = mux.finalize();
    if att.overall != OverallVerdict::Accepted || att.mk_mask != MK_VALID_MASK {
        return Err(format!("mux self-test rejected: {att:?}"));
    }
    let mut neg = VerdictMux::strict_all_gates(MK_VALID_MASK, 0);
    neg.record(GateReport {
        gate: GateId::Gate1Gfc3,
        domain_tag: GateId::Gate1Gfc3.domain_tag(),
        verdict: GateVerdict::Refuted,
        evidence: EvidenceLevel::Trust,
        witness_digest: gfc3.vc_sha256,
        mk_mask: CORE_BIT,
        invoked_ext_mask: 0,
    });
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

fn invoke_all_microkernels() -> Result<[CoreReceipt; 12], String> {
    let za = gift_mk_src_za::verify_zone_a(&gift_mk_src_za::ZoneATransition {
        source_bytes: b"fn f()->u64{0}", purity: gift_mk_src_za::ZoneAPurityFlags::PURE_TOTAL,
        inputs: &[1], outputs: &[1], termination_steps: &[],
    });
    if !za.is_accepted() { return Err("mk01 src-za rejected".to_owned()); }
    let memir = gift_mk_memir::verify_memir(&gift_mk_memir::MemIrCertificate {
        box1_resources: &[1], cfg_paths: &[gift_mk_memir::CfgPath { path_id: 0, box1_uses: &[1] }],
        active_borrows: &[], stack_frame_bytes: 64, reuse_tokens: &[], cow_fallback_count: 0,
    });
    if !memir.is_accepted() { return Err("mk02 memir rejected".to_owned()); }
    let rv64 = gift_mk_mach_rv64::verify_rv64_stream(&0x0000_8067u32.to_le_bytes(), gift_mk_mach_rv64::Rv64Policy::CONSTANT_TIME)
        .map_err(|e| format!("mk03 rv64: {e:?}"))?.receipt;
    let a64_code = [gift_mk_mach_a64::INSN_BTI_C.to_le_bytes(), 0xD65F_03C0u32.to_le_bytes()].concat();
    let a64 = gift_mk_mach_a64::verify_a64_stream(&a64_code, gift_mk_mach_a64::A64Policy::CONSTANT_TIME)
        .map_err(|e| format!("mk04 a64: {e:?}"))?.receipt;
    let x86 = gift_mk_mach_x86::verify_x86_64(&[0xF3, 0x0F, 0x1E, 0xFA, 0xC3], gift_mk_mach_x86::X86VerifyPolicy::constant_time())
        .map_err(|e| format!("mk05 x86: {e:?}"))?.receipt;
    let wasm = gift_mk_mach_wasm::verify_wasm_det(
        &[0x00, 0x61, 0x73, 0x6D, 1, 0, 0, 0, 1, 4, 1, 0x60, 0, 0, 3, 2, 1, 0, 5, 4, 1, 1, 1, 4, 10, 5, 1, 3, 0, 1, 0x0B],
        gift_mk_mach_wasm::WasmDetPolicy::standard(),
    ).map_err(|e| format!("mk06 wasm: {e:?}"))?.receipt;
    let lens = gift_mk_epoch_lens::EpochLens::<(), ()>::new(
        1, 2, &[1], &[], &[1], &[], &[gift_mk_epoch_lens::TagTransition::Map { from: 1, to: 1 }], [1; 32], [1; 32],
    );
    let epoch = gift_mk_epoch_lens::verify_epoch_lens(&lens).map_err(|e| format!("mk07 epoch: {e:?}"))?.receipt;
    let spirv = gift_mk_gpu_spirv::verify_spirv(
        &[gift_mk_gpu_spirv::SPIRV_MAGIC, 0x0001_0500, 0, 8, 0, (5 << 16) | 54, 1, 2, 0, 1, (2 << 16) | 248, 3, (1 << 16) | 253, (1 << 16) | 56],
        gift_mk_gpu_spirv::SpirvLimits::DEFAULT,
    ).map_err(|e| format!("mk08 spirv: {e:?}"))?.receipt;
    let mmio = gift_mk_mmio_svd::verify_mmio(
        &[gift_mk_mmio_svd::SvdRegister { base: 0x4000_0000, offset: 0, width: 4, access: gift_mk_mmio_svd::RegAccess::ReadOnly }],
        &[gift_mk_mmio_svd::MmioAccess { addr: 0x4000_0000, width: 4, kind: gift_mk_mmio_svd::AccessKind::Read }],
    ).map_err(|e| format!("mk09 mmio: {e:?}"))?.receipt;
    let srp = gift_mk_rtic_srp::verify_srp(&gift_mk_rtic_srp::SrpSystem {
        tasks: &[gift_mk_rtic_srp::SrpTask { id: 0, priority: 1, wcet: 1, period: 10, deadline: 10, accesses: &[] }],
        resources: &[], lock_edges: &[],
    }).map_err(|e| format!("mk10 srp: {e:?}"))?.receipt;
    let mpk = gift_mk_mpk_x86::verify_mpk_binary(&[0x90; 16], &gift_mk_mpk_x86::MpkScanConfig { trampolines: &[], trusted_ctx_switch: None })
        .map_err(|e| format!("mk11 mpk: {e:?}"))?.receipt;
    use gift_mk_crypto_ct::EpilogueOp as EO;
    let ct = gift_mk_crypto_ct::verify_ct_module(&gift_mk_crypto_ct::CtModule {
        functions: &[gift_mk_crypto_ct::CtFunction {
            id: 1, in_gift_ct_section: true, secret_param_mask: 0,
            instrs: &[gift_mk_crypto_ct::CtInstr::LoadImm { dst: gift_mk_crypto_ct::Reg(0) }],
            epilogue: &[EO::ZeroSimdAndFlags, EO::ZeroCallerSaved, EO::ZeroLocalSlots, EO::RestoreCalleeSaved, EO::ZeroCalleeSaveSlots, EO::PopStackFrame, EO::RetInstr],
        }],
        ct_abi_taint_sha256: [1; 32],
    }).map_err(|e| format!("mk12 ct: {e:?}"))?.receipt;
    Ok([za.receipt, memir.receipt, rv64, a64, x86, wasm, epoch, spirv, mmio, srp, mpk, ct])
}

fn run_verify_gfc3(path: &str, artifact_sha256: &[u8; 32]) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {path}: {e}"))?;
    let mut mux = VerdictMux::new(GateId::Gate1Gfc3.bit(), CORE_BIT, EXT_VALID_MASK);
    match verify_gfc3(&bytes, artifact_sha256) {
        Ok(v) => {
            mux.record(GateReport {
                gate: GateId::Gate1Gfc3,
                domain_tag: GateId::Gate1Gfc3.domain_tag(),
                verdict: GateVerdict::Proven,
                evidence: EvidenceLevel::Proven,
                witness_digest: v.vc_sha256,
                mk_mask: CORE_BIT,
                invoked_ext_mask: v.invoked_ext_mask,
            });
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
            mux.record(GateReport {
                gate: GateId::Gate1Gfc3,
                domain_tag: GateId::Gate1Gfc3.domain_tag(),
                verdict: GateVerdict::Malformed,
                evidence: EvidenceLevel::Trust,
                witness_digest: Sha256::digest(&bytes),
                mk_mask: CORE_BIT,
                invoked_ext_mask: 0,
            });
            let att = mux.finalize();
            Err(format!("gfc3: REJECTED ({err:?}) attestation={}", to_hex(&att.attestation_sha256)))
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
                Some(ap) => {
                    let artifact_bytes =
                        fs::read(&ap).map_err(|e| format!("failed to read artifact {ap}: {e}"))?;
                    Sha256::digest(&artifact_bytes)
                }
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
        assert_eq!(parse_args(["--version"]), Ok(Action::Version));
        assert_eq!(parse_args(["--gates"]), Ok(Action::Gates));
        assert_eq!(parse_args(["--self-test"]), Ok(Action::SelfTest));
        assert!(parse_args(["--verify-gfc3", "p.gfc3"]).is_err());
        assert_eq!(
            parse_args(["--verify-gfc3", "out.gfc3", "--artifact", "foo.gift"]),
            Ok(Action::VerifyGfc3 {
                path: "out.gfc3".to_owned(),
                artifact_sha256: [0u8; 32],
                artifact_path: Some("foo.gift".to_owned()),
            })
        );
        assert!(parse_args(["--verify-gfc3", "p.gfc3", "--artifact", "a.gift", "--artifact-sha256", &"00".repeat(32)]).is_err());
        assert!(parse_args(["--bogus"]).is_err());
        let out = run_self_test().expect("self-test passes");
        assert!(out.contains("PASS") && out.contains("mk_mask=0x1fff"));
        assert!(format_gates().contains("gift-mk-crypto-ct"));
    }

    #[test]
    fn verify_gfc3_with_artifact_file_pass() {
        let dir = env::temp_dir();
        let pid = std::process::id();
        let art_path = dir.join(format!("gift_verifier_test_{pid}.gift"));
        let gfc_path = dir.join(format!("gift_verifier_test_{pid}.gfc3"));
        let art_bytes = b"fn main() -> Int { 0 }\n";
        let proof = build_selftest_gfc3(&Sha256::digest(art_bytes));
        fs::write(&art_path, art_bytes).expect("write artifact");
        fs::write(&gfc_path, &proof).expect("write gfc3");
        let act = parse_args([
            "--verify-gfc3",
            gfc_path.to_str().expect("utf8 gfc3 path"),
            "--artifact",
            art_path.to_str().expect("utf8 artifact path"),
        ])
        .expect("parse args");
        let res = dispatch(act);
        let _ = fs::remove_file(&art_path);
        let _ = fs::remove_file(&gfc_path);
        assert!(res.expect("verify passes").starts_with("gfc3: ACCEPTED"));
    }
}
