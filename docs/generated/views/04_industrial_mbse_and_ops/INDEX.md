# 04. Industrial MBSE, Automation & Production Ops — gift_project

[Master Engineering Index](../../README.md) · Offline HTML Atlas (`on-demand`, `.gitignore`-excluded) · [Manifest](../../engineering_manifest.json)

SysML v2 MBSE, IEC 61131-3 PLCopen XML SFC/ST, CycloneDX 1.5 SLSA SBOM, and W3C Observability / SIGTERM Drain.

## Diagrams

| Diagram | Files | Nodes / Edges | Purpose |
| --- | --- | --- | --- |
| **SysML v2 Textual Model & Block/State Graph** | [SVG](sysml_v2_mbse.svg) | 82 / 82 | OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs. |
| **PLCopen XML (IEC 61131-3 SFC & ST)** | [SVG](plcopen_iec61131_sfc.svg) | 7 / 6 | Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text. |
| **CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph** | [SVG](cyclonedx_slsa_sbom.svg) | 80 / 79 | Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries. |
| **Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology** | [SVG](prod_observability_sigterm.svg) | 625 / 627 | End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology. |

### SysML v2 Textual Model & Block/State Graph

OMG SysML v2 MBSE projection mapping Gift modules, designs, states, invariants, and requirements into standard textual notation and architecture graphs.

![SysML v2 Textual Model & Block/State Graph](sysml_v2_mbse.svg)

### PLCopen XML (IEC 61131-3 SFC & ST)

Vendor-neutral IEC 61131-3 PLCopen TC6 XML projection (TIA Portal / TwinCAT / CODESYS) mapping Gift design states to SFC steps/transitions and guards to Structured Text.

![PLCopen XML (IEC 61131-3 SFC & ST)](plcopen_iec61131_sfc.svg)

### CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph

Cryptographically hashed CycloneDX 1.5 Software Bill of Materials and SLSA v1.0 reproducible build provenance dependency graph across workspace crates, modules, stdlib, and Zone C FFI boundaries.

![CycloneDX 1.5 SBOM & SLSA Provenance Dependency Graph](cyclonedx_slsa_sbom.svg)

### Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology

End-to-end production telemetry, W3C TraceContext propagation across Zones A/B/C, Secret/PII redaction, and bounded SIGTERM graceful-drain shutdown topology.

![Production Observability, W3C TraceContext & SIGTERM Graceful-Drain Topology](prod_observability_sigterm.svg)

## Artifacts in `views/04_industrial_mbse_and_ops/`

| File | Description |
| --- | --- |
| [cyclonedx_slsa_sbom.cdx.json](cyclonedx_slsa_sbom.cdx.json) | CycloneDX 1.5 SBOM & SLSA Provenance |
| [plcopen_iec61131_sfc.xml](plcopen_iec61131_sfc.xml) | IEC 61131-3 PLCopen XML (SFC / Structured Text) |
| [prod_observability_sigterm.obs.json](prod_observability_sigterm.obs.json) | OpenTelemetry W3C TraceContext & SIGTERM Graceful-Drain Runbook |
| [sysml_v2_mbse.sysml](sysml_v2_mbse.sysml) | OMG SysML v2 Textual Model (MBSE) |

