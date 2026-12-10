//! Writes what the docs' reference pages show about Godot, as JSON, from
//! gdanalyzer itself: every warning (its setting, default level, message
//! and an example), and what each Godot version's engine API adds.
//!
//!     cargo run --example reference -- ../lib/generated/godot-reference.json
//!
//! Each example in examples/warnings.gd.txt must give its warning, with
//! every warning on: an example that doesn't fails the docs build.

use gdanalyzer::engine::{GodotVersion, engine_for};
use gdanalyzer::warning::{self, Level};
use gdsuite_playground::check;
use serde_json::{Value, json};
use std::collections::BTreeSet;

/// Warnings Godot only has since a version (`analyzer.rs` skips them before).
fn since(code: &str) -> Option<&'static str> {
    match code {
        "CONFUSABLE_TEMPORARY_MODIFICATION" => Some("4.7"),
        "ONREADY_WITH_CAST" => Some("4.8"),
        _ => None,
    }
}

fn examples() -> Vec<(String, String)> {
    let text = include_str!("warnings.gd.txt");
    let mut examples: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        if let Some(code) = line.strip_prefix("## ").filter(|c| warning::is_code(c)) {
            examples.push((code.to_string(), String::new()));
        } else if let Some((_, source)) = examples.last_mut() {
            source.push_str(line);
            source.push('\n');
        }
    }
    for (_, source) in &mut examples {
        let trimmed = source.trim_end().len();
        source.truncate(trimmed);
        if !source.is_empty() {
            source.push('\n');
        }
    }
    examples
}

fn api_diff(old: GodotVersion, new: GodotVersion) -> Value {
    let (a, b) = (engine_for(old), engine_for(new));
    let names = |e: &gdanalyzer::engine::Engine| e.classes.keys().cloned().collect::<BTreeSet<_>>();
    let (ca, cb) = (names(a), names(b));
    let added_classes: Vec<_> = cb.difference(&ca).cloned().collect();
    let removed_classes: Vec<_> = ca.difference(&cb).cloned().collect();
    let mut added_methods = BTreeSet::new();
    let mut removed_methods = BTreeSet::new();
    let mut changed_methods = BTreeSet::new();
    let mut added_properties = BTreeSet::new();
    for class in ca.intersection(&cb) {
        let (x, y) = (&a.classes[class], &b.classes[class]);
        for (name, m) in &y.methods {
            match x.methods.get(name) {
                None => {
                    added_methods.insert(format!("{class}.{name}"));
                }
                Some(old) if old.args != m.args || old.ret != m.ret || old.defaults != m.defaults => {
                    changed_methods.insert(format!("{class}.{name}"));
                }
                _ => {}
            }
        }
        for name in x.methods.keys().filter(|n| !y.methods.contains_key(*n)) {
            removed_methods.insert(format!("{class}.{name}"));
        }
        for name in y.properties.keys().filter(|n| !x.properties.contains_key(*n)) {
            added_properties.insert(format!("{class}.{name}"));
        }
    }
    json!({
        "from": old.as_str(), "to": new.as_str(),
        "added_classes": added_classes, "removed_classes": removed_classes,
        "added_methods": added_methods, "removed_methods": removed_methods,
        "changed_methods": changed_methods, "added_properties": added_properties,
    })
}

fn main() {
    let out = std::env::args().nth(1).expect("usage: reference <out.json>");
    let mut all_on = String::from("[debug]\n");
    for code in warning::CODES {
        all_on += &format!("gdscript/warnings/{}=1\n", code.to_lowercase());
    }
    let all_on = warning::Settings::parse(&all_on);
    let examples = examples();
    let mut failures = Vec::new();
    let warnings: Vec<Value> = warning::CODES
        .iter()
        .map(|code| {
            let placeholders: Vec<String> = (0..6).map(|_| "…".to_string()).collect();
            let example = examples.iter().find(|(c, _)| c == code).map(|(_, s)| s.clone());
            if let Some(source) = &example {
                let version = GodotVersion::LATEST;
                let result = check(source, version, &all_on);
                let kebab = code.to_lowercase().replace('_', "-");
                let found = result["warnings"].as_array().unwrap().iter().any(|w| w["code"] == kebab.as_str());
                if !found {
                    failures.push(format!("{code}: its example gives {}", result["warnings"]));
                }
            }
            json!({
                "code": code,
                "setting": format!("debug/gdscript/warnings/{}", code.to_lowercase()),
                "level": match warning::default_level(code) {
                    Level::Ignore => "ignore", Level::Warn => "warn", Level::Error => "error",
                },
                "message": warning::message(code, &placeholders),
                "since": since(code),
                "example": example,
            })
        })
        .collect();
    if !failures.is_empty() {
        eprintln!("error: warning examples that don't give their warning:");
        for failure in &failures {
            eprintln!("  {failure}");
        }
        std::process::exit(1);
    }
    let reference = json!({
        "godot": [
            GodotVersion::V4_6.as_str(),
            GodotVersion::V4_7.as_str(),
            GodotVersion::V4_8.as_str(),
        ],
        "warnings": warnings,
        "api": [
            api_diff(GodotVersion::V4_7, GodotVersion::V4_8),
            api_diff(GodotVersion::V4_6, GodotVersion::V4_7),
        ],
    });
    if let Some(dir) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(&out, serde_json::to_string_pretty(&reference).unwrap()).unwrap();
    println!("wrote {out}: {} warnings, {} examples", warning::CODES.len(), examples.len());
}
