use std::path::Path;

use anyhow::{Context, Result};
use regex::Regex;
use serde::Serialize;

use crate::framework_api;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GutMigrationStatus {
    CandidateForExecution,
    RewriteIncomplete,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GutMigrationAction {
    pub line: usize,
    pub pattern: String,
    pub replacement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GutMigrationIssue {
    pub line: usize,
    pub pattern: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct GutMigrationOutput {
    pub source: Vec<u8>,
    pub changed: bool,
    pub status: GutMigrationStatus,
    pub rewritten: Vec<GutMigrationAction>,
    pub blocked: Vec<GutMigrationIssue>,
    pub manual_followups: Vec<GutMigrationIssue>,
}

pub fn is_gut_test_file(path: &Path) -> Result<bool> {
    let source = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(is_gut_test_source(&source))
}

pub fn migrate_gut_file(path: &Path, res_path: &str) -> Result<GutMigrationOutput> {
    let source = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    Ok(migrate_gut_source(&source, res_path))
}

pub fn is_gut_test_source(source: &[u8]) -> bool {
    let text = String::from_utf8_lossy(source);
    // Also Godot 4's one-line `class_name X extends GutTest`.
    let re = Regex::new(r#"^\s*(?:class_name\s+\w+\s+)?extends\s+(?:GutTest\b|"res://addons/gut/test\.gd"|'res://addons/gut/test\.gd')"#)
        .expect("valid regex");
    text.lines().any(|line| re.is_match(line))
}

pub fn migrate_gut_source(source: &[u8], _res_path: &str) -> GutMigrationOutput {
    let text = String::from_utf8_lossy(source);
    let mut rewritten = Vec::new();
    let mut blocked = Vec::new();
    let mut manual_followups = Vec::new();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let had_trailing_newline = text.ends_with('\n');
    let indent_unit = if text.contains("\n\t") { "\t" } else { "    " };

    for (idx, line) in lines.iter_mut().enumerate() {
        let line_no = idx + 1;
        let original_line = line.clone();
        let trimmed = original_line.trim_start();
        if trimmed.starts_with('#') {
            continue;
        }

        if replace_extends(line) && original_line != *line {
            rewritten.push(GutMigrationAction {
                line: line_no,
                pattern: "extends GutTest".to_string(),
                replacement: "extends GdTest".to_string(),
            });
        }

        // The migrated copy must not declare the original's global class name.
        if remove_class_name(line) {
            rewritten.push(GutMigrationAction {
                line: line_no,
                pattern: "class_name ...".to_string(),
                replacement: "(removed)".to_string(),
            });
        }

        rewrite_constructor_chain(
            line,
            line_no,
            "partial_double",
            "partial_mock",
            &mut rewritten,
        );
        rewrite_constructor_chain(line, line_no, "double", "mock", &mut rewritten);
        rewrite_stub_to_return(line, line_no, &mut rewritten);
        rewrite_call_name(line, line_no, "fail_test", "fail", &mut rewritten);
        rewrite_call_name(
            line,
            line_no,
            "yield_for",
            "wait_physics_seconds",
            &mut rewritten,
        );
        rewrite_call_name(
            line,
            line_no,
            "yield_frames",
            "wait_physics_frames",
            &mut rewritten,
        );
        rewrite_call_name(
            line,
            line_no,
            "wait_frames",
            "wait_physics_frames",
            &mut rewritten,
        );
        // wait_seconds(time, msg): the message only labels GUT's log line, so drop it.
        rewrite_call_keep_args(
            line,
            line_no,
            "wait_seconds",
            "wait_physics_seconds",
            1,
            true,
            &mut rewritten,
            &mut manual_followups,
        );
        // autofree/autoqfree/add_child_autoqfree: gdtest frees registered objects after each
        // test, queue_free() for nodes in the tree, free() otherwise, so both GUT flavours map to it.
        rewrite_call_keep_args(
            line,
            line_no,
            "add_child_autoqfree",
            "add_child_autofree",
            1,
            false,
            &mut rewritten,
            &mut manual_followups,
        );
        rewrite_call_keep_args(
            line,
            line_no,
            "autoqfree",
            "autoref",
            1,
            false,
            &mut rewritten,
            &mut manual_followups,
        );
        rewrite_call_keep_args(
            line,
            line_no,
            "autofree",
            "autoref",
            1,
            false,
            &mut rewritten,
            &mut manual_followups,
        );
        rewrite_pass_test(line, line_no, &mut rewritten, &mut manual_followups);
        rewrite_wait_process_frames(line, line_no, &mut rewritten, &mut manual_followups);
        rewrite_wait_idle_frames(line, line_no, &mut rewritten, &mut manual_followups);
        rewrite_wait_predicate(line, line_no, "wait_until", &mut rewritten);
        rewrite_wait_predicate(line, line_no, "wait_while", &mut rewritten);
        // watch_signals(), the assert_signal_emitted*() family, get_signal_*()
        // and wait_for_signal() stay as they are: GdTest has them with GUT's
        // after-the-fact semantics.
        rewrite_yield_to(line, line_no, &mut rewritten, &mut manual_followups);

        let parameterised = rewrite_use_parameters(line, line_no, indent_unit, &mut rewritten);
        if !parameterised && original_line.contains("use_parameters(") {
            blocked.push(GutMigrationIssue {
                line: line_no,
                pattern: "use_parameters(...)".to_string(),
                message: "use_parameters() is only rewritten as the default of a test's single \
                          parameter, `func test_x(p = use_parameters(cases)):`; convert this one by hand."
                    .to_string(),
            });
        }
        // assert_engine_error*(), assert_push_error*(), assert_push_warning*(),
        // get_errors() and print_tracked_errors() stay as they are: GdTest has
        // them, on what Godot logs during the test, as GUT's error tracker.
        if trimmed.starts_with("func should_skip_script(") {
            blocked.push(GutMigrationIssue {
                line: line_no,
                pattern: "should_skip_script()".to_string(),
                message: "Script-level skip behavior is not auto-migrated; convert it manually."
                    .to_string(),
            });
        }
        if original_line.contains("partial_double_singleton(")
            || original_line.contains("double_singleton(")
        {
            blocked.push(GutMigrationIssue {
                line: line_no,
                pattern: "double_singleton()/partial_double_singleton()".to_string(),
                message:
                    "Singleton doubles need manual migration; no safe gdtest rewrite is applied."
                        .to_string(),
            });
        }
        if original_line.contains("double(")
            && !original_line.contains(".new()")
            && line == &original_line
        {
            blocked.push(GutMigrationIssue {
                line: line_no,
                pattern: "double(...)".to_string(),
                message: "Only `double(...).new()` is auto-rewritten in v1. Other double() forms need manual review.".to_string(),
            });
        }
        if original_line.contains("partial_double(")
            && !original_line.contains(".new()")
            && line == &original_line
        {
            blocked.push(GutMigrationIssue {
                line: line_no,
                pattern: "partial_double(...)".to_string(),
                message: "Only `partial_double(...).new()` is auto-rewritten in v1. Other partial_double() forms need manual review.".to_string(),
            });
        }
        if original_line.contains("stub(")
            && original_line.contains(".to_")
            && line == &original_line
        {
            manual_followups.push(GutMigrationIssue {
                line: line_no,
                pattern: "stub(...).to_*".to_string(),
                message: "This stub chain was not recognized as a safe direct-value rewrite; convert it manually.".to_string(),
            });
        }
    }

    rename_inner_test_classes(&mut lines, &mut rewritten);

    // What the file still takes from GUT: without it, the migrated file would
    // not load, or its tests would fail, with no warning from the migrator.
    for found in framework_api::find_framework_uses(
        &lines,
        framework_api::GUT_ONLY_CALLS,
        framework_api::GUT_ONLY_NAMES,
        None,
    ) {
        manual_followups.push(GutMigrationIssue {
            line: found.line,
            pattern: found.what.clone(),
            message: format!(
                "`{}` comes from GUT and gdtest has no equivalent: replace it, or the file will not run.",
                found.what
            ),
        });
    }
    for found in framework_api::foreign_test_class_bases(&lines) {
        manual_followups.push(GutMigrationIssue {
            line: found.line,
            pattern: format!("extends {}", found.what),
            message: format!(
                "This test class extends `{}`, not GutTest: migrate that base class too, \
                 or its tests will not run as before.",
                found.what
            ),
        });
    }

    dedup_issues(&mut blocked);
    dedup_issues(&mut manual_followups);

    if !blocked.is_empty() || !manual_followups.is_empty() {
        let mut header: Vec<String> =
            vec!["# gdtest migrate gut: manual follow-up required".to_string()];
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
        GutMigrationStatus::CandidateForExecution
    } else {
        GutMigrationStatus::RewriteIncomplete
    };

    GutMigrationOutput {
        source: rendered.into_bytes(),
        changed,
        status,
        rewritten,
        blocked,
        manual_followups,
    }
}

/// GUT runs the top-level inner classes whose name starts with `Test` (its default
/// `inner_class_prefix`); gdtest runs the ones named `describe_*`. Rename each such
/// class, and the references to it in the same file, so its tests keep running.
fn rename_inner_test_classes(lines: &mut [String], rewritten: &mut Vec<GutMigrationAction>) {
    let declaration = Regex::new(r"^class\s+(Test\w*)\b").expect("valid regex");
    let mut names = Vec::new();
    for (idx, line) in lines.iter().enumerate() {
        if let Some(caps) = declaration.captures(line) {
            let name = caps[1].to_string();
            rewritten.push(GutMigrationAction {
                line: idx + 1,
                pattern: format!("class {name}"),
                replacement: format!("class describe_{name}"),
            });
            names.push(name);
        }
    }
    for name in names {
        let reference =
            Regex::new(&format!(r"(^|[^\w.]){}\b", regex::escape(&name))).expect("valid regex");
        for line in lines.iter_mut() {
            if line.trim_start().starts_with('#') {
                continue;
            }
            let replaced = reference.replace_all(line, |caps: &regex::Captures| {
                format!("{}describe_{name}", &caps[1])
            });
            if replaced != *line {
                *line = replaced.into_owned();
            }
        }
    }
}

/// On a one-line `class_name X extends Y`, the `extends` part stays.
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

fn replace_extends(line: &mut String) -> bool {
    let original = line.clone();
    *line = line.replace("extends GutTest", "extends GdTest");
    *line = line.replace("extends \"res://addons/gut/test.gd\"", "extends GdTest");
    *line = line.replace("extends 'res://addons/gut/test.gd'", "extends GdTest");
    *line != original
}

fn rewrite_call_name(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    rewritten: &mut Vec<GutMigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, old_name, cursor) {
        line.replace_range(start..end, &format!("{new_name}({args})"));
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: format!("{old_name}(...)"),
            replacement: format!("{new_name}(...)"),
        });
        cursor = start + new_name.len();
    }
}

/// Renames `old_name(...)` to `new_name(...)` when it has at most `keep` arguments.
/// With more, extra arguments are dropped when `drop_extra`, else the call is left for
/// a manual follow-up.
#[allow(clippy::too_many_arguments)]
fn rewrite_call_keep_args(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    keep: usize,
    drop_extra: bool,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, old_name, cursor) {
        let parsed = split_top_level_args(&args);
        if parsed.len() > keep && !drop_extra {
            manual_followups.push(GutMigrationIssue {
                line: line_no,
                pattern: format!("{old_name}(...)"),
                message: format!("{old_name} only auto-rewrites to {new_name} with at most {keep} argument(s); convert this call manually."),
            });
            cursor = end;
            continue;
        }
        let kept = parsed.into_iter().take(keep).collect::<Vec<_>>().join(", ");
        line.replace_range(start..end, &format!("{new_name}({kept})"));
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: format!("{old_name}(...)"),
            replacement: format!("{new_name}(...)"),
        });
        cursor = start + new_name.len();
    }
}

