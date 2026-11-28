// The fixtures stand in for the delegated tools with `.cmd` scripts. Other platforms
// are covered end to end by .github/workflows/e2e.yml.
#![cfg(windows)]

use std::{
    fs,
    path::{Path, PathBuf},
};

use assert_cmd::Command;
use predicates::prelude::*;
use tempfile::TempDir;

#[test]
fn fmt_defaults_to_dot() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture.cmd().arg("fmt").assert().success();

    assert_eq!(fixture.read_log("gdtidy-fmt-args.txt"), "fmt .");
}

#[test]
fn fmt_forwards_args_and_keeps_explicit_targets() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["fmt", "--", "--check", "src", "test"])
        .assert()
        .success();

    assert_eq!(
        fixture.read_log("gdtidy-fmt-args.txt"),
        "fmt --check src test"
    );
}

#[test]
fn check_fails_on_files_gdtidy_would_reformat() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("fmt-fail.flag");

    fixture
        .cmd()
        .arg("check")
        .assert()
        .failure()
        .stdout(predicate::str::contains(
            "test/sample_a.gd: would be reformatted",
        ))
        .stdout(predicate::str::contains(
            "Found formatting issues in 2 files",
        ));

    assert_eq!(
        fixture.read_log("gdtidy-fmt-args.txt"),
        "fmt --check --format json ."
    );
}

#[test]
fn a_file_with_a_syntax_error_does_not_fail_the_format_check() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("fmt-skip.flag");

    fixture.cmd().arg("check").assert().success();
}

#[test]
fn lint_runs_gdtidy_with_its_json_report() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .arg("lint")
        .assert()
        .success()
        .stderr(predicate::str::contains("0 lint problems in 1 files"));

    assert_eq!(fixture.read_log("gdtidy-args.txt"), "lint --format json");
}

#[test]
fn lint_forwards_args_to_gdtidy() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["lint", "--", "--fix", "src"])
        .assert()
        .success();

    assert_eq!(
        fixture.read_log("gdtidy-args.txt"),
        "lint --format json --fix src"
    );
}

#[test]
fn lint_prints_findings_and_fails() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("lint-fail.flag");

    fixture
        .cmd()
        .arg("lint")
        .assert()
        .failure()
        .code(12)
        .stdout(predicate::str::contains(
            "test/sample.gd:3:6: warning[function-name]: Function name",
        ));
}

#[test]
fn a_file_with_a_syntax_error_does_not_fail_lint() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("lint-skip.flag");

    fixture
        .cmd()
        .arg("lint")
        .assert()
        .success()
        .stderr(predicate::str::contains(
            "test/broken.gd:2:1: skipped: Expected end of statement.",
        ))
        .stderr(predicate::str::contains("which typecheck reports"));
}

#[test]
fn lint_warns_about_a_gdlintrc_gdtidy_does_not_read() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fs::write(fixture.root.join("gdlintrc"), "max-line-length: 130\n").unwrap();

    fixture
        .cmd()
        .arg("lint")
        .assert()
        .success()
        .stderr(predicate::str::contains("is not read by gdtidy"));
}

#[test]
fn lint_report_json_wraps_native_output() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("lint-fail.flag");

    fixture
        .cmd()
        .args(["lint", "--report", "json"])
        .assert()
        .failure()
        .code(12)
        .stdout(predicate::str::contains("\"findings\""))
        .stdout(predicate::str::contains("\"file\": \"test/sample.gd\""))
        .stdout(predicate::str::contains("\"rule\": \"function-name\""));

    assert_eq!(fixture.read_log("gdtidy-args.txt"), "lint --format json");
}

#[test]
fn test_defaults_to_configured_target() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture.cmd().arg("test").assert().success();

    assert_eq!(fixture.read_log("gdtest-args.txt"), "test/");
}

#[test]
fn failed_tests_exit_like_any_check_that_found_problems() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("test-fail.flag");

    // 12, as `gdsuite check` and `gdsuite lint` finding problems; 11 is for a
    // tool that could not run.
    fixture.cmd().arg("test").assert().failure().code(12);
}

#[test]
fn lint_with_its_own_format_passes_gdtidy_output_through() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["lint", "--", "--format", "sarif", "player/"])
        .assert()
        .success();

    assert_eq!(
        fixture.read_log("gdtidy-args.txt"),
        "lint --format sarif player/"
    );
}

#[test]
fn test_forwards_args_exactly() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["test", "--", "--filter", "combat"])
        .assert()
        .success();

    assert_eq!(fixture.read_log("gdtest-args.txt"), "--filter combat");
}

#[test]
fn health_defaults_to_configured_subcommand() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .arg("health")
        .assert()
        .success()
        .stdout(predicate::str::contains("health passed"));

    assert_eq!(fixture.read_log("gdhealth-args.txt"), "health");
    assert!(
        !fixture
            .root
            .join(".gdsuite/state/gdhealth.gdsuite.toml")
            .exists()
    );
}

#[test]
fn health_forwards_args_exactly() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["health", "--", "scan", "--fail-on", "critical"])
        .assert()
        .success();

    assert_eq!(
        fixture.read_log("gdhealth-args.txt"),
        "scan --fail-on critical"
    );
}

#[test]
fn health_quick_prints_findings_and_the_graph() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    let output = fixture
        .cmd()
        .args(["health", "--quick", "--report", "json"])
        .assert()
        .success();
    let report: serde_json::Value =
        serde_json::from_slice(&output.get_output().stdout).expect("a JSON report");
    assert_eq!(
        report["findings"],
        serde_json::json!([{
            "file": "a.gd", "line": 7, "column": 1, "severity": "error",
            "message": "_run() has cyclomatic estimate 24", "rule": "cyclomatic", "fixable": false,
        }])
    );
    // One arrow for two uses, none for a script that loads itself.
    assert_eq!(
        report["graph"],
        serde_json::json!({
            "scripts": [{ "path": "a.gd", "group": "g", "lines": 9 }],
            "edges": [["a.gd", "b.gd", 2, "class"]],
            "cycles": [],
        })
    );
    assert!(!fixture.root.join("reports").exists());
}

