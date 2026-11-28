use rgt::hooks::editor::{
    jsonc_hook_callbacks, jsonc_merge_hook_entries, jsonc_remove_rgt_hook_entries,
    text_replace_block, toml_ensure_array_value, toml_ensure_table_entry,
    toml_ensure_vibe_post_tool, toml_ensure_vibe_pre_tool, toml_remove_array_value,
    toml_remove_vibe_pre_tool, yaml_ensure_list_value, yaml_read_list_values,
};
use serde_json::json;

fn rgt_group(command: &str) -> serde_json::Value {
    json!({
        "matcher": "",
        "hooks": [{ "type": "command", "command": command }]
    })
}

fn claude_desired() -> serde_json::Value {
    json!({
        "hooks": {
            "PostToolUse": [rgt_group("rgt hook post")],
            "PreToolUse": [rgt_group("rgt hook pre")],
        }
    })
}

// (a) JSONC merge preserves unrelated content byte-for-byte incl. comments/trailing commas
#[test]
fn jsonc_merge_preserves_foreign_groups_comments_and_trailing_commas() {
    let input = r#"{
  // RTK's own hook group — must survive
  "hooks": {
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "rtk hook post" }] },
    ],
  },
  "keybindings": { "esc": "stop" },
}
"#;
    let (out, changed) = jsonc_merge_hook_entries(input, &claude_desired()).unwrap();
    assert!(changed);
    assert!(out.contains("// RTK's own hook group — must survive"));
    assert!(out.contains("\"matcher\": \"Bash\""));
    assert!(out.contains("\"rtk hook post\""));
    assert!(out.contains("\"keybindings\": { \"esc\": \"stop\" }"));
    assert!(out.contains("\"rgt hook post\""));
    assert!(out.contains("\"rgt hook pre\""));
    // untouched prefix byte-for-byte
    assert!(out.starts_with("{\n  // RTK's own hook group — must survive\n"));
    // output is valid JSONC (re-parse tolerantly)
    jsonc_parser::parse_to_value(&out, &Default::default()).expect("output must parse as JSONC");
}

// (a) idempotent: second run changes nothing
#[test]
fn jsonc_merge_is_idempotent_after_first_edit() {
    let input = r#"{
  // comment
  "hooks": {
    "PostToolUse": [ { "matcher": "", "hooks": [{ "type": "command", "command": "rgt hook post" }] } ],
  },
}
"#;
    let (out, changed) = jsonc_merge_hook_entries(input, &claude_desired()).unwrap();
    assert!(changed);
    let (out2, changed2) = jsonc_merge_hook_entries(&out, &claude_desired()).unwrap();
    assert!(!changed2, "second merge must be a no-op");
    assert_eq!(out, out2);
}

// (c) existing RGT entries are replaced, not duplicated
#[test]
fn jsonc_merge_replaces_existing_rgt_entries_without_duplication() {
    let input = r#"{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "user hook" }] },
      { "matcher": "", "hooks": [{ "type": "command", "command": "rgt hook post" }] },
    ],
  },
}
"#;
    let (out, _) = jsonc_merge_hook_entries(input, &claude_desired()).unwrap();
    assert_eq!(
        out.matches("rgt hook post").count(),
        1,
        "must not duplicate"
    );
    assert!(out.contains("user hook"));
    assert!(out.contains("rgt hook pre"));
}

#[test]
fn jsonc_merge_preserves_foreign_absolute_hook_executable() {
    let input = r#"{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Read", "hooks": [{ "type": "command", "command": "\"/opt/vendor path/read-hook\" hook post" }] }
    ]
  }
}"#;
    let (out, changed) = jsonc_merge_hook_entries(input, &claude_desired()).unwrap();
    assert!(changed);
    assert!(out.contains("/opt/vendor path/read-hook"));
    assert_eq!(out.matches("rgt hook post").count(), 1);
}

#[test]
fn jsonc_merge_rejects_mixed_rgt_and_foreign_commands_in_one_group() {
    let input = r#"{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Read", "hooks": [
        { "type": "command", "command": "rgt hook post" },
        { "type": "command", "command": "user audit-hook" }
      ] }
    ]
  }
}"#;
    let error = jsonc_merge_hook_entries(input, &claude_desired()).unwrap_err();
    assert!(error.reason.contains("mixed"), "unexpected error: {error}");
}

