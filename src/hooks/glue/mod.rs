//! Embedded thin glue artifacts for plugin-based and rules-file agents.
//!
//! These constants are written verbatim by the installer to each agent's
//! config path at `rgt init` time (constitution I Agent-Side Glue Exemption).
//! They are thin delegates only: they parse the agent's native event JSON and
//! invoke the `rgt` CLI as a subprocess: zero business logic (constitution
//! VIII). Every glue artifact fails open: if the `rgt` binary or the agent's
//! runtime is absent, execution is a no-op that never blocks the agent.

/// OpenCode TypeScript plugin (`rgt.ts`).
///
/// Written to `~/.config/opencode/plugins/` (global) or `.opencode/plugins/`
/// (project). Only captures post-tool events. `rgt_path` is the absolute path
/// to the CLI binary, injected at `rgt init` time (FR-003).
pub fn opencode_plugin(rgt_path: &str) -> String {
    let exe = js_string_literal(rgt_path);
    format!(
        r#"import {{ spawnSync }} from "node:child_process";

// RGT-managed integration. rgt init may safely replace this file.
export const RgtPlugin = async ({{ directory }}) => ({{
  "tool.execute.after": async (input, output) => {{
    try {{
      spawnSync("{exe}", ["hook", "post", "--agent", "opencode", "--rgt-managed"], {{
        cwd: directory,
        input: JSON.stringify({{
          event: "tool.execute.after",
          tool: input.tool,
          args: input.args,
          result: output,
        }}),
        encoding: "utf-8",
        timeout: 800,
      }});
    }} catch {{
      // fail-open: never block or alter the agent's tool call
    }}
  }},
}});
"#
    )
}

/// Pi TypeScript extension (`rgt.ts`).
///
/// Written to `.pi/extensions/` (project) or `~/.pi/agent/extensions/`
/// (`--global`). Only captures post-tool events. `rgt_path` is the absolute
/// path to the CLI binary, injected at `rgt init` time (FR-003).
pub fn pi_extension(rgt_path: &str) -> String {
    let exe = js_string_literal(rgt_path);
    format!(
        r#"// RGT-managed integration. rgt init may safely replace this file.
import {{ spawnSync }} from "node:child_process";

export default function (pi) {{
  if (!pi || typeof pi.on !== "function") return;
  pi.on("tool_result", (event, ctx) => {{
    try {{
      const base = event && typeof event === "object" ? event : {{}};
      const cwd =
        ctx && typeof ctx.cwd === "string" ? ctx.cwd : base.cwd;
      const payload = {{ ...base, event: "tool_result", cwd }};
      spawnSync("{exe}", ["hook", "post", "--agent", "pi", "--rgt-managed"], {{
        input: JSON.stringify(payload),
        encoding: "utf-8",
        timeout: 800,
      }});
    }} catch {{
      // fail-open: never block or alter the agent's tool call
    }}
  }});
}}
"#
    )
}

/// Hermes Python plugin (`__init__.py`).
///
/// Written to `~/.hermes/plugins/rgt/` (global) or `.hermes/plugins/rgt/`
/// (project) and enabled via `plugins.enabled` in the Hermes `config.yaml`. Only
/// captures post-tool events. `rgt_path` is the absolute path to the CLI
/// binary, injected at `rgt init` time (FR-003); it replaces the PATH lookup.
pub fn hermes_plugin(rgt_path: &str) -> String {
    let exe = py_string_literal(rgt_path);
    format!(
        r#"# RGT-managed integration. rgt init may safely replace this file.
import json
import subprocess


def _on_post_tool_call(tool_name, args, result=None, **kwargs):
    try:
        payload = {{
            "event": "post_tool_call",
            "tool_name": tool_name,
            "args": args,
            "result": result,
        }}
        subprocess.run(
            [{exe}, "hook", "post", "--agent", "hermes", "--rgt-managed"],
            input=json.dumps(payload).encode("utf-8"),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            timeout=0.8,
        )
    except Exception:
        # fail-open: never block or alter the agent's tool call
        pass


def register(ctx):
    ctx.register_hook("post_tool_call", _on_post_tool_call)
"#
    )
}

/// Hermes plugin descriptor (`plugin.yaml`).
pub fn hermes_plugin_yaml() -> String {
    "name: rgt\nversion: 0.2.0\ndescription: Provenance tracking for numeric and date values\nprovides_hooks:\n  - post_tool_call\n"
        .to_string()
}

/// Escapes `s` for embedding inside a double-quoted JavaScript string literal.
fn js_string_literal(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Escapes `s` for embedding inside a double-quoted Python string literal.
fn py_string_literal(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Escapes `s` as a POSIX shell single-quoted literal.
fn sh_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\"'\"'"))
}

