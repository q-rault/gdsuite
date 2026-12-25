//! What the scenes and the project add to the completion: the nodes a script
//! reaches with `$`, `%` or `get_node("…")`, and the input actions in the
//! strings that name one. The language itself belongs to GDSuite (`complete`).

use super::buffer::Pos;
use super::complete::{Item, ItemKind};
use gdanalyzer::project::Project;
use gdanalyzer::scene::{Attached, SceneIndex};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

/// The names offered at most.
const LIMIT: usize = 50;
/// The lines above the cursor where its call may start.
const ABOVE: usize = 8;
/// The methods whose text is a path to a node.
const NODE_CALLS: [&str; 5] = ["get_node", "get_node_or_null", "has_node", "get_node_and_resource", "NodePath"];
/// The methods whose texts are all input actions, or their first ones only.
const ACTION_CALLS: [(&str, usize); 16] = [
    ("is_action_pressed", 1),
    ("is_action_released", 1),
    ("is_action_just_pressed", 1),
    ("is_action_just_released", 1),
    ("is_action", 1),
    ("get_action_strength", 1),
    ("get_action_raw_strength", 1),
    ("action_press", 1),
    ("action_release", 1),
    ("get_axis", 2),
    ("get_vector", 4),
    ("has_action", 1),
    ("action_get_events", 1),
    ("action_add_event", 1),
    ("action_erase_events", 1),
    ("event_is_action", 2),
];

/// The actions every project has, as Godot's InputMap adds them.
const BUILT_IN: [&str; 12] =
    ["ui_accept", "ui_select", "ui_cancel", "ui_focus_next", "ui_focus_prev", "ui_left", "ui_right", "ui_up", "ui_down", "ui_page_up", "ui_page_down", "ui_menu"];

/// What the text before the cursor asks for, and where the typed name starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Wanted {
    /// A path from the script's node. `bare` when it has no quotes yet.
    Node { start: usize, bare: bool },
    /// A unique name, after `%`.
    Unique { start: usize, bare: bool },
    Action { start: usize },
}

fn letter(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The text at the cursor that no comment holds: the string it is in, if any,
/// with the call and the argument around it.
struct Place<'a> {
    /// Where the open string starts, after its quote.
    string: Option<usize>,
    /// The calls around, the closest last, with their argument, from 0.
    calls: Vec<(&'a str, usize)>,
    comment: bool,
}

fn place(lines: &[String], cursor: Pos) -> Place<'_> {
    let mut found = Place { string: None, calls: Vec::new(), comment: false };
    for (number, line) in lines.iter().enumerate().take(cursor.line + 1).skip(cursor.line.saturating_sub(ABOVE)) {
        let line = if number == cursor.line { &line[..cursor.col] } else { line };
        found.string = None;
        found.comment = false;
        let mut quote = '"';
        let mut escaped = false;
        for (at, c) in line.char_indices() {
            if found.string.is_some() {
                match c {
                    _ if escaped => escaped = false,
                    '\\' => escaped = true,
                    c if c == quote => found.string = None,
                    _ => {}
                }
                continue;
            }
            match c {
                '#' => {
                    found.comment = true;
                    break;
                }
                '"' | '\'' => {
                    quote = c;
                    found.string = Some(at + 1);
                }
                '(' | '[' | '{' => {
                    let before = line[..at].trim_end();
                    let start = before.trim_end_matches(letter).len();
                    found.calls.push((if c == '(' { &before[start..] } else { "" }, 0));
                }
                ')' | ']' | '}' => {
                    found.calls.pop();
                }
                ',' => {
                    if let Some((_, argument)) = found.calls.last_mut() {
                        *argument += 1;
                    }
                }
                _ => {}
            }
        }
    }
    found
}

/// What the scene or the project can complete at the cursor.
pub fn wanted(lines: &[String], cursor: Pos) -> Option<Wanted> {
    let place = place(lines, cursor);
    if place.comment {
        return None;
    }
    let line = &lines[cursor.line][..cursor.col];
    if let Some(start) = place.string {
        let before = line[..start - 1].trim_end_matches('&');
        if let Some(before) = before.strip_suffix('$') {
            return (!before.ends_with(letter)).then_some(Wanted::Node { start, bare: false });
        }
        if before.ends_with('%') && reference(&before[..before.len() - 1]) {
            return Some(Wanted::Unique { start, bare: false });
        }
        let (call, argument) = place.calls.last().copied().unwrap_or(("", 0));
        if before.ends_with('^') || NODE_CALLS.contains(&call) && argument == 0 {
            return Some(match line[start..].strip_prefix('%') {
                Some(_) => Wanted::Unique { start: start + 1, bare: false },
                None => Wanted::Node { start, bare: false },
            });
        }
        let action = ACTION_CALLS.iter().any(|(name, arguments)| *name == call && argument < *arguments);
        return action.then_some(Wanted::Action { start });
    }
    let start = line.trim_end_matches(|c: char| letter(c) || c == '/').len();
    let before = &line[..start];
    if let Some(before) = before.strip_suffix('$') {
        return (!before.ends_with(letter)).then_some(Wanted::Node { start, bare: true });
    }
    let before = before.strip_suffix('%')?;
    (before.ends_with('$') || reference(before)).then_some(Wanted::Unique { start, bare: true })
}

