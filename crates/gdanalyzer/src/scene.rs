//! What a project's scenes and text resources say about its scripts: which
//! script each node has, the exported properties it saves, and the methods
//! and signals its connections name, with where each is in the file.
//!
//! A node's script may be written in another scene than the node's: that of
//! the scene it instances, or of the scene this one inherits.
//! [`SceneIndex::owner`] follows both, and answers [`Owner::Unknown`] when
//! the files don't tell (a built-in script, an imported model, a missing
//! scene) instead of guessing.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gdsyntax::resource::{self, AstNode, Section, Value};

use crate::project::{Project, resolve_path};

/// Where a name is in a file: its line, from 1, and its bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub line: i32,
    pub start: usize,
    pub end: usize,
}

/// The script a node or resource is given in its own section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attached {
    /// None is written: an instanced or inherited node may still have one.
    Nothing,
    /// The `res://` path of a script file.
    File(String),
    /// `script = null`: it has none, even where its scene gives one.
    Removed,
    /// A script that is no file of the project, such as a built-in one.
    Other,
}

/// What gives a node its methods, signals and exported properties.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Owner {
    /// The `res://` path of its script.
    Script(String),
    /// Its engine class: it has no script.
    Native(String),
    /// The files don't tell.
    Unknown,
}

/// A saved property: `hp = 42`.
#[derive(Debug, Clone)]
pub struct Property {
    pub name: String,
    /// The name; `None` when it is not written as it reads (quoted, split).
    pub place: Option<Place>,
    pub line: i32,
    /// The value, as the file writes it.
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct Node {
    /// From the scene's root: `.`, `Body`, `Body/Shape`.
    pub path: String,
    pub line: i32,
    /// The engine class, when the scene itself makes the node.
    pub type_name: Option<String>,
    /// The `res://` path of the scene it instances; of the scene this one
    /// inherits, for the root.
    pub instance: Option<String>,
    pub script: Attached,
    pub properties: Vec<Property>,
    /// The properties named in the tag's `node_paths`: those that hold nodes.
    pub node_paths: Vec<Property>,
}

/// A `[resource]` or `[sub_resource]` with its script and saved properties.
#[derive(Debug, Clone)]
pub struct Holder {
    pub script: Attached,
    pub properties: Vec<Property>,
}

/// `[connection signal="pressed" from="Button" to="." method="_on_pressed"]`.
#[derive(Debug, Clone)]
pub struct Connection {
    pub line: i32,
    pub signal: String,
    pub signal_place: Option<Place>,
    pub from: String,
    pub to: String,
    pub method: String,
    pub method_place: Option<Place>,
}

/// One scene or text resource.
#[derive(Debug, Clone, Default)]
pub struct Scene {
    pub path: String,
    pub nodes: Vec<Node>,
    pub connections: Vec<Connection>,
    pub resources: Vec<Holder>,
    /// The file has syntax errors: some of it may be missing here.
    pub has_errors: bool,
    /// The bytes of strings that never name a script's member: node names,
    /// paths, types, groups.
    pub(crate) structural: Vec<(usize, usize)>,
    /// The sources of the scripts built into the file, with their lines.
    pub(crate) built_in_scripts: Vec<(i32, String)>,
}

impl Scene {
    pub fn node(&self, path: &str) -> Option<&Node> {
        self.nodes.iter().find(|n| n.path == path)
    }
}

/// The project's scenes and text resources, each parsed when first needed.
pub struct SceneIndex<'p> {
    project: &'p Project,
    files: Vec<(String, PathBuf)>,
    parsed: RefCell<HashMap<String, Option<Rc<Scene>>>>,
    uids: OnceCell<HashMap<String, String>>,
}

