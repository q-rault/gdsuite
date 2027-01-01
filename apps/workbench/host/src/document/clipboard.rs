//! Nodes copied from a scene and pasted in the same one or in another: their
//! sections, with the resources they use, the connections between them and new
//! ids where the scene already has theirs.

use super::duplicate::{
    copy_block, duplication_roots, is_instance, join_path, remap_scene_path, remap_value, replace_string_field, split_path, supports_node_copy,
};
use super::external::{ExternalFile, declare, place_external, references};
use super::library::new_id;
use super::names::free_name;
use super::{SceneChange, SceneOperation, is_local_section, scene_node_path, span};
use gdsyntax::resource::{self, Section};
use std::collections::{HashMap, HashSet};

/// The scene as it was when the nodes were copied: they can be changed or
/// deleted since.
#[derive(Clone)]
pub struct Clip {
    text: String,
    roots: Vec<String>,
    /// The scene they were cut from, and how many edits it had before.
    pub cut: Option<(String, usize)>,
}

/// Where a paste puts the nodes.
#[derive(Clone, Copy)]
pub enum Place<'a> {
    /// The last children of this node.
    Under(&'a str),
    /// The next siblings of this node.
    Beside(&'a str),
}

fn named(section: &Section, kind: &str) -> bool {
    section.name().as_deref() == Some(kind)
}

/// The nodes of a scene by path. A path that appears twice is refused.
fn nodes(sections: &[Section]) -> Result<HashMap<String, &Section>, String> {
    let mut nodes = HashMap::new();
    for section in sections {
        if let Some(path) = scene_node_path(section)
            && nodes.insert(path, section).is_some()
        {
            return Err("La scène contient des chemins de nœuds ambigus.".into());
        }
    }
    Ok(nodes)
}

/// `text` with the ids of the resources it names replaced.
pub(super) fn rename_references(text: &str, ids: &HashMap<(String, String), String>) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((at, kind)) = ["ExtResource", "SubResource"].iter().filter_map(|kind| Some((rest.find(&format!("{kind}(\""))?, *kind))).min() {
        let start = at + kind.len() + 2;
        let Some(length) = rest[start..].find('"') else { break };
        let id = &rest[start..start + length];
        output.push_str(&rest[..start]);
        output.push_str(ids.get(&(kind.to_owned(), id.to_owned())).map_or(id, String::as_str));
        rest = &rest[start + length..];
    }
    output + rest
}

/// A scene or a resource file with resources of another one.
pub(super) struct Brought {
    pub(super) text: String,
    /// The new id of each one, by its kind and the id it had.
    pub(super) ids: HashMap<(String, String), String>,
    /// The files it did not declare before, to put where Godot does.
    pub(super) added: Vec<String>,
}

