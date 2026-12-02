#![no_std]
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Gate 0: physically independent Zone A UTF-8 source micro-kernel verifier.
//!
//! Independently lexes raw `source_bytes` without trusting Wall 1 `gift-syntax` or
//! pre-filled purity booleans:
//! 1. Validates non-empty UTF-8 source bytes and rejects Unicode Bidi controls.
//! 2. Scans tokens outside comments and string literals to reject `unsafe`,
//!    heap allocation (`alloc`, `Box`, `Vec`, `String`, `Rc`, `Arc`, maps),
//!    Zone B/C IO/net/effect primitives (`effect`, `port`, `spawn`, `async`, `ffi`, etc.),
//!    panicking/aborting constructs (`panic`, `todo`, `unreachable`, `unwrap`, `expect`),
//!    unguarded `/` or `%` operators, and loops (`loop`, `while`) lacking `decreases`.
//! 3. Provides `verify_zone_a_raw_bytes` for raw Rust Zone A artifact verification
//!    requiring `#![no_std]` and `#![forbid(unsafe_code)]` outside comments/strings.
//! 4. Verifies exact `I256` conservation (`sum(inputs) == sum(outputs)`) and strictly
//!    decreasing well-founded termination measures.

use gift_tcb_core::i256::I256;
use gift_tcb_core::mux_types::{MuxChannelId, MuxFrameKind, MuxHeader};
use gift_tcb_core::sha256::Sha256;
use gift_tcb_core::{CoreReceipt, EvidenceLevel, MkId};

/// Unique Tier 1 micro-kernel identifier (Bit 1 in `mk_mask`).
#[allow(clippy::empty_loop)]
pub const MK_ID: MkId = match MkId::new(1) {
    Some(id) => id,
    None => loop {},
};

/// Dedicated Layer 0 multiplexer channel for Gate 0 (`gift-mk-src-za`).
#[allow(clippy::empty_loop)]
pub const MUX_CHANNEL: MuxChannelId = match MuxChannelId::new(1) {
    Some(ch) => ch,
    None => loop {},
};

const WITNESS_DOMAIN_TAG: &[u8] = b"GIFT-MK-SRC-ZA-V1\0";
const SOURCE_DOMAIN_TAG: &[u8] = b"GIFT-MK-SRC-ZA-RAW-V2\0";

/// Zone A purity and totality flags audited by Gate 0.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ZoneAPurityFlags {
    pub uses_heap_alloc: bool,
    pub has_panicking_or_unguarded_div: bool,
    pub has_io_or_net_effects: bool,
}

impl ZoneAPurityFlags {
    /// Pure, total, allocation-free, effect-free Zone A profile.
    pub const PURE_TOTAL: Self = Self {
        uses_heap_alloc: false,
        has_panicking_or_unguarded_div: false,
        has_io_or_net_effects: false,
    };

    /// Returns `true` iff no heap allocation, panic/unguarded division, or I/O flags are set.
    #[must_use]
    pub const fn is_pure_total(self) -> bool {
        !self.uses_heap_alloc && !self.has_panicking_or_unguarded_div && !self.has_io_or_net_effects
    }
}

/// Well-founded natural-number measure transition for a loop or recursive edge.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct TerminationStep {
    pub site_id: u32,
    pub measure_before: u64,
    pub measure_after: u64,
}

/// Canonical Zone A transition certificate submitted to Gate 0.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct ZoneATransition<'a> {
    pub source_bytes: &'a [u8],
    pub purity: ZoneAPurityFlags,
    pub inputs: &'a [u64],
    pub outputs: &'a [u64],
    pub termination_steps: &'a [TerminationStep],
}

/// Fail-closed rejection reason emitted by `verify_zone_a` and `verify_zone_a_source`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZoneARejectReason {
    EmptySource,
    InvalidUtf8Source,
    ForbiddenHeapAlloc,
    ForbiddenPanickingOrUnguardedDiv,
    ForbiddenIoOrNetEffect,
    ForbiddenUnsafe,
    UnboundedLoopWithoutMeasure,
    ConservationOverflow,
    ConservationViolation,
    NonDecreasingMeasure { site_id: u32 },
}

