//! Override sections, as Godot 4.8 saves them for a node that another scene
//! provides: a child of an editable instance, or a node of an inherited scene.
//! `[node name="Circle" parent="Coin" index="0" unique_id=…]` holds only the
//! properties that differ from the base scene, and goes away when none do.
//!
//! Godot finds the node again by its `index` and `unique_id` in the base scene.
//! When the parent has no section of its own, `parent_id_path` gives the ids
//! that lead to it: the instance's id in this scene, then the parent's id in
//! the base scene (only the latter in an inherited scene).

use super::{duplicate, editable, inherited, is_local_section, scene_node_path, span};
use gdsyntax::resource::{self, AstNode, Section};
use std::ops::Range;

/// Reads a scene of the project from its `res://` path.
pub(super) type BaseReader<'a> = &'a dyn Fn(&str) -> Result<String, String>;

/// A section that only overrides a node of a base scene.
pub(super) fn is_override(section: &Section) -> bool {
    section.name().as_deref() == Some("node")
        && section.field("parent").is_some()
        && !is_local_section(section)
        && section.field("instance").is_none()
        && section.field("instance_placeholder").is_none()
}

/// A section with the blank lines after it, up to the next section.
pub(super) fn extent(text: &str, section: &Section) -> Range<usize> {
    let range = span(section);
    let end = text[range.end..].find("\n[").map_or(text.len(), |offset| range.end + offset + 1);
    range.start..end
}

fn section_at(text: &str, path: &str) -> Option<Section> {
    resource::parse(text).file().sections().find(|section| scene_node_path(section).as_deref() == Some(path))
}

/// The node that provides `path` from another scene, and its path in that scene:
/// an editable instance, or the root of an inherited scene, written ".".
fn target(text: &str, path: &str) -> Option<(String, String)> {
    if path == "." {
        return None;
    }
    let instance = editable::roots(text).into_iter().filter(|root| editable::is_instance_root(text, root)).find_map(|root| {
        let inner = path.strip_prefix(root.as_str())?.strip_prefix('/')?;
        (!inner.is_empty()).then(|| (root.clone(), inner.to_owned()))
    });
    instance.or_else(|| section_at(text, ".").filter(inherited::root_is_inherited).map(|_| (".".to_owned(), path.to_owned())))
}

/// Joins a path inside the base scene to the node that provides it.
fn full(root: &str, inner: &str) -> String {
    if root == "." { inner.to_owned() } else { format!("{root}/{inner}") }
}

/// The text of the scene that a node of this scene provides.
fn base_text(text: &str, root: &str, read: BaseReader) -> Result<String, String> {
    let section = section_at(text, root).ok_or("Cette instance n’est pas dans la scène.")?;
    let id = section.field("instance").and_then(|value| value.ext_resource_id()).ok_or("Ce nœud n’utilise pas un fichier de scène.")?;
    let file = resource::parse(text)
        .file()
        .sections()
        .find(|section| section.name().as_deref() == Some("ext_resource") && section.field_str("id").as_deref() == Some(id.as_str()))
        .and_then(|section| section.field_str("path"))
        .ok_or("Le fichier de la scène de base est introuvable.")?;
    read(&file)
}

/// A node of the base scene: its unique id, its index among its siblings,
/// and its parent's path and unique id, unless the parent is the base root.
struct Place {
    unique_id: Option<String>,
    index: usize,
    parent: Option<(String, Option<String>)>,
}

/// The base scene's nodes by path.
struct Base(Vec<(String, Section)>);

impl Base {
    fn parse(text: &str) -> Result<Self, String> {
        let parsed = resource::parse(text);
        if parsed.has_errors() {
            return Err("Le parseur ne reconnaît pas la scène de base.".into());
        }
        Ok(Self(parsed.file().sections().filter_map(|section| Some((scene_node_path(&section)?, section))).collect()))
    }

    fn find(&self, path: &str) -> Option<&Section> {
        self.0.iter().find(|(other, _)| other == path).map(|(_, section)| section)
    }

