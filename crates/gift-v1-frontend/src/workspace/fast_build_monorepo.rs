// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]
// @spec(FAST-BUILD-MONOREPO-50DIM)

//! Wave Z Track 8: Fast-Build, Remote CAS & Monorepo Incremental Architecture
//! (`@spec(FAST-BUILD-MONOREPO-50DIM)`).
//!
//! Orthogonal dimensions `#39`–`#42` implemented with `+0` language keywords,
//! strictly deterministic `BTreeMap`/`BTreeSet` data structures, zero
//! floating-point arithmetic, and pure-`std` + `sha2` + `serde` dependencies.
//!
//! ## Locked Minimal Pareto-Optimal Designs (`#39`–`#42`)
//!
//! ### `#39` `<50ms` Dev Compile/Link Profile Generator
//!
//!   **Pareto Lock**: Keep the source language untouched (`+0` keywords) and
//!   concentrate all dev-loop acceleration into a generated
//!   `.gift-build/.cargo/config.toml` paired with an ABI-keyed prebuilt `.rlib`
//!   sysroot cache (`$GIFT_HOME/sysroot/<abi_key>/precompiled/`).
//!
//!   **Orthogonal Levers**:
//!
//!   **Cranelift dev backend** (`-Zcodegen-backend=cranelift`) for sub-20ms
//!      unoptimized codegen, strictly isolated from `--release` and Wall-2
//!      verification builds.
//!
//!   **Parallel native linker probe** (`mold` -> `lld` on Linux, `ld_prime`
//!      with `split-debuginfo = "unpacked"` on macOS, `lld-link` on Windows)
//!      combined with `[profile.dev]` `debug = "line-tables-only"` (relying on
//!      `GFTSPAN1`) and `[profile.dev.package."*"]` `opt-level = 1`,
//!      `debug = 0`, `strip = "debuginfo"`.
//!
//!   **ABI-keyed prebuilt sysroot descriptor** (`SysrootAbiDescriptor`)
//!      hashed over `(rustc_version, target_triple, profile, normalized_flags,
//!      sysroot_lock_sha256)` so mismatched toolchains fall back cleanly with
//!      zero `E0460`/`E0514` ABI errors.
//!
//! ### `#40` Parallel Frontend Partitioner & REAPI v2 Remote CAS Adapter
//!
//!   **Pareto Lock**: Partition independent frontend modules into balanced
//!   worker shards via deterministic Longest-Processing-Time-First (LPT)
//!   bin-packing over `BTreeMap`-canonicalized inputs (lexicographic tie-break
//!   by canonical module path), ensuring shard boundaries and digests are 100%
//!   invariant to input permutation and host thread scheduling.
//!
//!   **Remote Execution API v2 (REAPI v2)**: Emit canonical SHA-256
//!   `ReapiDigest` (`hash` + `size_bytes`), `ReapiActionDigest`
//!   (`action_digest`, `command_digest`, `input_root_digest`, sorted
//!   `platform_properties`), and `ReapiCasEnvelope` for zero-drift remote CAS
//!   lookup and upload across developer workstations and CI runners.
//!
//! ### `#41` Effect-Row Dependency Tree-Shaker & Native Binary Size Gate
//!
//!   **Pareto Lock**: Derive the exact retained subset of `One-Best-Default`
//!   runtime wheels solely from the program's reachable non-handled effect
//!   rows (`BTreeSet<String>`), eliminating unconditional `app_host` dependency
//!   bloat and proc-macro overhead for Tier-0 CLI and Tier-2 DST targets.
//!
//!   **Fail-Closed Size Gate**: Enforce exact-byte ceilings for LTO native and
//!   Wasm binaries via `BinarySizeBudgetGate`, reporting deterministic headroom
//!   or overflow bytes with stable diagnostic codes.
//!
//! ### `#42` Per-Package `.rlib` Workspace Emission & `GFI1` Early-Cutoff Stub
//!
//!   **Pareto Lock**: Schedule per-package `.rlib` emission in deterministic
//!   Kahn topological DAG order (lexicographic ready queue, fail-closed cycle
//!   rejection `E-BUILD-PKG-CYCLE`) paired with a 4-hash `GFI1` interface stub
//!   (`pub_signatures_hash`, `pub_types_hash`, `pub_effects_hash`,
//!   `pub_contracts_hash` -> `gfi1_interface_hash_hex`) physically separated
//!   from `private_body_hash_hex`.
//!
//!   **Early-Cutoff Invariant**: Any edit confined to private function bodies
//!   alters `private_body_hash_hex` while preserving `gfi1_interface_hash_hex`,
//!   restricting recompilation strictly to the edited package and skipping all
//!   transitive downstream package rebuilds (`O(1)` incremental cost).

const BUF_CAP_16K: u64 = 16_384;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;
use std::fmt::{self, Write as _};

/// Domain separation prefix for `#39` sysroot ABI keys.
pub const SYSROOT_ABI_DOMAIN: &[u8] = b"gift.fast_build.sysroot_abi.v1\0";

/// Domain separation prefix for `#39` emitted dev cargo config digests.
pub const DEV_CONFIG_DOMAIN: &[u8] = b"gift.fast_build.dev_config.v1\0";

/// Domain separation prefix for `#40` frontend shard digests.
pub const FRONTEND_SHARD_DOMAIN: &[u8] = b"gift.fast_build.frontend_shard.v1\0";

/// Domain separation prefix for `#40` REAPI v2 command digests.
pub const REAPI_COMMAND_DOMAIN: &[u8] = b"gift.reapi.v2.command\0";

/// Domain separation prefix for `#40` REAPI v2 input root digests.
pub const REAPI_INPUT_ROOT_DOMAIN: &[u8] = b"gift.reapi.v2.input_root\0";

/// Domain separation prefix for `#40` REAPI v2 action digests.
pub const REAPI_ACTION_DOMAIN: &[u8] = b"gift.reapi.v2.action\0";

/// Magic header for `#42` `GFI1` module/package interface stubs.
pub const GFI1_STUB_MAGIC: [u8; 4] = *b"GFI1";

/// Format version for `#42` `GFI1` interface stubs.
pub const GFI1_STUB_VERSION: u16 = 1;

/// Domain separation prefix for `#42` `GFI1` interface hashes.
pub const GFI1_INTERFACE_DOMAIN: &[u8] = b"gift.gfi1.interface.v1\0";

/// Domain separation prefix for `#42` private body hashes.
pub const GFI1_PRIVATE_BODY_DOMAIN: &[u8] = b"gift.gfi1.private_body.v1\0";

/// Domain separation prefix for `#42` workspace graph digests.
pub const WORKSPACE_RLIB_GRAPH_DOMAIN: &[u8] = b"gift.workspace.rlib_graph.v1\0";

/// Default `#39` sub-50ms warm dev compile/link latency ceiling in milliseconds.
pub const DEFAULT_DEV_FAST_LATENCY_MS: u32 = 50;

/// Default `#41` native LTO binary size ceiling (2 MiB).
pub const DEFAULT_NATIVE_LTO_CEILING_BYTES: u64 = 2 * 1024 * 1024;

/// Default `#41` Wasm LTO binary size ceiling (64 KiB).
pub const DEFAULT_WASM_LTO_CEILING_BYTES: u64 = 64 * 1024;

/// Stable diagnostic code for native LTO binary size budget overflow.
pub const ERR_BUILD_SIZE_NATIVE_OVERFLOW: &str = "E-BUILD-SIZE-NATIVE-OVERFLOW";

/// Stable diagnostic code for Wasm LTO binary size budget overflow.
pub const ERR_BUILD_SIZE_WASM_OVERFLOW: &str = "E-BUILD-SIZE-WASM-OVERFLOW";

/// Stable diagnostic code for cyclic workspace package dependencies.
pub const ERR_BUILD_PKG_CYCLE: &str = "E-BUILD-PKG-CYCLE";

/// Stable diagnostic code for unknown package dependency references.
pub const ERR_BUILD_PKG_MISSING_DEP: &str = "E-BUILD-PKG-MISSING-DEP";

/// Errors returned by `#39`–`#42` fast-build and monorepo planning APIs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FastBuildError {
    /// Target triple or required identifier was empty.
    EmptyIdentifier { field: String },
    /// Numeric configuration parameter was zero or out of valid bounds.
    InvalidNumericParameter { field: String, value: u64 },
    /// Cranelift dev acceleration cannot be enabled without strict release/repro isolation.
    ReproIsolationViolation { detail: String },
    /// Duplicate module path encountered during frontend shard partitioning.
    DuplicateModulePath { module_path: String },
    /// Package declared a dependency on an unknown workspace package.
    MissingPackageDependency { package: String, dependency: String },
    /// Cyclic dependency detected across workspace packages.
    CyclicPackageGraph { remaining_packages: Vec<String> },
}

impl fmt::Display for FastBuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyIdentifier { field } => {
                write!(f, "fast-build field `{field}` must not be empty")
            }
            Self::InvalidNumericParameter { field, value } => {
                write!(
                    f,
                    "fast-build numeric field `{field}` has invalid value {value}"
                )
            }
            Self::ReproIsolationViolation { detail } => {
                write!(f, "reproducible build isolation violated: {detail}")
            }
            Self::DuplicateModulePath { module_path } => {
                write!(f, "duplicate frontend module path `{module_path}`")
            }
            Self::MissingPackageDependency {
                package,
                dependency,
            } => write!(
                f,
                "{ERR_BUILD_PKG_MISSING_DEP}: package `{package}` depends on missing package `{dependency}`"
            ),
            Self::CyclicPackageGraph { remaining_packages } => write!(
                f,
                "{ERR_BUILD_PKG_CYCLE}: cyclic workspace package dependencies involving [{}]",
                remaining_packages.join(", ")
            ),
        }
    }
}

impl Error for FastBuildError {}

// ============================================================================
// Deterministic SHA-256 Helpers (Pure std + sha2, Zero Nondeterminism)
// ============================================================================

fn sha256_hex(domain: &[u8], payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(domain);
    hasher.update((payload.len() as u64).to_le_bytes());
    hasher.update(payload);
    bytes_to_hex(&hasher.finalize())
}

fn sha256_raw_hex(payload: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(payload);
    bytes_to_hex(&hasher.finalize())
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn push_len_prefixed(buf: &mut Vec<u8>, bytes: &[u8]) {
    buf.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    buf.extend_from_slice(bytes);
}

fn normalize_rel_path(raw: &str) -> String {
    let replaced = raw.replace('\\', "/");
    let mut segments: Vec<&str> = Vec::new();
    for seg in replaced.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        segments.push(seg);
    }
    segments.join("/")
}

// ============================================================================
// Dimension #39: <50ms Dev Compile/Link Profile Generator
// ============================================================================

/// Host operating system used to select the fastest supported native linker.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum HostOs {
    Linux,
    MacOs,
    Windows,
}

impl HostOs {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::MacOs => "macos",
            Self::Windows => "windows",
        }
    }
}

/// Supported native linkers ordered by incremental dev link throughput.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum FastLinker {
    Mold,
    Lld,
    LdPrime,
    LldLink,
    SystemLd,
}

impl FastLinker {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mold => "mold",
            Self::Lld => "lld",
            Self::LdPrime => "ld_prime",
            Self::LldLink => "lld-link",
            Self::SystemLd => "ld",
        }
    }

    const fn estimated_link_ms(self) -> u32 {
        match self {
            Self::Mold => 8,
            Self::Lld | Self::LdPrime | Self::LldLink => 14,
            Self::SystemLd => 38,
        }
    }
}

/// Codegen backend for generated dev workspaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CodegenBackend {
    /// `rustc-codegen-cranelift-preview` for sub-20ms dev codegen.
    Cranelift,
    /// Standard LLVM backend (used for release, LTO, and Wall-2 verification).
    Llvm,
}

impl CodegenBackend {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cranelift => "cranelift",
            Self::Llvm => "llvm",
        }
    }

    const fn estimated_codegen_ms(self) -> u32 {
        match self {
            Self::Cranelift => 16,
            Self::Llvm => 42,
        }
    }
}

/// ABI-keyed prebuilt `.rlib` sysroot cache descriptor (`#39`).
///
/// Keyed over `(rustc_version, target_triple, profile_name, normalized_rustflags,
/// sysroot_lock_sha256)` so mismatched toolchains automatically miss the cache
/// instead of triggering `E0460`/`E0514` crate metadata errors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SysrootAbiDescriptor {
    pub abi_key_hex: String,
    pub rustc_version: String,
    pub target_triple: String,
    pub profile_name: String,
    pub sysroot_lock_sha256: String,
    pub precompiled_dir_rel: String,
    pub target_cache_dir_rel: String,
    pub precompiled_rlibs: BTreeSet<String>,
}

/// Complete `<50ms` dev compile/link profile specification (`#39`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevFastProfile {
    pub host_os: HostOs,
    pub target_triple: String,
    pub linker: FastLinker,
    pub backend: CodegenBackend,
    pub split_debuginfo_unpacked: bool,
    pub codegen_units: u16,
    pub dep_opt_level: u8,
    pub strict_repro_isolated: bool,
    pub target_latency_ms: u32,
    pub sysroot_abi: SysrootAbiDescriptor,
}