#[test]
fn check_reports_health_findings_and_fails_on_them_when_asked() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("health-findings.flag");
    let config = fixture.root.join("gdsuite.toml");
    let text = fs::read_to_string(&config).unwrap();
    let with = |line: &str| {
        let steps = "steps = [\"health\"]";
        let mut document: toml_edit::DocumentMut = text.parse().unwrap();
        document["check"] = format!(
            "{steps}
{line}"
        )
        .parse::<toml_edit::DocumentMut>()
        .unwrap()
        .as_item()
        .clone();
        fs::write(&config, document.to_string()).unwrap();
    };

    with("");
    fixture
        .cmd()
        .args(["check", "--report", "json"])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "_run() has cyclomatic estimate 24",
        ));

    with("health_fail_on = \"critical\"");
    fixture
        .cmd()
        .arg("check")
        .assert()
        .failure()
        .code(12)
        .stdout(predicate::str::contains("a.gd:7:1: error[cyclomatic]"));

    // Compared with the main branch, where it already was, it passes.
    with(
        "health_fail_on = \"critical\"
health_compare = \"main\"",
    );
    fixture.cmd().arg("check").assert().success();
    assert_eq!(
        fixture.read_log("gdhealth-args.txt"),
        "health --compare main"
    );

    // A revision gdhealth cannot find says so, not an earlier run's summary.
    let bundle = fixture.root.join("reports/code-health");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(bundle.join("summary.txt"), "an earlier summary").unwrap();
    with(
        "health_fail_on = \"critical\"
health_compare = \"nope\"",
    );
    fixture
        .cmd()
        .arg("check")
        .assert()
        .failure()
        .stdout(predicate::str::contains("cannot compare with nope"))
        .stdout(predicate::str::contains("an earlier summary").not());
}

#[test]
fn check_fix_fixes_lint_then_formats_before_the_steps() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .args(["check", "--fix"])
        .assert()
        .success()
        .stdout(predicate::str::contains("pass: Fixes: nothing to fix"));

    assert_eq!(
        fixture.read_log("step-order.txt"),
        "lint
fmt
fmt
lint
typecheck
health"
    );
}

#[test]
fn typecheck_defaults_to_dot_and_does_not_generate_checker_script() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture.cmd().arg("typecheck").assert().success();

    assert_eq!(fixture.read_log("gdtypecheck-args.txt"), ".");
    assert!(
        !fixture
            .root
            .join(".gdsuite/state/typecheck_checker.gd")
            .exists()
    );
}

#[test]
fn check_runs_configured_steps_in_order_and_stops_on_failure() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fixture.write_flag("typecheck-fail.flag");

    fixture
        .cmd()
        .arg("check")
        .assert()
        .failure()
        .code(12)
        .stdout(predicate::str::contains("Found 1 error."));

    assert_eq!(fixture.read_log("gdtypecheck-args.txt"), "--no-warnings .");
    assert_eq!(fixture.read_log("step-order.txt"), "fmt\nlint\ntypecheck");
    assert!(!fixture.root.join("logs/gdtest-args.txt").exists());
    assert!(!fixture.root.join("logs/gdhealth-args.txt").exists());
}

#[test]
fn check_suggests_lint_fix_only_for_fixable_findings() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    // The mocked finding is not fixable.
    fixture.write_flag("lint-fail.flag");

    fixture
        .cmd()
        .arg("check")
        .assert()
        .failure()
        .code(12)
        .stdout(predicate::str::contains(
            "Found 1 lint problem. Fix it and rerun `gdsuite check`.",
        ))
        // The same line as `gdsuite lint` prints, and the editor copies.
        .stdout(predicate::str::contains(
            "test/sample.gd:3:6: warning[function-name]: Function name",
        ))
        .stdout(predicate::str::contains("--fix").not());
}

#[test]
fn delegated_tools_receive_the_godot_chosen_at_setup() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();

    fixture
        .cmd()
        .env_remove("GODOT_EXE")
        .arg("typecheck")
        .assert()
        .success();

    assert!(
        fixture
            .read_log("gdtypecheck-godot.txt")
            .contains("godot.cmd")
    );
}

#[test]
fn doctor_uses_the_godot_remembered_from_setup() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    let custom = fixture.root.join("custom-godot");
    fs::create_dir_all(&custom).unwrap();
    fs::copy(
        fixture.root.join("mock-bin/godot.cmd"),
        custom.join("godot.cmd"),
    )
    .unwrap();
    let manifest_path = fixture.root.join(".gdsuite/state/manifest.json");
    let manifest = fs::read_to_string(&manifest_path).unwrap();
    assert!(manifest.contains("mock-bin"), "{manifest}");
    fs::write(&manifest_path, manifest.replace("mock-bin", "custom-godot")).unwrap();

    fixture
        .cmd()
        .env_remove("GODOT_EXE")
        .args(["doctor", "--output", "json"])
        .assert()
        .stdout(predicate::str::contains("custom-godot"));
}

#[test]
fn old_schema_is_rejected_with_migration_guidance() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        fixture.legacy_gdsuite_config(),
    )
    .unwrap();

    fixture
        .cmd()
        .arg("test")
        .assert()
        .failure()
        .code(2)
        .stderr(predicate::str::contains("Run `gdsuite migrate`"))
        .stderr(predicate::str::contains("[lint] is no longer supported"));
}

#[test]
fn migrate_rewrites_legacy_config_to_orchestration_only_schema() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        fixture.legacy_gdsuite_config(),
    )
    .unwrap();

    fixture
        .cmd()
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains("Moved out of suite contract"))
        .stdout(predicate::str::contains("migrate complete"));

    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    // The old release pins are kept (`gdsuite update` moves them); tools the
    // file did not pin follow gdsuite and are not written.
    assert!(config.contains("[tools]"));
    assert!(config.contains("gdtest_source = \"github:q-rault/gdtest@v0.1.1\""));
    assert!(!config.contains("gdtypecheck_source"));
    assert!(config.contains("[check]"));
    assert!(!config.contains("[lint]"));
    assert!(!config.contains("[health]"));
    assert!(!config.contains("[gdtest]"));
    assert!(!config.contains("[gdhealth]"));
}