/// Brings the resources that `used` names, and in turn those of the embedded
/// ones, from `source_text` to the text of `scene`: before the embedded
/// resource `user`, or before the nodes when it is empty.
pub(super) fn bring_resources(text: String, source_text: &str, source: &[Section], used: Vec<(&str, String)>, scene: &str, user: &str) -> Result<Brought, String> {
    let mut pending: Vec<(String, String)> = used.into_iter().map(|(kind, id)| (kind.to_owned(), id)).collect();
    let mut used: HashSet<(String, String)> = HashSet::new();
    while let Some(reference) = pending.pop() {
        if reference.0 == "SubResource"
            && !used.contains(&reference)
            && let Some(section) = source.iter().find(|section| named(section, "sub_resource") && section.field_str("id").as_ref() == Some(&reference.1))
        {
            pending.extend(references(&source_text[span(section)]).into_iter().map(|(kind, id)| (kind.to_owned(), id)));
        }
        used.insert(reference);
    }

    let gap = if text.contains("\r\n") { "\r\n" } else { "\n" }.repeat(2);
    let mut output = text;
    let mut ids = HashMap::new();
    let mut added = Vec::new();
    for section in source.iter().filter(|section| named(section, "ext_resource")) {
        let Some(id) = section.field_str("id") else { continue };
        let key = ("ExtResource".to_owned(), id);
        if !used.contains(&key) {
            continue;
        }
        let [kind, uid, path] = ["type", "uid", "path"].map(|field| section.field_str(field).unwrap_or_default());
        if path == scene {
            return Err("Une scène ne peut pas s’instancier elle-même.".into());
        }
        let (declared, id, new) = declare(&output, &ExternalFile { kind: &kind, uid: &uid, path: &path })?;
        output = declared;
        if new {
            added.push(id.clone());
        }
        ids.insert(key, id);
    }
    for section in source.iter().filter(|section| named(section, "sub_resource")) {
        let Some(id) = section.field_str("id") else { continue };
        let key = ("SubResource".to_owned(), id.clone());
        if !used.contains(&key) {
            continue;
        }
        let block = rename_references(&copy_block(source_text, span(section), Vec::new()), &ids);
        let parsed = resource::parse(&output);
        let sections: Vec<Section> = parsed.file().sections().collect();
        // In the scene they come from, copies share their resources, as in Godot.
        let known = sections.iter().find(|section| named(section, "sub_resource") && section.field_str("id").as_ref() == Some(&id));
        let new = match known {
            Some(known) if output[span(known)].trim_end() == block => {
                ids.insert(key, id);
                continue;
            }
            Some(_) => new_id(&sections, &section.field_str("type").unwrap_or_default(), &format!("{scene}/{id}")),
            None => id.clone(),
        };
        let mut edits = Vec::new();
        replace_string_field(section, "id", &new, &mut edits);
        let block = rename_references(&copy_block(source_text, span(section), edits), &ids);
        let first = sections.iter().find(|section| match user {
            "" => named(section, "node") || named(section, "resource"),
            user => named(section, "sub_resource") && section.field_str("id").as_deref() == Some(user),
        }).ok_or("La scène n’a pas de nœud.")?;
        output.insert_str(span(first).start, &format!("{block}{gap}"));
        ids.insert(key, new);
    }
    Ok(Brought { text: output, ids, added })
}

impl Clip {
    pub fn new(text: &str, selection: &[String]) -> Result<Self, String> {
        if selection.is_empty() || selection.iter().any(|path| path == ".") {
            return Err("Sélectionnez des nœuds locaux autres que la racine.".into());
        }
        let parsed = resource::parse(text);
        let sections: Vec<Section> = parsed.file().sections().collect();
        let nodes = nodes(&sections)?;
        let mut roots: Vec<String> = duplication_roots(selection).into_iter().map(str::to_owned).collect();
        for path in &roots {
            if !nodes.get(path).is_some_and(|node| is_local_section(node) || is_instance(node)) {
                return Err(format!("Le nœud {path} est hérité ou en lecture seule."));
            }
        }
        // In the order of the tree, not of the clicks.
        roots.sort_by_key(|path| span(nodes[path]).start);
        let copied: HashMap<&str, String> = nodes.keys().filter(|path| within(path, &roots)).map(|path| (path.as_str(), path.clone())).collect();
        if let Some(path) = copied.keys().find(|path| !supports_node_copy(nodes[**path], path, &nodes, &copied)) {
            return Err(format!("Le sous-arbre contient un nœud en lecture seule ({path})."));
        }
        Ok(Self { text: text.to_owned(), roots, cut: None })
    }

    pub fn count(&self) -> usize {
        self.roots.len()
    }

    pub fn roots(&self) -> &[String] {
        &self.roots
    }

