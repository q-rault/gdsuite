//! Every node that the scenes of a project write, with the values it takes
//! from the scene it is an instance of. The defaults come from Godot later.

use crate::compare::scene::{self, Node};
use crate::system::PathText as _;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

/// How many scenes may each be an instance of the next one.
const DEPTH: usize = 16;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Entry {
    /// From the project folder.
    pub(crate) scene: String,
    pub(crate) path: String,
    pub(crate) name: String,
    /// Its class, also when another scene provides the node.
    pub(crate) class: String,
    pub(crate) script: String,
    pub(crate) groups: Vec<String>,
    /// The scene it is an instance of.
    pub(crate) instance: Option<String>,
    /// What this scene writes.
    pub(crate) own: HashMap<String, String>,
    /// What the other scene gives, and which one.
    pub(crate) base: HashMap<String, (String, String)>,
}

/// The nodes read from a file, until its date or its size changes.
type Kept = HashMap<String, (Option<SystemTime>, u64, Arc<Vec<Node>>)>;

#[derive(Clone, Default)]
pub(crate) struct Cache(Arc<Mutex<Kept>>);

fn quoted(text: &str) -> Vec<String> {
    text.split('"').skip(1).step_by(2).map(str::to_owned).collect()
}

/// The nodes of each scene. `open` holds the scenes being edited.
fn scenes(root: &Path, open: &HashMap<String, String>, cache: &Cache) -> (BTreeMap<String, Arc<Vec<Node>>>, Vec<String>) {
    let mut found = BTreeMap::new();
    let mut unread = Vec::new();
    let mut kept = cache.0.lock().unwrap();
    for file in crate::find_files::files(root, "", &["tscn"]) {
        let name = file.slashed();
        if let Some(text) = open.get(&name) {
            match scene::read(text) {
                Ok(nodes) => drop(found.insert(name, Arc::new(nodes))),
                Err(_) => unread.push(name),
            }
            continue;
        }
        let Ok(meta) = std::fs::metadata(root.join(&file)) else { continue };
        let stamp = (meta.modified().ok(), meta.len());
        if let Some((_, _, nodes)) = kept.get(&name).filter(|(date, size, _)| (*date, *size) == stamp) {
            found.insert(name, nodes.clone());
            continue;
        }
        match std::fs::read_to_string(root.join(&file)).map_err(|error| error.to_string()).and_then(|text| scene::read(&text)) {
            Ok(nodes) => {
                let nodes = Arc::new(nodes);
                kept.insert(name.clone(), (stamp.0, stamp.1, nodes.clone()));
                found.insert(name, nodes);
            }
            Err(_) => unread.push(name),
        }
    }
    (found, unread)
}

struct Resolver<'a> {
    scenes: &'a BTreeMap<String, Arc<Vec<Node>>>,
    places: HashMap<(&'a str, &'a str), &'a Node>,
}

impl<'a> Resolver<'a> {
    /// The node of another scene that this one starts from.
    fn base(&self, scene: &str, node: &Node) -> Option<(&'a str, &'a Node)> {
        let find = |file: &str, path: &str| {
            let (scene, _) = self.scenes.get_key_value(file.trim_start_matches("res://"))?;
            Some((scene.as_str(), *self.places.get(&(scene.as_str(), path))?))
        };
        if let Some(file) = &node.instance {
            return find(file, ".");
        }
        if !node.class.is_empty() || node.path == "." {
            return None;
        }
        // A child of an editable instance, or of the scene this one inherits.
        let mut above = node.path.as_str();
        while let Some((parent, _)) = above.rsplit_once('/') {
            above = parent;
            if let Some(file) = self.places.get(&(scene, parent)).and_then(|parent| parent.instance.as_ref()) {
                return find(file, &node.path[parent.len() + 1..]);
            }
        }
        find(self.places.get(&(scene, "."))?.instance.as_ref()?, &node.path)
    }