// (b) genuinely invalid JSON is a hard error
#[test]
fn jsonc_merge_rejects_genuinely_invalid_json() {
    let input = r#"{ "hooks": {"PostToolUse": [} "#;
    assert!(jsonc_merge_hook_entries(input, &claude_desired()).is_err());
}

// (b) JSONC that ALSO contains invalid JSON elsewhere is rejected (no partial merge)
#[test]
fn jsonc_merge_rejects_jsonc_with_invalid_json_elsewhere() {
    let input = r#"{
  // ok comment
  "hooks": { "PostToolUse": [ { "matcher": "", "hooks": [{ "type": "command", "command": "rgt hook post" }] } ] },
  "broken": ,
}
"#;
    assert!(jsonc_merge_hook_entries(input, &claude_desired()).is_err());
}

// (h) unexpected `hooks` shape (object instead of array) is unmergeable
#[test]
fn jsonc_merge_rejects_wrong_hooks_shape() {
    let input = r#"{ "hooks": { "PostToolUse": {} } }"#;
    assert!(jsonc_merge_hook_entries(input, &claude_desired()).is_err());
}

// (b) empty/whitespace-only file is treated as absent and initialized
#[test]
fn jsonc_merge_initializes_empty_file() {
    let (out, changed) = jsonc_merge_hook_entries("  \n", &claude_desired()).unwrap();
    assert!(changed);
    assert!(out.contains("\"rgt hook post\""));
    jsonc_parser::parse_to_value(&out, &Default::default()).expect("must parse");
}

// (d) TOML array ensure preserves comments/formatting, never duplicates [plugins]
#[test]
fn toml_ensure_array_value_preserves_comments_and_never_duplicates_table() {
    let input = "# user comment\n[plugins]\nenabled = [  # keep me\n  \"git\",\n]\n";
    let (out, changed) = toml_ensure_array_value(input, &["plugins", "enabled"], "rgt").unwrap();
    assert!(changed);
    assert!(out.contains("# user comment"));
    assert!(out.contains("# keep me"));
    assert!(out.contains("\"git\""));
    assert!(out.contains("\"rgt\""));
    assert_eq!(out.matches("[plugins]").count(), 1, "no duplicate table");
    // re-parse valid
    let _: toml_edit::DocumentMut = out.parse().expect("must parse as TOML");
    // idempotent
    let (out2, changed2) = toml_ensure_array_value(&out, &["plugins", "enabled"], "rgt").unwrap();
    assert!(!changed2);
    assert_eq!(out, out2);
}

// (e) malformed TOML is a hard error
#[test]
fn toml_ensure_array_value_rejects_malformed_toml() {
    let input = "[plugins\nenabled = [\n";
    assert!(toml_ensure_array_value(input, &["plugins", "enabled"], "rgt").is_err());
}

#[test]
fn toml_ensure_array_value_handles_inline_plugins_without_losing_other_values() {
    let current = "# user comment\nplugins = { enabled = [\"git\", \"rgt\"], theme = \"dark\" }\n";
    let (unchanged, changed) =
        toml_ensure_array_value(current, &["plugins", "enabled"], "rgt").unwrap();
    assert!(!changed);
    assert_eq!(unchanged, current);

    let missing = "# user comment\nplugins = { enabled = [\"git\"], theme = \"dark\" }\n";
    let (updated, changed) =
        toml_ensure_array_value(missing, &["plugins", "enabled"], "rgt").unwrap();
    assert!(changed);
    assert!(updated.contains("# user comment"));
    let doc: toml_edit::DocumentMut = updated.parse().unwrap();
    let inline = doc["plugins"]
        .as_value()
        .unwrap()
        .as_inline_table()
        .unwrap();
    assert_eq!(
        inline.get("theme").and_then(toml_edit::Value::as_str),
        Some("dark")
    );
    let enabled = inline.get("enabled").unwrap().as_array().unwrap();
    assert_eq!(
        enabled
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>(),
        vec!["git", "rgt"]
    );

    let missing_entry = "# user comment\nplugins = { theme = \"dark\" }\n";
    let (updated, changed) =
        toml_ensure_array_value(missing_entry, &["plugins", "enabled"], "rgt").unwrap();
    assert!(changed);
    let doc: toml_edit::DocumentMut = updated.parse().unwrap();
    let inline = doc["plugins"]
        .as_value()
        .unwrap()
        .as_inline_table()
        .unwrap();
    assert_eq!(
        inline.get("theme").and_then(toml_edit::Value::as_str),
        Some("dark")
    );
    let enabled = inline.get("enabled").unwrap().as_array().unwrap();
    assert_eq!(
        enabled
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>(),
        vec!["rgt"]
    );
}

