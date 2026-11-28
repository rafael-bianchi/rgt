# Phase 0 Research: Harness & Hook Modernization

**Feature**: `054-harness-hook-modernization` | **Date**: 2026-11-27

All technical unknowns from `spec.md` have been resolved against live 2026 client contracts, `.specify/memory/constitution.md`, and the existing codebase (`src/hooks/`, `src/cli/`).

---

### R-001: Zero-Dependency Format-Preserving YAML Editor for Hermes `config.yaml`

- **Decision**: Implement a focused, comment- and order-preserving YAML sequence editor (`yaml_ensure_list_value`, `yaml_read_list_values`) in `src/hooks/editor.rs` with zero new crate dependencies. Support both block sequences (`plugins:\n  enabled:\n    - rgt`) and inline flow sequences (`plugins:\n  enabled: [foo, rgt]`), plus creating `plugins:\n  enabled:\n    - rgt` when absent, while rejecting malformed YAML, tab-indented mapping anomalies, or non-sequence `plugins.enabled` values with `ConfigEditError`.
- **Rationale**:
  - Constitution Principle I & XI require minimal dependencies and prefer standard library / existing crate solutions before adding dependencies.
  - `serde_yaml` is archived and strips comments/formatting on round-trip; `yaml-rust2` / `saphyr` do not preserve comments cleanly without heavy AST complexity.
  - Hermes only needs read/append on a single nested string list (`plugins.enabled` inside `config.yaml`), making a targeted, thoroughly unit-tested line/indentation splicer safer, deterministic, and lossless for unrelated YAML comments, anchors, and keys.
- **Alternatives considered**:
  1. Adding `serde_yaml` or `serde_yml` — rejected because round-tripping destroys comments and key ordering.
  2. Rewriting `config.yaml` from scratch when modifying `plugins.enabled` — rejected because it violates RGT's byte/comment preservation contract.

---

### R-002: JSONC Obsolete-Entry Stripping & Antigravity Named-Hook Inspection

- **Decision**: Add `jsonc_remove_rgt_hook_entries(text: &str, path: &[&str]) -> Result<(String, bool, bool), ConfigEditError>` (returning `(edited_text, changed, effectively_empty)`) to `src/hooks/editor.rs`. Use `jsonc-parser` AST `Ranged` spans to remove only clearly RGT-owned hook groups/callbacks from deprecated keys (`hooks.PreToolUse` in Claude Code, `hooks.preToolUse` in Cursor, `github.copilot.chat.hooks.PostToolUse` in VS Code `settings.json`, flat `hooks.AfterTool` in Gemini `settings.json`). Prune empty event arrays and empty parent hook containers (`hooks` or `github.copilot.chat.hooks`) when they contain no remaining entries, and report `effectively_empty = true` when the resulting JSON object has zero top-level properties so the installer can safely delete emptied standalone legacy files (after `.rgt.bak` backup). Extend `jsonc_hook_callbacks` and `jsonc_merge_hook_entries_with_force` to support Antigravity's named-hook schema (`{ "<hook-name>": { "PostToolUse": [...] } }`) alongside standard top-level `"hooks"`.
- **Rationale**:
  - Preserves unrelated JSONC comments, formatting, and user hooks byte-for-byte.
  - Satisfies Clarification 1 (automatic cleanup of RGT-owned obsolete entries and deletion of emptied legacy files after `.rgt.bak` backup) without deleting user-owned settings.
- **Alternatives considered**:
  1. Leaving legacy `PreToolUse` / `github.copilot.chat.hooks` keys in place — rejected by Clarification 1 (causes `rgt doctor` noise and wasted hook spawns).
  2. Using `serde_json::Value` round-trip for deletion — rejected because it destroys JSONC comments and user formatting.

---

### R-003: Dedicated RGT Hook Files for GitHub Copilot (VS Code Chat & Copilot CLI)