    /// `text` with the nodes where they were cut from, as before their move.
    /// The scene they were copied from when they do not fit there anymore.
    pub fn put_back(&self, text: &str, scene: &str) -> String {
        let mut back = text.to_owned();
        for root in &self.roots {
            let alone = Self { text: self.text.clone(), roots: vec![root.clone()], cut: None };
            match alone.paste(&back, scene, Place::Under(split_path(root).0), &[], &[]) {
                Ok(change) if change.after == [root.clone()] => back = change.text,
                _ => return self.text.clone(),
            }
        }
        back
    }

    /// Pastes at `place`. `scene` is the target's `res://` path, which
    /// cannot hold an instance of itself.
    pub(super) fn paste(&self, text: &str, scene: &str, place: Place, selection: &[String], live_paths: &[String]) -> Result<SceneChange, String> {
        let (parent, beside) = match place {
            Place::Under(parent) => (parent, None),
            Place::Beside(".") => return Err("Un nœud ne peut pas être collé à côté de la racine de la scène.".into()),
            Place::Beside(path) => (split_path(path).0, Some(path)),
        };
        let source = resource::parse(&self.text);
        let source: Vec<Section> = source.file().sections().collect();
        let source_nodes = nodes(&source)?;
        let parsed = resource::parse(text);
        let sections: Vec<Section> = parsed.file().sections().collect();
        let target = nodes(&sections)?;
        if !target.get(parent).is_some_and(|node| parent == "." || is_local_section(node) || is_instance(node)) {
            return Err("Ce parent est hérité ou en lecture seule.".into());
        }

        let mut taken: HashSet<String> = target.keys().chain(live_paths).cloned().collect();
        let mut moved = HashMap::new();
        for root in &self.roots {
            if source_nodes[root].field("index").is_some() {
                return Err("La scène fixe explicitement l’ordre de ce nœud sous son parent.".into());
            }
            let name = free_name(split_path(root).1, |name| taken.contains(&join_path(parent, name)));
            let path = join_path(parent, &name);
            taken.insert(path.clone());
            moved.insert(root.as_str(), path);
        }
        let after: Vec<String> = self.roots.iter().map(|root| moved[root.as_str()].clone()).collect();
        let remapped: HashMap<&str, String> =
            source_nodes.keys().filter_map(|path| Some((path.as_str(), remap_scene_path(path, &moved)?))).collect();

        let mut unique_ids: HashSet<i64> = sections.iter().filter_map(|section| section.field("unique_id")?.as_int()).collect();
        let mut unique_names: HashSet<String> = sections.iter().filter(|section| is_unique(section)).filter_map(|section| section.field_str("name")).collect();
        let mut next_id = 1;
        let (mut blocks, mut connections, mut editable) = (Vec::new(), Vec::new(), Vec::new());
        let mut beside_blocks = vec![Vec::new(); self.roots.len()];
        for section in &source {
            let mut edits = Vec::new();
            if let Some(path) = scene_node_path(section)
                && let Some(copy) = remapped.get(path.as_str())
            {
                let (parent, name) = split_path(copy);
                replace_string_field(section, "name", name, &mut edits);
                replace_string_field(section, "parent", parent, &mut edits);
                if let Some(owner) = section.field_str("owner").and_then(|owner| remap_scene_path(&owner, &remapped)) {
                    replace_string_field(section, "owner", &owner, &mut edits);
                }
                if let Some(value) = section.field("unique_id")
                    && !value.as_int().is_some_and(|id| unique_ids.insert(id))
                {
                    while !unique_ids.insert(next_id) {
                        next_id += 1;
                    }
                    edits.push((span(&value), next_id.to_string()));
                }
                for property in section.properties() {
                    if property.key() == "unique_name_in_owner" {
                        // Another node of the scene already answers to this name.
                        if is_unique(section) && !unique_names.insert(name.to_owned())
                            && let Some(value) = property.value()
                        {
                            edits.push((span(&value), "false".into()));
                        }
                    } else if let Some(value) = property.value() {
                        remap_value(&value, &path, copy, &remapped, &mut edits);
                    }
                }
                let block = copy_block(&self.text, span(section), edits);
                match self.roots.iter().position(|root| within(&path, std::slice::from_ref(root))) {
                    // Godot puts each one right after the node chosen: the last one copied comes first.
                    Some(root) if beside.is_some() => beside_blocks[self.roots.len() - 1 - root].push(block),
                    _ => blocks.push(block),
                }
            } else if named(section, "connection") {
                // Both ends must come along: the other scene has no such node.
                let end = |field: &str| section.field_str(field).and_then(|path| remap_scene_path(&path, &remapped));
                if let (Some(from), Some(to)) = (end("from"), end("to")) {
                    replace_string_field(section, "from", &from, &mut edits);
                    replace_string_field(section, "to", &to, &mut edits);
                    connections.push(copy_block(&self.text, span(section), edits));
                }
            } else if named(section, "editable")
                && let Some(path) = section.field_str("path").and_then(|path| remap_scene_path(&path, &remapped))
            {
                replace_string_field(section, "path", &path, &mut edits);
                editable.push(copy_block(&self.text, span(section), edits));
            }
        }

        let used = blocks.iter().chain(beside_blocks.iter().flatten()).chain(&connections).flat_map(|block| references(block)).collect();
        let gap = if text.contains("\r\n") { "\r\n" } else { "\n" }.repeat(2);
        let Brought { text: mut output, ids, added } = bring_resources(text.to_owned(), &self.text, &source, used, scene, "")?;

        if let Some(anchor) = beside {
            let parsed = resource::parse(&output);
            let sections: Vec<Section> = parsed.file().sections().collect();
            let mut edits = Vec::new();
            let after = super::order::after(&output, &sections, anchor, self.roots.len(), &mut edits)?;
            let mut pasted = String::new();
            for (nth, node) in beside_blocks.iter().enumerate() {
                for (row, block) in node.iter().enumerate() {
                    let block = rename_references(block, &ids);
                    pasted.push_str(&gap);
                    pasted.push_str(&if row == 0 { after.place(&block, nth)? } else { block });
                }
            }
            edits.push((after.at..after.at, pasted));
            edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
            for (range, text) in edits {
                output.replace_range(range, &text);
            }
        }
        for (kind, before, blocks) in [("node", None, &blocks), ("connection", Some("node"), &connections), ("editable", Some("connection"), &editable)] {
            if blocks.is_empty() {
                continue;
            }
            let blocks: Vec<String> = blocks.iter().map(|block| rename_references(block, &ids)).collect();
            let parsed = resource::parse(&output);
            let sections: Vec<Section> = parsed.file().sections().collect();
            // After the last of its kind, or where Godot writes the first.
            let last = [Some(kind), before, Some("node")].into_iter().flatten().find_map(|kind| sections.iter().rfind(|section| named(section, kind)));
            let last = last.map(span).ok_or("La scène n’a pas de nœud.")?;
            let end = last.start + output[last].trim_end().len();
            output.insert_str(end, &format!("{gap}{}", blocks.join(&gap)));
        }
        for id in added {
            output = place_external(output, &id)?;
        }
        if resource::parse(&output).has_errors() {
            return Err("Impossible de coller ces nœuds dans une scène valide.".into());
        }
        Ok(SceneChange { text: output, before: selection.to_vec(), after, operation: SceneOperation::Paste, file: None })
    }
}

