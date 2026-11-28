use rgt::hooks::paths::{
    antigravity_guidance_path, antigravity_hooks_json, antigravity_legacy_global_guidance_path,
    cline_guidance_path, cline_hook_path_for, cline_legacy_project_guidance_path, codex_hooks_json,
    copilot_cli_config_dir_for, copilot_cli_hooks_json, copilot_user_settings,
    copilot_workspace_hooks_json, vscode_user_settings, windsurf_legacy_workspace_hooks_json,
    windsurf_user_hooks_json, windsurf_workspace_hooks_json,
};
use std::path::PathBuf;

#[test]
fn copilot_settings_macos() {
    let config_dir = PathBuf::from("/Users/test/Library/Application Support");
    let path = copilot_user_settings(&config_dir);
    assert_eq!(
        path,
        PathBuf::from("/Users/test/Library/Application Support/Code/User/settings.json")
    );
}

#[test]
fn copilot_settings_linux() {
    let config_dir = PathBuf::from("/home/test/.config");
    let path = copilot_user_settings(&config_dir);
    assert_eq!(
        path,
        PathBuf::from("/home/test/.config/Code/User/settings.json")
    );
}

#[test]
fn copilot_settings_windows_appdata() {
    // dirs::config_dir() on Windows resolves to %APPDATA% (AppData/Roaming).
    let config_dir = PathBuf::from(r"C:\Users\test\AppData\Roaming");
    let path = copilot_user_settings(&config_dir);
    let expected = PathBuf::from(r"C:\Users\test\AppData\Roaming")
        .join("Code")
        .join("User")
        .join("settings.json");
    assert_eq!(path, expected);
}

#[test]
fn vscode_settings_relative() {
    let path = vscode_user_settings(&PathBuf::from(".config"));
    assert_eq!(path, PathBuf::from(".config/Code/User/settings.json"));
}

#[test]
fn copilot_cli_config_dir_macos() {
    // macOS does NOT use dirs::config_dir() (~/Library/Application Support);
    // Copilot CLI uses the XDG-style ~/.config/github-copilot.
    let home = PathBuf::from("/Users/test");
    let config_dir = PathBuf::from("/Users/test/Library/Application Support");
    let path = copilot_cli_config_dir_for(&home, &config_dir, "macos");
    assert_eq!(path, PathBuf::from("/Users/test/.config/github-copilot"));
}

#[test]
fn copilot_cli_config_dir_linux() {
    let home = PathBuf::from("/home/test");
    let config_dir = PathBuf::from("/home/test/.config");
    let path = copilot_cli_config_dir_for(&home, &config_dir, "linux");
    assert_eq!(path, PathBuf::from("/home/test/.config/github-copilot"));
}

#[test]
fn copilot_cli_config_dir_windows() {
    let home = PathBuf::from(r"C:\Users\test");
    let config_dir = PathBuf::from(r"C:\Users\test\AppData\Roaming");
    let path = copilot_cli_config_dir_for(&home, &config_dir, "windows");
    let expected = PathBuf::from(r"C:\Users\test\AppData\Roaming").join("github-copilot");
    assert_eq!(path, expected);
}

#[test]
fn codex_hook_path_respects_user_and_project_scope() {
    let home = PathBuf::from("/Users/test");
    assert_eq!(
        codex_hooks_json(&home, true),
        PathBuf::from("/Users/test/.codex/hooks.json")
    );
    assert_eq!(
        codex_hooks_json(&home, false),
        PathBuf::from(".codex/hooks.json")
    );
}

#[test]
fn windsurf_paths_match_documented_active_locations() {
    let home = PathBuf::from("/Users/test");
    assert_eq!(
        windsurf_user_hooks_json(&home),
        PathBuf::from("/Users/test/.codeium/windsurf/hooks.json")
    );
    assert_eq!(
        windsurf_workspace_hooks_json(),
        PathBuf::from(".windsurf/hooks.json")
    );
    assert_eq!(
        windsurf_legacy_workspace_hooks_json(),
        PathBuf::from(".devin/hooks.json")
    );
}

#[test]
fn modernized_copilot_cline_and_antigravity_paths_match_contracts() {
    let home = PathBuf::from("/Users/test");
    let docs = home.join("Documents");

    assert_eq!(
        copilot_workspace_hooks_json(),
        PathBuf::from(".github/hooks/rgt.json")
    );
    assert_eq!(
        copilot_cli_hooks_json(&home),
        PathBuf::from("/Users/test/.copilot/hooks/rgt.json")
    );

    assert_eq!(
        cline_hook_path_for(&home, &docs, false, false),
        PathBuf::from(".clinerules/hooks/PostToolUse")
    );
    assert_eq!(
        cline_hook_path_for(&home, &docs, false, true),
        PathBuf::from(".clinerules/hooks/PostToolUse.ps1")
    );
    assert_eq!(
        cline_hook_path_for(&home, &docs, true, false),
        PathBuf::from("/Users/test/Documents/Cline/Hooks/PostToolUse")
    );
    assert_eq!(
        cline_hook_path_for(&home, &docs, true, true),
        PathBuf::from("/Users/test/Documents/Cline/Hooks/PostToolUse.ps1")
    );
    assert_eq!(
        cline_guidance_path(&home, false),
        PathBuf::from(".clinerules/rgt.md")
    );
    assert_eq!(
        cline_legacy_project_guidance_path(),
        PathBuf::from(".clinerules")
    );

    assert_eq!(
        antigravity_hooks_json(&home, false),
        PathBuf::from(".agents/hooks.json")
    );
    assert_eq!(
        antigravity_hooks_json(&home, true),
        PathBuf::from("/Users/test/.gemini/config/hooks.json")
    );
    assert_eq!(
        antigravity_guidance_path(&home, false),
        PathBuf::from(".agents/rules/antigravity-rgt-rules.md")
    );
    assert_eq!(
        antigravity_guidance_path(&home, true),
        PathBuf::from("/Users/test/.gemini/config/rules/antigravity-rgt-rules.md")
    );
    assert_eq!(
        antigravity_legacy_global_guidance_path(&home),
        PathBuf::from("/Users/test/.agents/rules/antigravity-rgt-rules.md")
    );
}