- **Decision**: Migrate both Copilot Chat and Copilot CLI to GitHub Copilot's unified file-based v1 hook schema:
  - Workspace (shared by VS Code Copilot Chat & Copilot CLI): `.github/hooks/rgt.json`
  - User-global Copilot CLI: `~/.copilot/hooks/rgt.json` (respecting `$COPILOT_HOME` if set in future or `home.join(".copilot")` in deterministic path helpers)
  - Payload: `{ "version": 1, "hooks": { "postToolUse": [{ "type": "command", "command": "<wrapped rgt hook post --agent copilot --rgt-managed>", "timeout": 5 }] } }` (or platform wrapper per existing `direct_hook_command`).
  - Ownership & conflicts: Because `rgt.json` is an RGT-dedicated file inside `.github/hooks/` (which auto-discovers all `*.json` files), RGT checks ownership via `is_rgt_command`; if an existing `rgt.json` contains non-RGT hooks or mixed callbacks, report an ownership conflict without overwriting (Clarification 4).
  - Legacy cleanup: During `rgt init`, strip clearly RGT-owned `github.copilot.chat.hooks` from `.vscode/settings.json` (project) and VS Code User `settings.json` (global), creating `.rgt.bak` before any edit. Retain companion instructions (`.github/copilot-instructions.md` for project Chat and Copilot CLI config dir `AGENTS.md` / repo `AGENTS.md` guidance).
  - Parser: Update `copilot_dialect` in `src/hooks/parser.rs` to accept structured object `toolArgs` (as well as legacy JSON-stringified `toolArgs`), `toolResult.textResultForLlm` + `toolResult.resultType` (as well as legacy `tool_input`/`tool_response`, `content`/`stdout`/`output`), mapping `resultType != "success"` (e.g. `"failure"` / `"denied"`) to `OutcomeEvidence::Failed`.
- **Rationale**: VS Code deprecated the older Local harness (`github.copilot.chat.hooks` in `settings.json`) in favor of `.github/hooks/*.json`, and Copilot CLI now natively supports `.github/hooks/*.json` and `~/.copilot/hooks/*.json`.
- **Alternatives considered**:
  1. Merging into `.github/hooks/hooks.json` — rejected in Clarification 4 to avoid colliding with user/team hook files.

---

### R-004: Gemini CLI Nested `AfterTool` Schema & `hooks.toml` Retirement

- **Decision**:
  - Always write Gemini CLI hooks to `.gemini/settings.json` (project) or `~/.gemini/settings.json` (global) using Gemini's `settings.schema.json` nested matcher-group format:
    ```json
    {
      "hooks": {
        "AfterTool": [
          {
            "matcher": "read_file|run_shell_command",
            "hooks": [
              {
                "type": "command",
                "command": "<direct_hook_command(rgt_path, \"post\", \"gemini\")>"
              }
            ]
          }
        ]
      }
    }
    ```
  - Stop generating `.gemini/hooks.toml` / `~/.gemini/hooks.toml`. During normal `rgt init` / `rgt init -g`, inspect `.gemini/hooks.toml` (or `~/.gemini/hooks.toml` for `-g`): if it contains only clearly RGT-owned `[PostToolUse]` (or is empty after stripping it), back up to `.gemini/hooks.toml.rgt.bak` and delete `.gemini/hooks.toml`; if it contains non-RGT user entries, strip only the RGT entry (or flag conflict if unparsable). Also migrate flat RGT-owned `hooks.AfterTool` entries in `settings.json` to the nested matcher-group format (already supported by `jsonc_merge_hook_entries_with_force`).
  - Update `gemini` parsing in `src/hooks/parser.rs`: add `gemini_dialect` accepting `read_file` (`tool_input.file_path` + `tool_response.llmContent`, unwrapping line numbers if present, gating `tool_response.error` / `failed` / `is_error`) and falling back to `command_dialect` for `run_shell_command` / legacy command payloads.
- **Rationale**: Gemini CLI never supported `hooks.toml` or flat `AfterTool` objects without `matcher` and nested `hooks: [{type: "command", ...}]`, and returns file read text in `tool_response.llmContent`.
- **Alternatives considered**:
  1. Keeping `hooks.toml` as fallback when `settings.json` doesn't exist — rejected because `hooks.toml` is never loaded by Gemini CLI.

---

### R-005: Mistral Vibe `hooks.toml` `[[hooks]]` `post_tool` Migration

