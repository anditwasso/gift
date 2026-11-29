// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
//! @spec(SPEC-M4)
//!
//! Unicode Security & Text Normalization Standards:
//! - UAX #15: Unicode Normalization Form C (`to_nfc`, `is_nfc`, `require_nfc`)
//! - UAX #29: Extended Grapheme Cluster segmentation (`grapheme_clusters`, `grapheme_count`)
//! - UTS #39: Confusable skeletonization (`confusable_skeleton`, `are_confusable`),
//!   mixed-script spoofing detection (`check_mixed_script`), and
//!   Bidi / CVE-2021-42574 Trojan-Source control-character guard (`check_bidi_trojan_source`).

use std::collections::BTreeSet;
use std::error::Error;
use std::fmt;

use unicode_normalization::{UnicodeNormalization, is_nfc as unicode_is_nfc};

/// Canonical diagnostic code for non-NFC input.
pub const ERR_UNICODE_NON_NFC: &str = "E-SEC-UNICODE-NON-NFC";
/// Canonical diagnostic code for dangerous Bidi / Trojan-Source control characters.
pub const ERR_UNICODE_BIDI_SPOOF: &str = "E-SEC-UNICODE-BIDI";
/// Canonical diagnostic code for suspicious mixed-script identifiers.
pub const ERR_UNICODE_MIXED_SCRIPT: &str = "E-SEC-UNICODE-MIXED-SCRIPT";
/// Canonical diagnostic code for invisible or default-ignorable identifier characters.
pub const ERR_UNICODE_INVISIBLE_CHAR: &str = "E-SEC-UNICODE-INVISIBLE";
/// Canonical diagnostic code for unbalanced Bidi embedding/isolate spans.
pub const ERR_UNICODE_UNBALANCED_BIDI: &str = "E-SEC-UNICODE-UNBALANCED-BIDI";

/// Errors emitted by Unicode normalization and spoofing guards.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnicodeSecurityError {
    /// Input text is not in UAX #15 Normalization Form C (NFC).
    NonNfcInput,
    /// Input contains a dangerous bidirectional override/embedding/isolate character.
    BidiControlDetected {
        code_point: u32,
        byte_offset: usize,
        name: &'static str,
    },
    /// Input contains unbalanced Bidi explicit directional formatting controls.
    UnbalancedBidiControls { reason: &'static str },
    /// Input contains mixed scripts disallowed by the active script policy.
    MixedScript { scripts: BTreeSet<ScriptKind> },
    /// Input contains an invisible / zero-width spoofing character.
    InvisibleCharacter { code_point: u32, byte_offset: usize },
}

impl UnicodeSecurityError {
    /// Returns the canonical diagnostic code for this Unicode security error.
    #[must_use]
    pub const fn diagnostic_code(&self) -> &'static str {
        match self {
            Self::NonNfcInput => ERR_UNICODE_NON_NFC,
            Self::BidiControlDetected { .. } => ERR_UNICODE_BIDI_SPOOF,
            Self::UnbalancedBidiControls { .. } => ERR_UNICODE_UNBALANCED_BIDI,
            Self::MixedScript { .. } => ERR_UNICODE_MIXED_SCRIPT,
            Self::InvisibleCharacter { .. } => ERR_UNICODE_INVISIBLE_CHAR,
        }
    }
}

impl fmt::Display for UnicodeSecurityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NonNfcInput => {
                write!(
                    f,
                    "[{ERR_UNICODE_NON_NFC}] input is not UAX #15 NFC-normalized"
                )
            }
            Self::BidiControlDetected {
                code_point,
                byte_offset,
                name,
            } => write!(
                f,
                "[{ERR_UNICODE_BIDI_SPOOF}] dangerous Bidi control U+{code_point:04X} ({name}) at byte {byte_offset}"
            ),
            Self::UnbalancedBidiControls { reason } => {
                write!(
                    f,
                    "[{ERR_UNICODE_UNBALANCED_BIDI}] unbalanced Bidi controls: {reason}"
                )
            }
            Self::MixedScript { scripts } => {
                write!(
                    f,
                    "[{ERR_UNICODE_MIXED_SCRIPT}] mixed-script spoofing risk across {scripts:?}"
                )
            }
            Self::InvisibleCharacter {
                code_point,
                byte_offset,
            } => write!(
                f,
                "[{ERR_UNICODE_INVISIBLE_CHAR}] invisible spoofing char U+{code_point:04X} at byte {byte_offset}"
            ),
        }
    }
}

