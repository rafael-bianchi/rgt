# Cline

**RGT canonical agent**: `cline`. RGT installs a native `PostToolUse` hook script at `.clinerules/hooks/PostToolUse` (macOS/Linux, mode `0o755`) / `.clinerules/hooks/PostToolUse.ps1` (Windows) — or `~/Documents/Cline/Hooks/PostToolUse[.ps1]` with `-g` — invoking `<rgt_path> hook post --agent cline --rgt-managed` under an 800 ms fail-open watchdog, plus guidance at `.clinerules/rgt.md` (`~/.cline/rules/rgt.md` with `-g`). If project `.clinerules` is an RGT-only regular file, RGT backs it up (`.clinerules.rgt.bak`) and migrates it into the `.clinerules/` directory layout; user-owned regular `.clinerules` files are preserved untouched as conflicts.

## Candidate read paths

`cline-read-file-post` (`read_file`) and `cline-execute-command-post` (`execute_command`) normalize `PostToolUse` events (`hookName: "PostToolUse"`, `toolInput`, `toolResult.content` with `toolResult.success == true`) when decoded bytes match the current file snapshot. Live Cline hook invocation and capture remain **unverified**.

**Comparative source**: [`evidence.md`](../../../specs/044-verify-harness-compatibility/evidence.md#cline--roo-code).
