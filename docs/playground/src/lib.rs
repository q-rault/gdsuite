//! The docs' playground: one script checked, linted and formatted in the
//! browser. The page passes the script's text, and reads back JSON:
//!
//! ```json
//! {"errors": [{"line": 4, "column": 18, "message": "..."}],
//!  "inferred": [{"line": 4, "column": 6, "name": "speed", "type": "float"}],
//!  "lint": [...], "lint_error": null,
//!  "formatted": "...", "format_error": null}
//! ```
//!
//! No wasm-bindgen: the page writes the text into memory from [`alloc`],
//! calls [`run`], and reads [`result_len`] bytes at the pointer it returns.

use gdanalyzer::{inferred, project::Project};
use serde_json::{Value, json};

/// The script's text and what it gives, as JSON.
pub fn check(source: &str) -> Value {
    let path = "res://script.gd";
    let mut project = Project::new();
    project.add_script(path, source);
    let (script, parsed) = project.analyze_source(source, path);
    // As Godot's loader: the first syntax error, or every error of the
    // analysis, one per line.
    let errors = if parsed {
        &script.errors[..]
    } else {
        &script.errors[..script.errors.len().min(1)]
    };
    let mut lines = std::collections::HashSet::new();
    let errors: Vec<Value> = errors
        .iter()
        .filter(|e| lines.insert(e.start_line))
        .map(|e| json!({"line": e.start_line, "column": e.start_column, "message": e.message}))
        .collect();
    let inferred: Vec<Value> = inferred::declarations(Some(&project), &script)
        .into_iter()
        .filter_map(|d| {
            Some(json!({
                "line": d.line, "column": d.column, "name": d.name, "type": d.annotation?,
            }))
        })
        .collect();
    let (lint, lint_error) = match gdtidy::embed::lint_json(source, "") {
        Ok(found) => (serde_json::from_str(&found).unwrap_or(Value::Null), Value::Null),
        Err(error) => (json!([]), Value::String(error)),
    };
    let (formatted, format_error) = match gdtidy::embed::format(source, "") {
        Ok(text) => (Value::String(text), Value::Null),
        Err(error) => (Value::Null, Value::String(error)),
    };
    json!({
        "errors": errors, "inferred": inferred,
        "lint": lint, "lint_error": lint_error,
        "formatted": formatted, "format_error": format_error,
    })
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
    let source = String::from_utf8_lossy(&bytes);
    let result = check(&source).to_string().into_bytes();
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
    #[test]
    fn checks_lints_and_formats() {
        let result = super::check(
            "extends Node\n\n\nfunc _ready() -> void:\n\tvar speed = 4.0\n\tvar bad: int = \"fast\"\n\tprint(speed,bad)\n",
        );
        assert_eq!(result["errors"][0]["line"], 6, "{result}");
        assert_eq!(result["inferred"][0]["type"], "float");
        assert!(result["formatted"].as_str().unwrap().contains("print(speed, bad)"));
    }
}
