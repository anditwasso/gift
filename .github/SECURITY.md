# Security Policy

## Supported versions

The `1.0.x-rc` release candidate line (starting with `1.0.0-rc.1`) is the active supported security release line. Security fixes are applied to `1.0.x-rc` and the `main` branch. Earlier pre-release baselines (`< 1.0.0-rc.1`), older commits, branches, forks, and unreleased interfaces are not maintained as supported versions.

| Version | Supported |
| --- | --- |
| `1.0.x-rc` (`main`) | Yes |
| `< 1.0.0-rc.1` (pre-release baselines) | No |

## Reporting a vulnerability

Please report a suspected vulnerability privately through the repository's **Security** tab by choosing **Report a vulnerability**. Do not open a public issue for an undisclosed vulnerability.

Include the affected revision, impacted component, prerequisites, reproduction steps or a proof of concept, expected impact, and any suggested mitigation. Remove credentials, personal data, and unrelated private material from the report.

The maintainer will make a best-effort initial assessment within seven days. Validation, remediation, disclosure timing, and any credit will be coordinated in the private advisory. Reports that concern only unsupported historical revisions, general hardening ideas without a concrete security impact, or third-party products may be redirected to the appropriate owner.

## Scope

Security reports should concern behavior implemented by this repository or a repository-owned release artifact. A design document describing a future capability is not proof that the capability exists. Vulnerabilities in dependencies should also be reported to their upstream maintainers when the issue is not caused by Gift's integration.