/// Pins gdtest to an older release in `[tools]`, as gdsuite 0.4 and earlier
/// wrote on init.
fn pin_old_gdtest(fixture: &Fixture) {
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    let config = format!(
        "{config}\n[tools]\n# kept: a comment in the section\ngdtest_source = \"github:q-rault/gdtest@v0.1.1\"\n"
    );
    fs::write(fixture.root.join("gdsuite.toml"), config).unwrap();
}

#[test]
fn update_removes_old_release_pins_and_installs_the_tested_tools() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fixture.cmd().arg("init").assert().success();
    pin_old_gdtest(&fixture);

    fixture
        .cmd()
        .arg("update")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "gdtest: removed github:q-rault/gdtest@v0.1.1; it now runs the gdtest built into gdsuite",
        ))
        .stdout(predicate::str::contains("update complete"));

    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    assert!(!config.contains("gdtest_source"), "{config}");
    assert!(
        !config.lines().any(|line| line.trim() == "[tools]"),
        "{config}"
    );
    assert!(config.contains("[check]"), "{config}");
}

#[test]
fn doctor_reports_tools_that_lag_behind_and_old_pins() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fixture.cmd().arg("init").assert().success();
    pin_old_gdtest(&fixture);

    fixture
        .cmd()
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains(
            "this project now uses github:q-rault/gdtest@v0.1.1; run `gdsuite update`",
        ))
        .stdout(predicate::str::contains(
            "gdtest is pinned to v0.1.1 in gdsuite.toml",
        ))
        .stdout(predicate::str::contains("[test]        defaults"))
        .stdout(predicate::str::contains("gdtest config").not());
}

#[test]
fn doctor_shows_where_each_tool_reads_its_settings() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    let config = format!(
        "{}\n[lint]\ndisable = [\"max-returns\"]\n",
        fixture.default_gdsuite_config()
    );
    fs::write(fixture.root.join("gdsuite.toml"), config).unwrap();
    fs::write(fixture.root.join("gdhealth.toml"), "").unwrap();

    fixture
        .cmd()
        .args(["doctor", "--output", "json"])
        .assert()
        .stdout(predicate::str::contains(
            "\"fmt_lint\": \"gdsuite.toml [lint]\"",
        ))
        .stdout(predicate::str::contains("\"health\": \"gdhealth.toml\""))
        .stdout(predicate::str::contains("\"test\": \"defaults\""));
}

#[test]
fn report_ci_lists_each_step_once() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        fixture.default_gdsuite_config(),
    )
    .unwrap();

    fixture
        .cmd()
        .args(["check", "--report", "json"])
        .assert()
        .success();
    fixture
        .cmd()
        .args(["test", "--report", "json"])
        .assert()
        .success();
    // No health.json: the check already ran the health step.
    let output = fixture
        .cmd()
        .args(["report", "ci"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();

    let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
    let names: Vec<&str> = report["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| step["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["fmt", "lint", "typecheck", "health", "test"]);
}

#[test]
fn init_writes_orchestration_only_config_and_installs_toolchain() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();

    fixture
        .cmd()
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "[gdsuite:init] ok    initialization complete",
        ));

    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    assert!(
        !config.lines().any(|line| line.trim() == "[tools]"),
        "tool versions come with gdsuite, so init pins none:\n{config}"
    );
    assert!(
        !config.contains("godot_exe"),
        "a machine's Godot path must stay out of the committed config:\n{config}"
    );
    let gitignore = fs::read_to_string(fixture.root.join(".gitignore")).unwrap();
    assert!(
        gitignore.lines().any(|line| line == ".gdsuite/"),
        "{gitignore}"
    );
    // gdtidy skips addons itself and needs no gdtoolkit configuration.
    assert!(!fixture.root.join(".gdformatrc").exists());
    assert!(!fixture.root.join(".gdlintrc").exists());
    assert!(!fixture.root.join(".gdsuite/python").exists());
    assert!(!config.contains("gdtoolkit"), "{config}");
    assert!(!fixture.root.join("gdtidy.toml").exists());
    assert!(config.contains("[check]"));
    assert!(!config.contains("[lint]"));
    assert!(!config.contains("[health]"));
    assert!(!config.contains("[gdtest]"));
    assert!(!config.contains("[gdhealth]"));
}

struct Fixture {
    _tempdir: TempDir,
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let tempdir = tempfile::tempdir().unwrap();
        let root = tempdir.path().join("project");
        fs::create_dir_all(&root).unwrap();

