//! The Git pre-commit hook, end to end: real Git repositories, real commits,
//! and the gdtidy built into gdsuite.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Output,
};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

const FORMATTED: &str = "extends Node\n\n\nfunc g() -> void:\n\tpass\n";
const UNFORMATTED: &str = "extends Node\nfunc g( ) -> void:\n\tpass\n";

struct Repo {
    _dir: TempDir,
    /// The repository's root.
    root: PathBuf,
    /// The Godot project, in `game/`.
    project: PathBuf,
}

impl Repo {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("repo");
        let project = root.join("game");
        fs::create_dir_all(&project).unwrap();
        fs::write(project.join("project.godot"), "[application]\n").unwrap();
        let repo = Self {
            _dir: dir,
            root,
            project,
        };
        repo.git(&["init", "-q"]);
        repo.git(&["config", "user.email", "test@example.com"]);
        repo.git(&["config", "user.name", "Test"]);
        repo.git(&["config", "core.autocrlf", "false"]);
        repo.write("game/base.gd", FORMATTED);
        repo.git(&["add", "-A"]);
        repo.git(&["commit", "-q", "-m", "base"]);
        repo
    }

    fn git_output(&self, args: &[&str]) -> Output {
        // The installed hook searches PATH before its installer path.
        let executable = assert_cmd::cargo::cargo_bin("gdsuite");
        let system_paths = std::env::var_os("PATH").unwrap_or_default();
        let test_path = std::env::join_paths(
            std::iter::once(executable.parent().unwrap().to_path_buf())
                .chain(std::env::split_paths(&system_paths)),
        )
        .unwrap();
        std::process::Command::new("git")
            .args(args)
            .env("PATH", test_path)
            .current_dir(&self.root)
            .output()
            .unwrap()
    }

    fn git(&self, args: &[&str]) -> String {
        let output = self.git_output(args);
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.root.join(path)).unwrap()
    }

    fn hook(&self) -> PathBuf {
        self.root.join(".git/hooks/pre-commit")
    }

    fn gdsuite(&self) -> Command {
        let mut command = Command::cargo_bin("gdsuite").unwrap();
        command
            .current_dir(&self.root)
            .arg("--project-root")
            .arg(&self.project);
        command
    }

    /// The hook that fixes, formats and lints the staged scripts.
    fn install(&self) {
        self.gdsuite()
            .args(["hook", "install", "--staged"])
            .assert()
            .success();
    }
}

