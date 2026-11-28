//! Stable client-surface and local registration vocabulary.
//!
//! These descriptors describe known identities and candidate event paths. They
//! do not claim that a host loaded a registration or that an event was observed.

use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationKind {
    NativeHook,
    Plugin,
    Instruction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum CaptureTier {
    VerifiedAutomatic,
    ConfiguredUnverified,
    InstructionOnly,
    Unsupported,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EventPhase {
    Before,
    After,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistrationScope {
    Project,
    User,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Ownership {
    CurrentRgt,
    RecognizedLegacyRgt,
    UserOwned,
    Ambiguous,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum RegistrationHealth {
    Active,
    Missing,
    Malformed,
    Obsolete,
    Ambiguous,
    TrustPending,
    InactiveWorkspace,
    GuidanceOnly,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadPath {
    /// Stable evidence identifier for one tool and accepted result form.
    pub id: &'static str,
    /// Native host tool/event name, or a deliberately qualified unknown name.
    pub tool: &'static str,
    /// Result shape an adapter can consider after client-contract verification.
    pub accepted_result_form: &'static str,
    /// Similar-looking shapes that are specifically ineligible for values.
    pub excluded_result_forms: &'static str,
    pub phase: EventPhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientSurface {
    pub surface_id: &'static str,
    pub canonical_agent: &'static str,
    pub accepted_names: &'static [&'static str],
    pub registration_kind: RegistrationKind,
    pub capture_tier: CaptureTier,
    pub read_paths: &'static [ReadPath],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrationRegistration {
    pub surface_id: &'static str,
    pub registration_kind: RegistrationKind,
    pub scope: RegistrationScope,
    pub artifact_path: PathBuf,
    pub entrypoint: String,
    pub event_phases: Vec<EventPhase>,
    pub ownership: Ownership,
    pub health: RegistrationHealth,
    /// Live capture support is deliberately independent from local health.
    pub capture_tier: CaptureTier,
}

/// Health of a documented local instruction path. This says nothing about
/// whether the client loaded the file or followed its instructions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuidanceHealth {
    Usable,
    /// Readable instructions without the installer closing marker; safe to
    /// follow locally, but RGT cannot claim safe ownership for rewrites.
    UsableUnmanaged,
    Missing,
    Incomplete,
    Unowned,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuidanceInspection {
    pub surface_id: &'static str,
    pub scope: RegistrationScope,
    pub artifact_path: PathBuf,
    pub health: GuidanceHealth,
}

const CLAUDE_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "claude-read-post-content",
        tool: "Read",
        accepted_result_form: "PostToolUse tool_response (plain string or structured object) containing the complete decoded file text",
        excluded_result_forms: "PreToolUse; missing content; truncated or filtered content; non-Read tools; a file path without returned text",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "claude-bash-read-stdout",
        tool: "Bash",
        accepted_result_form: "PostToolUse stdout from a recognized read command whose full text matches the current file snapshot",
        excluded_result_forms: "PreToolUse; non-read commands; missing, truncated, or partial stdout; path without returned text",
        phase: EventPhase::After,
    },
];

const CURSOR_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "cursor-read-tool-output",
        tool: "Read",
        accepted_result_form: "postToolUse tool_output containing the complete file text that matches the current snapshot",
        excluded_result_forms: "preToolUse; write/edit tools; missing, truncated, partial, or mismatched tool_output",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "cursor-shell-read-output",
        tool: "Shell",
        accepted_result_form: "postToolUse tool_output from a recognized read command matching the current file snapshot",
        excluded_result_forms: "preToolUse; non-read commands; missing or partial output",
        phase: EventPhase::After,
    },
];

const COPILOT_CHAT_PATHS: &[ReadPath] = &[ReadPath {
    id: "copilot-chat-view-result",
    tool: "view",
    accepted_result_form: "postToolUse version 1 toolArgs path/command with toolResult.resultType == success and toolResult.textResultForLlm",
    excluded_result_forms: "failure/error/denied/canceled resultType; write/edit tools; truncated or mismatched content",
    phase: EventPhase::After,
}];

const COPILOT_CLI_PATHS: &[ReadPath] = &[ReadPath {
    id: "copilot-cli-view-result",
    tool: "view",
    accepted_result_form: "postToolUse version 1 toolArgs path/command with toolResult.resultType == success and toolResult.textResultForLlm",
    excluded_result_forms: "failure/error/denied/canceled resultType; write/edit tools; truncated or mismatched content",
    phase: EventPhase::After,
}];

const GEMINI_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "gemini-read-file-llm-content",
        tool: "read_file",
        accepted_result_form:
            "AfterTool tool_response.llmContent without error containing the complete file snapshot",
        excluded_result_forms: "BeforeTool; non-null error; truncated or mismatched content",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "gemini-shell-read-output",
        tool: "run_shell_command",
        accepted_result_form:
            "AfterTool stdout from a recognized read command matching the current file snapshot",
        excluded_result_forms: "BeforeTool; non-read commands; non-null error; partial output",
        phase: EventPhase::After,
    },
];

const VIBE_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "vibe-read-file-post",
        tool: "read_file",
        accepted_result_form:
            "post_tool tool_response/result containing the complete file snapshot",
        excluded_result_forms: "pre_tool; write/edit tools; missing or mismatched content",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "vibe-bash-read-post",
        tool: "bash",
        accepted_result_form:
            "post_tool stdout from a recognized read command matching the current file snapshot",
        excluded_result_forms: "pre_tool; non-read commands; partial or missing stdout",
        phase: EventPhase::After,
    },
];

const PI_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "pi-read-tool-result",
        tool: "read",
        accepted_result_form:
            "tool_result content with isError != true matching the current file snapshot",
        excluded_result_forms: "isError == true; write/edit tools; missing or mismatched content",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "pi-bash-tool-result",
        tool: "bash",
        accepted_result_form:
            "tool_result stdout from a recognized read command matching the current file snapshot",
        excluded_result_forms: "isError == true; non-read commands; missing or mismatched output",
        phase: EventPhase::After,
    },
];

