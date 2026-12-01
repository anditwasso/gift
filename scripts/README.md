# Gift verification and release tools

Run these commands from the repository root. The [justfile](../justfile) defines the local command groups, and [CI](../.github/workflows/ci.yml) defines the hosted checks.

## Local tool setup

Use Git, Python 3.11 or later, Cargo and rustc selected by [rust-toolchain.toml](../rust-toolchain.toml), and the linker for the installed Rust host target. Use Elan for the Lean and Lake version selected by the [proof workspace](../proofs/lean4/lean-toolchain). GitHub CLI with repository access is required for the remote-ref check. The release-contract test uses `ssh-keygen`. On Windows, it can use OpenSSH or Git for Windows' bundled copy.

Install missing Rust components or the Lean version using their existing toolchain managers. Run the version checks from the directories that select the relevant pins.

```sh
cargo --version
rustup component add clippy rustfmt
rustup target add wasm32-unknown-unknown
cd proofs/lean4
elan toolchain install "$(cat lean-toolchain)"
lean --version
lake --version
```

From the repository root, Windows users can install Just into the ignored project output directory. Use the version declared by the [Dev Container](../.devcontainer/devcontainer.json).

```powershell
cargo install --locked --version 1.39.0 --root target/tools --target-dir target/tool-build just
& ./target/tools/bin/just.exe wave0-gate
```

Just uses Windows PowerShell and `python` on Windows. Linux and macOS use Bash and `python3`. Native Windows GNU and Windows MSVC are separate Rust host targets. Consult the [release workflow](../.github/workflows/release.yml) for the published target matrix. `just release-bins` builds all three binaries from source under `target/release`.

For a shared developer installation, use the existing global tool directory on `PATH`. To relocate Elan's managed installation, set `ELAN_HOME` to the new managed directory and update the Elan shim entry on `PATH`. Confirm `lean --print-prefix` from the proof project resolves to the new installation.

## Verification commands

| Command | Evidence |
| --- | --- |
| `just docs-check` or `python -B scripts/check_documentation.py` | Repository-local Markdown targets and anchors, plus reachability of documents under `docs/` and `spec/` from the [documentation index](../docs/README.md). |
| `just dag` | The [DAG checker](check_star11_dag.py) uses `cargo metadata --no-deps`. It checks workspace acyclicity, Wall 2 dependency isolation, and Wall 2 crate attributes. |
| `just sloc` | The [SLOC checker](check_tcb_sloc.py) counts source lines and enforces Wall 2 budgets. |
| `python -B spec/machine/check_clean_spec.py` | [Static specification checks](../spec/machine/check_clean_spec.py) for grammar, registries, red-team inventory and Lean sources. |
| `just spec-check` | Runs the static specification checks and the [Rust red-team manifest check](../tests/redteam/manifest_check.rs). |
| `just proofs` | Runs the Lean kernel build and [axiom audit](../proofs/lean4/Audit/AxiomCheck.lean) from the pinned proof workspace. Missing Lake is a gate failure. |
| `bash scripts/verify_lean_zero_sorry.sh --require-lean --strict-version` | Adds the [strict Lean source scan](verify_lean_zero_sorry.sh) and checks the selected toolchain version before the kernel build and audit. Use Git Bash for this shell script on native Windows. |
| `just gates` | Runs DAG, SLOC, and static Clean Spec checks. |
| `just wave0-gate` | Runs locked Cargo check, Clippy and workspace tests, the red-team manifest test, DAG, SLOC, Clean Spec, documentation, and the live Lean proof gate. |
| `just fmt` | Reports Rust source formatting drift separately. The pre-existing layout requires a dedicated formatting-only change before this check can become mandatory. |
| `python -B scripts/check_repository_hygiene.py` | [Hygiene check](check_repository_hygiene.py) for pinned actions, current repository identity links, and preserved tags read through GitHub CLI. Requires repository access. |
| `python -B scripts/test_gift_release.py` | Tests the [release contract tool](gift_release.py). |

On Arm64 CI hosts, the Rust test job enables `gift-codegen/cranelift-cross` because its object tests exercise x86 ELF. The standalone red-team harness checks manifest registration, metadata and references. Behavioral evidence comes from the corresponding tests.

## Private release installers

The installers use authenticated GitHub CLI to download and verify published private release assets and check the archive against `SHA256SUMS`. Follow the [release procedure](../docs/governance/REPOSITORY_HYGIENE.md#release-procedure) for publication status and artifact validation.

| Script | Platform | Default install directory |
| --- | --- | --- |
| [`install.sh`](install.sh) | Linux x86-64 or AArch64, macOS Arm64 | `$HOME/.local/bin` |
| [`install.ps1`](install.ps1) | Windows x86-64 | `%LOCALAPPDATA%\gift\bin` |