- **Decision**:
  - Always write Mistral Vibe hooks to `.vibe/hooks.toml` (project) or `~/.vibe/hooks.toml` (global) using Vibe's stable `[[hooks]]` array-of-tables schema:
    ```toml
    [[hooks]]
    name = "rgt"
    type = "post_tool"
    match = "read_file|bash"
    command = "<direct_hook_command(rgt_path, \"post\", \"vibe\")>"
    timeout = 5
    strict = false
    ```
  - Retire `toml_ensure_vibe_pre_tool` (`[[pre_tool]]` in `config.toml` or `hooks.toml`). During normal `rgt init` / `rgt init -g`, back up and strip clearly RGT-owned `[[pre_tool]]` / `[hooks].pre_tool` entries from `.vibe/config.toml` and `.vibe/hooks.toml` (deleting `config.toml` only if it was an RGT-only config that is now empty). Preserve unrelated Vibe config and user hooks.
  - Update `vibe` parsing in `src/hooks/parser.rs`: accept `tool_name` (`read_file`, `bash`, etc.) with `tool_input.file_path`/`path` + `tool_response`/`result`/`output`, plus `command_dialect` fallback.
- **Rationale**: Mistral Vibe v2.21+ loads hooks stably from `hooks.toml` using `[[hooks]]` with `type = "post_tool"`; RGT's old `[[pre_tool]]` spawned `rgt hook pre` which unconditionally no-ops.
- **Alternatives considered**:
  1. Writing `[[hooks]]` into `config.toml` — rejected because Vibe loads hooks from `hooks.toml`, not `config.toml`.

---

### R-006: Pi Default Export & Hermes `__init__.py` `register(ctx)`

- **Decision**:
  - **Pi (`glue::pi_extension`)**: Update `.pi/extensions/rgt.ts` / `~/.pi/agent/extensions/rgt.ts` to use Pi's `jiti` default export:
    ```ts
    // RGT-managed integration. rgt init may safely replace this file.
    import { spawnSync } from "node:child_process";

    export default function (pi) {
      if (pi && typeof pi.on === "function") {
        pi.on("tool_result", (event, ctx) => {
          try {
            spawnSync("<exe>", ["hook", "post", "--agent", "pi", "--rgt-managed"], {
              cwd: ctx && typeof ctx.cwd === "string" ? ctx.cwd : undefined,
              input: JSON.stringify(event),
              encoding: "utf-8",
              timeout: 800,
            });
          } catch {
            // fail-open: never block or alter the agent's tool call
          }
        });
      }
    }
    ```
    Recognize both legacy (`export const extension =` / `export async function onToolCall`) and current (`export default function (pi)`) signatures as RGT-owned when updating/inspecting. Add Pi `tool_result` parser support for `toolName` (`read`, `bash`), `input.path`/`file_path`/`command`, `isError`, and `content` array/text or `result`.
  - **Hermes (`glue::hermes_plugin`, `hermes_plugin_yaml`, `write_hermes`)**:
    - Write `.hermes/plugins/rgt/__init__.py` (or `~/.hermes/plugins/rgt/__init__.py`) defining `_on_post_tool_call(tool_name, args, result=None, **kwargs)` and `def register(ctx): ctx.register_hook("post_tool_call", _on_post_tool_call)` forwarding JSON `{ "event": "post_tool_call", "tool_name": tool_name, "args": args, "result": result }`.
    - Update `plugin.yaml` to declare `provides_hooks:\n  - post_tool_call` (no obsolete `entrypoint: plugin.py`).
    - Enable `"rgt"` in `.hermes/config.yaml` / `~/.hermes/config.yaml` under `plugins.enabled` via the new format-preserving YAML editor (R-001).
    - Migration: Back up and remove clearly RGT-owned legacy `plugin.py`, and strip `"rgt"` from legacy `.hermes/config.toml` / `~/.hermes/config.toml` (deleting an emptied RGT-only `config.toml` after backup).
    - Parser: Add `hermes_dialect` handling `tool_name` (`read_file`, `terminal`, etc.), `args.path`/`file_path`/`command`, `result` string/object, and `command_dialect` fallback.
- **Rationale**: Matches actual Pi (`@earendil-works/pi-coding-agent`) and Hermes (`PluginManager` + `config.yaml`) runtime loading contracts.
- **Alternatives considered**:
  1. Keeping `plugin.py` alongside `__init__.py` — rejected to prevent stale files and `rgt doctor` ambiguity (Clarification 1).

