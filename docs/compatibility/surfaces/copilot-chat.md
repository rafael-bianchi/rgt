# GitHub Copilot Chat (VS Code)

**RGT canonical agent**: `copilot`; **surface ID**: `copilot-chat`. RGT writes a dedicated `.github/hooks/rgt.json` (`version: 1`, `hooks.postToolUse`) in project workspaces alongside an RGT-owned guidance block in `.github/copilot-instructions.md`. Legacy `github.copilot.chat.hooks` entries in `.vscode/settings.json` or VS Code User `settings.json` are backed up (`.rgt.bak`) and stripped on init without disturbing unrelated VS Code settings; non-RGT or incompatible existing `rgt.json` files are left untouched as ownership conflicts.

## Candidate read path

`copilot-chat-view-result` (`view`) normalizes `postToolUse` payloads carrying `toolArgs` (`path`/`file_path` or `command` as JSON object or stringified JSON) and `toolResult.textResultForLlm` with `toolResult.resultType == "success"`, falling back to legacy `tool_input` / `tool_response`. Live host discovery, payload fields, and neutral response remain **unverified**; exclude non-success `resultType` (`failure`, `error`, `denied`, `canceled`), write/edit tools, and incomplete or snapshot-mismatched content.

**Vendor source**: [VS Code custom instructions](https://code.visualstudio.com/docs/copilot/customization/custom-instructions). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#copilot-chat-and-copilot-cli).
