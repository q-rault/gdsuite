//! What the text of a scene says of its nodes, with the resources it embeds
//! read as part of the property that holds them: `mesh›size`. Two versions of
//! a scene name these resources by other ids, so an id is never a value.

use gdsyntax::resource::{self, AstNode, Section};
use std::collections::{BTreeMap, HashMap};

/// How deep a resource inside another one is read.
const DEPTH: usize = 6;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Node {
    /// From the root, which is ".".
    pub(crate) path: String,
    pub(crate) name: String,
    /// The class, or "" for a node that another scene provides.
    pub(crate) class: String,
    /// The scene it is an instance of.
    pub(crate) instance: Option<String>,
    pub(crate) id: Option<String>,
    /// The path of its parent; none for the root.
    pub(crate) parent: Option<String>,
    /// Its properties in the order of the file, without the defaults.
    pub(crate) properties: Vec<(String, String)>,
}

struct Reader {
    files: HashMap<String, String>,
    resources: HashMap<String, Section>,
}

impl Reader {
    fn resource(&self, id: &str) -> String {
        let Some(section) = self.resources.get(id) else { return "?".into() };
        let class = section.field_str("type").unwrap_or_default();
        let name = section.properties().find(|entry| entry.key() == "resource_name").and_then(|entry| entry.value());
        match name {
            Some(name) => format!("{class} {}", name.syntax().text()),
            None => class,
        }
    }

    /// Adds a property, then what the resources in it hold.
    fn read(&self, key: &str, value: &str, depth: usize, into: &mut Vec<(String, String)>) {
        let mut text = String::new();
        let mut inside = Vec::new();
        let mut rest = value;
        while let Some(found) = next_reference(rest) {
            text.push_str(&rest[..found.start]);
            if found.file {
                text.push_str(self.files.get(found.id).map_or("?", String::as_str));
            } else {
                text.push_str(&self.resource(found.id));
                inside.push(found.id);
            }
            rest = &rest[found.end..];
        }
        text.push_str(rest);
        into.push((key.to_owned(), text));
        if depth == DEPTH {
            return;
        }
        let alone = inside.len() == 1 && value.starts_with("SubResource(");
        for (index, id) in inside.into_iter().enumerate() {
            let Some(section) = self.resources.get(id) else { continue };
            let owner = if alone { key.to_owned() } else { format!("{key}[{index}]") };
            for entry in section.properties() {
                if let Some(value) = entry.value() {
                    self.read(&format!("{owner}›{}", entry.key()), &value.syntax().text().to_string(), depth + 1, into);
                }
            }
        }
    }
}

struct Reference<'a> {
    start: usize,
    end: usize,
    id: &'a str,
    /// A file of the project, or else a resource the scene embeds.
    file: bool,
}

/// The first `ExtResource("…")` or `SubResource("…")` outside a text.
fn next_reference(value: &str) -> Option<Reference<'_>> {
    let bytes = value.as_bytes();
    let (mut at, mut quoted) = (0, false);
    while at < bytes.len() {
        match bytes[at] {
            b'\\' if quoted => at += 1,
            b'"' => quoted = !quoted,
            b'E' | b'S' if !quoted => {
                for (opening, file) in [("ExtResource(\"", true), ("SubResource(\"", false)] {
                    let Some(tail) = value[at..].strip_prefix(opening) else { continue };
                    let length = tail.find("\")")?;
                    let end = at + opening.len() + length + 2;
                    return Some(Reference { start: at, end, id: &tail[..length], file });
                }
            }
            _ => {}
        }
        at += 1;
    }
    None
}

