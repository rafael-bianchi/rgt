# Feature Specification — Verify RGT integration alignment

**Feature Branch** — `docs/verify-integration-alignment`

**Created** — 2026-12-10

**Status** — Draft

**Input** — Integration alignment assessment handoff for focused native verification.

## User Scenarios & Testing *(mandatory)*

### User Story 1 — Determine how to record values (Priority P1)

As a developer configuring RGT, I can identify the applicable installation scope and whether my read path has verified automatic capture, so I know when to record values manually.

**Why this priority** — Users need recording guidance before relying on the graph.

**Independent Test** — Review the documented integration inventory and use it to determine the recording workflow for each surface.

**Acceptance Scenarios**

1. **Given** a Copilot user, **When** they consult setup guidance, **Then** they can distinguish Chat and CLI installation scopes, capture status, and fallback.
2. **Given** a Codex user, **When** they look up a recognized shell read, **Then** they can identify it as a candidate with its own evidence status and find the fallback if it is unverified.
3. **Given** an OpenCode result whose display drops the source's final newline, **When** the user checks eligibility, **Then** the guidance explains the historical exclusion, current verification status, and the manual recording path.

### User Story 2 — Rely on native capture evidence (Priority P2)

As a developer relying on automatic capture, I can check that a normal read in the stated client environment records traceable values and preserves the host's result.

**Why this priority** — Native behavior determines whether capture claims are dependable.

**Independent Test** — Use a native client session with synthetic source values to compare a complete eligible read and an ineligible read in the same environment.

**Acceptance Scenarios**

1. **Given** an accessible native host and a complete matching read on a path claimed as automatic, **When** the read completes, **Then** expected values have source lineage and capture attribution, and the host result is unchanged.
2. **Given** the same client version, platform, scope, read path, and RGT version, **When** a complete read returns a file with no trackable values, or a qualifying partial or failed read occurs, **Then** it produces no new roots and preserves the host result or error. The complete no-value read can qualify for the native evidence pair.
3. **Given** a synthetic OpenCode source with trackable values, **When** the host returns a partial read, **Then** it adds zero roots and preserves the host result. Check this separately from the complete no-value read.
4. **Given** a selected path whose host is inaccessible or whose result is ineligible, **When** the outcome is published, **Then** the evidence identifies the limitation and tells users how to record values manually where applicable.

### User Story 3 — Record values in an instruction-only host (Priority P3)

As a developer using an instruction-only integration, I can follow the guidance and verify that my values entered the graph through manual recording.

**Why this priority** — Some hosts expose insufficient completed source content for automatic capture.

**Independent Test** — In one accessible instruction-only host, observe the loaded guidance, follow the documented recording workflow, and inspect the result.

**Acceptance Scenarios**

1. **Given** an accessible instruction-only host and a synthetic source, **When** the user follows the loaded recording guidance, **Then** the graph contains the expected values with provenance appropriate to the selected input method.
2. **Given** no accessible instruction-only host, **When** the review finishes, **Then** it records the access limitation and the workflow remains unverified.

### Edge Cases

- A registration can be present while trust, workspace mode, or precedence prevents the client from loading it.
- Results that are partial, failed, path-only, or mismatched leave root values unrecorded automatically. This includes OpenCode display text that omits a source newline and fails the existing comparison.
- A passing outcome for one version, platform, or installation scope applies to that combination.
- Chat and CLI may share capture attribution. Evidence identifies the actual host independently.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001** — Compatibility guidance MUST identify installation scope, capture status, and applicable manual fallback for every documented surface. It MUST distinguish local registration from native capture and distinguish Copilot Chat from Copilot CLI.
- **FR-002** — Compatibility guidance MUST cover Codex's recognized shell-read candidate separately from dedicated file reads and document the historical OpenCode final-newline exclusion and distinguish it from current verification status.
- **FR-003** — Verification MUST start with OpenCode and attempt a second existing host, with Codex as the initial candidate when accessible. OpenCode verification MUST cover complete matching reads, final-newline omission where reproduced, and partial reads. Each selected workflow MUST have a recorded outcome or a specific access or capability limitation.
- **FR-004** — Each automatic capture claim MUST have a native success and a native no-value outcome for the same host, client version, platform, read path, installation scope, and RGT version. Success evidence MUST show expected values, source lineage, capture attribution, and unchanged host output. The no-value outcome MUST show no new roots and unchanged host output.
- **FR-005** — When an instruction-only host is accessible, verification MUST observe guidance loading and demonstrate one documented manual workflow with expected values and provenance. When access is unavailable, its verification status MUST remain explicit.
- **FR-006** — Published verification evidence MUST use synthetic sources and omit secrets, private paths, and raw session content. Any update to a claim that depends on an upstream contract MUST use a checked contract or an observed native result.

### Key Entities *(include if feature involves data)*

- **Compatibility entry** — Documented host, read path, installation scope, capture status, and applicable recording guidance.
- **Native observation** — Host, client version, platform, installation scope, RGT version, read path, and outcome, with provenance and host-output evidence when applicable.
- **Verification limitation** — An access or capability constraint affecting a selected workflow and its corresponding support claim.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001** — All 15 currently documented surfaces let a user identify installation scope, capture status, and applicable fallback. A reviewer can distinguish both Copilot hosts and find guidance for Codex shell reads and OpenCode's newline case.
- **SC-002** — Every published automatic claim has the paired native evidence defined in FR-004. Every selected native workflow has a recorded outcome or a specific limitation.
- **SC-003** — One instruction-only workflow demonstrates successful manual recording with attributable provenance if an eligible host is accessible. Otherwise, users can see that the workflow remains unverified and why.
- **SC-004** — In each native no-value case used as evidence, the graph gains zero roots and the host result is preserved.

## Assumptions

- The existing OpenCode project-scope evidence is the starting baseline. Host access and current upstream contracts remain to be confirmed.
- The first verification slice covers OpenCode, one additional existing host, and at most one instruction-only workflow. Checks use the available platform and clearly identified installation scope.
- New client integrations, RTK parity, command rewriting, broad installer or adapter changes, and exhaustive version or operating system certification are outside this feature's scope.
- Evidence of user demand, missing-root frequency, and current RTK inventory gaps remains relevant to future scope decisions.