/// `pass_test("why")` on its own line becomes `pass`: a gdtest test with no failed
/// assertion already passes. Anywhere else (e.g. inside an expression) it is flagged.
fn rewrite_pass_test(
    line: &mut String,
    line_no: usize,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    let Some((start, end, _)) = find_named_call(line, "pass_test", 0) else {
        return;
    };
    let indent_len = line.len() - line.trim_start().len();
    let rest = line[end..].trim();
    if start == indent_len && (rest.is_empty() || rest.starts_with('#')) {
        line.replace_range(start..end, "pass");
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: "pass_test(...)".to_string(),
            replacement: "pass".to_string(),
        });
    } else {
        manual_followups.push(GutMigrationIssue {
            line: line_no,
            pattern: "pass_test(...)".to_string(),
            message:
                "pass_test() only auto-rewrites as a statement on its own line; remove it by hand."
                    .to_string(),
        });
    }
}

fn rewrite_wait_process_frames(
    line: &mut String,
    line_no: usize,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    rewrite_wait_single_frame(
        line,
        line_no,
        "wait_process_frames",
        "wait_process_frame",
        rewritten,
        manual_followups,
    );
}

fn rewrite_wait_idle_frames(
    line: &mut String,
    line_no: usize,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    rewrite_wait_single_frame(
        line,
        line_no,
        "wait_idle_frames",
        "wait_process_frame",
        rewritten,
        manual_followups,
    );
}

