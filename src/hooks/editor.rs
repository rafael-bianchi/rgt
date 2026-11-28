//! Format-preserving configuration editors used by the installer.
//!
//! Every edit here guarantees that bytes RGT does not manage are preserved
//! verbatim (spec FR-001/SC-001): JSON edits are text splices computed from the
//! `jsonc-parser` AST's `Ranged` spans, TOML edits go through `toml_edit`'s
//! document model (comments/formatting/order preserved), and text/rules blocks
//! are replaced only between paired markers. Unparsable or unmergeable input
//! returns [`ConfigEditError`] — never a silent "treat as empty" fallback
//! (spec FR-003).

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use jsonc_parser::ast::{Array, Object, Value};
use jsonc_parser::common::Ranged;
use jsonc_parser::{parse_to_ast, CollectOptions, ParseOptions};
use serde_json::Map as JsonMap;

/// An error produced while reading, parsing, or editing a configuration file.
#[derive(Debug, Clone)]
pub struct ConfigEditError {
    /// The config file path, when known.
    pub path: Option<String>,
    /// Human-readable reason, user-recoverable (what / which file / how to fix).
    pub reason: String,
    /// Path of a backup written before an attempted edit, when one exists.
    pub backup_path: Option<String>,
}

impl ConfigEditError {
    pub fn new(path: Option<String>, reason: impl Into<String>) -> Self {
        Self {
            path,
            reason: reason.into(),
            backup_path: None,
        }
    }

    /// Error without a file-path context (pure text-level failures).
    pub fn msg(reason: impl Into<String>) -> Self {
        Self::new(None, reason)
    }
}

impl std::fmt::Display for ConfigEditError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match &self.path {
            Some(p) => write!(f, "{}: {}", p, self.reason),
            None => write!(f, "{}", self.reason),
        }
    }
}

impl std::error::Error for ConfigEditError {}

/// Reads a config file; a missing file yields the empty string (caller decides
/// whether that means "fresh"). Read/IO failures are loud errors (FR-003).
pub fn read_config(path: &Path) -> Result<String, ConfigEditError> {
    if !path.exists() {
        return Ok(String::new());
    }
    fs::read_to_string(path).map_err(|e| {
        ConfigEditError::new(
            Some(path.display().to_string()),
            format!("failed to read config file: {e}"),
        )
    })
}

/// Writes `content` to `path`, creating parent directories as needed.
pub fn write_config(path: &Path, content: &str) -> Result<(), ConfigEditError> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    fs::write(path, content).map_err(|e| {
        ConfigEditError::new(
            Some(path.display().to_string()),
            format!("failed to write config file: {e}"),
        )
    })
}

/// Writes `content` to `path`, first creating a `<path>.rgt.bak` backup when the
/// file already exists (FR-004). Failure messages include the backup path.
pub fn write_config_with_backup(path: &Path, content: &str) -> Result<(), ConfigEditError> {
    let backup = backup_before_write(path).map_err(|e| {
        ConfigEditError::new(
            Some(path.display().to_string()),
            format!("failed to back up config file before writing: {e}"),
        )
    })?;
    if let Err(mut e) = write_config(path, content) {
        e.backup_path = backup.as_ref().map(|b| b.display().to_string());
        return Err(e);
    }
    Ok(())
}

/// Copies an existing file to `<path>.rgt.bak` before any write that modifies
/// it. Returns the backup path, or `None` when the file does not exist yet.
/// Backups are never auto-deleted (spec assumption; SC-006).
pub fn backup_before_write(path: &Path) -> io::Result<Option<PathBuf>> {
    if !path.exists() {
        return Ok(None);
    }
    let backup = PathBuf::from(format!("{}.rgt.bak", path.display()));
    if !backup.exists() {
        fs::copy(path, &backup)?;
    }
    Ok(Some(backup))
}

// ---------------------------------------------------------------------------
// JSONC: merge RGT hook entries into a JSON/JSONC document, byte-for-byte
// ---------------------------------------------------------------------------

/// Ensures the nested structure described by `desired` exists inside the JSONC
/// `text`, merging RGT entries into existing hook arrays and preserving all
/// untouched bytes (comments, formatting, foreign hook groups) verbatim.
///
/// `desired` is a JSON object describing the full target subtree, e.g.
/// `{"hooks": {"PostToolUse": [<rgt-group>], "PreToolUse": [<rgt-group>]}}`.
///
/// Returns the edited text and whether anything changed.
pub fn jsonc_merge_hook_entries(
    text: &str,
    desired: &serde_json::Value,
) -> Result<(String, bool), ConfigEditError> {
    jsonc_merge_hook_entries_with_force(text, desired, false)
}

/// Merges RGT hook entries into a JSONC document with an optional `force` flag
/// that rewrites existing RGT hook entries even if their commands and shapes match.
pub fn jsonc_merge_hook_entries_with_force(
    text: &str,
    desired: &serde_json::Value,
    force: bool,
) -> Result<(String, bool), ConfigEditError> {
    let Some(desired_obj) = desired.as_object() else {
        return Err(ConfigEditError::msg(
            "desired RGT structure must be a JSON object",
        ));
    };
    if desired_obj.is_empty() {
        return Ok((text.to_string(), false));
    }

    // Empty/whitespace-only files are "effectively absent" (spec assumption):
    // treat them as an empty object so the desired structure is created.
    let source = if text.trim().is_empty() { "{}" } else { text };

    let parsed = parse_to_ast(source, &CollectOptions::default(), &ParseOptions::default())
        .map_err(|e| {
            ConfigEditError::msg(format!(
                "unable to parse JSON/JSONC (comments and trailing commas are supported): {e}"
            ))
        })?;
    let Some(value) = parsed.value else {
        return Err(ConfigEditError::msg("config file contains no JSON value"));
    };
    let Value::Object(root) = value else {
        return Err(ConfigEditError::msg(
            "config file root must be a JSON object",
        ));
    };

    let mut edits = Vec::new();
    merge_into(&root, desired_obj, source, &mut edits, force)?;

    if edits.is_empty() {
        return Ok((text.to_string(), false));
    }
    let edited = apply_edits(source, edits);
    Ok((edited.clone(), edited != source))
}

/// Reports whether a JSONC artifact currently defines at least one nonempty
/// array under its top-level `hooks` object. Used to preserve Windsurf's
/// documented active-file precedence when choosing the workspace artifact.
pub fn jsonc_has_active_hooks(text: &str) -> Result<bool, ConfigEditError> {
    let source = if text.trim().is_empty() { "{}" } else { text };
    let parsed = parse_to_ast(source, &CollectOptions::default(), &ParseOptions::default())
        .map_err(|e| ConfigEditError::msg(format!("unable to parse JSON/JSONC: {e}")))?;
    let Some(value) = parsed.value else {
        return Err(ConfigEditError::msg("config file contains no JSON value"));
    };
    let Value::Object(root) = value else {
        return Err(ConfigEditError::msg(
            "config file root must be a JSON object",
        ));
    };
    let Some(hooks_prop) = root.get("hooks") else {
        return Ok(false);
    };
    let Value::Object(hooks) = &hooks_prop.value else {
        return Err(ConfigEditError::msg("`hooks` must be an object"));
    };
    Ok(hooks.properties.iter().any(
        |property| matches!(&property.value, Value::Array(array) if !array.elements.is_empty()),
    ))
}

/// Extracts native command callbacks only from the host's hook subtree. This
/// gives `rgt doctor` the parsed registration surface instead of broad text
/// substring matches that could be satisfied by comments or unrelated fields.
pub fn jsonc_hook_commands(text: &str) -> Result<Vec<String>, ConfigEditError> {
    Ok(jsonc_hook_callbacks(text)?
        .into_iter()
        .map(|callback| callback.command)
        .collect())
}

/// One command callback and the host structure that owns it. The fields let
/// `rgt doctor` validate the host event and callback-group schema separately
/// from the RGT CLI arguments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsonHookCallback {
    pub hook_path: String,
    pub event: String,
    pub matcher: Option<String>,
    pub group_index: usize,
    pub callback_index: usize,
    pub callback_count: usize,
    pub nested_callback_group: bool,
    pub callback_type: Option<String>,
    pub command: String,
}

/// Extracts JSON/JSONC callback commands together with their exact top-level
/// hook path, event key, and callback-group location.
pub fn jsonc_hook_callbacks(text: &str) -> Result<Vec<JsonHookCallback>, ConfigEditError> {
    let source = if text.trim().is_empty() { "{}" } else { text };
    let parsed = parse_to_ast(source, &CollectOptions::default(), &ParseOptions::default())
        .map_err(|e| ConfigEditError::msg(format!("unable to parse JSON/JSONC: {e}")))?;
    let Some(Value::Object(root)) = parsed.value else {
        return Err(ConfigEditError::msg(
            "config file root must be a JSON object",
        ));
    };
    let mut callbacks = Vec::new();
    for property in &root.properties {
        let key = property.name.as_str();
        let Value::Object(events) = &property.value else {
            continue;
        };
        let is_standard_hooks = key == "hooks" || key.ends_with(".hooks");
        let is_named_hook_group = !is_standard_hooks
            && events.properties.iter().any(|event| {
                matches!(
                    event.name.as_str(),
                    "PostToolUse"
                        | "PreToolUse"
                        | "SessionStart"
                        | "PreInvocation"
                        | "PostInvocation"
                        | "Stop"
                ) && matches!(&event.value, Value::Array(_))
            });
        if is_standard_hooks || is_named_hook_group {
            let disabled = is_named_hook_group
                && events
                    .get("enabled")
                    .is_some_and(|prop| matches!(&prop.value, Value::BooleanLit(b) if !b.value));
            if disabled {
                continue;
            }
            for event in &events.properties {
                let Value::Array(groups) = &event.value else {
                    continue;
                };
                for (group_index, group) in groups.elements.iter().enumerate() {
                    let Value::Object(group) = group else {
                        continue;
                    };
                    let nested = group.get_array("hooks");
                    let direct = group.get_string("command");
                    let matcher = group.get_string("matcher").map(|m| m.value.to_string());
                    let callback_count = nested.map_or(usize::from(direct.is_some()), |array| {
                        array.elements.len() + usize::from(direct.is_some())
                    });
                    if let Some(command) = direct {
                        callbacks.push(JsonHookCallback {
                            hook_path: key.to_string(),
                            event: event.name.as_str().to_string(),
                            matcher: matcher.clone(),
                            group_index,
                            callback_index: 0,
                            callback_count,
                            nested_callback_group: false,
                            callback_type: group
                                .get_string("type")
                                .map(|kind| kind.value.to_string()),
                            command: command.value.to_string(),
                        });
                    }
                    if let Some(nested) = nested {
                        for (callback_index, callback) in nested.elements.iter().enumerate() {
                            let Value::Object(callback) = callback else {
                                continue;
                            };
                            let Some(command) = callback.get_string("command") else {
                                continue;
                            };
                            callbacks.push(JsonHookCallback {
                                hook_path: key.to_string(),
                                event: event.name.as_str().to_string(),
                                matcher: matcher.clone(),
                                group_index,
                                callback_index,
                                callback_count,
                                nested_callback_group: true,
                                callback_type: callback
                                    .get_string("type")
                                    .map(|kind| kind.value.to_string()),
                                command: command.value.to_string(),
                            });
                        }
                    }
                }
            }
        }
    }
    Ok(callbacks)
}