const HERMES_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "hermes-read-file-post",
        tool: "read_file",
        accepted_result_form:
            "post_tool_call args path and result text matching the current file snapshot",
        excluded_result_forms: "error result; write/edit tools; missing or mismatched result",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "hermes-terminal-read-post",
        tool: "terminal",
        accepted_result_form:
            "post_tool_call terminal read command output matching the current file snapshot",
        excluded_result_forms: "error result; non-read commands; partial output",
        phase: EventPhase::After,
    },
];

const CLINE_PATHS: &[ReadPath] = &[
    ReadPath {
        id: "cline-read-file-post",
        tool: "read_file",
        accepted_result_form: "PostToolUse toolResult.content with toolResult.success == true matching the current file snapshot",
        excluded_result_forms: "toolResult.success == false; write/edit tools; missing or mismatched content",
        phase: EventPhase::After,
    },
    ReadPath {
        id: "cline-execute-command-post",
        tool: "execute_command",
        accepted_result_form: "PostToolUse execute_command output from a recognized read command matching the current file snapshot",
        excluded_result_forms: "toolResult.success == false; non-read commands; partial output",
        phase: EventPhase::After,
    },
];

const CODEX_PATHS: &[ReadPath] = &[ReadPath {
    id: "codex-post-tool-response",
    tool: "file-read tool (exact host tool name is client-version dependent)",
    accepted_result_form: "PostToolUse tool_response containing complete, untruncated file bytes/text that match the current snapshot",
    excluded_result_forms: "PreToolUse; absent, non-file, truncated, partial, filtered, or path-only tool_response",
    phase: EventPhase::After,
}];

const OPENCODE_PATHS: &[ReadPath] = &[ReadPath {
    id: "opencode-read-display-text",
    tool: "read",
    accepted_result_form: "tool.execute.after read with a full, untruncated metadata.display.text result that exactly matches the source snapshot",
    excluded_result_forms: "before callbacks; other tools; missing, partial, or truncated display; failed reads; changed source bytes; newline-terminated files when display.text omits the final newline",
    phase: EventPhase::After,
}];

const WINDSURF_PATHS: &[ReadPath] = &[ReadPath {
    id: "windsurf-post-read-code-path-only",
    tool: "post_read_code",
    accepted_result_form: "post_read_code event with file_path, for hook-invocation evidence only",
    excluded_result_forms:
        "All value capture: the documented event has no completed source content",
    phase: EventPhase::After,
}];