fn rewrite_wait_single_frame(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, old_name, cursor) {
        let parsed = split_top_level_args(&args);
        if parsed.len() == 1 && is_literal_one(parsed[0].as_str()) {
            line.replace_range(start..end, &format!("{new_name}()"));
            rewritten.push(GutMigrationAction {
                line: line_no,
                pattern: format!("{old_name}(1)"),
                replacement: format!("{new_name}()"),
            });
            cursor = start + new_name.len();
        } else {
            manual_followups.push(GutMigrationIssue {
                line: line_no,
                pattern: format!("{old_name}(...)"),
                message: format!("{old_name} only auto-rewrites when waiting for exactly one frame; larger counts need manual expansion."),
            });
            cursor = end;
        }
    }
}

fn rewrite_constructor_chain(
    line: &mut String,
    line_no: usize,
    old_name: &str,
    new_name: &str,
    rewritten: &mut Vec<GutMigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((call_start, call_end, args)) = find_named_call(line, old_name, cursor) {
        let suffix = &line[call_end..];
        let Some(new_end) = parse_dot_new_suffix(suffix).map(|offset| call_end + offset) else {
            cursor = call_end;
            continue;
        };
        line.replace_range(call_start..new_end, &format!("{new_name}({args})"));
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: format!("{old_name}(...).new()"),
            replacement: format!("{new_name}(...)"),
        });
        cursor = call_start + new_name.len();
    }
}