/// Emitted `.gift-build/.cargo/config.toml` and `[profile.dev]` payload (`#39`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevFastCargoConfig {
    pub cargo_config_toml: String,
    pub profile_toml_snippet: String,
    pub sysroot_abi: SysrootAbiDescriptor,
    pub config_sha256_hex: String,
    pub estimated_warm_ms: u32,
    pub meets_latency_target: bool,
}

/// Selects the fastest available native linker for `host_os` in deterministic
/// priority order (`mold` -> `lld` on Linux; `ld_prime` -> `lld` on macOS;
/// `lld-link` on Windows; `SystemLd` fallback).
pub fn select_fast_linker(host_os: HostOs, available: &BTreeSet<FastLinker>) -> FastLinker {
    let preference: &[FastLinker] = match host_os {
        HostOs::Linux => &[FastLinker::Mold, FastLinker::Lld, FastLinker::SystemLd],
        HostOs::MacOs => &[FastLinker::LdPrime, FastLinker::Lld, FastLinker::SystemLd],
        HostOs::Windows => &[FastLinker::LldLink, FastLinker::SystemLd],
    };
    for &candidate in preference {
        if available.contains(&candidate) {
            return candidate;
        }
    }
    FastLinker::SystemLd
}

/// Computes a deterministic ABI-keyed prebuilt sysroot cache descriptor (`#39`).
pub fn compute_sysroot_abi_descriptor(
    rustc_version: &str,
    target_triple: &str,
    profile_name: &str,
    rustflags: &[String],
    sysroot_lock_sha256: &str,
    precompiled_rlibs: &BTreeSet<String>,
) -> Result<SysrootAbiDescriptor, FastBuildError> {
    if rustc_version.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "rustc_version".to_owned(),
        });
    }
    if target_triple.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "target_triple".to_owned(),
        });
    }
    if profile_name.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "profile_name".to_owned(),
        });
    }
    if sysroot_lock_sha256.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "sysroot_lock_sha256".to_owned(),
        });
    }

    let mut normalized_flags: Vec<String> = rustflags
        .iter()
        .map(|flag| flag.trim().to_owned())
        .filter(|flag| !flag.is_empty())
        .collect();
    normalized_flags.sort();

    let mut material = Vec::new();
    push_len_prefixed(&mut material, rustc_version.trim().as_bytes());
    push_len_prefixed(&mut material, target_triple.trim().as_bytes());
    push_len_prefixed(&mut material, profile_name.trim().as_bytes());
    push_len_prefixed(&mut material, sysroot_lock_sha256.trim().as_bytes());
    material.extend_from_slice(&(normalized_flags.len() as u64).to_le_bytes());
    for flag in &normalized_flags {
        push_len_prefixed(&mut material, flag.as_bytes());
    }
    material.extend_from_slice(&(precompiled_rlibs.len() as u64).to_le_bytes());
    for rlib in precompiled_rlibs {
        push_len_prefixed(&mut material, rlib.as_bytes());
    }

    let abi_key_hex = sha256_hex(SYSROOT_ABI_DOMAIN, &material);
    let short_key = &abi_key_hex[..16];
    let precompiled_dir_rel = format!("$GIFT_HOME/sysroot/{short_key}/precompiled");
    let target_cache_dir_rel = format!("$GIFT_HOME/target-cache/{short_key}");

    Ok(SysrootAbiDescriptor {
        abi_key_hex,
        rustc_version: rustc_version.trim().to_owned(),
        target_triple: target_triple.trim().to_owned(),
        profile_name: profile_name.trim().to_owned(),
        sysroot_lock_sha256: sysroot_lock_sha256.trim().to_owned(),
        precompiled_dir_rel,
        target_cache_dir_rel,
        precompiled_rlibs: precompiled_rlibs.clone(),
    })
}

/// Emits `.gift-build/.cargo/config.toml` and `[profile.dev]` tuned for `<50ms`
/// incremental dev compile/link latency (`#39`).
///
/// Enforces fail-closed reproducible-build isolation: Cranelift codegen is
/// rejected unless `strict_repro_isolated` is `true` so `--release` and
/// `--verify-repro` pipelines can never inherit dev-only accelerators.
pub fn emit_dev_fast_cargo_config(
    profile: &DevFastProfile,
) -> Result<DevFastCargoConfig, FastBuildError> {
    if profile.target_triple.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "target_triple".to_owned(),
        });
    }
    if profile.codegen_units == 0 {
        return Err(FastBuildError::InvalidNumericParameter {
            field: "codegen_units".to_owned(),
            value: 0,
        });
    }
    if profile.target_latency_ms == 0 {
        return Err(FastBuildError::InvalidNumericParameter {
            field: "target_latency_ms".to_owned(),
            value: 0,
        });
    }
    if profile.backend == CodegenBackend::Cranelift && !profile.strict_repro_isolated {
        return Err(FastBuildError::ReproIsolationViolation {
            detail: "Cranelift dev backend requires strict_repro_isolated = true".to_owned(),
        });
    }

    let mut rustflags: Vec<String> = Vec::new();
    match profile.linker {
        FastLinker::Mold => {
            rustflags.push("-C".to_owned());
            rustflags.push("link-arg=-fuse-ld=mold".to_owned());
        }
        FastLinker::Lld => {
            rustflags.push("-C".to_owned());
            rustflags.push("link-arg=-fuse-ld=lld".to_owned());
        }
        FastLinker::LdPrime => {
            rustflags.push("-C".to_owned());
            rustflags.push("link-arg=-Wl,-ld_new".to_owned());
        }
        FastLinker::LldLink => {
            rustflags.push("-C".to_owned());
            rustflags.push("linker=lld-link".to_owned());
        }
        FastLinker::SystemLd => {}
    }

    if profile.backend == CodegenBackend::Cranelift {
        rustflags.push("-Zcodegen-backend=cranelift".to_owned());
    }
    if profile.split_debuginfo_unpacked {
        rustflags.push("-C".to_owned());
        rustflags.push("split-debuginfo=unpacked".to_owned());
    }

    let mut cargo_config_toml = String::new();
    let _ = writeln!(
        &mut cargo_config_toml,
        "# Auto-generated by Gift Fast-Build (#39) - dev-only, isolated from --release"
    );
    let _ = writeln!(
        &mut cargo_config_toml,
        "# Sysroot ABI key: {}",
        profile.sysroot_abi.abi_key_hex
    );
    let _ = writeln!(
        &mut cargo_config_toml,
        "# Precompiled sysroot: {}",
        profile.sysroot_abi.precompiled_dir_rel
    );
    let _ = writeln!(&mut cargo_config_toml, "[build]");
    let _ = writeln!(
        &mut cargo_config_toml,
        "target-dir = \"{}\"",
        profile.sysroot_abi.target_cache_dir_rel
    );
    let _ = writeln!(&mut cargo_config_toml, "incremental = true");
    let _ = writeln!(&mut cargo_config_toml);

    let _ = writeln!(
        &mut cargo_config_toml,
        "[target.{}]",
        profile.target_triple.trim()
    );
    let _ = write!(&mut cargo_config_toml, "rustflags = [");
    for (idx, flag) in rustflags.iter().enumerate() {
        if idx > 0 {
            let _ = write!(&mut cargo_config_toml, ", ");
        }
        let _ = write!(&mut cargo_config_toml, "\"{flag}\"");
    }
    let _ = writeln!(&mut cargo_config_toml, "]");

    let mut profile_toml_snippet = String::new();
    let _ = writeln!(&mut profile_toml_snippet, "[profile.dev]");
    let _ = writeln!(&mut profile_toml_snippet, "opt-level = 0");
    let _ = writeln!(&mut profile_toml_snippet, "debug = \"line-tables-only\"");
    let _ = writeln!(
        &mut profile_toml_snippet,
        "split-debuginfo = \"{}\"",
        if profile.split_debuginfo_unpacked {
            "unpacked"
        } else {
            "off"
        }
    );
    let _ = writeln!(&mut profile_toml_snippet, "incremental = true");
    let _ = writeln!(
        &mut profile_toml_snippet,
        "codegen-units = {}",
        profile.codegen_units
    );
    let _ = writeln!(&mut profile_toml_snippet, "overflow-checks = true");
    let _ = writeln!(&mut profile_toml_snippet, "panic = \"unwind\"");
    let _ = writeln!(&mut profile_toml_snippet);
    let _ = writeln!(&mut profile_toml_snippet, "[profile.dev.package.\"*\"]");
    let _ = writeln!(
        &mut profile_toml_snippet,
        "opt-level = {}",
        profile.dep_opt_level.min(3)
    );
    let _ = writeln!(&mut profile_toml_snippet, "debug = 0");
    let _ = writeln!(&mut profile_toml_snippet, "strip = \"debuginfo\"");

    let mut combined = Vec::new();
    push_len_prefixed(&mut combined, cargo_config_toml.as_bytes());
    push_len_prefixed(&mut combined, profile_toml_snippet.as_bytes());
    let config_sha256_hex = sha256_hex(DEV_CONFIG_DOMAIN, &combined);

    // Deterministic integer latency model: frontend + codegen + link + sysroot lookup.
    let frontend_ms: u32 = 8;
    let sysroot_lookup_ms: u32 = if profile.sysroot_abi.precompiled_rlibs.is_empty() {
        12
    } else {
        3
    };
    let estimated_warm_ms = frontend_ms
        .saturating_add(profile.backend.estimated_codegen_ms())
        .saturating_add(profile.linker.estimated_link_ms())
        .saturating_add(sysroot_lookup_ms);

    let meets_latency_target = estimated_warm_ms <= profile.target_latency_ms;

    Ok(DevFastCargoConfig {
        cargo_config_toml,
        profile_toml_snippet,
        sysroot_abi: profile.sysroot_abi.clone(),
        config_sha256_hex,
        estimated_warm_ms,
        meets_latency_target,
    })
}

// ============================================================================
// Dimension #40: Parallel Frontend Partitioner & REAPI v2 Remote CAS Adapter
// ============================================================================

/// Standard Bazel Remote Execution API (REAPI) v2 content digest (`hash` + `size_bytes`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ReapiDigest {
    pub hash: String,
    pub size_bytes: u64,
}

impl ReapiDigest {
    /// Computes an unprefixed canonical REAPI v2 SHA-256 digest over `bytes`.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self {
            hash: sha256_raw_hex(bytes),
            size_bytes: bytes.len() as u64,
        }
    }

    /// Formats the digest in canonical REAPI v2 `<hash>/<size_bytes>` notation.
    pub fn to_wire_string(&self) -> String {
        format!("{}/{}", self.hash, self.size_bytes)
    }
}

/// Single Gift frontend module unit submitted to parallel shard partitioning (`#40`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendModuleUnit {
    pub module_path: String,
    pub source_sha256_hex: String,
    pub byte_len: u64,
    pub estimated_cost_units: u64,
    pub imported_modules: BTreeSet<String>,
}

/// Deterministic worker shard produced by [`partition_modules_for_parallel_frontend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendShard {
    pub shard_index: usize,
    pub module_paths: Vec<String>,
    pub total_cost_units: u64,
    pub total_bytes: u64,
    pub shard_digest: ReapiDigest,
}

/// Complete parallel frontend partition plan (`#40`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FrontendShardPlan {
    pub worker_count: usize,
    pub compiler_version: String,
    pub target_triple: String,
    pub shards: Vec<FrontendShard>,
    pub plan_digest: ReapiDigest,
    pub max_shard_cost_units: u64,
    pub min_shard_cost_units: u64,
}

/// REAPI v2 CAS / ActionCache RPC operation kind (`#40`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ReapiCasOperation {
    FindMissingBlobs,
    BatchReadBlobs,
    BatchUpdateBlobs,
    GetActionResult,
    UpdateActionResult,
}

impl ReapiCasOperation {
    pub const fn rpc_method(self) -> &'static str {
        match self {
            Self::FindMissingBlobs => {
                "build.bazel.remote.execution.v2.ContentAddressableStorage/FindMissingBlobs"
            }
            Self::BatchReadBlobs => {
                "build.bazel.remote.execution.v2.ContentAddressableStorage/BatchReadBlobs"
            }
            Self::BatchUpdateBlobs => {
                "build.bazel.remote.execution.v2.ContentAddressableStorage/BatchUpdateBlobs"
            }
            Self::GetActionResult => "build.bazel.remote.execution.v2.ActionCache/GetActionResult",
            Self::UpdateActionResult => {
                "build.bazel.remote.execution.v2.ActionCache/UpdateActionResult"
            }
        }
    }
}

/// Deterministic REAPI v2 Action digest triple (`#40`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReapiActionDigest {
    pub action_digest: ReapiDigest,
    pub command_digest: ReapiDigest,
    pub input_root_digest: ReapiDigest,
    pub platform_properties: BTreeMap<String, String>,
    pub do_not_cache: bool,
}

/// Deterministic REAPI v2 remote CAS lookup/upload request envelope (`#40`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReapiCasEnvelope {
    pub instance_name: String,
    pub operation: ReapiCasOperation,
    pub rpc_method: String,
    pub action: ReapiActionDigest,
    pub blob_digests: Vec<ReapiDigest>,
    pub envelope_digest: ReapiDigest,
}

