> **Language**: **English** | [简体中文](docs/i18n/zh-CN/SECURITY.md)

# Security Policy

## Supported Versions

Security fixes and advisories are actively maintained for the current release line of Gift:

| Version | Supported |
| :--- | :--- |
| `0.2.x` | Yes |
| `< 0.2.0` | No |

## Reporting a Vulnerability

Do **not** open a public GitHub issue, discussion, or pull request for suspected security vulnerabilities.

Report vulnerabilities privately via GitHub Security Advisories (**Security -> Advisories -> Report a vulnerability**) or via the maintainer security contact listed in the repository profile.

Please include:

- The affected crate, Wall 2 microkernel, or CLI binary (e.g., `gift-tcb-core`, `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, `bin/gift-verifier`, `gift-codegen`, `gift-runtime`, or `bin/gift-ops`).
- A minimal `.gift`, `.gfc3`, or binary reproduction input.
- Observed security impact (e.g., Wall 2 bypass, `GFC3-v1` soundness evasion, Zone A/B/C isolation breach, `OsRuntime` capability escalation, SSRF/TOCTOU escape, C-ABI panic unwind, or parser/verifier DoS).
- Suggested mitigation or patch, if known.

### Response and Remediation SLA

- **Triage & Acknowledgment**: within **48 hours** of receipt.
- **Severity Assessment & Fix Plan**: communicated upon confirmation.
- **Patch Target**: within **7 days** for confirmed critical and high-severity vulnerabilities, followed by coordinated disclosure once a patched release is available.

## Security Scope & Trust Boundaries

The following security classes and non-bypassable architectural boundaries are in scope. Authoritative threat models, crate topology, Wall 2 hard security invariants & live SLOC telemetry, external dependency policies, and CLI capability flags are maintained canonically in [`TRUST_BOUNDARY.md`](TRUST_BOUNDARY.md), [`SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md), [`RFC-005`](docs/rfcs/RFC-005_MECE_CONCEPT_BOUNDARY_CONSTITUTION.md), [`SYSTEM_SNAPSHOT.md`](docs/generated/SYSTEM_SNAPSHOT.md), and [`CLI_REFERENCE.md`](docs/reference/CLI_REFERENCE.md):

1. **Wall 2 Trusted Computing Base (`GFC3-v1`, Microkernels & `VerdictMux`)**:
   - Covers `crates/gift-tcb-core`, `tcb/gift-mk-*`, `tcb/gift-verdict-mux`, and `bin/gift-verifier`. Any bypass of `GFC3-v1` verification, microkernel gate checks, fail-closed aggregation, `0`-inline-test `src/` isolation ([`TEST_CODE_SEPARATION_CONSTITUTION.md`](docs/contributing/TEST_CODE_SEPARATION_CONSTITUTION.md)), or TCB dependency/SLOC isolation (`just dag`, `just sloc`) is **critical**.
2. **`#![forbid(unsafe_code)]`, L0 Quarantine & Dependency Isolation Invariants**:
   - Any violation of `#![forbid(unsafe_code)]` across active workspace crates, unauthorized dependency edges into Wall 2, or unreviewed Wall 1 dependencies outside [`GOVERNANCE.md §4.3`](GOVERNANCE.md#43-constitutional-floor-non-waivable-invariants).
3. **Six-Layer Runtime Defense-in-Depth, Three-Zone Isolation & Dual Taint Lattice**:
   - Any privilege escalation across **Zone A** / **Zone B** / **Zone C** or the 6-layer runtime stack ([`SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md)), ambient host I/O leaking into Zone A, `OsRuntime` capability bitmask escalation (`FsRead`/`FsWrite`, `NetLoopback`/`NetEgress`, `ClockMono`/`ClockWall`, `Env`/`Process`), SSRF or symlink/hardlink TOCTOU bypass, C-ABI panic firewall bypass, `CryptoSecret` vs. `PrivacyPhi` taint-lattice breach, or secret-dependent branching/timing leaks inside `.text.gift_ct` / `gift-mk-crypto-ct`.
4. **Compiler, Lexical & Supply-Chain Hardening**:
   - Safety bugs or miscompilation in `gift-codegen`, Trojan Source / Bidi control smuggling (`gift-syntax`), unbounded resource exhaustion on untrusted `.gift` / `.gfc3` / wire inputs, or release provenance and SBOM integrity regressions ([`REPOSITORY_HYGIENE.md`](docs/governance/REPOSITORY_HYGIENE.md)).

## Out of Scope

- Vulnerabilities in unsupported `< 0.2.0` releases.
- Physical access attacks, microarchitectural transient execution (Spectre/Meltdown), or compromised OS kernels and build hosts (see explicit non-goals in [`SECURITY_AND_THREAT_MODEL.md`](docs/reference/SECURITY_AND_THREAT_MODEL.md)).
- Non-security diagnostics, formatting choices, or theoretical SHA-256 preimage breaks.
