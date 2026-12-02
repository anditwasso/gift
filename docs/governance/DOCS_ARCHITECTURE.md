> **Language**: **English** | [简体中文](../i18n/zh-CN/docs/governance/DOCS_ARCHITECTURE.md)

# Gift Documentation Architecture

[ADR-077](../adr/ADR-077_FIVE_PLANE_SSOT_DOCUMENTATION_ARCHITECTURE.md) records why Gift adopted five documentation planes. [ARCHITECTURE.toml](../ARCHITECTURE.toml) is the registry for page placement, current topic owners, and cross-cutting relations. The [documentation portal](../README.md) routes readers by intent.

## 1. Information placement

<a id="documentation-planes"></a>

| Key | Reader question | Authority and write policy |
| --- | --- | --- |
| `plane1` | What does the system require or implement? | [Clean Spec](../../spec/README.md), source, manifests, tests and Lean proofs. A discrepancy between specification and implementation is tracked in [open gaps](../../OPEN_GAPS.md) with its evidence. |
| `plane2` | Where do I start, and who owns the work? | Root contracts, delivery ledger, subsystem entry points, and the [agent index](../../AGENTS.md). Keep each entry substantive and refer to section owners for detail. |
| `plane3` | How do I learn, perform, look up, or understand a task? | [Diátaxis portal](../README.md), architecture, governance and decisions. Route decision history through the [ADR catalog](../adr/README.md). |
| `plane4` | What can be measured or enumerated from this checkout? | [Generated projections](../generated/README.md) with a named input and reproducible generator. Cite them for changing counts and observed inventories. |
| `plane5` | What did an earlier source say? | The [Git provenance portal](../archive/README.md) and retained superseded decision records. Record historical status and preserve exact Git revisions and paths for retired sources. Never leave enduring standard engineering knowledge solely in Plane 5. |

Use one current declaration for each fact. Retain historical claims as historical evidence, route still-relevant design to its current owner, and record unverified obligations in the gap ledger. **Enduring standard engineering information MUST NOT remain stranded in Git history**: whenever an artifact is retired, superseded, or consolidated, every rule, invariant, threshold, failure mode, workflow, and rationale that still governs engineering work MUST be extracted and organized directly into its owning Plane 1–3 authority so readers never need to excavate Git history for active standards. A retired file and a satisfied obligation are separate facts. A full object ID identifies revision content and availability depends on the repository retaining that revision.

