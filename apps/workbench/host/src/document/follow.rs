//! A node renamed or moved in its scene: the scenes that instance or inherit
//! that scene, and change this node or one under it, keep its path. Godot
//! leaves the old one there and loses the change; here they follow.

use super::duplicate::{remap_scene_path, replace_string_field, resolve_scene_path, split_path, visit_paths};
use super::reparent::relative_path;
use super::{scene_node_path, span};
use gdsyntax::resource::{self, Section};
use std::collections::{HashMap, HashSet};

/// The scenes of a project by `res://` path.
pub type Scenes = HashMap<String, String>;

fn within_root(root: &str, path: &str) -> String {
    match (root, path) {
        (".", path) => path.to_owned(),
        (root, ".") => root.to_owned(),
        (root, path) => format!("{root}/{path}"),
    }
}

/// Where the scene `target` is in the scene of this text: under each of its
/// instances, in those of the scenes it instances too, or at the root when it
/// inherits it.
fn places(text: &str, target: &str, scenes: &Scenes, above: &mut Vec<String>) -> Vec<String> {
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let files: HashMap<String, String> = sections
        .iter()
        .filter(|section| section.name().as_deref() == Some("ext_resource"))
        .filter_map(|section| Some((section.field_str("id")?, section.field_str("path")?)))
        .collect();
    let mut found = Vec::new();
    for section in &sections {
        let Some(path) = scene_node_path(section) else { continue };
        let Some(file) = section.field("instance").and_then(|value| value.ext_resource_id()).and_then(|id| files.get(&id)) else { continue };
        if file == target {
            found.push(path);
        } else if !above.contains(file)
            && let Some(text) = scenes.get(file)
        {
            above.push(file.clone());
            found.extend(places(text, target, scenes, above).iter().map(|inside| within_root(&path, inside)));
            above.pop();
        }
    }
    found
}

/// A scene that names a node by its old path, once it follows it.
#[derive(Debug, Default, PartialEq)]
pub struct Followed {
    pub text: String,
    /// The lines that may name the node, left as they are.
    pub doubts: Vec<String>,
}

/// The new paths, in this scene, of what `from` leads to in `target`.
fn mapping(text: &str, target: &str, from: &str, to: &str, scenes: &Scenes) -> Vec<(String, String)> {
    let mut roots = places(text, target, scenes, &mut Vec::new());
    roots.sort_by_key(String::len);
    let mut pairs = Vec::new();
    for root in roots {
        // An instance may be under a node of another one, which moves too.
        let after = follow_path(&root, &pairs).unwrap_or_else(|| root.clone());
        pairs.push((within_root(&root, from), within_root(&after, to)));
    }
    pairs
}