#[test]
fn toml_ensure_array_value_rejects_non_string_enablement() {
    for text in [
        "[plugins]\nenabled = [\"rgt\", 42]\n",
        "plugins = { enabled = [\"rgt\", 42] }\n",
        "[plugins]\nenabled = \"rgt\"\n",
        "plugins = { enabled = \"rgt\" }\n",
    ] {
        let error = toml_ensure_array_value(text, &["plugins", "enabled"], "rgt").unwrap_err();
        assert!(error.to_string().contains("enabled"), "{error}");
    }
}

// Gemini PostToolUse command ensure
#[test]
fn toml_ensure_table_entry_sets_gemini_command() {
    let input = "# comment\n[PostToolUse]\ncommand = \"other\"\n";
    assert!(toml_ensure_table_entry(
        input,
        &["PostToolUse"],
        "command",
        "rgt hook post --agent gemini",
        "gemini"
    )
    .is_err());
    let (out, changed) = toml_ensure_table_entry(
        "",
        &["PostToolUse"],
        "command",
        "rgt hook post --agent gemini",
        "gemini",
    )
    .unwrap();
    assert!(changed);
    assert!(out.contains("rgt hook post --agent gemini"));
}

#[test]
fn toml_ensure_table_entry_migrates_only_an_rgt_owned_command() {
    let legacy = "# keep\n[PostToolUse]\ncommand = \"rgt hook post --agent gemini\"\n";
    let (out, changed) = toml_ensure_table_entry(
        legacy,
        &["PostToolUse"],
        "command",
        "\"/new/path/rgt\" hook post --agent gemini --rgt-managed",
        "gemini",
    )
    .unwrap();
    assert!(changed);
    assert!(out.contains("# keep"));
    assert!(out.contains("--rgt-managed"));

    let foreign = "[PostToolUse]\ncommand = \"/opt/vendor/hook hook post --agent gemini\"\n";
    assert!(toml_ensure_table_entry(
        foreign,
        &["PostToolUse"],
        "command",
        "rgt hook post --agent gemini",
        "gemini",
    )
    .is_err());
}

#[test]
fn vibe_migration_updates_one_owned_hook_and_removes_owned_duplicates() {
    let input = "# user comment\n[[pre_tool]]\nmatch = \"shell\"\ncommand = \"echo keep\"\n\n[[pre_tool]]\ncommand = \"rgt hook post --agent vibe\"\n\n[[pre_tool]]\ncommand = \"rgt hook post --agent vibe\"\n";
    let (out, changed) = toml_ensure_vibe_pre_tool(
        input,
        "\"/new/path/rgt\" hook pre --agent vibe --rgt-managed",
    )
    .unwrap();
    assert!(changed);
    assert!(out.contains("# user comment"));
    assert!(out.contains("echo keep"));
    assert_eq!(out.matches("--rgt-managed").count(), 1);
    assert_eq!(out.matches("--agent vibe").count(), 1);
    assert!(out.contains("hook pre --agent vibe"));
    let (same, changed) = toml_ensure_vibe_pre_tool(
        &out,
        "\"/new/path/rgt\" hook pre --agent vibe --rgt-managed",
    )
    .unwrap();
    assert!(!changed);
    assert_eq!(same, out);
}

