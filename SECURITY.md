# Security Policy

## Supported Versions

Security fixes and advisories are actively maintained for the current minor release line of Gift:

| Version | Supported |
| ------- | --------- |
| `0.10.x` | Yes |
| `< 0.10.0` | No |

## Reporting a Vulnerability

Please do **not** open a public GitHub issue, discussion, or pull request for suspected security vulnerabilities.

Instead, report vulnerabilities privately via GitHub Security Advisories (**Security -> Advisories -> Report a vulnerability**) or via the maintainer security contact listed in the repository profile.

Include as much of the following as possible:

- Affected crate, compiler stage, or standard library module (for example, `gift-verifier`, `gift-v1-frontend`, `gift-vm`, or `gift-cli`).
- Minimal `.gift`, `.gfc`, or Rust reproduction input.
- Observed impact (for example, soundness bypass, Wall 2 verification evasion, Zone A/B/C isolation breach, or denial-of-service).
- Suggested remediation or mitigation, if known.

### Response and Remediation SLA

- **Triage & Acknowledgment**: within **48 hours** of report receipt.
- **Severity Assessment & Fix Plan**: communicated upon confirmation.
- **Patch Target**: within **7 days** for confirmed critical and high-severity vulnerabilities, followed by coordinated disclosure once a patched release is available.

## Security Architecture Scope

The following trust boundaries and invariants are explicitly in scope for security reports:

1. **Wall 2 Trusted Computing Base (`gift-verifier`)**
   - `crates/gift-verifier` enforces `#![forbid(unsafe_code)]` and is strictly constrained to `{syn, sha2}` (pure SHA-256; `blake3`, `serde`, `toml`, `num-bigint`, `tokio`, and `clap` are forbidden).
   - Any bypass of Wall 2 Rust-0 AST verification, `GFC1` FlexCert proof-certificate validation, or `E-W2-*` static gates is a critical security issue.
2. **Three-Zone Isolation (Zone A / Zone B / Zone C)**
   - **Zone A (`core_m0`)**: pure, zero-I/O, deterministic `#![no_std]` kernel execution with static stack/fuel bounds and no ambient capabilities.
   - **Zone B**: bounded effectful workflows with explicit capability rows (`! Effect`) and deterministic replay contracts.
   - **Zone C**: explicit host/FFI adapters, ingress taint containment (`Untrusted<T>` / `Secret<T>` TINI non-interference), and panic-containment firewalls.
   - Any cross-zone leakage (ambient I/O in Zone A, `Secret<T>` exfiltration/interpolation, or unguarded Zone C taint promotion) is in scope.
3. **Cryptographic Domain Separation (22 Domain Separators)**
   - All canonical hashing, `GFC1` / `GFI1` / `GFTSPAN1` / `GSP2` wire commitments, and manifest digests use the 22 registered cryptographic domain separators.
   - Any cross-domain collision, prefix ambiguity, or canonicalization bypass in codec/wire verification is in scope.
4. **Lexical & Supply-Chain Hardening**
   - Trojan Source / Bidi control-character rejection (`U+202A..U+202E`, `U+2066..U+2069`), path-traversal and symlink refusal in CLI/FS boundaries, and dependency policy enforcement (`deny.toml`).

## Out of Scope

The following are generally out of scope unless combined with an exploitable violation of the security boundaries above:

- Vulnerabilities in unsupported release lines (`< 0.10.0`).
- Local physical access attacks or compromised developer/build host environments.
- Social engineering, phishing, or third-party infrastructure outside this repository.
- Non-security compiler diagnostics, formatting preferences, or performance regressions without a denial-of-service vector on untrusted input.
- Theoretical attacks requiring broken underlying SHA-256 primitives or modified compiler binaries.
