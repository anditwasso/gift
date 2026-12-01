# Gift verification and release tools

Run these commands from the repository root. The [justfile](../justfile) defines the local command groups, and [CI](../.github/workflows/ci.yml) defines the hosted checks.

| Command | Evidence |
| --- | --- |
| `just docs-check` or `python -B scripts/check_documentation.py` | Repository-local Markdown targets and anchors, plus reachability of documents under `docs/` and `spec/` from the [documentation index](../docs/README.md). |
| `just dag` | The [DAG checker](check_star11_dag.py) uses `cargo metadata --no-deps`. It checks workspace acyclicity, Wall 2 dependency isolation, and Wall 2 crate attributes. |
| `just sloc` | The [SLOC checker](check_tcb_sloc.py) counts source lines and enforces Wall 2 budgets. |
| `python -B spec/machine/check_clean_spec.py` | [Static specification checks](../spec/machine/check_clean_spec.py) for grammar, registries, red-team inventory and Lean sources. |
| `just spec-check` | Runs the static specification checks and the [Rust red-team manifest check](../tests/redteam/manifest_check.rs). |
| `just proofs` | Checks Lean source files and runs the Lean build and axiom audit where `lake` is installed. See the [Lean build instructions](../proofs/lean4/README.md) for mandatory live evidence. |
| `python -B scripts/check_repository_hygiene.py` | [Hygiene check](check_repository_hygiene.py) for pinned actions, current repository identity links, and preserved tags read through GitHub CLI. Requires repository access. |
| `python -B scripts/test_gift_release.py` | Tests the [release contract tool](gift_release.py). |

## Private release installers

The installers use authenticated GitHub CLI to download and verify published private release assets and check the archive against `SHA256SUMS`. Follow the [release procedure](../docs/governance/REPOSITORY_HYGIENE.md#release-procedure) for publication status and artifact validation.

| Script | Platform | Default install directory |
| --- | --- | --- |
| [`install.sh`](install.sh) | Linux x86-64 or AArch64, macOS Arm64 | `$HOME/.local/bin` |
| [`install.ps1`](install.ps1) | Windows x86-64 | `%LOCALAPPDATA%\gift\bin` |