/// Strips clearly RGT-owned hook entries from a 2-segment JSONC path (such as
/// `["hooks", "PreToolUse"]` or `["github.copilot.chat.hooks", "PostToolUse"]`).
/// Preserves unrelated hooks, comments, and formatting byte-for-byte.
/// Returns `(edited_text, changed, effectively_empty)` where `effectively_empty`
/// is true only when the root JSON object has no remaining properties and no
/// JSONC comments.
pub fn jsonc_remove_rgt_hook_entries(
    text: &str,
    hook_path: &[&str],
) -> Result<(String, bool, bool), ConfigEditError> {
    if text.trim().is_empty() {
        return Ok((text.to_string(), false, true));
    }
    if hook_path.len() != 2 {
        return Err(ConfigEditError::msg(
            "hook_path must contain [container, event]",
        ));
    }
    let parsed =
        parse_to_ast(text, &CollectOptions::default(), &ParseOptions::default()).map_err(|e| {
            ConfigEditError::msg(format!(
                "unable to parse JSON/JSONC (comments and trailing commas are supported): {e}"
            ))
        })?;
    let Some(value) = parsed.value else {
        return Err(ConfigEditError::msg("config file contains no JSON value"));
    };
    let Value::Object(root) = value else {
        return Err(ConfigEditError::msg(
            "config file root must be a JSON object",
        ));
    };

    let container_key = hook_path[0];
    let event_key = hook_path[1];
    let Some(container_prop) = root.get(container_key) else {
        return Ok((
            text.to_string(),
            false,
            jsonc_is_effectively_empty(text, &root),
        ));
    };
    let Value::Object(container_obj) = &container_prop.value else {
        return Err(ConfigEditError::msg(format!(
            "key `{container_key}` is not a JSON object"
        )));
    };
    let Some(event_prop) = container_obj.get(event_key) else {
        return Ok((
            text.to_string(),
            false,
            jsonc_is_effectively_empty(text, &root),
        ));
    };
    let Value::Array(event_arr) = &event_prop.value else {
        return Err(ConfigEditError::msg(format!(
            "key `{container_key}.{event_key}` is not a JSON array"
        )));
    };

    let mut rgt_idx = Vec::new();
    for (i, element) in event_arr.elements.iter().enumerate() {
        if element_has_rgt_command(element)? {
            rgt_idx.push(i);
        }
    }
    if rgt_idx.is_empty() {
        return Ok((
            text.to_string(),
            false,
            jsonc_is_effectively_empty(text, &root),
        ));
    }

    let edits = if rgt_idx.len() == event_arr.elements.len() {
        if container_obj.properties.len() == 1 {
            let prop_idx = root
                .properties
                .iter()
                .position(|p| p.name.as_str() == container_key)
                .ok_or_else(|| ConfigEditError::msg("internal error: expected JSON property"))?;
            remove_object_property_edits(text, &root, prop_idx)
        } else {
            let prop_idx = container_obj
                .properties
                .iter()
                .position(|p| p.name.as_str() == event_key)
                .ok_or_else(|| ConfigEditError::msg("internal error: expected JSON property"))?;
            remove_object_property_edits(text, container_obj, prop_idx)
        }
    } else {
        remove_array_elements_edits(text, event_arr, &rgt_idx)
    };

    let edited = apply_edits(text, edits);
    let reparsed = parse_to_ast(
        &edited,
        &CollectOptions::default(),
        &ParseOptions::default(),
    )
    .map_err(|e| ConfigEditError::msg(format!("edited JSON/JSONC failed validation: {e}")))?;
    let effectively_empty = match reparsed.value {
        Some(Value::Object(ref new_root)) => jsonc_is_effectively_empty(&edited, new_root),
        _ => false,
    };
    Ok((edited.clone(), edited != text, effectively_empty))
}

fn jsonc_is_effectively_empty(text: &str, root: &Object<'_>) -> bool {
    root.properties.is_empty() && !text.contains("//") && !text.contains("/*")
}

/// Checks whether an existing Copilot `rgt.json` file is compatible with RGT
/// ownership (`Ok(true)` for empty/`{}`, or an object containing only `version: 1`
/// and `hooks` whose commands are all RGT-managed). Returns `Ok(false)` on
/// non-object, wrong `version`, foreign keys, or non-RGT commands, and `Err` on
/// malformed JSON/JSONC.
pub fn jsonc_copilot_rgt_json_compatible(text: &str) -> Result<bool, ConfigEditError> {
    if text.trim().is_empty() {
        return Ok(true);
    }
    let parsed =
        parse_to_ast(text, &CollectOptions::default(), &ParseOptions::default()).map_err(|e| {
            ConfigEditError::msg(format!(
                "unable to parse JSON/JSONC (comments and trailing commas are supported): {e}"
            ))
        })?;
    let Some(Value::Object(root)) = parsed.value else {
        return Ok(false);
    };
    if root.properties.is_empty() {
        return Ok(true);
    }
    for prop in &root.properties {
        match prop.name.as_str() {
            "version" => {
                let is_v1 = matches!(&prop.value, Value::NumberLit(n) if n.value == "1");
                if !is_v1 {
                    return Ok(false);
                }
            }
            "hooks" => {}
            _ => return Ok(false),
        }
    }
    let commands = jsonc_hook_commands(text)?;
    if commands.is_empty() || commands.iter().any(|cmd| !is_rgt_command(cmd)) {
        return Ok(false);
    }
    Ok(true)
}

fn find_jsonc_comma(text: &str, start: usize, end: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let end = end.min(bytes.len());
    let mut i = start;
    while i < end {
        match bytes[i] {
            b'"' => {
                i += 1;
                while i < end {
                    if bytes[i] == b'\\' {
                        i = (i + 2).min(end);
                    } else if bytes[i] == b'"' {
                        i += 1;
                        break;
                    } else {
                        i += 1;
                    }
                }
            }
            b'/' if i + 1 < end && bytes[i + 1] == b'/' => {
                i += 2;
                while i < end && bytes[i] != b'\n' {
                    i += 1;
                }
            }
            b'/' if i + 1 < end && bytes[i + 1] == b'*' => {
                i += 2;
                while i + 1 < end && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                    i += 1;
                }
                i = (i + 2).min(end);
            }
            b',' => return Some(i),
            _ => i += 1,
        }
    }
    None
}

fn is_jsonc_ws(s: &str) -> bool {
    s.chars()
        .all(|c| c == ' ' || c == '\t' || c == '\r' || c == '\n')
}

fn consume_horizontal_ws(text: &str, mut offset: usize, limit: usize) -> usize {
    let bytes = text.as_bytes();
    let limit = limit.min(bytes.len());
    while offset < limit && (bytes[offset] == b' ' || bytes[offset] == b'\t') {
        offset += 1;
    }
    offset
}

