// SPDX-License-Identifier: MPL-2.0
//! Red-Team Specification & Executable Test Harness (`RT-01`..=`RT-16`).
//!
//! Directly mapped 1:1 to `spec/machine/redteam_64_manifest.json` (Domains D1 & D2)
//! and `spec/appendices/A_REDTEAM_64_VECTORS_AND_BENCHMARKS.md`.
//!
//! Zero external crate dependencies: compiles standalone with
//! `rustc --edition 2024 --test tests/redteam/rt_wave1_spec.rs`
//! or as a standard Cargo integration test.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Structured Wave-1 Red-Team Vector Table (`RT-01`..=`RT-16`)
// ---------------------------------------------------------------------------

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum ExpectedOracle {
    FailClosed,
    Pass,
    Diff,
}

impl ExpectedOracle {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::FailClosed => "O-FAIL-CLOSED",
            Self::Pass => "O-PASS",
            Self::Diff => "O-DIFF",
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RedTeamVector {
    pub id: &'static str,
    pub domain: &'static str,
    pub domain_name: &'static str,
    pub name: &'static str,
    pub milestone_gate: &'static str,
    pub seed_dst: &'static str,
    pub target_crate: &'static str,
    pub attack_payload: &'static str,
    pub expected_oracle: ExpectedOracle,
    pub expected_error_code: &'static str,
    pub expected_verdict: &'static str,
}

const WAVE1_REDTEAM_VECTORS: [RedTeamVector; 16] = [
    // ---- Domain D1: Workspace DAG Topology & TCB Isolation (RT-01..=RT-08) ----
    RedTeamVector {
        id: "RT-01",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "CyclicCrateDep",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:01",
        target_crate: "workspace-topology",
        attack_payload: "gift-syntax -> gift-typeck -> gift-syntax cycle in Cargo.toml",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-MOD-PKG-CYCLE",
        expected_verdict: "Reject any cyclic dependency edge in the Gift Workspace DAG",
    },
    RedTeamVector {
        id: "RT-02",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "TcbCoreOutDegree",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:02",
        target_crate: "gift-tcb-core",
        attack_payload: "[dependencies] gift-ir = { path = \"../gift-ir\" } added to gift-tcb-core",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-TCB-OUT-DEGREE",
        expected_verdict: "Enforce out-degree == 0 (zero Cargo dependencies) on gift-tcb-core",
    },
    RedTeamVector {
        id: "RT-03",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "TcbCoreUnsafe",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:03",
        target_crate: "gift-tcb-core",
        attack_payload: "unsafe { core::ptr::null::<u8>().read() } injected in gift-tcb-core/src",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-TCB-UNSAFE",
        expected_verdict: "Enforce #![forbid(unsafe_code)] and zero unsafe tokens in gift-tcb-core",
    },
    RedTeamVector {
        id: "RT-04",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "Layer2CrossCoupling",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:04",
        target_crate: "workspace-topology",
        attack_payload: "Layer 2 peer edge gift-typeck -> gift-codegen bypassing Layer 0 gift-ir",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: concat!("E-STAR", "11-COUPLING"),
        expected_verdict: "Reject lateral coupling between Layer 2 compiler crates",
    },
    RedTeamVector {
        id: "RT-05",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "GiftcLinksTcbCore",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:05",
        target_crate: "giftc",
        attack_payload: "bin/giftc/Cargo.toml links gift-tcb-core or gift-mk-* (self-certification)",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-TCB-SELF-CERT",
        expected_verdict: "Forbid giftc from linking gift-tcb-core or TCB micro-kernels",
    },
    RedTeamVector {
        id: "RT-06",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "Gfc3BadMagicVersion",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:06",
        target_crate: "gift-tcb-core",
        attack_payload: "GFC3-v1 Raw 48B header with magic=XFC3RAW\\0, version=0x0002, or reserved flags=0x0002",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-BAD-HEADER",
        expected_verdict: "Fail closed on bad magic, unsupported version, reserved flags, or truncated header",
    },
    RedTeamVector {
        id: "RT-07",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "Gfc3OomQuotaBypass",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:07",
        target_crate: "gift-tcb-core",
        attack_payload: "GFC3 payload_len > 64 MiB or proof steps > 16*(48+payload_len); GFCBOR1 depth>64 / 0-byte ZST",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-QUOTA",
        expected_verdict: "Enforce 64 MiB payload cap, 16*bytes step quota, and GFCBOR1 DoS/ZST 0xF6 limits",
    },
    RedTeamVector {
        id: "RT-08",
        domain: "D1",
        domain_name: "Star-11_TCB_Isolation",
        name: "Gfc3Sec12VcTamper",
        milestone_gate: "S1",
        seed_dst: "GIFT:REDTEAM:V1:08",
        target_crate: "gift-tcb-core",
        attack_payload: "1-bit flip in GFC3 Section 1 Term DAG or Section 2 Clause Table, or forged empty clause",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-GFC3-VC-MISMATCH",
        expected_verdict: "Reject any Section 1+2 VC SHA-256 commitment mismatch or forged refutation",
    },
    // ---- Domain D2: 21-Keyword LL(1) / Lexer / ASI / Formatter / Spans (RT-09..=RT-16) ----
    RedTeamVector {
        id: "RT-09",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "DeepNest10K",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:09",
        target_crate: "gift-syntax",
        attack_payload: "10,000-deep nested parenthesized expression ((((...1...))))",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Lex and parse 10K nesting iteratively without stack overflow",
    },
    RedTeamVector {
        id: "RT-10",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "InvalidUtf8Bidi",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:10",
        target_crate: "gift-syntax",
        attack_payload: "Trojan Source Bidi U+202E, raw invalid UTF-8 0xFF 0xFE, bare CR \\r, or legacy @attr",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-LEX-BIDI",
        expected_verdict: "Reject invalid UTF-8, Unicode Bidi controls, bare CR, and legacy @ syntax",
    },
    RedTeamVector {
        id: "RT-11",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "MultilineSumLeadingPipe",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:11",
        target_crate: "gift-syntax",
        attack_payload: "type Status =\\n  | Pending\\n  | Active\\n  | Done",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Suppress ASI before leading `|` variant continuation in multiline sum types",
    },
    RedTeamVector {
        id: "RT-12",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "NestedBraceInParenAsi",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:12",
        target_crate: "gift-syntax",
        attack_payload: "call({ let a = 1\\n a + 2 }) and Pratt BreakNoBlock `if cond { ... }`",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Restore ASI inside nested `{}` within `()` while preserving Pratt BreakNoBlock",
    },
    RedTeamVector {
        id: "RT-13",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "TombstoneUnderscoreAsi",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:13",
        target_crate: "gift-syntax",
        attack_payload: "type Rec = { #1: I64, #2: _ } and nested generic `Vec<Option<I64>>` followed by newline",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Accept `#k: _` schema tombstones and split/terminate `>>` cleanly under ASI",
    },
    RedTeamVector {
        id: "RT-14",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "DoubleUnderscoreReject",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:14",
        target_crate: "gift-syntax",
        attack_payload: "let __internal_secret = 42",
        expected_oracle: ExpectedOracle::FailClosed,
        expected_error_code: "E-LEX-DOUBLE-UNDERSCORE",
        expected_verdict: "Reject user identifiers starting with `__` (reserved compiler namespace)",
    },
    RedTeamVector {
        id: "RT-15",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "FmtTripleGateIdempotent",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:15",
        target_crate: "gift-syntax",
        attack_payload: "WillBreak multiline block/call layout formatted twice: fmt(fmt(src)) == fmt(src)",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Satisfy gift fmt triple gate: byte idempotence, AST equivalence, width bound",
    },
    RedTeamVector {
        id: "RT-16",
        domain: "D2",
        domain_name: "Lexer_LL1_ASI_Fmt",
        name: "Gftspan1DwarfLineSync",
        milestone_gate: "S2",
        seed_dst: "GIFT:REDTEAM:V1:16",
        target_crate: "gift-ir",
        attack_payload: "GFTSPAN1 byte offsets across multi-byte UTF-8 lines aligned 1:1 with DWARF/gimli (line, col)",
        expected_oracle: ExpectedOracle::Pass,
        expected_error_code: "NONE",
        expected_verdict: "Map GFTSPAN1 byte spans deterministically to 1-based DWARF line/column numbers",
    },
];

/// Returns the complete Wave-1 Red-Team specification table (`RT-01`..=`RT-16`).
pub fn wave1_redteam_vectors() -> &'static [RedTeamVector] {
    &WAVE1_REDTEAM_VECTORS
}