#[cfg(unix)]
fn set_executable(path: &Path) {
    use std::os::unix::fs::PermissionsExt as _;
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

#[cfg(not(unix))]
fn set_executable(_path: &Path) {}

#[test]
fn check_changed_limits_checks_and_fixes_to_changed_scripts() {
    let repo = Repo::new();
    repo.write(
        "game/gdsuite.toml",
        "[check]\nsteps = [\"fmt\", \"health\"]\nfail_on = \"warning\"\n",
    );
    repo.write("game/untouched.gd", UNFORMATTED);
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-q", "-m", "unformatted baseline"]);

    repo.write("game/staged.gd", UNFORMATTED);
    repo.git(&["add", "game/staged.gd"]);
    repo.write("game/base.gd", UNFORMATTED);
    repo.write("game/new.gd", UNFORMATTED);
    repo.gdsuite()
        .args(["check", "--changed"])
        .assert()
        .code(12)
        .stdout(predicate::str::contains("staged.gd"))
        .stdout(predicate::str::contains("base.gd"))
        .stdout(predicate::str::contains("new.gd"))
        .stdout(predicate::str::contains("untouched.gd").not());
    assert_eq!(repo.read("game/new.gd"), UNFORMATTED);

    repo.gdsuite()
        .args(["check", "--changed", "--fix"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Formatting check passed"))
        .stdout(predicate::str::contains("skipped with --changed"));
    assert_eq!(repo.read("game/untouched.gd"), UNFORMATTED);
    assert_eq!(repo.read("game/new.gd"), FORMATTED);
    assert!(!repo.project.join("reports/code-health").exists());
}

#[test]
fn a_commit_formats_its_scripts_and_stages_them_again() {
    let repo = Repo::new();
    repo.install();
    repo.write("game/player.gd", UNFORMATTED);
    repo.git(&["add", "game/player.gd"]);

    let commit = repo.git_output(&["commit", "-q", "-m", "player"]);

    assert!(commit.status.success(), "{commit:?}");
    assert_eq!(repo.git(&["show", "HEAD:game/player.gd"]), FORMATTED);
    assert_eq!(repo.read("game/player.gd"), FORMATTED);
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn a_lint_error_stops_the_commit_and_a_warning_does_not() {
    let repo = Repo::new();
    repo.install();
    let warning = "extends Node\n\n\nfunc g() -> void:\n\tvar Speed := 1\n\tprint(Speed)\n";
    repo.write("game/warning.gd", warning);
    repo.git(&["add", "game/warning.gd"]);
    let commit = repo.git_output(&["commit", "-q", "-m", "warning"]);
    assert!(commit.status.success(), "{commit:?}");
    let stderr = String::from_utf8_lossy(&commit.stderr);
    assert!(
        stderr.contains("warning[function-variable-name]"),
        "{stderr}"
    );

    repo.write(
        "game/player.gd",
        "extends Node\n\n\nfunc g() -> void:\n\tvar speed := 1\n\tspeed = speed\n",
    );
    repo.git(&["add", "game/player.gd"]);

    let commit = repo.git_output(&["commit", "-q", "-m", "player"]);

    assert!(!commit.status.success());
    let stderr = String::from_utf8_lossy(&commit.stderr);
    assert!(stderr.contains("player.gd:6:"), "{stderr}");
    assert!(stderr.contains("error[self-assignment]"), "{stderr}");
    assert!(stderr.contains("--no-verify"), "{stderr}");
    assert_eq!(repo.git(&["rev-list", "--count", "HEAD"]).trim(), "2");
}

#[test]
fn a_script_with_unstaged_changes_is_checked_not_fixed() {
    let repo = Repo::new();
    repo.install();
    // Unformatted, a script is a warning: it stops a commit only with
    // `fail_on = "warning"`.
    repo.write("game/gdsuite.toml", "[check]\nfail_on = \"warning\"\n");
    repo.git(&["add", "game/gdsuite.toml"]);
    repo.git(&["commit", "-q", "--no-verify", "-m", "settings"]);
    repo.write("game/player.gd", UNFORMATTED);
    repo.git(&["add", "game/player.gd"]);
    repo.write("game/player.gd", &format!("{UNFORMATTED}# not staged\n"));

    let commit = repo.git_output(&["commit", "-q", "-m", "player"]);

    assert!(!commit.status.success());
    let stderr = String::from_utf8_lossy(&commit.stderr);
    assert!(
        stderr.contains("player.gd: would be reformatted"),
        "{stderr}"
    );
    assert!(stderr.contains("not staged"), "{stderr}");
    // Nothing was changed or staged.
    assert_eq!(
        repo.read("game/player.gd"),
        format!("{UNFORMATTED}# not staged\n")
    );
    assert_eq!(repo.git(&["show", ":game/player.gd"]), UNFORMATTED);
}

#[test]
fn check_only_changes_nothing() {
    let repo = Repo::new();
    repo.write("game/player.gd", UNFORMATTED);
    repo.git(&["add", "game/player.gd"]);

    repo.gdsuite()
        .args(["hook", "run", "--check-only"])
        .assert()
        .success()
        .stderr(predicate::str::contains("player.gd: would be reformatted"));
    repo.write("game/gdsuite.toml", "[check]\nfail_on = \"warning\"\n");
    repo.gdsuite()
        .args(["hook", "run", "--check-only"])
        .assert()
        .code(12)
        .stderr(predicate::str::contains("player.gd: would be reformatted"));

    assert_eq!(repo.read("game/player.gd"), UNFORMATTED);
}

#[test]
fn committing_named_files_keeps_the_fix_in_the_index() {
    let repo = Repo::new();
    repo.install();
    repo.write(
        "game/base.gd",
        &format!("{FORMATTED}func h( ) -> void:\n\tpass\n"),
    );

    // `git commit FILE` commits through a temporary index.
    let commit = repo.git_output(&["commit", "-q", "-m", "h", "game/base.gd"]);

    assert!(commit.status.success(), "{commit:?}");
    assert_eq!(repo.git(&["status", "--porcelain"]), "");
}

#[test]
fn scripts_gdsuite_check_leaves_out_are_left_out() {
    let repo = Repo::new();
    repo.install();
    repo.write("game/addons/thing/thing.gd", UNFORMATTED);
    repo.write("game/generated/data.gd", UNFORMATTED);
    repo.write(
        "game/gdsuite.toml",
        "[lint]\nexclude = [\"generated\"]\n\n[fmt]\nexclude = [\"generated\"]\n",
    );
    // Outside the project.
    repo.write("tools/script.gd", UNFORMATTED);
    repo.git(&["add", "-A"]);

    let commit = repo.git_output(&["commit", "-q", "-m", "others"]);

    assert!(commit.status.success(), "{commit:?}");
    assert_eq!(repo.read("game/addons/thing/thing.gd"), UNFORMATTED);
    assert_eq!(repo.read("game/generated/data.gd"), UNFORMATTED);
    assert_eq!(repo.read("tools/script.gd"), UNFORMATTED);
}

#[test]
fn an_existing_hook_keeps_running_after_gdsuite() {
    let repo = Repo::new();
    let theirs = "#!/bin/sh\necho theirs > hook-ran.txt\n";
    fs::write(repo.hook(), theirs).unwrap();
    set_executable(&repo.hook());

    repo.gdsuite()
        .args(["hook", "install", "--staged"])
        .assert()
        .success()
        .stdout(predicate::str::contains("pre-commit.before-gdsuite"));
    // Installing again changes nothing.
    repo.install();

    let hook = fs::read_to_string(repo.hook()).unwrap();
    assert!(hook.starts_with("#!/bin/sh\n# >>> gdsuite"), "{hook}");
    assert_eq!(hook.matches(">>> gdsuite").count(), 1, "{hook}");
    assert!(hook.ends_with("echo theirs > hook-ran.txt\n"), "{hook}");
    assert_eq!(
        fs::read_to_string(repo.root.join(".git/hooks/pre-commit.before-gdsuite")).unwrap(),
        theirs
    );

    repo.write("game/player.gd", UNFORMATTED);
    repo.git(&["add", "game/player.gd"]);
    let commit = repo.git_output(&["commit", "-q", "-m", "player"]);
    assert!(commit.status.success(), "{commit:?}");
    assert!(repo.root.join("hook-ran.txt").exists());
    assert_eq!(repo.git(&["show", "HEAD:game/player.gd"]), FORMATTED);

    repo.gdsuite()
        .args(["hook", "uninstall"])
        .assert()
        .success()
        .stdout(predicate::str::contains("leaving the rest"));
    assert_eq!(fs::read_to_string(repo.hook()).unwrap(), theirs);
}

#[test]
fn uninstall_removes_a_hook_gdsuite_wrote() {
    let repo = Repo::new();
    repo.install();
    assert!(repo.hook().exists());

    repo.gdsuite()
        .args(["hook", "uninstall"])
        .assert()
        .success();
    assert!(!repo.hook().exists());

    repo.gdsuite()
        .args(["hook", "uninstall"])
        .assert()
        .success()
        .stdout(predicate::str::contains("nothing to remove"));
}

#[test]
fn a_hook_in_another_language_is_left_alone() {
    let repo = Repo::new();
    let theirs = "#!/usr/bin/env python3\nprint('theirs')\n";
    fs::write(repo.hook(), theirs).unwrap();
    set_executable(&repo.hook());

    repo.gdsuite()
        .args(["hook", "install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("gdsuite --project-root"));
    assert_eq!(fs::read_to_string(repo.hook()).unwrap(), theirs);

    // --force replaces it, and keeps it.
    repo.gdsuite()
        .args(["hook", "install", "--force"])
        .assert()
        .success();
    assert!(
        fs::read_to_string(repo.hook())
            .unwrap()
            .contains(">>> gdsuite")
    );
    assert_eq!(
        fs::read_to_string(repo.root.join(".git/hooks/pre-commit.before-gdsuite")).unwrap(),
        theirs
    );

    // Replaced again, the next hook is kept next to the first backup.
    fs::write(repo.hook(), theirs.replace("print", "print ")).unwrap();
    set_executable(&repo.hook());
    repo.gdsuite()
        .args(["hook", "install", "--force"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(repo.root.join(".git/hooks/pre-commit.before-gdsuite")).unwrap(),
        theirs
    );
    assert_eq!(
        fs::read_to_string(repo.root.join(".git/hooks/pre-commit.before-gdsuite.2")).unwrap(),
        theirs.replace("print", "print ")
    );
}

#[test]
fn the_hook_runs_check_changed_unless_asked_for_staged() {
    let repo = Repo::new();
    repo.gdsuite().args(["hook", "install"]).assert().success();
    let hook = fs::read_to_string(repo.hook()).unwrap();
    assert!(
        hook.contains("--project-root 'game' check --changed\n"),
        "{hook}"
    );

    repo.gdsuite()
        .args(["hook", "install", "--staged", "--check-only"])
        .assert()
        .success();
    let hook = fs::read_to_string(repo.hook()).unwrap();
    assert!(
        hook.contains("--project-root 'game' hook run --check-only\n"),
        "{hook}"
    );
    assert_eq!(hook.matches(">>> gdsuite").count(), 1, "{hook}");
}

#[test]
fn the_hook_an_earlier_build_wrote_is_replaced_and_removed() {
    let repo = Repo::new();
    let old = "#!/bin/sh\n# Installed by `gdsuite hook install`: checks what the commit changes.\nexec gdsuite check --changed\n";
    fs::write(repo.hook(), old).unwrap();
    set_executable(&repo.hook());

    repo.install();
    let hook = fs::read_to_string(repo.hook()).unwrap();
    assert!(hook.contains("hook run"), "{hook}");
    assert!(!hook.contains("exec gdsuite"), "{hook}");
    assert!(
        !repo
            .root
            .join(".git/hooks/pre-commit.before-gdsuite")
            .exists()
    );

    fs::write(repo.hook(), old).unwrap();
    repo.gdsuite()
        .args(["hook", "uninstall"])
        .assert()
        .success();
    assert!(!repo.hook().exists());
}

#[test]
fn a_hook_manager_is_left_alone() {
    let repo = Repo::new();
    repo.git(&["config", "core.hooksPath", ".husky/_"]);

    repo.gdsuite()
        .args(["hook", "install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Husky"));
    assert!(!repo.root.join(".husky").exists());
}

#[test]
fn install_needs_a_git_repository() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("project.godot"), "").unwrap();
    Command::cargo_bin("gdsuite")
        .unwrap()
        .arg("--project-root")
        .arg(dir.path())
        .env("GIT_CEILING_DIRECTORIES", dir.path().parent().unwrap())
        .args(["hook", "install"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("git init"));
}

#[cfg(unix)]
#[test]
fn check_changed_compiles_dependents_of_deleted_scripts() {
    let repo = Repo::new();
    repo.write(
        "game/gdsuite.toml",
        "[check]\nsteps = [\"fmt\", \"lint\", \"compile\"]\n",
    );
    repo.write("game/user.gd", "const Base = preload(\"res://base.gd\")\n");
    repo.write(
        "game/main.tscn",
        "[gd_scene format=3]\n[ext_resource type=\"Script\" path=\"res://base.gd\" id=\"1\"]\n",
    );
    repo.write(
        "game/compiler",
        "#!/bin/sh\necho \"$@\" > targets\necho '{\"ok\": true, \"files_checked\": 2, \"errors\": 0, \"warnings\": 0}'\n",
    );
    let compiler = repo.project.join("compiler");
    set_executable(&compiler);
    repo.write(
        "game/.gdsuite/state/manifest.json",
        &serde_json::json!({
            "godot_exe": "/bin/false", "gdtest": "/bin/false", "gdhealth": "/bin/false",
            "gdtidy": "/bin/false", "gdcompile": compiler
        })
        .to_string(),
    );
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "add dependents"]);
    fs::remove_file(repo.project.join("base.gd")).unwrap();

    repo.gdsuite()
        .args(["check", "--changed"])
        .assert()
        .success();
    assert_eq!(
        repo.read("game/targets").trim(),
        "--format json --no-warnings main.tscn user.gd"
    );
}

#[test]
fn changed_only_selects_tests_of_deleted_scenes() {
    let repo = Repo::new();
    repo.write("game/main.tscn", "[gd_scene format=3]\n");
    repo.write(
        "game/test_main.gd",
        "const Main = preload(\"res://main.tscn\")\nfunc test_main():\n\tpass\n",
    );
    repo.git(&["add", "-A"]);
    repo.git(&["commit", "-qm", "add scene and test"]);
    repo.git(&["rm", "game/main.tscn"]);

    Command::cargo_bin("gdsuite")
        .unwrap()
        .current_dir(&repo.project)
        .args(["tool", "gdtest", "--list", "--changed-only", "test_main.gd"])
        .assert()
        .success()
        .stdout(predicate::str::contains("test_main"));
}

#[test]
fn a_warning_the_baseline_has_does_not_stop_the_commit() {
    let repo = Repo::new();
    repo.install();
    let warning = "extends Node\n\n\nfunc g() -> void:\n\tvar Speed := 1\n\tprint(Speed)\n";
    repo.write("game/player.gd", warning);
    repo.write(
        "game/gdsuite.toml",
        "[check]\nsteps = [\"fmt\", \"lint\"]\nfail_on = \"warning\"\n",
    );
    repo.gdsuite()
        .args(["check", "--update-baseline"])
        .assert()
        .success();
    repo.git(&["add", "-A"]);
    let commit = repo.git_output(&["commit", "-q", "-m", "player"]);
    assert!(commit.status.success(), "{commit:?}");

    // A new warning, on a new line, stops it.
    repo.write(
        "game/player.gd",
        &format!("{warning}\tvar Other := 2\n\tprint(Other)\n"),
    );
    repo.git(&["add", "game/player.gd"]);
    let commit = repo.git_output(&["commit", "-q", "-m", "other"]);
    assert!(!commit.status.success());
    let stderr = String::from_utf8_lossy(&commit.stderr);
    assert!(stderr.contains("\"Other\""), "{stderr}");
    assert!(!stderr.contains("\"Speed\""), "{stderr}");
}