---

### R-007: Cline Cross-Platform Native Hook Scripts

- **Decision**:
  - Promote Cline from `Tier::Rules` / `RegistrationKind::Instruction` to `Tier::Hook` / `RegistrationKind::NativeHook` (with `CaptureTier::ConfiguredUnverified` until live-client evidence is recorded).
  - Target paths:
    - Project: `.clinerules/hooks/PostToolUse` (macOS/Linux) or `.clinerules/hooks/PostToolUse.ps1` (Windows)
    - Global: `~/Documents/Cline/Hooks/PostToolUse` (macOS/Linux) or `~/Documents/Cline/Hooks/PostToolUse.ps1` (Windows) (using `dirs::document_dir().unwrap_or_else(|| home.join("Documents"))` or `home.join("Documents")` consistently via `paths.rs`).
    - Note: Parameterize `cline_hook_path_for(home, document_dir, global, is_windows)` in `src/hooks/paths.rs` so tests on macOS/Linux deterministically verify Windows `.ps1` generation and inspection, mirroring `direct_hook_command_for_platform`.
  - Script content:
    - POSIX (`PostToolUse`, chmod `0o755`): `#!/usr/bin/env sh` with RGT-managed marker comment, invoking the same 800 ms bounded stdin-to-child watchdog calling `<rgt_path> hook post --agent cline --rgt-managed`.
    - Windows (`PostToolUse.ps1`): PowerShell script with `# RGT-managed integration. rgt init may safely replace this file.`, reading `$input` / `[Console]::OpenStandardInput()` asynchronously and launching `<rgt_path>` with `hook post --agent cline --rgt-managed` and the 800 ms timeout.
  - Conflict safety: Only overwrite an existing script if it contains RGT's managed marker (`RGT-managed integration.`); otherwise return a `ConfigEditError` ownership conflict.
  - Companion guidance: Continue writing/maintaining `.clinerules` (project) / `~/.cline/rules/rgt.md` (user) — note: check `.clinerules` carefully when `.clinerules/hooks/` directory exists! Wait: if `.clinerules` is a **file** (legacy RGT guidance) vs a **directory** (`.clinerules/hooks/`), in Cline `.clinerules` can be EITHER a single file `.clinerules` OR a directory `.clinerules/` containing rule markdown files (`.clinerules/rgt.md`) + `.clinerules/hooks/`.
  - **CRITICAL DISCOVERY**: On POSIX & Windows filesystems, `.clinerules` CANNOT simultaneously be a regular file AND a directory! If RGT writes `.clinerules/hooks/PostToolUse`, `.clinerules` MUST be a directory, which means project Cline guidance MUST live at `.clinerules/rgt.md` (not a `.clinerules` regular file)! And if a legacy `.clinerules` regular file exists on disk during `rgt init`, RGT must handle it safely:
    - If `.clinerules` is a regular file containing ONLY an RGT-owned block, back it up (`.clinerules.rgt.bak`), remove the `.clinerules` file, create `.clinerules/` directory, and write `.clinerules/rgt.md` + `.clinerules/hooks/PostToolUse`!
    - If `.clinerules` is a regular file containing user rules + RGT block (or user-only rules), RGT MUST NOT delete user rules — either migrate the user's non-RGT text into `.clinerules/user-rules.md`? No, never silently relocate user files without risk, OR report an actionable conflict asking the user to move `.clinerules` into `.clinerules/rules.md`! Actually, Cline itself documents converting `.clinerules` file into `.clinerules/` folder; if `.clinerules` is strictly RGT-only, RGT can auto-migrate it to `.clinerules/rgt.md` (after `.clinerules.rgt.bak`); if `.clinerules` contains non-RGT user content, report a conflict with exact recovery instructions (`move .clinerules to .clinerules/custom.md, then rerun rgt init --agent cline`)! Let's capture this edge case cleanly in `data-model.md`, `contracts/hook-schemas.md`, and `plan.md`.
  - Parser: Add `cline_dialect` handling `toolName` (`read_file`, `execute_command`), `toolInput.file_path`/`path`/`command`, `toolResult.content`, `toolResult.success`, `timestamp`, and `sessionId`.
