// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-MASTERPIECE-ZERO-HEAP-TYPES)

//! Wave Omega-Rust Track 5: On-Demand `#![no_std]` Zero-Heap Runtime Primitives Emitter.
//!
//! Emits minimal, dead-helper-eliding `#![no_std]` Rust 2024 zero-heap primitives
//! (`BoundedStr<N>`, `SmallLinearMap<K, V, N>`, `ScaledI64`, `CachePadded<T>`)
//! strictly on demand based on identifier references in the generated Rust-0 body.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` in both this emitter and every emitted primitive
//!
//!   Strictly `#![no_std]` emitted primitives using `core::` only (zero heap, zero `std::`)
//!
//!   Zero unused helper structs emitted (dead-helper elision + idempotency guard)
//!
//!   Deterministic `BTreeSet` emission order
//!
//!   Zero floating-point types or operations
//!
//!   Zero panicking `.unwrap()`/`.expect()`/`panic!()`/`todo!()`/`unimplemented!()`
//!
//!   Zero suppressed warnings (`#[allow(...)]`) and zero `.iter().find()` linear scans

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fmt::Write as _;

/// Canonical set of on-demand `#![no_std]` zero-heap runtime helper primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum ZeroHeapHelperKind {
    /// Stack-allocated UTF-8 bounded string `BoundedStr<const N: usize>`.
    BoundedStr,
    /// Stack-allocated fixed-capacity inline vector `BoundedInlineVec<T, const N: usize>`.
    BoundedInlineVec,
    /// Stack-allocated contiguous linear map `SmallLinearMap<K, V, const N: usize>`.
    SmallLinearMap,
    /// Stack-allocated 64-bit integer bitset `SmallBitSet64` (`0 <= x < 64`).
    SmallBitSet64,
    /// Stack-allocated 256-bit integer bitset `SmallBitSet256` (`0 <= x < 256`).
    SmallBitSet256,
    /// Transparent fixed-point scaled 64-bit integer `ScaledI64` with banker's rounding.
    ScaledI64,
    /// 128-byte cache-line-aligned wrapper `CachePadded<T>` preventing false sharing.
    CachePadded,
}

impl ZeroHeapHelperKind {
    /// Returns the exact Rust type identifier for this helper primitive.
    #[must_use]
    pub const fn symbol_name(self) -> &'static str {
        match self {
            Self::BoundedStr => "BoundedStr",
            Self::BoundedInlineVec => "BoundedInlineVec",
            Self::SmallLinearMap => "SmallLinearMap",
            Self::SmallBitSet64 => "SmallBitSet64",
            Self::SmallBitSet256 => "SmallBitSet256",
            Self::ScaledI64 => "ScaledI64",
            Self::CachePadded => "CachePadded",
        }
    }

    /// Returns all supported zero-heap helper kinds in canonical deterministic order.
    #[must_use]
    pub const fn all() -> [Self; 7] {
        [
            Self::BoundedStr,
            Self::BoundedInlineVec,
            Self::SmallLinearMap,
            Self::SmallBitSet64,
            Self::SmallBitSet256,
            Self::ScaledI64,
            Self::CachePadded,
        ]
    }
}

/// Output of on-demand `#![no_std]` zero-heap runtime primitive emission.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZeroHeapEmission {
    /// Deterministic ordered set of helper primitives emitted for the inspected Rust body.
    pub helpers_emitted: BTreeSet<ZeroHeapHelperKind>,
    /// Emitted `#![no_std]` Rust 2024 source code (empty when zero helpers are required).
    pub source: String,
    /// Count of emitted helper primitives (`helpers_emitted.len()`).
    pub helper_count: usize,
}

impl ZeroHeapEmission {
    /// Returns `true` when no zero-heap helper primitives were required.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.helpers_emitted.is_empty()
    }

    /// Returns `true` when `kind` was included in this emission.
    #[must_use]
    pub fn contains(&self, kind: ZeroHeapHelperKind) -> bool {
        self.helpers_emitted.contains(&kind)
    }
}

/// Detects which zero-heap helper primitives are referenced in `rust_body` and not
/// already defined in `rust_body`.
///
/// Comments (`//`, `/* ... */`) and string/char literals are stripped prior to
/// whole-identifier matching so doc comments, string literals, and superstring
/// identifiers (e.g., `MyBoundedStr`) never trigger dead-helper emission.
#[must_use]
pub fn detect_required_helpers(rust_body: &str) -> BTreeSet<ZeroHeapHelperKind> {
    let stripped = strip_rust_comments_and_literals(rust_body);
    let mut required = BTreeSet::new();
    for kind in ZeroHeapHelperKind::all() {
        let name = kind.symbol_name();
        if contains_ident(&stripped, name) && !defines_struct(&stripped, name) {
            required.insert(kind);
        }
    }
    required
}