/// Every node of a scene, in the order of the file.
pub(crate) fn read(text: &str) -> Result<Vec<Node>, String> {
    let parsed = resource::parse(text);
    if parsed.has_errors() {
        return Err("Le parseur ne reconnaît pas cette version de la scène.".into());
    }
    let mut reader = Reader { files: HashMap::new(), resources: HashMap::new() };
    let mut nodes: Vec<Node> = Vec::new();
    let mut signals: BTreeMap<String, Vec<(String, String)>> = BTreeMap::new();
    let mut editable = Vec::new();
    for section in parsed.file().sections() {
        match section.name().as_deref() {
            Some("ext_resource") => {
                if let (Some(id), Some(path)) = (section.field_str("id"), section.field_str("path")) {
                    reader.files.insert(id, path);
                }
            }
            Some("sub_resource") => {
                if let Some(id) = section.field_str("id") {
                    reader.resources.insert(id, section);
                }
            }
            Some("node") => {
                let name = section.field_str("name").unwrap_or_default();
                let parent = section.field_str("parent");
                let path = match parent.as_deref() {
                    None => ".".into(),
                    Some(".") => name.clone(),
                    Some(parent) => format!("{parent}/{name}"),
                };
                let mut node = Node {
                    path,
                    name,
                    parent,
                    class: section.field_str("type").unwrap_or_default(),
                    instance: section.field("instance").and_then(|value| value.ext_resource_id()).and_then(|id| reader.files.get(&id).cloned()),
                    id: section.field("unique_id").map(|value| value.syntax().text().to_string()),
                    properties: Vec::new(),
                };
                if let Some(groups) = section.field("groups") {
                    node.properties.push(("groups".into(), groups.syntax().text().to_string()));
                }
                for entry in section.properties() {
                    if let Some(value) = entry.value() {
                        reader.read(&entry.key(), &value.syntax().text().to_string(), 0, &mut node.properties);
                    }
                }
                nodes.push(node);
            }
            Some("connection") => {
                let field = |name: &str| section.field_str(name).unwrap_or_default();
                let signal = (format!("signal {}", field("signal")), format!("{} · {}()", field("to"), field("method")));
                signals.entry(field("from")).or_default().push(signal);
            }
            Some("editable") => editable.extend(section.field_str("path")),
            _ => {}
        }
    }
    for node in &mut nodes {
        if editable.contains(&node.path) {
            node.properties.push(("Enfants modifiables".into(), "true".into()));
        }
        // Several methods on one signal are one value.
        for (signal, target) in signals.remove(&node.path).unwrap_or_default() {
            match node.properties.iter_mut().find(|(key, _)| *key == signal) {
                Some((_, targets)) => *targets = format!("{targets}, {target}"),
                None => node.properties.push((signal, target)),
            }
        }
    }
    Ok(nodes)
}

