//! `gdsuite signals`: the project's signals, where each is emitted and
//! where it is connected, and those never emitted or never connected.
//!
//! Signals are matched by name, as text: `died.emit(`, `emit_signal("died"`,
//! `died.connect(`, `connect("died"`, `await died`, and a scene's
//! `[connection signal="died" ...]`. Two signals with one name share their
//! uses, so a signal listed as never emitted or never connected is one
//! nothing names that way; a name built at run time
//! (`emit_signal("on_" + what)`) is not seen.

use std::collections::BTreeMap;
use std::path::Path;

use gdsyntax::ast::{AstNode, Signal};
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub struct SignalUses {
    pub name: String,
    /// Where it is declared: `file:line`.
    pub declared: Vec<String>,
    pub emitted: Vec<String>,
    pub connected: Vec<String>,
}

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
            } else if (name.ends_with(".gd") || name.ends_with(".tscn"))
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

/// The identifier that ends just before byte `end` of `line`.
fn name_before(line: &str, end: usize) -> Option<&str> {
    let before = &line[..end];
    let start = before
        .rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map_or(0, |i| i + 1);
    let name = &before[start..];
    (!name.is_empty() && !name.starts_with(|c: char| c.is_ascii_digit())).then_some(name)
}

/// The first string argument after `call(` at `start`: `"died"` or `&"died"`.
fn string_argument(rest: &str) -> Option<&str> {
    let rest = rest.trim_start().trim_start_matches('&');
    let rest = rest.strip_prefix('"')?;
    rest.split('"').next()
}

/// Signal names, with the line that names them.
type Uses = Vec<(String, usize)>;

/// What a script emits, and what it connects to.
fn script_uses(text: &str) -> (Uses, Uses) {
    let mut emitted = Vec::new();
    let mut connected = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let code = line.split('#').next().unwrap_or("");
        let number = index + 1;
        for (pattern, uses) in [(".emit(", &mut emitted), (".connect(", &mut connected)] {
            let mut from = 0;
            while let Some(at) = code[from..].find(pattern) {
                let at = from + at;
                if let Some(name) = name_before(code, at) {
                    uses.push((name.to_string(), number));
                }
                from = at + pattern.len();
            }
        }
        for (pattern, emits) in [
            ("emit_signal(", true),
            ("connect(", false),
            ("is_connected(", false),
        ] {
            let mut from = 0;
            while let Some(at) = code[from..].find(pattern) {
                let at = from + at;
                // `x.connect(` is the form above: here, `connect("name"`.
                let whole_word =
                    at == 0 || !code[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                if whole_word && let Some(name) = string_argument(&code[at + pattern.len()..]) {
                    let uses = if emits { &mut emitted } else { &mut connected };
                    uses.push((name.to_string(), number));
                }
                from = at + pattern.len();
            }
        }
        // `await died` waits for it: a connection of a kind.
        let mut from = 0;
        while let Some(at) = code[from..].find("await ") {
            let at = from + at + "await ".len();
            // `await died`, `await player.died`: the last name.
            let chain: String = code[at..]
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
                .collect();
            let name = chain.rsplit('.').next().unwrap_or("").to_string();
            if !name.is_empty() {
                connected.push((name, number));
            }
            from = at;
        }
    }
    (emitted, connected)
}

/// A scene's `[connection signal="died" ...]` lines.
fn scene_connections(text: &str) -> Uses {
    text.lines()
        .enumerate()
        .filter(|(_, line)| line.starts_with("[connection"))
        .filter_map(|(index, line)| {
            let rest = &line[line.find("signal=\"")? + "signal=\"".len()..];
            Some((rest.split('"').next()?.to_string(), index + 1))
        })
        .collect()
}

pub fn signals(root: &Path) -> Vec<SignalUses> {
    let files = files(root);
    let mut by_name: BTreeMap<String, SignalUses> = BTreeMap::new();
    for (file, text) in files.iter().filter(|(f, _)| f.ends_with(".gd")) {
        if file.starts_with("addons/") {
            continue;
        }
        let tree = gdsyntax::parse(text.as_str());
        for node in tree.root().descendants() {
            let Some(name) = Signal::cast(node).and_then(|s| s.name()) else {
                continue;
            };
            let line = tree.position(usize::from(name.text_range().start())).line;
            let entry = by_name.entry(name.text().to_string()).or_default();
            entry.name = name.text().to_string();
            entry.declared.push(format!("{file}:{line}"));
        }
    }
    for (file, text) in &files {
        let (emitted, connected) = if file.ends_with(".tscn") {
            (Vec::new(), scene_connections(text))
        } else {
            script_uses(text)
        };
        for (name, line) in emitted {
            if let Some(entry) = by_name.get_mut(&name) {
                entry.emitted.push(format!("{file}:{line}"));
            }
        }
        for (name, line) in connected {
            if let Some(entry) = by_name.get_mut(&name) {
                entry.connected.push(format!("{file}:{line}"));
            }
        }
    }
    by_name.into_values().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn emits_and_connections_by_name() {
        let (emitted, connected) = script_uses(
            "func f():\n\tdied.emit()\n\temit_signal(\"hit\", 2)\n\thealth.changed.connect(_on)\n\tconnect(&\"healed\", _on)\n\tawait door.opened\n\t# closed.emit()\n",
        );
        assert_eq!(emitted, [("died".to_string(), 2), ("hit".to_string(), 3)]);
        assert_eq!(
            connected,
            [
                ("changed".to_string(), 4),
                ("healed".to_string(), 5),
                ("opened".to_string(), 6)
            ]
        );
        assert_eq!(
            scene_connections(
                "[node name=\"A\"]\n[connection signal=\"pressed\" from=\"B\" to=\".\" method=\"_on\"]\n"
            ),
            [("pressed".to_string(), 2)]
        );
    }
}
