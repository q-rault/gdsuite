//! Renaming a node of a scene, or moving it ([`move_node`]): the paths to it in the scripts, `$Enemy/Body`,
//! `%Enemy`, `get_node("Enemy")` and `^"Enemy"`.
//!
//! A path is followed from every node that has the script, or a script that
//! extends it, in every scene: the renamed one, those that instance or
//! inherit it, and those that don't have it. Only a name that leads to the
//! renamed node changes. Where the files can't tell, there is a [`Doubt`].

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::rc::Rc;

use super::{Doubt, RenameError, chain_of};
use crate::ast::{Kind, NodeId};
use crate::project::Project;
use crate::scene::{Attached, SceneIndex};
use crate::script::ParsedScript;
use crate::variant::Variant;

mod moved;

pub use moved::move_node;

/// Bytes of a script to replace, to follow a node's new name or place.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct PathEdit {
    /// The `res://` path of the script.
    pub path: String,
    /// Its line, from 1.
    pub line: i32,
    pub start: usize,
    pub end: usize,
    /// What takes their place: the new name, or the whole path when it now
    /// needs quotes.
    pub text: String,
}

/// What a node's new name or place changes in the scripts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeRenamed {
    /// By script and position, without overlaps.
    pub edits: Vec<PathEdit>,
    /// Places that may name the node, left as they are.
    pub doubts: Vec<Doubt>,
}

/// The changes to the scripts when the node at `node` (`Body/Shape`, from the
/// root) of the scene at `scene` takes the name `new_name`. The project must
/// have the scene as it was before the rename: give the text of an unsaved
/// one with [`Project::add_text`].
///
/// Scene files are not changed: an editor renames the node there. The places
/// in other scenes that name it are doubts.
pub fn rename_node(
    project: &Project,
    scene: &str,
    node: &str,
    new_name: &str,
) -> Result<NodeRenamed, RenameError> {
    if new_name.is_empty() || new_name.contains(['.', ':', '@', '/', '"', '%']) {
        return Err(RenameError::InvalidName(new_name.to_string()));
    }
    let index = SceneIndex::new(project);
    if index.scene(scene).is_none_or(|s| s.node(node).is_none()) {
        return Err(RenameError::NotFound);
    }
    // A root takes the name of the node that instances its scene: no path
    // in the scripts holds it, but an absolute one.
    let old_name = match node {
        "." => return Ok(NodeRenamed::default()),
        path => path.rsplit('/').next().unwrap_or(path),
    };
    if new_name == old_name {
        return Ok(NodeRenamed::default());
    }
    let renamed = (scene.to_string(), node.to_string());
    let trees = trees_of(&index, &renamed);
    let mut doubts = in_other_scenes(&index, &trees, scene);
    let parsed = Parsed::new(project);
    let places = places_of(project, &trees, &parsed);

    let mut edits: BTreeSet<PathEdit> = BTreeSet::new();
    let none = BTreeSet::new();
    for path in project.script_paths() {
        let Some(source) = project.source(&path).filter(|s| s.contains(old_name)) else {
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
            places: places.get(&path).unwrap_or(&none),
            old_name,
            new_name,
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

/// `source` with the edits of one script applied.
pub fn apply_paths(source: &str, edits: &[PathEdit]) -> String {
    let mut sorted: Vec<&PathEdit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.start));
    let mut text = source.to_string();
    for edit in sorted {
        text.replace_range(edit.start..edit.end, &edit.text);
    }
    text
}

/// Every scene of the project, with where it has the node `target` of a scene.
fn trees_of(index: &SceneIndex, target: &(String, String)) -> Vec<Tree> {
    index
        .files()
        .iter()
        .filter(|(path, _)| path.ends_with(".tscn"))
        .map(|(path, _)| Tree::new(index, path, target))
        .collect()
}

/// The nodes that run each script, with their scene's place in `trees`: a
/// base's code runs on the nodes of the scripts that extend it.
fn places_of<'t>(
    project: &Project,
    trees: &'t [Tree],
    parsed: &Parsed,
) -> HashMap<String, BTreeSet<(usize, &'t str)>> {
    let mut places: HashMap<String, BTreeSet<(usize, &str)>> = HashMap::new();
    let mut bases: HashMap<&str, Vec<String>> = HashMap::new();
    for (at, tree) in trees.iter().enumerate() {
        for (path, found) in &tree.nodes {
            let Some(script) = found.script.as_deref().filter(|s| s.ends_with(".gd")) else {
                continue;
            };
            let bases = bases
                .entry(script)
                .or_insert_with(|| chain_of(project, script, |path| parsed.get(path)).0);
            for base in bases.iter() {
                places
                    .entry(base.clone())
                    .or_default()
                    .insert((at, path.as_str()));
            }
        }
    }
    places
}

