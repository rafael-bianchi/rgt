use base64::Engine;
#[path = "../hook_test_support.rs"]
mod hook_test_support;
use hook_test_support::inspect_command_text;
use rgt::hooks::installer::{
    detect_and_configure_hooks_with_config_and_exe, resolve_agent_name, valid_agent_names,
    AgentOutcome, InstallReport,
};
use rgt::hooks::paths::{copilot_cli_config_dir, copilot_user_settings, windsurf_user_hooks_json};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::tempdir;

static CWD_MUTEX: Mutex<()> = Mutex::new(());

/// Fixed absolute path injected into hook commands for deterministic tests.
fn injected_exe() -> PathBuf {
    PathBuf::from("/usr/local/bin/rgt")
}

fn set_cwd(dir: &Path) -> std::sync::MutexGuard<'static, ()> {
    let guard = CWD_MUTEX.lock().unwrap_or_else(|e| e.into_inner());
    std::env::set_current_dir(dir).unwrap();
    guard
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn count_managed_commands(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Object(map) => map
            .iter()
            .map(|(key, value)| {
                if key == "command" {
                    usize::from(
                        value
                            .as_str()
                            .is_some_and(rgt::hooks::editor::hook_command_is_managed),
                    )
                } else {
                    count_managed_commands(value)
                }
            })
            .sum(),
        serde_json::Value::Array(values) => values.iter().map(count_managed_commands).sum(),
        _ => 0,
    }
}

fn write(path: &Path, content: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, content).unwrap();
}

fn run(home: &Path, config_dir: &Path, global: bool, force: bool, agent: &str) -> InstallReport {
    detect_and_configure_hooks_with_config_and_exe(
        home,
        config_dir,
        global,
        force,
        Some(agent),
        &injected_exe(),
    )
    .unwrap()
}

fn run_none(home: &Path, config_dir: &Path, global: bool, force: bool) -> InstallReport {
    detect_and_configure_hooks_with_config_and_exe(
        home,
        config_dir,
        global,
        force,
        None,
        &injected_exe(),
    )
    .unwrap()
}

/// The shell-quoted absolute path prefix expected in command hooks.
fn exe_prefix() -> String {
    format!("'{}'", injected_exe().display())
}

/// Same as [`exe_prefix`]; JSON strings keep POSIX single quotes unescaped.
fn exe_prefix_json() -> String {
    format!("'{}'", injected_exe().display())
}

fn configured(report: &InstallReport) -> Vec<String> {
    report
        .outcomes
        .iter()
        .filter_map(|o| match o {
            AgentOutcome::Configured { agent, .. } | AgentOutcome::Migrated { agent, .. } => {
                Some(agent.clone())
            }
            _ => None,
        })
        .collect()
}

fn skipped(report: &InstallReport) -> Vec<String> {
    report
        .outcomes
        .iter()
        .filter_map(|o| match o {
            AgentOutcome::AlreadyCurrent { agent, .. } => Some(agent.clone()),
            _ => None,
        })
        .collect()
}

fn failed(report: &InstallReport) -> Vec<String> {
    report
        .outcomes
        .iter()
        .filter_map(|o| match o {
            AgentOutcome::Failed { agent, .. } | AgentOutcome::Conflict { agent, .. } => {
                Some(agent.clone())
            }
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// US1: preservation (T010) — existing user configuration is never destroyed
// ---------------------------------------------------------------------------

#[test]
fn claude_merge_preserves_foreign_hooks_settings_and_comments() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let settings = home.join(".claude").join("settings.json");

    write(
        &settings,
        r#"{
  // RTK's own hook group — must survive
  "hooks": {
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "rtk hook post" }] },
    ],
  },
  "keybindings": { "esc": "stop" },
}
"#,
    );

    let report = run(&home, &config_dir, true, false, "claude-code");
    assert_eq!(configured(&report), vec!["claude-code".to_string()]);

    let content = read(&settings);
    assert!(content.contains("// RTK's own hook group — must survive"));
    assert!(content.contains("\"rtk hook post\""));
    assert!(content.contains("\"keybindings\": { \"esc\": \"stop\" }"));
    assert!(content.contains("\"Read|Bash\""));
    assert!(!content.contains("Read|Edit|Write|Bash"));
    assert!(!content.contains("\"PreToolUse\""));
    assert!(inspect_command_text(&content).contains(&format!("{} hook post", exe_prefix_json())));
    assert!(!inspect_command_text(&content).contains(&format!("{} hook pre", exe_prefix_json())));
    assert!(
        !content.contains("\"rgt hook post\""),
        "must not use bare rgt"
    );
    // Output is valid JSONC.
    jsonc_parser::parse_to_value(&content, &Default::default()).expect("must parse as JSONC");

    // Second run without --force: nothing changes (FR-005).
    let report2 = run(&home, &config_dir, true, false, "claude-code");
    assert_eq!(skipped(&report2), vec!["claude-code".to_string()]);
    assert_eq!(read(&settings), content);
}

#[test]
fn cursor_merge_preserves_existing_entries_and_version() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let hooks = home.join(".cursor").join("hooks.json");

    write(
        &hooks,
        r#"{
  "version": 2,
  "hooks": {
    "postToolUse": [ { "command": "notify --done", "matcher": "Bash" } ]
  }
}
"#,
    );

    let report = run(&home, &config_dir, true, false, "cursor");
    assert_eq!(configured(&report), vec!["cursor".to_string()]);

    let content = read(&hooks);
    assert!(content.contains("\"version\": 2"));
    assert!(content.contains("notify --done"));
    assert!(content.contains("\"Shell|Read\""));
    assert!(!content.contains("\"preToolUse\""));
    assert!(inspect_command_text(&content).contains(&format!("{} hook post", exe_prefix_json())));
    assert!(!inspect_command_text(&content).contains(&format!("{} hook pre", exe_prefix_json())));
    assert!(!content.contains("\"rgt hook post\""));
    serde_json::from_str::<serde_json::Value>(&content).expect("must be valid JSON");
}

#[test]
fn copilot_writer_writes_rgt_json_and_strips_legacy_vscode_settings() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Pre-seed legacy user settings with user-authored content + old RGT Copilot hooks.
    let settings = config_dir.join("Code").join("User").join("settings.json");
    write(
        &settings,
        "{\n  \"editor.fontSize\": 14,\n  \"github.copilot.chat.hooks\": {\n    \"PostToolUse\": [{ \"hooks\": [{ \"type\": \"command\", \"command\": \"\\\"/old/rgt\\\" hook post --agent copilot --rgt-managed\" }] }]\n  }\n}\n",
    );

    let report = run(&home, &config_dir, true, true, "copilot");
    assert!(
        configured(&report).contains(&"copilot".to_string()),
        "unexpected report: {:?}",
        report.outcomes
    );

    // User VS Code settings kept unrelated keys and backed up + stripped legacy hooks.
    let user_content = read(&settings);
    let user_parsed: serde_json::Value = serde_json::from_str(&user_content).unwrap();
    assert_eq!(user_parsed["editor.fontSize"], 14);
    assert!(user_parsed.get("github.copilot.chat.hooks").is_none());
    assert!(settings.with_file_name("settings.json.rgt.bak").exists());

    // Dedicated ~/.copilot/hooks/rgt.json carries version 1 + postToolUse.
    let rgt_json = read(&home.join(".copilot/hooks/rgt.json"));
    let parsed: serde_json::Value = serde_json::from_str(&rgt_json).unwrap();
    assert_eq!(parsed["version"], 1);
    let entry = &parsed["hooks"]["postToolUse"][0];
    assert_eq!(entry["type"], "command");
    assert_eq!(entry["timeout"], 5);
    assert_eq!(
        entry["command"].as_str().unwrap(),
        rgt::hooks::installer::direct_hook_command_for_platform(
            &injected_exe(),
            "post",
            "copilot",
            cfg!(windows),
        )
    );
}

#[test]
fn copilot_conflicts_when_rgt_json_is_non_rgt_or_incompatible() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let hooks_json = dir.path().join(".github/hooks/rgt.json");
    let custom = "{\n  \"version\": 1,\n  \"hooks\": {\n    \"postToolUse\": [{ \"type\": \"command\", \"command\": \"echo custom\" }]\n  }\n}\n";
    write(&hooks_json, custom);

    let report = run(&home, &config_dir, false, true, "copilot");
    assert_eq!(failed(&report), vec!["copilot"]);
    assert!(matches!(
        report.outcomes.as_slice(),
        [AgentOutcome::Conflict { .. }]
    ));
    assert_eq!(read(&hooks_json), custom);
}

