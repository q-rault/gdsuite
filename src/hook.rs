//! `gdsuite hook`: a Git pre-commit hook that formats and lints the GDScript
//! files a commit adds or changes.
//!
//! The hook is a short shell script, which Git runs with its own `sh` on
//! Windows too. It only finds gdsuite and runs `gdsuite hook run`, so that
//! everything else is the same on every system. In a hook that was already
//! there, gdsuite's lines go in a marked block, right after the first line,
//! which is all `gdsuite hook uninstall` removes.

use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::{baseline, config::FailOn, process, tooling::ProjectContext};

const BEGIN: &str = "# >>> gdsuite pre-commit hook >>>";
const END: &str = "# <<< gdsuite pre-commit hook <<<";
/// What a hook that was there before is kept as, the first time gdsuite
/// changes it.
const BACKUP_SUFFIX: &str = ".before-gdsuite";
/// What marks the hook an earlier build of `gdsuite hook install` wrote,
/// which was gdsuite's alone.
const LEGACY_MARKER: &str = "# Installed by `gdsuite hook install`";
const DOCS: &str = "https://q-rault.github.io/gdsuite/pre-commit";

/// What `gdsuite hook install` did.
pub enum Installed {
    Created(PathBuf),
    Updated(PathBuf),
    /// Added to a hook that was there, which is backed up.
    Added {
        hook: PathBuf,
        backup: PathBuf,
    },
    /// The hook that was there was moved aside, and a new hook written:
    /// `why` says why.
    Replaced {
        hook: PathBuf,
        backup: PathBuf,
        why: &'static str,
    },
}

impl Installed {
    pub fn message(&self) -> String {
        match self {
            Self::Created(hook) => {
                format!("installed the pre-commit hook in {}", hook.display())
            }
            Self::Updated(hook) => format!("updated the gdsuite part of {}", hook.display()),
            Self::Added { hook, backup } => format!(
                "added gdsuite to the pre-commit hook already in {}, before what it did; the hook as it was is kept as {}",
                hook.display(),
                backup.display()
            ),
            Self::Replaced { hook, backup, why } => format!(
                "installed the pre-commit hook in {}; the one there {why}: it is kept as {}",
                hook.display(),
                backup.display()
            ),
        }
    }
}

/// What `gdsuite hook uninstall` did.
pub enum Uninstalled {
    Removed(PathBuf),
    /// gdsuite's block was taken out of a hook that does other things.
    Edited(PathBuf),
    NotInstalled(PathBuf),
}

impl Uninstalled {
    pub fn message(&self) -> String {
        match self {
            Self::Removed(hook) => format!("removed the pre-commit hook {}", hook.display()),
            Self::Edited(hook) => format!(
                "removed gdsuite from {}, leaving the rest of the hook",
                hook.display()
            ),
            Self::NotInstalled(hook) => {
                format!("{} has no gdsuite hook: nothing to remove", hook.display())
            }
        }
    }
}

/// Where the project is in its Git repository.
struct Repository {
    /// The pre-commit hook's path: in `core.hooksPath` when it is set.
    hook: PathBuf,
    /// The project's folder, from the repository's root: `""` or `game/`.
    prefix: String,
}

fn repository(root: &Path) -> Result<Repository> {
    let git = Git::new(root);
    let inside = git.output(&["rev-parse", "--is-inside-work-tree"]);
    if !inside.is_ok_and(|text| text.trim() == "true") {
        bail!(
            "{} is not in a Git repository: run `git init` first",
            root.display()
        );
    }
    let hooks = git.output(&["rev-parse", "--git-path", "hooks"])?;
    let hooks = PathBuf::from(hooks.trim());
    let hooks = if hooks.is_absolute() {
        hooks
    } else {
        root.join(hooks)
    };
    let hooks = fs::canonicalize(&hooks)
        .map(|path| process::normalize_windows_path(&path))
        .unwrap_or(hooks);
    let prefix = git
        .output(&["rev-parse", "--show-prefix"])?
        .trim()
        .to_string();
    Ok(Repository {
        hook: hooks.join("pre-commit"),
        prefix,
    })
}

