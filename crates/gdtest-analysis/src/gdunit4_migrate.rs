use std::path::Path;

use anyhow::{Context, Result};
use regex::Regex;
use serde::Serialize;

use crate::framework_api;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GdUnit4MigrationStatus {
    CandidateForExecution,
    RewriteIncomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GdUnit4MigrationAction {
    pub line: usize,
    pub pattern: String,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GdUnit4MigrationIssue {
    pub line: usize,
    pub pattern: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GdUnit4MigrationOutput {
    pub source: Vec<u8>,
    pub changed: bool,
    pub status: GdUnit4MigrationStatus,
    pub rewritten: Vec<GdUnit4MigrationAction>,
    pub blocked: Vec<GdUnit4MigrationIssue>,
    pub manual_followups: Vec<GdUnit4MigrationIssue>,
}

pub fn is_gdunit4_test_file(path: &Path) -> Result<bool> {
    let source = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(is_gdunit4_test_source(&source))
}

pub fn migrate_gdunit4_file(path: &Path, res_path: &str) -> Result<GdUnit4MigrationOutput> {
    let source = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(migrate_gdunit4_source(&source, res_path))
}

pub fn is_gdunit4_test_source(source: &[u8]) -> bool {
    let text = String::from_utf8_lossy(source);
    // `extends GdUnitTestSuite`, or Godot 4's one-line `class_name X extends GdUnitTestSuite`.
    let re = Regex::new(r"^\s*(?:class_name\s+\w+\s+)?extends\s+GdUnitTestSuite\b")
        .expect("valid regex");
    text.lines().any(|line| re.is_match(line))
}

pub fn migrate_gdunit4_source(source: &[u8], _res_path: &str) -> GdUnit4MigrationOutput {
    let text = String::from_utf8_lossy(source);
    let mut rewritten = Vec::new();
    let mut blocked = Vec::new();
    let mut manual_followups = Vec::new();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let had_trailing_newline = text.ends_with('\n');
    let failure_assert =
        Regex::new(r"(^|[^\w.])assert_failure(_await)?\s*\(").expect("valid regex");

    for (idx, line) in lines.iter_mut().enumerate() {
        let line_no = idx + 1;
        let original_line = line.clone();
        let trimmed = original_line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }

        if replace_extends(line) && original_line != *line {
            rewritten.push(GdUnit4MigrationAction {
                line: line_no,
                pattern: "extends GdUnitTestSuite".to_string(),
                replacement: "extends GdTestCompatGdUnit".to_string(),
            });
        }

        if replace_matcher_base(line) {
            rewritten.push(GdUnit4MigrationAction {
                line: line_no,
                pattern: "extends GdUnitArgumentMatcher".to_string(),
                replacement: "extends RefCounted".to_string(),
            });
        }

        if remove_class_name(line) && original_line != *line {
            rewritten.push(GdUnit4MigrationAction {
                line: line_no,
                pattern: "class_name ...".to_string(),
                replacement: "(removed)".to_string(),
            });
        }

        rewrite_method_name(
            line,
            line_no,
            "simulate_action_release",
            "simulate_action_released",
            &mut rewritten,
        );
        rewrite_method_name(
            line,
            line_no,
            "simulate_mouse_button_release",
            "simulate_mouse_button_released",
            &mut rewritten,
        );
        rewrite_method_name(
            line,
            line_no,
            "simulate_key_release",
            "simulate_key_released",
            &mut rewritten,
        );
        rewrite_call_name(
            line,
            line_no,
            "await_input_processed",
            "wait_process_frame",
            &mut rewritten,
        );
        // scene_runner(path), monitor_signals(), assert_signal(obj).is_emitted(...),
        // do_return(v).on(mock).f(args) and verify(mock, n).f(args) stay as they
        // are: GdTestCompatGdUnit has them with gdUnit4's behaviour.

        if original_line.contains("clean_temp_dir(") {
            manual_followups.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "clean_temp_dir(...)".to_string(),
                message: "clean_temp_dir() has no safe generic rewrite in v1; convert it manually to delete_temp_dir(name) when the temp dir name is explicit.".to_string(),
            });
        }
        if original_line.contains("verify_signal(") {
            manual_followups.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "verify_signal(...)".to_string(),
                message: "verify_signal() is not auto-migrated in v1; inspect the watcher state manually.".to_string(),
            });
        }
        if original_line.contains("GdUnitTuple") || original_line.contains("tuple(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "GdUnitTuple / tuple(...)".to_string(),
                message: "GdUnitTuple-based parameterized tests are not auto-migrated in v1."
                    .to_string(),
            });
        }
        if original_line.contains("@GdUnitMock") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "@GdUnitMock".to_string(),
                message: "Annotation-driven mock injection is not auto-migrated in v1.".to_string(),
            });
        }
        // mock(klass, RETURN_DEEP_STUB) and the other mock modes stay as they
        // are: GdTestCompatGdUnit has them, with gdUnit4 6.2.3's behaviour.
        if original_line.contains("verify_no_more_interactions(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "verify_no_more_interactions(...)".to_string(),
                message: "verify_no_more_interactions() has no gdtest equivalent in v1."
                    .to_string(),
            });
        }
        if original_line.contains("reset(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "reset(...)".to_string(),
                message: "reset(mock) has no gdtest equivalent in v1.".to_string(),
            });
        }
        if original_line.contains("InputFactory.") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "InputFactory.*".to_string(),
                message: "InputFactory helpers are not auto-migrated in v1.".to_string(),
            });
        }
        // The runner's simulate_screen_touch_*(), get_screen_touch_drag_position(),
        // simulate_mouse_move_relative/absolute() and get/set_mouse_position()
        // stay as they are: CompatSceneRunner has them, as gdUnit4's runner.
        if original_line.contains("override_failure_message(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "override_failure_message(...)".to_string(),
                message: "Fluent failure-message overrides are not supported by the compat layer."
                    .to_string(),
            });
        }
        if original_line.contains("append_failure_message(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "append_failure_message(...)".to_string(),
                message: "Fluent failure-message appends are not supported by the compat layer."
                    .to_string(),
            });
        }
        // assert_failure() runs, but checks what gdtest reports, not gdUnit4's text.
        if failure_assert.is_match(&original_line) {
            manual_followups.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "assert_failure(...)".to_string(),
                message: "assert_failure() runs the assertions, but their failure messages are \
                    gdtest's, not gdUnit4's: update has_message(), contains_message() and \
                    starts_with_message() to the text gdtest reports."
                    .to_string(),
            });
        }
        // `assert_error(...)` chains often continue on the next line.
        if original_line.contains(".is_runtime_error(") {
            manual_followups.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "assert_error(...).is_runtime_error(...)".to_string(),
                message: "gdtest fails a test on any runtime error, even an expected one: \
                    remove the check, or the file will not run."
                    .to_string(),
            });
        }
        if original_line.contains(".matches(") && original_line.contains("assert_str(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "assert_str(...).matches(...)".to_string(),
                message: "String regex assertions have no direct gdtest rewrite in v1.".to_string(),
            });
        }
        if original_line.contains(".contains_same(") && original_line.contains("assert_array(") {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "assert_array(...).contains_same(...)".to_string(),
                message:
                    "Reference-identity collection assertions have no gdtest equivalent in v1."
                        .to_string(),
            });
        }
        if (original_line.contains(".extract(") || original_line.contains(".extractv("))
            && original_line.contains("assert_array(")
        {
            blocked.push(GdUnit4MigrationIssue {
                line: line_no,
                pattern: "assert_array(...).extract(...)".to_string(),
                message: "Extractor helpers are not auto-migrated in v1.".to_string(),
            });
        }
    }

    // What the file still takes from gdUnit4: without it, the migrated file
    // would not load, or its tests would fail, with no warning from the migrator.
    for found in framework_api::find_framework_uses(
        &lines,
        framework_api::GDUNIT4_ONLY_CALLS,
        framework_api::GDUNIT4_ONLY_NAMES,
        Some("GdUnit"),
    ) {
        manual_followups.push(GdUnit4MigrationIssue {
            line: found.line,
            pattern: found.what.clone(),
            message: format!(
                "`{}` comes from gdUnit4 and gdtest has no equivalent: replace it, or the file will not run.",
                found.what
            ),
        });
    }

    // Parameterised tests can span several lines: rewrite them on the whole text.
    let indent_unit = if text.contains("\n\t") { "\t" } else { "    " };
    let body = rewrite_test_parameters(&lines.join("\n"), indent_unit, &mut rewritten);
    lines = body.split('\n').map(str::to_string).collect();

    dedup_issues(&mut blocked);
    dedup_issues(&mut manual_followups);

    if !blocked.is_empty() || !manual_followups.is_empty() {
        let mut header: Vec<String> =
            vec!["# gdtest migrate gdunit4: manual follow-up required".to_string()];
        for issue in blocked.iter().chain(manual_followups.iter()) {
            header.push(format!("# line {}: {}", issue.line, issue.message));
        }
        header.push(String::new());
        let mut merged = header;
        merged.extend(lines);
        lines = merged;
    }

    let mut rendered = lines.join("\n");
    if had_trailing_newline {
        rendered.push('\n');
    }

    let changed = rendered.as_bytes() != source;
    let status = if blocked.is_empty() && manual_followups.is_empty() {
        GdUnit4MigrationStatus::CandidateForExecution
    } else {
        GdUnit4MigrationStatus::RewriteIncomplete
    };

    GdUnit4MigrationOutput {
        source: rendered.into_bytes(),
        changed,
        status,
        rewritten,
        blocked,
        manual_followups,
    }
}

