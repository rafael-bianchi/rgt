pub mod editor;
pub mod glue;
pub mod installer;
pub mod parser;
pub mod paths;
pub mod registration;

use crate::detection::{compute_blake3_hash_from_bytes, get_metadata_snapshot};
use crate::extract::pdf::{decode_pdf_base64, extract_pdf_text, render_additional_context};
use crate::hooks::parser::{extract_values_from_content, NumberFormat};
use crate::store::queries::get_setting;
use crate::store::DbStore;
use std::fs;
use std::io::{self, Read};
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

const MAX_HOOK_INPUT_BYTES: usize = 8 * 1024 * 1024;
const HOOK_STDIN_DEADLINE: Duration = Duration::from_millis(250);
pub const VALUE_LIMIT: usize = 10_000;

/// Processes a passive hook event (PreToolUse/PostToolUse) by reading tool event
/// JSON from stdin, normalizing it to the internal completed-read model
/// (per the `--agent` dialect), and recording numeric/date values only when a
/// qualifying result contains complete source content that matches the
/// current file snapshot. A path without returned content never triggers a
/// disk reread or creates source-backed values. For Claude Code native PDF
/// reads, the base64 envelope is decoded and extracted locally (spec 033).
/// Fails open (never blocks the agent): every error path returns `Ok(())` with
/// no stdout, except the Claude Code `additionalContext` injection which is
/// additive.
pub fn handle_passive_hook_event(event_type: &str, agent: Option<&str>) -> io::Result<()> {
    let canonical_agent = match agent {
        None => Some("claude-code".to_string()),
        Some(name) => crate::hooks::installer::resolve_agent_name(name),
    };
    let result = handle_passive_hook_event_inner(event_type, canonical_agent.as_deref());
    if event_type.eq_ignore_ascii_case("post") && canonical_agent.as_deref() == Some("antigravity")
    {
        println!("{{}}");
    }
    result
}

fn handle_passive_hook_event_inner(
    event_type: &str,
    canonical_agent: Option<&str>,
) -> io::Result<()> {
    if !event_type.eq_ignore_ascii_case("post") {
        return Ok(());
    }
    let Some(canonical_agent) = canonical_agent else {
        return Ok(()); // Unknown dialects remain fail-open and carry no attribution.
    };
    if !crate::hooks::installer::is_capture_capable_agent(canonical_agent) {
        return Ok(()); // Rules-only agents have no event capture path.
    }

    let Some(stdin_str) = read_bounded_hook_stdin() else {
        return Ok(());
    };

    let default_phase = if event_type.eq_ignore_ascii_case("post") {
        Some(crate::hooks::parser::CapturePhase::After)
    } else if event_type.eq_ignore_ascii_case("pre") {
        Some(crate::hooks::parser::CapturePhase::Before)
    } else {
        None
    };

    let capture = match crate::hooks::parser::normalize_agent_event_with_phase(
        Some(canonical_agent),
        &stdin_str,
        default_phase,
    ) {
        Some(c) => c,
        None => return Ok(()), // Fail-open non-blocking
    };

    if !capture.is_value_capture_eligible() {
        return Ok(());
    }

    // PDF envelope: decode, extract locally, record, and (claude-code only)
    // inject the extracted text back via PostToolUse additionalContext.
    if let Some(base64_str) = capture.pdf_base64.as_deref() {
        return handle_pdf_capture(event_type, Some(canonical_agent), &capture, base64_str);
    }

    let (Some(raw_path), Some(content)) = (
        capture.read_target.as_deref(),
        capture.completed_content.as_deref(),
    ) else {
        return Ok(()); // Nothing capturable
    };

    let path_buf = if !Path::new(raw_path).is_absolute() {
        if let Some(ref cwd) = capture.cwd {
            Path::new(cwd).join(raw_path)
        } else {
            std::path::PathBuf::from(raw_path)
        }
    } else {
        std::path::PathBuf::from(raw_path)
    };
    let path = path_buf.to_string_lossy().to_string();
    let path_obj = Path::new(&path);
    let Some((meta, hash)) = matching_file_snapshot(path_obj, content.as_bytes()) else {
        return Ok(()); // Path-only, partial, or changed snapshots never create roots.
    };

    let Some(root) = DbStore::find_project_root(".")
        .or_else(|| capture.cwd.as_deref().and_then(DbStore::find_project_root))
        .or_else(|| path_obj.parent().and_then(DbStore::find_project_root))
    else {
        return Ok(());
    };

    let mut db = match DbStore::open_in_project(&root) {
        Ok(d) => d,
        Err(_) => return Ok(()),
    };

    // FR-003: the passive path uses the persisted format (no flag available).
    let number_format = match get_setting(db.conn(), "number_format") {
        Ok(Some(raw)) => raw.parse().unwrap_or(NumberFormat::Auto),
        _ => NumberFormat::Auto,
    };

    let mut extraction = extract_values_from_content(content, number_format);
    if extraction.values.len() > VALUE_LIMIT {
        extraction.values.truncate(VALUE_LIMIT);
    }
    for value in &mut extraction.values {
        let Some(source_line) = value.line_number else {
            return Ok(());
        };
        value.line_number = capture
            .source_line_mapping
            .as_ref()
            .and_then(|lines| lines.get(source_line.saturating_sub(1) as usize))
            .copied();
        if value.line_number.is_none() {
            return Ok(());
        }
    }

    // FR-007: record the batch in a single transaction (all-or-nothing). On any
    // error, the transaction is dropped (rolled back) and the hook still fails
    // open — never blocks or partially records.
    let tx = match db
        .conn_mut()
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
    {
        Ok(tx) => tx,
        Err(_) => return Ok(()),
    };

    let stored_path = DbStore::normalize_path_for_project(&path, &root);
    if crate::store::queries::record_file_batch(
        &tx,
        &stored_path,
        &meta,
        &hash,
        &extraction.values,
        Some(canonical_agent),
    )
    .is_err()
    {
        return Ok(()); // rollback on drop; fail open
    }

    if tx.commit().is_err() {
        return Ok(());
    }

    Ok(())
}

