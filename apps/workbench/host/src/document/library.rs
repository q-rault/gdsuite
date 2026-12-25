//! Animation libraries saved inside a scene: the `_data` dictionary that maps
//! names to `Animation` sub-resources, and the sections of those animations.
//!
//! Every library of the 1,302 corpus scenes is written as sorted lines such as
//! `&"walk": SubResource("Animation_ce6v8")`. The host regenerates that text and
//! edits a library only when the regenerated text equals the file.

use super::{SceneChange, SceneOperation, scene_node_path, span};
use gdsyntax::resource::{self, AstNode, Section};
use std::collections::HashSet;
use std::ops::Range;

/// One edit of a scene's animations, as the host plans it from Godot's reply.
pub enum ClipEdit<'a> {
    Add { key: &'a str, body: &'a str },
    Rename { key: &'a str, name: &'a str },
    Delete { key: &'a str },
}

struct Library {
    entries: Vec<(String, String)>,
    value: Range<usize>,
    section_start: usize,
}

fn library_text(entries: &[(String, String)]) -> String {
    if entries.is_empty() {
        return "{}".into();
    }
    let lines: Vec<String> = entries
        .iter()
        .map(|(name, id)| format!("&\"{name}\": SubResource(\"{id}\")"))
        .collect();
    format!("{{\n{}\n}}", lines.join(",\n"))
}

fn parse_entries(value: &str) -> Option<Vec<(String, String)>> {
    if value == "{}" {
        return Some(Vec::new());
    }
    let inner = value.strip_prefix("{\n")?.strip_suffix("\n}")?;
    inner
        .split('\n')
        .map(|line| {
            let line = line.strip_suffix(',').unwrap_or(line);
            let rest = line.strip_prefix("&\"")?;
            let (name, id) = rest.split_once("\": SubResource(\"")?;
            let id = id.strip_suffix("\")")?;
            Some((name.to_owned(), id.to_owned()))
        })
        .collect()
}

fn library(sections: &[Section], id: &str) -> Result<Library, String> {
    let mut found = sections.iter().filter(|section| {
        section.name().as_deref() == Some("sub_resource")
            && section.field_str("type").as_deref() == Some("AnimationLibrary")
            && section.field_str("id").as_deref() == Some(id)
    });
    let section = found
        .next()
        .ok_or("Cette bibliothèque d’animations n’est pas enregistrée dans la scène ouverte.")?;
    if found.next().is_some() {
        return Err("Plusieurs bibliothèques portent cet identifiant.".into());
    }
    let mut properties = section.properties();
    let data = properties
        .next()
        .filter(|entry| entry.key() == "_data")
        .and_then(|entry| entry.value())
        .ok_or("La bibliothèque n’a pas la forme attendue.")?;
    if properties.next().is_some() {
        return Err("La bibliothèque contient d’autres propriétés que ses animations.".into());
    }
    let text = data.syntax().text().to_string();
    let entries = parse_entries(&text)
        .filter(|entries| library_text(entries) == text)
        .ok_or("La bibliothèque n’est pas écrite comme Godot l’écrit. Elle reste intacte.")?;
    Ok(Library { entries, value: span(&data), section_start: span(section).start })
}

/// A new Godot-style id such as `Animation_k3x9q`, unused in the file.
fn new_animation_id(sections: &[Section], seed: &str) -> String {
    new_id(sections, "Animation", seed)
}

pub(super) fn new_id(sections: &[Section], class: &str, seed: &str) -> String {
    let taken: HashSet<String> = sections.iter().filter_map(|section| section.field_str("id")).collect();
    let mut state = seed.bytes().fold(0x9e37_79b9_7f4a_7c15_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    });
    loop {
        let suffix: String = (0..5)
            .map(|_| {
                state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                b"abcdefghijklmnopqrstuvwxyz0123456789"[(state >> 33) as usize % 36] as char
            })
            .collect();
        let id = format!("{class}_{suffix}");
        if !taken.contains(&id) {
            return id;
        }
    }
}

fn full_name(library: &str, key: &str) -> String {
    if library.is_empty() { key.to_owned() } else { format!("{library}/{key}") }
}