        Self {
            _tempdir: tempdir,
            root,
        }
    }

    fn cmd(&self) -> Command {
        let mut command = Command::cargo_bin("gdsuite").unwrap();
        command.current_dir(&self.root).env("PATH", self.path_env());
        command
    }

    fn path_env(&self) -> String {
        let mut parts = vec![self.root.join("mock-bin").display().to_string()];
        if let Some(path) = std::env::var_os("PATH") {
            parts.push(path.to_string_lossy().into_owned());
        }
        parts.join(";")
    }

    fn seed_project(&self) {
        fs::create_dir_all(self.root.join("test")).unwrap();
        fs::create_dir_all(self.root.join("logs")).unwrap();
        fs::create_dir_all(self.root.join("mock-state")).unwrap();
        fs::write(
            self.root.join("project.godot"),
            "[application]\nconfig/name=\"demo\"\n",
        )
        .unwrap();
    }

    fn seed_tool_sources(&self) {
        let gdtest_root = self.root.join("../gdtest");
        let gdhealth_root = self.root.join("../gdhealth/tools/gdhealth");
        fs::create_dir_all(gdtest_root.join("addons/gdtest")).unwrap();
        fs::create_dir_all(gdtest_root.join("addons/gdtest_editor")).unwrap();
        fs::write(
            gdtest_root.join("addons/gdtest/gdtest_worker.gd"),
            pin("const HARNESS_VERSION = \"{gdtest}\"\nload(\"res://addons/gdtest/gdunit4_chain.gd\")\nload(\"res://addons/gdtest/gdunit4_compat.gd\")\n"),
        )
        .unwrap();
        fs::write(gdtest_root.join("addons/gdtest/gdunit4_chain.gd"), "").unwrap();
        fs::write(gdtest_root.join("addons/gdtest/gdunit4_compat.gd"), "").unwrap();
        fs::write(gdtest_root.join("addons/gdtest/gdt.gd"), "").unwrap();
        fs::write(
            gdtest_root.join("addons/gdtest_editor/plugin.gd"),
            "_panel = null\n",
        )
        .unwrap();
        fs::create_dir_all(gdhealth_root).unwrap();
    }

    fn seed_installed_toolchain(&self) {
        let gdsuite_dir = self.root.join(".gdsuite");
        fs::create_dir_all(gdsuite_dir.join("tools/gdtest/bin")).unwrap();
        fs::create_dir_all(gdsuite_dir.join("tools/gdhealth/bin")).unwrap();
        fs::create_dir_all(gdsuite_dir.join("tools/gdtypecheck/bin")).unwrap();
        fs::create_dir_all(gdsuite_dir.join("tools/gdtidy/bin")).unwrap();
        fs::create_dir_all(gdsuite_dir.join("state")).unwrap();
        self.seed_path_tools();
        write_cmd(&gdsuite_dir.join("tools/gdtidy/bin/gdtidy.cmd"), GDTIDY_CMD);
        write_cmd(
            &gdsuite_dir.join("tools/gdtest/bin/gdtest.cmd"),
            r#"@echo off
if "%1"=="--version" (
  echo gdtest {gdtest}
  exit /b 0
)
echo %*> "%CD%\logs\gdtest-args.txt"
>> "%CD%\logs\step-order.txt" echo test
if exist "%CD%\mock-state\test-fail.flag" exit /b 1
echo gdtest ok
"#,
        );
        write_cmd(
            &gdsuite_dir.join("tools/gdhealth/bin/gdhealth.cmd"),
            r#"@echo off
if "%1"=="--version" (
  echo gdhealth {gdhealth}
  exit /b 0
)
if "%1"=="--schema-version" (
  echo 1
  exit /b 0
)
if "%1"=="schema-version" (
  echo 1
  exit /b 0
)
echo %*> "%CD%\logs\gdhealth-args.txt"
>> "%CD%\logs\step-order.txt" echo health
if "%1"=="graph" (
  echo {"files": [{"path": "a.gd", "group": "g", "line_count": 9}], "edges": [{"from": "a.gd", "to": "b.gd", "line": 2, "kind": "ClassName"}, {"from": "a.gd", "to": "b.gd", "line": 5, "kind": "Load"}, {"from": "a.gd", "to": "a.gd", "line": 3}], "cycles": [["a.gd"]]}
  exit /b 0
)
if "%2"=="--no-git" (
  > "%6" echo {"policy_findings": [{"rule_id": "cyclomatic_threshold", "severity": "critical", "message": "a.gd::_run has cyclomatic estimate 24", "file": "a.gd", "line": 7}]}
  exit /b 0
)
if "%3"=="nope" (
  echo git error: cannot compare with nope 1>&2
  exit /b 1
)
if "%2"=="--compare" if exist "%CD%\mock-state\health-findings.flag" (
  mkdir "%CD%\reports\code-health" 2>nul
  > "%CD%\reports\code-health\health.json" echo {"policy_findings": [{"rule_id": "cyclomatic_threshold", "severity": "critical", "message": "a.gd::_run has cyclomatic estimate 24", "file": "a.gd", "line": 7, "change": "existing"}]}
  exit /b 0
)
if exist "%CD%\mock-state\health-findings.flag" (
  mkdir "%CD%\reports\code-health" 2>nul
  > "%CD%\reports\code-health\health.json" echo {"policy_findings": [{"rule_id": "cyclomatic_threshold", "severity": "critical", "message": "a.gd::_run has cyclomatic estimate 24", "file": "a.gd", "line": 7}]}
)
if exist "%CD%\mock-state\health-fail.flag" (
  mkdir "%CD%\reports\code-health" 2>nul
  > "%CD%\reports\code-health\summary.txt" echo health summary
  exit /b 1
)
"#,
        );
        write_cmd(
            &gdsuite_dir.join("tools/gdtypecheck/bin/gdtypecheck.cmd"),
            r#"@echo off
if "%1"=="--version" (
  echo gdtypecheck {gdtypecheck}
  exit /b 0
)
echo %*> "%CD%\logs\gdtypecheck-args.txt"
echo %GODOT_EXE%> "%CD%\logs\gdtypecheck-godot.txt"
>> "%CD%\logs\step-order.txt" echo typecheck
if exist "%CD%\mock-state\typecheck-fail.flag" (
  echo test/sample.gd:41: error[gdscript]: type error
  echo gdtypecheck: 1 error^(s^), 0 warning^(s^) ^(1 scripts^)
  exit /b 1
)
echo gdtypecheck ok
"#,
        );
        fs::write(
            self.root.join("gdsuite.toml"),
            self.default_gdsuite_config(),
        )
        .unwrap();
        fs::write(
            gdsuite_dir.join("state/manifest.json"),
            format!(
                r#"{{
  "godot_exe": "{}",
  "gdtidy": "{}",
  "gdtest": "{}",
  "gdhealth": "{}",
  "gdtypecheck": "{}"
}}"#,
                escape(self.root.join("mock-bin/godot.cmd")),
                escape(gdsuite_dir.join("tools/gdtidy/bin/gdtidy.cmd")),
                escape(gdsuite_dir.join("tools/gdtest/bin/gdtest.cmd")),
                escape(gdsuite_dir.join("tools/gdhealth/bin/gdhealth.cmd")),
                escape(gdsuite_dir.join("tools/gdtypecheck/bin/gdtypecheck.cmd")),
            ),
        )
        .unwrap();
        fs::create_dir_all(self.root.join("addons/gdtest")).unwrap();
        fs::write(
            self.root.join("addons/gdtest/gdtest_worker.gd"),
            pin("const HARNESS_VERSION = \"{gdtest}\"\n"),
        )
        .unwrap();
    }

    fn seed_path_tools(&self) {
        let bin = self.root.join("mock-bin");
        fs::create_dir_all(&bin).unwrap();
        write_cmd(
            &bin.join("godot.cmd"),
            r#"@echo off
if "%1"=="--version" (
  echo Godot 4.4.1
  exit /b 0
)
if "%1"=="--headless" (
  mkdir ".godot" 2>nul
  > ".godot\global_script_class_cache.cfg" echo imported
  exit /b 0
)
echo Godot 4.4.1
"#,
        );
        write_cmd(
            &bin.join("cargo.cmd"),
            r#"@echo off
>> "%CD%\logs\cargo-args.txt" echo %*
set ROOT=
set VERSION=0.1.0
:scan
if "%1"=="" goto found
if "%1"=="--version" (
  set VERSION=%2
  shift
)
if "%1"=="--root" (
  set ROOT=%2
  shift
)
shift
goto scan
:found
if not "%ROOT%"=="" (
  mkdir "%ROOT%\bin" 2>nul
  > "%ROOT%\bin\gdtest.cmd" echo @echo off
  >> "%ROOT%\bin\gdtest.cmd" echo @if "%%1"=="--version" echo gdtest {gdtest}
  > "%ROOT%\bin\gdhealth.cmd" echo @echo off
  >> "%ROOT%\bin\gdhealth.cmd" echo @if "%%1"=="--version" echo gdhealth {gdhealth}
  >> "%ROOT%\bin\gdhealth.cmd" echo @if "%%1"=="--help" echo gdhealth help
  >> "%ROOT%\bin\gdhealth.cmd" echo @if "%%1"=="--schema-version" echo 1
  >> "%ROOT%\bin\gdhealth.cmd" echo @if "%%1"=="schema-version" echo 1
  > "%ROOT%\bin\gdtypecheck.cmd" echo @echo off
  >> "%ROOT%\bin\gdtypecheck.cmd" echo @if "%%1"=="--version" echo gdtypecheck %VERSION%
)
"#,
        );
    }

    fn default_gdsuite_config(&self) -> &'static str {
        r#"[project]
