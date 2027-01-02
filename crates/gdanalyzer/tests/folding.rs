//! Which expressions Godot folds into constants (`Node::folded`), and which
//! ones it accepts as the value of a constant, as its binaries say.

use gdanalyzer::ast::{Kind, Node};
use gdanalyzer::engine::GodotVersion;
use gdanalyzer::project::Project;

const MEMBERS: &str = r#"extends Node
const LIMIT = 4
const NAMES: Array[String] = ["a", "b"]
const DICT = {a = 1}
const VECTOR = Vector2(1, 2)
const TYPED: Array[int] = [1, 2]
const TYPED_DICT: Dictionary[String, int] = {"a": 1}
enum { FIRST, SECOND = 7 }
enum Kind { PLAIN, OTHER }
signal some_signal
static var shared := 3
var variable := 1
var instance: Inner
class Inner extends RefCounted:
	enum Mood { GOOD, BAD }
	const DEPTH = 2
	var own := 1
	static func make() -> int: return 1
func method() -> void: pass
const LATE = Vector2(3, 4)
const LATE_ARRAY = [LATE]
"#;
const GLOBAL: &str = "class_name GlobalOne
const DEEP = 1
enum Mood { GOOD, BAD }
class Deeper:
	const NUMBER = 1
const LIST = [1, Vector2(1, 2)]
const DATA = {a = 1}
static func make() -> int: return 1
static func own(x = GlobalOne) -> void: pass
";

fn project(version: GodotVersion) -> Project {
    let mut p = Project::new();
    p.set_godot_version(version);
    p.add_script("res://global.gd", GLOBAL);
    p.add_script("res://empty.gd", "const DEEP = 1\n");
    p.add_script("res://auto.gd", "extends Node\n");
    p.add_autoload("GLOBAL", "res://auto.gd");
    p
}

/// Whether the default value of the parameter `x` is folded.
fn default_is_folded(p: &Project, path: &str) -> Option<bool> {
    let script = p.analyzed(path).unwrap();
    let initializer = |node: &Node| match &node.kind {
        Kind::Parameter(a) if script.tree.name_of(a.identifier) == "x" => a.initializer,
        _ => None,
    };
    let value = script.tree.nodes.iter().find_map(initializer).unwrap();
    script.tree[value].folded
}

/// Whether Godot has a default value for the exported variable `x`.
fn export_has_default(p: &Project, path: &str) -> Option<bool> {
    let script = p.analyzed(path).unwrap();
    let variable = |node: &Node| match &node.kind {
        Kind::Variable {
            exported: true,
            constant_default,
            ..
        } => Some(*constant_default),
        _ => None,
    };
    script.tree.nodes.iter().find_map(variable).unwrap()
}

const NOT_CONSTANT: &str = "Assigned value for constant \"X\" isn't a constant expression.";

fn check(version: GodotVersion) {
    let mut wrong = vec![];
    for row in include_str!("folding.txt").lines() {
        if row.starts_with('#') {
            continue;
        }
        let (latest, oldest, expression) = (&row[..2], &row[3..5], &row[6..]);
        let expected = match version {
            GodotVersion::V4_6 if oldest != "  " => oldest,
            _ => latest,
        };
        let mut p = project(version);
        let function = format!("{MEMBERS}func f(p = 1, x = {expression}) -> void: pass\n");
        p.add_script("res://f.gd", &function);
        p.add_script(
            "res://c.gd",
            &format!("{MEMBERS}var p = 1\nconst X = {expression}\n"),
        );
        let folded = match default_is_folded(&p, "res://f.gd") {
            Some(true) => "y",
            Some(false) => "n",
            None => "?",
        };
        let errors = p.check_like_godot_tests("res://c.gd").unwrap();
        let constant = if errors.contains(NOT_CONSTANT) {
            "n"
        } else {
            "y"
        };
        let (default, value) = expected.split_at(1);
        // What `_update_exports` and a constant ask for is the same.
        p.add_script(
            "res://e.gd",
            &format!("{MEMBERS}var p = 1\n@export_storage var x = {expression}\n"),
        );
        let exported = match export_has_default(&p, "res://e.gd") {
            Some(true) => "y",
            Some(false) => "n",
            None => "?",
        };
        if exported != value && exported != "?" {
            wrong.push(format!("{expression}: exported {exported}, not {value}\n"));
        }
        if default != "-" && folded != default || constant != value {
            wrong.push(format!(
                "{expression}: {folded}{constant}, not {expected}\n"
            ));
        }
    }
    assert!(wrong.is_empty(), "{version:?}:\n{}", wrong.concat());
}

#[test]
fn godot_4_6_folds_the_same() {
    check(GodotVersion::V4_6);
}

#[test]
fn godot_4_7_folds_the_same() {
    check(GodotVersion::V4_7);
}

#[test]
fn godot_4_8_folds_the_same() {
    check(GodotVersion::V4_8);
}

/// The name of a script's own class is a constant, unlike in other scripts.
#[test]
fn a_script_folds_the_name_of_its_class() {
    let p = project(GodotVersion::LATEST);
    assert_eq!(default_is_folded(&p, "res://global.gd"), Some(true));
}

/// Where the `constant-expressions` case has errors, in Godot and here.
#[test]
fn constants_are_checked_where_godot_wants_one() {
    let folder = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/godot-cases/constant-expressions"
    );
    let p = Project::open(folder.as_ref());
    let lines = |script: &str| -> Vec<i32> {
        let script = p.analyzed(&format!("res://{script}.gd")).unwrap();
        let mut lines: Vec<_> = script.errors.iter().map(|e| e.start_line).collect();
        lines.sort();
        lines.dedup();
        lines
    };
    assert_eq!(
        lines("members"),
        [
            8, 9, 10, 11, 13, 15, 16, 17, 18, 19, 21, 25, 30, 31, 32, 33, 35, 37, 40
        ]
    );
    assert_eq!(lines("locals"), [12, 13, 14, 15, 44, 50]);
    // Godot reports a pattern with an index at the end of the file.
    assert_eq!(lines("index_pattern"), [11]);
}