const SURFACES: &[ClientSurface] = &[
    ClientSurface {
        surface_id: "claude-code",
        canonical_agent: "claude-code",
        accepted_names: &["claude-code", "claude"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: CLAUDE_PATHS,
    },
    ClientSurface {
        surface_id: "cursor",
        canonical_agent: "cursor",
        accepted_names: &["cursor"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: CURSOR_PATHS,
    },
    ClientSurface {
        surface_id: "copilot-chat",
        canonical_agent: "copilot",
        accepted_names: &["copilot", "copilot-chat"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: COPILOT_CHAT_PATHS,
    },
    ClientSurface {
        surface_id: "copilot-cli",
        canonical_agent: "copilot",
        accepted_names: &["copilot", "copilot-cli"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: COPILOT_CLI_PATHS,
    },
    ClientSurface {
        surface_id: "gemini",
        canonical_agent: "gemini",
        accepted_names: &["gemini"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: GEMINI_PATHS,
    },
    ClientSurface {
        surface_id: "vibe",
        canonical_agent: "vibe",
        accepted_names: &["vibe"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: VIBE_PATHS,
    },
    ClientSurface {
        surface_id: "opencode",
        canonical_agent: "opencode",
        accepted_names: &["opencode"],
        registration_kind: RegistrationKind::Plugin,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: OPENCODE_PATHS,
    },
    ClientSurface {
        surface_id: "pi",
        canonical_agent: "pi",
        accepted_names: &["pi"],
        registration_kind: RegistrationKind::Plugin,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: PI_PATHS,
    },
    ClientSurface {
        surface_id: "hermes",
        canonical_agent: "hermes",
        accepted_names: &["hermes"],
        registration_kind: RegistrationKind::Plugin,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: HERMES_PATHS,
    },
    ClientSurface {
        surface_id: "codex",
        canonical_agent: "codex",
        accepted_names: &["codex"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: CODEX_PATHS,
    },
    ClientSurface {
        surface_id: "windsurf",
        canonical_agent: "windsurf",
        accepted_names: &["windsurf"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::InstructionOnly,
        read_paths: WINDSURF_PATHS,
    },
    ClientSurface {
        surface_id: "cline",
        canonical_agent: "cline",
        accepted_names: &["cline"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::ConfiguredUnverified,
        read_paths: CLINE_PATHS,
    },
    ClientSurface {
        surface_id: "roo-code",
        canonical_agent: "roo-code",
        accepted_names: &["roo-code", "roo"],
        registration_kind: RegistrationKind::Instruction,
        capture_tier: CaptureTier::InstructionOnly,
        read_paths: &[],
    },
    ClientSurface {
        surface_id: "antigravity",
        canonical_agent: "antigravity",
        accepted_names: &["antigravity"],
        registration_kind: RegistrationKind::NativeHook,
        capture_tier: CaptureTier::InstructionOnly,
        read_paths: &[],
    },
    ClientSurface {
        surface_id: "kilocode",
        canonical_agent: "kilocode",
        accepted_names: &["kilocode", "kilo"],
        registration_kind: RegistrationKind::Instruction,
        capture_tier: CaptureTier::InstructionOnly,
        read_paths: &[],
    },
];

pub fn client_surfaces() -> &'static [ClientSurface] {
    SURFACES
}

impl ClientSurface {
    #[allow(dead_code)]
    pub fn by_id(id: &str) -> Option<&'static ClientSurface> {
        SURFACES.iter().find(|surface| surface.surface_id == id)
    }

    /// Constructs a local observation. `entry_present` means an RGT entry was
    /// independently identified by an inspector; file existence alone must
    /// never be passed as true.
    pub fn local_registration(
        &self,
        artifact_path: impl AsRef<Path>,
        scope: RegistrationScope,
        entry_present: bool,
        ownership: Ownership,
    ) -> IntegrationRegistration {
        let health = if self.registration_kind == RegistrationKind::Instruction {
            if entry_present {
                RegistrationHealth::GuidanceOnly
            } else {
                RegistrationHealth::Missing
            }
        } else if entry_present {
            RegistrationHealth::Active
        } else {
            RegistrationHealth::Missing
        };
        IntegrationRegistration {
            surface_id: self.surface_id,
            registration_kind: self.registration_kind,
            scope,
            artifact_path: artifact_path.as_ref().to_path_buf(),
            entrypoint: format!("rgt hook --agent {}", self.canonical_agent),
            event_phases: self.read_paths.iter().map(|path| path.phase).collect(),
            ownership,
            health,
            capture_tier: self.capture_tier,
        }
    }
}

/// Resolve canonical IDs and aliases to concrete surfaces. A grouped name such
/// as `copilot` returns both Chat and CLI, preserving their separate evidence.
pub fn resolve_client_surfaces(name: &str) -> Vec<&'static ClientSurface> {
    SURFACES
        .iter()
        .filter(|surface| surface.accepted_names.contains(&name))
        .collect()
}

/// Inspects only local artifacts for every client surface. It never infers
/// that a client loaded or invoked an artifact. The returned tier is always
/// independent from filesystem health.
pub fn inspect_local_registrations(home: &Path, config_dir: &Path) -> Vec<IntegrationRegistration> {
    client_surfaces()
        .iter()
        .map(|surface| inspect_surface(surface, home, config_dir))
        .collect()
}

/// Inspect each surface with a documented local instruction path separately
/// from its native hook or plugin registration.
pub fn inspect_local_guidance(home: &Path, config_dir: &Path) -> Vec<GuidanceInspection> {
    client_surfaces()
        .iter()
        .filter_map(|surface| {
            let candidates = guidance_candidates(surface.surface_id, home, config_dir);
            let mut fallback = None;
            for (path, scope) in candidates {
                let health = match fs::read_to_string(&path) {
                    Ok(text) => guidance_health(&text, surface.surface_id),
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        GuidanceHealth::Missing
                    }
                    Err(_) => GuidanceHealth::Incomplete,
                };
                let inspection = GuidanceInspection {
                    surface_id: surface.surface_id,
                    scope,
                    artifact_path: path,
                    health,
                };
                if health == GuidanceHealth::Usable
                    || (scope == RegistrationScope::Project
                        && matches!(
                            health,
                            GuidanceHealth::Incomplete | GuidanceHealth::UsableUnmanaged
                        ))
                {
                    return Some(inspection);
                }
                if fallback.as_ref().is_none_or(|prior: &GuidanceInspection| {
                    guidance_priority(health) > guidance_priority(prior.health)
                }) {
                    fallback = Some(inspection);
                }
            }
            fallback
        })
        .collect()
}

fn guidance_priority(health: GuidanceHealth) -> u8 {
    match health {
        GuidanceHealth::Usable => 4,
        GuidanceHealth::UsableUnmanaged => 3,
        GuidanceHealth::Incomplete => 2,
        GuidanceHealth::Unowned => 1,
        GuidanceHealth::Missing => 0,
    }
}

fn guidance_health(text: &str, surface_id: &str) -> GuidanceHealth {
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let starts: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            (*line == crate::hooks::glue::RGT_MARKER || *line == "# RGT Integration")
                .then_some(index)
        })
        .collect();
    if starts.is_empty() {
        return if lines.contains(&crate::hooks::glue::RGT_END_MARKER) {
            GuidanceHealth::Incomplete
        } else {
            GuidanceHealth::Unowned
        };
    }
    let ends: Vec<_> = lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| (*line == crate::hooks::glue::RGT_END_MARKER).then_some(index))
        .collect();
    if starts.len() != 1 || ends.len() > 1 || ends.first().is_some_and(|end| *end <= starts[0]) {
        return GuidanceHealth::Incomplete;
    }
    let body_end = ends.first().copied().unwrap_or(lines.len());
    let body = &lines[starts[0] + 1..body_end];
    if !body.iter().any(|line| line.contains("rgt record <file>")) {
        return GuidanceHealth::Incomplete;
    }
    if surface_id == "cursor" {
        let frontmatter = &lines[..starts[0]];
        let frontmatter_end = frontmatter.iter().skip(1).position(|line| *line == "---");
        let Some(frontmatter_end) = frontmatter_end.map(|index| index + 1) else {
            return GuidanceHealth::Incomplete;
        };
        let settings: Vec<_> = frontmatter[1..frontmatter_end]
            .iter()
            .filter_map(|line| {
                line.split_once(':')
                    .filter(|(key, _)| key.trim() == "alwaysApply")
                    .map(|(_, value)| value.trim())
            })
            .collect();
        if frontmatter.first() != Some(&"---") || settings.as_slice() != ["true"] {
            return GuidanceHealth::Incomplete;
        }
    }
    if ends.is_empty() {
        GuidanceHealth::UsableUnmanaged
    } else {
        GuidanceHealth::Usable
    }
}

fn guidance_candidates(
    surface_id: &str,
    home: &Path,
    config_dir: &Path,
) -> Vec<(PathBuf, RegistrationScope)> {
    use RegistrationScope::{Project, User};
    let project = |path: &str| (PathBuf::from(path), Project);
    let user = |path: PathBuf| (path, User);
    match surface_id {
        "claude-code" => vec![project("CLAUDE.md"), user(home.join(".claude/CLAUDE.md"))],
        "cursor" => vec![
            project(".cursor/rules/rgt.mdc"),
            user(home.join(".cursor/rules/rgt.mdc")),
        ],
        "copilot-chat" => vec![project(".github/copilot-instructions.md")],
        "copilot-cli" => vec![user(
            crate::hooks::paths::copilot_cli_config_dir(home, config_dir).join("AGENTS.md"),
        )],
        "gemini" => vec![project("GEMINI.md"), user(home.join(".gemini/GEMINI.md"))],
        "vibe" => vec![project("AGENTS.md"), user(home.join(".vibe/AGENTS.md"))],
        "pi" => vec![
            project(".pi/APPEND_SYSTEM.md"),
            user(crate::hooks::paths::pi_guidance_path(home, true)),
        ],
        "hermes" => vec![
            (
                crate::hooks::paths::hermes_guidance_path(home, false),
                Project,
            ),
            user(crate::hooks::paths::hermes_guidance_path(home, true)),
        ],
        "codex" => vec![project("AGENTS.md"), user(home.join(".codex/AGENTS.md"))],
        "windsurf" => vec![
            project(".windsurfrules"),
            user(home.join(".codeium/windsurf/memories/global_rules.md")),
        ],
        "cline" => vec![
            (
                crate::hooks::paths::cline_guidance_path(home, false),
                Project,
            ),
            user(crate::hooks::paths::cline_guidance_path(home, true)),
        ],
        "roo-code" => vec![
            (crate::hooks::paths::roo_guidance_path(home, false), Project),
            user(crate::hooks::paths::roo_guidance_path(home, true)),
        ],
        "antigravity" => vec![
            (
                crate::hooks::paths::antigravity_guidance_path(home, false),
                Project,
            ),
            user(crate::hooks::paths::antigravity_guidance_path(home, true)),
        ],
        "kilocode" => vec![
            project(".kilocode/rules/rgt-rules.md"),
            user(home.join(".kilocode/rules/rgt-rules.md")),
        ],
        _ => Vec::new(),
    }
}

fn inspect_surface(
    surface: &ClientSurface,
    home: &Path,
    config_dir: &Path,
) -> IntegrationRegistration {
    let candidates = artifact_candidates(surface.surface_id, home, config_dir);
    let mut matched = Vec::new();
    let mut malformed = None;
    let mut existing = None;
    for (path, scope) in &candidates {
        if !path.exists() {
            continue;
        }
        existing.get_or_insert((path.clone(), *scope));
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(_) => {
                malformed = Some((path.clone(), *scope));
                continue;
            }
        };
        match inspect_artifact(surface, path, &text) {
            Ok(Some((health, ownership, phases))) => {
                matched.push((path.clone(), *scope, health, ownership, phases));
            }
            Ok(None) => {}
            Err(()) => malformed = Some((path.clone(), *scope)),
        }
    }

    // When both project and user configurations exist, project configuration
    // takes precedence over user configuration in layered setups.
    let (project_matched, user_matched): (Vec<_>, Vec<_>) = matched
        .into_iter()
        .partition(|(_, scope, _, _, _)| *scope == RegistrationScope::Project);

    if surface.surface_id == "cline" && project_matched.is_empty() {
        let legacy_file = crate::hooks::paths::cline_legacy_project_guidance_path();
        if legacy_file.is_file()
            && fs::read_to_string(&legacy_file).is_ok_and(|t| t.contains("## RGT Integration"))
        {
            let mut registration = surface.local_registration(
                &legacy_file,
                RegistrationScope::Project,
                true,
                Ownership::RecognizedLegacyRgt,
            );
            registration.health = RegistrationHealth::Obsolete;
            return registration;
        }
    }

    let mut effective_matches = if !project_matched.is_empty() {
        if let Some((_, scope)) = &malformed {
            if *scope == RegistrationScope::User {
                malformed = None;
            }
        }
        project_matched
    } else {
        user_matched
    };

    if effective_matches.len() > 1 {
        let legacy_indices: Vec<usize> = effective_matches
            .iter()
            .enumerate()
            .filter(|(_, (_, _, health, ownership, _))| {
                *ownership == Ownership::RecognizedLegacyRgt
                    || *health == RegistrationHealth::Obsolete
            })
            .map(|(i, _)| i)
            .collect();
        let active_primary =
            effective_matches
                .iter()
                .enumerate()
                .find(|(i, (_, _, _, ownership, _))| {
                    !legacy_indices.contains(i) && *ownership == Ownership::CurrentRgt
                });
        if let Some((primary_idx, _)) = active_primary {
            if legacy_indices.len() + 1 == effective_matches.len() {
                let (path, scope, _, _, phases) = effective_matches.remove(primary_idx);
                let health = if surface.surface_id == "hermes"
                    && hermes_enablement_health(scope, home) == RegistrationHealth::Malformed
                {
                    RegistrationHealth::Malformed
                } else {
                    RegistrationHealth::Obsolete
                };
                let mut registration =
                    surface.local_registration(path, scope, true, Ownership::RecognizedLegacyRgt);
                registration.health = health;
                registration.event_phases = phases;
                return registration;
            }
        }
        let (path, scope, _, _, _) = effective_matches.remove(0);
        let mut registration = surface.local_registration(path, scope, true, Ownership::Ambiguous);
        registration.health = RegistrationHealth::Ambiguous;
        return registration;
    }
    if !effective_matches.is_empty() && malformed.is_some() {
        let (path, scope, _, _, phases) = effective_matches.remove(0);
        let mut registration = surface.local_registration(path, scope, true, Ownership::Ambiguous);
        registration.health = RegistrationHealth::Ambiguous;
        registration.event_phases = phases;
        return registration;
    }
    if let Some((path, scope, mut health, mut ownership, phases)) = effective_matches.pop() {
        if surface.surface_id == "hermes" && health == RegistrationHealth::Active {
            health = hermes_enablement_health(scope, home);
        }
        if surface.surface_id == "antigravity"
            && scope == RegistrationScope::User
            && health == RegistrationHealth::Active
        {
            let legacy_rules = crate::hooks::paths::antigravity_legacy_global_guidance_path(home);
            if legacy_rules.exists()
                && fs::read_to_string(&legacy_rules).is_ok_and(|t| t.contains("# RGT Integration"))
            {
                health = RegistrationHealth::Obsolete;
                ownership = Ownership::RecognizedLegacyRgt;
            }
        }
        let mut registration = surface.local_registration(path, scope, true, ownership);
        registration.health = health;
        registration.event_phases = phases;
        return registration;
    }
    let had_malformed = malformed.is_some();
    let had_existing = existing.is_some();
    let selected = malformed
        .or(existing)
        .or_else(|| candidates.first().cloned());
    let (artifact_path, scope) =
        selected.unwrap_or_else(|| (PathBuf::new(), RegistrationScope::Project));
    let mut registration = surface.local_registration(
        &artifact_path,
        scope,
        false,
        if had_existing {
            Ownership::UserOwned
        } else {
            Ownership::Unknown
        },
    );
    if had_malformed {
        registration.health = RegistrationHealth::Malformed;
    }
    registration
}

fn hermes_enablement_health(scope: RegistrationScope, home: &Path) -> RegistrationHealth {
    let base_dir = match scope {
        RegistrationScope::Project => PathBuf::from(".hermes"),
        RegistrationScope::User => home.join(".hermes"),
    };
    let yaml_manifest = base_dir.join("plugins/rgt/plugin.yaml");
    match fs::read_to_string(&yaml_manifest) {
        Ok(manifest) => {
            if manifest.contains("entrypoint: plugin.py")
                || !manifest.contains("provides_hooks:")
                || !manifest.contains("post_tool_call")
            {
                return RegistrationHealth::Obsolete;
            }
        }
        Err(_) => return RegistrationHealth::Obsolete,
    }
    if base_dir.join("plugins/rgt/plugin.py").exists() {
        return RegistrationHealth::Obsolete;
    }
    let legacy_toml = base_dir.join("config.toml");
    if legacy_toml.exists() {
        if let Ok(toml_text) = fs::read_to_string(&legacy_toml) {
            if let Ok(doc) = toml_text.parse::<toml_edit::DocumentMut>() {
                let has_legacy_rgt = doc
                    .get("plugins")
                    .and_then(|p| {
                        p.as_table()
                            .and_then(|t| t.get("enabled").and_then(toml_edit::Item::as_array))
                            .or_else(|| {
                                p.as_value()
                                    .and_then(toml_edit::Value::as_inline_table)
                                    .and_then(|t| {
                                        t.get("enabled").and_then(toml_edit::Value::as_array)
                                    })
                            })
                    })
                    .is_some_and(|arr| arr.iter().any(|v| v.as_str() == Some("rgt")));
                if has_legacy_rgt {
                    return RegistrationHealth::Obsolete;
                }
            }
        }
    }

    let config_path = base_dir.join("config.yaml");
    let content = match fs::read_to_string(config_path) {
        Ok(content) => content,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return RegistrationHealth::Obsolete;
        }
        Err(_) => return RegistrationHealth::Malformed,
    };
    match crate::hooks::editor::yaml_read_list_values(&content, "plugins", "enabled") {
        Ok(Some(values)) if values.iter().any(|value| value == "rgt") => RegistrationHealth::Active,
        Ok(_) => RegistrationHealth::Obsolete,
        Err(_) => RegistrationHealth::Malformed,
    }
}