fn remove_object_property_edits(text: &str, obj: &Object<'_>, prop_idx: usize) -> Vec<Edit> {
    let props = &obj.properties;
    let prop = &props[prop_idx];
    if props.len() == 1 {
        let start = line_start_or(text, prop.start(), obj.start() + 1);
        if let Some(comma_abs) = find_jsonc_comma(text, prop.end(), obj.end() - 1) {
            if is_jsonc_ws(&text[prop.end()..comma_abs]) {
                let end = consume_trailing_newline_if_whole_line(text, start, comma_abs + 1);
                return vec![Edit {
                    start,
                    end,
                    replacement: String::new(),
                }];
            }
            return vec![
                Edit {
                    start,
                    end: prop.end(),
                    replacement: String::new(),
                },
                Edit {
                    start: comma_abs,
                    end: comma_abs + 1,
                    replacement: String::new(),
                },
            ];
        }
        let end = consume_trailing_newline_if_whole_line(text, start, prop.end());
        return vec![Edit {
            start,
            end,
            replacement: String::new(),
        }];
    }
    if prop_idx + 1 < props.len() {
        let next = &props[prop_idx + 1];
        let start = line_start_or(text, prop.start(), obj.start() + 1);
        if let Some(comma_abs) = find_jsonc_comma(text, prop.end(), next.start()) {
            if is_jsonc_ws(&text[prop.end()..comma_abs]) {
                let mut end = consume_trailing_newline_if_whole_line(text, start, comma_abs + 1);
                if end == comma_abs + 1
                    && !text[start..prop.start()].contains('\n')
                    && text[end..next.start()]
                        .chars()
                        .all(|c| c == ' ' || c == '\t')
                {
                    end = consume_horizontal_ws(text, end, next.start());
                }
                return vec![Edit {
                    start,
                    end,
                    replacement: String::new(),
                }];
            }
            // Comment sits between property value and trailing comma: splice separately.
            return vec![
                Edit {
                    start: prop.start(),
                    end: prop.end(),
                    replacement: String::new(),
                },
                Edit {
                    start: comma_abs,
                    end: comma_abs + 1,
                    replacement: String::new(),
                },
            ];
        }
        let end = consume_trailing_newline_if_whole_line(text, start, prop.end());
        vec![Edit {
            start,
            end,
            replacement: String::new(),
        }]
    } else {
        let prev = &props[prop_idx - 1];
        let prev_comma_opt = find_jsonc_comma(text, prev.end(), prop.start());
        let mut edits = Vec::new();
        if let Some(prev_comma) = prev_comma_opt {
            edits.push(Edit {
                start: prev_comma,
                end: prev_comma + 1,
                replacement: String::new(),
            });
        }
        let floor = prev_comma_opt.map(|c| c + 1).unwrap_or(prev.end());
        let remove_start = if !text[prev.end()..prop.start()].contains('\n')
            && text[floor..prop.start()]
                .chars()
                .all(|c| c == ' ' || c == '\t')
        {
            floor
        } else {
            line_start_or(text, prop.start(), floor)
        };
        if let Some(trailing_comma) = find_jsonc_comma(text, prop.end(), obj.end() - 1) {
            if is_jsonc_ws(&text[prop.end()..trailing_comma]) {
                let end =
                    consume_trailing_newline_if_whole_line(text, remove_start, trailing_comma + 1);
                edits.push(Edit {
                    start: remove_start,
                    end,
                    replacement: String::new(),
                });
            } else {
                edits.push(Edit {
                    start: remove_start,
                    end: prop.end(),
                    replacement: String::new(),
                });
                edits.push(Edit {
                    start: trailing_comma,
                    end: trailing_comma + 1,
                    replacement: String::new(),
                });
            }
        } else {
            let end = consume_trailing_newline_if_whole_line(text, remove_start, prop.end());
            edits.push(Edit {
                start: remove_start,
                end,
                replacement: String::new(),
            });
        }
        edits
    }
}

fn remove_array_elements_edits(text: &str, arr: &Array<'_>, remove_indices: &[usize]) -> Vec<Edit> {
    let Some(last_kept) = (0..arr.elements.len())
        .rev()
        .find(|i| !remove_indices.contains(i))
    else {
        return Vec::new();
    };
    let mut edits = Vec::new();
    for (i, el) in arr.elements.iter().enumerate() {
        if !remove_indices.contains(&i) {
            continue;
        }
        if i < last_kept {
            let floor = if i == 0 {
                arr.start() + 1
            } else {
                arr.elements[i - 1].end()
            };
            let start = line_start_or(text, el.start(), floor);
            let next_start = arr.elements[i + 1].start();
            if let Some(comma_abs) = find_jsonc_comma(text, el.end(), next_start) {
                if is_jsonc_ws(&text[el.end()..comma_abs]) {
                    let mut end =
                        consume_trailing_newline_if_whole_line(text, start, comma_abs + 1);
                    if end == comma_abs + 1
                        && !text[start..el.start()].contains('\n')
                        && text[end..next_start].chars().all(|c| c == ' ' || c == '\t')
                    {
                        end = consume_horizontal_ws(text, end, next_start);
                    }
                    edits.push(Edit {
                        start,
                        end,
                        replacement: String::new(),
                    });
                } else {
                    edits.push(Edit {
                        start: el.start(),
                        end: el.end(),
                        replacement: String::new(),
                    });
                    edits.push(Edit {
                        start: comma_abs,
                        end: comma_abs + 1,
                        replacement: String::new(),
                    });
                }
            } else {
                edits.push(Edit {
                    start: el.start(),
                    end: el.end(),
                    replacement: String::new(),
                });
            }
        } else {
            let prev_end = arr.elements[i - 1].end();
            let prev_comma_opt = find_jsonc_comma(text, prev_end, el.start());
            if let Some(prev_comma) = prev_comma_opt {
                edits.push(Edit {
                    start: prev_comma,
                    end: prev_comma + 1,
                    replacement: String::new(),
                });
            }
            let floor = prev_comma_opt.map(|c| c + 1).unwrap_or(prev_end);
            let remove_start = if !text[prev_end..el.start()].contains('\n')
                && text[floor..el.start()]
                    .chars()
                    .all(|c| c == ' ' || c == '\t')
            {
                floor
            } else {
                line_start_or(text, el.start(), floor)
            };
            let after_limit = if i + 1 < arr.elements.len() {
                arr.elements[i + 1].start()
            } else {
                arr.end() - 1
            };
            let trailing_comma = if i + 1 == arr.elements.len() {
                find_jsonc_comma(text, el.end(), after_limit)
            } else {
                None
            };
            if let Some(tc) = trailing_comma {
                if is_jsonc_ws(&text[el.end()..tc]) {
                    let end = consume_trailing_newline_if_whole_line(text, remove_start, tc + 1);
                    edits.push(Edit {
                        start: remove_start,
                        end,
                        replacement: String::new(),
                    });
                } else {
                    edits.push(Edit {
                        start: remove_start,
                        end: el.end(),
                        replacement: String::new(),
                    });
                    edits.push(Edit {
                        start: tc,
                        end: tc + 1,
                        replacement: String::new(),
                    });
                }
            } else {
                let end = consume_trailing_newline_if_whole_line(text, remove_start, el.end());
                edits.push(Edit {
                    start: remove_start,
                    end,
                    replacement: String::new(),
                });
            }
        }
    }
    edits
}

fn line_start_or(text: &str, offset: usize, floor: usize) -> usize {
    let prefix = &text[floor..offset];
    if let Some(nl) = prefix.rfind('\n') {
        let line_slice = &prefix[nl + 1..];
        if line_slice.chars().all(|c| c == ' ' || c == '\t') {
            return floor + nl + 1;
        }
    }
    offset
}

fn consume_trailing_newline_if_whole_line(text: &str, start: usize, end: usize) -> usize {
    let is_line_start = start == 0 || text.as_bytes()[start - 1] == b'\n';
    if !is_line_start {
        return end;
    }
    let bytes = text.as_bytes();
    let mut probe = end;
    while probe < bytes.len() && (bytes[probe] == b' ' || bytes[probe] == b'\t') {
        probe += 1;
    }
    if bytes[probe..].starts_with(b"\r\n") {
        probe + 2
    } else if bytes[probe..].starts_with(b"\n") {
        probe + 1
    } else {
        end
    }
}

/// One text splice: replace `text[start..end]` with `replacement`.
#[derive(Debug, Clone)]
struct Edit {
    start: usize,
    end: usize,
    replacement: String,
}

fn apply_edits(text: &str, mut edits: Vec<Edit>) -> String {
    edits.sort_by(|a, b| b.start.cmp(&a.start).then(b.end.cmp(&a.end)));
    let mut out = text.to_string();
    for e in edits {
        debug_assert!(e.start <= e.end && e.end <= out.len());
        out.replace_range(e.start..e.end, &e.replacement);
    }
    out
}