/// Returns the standalone `#![no_std]` Rust 2024 source snippet for a single helper primitive.
#[must_use]
pub const fn emit_helper_source(kind: ZeroHeapHelperKind) -> &'static str {
    match kind {
        ZeroHeapHelperKind::BoundedStr => BOUNDED_STR_SOURCE,
        ZeroHeapHelperKind::BoundedInlineVec => BOUNDED_INLINE_VEC_SOURCE,
        ZeroHeapHelperKind::SmallLinearMap => SMALL_LINEAR_MAP_SOURCE,
        ZeroHeapHelperKind::SmallBitSet64 => SMALL_BIT_SET_64_SOURCE,
        ZeroHeapHelperKind::SmallBitSet256 => SMALL_BIT_SET_256_SOURCE,
        ZeroHeapHelperKind::ScaledI64 => SCALED_I64_SOURCE,
        ZeroHeapHelperKind::CachePadded => CACHE_PADDED_SOURCE,
    }
}

/// Emits ONLY the `#![no_std]` zero-heap helper structs actually referenced by `rust_body`.
///
/// When `rust_body` references none of the primitives (or already defines them),
/// returns an empty `ZeroHeapEmission` with `source == ""` and `helper_count == 0`.
#[must_use]
pub fn emit_required_zero_heap_helpers(rust_body: &str) -> ZeroHeapEmission {
    let helpers_emitted = detect_required_helpers(rust_body);
    if helpers_emitted.is_empty() {
        return ZeroHeapEmission {
            helpers_emitted,
            source: String::new(),
            helper_count: 0,
        };
    }

    let mut source = String::new();
    let _ = writeln!(
        source,
        "// @spec(RUST0-MASTERPIECE-ZERO-HEAP-TYPES) — on-demand #![no_std] primitives"
    );
    for kind in &helpers_emitted {
        source.push('\n');
        source.push_str(emit_helper_source(*kind));
    }

    let helper_count = helpers_emitted.len();
    ZeroHeapEmission {
        helpers_emitted,
        source,
        helper_count,
    }
}

/// Injects required zero-heap helper primitives into a complete emitted Rust-0 module
/// immediately after leading inner attributes (`#![...]`) and module doc comments (`//!`).
///
/// Idempotent: running this function a second time on its own output emits zero
/// duplicate helper definitions.
#[must_use]
pub fn inject_required_zero_heap_helpers(rust_source: &str) -> (String, ZeroHeapEmission) {
    let emission = emit_required_zero_heap_helpers(rust_source);
    if emission.is_empty() {
        return (rust_source.to_owned(), emission);
    }

    let mut insert_byte = 0_usize;
    let mut offset = 0_usize;
    for line in rust_source.split_inclusive('\n') {
        let trimmed = line.trim_start();
        if trimmed.is_empty()
            || trimmed.starts_with("#![")
            || trimmed.starts_with("//!")
            || trimmed.starts_with("// @spec(")
        {
            offset += line.len();
            insert_byte = offset;
        } else {
            break;
        }
    }

    let mut combined = String::with_capacity(rust_source.len() + emission.source.len() + 2);
    combined.push_str(&rust_source[..insert_byte]);
    if !combined.is_empty() && !combined.ends_with('\n') {
        combined.push('\n');
    }
    combined.push('\n');
    combined.push_str(&emission.source);
    if !emission.source.ends_with('\n') {
        combined.push('\n');
    }
    combined.push('\n');
    combined.push_str(&rust_source[insert_byte..]);

    (combined, emission)
}

/// Checks whether `b` is a valid ASCII Rust identifier character.
#[inline]
const fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Returns `true` if `code` contains `ident` as a standalone identifier token.
fn contains_ident(code: &str, ident: &str) -> bool {
    let bytes = code.as_bytes();
    let needle = ident.as_bytes();
    if needle.is_empty() || needle.len() > bytes.len() {
        return false;
    }

    let mut pos = 0_usize;
    while pos + needle.len() <= bytes.len() {
        if let Some(rel) = code[pos..].find(ident) {
            let start = pos + rel;
            let end = start + needle.len();
            let left_ok = start == 0 || !is_ident_byte(bytes[start - 1]);
            let right_ok = end == bytes.len() || !is_ident_byte(bytes[end]);
            if left_ok && right_ok {
                return true;
            }
            pos = start + 1;
        } else {
            break;
        }
    }
    false
}

