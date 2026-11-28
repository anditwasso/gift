// SPDX-License-Identifier: MPL-2.0
// @spec(SPEC-M3)
#![forbid(unsafe_code)]

use super::{compute_effect_budget_blake3, PkgError, ERR_PKG_RCE_FORBIDDEN};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

// ============================================================================
// 4. `ZeroRceBuildSandbox`: build-time static capability budget auditor.
// ============================================================================

/// Capability isolation zone tier (`ZoneA` strict pure core < `ZoneB` standard application < `ZoneC` host boundary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CapabilityZone {
    ZoneA,
    ZoneB,
    ZoneC,
}

impl CapabilityZone {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ZoneA => "A",
            Self::ZoneB => "B",
            Self::ZoneC => "C",
        }
    }
}

/// Build-time static capability budget contract.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildCapabilityBudget {
    pub max_zone: CapabilityZone,
    pub allowed_effects: BTreeSet<String>,
    pub allow_build_scripts: bool,
    pub allow_network: bool,
    pub allow_subprocess: bool,
    pub allow_proc_macro: bool,
    pub allow_ffi: bool,
}

impl BuildCapabilityBudget {
    /// Default zero-RCE budget: forbids arbitrary `build.rs`, network downloads, subprocess execution, proc-macros, and FFI.
    pub fn zero_rce_default() -> Self {
        Self {
            max_zone: CapabilityZone::ZoneB,
            allowed_effects: BTreeSet::new(),
            allow_build_scripts: false,
            allow_network: false,
            allow_subprocess: false,
            allow_proc_macro: false,
            allow_ffi: false,
        }
    }
}

/// Static build-time input snapshot for a package under audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageBuildInput {
    pub package_name: String,
    pub is_root: bool,
    pub requested_zone: CapabilityZone,
    pub requested_effects: BTreeSet<String>,
    /// Relative POSIX path -> text contents.
    pub files: BTreeMap<String, String>,
    pub symlinks: Vec<String>,
    pub hooks: Vec<String>,
    pub uses_proc_macro: bool,
    pub uses_ffi: bool,
    pub requested_network_urls: Vec<String>,
    pub requested_subprocesses: Vec<String>,
}

impl PackageBuildInput {
    /// Constructs a minimal audit input for a pure `.gift` package.
    pub fn pure_gift(package_name: impl Into<String>, files: BTreeMap<String, String>) -> Self {
        Self {
            package_name: package_name.into(),
            is_root: false,
            requested_zone: CapabilityZone::ZoneA,
            requested_effects: BTreeSet::new(),
            files,
            symlinks: Vec::new(),
            hooks: Vec::new(),
            uses_proc_macro: false,
            uses_ffi: false,
            requested_network_urls: Vec::new(),
            requested_subprocesses: Vec::new(),
        }
    }
}

/// Violation category for the zero-RCE build sandbox.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RceViolationKind {
    BuildScriptForbidden,
    NetworkAccessForbidden,
    SubprocessEscapeForbidden,
    ProcMacroForbidden,
    NonGiftPayloadForbidden,
    SymlinkForbidden,
    InstallHookForbidden,
    TransitiveFfiForbidden,
    EffectBudgetExceeded,
    ZoneEscalationForbidden,
    PathTraversalForbidden,
}

/// Single `E-PKG-RCE-FORBIDDEN` static audit violation diagnostic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RceViolation {
    pub code: String,
    pub package: String,
    pub rule: RceViolationKind,
    pub detail: String,
    pub location: Option<String>,
}

/// Pass report from the zero-RCE build sandbox audit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SandboxAuditReport {
    pub package: String,
    pub passed: bool,
    pub violations: Vec<RceViolation>,
    pub effective_budget_blake3: String,
}

/// Zero-RCE build-time static capability budget auditor.
#[derive(Debug, Clone)]
pub struct ZeroRceBuildSandbox {
    budget: BuildCapabilityBudget,
    /// Set of forbidden non-Gift payload file extensions (O(log E) lookup).
    banned_extensions: BTreeSet<&'static str>,
}

const BANNED_EXTENSIONS: &[&str] = &[
    ".rs", ".c", ".cc", ".cpp", ".h", ".hpp", ".sh", ".bash", ".zsh", ".bat", ".ps1", ".py", ".js",
    ".ts", ".so", ".dylib", ".dll", ".exe", ".wasm",
];

