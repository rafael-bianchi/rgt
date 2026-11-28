//! Agent hook installer and registry.
//!
//! Registers the full 13-agent RTK-parity set (Claude Code, Cursor, Codex CLI,
//! Windsurf, Copilot, Gemini, Mistral Vibe, OpenCode, Pi, Hermes, Cline/Roo
//! Code, Antigravity, Kilo) with canonical names, aliases, and integration
//! tiers, writes each agent's native hook config/plugin/rules artifact at
//! `rgt init` time, and auto-detects installed agents for one-command setup.
//!
//! Every writer here preserves existing user configuration (spec FR-001/FR-002):
//! JSON/JSONC configs are merged via [`crate::hooks::editor`]'s byte-for-byte
//! splice, TOML configs via `toml_edit`, and text/rules blocks are replaced only
//! between paired markers. Unparsable or unmergeable files are reported loudly
//! (FR-003/FR-009) and per-agent failures never abort the other agents
//! (FR-008).

use crate::hooks::editor::{self, ConfigEditError};
use crate::hooks::glue;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::json;
use std::fs;
use std::path::{Path, PathBuf};

#[allow(dead_code)]
pub struct DetectedTool {
    pub name: String,
    pub config_path: PathBuf,
    pub is_configured: bool,
}

/// Integration tier for a supported agent (see `data-model.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    /// Agent invokes `rgt hook --agent` directly via its native hook API.
    Hook,
    /// Thin TS/Python glue plugin written by the installer.
    Plugin,
    /// Prompt-level rules/instruction file, no programmatic hook.
    Rules,
}

/// Static registry entry for one supported agent.
pub struct AgentDef {
    pub canonical: &'static str,
    pub aliases: &'static [&'static str],
    /// Integration tier (metadata; writers implement tier behavior directly).
    #[allow(dead_code)]
    pub tier: Tier,
}

/// The 13-agent registry (full RTK parity): canonical name, accepted aliases,
/// and integration tier. Alias resolution happens via [`resolve_agent_name`].
pub const AGENTS: &[AgentDef] = &[
    AgentDef {
        canonical: "claude-code",
        aliases: &["claude"],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "cursor",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "codex",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "windsurf",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "copilot",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "gemini",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "vibe",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "opencode",
        aliases: &[],
        tier: Tier::Plugin,
    },
    AgentDef {
        canonical: "pi",
        aliases: &[],
        tier: Tier::Plugin,
    },
    AgentDef {
        canonical: "hermes",
        aliases: &[],
        tier: Tier::Plugin,
    },
    AgentDef {
        canonical: "cline",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "roo-code",
        aliases: &["roo"],
        tier: Tier::Rules,
    },
    AgentDef {
        canonical: "antigravity",
        aliases: &[],
        tier: Tier::Hook,
    },
    AgentDef {
        canonical: "kilocode",
        aliases: &["kilo"],
        tier: Tier::Rules,
    },
];

/// Resolves an `--agent` spelling (canonical or alias) to its canonical name.
/// Returns `None` for unknown names (FR-001: rejected by the CLI with exit 2).
pub fn resolve_agent_name(name: &str) -> Option<String> {
    for def in AGENTS {
        if def.canonical == name || def.aliases.contains(&name) {
            return Some(def.canonical.to_string());
        }
    }
    None
}

/// Whether an already-canonical agent has an event-capable hook or plugin
/// integration and can therefore be attached to a captured value.
pub fn is_capture_capable_agent(name: &str) -> bool {
    AGENTS.iter().any(|agent| {
        agent.canonical == name
            && matches!(agent.tier, Tier::Hook | Tier::Plugin)
            && !client_surfaces_for_agent(name).is_empty()
    })
}

/// Resolves a canonical installer identity through the shared surface table.
/// Split hosts remain separate (Copilot Chat/CLI and Cline/Roo).
pub fn client_surfaces_for_agent(
    name: &str,
) -> Vec<&'static crate::hooks::registration::ClientSurface> {
    if !AGENTS.iter().any(|agent| agent.canonical == name) {
        return Vec::new();
    }
    crate::hooks::registration::resolve_client_surfaces(name)
}

/// Whether `name` is an accepted `--agent` spelling.
/// All accepted `--agent` spellings (13 canonical + 3 aliases) for error
/// messages and documentation parity (SC-005).
pub fn valid_agent_names() -> Vec<&'static str> {
    crate::hooks::paths::ALL_AGENT_NAMES.to_vec()
}

/// Result of configuring a single agent's artifacts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WriteKind {
    Configured,
    Migrated,
    AlreadyCurrent,
}

#[derive(Debug)]
struct WriteOutcome {
    kind: WriteKind,
    artifact: PathBuf,
    backups: Vec<PathBuf>,
}

impl WriteOutcome {
    fn configured(artifact: &Path, backup: Option<PathBuf>) -> Self {
        Self {
            kind: WriteKind::Configured,
            artifact: artifact.to_path_buf(),
            backups: backup.into_iter().collect(),
        }
    }

    fn migrated(artifact: &Path, backup: Option<PathBuf>) -> Self {
        Self {
            kind: WriteKind::Migrated,
            artifact: artifact.to_path_buf(),
            backups: backup.into_iter().collect(),
        }
    }

    fn already_current(artifact: &Path) -> Self {
        Self {
            kind: WriteKind::AlreadyCurrent,
            artifact: artifact.to_path_buf(),
            backups: Vec::new(),
        }
    }

    fn combine(primary: &Path, outcomes: impl IntoIterator<Item = Self>) -> Self {
        let outcomes: Vec<Self> = outcomes.into_iter().collect();
        let kind = if outcomes
            .iter()
            .any(|outcome| outcome.kind == WriteKind::Migrated)
        {
            WriteKind::Migrated
        } else if outcomes
            .iter()
            .any(|outcome| outcome.kind == WriteKind::Configured)
        {
            WriteKind::Configured
        } else {
            WriteKind::AlreadyCurrent
        };
        let backups = outcomes
            .into_iter()
            .flat_map(|outcome| outcome.backups)
            .collect();
        Self {
            kind,
            artifact: primary.to_path_buf(),
            backups,
        }
    }
}

/// Per-agent outcome of an `rgt init` run (FR-008).
#[derive(Debug)]
pub enum AgentOutcome {
    Configured {
        agent: String,
        artifact: PathBuf,
        backups: Vec<PathBuf>,
    },
    Migrated {
        agent: String,
        artifact: PathBuf,
        backups: Vec<PathBuf>,
    },
    AlreadyCurrent {
        agent: String,
        artifact: PathBuf,
    },
    Conflict {
        agent: String,
        artifact: Option<PathBuf>,
        backup: Option<PathBuf>,
        reason: String,
    },
    Failed {
        agent: String,
        artifact: Option<PathBuf>,
        backup: Option<PathBuf>,
        reason: String,
    },
}

/// Full per-agent report of an `rgt init` run.
#[derive(Debug, Default)]
pub struct InstallReport {
    pub outcomes: Vec<AgentOutcome>,
}

impl InstallReport {
    pub fn is_empty(&self) -> bool {
        self.outcomes.is_empty()
    }
}

/// Detects installed AI coding tools and configures their hooks. Supports the
/// full 13-agent RTK set, global installs, `--force` overwrite, and per-agent
/// targeting. Without `--agent`, only agents whose detection trigger is present
/// are configured (US2).
///
/// Failures are collected per agent (never short-circuited) so a single
/// malformed config never prevents healthy agents from being configured
/// (FR-008).
pub fn detect_and_configure_hooks(
    global: bool,
    force: bool,
    agent: Option<&str>,
) -> Result<InstallReport, ConfigEditError> {
    let home = dirs::home_dir().ok_or_else(|| ConfigEditError::msg("Home directory not found"))?;
    detect_and_configure_hooks_in_home(&home, global, force, agent)
}

