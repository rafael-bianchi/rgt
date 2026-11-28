---

description: "Task list for Harness & Hook Modernization"
---

# Tasks: Harness & Hook Modernization

**Input**: Design documents from `/specs/054-harness-hook-modernization/`

**Prerequisites**: [plan.md](plan.md) (required), [spec.md](spec.md) (required for user stories), [research.md](research.md), [data-model.md](data-model.md), [contracts/](contracts/), [quickstart.md](quickstart.md)

**Tests**: Deterministic unit, contract, and integration test tasks are included for each phase per Constitution Principle IX (Test-Driven Verification).

**Organization**: Tasks are grouped by user story to enable independent implementation and testing of each story.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Can run in parallel (different files, no dependencies)
- **[Story]**: Which user story this task belongs to (e.g., US1, US2, US3, US4, US5)
- Include exact file paths in descriptions

## Path Conventions

- **Single project**: `src/`, `tests/`, `docs/` at repository root
- Paths follow the concrete layout documented in [plan.md](plan.md)

---

## Phase 1: Setup (Shared Infrastructure)

**Purpose**: Verify the existing baseline compiles, passes lints, and runs hook/doctor/compatibility tests cleanly before edits begin.

- [X] T001 Verify baseline formatting, clippy lints, and existing hook/doctor/compatibility test suites in `src/hooks/` and `tests/` (`cargo fmt --all -- --check && cargo clippy --all-targets && cargo test --test test_hook_editors --test test_hook_parsers --test hook_surfaces --test test_paths --test test_hook_installer_contract --test test_hooks_installer --test test_hooks_contract --test test_doctor_contract --test test_harness_compatibility`)

---

## Phase 2: Foundational (Blocking Prerequisites)

**Purpose**: Shared config-editing primitives (JSONC obsolete-entry removal, Antigravity named-hook JSONC handling, TOML `[[hooks]]` helpers, zero-dependency YAML list editing), cross-platform path resolvers, and `.rgt.bak` legacy cleanup helpers required by multiple user stories.

**⚠️ CRITICAL**: No user story work can begin until this phase is complete.

- [X] T002 [P] Add unit tests for JSONC obsolete-entry stripping (`jsonc_remove_rgt_hook_entries`), Antigravity named-hook JSONC inspection/merging, TOML `[[hooks]]` editing/stripping, and format-preserving YAML list editing (`yaml_ensure_list_value`, `yaml_read_list_values`) in `tests/unit/hook_editors.rs`
- [X] T003 [P] Add cross-platform unit tests for modernized Copilot (`.github/hooks/rgt.json`, `~/.copilot/hooks/rgt.json`), Cline (POSIX `PostToolUse`, Windows `PostToolUse.ps1`, `.clinerules/rgt.md`), and Antigravity (`~/.gemini/config/hooks.json`, `~/.gemini/config/rules/antigravity-rgt-rules.md`) path resolvers in `tests/unit/paths.rs`
- [X] T004 Implement `jsonc_remove_rgt_hook_entries`, Antigravity named-hook callback extraction/merging in `jsonc_hook_callbacks`, and TOML `[[hooks]]`/obsolete-entry stripping helpers in `src/hooks/editor.rs` per `data-model.md` (`LegacyMigrationDescriptor`, `RegistrationArtifact`) and `contracts/hook-schemas.md`
- [X] T005 Implement zero-dependency format-preserving YAML sequence helpers (`yaml_ensure_list_value`, `yaml_read_list_values`) in `src/hooks/editor.rs` per `research.md` (`R-001`) and `contracts/hook-schemas.md`
- [X] T006 [P] Implement cross-platform path helpers (`copilot_workspace_hooks_json`, `copilot_cli_hooks_json`, `cline_hook_path_for`, `cline_project_guidance_path`, `antigravity_hooks_json`, updated `antigravity_guidance_path`, `antigravity_legacy_global_guidance_path`) in `src/hooks/paths.rs` per `data-model.md` (`RegistrationArtifact`)
- [X] T007 Implement shared `.rgt.bak` backup-and-strip/delete legacy cleanup helpers (`remove_legacy_file_with_backup`, `strip_jsonc_legacy_hook_path`, `strip_toml_legacy_entry`) in `src/hooks/installer.rs` per `data-model.md` (`LegacyMigrationDescriptor`)

**Checkpoint**: Foundation ready — user story implementation can now begin.

---

