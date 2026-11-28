// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(RUST0-ZERO-ALLOC-ARENA)

//! Wave Apex Track 7: Zero-Allocation Generational `ArenaIdx<T>` & `StaticArena<T, N>`
//! Lowering for Zone A Graphs and Trees.
//!
//! Emits safe, `#![no_std]`, `#![forbid(unsafe_code)]` Rust 2024 arena handles and
//! fixed-capacity static arenas for recursive Zone A graph and tree structures without
//! lifetime parameter (`'a`) pollution or heap allocation.
//!
//! Guarantees:
//!
//!   `#![forbid(unsafe_code)]` in both this module and all emitted Rust-0 source
//!
//!   `#![no_std]`-compatible emitted code using `core::` primitives only
//!
//!   `ArenaIdx<T>` backed by `core::num::NonZeroU32` (4 bytes, `Copy`, `Option<ArenaIdx<T>>`
//!   remains 4 bytes via niche optimization, zero `'a` lifetime infection)
//!
//!   Optional generational `ArenaIdx<T>` backed by `(core::num::NonZeroU32, u32)` (8 bytes,
//!   `Option<ArenaIdx<T>>` remains 8 bytes via niche optimization) preventing ABA stale-handle
//!   bugs in O(1)
//!
//!   `StaticArena<T, const N: usize>` with `const fn new()`, `alloc`, `get`, `get_mut`, `len`,
//!   `capacity` (plus `remove` and `get_checked` in generational mode), zero heap allocation,
//!   and zero panicking unwraps
//!
//!   Deterministic `BTreeMap`/`BTreeSet` collections, zero linear iterator find scans,
//!   zero lint-suppression attributes, zero floats, and zero unimplemented stubs

const BUF_CAP_4K: usize = 4_096;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

/// Maximum number of slots representable by a 1-based `core::num::NonZeroU32` index.
pub const MAX_ARENA_CAPACITY: usize = u32::MAX as usize;

/// Byte size of a non-generational `ArenaIdx<T>` (`core::num::NonZeroU32`).
pub const NON_GEN_IDX_SIZE_BYTES: usize = core::mem::size_of::<core::num::NonZeroU32>();

/// Byte size of a generational `ArenaIdx<T>` (`(core::num::NonZeroU32, u32)`).
pub const GEN_IDX_SIZE_BYTES: usize = core::mem::size_of::<(core::num::NonZeroU32, u32)>();

/// Specification for lowering a Zone A recursive or graph element type into a
/// zero-allocation static arena with niche-optimized handles.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ArenaSpec {
    /// Rust element type stored in the static arena (e.g. `"AstNode"` or `"GraphNode<u32>"`).
    pub elem_type: String,
    /// Fixed compile-time slot capacity `N` (`1 <= capacity <= MAX_ARENA_CAPACITY`).
    pub capacity: usize,
    /// When `true`, emits generational `(NonZeroU32, u32)` handles with O(1) ABA detection.
    pub generational: bool,
}

impl ArenaSpec {
    /// Creates a new [`ArenaSpec`] with explicit element type, capacity, and generational mode.
    #[must_use]
    pub fn new(elem_type: impl Into<String>, capacity: usize, generational: bool) -> Self {
        Self {
            elem_type: elem_type.into(),
            capacity,
            generational,
        }
    }

    /// Creates a non-generational [`ArenaSpec`] (4-byte `ArenaIdx<T>`, 4-byte `Option<ArenaIdx<T>>`).
    #[must_use]
    pub fn non_generational(elem_type: impl Into<String>, capacity: usize) -> Self {
        Self::new(elem_type, capacity, false)
    }

    /// Creates a generational [`ArenaSpec`] (8-byte `ArenaIdx<T>`, 8-byte `Option<ArenaIdx<T>>`,
    /// O(1) ABA stale-handle rejection).
    #[must_use]
    pub fn generational(elem_type: impl Into<String>, capacity: usize) -> Self {
        Self::new(elem_type, capacity, true)
    }
}

/// Output of [`emit_static_arena_rust0`], containing the generated `#![no_std]` Rust-0 source
/// and static layout metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaEmission {
    /// Validated input specification.
    pub spec: ArenaSpec,
    /// Emitted handle type name (`"ArenaIdx"`).
    pub idx_type_name: String,
    /// Emitted arena container type name (`"StaticArena"`).
    pub arena_type_name: String,
    /// Specialized handle type alias for `spec.elem_type` (e.g. `"AstNodeIdx"`).
    pub idx_alias_name: String,
    /// Specialized static arena type alias for `spec.elem_type` (e.g. `"AstNodeArena"`).
    pub arena_alias_name: String,
    /// Byte size of `ArenaIdx<T>` (4 for non-generational, 8 for generational).
    pub idx_size_bytes: usize,
    /// Byte size of `Option<ArenaIdx<T>>` (equals `idx_size_bytes` via `NonZeroU32` niche).
    pub option_idx_size_bytes: usize,
    /// Whether `Option<ArenaIdx<T>>` has zero discriminant overhead (`true`).
    pub niche_optimized: bool,
    /// Whether the emitted code is `#![no_std]`-compatible (`true`).
    pub is_no_std: bool,
    /// Whether the emitted code enforces `#![forbid(unsafe_code)]` (`true`).
    pub forbids_unsafe: bool,
    /// Deterministic ordered set of public symbols emitted in `source`.
    pub emitted_symbols: BTreeSet<String>,
    /// Complete `#![no_std]` `#![forbid(unsafe_code)]` Rust 2024 source code.
    pub source: String,
}

