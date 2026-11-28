# Feature Specification: Harness & Hook Modernization

**Feature Branch**: `feat/harness-hook-modernization`

**Created**: 2026-11-27

**Status**: Draft

**Input**: User description: "Harness & Hook Modernization (fix Gemini, Copilot Chat+CLI, Vibe, Pi, Hermes, Cursor, Claude Code tool_response/no-op PreToolUse, promote Cline & Antigravity, reconcile README.md)."

## Clarifications

### Session 2026-11-27

- Q: When `rgt init` upgrades a clearly RGT-owned legacy artifact whose location or format has changed, should RGT automatically back up and remove the obsolete RGT entry/file or leave it on disk? → A: Automatically back up (`.rgt.bak`), strip clearly RGT-owned obsolete entries from shared configs, and delete standalone legacy RGT files (or legacy config files emptied by stripping RGT entries) during normal `rgt init`.
- Q: How should RGT install Cline's native `PostToolUse` executable hook on Windows, where extensionless POSIX shell scripts do not execute natively? → A: Install an executable POSIX shell script (`PostToolUse`) on macOS/Linux and a native PowerShell hook script (`PostToolUse.ps1`) on Windows, with matching fail-open timeout handling and `rgt doctor` checks on both.
- Q: Since Antigravity's `PostToolUse` hook payload includes tool call arguments and `transcriptPath` but not inline file content, should RGT register only `PostToolUse` (purely passive invocation visibility) or also add a `SessionStart` hook to inject RGT recording guidance? → A: Register `PostToolUse` only in `hooks.json` (returning `{}` on stdout and gating path-only events from creating values), relying on Antigravity's rules file for manual-recording guidance.
- Q: Inside GitHub Copilot's `.github/hooks/` and `~/.copilot/hooks/` directories (which auto-discover all `*.json` hook files), should RGT write a dedicated `rgt.json` file or merge into a shared `hooks.json` file? → A: Write a dedicated RGT-owned hook file (`.github/hooks/rgt.json` for workspace, `~/.copilot/hooks/rgt.json` for global CLI) and report a conflict without overwriting if a non-RGT `rgt.json` already exists.
- Q: When users upgrade the `rgt` binary (e.g., via `rgt update`) before re-running `rgt init`, should RGT's hook event parsers keep accepting unambiguous legacy payload shapes alongside the new 2026 shapes, or accept only the modernized shapes? → A: Retain unambiguous legacy payload fallbacks alongside the modernized 2026 shapes, enforcing the same completion and exact-snapshot gates on both.

## User Scenarios & Testing *(mandatory)*

### User Story 1 - Repair Outdated Native Hook & Plugin Contracts (Priority: P1)

A developer initializes RGT (`rgt init` or `rgt init -g`) for Gemini CLI, GitHub Copilot (VS Code Chat and Copilot CLI), Mistral Vibe, Pi, or Hermes. RGT writes the hook configuration, plugin entrypoint, or extension wrapper in the exact format, file path, and lifecycle phase that the current client runtime loads, and parses completed file-read and command-read payloads produced by that client.

**Why this priority**: Currently, these integrations write deprecated schemas, wrong config formats, non-loadable plugin exports, or pre-execution events that RGT discards, leaving automatic capture silently non-functional even when `rgt init` succeeds.

**Independent Test**: For each of the five clients (Gemini CLI, Copilot Chat/CLI, Mistral Vibe, Pi, Hermes), initialize a clean project and user environment, verify the generated files match the client's documented registration contract, replay representative completed-read and no-op/error payloads, and confirm source-backed values are captured only for valid, complete, snapshot-matching reads.

**Acceptance Scenarios**:

