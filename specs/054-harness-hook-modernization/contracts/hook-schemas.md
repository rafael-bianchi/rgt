# Contract: Agent Hook Schemas, Paths, and Payloads

**Feature**: `054-harness-hook-modernization` | **Date**: 2026-11-27

All 9 modernized integrations follow RGT Constitution Principle VIII (thin delegate glue, zero business logic outside the Rust binary, fail-open within 800 ms child / 1 s overall budget) and Principle IX/X (exact snapshot match required for every root value).

---

## 1. Gemini CLI (`gemini`)

- **Config Path**: `.gemini/settings.json` (project) | `~/.gemini/settings.json` (global). `.gemini/hooks.toml` is retired.
- **On-disk Registration Schema**:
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
- **Legacy Migration**: Clearly RGT-owned `.gemini/hooks.toml` / `~/.gemini/hooks.toml` is backed up (`.rgt.bak`) and deleted (or stripped if shared); clearly RGT-owned flat `AfterTool` entries in `settings.json` are upgraded in place.
- **Accepted Stdin Payload (Modern)**:
  ```json
  {
    "hook_event_name": "AfterTool",
    "cwd": "/repo",
    "tool_name": "read_file",
    "tool_input": { "file_path": "data.csv" },
    "tool_response": {
      "llmContent": "revenue,cost\n100,40\n",
      "error": null
    }
  }
  ```
  - Also accepts `run_shell_command` via `command_dialect`.
  - Rejects `BeforeTool`, `tool_response.error != null`, truncated/partial flags.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 2. GitHub Copilot (`copilot` -> surfaces `copilot-chat` & `copilot-cli`)

- **Config Paths**:
  - Workspace (VS Code Copilot Chat + Copilot CLI): `.github/hooks/rgt.json`
  - Global Copilot CLI: `~/.copilot/hooks/rgt.json`
  - Guidance: `.github/copilot-instructions.md` (project) and `<copilot_cli_config_dir>/AGENTS.md` (user).
- **On-disk Registration Schema**:
  ```json
  {
    "version": 1,
    "hooks": {
      "postToolUse": [
        {
          "type": "command",
          "command": "<direct_hook_command(rgt_path, \"post\", \"copilot\")>",
          "timeout": 5
        }
      ]
    }
  }
  ```
- **Conflict & Legacy Migration**:
  - If `rgt.json` exists and contains non-RGT commands or non-object/non-v1 structure, refuse overwrite (`AgentOutcome::Conflict`).
  - Clearly RGT-owned `github.copilot.chat.hooks` entries in `.vscode/settings.json` or VS Code User `settings.json` are backed up (`.rgt.bak`) and stripped, leaving unrelated VS Code settings intact.
- **Accepted Stdin Payload (Modern + Legacy Fallback)**:
  ```json
  {
    "cwd": "/repo",
    "toolName": "view",
    "toolArgs": { "path": "data.csv" },
    "toolResult": {
      "resultType": "success",
      "textResultForLlm": "100\n"
    }
  }
  ```
  - Fallback: JSON-stringified `toolArgs`, legacy `tool_input` / `tool_response`, top-level `content` / `stdout` / `output`, and shell-command extraction in `toolArgs.command`.
  - Rejects `toolResult.resultType` in `{"failure", "error", "denied", "canceled", "cancelled"}`.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 3. Mistral Vibe (`vibe`)

- **Config Path**: `.vibe/hooks.toml` (project) | `~/.vibe/hooks.toml` (global).
- **On-disk Registration Schema**:
  ```toml
  [[hooks]]
  name = "rgt"
  type = "post_tool"
  match = "read_file|bash"
  command = "<direct_hook_command(rgt_path, \"post\", \"vibe\")>"
  timeout = 5
  strict = false
  ```
