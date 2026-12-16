//! `gdsuite plan` and `gdsuite apply`: an edit across files, written down
//! with what it was made from and checked before any file changes.
//!
//! A plan holds the hash of each file it edits. Applying it checks them all
//! first, then analyzes the edited scripts and those that use them: a file
//! edited since, or a new error, and nothing is written.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use anyhow::{Context, Result};
use gdanalyzer::{
    project::Project,
    rename::{self, RenameError},
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    app::{EXIT_USAGE_ERROR, EXIT_VALIDATION_ERROR, command_error, print_json},
    impact::{self, shown},
    tooling::ProjectContext,
    typing,
};

const VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
pub struct Plan {
    pub version: u32,
    /// `rename hp to health`.
    pub summary: String,
    /// For a rename: what was asked, worked out again before writing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rename: Option<RenameOf>,
    pub files: Vec<FileEdits>,
    /// What the plan leaves for someone to decide.
    pub unresolved: Vec<Unresolved>,
    /// The files the edits can affect, besides those edited.
    #[serde(default)]
    pub affected: Vec<String>,
    #[serde(default)]
    pub tests: impact::Tests,
    /// The commands that check the project once the plan is applied.
    #[serde(default)]
    pub verify: Vec<Vec<String>>,
}

/// The name at a byte of a script, and its new name.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RenameOf {
    pub script: String,
    pub start: usize,
    pub new_name: String,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct FileEdits {
    /// From the project's root.
    pub file: String,
    /// Of the file the edits were made from.
    pub sha256: String,
    /// In order, none over another.
    pub edits: Vec<Edit>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Edit {
    pub line: usize,
    /// The bytes replaced.
    pub start: usize,
    pub end: usize,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unresolved {
    pub file: String,
    pub line: i32,
    pub reason: String,
}

fn hash(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}

fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

/// The edits that make `old` into `new`: one per changed line when both have
/// the same lines, else one for all that differs.
fn edits_between(old: &str, new: &str) -> Vec<Edit> {
    let (olds, news): (Vec<&str>, Vec<&str>) = (
        old.split_inclusive('\n').collect(),
        new.split_inclusive('\n').collect(),
    );
    let pairs = if olds.len() == news.len() {
        olds.into_iter().zip(news).collect()
    } else {
        vec![(old, new)]
    };
    let mut edits = Vec::new();
    let mut offset = 0;
    for (a, b) in pairs {
        if a != b {
            let same = |x: &mut dyn Iterator<Item = (char, char)>| -> usize {
                x.take_while(|(x, y)| x == y)
                    .map(|(x, _)| x.len_utf8())
                    .sum()
            };
            let before = same(&mut a.chars().zip(b.chars()));
            let after = same(&mut a[before..].chars().rev().zip(b[before..].chars().rev()));
            let start = offset + before;
            edits.push(Edit {
                line: line_at(old, start),
                start,
                end: offset + a.len() - after,
                old: a[before..a.len() - after].to_string(),
                new: b[before..b.len() - after].to_string(),
            });
        }
        offset += a.len();
    }
    edits
}

/// `text` with `edits`, or why they don't fit it.
fn edited(text: &str, edits: &[Edit]) -> Result<String, String> {
    let mut out = String::new();
    let mut from = 0;
    for edit in edits {
        if edit.start < from || text.get(edit.start..edit.end) != Some(edit.old.as_str()) {
            return Err(format!(
                "the edit of line {} doesn't fit the file",
                edit.line
            ));
        }
        out.push_str(&text[from..edit.start]);
        out.push_str(&edit.new);
        from = edit.end;
    }
    out.push_str(&text[from..]);
    Ok(out)
}

/// The analyzer's errors in a script, with how many times each is there.
fn errors(project: &Project, res: &str) -> BTreeMap<String, (i32, usize)> {
    let mut found = BTreeMap::new();
    if let Some(source) = project.source(res) {
        for error in project.analyze_source(&source, res).0.errors {
            found
                .entry(error.message)
                .or_insert((error.start_line, 0))
                .1 += 1;
        }
    }
    found
}

/// The errors `after` has in `scripts` and `before` doesn't.
fn new_errors(before: &Project, after: &Project, scripts: &BTreeSet<String>) -> Vec<Unresolved> {
    let mut found = Vec::new();
    for res in scripts {
        let known = errors(before, res);
        for (message, (line, count)) in errors(after, res) {
            if count > known.get(&message).map_or(0, |(_, count)| *count) {
                found.push(Unresolved {
                    file: shown(res).to_string(),
                    line,
                    reason: message,
                });
            }
        }
    }
    found
}

/// The scripts a change to `changed` can break, those included.
fn scripts_using(graph: &gdsyntax::project::Graph, changed: &[String]) -> BTreeSet<String> {
    graph
        .dependents_of(changed)
        .into_iter()
        .filter(|file| file.ends_with(".gd"))
        .collect()
}

/// The plan that gives the files in `texts` (`res://` path → new text) their
/// new text.
fn plan(
    root: &Path,
    summary: String,
    texts: &BTreeMap<String, String>,
    unresolved: Vec<Unresolved>,
    test_target: &str,
) -> Result<Plan> {
    let mut files = Vec::new();
    for (res, new) in texts {
        let old = fs::read_to_string(root.join(shown(res)))
            .with_context(|| format!("failed to read {res}"))?;
        files.push(FileEdits {
            file: shown(res).to_string(),
            sha256: hash(&old),
            edits: edits_between(&old, new),
        });
    }
    let changed: Vec<String> = texts.keys().cloned().collect();
    let impact = impact::report(root, &changed, &[], test_target);
    Ok(Plan {
        version: VERSION,
        summary,
        rename: None,
        files,
        unresolved,
        affected: impact.affected.into_iter().map(|a| a.file).collect(),
        tests: impact.tests,
        verify: impact.verify,
    })
}

/// `gdsuite plan rename`.
pub fn rename(
    context: &ProjectContext,
    res: &str,
    offset: usize,
    new_name: &str,
    test_target: &str,
) -> Result<Plan> {
    let before = Project::open(&context.root);
    let refused = |reason: String, unresolved| Plan {
        version: VERSION,
        summary: format!("can't rename: {reason}"),
        rename: None,
        files: Vec::new(),
        unresolved,
        affected: Vec::new(),
        tests: impact::Tests::default(),
        verify: Vec::new(),
    };
    let renamed = match rename::rename(&before, res, offset, new_name) {
        Ok(renamed) => renamed,
        Err(RenameError::Doubts(doubts)) => {
            let reason = RenameError::Doubts(doubts.clone()).to_string();
            let places = doubts
                .into_iter()
                .map(|d| Unresolved {
                    file: shown(&d.path).to_string(),
                    line: d.line,
                    reason: d.reason,
                })
                .collect();
            return Ok(refused(reason, places));
        }
        Err(error) => {
            return Err(command_error(
                EXIT_VALIDATION_ERROR,
                crate::renaming::explain(&error),
            ));
        }
    };
    let texts = renamed_texts(&before, &renamed, new_name)?;
    let broken = check(&context.root, &before, &texts);
    if !broken.is_empty() {
        return Ok(refused("it would add errors".to_string(), broken));
    }
    let summary = format!("rename {} to {new_name}", renamed.old_name);
    let mut plan = plan(&context.root, summary, &texts, Vec::new(), test_target)?;
    plan.rename = Some(RenameOf {
        script: shown(res).to_string(),
        start: offset,
        new_name: new_name.to_string(),
    });
    Ok(plan)
}

/// The new text of each file a rename edits.
fn renamed_texts(
    project: &Project,
    renamed: &rename::Renamed,
    new_name: &str,
) -> Result<BTreeMap<String, String>> {
    let mut by_file: BTreeMap<&str, Vec<rename::Edit>> = BTreeMap::new();
    for edit in &renamed.edits {
        by_file.entry(&edit.path).or_default().push(edit.clone());
    }
    let mut texts = BTreeMap::new();
    for (path, edits) in by_file {
        let source = project
            .source(path)
            .with_context(|| format!("failed to read {path}"))?;
        texts.insert(path.to_string(), rename::apply(&source, &edits, new_name));
    }
    Ok(texts)
}

/// The errors new texts would add to their scripts and those that use them.
fn check(root: &Path, before: &Project, texts: &BTreeMap<String, String>) -> Vec<Unresolved> {
    let mut after = Project::open(root);
    for (res, text) in texts.iter().filter(|(res, _)| res.ends_with(".gd")) {
        after.add_script(res, text);
    }
    let changed: Vec<String> = texts.keys().cloned().collect();
    let graph = gdsyntax::project::Graph::build(root);
    new_errors(before, &after, &scripts_using(&graph, &changed))
}

/// `gdsuite plan types`: the types gdanalyzer can write in `scripts`
/// (`res://` paths). A script whose types would make an error in another is
/// left as it is.
pub fn types(context: &ProjectContext, scripts: &[String], test_target: &str) -> Result<Plan> {
    let root = &context.root;
    let before = Project::open(root);
    let mut unresolved = Vec::new();
    let mut count = 0;
    let mut texts = BTreeMap::new();
    // `after` gets the types of one script; `None` when it has none to write.
    let write = |after: &mut Project, res: &String, skipped: &mut Vec<Unresolved>| {
        let source = after.source(res)?;
        let typed = typing::add_types_to(after, res, &typing::Target::All)?;
        skipped.extend(typed.skipped.into_iter().map(|s| Unresolved {
            file: shown(res).to_string(),
            line: s.line,
            reason: format!("{}: {}", s.name, s.reason),
        }));
        (!typed.added.is_empty()).then_some((source, typed.source, typed.added.len()))
    };

    let mut after = Project::open(root);
    for res in scripts {
        if let Some((_, text, added)) = write(&mut after, res, &mut unresolved) {
            count += added;
            texts.insert(res.clone(), text);
        }
    }
    let graph = gdsyntax::project::Graph::build(root);
    let edited: Vec<String> = texts.keys().cloned().collect();
    if !new_errors(&before, &after, &scripts_using(&graph, &edited)).is_empty() {
        // Script by script, to leave out those that break another.
        (unresolved, count, texts) = (Vec::new(), 0, BTreeMap::new());
        after = Project::open(root);
        for res in scripts {
            let mut skipped = Vec::new();
            let Some((source, text, added)) = write(&mut after, res, &mut skipped) else {
                unresolved.extend(skipped);
                continue;
            };
            let users = scripts_using(&graph, std::slice::from_ref(res));
            let broken = new_errors(&before, &after, &users);
            if broken.is_empty() {
                unresolved.extend(skipped);
                count += added;
                texts.insert(res.clone(), text);
            } else {
                after.add_script(res, &source);
                unresolved.extend(broken.into_iter().map(|b| Unresolved {
                    reason: format!("the types of {} would break it: {}", shown(res), b.reason),
                    ..b
                }));
            }
        }
    }
    let summary = format!("write {count} type(s) in {} script(s)", texts.len());
    plan(root, summary, &texts, unresolved, test_target)
}

/// Saves or prints a plan. One with nothing to apply and something left to
/// decide fails.
pub fn show(context: &ProjectContext, plan: &Plan, out: Option<&Path>, json: bool) -> Result<()> {
    if let Some(out) = out {
        fs::write(out, serde_json::to_string_pretty(plan)? + "\n")
            .with_context(|| format!("failed to write {}", out.display()))?;
    }
    if json {
        print_json(plan)?;
    } else {
        for file in &plan.files {
            let text = fs::read_to_string(context.root.join(&file.file)).unwrap_or_default();
            println!("{}", file.file);
            for edit in &file.edits {
                let start = text[..edit.start].rfind('\n').map_or(0, |i| i + 1);
                let end = text[edit.end..]
                    .find('\n')
                    .map_or(text.len(), |i| edit.end + i);
                let (head, tail) = (&text[start..edit.start], &text[edit.end..end]);
                println!("  {:>4} - {head}{}{tail}", edit.line, edit.old);
                println!("       + {head}{}{tail}", edit.new);
            }
        }
        if !plan.unresolved.is_empty() {
            println!("Left to decide");
            for place in &plan.unresolved {
                println!("  {}:{}: {}", place.file, place.line, place.reason);
            }
        }
        println!("Plan: {}", plan.summary);
        if !plan.files.is_empty() {
            println!(
                "It affects {} other file(s) and {} of {} test file(s)",
                plan.affected.len(),
                plan.tests.files.len(),
                plan.tests.total
            );
            match out {
                Some(out) => println!(
                    "Apply it with {}",
                    impact::shell(&["gdsuite".into(), "apply".into(), out.display().to_string()])
                ),
                None => println!("Save it with --out plan.json, to apply it"),
            }
        }
    }
    if plan.files.is_empty() && !plan.unresolved.is_empty() {
        return Err(command_error(
            EXIT_VALIDATION_ERROR,
            "the plan has nothing to apply: see the places left to decide".to_string(),
        ));
    }
    Ok(())
}

/// Whether a plan may edit `file`: a script, scene or resource in the
/// project, by its plain path.
fn may_edit(file: &str) -> bool {
    let plain = !file.contains(['\\', ':'])
        && file
            .split('/')
            .all(|part| !part.is_empty() && !part.starts_with('.'));
    plain && [".gd", ".tscn", ".tres"].iter().any(|e| file.ends_with(e))
}

/// `gdsuite apply`: every check, then every write.
pub fn apply(context: &ProjectContext, path: &Path, json: bool) -> Result<()> {
    let refuse =
        |why: String| command_error(EXIT_VALIDATION_ERROR, format!("{why}: nothing was written"));
    let text = fs::read_to_string(path).map_err(|error| {
        command_error(
            EXIT_USAGE_ERROR,
            format!("can't read {}: {error}", path.display()),
        )
    })?;
    let plan: Plan = serde_json::from_str(&text).map_err(|error| {
        command_error(
            EXIT_USAGE_ERROR,
            format!("{} is not a plan: {error}", path.display()),
        )
    })?;
    if plan.version != VERSION {
        return Err(command_error(
            EXIT_USAGE_ERROR,
            format!(
                "the plan has version {}, and this gdsuite reads version {VERSION}: make it again",
                plan.version
            ),
        ));
    }
    if plan.files.is_empty() {
        return Err(refuse("the plan has no edit".to_string()));
    }
    let mut originals = BTreeMap::new();
    let mut texts = BTreeMap::new();
    for file in &plan.files {
        if !may_edit(&file.file) {
            return Err(refuse(format!(
                "\"{}\" is not a script, scene or resource of the project",
                file.file
            )));
        }
        let on_disk = fs::read_to_string(context.root.join(&file.file))
            .map_err(|error| refuse(format!("can't read {}: {error}", file.file)))?;
        if hash(&on_disk) != file.sha256 {
            return Err(refuse(format!(
                "{} changed since the plan was made; make it again",
                file.file
            )));
        }
        let new =
            edited(&on_disk, &file.edits).map_err(|why| refuse(format!("{}: {why}", file.file)))?;
        let res = format!("res://{}", file.file);
        if originals.insert(res.clone(), on_disk).is_some() {
            return Err(refuse(format!("{} is in the plan twice", file.file)));
        }
        texts.insert(res, new);
    }
    // Files the plan doesn't edit may have changed since. A new use of a
    // renamed member is often a mere warning to Godot: the rename, worked
    // out again, finds it.
    let project = Project::open(&context.root);
    if let Some(of) = &plan.rename {
        let res = format!("res://{}", of.script);
        let again = rename::rename(&project, &res, of.start, &of.new_name)
            .map_err(|error| refuse(format!("{}\n", crate::renaming::explain(&error))))?;
        if renamed_texts(&project, &again, &of.new_name)? != texts {
            return Err(refuse(
                "the project uses the name elsewhere since the plan was made; make it again"
                    .to_string(),
            ));
        }
    }
    let broken = check(&context.root, &project, &texts);
    if !broken.is_empty() {
        let mut why = String::from("the plan would add errors");
        for error in &broken {
            why.push_str(&format!(
                "\n  {}:{}: {}",
                error.file, error.line, error.reason
            ));
        }
        why.push('\n');
        return Err(refuse(why));
    }
    let mut written: Vec<&String> = Vec::new();
    for (res, text) in &texts {
        written.push(res);
        if let Err(error) = fs::write(context.root.join(shown(res)), text) {
            let mut lost = Vec::new();
            for res in written {
                if fs::write(context.root.join(shown(res)), &originals[res]).is_err() {
                    lost.push(shown(res));
                }
            }
            let state = if lost.is_empty() {
                "every file was put back".to_string()
            } else {
                format!("these could not be put back: {}", lost.join(", "))
            };
            anyhow::bail!("could not write {}: {error}; {state}", shown(res));
        }
    }
    if json {
        return print_json(&serde_json::json!({
            "applied": plan.summary,
            "files": texts.keys().map(|res| shown(res)).collect::<Vec<_>>(),
            "verify": plan.verify,
        }));
    }
    for res in texts.keys() {
        println!("{}", shown(res));
    }
    println!("Applied: {}", plan.summary);
    if !plan.verify.is_empty() {
        println!("Check with");
        for command in &plan.verify {
            println!("  {}", impact::shell(command));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_give_the_new_text() {
        for (old, new) in [
            ("var é = 1\nvar b = 2\n", "var é: int = 1\nvar b: int = 2\n"),
            ("a\nb", "a\nc\nb"),
            ("aa\n", "a\n"),
            ("same\n", "same\n"),
        ] {
            let edits = edits_between(old, new);
            assert_eq!(edited(old, &edits).as_deref(), Ok(new));
        }
        let edits = edits_between("var a = 1\nvar b = 2\n", "var a = 1\nvar b: int = 2\n");
        assert_eq!((edits[0].line, edits[0].new.as_str()), (2, ": int"));
        assert!(edited("var c = 1\n", &edits).is_err());
    }

    #[test]
    fn a_plan_stays_in_the_project() {
        assert!(may_edit("player/player.gd"));
        for file in [
            "../a.gd",
            "/a.gd",
            ".godot/a.gd",
            "C:/a.gd",
            "a\\b.gd",
            "project.godot",
        ] {
            assert!(!may_edit(file), "{file}");
        }
    }
}