1. **Given** a project or user environment targeting Gemini CLI, **when** `rgt init` or `rgt init -g` runs, **then** RGT registers an `AfterTool` command hook inside `.gemini/settings.json` or `~/.gemini/settings.json` using the nested matcher-group schema without creating `.gemini/hooks.toml`, and captures values from completed `read_file` (`tool_response.llmContent`) and shell read outputs.
2. **Given** a project or user environment targeting GitHub Copilot, **when** `rgt init` or `rgt init -g` runs, **then** RGT writes dedicated RGT-owned v1 `postToolUse` hook files at `.github/hooks/rgt.json` (for workspace Copilot Chat and Copilot CLI) and `~/.copilot/hooks/rgt.json` (for global Copilot CLI) instead of deprecated VS Code inline settings, reports a conflict without overwriting if a non-RGT `rgt.json` already exists, preserves companion guidance, and captures reads from both structured object and stringified `toolArgs` with `toolResult.textResultForLlm`.
3. **Given** a project or user environment targeting Mistral Vibe, **when** `rgt init` or `rgt init -g` runs, **then** RGT registers a `post_tool` hook in `.vibe/hooks.toml` or `~/.vibe/hooks.toml` using the `[[hooks]]` array schema (`type = "post_tool"`) rather than `[[pre_tool]]` in `config.toml`, and processes completed post-tool payloads.
4. **Given** a project or user environment targeting Pi, **when** `rgt init` or `rgt init -g` runs, **then** RGT writes `.pi/extensions/rgt.ts` or `~/.pi/agent/extensions/rgt.ts` using Pi's default-exported extension factory function subscribing to `tool_result`, and captures values from both native file reads and shell read commands.
5. **Given** a project or user environment targeting Hermes, **when** `rgt init` or `rgt init -g` runs, **then** RGT writes `__init__.py` (exposing `register(ctx)` for `post_tool_call`), declares `provides_hooks: [post_tool_call]` in `plugin.yaml`, enables `rgt` in `config.yaml` (preserving unrelated YAML keys), and captures values from completed `post_tool_call` read payloads.

---

### User Story 2 - Fix Claude Code & Cursor Capture Gaps and Eliminate No-Op Hook Spawns (Priority: P1)

A developer using Claude Code or Cursor gets accurate automatic read capture with zero wasted hook process launches on pre-tool events or file edits. Claude Code accepts both plain-string and structured-object `tool_response` payloads, and Cursor hooks fire on native file reads in addition to shell reads.

**Why this priority**: Claude Code and Cursor are flagship coding assistants; currently, every `PreToolUse`/`preToolUse` and Claude `Edit`/`Write` call spawns a dead-end shell wrapper and binary invocation that immediately exits, while plain-string Claude `tool_response` values and Cursor native `Read` calls are silently dropped.

**Independent Test**: Initialize Claude Code and Cursor in isolated environments, verify neither installs pre-tool hooks, confirm Claude Code matches only `Read|Bash` and accepts plain-string, structured-object, and PDF-envelope `tool_response` payloads, and confirm Cursor matches `Shell|Read` and parses `tool_output`.

**Acceptance Scenarios**:

1. **Given** a Claude Code environment initialized with RGT, **when** tool events run, **then** only `PostToolUse` is registered with matcher `Read|Bash` (no `PreToolUse` entry and no `Edit`/`Write` matching).
2. **Given** a Claude Code `PostToolUse` `Read` event where `tool_response` is a plain JSON string (with or without line-number prefixes), a structured object, or a PDF envelope, **when** RGT processes the event and the unwrapped content matches the current disk snapshot, **then** RGT records the extracted values with `claude-code` attribution (and injects `additionalContext` for PDFs).
3. **Given** a Cursor environment initialized with RGT, **when** `rgt init` or `rgt init -g` runs, **then** only `postToolUse` is registered with matcher `Shell|Read` (no `preToolUse` entry).
4. **Given** a Cursor `postToolUse` event for `Read` or `Shell` providing `tool_output`, **when** the output contains complete source content matching the current disk snapshot, **then** RGT records the extracted values with `cursor` attribution.

---

### User Story 3 - Promote Cline and Antigravity to Native Hooks & Fix Antigravity Global Path (Priority: P2)

A developer using Cline or Google Antigravity runs `rgt init` or `rgt init -g`. Cline is upgraded from instructions-only to a native executable `PostToolUse` hook alongside its rules file so completed file reads can be captured automatically. Antigravity is upgraded to native lifecycle hooks in `.agents/hooks.json` (project) and `~/.gemini/config/hooks.json` (global), with its global configuration path corrected to `~/.gemini/config/`, while path-only `PostToolUse` events are strictly prevented from creating unverified values.