fn replace_extends(line: &mut String) -> bool {
    let original = line.clone();
    *line = line.replace("extends GdUnitTestSuite", "extends GdTestCompatGdUnit");
    *line != original
}

/// A user argument matcher declared in the suite (an inner class extending
/// gdUnit4's GdUnitArgumentMatcher) must load without gdUnit4: the compat
/// treats any object with an `is_match(value)` method as a matcher.
fn replace_matcher_base(line: &mut String) -> bool {
    let re = Regex::new(r"\bextends\s+GdUnitArgumentMatcher\b").expect("valid regex");
    if !re.is_match(line) {
        return false;
    }
    *line = re.replace(line, "extends RefCounted").into_owned();
    true
}

/// The migrated copy must not declare the original's global class name. On a
/// one-line `class_name X extends Y`, the `extends` part stays.
fn remove_class_name(line: &mut String) -> bool {
    let re = Regex::new(r"^(\s*)class_name\s+\w+\s*(.*)$").expect("valid regex");
    let Some(caps) = re.captures(line) else {
        return false;
    };
    *line = if caps[2].is_empty() {
        String::new()
    } else {
        format!("{}{}", &caps[1], &caps[2])
    };
    true
}

fn rewrite_call_name(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    rewritten: &mut Vec<GdUnit4MigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, old_name, cursor) {
        line.replace_range(start..end, &format!("{new_name}({args})"));
        rewritten.push(GdUnit4MigrationAction {
            line: line_no,
            pattern: format!("{old_name}(...)"),
            replacement: format!("{new_name}(...)"),
        });
        cursor = start + new_name.len();
    }
}