/// Partitions frontend modules across `worker_count` shards using deterministic
/// Longest-Processing-Time-First (LPT) scheduling (`#40`).
///
/// Guarantees:
///
///   100% permutation-invariant: identical module sets in any input order
///   produce bit-identical shards and `plan_digest`.
///
///   Zero linear `.find()` scans: deduplication uses a `BTreeMap` keyed by
///   normalized module path, and shard selection uses a `BTreeSet` priority
///   queue keyed by `(total_cost_units, shard_index)`.
pub fn partition_modules_for_parallel_frontend(
    modules: &[FrontendModuleUnit],
    worker_count: usize,
    compiler_version: &str,
    target_triple: &str,
) -> Result<FrontendShardPlan, FastBuildError> {
    if worker_count == 0 {
        return Err(FastBuildError::InvalidNumericParameter {
            field: "worker_count".to_owned(),
            value: 0,
        });
    }
    if compiler_version.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "compiler_version".to_owned(),
        });
    }
    if target_triple.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "target_triple".to_owned(),
        });
    }

    // Canonicalize and deduplicate module paths deterministically.
    let mut canonical_by_path: BTreeMap<String, FrontendModuleUnit> = BTreeMap::new();
    for unit in modules {
        let norm_path = normalize_rel_path(&unit.module_path);
        if norm_path.is_empty() {
            return Err(FastBuildError::EmptyIdentifier {
                field: "module_path".to_owned(),
            });
        }
        let mut cleaned = unit.clone();
        cleaned.module_path = norm_path.clone();
        if canonical_by_path
            .insert(norm_path.clone(), cleaned)
            .is_some()
        {
            return Err(FastBuildError::DuplicateModulePath {
                module_path: norm_path,
            });
        }
    }

    let effective_workers = if canonical_by_path.is_empty() {
        1
    } else {
        worker_count.min(canonical_by_path.len())
    };

    // Sort descending by effective cost, tie-breaking ascending by canonical path.
    let mut lpt_order: Vec<&FrontendModuleUnit> = canonical_by_path.values().collect();
    lpt_order.sort_by(|a, b| {
        let cost_a = a.estimated_cost_units.max(1);
        let cost_b = b.estimated_cost_units.max(1);
        cost_b
            .cmp(&cost_a)
            .then_with(|| a.module_path.cmp(&b.module_path))
    });

    // Priority queue of (current_shard_cost, shard_index) in a BTreeSet.
    let mut shard_queue: BTreeSet<(u64, usize)> = BTreeSet::new();
    let mut shard_units: Vec<Vec<&FrontendModuleUnit>> = Vec::with_capacity(effective_workers);
    let mut shard_costs: Vec<u64> = vec![0; effective_workers];
    let mut shard_bytes: Vec<u64> = vec![0; effective_workers];

    for idx in 0..effective_workers {
        shard_queue.insert((0, idx));
        shard_units.push(Vec::new());
    }

    for unit in lpt_order {
        if let Some((current_cost, shard_idx)) = shard_queue.pop_first() {
            let unit_cost = unit.estimated_cost_units.max(1);
            let next_cost = current_cost.saturating_add(unit_cost);
            shard_costs[shard_idx] = next_cost;
            shard_bytes[shard_idx] = shard_bytes[shard_idx].saturating_add(unit.byte_len);
            shard_units[shard_idx].push(unit);
            shard_queue.insert((next_cost, shard_idx));
        }
    }

    let mut shards: Vec<FrontendShard> = Vec::with_capacity(effective_workers);
    let mut plan_material = Vec::new();
    push_len_prefixed(&mut plan_material, FRONTEND_SHARD_DOMAIN);
    push_len_prefixed(&mut plan_material, compiler_version.trim().as_bytes());
    push_len_prefixed(&mut plan_material, target_triple.trim().as_bytes());
    plan_material.extend_from_slice(&(effective_workers as u64).to_le_bytes());

    let mut max_cost = 0u64;
    let mut min_cost = u64::MAX;

    for shard_idx in 0..effective_workers {
        // Canonicalize intra-shard module ordering lexicographically by path.
        shard_units[shard_idx].sort_by(|a, b| a.module_path.cmp(&b.module_path));

        let mut shard_buf = Vec::new();
        push_len_prefixed(&mut shard_buf, FRONTEND_SHARD_DOMAIN);
        shard_buf.extend_from_slice(&(shard_idx as u64).to_le_bytes());
        push_len_prefixed(&mut shard_buf, compiler_version.trim().as_bytes());
        push_len_prefixed(&mut shard_buf, target_triple.trim().as_bytes());

        let mut module_paths = Vec::with_capacity(shard_units[shard_idx].len());
        for unit in &shard_units[shard_idx] {
            module_paths.push(unit.module_path.clone());
            push_len_prefixed(&mut shard_buf, unit.module_path.as_bytes());
            push_len_prefixed(&mut shard_buf, unit.source_sha256_hex.as_bytes());
            shard_buf.extend_from_slice(&unit.byte_len.to_le_bytes());
            shard_buf.extend_from_slice(&(unit.imported_modules.len() as u64).to_le_bytes());
            for imp in &unit.imported_modules {
                push_len_prefixed(&mut shard_buf, imp.as_bytes());
            }
        }

        let shard_digest = ReapiDigest::from_bytes(&shard_buf);
        let cost = shard_costs[shard_idx];
        max_cost = max_cost.max(cost);
        min_cost = min_cost.min(cost);

        push_len_prefixed(&mut plan_material, shard_digest.hash.as_bytes());
        plan_material.extend_from_slice(&shard_digest.size_bytes.to_le_bytes());

        shards.push(FrontendShard {
            shard_index: shard_idx,
            module_paths,
            total_cost_units: cost,
            total_bytes: shard_bytes[shard_idx],
            shard_digest,
        });
    }

    if canonical_by_path.is_empty() {
        min_cost = 0;
    }

    let plan_digest = ReapiDigest::from_bytes(&plan_material);

    Ok(FrontendShardPlan {
        worker_count: effective_workers,
        compiler_version: compiler_version.trim().to_owned(),
        target_triple: target_triple.trim().to_owned(),
        shards,
        plan_digest,
        max_shard_cost_units: max_cost,
        min_shard_cost_units: min_cost,
    })
}

/// Computes a deterministic REAPI v2 [`ReapiActionDigest`] for a frontend shard (`#40`).
pub fn build_reapi_action_digest(
    shard: &FrontendShard,
    compiler_version: &str,
    target_triple: &str,
    extra_flags: &[String],
    platform_properties: &BTreeMap<String, String>,
) -> Result<ReapiActionDigest, FastBuildError> {
    if compiler_version.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "compiler_version".to_owned(),
        });
    }
    if target_triple.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "target_triple".to_owned(),
        });
    }

    let mut normalized_flags: Vec<String> = extra_flags
        .iter()
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty())
        .collect();
    normalized_flags.sort();

    let mut cmd_buf = Vec::new();
    push_len_prefixed(&mut cmd_buf, REAPI_COMMAND_DOMAIN);
    push_len_prefixed(&mut cmd_buf, b"giftc");
    push_len_prefixed(&mut cmd_buf, compiler_version.trim().as_bytes());
    push_len_prefixed(&mut cmd_buf, target_triple.trim().as_bytes());
    cmd_buf.extend_from_slice(&(normalized_flags.len() as u64).to_le_bytes());
    for flag in &normalized_flags {
        push_len_prefixed(&mut cmd_buf, flag.as_bytes());
    }
    cmd_buf.extend_from_slice(&(platform_properties.len() as u64).to_le_bytes());
    for (k, v) in platform_properties {
        push_len_prefixed(&mut cmd_buf, k.as_bytes());
        push_len_prefixed(&mut cmd_buf, v.as_bytes());
    }
    let command_digest = ReapiDigest::from_bytes(&cmd_buf);

    let mut root_buf = Vec::new();
    push_len_prefixed(&mut root_buf, REAPI_INPUT_ROOT_DOMAIN);
    push_len_prefixed(&mut root_buf, shard.shard_digest.hash.as_bytes());
    root_buf.extend_from_slice(&shard.shard_digest.size_bytes.to_le_bytes());
    root_buf.extend_from_slice(&(shard.module_paths.len() as u64).to_le_bytes());
    for path in &shard.module_paths {
        push_len_prefixed(&mut root_buf, path.as_bytes());
    }
    let input_root_digest = ReapiDigest::from_bytes(&root_buf);

    let mut action_buf = Vec::new();
    push_len_prefixed(&mut action_buf, REAPI_ACTION_DOMAIN);
    push_len_prefixed(&mut action_buf, command_digest.hash.as_bytes());
    action_buf.extend_from_slice(&command_digest.size_bytes.to_le_bytes());
    push_len_prefixed(&mut action_buf, input_root_digest.hash.as_bytes());
    action_buf.extend_from_slice(&input_root_digest.size_bytes.to_le_bytes());
    let action_digest = ReapiDigest::from_bytes(&action_buf);

    Ok(ReapiActionDigest {
        action_digest,
        command_digest,
        input_root_digest,
        platform_properties: platform_properties.clone(),
        do_not_cache: false,
    })
}

/// Constructs a canonical REAPI v2 remote CAS lookup/upload envelope (`#40`).
pub fn build_reapi_cas_envelope(
    instance_name: &str,
    operation: ReapiCasOperation,
    action: ReapiActionDigest,
    blob_digests: &[ReapiDigest],
) -> Result<ReapiCasEnvelope, FastBuildError> {
    if instance_name.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "instance_name".to_owned(),
        });
    }

    // Deduplicate and sort blob digests deterministically via BTreeSet.
    let dedup_blobs: BTreeSet<ReapiDigest> = blob_digests.iter().cloned().collect();
    let sorted_blobs: Vec<ReapiDigest> = dedup_blobs.into_iter().collect();

    let rpc_method = operation.rpc_method().to_owned();
    let mut env_buf = Vec::new();
    push_len_prefixed(&mut env_buf, instance_name.trim().as_bytes());
    push_len_prefixed(&mut env_buf, rpc_method.as_bytes());
    push_len_prefixed(&mut env_buf, action.action_digest.hash.as_bytes());
    env_buf.extend_from_slice(&action.action_digest.size_bytes.to_le_bytes());
    env_buf.extend_from_slice(&(sorted_blobs.len() as u64).to_le_bytes());
    for blob in &sorted_blobs {
        push_len_prefixed(&mut env_buf, blob.hash.as_bytes());
        env_buf.extend_from_slice(&blob.size_bytes.to_le_bytes());
    }
    let envelope_digest = ReapiDigest::from_bytes(&env_buf);

    Ok(ReapiCasEnvelope {
        instance_name: instance_name.trim().to_owned(),
        operation,
        rpc_method,
        action,
        blob_digests: sorted_blobs,
        envelope_digest,
    })
}

// ============================================================================
// Dimension #41: Effect-Row Dependency Tree-Shaker & Native Binary Size Gate
// ============================================================================

/// Host runtime dependency tier derived from active effect rows (`#41`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RuntimeTier {
    /// Zero external crates (`Pure`, `Console`, `Fs`, `Clock`, `Config`, `Args`, `Exit`).
    Tier0Cli,
    /// Macro-free codec tier (`Codec`).
    Tier1Codec,
    /// Synchronous deterministic simulation runtime (`Dst`, `Sim`).
    Tier2Sim,
    /// Per-effect opt-in async/network/database wheels (`HttpServer`, `DbPg`, `Tls`, etc.).
    Tier3Async,
}

/// Descriptor for a single `One-Best-Default` runtime wheel (`#41`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WheelSpec {
    pub wheel_id: String,
    pub crate_name: String,
    pub version: String,
    /// Effect rows that activate this wheel; empty means unconditionally required base axioms.
    pub trigger_effects: BTreeSet<String>,
    pub tier: RuntimeTier,
    pub estimated_native_lto_bytes: u64,
    pub estimated_wasm_lto_bytes: u64,
    pub wasm_compatible: bool,
    pub uses_proc_macro: bool,
}

/// Deterministic output of [`tree_shake_wheels_by_effects`] (`#41`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TreeShakeReport {
    pub active_effects: BTreeSet<String>,
    pub retained_wheels: BTreeMap<String, WheelSpec>,
    pub pruned_wheel_ids: BTreeSet<String>,
    pub max_tier: RuntimeTier,
    pub estimated_native_lto_bytes: u64,
    pub estimated_wasm_lto_bytes: u64,
    pub direct_rustc_bypass_eligible: bool,
    pub all_retained_wasm_compatible: bool,
}

/// Target binary class evaluated by [`BinarySizeBudgetGate`] (`#41`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BinarySizeTarget {
    NativeLto,
    WasmLto,
}

/// Fail-closed LTO native & Wasm binary size ceiling gate (`#41`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinarySizeBudgetGate {
    pub native_lto_max_bytes: u64,
    pub wasm_lto_max_bytes: u64,
    pub enforce_zero_proc_macros: bool,
}

impl Default for BinarySizeBudgetGate {
    fn default() -> Self {
        Self {
            native_lto_max_bytes: DEFAULT_NATIVE_LTO_CEILING_BYTES,
            wasm_lto_max_bytes: DEFAULT_WASM_LTO_CEILING_BYTES,
            enforce_zero_proc_macros: true,
        }
    }
}

/// Verdict returned by [`BinarySizeBudgetGate::evaluate`] (`#41`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BinarySizeGateVerdict {
    pub passed: bool,
    pub target: BinarySizeTarget,
    pub actual_bytes: u64,
    pub budget_bytes: u64,
    pub headroom_bytes: u64,
    pub overflow_bytes: u64,
    pub diagnostic_code: Option<String>,
}

