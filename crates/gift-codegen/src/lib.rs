#![forbid(unsafe_code)]
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing
    )
)]

//! Layer 3 code generation backend definitions and glue budget enforcement.
//!
//! Enforces the 10-lane backend topology, strict `Secret<T>` lane/mode policy
//! (only constant-time lanes `X86_64CT`, `AArch64CT`, and `Rv64CT` permit
//! production `Secret<T>`; `WasmDet` forbids `Secret<T>` in all modes), and
//! the `< 3,000 LOC` codegen glue budget.

/// Exclusive upper bound for hand-authored codegen glue lines of code (`< 3,000 LOC`).
pub const MAX_CODEGEN_GLUE_LOC_EXCLUSIVE: usize = 3_000;

/// Compilation profile controlling secret-handling eligibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BuildMode {
    Dev,
    Audit,
    Production,
}

/// The 10 canonical Gift code generation backend lanes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backend {
    X86_64,
    AArch64,
    Rv64,
    X86_64CT,
    AArch64CT,
    Rv64CT,
    WasmDet,
    GpuSpirv,
    EmbeddedRtic,
    Rust0Transpile,
}

/// Violation returned when a backend lane rejects `Secret<T>` lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SecretPolicyError {
    /// `WasmDet` forbids `Secret<T>` in all build modes.
    WasmDetSecretForbidden { mode: BuildMode },
    /// Only constant-time lanes (`X86_64CT`, `AArch64CT`, `Rv64CT`) allow
    /// `Secret<T>` in production builds.
    NonCtProductionSecretForbidden { backend: Backend },
}

impl Backend {
    /// Exhaustive list of all 10 backend lanes.
    pub const ALL: [Self; 10] = [
        Self::X86_64,
        Self::AArch64,
        Self::Rv64,
        Self::X86_64CT,
        Self::AArch64CT,
        Self::Rv64CT,
        Self::WasmDet,
        Self::GpuSpirv,
        Self::EmbeddedRtic,
        Self::Rust0Transpile,
    ];

    /// Returns the total number of defined backend lanes (10).
    pub const fn lane_count() -> usize {
        Self::ALL.len()
    }

    /// Returns true if this lane provides constant-time lowering guarantees.
    pub const fn is_constant_time(self) -> bool {
        matches!(self, Self::X86_64CT | Self::AArch64CT | Self::Rv64CT)
    }

    /// Returns true if this lane permits `Secret<T>` values in production builds.
    ///
    /// Strictly restricted to `X86_64CT`, `AArch64CT`, and `Rv64CT`.
    pub const fn allows_production_secret(self) -> bool {
        self.is_constant_time()
    }

    /// Returns true if `Secret<T>` lowering is permitted for the given build mode.
    ///
    /// `WasmDet` forbids `Secret<T>` in all modes; `Production` allows only CT lanes.
    pub const fn allows_secret_in_mode(self, mode: BuildMode) -> bool {
        self.validate_secret_usage(mode).is_ok()
    }

    /// Validates whether `Secret<T>` may be lowered on this lane under `mode`.
    pub const fn validate_secret_usage(self, mode: BuildMode) -> Result<(), SecretPolicyError> {
        if matches!(self, Self::WasmDet) {
            return Err(SecretPolicyError::WasmDetSecretForbidden { mode });
        }
        if matches!(mode, BuildMode::Production) && !self.allows_production_secret() {
            return Err(SecretPolicyError::NonCtProductionSecretForbidden { backend: self });
        }
        Ok(())
    }

    /// Returns the canonical ASCII identifier of this backend lane.
    pub const fn name(self) -> &'static str {
        match self {
            Self::X86_64 => "x86_64",
            Self::AArch64 => "aarch64",
            Self::Rv64 => "rv64",
            Self::X86_64CT => "x86_64-ct",
            Self::AArch64CT => "aarch64-ct",
            Self::Rv64CT => "rv64-ct",
            Self::WasmDet => "wasm-det",
            Self::GpuSpirv => "gpu-spirv",
            Self::EmbeddedRtic => "embedded-rtic",
            Self::Rust0Transpile => "rust0-transpile",
        }
    }
}

/// Violation returned when measured codegen glue reaches or exceeds the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct GlueBudgetError {
    pub measured_loc: usize,
    pub max_exclusive_loc: usize,
}

/// Budget guard enforcing that codegen glue stays strictly under `3,000 LOC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CodegenGlueBudget {
    pub max_exclusive_loc: usize,
    pub measured_loc: usize,
}

impl CodegenGlueBudget {
    /// Creates a budget check using the canonical `< 3,000 LOC` ceiling.
    pub const fn new(measured_loc: usize) -> Self {
        Self {
            max_exclusive_loc: MAX_CODEGEN_GLUE_LOC_EXCLUSIVE,
            measured_loc,
        }
    }

    /// Creates a budget check with an explicit exclusive upper bound.
    pub const fn with_limit(measured_loc: usize, max_exclusive_loc: usize) -> Self {
        Self {
            max_exclusive_loc,
            measured_loc,
        }
    }

    /// Returns true iff `measured_loc < max_exclusive_loc`.
    pub const fn is_within_budget(&self) -> bool {
        self.measured_loc < self.max_exclusive_loc
    }

    /// Validates the budget and returns remaining headroom (inclusive) on success.
    pub const fn check(&self) -> Result<usize, GlueBudgetError> {
        if self.measured_loc < self.max_exclusive_loc {
            Ok((self.max_exclusive_loc - 1) - self.measured_loc)
        } else {
            Err(GlueBudgetError {
                measured_loc: self.measured_loc,
                max_exclusive_loc: self.max_exclusive_loc,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backend_defines_exactly_ten_unique_lanes() {
        assert_eq!(Backend::lane_count(), 10);
        for (i, a) in Backend::ALL.iter().enumerate() {
            for b in Backend::ALL.iter().skip(i + 1) {
                assert_ne!(a, b);
                assert_ne!(a.name(), b.name());
            }
        }
    }

    #[test]
    fn only_ct_lanes_allow_production_secrets() {
        let allowed: Vec<Backend> = Backend::ALL
            .into_iter()
            .filter(|b| b.allows_production_secret())
            .collect();
        assert_eq!(
            allowed,
            vec![Backend::X86_64CT, Backend::AArch64CT, Backend::Rv64CT]
        );

        for lane in Backend::ALL {
            let res = lane.validate_secret_usage(BuildMode::Production);
            if lane.is_constant_time() {
                assert_eq!(res, Ok(()));
            } else {
                assert!(res.is_err());
            }
        }
    }

    #[test]
    fn wasm_det_forbids_secrets_in_all_modes() {
        for mode in [BuildMode::Dev, BuildMode::Audit, BuildMode::Production] {
            assert!(!Backend::WasmDet.allows_secret_in_mode(mode));
            assert_eq!(
                Backend::WasmDet.validate_secret_usage(mode),
                Err(SecretPolicyError::WasmDetSecretForbidden { mode })
            );
        }
    }

    #[test]
    fn codegen_glue_budget_is_strictly_under_3000_loc() {
        assert_eq!(CodegenGlueBudget::new(0).check(), Ok(2_999));
        assert_eq!(CodegenGlueBudget::new(2_999).check(), Ok(0));
        assert!(CodegenGlueBudget::new(2_999).is_within_budget());

        assert!(!CodegenGlueBudget::new(3_000).is_within_budget());
        assert_eq!(
            CodegenGlueBudget::new(3_000).check(),
            Err(GlueBudgetError {
                measured_loc: 3_000,
                max_exclusive_loc: 3_000,
            })
        );
    }
}