## Phase 3: User Story 1 - Repair Outdated Native Hook & Plugin Contracts (Priority: P1) 🎯 MVP

**Goal**: Modernize Gemini CLI, GitHub Copilot (VS Code Chat & CLI), Mistral Vibe, Pi, and Hermes to emit valid 2026 hook/plugin artifacts and parse completed file-read and command-read payloads (while retaining unambiguous legacy fallbacks).

**Independent Test**: Initialize clean project and user environments for `gemini`, `copilot`, `vibe`, `pi`, and `hermes`; verify every generated file matches `contracts/hook-schemas.md`; replay representative completed-read, legacy fallback, and error/truncated/pre-event stdin payloads and confirm values are recorded only for complete snapshot-matching reads.

### Tests for User Story 1

> **NOTE: Write these tests FIRST, ensure they FAIL before implementation**

- [X] T008 [P] [US1] Add parser unit tests for Gemini `AfterTool` `read_file` (`llmContent`), Copilot v1 object & stringified `toolArgs` + `toolResult.textResultForLlm`/`resultType`, Vibe `post_tool`, Pi `tool_result` (`read`/`bash`), and Hermes `post_tool_call` (plus error/truncation/pre-event gates and legacy fallbacks) in `tests/unit/hook_parsers.rs`
- [X] T009 [P] [US1] Add installer contract tests for fresh Gemini nested `settings.json`, Copilot dedicated `.github/hooks/rgt.json` & `~/.copilot/hooks/rgt.json` (including non-RGT `rgt.json` conflict), Vibe `.vibe/hooks.toml` `[[hooks]]`, Pi default-export `rgt.ts`, and Hermes `__init__.py`/`plugin.yaml`/`config.yaml` in `tests/contract/hook_installer.rs`

### Implementation for User Story 1

- [X] T010 [P] [US1] Update Pi extension (`export default function (pi)`) and Hermes plugin (`__init__.py` `register(ctx)` + `plugin.yaml` `provides_hooks: [post_tool_call]`) glue templates in `src/hooks/glue/mod.rs` per `contracts/hook-schemas.md`
- [X] T011 [P] [US1] Implement `gemini_dialect`, updated `copilot_dialect`, `vibe_dialect`, `pi_dialect`, and `hermes_dialect` with unambiguous legacy fallbacks in `src/hooks/parser.rs` enforcing `data-model.md` (`NormalizedCapture.phase`, `NormalizedCapture.outcome_evidence`, `NormalizedCapture.content_complete`, `NormalizedCapture.completed_content`)
- [X] T012 [US1] Modernize `write_gemini` (nested `AfterTool` in `.gemini/settings.json` / `~/.gemini/settings.json`, retiring `hooks.toml`) and `write_copilot` (dedicated `.github/hooks/rgt.json` & `~/.copilot/hooks/rgt.json` with ownership conflict protection) in `src/hooks/installer.rs`, and keep `copilot-chat`, `copilot-cli`, and `gemini` descriptors synchronized in `src/hooks/registration.rs` per `contracts/hook-schemas.md` and `data-model.md` (`ClientSurface.registration_kind`, `ClientSurface.capture_tier`, `ClientSurface.read_paths`, `RegistrationArtifact`)
- [X] T013 [US1] Modernize `write_vibe` (`[[hooks]]` `type = "post_tool"` in `hooks.toml`), `write_pi` (default export + legacy RGT ownership recognition), and `write_hermes` (`__init__.py`, `plugin.yaml`, `config.yaml` enablement) in `src/hooks/installer.rs` per `contracts/hook-schemas.md` and `data-model.md` (`RegistrationArtifact`)

**Checkpoint**: User Story 1 (MVP) is independently functional and testable across all 5 repaired client contracts.

---

## Phase 4: User Story 2 - Fix Claude Code & Cursor Capture Gaps and Eliminate No-Op Hook Spawns (Priority: P1)

**Goal**: Eliminate wasted pre-tool and edit/write hook process spawns on Claude Code and Cursor, support plain-string and structured-object `tool_response` payloads on Claude Code (preserving PDF capture), and capture Cursor native `Read` and `Shell` `tool_output` payloads.

**Independent Test**: Initialize Claude Code and Cursor in isolated environments, verify zero `PreToolUse`/`preToolUse` entries and `Read|Bash` / `Shell|Read` matchers, and replay Claude string/object/PDF `tool_response` and Cursor `Read`/`Shell` `tool_output` payloads.

### Tests for User Story 2