impl BinarySizeBudgetGate {
    /// Evaluates an observed or estimated binary size against the configured
    /// native or Wasm LTO byte ceiling.
    pub fn evaluate(&self, target: BinarySizeTarget, actual_bytes: u64) -> BinarySizeGateVerdict {
        let (budget_bytes, overflow_code) = match target {
            BinarySizeTarget::NativeLto => {
                (self.native_lto_max_bytes, ERR_BUILD_SIZE_NATIVE_OVERFLOW)
            }
            BinarySizeTarget::WasmLto => (self.wasm_lto_max_bytes, ERR_BUILD_SIZE_WASM_OVERFLOW),
        };
        if actual_bytes <= budget_bytes {
            BinarySizeGateVerdict {
                passed: true,
                target,
                actual_bytes,
                budget_bytes,
                headroom_bytes: budget_bytes.saturating_sub(actual_bytes),
                overflow_bytes: 0,
                diagnostic_code: None,
            }
        } else {
            BinarySizeGateVerdict {
                passed: false,
                target,
                actual_bytes,
                budget_bytes,
                headroom_bytes: 0,
                overflow_bytes: actual_bytes.saturating_sub(budget_bytes),
                diagnostic_code: Some(overflow_code.to_owned()),
            }
        }
    }
}

/// Returns the canonical `One-Best-Default` wheel catalog indexed by `wheel_id` (`#41`).
pub fn default_one_best_wheel_catalog() -> BTreeMap<String, WheelSpec> {
    let entries = [
        (
            "core-axioms",
            "gift-core-axioms",
            "0.1",
            &[][..],
            RuntimeTier::Tier0Cli,
            18_432,
            6_144,
            true,
            false,
        ),
        (
            "rt-cli",
            "gift-host-rt-cli",
            "0.1",
            &["Console", "Fs", "Clock", "Config", "Args", "Exit"][..],
            RuntimeTier::Tier0Cli,
            32_768,
            8_192,
            true,
            false,
        ),
        (
            "rt-codec",
            "gift-codec",
            "0.1",
            &["Codec", "Json", "Cbor"][..],
            RuntimeTier::Tier1Codec,
            40_960,
            12_288,
            true,
            false,
        ),
        (
            "rt-sim",
            "gift-host-rt-sim",
            "0.1",
            &["Dst", "Sim"][..],
            RuntimeTier::Tier2Sim,
            98_304,
            24_576,
            true,
            false,
        ),
        (
            "rt-http-server",
            "axum",
            "0.8",
            &["HttpServer", "NetListen"][..],
            RuntimeTier::Tier3Async,
            620_000,
            0,
            false,
            false,
        ),
        (
            "rt-http-client",
            "gift-http-client",
            "0.1",
            &["HttpClient", "NetConnect"][..],
            RuntimeTier::Tier3Async,
            410_000,
            28_672,
            true,
            false,
        ),
        (
            "rt-db-pg",
            "sqlx-postgres",
            "0.8",
            &["DbPg", "Sql"][..],
            RuntimeTier::Tier3Async,
            780_000,
            0,
            false,
            false,
        ),
        (
            "rt-durable",
            "gift-durable-wal",
            "0.1",
            &["Durable", "Cps", "Outbox"][..],
            RuntimeTier::Tier3Async,
            245_760,
            0,
            false,
            false,
        ),
        (
            "rt-tls",
            "rustls",
            "0.23",
            &["Tls", "Https"][..],
            RuntimeTier::Tier3Async,
            540_000,
            0,
            false,
            false,
        ),
        (
            "rt-observe",
            "tracing-core",
            "0.1",
            &["Observe", "Trace", "Metrics"][..],
            RuntimeTier::Tier3Async,
            115_000,
            BUF_CAP_16K,
            true,
            false,
        ),
    ];

    let mut catalog = BTreeMap::new();
    for (
        wheel_id,
        crate_name,
        version,
        triggers,
        tier,
        native_bytes,
        wasm_bytes,
        wasm_compat,
        proc_macro,
    ) in entries
    {
        let trigger_effects: BTreeSet<String> =
            triggers.iter().map(|eff| (*eff).to_owned()).collect();
        catalog.insert(
            wheel_id.to_owned(),
            WheelSpec {
                wheel_id: wheel_id.to_owned(),
                crate_name: crate_name.to_owned(),
                version: version.to_owned(),
                trigger_effects,
                tier,
                estimated_native_lto_bytes: native_bytes,
                estimated_wasm_lto_bytes: wasm_bytes,
                wasm_compatible: wasm_compat,
                uses_proc_macro: proc_macro,
            },
        );
    }
    catalog
}

/// Prunes unused `One-Best-Default` wheels strictly from `active_effects` (`#41`).
///
/// A wheel is retained iff:
///
///   its `trigger_effects` set is empty (unconditional minimal axioms), OR
///
///   its `trigger_effects` intersects `active_effects` (via `BTreeSet::is_disjoint`).
///
/// Tier-0 direct `rustc` bypass is eligible iff `max_tier == RuntimeTier::Tier0Cli`
/// and `!has_zone_a`.
pub fn tree_shake_wheels_by_effects(
    active_effects: &BTreeSet<String>,
    catalog: &BTreeMap<String, WheelSpec>,
    has_zone_a: bool,
) -> TreeShakeReport {
    let mut retained_wheels = BTreeMap::new();
    let mut pruned_wheel_ids = BTreeSet::new();
    let mut max_tier = RuntimeTier::Tier0Cli;
    let mut estimated_native_lto_bytes = 0u64;
    let mut estimated_wasm_lto_bytes = 0u64;
    let mut all_retained_wasm_compatible = true;

    for (wheel_id, spec) in catalog {
        let needed =
            spec.trigger_effects.is_empty() || !spec.trigger_effects.is_disjoint(active_effects);
        if needed {
            if spec.tier > max_tier {
                max_tier = spec.tier;
            }
            estimated_native_lto_bytes =
                estimated_native_lto_bytes.saturating_add(spec.estimated_native_lto_bytes);
            estimated_wasm_lto_bytes =
                estimated_wasm_lto_bytes.saturating_add(spec.estimated_wasm_lto_bytes);
            if !spec.wasm_compatible {
                all_retained_wasm_compatible = false;
            }
            retained_wheels.insert(wheel_id.clone(), spec.clone());
        } else {
            pruned_wheel_ids.insert(wheel_id.clone());
        }
    }

    let direct_rustc_bypass_eligible = max_tier == RuntimeTier::Tier0Cli && !has_zone_a;

    TreeShakeReport {
        active_effects: active_effects.clone(),
        retained_wheels,
        pruned_wheel_ids,
        max_tier,
        estimated_native_lto_bytes,
        estimated_wasm_lto_bytes,
        direct_rustc_bypass_eligible,
        all_retained_wasm_compatible,
    }
}

// ============================================================================
// Dimension #42: Per-Package `.rlib` Workspace Emission & `GFI1` Early-Cutoff
// ============================================================================

/// Exported public function/item signature tracked by `GFI1` (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageExportSignature {
    pub item_name: String,
    pub signature_canonical: String,
    pub effect_row: BTreeSet<String>,
    pub contract_clauses: Vec<String>,
}

/// Package source unit separating exported API surface from private bodies (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageSourceUnit {
    pub package_name: String,
    pub version: String,
    pub direct_deps: BTreeSet<String>,
    pub public_exports: BTreeMap<String, PackageExportSignature>,
    pub public_types: BTreeMap<String, String>,
    pub private_bodies: BTreeMap<String, String>,
}

/// Canonical 4-hash `GFI1` interface stub + isolated private body digest (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gfi1InterfaceStub {
    pub magic: [u8; 4],
    pub version: u16,
    pub package_name: String,
    pub pub_signatures_hash: String,
    pub pub_types_hash: String,
    pub pub_effects_hash: String,
    pub pub_contracts_hash: String,
    pub gfi1_interface_hash_hex: String,
    pub private_body_hash_hex: String,
}

/// Planned per-package `.rlib` + `.gift_iface` artifact entry (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageRlibArtifact {
    pub package_name: String,
    pub rlib_rel_path: String,
    pub gfi1_rel_path: String,
    pub direct_deps: BTreeSet<String>,
    pub gfi1_stub: Gfi1InterfaceStub,
}

/// Deterministic workspace `.rlib` DAG emission plan (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceRlibPlan {
    pub topo_order: Vec<String>,
    pub packages: BTreeMap<String, PackageRlibArtifact>,
    pub workspace_graph_digest: String,
}

/// Result of `GFI1` early-cutoff incremental rebuild analysis (`#42`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Gfi1EarlyCutoffReport {
    /// Packages that must recompile their `.rlib`.
    pub rebuilt_packages: BTreeSet<String>,
    /// Downstream dependents of edited packages that were skipped because
    /// upstream `gfi1_interface_hash_hex` remained identical.
    pub early_cutoff_skipped_packages: BTreeSet<String>,
    /// Packages completely unaffected by any edit.
    pub unchanged_packages: BTreeSet<String>,
    /// Packages whose public `GFI1` interface hash changed (or were newly added).
    pub interface_changed_packages: BTreeSet<String>,
    /// Packages whose private body changed while `GFI1` interface hash stayed identical.
    pub private_only_changed_packages: BTreeSet<String>,
}

/// Computes the 4-hash [`Gfi1InterfaceStub`] for a single package (`#42`).
///
/// Private function bodies are hashed exclusively into `private_body_hash_hex`
/// and NEVER mixed into `gfi1_interface_hash_hex`.
pub fn compute_gfi1_interface_stub(unit: &PackageSourceUnit) -> Gfi1InterfaceStub {
    let mut sig_buf = Vec::new();
    let mut eff_buf = Vec::new();
    let mut contract_buf = Vec::new();

    for (name, export) in &unit.public_exports {
        push_len_prefixed(&mut sig_buf, name.as_bytes());
        push_len_prefixed(&mut sig_buf, export.signature_canonical.as_bytes());

        push_len_prefixed(&mut eff_buf, name.as_bytes());
        eff_buf.extend_from_slice(&(export.effect_row.len() as u64).to_le_bytes());
        for eff in &export.effect_row {
            push_len_prefixed(&mut eff_buf, eff.as_bytes());
        }

        push_len_prefixed(&mut contract_buf, name.as_bytes());
        contract_buf.extend_from_slice(&(export.contract_clauses.len() as u64).to_le_bytes());
        for clause in &export.contract_clauses {
            push_len_prefixed(&mut contract_buf, clause.as_bytes());
        }
    }

    let mut type_buf = Vec::new();
    for (ty_name, ty_def) in &unit.public_types {
        push_len_prefixed(&mut type_buf, ty_name.as_bytes());
        push_len_prefixed(&mut type_buf, ty_def.as_bytes());
    }

    let pub_signatures_hash = sha256_hex(b"gift.gfi1.sigs.v1\0", &sig_buf);
    let pub_types_hash = sha256_hex(b"gift.gfi1.types.v1\0", &type_buf);
    let pub_effects_hash = sha256_hex(b"gift.gfi1.effects.v1\0", &eff_buf);
    let pub_contracts_hash = sha256_hex(b"gift.gfi1.contracts.v1\0", &contract_buf);

    let mut iface_buf = Vec::new();
    iface_buf.extend_from_slice(&GFI1_STUB_MAGIC);
    iface_buf.extend_from_slice(&GFI1_STUB_VERSION.to_le_bytes());
    push_len_prefixed(&mut iface_buf, unit.package_name.as_bytes());
    push_len_prefixed(&mut iface_buf, pub_signatures_hash.as_bytes());
    push_len_prefixed(&mut iface_buf, pub_types_hash.as_bytes());
    push_len_prefixed(&mut iface_buf, pub_effects_hash.as_bytes());
    push_len_prefixed(&mut iface_buf, pub_contracts_hash.as_bytes());
    let gfi1_interface_hash_hex = sha256_hex(GFI1_INTERFACE_DOMAIN, &iface_buf);

    let mut priv_buf = Vec::new();
    push_len_prefixed(&mut priv_buf, unit.package_name.as_bytes());
    for (fn_name, body_src) in &unit.private_bodies {
        push_len_prefixed(&mut priv_buf, fn_name.as_bytes());
        push_len_prefixed(&mut priv_buf, body_src.as_bytes());
    }
    let private_body_hash_hex = sha256_hex(GFI1_PRIVATE_BODY_DOMAIN, &priv_buf);

    Gfi1InterfaceStub {
        magic: GFI1_STUB_MAGIC,
        version: GFI1_STUB_VERSION,
        package_name: unit.package_name.clone(),
        pub_signatures_hash,
        pub_types_hash,
        pub_effects_hash,
        pub_contracts_hash,
        gfi1_interface_hash_hex,
        private_body_hash_hex,
    }
}