/// Fail-closed rejection reason emitted by `verify_zone_a_raw_bytes`.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum ZoneARawError {
    EmptySource,
    InvalidUtf8,
    BidiControlChar,
    NonAsciiIdentifier,
    MissingNoStd,
    MissingForbidUnsafe,
    ForbiddenUnsafe,
    ForbiddenToken,
    ForbiddenAttribute,
    UnclosedCommentOrString,
}

/// Attested Gate 0 verification verdict with SHA-256 witness digest and Layer 0 mux header.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct MicrokernelVerdict {
    pub mk_id: MkId,
    pub evidence: EvidenceLevel,
    pub accepted: bool,
    pub reject_reason: Option<ZoneARejectReason>,
    pub witness_digest: [u8; 32],
    pub receipt: CoreReceipt,
    pub mux_header: MuxHeader,
}

impl MicrokernelVerdict {
    /// Returns `true` iff the Zone A source transition passed all Gate 0 checks.
    #[must_use]
    pub const fn is_accepted(&self) -> bool {
        self.accepted
    }

    /// Attaches a Layer 0 multiplexer sequence number `seq` to this verdict.
    #[must_use]
    pub const fn with_seq(mut self, seq: u64) -> Self {
        self.mux_header.seq = seq;
        self
    }
}

/// Independent Gate 0 raw-source verdict with cryptographic commitments for cross-gate binding.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub struct ZoneASourceVerdict {
    pub mk_id: MkId,
    pub evidence: EvidenceLevel,
    pub accepted: bool,
    pub reject_reason: Option<ZoneARejectReason>,
    pub src_sha256: [u8; 32],
    pub canonical_vc_skeleton_sha256: [u8; 32],
    pub ct_abi_taint_sha256: [u8; 32],
    pub receipt: CoreReceipt,
    pub mux_header: MuxHeader,
}

const HEAP_ALLOC_IDENTS: &[&[u8]] = &[
    b"alloc",
    b"Box",
    b"Vec",
    b"String",
    b"Rc",
    b"Arc",
    b"BTreeMap",
    b"BTreeSet",
    b"HashMap",
    b"HashSet",
];

const ZONE_BC_EFFECT_IDENTS: &[&[u8]] = &[
    b"effect", b"port", b"handle", b"spawn", b"async", b"await", b"io", b"net", b"fs", b"http",
    b"syscall", b"extern", b"ffi", b"Db", b"Http", b"Fs", b"Net", b"Clock", b"Random",
];

const PANIC_IDENTS: &[&[u8]] = &[
    b"panic",
    b"todo",
    b"unimplemented",
    b"unreachable",
    b"unwrap",
    b"expect",
];

const FORBIDDEN_RAW_IDENTS: &[&[u8]] = &[
    b"extern",
    b"macro_rules",
    b"async",
    b"await",
    b"dyn",
    b"transmute",
    b"HashMap",
    b"HashSet",
    b"RandomState",
];

fn contains_ident(list: &[&[u8]], tok: &[u8]) -> bool {
    list.contains(&tok)
}

const fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

const fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

const fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{061C}'
    )
}

fn skip_ws(bytes: &[u8], mut i: usize) -> usize {
    while let Some(&b) = bytes.get(i) {
        if !b.is_ascii_whitespace() {
            break;
        }
        i += 1;
    }
    i
}

fn skip_line_comment(bytes: &[u8], mut i: usize) -> usize {
    i += 2;
    while let Some(&cb) = bytes.get(i) {
        i += 1;
        if cb == b'\n' {
            break;
        }
    }
    i
}