/// An older version, without the files the project no longer has: Godot would
/// refuse the whole scene. A file that moved is followed by its id. A node
/// that came from a missing scene stays as an empty node of this class.
pub(crate) fn openable(old: &str, today: &str, stand_in: &str, exists: impl Fn(&str) -> bool) -> String {
    let files = |text: &str| -> Vec<Section> { resource::parse(text).file().sections().filter(|section| section.name().as_deref() == Some("ext_resource")).collect() };
    let places: HashMap<String, String> = files(today).iter().filter_map(|section| Some((section.field_str("uid")?, section.field_str("path")?))).collect();
    let span = |section: &Section| {
        let range = section.syntax().text_range();
        usize::from(range.start())..usize::from(range.end())
    };
    let mut edits = Vec::new();
    let mut missing = Vec::new();
    for section in files(old) {
        let (Some(id), Some(path)) = (section.field_str("id"), section.field_str("path")) else { continue };
        if exists(&path) {
            continue;
        }
        let place = section.field_str("uid").and_then(|uid| places.get(&uid)).filter(|place| exists(place));
        match (place, section.field("path")) {
            (Some(place), Some(field)) => {
                let range = field.syntax().text_range();
                edits.push((usize::from(range.start())..usize::from(range.end()), format!("\"{place}\"")));
            }
            _ => {
                missing.push(format!("ExtResource(\"{id}\")"));
                edits.push((span(&section), String::new()));
            }
        }
    }
    if !missing.is_empty() {
        let named = |text: &str| missing.iter().any(|name| text.contains(name.as_str()));
        for section in resource::parse(old).file().sections() {
            for entry in section.properties().filter(|entry| entry.value().is_some_and(|value| named(&value.syntax().text().to_string()))) {
                let range = entry.syntax().text_range();
                edits.push((usize::from(range.start())..usize::from(range.end()), String::new()));
            }
            if let Some(field) = section.field("instance").filter(|field| named(&field.syntax().text().to_string())) {
                let range = field.syntax().text_range();
                let start = old[..usize::from(range.start())].rfind("instance").unwrap_or_default();
                edits.push((start..usize::from(range.end()), format!("type=\"{stand_in}\"")));
            }
        }
    }
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut text = old.to_owned();
    for (range, with) in edits {
        text.replace_range(range, &with);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_a_resource_holds_with_its_property() {
        let text = "[gd_scene format=3]\n\n[ext_resource type=\"Script\" path=\"res://a.gd\" id=\"1_a\"]\n\n[sub_resource type=\"Gradient\" id=\"G_1\"]\ncolors = PackedColorArray(1, 0)\n\n[sub_resource type=\"GradientTexture1D\" id=\"T_1\"]\ngradient = SubResource(\"G_1\")\n\n[sub_resource type=\"Animation\" id=\"A_1\"]\nresource_name = \"walk\"\nlength = 2.0\n\n[node name=\"Root\" type=\"Node2D\" unique_id=4 groups=[\"a\"]]\nscript = ExtResource(\"1_a\")\ntexture = SubResource(\"T_1\")\nlist = [SubResource(\"A_1\")]\nnote = \"SubResource(\\\"A_1\\\")\"\n\n[node name=\"Kid\" parent=\"Up\" index=\"0\"]\n\n[connection signal=\"ready\" from=\".\" to=\"Up\" method=\"go\"]\n";
        let nodes = read(text).unwrap();
        let expected = [
            ("groups", "[\"a\"]"),
            ("script", "res://a.gd"),
            ("texture", "GradientTexture1D"),
            ("texture›gradient", "Gradient"),
            ("texture›gradient›colors", "PackedColorArray(1, 0)"),
            ("list", "[Animation \"walk\"]"),
            ("list[0]›resource_name", "\"walk\""),
            ("list[0]›length", "2.0"),
            ("note", "\"SubResource(\\\"A_1\\\")\""),
            ("signal ready", "Up · go()"),
        ];
        let read: Vec<_> = nodes[0].properties.iter().map(|(key, value)| (key.as_str(), value.as_str())).collect();
        assert_eq!(read, expected);
        assert_eq!((nodes[0].path.as_str(), nodes[0].id.as_deref()), (".", Some("4")));
        assert_eq!((nodes[1].path.as_str(), nodes[1].class.as_str()), ("Up/Kid", ""));
    }

    #[test]
    fn opens_an_older_scene_without_the_files_that_are_gone() {
        let file = |uid: &str, path: &str, id: &str| format!("[ext_resource type=\"PackedScene\" uid=\"uid://{uid}\" path=\"res://{path}\" id=\"{id}\"]\n");
        let old = format!("[gd_scene format=3]\n\n{}{}\n[node name=\"Root\" type=\"Node3D\"]\nscene = ExtResource(\"2\")\nspeed = 2.0\n\n[node name=\"A\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"B\" parent=\".\" instance=ExtResource(\"2\")]\n", file("a", "old/a.tscn", "1"), file("b", "b.tscn", "2"));
        let today = file("a", "new/a.tscn", "9");
        let text = openable(&old, &today, "Node3D", |path| path == "res://new/a.tscn");
        assert!(!text.contains("b.tscn") && !text.contains("ExtResource(\"2\")"), "{text}");
        assert!(text.contains("path=\"res://new/a.tscn\" id=\"1\"") && text.contains("speed = 2.0"), "{text}");
        assert!(text.contains("[node name=\"B\" parent=\".\" type=\"Node3D\"]"), "{text}");
        assert!(!resource::parse(text.as_str()).has_errors());
    }
}