/// Errors returned by live [`StaticArena`] and [`GenStaticArena`] operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ArenaError {
    /// Arena has reached its fixed compile-time capacity `N`.
    CapacityExceeded {
        /// Fixed capacity of the arena.
        capacity: usize,
    },
    /// Slot index cannot be encoded into `core::num::NonZeroU32`.
    IndexOverflow,
    /// Handle index lies outside `0..N`.
    OutOfBounds {
        /// Decoded zero-based slot index.
        index: usize,
        /// Fixed capacity of the arena.
        capacity: usize,
    },
    /// Generational handle does not match the slot's active generation (ABA prevented).
    StaleGeneration {
        /// Decoded zero-based slot index.
        index: usize,
        /// Current live generation stored in the arena slot.
        expected: u32,
        /// Stale generation carried by the caller's handle.
        found: u32,
    },
    /// Target slot is currently vacant.
    EmptySlot {
        /// Decoded zero-based slot index.
        index: usize,
    },
}

impl core::fmt::Display for ArenaError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::CapacityExceeded { capacity } => {
                write!(f, "static arena capacity exceeded (capacity={capacity})")
            }
            Self::IndexOverflow => {
                write!(f, "arena slot index exceeds NonZeroU32 representable range")
            }
            Self::OutOfBounds { index, capacity } => {
                write!(
                    f,
                    "arena index {index} out of bounds for capacity {capacity}"
                )
            }
            Self::StaleGeneration {
                index,
                expected,
                found,
            } => {
                write!(
                    f,
                    "stale arena handle at slot {index}: expected generation {expected}, found {found}"
                )
            }
            Self::EmptySlot { index } => {
                write!(f, "arena slot {index} is empty")
            }
        }
    }
}

impl core::error::Error for ArenaError {}

/// Zero-lifetime-pollution, niche-optimized arena handle backed by `core::num::NonZeroU32`.
///
/// Layout guarantees:
///
///   `core::mem::size_of::<ArenaIdx<T>>() == 4`
///
///   `core::mem::size_of::<Option<ArenaIdx<T>>>() == 4`
///
///   Implements `Copy` regardless of whether `T: Copy`
#[repr(transparent)]
pub struct ArenaIdx<T> {
    raw: core::num::NonZeroU32,
    _marker: core::marker::PhantomData<fn() -> T>,
}

impl<T> ArenaIdx<T> {
    /// Constructs a handle from a zero-based slot index (`0..u32::MAX as usize`).
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        if index >= u32::MAX as usize {
            return None;
        }
        let one_based = (index + 1) as u32;
        match core::num::NonZeroU32::new(one_based) {
            Some(raw) => Some(Self {
                raw,
                _marker: core::marker::PhantomData,
            }),
            None => None,
        }
    }

    /// Returns the zero-based slot index in O(1).
    #[must_use]
    pub const fn index(self) -> usize {
        (self.raw.get() - 1) as usize
    }

    /// Returns the underlying 1-based `NonZeroU32` representation.
    #[must_use]
    pub const fn raw(self) -> core::num::NonZeroU32 {
        self.raw
    }
}

impl<T> Clone for ArenaIdx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ArenaIdx<T> {}

impl<T> PartialEq for ArenaIdx<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for ArenaIdx<T> {}

impl<T> PartialOrd for ArenaIdx<T> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for ArenaIdx<T> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> core::hash::Hash for ArenaIdx<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> core::fmt::Debug for ArenaIdx<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("ArenaIdx").field(&self.index()).finish()
    }
}

/// Zero-allocation, `#![no_std]` fixed-capacity static arena for non-generational [`ArenaIdx<T>`].
pub struct StaticArena<T, const N: usize> {
    slots: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> StaticArena<T, N> {
    /// Creates an empty static arena at compile time with zero heap allocation.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; N],
            len: 0,
        }
    }

    /// Allocates `value` into the next free slot in O(1), returning its [`ArenaIdx<T>`].
    pub fn alloc(&mut self, value: T) -> Result<ArenaIdx<T>, ArenaError> {
        if self.len >= N {
            return Err(ArenaError::CapacityExceeded { capacity: N });
        }
        let slot_idx = self.len;
        let idx = ArenaIdx::from_index(slot_idx).ok_or(ArenaError::IndexOverflow)?;
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::CapacityExceeded { capacity: N })?;
        *slot = Some(value);
        self.len += 1;
        Ok(idx)
    }

    /// Returns a shared reference to the element addressed by `idx` in O(1).
    #[must_use]
    pub fn get(&self, idx: ArenaIdx<T>) -> Option<&T> {
        self.slots.get(idx.index())?.as_ref()
    }

    /// Returns an exclusive reference to the element addressed by `idx` in O(1).
    #[must_use]
    pub fn get_mut(&mut self, idx: ArenaIdx<T>) -> Option<&mut T> {
        self.slots.get_mut(idx.index())?.as_mut()
    }

    /// Returns the number of allocated elements.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` when zero elements are allocated.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Returns the compile-time fixed slot capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of remaining allocatable slots.
    #[must_use]
    pub const fn remaining(&self) -> usize {
        N.saturating_sub(self.len)
    }
}

impl<T, const N: usize> Default for StaticArena<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Generational, niche-optimized arena handle backed by `(core::num::NonZeroU32, u32)`.
///
/// Layout guarantees:
///
///   `core::mem::size_of::<GenArenaIdx<T>>() == 8`
///
///   `core::mem::size_of::<Option<GenArenaIdx<T>>>() == 8` (via `NonZeroU32` niche)
///
///   Prevents ABA stale-handle aliasing in O(1)
pub struct GenArenaIdx<T> {
    raw: core::num::NonZeroU32,
    generation: u32,
    _marker: core::marker::PhantomData<fn() -> T>,
}