/// Same as [`detect_and_configure_hooks`], but resolves the home directory from an
/// explicit path. Exposed for testability so tests can isolate global hook configs
/// to a temp directory on any platform (the `dirs` crate resolves home via the
/// Windows Shell API, which ignores environment variables).
pub fn detect_and_configure_hooks_in_home(
    home: &Path,
    global: bool,
    force: bool,
    agent: Option<&str>,
) -> Result<InstallReport, ConfigEditError> {
    let config_dir = dirs::config_dir().unwrap_or_else(|| home.join(".config"));
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rgt"));
    configure(home, &config_dir, global, force, agent, &exe)
}

/// Same as [`detect_and_configure_hooks_in_home`], with an explicit config
/// directory override (for cross-platform path tests of VS Code/Copilot).
/// Test-support only; the binary resolves both directories from `dirs`.
#[allow(dead_code)]
pub fn detect_and_configure_hooks_with_config(
    home: &Path,
    config_dir: &Path,
    global: bool,
    force: bool,
    agent: Option<&str>,
) -> Result<InstallReport, ConfigEditError> {
    // FR-003: subprocess hooks reference the CLI by absolute path so capture
    // does not depend on PATH resolution at hook-invocation time. `current_exe`
    // effectively never fails; fall back to the bare name only as a last resort.
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rgt"));
    detect_and_configure_hooks_with_config_and_exe(home, config_dir, global, force, agent, &exe)
}

/// Same as [`detect_and_configure_hooks_with_config`], but with an explicit
/// CLI executable path injected (deterministic tests inject a fixed path).
pub fn detect_and_configure_hooks_with_config_and_exe(
    home: &Path,
    config_dir: &Path,
    global: bool,
    force: bool,
    agent: Option<&str>,
    exe: &Path,
) -> Result<InstallReport, ConfigEditError> {
    configure(home, config_dir, global, force, agent, exe)
}

/// Quotes a path for the POSIX command shell, including spaces, quotes, and
/// expansion metacharacters. NUL is not representable in a filesystem path.
fn posix_shell_quote(path: &Path) -> String {
    let path = path.to_string_lossy();
    format!("'{}'", path.replace('\'', "'\\''"))
}

/// Builds a fail-open direct hook command. The small host-shell fallback keeps
/// a missing or moved RGT binary from changing the agent's completed action.
fn direct_hook_command(rgt_path: &Path, event: &str, agent: &str) -> String {
    #[cfg(windows)]
    {
        direct_hook_command_for_platform(rgt_path, event, agent, true)
    }
    #[cfg(not(windows))]
    {
        direct_hook_command_for_platform(rgt_path, event, agent, false)
    }
}

/// Platform-specific command wrapper used by native command-hook hosts. Public
/// for deterministic cross-platform contract checks that do not require a
/// second operating system runner.
pub fn direct_hook_command_for_platform(
    rgt_path: &Path,
    event: &str,
    agent: &str,
    windows: bool,
) -> String {
    if windows {
        windows_powershell_hook_command(rgt_path, event, agent)
    } else {
        posix_direct_hook_command(rgt_path, event, agent)
    }
}

/// Runs a direct hook under a shell watchdog and buffers its response so a
/// timeout cannot leak a partial host response. The RGT CLI also enforces its
/// own event deadline; this outer bound covers a stalled child process.
fn posix_direct_hook_command(rgt_path: &Path, event: &str, agent: &str) -> String {
    format!(
        "( _rgt_tmp=$(mktemp -d \"${{TMPDIR:-/tmp}}/rgt-hook.XXXXXX\") || exit 0; if true 2>/dev/null 3<&0; then exec 3<&0; else exec 3</dev/null; fi; trap 'rm -rf \"$_rgt_tmp\"' 0; {} hook {} --agent {} --rgt-managed >\"$_rgt_tmp/stdout\" 2>/dev/null <&3 3<&- & _rgt_pid=$!; exec 3<&-; ( trap 'kill \"$_rgt_timer\" 2>/dev/null || true; exit 0' 0 2 15; sleep 0.8 & _rgt_timer=$!; wait \"$_rgt_timer\"; if kill -0 \"$_rgt_pid\" 2>/dev/null; then : >\"$_rgt_tmp/timed-out\"; kill -KILL \"$_rgt_pid\" 2>/dev/null || true; fi ) </dev/null >/dev/null 2>&1 & _rgt_watchdog=$!; wait \"$_rgt_pid\" 2>/dev/null || true; kill \"$_rgt_watchdog\" 2>/dev/null || true; wait \"$_rgt_watchdog\" 2>/dev/null || true; if [ ! -f \"$_rgt_tmp/timed-out\" ]; then cat \"$_rgt_tmp/stdout\"; fi ) 2>/dev/null || true",
        posix_shell_quote(rgt_path),
        event,
        agent
    )
}

/// Uses PowerShell's encoded-command mode and ProcessStartInfo so Windows
/// paths never pass through cmd.exe expansion or quote parsing. Both stdin and
/// child output are handled asynchronously; only a completed response is
/// forwarded, and the child is killed at the remaining 800 ms deadline.
fn windows_powershell_hook_command(rgt_path: &Path, event: &str, agent: &str) -> String {
    let executable = powershell_single_quote(&rgt_path.to_string_lossy());
    let arguments = powershell_single_quote(&format!("hook {event} --agent {agent} --rgt-managed"));
    let script = format!(
        "$ErrorActionPreference='SilentlyContinue'; $clock=[System.Diagnostics.Stopwatch]::StartNew(); $p=$null; $cts=$null; $started=$false; try {{ $p=New-Object System.Diagnostics.Process; $p.StartInfo=New-Object System.Diagnostics.ProcessStartInfo; $p.StartInfo.FileName={executable}; $p.StartInfo.Arguments={arguments}; $p.StartInfo.UseShellExecute=$false; $p.StartInfo.CreateNoWindow=$true; $p.StartInfo.RedirectStandardInput=$true; $p.StartInfo.RedirectStandardOutput=$true; $p.StartInfo.RedirectStandardError=$true; $started=$p.Start(); if ($started) {{ $cts=New-Object System.Threading.CancellationTokenSource; $stdoutTask=$p.StandardOutput.ReadToEndAsync(); $stderrTask=$p.StandardError.ReadToEndAsync(); $stdinTask=[Console]::OpenStandardInput().CopyToAsync($p.StandardInput.BaseStream,81920,$cts.Token); while (-not $p.HasExited -and -not $stdinTask.IsCompleted -and $clock.ElapsedMilliseconds -lt 800) {{ $remaining=[Math]::Max(0,800-[int]$clock.ElapsedMilliseconds); if ($remaining -gt 0) {{ $p.WaitForExit([int][Math]::Min(10,$remaining)) | Out-Null }} }}; if ($stdinTask.IsCompleted) {{ $p.StandardInput.Close() }}; $remaining=[Math]::Max(0,800-[int]$clock.ElapsedMilliseconds); if (-not $p.HasExited -and $remaining -gt 0) {{ $p.WaitForExit([int]$remaining) | Out-Null }}; if (-not $p.HasExited) {{ try {{ $p.Kill() }} catch {{ }}; $p.WaitForExit(50) | Out-Null }}; $remaining=[Math]::Max(0,800-[int]$clock.ElapsedMilliseconds); if ($p.HasExited -and $remaining -gt 0 -and $stdoutTask.Wait([int]$remaining)) {{ $remaining=[Math]::Max(0,800-[int]$clock.ElapsedMilliseconds); if ($remaining -gt 0 -and $stderrTask.Wait([int]$remaining) -and $clock.ElapsedMilliseconds -lt 800) {{ [Console]::Out.Write($stdoutTask.Result) }} }}; $cts.Cancel(); $p.StandardInput.Close() }} }} catch {{ }} finally {{ if ($cts) {{ $cts.Cancel() }}; if ($started -and $p -and -not $p.HasExited) {{ try {{ $p.Kill() }} catch {{ }}; $p.WaitForExit(50) | Out-Null }} }}; exit 0"
    );
    let encoded = script
        .encode_utf16()
        .flat_map(u16::to_le_bytes)
        .collect::<Vec<_>>();
    format!(
        "powershell.exe -NoLogo -NoProfile -NonInteractive -EncodedCommand {}",
        BASE64.encode(encoded)
    )
}

fn powershell_single_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "''"))
}

