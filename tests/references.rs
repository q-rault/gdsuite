// `gdsuite references` and `gdsuite rename` need no tool but gdanalyzer, built
// in: they run on every platform.

use std::fs;

use assert_cmd::Command;
use tempfile::TempDir;

fn project() -> TempDir {
    let dir = TempDir::new().unwrap();
    fs::write(
        dir.path().join("project.godot"),
        "config_version=5\n\n[application]\n\nconfig/features=PackedStringArray(\"4.8\")\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("enemy.gd"),
        "class_name Enemy\nextends Node\n\nvar hp := 3\n\n\nfunc hit() -> void:\n\thp -= 1\n",
    )
    .unwrap();
    fs::write(
        dir.path().join("game.gd"),
        "extends Node\n\n\nfunc f(e: Enemy, x) -> void:\n\te.hit()\n\tx.hit()\n",
    )
    .unwrap();
    dir
}

fn gdsuite(dir: &TempDir) -> Command {
    let mut cmd = Command::cargo_bin("gdsuite").unwrap();
    cmd.arg("--project-root").arg(dir.path());
    cmd
}

#[test]
fn references_lists_uses_and_doubts() {
    let dir = project();
    let output = gdsuite(&dir)
        .args(["references", "enemy.gd", "7:6", "--report", "json"])
        .assert()
        .success();
    let report: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(report["name"], "hit");
    assert_eq!(
        report["places"],
        serde_json::json!([
            { "file": "enemy.gd", "line": 7, "column": 6, "code": "func hit() -> void:" },
            { "file": "game.gd", "line": 5, "column": 4, "code": "e.hit()" },
        ])
    );
    assert_eq!(
        report["maybe"],
        serde_json::json!([
            { "file": "game.gd", "line": 6, "reason": "a use of the name the analysis can't resolve" },
        ])
    );
}

#[test]
fn references_reads_unsaved_text() {
    let dir = project();
    let unsaved = dir.path().join("unsaved.gd");
    fs::write(
        &unsaved,
        "class_name Enemy\nextends Node\n\nvar hp := 3\n\n\nfunc hit() -> void:\n\thp -= 1\n\thp += 2\n",
    )
    .unwrap();
    let output = gdsuite(&dir)
        .args([
            "references",
            "enemy.gd",
            "4:5",
            "--report",
            "json",
            "--source",
        ])
        .arg(&unsaved)
        .assert()
        .success();
    let report: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    let lines: Vec<_> = report["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["line"].as_i64().unwrap())
        .collect();
    assert_eq!(lines, [4, 8, 9]);
}

#[test]
fn rename_dry_run_lists_the_places_and_writes_nothing() {
    let dir = project();
    let before = fs::read_to_string(dir.path().join("enemy.gd")).unwrap();
    let output = gdsuite(&dir)
        .args([
            "rename",
            "enemy.gd",
            "4:5",
            "health",
            "--dry-run",
            "--report",
            "json",
        ])
        .assert()
        .success();
    let report: serde_json::Value = serde_json::from_slice(&output.get_output().stdout).unwrap();
    assert_eq!(report["old_name"], "hp");
    assert_eq!(report["edits"].as_array().unwrap().len(), 2);
    assert_eq!(
        fs::read_to_string(dir.path().join("enemy.gd")).unwrap(),
        before
    );
}

#[test]
fn rename_export_updates_only_nodes_using_its_script() {
    let dir = project();
    let script = dir.path().join("enemy.gd");
    fs::write(&script, "extends Node\n@export var hp := 3\n").unwrap();
    fs::copy(&script, dir.path().join("game.gd")).unwrap();
    let scene = dir.path().join("game.tscn");
    let before = r#"[gd_scene format=3]

[ext_resource type="Script" path="res://enemy.gd" id="1"]
[ext_resource type="Script" path="res://game.gd" id="2"]

[node name="Enemy" type="Node"]
script = ExtResource("1")
hp = 42

[node name="Other" type="Node" parent="."]
script = ExtResource("2")
hp = 7
"#;
    fs::write(&scene, before).unwrap();
    gdsuite(&dir)
        .args(["rename", "enemy.gd", "2:13", "health"])
        .assert()
        .success();
    assert_eq!(
        fs::read_to_string(script).unwrap(),
        "extends Node\n@export var health := 3\n"
    );
    assert_eq!(
        fs::read_to_string(scene).unwrap(),
        before.replace("hp = 42", "health = 42")
    );
}
