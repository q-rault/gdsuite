//! What a migrated file still takes from GUT or gdUnit4 after the rewrites.
//!
//! The migrators rewrite the calls they know. Anything else the original
//! framework provides, and gdtest does not, would make the migrated file fail to
//! load (`Function "x()" not found in base self`, `Identifier "X" not declared`)
//! or fail at run time. This finds those uses in the migrated lines, so the
//! migrator can flag them instead of reporting a clean migration.
//!
//! The lists come from GUT 9.7.1's `GutTest` and gdUnit4 6.2.3's
//! `GdUnitTestSuite`, minus what `GdTest` and `GdTestCompatGdUnit` provide.

use std::collections::HashSet;

use regex::Regex;

/// `GutTest` functions that `GdTest` does not have and that the GUT migrator
/// does not rewrite. (The ones it rewrites never reach the migrated lines.)
pub const GUT_ONLY_CALLS: &[&str] = &[
    "assert_accessors",
    "assert_almost_ne",
    "assert_called_count",
    "assert_connected",
    "assert_eq_deep",
    "assert_eq_shallow",
    "assert_file_does_not_exist",
    "assert_file_empty",
    "assert_file_exists",
    "assert_file_not_empty",
    "assert_freed",
    "assert_has_method",
    "assert_ne_deep",
    "assert_ne_shallow",
    "assert_not_between",
    "assert_not_connected",
    "assert_not_freed",
    "assert_not_same",
    "assert_not_typeof",
    "assert_property_with_backing_variable",
    "assert_same",
    "assert_set_property",
    "assert_setget",
    "assert_typeof",
    "clear_signal_watcher",
    "compare_deep",
    "compare_shallow",
    "did_wait_timeout",
    "double_inner",
    "double_scene",
    "double_script",
    "get_assert_count",
    "get_call_count",
    "get_call_parameters",
    "get_double_strategy",
    "get_elapsed_idle_frames",
    "get_elapsed_msec",
    "get_elapsed_physics_frames",
    "get_elapsed_process_frames",
    "get_elapsed_sec",
    "get_elapsed_usec",
    "get_fail_count",
    "get_logger",
    "get_pass_count",
    "get_pending_count",
    "get_summary",
    "get_summary_text",
    "ignore_method_when_doubling",
    "is_failing",
    "is_passing",
    "pause_before_teardown",
    "register_inner_classes",
    "replace_node",
    "reset_start_times",
    "run_x_times",
    "set_double_strategy",
    "set_logger",
    "simulate",
    "skip_if_godot_version_lt",
    "skip_if_godot_version_ne",
];

/// `GutTest` members and GUT global classes that gdtest does not provide.
pub const GUT_ONLY_NAMES: &[&str] = &[
    "CompareResult",
    "DOUBLE_STRATEGY",
    "GutConstants",
    "GutErrorTracker",
    "GutHookScript",
    "GutInputFactory",
    "GutInputSender",
    "GutMain",
    "GutStringUtils",
    "GutTrackedError",
    "GutUtils",
    "InputFactory",
    "InputSender",
];

/// `GdUnitTestSuite` functions that `GdTestCompatGdUnit` does not have.
/// `tuple()` is left out: the gdUnit4 migrator already blocks it.
pub const GDUNIT4_ONLY_CALLS: &[&str] = &[
    "ResourcePath",
    "assert_func",
    "assert_not_yet_implemented",
    "assert_result",
    "clean_temp_dir",
    "collect_orphan_node_details",
    "discard_error_interupted_by_timeout",
    "error_as_string",
    "extr",
    "is_failure",
    "reset",
    "resource_as_array",
    "resource_as_string",
    "resource_as_var",
    "restore_project_settings",
    "save_project_settings",
    "set_active_test_case",
    "snapshot_project_settings",
    "verify_no_more_interactions",
];

/// gdUnit4 global classes without the `GdUnit` prefix that tests use.
/// Every `GdUnit*` identifier counts too (see [`find_framework_uses`]).
pub const GDUNIT4_ONLY_NAMES: &[&str] = &[
    "Fuzzers",
    "GdArrayTools",
    "GdAssertMessages",
    "GdAssertReports",
    "GdDiffTool",
    "GdObjects",
];

/// One use of something the original framework provides and gdtest does not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameworkUse {
    /// 1-based line in the migrated lines.
    pub line: usize,
    /// `name()` for a call, `Name` for an identifier.
    pub what: String,
}