fn rewrite_stub_to_return(
    line: &mut String,
    line_no: usize,
    rewritten: &mut Vec<GutMigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((call_start, call_end, args)) = find_named_call(line, "stub", cursor) {
        let suffix = &line[call_end..];
        let Some((suffix_end, value)) = parse_stub_return_suffix(suffix) else {
            cursor = call_end;
            continue;
        };
        let stub_args = split_top_level_args(&args);
        if stub_args.len() != 2 {
            cursor = call_end;
            continue;
        }
        line.replace_range(
            call_start..(call_end + suffix_end),
            &format!("stub({}, {}, {})", stub_args[0], stub_args[1], value.trim()),
        );
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: "stub(...).to_return(...)".to_string(),
            replacement: "stub(..., value)".to_string(),
        });
        cursor = call_start + 4;
    }
}

/// GUT's `wait_until(callable, max_time, [time_between | msg], [msg])` takes
/// seconds; gdtest's `wait_until(predicate, timeout_ms)` takes milliseconds. The
/// polling interval and the message do not change the outcome, so they go.
fn rewrite_wait_predicate(
    line: &mut String,
    line_no: usize,
    name: &str,
    rewritten: &mut Vec<GutMigrationAction>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, name, cursor) {
        let parsed = split_top_level_args(&args);
        if parsed.len() < 2 {
            cursor = end;
            continue;
        }
        let replacement = format!(
            "{name}({}, ({}) * 1000.0)",
            parsed[0].trim(),
            parsed[1].trim()
        );
        line.replace_range(start..end, &replacement);
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: format!("{name}(callable, seconds, ...)"),
            replacement: format!("{name}(callable, milliseconds)"),
        });
        cursor = start + replacement.len();
    }
}