// Vibe [[pre_tool]] array of tables
#[test]
fn toml_ensure_vibe_pre_tool_adds_entry() {
    let input = "[[pre_tool]]\nmatch = \"bash\"\ncommand = \"something else\"\n";
    let (out, changed) = toml_ensure_vibe_pre_tool(input, "rgt hook pre --agent vibe").unwrap();
    assert!(changed);
    assert!(out.contains("rgt hook pre --agent vibe"));
    assert!(out.contains("\"something else\""));
    assert!(out.contains("match = \"bash\""));
    assert!(out.contains("strict = false"));
    let _: toml_edit::DocumentMut = out.parse().expect("must parse as TOML");
}

// (f) text_replace_block preserves content below the end marker
#[test]
fn text_replace_block_preserves_content_below_block() {
    let block = "\n## RGT Integration\ninstructions\n<!-- /RGT Integration -->";
    let input = "line1\n\n## RGT Integration\nold instructions\n<!-- /RGT Integration -->\n## My personal notes\nkeep me\n";
    let (out, changed) = text_replace_block(
        input,
        "## RGT Integration",
        "<!-- /RGT Integration -->",
        block,
    )
    .unwrap();
    assert!(changed);
    assert!(
        out.contains("## My personal notes\nkeep me\n"),
        "notes below must survive"
    );
    assert!(out.contains("line1\n"));
}

// (f) text_replace_block errors on a legacy block (open marker, no end marker)
#[test]
fn text_replace_block_rejects_legacy_block_without_end_marker() {
    let input = "## RGT Integration\ninstructions\nuser notes below\n";
    let err = text_replace_block(
        input,
        "## RGT Integration",
        "<!-- /RGT Integration -->",
        "\n## RGT Integration\nnew\n<!-- /RGT Integration -->",
    )
    .unwrap_err();
    assert!(err.reason.contains("end marker"));
}

// (g) marker mid-line / inside a comment is NOT treated as an RGT block
#[test]
fn text_replace_block_ignores_midline_and_commented_markers() {
    let input = "some code ## RGT Integration\n<!-- ## RGT Integration -->\n";
    let block = "\n## RGT Integration\ninstructions\n<!-- /RGT Integration -->";
    let (out, changed) = text_replace_block(
        input,
        "## RGT Integration",
        "<!-- /RGT Integration -->",
        block,
    )
    .unwrap();
    assert!(changed);
    // original lines untouched
    assert!(out.contains("some code ## RGT Integration\n"));
    assert!(out.contains("<!-- ## RGT Integration -->\n"));
    // new block appended, not spliced mid-line
    assert!(out.ends_with("<!-- /RGT Integration -->\n"));
}

#[test]
fn shell_tokens_preserves_windows_paths() {
    let cmd = r"C:\Users\rafael\.cargo\bin\rgt.exe hook post --agent claude-code";
    assert!(
        rgt::hooks::editor::is_rgt_command(cmd),
        "Windows unquoted path must be recognized as rgt command"
    );
    let identity = rgt::hooks::editor::rgt_hook_identity(cmd);
    assert_eq!(
        identity,
        Some(("claude-code".to_string(), "post".to_string()))
    );
}