#[test]
fn hermes_config_keeps_other_plugins_and_strips_legacy_toml() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let config_yaml = home.join(".hermes").join("config.yaml");
    let legacy_toml = home.join(".hermes").join("config.toml");

    write(
        &config_yaml,
        "# user comment\nplugins:\n  enabled:\n    - git\n",
    );
    write(&legacy_toml, "[plugins]\nenabled = [\"git\", \"rgt\"]\n");

    let report = run(&home, &config_dir, true, false, "hermes");
    assert!(configured(&report).contains(&"hermes".to_string()));

    let yaml_content = read(&config_yaml);
    assert!(yaml_content.contains("# user comment"));
    assert!(yaml_content.contains("- git"));
    assert!(yaml_content.contains("- rgt"));

    let toml_content = read(&legacy_toml);
    assert!(toml_content.contains("\"git\""));
    assert!(!toml_content.contains("\"rgt\""));
    assert!(legacy_toml.with_file_name("config.toml.rgt.bak").exists());
}

// ---------------------------------------------------------------------------
// Writer smoke tests (adapted to the report API)
// ---------------------------------------------------------------------------

#[test]
fn existing_four_agents_write_with_markers() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, true, true, "claude-code");
    run(&home, &config_dir, true, true, "cursor");
    run(&home, &config_dir, true, true, "codex");
    run(&home, &config_dir, true, true, "windsurf");

    let claude = read(&home.join(".claude").join("settings.json"));
    assert!(claude.contains("\"Read|Bash\""));
    assert!(!claude.contains("PreToolUse"));
    assert!(inspect_command_text(&claude).contains(&format!("{} hook post", exe_prefix_json())));
    assert!(!inspect_command_text(&claude).contains(&format!("{} hook pre", exe_prefix_json())));
    serde_json::from_str::<serde_json::Value>(&claude).unwrap();

    let cursor = read(&home.join(".cursor").join("hooks.json"));
    assert!(cursor.contains("\"Shell|Read\""));
    assert!(!cursor.contains("preToolUse"));
    assert!(inspect_command_text(&cursor).contains(&format!("{} hook post", exe_prefix_json())));
    serde_json::from_str::<serde_json::Value>(&cursor).unwrap();

    let agents_md = read(&home.join(".codex/AGENTS.md"));
    assert!(agents_md.starts_with("# RGT Agents Instructions"));
    assert!(agents_md.contains("## RGT Integration"));
    assert!(agents_md.contains("rgt record <file>"));
    assert_teaches_temporal_and_turtle(&agents_md, "codex AGENTS.md");
    assert!(agents_md.contains("<!-- /RGT Integration -->"));

    let windsurf = read(&home.join(".codeium/windsurf/memories/global_rules.md"));
    assert!(windsurf.starts_with("# RGT Integration\n"));
    assert!(windsurf.contains("rgt derive --parents"));
    assert!(windsurf.contains("<!-- /RGT Integration -->"));
}

#[test]
fn copilot_writer_creates_cli_rules_file() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, true, true, "copilot");

    let rules = read(&copilot_cli_config_dir(&home, &config_dir).join("AGENTS.md"));
    assert!(rules.contains("## RGT Integration"));
    assert!(rules.contains("rgt record <file>"));
    assert!(rules.contains("<!-- /RGT Integration -->"));

    // Idempotent re-run without force: no change.
    let report = run(&home, &config_dir, true, false, "copilot");
    assert!(skipped(&report).contains(&"copilot".to_string()));
    let second = read(&copilot_cli_config_dir(&home, &config_dir).join("AGENTS.md"));
    assert_eq!(rules, second);
}

#[test]
fn gemini_writer_creates_settings_json_and_removes_legacy_hooks_toml() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let legacy_toml = home.join(".gemini").join("hooks.toml");
    write(
        &legacy_toml,
        "[PostToolUse]\ncommand = \"\\\"/old/rgt\\\" hook post --agent gemini --rgt-managed\"\n",
    );

    let report = run(&home, &config_dir, true, false, "gemini");
    assert!(configured(&report).contains(&"gemini".to_string()));
    assert!(!legacy_toml.exists());
    assert!(legacy_toml.with_file_name("hooks.toml.rgt.bak").exists());

    let settings = read(&home.join(".gemini").join("settings.json"));
    let parsed: serde_json::Value = serde_json::from_str(&settings).unwrap();
    assert_eq!(
        parsed["hooks"]["AfterTool"][0]["matcher"],
        "read_file|run_shell_command"
    );
    let cmd = parsed["hooks"]["AfterTool"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert!(
        inspect_command_text(cmd).contains(&format!("{} hook post --agent gemini", exe_prefix()))
    );
}

#[test]
fn vibe_writer_creates_hooks_toml_and_strips_legacy_pre_tool() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let legacy_config = home.join(".vibe").join("config.toml");
    write(
        &legacy_config,
        "[[pre_tool]]\nmatch = \"bash\"\ncommand = \"\\\"/old/rgt\\\" hook pre --agent vibe --rgt-managed\"\nstrict = false\n",
    );

    let report = run(&home, &config_dir, true, false, "vibe");
    assert!(configured(&report).contains(&"vibe".to_string()));
    assert!(!legacy_config.exists());
    assert!(legacy_config.with_file_name("config.toml.rgt.bak").exists());

    let toml = read(&home.join(".vibe").join("hooks.toml"));
    assert!(toml.contains("[[hooks]]"));
    assert!(toml.contains("type = \"post_tool\""));
    assert!(toml.contains("match = \"read_file|bash\""));
    assert!(toml.contains("strict = false"));
    assert!(
        inspect_command_text(&toml).contains(&format!("{} hook post --agent vibe", exe_prefix()))
    );
    let _: toml_edit::DocumentMut = toml.parse().unwrap();

    let guidance = read(&home.join(".vibe").join("AGENTS.md"));
    assert!(guidance.contains("RGT Integration"));
    assert!(guidance.contains("<!-- /RGT Integration -->"));
    assert!(!home.join(".vibe/prompts/rgt.md").exists());
}

#[test]
fn opencode_writer_project_and_global() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "opencode");
    let project_plugin = read(&PathBuf::from(".opencode").join("plugins").join("rgt.ts"));
    assert_thin_glue(&project_plugin, "opencode");
    assert!(project_plugin.contains("export const RgtPlugin = async"));
    assert!(project_plugin.contains("\"tool.execute.after\""));

    run(&home, &config_dir, true, true, "opencode");
    let global_plugin = read(
        &home
            .join(".config")
            .join("opencode")
            .join("plugins")
            .join("rgt.ts"),
    );
    assert_thin_glue(&global_plugin, "opencode");
}

#[test]
fn pi_writer_project_and_global() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "pi");
    let project_ext = read(&PathBuf::from(".pi").join("extensions").join("rgt.ts"));
    assert!(project_ext.contains("export default function (pi)"));
    assert_thin_glue(&project_ext, "pi");

    run(&home, &config_dir, true, true, "pi");
    let global_ext = read(
        &home
            .join(".pi")
            .join("agent")
            .join("extensions")
            .join("rgt.ts"),
    );
    assert!(global_ext.contains("export default function (pi)"));
    assert_thin_glue(&global_ext, "pi");
}

#[test]
fn hermes_writer_creates_plugin_and_enables_it() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let legacy_py = home.join(".hermes/plugins/rgt/plugin.py");
    write(
        &legacy_py,
        "# RGT-managed integration. rgt init may safely replace this file.\ndef post_tool_call(args):\n    pass\n",
    );

    let report = run(&home, &config_dir, true, true, "hermes");
    assert!(configured(&report).contains(&"hermes".to_string()));
    assert!(!legacy_py.exists());
    assert!(legacy_py.with_file_name("plugin.py.rgt.bak").exists());

    let plugin = read(
        &home
            .join(".hermes")
            .join("plugins")
            .join("rgt")
            .join("__init__.py"),
    );
    assert!(plugin.contains("def register(ctx):"));
    assert!(plugin.contains("post_tool_call"));
    assert_thin_glue(&plugin, "hermes");

    let yaml = read(
        &home
            .join(".hermes")
            .join("plugins")
            .join("rgt")
            .join("plugin.yaml"),
    );
    assert!(yaml.contains("provides_hooks:"));
    assert!(yaml.contains("- post_tool_call"));

    let config = read(&home.join(".hermes").join("config.yaml"));
    assert!(config.contains("plugins:"));
    assert!(config.contains("rgt"));
}