/// Builds a deterministic per-package `.rlib` topological emission plan (`#42`).
///
/// Rejects missing dependencies (`ERR_BUILD_PKG_MISSING_DEP`) and dependency
/// cycles (`ERR_BUILD_PKG_CYCLE`) fail-closed.
pub fn plan_workspace_rlib_emission(
    packages: &BTreeMap<String, PackageSourceUnit>,
) -> Result<WorkspaceRlibPlan, FastBuildError> {
    let mut in_degree: BTreeMap<String, usize> = BTreeMap::new();
    let mut dependents: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for pkg_name in packages.keys() {
        if pkg_name.trim().is_empty() {
            return Err(FastBuildError::EmptyIdentifier {
                field: "package_name".to_owned(),
            });
        }
        in_degree.insert(pkg_name.clone(), 0);
        dependents.insert(pkg_name.clone(), BTreeSet::new());
    }

    for (pkg_name, unit) in packages {
        for dep in &unit.direct_deps {
            if !packages.contains_key(dep) {
                return Err(FastBuildError::MissingPackageDependency {
                    package: pkg_name.clone(),
                    dependency: dep.clone(),
                });
            }
            if let Some(deg) = in_degree.get_mut(pkg_name) {
                *deg += 1;
            }
            if let Some(rev) = dependents.get_mut(dep) {
                rev.insert(pkg_name.clone());
            }
        }
    }

    let mut ready: BTreeSet<String> = BTreeSet::new();
    for (pkg_name, &deg) in &in_degree {
        if deg == 0 {
            ready.insert(pkg_name.clone());
        }
    }

    let mut topo_order = Vec::with_capacity(packages.len());
    while let Some(next_pkg) = ready.pop_first() {
        topo_order.push(next_pkg.clone());
        if let Some(rev_deps) = dependents.get(&next_pkg) {
            for dep_pkg in rev_deps {
                if let Some(deg) = in_degree.get_mut(dep_pkg) {
                    *deg = deg.saturating_sub(1);
                    if *deg == 0 {
                        ready.insert(dep_pkg.clone());
                    }
                }
            }
        }
    }

    if topo_order.len() != packages.len() {
        let remaining_packages: Vec<String> = in_degree
            .into_iter()
            .filter_map(|(name, deg)| if deg > 0 { Some(name) } else { None })
            .collect();
        return Err(FastBuildError::CyclicPackageGraph { remaining_packages });
    }

    let mut artifacts = BTreeMap::new();
    let mut graph_buf = Vec::new();
    for pkg_name in &topo_order {
        if let Some(unit) = packages.get(pkg_name) {
            let stub = compute_gfi1_interface_stub(unit);
            let sanitized = pkg_name.replace('-', "_");
            let rlib_rel_path = format!("target/rlib/lib{sanitized}.rlib");
            let gfi1_rel_path = format!("target/iface/{sanitized}.gift_iface");

            push_len_prefixed(&mut graph_buf, pkg_name.as_bytes());
            push_len_prefixed(&mut graph_buf, stub.gfi1_interface_hash_hex.as_bytes());
            push_len_prefixed(&mut graph_buf, stub.private_body_hash_hex.as_bytes());

            artifacts.insert(
                pkg_name.clone(),
                PackageRlibArtifact {
                    package_name: pkg_name.clone(),
                    rlib_rel_path,
                    gfi1_rel_path,
                    direct_deps: unit.direct_deps.clone(),
                    gfi1_stub: stub,
                },
            );
        }
    }

    let workspace_graph_digest = sha256_hex(WORKSPACE_RLIB_GRAPH_DOMAIN, &graph_buf);

    Ok(WorkspaceRlibPlan {
        topo_order,
        packages: artifacts,
        workspace_graph_digest,
    })
}

/// Computes `GFI1` early-cutoff incremental rebuild decisions across two
/// consecutive [`WorkspaceRlibPlan`] snapshots (`#42`).
///
/// Invariant proven by construction:
///
///   If package `P` changes only `private_body_hash_hex` (preserving
///   `gfi1_interface_hash_hex`), `P` is placed in `rebuilt_packages` and
///   `private_only_changed_packages`, while every downstream package `D`
///   transitively depending on `P` (whose own sources and upstream interfaces
///   are unchanged) is placed in `early_cutoff_skipped_packages` rather than
///   `rebuilt_packages`.
///
///   If package `P` changes `gfi1_interface_hash_hex` (or its direct dep set),
///   `P` and all transitive dependents of `P` are placed in `rebuilt_packages`.
pub fn compute_gfi1_early_cutoff(
    previous: &WorkspaceRlibPlan,
    current: &WorkspaceRlibPlan,
) -> Gfi1EarlyCutoffReport {
    let mut rebuilt_packages = BTreeSet::new();
    let mut early_cutoff_skipped_packages = BTreeSet::new();
    let mut unchanged_packages = BTreeSet::new();
    let mut interface_changed_packages = BTreeSet::new();
    let mut private_only_changed_packages = BTreeSet::new();

    // Tracks packages that transitively depend on any edited package (interface or private).
    let mut has_any_upstream_edit: BTreeSet<String> = BTreeSet::new();
    // Tracks packages that transitively depend on an upstream interface change.
    let mut has_upstream_interface_change: BTreeSet<String> = BTreeSet::new();

    for pkg_name in &current.topo_order {
        let Some(curr_art) = current.packages.get(pkg_name) else {
            continue;
        };

        let mut upstream_iface_changed = false;
        let mut upstream_any_edited = false;
        for dep in &curr_art.direct_deps {
            if interface_changed_packages.contains(dep)
                || has_upstream_interface_change.contains(dep)
            {
                upstream_iface_changed = true;
            }
            if rebuilt_packages.contains(dep) || has_any_upstream_edit.contains(dep) {
                upstream_any_edited = true;
            }
        }

        if upstream_iface_changed {
            has_upstream_interface_change.insert(pkg_name.clone());
        }
        if upstream_any_edited {
            has_any_upstream_edit.insert(pkg_name.clone());
        }

        let (self_iface_changed, self_private_changed) = match previous.packages.get(pkg_name) {
            None => (true, false),
            Some(prev_art) => {
                let deps_changed = prev_art.direct_deps != curr_art.direct_deps;
                let iface_changed = deps_changed
                    || prev_art.gfi1_stub.gfi1_interface_hash_hex
                        != curr_art.gfi1_stub.gfi1_interface_hash_hex;
                let priv_changed = prev_art.gfi1_stub.private_body_hash_hex
                    != curr_art.gfi1_stub.private_body_hash_hex;
                (iface_changed, !iface_changed && priv_changed)
            }
        };

        if self_iface_changed {
            interface_changed_packages.insert(pkg_name.clone());
            rebuilt_packages.insert(pkg_name.clone());
        } else if upstream_iface_changed {
            rebuilt_packages.insert(pkg_name.clone());
        } else if self_private_changed {
            private_only_changed_packages.insert(pkg_name.clone());
            rebuilt_packages.insert(pkg_name.clone());
        } else if upstream_any_edited {
            // Upstream rebuilt its private body only, preserving its GFI1 hash:
            // early-cutoff skips rebuilding this downstream package.
            early_cutoff_skipped_packages.insert(pkg_name.clone());
        } else {
            unchanged_packages.insert(pkg_name.clone());
        }
    }

    Gfi1EarlyCutoffReport {
        rebuilt_packages,
        early_cutoff_skipped_packages,
        unchanged_packages,
        interface_changed_packages,
        private_only_changed_packages,
    }
}


// ============================================================================
// Phase I: Cross-Process `GFI1` Incremental Cache & Fingerprint Verification
// ============================================================================

/// Canonical schema identifier for cross-process `GFI1` incremental build caches.
pub const GFI1_CACHE_SCHEMA_V1: &str = "gift.incremental.cache.v1";

/// Magic header for cross-process `GFI1` incremental cache envelopes.
pub const GFI1_CACHE_MAGIC: [u8; 4] = *b"GFIC";

/// Format version for cross-process `GFI1` incremental cache envelopes.
pub const GFI1_CACHE_VERSION: u16 = 1;

/// Domain separation prefix for cross-process cache fingerprints.
pub const CROSS_PROCESS_FINGERPRINT_DOMAIN: &[u8] = b"gift.incremental.cross_process_fp.v1\0";

/// Domain separation prefix for cross-process cache envelope integrity digests.
pub const CROSS_PROCESS_ENVELOPE_DOMAIN: &[u8] = b"gift.incremental.envelope.v1\0";

/// Fail-closed size ceiling (64 MiB) for reading a persisted incremental cache file.
pub const MAX_INCREMENTAL_CACHE_BYTES: u64 = 64 * 1024 * 1024;

/// Cross-process fingerprint binding a cached [`WorkspaceRlibPlan`] to its exact
/// compiler toolchain, target triple, build profile, and workspace graph digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossProcessCacheFingerprint {
    pub compiler_version: String,
    pub target_triple: String,
    pub profile_key: String,
    pub workspace_graph_digest: String,
    pub fingerprint_sha256_hex: String,
}

/// Persisted cross-process `GFI1` incremental cache envelope protected by a
/// domain-separated SHA-256 integrity digest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrossProcessCacheEnvelope {
    pub schema: String,
    pub magic: [u8; 4],
    pub version: u16,
    pub fingerprint: CrossProcessCacheFingerprint,
    pub plan: WorkspaceRlibPlan,
    pub envelope_sha256_hex: String,
}

/// Errors encountered while reading, verifying, or writing a cross-process incremental cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrossProcessCacheError {
    IoFailure { detail: String },
    CorruptEncoding { detail: String },
    SchemaMismatch { expected: String, actual: String },
    DigestMismatch { expected: String, actual: String },
    FingerprintMismatch { reason: String },
}

impl fmt::Display for CrossProcessCacheError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IoFailure { detail } => write!(f, "incremental cache I/O failure: {detail}"),
            Self::CorruptEncoding { detail } => {
                write!(f, "corrupt incremental cache payload: {detail}")
            }
            Self::SchemaMismatch { expected, actual } => write!(
                f,
                "incremental cache schema mismatch: expected `{expected}`, got `{actual}`"
            ),
            Self::DigestMismatch { expected, actual } => write!(
                f,
                "incremental cache digest mismatch: expected `{expected}`, got `{actual}`"
            ),
            Self::FingerprintMismatch { reason } => {
                write!(f, "cross-process cache fingerprint mismatch: {reason}")
            }
        }
    }
}

impl Error for CrossProcessCacheError {}

/// Outcome of loading and verifying a persisted cross-process incremental cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CacheLoadOutcome {
    /// Cache verified cleanly and matched the active cross-process fingerprint.
    Hit {
        plan: WorkspaceRlibPlan,
        fingerprint: CrossProcessCacheFingerprint,
    },
    /// Cache was absent or belonged to a different compiler/target/profile.
    Invalidated { reason: String },
    /// Cache file was truncated, malformed, or tampered; caller must fall back to a cold rebuild.
    RecoveredFromCorruption { reason: String },
}

/// Result of running a cross-process incremental `GFI1` early-cutoff plan against a cache path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrossProcessIncrementalResult {
    pub plan: WorkspaceRlibPlan,
    pub report: Gfi1EarlyCutoffReport,
    pub cache_hit: bool,
    pub recovered_from_corruption: bool,
    pub invalidation_reason: Option<String>,
    pub fingerprint: CrossProcessCacheFingerprint,
}

/// Computes a deterministic cross-process cache fingerprint over
/// `(compiler_version, target_triple, profile_key, workspace_graph_digest)`.
pub fn compute_cross_process_fingerprint(
    compiler_version: &str,
    target_triple: &str,
    profile_key: &str,
    workspace_graph_digest: &str,
) -> Result<CrossProcessCacheFingerprint, FastBuildError> {
    if compiler_version.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "compiler_version".to_owned(),
        });
    }
    if target_triple.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "target_triple".to_owned(),
        });
    }
    if profile_key.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "profile_key".to_owned(),
        });
    }
    if workspace_graph_digest.trim().is_empty() {
        return Err(FastBuildError::EmptyIdentifier {
            field: "workspace_graph_digest".to_owned(),
        });
    }

    let mut buf = Vec::new();
    push_len_prefixed(&mut buf, compiler_version.as_bytes());
    push_len_prefixed(&mut buf, target_triple.as_bytes());
    push_len_prefixed(&mut buf, profile_key.as_bytes());
    push_len_prefixed(&mut buf, workspace_graph_digest.as_bytes());
    let fingerprint_sha256_hex = sha256_hex(CROSS_PROCESS_FINGERPRINT_DOMAIN, &buf);

    Ok(CrossProcessCacheFingerprint {
        compiler_version: compiler_version.to_owned(),
        target_triple: target_triple.to_owned(),
        profile_key: profile_key.to_owned(),
        workspace_graph_digest: workspace_graph_digest.to_owned(),
        fingerprint_sha256_hex,
    })
}