impl Error for UnicodeSecurityError {}

// ============================================================================
// 1. UAX #15 NFC Normalization
// ============================================================================

/// Normalizes `input` to UAX #15 Normalization Form C (NFC).
#[must_use]
pub fn to_nfc(input: &str) -> String {
    input.nfc().collect()
}

/// Returns `true` iff `input` is already in UAX #15 Normalization Form C (NFC).
#[must_use]
pub fn is_nfc(input: &str) -> bool {
    unicode_is_nfc(input)
}

/// Verifies that `input` is already NFC-normalized, returning `Err(NonNfcInput)` otherwise.
pub fn require_nfc(input: &str) -> Result<(), UnicodeSecurityError> {
    if is_nfc(input) {
        Ok(())
    } else {
        Err(UnicodeSecurityError::NonNfcInput)
    }
}

// ============================================================================
// 2. UAX #29 Extended Grapheme Cluster Segmentation
// ============================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GcbClass {
    Cr,
    Lf,
    Control,
    Extend,
    Zwj,
    RegionalIndicator,
    Prepend,
    SpacingMark,
    HangulL,
    HangulV,
    HangulT,
    HangulLv,
    HangulLvt,
    Other,
}

#[must_use]
const fn classify_gcb(ch: char) -> GcbClass {
    let cp = ch as u32;
    if cp == 0x000D {
        return GcbClass::Cr;
    }
    if cp == 0x000A {
        return GcbClass::Lf;
    }
    if cp == 0x200D {
        return GcbClass::Zwj;
    }
    if cp >= 0x1F1E6 && cp <= 0x1F1FF {
        return GcbClass::RegionalIndicator;
    }
    if is_gcb_control(cp) {
        return GcbClass::Control;
    }
    if is_gcb_prepend(cp) {
        return GcbClass::Prepend;
    }
    if is_gcb_hangul_l(cp) {
        return GcbClass::HangulL;
    }
    if is_gcb_hangul_v(cp) {
        return GcbClass::HangulV;
    }
    if is_gcb_hangul_t(cp) {
        return GcbClass::HangulT;
    }
    if cp >= 0xAC00 && cp <= 0xD7A3 {
        let offset = cp - 0xAC00;
        if offset.is_multiple_of(28) {
            return GcbClass::HangulLv;
        }
        return GcbClass::HangulLvt;
    }
    if is_gcb_extend(cp) {
        return GcbClass::Extend;
    }
    if is_gcb_spacing_mark(cp) {
        return GcbClass::SpacingMark;
    }
    GcbClass::Other
}

#[must_use]
const fn is_gcb_control(cp: u32) -> bool {
    matches!(
        cp,
        0x0000..=0x0009
            | 0x000B..=0x000C
            | 0x000E..=0x001F
            | 0x007F..=0x009F
            | 0x00AD
            | 0x061C
            | 0x180E
            | 0x200B
            | 0x200E..=0x200F
            | 0x2028..=0x202E
            | 0x2060..=0x2064
            | 0x2066..=0x206F
            | 0xFEFF
            | 0xFFF9..=0xFFFB
    )
}

#[must_use]
const fn is_gcb_prepend(cp: u32) -> bool {
    matches!(
        cp,
        0x0600..=0x0605
            | 0x06DD
            | 0x070F
            | 0x0890..=0x0891
            | 0x08E2
            | 0x0D4E
            | 0x110BD
            | 0x110CD
            | 0x111C2..=0x111C3
            | 0x1193F
            | 0x11941
            | 0x11A3A
            | 0x11A84..=0x11A89
            | 0x11D46
            | 0x11F02
    )
}

#[must_use]
const fn is_gcb_hangul_l(cp: u32) -> bool {
    matches!(cp, 0x1100..=0x115F | 0xA960..=0xA97C)
}

#[must_use]
const fn is_gcb_hangul_v(cp: u32) -> bool {
    matches!(cp, 0x1160..=0x11A7 | 0xD7B0..=0xD7C6)
}

#[must_use]
const fn is_gcb_hangul_t(cp: u32) -> bool {
    matches!(cp, 0x11A8..=0x11FF | 0xD7CB..=0xD7FB)
}

