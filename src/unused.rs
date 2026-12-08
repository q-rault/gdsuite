//! `gdsuite unused`: functions, signals and constants that nothing in the
//! project names. (`class_name`s are left out: a script often has one only
//! to appear in Godot's "Create New Node" dialog.)
//!
//! It errs on the side of silence: a name counts as used if it appears
//! anywhere else in the project, as a whole word, in any script, scene,
//! resource or config file, in code, strings (`call("name")`,
//! `connect("name", ...)`, a scene's `[connection]`, an animation's method
//! track) or comments. Engine callbacks (`_ready`, `_on_...` aside, every
//! name starting with `_`), gdtest's `test_*` and `bench_*` functions and
//! the declarations of `addons/` are never reported. What it reports can
//! still be used by code that builds the name at run time
//! (`call("do_" + action)`): check before deleting.

use std::collections::HashMap;
use std::path::Path;

use gdsyntax::ast::{AstNode, Const, Func, Signal};
use serde::Serialize;

#[derive(Debug, Serialize, PartialEq, Eq, PartialOrd, Ord, Clone)]
pub struct Unused {
    pub file: String,
    pub line: usize,
    /// `func`, `signal` or `const`.
    pub kind: &'static str,
    pub name: String,
}

/// Files whose text can name a script's symbols.
const SEARCHED: [&str; 6] = ["gd", "tscn", "tres", "cfg", "godot", "gdshader"];

fn files(root: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !name.starts_with('.')
                    && !path.join(".gdignore").exists()
                    && !path.join("project.godot").exists()
                {
                    stack.push(path);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| SEARCHED.contains(&e))
                && let Ok(text) = std::fs::read_to_string(&path)
            {
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                found.push((relative, text));
            }
        }
    }
    found.sort();
    found
}

/// How many times each identifier-like word appears in `text`.
fn count_words(text: &str, counts: &mut HashMap<String, usize>) {
    let mut word = String::new();
    for c in text.chars().chain(std::iter::once(' ')) {
        if c.is_alphanumeric() || c == '_' {
            word.push(c);
        } else if !word.is_empty() {
            if !word.starts_with(|c: char| c.is_ascii_digit()) {
                *counts.entry(std::mem::take(&mut word)).or_default() += 1;
            }
            word.clear();
        }
    }
}

/// The declarations a script makes that may be unused: (line, kind, name).
fn declarations(source: &str) -> Vec<(usize, &'static str, String)> {
    let tree = gdsyntax::parse(source);
    let line =
        |token: &gdsyntax::SyntaxToken| tree.position(usize::from(token.text_range().start())).line;
    let mut found = Vec::new();
    for node in tree.root().descendants() {
        let (kind, name) = if let Some(func) = Func::cast(node.clone()) {
            ("func", func.name())
        } else if let Some(signal) = Signal::cast(node.clone()) {
            ("signal", signal.name())
        } else if let Some(constant) = Const::cast(node.clone()) {
            // Only the script's own: a function's local constants are
            // its business.
            if node.ancestors().any(|a| Func::cast(a).is_some()) {
                continue;
            }
            ("const", constant.name())
        } else {
            continue;
        };
        let Some(name) = name else {
            continue;
        };
        let text = name.text();
        if text.starts_with('_') || text.starts_with("test_") || text.starts_with("bench_") {
            continue;
        }
        found.push((line(&name), kind, text.to_string()));
    }
    found
}

pub fn unused(root: &Path) -> Vec<Unused> {
    let files = files(root);
    let mut counts = HashMap::new();
    for (_, text) in &files {
        count_words(text, &mut counts);
    }
    let mut found = Vec::new();
    for (file, text) in &files {
        if !file.ends_with(".gd") || file.starts_with("addons/") {
            continue;
        }
        for (line, kind, name) in declarations(text) {
            // Its own declaration is the one use.
            if counts.get(&name).copied().unwrap_or(0) <= 1 {
                found.push(Unused {
                    file: file.clone(),
                    line,
                    kind,
                    name,
                });
            }
        }
    }
    found.sort();
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_used_anywhere_are_used() {
        let dir = std::env::temp_dir().join(format!("gdsuite-unused-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("addons/x")).unwrap();
        std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
        std::fs::write(
            dir.join("player.gd"),
            "class_name Player\nextends Node\n\nsignal died\nsignal hit\nconst MAX = 3\nconst SPARE = 4\n\n\nfunc _ready() -> void:\n\thit.emit()\n\tcall(\"by_string\")\n\n\nfunc by_string() -> void:\n\tconst LOCAL = 1\n\tprint(MAX, LOCAL)\n\n\nfunc from_scene() -> void:\n\tpass\n\n\nfunc never() -> void:\n\tpass\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("main.tscn"),
            "[gd_scene format=3]\n\n[node name=\"Main\" type=\"Node\"]\n\n[connection signal=\"timeout\" from=\".\" to=\".\" method=\"from_scene\"]\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("addons/x/tool.gd"),
            "func unused_in_addon() -> void:\n\tpass\n",
        )
        .unwrap();
        let found: Vec<String> = unused(&dir)
            .into_iter()
            .map(|u| format!("{}:{} {} {}", u.file, u.line, u.kind, u.name))
            .collect();
        assert_eq!(
            found,
            [
                "player.gd:4 signal died",
                "player.gd:7 const SPARE",
                "player.gd:24 func never",
            ]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