#[test]
fn jsonc_remove_rgt_hook_entries_preserves_comments_and_user_entries() {
    let input = r#"{
  // keep this comment
  "editor.fontSize": 14,
  "github.copilot.chat.hooks": {
    "PostToolUse": [
      { "matcher": ".*", "hooks": [{ "type": "command", "command": "'/usr/local/bin/rgt' hook post --agent copilot --rgt-managed" }] }
    ]
  },
  "hooks": {
    "PreToolUse": [
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "rtk hook pre" }] },
      { "matcher": "Read|Bash", "hooks": [{ "type": "command", "command": "'/usr/local/bin/rgt' hook pre --agent claude-code --rgt-managed" }] }
    ],
    "PostToolUse": [
      { "matcher": "Read|Bash", "hooks": [{ "type": "command", "command": "'/usr/local/bin/rgt' hook post --agent claude-code --rgt-managed" }] }
    ]
  }
}"#;
    let (step1, changed1, empty1) =
        jsonc_remove_rgt_hook_entries(input, &["github.copilot.chat.hooks", "PostToolUse"])
            .unwrap();
    assert!(changed1 && !empty1);
    assert!(step1.contains("// keep this comment"));
    assert!(step1.contains("\"editor.fontSize\": 14"));
    assert!(!step1.contains("github.copilot.chat.hooks"));

    let (step2, changed2, empty2) =
        jsonc_remove_rgt_hook_entries(&step1, &["hooks", "PreToolUse"]).unwrap();
    assert!(changed2 && !empty2);
    assert!(step2.contains("rtk hook pre"));
    assert!(!step2.contains("hook pre --agent claude-code"));
    assert!(step2.contains("hook post --agent claude-code"));
    jsonc_parser::parse_to_value(&step2, &Default::default()).expect("must remain valid JSONC");

    // Standalone legacy file becomes effectively empty after stripping
    let standalone = r#"{"hooks":{"PreToolUse":[{"matcher":"Read","hooks":[{"type":"command","command":"rgt hook pre --agent claude-code"}]}]}}"#;
    let (_, changed_s, empty_s) =
        jsonc_remove_rgt_hook_entries(standalone, &["hooks", "PreToolUse"]).unwrap();
    assert!(changed_s && empty_s);
}

#[test]
fn antigravity_named_hook_merges_and_inspects_without_touching_foreign_hooks() {
    let existing = r#"{
  // existing linter hook
  "lint-checker": {
    "PostToolUse": [
      { "matcher": "run_command", "hooks": [{ "type": "command", "command": "./lint.sh" }] }
    ]
  }
}"#;
    let desired = json!({
        "rgt": {
            "PostToolUse": [{
                "matcher": "view_file|read_file|run_command",
                "hooks": [{ "type": "command", "command": "'/usr/local/bin/rgt' hook post --agent antigravity --rgt-managed", "timeout": 5 }]
            }]
        }
    });
    let (merged, changed) = jsonc_merge_hook_entries(existing, &desired).unwrap();
    assert!(changed);
    assert!(merged.contains("// existing linter hook"));
    assert!(merged.contains("./lint.sh"));
    let callbacks = jsonc_hook_callbacks(&merged).unwrap();
    assert_eq!(callbacks.len(), 2);
    assert!(callbacks
        .iter()
        .any(|c| c.hook_path == "rgt" && c.event == "PostToolUse" && c.nested_callback_group));
}

#[test]
fn toml_vibe_post_tool_and_legacy_stripping_preserve_user_config() {
    let legacy = "# comment\n[[pre_tool]]\nmatch = \"bash\"\ncommand = \"echo keep\"\n\n[[pre_tool]]\nmatch = \"bash\"\ncommand = \"rgt hook pre --agent vibe --rgt-managed\"\n";
    let (stripped, changed, empty) = toml_remove_vibe_pre_tool(legacy).unwrap();
    assert!(changed && !empty);
    assert!(stripped.contains("# comment"));
    assert!(stripped.contains("echo keep"));
    assert!(!stripped.contains("rgt hook pre"));

    let (post_toml, post_changed) = toml_ensure_vibe_post_tool(
        "",
        "'/usr/local/bin/rgt' hook post --agent vibe --rgt-managed",
    )
    .unwrap();
    assert!(post_changed);
    assert!(post_toml.contains("[[hooks]]"));
    assert!(post_toml.contains("type = \"post_tool\""));
    assert!(post_toml.contains("match = \"read_file|bash\""));
    let (post_again, post_changed2) = toml_ensure_vibe_post_tool(
        &post_toml,
        "'/usr/local/bin/rgt' hook post --agent vibe --rgt-managed",
    )
    .unwrap();
    assert!(!post_changed2);
    assert_eq!(post_again, post_toml);

    let (hermes_stripped, h_changed, h_empty) = toml_remove_array_value(
        "[plugins]\nenabled = [\"rgt\"]\n",
        &["plugins", "enabled"],
        "rgt",
    )
    .unwrap();
    assert!(h_changed && h_empty, "got: {hermes_stripped}");
}

