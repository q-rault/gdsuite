//! The docs' playground: one script checked, linted and formatted in the
//! browser. The page passes JSON:
//!
//! ```json
//! {"source": "extends Node ...", "godot": "4.7", "levels": {"UNUSED_VARIABLE": 2},
//!  "settings": "[lint]\nenable = [\"comment-space\"]"}
//! ```
//!
//! (`levels`: 0 ignore, 1 warn, 2 error, for the warnings the page sets;
//! the others keep Godot's default; `settings`: the `[lint]` and `[fmt]`
//! sections of a `gdsuite.toml`), and reads back JSON (`fixed`: the script
//! after `gdsuite lint --fix`, `null` when nothing can be fixed):
//!
//! ```json
//! {"errors": [{"line": 4, "column": 18, "message": "..."}],
//!  "warnings": [{"line": 5, "column": 6, "code": "unused-variable", "message": "..."}],
//!  "inferred": [{"line": 4, "column": 6, "name": "speed", "type": "float"}],
//!  "lint": [...], "lint_error": null, "fixed": null,
//!  "formatted": "...", "format_error": null}
//! ```
//!
//! `{"list_warnings": true}` gives instead every warning Godot has, with
//! its default level: `{"warnings": [{"code": "UNUSED_VARIABLE", "level": 1}]}`.
//!
//! No wasm-bindgen: the page writes the text into memory from [`alloc`],
//! calls [`run`], and reads [`result_len`] bytes at the pointer it returns.

use gdanalyzer::engine::GodotVersion;
use gdanalyzer::warning::{self, Level};
use gdanalyzer::{inferred, project::Project};
use serde_json::{Value, json};

#[cfg(not(target_arch = "wasm32"))]
pub mod examples;

fn level_number(level: Level) -> u8 {
    match level {
        Level::Ignore => 0,
        Level::Warn => 1,
        Level::Error => 2,
    }
}

/// Every warning, with its default level.
pub fn warning_list() -> Value {
    let list: Vec<Value> = warning::CODES
        .iter()
        .map(|code| json!({"code": code, "level": level_number(warning::default_level(code))}))
        .collect();
    json!({ "warnings": list })
}

/// The `project.godot` that sets these warning levels.
fn project_godot(levels: &serde_json::Map<String, Value>) -> String {
    let mut text = String::from("[debug]\n");
    for (code, level) in levels {
        if warning::is_code(code)
            && let Some(level) = level.as_u64()
        {
            text += &format!("gdscript/warnings/{}={level}\n", code.to_lowercase());
        }
    }
    text
}

/// What a script gives, as JSON. `levels` are the warnings', `settings` the
/// text of a `gdsuite.toml`.
pub fn check(
    source: &str,
    version: GodotVersion,
    levels: &warning::Settings,
    settings: &str,
) -> Value {
    let path = "res://script.gd";
    let mut project = Project::new();
    project.set_godot_version(version);
    project.add_script(path, source);
    let (mut script, parsed) = project.analyze_source(source, path);
    if parsed {
        script.apply_warning_settings(levels);
    } else {
        script.warnings.clear();
    }
    // As Godot's loader: the first syntax error, or every error of the
    // analysis (warnings set to "error" included), one per line.
    let errors = if parsed {
        &script.errors[..]
    } else {
        &script.errors[..script.errors.len().min(1)]
    };
    let mut lines = std::collections::HashSet::new();
    let mut errors: Vec<_> = errors
        .iter()
        .filter(|e| lines.insert(e.start_line))
        .collect();
    errors.sort_by_key(|e| (e.start_line, e.start_column));
    let errors: Vec<Value> = errors
        .into_iter()
        .map(|e| json!({"line": e.start_line, "column": e.start_column, "message": e.message}))
        .collect();
    let mut warnings: Vec<_> = script.warnings.iter().collect();
    warnings.sort_by_key(|w| (w.start_line, w.start_column));
    let warnings: Vec<Value> = warnings
        .into_iter()
        .map(|w| {
            json!({
                "line": w.start_line, "column": w.start_column,
                "code": w.code.to_lowercase().replace('_', "-"),
                "message": warning::message(w.code, &w.symbols),
            })
        })
        .collect();
    let inferred: Vec<Value> = inferred::declarations(Some(&project), &script)
        .into_iter()
        .filter_map(|d| {
            Some(json!({
                "line": d.line, "column": d.column, "name": d.name, "type": d.annotation?,
            }))
        })
        .collect();
    let (lint, lint_error) = match gdtidy::embed::lint_json(source, settings) {
        Ok(found) => (
            serde_json::from_str(&found).unwrap_or(Value::Null),
            Value::Null,
        ),
        Err(error) => (json!([]), Value::String(error)),
    };
    let fixed = gdtidy::embed::fix(source, settings).unwrap_or(None);
    let (formatted, format_error) = match gdtidy::embed::format(source, settings) {
        Ok(text) => (Value::String(text), Value::Null),
        Err(error) => (Value::Null, Value::String(error)),
    };
    json!({
        "errors": errors, "warnings": warnings, "inferred": inferred,
        "lint": lint, "lint_error": lint_error, "fixed": fixed,
        "formatted": formatted, "format_error": format_error,
    })
}