/// How `gdsuite hook install` sets the hook up.
#[derive(Default)]
pub struct Options {
    /// Run `gdsuite hook run` instead of `gdsuite check --changed`.
    pub staged: bool,
    /// With `staged`: `gdsuite hook run --check-only`.
    pub check_only: bool,
    /// Replace a hook gdsuite can't add to.
    pub force: bool,
}

impl Options {
    /// What the hook runs, after `gdsuite --project-root DIR`.
    fn command(&self) -> &'static str {
        match (self.staged, self.check_only) {
            (false, _) => "check --changed",
            (true, false) => "hook run",
            (true, true) => "hook run --check-only",
        }
    }
}

/// Installs the hook, or brings gdsuite's part of it up to date.
pub fn install(context: &ProjectContext, options: &Options) -> Result<Installed> {
    let repository = repository(&context.root)?;
    let hook = repository.hook.clone();
    let command = options.command();
    let block = block(&repository.prefix, command);
    let fresh = format!("#!/bin/sh\n{block}");
    let backup = PathBuf::from(format!("{}{BACKUP_SUFFIX}", hook.display()));
    let by_hand = run_command(&repository.prefix, command);
    let replace = |why: &'static str| -> Result<Installed> {
        // An earlier backup is kept: this hook goes next to it, numbered.
        let backup = (1..)
            .map(|n| match n {
                1 => backup.clone(),
                n => PathBuf::from(format!("{}.{n}", backup.display())),
            })
            .find(|path| !path.exists())
            .expect("a free backup name");
        fs::rename(&hook, &backup)
            .with_context(|| format!("failed to move {} aside", hook.display()))?;
        write_hook(&hook, &fresh)?;
        Ok(Installed::Replaced {
            hook: hook.clone(),
            backup,
            why,
        })
    };
    if in_husky(&hook) {
        bail!(
            "Husky manages this repository's Git hooks, and would undo a change to {}: add `{by_hand}` to .husky/pre-commit instead, as {DOCS} shows",
            hook.display()
        );
    }
    let existing = match fs::read(&hook) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            write_hook(&hook, &fresh)?;
            return Ok(Installed::Created(hook));
        }
        Err(error) => {
            return Err(error).with_context(|| format!("failed to read {}", hook.display()));
        }
    };
    let Ok(text) = String::from_utf8(existing) else {
        if options.force {
            return replace("was a program");
        }
        bail!(
            "{} is a program, not a script gdsuite can add to: run `{by_hand}` from it, or pass --force to replace it (it is kept as {}). See {DOCS}",
            hook.display(),
            backup.display()
        );
    };
    if let Some(updated) = replace_block(&text, &block) {
        if updated != text {
            write_hook(&hook, &updated)?;
        }
        make_executable(&hook)?;
        return Ok(Installed::Updated(hook));
    }
    if text.contains(LEGACY_MARKER) {
        write_hook(&hook, &fresh)?;
        return Ok(Installed::Updated(hook));
    }
    if let Some(manager) = hook_manager(&text) {
        if options.force {
            return replace("was another tool's");
        }
        bail!(
            "{manager} manages this repository's Git hooks, and would undo a change to {}: add `{by_hand}` to its configuration instead, as {DOCS} shows, or pass --force to replace its hook",
            hook.display()
        );
    }
    if !is_executable(&hook) {
        return replace("was not executable, so Git ignored it");
    }
    let Some((first_line, rest)) = shell_script(&text) else {
        if options.force {
            return replace("was not a shell script");
        }
        bail!(
            "{} is not a shell script, so gdsuite can't add to it: run `{by_hand}` from it, or pass --force to replace it (it is kept as {}). See {DOCS}",
            hook.display(),
            backup.display()
        );
    };
    if !backup.exists() {
        fs::copy(&hook, &backup)
            .with_context(|| format!("failed to back up {}", hook.display()))?;
    }
    write_hook(&hook, &format!("{first_line}{block}{rest}"))?;
    Ok(Installed::Added { hook, backup })
}

