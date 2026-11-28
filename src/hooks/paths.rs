//! Platform-aware agent config path resolution (constitution cross-platform
//! parity). Paths are resolved from an explicit `home`/`config_dir` base so
//! unit tests can exercise every platform branch deterministically.

use std::path::{Path, PathBuf};

/// VS Code user settings file for the given platform's user config directory.
///
/// `config_dir` is the platform's per-user config directory:
/// - Windows: `%APPDATA%` (e.g. `C:\Users\<u>\AppData\Roaming`)
/// - Linux: `~/.config`
/// - macOS: `~/Library/Application Support`
pub fn vscode_user_settings(config_dir: &Path) -> PathBuf {
    config_dir.join("Code").join("User").join("settings.json")
}

/// Copilot Chat hook config target: VS Code user settings (legacy).
pub fn copilot_user_settings(config_dir: &Path) -> PathBuf {
    vscode_user_settings(config_dir)
}

/// Dedicated RGT workspace hook file shared by VS Code Copilot Chat & Copilot CLI.
pub fn copilot_workspace_hooks_json() -> PathBuf {
    PathBuf::from(".github").join("hooks").join("rgt.json")
}

/// Dedicated RGT user-global Copilot CLI hook file (`~/.copilot/hooks/rgt.json`).
pub fn copilot_cli_hooks_json(home: &Path) -> PathBuf {
    home.join(".copilot").join("hooks").join("rgt.json")
}

/// Copilot CLI user config directory for a given platform.
///
/// The GitHub Copilot CLI stores its config at `~/.config/github-copilot/` on
/// both macOS and Linux, and at `%APPDATA%\github-copilot\` on Windows. Note
/// that on macOS this is NOT the `dirs::config_dir()` value
/// (`~/Library/Application Support`), which is why the base is resolved
/// explicitly per platform. Parameterized by `os` so every branch is
/// unit-testable on any host.
pub fn copilot_cli_config_dir_for(home: &Path, config_dir: &Path, os: &str) -> PathBuf {
    match os {
        "macos" => home.join(".config").join("github-copilot"),
        "windows" => config_dir.join("github-copilot"),
        // Linux: the standard config dir (respects `$XDG_CONFIG_HOME`).
        _ => config_dir.join("github-copilot"),
    }
}

/// Copilot CLI user config directory for the current host platform.
pub fn copilot_cli_config_dir(home: &Path, config_dir: &Path) -> PathBuf {
    copilot_cli_config_dir_for(home, config_dir, std::env::consts::OS)
}

/// Codex CLI hook registration for the selected scope.
pub fn codex_hooks_json(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".codex").join("hooks.json")
    } else {
        PathBuf::from(".codex").join("hooks.json")
    }
}

/// Pi appends project instructions to its trusted system prompt. User
/// instructions use the override file when it already shadows AGENTS.md.
pub fn pi_guidance_path(home: &Path, global: bool) -> PathBuf {
    if !global {
        return PathBuf::from(".pi/APPEND_SYSTEM.md");
    }
    let user_dir = home.join(".pi/agent");
    let override_file = user_dir.join("AGENTS.override.md");
    if override_file.exists() {
        override_file
    } else {
        user_dir.join("AGENTS.md")
    }
}

/// Hermes loads one context file. In global mode it targets ~/.hermes/AGENTS.md.
/// In project mode it selects the first existing file in documented precedence order.
pub fn hermes_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".hermes").join("AGENTS.md")
    } else {
        [
            ".hermes.md",
            "HERMES.md",
            "AGENTS.override.md",
            "AGENTS.md",
            "CLAUDE.md",
            ".cursorrules",
        ]
        .into_iter()
        .map(PathBuf::from)
        .find(|path| path.exists())
        .unwrap_or_else(|| PathBuf::from("AGENTS.md"))
    }
}

/// Vibe reads project and user AGENTS.md files as context. Files under
/// ~/.vibe/prompts are selectable replacement system prompts, not auto-loaded
/// instructions.
pub fn vibe_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".vibe/AGENTS.md")
    } else {
        PathBuf::from("AGENTS.md")
    }
}

/// Windsurf Cascade user-level hook file documented for the IDE.
pub fn windsurf_user_hooks_json(home: &Path) -> PathBuf {
    home.join(".codeium").join("windsurf").join("hooks.json")
}

/// Preferred workspace hook file for Windsurf Cascade.
pub fn windsurf_workspace_hooks_json() -> PathBuf {
    PathBuf::from(".windsurf").join("hooks.json")
}