    fn entry(&self, scene: &str, node: &Node, depth: usize) -> Entry {
        let below = if depth < DEPTH { self.base(scene, node).map(|(scene, node)| self.entry(scene, node, depth + 1)) } else { None };
        let mut entry = Entry {
            scene: scene.into(),
            path: node.path.clone(),
            name: node.name.clone(),
            class: node.class.clone(),
            instance: node.instance.clone(),
            own: node.properties.iter().cloned().collect(),
            ..Entry::default()
        };
        if let Some(below) = below {
            entry.class = below.class;
            entry.script = below.script;
            entry.groups = below.groups;
            entry.base = below.base;
            entry.base.extend(below.own.into_iter().map(|(name, value)| (name, (value, below.scene.clone()))));
        }
        if let Some(script) = entry.own.get("script") {
            entry.script = if script.starts_with("res://") { script.clone() } else { String::new() };
        }
        if let Some(groups) = entry.own.get("groups") {
            entry.groups.extend(quoted(groups));
        }
        entry
    }
}

/// Every node, in the order of the scenes and of their trees, then the scenes
/// that could not be read.
pub(crate) fn build(root: &Path, open: &HashMap<String, String>, cache: &Cache) -> (Vec<Entry>, Vec<String>) {
    let (scenes, unread) = scenes(root, open, cache);
    let places = scenes.iter().flat_map(|(scene, nodes)| nodes.iter().map(move |node| ((scene.as_str(), node.path.as_str()), node))).collect();
    let resolver = Resolver { scenes: &scenes, places };
    let entries = scenes.iter().flat_map(|(scene, nodes)| nodes.iter().map(|node| resolver.entry(scene, node, 0)).collect::<Vec<_>>()).collect();
    (entries, unread)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_an_instance_takes_from_its_scene() {
        let folder = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| std::fs::write(folder.path().join(name), format!("[gd_scene format=3]\n\n{text}")).unwrap();
        write("mob.tscn", "[ext_resource type=\"Script\" path=\"res://mob.gd\" id=\"1\"]\n\n[node name=\"Mob\" type=\"CharacterBody3D\" groups=[\"enemies\"]]\ncollision_mask = 7\nscript = ExtResource(\"1\")\n\n[node name=\"Eye\" type=\"OmniLight3D\" parent=\".\"]\nlight_energy = 2.0\n");
        write("boss.tscn", "[ext_resource type=\"PackedScene\" path=\"res://mob.tscn\" id=\"1\"]\n\n[node name=\"Boss\" instance=ExtResource(\"1\")]\nspeed = 3\n\n[node name=\"Eye\" parent=\".\" index=\"0\"]\nlight_energy = 9.0\n");
        write("level.tscn", "[ext_resource type=\"PackedScene\" path=\"res://boss.tscn\" id=\"1\"]\n\n[node name=\"Level\" type=\"Node3D\"]\n\n[node name=\"One\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Eye\" parent=\"One\" index=\"0\"]\nvisible = false\n\n[editable path=\"One\"]\n");
        write("broken.tscn", "[node name=\n");
        let (entries, unread) = build(folder.path(), &HashMap::new(), &Cache::default());
        assert_eq!(unread, ["broken.tscn"]);
        let find = |scene: &str, path: &str| entries.iter().find(|entry| entry.scene == scene && entry.path == path).unwrap();
        let one = find("level.tscn", "One");
        assert_eq!((one.class.as_str(), one.script.as_str(), one.groups.as_slice()), ("CharacterBody3D", "res://mob.gd", ["enemies".to_owned()].as_slice()));
        assert_eq!(one.base["collision_mask"], ("7".into(), "mob.tscn".into()));
        assert_eq!(one.base["speed"], ("3".into(), "boss.tscn".into()));
        let eye = find("level.tscn", "One/Eye");
        assert_eq!((eye.class.as_str(), &eye.base["light_energy"], eye.own["visible"].as_str()), ("OmniLight3D", &("9.0".to_owned(), "boss.tscn".to_owned()), "false"));
    }
}