/// The places in the scenes other than `scene` that name its node.
fn in_other_scenes(index: &SceneIndex, trees: &[Tree], scene: &str) -> BTreeSet<Doubt> {
    let mut doubts = BTreeSet::new();
    for tree in trees.iter().filter(|tree| tree.scene != scene) {
        if let Some(target) = &tree.target {
            in_other_scene(index, tree, target, &mut doubts);
        }
    }
    doubts
}

/// The changes a scene that uses the renamed one's makes to the node or the
/// ones under it: they are saved under the old path.
fn in_other_scene(index: &SceneIndex, tree: &Tree, target: &str, doubts: &mut BTreeSet<Doubt>) {
    let Some(scene) = index.scene(&tree.scene) else {
        return;
    };
    let under = |path: &str| {
        path.strip_prefix(target)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let lines = scene
        .nodes
        .iter()
        .filter(|n| under(&n.path))
        .map(|n| n.line)
        .chain(
            scene
                .connections
                .iter()
                .filter(|c| under(&c.from) || under(&c.to))
                .map(|c| c.line),
        );
    for line in lines {
        doubts.insert(Doubt {
            path: tree.scene.clone(),
            line,
            reason: "the node's path in a scene that uses it".to_string(),
        });
    }
}

/// The scripts, parsed but not analyzed: their paths need no types.
struct Parsed<'p> {
    project: &'p Project,
    scripts: RefCell<HashMap<String, Option<Rc<ParsedScript>>>>,
}

impl<'p> Parsed<'p> {
    fn new(project: &'p Project) -> Self {
        Parsed {
            project,
            scripts: RefCell::default(),
        }
    }

    fn get(&self, path: &str) -> Option<Rc<ParsedScript>> {
        if let Some(found) = self.scripts.borrow().get(path) {
            return found.clone();
        }
        let script = self
            .project
            .source(path)
            .map(|source| Rc::new(crate::lower::parse(&source, path)));
        self.scripts
            .borrow_mut()
            .insert(path.to_string(), script.clone());
        script
    }
}

/// A node of a scene with its instanced and inherited scenes in place.
struct TreeNode {
    /// The path of the root of the scene that makes it, for unique names.
    owner: String,
    unique: bool,
    script: Option<String>,
}

struct Tree {
    scene: String,
    nodes: BTreeMap<String, TreeNode>,
    /// The path of the renamed node, when the scene has it. A scene
    /// instanced twice has it twice: the paths of the others.
    target: Option<String>,
    targets: BTreeSet<String>,
}

/// `path` of a scene whose root is at `root` in another.
fn inside(root: &str, path: &str) -> String {
    match (root, path) {
        (root, ".") => root.to_string(),
        (".", path) => path.to_string(),
        (root, path) => format!("{root}/{path}"),
    }
}

fn parent(path: &str) -> Option<&str> {
    match path.rsplit_once('/') {
        Some((parent, _)) => Some(parent),
        None if path == "." => None,
        None => Some("."),
    }
}

impl Tree {
    fn new(index: &SceneIndex, scene: &str, renamed: &(String, String)) -> Tree {
        let mut tree = Tree {
            scene: scene.to_string(),
            nodes: BTreeMap::new(),
            target: None,
            targets: BTreeSet::new(),
        };
        tree.add(index, scene, ".", renamed, 0);
        tree.add_missing();
        tree.target = tree.targets.first().cloned();
        tree
    }