const NETWORK_ESCAPE_TOKENS: &[&str] = &[
    "std::net",
    "TcpStream",
    "UdpSocket",
    "reqwest::",
    "curl ",
    "wget ",
    "net.download(",
    "http_get(",
];

const SUBPROCESS_ESCAPE_TOKENS: &[&str] = &[
    "std::process",
    "Command::new",
    "process.spawn",
    "exec_shell(",
    "/bin/sh",
    "/bin/bash",
    "cmd.exe",
];

impl ZeroRceBuildSandbox {
    /// Initializes the auditor with the default zero-RCE static capability budget.
    pub fn new() -> Self {
        Self {
            budget: BuildCapabilityBudget::zero_rce_default(),
            banned_extensions: BANNED_EXTENSIONS.iter().copied().collect(),
        }
    }

    /// Initializes with a custom budget (`build.rs`, network, subprocess, and proc-macros remain forcibly forbidden).
    pub fn with_budget(mut budget: BuildCapabilityBudget) -> Self {
        budget.allow_build_scripts = false;
        budget.allow_network = false;
        budget.allow_subprocess = false;
        budget.allow_proc_macro = false;
        Self {
            budget,
            banned_extensions: BANNED_EXTENSIONS.iter().copied().collect(),
        }
    }

    pub fn budget(&self) -> &BuildCapabilityBudget {
        &self.budget
    }

    /// Monotone transitive attenuation: `B_eff(U -> V) = B_parent(U) ∩ B_declared(U -> V)`, preventing transitive privilege escalation.
    pub fn attenuate(
        &self,
        edge_zone: CapabilityZone,
        edge_allowed_effects: &BTreeSet<String>,
    ) -> Self {
        let attenuated_effects: BTreeSet<String> = self
            .budget
            .allowed_effects
            .intersection(edge_allowed_effects)
            .cloned()
            .collect();
        Self {
            budget: BuildCapabilityBudget {
                max_zone: self.budget.max_zone.min(edge_zone),
                allowed_effects: attenuated_effects,
                allow_build_scripts: false,
                allow_network: false,
                allow_subprocess: false,
                allow_proc_macro: false,
                allow_ffi: false,
            },
            banned_extensions: self.banned_extensions.clone(),
        }
    }

