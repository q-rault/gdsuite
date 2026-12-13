//! Whether a test file has suite hooks (`before_all`, `after_all`, `before`,
//! `after`), itself or through the scripts it extends. The worker keeps one
//! instance of such a file for its tests and runs the hooks around them, so
//! gdtest runs the whole file on one worker.

use std::collections::HashMap;
use std::path::Path;

const HOOKS: [&str; 4] = ["before_all", "after_all", "before", "after"];

/// Godot's `class_name` → `res://` path table, from the class cache.
pub fn class_paths(project_abs: &Path) -> HashMap<String, String> {
    let cache = project_abs
        .join(".godot")
        .join("global_script_class_cache.cfg");
    let Ok(text) = std::fs::read_to_string(cache) else {
        return HashMap::new();
    };
    let mut out = HashMap::new();
    let mut class: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("\"class\": &\"") {
            class = rest.split('"').next().map(str::to_string);
        } else if let Some(rest) = line.strip_prefix("\"path\": \"")
            && let (Some(name), Some(path)) = (class.take(), rest.split('"').next())
        {
            out.insert(name, path.to_string());
        }
    }
    out
}

/// Whether the source declares a hook at the top level.
fn declares_hook(source: &str) -> bool {
    source.lines().any(|line| {
        line.strip_prefix("func ")
            .map(str::trim_start)
            .and_then(|rest| rest.split('(').next())
            .is_some_and(|name| HOOKS.contains(&name.trim()))
    })
}

/// The script `source` extends, as a `res://` path, when it names one.
fn extended(source: &str, script_res: &str, classes: &HashMap<String, String>) -> Option<String> {
    let line = source
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with("extends "))?;
    let target = line["extends ".len()..].trim();
    if let Some(quoted) = target.strip_prefix('"') {
        let path = quoted.split('"').next()?;
        if path.starts_with("res://") {
            return Some(path.to_string());
        }
        // Relative to the extending script's folder.
        let dir = script_res.rsplit_once('/').map(|(d, _)| d)?;
        return Some(format!("{dir}/{path}"));
    }
    let name = target.split(['.', ' ', '#']).next()?;
    classes.get(name).cloned()
}

/// Whether the script at `script_res` (`res://…`) or a script it extends
/// declares a suite hook.
pub fn has_suite_hooks(
    script_res: &str,
    project_abs: &Path,
    classes: &HashMap<String, String>,
) -> bool {
    let mut current = script_res.to_string();
    // A chain longer than this is a loop.
    for _ in 0..16 {
        let Ok(path) = crate::res_to_abs(&current, project_abs) else {
            return false;
        };
        let Ok(source) = std::fs::read_to_string(path) else {
            return false;
        };
        if declares_hook(&source) {
            return true;
        }
        match extended(&source, &current, classes) {
            Some(next) => current = next,
            None => return false,
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_hooks_in_the_file_and_its_bases() {
        let dir = std::env::temp_dir().join(format!("gdtest-hooks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("test/base")).unwrap();
        std::fs::create_dir_all(dir.join(".godot")).unwrap();
        let write = |p: &str, s: &str| std::fs::write(dir.join(p), s).unwrap();
        write(
            "test/own.gd",
            "extends GdTest\n\nfunc before_all() -> void:\n\tpass\n",
        );
        write(
            "test/plain.gd",
            "extends GdTest\n\nfunc test_a():\n\tpass\n\t# func after_all()\n",
        );
        write(
            "test/base/base.gd",
            "extends GdTest\nclass_name MyBase\nfunc after() -> void:\n\tpass\n",
        );
        write("test/by_name.gd", "extends MyBase\n");
        write("test/by_path.gd", "extends \"base/base.gd\"\n");
        write("test/loop.gd", "extends \"loop.gd\"\n");
        write(
            ".godot/global_script_class_cache.cfg",
            "list=[{\n\"base\": &\"RefCounted\",\n\"class\": &\"MyBase\",\n\"path\": \"res://test/base/base.gd\"\n}]\n",
        );
        let classes = class_paths(&dir);
        let hooks = |p: &str| has_suite_hooks(p, &dir, &classes);
        assert!(hooks("res://test/own.gd"));
        assert!(!hooks("res://test/plain.gd"));
        assert!(hooks("res://test/by_name.gd"));
        assert!(hooks("res://test/by_path.gd"));
        assert!(!hooks("res://test/loop.gd"));
        assert!(!hooks("res://test/missing.gd"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