#[test]
fn yaml_list_editor_preserves_comments_supports_block_and_flow_and_rejects_invalid() {
    let block = "# Hermes config\nmodel: gpt-5\nplugins:\n  # enabled plugins\n  enabled:\n    - git\nother: true\n";
    let (out, changed) = yaml_ensure_list_value(block, "plugins", "enabled", "rgt").unwrap();
    assert!(changed);
    assert!(out.contains("# Hermes config"));
    assert!(out.contains("# enabled plugins"));
    assert!(out.contains("    - git\n    - rgt\n"));
    assert!(out.contains("other: true"));
    assert_eq!(
        yaml_read_list_values(&out, "plugins", "enabled").unwrap(),
        Some(vec!["git".to_string(), "rgt".to_string()])
    );
    let (out2, changed2) = yaml_ensure_list_value(&out, "plugins", "enabled", "rgt").unwrap();
    assert!(!changed2);
    assert_eq!(out2, out);

    let flow = "plugins:\n  enabled: [git] # inline\n";
    let (flow_out, flow_changed) =
        yaml_ensure_list_value(flow, "plugins", "enabled", "rgt").unwrap();
    assert!(flow_changed);
    assert_eq!(flow_out, "plugins:\n  enabled: [git, rgt] # inline\n");
    assert_eq!(
        yaml_read_list_values(&flow_out, "plugins", "enabled").unwrap(),
        Some(vec!["git".to_string(), "rgt".to_string()])
    );

    assert!(
        yaml_ensure_list_value("plugins:\n\tenabled: []\n", "plugins", "enabled", "rgt").is_err()
    );
    assert!(
        yaml_ensure_list_value("plugins:\n  enabled: rgt\n", "plugins", "enabled", "rgt").is_err()
    );
}

#[test]
fn yaml_list_editor_handles_empty_and_null_forms_and_rejects_invalid_scalars() {
    for (label, input, initial_expected) in [
        (
            "empty mapping plugins: {}",
            "# header\nplugins: {} # empty\nother: 1\n",
            None,
        ),
        (
            "null section plugins: null",
            "# header\nplugins: null # none\nother: 1\n",
            None,
        ),
        (
            "tilde section plugins: ~",
            "# header\nplugins: ~ # none\nother: 1\n",
            None,
        ),
        (
            "null list enabled: null",
            "# header\nplugins:\n  enabled: null # empty list\nother: 1\n",
            Some(Vec::new()),
        ),
        (
            "tilde list enabled: ~",
            "# header\nplugins:\n  enabled: ~ # empty list\nother: 1\n",
            Some(Vec::new()),
        ),
    ] {
        assert_eq!(
            yaml_read_list_values(input, "plugins", "enabled").unwrap(),
            initial_expected,
            "{label}: unexpected initial read"
        );
        let (out, changed) = yaml_ensure_list_value(input, "plugins", "enabled", "rgt")
            .unwrap_or_else(|e| panic!("{label}: unexpected error: {e}"));
        assert!(changed, "{label}: expected change");
        assert!(out.contains("# header"), "{label}: header comment lost");
        assert!(out.contains("other: 1"), "{label}: sibling key lost");
        assert_eq!(
            yaml_read_list_values(&out, "plugins", "enabled").unwrap(),
            Some(vec!["rgt".to_string()]),
            "{label}: unexpected value after insert"
        );
        let (out2, changed2) = yaml_ensure_list_value(&out, "plugins", "enabled", "rgt").unwrap();
        assert!(!changed2, "{label}: second call should be idempotent");
        assert_eq!(out2, out, "{label}: output changed on idempotent call");
    }

    assert!(yaml_ensure_list_value("plugins: bad\n", "plugins", "enabled", "rgt").is_err());
    assert!(
        yaml_ensure_list_value("plugins:\n  enabled: {}\n", "plugins", "enabled", "rgt").is_err()
    );
    assert!(
        yaml_ensure_list_value("plugins:\n  enabled: rgt\n", "plugins", "enabled", "rgt").is_err()
    );

    // Trailing comma in flow sequence must not become double comma
    let trailing_comma = "plugins:\n  enabled: [other,] # keep\n";
    let (tc_out, tc_changed) =
        yaml_ensure_list_value(trailing_comma, "plugins", "enabled", "rgt").unwrap();
    assert!(tc_changed);
    assert!(!tc_out.contains(",,"));
    assert_eq!(tc_out, "plugins:\n  enabled: [other, rgt] # keep\n");

    // Malformed YAML outside `plugins:` must error rather than treating as MissingSection
    for corrupt in [
        "{{{invalid",
        "model: [unterminated\n",
        "- item\n",
        "bare_line_without_colon\n",
    ] {
        assert!(
            yaml_read_list_values(corrupt, "plugins", "enabled").is_err(),
            "expected Err for corrupt YAML: {corrupt:?}"
        );
        assert!(
            yaml_ensure_list_value(corrupt, "plugins", "enabled", "rgt").is_err(),
            "expected Err when ensuring on corrupt YAML: {corrupt:?}"
        );
    }
}