fn configure(
    home: &Path,
    config_dir: &Path,
    global: bool,
    force: bool,
    agent: Option<&str>,
    rgt_path: &Path,
) -> Result<InstallReport, ConfigEditError> {
    let mut outcomes = Vec::new();

    // Resolve the targeted canonical agent. Unknown names configure nothing;
    // the CLI layer enforces FR-001 (exit code 2 + valid-name list).
    let target = match agent {
        None => None,
        Some(name) => resolve_agent_name(name),
    };
    if agent.is_some() && target.is_none() {
        return Ok(InstallReport { outcomes });
    }

    // Without `--agent`, configure only agents detected as installed (US2).
    let targets: Vec<String> = match &target {
        Some(canonical) => vec![canonical.clone()],
        None => detect_installed_agents(home, config_dir),
    };
    let wants = |name: &str| targets.iter().any(|t| t == name);

    macro_rules! configure_agent {
        ($agent:expr, $writer:expr) => {
            if wants($agent) {
                match $writer {
                    Ok(WriteOutcome {
                        kind: WriteKind::Configured,
                        artifact,
                        backups,
                    }) => outcomes.push(AgentOutcome::Configured {
                        agent: $agent.to_string(),
                        artifact,
                        backups,
                    }),
                    Ok(WriteOutcome {
                        kind: WriteKind::Migrated,
                        artifact,
                        backups,
                    }) => outcomes.push(AgentOutcome::Migrated {
                        agent: $agent.to_string(),
                        artifact,
                        backups,
                    }),
                    Ok(WriteOutcome {
                        kind: WriteKind::AlreadyCurrent,
                        artifact,
                        ..
                    }) => outcomes.push(AgentOutcome::AlreadyCurrent {
                        agent: $agent.to_string(),
                        artifact,
                    }),
                    Err(e) if is_ownership_conflict(&e) => outcomes.push(AgentOutcome::Conflict {
                        agent: $agent.to_string(),
                        artifact: e.path.as_deref().map(PathBuf::from),
                        backup: e.backup_path.as_deref().map(PathBuf::from),
                        reason: e.to_string(),
                    }),
                    Err(e) => outcomes.push(AgentOutcome::Failed {
                        agent: $agent.to_string(),
                        artifact: e.path.as_deref().map(PathBuf::from),
                        backup: e.backup_path.as_deref().map(PathBuf::from),
                        reason: e.to_string(),
                    }),
                }
            }
        };
    }

    configure_agent!(
        "claude-code",
        write_claude_code(home, global, force, rgt_path)
    );
    configure_agent!("cursor", write_cursor(home, global, force, rgt_path));
    configure_agent!("codex", write_codex(home, global, force, rgt_path));
    configure_agent!("windsurf", write_windsurf(home, global, force, rgt_path));
    configure_agent!(
        "copilot",
        write_copilot(home, config_dir, global, force, rgt_path)
    );
    configure_agent!("gemini", write_gemini(home, global, force, rgt_path));
    configure_agent!("vibe", write_vibe(home, global, force, rgt_path));
    configure_agent!("opencode", write_opencode(home, global, force, rgt_path));
    configure_agent!("pi", write_pi(home, global, force, rgt_path));
    configure_agent!("hermes", write_hermes(home, global, force, rgt_path));
    configure_agent!("cline", write_cline(home, global, force, rgt_path));
    configure_agent!("roo-code", write_roo(home, global, force));
    configure_agent!(
        "antigravity",
        write_antigravity(home, global, force, rgt_path)
    );
    configure_agent!("kilocode", write_kilocode(home, global, force));

    Ok(InstallReport { outcomes })
}

// ---------------------------------------------------------------------------
// Shared edit helpers (preservation guarantees live in `editor`)
// ---------------------------------------------------------------------------

/// Attaches `path` to a [`ConfigEditError`] produced by a text-level editor, so
/// user-facing failure reasons always name the offending file (FR-009).
fn with_path(path: &Path, mut e: ConfigEditError) -> ConfigEditError {
    if e.path.is_none() {
        e.path = Some(path.display().to_string());
    }
    e
}

/// Ensures the RGT `desired` structure is present in the JSONC config at `path`,
/// merging byte-for-byte and preserving all non-RGT content (FR-001/FR-002).
fn ensure_json_hooks(
    path: &Path,
    desired: &serde_json::Value,
    force: bool,
) -> Result<WriteOutcome, ConfigEditError> {
    let text = editor::read_config(path)?;
    if text.trim().is_empty() {
        let content = serde_json::to_string_pretty(desired).map_err(|e| {
            with_path(
                path,
                ConfigEditError::msg(format!("failed to serialize config: {e}")),
            )
        })?;
        editor::write_config(path, &content)?;
        return Ok(WriteOutcome::configured(path, None));
    }
    let has_rgt_entry = editor::jsonc_hook_commands(&text)
        .map_err(|error| with_path(path, error))?
        .iter()
        .any(|command| editor::is_rgt_command(command));
    let (edited, changed) = editor::jsonc_merge_hook_entries_with_force(&text, desired, force)
        .map_err(|e| with_path(path, e))?;
    if !changed && !force {
        return Ok(WriteOutcome::already_current(path));
    }
    let backup = existing_backup_path(path);
    editor::write_config_with_backup(path, &edited)?;
    Ok(if has_rgt_entry {
        WriteOutcome::migrated(path, backup)
    } else {
        WriteOutcome::configured(path, backup)
    })
}

/// Runs a TOML edit closure against the config at `path`, writing with a backup
/// when anything changed (FR-004).
fn ensure_toml<F>(path: &Path, force: bool, edit: F) -> Result<WriteOutcome, ConfigEditError>
where
    F: FnOnce(&str) -> Result<(String, bool), ConfigEditError>,
{
    let text = editor::read_config(path)?;
    let had_rgt_command = text.contains("rgt hook");
    let (edited, changed) = edit(&text).map_err(|e| with_path(path, e))?;
    if !changed && !force {
        return Ok(WriteOutcome::already_current(path));
    }
    let backup = existing_backup_path(path);
    editor::write_config_with_backup(path, &edited)?;
    Ok(if had_rgt_command {
        WriteOutcome::migrated(path, backup)
    } else {
        WriteOutcome::configured(path, backup)
    })
}

/// Ensures an RGT-marked text block in `path` using paired markers. Without
/// `--force`, an existing marker is a no-op (FR-005); with `--force` the block
/// is replaced in place, preserving content above and below it (FR-006). Legacy
/// blocks (marker without end marker) are a hard error (FR-006).
fn ensure_text_block(
    path: &Path,
    open_marker: &str,
    end_marker: &str,
    block: &str,
    force: bool,
) -> Result<WriteOutcome, ConfigEditError> {
    let text = editor::read_config(path)?;
    let had_rgt_block = text
        .lines()
        .any(|line| line.trim_start().starts_with(open_marker));
    let (edited, changed) = editor::text_replace_block(&text, open_marker, end_marker, block)
        .map_err(|e| with_path(path, e))?;
    if !changed && !force {
        return Ok(WriteOutcome::already_current(path));
    }
    let backup = existing_backup_path(path);
    editor::write_config_with_backup(path, &edited)?;
    Ok(if had_rgt_block {
        WriteOutcome::migrated(path, backup)
    } else {
        WriteOutcome::configured(path, backup)
    })
}

fn ensure_yaml_enabled(
    path: &Path,
    section: &str,
    key: &str,
    value: &str,
    force: bool,
) -> Result<WriteOutcome, ConfigEditError> {
    let text = editor::read_config(path)?;
    let had_value = editor::yaml_read_list_values(&text, section, key)
        .map_err(|e| with_path(path, e))?
        .is_some_and(|vals| vals.iter().any(|v| v == value));
    let (edited, changed) = editor::yaml_ensure_list_value(&text, section, key, value)
        .map_err(|e| with_path(path, e))?;
    if !changed && !force {
        return Ok(WriteOutcome::already_current(path));
    }
    let backup = existing_backup_path(path);
    editor::write_config_with_backup(path, &edited)?;
    Ok(if had_value {
        WriteOutcome::migrated(path, backup)
    } else {
        WriteOutcome::configured(path, backup)
    })
}