fn inspect_artifact(
    surface: &ClientSurface,
    path: &Path,
    text: &str,
) -> Result<Option<(RegistrationHealth, Ownership, Vec<EventPhase>)>, ()> {
    match surface.registration_kind {
        RegistrationKind::Instruction => match guidance_health(text, surface.surface_id) {
            GuidanceHealth::Usable => Ok(Some((
                RegistrationHealth::GuidanceOnly,
                Ownership::CurrentRgt,
                Vec::new(),
            ))),
            GuidanceHealth::UsableUnmanaged => Ok(Some((
                RegistrationHealth::GuidanceOnly,
                Ownership::Ambiguous,
                Vec::new(),
            ))),
            GuidanceHealth::Missing | GuidanceHealth::Unowned => Ok(None),
            GuidanceHealth::Incomplete => Ok(Some((
                RegistrationHealth::Malformed,
                Ownership::CurrentRgt,
                Vec::new(),
            ))),
        },
        RegistrationKind::NativeHook => inspect_native_hook(surface, path, text),
        RegistrationKind::Plugin => inspect_plugin(surface, path, text),
    }
}

fn inspect_native_hook(
    surface: &ClientSurface,
    path: &Path,
    text: &str,
) -> Result<Option<(RegistrationHealth, Ownership, Vec<EventPhase>)>, ()> {
    let is_copilot_rgt_json = matches!(surface.surface_id, "copilot-chat" | "copilot-cli")
        && path.file_name().and_then(|n| n.to_str()) == Some("rgt.json");
    let mut copilot_rgt_json_legacy_version = false;
    let mut copilot_rgt_json_foreign_commands = false;
    let callbacks = if path
        .extension()
        .is_some_and(|extension| extension == "json")
    {
        if is_copilot_rgt_json {
            let commands = crate::hooks::editor::jsonc_hook_commands(text).map_err(|_| ())?;
            if commands
                .iter()
                .any(|cmd| !crate::hooks::editor::is_rgt_command(cmd))
            {
                copilot_rgt_json_foreign_commands = true;
            } else if let Ok(false) = crate::hooks::editor::jsonc_copilot_rgt_json_compatible(text)
            {
                copilot_rgt_json_legacy_version = true;
            }
        }
        let expected_hook_path = match surface.surface_id {
            "claude-code" | "cursor" | "codex" | "windsurf" | "gemini" | "copilot-chat"
            | "copilot-cli" => "hooks",
            "antigravity" => "rgt",
            _ => "",
        };
        crate::hooks::editor::jsonc_hook_callbacks(text)
            .map_err(|_| ())?
            .into_iter()
            .map(|callback| {
                let shape_ok = match surface.surface_id {
                    "claude-code" | "codex" | "gemini" | "antigravity" => {
                        callback.nested_callback_group
                            && callback.callback_type.as_deref() == Some("command")
                    }
                    "copilot-chat" | "copilot-cli" => {
                        !callback.nested_callback_group
                            && callback.callback_type.as_deref() == Some("command")
                    }
                    "cursor" | "windsurf" => !callback.nested_callback_group,
                    _ => false,
                };
                let matcher_ok = match surface.surface_id {
                    "claude-code" => callback.matcher.as_deref() == Some("Read|Bash"),
                    "cursor" => callback.matcher.as_deref() == Some("Shell|Read"),
                    "gemini" => callback.matcher.as_deref() == Some("read_file|run_shell_command"),
                    "antigravity" => {
                        callback.matcher.as_deref() == Some("view_file|read_file|run_command")
                    }
                    _ => true,
                };
                NativeHookCallback {
                    event: callback.event,
                    command: callback.command,
                    group_valid: callback.hook_path == expected_hook_path
                        && callback.callback_count == 1
                        && shape_ok
                        && matcher_ok,
                    legacy_location: surface.surface_id == "copilot-chat"
                        && callback.hook_path == "github.copilot.chat.hooks",
                }
            })
            .collect::<Vec<_>>()
    } else if path
        .extension()
        .is_some_and(|extension| extension == "toml")
    {
        let doc = text.parse::<toml_edit::DocumentMut>().map_err(|_| ())?;
        match surface.surface_id {
            "gemini" => doc
                .get("PostToolUse")
                .and_then(toml_edit::Item::as_table)
                .and_then(|table| table.get("command"))
                .and_then(toml_edit::Item::as_str)
                .map(|command| {
                    vec![NativeHookCallback {
                        event: "PostToolUse".to_string(),
                        command: command.to_string(),
                        group_valid: true,
                        legacy_location: true,
                    }]
                })
                .unwrap_or_default(),
            "vibe" => {
                let mut callbacks = Vec::new();
                if let Some(entries) = doc
                    .get("hooks")
                    .and_then(toml_edit::Item::as_array_of_tables)
                {
                    for table in entries {
                        if let (Some(kind), Some(command)) = (
                            table.get("type").and_then(toml_edit::Item::as_str),
                            table.get("command").and_then(toml_edit::Item::as_str),
                        ) {
                            callbacks.push(NativeHookCallback {
                                event: kind.to_string(),
                                command: command.to_string(),
                                group_valid: true,
                                legacy_location: false,
                            });
                        }
                    }
                } else if let Some(entries) = doc.get("hooks").and_then(toml_edit::Item::as_array) {
                    for value in entries {
                        if let Some(table) = value.as_inline_table() {
                            if let (Some(kind), Some(command)) = (
                                table.get("type").and_then(toml_edit::Value::as_str),
                                table.get("command").and_then(toml_edit::Value::as_str),
                            ) {
                                callbacks.push(NativeHookCallback {
                                    event: kind.to_string(),
                                    command: command.to_string(),
                                    group_valid: true,
                                    legacy_location: false,
                                });
                            }
                        }
                    }
                }
                for event_name in ["pre_tool", "post_tool"] {
                    if let Some(entries) = doc.get(event_name) {
                        if let Some(tables) = entries.as_array_of_tables() {
                            callbacks.extend(tables.iter().filter_map(|table| {
                                table.get("command").and_then(toml_edit::Item::as_str).map(
                                    |command| NativeHookCallback {
                                        event: event_name.to_string(),
                                        command: command.to_string(),
                                        group_valid: true,
                                        legacy_location: event_name == "pre_tool"
                                            || path.ends_with("config.toml"),
                                    },
                                )
                            }));
                        } else if let Some(array) = entries.as_array() {
                            callbacks.extend(array.iter().filter_map(|value| {
                                value
                                    .as_inline_table()
                                    .and_then(|table| table.get("command"))
                                    .and_then(toml_edit::Value::as_str)
                                    .map(|command| NativeHookCallback {
                                        event: event_name.to_string(),
                                        command: command.to_string(),
                                        group_valid: true,
                                        legacy_location: event_name == "pre_tool"
                                            || path.ends_with("config.toml"),
                                    })
                            }));
                        }
                    } else if let Some(hooks_table) =
                        doc.get("hooks").and_then(toml_edit::Item::as_table)
                    {
                        if let Some(cmd) = hooks_table
                            .get(event_name)
                            .and_then(toml_edit::Item::as_str)
                        {
                            callbacks.push(NativeHookCallback {
                                event: event_name.to_string(),
                                command: cmd.to_string(),
                                group_valid: true,
                                legacy_location: event_name == "pre_tool"
                                    || path.ends_with("config.toml"),
                            });
                        }
                    }
                }
                callbacks
            }
            _ => Vec::new(),
        }
    } else {
        if surface.surface_id == "cline" {
            return inspect_cline_script(path, text);
        }
        Vec::new()
    };
    let rgt_commands: Vec<_> = callbacks
        .iter()
        .filter(|callback| crate::hooks::editor::is_rgt_command(&callback.command))
        .collect();
    if copilot_rgt_json_foreign_commands && rgt_commands.is_empty() {
        return Ok(Some((
            RegistrationHealth::Ambiguous,
            Ownership::Ambiguous,
            Vec::new(),
        )));
    }
    if rgt_commands.is_empty() {
        return Ok(None);
    }

    let mut phases = Vec::new();
    let mut matching_post = 0;
    let mut matching_pre = 0;
    let mut current_marker = true;
    let mut wrong_identity = false;
    let mut legacy_entry = copilot_rgt_json_legacy_version;
    let mut resolvable = true;
    for callback in rgt_commands {
        if callback.legacy_location {
            legacy_entry = true;
        }
        let identity = crate::hooks::editor::rgt_hook_identity(&callback.command);
        if let Some((agent, event)) = identity {
            if agent != surface.canonical_agent {
                wrong_identity = true;
            } else {
                if !callback.group_valid {
                    legacy_entry = true;
                }
                match expected_host_phase(surface.surface_id, &callback.event) {
                    Some((phase, expected_event)) if event == expected_event => {
                        match phase {
                            EventPhase::After => matching_post += 1,
                            EventPhase::Before => {
                                matching_pre += 1;
                                if matches!(surface.surface_id, "claude-code" | "cursor" | "vibe") {
                                    legacy_entry = true;
                                }
                            }
                        }
                        if !phases.contains(&phase) {
                            phases.push(phase);
                        }
                    }
                    _ => wrong_identity = true,
                }
            }
        } else {
            wrong_identity = true;
        }
        if !crate::hooks::editor::hook_command_is_managed(&callback.command) {
            current_marker = false;
        }
        resolvable &= crate::hooks::editor::hook_command_executable_resolvable(&callback.command);
        if callback.event.starts_with("pre") && !phases.contains(&EventPhase::Before) {
            phases.push(EventPhase::Before);
        } else if !callback.event.starts_with("pre") && !phases.contains(&EventPhase::After) {
            phases.push(EventPhase::After);
        }
    }
    let has_duplicate = matching_post > 1 || matching_pre > 1;
    let required_hook_present = matching_post == 1 && matching_pre == 0;
    if has_duplicate || copilot_rgt_json_foreign_commands {
        return Ok(Some((
            RegistrationHealth::Ambiguous,
            Ownership::Ambiguous,
            phases,
        )));
    }
    if wrong_identity || legacy_entry || !required_hook_present || !resolvable || !current_marker {
        return Ok(Some((
            RegistrationHealth::Obsolete,
            if current_marker && !legacy_entry {
                Ownership::CurrentRgt
            } else {
                Ownership::RecognizedLegacyRgt
            },
            phases,
        )));
    }
    Ok(Some((
        RegistrationHealth::Active,
        Ownership::CurrentRgt,
        phases,
    )))
}

