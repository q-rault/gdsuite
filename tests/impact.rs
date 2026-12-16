//! `gdsuite scene`, `impact`, `plan` and `apply`, and what `rename` does in
//! scenes: real projects in a temporary folder, with Git but without Godot.

use std::{fs, process::Output};

use assert_cmd::Command;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Game(TempDir);

impl Game {
    /// A project with these files, committed.
    fn new(files: &[(&str, &str)]) -> Game {
        let game = Game(TempDir::new().unwrap());
        game.write(
            "project.godot",
            "config_version=5\n\n[application]\n\nconfig/features=PackedStringArray(\"4.7\")\n",
        );
        for (path, text) in files {
            game.write(path, text);
        }
        game.git(&["init", "-q"]);
        game.git(&["config", "core.autocrlf", "false"]);
        game.commit();
        game
    }

    fn write(&self, path: &str, text: &str) {
        let file = self.0.path().join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.path().join(path)).unwrap()
    }

    fn remove(&self, path: &str) {
        fs::remove_file(self.0.path().join(path)).unwrap();
    }

    fn git(&self, args: &[&str]) {
        let output = std::process::Command::new("git")
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .current_dir(self.0.path())
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
    }

    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", "a change"]);
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::cargo_bin("gdsuite")
            .unwrap()
            .current_dir(self.0.path())
            .args(args)
            .output()
            .unwrap()
    }

    /// The JSON report of a command that passes.
    fn json(&self, args: &[&str]) -> Value {
        let output = self.run(&[args, &["--report", "json"]].concat());
        assert!(output.status.success(), "{args:?}: {output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }

    /// The error of a command that fails with code 12.
    fn refused(&self, args: &[&str]) -> String {
        let output = self.run(args);
        assert_eq!(output.status.code(), Some(12), "{args:?}: {output:?}");
        String::from_utf8(output.stderr).unwrap()
    }
}

const ENEMY: &str = "class_name Enemy\nextends Node\n\nsignal died\n@export var hp := 3\n@export var target: Node\n\n\nfunc _on_hit() -> void:\n\tdied.emit()\n";

const ENEMY_SCENE: &str = r#"[gd_scene format=3]

[ext_resource type="Script" path="res://enemy.gd" id="1"]

[node name="Enemy" type="Node"]
script = ExtResource("1")
hp = 4

[node name="Arm" type="Node" parent="."]
"#;

/// Enemies by instance, another script with the same names, and a node the
/// files can't tell about only where `unknown` is.
const LEVEL: &str = r#"[gd_scene format=3]

[ext_resource type="PackedScene" path="res://enemy.tscn" id="1"]
[ext_resource type="Script" path="res://boss.gd" id="2"]
[ext_resource type="Script" path="res://door.gd" id="3"]

[node name="Level" type="Node"]

[node name="Foe" parent="." node_paths=PackedStringArray("target") instance=ExtResource("1")]
hp = 9
target = NodePath("../Boss")

[node name="Boss" type="Node" parent="."]
script = ExtResource("2")
hp = 99

[node name="Door" type="Node" parent="." groups=["hp"]]
script = ExtResource("3")
hp = 1

[node name="hp" type="Timer" parent="."]

[connection signal="timeout" from="hp" to="Foe" method="_on_hit"]
[connection signal="timeout" from="hp" to="Door" method="_on_hit"]
[connection signal="died" from="Boss" to="Door" method="_on_died"]
[connection signal="died" from="Door" to="Door" method="_on_died"]
"#;

const DOOR: &str = "extends Node\n\nsignal died\n@export var hp := 1\n\n\nfunc _on_hit() -> void:\n\tpass\n\n\nfunc _on_died() -> void:\n\tdied.emit()\n";

fn level() -> Game {
    Game::new(&[
        ("enemy.gd", ENEMY),
        ("boss.gd", "extends Enemy\n"),
        ("door.gd", DOOR),
        ("enemy.tscn", ENEMY_SCENE),
        ("level.tscn", LEVEL),
    ])
}

#[test]
fn rename_follows_instanced_and_inherited_scripts_in_scenes() {
    let game = level();
    let rename = |at: &str, name: &str| {
        let output = game.run(&["rename", "enemy.gd", at, name]);
        assert!(output.status.success(), "{at}: {output:?}");
    };
    rename("5:13", "health");
    rename("6:13", "prey");
    rename("9:6", "_on_hurt");
    rename("4:8", "fell");
    assert_eq!(
        game.read("enemy.tscn"),
        ENEMY_SCENE.replace("hp = 4", "health = 4")
    );
    let expected = LEVEL
        .replace("hp = 9\n", "health = 9\n")
        .replace("hp = 99\n", "health = 99\n")
        .replace("(\"target\")", "(\"prey\")")
        .replace("target = ", "prey = ")
        .replace(
            "to=\"Foe\" method=\"_on_hit\"",
            "to=\"Foe\" method=\"_on_hurt\"",
        )
        .replace(
            "signal=\"died\" from=\"Boss\"",
            "signal=\"fell\" from=\"Boss\"",
        );
    assert_eq!(game.read("level.tscn"), expected);
    assert_eq!(game.read("door.gd"), DOOR);
}

#[test]
fn rename_stops_where_a_scene_does_not_tell_the_script() {
    for (scene, why) in [
        (
            // An imported model may have any script.
            "[gd_scene format=3]\n[ext_resource type=\"PackedScene\" path=\"res://a.glb\" id=\"1\"]\n[node name=\"A\" instance=ExtResource(\"1\")]\nhp = 1\n",
            "maybe.tscn:4: a saved property, on a node whose script can't be told",
        ),
        (
            "[gd_scene format=3]\n[sub_resource type=\"Animation\" id=\"1\"]\ntracks/0/path = NodePath(\"Enemy:hp\")\n[node name=\"A\" type=\"Node\"]\n",
            "maybe.tscn:3: the name in a property path",
        ),
        (
            "[gd_scene format=3]\n[sub_resource type=\"GDScript\" id=\"1\"]\nscript/source = \"extends Enemy\nfunc f():\n\tprint(hp)\n\"\n[node name=\"A\" type=\"Node\"]\nscript = SubResource(\"1\")\n",
            "maybe.tscn:2: the name in a script built into the file",
        ),
    ] {
        let game = level();
        game.write("maybe.tscn", scene);
        let error = game.refused(&["rename", "enemy.gd", "5:13", "health"]);
        assert!(error.contains(why), "{error}");
        assert_eq!(game.read("enemy.gd"), ENEMY);
        assert_eq!(game.read("level.tscn"), LEVEL);
    }
}

#[test]
fn rename_updates_custom_resources() {
    let game = Game::new(&[
        (
            "item.gd",
            "class_name Item\nextends Resource\n\n@export var price := 1\n",
        ),
        (
            "sword.tres",
            "[gd_resource type=\"Resource\" script_class=\"Item\" format=3]\n\n[ext_resource type=\"Script\" uid=\"uid://item\" path=\"res://old/item.gd\" id=\"1\"]\n\n[resource]\nscript = ExtResource(\"1\")\nprice = 20\n",
        ),
        // The path is out of date: the uid finds the script.
        ("item.gd.uid", "uid://item\n"),
    ]);
    assert!(
        game.run(&["rename", "item.gd", "4:13", "cost"])
            .status
            .success()
    );
    assert!(game.read("sword.tres").ends_with("\ncost = 20\n"));
}

#[test]
fn scene_inspect_tells_scripts_and_declarations() {
    let game = level();
    let report = game.json(&["scene", "inspect", "level.tscn"]);
    let foe = &report["nodes"][1];
    assert_eq!(foe["node"], "Foe");
    assert_eq!(foe["script"], "enemy.gd");
    assert_eq!(foe["exports"][0]["declared"], "enemy.gd:5");
    assert_eq!(report["nodes"][4]["script"], Value::Null);
    let connection = &report["connections"][0];
    assert_eq!(connection["signal_declared"], Value::Null);
    assert_eq!(connection["method_declared"], "enemy.gd:9");
    assert_eq!(report["connections"][2]["signal_declared"], "enemy.gd:4");
    game.refused(&["scene", "inspect", "enemy.gd"]);
}

#[test]
fn impact_explains_each_file_and_selects_tests() {
    let game = level();
    game.write(
        "test/test_enemy.gd",
        "extends GdTest\n\n\nfunc test_a() -> void:\n\tEnemy.new()\n",
    );
    game.write(
        "test/test_door.gd",
        "extends GdTest\n\n\nfunc test_a() -> void:\n\tpass\n",
    );
    game.commit();
    let report = game.json(&["impact", "enemy.gd"]);
    let level = report["affected"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["file"] == "level.tscn")
        .unwrap();
    assert_eq!(
        level["because"],
        json!([
            { "file": "level.tscn", "line": 4, "uses": "boss.gd", "how": "ext_resource" },
            { "file": "boss.gd", "line": 1, "uses": "enemy.gd", "how": "extends" },
        ])
    );
    assert_eq!(report["tests"]["files"], json!(["test/test_enemy.gd"]));
    assert_eq!(report["tests"]["total"], 2);
    assert_eq!(
        report["verify"][1],
        json!(["gdsuite", "test", "test/test_enemy.gd"])
    );
    game.refused(&["impact", "nowhere.gd"]);
}

#[test]
fn impact_follows_deleted_classes_and_moved_files() {
    let game = level();
    game.write("game.gd", "extends Node\n\nvar foe: Enemy\n");
    game.commit();
    game.git(&["branch", "before"]);
    // Nothing declares `Enemy` any more, and the scene has the old path.
    game.git(&["mv", "enemy.tscn", "foé 1.tscn"]);
    game.remove("enemy.gd");
    game.commit();
    game.write("new.gd", "extends Node\n");
    let report = game.json(&["impact", "--since", "before"]);
    assert_eq!(
        report["changed"],
        json!([
            { "file": "enemy.gd", "deleted": true },
            { "file": "enemy.tscn", "deleted": true },
            { "file": "foé 1.tscn", "deleted": false },
            { "file": "new.gd", "deleted": false },
        ])
    );
    let affected: Vec<_> = report["affected"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["file"].as_str().unwrap())
        .collect();
    assert_eq!(affected, ["boss.gd", "game.gd", "level.tscn"]);
    assert_eq!(
        game.json(&["impact"])["changed"].as_array().unwrap().len(),
        1
    );
    assert_eq!(
        game.run(&["impact", "--since", "nope"]).status.code(),
        Some(2)
    );
}

#[test]
fn a_plan_is_applied_once_and_only_to_what_it_was_made_from() {
    let game = level();
    let plan = game.json(&[
        "plan",
        "rename",
        "enemy.gd",
        "5:13",
        "health",
        "--out",
        "plan.json",
    ]);
    assert_eq!(game.read("enemy.gd"), ENEMY);
    assert_eq!(plan["files"].as_array().unwrap().len(), 3);

    // One stale file, and none is written.
    game.write("level.tscn", &LEVEL.replace("hp = 1\n", "hp = 2\n"));
    let error = game.refused(&["apply", "plan.json"]);
    assert!(error.contains("level.tscn changed since"), "{error}");
    assert_eq!(game.read("enemy.gd"), ENEMY);

    // A script the plan doesn't edit may have changed too.
    game.write("level.tscn", LEVEL);
    game.write(
        "late.gd",
        "extends Node\n\n\nfunc f(e: Enemy) -> void:\n\te.hp = 1\n",
    );
    let error = game.refused(&["apply", "plan.json"]);
    assert!(error.contains("uses the name elsewhere"), "{error}");
    assert_eq!(game.read("enemy.gd"), ENEMY);

    game.remove("late.gd");
    let applied = game.json(&["apply", "plan.json"]);
    assert_eq!(
        applied["files"],
        json!(["enemy.gd", "enemy.tscn", "level.tscn"])
    );
    assert!(game.read("enemy.gd").contains("@export var health := 3"));
    game.refused(&["apply", "plan.json"]);
}

#[test]
fn a_plan_can_not_write_outside_the_project() {
    let game = level();
    game.json(&[
        "plan",
        "rename",
        "enemy.gd",
        "5:13",
        "health",
        "--out",
        "plan.json",
    ]);
    let plan = game.read("plan.json");
    game.write(
        "plan.json",
        &plan.replace(
            "\"enemy.gd\",\n      \"sha",
            "\"../enemy.gd\",\n      \"sha",
        ),
    );
    let error = game.refused(&["apply", "plan.json"]);
    assert!(error.contains("../enemy.gd"), "{error}");
}

#[test]
fn planned_types_leave_out_those_that_break_another_script() {
    let game = Game::new(&[
        ("a.gd", "class_name A\nextends Node\n\nvar speed = 2\n"),
        (
            "b.gd",
            "extends Node\n\nvar lives = 3\n\n\nfunc f(a: A) -> void:\n\ta.speed = \"fast\"\n",
        ),
    ]);
    let plan = game.json(&["plan", "types", "--out", "plan.json"]);
    let files: Vec<_> = plan["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["file"])
        .collect();
    assert_eq!(files, ["b.gd"], "{plan:#}");
    assert_eq!(plan["unresolved"][0]["file"], "b.gd");
    assert_eq!(plan["unresolved"][0]["line"], 7);
    game.json(&["apply", "plan.json"]);
    assert!(game.read("b.gd").contains("var lives: int = 3"));
    assert!(game.read("a.gd").contains("var speed = 2"));
}
