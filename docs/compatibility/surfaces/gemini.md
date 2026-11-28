# Gemini CLI

**RGT canonical agent**: `gemini`. RGT writes a nested `AfterTool` hook group in `.gemini/settings.json` (`~/.gemini/settings.json` with `-g`) with matcher `read_file|run_shell_command`, plus an RGT-owned guidance block to project `GEMINI.md` or `~/.gemini/GEMINI.md`. Legacy RGT-owned `.gemini/hooks.toml` entries are backed up (`.rgt.bak`) and stripped/deleted on init.

## Candidate read paths

`gemini-read-file-llm-content` (`read_file`) and `gemini-shell-read-output` (`run_shell_command`) normalize `AfterTool` events carrying `tool_response.llmContent` (with legacy fallback to `content`/`stdout`) when `tool_response.error` is null/absent and decoded bytes match the current file snapshot. Live Gemini CLI version/platform behavior and discovery remain **unverified**; `BeforeTool`, errors, and incomplete results are excluded.

**Vendor sources**: [Gemini CLI hooks documentation](https://github.com/google-gemini/gemini-cli/blob/main/docs/hooks/reference.md), [GEMINI.md context files](https://geminicli.com/docs/cli/gemini-md/). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#gemini-cli).