#[test]
fn rules_writers_create_files() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "cline");
    assert!(read(&PathBuf::from(".clinerules/rgt.md")).contains("## RGT Integration"));
    let cline_hook = rgt::hooks::paths::cline_hook_path(&home, false);
    assert!(read(&cline_hook).contains("--agent cline --rgt-managed"));

    run(&home, &config_dir, false, true, "antigravity");
    let ag_hooks = read(&PathBuf::from(".agents/hooks.json"));
    assert!(ag_hooks.contains("\"PostToolUse\""));
    let ag = read(
        &PathBuf::from(".agents")
            .join("rules")
            .join("antigravity-rgt-rules.md"),
    );
    assert!(ag.contains("RGT Integration"));
    assert!(ag.contains("<!-- /RGT Integration -->"));

    run(&home, &config_dir, false, true, "kilocode");
    let kilo = read(
        &PathBuf::from(".kilocode")
            .join("rules")
            .join("rgt-rules.md"),
    );
    assert!(kilo.contains("RGT Integration"));
    assert!(kilo.contains("<!-- /RGT Integration -->"));
}

// ---------------------------------------------------------------------------
// 039 / US1: installed instructions teach the full feature set (doctor, gc,
// --number-format) for every rules/prompt/instructions-file agent
// ---------------------------------------------------------------------------

/// Asserts an installed instruction artifact teaches the v0.7.0 temporal and
/// Turtle-export surface (spec 039 parity with the canonical AGENTS.md).
fn assert_teaches_temporal_and_turtle(text: &str, label: &str) {
    for needle in ["DATE_DIFF", "DURATION_SUM", "--format ttl"] {
        assert!(text.contains(needle), "{label} must mention {needle}");
    }
}

#[test]
fn all_installed_instruction_artifacts_teach_the_full_feature_set() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "cline");
    let cline = read(&PathBuf::from(".clinerules/rgt.md"));
    assert!(
        cline.contains("doctor"),
        ".clinerules/rgt.md must mention doctor"
    );
    assert!(
        cline.contains("rgt gc"),
        ".clinerules/rgt.md must mention rgt gc"
    );
    assert!(
        cline.contains("number-format"),
        ".clinerules/rgt.md must mention --number-format"
    );
    assert!(cline.contains("rgt record <file>"));
    assert_teaches_temporal_and_turtle(&cline, ".clinerules/rgt.md");
    assert!(cline.contains("<!-- /RGT Integration -->"));

    run(&home, &config_dir, false, true, "antigravity");
    let ag = read(
        &PathBuf::from(".agents")
            .join("rules")
            .join("antigravity-rgt-rules.md"),
    );
    assert!(
        ag.contains("doctor"),
        "antigravity rules must mention doctor"
    );
    assert!(
        ag.contains("rgt gc"),
        "antigravity rules must mention rgt gc"
    );
    assert!(
        ag.contains("number-format"),
        "antigravity rules must mention --number-format"
    );
    assert_teaches_temporal_and_turtle(&ag, "antigravity rules");

    run(&home, &config_dir, false, true, "kilocode");
    let kilo = read(
        &PathBuf::from(".kilocode")
            .join("rules")
            .join("rgt-rules.md"),
    );
    assert!(kilo.contains("doctor"), "kilo rules must mention doctor");
    assert!(kilo.contains("rgt gc"), "kilo rules must mention rgt gc");
    assert!(
        kilo.contains("number-format"),
        "kilo rules must mention --number-format"
    );
    assert_teaches_temporal_and_turtle(&kilo, "kilo rules");

    run(&home, &config_dir, false, true, "windsurf");
    let windsurf = read(&PathBuf::from(".windsurfrules"));
    assert!(
        windsurf.contains("doctor"),
        "windsurf rules must mention doctor"
    );
    assert!(
        windsurf.contains("rgt gc"),
        "windsurf rules must mention rgt gc"
    );
    assert!(
        windsurf.contains("number-format"),
        "windsurf rules must mention --number-format"
    );
    assert!(
        windsurf.contains("DATE_DIFF") && windsurf.contains("--format ttl"),
        "windsurf rules must mention DATE_DIFF and --format ttl"
    );
}

#[test]
fn codex_written_agents_md_teaches_full_feature_set() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "codex");
    let agents_md = read(&PathBuf::from("AGENTS.md"));
    assert!(
        agents_md.contains("doctor"),
        "codex AGENTS.md must mention doctor"
    );
    assert!(
        agents_md.contains("rgt gc"),
        "codex AGENTS.md must mention rgt gc"
    );
    assert!(
        agents_md.contains("number-format"),
        "codex AGENTS.md must mention --number-format"
    );
    assert!(agents_md.contains("rgt record <file>"));
    assert!(agents_md.contains("<!-- /RGT Integration -->"));
}

#[test]
fn copilot_cli_instructions_teach_full_feature_set() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, true, true, "copilot");
    let rules = read(&copilot_cli_config_dir(&home, &config_dir).join("AGENTS.md"));
    assert!(
        rules.contains("doctor"),
        "copilot CLI rules must mention doctor"
    );
    assert!(
        rules.contains("rgt gc"),
        "copilot CLI rules must mention rgt gc"
    );
    assert!(
        rules.contains("number-format"),
        "copilot CLI rules must mention --number-format"
    );
    assert!(rules.contains("rgt record <file>"));
    assert_teaches_temporal_and_turtle(&rules, "copilot CLI rules");
}

#[test]
fn copilot_writer_respects_global_and_project_scope() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Project scope: global = false
    let report = run(&home, &config_dir, false, true, "copilot");
    assert!(configured(&report).contains(&"copilot".to_string()));
    assert!(dir.path().join(".github/copilot-instructions.md").exists());
    assert!(dir.path().join(".github/hooks/rgt.json").exists());
    assert!(
        !dir.path().join(".vscode/settings.json").exists(),
        "project init must use dedicated .github/hooks/rgt.json instead of .vscode/settings.json"
    );
    assert!(
        !config_dir.join("Code/User/settings.json").exists(),
        "project init must not touch global user settings"
    );

    // Global scope: global = true
    let dir_global = tempdir().unwrap();
    std::env::set_current_dir(dir_global.path()).unwrap();
    let report_global = run(&home, &config_dir, true, true, "copilot");
    assert!(configured(&report_global).contains(&"copilot".to_string()));
    assert!(home.join(".copilot/hooks/rgt.json").exists());
    assert!(
        !dir_global
            .path()
            .join(".github/copilot-instructions.md")
            .exists(),
        "global init must not write project-local guidance"
    );
}

#[test]
fn gemini_and_vibe_writers_respect_project_scope() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Project scope: global = false
    run(&home, &config_dir, false, true, "gemini");
    assert!(
        dir.path().join(".gemini/settings.json").exists(),
        "project init must write project .gemini/settings.json"
    );
    assert!(
        !home.join(".gemini/settings.json").exists(),
        "project init must not write home .gemini/settings.json"
    );

    run(&home, &config_dir, false, true, "vibe");
    assert!(
        dir.path().join(".vibe/hooks.toml").exists(),
        "project init must write project .vibe/hooks.toml"
    );
    assert!(
        !home.join(".vibe/hooks.toml").exists(),
        "project init must not write home .vibe/hooks.toml"
    );
}

#[test]
fn guidance_agents_global_scope_writes_to_home() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    for agent in [
        "codex",
        "cursor",
        "windsurf",
        "cline",
        "antigravity",
        "kilocode",
    ] {
        run(&home, &config_dir, true, true, agent);
        // None of these should have written into CWD
        assert!(
            !dir.path().join(".cursor/rules/rgt.mdc").exists(),
            "{agent} global init must not write to CWD"
        );
        assert!(
            !dir.path().join(".windsurfrules").exists(),
            "{agent} global init must not write to CWD"
        );
        assert!(
            !dir.path().join(".clinerules/rgt.md").exists(),
            "{agent} global init must not write to CWD"
        );
        assert!(
            !dir.path()
                .join(".agents/rules/antigravity-rgt-rules.md")
                .exists(),
            "{agent} global init must not write to CWD"
        );
        assert!(
            !dir.path().join(".kilocode/rules/rgt-rules.md").exists(),
            "{agent} global init must not write to CWD"
        );
    }
}