/// Like `rewrite_call_name`, but also matches `receiver.old_name(...)`: SceneRunner
/// methods are always called on the runner, never bare.
fn rewrite_method_name(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    rewritten: &mut Vec<GdUnit4MigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_call(line, old_name, cursor, true) {
        line.replace_range(start..end, &format!("{new_name}({args})"));
        rewritten.push(GdUnit4MigrationAction {
            line: line_no,
            pattern: format!("{old_name}(...)"),
            replacement: format!("{new_name}(...)"),
        });
        cursor = start + new_name.len();
    }
}

/// gdUnit4 runs `func test_x(a, b, test_parameters := [[1, 2], [3, 4]]):` once per
/// row, spreading it over the other parameters. gdtest does the same with the
/// rows returned by a companion `get_test_x_cases()`: declare it, and drop the
/// `test_parameters` parameter. gdUnit4 also takes `_test_parameters`, and rows
/// from a call (`:= make_rows()`) or a property (`:= rows`): the cases function
/// returns the same expression, evaluated on the suite as gdUnit4 does.
fn rewrite_test_parameters(
    text: &str,
    indent_unit: &str,
    rewritten: &mut Vec<GdUnit4MigrationAction>,
) -> String {
    let header = Regex::new(r"(?m)^([ \t]*)func[ \t]+(test\w*)[ \t]*\(").expect("valid regex");
    let param = Regex::new(r"(?s)^_?test_parameters\s*(?::\s*[\w\[\]]+\s*)?:?=\s*(.+)$")
        .expect("valid regex");
    let tail = Regex::new(r"^\s*(->\s*[\w\[\]]+\s*)?:").expect("valid regex");
    let mut out = text.to_string();
    let found: Vec<_> = header
        .captures_iter(text)
        .map(|c| {
            let m = c.get(0).expect("match");
            (m.start(), m.end() - 1, c[1].to_string(), c[2].to_string())
        })
        .collect();
    // From the end, so earlier offsets stay valid.
    for (start, open, indent, name) in found.into_iter().rev() {
        let Some(close) = find_matching_paren(text, open) else {
            continue;
        };
        let args: Vec<String> = split_top_level_args(&text[open + 1..close])
            .into_iter()
            .filter(|a| !a.trim().is_empty())
            .collect();
        let Some(last) = args.last().map(|a| a.trim().to_string()) else {
            continue;
        };
        let Some(cases) = param.captures(&last).map(|c| c[1].trim().to_string()) else {
            continue;
        };
        let Some(after) = tail.captures(&text[close + 1..]) else {
            continue;
        };
        let end = close + 1 + after.get(0).map_or(0, |m| m.end());
        let ret = after
            .get(1)
            .map_or(String::new(), |m| format!(" {}", m.as_str().trim()));
        let others: Vec<String> = args[..args.len() - 1]
            .iter()
            .map(|a| a.trim().to_string())
            .collect();
        let line = text[..start].matches('\n').count() + 1;
        out.replace_range(
            start..end,
            &format!(
                "{indent}func get_{name}_cases() -> Array:\n{indent}{indent_unit}return {cases}\n\n\
                 {indent}func {name}({}){ret}:",
                others.join(", ")
            ),
        );
        rewritten.push(GdUnit4MigrationAction {
            line,
            pattern: "func test_x(..., test_parameters := [...])".to_string(),
            replacement: "func get_test_x_cases() + func test_x(...)".to_string(),
        });
    }
    out
}