fn compute_envelope_digest(
    schema: &str,
    magic: [u8; 4],
    version: u16,
    fingerprint: &CrossProcessCacheFingerprint,
    plan: &WorkspaceRlibPlan,
) -> String {
    let mut buf = Vec::new();
    push_len_prefixed(&mut buf, schema.as_bytes());
    buf.extend_from_slice(&magic);
    buf.extend_from_slice(&version.to_le_bytes());
    push_len_prefixed(&mut buf, fingerprint.compiler_version.as_bytes());
    push_len_prefixed(&mut buf, fingerprint.target_triple.as_bytes());
    push_len_prefixed(&mut buf, fingerprint.profile_key.as_bytes());
    push_len_prefixed(&mut buf, fingerprint.workspace_graph_digest.as_bytes());
    push_len_prefixed(&mut buf, fingerprint.fingerprint_sha256_hex.as_bytes());
    push_len_prefixed(&mut buf, plan.workspace_graph_digest.as_bytes());
    buf.extend_from_slice(&(plan.topo_order.len() as u64).to_le_bytes());
    for pkg in &plan.topo_order {
        push_len_prefixed(&mut buf, pkg.as_bytes());
    }
    buf.extend_from_slice(&(plan.packages.len() as u64).to_le_bytes());
    for (pkg_name, art) in &plan.packages {
        push_len_prefixed(&mut buf, pkg_name.as_bytes());
        push_len_prefixed(&mut buf, art.rlib_rel_path.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_rel_path.as_bytes());
        buf.extend_from_slice(&(art.direct_deps.len() as u64).to_le_bytes());
        for dep in &art.direct_deps {
            push_len_prefixed(&mut buf, dep.as_bytes());
        }
        buf.extend_from_slice(&art.gfi1_stub.magic);
        buf.extend_from_slice(&art.gfi1_stub.version.to_le_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.package_name.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.pub_signatures_hash.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.pub_types_hash.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.pub_effects_hash.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.pub_contracts_hash.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.gfi1_interface_hash_hex.as_bytes());
        push_len_prefixed(&mut buf, art.gfi1_stub.private_body_hash_hex.as_bytes());
    }
    sha256_hex(CROSS_PROCESS_ENVELOPE_DOMAIN, &buf)
}

/// Builds a signed [`CrossProcessCacheEnvelope`] for `plan`.
pub fn build_cross_process_cache_envelope(
    compiler_version: &str,
    target_triple: &str,
    profile_key: &str,
    plan: WorkspaceRlibPlan,
) -> Result<CrossProcessCacheEnvelope, FastBuildError> {
    let fingerprint = compute_cross_process_fingerprint(
        compiler_version,
        target_triple,
        profile_key,
        &plan.workspace_graph_digest,
    )?;
    let envelope_sha256_hex = compute_envelope_digest(
        GFI1_CACHE_SCHEMA_V1,
        GFI1_CACHE_MAGIC,
        GFI1_CACHE_VERSION,
        &fingerprint,
        &plan,
    );
    Ok(CrossProcessCacheEnvelope {
        schema: GFI1_CACHE_SCHEMA_V1.to_owned(),
        magic: GFI1_CACHE_MAGIC,
        version: GFI1_CACHE_VERSION,
        fingerprint,
        plan,
        envelope_sha256_hex,
    })
}

/// Strictly decodes and verifies a persisted [`CrossProcessCacheEnvelope`] byte slice.
///
/// Rejects malformed JSON, bad magic/version/schema, structural DAG mismatches,
/// tampered `GFI1` stubs, tampered digests, and mismatched cross-process fingerprints.
pub fn verify_cross_process_cache_bytes(
    bytes: &[u8],
    expected_compiler_version: &str,
    expected_target_triple: &str,
    expected_profile_key: &str,
) -> Result<CrossProcessCacheEnvelope, CrossProcessCacheError> {
    let envelope: CrossProcessCacheEnvelope =
        serde_json::from_slice(bytes).map_err(|err| CrossProcessCacheError::CorruptEncoding {
            detail: format!("failed to parse cache JSON: {err}"),
        })?;

    if envelope.magic != GFI1_CACHE_MAGIC {
        return Err(CrossProcessCacheError::CorruptEncoding {
            detail: "invalid GFIC cache magic header".to_owned(),
        });
    }
    if envelope.version != GFI1_CACHE_VERSION {
        return Err(CrossProcessCacheError::SchemaMismatch {
            expected: format!("v{GFI1_CACHE_VERSION}"),
            actual: format!("v{}", envelope.version),
        });
    }
    if envelope.schema != GFI1_CACHE_SCHEMA_V1 {
        return Err(CrossProcessCacheError::SchemaMismatch {
            expected: GFI1_CACHE_SCHEMA_V1.to_owned(),
            actual: envelope.schema,
        });
    }
    if envelope.plan.topo_order.len() != envelope.plan.packages.len() {
        return Err(CrossProcessCacheError::CorruptEncoding {
            detail: "topo_order length does not match packages map".to_owned(),
        });
    }

    let mut graph_buf = Vec::new();
    for pkg_name in &envelope.plan.topo_order {
        let Some(art) = envelope.plan.packages.get(pkg_name) else {
            return Err(CrossProcessCacheError::CorruptEncoding {
                detail: format!("topo_order references missing package `{pkg_name}`"),
            });
        };
        if art.package_name != *pkg_name
            || art.gfi1_stub.package_name != *pkg_name
            || art.gfi1_stub.magic != GFI1_STUB_MAGIC
            || art.gfi1_stub.version != GFI1_STUB_VERSION
        {
            return Err(CrossProcessCacheError::CorruptEncoding {
                detail: format!("invalid GFI1 stub metadata for package `{pkg_name}`"),
            });
        }
        push_len_prefixed(&mut graph_buf, pkg_name.as_bytes());
        push_len_prefixed(&mut graph_buf, art.gfi1_stub.gfi1_interface_hash_hex.as_bytes());
        push_len_prefixed(&mut graph_buf, art.gfi1_stub.private_body_hash_hex.as_bytes());
    }
    let expected_graph_digest = sha256_hex(WORKSPACE_RLIB_GRAPH_DOMAIN, &graph_buf);
    if envelope.plan.workspace_graph_digest != expected_graph_digest
        || envelope.fingerprint.workspace_graph_digest != expected_graph_digest
    {
        return Err(CrossProcessCacheError::DigestMismatch {
            expected: expected_graph_digest,
            actual: envelope.plan.workspace_graph_digest,
        });
    }

    let recomputed_fp = compute_cross_process_fingerprint(
        &envelope.fingerprint.compiler_version,
        &envelope.fingerprint.target_triple,
        &envelope.fingerprint.profile_key,
        &envelope.fingerprint.workspace_graph_digest,
    )
    .map_err(|err| CrossProcessCacheError::CorruptEncoding {
        detail: err.to_string(),
    })?;
    if recomputed_fp.fingerprint_sha256_hex != envelope.fingerprint.fingerprint_sha256_hex {
        return Err(CrossProcessCacheError::DigestMismatch {
            expected: recomputed_fp.fingerprint_sha256_hex,
            actual: envelope.fingerprint.fingerprint_sha256_hex,
        });
    }

    let expected_env_digest = compute_envelope_digest(
        &envelope.schema,
        envelope.magic,
        envelope.version,
        &envelope.fingerprint,
        &envelope.plan,
    );
    if expected_env_digest != envelope.envelope_sha256_hex {
        return Err(CrossProcessCacheError::DigestMismatch {
            expected: expected_env_digest,
            actual: envelope.envelope_sha256_hex,
        });
    }

    if envelope.fingerprint.compiler_version != expected_compiler_version {
        return Err(CrossProcessCacheError::FingerprintMismatch {
            reason: format!(
                "compiler_version changed (`{}` -> `{expected_compiler_version}`)",
                envelope.fingerprint.compiler_version
            ),
        });
    }
    if envelope.fingerprint.target_triple != expected_target_triple {
        return Err(CrossProcessCacheError::FingerprintMismatch {
            reason: format!(
                "target_triple changed (`{}` -> `{expected_target_triple}`)",
                envelope.fingerprint.target_triple
            ),
        });
    }
    if envelope.fingerprint.profile_key != expected_profile_key {
        return Err(CrossProcessCacheError::FingerprintMismatch {
            reason: format!(
                "profile_key changed (`{}` -> `{expected_profile_key}`)",
                envelope.fingerprint.profile_key
            ),
        });
    }

    Ok(envelope)
}

/// Atomically persists a signed [`CrossProcessCacheEnvelope`] to `cache_path`
/// via sibling temp-file write + rename so interrupted processes never leave partial caches.
pub fn save_cross_process_cache_atomic(
    cache_path: &std::path::Path,
    compiler_version: &str,
    target_triple: &str,
    profile_key: &str,
    plan: &WorkspaceRlibPlan,
) -> Result<CrossProcessCacheEnvelope, CrossProcessCacheError> {
    let envelope = build_cross_process_cache_envelope(
        compiler_version,
        target_triple,
        profile_key,
        plan.clone(),
    )
    .map_err(|err| CrossProcessCacheError::CorruptEncoding {
        detail: err.to_string(),
    })?;

    let payload = serde_json::to_vec(&envelope).map_err(|err| {
        CrossProcessCacheError::CorruptEncoding {
            detail: format!("failed to serialize cache envelope: {err}"),
        }
    })?;

    if let Some(parent) = cache_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent).map_err(|err| CrossProcessCacheError::IoFailure {
            detail: format!("failed to create cache dir `{}`: {err}", parent.display()),
        })?;
    }

    let file_name = cache_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("gfi1_cache.json");
    let tmp_path = cache_path.with_file_name(format!("{file_name}.tmp.{}", std::process::id()));
    std::fs::write(&tmp_path, &payload).map_err(|err| CrossProcessCacheError::IoFailure {
        detail: format!("failed to write temp cache `{}`: {err}", tmp_path.display()),
    })?;
    if let Err(err) = std::fs::rename(&tmp_path, cache_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CrossProcessCacheError::IoFailure {
            detail: format!(
                "failed to atomically replace cache `{}`: {err}",
                cache_path.display()
            ),
        });
    }

    Ok(envelope)
}

/// Loads and verifies `cache_path`, classifying missing/mismatched caches as
/// [`CacheLoadOutcome::Invalidated`] and truncated/tampered caches as
/// [`CacheLoadOutcome::RecoveredFromCorruption`] without panicking.
#[must_use]
pub fn load_cross_process_cache_or_recover(
    cache_path: &std::path::Path,
    expected_compiler_version: &str,
    expected_target_triple: &str,
    expected_profile_key: &str,
) -> CacheLoadOutcome {
    let meta = match std::fs::metadata(cache_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return CacheLoadOutcome::Invalidated {
                reason: "cold cache: no persisted cache file".to_owned(),
            };
        }
        Err(err) => {
            return CacheLoadOutcome::RecoveredFromCorruption {
                reason: format!("failed to stat cache file: {err}"),
            };
        }
    };
    if !meta.is_file() || meta.len() > MAX_INCREMENTAL_CACHE_BYTES {
        return CacheLoadOutcome::RecoveredFromCorruption {
            reason: format!(
                "cache file invalid or exceeds {MAX_INCREMENTAL_CACHE_BYTES}-byte limit"
            ),
        };
    }

    let bytes = match std::fs::read(cache_path) {
        Ok(b) => b,
        Err(err) => {
            return CacheLoadOutcome::RecoveredFromCorruption {
                reason: format!("failed to read cache file: {err}"),
            };
        }
    };

    match verify_cross_process_cache_bytes(
        &bytes,
        expected_compiler_version,
        expected_target_triple,
        expected_profile_key,
    ) {
        Ok(env) => CacheLoadOutcome::Hit {
            plan: env.plan,
            fingerprint: env.fingerprint,
        },
        Err(CrossProcessCacheError::FingerprintMismatch { reason }) => {
            CacheLoadOutcome::Invalidated { reason }
        }
        Err(other) => CacheLoadOutcome::RecoveredFromCorruption {
            reason: other.to_string(),
        },
    }
}

