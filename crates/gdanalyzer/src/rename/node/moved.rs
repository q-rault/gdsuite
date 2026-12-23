//! Moving a node of a scene under another parent: the paths that lead to it,
//! through it, or from it and the nodes under it.
//!
//! A path is followed in the scene as it was, then as it will be. When it no
//! longer leads to the same node, it is written again from where it starts.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use super::{
    NodeRenamed, Parsed, PathEdit, Tree, TreeNode, Use, in_other_scenes, inside, is_plain, node_of,
    parent, parts, places_of, rename_node, texts, trees_of,
};
use crate::ast::{Kind, NodeId};
use crate::project::Project;
use crate::rename::{Doubt, RenameError};
use crate::scene::SceneIndex;
use crate::script::ParsedScript;

/// The changes to the scripts when the node at `node` (`Body/Shape`, from the
/// root) of the scene at `scene` goes to `new_path`, its whole new path
/// (`Head/Shape`). The last name may change too. The project must have the
/// scene as it was before the move: give the text of an unsaved one with
/// [`Project::add_text`].
///
/// Scene files are not changed: an editor moves the node there. The places in
/// other scenes that name it are doubts, and so are those that use the parent
/// of the moved node, which is another one now.
pub fn move_node(
    project: &Project,
    scene: &str,
    node: &str,
    new_path: &str,
) -> Result<NodeRenamed, RenameError> {
    let index = SceneIndex::new(project);
    if index.scene(scene).is_none_or(|s| s.node(node).is_none()) {
        return Err(RenameError::NotFound);
    }
    if new_path == node {
        return Ok(NodeRenamed::default());
    }
    if node == "." {
        return Err(RenameError::NotRenamable("the root of a scene".to_string()));
    }
    let (new_parent, new_name) = new_path.rsplit_once('/').unwrap_or((".", new_path));
    if Some(new_parent) == parent(node) {
        return rename_node(project, scene, node, new_name);
    }
    if new_name.is_empty() || new_name.contains(['.', ':', '@', '"', '%']) {
        return Err(RenameError::InvalidName(new_name.to_string()));
    }
    let moved = (scene.to_string(), node.to_string());
    let trees = trees_of(&index, &moved);
    let own = trees.iter().find(|tree| tree.scene == scene);
    let has = |path: &str| own.is_some_and(|tree| tree.nodes.contains_key(path));
    if !has(new_parent) || within(new_parent, node) {
        return Err(RenameError::NotFound);
    }
    if has(new_path) {
        return Err(RenameError::Taken(format!("the node {new_path}")));
    }

    let mut doubts = in_other_scenes(&index, &trees, scene);
    let parsed = Parsed::new(project);
    let places = places_of(project, &trees, &parsed);
    let moves: Vec<Move> = trees
        .iter()
        .map(|tree| Move::new(tree, node, new_path))
        .collect();
    let old_name = node.rsplit('/').next().unwrap_or(node);
    let mut edits: BTreeSet<PathEdit> = BTreeSet::new();
    let none = BTreeSet::new();
    for path in project.script_paths() {
        let places = places.get(&path).unwrap_or(&none);
        let Some(source) = project
            .source(&path)
            .filter(|source| !places.is_empty() || source.contains(old_name))
        else {
            continue;
        };
        let Some(script) = parsed.get(&path) else {
            continue;
        };
        let mut search = Search {
            path: &path,
            source: &source,
            script: &script,
            trees: &trees,
            moves: &moves,
            places,
            old_name,
            edits: &mut edits,
            doubts: &mut doubts,
        };
        search.run();
    }
    Ok(NodeRenamed {
        edits: edits.into_iter().collect(),
        doubts: doubts.into_iter().collect(),
    })
}