#[test]
fn force_overwrites_conflicting_rules() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // 1. Initial init
    let report1 = run(&home, &config_dir, false, false, "cline");
    assert!(configured(&report1).contains(&"cline".to_string()));

    // 2. Re-run without force -> skipped (already current)
    let report2 = run(&home, &config_dir, false, false, "cline");
    assert!(skipped(&report2).contains(&"cline".to_string()));

    // 3. Re-run with force -> configured (forced overwrite)
    let report3 = run(&home, &config_dir, false, true, "cline");
    assert!(
        configured(&report3).contains(&"cline".to_string()),
        "force init must re-configure even when already current"
    );
    let cline_rules = dir.path().join(".clinerules/rgt.md");
    let content = read(&cline_rules);
    assert!(content.contains(rgt::hooks::glue::RGT_MARKER));
}

// ---------------------------------------------------------------------------
// US2: loud failures (T016) — malformed config is never silently overwritten
// ---------------------------------------------------------------------------

#[test]
fn malformed_json_fails_loudly_and_file_is_untouched() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let settings = home.join(".claude").join("settings.json");

    let malformed = "{ \"hooks\": {\n";
    write(&settings, malformed);

    let report = run(&home, &config_dir, true, true, "claude-code");
    let reason = report
        .outcomes
        .iter()
        .find_map(|o| match o {
            AgentOutcome::Failed { agent, reason, .. } if agent == "claude-code" => {
                Some(reason.clone())
            }
            _ => None,
        })
        .expect("claude-code must fail");
    assert!(
        reason.contains("settings.json"),
        "reason must name the file: {reason}"
    );
    assert_eq!(read(&settings), malformed, "file must be byte-identical");
}

#[test]
fn malformed_toml_fails_loudly() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let config = home.join(".hermes").join("config.toml");

    let malformed = "[plugins\nenabled = [\n";
    write(&config, malformed);

    let report = run(&home, &config_dir, true, true, "hermes");
    assert!(failed(&report).contains(&"hermes".to_string()));
    assert_eq!(read(&config), malformed);
}

#[test]
fn jsonc_with_comments_is_tolerated() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let settings = home.join(".claude").join("settings.json");

    write(
        &settings,
        "{\n  // keep me\n  \"permissions\": { \"defaultMode\": \"acceptEdits\" },\n}\n",
    );

    let report = run(&home, &config_dir, true, true, "claude-code");
    assert_eq!(configured(&report), vec!["claude-code".to_string()]);
    let content = read(&settings);
    assert!(content.contains("// keep me"), "comments preserved");
    assert!(content.contains("\"permissions\""));
    jsonc_parser::parse_to_value(&content, &Default::default()).expect("must parse as JSONC");
}

#[test]
fn partial_failure_still_configures_healthy_agents() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Claude trigger present but malformed; Gemini trigger present and healthy.
    write(&home.join(".claude").join("settings.json"), "{ broken");
    write(&home.join(".gemini").join("hooks.toml"), "");

    let report = run_none(&home, &config_dir, true, true);
    assert!(failed(&report).contains(&"claude-code".to_string()));
    assert!(configured(&report).contains(&"gemini".to_string()));
}

#[test]
fn backup_created_before_any_write_to_existing_file() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let settings = home.join(".claude").join("settings.json");

    write(&settings, "{\"permissions\": {}}");
    run(&home, &config_dir, true, false, "claude-code");

    let backup = settings.with_file_name("settings.json.rgt.bak");
    assert!(
        backup.exists(),
        "backup must exist before a write to an existing file"
    );
    assert_eq!(read(&backup), "{\"permissions\": {}}");
}

// ---------------------------------------------------------------------------
// US3: re-init safety (T021 contract-level) — idempotency & --force block
// ---------------------------------------------------------------------------

#[test]
fn rerun_without_force_is_idempotent_for_gemini_and_vibe() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, true, true, "gemini");
    let first_gemini = read(&home.join(".gemini").join("settings.json"));
    let report_gemini = run(&home, &config_dir, true, false, "gemini");
    assert!(skipped(&report_gemini).contains(&"gemini".to_string()));
    assert_eq!(
        read(&home.join(".gemini").join("settings.json")),
        first_gemini
    );

    run(&home, &config_dir, true, true, "vibe");
    let first_vibe = read(&home.join(".vibe").join("hooks.toml"));
    let report_vibe = run(&home, &config_dir, true, false, "vibe");
    assert!(skipped(&report_vibe).contains(&"vibe".to_string()));
    assert_eq!(read(&home.join(".vibe").join("hooks.toml")), first_vibe);
}

#[test]
fn rules_file_appends_once_not_duplicated() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "cline");
    let first = read(&PathBuf::from(".clinerules/rgt.md"));

    let report = run(&home, &config_dir, false, false, "cline");
    assert!(skipped(&report).contains(&"cline".to_string()));
    assert_eq!(read(&PathBuf::from(".clinerules/rgt.md")), first);
    assert_eq!(first.matches("## RGT Integration").count(), 1);
}

#[test]
fn force_replaces_rgt_block_preserving_user_content_below() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let rules_file = PathBuf::from(".clinerules/rgt.md");

    // RGT block (with end marker) followed by user-authored notes.
    write(
        &rules_file,
        "# User rules\n# More user rules\n## RGT Integration\nSTALE CONTENT\n<!-- /RGT Integration -->\n## My personal notes\nkeep me\n",
    );
    run(&home, &config_dir, false, true, "cline");
    let content = read(&rules_file);
    assert!(content.starts_with("# User rules\n"));
    assert!(content.contains("# More user rules\n"));
    assert!(!content.contains("STALE CONTENT"));
    assert!(
        content.contains("## My personal notes\nkeep me\n"),
        "notes below block must survive"
    );
    assert_eq!(content.matches("## RGT Integration").count(), 1);
    assert!(content.contains("rgt record <file>"));
}

#[test]
fn normal_init_repairs_a_recognized_old_instruction_block_with_backup() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let rules = PathBuf::from(".clinerules/rgt.md");
    let legacy = "# Team rules\n## RGT Integration\nold instructions\n<!-- /RGT Integration -->\n# Keep below\nuser text\n";
    write(&rules, legacy);

    let report = run(&home, &config_dir, false, false, "cline");
    assert!(configured(&report).contains(&"cline".to_string()));
    assert_eq!(read(&rules.with_file_name("rgt.md.rgt.bak")), legacy);
    let migrated = read(&rules);
    assert!(!migrated.contains("old instructions"));
    assert!(migrated.contains("# Team rules"));
    assert!(migrated.contains("# Keep below\nuser text"));
}

#[test]
fn force_on_legacy_block_without_end_marker_errors_and_untouches() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let rules_file = PathBuf::from(".clinerules/rgt.md");

    let legacy = "## RGT Integration\nSTALE CONTENT\nuser notes\n";
    write(&rules_file, legacy);

    let report = run(&home, &config_dir, false, true, "cline");
    let reason = report
        .outcomes
        .iter()
        .find_map(|o| match o {
            AgentOutcome::Failed { agent, reason, .. } if agent == "cline" => Some(reason.clone()),
            _ => None,
        })
        .expect("cline must fail on a legacy block");
    assert!(
        reason.contains("rgt.md"),
        "reason must name the file: {reason}"
    );
    assert!(reason.contains("end marker"));
    assert_eq!(
        read(&rules_file),
        legacy,
        "legacy block must be left untouched"
    );
}

#[test]
fn malformed_legacy_block_without_force_reports_conflict_and_is_not_modified() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let rules_file = PathBuf::from(".clinerules/rgt.md");

    let legacy = "## RGT Integration\nSTALE CONTENT\n";
    write(&rules_file, legacy);

    let report = run(&home, &config_dir, false, false, "cline");
    assert!(failed(&report).contains(&"cline".to_string()));
    assert_eq!(read(&rules_file), legacy);
}

#[test]
fn plugin_file_with_unknown_ownership_is_preserved_even_with_force() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let plugin_file = PathBuf::from(".opencode").join("plugins").join("rgt.ts");

    write(&plugin_file, "// user-authored plugin\n");
    let report = run(&home, &config_dir, false, false, "opencode");
    assert!(failed(&report).contains(&"opencode".to_string()));
    assert_eq!(read(&plugin_file), "// user-authored plugin\n");

    let forced = run(&home, &config_dir, false, true, "opencode");
    assert!(failed(&forced).contains(&"opencode".to_string()));
    assert_eq!(read(&plugin_file), "// user-authored plugin\n");
}

// ---------------------------------------------------------------------------
// Auto-detection + one-command setup (US2)
// ---------------------------------------------------------------------------