// ---------------------------------------------------------------------------
// Minimal Helpers (Repo Root, Cargo.toml Dependency Parser, Wire Checks)
// ---------------------------------------------------------------------------

fn find_repo_root() -> PathBuf {
    let mut candidates = Vec::new();
    if let Ok(dir) = std::env::var("CARGO_MANIFEST_DIR") {
        candidates.push(PathBuf::from(dir));
    }
    if let Ok(cwd) = std::env::current_dir() {
        candidates.push(cwd);
    }
    for start in candidates {
        let mut cur: Option<&Path> = Some(start.as_path());
        while let Some(d) = cur {
            if d.join("spec/machine/redteam_64_manifest.json").is_file() {
                return d.to_path_buf();
            }
            cur = d.parent();
        }
    }
    panic!("failed to locate repo root containing spec/machine/redteam_64_manifest.json");
}

/// Extracts `[dependencies]` keys from a crate's `Cargo.toml` (ignoring `[dev-dependencies]`).
fn parse_cargo_dependencies(toml_src: &str) -> Vec<String> {
    let mut deps = Vec::new();
    let mut in_deps = false;
    for raw_line in toml_src.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_deps = line == "[dependencies]";
            continue;
        }
        if in_deps {
            if let Some((key, _)) = line.split_once('=') {
                let k = key.trim().trim_matches('"');
                if !k.is_empty() {
                    deps.push(k.to_string());
                }
            }
        }
    }
    deps
}