#[must_use]
const fn is_gcb_extend(cp: u32) -> bool {
    matches!(
        cp,
        0x0300..=0x036F
            | 0x0483..=0x0489
            | 0x0591..=0x05BD
            | 0x05BF
            | 0x05C1..=0x05C2
            | 0x05C4..=0x05C5
            | 0x05C7
            | 0x0610..=0x061A
            | 0x064B..=0x065F
            | 0x0670
            | 0x06D6..=0x06DC
            | 0x06DF..=0x06E4
            | 0x06E7..=0x06E8
            | 0x06EA..=0x06ED
            | 0x0901..=0x0902
            | 0x093C
            | 0x0941..=0x0948
            | 0x094D
            | 0x0951..=0x0957
            | 0x0962..=0x0963
            | 0x1AB0..=0x1ACE
            | 0x1DC0..=0x1DFF
            | 0x200C
            | 0x20D0..=0x20FF
            | 0xFE00..=0xFE0F
            | 0xFE20..=0xFE2F
            | 0x1F3FB..=0x1F3FF
            | 0xE0020..=0xE007F
            | 0xE0100..=0xE01EF
    )
}

#[must_use]
const fn is_gcb_spacing_mark(cp: u32) -> bool {
    matches!(
        cp,
        0x0903
            | 0x093B
            | 0x093E..=0x0940
            | 0x0949..=0x094C
            | 0x094E..=0x094F
            | 0x0982..=0x0983
            | 0x09BE..=0x09C0
            | 0x0BBE..=0x0BBF
            | 0x0BC1..=0x0BC2
            | 0x0BC6..=0x0BC8
            | 0x0BCA..=0x0BCC
    )
}

#[must_use]
const fn is_extended_pictographic(ch: char) -> bool {
    let cp = ch as u32;
    matches!(
        cp,
        0x231A..=0x231B
            | 0x23E9..=0x23F3
            | 0x23F8..=0x23FA
            | 0x2600..=0x27BF
            | 0x2B50
            | 0x2B55
            | 0x1F004
            | 0x1F0CF
            | 0x1F18E
            | 0x1F191..=0x1F19A
            | 0x1F201..=0x1F251
            | 0x1F300..=0x1F6FF
            | 0x1F900..=0x1FAFF
    )
}

#[derive(Debug, Clone, Copy)]
struct GraphemeCursorState {
    prev_class: GcbClass,
    ext_pict_chain: bool,
    zwj_after_ext_pict: bool,
    ri_run: usize,
}

impl GraphemeCursorState {
    const fn new(first_char: char, first_class: GcbClass) -> Self {
        let ext_pict = is_extended_pictographic(first_char);
        let ri_run = if matches!(first_class, GcbClass::RegionalIndicator) {
            1
        } else {
            0
        };
        Self {
            prev_class: first_class,
            ext_pict_chain: ext_pict,
            zwj_after_ext_pict: false,
            ri_run,
        }
    }

    fn should_join(&self, cur_char: char, cur_class: GcbClass) -> bool {
        // GB3: CR x LF
        if matches!((self.prev_class, cur_class), (GcbClass::Cr, GcbClass::Lf)) {
            return true;
        }
        // GB4 / GB5: Control | CR | LF break on both sides
        if matches!(
            self.prev_class,
            GcbClass::Cr | GcbClass::Lf | GcbClass::Control
        ) || matches!(cur_class, GcbClass::Cr | GcbClass::Lf | GcbClass::Control)
        {
            return false;
        }
        // GB6: L x (L | V | LV | LVT)
        if matches!(self.prev_class, GcbClass::HangulL)
            && matches!(
                cur_class,
                GcbClass::HangulL | GcbClass::HangulV | GcbClass::HangulLv | GcbClass::HangulLvt
            )
        {
            return true;
        }
        // GB7: (LV | V) x (V | T)
        if matches!(self.prev_class, GcbClass::HangulLv | GcbClass::HangulV)
            && matches!(cur_class, GcbClass::HangulV | GcbClass::HangulT)
        {
            return true;
        }
        // GB8: (LVT | T) x T
        if matches!(self.prev_class, GcbClass::HangulLvt | GcbClass::HangulT)
            && matches!(cur_class, GcbClass::HangulT)
        {
            return true;
        }
        // GB9: x (Extend | ZWJ)
        if matches!(cur_class, GcbClass::Extend | GcbClass::Zwj) {
            return true;
        }
        // GB9a: x SpacingMark
        if matches!(cur_class, GcbClass::SpacingMark) {
            return true;
        }
        // GB9b: Prepend x
        if matches!(self.prev_class, GcbClass::Prepend) {
            return true;
        }
        // GB11: ExtPict Extend* ZWJ x ExtPict
        if matches!(self.prev_class, GcbClass::Zwj)
            && self.zwj_after_ext_pict
            && is_extended_pictographic(cur_char)
        {
            return true;
        }
        // GB12 / GB13: odd RI run joins next RI
        if matches!(cur_class, GcbClass::RegionalIndicator) && !self.ri_run.is_multiple_of(2) {
            return true;
        }
        false
    }