fn existing_backup_path(path: &Path) -> Option<PathBuf> {
    path.exists()
        .then(|| PathBuf::from(format!("{}.rgt.bak", path.display())))
}

/// Backs up and removes a standalone legacy RGT-owned file, returning its backup path.
fn remove_legacy_file_with_backup(path: &Path) -> Result<Option<PathBuf>, ConfigEditError> {
    if !path.exists() {
        return Ok(None);
    }
    let backup = editor::backup_before_write(path).map_err(|e| {
        with_path(
            path,
            ConfigEditError::msg(format!("failed to back up legacy artifact: {e}")),
        )
    })?;
    fs::remove_file(path).map_err(|e| {
        with_path(
            path,
            ConfigEditError::msg(format!("failed to remove legacy artifact: {e}")),
        )
    })?;
    Ok(backup)
}

/// Strips clearly RGT-owned obsolete hook entries at `hook_path` from a JSONC
/// config file (backing it up first). Deletes the file if stripping leaves it
/// effectively empty.
fn strip_jsonc_legacy_hook_path(
    path: &Path,
    hook_path: &[&str],
) -> Result<(bool, Option<PathBuf>), ConfigEditError> {
    if !path.exists() {
        return Ok((false, None));
    }
    let text = editor::read_config(path)?;
    let (edited, changed, empty) =
        editor::jsonc_remove_rgt_hook_entries(&text, hook_path).map_err(|e| with_path(path, e))?;
    if !changed {
        return Ok((false, None));
    }
    let backup = existing_backup_path(path);
    if empty {
        let backup = remove_legacy_file_with_backup(path)?;
        return Ok((true, backup));
    }
    editor::write_config_with_backup(path, &edited)?;
    Ok((true, backup))
}

/// Strips clearly RGT-owned legacy TOML entries using `stripper`, backing up
/// first and deleting the file if it becomes effectively empty.
fn strip_toml_legacy_with_backup<F>(
    path: &Path,
    stripper: F,
) -> Result<(bool, Option<PathBuf>), ConfigEditError>
where
    F: FnOnce(&str) -> Result<(String, bool, bool), ConfigEditError>,
{
    if !path.exists() {
        return Ok((false, None));
    }
    let text = editor::read_config(path)?;
    let (edited, changed, empty) = stripper(&text).map_err(|e| with_path(path, e))?;
    if !changed {
        return Ok((false, None));
    }
    if empty {
        let backup = remove_legacy_file_with_backup(path)?;
        return Ok((true, backup));
    }
    let backup = existing_backup_path(path);
    editor::write_config_with_backup(path, &edited)?;
    Ok((true, backup))
}

fn is_ownership_conflict(error: &ConfigEditError) -> bool {
    let reason = error.reason.to_ascii_lowercase();
    [
        "ownership is ambiguous",
        "mixed rgt",
        "interleaved with other",
        "conflicting user value",
    ]
    .iter()
    .any(|marker| reason.contains(marker))
}

// ---------------------------------------------------------------------------
// Existing integrations
// ---------------------------------------------------------------------------

fn write_claude_code(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let claude_dir = if global {
        home.join(".claude")
    } else {
        PathBuf::from(".claude")
    };
    let settings_file = claude_dir.join("settings.json");

    // FR-003: absolute CLI path. FR-004: PostToolUse only with matcher
    // scoped to Read|Bash (eliminating wasted PreToolUse and Edit/Write spawns).
    let desired = json!({
        "hooks": {
            "PostToolUse": [ { "matcher": "Read|Bash", "hooks": [{ "type": "command", "command": direct_hook_command(rgt_path, "post", "claude-code") }] } ],
        }
    });
    let outcome = ensure_json_hooks(&settings_file, &desired, force)?;
    let (pre_stripped, pre_backup) =
        strip_jsonc_legacy_hook_path(&settings_file, &["hooks", "PreToolUse"])?;

    // FR-003: write a CLAUDE.md instructions block so Claude Code agents get
    // the non-text-source reporting guidance (project CLAUDE.md, or
    // ~/.claude/CLAUDE.md with --global). Idempotent + content-preserving via
    // the paired-marker helper.
    let claude_md = if global {
        home.join(".claude").join("CLAUDE.md")
    } else {
        PathBuf::from("CLAUDE.md")
    };
    let claude_block = glue::with_instruction(glue::RGT_MARKER);
    let instructions = ensure_text_block(
        &claude_md,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &claude_block,
        force,
    )?;

    let migrated_pre = (pre_stripped && outcome.backups.is_empty())
        .then(|| WriteOutcome::migrated(&settings_file, pre_backup));
    let mut outcomes = vec![outcome, instructions];
    if let Some(m) = migrated_pre {
        outcomes.push(m);
    }

    if outcomes.iter().any(|o| o.kind != WriteKind::AlreadyCurrent) {
        // The legacy hooks.json artifact is superseded by settings.json hooks.
        let old_hooks_file = claude_dir.join("hooks.json");
        if old_hooks_file.exists()
            && editor::read_config(&old_hooks_file)
                .map(|c| c.contains("rgt"))
                .unwrap_or(false)
        {
            let _ = editor::backup_before_write(&old_hooks_file);
            let _ = fs::remove_file(&old_hooks_file);
        }
    }
    Ok(WriteOutcome::combine(&settings_file, outcomes))
}

fn write_cursor(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let cursor_dir = if global {
        home.join(".cursor")
    } else {
        PathBuf::from(".cursor")
    };
    let cursor_hooks_file = cursor_dir.join("hooks.json");

    let desired = json!({
        "version": 1,
        "hooks": {
            "postToolUse": [ { "command": direct_hook_command(rgt_path, "post", "cursor"), "matcher": "Shell|Read" } ],
        }
    });
    // Rules location depends on scope.
    // A dedicated filename avoids editing other Cursor rules.
    let rules_file = crate::hooks::paths::cursor_guidance_path(home, global);
    let existing = editor::read_config(&rules_file)?;
    if !existing.is_empty()
        && (!existing.contains(glue::RGT_MARKER) || !existing.contains(glue::RGT_END_MARKER))
    {
        return Err(ConfigEditError::new(
            Some(rules_file.display().to_string()),
            "rule ownership is ambiguous; move or rename the existing file before initializing RGT",
        ));
    }
    // Validate and repair the dedicated RGT rule before writing the hook. A
    // malformed frontmatter is an ownership conflict, not a usable rule.
    let repaired = if existing.is_empty() {
        None
    } else {
        Some(repair_cursor_frontmatter(&existing, &rules_file)?)
    };
    let hooks = ensure_json_hooks(&cursor_hooks_file, &desired, force)?;
    let (pre_stripped, pre_backup) =
        strip_jsonc_legacy_hook_path(&cursor_hooks_file, &["hooks", "preToolUse"])?;
    let guidance = if existing.is_empty() {
        editor::write_config(
            &rules_file,
            &format!(
                "---\ndescription: Record numeric and date provenance with RGT\nalwaysApply: true\n---\n{}",
                glue::with_instruction(&codex_section())
            ),
        )?;
        WriteOutcome::configured(&rules_file, None)
    } else {
        let (edited, body_changed) = editor::text_replace_block(
            repaired.as_deref().unwrap_or(&existing),
            glue::RGT_MARKER,
            glue::RGT_END_MARKER,
            &glue::with_instruction(&codex_section()),
        )
        .map_err(|error| with_path(&rules_file, error))?;
        if edited == existing && !body_changed && !force {
            WriteOutcome::already_current(&rules_file)
        } else {
            let backup = existing_backup_path(&rules_file);
            editor::write_config_with_backup(&rules_file, &edited)?;
            WriteOutcome::migrated(&rules_file, backup)
        }
    };
    let mut outcomes = vec![hooks, guidance];
    if pre_stripped && outcomes[0].backups.is_empty() {
        outcomes.push(WriteOutcome::migrated(&cursor_hooks_file, pre_backup));
    }
    Ok(WriteOutcome::combine(&cursor_hooks_file, outcomes))
}

