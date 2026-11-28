# Hermes

**RGT canonical agent**: `hermes`. RGT installs `.hermes/plugins/rgt/__init__.py` (`def register(ctx): ctx.register_hook("post_tool_call", ...)`) and `plugin.yaml` (`provides_hooks: [post_tool_call]`), enables `"rgt"` under `plugins.enabled` in `.hermes/config.yaml` (`~/.hermes/config.yaml` with `-g`), and writes project context guidance (`.hermes.md`, `HERMES.md`, `AGENTS.override.md`, `AGENTS.md`, `CLAUDE.md`, or `.cursorrules`). Legacy RGT `plugin.py` files and `plugins.enabled` `"rgt"` entries in `config.toml` are backed up (`.rgt.bak`) and cleaned up on init.

## Candidate read paths

`hermes-read-file-post` (`read_file`) and `hermes-terminal-read-post` (`terminal`) normalize `post_tool_call` `args.{path, file_path, command}` and completed `result` text (plus legacy command fallbacks) when bytes match the current snapshot. Live Hermes plugin loading and capture remain **unverified**; Hermes started with `--ignore-rules` bypasses guidance.

**Vendor source**: [Hermes context-file documentation](https://github.com/NousResearch/hermes-agent/blob/main/website/docs/user-guide/features/context-files.md). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#hermes).
