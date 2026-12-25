//! What Git knows of a scene: the commits that changed it, its text in one of
//! them, and the scenes that differ from the last commit. Read only.

use std::path::Path;
use std::process::Command;

/// The commits listed at most.
const COMMITS: usize = 200;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Version {
    pub(crate) commit: String,
    /// The path of the scene in that commit, from the top of the repository.
    pub(crate) path: String,
    pub(crate) date: String,
    pub(crate) subject: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct History {
    /// The last commit first.
    pub(crate) versions: Vec<Version>,
    /// The scenes of the project that differ from the last commit.
    pub(crate) changed: Vec<String>,
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        // Nothing of the project runs, and nothing of the repository is written.
        .args(["--no-pager", "-c", "core.fsmonitor=false", "-c", "core.quotepath=off", "-c", "log.showSignature=false"])
        .args(args)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| format!("Git ne démarre pas. {error}"))?;
    if output.status.success() {
        return Ok(String::from_utf8_lossy(&output.stdout).into_owned());
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Err(if error.contains("not a git repository") { "Ce projet n’est pas dans un dépôt Git.".into() } else { format!("Git : {}", error.trim()) })
}

pub(crate) fn history(root: &Path, scene: &str) -> Result<History, String> {
    git(root, &["rev-parse", "--git-dir"])?;
    // A repository without a commit has no history yet.
    if git(root, &["rev-parse", "--verify", "--quiet", "HEAD"]).is_err() {
        return Ok(History::default());
    }
    let count = format!("-n{COMMITS}");
    let log = git(root, &["log", "--follow", "--name-only", &count, "--date=format:%d/%m/%Y %H:%M", "--format=%x1e%H%x1f%cd%x1f%s", "--", scene])?;
    let changed = git(root, &["diff", "--name-only", "--no-ext-diff", "--relative", "--diff-filter=d", "HEAD", "--", "*.tscn"])?;
    Ok(History { versions: versions(&log), changed: changed.lines().map(str::to_owned).collect() })
}

fn versions(log: &str) -> Vec<Version> {
    let version = |entry: &str| {
        let (head, files) = entry.split_once('\n')?;
        let mut fields = head.split('\x1f');
        let path = files.lines().find(|line| !line.is_empty())?;
        Some(Version { commit: fields.next()?.into(), date: fields.next()?.into(), subject: fields.next()?.into(), path: path.into() })
    };
    log.split('\x1e').filter_map(version).collect()
}

pub(crate) fn text(root: &Path, version: &Version) -> Result<String, String> {
    git(root, &["show", "--no-textconv", &format!("{}:{}", version.commit, version.path)])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_a_scene_through_its_new_name() {
        let folder = tempfile::tempdir().unwrap();
        let root = folder.path().join("game");
        std::fs::create_dir(&root).unwrap();
        assert_eq!(history(&root, "a.tscn"), Err("Ce projet n’est pas dans un dépôt Git.".into()));
        let run = |args: &[&str]| git(folder.path(), &[&["-c", "user.name=test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false"], args].concat()).unwrap();
        run(&["init", "-q"]);
        assert_eq!(history(&root, "a.tscn"), Ok(History::default()));
        std::fs::write(root.join("a.tscn"), "one\ntwo\nthree\nfour\n").unwrap();
        run(&["add", "."]);
        run(&["commit", "-qm", "Première"]);
        run(&["mv", "game/a.tscn", "game/été.tscn"]);
        run(&["commit", "-qm", "Renommée"]);
        std::fs::write(root.join("été.tscn"), "changed\n").unwrap();
        let found = history(&root, "été.tscn").unwrap();
        let shown: Vec<_> = found.versions.iter().map(|version| (version.subject.as_str(), version.path.as_str())).collect();
        assert_eq!(shown, [("Renommée", "game/été.tscn"), ("Première", "game/a.tscn")]);
        assert_eq!(found.changed, ["été.tscn"]);
        assert_eq!(text(&root, &found.versions[1]).unwrap(), "one\ntwo\nthree\nfour\n");
    }
}