/// GUT runs `func test_x(p = use_parameters(cases)):` once per entry of `cases`,
/// `p` being that entry. gdtest runs `test_x(args...)` once per case returned by
/// a companion `get_test_x_cases()`, so declare that companion (each entry
/// wrapped as the single argument) and drop the default. The companion goes on
/// the same output line, so later line numbers do not move.
fn rewrite_use_parameters(
    line: &mut String,
    line_no: usize,
    indent_unit: &str,
    rewritten: &mut Vec<GutMigrationAction>,
) -> bool {
    let header = Regex::new(r"^(\s*)func\s+(test\w*)\s*\(\s*(\w+)\s*(?::\s*\w+\s*)?=\s*")
        .expect("valid regex");
    let Some(caps) = header.captures(line) else {
        return false;
    };
    let (indent, name, param) = (
        caps[1].to_string(),
        caps[2].to_string(),
        caps[3].to_string(),
    );
    let rest_start = caps.get(0).map_or(0, |m| m.end());
    let Some((call_start, call_end, args)) = find_named_call(line, "use_parameters", rest_start)
    else {
        return false;
    };
    let tail = &line[call_end..];
    let tail_re = Regex::new(r"^\s*\)\s*(->\s*\w+\s*)?:\s*$").expect("valid regex");
    if call_start != rest_start || !tail_re.is_match(tail) {
        return false;
    }
    let ret = tail_re
        .captures(tail)
        .and_then(|c| c.get(1))
        .map_or(String::new(), |m| format!(" {}", m.as_str().trim()));
    *line = format!(
        "{indent}func get_{name}_cases() -> Array:\n\
         {indent}{indent_unit}return ({}).map(func(entry): return [entry])\n\n\
         {indent}func {name}({param}){ret}:",
        args.trim()
    );
    rewritten.push(GutMigrationAction {
        line: line_no,
        pattern: "func test_x(p = use_parameters(cases))".to_string(),
        replacement: "func get_test_x_cases() + func test_x(p)".to_string(),
    });
    true
}

fn rewrite_yield_to(
    line: &mut String,
    line_no: usize,
    rewritten: &mut Vec<GutMigrationAction>,
    manual_followups: &mut Vec<GutMigrationIssue>,
) {
    let mut cursor = 0usize;
    while let Some((start, end, args)) = find_named_call(line, "yield_to", cursor) {
        let parsed = split_top_level_args(&args);
        if parsed.len() != 3
            || !looks_like_signal_object_form(&parsed[0])
            || !looks_like_string_literal(&parsed[1])
        {
            manual_followups.push(GutMigrationIssue {
                line: line_no,
                pattern: "yield_to(...)".to_string(),
                message: "yield_to() only auto-rewrites for `(object, \"signal\", timeout_seconds)` calls without a message.".to_string(),
            });
            cursor = end;
            continue;
        }
        let timeout_expr = format!("int(ceil(({}) * 1000.0))", parsed[2].trim());
        line.replace_range(
            start..end,
            &format!(
                "assert_signal({}, {}, {})",
                parsed[0], parsed[1], timeout_expr
            ),
        );
        rewritten.push(GutMigrationAction {
            line: line_no,
            pattern: "yield_to(obj, \"signal\", timeout_seconds)".to_string(),
            replacement: "assert_signal(obj, \"signal\", timeout_ms)".to_string(),
        });
        cursor = start + "assert_signal".len();
    }
}

