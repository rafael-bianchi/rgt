use rgt::hooks::parser::{
    extract_path_from_command, extract_values_from_content, normalize_agent_event,
};
use rgt::hooks::parser::{CapturePhase, OutcomeEvidence};

#[test]
fn default_dialect_extracts_path_and_content() {
    let cap = normalize_agent_event(
        None,
        r#"{
            "event": "PostToolUse",
            "tool_name": "ReadLocalFile",
            "tool_input": { "path": "docs/budget.md", "file_path": "docs/budget.md" },
            "tool_response": { "content": "Budget: 15000" }
        }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("docs/budget.md"));
    assert_eq!(cap.content.as_deref(), Some("Budget: 15000"));
}

#[test]
fn default_dialect_missing_response_content_yields_path_only() {
    let cap = normalize_agent_event(
        Some("claude-code"),
        r#"{ "tool_input": { "path": "/tmp/a.json" } }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/tmp/a.json"));
    assert!(cap.content.is_none());
}

#[test]
fn copilot_vscode_snake_case() {
    let cap = normalize_agent_event(
        Some("copilot"),
        r#"{
            "tool_name": "Read",
            "tool_input": { "path": "/abs/path.json", "file_path": "/abs/path.json" },
            "tool_response": { "content": "{\"count\": 42}" }
        }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/path.json"));
    assert_eq!(cap.content.as_deref(), Some(r#"{"count": 42}"#));
}

#[test]
fn copilot_cli_camelcase_with_stringified_tool_args() {
    let cap = normalize_agent_event(
        Some("copilot"),
        r#"{ "toolName": "read_file", "toolArgs": "{\"file_path\": \"/abs/path.json\"}" }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/path.json"));
    assert!(cap.content.is_none());
}

#[test]
fn copilot_cli_command_in_tool_args() {
    let cap = normalize_agent_event(
        Some("copilot"),
        r#"{ "toolName": "shell", "toolArgs": "{\"command\": \"cat /abs/data.csv\"}" }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/data.csv"));
}

#[test]
fn gemini_command_dialect_extracts_path() {
    let cap = normalize_agent_event(
        Some("gemini"),
        r#"{ "tool_name": "run_shell_command", "tool_input": { "command": "cat /abs/path.json" } }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/path.json"));
    assert!(cap.content.is_none());
}

#[test]
fn vibe_command_dialect_extracts_path() {
    let cap = normalize_agent_event(
        Some("vibe"),
        r#"{
            "tool_name": "bash",
            "tool_input": { "command": "head -n 5 /tmp/data.yaml" },
            "hook_event_name": "pre_tool",
            "session_id": "abc"
        }"#,
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/tmp/data.yaml"));
}

#[test]
fn vibe_non_read_command_yields_no_path() {
    let cap = normalize_agent_event(
        Some("vibe"),
        r#"{ "tool_input": { "command": "git status" } }"#,
    )
    .unwrap();
    assert!(cap.path.is_none());
    assert!(cap.content.is_none());
}

#[test]
fn plugin_agents_use_command_fallback() {
    for agent in ["opencode", "pi", "hermes"] {
        let cap = normalize_agent_event(
            Some(agent),
            r#"{ "args": { "command": "cat /tmp/plugin.json" } }"#,
        )
        .unwrap();
        assert_eq!(
            cap.path.as_deref(),
            Some("/tmp/plugin.json"),
            "agent {}",
            agent
        );
    }
}

#[test]
fn malformed_json_yields_noop() {
    assert!(normalize_agent_event(None, "not json").is_none());
    assert!(normalize_agent_event(Some("copilot"), "not json").is_none());
    assert!(normalize_agent_event(Some("gemini"), "not json").is_none());
}

#[test]
fn empty_payload_yields_noop_path() {
    let cap = normalize_agent_event(None, "{}").unwrap();
    assert!(cap.path.is_none());
    assert!(cap.content.is_none());
}

#[test]
fn unknown_agent_yields_noop() {
    assert!(normalize_agent_event(Some("nonsense"), r#"{ "a": 1 }"#).is_none());
}

#[test]
fn no_normalizer_returns_error() {
    // Fail-open contract: malformed input never propagates an error.
    for input in ["", "{", "[]", "42", "null", "not json at all"] {
        for agent in [None, Some("claude-code"), Some("copilot"), Some("gemini")] {
            let result = normalize_agent_event(agent, input);
            assert!(
                result.is_none() || result.unwrap().path.is_none(),
                "input {:?}",
                input
            );
        }
    }
}

#[test]
fn capture_eligibility_requires_post_phase_outcome_and_complete_content() {
    let complete = normalize_agent_event(
        Some("claude-code"),
        r#"{"event":"PostToolUse","tool_name":"Read","tool_input":{"file_path":"/tmp/data.txt"},"tool_response":{"content":"amount 42"}}"#,
    ).unwrap();
    assert_eq!(complete.phase, CapturePhase::After);
    assert_eq!(complete.read_target.as_deref(), Some("/tmp/data.txt"));
    assert_eq!(complete.outcome_evidence, OutcomeEvidence::CompletedResult);
    assert_eq!(complete.completed_content.as_deref(), Some("amount 42"));
    assert_eq!(complete.source_line_mapping.as_deref(), Some(&[1][..]));
    assert!(complete.is_value_capture_eligible());

    for tool in ["Write", "Edit", "Bash"] {
        let event = if tool == "Bash" {
            r#"{"event":"PostToolUse","tool_name":"Bash","tool_input":{"command":"echo value"},"tool_response":{"stdout":"amount 42"}}"#.to_string()
        } else {
            format!(
                r#"{{"event":"PostToolUse","tool_name":"{tool}","tool_input":{{"file_path":"/tmp/data.txt"}},"tool_response":{{"content":"amount 42"}}}}"#
            )
        };
        let capture = normalize_agent_event(Some("claude-code"), &event).unwrap();
        assert!(!capture.is_value_capture_eligible(), "{tool}");
    }

    let shell_read = normalize_agent_event(
        Some("claude-code"),
        r#"{"event":"PostToolUse","tool_name":"Bash","tool_input":{"command":"cat /tmp/data.txt"},"tool_response":{"stdout":"amount 42"}}"#,
    ).unwrap();
    assert!(shell_read.is_value_capture_eligible());

    let mut unmappable = complete.clone();
    unmappable.source_line_mapping = None;
    assert!(!unmappable.is_value_capture_eligible());

    for event in ["PreToolUse", "UnknownEvent"] {
        let input = format!(
            r#"{{"event":"{event}","tool_input":{{"path":"/tmp/data.txt"}},"tool_response":{{"content":"amount 42"}}}}"#
        );
        let capture = normalize_agent_event(Some("claude-code"), &input).unwrap();
        assert!(!capture.is_value_capture_eligible(), "{event}");
    }

    for response in [
        r#"{"success":true}"#,
        r#"{"is_error":true,"content":"amount 42"}"#,
        r#"{"canceled":true,"content":"amount 42"}"#,
        r#"{"content":"amount 42","truncated":true}"#,
        r#"{"content":"amount 42","filtered":true}"#,
    ] {
        let input = format!(
            r#"{{"event":"PostToolUse","tool_input":{{"path":"/tmp/data.txt"}},"tool_response":{response}}}"#
        );
        let capture = normalize_agent_event(Some("claude-code"), &input).unwrap();
        assert!(!capture.is_value_capture_eligible(), "{response}");
    }

    let before_only = normalize_agent_event(
        Some("claude-code"),
        r#"{"event":"PreToolUse","tool_input":{"path":"/tmp/data.txt"}}"#,
    )
    .unwrap();
    assert!(before_only.completed_content.is_none());
    assert!(!before_only.is_value_capture_eligible());
}

#[test]
fn codex_requires_complete_post_tool_response_and_windsurf_is_path_only() {
    let complete = normalize_agent_event(
        Some("codex"),
        r#"{"event":"PostToolUse","tool_name":"read_file","tool_input":{"file_path":"/tmp/a.txt"},"tool_response":{"content":"value 9"}}"#,
    ).unwrap();
    assert!(complete.is_value_capture_eligible());

    let unknown_tool = normalize_agent_event(
        Some("codex"),
        r#"{"event":"PostToolUse","tool_name":"shell_command","tool_input":{"file_path":"/tmp/a.txt"},"tool_response":{"content":"value 9"}}"#,
    ).unwrap();
    assert!(!unknown_tool.is_value_capture_eligible());

    let truncated = normalize_agent_event(
        Some("codex"),
        r#"{"event":"PostToolUse","tool_name":"read_file","tool_input":{"file_path":"/tmp/a.txt"},"tool_response":{"content":"value 9","truncated":true}}"#,
    ).unwrap();
    assert!(!truncated.is_value_capture_eligible());

    let path_only = normalize_agent_event(
        Some("windsurf"),
        r#"{"agent_action_name":"post_read_code","tool_info":{"file_path":"/tmp/a.txt"}}"#,
    )
    .unwrap();
    assert_eq!(path_only.path.as_deref(), Some("/tmp/a.txt"));
    assert!(!path_only.is_value_capture_eligible());
}

#[test]
fn bom_and_malformed_events_fail_open_without_eligibility() {
    let bom = normalize_agent_event(
        Some("claude-code"),
        "\u{feff}{\"event\":\"PostToolUse\",\"tool_name\":\"Read\",\"tool_input\":{\"path\":\"x\"},\"tool_response\":{\"content\":\"v 1\"}}",
    ).unwrap();
    assert!(bom.is_value_capture_eligible());
    assert!(normalize_agent_event(Some("claude-code"), "\u{feff}{broken").is_none());
}

#[test]
fn extract_path_from_command_read_styles() {
    for (cmd, expected) in [
        ("cat /a/b.json", Some("/a/b.json")),
        ("read /a/b.json", Some("/a/b.json")),
        ("less /a/b.json", Some("/a/b.json")),
        ("head -n 3 /a/b.json", Some("/a/b.json")),
        ("tail -f /a/b.log", Some("/a/b.log")),
        ("more /a/b.txt", Some("/a/b.txt")),
        ("python /a/script.py", Some("/a/script.py")),
        ("python3 /a/script.py", Some("/a/script.py")),
    ] {
        assert_eq!(
            extract_path_from_command(cmd).as_deref(),
            expected,
            "cmd: {}",
            cmd
        );
    }
}

#[test]
fn extract_path_from_command_non_read_returns_none() {
    assert!(extract_path_from_command("git status").is_none());
    assert!(extract_path_from_command("ls -la").is_none());
    assert!(extract_path_from_command("echo hello").is_none());
    assert!(extract_path_from_command("").is_none());
    assert!(extract_path_from_command("cat").is_none());
}

// ---------------------------------------------------------------------------
// 026: capture Bash-tool reads (rtk wrapper, grep, stdout, dispatch fallback)
// ---------------------------------------------------------------------------

fn bash_payload(command: &str, stdout: Option<&str>) -> String {
    let stdout_json = match stdout {
        Some(s) => format!("\"stdout\": {s:?}"),
        None => "\"stdout\": \"\"".to_string(),
    };
    format!(
        r#"{{"event":"PostToolUse","tool_name":"Bash","tool_input":{{"command":{command:?}}},"tool_response":{{{stdout_json}}}}}"#
    )
}

// ---- T002: rtk wrapper, grep, stdout (foundational) ----

#[test]
fn rtk_read_wrapper_extracts_path() {
    assert_eq!(
        extract_path_from_command("rtk read /path/report.csv"),
        Some("/path/report.csv".to_string())
    );
}

#[test]
fn rtk_cat_is_not_a_read_subcommand() {
    assert_eq!(extract_path_from_command("rtk cat /path/report.csv"), None);
}

#[test]
fn grep_is_a_read_verb() {
    assert_eq!(
        extract_path_from_command("grep -r amount /path/report.csv"),
        Some("/path/report.csv".to_string())
    );
}

#[test]
fn plain_cat_still_works() {
    assert_eq!(
        extract_path_from_command("cat /path/report.csv"),
        Some("/path/report.csv".to_string())
    );
}

#[test]
fn command_dialect_captures_stdout_as_content() {
    let cap = normalize_agent_event(
        Some("opencode"),
        &bash_payload("cat /path/report.csv", Some("amount,120000\n")),
    )
    .unwrap();
    assert_eq!(cap.path.as_deref(), Some("/path/report.csv"));
    assert_eq!(cap.content.as_deref(), Some("amount,120000\n"));
}

#[test]
fn opencode_native_read_requires_complete_display_metadata() {
    let payload = serde_json::json!({
        "event": "tool.execute.after",
        "tool": "read",
        "args": {"filePath": "/tmp/data.txt"},
        "result": {
            "title": "tmp/data.txt",
            "output": "<content>\n1: amount 47\n2: when 2026-09-26\n</content>",
            "metadata": {
                "truncated": false,
                "display": {
                    "type": "file",
                    "path": "/tmp/data.txt",
                    "text": "amount 47\nwhen 2026-09-26",
                    "lineStart": 1,
                    "lineEnd": 2,
                    "totalLines": 2,
                    "truncated": false
                }
            }
        }
    });
    let capture = normalize_agent_event(Some("opencode"), &payload.to_string()).unwrap();
    assert!(capture.is_value_capture_eligible());
    assert_eq!(capture.read_target.as_deref(), Some("/tmp/data.txt"));
    assert_eq!(
        capture.completed_content.as_deref(),
        Some("amount 47\nwhen 2026-09-26")
    );
    assert_eq!(capture.source_line_mapping.as_deref(), Some(&[1, 2][..]));

    for (label, mut changed) in [
        ("before", payload.clone()),
        ("other-tool", payload.clone()),
        ("truncated", payload.clone()),
        ("partial-lines", payload.clone()),
        ("wrong-path", payload.clone()),
        ("failed", payload.clone()),
        ("root-failed", payload.clone()),
        ("root-canceled", payload.clone()),
        ("result-failed", payload.clone()),
        ("result-canceled", payload.clone()),
        ("result-is-error", payload.clone()),
    ] {
        match label {
            "before" => changed["event"] = serde_json::json!("tool.execute.before"),
            "other-tool" => changed["tool"] = serde_json::json!("bash"),
            "truncated" => {
                changed["result"]["metadata"]["display"]["truncated"] = serde_json::json!(true)
            }
            "partial-lines" => {
                changed["result"]["metadata"]["display"]["lineStart"] = serde_json::json!(2)
            }
            "wrong-path" => {
                changed["result"]["metadata"]["display"]["path"] =
                    serde_json::json!("/tmp/other.txt")
            }
            "failed" => changed["result"]["error"] = serde_json::json!("read failed"),
            "root-failed" => changed["success"] = serde_json::json!(false),
            "root-canceled" => changed["canceled"] = serde_json::json!(true),
            "result-failed" => changed["result"]["success"] = serde_json::json!(false),
            "result-canceled" => changed["result"]["cancelled"] = serde_json::json!(true),
            "result-is-error" => changed["result"]["is_error"] = serde_json::json!(true),
            _ => unreachable!(),
        }
        assert!(
            !normalize_agent_event(Some("opencode"), &changed.to_string())
                .is_some_and(|capture| capture.is_value_capture_eligible()),
            "{label} must not be capturable"
        );
    }
}

#[test]
fn claude_and_codex_reject_explicit_error_fields_on_complete_reads() {
    let base = serde_json::json!({
        "event": "PostToolUse",
        "tool_name": "Read",
        "tool_input": {"file_path": "/tmp/source.txt"},
        "tool_response": {"content": "amount 47\n"}
    });
    for agent in ["claude-code", "codex"] {
        assert!(
            normalize_agent_event(Some(agent), &base.to_string())
                .is_some_and(|capture| capture.is_value_capture_eligible()),
            "{agent} successful control should be eligible"
        );
        for (label, mut failed) in [
            ("root-error", base.clone()),
            ("root-isError", base.clone()),
            ("result-isError", base.clone()),
        ] {
            match label {
                "root-error" => failed["error"] = serde_json::json!("read failed"),
                "root-isError" => failed["isError"] = serde_json::json!(true),
                "result-isError" => failed["tool_response"]["isError"] = serde_json::json!(true),
                _ => unreachable!(),
            }
            assert!(
                !normalize_agent_event(Some(agent), &failed.to_string())
                    .is_some_and(|capture| capture.is_value_capture_eligible()),
                "{agent}/{label} must be ineligible"
            );
        }
    }
}

#[test]
fn claude_code_nested_file_response_payload() {
    let payloads = [
        serde_json::json!({
            "event": "PostToolUse",
            "tool_name": "Read",
            "tool_input": {"file_path": "/tmp/source.txt"},
            "tool_response": {
                "type": "text",
                "file": {
                    "filePath": "/tmp/source.txt",
                    "content": "amount 47\n"
                }
            }
        }),
        serde_json::json!({
            "event": "PostToolUse",
            "tool_name": "Read",
            "tool_input": {"file_path": "/tmp/source.txt"},
            "tool_response": {
                "file": {
                    "content": "amount 47\n"
                }
            }
        }),
        serde_json::json!({
            "event": "PostToolUse",
            "tool_name": "Read",
            "tool_input": {"file_path": "/tmp/source.txt"},
            "tool_response": {
                "text": "amount 47\n"
            }
        }),
    ];

    for (i, payload) in payloads.iter().enumerate() {
        let capture = normalize_agent_event(Some("claude-code"), &payload.to_string())
            .unwrap_or_else(|| panic!("payload {i} should normalize"));
        assert!(
            capture.is_value_capture_eligible(),
            "payload {i} should be value capture eligible"
        );
        assert_eq!(
            capture.completed_content.as_deref(),
            Some("amount 47\n"),
            "payload {i} content mismatch"
        );
        assert_eq!(capture.read_target.as_deref(), Some("/tmp/source.txt"));
    }
}

// ---- T005 (US1): dispatch fallback for claude-code/cursor ----

#[test]
fn bash_payload_is_captured_for_claude_and_cursor() {
    let payload = bash_payload("cat /path/report.csv", Some("amount,120000\n"));
    for agent in [None, Some("claude-code"), Some("cursor")] {
        let cap = normalize_agent_event(agent, &payload).unwrap();
        assert_eq!(cap.path.as_deref(), Some("/path/report.csv"), "{agent:?}");
        assert_eq!(cap.content.as_deref(), Some("amount,120000\n"), "{agent:?}");
        if agent != Some("cursor") {
            assert!(cap.is_value_capture_eligible());
        }
    }
}

#[test]
fn codex_cli_shell_read_commands_are_qualifying() {
    for tool in ["Bash", "bash", "execute_command", "ExecuteCommand", "exec"] {
        let payload = format!(
            r#"{{"event":"PostToolUse","tool_name":"{tool}","tool_input":{{"command":"cat /tmp/data.csv"}},"tool_response":{{"stdout":"amount,42\n"}}}}"#
        );
        let capture = normalize_agent_event(Some("codex"), &payload)
            .unwrap_or_else(|| panic!("tool {tool} should normalize"));
        assert!(
            capture.is_value_capture_eligible(),
            "tool {tool} for codex should be value capture eligible"
        );
        assert_eq!(capture.read_target.as_deref(), Some("/tmp/data.csv"));
        assert_eq!(capture.completed_content.as_deref(), Some("amount,42\n"));
    }
}

#[test]
fn native_read_event_is_unchanged() {
    let payload = r#"{"event":"PostToolUse","tool_name":"ReadLocalFile","tool_input":{"path":"docs/budget.md"},"tool_response":{"content":"Budget: 15000"}}"#;
    for agent in [None, Some("claude-code"), Some("cursor")] {
        let cap = normalize_agent_event(agent, payload).unwrap();
        assert_eq!(cap.path.as_deref(), Some("docs/budget.md"));
        assert_eq!(cap.content.as_deref(), Some("Budget: 15000"));
    }
}

// ---- T007 (US2): rtk end-to-end ----

#[test]
fn rtk_read_payload_is_captured_end_to_end() {
    let payload = bash_payload("rtk read /path/report.csv", Some("amount,42\n"));
    let cap = normalize_agent_event(None, &payload).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/path/report.csv"));
    assert_eq!(cap.content.as_deref(), Some("amount,42\n"));
}

#[test]
fn rtk_non_read_payload_is_a_noop() {
    let payload = bash_payload("rtk git status", None);
    let cap = normalize_agent_event(None, &payload).unwrap();
    assert_eq!(cap.path, None);
}

// ---- T009 (US3): fallback / passive ----

#[test]
fn empty_stdout_is_path_only() {
    let payload = bash_payload("cat /path/report.csv", None);
    let cap = normalize_agent_event(None, &payload).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/path/report.csv"));
    assert_eq!(
        cap.content, None,
        "empty stdout -> content None (disk fallback)"
    );
}

#[test]
fn non_read_command_is_a_noop() {
    for cmd in ["ls", "git status", "echo hi"] {
        let cap = normalize_agent_event(None, &bash_payload(cmd, Some("x"))).unwrap();
        assert_eq!(cap.path, None, "{}", cmd);
    }
}

// ---- T007 (US1): signs & accounting parentheses ----

fn nums(content: &str, format: rgt::hooks::parser::NumberFormat) -> Vec<f64> {
    use rgt::hooks::parser::extract_values_from_content;
    extract_values_from_content(content, format)
        .values
        .into_iter()
        .map(|v| match v.value {
            rgt::types::ValueData::Number(n) => n,
            _ => panic!("expected Number"),
        })
        .collect()
}

fn skip_count(content: &str, format: rgt::hooks::parser::NumberFormat) -> usize {
    use rgt::hooks::parser::extract_values_from_content;
    extract_values_from_content(content, format).skipped_malformed
}

#[test]
fn sign_minus_is_part_of_the_number() {
    assert_eq!(
        nums("-42\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![-42.0]
    );
}

#[test]
fn unary_plus_is_tolerated() {
    assert_eq!(
        nums("+42\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![42.0]
    );
}

#[test]
fn accounting_parentheses_are_negative() {
    assert_eq!(
        nums("(500)\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![-500.0]
    );
}

#[test]
fn minus_before_parentheses_is_positive() {
    assert_eq!(
        nums("-(500)\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![500.0]
    );
}

#[test]
fn sign_only_attaches_when_not_preceded_by_word_char() {
    // `abc-123` is an identifier hyphen, not a negative; sign is dropped.
    assert_eq!(
        nums("abc-123\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![123.0]
    );
}

// ---- T009 (US2): separators per format ----

#[test]
fn us_thousands_and_decimal_are_one_node() {
    let n = nums("1,234.56\n", rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![1234.56]);
}

#[test]
fn eu_thousands_and_decimal_are_one_node() {
    let n = nums("1.234,56\n", rgt::hooks::parser::NumberFormat::Eu);
    assert_eq!(n, vec![1234.56]);
}

#[test]
fn us_bare_thousands_integer() {
    assert_eq!(
        nums("1,234\n", rgt::hooks::parser::NumberFormat::Us),
        vec![1234.0]
    );
}

#[test]
fn eu_bare_comma_is_decimal() {
    assert_eq!(
        nums("1,234\n", rgt::hooks::parser::NumberFormat::Eu),
        vec![1.234]
    );
}

#[test]
fn currency_and_percent_symbols_are_dropped() {
    let n = nums("$1,234.56\n", rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![1234.56]);
    let n = nums("12.5%\n", rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![12.5]);
}

#[test]
fn malformed_number_is_skipped_and_counted_never_split() {
    let n = nums("1.234.567,89\n", rgt::hooks::parser::NumberFormat::Us);
    assert!(n.is_empty(), "malformed value must not emit any node");
    assert_eq!(
        skip_count("1.234.567,89\n", rgt::hooks::parser::NumberFormat::Us),
        1,
        "malformed value must be counted once"
    );
}

// ---- T015 (US4): auto inference, once per file ----

#[test]
fn auto_us_input_infers_us() {
    assert_eq!(
        nums("1,234.56\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![1234.56]
    );
}

#[test]
fn auto_eu_input_infers_eu() {
    assert_eq!(
        nums("1.234,56\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![1234.56]
    );
}

#[test]
fn auto_single_separator_falls_back_to_us() {
    assert_eq!(
        nums("1,234\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![1234.0]
    );
    assert_eq!(
        nums("1.234\n", rgt::hooks::parser::NumberFormat::Auto),
        vec![1.234]
    );
}

#[test]
fn auto_infers_once_per_file_and_applies_to_all_lines() {
    // First candidate with both separators (line 1) picks `.` as decimal -> us,
    // so line 2's eu-style number is malformed and skipped (never split).
    let content = "1,234.56\n1.234,56\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Auto);
    assert_eq!(n, vec![1234.56]);
    assert_eq!(
        skip_count(content, rgt::hooks::parser::NumberFormat::Auto),
        1
    );
}

#[test]
fn auto_consistent_us_file_extracts_all_lines() {
    let content = "1,234.56\n2,345.67\n";
    assert_eq!(
        nums(content, rgt::hooks::parser::NumberFormat::Auto),
        vec![1234.56, 2345.67]
    );
}

// ---- T015 (US5): Copilot CLI dialect assumption pinned ----

// The Copilot CLI dual-dialect parser is an assumption pending live verification
// (findings §2.7, spec US5). These tests lock the assumed shapes so a future
// divergence is a deliberate, tested change.

#[test]
fn copilot_cli_tool_args_json_string_with_path() {
    let payload = r#"{
        "toolArgs": "{\"path\": \"/abs/report.csv\", \"base64\": \"abc\"}",
        "tool": "Read"
    }"#;
    let cap = normalize_agent_event(Some("copilot"), payload).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/report.csv"));
    assert_eq!(cap.content, None, "assumed shape carries no content field");
}

#[test]
fn copilot_cli_tool_args_json_string_with_command() {
    let payload = r#"{
        "toolArgs": "{\"command\": \"cat /tmp/data.csv\"}"
    }"#;
    let cap = normalize_agent_event(Some("copilot"), payload).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/tmp/data.csv"));
}

#[test]
fn copilot_cli_malformed_tool_args_falls_back_to_command_dialect() {
    let payload = r#"{
        "toolArgs": "not-json",
        "command": "cat /tmp/fallback.csv"
    }"#;
    let cap = normalize_agent_event(Some("copilot"), payload).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/tmp/fallback.csv"));
}

#[test]
fn copilot_cli_unknown_shape_is_a_noop() {
    let payload = r#"{ "unexpected": true }"#;
    let cap = normalize_agent_event(Some("copilot"), payload);
    assert_eq!(cap.and_then(|c| c.path), None);
}

// ============================================================================
// Spec 046: Value Extraction and Source Recording Hardening Tests
// ============================================================================

// ---- T001 [US1]: Unspaced CSV rows & auto format stability ----

#[test]
fn unspaced_csv_rows_extract_independent_cell_numbers() {
    let content = "10,200,300\n1.5,200\n10,20,30\n1.5,2.5\n";
    for format in [
        rgt::hooks::parser::NumberFormat::Auto,
        rgt::hooks::parser::NumberFormat::Us,
    ] {
        let outcome = extract_values_from_content(content, format);
        assert_eq!(
            outcome.skipped_malformed, 0,
            "zero numbers should be skipped as malformed in unspaced CSV rows for {:?}",
            format
        );
        let extracted_nums: Vec<f64> = outcome
            .values
            .into_iter()
            .map(|v| match v.value {
                rgt::types::ValueData::Number(n) => n,
                _ => panic!("expected Number"),
            })
            .collect();
        assert_eq!(
            extracted_nums,
            vec![10.0, 200.0, 300.0, 1.5, 200.0, 10.0, 20.0, 30.0, 1.5, 2.5],
            "all 10 individual cell values must be extracted without merging across commas"
        );
    }
}

#[test]
fn unspaced_csv_leading_group_over_three_digits_splits() {
    let content = "12345,678\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![12345.0, 678.0]);
}

#[test]
fn auto_format_on_unspaced_csv_row_does_not_switch_to_eu() {
    let content = "1.5,2\n";
    let outcome = extract_values_from_content(content, rgt::hooks::parser::NumberFormat::Auto);
    let extracted_nums: Vec<f64> = outcome
        .values
        .into_iter()
        .map(|v| match v.value {
            rgt::types::ValueData::Number(n) => n,
            _ => panic!("expected Number"),
        })
        .collect();
    assert_eq!(extracted_nums, vec![1.5, 2.0]);
}

// ---- T002 [US2]: Full ISO-8601 / RFC 3339 offsets & local datetimes ----

#[test]
fn offset_and_local_datetimes_do_not_leak_numbers() {
    let content = "recorded 2026-01-15T10:30:00-03:00 and updated 2026-01-15T10:30:00\n";
    let outcome = extract_values_from_content(content, rgt::hooks::parser::NumberFormat::Auto);

    let mut dates = Vec::new();
    let mut numbers = Vec::new();
    for v in outcome.values {
        match v.value {
            rgt::types::ValueData::Date(dt) => dates.push(dt),
            rgt::types::ValueData::Number(n) => numbers.push(n),
            _ => {}
        }
    }
    assert_eq!(dates.len(), 2, "must parse exactly 2 dates");
    assert_eq!(
        dates[0].to_rfc3339(),
        "2026-01-15T13:30:00+00:00",
        "offset timestamp -03:00 must convert to UTC"
    );
    assert_eq!(
        dates[1].to_rfc3339(),
        "2026-01-15T10:30:00+00:00",
        "timezone-less local datetime must parse as UTC"
    );
    assert!(
        numbers.is_empty(),
        "zero number nodes must leak from timestamps, got: {:?}",
        numbers
    );
}

#[test]
fn positive_offset_timestamp_parses_to_utc() {
    let content = "created 2026-01-15T10:30:00+05:30\n";
    let outcome = extract_values_from_content(content, rgt::hooks::parser::NumberFormat::Auto);
    assert_eq!(outcome.values.len(), 1);
    match &outcome.values[0].value {
        rgt::types::ValueData::Date(dt) => {
            assert_eq!(dt.to_rfc3339(), "2026-01-15T05:00:00+00:00");
        }
        _ => panic!("expected Date"),
    }
}

#[test]
fn invalid_calendar_date_spans_are_masked_never_leaking_numbers() {
    let content = "dates: 2026-02-30 and 2026-13-45T99:99:99Z\n";
    let outcome = extract_values_from_content(content, rgt::hooks::parser::NumberFormat::Auto);
    let numbers: Vec<f64> = outcome
        .values
        .into_iter()
        .filter_map(|v| match v.value {
            rgt::types::ValueData::Number(n) => Some(n),
            _ => None,
        })
        .collect();
    assert!(
        numbers.is_empty(),
        "invalid dates must not shatter into number nodes, got: {:?}",
        numbers
    );
    assert!(
        outcome.skipped_malformed >= 1,
        "invalid dates must be counted as skipped_malformed"
    );
}

// ---- T003 [US3]: Scientific notation, unit suffixes, currency negatives, float guards ----

#[test]
fn scientific_notation_extracts_full_significand_and_exponent() {
    let content = "values: 1.5e10, 1.5e-4, -2.5E-3, 1e6\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![1.5e10, 0.00015, -0.0025, 1_000_000.0]);
}

#[test]
fn unit_suffixes_do_not_backtrack_to_decimal_point() {
    let content = "specs: 12.5kg, 99.9ms, 100%\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![12.5, 99.9, 100.0]);
}

#[test]
fn currency_symbols_preserve_negative_signs() {
    let content = "balance: -$1,200.00 and ($500.25) and -€500 and -£42.50\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![-1200.0, -500.25, -500.0, -42.5]);
}

#[test]
fn multi_hyphen_cli_flags_are_not_unary_minus() {
    let content = "flag: --100 and ---50\n";
    let n = nums(content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(n, vec![100.0, 50.0]);
}

#[test]
fn non_finite_numbers_are_skipped_and_negative_zero_canonicalized() {
    let huge = "1".repeat(320);
    let content = format!("val: {huge} and -0.0\n");
    let outcome = extract_values_from_content(&content, rgt::hooks::parser::NumberFormat::Us);
    assert_eq!(
        outcome.skipped_malformed, 1,
        "huge float overflow must be skipped"
    );
    assert_eq!(outcome.values.len(), 1);
    match outcome.values[0].value {
        rgt::types::ValueData::Number(n) => {
            assert_eq!(n, 0.0);
            assert!(n.is_sign_positive(), "-0.0 must be normalized to +0.0");
        }
        _ => panic!("expected Number"),
    }
}

#[test]
fn millions_and_billions_stay_single_numbers_while_csv_and_uuids_behave_cleanly() {
    let prose = "Revenue: 1,000,000 and budget $12,345,678\n";
    assert_eq!(
        nums(prose, rgt::hooks::parser::NumberFormat::Auto),
        vec![1_000_000.0, 12_345_678.0]
    );

    let csv_sci = "10,1.5e10\n";
    assert_eq!(
        nums(csv_sci, rgt::hooks::parser::NumberFormat::Auto),
        vec![10.0, 1.5e10]
    );

    let ids =
        "commit 7e3a9f1 and 0x1a2b and uuid 96a3adc0-f76e-4faf-81e6-5b0578c2c46d and 1st place\n";
    assert!(
        nums(ids, rgt::hooks::parser::NumberFormat::Auto).is_empty(),
        "hex strings, UUIDs, and ordinals must not leak bogus numbers"
    );
}

#[test]
fn cursor_and_copilot_reject_write_and_edit_tools_and_copilot_tool_args_extracts_content() {
    for agent in ["cursor", "copilot"] {
        for tool in ["Write", "Edit", "MultiEdit", "create_file", "write_file"] {
            let payload = format!(
                r#"{{"event":"PostToolUse","tool_name":"{tool}","tool_input":{{"file_path":"a.csv"}},"tool_response":{{"content":"x,10\n"}}}}"#
            );
            let cap = normalize_agent_event(Some(agent), &payload).unwrap();
            assert!(
                !cap.is_value_capture_eligible(),
                "{agent} must not capture values from {tool} tool calls"
            );
        }
    }

    let copilot_with_output = r#"{
        "event": "PostToolUse",
        "tool": "Read",
        "toolArgs": "{\"path\": \"/abs/report.csv\"}",
        "output": "metric,55\n"
    }"#;
    let cap = normalize_agent_event(Some("copilot"), copilot_with_output).unwrap();
    assert_eq!(cap.path.as_deref(), Some("/abs/report.csv"));
    assert_eq!(cap.content.as_deref(), Some("metric,55\n"));
}

#[test]
fn extract_path_from_command_handles_shell_arrays_newlines_python_sed_redirection_and_grep() {
    for shell_bin in ["/bin/zsh", "/bin/bash", "zsh"] {
        let payload = format!(
            r#"{{"event":"PostToolUse","tool_name":"local_shell","tool_input":{{"cmd":["{shell_bin}","-lc","cat /tmp/data.csv"]}},"tool_response":{{"output":"amount,42\n"}}}}"#
        );
        let cap = normalize_agent_event(Some("codex"), &payload).unwrap();
        assert_eq!(
            cap.read_target.as_deref(),
            Some("/tmp/data.csv"),
            "shell array with {shell_bin} must unwrap -lc"
        );
    }

    assert_eq!(
        extract_path_from_command("cd subdir\ncat data.csv"),
        Some(
            std::path::Path::new("subdir")
                .join("data.csv")
                .to_string_lossy()
                .to_string()
        )
    );
    assert_eq!(
        extract_path_from_command("python3 -c 'print(1)' && cat data.csv"),
        Some("data.csv".to_string())
    );
    assert_eq!(
        extract_path_from_command("sed -i 's/1/2/' data.csv"),
        None,
        "sed -i is an in-place edit, not a read"
    );
    assert_eq!(
        extract_path_from_command("sed -n '1,5p' data.csv > out.csv"),
        Some("data.csv".to_string()),
        "redirection target must not be picked as read source"
    );
    assert_eq!(
        extract_path_from_command("git status | grep foo"),
        None,
        "piped grep with only a pattern and no file argument must return None"
    );
    assert_eq!(
        extract_path_from_command("grep foo data.csv"),
        Some("data.csv".to_string())
    );
}

#[test]
fn us1_modernized_agent_dialects_parse_2026_and_legacy_shapes() {
    // Gemini CLI AfterTool read_file + llmContent, plus error rejection
    let gemini_ok = r#"{
        "hook_event_name": "AfterTool",
        "cwd": "/repo",
        "tool_name": "read_file",
        "tool_input": { "file_path": "data.csv" },
        "tool_response": { "llmContent": "revenue,cost\n100,40\n", "error": null }
    }"#;
    let cap = normalize_agent_event(Some("gemini"), gemini_ok).unwrap();
    assert_eq!(cap.path.as_deref(), Some("data.csv"));
    assert_eq!(
        cap.completed_content.as_deref(),
        Some("revenue,cost\n100,40\n")
    );
    assert_eq!(cap.cwd.as_deref(), Some("/repo"));
    assert!(cap.is_value_capture_eligible());

    let gemini_err = r#"{
        "hook_event_name": "AfterTool",
        "tool_name": "read_file",
        "tool_input": { "file_path": "data.csv" },
        "tool_response": { "llmContent": "100\n", "error": "permission denied" }
    }"#;
    let err_cap = normalize_agent_event(Some("gemini"), gemini_err).unwrap();
    assert!(!err_cap.is_value_capture_eligible());

    // Copilot v1 object toolArgs + toolResult.textResultForLlm, and failure rejection
    let copilot_v1 = r#"{
        "cwd": "/repo",
        "toolName": "view",
        "toolArgs": { "path": "data.csv" },
        "toolResult": { "resultType": "success", "textResultForLlm": "100\n" }
    }"#;
    let cp = normalize_agent_event(Some("copilot"), copilot_v1).unwrap();
    assert_eq!(cp.path.as_deref(), Some("data.csv"));
    assert_eq!(cp.completed_content.as_deref(), Some("100\n"));
    assert!(cp.is_value_capture_eligible());

    let copilot_fail = r#"{
        "toolName": "view",
        "toolArgs": { "path": "data.csv" },
        "toolResult": { "resultType": "failure", "textResultForLlm": "100\n" }
    }"#;
    assert!(!normalize_agent_event(Some("copilot"), copilot_fail)
        .unwrap()
        .is_value_capture_eligible());

    // Vibe post_tool read_file & bash, plus pre_tool rejection
    let vibe_read = r#"{
        "hook_event_name": "post_tool",
        "tool_name": "read_file",
        "tool_input": { "path": "metrics.csv" },
        "tool_response": { "content": "val,77\n" }
    }"#;
    let vp = normalize_agent_event(Some("vibe"), vibe_read).unwrap();
    assert_eq!(vp.path.as_deref(), Some("metrics.csv"));
    assert_eq!(vp.completed_content.as_deref(), Some("val,77\n"));
    assert!(vp.is_value_capture_eligible());

    let vibe_pre = vibe_read.replace("post_tool", "pre_tool");
    assert!(!normalize_agent_event(Some("vibe"), &vibe_pre)
        .unwrap()
        .is_value_capture_eligible());

    // Pi tool_result read & isError
    let pi_read = r#"{
        "toolName": "read",
        "input": { "path": "pi.csv" },
        "content": [{ "type": "text", "text": "score,99\n" }],
        "isError": false,
        "cwd": "/repo"
    }"#;
    let pp = normalize_agent_event(Some("pi"), pi_read).unwrap();
    assert_eq!(pp.path.as_deref(), Some("pi.csv"));
    assert_eq!(pp.completed_content.as_deref(), Some("score,99\n"));
    assert_eq!(pp.cwd.as_deref(), Some("/repo"));
    assert!(pp.is_value_capture_eligible());

    let pi_err = pi_read.replace("\"isError\": false", "\"isError\": true");
    assert!(!normalize_agent_event(Some("pi"), &pi_err)
        .unwrap()
        .is_value_capture_eligible());

    // Hermes post_tool_call read_file & terminal + legacy command fallback
    let hermes_read = r#"{
        "event": "post_tool_call",
        "tool_name": "read_file",
        "args": { "path": "h.csv" },
        "result": "n,123\n"
    }"#;
    let hp = normalize_agent_event(Some("hermes"), hermes_read).unwrap();
    assert_eq!(hp.path.as_deref(), Some("h.csv"));
    assert_eq!(hp.completed_content.as_deref(), Some("n,123\n"));
    assert!(hp.is_value_capture_eligible());

    let hermes_legacy = r#"{
        "event": "post_tool_call",
        "command": "cat legacy.csv",
        "stdout": "k,42\n"
    }"#;
    let hl = normalize_agent_event(Some("hermes"), hermes_legacy).unwrap();
    assert_eq!(hl.path.as_deref(), Some("legacy.csv"));
    assert_eq!(hl.completed_content.as_deref(), Some("k,42\n"));
    assert!(hl.is_value_capture_eligible());
}

#[test]
fn us2_claude_string_and_object_tool_response_and_cursor_tool_output() {
    // Claude Code plain-string tool_response (raw & line-numbered)
    let claude_str = r#"{
        "hook_event_name": "PostToolUse",
        "tool_name": "Read",
        "tool_input": { "file_path": "q1.csv" },
        "tool_response": "revenue,cost\n100,40\n",
        "cwd": "/repo"
    }"#;
    let c1 = normalize_agent_event(Some("claude-code"), claude_str).unwrap();
    assert_eq!(c1.path.as_deref(), Some("q1.csv"));
    assert_eq!(
        c1.completed_content.as_deref(),
        Some("revenue,cost\n100,40\n")
    );
    assert!(c1.is_value_capture_eligible());

    let claude_numbered = "\u{feff}{\"hook_event_name\":\"PostToolUse\",\"tool_name\":\"Read\",\"tool_input\":{\"file_path\":\"q1.csv\"},\"tool_response\":\"     1\\trevenue\\n     2\\t100\\n\"}";
    let c2 = normalize_agent_event(Some("claude-code"), claude_numbered).unwrap();
    assert_eq!(c2.completed_content.as_deref(), Some("revenue\n100\n"));
    assert!(c2.is_value_capture_eligible());

    // Structured object fallback + PDF envelope preservation
    let claude_pdf = r#"{
        "hook_event_name": "PostToolUse",
        "tool_name": "Read",
        "tool_input": { "file_path": "invoice.pdf" },
        "tool_response": { "type": "pdf", "file": { "base64": "JVBERi0xLjQ=" } }
    }"#;
    let c3 = normalize_agent_event(Some("claude-code"), claude_pdf).unwrap();
    assert_eq!(c3.pdf_base64.as_deref(), Some("JVBERi0xLjQ="));
    assert!(c3.is_value_capture_eligible());

    // Cursor postToolUse Read & Shell with tool_output and workspace_roots
    let cursor_read = r#"{
        "hook_event_name": "postToolUse",
        "tool_name": "Read",
        "tool_input": { "file_path": "cursor.csv" },
        "tool_output": "price,19.99\n",
        "workspace_roots": ["/repo"]
    }"#;
    let cur_r = normalize_agent_event(Some("cursor"), cursor_read).unwrap();
    assert_eq!(cur_r.path.as_deref(), Some("cursor.csv"));
    assert_eq!(cur_r.completed_content.as_deref(), Some("price,19.99\n"));
    assert_eq!(cur_r.cwd.as_deref(), Some("/repo"));
    assert!(cur_r.is_value_capture_eligible());

    let cursor_shell = r#"{
        "hook_event_name": "postToolUse",
        "tool_name": "Shell",
        "tool_input": { "command": "cat shell.csv" },
        "tool_output": "qty,5\n"
    }"#;
    let cur_s = normalize_agent_event(Some("cursor"), cursor_shell).unwrap();
    assert_eq!(cur_s.path.as_deref(), Some("shell.csv"));
    assert_eq!(cur_s.completed_content.as_deref(), Some("qty,5\n"));
    assert!(cur_s.is_value_capture_eligible());
}

#[test]
fn us3_cline_and_antigravity_dialects_enforce_capture_invariants() {
    // Cline PostToolUse read_file + toolResult
    let cline_ok = r#"{
        "hookName": "PostToolUse",
        "toolName": "read_file",
        "toolInput": { "file_path": "src/data.csv" },
        "toolResult": { "content": "metric,101\n", "success": true },
        "cwd": "/repo"
    }"#;
    let cp = normalize_agent_event(Some("cline"), cline_ok).unwrap();
    assert_eq!(cp.path.as_deref(), Some("src/data.csv"));
    assert_eq!(cp.completed_content.as_deref(), Some("metric,101\n"));
    assert_eq!(cp.phase, rgt::hooks::parser::CapturePhase::After);
    assert!(cp.is_value_capture_eligible());

    let cline_fail = cline_ok.replace("\"success\": true", "\"success\": false");
    assert!(!normalize_agent_event(Some("cline"), &cline_fail)
        .unwrap()
        .is_value_capture_eligible());

    let cline_cmd = r#"{
        "hookName": "PostToolUse",
        "toolName": "execute_command",
        "toolInput": { "command": "cat cmd.csv" },
        "toolResult": { "content": "n,5\n", "success": true }
    }"#;
    let cc = normalize_agent_event(Some("cline"), cline_cmd).unwrap();
    assert_eq!(cc.path.as_deref(), Some("cmd.csv"));
    assert!(cc.is_value_capture_eligible());

    // Antigravity PostToolUse: args-only NEVER becomes value-capture eligible
    let ag = r#"{
        "hookEventName": "PostToolUse",
        "toolCall": { "name": "view_file", "args": { "file_path": "ag.csv" } },
        "tool_response": { "content": "should_be_ignored,999\n" },
        "cwd": "/repo"
    }"#;
    let ap = normalize_agent_event(Some("antigravity"), ag).unwrap();
    assert_eq!(ap.path.as_deref(), Some("ag.csv"));
    assert_eq!(ap.phase, rgt::hooks::parser::CapturePhase::After);
    assert!(!ap.content_complete);
    assert!(ap.completed_content.is_none());
    assert!(!ap.is_value_capture_eligible());
}