    fn add(
        &mut self,
        index: &SceneIndex,
        scene: &str,
        root: &str,
        renamed: &(String, String),
        depth: usize,
    ) {
        // Scenes that instance each other.
        let Some(found) = index.scene(scene).filter(|_| depth <= 32) else {
            return;
        };
        for node in &found.nodes {
            let path = inside(root, &node.path);
            if let Some(instance) = &node.instance {
                self.add(index, instance, &path, renamed, depth + 1);
            }
            if scene == renamed.0 && node.path == renamed.1 {
                self.targets.insert(path.clone());
            }
            let entry = self.nodes.entry(path).or_insert_with(|| TreeNode {
                owner: root.to_string(),
                unique: false,
                script: None,
            });
            if node.instance.is_some() && node.path != "." {
                // The root of an instance belongs to the scene it is put in.
                entry.owner = root.to_string();
                entry.unique = false;
            }
            for property in &node.properties {
                if property.name == "unique_name_in_owner" {
                    entry.unique = property.value.trim() == "true";
                }
            }
            match &node.script {
                Attached::File(script) => entry.script = Some(script.clone()),
                Attached::Removed | Attached::Other => entry.script = None,
                Attached::Nothing => {}
            }
        }
    }

    /// The nodes of imported models, which no scene file lists: those that
    /// have a listed one under them.
    fn add_missing(&mut self) {
        let mut missing: BTreeMap<String, String> = BTreeMap::new();
        for path in self.nodes.keys() {
            let above = std::iter::successors(parent(path), |path| parent(path));
            let unlisted: Vec<&str> = above
                .take_while(|path| !self.nodes.contains_key(*path))
                .collect();
            let Some(model) = unlisted.last().and_then(|path| parent(path)) else {
                continue;
            };
            for path in &unlisted {
                missing.insert(path.to_string(), model.to_string());
            }
        }
        for (path, owner) in missing {
            let node = TreeNode {
                owner,
                unique: false,
                script: None,
            };
            self.nodes.insert(path, node);
        }
    }

    /// The nodes the parts of a path lead to from the node at `from`, until
    /// one the scene doesn't have.
    fn follow(&self, from: &str, parts: &[String]) -> Vec<String> {
        let mut at = from.to_string();
        let mut found = Vec::new();
        for part in parts {
            let next = match part.as_str() {
                "" | "." => Some(at.clone()),
                ".." => parent(&at).map(str::to_string),
                part => match part.strip_prefix('%') {
                    Some(name) => self.unique(&at, name),
                    None => Some(inside(&at, part)).filter(|path| self.nodes.contains_key(path)),
                },
            };
            let Some(next) = next else { break };
            found.push(next.clone());
            at = next;
        }
        found
    }

    /// The node with a unique name seen from `at`: among those `at` owns,
    /// then among those of its own scene, as `Node.get_node` does.
    fn unique(&self, at: &str, name: &str) -> Option<String> {
        let owned = |owner: &str| {
            self.nodes
                .iter()
                .find(|(path, node)| {
                    node.unique && node.owner == owner && path.rsplit('/').next() == Some(name)
                })
                .map(|(path, _)| path.clone())
        };
        owned(at).or_else(|| owned(&self.nodes.get(at)?.owner))
    }
}

/// How sure it is that a text is a path.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    /// `$A`, `get_node("A")`.
    Path,
    /// `^"A"`: from which node isn't told. Most are from the script's own.
    NodePath,
    /// Any other string.
    Text,
}

/// The bytes of a name in the source.
struct Part {
    start: usize,
    end: usize,
    quote: Option<char>,
}

struct Search<'a> {
    path: &'a str,
    source: &'a str,
    script: &'a ParsedScript,
    trees: &'a [Tree],
    /// The scenes and the nodes that run the script.
    places: &'a BTreeSet<(usize, &'a str)>,
    old_name: &'a str,
    new_name: &'a str,
    edits: &'a mut BTreeSet<PathEdit>,
    doubts: &'a mut BTreeSet<Doubt>,
}

/// The parts of a path, without the property it ends with.
fn parts(path: &str) -> Vec<String> {
    let path = path.split(':').next().unwrap_or_default();
    path.split('/').map(str::to_string).collect()
}