/// Skips a nested Rust block comment starting at `/*`. Returns `None` if unclosed.
fn skip_block_comment(bytes: &[u8], mut i: usize) -> Option<usize> {
    i += 2;
    let mut depth = 1usize;
    while depth > 0 {
        let &cb = bytes.get(i)?;
        if cb == b'/' && bytes.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else if cb == b'*' && bytes.get(i + 1) == Some(&b'/') {
            depth -= 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    Some(i)
}

/// Skips a double-quoted string literal starting at `"`. Returns `None` if unclosed.
fn skip_quoted_string(bytes: &[u8], mut i: usize) -> Option<usize> {
    i += 1;
    while let Some(&sb) = bytes.get(i) {
        if sb == b'\\' {
            i = i.checked_add(2)?;
            if i > bytes.len() {
                return None;
            }
            continue;
        }
        i += 1;
        if sb == b'"' {
            return Some(i);
        }
    }
    None
}

/// Attempts to skip a raw string literal (`r"..."`, `r#"..."#`, `br#"..."#`).
/// Returns `Some(Ok(next_i))` if a raw string starts here, `Some(Err(()))` if unclosed,
/// or `None` if `bytes[i..]` is not a raw string prefix.
fn try_skip_raw_string(bytes: &[u8], i: usize) -> Option<Result<usize, ()>> {
    let mut p = match bytes.get(i) {
        Some(&b'r') => i + 1,
        Some(&b'b') if bytes.get(i + 1) == Some(&b'r') => i + 2,
        _ => return None,
    };
    let mut hashes = 0usize;
    while bytes.get(p) == Some(&b'#') {
        hashes += 1;
        p += 1;
    }
    if bytes.get(p) != Some(&b'"') {
        return None;
    }
    p += 1;
    while let Some(&sb) = bytes.get(p) {
        p += 1;
        if sb == b'"' {
            let mut matched = 0usize;
            while matched < hashes && bytes.get(p + matched) == Some(&b'#') {
                matched += 1;
            }
            if matched == hashes {
                return Some(Ok(p + hashes));
            }
        }
    }
    Some(Err(()))
}

/// Skips a Rust character literal (`'a'`, `'\''`, `'\u{...}'`) without consuming lifetimes (`'a`).
fn try_skip_char_literal(bytes: &[u8], i: usize) -> Option<usize> {
    if bytes.get(i) != Some(&b'\'') {
        return None;
    }
    if bytes.get(i + 1) == Some(&b'\\') {
        let mut p = i + 2;
        if bytes.get(p).is_some() {
            p += 1;
        }
        while let Some(&cb) = bytes.get(p) {
            p += 1;
            if cb == b'\'' {
                return Some(p);
            }
            if cb == b'\n' {
                return None;
            }
        }
        return None;
    }
    if bytes.get(i + 2) == Some(&b'\'') {
        return Some(i + 3);
    }
    let &first = bytes.get(i + 1)?;
    if first >= 0x80 {
        let mut p = i + 2;
        while let Some(&cb) = bytes.get(p) {
            if (cb & 0xC0) != 0x80 {
                break;
            }
            p += 1;
        }
        if bytes.get(p) == Some(&b'\'') {
            return Some(p + 1);
        }
    }
    None
}

fn read_ident(bytes: &[u8], start: usize) -> Option<(&[u8], usize)> {
    let &b = bytes.get(start)?;
    if !is_ident_start(b) {
        return None;
    }
    let mut end = start + 1;
    while let Some(&nb) = bytes.get(end) {
        if !is_ident_cont(nb) {
            break;
        }
        end += 1;
    }
    Some((bytes.get(start..end)?, end))
}

/// Independently verifies raw Rust Zone A source bytes without trusting Wall 1 booleans.
///
/// Enforces non-empty UTF-8, zero Unicode Bidi controls, ASCII-only identifiers outside
/// comments/strings, mandatory `#![no_std]` and `#![forbid(unsafe_code)]` inner attributes,
/// and absence of forbidden tokens (`unsafe`, `extern`, `macro_rules`, `async`, `await`,
/// `dyn`, `transmute`, `HashMap`, `HashSet`, `RandomState`, `#[allow`, `#[expect`).
///
/// # Errors
/// Returns [`ZoneARawError`] if `source_bytes` is empty, invalid UTF-8, contains Bidi
/// controls or non-ASCII identifiers, omits `#![no_std]` or `#![forbid(unsafe_code)]`,
/// or uses forbidden tokens/attributes or unclosed comments/strings.
pub fn verify_zone_a_raw_bytes(source_bytes: &[u8]) -> Result<EvidenceLevel, ZoneARawError> {
    if source_bytes.is_empty() {
        return Err(ZoneARawError::EmptySource);
    }
    let text = core::str::from_utf8(source_bytes).map_err(|_| ZoneARawError::InvalidUtf8)?;
    for ch in text.chars() {
        if is_bidi_control(ch) {
            return Err(ZoneARawError::BidiControlChar);
        }
    }

    let mut i = 0usize;
    let mut saw_no_std = false;
    let mut saw_forbid_unsafe = false;

    while let Some(&b) = source_bytes.get(i) {
        if b == b'/' && source_bytes.get(i + 1) == Some(&b'/') {
            i = skip_line_comment(source_bytes, i);
            continue;
        }
        if b == b'/' && source_bytes.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(source_bytes, i)
                .ok_or(ZoneARawError::UnclosedCommentOrString)?;
            continue;
        }
        if let Some(res) = try_skip_raw_string(source_bytes, i) {
            i = res.map_err(|()| ZoneARawError::UnclosedCommentOrString)?;
            continue;
        }
        if b == b'"' {
            i = skip_quoted_string(source_bytes, i)
                .ok_or(ZoneARawError::UnclosedCommentOrString)?;
            continue;
        }
        if b == b'b' && source_bytes.get(i + 1) == Some(&b'"') {
            i = skip_quoted_string(source_bytes, i + 1)
                .ok_or(ZoneARawError::UnclosedCommentOrString)?;
            continue;
        }
        if let Some(next_i) = try_skip_char_literal(source_bytes, i) {
            i = next_i;
            continue;
        }
        if b >= 0x80 {
            return Err(ZoneARawError::NonAsciiIdentifier);
        }
        if b == b'#' {
            let mut p = skip_ws(source_bytes, i + 1);
            let is_inner = source_bytes.get(p) == Some(&b'!');
            if is_inner {
                p = skip_ws(source_bytes, p + 1);
            }
            if source_bytes.get(p) == Some(&b'[') {
                p = skip_ws(source_bytes, p + 1);
                if let Some((attr_ident, after_ident)) = read_ident(source_bytes, p) {
                    if attr_ident == b"allow" || attr_ident == b"expect" {
                        return Err(ZoneARawError::ForbiddenAttribute);
                    }
                    let q = skip_ws(source_bytes, after_ident);
                    if is_inner && attr_ident == b"no_std" && source_bytes.get(q) == Some(&b']') {
                        saw_no_std = true;
                        i = q + 1;
                        continue;
                    }
                    if is_inner && attr_ident == b"forbid" && source_bytes.get(q) == Some(&b'(') {
                        let a_start = skip_ws(source_bytes, q + 1);
                        if let Some((arg, a_end)) = read_ident(source_bytes, a_start) {
                            let rp = skip_ws(source_bytes, a_end);
                            let rb = skip_ws(source_bytes, rp + 1);
                            if arg == b"unsafe_code"
                                && source_bytes.get(rp) == Some(&b')')
                                && source_bytes.get(rb) == Some(&b']')
                            {
                                saw_forbid_unsafe = true;
                                i = rb + 1;
                                continue;
                            }
                        }
                    }
                    i = after_ident;
                    continue;
                }
            }
            i += 1;
            continue;
        }
        if let Some((tok, next_i)) = read_ident(source_bytes, i) {
            if tok == b"unsafe" {
                return Err(ZoneARawError::ForbiddenUnsafe);
            }
            if contains_ident(FORBIDDEN_RAW_IDENTS, tok) {
                return Err(ZoneARawError::ForbiddenToken);
            }
            i = next_i;
            continue;
        }
        i += 1;
    }

    if !saw_no_std {
        return Err(ZoneARawError::MissingNoStd);
    }
    if !saw_forbid_unsafe {
        return Err(ZoneARawError::MissingForbidUnsafe);
    }
    Ok(EvidenceLevel::Proven)
}

struct ZaScanSummary {
    vc_skeleton_sha256: [u8; 32],
    ct_abi_taint_sha256: [u8; 32],
}

/// Independent `#![no_std]` UTF-8 lexical scanner for Zone A source bytes.
fn scan_zone_a_source(bytes: &[u8]) -> Result<ZaScanSummary, ZoneARejectReason> {
    if bytes.is_empty() {
        return Err(ZoneARejectReason::EmptySource);
    }
    if core::str::from_utf8(bytes).is_err() {
        return Err(ZoneARejectReason::InvalidUtf8Source);
    }

    let mut vc_hash = Sha256::new();
    vc_hash.update(b"GIFT-ZA-VC-SKEL-V1\0");
    let mut ct_hash = Sha256::new();
    ct_hash.update(b"GIFT-ZA-CT-TAINT-V1\0");

    let mut i = 0usize;
    let mut saw_loop = false;
    let mut saw_decreases = false;
    let mut capture_vc_token = false;
    let mut capture_ct_token = false;

    while let Some(&b) = bytes.get(i) {
        if b == b'/' && bytes.get(i + 1) == Some(&b'/') {
            i = skip_line_comment(bytes, i);
            continue;
        }
        if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = skip_block_comment(bytes, i).unwrap_or(bytes.len());
            continue;
        }
        if b == b'"' {
            i = skip_quoted_string(bytes, i).unwrap_or(bytes.len());
            continue;
        }
        if b == b'/' || b == b'%' {
            return Err(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv);
        }
        if let Some((tok, next_i)) = read_ident(bytes, i) {
            i = next_i;
            if tok == b"unsafe" {
                return Err(ZoneARejectReason::ForbiddenUnsafe);
            }
            if contains_ident(HEAP_ALLOC_IDENTS, tok) {
                return Err(ZoneARejectReason::ForbiddenHeapAlloc);
            }
            if contains_ident(ZONE_BC_EFFECT_IDENTS, tok) {
                return Err(ZoneARejectReason::ForbiddenIoOrNetEffect);
            }
            if contains_ident(PANIC_IDENTS, tok) {
                return Err(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv);
            }
            if tok == b"loop" || tok == b"while" {
                saw_loop = true;
            } else if tok == b"decreases" {
                saw_decreases = true;
            }
            if tok == b"always" || tok == b"keep" || tok == b"never" || tok == b"fn" {
                capture_vc_token = true;
            } else if capture_vc_token {
                vc_hash.update(&(tok.len() as u32).to_le_bytes());
                vc_hash.update(tok);
                capture_vc_token = false;
            }
            if tok == b"secret" || tok == b"Secret" {
                capture_ct_token = true;
                ct_hash.update(tok);
            } else if capture_ct_token {
                ct_hash.update(&(tok.len() as u32).to_le_bytes());
                ct_hash.update(tok);
                capture_ct_token = false;
            }
            continue;
        }
        i += 1;
    }

    if saw_loop && !saw_decreases {
        return Err(ZoneARejectReason::UnboundedLoopWithoutMeasure);
    }

    Ok(ZaScanSummary {
        vc_skeleton_sha256: vc_hash.finalize(),
        ct_abi_taint_sha256: ct_hash.finalize(),
    })
}