/// Escapes `s` as a PowerShell single-quoted literal.
fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Cline POSIX hook script (`PostToolUse`), written with mode `0o755` on
/// macOS/Linux. Runs `<rgt_path> hook post --agent cline --rgt-managed` under an
/// 800 ms fail-open watchdog and always exits `0`.
pub fn cline_posix_hook(rgt_path: &str) -> String {
    let exe = sh_single_quote(rgt_path);
    format!(
        r#"#!/bin/sh
# RGT-managed integration. rgt init may safely replace this file.
_rgt_bin={exe}
if [ ! -x "$_rgt_bin" ]; then
  exit 0
fi
if true 2>/dev/null 3<&0; then
  exec 3<&0
else
  exec 3</dev/null
fi
"$_rgt_bin" hook post --agent cline --rgt-managed <&3 3<&- >/dev/null 2>&1 &
_rgt_pid=$!
exec 3<&-
(
  trap 'kill "$_rgt_timer" 2>/dev/null || true; exit 0' 0 2 15
  sleep 0.8 2>/dev/null &
  _rgt_timer=$!
  wait "$_rgt_timer" 2>/dev/null || true
  if kill -0 "$_rgt_pid" 2>/dev/null; then
    kill -TERM "$_rgt_pid" 2>/dev/null || true
    sleep 0.05 2>/dev/null || true
    kill -KILL "$_rgt_pid" 2>/dev/null || true
  fi
) </dev/null >/dev/null 2>&1 &
_rgt_wd=$!
wait "$_rgt_pid" 2>/dev/null || true
kill -TERM "$_rgt_wd" 2>/dev/null || true
wait "$_rgt_wd" 2>/dev/null || true
exit 0
"#
    )
}

/// Cline Windows hook script (`PostToolUse.ps1`). Runs
/// `<rgt_path> hook post --agent cline --rgt-managed` under an 800 ms
/// fail-open watchdog and always exits `0`.
pub fn cline_windows_hook(rgt_path: &str) -> String {
    let exe = ps_single_quote(rgt_path);
    format!(
        r#"# RGT-managed integration. rgt init may safely replace this file.
$ErrorActionPreference = 'SilentlyContinue'
$clock = [System.Diagnostics.Stopwatch]::StartNew()
$p = $null
$cts = $null
$started = $false
try {{
  $p = New-Object System.Diagnostics.Process
  $p.StartInfo = New-Object System.Diagnostics.ProcessStartInfo
  $p.StartInfo.FileName = {exe}
  $p.StartInfo.Arguments = 'hook post --agent cline --rgt-managed'
  $p.StartInfo.UseShellExecute = $false
  $p.StartInfo.CreateNoWindow = $true
  $p.StartInfo.RedirectStandardInput = $true
  $p.StartInfo.RedirectStandardOutput = $true
  $p.StartInfo.RedirectStandardError = $true
  $started = $p.Start()
  if ($started) {{
    $cts = New-Object System.Threading.CancellationTokenSource
    $stdoutTask = $p.StandardOutput.ReadToEndAsync()
    $stderrTask = $p.StandardError.ReadToEndAsync()
    $stdinTask = [Console]::OpenStandardInput().CopyToAsync($p.StandardInput.BaseStream, 81920, $cts.Token)
    while (-not $p.HasExited -and -not $stdinTask.IsCompleted -and $clock.ElapsedMilliseconds -lt 800) {{
      $remaining = [Math]::Max(0, 800 - [int]$clock.ElapsedMilliseconds)
      if ($remaining -gt 0) {{ $p.WaitForExit([int][Math]::Min(10, $remaining)) | Out-Null }}
    }}
    if ($stdinTask.IsCompleted) {{ $p.StandardInput.Close() }}
    $remaining = [Math]::Max(0, 800 - [int]$clock.ElapsedMilliseconds)
    if (-not $p.HasExited -and $remaining -gt 0) {{ $p.WaitForExit([int]$remaining) | Out-Null }}
    if (-not $p.HasExited) {{ try {{ $p.Kill() }} catch {{ }}; $p.WaitForExit(50) | Out-Null }}
    $cts.Cancel()
    $p.StandardInput.Close()
  }}
}} catch {{ }} finally {{
  if ($cts) {{ $cts.Cancel() }}
  if ($started -and $p -and -not $p.HasExited) {{ try {{ $p.Kill() }} catch {{ }}; $p.WaitForExit(50) | Out-Null }}
}}
exit 0
"#
    )
}

/// Roo Code rules-file section, appended to `.roo/rules/rgt.md`.
pub const ROO_RULES: &str = CLINE_RULES;