- [X] T014 [P] [US2] Add parser unit tests for Claude Code plain-string `tool_response` (raw & line-numbered), structured-object fallback, PDF envelope preservation, and Cursor `postToolUse` `Read`/`Shell` `tool_output` (plus BOM-prefixed stdin and legacy `tool_response` fallback) in `tests/unit/hook_parsers.rs`
- [X] T015 [P] [US2] Add installer contract tests confirming Claude Code registers `PostToolUse` only with matcher `Read|Bash` and Cursor registers `postToolUse` only with matcher `Shell|Read` (zero `PreToolUse`/`preToolUse` entries) in `tests/contract/hook_installer.rs`

### Implementation for User Story 2

- [X] T016 [P] [US2] Update `default_dialect` and Cursor event parsing in `src/hooks/parser.rs` to accept string and object `tool_response` (preserving PDF envelopes) and Cursor `tool_output` for `Read`/`Shell` per `data-model.md` (`NormalizedCapture.completed_content`, `NormalizedCapture.content_complete`, `NormalizedCapture.outcome_evidence`)
- [X] T017 [US2] Update `write_claude_code` (`PostToolUse` only with matcher `Read|Bash`) and `write_cursor` (`postToolUse` only with matcher `Shell|Read`) in `src/hooks/installer.rs` per `contracts/hook-schemas.md`

**Checkpoint**: User Stories 1 and 2 are independently functional and testable.

---

## Phase 5: User Story 3 - Promote Cline and Antigravity to Native Hooks & Fix Antigravity Global Path (Priority: P2)

**Goal**: Promote Cline to native cross-platform `PostToolUse` script hooks (`PostToolUse` POSIX / `PostToolUse.ps1` Windows) with completed `read_file` capture, and promote Antigravity to `PostToolUse`-only native hooks (`.agents/hooks.json` / `~/.gemini/config/hooks.json`) while correcting its global path to `~/.gemini/config/` and gating args-only events from creating unverified values.

**Independent Test**: Run `rgt init` and `rgt init -g` for `cline` and `antigravity`; verify POSIX `0o755` and Windows `.ps1` script contracts, conflict preservation, and `~/.gemini/config/` global paths; feed a Cline `read_file` event to confirm value capture and an Antigravity `PostToolUse` event to confirm `{}` stdout with zero new root nodes.

### Tests for User Story 3

- [X] T018 [P] [US3] Add parser and hook-contract tests for Cline `PostToolUse` (`read_file`/`execute_command`, `toolResult.content`/`success`) and Antigravity `PostToolUse` (args-only gating to zero value nodes plus required `{}` stdout response across valid, empty, malformed, stalled, and oversized stdin early-return paths) in `tests/unit/hook_parsers.rs` and `tests/contract/test_hooks_contract.rs`
- [X] T019 [P] [US3] Add installer contract tests for Cline POSIX `PostToolUse` (`0o755`), Windows `PostToolUse.ps1` (including 800 ms child timeout watchdog framing in both scripts), non-RGT script conflict protection, `.clinerules` file-vs-directory migration/conflict, and Antigravity `.agents/hooks.json` / `~/.gemini/config/hooks.json` & `~/.gemini/config/rules/antigravity-rgt-rules.md` in `tests/contract/hook_installer.rs`

### Implementation for User Story 3

- [X] T020 [P] [US3] Add Cline POSIX `PostToolUse` and Windows `PostToolUse.ps1` fail-open watchdog glue generators in `src/hooks/glue/mod.rs` per `contracts/hook-schemas.md`
- [X] T021 [P] [US3] Implement `cline_dialect` and `antigravity_dialect` in `src/hooks/parser.rs` enforcing `data-model.md` (`NormalizedCapture.phase`, `NormalizedCapture.outcome_evidence`, `NormalizedCapture.content_complete`, `NormalizedCapture.completed_content`) and ensure Antigravity `{}` neutral stdout is emitted across all early-return fail-open paths in `src/hooks/mod.rs`
- [X] T022 [US3] Promote `cline` and `antigravity` to `Tier::Hook` (`AgentDef.tier`) in `src/hooks/installer.rs`, implement `write_cline` (POSIX/Win hook scripts + `.clinerules/rgt.md` dir migration/conflict handling) and `write_antigravity` (`hooks.json` named `"rgt"` `PostToolUse`-only + corrected `~/.gemini/config/` global root + updated `detect_installed_agents`), and synchronize `cline` and `antigravity` surface descriptors in `src/hooks/registration.rs` per `data-model.md` (`ClientSurface.registration_kind`, `ClientSurface.capture_tier`, `ClientSurface.read_paths`, `RegistrationArtifact`)