impl<T> GenArenaIdx<T> {
    /// Constructs a generational handle from a zero-based slot index and generation tag.
    #[must_use]
    pub const fn from_parts(index: usize, generation: u32) -> Option<Self> {
        if index >= u32::MAX as usize {
            return None;
        }
        let one_based = (index + 1) as u32;
        match core::num::NonZeroU32::new(one_based) {
            Some(raw) => Some(Self {
                raw,
                generation,
                _marker: core::marker::PhantomData,
            }),
            None => None,
        }
    }

    /// Returns the zero-based slot index in O(1).
    #[must_use]
    pub const fn index(self) -> usize {
        (self.raw.get() - 1) as usize
    }

    /// Returns the underlying 1-based `NonZeroU32` slot tag.
    #[must_use]
    pub const fn raw(self) -> core::num::NonZeroU32 {
        self.raw
    }

    /// Returns the generation counter associated with this handle.
    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl<T> Clone for GenArenaIdx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for GenArenaIdx<T> {}

impl<T> PartialEq for GenArenaIdx<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw && self.generation == other.generation
    }
}

impl<T> Eq for GenArenaIdx<T> {}

impl<T> PartialOrd for GenArenaIdx<T> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for GenArenaIdx<T> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw
            .cmp(&other.raw)
            .then_with(|| self.generation.cmp(&other.generation))
    }
}

impl<T> core::hash::Hash for GenArenaIdx<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
        self.generation.hash(state);
    }
}

impl<T> core::fmt::Debug for GenArenaIdx<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GenArenaIdx")
            .field("index", &self.index())
            .field("generation", &self.generation)
            .finish()
    }
}

/// Zero-allocation, `#![no_std]` fixed-capacity generational static arena with O(1)
/// free-list slot recycling and O(1) ABA stale-handle rejection.
pub struct GenStaticArena<T, const N: usize> {
    slots: [Option<T>; N],
    generations: [u32; N],
    free_list: [u32; N],
    free_len: usize,
    bump_len: usize,
    live_len: usize,
}

impl<T, const N: usize> GenStaticArena<T, N> {
    /// Creates an empty generational static arena at compile time with zero heap allocation.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; N],
            generations: [1u32; N],
            free_list: [0u32; N],
            free_len: 0,
            bump_len: 0,
            live_len: 0,
        }
    }

    /// Allocates `value` in O(1), recycling a previously freed slot if available.
    pub fn alloc(&mut self, value: T) -> Result<GenArenaIdx<T>, ArenaError> {
        let (slot_idx, from_free_list) = if self.free_len > 0 {
            let next_free_len = self.free_len - 1;
            let recycled = *self
                .free_list
                .get(next_free_len)
                .ok_or(ArenaError::CapacityExceeded { capacity: N })?;
            (recycled as usize, true)
        } else if self.bump_len < N {
            (self.bump_len, false)
        } else {
            return Err(ArenaError::CapacityExceeded { capacity: N });
        };

        let slot_gen = *self
            .generations
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        let idx = GenArenaIdx::from_parts(slot_idx, slot_gen).ok_or(ArenaError::IndexOverflow)?;
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        *slot = Some(value);

        if from_free_list {
            self.free_len -= 1;
        } else {
            self.bump_len += 1;
        }
        self.live_len += 1;
        Ok(idx)
    }

    /// Removes and returns the element at `idx` in O(1), advancing the slot generation to
    /// invalidate all outstanding stale handles.
    pub fn remove(&mut self, idx: GenArenaIdx<T>) -> Result<T, ArenaError> {
        let slot_idx = idx.index();
        let slot_gen = self
            .generations
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        if *slot_gen != idx.generation() {
            return Err(ArenaError::StaleGeneration {
                index: slot_idx,
                expected: *slot_gen,
                found: idx.generation(),
            });
        }
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        let removed = slot
            .take()
            .ok_or(ArenaError::EmptySlot { index: slot_idx })?;

        let next_gen = slot_gen.wrapping_add(1);
        *slot_gen = if next_gen == 0 { 1 } else { next_gen };

        if let Ok(slot_u32) = u32::try_from(slot_idx)
            && let Some(free_entry) = self.free_list.get_mut(self.free_len)
        {
            *free_entry = slot_u32;
            self.free_len += 1;
        }
        self.live_len = self.live_len.saturating_sub(1);
        Ok(removed)
    }

    /// Returns a shared reference if `idx` is in bounds, occupied, and matches the live generation.
    #[must_use]
    pub fn get(&self, idx: GenArenaIdx<T>) -> Option<&T> {
        let slot_idx = idx.index();
        let slot_gen = *self.generations.get(slot_idx)?;
        if slot_gen != idx.generation() {
            return None;
        }
        self.slots.get(slot_idx)?.as_ref()
    }

    /// Returns an exclusive reference if `idx` is in bounds, occupied, and matches the live generation.
    #[must_use]
    pub fn get_mut(&mut self, idx: GenArenaIdx<T>) -> Option<&mut T> {
        let slot_idx = idx.index();
        let slot_gen = *self.generations.get(slot_idx)?;
        if slot_gen != idx.generation() {
            return None;
        }
        self.slots.get_mut(slot_idx)?.as_mut()
    }

    /// Checked lookup that distinguishes out-of-bounds, stale-generation (ABA), and vacant slots.
    pub fn get_checked(&self, idx: GenArenaIdx<T>) -> Result<&T, ArenaError> {
        let slot_idx = idx.index();
        let slot_gen = *self
            .generations
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        if slot_gen != idx.generation() {
            return Err(ArenaError::StaleGeneration {
                index: slot_idx,
                expected: slot_gen,
                found: idx.generation(),
            });
        }
        self.slots
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?
            .as_ref()
            .ok_or(ArenaError::EmptySlot { index: slot_idx })
    }

    /// Returns the number of currently live elements.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.live_len
    }

    /// Returns `true` when zero elements are live.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.live_len == 0
    }

    /// Returns the compile-time fixed slot capacity `N`.
    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }

    /// Returns the number of remaining allocatable slots (including recycled free slots).
    #[must_use]
    pub const fn remaining(&self) -> usize {
        N.saturating_sub(self.live_len)
    }
}