/// Whether `path` is `node` or under it.
fn within(path: &str, node: &str) -> bool {
    path.strip_prefix(node)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What the move does to one scene.
struct Move {
    /// The paths of the node, before and after: several in a scene that
    /// instances its scene more than once.
    paths: Vec<(String, String)>,
    /// The scene after the move; `None` when it doesn't have the node.
    after: Option<Tree>,
}

impl Move {
    fn new(tree: &Tree, node: &str, new_path: &str) -> Move {
        let paths = tree.targets.iter().map(|target| {
            // Where the scene of the node is in this one.
            let root = target
                .strip_suffix(node)
                .and_then(|root| root.strip_suffix('/'))
                .unwrap_or(".");
            (target.clone(), inside(root, new_path))
        });
        let mut moved = Move {
            paths: paths.collect(),
            after: None,
        };
        if !moved.paths.is_empty() {
            let nodes = tree.nodes.iter().map(|(path, node)| {
                let node = TreeNode {
                    owner: moved.to(&node.owner),
                    unique: node.unique,
                    script: None,
                };
                (moved.to(path), node)
            });
            moved.after = Some(Tree {
                scene: tree.scene.clone(),
                nodes: nodes.collect(),
                target: None,
                targets: BTreeSet::new(),
            });
        }
        moved
    }

    /// Where the node at `path` is after the move.
    fn to(&self, path: &str) -> String {
        self.paths
            .iter()
            .find(|(from, _)| within(path, from))
            .map_or_else(
                || path.to_string(),
                |(from, to)| format!("{to}{}", &path[from.len()..]),
            )
    }
}

/// The parts that lead from a node to another, without a unique name.
fn relative(from: &str, to: &str) -> Vec<String> {
    let names = |path: &str| -> Vec<String> {
        match path {
            "." => vec![],
            path => path.split('/').map(str::to_string).collect(),
        }
    };
    let (from, to) = (names(from), names(to));
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts = vec!["..".to_string(); from.len() - shared];
    parts.extend_from_slice(&to[shared..]);
    parts
}

/// The parts that lead to the last of `found` once moved, from the node at
/// `from`. `names` led to each of `found` before. A unique name stays while
/// the node is still under it.
fn rewritten(
    after: &Tree,
    moved: &Move,
    from: &str,
    names: &[String],
    found: &[String],
) -> Vec<String> {
    let Some(target) = found.last().map(|node| moved.to(node)) else {
        return vec![];
    };
    for (at, name) in names.iter().enumerate().take(found.len()).rev() {
        let unique = moved.to(&found[at]);
        if !name.starts_with('%') {
            continue;
        }
        // The node it is looked up from, and the way there.
        let (base, mut parts) = match at {
            0 => (from.to_string(), vec![]),
            at => (
                moved.to(&found[at - 1]),
                rewritten(after, moved, from, &names[..at], &found[..at]),
            ),
        };
        let name = unique.rsplit('/').next().unwrap_or(&unique);
        if within(&target, &unique) && after.unique(&base, name).as_ref() == Some(&unique) {
            parts.push(format!("%{name}"));
            parts.extend(relative(&unique, &target));
            return parts;
        }
    }
    relative(from, &target)
}

struct Search<'a> {
    path: &'a str,
    source: &'a str,
    script: &'a ParsedScript,
    trees: &'a [Tree],
    /// By the same places as `trees`.
    moves: &'a [Move],
    /// The scenes and the nodes that run the script.
    places: &'a BTreeSet<(usize, &'a str)>,
    old_name: &'a str,
    edits: &'a mut BTreeSet<PathEdit>,
    doubts: &'a mut BTreeSet<Doubt>,
}

