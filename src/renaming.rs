//! `gdsuite rename` and the language server's rename: gdanalyzer's safe
//! renaming (`gdanalyzer::rename`), with positions as editors give them.

use std::path::Path;

use gdanalyzer::project::Project;
use gdanalyzer::rename::{self, RenameError, Renamed};

/// The byte offset of a 0-based line and a column counted in `unit`s of
/// each character (1 for characters, UTF-16 units for the LSP).
pub fn offset_at(text: &str, line: usize, column: usize, unit: fn(char) -> usize) -> Option<usize> {
    let mut start = 0;
    for _ in 0..line {
        start += text[start..].find('\n')? + 1;
    }
    let mut counted = 0;
    for (i, c) in text[start..].char_indices() {
        if counted >= column || c == '\n' {
            return Some(start + i);
        }
        counted += unit(c);
    }
    Some(text.len())
}

/// The 0-based line of a byte offset, and its column in `unit`s.
pub fn position_of(text: &str, offset: usize, unit: fn(char) -> usize) -> (usize, usize) {
    let before = &text[..offset.min(text.len())];
    let line = before.matches('\n').count();
    let line_start = before.rfind('\n').map_or(0, |i| i + 1);
    let column = before[line_start..].chars().map(unit).sum();
    (line, column)
}

pub fn characters(_: char) -> usize {
    1
}

pub fn utf16(c: char) -> usize {
    c.len_utf16()
}

/// Renames the symbol at a byte offset of a script of `project`.
pub fn rename_at(
    project: &Project,
    res: &str,
    offset: usize,
    new_name: &str,
) -> Result<Renamed, RenameError> {
    rename::rename(project, res, offset, new_name)
}

/// Why a rename can't be done, with its doubts, one per line.
pub fn explain(error: &RenameError) -> String {
    let mut text = error.to_string();
    if let RenameError::Doubts(doubts) = error {
        for d in doubts {
            text.push_str(&format!(
                "\n  {}:{}: {}",
                d.path.trim_start_matches("res://"),
                d.line,
                d.reason
            ));
        }
    }
    text
}

/// Writes a rename's edits to the project's files: the scripts it changes.
pub fn write(
    root: &Path,
    project: &Project,
    renamed: &Renamed,
    new_name: &str,
) -> std::io::Result<Vec<String>> {
    let mut paths: Vec<&str> = renamed.edits.iter().map(|e| e.path.as_str()).collect();
    paths.dedup();
    let mut written = Vec::new();
    for path in paths {
        let edits: Vec<_> = renamed
            .edits
            .iter()
            .filter(|e| e.path == path)
            .cloned()
            .collect();
        let Some(source) = project.source(path) else {
            continue;
        };
        let file = root.join(path.trim_start_matches("res://"));
        std::fs::write(&file, rename::apply(&source, &edits, new_name))?;
        written.push(path.to_string());
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_round_trip() {
        let text = "var é := 1\n\tprint(é)\n";
        let offset = offset_at(text, 1, 7, characters).unwrap();
        assert_eq!(&text[offset..offset + 2], "é");
        assert_eq!(position_of(text, offset, characters), (1, 7));
        assert_eq!(position_of(text, offset, utf16), (1, 7));
        assert_eq!(
            offset_at(text, 0, 99, characters),
            Some(text.find('\n').unwrap())
        );
    }

    #[test]
    fn renames_across_scripts_and_writes_them() {
        let dir = std::env::temp_dir().join(format!("gdsuite-rename-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("project.godot"), "config_version=5\n").unwrap();
        std::fs::write(
            dir.join("enemy.gd"),
            "class_name Enemy\nextends Node\n\nvar hp := 3\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("game.gd"),
            "extends Node\n\n\nfunc f(e: Enemy) -> void:\n\te.hp -= 1\n",
        )
        .unwrap();
        let project = Project::open(&dir);
        let game = project.source("res://game.gd").unwrap();
        let offset = offset_at(&game, 4, 3, characters).unwrap();
        let renamed = rename_at(&project, "res://game.gd", offset, "health").unwrap();
        let written = write(&dir, &project, &renamed, "health").unwrap();
        assert_eq!(written, ["res://enemy.gd", "res://game.gd"]);
        assert!(
            std::fs::read_to_string(dir.join("enemy.gd"))
                .unwrap()
                .contains("var health := 3")
        );
        assert!(
            std::fs::read_to_string(dir.join("game.gd"))
                .unwrap()
                .contains("e.health -= 1")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