fn find_named_call(line: &str, name: &str, from: usize) -> Option<(usize, usize, String)> {
    find_call(line, name, from, false)
}

/// Finds `name(...)` at or after `from`. With `allow_receiver`, `obj.name(...)` matches
/// too (the returned range starts at `name`, so the receiver is kept).
fn find_call(
    line: &str,
    name: &str,
    from: usize,
    allow_receiver: bool,
) -> Option<(usize, usize, String)> {
    let needle = format!("{name}(");
    let mut search = from;
    while let Some(found) = line[search..].find(&needle) {
        let start = search + found;
        if start > 0 {
            let prev = line[..start].chars().next_back().unwrap_or(' ');
            if prev.is_ascii_alphanumeric() || prev == '_' || (prev == '.' && !allow_receiver) {
                search = start + needle.len();
                continue;
            }
        }
        let open = start + name.len();
        let end = find_matching_paren(line, open)?;
        return Some((start, end + 1, line[(open + 1)..end].to_string()));
    }
    None
}

fn find_matching_paren(text: &str, open_idx: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    if bytes.get(open_idx) != Some(&b'(') {
        return None;
    }
    let mut depth = 0usize;
    let mut in_string: Option<u8> = None;
    let mut escaped = false;
    for (idx, byte) in bytes.iter().enumerate().skip(open_idx) {
        if let Some(quote) = in_string {
            if escaped {
                escaped = false;
                continue;
            }
            if *byte == b'\\' {
                escaped = true;
                continue;
            }
            if *byte == quote {
                in_string = None;
            }
            continue;
        }
        match *byte {
            b'"' | b'\'' => in_string = Some(*byte),
            b'(' | b'[' | b'{' => depth += 1,
            b')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return Some(idx);
                }
            }
            b']' | b'}' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    None
}