/// The player's `autoplay` value, the range of the value and that of its line.
type Autoplay = (String, Range<usize>, Range<usize>);

/// The player's `autoplay` value and the range of its whole line, when this file sets it.
fn autoplay(text: &str, sections: &[Section], player: &str) -> Result<Option<Autoplay>, String> {
    let mut found = sections.iter().filter(|section| scene_node_path(section).as_deref() == Some(player));
    let Some(section) = found.next() else {
        return Ok(None);
    };
    if found.next().is_some() {
        return Err("Ce lecteur apparaît plusieurs fois dans la scène.".into());
    }
    let Some(entry) = section.properties().find(|entry| entry.key() == "autoplay") else {
        return Ok(None);
    };
    let value = entry.value().ok_or("Valeur d’autoplay illisible.")?;
    let mut line = span(&entry);
    let content = text[line.clone()].trim_end_matches(['\n', '\r']).len();
    line.end = line.start + content;
    if text[line.end..].starts_with('\n') {
        line.end += 1;
    }
    Ok(Some((value.syntax().text().to_string(), span(&value), line)))
}

/// Adds, renames or removes an animation of a library saved in the scene.
pub(super) fn plan(
    text: &str,
    library_id: &str,
    library_name: &str,
    player: &str,
    edit: ClipEdit,
    selection: &[String],
) -> Result<SceneChange, String> {
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    let mut library = library(&sections, library_id)?;
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let quoted = |name: &str| format!("&\"{name}\"");
    let mut added = None;
    let forbidden = |name: &str| name.is_empty() || name.contains(['"', '\\', '/', ':', ',', '[']);
    match edit {
        ClipEdit::Add { key, body } => {
            if forbidden(key) || library.entries.iter().any(|(name, _)| name == key) {
                return Err("Ce nom d’animation n’est pas disponible.".into());
            }
            let id = new_animation_id(&sections, key);
            library.entries.push((key.to_owned(), id.clone()));
            added = Some(id.clone());
            let body = if body.is_empty() { String::new() } else { format!("{body}\n") };
            changes.push((
                library.section_start..library.section_start,
                format!("[sub_resource type=\"Animation\" id=\"{id}\"]\n{body}\n"),
            ));
        }
        ClipEdit::Rename { key, name } => {
            if forbidden(name) || library.entries.iter().any(|(entry, _)| entry == name) {
                return Err("Ce nom d’animation n’est pas disponible.".into());
            }
            let entry = library
                .entries
                .iter_mut()
                .find(|(entry, _)| entry == key)
                .ok_or("Cette animation ne figure pas dans la bibliothèque.")?;
            entry.0 = name.to_owned();
            if let Some((value, range, _)) = autoplay(text, &sections, player)?
                && value == quoted(&full_name(library_name, key))
            {
                changes.push((range, quoted(&full_name(library_name, name))));
            }
        }
        ClipEdit::Delete { key } => {
            let index = library
                .entries
                .iter()
                .position(|(entry, _)| entry == key)
                .ok_or("Cette animation ne figure pas dans la bibliothèque.")?;
            let (_, id) = library.entries.remove(index);
            // The section goes too unless something else in the file uses it.
            if text.matches(&format!("SubResource(\"{id}\")")).count() == 1 {
                let section = sections
                    .iter()
                    .find(|section| {
                        section.name().as_deref() == Some("sub_resource")
                            && section.field_str("id").as_deref() == Some(id.as_str())
                    })
                    .ok_or("La section de cette animation est introuvable.")?;
                let mut range = span(section);
                // A section ends with its own blank line before the next header.
                while text[range.end..].starts_with('\n') && !text[range.start..range.end].ends_with("\n\n") {
                    range.end += 1;
                }
                changes.push((range, String::new()));
            }
            if let Some((value, _, line)) = autoplay(text, &sections, player)?
                && value == quoted(&full_name(library_name, key))
            {
                changes.push((line, String::new()));
            }
        }
    }
    library.entries.sort_by(|(left, _), (right, _)| left.as_bytes().cmp(right.as_bytes()));
    changes.push((library.value.clone(), library_text(&library.entries)));
    changes.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut output = text.to_owned();
    for (range, value) in changes {
        output.replace_range(range, &value);
    }
    // Godot writes the animations in the order of their names.
    if let Some(id) = added {
        output = super::external::place_sub_resource(output, &id)?;
    }
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide après cette modification.".into());
    }
    Ok(SceneChange {
        text: output,
        before: selection.to_vec(),
        after: selection.to_vec(),
        operation: SceneOperation::AnimationClip,
        file: None,
    })
}