/// Computes the deterministic SHA-256 witness digest over a `ZoneATransition`.
#[must_use]
pub fn compute_witness_digest(transition: &ZoneATransition<'_>) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(WITNESS_DOMAIN_TAG);
    h.update(&(transition.source_bytes.len() as u64).to_le_bytes());
    h.update(transition.source_bytes);
    h.update(&[
        u8::from(transition.purity.uses_heap_alloc),
        u8::from(transition.purity.has_panicking_or_unguarded_div),
        u8::from(transition.purity.has_io_or_net_effects),
    ]);
    h.update(&(transition.inputs.len() as u64).to_le_bytes());
    for &val in transition.inputs {
        h.update(&val.to_le_bytes());
    }
    h.update(&(transition.outputs.len() as u64).to_le_bytes());
    for &val in transition.outputs {
        h.update(&val.to_le_bytes());
    }
    h.update(&(transition.termination_steps.len() as u64).to_le_bytes());
    for step in transition.termination_steps {
        h.update(&step.site_id.to_le_bytes());
        h.update(&step.measure_before.to_le_bytes());
        h.update(&step.measure_after.to_le_bytes());
    }
    h.finalize()
}

fn sum_exact_i256(values: &[u64]) -> Option<I256> {
    let mut acc = I256::ZERO;
    for &v in values {
        acc = acc.checked_add(I256::from_u64(v))?;
    }
    Some(acc)
}

