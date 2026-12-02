> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/governance/REPOSITORY_HYGIENE.md)

# Repository hygiene closeout

The repository was renamed in place from `sec-platform/sec` to `sec-platform/gift` and later moved via organization rename to [`anditwasso/gift`](https://github.com/anditwasso/gift), retaining GitHub ID `1216913442`. It is public, uses `main` as its default branch, and carries the `programming-language`, `systems-programming`, `compiler`, `formal-verification`, `design-by-contract`, `code-generation`, `webassembly`, and `rust` topics plus `good first issue`. [GOVERNANCE.md](../../GOVERNANCE.md) owns the policies applied in this record.

## Retained Git references

| Ref | Object ID | Commit ID | Evidence |
| --- | --- | --- | --- |
| `refs/tags/archive/dedupe-failure-inspection-tests-139666fe` | `befb7a6fa53bb877574cc36aa3d951bb9824a805` | `139666fef3aeb18fcf6b50128298e43cdf98fa91` | Closed [PR #867](https://github.com/sec-platform/gift/pull/867) and the retired branch tip |
| `refs/tags/archive/local-drafts-20261105` | `97fa017a61f1e86ad7d3ddcbd38ef76fcd8c85b1` | `31dea933bfa6452847b0ecd83ec5d7f69df9a37d` | Preserved local SEC drafts |
| `refs/tags/archive/research-gift-unified-77f4dccc` | `7c3f8f71c8ac98f6b06ac9817a1ccd802f187f47` | `7c3f8f71c8ac98f6b06ac9817a1ccd802f187f47` | Preserved research history |
| `refs/tags/archive/sec-main-c1fb3e99` | `f90b6e71408027ac85299392f00d56ddf9e17e38` | `c1fb3e99d004c8c5ac7fd1dc89e9f4f335ba29a3` | Former SEC default line through [PR #903](https://github.com/sec-platform/gift/pull/903) |
| `refs/tags/archive/v0.1-14crate` *(archived ref)* | `a85868f5e66290182e3c0b6a76ddd48cce5a5222` | *(archived predecessor commit; see Git ref)* | Preserved predecessor workspace |
| `refs/tags/v0.2.0` | `83d859634573298a1afdf3d3450105dd41b2cd8d` | `570196f5f4e85eef35631dec85c9cdad4d666389` | Historical version tag. No corresponding GitHub Release |

At the frozen baseline `570196f5`, the remote had 6 branches, 4 tags and 1,607 unique commits reachable from those refs. The former SEC main was independently recovered and had 281 commits. Three branches were retired after comparing the exact remote tips and checking for open PR consumers. After those operations, 3 branches and 6 tags reached 1,887 unique commits. The 3 branches were `main` and the Cargo and Actions dependency branches. Implementation commits and new pull request branches are counted separately.

## Issue and PR dispositions

All 17 open legacy issues were assessed against the [active Gift baseline](https://github.com/sec-platform/gift/tree/570196f5f4e85eef35631dec85c9cdad4d666389) and the archived SEC main. Each was closed as `not planned` for Gift with an individual rationale. The old TypeScript SEC entry points raised in the issues are outside the current Gift implementation, and the review found no current defect requiring a successor issue.

| Issue | Archived scope |
| --- | --- |
| [#244](https://github.com/sec-platform/gift/issues/244) | GitHub collaboration provider and authorization intake. |
| [#288](https://github.com/sec-platform/gift/issues/288) | the applyEngineeringOperations and sec.yaml Plan writer. |
| [#291](https://github.com/sec-platform/gift/issues/291) | the TypeScript canonical-data kernel and its JavaScript object contract. |
| [#292](https://github.com/sec-platform/gift/issues/292) | opaque-module staging and the SEC junction lifecycle. |
| [#293](https://github.com/sec-platform/gift/issues/293) | the validateEngineeringIR assertion and evidence contract. |
| [#294](https://github.com/sec-platform/gift/issues/294) | the multi-source manifest registry and resource resolver. |
| [#296](https://github.com/sec-platform/gift/issues/296) | loadWorkspaceEngineeringIRBuildInput and physical snapshot acquisition. |
| [#297](https://github.com/sec-platform/gift/issues/297) | the SEC Plan policy inputs and validatePolicyReport. |
| [#299](https://github.com/sec-platform/gift/issues/299) | SEC manifest provider binding after the partial fix in PR #859. |
| [#300](https://github.com/sec-platform/gift/issues/300) | the composeProject workspace-generation transaction. |
| [#303](https://github.com/sec-platform/gift/issues/303) | the initializePreparedWorkspace CLI transaction. |
| [#304](https://github.com/sec-platform/gift/issues/304) | the runCli and reportCliFailure transport contract. |
| [#306](https://github.com/sec-platform/gift/issues/306) | the normalizeSemanticContract schema and scenario contract. |
| [#493](https://github.com/sec-platform/gift/issues/493) | lockProject and the Lock.passStatus pipeline. |
| [#835](https://github.com/sec-platform/gift/issues/835) | the SEC worktree closeout adapter. PR #860 partly addressed it on the old line, and its remaining end-to-end verification stays with that historical record. |
| [#836](https://github.com/sec-platform/gift/issues/836) | the SEC TypeScript write-lease adapter and its observation contract. |
| [#837](https://github.com/sec-platform/gift/issues/837) | the SEC Work Package execution contract and activation fixtures. |

- [PR #905](https://github.com/sec-platform/gift/pull/905) closed after confirming that its Bun files had left Gift main. Its branch was removed.
- [PR #906](https://github.com/sec-platform/gift/pull/906) updates Actions. The governance change adopts the retained action updates, pins the cache SHA and removes the retired release actions.
- [PR #907](https://github.com/sec-platform/gift/pull/907) proposed nine Rust updates outside the declared compatibility ranges. Its head `567f934980977e144775cb0bf8af535db27aea4b` failed `cargo check --workspace --locked` with Cargo 1.100.0 because `gift-ops-core` could not resolve `toml::from_str` or `toml::to_string_pretty`. The proposed lockfile also introduced 28 external crate names. A Cargo dry run for the same nine packages found no updates within the current manifest ranges. The batch was declined.

Cargo Dependabot uses `lockfile-only` in [its configuration](../../.github/dependabot.yml). The manifests remain the authority for compatible versions. Changes that need a manifest range or feature change go through a maintainer PR with exact-head CI and dependency-boundary review. This includes advisory fixes that require a change outside the current range.

The baseline inventory contained 204 issues, 703 PRs, 2,025 discussion comments, 586 reviews, 1,071 review threads, 1,318 inline review comments, and no commit comments. Closeout added one comment to each of the 17 legacy issues and one to PR #905. The six unused GitHub labels were removed after checking historic attachments and current consumers, leaving 14 labels. Historical conversations and review content remain available.

## Release procedure

1. Set repository variable `GIFT_RELEASE_ALLOWED_SIGNERS` to the authorized SSH public key in Git allowed-signers format, including the principal `gift-release`. Configure Git to use that key for SSH signed annotated tags. Keep the private key on the maintainer's signing device.
2. Merge the version change and wait for the main CI workflow to pass at the tagged commit. Push the stable version tag. Release Gift checks the signature, workspace version, main ancestry and exact CI result before building. A manual dispatch builds a read-only candidate for testing. Publication accepts artifacts from successful tag-triggered runs.
3. Using an authenticated GitHub CLI with repository administration access, run `python -B scripts/gift_release.py publish <tag> <run-id> --key <local-ssh-signing-key>`. The command downloads the exact candidate, verifies the manifest and build record, signs the manifest locally, verifies the complete remote draft and checks release immutability before publishing. If a draft already exists, the command resumes missing uploads and verifies all remote assets. An immutable published release can be verified by rerunning it.
4. Use an authorized GitHub CLI session to run `scripts/install.sh` or `scripts/install.ps1`. The installers resolve the latest published release by default, verify the assets against the immutable release and check the archive digest before extraction.

GitHub Release immutability was enabled and read back. `v0.2.0` remains tag-only. The maintainer signs the release asset record. GitHub private Actions build attestations require an eligible plan.

Reproducibility evidence records the source revision, locked dependencies, toolchain, host, target, features, profile and observable environment. For archives, record how entry order, paths, times and modes are normalized. Compare independently built outputs by digest and verify readback at the distribution boundary. Signature, checksum verification and independent rebuild equality answer separate questions. [Reproducibility obligations](../../OPEN_GAPS.md#historical-obligation-routing)

## Public discovery and release acceptance

For a public launch, a repository identity change, or a release that changes how people find or obtain Gift, record the affected entry points and verify them against the public deployment or release. Use the product name and category together as **Gift programming language** in the repository description and site entry points. Derive live status from the service that owns it and record the revision, release tag, or public URL used as evidence.

| Entry point | Acceptance evidence |
| --- | --- |
| GitHub search and profile | Read back the public description, website link, and Topics. Topics describe the published language, compiler, verifier, and supported targets. View the organization profile signed out, follow its Gift link, and check the repository's sharing preview. |
| Website and search | Fetch the canonical HTTPS home, docs, quickstart, examples, and Playground. Check the rendered title and description, crawl access, sitemap, sharing metadata, redirects, and language alternates for translated pages. Use the public URL or the search engine's inspection tool to check discoverability. |
| First successful use | Follow the README and website as a new visitor. Confirm that the browser demo runs real WASM for the advertised example and that the advertised install path works on each claimed host and target. Test public download separately from any installer that requires an authenticated session. |
| Evidence behind claims | Reproduce the advertised success and rejection paths with the exact build or deployment. For a certificate-binding demo, accept the original source and reject a changed source with the original certificate. Use the [trust boundary](../../TRUST_BOUNDARY.md) for the scope of each proof claim. |
| Versions and distribution | Follow the signed [release procedure](#release-procedure). Check the immutable release page, notes, assets, checksums, and download path. Keep existing historical tags addressable. For any advertised package or editor listing, verify the publisher, version, installation path, and links back to the canonical project. |
| Contribution and announcements | Check the support routes, issue forms, and contributor entry points. Use `good first issue` for real tasks with bounded acceptance criteria. Point announcements, community listings, and demos to an entry point a reader can use immediately. |
| Follow-up | Review search impressions, referrals, successful demo runs, asset downloads, and reproducible reports as separate signals where those measurements are available. Record the observed failure point before changing copy, distribution, or onboarding. |

### GitHub namespace changes

Before changing an organization or repository namespace, inventory the current repository ID, owned repositories, canonical site URLs, and references used by installers, editor packages, documentation, remotes, workflows, integrations, package registries and organization mentions. Record the mapping from old to new entry points and the owner of each change. Historical links should remain traceable to their original records.

After the change, read back the repository ID and the new owner and repository name. Test public web and Git endpoints, the website, installer defaults, latest release and asset links, and referenced integrations from the new namespace. Read them back as a signed-out visitor wherever public access is part of the contract. GitHub repository redirects can help existing visitors while canonical links are updated. Old organization profiles, organization-scoped API routes and team mentions require separate checks. [GitHub organization rename behavior](https://docs.github.com/en/organizations/managing-organization-settings/renaming-an-organization)

## Actions inventory

GitHub accepted retirement of all 131 old repository-defined workflows. It still reports three GitHub-managed entries for Dependabot updates, the dependency graph, and default CodeQL. The repository workflow API rejects disabling those entries. The three workflows defined on `main` are CI, CodeQL, and Release. Private code scanning returned an entitlement error. The existing `main-code-scanning` rule is retained.

The ARM-host CI test command enables the existing `cranelift-cross` feature because its object tests exercise x86 ELF. Release builds keep their default feature set. The Linux ARM release runner installs the target's cross compiler and libc development headers together.

CI and release both install the checksum-pinned elan asset through the same GitHub release download step. The step retries failed downloads before verifying the checksum and uses the Lean version from the proof workspace.