/// Cline rules-file section, appended to `.clinerules`.
pub const CLINE_RULES: &str = "\n## RGT Integration\n\
    RGT tracks numeric and date provenance for AI coding agents.\n\
    \n\
    ### Recording Values\n\
    After reading a data file containing numbers or dates, record its values:\n\
    - `rgt record <file>`: extracts and tracks numeric/date values from file content\n\
    - `rgt record <file> --number-format <us|eu|auto>`: parse numbers with a specific locale (`.`/`,` separator convention); default is the project's persisted setting, then `auto`\n\
    - Run `rgt status` to check what's tracked\n\
    \n\
    ### Recording Derivations\n\
    After computing a derived value from tracked root nodes:\n\
    - `rgt derive --parents <id1>,<id2> --operation EXPRESSION --expression \"a - b\" --result <val>`\n\
    - The derivation is verified before recording; wrong results are rejected (exit 1)\n\
    - Temporal values: `rgt derive --parents <date1>,<date2> --operation DATE_DIFF [--unit days]`: elapsed gap (`date2 - date1`) as an exact Duration\n\
    - `rgt derive --parents <duration1>,<duration2> --operation DURATION_SUM|DURATION_AVG [--unit minutes]`: typed Duration aggregate\n\
    \n\
    ### Inspecting the Graph\n\
    - `rgt status`: see all tracked nodes and staleness state\n\
    - `rgt query <node_id>`: trace provenance lineage for a value\n\
    - `rgt graph`: export the dependency graph as text, mermaid, DOT, or Turtle (`--format ttl`)\n\
    - `rgt gc [--vacuum]`: remove obsolete (stale, dependent-free) nodes\n\
    - `rgt doctor`: diagnose hook installation and capture health (0 = healthy/warnings, 1 = error)\n\
    \n\
    Run `rgt --help` for all available commands.\n";

/// Antigravity rules file, written to `.agents/rules/antigravity-rgt-rules.md`.
pub const ANTIGRAVITY_RULES: &str = "# RGT Integration\n\
    RGT tracks numeric and date provenance for AI coding agents.\n\
    \n\
    ## Recording Values\n\
    After reading a data file containing numbers or dates, record its values:\n\
    - `rgt record <file>`: extracts and tracks numeric/date values from file content\n\
    - `rgt record <file> --number-format <us|eu|auto>`: parse numbers with a specific locale (`.`/`,` separator convention); default is the project's persisted setting, then `auto`\n\
    - Run `rgt status` to check what's tracked\n\
    \n\
    ## Recording Derivations\n\
    After computing a derived value from tracked root nodes:\n\
    - `rgt derive --parents <id1>,<id2> --operation EXPRESSION --expression \"a - b\" --result <val>`\n\
    - The derivation is verified before recording; wrong results are rejected (exit 1)\n\
    - Temporal values: `rgt derive --parents <date1>,<date2> --operation DATE_DIFF [--unit days]`: elapsed gap (`date2 - date1`) as an exact Duration\n\
    - `rgt derive --parents <duration1>,<duration2> --operation DURATION_SUM|DURATION_AVG [--unit minutes]`: typed Duration aggregate\n\
    \n\
    ## Inspecting the Graph\n\
    - `rgt status`: see all tracked nodes and staleness state\n\
    - `rgt query <node_id>`: trace provenance lineage for a value\n\
    - `rgt graph`: export the dependency graph as text, mermaid, DOT, or Turtle (`--format ttl`)\n\
    - `rgt gc [--vacuum]`: remove obsolete (stale, dependent-free) nodes\n\
    - `rgt doctor`: diagnose hook installation and capture health (0 = healthy/warnings, 1 = error)\n\
    \n\
    Run `rgt --help` for all available commands.\n";

/// Kilo rules file, written to `.kilocode/rules/rgt-rules.md`.
pub const KILO_RULES: &str = "# RGT Integration\n\
    RGT tracks numeric and date provenance for AI coding agents.\n\
    \n\
    ## Recording Values\n\
    After reading a data file containing numbers or dates, record its values:\n\
    - `rgt record <file>`: extracts and tracks numeric/date values from file content\n\
    - `rgt record <file> --number-format <us|eu|auto>`: parse numbers with a specific locale (`.`/`,` separator convention); default is the project's persisted setting, then `auto`\n\
    - Run `rgt status` to check what's tracked\n\
    \n\
    ## Recording Derivations\n\
    After computing a derived value from tracked root nodes:\n\
    - `rgt derive --parents <id1>,<id2> --operation EXPRESSION --expression \"a - b\" --result <val>`\n\
    - The derivation is verified before recording; wrong results are rejected (exit 1)\n\
    - Temporal values: `rgt derive --parents <date1>,<date2> --operation DATE_DIFF [--unit days]`: elapsed gap (`date2 - date1`) as an exact Duration\n\
    - `rgt derive --parents <duration1>,<duration2> --operation DURATION_SUM|DURATION_AVG [--unit minutes]`: typed Duration aggregate\n\
    \n\
    ## Inspecting the Graph\n\
    - `rgt status`: see all tracked nodes and staleness state\n\
    - `rgt query <node_id>`: trace provenance lineage for a value\n\
    - `rgt graph`: export the dependency graph as text, mermaid, DOT, or Turtle (`--format ttl`)\n\
    - `rgt gc [--vacuum]`: remove obsolete (stale, dependent-free) nodes\n\
    - `rgt doctor`: diagnose hook installation and capture health (0 = healthy/warnings, 1 = error)\n\
    \n\
    Run `rgt --help` for all available commands.\n";