/// Uses, in the migrated `lines`, of a call in `calls` or an identifier in
/// `names` (or, with `prefix`, any identifier that starts with it). Comments,
/// string literals, method calls on another object (`x.name()`), and functions
/// the file defines itself are not uses. One entry per line and name.
pub fn find_framework_uses(
    lines: &[String],
    calls: &[&str],
    names: &[&str],
    prefix: Option<&str>,
) -> Vec<FrameworkUse> {
    // Functions and classes the file declares itself (`func x`, `class X`, `class_name X`).
    let defined_re =
        Regex::new(r"^\s*(?:static\s+)?(?:func|class|class_name)\s+(\w+)").expect("valid regex");
    let defined: HashSet<String> = lines
        .iter()
        .filter_map(|line| defined_re.captures(line).map(|c| c[1].to_string()))
        .collect();
    let call_re = Regex::new(r"(^|[^\w.])(\w+)\s*\(").expect("valid regex");
    let ident_re = Regex::new(r"(^|[^\w.$%@])([A-Za-z_]\w*)").expect("valid regex");
    let mut out = Vec::new();
    for (idx, raw) in lines.iter().enumerate() {
        let code = strip_comment_and_strings(raw);
        if code.trim().is_empty() {
            continue;
        }
        let mut seen = HashSet::new();
        for caps in call_re.captures_iter(&code) {
            let name = &caps[2];
            let start = caps.get(2).map_or(0, |m| m.start());
            if calls.contains(&name)
                && !defined.contains(name)
                && !code[..start].trim_end().ends_with("func")
                && seen.insert(format!("{name}()"))
            {
                out.push(FrameworkUse {
                    line: idx + 1,
                    what: format!("{name}()"),
                });
            }
        }
        for caps in ident_re.captures_iter(&code) {
            let name = &caps[2];
            let listed = names.contains(&name)
                || prefix.is_some_and(|p| name.starts_with(p) && name.len() > p.len());
            if listed && !defined.contains(name) && seen.insert(name.to_string()) {
                out.push(FrameworkUse {
                    line: idx + 1,
                    what: name.to_string(),
                });
            }
        }
    }
    out
}

/// Inner classes the GUT migrator renamed to `describe_*` (so gdtest runs them)
/// whose base is neither `GdTest` nor another class of the file: a GUT helper such as `GutInternalTester`, or the
/// project's own base test class. Their tests run against that base, which the
/// migration did not touch, so they cannot behave as before.
pub fn foreign_test_class_bases(lines: &[String]) -> Vec<FrameworkUse> {
    let class_re =
        Regex::new(r"^class\s+(describe_\w+)\s*(?:extends\s+(\S+?))?\s*:").expect("valid regex");
    let extends_re = Regex::new(r"^\s+extends\s+(\S+)").expect("valid regex");
    let local_re = Regex::new(r"^class\s+(\w+)").expect("valid regex");
    let local: HashSet<String> = lines
        .iter()
        .filter_map(|line| local_re.captures(line).map(|c| c[1].to_string()))
        .collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < lines.len() {
        let Some(caps) = class_re.captures(&lines[i]) else {
            i += 1;
            continue;
        };
        let line = i + 1;
        let mut base = caps.get(2).map(|m| m.as_str().to_string());
        if base.is_none() {
            // `extends` on the first non-blank line of the body.
            if let Some(next) = lines[i + 1..].iter().find(|l| !l.trim().is_empty()) {
                base = extends_re.captures(next).map(|c| c[1].to_string());
            }
        }
        let base = base.unwrap_or_default();
        let base = base.trim_matches(|c| c == '"' || c == '\'');
        // Another class of this file is checked on its own declaration.
        if base != "GdTest" && !base.is_empty() && !local.contains(base) {
            out.push(FrameworkUse {
                line,
                what: base.to_string(),
            });
        }
        i += 1;
    }
    out
}

/// The code part of a GDScript line: no `#` comment, string literals blanked.
fn strip_comment_and_strings(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut quote: Option<char> = None;
    let mut escaped = false;
    for c in line.chars() {
        match quote {
            Some(q) => {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    quote = None;
                    out.push(c);
                    continue;
                }
                out.push(' ');
            }
            None => {
                if c == '#' {
                    break;
                }
                if c == '"' || c == '\'' {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(src: &str) -> Vec<String> {
        src.lines().map(str::to_string).collect()
    }

    #[test]
    fn finds_framework_calls_and_names() {
        let src = lines(
            "extends GdTest\n\
             func test_a():\n\
             \tassert_typeof(1, TYPE_INT) # assert_same(a, b)\n\
             \tvar s = InputSender.new(Input)\n\
             \tother.assert_same(1, 1)\n\
             \tprint(\"assert_same(1, 1)\")\n\
             \tvar runner: GdUnitSceneRunner = null\n",
        );
        let uses = find_framework_uses(&src, GUT_ONLY_CALLS, GUT_ONLY_NAMES, Some("GdUnit"));
        let found: Vec<_> = uses.iter().map(|u| (u.line, u.what.as_str())).collect();
        assert_eq!(
            found,
            vec![
                (3, "assert_typeof()"),
                (4, "InputSender"),
                (7, "GdUnitSceneRunner")
            ]
        );
    }

    #[test]
    fn functions_the_file_defines_are_not_framework_uses() {
        let src = lines(
            "extends GdTest\n\
             func simulate(n):\n\
             \tpass\n\
             func test_a():\n\
             \tsimulate(3)\n",
        );
        assert!(find_framework_uses(&src, GUT_ONLY_CALLS, GUT_ONLY_NAMES, None).is_empty());
    }

    #[test]
    fn finds_test_classes_with_another_base() {
        let src = lines(
            "extends GdTest\n\
             class describe_A:\n\
             \textends GutInternalTester\n\
             class describe_B extends GdTest:\n\
             \tpass\n\
             class describe_C:\n\
             \n\
             \textends \"res://test/base.gd\"\n\
             class Helper:\n\
             \textends Node\n",
        );
        let found: Vec<_> = foreign_test_class_bases(&src)
            .into_iter()
            .map(|u| (u.line, u.what))
            .collect();
        assert_eq!(
            found,
            vec![
                (2, "GutInternalTester".to_string()),
                (6, "res://test/base.gd".to_string())
            ]
        );
    }
}
