#[cfg(test)]
mod tests {
    use rgt::hooks::parser::{extract_values_from_content, parse_hook_payload, NumberFormat};
    use rgt::types::ValueKind;
    use tempfile::tempdir;

    #[test]
    fn test_parse_post_tool_use_payload() {
        let payload_json = r#"{
            "event": "PostToolUse",
            "tool_name": "ReadLocalFile",
            "tool_input": { "path": "docs/budget.md" },
            "tool_response": { "content": "Budget: 15000. Start Date: 2026-01-01" }
        }"#;

        let parsed = parse_hook_payload(payload_json).unwrap();
        assert_eq!(parsed.event.as_deref(), Some("PostToolUse"));
        assert_eq!(
            parsed.tool_input.as_ref().unwrap().path.as_deref(),
            Some("docs/budget.md")
        );

        let content = parsed
            .tool_response
            .as_ref()
            .unwrap()
            .content
            .as_deref()
            .unwrap();
        let extracted = extract_values_from_content(content, NumberFormat::Auto).values;
        assert!(!extracted.is_empty());
        assert!(extracted
            .iter()
            .any(|v| v.value.kind() == ValueKind::Number));
        assert!(extracted.iter().any(|v| v.value.kind() == ValueKind::Date));
    }

    #[test]
    fn only_completed_exact_snapshot_records_values_lines_fingerprint_and_agent() {
        use rgt::detection::compute_blake3_hash_from_bytes;
        use rgt::store::queries::{
            get_source_document_by_path, list_all_nodes, list_capture_associations,
        };
        use std::io::Write;
        use std::process::{Command, Stdio};

        fn run_hook(dir: &std::path::Path, event: &str) -> std::process::Output {
            let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
                .args(["hook", "post", "--agent", "claude-code"])
                .current_dir(dir)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(event.as_bytes())
                .unwrap();
            child.wait_with_output().unwrap()
        }

        let dir = tempdir().unwrap();
        let file = dir.path().join("observed.csv");
        let file_path = file.to_string_lossy().into_owned();
        let content = "amount 42\ncreated 2026-01-01\n";
        std::fs::write(&file, content).unwrap();
        assert!(Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["init", "--agent", "codex"])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .status
            .success());

        let success = serde_json::json!({
            "event": "PostToolUse",
            "tool_name": "Read",
            "tool_input": {"file_path": &file_path},
            "tool_response": {"content": content}
        })
        .to_string();
        assert!(run_hook(dir.path(), &success).status.success());

        let db = rgt::store::DbStore::open_in_project(dir.path()).unwrap();
        let nodes = list_all_nodes(db.conn()).unwrap();
        assert_eq!(nodes.len(), 2);
        assert!(nodes
            .iter()
            .any(|node| { node.value.to_string_repr() == "42" && node.line_number == Some(1) }));
        assert!(nodes.iter().any(|node| {
            node.value.to_string_repr().starts_with("2026-01-01") && node.line_number == Some(2)
        }));
        let source = get_source_document_by_path(db.conn(), &file_path)
            .unwrap()
            .unwrap();
        assert_eq!(
            source.blake3_hash,
            compute_blake3_hash_from_bytes(content.as_bytes())
        );
        let associations = list_capture_associations(db.conn()).unwrap();
        assert_eq!(associations.len(), 2);
        assert!(associations.iter().all(|(_, agent)| agent == "claude-code"));

        // Duplicate success is idempotent. Path-only, partial, before, and
        // failed events, plus a changed snapshot, add no values or attribution.
        assert!(run_hook(dir.path(), &success).status.success());
        for event in [
            serde_json::json!({"event":"PostToolUse","tool_input":{"path":&file_path}}).to_string(),
            serde_json::json!({"event":"PostToolUse","tool_input":{"path":&file_path},"tool_response":{"content":content,"partial":true}}).to_string(),
            serde_json::json!({"event":"PreToolUse","tool_input":{"path":&file_path},"tool_response":{"content":content}}).to_string(),
            serde_json::json!({"event":"PostToolUse","success":false,"tool_input":{"path":&file_path},"tool_response":{"content":content}}).to_string(),
        ] {
            assert!(run_hook(dir.path(), &event).status.success());
        }
        std::fs::write(&file, "amount 99\n").unwrap();
        assert!(run_hook(dir.path(), &success).status.success());
        assert_eq!(list_all_nodes(db.conn()).unwrap().len(), 2);
        assert_eq!(list_capture_associations(db.conn()).unwrap().len(), 2);
    }

    #[test]
    fn explicit_error_fields_never_create_values_or_capture_associations() {
        use rgt::store::queries::{list_all_nodes, list_capture_associations};
        use std::io::Write;
        use std::process::{Command, Stdio};

        for agent in ["claude-code", "codex"] {
            let dir = tempdir().unwrap();
            let file = dir.path().join("source.txt");
            let content = "amount 47\n";
            std::fs::write(&file, content).unwrap();
            let db = rgt::store::DbStore::open_in_project(dir.path()).unwrap();
            let base = serde_json::json!({
                "event": "PostToolUse",
                "tool_name": "Read",
                "tool_input": {"file_path": file},
                "tool_response": {"content": content}
            });
            for (label, mut event) in [
                ("root-error", base.clone()),
                ("root-isError", base.clone()),
                ("result-isError", base.clone()),
            ] {
                match label {
                    "root-error" => event["error"] = serde_json::json!("read failed"),
                    "root-isError" => event["isError"] = serde_json::json!(true),
                    "result-isError" => event["tool_response"]["isError"] = serde_json::json!(true),
                    _ => unreachable!(),
                }
                let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
                    .args(["hook", "post", "--agent", agent])
                    .current_dir(dir.path())
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .unwrap();
                child
                    .stdin
                    .take()
                    .unwrap()
                    .write_all(event.to_string().as_bytes())
                    .unwrap();
                let output = child.wait_with_output().unwrap();
                assert!(output.status.success(), "{agent}/{label}");
                assert!(output.stdout.is_empty(), "{agent}/{label}");
                assert!(
                    list_all_nodes(db.conn()).unwrap().is_empty(),
                    "{agent}/{label}"
                );
                assert!(
                    list_capture_associations(db.conn()).unwrap().is_empty(),
                    "{agent}/{label}"
                );
            }
        }
    }

    #[test]
    fn all_registered_dialects_return_a_neutral_noop_for_resultless_events() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        for agent in [
            "claude-code",
            "cursor",
            "copilot",
            "gemini",
            "vibe",
            "opencode",
            "pi",
            "hermes",
            "codex",
            "windsurf",
            "cline",
            "antigravity",
            "kilocode",
        ] {
            let input = serde_json::json!({
                "event": "PostToolUse",
                "tool_name": "Read",
                "tool_input": {"file_path": "/no/such/source.txt"}
            })
            .to_string();
            let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
                .args(["hook", "post", "--agent", agent])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child
                .stdin
                .take()
                .unwrap()
                .write_all(input.as_bytes())
                .unwrap();
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{agent} must fail open");
            if agent == "antigravity" {
                assert_eq!(
                    String::from_utf8_lossy(&output.stdout).trim(),
                    "{}",
                    "antigravity neutral no-op must return {{}}"
                );
            } else {
                assert!(
                    output.stdout.is_empty(),
                    "{agent} neutral no-op must be empty"
                );
            }
        }
    }

    #[cfg(unix)]
    #[test]
    fn missing_direct_hook_executable_is_neutral_under_shell_fallback() {
        use std::process::Command;
        let output = Command::new("sh")
            .args([
                "-c",
                "'/definitely/moved/rgt' hook post --agent codex 2>/dev/null || true",
            ])
            .output()
            .unwrap();
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }

    #[test]
    fn passive_hook_in_uninitialized_directory_creates_no_store_and_exits_zero() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let dir = tempdir().unwrap();
        let file_path = dir.path().join("test.csv");
        std::fs::write(&file_path, "amount,100\n").unwrap();

        let event = serde_json::json!({
            "event": "PostToolUse",
            "tool_name": "Read",
            "tool_input": { "file_path": file_path.to_string_lossy() },
            "tool_response": { "content": "amount,100\n" }
        })
        .to_string();

        let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["hook", "post", "--agent", "claude-code"])
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        child
            .stdin
            .take()
            .unwrap()
            .write_all(event.as_bytes())
            .unwrap();

        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "hook must exit 0");
        assert!(
            !dir.path().join(".rgt").exists(),
            "passive hook must not create .rgt in uninitialized directory"
        );
    }

    #[test]
    fn opencode_captures_newline_terminated_file() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let dir = tempdir().unwrap();
        assert!(Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["init", "--agent", "opencode"])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .status
            .success());

        let file_path = dir.path().join("numbers.txt");
        // POSIX file with trailing newline
        std::fs::write(&file_path, "total: 42\n").unwrap();

        // OpenCode display text strips trailing newline
        let path_str = file_path.to_string_lossy().to_string();
        let payload = serde_json::json!({
            "event": "tool.execute.after",
            "tool": "read",
            "args": {"filePath": path_str},
            "result": {
                "title": path_str,
                "output": "<content>\n1: total: 42\n</content>",
                "metadata": {
                    "truncated": false,
                    "display": {
                        "type": "file",
                        "path": path_str,
                        "text": "total: 42",
                        "lineStart": 1,
                        "lineEnd": 1,
                        "totalLines": 1,
                        "truncated": false
                    }
                }
            }
        });

        let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["hook", "post", "--agent", "opencode"])
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();

        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.to_string().as_bytes())
            .unwrap();

        let output = child.wait_with_output().unwrap();
        assert!(output.status.success(), "hook must succeed");

        let db = rgt::store::DbStore::open_in_project(dir.path()).unwrap();
        let nodes = rgt::store::queries::list_all_nodes(db.conn()).unwrap();
        assert_eq!(
            nodes.len(),
            1,
            "OpenCode should capture node from newline-terminated file"
        );
        assert_eq!(nodes[0].value.to_string_repr(), "42");
    }

    #[test]
    fn cline_post_tool_use_captures_and_antigravity_emits_empty_json_with_zero_nodes() {
        use std::io::Write;
        use std::process::{Command, Stdio};

        let dir = tempdir().unwrap();
        assert!(Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["init", "--agent", "cline"])
            .current_dir(dir.path())
            .output()
            .unwrap()
            .status
            .success());

        let csv_path = dir.path().join("cline_data.csv");
        let csv_content = "revenue,88\n";
        std::fs::write(&csv_path, csv_content).unwrap();

        let cline_payload = serde_json::json!({
            "hookName": "PostToolUse",
            "toolName": "read_file",
            "toolInput": { "file_path": csv_path.to_string_lossy() },
            "toolResult": { "content": csv_content, "success": true },
            "cwd": dir.path().to_string_lossy()
        });
        let mut child = Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["hook", "post", "--agent", "cline", "--rgt-managed"])
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(cline_payload.to_string().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());

        let db = rgt::store::DbStore::open_in_project(dir.path()).unwrap();
        let nodes = rgt::store::queries::list_all_nodes(db.conn()).unwrap();
        assert_eq!(nodes.len(), 1);
        assert_eq!(nodes[0].value.to_string_repr(), "88");

        // Antigravity PostToolUse must ALWAYS print `{}` across valid, empty,
        // malformed, and oversized payloads, and must NEVER add value nodes.
        let valid_ag = serde_json::json!({
            "hookEventName": "PostToolUse",
            "toolCall": { "name": "view_file", "args": { "file_path": csv_path.to_string_lossy() } },
            "cwd": dir.path().to_string_lossy()
        })
        .to_string();
        let oversized = format!("{{\"data\":\"{}\"}}", "x".repeat(9 * 1024 * 1024));
        for input in [valid_ag.as_str(), "", "{ broken json", oversized.as_str()] {
            let mut ag_child = Command::new(env!("CARGO_BIN_EXE_rgt"))
                .args(["hook", "post", "--agent", "antigravity", "--rgt-managed"])
                .current_dir(dir.path())
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            let mut stdin = ag_child.stdin.take().unwrap();
            if let Err(err) = stdin.write_all(input.as_bytes()) {
                assert_eq!(
                    err.kind(),
                    std::io::ErrorKind::BrokenPipe,
                    "unexpected stdin error: {err}"
                );
            }
            drop(stdin);
            let ag_out = ag_child.wait_with_output().unwrap();
            assert!(ag_out.status.success());
            let stdout = String::from_utf8_lossy(&ag_out.stdout);
            assert_eq!(stdout.trim(), "{}", "antigravity must print {{}} on stdout");
        }

        // Stalled stdin held open past the 250 ms deadline must fail open quickly with `{}`.
        let mut stalled_child = Command::new(env!("CARGO_BIN_EXE_rgt"))
            .args(["hook", "post", "--agent", "antigravity", "--rgt-managed"])
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut held_stdin = stalled_child.stdin.take().unwrap();
        let _ = held_stdin.write_all(b"{\"toolCall\":");
        let start = std::time::Instant::now();
        let stalled_out = stalled_child.wait_with_output().unwrap();
        let elapsed = start.elapsed();
        drop(held_stdin);
        assert!(stalled_out.status.success());
        assert_eq!(
            String::from_utf8_lossy(&stalled_out.stdout).trim(),
            "{}",
            "antigravity must print {{}} on stdout when stdin stalls"
        );
        assert!(
            elapsed < std::time::Duration::from_secs(1),
            "stalled stdin exceeded sub-second budget: {elapsed:?}"
        );

        let nodes_after = rgt::store::queries::list_all_nodes(db.conn()).unwrap();
        assert_eq!(
            nodes_after.len(),
            1,
            "antigravity must never create new root nodes"
        );
    }

    #[cfg(unix)]
    #[test]
    fn cline_posix_hook_script_captures_quickly_and_fails_open_on_stalled_stdin() {
        use std::io::Write;
        use std::os::unix::fs::PermissionsExt;
        use std::process::{Command, Stdio};

        let dir = tempfile::tempdir().unwrap();
        let db = rgt::store::DbStore::open_in_project(dir.path()).unwrap();
        let data_path = dir.path().join("cline_data.csv");
        let content = "metric,9182\n";
        std::fs::write(&data_path, content).unwrap();

        let hook_path = dir.path().join("PostToolUse");
        std::fs::write(
            &hook_path,
            rgt::hooks::glue::cline_posix_hook(env!("CARGO_BIN_EXE_rgt")),
        )
        .unwrap();
        std::fs::set_permissions(&hook_path, std::fs::Permissions::from_mode(0o755)).unwrap();

        let payload = serde_json::json!({
            "hookName": "PostToolUse",
            "cwd": dir.path().to_string_lossy(),
            "toolName": "read_file",
            "toolInput": { "file_path": data_path.to_string_lossy() },
            "toolResult": { "content": content, "success": true }
        })
        .to_string();

        let start = std::time::Instant::now();
        let mut child = Command::new(&hook_path)
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(payload.as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let elapsed = start.elapsed();
        assert!(out.status.success(), "cline posix hook must exit 0");
        assert!(
            out.stdout.is_empty(),
            "cline posix hook must emit no stdout"
        );
        assert!(
            elapsed < std::time::Duration::from_millis(750),
            "normal cline posix hook leaked watchdog sleep: {elapsed:?}"
        );
        let nodes = rgt::store::queries::list_all_nodes(db.conn()).unwrap();
        assert_eq!(nodes.len(), 1, "cline posix hook must capture 9182");

        // Stalled stdin held open without EOF must still exit 0 within ~1 s without hanging.
        let mut stalled = Command::new(&hook_path)
            .current_dir(dir.path())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let mut held_stdin = stalled.stdin.take().unwrap();
        let _ = held_stdin.write_all(b"{\"hookName\":");
        let stall_start = std::time::Instant::now();
        let stalled_out = stalled.wait_with_output().unwrap();
        let stall_elapsed = stall_start.elapsed();
        drop(held_stdin);
        assert!(stalled_out.status.success());
        assert!(
            stall_elapsed < std::time::Duration::from_secs(1),
            "stalled cline posix hook hung past budget: {stall_elapsed:?}"
        );
        assert_eq!(
            rgt::store::queries::list_all_nodes(db.conn())
                .unwrap()
                .len(),
            1
        );
    }
}