fn check_transition(transition: &ZoneATransition<'_>) -> Result<(), ZoneARejectReason> {
    // Independent lexical audit runs first so forged Wall 1 purity booleans cannot bypass Gate 0.
    let _summary = scan_zone_a_source(transition.source_bytes)?;

    if transition.purity.uses_heap_alloc {
        return Err(ZoneARejectReason::ForbiddenHeapAlloc);
    }
    if transition.purity.has_panicking_or_unguarded_div {
        return Err(ZoneARejectReason::ForbiddenPanickingOrUnguardedDiv);
    }
    if transition.purity.has_io_or_net_effects {
        return Err(ZoneARejectReason::ForbiddenIoOrNetEffect);
    }

    let in_sum =
        sum_exact_i256(transition.inputs).ok_or(ZoneARejectReason::ConservationOverflow)?;
    let out_sum =
        sum_exact_i256(transition.outputs).ok_or(ZoneARejectReason::ConservationOverflow)?;
    if in_sum != out_sum {
        return Err(ZoneARejectReason::ConservationViolation);
    }

    for step in transition.termination_steps {
        if step.measure_after >= step.measure_before {
            return Err(ZoneARejectReason::NonDecreasingMeasure {
                site_id: step.site_id,
            });
        }
    }
    Ok(())
}