fn repair_cursor_frontmatter(text: &str, path: &Path) -> Result<String, ConfigEditError> {
    let conflict = || {
        ConfigEditError::new(
            Some(path.display().to_string()),
            "rule ownership is ambiguous: RGT rule frontmatter is malformed; restore valid --- delimiters and alwaysApply: true",
        )
    };
    let newline = if text.starts_with("---\r\n") {
        "\r\n"
    } else if text.starts_with("---\n") {
        "\n"
    } else {
        return Err(conflict());
    };
    let opener = format!("---{newline}");
    let rest = text.strip_prefix(opener.as_str()).ok_or_else(conflict)?;
    let delimiter = format!("{newline}---");
    let (header, body) = rest.split_once(delimiter.as_str()).ok_or_else(conflict)?;
    if !body.is_empty() && !body.starts_with(newline) {
        return Err(conflict());
    }
    let mut header_lines: Vec<String> = header.split(newline).map(str::to_string).collect();
    let settings: Vec<_> = header_lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            line.split_once(':')
                .filter(|(key, _)| key.trim() == "alwaysApply")
                .map(|(_, value)| (index, value.trim().to_string()))
        })
        .collect();
    if settings.len() > 1 {
        return Err(conflict());
    }
    let updated_header = match settings.first() {
        Some((_, value)) if value == "true" => header.to_string(),
        Some((index, value)) if value == "false" => {
            header_lines[*index] = header_lines[*index].replacen("false", "true", 1);
            header_lines.join(newline)
        }
        None => format!("{header}{newline}alwaysApply: true"),
        _ => return Err(conflict()),
    };
    Ok(format!("---{newline}{updated_header}{newline}---{body}"))
}

fn codex_section() -> String {
    "\n## RGT Integration\n\nRGT tracks numeric and date provenance for AI coding agents.\n\n### Recording Values\nAfter reading a data file containing numbers or dates, record its values:\n- `rgt record <file>`: extracts and tracks numeric/date values from file content\n- `rgt record <file> --number-format <us|eu|auto>`: parse numbers with a specific locale (`.`/`,` separator convention); default is the project's persisted setting, then `auto`\n- Run `rgt status` to check what's tracked\n\n### Recording Derivations\nAfter computing a derived value from tracked root nodes:\n- `rgt derive --parents <id1>,<id2> --operation EXPRESSION --expression \"a - b\" --result <val>`\n- The derivation is verified before recording; wrong results are rejected (exit 1)\n- Temporal values: `rgt derive --parents <date1>,<date2> --operation DATE_DIFF [--unit days]`: elapsed gap (`date2 - date1`) as an exact Duration\n- `rgt derive --parents <duration1>,<duration2> --operation DURATION_SUM|DURATION_AVG [--unit minutes]`: typed Duration aggregate\n\n### Inspecting the Graph\n- `rgt status`: see all tracked nodes and staleness state\n- `rgt query <node_id>`: trace provenance lineage for a value\n- `rgt graph`: export the dependency graph as text, mermaid, DOT, or Turtle (`--format ttl`)\n- `rgt gc [--vacuum]`: remove obsolete (stale, dependent-free) nodes\n- `rgt doctor`: diagnose hook installation and capture health (0 = healthy/warnings, 1 = error)\n\nRun `rgt --help` for all available commands.\n"
        .to_string()
}

fn write_codex(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let hooks_file = crate::hooks::paths::codex_hooks_json(home, global);
    let desired_hooks = json!({
        "hooks": {
            "PostToolUse": [{
                "matcher": ".*",
                "hooks": [{
                    "type": "command",
                    "command": direct_hook_command(rgt_path, "post", "codex")
                }]
            }]
        }
    });
    let hook_outcome = ensure_json_hooks(&hooks_file, &desired_hooks, force)?;

    let agents_file = crate::hooks::paths::codex_guidance_path(home, global);
    let block = glue::with_instruction(&codex_section());

    let text = editor::read_config(&agents_file)?;
    let instruction_outcome = if text.trim().is_empty() {
        let content = format!("# RGT Agents Instructions{}", block);
        editor::write_config(&agents_file, &content)?;
        WriteOutcome::configured(&agents_file, None)
    } else {
        ensure_text_block(
            &agents_file,
            glue::RGT_MARKER,
            glue::RGT_END_MARKER,
            &block,
            force,
        )?
    };
    Ok(WriteOutcome::combine(
        &hooks_file,
        [hook_outcome, instruction_outcome],
    ))
}

fn write_windsurf(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let hooks_file = if global {
        crate::hooks::paths::windsurf_user_hooks_json(home)
    } else {
        let preferred = crate::hooks::paths::windsurf_workspace_hooks_json();
        let legacy = crate::hooks::paths::windsurf_legacy_workspace_hooks_json();
        if preferred.exists() {
            let preferred_text = editor::read_config(&preferred)?;
            let preferred_has_hooks = editor::jsonc_has_active_hooks(&preferred_text)
                .map_err(|e| with_path(&preferred, e))?;
            if preferred_has_hooks || !legacy.exists() {
                preferred
            } else {
                legacy
            }
        } else if legacy.exists() {
            legacy
        } else {
            preferred
        }
    };
    let desired_hooks = json!({
        "hooks": {
            "post_read_code": [{
                "command": direct_hook_command(rgt_path, "post", "windsurf"),
                "show_output": false
            }]
        }
    });
    let hook_outcome = ensure_json_hooks(&hooks_file, &desired_hooks, force)?;

    let rules_file = crate::hooks::paths::windsurf_guidance_path(home, global);
    let base = "# RGT Integration\nRGT tracks numeric and date provenance for AI coding agents.\nAfter reading data files, record extracted values with `rgt record <file>` (add `--number-format <us|eu|auto>` when the file's `.`/`,` separators need a specific locale; the default is the project's persisted setting, then `auto`).\nAfter computing derived values, record them with `rgt derive --parents <ids> --operation EXPRESSION --expression \"a - b\" --result <val>`.\nDerivations are verified before recording; wrong results are rejected.\nFor dates use `--operation DATE_DIFF [--unit days]` (parents `<date1>,<date2>`); for durations use `--operation DURATION_SUM|DURATION_AVG`.\nUse `rgt status` to check provenance graph state, `rgt graph --format ttl` to export PROV-O Turtle, `rgt gc [--vacuum]` to remove obsolete (stale, dependent-free) nodes, and `rgt doctor` to diagnose hook installation and capture health.\nRun `rgt --help` for all available commands.\n";
    let rules_content = glue::with_instruction(base);
    let rules_outcome = ensure_text_block(
        &rules_file,
        "# RGT Integration",
        glue::RGT_END_MARKER,
        &rules_content,
        force,
    )?;
    Ok(WriteOutcome::combine(
        &hooks_file,
        [hook_outcome, rules_outcome],
    ))
}

// ---------------------------------------------------------------------------
// New integrations (US1): hook-tier agents
// ---------------------------------------------------------------------------