impl<T, const N: usize> Default for GenStaticArena<T, N> {
    fn default() -> Self {
        Self::new()
    }
}

/// Validates an [`ArenaSpec`] and emits `#![no_std]` `#![forbid(unsafe_code)]` Rust-0 code
/// defining `ArenaError`, `ArenaIdx<T>`, `StaticArena<T, const N: usize>`, and specialized
/// type aliases for `spec.elem_type`.
pub fn emit_static_arena_rust0(spec: &ArenaSpec) -> Result<ArenaEmission, String> {
    validate_arena_spec(spec)?;

    let trimmed_elem = spec.elem_type.trim();
    let alias_stem = sanitize_type_alias_stem(trimmed_elem);
    let idx_alias_name = format!("{alias_stem}Idx");
    let arena_alias_name = format!("{alias_stem}Arena");

    let mut out = String::with_capacity(BUF_CAP_4K);
    let _ = writeln!(out, "#![no_std]");
    let _ = writeln!(out, "#![forbid(unsafe_code)]");
    let _ = writeln!(out, "// @spec(RUST0-ZERO-ALLOC-ARENA)");
    let _ = writeln!(
        out,
        "// Auto-generated Zone A zero-allocation static arena lowering for `{trimmed_elem}` (capacity={}, generational={}).",
        spec.capacity, spec.generational
    );
    let _ = writeln!(out);

    write_emitted_arena_error(&mut out, spec.generational);
    let _ = writeln!(out);

    if spec.generational {
        write_emitted_generational_arena(&mut out);
    } else {
        write_emitted_non_generational_arena(&mut out);
    }

    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Specialized zero-lifetime handle alias for `{trimmed_elem}`."
    );
    let _ = writeln!(out, "pub type {idx_alias_name} = ArenaIdx<{trimmed_elem}>;");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "/// Specialized fixed-capacity static arena alias for `{trimmed_elem}`."
    );
    let _ = writeln!(
        out,
        "pub type {arena_alias_name} = StaticArena<{trimmed_elem}, {}>;",
        spec.capacity
    );

    let mut emitted_symbols = BTreeSet::new();
    emitted_symbols.insert("ArenaError".to_owned());
    emitted_symbols.insert("ArenaIdx".to_owned());
    emitted_symbols.insert("StaticArena".to_owned());
    emitted_symbols.insert(idx_alias_name.clone());
    emitted_symbols.insert(arena_alias_name.clone());

    let idx_size_bytes = if spec.generational {
        GEN_IDX_SIZE_BYTES
    } else {
        NON_GEN_IDX_SIZE_BYTES
    };

    Ok(ArenaEmission {
        spec: ArenaSpec {
            elem_type: trimmed_elem.to_owned(),
            capacity: spec.capacity,
            generational: spec.generational,
        },
        idx_type_name: "ArenaIdx".to_owned(),
        arena_type_name: "StaticArena".to_owned(),
        idx_alias_name,
        arena_alias_name,
        idx_size_bytes,
        option_idx_size_bytes: idx_size_bytes,
        niche_optimized: true,
        is_no_std: true,
        forbids_unsafe: true,
        emitted_symbols,
        source: out,
    })
}

/// Emits a deterministic `BTreeMap` of [`ArenaEmission`]s keyed by specialized arena alias name.
pub fn emit_static_arena_batch_rust0(
    specs: &[ArenaSpec],
) -> Result<BTreeMap<String, ArenaEmission>, String> {
    let mut results = BTreeMap::new();
    for spec in specs {
        let emission = emit_static_arena_rust0(spec)?;
        let key = emission.arena_alias_name.clone();
        if results.contains_key(&key) {
            return Err(format!(
                "duplicate arena alias `{key}` generated for element type `{}`",
                spec.elem_type
            ));
        }
        results.insert(key, emission);
    }
    Ok(results)
}