/// The texts of a script that may be paths, with the expression that gives
/// the node they start from.
fn texts(script: &ParsedScript) -> Vec<(NodeId, &str, Use, Option<NodeId>)> {
    // The literals that are the path of a call, with what they start from.
    let mut called: HashMap<NodeId, (Use, Option<NodeId>)> = HashMap::new();
    for node in &script.tree.nodes {
        let Kind::Call {
            callee,
            arguments,
            function_name,
            ..
        } = &node.kind
        else {
            continue;
        };
        let Some(&first) = arguments.first() else {
            continue;
        };
        match function_name.as_str() {
            "get_node"
            | "get_node_or_null"
            | "has_node"
            | "get_node_and_resource"
            | "has_node_and_resource" => {
                let from = callee.and_then(|callee| match &script.tree[callee].kind {
                    Kind::Subscript { base, .. } => *base,
                    _ => None,
                });
                called.insert(first, (Use::Path, from));
            }
            "NodePath" => {
                called.entry(first).or_insert((Use::NodePath, None));
            }
            _ => {}
        }
    }
    let mut texts = vec![];
    for (i, node) in script.tree.nodes.iter().enumerate() {
        let id = NodeId(i as u32);
        match &node.kind {
            Kind::GetNode { full_path, .. } => {
                texts.push((id, full_path.as_str(), Use::Path, None));
            }
            Kind::Literal {
                value:
                    value
                    @ (Variant::String(text) | Variant::StringName(text) | Variant::NodePath(text)),
            } => {
                let loose = match value {
                    Variant::NodePath(_) => Use::NodePath,
                    _ => Use::Text,
                };
                let (kind, from) = called.get(&id).copied().unwrap_or((loose, None));
                texts.push((id, text.as_str(), kind, from));
            }
            _ => {}
        }
    }
    texts
}