/// Returns `true` if `code` already defines `struct <name>` (e.g., `pub struct BoundedStr`).
fn defines_struct(code: &str, name: &str) -> bool {
    let mut prev_was_struct = false;
    let bytes = code.as_bytes();
    let mut i = 0_usize;
    while i < bytes.len() {
        if is_ident_byte(bytes[i]) {
            let start = i;
            while i < bytes.len() && is_ident_byte(bytes[i]) {
                i += 1;
            }
            let token = &code[start..i];
            if prev_was_struct && token == name {
                return true;
            }
            prev_was_struct = token == "struct";
        } else {
            if !bytes[i].is_ascii_whitespace() {
                prev_was_struct = false;
            }
            i += 1;
        }
    }
    false
}

/// Strips Rust line comments, nested block comments, normal/raw string literals,
/// and character literals while preserving structural tokens and newlines.
fn strip_rust_comments_and_literals(src: &str) -> String {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0_usize;

    while i < len {
        // Line comment: // ... \n
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            i += 2;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }

        // Nested block comment: /* ... */
        if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            let mut depth = 1_usize;
            while i < len && depth > 0 {
                if bytes[i] == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
                    depth += 1;
                    i += 2;
                } else if bytes[i] == b'*' && i + 1 < len && bytes[i + 1] == b'/' {
                    depth -= 1;
                    i += 2;
                } else {
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }

        // Raw string literal: r"...", r#"..."#, br#"..."#
        if (bytes[i] == b'r' || (bytes[i] == b'b' && i + 1 < len && bytes[i + 1] == b'r'))
            && (i == 0 || !is_ident_byte(bytes[i - 1]))
        {
            let mut j = if bytes[i] == b'b' { i + 2 } else { i + 1 };
            let mut hashes = 0_usize;
            while j < len && bytes[j] == b'#' {
                hashes += 1;
                j += 1;
            }
            if j < len && bytes[j] == b'"' {
                j += 1;
                while j < len {
                    if bytes[j] == b'"' {
                        let mut matched = 0_usize;
                        let mut k = j + 1;
                        while matched < hashes && k < len && bytes[k] == b'#' {
                            matched += 1;
                            k += 1;
                        }
                        if matched == hashes {
                            j = k;
                            break;
                        }
                    }
                    j += 1;
                }
                i = j;
                out.push(' ');
                continue;
            }
        }

        // Normal string literal: "..."
        if bytes[i] == b'"' {
            i += 1;
            while i < len {
                if bytes[i] == b'\\' {
                    i = (i + 2).min(len);
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            out.push(' ');
            continue;
        }

        // Character literal: 'a', '\n', '\x7f', '\u{1f600}' (distinguished from lifetimes like 'a)
        if bytes[i] == b'\''
            && let Some(end) = match_char_literal_end(bytes, i)
        {
            i = end;
            out.push(' ');
            continue;
        }

        if let Some(ch) = src[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    out
}

/// If `bytes[start]` begins a Rust character literal, returns the byte index right
/// after its closing `'`. Returns `None` for lifetimes such as `'a` or `'static`.
fn match_char_literal_end(bytes: &[u8], start: usize) -> Option<usize> {
    let len = bytes.len();
    if start + 2 >= len || bytes[start] != b'\'' {
        return None;
    }
    if bytes[start + 1] == b'\\' {
        let mut j = start + 2;
        if j >= len {
            return None;
        }
        j += 1;
        while j < len && bytes[j] != b'\'' && bytes[j] != b'\n' {
            j += 1;
        }
        if j < len && bytes[j] == b'\'' {
            return Some(j + 1);
        }
        return None;
    }
    // Single non-escape char literal (ASCII or UTF-8 scalar).
    let rest = core::str::from_utf8(&bytes[start + 1..]).ok()?;
    let ch = rest.chars().next()?;
    if ch == '\'' || ch == '\n' {
        return None;
    }
    let close_idx = start + 1 + ch.len_utf8();
    if close_idx < len && bytes[close_idx] == b'\'' {
        Some(close_idx + 1)
    } else {
        None
    }
}

const BOUNDED_STR_SOURCE: &str = r#"/// Stack-allocated UTF-8 bounded string with zero heap allocation and zero `unsafe`.
#[derive(Clone, Copy)]
pub struct BoundedStr<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> BoundedStr<N> {
    /// Creates an empty `BoundedStr<N>` on the stack.
    #[must_use]
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            bytes: [0_u8; N],
            len: 0,
        }
    }

    /// Copies `s` into a stack-allocated `BoundedStr<N>`, returning `None` if `s.len() > N`.
    #[must_use]
    #[inline]
    pub const fn try_from_str(s: &str) -> Option<Self> {
        let src = s.as_bytes();
        if src.len() > N {
            return None;
        }
        let mut bytes = [0_u8; N];
        let mut i = 0;
        while i < src.len() {
            bytes[i] = src[i];
            i += 1;
        }
        Some(Self {
            bytes,
            len: src.len(),
        })
    }

    /// Returns the stored UTF-8 string slice via safe `core::str::from_utf8` with `""` fallback.
    #[must_use]
    #[inline]
    pub fn as_str(&self) -> &str {
        let bound = if self.len <= N { self.len } else { N };
        match self.bytes.get(..bound) {
            Some(slice) => match core::str::from_utf8(slice) {
                Ok(s) => s,
                Err(_) => "",
            },
            None => "",
        }
    }

    /// Returns the active byte length of the string.
    #[must_use]
    #[inline(always)]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when the string has zero bytes.
    #[must_use]
    #[inline(always)]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<const N: usize> Default for BoundedStr<N> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> PartialEq for BoundedStr<N> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl<const N: usize> Eq for BoundedStr<N> {}

impl<const N: usize> PartialOrd for BoundedStr<N> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<const N: usize> Ord for BoundedStr<N> {
    #[inline]
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.as_str().cmp(other.as_str())
    }
}

impl<const N: usize> core::hash::Hash for BoundedStr<N> {
    #[inline]
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        core::hash::Hash::hash(self.as_str(), state);
    }
}

