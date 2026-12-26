//! The breakpoints of the project's scripts. They follow their line while the
//! script is edited, and stay with this editor, outside the project's files.

use crate::system::PathText as _;
use super::variant::Value;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{Hash, Hasher};
use std::path::Path;

/// The lines with a breakpoint, from 0, for each script (`res://…`).
pub type Lines = BTreeMap<String, BTreeSet<usize>>;

#[derive(Default)]
pub struct Breakpoints {
    pub lines: Lines,
    /// What the running game knows.
    sent: Lines,
}

/// What tells a line from another after an edit.
pub fn marks(lines: &[String]) -> Vec<u64> {
    lines
        .iter()
        .map(|line| {
            let mut hasher = DefaultHasher::new();
            line.hash(&mut hasher);
            hasher.finish()
        })
        .collect()
}

impl Breakpoints {
    pub fn of(&self, script: &str) -> Vec<usize> {
        self.lines.get(script).map(|lines| lines.iter().copied().collect()).unwrap_or_default()
    }

    pub fn all(&self) -> impl Iterator<Item = (&str, usize)> {
        self.lines.iter().flat_map(|(script, lines)| lines.iter().map(move |line| (script.as_str(), *line)))
    }

    /// Adds the breakpoint, or removes it. Whether the line has one now.
    pub fn toggle(&mut self, script: &str, line: usize) -> bool {
        let lines = self.lines.entry(script.to_owned()).or_default();
        let added = lines.insert(line);
        if !added {
            lines.remove(&line);
            if lines.is_empty() {
                self.lines.remove(script);
            }
        }
        added
    }

    /// The text of a script changed: the lines after the change move with it.
    pub fn follow(&mut self, script: &str, before: &[u64], after: &[u64]) {
        let Some(lines) = self.lines.get_mut(script) else { return };
        let same = before.iter().zip(after).take_while(|(a, b)| a == b).count();
        let shortest = before.len().min(after.len());
        let tail = before.iter().rev().zip(after.iter().rev()).take(shortest - same).take_while(|(a, b)| a == b).count();
        *lines = lines
            .iter()
            .filter_map(|&line| {
                if line < same {
                    Some(line)
                } else if line + tail >= before.len() {
                    (line + after.len()).checked_sub(before.len())
                } else {
                    // Inside the change: a rewritten line keeps its breakpoint, a removed one loses it.
                    Some(line).filter(|line| line + tail < after.len())
                }
            })
            .collect();
        if lines.is_empty() {
            self.lines.remove(script);
        }
    }

    /// A script was renamed or moved.
    pub fn rename(&mut self, target: impl Fn(&Path) -> Option<std::path::PathBuf>) {
        self.lines = std::mem::take(&mut self.lines)
            .into_iter()
            .map(|(script, lines)| {
                let moved = script.strip_prefix("res://").and_then(|file| target(Path::new(file)));
                (moved.map_or(script, |file| format!("res://{}", file.slashed())), lines)
            })
            .collect();
    }

    /// Godot's `--breakpoints` argument for a game that starts now.
    pub fn argument(&mut self) -> Option<String> {
        self.sent = self.lines.clone();
        let list: Vec<_> = self.all().map(|(script, line)| format!("{}:{}", script.replace(' ', "%20"), line + 1)).collect();
        (!list.is_empty()).then(|| list.join(","))
    }

    /// The commands that bring the running game up to date.
    pub fn changes(&mut self) -> Vec<Vec<Value>> {
        let one = |script: &str, line: usize, on: bool| vec![script.into(), Value::Int(line as i64 + 1), Value::Bool(on)];
        let empty = BTreeSet::new();
        let missing = |from: &Lines, other: &Lines, on: bool| -> Vec<_> {
            from.iter()
                .flat_map(|(script, lines)| lines.difference(other.get(script).unwrap_or(&empty)).map(|&line| one(script, line, on)).collect::<Vec<_>>())
                .collect()
        };
        let mut changes = missing(&self.sent, &self.lines, false);
        changes.extend(missing(&self.lines, &self.sent, true));
        self.sent = self.lines.clone();
        changes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = "res://a b.gd";

    fn edited(before: &str, after: &str, lines: &[usize]) -> Vec<usize> {
        let mut breakpoints = Breakpoints::default();
        for &line in lines {
            breakpoints.toggle(SCRIPT, line);
        }
        let marks = |text: &str| marks(&text.split(' ').map(String::from).collect::<Vec<_>>());
        breakpoints.follow(SCRIPT, &marks(before), &marks(after));
        breakpoints.of(SCRIPT)
    }

    #[test]
    fn breakpoints_follow_their_line() {
        assert_eq!(edited("a b c d", "a x y b c d", &[0, 1, 3]), [0, 3, 5], "lines added above");
        assert_eq!(edited("a b c d", "a d", &[1, 3]), [1], "a removed line loses its breakpoint");
        assert_eq!(edited("a b c d", "a B c d", &[1, 2]), [1, 2], "a rewritten line keeps it");
        assert_eq!(edited("a b", "a b c", &[1]), [1], "a line added after");
        assert_eq!(edited("a a a", "a a a a", &[0, 2]), [0, 2], "the same lines: the last one is the new one");
        assert_eq!(edited("a b", "a b", &[0]), [0]);
        assert_eq!(edited("a b c", "x", &[2]), [0; 0]);
    }

    #[test]
    fn a_game_learns_only_what_changed() {
        let mut breakpoints = Breakpoints::default();
        assert_eq!(breakpoints.argument(), None);
        assert!(breakpoints.toggle(SCRIPT, 3) && breakpoints.toggle("res://b.gd", 0));
        assert_eq!(breakpoints.argument().as_deref(), Some("res://a%20b.gd:4,res://b.gd:1"));
        assert!(breakpoints.changes().is_empty());
        assert!(!breakpoints.toggle(SCRIPT, 3) && breakpoints.toggle(SCRIPT, 5));
        assert_eq!(
            breakpoints.changes(),
            [vec![SCRIPT.into(), Value::Int(4), Value::Bool(false)], vec![SCRIPT.into(), Value::Int(6), Value::Bool(true)]]
        );
        breakpoints.rename(|file| (file == Path::new("b.gd")).then(|| "c/d.gd".into()));
        assert_eq!(breakpoints.of("res://c/d.gd"), [0]);
    }
}