/// The text of another scene when the node at `from` of the scene `target`
/// goes to `to`. Nothing when this scene does not name it.
pub fn follow(text: &str, target: &str, from: &str, to: &str, scenes: &Scenes) -> Option<Followed> {
    let pairs = mapping(text, target, from, to, scenes);
    if pairs.is_empty() {
        return None;
    }
    let moved: HashMap<&str, String> = pairs.iter().map(|(from, to)| (from.as_str(), to.clone())).collect();
    let place = |path: &str| remap_scene_path(path, &moved).unwrap_or_else(|| path.to_owned());
    let old_name = split_path(from).1;
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let line_at = |at: usize| {
        let number = text[..at].matches('\n').count() + 1;
        format!("{number} - {}", text.lines().nth(number - 1).unwrap_or_default().trim())
    };
    let paths: HashSet<String> = sections.iter().filter_map(scene_node_path).collect();
    let mut doubts = Vec::new();
    // Another node already has the new path: two of them would be one.
    if let Some(section) = sections.iter().find(|section| scene_node_path(section).is_some_and(|path| place(&path) != path && paths.contains(&place(&path)))) {
        return Some(Followed { text: text.to_owned(), doubts: vec![line_at(span(section).start)] });
    }

    let mut edits = Vec::new();
    for section in &sections {
        let origin = scene_node_path(section);
        if let Some(origin) = &origin {
            let after = place(origin);
            if after != *origin {
                let (parent, name) = split_path(&after);
                if name != split_path(origin).1 {
                    replace_string_field(section, "name", name, &mut edits);
                }
                if parent != split_path(origin).0 {
                    replace_string_field(section, "parent", parent, &mut edits);
                }
            }
        }
        let fields: &[&str] = match section.name().as_deref() {
            Some("node") => &["owner"],
            Some("connection") => &["from", "to"],
            Some("editable") => &["path"],
            _ => &[],
        };
        for field in fields {
            if let Some(value) = section.field_str(field)
                && let Some(after) = remap_scene_path(&value, &moved)
            {
                replace_string_field(section, field, &after, &mut edits);
            }
        }
        let binds = section.field("binds");
        for value in section.properties().filter_map(|property| property.value()).chain(binds) {
            visit_paths(&value, &mut |path, argument| {
                let names = path.split(':').next().unwrap_or_default();
                if names.is_empty() {
                    return;
                }
                let Some((origin, target)) = origin.as_deref().and_then(|origin| Some((origin, resolve_scene_path(origin, &path)?))) else {
                    if names.split('/').any(|part| part.trim_start_matches('%') == old_name) {
                        doubts.push(line_at(span(argument).start));
                    }
                    return;
                };
                let (new_origin, new_target) = (place(origin), place(&target));
                if resolve_scene_path(&new_origin, &path).as_ref() != Some(&new_target) {
                    let path = relative_path(&new_origin, &new_target, &path[names.len()..]);
                    edits.push((span(argument), serde_json::json!(path).to_string()));
                }
            });
        }
    }
    let mut output = text.to_owned();
    edits.sort_unstable_by_key(|(span, _)| std::cmp::Reverse(span.start));
    for (span, value) in edits {
        output.replace_range(span, &value);
    }
    if output == text && doubts.is_empty() {
        return None;
    }
    Some(Followed { text: output, doubts })
}

/// The new path of a node of another scene, when it follows.
pub fn follow_path(path: &str, pairs: &[(String, String)]) -> Option<String> {
    remap_scene_path(path, &pairs.iter().map(|(from, to)| (from.as_str(), to.clone())).collect())
}

impl super::Document {
    /// This scene, open, follows a node of the scene `target` that was saved
    /// elsewhere: its text, what undo gives back, and `saved`, its file, when
    /// that was written too. Gives the new paths of its nodes.
    pub fn follow_node(&mut self, target: &str, from: &str, to: &str, scenes: &Scenes, saved: Option<(&str, &str)>) -> Vec<(String, String)> {
        let pairs = mapping(&self.text, target, from, to, scenes);
        let followed = |text: &str| follow(text, target, from, to, scenes).map(|followed| followed.text);
        if let Some(text) = followed(&self.text) {
            self.text = text;
        }
        if let Some((_, after)) = saved.filter(|(before, _)| *before == self.saved) {
            self.saved = after.to_owned();
        }
        let turn = |path: &mut String| {
            if let Some(after) = follow_path(path, &pairs) {
                *path = after;
            }
        };
        for edit in self.undo.iter_mut().chain(&mut self.redo) {
            for text in [&mut edit.previous_text, &mut edit.next_text] {
                if let Some(after) = followed(text) {
                    *text = after;
                }
            }
            match &mut edit.kind {
                super::EditKind::Transform { changes, .. } => changes.iter_mut().for_each(|change| turn(&mut change.path)),
                super::EditKind::Reload { before, after, .. } => before.iter_mut().chain(after).for_each(&turn),
            }
            edit.moves.iter_mut().for_each(|(from, to)| {
                turn(from);
                turn(to);
            });
        }
        self.moved.iter_mut().for_each(|(from, to)| {
            turn(from);
            turn(to);
        });
        pairs
    }