fn find_named_call(line: &str, name: &str, from: usize) -> Option<(usize, usize, String)> {
    let needle = format!("{name}(");
    let mut search = from;
    while let Some(found) = line[search..].find(&needle) {
        let start = search + found;
        if start > 0 {
            let prev = line[..start].chars().next_back().unwrap_or(' ');
            if prev.is_ascii_alphanumeric() || prev == '_' || prev == '.' {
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

fn parse_dot_new_suffix(suffix: &str) -> Option<usize> {
    let re = Regex::new(r"^\s*\.new\(\s*\)").ok()?;
    re.find(suffix).map(|m| m.end())
}

fn parse_stub_return_suffix(suffix: &str) -> Option<(usize, String)> {
    let re = Regex::new(r"^\s*\.to_return(?:_const)?\(").ok()?;
    let m = re.find(suffix)?;
    let open_idx = m.end() - 1;
    let close_idx = find_matching_paren(suffix, open_idx)?;
    Some((close_idx + 1, suffix[(open_idx + 1)..close_idx].to_string()))
}

fn looks_like_signal_object_form(arg: &str) -> bool {
    let trimmed = arg.trim();
    !trimmed.is_empty() && !trimmed.contains('.') && !trimmed.starts_with("Signal(")
}

fn looks_like_string_literal(arg: &str) -> bool {
    let trimmed = arg.trim();
    (trimmed.starts_with('"') && trimmed.ends_with('"'))
        || (trimmed.starts_with('\'') && trimmed.ends_with('\''))
}

fn is_literal_one(arg: &str) -> bool {
    matches!(arg.trim(), "1" | "1.0")
}

fn dedup_issues(issues: &mut Vec<GutMigrationIssue>) {
    issues.sort_by(|a, b| a.line.cmp(&b.line).then_with(|| a.pattern.cmp(&b.pattern)));
    issues.dedup_by(|a, b| a.line == b.line && a.pattern == b.pattern && a.message == b.message);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_gut_memory_and_wait_helpers() {
        let src = br#"extends GutTest

func test_helpers():
    var a = autofree(Node.new())
    var b = autoqfree(Node2D.new())
    var c = add_child_autoqfree(Node.new())
    var d = add_child_autoqfree(Node.new(), true)
    await wait_seconds(0.5, "settle")
    pass_test("nothing to check")
    if a == null:
        fail_test("no node")
    await wait_for_signal(a.ready, 1.0)
    await wait_until(func(): return a.ok, 1.5, "ready")
    await wait_while(is_busy, 2, 0.1, "idle")
"#;
        let out = migrate_gut_source(src, "res://test/test_helpers.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("var a = autoref(Node.new())"));
        assert!(text.contains("fail(\"no node\")"));
        assert!(text.contains("var b = autoref(Node2D.new())"));
        assert!(text.contains("var c = add_child_autofree(Node.new())"));
        assert!(text.contains("var d = add_child_autoqfree(Node.new(), true)"));
        assert!(text.contains("await wait_physics_seconds(0.5)"));
        assert!(text.contains("\n    pass\n"));
        let manual: Vec<_> = out
            .manual_followups
            .iter()
            .map(|i| i.pattern.as_str())
            .collect();
        assert!(manual.contains(&"add_child_autoqfree(...)"));
        // GdTest has wait_for_signal() with GUT's behaviour.
        assert!(text.contains("await wait_for_signal(a.ready, 1.0)"));
        assert!(text.contains("await wait_until(func(): return a.ok, (1.5) * 1000.0)"));
        assert!(text.contains("await wait_while(is_busy, (2) * 1000.0)"));
        assert!(!manual.contains(&"wait_for_signal(...)"));
    }

    #[test]
    fn flags_pass_test_inside_an_expression() {
        let src = b"extends GutTest\n\nfunc test_x():\n    if ok: pass_test(\"done\")\n";
        let out = migrate_gut_source(src, "res://test/test_x.gd");
        assert!(
            out.manual_followups
                .iter()
                .any(|i| i.pattern == "pass_test(...)")
        );
    }

    #[test]
    fn handles_one_line_class_name_and_extends() {
        let src = b"class_name PlayerTest extends GutTest\n\nfunc test_x():\n\tpass\n";
        assert!(is_gut_test_source(src));
        let out = migrate_gut_source(src, "res://test/test_player.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.starts_with("extends GdTest\n"));
        assert!(!text.contains("class_name"));
    }

    #[test]
    fn rewrites_basic_gut_extends_and_waits() {
        let src = br#"extends GutTest

func test_waits():
    await wait_frames(2)
    await yield_for(0.5)
"#;
        let out = migrate_gut_source(src, "res://test/test_waits.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("extends GdTest"));
        assert!(text.contains("wait_physics_frames(2)"));
        assert!(text.contains("wait_physics_seconds(0.5)"));
        assert_eq!(out.status, GutMigrationStatus::CandidateForExecution);
    }

    #[test]
    fn renames_inner_test_classes_to_describe_classes() {
        let src = br#"extends GutTest

class Helper:
    var TestLike = 1

class TestMovement:
    extends GutTest
    func test_moves():
        assert_true(true)

class TestJump extends TestMovement:
    func test_jumps():
        var other = TestMovement.new()
        assert_not_null(other.Helper)
"#;
        let out = migrate_gut_source(src, "res://test/test_inner.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("class describe_TestMovement:"));
        assert!(text.contains("class describe_TestJump extends describe_TestMovement:"));
        assert!(text.contains("var other = describe_TestMovement.new()"));
        assert!(text.contains("class Helper:"));
        assert!(text.contains("var TestLike = 1"));
        assert!(text.contains("    extends GdTest"));
        assert_eq!(out.status, GutMigrationStatus::CandidateForExecution);
    }

    #[test]
    fn keeps_signal_assertions_and_rewrites_doubles() {
        let src = br#"extends GutTest

func test_signal_and_mock():
    var m = double(HealthComponent).new()
    stub(m, "get_hp").to_return(42)
    watch_signals(m)
    assert_signal_emitted(m, "done")
    assert_signal_emit_count(m, "done", 2)
    assert_signal_emitted_with_parameters(m, "done", [42])
    assert_signal_emitted(m.done)
"#;
        let out = migrate_gut_source(src, "res://test/test_signal.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("var m = mock(HealthComponent)"));
        assert!(text.contains("stub(m, \"get_hp\", 42)"));
        // GdTest checks recorded emissions as GUT does: the calls stay.
        assert!(text.contains("    watch_signals(m)\n    assert_signal_emitted(m, \"done\")\n"));
        assert!(text.contains("assert_signal_emitted_with_parameters(m, \"done\", [42])"));
        assert!(text.contains("assert_signal_emitted(m.done)"));
        assert_eq!(out.status, GutMigrationStatus::CandidateForExecution);
    }

    #[test]
    fn rewrites_use_parameters_into_a_cases_function() {
        let src = b"extends GutTest\n\nvar cases = [[1, 2], [3, 4]]\n\nfunc test_add(p = use_parameters(cases)):\n\tassert_eq(p[0] + 1, p[1])\n\nclass TestInner:\n\textends GutTest\n\tfunc test_named(p = use_parameters(ParameterFactory.named_parameters(['a'], [1, 2]))) -> void:\n\t\tassert_true(p.a > 0)\n";
        let out = migrate_gut_source(src, "res://test/test_params.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains(
            "func get_test_add_cases() -> Array:\n\treturn (cases).map(func(entry): return [entry])\n\nfunc test_add(p):\n"
        ));
        assert!(text.contains("\tfunc get_test_named_cases() -> Array:\n\t\treturn (ParameterFactory.named_parameters(['a'], [1, 2])).map("));
        assert!(text.contains("\tfunc test_named(p) -> void:\n"));
        assert_eq!(out.status, GutMigrationStatus::CandidateForExecution);
        // Line numbers of later lines are unchanged in the report.
        assert!(out.rewritten.iter().any(|a| a.line == 5));
    }

    #[test]
    fn flags_unsupported_patterns() {
        let src = br#"extends GutTest

func should_skip_script():
    return true

func test_unsupported():
    watch_signals(self)
    use_parameters([1, 2, 3])
    assert_signal_emitted(self.done)
    await wait_process_frames(2)
"#;
        let out = migrate_gut_source(src, "res://test/test_blocked.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.starts_with("# gdtest migrate gut: manual follow-up required"));
        assert_eq!(out.status, GutMigrationStatus::RewriteIncomplete);
        assert!(
            out.blocked
                .iter()
                .any(|i| i.pattern == "should_skip_script()")
        );
        assert!(
            out.blocked
                .iter()
                .any(|i| i.pattern == "use_parameters(...)")
        );
        assert!(
            out.manual_followups
                .iter()
                .any(|i| i.pattern == "wait_process_frames(...)")
        );
    }

    #[test]
    fn keeps_error_tracking_assertions() {
        let src = br#"extends GutTest

func test_errors():
    divide("one", 44)
    assert_engine_error("invalid operands")
    assert_engine_error_count(0)
    push_error("boom")
    assert_push_error("boom")
    assert_push_error_count(1)
    assert_push_warning_count(0)
    for e in get_errors():
        e.handled = true
    print_tracked_errors()
"#;
        let out = migrate_gut_source(src, "res://test/test_errors.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert_eq!(
            out.status,
            GutMigrationStatus::CandidateForExecution,
            "{text}"
        );
        assert!(text.contains("    assert_engine_error(\"invalid operands\")\n"));
        assert!(text.contains("    assert_push_error_count(1)\n"));
        assert!(text.contains("    for e in get_errors():\n"));
    }

    #[test]
    fn rewrites_single_frame_wait_process_variants() {
        let src = br#"extends GutTest

func test_one_frame():
    await wait_process_frames(1)
    await wait_idle_frames(1)
"#;
        let out = migrate_gut_source(src, "res://test/test_process_frame.gd");
        let text = String::from_utf8(out.source).unwrap();
        assert!(text.contains("await wait_process_frame()"));
        assert_eq!(text.matches("wait_process_frame()").count(), 2);
    }
}