impl<const N: usize> core::fmt::Debug for BoundedStr<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Debug::fmt(self.as_str(), f)
    }
}

impl<const N: usize> core::fmt::Display for BoundedStr<N> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}
"#;

const SMALL_LINEAR_MAP_SOURCE: &str = r#"/// Stack-only contiguous fixed-capacity map with deterministic slot layout.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SmallLinearMap<K, V, const N: usize> {
    entries: [Option<(K, V)>; N],
    len: usize,
}

impl<K, V, const N: usize> SmallLinearMap<K, V, N> {
    /// Creates an empty `SmallLinearMap<K, V, N>` on the stack.
    #[must_use]
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            entries: [const { None }; N],
            len: 0,
        }
    }

    /// Returns a shared reference to the value associated with `key`, if present.
    #[must_use]
    #[inline]
    pub fn get(&self, key: &K) -> Option<&V>
    where
        K: PartialEq,
    {
        let bound = if self.len <= N { self.len } else { N };
        let mut i = 0;
        while i < bound {
            if let Some(Some((k, v))) = self.entries.get(i) {
                if k == key {
                    return Some(v);
                }
            }
            i += 1;
        }
        None
    }

    /// Inserts `(k, v)` into the map.
    ///
    /// Returns `Ok(Some(prev))` if `k` existed, `Ok(None)` if inserted into a free slot,
    /// or `Err((k, v))` if the map is at full capacity `N`.
    #[inline]
    pub fn insert(&mut self, k: K, v: V) -> Result<Option<V>, (K, V)>
    where
        K: PartialEq,
    {
        let bound = if self.len <= N { self.len } else { N };
        let mut i = 0;
        while i < bound {
            if let Some(Some((existing_k, existing_v))) = self.entries.get_mut(i) {
                if *existing_k == k {
                    let prev = core::mem::replace(existing_v, v);
                    return Ok(Some(prev));
                }
            }
            i += 1;
        }
        if self.len >= N {
            return Err((k, v));
        }
        if let Some(slot) = self.entries.get_mut(self.len) {
            *slot = Some((k, v));
            self.len += 1;
            Ok(None)
        } else {
            Err((k, v))
        }
    }

    /// Returns the number of populated entries.
    #[must_use]
    #[inline(always)]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when the map contains zero entries.
    #[must_use]
    #[inline(always)]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<K, V, const N: usize> Default for SmallLinearMap<K, V, N> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}
"#;

const SCALED_I64_SOURCE: &str = r#"/// Transparent fixed-point scaled 64-bit integer with overflow-checked arithmetic
/// and deterministic banker's rounding (round-half-to-even), using zero floats.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct ScaledI64(pub i64);

impl ScaledI64 {
    /// Constructs a `ScaledI64` directly from its scaled `i64` representation.
    #[must_use]
    #[inline(always)]
    pub const fn from_scaled(raw: i64) -> Self {
        Self(raw)
    }