/// Whether a `%` after this text starts a name, rather than a remainder.
fn reference(before: &str) -> bool {
    let word = before.trim_end();
    if word.is_empty() {
        return true;
    }
    let last = &word[word.trim_end_matches(letter).len()..];
    match last {
        "" => !word.ends_with([')', ']', '}', '"', '\'']),
        word => matches!(word, "return" | "and" | "or" | "not" | "in" | "if" | "elif" | "while" | "else" | "await" | "is"),
    }
}

/// A node that a script reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct Reached {
    /// From the node that has the script.
    pub path: String,
    pub class: String,
    /// It has a unique name in the scene of the script's node.
    pub unique: bool,
}

/// A node of a scene, whose path starts at the root: `.`, `Body/Shape`.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneNode {
    pub path: String,
    pub class: String,
    pub unique: bool,
    /// The `res://` path of its script.
    pub script: Option<String>,
}

/// The path of `to` seen from `from`, both from the root.
fn relative(from: &str, to: &str) -> String {
    let parts = |path: &str| -> Vec<String> { if path == "." { Vec::new() } else { path.split('/').map(str::to_owned).collect() } };
    let (from, to) = (parts(from), parts(to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let up = std::iter::repeat_n("..".to_owned(), from.len() - shared);
    up.chain(to[shared..].iter().cloned()).collect::<Vec<_>>().join("/")
}

/// The nodes that a script sees from each node that has it, without repeats.
pub fn reached<'a>(scenes: impl IntoIterator<Item = &'a [SceneNode]>, script: &str) -> Vec<Reached> {
    let mut found: Vec<Reached> = Vec::new();
    for scene in scenes {
        for from in scene.iter().filter(|node| node.script.as_deref() == Some(script)) {
            for node in scene.iter().filter(|node| node.path != from.path) {
                let path = relative(&from.path, &node.path);
                if !path.is_empty() && !found.iter().any(|known| known.path == path) {
                    found.push(Reached { path, class: node.class.clone(), unique: node.unique });
                }
            }
        }
    }
    found
}

/// The nodes of every saved scene that has a script, by `res://` path, with
/// those of the scenes it instances.
pub fn saved_scenes(project: &Project) -> HashMap<String, Vec<SceneNode>> {
    let index = SceneIndex::new(project);
    let mut found = HashMap::new();
    for (path, _) in index.files().iter().filter(|(path, _)| path.ends_with(".tscn")) {
        let mut nodes = BTreeMap::new();
        add_scene(&index, path, "", 0, &mut nodes);
        if nodes.values().any(|node: &SceneNode| node.script.is_some()) {
            found.insert(path.clone(), nodes.into_values().collect());
        }
    }
    found
}

fn add_scene(index: &SceneIndex, scene: &str, prefix: &str, depth: usize, found: &mut BTreeMap<String, SceneNode>) {
    // Scenes that instance each other.
    let Some(scene) = index.scene(scene).filter(|_| depth < 16) else { return };
    for node in &scene.nodes {
        let path = match (prefix, node.path.as_str()) {
            ("", path) => path.to_owned(),
            (prefix, ".") => prefix.to_owned(),
            (prefix, path) => format!("{prefix}/{path}"),
        };
        if let Some(instance) = &node.instance {
            add_scene(index, instance, if path == "." { "" } else { &path }, depth + 1, found);
        }
        let entry = found.entry(path.clone()).or_insert_with(|| SceneNode { path, class: "Node".into(), unique: false, script: None });
        // A unique name belongs to its own scene, not to the one that instances it.
        if prefix.is_empty() {
            entry.unique = node.properties.iter().any(|property| property.name == "unique_name_in_owner" && property.value == "true");
        } else {
            entry.unique = false;
        }
        if let Some(class) = &node.type_name {
            entry.class = class.clone();
        }
        match &node.script {
            Attached::File(script) => entry.script = Some(script.clone()),
            Attached::Removed | Attached::Other => entry.script = None,
            Attached::Nothing => {}
        }
    }
}

/// The actions of `project.godot`, then Godot's own.
pub fn actions(root: &Path) -> Vec<String> {
    let text = std::fs::read_to_string(root.join("project.godot")).unwrap_or_default();
    let mut found = project_actions(&text);
    for action in BUILT_IN {
        if !found.iter().any(|known| known == action) {
            found.push(action.to_owned());
        }
    }
    found
}

/// The keys of the `[input]` section. Their values span lines and hold quotes.
fn project_actions(text: &str) -> Vec<String> {
    let mut inside = false;
    let mut depth = 0i32;
    let mut found = Vec::new();
    for line in text.lines() {
        if depth == 0 {
            if line.starts_with('[') {
                inside = line.trim() == "[input]";
                continue;
            }
            if let Some((name, _)) = line.split_once('=').filter(|_| inside) {
                found.push(name.trim_matches('"').to_owned());
            }
        }
        let mut quoted = false;
        for c in line.chars() {
            match c {
                '"' => quoted = !quoted,
                '{' | '[' | '(' if !quoted => depth += 1,
                '}' | ']' | ')' if !quoted => depth -= 1,
                _ => {}
            }
        }
        depth = depth.max(0);
    }
    found
}

/// Whether a path can follow `$` without quotes.
fn plain(path: &str) -> bool {
    path.split('/').all(|part| part.chars().all(letter) && !part.starts_with(|c: char| c.is_ascii_digit()))
}

/// The names that fit what is typed: those that start with it, then those whose
/// last parts do, then those that hold it, in any case.
fn fitting(typed: &str, names: impl Iterator<Item = (String, Item)>) -> Vec<Item> {
    let typed = typed.to_lowercase();
    let mut found: Vec<((usize, usize), Item)> = names
        .filter_map(|(name, item)| {
            let lower = name.to_lowercase();
            let rank = if lower.starts_with(&typed) {
                0
            } else if lower.split('/').any(|part| part.starts_with(&typed)) {
                1
            } else if lower.contains(&typed) {
                2
            } else {
                return None;
            };
            // What is typed whole needs no list.
            (lower != typed).then_some(((rank, name.matches('/').count()), item))
        })
        .collect();
    found.sort_by_key(|(rank, _)| *rank);
    found.into_iter().map(|(_, item)| item).take(LIMIT).collect()
}

/// The names to offer for `wanted`, and where they go.
pub fn complete(wanted: &Wanted, line: &str, cursor: Pos, reached: &[Reached], actions: &[String]) -> (Pos, Vec<Item>) {
    let item = |name: &str, kind: ItemKind, detail: Option<&str>, insert: Option<String>| Item {
        name: name.to_owned(),
        kind,
        arguments: None,
        detail: detail.map(str::to_owned),
        insert,
    };
    // A quote still open is closed after the name.
    let open = |start: usize| {
        let quote = line[..start].trim_end_matches('%').chars().next_back()?;
        line[cursor.col..].trim().chars().all(|c| matches!(c, ')' | ':' | ',')).then_some(quote)
    };
    let quoted = |text: &str, start: usize, bare: bool| match bare {
        true => (!plain(text)).then(|| format!("\"{text}\"")),
        false => open(start).map(|quote| format!("{text}{quote}")),
    };
    let (start, items) = match *wanted {
        Wanted::Action { start } => (start, fitting(&line[start..cursor.col], actions.iter().map(|action| (action.clone(), item(action, ItemKind::Action, None, quoted(action, start, false)))))),
        Wanted::Node { start, bare } => {
            let typed = &line[start..cursor.col];
            // A path outside the node's children is only offered once asked.
            let shown = reached.iter().filter(|node| node.path.starts_with("..") == typed.starts_with(".."));
            (start, fitting(typed, shown.map(|node| (node.path.clone(), item(&node.path, ItemKind::Node, Some(&node.class), quoted(&node.path, start, bare))))))
        }
        Wanted::Unique { start, bare } => {
            let name = |node: &Reached| node.path.rsplit('/').next().unwrap_or_default().to_owned();
            let unique = reached.iter().filter(|node| node.unique);
            (start, fitting(&line[start..cursor.col], unique.map(|node| (name(node), item(&name(node), ItemKind::Node, Some(&node.class), quoted(&name(node), start, bare))))))
        }
    };
    (Pos::new(cursor.line, start), items)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at_end(text: &str) -> Option<Wanted> {
        let lines: Vec<String> = text.split('\n').map(str::to_owned).collect();
        let line = lines.len() - 1;
        wanted(&lines, Pos::new(line, lines[line].len()))
    }

    #[test]
    fn knows_where_a_node_or_an_action_goes() {
        assert_eq!(at_end("\t$"), Some(Wanted::Node { start: 2, bare: true }));
        assert_eq!(at_end("\tvar x := $Enemy/Ske"), Some(Wanted::Node { start: 11, bare: true }));
        assert_eq!(at_end("\t$\"../A b"), Some(Wanted::Node { start: 3, bare: false }));
        assert_eq!(at_end("get_node(\""), Some(Wanted::Node { start: 10, bare: false }));
        assert_eq!(at_end("get_node(\"%Hu"), Some(Wanted::Unique { start: 11, bare: false }));
        assert_eq!(at_end("x = %Hud"), Some(Wanted::Unique { start: 5, bare: true }));
        assert_eq!(at_end("return %"), Some(Wanted::Unique { start: 8, bare: true }));
        for remainder in ["x % spe", "(a) %b", "\"%d\" % va", "2 %a"] {
            assert_eq!(at_end(remainder), None, "{remainder}");
        }
        assert_eq!(at_end("if Input.is_action_pressed(&\"ju"), Some(Wanted::Action { start: 29 }));
        assert_eq!(at_end("Input.get_vector(\n\t\"left\", \"right\",\n\t\"up\", \""), Some(Wanted::Action { start: 8 }));
        assert_eq!(at_end("Input.get_axis(\"a\", \"b\", \""), None, "an axis has two");
        for other in ["print(\"$A", "# $A", "x = \"a\" # $", "$A.b", "play(\"wa", "is_action_pressed(\"a\")"] {
            assert_eq!(at_end(other), None, "{other}");
        }
    }

    fn node(path: &str, unique: bool, script: Option<&str>) -> SceneNode {
        SceneNode { path: path.into(), class: "Node".into(), unique, script: script.map(str::to_owned) }
    }

    fn offered(text: &str, reached: &[Reached]) -> Vec<String> {
        let line = Pos::new(0, text.len());
        let wanted = wanted(&[text.to_owned()], line).unwrap();
        complete(&wanted, text, line, reached, &["jump".into(), "move_left".into()]).1.iter().map(Item::text).collect()
    }

    #[test]
    fn offers_the_nodes_from_the_one_that_has_the_script() {
        let scene = [node(".", false, None), node("Hud", true, None), node("Body", false, Some("res://b.gd")), node("Body/Arm", false, None), node("Body/Arm/Hand 1", false, None)];
        let reached = reached([scene.as_slice()], "res://b.gd");
        assert_eq!(offered("$", &reached), ["Arm", "\"Arm/Hand 1\""]);
        assert_eq!(offered("$ha", &reached), ["\"Arm/Hand 1\""], "a name deeper in the tree");
        assert_eq!(offered("$\"..", &reached), ["../Hud\""], "the root is `..` itself");
        assert_eq!(offered("%", &reached), ["Hud"]);
        assert_eq!(offered("Input.is_action(\"", &reached), ["jump\"", "move_left\""]);
        assert_eq!(offered("Input.is_action(\"left", &reached), ["move_left\""]);
    }

    #[test]
    fn reads_saved_scenes_with_the_ones_they_instance() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.path().join(name), text).unwrap();
        write("project.godot", "[input]\n\njump={\n\"events\": [Object(InputEventKey,\"unicode\":61)\n]\n}\n\"two words\"={}\n\n[physics]\nx=1\n");
        write("a.gd", "extends Node\n");
        write("coin.tscn", "[gd_scene format=3]\n\n[node name=\"Coin\" type=\"Area3D\"]\n\n[node name=\"Circle\" type=\"MeshInstance3D\" parent=\".\"]\nunique_name_in_owner = true\n");
        write("main.tscn", "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://a.gd\" id=\"1\"]\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"2\"]\n\n[node name=\"Main\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n\n[node name=\"First\" parent=\".\" instance=ExtResource(\"2\")]\n");
        let scenes = saved_scenes(&Project::open(folder.path()));
        assert_eq!(scenes.keys().collect::<Vec<_>>(), ["res://main.tscn"], "only where a script is");
        let reached = reached(scenes.values().map(Vec::as_slice), "res://a.gd");
        let shown: Vec<_> = reached.iter().map(|node| (node.path.as_str(), node.class.as_str(), node.unique)).collect();
        assert_eq!(shown, [("First", "Area3D", false), ("First/Circle", "MeshInstance3D", false)]);
        assert_eq!(actions(folder.path())[..3], ["jump", "two words", "ui_accept"]);
    }
}