impl Search<'_> {
    fn doubt(&mut self, line: i32, reason: &str) {
        self.doubts.insert(Doubt {
            path: self.path.to_string(),
            line,
            reason: reason.to_string(),
        });
    }

    fn run(&mut self) {
        // The parents a path starts from: the path makes up for the change.
        let mut settled: HashSet<NodeId> = HashSet::new();
        for (id, text, kind, base) in texts(self.script) {
            settled.extend(base);
            self.path_at(id, text, kind, base);
        }
        let mut parents = vec![];
        for (i, node) in self.script.tree.nodes.iter().enumerate() {
            let id = NodeId(i as u32);
            if let Some(base) = self.parent_call(id) {
                settled.extend(base);
                parents.push((id, node.start_line));
            }
        }
        for (id, line) in parents {
            let changes = |&(at, from): &(usize, &str)| {
                let (tree, moved) = (&self.trees[at], &self.moves[at]);
                node_of(self.script, tree, from, id)
                    .is_some_and(|node| self.after(at, from, id) != Some(moved.to(&node)))
            };
            if !settled.contains(&id) && self.places.iter().any(changes) {
                self.doubt(line, PARENT);
            }
        }
    }

    /// Whether an expression is `get_parent()`, and what it is called on.
    fn parent_call(&self, id: NodeId) -> Option<Option<NodeId>> {
        let Kind::Call {
            callee,
            arguments,
            function_name,
            ..
        } = &self.script.tree[id].kind
        else {
            return None;
        };
        if function_name != "get_parent" || !arguments.is_empty() {
            return None;
        }
        match callee.map(|callee| &self.script.tree[callee].kind) {
            Some(Kind::Subscript { base, .. }) => Some(*base),
            _ => Some(None),
        }
    }

    /// The node an expression gives after the move, once its paths are
    /// written again: the same one, but for a parent.
    fn after(&self, at: usize, from: &str, expression: NodeId) -> Option<String> {
        match self.parent_call(expression) {
            Some(Some(base)) => parent(&self.after(at, from, base)?).map(str::to_string),
            Some(None) => parent(&self.moves[at].to(from)).map(str::to_string),
            None => {
                let node = node_of(self.script, &self.trees[at], from, expression)?;
                Some(self.moves[at].to(&node))
            }
        }
    }

    /// One text that may be a path that the move changes.
    fn path_at(&mut self, id: NodeId, text: &str, kind: Use, base: Option<NodeId>) {
        let names = parts(text);
        let line = self.script.tree[id].start_line;
        let named = names
            .iter()
            .any(|part| part.strip_prefix('%').unwrap_or(part) == self.old_name);
        if text.starts_with('/') {
            if named && (kind != Use::Text || text.starts_with("/root/")) {
                self.doubt(line, "an absolute path");
            }
            return;
        }
        // A property alone, `^":position"`, or no path at all.
        if names.iter().all(String::is_empty) {
            return;
        }
        let up = names.iter().all(|part| matches!(part.as_str(), ".." | "."));
        if up && kind == Use::Text {
            return;
        }

        // What the path becomes for each node that runs the script; `None`
        // when it stays. Only where it leads the furthest: it was broken in
        // the other scenes already, or ends with nodes made by the game.
        let mut furthest = 0;
        let mut known = false;
        let mut answers: BTreeMap<Option<Vec<String>>, &str> = BTreeMap::new();
        for &(at, from) in self.places {
            let (tree, moved) = (&self.trees[at], &self.moves[at]);
            let (Some(before), Some(from)) = (match base {
                Some(base) => (
                    node_of(self.script, tree, from, base),
                    self.after(at, from, base),
                ),
                None => (Some(from.to_string()), Some(moved.to(from))),
            }) else {
                continue;
            };
            known = true;
            let found = tree.follow(&before, &names);
            if found.len() < furthest {
                continue;
            }
            if found.len() > furthest {
                furthest = found.len();
                answers.clear();
            }
            let answer = moved.after.as_ref().and_then(|after| {
                let target = moved.to(found.last().unwrap_or(&before));
                let now = after.follow(&from, &names[..found.len()]);
                if now.len() == found.len() && now.last().unwrap_or(&from) == &target {
                    return None;
                }
                let mut parts = match found.is_empty() {
                    true => relative(&from, &target),
                    false => rewritten(after, moved, &from, &names, &found),
                };
                parts.extend_from_slice(&names[found.len()..]);
                if parts.is_empty() {
                    parts.push(".".to_string());
                }
                Some(parts)
            });
            answers.entry(answer).or_insert(&tree.scene);
        }

        if !known {
            if named && kind == Use::Path {
                let reason = match self.places.is_empty() && base.is_none() {
                    true => "a path in a script that no scene has",
                    false => "a path from a node the files don't tell",
                };
                self.doubt(line, reason);
            }
            return;
        }
        let Some(new) = answers.keys().flatten().next().cloned() else {
            return;
        };
        if kind == Use::Text {
            if furthest == names.len() {
                self.doubt(line, "the path in a string");
            }
            return;
        }
        if up {
            return self.doubt(line, PARENT);
        }
        let other = answers
            .iter()
            .find(|(answer, _)| answer.as_ref() != Some(&new));
        if let Some((_, scene)) = other {
            let reason = format!("a node in {scene} needs another path");
            return self.doubt(line, &reason);
        }
        if !self.replace(id, text, &new) {
            self.doubt(line, "the path isn't written there as it reads");
        }
    }

    /// Writes the parts `new` in place of the path `text`. False when it is
    /// written with escapes.
    fn replace(&mut self, id: NodeId, text: &str, new: &[String]) -> bool {
        let node = &self.script.tree[id];
        let (start, end) = (usize::from(node.span.start()), usize::from(node.span.end()));
        let whole = &self.source[start..end];
        let path = new.join("/");
        // The property after it stays.
        let old = text.split(':').next().unwrap_or_default();
        let edit = match quoted(whole, text) {
            Some((at, quote)) => {
                let raw = whole[..at].contains('r');
                let written = path.replace('\\', "\\\\");
                let written = written.replace(quote, &format!("\\{quote}"));
                if raw && written != path {
                    return false;
                }
                (start + at, start + at + old.len(), written)
            }
            None if !matches!(node.kind, Kind::GetNode { .. }) => return false,
            None => {
                let plain = new
                    .iter()
                    .all(|part| is_plain(part.strip_prefix('%').unwrap_or(part)));
                let written = match plain {
                    true if path.starts_with('%') && !whole.starts_with('$') => path,
                    true => format!("${path}"),
                    false => {
                        let escaped = path.replace('\\', "\\\\").replace('"', "\\\"");
                        format!("$\"{escaped}\"")
                    }
                };
                (start, end, written)
            }
        };
        let (start, end, text) = edit;
        self.edits.insert(PathEdit {
            path: self.path.to_string(),
            line: node.start_line,
            start,
            end,
            text,
        });
        true
    }
}