/// Read hook input on a detached worker so a client that keeps stdin open
/// cannot hold the passive process. The byte limit bounds allocation and the
/// elapsed deadline also covers a slow stream that never reaches EOF.
fn read_bounded_hook_stdin() -> Option<String> {
    let mut input = ProcessStdin;
    read_bounded_input(&mut input)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookReadFailure {
    TimedOut,
    Failed,
}

trait HookInputSource {
    fn read(&mut self, maximum_bytes: usize, timeout: Duration)
        -> Result<Vec<u8>, HookReadFailure>;
}

struct ProcessStdin;

impl HookInputSource for ProcessStdin {
    fn read(
        &mut self,
        maximum_bytes: usize,
        timeout: Duration,
    ) -> Result<Vec<u8>, HookReadFailure> {
        let (sender, receiver) = mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let mut bytes = Vec::with_capacity(64 * 1024);
            let result = io::stdin()
                .take(maximum_bytes as u64)
                .read_to_end(&mut bytes);
            let _ = sender.send((result, bytes));
        });

        match receiver.recv_timeout(timeout) {
            Ok((Ok(_), bytes)) => Ok(bytes),
            Ok((Err(_), _)) => Err(HookReadFailure::Failed),
            Err(mpsc::RecvTimeoutError::Timeout) => Err(HookReadFailure::TimedOut),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(HookReadFailure::Failed),
        }
    }
}

fn read_bounded_input(source: &mut impl HookInputSource) -> Option<String> {
    let bytes = source
        .read(MAX_HOOK_INPUT_BYTES + 1, HOOK_STDIN_DEADLINE)
        .ok()?;
    if bytes.len() > MAX_HOOK_INPUT_BYTES {
        return None;
    }
    String::from_utf8(bytes).ok()
}

/// Handles a Claude Code PDF envelope capture (spec 033): base64-decode, run
/// local text extraction, record the extracted values into the provenance
/// graph (agent-agnostic), and for `--agent claude-code` inject the extracted
/// text back via `PostToolUse` `additionalContext` on stdout. Every error path
/// fails open: no crash, no non-zero exit, no stdout except the additive
/// claude-code injection.
fn handle_pdf_capture(
    _event_type: &str,
    agent: Option<&str>,
    capture: &crate::hooks::parser::NormalizedCapture,
    base64_str: &str,
) -> io::Result<()> {
    let decoded = match decode_pdf_base64(base64_str) {
        Some(d) => d,
        None => return Ok(()), // fail open: malformed base64
    };
    let extracted = match extract_pdf_text(&decoded) {
        Some(t) => t,
        None => return Ok(()), // fail open: extraction panicked
    };

    let is_claude = matches!(agent, None | Some("claude-code"));

    // Recording half is agent-agnostic (FR-002/FR-007): record any values even
    // when stdout injection is unsupported or the text is empty.
    let resolved_path = capture.read_target.as_deref().map(|raw_path| {
        if !Path::new(raw_path).is_absolute() {
            if let Some(ref cwd) = capture.cwd {
                Path::new(cwd).join(raw_path).to_string_lossy().to_string()
            } else {
                raw_path.to_string()
            }
        } else {
            raw_path.to_string()
        }
    });
    let recorded = resolved_path
        .as_deref()
        .map(|p| record_pdf_values(p, capture.cwd.as_deref(), &decoded, &extracted, agent))
        .transpose()?
        .unwrap_or(false);

    // Injection half is claude-code-only (FR-003/FR-004/FR-007).
    // If a target file path was provided but snapshot verification or recording failed,
    // suppress additionalContext injection so unverified content is not injected.
    if is_claude {
        if resolved_path.is_some() && !recorded {
            return Ok(());
        }
        let context = render_additional_context(&extracted);
        println!(
            "{}",
            serde_json::json!({
                "hookSpecificOutput": {
                    "hookEventName": "PostToolUse",
                    "additionalContext": context,
                }
            })
        );
    }

    Ok(())
}

