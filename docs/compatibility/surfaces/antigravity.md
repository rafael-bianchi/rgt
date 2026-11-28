# Google Antigravity

**RGT canonical agent**: `antigravity`. RGT installs a `PostToolUse`-only named hook (`"rgt"`, matcher `view_file|read_file|run_command`) in `.agents/hooks.json` (`~/.gemini/config/hooks.json` with `-g`) and guidance in `.agents/rules/antigravity-rgt-rules.md` (`~/.gemini/config/rules/antigravity-rgt-rules.md` with `-g`). During `-g` init, clearly RGT-owned blocks in legacy `~/.agents/rules/antigravity-rgt-rules.md` are backed up (`.rgt.bak`) and removed without deleting unrelated user content.

Because Antigravity `PostToolUse` payloads omit completed file text, RGT's passive handler always gates `content_complete` to `false` (creating zero root nodes) and prints `{}` on stdout across all exit paths. No automatic read-path ID is asserted; value recording remains instruction-only (`rgt record <file>`), and live Antigravity behavior is **unverified**.

**Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#google-antigravity).