/// Removes gdsuite's block from the hook, and the hook when nothing else is
/// left in it.
pub fn uninstall(context: &ProjectContext) -> Result<Uninstalled> {
    let hook = repository(&context.root)?.hook;
    let Ok(text) = fs::read_to_string(&hook) else {
        return Ok(Uninstalled::NotInstalled(hook));
    };
    let Some(rest) = replace_block(&text, "") else {
        if text.contains(LEGACY_MARKER) {
            fs::remove_file(&hook)
                .with_context(|| format!("failed to remove {}", hook.display()))?;
            return Ok(Uninstalled::Removed(hook));
        }
        return Ok(Uninstalled::NotInstalled(hook));
    };
    let only_shebang = rest
        .lines()
        .all(|line| line.trim().is_empty() || line.starts_with("#!"));
    if only_shebang {
        fs::remove_file(&hook).with_context(|| format!("failed to remove {}", hook.display()))?;
        return Ok(Uninstalled::Removed(hook));
    }
    fs::write(&hook, rest).with_context(|| format!("failed to write {}", hook.display()))?;
    Ok(Uninstalled::Edited(hook))
}

/// Whether Husky keeps the repository's hooks, in `core.hooksPath`: a change
/// to its hook files is undone the next time it installs them.
fn in_husky(hook: &Path) -> bool {
    hook.components()
        .any(|part| part.as_os_str().to_string_lossy().contains(".husky"))
}

/// The tool that wrote the hook `text`, when one did: changing it by hand is
/// undone the next time that tool installs it.
fn hook_manager(text: &str) -> Option<&'static str> {
    if text.contains("pre-commit.com") || text.contains("pre_commit") {
        Some("pre-commit")
    } else if text.contains("lefthook") {
        Some("Lefthook")
    } else {
        None
    }
}

/// `text` split after its first line, when it is a shell script (`#!/bin/sh`,
/// `#!/usr/bin/env bash`...).
fn shell_script(text: &str) -> Option<(&str, &str)> {
    let end = text.find('\n').map_or(text.len(), |index| index + 1);
    let first = &text[..end];
    let interpreter = first
        .strip_prefix("#!")?
        .split_whitespace()
        .collect::<Vec<_>>();
    let program = match interpreter.as_slice() {
        [env, program, ..] if env.ends_with("/env") => *program,
        [program, ..] => program.rsplit('/').next().unwrap_or(program),
        [] => return None,
    };
    if !["sh", "bash", "dash", "zsh", "ksh", "ash"].contains(&program) {
        return None;
    }
    // A first line without a line break: the block goes after it all the same.
    if !first.ends_with('\n') {
        return None;
    }
    Some((first, &text[end..]))
}

/// `text` with gdsuite's block replaced by `block`; `None` when it has none.
fn replace_block(text: &str, block: &str) -> Option<String> {
    let start = text.find(BEGIN)?;
    let start = text[..start].rfind('\n').map_or(0, |index| index + 1);
    let end = start + text[start..].find(END)?;
    let end = text[end..]
        .find('\n')
        .map_or(text.len(), |index| end + index + 1);
    Some(format!("{}{block}{}", &text[..start], &text[end..]))
}

/// The command the hook runs, as a person would type it from the
/// repository's root.
fn run_command(prefix: &str, command: &str) -> String {
    let mut line = String::from("gdsuite");
    if !prefix.is_empty() {
        line += &format!(" --project-root {}", quote(prefix.trim_end_matches('/')));
    }
    format!("{line} {command}")
}