/// Fallback workspace hook file.
pub fn windsurf_legacy_workspace_hooks_json() -> PathBuf {
    PathBuf::from(".devin").join("hooks.json")
}

/// Roo Code guidance path for the selected scope.
pub fn roo_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".roo").join("rules").join("rgt.md")
    } else if PathBuf::from(".roorules").exists() {
        PathBuf::from(".roorules")
    } else {
        PathBuf::from(".roo").join("rules").join("rgt.md")
    }
}

/// Project-level VS Code settings file.
pub fn vscode_project_settings() -> PathBuf {
    PathBuf::from(".vscode").join("settings.json")
}

/// Project-level Copilot instructions file.
pub fn copilot_project_guidance_path() -> PathBuf {
    PathBuf::from(".github").join("copilot-instructions.md")
}

/// Gemini hooks.toml path for the selected scope.
pub fn gemini_hooks_toml(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".gemini").join("hooks.toml")
    } else {
        PathBuf::from(".gemini").join("hooks.toml")
    }
}

/// Vibe hooks.toml path for the selected scope.
pub fn vibe_hooks_toml(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".vibe").join("hooks.toml")
    } else {
        PathBuf::from(".vibe").join("hooks.toml")
    }
}

/// Cursor guidance path for the selected scope.
pub fn cursor_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".cursor").join("rules").join("rgt.mdc")
    } else {
        PathBuf::from(".cursor").join("rules").join("rgt.mdc")
    }
}

/// Codex guidance path for the selected scope.
pub fn codex_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".codex").join("AGENTS.md")
    } else {
        PathBuf::from("AGENTS.md")
    }
}

/// Windsurf guidance path for the selected scope.
pub fn windsurf_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".codeium")
            .join("windsurf")
            .join("memories")
            .join("global_rules.md")
    } else {
        PathBuf::from(".windsurfrules")
    }
}

/// Cline native hook script path for a given platform.
pub fn cline_hook_path_for(
    _home: &Path,
    document_dir: &Path,
    global: bool,
    windows: bool,
) -> PathBuf {
    let filename = if windows {
        "PostToolUse.ps1"
    } else {
        "PostToolUse"
    };
    if global {
        document_dir.join("Cline").join("Hooks").join(filename)
    } else {
        PathBuf::from(".clinerules").join("hooks").join(filename)
    }
}

/// Cline native hook script path for the current platform, rooted in `home`.
pub fn cline_hook_path(home: &Path, global: bool) -> PathBuf {
    let docs = home.join("Documents");
    cline_hook_path_for(home, &docs, global, cfg!(windows))
}

/// Legacy regular-file Cline project guidance path (`.clinerules`).
pub fn cline_legacy_project_guidance_path() -> PathBuf {
    PathBuf::from(".clinerules")
}

/// Cline guidance path for the selected scope. Project guidance sits inside
/// `.clinerules/rgt.md` so `.clinerules/hooks/` can coexist as a directory.
pub fn cline_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".cline").join("rules").join("rgt.md")
    } else {
        PathBuf::from(".clinerules").join("rgt.md")
    }
}

/// Antigravity native `hooks.json` path for the selected scope.
pub fn antigravity_hooks_json(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".gemini").join("config").join("hooks.json")
    } else {
        PathBuf::from(".agents").join("hooks.json")
    }
}

/// Legacy Antigravity global guidance path (`~/.agents/rules/antigravity-rgt-rules.md`).
pub fn antigravity_legacy_global_guidance_path(home: &Path) -> PathBuf {
    home.join(".agents")
        .join("rules")
        .join("antigravity-rgt-rules.md")
}

/// Antigravity guidance path for the selected scope.
pub fn antigravity_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".gemini")
            .join("config")
            .join("rules")
            .join("antigravity-rgt-rules.md")
    } else {
        PathBuf::from(".agents")
            .join("rules")
            .join("antigravity-rgt-rules.md")
    }
}

/// Kilocode guidance path for the selected scope.
pub fn kilocode_guidance_path(home: &Path, global: bool) -> PathBuf {
    if global {
        home.join(".kilocode").join("rules").join("rgt-rules.md")
    } else {
        PathBuf::from(".kilocode")
            .join("rules")
            .join("rgt-rules.md")
    }
}

/// All accepted `--agent` spellings (13 canonical + 3 aliases).
pub const ALL_AGENT_NAMES: &[&str] = &[
    "claude-code",
    "cursor",
    "codex",
    "windsurf",
    "copilot",
    "gemini",
    "vibe",
    "opencode",
    "pi",
    "hermes",
    "cline",
    "roo-code",
    "antigravity",
    "kilocode",
    "claude",
    "kilo",
];
