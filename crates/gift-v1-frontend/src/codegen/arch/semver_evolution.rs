//! @spec(SPEC-M5)
// SPDX-License-Identifier: MPL-2.0
#![forbid(unsafe_code)]

//! Wave 18: SemVer Evolution & Sealed Trait Guard Synthesizer.
//!
//! Preserves Maranget exhaustiveness for closed internal enums while applying
//! `#[non_exhaustive]` strictly to public SemVer-evolving enums, and emits
//! canonical `mod sealed { pub trait Sealed {} }` supertrait guards for
//! closed-extension traits.
//!
//! Guarantees:
//! - `#![forbid(unsafe_code)]`, zero panics, deterministic `BTreeSet` deduplication

use std::collections::BTreeSet;
use std::fmt::Write as _;

/// SemVer evolution contract governing whether an emitted enum is closed or open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PublicEvolutionContract {
    /// Internal closed enum: omits `#[non_exhaustive]` to preserve Maranget exhaustiveness.
    ClosedInternal,
    /// Public SemVer-evolving enum: emits `#[non_exhaustive]` so adding variants is non-breaking.
    PublicSemVerEvolving,
}

/// Emits a Rust enum honoring `contract`:
/// - Adds `#[non_exhaustive]` ONLY for [`PublicEvolutionContract::PublicSemVerEvolving`].
/// - Keeps [`PublicEvolutionContract::ClosedInternal`] closed for exhaustive pattern matching.
#[must_use]
pub fn emit_evolution_safe_enum(
    name: &str,
    variants: &[&str],
    contract: PublicEvolutionContract,
) -> String {
    let trimmed_name = name.trim();
    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut normalized: Vec<&str> = Vec::with_capacity(variants.len());
    for &variant in variants {
        let v = variant.trim();
        if !v.is_empty() && seen.insert(v) {
            normalized.push(v);
        }
    }

    let mut out = String::with_capacity(128 + normalized.len() * 24);
    if contract == PublicEvolutionContract::PublicSemVerEvolving {
        let _ = writeln!(out, "#[non_exhaustive]");
    }
    let _ = writeln!(
        out,
        "#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]"
    );
    let _ = writeln!(out, "pub enum {trimmed_name} {{");
    for v in normalized {
        let _ = writeln!(out, "    {v},");
    }
    let _ = writeln!(out, "}}");
    out
}

/// Emits a sealed-trait guard (`mod sealed { pub trait Sealed {} }` +
/// `pub trait <trait_name>: sealed::Sealed { ... }`) preventing downstream crates
/// from implementing the trait outside the defining module.
#[must_use]
pub fn emit_sealed_trait_guard(trait_name: &str, methods: &[&str]) -> String {
    let trimmed_trait = trait_name.trim();
    let mut out = String::with_capacity(160 + methods.len() * 48);
    let _ = writeln!(out, "mod sealed {{");
    let _ = writeln!(out, "    pub trait Sealed {{}}");
    let _ = writeln!(out, "}}");
    let _ = writeln!(out);
    let _ = writeln!(out, "pub trait {trimmed_trait}: sealed::Sealed {{");
    for &raw_method in methods {
        let trimmed = raw_method.trim().trim_end_matches(';').trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("fn ") {
            let _ = writeln!(out, "    {trimmed};");
        } else {
            let _ = writeln!(out, "    fn {trimmed};");
        }
    }
    let _ = writeln!(out, "}}");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_internal_enum_omits_non_exhaustive_for_maranget() {
        let code = emit_evolution_safe_enum(
            "OrderState",
            &["Pending", "Filled", "Cancelled"],
            PublicEvolutionContract::ClosedInternal,
        );
        assert!(!code.contains("#[non_exhaustive]"));
        assert!(code.contains("pub enum OrderState {"));
        assert!(code.contains("    Pending,"));
        assert!(code.contains("    Filled,"));
        assert!(code.contains("    Cancelled,"));
    }

    #[test]
    fn public_semver_evolving_enum_emits_non_exhaustive() {
        let code = emit_evolution_safe_enum(
            "PublicApiError",
            &["InvalidInput", "RateLimited"],
            PublicEvolutionContract::PublicSemVerEvolving,
        );
        assert!(code.starts_with("#[non_exhaustive]\n"));
        assert!(code.contains("pub enum PublicApiError {"));
        assert!(code.contains("    InvalidInput,"));
        assert!(code.contains("    RateLimited,"));
    }

    #[test]
    fn emits_sealed_trait_guard_with_methods() {
        let code = emit_sealed_trait_guard(
            "KernelCodec",
            &[
                "fn encode_len(&self) -> usize",
                "wire_tag(&self) -> u32;",
            ],
        );
        assert!(code.contains("mod sealed {\n    pub trait Sealed {}\n}"));
        assert!(code.contains("pub trait KernelCodec: sealed::Sealed {"));
        assert!(code.contains("    fn encode_len(&self) -> usize;"));
        assert!(code.contains("    fn wire_tag(&self) -> u32;"));
    }
}
