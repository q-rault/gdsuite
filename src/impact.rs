//! `gdsuite impact`: the files a change affects, why each one is, and the
//! commands that check them.

use std::{collections::BTreeSet, path::Path};

use anyhow::Result;
use gdsyntax::project::{Reason, UseKind};
use gdtest_analysis::{
    changes::{self, Changes},
    deps::{Graph, Impact},
};
use serde::{Deserialize, Serialize};

use crate::app::{EXIT_USAGE_ERROR, EXIT_VALIDATION_ERROR, command_error, print_json};
use crate::tooling::ProjectContext;

/// Above this many files, the whole project is compiled instead of a list.
const MAX_COMPILED_BY_NAME: usize = 40;

/// A `res://` path, from the project's root.
pub fn shown(res: &str) -> &str {
    res.trim_start_matches("res://")
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub changed: Vec<Changed>,
    pub affected: Vec<Affected>,
    pub tests: Tests,
    /// The commands that check the change, with their arguments.
    pub verify: Vec<Vec<String>>,
}

#[derive(Debug, Serialize)]
pub struct Changed {
    pub file: String,
    pub deleted: bool,
}

#[derive(Debug, Serialize)]
pub struct Affected {
    pub file: String,
    /// From this file to a changed one, the shortest way.
    pub because: Vec<Step>,
}

#[derive(Debug, Serialize)]
pub struct Step {
    pub file: String,
    /// `None` when no line of it tells.
    pub line: Option<usize>,
    pub uses: String,
    /// `extends`, `preload`, `class_name`...
    pub how: &'static str,
}

/// The tests a change can affect.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct Tests {
    pub files: Vec<String>,
    /// How many test files the project has.
    pub total: usize,
    /// Why every test is affected, when it is.
    pub all_because: Option<String>,
    /// Those of `files` that load paths only known when they run: any change
    /// affects them.
    pub always: Vec<String>,
}

fn how(kind: Option<UseKind>) -> &'static str {
    match kind {
        Some(UseKind::Extends) => "extends",
        Some(UseKind::ConstPreload | UseKind::Preload) => "preload",
        Some(UseKind::Load) => "load",
        Some(UseKind::Folder) => "loads its folder",
        Some(UseKind::ClassName) => "class_name",
        Some(UseKind::Autoload) => "autoload",
        Some(UseKind::ExtResource) => "ext_resource",
        Some(_) => "path",
        None => "seen when its tests ran",
    }
}

/// What a change to `changed` (`res://` paths) affects. `past` is the
/// earlier text of changed files, `test_target` where the tests are.
pub fn report(
    root: &Path,
    changed: &[String],
    past: &[(String, String)],
    test_target: &str,
) -> Report {
    let graph = Graph::build_with_past(root, past);
    let found = graph.project.explain(changed);
    let exists = |res: &str| root.join(shown(res)).is_file();
    let step = |file: &str, reason: &Reason| Step {
        file: shown(file).to_string(),
        line: reason.line,
        uses: shown(&reason.uses).to_string(),
        how: how(reason.kind),
    };
    let affected = found
        .iter()
        .filter(|(file, reason)| reason.is_some() && exists(file))
        .map(|(file, _)| {
            let mut because = Vec::new();
            let mut current = file;
            while let Some(Some(reason)) = found.get(current) {
                because.push(step(current, reason));
                current = &reason.uses;
            }
            Affected {
                file: shown(file).to_string(),
                because,
            }
        })
        .collect();

    // A project without tests has no such folder.
    let target = root.join(test_target).to_string_lossy().into_owned();
    let all = gdtest::test_files(root, &[target]).unwrap_or_default();
    let mut tests = Tests {
        total: all.len(),
        ..Tests::default()
    };
    match graph.impact(changed, &all) {
        Impact::All { reason } => {
            tests.files = all.iter().map(|t| shown(t).to_string()).collect();
            tests.all_because = Some(reason);
        }
        Impact::Files(files) => {
            tests.always = files
                .iter()
                .filter(|t| graph.loads_unknown(t))
                .map(|t| shown(t).to_string())
                .collect();
            tests.files = files.iter().map(|t| shown(t).to_string()).collect();
        }
    }

    let compiled: Vec<&str> = found
        .keys()
        .filter(|file| {
            [".gd", ".tscn", ".tres", ".gdshader"]
                .iter()
                .any(|extension| file.ends_with(extension))
                && exists(file)
        })
        .map(|file| shown(file))
        .collect();
    let command = |name: &str, files: &[&str]| -> Vec<String> {
        ["gdsuite", name]
            .iter()
            .chain(files)
            .map(|s| s.to_string())
            .collect()
    };
    let mut verify = Vec::new();
    let settings = changed.iter().any(|file| file == "res://project.godot");
    if settings || compiled.len() > MAX_COMPILED_BY_NAME {
        verify.push(command("compile", &[]));
    } else if !compiled.is_empty() {
        verify.push(command("compile", &compiled));
    }
    if !tests.files.is_empty() {
        let named: Vec<&str> = if tests.all_because.is_some() {
            Vec::new()
        } else {
            tests.files.iter().map(String::as_str).collect()
        };
        verify.push(command("test", &named));
    }
    Report {
        changed: changed
            .iter()
            .map(|file| Changed {
                file: shown(file).to_string(),
                deleted: !exists(file),
            })
            .collect(),
        affected,
        tests,
        verify,
    }
}