/// Copilot: VS Code Copilot Chat user settings `github.copilot.chat.hooks`
/// Copilot (VS Code Chat + CLI): dedicated `.github/hooks/rgt.json` (project)
/// or `~/.copilot/hooks/rgt.json` (global), strips legacy
/// `github.copilot.chat.hooks` from VS Code settings, and keeps companion
/// instructions files.
fn write_copilot(
    home: &Path,
    config_dir: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let hooks_file = if global {
        crate::hooks::paths::copilot_cli_hooks_json(home)
    } else {
        crate::hooks::paths::copilot_workspace_hooks_json()
    };

    if hooks_file.exists() {
        let existing = editor::read_config(&hooks_file)?;
        let compatible = editor::jsonc_copilot_rgt_json_compatible(&existing)
            .map_err(|e| with_path(&hooks_file, e))?;
        if !compatible {
            return Err(ConfigEditError::new(
                Some(hooks_file.display().to_string()),
                "ownership is ambiguous; existing rgt.json contains non-RGT or incompatible configuration — move or remove it before initializing RGT",
            ));
        }
    }

    let desired = json!({
        "version": 1,
        "hooks": {
            "postToolUse": [
                {
                    "type": "command",
                    "command": direct_hook_command(rgt_path, "post", "copilot"),
                    "timeout": 5
                }
            ]
        }
    });
    let hooks = ensure_json_hooks(&hooks_file, &desired, force)?;

    let legacy_settings = if global {
        crate::hooks::paths::copilot_user_settings(config_dir)
    } else {
        crate::hooks::paths::vscode_project_settings()
    };
    let mut legacy_backups = Vec::new();
    for event in ["PostToolUse", "postToolUse", "PreToolUse", "preToolUse"] {
        let (cleaned, backup) =
            strip_jsonc_legacy_hook_path(&legacy_settings, &["github.copilot.chat.hooks", event])?;
        if cleaned {
            legacy_backups.push(backup);
        }
    }

    let cli_rules_file =
        crate::hooks::paths::copilot_cli_config_dir(home, config_dir).join("AGENTS.md");
    let cli = ensure_text_block(
        &cli_rules_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(glue::COPILOT_CLI_RULES),
        force,
    )?;

    let mut outcomes = vec![hooks, cli];
    if let Some(first_backup) = legacy_backups.into_iter().next() {
        outcomes.push(WriteOutcome::migrated(&hooks_file, first_backup));
    }

    if !global {
        let chat_rules_file = crate::hooks::paths::copilot_project_guidance_path();
        let chat_rules = ensure_text_block(
            &chat_rules_file,
            glue::RGT_MARKER,
            glue::RGT_END_MARKER,
            &glue::with_instruction(&codex_section()),
            force,
        )?;
        outcomes.push(chat_rules);
    }

    Ok(WriteOutcome::combine(&hooks_file, outcomes))
}

/// Gemini CLI: nested `AfterTool` entry in `.gemini/settings.json` /
/// `~/.gemini/settings.json`, stripping any legacy RGT `.gemini/hooks.toml`
/// entry with `.rgt.bak`.
fn write_gemini(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let settings_file = if global {
        home.join(".gemini/settings.json")
    } else {
        PathBuf::from(".gemini/settings.json")
    };
    let hooks_file = crate::hooks::paths::gemini_hooks_toml(home, global);

    let desired = json!({
        "hooks": {
            "AfterTool": [{
                "matcher": "read_file|run_shell_command",
                "hooks": [{
                    "type": "command",
                    "command": direct_hook_command(rgt_path, "post", "gemini")
                }]
            }]
        }
    });
    let hooks = ensure_json_hooks(&settings_file, &desired, force)?;
    let (legacy_cleaned, legacy_backup) = strip_toml_legacy_with_backup(&hooks_file, |t| {
        editor::toml_remove_table_entry_for_agent(t, "PostToolUse", "command", "gemini")
    })?;

    let guidance_file = if global {
        home.join(".gemini/GEMINI.md")
    } else {
        PathBuf::from("GEMINI.md")
    };
    let guidance = ensure_text_block(
        &guidance_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(&codex_section()),
        force,
    )?;

    let mut outcomes = vec![hooks, guidance];
    if legacy_cleaned {
        outcomes.push(WriteOutcome::migrated(&settings_file, legacy_backup));
    }
    Ok(WriteOutcome::combine(&settings_file, outcomes))
}

/// Mistral Vibe: `[[hooks]]` (`type = "post_tool"`, `match = "read_file|bash"`)
/// in `.vibe/hooks.toml` / `~/.vibe/hooks.toml`, stripping legacy `pre_tool`
/// entries from `hooks.toml` and `config.toml`, plus loaded `AGENTS.md`.
fn write_vibe(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let config_file = if global {
        home.join(".vibe/config.toml")
    } else {
        PathBuf::from(".vibe/config.toml")
    };
    let hooks_file = crate::hooks::paths::vibe_hooks_toml(home, global);
    let (config_cleaned, config_backup) =
        strip_toml_legacy_with_backup(&config_file, editor::toml_remove_vibe_pre_tool)?;

    let cmd = direct_hook_command(rgt_path, "post", "vibe");
    let hooks = ensure_toml(&hooks_file, force, |t| {
        let (after_strip, stripped, _) = editor::toml_remove_vibe_pre_tool(t)?;
        let (after_add, added) = editor::toml_ensure_vibe_post_tool(&after_strip, &cmd)?;
        Ok((after_add, stripped || added))
    })?;

    let guidance_file = crate::hooks::paths::vibe_guidance_path(home, global);
    let guidance = ensure_text_block(
        &guidance_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(&codex_section()),
        force,
    )?;

    let mut outcomes = vec![hooks, guidance];
    if config_cleaned {
        outcomes.push(WriteOutcome::migrated(&hooks_file, config_backup));
    }
    Ok(WriteOutcome::combine(&hooks_file, outcomes))
}

// ---------------------------------------------------------------------------
// New integrations (US1): plugin-tier agents
// ---------------------------------------------------------------------------

/// Writes a standalone plugin file. Idempotent: skipped when present unless
/// `--force`.
fn write_plugin_file(
    path: &Path,
    content: &str,
    agent: &str,
    force: bool,
) -> Result<WriteOutcome, ConfigEditError> {
    if path.exists() {
        let existing = editor::read_config(path)?;
        if existing == content {
            if !force {
                return Ok(WriteOutcome::already_current(path));
            }
            let backup = existing_backup_path(path);
            editor::write_config_with_backup(path, content)?;
            return Ok(WriteOutcome::configured(path, backup));
        }
        if !is_rgt_owned_plugin(&existing, agent) {
            return Err(ConfigEditError::new(
                Some(path.display().to_string()),
                "plugin ownership is ambiguous; move or rename the existing file before initializing RGT",
            ));
        }
        let backup = existing_backup_path(path);
        editor::write_config_with_backup(path, content)?;
        return Ok(WriteOutcome::migrated(path, backup));
    }
    editor::write_config(path, content)?;
    Ok(WriteOutcome::configured(path, None))
}

fn is_rgt_owned_plugin(text: &str, agent: &str) -> bool {
    if text.contains("RGT-managed integration. rgt init may safely replace this file.") {
        return true;
    }
    match agent {
        "opencode" => {
            text.contains("plugin(\"rgt\"")
                && text.contains("\"--agent\", \"opencode\"")
                && text.contains("\"hook\", \"post\"")
        }
        "pi" => {
            (text.contains("export default function (pi)") || text.contains("name: \"rgt\""))
                && text.contains("\"--agent\", \"pi\"")
                && text.contains("\"hook\", \"post\"")
        }
        "hermes" => {
            (text.contains("def register(ctx):") || text.contains("def post_tool_call(args):"))
                && text.contains("\"hook\", \"post\", \"--agent\", \"hermes\"")
        }
        "hermes_yaml" => {
            text.contains("name: rgt")
                && (text.contains("provides_hooks:") || text.contains("entrypoint: plugin.py"))
        }
        _ => false,
    }
}

/// OpenCode: embedded `rgt.ts` TS plugin.
fn write_opencode(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let plugin_dir = if global {
        home.join(".config").join("opencode").join("plugins")
    } else {
        PathBuf::from(".opencode").join("plugins")
    };
    let plugin_file = plugin_dir.join("rgt.ts");
    let content = glue::opencode_plugin(&rgt_path.display().to_string());
    let legacy_file = PathBuf::from(".opencode/plugin/rgt.ts");
    let migrate_legacy = !global
        && legacy_file.exists()
        && is_rgt_owned_plugin(&editor::read_config(&legacy_file)?, "opencode");
    let outcome = write_plugin_file(&plugin_file, &content, "opencode", force)?;
    if !migrate_legacy {
        return Ok(outcome);
    }
    let backup = editor::backup_before_write(&legacy_file).map_err(|e| {
        ConfigEditError::new(
            Some(legacy_file.display().to_string()),
            format!("failed to back up obsolete OpenCode plugin: {e}"),
        )
    })?;
    fs::remove_file(&legacy_file).map_err(|e| {
        ConfigEditError::new(
            Some(legacy_file.display().to_string()),
            format!("failed to remove obsolete OpenCode plugin: {e}"),
        )
    })?;
    Ok(WriteOutcome::combine(
        &plugin_file,
        [outcome, WriteOutcome::migrated(&plugin_file, backup)],
    ))
}