fn validate_arena_spec(spec: &ArenaSpec) -> Result<(), String> {
    let elem = spec.elem_type.trim();
    if elem.is_empty() {
        return Err("ArenaSpec.elem_type must not be empty".to_owned());
    }
    if spec.capacity == 0 {
        return Err("ArenaSpec.capacity must be at least 1".to_owned());
    }
    if spec.capacity > MAX_ARENA_CAPACITY {
        return Err(format!(
            "ArenaSpec.capacity ({}) exceeds NonZeroU32 maximum ({MAX_ARENA_CAPACITY})",
            spec.capacity
        ));
    }

    let mut angle_depth: usize = 0;
    let mut paren_depth: usize = 0;
    let mut bracket_depth: usize = 0;
    let mut has_ident_char = false;

    for ch in elem.chars() {
        match ch {
            'a'..='z' | 'A'..='Z' | '_' => {
                has_ident_char = true;
            }
            '0'..='9' | ':' | ',' | ' ' => {}
            '<' => angle_depth += 1,
            '>' => {
                if angle_depth == 0 {
                    return Err(format!(
                        "ArenaSpec.elem_type `{elem}` has unbalanced `>` delimiter"
                    ));
                }
                angle_depth -= 1;
            }
            '(' => paren_depth += 1,
            ')' => {
                if paren_depth == 0 {
                    return Err(format!(
                        "ArenaSpec.elem_type `{elem}` has unbalanced `)` delimiter"
                    ));
                }
                paren_depth -= 1;
            }
            '[' => bracket_depth += 1,
            ']' => {
                if bracket_depth == 0 {
                    return Err(format!(
                        "ArenaSpec.elem_type `{elem}` has unbalanced `]` delimiter"
                    ));
                }
                bracket_depth -= 1;
            }
            '\'' => {
                return Err(format!(
                    "ArenaSpec.elem_type `{elem}` must not contain lifetime parameters"
                ));
            }
            ';' | '{' | '}' | '\n' | '\r' | '\t' => {
                return Err(format!(
                    "ArenaSpec.elem_type `{elem}` contains disallowed character `{ch}`"
                ));
            }
            other => {
                return Err(format!(
                    "ArenaSpec.elem_type `{elem}` contains unsupported character `{other}`"
                ));
            }
        }
    }

    if !has_ident_char {
        return Err(format!(
            "ArenaSpec.elem_type `{elem}` must contain at least one identifier character"
        ));
    }
    if angle_depth != 0 || paren_depth != 0 || bracket_depth != 0 {
        return Err(format!(
            "ArenaSpec.elem_type `{elem}` has unclosed generic or tuple delimiters"
        ));
    }
    Ok(())
}

fn sanitize_type_alias_stem(elem_type: &str) -> String {
    let mut stem = String::new();
    let mut capitalize_next = true;
    for ch in elem_type.chars() {
        if ch.is_ascii_alphanumeric() {
            if capitalize_next {
                stem.push(ch.to_ascii_uppercase());
                capitalize_next = false;
            } else {
                stem.push(ch);
            }
        } else {
            capitalize_next = true;
        }
    }
    if stem.is_empty() {
        return "Node".to_owned();
    }
    if stem
        .chars()
        .next()
        .is_some_and(|first| first.is_ascii_digit())
    {
        stem.insert_str(0, "Node");
    }
    stem
}

fn write_emitted_arena_error(out: &mut String, generational: bool) {
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
    );
    let _ = writeln!(out, "pub enum ArenaError {{");
    let _ = writeln!(out, "    CapacityExceeded {{ capacity: usize }},");
    let _ = writeln!(out, "    IndexOverflow,");
    if generational {
        let _ = writeln!(out, "    OutOfBounds {{ index: usize, capacity: usize }},");
        let _ = writeln!(
            out,
            "    StaleGeneration {{ index: usize, expected: u32, found: u32 }},"
        );
        let _ = writeln!(out, "    EmptySlot {{ index: usize }},");
    }
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::fmt::Display for ArenaError {{");
    let _ = writeln!(
        out,
        "    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {{"
    );
    let _ = writeln!(out, "        match self {{");
    let _ = writeln!(
        out,
        "            Self::CapacityExceeded {{ capacity }} => write!(f, \"static arena capacity exceeded (capacity={{capacity}})\"),"
    );
    let _ = writeln!(
        out,
        "            Self::IndexOverflow => write!(f, \"arena index exceeds NonZeroU32 range\"),"
    );
    if generational {
        let _ = writeln!(
            out,
            "            Self::OutOfBounds {{ index, capacity }} => write!(f, \"arena index {{index}} out of bounds for capacity {{capacity}}\"),"
        );
        let _ = writeln!(
            out,
            "            Self::StaleGeneration {{ index, expected, found }} => write!(f, \"stale arena handle at slot {{index}}: expected generation {{expected}}, found {{found}}\"),"
        );
        let _ = writeln!(
            out,
            "            Self::EmptySlot {{ index }} => write!(f, \"arena slot {{index}} is empty\"),"
        );
    }
    let _ = writeln!(out, "        }}");
    let _ = writeln!(out, "    }}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "impl core::error::Error for ArenaError {{}}");
}

fn write_emitted_non_generational_arena(out: &mut String) {
    let _ = out.write_str(
        r#"/// 4-byte niche-optimized arena handle (`Option<ArenaIdx<T>>` is also 4 bytes).
#[repr(transparent)]
pub struct ArenaIdx<T> {
    raw: core::num::NonZeroU32,
    _marker: core::marker::PhantomData<fn() -> T>,
}

impl<T> ArenaIdx<T> {
    #[must_use]
    pub const fn from_index(index: usize) -> Option<Self> {
        if index >= u32::MAX as usize {
            return None;
        }
        let one_based = (index + 1) as u32;
        match core::num::NonZeroU32::new(one_based) {
            Some(raw) => Some(Self {
                raw,
                _marker: core::marker::PhantomData,
            }),
            None => None,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.raw.get() - 1) as usize
    }

    #[must_use]
    pub const fn raw(self) -> core::num::NonZeroU32 {
        self.raw
    }
}

impl<T> Clone for ArenaIdx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ArenaIdx<T> {}

impl<T> PartialEq for ArenaIdx<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for ArenaIdx<T> {}

impl<T> PartialOrd for ArenaIdx<T> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for ArenaIdx<T> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> core::hash::Hash for ArenaIdx<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

impl<T> core::fmt::Debug for ArenaIdx<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_tuple("ArenaIdx").field(&self.index()).finish()
    }
}

/// Zero-allocation fixed-capacity static arena for Zone A graphs and trees.
pub struct StaticArena<T, const N: usize> {
    slots: [Option<T>; N],
    len: usize,
}

impl<T, const N: usize> StaticArena<T, N> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; N],
            len: 0,
        }
    }

    pub fn alloc(&mut self, value: T) -> Result<ArenaIdx<T>, ArenaError> {
        if self.len >= N {
            return Err(ArenaError::CapacityExceeded { capacity: N });
        }
        let slot_idx = self.len;
        let idx = ArenaIdx::from_index(slot_idx).ok_or(ArenaError::IndexOverflow)?;
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::CapacityExceeded { capacity: N })?;
        *slot = Some(value);
        self.len += 1;
        Ok(idx)
    }

    #[must_use]
    pub fn get(&self, idx: ArenaIdx<T>) -> Option<&T> {
        self.slots.get(idx.index())?.as_ref()
    }

    #[must_use]
    pub fn get_mut(&mut self, idx: ArenaIdx<T>) -> Option<&mut T> {
        self.slots.get_mut(idx.index())?.as_mut()
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }
}