fn is_unique(section: &Section) -> bool {
    section.property("unique_name_in_owner").is_some_and(|value| value.as_bool() == Some(true))
}

fn within(path: &str, roots: &[String]) -> bool {
    roots.iter().any(|root| path.strip_prefix(root.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/')))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOURCE: &str = r#"[gd_scene format=3]

[ext_resource type="Texture2D" uid="uid://tex" path="res://t.webp" id="1_a"]
[ext_resource type="Script" path="res://s.gd" id="2_b"]

[sub_resource type="StandardMaterial3D" id="Mat_1"]
albedo_texture = ExtResource("1_a")

[sub_resource type="BoxMesh" id="Box_1"]
material = SubResource("Mat_1")

[node name="World" type="Node3D" unique_id=1]
script = ExtResource("2_b")

[node name="A" type="MeshInstance3D" parent="." unique_id=2]
unique_name_in_owner = true
mesh = SubResource("Box_1")

[node name="Child" type="Node3D" parent="A" unique_id=3]
metadata/up = NodePath("..")

[node name="B" type="Node3D" parent="." unique_id=4]

[connection signal="ready" from="A/Child" to="A" method="show"]
[connection signal="ready" from="A" to="B" method="show"]
"#;

    fn paths(text: &str) -> Vec<String> {
        resource::parse(text).file().sections().filter_map(|section| scene_node_path(&section)).collect()
    }

    #[test]
    fn a_paste_brings_the_resources_to_another_scene() {
        let clip = Clip::new(SOURCE, &["A/Child".into(), "A".into()]).unwrap();
        let target = "[gd_scene format=3]\n\n[sub_resource type=\"SphereMesh\" id=\"Box_1\"]\n\n[node name=\"Room\" type=\"Node3D\" unique_id=2]\n\n[node name=\"A\" type=\"Node3D\" parent=\".\" unique_id=9]\n\n[node name=\"A2\" type=\"Node3D\" parent=\".\"]\n";
        let change = clip.paste(target, "res://room.tscn", Place::Under("."), &[], &[]).unwrap();
        assert_eq!(change.after, ["A3"]);
        assert_eq!(paths(&change.text), [".", "A", "A2", "A3", "A3/Child"]);
        let text = &change.text;
        assert!(text.contains("[ext_resource type=\"Texture2D\" uid=\"uid://tex\" path=\"res://t.webp\" id=\"") && !text.contains("s.gd"), "{text}");
        // The scene has another resource with this id: the box takes a new one.
        assert!(text.contains("[sub_resource type=\"SphereMesh\" id=\"Box_1\"]") && !text.contains("mesh = SubResource(\"Box_1\")"), "{text}");
        assert!(text.contains("material = SubResource(\"Mat_1\")"));
        assert!(text.contains("[node name=\"A3\" type=\"MeshInstance3D\" parent=\".\" unique_id=1]"), "{text}");
        assert!(text.contains("[connection signal=\"ready\" from=\"A3/Child\" to=\"A3\" method=\"show\"]") && text.matches("[connection").count() == 1);
        assert!(text.contains("metadata/up = NodePath(\"..\")") && text.contains("unique_name_in_owner = true"));
        // Every reference has its section, before its use.
        for (kind, id) in references(text) {
            let kind = if kind == "ExtResource" { "ext_resource" } else { "sub_resource" };
            let declared = text.find(&format!("[{kind} ")).unwrap();
            assert!(text[declared..].contains(&format!("id=\"{id}\"]")), "{kind} {id}");
        }
    }

    #[test]
    fn a_paste_in_the_same_scene_shares_the_resources() {
        let clip = Clip::new(SOURCE, &["A".into()]).unwrap();
        let change = clip.paste(SOURCE, "res://world.tscn", Place::Under("B"), &["B".into()], &[]).unwrap();
        assert_eq!((change.after.as_slice(), change.before.as_slice()), (["B/A".to_owned()].as_slice(), ["B".to_owned()].as_slice()));
        assert_eq!(change.text.matches("[sub_resource").count(), 2);
        assert_eq!(change.text.matches("[ext_resource").count(), 2);
        assert_eq!(change.text.matches("mesh = SubResource(\"Box_1\")").count(), 2);
        assert_eq!(change.text.matches("unique_name_in_owner = true").count(), 1, "one node answers to %A");
        let text = SOURCE.replace("[node name=\"A\" type=\"MeshInstance3D\" parent=\".\" unique_id=2]\nunique_name_in_owner = true\nmesh = SubResource(\"Box_1\")\n\n[node name=\"Child\" type=\"Node3D\" parent=\"A\" unique_id=3]\nmetadata/up = NodePath(\"..\")\n\n", "").replace("[connection signal=\"ready\" from=\"A/Child\" to=\"A\" method=\"show\"]\n[connection signal=\"ready\" from=\"A\" to=\"B\" method=\"show\"]\n", "");
        let change = clip.paste(&text, "res://world.tscn", Place::Under("."), &[], &[]).unwrap();
        assert!(change.text.contains("[node name=\"A\" type=\"MeshInstance3D\" parent=\".\" unique_id=2]\nunique_name_in_owner = true"), "cut, then pasted as it was: {}", change.text);
    }

    /// As the real Godot 4.8 does: each one right after the node chosen, so the last one comes first.
    #[test]
    fn a_paste_beside_a_node_comes_right_after_it() {
        let clip = Clip::new(SOURCE, &["A/Child".into(), "B".into()]).unwrap();
        let change = clip.paste(SOURCE, "res://world.tscn", Place::Beside("A"), &["A".into()], &[]).unwrap();
        assert_eq!(change.after, ["Child", "B2"]);
        assert_eq!(paths(&change.text), [".", "A", "A/Child", "B2", "Child", "B"]);
        assert!(change.text.contains("\n\n[node name=\"B2\" type=\"Node3D\" parent=\".\" unique_id=6]\n\n[node name=\"Child\"") && !change.text.contains("\n\n\n"), "{}", change.text);
        let change = clip.paste(SOURCE, "res://world.tscn", Place::Beside("A/Child"), &[], &[]).unwrap();
        assert_eq!(paths(&change.text), [".", "A", "A/Child", "A/B", "A/Child2", "B"]);
        assert!(clip.paste(SOURCE, "res://world.tscn", Place::Beside("."), &[], &[]).is_err());
        // In an inherited scene, the place is written.
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://base.tscn\" id=\"1\"]\n\n[node name=\"W\" instance=ExtResource(\"1\")]\n\n[node name=\"X\" type=\"Node\" parent=\".\" index=\"1\" unique_id=30]\n\n[node name=\"Y\" type=\"Node\" parent=\".\" index=\"2\" unique_id=40]\n";
        let text = clip.paste(scene, "res://other.tscn", Place::Beside("X"), &[], &[]).unwrap().text;
        for header in ["\"B\" type=\"Node3D\" parent=\".\" index=\"2\" unique_id=4]", "\"Child\" type=\"Node3D\" parent=\".\" index=\"3\" unique_id=3]", "\"Y\" type=\"Node\" parent=\".\" index=\"4\""] {
            assert!(text.contains(header), "{header}\n{text}");
        }
    }

    #[test]
    fn refuses_what_it_cannot_paste() {
        assert!(Clip::new(SOURCE, &[".".into()]).is_err() && Clip::new(SOURCE, &[]).is_err() && Clip::new(SOURCE, &["Z".into()]).is_err());
        let scene = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n\n[node name=\"W\" type=\"Node3D\"]\n\n[node name=\"Coin\" parent=\".\" instance=ExtResource(\"1\")]\n";
        let clip = Clip::new(scene, &["Coin".into()]).unwrap();
        let coin = "[gd_scene format=3]\n\n[node name=\"Coin\" type=\"Node3D\"]\n";
        assert!(clip.paste(coin, "res://coin.tscn", Place::Under("."), &[], &[]).is_err());
        let change = clip.paste(coin, "res://other.tscn", Place::Under("."), &[], &[]).unwrap();
        assert_eq!(paths(&change.text), [".", "Coin"]);
        assert!(clip.paste(coin, "res://other.tscn", Place::Under("Nope"), &[], &[]).is_err());
    }
}