    fn place(&self, inner: &str) -> Result<Place, String> {
        let section = self.find(inner).ok_or("Ce nœud ne figure pas dans la scène de base.")?;
        // A node of a scene instanced inside the base belongs to that other scene.
        if !(is_local_section(section) || duplicate::is_instance(section)) {
            return Err("Ce nœud appartient à une scène instanciée plus profondément : il reste en lecture seule.".into());
        }
        let parent = section.field_str("parent").ok_or("La racine de la scène de base se modifie sur sa propre section.")?;
        let index = self
            .0
            .iter()
            .filter(|(_, other)| other.field_str("parent").as_deref() == Some(parent.as_str()))
            .position(|(other, _)| other == inner)
            .ok_or("Ce nœud ne figure pas dans la scène de base.")?;
        let parent = (parent != ".").then(|| {
            let id = self.find(&parent).and_then(unique_id);
            (parent, id)
        });
        Ok(Place { unique_id: unique_id(section), index, parent })
    }

    /// The position of a node in tree order: the indices from the base root down.
    fn chain(&self, inner: &str) -> Option<Vec<usize>> {
        let place = self.place(inner).ok()?;
        let mut chain = match &place.parent {
            Some((parent, _)) => self.chain(parent)?,
            None => Vec::new(),
        };
        chain.push(place.index);
        Some(chain)
    }
}

fn unique_id(section: &Section) -> Option<String> {
    section.field("unique_id").map(|value| value.syntax().text().to_string())
}

/// Whether this scene can store an override for a node another scene provides.
pub(super) fn is_overridable(text: &str, path: &str, read: BaseReader) -> bool {
    target(text, path).is_some_and(|(root, inner)| base_text(text, &root, read).and_then(|base| Base::parse(&base)?.place(&inner)).is_ok())
}

/// The text of a property in the base scene, or `None` when the base leaves it at its default.
pub(super) fn base_value(text: &str, path: &str, key: &str, read: BaseReader) -> Option<String> {
    let (root, inner) = target(text, path)?;
    let base = Base::parse(&base_text(text, &root, read).ok()?).ok()?;
    base.find(&inner)?.property(key).map(|value| value.syntax().text().to_string())
}

/// The `parent_id_path` field of a section whose parent has none: the
/// instance's id here, then the parent's id in the base scene.
fn parent_ids(text: &str, root: &str, parent_id: Option<&str>) -> Option<String> {
    let mut ids = Vec::new();
    if root != "." {
        ids.push(unique_id(&section_at(text, root)?)?);
    }
    ids.push(parent_id?.to_owned());
    Some(format!(" parent_id_path=PackedInt32Array({})", ids.join(", ")))
}

/// Sets or removes `parent_id_path` on the sections whose parent is `parent`.
fn set_parent_ids(text: &mut String, parent: &str, field: Option<&str>) {
    let mut edits = Vec::new();
    for section in resource::parse(text.as_str()).file().sections() {
        if section.name().as_deref() != Some("node") || section.field_str("parent").as_deref() != Some(parent) {
            continue;
        }
        let Some(header) = section.header() else { continue };
        let fields: Vec<_> = header.fields().collect();
        if let Some(existing) = fields.iter().find(|item| item.name().as_deref() == Some("parent_id_path")) {
            let mut range = span(existing);
            while text.as_bytes().get(range.start.wrapping_sub(1)) == Some(&b' ') {
                range.start -= 1;
            }
            edits.push((range, field.unwrap_or_default().to_owned()));
        } else if let (Some(field), Some(after)) = (field, fields.iter().find(|item| item.name().as_deref() == Some("parent"))) {
            let end = span(after).end;
            edits.push((end..end, field.to_owned()));
        }
    }
    for (range, value) in edits.into_iter().rev() {
        text.replace_range(range, &value);
    }
}