/// A command as a shell takes it.
pub fn shell(command: &[String]) -> String {
    let safe = |c: char| c.is_alphanumeric() || "/._-:@+=".contains(c);
    command
        .iter()
        .map(|word| {
            if !word.is_empty() && word.chars().all(safe) {
                word.clone()
            } else {
                format!("'{}'", word.replace('\'', "'\\''"))
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn run(
    context: &ProjectContext,
    files: &[String],
    since: Option<&str>,
    test_target: &str,
    json: bool,
) -> Result<()> {
    let read = || changes::since(&context.root, since);
    let (changed, past) = if files.is_empty() {
        let Changes { files, past } = read().map_err(|error| {
            command_error(
                EXIT_USAGE_ERROR,
                format!("can't tell what changed ({error:#}): name the files instead"),
            )
        })?;
        (files.iter().map(|f| format!("res://{f}")).collect(), past)
    } else {
        // A named file may be deleted: Git knows what it was.
        let past = read().map(|c| c.past).unwrap_or_default();
        let mut named = BTreeSet::new();
        for file in files {
            let from_root = format!(
                "res://{}",
                file.trim_start_matches("res://")
                    .replace('\\', "/")
                    .trim_start_matches("./")
            );
            let exists = |res: &String| context.root.join(shown(res)).is_file();
            let res = crate::typing::res_path(&context.root, file)
                .filter(exists)
                .unwrap_or(from_root);
            if !exists(&res) && !past.iter().any(|(path, _)| *path == res) {
                return Err(command_error(
                    EXIT_VALIDATION_ERROR,
                    format!("{file} is not a file of the project"),
                ));
            }
            named.insert(res);
        }
        (named.into_iter().collect::<Vec<_>>(), past)
    };
    let report = report(&context.root, &changed, &past, test_target);
    if json {
        return print_json(&report);
    }
    if report.changed.is_empty() {
        println!("Nothing changed");
        return Ok(());
    }
    println!("Changed ({})", report.changed.len());
    for changed in &report.changed {
        let deleted = if changed.deleted { "  (deleted)" } else { "" };
        println!("  {}{deleted}", changed.file);
    }
    println!("Affected ({})", report.affected.len());
    for affected in &report.affected {
        let mut line = String::from(" ");
        for step in &affected.because {
            match step.line {
                Some(at) => line.push_str(&format!(" {}:{at}", step.file)),
                None => line.push_str(&format!(" {}", step.file)),
            }
            line.push_str(&format!(" --{}-->", step.how));
        }
        let changed = affected
            .because
            .last()
            .map_or("", |step| step.uses.as_str());
        println!("{line} {changed}");
    }
    let tests = &report.tests;
    match &tests.all_because {
        Some(reason) => println!("Tests: all {}, as {reason}", tests.total),
        None => println!("Tests: {} of {}", tests.files.len(), tests.total),
    }
    for test in &tests.files {
        if tests.always.contains(test) {
            println!("  {test}  (always: it loads paths only known when it runs)");
        } else if tests.all_because.is_none() {
            println!("  {test}");
        }
    }
    if !report.verify.is_empty() {
        println!("Check with");
        for command in &report.verify {
            println!("  {}", shell(command));
        }
    }
    Ok(())
}