root = "."

[tools]
gdtest_source = "github:q-rault/gdtest@v0.1.1"
gdhealth_source = "github:q-rault/gdhealth@v0.1.1"
gdtypecheck_source = "github:q-rault/gdtypecheck@v0.1.1"

[commands]
default_test_target = "test/"
default_health_subcommand = "health"

[reports]
default = "text"
artifacts_dir = "reports/gdsuite"

[check]
steps = ["fmt", "lint", "typecheck", "health"]
"#
    }

    fn legacy_gdsuite_config(&self) -> &'static str {
        r#"[project]
root = "."

[tools]
gdtoolkit = "==4.5.0"
gdtest_source = "github:q-rault/gdtest@v0.1.1"
gdhealth_source = "github:q-rault/gdhealth@v0.1.1"

[commands]
default_test_target = "test/"
default_health_subcommand = "health"

[fix]
safe_rules = ["format"]

[lint]
line_length = 100
include = ["**/*.gd"]
exclude = ["addons/**"]

[typecheck]
include = ["**/*.gd"]
exclude = ["addons/**"]

[reports]
default = "text"
artifacts_dir = "reports/gdsuite"

[health]
command = "health"
fail_on = "critical"
bundle_dir = "reports/code-health"

[gdtest]
display_mode = "headless"
harness = "addons/gdtest/gdtest_worker.gd"

[gdhealth.project]
root = "."
"#
    }

    fn write_flag(&self, name: &str) {
        fs::write(self.root.join("mock-state").join(name), "").unwrap();
    }

    fn read_log(&self, name: &str) -> String {
        fs::read_to_string(self.root.join("logs").join(name))
            .unwrap()
            .replace("\r\n", "\n")
            .trim()
            .to_string()
    }
}

fn write_cmd(path: &Path, body: &str) {
    fs::write(path, pin(body)).unwrap();
}

/// The version `.gdsuite-release.toml` pins for `tool`, so the fixtures follow
/// a pin without edits.
fn pinned(tool: &str) -> String {
    let manifest: toml::Table = include_str!("../.gdsuite-release.toml").parse().unwrap();
    manifest["tools"][tool]["tested"]
        .as_str()
        .unwrap()
        .trim_start_matches('=')
        .to_string()
}

/// `text` with `{gdtest}`, `{gdhealth}`, `{gdtidy}` and `{gdtypecheck}`
/// replaced by the versions `.gdsuite-release.toml` pins.
fn pin(text: &str) -> String {
    ["gdtest", "gdhealth", "gdtidy", "gdtypecheck"]
        .iter()
        .fold(text.to_string(), |text, tool| {
            text.replace(&format!("{{{tool}}}"), &pinned(tool))
        })
}

fn escape(path: PathBuf) -> String {
    path.display().to_string().replace('\\', "\\\\")
}

#[test]
fn setup_extends_an_existing_gitignore_once() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fs::write(fixture.root.join(".gitignore"), "/.godot\nmy-secrets.txt").unwrap();

    fixture.cmd().arg("init").assert().success();
    fixture.cmd().arg("setup").assert().success();

    let gitignore = fs::read_to_string(fixture.root.join(".gitignore")).unwrap();
    assert!(
        gitignore.starts_with("/.godot\nmy-secrets.txt\n"),
        "{gitignore}"
    );
    assert_eq!(gitignore.matches(".gdsuite/").count(), 1, "{gitignore}");
    assert_eq!(gitignore.matches(".godot").count(), 1, "{gitignore}");
}

#[test]
fn setup_marks_the_addons_generated_once_and_keeps_other_rules() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fs::write(
        fixture.root.join(".gitattributes"),
        "* text=auto eol=lf\n/addons/gdtest/** -linguist-generated",
    )
    .unwrap();

    fixture.cmd().arg("init").assert().success();
    fixture.cmd().arg("setup").assert().success();
    fixture.cmd().arg("setup").assert().success();

    let attributes = fs::read_to_string(fixture.root.join(".gitattributes")).unwrap();
    assert!(
        attributes.starts_with("* text=auto eol=lf\n/addons/gdtest/** -linguist-generated\n"),
        "{attributes}"
    );
    assert_eq!(
        attributes
            .matches("addons/gdsuite/** linguist-generated=true")
            .count(),
        1,
        "{attributes}"
    );
    // The project turned the mark off for gdtest: that stays its choice.
    assert!(
        !attributes.contains("addons/gdtest/** linguist-generated=true"),
        "{attributes}"
    );
}

