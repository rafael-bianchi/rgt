# Data Model: Harness & Hook Modernization

**Feature**: `054-harness-hook-modernization` | **Date**: 2026-11-27

## Overview

No SQLite database schema changes (`SCHEMA_VERSION = 3` in `src/store/schema.rs` remains unchanged). All data model changes live in the hook registration, configuration editor, event normalization, and diagnostics layers (`src/hooks/`, `src/cli/doctor.rs`, `src/cli/init.rs`).

---

## 1. Client Integration Surfaces (`src/hooks/registration.rs`)

Updated descriptor table across all 13 canonical agents (15 client surfaces):

| `surface_id` | `canonical_agent` | `registration_kind` | `capture_tier` | Candidate `read_paths` |
|---|---|---|---|---|
| `claude-code` | `claude-code` | `NativeHook` | `ConfiguredUnverified` | `claude-read-post-content` (`Read`), `claude-bash-read-stdout` (`Bash`) |
| `cursor` | `cursor` | `NativeHook` | `ConfiguredUnverified` | `cursor-post-tool-output` (`Read`, `Shell`) |
| `copilot-chat` | `copilot` | `NativeHook` | `ConfiguredUnverified` | `copilot-post-tool-result` (`view`/`read`/`shell` via `.github/hooks/rgt.json`) |
| `copilot-cli` | `copilot` | `NativeHook` | `ConfiguredUnverified` | `copilot-post-tool-result` (`view`/`read`/`shell` via `.github/hooks/rgt.json` or `~/.copilot/hooks/rgt.json`) |
| `gemini` | `gemini` | `NativeHook` | `ConfiguredUnverified` | `gemini-after-tool-read` (`read_file`, `run_shell_command`) |
| `vibe` | `vibe` | `NativeHook` | `ConfiguredUnverified` | `vibe-post-tool-read` (`read_file`, `bash`) |
| `opencode` | `opencode` | `Plugin` | `VerifiedAutomatic` (for `1.18.32 / macos/aarch64`) / `ConfiguredUnverified` default | `opencode-read-display-text` (`read`) |
| `pi` | `pi` | `Plugin` | `ConfiguredUnverified` | `pi-tool-result-read` (`read`, `bash`) |
| `hermes` | `hermes` | `Plugin` | `ConfiguredUnverified` | `hermes-post-tool-read` (`read_file`, `terminal`) |
| `codex` | `codex` | `NativeHook` | `ConfiguredUnverified` | `codex-post-tool-response` (`read_file`/`ReadFile`/`Read`) |
| `windsurf` | `windsurf` | `NativeHook` | `InstructionOnly` | `windsurf-post-read-code-path-only` (`post_read_code`, invocation-only) |
| `cline` | `cline` | `NativeHook` | `ConfiguredUnverified` | `cline-post-tool-read` (`read_file`, `execute_command`) |
| `roo-code` | `roo-code` | `Instruction` | `InstructionOnly` | `[]` |
| `antigravity` | `antigravity` | `NativeHook` | `InstructionOnly` | `antigravity-post-tool-args-only` (`PostToolUse`, invocation-only) |
| `kilocode` | `kilocode` | `Instruction` | `InstructionOnly` | `[]` |

**Validation rules**:
- `is_capture_capable_agent` returns `true` for `Tier::Hook | Tier::Plugin` (now includes `cline` and `antigravity`).
- `capture_tier` for `antigravity` and `windsurf` remains `CaptureTier::InstructionOnly` even though `registration_kind == RegistrationKind::NativeHook`, because neither host's `PostToolUse` / `post_read_code` event carries inline source content.
- `copilot-cli` is promoted from `Instruction` to `NativeHook` (sharing `.github/hooks/rgt.json` at project scope and writing `~/.copilot/hooks/rgt.json` at user scope).

---

## 2. Registration Artifacts (`src/hooks/paths.rs`, `src/hooks/installer.rs`)