/// gdsuite's lines in the hook. Git runs a pre-commit hook from the
/// repository's root. The hook runs the gdsuite the project uses (the link
/// `gdsuite setup` keeps in `.gdsuite/bin`), else the one on the PATH, else
/// the one that installed the hook.
fn block(prefix: &str, command: &str) -> String {
    let project = if prefix.is_empty() {
        ".".to_string()
    } else {
        prefix.trim_end_matches('/').to_string()
    };
    let link = format!("{prefix}.gdsuite/bin/gdsuite");
    let this = std::env::current_exe()
        .ok()
        .map(|path| shell_path(&process::normalize_windows_path(&path)))
        .unwrap_or_default();
    format!(
        "{BEGIN}
# Runs `gdsuite {command}` before each commit.
# `gdsuite hook uninstall` removes these lines; `git commit --no-verify`
# skips them once. See {DOCS}
gdsuite_hook() {{
\tfor gdsuite in {link} {link_exe} gdsuite {this}; do
\t\tcase $gdsuite in
\t\t*/*) [ -f \"$gdsuite\" ] && [ -x \"$gdsuite\" ] || continue ;;
\t\t*) command -v \"$gdsuite\" >/dev/null 2>&1 || continue ;;
\t\tesac
\t\t\"$gdsuite\" --project-root {project} {command}
\t\treturn
\tdone
\techo 'gdsuite pre-commit hook: gdsuite was not found. Install it, or commit with --no-verify.' >&2
\treturn 1
}}
gdsuite_hook || exit $?
{END}
",
        link = quote(&link),
        link_exe = quote(&format!("{link}.exe")),
        this = quote(&this),
        project = quote(&project),
    )
}

/// A path as Git's `sh` reads it, on Windows too: forward slashes.
fn shell_path(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

/// `text` in single quotes, for `sh`.
fn quote(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

fn write_hook(hook: &Path, text: &str) -> Result<()> {
    if let Some(parent) = hook.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("failed to create {}", parent.display()))?;
    }
    fs::write(hook, text).with_context(|| format!("failed to write {}", hook.display()))?;
    make_executable(hook)
}

#[cfg(unix)]
fn is_executable(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt as _;
    fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(_path: &Path) -> bool {
    // Git for Windows runs a hook whatever its permissions.
    true
}

#[cfg(unix)]
fn make_executable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt as _;
    let mut permissions = fs::metadata(path)
        .with_context(|| format!("failed to read {}", path.display()))?
        .permissions();
    // Executable by whoever can read it.
    permissions.set_mode(permissions.mode() | ((permissions.mode() & 0o444) >> 2));
    fs::set_permissions(path, permissions)
        .with_context(|| format!("failed to make {} executable", path.display()))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> Result<()> {
    Ok(())
}

// ---------------------------------------------------------------------------
// `gdsuite hook run`

/// What stops the commit, as in `gdsuite check`: the level of `fail_on` of
/// formatting and lint, but the problems the baseline has.
pub struct Gate {
    pub fmt: FailOn,
    pub lint: FailOn,
    pub baseline: baseline::Gate,
}

/// What `gdsuite hook run` found.
#[derive(Default)]
pub struct RunReport {
    /// The staged scripts it checked.
    pub checked: usize,
    /// Scripts it formatted or fixed, and staged again.
    pub fixed: Vec<String>,
    /// Problems in the staged scripts that stop the commit, one line each.
    pub problems: Vec<String>,
    /// Problems below the level of `fail_on`, which don't stop it.
    pub warnings: Vec<String>,
    /// Scripts gdsuite could not read, such as with a syntax error. Godot
    /// reports those; they don't stop the commit.
    pub notes: Vec<String>,
    /// Staged scripts with other changes that are not staged: they are not
    /// fixed, as fixing them would stage those changes too.
    pub not_fixed: Vec<String>,
    /// Whether problems could be fixed with `gdsuite check --fix`.
    pub fixable: bool,
}

/// Formats and lints the GDScript files staged for the commit, under the
/// project's root, as `gdsuite check` would. Unless `check_only`, the files
/// with no unstaged changes are fixed and staged again first. What is
/// checked is what the commit records: the staged text.
pub fn run(
    context: &ProjectContext,
    gdtidy: &Path,
    check_only: bool,
    gate: &mut Gate,
) -> Result<RunReport> {
    let git = Git::new(&context.root);
    let staged = git.paths(&[
        "diff",
        "--cached",
        "--name-only",
        "-z",
        "--diff-filter=ACMR",
        "--relative",
        "--",
        "*.gd",
    ])?;
    let excludes = Excludes::read(context);
    let staged: Vec<Script> = staged
        .into_iter()
        .filter(|path| !skipped_by_walk(&context.root, path))
        .map(|path| Script {
            fmt: !excludes.fmt.excludes(&path),
            lint: !excludes.lint.excludes(&path),
            path,
        })
        .filter(|script| script.fmt || script.lint)
        .collect();
    let mut report = RunReport {
        checked: staged.len(),
        ..RunReport::default()
    };
    if staged.is_empty() {
        return Ok(report);
    }

    if !check_only {
        let mut args = vec!["diff", "--name-only", "-z", "--relative", "--"];
        args.extend(staged.iter().map(|script| script.path.as_str()));
        let unstaged = git.paths(&args)?;
        let (fixable, partial): (Vec<&Script>, Vec<&Script>) = staged
            .iter()
            .partition(|script| !unstaged.contains(&script.path));
        report.not_fixed = partial.iter().map(|script| script.path.clone()).collect();
        report.fixed = fix(context, &git, gdtidy, &fixable)?;
    }

    for script in &staged {
        let text = git.bytes(&["show", &format!(":./{}", script.path)])?;
        if script.fmt {
            check_format(context, gdtidy, script, &text, gate, &mut report)?;
        }
        if script.lint {
            check_lint(context, gdtidy, script, &text, gate, &mut report)?;
        }
    }
    Ok(report)
}

struct Script {
    /// From the project's root, with forward slashes.
    path: String,
    fmt: bool,
    lint: bool,
}

/// Fixes what lint can fix safely, then formats, in the working tree, and
/// stages the scripts that changed. Returns them.
fn fix(
    context: &ProjectContext,
    git: &Git,
    gdtidy: &Path,
    scripts: &[&Script],
) -> Result<Vec<String>> {
    let before: Vec<(String, Vec<u8>)> = scripts
        .iter()
        .filter_map(|script| {
            let text = fs::read(context.root.join(&script.path)).ok()?;
            Some((script.path.clone(), text))
        })
        .collect();
    let run = |mut args: Vec<String>, wanted: &dyn Fn(&Script) -> bool| -> Result<()> {
        let paths: Vec<String> = scripts
            .iter()
            .filter(|script| wanted(script))
            .map(|script| script.path.clone())
            .collect();
        if paths.is_empty() {
            return Ok(());
        }
        args.extend(paths);
        // What is left to fix, or a file gdtidy can't read (a syntax
        // error), the check below reports.
        process::run(gdtidy, &args, &context.root)?;
        Ok(())
    };
    let args = |list: &[&str]| list.iter().map(ToString::to_string).collect::<Vec<_>>();
    run(args(&["lint", "--format", "json", "--fix"]), &|s| s.lint)?;
    run(args(&["fmt", "--format", "json"]), &|s| s.fmt)?;
    let changed: Vec<String> = before
        .into_iter()
        .filter(|(path, text)| fs::read(context.root.join(path)).ok().as_ref() != Some(text))
        .map(|(path, _)| path)
        .collect();
    if !changed.is_empty() {
        let mut add = vec!["add", "--"];
        add.extend(changed.iter().map(String::as_str));
        git.output(&add)?;
        // `git commit FILE` commits a temporary index, and then makes the
        // index the one in index.lock, which has the files as they were:
        // they are staged there too, or the next commit would undo the fix.
        if let Some(index) = git.temporary_index_lock() {
            git.with_index(index).output(&add)?;
        }
    }
    Ok(changed)
}

fn check_format(
    context: &ProjectContext,
    gdtidy: &Path,
    script: &Script,
    text: &[u8],
    gate: &mut Gate,
    report: &mut RunReport,
) -> Result<()> {
    let args = ["fmt", "--check", "-"].map(String::from);
    let output = process::run_with_stdin(gdtidy, &args, &context.root, text.to_vec())?;
    match output.status.code() {
        Some(0) => {}
        Some(1) => {
            let line = format!("{}: would be reformatted", script.path);
            // An unformatted script is a warning, as in `gdsuite check`.
            if gate.baseline.is_old_unformatted_text(&script.path, text) {
            } else if gate.fmt.fails("warning") {
                report.problems.push(line);
                report.fixable = true;
            } else {
                report.warnings.push(line);
            }
        }
        _ => {
            // gdtidy prints `<stdin>:line:column: skipped: why`.
            let why = output
                .stderr
                .lines()
                .find(|line| !line.trim().is_empty())
                .map(|line| line.trim_start_matches("<stdin>").to_string())
                .unwrap_or_else(|| {
                    format!(": gdtidy {}", process::describe_exit(output.status.code()))
                });
            report.notes.push(format!("{}{why}", script.path));
        }
    }
    Ok(())
}

fn check_lint(
    context: &ProjectContext,
    gdtidy: &Path,
    script: &Script,
    text: &[u8],
    gate: &mut Gate,
    report: &mut RunReport,
) -> Result<()> {
    #[derive(Deserialize)]
    struct Report {
        diagnostics: Vec<Diagnostic>,
    }
    #[derive(Deserialize)]
    struct Diagnostic {
        path: String,
        line: usize,
        column: usize,
        severity: String,
        rule: String,
        message: String,
        #[serde(default)]
        fixable: bool,
    }
    let args = [
        "lint",
        "--format",
        "json",
        "-",
        "--stdin-filename",
        &script.path,
    ]
    .map(String::from);
    let output = process::run_with_stdin(gdtidy, &args, &context.root, text.to_vec())?;
    let Ok(lint) = serde_json::from_str::<Report>(&output.stdout) else {
        let why = output
            .stderr
            .lines()
            .rfind(|line| !line.trim().is_empty())
            .unwrap_or("gdtidy could not lint it");
        bail!("{}: {why}", script.path);
    };
    let staged = String::from_utf8_lossy(text);
    let lines = staged.lines().collect::<Vec<_>>();
    for d in lint.diagnostics {
        let line = lines.get(d.line.wrapping_sub(1)).copied().unwrap_or("");
        if gate
            .baseline
            .is_old_text("lint", &d.path, line, &d.rule, &d.severity)
        {
            continue;
        }
        let text = format!(
            "{}:{}:{}: {}[{}]: {}",
            d.path, d.line, d.column, d.severity, d.rule, d.message
        );
        if gate.lint.fails(&d.severity) {
            report.fixable |= d.fixable;
            report.problems.push(text);
        } else {
            report.warnings.push(text);
        }
    }
    Ok(())
}

/// Whether gdtidy leaves `path` out when it looks through the project, as
/// `gdsuite check` does: under a hidden folder, `addons`, a folder with a
/// `.gdignore`, or another Godot project.
fn skipped_by_walk(root: &Path, path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    let mut folder = root.to_path_buf();
    for name in &parts[..parts.len().saturating_sub(1)] {
        folder.push(name);
        if name.starts_with('.')
            || *name == "addons"
            || folder.join(".gdignore").exists()
            || folder.join("project.godot").exists()
        {
            return true;
        }
    }
    false
}

/// The `exclude` lists of `[lint]` and `[fmt]` in the project's settings:
/// gdsuite.toml, or gdtidy.toml when gdsuite.toml has neither section.
#[derive(Default)]
struct Excludes {
    lint: Exclude,
    fmt: Exclude,
}

#[derive(Default)]
struct Exclude(Vec<String>);

impl Excludes {
    fn read(context: &ProjectContext) -> Self {
        let table = |path: &Path| -> Option<toml::Table> {
            fs::read_to_string(path).ok()?.parse::<toml::Table>().ok()
        };
        let has_sections =
            |table: &toml::Table| table.contains_key("lint") || table.contains_key("fmt");
        let settings = table(&context.config_path)
            .filter(has_sections)
            .or_else(|| table(&context.root.join("gdtidy.toml")));
        let Some(settings) = settings else {
            return Self::default();
        };
        let list = |section: &str| {
            Exclude(
                settings
                    .get(section)
                    .and_then(|value| value.get("exclude"))
                    .and_then(|value| value.as_array())
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(ToString::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
            )
        };
        Self {
            lint: list("lint"),
            fmt: list("fmt"),
        }
    }
}

impl Exclude {
    /// As gdtidy reads `exclude`: like `.gitignore`, a name alone matches a
    /// folder at any depth, and a path (`tools/gen`, `/reports`) is from the
    /// project's root.
    fn excludes(&self, path: &str) -> bool {
        let parts: Vec<&str> = path.split('/').collect();
        let folders = &parts[..parts.len().saturating_sub(1)];
        self.0.iter().any(|entry| {
            let entry = entry.trim_end_matches('/');
            match entry.strip_prefix('/') {
                None if !entry.contains('/') => folders.contains(&entry),
                rooted => {
                    let entry = rooted.unwrap_or(entry);
                    path == entry || path.starts_with(&format!("{entry}/"))
                }
            }
        })
    }
}

/// Runs git in the project's folder. Git gives a hook the paths of the index
/// and repository, sometimes from the repository's root, where the hook
/// starts: those are made absolute, as git runs in the project's folder.
struct Git {
    cwd: PathBuf,
    env: Vec<(&'static str, OsString)>,
}

impl Git {
    fn new(cwd: &Path) -> Self {
        let here = std::env::current_dir().unwrap_or_default();
        let env = [
            "GIT_INDEX_FILE",
            "GIT_DIR",
            "GIT_WORK_TREE",
            "GIT_COMMON_DIR",
        ]
        .into_iter()
        .filter_map(|name| {
            let value = PathBuf::from(std::env::var_os(name)?);
            let value = if value.is_absolute() {
                value
            } else {
                here.join(value)
            };
            Some((name, value.into_os_string()))
        })
        .collect();
        Self {
            cwd: cwd.to_path_buf(),
            env,
        }
    }

    /// The index `git commit FILE` makes the index after the commit, when
    /// it is the one committing: it runs the hook on a temporary index,
    /// `next-index-*.lock`, beside it.
    fn temporary_index_lock(&self) -> Option<PathBuf> {
        let (_, index) = self
            .env
            .iter()
            .find(|(name, _)| *name == "GIT_INDEX_FILE")?;
        let index = Path::new(index);
        let name = index.file_name()?.to_string_lossy();
        if !name.starts_with("next-index") {
            return None;
        }
        Some(index.with_file_name("index.lock")).filter(|lock| lock.is_file())
    }

    fn with_index(&self, index: PathBuf) -> Self {
        let mut env: Vec<_> = self
            .env
            .iter()
            .filter(|(name, _)| *name != "GIT_INDEX_FILE")
            .cloned()
            .collect();
        env.push(("GIT_INDEX_FILE", index.into_os_string()));
        Self {
            cwd: self.cwd.clone(),
            env,
        }
    }

    fn bytes(&self, args: &[&str]) -> Result<Vec<u8>> {
        let output = Command::new("git")
            .args(args)
            .current_dir(&self.cwd)
            .envs(self.env.iter().map(|(name, value)| (name, value)))
            .stdin(Stdio::null())
            .output()
            .context("failed to run git; is it installed?")?;
        if !output.status.success() {
            bail!(
                "`git {}` failed: {}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr).trim()
            );
        }
        Ok(output.stdout)
    }

    fn output(&self, args: &[&str]) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes(args)?).into_owned())
    }

    /// The NUL-separated paths `args` prints, with `-z`.
    fn paths(&self, args: &[&str]) -> Result<Vec<String>> {
        Ok(self
            .output(args)?
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(ToString::to_string)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_block_goes_after_a_shell_scripts_first_line() {
        assert_eq!(
            shell_script("#!/bin/sh\necho hi\n"),
            Some(("#!/bin/sh\n", "echo hi\n"))
        );
        assert_eq!(
            shell_script("#!/usr/bin/env bash\nnpm test\n"),
            Some(("#!/usr/bin/env bash\n", "npm test\n"))
        );
        assert_eq!(shell_script("#!/usr/bin/env python3\nprint()\n"), None);
        assert_eq!(shell_script("echo no shebang\n"), None);
    }

    #[test]
    fn the_block_is_replaced_and_removed_whole() {
        let hook = format!("#!/bin/sh\n{}echo theirs\n", block("", "check --changed"));
        let updated = replace_block(&hook, &block("game/", "hook run --check-only")).unwrap();
        assert!(updated.contains("--project-root 'game' hook run --check-only"));
        assert!(updated.ends_with("echo theirs\n"));
        assert_eq!(
            replace_block(&updated, "").unwrap(),
            "#!/bin/sh\necho theirs\n"
        );
        assert_eq!(replace_block("#!/bin/sh\necho theirs\n", ""), None);
    }

    #[test]
    fn excludes_read_like_gdtidy() {
        let exclude = Exclude(vec!["generated".into(), "/tools/gen".into()]);
        assert!(exclude.excludes("a/generated/x.gd"));
        assert!(exclude.excludes("tools/gen/x.gd"));
        assert!(!exclude.excludes("src/tools/gen/x.gd"));
        assert!(!exclude.excludes("generated.gd"));
    }

    #[test]
    fn quotes_survive_the_shell() {
        assert_eq!(quote("it's"), r"'it'\''s'");
    }
}