#[test]
fn init_no_agent_configures_all_detected() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Emulate several agents installed via their triggers.
    write(&home.join(".claude").join("settings.json"), "{}");
    write(&home.join(".vibe").join("hooks.toml"), "");
    write(&PathBuf::from(".kilocode").join("rules").join("x"), "");
    write(&PathBuf::from(".clinerules/rgt.md"), "# rules\n");
    write(
        &config_dir.join("Code").join("User").join("settings.json"),
        "{\"github.copilot.enable\": true}",
    );

    let report = run_none(&home, &config_dir, false, true);
    let c = configured(&report);
    for agent in ["claude-code", "vibe", "kilocode", "cline", "copilot"] {
        assert!(c.contains(&agent.to_string()), "missing {}", agent);
    }
}

#[test]
fn init_no_agent_with_nothing_detected_reports_empty() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    let report = run_none(&home, &config_dir, false, true);
    assert!(report.is_empty());
}

// ---------------------------------------------------------------------------
// Agent name validation (FR-001)
// ---------------------------------------------------------------------------

#[test]
fn aliases_resolve_to_canonical_names() {
    assert_eq!(resolve_agent_name("claude").as_deref(), Some("claude-code"));
    assert_eq!(
        resolve_agent_name("claude-code").as_deref(),
        Some("claude-code")
    );
    assert_eq!(resolve_agent_name("roo-code").as_deref(), Some("roo-code"));
    assert_eq!(resolve_agent_name("roo").as_deref(), Some("roo-code"));
    assert_eq!(resolve_agent_name("cline").as_deref(), Some("cline"));
    assert_eq!(resolve_agent_name("kilo").as_deref(), Some("kilocode"));
    assert_eq!(resolve_agent_name("kilocode").as_deref(), Some("kilocode"));
    assert_eq!(resolve_agent_name("nonexistent"), None);
}

#[test]
fn direct_hook_fallback_commands_are_generated_for_unix_and_windows() {
    use rgt::hooks::installer::direct_hook_command_for_platform;
    let path = PathBuf::from("/Users/example path/rgt");
    let unix = direct_hook_command_for_platform(&path, "post", "codex", false);
    assert!(unix.contains("'/Users/example path/rgt' hook post --agent codex --rgt-managed"));
    assert!(unix.contains("mktemp -d"));
    assert!(unix.contains("sleep 0.8"));
    assert!(unix.contains("timed-out"));
    assert!(unix.contains("kill -KILL"));
    assert!(unix.contains("cat \"$_rgt_tmp/stdout\""));
    assert!(unix.ends_with("2>/dev/null || true"));
    let windows = direct_hook_command_for_platform(
        Path::new("C:\\Program Files\\RGT\\rgt.exe"),
        "post",
        "codex",
        true,
    );
    assert!(
        windows.starts_with("powershell.exe -NoLogo -NoProfile -NonInteractive -EncodedCommand ")
    );
    let encoded = windows.split_whitespace().last().unwrap();
    let script = String::from_utf16_lossy(
        &base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap()
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    );
    assert!(script.contains("FileName='C:\\Program Files\\RGT\\rgt.exe'"));
    assert!(script.contains("Arguments='hook post --agent codex --rgt-managed'"));
    assert!(script.contains("catch { } finally {"));
    assert!(script.ends_with("exit 0"));
    assert!(script.contains("Stopwatch]::StartNew()"));
    assert!(script.contains("CopyToAsync($p.StandardInput.BaseStream,81920,$cts.Token)"));
    assert!(script.contains("WaitForExit([int]$remaining)"));
    assert!(script.contains("$p.Kill()"));
    assert!(script.contains("$p.WaitForExit(50)"));
    assert!(script.contains("[Console]::Out.Write($stdoutTask.Result)"));
    assert!(!script.contains("[Console]::OpenStandardInput().CopyTo("));
    assert!(!script.contains("$stdoutTask.Wait()"));
    assert!(!script.contains("$p.WaitForExit()"));

    let windows_special = direct_hook_command_for_platform(
        Path::new("C:\\Program Files\\RGT\\%TEMP%! 'quoted' $value.exe"),
        "post",
        "codex",
        true,
    );
    let encoded = windows_special.split_whitespace().last().unwrap();
    let special_script = String::from_utf16_lossy(
        &base64::engine::general_purpose::STANDARD
            .decode(encoded)
            .unwrap()
            .chunks_exact(2)
            .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
            .collect::<Vec<_>>(),
    );
    assert!(
        special_script.contains("FileName='C:\\Program Files\\RGT\\%TEMP%! ''quoted'' $value.exe'")
    );
    assert!(special_script.contains("catch { } finally {"));
    assert!(special_script.ends_with("exit 0"));
}

#[test]
fn vibe_init_registration_is_current_in_doctor_and_idempotent() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let executable = std::env::current_exe().unwrap();

    let first = detect_and_configure_hooks_with_config_and_exe(
        &home,
        &config_dir,
        true,
        false,
        Some("vibe"),
        &executable,
    )
    .unwrap();
    assert_eq!(configured(&first), vec!["vibe".to_string()]);
    let hooks_path = home.join(".vibe/hooks.toml");
    let installed = read(&hooks_path);
    assert!(inspect_command_text(&installed).contains("hook post --agent vibe"));

    let registrations = rgt::hooks::registration::inspect_local_registrations(&home, &config_dir);
    let vibe = registrations
        .iter()
        .find(|registration| registration.surface_id == "vibe")
        .unwrap();
    assert_eq!(
        vibe.health,
        rgt::hooks::registration::RegistrationHealth::Active
    );
    assert_eq!(
        vibe.capture_tier,
        rgt::hooks::registration::CaptureTier::ConfiguredUnverified
    );
    assert!(vibe
        .event_phases
        .contains(&rgt::hooks::registration::EventPhase::After));

    let second = detect_and_configure_hooks_with_config_and_exe(
        &home,
        &config_dir,
        true,
        false,
        Some("vibe"),
        &executable,
    )
    .unwrap();
    assert_eq!(read(&hooks_path), installed);
    assert!(
        second.outcomes.iter().any(|outcome| matches!(
            outcome,
            AgentOutcome::AlreadyCurrent { agent, .. } if agent == "vibe"
        )),
        "second initialization should report already current: {:?}",
        second.outcomes
    );
}

#[cfg(unix)]
#[test]
fn direct_hook_command_safely_quotes_shell_expansion_characters_and_fails_open() {
    use rgt::hooks::installer::direct_hook_command_for_platform;
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    let dir = tempdir().unwrap();
    let marker = dir.path().join("expanded");
    let executable = dir.path().join("rgt $HOME `touch expanded`; 'quoted'");
    std::fs::write(&executable, "#!/bin/sh\nprintf 'hook-output'\n").unwrap();
    let mut permissions = std::fs::metadata(&executable).unwrap().permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&executable, permissions).unwrap();

    let command = direct_hook_command_for_platform(&executable, "post", "codex", false);
    let output = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"hook-output");
    assert!(
        !marker.exists(),
        "quoted path must not execute shell substitutions"
    );

    let missing = direct_hook_command_for_platform(
        &dir.path().join("missing $HOME `false`; 'rgt'"),
        "post",
        "codex",
        false,
    );
    let output = Command::new("sh")
        .arg("-c")
        .arg(missing)
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(output.status.success(), "a missing CLI must fail open");

    // Piped stdin reaches background child and closed fd 0 fails open without leaking TMPDIR.
    let echo_stdin = dir.path().join("echo_stdin.sh");
    std::fs::write(&echo_stdin, "#!/bin/sh\nprintf '%s' \"$(cat)\"\n").unwrap();
    let mut perms = std::fs::metadata(&echo_stdin).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&echo_stdin, perms).unwrap();

    let tmp_root = dir.path().join("tmp");
    std::fs::create_dir_all(&tmp_root).unwrap();
    let piped_cmd = direct_hook_command_for_platform(&echo_stdin, "post", "codex", false);
    let mut piped_child = Command::new("sh")
        .args(["-c", &piped_cmd])
        .current_dir(dir.path())
        .env("TMPDIR", &tmp_root)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        piped_child
            .stdin
            .take()
            .unwrap()
            .write_all(b"stdin-payload-ok")
            .unwrap();
    }
    let piped_out = piped_child.wait_with_output().unwrap();
    assert!(piped_out.status.success());
    assert_eq!(piped_out.stdout, b"stdin-payload-ok");
    assert_eq!(std::fs::read_dir(&tmp_root).unwrap().count(), 0);

    let closed_fd_out = Command::new("sh")
        .args(["-c", &format!("{piped_cmd} <&-")])
        .current_dir(dir.path())
        .env("TMPDIR", &tmp_root)
        .output()
        .unwrap();
    assert!(
        closed_fd_out.status.success(),
        "closed fd 0 must exit 0 in posix_direct_hook_command"
    );
    assert!(
        closed_fd_out.stderr.is_empty(),
        "closed fd 0 must not emit stderr: {}",
        String::from_utf8_lossy(&closed_fd_out.stderr)
    );
    assert_eq!(
        std::fs::read_dir(&tmp_root).unwrap().count(),
        0,
        "closed fd 0 must not leak TMPDIR subdirs"
    );

    let cline_script = dir.path().join("ClinePostToolUse");
    std::fs::write(
        &cline_script,
        rgt::hooks::glue::cline_posix_hook(&echo_stdin.to_string_lossy()),
    )
    .unwrap();
    let mut cperms = std::fs::metadata(&cline_script).unwrap().permissions();
    cperms.set_mode(0o755);
    std::fs::set_permissions(&cline_script, cperms).unwrap();
    let cline_closed_out = Command::new("sh")
        .args(["-c", "\"$1\" <&-", "sh", &cline_script.to_string_lossy()])
        .current_dir(dir.path())
        .output()
        .unwrap();
    assert!(
        cline_closed_out.status.success(),
        "cline_posix_hook with closed fd 0 must exit 0"
    );
    assert!(
        cline_closed_out.stderr.is_empty(),
        "cline_posix_hook with closed fd 0 must not emit stderr: {}",
        String::from_utf8_lossy(&cline_closed_out.stderr)
    );
}