**Checkpoint**: User Stories 1, 2, and 3 are independently functional and testable.

---

## Phase 6: User Story 4 - Safe Migration of Legacy RGT Registrations & Accurate Local Diagnostics (Priority: P2)

**Goal**: Ensure `rgt init` / `rgt init -g` automatically backs up (`.rgt.bak`), strips, and cleans up clearly RGT-owned obsolete registrations/files across all 9 modernized agents without losing unrelated user config, and update `rgt doctor` to inspect every modernized format and path accurately.

**Independent Test**: Seed mock workspaces and home directories with each legacy RGT registration alongside unrelated user settings, comments, and hooks; run `rgt init` / `rgt init -g` and `rgt doctor` before and after; confirm clean migration, `.rgt.bak` backups, user-conflict preservation, idempotency on repeat runs, and accurate `Active`/`Obsolete`/`Malformed`/`Ambiguous`/`Missing` diagnostics.

### Tests for User Story 4

- [X] T023 [P] [US4] Add end-to-end legacy migration, `.rgt.bak` backup, user-config preservation, conflict-safety, and idempotency integration tests across all 9 modernized agents in `tests/integration/test_hooks_installer.rs`
- [X] T024 [P] [US4] Add `rgt doctor` and local registration health tests covering `Active`, `Obsolete`, `Missing`, `Malformed`, `Ambiguous`, and `GuidanceOnly` states across all 10 modernized surfaces (including Hermes `config.yaml`, Cline POSIX/Win scripts, Copilot dedicated `rgt.json`, and Antigravity `~/.gemini/config/`) in `tests/unit/hook_surfaces.rs` and `tests/contract/test_doctor_contract.rs`

### Implementation for User Story 4

- [X] T025 [US4] Wire automatic `.rgt.bak` legacy stripping and emptied-file deletion across all 9 modernized writers (`write_gemini`, `write_copilot`, `write_vibe`, `write_pi`, `write_hermes`, `write_claude_code`, `write_cursor`, `write_cline`, `write_antigravity`) in `src/hooks/installer.rs` per `data-model.md` (`LegacyMigrationDescriptor`)
- [X] T026 [US4] Update remaining `SURFACES` candidate `ReadPath` arrays (`vibe`, `pi`, `hermes`, `cursor`), `artifact_candidates`, `guidance_candidates`, and `inspect_*` local health checks (JSONC, Antigravity named hooks, TOML `[[hooks]]`, Pi default export, Hermes `__init__.py`/`plugin.yaml`/`config.yaml`, Cline POSIX/Win scripts, and legacy artifact obsolescence checks) in `src/hooks/registration.rs` per `data-model.md` (`ClientSurface.registration_kind`, `ClientSurface.capture_tier`, `ClientSurface.read_paths`) and `contracts/doctor-and-docs.md`
- [X] T027 [US4] Update Hermes `config.yaml` diagnostic message and modernized client notices in `src/cli/doctor.rs` and `src/cli/init.rs` per `contracts/doctor-and-docs.md`

**Checkpoint**: Legacy upgrades and `rgt doctor` diagnostics work end-to-end across all modernized integrations.

---

## Phase 7: User Story 5 - Reconcile Documentation and Support Matrix (Priority: P3)