fn split_top_level_args(args: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut brace = 0usize;
    let mut in_string: Option<char> = None;
    let mut escaped = false;
    for ch in args.chars() {
        if let Some(quote) = in_string {
            current.push(ch);
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == quote {
                in_string = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => {
                in_string = Some(ch);
                current.push(ch);
            }
            '(' => {
                paren += 1;
                current.push(ch);
            }
            ')' => {
                paren = paren.saturating_sub(1);
                current.push(ch);
            }
            '[' => {
                bracket += 1;
                current.push(ch);
            }
            ']' => {
                bracket = bracket.saturating_sub(1);
                current.push(ch);
            }
            '{' => {
                brace += 1;
                current.push(ch);
            }
            '}' => {
                brace = brace.saturating_sub(1);
                current.push(ch);
            }
            ',' if paren == 0 && bracket == 0 && brace == 0 => {
                let part = current.trim();
                if !part.is_empty() {
                    parts.push(part.to_string());
                }
                current.clear();
            }
            _ => current.push(ch),
        }
    }
    let part = current.trim();
    if !part.is_empty() {
        parts.push(part.to_string());
    }
    parts
}

fn dedup_issues(issues: &mut Vec<GdUnit4MigrationIssue>) {
    issues.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.pattern.cmp(&b.pattern)));
    issues.dedup_by(|a, b| a.line == b.line && a.pattern == b.pattern && a.message == b.message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_basic_gdunit4_suite() {
        let src = br#"class_name DamageSuite
extends GdUnitTestSuite

func test_scene() -> void:
    verify(mock_ai, 2).fire()
    verify(mock_ai).rest()
    var runner := scene_runner("res://ui/panel.tscn")
    simulate_action_release("jump")
    simulate_mouse_button_release(MOUSE_BUTTON_LEFT)
    simulate_key_release(KEY_A)
    await await_input_processed()
"#;
        let out = migrate_gdunit4_source(src, "res://test/test_damage.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(!text.contains("class_name DamageSuite"));
        assert!(text.contains("extends GdTestCompatGdUnit"));
        // The compat base has gdUnit4's verify() and scene_runner(path).
        assert!(text.contains("verify(mock_ai, 2).fire()"));
        assert!(text.contains("verify(mock_ai).rest()"));
        assert!(text.contains("scene_runner(\"res://ui/panel.tscn\")"));
        assert!(text.contains("simulate_action_released(\"jump\")"));
        assert!(text.contains("simulate_mouse_button_released(MOUSE_BUTTON_LEFT)"));
        assert!(text.contains("simulate_key_released(KEY_A)"));
        assert!(text.contains("await wait_process_frame()"));
        assert_eq!(out.status, GdUnit4MigrationStatus::CandidateForExecution);
    }

    #[test]
    fn flags_unsupported_patterns() {
        let src = br#"extends GdUnitTestSuite

func test_params() -> void:
    var t = tuple("a", "b")
    var m = mock(MyType, RETURN_DEEP_STUB)
    monitor_signals(self)
    verify_signal(self)
    clean_temp_dir()
    InputFactory.simulate_key_pressed(KEY_A)
    verify_no_more_interactions(m)
    reset(m)
    override_failure_message("boom")
"#;
        let out = migrate_gdunit4_source(src, "res://test/test_blocked.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.starts_with("# gdtest migrate gdunit4: manual follow-up required"));
        assert_eq!(out.status, GdUnit4MigrationStatus::RewriteIncomplete);
        assert!(
            out.blocked
                .iter()
                .any(|i| i.pattern == "GdUnitTuple / tuple(...)")
        );
        assert!(!out.blocked.iter().any(|i| i.pattern.contains("DEEP_STUB")));
        assert!(
            out.blocked
                .iter()
                .any(|i| i.pattern == "verify_no_more_interactions(...)")
        );
        assert!(out.blocked.iter().any(|i| i.pattern == "reset(...)"));
        assert!(out.blocked.iter().any(|i| i.pattern == "InputFactory.*"));
        assert!(
            !out.manual_followups
                .iter()
                .any(|i| i.pattern == "monitor_signals(...)")
        );
        assert!(
            out.manual_followups
                .iter()
                .any(|i| i.pattern == "verify_signal(...)")
        );
        assert!(
            out.manual_followups
                .iter()
                .any(|i| i.pattern == "clean_temp_dir(...)")
        );
    }

    #[test]
    fn keeps_assert_error_and_flags_is_runtime_error() {
        let src = b"extends GdUnitTestSuite\n\nfunc test_errors() -> void:\n\tawait assert_error(func() -> void: run())\\\n\t\t.is_push_error(\"no target\")\n\tawait assert_error(func() -> void: crash())\\\n\t\t.is_runtime_error(\"Division by zero\")\n";
        let out = migrate_gdunit4_source(src, "res://test/test_errors.gd");
        let text = String::from_utf8(out.source).unwrap();
        // The compat base has assert_error() with is_push_error().
        assert!(text.contains(
            "await assert_error(func() -> void: run())\\\n\t\t.is_push_error(\"no target\")"
        ));
        assert!(
            !out.manual_followups
                .iter()
                .any(|i| i.pattern == "assert_error()")
        );
        let flagged: Vec<_> = out
            .manual_followups
            .iter()
            .filter(|i| i.pattern == "assert_error(...).is_runtime_error(...)")
            .map(|i| i.line)
            .collect();
        assert_eq!(flagged, vec![7]);
        assert_eq!(out.status, GdUnit4MigrationStatus::RewriteIncomplete);
    }

    #[test]
    fn rewrites_test_parameters_into_a_cases_function() {
        let src = b"extends GdUnitTestSuite\n\nfunc test_one(a: int, test_parameters := [[1], [2]]) -> void:\n\tassert_int(a).is_positive()\n\n\nfunc test_many(amount: int, armor: int, expected: int, test_parameters := [\n\t\t[10, 0, 10],\n\t\t[3, 10, 1],\n\t]) -> void:\n\tassert_int(amount - armor).is_equal(expected)\n\n\nfunc test_plain() -> void:\n\tpass\n";
        let out = migrate_gdunit4_source(src, "res://test/test_params.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains(
            "func get_test_one_cases() -> Array:\n\treturn [[1], [2]]\n\nfunc test_one(a: int) -> void:\n"
        ));
        assert!(text.contains("func get_test_many_cases() -> Array:\n\treturn [\n\t\t[10, 0, 10],\n\t\t[3, 10, 1],\n\t]\n\n"));
        assert!(text.contains("func test_many(amount: int, armor: int, expected: int) -> void:\n"));
        assert!(text.contains("func test_plain() -> void:\n"));
        assert_eq!(out.status, GdUnit4MigrationStatus::CandidateForExecution);
    }

    #[test]
    fn flags_assert_failure_for_its_messages() {
        let src = b"extends GdUnitTestSuite\n\nfunc test_a() -> void:\n\tassert_failure(func() -> void: assert_int(1).is_zero()) \\\n\t\t.has_message(\"x\")\n\tawait assert_failure_await(func() -> void: pass).is_success()\n";
        let out = migrate_gdunit4_source(src, "res://test/test_failure.gd");
        let flagged: Vec<(usize, &str)> = out
            .manual_followups
            .iter()
            .map(|i| (i.line, i.pattern.as_str()))
            .collect();
        assert_eq!(
            flagged,
            vec![(4, "assert_failure(...)"), (6, "assert_failure(...)")]
        );
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("failure messages are gdtest's"));
    }

    #[test]
    fn rewrites_underscored_test_parameters() {
        let src = b"extends GdUnitTestSuite\n\nfunc test_split(a: String, b: String, _test_parameters := _string_args(\"abc\", \"d,ef\")) -> void:\n\tassert_str(a).is_equal(b)\n";
        let out = migrate_gdunit4_source(src, "res://test/test_params.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains(
            "func get_test_split_cases() -> Array:\n\treturn _string_args(\"abc\", \"d,ef\")\n\nfunc test_split(a: String, b: String) -> void:\n"
        ));
        assert_eq!(out.status, GdUnit4MigrationStatus::CandidateForExecution);
    }

    #[test]
    fn rewrites_underscore_and_provider_test_parameters() {
        let src = b"extends GdUnitTestSuite\n\nvar rows := [[1], [2]]\n\nfunc make_rows() -> Array:\n\treturn [[3]]\n\n@warning_ignore(\"unused_parameter\")\nfunc test_a(a: int, _test_parameters := [[1], [2]]) -> void:\n\tpass\n\nfunc test_b(a: int, test_parameters := make_rows()) -> void:\n\tpass\n\nfunc test_c(a: int, _test_parameters: Array = rows) -> void:\n\tpass\n";
        let out = migrate_gdunit4_source(src, "res://test/p_test.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("func get_test_a_cases() -> Array:\n\treturn [[1], [2]]\n\nfunc test_a(a: int) -> void:\n"), "{text}");
        assert!(text.contains("func get_test_b_cases() -> Array:\n\treturn make_rows()\n\nfunc test_b(a: int) -> void:\n"), "{text}");
        assert!(
            text.contains(
                "func get_test_c_cases() -> Array:\n\treturn rows\n\nfunc test_c(a: int) -> void:\n"
            ),
            "{text}"
        );
        assert_eq!(out.status, GdUnit4MigrationStatus::CandidateForExecution);
    }

    #[test]
    fn rewrites_scene_runner_release_methods_on_the_runner() {
        let src = br#"extends GdUnitTestSuite

func test_input():
    var runner := scene_runner("res://player.tscn")
    runner.simulate_action_release("jump")
    runner.simulate_key_release(KEY_A)
    runner.simulate_mouse_button_release(MOUSE_BUTTON_LEFT)
"#;
        let out = migrate_gdunit4_source(src, "res://test/test_input.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("runner.simulate_action_released(\"jump\")"));
        assert!(text.contains("runner.simulate_key_released(KEY_A)"));
        assert!(text.contains("runner.simulate_mouse_button_released(MOUSE_BUTTON_LEFT)"));
        assert!(!text.contains("_release("));
    }

    #[test]
    fn keeps_touch_and_animated_pointer_calls() {
        let src = b"extends GdUnitTestSuite\n\nfunc test_touch() -> void:\n\tvar runner := scene_runner(\"res://pad.tscn\")\n\trunner.simulate_screen_touch_pressed(0, Vector2(1, 1))\n\tawait runner.simulate_screen_touch_drag_drop(0, Vector2.ZERO, Vector2(9, 0), 0.2)\n\tawait runner.simulate_mouse_move_relative(Vector2(5, 0), 0.1)\n\tawait runner.simulate_mouse_move_absolute(Vector2(5, 0), 0.1)\n";
        let out = migrate_gdunit4_source(src, "res://test/touch_test.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert_eq!(
            out.status,
            GdUnit4MigrationStatus::CandidateForExecution,
            "{text}"
        );
        assert!(text.contains("\tawait runner.simulate_mouse_move_relative(Vector2(5, 0), 0.1)\n"));
    }

    #[test]
    fn rewrites_inner_argument_matcher_base() {
        let src = b"extends GdUnitTestSuite\n\nclass AmountMatcher extends GdUnitArgumentMatcher:\n\tfunc is_match(v) -> bool:\n\t\treturn v == 1\n\nclass Other:\n\textends GdUnitArgumentMatcher\n";
        let out = migrate_gdunit4_source(src, "res://test/m_test.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("class AmountMatcher extends RefCounted:\n"));
        assert!(text.contains("\textends RefCounted\n"));
        assert!(!text.contains("GdUnitArgumentMatcher"));
        assert!(
            out.rewritten
                .iter()
                .any(|a| a.pattern == "extends GdUnitArgumentMatcher")
        );
    }

    #[test]
    fn handles_one_line_class_name_and_extends() {
        let src =
            b"class_name PlayerTest extends GdUnitTestSuite\n\nfunc test_x() -> void:\n\tpass\n";
        assert!(is_gdunit4_test_source(src));
        let out = migrate_gdunit4_source(src, "res://test/PlayerTest.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.starts_with("extends GdTestCompatGdUnit\n"));
        assert!(!text.contains("class_name"));
    }

    #[test]
    fn detects_gdunit4_test_source() {
        assert!(is_gdunit4_test_source(
            br#"extends GdUnitTestSuite

func test_foo() -> void:
    pass
"#
        ));
        assert!(!is_gdunit4_test_source(
            br#"extends GdTest

func test_foo() -> void:
    pass
"#
        ));
    }
}