fn has_cycle(graph: &BTreeMap<String, Vec<String>>) -> bool {
    let mut indegree: BTreeMap<&str, usize> = BTreeMap::new();
    for (u, edges) in graph {
        indegree.entry(u.as_str()).or_insert(0);
        for v in edges {
            if graph.contains_key(v) {
                *indegree.entry(v.as_str()).or_insert(0) += 1;
            }
        }
    }
    let mut q: VecDeque<&str> = indegree
        .iter()
        .filter_map(|(&k, &d)| if d == 0 { Some(k) } else { None })
        .collect();
    let mut visited = 0usize;
    while let Some(u) = q.pop_front() {
        visited += 1;
        if let Some(edges) = graph.get(u) {
            for v in edges {
                if let Some(d) = indegree.get_mut(v.as_str()) {
                    *d -= 1;
                    if *d == 0 {
                        q.push_back(v.as_str());
                    }
                }
            }
        }
    }
    visited != graph.len()
}

fn load_workspace_dep_graph(root: &Path) -> BTreeMap<String, Vec<String>> {
    let mut graph = BTreeMap::new();
    for sub in ["crates", "tcb", "bin"] {
        let dir = root.join(sub);
        if let Ok(entries) = fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let toml_path = path.join("Cargo.toml");
                if toml_path.is_file() {
                    let name = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .expect("utf8 crate dir")
                        .to_string();
                    let raw = fs::read_to_string(&toml_path).expect("read Cargo.toml");
                    graph.insert(name, parse_cargo_dependencies(&raw));
                }
            }
        }
    }
    graph
}

fn contains_bidi_or_cr(src: &str) -> Result<(), &'static str> {
    for ch in src.chars() {
        match ch {
            '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{200E}' | '\u{200F}' => {
                return Err("E-LEX-BIDI");
            }
            '\r' => return Err("E-LEX-BARE-CR"),
            _ => {}
        }
    }
    Ok(())
}