#[test]
fn opencode_legacy_plugin_is_backed_up_migrated_and_idempotent() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let legacy_plugin = dir.path().join(".opencode/plugin/rgt.ts");
    let plugin = dir.path().join(".opencode/plugins/rgt.ts");
    let legacy = r#"import { plugin } from "@opencode-ai/plugin";
export const rgt = plugin("rgt", { tool: { execute: { after: async (args) => {
  spawnSync("/old/rgt", ["hook", "post", "--agent", "opencode"]);
}}}});
"#;
    write(&legacy_plugin, legacy);

    let first = run(&home, &config_dir, false, false, "opencode");
    assert_eq!(configured(&first), vec!["opencode"]);
    assert!(
        matches!(first.outcomes.as_slice(), [AgentOutcome::Migrated { backups, .. }] if backups == &vec![PathBuf::from(".opencode/plugin/rgt.ts.rgt.bak")])
    );
    assert_eq!(read(&legacy_plugin.with_extension("ts.rgt.bak")), legacy);
    assert!(!legacy_plugin.exists());
    assert!(read(&plugin).contains("RGT-managed integration"));
    assert!(read(&plugin).contains("--rgt-managed"));

    let installed = read(&plugin);
    let second = run(&home, &config_dir, false, false, "opencode");
    assert_eq!(skipped(&second), vec!["opencode"]);
    assert_eq!(read(&plugin), installed);
}

#[test]
fn native_json_surface_migrations_keep_unrelated_settings_and_are_idempotent() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let cases = [
        (
            "claude-code",
            home.join(".claude/settings.json"),
            serde_json::json!({"settings":{"keep":true},"hooks":{"PostToolUse":[{"hooks":[{"type":"command","command":"\"/old/rgt\" hook post --agent claude-code"}]}]}}),
        ),
        (
            "cursor",
            home.join(".cursor/hooks.json"),
            serde_json::json!({"settings":{"keep":true},"hooks":{"postToolUse":[{"command":"\"/old/rgt\" hook post --agent cursor"}]}}),
        ),
        (
            "copilot",
            copilot_user_settings(&config_dir),
            serde_json::json!({"settings":{"keep":true},"github.copilot.chat.hooks":{"PostToolUse":[{"hooks":[{"type":"command","command":"\"/old/rgt\" hook post --agent copilot"}]}]}}),
        ),
        (
            "windsurf",
            windsurf_user_hooks_json(&home),
            serde_json::json!({"settings":{"keep":true},"hooks":{"post_read_code":[{"command":"\"/old/rgt\" hook post --agent windsurf"}]}}),
        ),
    ];

    for (agent, path, legacy) in cases {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original = serde_json::to_string_pretty(&legacy).unwrap();
        std::fs::write(&path, &original).unwrap();

        let first = run(&home, &config_dir, true, false, agent);
        let expected_backup = PathBuf::from(format!("{}.rgt.bak", path.display()));
        assert!(
            matches!(
                first.outcomes.as_slice(),
                [AgentOutcome::Migrated { backups, .. }]
                    if backups == &vec![expected_backup.clone()]
            ),
            "{agent}: {:?}",
            first.outcomes
        );
        let upgraded: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(upgraded["settings"]["keep"], true, "{agent}");
        let expected_callbacks = if agent == "copilot" { 0 } else { 1 };
        assert_eq!(
            count_managed_commands(&upgraded),
            expected_callbacks,
            "{agent}"
        );
        assert_eq!(
            std::fs::read_to_string(&expected_backup).unwrap(),
            original,
            "{agent}"
        );

        let second = run(&home, &config_dir, true, false, agent);
        assert!(
            matches!(
                second.outcomes.as_slice(),
                [AgentOutcome::AlreadyCurrent { .. }]
            ),
            "{agent}: {:?}",
            second.outcomes
        );
    }
}

#[test]
fn plugin_with_ambiguous_ownership_is_preserved_even_with_force() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let plugin = dir.path().join(".pi/extensions/rgt.ts");
    let foreign = "// user-owned plugin\nexport const extension = { name: \"custom\" };\n";
    write(&plugin, foreign);

    let report = run(&home, &config_dir, false, true, "pi");
    assert_eq!(failed(&report), vec!["pi"]);
    assert!(
        matches!(report.outcomes.as_slice(), [AgentOutcome::Conflict { artifact: Some(path), backup: None, .. }] if path == &PathBuf::from(".pi/extensions/rgt.ts"))
    );
    assert_eq!(read(&plugin), foreign);
    assert!(!plugin.with_extension("ts.rgt.bak").exists());
}

#[test]
fn valid_agent_names_has_16_spellings() {
    let names = valid_agent_names();
    assert_eq!(names.len(), 16);
    for n in [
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
    ] {
        assert!(names.contains(&n), "missing {}", n);
    }
}

#[test]
fn unknown_agent_configures_nothing() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    let report = detect_and_configure_hooks_with_config_and_exe(
        &home,
        &config_dir,
        true,
        true,
        Some("nope"),
        &injected_exe(),
    )
    .unwrap();
    assert!(report.is_empty());
}

// ---------------------------------------------------------------------------
// Fail-open guards: glue invokes only the CLI and never errors
// ---------------------------------------------------------------------------

fn assert_thin_glue(content: &str, agent: &str) {
    assert!(content.contains("hook"), "missing hook subcommand");
    assert!(content.contains("post"), "missing post subcommand");
    assert!(content.contains("--agent"), "missing --agent flag");
    assert!(content.contains(agent), "missing agent {}", agent);
    assert!(
        content.contains("catch") || content.contains("except"),
        "missing fail-open guard"
    );
}

#[test]
fn glue_templates_are_thin_delegates() {
    let opencode = rgt::hooks::glue::opencode_plugin("/usr/local/bin/rgt");
    let pi = rgt::hooks::glue::pi_extension("/usr/local/bin/rgt");
    let hermes = rgt::hooks::glue::hermes_plugin("/usr/local/bin/rgt");
    assert_thin_glue(&opencode, "opencode");
    assert_thin_glue(&pi, "pi");
    assert_thin_glue(&hermes, "hermes");
    assert!(opencode.contains("timeout: 800"));
    assert!(pi.contains("timeout: 800"));
    assert!(hermes.contains("timeout=0.8"));
}

// ---------------------------------------------------------------------------
// 023: non-text-source capture instruction (T005/T007/T009)
// ---------------------------------------------------------------------------

const NON_TEXT_ANCHOR: &str = "Recording Values When Automatic Capture Is Unavailable";

fn count_anchor(path: &Path, anchor: &str) -> usize {
    match std::fs::read_to_string(path) {
        Ok(content) => content.matches(anchor).count(),
        Err(_) => 0,
    }
}