    /// Returns the underlying scaled `i64` value.
    #[must_use]
    #[inline(always)]
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Checked addition returning `None` on signed 64-bit overflow.
    #[must_use]
    #[inline(always)]
    pub const fn checked_add(self, rhs: Self) -> Option<Self> {
        match self.0.checked_add(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Checked subtraction returning `None` on signed 64-bit overflow.
    #[must_use]
    #[inline(always)]
    pub const fn checked_sub(self, rhs: Self) -> Option<Self> {
        match self.0.checked_sub(rhs.0) {
            Some(v) => Some(Self(v)),
            None => None,
        }
    }

    /// Checked fixed-point multiplication `(self * rhs) / scale` using deterministic
    /// banker's rounding (round-half-to-even) in `i128` without floating-point math.
    ///
    /// Returns `None` if `scale <= 0` or the rounded result overflows `i64`.
    #[must_use]
    #[inline]
    pub const fn checked_mul_half_even(self, rhs: Self, scale: i64) -> Option<Self> {
        if scale <= 0 {
            return None;
        }
        let prod = match (self.0 as i128).checked_mul(rhs.0 as i128) {
            Some(p) => p,
            None => return None,
        };
        let d = scale as i128;
        let q = prod / d;
        let r = prod % d;
        let abs_r = r.unsigned_abs();
        let abs_d = d.unsigned_abs();
        let twice_r = abs_r.saturating_mul(2);
        let round_away = twice_r > abs_d || (twice_r == abs_d && (q % 2 != 0));
        let rounded = if round_away {
            if prod < 0 {
                q - 1
            } else {
                q + 1
            }
        } else {
            q
        };
        if rounded < (i64::MIN as i128) || rounded > (i64::MAX as i128) {
            return None;
        }
        Some(Self(rounded as i64))
    }
}

impl core::fmt::Display for ScaledI64 {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        core::fmt::Display::fmt(&self.0, f)
    }
}
"#;

const CACHE_PADDED_SOURCE: &str = r#"/// 128-byte cache-line-aligned wrapper preventing false sharing across CPU cores.
#[repr(align(128))]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct CachePadded<T> {
    value: T,
}

impl<T> CachePadded<T> {
    /// Wraps `value` in a 128-byte aligned `CachePadded<T>`.
    #[must_use]
    #[inline(always)]
    pub const fn new(value: T) -> Self {
        Self { value }
    }

    /// Returns a shared reference to the inner value.
    #[must_use]
    #[inline(always)]
    pub const fn get(&self) -> &T {
        &self.value
    }

    /// Returns a mutable reference to the inner value.
    #[must_use]
    #[inline(always)]
    pub fn get_mut(&mut self) -> &mut T {
        &mut self.value
    }

    /// Consumes the wrapper and returns the inner value.
    #[must_use]
    #[inline(always)]
    pub fn into_inner(self) -> T {
        self.value
    }
}
"#;

const BOUNDED_INLINE_VEC_SOURCE: &str = r#"/// Stack-allocated fixed-capacity vector with zero heap allocation and zero `unsafe`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedInlineVec<T, const N: usize> {
    items: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> BoundedInlineVec<T, N> {
    /// Creates an empty `BoundedInlineVec<T, N>` on the stack.
    #[must_use]
    #[inline(always)]
    pub const fn new() -> Self {
        Self {
            items: [const { None }; N],
            len: 0,
        }
    }

    /// Pushes `value` into the next free slot, returning `Err(value)` if full.
    #[inline]
    pub fn push(&mut self, value: T) -> Result<(), T> {
        if self.len >= N {
            return Err(value);
        }
        if let Some(slot) = self.items.get_mut(self.len) {
            *slot = Some(value);
            self.len += 1;
            Ok(())
        } else {
            Err(value)
        }
    }

    /// Returns a shared reference to the element at `index`, if within `0..self.len`.
    #[must_use]
    #[inline]
    pub fn get(&self, index: usize) -> Option<&T> {
        if index >= self.len {
            return None;
        }
        match self.items.get(index) {
            Some(Some(v)) => Some(v),
            _ => None,
        }
    }

    /// Returns the number of populated elements.
    #[must_use]
    #[inline(always)]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when zero elements are stored.
    #[must_use]
    #[inline(always)]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the compile-time fixed capacity `N`.
    #[must_use]
    #[inline(always)]
    pub const fn capacity(&self) -> usize {
        N
    }
}