/// The scene with an override section for a node another scene provides,
/// added where Godot writes it if the scene has none yet.
pub(super) fn with_section(text: &str, path: &str, read: BaseReader) -> Result<String, String> {
    let (root, inner) = target(text, path).ok_or("Ce nœud vient d’une autre scène sans pouvoir être surchargé ici.")?;
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    if let Some(existing) = sections.iter().find(|section| scene_node_path(section).as_deref() == Some(path)) {
        return if is_override(existing) { Ok(text.to_owned()) } else { Err("Ce nœud est déjà écrit dans la scène.".into()) };
    }
    let base = Base::parse(&base_text(text, &root, read)?)?;
    let mine = base.place(&inner)?;
    let name = inner.rsplit_once('/').map_or(inner.as_str(), |(_, name)| name);
    let parent = match &mine.parent {
        Some((parent, _)) => full(&root, parent),
        None => root.clone(),
    };
    let mut header = format!("[node name=\"{name}\" parent=\"{parent}\"");
    if let Some((_, parent_id)) = &mine.parent
        && section_at(text, &parent).is_none()
        && let Some(field) = parent_ids(text, &root, parent_id.as_deref())
    {
        header.push_str(&field);
    }
    header.push_str(&format!(" index=\"{}\"", mine.index));
    if let Some(id) = &mine.unique_id {
        header.push_str(&format!(" unique_id={id}"));
    }
    header.push(']');
    // Godot writes the nodes in tree order: the base root, then its children
    // in their order, the scene's own nodes after the base's under each parent.
    let wanted = base.chain(&inner).ok_or("Ce nœud ne figure pas dans la scène de base.")?;
    let order = |other: &str, section: &Section| -> Option<Vec<usize>> {
        if is_override(section) {
            return base.chain(other);
        }
        // The scene's own node comes after the base children of its nearest base ancestor.
        let mut head = other;
        let mut depth = 0;
        loop {
            head = match head.rsplit_once('/') {
                Some((up, _)) => up,
                None => return Some(vec![usize::MAX; depth + 1]),
            };
            depth += 1;
            if let Some(mut chain) = base.chain(head) {
                chain.extend(std::iter::repeat_n(usize::MAX, depth));
                return Some(chain);
            }
        }
    };
    let prefix = if root == "." { String::new() } else { format!("{root}/") };
    let start = sections.iter().position(|section| scene_node_path(section).as_deref() == Some(root.as_str())).ok_or("Racine introuvable.")?;
    let mut before = None;
    let mut last = start;
    for (offset, section) in sections.iter().enumerate().skip(start + 1) {
        let Some(other) = scene_node_path(section).filter(|other| other.starts_with(&prefix)) else {
            break;
        };
        last = offset;
        if order(&other[prefix.len()..], section).is_some_and(|order| order > wanted) {
            before = Some(offset);
            break;
        }
    }
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut output = text.to_owned();
    match before {
        Some(index) => output.insert_str(span(&sections[index]).start, &format!("{header}{newline}{newline}")),
        None => {
            let end = span(&sections[last]).end;
            let end = output[..end].trim_end_matches(['\r', '\n']).len();
            output.insert_str(end, &format!("{newline}{newline}{header}"));
        }
    }
    // Its children now find their parent by its section.
    set_parent_ids(&mut output, path, None);
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide.".into());
    }
    Ok(output)
}