/// Pi: embedded `rgt.ts` TS extension.
fn write_pi(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let ext_dir = if global {
        home.join(".pi").join("agent").join("extensions")
    } else {
        PathBuf::from(".pi").join("extensions")
    };
    let ext_file = ext_dir.join("rgt.ts");
    let content = glue::pi_extension(&rgt_path.display().to_string());
    let plugin = write_plugin_file(&ext_file, &content, "pi", force)?;
    let guidance_file = crate::hooks::paths::pi_guidance_path(home, global);
    let guidance = ensure_text_block(
        &guidance_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(&codex_section()),
        force,
    )?;
    Ok(WriteOutcome::combine(&ext_file, [plugin, guidance]))
}

/// Hermes: embedded `__init__.py` + `plugin.yaml` + `plugins.enabled` in
/// `config.yaml` (cleaning up legacy `plugin.py` and `config.toml` `"rgt"`).
fn write_hermes(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let base_dir = if global {
        home.join(".hermes")
    } else {
        PathBuf::from(".hermes")
    };
    let legacy_toml = base_dir.join("config.toml");
    let (toml_cleaned, toml_backup) = strip_toml_legacy_with_backup(&legacy_toml, |t| {
        editor::toml_remove_array_value(t, &["plugins", "enabled"], "rgt")
    })?;

    let plugin_dir = base_dir.join("plugins").join("rgt");
    let init_file = plugin_dir.join("__init__.py");
    let content = glue::hermes_plugin(&rgt_path.display().to_string());
    let written_plugin = write_plugin_file(&init_file, &content, "hermes", force)?;

    let yaml_file = plugin_dir.join("plugin.yaml");
    let written_yaml = write_plugin_file(
        &yaml_file,
        &glue::hermes_plugin_yaml(),
        "hermes_yaml",
        force,
    )?;

    let legacy_plugin_file = plugin_dir.join("plugin.py");
    let legacy_plugin_backup = if legacy_plugin_file.exists() {
        let legacy_text = editor::read_config(&legacy_plugin_file)?;
        if is_rgt_owned_plugin(&legacy_text, "hermes") {
            remove_legacy_file_with_backup(&legacy_plugin_file)?
        } else {
            None
        }
    } else {
        None
    };

    let config_yaml = base_dir.join("config.yaml");
    let config = ensure_yaml_enabled(&config_yaml, "plugins", "enabled", "rgt", force)?;

    let guidance_file = crate::hooks::paths::hermes_guidance_path(home, global);
    let guidance = ensure_text_block(
        &guidance_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(&codex_section()),
        force,
    )?;

    let mut outcomes = vec![written_plugin, written_yaml, config, guidance];
    if toml_cleaned {
        outcomes.push(WriteOutcome::migrated(&init_file, toml_backup));
    }
    if let Some(backup) = legacy_plugin_backup {
        outcomes.push(WriteOutcome::migrated(&init_file, Some(backup)));
    }
    Ok(WriteOutcome::combine(&init_file, outcomes))
}

// ---------------------------------------------------------------------------
// New integrations (US1): rules-tier agents
// ---------------------------------------------------------------------------

/// Cline: native cross-platform `PostToolUse` hook script (`PostToolUse` on
/// POSIX with mode `0o755`, `PostToolUse.ps1` on Windows) plus guidance at
/// `.clinerules/rgt.md` (project) or `~/.cline/rules/rgt.md` (global).
fn write_cline(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let mut outcomes = Vec::new();
    if !global {
        let legacy_rules = crate::hooks::paths::cline_legacy_project_guidance_path();
        if legacy_rules.exists() && !legacy_rules.is_dir() {
            let legacy_text = editor::read_config(&legacy_rules)?;
            if cline_legacy_file_is_rgt_only(&legacy_text, &legacy_rules)? {
                let backup = remove_legacy_file_with_backup(&legacy_rules)?;
                outcomes.push(WriteOutcome::migrated(&legacy_rules, backup));
            } else {
                return Err(ConfigEditError::new(
                    Some(legacy_rules.display().to_string()),
                    "ownership is ambiguous; .clinerules is a user-owned regular file that collides with the .clinerules/hooks directory — move it into .clinerules/ before initializing RGT",
                ));
            }
        }
    }

    let hook_path = crate::hooks::paths::cline_hook_path(home, global);
    let script = if cfg!(windows) {
        glue::cline_windows_hook(&rgt_path.display().to_string())
    } else {
        glue::cline_posix_hook(&rgt_path.display().to_string())
    };

    let hook_outcome = write_cline_hook_script(&hook_path, &script, force)?;
    outcomes.push(hook_outcome);

    let rules_file = crate::hooks::paths::cline_guidance_path(home, global);
    let guidance = ensure_text_block(
        &rules_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(glue::CLINE_RULES),
        force,
    )?;
    outcomes.push(guidance);

    Ok(WriteOutcome::combine(&hook_path, outcomes))
}

fn cline_legacy_file_is_rgt_only(text: &str, path: &Path) -> Result<bool, ConfigEditError> {
    if text.trim().is_empty() {
        return Ok(true);
    }
    let ranges: Vec<(usize, usize)> = {
        let mut out = Vec::new();
        let mut pos = 0usize;
        for chunk in text.split_inclusive('\n') {
            out.push((pos, pos + chunk.len()));
            pos += chunk.len();
        }
        if pos < text.len() {
            out.push((pos, text.len()));
        }
        out
    };
    let line_starts_with = |i: usize, marker: &str| -> bool {
        let (s, e) = ranges[i];
        text[s..e].trim_start().starts_with(marker)
    };
    let open_indices: Vec<usize> = (0..ranges.len())
        .filter(|&i| line_starts_with(i, glue::RGT_MARKER))
        .collect();
    if open_indices.is_empty() {
        return Ok(false);
    }
    let end_indices: Vec<usize> = (0..ranges.len())
        .filter(|&i| line_starts_with(i, glue::RGT_END_MARKER))
        .collect();
    if open_indices.len() != 1 || end_indices.len() != 1 || end_indices[0] <= open_indices[0] {
        return Err(ConfigEditError::new(
            Some(path.display().to_string()),
            format!(
                "found the RGT marker `{}` without a valid paired `{}` end marker; remove or repair the legacy block before initializing RGT",
                glue::RGT_MARKER,
                glue::RGT_END_MARKER
            ),
        ));
    }
    let before = text[..ranges[open_indices[0]].0].trim();
    let after = text[ranges[end_indices[0]].1..].trim();
    Ok(before.is_empty() && after.is_empty())
}

fn write_cline_hook_script(
    path: &Path,
    content: &str,
    force: bool,
) -> Result<WriteOutcome, ConfigEditError> {
    let mut needs_chmod = false;
    #[cfg(unix)]
    let existing_is_executable = {
        use std::os::unix::fs::PermissionsExt;
        path.exists()
            && fs::metadata(path)
                .map(|m| (m.permissions().mode() & 0o111) != 0)
                .unwrap_or(false)
    };
    #[cfg(not(unix))]
    let existing_is_executable = true;

    let outcome = if path.exists() {
        let existing = editor::read_config(path)?;
        if !existing.contains("RGT-managed integration. rgt init may safely replace this file.") {
            return Err(ConfigEditError::new(
                Some(path.display().to_string()),
                "ownership is ambiguous; existing Cline hook script is not RGT-managed — move or rename it before initializing RGT",
            ));
        }
        if existing == content && !force {
            if !existing_is_executable {
                needs_chmod = true;
                WriteOutcome::migrated(path, None)
            } else {
                WriteOutcome::already_current(path)
            }
        } else {
            needs_chmod = true;
            let backup = existing_backup_path(path);
            editor::write_config_with_backup(path, content)?;
            WriteOutcome::migrated(path, backup)
        }
    } else {
        needs_chmod = true;
        editor::write_config(path, content)?;
        WriteOutcome::configured(path, None)
    };

    if needs_chmod {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(path, fs::Permissions::from_mode(0o755)).map_err(|e| {
                with_path(
                    path,
                    ConfigEditError::msg(format!("failed to set executable permissions: {e}")),
                )
            })?;
        }
    }
    Ok(outcome)
}