fn inspect_cline_script(
    #[cfg_attr(not(unix), allow(unused_variables))] path: &Path,
    text: &str,
) -> Result<Option<(RegistrationHealth, Ownership, Vec<EventPhase>)>, ()> {
    let current_marker = text.contains("RGT-managed integration.");
    let invokes_cline = text.contains("hook post --agent cline --rgt-managed");
    if !current_marker && !invokes_cline {
        return Ok(None);
    }
    let exe = text.lines().find_map(|line| {
        let t = line.trim();
        t.strip_prefix("_rgt_bin=")
            .or_else(|| t.strip_prefix("$p.StartInfo.FileName = "))
            .map(|raw| {
                raw.trim()
                    .trim_matches('\'')
                    .replace("'\"'\"'", "'")
                    .replace("''", "'")
            })
    });
    let resolvable = exe.as_deref().is_some_and(local_executable_resolvable);
    #[cfg(unix)]
    let executable_ok = {
        use std::os::unix::fs::PermissionsExt;
        path.extension().and_then(|e| e.to_str()) == Some("ps1")
            || fs::metadata(path)
                .map(|m| (m.permissions().mode() & 0o111) != 0)
                .unwrap_or(false)
    };
    #[cfg(not(unix))]
    let executable_ok = true;

    let active = current_marker && invokes_cline && resolvable && executable_ok;
    let ownership = if current_marker {
        Ownership::CurrentRgt
    } else {
        Ownership::RecognizedLegacyRgt
    };
    Ok(Some((
        if active {
            RegistrationHealth::Active
        } else {
            RegistrationHealth::Obsolete
        },
        ownership,
        if invokes_cline {
            vec![EventPhase::After]
        } else {
            Vec::new()
        },
    )))
}