/// Recursively merges the `desired` object into an existing JSON object,
/// collecting text edits (applied later, largest offset first).
fn merge_into(
    existing: &Object<'_>,
    desired: &JsonMap<String, serde_json::Value>,
    text: &str,
    edits: &mut Vec<Edit>,
    force: bool,
) -> Result<(), ConfigEditError> {
    let mut missing = Vec::new();

    for (key, dv) in desired {
        match existing.get(key) {
            None => missing.push((key.clone(), dv)),
            Some(prop) => match (&prop.value, dv) {
                (Value::Object(child), serde_json::Value::Object(dc)) => {
                    merge_into(child, dc, text, edits, force)?;
                }
                (Value::Array(arr), serde_json::Value::Array(_)) => {
                    merge_array(arr, dv, text, edits, force)?;
                }
                (Value::Object(_), _) | (Value::Array(_), _) => {
                    return Err(ConfigEditError::msg(format!(
                        "key `{key}` exists as a container but the desired RGT structure needs a different type"
                    )));
                }
                (_, serde_json::Value::Object(_)) | (_, serde_json::Value::Array(_)) => {
                    return Err(ConfigEditError::msg(format!(
                        "key `{key}` exists as a scalar value; cannot merge a structure into it"
                    )));
                }
                // Existing scalar + desired scalar: leave the user's value as-is.
                (_, _) => {}
            },
        }
    }

    if !missing.is_empty() {
        let (prefix, sep) = if existing.properties.is_empty() {
            ("", "")
        } else {
            let last_prop_end = existing.properties.last().unwrap().end();
            let tail = &text[last_prop_end..existing.end() - 1];
            let has_line_comment = tail
                .lines()
                .last()
                .map(|l| l.contains("//"))
                .unwrap_or(false);
            let prefix = if has_line_comment { "\n" } else { "" };
            let sep = if tail.trim_start().starts_with(',') {
                ""
            } else {
                ", "
            };
            (prefix, sep)
        };
        let body = missing
            .iter()
            .map(|(k, v)| {
                format!(
                    "\"{k}\": {}",
                    serde_json::to_string(v).unwrap_or_else(|_| "null".into())
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        edits.push(Edit {
            start: existing.end() - 1,
            end: existing.end() - 1,
            replacement: format!("{prefix}{sep}{body}"),
        });
    }
    Ok(())
}

/// Merges RGT entries into an existing hook-group array: adds them when absent,
/// or replaces the contiguous run of existing `rgt hook` entries in place.
fn merge_array(
    existing: &Array<'_>,
    desired_arr: &serde_json::Value,
    text: &str,
    edits: &mut Vec<Edit>,
    force: bool,
) -> Result<(), ConfigEditError> {
    let entries: Vec<serde_json::Value> = desired_arr.as_array().cloned().unwrap_or_default();
    if entries.is_empty() {
        return Ok(());
    }
    let desired_serialized = entries
        .iter()
        .map(|e| serde_json::to_string(e).unwrap_or_else(|_| "null".into()))
        .collect::<Vec<_>>()
        .join(", ");

    let mut rgt_idx = Vec::new();
    for (i, element) in existing.elements.iter().enumerate() {
        if element_has_rgt_command(element)? {
            rgt_idx.push(i);
        }
    }

    if rgt_idx.is_empty() {
        if existing.elements.is_empty() {
            edits.push(Edit {
                start: existing.end() - 1,
                end: existing.end() - 1,
                replacement: desired_serialized,
            });
        } else {
            let last = existing.elements.last().unwrap();
            let tail = &text[last.end()..existing.end() - 1];
            let has_line_comment = tail
                .lines()
                .last()
                .map(|l| l.contains("//"))
                .unwrap_or(false);
            let prefix = if has_line_comment { "\n" } else { "" };
            let replacement = if tail.trim_start().starts_with(',') {
                format!("{prefix}{desired_serialized}")
            } else {
                format!("{prefix}, {desired_serialized}")
            };
            edits.push(Edit {
                start: existing.end() - 1,
                end: existing.end() - 1,
                replacement,
            });
        }
        return Ok(());
    }

    for w in rgt_idx.windows(2) {
        if w[1] != w[0] + 1 {
            return Err(ConfigEditError::msg(
                "RGT hook entries are interleaved with other entries; refusing an unsafe rewrite",
            ));
        }
    }

    // Idempotency: if the existing RGT entries already carry the same commands,
    // matching object shape, and matching matcher, leave the text untouched unless force is set.
    let mut existing_cmds: Vec<String> = rgt_idx
        .iter()
        .flat_map(|&i| element_commands(&existing.elements[i]))
        .collect();
    let mut desired_cmds: Vec<String> = entries.iter().flat_map(entry_commands).collect();
    existing_cmds.sort();
    desired_cmds.sort();
    let shapes_match = rgt_idx.len() == entries.len()
        && rgt_idx.iter().zip(entries.iter()).all(|(&i, desired)| {
            let desired_has_nested = desired.get("hooks").and_then(|h| h.as_array()).is_some();
            if let Value::Object(obj) = &existing.elements[i] {
                if desired_has_nested {
                    let Some(arr) = obj.get_array("hooks") else {
                        return false;
                    };
                    arr.elements.iter().all(|item| {
                        matches!(
                            item,
                            Value::Object(h)
                                if h.get_string("type").is_some_and(|t| t.value == "command")
                        )
                    })
                } else {
                    obj.get_string("command").is_some()
                }
            } else {
                false
            }
        });
    let matchers_match = rgt_idx.len() == entries.len()
        && rgt_idx.iter().zip(entries.iter()).all(|(&i, desired)| {
            if let Value::Object(obj) = &existing.elements[i] {
                let existing_matcher = obj.get_string("matcher").map(|m| m.value.as_ref());
                let desired_matcher = desired.get("matcher").and_then(|m| m.as_str());
                existing_matcher == desired_matcher
            } else {
                false
            }
        });

    if !force && existing_cmds == desired_cmds && shapes_match && matchers_match {
        return Ok(());
    }

    let first = &existing.elements[rgt_idx[0]];
    let last = &existing.elements[*rgt_idx.last().unwrap()];
    edits.push(Edit {
        start: first.start(),
        end: last.end(),
        replacement: desired_serialized,
    });
    Ok(())
}

/// Commands found in an existing AST hook-group element (top-level `command` or
/// `hooks[].command`).
fn element_commands(el: &Value<'_>) -> Vec<String> {
    let mut cmds = Vec::new();
    let Value::Object(obj) = el else {
        return cmds;
    };
    if let Some(cmd) = obj.get_string("command") {
        cmds.push(cmd.value.to_string());
    }
    if let Some(hooks) = obj.get_array("hooks") {
        for h in &hooks.elements {
            if let Value::Object(hobj) = h {
                if let Some(cmd) = hobj.get_string("command") {
                    cmds.push(cmd.value.to_string());
                }
            }
        }
    }
    cmds
}

/// Commands found in a desired (serde) hook-group entry.
fn entry_commands(e: &serde_json::Value) -> Vec<String> {
    let mut cmds = Vec::new();
    if let Some(cmd) = e.get("command").and_then(|c| c.as_str()) {
        cmds.push(cmd.to_string());
    }
    if let Some(hooks) = e.get("hooks").and_then(|h| h.as_array()) {
        for h in hooks {
            if let Some(cmd) = h.get("command").and_then(|c| c.as_str()) {
                cmds.push(cmd.to_string());
            }
        }
    }
    cmds
}

/// Whether a JSON array element is an RGT-managed hook entry. A group is only
/// owned by RGT when every callback in it is an RGT command; mixed callback
/// groups are ambiguous because replacing the group could delete user hooks.
fn element_has_rgt_command(el: &Value<'_>) -> Result<bool, ConfigEditError> {
    let Value::Object(obj) = el else {
        return Ok(false);
    };
    let mut commands = Vec::new();
    let mut callback_count = 0;
    if let Some(cmd) = obj.get_string("command") {
        callback_count += 1;
        commands.push(cmd.value.to_string());
    }
    if let Some(hooks) = obj.get_array("hooks") {
        for h in &hooks.elements {
            callback_count += 1;
            if let Value::Object(hobj) = h {
                if let Some(cmd) = hobj.get_string("command") {
                    commands.push(cmd.value.to_string());
                }
            }
        }
    }
    let rgt_count = commands.iter().filter(|cmd| is_rgt_command(cmd)).count();
    if rgt_count == 0 {
        return Ok(false);
    }
    if rgt_count != commands.len() || callback_count != commands.len() {
        return Err(ConfigEditError::msg(
            "hook group has mixed RGT and non-RGT callbacks; refusing an unsafe rewrite",
        ));
    }
    Ok(true)
}

/// True when a command is explicitly marked as RGT-managed or invokes the RGT
/// executable by its known basename. Absolute paths are accepted only when
/// their basename is `rgt`/`rgt.exe`; arbitrary absolute executables are user
/// owned. The hidden marker handles test harnesses and renamed installations.
pub fn is_rgt_command(cmd: &str) -> bool {
    let Some((executable, args)) = command_executable_and_args(cmd) else {
        return false;
    };
    let tokens = args;
    let Some(event_index) = tokens
        .windows(2)
        .position(|pair| pair[0] == "hook" && matches!(pair[1].as_str(), "pre" | "post"))
    else {
        return false;
    };
    let _ = event_index;
    let managed = tokens.iter().any(|token| token == "--rgt-managed");
    let base = executable.rsplit(['/', '\\']).next().unwrap_or(&executable);
    managed || base.eq_ignore_ascii_case("rgt") || base.eq_ignore_ascii_case("rgt.exe")
}

pub fn is_rgt_hook_command_for_agent(cmd: &str, agent: &str) -> bool {
    if !is_rgt_command(cmd) {
        return false;
    }
    let Some((_, tokens)) = command_executable_and_args(cmd) else {
        return false;
    };
    tokens
        .windows(2)
        .any(|pair| pair[0] == "--agent" && pair[1] == agent)
        || tokens
            .iter()
            .any(|token| token == &format!("--agent={agent}"))
}

/// Returns the canonical agent argument and event for a marked/recognized
/// direct hook registration, including the encoded PowerShell wrapper emitted
/// by the installer on Windows.
pub fn rgt_hook_identity(cmd: &str) -> Option<(String, String)> {
    let (_, tokens) = command_executable_and_args(cmd)?;
    let event_index = tokens
        .windows(2)
        .position(|pair| pair[0] == "hook" && matches!(pair[1].as_str(), "pre" | "post"))?;
    let event = tokens.get(event_index + 1)?.clone();
    let agent_index = tokens.iter().position(|token| token == "--agent")?;
    let agent = tokens.get(agent_index + 1)?.clone();
    Some((agent, event))
}

/// Checks whether the actual RGT target can be found locally. For encoded
/// Windows registrations this checks the executable inside the PowerShell
/// wrapper, never merely `powershell.exe`.
pub fn hook_command_executable_resolvable(cmd: &str) -> bool {
    let Some((executable, _)) = command_executable_and_args(cmd) else {
        return false;
    };
    if Path::new(&executable).is_absolute() {
        return Path::new(&executable).is_file();
    }
    std::env::var_os("PATH").is_some_and(|path| {
        std::env::split_paths(&path).any(|directory| {
            let candidate = directory.join(&executable);
            candidate.is_file()
                || (cfg!(windows) && directory.join(format!("{executable}.exe")).is_file())
        })
    })
}

/// Checks the managed marker in the actual CLI arguments, including encoded
/// PowerShell wrappers, rather than searching only the outer command text.
pub fn hook_command_is_managed(cmd: &str) -> bool {
    command_executable_and_args(cmd)
        .is_some_and(|(_, args)| args.iter().any(|arg| arg == "--rgt-managed"))
}

fn command_executable_and_args(command: &str) -> Option<(String, Vec<String>)> {
    let tokens = if command.starts_with("( _rgt_tmp=$(mktemp -d ") {
        let (_, remainder) = command.split_once("; trap 'rm -rf \"$_rgt_tmp\"' 0; ")?;
        let (invocation, _) = remainder.split_once(" >\"$_rgt_tmp/stdout\"")?;
        shell_tokens(invocation)?
    } else {
        shell_tokens(command)?
    };
    let executable = tokens.first()?.clone();
    if executable.eq_ignore_ascii_case("powershell.exe")
        || executable.eq_ignore_ascii_case("powershell")
        || executable.eq_ignore_ascii_case("pwsh.exe")
        || executable.eq_ignore_ascii_case("pwsh")
    {
        let encoded_index = tokens.iter().position(|token| {
            token.eq_ignore_ascii_case("-EncodedCommand")
                || token.eq_ignore_ascii_case("-e")
                || token.eq_ignore_ascii_case("-enc")
        })?;
        let encoded = tokens.get(encoded_index + 1)?;
        let script = decode_powershell(encoded)?;
        let executable = powershell_assignment(&script, "$p.StartInfo.FileName=")?;
        let arguments = powershell_assignment(&script, "$p.StartInfo.Arguments=")?;
        Some((executable, shell_tokens(&arguments)?))
    } else {
        Some((executable, tokens.into_iter().skip(1).collect()))
    }
}

pub(crate) fn shell_tokens(command: &str) -> Option<Vec<String>> {
    let mut tokens = Vec::new();
    let mut token = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    let chars: Vec<char> = command.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let character = chars[i];
        if escaped {
            token.push(character);
            escaped = false;
            started = true;
            i += 1;
            continue;
        }
        match (quote, character) {
            (Some('\''), '\'') | (Some('"'), '"') => {
                quote = None;
                i += 1;
            }
            (Some('"'), '\\') => {
                let next = chars.get(i + 1).copied();
                if matches!(next, Some('"' | '\\' | '$' | '`')) {
                    escaped = true;
                } else {
                    token.push('\\');
                    started = true;
                }
                i += 1;
            }
            (Some(_), _) => {
                token.push(character);
                i += 1;
            }
            (None, '\\') => {
                let next = chars.get(i + 1).copied();
                if let Some(c) = next {
                    if c.is_whitespace() || c == '\'' || c == '"' || c == '\\' {
                        escaped = true;
                    } else {
                        token.push('\\');
                        started = true;
                    }
                } else {
                    return None;
                }
                i += 1;
            }
            (None, '\'' | '"') => {
                quote = Some(character);
                started = true;
                i += 1;
            }
            (None, value) if value.is_whitespace() => {
                if started {
                    tokens.push(std::mem::take(&mut token));
                    started = false;
                }
                i += 1;
            }
            (None, value) => {
                token.push(value);
                started = true;
                i += 1;
            }
        }
    }
    if escaped || quote.is_some() {
        return None;
    }
    if started {
        tokens.push(token);
    }
    Some(tokens)
}

fn decode_powershell(encoded: &str) -> Option<String> {
    let bytes = BASE64.decode(encoded).ok()?;
    if bytes.len() % 2 != 0 {
        return None;
    }
    let units = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect::<Vec<_>>();
    String::from_utf16(&units).ok()
}

fn powershell_assignment(script: &str, prefix: &str) -> Option<String> {
    let value = script.get(script.find(prefix)? + prefix.len()..)?;
    let mut characters = value.chars();
    if characters.next()? != '\'' {
        return None;
    }
    let mut output = String::new();
    loop {
        match characters.next()? {
            '\'' => {
                if characters.clone().next() == Some('\'') {
                    characters.next();
                    output.push('\'');
                } else {
                    return Some(output);
                }
            }
            character => output.push(character),
        }
    }
}

// ---------------------------------------------------------------------------
// TOML: format-preserving edits via toml_edit
// ---------------------------------------------------------------------------

fn parse_toml(text: &str) -> Result<toml_edit::DocumentMut, ConfigEditError> {
    text.parse()
        .map_err(|e| ConfigEditError::msg(format!("unable to parse TOML config: {e}")))
}

/// Ensures `value` is present in the TOML array at `path` (creating the path and
/// array as needed). Returns the edited text and whether anything changed.
pub fn toml_ensure_array_value(
    text: &str,
    path: &[&str],
    value: &str,
) -> Result<(String, bool), ConfigEditError> {
    let mut doc = parse_toml(text)?;
    let (last, rest) = path
        .split_last()
        .ok_or_else(|| ConfigEditError::msg("empty TOML path"))?;

    let ensure_value = |arr: &mut toml_edit::Array| -> Result<bool, ConfigEditError> {
        if arr.iter().any(|entry| entry.as_str().is_none()) {
            return Err(ConfigEditError::msg(format!(
                "TOML key `{last}` contains non-string entries; ownership is ambiguous, repair the array before reinitializing RGT"
            )));
        }
        if arr.iter().any(|entry| entry.as_str() == Some(value)) {
            Ok(false)
        } else {
            arr.push(value);
            Ok(true)
        }
    };

    let inline_parent = rest.len() == 1
        && doc
            .get(rest[0])
            .is_some_and(|item| item.as_inline_table().is_some());
    let changed = if inline_parent {
        let inline = doc
            .as_table_mut()
            .get_mut(rest[0])
            .and_then(toml_edit::Item::as_inline_table_mut)
            .ok_or_else(|| ConfigEditError::msg("TOML inline table could not be edited"))?;
        if !inline.contains_key(last) {
            inline.insert(*last, toml_edit::Value::Array(toml_edit::Array::new()));
        }
        let arr = inline
            .get_mut(last)
            .and_then(toml_edit::Value::as_array_mut)
            .ok_or_else(|| {
                ConfigEditError::msg(format!(
                    "TOML key `{last}` is not an array; ownership is ambiguous, repair the value before reinitializing RGT"
                ))
            })?;
        ensure_value(arr)?
    } else {
        let mut table = doc.as_table_mut();
        for seg in rest {
            let item = table.entry(seg).or_insert(toml_edit::table());
            table = item
                .as_table_mut()
                .ok_or_else(|| ConfigEditError::msg(format!("TOML key `{seg}` is not a table")))?;
        }
        let item = table
            .entry(last)
            .or_insert(toml_edit::Item::Value(toml_edit::Value::Array(
                toml_edit::Array::new(),
            )));
        let arr = item
            .as_array_mut()
            .ok_or_else(|| {
                ConfigEditError::msg(format!(
                    "TOML key `{last}` is not an array; ownership is ambiguous, repair the value before reinitializing RGT"
                ))
            })?;
        ensure_value(arr)?
    };

    Ok(if changed {
        (doc.to_string(), true)
    } else {
        (text.to_string(), false)
    })
}

/// Ensures `key = "value"` inside the TOML table at `path` (creating it as
/// needed). A pre-existing conflicting non-RGT value is a hard error (a table
/// cannot be duplicated safely). Returns the edited text and whether anything
/// changed.
pub fn toml_ensure_table_entry(
    text: &str,
    path: &[&str],
    key: &str,
    value: &str,
    agent: &str,
) -> Result<(String, bool), ConfigEditError> {
    let mut doc = parse_toml(text)?;
    let (last, rest) = path
        .split_last()
        .ok_or_else(|| ConfigEditError::msg("empty TOML path"))?;

    let changed = {
        let mut table = doc.as_table_mut();
        for seg in rest {
            let item = table.entry(seg).or_insert(toml_edit::table());
            table = item
                .as_table_mut()
                .ok_or_else(|| ConfigEditError::msg(format!("TOML key `{seg}` is not a table")))?;
        }
        let item = table.entry(last).or_insert(toml_edit::table());
        let t = item
            .as_table_mut()
            .ok_or_else(|| ConfigEditError::msg(format!("TOML key `{last}` is not a table")))?;
        match t.get(key).and_then(|v| v.as_str()) {
            Some(existing) if existing == value => false,
            Some(existing) if is_rgt_hook_command_for_agent(existing, agent) => {
                t[key] = toml_edit::value(value);
                true
            }
            Some(_) => {
                return Err(ConfigEditError::msg(format!(
                    "conflicting user value for `{key}` in `{last}`; refusing to overwrite it"
                )));
            }
            None => {
                t[key] = toml_edit::value(value);
                true
            }
        }
    };

    Ok(if changed {
        (doc.to_string(), true)
    } else {
        (text.to_string(), false)
    })
}

/// Ensures a Mistral Vibe `[[hooks]]` entry exists with `type = "post_tool"`,
/// `name = "rgt"`, `match = "read_file|bash"`, `timeout = 5`, `strict = false`,
/// and the canonical `command` calling `rgt hook post --agent vibe`.
pub fn toml_ensure_vibe_post_tool(
    text: &str,
    command: &str,
) -> Result<(String, bool), ConfigEditError> {
    let mut doc = parse_toml(text)?;

    let changed = {
        let table = doc.as_table_mut();
        if !table.contains_key("hooks") {
            table.insert(
                "hooks",
                toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new()),
            );
        }
        let item = table
            .get_mut("hooks")
            .ok_or_else(|| ConfigEditError::msg("TOML key `hooks` not found"))?;

        if let Some(aot) = item.as_array_of_tables_mut() {
            let owned: Vec<usize> = aot
                .iter()
                .enumerate()
                .filter(|(_, table)| {
                    table
                        .get("command")
                        .and_then(|v| v.as_str())
                        .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, "vibe"))
                })
                .map(|(index, _)| index)
                .collect();
            if let Some(&first) = owned.first() {
                let mut changed = false;
                if let Some(entry) = aot.get_mut(first) {
                    changed |= set_toml_str(entry, "name", "rgt");
                    changed |= set_toml_str(entry, "type", "post_tool");
                    changed |= set_toml_str(entry, "match", "read_file|bash");
                    changed |= set_toml_str(entry, "command", command);
                    changed |= set_toml_int(entry, "timeout", 5);
                    changed |= set_toml_bool(entry, "strict", false);
                }
                for index in owned.into_iter().skip(1).rev() {
                    aot.remove(index);
                    changed = true;
                }
                changed
            } else {
                let mut t = toml_edit::Table::new();
                t["name"] = toml_edit::value("rgt");
                t["type"] = toml_edit::value("post_tool");
                t["match"] = toml_edit::value("read_file|bash");
                t["command"] = toml_edit::value(command);
                t["timeout"] = toml_edit::value(5);
                t["strict"] = toml_edit::value(false);
                aot.push(t);
                true
            }
        } else if let Some(arr) = item.as_array_mut() {
            let owned: Vec<usize> = arr
                .iter()
                .enumerate()
                .filter(|(_, v)| {
                    v.as_inline_table()
                        .and_then(|t| t.get("command"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, "vibe"))
                })
                .map(|(index, _)| index)
                .collect();
            if let Some(&first) = owned.first() {
                let mut changed = false;
                if let Some(entry) = arr.get_mut(first).and_then(|v| v.as_inline_table_mut()) {
                    changed |= set_inline_toml_str(entry, "name", "rgt");
                    changed |= set_inline_toml_str(entry, "type", "post_tool");
                    changed |= set_inline_toml_str(entry, "match", "read_file|bash");
                    changed |= set_inline_toml_str(entry, "command", command);
                    changed |= set_inline_toml_int(entry, "timeout", 5);
                    changed |= set_inline_toml_bool(entry, "strict", false);
                }
                for index in owned.into_iter().skip(1).rev() {
                    arr.remove(index);
                    changed = true;
                }
                changed
            } else {
                let mut t = toml_edit::InlineTable::new();
                t["name"] = toml_edit::Value::from("rgt");
                t["type"] = toml_edit::Value::from("post_tool");
                t["match"] = toml_edit::Value::from("read_file|bash");
                t["command"] = toml_edit::Value::from(command);
                t["timeout"] = toml_edit::Value::from(5);
                t["strict"] = toml_edit::Value::from(false);
                arr.push(t);
                true
            }
        } else {
            return Err(ConfigEditError::msg(
                "TOML key `hooks` is neither an array of tables nor an array",
            ));
        }
    };

    Ok(if changed {
        (doc.to_string(), true)
    } else {
        (text.to_string(), false)
    })
}