    /// Runs a full fail-closed zero-RCE and static capability budget audit on the target package.
    pub fn audit(&self, input: &PackageBuildInput) -> Result<SandboxAuditReport, PkgError> {
        let mut violations = Vec::new();
        let pkg = &input.package_name;

        let push_violation = |violations: &mut Vec<RceViolation>,
                              rule: RceViolationKind,
                              detail: String,
                              location: Option<String>| {
            violations.push(RceViolation {
                code: ERR_PKG_RCE_FORBIDDEN.to_string(),
                package: pkg.clone(),
                rule,
                detail,
                location,
            });
        };

        // 1. Symlinks forbidden.
        for link in &input.symlinks {
            push_violation(
                &mut violations,
                RceViolationKind::SymlinkForbidden,
                format!("symlink `{link}` is forbidden in package archive"),
                Some(link.clone()),
            );
        }

        // 2. Install/prebuild hooks forbidden.
        for hook in &input.hooks {
            push_violation(
                &mut violations,
                RceViolationKind::InstallHookForbidden,
                format!("build/install hook `{hook}` is forbidden"),
                Some(hook.clone()),
            );
        }

        // 3. Proc-macros forbidden.
        if input.uses_proc_macro && !self.budget.allow_proc_macro {
            push_violation(
                &mut violations,
                RceViolationKind::ProcMacroForbidden,
                "proc-macro execution during build is forbidden".to_string(),
                None,
            );
        }

        // 4. Explicit network download requests forbidden.
        if !self.budget.allow_network {
            for url in &input.requested_network_urls {
                push_violation(
                    &mut violations,
                    RceViolationKind::NetworkAccessForbidden,
                    format!("build-time network download `{url}` is forbidden"),
                    Some(url.clone()),
                );
            }
        }

        // 5. Explicit subprocess execution requests forbidden.
        if !self.budget.allow_subprocess {
            for cmd in &input.requested_subprocesses {
                push_violation(
                    &mut violations,
                    RceViolationKind::SubprocessEscapeForbidden,
                    format!("build-time subprocess execution `{cmd}` is forbidden"),
                    Some(cmd.clone()),
                );
            }
        }

        // 6. Transitive dependency FFI forbidden.
        if input.uses_ffi && (!input.is_root || !self.budget.allow_ffi) {
            push_violation(
                &mut violations,
                RceViolationKind::TransitiveFfiForbidden,
                "FFI is forbidden for non-root or unauthorized packages".to_string(),
                None,
            );
        }

        // 7. Zone tier and effect budget checks.
        if input.requested_zone > self.budget.max_zone {
            push_violation(
                &mut violations,
                RceViolationKind::ZoneEscalationForbidden,
                format!(
                    "requested Zone {} exceeds allowed max Zone {}",
                    input.requested_zone.as_str(),
                    self.budget.max_zone.as_str()
                ),
                None,
            );
        }

        for eff in &input.requested_effects {
            if !self.budget.allowed_effects.contains(eff) {
                push_violation(
                    &mut violations,
                    RceViolationKind::EffectBudgetExceeded,
                    format!("effect `{eff}` exceeds static capability budget"),
                    None,
                );
            }
        }

        // 8. Archive path safety, `build.rs`, non-Gift payloads, and static source escape scan.
        for (rel_path, content) in &input.files {
            if rel_path.starts_with('/')
                || rel_path.starts_with('\\')
                || rel_path.split('/').any(|seg| seg == "..")
                || rel_path.contains('\\')
            {
                push_violation(
                    &mut violations,
                    RceViolationKind::PathTraversalForbidden,
                    format!("invalid or traversal archive path `{rel_path}`"),
                    Some(rel_path.clone()),
                );
                continue;
            }

            let file_name = rel_path.rsplit('/').next().unwrap_or(rel_path);
            if file_name.eq_ignore_ascii_case("build.rs") && !self.budget.allow_build_scripts {
                push_violation(
                    &mut violations,
                    RceViolationKind::BuildScriptForbidden,
                    format!("arbitrary build script `{rel_path}` is forbidden"),
                    Some(rel_path.clone()),
                );
            } else {
                let lower_name = file_name.to_ascii_lowercase();
                if lower_name
                    .rfind('.')
                    .and_then(|dot_idx| lower_name.get(dot_idx..))
                    .is_some_and(|ext| self.banned_extensions.contains(ext))
                {
                    push_violation(
                        &mut violations,
                        RceViolationKind::NonGiftPayloadForbidden,
                        format!("non-Gift executable/native payload `{rel_path}` is forbidden"),
                        Some(rel_path.clone()),
                    );
                }
            }

            if !self.budget.allow_network {
                for token in NETWORK_ESCAPE_TOKENS {
                    if content.contains(token) {
                        push_violation(
                            &mut violations,
                            RceViolationKind::NetworkAccessForbidden,
                            format!(
                                "forbidden build-time network primitive `{token}` in `{rel_path}`"
                            ),
                            Some(rel_path.clone()),
                        );
                        break;
                    }
                }
            }

            if !self.budget.allow_subprocess {
                for token in SUBPROCESS_ESCAPE_TOKENS {
                    if content.contains(token) {
                        push_violation(
                            &mut violations,
                            RceViolationKind::SubprocessEscapeForbidden,
                            format!(
                                "forbidden subprocess execution primitive `{token}` in `{rel_path}`"
                            ),
                            Some(rel_path.clone()),
                        );
                        break;
                    }
                }
            }
        }

        if !violations.is_empty() {
            return Err(PkgError::RceForbidden {
                code: ERR_PKG_RCE_FORBIDDEN.to_string(),
                violations,
            });
        }

        let effective_budget_blake3 =
            compute_effect_budget_blake3(input.requested_zone, &input.requested_effects);

        Ok(SandboxAuditReport {
            package: input.package_name.clone(),
            passed: true,
            violations: Vec::new(),
            effective_budget_blake3,
        })
    }
}

impl Default for ZeroRceBuildSandbox {
    fn default() -> Self {
        Self::new()
    }
}

