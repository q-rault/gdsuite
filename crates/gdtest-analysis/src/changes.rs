//! The files Git says changed in a project, with what they were before: a
//! deleted script's `class_name` still links the scripts that use it to it.

use std::collections::BTreeSet;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use anyhow::{Context, Result, bail};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Changes {
    /// Paths from the project's root, sorted: edited, added, deleted and
    /// untracked files. A moved file is there as both.
    pub files: Vec<String>,
    /// The earlier text of the deleted or edited files that name others:
    /// `res://` path and text.
    pub past: Vec<(String, String)>,
}

impl Changes {
    /// The changed files as `res://` paths.
    pub fn res_paths(&self) -> Vec<String> {
        self.files.iter().map(|f| format!("res://{f}")).collect()
    }
}

fn git(project: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let output = Command::new("git")
        .args(args)
        .current_dir(project)
        .output()
        .context("could not run Git")?;
    if !output.status.success() {
        bail!("{}", String::from_utf8_lossy(&output.stderr).trim());
    }
    Ok(output.stdout)
}

/// What changed in the working tree since the last commit, or since the
/// current branch left `rev`: committed or not, untracked files included.
pub fn since(project: &Path, rev: Option<&str>) -> Result<Changes> {
    let commit = |rev: &str| -> Result<String> {
        // A name that starts with a dash is no option.
        let spec = format!("{rev}^{{commit}}");
        let found = git(
            project,
            &["rev-parse", "--verify", "--end-of-options", &spec],
        )?;
        Ok(String::from_utf8_lossy(&found).trim().to_string())
    };
    let base = match rev {
        None => {
            git(project, &["rev-parse", "--git-dir"])?;
            commit("HEAD").ok()
        }
        Some(rev) => {
            let there = commit(rev).with_context(|| format!("no commit \"{rev}\""))?;
            let merge_base = git(project, &["merge-base", &there, "HEAD"])
                .map(|out| String::from_utf8_lossy(&out).trim().to_string());
            Some(merge_base.unwrap_or(there))
        }
    };
    // Without rename detection, which would drop a moved file's old path.
    let mut diff = vec!["diff", "-z", "--name-only", "--no-renames", "--relative"];
    // No commit yet: everything staged is new.
    diff.push(base.as_deref().unwrap_or("--cached"));
    diff.push("--");
    let untracked = ["ls-files", "-z", "--others", "--exclude-standard"];
    let mut files = BTreeSet::new();
    for listed in [git(project, &diff)?, git(project, &untracked)?] {
        files.extend(
            listed
                .split(|byte| *byte == 0)
                .filter(|name| !name.is_empty())
                .map(|name| String::from_utf8_lossy(name).into_owned()),
        );
    }
    let files: Vec<String> = files.into_iter().collect();
    let past = match &base {
        Some(base) => past_texts(project, base, &files)?,
        None => Vec::new(),
    };
    Ok(Changes { files, past })
}

/// The text at `base` of the files that give names or ids to others.
fn past_texts(project: &Path, base: &str, files: &[String]) -> Result<Vec<(String, String)>> {
    let wanted: Vec<&String> = files
        .iter()
        .filter(|file| {
            [".gd", ".uid", ".tscn", ".tres", ".import"]
                .iter()
                .any(|extension| file.ends_with(extension))
                && !file.contains('\n')
        })
        .collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = Command::new("git")
        .args(["cat-file", "--batch"])
        .current_dir(project)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .context("could not run Git")?;
    let mut input = child.stdin.take().context("no input to Git")?;
    let mut output = BufReader::new(child.stdout.take().context("no output from Git")?);
    let mut past = Vec::new();
    // One at a time: neither pipe can fill up while the other waits.
    for file in wanted {
        writeln!(input, "{base}:./{file}")?;
        input.flush()?;
        let mut header = String::new();
        output.read_line(&mut header)?;
        let mut parts = header.trim_end().rsplitn(3, ' ');
        let (size, kind) = (parts.next(), parts.next());
        // `… missing`: a new file.
        let (Some(Ok(size)), Some(kind)) = (size.map(str::parse::<usize>), kind) else {
            continue;
        };
        let mut text = vec![0; size + 1];
        output.read_exact(&mut text)?;
        text.pop();
        if kind == "blob"
            && let Ok(text) = String::from_utf8(text)
        {
            past.push((format!("res://{file}"), text));
        }
    }
    drop(input);
    child.wait()?;
    Ok(past)
}