/// [`check`] or [`warning_list`], for the page's JSON request.
pub fn handle(request: &str) -> Value {
    let request: Value = serde_json::from_str(request).unwrap_or(Value::Null);
    if request["list_warnings"].as_bool() == Some(true) {
        return warning_list();
    }
    let source = request["source"].as_str().unwrap_or("");
    let version = match request["godot"].as_str() {
        Some("4.6") => GodotVersion::V4_6,
        Some("4.7") => GodotVersion::V4_7,
        _ => GodotVersion::V4_8,
    };
    let levels = request["levels"].as_object().cloned().unwrap_or_default();
    let levels = warning::Settings::parse(&project_godot(&levels));
    let settings = request["settings"].as_str().unwrap_or("");
    check(source, version, &levels, settings)
}

static mut RESULT: Vec<u8> = Vec::new();

/// Memory for `len` bytes of input, to pass to [`run`].
#[unsafe(no_mangle)]
pub extern "C" fn alloc(len: usize) -> *mut u8 {
    let mut buffer = Vec::<u8>::with_capacity(len);
    let pointer = buffer.as_mut_ptr();
    std::mem::forget(buffer);
    pointer
}

/// Checks the UTF-8 text at `pointer` (from [`alloc`], freed here) and
/// returns where its JSON result is; [`result_len`] tells its length.
///
/// # Safety
/// `pointer` must come from `alloc(len)`, holding `len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn run(pointer: *mut u8, len: usize) -> *const u8 {
    let bytes = unsafe { Vec::from_raw_parts(pointer, len, len) };
    let request = String::from_utf8_lossy(&bytes);
    let result = handle(&request).to_string().into_bytes();
    // One page, one thread: the last result is kept until the next run.
    #[allow(static_mut_refs)]
    unsafe {
        RESULT = result;
        RESULT.as_ptr()
    }
}

/// The length of the last result of [`run`].
#[unsafe(no_mangle)]
pub extern "C" fn result_len() -> usize {
    #[allow(static_mut_refs)]
    unsafe {
        RESULT.len()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    fn run(request: serde_json::Value) -> serde_json::Value {
        super::handle(&request.to_string())
    }

    #[test]
    fn checks_lints_and_formats() {
        let result = run(json!({"source":
            "extends Node\n\n\nfunc _ready() -> void:\n\tvar speed = 4.0\n\tvar bad: int = \"fast\"\n\tprint(speed,bad)\n"}));
        assert_eq!(result["errors"][0]["line"], 6, "{result}");
        assert_eq!(result["inferred"][0]["type"], "float");
        assert!(
            result["formatted"]
                .as_str()
                .unwrap()
                .contains("print(speed, bad)")
        );
    }

    #[test]
    fn lints_and_fixes_with_the_settings() {
        let source = "#Says hello.\nfunc hello() -> void:\n\tpass\n";
        assert_eq!(run(json!({"source": source}))["lint"], json!([]));
        let settings = "[lint]\nenable = [\"comment-space\"]";
        let result = run(json!({"source": source, "settings": settings}));
        assert_eq!(result["lint"][0]["rule"], "comment-space", "{result}");
        assert!(result["fixed"].as_str().unwrap().starts_with("# Says"));
        let result = run(json!({"source": source, "settings": "[lint]\nnope = 1"}));
        assert!(result["lint_error"].is_string(), "{result}");
    }

    #[test]
    fn every_example_shows_its_problem_and_solves_it() {
        if let Err(failures) = super::examples::all() {
            panic!("{}", failures.join("\n"));
        }
    }

    #[test]
    fn warnings_follow_the_levels() {
        let source = "extends Node\n\n\nfunc _ready() -> void:\n\tvar unused := 1\n";
        let result = run(json!({"source": source}));
        assert_eq!(result["warnings"][0]["code"], "unused-variable", "{result}");
        assert_eq!(result["errors"], json!([]));
        let result = run(json!({"source": source, "levels": {"UNUSED_VARIABLE": 2}}));
        assert!(
            result["errors"][0]["message"]
                .as_str()
                .unwrap()
                .ends_with("(Warning treated as error.)"),
            "{result}"
        );
        let result = run(json!({"source": source, "levels": {"UNUSED_VARIABLE": 0}}));
        assert_eq!(result["warnings"], json!([]));
    }

    #[test]
    fn the_engine_api_is_the_chosen_versions() {
        let source = "extends Node\n\n\nfunc _ready() -> void:\n\tprint(AreaLight3D)\n";
        assert_eq!(
            run(json!({"source": source, "godot": "4.7"}))["errors"],
            json!([])
        );
        let result = run(json!({"source": source, "godot": "4.6"}));
        assert!(
            result["errors"][0]["message"]
                .as_str()
                .unwrap()
                .contains("AreaLight3D"),
            "{result}"
        );
    }

    #[test]
    fn lists_the_warnings_with_their_default_levels() {
        let list = run(json!({"list_warnings": true}));
        let unused = list["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["code"] == "UNUSED_VARIABLE")
            .unwrap();
        assert_eq!(unused["level"], 1);
    }
}