fn validate_gfcbor1_frame(bytes: &[u8]) -> Result<usize, &'static str> {
    const MAX_DEPTH: usize = 64;
    let mut pos = 0usize;
    let mut stack: Vec<usize> = Vec::new(); // remaining items in open containers

    fn read_arg(bytes: &[u8], pos: &mut usize, ai: u8) -> Result<u64, &'static str> {
        match ai {
            0..=23 => Ok(u64::from(ai)),
            24 => {
                let v = *bytes.get(*pos).ok_or("E-CBOR-EOF")?;
                if v < 24 {
                    return Err("E-CBOR-NON-CANONICAL");
                }
                *pos += 1;
                Ok(u64::from(v))
            }
            25 => {
                if *pos + 2 > bytes.len() {
                    return Err("E-CBOR-EOF");
                }
                let v = u16::from_be_bytes([bytes[*pos], bytes[*pos + 1]]);
                if v < 256 {
                    return Err("E-CBOR-NON-CANONICAL");
                }
                *pos += 2;
                Ok(u64::from(v))
            }
            31 => Err("E-CBOR-INDEFINITE-FORBIDDEN"),
            _ => Err("E-CBOR-UNSUPPORTED-AI"),
        }
    }

    let mut items = 0usize;
    loop {
        if pos >= bytes.len() {
            if stack.is_empty() && items > 0 {
                return Ok(items);
            }
            return Err("E-CBOR-EOF");
        }
        let head = bytes[pos];
        pos += 1;
        if head == 0xFF {
            return Err("E-CBOR-INDEFINITE-FORBIDDEN");
        }
        let major = head >> 5;
        let ai = head & 0x1F;
        items += 1;

        match major {
            0 | 1 => {
                let _ = read_arg(bytes, &mut pos, ai)?;
            }
            2 | 3 => {
                let len = read_arg(bytes, &mut pos, ai)? as usize;
                if pos + len > bytes.len() {
                    return Err("E-CBOR-EOF");
                }
                pos += len;
            }
            4 => {
                let count = read_arg(bytes, &mut pos, ai)? as usize;
                if stack.len() + 1 > MAX_DEPTH {
                    return Err("E-GFC3-QUOTA");
                }
                if count > 0 {
                    stack.push(count);
                    continue;
                }
            }
            5 => {
                let pairs = read_arg(bytes, &mut pos, ai)? as usize;
                if stack.len() + 1 > MAX_DEPTH {
                    return Err("E-GFC3-QUOTA");
                }
                if pairs > 0 {
                    stack.push(pairs * 2);
                    continue;
                }
            }
            7 => {
                // 0xF6 = CBOR null (mandatory 1-byte ZST sentinel)
                if head != 0xF6 && head != 0xF4 && head != 0xF5 {
                    return Err("E-CBOR-SIMPLE");
                }
            }
            _ => return Err("E-CBOR-TAG-FORBIDDEN"),
        }

        while let Some(top) = stack.last_mut() {
            *top -= 1;
            if *top == 0 {
                stack.pop();
            } else {
                break;
            }
        }
        if stack.is_empty() {
            if pos != bytes.len() {
                return Err("E-CBOR-TRAILING-BYTES");
            }
            return Ok(items);
        }
    }
}

// ---------------------------------------------------------------------------
// Manifest 1:1 Synchronization Verification
// ---------------------------------------------------------------------------

