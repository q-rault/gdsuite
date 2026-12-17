//! Run the check pipeline with the bundled tools and a temporary project.

use std::{fs, path::Path};

use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::Value;
use tempfile::TempDir;

const UNFORMATTED: &str = "extends Node\nfunc BadName( ) -> void:\n\tpass\n";

fn project(config: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("project.godot"), "[application]\n").unwrap();
    // Unformatted, with a lint warning: both fail the check only with
    // `fail_on = "warning"`, which these tests mostly want.
    let config = config.replacen("[check]\n", "[check]\nfail_on = 'warning'\n", 1);
    fs::write(dir.path().join("gdsuite.toml"), config).unwrap();
    fs::write(dir.path().join("sample.gd"), UNFORMATTED).unwrap();
    dir
}

fn check(dir: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("gdsuite").unwrap();
    cmd.current_dir(dir.path()).arg("check");
    cmd
}

fn json_report(dir: &TempDir, args: &[&str], code: i32) -> Value {
    let result = check(dir)
        .args(args)
        .args(["--report", "json"])
        .assert()
        .code(code);
    serde_json::from_slice(&result.get_output().stdout).unwrap()
}

fn outcomes(report: &Value) -> Vec<(&str, &str)> {
    report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| {
            (
                step["name"].as_str().unwrap(),
                step["status"].as_str().unwrap(),
            )
        })
        .collect()
}

#[test]
fn all_continues_in_configured_order_and_prints_each_result() {
    let dir = project("[check]\nsteps = ['lint', 'fmt', 'health']\n");
    check(&dir)
        .assert()
        .code(12)
        .stdout(predicate::str::contains("Lint check failed"))
        .stdout(predicate::str::contains("Formatting issues").not());
    assert!(!dir.path().join("reports/code-health").exists());

    let result = check(&dir).arg("--all").assert().code(12);
    let text = std::str::from_utf8(&result.get_output().stdout).unwrap();
    let lint = text.find("warning[function-name]").unwrap();
    let fmt = text.find("sample.gd: would be reformatted").unwrap();
    let health = text.find("pass: Health checks passed").unwrap();
    assert!(lint < fmt && fmt < health, "{text}");
    assert!(
        !text.contains("compile") && !text.contains("Tests"),
        "{text}"
    );
}

#[test]
fn all_prints_and_saves_one_report_even_when_a_test_prints_to_stdout() {
    // Ask gdtest for its version so it prints to stdout without needing Godot.
    let dir = project(
        "[check]\nsteps = ['fmt', 'lint', 'test']\n[commands]\ndefault_test_target = '--version'\n[tools]\ngdtest_source = 'path:gdtest'\n",
    );
    write_manifest(dir.path());

    let report = json_report(&dir, &[], 12);
    assert_eq!(outcomes(&report), [("fmt", "failed")]);

    let result = check(&dir)
        .args(["--all", "--report", "json"])
        .assert()
        .code(12)
        .stderr(predicate::str::contains("gdtest "));
    let report: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(report["status"], "failed");
    assert_eq!(
        outcomes(&report),
        [("fmt", "failed"), ("lint", "failed"), ("test", "ok")]
    );
    assert_eq!(report["steps"][1]["findings"][0]["rule"], "function-name");
    for name in ["check", "latest"] {
        let saved = fs::read(dir.path().join(format!("reports/gdsuite/{name}.json"))).unwrap();
        assert_eq!(serde_json::from_slice::<Value>(&saved).unwrap(), report);
    }
}

fn write_manifest(root: &Path) {
    let state = root.join(".gdsuite/state");
    fs::create_dir_all(&state).unwrap();
    let manifest = serde_json::json!({
        "godot_exe": "",
        "gdtidy": "gdsuite tool gdtidy",
        "gdcompile": root.join("missing-gdcompile"),
        "gdtest": "gdsuite tool gdtest",
        "gdhealth": "gdsuite tool gdhealth",
    });
    fs::write(state.join("manifest.json"), manifest.to_string()).unwrap();
}

#[test]
fn all_keeps_tool_errors_and_later_findings_in_the_report() {
    let dir = project("[check]\nsteps = ['fmt', 'compile', 'lint']\n[reports]\ndefault = 'json'\n");
    write_manifest(dir.path());
    let result = check(&dir).arg("--all").assert().code(11);
    let report: Value = serde_json::from_slice(&result.get_output().stdout).unwrap();
    assert_eq!(report["status"], "failed");
    assert_eq!(
        outcomes(&report),
        [("fmt", "failed"), ("compile", "failed"), ("lint", "failed")]
    );
    assert!(
        report["steps"][1]["summary"]
            .as_str()
            .unwrap()
            .contains("missing-gdcompile")
    );
}

#[test]
fn a_tool_error_during_fix_stops_only_the_default_run() {
    let dir = project("[check]\nsteps = ['fmt', 'health']\n");
    fs::write(dir.path().join("gdtidy.toml"), "[broken\n").unwrap();
    let report = json_report(&dir, &["--fix"], 11);
    assert_eq!(outcomes(&report), [("fix", "failed")]);
    let report = json_report(&dir, &["--fix", "--all"], 11);
    assert_eq!(
        outcomes(&report),
        [("fix", "failed"), ("fmt", "failed"), ("health", "ok")]
    );
    assert!(
        report["steps"][0]["summary"]
            .as_str()
            .unwrap()
            .contains("gdtidy.toml")
    );
}

