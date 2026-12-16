//! The docs' examples: for each lint rule, Godot warning and common script
//! error, a script that has the problem and one that solves it, from
//! `examples/*.gd.txt`. [`all`] checks each against the tools themselves.

use crate::check;
use gdanalyzer::engine::GodotVersion;
use gdanalyzer::warning;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;

/// Rules no text of a script can show: `file-name` is about the file.
const WITHOUT_EXAMPLE: &[&str] = &["file-name"];

#[derive(Serialize)]
pub struct Example {
    pub before: String,
    pub after: String,
    /// The `gdsuite.toml` the example needs, or "".
    pub settings: String,
    /// What the tool says of `before`.
    pub line: u64,
    pub message: String,
    /// `gdsuite lint --fix` turns `before` into `after`.
    pub fixable: bool,
}

type Examples = BTreeMap<String, Example>;

/// Every example, by kind and id.
#[derive(Serialize)]
pub struct All {
    pub lint: Examples,
    pub warnings: Examples,
    pub errors: Examples,
}

/// The examples, or what is wrong with them: one that doesn't show its
/// problem or doesn't solve it, a lint rule without one.
pub fn all() -> Result<All, Vec<String>> {
    let mut failures = Vec::new();
    let all = All {
        lint: read(include_str!("../examples/lint.gd.txt"), lint, &mut failures),
        warnings: read(
            include_str!("../examples/warnings.gd.txt"),
            warning,
            &mut failures,
        ),
        errors: read(
            include_str!("../examples/errors.gd.txt"),
            error,
            &mut failures,
        ),
    };
    for (id, fixable) in gdtidy::embed::rules() {
        match all.lint.get(id) {
            Some(example) if example.fixable != fixable => failures.push(format!(
                "{id}: `--fix` {} its example",
                if fixable { "doesn't repair" } else { "repairs" }
            )),
            None if !WITHOUT_EXAMPLE.contains(&id) => {
                failures.push(format!("{id}: no example in lint.gd.txt"));
            }
            _ => {}
        }
    }
    if failures.is_empty() {
        Ok(all)
    } else {
        Err(failures)
    }
}

/// What a check finds first in the script with the problem: line, message,
/// and whether `--fix` gives the corrected script.
type Found = Result<(u64, String, bool), String>;

/// The examples of a file: `## id`, the script with the problem after any
/// `## SETTINGS` lines, `## FIXED`, the corrected script.
fn read(
    text: &str,
    verify: fn(&str, &str, &str, &str) -> Found,
    failures: &mut Vec<String>,
) -> Examples {
    let mut examples = Examples::new();
    let text = text.replace("\r\n", "\n");
    for section in text.split("\n\n## ").skip(1).collect::<Vec<_>>().chunks(2) {
        let (id, mut body) = section[0].split_once('\n').unwrap_or((section[0], ""));
        let Some(after) = section.get(1).and_then(|s| s.strip_prefix("FIXED\n")) else {
            failures.push(format!("{id}: no `## FIXED` after it"));
            break;
        };
        let mut settings = String::new();
        while let Some(rest) = body.strip_prefix("## SETTINGS ") {
            let (line, rest) = rest.split_once('\n').unwrap_or((rest, ""));
            settings += line;
            settings.push('\n');
            body = rest;
        }
        let script = |text: &str| match text.trim_end() {
            "" => String::new(),
            text => format!("{text}\n"),
        };
        let (before, after) = (script(body), script(after));
        match verify(id, &before, &after, &settings) {
            Ok((line, message, fixable)) => {
                let example = Example {
                    before,
                    after,
                    settings,
                    line,
                    message,
                    fixable,
                };
                if examples.insert(id.to_string(), example).is_some() {
                    failures.push(format!("{id}: two examples"));
                }
            }
            Err(error) => failures.push(format!("{id}: {error}")),
        }
    }
    examples
}

fn list<'a>(result: &'a Value, kind: &str) -> &'a [Value] {
    result[kind].as_array().map_or(&[], Vec::as_slice)
}

/// The line and message of the first finding, which must be about `id`: the
/// docs show it under the script.
fn first(result: &Value, kind: &str, key: &str, id: &str) -> Result<(u64, String), String> {
    match list(result, kind).first() {
        Some(found) if found[key] == id => Ok((
            found["line"].as_u64().unwrap_or(0),
            found["message"].as_str().unwrap_or_default().to_string(),
        )),
        found => Err(format!("its example gives {found:?}")),
    }
}

/// Checks that a script gives nothing of these kinds.
fn none(script: &str, result: &Value, kinds: &[&str]) -> Result<(), String> {
    for kind in kinds {
        if let Some(found) = list(result, kind).first() {
            return Err(format!("its {script} script has {kind}: {found}"));
        }
    }
    Ok(())
}

fn lint(id: &str, before: &str, after: &str, settings: &str) -> Found {
    let levels = warning::Settings::parse("");
    let run = |source| check(source, GodotVersion::LATEST, &levels, settings);
    let result = run(before);
    if let Some(error) = result["lint_error"].as_str() {
        return Err(error.to_string());
    }
    let (line, message) = first(&result, "lint", "rule", id)?;
    none("first", &result, &["errors"])?;
    let corrected = run(after);
    none("corrected", &corrected, &["lint", "errors"])?;
    let fixed = result["fixed"].as_str();
    if fixed.is_some_and(|fixed| fixed != after) {
        return Err(format!("`--fix` gives another script: {fixed:?}"));
    }
    Ok((line, message, fixed.is_some()))
}

fn warning(code: &str, before: &str, after: &str, _settings: &str) -> Found {
    if !warning::is_code(code) {
        return Err("not a Godot warning".to_string());
    }
    let setting = format!("[debug]\ngdscript/warnings/{}=1\n", code.to_lowercase());
    let levels = warning::Settings::parse(&setting);
    let run = |source| check(source, GodotVersion::LATEST, &levels, "");
    let id = code.to_lowercase().replace('_', "-");
    let result = run(before);
    let (line, message) = first(&result, "warnings", "code", &id)?;
    none("first", &result, &["errors"])?;
    let corrected = run(after);
    none("corrected", &corrected, &["warnings", "errors"])?;
    Ok((line, message, false))
}

fn error(_id: &str, before: &str, after: &str, _settings: &str) -> Found {
    let levels = warning::Settings::parse("");
    let run = |source| check(source, GodotVersion::LATEST, &levels, "");
    let result = run(before);
    let Some(error) = list(&result, "errors").first() else {
        return Err("its example has no error".to_string());
    };
    let corrected = run(after);
    none("corrected", &corrected, &["errors", "warnings"])?;
    let message = error["message"].as_str().unwrap_or_default();
    Ok((
        error["line"].as_u64().unwrap_or(0),
        message.to_string(),
        false,
    ))
}
