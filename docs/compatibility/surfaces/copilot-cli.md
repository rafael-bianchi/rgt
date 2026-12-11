# GitHub Copilot CLI

**RGT canonical agent**: `copilot`; **surface ID**: `copilot-cli`. RGT writes dedicated hook configuration to `.github/hooks/rgt.json` (workspace) or `~/.copilot/hooks/rgt.json` (`-g`, `version: 1`, `hooks.postToolUse`), plus instruction guidance in `<copilot_cli_config_dir>/AGENTS.md`. Non-RGT or incompatible existing `rgt.json` files are left untouched as ownership conflicts.

The user-scope hook serves CLI. Its registration and shared `copilot` attribution do not establish that VS Code Chat loaded a hook. Use `rgt record <file>` while live CLI capture remains unverified.

## Candidate read path

`copilot-cli-view-result` (`view`) accepts `postToolUse` `toolArgs` (object or stringified JSON) with `toolResult.resultType == "success"` and `toolResult.textResultForLlm` (with legacy `tool_input`/`tool_response` and `command_dialect` fallbacks). Live CLI loading, payload fields, neutral response, and version/platform remain **unverified**.

**Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#copilot-chat-and-copilot-cli).
