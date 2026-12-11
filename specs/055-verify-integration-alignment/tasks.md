# Tasks — Verify RGT integration alignment

**Inputs** — [Spec](spec.md), [plan](plan.md), [research](research.md), [data model](data-model.md), [evidence contract](contracts/compatibility-evidence.md), and [quickstart](quickstart.md).

## Format and paths

Task paths are relative to the repository root unless linked to a feature artifact. [P] marks independent work on separate files. Story labels map to the specification priorities.

## Phase 1 — Setup

**Branch prerequisite** — Before making implementation changes, create or switch to a feature branch based on `develop`, as required by the [constitution](../../.specify/memory/constitution.md#development-workflow).

- [X] T001 Build and identify the validation binary with the offline build and version checks from `specs/055-verify-integration-alignment/quickstart.md`.
- [X] T002 Perform the deterministic baseline checks in `specs/055-verify-integration-alignment/quickstart.md` and retain the results for comparison with the final validation.

## Phase 2 — Foundational

- [X] T003 Map the existing OpenCode success and no-value records in `docs/compatibility/evidence/observations.json` to their project-scope verification note. Add that pairing and the scope-review procedure to `docs/compatibility/evidence/README.md` using [the evidence contract](contracts/compatibility-evidence.md) and [data-model.md](data-model.md) `Native automatic observation.installation scope`.

## Phase 3 — User Story 1 · Determine how to record values (P1, MVP)

**Goal** — Users can identify supported setup scopes, capture evidence, and the manual fallback for their workflow.

**Independent test** — Walk the 15 published surfaces and verify that each exposes scope, capture status, and applicable fallback. Check the two Copilot hosts, the Codex shell-read candidate, and the OpenCode newline exception individually.

- [X] T004 [P] [US1] Reconcile scope, capture status, and manual fallback across all 15 entries in `docs/compatibility/support-matrix.md`, preserving the validator's column order and referencing the demonstrated scope for the existing OpenCode claim. Use [data-model.md](data-model.md) `Compatibility entry.supported installation scope`, `Compatibility entry.capture status`, and `Compatibility entry.fallback`.
- [X] T005 [P] [US1] Describe Chat and CLI setup separately in `docs/compatibility/surfaces/copilot-chat.md` and `docs/compatibility/surfaces/copilot-cli.md` using the installer for local behavior. Verify current vendor contracts or native results before changing any upstream-dependent claim.
- [X] T006 [P] [US1] Document the recognized Codex shell-read candidate separately from dedicated file reads in `docs/compatibility/surfaces/codex.md`. Qualify candidate eligibility using `src/hooks/parser.rs` and provide the manual fallback.
- [X] T007 [P] [US1] Document the OpenCode terminal-newline exclusion and fallback in `docs/compatibility/surfaces/opencode.md` using the historical native observation.
- [X] T008 [US1] Review the 15 surfaces in `docs/compatibility/support-matrix.md` and the four updated surface guides against FR-001, FR-002, and SC-001. Resolve conflicting language in those files and align the README supported-tools section if affected.

## Phase 4 — User Story 2 · Rely on native capture evidence (P2)

**Goal** — Automatic claims have native evidence for the stated client environment and preserve host results.

**Independent test** — Check the eligible and no-value outcomes for each published automatic claim and verify specific limitations for blocked paths.

- [X] T009 [US2] Run or attempt the OpenCode complete, no-value, final-newline, and partial-read cases in `specs/055-verify-integration-alignment/quickstart.md` in an isolated project. Record outcomes or specific limitations in `docs/compatibility/verification.md` using [data-model.md](data-model.md) `Verification limitation.specific blocker or unsupported result form`, `Verification limitation.effect on claim`, and `Verification limitation.fallback`.
- [X] T010 [US2] Attempt Codex after OpenCode. Record actual tool and result shape, hook trust/loading, and capture outcome or blocker in `docs/compatibility/verification.md`. If Codex is inaccessible, exercise one other accessible existing host when feasible using `specs/055-verify-integration-alignment/quickstart.md`.
- [X] T011 [US2] Cross-check both observations for every automatic claim against [the evidence contract](contracts/compatibility-evidence.md). Preserve or publish only supported claims in `docs/compatibility/support-matrix.md`, link their matching scopes in `docs/compatibility/verification.md`, and add qualifying redacted observations to `docs/compatibility/evidence/observations.json`. Apply [data-model.md](data-model.md) `Compatibility entry.surface`, `Compatibility entry.read path`, and `Native automatic observation.surface`, `Native automatic observation.client and RGT versions`, `Native automatic observation.OS`, `Native automatic observation.architecture`, `Native automatic observation.installation scope`, `Native automatic observation.read path`, `Native automatic observation.registration loaded`, `Native automatic observation.outcome`, `Native automatic observation.result preservation`, `Native automatic observation.neutral response acceptance`, and `Native automatic observation.captured values and lineage`.

## Phase 5 — User Story 3 · Record values in an instruction-only host (P3)

**Goal** — Establish whether the selected host loads the manual guidance and yields expected provenance.

**Independent test** — Observe the guidance and verify the resulting values in one accessible instruction-only workflow, or check that the access limitation is recorded and the workflow remains unverified.

- [X] T012 [P] [US3] Select at most one accessible instruction-only host from `docs/compatibility/support-matrix.md`. Follow the manual scenario in `specs/055-verify-integration-alignment/quickstart.md` with synthetic input, or identify the concrete access limitation. Use [data-model.md](data-model.md) `Manual workflow observation.guidance-loading outcome`, `Manual workflow observation.input method`, `Manual workflow observation.expected values`, and `Manual workflow observation.observed provenance`.
- [X] T013 [US3] Record manual results or the access limitation in `docs/compatibility/verification.md` and keep manual observations distinct from automatic pairs. Apply [data-model.md](data-model.md) `Manual workflow observation.surface`, `Manual workflow observation.host version`, `Manual workflow observation.platform`, `Manual workflow observation.scope`, `Verification limitation.selected workflow`, and `Verification limitation.attempted environment`.

## Phase 6 — Polish and cross-cutting concerns

- [X] T014 Review new evidence in `docs/compatibility/evidence/observations.json` and `docs/compatibility/verification.md` for redaction, provenance, same-scope traceability, and zero new roots for each qualifying no-value case. Cross-check the claims in `docs/compatibility/support-matrix.md` against the observations and limitations.
- [X] T015 Rerun the deterministic validations in `specs/055-verify-integration-alignment/quickstart.md` and record pass/fail and any validation gaps in `docs/compatibility/verification.md`.

## Dependencies and execution order

- T001 precedes T002. Both precede T003. All stories depend on T003.
- US1 delivers independently with existing evidence. T004–T007 can run in parallel on distinct files. T008 follows all four.
- US2 runs T009 then T010 in the required host order. These native checks can run alongside US1 in isolated projects. T011 follows both checks and T008 to avoid conflicting edits to the matrix.
- US3 can run T012 alongside US1 or US2 after T003. T013 follows T012. When US2 and US3 are both in flight, serialize T013 with the US2 edits to the verification notes.
- T014 follows all story outputs. T015 follows T014.

## Parallel examples

| Story | Parallel work |
| --- | --- |
| US1 | Update the matrix, Copilot notes, Codex note, and OpenCode note independently after the foundation. |
| US2 | Run the OpenCode native check alongside the independent documentation edits. Start the second host only after the OpenCode attempt. |
| US3 | Exercise the manual workflow in its own project while another story runs. When both stories are in flight, coordinate writes to the shared verification notes. |

## Implementation strategy

Deliver US1 as the MVP and verify its 15-surface review. Add US2's scoped native outcomes and US3's manual result or access limitation as independent increments. Finish with a cross-check of the published evidence, claims, and existing deterministic tests.

## Phase 7: Convergence

- [X] T016 Update the claim rules in `docs/compatibility/support-matrix.md` to require matching installation scope for the native success and no-value observations and link to the scope review in `docs/compatibility/evidence/README.md`. Preserve schema v2 and the verified table format per FR-004 and SC-002 (partial)