    fn advance(&mut self, cur_char: char, cur_class: GcbClass, joined: bool) {
        if joined {
            if matches!(cur_class, GcbClass::Extend) {
                self.zwj_after_ext_pict = false;
            } else if matches!(cur_class, GcbClass::Zwj) {
                self.zwj_after_ext_pict = self.ext_pict_chain;
            } else {
                self.zwj_after_ext_pict = false;
                self.ext_pict_chain = is_extended_pictographic(cur_char);
            }
            if matches!(cur_class, GcbClass::RegionalIndicator) {
                self.ri_run = self.ri_run.saturating_add(1);
            } else {
                self.ri_run = 0;
            }
        } else {
            self.ext_pict_chain = is_extended_pictographic(cur_char);
            self.zwj_after_ext_pict = false;
            self.ri_run = if matches!(cur_class, GcbClass::RegionalIndicator) {
                1
            } else {
                0
            };
        }
        self.prev_class = cur_class;
    }
}

/// Segments `input` into UAX #29 extended grapheme clusters without indexing/slicing panics.
#[must_use]
pub fn grapheme_clusters(input: &str) -> Vec<&str> {
    let mut iter = input.char_indices();
    let Some((first_start, first_char)) = iter.next() else {
        return Vec::new();
    };
    let mut clusters = Vec::new();
    let mut cluster_start = first_start;
    let mut state = GraphemeCursorState::new(first_char, classify_gcb(first_char));

    for (idx, ch) in iter {
        let cur_class = classify_gcb(ch);
        let joined = state.should_join(ch, cur_class);
        if !joined {
            if let Some(seg) = input.get(cluster_start..idx) {
                clusters.push(seg);
            }
            cluster_start = idx;
        }
        state.advance(ch, cur_class, joined);
    }

    if let Some(tail) = input.get(cluster_start..) {
        clusters.push(tail);
    }
    clusters
}

/// Counts UAX #29 extended grapheme clusters in `input`.
#[must_use]
pub fn grapheme_count(input: &str) -> usize {
    grapheme_clusters(input).len()
}

// ============================================================================
// 3. UTS #39 Bidi / Trojan-Source, Mixed-Script, and Confusable Skeleton
// ============================================================================

/// Unicode script family relevant to UTS #39 mixed-script spoofing checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScriptKind {
    Common,
    Inherited,
    Latin,
    Cyrillic,
    Greek,
    Han,
    Hiragana,
    Katakana,
    Hangul,
    Arabic,
    Hebrew,
    Other,
}

/// Policy governing acceptable multi-script identifier profiles under UTS #39.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScriptPolicy {
    /// At most one explicit script (besides `Common` and `Inherited`) is permitted.
    StrictSingleScript,
    /// Permits coherent East Asian mixtures (`Han + Hiragana/Katakana` or `Han + Hangul`)
    /// while rejecting cross-alphabetic spoofing (`Latin + Cyrillic`, `Latin + Greek`, etc.).
    AllowEastAsianCoherent,
}

/// Checks `input` for dangerous bidirectional formatting controls (CVE-2021-42574 Trojan Source).
pub fn check_bidi_trojan_source(input: &str) -> Result<(), UnicodeSecurityError> {
    for (byte_offset, ch) in input.char_indices() {
        if let Some(name) = bidi_control_name(ch) {
            return Err(UnicodeSecurityError::BidiControlDetected {
                code_point: ch as u32,
                byte_offset,
                name,
            });
        }
    }
    Ok(())
}

