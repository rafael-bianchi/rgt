# Contract: `rgt doctor` Diagnostics & Documentation Reconciliation

**Feature**: `054-harness-hook-modernization` | **Date**: 2026-11-27

---

## 1. `rgt doctor` Inspection Contract

`rgt doctor` inspects local artifacts and guidance files separately without inferring live client loading or value capture. Exit code is `0` when all diagnostics are `Healthy` or `Warning`, and `1` when any diagnostic is `Error` (`Malformed`, `Obsolete`, `Ambiguous`, or missing/corrupt store).

### Updated Per-Surface Inspection Rules

| Surface | Inspected Artifact(s) | `Active` Requirements | `Obsolete` / `Malformed` / `Ambiguous` Triggers |
|---|---|---|---|
| `claude-code` | `.claude/settings.json`, `~/.claude/settings.json` | Single `PostToolUse` RGT callback under `hooks` with `type: "command"`, `matcher == "Read\|Bash"`, `--rgt-managed`, resolvable exe, **no** `PreToolUse` RGT entries | `Obsolete` if `PreToolUse` RGT entry exists, legacy matcher (`Read\|Edit\|Write\|Bash`), missing `--rgt-managed`, or unresolvable exe |
| `cursor` | `.cursor/hooks.json`, `~/.cursor/hooks.json` | Single `postToolUse` RGT callback under `hooks`, `matcher == "Shell\|Read"`, `--rgt-managed`, resolvable exe, **no** `preToolUse` RGT entries | `Obsolete` if `preToolUse` RGT entry exists, legacy `Shell` matcher, missing `--rgt-managed`, or unresolvable exe |
| `copilot-chat` | `.github/hooks/rgt.json` (plus legacy `.vscode/settings.json` / User `settings.json`) | `.github/hooks/rgt.json` has `version == 1`, single `hooks.postToolUse` RGT command with `--rgt-managed` & resolvable exe, **no** legacy `github.copilot.chat.hooks` RGT entries | `Obsolete` if legacy `github.copilot.chat.hooks` RGT entry remains; `Ambiguous` if non-RGT commands share `rgt.json`; `Malformed` if invalid JSON |
| `copilot-cli` | `.github/hooks/rgt.json`, `~/.copilot/hooks/rgt.json` | Active `rgt.json` in project or user `.copilot/hooks/` with `version == 1` and `hooks.postToolUse` RGT callback | `Malformed` if invalid JSON; `Ambiguous` if non-RGT commands present in `rgt.json`; `Obsolete` if unresolvable exe or missing `--rgt-managed` |
| `gemini` | `.gemini/settings.json`, `~/.gemini/settings.json` (plus legacy `hooks.toml`) | Nested `hooks.AfterTool` RGT callback with `type: "command"`, `matcher == "read_file\|run_shell_command"`, `--rgt-managed`, resolvable exe, **no** leftover `.gemini/hooks.toml` RGT entry | `Obsolete` if flat `AfterTool`, legacy `.gemini/hooks.toml` RGT entry present, missing `--rgt-managed`, or unresolvable exe |
| `vibe` | `.vibe/hooks.toml`, `~/.vibe/hooks.toml` (plus legacy `config.toml`) | `[[hooks]]` entry with `type == "post_tool"`, RGT `post` command, `--rgt-managed`, resolvable exe, **no** leftover `[[pre_tool]]` RGT entries | `Obsolete` if `[[pre_tool]]` / `[hooks].pre_tool` RGT entry present in `hooks.toml` or `config.toml`; `Malformed` on invalid TOML |
| `pi` | `.pi/extensions/rgt.ts`, `~/.pi/agent/extensions/rgt.ts` | Default export `export default function (pi)`, `pi.on("tool_result"`, `RGT-managed integration.`, `--rgt-managed`, resolvable exe | `Obsolete` if legacy `export const extension =` / `onToolCall` or unresolvable exe |
| `hermes` | `.hermes/plugins/rgt/__init__.py` + `plugin.yaml` + `.hermes/config.yaml` (and user equivalents, plus legacy `plugin.py` / `config.toml`) | `__init__.py` with `def register(ctx):` + `post_tool_call` + marker + resolvable exe; `plugin.yaml` declares `provides_hooks` containing `post_tool_call`; `config.yaml` `plugins.enabled` contains `"rgt"`; **no** legacy `plugin.py` or `config.toml` RGT enablement | `Obsolete` if legacy `plugin.py`, `entrypoint: plugin.py`, missing `config.yaml` enablement, or leftover `config.toml` `rgt` entry; `Malformed` if `config.yaml` invalid or `plugins.enabled` is non-sequence; diagnostic message directs user to `config.yaml` |
| `cline` | `.clinerules/hooks/PostToolUse[.ps1]`, `~/Documents/Cline/Hooks/PostToolUse[.ps1]` | Script exists, contains RGT-managed marker, invokes `hook post --agent cline --rgt-managed` with resolvable exe, and on POSIX has executable mode (`mode & 0o111 != 0`) | `Obsolete` if non-executable on POSIX, unresolvable exe, or legacy `.clinerules` file collides with `.clinerules/` dir; `UserOwned` / `Missing` if custom script without RGT marker |
| `antigravity` | `.agents/hooks.json`, `~/.gemini/config/hooks.json` (plus guidance under `.agents/rules/` and `~/.gemini/config/rules/`, and legacy `~/.agents/rules/antigravity-rgt-rules.md`) | `rgt.PostToolUse` nested command callback with `--rgt-managed`, resolvable exe; guidance inspected at `~/.gemini/config/rules/antigravity-rgt-rules.md` for User scope | `Obsolete` if legacy global `~/.agents/rules/antigravity-rgt-rules.md` RGT block remains when `~/.gemini/config/` is active or unresolvable exe; `Malformed` on invalid JSON |