/// Roo Code: append RGT section to `.roo/rules/` guidance file.
fn write_roo(home: &Path, global: bool, force: bool) -> Result<WriteOutcome, ConfigEditError> {
    let rules_file = crate::hooks::paths::roo_guidance_path(home, global);
    ensure_text_block(
        &rules_file,
        glue::RGT_MARKER,
        glue::RGT_END_MARKER,
        &glue::with_instruction(glue::ROO_RULES),
        force,
    )
}

/// Google Antigravity: `PostToolUse`-only named hook (`"rgt"`) in
/// `.agents/hooks.json` / `~/.gemini/config/hooks.json`, guidance under
/// `.agents/rules/` or `~/.gemini/config/rules/`, and legacy cleanup of
/// `~/.agents/rules/antigravity-rgt-rules.md` on global init.
fn write_antigravity(
    home: &Path,
    global: bool,
    force: bool,
    rgt_path: &Path,
) -> Result<WriteOutcome, ConfigEditError> {
    let hooks_file = crate::hooks::paths::antigravity_hooks_json(home, global);
    let desired = json!({
        "rgt": {
            "PostToolUse": [
                {
                    "matcher": "view_file|read_file|run_command",
                    "hooks": [
                        {
                            "type": "command",
                            "command": direct_hook_command(rgt_path, "post", "antigravity"),
                            "timeout": 5
                        }
                    ]
                }
            ]
        }
    });
    let hooks = ensure_json_hooks(&hooks_file, &desired, force)?;
    let (session_cleaned, session_backup) =
        strip_jsonc_legacy_hook_path(&hooks_file, &["rgt", "SessionStart"])?;

    let rules_file = crate::hooks::paths::antigravity_guidance_path(home, global);
    let guidance = ensure_text_block(
        &rules_file,
        "# RGT Integration",
        glue::RGT_END_MARKER,
        &glue::with_instruction(glue::ANTIGRAVITY_RULES),
        force,
    )?;

    let mut outcomes = vec![hooks, guidance];
    if session_cleaned && outcomes[0].backups.is_empty() {
        outcomes.push(WriteOutcome::migrated(&hooks_file, session_backup));
    }

    if global {
        let legacy_rules = crate::hooks::paths::antigravity_legacy_global_guidance_path(home);
        if legacy_rules.exists() {
            let legacy_text = editor::read_config(&legacy_rules)?;
            if legacy_text.contains("# RGT Integration")
                && legacy_text.contains(glue::RGT_END_MARKER)
            {
                let (stripped, changed) =
                    strip_text_block(&legacy_text, "# RGT Integration", glue::RGT_END_MARKER);
                if changed {
                    if stripped.trim().is_empty() {
                        let backup = remove_legacy_file_with_backup(&legacy_rules)?;
                        outcomes.push(WriteOutcome::migrated(&hooks_file, backup));
                    } else {
                        let backup = existing_backup_path(&legacy_rules);
                        editor::write_config_with_backup(&legacy_rules, &stripped)?;
                        outcomes.push(WriteOutcome::migrated(&hooks_file, backup));
                    }
                }
            }
        }
    }

    Ok(WriteOutcome::combine(&hooks_file, outcomes))
}

fn strip_text_block(text: &str, open_marker: &str, end_marker: &str) -> (String, bool) {
    let mut ranges = Vec::new();
    let mut pos = 0usize;
    for chunk in text.split_inclusive('\n') {
        ranges.push((pos, pos + chunk.len()));
        pos += chunk.len();
    }
    if pos < text.len() {
        ranges.push((pos, text.len()));
    }
    let open = (0..ranges.len()).find(|&i| {
        text[ranges[i].0..ranges[i].1]
            .trim_start()
            .starts_with(open_marker)
    });
    let Some(oi) = open else {
        return (text.to_string(), false);
    };
    let Some(ei) = (oi..ranges.len()).find(|&i| {
        text[ranges[i].0..ranges[i].1]
            .trim_start()
            .starts_with(end_marker)
    }) else {
        return (text.to_string(), false);
    };
    let before = text[..ranges[oi].0].trim_end_matches(['\r', '\n', ' ', '\t']);
    let after_raw = &text[ranges[ei].1..];
    let after_trimmed = after_raw.trim_start_matches(['\r', '\n']);
    let out = if before.is_empty() {
        after_trimmed.to_string()
    } else if after_trimmed.is_empty() {
        format!("{before}\n")
    } else {
        format!("{before}\n\n{after_trimmed}")
    };
    (out, true)
}

/// Kilo: rules file under `.kilocode/rules/`.
fn write_kilocode(home: &Path, global: bool, force: bool) -> Result<WriteOutcome, ConfigEditError> {
    let rules_file = crate::hooks::paths::kilocode_guidance_path(home, global);
    ensure_text_block(
        &rules_file,
        "# RGT Integration",
        glue::RGT_END_MARKER,
        &glue::with_instruction(glue::KILO_RULES),
        force,
    )
}

// ---------------------------------------------------------------------------
// Auto-detection (US2, FR-003)
// ---------------------------------------------------------------------------

/// Returns the canonical names of supported agents detected as installed, per
/// `data-model.md` `detection_trigger`. Both host-level and project-level
/// trigger paths are checked; either indicates the agent is installed (US2).
pub fn detect_installed_agents(home: &Path, config_dir: &Path) -> Vec<String> {
    let mut detected = Vec::new();

    let home_dir = |name: &str| home.join(name);
    let project = |name: &str| PathBuf::from(name);

    for def in AGENTS {
        let trigger_home = match def.canonical {
            "claude-code" => home_dir(".claude").exists(),
            "cursor" => home_dir(".cursor").exists(),
            "codex" => home_dir(".codex").exists(),
            "windsurf" => {
                home_dir(".windsurf").exists() || home.join(".codeium").join("windsurf").exists()
            }
            "copilot" => false,
            "gemini" => home_dir(".gemini").exists(),
            "vibe" => home_dir(".vibe").exists(),
            "opencode" => home_dir(".config").join("opencode").exists(),
            "pi" => home_dir(".pi").exists(),
            "hermes" => home_dir(".hermes").exists(),
            "cline" => {
                home_dir(".cline").exists()
                    || crate::hooks::paths::cline_hook_path(home, true)
                        .parent()
                        .is_some_and(Path::exists)
            }
            "roo-code" => home_dir(".roo").exists(),
            "antigravity" => {
                home_dir(".agents").join("rules").exists()
                    || home.join(".gemini").join("config").exists()
                    || home.join(".gemini").join("antigravity-cli").exists()
            }
            "kilocode" => home_dir(".kilocode").exists(),
            _ => false,
        };
        let trigger_project = match def.canonical {
            "claude-code" => project(".claude").exists(),
            "cursor" => project(".cursor").exists(),
            "codex" => project(".codex").exists(),
            "windsurf" => project(".windsurfrules").exists(),
            "copilot" => {
                project(".github").join("copilot-instructions.md").exists()
                    || crate::hooks::paths::copilot_workspace_hooks_json().exists()
            }
            "gemini" => project(".gemini").exists(),
            "vibe" => project(".vibe").exists(),
            "opencode" => project(".opencode").exists(),
            "pi" => project(".pi").exists(),
            "hermes" => project(".hermes").exists(),
            "cline" => project(".clinerules").exists(),
            "roo-code" => project(".roo").exists() || project(".roorules").exists(),
            "antigravity" => {
                project(".agents").join("rules").exists()
                    || project(".agents").join("hooks.json").exists()
            }
            "kilocode" => project(".kilocode").exists(),
            _ => false,
        };

        let mut present = trigger_home || trigger_project;
        if def.canonical == "copilot" {
            let user_settings = crate::hooks::paths::copilot_user_settings(config_dir);
            let has_copilot_setting = user_settings.exists()
                && std::fs::read_to_string(&user_settings)
                    .map(|s| s.contains("github.copilot"))
                    .unwrap_or(false);
            present = present
                || crate::hooks::paths::copilot_cli_config_dir(home, config_dir).exists()
                || crate::hooks::paths::copilot_cli_hooks_json(home).exists()
                || has_copilot_setting;
        }
        if present {
            detected.push(def.canonical.to_string());
        }
    }

    detected
}
