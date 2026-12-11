# Planning research — RGT integration alignment

## Evidence reuse

**Decision** — Reuse the current support matrix, evidence schema, ledger, and compatibility validator. Retain schema v2 and the existing matrix column order. The schema and validator lack a structured scope field. For each automatic claim, publish a scope reference that maps to both ledger observations and require a documented same-scope cross-check alongside the existing validator. Use the historical verification notes to establish project scope for the existing OpenCode pair.

**Rationale** — The existing validator already checks claims against native evidence, and the historical OpenCode run establishes project scope. Scope must be attributable before any claim can cover it. [Evidence guide](../../docs/compatibility/evidence/README.md) · [Validator](../../tests/contract/test_harness_compatibility.rs)

**Alternatives considered** — Adding scope to the machine-readable schema would enable automated scope checks but expand the public contract and require updating its mirror. A parallel ledger would duplicate validation.

## Host selection

**Decision** — Start with OpenCode and use Codex as the second host if a suitable native session is available. If blocked, record the reason and use one accessible existing host where feasible. Attempt one instruction-only workflow when available. Record the version, provider or session prerequisites, and access limits before interpreting results.

**Rationale** — The OpenCode project session is the known native baseline and documents the final-newline limitation. Codex has a specific shell-path documentation gap. A binary version probe establishes availability of the executable only. [Native baseline](../../docs/compatibility/verification.md#native-opencode-read-acceptance-2026-09-26) · [Support matrix](../../docs/compatibility/support-matrix.md)

**Alternatives considered** — Fixture-only runs remain useful for deterministic regressions. Exhaustive client and scope testing exceeds the selected slice.

## Documentation and contract uncertainty

**Decision** — Describe current Copilot scope from the installer and qualify unverified host behavior. Check current vendor contracts or actual native results before updating claims that depend on them. Use explicit blocked or unsupported outcomes when checks cannot be completed.

**Rationale** — The assessment established local scope asymmetry and lacked current upstream access. The Codex shell path can be documented as a candidate based on the parser. [Installer](../../src/hooks/installer.rs) · [Parser](../../src/hooks/parser.rs)

**Alternatives considered** — Promoting claims based on shared Copilot artifacts or assuming OpenCode display normalization is safe would exceed the evidence.
