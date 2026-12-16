//! Writes what the docs' reference pages show about Godot, as JSON, from
//! gdanalyzer itself: every warning (its setting, default level and
//! message), what each Godot version's engine API adds, and the examples of
//! warnings, errors and lint rules.
//!
//!     cargo run --example reference -- ../lib/generated/godot-reference.json
//!
//! An example that doesn't show its problem fails the docs build.

use gdanalyzer::engine::{GodotVersion, engine_for};
use gdanalyzer::warning::{self, Level};
use gdsuite_playground::examples;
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
                Some(old)
                    if old.args != m.args || old.ret != m.ret || old.defaults != m.defaults =>
                {
                    changed_methods.insert(format!("{class}.{name}"));
                }
                _ => {}
            }
        }
        for name in x.methods.keys().filter(|n| !y.methods.contains_key(*n)) {
            removed_methods.insert(format!("{class}.{name}"));
        }
        for name in y
            .properties
            .keys()
            .filter(|n| !x.properties.contains_key(*n))
        {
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
    let out = std::env::args()
        .nth(1)
        .expect("usage: reference <out.json>");
    let examples = examples::all().unwrap_or_else(|failures| {
        eprintln!("error: {}", failures.join("\nerror: "));
        std::process::exit(1);
    });
    let warnings: Vec<Value> = warning::CODES
        .iter()
        .map(|code| {
            let placeholders: Vec<String> = (0..6).map(|_| "…".to_string()).collect();
            json!({
                "code": code,
                "setting": format!("debug/gdscript/warnings/{}", code.to_lowercase()),
                "level": match warning::default_level(code) {
                    Level::Ignore => "ignore", Level::Warn => "warn", Level::Error => "error",
                },
                "message": warning::message(code, &placeholders),
                "since": since(code),
            })
        })
        .collect();
    let reference = json!({
        "godot": [
            GodotVersion::V4_6.as_str(),
            GodotVersion::V4_7.as_str(),
            GodotVersion::V4_8.as_str(),
        ],
        "warnings": warnings,
        "examples": examples,
        "api": [
            api_diff(GodotVersion::V4_7, GodotVersion::V4_8),
            api_diff(GodotVersion::V4_6, GodotVersion::V4_7),
        ],
    });
    if let Some(dir) = std::path::Path::new(&out).parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(&out, serde_json::to_string_pretty(&reference).unwrap()).unwrap();
    println!(
        "wrote {out}: {} warnings, {} lint examples",
        warning::CODES.len(),
        examples.lint.len()
    );
}