For a predecessor obligation, retain its original ID and record a current review route keyed to that ID. The historical matrix owns the wording, original responsible subsystem and status at the time. The current ledger owns the acceptance or explicit superseding decision. When retiring another batch of assets, append a baseline with its pre-change Git revision, affected roots and inventory anchor. The gate compares each declared baseline with the live tree, validates the original blobs, and requires exactly one inventory row per retired path at its latest declared baseline. Preserve those revisions in integrated history or retained, fetched refs so CI and readers can resolve them. [Historical routing](../../OPEN_GAPS.md#historical-obligation-routing) · [Retirement inventory](../archive/README.md#retired-file-inventory) · [Registry](../ARCHITECTURE.toml)

## 2. Relations and MECE review

Identify the entity, its key, and the question the list answers before writing a list or table. Keep attributes about the same entity on one keyed row. Link to its owner for definitions. For a many-to-many relation, give the relationship its own key or show the mapping between the existing keys. For example, [verification law-to-boundary relationships](../concepts/VERIFICATION_AND_PROOF_MATRIX.md) and [human decision redlines](../architecture/RUST_QUALITY_DECIDABILITY_AND_ALGORITHMS.md) have different keys. A law may inform several redlines, and a redline may depend on several laws.

A list advertised as exhaustive MUST state its scope and membership rule. Across competing categories, every in-scope member MUST have exactly one assignment. Where facts are independent axes, such as implementation state and evidence strength, use fields or separate relations joined by stable IDs. For examples, workflows, precedence orders, stakeholder concerns, and other intentionally overlapping or open-ended material, state the relationship and scope. Give substantial claims a normative source, implementation, test, proof, or explicit gap. A green structure check verifies the encoded relationships.

In alignment with `RFC-004` (MECE specification and domain boundary governance) and `RFC-005` (terminology professionalism, `T0`–`T3` evidence-tier honesty, and zero-jargon trunk standards), every normative Plane 1–3 document MUST satisfy both **containing-boundary MECE** (no duplicate normative owners across sibling files) and **intrinsic-boundary MECE** (exhaustive, fail-closed coverage of states, bitfields, and error classes), MUST avoid standalone `---` horizontal rule dividers, and MUST exclude internal batch/diary jargon and promotional superlatives from active prose.

Register a cross-cutting relation in `[spines]` with one owner and direct links from its consumers. Add a `partitions` entry for a bounded keyed inventory with an explicit anchor immediately before the owner table. Use a machine-owned `source` when the universe can be extracted from implementation, or `members` for a curated taxonomy. The first column holds a single code-formatted key. Source-owned alias, output filename or diagnostic columns are verified alongside the keys. A missing row, duplicate row, stale key, or changed source-owned field fails the check. Review the meaning of each category and the validity of each row against its sources in the same change.

## 3. Knowledge changes

<a id="knowledge-changes"></a>

**Every useful knowledge increment MUST be integrated into the current information architecture.** Knowledge counts as useful if it can affect a decision, action, interpretation, verification, diagnosis, or recovery in a supported or explicitly planned scope. This includes indirect information carried by examples, counterexamples, diagrams, tests, machine registries, tools and observed failures. Apply the rule to additions, rewrites, consolidation, corrections and retirement. Record knowledge in its repository owner while the source and evidence are available.

1. **Extract the smallest independently useful units.** Read the original content and follow relationships, assumptions and evidence across the affected scope. Capture what changes the outcome, including prerequisites, invariants, exceptions, limits and units, failure behavior, rejected alternatives, rationale, operating steps, and verification conditions. Merge units only when their meaning, applicable inputs, observable consequences, and evidence boundaries agree. Count documents and semantic units separately.
2. **Integrate the content at the authority.** Write each applicable unit into its owning current spec, contract, guide, decision, test, or evidence record. Rebuild shared explanations around the current model. A diagram, projection, archive entry, route, or bare link can help find the owner. Integration requires the owner itself to contain enough information to use or verify the unit. Readers following the current entry point must be able to make the right decision or perform the intended check without reconstructing it from a retired source.
3. **Preserve meaning across revisions.** Retain stable IDs or exact source anchors. Preserve definitions and relationships, preconditions and exceptions, units and thresholds, and the observable success and failure cases. Record a deliberate semantic change with its decision, compatibility effect and rationale. For version-specific evidence, preserve the original inputs and interpretation. For incomplete work, put the exact unmet condition, evidence needed, and responsible boundary in the live gap owner. Retain rejected alternatives and invalid examples when they teach a decision still in use.
4. **Use one authority per claim.** Represent independent facts as fields or keyed relations. Derive machine-observable facts from named inputs and link to the source for interpretation. Retain editorial ownership for judgment. A view or diagram can change a decision only through the same reviewed change to that authority.
5. **Keep claims current and within their evidence.** Resolve conflicts against the current authority and the newest applicable, reproducible evidence. The latest edit date alone establishes chronology. Distinguish requirement, implementation, model theorem, fixture, measured result, emitted artifact and production readback. Record the revision, scope, environment, inputs and consumer needed to repeat or interpret a result. Update affected consumers and regenerate derived views in the same change. Contradictions, unknowns and missing evidence remain visible at the authority until they have a supported disposition.
6. **Verify in both directions before closure.** Review from each original semantic unit to the current text or executable rule and from each changed current claim back to its evidence or decision. Exercise representative accepted, rejected and boundary cases using current instructions alone. Check both positive and negative consumers for a changed interface. When retiring a source, verify that current consumers resolve its replacement. An incomplete scope stays open with a named owner and acceptance condition.

For formal requirements and invariants, retain the stable key, normative force, authority and section, applicability, and the verification method with its executable evidence or explicit gap. Record the decision rationale when it changes or explains the requirement. Keep these in their existing owner format and in the same reviewed change. A bounded register must declare its universe and use a mechanical coverage check when the source can enumerate the keys.

Use a decision test for retention. If removing a statement would change how a qualified reader chooses, applies, validates, rejects, diagnoses or recovers in an in-scope case, its substance belongs in the current owner. Review exact original language where interpretation depends on it. Retain original bytes separately as provenance. A complete path inventory, valid links and green structure checks establish their declared coverage. Semantic completeness requires the two-way review above.

These repository rules draw on the architecture, requirements and provenance references in [§5](#5-foundations-and-engineering-references).

## 4. Enforcement and evidence

<a id="3-enforcement-and-evidence"></a>

| Contract | Mechanical evidence | Review evidence |
| --- | --- | --- |
| Layout, ownership, and navigability | Each Markdown document and `llms.txt` has one registered classification. Current Plane 2–3 topic owners cover exactly the applicable pages. Links, anchors, active reachability without archive traversal, and historical portal shape are checked. | Page purpose and authority match its plane and topic. |
| Relations and inventories | Declared owners and consumer links are checked. Declared finite tables have exact row coverage and selected source-derived fields. Similarity checks also flag likely duplicate summaries and keyed lists. | Check unregistered lists, synonyms, smaller overlaps, missing relationships, and category definitions. A similarity threshold is a detection rule. |
| Provenance and retirement | The scoped baseline, current absence, original blobs, exact inventory keys and local owner links are checked. | Inspect what actually moved, which conditions and exceptions matter, and whether the receiving authority or gap preserves each applicable unit. |
| Projection integrity | The sync check compares generated output to the current inputs. The generated directory has an allowlist. | Source expressions and generated labels measure what the page claims. |
| Implementation and proof status | [Engineering gates](../../scripts/README.md) verify the properties defined by their tests, specs, and proofs. | Distinguish checked source or models, working fixtures, artifact verification, and release or production evidence (`T0`–`T3` per `RFC-005`). |

Run `just docs-check` after an information organization change. Run `just docs-sync` when projection inputs change. The [verification commands](../../scripts/README.md) also identify the broader checks for the affected source domain.

## 5. Foundations and engineering references

<a id="4-foundations-and-engineering-references"></a>

| Organizing decision | Foundation | Application in Gift |
| --- | --- | --- |
| Derive reproducible observations | Shannon's conditional entropy explains the intuition that a known input can determine an output. Rissanen's minimum description length motivates economical descriptions. | Compute measured facts from a declared checkout and toolchain. Preserve editorial decisions at their owner. [Shannon](https://doi.org/10.1002/j.1538-7305.1948.tb01338.x) · [Rissanen](https://doi.org/10.1016/0005-1098(78)90005-5) |
| Keep decisions and relationships addressable | Relational keys and dependencies from Codd. Module boundaries organized around design decisions from Parnas. | Key each relation and keep consumer views linked to its owner. [Codd](https://doi.org/10.1145/362384.362685) · [Parnas](https://doi.org/10.1145/361598.361623) |
| State the domain of a partition | For a declared universe \(U\), exhaustiveness is \(\bigcup_i S_i=U\) and mutual exclusivity is \(S_i\cap S_j=\varnothing\) for distinct parts. | Apply both obligations to genuine classifications. Declare the type of other relations so that the expected coverage is explicit. |
| Organize around reader intent and architecture concerns | Diátaxis distinguishes tutorial, how-to, reference and explanation. ISO/IEC/IEEE 42010 defines requirements for architecture descriptions and viewpoints. | Use the docs portal for reader intent and stakeholder concerns. Gift uses the 42010 terminology as a design reference. [Diátaxis](https://diataxis.fr/) · [ISO/IEC/IEEE 42010:2022](https://www.iso.org/standard/74393.html) |
| Preserve historical identity and derivation | Git records content-addressed objects. W3C PROV-DM models entities, activities, derivation and responsibility. | Record the original version, what changed, the receiving authority and its evidence. [Git object model](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects) · [W3C PROV-DM](https://www.w3.org/TR/prov-dm/) |
| Make requirements reviewable | ISO/IEC/IEEE 29148 specifies requirements engineering information items. BCP 14 gives normative keywords precise meaning. | Keep the requirement ID, applicability, authority, verification scope, evidence or gap, and decision rationale together. [ISO/IEC/IEEE 29148:2018](https://www.iso.org/standard/72089.html) · [RFC 2119](https://www.rfc-editor.org/rfc/rfc2119) · [RFC 8174](https://www.rfc-editor.org/rfc/rfc8174) |

Domain standards are interpreted where their constraints apply. The [Clean Spec](../../spec/README.md) owns grammar, numeric and wire contracts. The [trust boundary](../../TRUST_BOUNDARY.md) owns verification and security claims. [Repository hygiene](REPOSITORY_HYGIENE.md) owns release and licensing procedures. A standard cited as influence is evidence of the design rationale. A conformance claim requires a scoped obligation and verification record.