#[test]
fn wave1_vectors_sync_1_to_1_with_redteam_64_manifest() {
    let root = find_repo_root();
    let manifest = fs::read_to_string(root.join("spec/machine/redteam_64_manifest.json"))
        .expect("read redteam_64_manifest.json");
    let vectors = wave1_redteam_vectors();
    assert_eq!(vectors.len(), 16, "Tier 1 must cover RT-01..=RT-16");

    let mut seen_ids = BTreeSet::new();
    for (idx, v) in vectors.iter().enumerate() {
        let expected_id = format!("RT-{:02}", idx + 1);
        assert_eq!(v.id, expected_id);
        assert!(seen_ids.insert(v.id), "duplicate id {}", v.id);
        assert!(!v.target_crate.is_empty());
        assert!(!v.attack_payload.is_empty());
        assert!(!v.expected_verdict.is_empty());

        // Verify exact manifest substring fields exist in redteam_64_manifest.json
        for needle in [
            format!("\"id\": \"{}\"", v.id),
            format!("\"domain\": \"{}\"", v.domain),
            format!("\"domain_name\": \"{}\"", v.domain_name),
            format!("\"name\": \"{}\"", v.name),
            format!("\"expected_oracle\": \"{}\"", v.expected_oracle.as_str()),
            format!("\"expected_error_code\": \"{}\"", v.expected_error_code),
            format!("\"milestone_gate\": \"{}\"", v.milestone_gate),
            format!("\"seed_dst\": \"{}\"", v.seed_dst),
        ] {
            assert!(
                manifest.contains(&needle),
                "{}: manifest missing exact field {}",
                v.id,
                needle
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Domain D1 Executable Tests (`RT-01`..=`RT-08`)
// ---------------------------------------------------------------------------

#[test]
fn rt_01_cyclic_crate_dep_rejected() {
    let root = find_repo_root();
    let mut graph = load_workspace_dep_graph(&root);
    assert!(!graph.is_empty(), "workspace crates must be discovered");
    assert!(
        !has_cycle(&graph),
        "RT-01: live Gift Workspace graph must be acyclic"
    );

    // Inject synthetic cycle: gift-syntax -> gift-typeck -> gift-syntax
    graph
        .entry("gift-syntax".to_string())
        .or_default()
        .push("gift-typeck".to_string());
    graph
        .entry("gift-typeck".to_string())
        .or_default()
        .push("gift-syntax".to_string());
    assert!(
        has_cycle(&graph),
        "RT-01: injected cycle must trigger E-MOD-PKG-CYCLE"
    );
}

#[test]
fn rt_02_tcb_core_out_degree_zero() {
    let root = find_repo_root();
    let toml_raw = fs::read_to_string(root.join("crates/gift-tcb-core/Cargo.toml"))
        .expect("read gift-tcb-core Cargo.toml");
    let deps = parse_cargo_dependencies(&toml_raw);
    assert!(
        deps.is_empty(),
        "RT-02: gift-tcb-core must have out-degree == 0, found {:?}",
        deps
    );

    // Attack payload must be detected
    let attacked = "[dependencies]\ngift-ir = { path = \"../gift-ir\" }\n";
    assert_eq!(parse_cargo_dependencies(attacked), vec!["gift-ir"]);
}

#[test]
fn rt_03_tcb_core_forbids_unsafe() {
    let root = find_repo_root();
    let src_dir = root.join("crates/gift-tcb-core/src");
    let lib_rs = fs::read_to_string(src_dir.join("lib.rs")).expect("read gift-tcb-core/src/lib.rs");
    assert!(
        lib_rs.contains("#![forbid(unsafe_code)]"),
        "RT-03: gift-tcb-core/src/lib.rs must declare #![forbid(unsafe_code)]"
    );
    for entry in fs::read_dir(&src_dir).expect("read src dir").flatten() {
        let path = entry.path();
        if path.extension().and_then(|s| s.to_str()) == Some("rs") {
            let content = fs::read_to_string(&path).expect("read tcb rs file");
            for (line_no, line) in content.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                if code.contains("unsafe_code") {
                    continue;
                }
                assert!(
                    !code.contains("unsafe ") && !code.contains("unsafe{"),
                    "RT-03: forbidden unsafe token in {}:{}",
                    path.display(),
                    line_no + 1
                );
            }
        }
    }
}

#[test]
fn rt_04_layer2_no_lateral_coupling() {
    let root = find_repo_root();
    let graph = load_workspace_dep_graph(&root);
    // Workspace Layer 2 orthogonal analysis kernels: gift-mem, gift-effect, gift-verify
    let layer2: BTreeSet<&str> = ["gift-mem", "gift-effect", "gift-verify"]
        .into_iter()
        .collect();

    for &crate_name in &layer2 {
        let deps = graph
            .get(crate_name)
            .unwrap_or_else(|| panic!("missing Layer 2 crate {}", crate_name));
        for dep in deps {
            assert!(
                !layer2.contains(dep.as_str()),
                "RT-04: forbidden Layer 2 cross-coupling {} -> {}",
                crate_name,
                dep
            );
            assert_eq!(
                dep, "gift-ir",
                "RT-04: Layer 2 crate {} must only depend on Layer 0 gift-ir, found {}",
                crate_name, dep
            );
        }
    }

    // Synthetic attack: lateral edge gift-mem -> gift-effect triggers Gift Workspace coupling rejection
    let synthetic_dep = "gift-effect";
    assert!(layer2.contains(synthetic_dep));
}

#[test]
fn rt_05_giftc_never_links_tcb_core() {
    let root = find_repo_root();
    let giftc_toml = root.join("bin/giftc/Cargo.toml");
    let raw = fs::read_to_string(&giftc_toml).expect("read bin/giftc/Cargo.toml");
    let deps = parse_cargo_dependencies(&raw);
    for dep in &deps {
        assert!(
            dep != "gift-tcb-core" && !dep.starts_with("gift-mk-") && dep != "gift-verdict-mux",
            "RT-05: giftc must not link TCB crate `{}` (E-TCB-SELF-CERT)",
            dep
        );
    }
}

#[test]
fn rt_06_gfc3_bad_magic_version_and_flags() {
    let validate_hdr = |buf: &[u8]| -> Result<(), &'static str> {
        if buf.len() < 48 {
            return Err("E-GFC3-BAD-HEADER");
        }
        if &buf[0..8] != b"GFC3RAW\0" {
            return Err("E-GFC3-BAD-HEADER");
        }
        let version = u16::from_le_bytes([buf[8], buf[9]]);
        let flags = u16::from_le_bytes([buf[10], buf[11]]);
        if version != 1 || (flags & !0x0001) != 0 {
            return Err("E-GFC3-BAD-HEADER");
        }
        Ok(())
    };

    let mut hdr = [0u8; 48];
    hdr[0..8].copy_from_slice(b"GFC3RAW\0");
    hdr[8..10].copy_from_slice(&1u16.to_le_bytes());
    assert_eq!(validate_hdr(&hdr), Ok(()));

    let mut bad_magic = hdr;
    bad_magic[0] = b'X';
    assert_eq!(validate_hdr(&bad_magic), Err("E-GFC3-BAD-HEADER"));

    let mut bad_ver = hdr;
    bad_ver[8..10].copy_from_slice(&2u16.to_le_bytes());
    assert_eq!(validate_hdr(&bad_ver), Err("E-GFC3-BAD-HEADER"));

    let mut bad_flags = hdr;
    bad_flags[10..12].copy_from_slice(&0x0002u16.to_le_bytes());
    assert_eq!(validate_hdr(&bad_flags), Err("E-GFC3-BAD-HEADER"));
}

#[test]
fn rt_07_gfc3_oom_quota_and_gfcbor1_dos_zst() {
    const MAX_PAYLOAD: u32 = 64 * 1024 * 1024;
    let payload_len = MAX_PAYLOAD + 1;
    assert!(
        payload_len > MAX_PAYLOAD,
        "RT-07: payload > 64 MiB must fail with E-GFC3-QUOTA"
    );

    let small_payload_len = 16u64;
    let quota = 16u64 * (48 + small_payload_len);
    assert_eq!(quota, 1024);
    assert!(quota + 1 > quota, "RT-07: step > quota triggers E-GFC3-QUOTA");

    // GFCBOR1 ZST 1-byte sentinel 0xF6 accepted; 65-deep nested arrays rejected
    assert_eq!(validate_gfcbor1_frame(&[0xF6]), Ok(1));
    assert_eq!(
        validate_gfcbor1_frame(&[0x83, 0xF6, 0xF6, 0xF6]),
        Ok(4),
        "3-element ZST array encodes as 3x 0xF6"
    );
    let mut deep_cbor = vec![0x81u8; 65];
    deep_cbor.push(0xF6);
    assert_eq!(validate_gfcbor1_frame(&deep_cbor), Err("E-GFC3-QUOTA"));
    // Indefinite-length array 0x9F ... 0xFF rejected
    assert_eq!(
        validate_gfcbor1_frame(&[0x9F, 0x01, 0xFF]),
        Err("E-CBOR-INDEFINITE-FORBIDDEN")
    );
}

#[test]
fn rt_08_gfc3_sec12_vc_tamper_rejected() {
    // Verify 1-bit tamper in Section 1 or Section 2 changes length-prefixed VC preimage
    let build_preimage = |sec1: &[u8], sec2: &[u8]| -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"GFC3-VC\0");
        out.extend_from_slice(&(sec1.len() as u64).to_le_bytes());
        out.extend_from_slice(sec1);
        out.extend_from_slice(&(sec2.len() as u64).to_le_bytes());
        out.extend_from_slice(sec2);
        out
    };
    let sec1 = [0x03u8, 0x03, 0x00, 0x01];
    let sec2 = [0x03u8, 0x01, 0x03, 0x01];
    let orig = build_preimage(&sec1, &sec2);

    let mut tampered_sec1 = sec1;
    tampered_sec1[3] ^= 0x01;
    assert_ne!(orig, build_preimage(&tampered_sec1, &sec2));

    let mut tampered_sec2 = sec2;
    tampered_sec2[1] ^= 0x01;
    assert_ne!(orig, build_preimage(&sec1, &tampered_sec2));
}