/// Gives a player saved in this scene, and without any library, a default
/// library holding its first animation, as Godot's editor does.
pub(super) fn plan_first(
    text: &str,
    player: &str,
    key: &str,
    body: &str,
    selection: &[String],
) -> Result<SceneChange, String> {
    let parsed = resource::parse(text);
    let sections: Vec<Section> = parsed.file().sections().collect();
    if key.is_empty() || key.contains(['"', '\\', '/', ':', ',', '[']) {
        return Err("Ce nom d’animation n’est pas disponible.".into());
    }
    let mut found = sections.iter().filter(|section| scene_node_path(section).as_deref() == Some(player));
    let node = found.next().ok_or("Ce lecteur n’est pas enregistré dans la scène ouverte.")?;
    if found.next().is_some() {
        return Err("Ce lecteur apparaît plusieurs fois dans la scène.".into());
    }
    if node.field_str("type").as_deref() != Some("AnimationPlayer") {
        return Err("Ce nœud n’est pas un AnimationPlayer local.".into());
    }
    if node.properties().any(|entry| entry.key().starts_with("libraries")) {
        return Err("Ce lecteur a déjà une bibliothèque.".into());
    }
    let first_node = sections
        .iter()
        .find(|section| section.name().as_deref() == Some("node"))
        .map(|section| span(section).start)
        .ok_or("La scène n’a pas de nœud.")?;
    let animation = new_animation_id(&sections, key);
    let library = new_id(&sections, "AnimationLibrary", key);
    let body = if body.is_empty() { String::new() } else { format!("{body}\n") };
    let resources = format!(
        "[sub_resource type=\"Animation\" id=\"{animation}\"]\n{body}\n[sub_resource type=\"AnimationLibrary\" id=\"{library}\"]\n_data = {}\n\n",
        library_text(&[(key.to_owned(), animation.clone())])
    );
    // Godot writes libraries/ first, right under the node header.
    let node_span = span(node);
    let mut output = text.to_owned();
    let header_end = match text[node_span.start..].find('\n') {
        Some(offset) => node_span.start + offset + 1,
        None => {
            output.push('\n');
            output.len()
        }
    };
    let property = format!("libraries/ = SubResource(\"{library}\")\n");
    output.insert_str(header_end, &property);
    output.insert_str(first_node, &resources);
    if resource::parse(&output).has_errors() {
        return Err("Impossible de générer une scène valide après cette modification.".into());
    }
    Ok(SceneChange {
        text: output,
        before: selection.to_vec(),
        after: selection.to_vec(),
        operation: SceneOperation::AnimationClip,
        file: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCENE: &str = "[gd_scene format=3]\n\n[sub_resource type=\"Animation\" id=\"Animation_a\"]\nresource_name = \"idle\"\n\n[sub_resource type=\"Animation\" id=\"Animation_b\"]\nresource_name = \"walk\"\nlength = 2.0\n\n[sub_resource type=\"AnimationLibrary\" id=\"Library\"]\n_data = {\n&\"idle\": SubResource(\"Animation_a\"),\n&\"walk\": SubResource(\"Animation_b\")\n}\n\n[node name=\"Robot\" type=\"Node3D\"]\n\n[node name=\"AnimationPlayer\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = SubResource(\"Library\")\nautoplay = &\"walk\"\n";

    #[test]
    fn adds_renames_and_deletes_animations_with_their_library_entry() {
        let added = plan(SCENE, "Library", "", "AnimationPlayer", ClipEdit::Add { key: "jump", body: "resource_name = \"jump\"" }, &[]).unwrap();
        let id = new_animation_id(&resource::parse(SCENE).file().sections().collect::<Vec<_>>(), "jump");
        assert!(added.text.contains(&format!("resource_name = \"idle\"\n\n[sub_resource type=\"Animation\" id=\"{id}\"]\nresource_name = \"jump\"\n\n[sub_resource type=\"Animation\" id=\"Animation_b\"]")));
        assert!(added.text.contains(&format!("&\"idle\": SubResource(\"Animation_a\"),\n&\"jump\": SubResource(\"{id}\"),\n&\"walk\"")));

        let renamed = plan(SCENE, "Library", "", "AnimationPlayer", ClipEdit::Rename { key: "walk", name: "run" }, &[]).unwrap();
        assert!(renamed.text.contains("_data = {\n&\"idle\": SubResource(\"Animation_a\"),\n&\"run\": SubResource(\"Animation_b\")\n}"));
        assert!(renamed.text.contains("autoplay = &\"run\"\n"));

        let deleted = plan(SCENE, "Library", "", "AnimationPlayer", ClipEdit::Delete { key: "walk" }, &[]).unwrap();
        let expected = SCENE
            .replace("[sub_resource type=\"Animation\" id=\"Animation_b\"]\nresource_name = \"walk\"\nlength = 2.0\n\n", "")
            .replace(",\n&\"walk\": SubResource(\"Animation_b\")", "")
            .replace("autoplay = &\"walk\"\n", "");
        assert_eq!(deleted.text, expected);

        assert!(plan(SCENE, "Library", "", "AnimationPlayer", ClipEdit::Add { key: "idle", body: "" }, &[]).is_err());
        assert!(plan(SCENE, "Library", "", "AnimationPlayer", ClipEdit::Rename { key: "idle", name: "a/b" }, &[]).is_err());
        let unsorted = SCENE.replace("&\"idle\": SubResource(\"Animation_a\"),\n&\"walk\": SubResource(\"Animation_b\")", "&\"walk\": SubResource(\"Animation_b\"),\n&\"idle\": SubResource(\"Animation_a\")");
        let reordered = plan(&unsorted, "Library", "", "AnimationPlayer", ClipEdit::Delete { key: "idle" }, &[]);
        assert!(reordered.is_ok(), "an unsorted library is still a library Godot wrote");
    }

    #[test]
    fn gives_a_new_player_its_default_library() {
        let scene = "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"Box\"]\n\n[node name=\"World\" type=\"Node3D\" unique_id=1]\n\n[node name=\"AnimationPlayer\" type=\"AnimationPlayer\" parent=\".\" unique_id=2]\n";
        let change = plan_first(scene, "AnimationPlayer", "idle", "resource_name = \"idle\"", &[]).unwrap();
        let sections: Vec<Section> = resource::parse(scene).file().sections().collect();
        let (animation, library) = (new_animation_id(&sections, "idle"), new_id(&sections, "AnimationLibrary", "idle"));
        assert!(library.starts_with("AnimationLibrary_") && library.len() == "AnimationLibrary_".len() + 5);
        let expected = format!(
            "[gd_scene format=3]\n\n[sub_resource type=\"BoxMesh\" id=\"Box\"]\n\n[sub_resource type=\"Animation\" id=\"{animation}\"]\nresource_name = \"idle\"\n\n[sub_resource type=\"AnimationLibrary\" id=\"{library}\"]\n_data = {{\n&\"idle\": SubResource(\"{animation}\")\n}}\n\n[node name=\"World\" type=\"Node3D\" unique_id=1]\n\n[node name=\"AnimationPlayer\" type=\"AnimationPlayer\" parent=\".\" unique_id=2]\nlibraries/ = SubResource(\"{library}\")\n"
        );
        assert_eq!(change.text, expected);
        assert!(plan_first(&change.text, "AnimationPlayer", "walk", "", &[]).is_err(), "only once");
        assert!(plan_first(scene, "World", "idle", "", &[]).is_err());
    }
}
