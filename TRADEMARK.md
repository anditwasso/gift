> **Language**: **English** | [简体中文](docs/i18n/zh-CN/TRADEMARK.md)

# Gift Trademark and Brand Usage Policy

This policy governs the use of the **Gift** name, marks, and logos associated with the Gift programming language and compiler toolchain (`https://github.com/sec-platform/gift`).

## 1. Purpose and Separation from Copyright Licenses

The Gift project publishes its source code under the Mozilla Public License, v. 2.0 ([`LICENSE`](./LICENSE)) and its documentation and normative specifications under the Creative Commons Attribution 4.0 International License, as recorded in [`REUSE.toml`](./REUSE.toml) and [`NOTICE`](./NOTICE).

Copyright and patent licenses do **not** grant trademark rights. You are free to inspect, compile, redistribute, and fork Gift software and documentation in accordance with those licenses, but your right to use the Gift name and marks is governed solely by this policy and applicable trademark law. The goal of this policy is to encourage community adoption and clear communication while preventing user confusion about official releases, conformance, and verification guarantees.

## 2. Covered Marks

This policy applies to the following marks ("Gift Marks"), whether registered or unregistered:

- The word mark **"Gift"** when used in connection with programming languages, compilers, verifiers, formal specifications, or software development toolchains.
- The toolchain identifier **`giftc`** and the package/organization namespace **`gift-lang`**.
- Any official Gift logos, wordmarks, icons, or conformance badges published in the official repository (`https://github.com/sec-platform/gift`).

## 3. Permitted Uses (No Prior Written Permission Required)

You may use the Gift Marks without prior written permission in the following ways, provided your use is truthful, non-disparaging, and does not imply official sponsorship or endorsement:

1. **Factual and Nominative Reference**: Referring to the Gift language, compiler, specifications, or formal proofs in technical articles, academic papers, books, blog posts, presentations, documentation, or comparative benchmarks.
2. **Unmodified Redistribution**: Redistributing exact, unmodified source or binary releases obtained from the official Gift repository under [`LICENSE`](./LICENSE) while retaining all copyright, license, and [`NOTICE`](./NOTICE) attributions.
3. **Ecosystem Packages, Libraries, and Tooling**: Stating that an independent library, editor plugin, formatter integration, host adapter, or educational resource works with Gift (for example, "`acme-lsp` for Gift" or "Gift syntax highlighting for Editor X"), provided the project's own name is distinct and does not begin with or impersonate an official `gift-lang` package.
4. **Community Meetups and Non-Commercial Events**: Using the Gift name descriptively for local, non-commercial user groups, study groups, or meetups (for example, "Gift Berlin Meetup"), provided the event page clearly states that it is community-organized and not an official event of the Gift project.
5. **Descriptive Fork Attribution**: Stating truthfully that a forked or derivative project is "based on Gift" or "forked from Gift" in documentation and license notices, while using a distinct primary name for the derivative work.

## 4. Restricted Uses (Prior Written Permission Required)

You MUST obtain prior written permission from the Gift project stewards (see §6) before using any Gift Mark in the following ways:

1. **Modified Compilers, Verifiers, or Language Dialects**: You MAY fork and modify Gift under [`LICENSE`](./LICENSE), including altering the Clean Spec grammar, compiler passes, Wall 2 verifier (`crates/gift-tcb-core/`, `tcb/`, `bin/gift-verifier/`), or Lean 4 proof assumptions. However, you MUST NOT distribute modified binaries, modified compilers, or modified dialects under the name "Gift" or `giftc` in a manner that suggests they are official Gift releases or satisfy official Gift verification invariants.
2. **Implied Official Endorsement or Affiliation**: Using Gift Marks in a way that suggests your company, product, service, training course, or publication is officially endorsed, sponsored, certified, or operated by the Gift project or `@QzCrane`.
3. **Domains, Organization Names, and Social Handles**: Registering domain names, GitHub organizations, package-registry namespaces, or social media handles that use "Gift" or `gift-lang` as the primary brand in a way likely to confuse users into believing the channel is official.
4. **Commercial Products, Paid Services, and Merchandise**: Using Gift Marks as part of the primary brand of a commercial software product, paid hosting or verification service, paid certification program, or commercial merchandise.
5. **Altered Official Logos**: Modifying, distorting, recoloring outside published brand guidelines, or combining official Gift logos with third-party marks to create a composite logo.

## 5. Conformance and Verification Claims

Because Gift centers on deterministic compilation, frozen Clean Spec syntax, `#![forbid(unsafe_code)]`, and independent Wall 2 verification, accurate conformance claims are critical to users:

- A toolchain, fork, or implementation MUST NOT claim to be **"Gift Conformant"** or **"Gift Wall 2 Verified"** unless it satisfies [Clean Spec v1.0](./spec/00_CONSTITUTION_AND_BOUNDARIES.md), the frozen invariants in [`STABILITY.md`](./STABILITY.md), and the corresponding verification gates without weakening the evidence lattice or [Wall 2 TCB boundaries](./TRUST_BOUNDARY.md).
- Partial implementations or experimental prototypes SHOULD clearly label their scope (for example, "Experimental partial parser for Gift P-1").

## 6. Permissions, Questions, and Reporting Misuse

If you are unsure whether an intended use is permitted, wish to request written permission, or need to report suspected misuse of the Gift Marks, contact the project stewards via the official repository (`https://github.com/sec-platform/gift`) using the governance and support channels listed in [`MAINTAINERS.md`](./MAINTAINERS.md) and [`.github/SUPPORT.md`](./.github/SUPPORT.md).

## 7. Policy Updates

This policy may be updated periodically by `@QzCrane` in accordance with [`GOVERNANCE.md`](./GOVERNANCE.md). Substantive changes will be announced through the repository and take effect upon publication.