/// Validates balanced explicit Bidi embeddings/isolates in rich text while still rejecting
/// unclosed spans or unmatched `PDF` / `PDI` terminators.
pub fn validate_balanced_bidi_controls(input: &str) -> Result<(), UnicodeSecurityError> {
    let mut embed_depth: usize = 0;
    let mut isolate_depth: usize = 0;
    for ch in input.chars() {
        match ch {
            '\u{202A}' | '\u{202B}' | '\u{202D}' | '\u{202E}' => {
                embed_depth = embed_depth.saturating_add(1);
            }
            '\u{202C}' => {
                if embed_depth == 0 {
                    return Err(UnicodeSecurityError::UnbalancedBidiControls {
                        reason: "unexpected PDF (U+202C) without matching embedding/override",
                    });
                }
                embed_depth -= 1;
            }
            '\u{2066}' | '\u{2067}' | '\u{2068}' => {
                isolate_depth = isolate_depth.saturating_add(1);
            }
            '\u{2069}' => {
                if isolate_depth == 0 {
                    return Err(UnicodeSecurityError::UnbalancedBidiControls {
                        reason: "unexpected PDI (U+2069) without matching isolate",
                    });
                }
                isolate_depth -= 1;
            }
            _ => {}
        }
    }
    if embed_depth != 0 {
        return Err(UnicodeSecurityError::UnbalancedBidiControls {
            reason: "unclosed Bidi embedding or override (missing U+202C PDF)",
        });
    }
    if isolate_depth != 0 {
        return Err(UnicodeSecurityError::UnbalancedBidiControls {
            reason: "unclosed Bidi isolate (missing U+2069 PDI)",
        });
    }
    Ok(())
}

#[must_use]
const fn bidi_control_name(ch: char) -> Option<&'static str> {
    match ch {
        '\u{061C}' => Some("ALM"),
        '\u{200E}' => Some("LRM"),
        '\u{200F}' => Some("RLM"),
        '\u{202A}' => Some("LRE"),
        '\u{202B}' => Some("RLE"),
        '\u{202C}' => Some("PDF"),
        '\u{202D}' => Some("LRO"),
        '\u{202E}' => Some("RLO"),
        '\u{2066}' => Some("LRI"),
        '\u{2067}' => Some("RLI"),
        '\u{2068}' => Some("FSI"),
        '\u{2069}' => Some("PDI"),
        _ => None,
    }
}

/// Classifies the primary UTS #39 script family of `ch`.
#[must_use]
pub const fn classify_script(ch: char) -> ScriptKind {
    let cp = ch as u32;
    if is_gcb_extend(cp) && !(cp >= 0x1F3FB && cp <= 0x1F3FF) {
        return ScriptKind::Inherited;
    }
    match cp {
        0x0041..=0x005A
        | 0x0061..=0x007A
        | 0x00AA
        | 0x00BA
        | 0x00C0..=0x00D6
        | 0x00D8..=0x00F6
        | 0x00F8..=0x02B8
        | 0x1E00..=0x1EFF
        | 0x2C60..=0x2C7F
        | 0xA720..=0xA7FF => ScriptKind::Latin,
        0x0370..=0x03FF | 0x1F00..=0x1FFF => ScriptKind::Greek,
        0x0400..=0x052F | 0x2DE0..=0x2DFF | 0xA640..=0xA69F => ScriptKind::Cyrillic,
        0x0590..=0x05FF | 0xFB1D..=0xFB4F => ScriptKind::Hebrew,
        0x0600..=0x06FF | 0x0750..=0x077F | 0x08A0..=0x08FF => ScriptKind::Arabic,
        0x3040..=0x309F => ScriptKind::Hiragana,
        0x30A0..=0x30FF | 0x31F0..=0x31FF | 0xFF66..=0xFF9F => ScriptKind::Katakana,
        0x1100..=0x11FF | 0x3130..=0x318F | 0xAC00..=0xD7AF => ScriptKind::Hangul,
        0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF => ScriptKind::Han,
        0x0000..=0x0040 | 0x005B..=0x0060 | 0x007B..=0x00A9 | 0x00AB..=0x00B9 | 0x2000..=0x27FF => {
            ScriptKind::Common
        }
        _ => ScriptKind::Other,
    }
}