- **Legacy Migration**: Clearly RGT-owned `[[pre_tool]]` / `[hooks].pre_tool` entries in `.vibe/config.toml`, `~/.vibe/config.toml`, `.vibe/hooks.toml`, or `~/.vibe/hooks.toml` are backed up (`.rgt.bak`) and stripped; emptied RGT-only `config.toml` is deleted.
- **Accepted Stdin Payload**:
  - `hook_event_name`: `"post_tool"` (rejects `"pre_tool"`), `tool_name` (`read_file`, `bash`), `tool_input`, `tool_response`/`output`/`result`, `cwd`.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 4. Pi (`pi`)

- **Plugin Path**: `.pi/extensions/rgt.ts` (project) | `~/.pi/agent/extensions/rgt.ts` (global).
- **On-disk Glue Contract**:
  - `export default function (pi) { ... }` subscribing to `pi.on("tool_result", (event, ctx) => { ... })`.
  - Passes `{ ...event, cwd: ctx?.cwd }` to `<rgt_path> hook post --agent pi --rgt-managed` with `timeout: 800` and fail-open `try/catch`.
- **Legacy Migration**: Recognizes legacy `export const extension =` / `export async function onToolCall` calling `rgt hook post --agent pi` as RGT-owned and replaces after `.rgt.bak` backup.
- **Accepted Stdin Payload**:
  - `toolName`: `"read"` (`input.path` / `input.file_path`) or `"bash"` (`input.command`), `isError` (must not be `true`), `content` (`string` or `[{ type: "text", text: "..." }]`) or `result.{content, text, output}`, plus `command_dialect` fallback.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 5. Hermes (`hermes`)

- **Plugin & Config Paths**:
  - Plugin directory: `.hermes/plugins/rgt/` (project) | `~/.hermes/plugins/rgt/` (global)
  - Files: `__init__.py` + `plugin.yaml`
  - Enablement config: `.hermes/config.yaml` (project) | `~/.hermes/config.yaml` (global)
- **On-disk Glue & Manifest Contract**:
  - `plugin.yaml`:
    ```yaml
    name: rgt
    version: 0.2.0
    description: Provenance tracking for numeric and date values
    provides_hooks:
      - post_tool_call
    ```
  - `__init__.py`:
    ```python
    # RGT-managed integration. rgt init may safely replace this file.
    import json
    import subprocess

    def _on_post_tool_call(tool_name, args, result=None, **kwargs):
        try:
            subprocess.run(
                ["<rgt_path>", "hook", "post", "--agent", "hermes", "--rgt-managed"],
                input=json.dumps({"event": "post_tool_call", "tool_name": tool_name, "args": args, "result": result}).encode("utf-8"),
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
                timeout=0.8,
            )
        except Exception:
            pass

    def register(ctx):
        ctx.register_hook("post_tool_call", _on_post_tool_call)
    ```
  - `config.yaml`: Ensures `plugins.enabled` contains `rgt` while preserving all existing YAML comments, order, and keys.
- **Legacy Migration**: Backs up and removes clearly RGT-owned `plugin.py`, updates `plugin.yaml`, and strips `"rgt"` from legacy `.hermes/config.toml` / `~/.hermes/config.toml` (deleting emptied RGT-only `config.toml`).
- **Accepted Stdin Payload**:
  - `tool_name` (`read_file`, `terminal`), `args.{path, file_path, command}`, `result` (string or object `{content, output, text, error}`), plus `command_dialect` fallback.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 6. Cursor (`cursor`)

- **Config Path**: `.cursor/hooks.json` (project) | `~/.cursor/hooks.json` (global).
- **On-disk Registration Schema**:
  ```json
  {
    "version": 1,
    "hooks": {
      "postToolUse": [
        {
          "matcher": "Shell|Read",
          "command": "<direct_hook_command(rgt_path, \"post\", \"cursor\")>"
        }
      ]
    }
  }
  ```