#[test]
fn instructions_carry_non_text_source_instruction_once() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // codex, windsurf, cline, antigravity, kilocode (project-scoped rules files)
    run(&home, &config_dir, false, true, "codex");
    run(&home, &config_dir, false, true, "windsurf");
    run(&home, &config_dir, false, true, "cline");
    run(&home, &config_dir, false, true, "antigravity");
    run(&home, &config_dir, false, true, "kilocode");
    // copilot CLI and vibe (home-scoped instructions files)
    run(&home, &config_dir, true, true, "copilot");
    run(&home, &config_dir, true, true, "vibe");

    let cases: Vec<(PathBuf, &str)> = vec![
        (PathBuf::from("AGENTS.md"), "codex"),
        (PathBuf::from(".windsurfrules"), "windsurf"),
        (PathBuf::from(".clinerules/rgt.md"), "cline"),
        (
            PathBuf::from(".agents/rules/antigravity-rgt-rules.md"),
            "antigravity",
        ),
        (PathBuf::from(".kilocode/rules/rgt-rules.md"), "kilocode"),
        (
            copilot_cli_config_dir(&home, &config_dir).join("AGENTS.md"),
            "copilot CLI",
        ),
        (home.join(".vibe/AGENTS.md"), "vibe"),
    ];

    for (path, agent) in cases {
        let content = read(&path);
        assert_eq!(
            count_anchor(&path, NON_TEXT_ANCHOR),
            1,
            "{} must contain the non-text instruction exactly once:\n{}",
            agent,
            content
        );
        assert!(
            content.contains("does not prove automatic capture"),
            "{} must distinguish local setup from automatic capture:\n{}",
            agent,
            content
        );
    }
}

#[test]
fn claude_code_writes_claude_md_with_instruction() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // Project scope.
    run(&home, &config_dir, false, true, "claude-code");
    let project_md = PathBuf::from("CLAUDE.md");
    assert_eq!(count_anchor(&project_md, NON_TEXT_ANCHOR), 1);

    // Global scope.
    run(&home, &config_dir, true, true, "claude-code");
    let global_md = home.join(".claude").join("CLAUDE.md");
    assert_eq!(count_anchor(&global_md, NON_TEXT_ANCHOR), 1);

    // Idempotent re-run without force.
    run(&home, &config_dir, false, false, "claude-code");
    assert_eq!(count_anchor(&project_md, NON_TEXT_ANCHOR), 1);
}

#[test]
fn claude_code_force_preserves_user_claude_md_content() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    write(
        &PathBuf::from("CLAUDE.md"),
        "# Project memory\nuser notes\n",
    );
    run(&home, &config_dir, false, true, "claude-code");
    let content = read(&PathBuf::from("CLAUDE.md"));
    assert!(
        content.contains("# Project memory\nuser notes\n"),
        "user content must survive:\n{}",
        content
    );
    assert!(content.contains(NON_TEXT_ANCHOR));
}

#[test]
fn unverified_surfaces_get_loadable_guidance_without_automatic_capture_claims() {
    use rgt::hooks::registration::{inspect_local_guidance, GuidanceHealth, RegistrationScope};
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    run(&home, &config_dir, false, true, "cursor");
    run(&home, &config_dir, true, true, "gemini");
    run(&home, &config_dir, false, true, "copilot");
    for path in [
        PathBuf::from(".cursor/rules/rgt.mdc"),
        home.join(".gemini/GEMINI.md"),
        PathBuf::from(".github/copilot-instructions.md"),
    ] {
        assert_eq!(
            count_anchor(&path, NON_TEXT_ANCHOR),
            1,
            "{}",
            path.display()
        );
    }
    let inspected = inspect_local_guidance(&home, &config_dir);
    for (surface, scope) in [
        ("cursor", RegistrationScope::Project),
        ("gemini", RegistrationScope::User),
        ("copilot-chat", RegistrationScope::Project),
        ("copilot-cli", RegistrationScope::User),
    ] {
        let guidance = inspected.iter().find(|g| g.surface_id == surface).unwrap();
        assert_eq!(guidance.health, GuidanceHealth::Usable, "{surface}");
        assert_eq!(guidance.scope, scope, "{surface}");
    }
    assert!(read(Path::new(".cursor/rules/rgt.mdc")).contains("alwaysApply: true"));
    let cli_md = copilot_cli_config_dir(&home, &config_dir).join("AGENTS.md");
    assert_eq!(
        count_anchor(&cli_md, NON_TEXT_ANCHOR),
        1,
        "Copilot CLI AGENTS.md is in scope"
    );
    let chat_settings = config_dir.join("Code").join("User").join("settings.json");
    assert_eq!(
        count_anchor(&chat_settings, NON_TEXT_ANCHOR),
        0,
        "guidance belongs in the documented project instruction file"
    );
    run(&home, &config_dir, false, true, "cursor");
    assert_eq!(
        count_anchor(Path::new(".cursor/rules/rgt.mdc"), NON_TEXT_ANCHOR),
        1
    );
}

#[test]
fn instruction_only_installers_create_complete_guidance_at_local_load_paths() {
    use rgt::hooks::registration::{inspect_local_guidance, GuidanceHealth};

    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    for agent in ["cline", "roo-code", "antigravity", "kilocode"] {
        assert!(failed(&run(&home, &config_dir, false, true, agent)).is_empty());
    }
    let inspected = inspect_local_guidance(&home, &config_dir);
    for surface in ["cline", "roo-code", "antigravity", "kilocode"] {
        assert_eq!(
            inspected
                .iter()
                .find(|g| g.surface_id == surface)
                .unwrap()
                .health,
            GuidanceHealth::Usable,
            "{surface}"
        );
    }
}

#[test]
fn cursor_does_not_replace_an_unowned_rule_or_write_hooks_on_conflict() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");
    let rule = Path::new(".cursor/rules/rgt.mdc");
    write(rule, "---\nalwaysApply: false\n---\nUser rule\n");
    let report = run(&home, &config_dir, false, true, "cursor");
    assert_eq!(failed(&report), vec!["cursor"]);
    assert_eq!(read(rule), "---\nalwaysApply: false\n---\nUser rule\n");
    assert!(!Path::new(".cursor/hooks.json").exists());
}

// ---------------------------------------------------------------------------
// 028 / US4 (T013): restart reminder gating
// ---------------------------------------------------------------------------

#[test]
fn restart_reminder_true_when_any_hook_configured() {
    let report = InstallReport {
        outcomes: vec![AgentOutcome::Configured {
            agent: "codex".into(),
            artifact: PathBuf::from("AGENTS.md"),
            backups: vec![],
        }],
    };
    assert!(rgt::cli::needs_restart_reminder(&report));
}

#[test]
fn restart_reminder_true_when_a_hook_was_migrated() {
    let report = InstallReport {
        outcomes: vec![AgentOutcome::Migrated {
            agent: "codex".into(),
            artifact: PathBuf::from(".codex/hooks.json"),
            backups: vec![PathBuf::from(".codex/hooks.json.rgt.bak")],
        }],
    };
    assert!(rgt::cli::needs_restart_reminder(&report));
}

#[test]
fn restart_reminder_false_when_all_skipped() {
    let report = InstallReport {
        outcomes: vec![
            AgentOutcome::AlreadyCurrent {
                agent: "codex".into(),
                artifact: PathBuf::from("hooks.json"),
            },
            AgentOutcome::AlreadyCurrent {
                agent: "cursor".into(),
                artifact: PathBuf::from("hooks.json"),
            },
        ],
    };
    assert!(!rgt::cli::needs_restart_reminder(&report));
}

