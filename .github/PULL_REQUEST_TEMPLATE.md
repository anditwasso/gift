> **Language**: **English** | [简体中文](../docs/i18n/zh-CN/.github/PULL_REQUEST_TEMPLATE.md)

## Problem & Resulting Behavior

<!-- Describe the triggering context or requirement, behavior before the change, and exact behavior after this change. -->

## Scope & Ownership

<!-- State the owning module(s) or specification document(s) and any boundaries that remain open; if superseding another PR, link the predecessor and note what carries forward. -->

## Verification Evidence

<!-- List the exact check commands executed, covered revision, measured counts, and outcomes; clearly distinguish failures, blockers, and unexecuted checks. -->

## Pre-Submission Checklist

- [ ] This change does not mix in unrelated code or someone else's uncommitted work.
- [ ] Changes affecting stable behavior or architectural boundaries update the single authoritative spec or relationship spine (`docs/ARCHITECTURE.toml` `[ownership]`/`[spines]`), avoid splitting tables or duplicating volatile counts, and pass `just docs-sync` and `just docs-check`.
- [ ] All useful engineering knowledge from added, merged, superseded, or retired content is written directly into active Plane 1–3 authoritative text or executable rules rather than left only in Git history; verified bidirectionally per the [Knowledge Change Rules](../docs/governance/DOCS_ARCHITECTURE.md#knowledge-changes) for source fidelity, semantics, applicability, boundaries, and actual acceptance evidence.
- [ ] No secrets, personal privacy data, credential caches, or local build-machine absolute paths are committed.
- [ ] New code and documentation comply with `REUSE.toml` and `LICENSES/` licensing requirements.