const PARENT: &str = "the parent of the moved node, which is another one now";

/// Where `text` starts in a literal that is all between one pair of quotes,
/// as it reads, and which quote.
fn quoted(whole: &str, text: &str) -> Option<(usize, char)> {
    let first = whole.find(['"', '\''])?;
    if !whole[..first]
        .chars()
        .all(|c| matches!(c, '$' | '^' | '&' | 'r') || c.is_whitespace())
    {
        return None;
    }
    let quote = whole[first..].chars().next()?;
    let marks = whole[first..].len() - whole[first..].trim_start_matches(quote).len();
    let marks = if marks >= 3 { 3 } else { 1 };
    let inner = whole
        .get(first + marks..whole.len().checked_sub(marks)?)
        .filter(|_| whole.ends_with(quote))?;
    (inner == text).then_some((first + marks, quote))
}

#[cfg(test)]
mod tests {
    use super::super::apply_paths;
    use super::*;

    const PLAYER: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://player.gd\" id=\"1\"]\n[ext_resource type=\"Script\" path=\"res://camera.gd\" id=\"2\"]\n\n[node name=\"Player\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n\n[node name=\"Target\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Camera\" type=\"Camera3D\" parent=\"Target\"]\nscript = ExtResource(\"2\")\n\n[node name=\"Lens\" type=\"Node3D\" parent=\"Target/Camera\"]\n\n[node name=\"Skin\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Coins\" type=\"Label3D\" parent=\"Skin\"]\nunique_name_in_owner = true\n\n[node name=\"Shade\" type=\"Label3D\" parent=\"Skin/Coins\"]\n\n[node name=\"Jump\" type=\"AudioStreamPlayer\" parent=\".\"]\n\n[node name=\"Left hand\" type=\"Node3D\" parent=\".\"]\n";
    const LEVEL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://player.tscn\" id=\"1\"]\n[ext_resource type=\"Script\" path=\"res://level.gd\" id=\"2\"]\n\n[node name=\"Level\" type=\"Node3D\"]\nscript = ExtResource(\"2\")\n\n[node name=\"One\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Two\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Group\" type=\"Node3D\" parent=\".\"]\n";