| Surface | Project Artifact(s) | Global Artifact(s) | Guidance Path(s) (Project / Global) |
|---|---|---|---|
| `claude-code` | `.claude/settings.json` | `~/.claude/settings.json` | `CLAUDE.md` / `~/.claude/CLAUDE.md` |
| `cursor` | `.cursor/hooks.json` | `~/.cursor/hooks.json` | `.cursor/rules/rgt.mdc` / `~/.cursor/rules/rgt.mdc` |
| `copilot-chat` | `.github/hooks/rgt.json` | `.github/hooks/rgt.json` (project) / legacy VS Code cleanup in User `settings.json` | `.github/copilot-instructions.md` |
| `copilot-cli` | `.github/hooks/rgt.json` | `~/.copilot/hooks/rgt.json` | `AGENTS.md` (Copilot CLI config dir) |
| `gemini` | `.gemini/settings.json` | `~/.gemini/settings.json` | `GEMINI.md` / `~/.gemini/GEMINI.md` |
| `vibe` | `.vibe/hooks.toml` | `~/.vibe/hooks.toml` | `AGENTS.md` / `~/.vibe/AGENTS.md` |
| `opencode` | `.opencode/plugins/rgt.ts` | `~/.config/opencode/plugins/rgt.ts` | — |
| `pi` | `.pi/extensions/rgt.ts` | `~/.pi/agent/extensions/rgt.ts` | `.pi/APPEND_SYSTEM.md` / `~/.pi/agent/AGENTS.md` (or `AGENTS.override.md`) |
| `hermes` | `.hermes/plugins/rgt/{__init__.py,plugin.yaml}` + `.hermes/config.yaml` | `~/.hermes/plugins/rgt/{__init__.py,plugin.yaml}` + `~/.hermes/config.yaml` | Hermes precedence list / `~/.hermes/AGENTS.md` |
| `codex` | `.codex/hooks.json` | `~/.codex/hooks.json` | `AGENTS.md` / `~/.codex/AGENTS.md` |
| `windsurf` | `.windsurf/hooks.json` (fallback `.devin/hooks.json`) | `~/.codeium/windsurf/hooks.json` | `.windsurfrules` / `~/.codeium/windsurf/memories/global_rules.md` |
| `cline` | `.clinerules/hooks/PostToolUse` (POSIX) or `PostToolUse.ps1` (Win) | `~/Documents/Cline/Hooks/PostToolUse` (POSIX) or `PostToolUse.ps1` (Win) | `.clinerules/rgt.md` (or `.clinerules` migrated) / `~/.cline/rules/rgt.md` |
| `roo-code` | `.roo/rules/rgt.md` (or `.roorules`) | `~/.roo/rules/rgt.md` | same |
| `antigravity` | `.agents/hooks.json` | `~/.gemini/config/hooks.json` | `.agents/rules/antigravity-rgt-rules.md` / `~/.gemini/config/rules/antigravity-rgt-rules.md` |
| `kilocode` | `.kilocode/rules/rgt-rules.md` | `~/.kilocode/rules/rgt-rules.md` | same |

---

## 3. Legacy Migration State Machine (`LegacyMigrationDescriptor`)

```
[Legacy Artifact / Entry Detected]
        │
        ├──(1) Clearly RGT-owned?
        │       ├── YES ─▶ Back up to `<path>.rgt.bak` (if backup absent)
        │       │             ├── Shared config (JSONC/TOML/YAML/Markdown):
        │       │             │     Strip RGT-owned block/entry;
        │       │             │     If standalone legacy config file is now empty ─▶ Delete file
        │       │             │     Else ─▶ Write updated file preserving user bytes
        │       │             └── Standalone legacy RGT file (e.g., `plugin.py`, `.gemini/hooks.toml`,
        │       │                 RGT-only `.clinerules` file, RGT-only `~/.agents/rules/antigravity-rgt-rules.md`):
        │       │                   Delete obsolete file
        │       │             └──▶ Report `AgentOutcome::Migrated`
        │       │
        │       └── NO (User-owned, mixed callbacks, malformed syntax, or user text in `.clinerules` file)
        │             └──▶ Leave artifact completely untouched
        │                  Report `AgentOutcome::Conflict` (or `Failed` on IO/syntax error) with recovery instructions
```