**Why this priority**: Both Cline and Antigravity now support native hook lifecycles, and Antigravity's current global rules path (`~/.agents/rules/`) misses Antigravity's actual global discovery root (`~/.gemini/config/`), preventing global guidance from loading.

**Independent Test**: Run `rgt init` and `rgt init -g` for Cline and Antigravity; verify hook files, permissions, global paths, and companion guidance; feed a completed Cline `read_file` event to confirm capture and an Antigravity `PostToolUse` event to confirm neutral `{}` response with zero spurious value creation.

**Acceptance Scenarios**:

1. **Given** a Cline project or user environment, **when** `rgt init` or `rgt init -g` runs, **then** RGT installs an executable POSIX `PostToolUse` hook script on macOS/Linux or a native PowerShell `PostToolUse.ps1` hook script on Windows in `.clinerules/hooks/` or `~/Documents/Cline/Hooks/` alongside Cline guidance (`.clinerules/rgt.md` for project scope, migrating RGT-only `.clinerules` files after `.rgt.bak` backup and reporting a conflict on user-owned `.clinerules` files), with matching fail-open timeout handling and `rgt doctor` checks on both platforms, and captures values when Cline delivers a qualifying successful `read_file` result with `toolResult.content` and `toolResult.success`.
2. **Given** an Antigravity project or user environment, **when** `rgt init` or `rgt init -g` runs, **then** RGT writes project hooks to `.agents/hooks.json` and global customizations (both hooks and rules) under `~/.gemini/config/` rather than `~/.agents/`, and preserves unrelated named hooks in `hooks.json`.
3. **Given** an Antigravity `PostToolUse` event for `view_file` or `run_command` (which supplies tool arguments without inline output), **when** RGT processes the event, **then** RGT emits `{}` on stdout and creates zero source-backed value nodes (keeping value capture honest until content is provided).

---

### User Story 4 - Safe Migration of Legacy RGT Registrations & Accurate Local Diagnostics (Priority: P2)

A developer who previously ran an older version of `rgt init` re-runs `rgt init` or `rgt init -g` after upgrading RGT. Clearly RGT-owned obsolete hook entries, legacy plugin files, deprecated settings keys, and relocated global rule files are migrated automatically with backups while preserving all unrelated user configuration, and `rgt doctor` accurately distinguishes current, obsolete, missing, malformed, and conflicting registrations.

**Why this priority**: Existing RGT users will remain stuck on broken or deprecated client integrations unless normal re-initialization upgrades RGT-owned artifacts safely without clobbering user customizations.

**Independent Test**: Seed mock project and home directories containing each legacy RGT artifact alongside unrelated user hooks, comments, and settings; run `rgt init` / `rgt init -g` and `rgt doctor` before and after; confirm clean migration, preserved user content, backups, idempotency on repeat runs, and accurate conflict diagnostics when user-owned files occupy target paths.

**Acceptance Scenarios**:

1. **Given** clearly RGT-owned legacy artifacts (such as `.gemini/hooks.toml`, flat `AfterTool` in `.gemini/settings.json`, VS Code `github.copilot.chat.hooks`, Vibe `[[pre_tool]]` in `config.toml`, Pi named `extension` export, Hermes `plugin.py` / `config.toml` entry, Claude/Cursor pre-tool hooks, or Antigravity `~/.agents/rules/antigravity-rgt-rules.md`), **when** the user runs `rgt init` or `rgt init -g`, **then** RGT backs up modified or removed files (`.rgt.bak`), installs the modernized registration, strips obsolete RGT-owned entries from shared configs, deletes standalone legacy RGT files (or legacy config files emptied by stripping RGT entries), and preserves all unrelated user settings, comments, and hooks.
2. **Given** a user-authored or ambiguous file at a target hook or script path (such as a custom `.clinerules/hooks/PostToolUse` script or conflicting YAML/JSON/TOML structure), **when** `rgt init` runs, **then** RGT leaves the user-owned content untouched, reports a clear conflict and recovery action, and continues configuring other agents.
3. **Given** an already modernized configuration, **when** `rgt init` or `rgt init -g` runs again, **then** the operation is a no-op with zero duplicate entries or extra backups.
4. **Given** a project or home directory with any combination of current, legacy, missing, malformed, or conflicting modernized registrations, **when** `rgt doctor` runs, **then** it reports exact local registration and guidance health for every surface without claiming live-client verification.