    fn script(line: &str) -> String {
        format!("extends Node3D\n\n\nfunc f(other: Node) -> void:\n\t{line}\n")
    }

    /// The line of the script `path`, and the doubts, after a move.
    fn moved(
        files: &[(&str, &str)],
        path: &str,
        line: &str,
        (scene, node, to): (&str, &str, &str),
    ) -> (String, Vec<String>) {
        let mut project = Project::new();
        for (path, text) in files {
            project.add_text(path, text);
        }
        project.add_script(path, &script(line));
        let found = move_node(&project, scene, node, to).unwrap();
        assert!(found.edits.iter().all(|edit| edit.path == path));
        let after = apply_paths(&script(line), &found.edits);
        let after = after.split_once(":\n\t").unwrap().1.trim_end().to_string();
        let doubts = found.doubts.into_iter().map(|d| d.reason).collect();
        (after, doubts)
    }

    fn check(path: &str, node: &str, to: &str, cases: &[(&str, &str)]) {
        for (before, after) in cases {
            assert_eq!(
                moved(
                    &[("res://player.tscn", PLAYER)],
                    path,
                    before,
                    ("res://player.tscn", node, to)
                ),
                (after.to_string(), vec![]),
                "{before}"
            );
        }
    }

    #[test]
    fn every_way_to_write_the_path() {
        check(
            "res://player.gd",
            "Jump",
            "Target/Jump",
            &[
                ("$Jump.play()", "$Target/Jump.play()"),
                ("$'Jump'.play()", "$'Target/Jump'.play()"),
                ("get_node(\"Jump\")", "get_node(\"Target/Jump\")"),
                ("has_node(^\"./Jump\")", "has_node(^\"Target/Jump\")"),
                ("print(^\"Jump:pitch\")", "print(^\"Target/Jump:pitch\")"),
                ("$Jump/Made.hide()", "$Target/Jump/Made.hide()"),
                (
                    "$Skin.get_node(\"../Jump\")",
                    "$Skin.get_node(\"../Target/Jump\")",
                ),
                ("$Target.hide()", "$Target.hide()"),
                ("$Made/Jump.hide()", "$Made/Jump.hide()"),
                ("print($Jump, $Jump)", "print($Target/Jump, $Target/Jump)"),
            ],
        );
    }

    #[test]
    fn a_node_with_others_under_it() {
        check(
            "res://player.gd",
            "Target",
            "Skin/Target",
            &[
                ("$Target/Camera.hide()", "$Skin/Target/Camera.hide()"),
                (
                    "$Target/Camera.get_node(\"Lens\")",
                    "$Skin/Target/Camera.get_node(\"Lens\")",
                ),
                (
                    "$Target.get_node(\"../Jump\")",
                    "$Skin/Target.get_node(\"../../Jump\")",
                ),
            ],
        );
    }

    #[test]
    fn quotes_where_the_new_path_needs_them() {
        check(
            "res://player.gd",
            "Jump",
            "Left hand/Jump",
            &[("$Jump.play()", "$\"Left hand/Jump\".play()")],
        );
        check(
            "res://player.gd",
            "Left hand",
            "Skin/Hand",
            &[("$\"Left hand\".hide()", "$\"Skin/Hand\".hide()")],
        );
    }