#[test]
fn setup_converts_an_existing_gdlintrc_and_keeps_it() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fs::write(fixture.root.join("gdlintrc"), "custom: true\n").unwrap();

    fixture
        .cmd()
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "converted gdlintrc into gdsuite.toml",
        ))
        .stdout(predicate::str::contains(
            "gdtidy migrate: custom: not a gdlint setting, ignored",
        ));

    // By default, everything is in gdsuite.toml.
    assert!(!fixture.root.join("gdtidy.toml").exists());
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    assert!(config.contains("[lint]"), "{config}");
    assert_eq!(
        fs::read_to_string(fixture.root.join("gdlintrc")).unwrap(),
        "custom: true\n"
    );
    assert!(!fixture.root.join(".gdlintrc").exists());

    // Once converted, setup leaves gdtidy.toml alone.
    fs::write(fixture.root.join("gdtidy.toml"), "[lint]\n# edited\n").unwrap();
    fixture.cmd().arg("setup").assert().success();
    assert_eq!(
        fs::read_to_string(fixture.root.join("gdtidy.toml")).unwrap(),
        "[lint]\n# edited\n"
    );
}

#[test]
fn setup_converts_a_gdformatrc_that_gdtidy_toml_has_no_section_for() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    // A project set up by an earlier gdsuite: lint converted, gdformatrc not.
    fs::write(fixture.root.join("gdtidy.toml"), "[lint]\n").unwrap();
    fs::write(
        fixture.root.join(".gdformatrc"),
        "excluded_directories: !!set\n  addons: null\n",
    )
    .unwrap();

    fixture
        .cmd()
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "converted .gdformatrc into gdtidy.toml",
        ));

    assert!(fixture.root.join(".gdformatrc").exists());
}

#[test]
fn migrate_converts_gdlintrc_once_gdtidy_is_installed() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdlintrc"),
        "max-line-length: 130
",
    )
    .unwrap();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        fixture.default_gdsuite_config(),
    )
    .unwrap();

    // Without gdtidy, migrate says setup will do it.
    fixture
        .cmd()
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains("run `gdsuite setup`"));
    assert!(!fixture.root.join("gdtidy.toml").exists());

    fixture.seed_installed_toolchain();
    fixture
        .cmd()
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "converted gdlintrc into gdsuite.toml",
        ));
    assert!(!fixture.root.join("gdtidy.toml").exists());
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    // Written after gdsuite.toml itself, so the sections are not lost.
    assert!(config.contains("[lint]"), "{config}");
    assert!(fixture.root.join("gdlintrc").exists());
}

/// Stands in for gdtidy: `--version`, `migrate` (adds [lint] and [fmt] to
/// gdsuite.toml, or to gdtidy.toml when the project has one), `fmt`,
/// and `lint --format json`, whose reports depend on flags in mock-state.
const GDTIDY_CMD: &str = r#"@echo off
if "%1"=="--version" (
  echo gdtidy {gdtidy}
  exit /b 0
)
if "%1"=="migrate" (
  echo %*> "%CD%\logs\gdtidy-migrate-args.txt"
  if not exist "%CD%\gdtidy.toml" if exist "%CD%\gdsuite.toml" (
    >> "%CD%\gdsuite.toml" echo [lint]
    >> "%CD%\gdsuite.toml" echo [fmt]
    >&2 echo gdtidy: unused-argument: no longer gdtidy's
    >&2 echo gdtidy: wrote gdsuite.toml from gdlintrc
    exit /b 0
  )
  > "%CD%\gdtidy.toml" echo [lint]
  >> "%CD%\gdtidy.toml" echo [fmt]
  >&2 echo gdtidy: unused-argument: no longer gdtidy's
  >&2 echo gdtidy: wrote gdtidy.toml from gdlintrc
  exit /b 0
)
if "%1"=="fmt" (
  echo %*> "%CD%\logs\gdtidy-fmt-args.txt"
  >> "%CD%\logs\step-order.txt" echo fmt
  if exist "%CD%\mock-state\fmt-fail.flag" (
    echo {"version":1,"files":2,"changed":["test/sample_a.gd","test/sample_b.gd"],"skipped":[]}
    exit /b 1
  )
  if exist "%CD%\mock-state\fmt-skip.flag" (
    echo {"version":1,"files":2,"changed":[],"skipped":[{"path":"test/broken.gd","line":2,"column":1,"reason":"syntax-error","message":"Expected end of statement."}]}
    exit /b 2
  )
  echo {"version":1,"files":1,"changed":[],"skipped":[]}
  exit /b 0
)
echo %*> "%CD%\logs\gdtidy-args.txt"
>> "%CD%\logs\step-order.txt" echo lint
if exist "%CD%\mock-state\lint-fail.flag" (
  echo {"version":1,"files":1,"fixed":0,"diagnostics":[{"path":"test/sample.gd","line":3,"column":6,"end_line":3,"end_column":13,"severity":"warning","rule":"function-name","concern":"naming:function","fixable":false,"message":"Function name \"BadName\" is not valid"}],"skipped":[]}
  exit /b 1
)
if exist "%CD%\mock-state\lint-skip.flag" (
  echo {"version":1,"files":2,"fixed":0,"diagnostics":[],"skipped":[{"path":"test/broken.gd","line":2,"column":1,"reason":"syntax-error","message":"Expected end of statement."}]}
  exit /b 2
)
echo {"version":1,"files":1,"fixed":0,"diagnostics":[],"skipped":[]}
"#;