fn set_toml_str(table: &mut toml_edit::Table, key: &str, value: &str) -> bool {
    if table.get(key).and_then(|v| v.as_str()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::value(value);
        true
    }
}

fn set_toml_int(table: &mut toml_edit::Table, key: &str, value: i64) -> bool {
    if table.get(key).and_then(|v| v.as_integer()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::value(value);
        true
    }
}

fn set_toml_bool(table: &mut toml_edit::Table, key: &str, value: bool) -> bool {
    if table.get(key).and_then(|v| v.as_bool()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::value(value);
        true
    }
}

fn set_inline_toml_str(table: &mut toml_edit::InlineTable, key: &str, value: &str) -> bool {
    if table.get(key).and_then(|v| v.as_str()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::Value::from(value);
        true
    }
}

fn set_inline_toml_int(table: &mut toml_edit::InlineTable, key: &str, value: i64) -> bool {
    if table.get(key).and_then(|v| v.as_integer()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::Value::from(value);
        true
    }
}

fn set_inline_toml_bool(table: &mut toml_edit::InlineTable, key: &str, value: bool) -> bool {
    if table.get(key).and_then(|v| v.as_bool()) == Some(value) {
        false
    } else {
        table[key] = toml_edit::Value::from(value);
        true
    }
}

/// Strips clearly RGT-owned Mistral Vibe `pre_tool` entries (from `[[pre_tool]]`
/// or `[hooks].pre_tool`). Returns `(edited, changed, effectively_empty)`.
pub fn toml_remove_vibe_pre_tool(text: &str) -> Result<(String, bool, bool), ConfigEditError> {
    if text.trim().is_empty() {
        return Ok((text.to_string(), false, true));
    }
    let mut doc = parse_toml(text)?;
    let mut changed = false;

    let remove_pre_tool_key = if let Some(item) = doc.get_mut("pre_tool") {
        if let Some(aot) = item.as_array_of_tables_mut() {
            let owned: Vec<usize> = aot
                .iter()
                .enumerate()
                .filter(|(_, table)| {
                    table
                        .get("command")
                        .and_then(|v| v.as_str())
                        .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, "vibe"))
                })
                .map(|(i, _)| i)
                .collect();
            for i in owned.into_iter().rev() {
                aot.remove(i);
                changed = true;
            }
            aot.is_empty()
        } else if let Some(arr) = item.as_array_mut() {
            let owned: Vec<usize> = arr
                .iter()
                .enumerate()
                .filter(|(_, v)| {
                    v.as_inline_table()
                        .and_then(|t| t.get("command"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, "vibe"))
                })
                .map(|(i, _)| i)
                .collect();
            for i in owned.into_iter().rev() {
                arr.remove(i);
                changed = true;
            }
            arr.is_empty()
        } else {
            false
        }
    } else {
        false
    };
    if remove_pre_tool_key && changed {
        doc.as_table_mut().remove("pre_tool");
    }

    if let Some(hooks_table) = doc.get_mut("hooks").and_then(toml_edit::Item::as_table_mut) {
        if hooks_table
            .get("pre_tool")
            .and_then(toml_edit::Item::as_str)
            .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, "vibe"))
        {
            hooks_table.remove("pre_tool");
            changed = true;
        }
        if hooks_table.is_empty() && changed {
            doc.as_table_mut().remove("hooks");
        }
    }

    let out = if changed {
        doc.to_string()
    } else {
        text.to_string()
    };
    let empty = doc.as_table().is_empty() && !out.contains('#');
    Ok((out, changed, empty))
}