impl<T, const N: usize> Default for StaticArena<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
"#,
    );
}

fn write_emitted_generational_arena(out: &mut String) {
    let _ = out.write_str(
        r#"/// 8-byte generational niche-optimized arena handle (`Option<ArenaIdx<T>>` is also 8 bytes).
pub struct ArenaIdx<T> {
    raw: core::num::NonZeroU32,
    generation: u32,
    _marker: core::marker::PhantomData<fn() -> T>,
}

impl<T> ArenaIdx<T> {
    #[must_use]
    pub const fn from_parts(index: usize, generation: u32) -> Option<Self> {
        if index >= u32::MAX as usize {
            return None;
        }
        let one_based = (index + 1) as u32;
        match core::num::NonZeroU32::new(one_based) {
            Some(raw) => Some(Self {
                raw,
                generation,
                _marker: core::marker::PhantomData,
            }),
            None => None,
        }
    }

    #[must_use]
    pub const fn index(self) -> usize {
        (self.raw.get() - 1) as usize
    }

    #[must_use]
    pub const fn raw(self) -> core::num::NonZeroU32 {
        self.raw
    }

    #[must_use]
    pub const fn generation(self) -> u32 {
        self.generation
    }
}

impl<T> Clone for ArenaIdx<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ArenaIdx<T> {}

impl<T> PartialEq for ArenaIdx<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw && self.generation == other.generation
    }
}

impl<T> Eq for ArenaIdx<T> {}

impl<T> PartialOrd for ArenaIdx<T> {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for ArenaIdx<T> {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.raw
            .cmp(&other.raw)
            .then_with(|| self.generation.cmp(&other.generation))
    }
}

impl<T> core::hash::Hash for ArenaIdx<T> {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
        self.generation.hash(state);
    }
}

impl<T> core::fmt::Debug for ArenaIdx<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("ArenaIdx")
            .field("index", &self.index())
            .field("generation", &self.generation)
            .finish()
    }
}

/// Zero-allocation generational static arena with O(1) free-list recycling and ABA protection.
pub struct StaticArena<T, const N: usize> {
    slots: [Option<T>; N],
    generations: [u32; N],
    free_list: [u32; N],
    free_len: usize,
    bump_len: usize,
    live_len: usize,
}

impl<T, const N: usize> StaticArena<T, N> {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            slots: [const { None }; N],
            generations: [1u32; N],
            free_list: [0u32; N],
            free_len: 0,
            bump_len: 0,
            live_len: 0,
        }
    }

    pub fn alloc(&mut self, value: T) -> Result<ArenaIdx<T>, ArenaError> {
        let (slot_idx, from_free_list) = if self.free_len > 0 {
            let next_free_len = self.free_len - 1;
            let recycled = *self
                .free_list
                .get(next_free_len)
                .ok_or(ArenaError::CapacityExceeded { capacity: N })?;
            (recycled as usize, true)
        } else if self.bump_len < N {
            (self.bump_len, false)
        } else {
            return Err(ArenaError::CapacityExceeded { capacity: N });
        };

        let slot_gen = *self
            .generations
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        let idx = ArenaIdx::from_parts(slot_idx, slot_gen).ok_or(ArenaError::IndexOverflow)?;
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        *slot = Some(value);

        if from_free_list {
            self.free_len -= 1;
        } else {
            self.bump_len += 1;
        }
        self.live_len += 1;
        Ok(idx)
    }

    pub fn remove(&mut self, idx: ArenaIdx<T>) -> Result<T, ArenaError> {
        let slot_idx = idx.index();
        let slot_gen = self
            .generations
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        if *slot_gen != idx.generation() {
            return Err(ArenaError::StaleGeneration {
                index: slot_idx,
                expected: *slot_gen,
                found: idx.generation(),
            });
        }
        let slot = self
            .slots
            .get_mut(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        let removed = slot.take().ok_or(ArenaError::EmptySlot { index: slot_idx })?;

        let next_gen = slot_gen.wrapping_add(1);
        *slot_gen = if next_gen == 0 { 1 } else { next_gen };

        if let Ok(slot_u32) = u32::try_from(slot_idx) {
            if let Some(free_entry) = self.free_list.get_mut(self.free_len) {
                *free_entry = slot_u32;
                self.free_len += 1;
            }
        }
        self.live_len = self.live_len.saturating_sub(1);
        Ok(removed)
    }

    #[must_use]
    pub fn get(&self, idx: ArenaIdx<T>) -> Option<&T> {
        let slot_idx = idx.index();
        let slot_gen = *self.generations.get(slot_idx)?;
        if slot_gen != idx.generation() {
            return None;
        }
        self.slots.get(slot_idx)?.as_ref()
    }

    #[must_use]
    pub fn get_mut(&mut self, idx: ArenaIdx<T>) -> Option<&mut T> {
        let slot_idx = idx.index();
        let slot_gen = *self.generations.get(slot_idx)?;
        if slot_gen != idx.generation() {
            return None;
        }
        self.slots.get_mut(slot_idx)?.as_mut()
    }

    pub fn get_checked(&self, idx: ArenaIdx<T>) -> Result<&T, ArenaError> {
        let slot_idx = idx.index();
        let slot_gen = *self
            .generations
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?;
        if slot_gen != idx.generation() {
            return Err(ArenaError::StaleGeneration {
                index: slot_idx,
                expected: slot_gen,
                found: idx.generation(),
            });
        }
        self.slots
            .get(slot_idx)
            .ok_or(ArenaError::OutOfBounds {
                index: slot_idx,
                capacity: N,
            })?
            .as_ref()
            .ok_or(ArenaError::EmptySlot { index: slot_idx })
    }

    #[must_use]
    pub const fn len(&self) -> usize {
        self.live_len
    }

    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.live_len == 0
    }

    #[must_use]
    pub const fn capacity(&self) -> usize {
        N
    }
}