/// The node an expression gives, for the node at `from` of `tree`.
fn node_of(script: &ParsedScript, tree: &Tree, from: &str, expression: NodeId) -> Option<String> {
    match &script.tree[expression].kind {
        Kind::SelfNode { .. } => Some(from.to_string()),
        Kind::GetNode { full_path, .. } => {
            let parts = parts(full_path);
            let found = tree.follow(from, &parts);
            (found.len() == parts.len()).then(|| found.last().cloned())?
        }
        Kind::Identifier { name, .. } if name == "owner" => {
            tree.nodes.get(from).map(|node| node.owner.clone())
        }
        Kind::Call {
            callee,
            arguments,
            function_name,
            ..
        } => {
            let from = match callee.map(|callee| &script.tree[callee].kind) {
                Some(Kind::Subscript { base, .. }) => node_of(script, tree, from, (*base)?)?,
                _ => from.to_string(),
            };
            match (function_name.as_str(), arguments.as_slice()) {
                ("get_parent", []) => parent(&from).map(str::to_string),
                ("get_node" | "get_node_or_null", [path]) => {
                    let (Kind::Literal {
                        value:
                            Variant::String(path) | Variant::StringName(path) | Variant::NodePath(path),
                    },) = (&script.tree[*path].kind,)
                    else {
                        return None;
                    };
                    let parts = parts(path);
                    let found = tree.follow(&from, &parts);
                    (found.len() == parts.len()).then(|| found.last().cloned())?
                }
                _ => None,
            }
        }
        _ => None,
    }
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
        let script = self.script;
        for (id, text, kind, from) in texts(script) {
            self.path_at(id, text, kind, from);
        }
    }

    /// One text that may be a path to the node.
    fn path_at(&mut self, id: NodeId, text: &str, kind: Use, base: Option<NodeId>) {
        let names = parts(text);
        let named = |part: &String| part.strip_prefix('%').unwrap_or(part) == self.old_name;
        if !names.iter().any(named) {
            return;
        }
        let line = self.script.tree[id].start_line;
        if text.starts_with('/') {
            if kind == Use::Text && !text.starts_with("/root/") {
                return;
            }
            return self.doubt(line, "an absolute path");
        }
        // The parts that lead to the renamed node, and the scene where they
        // lead to another one.
        let mut ours: BTreeSet<usize> = BTreeSet::new();
        let mut others: BTreeMap<usize, &str> = BTreeMap::new();
        let mut known = false;
        let mut beside = false;
        for &(at, from) in self.places {
            let tree = &self.trees[at];
            beside |= !tree.targets.is_empty();
            let from = match base {
                Some(base) => node_of(self.script, tree, from, base),
                None => Some(from.to_string()),
            };
            let Some(from) = from else { continue };
            known = true;
            for (part, node) in tree.follow(&from, &names).iter().enumerate() {
                if !named(&names[part]) {
                    continue;
                }
                if tree.targets.contains(node) {
                    ours.insert(part);
                } else {
                    others.insert(part, &tree.scene);
                }
            }
        }
        if kind == Use::Text {
            // `name == "Enemy"`, `find_child("Enemy")`.
            if beside {
                self.doubt(line, "the name in a string");
            }
            return;
        }
        if ours.is_empty() {
            if self.places.is_empty() && kind == Use::Path && base.is_none() {
                self.doubt(line, "a path in a script that no scene has");
            } else if !known && kind == Use::Path {
                self.doubt(line, "a path from a node the files don't tell");
            }
            return;
        }
        if let Some((_, scene)) = others.iter().find(|(part, _)| ours.contains(part)) {
            let reason = format!("the path leads to another node in {scene}");
            return self.doubt(line, &reason);
        }
        let Some(written) = self.written(id, text) else {
            return self.doubt(line, "the path isn't written there as it reads");
        };
        self.replace(id, &names, &ours, &written);
    }

    /// Where the parts of the path `text` are in the source; `None` when
    /// they are written with escapes.
    fn written(&self, id: NodeId, text: &str) -> Option<Vec<Part>> {
        let span = self.script.tree[id].span;
        let first = usize::from(span.start());
        let whole = &self.source[first..usize::from(span.end())];
        let mut read = String::new();
        let mut found = vec![];
        let mut part = Part {
            start: first,
            end: first,
            quote: None,
        };
        let mut open: Option<(char, usize)> = None;
        let mut chars = whole.char_indices().peekable();
        let mut fresh = true;
        while let Some((at, c)) = chars.next() {
            match (open, c) {
                (None, '"' | '\'') => {
                    let triple =
                        whole[at..].starts_with([c, c, c].iter().collect::<String>().as_str());
                    if triple {
                        chars.next();
                        chars.next();
                    }
                    open = Some((c, if triple { 3 } else { 1 }));
                    continue;
                }
                (Some((quote, 1)), c) if c == quote => {
                    open = None;
                    continue;
                }
                (Some((quote, 3)), c)
                    if c == quote
                        && whole[at..]
                            .starts_with([c, c, c].iter().collect::<String>().as_str()) =>
                {
                    chars.next();
                    chars.next();
                    open = None;
                    continue;
                }
                // The marks before a string and a path, and what is between
                // the parts of one without quotes.
                (None, '$' | '^' | '&') => continue,
                (None, 'r') if read.is_empty() && whole[at + 1..].starts_with(['"', '\'']) => {
                    continue;
                }
                (None, c) if c.is_whitespace() => continue,
                _ => {}
            }
            read.push(c);
            let at = first + at;
            if c == '/' {
                found.push(std::mem::replace(
                    &mut part,
                    Part {
                        start: at + 1,
                        end: at + 1,
                        quote: None,
                    },
                ));
                fresh = true;
                continue;
            }
            if fresh {
                part.start = at;
            }
            // `%"A"`: the mark before a unique name may be out of its quotes.
            if fresh || read.ends_with(&format!("%{c}")) && part.end == part.start + 1 {
                part.quote = open.map(|(quote, _)| quote);
            }
            fresh = false;
            part.end = at + c.len_utf8();
        }
        found.push(part);
        (read == text).then_some(found)
    }

    fn replace(&mut self, id: NodeId, names: &[String], ours: &BTreeSet<usize>, written: &[Part]) {
        let line = self.script.tree[id].start_line;
        let mut add = |start: usize, end: usize, text: String| {
            self.edits.insert(PathEdit {
                path: self.path.to_string(),
                line,
                start,
                end,
                text,
            });
        };
        let bare = ours.iter().any(|&part| written[part].quote.is_none());
        if bare && !is_plain(self.new_name) {
            let path: Vec<String> = names
                .iter()
                .enumerate()
                .map(|(at, name)| match name.strip_prefix('%') {
                    _ if !ours.contains(&at) => name.clone(),
                    Some(_) => format!("%{}", self.new_name),
                    None => self.new_name.to_string(),
                })
                .collect();
            let span = self.script.tree[id].span;
            let path = path.join("/").replace('\\', "\\\\");
            return add(
                span.start().into(),
                span.end().into(),
                format!("$\"{path}\""),
            );
        }
        for &at in ours {
            let part = &written[at];
            let name = match part.quote {
                Some('\'') => self.new_name.replace('\\', "\\\\").replace('\'', "\\'"),
                Some(_) => self.new_name.replace('\\', "\\\\"),
                None => self.new_name.to_string(),
            };
            // `%`, quoted or not, stays before the name. So does the property
            // after it.
            let start = part
                .end
                .min(part.start + usize::from(self.source[part.start..].starts_with('%')));
            let start = start + usize::from(self.source[start..].starts_with(['"', '\'']));
            add(start, start + self.old_name.len(), name);
        }
    }
}