#[test]
fn setup_upgrades_gdtest_addons_from_another_harness_version() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    // Addons committed with an older gdtest: gdtest refuses to run with them.
    fs::create_dir_all(fixture.root.join("addons/gdtest")).unwrap();
    fs::write(
        fixture.root.join("addons/gdtest/gdtest_worker.gd"),
        "const HARNESS_VERSION = \"0.1.1\"\n",
    )
    .unwrap();
    fs::write(fixture.root.join("addons/gdtest/gdt.gd"), "old gdt\n").unwrap();

    fixture
        .cmd()
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(pin(
            "upgraded the gdtest addon from harness 0.1.1 to {gdtest}",
        )))
        .stdout(predicate::str::contains("skipped modified").not());

    let worker = fs::read_to_string(fixture.root.join("addons/gdtest/gdtest_worker.gd")).unwrap();
    assert!(
        worker.contains(&pin("HARNESS_VERSION := \"{gdtest}\"")),
        "{worker}"
    );
    // The addons built into gdsuite replaced it.
    let gdt = fs::read_to_string(fixture.root.join("addons/gdtest/gdt.gd")).unwrap();
    assert!(gdt.contains("class_name"), "{gdt}");
    let backup = fixture
        .root
        .join(".gdsuite/backups/gdtest-addons-0.1.1/addons/gdtest");
    assert_eq!(
        fs::read_to_string(backup.join("gdt.gd")).unwrap(),
        "old gdt\n"
    );
    assert!(
        fs::read_to_string(backup.join("gdtest_worker.gd"))
            .unwrap()
            .contains("0.1.1")
    );
}

#[test]
fn setup_keeps_edited_gdtest_addons_of_the_same_harness_version() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fixture.cmd().arg("init").assert().success();
    fs::write(fixture.root.join("addons/gdtest/gdt.gd"), "my edit\n").unwrap();

    fixture
        .cmd()
        .arg("setup")
        .assert()
        .success()
        .stdout(predicate::str::contains("skipped modified file"))
        .stdout(predicate::str::contains("upgraded").not());

    assert_eq!(
        fs::read_to_string(fixture.root.join("addons/gdtest/gdt.gd")).unwrap(),
        "my edit\n"
    );
    assert!(!fixture.root.join(".gdsuite/backups").exists());
}

#[test]
fn setup_replaces_a_tool_binary_cargo_has_no_record_of() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fixture.cmd().arg("init").assert().success();
    // Switch gdtypecheck to a local checkout: a binary an earlier setup
    // downloaded is already in place, and cargo has no record of it.
    fs::create_dir_all(fixture.root.join("../gdtypecheck")).unwrap();
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    let config = format!("{config}\n[tools]\ngdtypecheck_source = \"../gdtypecheck\"\n");
    fs::write(fixture.root.join("gdsuite.toml"), config).unwrap();

    fixture.cmd().arg("setup").assert().success();

    let cargo_args = fixture.read_log("cargo-args.txt");
    assert!(cargo_args.contains("install --path"), "{cargo_args}");
    assert!(cargo_args.contains("--force"), "{cargo_args}");
}

#[test]
fn tool_sections_in_gdsuite_toml_are_accepted() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_installed_toolchain();
    let config = format!(
        "{}\n[test]\nexclude = [\"test/manual/**\"]\n\n[health.groups]\ncore = [\"core/**\"]\n\n[lint]\ndisable = [\"max-returns\"]\n\n[fmt]\ntrailing-commas = false\n",
        fixture.default_gdsuite_config()
    );
    fs::write(fixture.root.join("gdsuite.toml"), config).unwrap();

    fixture.cmd().arg("test").assert().success();
}

#[test]
fn migrate_moves_tool_files_into_gdsuite_toml() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        fixture.legacy_gdsuite_config(),
    )
    .unwrap();
    fs::write(
        fixture.root.join("gdtest.toml"),
        "# Manual tests run by hand.\nexclude = [\"test/manual/**\"]\ntimeout = 15000\n\n[profile.ci]\nfail_fast = true\n",
    )
    .unwrap();
    fs::write(
        fixture.root.join("gdhealth.toml"),
        "[groups]\ncore = [\"core/**\"]\n",
    )
    .unwrap();
    fs::write(
        fixture.root.join("gdtidy.toml"),
        "[fmt]\n# gdformat's style.\ndict-brace-spaces = false\n",
    )
    .unwrap();

    fixture
        .cmd()
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "moved gdtest.toml into gdsuite.toml [test]",
        ))
        .stdout(predicate::str::contains(
            "moved gdhealth.toml into gdsuite.toml [health]",
        ))
        .stdout(predicate::str::contains(
            "moved gdtidy.toml into gdsuite.toml [lint] and [fmt]",
        ))
        // gdsuite 0.1's [lint] and [health] are not the tools' sections.
        .stdout(predicate::str::contains(
            "[lint] in gdsuite 0.1's format is dropped",
        ))
        .stdout(predicate::str::contains(
            "[health] in gdsuite 0.1's format is dropped",
        ));

    for file in ["gdtest.toml", "gdhealth.toml", "gdtidy.toml"] {
        assert!(!fixture.root.join(file).exists(), "{file}");
    }
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    assert!(
        config.contains("[test]\n# Manual tests run by hand.\nexclude = [\"test/manual/**\"]"),
        "{config}"
    );
    assert!(
        config.contains("[test.profile.ci]\nfail_fast = true"),
        "{config}"
    );
    assert!(
        config.contains("[health.groups]\ncore = [\"core/**\"]"),
        "{config}"
    );
    assert!(
        config.contains("[fmt]\n# gdformat's style.\ndict-brace-spaces = false"),
        "{config}"
    );
    assert!(!config.contains("line_length"), "{config}");
    assert!(!config.contains("\ncommand = "), "{config}");
    assert!(!config.contains("[health]\n"), "{config}");
    let parsed: toml::Table = config.parse().unwrap();
    assert_eq!(parsed["test"]["timeout"].as_integer(), Some(15000));

    // Running it again keeps the same settings.
    fixture.cmd().arg("migrate").assert().success();
    let again: toml::Table = fs::read_to_string(fixture.root.join("gdsuite.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(again["test"], parsed["test"]);
    assert_eq!(again["health"], parsed["health"]);
    assert_eq!(again["fmt"], parsed["fmt"]);
}

#[test]
fn migrate_keeps_a_tool_file_whose_section_gdsuite_toml_already_has() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        format!(
            "{}\n[test]\ntimeout = 5\n",
            fixture.default_gdsuite_config()
        ),
    )
    .unwrap();
    fs::write(fixture.root.join("gdtest.toml"), "timeout = 15000\n").unwrap();

    fixture
        .cmd()
        .arg("migrate")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "gdsuite.toml already has [test], so gdtest.toml is ignored",
        ));

    assert!(fixture.root.join("gdtest.toml").exists());
    let parsed: toml::Table = fs::read_to_string(fixture.root.join("gdsuite.toml"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(parsed["test"]["timeout"].as_integer(), Some(5));
}

#[test]
fn commands_run_in_a_project_that_was_never_set_up() {
    let fixture = Fixture::new();
    fixture.seed_project();
    // A stand-in Godot on PATH, so doctor doesn't depend on this machine's.
    fixture.seed_path_tools();
    fs::write(
        fixture.root.join("player.gd"),
        "extends Node\n\n\nfunc _ready() -> void:\n\tpass\n",
    )
    .unwrap();

    fixture
        .cmd()
        .args(["fmt", "--", "--check"])
        .assert()
        .success();
    fixture.cmd().arg("lint").assert().success();
    fixture
        .cmd()
        .arg("doctor")
        .assert()
        .success()
        .stdout(predicate::str::contains(pin("gdtidy {gdtidy}")));

    // Nothing was written: no settings file, no .gdsuite/.
    assert!(!fixture.root.join("gdsuite.toml").exists());
    assert!(!fixture.root.join(".gdsuite").exists());
}

#[test]
fn a_project_that_builds_a_tool_itself_still_needs_setup() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        "[tools]\ngdtidy_source = \"path:../gdtidy\"\n",
    )
    .unwrap();

    fixture
        .cmd()
        .arg("lint")
        .assert()
        .failure()
        .stderr(predicate::str::contains("gdsuite setup"));
}