/// Strips a string value from a TOML array (e.g. legacy Hermes `config.toml`
/// `plugins.enabled`), cleaning up empty parent tables.
pub fn toml_remove_array_value(
    text: &str,
    path: &[&str],
    value: &str,
) -> Result<(String, bool, bool), ConfigEditError> {
    if text.trim().is_empty() {
        return Ok((text.to_string(), false, true));
    }
    if path.len() != 2 {
        return Err(ConfigEditError::msg("TOML path must have [section, key]"));
    }
    let mut doc = parse_toml(text)?;
    let (section, key) = (path[0], path[1]);
    let mut changed = false;

    let inline_parent = doc
        .get(section)
        .is_some_and(|item| item.as_inline_table().is_some());
    if inline_parent {
        if let Some(inline) = doc
            .as_table_mut()
            .get_mut(section)
            .and_then(toml_edit::Item::as_inline_table_mut)
        {
            if let Some(arr) = inline.get_mut(key).and_then(toml_edit::Value::as_array_mut) {
                let idxs: Vec<usize> = arr
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.as_str() == Some(value))
                    .map(|(i, _)| i)
                    .collect();
                for i in idxs.into_iter().rev() {
                    arr.remove(i);
                    changed = true;
                }
                if arr.is_empty() && changed {
                    inline.remove(key);
                }
            }
            if inline.is_empty() && changed {
                doc.as_table_mut().remove(section);
            }
        }
    } else if let Some(table) = doc
        .as_table_mut()
        .get_mut(section)
        .and_then(toml_edit::Item::as_table_mut)
    {
        if let Some(arr) = table.get_mut(key).and_then(toml_edit::Item::as_array_mut) {
            let idxs: Vec<usize> = arr
                .iter()
                .enumerate()
                .filter(|(_, v)| v.as_str() == Some(value))
                .map(|(i, _)| i)
                .collect();
            for i in idxs.into_iter().rev() {
                arr.remove(i);
                changed = true;
            }
            if arr.is_empty() && changed {
                table.remove(key);
            }
        }
        if table.is_empty() && changed {
            doc.as_table_mut().remove(section);
        }
    }

    let out = if changed {
        doc.to_string()
    } else {
        text.to_string()
    };
    let empty = doc.as_table().is_empty() && !out.contains('#');
    Ok((out, changed, empty))
}

/// Strips a clearly RGT-owned command from a legacy TOML table entry (e.g.
/// Gemini `[PostToolUse].command`), leaving any foreign user entry intact.
pub fn toml_remove_table_entry_for_agent(
    text: &str,
    section: &str,
    key: &str,
    agent: &str,
) -> Result<(String, bool, bool), ConfigEditError> {
    if text.trim().is_empty() {
        return Ok((text.to_string(), false, true));
    }
    let mut doc = parse_toml(text)?;
    let mut changed = false;
    if let Some(table) = doc
        .as_table_mut()
        .get_mut(section)
        .and_then(toml_edit::Item::as_table_mut)
    {
        if table
            .get(key)
            .and_then(toml_edit::Item::as_str)
            .is_some_and(|cmd| is_rgt_hook_command_for_agent(cmd, agent))
        {
            table.remove(key);
            changed = true;
        }
        if table.is_empty() && changed {
            doc.as_table_mut().remove(section);
        }
    }
    let out = if changed {
        doc.to_string()
    } else {
        text.to_string()
    };
    let empty = doc.as_table().is_empty() && !out.contains('#');
    Ok((out, changed, empty))
}

/// Ensures a Mistral Vibe `[[pre_tool]]` entry exists with `command` containing
/// `rgt hook pre --agent vibe`, creating it with `match = "bash"`,
/// `strict = false`, and the canonical command when absent. Returns the edited
/// text and whether anything changed.
#[allow(dead_code)]
pub fn toml_ensure_vibe_pre_tool(
    text: &str,
    command: &str,
) -> Result<(String, bool), ConfigEditError> {
    let mut doc = parse_toml(text)?;

    let changed = {
        let table = doc.as_table_mut();
        if !table.contains_key("pre_tool") {
            table.insert(
                "pre_tool",
                toml_edit::Item::ArrayOfTables(toml_edit::ArrayOfTables::new()),
            );
        }
        let item = table
            .get_mut("pre_tool")
            .ok_or_else(|| ConfigEditError::msg("TOML key `pre_tool` not found"))?;

        if let Some(aot) = item.as_array_of_tables_mut() {
            let owned: Vec<usize> = aot
                .iter()
                .enumerate()
                .filter(|(_, table)| {
                    table
                        .get("command")
                        .and_then(|v| v.as_str())
                        .is_some_and(|command| is_rgt_hook_command_for_agent(command, "vibe"))
                })
                .map(|(index, _)| index)
                .collect();
            if let Some(&first) = owned.first() {
                let mut changed = false;
                if let Some(table) = aot.get_mut(first) {
                    if table.get("command").and_then(|value| value.as_str()) != Some(command) {
                        table["command"] = toml_edit::value(command);
                        changed = true;
                    }
                }
                for index in owned.into_iter().skip(1).rev() {
                    aot.remove(index);
                    changed = true;
                }
                changed
            } else {
                let mut t = toml_edit::Table::new();
                t["match"] = toml_edit::value("bash");
                t["strict"] = toml_edit::value(false);
                t["command"] = toml_edit::value(command);
                aot.push(t);
                true
            }
        } else if let Some(arr) = item.as_array_mut() {
            let owned: Vec<usize> = arr
                .iter()
                .enumerate()
                .filter(|(_, v)| {
                    v.as_inline_table()
                        .and_then(|t| t.get("command"))
                        .and_then(|v| v.as_str())
                        .is_some_and(|command| is_rgt_hook_command_for_agent(command, "vibe"))
                })
                .map(|(index, _)| index)
                .collect();
            if let Some(&first) = owned.first() {
                let mut changed = false;
                if let Some(table) = arr.get_mut(first).and_then(|v| v.as_inline_table_mut()) {
                    if table.get("command").and_then(|value| value.as_str()) != Some(command) {
                        table["command"] = toml_edit::Value::from(command);
                        changed = true;
                    }
                }
                for index in owned.into_iter().skip(1).rev() {
                    arr.remove(index);
                    changed = true;
                }
                changed
            } else {
                let mut t = toml_edit::InlineTable::new();
                t["match"] = toml_edit::Value::from("bash");
                t["strict"] = toml_edit::Value::from(false);
                t["command"] = toml_edit::Value::from(command);
                arr.push(t);
                true
            }
        } else {
            return Err(ConfigEditError::msg(
                "TOML key `pre_tool` is neither an array of tables nor an array",
            ));
        }
    };

    Ok(if changed {
        (doc.to_string(), true)
    } else {
        (text.to_string(), false)
    })
}