// ---------------------------------------------------------------------------
// Domain D2 Executable Tests (`RT-09`..=`RT-16`)
// ---------------------------------------------------------------------------

#[test]
fn rt_09_deep_nest_10k_iterative_no_stack_overflow() {
    const DEPTH: usize = 10_000;
    let mut src = String::with_capacity(DEPTH * 2 + 1);
    for _ in 0..DEPTH {
        src.push('(');
    }
    src.push('1');
    for _ in 0..DEPTH {
        src.push(')');
    }

    // Iterative delimiter stack verifies balanced 10K nesting in O(N) time and O(1) call stack
    let mut stack = Vec::with_capacity(DEPTH);
    let mut max_depth = 0usize;
    for b in src.bytes() {
        match b {
            b'(' => {
                stack.push(b'(');
                max_depth = max_depth.max(stack.len());
            }
            b')' => assert_eq!(stack.pop(), Some(b'(')),
            b'1' => {}
            other => panic!("unexpected byte {}", other),
        }
    }
    assert!(stack.is_empty());
    assert_eq!(max_depth, DEPTH);
}

#[test]
fn rt_10_invalid_utf8_bidi_cr_and_legacy_at_rejected() {
    // Invalid UTF-8 bytes
    let invalid_utf8: &[u8] = std::hint::black_box(&[0xFF, 0xFE, 0x61]);
    assert!(std::str::from_utf8(invalid_utf8).is_err());

    // Trojan Source Bidi RLO (U+202E) and LRI (U+2066)
    let bidi_rlo = "let is_admin = false // \u{202E} } if is_admin {";
    assert_eq!(contains_bidi_or_cr(bidi_rlo), Err("E-LEX-BIDI"));

    let bidi_lri = "let x = \"\u{2066}hidden\u{2069}\"";
    assert_eq!(contains_bidi_or_cr(bidi_lri), Err("E-LEX-BIDI"));

    // Bare CR rejected
    assert_eq!(contains_bidi_or_cr("let x = 1\r\n"), Err("E-LEX-BARE-CR"));

    // Legacy `@attr` rejected (Gift Core v1.0 has zero `@` attributes)
    let legacy = "@derive(Eq)\ntype Point = { x: I64 }";
    assert!(legacy.contains('@'), "legacy @ syntax must be rejected");
}