**Recognized Legacy RGT Signatures**:
- **Claude Code**: `hooks.PreToolUse` containing `is_rgt_hook_command_for_agent(..., "claude-code")`, or `hooks.PostToolUse` with legacy matcher (`Read|Edit|Write|Bash` or absent).
- **Cursor**: `hooks.preToolUse` containing `is_rgt_hook_command_for_agent(..., "cursor")`, or `hooks.postToolUse` with legacy `Shell` matcher.
- **Copilot**: `github.copilot.chat.hooks` in `.vscode/settings.json` or VS Code User `settings.json` containing `is_rgt_hook_command_for_agent(..., "copilot")`.
- **Gemini CLI**: `.gemini/hooks.toml` / `~/.gemini/hooks.toml` with `[PostToolUse]` RGT command, or flat `hooks.AfterTool` entries in `settings.json`.
- **Mistral Vibe**: `[[pre_tool]]` / `[hooks].pre_tool` in `.vibe/config.toml`, `~/.vibe/config.toml`, `.vibe/hooks.toml`, or `~/.vibe/hooks.toml` containing `is_rgt_hook_command_for_agent(..., "vibe")`.
- **Pi**: `.pi/extensions/rgt.ts` / `~/.pi/agent/extensions/rgt.ts` containing `export const extension =` and `onToolCall` invoking `rgt hook post --agent pi`.
- **Hermes**: `plugin.py` containing `def post_tool_call(args):` invoking `rgt hook post --agent hermes`; `plugin.yaml` containing `entrypoint: plugin.py`; `.hermes/config.toml` / `~/.hermes/config.toml` with `plugins.enabled` containing `"rgt"`.
- **Cline**: Project `.clinerules` existing as a regular file containing *only* an RGT-managed block (safely replaced by `.clinerules/rgt.md` + `.clinerules/hooks/PostToolUse[.ps1]`). If `.clinerules` is a regular file containing non-RGT content, emit `AgentOutcome::Conflict` with explicit migration guidance (`move .clinerules to .clinerules/custom.md`) and never delete user content.
- **Antigravity**: Global `~/.agents/rules/antigravity-rgt-rules.md` containing an RGT block (removed after backup if RGT-only, or RGT block stripped if mixed with user notes).

---

## 4. Normalized Read Event (`NormalizedCapture`) & Dialect Resolution

| Agent | Modernized 2026 Fields | Unambiguous Legacy Fallbacks | Phase / Completion Gate |
|---|---|---|---|
| `claude-code` | `tool_name` (`Read`\|`Bash`), `tool_input.{file_path,path,command}`, `tool_response` (string **or** object `{content, file.content, text, type:"pdf"}`) | Structured `HookPayload` object | `PostToolUse` only; rejects `Write`/`Edit`/partial/failed |
| `cursor` | `hook_event_name: "postToolUse"`, `tool_name` (`Read`\|`Shell`), `tool_input.{file_path,path,command}`, `tool_output` | `tool_response`, `stdout`, `output` | `postToolUse` only; rejects `preToolUse`/failed/partial |
| `copilot` | `toolName`, `toolArgs` (JSON object `{path, file_path, command}`), `toolResult.{textResultForLlm, resultType}` | Stringified `toolArgs`, legacy `tool_input`/`tool_response`, top-level `content`/`stdout`/`output` | `resultType == "success"` (or `CompletedResult`); rejects `"failure"`/`"denied"` |
| `gemini` | `hook_event_name: "AfterTool"`, `tool_name` (`read_file`\|`run_shell_command`), `tool_input.{file_path,path,command}`, `tool_response.{llmContent, error}` | `command_dialect` | Rejects `BeforeTool`, `tool_response.error`, empty/truncated |
| `vibe` | `tool_name` (`read_file`\|`bash`), `tool_input.{file_path,path,command}`, `tool_response`/`output`/`result` | `command_dialect` | `post_tool` only; rejects `pre_tool` / denied / failed |
| `pi` | `toolName` (`read`\|`bash`), `input.{path,file_path,command}`, `content` (text or `[{type:"text",text}]`) / `result`, `isError`, `cwd` | `command_dialect` | `tool_result` only; rejects `isError: true` / truncated |
| `hermes` | `tool_name` (`read_file`\|`terminal`), `args.{path,file_path,command}`, `result` (string or `{content, output, error}`) | `command_dialect` | `post_tool_call` only; rejects `error` / failed |
| `cline` | `hookName: "PostToolUse"`, `toolName` (`read_file`\|`execute_command`), `toolInput.{file_path,path,command}`, `toolResult.{content, success}` | `command_dialect` | Requires `toolResult.success != false` and complete `toolResult.content` |
| `antigravity` | `hookEventName: "PostToolUse"`, `toolCall.{name, args}`, `error`, `cwd` | None | Always `content_complete = false`; returns `{}` on stdout |
