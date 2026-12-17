//! `gdsuite-baseline.json`: the problems a project already had when it
//! turned a check on. They don't fail `gdsuite check`; only new ones do, so a
//! project can adopt a stricter check before its old code is cleaned up.
//!
//! A problem is the same one when the same step and rule report it in the
//! same file, on a line with the same text, wherever the line moved, and it
//! is no more serious than it was. An unformatted script stays allowed until
//! it is edited.

use std::{
    collections::{BTreeSet, HashMap},
    fs,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const FILE_NAME: &str = "gdsuite-baseline.json";

#[derive(Debug, Default, Serialize, Deserialize)]
struct Baseline {
    version: u32,
    #[serde(default)]
    findings: Vec<Entry>,
    #[serde(default)]
    unformatted: Vec<Unformatted>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Entry {
    step: String,
    file: String,
    rule: String,
    severity: String,
    /// The text of the line, trimmed.
    line: String,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Unformatted {
    file: String,
    /// The SHA-256 of the script as it was: edited, it is to be formatted.
    sha256: String,
}

type Key = (String, String, String, String);

/// What one check knows of the baseline, and, with `--update-baseline`,
/// what it records.
pub struct Gate {
    root: PathBuf,
    updating: bool,
    loaded: bool,
    /// The baseline's problems not matched yet, and their severities.
    findings: HashMap<Key, Vec<u8>>,
    unformatted: HashMap<String, String>,
    recorded: Baseline,
    lines: HashMap<String, Vec<String>>,
    /// The steps that reported every problem they could, for `fixed`.
    complete: BTreeSet<String>,
    /// How many problems were old.
    pub old: usize,
}

impl Gate {
    /// The project's baseline, if it has one. `updating`: the baseline is
    /// made anew, and every problem asked about is in it.
    pub fn load(root: &Path, updating: bool) -> Result<Self> {
        let path = root.join(FILE_NAME);
        let mut gate = Gate {
            root: root.to_path_buf(),
            updating,
            loaded: false,
            findings: HashMap::new(),
            unformatted: HashMap::new(),
            recorded: Baseline {
                version: 1,
                ..Baseline::default()
            },
            lines: HashMap::new(),
            complete: BTreeSet::new(),
            old: 0,
        };
        if updating || !path.is_file() {
            return Ok(gate);
        }
        let text =
            fs::read_to_string(&path).with_context(|| format!("cannot read {}", path.display()))?;
        let baseline: Baseline = serde_json::from_str(&text).with_context(|| {
            format!(
                "{} is not a baseline; run `gdsuite check --update-baseline` to make it again",
                path.display()
            )
        })?;
        for entry in baseline.findings {
            gate.findings
                .entry((entry.step, entry.file, entry.rule, entry.line))
                .or_default()
                .push(rank(&entry.severity));
        }
        gate.unformatted = baseline
            .unformatted
            .into_iter()
            .map(|entry| (entry.file, entry.sha256))
            .collect();
        gate.loaded = true;
        Ok(gate)
    }

    /// Whether the project has a baseline, or the check makes one.
    pub fn active(&self) -> bool {
        self.loaded || self.updating
    }

    pub fn updating(&self) -> bool {
        self.updating
    }

    /// Whether `step` reported this problem already. Each problem of the
    /// baseline stands for one problem now.
    pub fn is_old(
        &mut self,
        step: &str,
        file: &str,
        line: usize,
        rule: &str,
        severity: &str,
    ) -> bool {
        let file = normalize(file);
        let text = self.line_text(&file, line);
        self.is_old_line(step, file, text, rule, severity)
    }

    /// The same, for a problem on a line of this text, such as one of the
    /// text Git has staged.
    pub fn is_old_text(
        &mut self,
        step: &str,
        file: &str,
        line: &str,
        rule: &str,
        severity: &str,
    ) -> bool {
        self.is_old_line(
            step,
            normalize(file),
            line.trim().to_string(),
            rule,
            severity,
        )
    }

    fn is_old_line(
        &mut self,
        step: &str,
        file: String,
        text: String,
        rule: &str,
        severity: &str,
    ) -> bool {
        if self.updating {
            self.recorded.findings.push(Entry {
                step: step.to_string(),
                file,
                rule: rule.to_string(),
                severity: severity.to_string(),
                line: text,
            });
            self.old += 1;
            return true;
        }
        let key = (step.to_string(), file, rule.to_string(), text);
        let Some(severities) = self.findings.get_mut(&key) else {
            return false;
        };
        let wanted = rank(severity);
        let Some(index) = severities.iter().position(|old| *old >= wanted) else {
            return false;
        };
        severities.swap_remove(index);
        self.old += 1;
        true
    }

    /// Whether the script was unformatted already, and is unchanged since.
    pub fn is_old_unformatted(&mut self, file: &str) -> bool {
        let Ok(bytes) = fs::read(self.root.join(normalize(file))) else {
            return false;
        };
        self.is_old_unformatted_text(file, &bytes)
    }

    /// The same, for a script whose text is `bytes`, such as the staged one.
    pub fn is_old_unformatted_text(&mut self, file: &str, bytes: &[u8]) -> bool {
        let file = normalize(file);
        let sha256 = format!("{:x}", Sha256::digest(bytes));
        if self.updating {
            self.recorded.unformatted.push(Unformatted { file, sha256 });
            self.old += 1;
            return true;
        }
        if self.unformatted.get(&file) != Some(&sha256) {
            return false;
        }
        self.unformatted.remove(&file);
        self.old += 1;
        true
    }

    /// `step` reported all it could: what of it the baseline has, and was
    /// not found, is fixed.
    pub fn saw_everything(&mut self, step: &str) {
        self.complete.insert(step.to_string());
    }

    /// How many problems of the baseline are gone, among the steps that
    /// reported all they could.
    pub fn fixed(&self) -> usize {
        if !self.loaded {
            return 0;
        }
        let findings = self
            .findings
            .iter()
            .filter(|((step, ..), _)| self.complete.contains(step))
            .map(|(_, severities)| severities.len())
            .sum::<usize>();
        let unformatted = if self.complete.contains("fmt") {
            self.unformatted.len()
        } else {
            0
        };
        findings + unformatted
    }

    /// Writes what was recorded, sorted so the file changes only where the
    /// problems do. Returns how many problems it holds.
    pub fn save(mut self) -> Result<usize> {
        self.recorded.findings.sort();
        self.recorded.unformatted.sort();
        let count = self.recorded.findings.len() + self.recorded.unformatted.len();
        let path = self.root.join(FILE_NAME);
        let text = serde_json::to_string_pretty(&self.recorded)? + "\n";
        fs::write(&path, text).with_context(|| format!("cannot write {}", path.display()))?;
        Ok(count)
    }

    fn line_text(&mut self, file: &str, line: usize) -> String {
        let lines = self.lines.entry(file.to_string()).or_insert_with(|| {
            fs::read_to_string(self.root.join(file))
                .unwrap_or_default()
                .lines()
                .map(|line| line.trim().to_string())
                .collect()
        });
        line.checked_sub(1)
            .and_then(|index| lines.get(index))
            .cloned()
            .unwrap_or_default()
    }
}

/// A path from the project's root, as the tools write it in their own ways.
fn normalize(file: &str) -> String {
    file.trim_start_matches("res://")
        .trim_start_matches("./")
        .replace('\\', "/")
}

fn rank(severity: &str) -> u8 {
    match severity {
        "error" => 2,
        "warning" => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_problem_is_old_on_a_moved_line_but_not_when_worse_or_new() {
        let dir = tempfile::tempdir().unwrap();
        let script = dir.path().join("a.gd");
        fs::write(&script, "extends Node\nvar BadName := 1\n").unwrap();
        let mut gate = Gate::load(dir.path(), true).unwrap();
        assert!(gate.is_old("lint", "./a.gd", 2, "variable-name", "warning"));
        assert!(gate.is_old_unformatted("a.gd"));
        assert_eq!(gate.save().unwrap(), 2);

        fs::write(&script, "extends Node\n\nvar BadName := 1\n").unwrap();
        let mut gate = Gate::load(dir.path(), false).unwrap();
        assert!(gate.active());
        assert!(!gate.is_old("lint", "a.gd", 3, "variable-name", "error"));
        assert!(gate.is_old("lint", "res://a.gd", 3, "variable-name", "warning"));
        assert!(!gate.is_old("lint", "a.gd", 3, "variable-name", "warning"));
        // Edited since, the script is to be formatted.
        assert!(!gate.is_old_unformatted("a.gd"));
        assert_eq!(gate.old, 1);
        gate.saw_everything("lint");
        assert_eq!(gate.fixed(), 0);
    }
}