impl<T, const N: usize> Default for StaticArena<T, N> {
    fn default() -> Self {
        Self::new()
    }
}
"#,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, Eq)]
    struct TreeNode {
        weight: i64,
        left: Option<ArenaIdx<TreeNode>>,
        right: Option<ArenaIdx<TreeNode>>,
    }

    #[derive(Debug, PartialEq, Eq)]
    struct GraphVertex {
        label: u32,
        next: Option<GenArenaIdx<GraphVertex>>,
    }

    #[test]
    fn test_niche_optimization_zero_option_overhead() {
        assert_eq!(core::mem::size_of::<ArenaIdx<TreeNode>>(), 4);
        assert_eq!(core::mem::size_of::<Option<ArenaIdx<TreeNode>>>(), 4);
        assert_eq!(core::mem::size_of::<GenArenaIdx<GraphVertex>>(), 8);
        assert_eq!(core::mem::size_of::<Option<GenArenaIdx<GraphVertex>>>(), 8);
    }

    #[test]
    fn test_live_static_arena_round_trip_tree_and_o1_lookup() {
        let mut arena: StaticArena<TreeNode, 4> = StaticArena::new();
        assert!(arena.is_empty());
        assert_eq!(arena.len(), 0);
        assert_eq!(arena.capacity(), 4);
        assert_eq!(arena.remaining(), 4);

        let left_res = arena.alloc(TreeNode {
            weight: 10,
            left: None,
            right: None,
        });
        let Ok(left_idx) = left_res else {
            panic!("left node allocation should succeed");
        };
        let right_res = arena.alloc(TreeNode {
            weight: 20,
            left: None,
            right: None,
        });
        let Ok(right_idx) = right_res else {
            panic!("right node allocation should succeed");
        };
        let root_res = arena.alloc(TreeNode {
            weight: 30,
            left: Some(left_idx),
            right: Some(right_idx),
        });
        let Ok(root_idx) = root_res else {
            panic!("root node allocation should succeed");
        };

        assert_eq!(arena.len(), 3);
        assert_eq!(arena.remaining(), 1);
        assert_eq!(left_idx.index(), 0);
        assert_eq!(right_idx.index(), 1);
        assert_eq!(root_idx.index(), 2);

        let Some(root) = arena.get(root_idx) else {
            panic!("root lookup should succeed");
        };
        assert_eq!(root.weight, 30);
        assert_eq!(root.left, Some(left_idx));
        assert_eq!(root.right, Some(right_idx));

        if let Some(left_mut) = arena.get_mut(left_idx) {
            left_mut.weight = 15;
        } else {
            panic!("mutable lookup should succeed");
        }
        assert_eq!(arena.get(left_idx).map(|n| n.weight), Some(15));
    }

    #[test]
    fn test_live_static_arena_capacity_overflow_error() {
        let mut arena: StaticArena<u64, 2> = StaticArena::new();
        assert!(arena.alloc(100).is_ok());
        assert!(arena.alloc(200).is_ok());
        assert_eq!(arena.len(), 2);
        assert_eq!(arena.remaining(), 0);

        let overflow = arena.alloc(300);
        assert_eq!(overflow, Err(ArenaError::CapacityExceeded { capacity: 2 }));
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn test_live_generational_arena_aba_rejection_and_slot_recycling() {
        let mut arena: GenStaticArena<GraphVertex, 2> = GenStaticArena::new();

        let Ok(h1) = arena.alloc(GraphVertex {
            label: 1,
            next: None,
        }) else {
            panic!("initial allocation should succeed");
        };
        let Ok(h_other) = arena.alloc(GraphVertex {
            label: 2,
            next: Some(h1),
        }) else {
            panic!("second allocation should succeed");
        };
        assert_eq!(
            arena.alloc(GraphVertex {
                label: 3,
                next: None,
            }),
            Err(ArenaError::CapacityExceeded { capacity: 2 })
        );

        let removed = arena.remove(h1);
        assert_eq!(
            removed,
            Ok(GraphVertex {
                label: 1,
                next: None,
            })
        );
        assert_eq!(arena.len(), 1);
        assert_eq!(arena.get(h1), None);
        assert_eq!(
            arena.get_checked(h1),
            Err(ArenaError::StaleGeneration {
                index: 0,
                expected: 2,
                found: 1,
            })
        );

        let Ok(h2) = arena.alloc(GraphVertex {
            label: 99,
            next: Some(h_other),
        }) else {
            panic!("recycled slot allocation should succeed");
        };

        // Classic ABA setup: h1 and h2 point to the exact same slot index 0,
        // but h2 carries generation 2 while h1 carries stale generation 1.
        assert_eq!(h1.index(), h2.index());
        assert_ne!(h1.generation(), h2.generation());
        assert_eq!(arena.get(h1), None);
        assert_eq!(arena.get_mut(h1), None);
        assert_eq!(
            arena.remove(h1),
            Err(ArenaError::StaleGeneration {
                index: 0,
                expected: 2,
                found: 1,
            })
        );
        assert_eq!(
            arena.get(h2),
            Some(&GraphVertex {
                label: 99,
                next: Some(h_other),
            })
        );
        assert_eq!(arena.len(), 2);
    }

    #[test]
    fn test_emit_non_generational_arena_rust0_contract() {
        let spec = ArenaSpec::non_generational("AstNode", 64);
        let Ok(emission) = emit_static_arena_rust0(&spec) else {
            panic!("non-generational emission should succeed");
        };

        assert_eq!(emission.idx_size_bytes, 4);
        assert_eq!(emission.option_idx_size_bytes, 4);
        assert!(emission.niche_optimized);
        assert!(emission.is_no_std);
        assert!(emission.forbids_unsafe);
        assert_eq!(emission.idx_alias_name, "AstNodeIdx");
        assert_eq!(emission.arena_alias_name, "AstNodeArena");

        assert!(emission.source.contains("#![no_std]"));
        assert!(emission.source.contains("#![forbid(unsafe_code)]"));
        assert!(emission.source.contains("// @spec(RUST0-ZERO-ALLOC-ARENA)"));
        assert!(emission.source.contains("core::num::NonZeroU32"));
        assert!(emission.source.contains("pub struct ArenaIdx<T>"));
        assert!(
            emission
                .source
                .contains("pub struct StaticArena<T, const N: usize>")
        );
        assert!(emission.source.contains("pub const fn new() -> Self"));
        assert!(
            emission
                .source
                .contains("pub fn alloc(&mut self, value: T)")
        );
        assert!(
            emission
                .source
                .contains("pub fn get(&self, idx: ArenaIdx<T>)")
        );
        assert!(
            emission
                .source
                .contains("pub fn get_mut(&mut self, idx: ArenaIdx<T>)")
        );
        assert!(emission.source.contains("pub const fn len(&self) -> usize"));
        assert!(
            emission
                .source
                .contains("pub const fn capacity(&self) -> usize")
        );
        assert!(
            emission
                .source
                .contains("pub type AstNodeIdx = ArenaIdx<AstNode>;")
        );
        assert!(
            emission
                .source
                .contains("pub type AstNodeArena = StaticArena<AstNode, 64>;")
        );
        assert!(!emission.source.contains("generation: u32"));
        assert!(!emission.source.contains("std::"));
        assert!(!emission.source.contains("alloc::"));
        assert!(!emission.source.contains("unwrap("));
    }

    #[test]
    fn test_emit_generational_arena_rust0_contract() {
        let spec = ArenaSpec::generational("crate::graph::Edge<u32>", 128);
        let Ok(emission) = emit_static_arena_rust0(&spec) else {
            panic!("generational emission should succeed");
        };

        assert_eq!(emission.idx_size_bytes, 8);
        assert_eq!(emission.option_idx_size_bytes, 8);
        assert!(emission.niche_optimized);
        assert_eq!(emission.idx_alias_name, "CrateGraphEdgeU32Idx");
        assert_eq!(emission.arena_alias_name, "CrateGraphEdgeU32Arena");

        assert!(emission.source.contains("generation: u32"));
        assert!(emission.source.contains("StaleGeneration"));
        assert!(
            emission
                .source
                .contains("pub fn remove(&mut self, idx: ArenaIdx<T>)")
        );
        assert!(
            emission
                .source
                .contains("pub fn get_checked(&self, idx: ArenaIdx<T>)")
        );
        assert!(emission.source.contains(
            "pub type CrateGraphEdgeU32Arena = StaticArena<crate::graph::Edge<u32>, 128>;"
        ));
        assert!(!emission.source.contains("unwrap("));
    }

    #[test]
    fn test_emit_arena_spec_validation_rejects_invalid_inputs() {
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("", 8)).is_err());
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("   ", 8)).is_err());
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("Node", 0)).is_err());
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("Node<'a>", 8)).is_err());
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("Node<u32", 8)).is_err());
        assert!(emit_static_arena_rust0(&ArenaSpec::non_generational("Node; evil", 8)).is_err());
    }

    #[test]
    fn test_emit_static_arena_batch_deterministic_and_duplicate_guard() {
        let specs = [
            ArenaSpec::non_generational("TreeNode", 32),
            ArenaSpec::generational("GraphEdge", 64),
        ];
        let Ok(batch) = emit_static_arena_batch_rust0(&specs) else {
            panic!("batch emission should succeed");
        };
        let keys: Vec<&String> = batch.keys().collect();
        assert_eq!(keys, vec!["GraphEdgeArena", "TreeNodeArena"]);

        let dup_specs = [
            ArenaSpec::non_generational("TreeNode", 32),
            ArenaSpec::generational("TreeNode", 64),
        ];
        assert!(emit_static_arena_batch_rust0(&dup_specs).is_err());
    }
}