#[test]
fn all_succeeds_after_fixing_the_only_configured_check() {
    let dir = project("[check]\nsteps = ['fmt']\n");
    let report = json_report(&dir, &["--all", "--fix"], 0);
    assert_eq!(report["status"], "ok");
    assert_eq!(outcomes(&report), [("fix", "ok"), ("fmt", "ok")]);
    assert_eq!(report["steps"][0]["summary"], "formatted 1 file");
}

#[test]
fn changed_fixes_only_changed_files_and_all_keeps_the_skips() {
    let dir = project("[check]\nsteps = ['lint', 'fmt', 'health']\n");
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(dir.path())
            .args(args)
            .assert()
            .success();
    };
    git(&["init", "-q"]);
    git(&["add", "."]);
    git(&[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@example.com",
        "commit",
        "-qm",
        "base",
    ]);
    let args = ["--changed", "--fix", "--all"];
    let report = json_report(&dir, &args, 0);
    assert_eq!(report["status"], "ok");
    assert_eq!(report["steps"][0]["summary"], "no changed scripts");
    fs::write(dir.path().join("new.gd"), UNFORMATTED).unwrap();
    let report = json_report(&dir, &args, 12);
    assert_eq!(
        outcomes(&report),
        [
            ("fix", "ok"),
            ("lint", "failed"),
            ("fmt", "ok"),
            ("health", "ok")
        ]
    );
    assert_eq!(report["steps"][1]["findings"].as_array().unwrap().len(), 1);
    assert_eq!(report["steps"][1]["findings"][0]["file"], "new.gd");
    assert_eq!(report["steps"][3]["summary"], "skipped with --changed");
    assert_eq!(
        fs::read_to_string(dir.path().join("sample.gd")).unwrap(),
        UNFORMATTED
    );
    assert_ne!(
        fs::read_to_string(dir.path().join("new.gd")).unwrap(),
        UNFORMATTED
    );
}

#[test]
fn changed_outside_git_fails_before_fixing_even_with_all() {
    let dir = project("[check]\nsteps = ['fmt']\n");
    check(&dir)
        .args(["--all", "--fix", "--changed"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("--changed needs"));
    assert_eq!(
        fs::read_to_string(dir.path().join("sample.gd")).unwrap(),
        UNFORMATTED
    );
}

fn plain_project(config: &str, script: &str) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("project.godot"), "[application]\n").unwrap();
    fs::write(dir.path().join("gdsuite.toml"), config).unwrap();
    fs::write(dir.path().join("sample.gd"), script).unwrap();
    dir
}

#[test]
fn only_errors_fail_by_default() {
    let dir = plain_project("[check]\nsteps = ['fmt', 'lint']\n", UNFORMATTED);
    check(&dir)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Formatting check passed, with 1 script to format",
        ))
        .stdout(predicate::str::contains(
            "Lint check passed, with 1 finding to look at",
        ))
        .stdout(predicate::str::contains("warning[function-name]"));
    check(&dir).args(["--fail-on", "warning"]).assert().code(12);

    // Assigning something to itself is most likely a bug: an error.
    let bug = "extends Node\n\n\nfunc _ready() -> void:\n\tvar x := 1\n\tx = x\n";
    fs::write(dir.path().join("sample.gd"), bug).unwrap();
    check(&dir)
        .assert()
        .code(12)
        .stdout(predicate::str::contains("error[self-assignment]"));
    check(&dir).args(["--fail-on", "never"]).assert().success();
    fs::write(
        dir.path().join("gdsuite.toml"),
        "[check]\nsteps = ['lint']\nlint_fail_on = 'never'\n",
    )
    .unwrap();
    check(&dir).assert().success();
}

#[test]
fn a_baseline_lets_only_new_problems_fail() {
    let dir = plain_project(
        "[check]\nsteps = ['fmt', 'lint']\nfail_on = 'warning'\n",
        UNFORMATTED,
    );
    check(&dir).assert().code(12);
    check(&dir)
        .arg("--update-baseline")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Baseline: saved 2 problems to gdsuite-baseline.json",
        ));
    check(&dir)
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Formatting check passed, with 1 script in the baseline",
        ))
        .stdout(predicate::str::contains(
            "Lint check passed, with 1 finding in the baseline",
        ));

    // The old finding moves down, and a new one is added: only the new one
    // fails, and the edited script is to be formatted.
    let edited = format!("# Moved.\n{UNFORMATTED}func OtherBad( ) -> void:\n\tpass\n");
    fs::write(dir.path().join("sample.gd"), edited).unwrap();
    let report = json_report(&dir, &["--all"], 12);
    assert_eq!(outcomes(&report), [("fmt", "failed"), ("lint", "failed")]);
    let changes = report["steps"][1]["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|finding| finding["change"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(changes, ["existing", "new"]);
    check(&dir)
        .args(["--all"])
        .assert()
        .code(12)
        .stdout(predicate::str::contains("OtherBad"))
        .stdout(predicate::str::contains("BadName").not())
        .stdout(predicate::str::contains("Found 1 lint problem"));

    // Fixed, a problem of the baseline is said to be gone.
    let fixed = "extends Node\n\n\nfunc good_name() -> void:\n\tpass\n";
    fs::write(dir.path().join("sample.gd"), fixed).unwrap();
    check(&dir)
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "2 problems of gdsuite-baseline.json are fixed",
        ));
}