/// Copilot CLI instructions file, written to `~/.config/github-copilot/AGENTS.md`.
///
/// Copilot CLI (like Codex) consumes project `AGENTS.md` instructions; the
/// file written here carries the RGT usage instructions for the CLI agent.
pub const COPILOT_CLI_RULES: &str = "\n## RGT Integration\n\
    RGT tracks numeric and date provenance for AI coding agents.\n\
    \n\
    ### Recording Values\n\
    After reading a data file containing numbers or dates, record its values:\n\
    - `rgt record <file>`: extracts and tracks numeric/date values from file content\n\
    - `rgt record <file> --number-format <us|eu|auto>`: parse numbers with a specific locale (`.`/`,` separator convention); default is the project's persisted setting, then `auto`\n\
    - Run `rgt status` to check what's tracked\n\
    \n\
    ### Recording Derivations\n\
    After computing a derived value from tracked root nodes:\n\
    - `rgt derive --parents <id1>,<id2> --operation EXPRESSION --expression \"a - b\" --result <val>`\n\
    - The derivation is verified before recording; wrong results are rejected (exit 1)\n\
    - Temporal values: `rgt derive --parents <date1>,<date2> --operation DATE_DIFF [--unit days]`: elapsed gap (`date2 - date1`) as an exact Duration\n\
    - `rgt derive --parents <duration1>,<duration2> --operation DURATION_SUM|DURATION_AVG [--unit minutes]`: typed Duration aggregate\n\
    \n\
    ### Inspecting the Graph\n\
    - `rgt status`: see all tracked nodes and staleness state\n\
    - `rgt query <node_id>`: trace provenance lineage for a value\n\
    - `rgt graph`: export the dependency graph as text, mermaid, DOT, or Turtle (`--format ttl`)\n\
    - `rgt gc [--vacuum]`: remove obsolete (stale, dependent-free) nodes\n\
    - `rgt doctor`: diagnose hook installation and capture health (0 = healthy/warnings, 1 = error)\n\
    \n\
    Run `rgt --help` for all available commands.\n";

/// Marker used to identify RGT-managed sections/files for idempotent rewrites.
pub const RGT_MARKER: &str = "## RGT Integration";

/// End marker delimiting RGT-owned blocks in text/rules files. `rgt init --force`
/// replaces only the bytes between `RGT_MARKER` and this marker, so user content
/// below the block is preserved (findings §2.4).
pub const RGT_END_MARKER: &str = "<!-- /RGT Integration -->";

/// `RGT_END_MARKER` on its own line, for appending to block constants at write
/// time.
pub const RGT_END_MARKER_LINE: &str = "\n<!-- /RGT Integration -->\n";

/// Instructions for reading values when automatic capture is unavailable.
/// Support varies by client and read path; an installed hook or text file is
/// not evidence that a successful result reached RGT.
pub const NON_TEXT_SOURCE_INSTRUCTION: &str = "\n### Recording Values When Automatic Capture Is Unavailable\n\
    RGT automatically captures values only when a supported client delivers a successful completed read with full source content, and the bytes and source lines match the current file. See the compatibility support matrix for each client's verified read paths. A configured hook or plain-text file alone does not prove automatic capture.\n\
    For PDF, Excel, images, scanned documents, or any read path without verified full-content capture, report the extracted values explicitly:\n\
    - Extract the numeric values and dates from what you just read.\n\
    - Pipe them to RGT in plain text form: `echo \"Amount: 1234.56\" | rgt record --stdin`\n\
    - (Alternative: write your extraction to an intermediate `.txt`/`.md` file, then run `rgt record <file>` if automatic capture is not verified for your client.)\n\
    Use `rgt record <file>` whenever the support matrix does not list your successful read path as verified automatic capture.\n";

/// Wraps a rules block so it ends with the non-text-source instruction followed
/// by the end marker (the instruction sits inside RGT's delimited block).
pub fn with_instruction(rules: &str) -> String {
    format!(
        "{}{}{}",
        rules, NON_TEXT_SOURCE_INSTRUCTION, RGT_END_MARKER_LINE
    )
}
