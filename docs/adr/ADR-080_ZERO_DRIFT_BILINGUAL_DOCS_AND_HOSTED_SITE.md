> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/adr/ADR-080_ZERO_DRIFT_BILINGUAL_DOCS_AND_HOSTED_SITE.md)

# ADR-080: Zero-Drift Bilingual Documentation Constitution and Hosted VitePress Site Architecture

- **Status**: `accepted` (`v0.2.0` baseline)
- **Date**: `2026-12-03`
- **Builds On**: [`ADR-077`](ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md)
- **Authoritative Anchors**: [`DOCS_ARCHITECTURE.md`](../governance/DOCS_ARCHITECTURE.md) · [`GLOSSARY.toml`](../i18n/GLOSSARY.toml) · [`website/.vitepress/config.mts`](../../website/.vitepress/config.mts) · [`website/scripts/prepare_site.py`](../../website/scripts/prepare_site.py) · [`.github/workflows/pages.yml`](../../.github/workflows/pages.yml)

## 1. Context and Motivation

Earlier repository hygiene rules enforced an English-only documentation constraint to avoid ad-hoc, unmaintained translations and mixed-language specifications. While that restriction prevented fragmented prose during early prototyping, it created two concrete engineering problems for an international systems language:

1. **Accessibility Barrier**: Chinese-speaking engineers, auditors, and contributors lacked an authoritative, structurally aligned Simplified Chinese (`zh-CN`) reference synchronized with the canonical English specifications, governance charters, and architectural decision records.
2. **Static Hosting and Interactive Discoverability Gap**: Browsing over a hundred Markdown specifications directly on GitHub lacks local full-text search, unified Diátaxis navigation, dark/light theme ergonomics, and a one-click path to the live WebAssembly (`playground/gift_wasm_client_bg.wasm`) playground.

At the same time, naive manual translation or duplicated documentation trees inevitably drift in headings, code blocks, wire formats, and links. Gift requires a mechanically enforced zero-drift bilingual architecture coupled to a zero-duplication hosted static site.

## 2. Decision

### 2.1 Abolition of the English-Only Restriction and Canonical Bilingual Topology

The earlier English-only documentation restriction is formally superseded. Gift adopts a **Single-Normative-Authority, Zero-Drift Bilingual Architecture**:

1. **Canonical English Source (Normative)**: All root charters, `spec/**/*.md`, and `docs/**/*.md` (excluding `docs/i18n/**`) remain the sole normative source of truth written in pure English (**zero** CJK characters in body prose and comments; only the top language-switcher banner line is exempt).
2. **100% Isomorphic Simplified Chinese Mirror (`zh-CN`)**: Every tracked English Markdown document has a structurally isomorphic Simplified Chinese mirror under `docs/i18n/zh-CN/<relpath>` (with `README.zh-CN.md` at repository root mirroring `README.md`). Each mirror preserves exact heading hierarchy, fenced code block counts, LaTeX math, tables, wire format tags (`GFC1`, `GFC3`, `GFI1`, `GFTSPAN1`, `GFTREC01`, `GFCBOR1`, `GSP2`), diagnostic prefixes, and crate/symbol names verbatim, while explicitly noting that the English original is normative.

### 2.2 Mechanical Zero-Drift Enforcement Gates

Zero drift is enforced by four deterministic, fail-closed CI artifacts rather than manual discipline:

| Gate Artifact | Responsibility | Fail-Closed Enforcement Rule |
| :--- | :--- | :--- |
| **`docs/i18n/I18N_LOCK.json`** | Dual-hash synchronization lockfile | Pins exact `(en_sha256, zh_sha256)` pairs for every mirrored document; editing an EN source without updating its `zh-CN` mirror and lockfile fails CI. |
| **`docs/i18n/GLOSSARY.toml`** | Canonical bilingual terminology constitution | Defines untranslatable tokens (21 keywords, wire formats, proof tiers `T0`–`L3`, diagnostic prefixes, crate names) and locked EN ↔ `zh-CN` architectural terms. |
| **`scripts/check_i18n_sync.py`** | Structural, link, CJK, and lockfile gate | Verifies zero CJK leakage in canonical EN files, exact heading/fence parity between EN and `zh-CN`, valid relative links across mirror depths, and `I18N_LOCK.json` hash integrity. |
| **`scripts/check_doc_codeblocks.py`** | Executable documentation codeblock gate | Extracts fenced `gift` code examples from documentation and executes `giftc check` against them so documented syntax cannot drift from the frozen 21-word parser and type checker. |

### 2.3 Zero-Duplication Hosted Documentation Site and Wasm Playground

To publish a searchable bilingual site without maintaining a second copy of any Markdown file:

1. **Build-Time Staging Projector (`website/scripts/prepare_site.py`)**: At build time, `prepare_site.py` deterministically projects repository-root `README.md` + charters, `docs/` (excluding `docs/i18n/`), and `spec/` into `website/src/` (English root), projects `README.zh-CN.md` and `docs/i18n/zh-CN/` into `website/src/zh-CN/`, and copies `playground/` (`index.html`, `app.js`, `presets.json`, `gift_wasm_client_bg.wasm`) into `website/src/public/playground/`. `website/src/` is strictly ephemeral build output and never committed.
2. **VitePress Configuration (`website/.vitepress/config.mts`)**: Provides built-in offline full-text search (`provider: 'local'`) with localized EN and `zh-CN` UI labels, bilingual locale switching (`root` + `zh-CN`), Diátaxis sidebars, dark/light theme support, and a top-bar **Live Playground** link to `/playground/index.html`.
3. **Automated GitHub Pages Deployment (`.github/workflows/pages.yml`)**: Runs `prepare_site.py` and `npm run docs:build` on `main` documentation/playground pushes or `workflow_dispatch`, publishing `website/.vitepress/dist` via official GitHub Pages Actions (`actions/configure-pages@v5`, `actions/upload-pages-artifact@v3`, `actions/deploy-pages@v4`).

## 3. Consequences and Trade-Offs

- **Positive**: International readers gain complete, structurally synchronized `zh-CN` documentation alongside a searchable hosted site and in-browser Wasm playground, with zero duplicated source files in Git.
- **Trade-Off**: Documentation pull requests that modify canonical English prose must update the corresponding `zh-CN` mirror and refresh `docs/i18n/I18N_LOCK.json` in the same change set.
- **Trust Boundary Preserved**: `website/` and `docs/i18n/` remain completely isolated from Wall 1 compilation crates and the zero-dependency Wall-2 TCB (`crates/gift-tcb-core`, `tcb/*`, `bin/gift-verifier`).