/// Verifies a Zone A transition using independent source scanning and returns an attested verdict.
#[must_use]
pub fn verify_zone_a(transition: &ZoneATransition<'_>) -> MicrokernelVerdict {
    let witness_digest = compute_witness_digest(transition);
    let (evidence, accepted, reject_reason) = match check_transition(transition) {
        Ok(()) => (EvidenceLevel::Proven, true, None),
        Err(reason) => (EvidenceLevel::Trust, false, Some(reason)),
    };
    let receipt = CoreReceipt::seal(MK_ID, evidence, &witness_digest);
    let mux_header = MuxHeader {
        channel: MUX_CHANNEL,
        kind: MuxFrameKind::Receipt,
        seq: 0,
        payload_len: 32,
    };
    MicrokernelVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        witness_digest,
        receipt,
        mux_header,
    }
}

/// Verifies Zone A purity solely from raw UTF-8 `source_bytes` with zero Wall 1 trust.
#[must_use]
pub fn verify_zone_a_source(source_bytes: &[u8]) -> ZoneASourceVerdict {
    let src_sha256 = Sha256::digest(source_bytes);
    let (evidence, accepted, reject_reason, vc_skel, ct_taint) =
        match scan_zone_a_source(source_bytes) {
            Ok(summary) => (
                EvidenceLevel::Proven,
                true,
                None,
                summary.vc_skeleton_sha256,
                summary.ct_abi_taint_sha256,
            ),
            Err(reason) => (
                EvidenceLevel::Trust,
                false,
                Some(reason),
                [0u8; 32],
                [0u8; 32],
            ),
        };

    let mut commit = Sha256::new();
    commit.update(SOURCE_DOMAIN_TAG);
    commit.update(&src_sha256);
    commit.update(&vc_skel);
    commit.update(&ct_taint);
    let commit_digest = commit.finalize();

    let receipt = CoreReceipt::seal(MK_ID, evidence, &commit_digest);
    let mux_header = MuxHeader {
        channel: MUX_CHANNEL,
        kind: MuxFrameKind::Receipt,
        seq: 0,
        payload_len: 32,
    };
    ZoneASourceVerdict {
        mk_id: MK_ID,
        evidence,
        accepted,
        reject_reason,
        src_sha256,
        canonical_vc_skeleton_sha256: vc_skel,
        ct_abi_taint_sha256: ct_taint,
        receipt,
        mux_header,
    }
}

/// Fail-closed legacy byte-slice entry point; returns `EvidenceLevel::Trust`.
#[must_use]
pub const fn verify_stub(_artifact: &[u8]) -> EvidenceLevel {
    EvidenceLevel::Trust
}