#[test]
fn claude_and_cursor_strip_legacy_pre_tool_hooks_with_backup() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    let claude_settings = home.join(".claude/settings.json");
    let claude_legacy = r#"{
  "hooks": {
    "PostToolUse": [{ "matcher": "Read|Edit|Write|Bash", "hooks": [{ "type": "command", "command": "\"/old/rgt\" hook post --agent claude-code --rgt-managed" }] }],
    "PreToolUse": [{ "matcher": "Read|Edit|Write|Bash", "hooks": [{ "type": "command", "command": "\"/old/rgt\" hook pre --agent claude-code --rgt-managed" }] }]
  }
}"#;
    write(&claude_settings, claude_legacy);

    let cursor_hooks = home.join(".cursor/hooks.json");
    let cursor_legacy = r#"{
  "version": 1,
  "hooks": {
    "preToolUse": [{ "matcher": "Shell", "command": "\"/old/rgt\" hook pre --agent cursor --rgt-managed" }],
    "postToolUse": [{ "matcher": "Shell", "command": "\"/old/rgt\" hook post --agent cursor --rgt-managed" }]
  }
}"#;
    write(&cursor_hooks, cursor_legacy);

    let cr = run(&home, &config_dir, true, false, "claude-code");
    assert!(matches!(
        cr.outcomes.as_slice(),
        [AgentOutcome::Migrated { .. }]
    ));
    assert!(claude_settings
        .with_file_name("settings.json.rgt.bak")
        .exists());
    let claude_after: serde_json::Value = serde_json::from_str(&read(&claude_settings)).unwrap();
    assert!(claude_after["hooks"].get("PreToolUse").is_none());
    assert_eq!(
        claude_after["hooks"]["PostToolUse"][0]["matcher"],
        "Read|Bash"
    );

    let cur = run(&home, &config_dir, true, false, "cursor");
    assert!(matches!(
        cur.outcomes.as_slice(),
        [AgentOutcome::Migrated { .. }]
    ));
    assert!(cursor_hooks.with_file_name("hooks.json.rgt.bak").exists());
    let cursor_after: serde_json::Value = serde_json::from_str(&read(&cursor_hooks)).unwrap();
    assert!(cursor_after["hooks"].get("preToolUse").is_none());
    assert_eq!(
        cursor_after["hooks"]["postToolUse"][0]["matcher"],
        "Shell|Read"
    );
}

#[test]
fn us3_cline_native_hooks_migration_and_conflicts_and_antigravity_global_paths() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // 1. Cline POSIX and Windows glue framing checks
    let posix = rgt::hooks::glue::cline_posix_hook("/usr/local/bin/rgt");
    assert!(posix.contains("#!/bin/sh"));
    assert!(posix.contains("sleep 0.8"));
    assert!(posix.contains("--agent cline --rgt-managed"));
    assert!(posix.trim_end().ends_with("exit 0"));

    let win = rgt::hooks::glue::cline_windows_hook("C:\\RGT\\rgt.exe");
    assert!(win.contains("ElapsedMilliseconds -lt 800"));
    assert!(win.contains("hook post --agent cline --rgt-managed"));
    assert!(win.trim_end().ends_with("exit 0"));

    // 2. RGT-only regular `.clinerules` file migrates cleanly with backup
    let legacy_file = dir.path().join(".clinerules");
    let legacy_content = "## RGT Integration\nold content\n<!-- /RGT Integration -->\n";
    write(&legacy_file, legacy_content);

    let cline_mig = run(&home, &config_dir, false, false, "cline");
    assert!(configured(&cline_mig).contains(&"cline".to_string()));
    assert!(dir.path().join(".clinerules.rgt.bak").exists());
    assert!(legacy_file.is_dir());
    let hook_file = rgt::hooks::paths::cline_hook_path(&home, false);
    assert!(hook_file.exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&hook_file).unwrap().permissions().mode();
        assert_ne!(mode & 0o111, 0, "POSIX Cline hook must be executable");
    }

    // 3. Custom non-RGT hook script is preserved as Conflict
    let custom_script = "#!/bin/sh\necho user-hook\n";
    write(&hook_file, custom_script);
    let conflict = run(&home, &config_dir, false, true, "cline");
    assert_eq!(failed(&conflict), vec!["cline"]);
    assert_eq!(read(&hook_file), custom_script);

    // 4. User-owned regular `.clinerules` file in a separate dir yields Conflict untouched
    let dir2 = tempdir().unwrap();
    let _g2 = std::env::set_current_dir(dir2.path());
    let home2 = dir2.path().join("home");
    let cfg2 = dir2.path().join("config");
    let user_rules = dir2.path().join(".clinerules");
    write(&user_rules, "# Team custom cline rules\nkeep me\n");
    let clash = run(&home2, &cfg2, false, true, "cline");
    assert!(matches!(
        clash.outcomes.as_slice(),
        [AgentOutcome::Conflict { .. }]
    ));
    assert_eq!(read(&user_rules), "# Team custom cline rules\nkeep me\n");

    // 5. Antigravity global init writes `~/.gemini/config/hooks.json` & `~/.gemini/config/rules/`
    // and cleans up legacy `~/.agents/rules/antigravity-rgt-rules.md`.
    let legacy_ag = home2.join(".agents/rules/antigravity-rgt-rules.md");
    write(
        &legacy_ag,
        "# RGT Integration\nold global\n<!-- /RGT Integration -->\n",
    );
    let ag = run(&home2, &cfg2, true, false, "antigravity");
    assert!(configured(&ag).contains(&"antigravity".to_string()));
    assert!(!legacy_ag.exists());
    assert!(legacy_ag
        .with_file_name("antigravity-rgt-rules.md.rgt.bak")
        .exists());
    let ag_hooks: serde_json::Value =
        serde_json::from_str(&read(&home2.join(".gemini/config/hooks.json"))).unwrap();
    assert!(ag_hooks["rgt"].get("SessionStart").is_none());
    assert!(ag_hooks["rgt"]["PostToolUse"][0]["matcher"]
        .as_str()
        .unwrap()
        .contains("view_file"));
    assert!(home2
        .join(".gemini/config/rules/antigravity-rgt-rules.md")
        .exists());
}

#[test]
fn gemini_flat_after_tool_migrates_in_place_to_nested_matcher_with_backup() {
    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    let gemini_settings = dir.path().join(".gemini/settings.json");
    let flat_legacy = r#"{
  "theme": "dark",
  "hooks": {
    "AfterTool": [
      { "type": "command", "command": "\"/old/rgt\" hook post --agent gemini --rgt-managed" }
    ]
  }
}"#;
    write(&gemini_settings, flat_legacy);

    let report = run(&home, &config_dir, false, false, "gemini");
    assert!(
        matches!(report.outcomes.as_slice(), [AgentOutcome::Migrated { .. }]),
        "expected Migrated outcome, got {:?}",
        report.outcomes
    );
    assert!(gemini_settings
        .with_file_name("settings.json.rgt.bak")
        .exists());
    let after: serde_json::Value = serde_json::from_str(&read(&gemini_settings)).unwrap();
    assert_eq!(after["theme"], "dark");
    assert_eq!(
        after["hooks"]["AfterTool"][0]["matcher"],
        "read_file|run_shell_command"
    );
    assert_eq!(
        after["hooks"]["AfterTool"][0]["hooks"][0]["type"],
        "command"
    );
    let cmd = after["hooks"]["AfterTool"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    assert_eq!(
        rgt::hooks::editor::rgt_hook_identity(cmd),
        Some(("gemini".to_string(), "post".to_string()))
    );
    assert!(rgt::hooks::editor::hook_command_is_managed(cmd));
}

#[cfg(unix)]
#[test]
fn cline_chmod_only_does_not_report_missing_backup_and_antigravity_strip_preserves_newlines() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempdir().unwrap();
    let _guard = set_cwd(dir.path());
    let home = dir.path().join("home");
    let config_dir = dir.path().join("config");

    // 1. Cline chmod-only repair must not report a nonexistent .rgt.bak file
    run(&home, &config_dir, false, false, "cline");
    let hook_file = rgt::hooks::paths::cline_hook_path(&home, false);
    std::fs::set_permissions(&hook_file, std::fs::Permissions::from_mode(0o644)).unwrap();
    let chmod_report = run(&home, &config_dir, false, false, "cline");
    match chmod_report.outcomes.as_slice() {
        [AgentOutcome::Migrated { backups, .. }] => {
            assert!(
                backups.is_empty(),
                "chmod-only repair must not invent a nonexistent .rgt.bak path: {backups:?}"
            );
        }
        other => panic!("expected Migrated outcome on chmod repair, got {other:?}"),
    }
    let repaired_mode = std::fs::metadata(&hook_file).unwrap().permissions().mode();
    assert_ne!(repaired_mode & 0o111, 0);

    // 2. Antigravity global legacy strip preserves newline between user text above and below block
    let legacy_ag = home.join(".agents/rules/antigravity-rgt-rules.md");
    write(
        &legacy_ag,
        "User line above\n\n# RGT Integration\nold global\n<!-- /RGT Integration -->\n\nUser line below\n",
    );
    run(&home, &config_dir, true, false, "antigravity");
    let stripped = read(&legacy_ag);
    assert_eq!(stripped, "User line above\n\nUser line below\n");
}

#[test]
fn restart_reminder_false_when_empty_report() {
    let report = InstallReport::default();
    assert!(!rgt::cli::needs_restart_reminder(&report));
}
