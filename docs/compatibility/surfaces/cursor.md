# Cursor

**RGT canonical agent**: `cursor`. **RGT registration**: `.cursor/hooks.json` (`~/.cursor/hooks.json` with `-g`) with `postToolUse`-only matcher `Shell|Read`; legacy `preToolUse` RGT entries and `Shell`-only matchers are backed up (`.rgt.bak`) and stripped on init. `rgt init` also installs project guidance in `.cursor/rules/rgt.mdc`, with an always-applied Cursor rule and an RGT-owned block. A clearly RGT-owned rule with LF or CRLF frontmatter is repaired to `alwaysApply: true` during normal initialization; unrelated content is preserved and backed up. Ambiguous ownership requires manual repair. **Live status**: unverified; no version/platform observation is recorded.

## Candidate read paths

`cursor-read-tool-output` (`Read`) and `cursor-shell-read-output` (`Shell`) accept `postToolUse` `tool_output` (or legacy `tool_response` / `stdout` / `output`) when the decoded bytes match the current file snapshot. A path or arbitrary command output without an exact snapshot match cannot create nodes. These remain support candidates pending live verification of Cursor's payload shape and neutral response contract.

RGT's current no-op is exit `0` with empty stdout. Exclude `preToolUse`, write/edit tools, absent/filtered output, and shell results that do not byte-match the file snapshot.

**Vendor sources**: [Cursor hooks documentation](https://docs.cursor.com/agent/hooks), [Cursor rules](https://cursor.com/docs/rules). **Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#cursor).