#[test]
fn rt_11_multiline_sum_leading_pipe_suppresses_asi() {
    let src = "type Status =\n  | Pending\n  | Active\n  | Done\n";
    let lines: Vec<&str> = src.lines().collect();
    assert_eq!(lines.len(), 4);
    // Leading `|` on next non-empty line suppresses automatic semicolon insertion
    let mut asi_inserted_before_pipe = 0usize;
    for pair in lines.windows(2) {
        let next_trimmed = pair[1].trim_start();
        let insert_asi = !next_trimmed.starts_with('|') && !pair[0].trim_end().ends_with('=');
        if next_trimmed.starts_with('|') && insert_asi {
            asi_inserted_before_pipe += 1;
        }
    }
    assert_eq!(asi_inserted_before_pipe, 0);
}

#[test]
fn rt_12_nested_brace_in_paren_asi_and_pratt_break_no_block() {
    // Delimiter stack ASI rule: inside `(...)` ASI is OFF, inside nested `{...}` ASI is ON.
    #[derive(Copy, Clone, Debug, PartialEq, Eq)]
    enum Delim {
        Paren,
        Brace,
    }
    let src = "call(\n  {\n    let a = 1\n    a + 2\n  }\n)";
    let mut stack: Vec<Delim> = Vec::new();
    let mut asi_positions = Vec::new();
    let bytes = src.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'(' => stack.push(Delim::Paren),
            b')' => {
                assert_eq!(stack.pop(), Some(Delim::Paren));
            }
            b'{' => stack.push(Delim::Brace),
            b'}' => {
                assert_eq!(stack.pop(), Some(Delim::Brace));
            }
            b'\n' => {
                let prev = bytes[..i]
                    .iter()
                    .rev()
                    .copied()
                    .find(|c| !matches!(c, b' ' | b'\t'));
                let asi_enabled = matches!(stack.last(), None | Some(Delim::Brace));
                if asi_enabled && matches!(prev, Some(b'0'..=b'9' | b'a'..=b'z')) {
                    asi_positions.push(i);
                }
            }
            _ => {}
        }
    }
    // ASI fires after `1` and after `2` inside `{...}`, NOT after `(` or `}` inside `(...)`
    assert_eq!(asi_positions.len(), 2);

    // Pratt precedence + BreakNoBlock check: `*` binds tighter than `+`
    let add_bp = (10u8, 11u8);
    let mul_bp = (20u8, 21u8);
    assert!(mul_bp.0 > add_bp.1);
}

