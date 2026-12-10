//! `gdsuite migrate`: what moving the project to a later Godot version
//! breaks. Each script is analyzed twice by gdanalyzer, once as the
//! project's Godot version (`config/features`) and once as the target: an
//! error or a warning only the target reports is the migration's. That
//! covers the engine API (a class, method or argument removed or changed)
//! and the analyzer (new errors, new warnings), with Godot's messages.
//! Deprecations that still work are not reported: the engine API data has
//! no deprecation flags.

use std::collections::BTreeSet;
use std::path::Path;

use gdanalyzer::engine::GodotVersion;
use gdanalyzer::project::Project;
use gdanalyzer::warning::Level;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Finding {
    pub file: String,
    pub line: i32,
    /// `error` or `warning`.
    pub severity: &'static str,
    /// The warning's code in kebab-case, or `gdscript-error`.
    pub code: String,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct Migration {
    pub from: &'static str,
    pub to: &'static str,
    pub scripts: usize,
    pub errors: usize,
    pub warnings: usize,
    /// What only the target version reports.
    pub findings: Vec<Finding>,
}

/// What a script reports as `project`'s version: errors, then the
/// warnings its settings don't ignore.
fn report(project: &Project, res: &str, source: &str) -> BTreeSet<Finding> {
    let (script, parsed) = project.analyze_source(source, res);
    let mut found = BTreeSet::new();
    let file = res.trim_start_matches("res://").to_string();
    for error in &script.errors {
        found.insert(Finding {
            file: file.clone(),
            line: error.start_line,
            severity: "error",
            code: "gdscript-error".to_string(),
            message: error.message.clone(),
        });
    }
    let settings = project.warning_settings();
    if parsed && !settings.ignores_script(res) {
        for warning in &script.warnings {
            let level = settings.level(warning.code);
            if level == Level::Ignore {
                continue;
            }
            found.insert(Finding {
                file: file.clone(),
                line: warning.start_line,
                severity: if level == Level::Error {
                    "error"
                } else {
                    "warning"
                },
                code: warning.code.to_ascii_lowercase().replace('_', "-"),
                message: gdanalyzer::warning::message(warning.code, &warning.symbols),
            });
        }
    }
    found
}

/// The project's version, and what moving it to `to` breaks.
pub fn migrate(root: &Path, to: GodotVersion) -> Migration {
    let now = Project::open(root);
    let from = now.godot_version();
    let mut target = Project::open(root);
    target.set_godot_version(to);
    let mut findings = Vec::new();
    let mut scripts = 0;
    for path in crate::typing::scripts(root) {
        let Ok(relative) = path.strip_prefix(root) else {
            continue;
        };
        let res = format!("res://{}", relative.to_string_lossy().replace('\\', "/"));
        let Some(source) = now.source(&res) else {
            continue;
        };
        scripts += 1;
        let before = report(&now, &res, &source);
        let after = report(&target, &res, &source);
        // A finding whose message only changed wording is the same
        // problem: only new lines and codes count.
        let seen: BTreeSet<(i32, &str, &str)> = before
            .iter()
            .map(|f| (f.line, f.severity, f.code.as_str()))
            .collect();
        findings.extend(
            after
                .iter()
                .filter(|f| {
                    !before.contains(f)
                        && (f.code != "gdscript-error"
                            || !seen.contains(&(f.line, f.severity, f.code.as_str())))
                })
                .cloned(),
        );
    }
    findings.sort();
    Migration {
        from: from.as_str(),
        to: to.as_str(),
        scripts,
        errors: findings.iter().filter(|f| f.severity == "error").count(),
        warnings: findings.iter().filter(|f| f.severity == "warning").count(),
        findings,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project(version: &str, files: &[(&str, &str)]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gdsuite-godot-upgrade-{}-{}",
            std::process::id(),
            files[0].0
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("project.godot"),
            format!("config_version=5\n\n[application]\nconfig/features=PackedStringArray(\"{version}\")\n"),
        )
        .unwrap();
        for (name, text) in files {
            std::fs::write(dir.join(name), text).unwrap();
        }
        dir
    }

    #[test]
    fn reports_what_only_the_target_version_reports() {
        // 4.8 makes `self.free()` an error, and adds ONREADY_WITH_CAST (in
        // a script without errors: its linter runs after the analysis).
        let freed = "extends Node\n\n\nfunc f() -> void:\n\tself.free()\n";
        let cast = "extends Node\n\n@onready var label = $Label as Label\n";
        let root = project("4.7", &[("a.gd", freed), ("c.gd", cast)]);
        let m = migrate(&root, GodotVersion::V4_8);
        assert_eq!((m.from, m.to, m.scripts), ("4.7.2", "4.8", 2));
        let found: Vec<_> = m
            .findings
            .iter()
            .map(|f| (f.line, f.severity, f.code.as_str()))
            .collect();
        assert!(found.contains(&(5, "error", "gdscript-error")), "{found:?}");
        assert!(
            found.contains(&(3, "warning", "onready-with-cast")),
            "{found:?}"
        );
        // Nothing to report moving to the same version.
        let same = migrate(&root, GodotVersion::V4_7);
        assert!(same.findings.is_empty(), "{:?}", same.findings);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn reports_engine_api_changes() {
        // AreaLight3D is new in 4.7: moving back to 4.6 breaks it.
        let source = "extends Node\n\n\nfunc f() -> void:\n\tprint(AreaLight3D)\n";
        let root = project("4.7", &[("b.gd", source)]);
        let m = migrate(&root, GodotVersion::V4_6);
        assert_eq!(m.errors, 1, "{:?}", m.findings);
        let _ = std::fs::remove_dir_all(&root);
    }
}