/// Executes an end-to-end cross-process incremental `GFI1` early-cutoff plan:
/// loads/verifies the persisted cache at `cache_path`, computes `GFI1` early-cutoff
/// decisions (or falls back cleanly to a cold build on invalidation/corruption),
/// and atomically updates `cache_path` with the latest verified snapshot.
pub fn plan_incremental_cross_process(
    cache_path: &std::path::Path,
    compiler_version: &str,
    target_triple: &str,
    profile_key: &str,
    packages: &BTreeMap<String, PackageSourceUnit>,
) -> Result<CrossProcessIncrementalResult, FastBuildError> {
    let current = plan_workspace_rlib_emission(packages)?;
    let fingerprint = compute_cross_process_fingerprint(
        compiler_version,
        target_triple,
        profile_key,
        &current.workspace_graph_digest,
    )?;

    let (report, cache_hit, recovered_from_corruption, invalidation_reason, needs_persist) =
        match load_cross_process_cache_or_recover(
            cache_path,
            compiler_version,
            target_triple,
            profile_key,
        ) {
            CacheLoadOutcome::Hit { plan: previous, .. } => {
                let cutoff = compute_gfi1_early_cutoff(&previous, &current);
                let changed = previous.workspace_graph_digest != current.workspace_graph_digest;
                (cutoff, true, false, None, changed)
            }
            CacheLoadOutcome::Invalidated { reason } => {
                let all_pkgs: BTreeSet<String> = current.packages.keys().cloned().collect();
                let cold = Gfi1EarlyCutoffReport {
                    rebuilt_packages: all_pkgs.clone(),
                    early_cutoff_skipped_packages: BTreeSet::new(),
                    unchanged_packages: BTreeSet::new(),
                    interface_changed_packages: all_pkgs,
                    private_only_changed_packages: BTreeSet::new(),
                };
                (cold, false, false, Some(reason), true)
            }
            CacheLoadOutcome::RecoveredFromCorruption { reason } => {
                let all_pkgs: BTreeSet<String> = current.packages.keys().cloned().collect();
                let cold = Gfi1EarlyCutoffReport {
                    rebuilt_packages: all_pkgs.clone(),
                    early_cutoff_skipped_packages: BTreeSet::new(),
                    unchanged_packages: BTreeSet::new(),
                    interface_changed_packages: all_pkgs,
                    private_only_changed_packages: BTreeSet::new(),
                };
                (cold, false, true, Some(reason), true)
            }
        };

    if needs_persist {
        let _ = save_cross_process_cache_atomic(
            cache_path,
            compiler_version,
            target_triple,
            profile_key,
            &current,
        );
    }

    Ok(CrossProcessIncrementalResult {
        plan: current,
        report,
        cache_hit,
        recovered_from_corruption,
        invalidation_reason,
        fingerprint,
    })
}
// ============================================================================
// Unit Tests (#39–#42)
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dim39_dev_fast_profile_emits_cranelift_mold_and_abi_cache() {
        let mut available_linkers = BTreeSet::new();
        available_linkers.insert(FastLinker::Lld);
        available_linkers.insert(FastLinker::Mold);
        let chosen = select_fast_linker(HostOs::Linux, &available_linkers);
        assert_eq!(chosen, FastLinker::Mold);

        let mut precompiled = BTreeSet::new();
        precompiled.insert("libgift_core_axioms.rlib".to_owned());
        precompiled.insert("libgift_host_rt_cli.rlib".to_owned());

        let abi = compute_sysroot_abi_descriptor(
            "rustc 1.100.0 (pinned)",
            "x86_64-unknown-linux-gnu",
            "dev-fast",
            &[
                "-Cdebuginfo=1".to_owned(),
                "-Zcodegen-backend=cranelift".to_owned(),
            ],
            "deadbeef0123456789abcdef0123456789abcdef0123456789abcdef01234567",
            &precompiled,
        )
        .expect("abi descriptor");

        let profile = DevFastProfile {
            host_os: HostOs::Linux,
            target_triple: "x86_64-unknown-linux-gnu".to_owned(),
            linker: chosen,
            backend: CodegenBackend::Cranelift,
            split_debuginfo_unpacked: true,
            codegen_units: 256,
            dep_opt_level: 1,
            strict_repro_isolated: true,
            target_latency_ms: DEFAULT_DEV_FAST_LATENCY_MS,
            sysroot_abi: abi,
        };

        let emitted = emit_dev_fast_cargo_config(&profile).expect("emit config");
        assert!(emitted.meets_latency_target);
        assert!(emitted.estimated_warm_ms <= DEFAULT_DEV_FAST_LATENCY_MS);
        assert!(emitted.cargo_config_toml.contains("-fuse-ld=mold"));
        assert!(
            emitted
                .cargo_config_toml
                .contains("-Zcodegen-backend=cranelift")
        );
        assert!(
            emitted
                .cargo_config_toml
                .contains("$GIFT_HOME/target-cache/")
        );
        assert!(
            emitted
                .profile_toml_snippet
                .contains("debug = \"line-tables-only\"")
        );
        assert!(
            emitted
                .profile_toml_snippet
                .contains("strip = \"debuginfo\"")
        );
    }

    #[test]
    fn dim39_rejects_cranelift_without_repro_isolation() {
        let abi = compute_sysroot_abi_descriptor(
            "rustc 1.100.0",
            "x86_64-unknown-linux-gnu",
            "dev-fast",
            &[],
            "0123456789abcdef",
            &BTreeSet::new(),
        )
        .expect("abi");

        let profile = DevFastProfile {
            host_os: HostOs::Linux,
            target_triple: "x86_64-unknown-linux-gnu".to_owned(),
            linker: FastLinker::Mold,
            backend: CodegenBackend::Cranelift,
            split_debuginfo_unpacked: true,
            codegen_units: 64,
            dep_opt_level: 1,
            strict_repro_isolated: false,
            target_latency_ms: DEFAULT_DEV_FAST_LATENCY_MS,
            sysroot_abi: abi,
        };

        let err = emit_dev_fast_cargo_config(&profile).expect_err("must reject");
        assert!(matches!(
            err,
            FastBuildError::ReproIsolationViolation { .. }
        ));
    }

    #[test]
    fn dim40_parallel_frontend_sharding_is_permutation_invariant_and_builds_reapi_envelope() {
        let u1 = FrontendModuleUnit {
            module_path: "src/billing/ledger.gift".to_owned(),
            source_sha256_hex: sha256_raw_hex(b"ledger"),
            byte_len: 4_000,
            estimated_cost_units: 90,
            imported_modules: BTreeSet::new(),
        };
        let u2 = FrontendModuleUnit {
            module_path: "src/auth/token.gift".to_owned(),
            source_sha256_hex: sha256_raw_hex(b"token"),
            byte_len: 2_500,
            estimated_cost_units: 50,
            imported_modules: BTreeSet::new(),
        };
        let u3 = FrontendModuleUnit {
            module_path: "src/api/routes.gift".to_owned(),
            source_sha256_hex: sha256_raw_hex(b"routes"),
            byte_len: 1_800,
            estimated_cost_units: 40,
            imported_modules: BTreeSet::new(),
        };
        let u4 = FrontendModuleUnit {
            module_path: "src/main.gift".to_owned(),
            source_sha256_hex: sha256_raw_hex(b"main"),
            byte_len: 900,
            estimated_cost_units: 20,
            imported_modules: BTreeSet::new(),
        };

        let plan_a = partition_modules_for_parallel_frontend(
            &[u1.clone(), u2.clone(), u3.clone(), u4.clone()],
            2,
            "giftc-1.0.0",
            "x86_64-unknown-linux-gnu",
        )
        .expect("plan a");
        let plan_b = partition_modules_for_parallel_frontend(
            &[u4, u3, u1, u2],
            2,
            "giftc-1.0.0",
            "x86_64-unknown-linux-gnu",
        )
        .expect("plan b");

        assert_eq!(plan_a, plan_b);
        assert_eq!(plan_a.worker_count, 2);
        assert_eq!(plan_a.max_shard_cost_units, 110);
        assert_eq!(plan_a.min_shard_cost_units, 90);

        let mut props = BTreeMap::new();
        props.insert("OSFamily".to_owned(), "linux".to_owned());
        props.insert("ISA".to_owned(), "x86-64".to_owned());

        let action = build_reapi_action_digest(
            &plan_a.shards[0],
            "giftc-1.0.0",
            "x86_64-unknown-linux-gnu",
            &["--emit=gfi1".to_owned()],
            &props,
        )
        .expect("action digest");

        let envelope = build_reapi_cas_envelope(
            "gift-ci-prod",
            ReapiCasOperation::GetActionResult,
            action.clone(),
            &[plan_a.shards[0].shard_digest.clone()],
        )
        .expect("cas envelope");

        assert_eq!(envelope.action.action_digest, action.action_digest);
        assert_eq!(envelope.blob_digests.len(), 1);
        assert!(envelope.rpc_method.ends_with("ActionCache/GetActionResult"));
    }

    #[test]
    fn dim41_effect_row_tree_shaker_and_binary_size_gate() {
        let catalog = default_one_best_wheel_catalog();

        // Pure + Console CLI program should prune all Tier-3 async/DB/TLS wheels.
        let mut cli_effects = BTreeSet::new();
        cli_effects.insert("Console".to_owned());
        let cli_report = tree_shake_wheels_by_effects(&cli_effects, &catalog, false);

        assert_eq!(cli_report.max_tier, RuntimeTier::Tier0Cli);
        assert!(cli_report.direct_rustc_bypass_eligible);
        assert!(cli_report.retained_wheels.contains_key("core-axioms"));
        assert!(cli_report.retained_wheels.contains_key("rt-cli"));
        assert!(cli_report.pruned_wheel_ids.contains("rt-http-server"));
        assert!(cli_report.pruned_wheel_ids.contains("rt-db-pg"));
        assert!(cli_report.pruned_wheel_ids.contains("rt-tls"));

        let gate = BinarySizeBudgetGate::default();
        let wasm_ok = gate.evaluate(
            BinarySizeTarget::WasmLto,
            cli_report.estimated_wasm_lto_bytes,
        );
        assert!(wasm_ok.passed);
        assert_eq!(wasm_ok.overflow_bytes, 0);

        let native_fail = gate.evaluate(
            BinarySizeTarget::NativeLto,
            DEFAULT_NATIVE_LTO_CEILING_BYTES + 4096,
        );
        assert!(!native_fail.passed);
        assert_eq!(native_fail.overflow_bytes, 4096);
        assert_eq!(
            native_fail.diagnostic_code.as_deref(),
            Some(ERR_BUILD_SIZE_NATIVE_OVERFLOW)
        );
    }

    fn make_pkg(name: &str, deps: &[&str], sig: &str, private_body: &str) -> PackageSourceUnit {
        let mut public_exports = BTreeMap::new();
        let mut effs = BTreeSet::new();
        effs.insert("Pure".to_owned());
        public_exports.insert(
            "compute".to_owned(),
            PackageExportSignature {
                item_name: "compute".to_owned(),
                signature_canonical: sig.to_owned(),
                effect_row: effs,
                contract_clauses: vec!["ensures result >= 0".to_owned()],
            },
        );
        let mut private_bodies = BTreeMap::new();
        private_bodies.insert("compute".to_owned(), private_body.to_owned());

        PackageSourceUnit {
            package_name: name.to_owned(),
            version: "0.1.0".to_owned(),
            direct_deps: deps.iter().map(|d| (*d).to_owned()).collect(),
            public_exports,
            public_types: BTreeMap::new(),
            private_bodies,
        }
    }

    #[test]
    fn dim42_gfi1_early_cutoff_skips_downstream_on_private_body_edit() {
        // Workspace DAG: pkg_core -> pkg_domain -> pkg_app, plus unrelated pkg_util.
        let mut ws_v1 = BTreeMap::new();
        ws_v1.insert(
            "pkg_core".to_owned(),
            make_pkg("pkg_core", &[], "fn compute(x: i64) -> i64", "x + 1"),
        );
        ws_v1.insert(
            "pkg_domain".to_owned(),
            make_pkg(
                "pkg_domain",
                &["pkg_core"],
                "fn compute(x: i64) -> i64",
                "core(x) * 2",
            ),
        );
        ws_v1.insert(
            "pkg_app".to_owned(),
            make_pkg(
                "pkg_app",
                &["pkg_domain"],
                "fn compute(x: i64) -> i64",
                "domain(x)",
            ),
        );
        ws_v1.insert(
            "pkg_util".to_owned(),
            make_pkg("pkg_util", &[], "fn compute(x: i64) -> i64", "x"),
        );

        let plan_v1 = plan_workspace_rlib_emission(&ws_v1).expect("plan v1");

        // Edit ONLY the private function body of pkg_core (public signature & contracts unchanged).
        let mut ws_v2 = ws_v1.clone();
        ws_v2.insert(
            "pkg_core".to_owned(),
            make_pkg("pkg_core", &[], "fn compute(x: i64) -> i64", "x + 1 + 0"),
        );
        let plan_v2 = plan_workspace_rlib_emission(&ws_v2).expect("plan v2");

        // Verify GFI1 interface hash is preserved while private body hash changed.
        assert_eq!(
            plan_v1.packages["pkg_core"]
                .gfi1_stub
                .gfi1_interface_hash_hex,
            plan_v2.packages["pkg_core"]
                .gfi1_stub
                .gfi1_interface_hash_hex
        );
        assert_ne!(
            plan_v1.packages["pkg_core"].gfi1_stub.private_body_hash_hex,
            plan_v2.packages["pkg_core"].gfi1_stub.private_body_hash_hex
        );

        let cutoff = compute_gfi1_early_cutoff(&plan_v1, &plan_v2);
        assert_eq!(
            cutoff.rebuilt_packages,
            BTreeSet::from(["pkg_core".to_owned()])
        );
        assert_eq!(
            cutoff.early_cutoff_skipped_packages,
            BTreeSet::from(["pkg_domain".to_owned(), "pkg_app".to_owned()])
        );
        assert_eq!(
            cutoff.unchanged_packages,
            BTreeSet::from(["pkg_util".to_owned()])
        );
        assert!(cutoff.interface_changed_packages.is_empty());
        assert_eq!(
            cutoff.private_only_changed_packages,
            BTreeSet::from(["pkg_core".to_owned()])
        );

        // Now change pkg_core's PUBLIC signature -> downstream pkg_domain & pkg_app MUST rebuild.
        let mut ws_v3 = ws_v1;
        ws_v3.insert(
            "pkg_core".to_owned(),
            make_pkg("pkg_core", &[], "fn compute(x: u64) -> u64", "x + 1"),
        );
        let plan_v3 = plan_workspace_rlib_emission(&ws_v3).expect("plan v3");
        let full_rebuild = compute_gfi1_early_cutoff(&plan_v1, &plan_v3);
        assert_eq!(
            full_rebuild.rebuilt_packages,
            BTreeSet::from([
                "pkg_core".to_owned(),
                "pkg_domain".to_owned(),
                "pkg_app".to_owned()
            ])
        );
        assert!(full_rebuild.early_cutoff_skipped_packages.is_empty());
        assert_eq!(
            full_rebuild.unchanged_packages,
            BTreeSet::from(["pkg_util".to_owned()])
        );
    }

    #[test]
    fn dim42_detects_cyclic_workspace_graph() {
        let mut cyclic = BTreeMap::new();
        cyclic.insert(
            "pkg_a".to_owned(),
            make_pkg("pkg_a", &["pkg_b"], "fn compute(x: i64) -> i64", "x"),
        );
        cyclic.insert(
            "pkg_b".to_owned(),
            make_pkg("pkg_b", &["pkg_a"], "fn compute(x: i64) -> i64", "x"),
        );
        let err = plan_workspace_rlib_emission(&cyclic).expect_err("must reject cycle");
        assert!(matches!(err, FastBuildError::CyclicPackageGraph { .. }));
    }

    #[test]
    fn cross_process_cache_hit_early_cutoff_invalidation_and_corruption_recovery() {
        let cache_dir = std::env::temp_dir().join(format!(
            "gift_gfi1_xproc_cache_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&cache_dir);
        let cache_path = cache_dir.join("gfi1_cache.json");

        let mut ws = BTreeMap::new();
        ws.insert(
            "pkg_core".to_owned(),
            make_pkg("pkg_core", &[], "fn compute(x: i64) -> i64", "x + 1"),
        );
        ws.insert(
            "pkg_domain".to_owned(),
            make_pkg(
                "pkg_domain",
                &["pkg_core"],
                "fn compute(x: i64) -> i64",
                "core(x) * 2",
            ),
        );
        ws.insert(
            "pkg_app".to_owned(),
            make_pkg(
                "pkg_app",
                &["pkg_domain"],
                "fn compute(x: i64) -> i64",
                "domain(x)",
            ),
        );
        ws.insert(
            "pkg_util".to_owned(),
            make_pkg("pkg_util", &[], "fn compute(x: i64) -> i64", "x"),
        );

        let compiler = "giftc 0.1.0 (rustc 1.100.0)";
        let target = "x86_64-unknown-linux-gnu";
        let profile = "dev-fast";

        // 1. Cold build: cache miss, rebuilds all 4 packages and persists envelope atomically.
        let r1 = plan_incremental_cross_process(&cache_path, compiler, target, profile, &ws)
            .expect("cold build");
        assert!(!r1.cache_hit);
        assert!(!r1.recovered_from_corruption);
        assert_eq!(r1.report.rebuilt_packages.len(), 4);
        assert!(cache_path.is_file());

        // 2. Warm cross-process no-op build: full cache hit, 0 rebuilds.
        let r2 = plan_incremental_cross_process(&cache_path, compiler, target, profile, &ws)
            .expect("warm no-op");
        assert!(r2.cache_hit);
        assert!(!r2.recovered_from_corruption);
        assert!(r2.report.rebuilt_packages.is_empty());
        assert_eq!(r2.report.unchanged_packages.len(), 4);

        // 3. Private-body edit in pkg_core: GFI1 early cutoff skips pkg_domain & pkg_app.
        let mut ws_priv = ws.clone();
        ws_priv.insert(
            "pkg_core".to_owned(),
            make_pkg("pkg_core", &[], "fn compute(x: i64) -> i64", "x + 2"),
        );
        let r3 = plan_incremental_cross_process(&cache_path, compiler, target, profile, &ws_priv)
            .expect("private body edit");
        assert!(r3.cache_hit);
        assert_eq!(
            r3.report.rebuilt_packages,
            BTreeSet::from(["pkg_core".to_owned()])
        );
        assert_eq!(
            r3.report.early_cutoff_skipped_packages,
            BTreeSet::from(["pkg_domain".to_owned(), "pkg_app".to_owned()])
        );
        assert_eq!(
            r3.report.unchanged_packages,
            BTreeSet::from(["pkg_util".to_owned()])
        );

        // 4. Cross-process toolchain/profile fingerprint change invalidates cache cleanly.
        let r4 = plan_incremental_cross_process(
            &cache_path,
            "giftc 0.2.0 (rustc 1.101.0)",
            target,
            profile,
            &ws_priv,
        )
        .expect("toolchain bump");
        assert!(!r4.cache_hit);
        assert!(!r4.recovered_from_corruption);
        assert!(
            r4.invalidation_reason
                .as_deref()
                .is_some_and(|s| s.contains("compiler_version"))
        );
        assert_eq!(r4.report.rebuilt_packages.len(), 4);

        // 5. Truncated/corrupted cache file recovers cleanly without panicking and heals cache.
        std::fs::write(&cache_path, b"{\"schema\":\"gift.incremental.cache.v1\",TRUNCATED")
            .expect("write truncated cache");
        let r5 = plan_incremental_cross_process(
            &cache_path,
            "giftc 0.2.0 (rustc 1.101.0)",
            target,
            profile,
            &ws_priv,
        )
        .expect("corrupt cache recovery");
        assert!(!r5.cache_hit);
        assert!(r5.recovered_from_corruption);
        assert_eq!(r5.report.rebuilt_packages.len(), 4);

        // 6. Tampered digest in otherwise valid JSON also triggers fail-closed recovery.
        let mut raw_env: CrossProcessCacheEnvelope =
            serde_json::from_slice(&std::fs::read(&cache_path).expect("read healed cache"))
                .expect("decode healed cache");
        raw_env.envelope_sha256_hex = "0".repeat(64);
        std::fs::write(
            &cache_path,
            serde_json::to_vec(&raw_env).expect("serialize tampered cache"),
        )
        .expect("write tampered cache");
        let r6 = plan_incremental_cross_process(
            &cache_path,
            "giftc 0.2.0 (rustc 1.101.0)",
            target,
            profile,
            &ws_priv,
        )
        .expect("tampered digest recovery");
        assert!(!r6.cache_hit);
        assert!(r6.recovered_from_corruption);

        // 7. Subsequent run hits the healed cache cleanly.
        let r7 = plan_incremental_cross_process(
            &cache_path,
            "giftc 0.2.0 (rustc 1.101.0)",
            target,
            profile,
            &ws_priv,
        )
        .expect("post-recovery warm hit");
        assert!(r7.cache_hit);
        assert!(!r7.recovered_from_corruption);
        assert!(r7.report.rebuilt_packages.is_empty());

        let _ = std::fs::remove_dir_all(&cache_dir);
    }

    #[test]
    #[ignore = "100K LOC synthetic workspace incremental benchmark (Phase I)"]
    fn bench_100k_loc_synthetic_workspace_incremental_gfi1_early_cutoff() {
        use std::time::Instant;

        // Synthesize a deterministic 200-package, 4-tier layered DAG (~500 LOC/pkg => >= 100,000 LOC):
        //   tier 0 (core_000..049) -> tier 1 (domain_000..049) -> tier 2 (service_000..049) -> tier 3 (app_000..049)
        const TIER_SIZE: usize = 50;
        const LINES_PER_PKG: usize = 500;
        let mut workspace: BTreeMap<String, PackageSourceUnit> = BTreeMap::new();
        let mut total_loc: usize = 0;

        let make_synthetic_body = |seed: usize, salt: usize| -> String {
            let mut body = String::with_capacity(LINES_PER_PKG * 36);
            for line_idx in 0..LINES_PER_PKG {
                let _ = writeln!(
                    body,
                    "  bind acc_{line_idx} = x + {}",
                    seed.saturating_mul(1000)
                        .saturating_add(line_idx)
                        .saturating_add(salt)
                );
            }
            body
        };

        for i in 0..TIER_SIZE {
            let core_name = format!("pkg_core_{i:03}");
            let body = make_synthetic_body(i, 0);
            total_loc = total_loc.saturating_add(body.lines().count());
            workspace.insert(
                core_name.clone(),
                make_pkg(&core_name, &[], "fn compute(x: i64) -> i64", &body),
            );
        }
        for i in 0..TIER_SIZE {
            let dom_name = format!("pkg_domain_{i:03}");
            let dep = format!("pkg_core_{i:03}");
            let body = make_synthetic_body(100 + i, 0);
            total_loc = total_loc.saturating_add(body.lines().count());
            workspace.insert(
                dom_name.clone(),
                make_pkg(&dom_name, &[&dep], "fn compute(x: i64) -> i64", &body),
            );
        }
        for i in 0..TIER_SIZE {
            let svc_name = format!("pkg_service_{i:03}");
            let dep = format!("pkg_domain_{i:03}");
            let body = make_synthetic_body(200 + i, 0);
            total_loc = total_loc.saturating_add(body.lines().count());
            workspace.insert(
                svc_name.clone(),
                make_pkg(&svc_name, &[&dep], "fn compute(x: i64) -> i64", &body),
            );
        }
        for i in 0..TIER_SIZE {
            let app_name = format!("pkg_app_{i:03}");
            let dep = format!("pkg_service_{i:03}");
            let body = make_synthetic_body(300 + i, 0);
            total_loc = total_loc.saturating_add(body.lines().count());
            workspace.insert(
                app_name.clone(),
                make_pkg(&app_name, &[&dep], "fn compute(x: i64) -> i64", &body),
            );
        }

        assert!(
            total_loc >= 100_000,
            "synthetic workspace must be >= 100K LOC, got {total_loc}"
        );
        assert_eq!(workspace.len(), TIER_SIZE * 4);

        let cache_dir = std::env::temp_dir().join(format!(
            "gift_bench_100k_loc_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&cache_dir);
        let cache_path = cache_dir.join("gfi1_100k_cache.json");

        let compiler = "giftc 0.1.0 (rustc 1.100.0)";
        let target = "x86_64-unknown-linux-gnu";
        let profile = "dev-fast";

        // 1. Cold build across 100K LOC workspace.
        let t_cold = Instant::now();
        let cold = plan_incremental_cross_process(&cache_path, compiler, target, profile, &workspace)
            .expect("100K LOC cold build");
        let cold_ms = t_cold.elapsed().as_millis();
        assert!(!cold.cache_hit);
        assert_eq!(cold.report.rebuilt_packages.len(), 200);

        // 2. Warm cross-process no-op rebuild.
        let t_noop = Instant::now();
        let noop = plan_incremental_cross_process(&cache_path, compiler, target, profile, &workspace)
            .expect("100K LOC warm no-op");
        let noop_ms = t_noop.elapsed().as_millis();
        assert!(noop.cache_hit);
        assert!(noop.report.rebuilt_packages.is_empty());
        assert_eq!(noop.report.unchanged_packages.len(), 200);

        // 3. Single private-body edit in pkg_core_000 -> O(1) rebuild via GFI1 early cutoff.
        let mut edited_priv = workspace.clone();
        let new_body = make_synthetic_body(0, 7);
        edited_priv.insert(
            "pkg_core_000".to_owned(),
            make_pkg("pkg_core_000", &[], "fn compute(x: i64) -> i64", &new_body),
        );
        let t_cutoff = Instant::now();
        let cutoff =
            plan_incremental_cross_process(&cache_path, compiler, target, profile, &edited_priv)
                .expect("100K LOC private-body edit");
        let cutoff_ms = t_cutoff.elapsed().as_millis();
        assert!(cutoff.cache_hit);
        assert_eq!(
            cutoff.report.rebuilt_packages,
            BTreeSet::from(["pkg_core_000".to_owned()])
        );
        assert_eq!(
            cutoff.report.early_cutoff_skipped_packages,
            BTreeSet::from([
                "pkg_domain_000".to_owned(),
                "pkg_service_000".to_owned(),
                "pkg_app_000".to_owned(),
            ])
        );
        assert_eq!(cutoff.report.unchanged_packages.len(), 196);

        // 4. Single public-signature edit in pkg_core_000 -> rebuilds only its 4-pkg chain.
        let mut edited_iface = edited_priv;
        edited_iface.insert(
            "pkg_core_000".to_owned(),
            make_pkg("pkg_core_000", &[], "fn compute(x: u64) -> u64", &new_body),
        );
        let t_iface = Instant::now();
        let iface =
            plan_incremental_cross_process(&cache_path, compiler, target, profile, &edited_iface)
                .expect("100K LOC public-interface edit");
        let iface_ms = t_iface.elapsed().as_millis();
        assert!(iface.cache_hit);
        assert_eq!(
            iface.report.rebuilt_packages,
            BTreeSet::from([
                "pkg_core_000".to_owned(),
                "pkg_domain_000".to_owned(),
                "pkg_service_000".to_owned(),
                "pkg_app_000".to_owned(),
            ])
        );
        assert!(iface.report.early_cutoff_skipped_packages.is_empty());
        assert_eq!(iface.report.unchanged_packages.len(), 196);

        // 5. Corrupt cache recovery on 100K LOC workspace.
        std::fs::write(&cache_path, b"corrupted-100k-cache").expect("corrupt cache");
        let rec =
            plan_incremental_cross_process(&cache_path, compiler, target, profile, &edited_iface)
                .expect("100K LOC corrupt recovery");
        assert!(!rec.cache_hit);
        assert!(rec.recovered_from_corruption);
        assert_eq!(rec.report.rebuilt_packages.len(), 200);

        eprintln!(
            "100K LOC GFI1 benchmark: loc={total_loc} pkgs={} cold_ms={cold_ms} noop_ms={noop_ms} early_cutoff_ms={cutoff_ms} iface_edit_ms={iface_ms}",
            edited_iface.len()
        );

        let _ = std::fs::remove_dir_all(&cache_dir);
    }
}