- **Legacy Migration**: Strips clearly RGT-owned `hooks.preToolUse` and upgrades legacy `matcher: "Shell"` to `"Shell|Read"`.
- **Accepted Stdin Payload**:
  - `hook_event_name: "postToolUse"`, `tool_name` (`Read` | `Shell`), `tool_input.{file_path, path, command}`, `tool_output` (modern) or `tool_response` / `stdout` / `output` (legacy fallback), `workspace_roots[0]` / `cwd`.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 7. Claude Code (`claude-code`)

- **Config Path**: `.claude/settings.json` (project) | `~/.claude/settings.json` (global).
- **On-disk Registration Schema**:
  ```json
  {
    "hooks": {
      "PostToolUse": [
        {
          "matcher": "Read|Bash",
          "hooks": [
            {
              "type": "command",
              "command": "<direct_hook_command(rgt_path, \"post\", \"claude-code\")>"
            }
          ]
        }
      ]
    }
  }
  ```
- **Legacy Migration**: Strips clearly RGT-owned `hooks.PreToolUse` and upgrades `Read|Edit|Write|Bash` to `Read|Bash`.
- **Accepted Stdin Payload**:
  - `tool_name` (`Read` | `Bash`), `tool_input.{file_path, path, command}`, `tool_response` as **either** a plain JSON string **or** an object (`{content}`, `{file: {content}}`, `{text}`, or `{type: "pdf", file: {base64}}`).
- **Stdout**: Empty on ordinary/no-op events; additive `{"hookSpecificOutput":{"hookEventName":"PostToolUse","additionalContext":...}}` for verified PDF capture.

---

## 8. Cline (`cline`)

- **Hook Script Paths**:
  - Project: `.clinerules/hooks/PostToolUse` (macOS/Linux, `0o755`) | `.clinerules/hooks/PostToolUse.ps1` (Windows)
  - Global: `~/Documents/Cline/Hooks/PostToolUse` (macOS/Linux, `0o755`) | `~/Documents/Cline/Hooks/PostToolUse.ps1` (Windows)
- **Guidance Paths**:
  - Project: `.clinerules/rgt.md` (with automatic backup + migration if `.clinerules` is an RGT-only file; conflict error if `.clinerules` is a user-owned regular file)
  - Global: `~/.cline/rules/rgt.md`
- **Script Contract**:
  - Must carry RGT's managed marker comment (`# RGT-managed integration. rgt init may safely replace this file.`), invoke `<rgt_path> hook post --agent cline --rgt-managed` with 800 ms timeout watchdog, and exit `0` fail-open.
- **Accepted Stdin Payload**:
  ```json
  {
    "hookName": "PostToolUse",
    "toolName": "read_file",
    "toolInput": { "file_path": "src/data.csv" },
    "toolResult": { "content": "...", "success": true }
  }
  ```
  - Also accepts `execute_command` via command fallback. Rejects `toolResult.success == false` or missing `content`.
- **Stdout**: Empty on no-op/success (exit `0`).

---

## 9. Google Antigravity (`antigravity`)

- **Hook & Guidance Paths**:
  - Project: `.agents/hooks.json` and `.agents/rules/antigravity-rgt-rules.md`
  - Global: `~/.gemini/config/hooks.json` and `~/.gemini/config/rules/antigravity-rgt-rules.md`
- **On-disk Registration Schema (`hooks.json`)**:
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
- **Legacy Migration**: Backs up and removes clearly RGT-owned `~/.agents/rules/antigravity-rgt-rules.md` during `-g` init (or strips only the RGT block if user text exists).
- **Accepted Stdin Payload & Capture Gate**:
  - `hookEventName: "PostToolUse"`, `toolCall.{name, args}`, `error`, `cwd`.
  - **Value Gate**: Because Antigravity `PostToolUse` omits inline file output, `content_complete` is ALWAYS `false` — zero root nodes created (`CaptureTier::InstructionOnly`).
- **Stdout**: Always prints `{}` (valid empty JSON object required by Antigravity `PostToolUse`) with exit `0`, even on malformed/empty stdin.