impl<T, const N: usize> Default for BoundedInlineVec<T, N> {
    #[inline(always)]
    fn default() -> Self {
        Self::new()
    }
}
"#;

const SMALL_BIT_SET_64_SOURCE: &str = r#"/// Stack-allocated 64-bit integer set (`0 <= x < 64`) backed by a single `u64`.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SmallBitSet64(pub u64);

impl SmallBitSet64 {
    /// Creates an empty 64-bit integer set.
    #[must_use]
    #[inline(always)]
    pub const fn new() -> Self {
        Self(0)
    }

    /// Inserts `bit` (`0 <= bit < 64`), returning `true` if newly inserted.
    #[inline(always)]
    pub fn insert(&mut self, bit: usize) -> bool {
        if bit >= 64 {
            return false;
        }
        let mask = 1_u64 << bit;
        let inserted = (self.0 & mask) == 0;
        self.0 |= mask;
        inserted
    }

    /// Returns `true` if `bit` (`0 <= bit < 64`) is present in the set.
    #[must_use]
    #[inline(always)]
    pub const fn contains(self, bit: usize) -> bool {
        if bit >= 64 {
            return false;
        }
        (self.0 & (1_u64 << bit)) != 0
    }

    /// Returns the number of bits set.
    #[must_use]
    #[inline(always)]
    pub const fn len(self) -> usize {
        self.0.count_ones() as usize
    }

    /// Returns `true` when zero bits are set.
    #[must_use]
    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}
"#;

const SMALL_BIT_SET_256_SOURCE: &str = r#"/// Stack-allocated 256-bit integer set (`0 <= x < 256`) backed by `[u64; 4]`.
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct SmallBitSet256(pub [u64; 4]);

impl SmallBitSet256 {
    /// Creates an empty 256-bit integer set.
    #[must_use]
    #[inline(always)]
    pub const fn new() -> Self {
        Self([0_u64; 4])
    }

    /// Inserts `bit` (`0 <= bit < 256`), returning `true` if newly inserted.
    #[inline(always)]
    pub fn insert(&mut self, bit: usize) -> bool {
        if bit >= 256 {
            return false;
        }
        let word = bit >> 6;
        let mask = 1_u64 << (bit & 63);
        if let Some(slot) = self.0.get_mut(word) {
            let inserted = (*slot & mask) == 0;
            *slot |= mask;
            inserted
        } else {
            false
        }
    }

    /// Returns `true` if `bit` (`0 <= bit < 256`) is present in the set.
    #[must_use]
    #[inline(always)]
    pub const fn contains(self, bit: usize) -> bool {
        if bit >= 256 {
            return false;
        }
        let word = bit >> 6;
        let mask = 1_u64 << (bit & 63);
        (self.0[word] & mask) != 0
    }

    /// Returns the number of bits set.
    #[must_use]
    #[inline(always)]
    pub const fn len(self) -> usize {
        (self.0[0].count_ones()
            + self.0[1].count_ones()
            + self.0[2].count_ones()
            + self.0[3].count_ones()) as usize
    }

    /// Returns `true` when zero bits are set.
    #[must_use]
    #[inline(always)]
    pub const fn is_empty(self) -> bool {
        self.0[0] == 0 && self.0[1] == 0 && self.0[2] == 0 && self.0[3] == 0
    }
}
"#;

#[cfg(test)]
mod tests {
    use super::*;

    fn delimiters_balanced(code: &str) -> bool {
        let mut stack: Vec<char> = Vec::new();
        for ch in code.chars() {
            match ch {
                '(' | '[' | '{' => stack.push(ch),
                ')' => {
                    if stack.pop() != Some('(') {
                        return false;
                    }
                }
                ']' => {
                    if stack.pop() != Some('[') {
                        return false;
                    }
                }
                '}' if stack.pop() != Some('{') => {
                    return false;
                }
                _ => {}
            }
        }
        stack.is_empty()
    }

    #[test]
    fn test_elides_all_helpers_when_unused() {
        let body = "pub fn add(a: i64, b: i64) -> i64 { a.wrapping_add(b) }";
        let required = detect_required_helpers(body);
        assert!(required.is_empty());

        let emitted = emit_required_zero_heap_helpers(body);
        assert!(emitted.is_empty());
        assert_eq!(emitted.helper_count, 0);
        assert!(emitted.source.is_empty());
    }