    /// The paths of this scene's nodes that changed since it was saved, in order.
    /// Once it is saved, they are told to the other scenes.
    pub fn take_moved(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.moved)
    }

    pub(super) fn note_moved(&mut self, moves: impl IntoIterator<Item = (String, String)>) {
        for (from, to) in moves {
            // Undone before it was saved: nothing happened.
            if self.moved.last().is_some_and(|(before, after)| *before == to && *after == from) {
                self.moved.pop();
            } else {
                self.moved.push((from, to));
            }
        }
    }

    /// The last edit pasted nodes that were cut from this scene: they moved.
    pub fn pasted_from(&mut self, moves: Vec<(String, String)>) {
        if let Some(edit) = self.undo.last_mut() {
            edit.moves.clone_from(&moves);
            self.note_moved(moves);
        }
    }

    /// Whether a node cut after `place` edits was already pasted.
    pub fn pasted_since(&self, place: usize, node: &str) -> bool {
        self.undo.iter().skip(place).any(|edit| edit.moves.iter().any(|(from, _)| from == node))
    }
}

#[cfg(test)]
mod tests {
    use crate::system::PathText as _;
    use super::*;

    const COIN: &str = "[gd_scene format=3]\n\n[node name=\"Coin\" type=\"Area3D\"]\n\n[node name=\"Body\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Mesh\" type=\"Node3D\" parent=\"Body\"]\n";
    const CHEST: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n\n[node name=\"Chest\" type=\"Node3D\"]\n\n[node name=\"Coin\" parent=\".\" instance=ExtResource(\"1\")]\n";
    const STAGE: &str = concat!(
        "[gd_scene format=3]\n\n",
        "[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n",
        "[ext_resource type=\"PackedScene\" path=\"res://chest.tscn\" id=\"2\"]\n\n",
        "[node name=\"Stage\" type=\"Node3D\"]\nlook = NodePath(\"A/Body/Mesh:position\")\nother = NodePath(\"Body\")\n\n",
        "[node name=\"Body\" type=\"Node3D\" parent=\".\"]\n\n",
        "[node name=\"A\" parent=\".\" instance=ExtResource(\"1\")]\n\n",
        "[node name=\"Body\" parent=\"A\" index=\"0\"]\nvisible = false\n\n",
        "[node name=\"Lamp\" type=\"Node3D\" parent=\"A/Body\"]\nto = NodePath(\"../../../Body\")\n\n",
        "[node name=\"Chest\" parent=\".\" instance=ExtResource(\"2\")]\n\n",
        "[node name=\"Mesh\" parent=\"Chest/Coin/Body\" index=\"0\"]\nvisible = false\n\n",
        "[connection signal=\"ready\" from=\"A/Body/Lamp\" to=\"Body\" method=\"show\"]\n\n",
        "[editable path=\"A\"]\n[editable path=\"Chest/Coin\"]\n",
    );

    fn scenes() -> Scenes {
        [("res://coin.tscn", COIN), ("res://chest.tscn", CHEST), ("res://stage.tscn", STAGE)].map(|(path, text)| (path.to_owned(), text.to_owned())).into()
    }

    fn turn(text: &str, from: &str, to: &str) -> Option<Followed> {
        follow(text, "res://coin.tscn", from, to, &scenes())
    }

    #[test]
    fn a_renamed_node_keeps_its_changes_in_every_instance() {
        let followed = turn(STAGE, "Body", "Corps").unwrap();
        assert_eq!(followed.doubts, Vec::<String>::new());
        let expected = STAGE
            .replace("A/Body", "A/Corps")
            .replace("Coin/Body", "Coin/Corps")
            .replace("name=\"Body\" parent=\"A\"", "name=\"Corps\" parent=\"A\"");
        assert_eq!(followed.text, expected);
        assert_eq!(turn(&expected, "Corps", "Body").unwrap().text, STAGE, "and back");
        assert_eq!(turn(CHEST, "Body", "Corps"), None, "it says nothing of the node");
        assert_eq!(turn(COIN, "Body", "Corps"), None);
    }

    #[test]
    fn a_moved_node_has_its_paths_written_again() {
        let followed = turn(STAGE, "Body/Mesh", "Mesh").unwrap();
        assert!(followed.text.contains("look = NodePath(\"A/Mesh:position\")"), "{}", followed.text);
        assert!(followed.text.contains("[node name=\"Mesh\" parent=\"Chest/Coin\" index=\"0\"]"), "{}", followed.text);
        // A node under the moved one points outside of it.
        let followed = turn(STAGE, "Body", "Group/Body").unwrap();
        assert!(followed.text.contains("parent=\"A/Group/Body\"]\nto = NodePath(\"../../../../Body\")"), "{}", followed.text);
        assert!(followed.text.contains("[node name=\"Body\" parent=\"A/Group\" index=\"0\"]"), "{}", followed.text);
    }

    #[test]
    fn an_inherited_scene_follows_from_its_root() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n\n[node name=\"Big\" instance=ExtResource(\"1\")]\n\n[node name=\"Mesh\" parent=\"Body\" index=\"0\"]\nvisible = false\n";
        assert_eq!(turn(scene, "Body", "Corps").unwrap().text, scene.replace("parent=\"Body\"", "parent=\"Corps\""));
    }

    #[test]
    fn an_instance_under_a_node_of_another_follows_both() {
        let scene = STAGE.replace("[node name=\"Lamp\" type=\"Node3D\" parent=\"A/Body\"]\nto = NodePath(\"../../../Body\")", "[node name=\"In\" parent=\"A/Body\" instance=ExtResource(\"1\")]\n\n[node name=\"Body\" parent=\"A/Body/In\"]");
        let followed = turn(&scene, "Body", "Corps").unwrap().text;
        assert!(followed.contains("[node name=\"Corps\" parent=\"A/Corps/In\"]"), "{followed}");
        assert_eq!(turn(&followed, "Corps", "Body").unwrap().text, scene);
    }

    #[test]
    fn what_cannot_be_told_is_left_and_said() {
        // The new name is taken there.
        let scene = STAGE.replace("name=\"Lamp\" type=\"Node3D\" parent=\"A/Body\"", "name=\"Corps\" type=\"Node3D\" parent=\"A\"");
        let followed = turn(&scene, "Body", "Corps").unwrap();
        assert_eq!((followed.text, followed.doubts.len()), (scene, 1));
        // A track does not say from where it starts.
        let scene = STAGE.replace("[node name=\"Stage\"", "[sub_resource type=\"Animation\" id=\"3\"]\ntracks/0/path = NodePath(\"A/Body:visible\")\n\n[node name=\"Stage\"");
        let followed = turn(&scene, "Body", "Corps").unwrap();
        assert_eq!(followed.doubts, ["7 - tracks/0/path = NodePath(\"A/Body:visible\")"]);
    }

    #[test]
    fn an_open_scene_follows_with_its_history() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().real().unwrap().join("stage.tscn");
        std::fs::write(&path, STAGE).unwrap();
        let mut document = super::super::Document::open(path).unwrap();
        let change = document.rename("A/Body/Lamp", "Lampe", &[]).unwrap().unwrap();
        document.commit_reload(change).unwrap();
        assert_eq!(document.moved, [("A/Body/Lamp".to_owned(), "A/Body/Lampe".to_owned())]);
        let saved = turn(STAGE, "Body", "Corps").unwrap().text;
        document.follow_node("res://coin.tscn", "Body", "Corps", &scenes(), Some((STAGE, &saved)));
        assert!(document.dirty() && document.text().contains("name=\"Lampe\" type=\"Node3D\" parent=\"A/Corps\""));
        assert_eq!(document.moved, [("A/Corps/Lamp".to_owned(), "A/Corps/Lampe".to_owned())]);
        document.undo();
        assert!(!document.dirty() && document.text() == saved && document.moved.is_empty());
        document.redo();
        assert_eq!(document.moved.len(), 1);
    }
}