/// Checks `input` for mixed-script spoofing under `policy`.
///
/// Returns the set of explicit scripts present on success.
pub fn check_mixed_script(
    input: &str,
    policy: ScriptPolicy,
) -> Result<BTreeSet<ScriptKind>, UnicodeSecurityError> {
    let mut scripts = BTreeSet::new();
    for ch in input.chars() {
        let script = classify_script(ch);
        if !matches!(script, ScriptKind::Common | ScriptKind::Inherited) {
            scripts.insert(script);
        }
    }
    if scripts.len() <= 1 {
        return Ok(scripts);
    }
    if matches!(policy, ScriptPolicy::AllowEastAsianCoherent) {
        let japanese = scripts.iter().all(|s| {
            matches!(
                s,
                ScriptKind::Han | ScriptKind::Hiragana | ScriptKind::Katakana
            )
        });
        let korean = scripts
            .iter()
            .all(|s| matches!(s, ScriptKind::Han | ScriptKind::Hangul));
        if japanese || korean {
            return Ok(scripts);
        }
    }
    Err(UnicodeSecurityError::MixedScript { scripts })
}

/// Checks `input` for invisible / zero-width spoofing characters (`U+200B..=U+200D`, `U+2060`, `U+FEFF`, `U+00AD`).
pub fn check_no_invisible_chars(input: &str) -> Result<(), UnicodeSecurityError> {
    for (byte_offset, ch) in input.char_indices() {
        if is_invisible_spoof_char(ch) {
            return Err(UnicodeSecurityError::InvisibleCharacter {
                code_point: ch as u32,
                byte_offset,
            });
        }
    }
    Ok(())
}

#[must_use]
const fn is_invisible_spoof_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{00AD}'
            | '\u{034F}'
            | '\u{061C}'
            | '\u{180E}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{206F}'
            | '\u{FEFF}'
    )
}

/// Computes a deterministic UTS #39 confusable skeleton string.
///
/// Decomposes via NFD, drops invisible format characters and combining marks,
/// maps common cross-script homoglyphs (Cyrillic, Greek, Fullwidth, Mathematical
/// alphanumeric, typographic punctuation) to canonical prototypes, and re-normalizes.
#[must_use]
pub fn confusable_skeleton(input: &str) -> String {
    let mut mapped = String::with_capacity(input.len());
    for ch in input.nfd() {
        if is_invisible_spoof_char(ch) || is_gcb_extend(ch as u32) {
            continue;
        }
        if let Some(proto) = map_confusable_str(ch) {
            mapped.push_str(proto);
        } else if ('\u{FF01}'..='\u{FF5E}').contains(&ch) {
            if let Some(ascii) = char::from_u32((ch as u32) - 0xFEE0) {
                mapped.push(ascii);
            }
        } else {
            mapped.push(ch);
        }
    }
    mapped.nfc().collect()
}

/// Returns `true` iff `lhs` and `rhs` map to the exact same UTS #39 confusable skeleton.
#[must_use]
pub fn are_confusable(lhs: &str, rhs: &str) -> bool {
    confusable_skeleton(lhs) == confusable_skeleton(rhs)
}

/// Performs combined identifier safety validation:
/// 1. Bidi Trojan-Source control rejection
/// 2. Invisible character rejection
/// 3. Mixed-script check under `policy`
/// 4. UAX #15 NFC canonicalization
pub fn sanitize_identifier(
    input: &str,
    policy: ScriptPolicy,
) -> Result<String, UnicodeSecurityError> {
    check_bidi_trojan_source(input)?;
    check_no_invisible_chars(input)?;
    let nfc = to_nfc(input);
    let _scripts = check_mixed_script(&nfc, policy)?;
    Ok(nfc)
}

#[must_use]
const fn map_confusable_str(ch: char) -> Option<&'static str> {
    if let Some(mapped) = map_cyrillic_greek_confusable(ch) {
        return Some(mapped);
    }
    map_symbol_math_confusable(ch)
}