impl<'p> SceneIndex<'p> {
    /// The scenes and resources of `project`, on disk and in memory.
    pub fn new(project: &'p Project) -> SceneIndex<'p> {
        let mut files = project
            .root()
            .map(|root| files(root, &["tscn", "tres"]))
            .unwrap_or_default();
        for path in project.text_paths() {
            if let Err(at) = files.binary_search_by(|(known, _)| known.as_str().cmp(path)) {
                let relative = path.strip_prefix("res://").unwrap_or(path);
                let file = project.root().unwrap_or(Path::new("")).join(relative);
                files.insert(at, (path.to_string(), file));
            }
        }
        SceneIndex {
            project,
            files,
            parsed: RefCell::default(),
            uids: OnceCell::new(),
        }
    }

    /// The files indexed: `res://` path and path on disk, sorted. One given
    /// in memory may not be on disk.
    pub fn files(&self) -> &[(String, PathBuf)] {
        &self.files
    }

    /// The scene or resource at a `res://` path, `None` when it can't be read.
    pub fn scene(&self, path: &str) -> Option<Rc<Scene>> {
        if let Some(found) = self.parsed.borrow().get(path) {
            return found.clone();
        }
        let scene = (path.ends_with(".tscn") || path.ends_with(".tres"))
            .then(|| self.project.source(path))
            .flatten()
            .map(|text| Rc::new(self.parse(path, &text)));
        self.parsed
            .borrow_mut()
            .insert(path.to_string(), scene.clone());
        scene
    }

    /// What gives the node at `node` of the scene at `scene` its members.
    pub fn owner(&self, scene: &str, node: &str) -> Owner {
        self.owner_within(scene, node, 0)
    }

    fn owner_within(&self, path: &str, node: &str, depth: usize) -> Owner {
        // Scenes that instance each other.
        if depth > 32 {
            return Owner::Unknown;
        }
        let Some(scene) = self.scene(path) else {
            return Owner::Unknown;
        };
        if let Some(found) = scene.node(node) {
            match (&found.script, &found.instance, &found.type_name) {
                (Attached::File(script), _, _) => return Owner::Script(script.clone()),
                (Attached::Other, _, _) => return Owner::Unknown,
                (Attached::Removed | Attached::Nothing, None, Some(class)) => {
                    return Owner::Native(class.clone());
                }
                (Attached::Removed, _, _) => return Owner::Unknown,
                (Attached::Nothing, Some(instance), _) => {
                    return self.owner_within(instance, ".", depth + 1);
                }
                // A node of an instanced or inherited scene, changed here.
                (Attached::Nothing, None, None) => {}
            }
        }
        // The closest node above that instances a scene has it.
        let mut above = node;
        while above != "." {
            above = above.rsplit_once('/').map_or(".", |(parent, _)| parent);
            if let Some(instance) = scene.node(above).and_then(|n| n.instance.as_deref()) {
                let inside = if above == "." {
                    node
                } else {
                    &node[above.len() + 1..]
                };
                return self.owner_within(instance, inside, depth + 1);
            }
        }
        Owner::Unknown
    }

    /// The file an `ext_resource` names. Its `uid` finds one that moved.
    fn target(&self, from: &str, section: &Section) -> Option<String> {
        let path = section.field_str("path").map(|p| resolve_path(from, &p));
        if let Some(path) = &path
            && self.project.exists(path)
        {
            return Some(path.clone());
        }
        section
            .field_str("uid")
            .and_then(|uid| self.uids().get(&uid).cloned())
            .or(path)
    }

    fn uids(&self) -> &HashMap<String, String> {
        self.uids.get_or_init(|| {
            let mut uids = HashMap::new();
            let Some(root) = self.project.root() else {
                return uids;
            };
            for (res, file) in files(root, &["tscn", "tres", "uid"]) {
                let Ok(text) = std::fs::read_to_string(file) else {
                    continue;
                };
                if let Some(script) = res.strip_suffix(".uid") {
                    uids.insert(text.trim().to_string(), script.to_string());
                } else if let Some(uid) = text
                    .lines()
                    .find(|line| line.starts_with('['))
                    .and_then(|line| line.split(" uid=\"").nth(1)?.split('"').next())
                {
                    uids.insert(uid.to_string(), res);
                }
            }
            uids
        })
    }

    fn parse(&self, path: &str, text: &str) -> Scene {
        let tree = resource::parse(text);
        let mut scene = Scene {
            path: path.to_string(),
            has_errors: tree.has_errors(),
            ..Scene::default()
        };
        let line = |at: usize| tree.position(at).line as i32;
        // The text inside a string value's quotes.
        let place = |value: &Value, name: &str| -> Option<Place> {
            let range = value.syntax().text_range();
            let whole = &text[usize::from(range.start())..usize::from(range.end())];
            let start = usize::from(range.start()) + whole.find('"')? + 1;
            let end = start + name.len();
            (text.get(start..end) == Some(name) && text[end..].starts_with('"')).then(|| Place {
                line: line(start),
                start,
                end,
            })
        };
        let properties = |section: &Section| -> Vec<Property> {
            section
                .properties()
                .map(|property| {
                    let name = property.key();
                    let range = property.syntax().text_range();
                    let start = usize::from(range.start());
                    let end = start + name.len();
                    let written = text.get(start..end) == Some(name.as_str())
                        && text[end..].trim_start().starts_with('=');
                    Property {
                        line: line(start),
                        place: written.then(|| Place {
                            line: line(start),
                            start,
                            end,
                        }),
                        value: property
                            .value()
                            .map(|v| v.syntax().text().to_string())
                            .unwrap_or_default(),
                        name,
                    }
                })
                .collect()
        };
        // id → file, for scripts and scenes.
        let mut external: HashMap<String, String> = HashMap::new();
        let attached = |section: &Section, external: &HashMap<String, String>| match section
            .property("script")
        {
            None => Attached::Nothing,
            Some(value) if value.is_null() => Attached::Removed,
            Some(value) => value
                .ext_resource_id()
                .and_then(|id| external.get(&id).cloned())
                .map_or(Attached::Other, Attached::File),
        };
        for section in tree.file().sections() {
            let at = usize::from(section.syntax().text_range().start());
            let kind = section.name().unwrap_or_default();
            // `binds` holds any value, and `node_paths` names properties.
            if let Some(header) = section.header() {
                for field in header.fields() {
                    let name = field.name().unwrap_or_default();
                    if !matches!(name.as_str(), "binds" | "node_paths" | "signal" | "method")
                        && let Some(value) = field.value()
                    {
                        let range = value.syntax().text_range();
                        scene
                            .structural
                            .push((range.start().into(), range.end().into()));
                    }
                }
            }
            match kind.as_str() {
                "ext_resource" => {
                    if let (Some(id), Some(target)) =
                        (section.field_str("id"), self.target(path, &section))
                    {
                        external.insert(id, target);
                    }
                }
                "resource" | "sub_resource" => {
                    if let Some(source) = section
                        .property("script/source")
                        .and_then(|value| value.as_str())
                    {
                        scene.built_in_scripts.push((line(at), source));
                    }
                    scene.resources.push(Holder {
                        script: attached(&section, &external),
                        properties: properties(&section),
                    });
                }
                "node" => {
                    let name = section.field_str("name").unwrap_or_default();
                    let node_path = match section.field_str("parent").as_deref() {
                        None => ".".to_string(),
                        Some(".") => name,
                        Some(parent) => format!("{parent}/{name}"),
                    };
                    scene.nodes.push(Node {
                        path: node_path,
                        line: line(at),
                        type_name: section.field_str("type"),
                        instance: section
                            .field("instance")
                            .and_then(|value| value.ext_resource_id())
                            .and_then(|id| external.get(&id).cloned()),
                        script: attached(&section, &external),
                        properties: properties(&section),
                        node_paths: section
                            .field("node_paths")
                            .map(|value| value.items())
                            .unwrap_or_default()
                            .iter()
                            .filter_map(|value| {
                                let name = value.as_str()?;
                                Some(Property {
                                    place: place(value, &name),
                                    line: line(at),
                                    value: String::new(),
                                    name,
                                })
                            })
                            .collect(),
                    });
                }
                "connection" => {
                    let (Some(signal), Some(method)) =
                        (section.field("signal"), section.field("method"))
                    else {
                        continue;
                    };
                    let (Some(signal_name), Some(method_name)) = (signal.as_str(), method.as_str())
                    else {
                        continue;
                    };
                    scene.connections.push(Connection {
                        line: line(at),
                        signal_place: place(&signal, &signal_name),
                        signal: signal_name,
                        from: section.field_str("from").unwrap_or_default(),
                        to: section.field_str("to").unwrap_or_default(),
                        method_place: place(&method, &method_name),
                        method: method_name,
                    });
                }
                _ => {}
            }
        }
        scene
    }
}

/// The project's files with one of `extensions`: not those of hidden
/// folders, folders with a `.gdignore`, and nested projects.
fn files(root: &Path, extensions: &[&str]) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if !entry.file_name().to_string_lossy().starts_with('.')
                    && !path.join(".gdignore").exists()
                    && !path.join("project.godot").exists()
                {
                    stack.push(path);
                }
            } else if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| extensions.contains(&e))
                && let Ok(rel) = path.strip_prefix(root)
            {
                let res = format!("res://{}", rel.to_string_lossy().replace('\\', "/"));
                found.push((res, path));
            }
        }
    }
    found.sort();
    found
}