// ---------------------------------------------------------------------------
// Text/rules files: paired-marker block replacement
// ---------------------------------------------------------------------------

/// Replaces the RGT block in `text`, delimited by `open_marker` and `end_marker`
/// lines, with `block`. Content above and below the block is preserved
/// byte-for-byte. When `open_marker` is absent the block is appended at the end.
/// When `open_marker` is present but `end_marker` is missing (a legacy block),
/// this is a hard error: RGT must never guess a boundary (spec FR-006).
///
/// Returns the edited text and whether anything changed.
pub fn text_replace_block(
    text: &str,
    open_marker: &str,
    end_marker: &str,
    block: &str,
) -> Result<(String, bool), ConfigEditError> {
    let ranges = line_ranges(text);
    let line_starts_with = |i: usize, marker: &str| -> bool {
        let (s, e) = ranges[i];
        text[s..e].trim_start().starts_with(marker)
    };
    let open_idx = ranges
        .iter()
        .position(|_| true)
        .map(|_| 0)
        .and_then(|_| (0..ranges.len()).find(|&i| line_starts_with(i, open_marker)));

    let Some(oi) = open_idx else {
        // No marker: append the block at the end (FR-005 fresh write path).
        let mut out = text.trim_end().to_string();
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(block);
        if !block.ends_with('\n') {
            out.push('\n');
        }
        return Ok((out, true));
    };

    let ei = (oi..ranges.len()).find(|&i| line_starts_with(i, end_marker));

    let Some(ei) = ei else {
        return Err(ConfigEditError::msg(format!(
            "found the RGT marker `{open_marker}` but no end marker `{end_marker}`; refusing to guess the block boundary. Remove the legacy RGT block manually (or restore it) and re-run."
        )));
    };

    let (start_byte, _) = ranges[oi];
    let (_, end_byte) = ranges[ei];
    let existing = &text[start_byte..end_byte];
    let new_block = block.trim_end();
    // `with_instruction` blocks begin with one newline for concatenation, but
    // that newline sits before the start marker and is outside this slice.
    // Ignore that boundary whitespace so a repeated init stays a true no-op.
    if existing.trim() == new_block.trim() {
        return Ok((text.to_string(), false));
    }
    let edited = format!(
        "{}{}\n{}",
        &text[..start_byte],
        new_block,
        &text[end_byte..]
    );
    Ok((edited, true))
}

/// Reads string values from a 2-level YAML sequence (e.g. `plugins.enabled` in
/// Hermes `config.yaml`). Supports both block sequences (`- item`) and inline
/// flow sequences (`[item1, item2]`). Returns `Ok(None)` when the section or
/// key is absent, and `Err` on malformed YAML or non-sequence values.
pub fn yaml_read_list_values(
    text: &str,
    section: &str,
    key: &str,
) -> Result<Option<Vec<String>>, ConfigEditError> {
    match inspect_yaml_list(text, section, key)? {
        YamlListLocation::MissingSection
        | YamlListLocation::EmptySectionValue { .. }
        | YamlListLocation::MissingKey { .. } => Ok(None),
        YamlListLocation::NullList { .. } => Ok(Some(Vec::new())),
        YamlListLocation::Flow { items, .. } | YamlListLocation::Block { items, .. } => {
            Ok(Some(items))
        }
    }
}

/// Ensures `value` is present in the 2-level YAML list `section.key` while
/// preserving existing comments, key order, indentation, and formatting.
pub fn yaml_ensure_list_value(
    text: &str,
    section: &str,
    key: &str,
    value: &str,
) -> Result<(String, bool), ConfigEditError> {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    match inspect_yaml_list(text, section, key)? {
        YamlListLocation::MissingSection => {
            let mut out = text.to_string();
            if !out.is_empty() && !out.ends_with('\n') {
                out.push_str(nl);
            }
            if !out.trim().is_empty() && !out.ends_with("\n\n") && !out.ends_with("\r\n\r\n") {
                out.push_str(nl);
            }
            out.push_str(&format!("{section}:{nl}  {key}:{nl}    - {value}{nl}"));
            Ok((out, true))
        }
        YamlListLocation::EmptySectionValue {
            value_start,
            value_end,
            line_end,
        } => {
            let mut out = String::with_capacity(text.len() + key.len() + value.len() + 16);
            out.push_str(&text[..value_start]);
            out.push_str(&text[value_end..line_end]);
            if !text[..line_end].ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(&format!("  {key}:{nl}    - {value}{nl}"));
            out.push_str(&text[line_end..]);
            Ok((out, true))
        }
        YamlListLocation::MissingKey {
            section_header_end,
            child_indent,
        } => {
            let indent = " ".repeat(child_indent);
            let item_indent = " ".repeat(child_indent + 2);
            let insert = format!("{indent}{key}:{nl}{item_indent}- {value}{nl}");
            let mut out = String::with_capacity(text.len() + insert.len());
            out.push_str(&text[..section_header_end]);
            if !text[..section_header_end].ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(&insert);
            out.push_str(&text[section_header_end..]);
            Ok((out, true))
        }
        YamlListLocation::NullList {
            value_start,
            value_end,
            line_end,
            key_indent,
        } => {
            let item_indent = " ".repeat(key_indent + 2);
            let mut out = String::with_capacity(text.len() + value.len() + item_indent.len() + 8);
            out.push_str(&text[..value_start]);
            out.push_str(&text[value_end..line_end]);
            if !text[..line_end].ends_with('\n') {
                out.push_str(nl);
            }
            out.push_str(&format!("{item_indent}- {value}{nl}"));
            out.push_str(&text[line_end..]);
            Ok((out, true))
        }
        YamlListLocation::Flow {
            items,
            close_bracket_offset,
        } => {
            if items.iter().any(|item| item == value) {
                return Ok((text.to_string(), false));
            }
            let before = &text[..close_bracket_offset];
            let addition = if items.is_empty() {
                value.to_string()
            } else if before.trim_end().ends_with(',') {
                if before.ends_with(' ') {
                    value.to_string()
                } else {
                    format!(" {value}")
                }
            } else {
                format!(", {value}")
            };
            let mut out = String::with_capacity(text.len() + addition.len());
            out.push_str(before);
            out.push_str(&addition);
            out.push_str(&text[close_bracket_offset..]);
            Ok((out, true))
        }
        YamlListLocation::Block {
            items,
            insert_offset,
            item_indent,
        } => {
            if items.iter().any(|item| item == value) {
                return Ok((text.to_string(), false));
            }
            let indent = " ".repeat(item_indent);
            let needs_leading_nl = insert_offset > 0 && !text[..insert_offset].ends_with('\n');
            let addition = if needs_leading_nl {
                format!("{nl}{indent}- {value}{nl}")
            } else {
                format!("{indent}- {value}{nl}")
            };
            let mut out = String::with_capacity(text.len() + addition.len());
            out.push_str(&text[..insert_offset]);
            out.push_str(&addition);
            out.push_str(&text[insert_offset..]);
            Ok((out, true))
        }
    }
}

enum YamlListLocation {
    MissingSection,
    EmptySectionValue {
        value_start: usize,
        value_end: usize,
        line_end: usize,
    },
    MissingKey {
        section_header_end: usize,
        child_indent: usize,
    },
    NullList {
        value_start: usize,
        value_end: usize,
        line_end: usize,
        key_indent: usize,
    },
    Flow {
        items: Vec<String>,
        close_bracket_offset: usize,
    },
    Block {
        items: Vec<String>,
        insert_offset: usize,
        item_indent: usize,
    },
}

fn is_yaml_null(s: &str) -> bool {
    s == "~" || s.eq_ignore_ascii_case("null")
}

fn strip_yaml_comment(line: &str) -> &str {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let bytes = line.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        if escaped {
            escaped = false;
            continue;
        }
        match b {
            b'\\' if in_double => escaped = true,
            b'\'' if !in_double => in_single = !in_single,
            b'"' if !in_single => in_double = !in_double,
            b'#' if !in_single && !in_double => {
                if i == 0 || bytes[i - 1].is_ascii_whitespace() {
                    return &line[..i];
                }
            }
            _ => {}
        }
    }
    line
}

fn unquote_yaml_scalar(raw: &str) -> Result<String, ConfigEditError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ConfigEditError::msg(
            "YAML list contains an empty item; ownership is ambiguous",
        ));
    }
    if (trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2)
        || (trimmed.starts_with('\'') && trimmed.ends_with('\'') && trimmed.len() >= 2)
    {
        return Ok(trimmed[1..trimmed.len() - 1].to_string());
    }
    if trimmed.starts_with('{') || trimmed.starts_with('[') || trimmed.contains(": ") {
        return Err(ConfigEditError::msg(
            "YAML list contains non-string mapping or nested items; ownership is ambiguous",
        ));
    }
    Ok(trimmed.to_string())
}