    #[test]
    fn unique_names_stay() {
        check(
            "res://player.gd",
            "Skin/Coins",
            "Target/Coins",
            &[
                ("%Coins.hide()", "%Coins.hide()"),
                ("%Coins/Shade.hide()", "%Coins/Shade.hide()"),
                ("$Skin/Coins.hide()", "$Target/Coins.hide()"),
                (
                    "%Coins.get_node(\"../../Jump\")",
                    "%Coins.get_node(\"../../Jump\")",
                ),
            ],
        );
        check(
            "res://player.gd",
            "Skin/Coins/Shade",
            "Skin/Shade",
            &[
                (
                    "%Coins.get_node(^\"Shade\")",
                    "%Coins.get_node(^\"../Shade\")",
                ),
                ("%Coins/Shade.hide()", "$Skin/Shade.hide()"),
            ],
        );
        check(
            "res://player.gd",
            "Skin/Coins",
            "Money",
            &[
                ("%Coins.hide()", "%Money.hide()"),
                ("%Coins/Shade.hide()", "%Money/Shade.hide()"),
            ],
        );
    }

    #[test]
    fn a_script_on_the_moved_node() {
        check(
            "res://camera.gd",
            "Target/Camera",
            "Camera",
            &[
                ("$Lens.hide()", "$Lens.hide()"),
                ("$\"../../Jump\".play()", "$\"../Jump\".play()"),
                ("$\"../Made\".play()", "$\"../Target/Made\".play()"),
                (
                    "get_parent().get_node(\"../Jump\")",
                    "get_parent().get_node(\"Jump\")",
                ),
                ("owner.get_node(\"Jump\")", "owner.get_node(\"Jump\")"),
                ("$Lens.get_parent().hide()", "$Lens.get_parent().hide()"),
            ],
        );
    }

    #[test]
    fn what_the_files_do_not_tell_is_a_doubt() {
        let files = [("res://player.tscn", PLAYER)];
        let jump = ("res://player.tscn", "Jump", "Target/Jump");
        for (line, reason) in [
            (
                "other.get_node(\"Jump\")",
                "a path from a node the files don't tell",
            ),
            ("get_node(\"/root/Player/Jump\")", "an absolute path"),
            ("other.call(\"f\", \"Jump\")", "the path in a string"),
            (
                "get_node(\"J\\u0075mp\")",
                "the path isn't written there as it reads",
            ),
            ("$Jump.get_parent().hide()", PARENT),
        ] {
            let (after, doubts) = moved(&files, "res://player.gd", line, jump);
            let unchanged = !line.starts_with('$');
            assert!(!unchanged || after == line, "{after}");
            assert_eq!(doubts, [reason], "{line}");
        }
        let camera = ("res://player.tscn", "Target/Camera", "Camera");
        for line in ["get_parent().hide()", "self.get_parent()", "$\"..\".hide()"] {
            assert_eq!(
                moved(&files, "res://camera.gd", line, camera),
                (line.to_string(), vec![PARENT.to_string()])
            );
        }
        for other in ["other.Jump = 1", "pass # $Jump", "print(\"$Jump\")"] {
            assert_eq!(
                moved(&files, "res://player.gd", other, jump),
                (other.to_string(), vec![])
            );
        }
    }

    #[test]
    fn scenes_that_instance_the_node() {
        let files = [("res://player.tscn", PLAYER), ("res://level.tscn", LEVEL)];
        let jump = ("res://player.tscn", "Jump", "Target/Jump");
        for (before, after) in [
            ("$One/Jump.play()", "$One/Target/Jump.play()"),
            ("$Two/Jump.play()", "$Two/Target/Jump.play()"),
            ("$One/%Coins.hide()", "$One/%Coins.hide()"),
        ] {
            assert_eq!(
                moved(&files, "res://level.gd", before, jump),
                (after.to_string(), vec![])
            );
        }
        // The instance itself.
        let one = ("res://level.tscn", "One", "Group/One");
        for (before, after) in [
            ("$One/Jump.play()", "$Group/One/Jump.play()"),
            ("$One/%Coins.hide()", "$Group/One/%Coins.hide()"),
            ("$Two.hide()", "$Two.hide()"),
        ] {
            assert_eq!(
                moved(&files, "res://level.gd", before, one),
                (after.to_string(), vec![])
            );
        }
        let hat = format!("{LEVEL}\n[node name=\"Hat\" type=\"Node3D\" parent=\"One/Jump\"]\n");
        let files = [files[0], ("res://level.tscn", &hat)];
        assert_eq!(
            moved(&files, "res://level.gd", "pass", jump).1,
            ["the node's path in a scene that uses it"]
        );
    }