#[derive(Debug)]
struct NativeHookCallback {
    event: String,
    command: String,
    group_valid: bool,
    legacy_location: bool,
}

fn expected_host_phase(surface: &str, event: &str) -> Option<(EventPhase, &'static str)> {
    match (surface, event) {
        ("claude-code", "PostToolUse")
        | ("copilot-chat", "PostToolUse" | "postToolUse")
        | ("copilot-cli", "postToolUse")
        | ("codex", "PostToolUse")
        | ("gemini", "PostToolUse" | "AfterTool") => Some((EventPhase::After, "post")),
        ("claude-code", "PreToolUse") => Some((EventPhase::Before, "pre")),
        ("cursor", "postToolUse") => Some((EventPhase::After, "post")),
        ("cursor", "preToolUse") => Some((EventPhase::Before, "pre")),
        ("windsurf", "post_read_code") => Some((EventPhase::After, "post")),
        ("antigravity", "PostToolUse") => Some((EventPhase::After, "post")),
        ("vibe", "pre_tool") => Some((EventPhase::Before, "pre")),
        ("vibe", "post_tool") => Some((EventPhase::After, "post")),
        _ => None,
    }
}

fn inspect_plugin(
    surface: &ClientSurface,
    path: &Path,
    text: &str,
) -> Result<Option<(RegistrationHealth, Ownership, Vec<EventPhase>)>, ()> {
    let current_marker = text.contains("RGT-managed integration.");
    let expected_args = match surface.surface_id {
        "opencode" => "[\"hook\", \"post\", \"--agent\", \"opencode\", \"--rgt-managed\"]",
        "pi" => "[\"hook\", \"post\", \"--agent\", \"pi\", \"--rgt-managed\"]",
        "hermes" => "\"hook\", \"post\", \"--agent\", \"hermes\", \"--rgt-managed\"",
        _ => return Ok(None),
    };
    let (entrypoint_matches, legacy_entrypoint) = match surface.surface_id {
        "opencode" => (
            text.contains("export const RgtPlugin = async")
                && text.contains("\"tool.execute.after\": async (input, output)")
                && text.contains("spawnSync("),
            false,
        ),
        "pi" => {
            let modern = text.contains("export default function (pi)")
                && text.contains("pi.on(\"tool_result\"")
                && text.contains("spawnSync(");
            let legacy = text.contains("export async function onToolCall(input)")
                && text.contains("spawnSync(");
            (modern || legacy, legacy && !modern)
        }
        "hermes" => {
            let modern = text.contains("def register(ctx):")
                && text.contains("post_tool_call")
                && text.contains("subprocess.run(")
                && path.file_name().and_then(|n| n.to_str()) == Some("__init__.py");
            let legacy =
                text.contains("def post_tool_call(args):") && text.contains("subprocess.run(");
            (modern || legacy, legacy && !modern)
        }
        _ => (false, false),
    };
    let argument_shape_matches = text.contains(expected_args);
    let executable = if entrypoint_matches && argument_shape_matches {
        plugin_executable(surface.surface_id, text)
    } else {
        None
    };
    let recognized_invocation =
        entrypoint_matches && argument_shape_matches && executable.is_some();
    if !current_marker && !recognized_invocation {
        return Ok(None);
    }

    let executable_resolvable = executable
        .as_deref()
        .is_some_and(local_executable_resolvable);
    let active = current_marker
        && !legacy_entrypoint
        && recognized_invocation
        && executable_resolvable
        && plugin_expected_callback_is_after(surface.surface_id)
        && !(surface.surface_id == "opencode" && path.ends_with(".opencode/plugin/rgt.ts"));
    let ownership = if current_marker && !legacy_entrypoint {
        Ownership::CurrentRgt
    } else {
        Ownership::RecognizedLegacyRgt
    };
    Ok(Some((
        if active {
            RegistrationHealth::Active
        } else {
            RegistrationHealth::Obsolete
        },
        ownership,
        if recognized_invocation {
            vec![EventPhase::After]
        } else {
            Vec::new()
        },
    )))
}