/// Drops an override section left without anything to override, as Godot does.
pub(super) fn without_empty(text: &str, path: &str, read: BaseReader) -> String {
    let Some(section) = section_at(text, path).filter(|section| {
        is_override(section) && section.properties().next().is_none() && section.field("groups").is_none() && section.field("node_paths").is_none()
    }) else {
        return text.to_owned();
    };
    let mut output = text.to_owned();
    output.replace_range(extent(text, &section), "");
    let trimmed = output.trim_end_matches(['\r', '\n']).len();
    let newline = if text.contains("\r\n") { "\r\n" } else { "\n" };
    output.truncate(trimmed);
    output.push_str(newline);
    // Its children find their parent by ids again.
    if let Some((root, inner)) = target(text, path) {
        let id = base_text(text, &root, read).ok().and_then(|base| Base::parse(&base).ok()?.place(&inner).ok()?.unique_id);
        if let Some(field) = parent_ids(&output, &root, id.as_deref()) {
            set_parent_ids(&mut output, path, Some(&field));
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    const COIN: &str = "[gd_scene format=3 uid=\"uid://coin\"]\n\n[node name=\"Coin\" type=\"Area3D\" unique_id=10]\n\n[node name=\"Circle\" type=\"MeshInstance3D\" parent=\".\" unique_id=11]\n\n[node name=\"Glow\" type=\"MeshInstance3D\" parent=\"Circle\" unique_id=12]\n\n[node name=\"Spark\" type=\"Node3D\" parent=\"Circle/Glow\" unique_id=14]\n\n[node name=\"Sound\" type=\"AudioStreamPlayer3D\" parent=\".\" unique_id=13]\n";
    const LEVEL: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://coin\" path=\"res://coin.tscn\" id=\"1_c\"]\n\n[node name=\"Level\" type=\"Node3D\" unique_id=1]\n\n[node name=\"Coin\" parent=\".\" unique_id=10 instance=ExtResource(\"1_c\")]\n\n[node name=\"Lamp\" type=\"OmniLight3D\" parent=\".\" unique_id=2]\n\n[connection signal=\"ready\" from=\".\" to=\".\" method=\"go\"]\n";

    fn read(path: &str) -> Result<String, String> {
        (path == "res://coin.tscn").then(|| COIN.to_owned()).ok_or_else(|| path.to_owned())
    }

    #[test]
    fn writes_override_sections_of_an_editable_instance_where_godot_does() {
        let on = editable::toggle(LEVEL, "Coin", true).unwrap();
        assert!(is_overridable(&on, "Coin/Sound", &read) && !is_overridable(LEVEL, "Coin/Sound", &read));
        assert!(!is_overridable(&on, "Lamp", &read) && !is_overridable(&on, "Coin", &read));
        let sound = with_section(&on, "Coin/Sound", &read).unwrap();
        assert!(sound.contains("instance=ExtResource(\"1_c\")]\n\n[node name=\"Sound\" parent=\"Coin\" index=\"1\" unique_id=13]\n\n[node name=\"Lamp\""), "{sound}");
        // Deeper nodes name their parent by the instance's id and the parent's own id.
        let spark = with_section(&sound, "Coin/Circle/Glow/Spark", &read).unwrap();
        assert!(
            spark.contains("[node name=\"Spark\" parent=\"Coin/Circle/Glow\" parent_id_path=PackedInt32Array(10, 12) index=\"0\" unique_id=14]\n\n[node name=\"Sound\""),
            "{spark}"
        );
        // Once Glow has a section, Spark finds it by its path.
        let glow = with_section(&spark, "Coin/Circle/Glow", &read).unwrap();
        assert!(
            glow.contains("[node name=\"Glow\" parent=\"Coin/Circle\" parent_id_path=PackedInt32Array(10, 11) index=\"0\" unique_id=12]\n\n[node name=\"Spark\" parent=\"Coin/Circle/Glow\" index=\"0\" unique_id=14]"),
            "{glow}"
        );
        assert_eq!(with_section(&glow, "Coin/Circle/Glow", &read).unwrap(), glow, "an existing section is reused");
        assert_eq!(without_empty(&glow, "Coin/Circle/Glow", &read), spark, "the ids come back with the empty section gone");
        assert_eq!(without_empty(&sound, "Coin/Sound", &read), on);
        assert_eq!(editable::toggle(&glow, "Coin", false).unwrap(), LEVEL);
    }

    #[test]
    fn writes_override_sections_of_an_inherited_scene_where_godot_does() {
        let inherited = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://coin.tscn\" id=\"1\"]\n\n[node name=\"Coin\" unique_id=10 instance=ExtResource(\"1\")]\n\n[node name=\"Local\" type=\"Node3D\" parent=\"Circle/Glow\" parent_id_path=PackedInt32Array(12) index=\"1\" unique_id=40]\n";
        assert!(is_overridable(inherited, "Circle/Glow", &read) && !is_overridable(inherited, ".", &read));
        let glow = with_section(inherited, "Circle/Glow", &read).unwrap();
        assert_eq!(
            glow,
            inherited.replace(
                "[node name=\"Local\" type=\"Node3D\" parent=\"Circle/Glow\" parent_id_path=PackedInt32Array(12)",
                "[node name=\"Glow\" parent=\"Circle\" parent_id_path=PackedInt32Array(11) index=\"0\" unique_id=12]\n\n[node name=\"Local\" type=\"Node3D\" parent=\"Circle/Glow\""
            )
        );
        // The scene's own child stays after the base node it hangs from.
        let sound = with_section(&glow, "Sound", &read).unwrap();
        assert!(sound.ends_with("unique_id=40]\n\n[node name=\"Sound\" parent=\".\" index=\"1\" unique_id=13]\n"), "{sound}");
        assert_eq!(without_empty(&glow, "Circle/Glow", &read), inherited);
    }
}