#[must_use]
const fn map_cyrillic_greek_confusable(ch: char) -> Option<&'static str> {
    match ch {
        // Cyrillic -> Latin prototypes
        '\u{0410}' => Some("A"), // А
        '\u{0412}' => Some("B"), // В
        '\u{0421}' => Some("C"), // С
        '\u{0415}' => Some("E"), // Е
        '\u{041D}' => Some("H"), // Н
        '\u{0406}' => Some("I"), // І
        '\u{0408}' => Some("J"), // Ј
        '\u{041A}' => Some("K"), // К
        '\u{041C}' => Some("M"), // М
        '\u{041E}' => Some("O"), // О
        '\u{0420}' => Some("P"), // Р
        '\u{0405}' => Some("S"), // Ѕ
        '\u{0422}' => Some("T"), // Т
        '\u{0425}' => Some("X"), // Х
        '\u{0430}' => Some("a"), // а
        '\u{0435}' => Some("e"), // е
        '\u{0456}' => Some("i"), // і
        '\u{0458}' => Some("j"), // ј
        '\u{043E}' => Some("o"), // о
        '\u{0440}' => Some("p"), // р
        '\u{0441}' => Some("c"), // с
        '\u{0455}' => Some("s"), // ѕ
        '\u{0443}' => Some("y"), // у
        '\u{0445}' => Some("x"), // х
        '\u{04BB}' => Some("h"), // һ
        '\u{0501}' => Some("d"), // ԁ
        // Greek -> Latin prototypes
        '\u{0391}' => Some("A"), // Α
        '\u{0392}' => Some("B"), // Β
        '\u{0395}' => Some("E"), // Ε
        '\u{0396}' => Some("Z"), // Ζ
        '\u{0397}' => Some("H"), // Η
        '\u{0399}' => Some("I"), // Ι
        '\u{039A}' => Some("K"), // Κ
        '\u{039C}' => Some("M"), // Μ
        '\u{039D}' => Some("N"), // Ν
        '\u{039F}' => Some("O"), // Ο
        '\u{03A1}' => Some("P"), // Ρ
        '\u{03A4}' => Some("T"), // Τ
        '\u{03A5}' => Some("Y"), // Υ
        '\u{03A7}' => Some("X"), // Χ
        '\u{03B1}' => Some("a"), // α
        '\u{03B9}' => Some("i"), // ι
        '\u{03BF}' => Some("o"), // ο
        '\u{03C1}' => Some("p"), // ρ
        '\u{03C5}' => Some("u"), // υ
        '\u{03C7}' => Some("x"), // χ
        _ => None,
    }
}

#[must_use]
const fn map_symbol_math_confusable(ch: char) -> Option<&'static str> {
    match ch {
        // Typographic spaces, hyphens, quotes, slashes
        '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}' => Some(" "),
        '\u{2010}'..='\u{2015}' | '\u{2212}' => Some("-"),
        '\u{2018}' | '\u{2019}' | '\u{201B}' | '\u{2032}' => Some("'"),
        '\u{201C}' | '\u{201D}' | '\u{201F}' | '\u{2033}' => Some("\""),
        '\u{2044}' | '\u{2215}' => Some("/"),
        // Visual lookalike symbols
        '\u{0131}' => Some("i"), // Latin small dotless i
        '\u{2113}' => Some("l"), // Script small l
        '\u{212A}' => Some("K"), // Kelvin sign
        '\u{212B}' => Some("A"), // Angstrom sign (NFD base A)
        '\u{2160}' => Some("I"), // Roman numeral I
        '\u{2170}' => Some("i"), // Small roman numeral i
        // Mathematical bold uppercase A..Z (U+1D400..=U+1D419)
        '\u{1D400}'..='\u{1D419}' => {
            let offset = (ch as u32) - 0x1D400;
            Some(ascii_upper_from_index(offset))
        }
        // Mathematical bold lowercase a..z (U+1D41A..=U+1D433)
        '\u{1D41A}'..='\u{1D433}' => {
            let offset = (ch as u32) - 0x1D41A;
            Some(ascii_lower_from_index(offset))
        }
        // Mathematical sans-serif uppercase A..Z (U+1D5A0..=U+1D5B9)
        '\u{1D5A0}'..='\u{1D5B9}' => {
            let offset = (ch as u32) - 0x1D5A0;
            Some(ascii_upper_from_index(offset))
        }
        // Mathematical sans-serif lowercase a..z (U+1D5BA..=U+1D5D3)
        '\u{1D5BA}'..='\u{1D5D3}' => {
            let offset = (ch as u32) - 0x1D5BA;
            Some(ascii_lower_from_index(offset))
        }
        _ => None,
    }
}

#[must_use]
const fn ascii_upper_from_index(idx: u32) -> &'static str {
    match idx {
        0 => "A",
        1 => "B",
        2 => "C",
        3 => "D",
        4 => "E",
        5 => "F",
        6 => "G",
        7 => "H",
        8 => "I",
        9 => "J",
        10 => "K",
        11 => "L",
        12 => "M",
        13 => "N",
        14 => "O",
        15 => "P",
        16 => "Q",
        17 => "R",
        18 => "S",
        19 => "T",
        20 => "U",
        21 => "V",
        22 => "W",
        23 => "X",
        24 => "Y",
        25 => "Z",
        _ => "?",
    }
}