fn plugin_expected_callback_is_after(surface: &str) -> bool {
    matches!(surface, "opencode" | "pi" | "hermes")
}

fn plugin_executable(surface: &str, text: &str) -> Option<String> {
    match surface {
        "opencode" | "pi" => {
            let invocation = text.get(text.find("spawnSync(")? + "spawnSync(".len()..)?;
            parse_double_quoted_string(invocation.trim_start())
        }
        "hermes" => {
            let invocation = text.get(text.find("subprocess.run(")? + "subprocess.run(".len()..)?;
            let array = invocation.find('[')?;
            parse_double_quoted_string(invocation.get(array + 1..)?.trim_start())
        }
        _ => None,
    }
}

fn parse_double_quoted_string(text: &str) -> Option<String> {
    let mut chars = text.chars();
    if chars.next()? != '"' {
        return None;
    }
    let mut output = String::new();
    let mut escaped = false;
    for character in chars {
        if escaped {
            output.push(character);
            escaped = false;
        } else {
            match character {
                '\\' => escaped = true,
                '"' => return Some(output),
                value => output.push(value),
            }
        }
    }
    None
}

fn local_executable_resolvable(executable: &str) -> bool {
    let path = Path::new(executable);
    if path.is_absolute() {
        return path.is_file();
    }
    std::env::var_os("PATH").is_some_and(|paths| {
        std::env::split_paths(&paths).any(|directory| {
            directory.join(executable).is_file()
                || (cfg!(windows) && directory.join(format!("{executable}.exe")).is_file())
        })
    })
}

