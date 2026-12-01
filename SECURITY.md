# Security Policy

## Supported Versions

Security fixes and advisories are actively maintained for the current minor release line of Gift:

| Version | Supported |
| :--- | :--- |
| `0.2.x` | Yes |
| `< 0.2.0` | No |

## Reporting a Vulnerability

Please do **not** open a public GitHub issue, discussion, or pull request for suspected security vulnerabilities.

Report vulnerabilities privately via GitHub Security Advisories (**Security -> Advisories -> Report a vulnerability**) or via the maintainer security contact listed in the repository profile.

Please include:

- The affected crate, TCB microkernel, or CLI binary (for example, `gift-tcb-core`, `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, `bin/gift-verifier`, `gift-codegen`, or `gift-runtime`).
- A minimal `.gift`, `.gfc3`, or binary reproduction input.
- Observed security impact (for example, Wall 2 verification bypass, `GFC3-v1` soundness evasion, Zone A/B/C isolation breach, `CapabilityGate` bypass, or parser/verifier DoS).
- Suggested mitigation or patch, if known.

### Response and Remediation SLA

- **Triage & Acknowledgment**: within **48 hours** of receipt.
- **Severity Assessment & Fix Plan**: communicated upon confirmation.
- **Patch Target**: within **7 days** for confirmed critical and high-severity vulnerabilities, followed by coordinated disclosure once a patched release is available.

## Wall 2 TCB Security Boundary (In Scope)

The following trust boundaries and mechanical invariants are explicitly in scope for security reports:

1. **Wall 2 Trusted Computing Base (`15` Isolated Crates, `0` External Dependencies)**:
   - **`crates/gift-tcb-core`** (`<= 2,000 SLOC`, `#![no_std]`, `#![forbid(unsafe_code)]`, out-degree `0`): `GFC3-v1` proof-certificate verifier and pure SHA-256 commitment kernel.
   - **12 `#![no_std]` Microkernels (`tcb/gift-mk-*`)**:
     - Gate 2 (Source & Memory): `gift-mk-src-za`, `gift-mk-memir`
     - Gate 3 (Machine & Security): `gift-mk-mach-rv64`, `gift-mk-mach-a64`, `gift-mk-mach-x86`, `gift-mk-mach-wasm`, `gift-mk-mpk-x86`, `gift-mk-crypto-ct`
     - Gate 4 (Domain): `gift-mk-epoch-lens`, `gift-mk-gpu-spirv`, `gift-mk-mmio-svd`, `gift-mk-rtic-srp`
   - **`tcb/gift-verdict-mux`** (`<= 220 SLOC`, `#![no_std]`, `#![forbid(unsafe_code)]`): 4-gate bitmask verdict aggregator.
   - **`bin/gift-verifier`** (`<= 400 SLOC`, `#![forbid(unsafe_code)]`): standalone Wall 2 CLI auditor, strictly isolated from `bin/giftc` and `bin/gift-ops`.
   - Any bypass of `GFC3-v1` proof verification, microkernel gate checks, `VerdictMux` fail-closed aggregation, or TCB isolation is a **critical** security issue.
2. **Zero-External-Dep & `#![forbid(unsafe_code)]` Invariants**:
   - All first-party crate entry points declare `#![forbid(unsafe_code)]`. The [DAG gate](scripts/check_star11_dag.py) enforces isolation and Wall 2 dependency and source-attribute requirements. The [trust boundary](TRUST_BOUNDARY.md) records which verifier modes execute which checks.
   - Any smuggling of `unsafe`, ambient I/O, or external dependencies into the Wall 2 TCB is in scope.
3. **Three-Zone Isolation & `CapabilityGate` Enforcement**:
   - **Zone A**: pure, deterministic, zero-I/O execution with static resource bounds.
   - **Zone B**: bounded effectful workflows with explicit effect typing.
   - **Zone C**: explicit host/FFI boundary guarded by deny-by-default `CapabilityGate` (`--allow-net`, `--allow-fs`, `--allow-clock`, `--allow-env`, `--allow-ai`).
   - Any capability escalation, ambient I/O leak into Zone A, or constant-time violation in `gift-mk-crypto-ct` is in scope.
4. **Native Codegen & Lexical Hardening**:
   - Miscompilation causing memory/control-flow safety violations in `gift-codegen` (ELF64, PE32+, Wasm-Det), Trojan Source / Bidi control-character smuggling, or unbounded resource exhaustion on untrusted `.gift` / `.gfc3` inputs.

## Out of Scope

Unless combined with an exploitable violation of the security boundaries above:

- Vulnerabilities in unsupported release lines (`< 0.2.0`).
- Physical access attacks or compromised developer/build host environments.
- Social engineering, phishing, or third-party infrastructure outside this repository.
- Non-security compiler diagnostics, formatting preferences, or performance regressions without a denial-of-service vector on untrusted input.
- Theoretical attacks requiring a broken SHA-256 primitive or modified verifier binaries.