/// Records values extracted from PDF text into the provenance graph, mirroring
/// the text-capture path. Returns whether a source document was upserted.
fn record_pdf_values(
    path: &str,
    cwd: Option<&str>,
    source_bytes: &[u8],
    text: &str,
    agent: Option<&str>,
) -> io::Result<bool> {
    let path_obj = Path::new(path);
    let Some((meta, hash)) = matching_file_snapshot(path_obj, source_bytes) else {
        return Ok(false);
    };

    let Some(root) = DbStore::find_project_root(".")
        .or_else(|| cwd.and_then(DbStore::find_project_root))
        .or_else(|| path_obj.parent().and_then(DbStore::find_project_root))
    else {
        return Ok(false);
    };

    let mut db = match DbStore::open_in_project(&root) {
        Ok(d) => d,
        Err(_) => return Ok(false),
    };
    let number_format = match get_setting(db.conn(), "number_format") {
        Ok(Some(raw)) => raw.parse().unwrap_or(NumberFormat::Auto),
        _ => NumberFormat::Auto,
    };
    let mut extraction = extract_values_from_content(text, number_format);
    if extraction.values.len() > VALUE_LIMIT {
        extraction.values.truncate(VALUE_LIMIT);
    }
    let tx = match db
        .conn_mut()
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
    {
        Ok(tx) => tx,
        Err(_) => return Ok(false),
    };
    let stored_path = DbStore::normalize_path_for_project(path, &root);
    if crate::store::queries::record_file_batch(
        &tx,
        &stored_path,
        &meta,
        &hash,
        &extraction.values,
        agent,
    )
    .is_err()
    {
        return Ok(false); // rollback on drop; fail open
    }
    if tx.commit().is_err() {
        return Ok(false);
    }
    Ok(true)
}

/// Reads a stable file snapshot and verifies that its exact bytes equal the
/// completed result delivered by the client. Metadata is sampled around the
/// read to reject files changed while RGT was checking them.
fn matching_file_snapshot(
    path: &Path,
    expected_bytes: &[u8],
) -> Option<(crate::detection::tier1::MetadataSnapshot, String)> {
    let before = get_metadata_snapshot(path).ok()?;
    let current = fs::read(path).ok()?;
    let after = get_metadata_snapshot(path).ok()?;
    let unchanged = before.mtime_nsec == after.mtime_nsec
        && before.file_size == after.file_size
        && before.dev == after.dev
        && before.ino == after.ino;
    if !unchanged || after.file_size != current.len() as u64 {
        return None;
    }
    let matches = current == expected_bytes
        || (current.ends_with(b"\n") && &current[..current.len() - 1] == expected_bytes)
        || (current.ends_with(b"\r\n") && &current[..current.len() - 2] == expected_bytes)
        || (expected_bytes.ends_with(b"\n")
            && &expected_bytes[..expected_bytes.len() - 1] == current.as_slice())
        || {
            // Normalize CRLF -> LF on both sides for multi-line CRLF files unwrapped by line-numbering tools
            let norm_cur: Vec<u8> = current.iter().copied().filter(|&b| b != b'\r').collect();
            let norm_exp: Vec<u8> = expected_bytes
                .iter()
                .copied()
                .filter(|&b| b != b'\r')
                .collect();
            norm_cur == norm_exp
                || (norm_cur.ends_with(b"\n") && norm_cur[..norm_cur.len() - 1] == norm_exp[..])
                || (norm_exp.ends_with(b"\n") && norm_exp[..norm_exp.len() - 1] == norm_cur[..])
        };
    if !matches {
        return None;
    }
    let hash = compute_blake3_hash_from_bytes(&current);
    Some((after, hash))
}

#[cfg(test)]
mod input_tests {
    use super::*;

    struct InjectedInput(Result<Vec<u8>, HookReadFailure>);

    impl HookInputSource for InjectedInput {
        fn read(
            &mut self,
            maximum_bytes: usize,
            timeout: Duration,
        ) -> Result<Vec<u8>, HookReadFailure> {
            assert_eq!(maximum_bytes, MAX_HOOK_INPUT_BYTES + 1);
            assert_eq!(timeout, HOOK_STDIN_DEADLINE);
            self.0.clone()
        }
    }

    #[test]
    fn bounded_input_accepts_limit_and_fails_open_on_oversize_or_stall() {
        let mut exact = InjectedInput(Ok(vec![b'a'; MAX_HOOK_INPUT_BYTES]));
        assert_eq!(
            read_bounded_input(&mut exact).unwrap().len(),
            MAX_HOOK_INPUT_BYTES
        );

        let mut oversized = InjectedInput(Ok(vec![b'a'; MAX_HOOK_INPUT_BYTES + 1]));
        assert!(read_bounded_input(&mut oversized).is_none());

        let mut stalled = InjectedInput(Err(HookReadFailure::TimedOut));
        assert!(read_bounded_input(&mut stalled).is_none());
    }
}