#[test]
fn jsonc_remove_preserves_interproperty_comments_commas_in_comments_and_array_comments() {
    // 1. Non-last property removal preserves comment before next property and next's indentation
    let inter_comment = r#"{
  "hooks": {
    "PreToolUse": [
      { "matcher": "Read", "hooks": [{ "type": "command", "command": "rgt hook pre --agent claude-code --rgt-managed" }] }
    ], // note, keep comma in comment
    // user comment about PostToolUse
    "PostToolUse": [
      { "matcher": "Read|Bash", "hooks": [{ "type": "command", "command": "rgt hook post --agent claude-code --rgt-managed" }] }
    ]
  }
}"#;
    let (step1, changed1, empty1) =
        jsonc_remove_rgt_hook_entries(inter_comment, &["hooks", "PreToolUse"]).unwrap();
    assert!(changed1 && !empty1);
    assert!(step1.contains("// user comment about PostToolUse"));
    assert!(step1.contains("\n    \"PostToolUse\""));
    jsonc_parser::parse_to_value(&step1, &Default::default()).expect("valid JSONC after non-last");

    // 2. Last property removal preserves inline comment containing comma on previous property
    let last_comment = r#"{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Read|Bash", "hooks": [{ "type": "command", "command": "rgt hook post --agent claude-code --rgt-managed" }] }
    ], // keep, please
    "PreToolUse": [
      { "matcher": "Read", "hooks": [{ "type": "command", "command": "rgt hook pre --agent claude-code --rgt-managed" }] }
    ]
  }
}"#;
    let (step2, changed2, empty2) =
        jsonc_remove_rgt_hook_entries(last_comment, &["hooks", "PreToolUse"]).unwrap();
    assert!(changed2 && !empty2);
    assert!(step2.contains("// keep, please"));
    jsonc_parser::parse_to_value(&step2, &Default::default()).expect("valid JSONC after last");

    // 3. Array element removal preserves comments between kept elements
    let arr_comments = r#"{
  "hooks": {
    "PreToolUse": [
      // first user hook comment
      { "matcher": "Bash", "hooks": [{ "type": "command", "command": "rtk hook pre" }] },
      { "matcher": "Read", "hooks": [{ "type": "command", "command": "rgt hook pre --agent claude-code --rgt-managed" }] },
      // second user hook comment
      { "matcher": "Edit", "hooks": [{ "type": "command", "command": "./custom.sh" }] }
    ]
  }
}"#;
    let (step3, changed3, empty3) =
        jsonc_remove_rgt_hook_entries(arr_comments, &["hooks", "PreToolUse"]).unwrap();
    assert!(changed3 && !empty3);
    assert!(step3.contains("// first user hook comment"));
    assert!(step3.contains("// second user hook comment"));
    assert!(step3.contains("rtk hook pre"));
    assert!(step3.contains("./custom.sh"));
    assert!(!step3.contains("rgt hook pre"));
    jsonc_parser::parse_to_value(&step3, &Default::default()).expect("valid JSONC after arr");

    // 4. Trailing -EncodedCommand without argument must return false without panicking
    assert!(!rgt::hooks::editor::is_rgt_command(
        "powershell.exe -EncodedCommand"
    ));
}