#[must_use]
const fn ascii_lower_from_index(idx: u32) -> &'static str {
    match idx {
        0 => "a",
        1 => "b",
        2 => "c",
        3 => "d",
        4 => "e",
        5 => "f",
        6 => "g",
        7 => "h",
        8 => "i",
        9 => "j",
        10 => "k",
        11 => "l",
        12 => "m",
        13 => "n",
        14 => "o",
        15 => "p",
        16 => "q",
        17 => "r",
        18 => "s",
        19 => "t",
        20 => "u",
        21 => "v",
        22 => "w",
        23 => "x",
        24 => "y",
        25 => "z",
        _ => "?",
    }
}

#[cfg(test)]
mod unicode_standards_tests {
    use super::*;

    #[test]
    fn uax15_nfc_normalization_and_validation() {
        let decomposed = "Cafe\u{0301}";
        assert!(!is_nfc(decomposed));
        assert_eq!(
            require_nfc(decomposed).unwrap_err().diagnostic_code(),
            ERR_UNICODE_NON_NFC
        );
        let normalized = to_nfc(decomposed);
        assert_eq!(normalized, "Caf\u{00E9}");
        assert!(is_nfc(&normalized));
        assert!(require_nfc(&normalized).is_ok());
    }

    #[test]
    fn uax29_grapheme_cluster_boundaries() {
        assert_eq!(grapheme_count(""), 0);
        assert_eq!(
            grapheme_clusters("e\u{0301}a\r\nb"),
            vec!["e\u{0301}", "a", "\r\n", "b"]
        );
        // Regional indicator flag pairs: 2 flags = 2 clusters
        assert_eq!(
            grapheme_clusters("\u{1F1FA}\u{1F1F8}\u{1F1E9}\u{1F1EA}"),
            vec!["\u{1F1FA}\u{1F1F8}", "\u{1F1E9}\u{1F1EA}"]
        );
        // Hangul Jamo L + V + T forms one grapheme
        assert_eq!(grapheme_count("\u{1100}\u{1161}\u{11A8}"), 1);
        // ZWJ emoji sequence forms one grapheme
        assert_eq!(
            grapheme_count("\u{1F468}\u{200D}\u{1F469}\u{200D}\u{1F467}"),
            1
        );
    }

    #[test]
    fn uts39_bidi_mixed_script_and_confusable_guards() {
        // Trojan-Source Bidi override rejected
        let trojan = "if access == \"user\u{202E}nimda\"";
        let bidi_err = check_bidi_trojan_source(trojan).unwrap_err();
        assert_eq!(bidi_err.diagnostic_code(), ERR_UNICODE_BIDI_SPOOF);

        // Balanced Bidi isolate accepted vs unbalanced rejected
        assert!(validate_balanced_bidi_controls("\u{2066}abc\u{2069}").is_ok());
        assert!(validate_balanced_bidi_controls("\u{2066}abc").is_err());

        // Mixed Latin + Cyrillic rejected
        let spoof = "p\u{0430}ypal";
        let mixed_err = check_mixed_script(spoof, ScriptPolicy::StrictSingleScript).unwrap_err();
        assert_eq!(mixed_err.diagnostic_code(), ERR_UNICODE_MIXED_SCRIPT);
        assert!(are_confusable(spoof, "paypal"));

        // Fullwidth & mathematical confusables collapse to ASCII skeleton
        assert!(are_confusable(
            "\u{FF41}\u{FF44}\u{FF4D}\u{FF49}\u{FF4E}",
            "admin"
        ));
        assert!(are_confusable("\u{1D41A}\u{1D41B}\u{1D41C}", "abc"));

        // Invisible character rejected by sanitize_identifier
        let inv_err =
            sanitize_identifier("pay\u{200B}pal", ScriptPolicy::StrictSingleScript).unwrap_err();
        assert_eq!(inv_err.diagnostic_code(), ERR_UNICODE_INVISIBLE_CHAR);

        // Clean decomposed Latin identifier passes and normalizes to NFC
        assert_eq!(
            sanitize_identifier("re\u{0301}sume\u{0301}", ScriptPolicy::StrictSingleScript),
            Ok("r\u{00E9}sum\u{00E9}".to_owned())
        );
    }
}