**Goal**: Align `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, and per-surface compatibility docs with modernized registration paths, honest unverified live status, `ttl` graph export, and the `export_graph` MCP tool.

**Independent Test**: Cross-check all tables and surface descriptions against `contracts/doctor-and-docs.md` and run `tests/contract/test_harness_compatibility.rs`.

### Tests for User Story 5

- [X] T028 [P] [US5] Update harness compatibility and documentation parity contract assertions (verifying all 15 surfaces, modernized paths, unverified live status labels, `ttl` graph format, and `export_graph` MCP tool) in `tests/contract/test_harness_compatibility.rs`

### Implementation for User Story 5

- [X] T029 [P] [US5] Reconcile command summary table (`ttl`), MCP tools table (`export_graph`), and 13-agent table in `README.md`, and align `AGENTS.md` and `src/main.rs` CLI help text per `contracts/doctor-and-docs.md`
- [X] T030 [P] [US5] Reconcile `docs/compatibility/support-matrix.md` across all 10 modernized surfaces while keeping unverified surfaces explicitly labeled `Unverified / unverified` (only OpenCode `1.18.32 / macos/aarch64` verified) per `contracts/doctor-and-docs.md`
- [X] T031 [P] [US5] Reconcile per-surface compatibility docs (`claude-code.md`, `cursor.md`, `copilot-chat.md`, `copilot-cli.md`, `gemini.md`, `vibe.md`, `pi.md`, `hermes.md`, `cline.md`, `antigravity.md`) in `docs/compatibility/surfaces/` per `contracts/doctor-and-docs.md`

**Checkpoint**: All canonical documentation and compatibility evidence matrices match implemented behavior.

---

## Phase 8: Polish & Cross-Cutting Concerns

**Purpose**: Full-repository quality verification and end-to-end offline validation across all modernized integrations.

- [X] T032 Run full Rust quality and test gate (`cargo fmt --all -- --check && cargo clippy --all-targets && cargo test`) and resolve any formatting, lint, or cross-platform test issues across `src/` and `tests/`
- [X] T033 Execute the local smoke checks in `specs/054-harness-hook-modernization/quickstart.md` (fresh init, legacy migration, idempotency, stdin/stdout replay including Antigravity `{}`, and `rgt doctor`) and confirm sub-second hook latency bounds

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: No dependencies — can start immediately (`T001`).
- **Foundational (Phase 2)**: Depends on Setup (`T001`) — BLOCKS all user stories (`T002`–`T007`).
- **User Story 1 (Phase 3 - P1 MVP)**: Depends on Foundational (`T004`–`T007`).
- **User Story 2 (Phase 4 - P1)**: Depends on Foundational (`T004`, `T007`). Can run in parallel with US1 if changes to `src/hooks/parser.rs` and `src/hooks/installer.rs` are coordinated, or immediately after US1.
- **User Story 3 (Phase 5 - P2)**: Depends on Foundational (`T004`, `T006`, `T007`). Independent of US1/US2 except shared edits to `src/hooks/installer.rs` and `src/hooks/parser.rs`.
- **User Story 4 (Phase 6 - P2)**: Depends on US1, US2, and US3 writer/path implementations so `registration.rs` and `installer.rs` migration/doctor checks cover every modernized surface.
- **User Story 5 (Phase 7 - P3)**: Depends on US1–US4 behavior being finalized (`T028`–`T031`).
- **Polish (Phase 8)**: Depends on all user stories (`T032`–`T033`).

### User Story Dependencies

- **US1 (P1)**: Independent once Phase 2 completes.
- **US2 (P1)**: Independent once Phase 2 completes (touches distinct functions in `parser.rs` and `installer.rs`).
- **US3 (P2)**: Independent once Phase 2 completes (touches distinct functions in `glue/mod.rs`, `parser.rs`, `mod.rs`, and `installer.rs`).
- **US4 (P2)**: Integrates across US1–US3 writers (`installer.rs`) and diagnostics (`registration.rs`, `doctor.rs`, `init.rs`).
- **US5 (P3)**: Documentation reconciliation across `README.md`, `AGENTS.md`, `src/main.rs`, and `docs/compatibility/`.

### Within Each User Story

- Test tasks MUST be written first and verified failing before implementing production changes.
- Glue templates (`glue/mod.rs`) and parsers (`parser.rs`) can run in parallel with or before installer wiring (`installer.rs`).
- All tasks within a story complete before advancing to dependent stories.

### Parallel Opportunities

- **Phase 2**: `T002`, `T003`, and `T006` touch separate files and can run in parallel; `T004` and `T005` sequentially edit `src/hooks/editor.rs`.
- **Phase 3 (US1)**: `T008`, `T009`, `T010`, and `T011` touch separate files (`hook_parsers.rs`, `hook_installer.rs`, `glue/mod.rs`, `parser.rs`) and can run in parallel before `T012`–`T013`.
- **Phase 4 (US2)**: `T014`, `T015`, and `T016` touch separate files and can run in parallel before `T017`.
- **Phase 5 (US3)**: `T018`, `T019`, `T020`, and `T021` touch separate files and can run in parallel before `T022`.
- **Phase 6 (US4)**: `T023` and `T024` can run in parallel; `T026` (`registration.rs`) and `T027` (`doctor.rs`, `init.rs`) can run in parallel with or right after `T025`.
- **Phase 7 (US5)**: All four documentation & contract tasks (`T028`, `T029`, `T030`, `T031`) touch disjoint files and can run completely in parallel.

---

## Parallel Example: User Story 1

```text
# Launch US1 test and independent glue/parser tasks in parallel:
Task T008: "Add parser unit tests for Gemini, Copilot, Vibe, Pi, and Hermes in tests/unit/hook_parsers.rs"
Task T009: "Add installer contract tests for Gemini, Copilot, Vibe, Pi, and Hermes in tests/contract/hook_installer.rs"
Task T010: "Update Pi and Hermes glue templates in src/hooks/glue/mod.rs"
Task T011: "Implement gemini/copilot/vibe/pi/hermes dialects in src/hooks/parser.rs"

