# Mistral Vibe

**RGT canonical agent**: `vibe`. RGT writes a `[[hooks]]` entry (`name = "rgt"`, `type = "post_tool"`, `match = "read_file|bash"`) in `.vibe/hooks.toml` (`~/.vibe/hooks.toml` with `-g`), plus recording guidance in project `AGENTS.md` or `~/.vibe/AGENTS.md`. Legacy RGT-owned `[[pre_tool]]` / `[hooks].pre_tool` entries in `.vibe/config.toml` or `.vibe/hooks.toml` are backed up (`.rgt.bak`) and stripped on init. The old `~/.vibe/prompts/rgt.md` path is retired.

## Candidate read paths

`vibe-read-file-post` (`read_file`) and `vibe-bash-read-post` (`bash`) accept `post_tool` payloads with completed `tool_response`/`tool_output`/`result` text matching the current file snapshot. `pre_tool`, write/edit tools, and incomplete or snapshot-mismatched content are excluded. Live Vibe version/platform behavior remains **unverified**; reload Vibe and follow loaded guidance for manual `rgt record <file>`.

**Vendor source**: [Mistral Vibe README](https://github.com/mistralai/mistral-vibe/blob/main/README.md). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#mistral-vibe).