---

### User Story 5 - Reconcile Documentation and Support Matrix (Priority: P3)

A developer or AI agent reads `README.md`, `AGENTS.md`, or the compatibility documentation to understand supported integrations, commands, MCP tools, and verification status. Every documented path, hook event, capture tier, graph format, and MCP tool matches RGT's actual behavior.

**Why this priority**: Accurate documentation prevents users and coding agents from misconfiguring integrations, assuming unverified automatic capture, or missing existing capabilities like `ttl` graph export and the `export_graph` MCP tool.

**Independent Test**: Cross-check every table, command listing, agent registration path, read-path exclusion, graph format, and MCP tool list across `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, and per-surface docs against the implemented CLI/MCP/installer surfaces.

**Acceptance Scenarios**:

1. **Given** `README.md`, **when** compared with `AGENTS.md`, `docs/compatibility/support-matrix.md`, and the CLI/MCP command surface, **then** the supported-agents table reflects all updated registration methods and paths, the command overview includes `ttl` graph export, and the MCP tools table includes `export_graph`.
2. **Given** any newly modernized integration that does not yet have a native live-client success and no-op evidence pair, **when** `docs/compatibility/support-matrix.md` and per-surface docs are inspected, **then** the integration remains explicitly labeled as configured/unverified (or instruction-only for value capture where no inline content exists, such as Antigravity `PostToolUse`).

---

### Edge Cases

- What happens when a user already has custom hooks in `.clinerules/hooks/PostToolUse`, `.github/hooks/*.json`, `.agents/hooks.json`, `.gemini/settings.json`, `.vibe/hooks.toml`, or `~/.hermes/config.yaml`? RGT must preserve unrelated entries in shared config files and refuse to overwrite standalone user-owned hook scripts or plugins, surfacing an actionable conflict message.
- What happens when a project already has `.clinerules` as a regular file, which prevents creating `.clinerules/hooks/`? If `.clinerules` contains only an RGT-owned block, RGT backs it up (`.clinerules.rgt.bak`), removes the regular file, and migrates guidance to `.clinerules/rgt.md`; if `.clinerules` contains user-owned content, RGT leaves it untouched and reports an actionable conflict instructing the user to move it into `.clinerules/`.
- What happens when `rgt init` runs on Windows vs macOS/Linux for executable script hooks (Cline `PostToolUse`) or shell-wrapped command hooks? Generated hooks must use platform-appropriate execution wrappers/permissions, handle paths with spaces and quotes, and strip UTF-8 BOM prefixes from stdin payloads.
- What happens when an existing config file (`settings.json`, `hooks.toml`, `config.yaml`, `hooks.json`) is syntactically malformed or uses inline/nested styles? RGT must never treat a malformed file as empty; it must report the offending file and repair instructions without overwriting user data.
- What happens when Claude Code sends `tool_response` as a bare string, an object with `content`, an object with `file.content`, or a PDF envelope? All valid forms must parse cleanly, and unverified/truncated/partial results must be gated out.
- What happens when a modernized hook receives an empty stdin body, malformed JSON, oversized payload (>8 MiB), stalled stdin stream, failed/canceled outcome, partial/truncated read, or path-only event (e.g., Antigravity `PostToolUse` or Windsurf `post_read_code`)? It must create zero source-backed values and exit neutrally within the 1-second overall / 800 ms child latency budget.
- What happens when a client emits both legacy and modern file locations (e.g., both `.gemini/hooks.toml` and `.gemini/settings.json`, or both VS Code `settings.json` inline hooks and `.github/hooks/rgt.json`)? `rgt init` must migrate clearly RGT-owned obsolete entries cleanly, and `rgt doctor` must flag obsolete/ambiguous leftover registrations accurately.
- What happens when a hook event delivers repeated callbacks for the same unchanged read? RGT must reuse existing root nodes and deduplicate capture associations rather than creating duplicate values.

## Requirements *(mandatory)*

### Functional Requirements

- **FR-001 (Gemini CLI Contract Modernization)**: RGT MUST configure Gemini CLI native `AfterTool` hooks exclusively in `.gemini/settings.json` (project) and `~/.gemini/settings.json` (global) using Gemini's nested matcher-group format (`hooks.AfterTool` entries containing `matcher` and `hooks: [{ "type": "command", "command": ... }]`). RGT MUST stop writing `.gemini/hooks.toml`, MUST safely migrate clearly RGT-owned `.gemini/hooks.toml` or flat `AfterTool` entries during normal `rgt init`, and MUST parse completed `read_file` (`tool_input.file_path` with `tool_response.llmContent`) as well as shell read outputs.
- **FR-002 (GitHub Copilot Unified Hooks)**: RGT MUST configure GitHub Copilot hooks using dedicated RGT-owned v1 hook files (`version: 1`, `hooks.postToolUse` with `type: "command"`) at `.github/hooks/rgt.json` for workspace scope (shared by VS Code Copilot Chat and Copilot CLI) and `~/.copilot/hooks/rgt.json` for user-global Copilot CLI scope, alongside companion instructions, and MUST report an ownership conflict without overwriting if a non-RGT `rgt.json` already exists at either path. RGT MUST safely migrate/remove clearly RGT-owned legacy `github.copilot.chat.hooks` entries from VS Code `settings.json` while preserving unrelated VS Code settings, and MUST parse both structured object and stringified `toolArgs` together with `toolResult.textResultForLlm` and `resultType`.
- **FR-003 (Mistral Vibe Contract Modernization)**: RGT MUST configure Mistral Vibe native `post_tool` hooks in `.vibe/hooks.toml` (project) and `~/.vibe/hooks.toml` (global) using Vibe's `[[hooks]]` array-of-tables format with `type = "post_tool"`, replacing the obsolete `[[pre_tool]]` writer in `config.toml`. RGT MUST safely migrate clearly RGT-owned legacy `pre_tool` entries in `config.toml` or `hooks.toml` while preserving unrelated Vibe settings, and MUST parse completed `post_tool` read and shell-command payloads.
- **FR-004 (Pi Extension Signature & Parser)**: RGT MUST generate Pi extensions at `.pi/extensions/rgt.ts` (project) and `~/.pi/agent/extensions/rgt.ts` (global) using Pi's `jiti`-compatible default export signature (`export default function (pi)`) subscribing to `tool_result`. RGT MUST safely migrate obsolete RGT-owned named-export Pi extensions and MUST parse `tool_result` payloads for both native `read` tool results and shell read commands.
- **FR-005 (Hermes Plugin Contract & YAML Configuration)**: RGT MUST generate Hermes plugins at `.hermes/plugins/rgt/` (project) and `~/.hermes/plugins/rgt/` (global) using `__init__.py` with `register(ctx)` registering `post_tool_call`, declare `provides_hooks: [post_tool_call]` in `plugin.yaml`, and enable `"rgt"` under `plugins.enabled` in `.hermes/config.yaml` or `~/.hermes/config.yaml` while preserving unrelated YAML comments/keys. RGT MUST safely migrate clearly RGT-owned obsolete `plugin.py` files and `config.toml` `plugins.enabled` entries, and MUST parse `post_tool_call` file-read and shell-command payloads.
- **FR-006 (Cursor Hook Scope & Output Parsing)**: RGT MUST register only `postToolUse` (omitting no-op `preToolUse`) with matcher `Shell|Read`, MUST safely remove clearly RGT-owned legacy `preToolUse` entries on re-initialization, and MUST parse Cursor's `tool_output` field (including BOM-prefixed stdin) alongside existing response fields for both `Read` and `Shell` reads.
- **FR-007 (Claude Code Hook Scope & String `tool_response`)**: RGT MUST register only `PostToolUse` (omitting no-op `PreToolUse`) with matcher `Read|Bash` (excluding `Edit` and `Write`), MUST safely migrate clearly RGT-owned legacy `PreToolUse` and wider matchers on re-initialization, and MUST parse `tool_response` whether delivered as a plain JSON string or a structured object while preserving PDF-envelope decoding and `additionalContext` injection.
- **FR-008 (Cline Native Hook Promotion)**: RGT MUST promote Cline from instruction-only to a native hook integration in `.clinerules/hooks/` (project) and `~/Documents/Cline/Hooks/` (user), alongside Cline rules guidance (placed at `.clinerules/rgt.md` for project scope so `.clinerules/` can host `.clinerules/hooks/`, and `~/.cline/rules/rgt.md` for user scope), by installing an executable POSIX shell script (`PostToolUse`) on macOS/Linux and a native PowerShell hook script (`PostToolUse.ps1`) on Windows with matching fail-open timeout handling. RGT MUST automatically migrate an RGT-only legacy `.clinerules` regular file to `.clinerules/rgt.md` after a `.clinerules.rgt.bak` backup, refuse to overwrite a user-owned `.clinerules` file or non-RGT hook scripts with a clear conflict diagnostic, mark POSIX scripts executable, inspect both platform variants in `rgt doctor`, and parse Cline `PostToolUse` payloads (`toolName`, `toolInput`, `toolResult.content`, `toolResult.success`) for qualifying completed reads.
- **FR-009 (Antigravity Native Hooks & Global Path Correction)**: RGT MUST correct Antigravity's global discovery directory from `~/.agents/` to `~/.gemini/config/`, register `PostToolUse` only (no `SessionStart` or `PreInvocation` prompt injection) using Antigravity's named-hook schema in `.agents/hooks.json` (project) and `~/.gemini/config/hooks.json` (global), rely on Antigravity's rules file under `.agents/rules/` or `~/.gemini/config/rules/` for manual-recording guidance, safely handle legacy RGT-owned global rules previously written to `~/.agents/rules/antigravity-rgt-rules.md`, output `{}` on stdout for Antigravity `PostToolUse` invocations, and gate path/args-only `PostToolUse` events from creating source-backed value nodes.
- **FR-010 (Safe Migration, Ownership Preservation & Idempotency)**: Across all modernized surfaces, normal `rgt init` and `rgt init -g` MUST automatically migrate clearly RGT-owned obsolete registrations, plugins, and guidance paths by creating `.rgt.bak` backups before modifying or removing any existing file, stripping clearly RGT-owned obsolete entries from shared config files while preserving all unrelated user configuration, deleting standalone obsolete RGT-owned files (and legacy config files that become empty after stripping RGT entries), reporting actionable conflicts without modifying user-owned or ambiguous artifacts, and performing zero changes on repeated runs once current.
- **FR-011 (Capture Integrity, Legacy Payload Fallbacks & Fail-Open Latency Bounds)**: Every new or updated event parser MUST retain unambiguous legacy payload fallbacks (such as Claude Code structured-object `tool_response`, Copilot legacy `tool_input`/`tool_response` and stringified `toolArgs`, and Cursor `tool_response`) alongside the modernized 2026 shapes, and MUST enforce identical completion and exact-snapshot gates on both: source-backed value nodes MUST be created strictly from completed, successful, untruncated read events whose reconstructed bytes and source lines match the current on-disk file snapshot. Empty, malformed, oversized (>8 MiB), stalled, failed, canceled, or path-only events MUST create zero values and fail open within the 1-second end-to-end / 800 ms child latency budget.
- **FR-012 (Diagnostics Parity in `rgt doctor`)**: `rgt doctor` MUST inspect all updated config formats (JSONC, TOML, YAML, TypeScript/Python plugins, and executable Cline hook scripts) and updated project/global paths, distinguishing `Active`, `Obsolete`, `Missing`, `Malformed`, `Ambiguous`, and `GuidanceOnly` states accurately without inferring live-client loading or value capture.
- **FR-013 (Documentation Reconciliation)**: RGT MUST update `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, and per-surface compatibility docs under `docs/compatibility/surfaces/` so every agent's registration method, artifact paths, read paths, capture tier, graph formats (`text`, `mermaid`, `dot`, `ttl`), and MCP tools (including `export_graph`) match actual behavior. Any modernized surface lacking a recorded native live-client success/no-op pair MUST remain explicitly marked unverified for automatic value capture.

### Key Entities

- **Client Integration Surface**: A distinct host entry point (such as VS Code Copilot Chat vs. GitHub Copilot CLI, or Cline vs. Roo Code) with its own registration mechanism, discovery paths, accepted read paths, and independent verification status.
- **Registration Artifact**: A host-specific hook config file, executable hook script, plugin/extension module, or delimited rules block written and ownership-checked by RGT.
- **Legacy Migration Descriptor**: The set of recognized RGT-owned obsolete signatures, deprecated file paths, and stale event entries that normal initialization can safely upgrade or remove while leaving unrelated user entries intact.
- **Normalized Read Event**: The canonical internal representation of a hook payload containing target path, lifecycle phase, completion/error evidence, and full returned content (or explicit path-only/incomplete status).
- **Compatibility Matrix Entry**: The truthful per-surface record separating local artifact registration, accepted read paths, exclusions, and verified client version/platform evidence.

## Success Criteria *(mandatory)*

### Measurable Outcomes

- **SC-001**: All 9 modernized integrations (Gemini CLI, Copilot Chat/CLI, Mistral Vibe, Pi, Hermes, Cursor, Claude Code, Cline, Antigravity) generate configurations matching their current 2026 client schemas and pass deterministic contract tests for valid read capture (where inline content is provided) and neutral no-op/error handling.
- **SC-002**: 100% of clearly RGT-owned legacy installations upgrade cleanly in a single `rgt init` / `rgt init -g` run with zero loss of unrelated user settings/comments, zero duplicate entries on subsequent runs, and 100% preservation of non-RGT files on ownership conflict.
- **SC-003**: Zero hook processes are spawned for before-tool events on Claude Code and Cursor or for `Edit`/`Write` tool calls on Claude Code.
- **SC-004**: 100% of modernized hook paths execute within the sub-second budget (under 1 second end-to-end with an 800 ms child bound) and leave host tool execution unaltered on empty, malformed, BOM-prefixed, failed, truncated, or path-only payloads.
- **SC-005**: `rgt doctor` accurately classifies active, obsolete, missing, malformed, and ambiguous states across 100% of updated surfaces and paths without reporting unverified live capture.
- **SC-006**: Zero factual discrepancies exist between `README.md`, `AGENTS.md`, `docs/compatibility/support-matrix.md`, per-surface docs, and the implemented CLI/MCP/installer surfaces.

## Assumptions

- Scope is limited to modernizing and fixing the existing 13 canonical agents (15 client surfaces) plus reconciling canonical documentation (`README.md`, `AGENTS.md`, and `docs/compatibility/`). Adding brand-new agents outside the 13-agent registry (such as Factory Droid, AWS Kiro, or Trae) is out of scope for this specification and can be handled separately.
- Live-client verification evidence remains governed by the existing local-only verification policy (no GitHub Actions or paid model calls required to pass automated checks); therefore, modernized surfaces start as configured/unverified until a native evidence pair is recorded.
- Cross-platform parity applies across macOS, Linux, and Windows, including Cline's POSIX `PostToolUse` and Windows `PostToolUse.ps1` hook scripts under `.clinerules/hooks/` and `~/Documents/Cline/Hooks/` with POSIX executable permissions on Unix-like systems.
- Hermes `config.yaml` updates will preserve existing user YAML comments, ordering, and unrelated settings, matching the preservation guarantees already enforced for JSONC and TOML configs.
- Translated README variants (`README_*.md`) are out of scope for synchronous translation in this pass; `README.md` is the canonical README reconciled here.