- **Rationale**: Resolves the filesystem collision between `.clinerules` (file) and `.clinerules/hooks/PostToolUse` (file inside `.clinerules/` directory) cleanly and safely!

---

### R-008: Antigravity `PostToolUse`-Only Native Hooks & Global Path Fix

- **Decision**:
  - Promote Antigravity to `Tier::Hook` / `RegistrationKind::NativeHook` with `CaptureTier::InstructionOnly` (matching Windsurf's pattern: native hook provides invocation evidence and neutral `{}` output, while value capture remains instruction-only because Antigravity `PostToolUse` delivers `toolCall.args` and `transcriptPath` without inline tool output).
  - Correct Antigravity's global base directory from `~/.agents/` to `~/.gemini/config/`:
    - Global hooks: `~/.gemini/config/hooks.json`
    - Global rules: `~/.gemini/config/rules/antigravity-rgt-rules.md`
    - Project hooks: `.agents/hooks.json` (unchanged project root)
    - Project rules: `.agents/rules/antigravity-rgt-rules.md`
  - Hook config shape in `hooks.json` (named hook `"rgt"`):
    ```json
    {
      "rgt": {
        "PostToolUse": [
          {
            "matcher": "view_file|read_file|run_command",
            "hooks": [
              {
                "type": "command",
                "command": "<direct_hook_command(rgt_path, \"post\", \"antigravity\")>",
                "timeout": 5
              }
            ]
          }
        ]
      }
    }
    ```
  - Legacy cleanup: During `rgt init -g --agent antigravity` (or global auto-detect), check `~/.agents/rules/antigravity-rgt-rules.md`: if it exists and is purely RGT-owned (no unrelated user text outside `# RGT Integration`..`<!-- /RGT Integration -->`), back it up (`.rgt.bak`) and remove it; if it contains non-RGT user content, strip only the RGT block (preserving user content).
  - Parser & stdout contract: Add `antigravity_dialect` parsing `hookEventName: "PostToolUse"`, `toolCall.name`, `toolCall.args` (`AbsolutePath` / `TargetFile` / `CommandLine` / `path`), `error`, and `cwd`, setting `content_complete = false` / `completed_content = None` so zero spurious root nodes are created. In `handle_passive_hook_event`, when `canonical_agent == "antigravity"`, always print `{}` to stdout on `post` (required by Antigravity's `PostToolUse` stdout contract) within the 800 ms budget, including on no-op/fail-open paths.
- **Rationale**: Matches `agy-customizations/SKILL.md` (`~/.gemini/config/`) and `agy-customizations/docs/hooks.md` (`hooks.json` named-hook schema + `{}` stdout contract), plus Clarification 3.

---

### R-009: Dual-Shape Backwards-Compatible Payload Parsing & Dead-Hook Removal

- **Decision**:
  - **Claude Code**: Register `PostToolUse` only with `matcher: "Read|Bash"` (removing `PreToolUse` and excluding `Edit|Write`). Strip clearly RGT-owned legacy `hooks.PreToolUse` on `rgt init`. Fix `default_dialect` in `src/hooks/parser.rs`: remove the `HookPayload` strict-object deserialization gate on `tool_response` (`HookToolResponse { content }`) or deserialize `tool_response` as `serde_json::Value`, supporting both `tool_response: "<string>"` (raw or line-numbered file text) and `tool_response: { "content": ... }` / `{ "file": { "content": ... } }` / PDF envelope.
  - **Cursor**: Register `postToolUse` only with `matcher: "Shell|Read"` (removing `preToolUse`). Strip clearly RGT-owned legacy `hooks.preToolUse` on `rgt init`. Update `cursor` parsing to read `tool_output` (string or structured) in addition to legacy `tool_response`/`stdout`/`output`.
  - **All other modernized agents**: Retain unambiguous legacy payload fallbacks alongside 2026 shapes (Clarification 5), while keeping strict `is_value_capture_eligible()` + `matching_file_snapshot()` gating unchanged.
- **Rationale**: Eliminates wasted pre-tool/edit spawns on Claude Code and Cursor, fixes silent string `tool_response` drops, and guarantees seamless rolling binary upgrades.