---

## 2. Documentation Reconciliation Checklist (FR-013)

1. **`README.md`**:
   - Command summary table (`#what-rgt-does`): list `rgt graph` formats as `(text, Mermaid, DOT, or Turtle)` (matching `#provenance` and actual CLI).
   - MCP Server tools table (`#mcp-server`): add `export_graph` ("Export the dependency graph in text, mermaid, dot, or ttl format").
   - Supported AI Tools table (`#supported-ai-tools`): update rows for Claude Code, Cursor, GitHub Copilot (VS Code & CLI), Gemini CLI, Mistral Vibe, Pi, Hermes, Cline, and Google Antigravity so every method, config path, and unverified status matches the modernized implementation and `support-matrix.md`.
2. **`AGENTS.md`**:
   - Update integration overview wording if any surface tier counts changed (e.g., noting which agents have native hooks/plugins vs guidance-only: Roo Code and Kilo Code remain guidance-only, while Cline and Antigravity have native hooks; Antigravity and Windsurf remain instruction-only for value capture).
3. **`docs/compatibility/support-matrix.md`**:
   - Update rows for `claude-code`, `cursor`, `copilot-chat`, `copilot-cli`, `gemini`, `vibe`, `pi`, `hermes`, `cline`, and `antigravity` with accurate local registration paths, candidate read-path IDs, exclusions, and **Unverified / unverified** live status (only `opencode` `1.18.32 / macos/aarch64` remains verified).
   - Update `Implementation acceptance audit` notes/links as needed without falsely claiming live verification for newly modernized surfaces.
4. **`docs/compatibility/surfaces/*.md`**:
   - Reconcile `claude-code.md`, `cursor.md`, `copilot-chat.md`, `copilot-cli.md`, `gemini.md`, `vibe.md`, `pi.md`, `hermes.md`, `cline.md`, and `antigravity.md` to reflect their modernized schemas, paths, legacy migration behavior, and unverified live-capture status.