fn artifact_candidates(
    surface_id: &str,
    home: &Path,
    config_dir: &Path,
) -> Vec<(PathBuf, RegistrationScope)> {
    use RegistrationScope::{Project, User};
    let project = |path: &str| (PathBuf::from(path), Project);
    let user = |path: PathBuf| (path, User);
    match surface_id {
        "claude-code" => vec![
            project(".claude/settings.json"),
            user(home.join(".claude/settings.json")),
        ],
        "cursor" => vec![
            project(".cursor/hooks.json"),
            user(home.join(".cursor/hooks.json")),
        ],
        "copilot-chat" => vec![
            (crate::hooks::paths::copilot_workspace_hooks_json(), Project),
            project(".vscode/settings.json"),
            user(crate::hooks::paths::copilot_user_settings(config_dir)),
        ],
        "copilot-cli" => vec![
            (crate::hooks::paths::copilot_workspace_hooks_json(), Project),
            user(crate::hooks::paths::copilot_cli_hooks_json(home)),
        ],
        "gemini" => vec![
            project(".gemini/settings.json"),
            project(".gemini/hooks.toml"),
            user(home.join(".gemini/settings.json")),
            user(home.join(".gemini/hooks.toml")),
        ],
        "vibe" => vec![
            project(".vibe/hooks.toml"),
            project(".vibe/config.toml"),
            user(home.join(".vibe/hooks.toml")),
            user(home.join(".vibe/config.toml")),
        ],
        "opencode" => vec![
            project(".opencode/plugins/rgt.ts"),
            project(".opencode/plugin/rgt.ts"),
            user(home.join(".config/opencode/plugins/rgt.ts")),
        ],
        "pi" => vec![
            project(".pi/extensions/rgt.ts"),
            user(home.join(".pi/agent/extensions/rgt.ts")),
        ],
        "hermes" => vec![
            project(".hermes/plugins/rgt/__init__.py"),
            project(".hermes/plugins/rgt/plugin.py"),
            user(home.join(".hermes/plugins/rgt/__init__.py")),
            user(home.join(".hermes/plugins/rgt/plugin.py")),
        ],
        "codex" => vec![
            (crate::hooks::paths::codex_hooks_json(home, false), Project),
            user(crate::hooks::paths::codex_hooks_json(home, true)),
        ],
        "windsurf" => windsurf_candidates(home),
        "cline" => vec![
            (crate::hooks::paths::cline_hook_path(home, false), Project),
            user(crate::hooks::paths::cline_hook_path(home, true)),
        ],
        "roo-code" => vec![
            (crate::hooks::paths::roo_guidance_path(home, false), Project),
            user(crate::hooks::paths::roo_guidance_path(home, true)),
        ],
        "antigravity" => vec![
            (
                crate::hooks::paths::antigravity_hooks_json(home, false),
                Project,
            ),
            user(crate::hooks::paths::antigravity_hooks_json(home, true)),
        ],
        "kilocode" => vec![
            project(".kilocode/rules/rgt-rules.md"),
            user(home.join(".kilocode/rules/rgt-rules.md")),
        ],
        _ => Vec::new(),
    }
}

fn windsurf_candidates(home: &Path) -> Vec<(PathBuf, RegistrationScope)> {
    use RegistrationScope::{Project, User};
    let preferred = crate::hooks::paths::windsurf_workspace_hooks_json();
    let legacy = crate::hooks::paths::windsurf_legacy_workspace_hooks_json();
    let selected_project = if preferred.exists() {
        match fs::read_to_string(&preferred)
            .map_err(|_| ())
            .and_then(|text| crate::hooks::editor::jsonc_has_active_hooks(&text).map_err(|_| ()))
        {
            Ok(false) if legacy.exists() => legacy,
            _ => preferred,
        }
    } else if legacy.exists() {
        legacy
    } else {
        preferred
    };
    vec![
        (selected_project, Project),
        (crate::hooks::paths::windsurf_user_hooks_json(home), User),
    ]
}