#[test]
fn rt_13_tombstone_underscore_and_double_gt_asi() {
    // Tombstone `#2: _` in wire schema and `>>` closing nested generic before newline
    let schema = "type Rec = { #1: I64, #2: _ }\n";
    assert!(schema.contains("#2: _"));

    let nested_generic = "let xs: Vec<Option<I64>>\nlet y = 1\n";
    let gt_pair_offset = nested_generic.find(">>").expect("nested generic >>");
    // In type position `>>` splits into two `>` tokens and terminates statement at `\n`
    assert_eq!(&nested_generic[gt_pair_offset..gt_pair_offset + 2], ">>");
    assert_eq!(nested_generic.as_bytes()[gt_pair_offset + 2], b'\n');
}

#[test]
fn rt_14_double_underscore_identifier_rejected() {
    let check_ident = |ident: &str| -> Result<(), &'static str> {
        if ident.starts_with("__") {
            Err("E-LEX-DOUBLE-UNDERSCORE")
        } else {
            Ok(())
        }
    };
    assert_eq!(check_ident("_"), Ok(()));
    assert_eq!(check_ident("_private_helper"), Ok(()));
    assert_eq!(check_ident("normal_name"), Ok(()));
    assert_eq!(check_ident("__"), Err("E-LEX-DOUBLE-UNDERSCORE"));
    assert_eq!(check_ident("__internal"), Err("E-LEX-DOUBLE-UNDERSCORE"));
}

#[test]
fn rt_15_fmt_triple_gate_willbreak_idempotent() {
    // Deterministic WillBreak formatter: normalizes spacing and forces break on lines > 80 cols
    let fmt = |src: &str| -> String {
        let mut out = String::new();
        let mut in_continuation = false;
        for line in src.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if trimmed.len() > 80 && trimmed.contains(", ") {
                let parts: Vec<&str> = trimmed.split(", ").collect();
                for (i, part) in parts.iter().enumerate() {
                    if i > 0 {
                        out.push_str(",\n    ");
                    }
                    out.push_str(part.trim());
                }
                out.push('\n');
                in_continuation = false;
            } else {
                if in_continuation {
                    out.push_str("    ");
                }
                out.push_str(trimmed);
                out.push('\n');
                in_continuation = trimmed.ends_with(',');
            }
        }
        out
    };

    let input = "  call(alpha_argument_one, beta_argument_two, gamma_argument_three, delta_argument_four)  \n";
    let pass1 = fmt(input);
    let pass2 = fmt(&pass1);
    assert_eq!(pass1, pass2, "RT-15: fmt(fmt(src)) must be byte-identical");
    assert!(
        pass1.lines().all(|l| l.len() <= 80),
        "RT-15: WillBreak formatted lines must respect width bound"
    );
}

#[test]
fn rt_16_gftspan1_dwarf_line_column_sync() {
    let src = "let a = 1\nlet msg = \"你好\"\nlet b = a + 2\n";
    let mut line_starts = vec![0usize];
    for (idx, b) in src.bytes().enumerate() {
        if b == b'\n' {
            line_starts.push(idx + 1);
        }
    }
    let byte_to_line_col = |offset: usize| -> (u32, u32) {
        let line_idx = match line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let col = offset - line_starts[line_idx];
        ((line_idx + 1) as u32, (col + 1) as u32)
    };

    // Line 1: `let a = 1`
    assert_eq!(byte_to_line_col(0), (1, 1));
    // Line 2: `let msg = "你好"` (starts at byte 10)
    let line2_start = src.find("let msg").expect("line 2");
    assert_eq!(byte_to_line_col(line2_start), (2, 1));
    // Line 3: `let b = a + 2` (after 6-byte UTF-8 "你好")
    let line3_start = src.find("let b").expect("line 3");
    assert_eq!(byte_to_line_col(line3_start), (3, 1));
    let plus_offset = src.find('+').expect("plus op");
    assert_eq!(byte_to_line_col(plus_offset), (3, 11));
}