#[test]
fn fmt_input_prints_the_formatted_text_and_changes_no_file() {
    let fixture = Fixture::new();
    fixture.seed_project();
    let buffer = fixture.root.join("buffer.txt");
    fs::write(&buffer, "func f():\n  pass\n").unwrap();

    fixture
        .cmd()
        .args(["fmt", "--input"])
        .arg(&buffer)
        .assert()
        .success()
        .stdout("func f():\n\tpass\n");
    assert_eq!(fs::read_to_string(&buffer).unwrap(), "func f():\n  pass\n");
}

#[test]
fn lint_input_lints_the_text_as_the_script_it_names() {
    let fixture = Fixture::new();
    fixture.seed_project();
    let buffer = fixture.root.join("buffer.txt");
    fs::write(&buffer, "func Bad():\n\tpass\n").unwrap();

    fixture
        .cmd()
        .args(["lint", "--report", "json", "--input"])
        .arg(&buffer)
        .args(["--as", "res://ui/hud.gd"])
        .assert()
        .failure()
        .stdout(predicate::str::contains("\"file\": \"ui/hud.gd\""))
        .stdout(predicate::str::contains("\"rule\": \"function-name\""));
    assert_eq!(
        fs::read_to_string(&buffer).unwrap(),
        "func Bad():\n\tpass\n"
    );
}

#[test]
fn dependents_prints_the_files_a_change_reaches() {
    let fixture = Fixture::new();
    fixture.seed_project();
    for (path, text) in [
        (
            "actor.gd",
            "class_name Actor
extends Node
",
        ),
        (
            "player.gd",
            "class_name Player
extends Actor
",
        ),
        (
            "lonely.gd",
            "extends Node
",
        ),
        (
            "addons/tool/tool.gd",
            "extends Actor
",
        ),
    ] {
        let full = fixture.root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }

    let output = fixture
        .cmd()
        .args(["dependents", "actor.gd"])
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    let json: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert_eq!(
        json["files"],
        serde_json::json!([
            "res://actor.gd",
            "res://addons/tool/tool.gd",
            "res://player.gd"
        ])
    );
    assert!(json["project_files"].as_u64().unwrap() >= 3, "{json}");
}

#[test]
fn config_changes_gdsuite_toml_and_reads_it_back() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fs::write(
        fixture.root.join("gdsuite.toml"),
        "# ours\n[check]\nsteps = [\"fmt\"]\n",
    )
    .unwrap();

    fixture
        .cmd()
        .args(["config", "add", "lint.disable", "max-returns"])
        .assert()
        .success();
    fixture
        .cmd()
        .args(["config", "get", "lint.disable"])
        .assert()
        .success()
        .stdout("[\"max-returns\"]\n");
    let config = fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap();
    assert!(config.starts_with("# ours\n[check]\n"), "{config}");

    // A change gdsuite can't read is undone.
    fixture
        .cmd()
        .args(["config", "set", "check.steps", "nope"])
        .assert()
        .failure();
    assert_eq!(
        fs::read_to_string(fixture.root.join("gdsuite.toml")).unwrap(),
        config
    );
}

#[test]
fn init_installs_the_editor_addon_and_says_how_to_turn_it_on() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();

    fixture
        .cmd()
        .arg("init")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "installed the GDSuite editor addon in addons/gdsuite",
        ))
        .stdout(predicate::str::contains("Project Settings > Plugins"));
    let plugin = fs::read_to_string(fixture.root.join("addons/gdsuite/plugin.cfg")).unwrap();
    assert!(plugin.contains("script=\"plugin.gd\""), "{plugin}");
    assert!(fixture.root.join(".gdsuite/bin").exists());
    // Its Tests dock replaces gdtest's own editor panel.
    assert!(!fixture.root.join("addons/gdtest_editor").exists());

    // Once installed, setup leaves it alone and says nothing about it.
    fixture
        .cmd()
        .arg("setup")
        .assert()
        .success()
        .stdout(predicate::str::contains("editor addon").not());
}

#[test]
fn doctor_warns_about_an_addon_that_mixes_versions() {
    let fixture = Fixture::new();
    fixture.seed_project();
    fixture.seed_tool_sources();
    fixture.seed_path_tools();
    fixture.cmd().arg("init").assert().success();
    let runner = fixture.root.join("addons/gdsuite/runner.gd");
    let original = fs::read_to_string(&runner).unwrap();

    // Changed from this version: the project's choice.
    fs::write(
        &runner,
        original
            + "# mine
",
    )
    .unwrap();
    fixture
        .cmd()
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("runner.gd").not());

    // Nothing says which version it was changed from.
    fs::remove_file(fixture.root.join("addons/gdsuite/files.sha256")).unwrap();
    fixture
        .cmd()
        .arg("doctor")
        .assert()
        .stdout(predicate::str::contains("runner.gd, which was changed"));
}