    #[test]
    fn a_node_put_in_an_imported_model() {
        let robot = "\n[node name=\"Robot\" parent=\".\" instance=ExtResource(\"3\")]\n\n[node name=\"Gun\" type=\"Node3D\" parent=\"Robot/Skeleton/Arm\"]\n";
        let scene = format!("{PLAYER}{robot}").replace(
            "\n\n[node name=\"Player\"",
            "\n[ext_resource type=\"PackedScene\" path=\"res://robot.glb\" id=\"3\"]\n\n[node name=\"Player\"",
        );
        let files = [("res://player.tscn", scene.as_str())];
        for (before, after, node, to) in [
            (
                "$Robot/Skeleton/Arm/Gun.hide()",
                "$Skin/Gun.hide()",
                "Robot/Skeleton/Arm/Gun",
                "Skin/Gun",
            ),
            (
                "$Jump.play()",
                "$Robot/Skeleton/Arm/Jump.play()",
                "Jump",
                "Robot/Skeleton/Arm/Jump",
            ),
        ] {
            assert_eq!(
                moved(
                    &files,
                    "res://player.gd",
                    before,
                    ("res://player.tscn", node, to)
                ),
                (after.to_string(), vec![])
            );
        }
    }

    #[test]
    fn a_script_shared_with_another_scene() {
        let friend = PLAYER.replace("\"Player\"", "\"Friend\"");
        let jump = ("res://player.tscn", "Jump", "Target/Jump");
        let files = [
            ("res://player.tscn", PLAYER),
            ("res://friend.tscn", friend.as_str()),
        ];
        assert_eq!(
            moved(&files, "res://player.gd", "$Jump.play()", jump),
            (
                "$Jump.play()".to_string(),
                vec!["a node in res://friend.tscn needs another path".to_string()]
            )
        );
        let without = friend.replace("\"Jump\"", "\"Hop\"");
        let files = [files[0], ("res://friend.tscn", without.as_str())];
        assert_eq!(
            moved(&files, "res://player.gd", "$Jump.play()", jump),
            ("$Target/Jump.play()".to_string(), vec![]),
            "the path was broken there already"
        );
    }

    #[test]
    fn refuses_what_godot_refuses() {
        let mut project = Project::new();
        project.add_text("res://player.tscn", PLAYER);
        project.add_script("res://player.gd", &script("$Jump.play()"));
        let to = |node, path| move_node(&project, "res://player.tscn", node, path);
        assert_eq!(to("Nobody", "Skin/Nobody"), Err(RenameError::NotFound));
        assert_eq!(to("Jump", "Nobody/Jump"), Err(RenameError::NotFound));
        assert_eq!(
            to("Target", "Target/Camera/Target"),
            Err(RenameError::NotFound)
        );
        assert_eq!(
            to("Target/Camera/Lens", "Skin/Coins"),
            Err(RenameError::Taken("the node Skin/Coins".into()))
        );
        assert_eq!(
            to("Jump", "Skin/"),
            Err(RenameError::InvalidName(String::new()))
        );
        assert!(matches!(
            to(".", "Skin/Player"),
            Err(RenameError::NotRenamable(_))
        ));
        assert_eq!(to("Jump", "Jump"), Ok(NodeRenamed::default()));
        // Under the same parent, it is a rename.
        assert_eq!(to("Jump", "Hop").unwrap().edits[0].text, "Hop");
    }
}