/// Whether a name can follow `$` without quotes.
fn is_plain(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENEMY: &str = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://enemy.gd\" id=\"1\"]\n\n[node name=\"Enemy\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n\n[node name=\"Body\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Hand\" type=\"Node3D\" parent=\"Body\"]\nunique_name_in_owner = true\n";
    const LEVEL: &str = "[gd_scene load_steps=3 format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://enemy.tscn\" id=\"1\"]\n[ext_resource type=\"Script\" path=\"res://level.gd\" id=\"2\"]\n\n[node name=\"Level\" type=\"Node3D\"]\nscript = ExtResource(\"2\")\n\n[node name=\"Boss\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Hat\" type=\"Node3D\" parent=\"Boss/Body\"]\n";

    /// A doubt's file, line and reason.
    type Unsure = (String, i32, String);

    fn project(files: &[(&str, &str)]) -> Project {
        let mut project = Project::new();
        for (path, text) in files {
            if path.ends_with(".gd") {
                project.add_script(path, text);
            } else {
                project.add_text(path, text);
            }
        }
        project
    }

    /// The scripts after the rename that changed, and the doubts.
    fn renamed(
        files: &[(&str, &str)],
        scene: &str,
        node: &str,
        new_name: &str,
    ) -> (BTreeMap<String, String>, Vec<Unsure>) {
        let project = project(files);
        let renamed = rename_node(&project, scene, node, new_name).unwrap();
        let mut by_file: BTreeMap<String, Vec<PathEdit>> = BTreeMap::new();
        for edit in renamed.edits {
            by_file.entry(edit.path.clone()).or_default().push(edit);
        }
        let texts = by_file
            .into_iter()
            .map(|(path, edits)| {
                let text = apply_paths(&project.source(&path).unwrap(), &edits);
                (path, text)
            })
            .collect();
        let doubts = renamed.doubts.into_iter();
        (texts, doubts.map(|d| (d.path, d.line, d.reason)).collect())
    }

    /// The body of a script, before and after its scene's `Body` is renamed.
    fn body(before: &str, new_name: &str) -> (String, Vec<i32>) {
        let script = format!("extends Node3D\n\n\nfunc f(other: Node) -> void:\n\t{before}\n");
        let files = [("res://enemy.tscn", ENEMY), ("res://enemy.gd", &script)];
        let (texts, doubts) = renamed(&files, "res://enemy.tscn", "Body", new_name);
        let after = texts.get("res://enemy.gd").unwrap_or(&script);
        let after = after.split_once(":\n\t").unwrap().1.trim_end().to_string();
        (after, doubts.into_iter().map(|d| d.1).collect())
    }

    #[test]
    fn every_way_to_write_the_path() {
        for (before, after) in [
            ("$Body.hide()", "$Torso.hide()"),
            ("$Body/Hand.hide()", "$Torso/Hand.hide()"),
            ("$\"Body/Hand\".hide()", "$\"Torso/Hand\".hide()"),
            ("$'Body'.hide()", "$'Torso'.hide()"),
            ("get_node(\"Body/Hand\")", "get_node(\"Torso/Hand\")"),
            (
                "self.get_node_or_null(^\"Body\")",
                "self.get_node_or_null(^\"Torso\")",
            ),
            ("has_node(\"./Body\")", "has_node(\"./Torso\")"),
            (
                "print(NodePath(\"Body:position\"))",
                "print(NodePath(\"Torso:position\"))",
            ),
            (
                "print(^\"Body:position:x\")",
                "print(^\"Torso:position:x\")",
            ),
            ("$Body/Made/Later.hide()", "$Torso/Made/Later.hide()"),
            (
                "$Body.get_node(\"../Body\")",
                "$Torso.get_node(\"../Torso\")",
            ),
            (
                "%Hand.get_parent().get_node(\"../Body\")",
                "%Hand.get_parent().get_node(\"../Torso\")",
            ),
            ("print($Body, $Body/Hand)", "print($Torso, $Torso/Hand)"),
            ("$Body/Hand/Body.hide()", "$Torso/Hand/Body.hide()"),
        ] {
            assert_eq!(
                body(before, "Torso"),
                (after.to_string(), vec![]),
                "{before}"
            );
        }
    }

    #[test]
    fn a_name_that_needs_quotes_gets_them() {
        for (before, after) in [
            ("$Body/Hand.hide()", "$\"Le corps/Hand\".hide()"),
            ("$\"Body\".hide()", "$\"Le corps\".hide()"),
            ("get_node(\"Body\")", "get_node(\"Le corps\")"),
        ] {
            assert_eq!(
                body(before, "Le corps"),
                (after.to_string(), vec![]),
                "{before}"
            );
        }
        assert_eq!(body("$'Body'.hide()", "L'os").0, "$'L\\'os'.hide()");
        assert_eq!(body("$Body.hide()", "Corps_é").0, "$Corps_é.hide()");
    }

    #[test]
    fn what_the_files_do_not_tell_is_a_doubt() {
        for unsure in [
            "other.get_node(\"Body\")",
            "get_node(\"/root/Enemy/Body\")",
            "find_child(\"Body\")",
            "get_node(\"B\\u006fdy\") # Body",
        ] {
            assert_eq!(
                body(unsure, "Torso"),
                (unsure.to_string(), vec![5]),
                "{unsure}"
            );
        }
        // Not the node: another one's child, a property, a comment.
        for other in [
            "$Hand/Body.hide()",
            "other.Body = 1",
            "pass # $Body",
            "print(\"$Body\")",
        ] {
            assert_eq!(body(other, "Torso"), (other.to_string(), vec![]), "{other}");
        }
    }

    #[test]
    fn unique_names_are_those_of_their_scene() {
        let script = "extends Node3D\n\n\nfunc f() -> void:\n\t%Hand.hide()\n\tget_node(\"%Hand\")\n\t%\"Hand\".hide()\n\t$%Hand.hide()\n";
        let level = "extends Node3D\n\n\nfunc f() -> void:\n\t%Hand.hide()\n\t$Boss/%Hand.hide()\n\t$\"Boss/Body/Hand\".hide()\n";
        let files = [
            ("res://enemy.tscn", ENEMY),
            ("res://enemy.gd", script),
            ("res://level.tscn", LEVEL),
            ("res://level.gd", level),
        ];
        let (texts, doubts) = renamed(&files, "res://enemy.tscn", "Body/Hand", "Paw");
        assert_eq!(texts["res://enemy.gd"], script.replace("Hand", "Paw"));
        assert_eq!(
            texts["res://level.gd"],
            "extends Node3D\n\n\nfunc f() -> void:\n\t%Hand.hide()\n\t$Boss/%Paw.hide()\n\t$\"Boss/Body/Paw\".hide()\n",
            "the level has no unique Hand"
        );
        assert_eq!(doubts, []);
        let (texts, _) = renamed(&files, "res://enemy.tscn", "Body/Hand", "A paw");
        assert!(texts["res://enemy.gd"].contains("\t$\"%A paw\".hide()\n\tget_node(\"%A paw\")\n\t%\"A paw\".hide()\n\t$\"%A paw\".hide()\n"), "{}", texts["res://enemy.gd"]);
    }

    #[test]
    fn scenes_that_instance_the_node_and_scripts_that_extend() {
        let base = "class_name Fighter\nextends Node3D\n\n\nfunc f() -> void:\n\t$Body.hide()\n";
        let files = [
            ("res://enemy.tscn", ENEMY),
            ("res://enemy.gd", "extends Fighter\n"),
            ("res://fighter.gd", base),
            ("res://level.tscn", LEVEL),
            (
                "res://level.gd",
                "extends Node3D\n\n\nfunc f() -> void:\n\t$Boss/Body/Hat.hide()\n",
            ),
            (
                "res://loose.gd",
                "extends Node\n\n\nfunc f() -> void:\n\t$Body.hide()\n",
            ),
        ];
        let (texts, doubts) = renamed(&files, "res://enemy.tscn", "Body", "Torso");
        assert_eq!(
            texts.keys().collect::<Vec<_>>(),
            ["res://fighter.gd", "res://level.gd"]
        );
        assert!(texts["res://level.gd"].contains("$Boss/Torso/Hat"));
        assert_eq!(
            doubts,
            [
                (
                    "res://level.tscn".to_string(),
                    11,
                    "the node's path in a scene that uses it".to_string()
                ),
                (
                    "res://loose.gd".to_string(),
                    5,
                    "a path in a script that no scene has".to_string()
                ),
            ]
        );
        // The instance itself: its name is the level's.
        let (texts, _) = renamed(&files, "res://level.tscn", "Boss", "Chief");
        assert_eq!(texts.len(), 1);
        assert!(texts["res://level.gd"].contains("$Chief/Body/Hat"));
    }

    #[test]
    fn a_node_put_in_an_imported_model() {
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://a.gd\" id=\"1\"]\n[ext_resource type=\"PackedScene\" path=\"res://robot.glb\" id=\"2\"]\n\n[node name=\"A\" type=\"Node3D\"]\nscript = ExtResource(\"1\")\n\n[node name=\"Robot\" parent=\".\" instance=ExtResource(\"2\")]\n\n[node name=\"Gun\" type=\"Node3D\" parent=\"Robot/Skeleton/Arm\"]\n";
        let script = "extends Node3D\n\n\nfunc f() -> void:\n\t$Robot/Skeleton/Arm/Gun.hide()\n";
        let files = [("res://a.tscn", scene), ("res://a.gd", script)];
        let (texts, doubts) = renamed(&files, "res://a.tscn", "Robot/Skeleton/Arm/Gun", "Bow");
        assert_eq!(texts["res://a.gd"], script.replace("Gun", "Bow"));
        assert_eq!(doubts, []);
    }

    #[test]
    fn a_script_shared_with_another_scene_that_has_the_name() {
        let script = "extends Node3D\n\n\nfunc f() -> void:\n\t$Body.hide()\n";
        let other = ENEMY.replace("Enemy", "Friend");
        let files = [
            ("res://enemy.tscn", ENEMY),
            ("res://friend.tscn", &other),
            ("res://enemy.gd", script),
        ];
        let (texts, doubts) = renamed(&files, "res://enemy.tscn", "Body", "Torso");
        assert!(texts.is_empty());
        assert_eq!(
            doubts[0].2,
            "the path leads to another node in res://friend.tscn"
        );
        let without = other
            .replace("name=\"Body\"", "name=\"Trunk\"")
            .replace("parent=\"Body\"", "parent=\"Trunk\"");
        let files = [files[0], ("res://friend.tscn", &without), files[2]];
        let (texts, doubts) = renamed(&files, "res://enemy.tscn", "Body", "Torso");
        assert!(
            texts["res://enemy.gd"].contains("$Torso"),
            "the path was broken there already"
        );
        assert_eq!(doubts, []);
    }

    #[test]
    fn refuses_a_missing_node_and_a_name_godot_refuses() {
        let project = project(&[("res://enemy.tscn", ENEMY)]);
        let rename = |node, name| rename_node(&project, "res://enemy.tscn", node, name);
        assert_eq!(rename("Nobody", "A"), Err(RenameError::NotFound));
        assert_eq!(
            rename("Body", "A/B"),
            Err(RenameError::InvalidName("A/B".into()))
        );
        assert_eq!(rename("Body", "Body"), Ok(NodeRenamed::default()));
        assert_eq!(rename(".", "Foe"), Ok(NodeRenamed::default()));
    }
}