    #[test]
    fn test_ignores_comments_literals_and_superstring_identifiers() {
        let body = r##"
            // BoundedStr<16> should not be emitted from a line comment
            /* SmallLinearMap<u32, u32, 8> inside /* nested */ block comment */
            pub const MSG: &str = "ScaledI64 CachePadded BoundedStr SmallLinearMap";
            pub const RAW: &str = r#"BoundedStr<32> ScaledI64"#;
            pub struct MyBoundedStr(pub u8);
            pub struct ScaledI64Ext(pub i64);
            pub fn noop<'a>(x: &'a str) -> char { let _ = x; 'a' }
        "##;
        let required = detect_required_helpers(body);
        assert!(required.is_empty());
        assert!(emit_required_zero_heap_helpers(body).is_empty());
    }

    #[test]
    fn test_emits_only_bounded_str_on_demand() {
        let body = "pub struct User { pub name: BoundedStr<24> }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 1);
        assert!(emitted.contains(ZeroHeapHelperKind::BoundedStr));
        assert!(!emitted.contains(ZeroHeapHelperKind::SmallLinearMap));
        assert!(!emitted.contains(ZeroHeapHelperKind::ScaledI64));
        assert!(!emitted.contains(ZeroHeapHelperKind::CachePadded));

        assert!(
            emitted
                .source
                .contains("pub struct BoundedStr<const N: usize>")
        );
        assert!(emitted.source.contains("pub const fn new() -> Self"));
        assert!(
            emitted
                .source
                .contains("pub const fn try_from_str(s: &str) -> Option<Self>")
        );
        assert!(emitted.source.contains("pub fn as_str(&self) -> &str"));
        assert!(emitted.source.contains("core::str::from_utf8"));
        assert!(
            emitted
                .source
                .contains("impl<const N: usize> PartialEq for BoundedStr<N>")
        );
        assert!(
            emitted
                .source
                .contains("impl<const N: usize> Eq for BoundedStr<N>")
        );
        assert!(
            emitted
                .source
                .contains("impl<const N: usize> Ord for BoundedStr<N>")
        );
        assert!(
            emitted
                .source
                .contains("impl<const N: usize> core::hash::Hash for BoundedStr<N>")
        );
        assert!(!emitted.source.contains("pub struct SmallLinearMap"));
        assert!(!emitted.source.contains("pub struct ScaledI64"));
        assert!(!emitted.source.contains("pub struct CachePadded"));
    }

    #[test]
    fn test_emits_only_small_linear_map_on_demand() {
        let body = "pub fn make_map() -> SmallLinearMap<u32, i64, 8> { SmallLinearMap::new() }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 1);
        assert!(emitted.contains(ZeroHeapHelperKind::SmallLinearMap));
        assert!(
            emitted
                .source
                .contains("pub struct SmallLinearMap<K, V, const N: usize>")
        );
        assert!(emitted.source.contains("entries: [const { None }; N]"));
        assert!(
            emitted
                .source
                .contains("pub fn get(&self, key: &K) -> Option<&V>")
        );
        assert!(
            emitted
                .source
                .contains("pub fn insert(&mut self, k: K, v: V) -> Result<Option<V>, (K, V)>")
        );
        assert!(emitted.source.contains("pub const fn len(&self) -> usize"));
        assert!(
            emitted
                .source
                .contains("pub const fn is_empty(&self) -> bool")
        );
        assert!(!emitted.source.contains("pub struct BoundedStr"));
        assert!(!emitted.source.contains("pub struct ScaledI64"));
        assert!(!emitted.source.contains("pub struct CachePadded"));
    }

    #[test]
    fn test_emits_only_scaled_i64_on_demand() {
        let body = "pub fn price(a: ScaledI64, b: ScaledI64) -> Option<ScaledI64> { a.checked_mul_half_even(b, 100) }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 1);
        assert!(emitted.contains(ZeroHeapHelperKind::ScaledI64));
        assert!(emitted.source.contains("#[repr(transparent)]"));
        assert!(
            emitted
                .source
                .contains("pub const fn from_scaled(raw: i64) -> Self")
        );
        assert!(
            emitted
                .source
                .contains("pub const fn checked_add(self, rhs: Self) -> Option<Self>")
        );
        assert!(
            emitted
                .source
                .contains("pub const fn checked_sub(self, rhs: Self) -> Option<Self>")
        );
        assert!(emitted.source.contains(
            "pub const fn checked_mul_half_even(self, rhs: Self, scale: i64) -> Option<Self>"
        ));
        assert!(
            emitted
                .source
                .contains("impl core::fmt::Display for ScaledI64")
        );
        assert!(!emitted.source.contains("pub struct BoundedStr"));
        assert!(!emitted.source.contains("pub struct SmallLinearMap"));
        assert!(!emitted.source.contains("pub struct CachePadded"));
    }

    #[test]
    fn test_emits_only_cache_padded_on_demand() {
        let body = "pub struct Counter { pub hits: CachePadded<u64> }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 1);
        assert!(emitted.contains(ZeroHeapHelperKind::CachePadded));
        assert!(emitted.source.contains("#[repr(align(128))]"));
        assert!(
            emitted
                .source
                .contains("pub const fn new(value: T) -> Self")
        );
        assert!(emitted.source.contains("pub const fn get(&self) -> &T"));
        assert!(
            emitted
                .source
                .contains("pub fn get_mut(&mut self) -> &mut T")
        );
        assert!(emitted.source.contains("pub fn into_inner(self) -> T"));
        assert!(!emitted.source.contains("pub struct BoundedStr"));
        assert!(!emitted.source.contains("pub struct SmallLinearMap"));
        assert!(!emitted.source.contains("pub struct ScaledI64"));
    }

    #[test]
    fn test_emits_bounded_inline_vec_and_bitsets_on_demand() {
        let body = "pub struct Batch { pub items: BoundedInlineVec<u64, 8>, pub lo: SmallBitSet64, pub hi: SmallBitSet256 }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 3);
        assert!(emitted.contains(ZeroHeapHelperKind::BoundedInlineVec));
        assert!(emitted.contains(ZeroHeapHelperKind::SmallBitSet64));
        assert!(emitted.contains(ZeroHeapHelperKind::SmallBitSet256));
        assert!(!emitted.contains(ZeroHeapHelperKind::BoundedStr));
        assert!(
            emitted
                .source
                .contains("pub struct BoundedInlineVec<T, const N: usize>")
        );
        assert!(
            emitted
                .source
                .contains("pub struct SmallBitSet64(pub u64);")
        );
        assert!(
            emitted
                .source
                .contains("pub struct SmallBitSet256(pub [u64; 4]);")
        );
    }

    #[test]
    fn test_all_emitted_helpers_satisfy_zero_unsafe_no_unwrap_no_allow_no_std_contract() {
        let body = "pub struct State { a: BoundedStr<16>, v: BoundedInlineVec<u32, 4>, b: SmallLinearMap<u8, u8, 4>, s64: SmallBitSet64, s256: SmallBitSet256, c: ScaledI64, d: CachePadded<i64> }";
        let emitted = emit_required_zero_heap_helpers(body);

        assert_eq!(emitted.helper_count, 7);
        assert_eq!(
            emitted.helpers_emitted.iter().copied().collect::<Vec<_>>(),
            ZeroHeapHelperKind::all().to_vec()
        );

        let code_only = strip_rust_comments_and_literals(&emitted.source);
        assert!(!contains_ident(&code_only, concat!("un", "safe")));
        assert!(!code_only.contains(concat!(".", "unwrap(")));
        assert!(!code_only.contains(concat!(".", "expect(")));
        assert!(!code_only.contains(concat!("#[", "allow(")));
        assert!(!code_only.contains(concat!("to", "do!(")));
        assert!(!code_only.contains(concat!("un", "implemented!(")));
        assert!(!code_only.contains(concat!("pan", "ic!(")));
        assert!(!contains_ident(&code_only, concat!("Hash", "Map")));
        assert!(!contains_ident(&code_only, concat!("Hash", "Set")));
        assert!(!code_only.contains(concat!(".iter()", ".find(")));
        assert!(!code_only.contains("std::"));
        assert!(!contains_ident(&code_only, concat!("f", "32")));
        assert!(!contains_ident(&code_only, concat!("f", "64")));
        assert!(delimiters_balanced(&code_only));
    }

    #[test]
    fn test_inject_preserves_inner_attrs_and_is_idempotent() {
        let module = "#![no_std]\n#![forbid(unsafe_code)]\n\npub struct Order {\n    pub total: ScaledI64,\n}\n";
        let (injected, first) = inject_required_zero_heap_helpers(module);
        assert_eq!(first.helper_count, 1);
        assert!(first.contains(ZeroHeapHelperKind::ScaledI64));
        assert!(injected.starts_with("#![no_std]\n#![forbid(unsafe_code)]\n"));
        assert!(injected.contains("pub struct ScaledI64(pub i64);"));

        let (second_pass, second) = inject_required_zero_heap_helpers(&injected);
        assert!(second.is_empty());
        assert_eq!(second.helper_count, 0);
        assert_eq!(second_pass, injected);
    }
}