# Then apply US1 installer updates sequentially in src/hooks/installer.rs:
Task T012: "Modernize write_gemini and write_copilot in src/hooks/installer.rs"
Task T013: "Modernize write_vibe, write_pi, and write_hermes in src/hooks/installer.rs"
```

---

## Implementation Strategy

### MVP First (User Story 1 Only)

1. Complete Phase 1: Setup (`T001`)
2. Complete Phase 2: Foundational (`T002`–`T007`)
3. Complete Phase 3: User Story 1 (`T008`–`T013`)
4. **STOP and VALIDATE**: Run US1 unit and contract tests independently (`cargo test --test test_hook_editors --test test_hook_parsers --test test_paths --test test_hook_installer_contract`)

### Incremental Delivery

1. Setup + Foundational → Core JSONC/TOML/YAML editors, paths, and backup helpers ready
2. Add US1 (P1) → Gemini, Copilot, Vibe, Pi, Hermes modernized (MVP!)
3. Add US2 (P1) → Claude Code & Cursor capture gaps and dead pre-tool hooks fixed
4. Add US3 (P2) → Cline & Antigravity promoted to native hooks, Antigravity global path fixed
5. Add US4 (P2) → Full legacy `.rgt.bak` migration and `rgt doctor` diagnostics parity
6. Add US5 (P3) → `README.md`, `AGENTS.md`, and compatibility matrix reconciled
7. Polish (Phase 8) → Full `fmt` / `clippy` / `cargo test` and `quickstart.md` smoke verification

---

## Notes

- `[P]` tasks = different files, no unresolved dependencies.
- `[USx]` labels map every story task to its corresponding User Story in `spec.md`.
- Every `data-model.md` constrained entity (`ClientSurface`, `RegistrationArtifact`, `LegacyMigrationDescriptor`, `NormalizedCapture`) is explicitly cited in the implementing tasks.
- Avoid committing without running `cargo fmt --all -- --check && cargo clippy --all-targets && cargo test`.


---

## Phase 9: Convergence

- [X] T034 [CRITICAL] Update README.md line 267 to remove the stale "nine event-capable hook/plugin agents" wording so capture-attribution documentation matches AGENTS.md and the 12 hook/plugin integrations per Constitution X / FR-013 / SC-006 (contradicts)
- [X] T035 Classify Copilot rgt.json files containing non-RGT commands (either mixed with RGT commands or non-RGT-only) as RegistrationHealth::Ambiguous (Ownership::Ambiguous) rather than Obsolete or Missing in src/hooks/registration.rs and add contract tests in tests/contract/test_doctor_contract.rs per FR-012 / SC-005 (contradicts)
- [X] T036 Expand tests/contract/test_hooks_contract.rs to exercise genuinely oversized (>8 MiB) payloads and stalled stdin pipes (held open past the 250 ms deadline) against `rgt hook post --agent antigravity --rgt-managed`, verifying `{}` stdout, exit 0, zero new value nodes, and sub-second completion per FR-011 / SC-004 (partial)
- [X] T037 Support valid empty/null YAML section and sequence forms (`plugins: {}`, `plugins: null`, `plugins: ~`, `enabled: null`, `enabled: ~`) in src/hooks/editor.rs while preserving comments and formatting, with unit tests in tests/unit/hook_editors.rs per FR-005 (partial)
- [X] T038 Add contract and doctor tests for in-place migration and Obsolete detection of legacy flat Gemini AfterTool entries in .gemini/settings.json and Active inspection of shared multi-named-hook Antigravity .agents/hooks.json in tests/contract/hook_installer.rs and tests/contract/test_doctor_contract.rs per FR-001 / US3/AC2 / US4/AC1 / Constitution IX (partial)