fn parse_yaml_flow_list(flow: &str) -> Result<Vec<String>, ConfigEditError> {
    let inner = flow
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .ok_or_else(|| ConfigEditError::msg("unable to parse YAML flow sequence"))?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    for ch in inner.chars() {
        match ch {
            '\'' if !in_double => {
                in_single = !in_single;
                current.push(ch);
            }
            '"' if !in_single => {
                in_double = !in_double;
                current.push(ch);
            }
            ',' if !in_single && !in_double => {
                items.push(unquote_yaml_scalar(&current)?);
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    if in_single || in_double {
        return Err(ConfigEditError::msg(
            "unable to parse YAML flow sequence: unterminated quote",
        ));
    }
    if !current.trim().is_empty() {
        items.push(unquote_yaml_scalar(&current)?);
    }
    Ok(items)
}

fn validate_yaml_mapping_document(
    text: &str,
    ranges: &[(usize, usize)],
) -> Result<(), ConfigEditError> {
    let mut bracket_depth: i32 = 0;
    let mut brace_depth: i32 = 0;
    let mut block_scalar_indent: Option<usize> = None;

    for &(s, e) in ranges {
        let raw_line = text[s..e].trim_end_matches(['\r', '\n']);
        let leading: String = raw_line
            .chars()
            .take_while(|c| c.is_ascii_whitespace())
            .collect();
        if leading.contains('\t') {
            return Err(ConfigEditError::msg(
                "unable to parse YAML config: tab indentation is invalid",
            ));
        }

        let trimmed_ws = raw_line.trim();
        let indent = raw_line.len() - raw_line.trim_start_matches(' ').len();
        if let Some(owner_indent) = block_scalar_indent {
            if trimmed_ws.is_empty() || indent > owner_indent {
                continue;
            }
            block_scalar_indent = None;
        }

        let code = strip_yaml_comment(raw_line);
        let code_trimmed = code.trim();
        if code_trimmed.is_empty() {
            continue;
        }

        let depth_before = bracket_depth + brace_depth;
        let mut in_single = false;
        let mut in_double = false;
        let mut escaped = false;
        for ch in code.chars() {
            if escaped {
                escaped = false;
                continue;
            }
            match ch {
                '\\' if in_double => escaped = true,
                '\'' if !in_double => in_single = !in_single,
                '"' if !in_single => in_double = !in_double,
                '[' if !in_single && !in_double => bracket_depth += 1,
                ']' if !in_single && !in_double => {
                    bracket_depth -= 1;
                    if bracket_depth < 0 {
                        return Err(ConfigEditError::msg(
                            "unable to parse YAML config: unexpected `]`",
                        ));
                    }
                }
                '{' if !in_single && !in_double => brace_depth += 1,
                '}' if !in_single && !in_double => {
                    brace_depth -= 1;
                    if brace_depth < 0 {
                        return Err(ConfigEditError::msg(
                            "unable to parse YAML config: unexpected `}`",
                        ));
                    }
                }
                _ => {}
            }
        }
        if in_single || in_double {
            return Err(ConfigEditError::msg(
                "unable to parse YAML config: unterminated string quote",
            ));
        }

        if depth_before == 0 && indent == 0 {
            if code_trimmed == "---" || code_trimmed == "..." || code_trimmed.starts_with('%') {
                continue;
            }
            if code_trimmed == "-" || code_trimmed.starts_with("- ") || !code_trimmed.contains(':')
            {
                return Err(ConfigEditError::msg(
                    "unable to parse YAML config: expected top-level mapping",
                ));
            }
        }

        if depth_before == 0 && bracket_depth == 0 && brace_depth == 0 {
            if let Some((_, rest)) = code_trimmed.split_once(':') {
                let after = rest.trim();
                if after.starts_with('|') || after.starts_with('>') {
                    block_scalar_indent = Some(indent);
                }
            }
        }
    }

    if bracket_depth != 0 || brace_depth != 0 {
        return Err(ConfigEditError::msg(
            "unable to parse YAML config: unterminated flow delimiter",
        ));
    }
    Ok(())
}

fn inspect_yaml_list(
    text: &str,
    section: &str,
    key: &str,
) -> Result<YamlListLocation, ConfigEditError> {
    let ranges = line_ranges(text);
    validate_yaml_mapping_document(text, &ranges)?;

    // Locate top-level `section:`
    let mut section_line_idx = None;
    for (idx, &(s, e)) in ranges.iter().enumerate() {
        let raw_line = text[s..e].trim_end_matches(['\r', '\n']);
        let code = strip_yaml_comment(raw_line);
        if code.trim().is_empty() {
            continue;
        }
        let indent = code.len() - code.trim_start_matches(' ').len();
        if indent == 0 {
            let trimmed = code.trim();
            if let Some((k, rest)) = trimmed.split_once(':') {
                if k.trim() == section {
                    let after_colon = rest.trim();
                    if !after_colon.is_empty() {
                        if after_colon == "{}" || is_yaml_null(after_colon) {
                            let colon_rel = code.find(':').ok_or_else(|| {
                                ConfigEditError::msg("unable to parse YAML mapping key")
                            })?;
                            let after = &code[colon_rel + 1..];
                            let trimmed_end = after.trim_end().len();
                            return Ok(YamlListLocation::EmptySectionValue {
                                value_start: s + colon_rel + 1,
                                value_end: s + colon_rel + 1 + trimmed_end,
                                line_end: e,
                            });
                        }
                        return Err(ConfigEditError::msg(format!(
                            "YAML key `{section}` must be a block mapping, found `{after_colon}`"
                        )));
                    }
                    section_line_idx = Some(idx);
                    break;
                }
            }
        }
    }

    let Some(sec_idx) = section_line_idx else {
        return Ok(YamlListLocation::MissingSection);
    };

    // Determine end of section block and find `key:` inside it.
    let mut section_end_idx = ranges.len();
    let mut child_indent: Option<usize> = None;
    let mut key_line_idx = None;
    for (idx, &(s, e)) in ranges.iter().enumerate().skip(sec_idx + 1) {
        let raw_line = text[s..e].trim_end_matches(['\r', '\n']);
        let code = strip_yaml_comment(raw_line);
        if code.trim().is_empty() {
            continue;
        }
        let indent = code.len() - code.trim_start_matches(' ').len();
        if indent == 0 {
            section_end_idx = idx;
            break;
        }
        let ci = *child_indent.get_or_insert(indent);
        if indent == ci {
            let trimmed = code.trim();
            if let Some((k, _)) = trimmed.split_once(':') {
                if k.trim() == key {
                    key_line_idx = Some((idx, ci));
                    break;
                }
            }
        }
    }

    let Some((key_idx, key_indent)) = key_line_idx else {
        let (_, sec_end_byte) = ranges[sec_idx];
        return Ok(YamlListLocation::MissingKey {
            section_header_end: sec_end_byte,
            child_indent: child_indent.unwrap_or(2),
        });
    };

    let (ks, ke) = ranges[key_idx];
    let key_raw = text[ks..ke].trim_end_matches(['\r', '\n']);
    let key_code = strip_yaml_comment(key_raw);
    let colon_rel = key_code
        .find(':')
        .ok_or_else(|| ConfigEditError::msg("unable to parse YAML mapping key"))?;
    let after_colon = &key_code[colon_rel + 1..];
    let inline_val = after_colon.trim();
    if !inline_val.is_empty() {
        if is_yaml_null(inline_val) {
            let trimmed_end = after_colon.trim_end().len();
            return Ok(YamlListLocation::NullList {
                value_start: ks + colon_rel + 1,
                value_end: ks + colon_rel + 1 + trimmed_end,
                line_end: ke,
                key_indent,
            });
        }
        if !inline_val.starts_with('[') || !inline_val.ends_with(']') {
            return Err(ConfigEditError::msg(format!(
                "YAML key `{key}` is not a list; ownership is ambiguous"
            )));
        }
        let items = parse_yaml_flow_list(inline_val)?;
        let close_rel = key_code
            .rfind(']')
            .ok_or_else(|| ConfigEditError::msg("unable to parse YAML flow sequence"))?;
        return Ok(YamlListLocation::Flow {
            items,
            close_bracket_offset: ks + close_rel,
        });
    }

    // Block sequence under `key:`.
    let mut items = Vec::new();
    let mut last_item_end = ke;
    let mut item_indent = None;
    for &(s, e) in ranges.iter().take(section_end_idx).skip(key_idx + 1) {
        let raw_line = text[s..e].trim_end_matches(['\r', '\n']);
        let code = strip_yaml_comment(raw_line);
        if code.trim().is_empty() {
            continue;
        }
        let indent = code.len() - code.trim_start_matches(' ').len();
        if indent < key_indent {
            break;
        }
        let trimmed = code.trim_start();
        if indent == key_indent && !trimmed.starts_with('-') {
            break;
        }
        if let Some(rest) = trimmed.strip_prefix('-') {
            if !rest.is_empty() && !rest.starts_with(' ') {
                return Err(ConfigEditError::msg(format!(
                    "unable to parse YAML list item under `{key}`"
                )));
            }
            item_indent.get_or_insert(indent);
            items.push(unquote_yaml_scalar(rest)?);
            last_item_end = e;
        } else {
            return Err(ConfigEditError::msg(format!(
                "YAML key `{key}` is not a flat string list; ownership is ambiguous"
            )));
        }
    }

    Ok(YamlListLocation::Block {
        items,
        insert_offset: last_item_end,
        item_indent: item_indent.unwrap_or(key_indent + 2),
    })
}

/// Byte ranges (start, end) of each line in `text`, where `end` includes the
/// trailing `\n` when present.
fn line_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut pos = 0usize;
    for line in text.split_inclusive('\n') {
        ranges.push((pos, pos + line.len()));
        pos += line.len();
    }
    if ranges.is_empty() {
        ranges.push((0, 0));
    }
    ranges
}
